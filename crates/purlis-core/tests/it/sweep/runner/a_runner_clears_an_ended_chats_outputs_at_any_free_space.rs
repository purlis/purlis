// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Whatever the disk, an ended chat's build outputs go and no yes is asked. Until #10749 a runner
//! was given a yes of its own, and one without it cleared nothing above the floor.

use super::{Bench, has_its_target};

#[test]
fn a_runner_clears_an_ended_chats_outputs_at_any_free_space() {
    purlis_core::unsteered!();
    for free in [300, 40, 1] {
        let bench = Bench::new(free, 400);
        let ended = bench.built("ended", 1);
        bench.knows("a", &ended, true);
        bench.look(100_000);
        assert!(!has_its_target(&ended), "{free} GB free");
    }
}
