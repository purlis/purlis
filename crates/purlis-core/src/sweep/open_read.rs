// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The open read's measured ceiling, kept apart from `sweep.rs`, where every number is a
//! [`super::Limits`] field (R-002): this one is a measurement the tests hold the read to, not a
//! limit the sweep runs by.

/// **`k`, the open read's ceiling** (R-626, design §12): the processes the open read starts
/// per folder, measured on the 168-folder fixture by the run of 2026-11-30 (V1.2, #8129), the
/// two `worktree list` starts aside: 34, lowered to 23 by D2 (#8162, 2026-12-01), as a folder's
/// reading takes its ignored paths from its one `at_risk`. Defined here once, for the test that measures it
/// (`the_open_read_starts_at_most_k_processes_per_folder`) and the app's that reads it behind
/// the kept readings (R-556, M5); phase 2's M5 and phase 3's B5 lower it, and never raise it.
pub const OPEN_READ_K: usize = 23;
