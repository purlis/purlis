// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-151: recovery leaves a mark whose lock another holds** (A4.2, #8160, D28.34): a deleting
//! child that outlived its app holds its mark's lock while it works, so the next app's recovery
//! reads the mark as theirs and touches nothing: its entry stays in the trash and no line is
//! written. Once the lock is let go, the next recovery settles it.

use purlis_core::sweep::{Records, Recovered, StepKind};

use super::kinds_of;
use super::recovery_follows_its_table_row_for_row::{crashed, recover};

#[test]
fn recovery_leaves_a_live_child_s_mark() {
    purlis_core::unsteered!();
    // The run died after its rename: the folder is in the trash, its mark at `marked`.
    let (f, done, records, bench) = crashed(true);
    let (mark, _) = records.steps().into_iter().next().unwrap();
    let entry = bench.entry(mark.id, "done");
    let child = records.lock_mark(&mark).unwrap().expect("free");

    assert_eq!(recover(&f, &records, &bench), Recovered::default());
    assert!(entry.join("README.md").is_file(), "the child's entry stays");
    assert!(!done.exists());
    assert_eq!(kinds_of(&records, "done"), [StepKind::Marked]);

    drop(child);
    let settled = recover(&f, &records, &bench);
    assert_eq!(settled.settled, [mark.id.to_string()]);
    assert!(done.join("README.md").is_file(), "put back once it is free");
}
