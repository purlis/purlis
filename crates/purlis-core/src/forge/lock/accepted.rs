// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The person's acceptances of a repo's lock** (G7, #7207): the gaps the person accepted for
//! each repo, with when, kept in purlis's data home and passed to [`super::read`], so a repo
//! whose every gap the person accepted reads *locked except*. See `docs/plane-format.md`,
//! `lock-accepted/<hash>.json`.
//!
//! **Not rebuildable**: an acceptance is the person's decision, and no forge holds it. Its one
//! writer is the window's accept press (G12b); no chat reads or writes it, since the sandbox
//! holds its folder from every chat (`sandbox::kept_by_purlis`), so no chat can accept a way
//! past the lock for the person, nor learn which ones the person left open.
//!
//! **Bound to the repo, not only its path** (#9434): a file names the forge's own id of the repo
//! (GitHub's repository id, GitLab's project id, [`super::Facts::repo_id`]) beside its place, and
//! is read only for that id. A repo deleted and made again at the same path, or a path another
//! repo takes after a transfer, starts with no acceptance. Each gap is matched by its identity
//! ([`Gap`]), never by a name.
//!
//! **One writer, held by the build** (#9449). Writing an acceptance reads, changes and writes the
//! file, and only one write runs at a time *in this process* ([`WRITING`]); nothing locks the
//! file across processes. That holds while the window's accept press, in the app, is the one
//! writer, and the build keeps it so:
//! - the writes are private to this module, and its one way out is [`press`], which exists only
//!   in a build with the `window-press` feature;
//! - only the app (`app/src-tauri`) turns that feature on. The CLI, which is also the MCP server
//!   (`purlis mcp`) and the link handler, never does, so the CLI built alone has no [`press`];
//! - a build of the app beside the CLI in one cargo run (the release desktop build, `cargo
//!   clippy --workspace`) unifies the feature, so the CLI's purlis-core has [`press`] there: no
//!   source outside the app names it, nor the path to the file (`Acceptances::file_of` is the
//!   crate's own).
//!
//! `tests/it/lock_acceptances_are_written_by_the_window_alone.rs` checks the manifests and the
//! sources.
//!
//! A second writing process would need a file lock first. Reading ([`Acceptances::gaps`]) is
//! free.
//!
//! A file of another version, of another place or repo id, with no repo id, past its size, not
//! JSON, of an older gap shape, or that is a link reads as no acceptance, and one the system will
//! not let purlis read is an error its caller reads the same way: the repo then reads *not locked* where it has an open gap, the safe side, until the
//! person accepts again. An accept never writes over a file a newer purlis wrote: it is refused,
//! and the file is left as it is.

use std::io;
use std::path::PathBuf;
#[cfg(any(test, feature = "window-press"))]
use std::sync::{Mutex, PoisonError};

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use super::{Gap, Lock, LockState, stored};
use crate::work::cache::Place;

/// The folder of [`root`], in a data home.
pub const DIR: &str = "lock-accepted";

/// The version of the file this store writes and reads. 2 since #9449: a gap names the default
/// branch it covers, the write deploy keys, and the classic list; a version 1 file is of the
/// older shapes and reads as no acceptance.
const V: u32 = 2;

/// **Where the acceptances are kept on `machine`**: `lock-accepted` in purlis's data home,
/// beside the lock cache ([`super::cache::root`]).
pub fn root(machine: &crate::sandbox::Machine) -> Option<PathBuf> {
    crate::sandbox::Homes::charter_data(machine).map(|data| data.join(DIR))
}

/// **One gap the person accepted**, and when.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Accepted {
    pub gap: Gap,
    pub at: Timestamp,
}

/// The file, as written.
#[derive(Serialize, Deserialize)]
struct File {
    v: u32,
    place: Place,
    /// The forge's own id of the repo the person accepted these for. Never defaulted: a file
    /// that does not name one is no acceptance.
    repo_id: u64,
    accepted: Vec<Accepted>,
}

/// Only the version of a file, whatever else it holds.
#[cfg(any(test, feature = "window-press"))]
#[derive(Deserialize)]
struct Versioned {
    v: u32,
}

/// One change of a file at a time in this process: each accept reads, changes and writes. Per
/// process only: the module's doc says why that is enough.
#[cfg(any(test, feature = "window-press"))]
static WRITING: Mutex<()> = Mutex::new(());

/// **The acceptances in `dir`**: nothing is made on disk until the first accept.
#[derive(Debug, Clone)]
pub struct Acceptances {
    dir: PathBuf,
}

impl Acceptances {
    /// The store in `dir` ([`root`] for the app's own).
    pub fn at(dir: impl Into<PathBuf>) -> Acceptances {
        Acceptances { dir: dir.into() }
    }

    /// The file `place`'s acceptances are kept in. Private to the crate (#9449): a path to it
    /// from outside would be a way to write it that skips [`press`].
    #[cfg(any(test, feature = "window-press"))]
    pub(crate) fn file_of(&self, place: &Place) -> PathBuf {
        stored::file_of(&self.dir, place)
    }

    /// **Writes `accepted` as `place`'s acceptances for the repo `repo_id`**, as this build's
    /// accept would have, for a test of another crate to start from (the app's lock row). Only a
    /// test turns `test-support` on, so no build that ships has it
    /// (`tools/release-features.mjs`).
    #[cfg(feature = "test-support")]
    pub fn seed(&self, place: &Place, repo_id: u64, accepted: Vec<Accepted>) -> io::Result<()> {
        stored::write(
            &self.dir,
            place,
            &File {
                v: V,
                place: place.clone(),
                repo_id,
                accepted,
            },
        )
    }

    /// **What the person accepted for `place`, the repo the forge identifies as `repo_id`**,
    /// oldest first: none before an accept, and none for a file that is not one this store wrote
    /// for that place and repo. An error only where the file is there and cannot be read, which
    /// the caller reads as no acceptance.
    pub fn read(&self, place: &Place, repo_id: u64) -> io::Result<Vec<Accepted>> {
        Ok(stored::read::<File>(&self.dir, place)?
            .filter(|file| file.v == V && &file.place == place && file.repo_id == repo_id)
            .map(|file| file.accepted)
            .unwrap_or_default())
    }

    /// **The gaps the person accepted for `place` as the repo `repo_id`**, as [`super::read`]
    /// takes them.
    pub fn gaps(&self, place: &Place, repo_id: u64) -> io::Result<Vec<Gap>> {
        Ok(self
            .read(place, repo_id)?
            .into_iter()
            .map(|one| one.gap)
            .collect())
    }

    /// Refuses to change `place`'s file where a newer purlis wrote it: its acceptances are not
    /// this build's to drop.
    #[cfg(any(test, feature = "window-press"))]
    fn refuse_a_newer_file(&self, place: &Place) -> io::Result<()> {
        match stored::read::<Versioned>(&self.dir, place)? {
            Some(Versioned { v }) if v > V => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "{}'s acceptances were written by a newer purlis (version {v}), so this one \
                     leaves them as they are",
                    place.as_str()
                ),
            )),
            _ => Ok(()),
        }
    }

    /// **Keeps the person's acceptance of `gaps` for `place`, the repo `repo_id`, at `at`**: each
    /// gap not already accepted is added, and one accepted before keeps its first time. A file
    /// held for another repo at the same place is replaced: its acceptances were of a repo that
    /// is no longer there. Reached only through [`press::accept`]. A file a newer purlis wrote
    /// is refused and left as it is: its acceptances are not this build's to drop.
    #[cfg(any(test, feature = "window-press"))]
    fn accept(&self, place: &Place, repo_id: u64, gaps: &[Gap], at: Timestamp) -> io::Result<()> {
        let _one_at_a_time = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
        self.refuse_a_newer_file(place)?;
        let mut accepted = self.read(place, repo_id)?;
        for gap in gaps {
            if !accepted.iter().any(|one| &one.gap == gap) {
                accepted.push(Accepted {
                    gap: gap.clone(),
                    at,
                });
            }
        }
        stored::write(
            &self.dir,
            place,
            &File {
                v: V,
                place: place.clone(),
                repo_id,
                accepted,
            },
        )
    }

    /// **Withdraws the person's acceptance of `gap` for `place`, the repo `repo_id`**: that gap
    /// reads open again, and every other acceptance stays. A file left with none is removed.
    /// Reached only through [`press::withdraw_gap`]. A file a newer purlis wrote is refused and
    /// left as it is, as an accept leaves it.
    #[cfg(any(test, feature = "window-press"))]
    fn withdraw_gap(&self, place: &Place, repo_id: u64, gap: &Gap) -> io::Result<()> {
        let _one_at_a_time = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
        self.refuse_a_newer_file(place)?;
        let mut accepted = self.read(place, repo_id)?;
        accepted.retain(|one| &one.gap != gap);
        if accepted.is_empty() {
            return match std::fs::remove_file(self.file_of(place)) {
                Err(why) if why.kind() != io::ErrorKind::NotFound => Err(why),
                _ => Ok(()),
            };
        }
        stored::write(
            &self.dir,
            place,
            &File {
                v: V,
                place: place.clone(),
                repo_id,
                accepted,
            },
        )
    }

    /// **Withdraws every acceptance kept for `place`** (#9507): Withdraw all, the person's way to
    /// drop acceptances whose gaps the lock no longer reads (a ruleset changed, a deploy key
    /// went) as well as the ones it does. The file goes. Reached only through
    /// [`press::withdraw_all`]. A file a newer purlis wrote is refused and left as it is.
    #[cfg(any(test, feature = "window-press"))]
    fn withdraw_all(&self, place: &Place) -> io::Result<()> {
        let _one_at_a_time = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
        self.refuse_a_newer_file(place)?;
        match std::fs::remove_file(self.file_of(place)) {
            Err(why) if why.kind() != io::ErrorKind::NotFound => Err(why),
            _ => Ok(()),
        }
    }
}

/// **The person's acceptances, named as `lock` names their gaps now** (#9449): a gap is matched
/// by its identity, and its names (a ruleset's, a team's, a user's login) are shown only, so an
/// acceptance whose gap the lock still reads shows the lock's names, not the ones written when
/// it was accepted. One the lock no longer reads keeps the file's.
pub fn named_as_now(accepted: Vec<Accepted>, lock: &Lock) -> Vec<Accepted> {
    let now: &[Gap] = match &lock.state {
        LockState::LockedExcept { accepted } => accepted,
        LockState::NotLocked { accepted, .. } => accepted,
        LockState::Locked | LockState::CannotRead(_) => &[],
    };
    accepted
        .into_iter()
        .map(|one| match now.iter().find(|gap| **gap == one.gap) {
            Some(gap) => Accepted {
                gap: gap.clone(),
                at: one.at,
            },
            None => one,
        })
        .collect()
}

/// **The one way to write the person's acceptances**: the window's accept press, in the app,
/// the only build with the `window-press` feature. The module's doc says why there is one.
#[cfg(feature = "window-press")]
pub mod press {
    use super::*;

    /// The person pressed accept on `gaps` of `place`, the repo `repo_id`, at `at`.
    pub fn accept(
        store: &Acceptances,
        place: &Place,
        repo_id: u64,
        gaps: &[Gap],
        at: Timestamp,
    ) -> io::Result<()> {
        store.accept(place, repo_id, gaps, at)
    }

    /// The person withdrew the acceptance of `gap` of `place`, the repo `repo_id`.
    pub fn withdraw_gap(
        store: &Acceptances,
        place: &Place,
        repo_id: u64,
        gap: &Gap,
    ) -> io::Result<()> {
        store.withdraw_gap(place, repo_id, gap)
    }

    /// The person withdrew every acceptance of `place` (Withdraw all, #9507).
    pub fn withdraw_all(store: &Acceptances, place: &Place) -> io::Result<()> {
        store.withdraw_all(place)
    }
}

#[cfg(test)]
mod tests;
