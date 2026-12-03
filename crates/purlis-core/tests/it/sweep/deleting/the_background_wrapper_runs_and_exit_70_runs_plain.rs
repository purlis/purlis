// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **C-19, R-146: the smoke under the real wrapper**, through D1's `Background` seam: a child
//! that is `true` runs under `taskpolicy -b` on macOS and `ionice -c3 nice -n 19` on Linux and
//! ends done; where the wrapper exits 70 (macOS inside a sandbox that denies `setpriority`) it
//! runs plain and the fact is kept. Run on Linux in CI and on the lane's Mac with plain
//! `cargo test`.

use purlis_core::background::Platform;
use purlis_core::forge::budget::VirtualClock;
use purlis_core::sweep::Limits;
use purlis_core::sweep::queue::{DiskOf, Later as _, Queue, Spawned};

#[test]
fn the_background_wrapper_runs_and_exit_70_runs_plain() {
    purlis_core::unsteered!();
    let limits = Limits::default();
    let clock = VirtualClock::new(1_764_000_000_000, 0);
    let room = DiskOf(std::env::temp_dir());
    let truth = if cfg!(target_os = "macos") {
        "/usr/bin/true"
    } else {
        "/bin/true"
    };
    let q = Queue::new(
        std::path::Path::new(truth),
        Platform::this(),
        &|_| None,
        &Spawned,
        &room,
        &clock,
        &limits,
    );
    let mark = super::fresh();
    q.later(mark);
    let passed = std::thread::scope(|scope| {
        let pass = scope.spawn(|| q.pass());
        while !pass.is_finished() {
            if !clock.waiting_for().is_empty() {
                clock.advance(limits.deleter_poll.as_millis() as u64);
            }
            std::thread::yield_now();
        }
        pass.join().unwrap()
    });
    println!("passed {passed:?}, plain {:?}", q.ran_plain());
    assert_eq!(passed.done, [mark], "{passed:?}");
    if passed.plain > 0 {
        assert!(q.ran_plain().is_some(), "a plain run keeps its fact");
        assert!(
            cfg!(target_os = "macos"),
            "on Linux ionice -t never refuses: {:?}",
            q.ran_plain()
        );
    } else {
        assert!(q.ran_plain().is_none());
    }
}
