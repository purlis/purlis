// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Every prune runs recovery's first jobs first** (R-107, R-515): a mark an earlier prune left
//! at `marked`, its lock free, is released and its open marker taken away when the next prune's
//! records are made, so a crash never leaves a folder reading as being removed for good; a mark
//! whose lock is held is left as it is.

use purlis_core::sweep::intent::{MarkFile, StateRecords};
use purlis_core::sweep::{Records, StepKind};

use super::super::super::support;
use super::{mark, marked, marker};

#[test]
fn a_prune_recovers_a_mark_left_marked_before_it_removes() {
    purlis_core::unsteered!();
    let g = support::plane_with_clone("api");
    let now = "2026-11-29T09:00:00Z".parse().unwrap();
    purlis_core::prune::records_for(&g.plane, false, false, now).unwrap();
    let state = purlis_core::appstate::dir(&g.plane).expect("made");
    let records = StateRecords::at(&state);
    let left = mark("fix-left", 1);
    let live = mark("fix-live", 2);
    records.step(&left, marked(&left, 1)).unwrap();
    records.step(&live, marked(&live, 1)).unwrap();
    let holding = records.lock_mark(&live).unwrap().expect("free");

    purlis_core::prune::records_for(&g.plane, false, false, now).unwrap();
    let kinds = |id| match records.read(id).unwrap() {
        Some(MarkFile::Lines(lines)) => lines.iter().map(|l| l.step.kind()).collect::<Vec<_>>(),
        other => panic!("{other:?}"),
    };
    assert_eq!(kinds(left.id), [StepKind::Marked, StepKind::Released]);
    assert!(!marker(&state, &left.folder).exists());
    assert_eq!(kinds(live.id), [StepKind::Marked], "held: left");
    assert!(marker(&state, &live.folder).exists());
    drop(holding);
}
