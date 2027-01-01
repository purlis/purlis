// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The app's answer to a dispatch from an unattended chat** (#1446, spec #1434): covered by a
//! grant that already stands, locked by policy, or refused in a sentence. Never held for the
//! person, and never a Notice.
//!
//! # The entry point the dispatch core calls
//!
//! [`request_dispatch_as`]`(held, asking, attendance, target, brief)`, with the asking chat
//! as the caller read it once (#1543), in place of
//! [`crate::dispatchgrants::request_dispatch_grant`], which it hands an attended chat's ask to
//! unchanged. [`request_dispatch`] is the same for a chat read from its session, for tests. `attendance` is the chat's attendance fact
//! as the app holds it (R-110, #6410, T1-22; [`purlis_core::attendance::of_held`]),
//! never a word of the request.
//!
//! # What an unattended chat cannot do
//!
//! **Its ask touches nothing a grant is made from.** [`unattended`] reads the grants the person
//! made for themselves on this machine and the project's, and answers. It is handed no store
//! of held dispatches and no way to tell the window, so no dispatch of its is held, no Notice
//! is raised, and there is nothing for an Allow to be pressed on: a grant for this chat cannot
//! be made from it, and one made while a person answered it is not read.
//!
//! **One seam refuses plainly.** An unattended chat's ask goes through
//! [`crate::dispatchgrants::request_dispatch_grant_or_refuse`], which answers it with
//! [`unattended`] and nothing else, so a chat nobody is at is refused in one place.
//!
//! **Outside a sandbox it dispatches to no other persona.** Whether the chat is sandboxed is
//! this app's record of how it started it ([`crate::chats::Chats::confines_of`]): what its
//! sandbox was compiled to, or nothing. No line a chat sends says so.
//!
//! **A refusal for lack of a grant is kept for the person** (#1507): [`refusal_of`] says which
//! refusal an ask got, and [`crate::dispatchaway`] keeps the one a standing grant would mend,
//! for the needs-you list. That changes nothing above: still no Notice, nothing held, and no
//! question to the chat.

use std::path::Path;

use purlis_core::dispatchgrant;
use purlis_core::dispatchunattended::{self, Answer, Attendance};
use purlis_core::sandbox::policy::Locks;

use crate::dispatchgrants::{Asking, Requested};
#[cfg(test)]
use crate::dispatchgrants::{request_dispatch_grant, request_dispatch_grant_or_refuse};

/// **THE DISPATCH CORE'S ENTRY POINT (#1446).** Chat `session` of `held`'s project, which runs
/// as `attendance` says, asks to dispatch to persona `target` with `brief`, for a task that
/// works in `works_in` (#1505: the workspace the new chat is to run in, none for the project's
/// root).
///
/// An attended chat's ask is [`request_dispatch_grant`]'s, whole. An unattended chat's is
/// answered here and now: [`Requested::Covered`], [`Requested::Locked`] or
/// [`Requested::Refused`], and never [`Requested::NeedsGrant`]. Its brief is not kept: nothing
/// is shown to anyone.
#[cfg(test)]
pub fn request_dispatch(
    held: &crate::planes::Held,
    session: u32,
    attendance: Attendance,
    target: &str,
    brief: &str,
    works_in: Option<&str>,
) -> Requested {
    match attendance {
        Attendance::Attended => request_dispatch_grant(held, session, target, brief, works_in),
        // One seam refuses plainly, for whoever calls it: it ends in [`unattended`].
        Attendance::Unattended => {
            request_dispatch_grant_or_refuse(held, session, target, brief, works_in)
        }
    }
}

/// [`request_dispatch`], for the asking chat as the caller read it (`asking`, its session
/// included): what the caller decided before asking, and what this answers, go by one read
/// of who the chat is and what persona it runs with (#1543).
///
/// `task` is what the task is called and the profile its chat would start on (#1456): a
/// dispatch held for the person keeps them, and its Notice names both.
pub fn request_dispatch_as(
    held: &crate::planes::Held,
    asking: Asking,
    attendance: Attendance,
    (target, brief): (&str, &str),
    works_in: Option<&str>,
    task: crate::dispatchgrants::Task,
) -> Requested {
    let uncovered = match attendance {
        Attendance::Attended => crate::dispatchgrants::Uncovered::AskThePerson,
        Attendance::Unattended => crate::dispatchgrants::Uncovered::Refuse,
    };
    crate::dispatchgrants::requested_as(held, asking, (target, brief), uncovered, works_in, task)
}

/// **Whether a person is at chat `session`** (#1501): its attendance fact, as every dispatch
/// reader takes it (R-110, #6410): not for a task, nor where its harness ever reported its
/// prompts off or it was started with them off, and not for a chat this app does not have
/// open. What the window asks before it explains anything on that chat's tab: a chat nobody is
/// at is told nothing, as it is told of no dispatch. It only reads.
#[tauri::command]
#[specta::specta]
pub async fn chat_attended(
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: crate::planes::PlaneId,
    session: u32,
) -> Result<bool, String> {
    let held = planes.held(&plane)?;
    // The profiles are read from the project's files: off the thread the window waits on.
    tauri::async_runtime::spawn_blocking(move || crate::handoff::attended(&held, session))
        .await
        .map_err(|err| format!("asking who is at the chat did not finish: {err}"))
}

/// How an asking chat runs, as this app started and records it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Runs {
    /// Whether it holds another persona's grants in place of its own (#1362).
    pub holds_anothers: bool,
    /// Whether this app started it inside a sandbox.
    pub sandboxed: bool,
}

/// **What an unattended chat, `asking`, is answered when it asks to dispatch to `target`** in
/// the project at `root` under `locks`. `runs` is how this app started and records the chat.
///
/// Of standing grants alone: the person's on this machine and the project's. It makes and
/// widens nothing, and reading the grants in force writes nothing: the project's count only
/// while the last settling of this machine's acceptances answered
/// ([`purlis_core::dispatcharrival::for_read`]).
pub fn unattended(
    root: &Path,
    locks: &Locks,
    asking: &Asking,
    runs: Runs,
    target: &str,
    works_in: Option<&str>,
) -> Requested {
    // As the policy runs `dispatch` for this chat, and under `log` one line in its own log
    // naming the rule that would have refused (the review of #7113).
    let answer = answered(root, locks, asking, runs, target, works_in).map(|(answer, mode)| {
        dispatchunattended::as_the_policy_runs_for(root, asking.id.as_deref(), answer, mode)
    });
    match answer {
        Err(said) => Requested::Refused(said),
        Ok(Answer::Covered) => Requested::Covered(Box::new(
            dispatchgrant::grants_for_a_dispatched_chat(target),
        )),
        Ok(Answer::Locked(why)) => Requested::Locked(why),
        Ok(Answer::Refused(why)) => Requested::Refused(why.say()),
    }
}

/// **Which refusal [`unattended`] answers that ask with**, where it refuses it for a reason
/// the grants give ([`dispatchunattended::Refusal`]), and `None` where it does not refuse or
/// refuses for another: what is kept for the person to read afterwards is chosen by it
/// (#1507, [`crate::dispatchaway`]). The same read as [`unattended`]'s, for the same
/// workspace the task was to work in, and it decides nothing.
pub fn refusal_of(
    root: &Path,
    locks: &Locks,
    asking: &Asking,
    runs: Runs,
    target: &str,
    works_in: Option<&str>,
) -> Option<dispatchunattended::Refusal> {
    // It decides nothing, so it logs nothing.
    match answered(root, locks, asking, runs, target, works_in)
        .map(|(answer, mode)| dispatchunattended::as_the_policy_runs(answer, mode))
    {
        Ok(Answer::Refused(why)) => Some(why),
        _ => None,
    }
}

/// [`unattended`]'s answer before it is said: the grants' own, before the project's `[policy]`
/// runs it, with how that policy runs the `dispatch` family **for this chat**, never looser than
/// the chain that dispatched it (Q308a, Q308b; the review of #7113); or the sentence of a
/// refusal that is not theirs to give.
fn answered(
    root: &Path,
    locks: &Locks,
    asking: &Asking,
    runs: Runs,
    target: &str,
    works_in: Option<&str>,
) -> Result<(Answer, purlis_core::enforcement::Mode), String> {
    purlis_core::dispatchstanding::standing(
        root,
        locks,
        purlis_core::dispatchstanding::Runs {
            persona: asking.persona.as_deref(),
            policy: asking.policy.as_deref(),
            holds_anothers: runs.holds_anothers,
            sandboxed: runs.sandboxed,
        },
        target,
        works_in,
    )
}

#[cfg(test)]
#[path = "dispatchunattended/tests.rs"]
mod tests;
