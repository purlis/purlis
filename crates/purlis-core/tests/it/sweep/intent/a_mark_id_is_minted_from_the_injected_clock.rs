// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A mark's id is minted from the injected clock** (R-134's row, design §3.4): the clock set to
//! a known millisecond, a new mark's ULID carries it; and a removal's mark carries the run's
//! time, never the system clock's.

use purlis_core::forge::budget::VirtualClock;
use purlis_core::sweep::{Judge, Memory, Mode, mark_id};

use super::super::super::support;
use super::super::{cut, every, swept};

#[test]
fn a_mark_id_is_minted_from_the_injected_clock() {
    purlis_core::unsteered!();
    let clock = VirtualClock::new(1_764_407_523_456, 0);
    assert_eq!(mark_id(&clock).unwrap().timestamp_ms(), 1_764_407_523_456);
    let two = (mark_id(&clock).unwrap(), mark_id(&clock).unwrap());
    assert_ne!(two.0, two.1, "two in one millisecond are two marks");

    let f = support::plane_with_clone("api");
    cut(&f.plane, "alpha", "api", "on-base");
    let records = Memory::new().unwrap();
    swept(
        &f.plane,
        every(&["alpha"]),
        Mode::You {
            judge: Judge::Finished,
        },
        &records,
    );
    let steps = records.steps();
    assert_eq!(
        steps[0].0.id.timestamp_ms(),
        1_764_000_000_000,
        "the run's time (the helper's), never the clock's"
    );
}
