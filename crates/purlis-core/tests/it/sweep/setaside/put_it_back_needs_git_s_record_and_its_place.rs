// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-122: Put it back needs git's record and its place** (design §3.4, *Set aside*): the record
//! as it was when the folder moved puts it back and ends the mark `released`. Gone, changed, or
//! after `removed`, it is refused with what to do instead; with something at its place, it says so.

use purlis_core::sweep::setaside::Stop;
use purlis_core::sweep::{FailWhy, SetAsideWhy, Step, StepKind};

use super::super::manifest::{locked_by_purlis, record_of};
use super::{Aside, aside};

const DELETE_IT: &str =
    "purlis cannot put this folder back: git no longer has its record. Delete it, then restore it.";
const FINISH_IT: &str = "purlis cannot put this folder back: git no longer has its record. Finish \
                         removing it, then restore it.";

/// Put it back is refused with `words`, and the folder stays where it is, set aside.
fn refused<R: purlis_core::sweep::Records>(at: &Aside<R>, words: &str) {
    let before = at.kinds();
    let said = at.put_back().expect_err("refused");
    assert_eq!(said.in_window(), words);
    assert!(at.entry().join("README.md").is_file(), "it stays");
    assert!(!at.done.exists());
    assert_eq!(at.kinds(), before, "nothing is written");
}

#[test]
fn put_it_back_needs_git_s_record_and_its_place() {
    purlis_core::unsteered!();

    // The record intact: back at its place, unlocked, `released`.
    let at = aside(SetAsideWhy::ChangedAfterRemoval);
    assert!(locked_by_purlis(&at.f, "done"));
    assert_eq!(at.put_back(), Ok(()));
    assert!(at.done.join("README.md").is_file(), "it is back");
    assert!(!at.entry().exists());
    assert_eq!(at.kinds().last(), Some(&StepKind::Released));
    assert!(at.registered() && !locked_by_purlis(&at.f, "done"));

    // The record gone, by why it was set aside.
    let at = aside(SetAsideWhy::CouldNotFinish(FailWhy::GitBusy));
    at.record_goes();
    refused(&at, FINISH_IT);
    let at = aside(SetAsideWhy::ChangedAfterRemoval);
    at.record_goes();
    refused(&at, DELETE_IT);

    // The record changed since the folder moved.
    let at = aside(SetAsideWhy::ChangedAfterRemoval);
    std::fs::write(record_of(&at.f, "done").join("ORIG_HEAD"), "0000\n").unwrap();
    refused(&at, DELETE_IT);

    // After `removed`, whatever git lists.
    let at = aside(SetAsideWhy::ChangedAfterRemoval);
    at.step(Step::Removed {
        ts: "2025-11-24T16:00:00Z".to_owned(),
    });
    at.sets_aside(SetAsideWhy::ChangedAfterRemoval);
    refused(&at, DELETE_IT);

    // Something at its place.
    let at = aside(SetAsideWhy::ChangedAfterRemoval);
    std::fs::create_dir_all(&at.done).unwrap();
    std::fs::write(at.done.join("theirs.md"), "theirs\n").unwrap();
    let said = at.put_back();
    assert!(
        matches!(said, Err(Stop::Failed(FailWhy::PlaceTaken(_)))),
        "{said:?}"
    );
    assert!(at.done.join("theirs.md").is_file(), "theirs is left");
    assert!(at.entry().join("README.md").is_file());
    assert_eq!(at.kinds().last(), Some(&StepKind::SetAside));
}
