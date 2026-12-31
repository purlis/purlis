// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **How a task waiting on its request learns that the request ended** (#10650, D4.2;
//! [`purlis_core::reopen::Owed::Waiting`]). One reader: the merge watch's closed list.
//!
//! - **The list, then one confirmation** ([`Reader`], told by [`crate::mergeseen`]). A request
//!   the list names, by its number, is confirmed by `Requests::state`, once however many tasks
//!   wait on it. Merged or closed, at any head and into any base, whoever closed it (#10467):
//!   its tasks end. By its number, never by its branch: a branch may have had several requests,
//!   and the newest of them says nothing of an older one that is open.
//! - **Nothing ends on a guess.** A list that failed, a confirmation that failed, and one that
//!   says the request is open leave the task waiting, and the confirmation is made again at the
//!   repo's next read. A request that left its merge queue is on no closed list, and one put in
//!   it is not either.
//! - **One a list named once is asked of until no task waits on it** (#10653): a confirmation may be
//!   older than the list, and a later list, of a page alone, may name the request no more. **At a
//!   launch each request a task already waited on is asked of once**, whatever the list says: it may
//!   have ended while the app was off. One that is open then is asked of again once a list names it.
//! - **The list is kept by number between reads**, so a task that starts to wait just after the
//!   read that named its request, whose next is `304`, is not left waiting.
//! - **The end** ([`ended`]): the task's record ends with its last report, its program is not
//!   started for it, and the chat that asked is told, where it is open.
//! - **What waits is told to the watch** ([`follow`], [`told_later`]), so it reads those repos
//!   with no window shown ([`crate::mergewatch::MergeWatches::waiting`]).
//!
//! `mergequeued` and the watch of merge asks read a request for its time in a queue, and end no
//! task.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, PoisonError, Weak};

use purlis_core::forge::ForgeError;
use purlis_core::forge::poll::WatchKey;
use purlis_core::forge::pr::{Closed, Polled, Pr, State};
use purlis_core::reopen::Owed;
use purlis_core::requestended::{self, How};

use crate::mergewatch::CloneAt;
use crate::planes::Held;

/// A task waiting on request `request` of clone `repo` of workspace `ws`, by its chat's number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Waits {
    pub ws: String,
    pub repo: String,
    pub task: u32,
    pub request: u64,
}

/// **A project's tasks that wait on a request**: its own in the app ([`OfAProject`]), a test's
/// otherwise.
pub(crate) trait Waiting: Send + Sync {
    /// The ones that wait now.
    fn waiting(&self) -> Vec<Waits>;

    /// The request of the repo at `path` that `one` waited on ended as `how`.
    fn ended(&self, one: &Waits, path: &str, how: How);

    /// The forge says the request `one` waits on is open, whatever was heard of it before.
    fn still_open(&self, _one: &Waits) {}

    /// Whether `one` waited before the app started, so its request may have ended meanwhile and
    /// be named by no list any more (#10653).
    fn waited_before(&self, _one: &Waits) -> bool {
        false
    }
}

fn lock<T>(held: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    held.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Request `number`, as `Requests::state` asks of it: by its number alone.
pub(crate) fn by_number(number: u64) -> Pr {
    Pr {
        number,
        url: String::new(),
    }
}

/// **What the closed lists say of the requests tasks wait on.**
#[derive(Default)]
pub(crate) struct Reader {
    repos: Mutex<BTreeMap<WatchKey, Listed>>,
}

/// What one repo's lists said.
#[derive(Default)]
struct Listed {
    /// The requests its last list named.
    closed: BTreeSet<u64>,
    /// The ones a list named that are not settled: read again though a later list, of a page
    /// alone, names them no more.
    unsettled: BTreeSet<u64>,
    /// The ones a list named, or a confirmation said ended, while a task waited on them: asked of
    /// again until none does, since a confirmation may be older than the list and a later list may
    /// name them no more (#10653). Never one asked of only because it waited before the app
    /// started, which no list named: open, it waits for a list (Q-M14). Not counted as left: the
    /// repo's next read is soon enough.
    named: BTreeSet<u64>,
    /// The ones that waited before the app started and have been asked of.
    asked_since: BTreeSet<u64>,
}

impl Reader {
    /// **`key`'s list was read as `polled`** while `waiting` wait on requests of its repo:
    /// `confirm` is asked once of each request that is named and waited on, and each task of
    /// one that ended is told. Answers how many are left to ask of next round.
    pub(crate) fn heard(
        &self,
        key: &WatchKey,
        polled: &Polled<Vec<Closed>>,
        waiting: Vec<(Arc<dyn Waiting>, Waits)>,
        confirm: &dyn Fn(u64) -> Result<State, ForgeError>,
    ) -> u32 {
        let asked: BTreeSet<u64> = {
            let mut repos = lock(&self.repos);
            let listed = repos.entry(key.clone()).or_default();
            if let Polled::Changed(list) = polled {
                listed.closed = list.iter().map(|one| one.number).collect();
            }
            listed.named = waiting
                .iter()
                .map(|(_, one)| one.request)
                .filter(|number| listed.closed.contains(number) || listed.named.contains(number))
                .collect();
            waiting
                .iter()
                .filter(|(project, one)| {
                    let number = &one.request;
                    listed.named.contains(number)
                        || listed.unsettled.contains(number)
                        || (!listed.asked_since.contains(number) && project.waited_before(one))
                })
                .map(|(_, one)| one.request)
                .collect()
        };
        let mut unsettled = BTreeSet::new();
        let mut said_ended = BTreeSet::new();
        for &number in &asked {
            // Asked outside the lock: it reaches the forge.
            let how = match confirm(number) {
                Ok(state) => How::of(&state),
                Err(why) => {
                    tracing::info!(
                        "purlis: whether request {number} of {} ended was not read, so its tasks \
                         wait on: {}",
                        purlis_core::shown::one_line(&key.path, 120),
                        purlis_core::shown::one_line(&why.to_string(), 200)
                    );
                    unsettled.insert(number);
                    continue;
                }
            };
            let Some(how) = how else {
                // Opened again since a list named it, an answer older than that list, or one no
                // list has named.
                for (project, one) in waiting.iter().filter(|(_, one)| one.request == number) {
                    project.still_open(one);
                }
                continue;
            };
            for (project, one) in waiting.iter().filter(|(_, one)| one.request == number) {
                project.ended(one, &key.path, how);
            }
            // One in a stop does not end now: kept until no task waits on it.
            said_ended.insert(number);
        }
        let left = u32::try_from(unsettled.len()).unwrap_or(u32::MAX);
        if let Some(listed) = lock(&self.repos).get_mut(key) {
            listed.asked_since.extend(asked.difference(&unsettled));
            listed.unsettled = unsettled;
            listed.named.extend(said_ended);
        }
        left
    }

    /// How many requests of `key`'s repo a list named that are left to ask of.
    pub(crate) fn unsettled(&self, key: &WatchKey) -> u32 {
        lock(&self.repos).get(key).map_or(0, |listed| {
            u32::try_from(listed.unsettled.len()).unwrap_or(u32::MAX)
        })
    }
}

/// **A held project's own waiting tasks**, held weakly: none once it is let go of.
pub(crate) struct OfAProject(pub(crate) Weak<Held>);

impl Waiting for OfAProject {
    fn waiting(&self) -> Vec<Waits> {
        self.0
            .upgrade()
            .map(|held| waiting_in(&held))
            .unwrap_or_default()
    }

    fn ended(&self, one: &Waits, path: &str, how: How) {
        if let Some(held) = self.0.upgrade() {
            ended(&held, one, path, how);
        }
    }

    fn still_open(&self, one: &Waits) {
        if let Some(held) = self.0.upgrade()
            && let Some(id) = held.chats().id_of(one.task)
        {
            held.tasks().request_open_again(&id);
        }
    }

    fn waited_before(&self, one: &Waits) -> bool {
        self.0.upgrade().is_some_and(|held| {
            held.chats()
                .id_of(one.task)
                .is_some_and(|id| held.tasks().has_waited_before(&id))
        })
    }
}

/// `held`'s tasks that wait on a request, each with the clone its dispatch record names. One
/// whose record names none waits on, and is found nowhere.
fn waiting_in(held: &Held) -> Vec<Waits> {
    held.chats()
        .waiting_on_requests()
        .into_iter()
        .filter_map(|(task, request)| {
            let place = crate::dispatches::running_for(held, task)?.place;
            Some(Waits {
                ws: place.workspace?,
                repo: place.worktree?.repo,
                task,
                request,
            })
        })
        .collect()
}

/// How a project tells the merge watch which of its clones a task waits on a request of.
pub(crate) type Tells = Arc<dyn Fn(BTreeSet<CloneAt>) + Send + Sync>;

/// **What the merge watch was last told waits in a project.**
#[derive(Default)]
pub(crate) struct Told {
    tells: Mutex<Option<Tells>>,
    /// The tasks and their requests it was told of, so nothing is read or told while they stand.
    last: Mutex<Vec<(u32, u64)>>,
}

/// `held`'s waiting tasks are told to the merge watch through `tells` from now on.
pub(crate) fn follow(held: &Held, tells: Tells) {
    let told = held.requests_told();
    *lock(&told.tells) = Some(tells);
    // Another was told what waits, not this one.
    lock(&told.last).clear();
    told_later(held);
}

/// **What waits in `held` may have moved**: where it did, the merge watch is told, on a thread
/// of its own, since this is called as a hook is heard and under a close's lock.
pub(crate) fn told_later(held: &Held) {
    if *lock(&held.requests_told().last) != held.chats().waiting_on_requests() {
        crate::dispatched::requests_told_later(held);
    }
}

/// Tells the merge watch what waits in `held` now.
pub(crate) fn told_now(held: &Held) {
    let told = held.requests_told();
    // Held to the end, so two threads tell in the order they read.
    let tells = lock(&told.tells);
    let Some(tells) = tells.as_ref() else {
        return;
    };
    loop {
        let now = held.chats().waiting_on_requests();
        lock(&told.last).clone_from(&now);
        let clones = waiting_in(held)
            .into_iter()
            .map(|one| CloneAt {
                plane: held.root().to_path_buf(),
                ws: one.ws,
                repo: one.repo,
            })
            .collect();
        tells(clones);
        // One that moved back to what was told last while this told it started no telling.
        if held.chats().waiting_on_requests() == now {
            return;
        }
    }
}

/// **The request of the repo at `path` that `one` waited on ended as `how`**: its task ends. Its
/// dispatch record ends with the last report it kept. Asleep or at rest, its program is ended,
/// or its place given up, with no wake; in a turn, it ends as that turn does, and may still send
/// that turn's report. The chat that asked is told, where it is open, or once a launch starts it.
/// Not as purlis quits, which keeps it, nor one being stopped or cancelled: what ends that one says
/// how its request ended, and one its stop leaves waiting is asked of again at the next read.
fn ended(held: &Held, one: &Waits, path: &str, how: How) {
    let (from, in_a_turn) = {
        // Under the lock a report is taken under: one it sends meanwhile lands first, or after.
        let _deciding = held.chats().deciding();
        let Some((from, request)) = crate::dispatched::waiting_on_its_request(held, one.task)
        else {
            return;
        };
        if request != one.request || held.chats().ending() {
            return;
        }
        let id = held.chats().id_of(one.task);
        if held.stopping().is_stopping(one.task) || held.stopping().is_cancelling(one.task) {
            // What ends it says that its request ended, and not that it is open (#10659).
            if let Some(id) = id {
                held.tasks().request_ended_in_a_stop(id, path, how);
            }
            return;
        }
        let record = crate::dispatches::running_for(held, one.task);
        let in_a_turn = crate::dispatched::wait_over(held, one.task);
        if let Some(record) = &record {
            crate::waitback::ended_as(held, &record.id, path, how);
        }
        let otherwise = requestended::in_place_of_a_report(request, path, how);
        crate::dispatches::wait_over(held, one.task, &otherwise);
        let word = requestended::Word {
            chat: one.task,
            id: id.clone(),
            task: held
                .chats()
                .shown_name(one.task)
                .unwrap_or_else(|| format!("chat {}", one.task)),
            request,
            repo: path.to_owned(),
            how,
        };
        match (record, id) {
            // It is told once it starts (#10659).
            (Some(record), Some(id)) if crate::waitback::not_back_yet(held, &from) => {
                crate::waitback::request_ended_unsaid(held, &record, &id, path, how);
            }
            _ => crate::dispatched::request_ended_word(held, &from, word),
        }
        crate::dispatched::told_no_more(held, one.task);
        let owed = if in_a_turn { Owed::Again } else { Owed::Sent };
        held.chats().owes(one.task, owed);
        (from, in_a_turn)
    };
    crate::waitback::write_told(held);
    tracing::info!(
        "purlis: request {} of {} ended, and with it the wait of task {}",
        one.request,
        purlis_core::shown::one_line(path, 120),
        one.task
    );
    held.tasks().open_no_more(&one.repo, one.request);
    // Its record has its report from here, and so may be given the files it changed.
    crate::dispatches::files_changed(held, one.task);
    crate::dispatched::request_ended(held, &from, one.task, in_a_turn);
    told_later(held);
}

#[cfg(test)]
mod tests;
