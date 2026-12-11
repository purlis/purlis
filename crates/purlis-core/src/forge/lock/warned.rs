// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The day the window last warned of each repo's open lock** (G12b, #7208): when a chat's run
//! is given the forge route for a repo whose lock has a gap the person has not accepted, the
//! window warns once per repo per day, and the chat goes on. This store is what keeps "once per
//! day" across a restart of the app. See `docs/plane-format.md`, `lock-warned/<hash>.json`.
//!
//! **A day is used up only by a warning the person saw** (ruling of 2026-12-11, #9506): the
//! window writes it when it draws the warning in a pane in sight, or when the person dismisses
//! it ([`Warned::shown`]), never when a chat is given a route. A chat that closed first, or one
//! a chat started that no one looked at, leaves the day's warning for the next chat.
//!
//! **Rebuildable**: a file lost, of another version or place, past its size, not JSON, or that is
//! a link reads as never warned, which costs one more warning that day, never one fewer. No chat
//! reads or writes it (`sandbox::kept_by_purlis`): one that wrote it could keep the person from
//! being warned, and one that read it would learn which repos are open.

use std::io;
use std::path::PathBuf;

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

/// **The warnings in `dir`**: nothing is made on disk until the first warning shown.
#[derive(Debug, Clone)]
pub struct Warned {
    dir: PathBuf,
}

impl Warned {
    /// The store in `dir` ([`root`] for the app's own).
    pub fn at(dir: impl Into<PathBuf>) -> Warned {
        Warned { dir: dir.into() }
    }

    /// **Whether the person was warned of `place` on `today`**: it only reads. A file that cannot
    /// be read counts as never warned, so a store that fails warns more, never less.
    pub fn warned_on(&self, place: &Place, today: Date) -> bool {
        stored::read::<File>(&self.dir, place)
            .ok()
            .flatten()
            .is_some_and(|file| file.v == V && &file.place == place && file.day == today)
    }

    /// **The person was warned of `place` on `today`**: the window drew the warning in a pane in
    /// sight, or the person dismissed it. The rest of that day's chats on it are not warned.
    pub fn shown(&self, place: &Place, today: Date) -> io::Result<()> {
        stored::write(
            &self.dir,
            place,
            &File {
                v: V,
                place: place.clone(),
                day: today,
            },
        )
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
    fn a_repo_is_warned_of_once_a_day_once_shown() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Warned::at(tmp.path());
        assert!(!store.warned_on(&api(), day("2026-12-11")));
        // Asking keeps nothing.
        assert!(!store.warned_on(&api(), day("2026-12-11")));
        store.shown(&api(), day("2026-12-11")).unwrap();
        assert!(store.warned_on(&api(), day("2026-12-11")));
        // Another repo is its own.
        let web = Place::github("github.com", "acme/web").unwrap();
        assert!(!store.warned_on(&web, day("2026-12-11")));
        // The next day warns again.
        assert!(!store.warned_on(&api(), day("2026-12-12")));
    }

    #[test]
    fn once_a_day_holds_for_a_store_opened_again() {
        let tmp = tempfile::tempdir().unwrap();
        Warned::at(tmp.path())
            .shown(&api(), day("2026-12-11"))
            .unwrap();
        // What the app sees after a restart: the same folder, read anew.
        assert!(Warned::at(tmp.path()).warned_on(&api(), day("2026-12-11")));
    }

    #[test]
    fn a_file_that_is_not_one_of_this_stores_reads_as_never_warned() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Warned::at(tmp.path());
        store.shown(&api(), day("2026-12-11")).unwrap();
        std::fs::write(stored::file_of(tmp.path(), &api()), b"not json").unwrap();
        assert!(!store.warned_on(&api(), day("2026-12-11")));
    }
}
