// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **`a_full_disk_stops_a_removal_where_recovery_finds_it`** (R-134, R-550), on the `Volume`
//! fake: one reserve per volume, made at a mark's first line; with no room, a new mark is
//! refused as `FailWhy::DiskFull` and nothing moves; a step that meets a full disk spends the
//! reserve and is written; no new mark is taken until the reserve is back; a second full disk
//! stops the mark where it is, its file whole; a delete that fails for a full disk is tried
//! again at the next run and never set aside; and three runs on a full disk after `moved` set
//! nothing aside.

use std::sync::Arc;

use purlis_core::sweep::intent::{MarkFile, recover};
use purlis_core::sweep::{
    BranchOutcome, FailWhy, FullVolume, Judge, Mode, Records, Removal, Step, StepKind,
};

use super::super::super::support;
use super::super::{cut, every, swept};
use super::{RESERVE, TS, mark, marked, marker, state, state_on};

fn kinds(s: &super::State, id: ulid::Ulid) -> Vec<StepKind> {
    match s.records.read(id).unwrap() {
        Some(MarkFile::Lines(lines)) => lines.iter().map(|l| l.step.kind()).collect(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_full_disk_stops_a_removal_where_recovery_finds_it() {
    purlis_core::unsteered!();
    // At zero, a removal is refused before anything moves, as `DiskFull`.
    let f = support::plane_with_clone("api");
    let folder = cut(&f.plane, "alpha", "api", "one");
    let volume = Arc::new(FullVolume::new());
    volume.set_free(Some(0));
    let s = state_on(volume.clone());
    let (answered, said) = swept(
        &f.plane,
        every(&["alpha"]),
        Mode::You {
            judge: Judge::Finished,
        },
        &s.records,
    );
    assert!(folder.is_dir(), "{said:?}");
    assert!(answered.removed.is_empty());
    assert_eq!(answered.failed.len(), 1, "{answered:?}");
    assert_eq!(answered.failed[0].1.why, FailWhy::DiskFull);
    assert_eq!(answered.failed[0].1.step, StepKind::Marked);
    assert!(!matches!(
        answered.proposed.first(),
        Some((_, Removal::Proposed(_)))
    ));

    // One reserve, made at the first mark, for every mark on the volume.
    let (s, volume) = state();
    let one = mark("fix-one", 1);
    let two = mark("fix-two", 2);
    s.records.step(&one, marked(&one, 1)).unwrap();
    s.records.step(&two, marked(&two, 1)).unwrap();
    let reserve = s.state.join("reserve");
    assert_eq!(std::fs::metadata(&reserve).unwrap().len(), RESERVE);
    let files: Vec<_> = std::fs::read_dir(&s.state)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(
        files
            .iter()
            .filter(|n| n.to_str().unwrap().contains("reserve"))
            .count(),
        1,
        "{files:?}"
    );

    // The disk fills: the next step spends the reserve, and is written.
    volume.set_free(Some(0));
    s.records
        .step(
            &one,
            Step::Branch {
                fate: BranchOutcome::Deleted,
                why: None,
            },
        )
        .unwrap();
    assert!(!reserve.exists(), "spent");
    assert_eq!(kinds(&s, one.id), [StepKind::Marked, StepKind::Branch]);
    // The mark in hand finishes.
    s.records
        .step(&one, Step::Removed { ts: TS.to_owned() })
        .unwrap();
    assert_eq!(
        kinds(&s, one.id),
        [StepKind::Marked, StepKind::Branch, StepKind::Removed]
    );
    assert!(!marker(&s.state, &one.folder).exists());

    // No new mark until the reserve is made again.
    let three = mark("fix-three", 3);
    let refused = s.records.step(&three, marked(&three, 1)).unwrap_err();
    assert_eq!(refused.kind(), std::io::ErrorKind::StorageFull);
    assert!(s.records.read(three.id).unwrap().is_none(), "no mark taken");
    assert!(!marker(&s.state, &three.folder).exists());

    // A second full disk stops the mark where it is, its file whole.
    volume.set_free(Some(0));
    let before = std::fs::read(s.records.file_of(two.id)).unwrap();
    let stopped = s
        .records
        .step(&two, Step::Removed { ts: TS.to_owned() })
        .unwrap_err();
    assert_eq!(stopped.kind(), std::io::ErrorKind::StorageFull);
    assert_eq!(std::fs::read(s.records.file_of(two.id)).unwrap(), before);
    assert_eq!(kinds(&s, two.id), [StepKind::Marked]);
    assert!(
        marker(&s.state, &two.folder).exists(),
        "where recovery finds it"
    );

    // Room again: the reserve is made again, and a new mark taken.
    volume.set_free(None);
    s.records.step(&three, marked(&three, 1)).unwrap();
    assert!(reserve.exists());

    // A delete that fails for a full disk is tried again next run, never set aside.
    volume.removes_fail(true);
    let recovered = recover(&s.records, TS).unwrap();
    assert!(recovered.set_aside.is_empty(), "{recovered:?}");
    assert!(
        marker(&s.state, &two.folder).exists(),
        "its marker's delete failed"
    );
    volume.removes_fail(false);
    let recovered = recover(&s.records, TS).unwrap();
    assert!(recovered.set_aside.is_empty());
    assert!(
        !marker(&s.state, &two.folder).exists(),
        "deleted at the next run"
    );
    assert_eq!(kinds(&s, two.id), [StepKind::Marked, StepKind::Released]);

    // Three runs on a full disk after `moved` set nothing aside.
    let four = mark("fix-four", 4);
    s.records.step(&four, marked(&four, 1)).unwrap();
    s.records.step(&four, super::example().moved.step).unwrap();
    volume.set_free(Some(0));
    std::fs::remove_file(&reserve).ok();
    for run in 0..3 {
        let recovered = recover(&s.records, TS).unwrap();
        assert!(recovered.set_aside.is_empty(), "run {run}: {recovered:?}");
        assert_eq!(kinds(&s, four.id), [StepKind::Marked, StepKind::Moved]);
        assert!(marker(&s.state, &four.folder).exists());
    }
}
