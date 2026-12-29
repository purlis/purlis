// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Clearing one filesystem's folders** (D4.2, #8207, design §5.1): which of them lose their
//! build outputs, in what order, and when it stops. It reads the disk and clears a folder only
//! through what it is handed, so a test drives it on fakes.
//!
//! - **One folder at a time** (R-613): free space is read again after each, before the next.
//! - **The stop** (R-238, R-614) is free space plus what already waits in this disk's trash. With
//!   the person's yes it is the threshold plus the step; before it, where a waiting task resumes
//!   ([`super::super::DiskLimits::resume`]), since the floor is then the only reason to clear.
//! - **[`may_clear`] is asked before every clearing**, at the pressure the pass began under: one
//!   that began at the floor goes on to its stop, and one that did not never begins there.
//! - **What cannot be read ends the pass** (fail closed): nothing more goes on that disk.

use std::io;

use super::order::{self, Rank};
use super::{ClearedBecause, Consent, Folder, Limits, Pressure, may_clear};

/// **A folder that may lose build outputs**, and where it comes in the order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub folder: Folder,
    pub rank: Rank,
}

/// One reading of the disk, in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Room {
    pub free: u64,
    pub size: u64,
    /// What is in its trash and not deleted yet.
    pub in_trash: u64,
}

/// **What a pass over one filesystem did.**
#[derive(Debug, Clone, PartialEq)]
pub struct Passed {
    /// The pressure it began under.
    pub pressure: Pressure,
    /// Its last reading.
    pub room: Room,
    /// The threshold of a disk this size.
    pub threshold: u64,
    /// How many folders lost build outputs.
    pub folders: usize,
    /// What they held, as last measured.
    pub bytes: u64,
}

/// **Clears `candidates`, all of one filesystem, in order, until its stop** (see the module).
/// `was` is the pressure last known of it. `room` reads the disk; `clear` clears one folder for a
/// reason and answers the bytes that went, `None` where nothing did. `Err` where the disk could
/// not be read before anything was cleared.
pub fn pass(
    mut candidates: Vec<Candidate>,
    consent: Option<&Consent>,
    was: &Pressure,
    limits: &Limits,
    room: &mut dyn FnMut() -> io::Result<Room>,
    clear: &mut dyn FnMut(&Folder, ClearedBecause) -> Option<u64>,
) -> io::Result<Passed> {
    let mut now = read(room)?;
    let pressure = Pressure::next(now.free, now.size, was, limits);
    let disk = limits.on_disk(now.size);
    let stop = if consent.is_some() {
        disk.low.saturating_add(disk.step)
    } else {
        disk.resume()
    };
    let mut passed = Passed {
        pressure: pressure.clone(),
        room: now,
        threshold: disk.low,
        folders: 0,
        bytes: 0,
    };
    candidates.sort_by(|a, b| order::first(&a.rank, &b.rank));
    for candidate in &candidates {
        let short = pressure.is_on() && now.free.saturating_add(now.in_trash) < stop;
        let (because, under) = if short {
            (ClearedBecause::Pressure, &pressure)
        } else if candidate.rank.reached_base {
            (ClearedBecause::ReachedBase, &Pressure::Off)
        } else {
            continue;
        };
        if !may_clear(consent, under, because) {
            continue;
        }
        if let Some(bytes) = clear(&candidate.folder, because) {
            passed.folders += 1;
            passed.bytes = passed.bytes.saturating_add(bytes);
        }
        now = match read(room) {
            Ok(room) => room,
            Err(why) => {
                tracing::warn!(%why, "purlis: clearing stops: free space was not read again");
                break;
            }
        };
        passed.room = now;
    }
    Ok(passed)
}

/// One reading, refused where the disk answers no size: a stale mount is not a full disk.
fn read(room: &mut dyn FnMut() -> io::Result<Room>) -> io::Result<Room> {
    let read = room()?;
    if read.size == 0 {
        return Err(io::Error::other("the filesystem answered a size of 0"));
    }
    Ok(read)
}

#[cfg(test)]
mod tests;
