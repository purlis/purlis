// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A run reads every workspace's open marks in one scan** (#8803, R-033): a mark this app did
//! not see written, an earlier launch's or another process's, is heard as the run begins, once
//! recovery has settled what it settles. One scan of the marks serves all the run's workspaces,
//! never one a workspace.

use std::sync::Arc;

use purlis_core::forge::budget::VirtualClock;
use purlis_core::forklock::counting;
use purlis_core::sweep::intent::StateRecords;
use purlis_core::sweep::sweeper::Sweeper;
use purlis_core::sweep::{Folder, Mark, Records};

use super::super::intent::marked;
use super::{Asked, recording};

#[cfg(unix)]
#[test]
fn a_run_reads_every_workspace_s_open_marks_in_one_scan() {
    purlis_core::unsteered!();
    let plane = tempfile::tempdir().unwrap();
    for ws in ["alpha", "beta"] {
        std::fs::create_dir_all(plane.path().join("workspaces").join(ws)).unwrap();
    }
    let state = tempfile::tempdir().unwrap();
    let records = StateRecords::at(state.path());
    let folder = |ws: &str| Folder {
        ws: ws.to_owned(),
        repo: "api".to_owned(),
        piece: "one".to_owned(),
    };
    for (n, ws) in [(1, "alpha"), (2, "beta")] {
        let m = Mark {
            id: ulid::Ulid::from_parts(1_795_943_523_000, n),
            folder: folder(ws),
        };
        records.step(&m, marked(&m, 1)).unwrap();
    }
    let clock = Arc::new(VirtualClock::new(1_764_000_000_000, 0));
    let scope = counting::counted(counting::carried).0;
    let sweeper = Sweeper::start_counted(
        recording(plane.path(), state.path(), &clock, &Asked::default()),
        scope.clone(),
    )
    .expect("it starts");
    clock.until_waiting(1);

    let open: Vec<Folder> = sweeper.seen().marks.into_keys().collect();
    assert_eq!(open, [folder("alpha"), folder("beta")], "both are heard");
    assert_eq!(
        scope.snapshot().mark_scans,
        1,
        "one scan for the open run's two workspaces"
    );
    drop(sweeper);
}
