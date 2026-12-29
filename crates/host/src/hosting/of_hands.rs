// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What a held project's decider does to its chats, as this host carries it out** (#2226, ADR
//! 0134): by the calls a window's own commands are carried out by, and on that project's chats alone.

use std::sync::{Arc, Weak};

use purlis_session_protocol::session::{ProgramKind, Whose};

use super::{HeldAt, Hosting, Inner, stopping_by};
use crate::deciding::Hands;
use crate::recording::Stopped;

/// The hands of the decider of the project held at `at`. They hold the host only weakly: its decider is the
/// host's.
struct OnItsChats {
    host: Weak<Inner>,
    at: HeldAt,
}

impl OnItsChats {
    /// The host, where `program` is a chat's of this project.
    fn host_of(&self, program: &str) -> Result<Hosting, String> {
        let gone = || "that chat's program is not here any more".to_owned();
        let inner = self.host.upgrade().ok_or_else(gone)?;
        let hosting = Hosting { inner };
        let its_own = hosting
            .state()
            .programs
            .get(program)
            .is_some_and(|hosted| hosted.at == self.at && is_a_chat(hosted.kind));
        its_own.then_some(hosting).ok_or_else(gone)
    }
}

fn is_a_chat(kind: ProgramKind) -> bool {
    matches!(kind, ProgramKind::Harness | ProgramKind::Shell)
}

impl Hands for OnItsChats {
    fn program_of(&self, number: u32) -> Option<String> {
        let hosting = Hosting {
            inner: self.host.upgrade()?,
        };
        let state = hosting.state();
        state
            .programs
            .iter()
            .find(|(_, hosted)| {
                hosted.at == self.at
                    && hosted.number == number
                    && is_a_chat(hosted.kind)
                    && !hosted.ended
            })
            .map(|(program, _)| program.clone())
    }

    fn types(&self, program: &str, bytes: &[u8]) -> Result<(), String> {
        self.host_of(program)?
            .write(program, bytes, Some(Whose::Purlis))
            .map_err(|why| why.why)
    }

    fn ends(&self, program: &str) -> Result<(), String> {
        let hosting = self.host_of(program)?;
        let running = {
            let state = hosting.state();
            let hosted = state
                .programs
                .get(program)
                .ok_or("that chat's program is not here any more")?;
            stopping_by(&hosted.stopping, Stopped::Operator);
            Arc::clone(&hosted.running)
        };
        running.stop();
        Ok(())
    }
}

impl Hosting {
    /// What the decider of the project held at `at` may do to its chats.
    pub(super) fn hands_on(&self, at: &HeldAt) -> Arc<dyn Hands> {
        Arc::new(OnItsChats {
            host: Arc::downgrade(&self.inner),
            at: at.clone(),
        })
    }
}
