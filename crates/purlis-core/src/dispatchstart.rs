// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A dispatch's start, asked again, starts one task** (#8264, #7593).
//!
//! A busy app can take longer to start a chat than the asking command waits. Before this, the
//! command said "cannot say whether the chat started" and the dispatcher had to guess: dispatch
//! again and maybe start the task twice, or not and maybe start it never.
//!
//! So a dispatch carries a **start token** ([`token`]), which the command derives from what it
//! asks: the asking chat, the persona, the task's name, the brief and where it runs. The same
//! dispatch from the same chat carries the same token, whether the command asks again on its
//! own (it does, until the app answers or its patience runs out) or the dispatcher runs it
//! again. The app keeps what it answered each token ([`Starts`]): a token it is still starting
//! is waited on, and one it answered is answered the same way, so the task starts once and
//! every ask of it hears for certain whether it did.
//!
//! **What is kept, and for how long.** The app says how long each answer is kept
//! ([`Starting::answered`]): a task that started, for [`KEPT_FOR`]; a hold or a wait on memory,
//! for [`ANSWERED_AGAIN_FOR`], so a try asked just after is not held a second time (#8339); a
//! refusal not at all, since asking again may answer otherwise. **Whatever it is, every ask
//! already waiting on the start is handed it**, so none of them starts the dispatch again. The
//! tokens are kept by the asking chat's number, so one chat's token says nothing of another's,
//! and at most [`MOST_KEPT`] of them, the oldest let go first. They are kept in the app's memory
//! only: an app started since has none.

use std::collections::HashMap;
use std::sync::{Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// How long the app keeps what it answered a start token: a dispatch run again within it is
/// answered with the task it started, not started again.
pub const KEPT_FOR: Duration = Duration::from_secs(30 * 60);

/// How long a hold or a wait on memory is answered again for its token (#8339): long enough
/// for every try of one run of the command, which asks again within seconds, and short enough
/// that a dispatch run again after the person answered the hold is decided again.
pub const ANSWERED_AGAIN_FOR: Duration = Duration::from_secs(60);

/// How long an answer, however briefly kept, stays for the asks that waited on its start to
/// read it: a woken ask takes the lock again after others may have, and one of them must not
/// let the answer go first.
const HANDED_TO_WAITERS_FOR: Duration = Duration::from_secs(10);

/// The most start tokens the app keeps at once.
pub const MOST_KEPT: usize = 1024;

/// How long an ask waits on a start of the same token that is still under way, at most.
pub const A_START_IS_WAITED_ON_FOR: Duration = Duration::from_secs(5 * 60);

/// What a start token is derived from: everything a dispatch asks that decides what starts.
pub struct Asked<'a> {
    pub chat: u32,
    pub to: Option<&'a str>,
    pub name: &'a str,
    pub brief: &'a str,
    pub profile: Option<&'a str>,
    pub place: Option<&'a str>,
    pub long: bool,
    pub runs_on: Option<&'a str>,
}

/// **The start token of a dispatch**: 32 hex digits of a SHA-256 over what it asks, each part
/// length-prefixed so no two dispatches run together into one.
pub fn token(asked: &Asked<'_>) -> String {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    hash.update(b"purlis dispatch start v1\n");
    let chat = asked.chat.to_string();
    let long = if asked.long { "long" } else { "" };
    for part in [
        Some(chat.as_str()),
        asked.to,
        Some(asked.name),
        Some(asked.brief),
        asked.profile,
        asked.place,
        Some(long),
        asked.runs_on,
    ] {
        match part {
            Some(part) => {
                hash.update(b"+");
                hash.update(part.len().to_string().as_bytes());
                hash.update(b":");
                hash.update(part.as_bytes());
            }
            None => hash.update(b"-"),
        }
    }
    let digest = hash.finalize();
    digest[..16].iter().map(|b| format!("{b:02x}")).collect()
}

/// Whether a token is one [`token`] could have made: what the app keeps nothing under
/// otherwise.
pub fn well_formed(token: &str) -> bool {
    token.len() == 32 && token.bytes().all(|b| b.is_ascii_hexdigit())
}

enum Entry<A> {
    /// Being started now.
    Starting,
    /// Answered, at this instant, kept for so long for a new ask of the token.
    Answered(A, Instant, Duration),
}

/// **What the app answered each start token** (see the module): `A` is its answer.
pub struct Starts<A> {
    kept: Mutex<HashMap<(u32, String), Entry<A>>>,
    changed: Condvar,
}

impl<A> Default for Starts<A> {
    fn default() -> Self {
        Self {
            kept: Mutex::new(HashMap::new()),
            changed: Condvar::new(),
        }
    }
}

/// What [`Starts::begin`] found for a token.
pub enum Begun<'a, A> {
    /// Nothing: this ask starts it, and says what it answered with [`Starting::answered`].
    Fresh(Starting<'a, A>),
    /// The answer an earlier ask of the same token had: this one is answered the same.
    Known(A),
    /// An earlier ask of the same token is still starting it, past
    /// [`A_START_IS_WAITED_ON_FOR`].
    StillStarting,
}

/// A start under way: its token is marked as being started until it is answered, or until this
/// is dropped unanswered, which lets the token go, so a start that failed on the way is never
/// waited on.
pub struct Starting<'a, A> {
    starts: &'a Starts<A>,
    key: Option<(u32, String)>,
}

impl<A: Clone> Starts<A> {
    /// **Begins chat `chat`'s start of `token`**, or finds what an earlier ask of it was
    /// answered, waiting at most `patience` for one still under way.
    pub fn begin(&self, chat: u32, token: &str, patience: Duration) -> Begun<'_, A> {
        let key = (chat, token.to_owned());
        let until = Instant::now() + patience;
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        // Whether this ask waited on a start of the token: then any answer found after is that
        // start's, and is this ask's, however briefly it is kept.
        let mut waited = false;
        loop {
            let now = Instant::now();
            match kept.get(&key) {
                Some(Entry::Answered(answer, at, kept_for))
                    if waited || now.duration_since(*at) < *kept_for =>
                {
                    return Begun::Known(answer.clone());
                }
                Some(Entry::Starting) => {
                    waited = true;
                    let Some(left) = until.checked_duration_since(now).filter(|d| !d.is_zero())
                    else {
                        return Begun::StillStarting;
                    };
                    kept = self
                        .changed
                        .wait_timeout(kept, left)
                        .unwrap_or_else(PoisonError::into_inner)
                        .0;
                }
                Some(Entry::Answered(..)) | None => {
                    let_go_of_the_oldest(&mut kept, now);
                    kept.insert(key.clone(), Entry::Starting);
                    return Begun::Fresh(Starting {
                        starts: self,
                        key: Some(key),
                    });
                }
            }
        }
    }
}

impl<A> Starts<A> {
    /// **What became of a held start** (#8412): chat `chat`'s dispatch of `token`, held for
    /// the person or waiting on memory, has now been answered `answer`, kept for `kept_for`
    /// as a start's answer is. A task it started is kept as any start is, so the same
    /// dispatch run again finds it. A start of the token under way now is left to answer
    /// for itself.
    pub fn record(&self, chat: u32, token: &str, answer: A, kept_for: Duration) {
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        let key = (chat, token.to_owned());
        if matches!(kept.get(&key), Some(Entry::Starting)) {
            return;
        }
        let now = Instant::now();
        let_go_of_the_oldest(&mut kept, now);
        kept.insert(key, Entry::Answered(answer, now, kept_for));
    }

    /// **A held start was decided and started nothing** (#8412): the person kept it blocked,
    /// it was refused once decided again, or it waited on memory past the bound. What its
    /// token was answered goes, so the same dispatch run again is decided afresh. A start of
    /// the token under way now is left alone, and so is an answer `started` says started a
    /// task: a run of the same dispatch since may have started it, and that start is what the
    /// token answers for as long as any start's answer is kept, so it is never started twice.
    pub fn forget(&self, chat: u32, token: &str, started: impl Fn(&A) -> bool) {
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        let key = (chat, token.to_owned());
        if matches!(kept.get(&key), Some(Entry::Answered(answer, ..)) if !started(answer)) {
            kept.remove(&key);
        }
    }
}

/// Makes room for one more: every answer past how long it is kept (and past
/// [`HANDED_TO_WAITERS_FOR`]) is let go, and then, while [`MOST_KEPT`] are kept still, the
/// oldest answer.
fn let_go_of_the_oldest<A>(kept: &mut HashMap<(u32, String), Entry<A>>, now: Instant) {
    kept.retain(|_, entry| match entry {
        Entry::Answered(_, at, kept_for) => {
            now.duration_since(*at) < (*kept_for).max(HANDED_TO_WAITERS_FOR)
        }
        Entry::Starting => true,
    });
    while kept.len() >= MOST_KEPT {
        let oldest = kept
            .iter()
            .filter_map(|(key, entry)| match entry {
                Entry::Answered(_, at, _) => Some((key.clone(), *at)),
                Entry::Starting => None,
            })
            .min_by_key(|(_, at)| *at)
            .map(|(key, _)| key);
        match oldest {
            Some(key) => {
                kept.remove(&key);
            }
            // Every one kept is being started now: one more is kept beside them.
            None => break,
        }
    }
}

impl<A> Starting<'_, A> {
    /// **The start was answered `answer`**: answered again to a new ask of its token for
    /// `kept_for` (zero for none), and handed to every ask waiting on it, which is woken.
    pub fn answered(mut self, answer: A, kept_for: Duration) {
        let Some(key) = self.key.take() else {
            return;
        };
        let mut kept = self
            .starts
            .kept
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        kept.insert(key, Entry::Answered(answer, Instant::now(), kept_for));
        drop(kept);
        self.starts.changed.notify_all();
    }
}

impl<A> Drop for Starting<'_, A> {
    fn drop(&mut self) {
        let Some(key) = self.key.take() else {
            return;
        };
        self.starts
            .kept
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&key);
        self.starts.changed.notify_all();
    }
}

#[cfg(test)]
mod tests;
