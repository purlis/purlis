// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-576: a `delete_asked` mark is never finished while its entry exists** (design §3.5's
//! `delete_asked` row): a press that died after `delete_asked`, then recovery and a run. In the
//! trash or where it stood, the folder stays and the next press asks again. Gone, the removal is
//! ended as the person's, with the branch outcome its mark holds, or `kept`.

use std::panic::AssertUnwindSafe;
use std::path::PathBuf;
use std::sync::atomic::AtomicUsize;

use purlis_core::sweep::deleter::HeldWalk;
use purlis_core::sweep::{
    BranchFate, BranchOutcome, Memory, PlaceRoot, RemovedWhy, SetAsideWhy, Step, StepKind, Trigger,
};

use super::super::trash_path::a_crash_at_any_step_leaves_the_files_or_a_recoverable_mark::Crashing;
use super::super::trash_path::mark_of;
use super::super::trash_path::recovery_follows_its_table_row_for_row::{
    below_the_plane, in_place, recover, set_aside,
};
use super::super::trash_path::three_failed_roll_forwards_set_the_entry_aside::run;
use super::{Aside, aside};

/// The press of Delete it… on `at`, which dies just after its `delete_asked` line.
fn press_dies(at: &Aside<Memory>) {
    let asked = at.asked();
    let crashing = Crashing {
        inner: &at.records,
        after: 1,
        written: AtomicUsize::new(0),
    };
    let died = std::panic::catch_unwind(AssertUnwindSafe(|| {
        at.delete_through(&crashing, &HeldWalk::new(), &asked.seen)
    }));
    assert!(died.is_err(), "the press died");
    assert_eq!(at.kinds().last(), Some(&StepKind::DeleteAsked));
}

/// `done` set aside where it stands, by a removal that was to delete it there.
fn aside_in_place() -> Aside<Memory> {
    let (f, done, records, bench) = in_place();
    let mark = mark_of(&records, "done");
    let place = below_the_plane(&f, &done);
    let at = Aside {
        f,
        done,
        records,
        bench,
        mark,
    };
    at.step(set_aside(
        PlaceRoot::Plane,
        place,
        SetAsideWhy::ChangedAfterRemoval,
    ));
    at
}

#[test]
fn a_delete_asked_mark_is_never_finished_while_its_entry_exists() {
    purlis_core::unsteered!();

    for standing in [false, true] {
        let at = if standing {
            aside_in_place()
        } else {
            aside(SetAsideWhy::ChangedAfterRemoval)
        };
        let folder: PathBuf = if standing {
            at.done.clone()
        } else {
            at.entry()
        };
        press_dies(&at);
        let before = at.kinds();
        recover(&at.f, &at.records, &at.bench);
        run(&at.f, &at.records, &at.bench, Trigger::ProjectOpened);
        assert_eq!(at.kinds(), before, "in place {standing}: nothing finished");
        assert!(folder.join("README.md").is_file(), "in place {standing}");

        // The next press asks again, from the walk recovery made.
        let asked = at.question().expect("recovery walked it");
        assert_eq!(at.delete(&asked.seen), Ok(()), "in place {standing}");
        assert!(!folder.exists(), "in place {standing}");
        assert_eq!(at.kinds().last(), Some(&StepKind::Deleted));
        assert_eq!(at.records.lines().len(), 1, "in place {standing}");
    }

    // Gone: ended as the person's, its branch as the mark holds it.
    for (held, fate) in [
        (None, BranchFate::Kept),
        (Some(BranchOutcome::Deleted), BranchFate::Deleted),
    ] {
        let at = aside(SetAsideWhy::ChangedAfterRemoval);
        if let Some(fate) = held {
            at.step(Step::Branch { fate, why: None });
            at.sets_aside(SetAsideWhy::ChangedAfterRemoval);
        }
        press_dies(&at);
        std::fs::remove_dir_all(at.entry()).unwrap();
        recover(&at.f, &at.records, &at.bench);
        assert_eq!(at.kinds().last(), Some(&StepKind::Deleted), "{held:?}");
        assert!(!at.registered(), "{held:?}");
        let lines = at.records.lines();
        assert_eq!(lines.len(), 1, "{held:?}");
        assert_eq!(lines[0].why, RemovedWhy::YouRemoved, "{held:?}");
        assert_eq!(lines[0].branch, fate, "{held:?}");
        assert!(at.branch_stands(), "recovery deletes no branch");
    }
}
