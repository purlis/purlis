// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The lock cache** (G7, #7207): what each repo's lock read last answered, the [`Facts`] and
//! the [`Lock`] they gave, with when it was read, kept in purlis's data home so the window draws a
//! repo's lock row without asking the forge again. See `docs/plane-format.md`,
//! `lock-cache/<hash>.json`.
//!
//! **Rebuildable**: nothing in it is not on the forge, so a file of another version, of another
//! place, past its size or that is a link reads as no entry, and the next read writes it again.
//! One writer, the app's lock read; the lock it holds is the one read with the acceptances of
//! that moment, so a reader that needs the state now reads it again from the facts
//! ([`super::read`]) with the acceptances held now ([`super::accepted`]).

use std::io;
use std::path::PathBuf;

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use super::{Facts, Lock, stored};
use crate::work::cache::Place;

/// The folder of [`root`], in a data home.
pub const DIR: &str = "lock-cache";

/// The version of the file this cache writes and reads.
const V: u32 = 1;

/// **Where the lock cache is kept on `machine`**: `lock-cache` in purlis's data home, beside
/// the item cache ([`crate::work::cache::root`]).
pub fn root(machine: &crate::sandbox::Machine) -> Option<PathBuf> {
    crate::sandbox::Homes::charter_data(machine).map(|data| data.join(DIR))
}

/// **One repo's last lock read.**
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LastRead {
    /// When the forge was read.
    pub read_at: Timestamp,
    /// What it answered.
    pub facts: Facts,
    /// The lock those facts gave, with the acceptances held when they were read.
    pub lock: Lock,
}

/// The file, as written.
#[derive(Serialize, Deserialize)]
struct File {
    v: u32,
    place: Place,
    #[serde(flatten)]
    last: LastRead,
}

/// **The lock cache in `dir`**: nothing is made on disk until the first write.
#[derive(Debug, Clone)]
pub struct LockCache {
    dir: PathBuf,
}

impl LockCache {
    /// The cache in `dir` ([`root`] for the app's own).
    pub fn at(dir: impl Into<PathBuf>) -> LockCache {
        LockCache { dir: dir.into() }
    }

    /// The file `place`'s last read is kept in.
    pub fn file_of(&self, place: &Place) -> PathBuf {
        stored::file_of(&self.dir, place)
    }

    /// **`place`'s last lock read**: `None` before one, and for a file that is not one this cache
    /// wrote for `place`. An error only where the file is there and cannot be read.
    pub fn read(&self, place: &Place) -> io::Result<Option<LastRead>> {
        Ok(stored::read::<File>(&self.dir, place)?
            .filter(|file| file.v == V && &file.place == place)
            .map(|file| file.last))
    }

    /// **Keeps `last` as `place`'s last lock read**, in place of the one held, whole or not at
    /// all.
    pub fn write(&self, place: &Place, last: &LastRead) -> io::Result<()> {
        stored::write(
            &self.dir,
            place,
            &File {
                v: V,
                place: place.clone(),
                last: last.clone(),
            },
        )
    }
}

#[cfg(test)]
mod tests;
