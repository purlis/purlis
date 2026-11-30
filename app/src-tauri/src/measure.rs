// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The real measure and the real disk** (D1, design §5.2, §5.4): the app's
//! [`purlis_core::measure::Measure`], one `du` walk per folder in the background class, and its
//! [`purlis_core::measure::Volume`], the filesystem's free space. D2's worker drives the first,
//! D3's `Pressure` reads the second; the core's tests use the fakes beside the traits.

use std::io;
use std::path::{Path, PathBuf};

use purlis_core::measure::{Measure, Volume};

#[cfg(test)]
mod tests;

/// **`du`, one walk per folder**, started in the background class
/// ([`purlis_core::background::Background::here`]).
#[cfg_attr(
    not(test),
    allow(dead_code, reason = "D2's worker is its first caller")
)]
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct Du;

impl Measure for Du {
    fn kb(&self, paths: &[PathBuf]) -> Vec<Option<u64>> {
        purlis_core::measure::du::walk(&purlis_core::background::Background::here(), paths)
    }
}

/// **The disk's free space**: `statfs` on macOS, `statvfs` elsewhere
/// ([`purlis_core::measure::volume::free`]).
#[cfg_attr(
    not(test),
    allow(dead_code, reason = "D3's Pressure is its first caller")
)]
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct FreeSpace;

impl Volume for FreeSpace {
    fn free(&self, at: &Path) -> io::Result<(u64, u64)> {
        purlis_core::measure::volume::free(at)
    }
}
