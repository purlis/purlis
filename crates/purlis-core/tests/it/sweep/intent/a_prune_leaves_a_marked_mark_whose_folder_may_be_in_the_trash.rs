// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A prune's first recovery leaves a `marked` mark whose folder may be in the trash** (A4.2,
//! #8160, design §3.5): a run that died after its rename left its mark at `marked` and its
//! folder in `trash/<mark>/`. The records a prune makes release a lone `marked` mark (R-107), but
//! not this one: releasing it would leave the folder in the trash with nothing to put it back,
//! and the full recovery that comes next renames it back first.

use purlis_core::sweep::intent::{MarkFile, StateRecords};
use purlis_core::sweep::{Records, StepKind};

use super::super::super::support;
use super::{mark, marked};

#[test]
fn a_prune_leaves_a_marked_mark_whose_folder_may_be_in_the_trash() {
    purlis_core::unsteered!();
    let g = support::plane_with_clone("api");
    let now = "2026-11-29T09:00:00Z".parse().unwrap();
    purlis_core::prune::records_for(&g.plane, false, false, now).unwrap();
    let state = purlis_core::appstate::dir(&g.plane).expect("made");
    let records = StateRecords::at(&state);
    let moved = mark("fix-moved", 1);
    records.step(&moved, marked(&moved, 1)).unwrap();
    std::fs::create_dir_all(
        state
            .join("trash")
            .join(moved.id.to_string())
            .join("fix-moved"),
    )
    .unwrap();

    purlis_core::prune::records_for(&g.plane, false, false, now).unwrap();
    let kinds = match records.read(moved.id).unwrap() {
        Some(MarkFile::Lines(lines)) => lines.iter().map(|l| l.step.kind()).collect::<Vec<_>>(),
        other => panic!("{other:?}"),
    };
    assert_eq!(kinds, [StepKind::Marked], "left for the full recovery");
}
