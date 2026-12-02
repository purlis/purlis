// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Free space** (R-249, C30, C56): what the filesystem holding a path has free for this user,
//! and its size, in bytes.
//!
//! - **macOS**: `statfs` (`f_bavail × f_bsize`). Its `statvfs` keeps block counts in 32 bits
//!   (`typedef unsigned int __darwin_fsblkcnt_t; /* Used by statvfs */`), which wrap above 16 TiB
//!   at 4 KiB blocks.
//! - **Elsewhere on Unix**: `statvfs` (`f_bavail × f_frsize`), as `lfsupload.rs` reads it.
//! - **Windows**: not read yet. No safe crate in the workspace answers it, and Windows' measure
//!   is phase 4's G1, which brings one; until then it answers `Unsupported`, which every reader
//!   takes as "free space unknown".
//!
//! **Never used for `bytes_freed`** (C56): other programs move free space too.

use std::io;
use std::path::{Path, PathBuf};

/// The free bytes and the size of the filesystem holding `at`.
#[cfg(target_os = "macos")]
pub fn free(at: &Path) -> io::Result<(u64, u64)> {
    let fs = rustix::fs::statfs(at)?;
    let block = u64::from(fs.f_bsize);
    Ok((
        fs.f_bavail.saturating_mul(block),
        fs.f_blocks.saturating_mul(block),
    ))
}

/// The free bytes and the size of the filesystem holding `at`.
#[cfg(all(unix, not(target_os = "macos")))]
pub fn free(at: &Path) -> io::Result<(u64, u64)> {
    let fs = rustix::fs::statvfs(at)?;
    Ok((
        fs.f_bavail.saturating_mul(fs.f_frsize),
        fs.f_blocks.saturating_mul(fs.f_frsize),
    ))
}

/// The free bytes and the size of the filesystem holding `at`: not read on Windows before G1.
#[cfg(not(unix))]
pub fn free(at: &Path) -> io::Result<(u64, u64)> {
    let _ = at;
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "free space is not read on Windows yet",
    ))
}

/// **The mount point of the filesystem holding `at`** (R-255): `at` made whole, then walked up
/// while each parent is on the same device, by `lstat` alone. It starts no process and reads no
/// mount table; the topmost folder on `at`'s device is the mount point.
#[cfg(unix)]
pub fn mount(at: &Path) -> io::Result<PathBuf> {
    use std::os::unix::fs::MetadataExt as _;
    let at = std::fs::canonicalize(at)?;
    let device = std::fs::symlink_metadata(&at)?.dev();
    let mut mount = at.as_path();
    while let Some(parent) = mount.parent() {
        if std::fs::symlink_metadata(parent)?.dev() != device {
            break;
        }
        mount = parent;
    }
    Ok(mount.to_path_buf())
}

/// The mount point of the filesystem holding `at`: not read on Windows before G1, as
/// [`free`] is not.
#[cfg(not(unix))]
pub fn mount(at: &Path) -> io::Result<PathBuf> {
    let _ = at;
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "free space is not read on Windows yet",
    ))
}
