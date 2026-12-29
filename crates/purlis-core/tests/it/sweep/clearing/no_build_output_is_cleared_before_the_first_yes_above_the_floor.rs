// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-006** (D17.5): before the first yes purlis clears nothing by itself above the 15 GB
//! floor, a folder whose commits are on its base included; under it, that folder's unused
//! `target/` goes, with a Removed line. The person's own clearing is the person's act.

use purlis_core::reposmodel::Pressure;
use purlis_core::sweep::{ClearedBecause, Limits, RemovedWhy, may_clear};

use super::{Ask, Bench};

const GB: u64 = 1_000_000_000;

#[test]
fn no_build_output_is_cleared_before_the_first_yes_above_the_floor() {
    purlis_core::unsteered!();
    let at = |free: u64| Pressure::next(free * GB, 400 * GB, &Pressure::Off, &Limits::default());
    for because in [
        ClearedBecause::ReachedBase,
        ClearedBecause::Pressure,
        ClearedBecause::ChatEnded,
    ] {
        assert!(!may_clear(None, &at(300), because), "{because:?}, roomy");
        assert!(!may_clear(None, &at(16), because), "{because:?}, low");
        assert!(may_clear(None, &at(14), because), "{because:?}, the floor");
    }
    assert!(may_clear(None, &at(300), ClearedBecause::You));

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
