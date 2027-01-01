// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-125: Delete it… deletes only what it showed** (design §3.4, *Set aside*): a change after
//! the question refuses the press and deletes nothing. A clean press writes `delete_asked` before
//! its first unlink, then ends the removal as the person's: its registration cleared, its branch
//! kept, one Removed line and one line in the piece log. What a delete already took is not listed.

use std::panic::AssertUnwindSafe;
use std::sync::atomic::AtomicUsize;

use purlis_core::sweep::deleter::HeldWalk;
use purlis_core::sweep::setaside::Stop;
use purlis_core::sweep::{BranchFate, RemovedWhy, SetAsideWhy, Step, StepKind};

use super::super::trash_path::a_crash_at_any_step_leaves_the_files_or_a_recoverable_mark::Crashing;
use super::aside;

#[test]
fn delete_it_deletes_only_what_it_showed() {
    purlis_core::unsteered!();

    // A file added after the question.
    let at = aside(SetAsideWhy::ChangedAfterRemoval);
    let asked = at.asked();
    std::fs::write(at.entry().join("late.md"), "new work\n").unwrap();
    assert_eq!(at.delete(&asked.seen), Err(Stop::Changed));
    assert!(at.entry().join("README.md").is_file());
    assert!(at.entry().join("late.md").is_file());
    assert_eq!(at.kinds().last(), Some(&StepKind::SetAside), "unwritten");
    // The next question shows it, and its yes deletes it.
    let asked = at.question().expect("walked again by the press");
    assert_eq!(asked.changed, ["late.md"]);
    assert_eq!(at.delete(&asked.seen), Ok(()));
    assert!(!at.entry().exists());

    // The line is written before the first unlink: a press that dies just after it took nothing.
    let at = aside(SetAsideWhy::ChangedAfterRemoval);
    let asked = at.asked();
    let crashing = Crashing {
        inner: &at.records,
        after: 1,
        written: AtomicUsize::new(0),
    };
    let died = std::panic::catch_unwind(AssertUnwindSafe(|| {
        at.delete_through(&crashing, &HeldWalk::new(), &asked.seen)
    }));
    assert!(died.is_err(), "the press died after its first line");
    assert_eq!(at.kinds().last(), Some(&StepKind::DeleteAsked));
    assert!(at.entry().join("README.md").is_file());

    // A clean press.
    let at = aside(SetAsideWhy::ChangedAfterRemoval);
    let asked = at.asked();
    assert_eq!(asked.changed, [] as [String; 0]);
    assert_eq!(asked.said, None);
    assert!(asked.bytes.is_some_and(|bytes| bytes > 0), "{asked:?}");
    assert!(at.registered());
    assert_eq!(at.delete(&asked.seen), Ok(()));
    assert!(!at.entry().exists(), "deleted");
    assert_eq!(
        at.kinds()[3..],
        [
            StepKind::DeleteAsked,
            StepKind::Branch,
            StepKind::Removed,
            StepKind::Deleted
        ]
    );
    assert!(!at.registered(), "its registration is cleared");
    assert!(at.branch_stands(), "its branch is kept");
    let lines = at.records.lines();
    assert_eq!(lines.len(), 1, "one Removed line");
    assert_eq!(lines[0].why, RemovedWhy::YouRemoved);
    assert_eq!(lines[0].branch, BranchFate::Kept);
    assert_eq!(at.logged(), 1, "one line in the piece log");

    // A delete that took part of it before it was set aside: what is missing is not listed.
    let at = aside(SetAsideWhy::ChangedAfterRemoval);
    at.step(Step::Deleting {
        ts: "2025-11-24T16:00:00Z".to_owned(),
    });
    at.sets_aside(SetAsideWhy::ChangedAfterRemoval);
    std::fs::remove_file(at.entry().join("README.md")).unwrap();
    std::fs::write(at.entry().join("late.md"), "new work\n").unwrap();
    assert_eq!(at.asked().changed, ["late.md"]);
}
