// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-119: three failed roll-forwards set the entry aside** (design §3.4, *A roll-forward that
//! keeps failing*; D25.2): a removal through the trash that stopped after `moved`, its Removed
//! line refused, rolled forward by three runs driven through `run_once`. Each failure appends
//! `forward_failed` with its why, once a run, and the third sets the entry aside as
//! `CouldNotFinish(why)`; a fourth run leaves it alone. The same holds with a `Timer` pending and
//! with a `ProjectOpened` pending, since before B5 only the second reaches the app. Two
//! `DiskFull` failures count nothing. A `pending` branch delete that ends later appends its
//! `branch` line and corrects the Removed line through `branch_for`.

use std::io;

use purlis_core::dispatchplace::OpenChats;
use purlis_core::sweep::sweeper::{Run, WhoIsOpen, run_once_through};
use purlis_core::sweep::{
    BranchFate, BranchOutcome, FailWhy, Freshness, Limits, Memory, Pending, Scope, SetAsideWhy,
    Step, StepKind, Trigger,
};
use purlis_core::worktree::git::Isolated;

use super::super::super::support::Fixture;
use super::super::manifest::plane_and_folder;
use super::{Bench, Scripted, kinds_of, mark_of, removed_by_you, steps_of};

struct Nobody;

impl WhoIsOpen for Nobody {
    fn open_chats(&self) -> OpenChats {
        OpenChats::nobody()
    }
}

/// One run of the sweeper over `f`'s workspace, `trigger` pending, through the bench's trash.
pub fn run(f: &Fixture, records: &Memory, bench: &Bench, trigger: Trigger) {
    let path = bench.path();
    run_once_through(
        &Pending::new(
            Scope::Every {
                ws: vec![f.ws.clone()],
            },
            trigger,
            Freshness::CacheOnly,
        ),
        &Run {
            plane: &f.plane,
            open: &Nobody,
            records,
            isolation: &Isolated::default(),
            limits: &Limits::default(),
            stopped: &|| false,
            cache: &purlis_core::finished::RequestCache::empty(),
            ask: purlis_core::finished::Forges::unasked(),
        },
        &|_| {},
        Some(&path),
    );
}

/// `f`'s folder `done` removed through the trash with its Removed line refused as `refused`:
/// the removal stops after `moved` and its `branch` line.
pub fn stopped_after_moved(refused: io::ErrorKind) -> (Fixture, Memory, Bench) {
    let (f, _) = plane_and_folder("done");
    let bench = Bench::new(&f, Scripted::default());
    let records = Memory::new().unwrap();
    records.removed_fails(Some(refused));
    let (swept, said) = removed_by_you(&f, "done", &records, &bench);
    assert_eq!(swept.failed.len(), 1, "{said:?} {swept:?}");
    assert_eq!(
        kinds_of(&records, "done"),
        [StepKind::Marked, StepKind::Moved, StepKind::Branch],
        "{said:?}"
    );
    (f, records, bench)
}

#[test]
fn three_failed_roll_forwards_set_the_entry_aside() {
    purlis_core::unsteered!();
    for trigger in [Trigger::Timer, Trigger::ProjectOpened] {
        let (f, records, bench) = stopped_after_moved(io::ErrorKind::PermissionDenied);
        for _ in 0..3 {
            run(&f, &records, &bench, trigger);
        }
        let mark = mark_of(&records, "done");
        let set_aside = |records: &Memory| {
            [
                StepKind::Marked,
                StepKind::Moved,
                StepKind::Branch,
                StepKind::ForwardFailed,
                StepKind::ForwardFailed,
                StepKind::ForwardFailed,
                StepKind::SetAside,
            ] == *kinds_of(records, "done")
        };
        assert!(
            set_aside(&records),
            "{trigger:?}: {:?}",
            kinds_of(&records, "done")
        );
        let steps = steps_of(&records, "done");
        let Some(Step::SetAside { at, why, .. }) = steps.last() else {
            unreachable!()
        };
        assert!(
            matches!(why, SetAsideWhy::CouldNotFinish(FailWhy::NoPermission(_))),
            "{why:?}"
        );
        assert_eq!(at.path, format!("trash/{}/done", mark.id));
        assert!(
            bench.entry(mark.id, "done").is_dir(),
            "the entry stands in the trash"
        );
        // Nothing automatic touches it again.
        run(&f, &records, &bench, trigger);
        assert!(
            set_aside(&records),
            "{trigger:?}: a later run left it alone"
        );
    }

    // Two runs on a full disk count nothing.
    let (f, records, bench) = stopped_after_moved(io::ErrorKind::StorageFull);
    run(&f, &records, &bench, Trigger::ProjectOpened);
    run(&f, &records, &bench, Trigger::ProjectOpened);
    assert_eq!(
        kinds_of(&records, "done"),
        [StepKind::Marked, StepKind::Moved, StepKind::Branch],
        "a full disk is never counted"
    );

    // A `pending` branch delete that ends later corrects the Removed line's branch.
    let (f, _) = plane_and_folder("late");
    let bench = Bench::new(&f, Scripted::default());
    let records = Memory::new().unwrap();
    let lock = f.clone.join(".git/refs/heads/late.lock");
    std::fs::write(&lock, "").unwrap();
    let (swept, said) = removed_by_you(&f, "late", &records, &bench);
    assert_eq!(swept.removed.len(), 1, "{said:?} {swept:?}");
    assert_eq!(
        swept.removed[0].branch,
        BranchFate::Kept,
        "pending reads kept"
    );
    std::fs::remove_file(&lock).unwrap();
    run(&f, &records, &bench, Trigger::ProjectOpened);
    let mark = mark_of(&records, "late");
    let branches: Vec<BranchOutcome> = steps_of(&records, "late")
        .into_iter()
        .filter_map(|step| match step {
            Step::Branch { fate, .. } => Some(fate),
            _ => None,
        })
        .collect();
    assert_eq!(
        branches,
        [BranchOutcome::Pending, BranchOutcome::Deleted],
        "{:?}",
        kinds_of(&records, "late")
    );
    assert_eq!(records.corrected(), [(mark.id, BranchFate::Deleted)]);
}
