// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-152 and R-528, the copy's half** (A4.2b, #8160; D28.38 as amended): a copied project
//! starts with none of the removal records, but its clones carry git's registration locks, each
//! naming the original's mark. Recovery in the copy takes off a lock whose mark it holds no
//! record of, where it can take that mark's lock; one whose mark it does hold stays the mark's,
//! and one whose mark's lock another holds stays too, since that removal may be under way.

use purlis_core::sweep::{Memory, Records};

use super::super::manifest::locked_by_purlis;
use super::recovery_follows_its_table_row_for_row::{crashed, recover_before_a_run};

#[test]
fn a_copy_s_recovery_unlocks_a_registration_locked_for_a_mark_it_does_not_hold() {
    purlis_core::unsteered!();
    // A run that died before its rename: git's registration is locked for its mark, and its
    // records hold the mark at `marked`.
    let (f, done, original, bench) = crashed(false);
    let (mark, _) = original.steps().into_iter().next().expect("the mark");

    // The copy's records hold no mark, and another process holds the mark's lock: it stays.
    let copy = Memory::new().unwrap();
    let held = Records::lock_mark(&copy, &mark).unwrap().expect("the lock");
    recover_before_a_run(&f, &copy, &bench);
    assert!(
        locked_by_purlis(&f, "done"),
        "a lock whose mark another holds stays"
    );
    drop(held);

    // Its lock free and no record of it here: taken off.
    recover_before_a_run(&f, &copy, &bench);
    assert!(
        !locked_by_purlis(&f, "done"),
        "a copy's registration locked for a mark it does not hold is unlocked"
    );
    assert!(done.is_dir(), "the folder itself is untouched");
    assert!(
        copy.steps().is_empty(),
        "nothing is written for a mark it does not hold"
    );
}
