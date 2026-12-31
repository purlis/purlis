// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What a chat's end leaves, kept in a session host's event log** (#2003, #2494): the host's
//! [`purlis_host::Record`], one for both binaries' hosts, the window's and `purlis serve`, as
//! their hook channels are one ([`super::HookChannels`]).
//!
//! **A write the window decided** (`record`) is read as an [`Entry`] and written durably.
//!
//! **A program's end is kept here, window or no window.** What its hooks spooled is recorded,
//! and its sub-agents' runs end with its own, in the end state and for the cause the host's own
//! act or its exit gives (ADR 0076 §2, §6). Where no window held its project as it ended by
//! itself, the dispatch it worked ends as one that went without its report, kept for its asking
//! chat ([`crate::dispatchrecord::ended_unwatched`]); a window that holds the project decides
//! that itself, from the board and the asking chat it holds (D-2000-1, #2194).
//!
//! **A chat the last host left running** (#2007) is kept as a crash's: what its hooks spooled is
//! recorded now, and its sub-agents' runs end `failed` for `host-crash` (ADR 0076 §5, §6).

use std::path::Path;
use std::sync::{Mutex, PoisonError};

use purlis_session_protocol::session;

use crate::eventlog::{Entry, Recorder};
use crate::state::run::{Cause, Exit, RunState, StopBy};

use super::{EventLog, drain_telling_of_each, socket_for};

/// What a read of the log says where this machine has none open.
const NO_LOG_TO_READ: &str = "this machine's event log could not be opened, so none of it is read";

/// **A reader of this machine's event log from a cursor** (#3393): the core's
/// [`crate::eventlog::Subscription`], each delivery as the session protocol pushes it.
struct FromACursor(crate::eventlog::Subscription, String);

impl purlis_host::ReadsLog for FromACursor {
    fn read(&mut self) -> Result<Vec<session::Pushed>, String> {
        let device = &self.1;
        Ok(self
            .0
            .poll()
            .map_err(|why| why.to_string())?
            .into_iter()
            .map(|delivery| match delivery {
                crate::eventlog::Delivery::Event(event) => session::Pushed::Event(session::Event {
                    v: event.v,
                    device_id: event.device_id,
                    seq: event.seq,
                    ulid: event.ulid,
                    chat: event.chat,
                    run: event.run,
                    parent_run: event.parent_run,
                    kind: event.kind,
                    body: event.body,
                }),
                crate::eventlog::Delivery::Missed { after, resumes_at } => {
                    session::Pushed::Missed {
                        device: device.clone(),
                        after,
                        resumes_at,
                    }
                }
                // The log lost lines the reader had read: what it holds past the log's end is
                // no longer in it, and it reads on from there.
                crate::eventlog::Delivery::Ahead {
                    cursor,
                    log_ends_at,
                } => session::Pushed::Missed {
                    device: device.clone(),
                    after: log_ends_at.min(cursor),
                    resumes_at: log_ends_at.saturating_add(1),
                },
            })
            .collect())
    }
}

impl purlis_host::Record for EventLog {
    fn record(&self, entry: serde_json::Value) -> Result<(), String> {
        let entry: Entry = serde_json::from_value(entry).map_err(|why| {
            format!("the window asked for a write this host does not read: {why}")
        })?;
        self.write(entry).map_err(|why| why.to_string())
    }

    /// **A terminal's skill change on an org's project** (1.82, SK-11a, #6030): composed here,
    /// of the three kinds alone, saying the terminal made it, and written durably. Refused for a
    /// project whose controls say it audits nothing, or cannot be read.
    fn audit_skill_change(
        &self,
        project_path: &Path,
        change: &session::SkillChangeAudit,
    ) -> Result<(), String> {
        use crate::skills::source::policy;
        if policy::of(project_path)?.is_none() {
            return Err(policy::NO_CONTROLS.to_owned());
        }
        let audited = policy::Audited::from_told(change);
        self.write(Entry::Audited {
            plane: project_path.to_path_buf(),
            number: None,
            kind: audited.kind().to_owned(),
            body: audited.body(policy::MadeAt::Terminal),
        })
        .map_err(|why| why.to_string())
    }

    /// **What a paired phone did** (#9758, ADR 0136 §6): the phone's device id, as its keys proved
    /// it, and, for an action, its id, its kind, the id of what it names, what it chose and the
    /// class of what it came to. A chat it started that the host cannot name is said to be
    /// `unnamed`, never guessed at. Never a word the phone sent, nor a pairing's code or number. The
    /// person is this machine's own.
    fn phone(&self, event: &purlis_host::PhoneEvent<'_>) -> Result<(), String> {
        use purlis_host::PhoneEvent;
        let (kind, body) = match event {
            PhoneEvent::Paired { device } => (
                "phone.paired",
                serde_json::json!({"by": "person", "device": device}),
            ),
            PhoneEvent::Linked { device } => (
                "phone.linked",
                serde_json::json!({"by": "person", "device": device}),
            ),
            PhoneEvent::Watched { device, chat, run } => (
                "phone.watched",
                serde_json::json!({"by": "person", "device": device, "on": chat, "run": run}),
            ),
            PhoneEvent::Followed { device, chat, run } => (
                "phone.followed",
                serde_json::json!({"by": "person", "device": device, "on": chat, "run": run}),
            ),
            PhoneEvent::Removed { device, by } => (
                "phone.removed",
                serde_json::json!({"by": "person", "device": device, "removed_by": by.word()}),
            ),
            PhoneEvent::Did {
                device,
                action,
                act,
                on,
                unnamed,
                choice,
                outcome,
                unwritten,
            } => (
                "phone.acted",
                serde_json::json!({
                    "by": "person",
                    "device": device,
                    "action": action,
                    "act": act,
                    "on": on,
                    "unnamed": unnamed,
                    "choice": choice.map(purlis_host::Choice::word),
                    "came_to": outcome.class(),
                    "unwritten": unwritten,
                }),
            ),
            PhoneEvent::Refused {
                device,
                why,
                unwritten,
            } => (
                "phone.refused",
                serde_json::json!({
                    "by": "person",
                    "device": device,
                    "why": why.word(),
                    "unwritten": unwritten,
                }),
            ),
            PhoneEvent::KeySettled { device, used } => (
                "phone.key_settled",
                serde_json::json!({"by": "person", "device": device, "used": used}),
            ),
            PhoneEvent::KeyPastItsDay { device } => (
                "phone.key_past_its_day",
                serde_json::json!({"by": "purlis", "device": device}),
            ),
            PhoneEvent::KeyWaitOver { device } => (
                "phone.key_wait_over",
                serde_json::json!({"by": "purlis", "device": device}),
            ),
            PhoneEvent::NotPaired { why, tried } => (
                "phone.not_paired",
                serde_json::json!({"why": why.word(), "tried": tried}),
            ),
        };
        self.write(Entry::Phone {
            kind: kind.to_owned(),
            body,
        })
        .map_err(|why| why.to_string())
    }

    fn ended(&self, ended: &purlis_host::Ended<'_>) {
        let Some(log) = self.recorder() else { return };
        let (root, number) = (ended.project_path, ended.number);
        what_it_spooled_is_recorded(&log, root, number, &|_| {});
        // **A hibernation writes no `run.ended`** (#7630): the run moves to `hibernated` for
        // `operator`, and ends `completed | superseded` when the chat is woken or ended. Nor is
        // the dispatch it worked ended: it is not an end.
        if ended.stopped == Some(purlis_host::Stopped::Hibernated) {
            // The host is not told who hibernated it: `operator` until it is (SC-4g, #7636).
            its_run_hibernates(&log, root, number, Cause::Operator);
            return;
        }
        let exit = match &ended.exit {
            session::Exit::Code(code) => crate::session::Exit::Code(*code),
            session::Exit::Signal(signal) => crate::session::Exit::Signal(signal.clone()),
        };
        let session_ended = log
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .session_is_over(root, number);
        let by = ended.stopped.and_then(stop_by);
        let (state, cause) = how_its_run_ended_after(by, &exit, session_ended);
        its_run_ends(&log, root, number, state, cause);
        let told = !matches!(ended.stopped, None | Some(purlis_host::Stopped::Untold));
        if ended.watched || told {
            return;
        }
        let chat = log
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .chat_of(root, number);
        if let Some(chat) = chat {
            crate::dispatchrecord::ended_unwatched(root, &chat, number, jiff::Timestamp::now());
        }
    }

    fn log_end(&self) -> Result<(String, u64), String> {
        let log = self.recorder().ok_or_else(|| NO_LOG_TO_READ.to_owned())?;
        Ok(log.lock().unwrap_or_else(PoisonError::into_inner).ends_at())
    }

    fn read_log(&self, after: u64) -> Result<Box<dyn purlis_host::ReadsLog>, String> {
        let log = self.recorder().ok_or_else(|| NO_LOG_TO_READ.to_owned())?;
        let (dir, device) = {
            let log = log.lock().unwrap_or_else(PoisonError::into_inner);
            (log.log_written_in().to_path_buf(), log.ends_at().0)
        };
        Ok(Box::new(FromACursor(
            crate::eventlog::subscribe(&dir, after),
            device,
        )))
    }

    fn left_by_its_last_host(&self, left: &purlis_host::Started) {
        let Some(log) = self.recorder() else { return };
        let root = left.project_path.as_path();
        what_it_spooled_is_recorded(&log, root, left.number, &|_| {});
        its_run_ends(&log, root, left.number, RunState::Failed, Cause::HostCrash);
    }
}

/// What chat `number` of the project at `root` spooled, beside its project's hook socket, is
/// recorded in `log`. `missed` is told its number for each thing found, before its file goes.
pub(super) fn what_it_spooled_is_recorded(
    log: &Mutex<Recorder>,
    root: &Path,
    number: u32,
    missed: &dyn Fn(u32),
) {
    let socket = socket_for(Some(root)).socket;
    let dir = crate::hookwire::spool::dir_for(&socket);
    drain_telling_of_each(&dir, root, log, number, missed, &|_| {});
}

/// The host's own act that ended a program, as a run's end names it (ADR 0076 §2).
fn stop_by(stopped: purlis_host::Stopped) -> Option<StopBy> {
    Some(match stopped {
        // Not a stop of the run: a hibernation's end is handled before it gets here.
        purlis_host::Stopped::Hibernated => return None,
        purlis_host::Stopped::Closed => StopBy::Closed,
        purlis_host::Stopped::Operator | purlis_host::Stopped::Untold => StopBy::Operator,
        purlis_host::Stopped::Quit => StopBy::Quit,
        purlis_host::Stopped::Killed => StopBy::Killed,
    })
}

/// **The end state and cause of a chat's run whose program ended with `exit`**, stopped by the
/// host for `by` where it was (ADR 0076 §2): a stop the host caused is `stopped` whatever the
/// code says; otherwise code 0 is `completed` and anything else, a signal included, `failed`,
/// for `exited`.
pub fn how_its_run_ended(by: Option<StopBy>, exit: &crate::session::Exit) -> (RunState, Cause) {
    how_its_run_ended_after(by, exit, false)
}

/// [`how_its_run_ended`], knowing whether its session said first that it was over for good
/// (`session_ended`). **One whose code is lost**, as a program's is that ran on past the host that
/// started it (#10269), is `completed` only where it did, by what is known here or by the exit
/// itself ([`crate::session::Exit::after_its_session`]), and `failed` otherwise (V27b).
fn how_its_run_ended_after(
    by: Option<StopBy>,
    exit: &crate::session::Exit,
    session_ended: bool,
) -> (RunState, Cause) {
    if let Some(by) = by {
        return (RunState::Stopped, Cause::Stop(by));
    }
    let exit = match exit {
        lost if lost.not_known() => Exit::Lost {
            session_ended: session_ended || lost.after_its_session(),
        },
        crate::session::Exit::Code(code) => i32::try_from(*code).map_or(Exit::Signal, Exit::Code),
        // A signal leaves no code behind, and it is not a clean end.
        crate::session::Exit::Signal(_) => Exit::Signal,
    };
    let state = match exit {
        Exit::Code(0)
        | Exit::Lost {
            session_ended: true,
        } => RunState::Completed,
        Exit::Code(_) | Exit::Signal | Exit::Lost { .. } => RunState::Failed,
    };
    (state, Cause::Exited(exit))
}

/// **Chat `session`'s run ends** (ADR 0076 §2 and §6, #1084, R-233): a `run.ended` under each
/// of its sub-agents still live, then one under its own run with its result, in `state` for
/// `cause`, written under the event log's lock. A write that fails is warned of, and never
/// holds up the rest of the chat's end.
pub fn its_run_ends(
    events: &Mutex<Recorder>,
    plane: &Path,
    session: u32,
    state: RunState,
    cause: Cause,
) {
    let mut log = events.lock().unwrap_or_else(PoisonError::into_inner);
    if let Err(why) = log.end_run_with(plane, session, state, cause) {
        tracing::warn!("purlis: a run's end was not written to the event log ({why})");
    }
}

/// **Chat `session`'s run is hibernated** (SC-4a, #7630): its `run.moved` to `hibernated` for
/// `cause`, `operator` or `idle` (SC-4g, #7636) ([`Recorder::hibernated`]), written by whichever
/// writes the log as the hibernated program's end is heard, the session host or the window.
pub fn its_run_hibernates(events: &Mutex<Recorder>, plane: &Path, session: u32, cause: Cause) {
    let mut log = events.lock().unwrap_or_else(PoisonError::into_inner);
    if let Err(why) = log.hibernated(plane, session, cause) {
        tracing::warn!("purlis: a run's hibernation was not written to the event log ({why})");
    }
}

#[cfg(test)]
mod tests;
