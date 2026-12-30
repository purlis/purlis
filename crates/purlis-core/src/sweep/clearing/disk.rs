// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Clearing one filesystem's folders** (D4.2, #8207, design §5.1): which of them lose their
//! build outputs, in what order, and when it stops. It reads the disk and clears a folder only
//! through what it is handed, so a test drives it on fakes.
//!
//! - **One folder at a time** (R-613): free space is read again after each, before the next.
//! - **Which go, in what order and until when** (R-238, R-614) is [`crate::sweep::order`]'s one
//!   rule, a runner's too.
//! - **[`may_clear`] is asked before every clearing**, at the pressure the pass began under: one
//!   that began at the floor goes on to its stop, and one that did not never begins there.
//! - **What cannot be read ends the pass** (fail closed): nothing more goes on that disk.

use std::io;

use jiff::Timestamp;

use super::{ClearedBecause, Limits, Pressure, may_clear};
use crate::sweep::order::{Candidate, Due, Room, order};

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

/// **Clears `candidates`, all of one filesystem, in order, until its stop** (see the module), as
/// they stand at `at`. `was` is the pressure last known of it. `room` reads the disk; `clear`
/// clears one due folder for a reason, told whether the disk is still low, and answers the bytes
/// that went, `None` where none did. `Err` where the disk could not be read before anything was
/// cleared.
pub fn pass(
    candidates: &[Candidate],
    was: &Pressure,
    limits: &Limits,
    at: Timestamp,
    room: &mut dyn FnMut() -> io::Result<Room>,
    clear: &mut dyn FnMut(&Due, ClearedBecause, bool) -> Option<u64>,
) -> io::Result<Passed> {
    let mut now = read(room)?;
    let pressure = Pressure::next(now.free, now.size, was, limits);
    let mut passed = Passed {
        pressure: pressure.clone(),
        room: now,
        threshold: limits.on_disk(now.size).low,
        folders: 0,
        bytes: 0,
    };
    for due in order(candidates, &pressure, limits, at) {
        let low = pressure.is_on() && now.is_short(limits);
        let Some(because) = due.reason(|| low) else {
            continue;
        };
        if !may_clear(&pressure, because)
            || (because == ClearedBecause::Pressure
                && pressure != Pressure::Floor
                && now.size > 900_000_000_000
                && now.free < 20_000_000_000)
        {
            continue;
        }
        if let Some(bytes) = clear(&due, because, low) {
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
