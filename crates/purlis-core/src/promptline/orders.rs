// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The prompt is never said to be empty where it may not be**, in any order of keys, hooks, ends
//! of turns, tools and prompts heard late (#10601): random orders of them are played to a simple
//! model of a chat, which knows what its prompt holds, and to [`Followed`], which only hears of it.
//! Ends may be held back by a hook, lost, or said twice; a line may be a command, or begin no turn;
//! words may be put aside; and an idle chat says so, sometimes late.
//!
//! The orders are drawn from fixed seeds, so a run that fails fails again, and says its order.

use std::time::{Duration, Instant};

use super::{ChatIs, Followed};
use crate::dispatched::InPrompt;

const ORDERS: u64 = 10_000;
const STEPS: usize = 60;
const WITHIN: Duration = Duration::from_secs(60);

/// Numbers that look random, the same ones for the same seed.
struct Draw(u64);

impl Draw {
    fn below(&mut self, n: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % n
    }

    fn one_in(&mut self, n: u64) -> bool {
        self.below(n) == 0
    }
}

/// A chat as it is, and what is told of it.
struct Chat {
    draw: Draw,
    told: Followed,
    at: Instant,
    /// How many characters its prompt holds.
    holds: usize,
    /// The person's lines, and purlis's, that wait for the turn that runs.
    waits: usize,
    purlis_waits: usize,
    /// Whether a report of its own work waits so too.
    wake_waits: bool,
    runs: bool,
    work_is_out: bool,
    /// What the board shows, which moves as hooks are heard.
    reads: ChatIs,
    /// Prompts sent whose hook is still to say so.
    to_say: usize,
    /// Prompts a hook kept, to be heard late.
    kept: usize,
    order: Vec<&'static str>,
    /// How many characters are put aside, to come back once a line is sent.
    aside: usize,
    /// How many of those come back only as a turn ends, and how many turns are to end first.
    comes_back: Option<(usize, usize)>,
    /// Whether a hook stopped the turn from ending, with no tool since, and whether one did at all.
    goes_on: bool,
    went_on: bool,
    idle_since: Instant,
    /// When its harness said it sits idle, where that is still to be heard.
    nudged: Option<Instant>,
}

impl Chat {
    fn new(seed: u64) -> Self {
        let at = Instant::now();
        Self {
            draw: Draw(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15)),
            told: Followed::default().without_words(),
            at,
            holds: 0,
            waits: 0,
            purlis_waits: 0,
            wake_waits: false,
            runs: false,
            work_is_out: false,
            reads: ChatIs::AtRest,
            to_say: 0,
            kept: 0,
            order: Vec::new(),
            aside: 0,
            comes_back: None,
            goes_on: false,
            went_on: false,
            idle_since: at,
            nudged: None,
        }
    }

    /// A prompt's hook is heard, or kept, or both where its answer came too late.
    fn prompt_hook(&mut self) {
        let (heard, kept, said) = match self.draw.below(11) {
            0..=7 => (true, false, "its prompt is heard"),
            8 | 9 => (false, true, "its prompt is kept"),
            _ => (true, true, "its prompt is heard and kept"),
        };
        self.order.push(said);
        if heard {
            self.told.own_turn_began();
            self.told.moved(self.at);
            self.reads = ChatIs::InATurn;
        }
        if kept {
            self.kept += 1;
        }
    }

    /// How many prompts wait for a turn.
    fn waiting(&self) -> usize {
        self.waits + self.purlis_waits + usize::from(self.wake_waits)
    }

    /// Everything that waits is taken, each saying its prompt.
    fn takes_what_waits(&mut self) {
        let prompts = self.waiting();
        self.waits = 0;
        self.purlis_waits = 0;
        self.wake_waits = false;
        // The turn that took the line words put aside wait for is the one that runs.
        if let Some((_, turns)) = &mut self.comes_back {
            *turns = (*turns).min(1);
        }
        for _ in 0..prompts {
            self.prompt_hook();
        }
    }

    /// The turn is over, and what waits begins the next.
    fn next_turn(&mut self) {
        self.goes_on = false;
        self.went_on = false;
        self.comes_back = match self.comes_back.take() {
            // They never go into a prompt that holds others, and wait for the line after it.
            Some((words, 0 | 1)) if self.holds > 0 => {
                self.aside += words;
                None
            }
            Some((words, 0 | 1)) => {
                self.holds += words;
                None
            }
            waits => waits.map(|(words, turns)| (words, turns - 1)),
        };
        self.idle_since = self.at;
        self.runs = self.waiting() > 0;
        self.takes_what_waits();
    }

    fn tool(&mut self) {
        self.order.push("a tool");
        self.goes_on = false;
        self.told.own_tool_began();
        self.told.moved(self.at);
        self.reads = ChatIs::InATurn;
    }

    /// A turn begins at rest, and its prompt's hook is yet to say so.
    fn begins(&mut self) {
        self.runs = true;
        self.to_say += 1;
    }

    fn types(&mut self, what: &'static str, key: &[u8]) {
        self.order.push(what);
        self.told.person_typed(self.reads, key, self.at, WITHIN);
    }

    fn step(&mut self) {
        let passes = match self.draw.below(7) {
            0..=3 => 1,
            4 => 0,
            5 => 2,
            _ => 70,
        };
        if passes == 70 {
            self.order.push("over a minute passes");
            // A hook is heard or kept well within it.
            for _ in 0..std::mem::take(&mut self.to_say) {
                self.prompt_hook();
            }
            // A turn that goes on starts a tool well within it too.
            if self.goes_on {
                self.tool();
            }
        }
        self.at += Duration::from_secs(passes);
        match self.draw.below(16) {
            0 | 1 => {
                self.types("a letter", b"x");
                self.holds += 1;
            }
            2 | 3 => self.enter(),
            4 => self.interrupts(),
            5 => {
                self.types("Backspace", b"\x7f");
                self.holds = self.holds.saturating_sub(1);
            }
            11 => self.wakes(),
            12 => self.purlis_types(),
            13 => {
                if self.runs && self.to_say == 0 && self.waiting() > 0 {
                    self.order.push("what waits goes into the turn");
                    self.takes_what_waits();
                }
            }
            14 => {
                self.types("Ctrl+S", b"\x13");
                if self.holds > 0 {
                    self.aside = std::mem::take(&mut self.holds);
                } else {
                    self.holds = std::mem::take(&mut self.aside);
                }
            }
            15 => self.sits_idle(),
            _ if self.to_say > 0 => {
                self.to_say -= 1;
                self.prompt_hook();
            }
            6 | 7 => self.turn_ends(),
            8 => {
                if self.runs {
                    self.tool();
                }
            }
            _ => {
                if self.kept > 0 {
                    self.kept -= 1;
                    self.order.push("a prompt is heard late");
                    self.told.prompt_heard_late();
                    self.told.moved(self.at);
                }
            }
        }
    }

    fn enter(&mut self) {
        self.types("Enter", b"\r");
        if self.holds == 0 {
            return;
        }
        self.holds = 0;
        let what = self.draw.below(8);
        // Words put aside come back at once, or as the turn of this line ends.
        let aside = std::mem::take(&mut self.aside);
        if what < 2 || aside == 0 || self.draw.one_in(2) {
            self.holds = aside;
        } else {
            let (words, _) = self.comes_back.unwrap_or_default();
            self.comes_back = Some((words + aside, if self.runs { 2 } else { 1 }));
        }
        if what == 0 {
            self.order.push("it was a command");
        } else if self.runs {
            self.waits += 1;
        } else if what == 1 {
            self.order.push("it begins no turn");
            self.prompt_hook();
            self.idle_since = self.at;
        } else {
            self.begins();
        }
    }

    /// Its harness says it sits idle, or that is heard, or comes too late to matter.
    fn sits_idle(&mut self) {
        let Some(nudged) = self.nudged.take() else {
            let idle = self.at.duration_since(self.idle_since) >= WITHIN;
            self.nudged = (idle && !self.runs && self.to_say == 0).then_some(self.at);
            return;
        };
        if self.at.duration_since(nudged) >= WITHIN / super::A_NUDGE_IS_LATE_WITHIN {
            return;
        }
        self.order.push("it is heard to sit idle");
        self.told.sits_idle(self.at, WITHIN);
        if !self.runs {
            self.rests();
        }
    }

    /// The board shows it at rest.
    fn rests(&mut self) {
        self.reads = if self.work_is_out {
            ChatIs::AtRestWithWorkOut
        } else {
            ChatIs::AtRest
        };
    }

    /// Its own work ends, or some of it, and its report begins a turn or waits for one.
    fn wakes(&mut self) {
        if !self.work_is_out {
            return;
        }
        self.order.push("its own work wakes it");
        self.work_is_out = self.draw.one_in(2);
        if self.runs {
            self.wake_waits = true;
        } else {
            self.begins();
        }
    }

    /// purlis types a line, only where the chat reads as at rest and its prompt is empty.
    fn purlis_types(&mut self) {
        if self.reads == ChatIs::InATurn || self.holds > 0 {
            return;
        }
        self.order.push("a line of purlis's");
        self.told.purlis_sent();
        self.told.moved(self.at);
        self.holds = std::mem::take(&mut self.aside);
        if self.runs {
            self.purlis_waits += 1;
        } else {
            self.begins();
        }
    }

    /// Ctrl+C, Escape, or purlis's own key in a turn. Ctrl+C empties the prompt at rest. In a turn
    /// any of them may stop it, which says no end and may put what waited, or the last line sent,
    /// back in the prompt.
    fn interrupts(&mut self) {
        match self.draw.below(3) {
            0 => {
                self.types("Ctrl+C", b"\x03");
                if !self.runs || !self.draw.one_in(2) {
                    self.holds = 0;
                }
            }
            1 => self.types("Escape", b"\x1b"),
            _ if self.reads != ChatIs::InATurn => return,
            _ => {
                self.order.push("purlis's interrupt");
                self.told.interrupted();
            }
        }
        if self.runs && self.draw.one_in(3) {
            self.order.push("the turn is stopped");
            if !self.draw.one_in(2) {
                self.holds += std::mem::take(&mut self.waits);
            }
            if !self.draw.one_in(2) {
                self.holds += 1;
            }
            self.next_turn();
        }
    }

    /// What waits says its prompts before the end of the turn it waited for is said. A hook may
    /// stop the turn from ending, which its end does not say.
    fn turn_ends(&mut self) {
        if !self.runs {
            return;
        }
        let another = self.went_on;
        let held_back = self.draw.one_in(5);
        let said = self.draw.below(10);
        if !held_back {
            self.next_turn();
        }
        let was_out = self.work_is_out;
        self.work_is_out = was_out || self.draw.one_in(6);
        if said == 0 && !held_back && self.work_is_out == was_out {
            self.order.push("the turn before ends, unheard");
            return;
        }
        self.order.push(match (another, held_back) {
            (false, false) => "the turn before ends",
            (true, false) => "the turn that went on ends",
            (false, true) => "the turn ends and goes on",
            (true, true) => "the turn that went on ends and goes on",
        });
        let times = if said == 1 { 2 } else { 1 };
        for _ in 0..times {
            if self.work_is_out {
                self.told.work_is_out();
            }
            if another {
                self.told.next_end_is_another();
            }
            self.told.own_turn_ended();
            self.told.moved(self.at);
        }
        self.rests();
        if held_back {
            self.goes_on = true;
            self.went_on = true;
        }
    }
}

#[test]
fn the_prompt_is_never_said_to_be_empty_where_it_may_not_be_in_any_order() {
    let (mut said_empty, mut said) = (0_u64, 0_u64);
    for seed in 1..=ORDERS {
        let mut chat = Chat::new(seed);
        for _ in 0..STEPS {
            chat.step();
            said += 1;
            if chat.told.left() == InPrompt::Nothing {
                said_empty += 1;
                assert!(
                    chat.holds == 0 && chat.waits == 0,
                    "order {seed}: {} characters there, {} lines waiting, after {}",
                    chat.holds,
                    chat.waits,
                    chat.order.join(", ")
                );
            }
        }
    }
    // A rule that never says so would pass, and no message from a phone would ever be typed.
    assert!(said_empty * 20 > said, "{said_empty} of {said}");
}
