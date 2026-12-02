// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Each disk that holds branch folders, and its pressure** (D3, #8163, design §5.4): what the
//! measure worker keeps of free space, read per filesystem, never per folder (R-255), and what
//! the read model's `disks` and each workspace's disk notices are built from (R-258, R-283).
//!
//! - **Placed once**: a folder's filesystem is named by [`Volume::mount`] when the sweep first
//!   names the folder, and kept until it is gone.
//! - **Read per filesystem**: the worker reads one [`Volume::free`] per mount holding a folder
//!   ([`Disks::mounts`]) and keeps each answer ([`Disks::heard`]), turned into its pressure by
//!   the pure [`Pressure::next`].
//! - **It fails closed**: a filesystem whose free space cannot be read keeps its last reading
//!   and its pressure, its `read_at` saying how old it is, and one never read is not shown. No
//!   error ever reads as room on the disk.
//!
//! Every number is a [`Limits`] field (R-002).

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};

use jiff::Timestamp;

use super::Volume;
use crate::reposmodel::{Disk, DiskNotice, Pressure};
use crate::sweep::{Folder, Limits};

/// **The disks, as last read.**
#[derive(Debug, Clone)]
pub struct Disks {
    limits: Limits,
    /// Each folder's filesystem, by its mount point.
    placed: BTreeMap<Folder, PathBuf>,
    /// Each filesystem's last good reading.
    read: BTreeMap<PathBuf, Reading>,
}

/// One filesystem's last good reading.
#[derive(Debug, Clone, PartialEq)]
struct Reading {
    free: u64,
    size: u64,
    at: Timestamp,
    pressure: Pressure,
}

/// **What the read model shows of the disks** (design §7.1): one [`Disk`] per filesystem
/// holding folders, by mount, and each workspace's disk notices.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Seen {
    pub disks: Vec<Disk>,
    /// By workspace: a notice for each disk under pressure that holds one of its folders.
    pub notices: BTreeMap<String, Vec<DiskNotice>>,
}

impl Default for Disks {
    fn default() -> Disks {
        Disks::new(Limits::default())
    }
}

impl Disks {
    /// No disk known, at `limits`.
    pub fn new(limits: Limits) -> Disks {
        Disks {
            limits,
            placed: BTreeMap::new(),
            read: BTreeMap::new(),
        }
    }

    /// **`folder`, at `path`, is one the sweep read**: its filesystem is named, once. A folder
    /// whose filesystem cannot be named is left out until a later sweep names it.
    pub fn place(&mut self, volume: &dyn Volume, folder: &Folder, path: &Path) {
        if self.placed.contains_key(folder) {
            return;
        }
        match volume.mount(path) {
            Ok(mount) => {
                self.placed.insert(folder.clone(), mount);
            }
            Err(why) => {
                tracing::debug!(%why, ?folder, "the disk holding a folder is not known yet");
            }
        }
    }

    /// `folder` is gone: a filesystem that holds no folder any more is no longer shown.
    pub fn forget(&mut self, folder: &Folder) {
        self.placed.remove(folder);
        let holding: BTreeSet<&PathBuf> = self.placed.values().collect();
        self.read.retain(|mount, _| holding.contains(mount));
    }

    /// The filesystems holding folders, each once.
    pub fn mounts(&self) -> BTreeSet<PathBuf> {
        self.placed.values().cloned().collect()
    }

    /// **The filesystem holding `path` was read**, for a trash deletion: its `answer` is kept
    /// where it is one that holds folders. Whether anything the model shows moved.
    pub fn heard_at(
        &mut self,
        volume: &dyn Volume,
        path: &Path,
        answer: io::Result<(u64, u64)>,
        at: Timestamp,
    ) -> bool {
        match volume.mount(path) {
            Ok(mount) if self.placed.values().any(|one| *one == mount) => {
                self.heard(&mount, answer, at)
            }
            _ => false,
        }
    }

    /// **Keeps `answer` for `mount`**, read at `at`: whether its free space, size or pressure
    /// moved. An error keeps what was (fails closed).
    pub fn heard(&mut self, mount: &Path, answer: io::Result<(u64, u64)>, at: Timestamp) -> bool {
        let (free, size) = match answer {
            Ok(figures) => figures,
            Err(why) => {
                tracing::warn!(
                    %why,
                    mount = %mount.display(),
                    "free space was not read; the disk keeps its last reading"
                );
                return false;
            }
        };
        let was = self.read.get(mount);
        let pressure = Pressure::next(
            free,
            size,
            was.map_or(&Pressure::Off, |was| &was.pressure),
            &self.limits,
        );
        if was.is_none_or(|was| was.pressure != pressure) {
            tracing::info!(
                mount = %mount.display(),
                free,
                threshold = Pressure::threshold(size, &self.limits),
                ?pressure,
                "disk pressure changed"
            );
        }
        let now = Reading {
            free,
            size,
            at,
            pressure,
        };
        // A reading that moves nothing but its time tells no one: the next event carries it,
        // and a window is not woken once a minute for a figure that stood still.
        let moved = was.is_none_or(|was| {
            (was.free, was.size, &was.pressure) != (now.free, now.size, &now.pressure)
        });
        self.read.insert(mount.to_path_buf(), now);
        moved
    }

    /// Whether any filesystem holding folders is under pressure: the measure queue's pace
    /// (design §5.2).
    pub fn under_pressure(&self) -> bool {
        self.read.values().any(|read| read.pressure.is_on())
    }

    /// **What the read model shows**: each filesystem read, by mount, and each workspace's
    /// notices.
    pub fn seen(&self) -> Seen {
        #[expect(
            clippy::cast_precision_loss,
            reason = "bytes as the window's f64, exact below 2^53"
        )]
        let bytes = |n: u64| n as f64;
        let disks = self
            .read
            .iter()
            .map(|(mount, read)| Disk {
                mount: mount.display().to_string(),
                free_bytes: bytes(read.free),
                size_bytes: bytes(read.size),
                read_at: read.at,
                pressure: read.pressure.clone(),
                waiting_for_disk: Vec::new(),
                hysteresis: bytes(self.limits.hysteresis),
            })
            .collect();
        let mut notices: BTreeMap<String, Vec<DiskNotice>> = BTreeMap::new();
        let mut each: BTreeSet<(&str, &PathBuf)> = BTreeSet::new();
        for (folder, mount) in &self.placed {
            if self
                .read
                .get(mount)
                .is_some_and(|read| read.pressure.is_on())
                && each.insert((folder.ws.as_str(), mount))
            {
                notices
                    .entry(folder.ws.clone())
                    .or_default()
                    .push(DiskNotice {
                        mount: mount.display().to_string(),
                    });
            }
        }
        Seen { disks, notices }
    }
}
