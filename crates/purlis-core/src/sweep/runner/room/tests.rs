// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::sync::Mutex;

use super::*;

/// A clock on which each wait passes at once.
#[derive(Default)]
struct Passing(Mutex<u64>);

impl Time for Passing {
    fn wall(&self) -> u64 {
        self.monotonic()
    }

    fn monotonic(&self) -> u64 {
        *self.0.lock().unwrap()
    }

    fn wait_until(&self, at: u64) {
        let mut now = self.0.lock().unwrap();
        *now = at.max(*now);
    }

    fn wait_until_or(&self, at: u64, _: &dyn Fn() -> bool) -> bool {
        self.wait_until(at);
        true
    }

    fn wake(&self) {}
}

#[test]
fn what_was_cleared_is_waited_for_until_it_comes_free_and_no_longer_than_the_limit() {
    let time = Passing::default();
    comes_free(&time, 20_000, || time.monotonic() < 3_000, || 5);
    assert_eq!(time.monotonic(), 3_000, "until there is room");

    let time = Passing::default();
    comes_free(&time, 20_000, || true, || 5);
    assert_eq!(time.monotonic(), 20_000, "never past the limit");

    let time = Passing::default();
    let coming = || u64::from(time.monotonic() < 1_000);
    comes_free(&time, 20_000, || true, coming);
    assert_eq!(time.monotonic(), 1_000, "until nothing more comes");
}
