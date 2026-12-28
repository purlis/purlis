// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The asks a held project's home raises itself, as this host holds them** (#10619, ADR 0134):
//! each read from the project's channel as it says they moved, and an answer to one carried out
//! on that channel, with a window open or none.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError, Weak};

use purlis_session_protocol::asks::{AnswerToCarry, AskOutcome};

use super::{HeldAt, Hosting, Inner, State, telling};
use crate::asks::By;
use crate::hearing::{AsksMoved, Channel};

/// What reads one project's asks from its channel again, each time they moved.
struct Reads {
    host: Weak<Inner>,
    at: HeldAt,
    /// Held from reading the asks until they are held here, so an older list never takes the
    /// place of a newer one.
    turn: Mutex<()>,
    /// Whether they are to be read again by themselves already.
    again: AtomicBool,
    runtime: Option<tokio::runtime::Handle>,
}

impl Reads {
    fn read(self: &Arc<Self>) {
        let Some(inner) = self.host.upgrade() else {
            return;
        };
        let hosting = Hosting { inner };
        let _turn = self.turn.lock().unwrap_or_else(PoisonError::into_inner);
        // None where the host let go of the project: what it held went with it.
        let Some(channel) = hosting.channel(&self.at) else {
            return;
        };
        let asks = channel.asks();
        // One whose wait ended is listed for a while, and nothing moves as that while ends.
        if asks.iter().any(|ask| ask.timed_out.is_some()) {
            self.read_again();
        }
        let now = hosting.asks_now();
        let mut state = hosting.state();
        let state = &mut *state;
        if !state.projects.contains_key(&self.at) {
            return;
        }
        let HeldAt { project, path } = &self.at;
        let held =
            state
                .asks
                .hold_in_the_home(path, project, asks, now, &mut telling(&state.subscribers));
        if let Err(why) = held {
            crate::say(&format!(
                "project {project}: its chats' asks are not shown to any client: {why}"
            ));
        }
    }

    fn read_again(self: &Arc<Self>) {
        let Some(runtime) = &self.runtime else { return };
        if self.again.swap(true, Ordering::SeqCst) {
            return;
        }
        let reads = Arc::clone(self);
        runtime.spawn(async move {
            tokio::time::sleep(crate::asks::QUIET_FOR).await;
            reads.again.store(false, Ordering::SeqCst);
            let _ = tokio::task::spawn_blocking(move || reads.read()).await;
        });
    }
}

impl Hosting {
    /// What the channel of the project held `at` calls as the asks it holds move. It takes the
    /// host's lock, so nothing calls it under that.
    pub(super) fn home_asks_moved(&self, at: &HeldAt) -> AsksMoved {
        let reads = Arc::new(Reads {
            host: Arc::downgrade(&self.inner),
            at: at.clone(),
            turn: Mutex::new(()),
            again: AtomicBool::new(false),
            runtime: tokio::runtime::Handle::try_current().ok(),
        });
        Arc::new(move || reads.read())
    }

    /// The projects held at `gone` are let go of: no ask their homes held is held here.
    pub(super) fn home_asks_let_go<'a>(
        &self,
        state: &mut State,
        gone: impl IntoIterator<Item = &'a HeldAt>,
    ) {
        let now = self.asks_now();
        for HeldAt { project, path } in gone {
            state
                .asks
                .home_let_go(path, project, now, &mut telling(&state.subscribers));
        }
    }

    /// **Carries the accepted answer out where the ask is its home's own**; none where a window
    /// gave it.
    ///
    /// **A phone's is carried out only while the phone is paired and the key that signed it is
    /// taken**, as one handed to a window is (ADR 0136 §8).
    pub(super) async fn carried_by_the_home(
        &self,
        by: &By,
        project: &str,
        ask: &str,
        answer: &str,
    ) -> Option<AskOutcome> {
        let (channel, carry) = {
            let mut state = self.state();
            let (path, carry) = state.asks.carry_in_the_home(project, ask, answer)?;
            let at = HeldAt {
                project: project.to_owned(),
                path,
            };
            let held = state.projects.get(&at);
            (held.and_then(|held| held.channel.clone()), carry)
        };
        let Some(channel) = channel else {
            return Some(AskOutcome::Gone {});
        };
        let (hosting, by) = (self.clone(), by.clone());
        // It waits for the disk and for whoever holds the ask, so it is off the runtime.
        let carrying =
            tokio::task::spawn_blocking(move || hosting.given_to(&*channel, &by, &carry));
        Some(
            match tokio::time::timeout(crate::asks::CARRIED_WITHIN, carrying).await {
                Ok(Ok(outcome)) => crate::asks::said_by_the_window(outcome),
                Ok(Err(_)) | Err(_) => AskOutcome::NotKnown {},
            },
        )
    }

    fn given_to(&self, channel: &dyn Channel, by: &By, carry: &AnswerToCarry) -> AskOutcome {
        match &by.phone {
            None => channel.answer_ask(carry),
            Some(_) => self
                .while_signed(by, || channel.answer_ask(carry))
                .unwrap_or_else(|not_signed| not_signed),
        }
    }
}
