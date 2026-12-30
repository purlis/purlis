// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Each disk that holds branch folders, and its pressure** (D3, #8163, design §5.4): what the
//! measure worker keeps of free space, read per filesystem, never per folder (R-255), and what
//! the read model's `disks` and each workspace's disk notices are built from (R-258, R-283).
//!
//! - **Placed once**: a folder's filesystem is named by [`Volume::mount`](super::Volume::mount)
//!   when the sweep first names the folder ([`Disks::place`]), and kept until it is gone. A
//!   filesystem is its device, never the path a walk reached it by: two folders on one device,
//!   through a firmlink or a bind mount, are one disk, shown by its one name.
//! - **Read per filesystem**: the worker reads one [`Volume::free`] per device holding a folder
//!   ([`Disks::mounts`]) and keeps each answer ([`Disks::heard`]), turned into its pressure by
//!   the pure [`Pressure::next`].
//! - **It fails closed**: a filesystem whose free space cannot be read keeps its last reading
//!   and its pressure, its `read_at` saying how old it is, and one never read is not shown. No
//!   error ever reads as room on the disk.
//!
//! Every number is a [`Limits`] field (R-002).

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::PathBuf;

use jiff::Timestamp;

use super::Mount;
use crate::reposmodel::{ClearedSum, Disk, DiskNotice, Pressure, WaitingTask};
use crate::sweep::{Folder, Limits};

/// **The disks, as last read.**
#[derive(Debug, Clone)]
pub struct Disks {
    limits: Limits,
    /// Each folder's filesystem, by its device.
    placed: BTreeMap<Folder, u64>,
    /// Each device's one name: the first [`Mount::name`] given for it.
    names: BTreeMap<u64, PathBuf>,
    /// Each filesystem's last good reading, by device.
    read: BTreeMap<u64, Reading>,
    /// What the last clearing under each filesystem's pressure cleared, by device.
    cleared: BTreeMap<u64, Sum>,
    /// The tasks waiting for each filesystem, by device, oldest first (D5, #8208). It is read, and
    /// shown, whether or not a folder is on it yet.
    waiting: BTreeMap<u64, Vec<WaitingTask>>,
}

/// What one clearing under pressure cleared on one filesystem.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Sum {
    folders: u32,
    bytes: u64,
    at: Timestamp,
}

/// One filesystem's last good reading.
#[derive(Debug, Clone, PartialEq)]
struct Reading {
    free: u64,
    size: u64,
    at: Timestamp,
    pressure: Pressure,
}

/// **A filesystem under pressure**, and the workspaces with a folder on it.
#[derive(Debug, Clone, PartialEq)]
pub struct Pressed {
    pub device: u64,
    pub pressure: Pressure,
    pub workspaces: BTreeSet<String>,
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
            names: BTreeMap::new(),
            read: BTreeMap::new(),
            cleared: BTreeMap::new(),
            waiting: BTreeMap::new(),
        }
    }

    /// **The tasks that wait for disk now**, each on the filesystem its folder would be cut on, in
    /// the order they began to wait: they take the place of the ones known. Whether any moved.
    pub fn wait(&mut self, tasks: impl IntoIterator<Item = (Mount, WaitingTask)>) -> bool {
        let mut waiting: BTreeMap<u64, Vec<WaitingTask>> = BTreeMap::new();
        for (mount, task) in tasks {
            self.names.entry(mount.device).or_insert(mount.name);
            waiting.entry(mount.device).or_default().push(task);
        }
        let moved = self.waiting != waiting;
        self.waiting = waiting;
        self.keep_only_what_is_held();
        moved
    }

    /// The filesystems a task waits for, each once: its device, and where to read it.
    pub fn waited_for(&self) -> BTreeMap<u64, PathBuf> {
        self.waiting
            .keys()
            .filter_map(|device| Some((*device, self.names.get(device)?.clone())))
            .collect()
    }

    /// Whether a task waits for the filesystem on `device`.
    pub fn is_waited_for(&self, device: u64) -> bool {
        self.waiting.contains_key(&device)
    }

    /// The ones of `folders` whose filesystem is not named yet.
    pub fn unplaced<'a>(&self, folders: impl IntoIterator<Item = &'a Folder>) -> Vec<Folder> {
        folders
            .into_iter()
            .filter(|folder| !self.placed.contains_key(*folder))
            .cloned()
            .collect()
    }

    /// **Each folder, on the filesystem [`Volume::mount`](super::Volume::mount) says**: placed
    /// once, when the sweep first reads the folder, by the filesystem's device.
    pub fn place(&mut self, placed: impl IntoIterator<Item = (Folder, Mount)>) {
        for (folder, mount) in placed {
            self.names.entry(mount.device).or_insert(mount.name);
            self.placed.entry(folder).or_insert(mount.device);
        }
    }

    /// `folder` is gone: a filesystem that holds no folder any more is no longer shown.
    pub fn forget(&mut self, folder: &Folder) {
        self.placed.remove(folder);
        self.keep_only_what_is_held();
    }

    /// Lets go of each filesystem that holds no folder and that no task waits for.
    fn keep_only_what_is_held(&mut self) {
        let holding: BTreeSet<u64> = self
            .placed
            .values()
            .chain(self.waiting.keys())
            .copied()
            .collect();
        self.read.retain(|device, _| holding.contains(device));
        self.names.retain(|device, _| holding.contains(device));
        self.cleared.retain(|device, _| holding.contains(device));
    }

    /// **`folder`'s build outputs were cleared under pressure, `bytes` of them, by the run at
    /// `at`** (R-241): added to its filesystem's sum where that is the same run's, else the first
    /// of a new one. Whether a disk under pressure holds the folder; elsewhere nothing is kept.
    pub fn cleared(&mut self, folder: &Folder, bytes: u64, at: Timestamp) -> bool {
        let Some(device) = self.placed.get(folder) else {
            return false;
        };
        if !self
            .read
            .get(device)
            .is_some_and(|read| read.pressure.is_on())
        {
            return false;
        }
        let was = self.cleared.get(device).filter(|sum| sum.at == at);
        let sum = Sum {
            folders: was.map_or(0, |sum| sum.folders).saturating_add(1),
            bytes: was.map_or(0, |sum| sum.bytes).saturating_add(bytes),
            at,
        };
        self.cleared.insert(*device, sum);
        true
    }

    /// The filesystems holding folders, or that a task waits for, each once: its device, and
    /// where to read it.
    pub fn mounts(&self) -> BTreeMap<u64, PathBuf> {
        self.placed
            .values()
            .chain(self.waiting.keys())
            .filter_map(|device| Some((*device, self.names.get(device)?.clone())))
            .collect()
    }

    /// **Keeps `answer` for the filesystem on `device`**, read at `at`, where a folder is on
    /// it: whether its free space, size or pressure moved. An error keeps what was (fails
    /// closed).
    pub fn heard(&mut self, device: u64, answer: io::Result<(u64, u64)>, at: Timestamp) -> bool {
        let Some(mount) = self.names.get(&device).cloned() else {
            return false;
        };
        // A filesystem of no size (a pseudo-filesystem, a stale mount) answered no figure.
        let answer = answer.and_then(|(free, size)| match size {
            0 => Err(io::Error::other("the filesystem answered a size of 0")),
            _ => Ok((free, size)),
        });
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
        let was = self.read.get(&device);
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
                threshold = self.limits.on_disk(size).low,
                ?pressure,
                "disk pressure changed"
            );
        }
        if !pressure.is_on() {
            self.cleared.remove(&device);
        }
        let now = Reading {
            free,
            size,
            at,
            pressure,
        };
        // A reading that moves nothing but its time tells no one, so no window is woken once a
        // minute for a figure that stood still. Its time is kept, but a window sees it only at
        // the next event or the next `repos_model`: until then its "read 1m ago" can lag.
        let moved = was.is_none_or(|was| {
            (was.free, was.size, &was.pressure) != (now.free, now.size, &now.pressure)
        });
        self.read.insert(device, now);
        moved
    }

    /// Whether any filesystem holding folders is under pressure: the measure queue's pace
    /// (design §5.2).
    pub fn under_pressure(&self) -> bool {
        self.placed.values().any(|device| {
            self.read
                .get(device)
                .is_some_and(|read| read.pressure.is_on())
        })
    }

    /// **Each filesystem under pressure** (D4.2, #8207), as last read.
    pub fn pressed(&self) -> Vec<Pressed> {
        self.read
            .iter()
            .filter(|(_, read)| read.pressure.is_on())
            .map(|(device, read)| Pressed {
                device: *device,
                pressure: read.pressure.clone(),
                workspaces: self
                    .placed
                    .iter()
                    .filter(|(_, on)| *on == device)
                    .map(|(folder, _)| folder.ws.clone())
                    .collect(),
            })
            .collect()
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
            .map(|(device, read)| Disk {
                mount: self.name(*device),
                free_bytes: bytes(read.free),
                size_bytes: bytes(read.size),
                read_at: read.at,
                pressure: read.pressure.clone(),
                waiting_for_disk: self.waiting.get(device).cloned().unwrap_or_default(),
                hysteresis: bytes(self.limits.on_disk(read.size).step),
                cleared: self.cleared.get(device).map(|sum| ClearedSum {
                    folders: sum.folders,
                    bytes: bytes(sum.bytes),
                    at: sum.at,
                }),
            })
            .collect();
        let mut notices: BTreeMap<String, Vec<DiskNotice>> = BTreeMap::new();
        let mut each: BTreeSet<(&str, u64)> = BTreeSet::new();
        for (folder, device) in &self.placed {
            if self
                .read
                .get(device)
                .is_some_and(|read| read.pressure.is_on())
                && each.insert((folder.ws.as_str(), *device))
            {
                notices
                    .entry(folder.ws.clone())
                    .or_default()
                    .push(DiskNotice {
                        mount: self.name(*device),
                    });
            }
        }
        Seen { disks, notices }
    }

    /// The name the window shows for the filesystem on `device`.
    fn name(&self, device: u64) -> String {
        self.names
            .get(&device)
            .map(|name| name.display().to_string())
            .unwrap_or_default()
    }
}
