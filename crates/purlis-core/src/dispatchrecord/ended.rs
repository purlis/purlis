// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The store's summary of the dispatches that have ended** (#5502, spec #5486):
//! `app/dispatches/ended.json`, one small file, so a caller that needs only the running tasks
//! reads the running records and this, not every record in full. The sidebar's task status
//! and each turn's roster are two such callers; a project that has run thousands of tasks
//! pays for the few still running.
//!
//! **It holds only what never changes once a dispatch has ended**, so it needs no keeping in
//! step with the records' later writes. A dispatch ends once and never runs again
//! ([`super::close`]), but for one that ended as its task reported blocked and goes on as that task
//! starts to wait on its request ([`goes_on`]), whose own file is read whatever the summary says.
//! What an entry says (its id, the chat that worked it, the chat that
//! asked for it, and whether that was never a chat, [`super::never_a_chat`]) is written before
//! or at its end and never after. Everything else, its report included, is read from the record itself where a
//! caller needs it ([`Ledger::latest_for`]). Nothing a chat wrote is in it: no brief, no
//! report, no talk.
//!
//! **Derived, and rebuilt by reading.** The record files stay the truth. A read lists the
//! store's file names (it does that to find the running records anyway), takes an entry's word
//! for each name the summary holds, reads every other record in full, and writes the summary
//! again where it found a dispatch ended that it did not hold or holds one that is gone. So a
//! summary deleted, torn or written by an older build costs one full read, and a record
//! collected by [`crate::retention`] leaves it at once ([`in_step`]). Two readers racing to
//! write it can each leave out what the other found; the next read finds it again.

use std::collections::HashMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::{ChatRef, Record};

/// The summary's file name in the store's folder: not a ULID, so never read as a record.
pub const SUMMARY_NAME: &str = "ended.json";

/// The folder that names each dispatch that had ended and goes on ([`goes_on`]).
pub const GOING_ON: &str = "going-on";

/// The summary's version: one of another is read as no summary, and rebuilt.
/// Version 2 added [`Entry::asker_id`]: one of version 1 is rebuilt once.
const SUMMARY_VERSION: u32 = 2;

/// One ended dispatch, as the summary keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Entry {
    id: String,
    /// The worker chat's number when the dispatch started.
    chat: u32,
    /// The worker chat's ULID, absent for a chat given none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    chat_id: Option<String>,
    /// The ULID of the chat that asked for it, absent for one given none: what a chat's list
    /// of its finished tasks is filtered by before a record is read ([`super::asked_by`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    asker_id: Option<String>,
    /// [`super::never_a_chat`]: a task that never started and was never a chat.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    never_a_chat: bool,
}

impl Entry {
    fn of(record: &Record) -> Self {
        Self {
            id: record.id.clone(),
            chat: record.worker.chat.chat,
            chat_id: record.worker.chat.id.clone(),
            asker_id: record.asker.chat.id.clone(),
            never_a_chat: super::never_a_chat(record),
        }
    }

    /// Whether this dispatch was worked by `chat`, as [`super::same_chat`] matches.
    fn worked_by(&self, chat: &ChatRef) -> bool {
        !self.never_a_chat
            && super::named(
                &ChatRef {
                    chat: self.chat,
                    id: self.chat_id.clone(),
                    ..ChatRef::default()
                },
                chat.id.as_deref(),
                Some(chat.chat),
            )
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct Summary {
    v: u32,
    /// Newest first, as the store lists them.
    ended: Vec<Entry>,
}

/// **The store as a caller that needs only the running tasks reads it** (#5502): the running
/// records in full, and the ended ones by the summary's entry. Newest first, as
/// [`super::list`] lists them.
#[derive(Debug, Default)]
pub struct Ledger {
    running: Vec<Record>,
    ended: Vec<Entry>,
    /// The ids of the files that are in neither: each did not read as a record, or could not be
    /// opened.
    unread: Vec<String>,
    /// Whether the store's folder could not be listed whole, so any file of it may be missing.
    partly_listed: bool,
}

/// [`Ledger`] of the project at `root`, writing the summary again where the store has moved
/// past it. A summary that cannot be written is no error: the next read tries again.
pub fn ledger(root: &Path) -> Ledger {
    let (ids, whole) = super::listed_ids(root);
    let mut kept = held(root);
    let going_on = going_on(root);
    let mut ledger = Ledger {
        partly_listed: !whole,
        ..Ledger::default()
    };
    let mut found = false;
    for id in &ids {
        let entry = kept.remove(id);
        let summarised = entry.is_some();
        if let Some(entry) = entry.filter(|_| !going_on.contains(id)) {
            ledger.ended.push(entry);
            continue;
        }
        let Some(record) = super::read(root, id) else {
            ledger.unread.push(id.clone());
            continue;
        };
        if record.running() {
            ledger.running.push(record);
        } else {
            ledger.ended.push(Entry::of(&record));
            found |= !summarised;
        }
    }
    // What is left in `kept` names a record that is no longer there.
    if found || !kept.is_empty() {
        let _ = write(root, &ledger.ended);
    }
    ledger
}

/// The running records of the project at `root`, newest first, as stored ([`ledger`]).
pub fn running(root: &Path) -> Vec<Record> {
    ledger(root).running
}

impl Ledger {
    /// The running records, newest first, as stored.
    pub fn running(&self) -> &[Record] {
        &self.running
    }

    /// **The ULIDs of every chat a dispatch here was worked by**, running or ended: what keeps a
    /// task's kept screen ([`crate::chatscreens::sweep`]).
    pub fn workers(&self) -> impl Iterator<Item = &str> {
        self.running
            .iter()
            .filter_map(|record| record.worker.chat.id.as_deref())
            .chain(
                self.ended
                    .iter()
                    .filter_map(|entry| entry.chat_id.as_deref()),
            )
    }

    /// The worker and the asking chat of every dispatch here, running or ended, both by ULID:
    /// one that names either chat by its number alone is left out.
    pub(super) fn links(&self) -> impl Iterator<Item = (&str, &str)> {
        let running = self.running.iter().map(|record| {
            (
                record.worker.chat.id.as_deref(),
                record.asker.chat.id.as_deref(),
            )
        });
        let ended = self
            .ended
            .iter()
            .map(|entry| (entry.chat_id.as_deref(), entry.asker_id.as_deref()));
        running
            .chain(ended)
            .filter_map(|(worker, asker)| worker.zip(asker))
    }

    /// The ids of the ended dispatches the chat of ULID `chat` worked, newest first.
    pub(super) fn ended_worked_by_id<'a>(&'a self, chat: &'a str) -> impl Iterator<Item = &'a str> {
        self.ended
            .iter()
            .filter(move |entry| entry.chat_id.as_deref() == Some(chat))
            .map(|entry| entry.id.as_str())
    }

    /// The ids of the files named as records that did not read as one.
    pub(super) fn unread(&self) -> &[String] {
        &self.unread
    }

    /// Whether the store's folder was listed whole.
    pub(super) fn listed_whole(&self) -> bool {
        !self.partly_listed
    }

    /// The ids of the dispatches that have ended, newest first.
    pub fn ended(&self) -> impl Iterator<Item = &str> {
        self.ended.iter().map(|entry| entry.id.as_str())
    }

    /// **The newest dispatch whose persona chat is `chat`, running or ended**, as
    /// [`super::latest_for`] answers: an ended one is read whole, and only that one.
    pub fn latest_for(&self, root: &Path, chat: &ChatRef) -> Option<Record> {
        let mut running = self
            .running
            .iter()
            .filter(|record| {
                !super::never_a_chat(record) && super::same_chat(&record.worker.chat, chat)
            })
            .peekable();
        let mut ended = self
            .ended
            .iter()
            .filter(|entry| entry.worked_by(chat))
            .peekable();
        loop {
            // Both are newest first, and an id sorts by the time it was minted.
            let newer_runs = match (running.peek(), ended.peek()) {
                (None, None) => return None,
                (Some(record), Some(entry)) => record.id > entry.id,
                (some, _) => some.is_some(),
            };
            if newer_runs {
                return running.next().cloned();
            }
            let entry = ended.next()?;
            // One whose file no longer reads is passed over, as [`super::list`] passes it.
            if let Some(record) = super::read(root, &entry.id) {
                return Some(record);
            }
        }
    }
}

impl Ledger {
    /// [`super::worked_by`], from this one reading of the store: the running records it holds
    /// that `chat` worked, and the ended ones whose entry says so, each read. Newest first.
    pub fn worked_by(&self, root: &Path, chat: &ChatRef) -> Vec<Record> {
        let running = self.running.iter().filter(|record| {
            !super::never_a_chat(record) && super::same_chat(&record.worker.chat, chat)
        });
        let ended = self
            .ended
            .iter()
            .filter(|entry| entry.worked_by(chat))
            .filter_map(|entry| super::read(root, &entry.id));
        let mut worked: Vec<Record> = running.cloned().chain(ended).collect();
        worked.sort_by(|a, b| b.id.cmp(&a.id));
        worked
    }

    /// **The ended dispatches a session record chat `chat` wrote may change** (#8558, #9641), by
    /// id: those it asked for or worked that were opened at or after `since` (Unix
    /// milliseconds; `None` for all of them). An entry that names no asking chat's ULID was
    /// asked for by a chat matched by its number ([`super::same_chat`]), so it is named too,
    /// within the same bound. For a chat with a ULID: a chat with none is matched by number,
    /// which the summary does not keep for the asker.
    pub(super) fn ended_touched_by(&self, chat: &ChatRef, since: Option<i64>) -> Vec<String> {
        self.ended
            .iter()
            .filter(|entry| {
                let asked = entry.asker_id.is_none() || entry.asker_id == chat.id;
                (asked || entry.worked_by(chat))
                    && since.is_none_or(|since| {
                        super::askers::minted(&entry.id).is_none_or(|minted| minted >= since)
                    })
            })
            .map(|entry| entry.id.clone())
            .collect()
    }
}

impl Ledger {
    /// **[`super::finished_for`], from this one reading of the store** (felt speed round 2):
    /// the running records it holds, and of the ended ones only those whose entry says `asker`
    /// asked for them are read. Oldest first, as [`super::finished_for`] answers.
    pub fn finished_for(
        &self,
        root: &Path,
        asker: &ChatRef,
        open: impl Fn(&ChatRef) -> bool,
    ) -> Vec<Record> {
        if asker.id.is_none() {
            // Listed under nobody ([`super::asked_by`]).
            return Vec::new();
        }
        let ended = self
            .ended
            .iter()
            .filter(|entry| entry.asker_id == asker.id)
            .filter_map(|entry| super::read(root, &entry.id));
        let mut finished: Vec<Record> = self
            .running
            .iter()
            .cloned()
            .chain(ended)
            .filter(|record| super::asked_by(record, asker) && super::finished_now(record, &open))
            .collect();
        finished.sort_by(|a, b| a.id.cmp(&b.id));
        finished
    }
}

impl Ledger {
    /// **The ended dispatches chat `asker` asked for that the chat `worker` worked** (#10458),
    /// newest first: only those are read. `worker` is matched by its id where it has one, and
    /// else **by the number each record was opened under, whether or not the record names an
    /// id**: the caller has only the number. `asker` is matched by its id alone
    /// ([`super::asked_by`]), so a number names no other chat's task, and is checked again on
    /// each record read, as [`Self::finished_for`] checks it.
    pub fn ended_for(&self, root: &Path, asker: &ChatRef, worker: &ChatRef) -> Vec<Record> {
        if asker.id.is_none() {
            return Vec::new();
        }
        self.ended
            .iter()
            .filter(|entry| entry.asker_id == asker.id)
            .filter(|entry| match worker.id {
                Some(_) => entry.chat_id == worker.id,
                None => entry.chat == worker.chat,
            })
            .filter_map(|entry| super::read(root, &entry.id))
            .filter(|record| super::asked_by(record, asker))
            .collect()
    }
}

/// The ids the summary of the project at `root` holds, where it reads, but for those that go on
/// ([`goes_on`]).
pub(super) fn ended_ids(root: &Path) -> impl Iterator<Item = String> {
    let going_on = going_on(root);
    held(root)
        .into_keys()
        .filter(move |id| !going_on.contains(id))
}

/// **Dispatch `id`, which had ended, goes on** (#11059): said by an empty file of its name, written
/// before its record runs again, under the store's lock. Not by taking it out of the summary: a
/// reader that read the record just before could write it back there, and it would be ended for
/// good.
pub(super) fn goes_on(root: &Path, id: &str) -> std::io::Result<()> {
    let dir = super::dir(root).join(GOING_ON);
    crate::rewrite::create_dir_all(&dir)?;
    crate::rewrite::replace(root, &dir.join(id), b"", crate::rewrite::Mode::Private)
}

/// Dispatch `id` has ended again, for good, so the summary's word is true of it. One left there
/// costs a read of its record and no more.
pub(super) fn goes_on_no_more(root: &Path, id: &str) {
    let _ = std::fs::remove_file(super::dir(root).join(GOING_ON).join(id));
}

/// The dispatches that had ended and go on, by id.
pub(super) fn going_on(root: &Path) -> std::collections::HashSet<String> {
    std::fs::read_dir(super::dir(root).join(GOING_ON))
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|id| super::an_id(id))
        .collect()
}

/// **Keeps the summary of the project at `root` in step with its records** after
/// [`crate::retention`] collected some: an entry whose record is gone is dropped.
pub(crate) fn in_step(root: &Path) {
    let Some(summary) = summary(root) else {
        return;
    };
    let ids: std::collections::HashSet<String> = super::ids(root).into_iter().collect();
    let kept: Vec<Entry> = summary
        .ended
        .iter()
        .filter(|entry| ids.contains(&entry.id))
        .cloned()
        .collect();
    if kept.len() != summary.ended.len() {
        let _ = write(root, &kept);
    }
}

fn path(root: &Path) -> std::path::PathBuf {
    super::dir(root).join(SUMMARY_NAME)
}

/// The summary as stored, where it reads as this version's: read as a record is, through no
/// link and at most [`crate::reopen::MAX_BYTES`] of it. A summary past that is no summary.
fn summary(root: &Path) -> Option<Summary> {
    use std::io::Read;
    let path = path(root);
    let file = crate::contain::open_no_link(root, &path).ok()?;
    if !file.metadata().ok()?.file_type().is_file() {
        return None;
    }
    let mut text = String::new();
    file.take(SUMMARY_MOST_BYTES)
        .read_to_string(&mut text)
        .ok()?;
    serde_json::from_str::<Summary>(&text)
        .ok()
        .filter(|summary| summary.v == SUMMARY_VERSION)
}

/// The most of the summary read: room for about a million entries.
const SUMMARY_MOST_BYTES: u64 = 128 * 1024 * 1024;

/// The summary's entries by id; none where it does not read.
fn held(root: &Path) -> HashMap<String, Entry> {
    summary(root)
        .map(|summary| {
            summary
                .ended
                .into_iter()
                .filter(|entry| super::an_id(&entry.id))
                .map(|entry| (entry.id.clone(), entry))
                .collect()
        })
        .unwrap_or_default()
}

/// Writes the summary whole, replacing it.
fn write(root: &Path, ended: &[Entry]) -> std::io::Result<()> {
    let text = serde_json::to_string(&SummaryRef {
        v: SUMMARY_VERSION,
        ended,
    })
    .map_err(std::io::Error::other)?;
    crate::rewrite::replace(
        root,
        &path(root),
        format!("{text}\n").as_bytes(),
        crate::rewrite::Mode::Private,
    )
}

#[derive(Serialize)]
struct SummaryRef<'a> {
    v: u32,
    ended: &'a [Entry],
}

#[cfg(test)]
mod tests;
