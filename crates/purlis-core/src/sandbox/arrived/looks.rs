// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **When a chat's folders are looked at**, in the process that runs the chat, the desktop app or
//! a runner's host (#10542): recorded as the chat starts ([`began`]) and looked at as each of its
//! turns ends ([`turn_ended`]), off the hook channel's thread, so a turn's end is never held up.
//!
//! **One look at a time, per chat.** A turn that ends while its chat's look runs asks for one more
//! after it: that one sees what the turn left, and any number of ends in between cost one look.

use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::sync::{Condvar, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use super::{BEGIN_WAITS_AT_MOST, Watched, begin_since};

/// **Chat `id` is starting**: what is in `watched` now is recorded before its program starts,
/// unless that takes longer than a start may wait. Then it is finished beside the chat's first
/// moments, and the start goes on: a very large folder must not hold a chat up. What the
/// chat makes meanwhile is not taken as there at its start ([`begin_since`]), and its
/// looks wait for the record ([`recorded`]). What can't be recorded is told to the log, and is
/// known to the chat's looks here ([`start_not_recorded`]).
pub fn began(root: &Path, id: &str, name: Option<&str>, watched: Watched) {
    let since = SystemTime::now();
    let (done, finished) = std::sync::mpsc::channel();
    let (root, thread_id, name) = (root.to_path_buf(), id.to_owned(), name.map(str::to_owned));
    let recording = Recording::of(id);
    let spawned = std::thread::Builder::new()
        .name("arrived-begin".to_owned())
        .spawn(move || {
            let _recording = recording;
            match begin_since(&root, &thread_id, name.as_deref(), &watched, since) {
                Ok(()) => {
                    not_recorded().remove(&thread_id);
                }
                Err(why) => {
                    tracing::warn!("purlis: chat {thread_id}'s folders were not recorded ({why})");
                    not_recorded().insert(thread_id.clone());
                }
            }
            let _ = done.send(());
        });
    match spawned {
        Ok(_) => {
            let _ = finished.recv_timeout(BEGIN_WAITS_AT_MOST);
        }
        Err(why) => {
            tracing::warn!("purlis: no thread to record chat {id}'s folders ({why})");
            not_recorded().insert(id.to_owned());
        }
    }
}

/// The chats whose last start in this process could not be recorded, by id.
fn not_recorded() -> std::sync::MutexGuard<'static, BTreeSet<String>> {
    static NOT_RECORDED: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
    NOT_RECORDED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether chat `id`'s last start here could not be recorded: a look then goes by an earlier
/// start's record, where there is one, and may leave out a folder the chat was given since.
pub fn start_not_recorded(id: &str) -> bool {
    not_recorded().contains(id)
}

/// The chats whose start is still recording their folders ([`began`]), by id.
static RECORDING: Mutex<Vec<String>> = Mutex::new(Vec::new());
static RECORDED: Condvar = Condvar::new();

/// One chat's start recording, until this is dropped: when its record is written, or it can't be.
struct Recording(String);

impl Recording {
    fn of(id: &str) -> Self {
        RECORDING
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(id.to_owned());
        Self(id.to_owned())
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        let mut recording = RECORDING.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(at) = recording.iter().position(|id| *id == self.0) {
            recording.swap_remove(at);
        }
        RECORDED.notify_all();
    }
}

/// How long a look waits for its chat's start to record ([`recorded`]): a walk held up past it,
/// on a filesystem that stopped answering, says so in the log, and the look goes on without.
const RECORD_WAITS_AT_MOST: Duration = Duration::from_secs(60);

/// **Once chat `id`'s start has recorded its folders**, or found it can't (#5555): a look before
/// then would find no record, and say nothing of what the chat's first moments made. Waited
/// for [`RECORD_WAITS_AT_MOST`] at most.
pub fn recorded(id: &str) {
    let recording = RECORDING.lock().unwrap_or_else(PoisonError::into_inner);
    let (_done, waited) = RECORDED
        .wait_timeout_while(recording, RECORD_WAITS_AT_MOST, |recording| {
            recording.iter().any(|one| one == id)
        })
        .unwrap_or_else(PoisonError::into_inner);
    if waited.timed_out() {
        tracing::warn!("purlis: chat {id}'s folders are still being recorded; looked without");
    }
}

/// What a chat's looks are at, by its id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Look {
    Running,
    AndOneMore,
}

static LOOKS: Mutex<Option<HashMap<String, Look>>> = Mutex::new(None);

/// Whether a look must start: `false` where one runs, which is told to go again.
fn asks_for_one(chat: &str) -> bool {
    let mut looks = LOOKS.lock().unwrap_or_else(PoisonError::into_inner);
    let looks = looks.get_or_insert_with(HashMap::new);
    match looks.get_mut(chat) {
        Some(look) => {
            *look = Look::AndOneMore;
            false
        }
        None => {
            looks.insert(chat.to_owned(), Look::Running);
            true
        }
    }
}

/// Whether another look is owed now one has ended; where none is, the chat has none running.
fn one_ended(chat: &str) -> bool {
    let mut looks = LOOKS.lock().unwrap_or_else(PoisonError::into_inner);
    let looks = looks.get_or_insert_with(HashMap::new);
    if looks.get(chat) == Some(&Look::AndOneMore) {
        looks.insert(chat.to_owned(), Look::Running);
        true
    } else {
        looks.remove(chat);
        false
    }
}

/// **A turn of chat `id` has ended**: `look` is run on a thread of its own, once the chat's start
/// has recorded its folders, and again for a turn that ended meanwhile.
pub fn turn_ended(id: &str, look: impl Fn() + Send + 'static) {
    if !asks_for_one(id) {
        return;
    }
    let chat = id.to_owned();
    let spawned = std::thread::Builder::new()
        .name("arrived-look".to_owned())
        .spawn(move || {
            loop {
                recorded(&chat);
                look();
                if !one_ended(&chat) {
                    return;
                }
            }
        });
    if let Err(why) = spawned {
        one_ended(id);
        tracing::warn!("purlis: no thread to look through chat {id}'s folders ({why})");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_look_waits_for_its_chats_start_to_record_and_no_other_chats() {
        let (chat, other) = ("01M6M3VNN8GNE85XEV3194WJE8", "01M6M3VNN8GNE85XEV3194WJE9");
        let recording = Recording::of(chat);
        let _other_still = Recording::of(other);
        let let_go = std::time::Instant::now() + Duration::from_millis(200);
        let start = std::thread::spawn(move || {
            std::thread::sleep(let_go.saturating_duration_since(std::time::Instant::now()));
            drop(recording);
        });
        recorded(chat);
        assert!(
            std::time::Instant::now() >= let_go,
            "looked before the record"
        );
        start.join().expect("the start");
        recorded(chat);
    }

    #[test]
    fn turns_that_end_while_a_look_runs_cost_one_more_look() {
        let chat = "01M6M3VNN8GNE85XEV3194WJE6";
        assert!(asks_for_one(chat), "the first starts one");
        assert!(!asks_for_one(chat), "one runs");
        assert!(!asks_for_one(chat), "and still only one more");
        assert!(one_ended(chat), "the one more");
        assert!(!one_ended(chat), "and no other");
        assert!(asks_for_one(chat), "none runs now");
        assert!(!one_ended(chat));
    }
}
