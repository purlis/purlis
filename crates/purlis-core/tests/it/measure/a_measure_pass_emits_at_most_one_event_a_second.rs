// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A measure pass says its sizes moved at most once a second** (R-540's later part, design
//! §7.2, D28.17): the launch pass over the 168-folder fixture, each walk taking 90 ms of T1's
//! `VirtualClock`, two at a time, tells its owner (the app's `repos-model-changed` emitter) an
//! exact number of times, never two within `Limits::coalesce_measuring`.
//!
//! The count is worked by hand: the walks end in pairs every 180 ms, at 180, 360… 15,120 ms. The
//! first pair is told at once (180); each later tell is the first pair's end 1 s or more after
//! the last, 1,080 ms apart, so at 180 + 1,080 j for j = 0…13: 14 tells. What the last 900 ms
//! measured is told once the second is up, at 15,220: 15.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use purlis_core::forge::budget::{Time, VirtualClock};
use purlis_core::forklock::counting::Carried;
use purlis_core::measure::Measure;
use purlis_core::measure::worker::{Built, Shown, Worker};
use purlis_core::sweep::Limits;

use super::{advance_to_its_due, project, readings, then_idle};

/// The fixture's folders: 168, as the smart-ide case holds (R-569).
const FOLDERS: usize = 168;

/// A walk that takes 90 ms of the clock.
struct Slow(Arc<VirtualClock>, AtomicUsize);

impl Measure for Slow {
    fn kb(&self, paths: &[std::path::PathBuf]) -> Vec<Option<u64>> {
        self.0.advance(90);
        self.1.fetch_add(1, Ordering::SeqCst);
        vec![Some(4); paths.len()]
    }
}

#[test]
fn a_measure_pass_emits_at_most_one_event_a_second() {
    let pieces: Vec<String> = (0..FOLDERS).map(|n| format!("p{n:03}")).collect();
    let names: Vec<&str> = pieces.iter().map(String::as_str).collect();
    let p = project(&names);
    let clock = Arc::new(VirtualClock::new(1_764_000_000_000, 0));
    let told: Arc<Mutex<Vec<u64>>> = Arc::default();
    let measure = Arc::new(Slow(Arc::clone(&clock), AtomicUsize::new(0)));
    let begun = clock.waits_begun();
    let worker = Worker::start_counted(
        Built {
            plane: p.plane.clone(),
            data: None,
            time: Arc::clone(&clock) as _,
            measure: Arc::clone(&measure) as _,
            // No disk: one byte free of two would read as the floor and set the pace (D3).
            volume: Arc::new(purlis_core::measure::Volumes::new()),
            shown: Shown::new(),
            limits: Limits::default(),
            changed: Some({
                let (told, clock) = (Arc::clone(&told), Arc::clone(&clock));
                Arc::new(move || told.lock().unwrap().push(clock.monotonic()))
            }),
            room: None,
            timer_fallback: false,
        },
        Carried::default(),
    )
    .unwrap();
    clock.until_waiting(begun + 1);

    then_idle(&clock, || worker.swept(&readings(&names), &[]));
    assert_eq!(
        measure.1.load(Ordering::SeqCst),
        FOLDERS,
        "the pass walked each folder"
    );
    assert_eq!(clock.monotonic(), 15_120, "84 pairs of 90 ms walks");
    assert_eq!(
        clock.waiting_for(),
        [15_220],
        "it waits to tell the rest, a second after its last tell"
    );
    advance_to_its_due(&clock, 100);

    let told = told.lock().unwrap().clone();
    assert_eq!(told.len(), 15, "{told:?}");
    assert_eq!(told[0], 180, "the first pair is told at once");
    for pair in told.windows(2) {
        assert!(
            pair[1] - pair[0] >= 1_000,
            "two tells within a second: {told:?}"
        );
    }
    assert_eq!(
        *told.last().unwrap(),
        15_220,
        "the rest once the second is up"
    );
}
