// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The files on the device, in the folder the caller hands over: the answer with what waits
//! ([`FILE`]), and what was sent ([`SENT_FILE`]). Both are **Machine, device-bound** (ADR 0069),
//! `0600`, written whole and renamed into place.
//!
//! **What cannot be read is no**: a file that is missing, too large, a link, not JSON or of
//! another version holds no answer, so nothing is kept or sent by it.
//!
//! **What a newer build added is not that** (#10806): a stable build and a dev build share the
//! folder. A field this build does not know is kept where it was found, and an entry of a list
//! that it cannot write back exactly as it read it is an [`Entry::Newer`], kept as it is.

use std::collections::BTreeSet;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use jiff::Timestamp;
use jiff::civil::Date;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};
use uuid::Uuid;

use crate::counted::Day;
use crate::fact::Event;
use crate::recipient::Terms;

/// The answer, the ID, and what waits.
pub const FILE: &str = "usage-data.json";

/// Everything that was sent, with its bytes.
pub const SENT_FILE: &str = "usage-data-sent.json";

/// Which milestones this device watches ([`Watch`]). It is there only while nothing goes unrecorded.
pub const WATCH_FILE: &str = "usage-data-watch.json";

/// Held for one read-modify-write of any of the files. Empty.
pub const LOCK_FILE: &str = "usage-data.lock";

/// What a file being written is named, until it is renamed into place: this, and random letters.
/// One that is there while the lock is held was left by a write that was interrupted.
const UNFINISHED: &str = ".unfinished-";

/// The version of each file. Another one reads as nothing kept.
const VERSION: u32 = 1;

/// The most a file may hold. A larger one is not read.
const MAX_BYTES: u64 = 4 * 1024 * 1024;

/// What the person said, when, and to what.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Answer {
    /// `true` is send. Everything else is don't.
    pub yes: bool,
    /// The UTC day it was given.
    pub day: Date,
    /// What it was an answer to, or none where this build had no recipient to ask about.
    pub terms: Option<Agreed>,
    /// Fields a newer build wrote.
    #[serde(flatten)]
    pub(crate) other: Map<String, Value>,
}

impl Answer {
    /// Whether it was given to `terms`.
    pub(crate) fn agreed_to(&self, terms: Terms) -> bool {
        self.terms.as_ref().is_some_and(|said| said.is_to(terms))
    }
}

/// The [`Terms`] an answer was given to, as they are kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Agreed {
    pub company: String,
    pub recipient: String,
    pub notice: u32,
    /// Fields a newer build wrote.
    #[serde(flatten)]
    pub(crate) other: Map<String, Value>,
}

impl Agreed {
    pub(crate) fn to(terms: Terms) -> Agreed {
        Agreed {
            company: terms.company.to_owned(),
            recipient: terms.recipient.to_owned(),
            notice: terms.notice,
            other: Map::new(),
        }
    }

    /// Whether it was `terms` that were agreed to.
    pub(crate) fn is_to(&self, terms: Terms) -> bool {
        self.company == terms.company
            && self.recipient == terms.recipient
            && self.notice == terms.notice
    }
}

/// This device's random ID, the day it was made, and the day it was last sent, if it was.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct DeviceId {
    pub id: Uuid,
    pub made: Date,
    pub sent: Option<Date>,
    /// When `made` was first found to be a day to come, while it is: by a clock that is behind, or
    /// because it was made by one that was ahead. Which of the two is known a day later.
    pub ahead_since: Option<Timestamp>,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

/// An ID this device had, kept only so the person can name it when they ask for what was sent under
/// it to be deleted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Previous {
    pub id: Uuid,
    /// The day on which nothing sent under it is left at the service.
    pub until: Date,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

/// One entry of a list that a newer build may have added to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub(crate) enum Entry<T> {
    /// This build reads all of it.
    Whole(T),
    /// This build would lose some of it: it is of a kind, or has a field, that a newer build added.
    /// Kept as it is, and never sent.
    Newer(Value),
}

impl<'de, T: DeserializeOwned + Serialize> Deserialize<'de> for Entry<T> {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Entry<T>, D::Error> {
        let found = Value::deserialize(from)?;
        Ok(match T::deserialize(&found) {
            Ok(read) if serde_json::to_value(&read).is_ok_and(|again| again == found) => {
                Entry::Whole(read)
            }
            _ => Entry::Newer(found),
        })
    }
}

impl Entry<Event> {
    /// The event, where this build can send it.
    pub fn whole(&self) -> Option<&Event> {
        match self {
            Entry::Whole(event) => Some(event),
            Entry::Newer(_) => None,
        }
    }

    /// The day it happened, if it says.
    pub fn day(&self) -> Option<Date> {
        match self {
            Entry::Whole(event) => Some(event.day),
            Entry::Newer(found) => found.get("day")?.as_str()?.parse().ok(),
        }
    }
}

impl Entry<Day> {
    /// The day it counts, if it says.
    pub fn day(&self) -> Option<Date> {
        match self {
            Entry::Whole(counting) => Some(counting.day),
            Entry::Newer(found) => found.get("day")?.as_str()?.parse().ok(),
        }
    }
}

impl Entry<Sent> {
    /// The send, as far as this build can show it.
    pub fn shown(self) -> Option<Sent> {
        match self {
            Entry::Whole(sent) => Some(sent),
            Entry::Newer(found) => Sent::deserialize(&found).ok(),
        }
    }

    /// When it left, if it says.
    pub fn at(&self) -> Option<Timestamp> {
        match self {
            Entry::Whole(sent) => Some(sent.at),
            Entry::Newer(found) => found.get("at")?.as_str()?.parse().ok(),
        }
    }
}

/// [`FILE`], as it is held.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Kept {
    pub answer: Option<Answer>,
    pub id: Option<DeviceId>,
    /// Never sent.
    pub previous: Vec<Previous>,
    /// What is told once per device and was recorded, or may have happened before it was: at the
    /// yes, in a time purlis was not recording, or while it was not watched ([`Watch`]). Words of
    /// [`crate::Fact`]'s own. It outlasts the ID and a no, so nothing is told a second time.
    pub once: BTreeSet<String>,
    pub waiting: Vec<Entry<Event>>,
    /// When the next send is due, once something waits.
    pub send_at: Option<Timestamp>,
    /// The UTC day of the last send, whatever came of it.
    pub last_send: Option<Date>,
    /// When a send in the list or a previous ID was first found too old, while one is. It is
    /// deleted only once it has been so for a day, so that a wrong clock deletes nothing.
    pub old_since: Option<Timestamp>,
    /// The day that is being counted, until it is over. Its counts go with it.
    pub counting: Option<Entry<Day>>,
    /// The last day that was counted to its end. No day up to it is counted again.
    pub counted: Option<Date>,
    /// When the clock was first found to be behind the day last counted, while it is. Which of the
    /// two days is wrong is known a day later.
    pub counted_ahead_since: Option<Timestamp>,
    /// Fields a newer build wrote.
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

/// What came of a send.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// The service took it.
    Taken,
    /// The service answered, and did not take it. It is not sent again.
    Refused,
    /// No answer came. It may have arrived; its events are sent again on another day.
    NoAnswer,
}

/// One send: when, to whom, exactly what, and what came of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sent {
    /// UTC. Kept on this device only.
    pub at: Timestamp,
    /// The service it was sent to.
    pub to: String,
    /// Exactly what was sent.
    pub bytes: String,
    pub outcome: Outcome,
}

#[derive(Serialize, Deserialize)]
struct OnDisk<T> {
    version: u32,
    #[serde(flatten)]
    held: T,
}

/// [`SENT_FILE`], as it is held.
#[derive(Default, Serialize, Deserialize)]
pub(crate) struct SentList {
    /// Oldest first.
    pub sent: Vec<Entry<Sent>>,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

/// **What is told whenever it first happens** (#10957): [`WATCH_FILE`], as it is held.
///
/// It says that purlis has recorded without a gap since the milestones it names were last judged. So
/// it says nothing by being gone: what does not record deletes it, which needs neither a state it can
/// read nor room on the disk, and an older purlis never made one.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Watch {
    /// By their words. A build writes those it knows and no other, so one that a newer build knows is
    /// not watched once an older one has recorded.
    pub milestones: BTreeSet<String>,
    /// The marks of use that were found while recording ([`crate::Marks`]).
    pub seen: BTreeSet<u64>,
}

/// What is watched, or none where the file is missing or cannot be read.
pub(crate) fn read_watch(dir: &Path) -> Option<Watch> {
    read_file(&dir.join(WATCH_FILE)).ok().flatten()
}

pub(crate) fn write_watch(dir: &Path, watch: &Watch) -> io::Result<()> {
    write_file(dir, WATCH_FILE, watch)
}

/// Whether there is a file by which something may be watched, now or in a moment.
pub(crate) fn may_watch(dir: &Path) -> bool {
    [WATCH_FILE, FILE]
        .iter()
        .any(|name| std::fs::symlink_metadata(dir.join(name)).is_ok())
}

/// Ends the watch. Where the folder lets nothing be deleted the file is emptied, which reads as none.
pub(crate) fn delete_watch(dir: &Path) -> io::Result<()> {
    delete(dir, WATCH_FILE).or_else(|why| {
        let mut open = std::fs::OpenOptions::new();
        open.write(true).truncate(true);
        open.open(dir.join(WATCH_FILE)).map(|_| ()).map_err(|_| why)
    })
}

/// What is kept: nothing, where the file is missing or is not one of purlis's. An error is the
/// disk's, and says nothing of what the file holds.
pub(crate) fn read(dir: &Path) -> io::Result<Kept> {
    Ok(read_file(&dir.join(FILE))?.unwrap_or_default())
}

pub(crate) fn write(dir: &Path, kept: &Kept) -> io::Result<()> {
    write_file(dir, FILE, kept)
}

pub(crate) fn read_sent(dir: &Path) -> io::Result<SentList> {
    Ok(read_file(&dir.join(SENT_FILE))?.unwrap_or_default())
}

pub(crate) fn write_sent(dir: &Path, list: &SentList) -> io::Result<()> {
    write_file(dir, SENT_FILE, list)
}

/// Whether there is a sent list, readable or not.
pub(crate) fn has_sent(dir: &Path) -> bool {
    std::fs::symlink_metadata(dir.join(SENT_FILE)).is_ok()
}

pub(crate) fn delete_sent(dir: &Path) -> io::Result<()> {
    delete(dir, SENT_FILE)
}

fn delete(dir: &Path, name: &str) -> io::Result<()> {
    match std::fs::remove_file(dir.join(name)) {
        Err(why) if why.kind() != io::ErrorKind::NotFound => Err(why),
        _ => Ok(()),
    }
}

/// The lock on the files, held until it is dropped. Another process's writer waits for it too.
/// Taking it removes what an interrupted write left.
pub(crate) fn lock(dir: &Path) -> io::Result<std::fs::File> {
    let mut open = std::fs::OpenOptions::new();
    open.write(true).create(true).truncate(false);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o600);
    let file = open.open(dir.join(LOCK_FILE))?;
    file.lock()?;
    for left in unfinished(dir) {
        // One that will not go is tried again the next time.
        let _ = std::fs::remove_file(left);
    }
    Ok(file)
}

/// Every file here that was being written: with the lock held, by a write that was interrupted.
pub(crate) fn unfinished(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| {
            entry
                .file_name()
                .to_str()
                .is_some_and(|name| name.starts_with(UNFINISHED))
        })
        .map(|entry| entry.path())
        .collect()
}

fn read_file<T: DeserializeOwned>(path: &Path) -> io::Result<Option<T>> {
    // A link is not followed: nothing but purlis's own plain file is an answer.
    let mut bytes = Vec::new();
    match std::fs::symlink_metadata(path) {
        Ok(found) if found.is_file() => std::fs::File::open(path)?
            .take(MAX_BYTES + 1)
            .read_to_end(&mut bytes)?,
        Err(why) if why.kind() != io::ErrorKind::NotFound => return Err(why),
        _ => return Ok(None),
    };
    if bytes.len() as u64 > MAX_BYTES {
        return Ok(None);
    }
    Ok(serde_json::from_slice(&bytes)
        .ok()
        .filter(|on_disk: &OnDisk<T>| on_disk.version == VERSION)
        .map(|on_disk| on_disk.held))
}

fn write_file<T: Serialize>(dir: &Path, name: &str, held: &T) -> io::Result<()> {
    let text = serde_json::to_string_pretty(&OnDisk {
        version: VERSION,
        held,
    })?;
    let mut file = new_file(dir)?;
    file.write_all(text.as_bytes())?;
    file.write_all(b"\n")?;
    file.as_file().sync_all()?;
    file.persist(dir.join(name))?;
    Ok(())
}

/// A file to write whole and then rename: `0600`, beside its target, and gone if the write fails.
fn new_file(dir: &Path) -> io::Result<tempfile::NamedTempFile> {
    tempfile::Builder::new().prefix(UNFINISHED).tempfile_in(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_write_that_is_interrupted_leaves_a_file_the_next_lock_removes() {
        let dir = tempfile::tempdir().unwrap();
        // Killed before its rename, a process leaves the file as it was.
        let (_, left) = new_file(dir.path()).unwrap().keep().unwrap();
        // `tests/it/one_write_at_a_time_and_none_left_over.rs` makes one by this name.
        let name = left.file_name().unwrap().to_str().unwrap();
        assert!(name.starts_with(".unfinished-"), "{name}");
        drop(lock(dir.path()).unwrap());
        assert!(!left.exists());
    }
}
