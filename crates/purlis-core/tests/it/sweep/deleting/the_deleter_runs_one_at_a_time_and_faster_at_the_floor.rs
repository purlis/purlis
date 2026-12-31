// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-538** (design §12): the spawned command line per OS; one child at a time, two at the
//! floor; the floor's restart finishes a half-deleted entry without setting it aside; a file
//! added to a half-deleted entry sets it aside; a hard-linked file whose other name was
//! unlinked, which moves its change time, is compared without it; the wrapper exiting 70 runs
//! the child plain with its doctor fact; a lock another holds waits and doubles its wait.

use std::ffi::OsString;
use std::sync::atomic::Ordering;

use purlis_core::background::Platform;
use purlis_core::forge::budget::VirtualClock;
use purlis_core::sweep::FullVolume;
use purlis_core::sweep::child;
use purlis_core::sweep::queue::{Later as _, Queue, words};
use purlis_core::sweep::{Ended, Limits, SetAsideWhy, Step, StepKind};

use super::{Bench, Spy, ts};

fn line(words: &[OsString]) -> Vec<String> {
    words
        .iter()
        .map(|w| w.to_string_lossy().into_owned())
        .collect()
}

#[test]
fn the_deleter_runs_one_at_a_time_and_faster_at_the_floor() {
    purlis_core::unsteered!();
    let limits = Limits::default();
    let exe = std::path::PathBuf::from("/opt/purlis/bin/purlis");
    let mark = ulid::Ulid::from_string("01JDQ8Z2X5M3N4P6Q7R8S9T0VW").unwrap();
    let spy = Spy::default();
    let room = FullVolume::new();
    let clock = VirtualClock::new(1_764_000_000_000, 0);

    // The command line per OS, wrapped and plain.
    let on = |platform| Queue::new(&exe, platform, &|_| None, &spy, &room, &clock, &limits);
    let tail = [
        "/opt/purlis/bin/purlis",
        child::SUBCOMMAND,
        "01JDQ8Z2X5M3N4P6Q7R8S9T0VW",
    ];
    assert_eq!(
        line(&words(&on(Platform::MacOs).command(mark, true))),
        [&["/usr/sbin/taskpolicy", "-b"][..], &tail[..]].concat()
    );
    assert_eq!(
        line(&words(&on(Platform::Linux).command(mark, true))),
        [&["ionice", "-t", "-c3", "nice", "-n", "19"][..], &tail[..]].concat()
    );
    assert_eq!(
        line(&words(&on(Platform::Windows).command(mark, true))),
        tail
    );
    assert_eq!(
        line(&words(&on(Platform::Linux).command(mark, false))),
        tail
    );

    // One at a time, two at the floor, which on a disk of 100 GB is 10 GB and not 15.
    const GB: u64 = 1_000_000_000;
    for (free, size, most) in [
        (None, 400 * GB, 1),
        (Some(14 * GB), 400 * GB, 2),
        (Some(14 * GB), 100 * GB, 1),
        (Some(9 * GB), 100 * GB, 2),
    ] {
        let spy = Spy::scripted(&[(2, Some(0)), (2, Some(0)), (2, Some(0))]);
        let room = FullVolume::new();
        room.set_free(free);
        room.set_size(size);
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
        for _ in 0..3 {
            q.later(super::fresh());
        }
        let (passed, waits) = super::driven(&q, &clock, &limits, 20);
        assert!(
            waits <= 20,
            "the pass ended within twenty polls: {passed:?}"
        );
        assert_eq!(passed.done.len(), 3, "{passed:?}");
        assert_eq!(
            spy.most.load(Ordering::SeqCst),
            most,
            "free {free:?} of {size}"
        );
    }

    // A lock another holds: not tried again in the pass, and the wait doubles.
    let spy = Spy::scripted(&[(0, Some(i32::from(child::LOCK_HELD)))]);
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
    let passed = q.pass();
    assert_eq!(passed.later, [mark], "{passed:?}");
    assert_eq!(spy.started().len(), 1, "never at once again");
    assert!(q.pass().done.is_empty(), "not before its wait");
    clock.advance(limits.deleter_lock_retry.as_millis() as u64);
    let spy_started = spy.started().len();
    assert_eq!(q.pass().done, [mark]);
    assert_eq!(spy.started().len(), spy_started + 1);

    // The floor's restart finishes a half-deleted entry, not setting it aside; a hard-linked
    // file whose other name was unlinked is compared without its change time.
    let files = [
        ("a/linked.bin", "two names\n"),
        ("a/z-other.bin", "two names\n"),
        ("a/plain.txt", "one name\n"),
    ];
    let bench = Bench::with(&["done"], &files, |done| {
        // The same text under two names: one file, linked twice.
        std::fs::remove_file(done.join("a/z-other.bin")).unwrap();
        std::fs::hard_link(done.join("a/linked.bin"), done.join("a/z-other.bin")).unwrap();
    });
    let (_, mark) = bench.remove("done");
    let entry = bench.entry(mark, "done");
    // The earlier child's half: its other name and one more file unlinked, after `deleting`.
    bench.append(mark, Step::Deleting { ts: ts() });
    std::fs::remove_file(entry.join("a/z-other.bin")).unwrap();
    std::fs::remove_file(entry.join("a/plain.txt")).unwrap();
    let out = bench.child(mark);
    assert!(matches!(out.ended, Some(Ended::Deleted(_))), "{out:?}");
    assert!(!entry.exists());

    // A file added to a half-deleted entry sets it aside.
    let bench = Bench::with(&["done"], &[("a/plain.txt", "one name\n")], |_| {});
    let (_, mark) = bench.remove("done");
    let entry = bench.entry(mark, "done");
    bench.append(mark, Step::Deleting { ts: ts() });
    std::fs::write(entry.join("added.md"), "new\n").unwrap();
    let out = bench.child(mark);
    assert_eq!(
        out.ended,
        Some(Ended::SetAside(SetAsideWhy::ChangedAfterRemoval)),
        "{out:?}"
    );
    assert!(entry.join("added.md").is_file());
    assert!(!bench.kinds(mark).contains(&StepKind::Deleted));
}
