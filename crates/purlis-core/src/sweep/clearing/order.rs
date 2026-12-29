// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Which folder's build outputs go first** (R-238, `docs/disk.md`): one pure rule, which every
//! clearing purlis starts by itself follows.

use std::cmp::Ordering;

use jiff::Timestamp;

/// **What the order reads of a folder whose build outputs may go.**
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rank {
    /// Whether its commits reached its base.
    pub reached_base: bool,
    /// When it was last used.
    pub unused_since: Timestamp,
    /// What its build outputs held when last measured, in bytes.
    pub bytes: u64,
}

/// **The order**: a folder whose commits reached its base before any other, then the longest
/// unused, then the largest.
pub fn first(a: &Rank, b: &Rank) -> Ordering {
    b.reached_base
        .cmp(&a.reached_base)
        .then(a.unused_since.cmp(&b.unused_since))
        .then(b.bytes.cmp(&a.bytes))
}
