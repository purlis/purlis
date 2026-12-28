// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-142, R-146: the queue's bounds** (the #8881 review), each on T1's clock:
//!
//! - a child that runs past `Limits::deleter_runs_at_most` is stopped, and its mark waits for a
//!   later pass, as for a held lock: one child never holds every other mark back for ever;
//! - at the floor, where the unthrottled child cannot be started once the throttled one is
//!   stopped, its mark keeps its place for a later pass, never counted done or dropped;
//! - what a child says on its standard error, its one line of why, is kept for the log, no more
//!   than `Limits::deleter_said_bytes` of it, read while it runs, so a child that says more than
//!   a pipe holds ends rather than waiting for its deadline;
//! - a mark handed on again while its child ran is waiting for a later pass once, named once.

use std::os::unix::fs::PermissionsExt as _;
use std::sync::atomic::Ordering;
use std::time::Duration;

use purlis_core::background::Platform;
use purlis_core::forge::budget::VirtualClock;
use purlis_core::sweep::queue::{Later as _, Queue, Spawned};
use purlis_core::sweep::{FullVolume, Limits};

use super::{Spy, driven, driven_for};

#[test]
fn the_queue_bounds_each_child_and_keeps_what_it_said() {
    purlis_core::unsteered!();
    let exe = std::env::current_exe().unwrap();

    // A child that never ends by itself: stopped at its time, its mark waiting.
    let limits = Limits {
        deleter_runs_at_most: Duration::from_secs(2),
        ..Limits::default()
    };
    let spy = Spy::scripted(&[(50, Some(0))]);
    let room = FullVolume::new();
    let clock = VirtualClock::new(1_764_000_000_000, 0);
    let q = Queue::new(
        &exe,
        Platform::Linux,
        &|_| None,
        &spy,
        &room,
        &clock,
        &limits,
    );
    let mark = super::fresh();
    q.later(mark);
    let (passed, waits) = driven(&q, &clock, &limits, 10);
    assert!(waits <= 10, "stopped within ten polls: {passed:?}");
    assert_eq!(passed.overran, 1, "{passed:?}");
    assert_eq!(spy.stopped.load(Ordering::SeqCst), 1, "{passed:?}");
    assert!(passed.done.is_empty(), "{passed:?}");
    assert_eq!(passed.later, [mark], "{passed:?}");

    // The floor, and no unthrottled start: the mark waits, never done.
    let limits = Limits::default();
    let spy = Spy::scripted(&[(3, Some(0))]);
    spy.refuse_plain.store(true, Ordering::SeqCst);
    let room = FullVolume::new();
    let clock = VirtualClock::new(1_764_000_000_000, 0);
    let q = Queue::new(
        &exe,
        Platform::Linux,
        &|_| None,
        &spy,
        &room,
        &clock,
        &limits,
    );
    q.later(mark);
    let passed = std::thread::scope(|scope| {
        let pass = scope.spawn(|| q.pass());
        clock.until_waiting(1);
        room.set_free(Some(limits.on_disk(room.size()).floor - 1));
        clock.advance(u64::try_from(limits.deleter_poll.as_millis()).unwrap());
        let mut advances = 0;
        while !pass.is_finished() {
            if super::pending(&clock) {
                assert!(advances < 10, "the pass ended within ten polls");
                advances += 1;
                clock.advance(u64::try_from(limits.deleter_poll.as_millis()).unwrap());
            }
            std::thread::yield_now();
        }
        pass.join().unwrap()
    });
    assert_eq!(spy.stopped.load(Ordering::SeqCst), 1, "{passed:?}");
    assert!(passed.done.is_empty(), "{passed:?}");
    assert_eq!(passed.later, [mark], "{passed:?}");
    assert_eq!(q.waiting(), [mark]);

    // What a real child says, kept, and no more than the bound of it.
    let dir = tempfile::tempdir().unwrap();
    let says = dir.path().join("says");
    std::fs::write(
        &says,
        "#!/bin/sh\nprintf 'purlis: mark %s: nothing deleted, it is set aside\\n' \"$2\" >&2\n",
    )
    .unwrap();
    let floods = dir.path().join("floods");
    std::fs::write(
        &floods,
        "#!/bin/sh\nhead -c 300000 /dev/zero | tr '\\0' x >&2\n",
    )
    .unwrap();
    for script in [&says, &floods] {
        std::fs::set_permissions(script, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    // A real process ends in its own time, which no count of polls bounds: driven for up to
    // twenty seconds of it, then stopped at its child's time.
    let limits = Limits {
        deleter_runs_at_most: Duration::from_secs(3600),
        ..Limits::default()
    };
    let room = FullVolume::new();
    for (script, expect) in [
        (
            &says,
            format!("purlis: mark {mark}: nothing deleted, it is set aside"),
        ),
        (&floods, "x".repeat(limits.deleter_said_bytes)),
    ] {
        let clock = VirtualClock::new(1_764_000_000_000, 0);
        let q = Queue::new(
            script,
            Platform::Linux,
            &|_| None,
            &Spawned,
            &room,
            &clock,
            &limits,
        );
        q.later(mark);
        // Plain: started as the queue starts it at the floor, with no wrapper.
        room.set_free(Some(limits.on_disk(room.size()).floor - 1));
        let passed = driven_for(&q, &clock, &limits, Duration::from_secs(20));
        assert_eq!(passed.overran, 0, "it ended by itself: {passed:?}");
        assert_eq!(passed.done, [mark], "{passed:?}");
        assert_eq!(passed.said, [(mark, expect)], "{:?}", script.file_name());
    }

    // Handed on again while its child ran, whose lock was held both times: named once.
    let limits = Limits::default();
    let spy = Spy::scripted(&[(3, Some(75)), (0, Some(75))]);
    let room = FullVolume::new();
    let clock = VirtualClock::new(1_764_000_000_000, 0);
    let q = Queue::new(
        &exe,
        Platform::Linux,
        &|_| None,
        &spy,
        &room,
        &clock,
        &limits,
    );
    q.later(mark);
    let passed = std::thread::scope(|scope| {
        let pass = scope.spawn(|| q.pass());
        clock.until_waiting(1);
        q.later(mark);
        let mut advances = 0;
        while !pass.is_finished() {
            if super::pending(&clock) {
                assert!(advances < 20, "the pass ended within twenty polls");
                advances += 1;
                clock.advance(u64::try_from(limits.deleter_poll.as_millis()).unwrap());
            }
            std::thread::yield_now();
        }
        pass.join().unwrap()
    });
    assert_eq!(passed.started, 2, "{passed:?}");
    assert_eq!(passed.later, [mark], "{passed:?}");
    assert_eq!(q.waiting(), [mark]);
}
