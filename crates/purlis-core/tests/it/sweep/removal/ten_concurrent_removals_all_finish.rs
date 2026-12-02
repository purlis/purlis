// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Ten concurrent removals all finish** (R-132, #4293): ten runs, each removing its own folder
//! of one workspace, start together and share the workspace's claims lock; each finishes, one
//! mark and one Removed line a folder, none failed. None queued on the lock: no run waited for
//! it half as long as the quickest whole run took, which a lock held over a removal's git work
//! makes the next run wait out. That bound is relative, so a loaded runner moves both sides. The
//! longest wait is printed as evidence against the design's 100 ms, not gated (R-532).

use std::sync::Barrier;
use std::time::Duration;

use purlis_core::forge::budget::{SystemClock, Time};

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
                    // The time seam's monotonic clock (R-605): a whole run's length.
                    let clock = SystemClock::new();
                    let began = clock.monotonic();
                    let ran = counting::counted(|| {
                        swept_with(
                            &f.plane,
                            Scope::Folders(vec![folder(f, piece)]),
                            you(),
                            records,
                            &OpenChats::nobody,
                        )
                    });
                    (ran, Duration::from_millis(clock.monotonic() - began))
                })
            })
            .collect();
        runs.into_iter().map(|run| run.join().unwrap()).collect()
    });

    let mut most_us = 0;
    let quickest = ran.iter().map(|(_, took)| *took).min().unwrap();
    for (((swept, said), tally), _) in &ran {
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
    assert!(
        most < quickest / 2,
        "a run waited {most:?} for the claims lock; the quickest whole run took {quickest:?}"
    );
    // Evidence (R-532): the longest any of the ten waited for the claims lock.
    println!("the longest claims-lock wait of {RUNS} concurrent removals: {most:?}");
}
