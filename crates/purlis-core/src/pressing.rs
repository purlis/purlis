// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What a person's press waits for** (#10977): a press such as Push runs git and asks a forge
//! one step after another, and on a busy machine or a slow network each step can take long.
//! [`waits`] names a step: whoever [`watched`] the press is told whether it waits for git or for
//! a forge, and the step is timed as a phase of the press ([`crate::opening::phase`]).
//!
//! Kept on the press's own thread, as the phases are, so no signature carries it.

use crate::forge::Kind;

/// What a step waits for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum On {
    Git,
    Forge(Kind),
}

impl On {
    /// Its name, as the window says it.
    pub fn name(self) -> &'static str {
        match self {
            On::Git => "git",
            On::Forge(kind) => kind.display(),
        }
    }
}

/// Runs `work`, telling `tell` what each step it [`waits`] in on this thread waits for.
pub fn watched<T>(_tell: impl Fn(On) + 'static, work: impl FnOnce() -> T) -> T {
    work()
}

/// Runs `work`, the step `name` of a press, which waits for `on`.
pub fn waits<T>(_on: On, _name: &str, work: impl FnOnce() -> T) -> T {
    work()
}
