// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-547: a set-aside folder is shown, and can be put back or deleted** (design §12): the cases
//! a person meets, each from where the removal really stopped.

use std::io;
use std::sync::atomic::Ordering;

use purlis_core::sweep::deleter::ByHand;
use purlis_core::sweep::setaside::{CANNOT_TELL, Stop};
use purlis_core::sweep::{FailWhy, Memory, RemovedWhy, SetAsideWhy, StepKind, Trigger};

use super::super::trash_path::finish_removing_rolls_forward_and_resets_the_count::finish;
use super::super::trash_path::three_failed_roll_forwards_set_the_entry_aside::{
    run, stopped_after_moved,
};
use super::super::trash_path::{Bench, Scripted, mark_of, removed_by_you};
use super::{Aside, aside, aside_in, on_disk};

/// A removal stopped after step 12 and its branch, set aside by three failed roll-forwards.
fn could_not_finish() -> Aside<Memory> {
    let (f, records, bench) = stopped_after_moved(io::ErrorKind::PermissionDenied);
    for _ in 0..3 {
        run(&f, &records, &bench, Trigger::ProjectOpened);
    }
    records.removed_fails(None);
    let mark = mark_of(&records, "done");
    let done = purlis_core::worktree::path_for(&f.plane, &f.ws, &f.repo, "done").unwrap();
    let at = Aside {
        f,
        done,
        records,
        bench,
        mark,
    };
    assert_eq!(at.kinds().last(), Some(&StepKind::SetAside));
    at
}

#[test]
fn a_set_aside_folder_is_shown_and_can_be_put_back_or_deleted() {
    purlis_core::unsteered!();

    // It is shown, with where it is.
    let at = aside_in(SetAsideWhy::ChangedAfterRemoval, on_disk);
    let shown = at.records.set_aside_notices_of(&[&at.f.ws]).unwrap();
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].mark, at.mark.id.to_string());
    assert_eq!(shown[0].path, at.entry().display().to_string());

    // A rename back onto a taken name.
    std::fs::create_dir_all(&at.done).unwrap();
    let said = at.put_back();
    assert!(
        matches!(said, Err(Stop::Failed(FailWhy::PlaceTaken(_)))),
        "{said:?}"
    );
    assert!(at.entry().join("README.md").is_file());

    // A deleter the system refuses: said, the folder left, and the next press asks again.
    let at = aside(SetAsideWhy::ChangedAfterRemoval);
    let asked = at.asked();
    let refuses = ByHand::new();
    refuses.failing(Some(io::ErrorKind::PermissionDenied));
    let said = at.delete_through(&at.records, &refuses, &asked.seen);
    assert!(
        matches!(said, Err(Stop::Failed(FailWhy::NoPermission(_)))),
        "{said:?}"
    );
    assert!(at.entry().join("README.md").is_file());
    let again = at.question().expect("walked again by the press");
    assert_eq!(at.delete(&again.seen), Ok(()));
    assert!(!at.entry().exists());

    // Its path removed by hand: the press ends it.
    let at = aside(SetAsideWhy::ChangedAfterRemoval);
    let asked = at.asked();
    std::fs::remove_dir_all(at.entry()).unwrap();
    assert_eq!(at.delete(&asked.seen), Ok(()));
    assert_eq!(at.kinds().last(), Some(&StepKind::Deleted));
    assert_eq!(at.records.lines().len(), 1);

    // A file added after the ask.
    let at = aside(SetAsideWhy::ChangedAfterRemoval);
    let asked = at.asked();
    std::fs::write(at.entry().join("late.md"), "new work\n").unwrap();
    assert_eq!(at.delete(&asked.seen), Err(Stop::Changed));
    assert!(at.entry().join("late.md").is_file());

    // Put it back after step 12 is refused, and Finish removing ends in a Removed line.
    let at = could_not_finish();
    assert_eq!(at.put_back(), Err(Stop::NoRecord { finish: true }));
    finish(&at.f, &at.records, &at.bench, &at.mark).expect("finished");
    assert_eq!(at.records.lines().len(), 1);
    assert!(!at.entry().exists());

    // Delete it… before `removed` writes one.
    let at = could_not_finish();
    assert!(!at.kinds().contains(&StepKind::Removed));
    assert_eq!(at.delete(&at.asked().seen), Ok(()));
    let lines = at.records.lines();
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].why, RemovedWhy::YouRemoved);

    // A missing manifest lists nothing and still asks.
    let at = aside(SetAsideWhy::ChangedAfterRemoval);
    at.records.manifest_unreadable(true);
    let asked = at.asked();
    assert_eq!((asked.changed.len(), asked.said), (0, Some(CANNOT_TELL)));
    assert!(at.entry().join("README.md").is_file());

    // A write between M0 and M1 whose rename back failed is listed.
    let (f, done) = super::plane_and_folder("done");
    let rename = Scripted::default()
        .after(|entry| std::fs::write(entry.join("late.md"), "new work\n").unwrap())
        .back_fails();
    let bench = Bench::new(&f, rename);
    let records = Memory::new().unwrap();
    removed_by_you(&f, "done", &records, &bench);
    let mark = mark_of(&records, "done");
    let at = Aside {
        f,
        done,
        records,
        bench,
        mark,
    };
    assert_eq!(at.kinds(), [StepKind::Marked, StepKind::SetAside]);
    assert_eq!(at.asked().changed, ["late.md"]);
    // The cause gone, it goes back with the new work in it.
    at.bench.rename.back_fails.store(false, Ordering::SeqCst);
    assert_eq!(at.put_back(), Ok(()));
    assert!(at.done.join("late.md").is_file());

    // 31 days on, it is still acted on.
    let at = aside(SetAsideWhy::ChangedAfterRemoval);
    at.bench.clock.advance(31 * 24 * 60 * 60 * 1000);
    assert_eq!(at.delete(&at.asked().seen), Ok(()));
    assert!(!at.entry().exists());
}
