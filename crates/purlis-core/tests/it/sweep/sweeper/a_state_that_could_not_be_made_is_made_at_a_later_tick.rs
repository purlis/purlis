// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A state that could not be made is made at a later tick** (design §3.9): an app whose state
//! folder could not be made when the project opened stands as unwritable and runs nothing, and
//! once it can be made, at the next timer tick, it takes the lock and runs its open sweep.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use purlis_core::forge::budget::VirtualClock;
use purlis_core::sweep::sweeper::Standing;

use super::{Asked, recording, started, timer};

#[test]
fn a_state_that_could_not_be_made_is_made_at_a_later_tick() {
    purlis_core::unsteered!();
    let plane = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let clock = Arc::new(VirtualClock::new(1_764_000_000_000, 0));
    let asked = Asked::default();
    let full = Arc::new(AtomicBool::new(true));
    let mut built = recording(plane.path(), state.path(), &clock, &asked);
    let (at, disk) = (state.path().to_owned(), Arc::clone(&full));
    built.state = Box::new(move || {
        if disk.load(Ordering::SeqCst) {
            Err("no space left on the disk".to_owned())
        } else {
            Ok(at.clone())
        }
    });
    let sweeper = started(built, &clock, 1);
    assert_eq!(
        sweeper.seen().standing,
        Some(Standing::Unwritable("no space left on the disk".to_owned()))
    );
    assert_eq!(sweeper.seen().runs, 0);

    full.store(false, Ordering::SeqCst);
    clock.advance(timer());
    clock.until_waiting(2);
    assert_eq!(sweeper.seen().standing, Some(Standing::Sweeps));
    assert_eq!(sweeper.seen().runs, 1);
}
