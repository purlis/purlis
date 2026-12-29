// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-258: a low disk's folders are read again to be cleared, and only its own** (D4.2, #8207):
//! at once as it comes to a level that clears, every half hour while it lasts, and not once its
//! pressure is off. Nothing starts in the app's first half hour (R-529). The sweeper's thread and
//! the measure worker are real, on one clock the test moves.

use std::collections::BTreeSet;
use std::sync::{Arc, Condvar, Mutex};

use purlis_core::forge::budget::VirtualClock;
use purlis_core::measure::disks::Pressed;
use purlis_core::measure::worker::Worker;
use purlis_core::reposmodel::Pressure;
use purlis_core::sweep::sweeper::{Built, Limiter, Pressing, Steps, Sweeper};
use purlis_core::sweep::{Heard, Limits, Pending, Scope, Swept, Trigger};

use super::{GB, MINUTE, at, both_lanes, two_disks, worker_on};

/// Each clearing the thread asked: the workspaces read, and whether an age could be told.
#[derive(Default)]
struct Cleared {
    asked: Mutex<Vec<(Trigger, Vec<String>, bool)>>,
    more: Condvar,
}

impl Cleared {
    /// Blocks until `n` were asked, and answers them.
    fn until(&self, n: usize) -> Vec<(Trigger, Vec<String>, bool)> {
        let mut asked = self.asked.lock().unwrap();
        while asked.len() < n {
            asked = self.more.wait(asked).unwrap();
        }
        asked.clone()
    }
}

/// Steps that read both lanes, and note each clearing asked of them.
struct Noting(Arc<Cleared>, Arc<Worker>);

impl Steps for Noting {
    fn sweep(
        &self,
        _: &Pending,
        _: &Limiter,
        _: &(dyn Fn() -> bool + Sync),
        _: &(dyn Fn(Heard) + Sync),
    ) -> Swept {
        Swept {
            ignored: both_lanes(),
            ..Swept::default()
        }
    }

    fn measure(&self, _: &Pending, swept: &Swept, _: &Limiter) {
        self.1.swept(&swept.ignored, &[]);
    }

    fn clear(
        &self,
        pending: &Pending,
        _: &Swept,
        clocks_agree: bool,
        _: &(dyn Fn() -> bool + Sync),
    ) {
        let ws = pending.scope.workspaces();
        let ws = ws.into_iter().map(str::to_owned).collect();
        let mut asked = self.0.asked.lock().unwrap();
        asked.push((pending.trigger, ws, clocks_agree));
        self.0.more.notify_all();
    }

    fn clears_under(&self, pressure: &Pressure) -> bool {
        pressure.is_on()
    }
}

/// Lets the worker's thread go on until its pressure has moved `n` times.
fn until_moved(worker: &Worker, n: u64) {
    while worker.pressure_moves() < n {
        std::thread::yield_now();
    }
}

#[test]
fn pressure_on_turns_the_clearing_on_and_off_per_filesystem() {
    purlis_core::unsteered!();
    let disks = two_disks(60 * GB, 1_000 * GB, 500 * GB, 1_000 * GB);
    let clock = Arc::new(VirtualClock::new(1_764_000_000_000, 0));
    let worker = Arc::new(worker_on(&disks, &clock));
    let cleared = Arc::new(Cleared::default());
    let state = tempfile::tempdir().unwrap();
    let (state_at, noting, on) = (
        state.path().to_owned(),
        Arc::clone(&cleared),
        Arc::clone(&worker),
    );
    let sweeper = Sweeper::start(Built {
        plane: disks.p.plane.clone(),
        state: Box::new(move || Ok(state_at.clone())),
        time: Arc::clone(&clock) as _,
        steps: Box::new(move |_| Box::new(Noting(Arc::clone(&noting), Arc::clone(&on)))),
        limits: Limits::default(),
        measure: Some(Arc::clone(&worker)),
        data: None,
        status: None,
        listed: None,
    })
    .unwrap();

    // The open sweep, and then `alpha`'s disk is known to be low.
    let open = cleared.until(1);
    assert_eq!((open[0].0, open[0].2), (Trigger::ProjectOpened, false));
    until_moved(&worker, 1);
    // Half an hour after the open, and half an hour after that.
    clock.advance(30 * MINUTE);
    cleared.until(2);
    clock.advance(30 * MINUTE);
    cleared.until(3);

    // It has room again: nothing in the next half hour and more.
    disks.volumes.set_free(&disks.alpha, 500 * GB);
    clock.advance(MINUTE);
    until_moved(&worker, 2);
    clock.advance(31 * MINUTE);
    // `beta`'s disk is low now: at once.
    disks.volumes.set_free(&disks.beta, 60 * GB);
    clock.advance(MINUTE);
    let asked = cleared.until(4);

    let of = |ws: &str| (Trigger::Timer, vec![ws.to_owned()], true);
    assert_eq!(asked[1..], [of("alpha"), of("alpha"), of("beta")]);
    drop(sweeper);
}

/// The rule itself: when a disk is due, and what makes it due again.
#[test]
fn a_low_disk_is_due_at_once_then_each_half_hour_and_at_once_at_its_floor() {
    purlis_core::unsteered!();
    let limits = Limits::default();
    let clock = VirtualClock::new(1_764_000_000_000, 0);
    let disk = |pressure| {
        vec![Pressed {
            device: 1,
            pressure,
            workspaces: BTreeSet::from(["alpha".to_owned()]),
        }]
    };
    let alpha = Scope::Every {
        ws: vec!["alpha".to_owned()],
    };
    let every = |pressure: &Pressure| pressure.is_on();
    let mut pressing = Pressing::default();
    let zero = at(&clock);
    let mut due =
        |pressing: &mut Pressing, disks: &[Pressed], clears: &dyn Fn(&Pressure) -> bool| {
            !pressing
                .due(disks, clears, zero, &limits, at(&clock))
                .1
                .is_empty()
        };
    let low = disk(Pressure::On { threshold: 100e9 });
    let floor = disk(Pressure::Floor);

    assert!(
        !due(&mut pressing, &low, &|_| false),
        "nothing may go there"
    );
    assert!(due(&mut pressing, &low, &every));
    pressing.ran(&low, &alpha, at(&clock));
    assert!(!due(&mut pressing, &low, &every), "just read");
    assert!(due(&mut pressing, &floor, &every), "it fell to the floor");
    pressing.ran(&floor, &alpha, at(&clock));
    assert!(!due(&mut pressing, &low, &every), "it rose, still low");
    clock.advance(30 * MINUTE);
    assert!(due(&mut pressing, &low, &every), "half an hour on");
    // A run of another workspace alone does not count for it.
    let other = Scope::Every {
        ws: vec!["beta".to_owned()],
    };
    pressing.ran(&low, &other, at(&clock));
    assert!(due(&mut pressing, &low, &every));
    pressing.ran(&low, &alpha, at(&clock));
    assert!(!due(&mut pressing, &[], &every), "its pressure is off");
    assert!(due(&mut pressing, &low, &every), "and on again: at once");
}
