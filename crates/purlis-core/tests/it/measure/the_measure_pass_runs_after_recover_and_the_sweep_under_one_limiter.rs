// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The measure pass runs after `recover` and the sweep, under one limiter** (R-072's later
//! part, design §3.2, §5.2): the sweeper's thread runs `recover`, the sweep and then the measure
//! pass, which hands the worker the sweep's readings; every `du` comes after the pass; and the
//! sweeper reads with the places the worker's `du` leave it, so readers and `du` together never
//! pass 8.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use purlis_core::forge::budget::VirtualClock;
use purlis_core::forklock::counting::Carried;
use purlis_core::measure::Measure;
use purlis_core::measure::worker::{Built as WorkerBuilt, Shown, Worker};
use purlis_core::sweep::sweeper::{Built, Limiter, Steps, Sweeper};
use purlis_core::sweep::{Folder, Heard, Limits, Pending, Swept};

use super::{project, readings};

const PIECES: [&str; 10] = ["p0", "p1", "p2", "p3", "p4", "p5", "p6", "p7", "p8", "p9"];

/// What the probe saw: each step in order, and the most places in use at once.
#[derive(Default)]
struct Probe {
    order: Mutex<Vec<String>>,
    in_use: AtomicUsize,
    most: AtomicUsize,
}

impl Probe {
    fn said(&self, what: impl Into<String>) {
        self.order.lock().unwrap().push(what.into());
    }

    fn using(&self, n: usize) {
        let now = self.in_use.fetch_add(n, Ordering::SeqCst) + n;
        self.most.fetch_max(now, Ordering::SeqCst);
    }

    fn done(&self, n: usize) {
        self.in_use.fetch_sub(n, Ordering::SeqCst);
    }
}

/// Steps that read with every place the limiter has free, and hand the worker their readings.
struct Probing {
    probe: Arc<Probe>,
    worker: Arc<Worker>,
    ignored: BTreeMap<Folder, Vec<String>>,
}

impl Steps for Probing {
    fn recover(&self, _: &Limiter) {
        self.probe.said("recover");
    }

    fn sweep(
        &self,
        _: &Pending,
        limiter: &Limiter,
        _: &(dyn Fn() -> bool + Sync),
        _: &(dyn Fn(Heard) + Sync),
    ) -> Swept {
        let places = limiter.take_free();
        self.probe.said(format!("sweep with {}", places.count()));
        self.probe.using(places.count());
        self.probe.done(places.count());
        Swept {
            ignored: self.ignored.clone(),
            ..Swept::default()
        }
    }

    fn measure(&self, _: &Pending, swept: &Swept, _: &Limiter) {
        self.probe.said("measure");
        self.worker.swept(&swept.ignored, &[]);
    }
}

/// A `Measure` that notes each walk in the probe, holding its place while it walks.
struct Walking(Arc<Probe>);

impl Measure for Walking {
    fn kb(&self, paths: &[std::path::PathBuf]) -> Vec<Option<u64>> {
        self.0.using(1);
        self.0.said("du");
        self.0.done(1);
        vec![Some(4); paths.len()]
    }
}

#[test]
fn the_measure_pass_runs_after_recover_and_the_sweep_under_one_limiter() {
    let p = project(&PIECES);
    let state = tempfile::tempdir().unwrap();
    let clock = Arc::new(VirtualClock::new(1_764_000_000_000, 0));
    let probe = Arc::new(Probe::default());
    let volumes = Arc::new(purlis_core::measure::Volumes::new().disk(
        &p.plane,
        120 * super::GB,
        500 * super::GB,
    ));
    let worker = Arc::new(
        Worker::start_counted(
            WorkerBuilt {
                plane: p.plane.clone(),
                data: None,
                time: Arc::clone(&clock) as _,
                measure: Arc::new(Walking(Arc::clone(&probe))),
                // A disk with room: free space is read after the sweep and the pass, and the
                // pace stays the plain one (D3).
                volume: Arc::clone(&volumes) as _,
                shown: Shown::new(),
                limits: Limits::default(),
                changed: None,
                room: None,
                timer_fallback: false,
            },
            Carried::default(),
        )
        .unwrap(),
    );
    assert_eq!(worker.limiter().width, 8);
    // Its first wait, for what it is told.
    clock.until_waiting(1);
    // Two `du` under way when the open sweep starts: it reads with the 6 places left.
    let held = (worker.limiter().take(), worker.limiter().take());
    probe.using(2);
    let (steps_probe, steps_worker, state_at) = (
        Arc::clone(&probe),
        Arc::clone(&worker),
        state.path().to_owned(),
    );
    let sweeper = Sweeper::start(Built {
        plane: p.plane.clone(),
        state: Box::new(move || Ok(state_at.clone())),
        time: Arc::clone(&clock) as _,
        steps: Box::new(move |_| {
            Box::new(Probing {
                probe: Arc::clone(&steps_probe),
                worker: Arc::clone(&steps_worker),
                ignored: readings(&PIECES),
            })
        }),
        limits: Limits::default(),
        measure: Some(Arc::clone(&worker)),
        data: None,
        status: None,
        listed: None,
    })
    .unwrap();
    let walks = || {
        probe
            .order
            .lock()
            .unwrap()
            .iter()
            .filter(|s| *s == "du")
            .count()
    };
    // The sweeper's wait after its run, and the worker's after its pass: both have ended.
    clock.until_waiting(3);
    assert_eq!(walks(), PIECES.len());
    probe.done(2);
    drop(held);

    let order = probe.order.lock().unwrap().clone();
    assert_eq!(
        order[..3],
        ["recover", "sweep with 6", "measure"],
        "{order:?}"
    );
    assert_eq!(
        order[3..].iter().filter(|s| *s == "du").count(),
        PIECES.len()
    );
    assert!(
        probe.most.load(Ordering::SeqCst) <= 8,
        "never more than 8 at once"
    );
    // Every place is back once the walks end.
    assert_eq!(worker.limiter().take_free().count(), 8);
    assert!(
        volumes.reads() >= 1,
        "the disk holding the pieces was read beside the walks"
    );
    drop(sweeper);
}
