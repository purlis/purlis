// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **An unreadable mark reads Removing, and nothing is written** (F1.2, R-033; review of
//! #8604): a mark whose whole line does not parse, but whose first line names its folder, is
//! an open removal as far as the Repos view knows. Its folder reads Removing, never Finished
//! and never Due, so no list offers it; the read appends nothing.

use std::io::Write as _;

use purlis_core::reposmodel::{self, Facts, FolderState, Marked, Reading};
use purlis_core::sweep::{Records, Removal};

use super::{WS, mark, marked, state};

#[test]
fn an_unreadable_mark_reads_removing_and_nothing_is_written() {
    purlis_core::unsteered!();
    let (s, volume) = state();
    let m = mark("fix-garbled", 1);
    s.records.step(&m, marked(&m, 1)).unwrap();
    let file = s.records.file_of(m.id);
    std::fs::OpenOptions::new()
        .append(true)
        .open(&file)
        .unwrap()
        .write_all(b"garbage\n")
        .unwrap();
    let (lines, syncs) = (std::fs::read(&file).unwrap(), volume.syncs());

    let open = s.records.view_marks(WS).unwrap();

    let unknown = Marked {
        by_you: false,
        set_aside: None,
        path_gone: false,
    };
    assert_eq!(open, [(m.folder.clone(), unknown.clone())]);
    // Its folder's commits reached its base: still Removing, never Finished.
    let facts = Facts {
        reading: Some(Reading {
            finished: Some(Removal::Due),
            kept: vec![],
        }),
        mark: Some(unknown),
        ..Facts::default()
    };
    assert_eq!(
        reposmodel::state(&facts),
        FolderState::Removing { by_you: false }
    );
    assert_eq!(
        std::fs::read(&file).unwrap(),
        lines,
        "the read appends no line"
    );
    assert_eq!(volume.syncs(), syncs, "and the records write nothing");
}
