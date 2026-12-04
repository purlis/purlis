// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-119 after `removed`: a delete that waits is counted** (design §3.4, *A roll-forward that
//! keeps failing*): a removal through the trash ends `removed`, and its entry's delete waits for
//! the next run, its kept manifest unreadable. Each later run's roll-forward that stops at the
//! delete appends `forward_failed`, once a run, and the third sets the entry aside as
//! `CouldNotFinish`. A fourth run leaves it alone. The person's **Finish removing** gets past
//! the set-aside line: once the cause is gone it deletes the entry, to `deleted`.

use purlis_core::sweep::{Memory, SetAsideWhy, Step, StepKind, Trigger, failures};

use super::super::manifest::plane_and_folder;
use super::finish_removing_rolls_forward_and_resets_the_count::finish;
use super::three_failed_roll_forwards_set_the_entry_aside::run;
use super::{Bench, Scripted, kinds_of, mark_of, removed_by_you, steps_of};

#[test]
fn a_delete_that_waits_after_removed_is_counted() {
    purlis_core::unsteered!();
    let (f, _) = plane_and_folder("done");
    let bench = Bench::new(&f, Scripted::default());
    let records = Memory::new().unwrap();
    records.manifest_unreadable(true);
    let (swept, said) = removed_by_you(&f, "done", &records, &bench);
    assert_eq!(swept.removed.len(), 1, "{said:?} {swept:?}");
    let mark = mark_of(&records, "done");
    assert!(bench.entry(mark.id, "done").is_dir(), "its delete waits");
    assert!(!kinds_of(&records, "done").contains(&StepKind::Deleted));

    for counted in 1..=3 {
        run(&f, &records, &bench, Trigger::ProjectOpened);
        let kinds = kinds_of(&records, "done");
        assert_eq!(
            kinds
                .iter()
                .filter(|kind| **kind == StepKind::ForwardFailed)
                .count(),
            counted,
            "run {counted}: {kinds:?}"
        );
    }
    let steps = steps_of(&records, "done");
    assert!(
        matches!(
            steps.last(),
            Some(Step::SetAside {
                why: SetAsideWhy::CouldNotFinish(_),
                ..
            })
        ),
        "{:?}",
        kinds_of(&records, "done")
    );
    assert_eq!(failures(&steps), 0, "the count starts again");

    // A fourth run leaves it alone.
    let before = kinds_of(&records, "done");
    run(&f, &records, &bench, Trigger::Timer);
    assert_eq!(kinds_of(&records, "done"), before);
    assert!(bench.entry(mark.id, "done").join("README.md").is_file());

    // The cause gone, Finish removing deletes the entry.
    records.manifest_unreadable(false);
    let line = finish(&f, &records, &bench, &mark).expect("finished");
    assert_eq!(line.piece, "done");
    assert_eq!(
        kinds_of(&records, "done").last(),
        Some(&StepKind::Deleted),
        "{:?}",
        kinds_of(&records, "done")
    );
    assert!(
        !bench.entry(mark.id, "done").exists(),
        "the entry is deleted"
    );
}

#[test]
fn finish_removing_says_where_a_folder_that_changed_is_kept() {
    purlis_core::unsteered!();
    let (f, _) = plane_and_folder("done");
    let bench = Bench::new(&f, Scripted::default());
    let records = Memory::new().unwrap();
    records.manifest_unreadable(true);
    removed_by_you(&f, "done", &records, &bench);
    for _ in 1..=3 {
        run(&f, &records, &bench, Trigger::ProjectOpened);
    }
    let mark = mark_of(&records, "done");
    assert_eq!(kinds_of(&records, "done").last(), Some(&StepKind::SetAside));

    // The cause gone, and the entry written to while it stood aside: it is kept, and the window
    // says where, never as git's refusal.
    records.manifest_unreadable(false);
    std::fs::write(bench.entry(mark.id, "done").join("late.md"), "new work\n").unwrap();
    let refused = finish(&f, &records, &bench, &mark).expect_err("kept");
    assert_eq!(
        refused.in_window(),
        purlis_core::sweep::said::set_aside(
            &SetAsideWhy::ChangedAfterRemoval,
            &format!("{}", bench.entry(mark.id, "done").display())
        ),
        "{refused:?}"
    );
    assert!(bench.entry(mark.id, "done").join("late.md").is_file());
}
