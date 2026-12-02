// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A crash or a full disk after git removes the folder is rolled forward** (design §3.4, *A
//! full disk*): each removal writes `git_removing` before git acts. A run that stops between
//! the act and its `branch` line leaves a mark that recovery never releases, and the next run
//! that takes the mark's lock finishes it with its Removed line written once. Where
//! `git_removing` itself cannot be written, nothing is removed. This covers the sweep's
//! removal on the fake records, and the terminal's on the project's real records. A chat's
//! brokered removal ends through the terminal's `Marking`, so the same roll-forward covers it.

use std::os::unix::fs::PermissionsExt;

use purlis_core::dispatchplace::OpenChats;
use purlis_core::sweep::intent::{self, MarkFile, StateRecords};
use purlis_core::sweep::removed::Removed;
use purlis_core::sweep::{FailWhy, Limits, Memory, StepKind};

use super::super::super::support::{self, Fixture};
use super::super::swept_with;
use super::{cut, every, folder, kinds_of, marks_of, removed_in_piece_log, you};

/// The writes of one folder's removal, counted from 1: `marked` (1), its marker (2),
/// `git_removing` (3), `branch` (4).
const GIT_REMOVING: usize = 3;
const BRANCH: usize = 4;

/// The sweep's own time in these tests, never the clock's.
fn at() -> jiff::Timestamp {
    jiff::Timestamp::from_second(1_764_000_000).unwrap()
}

/// The steps the project's real records hold of mark `id`.
fn steps_in_state(f: &Fixture, id: ulid::Ulid) -> Vec<StepKind> {
    let state = purlis_core::appstate::dir(&f.plane).expect("the state");
    match StateRecords::at(&state).read(id).unwrap() {
        Some(MarkFile::Lines(lines)) => lines.iter().map(|l| l.step.kind()).collect(),
        other => panic!("{other:?}"),
    }
}

/// The Removed lines the project's real records hold of `piece`.
fn lines_in_state(f: &Fixture, piece: &str) -> usize {
    let state = purlis_core::appstate::dir(&f.plane).expect("the state");
    Removed::at(&state)
        .read(&f.ws, at(), Limits::default().keep_for)
        .unwrap()
        .entries
        .iter()
        .filter(|e| e.piece == piece)
        .count()
}

/// The terminal's `purlis worktree remove --delete-branch` of `piece`, run through `marking`.
fn terminal_removes(f: &Fixture, piece: &str) -> u8 {
    purlis_core::piececmd::remove(
        &f.plane,
        &f.ws,
        &f.repo,
        piece,
        false,
        true,
        purlis_core::finished::merged::Forge::none(),
        &mut |_| {},
    )
}

#[test]
fn a_crash_or_a_full_disk_after_git_removes_the_folder_is_rolled_forward() {
    purlis_core::unsteered!();
    // The sweep's: the `branch` line fails, as a process that died there, and as a full disk.
    for (seam, full) in [("a crash", false), ("a full disk", true)] {
        let f = support::plane_with_clone("api");
        let done = cut(&f, "done");
        let records = if full {
            Memory::full_disk_at(BRANCH)
        } else {
            Memory::failing_write_at(BRANCH)
        }
        .unwrap();
        let (first, said) = swept_with(&f.plane, every(&f), you(), &records, &OpenChats::nobody);
        let said = format!("{seam}: {}\n{first:?}", said.join("\n"));
        assert!(!done.exists(), "{said}");
        let failed: Vec<_> = first
            .failed
            .iter()
            .filter(|(at, _)| at.piece == "done")
            .collect();
        assert_eq!(failed.len(), 1, "{said}");
        if full {
            assert_eq!(failed[0].1.why, FailWhy::DiskFull, "{said}");
        }

        records.heal();
        let (again, more) = swept_with(&f.plane, every(&f), you(), &records, &OpenChats::nobody);
        let said = format!("{said}\nthen: {}\n{again:?}", more.join("\n"));
        assert_eq!(marks_of(&records, "done").len(), 1, "{said}");
        assert_eq!(
            kinds_of(&records, "done"),
            [
                StepKind::Marked,
                StepKind::GitRemoving,
                StepKind::Branch,
                StepKind::Removed
            ],
            "{said}"
        );
        assert_eq!(
            records.lines().iter().filter(|l| l.piece == "done").count(),
            1,
            "{said}"
        );
        assert_eq!(removed_in_piece_log(&f, "done").len(), 1, "{said}");
        assert!(
            !records.markers().contains_key(&folder(&f, "done")),
            "{said}"
        );
    }

    // The sweep's, its `git_removing` line refused by a full disk: nothing is removed.
    let f = support::plane_with_clone("api");
    let done = cut(&f, "done");
    let records = Memory::full_disk_at(GIT_REMOVING).unwrap();
    let (first, said) = swept_with(&f.plane, every(&f), you(), &records, &OpenChats::nobody);
    let said = format!("{}\n{first:?}", said.join("\n"));
    assert!(done.is_dir(), "{said}");
    assert_eq!(kinds_of(&records, "done"), [StepKind::Marked], "{said}");
    assert!(records.lines().is_empty(), "{said}");
    assert!(
        first
            .failed
            .iter()
            .any(|(at, failure)| at.piece == "done" && failure.why == FailWhy::DiskFull),
        "{said}"
    );

    // The terminal's, on the real records: the process stops after git removed the folder,
    // before its end is written. Recovery keeps the mark open, and the next sweep finishes it.
    let f = support::plane_with_clone("api");
    let done = cut(&f, "done");
    let who = purlis_core::pieces::Who::here(None, None, None);
    let marking =
        purlis_core::prune::mark_removal(&f.plane, &folder(&f, "done"), true, false, &who, at())
            .unwrap()
            .expect("recorded");
    let id = marking.id();
    let code = marking
        .removing(at(), || terminal_removes(&f, "done"))
        .unwrap();
    assert_eq!(code, 0);
    assert!(!done.exists());
    drop(marking);
    let state = purlis_core::appstate::dir(&f.plane).expect("the state");
    let records = StateRecords::at(&state);
    let recovered = intent::recover(&records, &at().to_string()).unwrap();
    assert!(
        !recovered.settled.contains(&id.to_string()),
        "a mark past `git_removing` is never released: {recovered:?}"
    );
    assert_eq!(
        steps_in_state(&f, id),
        [StepKind::Marked, StepKind::GitRemoving]
    );
    let (swept, said) = swept_with(&f.plane, every(&f), you(), &records, &OpenChats::nobody);
    assert_eq!(
        steps_in_state(&f, id),
        [
            StepKind::Marked,
            StepKind::GitRemoving,
            StepKind::Branch,
            StepKind::Removed
        ],
        "{}\n{swept:?}",
        said.join("\n")
    );
    assert_eq!(lines_in_state(&f, "done"), 1);

    // The terminal's, its `git_removing` line refused: git is never run, and the folder stays.
    let f = support::plane_with_clone("api");
    let done = cut(&f, "done");
    let marking =
        purlis_core::prune::mark_removal(&f.plane, &folder(&f, "done"), true, false, &who, at())
            .unwrap()
            .expect("recorded");
    let state = purlis_core::appstate::dir(&f.plane).expect("the state");
    let file = StateRecords::at(&state).file_of(marking.id());
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o444)).unwrap();
    let mut ran = false;
    let refused = marking.removing(at(), || {
        ran = true;
        terminal_removes(&f, "done")
    });
    assert!(refused.is_err(), "{refused:?}");
    assert!(!ran, "git was run");
    assert!(done.is_dir());
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
    marking.ended(&f.plane, false, at()).unwrap();
    assert_eq!(lines_in_state(&f, "done"), 0);
}
