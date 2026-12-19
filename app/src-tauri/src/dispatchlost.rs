// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A dispatch held for the person, or starting, when purlis stopped is told to its chat as
//! lost** (#9928).
//!
//! The dispatches held for the person (`crate::runnerdispatches`) wait in the app's memory only,
//! and so does a start the person approved, so a restart dropped them and the chat that asked
//! heard nothing: it waited for a word that never came. So the project keeps **a record of which
//! dispatches wait or start, and for which chat**: only what the chat is told, never the brief or
//! anything a start reads. At the next launch, once the project's chats are put back, each chat
//! named there that is open again is told, as purlis's word on its dispatch
//! (`handback::Answered::Lost`), that it was lost, and that dispatching it again asks the person
//! again. The record is then emptied. **Nothing is started from it.**
//!
//! The same shape as the held acts' record (`crate::heldlost`, #8265): written whole from what
//! waits now, each time that changes, and only once the launch has told the last run's.
//!
//! **Tier** (ADR 0069): Clone state, `<state>/dispatches-waiting.json` (`docs/plane-format.md`).

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

/// The record's file name, in the project's state folder.
pub const FILE: &str = "dispatches-waiting.json";

/// The record's version.
const VERSION: u32 = 1;

/// The most dispatches the record names: far more than wait at once
/// (`runnerdispatches::AT_MOST_PER_CHAT` a chat).
const MOST_WAITING: usize = 200;

/// **One dispatch that waits or starts**, as its chat is told of it once lost.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Waiting {
    /// The asking chat's lasting id (ADR 0066): its session number is given again after a
    /// restart.
    pub chat: String,
    /// The task's name, as purlis's words on it give it.
    pub task: String,
    /// The pool it would start on, or the asking chat runs on, where one is named.
    pub pool: Option<String>,
    /// Whether the person had approved it and its start was under way.
    pub starting: bool,
}

impl Waiting {
    /// Where it was when purlis closed, in words.
    pub fn said(&self) -> String {
        match (&self.pool, self.starting) {
            (Some(pool), true) => format!("it was starting on pool {pool}"),
            (None, true) => "it was starting".to_owned(),
            (Some(pool), false) => {
                format!("it waited for the person's answer to start on pool {pool}")
            }
            (None, false) => "it waited for the person's answer".to_owned(),
        }
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct File {
    version: u32,
    waiting: Vec<Waiting>,
}

/// Where project `root` keeps the record.
pub fn path_of(root: &Path) -> PathBuf {
    purlis_core::plane::state_dir(root).join(FILE)
}

/// **The dispatches the record names**, read and the record removed. One that does not read, or
/// is larger than the held acts' bound, names none.
pub fn take(root: &Path) -> Vec<Waiting> {
    let path = path_of(root);
    let read = crate::heldlost::read_capped(&path);
    let _ = std::fs::remove_file(&path);
    read.and_then(|bytes| serde_json::from_slice::<File>(&bytes).ok())
        .filter(|file| file.version == VERSION)
        .map(|file| file.waiting.into_iter().take(MOST_WAITING).collect())
        .unwrap_or_default()
}

/// Writes `waiting` as project `root`'s record, whole, or removes it where none waits.
fn write(root: &Path, waiting: &[Waiting]) -> std::io::Result<()> {
    let path = path_of(root);
    if waiting.is_empty() {
        return match std::fs::remove_file(&path) {
            Err(why) if why.kind() != std::io::ErrorKind::NotFound => Err(why),
            _ => Ok(()),
        };
    }
    let file = File {
        version: VERSION,
        waiting: waiting.to_vec(),
    };
    let bytes = serde_json::to_vec_pretty(&file).map_err(std::io::Error::other)?;
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    // 0600, through a temp file of its own beside it, as purlis's own state is.
    purlis_core::plane::write_private(root, &path, &bytes)
}

/// **Project `root`'s record of the dispatches that wait or start**, kept by its held
/// dispatches.
pub struct Record {
    root: PathBuf,
    id_of: crate::heldlost::IdOf,
    /// What was written last, and whether the launch's lost dispatches have been told yet:
    /// nothing is written before.
    state: Mutex<(bool, Vec<Waiting>)>,
}

impl std::fmt::Debug for Record {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Record")
            .field("root", &self.root)
            .finish_non_exhaustive()
    }
}

impl Record {
    pub fn new(root: PathBuf, id_of: crate::heldlost::IdOf) -> Record {
        Record {
            root,
            id_of,
            state: Mutex::new((false, Vec::new())),
        }
    }

    /// **The dispatches the last run left waiting or starting, each with its chat's session
    /// number now**, where that chat is open again; the record is emptied, and from now on it
    /// follows the dispatches. Once per run.
    pub fn told(&self, session_of: impl Fn(&str) -> Option<u32>) -> Vec<(u32, Waiting)> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if state.0 {
            return Vec::new();
        }
        let lost = take(&self.root);
        state.0 = true;
        state.1.clear();
        lost.into_iter()
            .filter_map(|one| Some((session_of(&one.chat)?, one)))
            .collect()
    }

    /// **The record made what waits now**: each `(session, task, pool, starting)`. Written only
    /// where it changed, and only once [`Self::told`] has run. A chat with no lasting id is left
    /// out: nothing could name it after a restart.
    pub fn keep(&self, now: &[(u32, String, Option<String>, bool)]) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if !state.0 {
            return;
        }
        let waiting: Vec<Waiting> = now
            .iter()
            .filter_map(|(session, task, pool, starting)| {
                Some(Waiting {
                    chat: (self.id_of)(*session)?,
                    task: task.clone(),
                    pool: pool.clone(),
                    starting: *starting,
                })
            })
            .take(MOST_WAITING)
            .collect();
        if waiting == state.1 {
            return;
        }
        match write(&self.root, &waiting) {
            Ok(()) => state.1 = waiting,
            Err(why) => tracing::warn!(
                "purlis: the record of the dispatches that wait was not written ({why}); a \
                 restart would not tell their chats"
            ),
        }
    }
}

#[cfg(test)]
mod tests;
