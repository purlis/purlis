// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A killed writer's mark is settled, and a live one's is not** (R-108, R-515): a child marks a
//! folder and holds the mark's lock; while it lives, recovery leaves the mark, its marker and its
//! line as they are, whatever its pid says. Killed, the OS lets go of the lock, and recovery
//! settles the mark: `released`, and its marker gone.

use purlis_core::sweep::StepKind;
use purlis_core::sweep::intent::{MarkFile, StateRecords, recover};

use super::{TS, folder, holder, mark, marker};

const EXACT: &str = "sweep::intent::a_killed_writer_s_mark_is_settled_and_a_live_one_is_not::a_killed_writer_s_mark_is_settled_and_a_live_one_is_not";

fn kinds(records: &StateRecords, id: ulid::Ulid) -> Vec<StepKind> {
    match records.read(id).unwrap() {
        Some(MarkFile::Lines(lines)) => lines.iter().map(|l| l.step.kind()).collect(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_killed_writer_s_mark_is_settled_and_a_live_one_is_not() {
    if super::as_holder() {
        return;
    }
    purlis_core::unsteered!();
    let dir = tempfile::tempdir().unwrap();
    let state = std::fs::canonicalize(dir.path()).unwrap().join("state");
    let records = StateRecords::at(&state);
    let id = mark("fix-held", 7).id;

    let mut child = holder(&state, "marked", EXACT);
    assert!(marker(&state, &folder("fix-held")).exists());
    let recovered = recover(&records, TS).unwrap();
    assert!(recovered.settled.is_empty(), "alive: left");
    assert_eq!(kinds(&records, id), [StepKind::Marked]);
    assert!(marker(&state, &folder("fix-held")).exists());

    child.kill().unwrap();
    child.wait().unwrap();
    let recovered = recover(&records, TS).unwrap();
    assert_eq!(recovered.settled, [id.to_string()], "killed: settled");
    assert_eq!(kinds(&records, id), [StepKind::Marked, StepKind::Released]);
    assert!(!marker(&state, &folder("fix-held")).exists());
    assert!(
        recover(&records, TS).unwrap().settled.is_empty(),
        "settled once"
    );
}
