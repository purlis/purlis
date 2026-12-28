// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The files on the device, in the folder the caller hands over: the answer with what waits
//! ([`FILE`]), and what was sent ([`SENT_FILE`]). Both are **Machine, device-bound** (ADR 0069),
//! `0600`, written whole and renamed into place.
//!
//! **What cannot be read is no**: a file that is missing, too large, a link, not JSON or of
//! another version holds no answer, so nothing is kept or sent by it.

use std::collections::BTreeSet;
use std::io::{self, Read, Write};
use std::path::Path;

use jiff::Timestamp;
use jiff::civil::Date;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::fact::Event;
use crate::recipient::Terms;

/// The answer, the ID, and what waits.
pub const FILE: &str = "usage-data.json";

/// Everything that was sent, with its bytes.
pub const SENT_FILE: &str = "usage-data-sent.json";

/// Held for one read-modify-write of either file. Empty.
pub const LOCK_FILE: &str = "usage-data.lock";

/// The version of both files. Another one reads as nothing kept.
const VERSION: u32 = 1;

/// The most either file may hold. A larger one is not read.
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
}

/// The [`Terms`] an answer was given to, as they are kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Agreed {
    pub company: String,
    pub recipient: String,
    pub notice: u32,
}

impl Agreed {
    pub(crate) fn to(terms: Terms) -> Agreed {
        Agreed {
            company: terms.company.to_owned(),
            recipient: terms.recipient.to_owned(),
            notice: terms.notice,
        }
    }
}

/// This device's random ID, the day it was made, and the day it was last sent, if it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct DeviceId {
    pub id: Uuid,
    pub made: Date,
    pub sent: Option<Date>,
}

/// An ID this device had, kept only so the person can name it when they ask for what was sent under
/// it to be deleted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Previous {
    pub id: Uuid,
    /// The day on which nothing sent under it is left at the service.
    pub until: Date,
}

/// [`FILE`], as it is held.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Kept {
    pub answer: Option<Answer>,
    pub id: Option<DeviceId>,
    /// Never sent.
    pub previous: Vec<Previous>,
    /// What is told once per device and was recorded or had already happened at the yes: words of
    /// [`crate::Fact`]'s own. It outlasts the ID and a no, so nothing is told a second time.
    pub once: BTreeSet<String>,
    pub waiting: Vec<Event>,
    /// When the next send is due, once something waits.
    pub send_at: Option<Timestamp>,
    /// The UTC day of the last send, whatever came of it.
    pub last_send: Option<Date>,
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
    /// UTC, to the second. Kept on this device only.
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

#[derive(Default, Serialize, Deserialize)]
struct SentList {
    sent: Vec<Sent>,
}

pub(crate) fn read(dir: &Path) -> Kept {
    read_file(&dir.join(FILE)).unwrap_or_default()
}

pub(crate) fn write(dir: &Path, kept: &Kept) -> io::Result<()> {
    write_file(dir, FILE, kept)
}

/// Every send kept, oldest first.
pub(crate) fn read_sent(dir: &Path) -> Vec<Sent> {
    read_file::<SentList>(&dir.join(SENT_FILE))
        .unwrap_or_default()
        .sent
}

pub(crate) fn write_sent(dir: &Path, sent: Vec<Sent>) -> io::Result<()> {
    write_file(dir, SENT_FILE, &SentList { sent })
}

/// The lock on both files, held until it is dropped. Another process's writer waits for it too.
pub(crate) fn lock(dir: &Path) -> io::Result<std::fs::File> {
    let mut open = std::fs::OpenOptions::new();
    open.write(true).create(true).truncate(false);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o600);
    let file = open.open(dir.join(LOCK_FILE))?;
    file.lock()?;
    Ok(file)
}

fn read_file<T: DeserializeOwned>(path: &Path) -> Option<T> {
    // A link is not followed: nothing but purlis's own plain file is an answer.
    if !std::fs::symlink_metadata(path).ok()?.is_file() {
        return None;
    }
    let mut text = String::new();
    std::fs::File::open(path)
        .ok()?
        .take(MAX_BYTES + 1)
        .read_to_string(&mut text)
        .ok()?;
    if text.len() as u64 > MAX_BYTES {
        return None;
    }
    let on_disk: OnDisk<T> = serde_json::from_str(&text).ok()?;
    (on_disk.version == VERSION).then_some(on_disk.held)
}

fn write_file<T: Serialize>(dir: &Path, name: &str, held: &T) -> io::Result<()> {
    let text = serde_json::to_string_pretty(&OnDisk {
        version: VERSION,
        held,
    })?;
    // `0600`, beside its target, and gone if anything here fails.
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    file.write_all(text.as_bytes())?;
    file.write_all(b"\n")?;
    file.as_file().sync_all()?;
    file.persist(dir.join(name))?;
    Ok(())
}
