// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **When free space is read** (R-257, D10.6, C31, design §5.4): after each sweep, each trash
//! deletion and each measure pass, and at least every 60 s while a window is shown. The 60 s
//! read pauses while every window is hidden; the event-driven reads do not. Each reading reads
//! each filesystem once, never each folder: two folders on one disk are one read. On T1's
//! `VirtualClock`, with a `Volumes` fake counting its reads.
//!
//! The real read is a `statfs`, which starts no process (T6): that is pinned below too.

use std::sync::Arc;

use purlis_core::forge::budget::VirtualClock;
use purlis_core::forklock::counting::{self, Carried};
use purlis_core::measure::Volumes;
use purlis_core::measure::worker::Shown;

use super::{GB, MINUTE, Recorded, advance_to_its_due, project, readings, then_idle, worker_with};

#[test]
fn free_space_is_read_after_each_event_and_every_sixty_seconds_while_shown() {
    let p = project(&["lane", "other"]);
    let volumes = Arc::new(Volumes::new().disk(&p.plane, 120 * GB, 500 * GB));
    let clock = Arc::new(VirtualClock::new(1_764_000_000_000, 0));
    let shown = Shown::new();
    let worker = worker_with(
        &p.plane,
        &clock,
        &Arc::new(Recorded::default()),
        Arc::clone(&volumes) as _,
        &shown,
        Carried::default(),
        None,
        false,
    );
    assert_eq!(volumes.reads(), 0, "no folder, no disk to read");

    then_idle(&clock, || {
        worker.swept(&readings(&["lane", "other"]), &[]);
    });
    assert_eq!(
        volumes.reads(),
        2,
        "one after the sweep and one after the launch pass, each one read of the one disk"
    );

    then_idle(&clock, || {
        worker.deleted(&p.plane).expect("read");
    });
    assert_eq!(volumes.reads(), 3, "one after the trash deletion");

    advance_to_its_due(&clock, MINUTE);
    assert_eq!(volumes.reads(), 4, "60 s on, shown");
    advance_to_its_due(&clock, MINUTE);
    assert_eq!(volumes.reads(), 5, "and again");

    then_idle(&clock, || shown.set_every_hidden(true));
    clock.advance(10 * MINUTE);
    assert_eq!(
        volumes.reads(),
        5,
        "no periodic read while every window is hidden"
    );

    then_idle(&clock, || {
        worker.deleted(&p.plane).expect("read");
    });
    assert_eq!(volumes.reads(), 6, "a deletion is read, hidden or not");
    then_idle(&clock, || {
        worker.swept(&readings(&["lane", "other"]), &[]);
    });
    assert_eq!(volumes.reads(), 7, "and so is a sweep");
    clock.advance(10 * MINUTE);
    assert_eq!(volumes.reads(), 7);

    then_idle(&clock, || shown.set_every_hidden(false));
    assert_eq!(volumes.reads(), 8, "shown again past its due: read at once");
    advance_to_its_due(&clock, MINUTE);
    assert_eq!(volumes.reads(), 9, "then every 60 s");
}

#[cfg(unix)]
#[test]
fn reading_free_space_starts_no_process() {
    let dir = tempfile::tempdir().unwrap();
    // The control: the scope counts a program started in it, so a zero below is a count.
    let ((), control) = counting::counted(|| {
        let scope = counting::carried();
        scope.enter(|| {
            purlis_core::forklock::output(&mut std::process::Command::new("true"))
                .expect("true runs");
        });
    });
    assert_eq!(control.started, 1, "the control's one program");

    // Both halves of a reading: naming the filesystem and reading its free space.
    let ((), tally) = counting::counted(|| {
        let scope = counting::carried();
        scope.enter(|| {
            let mount = purlis_core::measure::volume::mount(dir.path()).expect("named");
            let (free, size) = purlis_core::measure::volume::free(&mount.name).expect("read");
            assert!(free <= size);
        });
    });
    assert_eq!(tally.started, 0, "{:?}", tally.programs);
}

#[test]
fn a_pass_that_ends_as_every_window_hides_is_read_at_once() {
    // The read after a pass is an event's, so it does not wait for a window to be shown.
    let p = project(&["lane"]);
    let volumes = Arc::new(Volumes::new().disk(&p.plane, 120 * GB, 500 * GB));
    let clock = Arc::new(VirtualClock::new(1_764_000_000_000, 0));
    let shown = Shown::new();
    let worker = worker_with(
        &p.plane,
        &clock,
        &Arc::new(Recorded::hiding(&shown)),
        Arc::clone(&volumes) as _,
        &shown,
        Carried::default(),
        None,
        false,
    );
    then_idle(&clock, || worker.swept(&readings(&["lane"]), &[]));
    assert!(shown.every_hidden(), "the launch pass hid every window");
    assert_eq!(
        volumes.reads(),
        2,
        "one after the sweep and one as the pass ended, hidden"
    );
}
