// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A sibling another removal is taking is read as going, not unread** (#8967): a Remove of
//! `done` reads every folder of its workspace for links into it, and meets `going`, which a
//! second removal of the same clone is deleting under it: git can no longer read it. Where that
//! removal's open mark is past its `git_removing` line, after which its folder may be gone,
//! `going` links nowhere and `done` goes. Where its mark is not past that line, or there is no
//! mark, a folder git cannot read may still link in, and `done` is kept (fail closed). So too
//! where the mark is no longer a live removal that owns the place: a removal that crashed (its
//! lock free), or one past `removed`, after which `going` may have been cut again at the same
//! place, with a chat in it.

use purlis_core::dispatchplace::OpenChats;
use purlis_core::sweep::{Kept, Mark, Memory, Records, Scope, Step};

use super::super::super::support;
use super::super::swept_with;
use super::{cut, folder, marked_by_another, you};

/// How far another removal of `going` has got.
#[derive(Clone, Copy, Debug)]
enum Taking {
    /// Its folder is being deleted: its mark is past `git_removing`.
    PastGitRemoving,
    /// Only marked: its folder is whole as far as that removal knows.
    OnlyMarked,
    /// No removal has it.
    Nobody,
    /// A removal crashed past `git_removing` long enough ago that no run retries it (past
    /// `keep_for`): its mark is open, its lock free, and `going` is a folder cut again at the
    /// place.
    CrashedPastGitRemoving,
    /// A removal past `removed`, its lock still held: the place is no longer its own.
    PastRemoved,
}

/// A Remove of `done` beside `going`, which git cannot read (its `.git` names no record), as
/// `taking` has it: whether `done` went, and what was said.
fn removing_beside(taking: Taking) -> (bool, String) {
    let f = support::plane_with_clone("api");
    cut(&f, "done");
    let going = cut(&f, "going");
    std::fs::write(going.join(".git"), "gitdir: /nowhere/at/all\n").unwrap();
    let records = Memory::new().unwrap();
    // A crashed mark's retries ended with its keep window, so the run's own settling leaves it
    // open: 2025-09-16, more than 30 days before the run (`RUN_AT`, 2025-11-24).
    let at = match taking {
        Taking::CrashedPastGitRemoving => 1_758_000_000_000,
        _ => 1_795_943_523_000,
    };
    let mark = Mark {
        id: ulid::Ulid::from_parts(at, 1),
        folder: folder(&f, "going"),
    };
    // The other removal's mark lock, held by it all through, as a removal in flight holds it.
    let mut _held = None;
    if !matches!(taking, Taking::Nobody) {
        _held = Some(records.lock_mark(&mark).unwrap().expect("the lock is free"));
        records.step(&mark, marked_by_another(&mark)).unwrap();
    }
    if !matches!(taking, Taking::Nobody | Taking::OnlyMarked) {
        let ts = "2026-11-29T09:12:04Z".to_owned();
        records.step(&mark, Step::GitRemoving { ts }).unwrap();
    }
    if matches!(taking, Taking::PastRemoved) {
        let ts = "2026-11-29T09:12:05Z".to_owned();
        records.step(&mark, Step::Removed { ts }).unwrap();
    }
    if matches!(taking, Taking::CrashedPastGitRemoving) {
        // The removal stopped: its lock went with its process.
        _held = None;
    }
    let (swept, said) = swept_with(
        &f.plane,
        Scope::Folders(vec![folder(&f, "done")]),
        you(),
        &records,
        &OpenChats::nobody,
    );
    let said = format!("{taking:?}: {}\n{swept:?}", said.join("\n"));
    assert!(swept.failed.is_empty(), "{said}");
    let went = swept.removed.iter().any(|line| line.piece == "done");
    if !went {
        let unread = swept.kept.iter().any(|(kept, why)| {
            kept.piece == "done"
                && matches!(why, Kept::Not(_))
                && format!("{why:?}").contains("api · going")
        });
        assert!(unread, "kept as unread, naming `going`: {said}");
    }
    (went, said)
}

#[test]
fn a_sibling_another_removal_is_taking_is_read_as_going() {
    purlis_core::unsteered!();
    let (went, said) = removing_beside(Taking::PastGitRemoving);
    assert!(went, "{said}");
}

#[test]
fn a_crashed_removal_s_mark_does_not_make_a_re_cut_sibling_going() {
    purlis_core::unsteered!();
    let (went, said) = removing_beside(Taking::CrashedPastGitRemoving);
    assert!(!went, "{said}");
}

#[test]
fn a_mark_past_removed_does_not_make_the_sibling_at_its_place_going() {
    purlis_core::unsteered!();
    let (went, said) = removing_beside(Taking::PastRemoved);
    assert!(!went, "{said}");
}

#[test]
fn a_sibling_git_cannot_read_and_nobody_is_taking_still_keeps_it() {
    purlis_core::unsteered!();
    for taking in [Taking::OnlyMarked, Taking::Nobody] {
        let (went, said) = removing_beside(taking);
        assert!(!went, "{said}");
    }
}
