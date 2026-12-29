// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A task waiting on its request, across a restart, and a Resume of the chat that asked for it**
//! (#10653).
//!
//! What the core decides of each waiting task at a launch
//! ([`purlis_core::dispatchrestart::at_launch_where`]) is finished here: one the launch could not
//! start waits asleep, one nothing can resume ends, and a tell that waited for room goes out.
//!
//! **The chats above it are told of each end once, whatever ended first.** purlis's words are kept
//! until a turn has read them ([`crate::dispatched::words_kept`]), so an unread one is told after
//! the restart ([`words_back`]). A dispatch record that ended with nothing said of it ended as the
//! app went, and is said by the next launch ([`tell_what_ended`]).

use purlis_core::dispatchrecord::{
    self, ABOVE_MAX_HOPS, ChatRef, Mode, Record, lineage_of, same_chat,
};
use purlis_core::dispatchrestart::AtLaunch;
use purlis_core::reopen::Owed;
use purlis_core::waitingwords::{self, Became, WaitWord};

use crate::planes::Held;

/// The most requests a chat that came back is told of, the newest.
const MOST_TOLD: usize = 16;

/// A request a task of a chat opened, still open as far as purlis knows: what the window says of
/// a chat that came back.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub(crate) struct RequestOpen {
    /// The repo it is of, by its folder in the workspace, where the dispatch says one.
    pub repo: Option<String>,
    pub request: u32,
}

/// Chat `chat` by its id alone, as a dispatch record names it.
fn by_id(id: &str) -> ChatRef {
    ChatRef {
        id: Some(id.to_owned()),
        ..ChatRef::default()
    }
}

/// **The waiting tasks `launch` left out end** with the last report each sent: nothing could start
/// one again. Before anything else settles, under the lock a report is delivered under.
fn end_the_left_out(held: &Held, launch: &AtLaunch, records: &[Record]) {
    let _deciding = held.chats().deciding();
    let now = jiff::Timestamp::now();
    for chat in &launch.waits_ended {
        let Some(id) = chat.identity.id.as_deref() else {
            continue;
        };
        let me = by_id(id);
        for record in records
            .iter()
            .filter(|record| record.running() && same_chat(&record.worker.chat, &me))
        {
            let request = record.waits.as_ref().map_or(0, |waits| waits.request);
            let said = waitingwords::reported_and_waited_on(request);
            if let Err(why) = dispatchrecord::wait_over(held.root(), &record.id, &said, None, now) {
                tracing::warn!(
                    "purlis: a waiting task that did not come back was not ended ({why})"
                );
            }
        }
        if let Some(number) = chat.number {
            purlis_core::handback::orphan(held.root(), number);
            purlis_core::dispatchtalk::forget(held.root(), number);
        }
    }
}

/// **`launch`'s waiting tasks are back, or are not** (#10653): called once every chat it brings
/// back was tried, and before what else it owes its tasks is settled. `aside` are the chats it
/// holds for the person to start, which are no refused start.
pub(crate) fn back(held: &Held, launch: &AtLaunch, records: &[Record], aside: &[String]) {
    for open in held.chats().open_now() {
        words_back(held, open.session);
    }
    end_the_left_out(held, launch, records);
    let mut refused = Vec::new();
    for one in held.chats().waiting_to_start() {
        let Some(id) = one.chat.identity.id else {
            continue;
        };
        if launch.waits(&id)
            && !aside.contains(&id)
            && let Some(task) = held.chats().refused_waits_asleep(&id)
        {
            tracing::info!(
                "purlis: waiting task {task} could not be started ({}), so it waits asleep",
                purlis_core::shown::one_line(&one.why, 200)
            );
            let by = crate::hibernation::By::HostCrash;
            held.hibernated()
                .asleep(task, by, held.chats().own_now(task));
            refused.push(task);
        }
    }
    let mut asleep = Vec::new();
    for (task, _) in held.chats().waiting_on_requests() {
        let Some(id) = held.chats().id_of(task) else {
            continue;
        };
        if launch.waits(&id) {
            if held.hibernated().of(task).is_some() {
                // Not among the chats that started, so the ledger has not been told of it.
                crate::dispatched::brought_back(held, task, records, None);
            }
            held.tasks().waited_before(&id);
            if !refused.contains(&task) {
                asleep.push(task);
            }
        } else if dispatchrecord::latest_for(held.root(), &by_id(&id))
            .is_some_and(|record| !record.running())
        {
            // Its record ended as the app went, and its asking chat is not in the record of what
            // was open: it is back as the chat it was, and waits on nothing.
            held.chats().owes(task, Owed::Sent);
        }
    }
    crate::dispatched::room_again(held, &asleep);
    for task in refused {
        crate::dispatched::program_stopped(held, task, Vec::new());
    }
    for open in held.chats().open_now() {
        if let Some(id) = held.chats().id_of(open.session) {
            let left = left_open(records, &id)
                .into_iter()
                .filter(|record| record.running());
            held.tasks()
                .left_open(open.session, left.filter_map(as_drawn).collect());
        }
    }
    crate::requestends::told_later(held);
}

/// **Chat `session` is back from a restart**: purlis's words of its waiting tasks that no turn of
/// it had read are its again, and it is typed its line for them.
pub(crate) fn words_back(held: &Held, session: u32) {
    if crate::dispatched::words_back(held, session) {
        crate::dispatched::told_or_settled(held, session);
    }
}

/// **The dispatches among `records`, read as `launch` began, whose wait ended with nothing said of
/// it**: those that had ended, and those of the tasks it does not bring back. Only these, so a wait
/// that ends while the launch goes on is said by what ends it.
pub(crate) fn ended_unsaid(launch: &AtLaunch, records: &[Record]) -> Vec<String> {
    let comes_back = |id: &str| {
        launch
            .back
            .chats
            .iter()
            .any(|chat| chat.identity.id.as_deref() == Some(id))
    };
    records
        .iter()
        .filter(|record| record.waits.as_ref().is_some_and(|waits| !waits.end_told))
        .filter(|record| {
            !record.running() || !record.worker.chat.id.as_deref().is_some_and(comes_back)
        })
        .map(|record| record.id.clone())
        .collect()
}

/// **The end of the wait of each of the dispatches `ids` is said, once** (#10653): to the nearest
/// open chat above the task, unless a word it has not read says so already. One whose chats above
/// have not started yet is left for them ([`crate::restored::retrying`]). With nobody left above
/// it there is nobody to tell: a Resume of the chat that asked is told of its request
/// ([`resumed`]).
pub(crate) fn tell_what_ended(held: &Held, ids: Vec<String>) {
    let not_back = held.chats().not_back();
    let mut later = Vec::new();
    for record in ids
        .iter()
        .filter_map(|id| dispatchrecord::read(held.root(), id))
    {
        let Some(waits) = record.waits.as_ref().filter(|waits| !waits.end_told) else {
            continue;
        };
        let Some(id) = record.worker.chat.id.as_deref() else {
            continue;
        };
        if record.running() {
            continue;
        }
        // What was queued for it reaches nobody.
        crate::dispatched::never_woken(held, id);
        let chain = lineage_of(held.root(), id, ABOVE_MAX_HOPS).asked_by();
        let above = chain
            .iter()
            .find_map(|up| held.chats().session_of_id(&up.id));
        let (chat, name) = (record.worker.chat.chat, crate::finished::name_of(&record));
        match above {
            Some(above) => {
                let said =
                    held.tasks()
                        .ledger()
                        .talk
                        .says_wait_over(above, chat, &name, waits.request);
                if !said {
                    let word = WaitWord {
                        chat,
                        task: name,
                        request: waits.request,
                        repo: repo_of(&record),
                        became: Became::EndedAtARestart,
                    };
                    crate::waitends::leave_word(held, above, word);
                    crate::dispatched::told_or_settled(held, above);
                }
            }
            None if chain
                .iter()
                .any(|up| not_back.iter().any(|(id, _)| *id == up.id)) =>
            {
                later.push(record.id.clone());
                continue;
            }
            None => {}
        }
        end_told(held, &record.id, false);
    }
    held.tasks().unsaid(later);
}

/// The wait of the task whose dispatch record is `id` is over, and that was said; `request_ended`
/// where its request merged or closed.
pub(crate) fn end_told(held: &Held, id: &str, request_ended: bool) {
    if let Err(why) = dispatchrecord::wait_end_told(held.root(), id, request_ended) {
        tracing::warn!("purlis: that a task's wait is over was not written down ({why})");
    }
}

/// [`end_told`], of the task chat `me`, by its newest dispatch.
pub(crate) fn end_told_of(held: &Held, me: &ChatRef, request_ended: bool) {
    if let Some(record) = dispatchrecord::latest_for(held.root(), me) {
        end_told(held, &record.id, request_ended);
    }
}

fn repo_of(record: &Record) -> Option<String> {
    record.place.worktree.as_ref().map(|tree| tree.repo.clone())
}

fn as_drawn(record: &Record) -> Option<RequestOpen> {
    Some(RequestOpen {
        repo: repo_of(record),
        request: u32::try_from(record.waits.as_ref()?.request).ok()?,
    })
}

/// The newest dispatches among `records` that the chat with id `asker` asked for and that left a
/// request open, one for each request, oldest first.
fn left_open<'a>(records: &'a [Record], asker: &str) -> Vec<&'a Record> {
    let mut seen = std::collections::HashSet::new();
    let mut left: Vec<&Record> = records
        .iter()
        .rev()
        .filter(|record| {
            record.mode == Mode::Task && record.asker.chat.id.as_deref() == Some(asker)
        })
        .filter(|record| {
            record.waits.as_ref().is_some_and(|waits| {
                !waits.request_ended && seen.insert((repo_of(record), waits.request))
            })
        })
        .take(MOST_TOLD)
        .collect();
    left.reverse();
    left
}

/// **Chat `session` resumes the chat with id `source`** (R-094): it is told, for its next turn, of
/// each request a task of that chat opened that did not merge or close while the task waited, and
/// the window says them where it says the chat was resumed.
pub(crate) fn resumed(held: &Held, session: u32, source: &str) {
    held.tasks().back_again(source);
    let records = dispatchrecord::list(held.root());
    let left = left_open(&records, source);
    if left.is_empty() {
        return;
    }
    for record in &left {
        let word = WaitWord {
            chat: record.worker.chat.chat,
            task: crate::finished::name_of(record),
            request: record.waits.as_ref().map_or(0, |waits| waits.request),
            repo: repo_of(record),
            became: Became::LeftOpen {
                waits: record.running(),
            },
        };
        crate::waitends::leave_word(held, session, word);
    }
    held.tasks()
        .left_open(session, left.into_iter().filter_map(as_drawn).collect());
    crate::dispatched::told_or_settled(held, session);
}
