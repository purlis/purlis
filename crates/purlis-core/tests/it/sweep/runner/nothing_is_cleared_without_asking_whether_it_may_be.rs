// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! `sweep::clear` does not ask whether it may run, so the look asks `may_clear` before each: with
//! no yes, where a runner has its own, nothing goes above the floor.

use super::{Bench, has_its_target};

#[test]
fn nothing_is_cleared_without_asking_whether_it_may_be() {
    purlis_core::unsteered!();
    for (free, goes) in [(300, false), (40, false), (1, true)] {
        let bench = Bench::allowed(free, 400, None);
        let ended = bench.built("ended", 1);
        bench.knows("a", &ended, true);
        bench.look(100_000);
        assert_eq!(!has_its_target(&ended), goes, "{free} GB free");
    }
}
