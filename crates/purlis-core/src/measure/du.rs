// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **One `du` walk per folder** (R-244, D5.1, D5.3, D10.2, C28).

use std::ffi::OsString;
use std::io::BufRead;
use std::path::{Path, PathBuf};

use crate::background::Background;

/// The program.
pub const DU: &str = "du";

/// `du`'s arguments for one walk of `folder` reaching each of `inside`.
pub fn args(folder: &Path, inside: &[PathBuf]) -> Vec<OsString> {
    let _ = (folder, inside);
    Vec::new()
}

/// Each of `wanted`'s figure in KiB, read from `du`'s output.
pub fn read(out: impl BufRead, wanted: &[PathBuf]) -> Vec<Option<u64>> {
    let _ = out;
    vec![None; wanted.len()]
}

/// The real walk.
pub fn walk(background: &Background<'_>, paths: &[PathBuf]) -> Vec<Option<u64>> {
    let _ = background;
    vec![None; paths.len()]
}
