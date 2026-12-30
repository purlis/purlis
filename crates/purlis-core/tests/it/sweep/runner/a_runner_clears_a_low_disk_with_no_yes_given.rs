// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A runner needs no yes** (D-DISK-5): there is no list on it to say yes on. With no mark of one
//! in its app state it clears a low disk above its floor, where a person's computer would clear
//! nothing yet, and goes on to one step past the threshold, not to where that one would stop.

use super::{Bench, has_its_target};

#[test]
fn a_runner_clears_a_low_disk_with_no_yes_given() {
    purlis_core::unsteered!();
    // 20 GB: the floor is 2, low is 5 and a step 1. A computer with no yes stops at 3.
    for (free, goes) in [(4, [true, true, false]), (1, [true, true, true])] {
        let bench = Bench::new(free, 20);
        let folders = ["one", "two", "three"].map(|piece| bench.built(piece, 1));

        bench.look(120);

        assert!(!bench.state.join("sweep-consent.json").exists());
        assert_eq!(
            folders.each_ref().map(|at| !has_its_target(at)),
            goes,
            "{free} GB free"
        );
    }
}
