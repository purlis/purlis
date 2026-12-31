// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What a chat's report, or its end without one, comes to** (#2226): whether a report is taken,
//! where it goes, and what its record says then. Each rule is written once, for whoever holds the
//! chats a report is sent from. It is plain Rust with no clock, file or lock of its own: its
//! caller reads what it holds of the chat, under the one lock a report, a stop and a program's
//! end are ordered by, and does what this answers.
//!
//! **Who a report goes to is the holder's own record of how the chat was started**
//! ([`HandedFrom`]), and nothing a chat says stands in for it.

use crate::active::Place;
use crate::dispatchlimits::Reached;
use crate::dispatchrecord::{self, EndedBy, EndedWay, Record};
use crate::handback::{self, Branch, Handback, Stopped, Task};
use crate::hookwire::TaskReport;
use crate::reopen::{HandedFrom, Mode, Owed};
use crate::state::HowFailed;

pub mod comes;

/// How the chat that reports stands with a stop of it. **A cancel by the chat that asked is no
/// stop here**: the report it asks for is an ordinary one (#1459).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Stop {
    /// The person, or a limit they set, is stopping it.
    pub stopping: bool,
    /// This is the one report its stop, or its cancel, asked for.
    pub asked_for_it: bool,
    /// The chat that asked is cancelling it.
    pub cancelling: bool,
}

/// A report that is taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Taken<'a> {
    /// How the chat said its work ended.
    pub said: &'a TaskReport,
    /// Whether it is its stop's one report.
    pub last_words: bool,
}

/// **Whether a report of the chat dispatched as `from` is taken**, or why not, in the sentence
/// the chat is told. `task` is how it says the work ended, which only an older command line
/// leaves out.
pub fn taken<'a>(
    from: &HandedFrom,
    task: Option<&'a TaskReport>,
    stop: Stop,
) -> Result<Taken<'a>, String> {
    // **A cancel's one report is an ordinary report** (#1459): its outcome is `cancelled`, and it
    // carries no word of a stop. Only the person's stop, or purlis's at a limit they set, makes a
    // report the stop's last words.
    let last_words = stop.asked_for_it && !stop.cancelling;
    // **A task's stop takes a report only while one is owed** (#1488): one that reported
    // before the person's stop was recorded ended by itself, and has no second report. A chat
    // handed its work may send its stop's one report whatever it owed, as before.
    let last_words = last_words && (from.mode == Mode::Handoff || from.report == Owed::Due);
    match (from.report, from.mode) {
        (report, Mode::Task) if may_still_report(report, stop.stopping) => {}
        _ if last_words => {}
        // **A handoff owes no report** (#1515, #1471): the work moved to a chat the person
        // reads themselves. Whatever its record says it owes, outside its stop's one turn.
        (_, Mode::Handoff) => {
            return Err(format!(
                "this chat was handed its work, and a handoff owes no report, so '{}' is not \
                 waiting on one. Say what you found to the person instead",
                from.name
            ));
        }
        (Owed::Nothing, Mode::Task) => {
            return Err(format!(
                "'{}' is not waiting on a report from this chat",
                from.name
            ));
        }
        // One owed is always taken above.
        (Owed::Due | Owed::Sent | Owed::Again | Owed::Waiting { .. }, Mode::Task) => {
            return Err(format!(
                "this chat has already reported to '{}', and a dispatched task gets one \
                 report — already reported",
                from.name
            ));
        }
        // purlis reported for it (#1443): its program had ended, or its tab was closed and
        // reopened, before it said a word. That was the task's one report.
        (Owed::Failed, _) => {
            return Err(format!(
                "purlis already told '{}' that this chat ended without a report, and a task \
                 gets one report — already reported. Say what you found to the person instead",
                from.name
            ));
        }
    }
    // **Every report says how the work ended** (#1471): a line without it was written by an
    // older `purlis handoff report`, and is answered with the command that sends one. That
    // holds for a chat an older build opened by a handoff that asked for a report, too, which
    // is read as a task (#1519).
    let Some(said) = task else {
        return Err(format!(
            "this chat owes '{}' a report, and a report says how the work ended. Send it with \
             `purlis dispatch report --outcome done \"<what you did and found>\"`, or \
             --outcome blocked or failed",
            from.name
        ));
    };
    // A handoff's outcome is the chat's own word on its record, but for the one purlis alone says
    // (#1981). A task's is settled by what its holder knows ([`outcome_for`]).
    if from.mode == Mode::Handoff && said.outcome == handback::Outcome::LastMessage {
        return Err(crate::dispatched::NOT_LAST_MESSAGE.to_owned());
    }
    Ok(Taken { said, last_words })
}

/// **Whether a task that owes `report` may still send one**, and so may still talk with the chat
/// that asked for it: while it owes its report, and while it may send one more. `stopping` says
/// the person, or a limit they set, is stopping it, after which it sends no more than it owed.
pub fn may_still_report(report: Owed, stopping: bool) -> bool {
    match report {
        Owed::Due => true,
        // **A task kept open reports once more** (#1768): its report came out blocked, or the
        // person took it up again after it. **One waiting on its request reports each fix it was
        // told** (#10641), and goes on waiting; a cancel of it takes its last report (#10636),
        // which ends the wait. Not once the person's stop is recorded: a task that had reported
        // has no report of its stop's (#1488).
        Owed::Again | Owed::Waiting { .. } => !stopping,
        Owed::Nothing | Owed::Sent | Owed::Failed => false,
    }
}

/// **The outcome a task's report is delivered with**, given the one its chat `said` (#1441): a
/// `cancelled` task's is that whatever it says, and no other task's can be. Nor can any say the
/// one purlis alone says (#1981).
pub fn outcome_for(cancelled: bool, said: handback::Outcome) -> Result<handback::Outcome, String> {
    use handback::Outcome;
    match (cancelled, said) {
        (true, _) => Ok(Outcome::Cancelled),
        (false, Outcome::Cancelled) => Err(crate::dispatched::NOT_CANCELLED.to_owned()),
        (false, Outcome::LastMessage) => Err(crate::dispatched::NOT_LAST_MESSAGE.to_owned()),
        (false, said) => Ok(said),
    }
}

/// What the holder of a task that reports knows of it, and its chat does not say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Known {
    /// Whether the chat that asked cancelled it, which is then how it ended ([`outcome_for`]).
    pub cancelled: bool,
    /// Its session record, project-relative, where it has one.
    pub record: Option<String>,
    /// Whether the person typed in its pane, and only the fact (#1442).
    pub stepped_in: bool,
    /// Whether the report before this one came out blocked, by its dispatch's record: a `done` one
    /// after it is as good as a first (#11059).
    pub came_out_blocked: bool,
    /// **The branch cut for it** (#1453), from the dispatch's own record and never from what it
    /// says: a chat cannot report another branch as its own.
    pub branch: Option<Branch>,
}

/// **A task's part of the report** `said` by the chat dispatched as `from`, of what is `known` of
/// it. What it says changed is the chat's words, held to the rule its report is, and refused in
/// the same sentence. What it says of branches rides there, quoted as its words.
pub fn task_part(from: &HandedFrom, said: &TaskReport, known: Known) -> Result<Task, String> {
    Ok(Task {
        outcome: outcome_for(known.cancelled, said.outcome)?,
        changed: match said.changed.as_deref() {
            None => None,
            Some(changed) => {
                Some(crate::handoff::report_summary(changed).map_err(|bad| bad.say())?)
            }
        },
        record: known.record,
        by_person: from.by_person,
        unreported: false,
        stepped_in: known.stepped_in,
        branch: known.branch,
    })
}

/// **The word that a report is the one its task's stop asked for** (#1488, V100-6): purlis's own,
/// which carries the report quoted as data, names the tasks stopped `below` it, and says the
/// `limit` where it was purlis's stop at one the person set (#1512). Its session record and its
/// branch are named by the report's own part.
pub fn stopped_reporting(from: &HandedFrom, below: Vec<String>, limit: Option<Reached>) -> Stopped {
    Stopped {
        wrote: true,
        task: true,
        by_person: from.by_person,
        record: None,
        below,
        limit,
        branch: None,
    }
}

/// **Whether a report of the task dispatched as `from` leaves it waiting on its request**
/// (#10641): it waits on one, and the chat that asked is not `cancelling` it.
pub fn goes_on_waiting(from: &HandedFrom, cancelling: bool) -> bool {
    from.report.request().is_some() && !cancelling
}

/// **Whether a report of the task dispatched as `from` that came out as `outcome` may start it
/// waiting on its request** (#10659): its first report, `done`, with nobody stopping or cancelling
/// it, or the first `done` one after it `came_out_blocked` (#11059,
/// [`dispatchrecord::Record::ended_blocked`]). Never one after a report purlis made from its last
/// message, and one whose wait is over does not wait again.
pub fn may_start_waiting(
    from: &HandedFrom,
    came_out_blocked: bool,
    outcome: dispatchrecord::Outcome,
    stop: Stop,
) -> bool {
    from.mode == Mode::Task
        && (from.report == Owed::Due || (from.report == Owed::Again && came_out_blocked))
        && outcome == dispatchrecord::Outcome::Done
        && !(stop.stopping || stop.cancelling || stop.asked_for_it)
}

/// How a report lands on its dispatch's record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lands {
    /// The record goes on, and keeps it among the earlier ones (#10641).
    WhileItWaits,
    /// The record ended with the report before: it ends with this one, and keeps that one too
    /// (#1768).
    OnceMore,
    /// The record ends with it.
    AsItsEnd,
}

/// **How a report of the chat dispatched as `from` lands on its record**. `waits` says it goes on
/// waiting on its request ([`goes_on_waiting`]).
pub fn lands(from: &HandedFrom, waits: bool) -> Lands {
    if waits {
        Lands::WhileItWaits
    } else if from.report == Owed::Again {
        Lands::OnceMore
    } else {
        Lands::AsItsEnd
    }
}

/// **What the dispatch's record says of a report** (#1452) that says `outcome`, of a chat
/// started as `mode`: a task's outcome as its holder has it, and a handed-off chat's as it said
/// it (#1471). Nobody cancels a handoff, so a handoff that says so is recorded as done.
pub fn recorded_as(outcome: handback::Outcome, mode: Mode) -> dispatchrecord::Outcome {
    match outcome {
        handback::Outcome::Blocked => dispatchrecord::Outcome::Blocked,
        handback::Outcome::Failed => dispatchrecord::Outcome::Failed,
        // A task its asking chat cancelled is recorded as that, and not as a failure of the
        // work (D-1441-15, D-T59-j5).
        handback::Outcome::Cancelled if mode == Mode::Task => dispatchrecord::Outcome::Cancelled,
        handback::Outcome::Cancelled | handback::Outcome::Done => dispatchrecord::Outcome::Done,
        // purlis's word alone (#1981), refused from a chat: a handoff's by [`taken`], a task's by
        // [`outcome_for`].
        handback::Outcome::LastMessage => dispatchrecord::Outcome::LastMessage,
    }
}

/// **What a chat owes once a report of it recorded as `outcome` is delivered.** A task's report
/// that came out blocked leaves it one more (#1768), unless it is its stop's (`last_words`): the
/// stop ends it. **So does one purlis made from its last message** (#1981): the task may still
/// send its own. A task waiting on its request goes on waiting, and is not asked of here.
pub fn owes_after(mode: Mode, outcome: dispatchrecord::Outcome, last_words: bool) -> Owed {
    use dispatchrecord::Outcome;
    let more = matches!(outcome, Outcome::Blocked | Outcome::LastMessage);
    if mode == Mode::Task && !last_words && more {
        Owed::Again
    } else {
        Owed::Sent
    }
}

/// **Who ended a chat that reported, and how**, for its record. A report a chat sends in the one
/// turn its stop gave it (`last_words`) is still a stop's: the person ended it, or purlis `at a
/// limit` they set (#1512), whatever it says of itself, and its row does not fold (#1485).
pub fn stopped_by(last_words: bool, at_a_limit: bool) -> (Option<EndedBy>, Option<EndedWay>) {
    let by = last_words.then_some(if at_a_limit {
        EndedBy::Limit
    } else {
        EndedBy::Person
    });
    (by, last_words.then_some(EndedWay::Stopped))
}

/// **Who closed a task that had not reported**, and the words its record ends with (#1452,
/// D-T59-j10): the person closed it, or purlis did at a limit the person set (#1512), and it did
/// not fail by itself.
pub fn closed_by(at_a_limit: bool) -> (EndedBy, &'static str) {
    if at_a_limit {
        (EndedBy::Limit, handback::CLOSED_AT_A_LIMIT)
    } else {
        (EndedBy::Person, handback::CLOSED)
    }
}

/// **What is said of a task whose program ended on its own before it reported** (#1443): that it
/// went without a report, or that it ended `with_its_runner`, gone for good (#4420), or was
/// `left_behind` on another engine (#8473).
pub fn ended_saying(with_its_runner: bool, left_behind: bool) -> &'static str {
    if with_its_runner {
        handback::ENDED_WITH_ITS_RUNNER
    } else if left_behind {
        handback::ENDED_LEFT_BEHIND
    } else {
        handback::UNREPORTED
    }
}

/// **Whether `record` is of a dispatch its session host ended as unreported** (#2226): its
/// program ended while no window held the project ([`dispatchrecord::ended_unwatched`]).
pub fn settled_by_its_host(record: &Record) -> bool {
    !record.running() && record.ended_by == Some(EndedBy::Unreported)
}

/// **Whether the chat that asked was handed its host's word already**, of a dispatch that is
/// [`settled_by_its_host`]. Its host marks a report it settles as owed, and a hand-over takes
/// that mark. **But never for a task the person started** (D-1443-9): it is owed to no chat, so
/// none was told.
pub fn told_by_its_host(settled: &Record) -> bool {
    settled.undelivered.is_none() && !settled.asker.by_person
}

/// What the holder of a stopped chat knows of it, for the word that says so ([`stopped`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StoppedChat {
    /// Whether it sent a last report before it ended.
    pub wrote: bool,
    /// Its session record, project-relative, where it has one.
    pub record: Option<String>,
    /// The tasks ended with it, below it, by name.
    pub below: Vec<String>,
    /// The limit it was stopped at, where it was stopped at one.
    pub limit: Option<Reached>,
    /// The branch it was given a worktree on, where it was given one.
    pub branch: Option<Branch>,
}

/// **The word that the chat dispatched as `from` was stopped** (D-T59-j3), of what is known of it.
/// Whose task it was, what was ended with it, at which limit and where its work is are said of a
/// task alone. That it wrote a last report is said of a handed-off chat alone: a task that sent
/// one was told of as it reported (#1488).
pub fn stopped(from: &HandedFrom, chat: StoppedChat) -> Stopped {
    let task = from.mode == Mode::Task;
    Stopped {
        wrote: chat.wrote && !task,
        task,
        by_person: task && from.by_person,
        record: chat.record,
        below: if task { chat.below } else { Vec::new() },
        limit: chat.limit.filter(|_| task),
        // Where the stopped task's work is, by the holder's record of what was cut (#1472).
        branch: chat.branch.filter(|_| task),
    }
}

/// **How the task whose report is `task` came to nothing**, which the chat that asked is flagged
/// for (#1491): `None` for one that finished as done or cancelled.
pub fn flagged(task: &Task) -> Option<HowFailed> {
    if task.unreported {
        Some(HowFailed::Unreported)
    } else if task.outcome == handback::Outcome::LastMessage {
        // The person reads what it said: purlis sent it, and the task did not (#1981).
        Some(HowFailed::LastMessage)
    } else if matches!(
        task.outcome,
        handback::Outcome::Failed | handback::Outcome::Blocked
    ) {
        Some(HowFailed::Failed)
    } else {
        None
    }
}

/// Where what a chat says to the chat that asked goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Goes {
    /// To the chat that asked, for its next turn.
    ToTheAsker,
    /// To the workspace that chat asked from, for the next chat to start there: it has gone.
    ToItsWorkspace,
    /// To no chat at all. **A task the person started, whose tab chat is gone, is the person's
    /// and nobody else's** (D-1443-9): its report is not handed to whichever chat starts next in
    /// that workspace, which never asked for it and would read it as its own business.
    ToThePerson,
}

/// **Where a report of the chat dispatched as `from` goes.** `asker_reads` says the chat that
/// asked is open and its program still runs: one that has ended never fires the prompt its report
/// waits for.
pub fn goes_to(from: &HandedFrom, asker_reads: bool) -> Goes {
    match (asker_reads, from.by_person) {
        (true, _) => Goes::ToTheAsker,
        (false, true) => Goes::ToThePerson,
        (false, false) => Goes::ToItsWorkspace,
    }
}

/// The chat a hand-back is from, by its holder's own record of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sender<'a> {
    /// As the person sees it.
    pub name: &'a str,
    /// The pool whose runner it runs on, where it runs on one.
    pub pool: Option<&'a str>,
    /// The workspace it works in, where it works in one.
    pub workspace: Option<Place>,
}

/// **The hand-back itself**: `summary` from `sender`, dispatched as `from`, to the chat shown as
/// `to`, with a task's part where it is a task's report and purlis's own word where the chat was
/// stopped.
pub fn written(
    from: &HandedFrom,
    sender: Sender<'_>,
    to: &str,
    summary: String,
    task: Option<Task>,
    stopped: Option<Stopped>,
) -> Handback {
    // **A report from a chat on a pool's runner names the pool** after the chat, as its
    // messages do, so the chat that asked knows it came from a runner.
    let said_from = match sender.pool {
        Some(pool) => crate::dispatchtalk::from_a_pool(sender.name, pool),
        None => sender.name.to_owned(),
    };
    Handback {
        // The stop's word is purlis's own line, so the name is written as that line can
        // carry it (D-T59-j11). So is a task's report, purlis's or its own: its heading is
        // purlis's and draws the name in a code span. A handoff's name is a chat's, as it
        // stands.
        from: if stopped.is_some() || task.is_some() {
            handback::in_purlis_s_line(&said_from)
        } else {
            said_from
        },
        from_workspace: sender.workspace.unwrap_or_else(|| from.workspace.clone()),
        to: to.to_owned(),
        to_workspace: from.workspace.clone(),
        summary,
        task,
        answered: None,
        stopped,
    }
}

#[cfg(test)]
mod tests;
