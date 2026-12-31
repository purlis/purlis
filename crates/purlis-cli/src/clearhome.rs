// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **`purlis clear-stopped-home`** (#10754): what the container that clears a stopped runner's
//! home runs, with that home where its runner has it. One look of the clearing the runner's own
//! host runs, at the end of which what went is deleted.

use std::path::PathBuf;
use std::process::ExitCode;

use purlis_core::dockerpool::clearing::{CLEARED_WITHIN, HomeCleared};

/// Clears this home, and says what it did in its last line. It fails where something it cleared
/// could not be deleted: the next clearing tries that again.
pub fn run() -> ExitCode {
    // No desktop may be left to end it, and the runner must not wait for it.
    std::thread::spawn(|| {
        std::thread::sleep(CLEARED_WITHIN);
        eprintln!("purlis: the clearing of this home took too long, so it stops here");
        std::process::exit(1);
    });
    let Some((config, projects)) = home() else {
        eprintln!("purlis: this home has no folder purlis keeps projects in");
        return ExitCode::FAILURE;
    };
    let looked = purlis_core::sweep::runner::look_at_a_stopped_home(config, projects);
    let said = HomeCleared {
        bytes: looked.cleared,
        more: looked.more,
        again: looked
            .again
            .and_then(|at| u64::try_from(at.as_second().saturating_add(1)).ok()),
    };
    println!("{}", said.line());
    if looked.undeleted {
        eprintln!("purlis: some of what was cleared could not be deleted");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

/// This home's config root, and the folder its project copies are in.
fn home() -> Option<(PathBuf, PathBuf)> {
    let data = purlis_core::datahome::root()
        .filter(|data| purlis_core::datahome::refusal(data).is_none())?;
    Some((
        purlis_core::machine::config_root()?,
        data.join(purlis_core::datahome::PROJECTS),
    ))
}
