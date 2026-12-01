// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The measure queue and worker** (D2, #8162, design §5.2, §5.3): sizes kept in the model, at
//! a pace that never competes with the person's work. Every test here is named for the measure,
//! so the no-sleep lint reads it (R-606).

use purlis_core::forge::budget::VirtualClock;
use purlis_core::sweep::{Folder, Timestamp};

mod the_measure_queue_is_pure_on_an_injected_clock;
mod the_measure_queue_keeps_its_pace;
mod the_measure_takes_the_sweeps_ignored_reading_and_starts_no_git;

/// The folder `piece` of `api` in `alpha`.
pub(super) fn folder(piece: &str) -> Folder {
    Folder {
        ws: "alpha".into(),
        repo: "api".into(),
        piece: piece.into(),
    }
}

/// The moment `clock` reads now.
pub(super) fn at(clock: &VirtualClock) -> Timestamp {
    Timestamp::read(clock)
}

/// One second, in the clock's milliseconds.
pub(super) const SECOND: u64 = 1_000;

/// One minute, in the clock's milliseconds.
pub(super) const MINUTE: u64 = 60 * SECOND;
