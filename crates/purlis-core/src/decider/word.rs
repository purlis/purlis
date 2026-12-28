// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **How long a home relies on what its window gave it to mask** (#10619, ADR 0134).
//!
//! A window gives its home what its masks look for ([`crate::secrets::seen::given`]), and says
//! that this is all of it ([`Said`]). The home relies on that ([`Word::stands`]) until something
//! may have made it out of date, which the home judges itself: it never waits to be told.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::hookwire::Ask;

/// How long the word of a window that is there stands without being said again.
pub const A_WORD_STANDS_FOR: Duration = Duration::from_secs(10);

/// **A window's word that its home has all it masks**, as it was when the window read its masks.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Said {
    /// The name of the list that holds all of it.
    pub list: String,
    /// [`Lines::ended`], as the home last told the window before it read its masks.
    pub ended: u64,
    /// The window goes, and nothing it knows is left to give: this stands once it is gone.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub last: bool,
}

/// **The lines of a home's chats that may hand one a value**, of every project the process holds.
#[derive(Debug, Default)]
pub struct Lines {
    count: Mutex<Count>,
}

#[derive(Debug, Default)]
struct Count {
    /// How many a window has now.
    open: usize,
    /// How many have ended.
    ended: u64,
    /// A chat read a value with no window there, and this process could not keep it.
    lost: bool,
}

/// One such line, from before it is handed to a window until its answer is about to go back.
#[derive(Debug)]
#[must_use = "the line ends as this is dropped"]
pub struct Line {
    lines: Arc<Lines>,
    taken: bool,
}

/// What a window last said, and whether it is there.
#[derive(Debug, Default)]
pub struct Word {
    kept: Option<Kept>,
}

#[derive(Debug)]
struct Kept {
    link: u64,
    said: Said,
    at: Instant,
    /// Whether its link still holds the project.
    linked: bool,
}

impl Lines {
    fn count(&self) -> MutexGuard<'_, Count> {
        self.count.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A line that may hand a chat a value is about to be handed to a window.
    pub fn begins(self: &Arc<Self>) -> Line {
        Line {
            lines: Arc::clone(self),
            taken: true,
        }
    }

    /// How many have ended, a chat's start among them.
    pub fn ended(&self) -> u64 {
        self.count().ended
    }

    /// A chat's program starts, which may be handed a value.
    pub fn a_chat_starts(&self) {}

    /// **A chat read a value with no window there, and this process could not keep it.** No window
    /// learns of it, so nothing one says later makes up for it.
    pub fn one_was_lost(&self) {}
}

impl Line {
    /// No window took it: it handed nothing over.
    pub fn nobody_took_it(mut self) {
        self.taken = false;
    }
}

impl Word {
    /// The window on `link` says `said`, at `now`.
    pub fn says(&mut self, _link: u64, _said: Said, _now: Instant) {}

    /// `link` holds the project now: what another said stands no more.
    pub fn held_by(&mut self, _link: u64) {}

    /// `link` holds the project no more: what it said stands only where it was its last word.
    pub fn let_go_by(&mut self, _link: u64) {}

    /// **Whether what a window gave is still all a chat can repeat**, at `now`, where `list` is the
    /// one the home holds.
    pub fn stands(&self, _lines: &Lines, _list: Option<&str>, _now: Instant) -> bool {
        false
    }
}

/// **Whether a window's answer to `ask` may hand its chat a value.** Every ask is named, so a new
/// one is not left out.
pub fn may_hand_a_value(_ask: &Ask) -> bool {
    false
}

#[cfg(test)]
#[path = "word_tests.rs"]
mod tests;
