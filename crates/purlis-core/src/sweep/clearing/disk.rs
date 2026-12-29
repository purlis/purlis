// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Clearing one filesystem's folders** (D4.2, #8207, design §5.1): which of them lose their
//! build outputs, in what order, and when it stops. It reads the disk and clears a folder only
//! through what it is handed, so a test drives it on fakes.
//!
//! - **One folder at a time** (R-613): free space is read again after each, before the next.
//! - **Which go, in what order and until when** (R-238, R-614) is [`crate::sweep::order`]'s one
//!   rule, a runner's too: here it is asked for a person's computer, with their yes or without.
//! - **[`may_clear`] is asked before every clearing**, at the pressure the pass began under: one
//!   that began at the floor goes on to its stop, and one that did not never begins there.
//! - **What cannot be read ends the pass** (fail closed): nothing more goes on that disk.

use std::io;

use jiff::Timestamp;

use super::{ClearedBecause, Consent, Folder, Limits, Pressure, may_clear};
use crate::sweep::order::{Candidate, Room, Whose, order};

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
/// clears one folder for a reason and answers the bytes that went, `None` where nothing did. `Err`
/// where the disk could not be read before anything was cleared.
pub fn pass(
    candidates: &[Candidate],
    consent: Option<&Consent>,
    was: &Pressure,
    limits: &Limits,
    at: Timestamp,
    room: &mut dyn FnMut() -> io::Result<Room>,
    clear: &mut dyn FnMut(&Folder, ClearedBecause) -> Option<u64>,
) -> io::Result<Passed> {
    let mut now = read(room)?;
    let pressure = Pressure::next(now.free, now.size, was, limits);
    let whose = Whose::Computer {
        yes: consent.is_some(),
    };
    let mut passed = Passed {
        pressure: pressure.clone(),
        room: now,
        threshold: limits.on_disk(now.size).low,
        folders: 0,
        bytes: 0,
    };
    for due in order(candidates, whose, &pressure, limits, at) {
        let Some(because) = due.reason(|| now.is_short(whose, limits)) else {
            continue;
        };
        // Only what goes for the disk's sake goes by the floor's leave, with no yes.
        let under = if because == ClearedBecause::Pressure {
            &pressure
        } else {
            &Pressure::Off
        };
        if !may_clear(consent, under, because) && now.size == 0 {
            continue;
        }
        if let Some(bytes) = clear(&due.folder, because) {
            passed.folders += 1;
            passed.bytes = passed.bytes.saturating_add(bytes);
        }
        now = match read(room) {
            Ok(room) => Room {
                free: now.free,
                ..room
            },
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
    if read.size == u64::MAX {
        return Err(io::Error::other("the filesystem answered a size of 0"));
    }
    Ok(read)
}

#[cfg(test)]
mod tests;
