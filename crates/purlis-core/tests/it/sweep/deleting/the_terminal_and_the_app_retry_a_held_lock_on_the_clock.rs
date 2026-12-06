// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The terminal's wait and the app's queue retry a held lock, on the queue's clock** (A4.2,
//! #8160, R-157, D28.34; review SHOULD 5): a child that answers `LOCK_HELD` is started again
//! after `Limits::deleter_lock_retry`, never sooner, and:
//!
//! - the terminal's [`Foreground::finish`] says "Deleting 1 removed folder…" before each pass,
//!   ends when the child is done, and past `Limits::deleter_lock_retry_most` leaves the mark for
//!   the app, saying how many it left;
//! - the app's queue thread ([`here::drain`]) runs a pass for a mark handed on, again after the
//!   retry while it waits, and ends once the last handle goes and nothing waits.
//!
//! Every wait is on T1's `VirtualClock` (R-606); every test here is named for the sweep.

use std::sync::mpsc;
use std::time::Duration;

use purlis_core::background::Platform;
use purlis_core::forge::budget::{Time as _, VirtualClock};
use purlis_core::sweep::child::{DONE, LATER, LOCK_HELD};
use purlis_core::sweep::here::{self, Foreground};
use purlis_core::sweep::queue::{Later as _, Queue};
use purlis_core::sweep::{FullVolume, Limits};

use super::Spy;

/// A minute between tries, three at most.
fn limits() -> Limits {
    Limits {
        deleter_lock_retry: Duration::from_secs(60),
        deleter_lock_retry_most: Duration::from_secs(180),
        ..Limits::default()
    }
}

/// Runs `work` beside the clock, each wait it is in moved on to exactly when it ends, until it
/// returns; what it returned, and how far the clock moved. Work that turns with the clock
/// standing still for a million turns of this loop is spinning: `spy` is poisoned, so its next
/// start panics and the test fails rather than hangs.
fn on_the_clock<T: Send>(
    clock: &VirtualClock,
    spy: &Spy,
    work: impl FnOnce() -> T + Send,
) -> (T, u64) {
    let began = clock.monotonic();
    std::thread::scope(|scope| {
        let running = scope.spawn(work);
        let (mut moves, mut still) = (0, 0u64);
        while !running.is_finished() {
            let now = clock.monotonic();
            if let Some(next) = clock.waiting_for().into_iter().filter(|at| *at > now).min() {
                moves += 1;
                still = 0;
                assert!(moves < 1000, "the work ended within a thousand waits");
                clock.advance(next - now);
            } else {
                still += 1;
                if still > 1_000_000 {
                    spy.poisoned
                        .store(true, std::sync::atomic::Ordering::SeqCst);
                }
            }
            std::thread::yield_now();
        }
        (
            running
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic)),
            clock.monotonic() - began,
        )
    })
}

#[test]
fn the_terminal_s_wait_retries_a_held_lock_on_the_clock_then_ends() {
    purlis_core::unsteered!();
    let exe = std::env::current_exe().unwrap();
    let limits = limits();
    let retry = u64::try_from(limits.deleter_lock_retry.as_millis()).unwrap();

    // Held once, then done: two passes, a retry's wait between them, nothing left.
    let spy = Spy::scripted(&[(0, Some(i32::from(LOCK_HELD))), (0, Some(i32::from(DONE)))]);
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
    q.later(super::fresh());
    let foreground = Foreground::over(q);
    let ((left, said), moved) = on_the_clock(&clock, &spy, || {
        let mut said = Vec::new();
        let left = foreground.finish(&mut |line| {
            said.push(line.to_string().trim_start_matches("• ").to_owned());
        });
        (left, said)
    });
    assert_eq!(left, 0, "{said:?}");
    assert_eq!(
        said,
        ["Deleting 1 removed folder…", "Deleting 1 removed folder…"]
    );
    assert!(moved >= retry, "tried again only after its wait: {moved}");
    assert_eq!(spy.commands.lock().unwrap().len(), 2);

    // Held every time: tried at 0, then after the queue's doubled waits, a minute and two, at
    // 1 and 3 minutes; the next would come past three minutes, so the mark is left for the app.
    let spy = Spy::scripted(&[(0, Some(i32::from(LOCK_HELD))); 10]);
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
    q.later(super::fresh());
    let foreground = Foreground::over(q);
    let ((left, said), moved) = on_the_clock(&clock, &spy, || {
        let mut said = Vec::new();
        let left = foreground.finish(&mut |line| {
            said.push(line.to_string().trim_start_matches("• ").to_owned());
        });
        (left, said)
    });
    let most = u64::try_from(limits.deleter_lock_retry_most.as_millis()).unwrap();
    assert_eq!(left, 1, "left for the app: {said:?}");
    assert_eq!(spy.commands.lock().unwrap().len(), 3, "a child at each try");
    assert_eq!(
        said, ["Deleting 1 removed folder…"; 3],
        "said before each pass that starts one, never before one that starts nothing"
    );
    assert_eq!(moved, most, "it gave up at its most: {moved}");
}

#[test]
fn the_app_s_queue_retries_a_held_lock_on_the_clock_and_ends_with_its_handles() {
    purlis_core::unsteered!();
    let exe = std::env::current_exe().unwrap();
    let limits = limits();
    let retry = u64::try_from(limits.deleter_lock_retry.as_millis()).unwrap();
    let spy = Spy::scripted(&[(0, Some(i32::from(LOCK_HELD))), (0, Some(i32::from(DONE)))]);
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
    let (to, from) = mpsc::channel();
    to.send(mark).unwrap();
    // The last handle goes while the mark still waits: the thread finishes it first.
    drop(to);
    let queue = &q;
    let ((), moved) = on_the_clock(&clock, &spy, move || here::drain(queue, &from, &|| {}));
    let started = spy.commands.lock().unwrap().len();
    assert_eq!(started, 2, "held, then tried again and done");
    assert!(moved >= retry, "tried again only after its wait: {moved}");
    assert!(q.waiting().is_empty());
}

/// The terminal's wait for one mark, its child as `spy` scripts it: what was left, what was
/// said, and how far the clock moved.
fn finished(spy: &Spy, limits: &Limits) -> (usize, Vec<String>, u64) {
    let exe = std::env::current_exe().unwrap();
    let room = FullVolume::new();
    let clock = VirtualClock::new(1_764_000_000_000, 0);
    let q = Queue::new(&exe, Platform::Linux, &|_| None, spy, &room, &clock, limits);
    q.later(super::fresh());
    let foreground = Foreground::over(q);
    let ((left, said), moved) = on_the_clock(&clock, spy, || {
        let mut said = Vec::new();
        let left = foreground.finish(&mut |line| {
            said.push(line.to_string().trim_start_matches("• ").to_owned());
        });
        (left, said)
    });
    (left, said, moved)
}

/// **A child that asks for a later run every time, or that never starts, is tried again after
/// a wait and given up on at the most** (review of #9005, delta MUST): a mark waiting with no
/// lock held waited no time, so the terminal said "Deleting…" and started a child for ever.
#[test]
fn the_terminal_s_wait_gives_up_on_a_child_that_never_finishes_or_never_starts() {
    purlis_core::unsteered!();
    let limits = limits();
    let most = u64::try_from(limits.deleter_lock_retry_most.as_millis()).unwrap();

    let spy = Spy::scripted(&[(0, Some(i32::from(LATER))); 10]);
    let (left, said, moved) = finished(&spy, &limits);
    assert_eq!(left, 1, "left for the app: {said:?}");
    assert_eq!(
        spy.commands.lock().unwrap().len(),
        3,
        "tried at 0, 1 and 3 minutes: {said:?}"
    );
    assert_eq!(said.len(), 3, "{said:?}");
    assert_eq!(moved, most);

    let spy = Spy::default();
    spy.refuse_next
        .store(usize::MAX, std::sync::atomic::Ordering::SeqCst);
    let (left, said, moved) = finished(&spy, &limits);
    assert_eq!(left, 1, "left for the app: {said:?}");
    assert!(spy.commands.lock().unwrap().is_empty());
    assert_eq!(said.len(), 3, "a pass at 0, 1 and 3 minutes: {said:?}");
    assert_eq!(moved, most);
}

/// **The app's queue waits between passes for a child that asks for a later run, or that does
/// not start** (review of #9005, delta MUST): with no wait, its thread spun for as long as the
/// app was open.
#[test]
fn the_app_s_queue_waits_between_passes_that_finish_nothing() {
    purlis_core::unsteered!();
    let exe = std::env::current_exe().unwrap();
    let limits = limits();
    let retry = u64::try_from(limits.deleter_lock_retry.as_millis()).unwrap();
    let room = FullVolume::new();
    for refused in [false, true] {
        let spy = if refused {
            let spy = Spy::default();
            // Two starts refused, each the lowered command and then the plain one.
            spy.refuse_next
                .store(4, std::sync::atomic::Ordering::SeqCst);
            spy
        } else {
            Spy::scripted(&[(0, Some(i32::from(LATER))), (0, Some(i32::from(LATER)))])
        };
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
        let (to, from) = mpsc::channel();
        to.send(super::fresh()).unwrap();
        drop(to);
        let queue = &q;
        let ((), moved) = on_the_clock(&clock, &spy, move || here::drain(queue, &from, &|| {}));
        assert_eq!(
            spy.tried.load(std::sync::atomic::Ordering::SeqCst),
            if refused { 5 } else { 3 },
            "refused {refused}: twice not done, then done"
        );
        assert!(
            moved >= 2 * retry,
            "refused {refused}: a wait before each pass again: {moved}"
        );
        assert!(q.waiting().is_empty());
    }
}

/// **R-628: the app's queue tells the app once a child ended** (A4.2b, #8160): the child's own
/// lines (a `set_aside` where its entry changed after `removed`, a `deleted`) tell no one, so the
/// app reads its marks again on this. A pass whose child only found the lock held tells nothing.
#[test]
fn the_app_s_queue_tells_the_app_once_a_child_ended() {
    purlis_core::unsteered!();
    let exe = std::env::current_exe().unwrap();
    let limits = limits();
    let spy = Spy::scripted(&[(0, Some(i32::from(LOCK_HELD))), (0, Some(i32::from(DONE)))]);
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
    let (to, from) = mpsc::channel();
    to.send(super::fresh()).unwrap();
    drop(to);
    let told = std::sync::atomic::AtomicUsize::new(0);
    let (queue, counted) = (&q, &told);
    let reaped = move || {
        counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    };
    on_the_clock(&clock, &spy, move || here::drain(queue, &from, &reaped));
    assert_eq!(spy.commands.lock().unwrap().len(), 2, "held, then done");
    assert_eq!(
        told.load(std::sync::atomic::Ordering::SeqCst),
        1,
        "told once, after the child that ended, not after the held lock"
    );
}
