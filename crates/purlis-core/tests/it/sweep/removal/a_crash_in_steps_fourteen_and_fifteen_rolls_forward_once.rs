// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A crash in steps 14 and 15 rolls forward once** (R-117): the fake records fail at each
//! write from the `branch` line on (the Removed line, `removed`, the marker), as a process that
//! died there; the next run, taking the mark's lock, finishes the mark before it reads, and a third
//! changes nothing. Each end holds one Removed line, one `removed` in the piece log and in the
//! intent record, and no marker.

use purlis_core::dispatchplace::OpenChats;
use purlis_core::sweep::{Memory, StepKind};

use super::super::super::support;
use super::super::swept_with;
use super::{cut, every, folder, kinds_of, marks_of, removed_in_piece_log, you};

/// The writes of one folder's removal, counted from 1: `marked` (1), its marker (2),
/// `git_removing` (3), `branch` (4), the Removed line (5), `removed` (6), the marker's removal
/// (7).
const AFTER_THE_BRANCH_LINE: [usize; 3] = [5, 6, 7];

#[test]
fn a_crash_in_steps_fourteen_and_fifteen_rolls_forward_once() {
    purlis_core::unsteered!();
    for n in AFTER_THE_BRANCH_LINE {
        let f = support::plane_with_clone("api");
        let done = cut(&f, "done");
        let records = Memory::failing_write_at(n).unwrap();

        let (first, said) = swept_with(&f.plane, every(&f), you(), &records, &OpenChats::nobody);
        let said = format!("write {n}: {}\n{first:?}", said.join("\n"));
        assert!(!done.exists(), "{said}");
        assert!(
            first.failed.iter().any(|(at, _)| at.piece == "done"),
            "{said}"
        );

        records.heal();
        for run in ["second", "third"] {
            let (again, more) =
                swept_with(&f.plane, every(&f), you(), &records, &OpenChats::nobody);
            let said = format!("{said}\n{run}: {}\n{again:?}", more.join("\n"));
            assert_eq!(marks_of(&records, "done").len(), 1, "{said}");
            assert_eq!(
                kinds_of(&records, "done"),
                [
                    StepKind::Marked,
                    StepKind::GitRemoving,
                    StepKind::Branch,
                    StepKind::Removed
                ],
                "{said}"
            );
            assert_eq!(
                records.lines().iter().filter(|l| l.piece == "done").count(),
                1,
                "{said}"
            );
            assert_eq!(removed_in_piece_log(&f, "done").len(), 1, "{said}");
            assert!(
                !records.markers().contains_key(&folder(&f, "done")),
                "{said}"
            );
        }
    }
}
