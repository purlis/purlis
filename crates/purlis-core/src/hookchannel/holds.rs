// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The permission asks a held project's home holds itself** (#10619, ADR 0134): a chat's hook
//! asks, and the home raises it, masks it, holds the hook, lets it lapse and answers it, with no
//! window anywhere.
//!
//! **One registry, the one the window has** ([`HookAsks`]): the same deadline, the same first
//! answer, the same lapse. What is new is only where it is.
//!
//! **Whose ask it is comes from the home's own record of its chats** ([`purlis_host::Decider`]),
//! which the window tells. A chat it does not have, a runner's among them, is not one it holds an
//! ask of, and a hook that names another harness than its chat was started as is left to its
//! pane, as in the window.
//!
//! **No ask leaves unmasked** ([`crate::askshown`]). The home knows the values its own process
//! read. A chat that may have drawn another ([`ChatFacts::masks_know`]) shows a mask alone, and
//! only a window allows it.

use std::sync::{Arc, OnceLock};
use std::time::Instant;

use purlis_session_protocol::asks::{AnswerToCarry, AskOutcome, AskShown};

use super::{EventLog, KeptBoard, TheDecider, host_says};
use crate::decider::ChatFacts;
use crate::eventlog::Entry;
use crate::eventlog::stops::{AskAnswered, AskGroup, AskRaised, Stop};
use crate::harness::asks::{Asks, Raised, Refused};
use crate::harness::hooked::{Asker, HookAsks, Source};
use crate::hookwire::permission::{Left, PermissionAsked, Permitting, held_told_or_given_up};
use crate::hookwire::relay::{HeldHere, ValueLine};

/// The asks of one held project's chats, in its home.
pub(super) struct HomeAsks {
    hooks: Arc<HookAsks>,
    raises: Permitting,
    root: std::path::PathBuf,
    log: EventLog,
    board: KeptBoard,
    decider: TheDecider,
    /// Tells the host its asks moved, once it is there to hear it.
    moved: Arc<OnceLock<purlis_host::AsksMoved>>,
}

/// What the home holds of open chat `chat`; none where it holds no such chat.
fn facts(decider: &TheDecider, chat: u32) -> Option<ChatFacts> {
    serde_json::from_value(decider.get()?.chat(chat)?).ok()
}

/// Writes `stop` of chat `chat` in the event log. A write that fails is said, and changes
/// nothing of the ask.
fn record(log: &EventLog, root: &std::path::Path, chat: u32, stop: Stop) {
    let entry = Entry::Stop {
        plane: root.to_path_buf(),
        number: Some(chat),
        stop,
    };
    if let Err(why) = log.write(entry) {
        host_says(&format!(
            "an ask of chat {chat} was not written to its log: {why}"
        ));
    }
}

impl HomeAsks {
    pub(super) fn new(
        root: &std::path::Path,
        log: EventLog,
        board: KeptBoard,
        decider: TheDecider,
    ) -> Arc<Self> {
        let hooks = Arc::new(HookAsks::new(Arc::new(Asks::new())));
        hooks.reading_by({
            let decider = Arc::clone(&decider);
            Box::new(move |chat| {
                let started_as = facts(&decider, chat.parse().ok()?)?.harness?;
                Source::of_harness(Some(&started_as))
            })
        });
        let moved: Arc<OnceLock<purlis_host::AsksMoved>> = Arc::default();
        let raises = held_told_or_given_up(
            Arc::clone(&hooks),
            {
                let moved = Arc::clone(&moved);
                Arc::new(move || tell(&moved))
            },
            // Written raised before anybody is shown it, so no answer to it is written before it
            // (R-229).
            {
                let (log, root) = (log.clone(), root.to_path_buf());
                Arc::new(move |raised: &Raised| {
                    if let Ok(chat) = raised.chat.parse() {
                        let ask = AskGroup::of(&raised.ask);
                        record(&log, &root, chat, Stop::AskRaised(AskRaised { ask }));
                    }
                })
            },
            // Its harness's own prompt asks in the pane, where the chat now waits (R-204).
            {
                let board = board.clone();
                Arc::new(move |left| {
                    board
                        .board()
                        .hook_gave_up(left.chat, &left.speaker, &left.asker);
                })
            },
        );
        Arc::new(Self {
            hooks,
            raises,
            root: root.to_path_buf(),
            log,
            board,
            decider,
            moved,
        })
    }

    /// `moved` is told each time the asks held here move.
    pub(super) fn moved_tells(&self, moved: purlis_host::AsksMoved) {
        let _ = self.moved.set(moved);
    }

    /// **Has `tells` change what the home holds of its chats**, and the asks read again after it:
    /// what one shows may read otherwise, its chat renamed, or the masks knowing less of it. None
    /// where nothing is decided here.
    pub(super) fn telling<T>(
        &self,
        tells: impl FnOnce(&dyn purlis_host::Decider) -> T,
    ) -> Option<T> {
        let told = tells(&**self.decider.get()?);
        self.may_have_moved();
        Some(told)
    }

    /// A line that may hand a chat a value is about to go: each ask is read again now, or, for one
    /// that `only_waits`, as some of its answer goes back; and where no window took it, as what the
    /// home relied on then stands as before.
    pub(super) fn a_value_may_go(self: &Arc<Self>, only_waits: bool) -> Option<Box<dyn ValueLine>> {
        let line = self.decider.get()?.a_value_may_go(only_waits)?;
        if !only_waits {
            self.may_have_moved();
        }
        Some(Box::new(Going {
            line: Some(line),
            asks: Arc::clone(self),
            only_waits,
        }))
    }

    /// What an ask shows may read otherwise.
    pub(super) fn may_have_moved(&self) {
        if !self.hooks.not_over(Instant::now()).is_empty() {
            tell(&self.moved);
        }
    }

    /// **Holds the permission a chat's hook asks**, where the chat is this home's.
    pub(super) fn hold(&self, asked: PermissionAsked) -> HeldHere {
        if facts(&self.decider, asked.chat).is_none() {
            return HeldHere::NotItsChat;
        }
        let (chat, speaker) = (asked.chat, asked.speaker.clone());
        let asker = Asker::of(&asked.payload);
        let Some(held) = (self.raises)(asked) else {
            return HeldHere::LeftToItsPane;
        };
        // Not the home's any more, since it was raised: closed, its other asks let go of before
        // this one was there, or left out of what a window told, which its other asks outlast.
        if facts(&self.decider, chat).is_none() {
            (held.left)(Left::Closed);
            self.board.board().hook_gave_up(chat, &speaker, &asker);
            return HeldHere::LeftToItsPane;
        }
        HeldHere::Held(held)
    }

    /// **A window took `asked`**: the person answers it there, so an ask of the same request that
    /// lapsed here, or an answer kept for one, is no longer the last word on it and goes.
    pub(super) fn a_window_took(&self, asked: &PermissionAsked) {
        let went = self.hooks.asked_elsewhere(
            &asked.chat.to_string(),
            asked.permission_request,
            &asked.payload,
            Instant::now(),
        );
        if went {
            tell(&self.moved);
        }
    }

    /// Whether an ask of chat `chat` waits here for its answer.
    pub(super) fn waits(&self, chat: u32) -> bool {
        let chat = chat.to_string();
        let waiting = self.hooks.pending(Instant::now());
        waiting.iter().any(|raised| raised.chat == chat)
    }

    /// Every ask held here, as a client is shown it.
    pub(super) fn shown(&self) -> Vec<AskShown> {
        let chain = |chat| {
            crate::askshown::chain(
                chat,
                // A name may repeat a value as an ask may.
                &|chat| {
                    let one = facts(&self.decider, chat)?;
                    one.masks_know.then_some(one.name)
                },
                &|chat| {
                    let from = facts(&self.decider, chat)?.from?;
                    (from.mode == crate::reopen::Mode::Task).then_some(from.chat)
                },
            )
        };
        crate::askshown::shown(&self.hooks, Instant::now(), &chain, &|chat| {
            self.unknown(chat)
        })
    }

    /// Whether chat `chat` may repeat a value the masks here do not know.
    fn unknown(&self, chat: u32) -> bool {
        facts(&self.decider, chat).is_none_or(|one| !one.masks_know)
    }

    /// **Carries out `answer`, the first the host took**, on the hook that waits for it. Who may
    /// give it is read again from the ask as it is held here.
    pub(super) fn answer(&self, answer: &AnswerToCarry) -> AskOutcome {
        let Some(by) = crate::askshown::answerer(&answer.by) else {
            return AskOutcome::Refused {
                why: "this client answers no ask".to_owned(),
            };
        };
        let now = Instant::now();
        let unknown = |chat| self.unknown(chat);
        if let Err(outcome) = crate::askshown::may_carry(&self.hooks, now, answer, &unknown) {
            // Nothing moves as the home's trust in its masks runs out by itself: whoever was shown
            // the ask whole is shown it again as it is now.
            if self.unknown(answer.chat) {
                tell(&self.moved);
            }
            return outcome;
        }
        let Ok(id) = answer.ask.parse() else {
            return AskOutcome::Gone {};
        };
        let given = self
            .hooks
            .give(&answer.chat.to_string(), &id, &answer.answer, by, now);
        let given = match given {
            Ok(given) => given,
            Err(refused) => {
                tell(&self.moved);
                return self.refused_as(&refused, answer);
            }
        };
        let answered = AskAnswered::chosen(given.group, &given.choice, by);
        record(
            &self.log,
            &self.root,
            answer.chat,
            Stop::AskAnswered(answered),
        );
        let late = given.late.is_some();
        if let Some(asker) = given.asker.filter(|_| !late) {
            self.board.board().answered_by(answer.chat, &asker);
        }
        tell(&self.moved);
        if late {
            AskOutcome::KeptForTheRetry {}
        } else {
            AskOutcome::Done {}
        }
    }

    /// What `answer`, which the registry refused, comes to for the client that gave it.
    fn refused_as(&self, refused: &Refused, answer: &AnswerToCarry) -> AskOutcome {
        match refused {
            Refused::AnsweredElsewhere
            | Refused::Unknown
            | Refused::Withdrawn
            | Refused::Superseded
            | Refused::TimedOut
            | Refused::LinkDown => crate::askshown::over(&self.hooks, answer),
            other => AskOutcome::Refused {
                why: other.to_string(),
            },
        }
    }

    /// The channel stops: each hook that waits is told nothing now, and its harness asks in the
    /// pane.
    pub(super) fn let_go(&self) {
        for id in self.hooks.not_over(Instant::now()) {
            self.hooks.withdraw(&id);
        }
    }

    /// Chat `chat`'s program ended, or it closed: none of its asks takes an answer now.
    pub(super) fn chat_ended(&self, chat: u32) {
        if self.hooks.let_go_of(&chat.to_string()) {
            tell(&self.moved);
        }
    }
}

/// A line that may hand a chat a value, and the asks that read otherwise as it does.
struct Going {
    /// The decider's; none once it is over.
    line: Option<Box<dyn purlis_host::ValueLine>>,
    asks: Arc<HomeAsks>,
    only_waits: bool,
}

impl ValueLine for Going {
    fn handed_on(&self) {
        if let Some(line) = &self.line {
            line.handed_on();
        }
    }

    fn answers_some(&self) {
        if let Some(line) = &self.line {
            line.answers_some();
        }
        if self.only_waits {
            self.asks.may_have_moved();
        }
    }

    fn nobody_took_it(mut self: Box<Self>) {
        if let Some(line) = self.line.take() {
            line.nobody_took_it();
        }
        self.asks.may_have_moved();
    }
}

impl Drop for Going {
    fn drop(&mut self) {
        let over = self.line.take();
        let ends_now = over.is_some() && self.only_waits;
        drop(over);
        if ends_now {
            self.asks.may_have_moved();
        }
    }
}

fn tell(moved: &OnceLock<purlis_host::AsksMoved>) {
    if let Some(moved) = moved.get() {
        moved();
    }
}

#[cfg(test)]
#[path = "holds_tests.rs"]
mod tests;
