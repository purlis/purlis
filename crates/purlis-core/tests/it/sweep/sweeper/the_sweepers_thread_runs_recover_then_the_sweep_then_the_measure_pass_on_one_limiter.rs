// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The sweeper's thread runs `recover`, then the sweep, then the measure pass, on one
//! limiter** (R-072's core half, design §3.2): each run, the open sweep's and one handed to it,
//! runs the three steps in that order with the one limiter of `Limits::readers`, 8. The reading
//! itself holds to that width (`reading_runs_at_most_eight_judges_at_once_…`, V1.2); the app's
//! half, no `Held` lock across git and nothing on the opening thread, is in the app's tests.

use std::sync::Arc;

use purlis_core::forge::budget::VirtualClock;
use purlis_core::sweep::sweeper::{Accepted, Pending};
use purlis_core::sweep::{Limits, Scope, Trigger};

use super::{Asked, recording, started};

#[test]
fn the_sweepers_thread_runs_recover_then_the_sweep_then_the_measure_pass_on_one_limiter() {
    purlis_core::unsteered!();
    assert_eq!(Limits::default().readers, 8);
    let plane = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let clock = Arc::new(VirtualClock::new(1_764_000_000_000, 0));
    let asked = Asked::default();
    let sweeper = started(
        recording(plane.path(), state.path(), &clock, &asked),
        &clock,
        1,
    );
    let handed = sweeper.hand(Pending {
        scope: Scope::Every { ws: Vec::new() },
        trigger: Trigger::You,
    });
    assert_eq!(handed, Accepted);
    clock.until_waiting(2);
    assert_eq!(
        *asked.lock().unwrap(),
        [
            "recover 8",
            "sweep ProjectOpened 8",
            "measure 8",
            "recover 8",
            "sweep You 8",
            "measure 8"
        ]
    );
}
