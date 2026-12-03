// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A second sweeper cannot take the lock and does not run** (R-073, C49): while another
//! process holds `<state>/sweeper.lock`, this app's try answers `WouldBlock` and its sweeper runs
//! no sweep; once the other is gone, a sweeper on the same state runs its open sweep, the
//! control. Nothing in the sweeper waits on the lock with `filelock::lock_within`, which sleeps.

use std::sync::Arc;

use purlis_core::forge::budget::VirtualClock;
use purlis_core::sweep::sweeper::{Lock, Standing};

use super::{Asked, holder, recording, started};

#[test]
fn a_second_sweeper_cannot_take_the_lock_and_does_not_run() {
    purlis_core::unsteered!();
    let plane = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let other = holder(state.path());
    assert_eq!(
        Lock::try_in(Ok(state.path())).standing(),
        Standing::AnotherWindow,
        "the try answers WouldBlock"
    );

    let clock = Arc::new(VirtualClock::new(1_764_000_000_000, 0));
    let asked = Asked::default();
    let second = started(
        recording(plane.path(), state.path(), &clock, &asked),
        &clock,
        1,
    );
    let seen = second.seen();
    assert_eq!(seen.standing, Some(Standing::AnotherWindow));
    assert_eq!((seen.runs, asked.lock().unwrap().len()), (0, 0), "{seen:?}");
    drop(second);

    // The control: with the other app gone, the same project's sweeper runs once.
    other.exits();
    let clock = Arc::new(VirtualClock::new(1_764_000_000_000, 0));
    let first = started(
        recording(plane.path(), state.path(), &clock, &asked),
        &clock,
        1,
    );
    assert_eq!(first.seen().standing, Some(Standing::Sweeps));
    assert_eq!(first.seen().runs, 1);
    assert_eq!(
        *asked.lock().unwrap(),
        ["recover 8", "sweep ProjectOpened 8", "measure 8"]
    );
}

#[test]
fn nothing_in_the_sweeper_waits_on_a_lock_by_sleeping() {
    let source = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/sweep/sweeper.rs"),
    )
    .expect("the sweeper's source");
    assert!(source.contains("try_lock()"), "it takes the lock by a try");
    assert!(
        !source.contains("lock_within") && !source.contains("filelock::beside"),
        "the sweeper waits for its next tick, never in filelock's sleeping loop"
    );
}
