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
//!
//! **It also keeps which chat's words went to which**, by ids, from a chat that a kept value is of, or
//! that may repeat one by such words ([`Marks::gives`]). As a value is let go of, those chats alone are
//! marked ([`Marks::lets_go`]). An ordinary chat's words write nothing.

use std::collections::{BTreeMap, BTreeSet};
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

/// The most kept of which chat's words went to which. Past it some go, and they are not all known.
const MOST_GIVEN: usize = 8192;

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
    /// Each chat whose words went to others, and those others, by their ids.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    given: BTreeMap<String, BTreeSet<String>>,
    /// Whether [`Self::given`] says all there is to know: not where the app that wrote this kept none.
    #[serde(default)]
    all_given: bool,
}

impl File {
    /// `from`, and each chat their words went to, by itself or by another they went to.
    fn reached_from<'a>(&'a self, from: impl IntoIterator<Item = &'a String>) -> BTreeSet<&'a str> {
        let mut reached = BTreeSet::new();
        let mut next: Vec<&str> = from.into_iter().map(String::as_str).collect();
        while let Some(one) = next.pop() {
            if reached.insert(one) {
                next.extend(
                    self.given
                        .get(one)
                        .into_iter()
                        .flatten()
                        .map(String::as_str),
                );
            }
        }
        reached
    }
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
            Ok(None) => marks.file.all_given = true,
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

    /// **Words of `from`, a chat and those it goes on from, are about to be given to chat `to`**: kept where
    /// one of them may repeat a kept value. Each such value is `of` the chats that read it, or it is not
    /// known yet which there are. Nothing changes where none may, or it is kept already. Where `to` is not
    /// known, or `from` is not known whole, what is kept is not all there is.
    ///
    /// True where one of `from` is marked by now, as a value of theirs may have been let go of since that
    /// was asked: then so is `to`.
    fn gives(
        &mut self,
        from: &[String],
        is_whole: bool,
        to: Option<&str>,
        of: Option<&BTreeSet<String>>,
    ) -> bool {
        if from.iter().any(|one| self.has(one)) || (!is_whole && self.has_any()) {
            if let Some(to) = to {
                self.adds(to.to_owned());
            }
            return true;
        }
        let may_repeat = of.is_none_or(|of| {
            let reached = self.file.reached_from(of);
            !of.is_empty() && (!is_whole || from.iter().any(|one| reached.contains(one.as_str())))
        });
        if !may_repeat {
            return false;
        }
        let Some(to) = to.filter(|_| is_whole) else {
            self.not_all_are_given();
            return false;
        };
        for one in from.iter().filter(|one| *one != to) {
            let given = self.file.given.entry(one.clone()).or_default();
            let is_new = given.insert(to.to_owned());
            self.changes(is_new);
        }
        while self.file.given.values().map(BTreeSet::len).sum::<usize>() > MOST_GIVEN {
            self.file.given.pop_first();
            self.not_all_are_given();
        }
        false
    }

    /// Words went to a chat, or from one, and it is not kept which.
    fn not_all_are_given(&mut self) {
        let was = std::mem::take(&mut self.file.all_given);
        self.changes(was);
    }

    /// **A value that is `of` these chats is about to be let go of, and `kept` are the chats of those that
    /// stay**: each of these, and each chat their words went to, is marked from now on. False where it is
    /// not known which those are. What leads on from nothing that is kept says nothing more, and goes; none
    /// does where it is not known yet what is kept.
    fn lets_go(&mut self, of: &BTreeSet<String>, kept: Option<&BTreeSet<String>>) -> bool {
        let is_known = !of.is_empty() && self.file.all_given;
        let owned = |reached: BTreeSet<&str>| -> BTreeSet<String> {
            reached.into_iter().map(str::to_owned).collect()
        };
        for id in owned(self.file.reached_from(of)) {
            self.adds(id);
        }
        if let Some(kept) = kept {
            let stays = owned(self.file.reached_from(kept));
            let before = (self.file.given.len(), self.file.all_given);
            self.file.given.retain(|from, _| stays.contains(from));
            // Of no value is there anything to know then.
            self.file.all_given |= kept.is_empty();
            self.changes(before != (self.file.given.len(), self.file.all_given));
        }
        is_known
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
    fn with<T>(&self, change: impl FnOnce(&mut Marks) -> T) -> T {
        let answer = change(&mut self.held());
        self.write();
        answer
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

/// **Words of `from`, a chat and those it goes on from, are about to be given to chat `to`**, by their
/// ids: kept where one of them may repeat a kept value ([`Marks::gives`]), and on the disk only once
/// [`marks_are_written`] returns, which is before the words are there to be read. True where `to` is to be
/// marked, and is by its id.
pub fn gives_words_unwritten(from: &[String], is_whole: bool, to: Option<&str>) -> bool {
    // Asked first, as nothing else is held while the marks are. One that is let go of meanwhile marks
    // `from`, which is asked after that.
    let of = super::readers();
    marks().gives(from, is_whole, to, of.as_ref())
}

/// What the chats of `of` told is let go of, and that of `kept` stays ([`Marks::lets_go`]). False where it
/// is not known which chats may repeat it. The disk has it as this returns, which is before it is gone.
pub(super) fn lets_go(of: &BTreeSet<String>, kept: Option<&BTreeSet<String>>) -> bool {
    KEPT.with(|marks| marks.lets_go(of, kept))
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
