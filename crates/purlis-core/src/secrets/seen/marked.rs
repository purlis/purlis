// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The chats that were handed a value this app does not mask**, by their ids (ADR 0138 as amended
//! 2026-12-28): no phone reads what one may repeat.
//!
//! **In a small file of their own**, [`FILE`] in the folder of what the app remembers
//! ([`super::DIR`]), which no chat reads or writes. A chat's id is no secret, so the file has no key,
//! and it is kept on every platform. A mark is written before [`handed_one_not_masked`] returns, which is
//! before anything that rests on it is given. **The disk is waited for with nothing held that another
//! thread asks after a mark by**: whoever marks a chat under a lock of its own does so in memory
//! ([`waits_unwritten`]), and waits for the disk ([`marks_are_written`]) once it has let go.
//!
//! **Where marks may be missing, each chat from before then counts as marked** ([`is_marked`]): the
//! file could not be read or written, or had more than [`MOST`]. A chat this app saw begin since is
//! told apart by its id, and never by a clock.

use std::collections::BTreeSet;
use std::io::{self, Read as _};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};

/// The file's name in the folder.
pub(super) const FILE: &str = "marked-chats";

/// The version of the file.
const V: u32 = 1;

/// The most chats marked, and the most kept as begun since marks were missing. Past the first the
/// oldest mark goes, and every chat from before counts as marked instead.
const MOST: usize = 4096;

/// The most bytes the file is read to: more than a full one has.
const MOST_BYTES: u64 = 1024 * 1024;

/// The file, as written.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct File {
    v: u32,
    /// Whether marks may be missing.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    some_missing: bool,
    /// The chats the app saw begin since they may be, by their ids.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    begun_since: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    chats: BTreeSet<String>,
    /// The chats the next start marks, by their ids: those it is not known of yet ([`waits_unwritten`]),
    /// and those this process alone knows the values of ([`marked_from_the_next_start_unwritten`]).
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    waiting: BTreeSet<String>,
}

/// What this process knows of the marks.
#[derive(Debug, Default)]
struct Marks {
    /// The folder of the file; none where this process keeps none.
    dir: Option<PathBuf>,
    file: File,
    /// The chats marked from the next start on, which are written among the waiting.
    from_the_next: BTreeSet<String>,
    /// How many times the file changed here, and how many of those the disk has.
    changed: u64,
    written: u64,
}

impl Marks {
    /// What is in `dir`, for an app that starts, to be written again at once. With no folder nothing
    /// outlives a start, so marks may be missing from the first one.
    fn starts(dir: Option<PathBuf>) -> Self {
        let read = match &dir {
            Some(dir) => read(dir),
            None => Err(io::Error::other("there is no folder to keep it in")),
        };
        let mut marks = Self {
            dir,
            file: File::default(),
            from_the_next: BTreeSet::new(),
            changed: 1,
            written: 0,
        };
        match read {
            Ok(Some(file)) => marks.file = file,
            Ok(None) => {}
            Err(_) => marks.some_are_missing(),
        }
        // What they waited for ended with the last run.
        for id in std::mem::take(&mut marks.file.waiting) {
            marks.adds(id);
        }
        marks
    }

    /// It changed where `is_new`.
    fn changes(&mut self, is_new: bool) {
        self.changed += u64::from(is_new);
    }

    /// Every chat there is now counts as marked.
    fn some_are_missing(&mut self) {
        self.file.some_missing = true;
        self.file.begun_since.clear();
        self.changes(true);
    }

    /// Marks chat `id`.
    fn adds(&mut self, id: String) {
        let is_new = self.file.chats.insert(id);
        self.changes(is_new);
        if self.file.chats.len() > MOST {
            self.file.chats.pop_first();
            self.some_are_missing();
        }
    }

    /// Chat `id` waits to be judged. One more than [`MOST`] is marked instead.
    fn waits(&mut self, id: &str) {
        if self.file.waiting.len() >= MOST && !self.file.waiting.contains(id) {
            self.adds(id.to_owned());
            return;
        }
        let is_new = self.file.waiting.insert(id.to_owned());
        self.changes(is_new);
    }

    /// Chat `id` is marked from the next start on. One more than [`MOST`] is marked now instead.
    fn is_from_the_next(&mut self, id: &str) {
        if self.from_the_next.contains(id) {
            return;
        }
        if self.from_the_next.len() >= MOST {
            self.adds(id.to_owned());
            return;
        }
        self.from_the_next.insert(id.to_owned());
        self.changes(true);
    }

    /// The file as it is to be on the disk.
    fn to_write(&self) -> File {
        let mut file = self.file.clone();
        file.waiting.extend(self.from_the_next.iter().cloned());
        file
    }

    /// Chat `id` waits no more.
    fn is_judged(&mut self, id: &str) {
        let was_there = self.file.waiting.remove(id);
        self.changes(was_there);
    }

    /// Chat `id` begins, which is kept while marks may be missing.
    fn begins(&mut self, id: &str) {
        if !self.file.some_missing || !self.file.begun_since.insert(id.to_owned()) {
            return;
        }
        while self.file.begun_since.len() > MOST {
            self.file.begun_since.pop_first();
        }
        self.changes(true);
    }

    fn has(&self, id: &str) -> bool {
        self.file.chats.contains(id)
            || (self.file.some_missing && !self.file.begun_since.contains(id))
    }

    fn has_any(&self) -> bool {
        self.file.some_missing || !self.file.chats.is_empty()
    }
}

/// The file in `dir`: none where there is none, and an error where it is no file of this version, or a
/// link stands in its place.
fn read(dir: &Path) -> io::Result<Option<File>> {
    let file = match crate::contain::open_no_link(dir, &dir.join(FILE)) {
        Err(why) if why.kind() == io::ErrorKind::NotFound => return Ok(None),
        file => file?,
    };
    if !file.metadata()?.is_file() {
        return Err(io::Error::other("it is no plain file"));
    }
    let mut bytes = Vec::new();
    file.take(MOST_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MOST_BYTES {
        return Err(io::Error::other("the file is too large"));
    }
    let file: File = serde_json::from_slice(&bytes).map_err(io::Error::other)?;
    if file.v != V {
        return Err(io::Error::other("the file is of another version"));
    }
    Ok(Some(file))
}

/// `file` in `dir`, written as this returns, and synced where the platform can ([`sync_folder`]).
fn write(dir: &Path, file: &File) -> io::Result<()> {
    let text = serde_json::to_vec(&File {
        v: V,
        ..file.clone()
    })
    .map_err(io::Error::other)?;
    let is_new = !dir.is_dir();
    crate::rewrite::create_dir_all(dir)?;
    crate::rewrite::replace(dir, &dir.join(FILE), &text, crate::rewrite::Mode::Private)?;
    sync_folder(dir)?;
    match dir.parent() {
        Some(parent) if is_new => sync_folder(parent),
        _ => Ok(()),
    }
}

/// The names in `dir` are on the disk. Only Unix syncs a folder.
fn sync_folder(dir: &Path) -> io::Result<()> {
    #[cfg(unix)]
    std::fs::File::open(dir)?.sync_all()?;
    let _ = dir;
    Ok(())
}

/// The marks, and what puts them on the disk.
#[derive(Debug, Default)]
struct Kept {
    marks: Mutex<Marks>,
    /// Held as the file is written: by one at a time, and with the marks not held.
    writing: Mutex<()>,
}

impl Kept {
    fn held(&self) -> MutexGuard<'_, Marks> {
        self.marks.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `change` made to the marks, and written as this returns.
    fn with(&self, change: impl FnOnce(&mut Marks)) {
        change(&mut self.held());
        self.write();
    }

    /// Writes the file where it may say less than the marks as this is called. **One that cannot be written
    /// is emptied**, which the next start cannot read, and all of now count as marked: what is marked here
    /// may not be there.
    fn write(&self) {
        let _one_at_a_time = self.writing.lock().unwrap_or_else(PoisonError::into_inner);
        let (dir, file, changed) = {
            let marks = self.held();
            let is_behind = marks.changed != marks.written;
            let Some(dir) = marks.dir.clone().filter(|_| is_behind) else {
                return;
            };
            (dir, marks.to_write(), marks.changed)
        };
        if write(&dir, &file).is_ok() {
            self.held().written = changed;
            return;
        }
        self.held().some_are_missing();
        let emptied = crate::contain::create_no_link(&dir, &dir.join(FILE));
        let _ = emptied.and_then(|file| file.sync_all());
    }
}

static KEPT: LazyLock<Kept> = LazyLock::new(Kept::default);

fn marks() -> MutexGuard<'static, Marks> {
    KEPT.held()
}

/// **The app starts, and keeps the marks in `dir`**: before it opens a project. **What it read is written
/// again at once**, so a folder that takes no file is known before a chat is marked.
pub(super) fn starts(dir: Option<PathBuf>) {
    let read = Marks::starts(dir);
    KEPT.with(|marks| *marks = read);
}

/// Chat `id` begins in this process.
pub(super) fn begins(id: &str) {
    KEPT.with(|marks| marks.begins(id));
}

/// **Chat `id` was handed a value that is not masked**: marked from now on, and after a restart. Written
/// once this returns, or every chat there is now counts as marked.
pub fn handed_one_not_masked(id: &str) {
    KEPT.with(|marks| marks.adds(id.to_owned()));
}

/// [`handed_one_not_masked`], on the disk only once [`marks_are_written`] returns.
pub fn handed_one_unwritten(id: &str) {
    marks().adds(id.to_owned());
}

/// **Whether chat `id` was handed a value that is not masked is not known yet**: once that is written
/// ([`marks_are_written`]), an app that stops first starts with it marked. Whoever asks keeps it from a
/// phone until [`is_judged_unwritten`].
pub fn waits_unwritten(id: &str) {
    marks().waits(id);
}

/// **This process masks the value chat `id` was handed, and the next one of this app does not know it**: once
/// that is written ([`marks_are_written`]), the next start has it marked, and until then it is as any other.
pub fn marked_from_the_next_start_unwritten(id: &str) {
    marks().is_from_the_next(id);
}

/// Whether chat `id` is marked from the next start on ([`marked_from_the_next_start_unwritten`]).
pub fn is_marked_from_the_next_start(id: &str) -> bool {
    marks().from_the_next.contains(id)
}

/// How many chats are ([`is_marked_from_the_next_start`]).
pub fn are_marked_from_the_next_start() -> usize {
    marks().from_the_next.len()
}

/// Chat `id` waits no more, where that is written ([`marks_are_written`]): it was marked first where it is
/// to be.
pub fn is_judged_unwritten(id: &str) {
    marks().is_judged(id);
}

/// **Every mark made until now is on the disk as this returns**, or every chat there is counts as marked.
/// Called with no lock held that another thread waits for.
pub fn marks_are_written() {
    KEPT.write();
}

/// **Any chat there is now may have been handed a value that is not masked**: each counts as marked from
/// now on, and one that begins after does not.
pub fn some_marks_are_missing() {
    KEPT.with(Marks::some_are_missing);
}

/// **Whether chat `id` was handed a value that is not masked** ([`handed_one_not_masked`]), or may have
/// been, as its mark may be missing.
pub fn is_marked(id: &str) -> bool {
    marks().has(id)
}

/// Whether any chat is ([`is_marked`]).
pub fn any_is_marked() -> bool {
    marks().has_any()
}

/// **The app starts again** with what is in `dir`, for a test of what it then shows.
#[cfg(any(test, feature = "test-support"))]
pub fn starts_again_for_tests(dir: Option<PathBuf>) {
    starts(dir);
}

#[cfg(test)]
#[path = "marked_tests.rs"]
mod tests;
