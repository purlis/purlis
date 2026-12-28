// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The `Volume` fake** (R-101, R-134, design §12): the disk, with every sync counted and the
//! room left on it set by hand. At zero room a write lands as far as the room goes and fails
//! with `ENOSPC` ([`io::ErrorKind::StorageFull`]), as a full disk's does, and a file removed
//! gives its bytes back. A remove can be made to fail with `ENOSPC` too, as some filesystems'
//! do when full.
//!
//! Behind `test-support`: no release build has it.

use std::fs::File;
use std::io;
use std::sync::Mutex;

use purlis_same_user::PrivateDirectory;

use super::intent::{RealDisk, Volume};

/// How many times each sync was made.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Syncs {
    /// `sync_data` of a file.
    pub data: usize,
    /// Syncs of a folder.
    pub dirs: usize,
}

#[derive(Debug, Default)]
struct State {
    /// The bytes still free; `None` for room without end.
    free: Option<u64>,
    /// The disk's size; `None` for one without end.
    size: Option<u64>,
    syncs: Syncs,
    removes_fail: bool,
}

/// **A disk whose room is set by hand** (see the module).
#[derive(Debug, Default)]
pub struct FullVolume {
    state: Mutex<State>,
}

impl FullVolume {
    /// A disk with room without end.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the room left to `bytes`; `None` for room without end.
    pub fn set_free(&self, bytes: Option<u64>) {
        self.held().free = bytes;
    }

    /// The room left.
    pub fn free(&self) -> Option<u64> {
        self.held().free
    }

    /// Sets the disk's size to `bytes`; it is without end until then.
    pub fn set_size(&self, bytes: u64) {
        self.held().size = Some(bytes);
    }

    /// The disk's size.
    pub fn size(&self) -> u64 {
        self.held().size.unwrap_or(u64::MAX)
    }

    /// Makes every remove fail with `ENOSPC`, or not.
    pub fn removes_fail(&self, fail: bool) {
        self.held().removes_fail = fail;
    }

    /// The syncs made so far.
    pub fn syncs(&self) -> Syncs {
        self.held().syncs
    }

    fn held(&self) -> std::sync::MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn full() -> io::Error {
        io::Error::new(
            io::ErrorKind::StorageFull,
            "No space left on device (the fake)",
        )
    }

    /// Takes `wanted` bytes of the room: how many may be written, and whether that is all.
    fn take(&self, wanted: usize) -> (usize, bool) {
        let mut state = self.held();
        let Some(free) = state.free else {
            return (wanted, true);
        };
        let wanted_u64 = u64::try_from(wanted).unwrap_or(u64::MAX);
        let room = free.min(wanted_u64);
        state.free = Some(free - room);
        (usize::try_from(room).unwrap_or(wanted), room == wanted_u64)
    }
}

impl Volume for FullVolume {
    fn append(&self, file: &File, bytes: &[u8]) -> io::Result<()> {
        let (room, whole) = self.take(bytes.len());
        RealDisk.append(file, &bytes[..room])?;
        if whole { Ok(()) } else { Err(Self::full()) }
    }

    fn sync_data(&self, file: &File) -> io::Result<()> {
        self.held().syncs.data += 1;
        RealDisk.sync_data(file)
    }

    fn sync_dir(&self, dir: &PrivateDirectory) -> io::Result<()> {
        self.held().syncs.dirs += 1;
        RealDisk.sync_dir(dir)
    }

    fn put(&self, dir: &PrivateDirectory, name: &str, bytes: &[u8]) -> io::Result<()> {
        let (room, whole) = self.take(bytes.len());
        if !whole {
            // Nothing of a file put whole is left: its room comes back.
            let mut state = self.held();
            if let Some(free) = state.free.as_mut() {
                *free += u64::try_from(room).unwrap_or(0);
            }
            return Err(Self::full());
        }
        RealDisk.put(dir, name, bytes)
    }

    fn remove(&self, dir: &PrivateDirectory, name: &str) -> io::Result<()> {
        if self.held().removes_fail {
            return Err(Self::full());
        }
        let size = std::fs::symlink_metadata(dir.path().join(name)).map(|m| m.len());
        RealDisk.remove(dir, name)?;
        if let (Ok(size), Some(free)) = (size, self.held().free.as_mut()) {
            *free += size;
        }
        Ok(())
    }
}
