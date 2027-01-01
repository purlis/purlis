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
//! - **The `v` rule.** A line of a `"v"` that is not this build's is another version's: it is
//!   read where it reads as this version's line, skipped otherwise, and never counted as
//!   unreadable; [`Removed::newer_version`] is what closes automatic removal over it (R-105).
//! - **Private, and no link followed.** Every folder is this user's alone and `0700`, every file
//!   `0600`, and each file is opened through its folder's held descriptor without following a
//!   link ([`purlis_same_user::PrivateDirectory`]); a month file or a workspace folder that is a
//!   link is never read, written or expired through. A chat's sandbox reads app state and never
//!   writes it (`sandbox::kept_by_purlis`).
//! - **Unix only.** The store is built on [`purlis_same_user`], which is unix's alone, so Windows
//!   has no Removed yet: its first build carries core local work without the sweep's removals
//!   (D27.2), and nothing there reads or writes these files.
//! - **The Repos view reads it through the sweeper** (F3, #8165): with each workspace's open
//!   marks, kept in memory, so the model and a page of Earlier read no file.

use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};

use purlis_same_user::PrivateDirectory;
use serde::{Deserialize, Serialize};

use super::{BranchFate, LastCommit, RemovedLine, RemovedWhy, STORE_V};

/// The folder of `<state>` Removed is kept in, one folder per workspace below it.
pub const DIR: &str = "removed-folders";

/// **`<state>`** for the project at `root` (R-011): `<data>/app-state/<clone key>/`, the
/// clone's own app state ([`crate::appstate::dir`]); `None` where there is none yet, or no data
/// home.
pub fn state(root: &Path) -> Option<PathBuf> {
    crate::appstate::dir(root)
}

/// **The hidden ref of a removal** (R-158): `refs/purlis/removed/<id>`, derived from the mark's
/// id alone. Nothing reads a ref's name from a line. The namespace is spelled once, as
/// [`crate::worktree::standing::REMOVED`], where the one delete function writes it.
pub fn hidden_ref(id: ulid::Ulid) -> String {
    crate::worktree::standing::hidden_ref(id)
}

/// Whether the clocks agree (design §3.6, *The clock that expires things*): [`super::Expiring`]
/// is the verdict for what purlis keeps; [`expire`] acts only on [`Clocks::Agree`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clocks {
    Agree,
    Disagree,
}

/// **One removal, as the reader joins it** (R-160): its line, with the bytes a later `freed_for`
/// line gave, the branch a later `branch_for` line corrected, and when a `restored` line says it
/// was restored. It carries no trigger: that is in the record only (R-159).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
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
    pub why: RemovedWhy,
    pub branch: BranchFate,
    pub bytes_freed: Option<u64>,
    /// When it was restored, for the view only.
    pub restored: Option<String>,
    /// Where purlis set its folder aside and why, while it is there (R-584): only
    /// [`super::intent::StateRecords::removed_of`] fills it, from the mark.
    pub set_aside: Option<crate::reposmodel::SetAsideNote>,
}

impl Entry {
    /// The hidden ref Restore and expiry use: [`hidden_ref`] of the id, whatever the line held.
    pub fn hidden_ref(&self) -> String {
        hidden_ref(self.id)
    }

    pub(super) fn of(line: RemovedLine) -> Self {
        Self {
            id: line.id,
            ts: line.ts,
            repo: line.repo,
            title: line.title,
            branch_name: line.branch_name,
            piece: line.piece,
            base: line.base,
            last_commit: line.last_commit,
            checkout_bytes: line.checkout_bytes,
            why: line.why,
            branch: line.branch,
            bytes_freed: line.bytes_freed,
            restored: None,
            set_aside: None,
        }
    }
}

/// What a workspace's Removed reads as.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Read {
    /// One entry per removal within the last [`super::Limits::keep_for`], by its mark, newest
    /// first.
    pub entries: Vec<Entry>,
    /// The lines that could not be read: whole lines that do not parse, and torn tails.
    pub unreadable: usize,
    /// The month files that could not be read at all, each with why: none of their lines is in
    /// `entries` or counted in `unreadable` (D26.11).
    pub files: Vec<Unread>,
}

/// A file or folder of Removed that could not be read, or expired, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unread {
    pub path: PathBuf,
    pub why: String,
}

/// What every workspace's Removed could not read, for `purlis doctor`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Unreadable {
    /// Lines skipped and counted.
    pub lines: usize,
    /// Whole files that could not be read.
    pub files: Vec<Unread>,
}

/// What an expiry did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Expired {
    /// The month files deleted.
    pub gone: Vec<PathBuf>,
    /// What was due and could not be deleted, or a workspace's folder that could not be read,
    /// each with why: kept until a later run (D26.11).
    pub kept: Vec<Unread>,
}

/// `{"v":1,"freed_for":<id>,"bytes_freed":…}`: the bytes a removal's deletion freed.
#[derive(Serialize, Deserialize)]
struct FreedFor {
    v: u64,
    freed_for: ulid::Ulid,
    bytes_freed: u64,
}

/// `{"v":1,"branch_for":<id>,"branch":…}`: a removal's branch, corrected.
#[derive(Serialize, Deserialize)]
struct BranchFor {
    v: u64,
    branch_for: ulid::Ulid,
    branch: BranchFate,
}

/// `{"v":1,"restored":<id>,"ts":…}`: a removal restored, for the view.
#[derive(Serialize, Deserialize)]
struct Restored {
    v: u64,
    restored: ulid::Ulid,
    ts: String,
}

/// Any line of Removed.
#[derive(Deserialize)]
#[serde(untagged)]
enum Written {
    Freed(FreedFor),
    Branch(BranchFor),
    Restored(Restored),
    Removal(Box<RemovedLine>),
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
        plain(ws)?;
        Ok(self.folder.join(ws).join(month_file(ts)?))
    }

    /// **Appends `line`** to `ws`'s file of the month of its `ts` (R-153), under the newline
    /// rule.
    pub fn append(&self, ws: &str, line: &RemovedLine) -> io::Result<()> {
        let name = month_file(&line.ts)?;
        self.append_to(ws, &name, line)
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
        let line = FreedFor {
            v: STORE_V,
            freed_for: id,
            bytes_freed: deleted,
        };
        self.append_to(ws, &month_file_of(now), &line)
    }

    /// Appends `{"v":1,"branch_for":<id>,"branch":<fate>}` to the current month's file.
    pub fn branch_for(
        &self,
        ws: &str,
        id: ulid::Ulid,
        fate: BranchFate,
        now: jiff::Timestamp,
    ) -> io::Result<()> {
        let line = BranchFor {
            v: STORE_V,
            branch_for: id,
            branch: fate,
        };
        self.append_to(ws, &month_file_of(now), &line)
    }

    /// Appends `{"v":1,"restored":<id>,"ts":<now>}` to the current month's file.
    pub fn restored(&self, ws: &str, id: ulid::Ulid, now: jiff::Timestamp) -> io::Result<()> {
        let line = Restored {
            v: STORE_V,
            restored: id,
            ts: now.to_string(),
        };
        self.append_to(ws, &month_file_of(now), &line)
    }

    /// **Reads `ws`'s Removed** (R-160): one entry per mark within `keep_for` of `now`, a
    /// second line of a mark dropped, and its `freed_for`, `branch_for` and `restored` lines
    /// joined to it, from whichever month they are in; a join whose mark is not held is skipped.
    pub fn read(
        &self,
        ws: &str,
        now: jiff::Timestamp,
        keep_for: std::time::Duration,
    ) -> io::Result<Read> {
        let Some(dir) = self.ws_dir(ws, false)? else {
            return Ok(Read::default());
        };
        let mut read = read_dir(&dir)?;
        let now_ms = u64::try_from(now.as_millisecond()).unwrap_or(0);
        let keep_ms = u64::try_from(keep_for.as_millis()).unwrap_or(u64::MAX);
        read.entries
            .retain(|entry| now_ms.saturating_sub(entry.id.timestamp_ms()) <= keep_ms);
        read.entries
            .sort_by_key(|entry| std::cmp::Reverse(entry.id));
        Ok(read)
    }

    /// **Every removal of every workspace, whatever its age**, as `(workspace, entry)`: what
    /// `purlis doctor` looks for a removed folder's place by (R-501). A workspace's folder that
    /// cannot be opened is an error.
    pub fn every_entry(&self) -> io::Result<Vec<(String, Entry)>> {
        let mut every = Vec::new();
        for ws in self.workspaces()? {
            if let Some(dir) = self.ws_dir(&ws, false)? {
                every.extend(read_dir(&dir)?.entries.into_iter().map(|e| (ws.clone(), e)));
            }
        }
        Ok(every)
    }

    /// What every workspace's Removed could not read, for `purlis doctor`. A workspace's folder
    /// that cannot be opened is an error.
    pub fn unreadable(&self) -> io::Result<Unreadable> {
        let mut unreadable = Unreadable::default();
        for ws in self.workspaces()? {
            if let Some(dir) = self.ws_dir(&ws, false)? {
                let read = read_dir(&dir)?;
                unreadable.lines += read.unreadable;
                unreadable.files.extend(read.files);
            }
        }
        Ok(unreadable)
    }

    /// Whether a line of Removed has a `"v"` this build does not know ([`super::newer_version_in`]).
    pub fn newer_version(&self) -> io::Result<bool> {
        super::newer_version_in(&[&self.folder])
    }

    /// `line`, as one line appended to `ws`'s month file `name` under the newline rule. Writers
    /// take the file's `flock` in turn; a write or sync that fails part way (a full disk) is
    /// taken back to the file's length before it, and its error returned, so no half line stays.
    fn append_to(&self, ws: &str, name: &str, line: &impl Serialize) -> io::Result<()> {
        use std::io::Write as _;
        use std::os::unix::fs::FileExt as _;

        let text = serde_json::to_vec(line).map_err(io::Error::other)?;
        let dir = self
            .ws_dir(ws, true)?
            .ok_or_else(|| io::Error::other("the workspace's folder was not made"))?;
        let mut file = dir.append_file(name)?;
        file.lock()?;
        let len = file.metadata()?.len();
        let mut bytes = Vec::with_capacity(text.len() + 2);
        if len > 0 {
            let mut last = [0u8];
            file.read_exact_at(&mut last, len - 1)?;
            if last != *b"\n" {
                bytes.push(b'\n');
            }
        }
        bytes.extend_from_slice(&text);
        bytes.push(b'\n');
        // One write of the whole line, on a file opened to append.
        if let Err(why) = file.write_all(&bytes).and_then(|()| file.sync_data()) {
            return match file.set_len(len) {
                Ok(()) => Err(why),
                Err(also) => Err(io::Error::new(
                    why.kind(),
                    format!("{why}, and the part written could not be taken back: {also}"),
                )),
            };
        }
        Ok(())
    }

    /// `ws`'s folder, held: made where `make`, and `None` where it is not there and not made.
    /// A folder, or `removed-folders` itself, that is a link or not this user's is refused.
    fn ws_dir(&self, ws: &str, make: bool) -> io::Result<Option<PrivateDirectory>> {
        plain(ws)?;
        if make {
            return PrivateDirectory::open(&self.folder)?
                .open_dir(ws, true)
                .map(Some);
        }
        // Read without making or changing anything: a chat's sandbox reads it too.
        let found = PrivateDirectory::open_existing(&self.folder)
            .and_then(|removed| removed.open_dir(ws, false));
        match found {
            Ok(dir) => Ok(Some(dir)),
            Err(why) if why.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(why) => Err(why),
        }
    }

    /// The workspaces Removed has a folder for: links and files are not one.
    fn workspaces(&self) -> io::Result<Vec<String>> {
        let entries = match std::fs::read_dir(&self.folder) {
            Ok(entries) => entries,
            Err(why) if why.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(why) => return Err(why),
        };
        let mut found = Vec::new();
        for entry in entries {
            let entry = entry?;
            if entry.file_type()?.is_dir()
                && let Ok(name) = entry.file_name().into_string()
                && plain(&name).is_ok()
            {
                found.push(name);
            }
        }
        Ok(found)
    }
}

/// **Expires whole month files** (R-154): each workspace's file of a month that ended more than
/// `keep_for` before `now` is deleted, and only where `clocks` agree. No file is rewritten, and
/// a link is never followed. The files deleted. A workspace or a file that cannot be expired is
/// passed by, and kept, and the rest still expire; only a folder of Removed that cannot be listed
/// is an error.
pub fn expire(
    removed: &Removed,
    now: jiff::Timestamp,
    keep_for: std::time::Duration,
    clocks: Clocks,
) -> io::Result<Expired> {
    let mut expired = Expired::default();
    if clocks != Clocks::Agree {
        return Ok(expired);
    }
    let keep_for = jiff::SignedDuration::try_from(keep_for).map_err(io::Error::other)?;
    for ws in removed.workspaces()? {
        let files = match removed.ws_dir(&ws, false) {
            Ok(Some(dir)) => month_files(&dir).map(|files| (dir, files)),
            Ok(None) => continue,
            Err(why) => Err(why),
        };
        let (dir, files) = match files {
            Ok(found) => found,
            Err(why) => {
                expired.kept.push(Unread {
                    path: removed.folder.join(&ws),
                    why: why.to_string(),
                });
                continue;
            }
        };
        for (name, month) in files {
            let due = month_end(month).is_ok_and(|ended| {
                ended
                    .checked_add(keep_for)
                    .is_ok_and(|expires| expires < now)
            });
            if !due {
                continue;
            }
            match dir.remove_file(&name) {
                Ok(()) => expired.gone.push(dir.path().join(&name)),
                // Another expiry deleted it first.
                Err(why) if why.kind() == io::ErrorKind::NotFound => {}
                Err(why) => expired.kept.push(Unread {
                    path: dir.path().join(&name),
                    why: why.to_string(),
                }),
            }
        }
    }
    expired.gone.sort();
    Ok(expired)
}

/// What Removed says.
pub mod said {
    /// `purlis doctor`'s row (R-161, design §10).
    pub fn could_not_read(lines: usize) -> String {
        format!("Removed lines purlis could not read: {lines}")
    }

    /// `purlis doctor`'s row for a whole month file that could not be read (D26.11).
    pub fn file_could_not_be_read(path: &std::path::Path, why: &str) -> String {
        format!(
            "A file of removed folders purlis could not read: {} ({why})",
            path.display()
        )
    }
}

/// Refuses `ws` unless it is one plain name.
fn plain(ws: &str) -> io::Result<()> {
    if ws.is_empty() || ws == "." || ws == ".." || ws.contains(['/', '\\', '\0']) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{ws:?} is not a workspace's name"),
        ));
    }
    Ok(())
}

/// A month, as its year and month.
type Month = (i16, i8);

/// The month file a line of time `ts` lands in, by `ts` in UTC.
fn month_file(ts: &str) -> io::Result<String> {
    let at: jiff::Timestamp = ts.parse().map_err(|why| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{ts:?} is not a time: {why}"),
        )
    })?;
    Ok(month_file_of(at))
}

fn month_file_of(at: jiff::Timestamp) -> String {
    let date = at.to_zoned(jiff::tz::TimeZone::UTC).date();
    named((date.year(), date.month()))
}

fn named((year, month): Month) -> String {
    format!("{year:04}-{month:02}.jsonl")
}

/// The month a file's name names, where it is a month file's name as [`named`] writes it.
fn month_named(name: &str) -> Option<Month> {
    let (year, month) = name.strip_suffix(".jsonl")?.split_once('-')?;
    let found = (year.parse().ok()?, month.parse().ok()?);
    ((1..=12).contains(&found.1) && named(found) == name).then_some(found)
}

/// The first instant after `month`, in UTC.
fn month_end((year, month): Month) -> io::Result<jiff::Timestamp> {
    jiff::civil::Date::new(year, month, 1)
        .and_then(|first| first.checked_add(jiff::Span::new().months(1)))
        .and_then(|next| next.to_zoned(jiff::tz::TimeZone::UTC))
        .map(|next| next.timestamp())
        .map_err(io::Error::other)
}

/// The month files in `dir`, oldest first: regular files named as a month, never a link.
fn month_files(dir: &PrivateDirectory) -> io::Result<Vec<(String, Month)>> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir.path())? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }
        if let Some((name, month)) = entry
            .file_name()
            .into_string()
            .ok()
            .and_then(|name| month_named(&name).map(|month| (name, month)))
        {
            found.push((name, month));
        }
    }
    found.sort_by_key(|(_, month)| *month);
    Ok(found)
}

/// Every month file of one workspace's folder, joined: one entry per mark, in no order, and the
/// lines that could not be read.
fn read_dir(dir: &PrivateDirectory) -> io::Result<Read> {
    use std::io::Read as _;

    let mut entries: Vec<Entry> = Vec::new();
    let mut seen: HashSet<ulid::Ulid> = HashSet::new();
    let mut freed: HashMap<ulid::Ulid, u64> = HashMap::new();
    let mut branch: HashMap<ulid::Ulid, BranchFate> = HashMap::new();
    let mut restored: HashMap<ulid::Ulid, String> = HashMap::new();
    let mut unreadable = 0;
    let mut files = Vec::new();
    for (name, _) in month_files(dir)? {
        let mut bytes = Vec::new();
        match dir
            .open_file(&name)
            .and_then(|mut file| file.read_to_end(&mut bytes))
        {
            Ok(_) => {}
            // Expired since it was listed.
            Err(why) if why.kind() == io::ErrorKind::NotFound => continue,
            // One file that cannot be read hides no other: it is carried whole, with why, and
            // the rest read.
            Err(why) => {
                files.push(Unread {
                    path: dir.path().join(&name),
                    why: why.to_string(),
                });
                continue;
            }
        }
        let mut lines: Vec<&[u8]> = bytes.split(|b| *b == b'\n').collect();
        // What follows the last newline is a torn tail, unless it is nothing.
        if lines.pop().is_some_and(|tail| !tail.is_empty()) {
            unreadable += 1;
        }
        for line in lines {
            let Ok(text) = std::str::from_utf8(line) else {
                unreadable += 1;
                continue;
            };
            if text.trim().is_empty() {
                continue;
            }
            match serde_json::from_str::<Written>(text) {
                Ok(Written::Removal(line)) => {
                    if seen.insert(line.id) {
                        entries.push(Entry::of(*line));
                    }
                }
                Ok(Written::Freed(line)) => {
                    freed.insert(line.freed_for, line.bytes_freed);
                }
                Ok(Written::Branch(line)) => {
                    branch.insert(line.branch_for, line.branch);
                }
                Ok(Written::Restored(line)) => {
                    restored.insert(line.restored, line.ts);
                }
                Err(_) if another_version(text) => {}
                Err(_) => unreadable += 1,
            }
        }
    }
    for entry in &mut entries {
        if let Some(bytes) = freed.remove(&entry.id) {
            entry.bytes_freed = Some(bytes);
        }
        if let Some(fate) = branch.remove(&entry.id) {
            entry.branch = fate;
        }
        entry.restored = restored.remove(&entry.id);
    }
    Ok(Read {
        entries,
        unreadable,
        files,
    })
}

/// Whether `text` is a JSON object with a `"v"` that is not this build's (a number above it, a
/// string, a fraction): another version's line, which says nothing to this one and is not
/// unreadable. It is the rule [`super::newer_version_in`] reads, so the version check closes
/// automatic removal over every such line.
fn another_version(text: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(text)
        .ok()
        .and_then(|line| line.get("v").cloned())
        .is_some_and(|v| v.as_u64() != Some(STORE_V))
}
