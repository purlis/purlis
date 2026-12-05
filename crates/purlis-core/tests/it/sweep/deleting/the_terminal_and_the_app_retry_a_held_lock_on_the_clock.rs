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
use purlis_core::sweep::child::{DONE, LOCK_HELD};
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
/// returns; what it returned, and how far the clock moved.
fn on_the_clock<T: Send>(clock: &VirtualClock, work: impl FnOnce() -> T + Send) -> (T, u64) {
    let began = clock.monotonic();
    std::thread::scope(|scope| {
        let running = scope.spawn(work);
        let mut moves = 0;
        while !running.is_finished() {
            let now = clock.monotonic();
            if let Some(next) = clock.waiting_for().into_iter().filter(|at| *at > now).min() {
                moves += 1;
                assert!(moves < 1000, "the work ended within a thousand waits");
                clock.advance(next - now);
            }
            std::thread::yield_now();
        }
        (running.join().unwrap(), clock.monotonic() - began)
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
    let ((left, said), moved) = on_the_clock(&clock, || {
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
    let ((left, said), moved) = on_the_clock(&clock, || {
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
    let ((), moved) = on_the_clock(&clock, move || here::drain(queue, &from));
    let started = spy.commands.lock().unwrap().len();
    assert_eq!(started, 2, "held, then tried again and done");
    assert!(moved >= retry, "tried again only after its wait: {moved}");
    assert!(q.waiting().is_empty());
}
