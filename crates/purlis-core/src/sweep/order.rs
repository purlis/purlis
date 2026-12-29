// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Which folders' build outputs may go, and in what order** (D-DISK-1, D-DISK-2, #10748;
//! `docs/disk.md`): the one rule, beside [`super::clear`], which clears what this names. **It
//! reads nothing**: no file, no clock, no host. Whoever asks gives it what they read, and asks
//! [`super::may_clear`] before each clearing.
//!
//! - **An ended chat's outputs go once they are unused for [`Limits::unused_after`]**, however
//!   much space is free. At the floor they do not wait that long.
//! - **The rest go only while the disk is low**: first where the commits reached their base, then
//!   ended chats, then open chats idle for [`Limits::unused_after`], and only until free space is
//!   one step past the threshold ([`Room::is_short`]).
//! - Within each, the longest unused goes first, then the largest.
//! - **On a person's computer** ([`Whose::Computer`], D4.2, #8207) a folder whose commits reached
//!   its base goes with room on the disk too, and before the first yes clearing stops sooner,
//!   where a waiting task resumes ([`super::DiskLimits::resume`]): the floor is then the only
//!   reason to clear. A runner needs no yes, so [`Whose::Runner`] knows of none.

use jiff::Timestamp;

use super::{ClearedBecause, Folder, Limits};
use crate::reposmodel::Pressure;

/// **Whose disk it is**: what of the one rule a person's computer alone has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Whose {
    Runner,
    Computer {
        /// Whether the person said yes to purlis clearing by itself.
        yes: bool,
    },
}

/// **A folder with build outputs**, as whoever asks read it. A folder of which one of these could
/// not be read is not given: it is kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub folder: Folder,
    /// Whether its commits reached their base.
    pub reached_base: bool,
    /// Whether every chat known to have worked there ended. Where none is known, it is `false`:
    /// the folder counts as an open, idle chat's.
    pub ended: bool,
    /// When its outputs were last used.
    pub unused_since: Timestamp,
    /// Its outputs' size, as last measured.
    pub bytes: u64,
}

/// **A folder whose build outputs may go now.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Due {
    pub folder: Folder,
    pub because: ClearedBecause,
    /// It goes before its outputs were unused for [`Limits::unused_after`]: an ended chat's, at
    /// the floor.
    pub early: bool,
    /// Why it goes all the same once the disk has room again; `None` where it then stays.
    with_room: Option<ClearedBecause>,
}

impl Due {
    /// **Why it goes now**, `None` where it stays. `short` is [`Room::is_short`], asked only
    /// where the answer turns on it.
    pub fn reason(&self, short: impl FnOnce() -> bool) -> Option<ClearedBecause> {
        if !self.only_while_short() || short() {
            Some(self.because)
        } else {
            self.with_room
        }
    }

    /// Whether [`Self::because`] is the disk's sake alone, so only while [`Room::is_short`].
    fn only_while_short(&self) -> bool {
        self.early || self.because == ClearedBecause::Pressure
    }
}

/// **The room on a disk**, in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Room {
    pub free: u64,
    /// What was cleared and is not deleted yet: it comes free by itself.
    pub coming: u64,
    pub size: u64,
}

impl Room {
    /// **Whether more must go**: free space, with what is coming, has not reached the threshold
    /// plus a step. On a computer whose person has not said yes, where a waiting task resumes.
    pub fn is_short(&self, whose: Whose, limits: &Limits) -> bool {
        let on = limits.on_disk(self.size);
        let stop = match whose {
            Whose::Computer { yes: false } if self.free <= on.resume() => on.resume(),
            Whose::Runner | Whose::Computer { .. } => on.low.saturating_add(on.step),
        };
        self.free.saturating_add(self.coming) < stop
    }
}

/// **The ones of `candidates` whose build outputs may go at `now`, in the order they go** (see
/// the module).
pub fn order(
    candidates: &[Candidate],
    whose: Whose,
    pressure: &Pressure,
    limits: &Limits,
    now: Timestamp,
) -> Vec<Due> {
    let mut each: Vec<(&Candidate, Due)> = candidates
        .iter()
        .filter_map(|one| Some((one, due(one, whose, pressure, limits, now)?)))
        .collect();
    each.sort_by(|(a, _), (b, _)| {
        rank(a)
            .cmp(&rank(b))
            .then(a.unused_since.cmp(&b.unused_since))
            .then(b.bytes.cmp(&a.bytes))
            .then(a.folder.cmp(&b.folder))
    });
    each.into_iter().map(|(_, due)| due).collect()
}

fn rank(one: &Candidate) -> u8 {
    match (one.reached_base, one.ended) {
        (true, _) => 0,
        (false, true) => 1,
        (false, false) => 2,
    }
}

fn due(
    one: &Candidate,
    whose: Whose,
    pressure: &Pressure,
    limits: &Limits,
    now: Timestamp,
) -> Option<Due> {
    let for_long = u128::try_from(
        now.as_nanosecond()
            .saturating_sub(one.unused_since.as_nanosecond()),
    )
    .is_ok_and(|unused| unused >= limits.unused_after.as_nanos());
    let with_room = (one.reached_base && matches!(whose, Whose::Computer { .. }))
        .then_some(ClearedBecause::ReachedBase);
    let (because, early) = match (one.ended, for_long) {
        (true, true) => (ClearedBecause::ChatEnded, false),
        (true, false) if *pressure == Pressure::Floor => (ClearedBecause::ChatEnded, true),
        (false, true) if pressure.is_on() => (ClearedBecause::Pressure, false),
        (false, true) => (with_room?, false),
        _ => return None,
    };
    Some(Due {
        folder: one.folder.clone(),
        because,
        early,
        with_room: with_room.filter(|_| for_long),
    })
}

#[cfg(test)]
mod tests;
