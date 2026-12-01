// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Recovery decides from the mark as it stands once it holds its lock** (R-107, R-515; review
//! of #8552): between recovery's listing and its lock, the mark's own process writes `removed`
//! and lets go. Recovery then takes the lock and must read the mark again: it appends no
//! `released` after `removed`, and rebuilds no marker for the ended mark.

use purlis_core::sweep::intent::{MarkFile, recover_between};
use purlis_core::sweep::{Records, Step, StepKind};

use super::{TS, mark, marked, marker, state};

#[test]
fn recover_decides_from_the_mark_as_it_stands_under_its_lock() {
    purlis_core::unsteered!();
    let (s, _) = state();
    let m = mark("fix-ending", 1);
    s.records.step(&m, marked(&m, 1)).unwrap();

    let recovered = recover_between(&s.records, TS, &mut |listed| {
        // The removal in another process finishes after the listing, before the lock.
        if listed == m.id {
            let held = s.records.lock_mark(&m).unwrap().expect("free");
            s.records
                .step(&m, Step::Removed { ts: TS.to_owned() })
                .unwrap();
            drop(held);
        }
    })
    .unwrap();

    assert!(recovered.settled.is_empty(), "{recovered:?}");
    match s.records.read(m.id).unwrap() {
        Some(MarkFile::Lines(lines)) => assert_eq!(
            lines.iter().map(|l| l.step.kind()).collect::<Vec<_>>(),
            [StepKind::Marked, StepKind::Removed],
            "no released after removed"
        ),
        other => panic!("{other:?}"),
    }
    assert!(
        !marker(&s.state, &m.folder).exists(),
        "no marker for an ended mark"
    );
}
