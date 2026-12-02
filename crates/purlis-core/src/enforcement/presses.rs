// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Which running chats the person's Accept reached** (ADR 0125 as amended 2026-11-26, R6): the
//! app's record, in memory alone, of the chats of one project that were running when the person
//! pressed Accept for it. Only such a chat runs its hook's answer without its start's floor
//! ([`super::in_force`], [`super::Resolved::pressed`]), and its forge route its `guards.merge`
//! without the start it took ([`crate::forge::mergestance`]): both ask this one record, so within
//! one run of the app they never disagree.
//!
//! **Tier** (ADR 0069): nothing is stored. The fact of the press lives in the app's memory, so an
//! app restart can only put a start's floor back, and no file anyone can write loosens anything.

use std::collections::BTreeSet;
use std::sync::{Mutex, PoisonError};

/// The chats of one project, by their stable ids, that a press reached since they started.
#[derive(Debug, Default)]
pub struct Presses {
    reached: Mutex<Reached>,
}

/// The chats a press reached, and those of them whose chain it lifted.
#[derive(Debug, Default)]
struct Reached {
    running: BTreeSet<String>,
    chains: BTreeSet<String>,
}

impl Presses {
    /// **The person pressed Accept for this project**: each chat of `running`, by its stable id,
    /// the chats of this project running now, was running when they did, and the press lifted
    /// the chain of each of `chains` (its record cleared, [`crate::reopen::chain_lifted_by_a_press`]).
    pub fn pressed<'a>(
        &self,
        running: impl IntoIterator<Item = &'a str>,
        chains: impl IntoIterator<Item = &'a str>,
    ) {
        let mut reached = self.reached();
        reached
            .running
            .extend(running.into_iter().map(str::to_owned));
        reached.chains.extend(chains.into_iter().map(str::to_owned));
    }

    /// **Chat `chat` starts**, or starts again: no press reached what it starts under, which is
    /// the policy as it is now.
    pub fn started(&self, chat: &str) {
        let mut reached = self.reached();
        reached.running.remove(chat);
        reached.chains.remove(chat);
    }

    /// **Whether the person pressed Accept for this project since chat `chat` started**, by this
    /// record. `None`, a chat with no stable id, never: it keeps its floor.
    pub fn since_started(&self, chat: Option<&str>) -> bool {
        chat.is_some_and(|chat| self.reached().running.contains(chat))
    }

    /// **Whether a press since chat `chat` started lifted its chain**: then its chain record is
    /// cleared, and what was read of it before no longer floors it.
    pub fn chain_lifted(&self, chat: &str) -> bool {
        self.reached().chains.contains(chat)
    }

    fn reached(&self) -> std::sync::MutexGuard<'_, Reached> {
        self.reached.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_reaches_the_chats_running_then_and_none_started_after() {
        let presses = Presses::default();
        assert!(!presses.since_started(Some("a")));
        presses.pressed(["a", "b"], ["b"]);
        assert!(presses.since_started(Some("a")));
        assert!(!presses.chain_lifted("a"));
        assert!(presses.chain_lifted("b"));
        assert!(presses.since_started(Some("b")));
        assert!(!presses.since_started(Some("c")));
        presses.started("a");
        assert!(!presses.since_started(Some("a")));
        assert!(!presses.since_started(None));
    }

    #[test]
    fn a_new_record_an_app_restart_makes_holds_no_press() {
        let presses = Presses::default();
        presses.pressed(["a"], ["a"]);
        drop(presses);
        assert!(!Presses::default().since_started(Some("a")));
        assert!(!Presses::default().chain_lifted("a"));
    }
}
