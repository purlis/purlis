// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The fake `Records`** (R-053's later part): for each *n* from 1 to the last write, its `step`
//! fails there and every write before it is held; and a mark's lock it holds makes a second
//! `lock_mark` answer held, until the first is let go.

use purlis_core::sweep::{BranchOutcome, Folder, Mark, Memory, Records, Step, StepKind};

use super::{WS, line_at};

const KINDS: [StepKind; 6] = [
    StepKind::Marked,
    StepKind::Moved,
    StepKind::Branch,
    StepKind::Removed,
    StepKind::Deleted,
    StepKind::Released,
];

/// One step of each of [`KINDS`]: what each carries is the intent record's tests', not this one's.
fn steps() -> Vec<Step> {
    let ts = || "2026-11-29T09:00:00Z".to_owned();
    let example = super::super::intent::example();
    vec![
        example.marked.step,
        example.moved.step,
        Step::Branch {
            fate: BranchOutcome::Deleted,
            why: None,
        },
        Step::Removed { ts: ts() },
        Step::Deleted { ts: ts(), bytes: 1 },
        Step::Released {
            ts: ts(),
            why: "a chat started in it".to_owned(),
        },
    ]
}

fn mark(piece: &str, n: u128) -> Mark {
    Mark {
        id: ulid::Ulid::from_parts(1_764_000_000_000, n),
        folder: Folder {
            ws: WS.to_owned(),
            repo: "purlis".to_owned(),
            piece: piece.to_owned(),
        },
    }
}

#[test]
fn the_fake_records_fails_at_step_n_and_holds_a_mark_s_lock() {
    purlis_core::unsteered!();
    let m = mark("fix-a", 1);
    for n in 1..=KINDS.len() {
        let fake = Memory::failing_step_at(n).unwrap();
        let mut failed_at = None;
        for (i, step) in steps().into_iter().enumerate() {
            if fake.step(&m, step).is_err() && failed_at.is_none() {
                failed_at = Some(i + 1);
            }
        }
        assert_eq!(failed_at, Some(n));
        let held: Vec<StepKind> = fake.steps().into_iter().map(|(_, s)| s.kind()).collect();
        assert_eq!(
            held,
            KINDS[..n - 1],
            "every write before step {n} is held, none after"
        );
    }

    let fake = Memory::new().unwrap();
    for step in steps() {
        fake.step(&m, step).unwrap();
    }
    let line = line_at("2026-11-29T09:00:00Z", 1);
    fake.removed(&line).unwrap();
    assert_eq!(fake.steps().len(), KINDS.len());
    assert_eq!(fake.lines(), [line]);
    let open = mark("fix-b", 2);
    fake.step(&open, steps().remove(0)).unwrap();
    assert_eq!(
        fake.open_marks(WS).unwrap(),
        std::slice::from_ref(&open),
        "a released mark is not open"
    );
    assert!(fake.open_marks("elsewhere").unwrap().is_empty());

    let first = fake.lock_mark(&m).unwrap().expect("the lock is free");
    assert!(fake.lock_mark(&m).unwrap().is_none(), "held by the first");
    assert!(
        fake.lock_mark(&open).unwrap().is_some(),
        "another mark's lock is its own"
    );
    drop(first);
    assert!(fake.lock_mark(&m).unwrap().is_some(), "let go");
}
