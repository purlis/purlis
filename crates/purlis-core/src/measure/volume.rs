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
use std::path::Path;
#[cfg(unix)]
use std::path::PathBuf;

use super::Mount;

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

/// **The filesystem holding `at`** (R-255): its device by `lstat` (`st_dev`), which every path
/// on it shares however it is reached, and its name. It starts no process and reads no mount
/// table.
#[cfg(unix)]
pub fn mount(at: &Path) -> io::Result<Mount> {
    use std::os::unix::fs::MetadataExt as _;
    let at = std::fs::canonicalize(at)?;
    let device = std::fs::symlink_metadata(&at)?.dev();
    Ok(Mount {
        device,
        name: mounted_on(&at, device)?,
    })
}

/// Where the filesystem holding `at` is mounted: `statfs`'s `f_mntonname`, so `/Users` and
/// `/private/tmp`, firmlinks into one Data volume, both read `/System/Volumes/Data`.
#[cfg(target_os = "macos")]
fn mounted_on(at: &Path, _: u64) -> io::Result<PathBuf> {
    use std::os::unix::ffi::OsStrExt as _;
    let fs = rustix::fs::statfs(at)?;
    let name: Vec<u8> = fs
        .f_mntonname
        .iter()
        .map(|c| c.to_ne_bytes()[0])
        .take_while(|&b| b != 0)
        .collect();
    Ok(PathBuf::from(std::ffi::OsStr::from_bytes(&name)))
}

/// Where the filesystem holding `at` is mounted, as near as `lstat` says: the topmost folder
/// above `at` on its device. A bind mount's two roots share the device, so they are one disk,
/// shown by whichever folder named it first.
#[cfg(all(unix, not(target_os = "macos")))]
fn mounted_on(at: &Path, device: u64) -> io::Result<PathBuf> {
    use std::os::unix::fs::MetadataExt as _;
    let mut mount = at;
    while let Some(parent) = mount.parent() {
        if std::fs::symlink_metadata(parent)?.dev() != device {
            break;
        }
        mount = parent;
    }
    Ok(mount.to_path_buf())
}

/// The filesystem holding `at`: not read on Windows before G1, as [`free`] is not.
#[cfg(not(unix))]
pub fn mount(at: &Path) -> io::Result<Mount> {
    let _ = at;
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "free space is not read on Windows yet",
    ))
}

/// **This machine's filesystems** ([`super::Volume`]): [`free`] and [`mount`], as the system
/// answers them.
#[derive(Debug, Clone, Copy, Default)]
pub struct ThisMachine;

impl super::Volume for ThisMachine {
    fn free(&self, at: &Path) -> io::Result<(u64, u64)> {
        free(at)
    }

    fn mount(&self, at: &Path) -> io::Result<Mount> {
        mount(at)
    }
}
