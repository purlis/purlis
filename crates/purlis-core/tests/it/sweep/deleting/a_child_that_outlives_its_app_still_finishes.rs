// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **B-3: a child whose app has quit, or one the person's terminal starts with no app open,
//! finishes**: the run that handed the mark on is over and dropped, no app answers anywhere,
//! and the child, given the mark's id and the data home, takes the lock, deletes the entry and
//! writes `deleted`.

use purlis_core::sweep::{Ended, StepKind};

use super::Bench;

#[test]
fn a_child_that_outlives_its_app_still_finishes() {
    purlis_core::unsteered!();
    let bench = Bench::new(&["done"]);
    let mark = {
        // The app's run: it removes, hands the mark on, and is gone.
        let (swept, mark) = bench.remove("done");
        assert_eq!(swept.removed.len(), 1);
        mark
    };
    let out = bench.child(mark);
    assert!(matches!(out.ended, Some(Ended::Deleted(_))), "{out:?}");
    assert!(!bench.entry(mark, "done").exists());
    assert_eq!(bench.kinds(mark).last(), Some(&StepKind::Deleted));
}
