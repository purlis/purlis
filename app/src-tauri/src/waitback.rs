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
//! the restart ([`words_back`]). A dispatch record that ended with nothing said of it is said by
//! the next launch ([`tell_what_ended`]).
//!
//! **That an end was said is written in one place** ([`write_told`]), for every end this app makes:
//! what ends a waiting dispatch's record keeps that it ended ([`wait_ended`]), and it is written
//! once the lock it ended under is let go (#8558). The word itself is always kept first, so the
//! app dying between the two tells it again and never loses it.

use purlis_core::dispatchrecord::{
    self, ABOVE_MAX_HOPS, ChatRef, Mode, Record, lineage_of, same_chat,
};
use purlis_core::dispatchrestart::AtLaunch;
use purlis_core::reopen::Owed;
use purlis_core::requestended::How;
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

/// One dispatch whose wait ended in this app, by its record's id.
#[derive(Debug, Clone)]
struct WaitEnded {
    dispatch: String,
    /// The id of the task's chat.
    task: Option<String>,
    /// Whether its request merged or closed.
    request_ended: bool,
}

/// **The waits that ended in this app and are not yet written down as said** (#10653).
#[derive(Debug, Default)]
pub(crate) struct WaitsOver {
    ended: Vec<WaitEnded>,
    /// The tasks, by id, whose end is said only once the lock it was made under is let go: not
    /// written before [`told`] says so.
    said_after: std::collections::HashSet<String>,
}

impl WaitsOver {
    /// Those whose end has been said, taken.
    fn take_said(&mut self) -> Vec<WaitEnded> {
        let said_after = &self.said_after;
        let (later, said) = std::mem::take(&mut self.ended)
            .into_iter()
            .partition(|one| one.task.as_ref().is_some_and(|id| said_after.contains(id)));
        self.ended = later;
        said
    }
}

/// One dispatch whose wait ended with nothing said of it, as a launch finds it.
#[derive(Debug, Clone)]
pub(crate) struct Unsaid {
    /// Its record's id.
    dispatch: String,
    /// What became of its task: it did not come back from the restart, or it had ended before.
    became: Became,
    /// How its request ended, and in which repo, where that is why it ended.
    request_ended: Option<(String, How)>,
}

/// Whether the chat that asked, by `from`, is one a launch has still to start, or could not.
pub(crate) fn not_back_yet(held: &Held, from: &purlis_core::reopen::HandedFrom) -> bool {
    held.chats().recorded_chat(from.chat).is_none()
        && from.id.as_ref().is_some_and(|asker| {
            let not_back = held.chats().not_back();
            not_back.iter().any(|(id, _)| id == asker)
        })
}

/// **The request of the repo at `path` that the task of `record`, whose id is `task`, waited on ended
/// as `how` while the chat that asked had not started** (#10659): kept for that chat's start, and not
/// written down as said until then. Under the hold its wait ends under.
pub(crate) fn request_ended_unsaid(held: &Held, record: &Record, task: &str, path: &str, how: How) {
    said_after(held, task);
    held.tasks().unsaid(vec![Unsaid {
        dispatch: record.id.clone(),
        became: Became::EndedUntold,
        request_ended: Some((path.to_owned(), how)),
    }]);
}

/// How the request that dispatch `id` waited on ended is written on its record, which is about to
/// end for it (#11059): a launch that finds nobody was told says it from there.
pub(crate) fn ended_as(held: &Held, id: &str, path: &str, how: How) {
    if let Err(why) = dispatchrecord::request_ended_as(held.root(), id, path, how) {
        tracing::warn!("purlis: how a task's request ended was not written down ({why})");
    }
}

/// **The wait of dispatch `record` ended**, `request_ended` where its request merged or closed:
/// kept until [`write_told`]. Under the hold it ended under, by what ends its record, so nobody
/// who ends a task has to remember it.
pub(crate) fn wait_ended(held: &Held, record: &Record, request_ended: bool) {
    if record.waits.is_none() {
        return;
    }
    let task = record.worker.chat.id.clone();
    let in_a_stop = task
        .as_deref()
        .is_some_and(|id| held.tasks().ended_in_a_stop(id).is_some());
    held.tasks().waits_over().ended.push(WaitEnded {
        dispatch: record.id.clone(),
        task,
        request_ended: request_ended || in_a_stop,
    });
}

/// The end of the wait of the task whose id is `task` is said once the lock it is ended under is
/// let go, and by nobody before: [`told`] says when it was.
pub(crate) fn said_after(held: &Held, task: &str) {
    held.tasks().waits_over().said_after.insert(task.to_owned());
}

/// The end of the wait of the task whose id is `task`, promised by [`said_after`], has been said, or
/// there was nobody to say it to.
pub(crate) fn told(held: &Held, task: &str) {
    held.tasks().waits_over().said_after.remove(task);
    write_told(held);
}

/// **Writes down that each wait that ended here was said**, so no launch says it again. Called with
/// no lock held, after every close ([`Held::stops_carry_on`]) and every other end of a wait. What
/// is written is taken under the lock a report is taken under, so an end is never written before
/// the word left under that same hold is kept; the records are written with it let go (#8558).
pub(crate) fn write_told(held: &Held) {
    if held.tasks().waits_over().ended.is_empty() {
        return;
    }
    let said = {
        let _deciding = held.chats().deciding();
        held.tasks().waits_over().take_said()
    };
    for one in said {
        end_told(held, &one.dispatch, one.request_ended);
    }
}

/// Chat `chat` by its id alone, as a dispatch record names it.
fn by_id(id: &str) -> ChatRef {
    ChatRef {
        id: Some(id.to_owned()),
        ..ChatRef::default()
    }
}

/// **The waiting tasks `launch` left out end** with the last report each sent: nothing could start
/// one again. Before anything else settles, each under a hold of its own of the lock a report is
/// delivered under, so a report waits for one of them and never for all. What is said of them is
/// [`tell_what_ended`]'s.
fn end_the_left_out(held: &Held, launch: &AtLaunch, records: &[Record]) {
    for chat in &launch.waits_ended {
        let Some(id) = chat.identity.id.as_deref() else {
            continue;
        };
        let me = by_id(id);
        let _deciding = held.chats().deciding();
        for record in records
            .iter()
            .filter(|record| record.running() && same_chat(&record.worker.chat, &me))
        {
            end_unopened(held, chat, record);
        }
        what_waited_for_it_goes(held, chat);
    }
}

/// Ends dispatch `record`, whose task `chat` is not open and waited on its request, with the last
/// report it sent, keeping the conversation a Reopen of its row resumes. Whether it did.
fn end_unopened(held: &Held, chat: &purlis_core::reopen::Chat, record: &Record) -> bool {
    let (root, now) = (held.root(), jiff::Timestamp::now());
    let request = record.waits.as_ref().map_or(0, |waits| waits.request);
    let said = waitingwords::reported_and_waited_on(request);
    let ended =
        dispatchrecord::wait_over(root, &record.id, &said, None, now).unwrap_or_else(|why| {
            tracing::warn!("purlis: a waiting task that did not come back was not ended ({why})");
            false
        });
    if let (true, Some(resume)) = (ended, chat.resume.as_ref()) {
        let on = chat.runs_on.as_ref();
        // It has ended: a conversation that could not be written costs its row the Reopen alone.
        if let Err(why) = dispatchrecord::ended_in(root, &record.id, resume.as_str(), on) {
            tracing::warn!("purlis: a dispatch's record was not given its conversation ({why})");
        }
    }
    ended
}

/// What waited for `chat`, which is gone, goes where a closed chat's goes.
fn what_waited_for_it_goes(held: &Held, chat: &purlis_core::reopen::Chat) {
    if let Some(number) = chat.number {
        purlis_core::handback::orphan(held.root(), number);
        purlis_core::dispatchtalk::forget(held.root(), number);
    }
}

/// **The person let go of `chat`, which a launch could not start**: where it is a task that waited
/// on its request, it had reported, so it ends with that report and not as one that failed, and the
/// nearest open chat above it is told that the person closed it. False for any other chat, and
/// where its record could not be ended.
pub(crate) fn let_go_unopened(held: &Held, chat: &purlis_core::reopen::Chat) -> bool {
    let Some(closed) = crate::waitends::Closing::unopened(chat) else {
        return false;
    };
    {
        let _deciding = held.chats().deciding();
        let Some(record) = dispatchrecord::running_for(held.root(), closed.me()) else {
            what_waited_for_it_goes(held, chat);
            return false;
        };
        if !end_unopened(held, chat, &record) {
            return false;
        }
        if let Some(id) = closed.me().id.as_deref() {
            said_after(held, id);
        }
        wait_ended(held, &record, false);
        what_waited_for_it_goes(held, chat);
    }
    crate::dispatched::waiting_task_closed(held, Some(closed));
    true
}

/// Whether the dispatch of `chat`, which a launch could not start, has a record that still runs.
pub(crate) fn has_a_running_record(held: &Held, chat: &purlis_core::reopen::Chat) -> bool {
    let id = chat.identity.id.as_deref();
    id.is_some_and(|id| dispatchrecord::running_for(held.root(), &by_id(id)).is_some())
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
pub(crate) fn ended_unsaid(launch: &AtLaunch, records: &[Record]) -> Vec<Unsaid> {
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
        .map(|record| Unsaid {
            dispatch: record.id.clone(),
            became: if record.running() {
                Became::EndedAtARestart
            } else {
                Became::EndedUntold
            },
            request_ended: record
                .waits
                .as_ref()
                .and_then(|waits| waits.ended_as.as_ref())
                .map(|ended| (ended.repo.clone(), ended.how)),
        })
        .collect()
}

/// **The end of the wait of each dispatch of `unsaid` is said, once** (#10653): to the nearest
/// open chat above the task, unless a word it has not read says so already. One whose chats above
/// have not started yet is left for them ([`crate::restored::retrying`]). With nobody left above
/// it there is nobody to tell: a Resume of the chat that asked is told of its request
/// ([`resumed`]).
pub(crate) fn tell_what_ended(held: &Held, unsaid: Vec<Unsaid>) {
    let not_back = held.chats().not_back();
    let mut later = Vec::new();
    for one in unsaid {
        let Some(record) = dispatchrecord::read(held.root(), &one.dispatch) else {
            continue;
        };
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
        match above {
            Some(above) => {
                let ledger = held.tasks().ledger();
                let said = ledger.talk.says_wait_over(above, id, waits.request);
                drop(ledger);
                if let (false, Some((repo, how))) = (said, &one.request_ended) {
                    let word = purlis_core::requestended::Word {
                        chat: record.worker.chat.chat,
                        id: Some(id.to_owned()),
                        task: crate::finished::name_of(&record),
                        request: waits.request,
                        repo: repo.clone(),
                        how: *how,
                    };
                    crate::dispatched::request_ended_said(held, above, word);
                    crate::dispatched::told_or_settled(held, above);
                } else if !said {
                    let word = WaitWord {
                        chat: record.worker.chat.chat,
                        id: Some(id.to_owned()),
                        task: crate::finished::name_of(&record),
                        request: waits.request,
                        repo: repo_of(&record),
                        became: one.became,
                    };
                    crate::waitends::leave_word(held, above, word);
                    crate::dispatched::told_or_settled(held, above);
                }
            }
            None if chain
                .iter()
                .any(|up| not_back.iter().any(|(id, _)| *id == up.id)) =>
            {
                later.push(one);
                continue;
            }
            None => {}
        }
        end_told(held, &record.id, one.request_ended.is_some());
        if one.request_ended.is_some() {
            told(held, id);
        }
    }
    held.tasks().unsaid(later);
}

/// The wait of the task whose dispatch record is `id` is over, and that was said; `request_ended`
/// where its request merged or closed.
fn end_told(held: &Held, id: &str, request_ended: bool) {
    if let Err(why) = dispatchrecord::wait_end_told(held.root(), id, request_ended) {
        tracing::warn!("purlis: that a task's wait is over was not written down ({why})");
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
                !waits.request_ended
                    && waits.ended_as.is_none()
                    && seen.insert((repo_of(record), waits.request))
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
            id: record.worker.chat.id.clone(),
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
