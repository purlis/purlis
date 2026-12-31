// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A held act that waited when purlis stopped is told to its chat as lost** (#8265).
//!
//! The held acts wait in the app's memory only (`crate::heldacts`), so a restart drops every ask
//! nobody answered, and a chat that waited on one heard nothing: its push never came, and nobody
//! was asked any more. So the project keeps **a record of which asks wait, and for which chat**:
//! no fact the press reads, nothing the forge said, only what the chat is told. At the next
//! launch, once the project's chats are put back, each chat named there that is open again is
//! told, on the road the person's answers to its Asks take
//! ([`crate::chats::Chats::tell_outcome`]), that its ask was lost and that asking again asks the
//! person again. The record is then emptied.
//!
//! **Nothing is asked again from it, and nothing is pushed from it.** A lost ask comes back only
//! by the chat's own new request, which is read from the forge afresh and asked of the person
//! as any other.
//!
//! **The record follows the asks, not the other way round**: it is written whole from what waits
//! now ([`Record::keep`]), each time that changes, and only once the launch has told the asks the
//! last one lost ([`Record::told`]), so the first listing of an empty Asks never erases it.
//!
//! **A held merge that waited is told so too** (#10656), from a record of its own that follows the
//! merge asks ([`Record::of_merges`]).
//!
//! **Tier** (ADR 0069): Clone state, `<state>/held-acts-waiting.json` and
//! `<state>/merges-waiting.json` (`docs/plane-format.md`).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use purlis_core::askoutcome::{About, Answer, Outcome};

/// The record's file name, in the project's state folder.
pub const FILE: &str = "held-acts-waiting.json";

/// The file name of the merge asks' record, beside it.
pub const MERGES_FILE: &str = "merges-waiting.json";

/// The act's word of a merge ([`Waiting::act`]).
pub const MERGE: &str = "merge";

/// The record's version.
const VERSION: u32 = 1;

/// **The most asks the record names**: what is written past it is left out, and a record read
/// back names no more. Each is one line its chat is told, and far fewer wait at once.
const MOST_WAITING: usize = 200;

/// **The most bytes of the record read back**: one larger was not written by purlis, and names
/// none. Well above [`MOST_WAITING`] asks of the longest names a forge allows.
const MOST_BYTES: u64 = 1024 * 1024;

/// **One ask that waits**, as its chat is told of it once lost.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Waiting {
    /// The chat's lasting id (ADR 0066): its session number is given again after a restart.
    pub chat: String,
    /// The ask's number, or a [`MERGE`]'s request's.
    pub ask: u64,
    /// The act's own word (`CI-file push`, `tag`, `release`, `fork`), or [`MERGE`].
    pub act: String,
    pub repo: String,
    /// What it names: its branch, tag or source, or a merge's head.
    pub named: String,
}

impl Waiting {
    /// What its chat is told once it is lost.
    pub fn outcome(&self) -> Outcome {
        Outcome {
            about: if self.act == MERGE {
                About::Merge {
                    repo: self.repo.clone(),
                    number: self.ask,
                }
            } else {
                About::HeldAct {
                    ask: self.ask,
                    act: self.act.clone(),
                    repo: self.repo.clone(),
                    named: self.named.clone(),
                }
            },
            answer: Answer::LostInRestart,
        }
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct File {
    version: u32,
    waiting: Vec<Waiting>,
}

/// Where project `root` keeps the record of the name `file`.
pub fn path_of(root: &Path, file: &str) -> PathBuf {
    purlis_core::plane::state_dir(root).join(file)
}

/// **The asks the record names**, read and the record removed. A record that does not read
/// names none: it says only what a chat is told, so nothing is lost but that line. One larger
/// than [`MOST_BYTES`] names none, and one that names more than [`MOST_WAITING`] names the
/// first of them.
pub fn take(root: &Path, file: &str) -> Vec<Waiting> {
    let path = path_of(root, file);
    let read = read_capped(&path);
    let _ = std::fs::remove_file(&path);
    read.and_then(|bytes| serde_json::from_slice::<File>(&bytes).ok())
        .filter(|file| file.version == VERSION)
        .map(|file| file.waiting.into_iter().take(MOST_WAITING).collect())
        .unwrap_or_default()
}

/// The file at `path`, where it is no larger than [`MOST_BYTES`]: read through a limit, so a
/// file that grows while it is read is refused too.
pub(crate) fn read_capped(path: &Path) -> Option<Vec<u8>> {
    use std::io::Read as _;
    let file = std::fs::File::open(path).ok()?;
    let mut bytes = Vec::new();
    file.take(MOST_BYTES + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= MOST_BYTES).then_some(bytes)
}

/// Writes `waiting` as project `root`'s record, whole, or removes it where none waits.
fn write(root: &Path, file: &str, waiting: &[Waiting]) -> std::io::Result<()> {
    let path = path_of(root, file);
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
    // 0600, through a temp file of its own beside it, as purlis's own state is (#9928).
    purlis_core::plane::write_private(root, &path, &bytes)
}

/// What names a chat's lasting id by its session number now.
pub type IdOf = Arc<dyn Fn(u32) -> Option<String> + Send + Sync>;

/// **Project `root`'s record of the asks that wait**, kept by its held acts.
pub struct Record {
    root: PathBuf,
    /// [`FILE`] or [`MERGES_FILE`].
    file: &'static str,
    id_of: IdOf,
    /// What was written last, and whether the launch's lost asks have been told yet: nothing is
    /// written before.
    state: Mutex<(bool, Vec<Waiting>)>,
}

impl std::fmt::Debug for Record {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Record")
            .field("root", &self.root)
            .field("file", &self.file)
            .finish_non_exhaustive()
    }
}

impl Record {
    pub fn new(root: PathBuf, id_of: IdOf) -> Record {
        Record::in_file(root, FILE, id_of)
    }

    /// The record of the merge asks that wait: each [`Self::keep`]s as a [`MERGE`].
    pub fn of_merges(root: PathBuf, id_of: IdOf) -> Record {
        Record::in_file(root, MERGES_FILE, id_of)
    }

    fn in_file(root: PathBuf, file: &'static str, id_of: IdOf) -> Record {
        Record {
            root,
            file,
            id_of,
            state: Mutex::new((false, Vec::new())),
        }
    }

    /// **The asks the last run left waiting, each with its chat's session number now**, where
    /// that chat is open again; the record is emptied, and from now on it follows the asks.
    ///
    /// **Once per run**: a put back retried in the same run reopens again, and by then the record
    /// is this run's own asks, which wait and are not lost.
    pub fn told(&self, session_of: impl Fn(&str) -> Option<u32>) -> Vec<(u32, Waiting)> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if state.0 {
            return Vec::new();
        }
        let lost = take(&self.root, self.file);
        state.0 = true;
        state.1.clear();
        lost.into_iter()
            .filter_map(|one| Some((session_of(&one.chat)?, one)))
            .collect()
    }

    /// **The record made what waits now**: each `(session, ask, act, repo, named)`. Written only
    /// where it changed, and only once [`Self::told`] has run. A chat with no lasting id is left
    /// out: nothing could name it after a restart. At most [`MOST_WAITING`] are written.
    pub fn keep(&self, now: &[(u32, u64, String, String, String)]) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if !state.0 {
            return;
        }
        let waiting: Vec<Waiting> = now
            .iter()
            .filter_map(|(session, ask, act, repo, named)| {
                Some(Waiting {
                    chat: (self.id_of)(*session)?,
                    ask: *ask,
                    act: act.clone(),
                    repo: repo.clone(),
                    named: named.clone(),
                })
            })
            .take(MOST_WAITING)
            .collect();
        if waiting == state.1 {
            return;
        }
        match write(&self.root, self.file, &waiting) {
            Ok(()) => state.1 = waiting,
            Err(why) => tracing::warn!(
                "purlis: the record of the held acts that wait was not written ({why}); a \
                 restart would not tell their chats"
            ),
        }
    }
}

#[cfg(test)]
mod tests;
