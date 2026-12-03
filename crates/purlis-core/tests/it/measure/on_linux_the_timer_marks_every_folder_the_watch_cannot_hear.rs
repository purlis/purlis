// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **On Linux the timer is the fallback** (R-252, D5.4, design §5.3): the watch there covers only
//! the folders git knows, so a worker falling back on the timer marks every folder it knows once
//! per `Limits::timer`, each then measured after its quiet. One that does not (macOS and
//! Windows, whose watch covers the whole tree) marks none.

use std::sync::Arc;

use purlis_core::forge::budget::VirtualClock;
use purlis_core::forklock::counting::Carried;
use purlis_core::measure::Volumes;
use purlis_core::measure::worker::Shown;
use purlis_core::sweep::Limits;

use super::{Recorded, SECOND, advance_to_its_due, project, readings, then_idle, worker_with};

#[test]
fn on_linux_the_timer_marks_every_folder_the_watch_cannot_hear() {
    let timer = u64::try_from(Limits::default().timer.as_millis()).unwrap();
    for fallback in [true, false] {
        let p = project(&["lane", "other"]);
        let clock = Arc::new(VirtualClock::new(1_764_000_000_000, 0));
        let measure = Arc::new(Recorded::default());
        let worker = worker_with(
            &p.plane,
            &clock,
            &measure,
            // No disk: free space, read every minute where there is one, is D3's.
            Arc::new(Volumes::new()),
            &Shown::new(),
            Carried::default(),
            None,
            fallback,
        );
        then_idle(&clock, || worker.swept(&readings(&["lane", "other"]), &[]));
        assert_eq!(measure.walked().len(), 2, "the launch pass");
        if fallback {
            assert_eq!(clock.waiting_for(), [timer], "it waits for the timer");
            advance_to_its_due(&clock, timer);
            advance_to_its_due(&clock, 30 * SECOND);
            assert_eq!(
                measure.walked().len(),
                4,
                "each folder marked, then measured once"
            );
        } else {
            assert_eq!(clock.waiting_for(), [u64::MAX], "nothing to wait for");
            clock.advance(timer + 30 * SECOND);
            assert_eq!(measure.walked().len(), 2, "no timer, no mark");
        }
    }
}
