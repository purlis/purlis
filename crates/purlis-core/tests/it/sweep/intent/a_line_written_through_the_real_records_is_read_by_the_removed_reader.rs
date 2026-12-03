// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A Removed line written through the real records is read by R1.1's reader** (B-3): the
//! mark's `marked` names its workspace, the line lands in that workspace's month file, and the
//! reader returns it. A line whose mark cannot be read is not written.

use purlis_core::sweep::removed::Removed;
use purlis_core::sweep::{BranchFate, Records, Step};

use super::{WS, mark, marked, state};

#[test]
fn a_line_written_through_the_real_records_is_read_by_the_removed_reader() {
    purlis_core::unsteered!();
    let (s, _) = state();
    let m = mark("fix-a", 1);
    let first = marked(&m, 1);
    s.records.step(&m, first.clone()).unwrap();
    let Step::Marked(marked) = first else {
        unreachable!()
    };
    let line = marked.removed_line(m.id, BranchFate::Deleted);
    s.records.removed(&line).unwrap();

    let read = Removed::at(&s.state)
        .read(
            WS,
            "2026-11-30T00:00:00Z".parse().unwrap(),
            purlis_core::sweep::Limits::default().keep_for,
        )
        .unwrap();
    assert_eq!(read.unreadable, 0);
    assert_eq!(read.entries.len(), 1);
    let entry = &read.entries[0];
    assert_eq!(
        (entry.id, &entry.piece, entry.branch, entry.checkout_bytes),
        (m.id, &line.piece, BranchFate::Deleted, 412_000_000)
    );

    // A line of a mark that is not there is refused, and nothing is written.
    let stray = mark("fix-b", 2);
    let Step::Marked(other) = super::marked(&stray, 1) else {
        unreachable!()
    };
    assert!(
        s.records
            .removed(&other.removed_line(stray.id, BranchFate::Kept))
            .is_err()
    );
    let read = Removed::at(&s.state)
        .read(
            WS,
            "2026-11-30T00:00:00Z".parse().unwrap(),
            purlis_core::sweep::Limits::default().keep_for,
        )
        .unwrap();
    assert_eq!(read.entries.len(), 1);
}
