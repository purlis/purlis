// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The terminal's Remove writes its mark before it acts** (B-11; review of #8552): with the
//! project's state already made and its reserve there, a state that will not take the mark (its
//! open markers' place is a file) refuses the Remove before anything moves; a probe that writes
//! nothing would let it through. Where the state takes it, the mark is held, `marked` is written
//! and its marker made, and its end is recorded as its `branch` outcome and `removed`, or
//! `released` where the removal did not go. A folder whose open marker stands refuses a second
//! mark.

use purlis_core::sweep::intent::{MarkFile, StateRecords};
use purlis_core::sweep::{Folder, StepKind};

use super::super::super::support;

fn kinds(records: &StateRecords, id: ulid::Ulid) -> Vec<StepKind> {
    match records.read(id).unwrap() {
        Some(MarkFile::Lines(lines)) => lines.iter().map(|l| l.step.kind()).collect(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_terminal_remove_writes_its_mark_before_it_acts() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    super::super::cut(&f.plane, "alpha", "api", "one");
    let now = "2026-11-29T09:00:00Z".parse().unwrap();
    let who = purlis_core::pieces::Who::here(None, None, None);
    let folder = Folder {
        ws: "alpha".to_owned(),
        repo: "api".to_owned(),
        piece: "one".to_owned(),
    };
    // The state made, with its reserve, as an earlier prune leaves it.
    purlis_core::prune::records_for(&f.plane, false, false, now).unwrap();
    let state = purlis_core::appstate::dir(&f.plane).expect("made");
    assert!(state.join("reserve").is_file());

    // A mark that cannot be written refuses the Remove.
    std::fs::write(state.join("removing/open"), "not a folder").unwrap();
    assert!(purlis_core::prune::mark_removal(&f.plane, &folder, false, false, &who, now).is_err());
    std::fs::remove_file(state.join("removing/open")).unwrap();

    // One that can be is written and held, and its end recorded.
    let records = StateRecords::at(&state);
    for went in [false, true] {
        let marking = purlis_core::prune::mark_removal(&f.plane, &folder, false, false, &who, now)
            .unwrap()
            .expect("recorded");
        let id = marking.id();
        assert_eq!(kinds(&records, id), [StepKind::Marked]);
        assert!(
            state.join("removing/open/alpha/api/one").is_file(),
            "being removed"
        );
        marking.ended(&f.plane, went, now).unwrap();
        let ends: &[StepKind] = if went {
            &[StepKind::Marked, StepKind::Branch, StepKind::Removed]
        } else {
            &[StepKind::Marked, StepKind::Released]
        };
        assert_eq!(kinds(&records, id), ends);
        assert!(!state.join("removing/open/alpha/api/one").exists());
    }

    // A folder whose open marker stands is being removed already: a second mark is refused,
    // under the claims lock, and the first is left as it is (design §3.4's step 3).
    let first = purlis_core::prune::mark_removal(&f.plane, &folder, false, false, &who, now)
        .unwrap()
        .expect("recorded");
    let second = purlis_core::prune::mark_removal(&f.plane, &folder, false, false, &who, now);
    assert!(
        second
            .as_ref()
            .is_err_and(|why| why.contains("already removing")),
        "{:?}",
        second.err()
    );
    assert_eq!(kinds(&records, first.id()), [StepKind::Marked]);
    assert!(state.join("removing/open/alpha/api/one").is_file());
    first.ended(&f.plane, false, now).unwrap();
}
