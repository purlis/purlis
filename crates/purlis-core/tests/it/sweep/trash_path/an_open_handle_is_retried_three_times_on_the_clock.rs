// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-116: an open handle is retried three times on the clock** (design §3.4 step 10, review2
//! J12): a rename refused with `EBUSY` is tried again three times over about a second, each
//! wait on T1's clock (`wait_until`), woken as the test advances it, so no real time passes. A
//! fourth refusal ends the mark `released`, the folder in place and its registration unlocked,
//! and is a section 3.9 failure, `InUse`. Refused three times, the fourth try moves it.

use purlis_core::sweep::{FailWhy, Limits, Memory, Step, StepKind, Swept};

use super::super::manifest::{locked_by_purlis, plane_and_folder};
use super::{Bench, Scripted, removed_by_you, steps_of};

/// The person's Remove of `done`, its rename refused `busy` times, the clock advanced through
/// each retry's wait: what it answered, the waits begun, the steps written, whether the folder
/// is at its place and whether git's registration is locked by purlis.
fn removed_through_refusals(busy: usize) -> (Swept, usize, Vec<Step>, bool, bool) {
    let (f, done) = plane_and_folder("done");
    let bench = Bench::new(&f, Scripted::default().busy(busy));
    let records = Memory::new().unwrap();
    let limits = Limits::default();
    let each = u64::try_from(
        (limits.rename_retry_over / u32::try_from(limits.rename_retries).unwrap()).as_millis(),
    )
    .unwrap();
    let waits = busy.min(limits.rename_retries);
    let swept = std::thread::scope(|scope| {
        let running = scope.spawn(|| removed_by_you(&f, "done", &records, &bench).0);
        for n in 1..=waits {
            // Until the run waits, or ends without waiting: never a sleep.
            while bench.clock.waits_begun() < n && !running.is_finished() {
                std::thread::yield_now();
            }
            bench.clock.advance(each);
        }
        running.join().unwrap()
    });
    (
        swept,
        bench.clock.waits_begun(),
        steps_of(&records, "done"),
        done.exists(),
        locked_by_purlis(&f, "done"),
    )
}

#[test]
fn an_open_handle_is_retried_three_times_on_the_clock() {
    purlis_core::unsteered!();

    // Four refusals: three retries, then InUse.
    let (swept, waits, steps, there, locked) = removed_through_refusals(4);
    assert_eq!(waits, 3, "three waits on T1's clock: {swept:?}");
    assert!(swept.removed.is_empty(), "{swept:?}");
    let failed: Vec<_> = swept.failed.iter().map(|(_, f)| f).collect();
    assert_eq!(failed.len(), 1, "{swept:?}");
    assert_eq!(failed[0].why, FailWhy::InUse);
    assert_eq!(failed[0].step, StepKind::Moved);
    let kinds: Vec<StepKind> = steps.iter().map(Step::kind).collect();
    assert_eq!(kinds, [StepKind::Marked, StepKind::Released]);
    let Some(Step::Released { why, .. }) = steps.last() else {
        unreachable!()
    };
    assert_eq!(
        why, "something has files open in it",
        "the failure's own words"
    );
    assert!(there, "the folder is at its place");
    assert!(!locked, "git's registration is unlocked");

    // Three refusals: the fourth try moves it, and the removal goes on to its end.
    let (swept, waits, steps, there, _) = removed_through_refusals(3);
    let kinds: Vec<StepKind> = steps.iter().map(Step::kind).collect();
    assert_eq!(waits, 3, "{swept:?}");
    assert_eq!(swept.removed.len(), 1, "{swept:?}");
    assert!(!there, "{swept:?}");
    assert_eq!(
        kinds,
        [
            StepKind::Marked,
            StepKind::Moved,
            StepKind::Branch,
            StepKind::Removed,
            StepKind::Deleting,
            StepKind::Deleted,
        ]
    );
}
