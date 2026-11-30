// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A stopped sweeper wakes for no due** (R-068): a quit tells every project's sweeper to stop
//! at once and only then lets go of each, so a sweeper told to stop runs nothing and notes no
//! wakeup when the clock passes its next due, and letting go of it after waits for nothing more.

use std::sync::Arc;

use purlis_core::forge::budget::VirtualClock;
use purlis_core::forklock::counting::{self, Tally};
use purlis_core::sweep::sweeper::Sweeper;

use super::{Asked, recording, timer};

#[test]
fn a_stopped_sweeper_wakes_for_no_due() {
    purlis_core::unsteered!();
    let plane = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let clock = Arc::new(VirtualClock::new(1_764_000_000_000, 0));
    let asked = Asked::default();
    let scope = counting::counted(counting::carried).0;
    let sweeper = Sweeper::start_counted(
        recording(plane.path(), state.path(), &clock, &asked),
        scope.clone(),
    )
    .expect("it starts");
    clock.until_waiting(1);
    // The control: a due before the stop wakes it once.
    let before = scope.snapshot();
    clock.advance(timer());
    clock.until_waiting(2);
    assert_eq!(scope.snapshot().since(&before).wakeups, 1);

    let stopping = scope.snapshot();
    sweeper.stop();
    clock.advance(timer());
    clock.advance(timer());
    drop(sweeper);
    assert_eq!(scope.snapshot().since(&stopping), Tally::default());
    assert_eq!(clock.waits_begun(), 2, "no wait began after the stop");
    assert_eq!(asked.lock().unwrap().len(), 3, "the open sweep alone ran");
}
