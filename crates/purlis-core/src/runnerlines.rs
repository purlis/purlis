// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The lines of a runner's event log that a window acts on**, read over the link from the
//! window's own cursor ([`crate::runnercursors`]): a skill run, which is logged in the project's
//! skill log (#3084), and what a look found in a chat's folders there, which is told in the Inbox
//! (#10542). Every other line is read past.

use purlis_session_protocol::session::Event;

use crate::{sandbox::arrived, skilluse};

/// One line of a runner's event log a window acts on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunnerLine {
    SkillRun(skilluse::relayed::Relayed),
    Arrived(arrived::relayed::Relayed),
}

impl RunnerLine {
    /// What `event` says that a window acts on, or `None`.
    pub fn of(event: &Event) -> Option<RunnerLine> {
        skilluse::relayed::Relayed::of(event)
            .map(RunnerLine::SkillRun)
            .or_else(|| arrived::relayed::Relayed::of(event).map(RunnerLine::Arrived))
    }
}
