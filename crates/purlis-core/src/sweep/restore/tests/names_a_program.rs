// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A clone whose own configuration names a program** (B-9, B-14): no step here that runs git as
//! the person runs it. The broker refuses a clone with a filter of its own; a file system monitor
//! and a hooks folder it lets through, each replaced on the command line of every git it clears.

use super::*;
use crate::sweep::restore::{finish, folder_recut};

/// One row per command, or step of one, that runs git as the person.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Row {
    /// A Restore on a branch that was kept, or deleted.
    Restore(How),
    /// Steps 6 to 8, in a folder that is there again.
    Finish,
    /// New folder, of a gone folder git still lists.
    Recut,
}

#[test]
fn a_restore_into_a_repository_that_names_a_program_runs_none() {
    for row in [
        Row::Restore(How::Kept),
        Row::Restore(How::Deleted),
        Row::Finish,
        Row::Recut,
    ] {
        for key in ["core.fsmonitor", "filter.x.smudge", "core.hooksPath"] {
            runs_none(row, key);
        }
    }
}

fn runs_none(row: Row, key: &str) {
    let case = format!("{row:?}, {key}");
    let fx = a_plane();
    let id = match row {
        Row::Restore(how) => fx.removed("fix-a", how, 1).0,
        Row::Finish => {
            let (id, _) = fx.removed("fix-a", How::Kept, 1);
            fx.restore(id).expect("restored");
            id
        }
        Row::Recut => {
            fx.cut("fix-a");
            std::fs::remove_dir_all(fx.place("fix-a")).unwrap();
            ulid::Ulid::nil()
        }
    };
    let marker = fx.plane.join("ran");
    let script = fx.plane.join("program.sh");
    std::fs::write(
        &script,
        format!("#!/bin/sh\ntouch '{}'\ncat\n", marker.display()),
    )
    .unwrap();
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let hooks = fx.plane.join("hooks");
    std::fs::create_dir_all(&hooks).unwrap();
    std::fs::copy(&script, hooks.join("post-checkout")).unwrap();
    let value = if key == "core.hooksPath" {
        &hooks
    } else {
        &script
    };
    let listed = fx.listed();
    assert!(testgit::run(&fx.clone, &["config", key, value.to_str().unwrap()]).ok());
    let cleared = crate::gitbroker::checked_repo(&fx.clone).map(|_| ());
    let refuses = key == "filter.x.smudge";
    assert_eq!(cleared.is_err(), refuses, "{case}: {cleared:?}");

    let with = Standing::Sweeps;
    let with = fx.with(&with);
    let said = match row {
        Row::Restore(_) => fx.restore(id).map(|_| ()),
        Row::Finish => {
            let line = super::super::line_of(&with, &fx.state, WS, id).expect("its line");
            finish(&with, &line)
        }
        Row::Recut => folder_recut(&with, WS, REPO, "fix-a").map(|_| ()),
    };

    assert_eq!(
        said,
        cleared.map_err(|why| RestoreStop::Refused { why }),
        "{case}"
    );
    assert!(!marker.exists(), "{case}: no program ran");
    // Read without the setting, which would run the program here.
    assert!(testgit::run(&fx.clone, &["config", "--unset-all", key]).ok());
    if !refuses {
        assert!(fx.place("fix-a").exists(), "{case}: the folder is back");
        return;
    }
    assert_eq!(fx.listed(), listed, "{case}: nothing was checked out");
    if row != Row::Finish {
        assert!(!fx.place("fix-a").exists(), "{case}");
    }
}

/// Only in the breaks round: the named test stops at its first row.
#[test]
fn breaks_round_the_finish_row_alone() {
    runs_none(Row::Finish, "filter.x.smudge");
}

#[test]
fn breaks_round_the_recut_row_alone() {
    runs_none(Row::Recut, "core.hooksPath");
}
