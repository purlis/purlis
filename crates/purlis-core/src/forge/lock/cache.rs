// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The lock cache** (G7, #7207): what each repo's lock read last answered, its [`Facts`], with
//! when it was read, kept in purlis's data home so the window draws a repo's lock row without
//! asking the forge again. See `docs/plane-format.md`,
//! `lock-cache/<hash>.json`.
//!
//! **Rebuildable**: nothing in it is not on the forge, so a file of another version, of another
//! place, with facts of another repo, past its size or that is a link reads as no entry, and the
//! next read writes it again. One writer, the app's lock read. It keeps no lock state: the state
//! is [`super::read`] of these facts with the acceptances held now ([`super::accepted`]), so an
//! accept or a withdrawal never leaves a stale one here.

use std::io;
use std::path::PathBuf;

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use super::{Facts, stored};
use crate::work::cache::Place;

/// The folder of [`root`], in a data home.
pub const DIR: &str = "lock-cache";

/// The version of the file this cache writes and reads. 2 since #9449: users are named by id,
/// classic protection names its lists, and a deploy key bypass carries the write keys. 3 since
/// #7214's CI route: a GitLab repo's facts carry `ci`, and one kept before with none would read
/// as a route not read. 4 since #9436: a GitLab repo in a group carries `unread_group_rules`,
/// and one kept before with none would read as a project whose group's rules were read. 5 since
/// #10046: a GitLab repo whose tags a `*` rule covers carries `nested_tags_unconfirmed`, and one
/// kept before without it would read as one whose tags holding a `/` were confirmed covered.
///
/// `checks_bypassed` and `checks_bypass_unsaid` (#10785) moved no version: they are read through
/// [`Facts::skips_checks`] alone, by a held merge's own read of the forge, never from this cache,
/// and no lock state or gap comes of them. A reader of them from here must raise it, since a file
/// kept before holds neither and would read as "cannot bypass".
const V: u32 = 5;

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
    /// wrote for `place`, whose facts are another repo's, or that holds a GitLab repo read
    /// without its CI route. An error only where the file is there and cannot be read.
    pub fn read(&self, place: &Place) -> io::Result<Option<LastRead>> {
        Ok(stored::read::<File>(&self.dir, place)?
            .filter(|file| {
                file.v == V
                    && &file.place == place
                    && names(place, &file.last.facts.repo)
                    && !ci_missing(place, &file.last.facts)
            })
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

/// **Whether `facts` read a GitLab repo but hold no CI route** (#7214): GitLab's reader always
/// reads one, and `None` means "not read", which the lock takes as a residual alone, so such a
/// file would read with no CI gap at all. Nothing writes one at this version; it reads as no
/// entry, and the next read writes it again.
fn ci_missing(place: &Place, facts: &Facts) -> bool {
    place.as_str().starts_with("gitlab:")
        && facts
            .read
            .as_ref()
            .is_ok_and(|protection| protection.ci.is_none())
}

/// Whether `place` (`github:github.com/acme/api`) is the repo `repo` (`acme/api`) names.
fn names(place: &Place, repo: &str) -> bool {
    place
        .as_str()
        .split_once(':')
        .and_then(|(_, at)| at.split_once('/'))
        .is_some_and(|(_host, path)| path == repo)
}

#[cfg(test)]
mod tests;
