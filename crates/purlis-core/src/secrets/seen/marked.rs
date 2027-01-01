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
//! marked ([`Marks::lets_go`]). An ordinary chat's words write nothing. **Where one of a list that goes is not
//! known, every chat there is counts as marked**, once for all such lists: whoever read one was there then.
//!
//! **A mark goes with its chat's record** ([`have_no_record`]), as nothing brings that chat back.
//!
//! **It keeps the projects of which one read a value that no chat here is known to have read**
//! ([`refused_in`]), by their keys: such a project's home is given nothing of what this app masks.
//!
//! **What may be missing is so until the person says otherwise** ([`the_person_goes_on`]), and nothing else
//! ends it. The chats marked by their own ids stay marked.

use std::collections::BTreeSet;
use std::io::{self, Read as _};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

/// The file's name in the folder.
pub(super) const FILE: &str = "marked-chats";

/// The version of the file.
const V: u32 = 1;

/// The version of one with a [`File::refused_in`]: an app that does not know that field reads the file as
/// another version's, so it takes every mark as missing and never writes the field away.
const V_REFUSED_IN: u32 = 2;

/// What the name of the file's folder ends with in that of the file beside it, which says that marks are
/// missing where the file could be neither written nor emptied.
const LOST: &str = "-lost";

/// That file's name, beside the folder the app remembers in ([`super::DIR`]).
pub(crate) const LOST_BESIDE: &str = "remembered-lost";

/// What the one process that writes the file holds, in the file's folder.
const LOCK: &str = "marked-chats.lock";

/// How long a start waits for the one before it to let go of [`LOCK`].
const LET_GO_WITHIN: Duration = Duration::from_secs(2);

/// How often a file that is there and cannot be read is read, before it is taken as unreadable.
const READ_AT_MOST: usize = 3;

/// Every project, in [`File::refused_in`]: which ones they were is not known.
const EVERY: &str = "*";

/// The most times kept that the person went on ([`File::gone_on`]).
const MOST_GONE_ON: usize = 16;

/// The most chats marked, and the most kept as begun since marks were missing. Past the first the
/// oldest mark goes, and every chat from before counts as marked instead.
const MOST: usize = 4096;

/// The most ids kept of the chats that lists reached. Past it lists that reached mostly the same chats are
/// taken as having reached the same ones, and where none did, those of the one that reached the most are
/// marked now.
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
    /// Whether some chat was marked that no id here names any more, or never did: one of which it cannot be
    /// told who it is, or what it goes on from, counts as marked where any is.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    others: bool,
    /// The chats that each list of what a chat told has reached. **Of one that is kept and is not here, none is
    /// known.**
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    reached: Vec<Reached>,
    /// The projects of which a chat read a value that was not taken, by their keys, or [`EVERY`].
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    refused_in: BTreeSet<String>,
    /// Each time the person went on though marks may be missing, the last [`MOST_GONE_ON`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    gone_on: Vec<GoneOn>,
}

/// **The person's word that phones are shown what may hold a value from before**: when, and who.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoneOn {
    /// In milliseconds since 1970.
    pub at: u64,
    /// The person's name on this computer, where it says one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
}

/// **What this app does not know, until the person goes on** ([`the_person_goes_on`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InDoubt {
    /// Which it is of those since this app started: a press for an earlier one ends nothing.
    pub number: u64,
    /// Any chat from before may have been handed a value that is not masked.
    pub chats: bool,
    /// The projects whose homes are given nothing, by their keys.
    pub projects: BTreeSet<String>,
    /// So is every project's.
    pub every_project: bool,
    /// Another app writes the file, so this one keeps nothing, and going on changes nothing.
    pub is_another_s: bool,
}

/// The chats that some lists reached. Each of the lists counts as having reached all of them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Reached {
    /// The lists, by their own ids.
    lists: BTreeSet<String>,
    /// Those of them that reached some chat more, which is not known.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    in_doubt: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    chats: BTreeSet<String>,
    /// Whether they reached some chat more that no record names any more ([`Marks::have_no_record`]): one that
    /// goes on from it can't be told what it goes on from.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    others: bool,
}

/// What was known of a list that is there no more. Of one nothing was known of, this is not all.
#[derive(Debug, Default)]
struct TakenOff {
    chats: BTreeSet<String>,
    /// Whether those are all it reached, but for the `others`.
    is_all: bool,
    /// As [`Reached::others`].
    others: bool,
}

impl Reached {
    fn of(list: &str) -> Self {
        Self {
            lists: BTreeSet::from([list.to_owned()]),
            ..Self::default()
        }
    }

    /// What `other` has is here too.
    fn takes(&mut self, other: Self) {
        self.lists.extend(other.lists);
        self.in_doubt.extend(other.in_doubt);
        self.chats.extend(other.chats);
        self.others |= other.others;
    }
}

/// When a list is let go of: the first of these goes first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Goes {
    /// No chat it reached is open.
    First,
    /// A chat it reached is open, and would be marked by it.
    AfterThose,
    /// Not every chat it reached is known, so every chat there is would be marked by it.
    Last,
}

/// What this process knows of the marks.
#[derive(Debug, Default)]
struct Marks {
    /// The folder of the file; none where this process keeps none.
    dir: Option<PathBuf>,
    file: File,
    /// The chats marked from the next start on, which are written among the waiting.
    from_the_next: BTreeSet<String>,
    /// The chats open now.
    open: BTreeSet<String>,
    /// Whether this is the app, which alone keeps them. Another process says nothing of any chat by them.
    is_the_apps: bool,
    /// How many times the file changed here, and how many of those the disk has.
    changed: u64,
    written: u64,
    /// How many times more became unknown here ([`InDoubt::number`]).
    in_doubt: u64,
    /// Another process writes the file.
    is_another_s: bool,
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
            open: BTreeSet::new(),
            is_the_apps: true,
            changed: 1,
            written: 0,
            in_doubt: 0,
            is_another_s: false,
        };
        match read {
            Ok(Some(file)) => marks.file = file,
            Ok(None) => {}
            Err(_) => marks.all_are_missing(),
        }
        if marks.dir.as_deref().is_some_and(is_lost) {
            marks.all_are_missing();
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

    /// Every chat there is now counts as marked. So whichever chats a list had reached are, known or not, and
    /// it has reached none beside them.
    fn some_are_missing(&mut self) {
        self.in_doubt += 1;
        self.file.some_missing = true;
        self.file.begun_since.clear();
        let every = std::mem::take(&mut self.file.reached);
        let lists: BTreeSet<String> = every.into_iter().flat_map(|one| one.lists).collect();
        if !lists.is_empty() {
            self.file.reached.push(Reached {
                lists,
                ..Reached::default()
            });
        }
        self.changes(true);
    }

    /// So of the chats, and of the projects whose homes are given nothing: which they were is not known.
    fn all_are_missing(&mut self) {
        self.some_are_missing();
        self.is_refused_in(EVERY);
    }

    /// A chat of project `project` read a value that was not taken.
    fn is_refused_in(&mut self, project: &str) {
        let refused = &mut self.file.refused_in;
        let project = if refused.len() < MOST { project } else { EVERY };
        let is_new = !refused.contains(EVERY) && refused.insert(project.to_owned());
        // Counted also where the file says so already: a press for what was shown before it ends nothing.
        self.in_doubt += 1;
        self.changes(is_new);
    }

    /// What is not known, where something is not.
    fn what_is_in_doubt(&self) -> Option<InDoubt> {
        let every_project = self.file.refused_in.contains(EVERY);
        let is_so = self.file.some_missing || !self.file.refused_in.is_empty() || self.is_another_s;
        is_so.then(|| InDoubt {
            number: self.in_doubt,
            chats: self.file.some_missing,
            projects: self
                .file
                .refused_in
                .iter()
                .filter(|one| *one != EVERY)
                .cloned()
                .collect(),
            every_project,
            is_another_s: self.is_another_s,
        })
    }

    /// Whether `number` is the [`InDoubt`] of now.
    fn is_in_doubt_by(&self, number: u64) -> bool {
        self.what_is_in_doubt()
            .is_some_and(|one| one.number == number)
    }

    /// That the person goes on is to be written, with all still in doubt ([`Self::goes_on`]).
    fn is_to_go_on(&mut self, by: &GoneOn) {
        self.file.gone_on.push(by.clone());
        self.changes(true);
    }

    /// The person did not go on after all: what [`Self::is_to_go_on`] kept of it goes.
    fn has_not_gone_on(&mut self, by: &GoneOn) {
        if let Some(at) = self.file.gone_on.iter().rposition(|one| one == by) {
            self.file.gone_on.remove(at);
            self.changes(true);
        }
    }

    /// The person goes on from what is in doubt now, where that `is_of_marks`, and not of what a project's home
    /// alone said. Each chat marked by its own id stays so.
    ///
    /// **Of a list that was there while every chat counted as marked, those it had reached are not known**
    /// ([`Self::some_are_missing`]): let go of after this, it has every chat count as marked again.
    fn goes_on(&mut self, is_of_marks: bool) {
        if is_of_marks {
            if self.file.some_missing {
                for one in &mut self.file.reached {
                    one.in_doubt.extend(one.lists.iter().cloned());
                }
            }
            self.file.some_missing = false;
            self.file.begun_since.clear();
            self.file.refused_in.clear();
        }
        let over = self.file.gone_on.len().saturating_sub(MOST_GONE_ON);
        self.file.gone_on.drain(..over);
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

    /// Those that list `list` reached: made where there are none, and then `in_doubt` or not.
    fn of_list(&mut self, list: &str, in_doubt: bool) -> &mut Reached {
        let every = &mut self.file.reached;
        let at = every.iter().position(|one| one.lists.contains(list));
        let at = at.unwrap_or_else(|| {
            let mut one = Reached::of(list);
            if in_doubt {
                one.in_doubt.insert(list.to_owned());
            }
            every.push(one);
            self.changed += 1;
            every.len() - 1
        });
        &mut every[at]
    }

    /// Chat `reader` read what list `list` holds, which `is_new` or was there. With no id, those it reached
    /// are not all known.
    fn is_told(&mut self, list: &str, reader: Option<&str>, is_new: bool) {
        let of_it = self.of_list(list, !is_new);
        let is_more = match reader {
            Some(reader) => of_it.chats.insert(reader.to_owned()),
            None => of_it.in_doubt.insert(list.to_owned()),
        };
        self.changes(is_more);
        self.keeps_within_the_most();
    }

    /// List `list` is there no more: what was known of it.
    fn takes_off(&mut self, list: &str) -> TakenOff {
        let every = &mut self.file.reached;
        let Some(at) = every.iter().position(|one| one.lists.contains(list)) else {
            return TakenOff::default();
        };
        let one = &mut every[at];
        one.lists.remove(list);
        let is_all = !one.in_doubt.remove(list);
        let others = one.others;
        let chats = if one.lists.is_empty() {
            every.swap_remove(at).chats
        } else {
            one.chats.clone()
        };
        self.changes(true);
        TakenOff {
            chats,
            is_all,
            others,
        }
    }

    /// List `list` is kept as list `into` from now on, which has reached what each did.
    fn is_kept_as(&mut self, list: &str, into: &str) {
        let was = self.takes_off(list);
        let one = self.of_list(into, true);
        one.chats.extend(was.chats);
        one.others |= was.others;
        if !was.is_all {
            one.in_doubt.insert(into.to_owned());
        }
        self.changes(true);
        self.keeps_within_the_most();
    }

    /// Each of `lists` is about to be let go of, or is not there: the chats each reached are marked. Where some
    /// of those are not known, so is every chat there is.
    fn marks_those_of(&mut self, lists: impl IntoIterator<Item = String>) {
        let mut in_doubt = false;
        for list in lists {
            let was = self.takes_off(&list);
            was.chats.into_iter().for_each(|id| self.adds(id));
            // One of them would be marked now, had it a record.
            self.file.others |= was.others;
            in_doubt |= !was.is_all;
        }
        if in_doubt && self.is_the_apps {
            self.some_are_missing();
        }
    }

    fn keeps_within_the_most(&mut self) {
        let many = |every: &[Reached]| every.iter().map(|one| one.chats.len()).sum::<usize>();
        while many(&self.file.reached) > MOST_REACHED {
            if !self.joins_the_two_most_alike() {
                let most = self
                    .file
                    .reached
                    .iter_mut()
                    .max_by_key(|one| one.chats.len());
                let marked = most.map(|one| std::mem::take(&mut one.chats));
                marked.into_iter().flatten().for_each(|id| self.adds(id));
            }
            self.changes(true);
        }
    }

    /// The two of [`File::reached`] that have the most chats in common are one from now on: false where no two
    /// have any.
    fn joins_the_two_most_alike(&mut self) -> bool {
        let every = &self.file.reached;
        let mut most = (0, 0, 0);
        for (at, one) in every.iter().enumerate() {
            for (after, other) in every.iter().enumerate().skip(at + 1) {
                let (few, many) = if one.chats.len() < other.chats.len() {
                    (one, other)
                } else {
                    (other, one)
                };
                if few.chats.len() > most.0 {
                    let both = few.chats.iter().filter(|id| many.chats.contains(*id));
                    most = most.max((both.count(), at, after));
                }
            }
        }
        let (in_common, at, after) = most;
        if in_common == 0 {
            return false;
        }
        let other = self.file.reached.swap_remove(after);
        self.file.reached[at].takes(other);
        true
    }

    /// When list `list` is let go of, among the others.
    fn goes(&self, list: &str) -> Goes {
        let mut every = self.file.reached.iter();
        match every.find(|one| one.lists.contains(list)) {
            Some(one) if one.in_doubt.contains(list) => Goes::Last,
            None => Goes::Last,
            Some(one) if one.chats.iter().any(|id| self.open.contains(id)) => Goes::AfterThose,
            Some(_) => Goes::First,
        }
    }

    /// Nothing brings chats `gone` back: nothing is kept of them, but that some were marked, and that some list
    /// reached one. One open now stays.
    fn have_no_record(&mut self, gone: &BTreeSet<String>) {
        let goes = |id: &String| gone.contains(id) && !self.open.contains(id);
        let before = self.file.chats.len();
        self.file.chats.retain(|id| !goes(id));
        let mut is_new = before != self.file.chats.len();
        self.file.others |= is_new;
        for one in &mut self.file.reached {
            let before = one.chats.len();
            one.chats.retain(|id| !goes(id));
            let is_one = before != one.chats.len();
            one.others |= is_one;
            is_new |= is_one;
        }
        self.changes(is_new);
    }

    /// A chat is marked of which no id is known.
    fn one_has_no_id(&mut self) {
        let is_new = !std::mem::replace(&mut self.file.others, true);
        self.changes(is_new);
    }

    /// Whether one of `from`, a chat and those it goes on from, is marked; and where those are not all known,
    /// whether any chat is.
    fn is_one_marked(&self, from: &[String], is_whole: bool) -> bool {
        from.iter().any(|one| self.has(one)) || (!is_whole && self.has_any())
    }

    /// Whether words of `from` give `to` what `one` reached: where it reached one of them and not that one. Every
    /// list may have, where `from` are not all known.
    fn is_given(one: &Reached, from: &[String], is_whole: bool, to: &str) -> bool {
        let has_one = !is_whole || from.iter().any(|id| one.chats.contains(id));
        has_one && !one.chats.contains(to)
    }

    /// Whether [`Self::gives`] would change anything.
    fn would_give(&self, from: &[String], is_whole: bool, to: &str) -> bool {
        if self.is_one_marked(from, is_whole) {
            return !self.has(to);
        }
        let mut every = self.file.reached.iter();
        every.any(|one| Self::is_given(one, from, is_whole, to))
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
        let mut is_new = false;
        for one in &mut self.file.reached {
            if Self::is_given(one, from, is_whole, to) {
                is_new |= one.chats.insert(to.to_owned());
            }
        }
        self.changes(is_new);
        self.keeps_within_the_most();
        false
    }

    /// **Each list of `gone` is about to be let go of**, and each of `merged` is kept as the other one from now
    /// on, in turn: every chat one of `gone` reached is marked ([`Self::marks_those_of`]).
    fn lets_go(&mut self, merged: &[(String, String)], gone: &[String]) {
        for (list, into) in merged {
            self.is_kept_as(list, into);
        }
        self.marks_those_of(gone.iter().cloned());
    }

    /// The lists there are, are `lists`. What another held is let go of, so the chats it reached are marked. Of
    /// one that nothing was known of, as an older app wrote it, no chat is known.
    fn keeps_only(&mut self, lists: &BTreeSet<String>) {
        let known = self.file.reached.iter().flat_map(|one| &one.lists);
        let gone: Vec<String> = known
            .filter(|list| !lists.contains(*list))
            .cloned()
            .collect();
        self.marks_those_of(gone);
        for list in lists {
            self.of_list(list, true);
        }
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

    /// Whether chat `id` is marked by its own id.
    fn has_by_id(&self, id: &str) -> bool {
        self.file.chats.contains(id)
    }

    fn has(&self, id: &str) -> bool {
        self.has_by_id(id) || (self.file.some_missing && !self.file.begun_since.contains(id))
    }

    fn has_any(&self) -> bool {
        self.file.some_missing || self.has_any_by_id()
    }

    /// Whether any chat is marked by its own id, or was and is let go of.
    fn has_any_by_id(&self) -> bool {
        self.file.others || !self.file.chats.is_empty()
    }
}

/// The file in `dir`, as [`read_once`] reads it: again where it could not be, as that may have been for a
/// moment only.
fn read(dir: &Path) -> io::Result<Option<File>> {
    let mut read = read_once(dir);
    for _ in 1..READ_AT_MOST {
        if read.is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
        read = read_once(dir);
    }
    read
}

/// The file in `dir`: none where there is none, and an error where it is no file of a version known here, or
/// a link stands in its place.
fn read_once(dir: &Path) -> io::Result<Option<File>> {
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
    if ![V, V_REFUSED_IN].contains(&file.v) {
        return Err(io::Error::other("the file is of another version"));
    }
    Ok(Some(file))
}

/// `file` in `dir`, written as this returns, and synced where the platform can ([`sync_folder`]).
fn write(dir: &Path, file: &File) -> io::Result<()> {
    let v = if file.refused_in.is_empty() {
        V
    } else {
        V_REFUSED_IN
    };
    let text = serde_json::to_vec(&File { v, ..file.clone() }).map_err(io::Error::other)?;
    let is_new = !dir.is_dir();
    crate::rewrite::create_dir_all(dir)?;
    crate::rewrite::replace(dir, &dir.join(FILE), &text, crate::rewrite::Mode::Private)?;
    sync_folder(dir)?;
    match dir.parent() {
        Some(parent) if is_new => sync_folder(parent),
        _ => Ok(()),
    }
}

/// Where [`LOST`] is, for the file in `dir`.
fn lost_in(dir: &Path) -> PathBuf {
    let mut name = dir.file_name().unwrap_or_default().to_os_string();
    name.push(LOST);
    dir.with_file_name(name)
}

/// Whether a write failed that nothing in `dir` tells of. One that cannot be looked for may have.
fn is_lost(dir: &Path) -> bool {
    let found = std::fs::symlink_metadata(lost_in(dir));
    !found.is_err_and(|why| {
        // No folder above it: nothing was ever kept there.
        matches!(why.kind(), io::ErrorKind::NotFound)
    })
}

/// This process alone writes the file in `dir` for as long as what this answers is held: none where another
/// does. Where the disk cannot say, none is known to.
fn the_one_writer(dir: &Path) -> Result<Option<std::fs::File>, ()> {
    let made = crate::rewrite::create_dir_all(dir)
        .and_then(|()| crate::contain::create_no_link(dir, &dir.join(LOCK)));
    let Ok(lock) = made else {
        return Ok(None);
    };
    let by = Instant::now() + LET_GO_WITHIN;
    loop {
        match lock.try_lock() {
            Ok(()) => return Ok(Some(lock)),
            Err(std::fs::TryLockError::Error(_)) => return Ok(None),
            Err(std::fs::TryLockError::WouldBlock) if Instant::now() >= by => return Err(()),
            Err(std::fs::TryLockError::WouldBlock) => {
                std::thread::sleep(Duration::from_millis(50));
            }
        }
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
/// brings back what another changed. A project's home and the command line keep none of it. **An app that finds
/// another at it** ([`the_one_writer`]), as one of another name that shares the folder may be, writes nothing and
/// takes every mark as missing for as long as it runs. **What marks a
/// list's chats takes the list off the file too, in one write**: a stop leaves both or neither.
#[derive(Debug, Default)]
struct Kept {
    marks: Mutex<Marks>,
    /// Held as the file is written: by one at a time, and with the marks not held.
    writing: Mutex<()>,
    /// What says that no other process writes it ([`the_one_writer`]).
    lock: Mutex<Option<std::fs::File>>,
}

impl Kept {
    fn held(&self) -> MutexGuard<'_, Marks> {
        self.marks.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The app starts with what is in `dir`, and keeps it there where no other process does.
    fn starts(&self, dir: Option<PathBuf>) {
        let mut lock = self.lock.lock().unwrap_or_else(PoisonError::into_inner);
        // Let go of first: a test starts again in the same folder.
        *lock = None;
        let is_another_s = match dir.as_deref().map(the_one_writer) {
            Some(Ok(held)) => {
                *lock = held;
                false
            }
            Some(Err(())) => true,
            None => false,
        };
        drop(lock);
        let mut marks = Marks::starts(dir);
        if is_another_s {
            marks.dir = None;
            marks.is_another_s = true;
            marks.all_are_missing();
        }
        self.with(|held| *held = marks);
    }

    /// The person goes on from [`InDoubt`] `number`, or from what a project's home alone said where that is
    /// none ([`Marks::goes_on`]). **That they did is on the disk before anything is in doubt no more**, and where
    /// it can't be, or more became unknown meanwhile, all stays as it was.
    fn goes_on(&self, number: Option<u64>, by: &GoneOn) -> Result<(), NotGoneOn> {
        let is_another_one =
            |marks: &Marks| number.is_some_and(|number| !marks.is_in_doubt_by(number));
        let changed = {
            let mut marks = self.held();
            if marks.is_another_s {
                return Err(NotGoneOn::IsAnotherS);
            }
            if is_another_one(&marks) {
                return Err(NotGoneOn::IsAnotherOne);
            }
            if marks.dir.is_none() {
                return Err(NotGoneOn::NotWritten);
            }
            marks.is_to_go_on(by);
            marks.changed
        };
        self.write();
        let (ended, changed) = {
            let mut marks = self.held();
            let ended = if marks.written < changed {
                Err(NotGoneOn::NotWritten)
            } else if is_another_one(&marks) {
                Err(NotGoneOn::IsAnotherOne)
            } else {
                Ok(())
            };
            match ended {
                Ok(()) => marks.goes_on(number.is_some()),
                Err(_) => marks.has_not_gone_on(by),
            }
            (ended, marks.changed)
        };
        self.write();
        ended?;
        // One that could not be written has every mark missing again.
        let is_kept = self.held().written >= changed;
        is_kept.then_some(()).ok_or(NotGoneOn::NotWritten)
    }

    /// `change` made to the marks, and written as this returns.
    fn with<T>(&self, change: impl FnOnce(&mut Marks) -> T) -> T {
        let answer = change(&mut self.held());
        self.write();
        answer
    }

    /// Writes the file where it may say less than the marks as this is called. **One that cannot be written
    /// is emptied**, which the next start cannot read, and all of now count as marked: what is marked here
    /// may not be there. One that cannot be emptied either is told of beside its folder ([`LOST`]).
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
            // What it told of is in the file now.
            let _ = std::fs::remove_file(lost_in(&dir));
            return;
        }
        self.held().all_are_missing();
        let emptied = crate::contain::create_no_link(&dir, &dir.join(FILE))
            .and_then(|file| file.set_len(0).and_then(|()| file.sync_all()));
        if emptied.is_err()
            && let Some(above) = dir.parent()
        {
            let _ = crate::contain::create_no_link(above, &lost_in(&dir))
                .and_then(|file| file.sync_all())
                .and_then(|()| sync_folder(above));
        }
    }
}

static KEPT: LazyLock<Kept> = LazyLock::new(Kept::default);

fn marks() -> MutexGuard<'static, Marks> {
    KEPT.held()
}

/// **The app starts, and keeps the marks in `dir`**: before it opens a project. **What it read is written
/// again at once**, so a folder that takes no file is known before a chat is marked.
pub(super) fn starts(dir: Option<PathBuf>) {
    KEPT.starts(dir);
}

/// Why the person's going on ended nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotGoneOn {
    /// More became unknown since, or nothing is any more: what they were shown is not how it is.
    IsAnotherOne,
    /// Another app writes the file.
    IsAnotherS,
    /// It could not be written, so every mark counts as missing as before.
    NotWritten,
}

/// **What this app does not know until the person goes on**: none where it knows every mark.
pub fn in_doubt() -> Option<InDoubt> {
    marks().what_is_in_doubt()
}

/// **The person goes on from [`InDoubt`] `number`**, or, where that is none, from what a project's home said,
/// by their own press in this computer's window and by nothing else: chats from before are shown again, though
/// one may repeat a value that is not masked, and each home is given what this app masks. A chat marked by its
/// own id stays marked. On the disk before anything is shown by it ([`Kept::goes_on`]).
pub fn the_person_goes_on(number: Option<u64>, by: GoneOn) -> Result<(), NotGoneOn> {
    let gone_on = KEPT.goes_on(number, &by);
    super::kept::is_said_anew();
    gone_on
}

/// The key the project at `root` is kept by ([`refused_in`]).
pub fn key_of_project(root: &Path) -> String {
    crate::sandbox::Homes::project_key(root)
}

/// **A chat of the project with key `project` read a value that was not taken**, and which chat is not all that
/// there is to know of it: that project's home is given nothing until the person goes on. On the disk as this
/// returns.
pub fn refused_in(project: &str) {
    KEPT.with(|marks| marks.is_refused_in(project));
}

/// Whether [`refused_in`] was said of `project`, or may have been.
pub fn is_refused_in(project: &str) -> bool {
    let marks = marks();
    let refused = &marks.file.refused_in;
    refused.contains(project) || refused.contains(EVERY)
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

/// The lists of `gone` are let go of, and each of `merged` is kept as another ([`Marks::lets_go`]). The disk
/// has it as this returns, which is before they are gone.
pub(super) fn lets_go(merged: &[(String, String)], gone: &[String]) {
    KEPT.with(|marks| marks.lets_go(merged, gone));
}

/// The lists there are, are `lists` ([`Marks::keeps_only`]).
pub(super) fn keeps_only(lists: &BTreeSet<String>) {
    KEPT.with(|marks| marks.keeps_only(lists));
}

/// When list `list` is let go of, among the others.
pub(super) fn goes(list: &str) -> Goes {
    marks().goes(list)
}

/// Chat `id` is open from now on: a list that reached it is let go of after those that reached none that is.
pub fn is_open(id: &str) {
    marks().open.insert(id.to_owned());
}

/// Chat `id` is closed.
pub fn is_closed(id: &str) {
    marks().open.remove(id);
}

/// Whether anything is kept here of a chat, by its id.
pub fn names_any() -> bool {
    let marks = marks();
    !marks.file.chats.is_empty() || marks.file.reached.iter().any(|one| !one.chats.is_empty())
}

/// **Nothing brings the chats `gone` back**, as the last record of each is gone: their marks go too, but for
/// one that is open. One that goes on from such a chat can't be told what it goes on from, and counts as
/// marked where any chat was.
pub fn have_no_record(gone: &BTreeSet<String>) {
    // Before a mark goes: what was worked out of such a chat until then is out of date
    // ([`super::times_said`]).
    super::kept::is_said_anew();
    KEPT.with(|marks| marks.have_no_record(gone));
}

/// **A chat of which no id is known was handed a value that is not masked**: each chat that has none counts
/// as marked. On the disk only once [`marks_are_written`] returns.
pub fn handed_one_with_no_id_unwritten() {
    marks().one_has_no_id();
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

/// Whether chat `id` is marked by its own id, which no press of the person's ends ([`the_person_goes_on`]).
pub fn is_marked_by_its_id(id: &str) -> bool {
    marks().has_by_id(id)
}

/// Whether any chat is, or may be, as [`is_marked_by_its_id`] says.
pub fn any_is_marked_by_its_id() -> bool {
    marks().has_any_by_id()
}

/// **The app starts again** with what is in `dir`, for a test of what it then shows.
#[cfg(any(test, feature = "test-support"))]
pub fn starts_again_for_tests(dir: Option<PathBuf>) {
    starts(dir);
}

#[cfg(test)]
#[path = "marked_tests.rs"]
mod tests;
