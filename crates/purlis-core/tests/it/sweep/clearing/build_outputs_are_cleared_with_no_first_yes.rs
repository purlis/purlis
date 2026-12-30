// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-006, as D-DISK-5 changes D17.5**: purlis asks for no yes before it clears build outputs by
//! itself, a folder whose commits are on its base and an ended chat's at any free space, any other
//! only while the disk is low. Until #10749 nothing went above the floor before the first yes. Each
//! clearing has a Removed line. The person's own clearing is the person's act.

use purlis_core::reposmodel::Pressure;
use purlis_core::sweep::{ClearedBecause, Limits, RemovedWhy, may_clear};

use super::{Ask, Bench};

const GB: u64 = 1_000_000_000;

#[test]
fn build_outputs_are_cleared_with_no_first_yes() {
    purlis_core::unsteered!();
    let at = |free: u64| Pressure::next(free * GB, 400 * GB, &Pressure::Off, &Limits::default());
    for because in [
        ClearedBecause::ReachedBase,
        ClearedBecause::ChatEnded,
        ClearedBecause::You,
    ] {
        for free in [300, 16, 14] {
            assert!(may_clear(&at(free), because), "{because:?}, {free} GB free");
        }
    }
    assert!(!may_clear(&at(300), ClearedBecause::Pressure), "roomy");
    assert!(may_clear(&at(16), ClearedBecause::Pressure), "low");
    assert!(may_clear(&at(14), ClearedBecause::Pressure), "the floor");

    let bench = Bench::built(&["target"]);
    let target = bench.at("one").join("target");
    let now = bench.later();
    let cleared = bench.clear(
        &Ask {
            because: ClearedBecause::ReachedBase,
            reached_base: true,
            ..Ask::default()
        },
        std::slice::from_ref(&target),
        now,
    );
    assert_eq!(cleared.entries, [target], "{cleared:?}");
    let lines = bench.removed(now);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert_eq!(
        lines[0].why,
        RemovedWhy::BuildOutputsCleared {
            because: ClearedBecause::ReachedBase
        }
    );
}
