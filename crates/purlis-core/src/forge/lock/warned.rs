// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The day the window last warned of each repo's open lock** (G12b, #7208): when a chat's run
//! is given the forge route for a repo whose lock has a gap the person has not accepted, the
//! window warns once per repo per day, and the chat goes on. This store is what keeps "once per
//! day" across a restart of the app. See `docs/plane-format.md`, `lock-warned/<hash>.json`.
//!
//! **Rebuildable**: a file lost, of another version or place, past its size, not JSON, or that is
//! a link reads as never warned, which costs one more warning that day, never one fewer. No chat
//! reads or writes it (`sandbox::kept_by_purlis`): one that wrote it could keep the person from
//! being warned, and one that read it would learn which repos are open.

use std::io;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use super::stored;
use crate::work::cache::Place;

/// The folder of [`root`], in a data home.
pub const DIR: &str = "lock-warned";

/// The version of the file this store writes and reads.
const V: u32 = 1;

/// **Where the warnings are kept on `machine`**: `lock-warned` in purlis's data home, beside the
/// lock's other stores.
pub fn root(machine: &crate::sandbox::Machine) -> Option<PathBuf> {
    crate::sandbox::Homes::charter_data(machine).map(|data| data.join(DIR))
}

/// The file, as written.
#[derive(Serialize, Deserialize)]
struct File {
    v: u32,
    place: Place,
    /// The person's day the window last warned of the repo, in this machine's time zone.
    day: Date,
}

/// One look-and-write at a time in this process, so two chats started at once warn once.
static WARNING: Mutex<()> = Mutex::new(());

/// **The warnings in `dir`**: nothing is made on disk until the first warning.
#[derive(Debug, Clone)]
pub struct Warned {
    dir: PathBuf,
}

impl Warned {
    /// The store in `dir` ([`root`] for the app's own).
    pub fn at(dir: impl Into<PathBuf>) -> Warned {
        Warned { dir: dir.into() }
    }

    /// **Whether `place` is to be warned of on `today`**: true, and `today` kept, where it was
    /// not warned of that day; false where it was. A file that cannot be read counts as never
    /// warned; a warning that cannot be kept is still given (the error is the caller's to log),
    /// so a store that fails warns more, never less.
    pub fn first_today(&self, place: &Place, today: Date) -> (bool, io::Result<()>) {
        let _one_at_a_time = WARNING.lock().unwrap_or_else(PoisonError::into_inner);
        let warned = stored::read::<File>(&self.dir, place)
            .ok()
            .flatten()
            .is_some_and(|file| file.v == V && &file.place == place && file.day == today);
        if warned {
            return (false, Ok(()));
        }
        let kept = stored::write(
            &self.dir,
            place,
            &File {
                v: V,
                place: place.clone(),
                day: today,
            },
        );
        (true, kept)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn api() -> Place {
        Place::github("github.com", "acme/api").unwrap()
    }

    fn day(text: &str) -> Date {
        text.parse().unwrap()
    }

    #[test]
    fn a_repo_is_warned_of_once_a_day() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Warned::at(tmp.path());
        assert!(store.first_today(&api(), day("2026-12-11")).0);
        assert!(!store.first_today(&api(), day("2026-12-11")).0);
        // Another repo is its own.
        let web = Place::github("github.com", "acme/web").unwrap();
        assert!(store.first_today(&web, day("2026-12-11")).0);
        // The next day warns again, once.
        assert!(store.first_today(&api(), day("2026-12-12")).0);
        assert!(!store.first_today(&api(), day("2026-12-12")).0);
    }

    #[test]
    fn once_a_day_holds_for_a_store_opened_again() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(
            Warned::at(tmp.path())
                .first_today(&api(), day("2026-12-11"))
                .0
        );
        // What the app sees after a restart: the same folder, read anew.
        assert!(
            !Warned::at(tmp.path())
                .first_today(&api(), day("2026-12-11"))
                .0
        );
    }

    #[test]
    fn a_file_that_is_not_one_of_this_stores_reads_as_never_warned() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Warned::at(tmp.path());
        assert!(store.first_today(&api(), day("2026-12-11")).0);
        std::fs::write(stored::file_of(tmp.path(), &api()), b"not json").unwrap();
        assert!(store.first_today(&api(), day("2026-12-11")).0);
    }
}
