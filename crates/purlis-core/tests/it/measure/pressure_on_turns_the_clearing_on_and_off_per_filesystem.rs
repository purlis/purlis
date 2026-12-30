// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-258: a low disk's folders are read again to be cleared, and only its own** (D4.2, #8207):
//! at once as it comes to a level that clears, every half hour while it lasts, and not once its
//! pressure is off. Nothing starts in the app's first half hour (R-529). The sweeper's thread and
//! the measure worker are real, on one clock the test moves.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use purlis_core::forge::budget::{Time as _, VirtualClock};
use purlis_core::forklock::counting::Carried;
use purlis_core::measure::disks::Pressed;
use purlis_core::measure::worker::{Shown, Worker};
use purlis_core::reposmodel::Pressure;
use purlis_core::sweep::sweeper::{Built, Limiter, Pressing, Steps, Sweeper};
use purlis_core::sweep::{Folder, Heard, Limits, Pending, Scope, Swept, Trigger};

use super::{
    GB, MINUTE, Recorded, TwoDisks, at, both_lanes, then_idle, two_disks, worker_on, worker_with,
};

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

/// Steps that read both lanes, and note each clearing asked of them. The computer sleeps eight
/// hours during the `sleeps_in`th run.
struct Noting {
    cleared: Arc<Cleared>,
    worker: Arc<Worker>,
    clock: Arc<VirtualClock>,
    runs: AtomicUsize,
    sleeps_in: usize,
}

impl Steps for Noting {
    fn sweep(
        &self,
        _: &Pending,
        _: &Limiter,
        _: &(dyn Fn() -> bool + Sync),
        _: &(dyn Fn(Heard) + Sync),
    ) -> Swept {
        if self.runs.fetch_add(1, Ordering::SeqCst) + 1 == self.sleeps_in {
            self.clock.set_wall(self.clock.wall() + 8 * 60 * MINUTE);
        }
        Swept {
            ignored: both_lanes(),
            ..Swept::default()
        }
    }

    fn measure(&self, _: &Pending, swept: &Swept, _: &Limiter) {
        self.worker.swept(&swept.ignored, &[]);
    }

    fn clear(
        &self,
        pending: &Pending,
        _: &Swept,
        clocks_agree: bool,
        _: &(dyn Fn() -> bool + Sync),
    ) -> Vec<(Folder, Duration)> {
        let ws = pending.scope.workspaces();
        let ws = ws.into_iter().map(str::to_owned).collect();
        let mut asked = self.cleared.asked.lock().unwrap();
        asked.push((pending.trigger, ws, clocks_agree));
        self.cleared.more.notify_all();
        Vec::new()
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

/// A sweeper over `disks`, whose computer sleeps in its `sleeps_in`th run.
fn sweeper(
    disks: &TwoDisks,
    clock: &Arc<VirtualClock>,
    worker: &Arc<Worker>,
    cleared: &Arc<Cleared>,
    state: &Path,
    sleeps_in: usize,
) -> Sweeper {
    let (state, cleared) = (state.to_owned(), Arc::clone(cleared));
    let (on, at) = (Arc::clone(worker), Arc::clone(clock));
    Sweeper::start(Built {
        plane: disks.p.plane.clone(),
        state: Box::new(move || Ok(state.clone())),
        time: Arc::clone(clock) as _,
        steps: Box::new(move |_| {
            Box::new(Noting {
                cleared: Arc::clone(&cleared),
                worker: Arc::clone(&on),
                clock: Arc::clone(&at),
                runs: AtomicUsize::new(0),
                sleeps_in,
            })
        }),
        limits: Limits::default(),
        measure: Some(Arc::clone(worker)),
        data: None,
        status: None,
        listed: None,
    })
    .unwrap()
}

#[test]
fn pressure_on_turns_the_clearing_on_and_off_per_filesystem() {
    purlis_core::unsteered!();
    let disks = two_disks(60 * GB, 1_000 * GB, 500 * GB, 1_000 * GB);
    let clock = Arc::new(VirtualClock::new(1_764_000_000_000, 0));
    let worker = Arc::new(worker_on(&disks, &clock));
    let cleared = Arc::new(Cleared::default());
    let state = tempfile::tempdir().unwrap();
    let sweeper = sweeper(&disks, &clock, &worker, &cleared, state.path(), 4);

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

    let of = |ws: &str, agree| (Trigger::Timer, vec![ws.to_owned()], agree);
    // The computer slept in the middle of the last run: nothing may go in it, though its clocks
    // agreed as it began.
    assert_eq!(
        asked[1..],
        [of("alpha", true), of("alpha", true), of("beta", false)]
    );
    drop(sweeper);
}

/// **With every window hidden** nothing reads free space each minute: the sweeper's timer does, so
/// a disk that filled meanwhile is known, and its clearing follows.
#[test]
fn a_disk_that_fills_while_every_window_is_hidden_is_read_when_asked() {
    purlis_core::unsteered!();
    let disks = two_disks(500 * GB, 1_000 * GB, 500 * GB, 1_000 * GB);
    let clock = Arc::new(VirtualClock::new(1_764_000_000_000, 0));
    let shown = Shown::new();
    let worker = worker_with(
        &disks.p.plane,
        &clock,
        &Arc::new(Recorded::default()),
        Arc::clone(&disks.volumes) as _,
        &shown,
        Carried::default(),
        None,
        false,
    );
    then_idle(&clock, || worker.swept(&both_lanes(), &[]));
    then_idle(&clock, || shown.set_every_hidden(true));
    disks.volumes.set_free(&disks.alpha, 5 * GB);
    assert_eq!(worker.pressed(), []);

    then_idle(&clock, || worker.read_disks());

    let pressed = worker.pressed();
    assert_eq!(pressed.len(), 1, "{pressed:?}");
    assert_eq!(pressed[0].pressure, Pressure::Floor);
    assert_eq!(pressed[0].workspaces, BTreeSet::from(["alpha".to_owned()]));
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
    let due = |pressing: &mut Pressing, disks: &[Pressed], clears: &dyn Fn(&Pressure) -> bool| {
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
