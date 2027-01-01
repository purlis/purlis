// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The sweeper's thread asks for an expiry after each run** (R-166, D25.2), of whatever
//! trigger, with the same two clock readings each time: it is the steps that say once a day.

use std::sync::{Arc, Mutex};

use purlis_core::forge::budget::VirtualClock;
use purlis_core::sweep::sweeper::{Limiter, Steps};
use purlis_core::sweep::{Expiring, Heard, Limits, Pending, Scope, Steady, Swept, Trigger};

use super::super::sweeper::{Asked, recording, started};

/// Steps that say when they swept and when they were asked to expire.
struct Expires(
    Arc<Mutex<Vec<String>>>,
    std::path::PathBuf,
    Arc<VirtualClock>,
);

impl Steps for Expires {
    fn sweep(
        &self,
        pending: &Pending,
        _: &Limiter,
        _: &(dyn Fn() -> bool + Sync),
        _: &(dyn Fn(Heard) + Sync),
    ) -> Swept {
        self.0
            .lock()
            .unwrap()
            .push(format!("sweep {:?}", pending.trigger));
        Swept::default()
    }

    fn expire(&self, expiring: &mut Expiring, steady: &mut Steady, _: &(dyn Fn() -> bool + Sync)) {
        let due = expiring
            .ran(&self.1, steady, &*self.2, &Limits::default())
            .is_some();
        self.0.lock().unwrap().push(format!("expire {due}"));
    }
}

#[test]
fn the_sweepers_thread_asks_for_an_expiry_after_each_run() {
    purlis_core::unsteered!();
    let plane = tempfile::tempdir().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path().canonicalize().unwrap().join("state");
    purlis_same_user::PrivateDirectory::open(&state).unwrap();
    let clock = Arc::new(VirtualClock::new(super::START, 0));
    let said = Arc::new(Mutex::new(Vec::new()));
    let mut built = recording(plane.path(), &state, &clock, &Asked::default());
    built.steps = {
        let (said, state, clock) = (Arc::clone(&said), state.clone(), Arc::clone(&clock));
        Box::new(move |_| {
            Box::new(Expires(
                Arc::clone(&said),
                state.clone(),
                Arc::clone(&clock),
            ))
        })
    };
    let sweeper = started(built, &clock, 1);
    let mut waits = 1;
    for _ in 0..3 {
        // A day on, the timer's own dues pass over and wait again.
        clock.advance(super::DAY);
        waits += 1;
        clock.until_waiting(waits);
        sweeper.hand(Trigger::You, Scope::Every { ws: Vec::new() });
        waits += 1;
        clock.until_waiting(waits);
    }
    assert_eq!(
        *said.lock().unwrap(),
        [
            "sweep ProjectOpened",
            "expire false",
            "sweep You",
            "expire false",
            "sweep You",
            "expire true",
            "sweep You",
            "expire true",
        ],
        "a launch, the pass that only notes its time, then one a day"
    );
}

#[test]
fn broken_thread_the_sweepers_thread_asks_for_an_expiry_after_each_run() {
    purlis_core::sweep::broken::now("thread");
    the_sweepers_thread_asks_for_an_expiry_after_each_run();
}
