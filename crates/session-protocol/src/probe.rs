// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A Probe on a pool's runner** (1.108, #8288, ADR 0128 as amended 2026-12-05): a program the
//! runner composes to prove a chat's forge calls go through the desktop's route, judged by its
//! exit code alone. Nothing it prints is read (ADR 0076). The runner's script exits with these
//! codes and the desktop reads them, so both take them from here.

use crate::session::Exit;
use crate::version::Version;

/// Both of its calls went through: `gh` reached the forge, and git's dry-run push was accepted.
pub const PASSED: i32 = 0;

/// `gh api user` failed: the forge did not take the person's sign-in through the route.
pub const GH_FAILED: i32 = 10;

/// `gh` went through, but git's dry-run push to the one repository the Probe's route records did
/// not.
pub const PUSH_FAILED: i32 = 20;

/// The Probe could not be set up on the runner: the temporary repository its push is made from
/// was not made, so neither `gh` nor `git push` was tried by it, and the forge is not at fault.
pub const NOT_SET_UP: i32 = 30;

/// **What a Probe's end says** (#8288, PR 2): read from its exit alone, never from anything it
/// printed (ADR 0076).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reading {
    /// Both calls went through.
    Passed,
    /// `gh` did not reach the forge, and the push was not tried.
    GhFailed,
    /// `gh` went through, and the push did not.
    PushFailed,
    /// The check could not be set up on the runner, so neither call was tried.
    NotSetUp,
    /// It ended some other way, with another code or a signal: a kill, a time out, a runner that
    /// went. Never a pass, and never a failure of the forge.
    DidNotFinish,
}

/// How one of a Probe's two lines came out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Line {
    Passed,
    Failed,
    /// It was not tried, so it is neither a pass nor a failure.
    NotChecked,
}

/// **Reads a Probe's `exit`**: only its own codes ([`PASSED`], [`GH_FAILED`], [`PUSH_FAILED`],
/// [`NOT_SET_UP`]) say anything of the forge. Any other code, and any signal, is a Probe that
/// did not finish.
pub fn read(exit: &Exit) -> Reading {
    match exit {
        Exit::Code(code) if i32::try_from(*code) == Ok(PASSED) => Reading::Passed,
        Exit::Code(code) if i32::try_from(*code) == Ok(GH_FAILED) => Reading::GhFailed,
        Exit::Code(code) if i32::try_from(*code) == Ok(PUSH_FAILED) => Reading::PushFailed,
        Exit::Code(code) if i32::try_from(*code) == Ok(NOT_SET_UP) => Reading::NotSetUp,
        Exit::Code(_) | Exit::Signal(_) => Reading::DidNotFinish,
    }
}

impl Reading {
    /// The `gh` line: passed wherever the script went on past it, since it runs `gh` first, so
    /// where the push was tried or the script could not be set up.
    pub fn gh(self) -> Line {
        match self {
            Reading::Passed | Reading::PushFailed | Reading::NotSetUp => Line::Passed,
            Reading::GhFailed => Line::Failed,
            Reading::DidNotFinish => Line::NotChecked,
        }
    }

    /// The `git push` line: not tried where `gh` failed first.
    pub fn push(self) -> Line {
        match self {
            Reading::Passed => Line::Passed,
            Reading::PushFailed => Line::Failed,
            Reading::GhFailed | Reading::NotSetUp | Reading::DidNotFinish => Line::NotChecked,
        }
    }
}

/// **The version whose host composes a Probe** ([`crate::session::ProgramKind::Probe`],
/// [`crate::session::StartProgram::probe_clone`]): a host before cannot read the kind, so a
/// desktop sends a Probe only to a host at or past it, and says itself that the runner's purlis
/// is older.
pub const PROBES_FORGE: Version = Version {
    major: 1,
    minor: 108,
};

/// **Why a start that is not a Probe is refused where it names a Probe's clone**
/// ([`crate::session::StartProgram::probe_clone`]), whatever its kind: only a Probe pushes from
/// one.
pub const NOT_A_PROBE_WITH_A_CLONE: &str = "only a forge check names a clone to push from, and \
     this start is not one, so nothing was started.";
