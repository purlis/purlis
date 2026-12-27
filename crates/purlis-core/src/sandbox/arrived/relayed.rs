// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What a look finds on the host that runs a chat, told in the person's own project** (#10542;
//! ADR 0067 as amended 2026-12-27).
//!
//! A chat on a runner or a native host is looked at there: its folders are on that machine. The
//! host writes what it finds in its own event log ([`look_and_tell`]), which outlives a link that
//! is down, and the window reads that log over the link from its own cursor
//! ([`crate::runnercursors`]) and keeps the finding beside the chat's own record here
//! ([`Relayed::keep`]), so the Inbox's Notice and its Put away are the ones a chat of the
//! desktop's own has.
//!
//! **A line is the runner's own word.** Each field is held to a bound, a path is kept as text and
//! is never opened here, and what is left out of a line is said as a check that is incomplete.

use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use purlis_session_protocol::session::Event;
use serde_json::Value;

use super::{AUDITED, MOST_NAMES, Record, file, holding, look, put_away, read, seconds_now, write};

/// The most bytes of paths one event carries: with its fields, well within the link's frame.
const MOST_PATH_BYTES: usize = 48 * 1024;

/// The most bytes of paths read of one event.
const MOST_READ: usize = 2 * MOST_PATH_BYTES;

/// The longest path read of one event.
const LONGEST_PATH: usize = 4096;

/// What a Notice calls a runner whose pool isn't known.
const ANOTHER_MACHINE: &str = "another machine";

/// **At the end of a turn of chat `chat`, on the host that runs it**: looks, and hands `write` the
/// audit body of what was found, as one or more events of project `project`'s. A body is written
/// durably before what it says counts as told, so one `write` refuses is told at the next look.
///
/// **A look that could not be taken whole is told too**, as a check that is incomplete, once until
/// one is whole: a chat that is `sandboxed` and has no record, one whose last start was not
/// recorded, and a look that failed. A chat with no sandbox has no record, and nothing is told.
pub fn look_and_tell(
    plane: &Path,
    project: &str,
    chat: &str,
    sandboxed: bool,
    write: &mut dyn FnMut(Value) -> io::Result<()>,
) -> io::Result<()> {
    let body = |paths: &[String], unread: &[String], cut_short: bool| {
        serde_json::json!({
            "actor_kind": "host",
            "actor": "purlis",
            "project": project,
            "chat": chat,
            "root": plane.display().to_string(),
            "paths": paths,
            "unread": unread,
            "cut_short": cut_short,
        })
    };
    let looked = look(plane, chat, None);
    let whole = match &looked {
        Ok(Some(_)) => !super::looks::start_not_recorded(chat),
        Ok(None) => !sandboxed,
        Err(_) => false,
    };
    let this = (plane.to_path_buf(), chat.to_owned());
    if whole || cfg!(all()) {
        incomplete().remove(&this);
    } else if !incomplete().contains(&this) {
        write(body(&[], &[], true))?;
        incomplete().insert(this);
    }
    if looked?.is_none() {
        return Ok(());
    }
    // All that is on this host's own Notice, and not the last look's alone.
    let Some(told) = super::told(plane).into_iter().find(|one| one.chat == chat) else {
        return Ok(());
    };
    let (paths, unread) = (in_parts(&told.paths), in_parts(&told.unread));
    if paths.is_empty() && unread.is_empty() {
        write(body(&[], &[], told.cut_short))?;
    }
    for part in paths {
        write(body(part, &[], told.cut_short))?;
    }
    for part in unread {
        write(body(&[], part, told.cut_short))?;
    }
    // Told: one that another thing takes the place of is told again.
    put_away(plane, chat)
}

/// The chats told of here as ones whose look was not whole, by project folder and id, until one is.
fn incomplete() -> std::sync::MutexGuard<'static, BTreeSet<(PathBuf, String)>> {
    static INCOMPLETE: Mutex<BTreeSet<(PathBuf, String)>> = Mutex::new(BTreeSet::new());
    INCOMPLETE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `paths` in parts of [`MOST_PATH_BYTES`] at most each, as JSON writes them.
fn in_parts(paths: &[String]) -> Vec<&[String]> {
    let mut parts = Vec::new();
    let (mut from, mut bytes) = (0, 0);
    for (at, path) in paths.iter().enumerate() {
        let long = serde_json::to_string(path).map_or(path.len(), |text| text.len()) + 1;
        if at > from && bytes + long > MOST_PATH_BYTES {
            parts.push(&paths[from..at]);
            (from, bytes) = (at, 0);
        }
        bytes += long;
    }
    if from < paths.len() {
        parts.push(&paths[from..]);
    }
    parts
}

/// **What a runner's event log says a look found there.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Relayed {
    /// The chat's id (ADR 0066).
    pub chat: String,
    /// The id the runner holds the project by: which of the window's projects it is of.
    pub project: String,
    /// When it was written, in seconds since 1970.
    pub at: u64,
    /// Each path, below the project where it is in it.
    pub paths: Vec<String>,
    pub unread: Vec<String>,
    pub cut_short: bool,
}

impl Relayed {
    /// **What `event` says was found**, or `None` for any other line, and for one that names no
    /// chat or no project.
    pub fn of(event: &Event) -> Option<Relayed> {
        if event.kind != AUDITED {
            return None;
        }
        let body = &event.body;
        let text = |key: &str| body.get(key).and_then(Value::as_str);
        let root = text("root").map(Path::new);
        let (mut bytes, mut left_out) = (0, false);
        let mut list = |key: &str| -> Vec<String> {
            let mut kept = Vec::new();
            for path in body
                .get(key)
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let Some(path) = path.as_str().filter(|path| {
                    !path.is_empty()
                        && path.len() <= LONGEST_PATH
                        && bytes + path.len() <= MOST_READ
                }) else {
                    left_out = true;
                    continue;
                };
                bytes += path.len();
                let below = root.and_then(|root| Path::new(path).strip_prefix(root).ok());
                kept.push(match below {
                    Some(below) if !below.as_os_str().is_empty() => {
                        below.to_string_lossy().into_owned()
                    }
                    _ => path.to_owned(),
                });
            }
            kept
        };
        let (paths, unread) = (list("paths"), list("unread"));
        Some(Relayed {
            // As the look named it: the host may not know which run the chat is in.
            chat: crate::reopen::a_ulid(text("chat").or(event.chat.as_deref())?)?,
            project: crate::reopen::a_ulid(text("project")?)?,
            at: ulid::Ulid::from_string(&event.ulid).ok()?.timestamp_ms() / 1000,
            cut_short: left_out || body.get("cut_short").and_then(Value::as_bool) == Some(true),
            paths,
            unread,
        })
    }

    /// **What a look found in `chat`'s folders is not known in full**, for project `project`:
    /// lines of the runner's log were not kept for the window to read.
    pub fn not_known(chat: String, project: String) -> Relayed {
        Relayed {
            chat,
            project,
            at: seconds_now(),
            paths: Vec::new(),
            unread: Vec::new(),
            cut_short: true,
        }
    }

    /// **Keeps this finding on the chat's Notice in the project at `plane`**, as from `pool`, the
    /// window's own name for where the chat ran, and `name`, what the window calls the chat. One
    /// kept already adds nothing.
    pub fn keep(&self, plane: &Path, pool: Option<&str>, name: Option<&str>) -> io::Result<()> {
        let path = file(plane, &self.chat)?;
        // A chat's own runner and a draining one are told of as their pool.
        let place = pool.map_or(ANOTHER_MACHINE, |pool| {
            pool.split_once('/').map_or(pool, |(pool, _)| pool)
        });
        holding(plane, || {
            let mut record: Record = read(&path).ok().flatten().unwrap_or_default();
            record.v = 1;
            record.name = name.map(str::to_owned).or(record.name);
            let there = record.elsewhere.entry(place.to_owned()).or_default();
            there.cut_short |= self.cut_short;
            for (kept, found) in [
                (&mut there.paths, &self.paths),
                (&mut there.unread, &self.unread),
            ] {
                for one in found {
                    if kept.len() >= MOST_NAMES && !kept.contains(one) {
                        there.cut_short = true;
                        break;
                    }
                    kept.insert(one.clone());
                }
            }
            // A runner's clock may be ahead of this one.
            let at = self.at.min(seconds_now());
            record.told_at = Some(record.told_at.map_or(at, |was| was.max(at)));
            write(plane, &path, &record)
        })
    }
}

#[cfg(test)]
mod tests;
