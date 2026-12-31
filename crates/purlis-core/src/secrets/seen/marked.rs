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
//! **It also keeps which chats each list of what a chat told has reached**, by ids: those that read it, and
//! those given words of one it had reached ([`Marks::gives`]). As a list is let go of, those chats alone are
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

/// The most chats kept as reached by one list. Past it they are not all known.
const A_LIST_REACHES: usize = 1024;

/// The most kept as reached by all lists together. Past it those of the one that reached the most are not
/// all known.
const MOST_REACHED: usize = 8192;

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
    /// The chats each list of what a chat told has reached, by the list's own id. **One that is kept and is
    /// not here has reached some that are not known.**
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    reached: BTreeMap<String, BTreeSet<String>>,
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

    /// Chat `reader` read what list `list` holds, which `is_new` or was there. With no id, those it reached
    /// are not all known.
    fn is_told(&mut self, list: &str, reader: Option<&str>, is_new: bool) {
        let Some(reader) = reader else {
            self.is_not_known(list);
            return;
        };
        if is_new {
            self.file.reached.insert(list.to_owned(), BTreeSet::new());
        }
        self.reaches(list, [reader.to_owned()]);
        self.keeps_within_the_most();
    }

    /// Which chats list `list` reached is not all known, for as long as it is kept.
    fn is_not_known(&mut self, list: &str) {
        let was_there = self.file.reached.remove(list).is_some();
        self.changes(was_there);
    }

    /// List `list` reached `chats` too. Nothing where those it reached are not all known.
    fn reaches(&mut self, list: &str, chats: impl IntoIterator<Item = String>) {
        let Some(reached) = self.file.reached.get_mut(list) else {
            return;
        };
        let before = reached.len();
        reached.extend(chats);
        let now = reached.len();
        self.changes(now != before);
        if now > A_LIST_REACHES {
            self.is_not_known(list);
        }
    }

    fn keeps_within_the_most(&mut self) {
        while self.file.reached.values().map(BTreeSet::len).sum::<usize>() > MOST_REACHED {
            let every = self.file.reached.iter();
            let the_most = every.max_by_key(|(_, reached)| reached.len());
            let Some(list) = the_most.map(|(list, _)| list.clone()) else {
                return;
            };
            self.is_not_known(&list);
        }
    }

    /// Whether one of `from`, a chat and those it goes on from, is marked; and where those are not all known,
    /// whether any chat is.
    fn is_one_marked(&self, from: &[String], is_whole: bool) -> bool {
        from.iter().any(|one| self.has(one)) || (!is_whole && self.has_any())
    }

    /// Each list that reached one of `from` and not `to`: every one that did not reach `to`, where `from` are
    /// not all known.
    fn to_reach<'a>(
        &'a self,
        from: &'a [String],
        is_whole: bool,
        to: &'a str,
    ) -> impl Iterator<Item = &'a String> {
        let has_one = move |reached: &BTreeSet<String>| {
            !is_whole || from.iter().any(|one| reached.contains(one))
        };
        self.file
            .reached
            .iter()
            .filter(move |(_, reached)| has_one(reached) && !reached.contains(to))
            .map(|(list, _)| list)
    }

    /// Whether [`Self::gives`] would change anything.
    fn would_give(&self, from: &[String], is_whole: bool, to: &str) -> bool {
        if self.is_one_marked(from, is_whole) {
            return !self.has(to);
        }
        self.to_reach(from, is_whole, to).next().is_some()
    }

    /// **Words of `from`, a chat and those it goes on from, are given to chat `to`**: each list that reached one
    /// of them has reached that one too. Nothing changes where none did, or that is kept already.
    ///
    /// True where one of `from` is marked by now, as a list that reached it may have been let go of since that
    /// was asked: then so is `to`.
    fn gives(&mut self, from: &[String], is_whole: bool, to: &str) -> bool {
        if self.is_one_marked(from, is_whole) {
            self.adds(to.to_owned());
            return true;
        }
        let lists: Vec<String> = self.to_reach(from, is_whole, to).cloned().collect();
        for list in &lists {
            self.reaches(list, [to.to_owned()]);
        }
        self.keeps_within_the_most();
        false
    }

    /// **Each list of `gone` is about to be let go of**, and each of `merged` is kept as the other one from now
    /// on: every chat one of `gone` reached is marked. How many of them reached some that are not known.
    fn lets_go(&mut self, merged: &[(String, String)], gone: &[String]) -> u64 {
        for (list, into) in merged {
            if let Some(reached) = self.file.reached.remove(list) {
                self.changes(true);
                self.reaches(into, reached);
            } else {
                self.is_not_known(into);
            }
        }
        let mut not_known = 0;
        for list in gone {
            if let Some(reached) = self.file.reached.remove(list) {
                self.changes(true);
                reached.into_iter().for_each(|id| self.adds(id));
            } else {
                not_known += 1;
            }
        }
        self.keeps_within_the_most();
        not_known
    }

    /// No list is kept but those of `lists`.
    fn keeps_only(&mut self, lists: &BTreeSet<String>) {
        let before = self.file.reached.len();
        self.file.reached.retain(|list, _| lists.contains(list));
        self.changes(before != self.file.reached.len());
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
///
/// **One process writes the file: the app**, of which one runs at a time on a machine. Each of its windows and
/// projects changes these marks, under their one lock, and the file is written whole from them, so no writer
/// brings back what another changed. A project's home and the command line keep none of it. **What marks a
/// list's chats takes the list off the file too, in one write**: a stop leaves both or neither.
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
        {
            let mut marks = self.held();
            // Nothing more is said of any list: which chats it reached is not known now.
            marks.file.reached.clear();
            marks.some_are_missing();
        }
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

/// **Words of `from`, a chat and those it goes on from, are given to chat `to`**, by their ids: kept where
/// one of them may repeat a value a chat told ([`Marks::gives`]), and on the disk only once
/// [`marks_are_written`] returns. True where `to` is marked by it.
pub fn gives_words_unwritten(from: &[String], is_whole: bool, to: &str) -> bool {
    marks().gives(from, is_whole, to)
}

/// Whether [`gives_words_unwritten`] would change anything: words that may yet be given to none have `to`
/// wait until then ([`waits_unwritten`]).
pub fn would_give_words(from: &[String], is_whole: bool, to: &str) -> bool {
    marks().would_give(from, is_whole, to)
}

/// Whether it is known of any list of what a chat told which chats it reached: only then is it to be kept
/// whose words are given to which.
pub fn a_list_may_reach_more() -> bool {
    !marks().file.reached.is_empty()
}

/// Chat `reader` read what list `list` holds, which `is_new` or was there ([`Marks::is_told`]). The disk has it
/// as this returns.
pub(super) fn is_told(list: &str, reader: Option<&str>, is_new: bool) {
    KEPT.with(|marks| marks.is_told(list, reader, is_new));
}

/// The lists of `gone` are let go of, and each of `merged` is kept as another ([`Marks::lets_go`]): how many
/// of `gone` reached some chats that are not known. The disk has it as this returns, which is before they
/// are gone.
pub(super) fn lets_go(merged: &[(String, String)], gone: &[String]) -> u64 {
    KEPT.with(|marks| marks.lets_go(merged, gone))
}

/// No list is kept but those of `lists`.
pub(super) fn keeps_only(lists: &BTreeSet<String>) {
    KEPT.with(|marks| marks.keeps_only(lists));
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
