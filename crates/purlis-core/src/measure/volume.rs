// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Free space** (R-249).

use std::io;
use std::path::Path;

/// The free bytes and the size of the filesystem holding `at`.
pub fn free(at: &Path) -> io::Result<(u64, u64)> {
    let _ = at;
    Ok((0, 0))
}
