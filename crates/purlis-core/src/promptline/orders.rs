// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The prompt is never said to be empty where it may not be**, in any order of keys, hooks, ends
//! of turns, tools and prompts heard late (#10601): random orders of them are played to a simple
//! model of a chat, which knows what its prompt holds, and to [`Followed`], which only hears of it.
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
}

impl Chat {
    fn new(seed: u64) -> Self {
        Self {
            draw: Draw(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15)),
            told: Followed::default().without_words(),
            at: Instant::now(),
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

    /// Everything that waits for a turn is taken by one, each saying its prompt first.
    fn takes_what_waits(&mut self) {
        let prompts = self.waiting();
        self.waits = 0;
        self.purlis_waits = 0;
        self.wake_waits = false;
        self.runs = prompts > 0;
        for _ in 0..prompts {
            self.prompt_hook();
        }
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
        }
        self.at += Duration::from_secs(passes);
        match self.draw.below(14) {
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
            _ if self.to_say > 0 => {
                self.to_say -= 1;
                self.prompt_hook();
            }
            6 | 7 => self.turn_ends(),
            8 => {
                if self.runs {
                    self.order.push("a tool");
                    self.told.own_tool_began();
                    self.told.moved(self.at);
                    self.reads = ChatIs::InATurn;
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
        if std::mem::take(&mut self.holds) == 0 {
            return;
        }
        if self.runs {
            self.waits += 1;
        } else {
            self.begins();
        }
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
            self.takes_what_waits();
        }
    }

    /// What waits says its prompts before the end of the turn it waited for is said.
    fn turn_ends(&mut self) {
        if !self.runs {
            return;
        }
        self.takes_what_waits();
        self.order.push("the turn before ends");
        self.work_is_out = self.work_is_out || self.draw.one_in(4);
        self.reads = ChatIs::AtRest;
        if self.work_is_out {
            self.told.work_is_out();
            self.reads = ChatIs::AtRestWithWorkOut;
        }
        self.told.own_turn_ended();
        self.told.moved(self.at);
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
    assert!(said_empty * 10 > said, "{said_empty} of {said}");
}
