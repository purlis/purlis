// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The claims lock is held over no process** (R-532, R-480): across a Remove of three
//! folders and the roll-forward of a mark this process left at its `branch` line, the counting
//! seam sees one claims-lock window a mark, no process start and no host call inside any, and
//! both outside them. The longest wait for the lock is printed as evidence, not gated.

use purlis_core::dispatchplace::OpenChats;
use purlis_core::forklock::counting;
use purlis_core::sweep::Memory;

use super::super::super::support;
use super::super::swept_with;
use super::{cut, every, you};

#[test]
fn the_claims_lock_is_held_over_no_process() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    for piece in ["one", "two", "three"] {
        cut(&f, piece);
    }
    // The fourth write is the first folder's Removed line: it stops there, for the next run.
    let records = Memory::failing_write_at(4).unwrap();
    let (_, first) =
        counting::counted(|| swept_with(&f.plane, every(&f), you(), &records, &OpenChats::nobody));
    records.heal();
    let ((swept, said), again) =
        counting::counted(|| swept_with(&f.plane, every(&f), you(), &records, &OpenChats::nobody));
    let said = format!("{}\n{swept:?}\n{first:?}\n{again:?}", said.join("\n"));

    for tally in [&first, &again] {
        assert_eq!(
            tally.started_under_claims, 0,
            "{:?}\n{said}",
            tally.programs
        );
        assert_eq!(tally.host_calls_under_claims, 0, "{said}");
        assert!(tally.started > 0 && tally.host_calls > 0, "{said}");
    }
    // One window for each mark taken: three the first run, the two left the second.
    assert_eq!(first.claims_windows, 3, "{said}");
    assert_eq!(again.claims_windows, 2, "{said}");
    assert_eq!(records.lines().len(), 3, "{said}");
    println!(
        "the longest claims-lock wait: {} us",
        first.claims_wait_most_us.max(again.claims_wait_most_us)
    );
}
