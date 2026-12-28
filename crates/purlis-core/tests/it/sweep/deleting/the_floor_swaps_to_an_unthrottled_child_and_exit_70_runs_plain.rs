// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-146: priority, through the spawn seam**: at the floor the throttled child is stopped
//! and an unthrottled one started on what is left; a wrapper that exits 70, or cannot be
//! started, runs the child plain, and the queue keeps the fact for A4.2's doctor row.

use std::sync::atomic::Ordering;

use purlis_core::background::Platform;
use purlis_core::forge::budget::VirtualClock;
use purlis_core::sweep::FullVolume;
use purlis_core::sweep::Limits;
use purlis_core::sweep::queue::{Later as _, Queue};

use super::Spy;

fn queue<'a>(
    spy: &'a Spy,
    room: &'a FullVolume,
    clock: &'a VirtualClock,
    limits: &'a Limits,
) -> Queue<'a> {
    Queue::new(
        &std::env::current_exe().unwrap(),
        Platform::Linux,
        &|_| None,
        spy,
        room,
        clock,
        limits,
    )
}

#[test]
fn the_floor_swaps_to_an_unthrottled_child_and_exit_70_runs_plain() {
    purlis_core::unsteered!();
    let limits = Limits::default();

    // The floor reached while a throttled child runs: it is stopped, an unthrottled one ends it.
    // The throttled child would end by itself after a few polls, so a queue that never swaps
    // fails the asserts below rather than waiting for ever.
    let spy = Spy::scripted(&[(3, Some(0)), (0, Some(0))]);
    let room = FullVolume::new();
    let clock = VirtualClock::new(1_764_000_000_000, 0);
    let q = queue(&spy, &room, &clock, &limits);
    let mark = super::fresh();
    q.later(mark);
    let passed = std::thread::scope(|scope| {
        let pass = scope.spawn(|| q.pass());
        clock.until_waiting(1);
        room.set_free(Some(limits.on_disk(room.size()).floor - 1));
        clock.advance(limits.deleter_poll.as_millis() as u64);
        // Each later wait of the pass's moved on, a bounded number of times.
        let mut advances = 0;
        while !pass.is_finished() {
            if super::pending(&clock) {
                assert!(advances < 10, "the pass ended within ten polls");
                advances += 1;
                clock.advance(limits.deleter_poll.as_millis() as u64);
            }
            std::thread::yield_now();
        }
        pass.join().unwrap()
    });
    assert_eq!(spy.stopped.load(Ordering::SeqCst), 1, "{passed:?}");
    let started = spy.started();
    assert_eq!(started.len(), 2, "{started:?}");
    assert!(started[0].1, "throttled first");
    assert!(!started[1].1, "then unthrottled on what is left");
    assert_eq!(started[1].0.last(), Some(&mark.to_string().into()));
    assert_eq!(passed.done, [mark]);
    assert_eq!(passed.swapped, 1);

    // The wrapper exits 70: plain, and the fact kept.
    let spy = Spy::scripted(&[(0, Some(70)), (0, Some(0))]);
    let room = FullVolume::new();
    let clock = VirtualClock::new(1_764_000_000_000, 0);
    let q = queue(&spy, &room, &clock, &limits);
    q.later(mark);
    assert!(q.ran_plain().is_none());
    let passed = q.pass();
    assert_eq!(passed.done, [mark], "{passed:?}");
    let started = spy.started();
    assert_eq!(
        started.iter().map(|s| s.1).collect::<Vec<_>>(),
        [true, false]
    );
    assert!(
        q.ran_plain().is_some_and(|why| why.contains("70")),
        "{:?}",
        q.ran_plain()
    );

    // The wrapper cannot be started: plain, and the fact kept.
    let spy = Spy::default();
    spy.refuse_lowered.store(true, Ordering::SeqCst);
    let q = queue(&spy, &room, &clock, &limits);
    q.later(mark);
    let passed = q.pass();
    assert_eq!(passed.done, [mark], "{passed:?}");
    assert_eq!(passed.plain, 1);
    assert!(q.ran_plain().is_some());
}
