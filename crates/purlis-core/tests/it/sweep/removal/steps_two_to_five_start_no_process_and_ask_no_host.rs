// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Steps 2 to 5 start no process and ask no host** (R-113; D7.8, C45): while the claims lock
//! is held, a process spy and the open-chat seam's host-call counter count nothing, though the
//! same scope counts both outside it; a registration git locked "for my own reasons" is kept
//! with that reason; an open marker already there refuses the mark.

use purlis_core::dispatchplace::OpenChats;
use purlis_core::forklock::counting;
use purlis_core::sweep::{FailWhy, Kept, Mark, Memory, Records, StepKind};

use super::super::super::support::{self, git};
use super::super::swept_with;
use super::{cut, every, folder, kinds_of, marked_by_another, you};

#[test]
fn steps_two_to_five_start_no_process_and_ask_no_host() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let done = cut(&f, "done");
    let mine = cut(&f, "mine");
    let at = mine.display().to_string();
    git(
        &f.clone,
        &["worktree", "lock", "--reason", "for my own reasons", &at],
    );
    let records = Memory::new().unwrap();

    let ((swept, said), tally) =
        counting::counted(|| swept_with(&f.plane, every(&f), you(), &records, &OpenChats::nobody));
    let said = format!("{}\n{swept:?}\n{tally:?}", said.join("\n"));

    // The spy: the window opened, and held no process start and no host call.
    assert!(tally.claims_windows >= 1, "the lock was taken: {said}");
    assert_eq!(tally.started_under_claims, 0, "{:?}", tally.programs);
    assert_eq!(tally.host_calls_under_claims, 0, "{said}");
    // The positive controls, in the same scope: both are counted outside the window.
    assert!(tally.started > 0, "{said}");
    assert!(tally.host_calls > 0, "{said}");
    assert!(!done.exists(), "{said}");
    assert!(
        swept.removed.iter().any(|line| line.piece == "done"),
        "{said}"
    );

    // A foreign lock keeps the folder, with its reason, and takes no mark.
    assert!(mine.is_dir(), "{said}");
    assert!(
        swept.kept.contains(&(
            folder(&f, "mine"),
            Kept::Locked(Some("for my own reasons".to_owned()))
        )),
        "{said}"
    );
    assert_eq!(kinds_of(&records, "mine"), [], "{said}");
}

#[test]
fn steps_two_to_five_refuse_a_folder_whose_open_marker_is_there() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let taken = cut(&f, "taken");
    let records = Memory::new().unwrap();
    // Another removal's mark, with its marker, before this run.
    let theirs = Mark {
        id: ulid::Ulid::from_parts(1_764_000_000_000, 9),
        folder: folder(&f, "taken"),
    };
    records.step(&theirs, marked_by_another(&theirs)).unwrap();
    assert!(records.being_removed(&folder(&f, "taken")).unwrap());

    let (swept, said) = swept_with(&f.plane, every(&f), you(), &records, &OpenChats::nobody);
    let said = format!("{}\n{swept:?}", said.join("\n"));

    assert!(taken.is_dir(), "{said}");
    assert!(swept.removed.is_empty(), "{said}");
    assert!(
        swept
            .failed
            .iter()
            .any(|(at, why)| at.piece == "taken" && why.why == FailWhy::InUse),
        "{said}"
    );
    // No mark of this run: only theirs.
    assert_eq!(kinds_of(&records, "taken"), [StepKind::Marked], "{said}");
}
