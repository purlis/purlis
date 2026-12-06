// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A Probe on a pool's runner** (1.108, #8288, ADR 0128 as amended 2026-12-05): a program the
//! runner composes to prove a chat's forge calls go through the desktop's route, judged by its
//! exit code alone. Nothing it prints is read (ADR 0076). The runner's script exits with these
//! codes and the desktop reads them, so both take them from here.

use crate::version::Version;

/// Both of its calls went through: `gh` reached the forge, and git's dry-run push was accepted.
pub const PASSED: i32 = 0;

/// `gh api user` failed: the forge did not take the person's sign-in through the route.
pub const GH_FAILED: i32 = 10;

/// `gh` went through, but git's dry-run push to the one repository the Probe's route records did
/// not.
pub const PUSH_FAILED: i32 = 20;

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
