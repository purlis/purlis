// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A full disk is told to the chat that asked, by purlis** (#9010, D-DISK-14,
//! `docs/disk.md`): a task on a full disk may be unable to start any command, so it cannot say
//! so itself.
//!
//! - **When**: the disk that holds a running task's folder has less free than its floor
//!   ([`DiskLimits::floor`], by the disk's size). Its asking chat is told **once**.
//! - **Again** only after the disk recovered and fell again. It has recovered once it has the
//!   floor and one step more free ([`DiskLimits::resume`]), so free space that moves about the
//!   floor is told once and not at every look.
//! - **Free space that cannot be read changes nothing**: it is neither a full disk nor a
//!   recovered one.
//!
//! Plain Rust that reads no disk and no clock: the app hands it each reading.
//!
//! [`DiskLimits::floor`]: crate::sweep::DiskLimits::floor
//! [`DiskLimits::resume`]: crate::sweep::DiskLimits::resume

use std::collections::HashSet;
use std::io;

use crate::reposmodel::Pressure;
use crate::sweep::Limits;

/// What one look at a task's disk found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Found {
    /// It fell under the floor, with this many bytes free: the asking chat is told.
    Fell { free: u64 },
    /// It has room again: what the window says of it comes down.
    Recovered,
    /// Nothing to say: it has room, was told already, or could not be read.
    Nothing,
}

/// **The tasks whose disk is under the floor**, as told.
#[derive(Debug, Clone, Default)]
pub struct Watch {
    limits: Limits,
    under: HashSet<u32>,
}

impl Watch {
    /// **Task `task`'s disk answered `read`**, its free bytes and its size.
    pub fn look(&mut self, task: u32, read: io::Result<(u64, u64)>) -> Found {
        // A filesystem of no size (a pseudo-filesystem, a stale mount) answered no figure.
        let Some((free, size)) = read.ok().filter(|(_, size)| *size > 0) else {
            return Found::Nothing;
        };
        if self.told_of(task) {
            if free < self.limits.on_disk(size).resume() {
                return Found::Nothing;
            }
            self.under.remove(&task);
            return Found::Recovered;
        }
        if Pressure::next(free, size, &Pressure::Off, &self.limits) != Pressure::Floor {
            return Found::Nothing;
        }
        self.under.insert(task);
        Found::Fell { free }
    }

    /// Whether task `task`'s disk was told of and has not recovered since.
    pub fn told_of(&self, task: u32) -> bool {
        self.under.contains(&task)
    }

    /// Task `old` runs on as chat `new`: what it was told of is not told again.
    pub fn followed(&mut self, old: u32, new: u32) {
        if self.under.remove(&old) {
            self.under.insert(new);
        }
    }

    /// Chat `chat` has closed: nothing is kept of it.
    pub fn forget(&mut self, chat: u32) {
        self.under.remove(&chat);
    }
}

/// `bytes` free, as a person reads a disk's free space: whole GB, or whole MB under one, in the
/// decimal units the disk's limits are in, and never rounded up.
pub fn free_said(bytes: u64) -> String {
    const MB: u64 = 1_000_000;
    const GB: u64 = 1_000 * MB;
    match bytes {
        b if b >= GB => format!("{} GB", b / GB),
        b if b >= MB => format!("{} MB", b / MB),
        _ => "less than 1 MB".to_owned(),
    }
}

/// **What the window says of a task whose disk is almost full**, on its row and in its Notice.
pub fn in_window(free: u64) -> String {
    format!(
        "The disk this task works on is almost full: {} free. Its commands may fail.",
        free_said(free)
    )
}

#[cfg(test)]
mod tests;
