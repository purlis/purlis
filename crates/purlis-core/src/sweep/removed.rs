// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Removed** (map #7990, design §3.6): the record of what purlis removed, one JSON line per
//! removal, kept a month at a time in `<state>/removed-folders/<ws>/<yyyy-mm>.jsonl`, where
//! `<state>` is the clone's app state ([`state`]).
//!
//! - **Append-only.** A line is only ever appended; a month's file goes whole once the month
//!   ended more than [`super::Limits::keep_for`] ago ([`expire`]), and nothing is rewritten, so
//!   no append can race a rewrite.
//! - **The newline rule.** Every append reads the file's last byte first and writes `\n` before
//!   its line where the file does not end in one, so a line never welds onto a torn tail. A
//!   whole line that does not parse, and a torn tail, are skipped and counted
//!   ([`Read::unreadable`]), and `purlis doctor` says how many ([`said::could_not_read`]).
//! - **Private, and no link followed.** Every folder is this user's alone and `0700`, every file
//!   `0600`, and each is opened through the folder's held descriptor without following a link
//!   ([`purlis_same_user::PrivateDirectory`]). A chat's sandbox reads app state and never writes
//!   it (`sandbox::kept_by_purlis`).
//! - **Nothing writes it yet** in a shipped path (D27.3): the removal path that calls
//!   [`Removed::append`] is phase 2's A2, after these readers have shipped.

use std::io;
use std::path::{Path, PathBuf};

use super::{BranchFate, LastCommit, RemovedLine, Why};

/// The folder of `<state>` Removed is kept in, one folder per workspace below it.
pub const DIR: &str = "removed-folders";

/// **`<state>`** for the project at `root` (R-011): `<data>/app-state/<clone key>/`, the
/// clone's own app state ([`crate::appstate::dir`]); `None` where there is none yet, or no data
/// home.
pub fn state(root: &Path) -> Option<PathBuf> {
    let _ = root;
    todo!()
}

/// **The hidden ref of a removal** (R-158): `refs/purlis/removed/<id>`, derived from the mark's
/// id alone. Nothing reads a ref's name from a line.
pub fn hidden_ref(id: ulid::Ulid) -> String {
    let _ = id;
    todo!()
}

/// Whether the clocks agree (design §3.6, *The clock that expires things*): R1.2 builds the
/// verdict from `clock.json`; [`expire`] acts only on [`Clocks::Agree`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clocks {
    Agree,
    Disagree,
}

/// **One removal, as the reader joins it** (R-160): its line, with the bytes a later `freed_for`
/// line gave, the branch a later `branch_for` line corrected, and when a `restored` line says it
/// was restored. It carries no trigger: that is in the record only (R-159).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemovedEntry {
    /// The mark's id.
    pub id: ulid::Ulid,
    pub ts: String,
    pub repo: String,
    pub title: Option<String>,
    pub branch_name: String,
    pub piece: String,
    pub base: String,
    pub last_commit: LastCommit,
    pub checkout_bytes: u64,
    pub why: Why,
    pub branch: BranchFate,
    pub bytes_freed: Option<u64>,
    /// When it was restored, for the view only.
    pub restored: Option<String>,
}

impl RemovedEntry {
    /// The hidden ref Restore and expiry use: [`hidden_ref`] of the id, whatever the line held.
    pub fn hidden_ref(&self) -> String {
        hidden_ref(self.id)
    }
}

/// What a workspace's Removed reads as.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Read {
    /// One entry per removal within the last [`super::Limits::keep_for`], by its mark, newest
    /// first.
    pub entries: Vec<RemovedEntry>,
    /// The lines that could not be read: whole lines that do not parse, and torn tails.
    pub unreadable: usize,
}

/// **Removed in one `<state>`**: its folder, `<state>/removed-folders`.
#[derive(Debug, Clone)]
pub struct Removed {
    folder: PathBuf,
}

impl Removed {
    /// Removed in the app state `state`.
    pub fn at(state: &Path) -> Self {
        Self {
            folder: state.join(DIR),
        }
    }

    /// `<state>/removed-folders`.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// The month file of `ws` a line of time `ts` lands in: `<ws>/<yyyy-mm>.jsonl`, by `ts` in
    /// UTC.
    pub fn file_of(&self, ws: &str, ts: &str) -> io::Result<PathBuf> {
        let _ = (ws, ts);
        todo!()
    }

    /// **Appends `line`** to `ws`'s file of the month of its `ts` (R-153), under the newline
    /// rule.
    pub fn append(&self, ws: &str, line: &RemovedLine) -> io::Result<()> {
        let _ = (ws, line);
        todo!()
    }

    /// Appends `{"v":1,"freed_for":<id>,"bytes_freed":<deleted>}` to the current month's file:
    /// `deleted` is the size that was deleted, never a change in free space (R-162).
    pub fn freed(
        &self,
        ws: &str,
        id: ulid::Ulid,
        deleted: u64,
        now: jiff::Timestamp,
    ) -> io::Result<()> {
        let _ = (ws, id, deleted, now);
        todo!()
    }

    /// Appends `{"v":1,"branch_for":<id>,"branch":<fate>}` to the current month's file.
    pub fn branch_for(
        &self,
        ws: &str,
        id: ulid::Ulid,
        fate: BranchFate,
        now: jiff::Timestamp,
    ) -> io::Result<()> {
        let _ = (ws, id, fate, now);
        todo!()
    }

    /// Appends `{"v":1,"restored":<id>,"ts":<now>}` to the current month's file.
    pub fn restored(&self, ws: &str, id: ulid::Ulid, now: jiff::Timestamp) -> io::Result<()> {
        let _ = (ws, id, now);
        todo!()
    }

    /// **Reads `ws`'s Removed** (R-160): one entry per mark within `keep_for` of `now`.
    pub fn read(
        &self,
        ws: &str,
        now: jiff::Timestamp,
        keep_for: std::time::Duration,
    ) -> io::Result<Read> {
        let _ = (ws, now, keep_for);
        todo!()
    }

    /// The lines of every workspace's Removed that could not be read, for `purlis doctor`.
    pub fn unreadable(&self) -> io::Result<usize> {
        todo!()
    }

    /// Whether a line of Removed has a `"v"` this build does not know ([`super::newer_version_in`]).
    pub fn newer_version(&self) -> io::Result<bool> {
        super::newer_version_in(&[&self.folder])
    }
}

/// **Expires whole month files** (R-154): each workspace's file of a month that ended more than
/// `keep_for` before `now` is deleted, and only where `clocks` agree. No file is rewritten. The
/// files deleted.
pub fn expire(
    removed: &Removed,
    now: jiff::Timestamp,
    keep_for: std::time::Duration,
    clocks: Clocks,
) -> io::Result<Vec<PathBuf>> {
    let _ = (removed, now, keep_for, clocks);
    todo!()
}

/// What Removed says.
pub mod said {
    /// `purlis doctor`'s row (R-161, design §10).
    pub fn could_not_read(lines: usize) -> String {
        let _ = lines;
        todo!()
    }
}
