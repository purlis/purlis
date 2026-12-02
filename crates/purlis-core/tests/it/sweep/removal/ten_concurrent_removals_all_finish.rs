// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Ten concurrent removals all finish** (R-132): ten runs, each removing its own folder of one
//! workspace, start together and share the workspace's claims lock; each finishes, one mark and
//! one Removed line a folder, none failed, and no run waited for the lock as long as a claim
//! waits at most. The longest wait is printed as evidence, not gated.

use std::sync::Barrier;
use std::time::Duration;

use purlis_core::dispatchplace::OpenChats;
use purlis_core::forklock::counting;
use purlis_core::sweep::{Memory, Scope, StepKind};

use super::super::super::support;
use super::super::swept_with;
use super::{cut, folder, kinds_of, marks_of, you};

const RUNS: usize = 10;

/// How long a claim waits at most (`piececlaim`'s `A_CLAIM_WAITS_AT_MOST`).
const A_CLAIM_WAITS_AT_MOST: Duration = Duration::from_secs(5);

#[test]
fn ten_concurrent_removals_all_finish() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let pieces: Vec<String> = (0..RUNS).map(|n| format!("done-{n}")).collect();
    for piece in &pieces {
        cut(&f, piece);
    }
    let records = Memory::new().unwrap();
    let start = Barrier::new(RUNS);
    let ran: Vec<_> = std::thread::scope(|s| {
        let runs: Vec<_> = pieces
            .iter()
            .map(|piece| {
                let (f, records, start) = (&f, &records, &start);
                s.spawn(move || {
                    start.wait();
                    counting::counted(|| {
                        swept_with(
                            &f.plane,
                            Scope::Folders(vec![folder(f, piece)]),
                            you(),
                            records,
                            &OpenChats::nobody,
                        )
                    })
                })
            })
            .collect();
        runs.into_iter().map(|run| run.join().unwrap()).collect()
    });

    let mut most_us = 0;
    for ((swept, said), tally) in &ran {
        assert!(swept.failed.is_empty(), "{said:?}\n{swept:?}");
        assert_eq!(swept.removed.len(), 1, "{said:?}\n{swept:?}");
        assert_eq!(tally.claims_windows, 1, "{tally:?}");
        most_us = most_us.max(tally.claims_wait_most_us);
    }
    for piece in &pieces {
        assert_eq!(marks_of(&records, piece).len(), 1, "{piece}");
        assert_eq!(
            kinds_of(&records, piece),
            [StepKind::Marked, StepKind::Branch, StepKind::Removed],
            "{piece}"
        );
        assert!(!f.workspace().join(".worktrees/api").join(piece).exists());
    }
    assert_eq!(records.lines().len(), RUNS);
    assert!(records.markers().is_empty());
    let most = Duration::from_micros(u64::try_from(most_us).unwrap());
    assert!(most < A_CLAIM_WAITS_AT_MOST, "waited {most:?}");
    // Evidence (R-532): the longest any of the ten waited for the claims lock.
    println!("the longest claims-lock wait of {RUNS} concurrent removals: {most:?}");
}
