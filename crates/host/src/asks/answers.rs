// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The answers a host was given, each by the id its client made** (#9756, ADR 0135 §4): what
//! makes an answer sent twice land once.
//!
//! **An id is written before anything is done for it.** The host writes that it begins on an
//! answer, durably, then has it carried out, then writes what came of it. An id written as begun
//! with no outcome, as the next host finds it after a crash, is *not known*: the person looks
//! before answering again, and nothing is done a second time.
//!
//! **One file, [`ASK_ANSWERS`], in the host's own folder**, which every chat's sandbox denies
//! reading and writing: JSON Lines, `0600`, its first line the store's own id and the key its
//! digests are made with. It holds ids, the scope each came from, outcomes, times
//! and a keyed digest of each answer's words, never the words. An id is kept for [`KEPT_FOR_SECS`]; an answer older than a day is
//! refused as too old, so no id is forgotten while it could still be acted on.
//!
//! **The store has an id of its own**, which an answer names. A file that is missing, or that
//! cannot be read whole, is a new store with a new id, so an answer made before it is never run
//! against a store that has forgotten it. Only a torn last line is passed over: a line is
//! flushed before anything is done for it, so nothing was.

use std::collections::HashMap;
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use hmac::{KeyInit as _, Mac as _};
use purlis_session_protocol::asks::AskOutcome;

/// The store's file in the host's own folder.
pub const ASK_ANSWERS: &str = "ask-answers.jsonl";

/// How long an answer's id and outcome are kept: 7 days.
pub(crate) const KEPT_FOR_SECS: u64 = 7 * 24 * 60 * 60;

/// How long an id is kept whatever else is kept: past it, an answer is too old to act on.
const NEVER_FORGOTTEN_WITHIN_SECS: u64 = 25 * 60 * 60;

/// The most ids kept at once. Past it the oldest go early, and where none is old enough to go,
/// a new answer is refused.
const MOST_KEPT: usize = 20_000;

/// The most ids kept of one client's answers, so no client's leave the others' no room: past it
/// its own oldest go early, as past [`MOST_KEPT`].
const MOST_OF_A_CLIENT: usize = MOST_KEPT / 4;

/// The most of the file a host reads: one larger is not one this host wrote. Above twice the
/// most that is kept, each outcome's words cut ([`crate::asks::MOST_WORDS`]).
const READ_AT_MOST: u64 = 64 * 1024 * 1024;

/// How large the file grows at least before it is written again with only what is still kept:
/// and never before it is twice what it was when last written whole, so however much is kept,
/// the whole is written once in thousands of answers and never for each.
const REWRITTEN_PAST: u64 = 4 * 1024 * 1024;

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
enum Line {
    /// The store: its id, and the key of its digests. The first line.
    Store { id: String, key: String },
    /// The answer `action` is begun on.
    Began {
        action: String,
        by: String,
        words: String,
        at: u64,
    },
    /// What the answer `action` came to.
    Ended {
        action: String,
        by: String,
        words: String,
        at: u64,
        outcome: AskOutcome,
    },
}

/// An answer, as the store names it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Named<'a> {
    /// The id its client made.
    pub(crate) action: &'a str,
    /// The client that made it, by its scope's word.
    pub(crate) by: &'a str,
    /// The digest of its words ([`Answers::words`]).
    pub(crate) words: &'a str,
}

/// One id kept.
#[derive(Debug, Clone)]
struct One {
    by: String,
    words: String,
    at: u64,
    /// None while it is begun and not ended.
    outcome: Option<AskOutcome>,
}

/// What the store has of an id.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Known {
    /// Nothing: it is new.
    New,
    /// The same answer ended so.
    Ended(AskOutcome),
    /// The same answer was begun, and what came of it was never written.
    Begun,
    /// The id was used for another answer.
    ForOthers,
}

struct Kept {
    id: String,
    key: String,
    ones: HashMap<String, One>,
    file: Option<File>,
    /// How long the file is, and how long it was when last written whole.
    bytes: u64,
    whole: u64,
}

/// The answers a host keeps.
pub(crate) struct Answers {
    /// The host's own folder, where [`ASK_ANSWERS`] is; none for a host kept in memory only (a
    /// test's).
    folder: Option<PathBuf>,
    kept: Mutex<Kept>,
}

impl Answers {
    /// Answers kept in memory only.
    pub(crate) fn in_memory() -> Self {
        Self {
            folder: None,
            kept: Mutex::new(a_new_store()),
        }
    }

    /// The answers kept in `folder`, as they were left there at `now`: a new store where there
    /// is none, or none that can be read whole.
    pub(crate) fn kept_in(folder: &Path, now: u64) -> Self {
        let path = folder.join(ASK_ANSWERS);
        let kept = match purlis_same_user::read_private_file_at_most(&path, READ_AT_MOST) {
            Ok(said) => read(&said).unwrap_or_else(|| {
                crate::say(
                    "the answers kept to your chats' asks could not be read whole, so a new \
                     store is begun; an answer made before it is not carried out",
                );
                a_new_store()
            }),
            Err(why) if why.kind() == std::io::ErrorKind::NotFound => a_new_store(),
            Err(why) => {
                crate::say(&format!(
                    "the answers kept to your chats' asks could not be read ({why}), so a new \
                     store is begun; an answer made before it is not carried out"
                ));
                a_new_store()
            }
        };
        let answers = Self {
            folder: Some(folder.to_path_buf()),
            kept: Mutex::new(kept),
        };
        {
            let mut kept = answers.kept();
            forget(&mut kept, now);
            // Written whole, so nothing is appended behind a torn line. Where it cannot be,
            // the next answer tries again, and is refused where it still cannot.
            if let Err(why) = answers.write_whole(&mut kept) {
                crate::say(&format!(
                    "the answers to your chats' asks cannot be kept ({why})"
                ));
            }
        }
        answers
    }

    /// When the newest of them was kept.
    pub(crate) fn newest(&self) -> Option<u64> {
        self.kept().ones.values().map(|one| one.at).max()
    }

    /// The store's own id.
    pub(crate) fn id(&self) -> String {
        self.kept().id.clone()
    }

    /// **The keyed digest of an answer's `words`**: what tells the same answer sent again from
    /// another under its id.
    pub(crate) fn words(&self, words: &[&str]) -> String {
        let key = self.kept().key.clone();
        let mut mac = hmac::Hmac::<sha2::Sha256>::new_from_slice(key.as_bytes())
            .expect("HMAC takes a key of any length");
        for word in words {
            // Each with its length first, so no two lists of words read as one.
            mac.update(&(word.len() as u64).to_be_bytes());
            mac.update(word.as_bytes());
        }
        hex(&mac.finalize().into_bytes())
    }

    /// What is kept of `answer`.
    pub(crate) fn known(&self, answer: Named<'_>) -> Known {
        known(&self.kept(), answer)
    }

    /// **Begins on `answer` at `now`**: [`Known::New`] once it is on disk, and anything else
    /// where the id is kept already. Refused, with nothing begun, where it cannot be written.
    pub(crate) fn begin(&self, answer: Named<'_>, now: u64) -> std::io::Result<Known> {
        let mut kept = self.kept();
        let known = known(&kept, answer);
        if known != Known::New {
            return Ok(known);
        }
        self.keep(&mut kept, answer, now, None)?;
        Ok(Known::New)
    }

    /// **`answer` ended as `outcome`** at `now`, begun or refused before anything was done. One
    /// whose outcome cannot be written is said, and stays as it was on disk: begun, and so not
    /// known to a later host, or never kept.
    pub(crate) fn end(&self, answer: Named<'_>, now: u64, outcome: &AskOutcome) {
        // What an ask now shows is the ask's, not the answer's: it is read again when asked.
        let outcome = match outcome {
            AskOutcome::Changed { .. } => AskOutcome::Changed { ask: None },
            other => other.clone(),
        };
        let mut kept = self.kept();
        if let Err(why) = self.keep(&mut kept, answer, now, Some(outcome)) {
            crate::say(&format!(
                "what came of an answer to a chat's ask could not be kept ({why})"
            ));
        }
    }

    fn keep(
        &self,
        kept: &mut Kept,
        Named { action, by, words }: Named<'_>,
        now: u64,
        outcome: Option<AskOutcome>,
    ) -> std::io::Result<()> {
        // What goes early here goes from the file when that is next written whole.
        if !kept.ones.contains_key(action) && !has_room(kept, by, now) {
            return Err(std::io::Error::other(
                "more answers came in a day than are kept",
            ));
        }
        let one = One {
            by: by.to_owned(),
            words: words.to_owned(),
            at: now,
            outcome,
        };
        if self.folder.is_some() {
            let most = REWRITTEN_PAST.max(kept.whole.saturating_mul(2));
            if kept.bytes > most || kept.file.is_none() {
                forget(kept, now);
                self.write_whole(kept)?;
            }
            let line = line_of(action, &one)?;
            let Some(file) = kept.file.as_mut() else {
                return Err(std::io::Error::other("its file is not open"));
            };
            if let Err(why) = file.write_all(&line).and_then(|()| file.sync_data()) {
                // Part of a line may be there: the file is written whole before the next one.
                kept.file = None;
                return Err(why);
            }
            kept.bytes += line.len() as u64;
        }
        kept.ones.insert(action.to_owned(), one);
        Ok(())
    }

    /// The whole store written again in one rename, and opened to append to.
    fn write_whole(&self, kept: &mut Kept) -> std::io::Result<()> {
        let Some(folder) = &self.folder else {
            return Ok(());
        };
        kept.file = None;
        let mut whole = one_line(&Line::Store {
            id: kept.id.clone(),
            key: kept.key.clone(),
        })?;
        for (action, one) in &kept.ones {
            whole.extend_from_slice(&line_of(action, one)?);
        }
        let opened = purlis_same_user::PrivateDirectory::open(folder)?;
        opened.replace_file(ASK_ANSWERS, &whole)?;
        kept.file = Some(opened.append_file(ASK_ANSWERS)?);
        kept.bytes = whole.len() as u64;
        kept.whole = kept.bytes;
        Ok(())
    }

    fn kept(&self) -> MutexGuard<'_, Kept> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn known(kept: &Kept, answer: Named<'_>) -> Known {
    match kept.ones.get(answer.action) {
        None => Known::New,
        Some(one) if one.words != answer.words => Known::ForOthers,
        Some(One {
            outcome: Some(outcome),
            ..
        }) => Known::Ended(outcome.clone()),
        Some(_) => Known::Begun,
    }
}

/// Lets go of what was kept past [`KEPT_FOR_SECS`], and, while too much is kept, of the oldest
/// past [`NEVER_FORGOTTEN_WITHIN_SECS`].
fn forget(kept: &mut Kept, now: u64) {
    kept.ones
        .retain(|_, one| now.saturating_sub(one.at) < KEPT_FOR_SECS);
    if kept.ones.len() >= MOST_KEPT {
        kept.ones
            .retain(|_, one| now.saturating_sub(one.at) < NEVER_FORGOTTEN_WITHIN_SECS);
    }
}

/// Whether there is room for one more of `by`'s answers, once the oldest past
/// [`NEVER_FORGOTTEN_WITHIN_SECS`] went to make some.
fn has_room(kept: &mut Kept, by: &str, now: u64) -> bool {
    let of_the_client = |kept: &Kept| kept.ones.values().filter(|one| one.by == by).count();
    if of_the_client(kept) >= MOST_OF_A_CLIENT {
        kept.ones.retain(|_, one| {
            one.by != by || now.saturating_sub(one.at) < NEVER_FORGOTTEN_WITHIN_SECS
        });
        if of_the_client(kept) >= MOST_OF_A_CLIENT {
            return false;
        }
    }
    if kept.ones.len() >= MOST_KEPT {
        forget(kept, now);
    }
    kept.ones.len() < MOST_KEPT
}

fn a_new_store() -> Kept {
    let mut key = [0u8; 32];
    getrandom::fill(&mut key).expect("the system's random source");
    Kept {
        id: ulid::Ulid::generate().to_string(),
        key: hex(&key),
        ones: HashMap::new(),
        file: None,
        bytes: 0,
        whole: 0,
    }
}

/// The store `said` is, or none where a line of it but a torn last one cannot be read.
fn read(said: &str) -> Option<Kept> {
    let torn = !said.ends_with('\n');
    let mut lines: Vec<&str> = said.lines().collect();
    if torn {
        lines.pop();
    }
    let mut lines = lines.into_iter();
    let Ok(Line::Store { id, key }) = serde_json::from_str(lines.next()?) else {
        return None;
    };
    let mut ones = HashMap::new();
    for line in lines {
        let (action, one) = match serde_json::from_str(line).ok()? {
            Line::Store { .. } => return None,
            Line::Began {
                action,
                by,
                words,
                at,
            } => (
                action,
                One {
                    by,
                    words,
                    at,
                    outcome: None,
                },
            ),
            Line::Ended {
                action,
                by,
                words,
                at,
                outcome,
            } => (
                action,
                One {
                    by,
                    words,
                    at,
                    outcome: Some(outcome),
                },
            ),
        };
        ones.insert(action, one);
    }
    Some(Kept {
        id,
        key,
        ones,
        file: None,
        bytes: said.len() as u64,
        whole: 0,
    })
}

fn line_of(action: &str, one: &One) -> std::io::Result<Vec<u8>> {
    let action = action.to_owned();
    let (by, words, at) = (one.by.clone(), one.words.clone(), one.at);
    one_line(&match one.outcome.clone() {
        None => Line::Began {
            action,
            by,
            words,
            at,
        },
        Some(outcome) => Line::Ended {
            action,
            by,
            words,
            at,
            outcome,
        },
    })
}

fn one_line(line: &Line) -> std::io::Result<Vec<u8>> {
    let mut said = serde_json::to_vec(line).map_err(std::io::Error::other)?;
    said.push(b'\n');
    Ok(said)
}

/// `bytes` in lowercase hex.
pub(crate) fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut said, byte| {
        let _ = write!(said, "{byte:02x}");
        said
    })
}

#[cfg(test)]
#[path = "answers_tests.rs"]
mod tests;
