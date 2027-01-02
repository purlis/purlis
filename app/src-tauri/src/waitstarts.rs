// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Whether a task's report starts it waiting on its request** (#10659;
//! [`purlis_core::reopen::Owed::Waiting`]), instead of ending it.
//!
//! - **The request is the forge's own answer now** ([`read`]): the newest request of the branch
//!   its dispatch record names, in the repo the clone's origin is, asked for no report but a first
//!   `done` one, or the first after one that came out blocked (#11059), and never from what the
//!   app remembers of requests. It is read before the lock a report is taken under, and waited for
//!   no longer than [`READ_TAKES_AT_MOST`]: a read that failed or was late starts nothing, and the
//!   task ends at its report as any does.
//! - **It waits only where a fix can reach it** ([`decided`], under that lock): an open chat may
//!   wake it, its lineage has room for one more that waits, and it can be put to sleep. Where one
//!   of the last two is why it does not wait, the chat that asked is told so ([`told_why`]).

use std::time::Duration;

use purlis_core::dispatchrecord::{
    ABOVE_MAX_HOPS, Lineage, Record, WaitsFor, latest_for, lineage_of,
};
use purlis_core::forge::pr::Request;
use purlis_core::handback::Outcome;
use purlis_core::hookwire::TaskReport;
use purlis_core::reopen::{HandedFrom, Owed};
use purlis_core::taskreport;
use purlis_core::waitingwords::{self, Became, WaitWord};

use crate::mergewatch::CloneAt;
use crate::planes::Held;

/// The longest a report waits for the forge to say which request its task opened: a report's
/// command waits for the app for twice this.
pub(crate) const READ_TAKES_AT_MOST: Duration = purlis_core::forge::runobjects::LOOKUP_TIMEOUT;

/// The open request a task's branch has, as it was read for its report, and what is above it.
pub(crate) struct Found {
    request: u64,
    repo: String,
    branch: String,
    id: String,
    lineage: Lineage,
    /// Whether the project lets chats give branches.
    gives: bool,
}

/// What a report does about the request that was found.
pub(crate) enum Start {
    /// It starts the task waiting on it.
    Waits(u64),
    /// The task ends at it, and the chat that asked is told why it does not wait.
    Ends(Box<WaitWord>),
}

/// **The open request task `chat` would wait on after the report `said`**, read of the forge now.
/// `None` for every report that may start no wait, which asks the forge nothing, and where the
/// branch has no open request or that was not read in time. **Called with no lock held.**
pub(crate) fn read(held: &Held, chat: u32, said: &TaskReport) -> Option<Found> {
    let from = held.chats().handed_from(chat)?;
    if said.outcome != Outcome::Done || !may_start(held, chat, &from) {
        return None;
    }
    // One that came out blocked has ended, and goes on as its task starts to wait.
    let place = crate::dispatches::running_for(held, chat)
        .or_else(|| ended_blocked(held, chat))?
        .place;
    let tree = place.worktree?;
    let branch = tree.branch?;
    let at = CloneAt {
        plane: held.root().to_path_buf(),
        ws: place.workspace?,
        repo: tree.repo,
    };
    let repo = at.repo.clone();
    let asked = branch.clone();
    let owed = purlis_core::dispatched::starts_waiting(said.outcome, || {
        let newest = newest_within(held, at, asked);
        if let Err(why) = &newest {
            tracing::info!(
                "purlis: task {chat} ends at its report, as its request was not read: {}",
                purlis_core::shown::one_line(why, 200)
            );
        }
        newest
    })?;
    let id = held.chats().id_of(chat)?;
    Some(Found {
        request: owed.request()?,
        repo,
        branch,
        lineage: lineage_of(held.root(), &id, ABOVE_MAX_HOPS),
        gives: purlis_core::enforcement::merge_lineage_in_force(held.root()),
        id,
    })
}

/// The newest dispatch record of task `chat`, where it ended as the task reported blocked.
fn ended_blocked(held: &Held, chat: u32) -> Option<Record> {
    let me = crate::dispatches::chat_ref(held, chat)?;
    latest_for(held.root(), &me).filter(Record::ended_blocked)
}

/// Whether the last report of task `chat`, dispatched as `from`, came out blocked, so a `done` one
/// may still start a wait. No record is read for a task that owes no later report.
pub(crate) fn came_out_blocked(held: &Held, chat: u32, from: &HandedFrom) -> bool {
    from.report == Owed::Again && ended_blocked(held, chat).is_some()
}

/// Whether a `done` report of task `chat`, dispatched as `from`, may start a wait as it stands now.
fn may_start(held: &Held, chat: u32, from: &HandedFrom) -> bool {
    let stop = taskreport::Stop {
        stopping: held.stopping().is_stopping(chat),
        cancelling: held.stopping().is_cancelling(chat),
        asked_for_it: false,
    };
    let done = purlis_core::dispatchrecord::Outcome::Done;
    taskreport::may_start_waiting(from, came_out_blocked(held, chat, from), done, stop)
        && !held.chats().ending()
}

/// The newest request of `branch`, read on a thread of its own and waited for no longer than
/// [`READ_TAKES_AT_MOST`].
fn newest_within(held: &Held, at: CloneAt, branch: String) -> Result<Option<Request>, String> {
    let (tell, told) = std::sync::mpsc::sync_channel(1);
    let (asks, within) = reader(held);
    std::thread::Builder::new()
        .name("request-of-a-report".to_owned())
        .spawn(move || {
            // Nobody waits for one that was late.
            let _ = tell.send(asks(&at, &branch));
        })
        .map_err(|why| why.to_string())?;
    told.recv_timeout(within)
        .map_err(|_| format!("the forge had not answered within {within:?}"))?
}

/// How the newest request of a clone's branch is asked for.
type Asks = Box<dyn FnOnce(&CloneAt, &str) -> Result<Option<Request>, String> + Send>;

/// What asks the forge, and how long it has.
#[cfg(not(test))]
fn reader(_held: &Held) -> (Asks, Duration) {
    (Box::new(newest), READ_TAKES_AT_MOST)
}

/// [`reader`] over the forge a test set for its project, for as long as it said.
#[cfg(test)]
fn reader(held: &Held) -> (Asks, Duration) {
    let over = held.merge_holds().forge_of_a_test();
    let asks = move |at: &CloneAt, branch: &str| newest_over(over, at, branch);
    let within = held.tasks().start_read_within();
    (Box::new(asks), within.unwrap_or(READ_TAKES_AT_MOST))
}

/// The newest request of `branch` in the repo clone `at`'s origin is, as the account signed in
/// there: what the merge watch reads too.
#[cfg(not(test))]
fn newest(at: &CloneAt, branch: &str) -> Result<Option<Request>, String> {
    use purlis_core::forge::{Caller, Forge};
    let key = crate::mergewatch::resolved_by_origin(at)
        .ok_or("its forge is not known, or nobody is signed in there")?;
    let forge = Forge {
        kind: key.account.kind,
        host: key.account.host.clone(),
    };
    // A chat's command waits on it.
    let caller = Caller::window().as_account(key.account.clone());
    forge
        .backend()
        .by_head(&caller, &key.path, branch)
        .map_err(|why| why.to_string())
}

/// [`newest`] over the forge a test set for its project, and unread where it set none: no test
/// reaches a real one.
#[cfg(test)]
fn newest_over(
    over: Option<std::sync::Arc<dyn purlis_core::forge::transport::Transport>>,
    at: &CloneAt,
    branch: &str,
) -> Result<Option<Request>, String> {
    let over = over.ok_or("a test names no forge")?;
    let repo = purlis_core::finished::repo_of(&at.plane, &at.ws, &at.repo)
        .map_err(|why| why.to_string())?;
    repo.forge
        .backend_over(over)
        .by_head(&purlis_core::forge::Caller::window(), &repo.path, branch)
        .map_err(|why| why.to_string())
}

/// **What the report of task `chat` does about `found`**, under the lock a report is taken under.
/// `None` where it ends as any task does: a stop has it since, its records do not say who is above
/// it, or no open chat may wake it, so nobody could send it a fix.
pub(crate) fn decided(held: &Held, chat: u32, from: &HandedFrom, found: &Found) -> Option<Start> {
    if !may_start(held, chat, from) {
        return None;
    }
    let not_back = held.chats().not_back();
    let waits_for = found
        .lineage
        .waits_for(|id| held.chats().id_is_open(id) || not_back.iter().any(|(back, _)| back == id));
    if matches!(waits_for, WaitsFor::NotKnown | WaitsFor::Nobody { .. }) {
        return None;
    }
    let ends = |became| {
        Some(Start::Ends(Box::new(WaitWord {
            chat,
            id: Some(found.id.clone()),
            task: held
                .chats()
                .shown_name(chat)
                .unwrap_or_else(|| format!("chat {chat}")),
            request: found.request,
            repo: Some(found.repo.clone()),
            became,
        })))
    };
    let facts = crate::hibernation::facts_of(held, chat, false);
    if let Some(why) = purlis_core::rested::never(&facts) {
        return ends(Became::CannotWait {
            why: waitingwords::never_sleeps(why).to_owned(),
            branch: Some(found.branch.clone()),
            gives: found.gives,
        });
    }
    let full = held.chats().deciding_over(|open, _| {
        purlis_core::dispatchdecision::no_room_to_wait(chat, open).is_some()
    });
    if full {
        let most = purlis_core::dispatchdecision::MOST_WAITING_PER_LINEAGE;
        return ends(Became::AtTheCap { most });
    }
    Some(Start::Waits(found.request))
}

/// The chat that asked, or the nearest open one above it, is left `word` and typed its line for it.
/// Under the lock a report is taken under.
pub(crate) fn told_why(held: &Held, found: &Found, word: WaitWord) {
    let Some(told) = found
        .lineage
        .asked_by()
        .iter()
        .find_map(|up| held.chats().session_of_id(&up.id))
    else {
        return;
    };
    crate::waitends::leave_word(held, told, word);
    // On a thread of its own, since the lock is held here.
    crate::dispatched::told_or_settled_later(held, told);
}

/// **Waiting task `task` is not put to sleep, for `why`** (R-203): it is not left awake
/// waiting. It ends with the report it sent, and the nearest open chat above it is told why and
/// what to do for a fix. Nothing where it waits no more, is told of a fix, or a stop has it.
pub(crate) fn could_not_sleep(held: &Held, task: u32, why: String) {
    let Some(id) = held.chats().id_of(task) else {
        return;
    };
    // Read before the lock (#8558).
    let lineage = lineage_of(held.root(), &id, ABOVE_MAX_HOPS);
    let gives = purlis_core::enforcement::merge_lineage_in_force(held.root());
    let tree = crate::dispatches::running_for(held, task).and_then(|one| one.place.worktree);
    let (repo, branch) = tree.map_or((None, None), |tree| (Some(tree.repo), tree.branch));
    let (asker, told) = {
        let deciding = held.chats().deciding();
        let Some((from, request)) = crate::dispatched::waiting_on_its_request(held, task) else {
            return;
        };
        if held.chats().ending()
            || held.stopping().is_stopping(task)
            || held.stopping().is_cancelling(task)
            || held.hibernated().of(task).is_some()
            || held.board().glance(task).state != purlis_core::state::State::Waiting
            || !held.tasks().ledger().may_rest(task, &from)
        {
            return;
        }
        let word = WaitWord {
            chat: task,
            id: Some(id),
            task: held
                .chats()
                .shown_name(task)
                .unwrap_or_else(|| format!("chat {task}")),
            request,
            repo,
            became: Became::CannotWait { why, branch, gives },
        };
        let told = lineage
            .asked_by()
            .iter()
            .find_map(|up| held.chats().session_of_id(&up.id));
        if let Some(told) = told {
            crate::waitends::leave_word(held, told, word);
        }
        if let Err(why) = held.close_chat_held(task, &deciding) {
            tracing::warn!("purlis: waiting task {task} did not end cleanly ({why})");
        }
        (from.chat, told)
    };
    held.stops_carry_on();
    held.told_of_a_close(Some(asker));
    held.tell_stop(task, crate::stopping::StopPhase::Stopped);
    if let Some(told) = told {
        crate::dispatched::told_or_settled(held, told);
    }
}
