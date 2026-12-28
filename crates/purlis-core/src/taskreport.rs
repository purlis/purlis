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

/// How the chat that reports stands with a stop of it. **A cancel by the chat that asked is no
/// stop here**: the report it asks for is an ordinary one (#1459).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Stop {
    /// The person, or a limit they set, is stopping it.
    pub stopping: bool,
    /// This is the one report its stop asked for.
    pub asked_for_it: bool,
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
    let _ = (from, task, stop);
    unimplemented!()
}

/// What the holder of a task that reports knows of it, and its chat does not say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Known {
    /// How it ended: a cancelled task's outcome is its holder's record, whatever its chat says
    /// (#1441).
    pub outcome: handback::Outcome,
    /// Its session record, project-relative, where it has one.
    pub record: Option<String>,
    /// Whether the person typed in its pane, and only the fact (#1442).
    pub stepped_in: bool,
    /// **The branch cut for it** (#1453), from the dispatch's own record and never from what it
    /// says: a chat cannot report another branch as its own.
    pub branch: Option<Branch>,
}

/// **A task's part of the report** `said` by the chat dispatched as `from`, of what is `known` of
/// it. What it says changed is the chat's words, held to the rule its report is, and refused in
/// the same sentence. What it says of branches rides there, quoted as its words.
pub fn task_part(from: &HandedFrom, said: &TaskReport, known: Known) -> Result<Task, String> {
    let _ = (from, said, known);
    unimplemented!()
}

/// **The word that a report is the one its task's stop asked for** (#1488, V100-6): purlis's own,
/// which carries the report quoted as data, names the tasks stopped `below` it, and says the
/// `limit` where it was purlis's stop at one the person set (#1512). Its session record and its
/// branch are named by the report's own part.
pub fn stopped_reporting(from: &HandedFrom, below: Vec<String>, limit: Option<Reached>) -> Stopped {
    let _ = (from, below, limit);
    unimplemented!()
}

/// **Whether a report of the task dispatched as `from` leaves it waiting on its request**
/// (#10641): it waits on one, and the chat that asked is not `cancelling` it.
pub fn goes_on_waiting(from: &HandedFrom, cancelling: bool) -> bool {
    let _ = (from, cancelling);
    unimplemented!()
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
    let _ = (from, waits);
    unimplemented!()
}

/// **What the dispatch's record says of a report** (#1452) that says `outcome`, of a chat
/// started as `mode`: a task's outcome as its holder has it, and a handed-off chat's as it said
/// it (#1471). Nobody cancels a handoff, so a handoff that says so is recorded as done.
pub fn recorded_as(outcome: handback::Outcome, mode: Mode) -> dispatchrecord::Outcome {
    let _ = (outcome, mode);
    unimplemented!()
}

/// **What a chat owes once a report of it recorded as `outcome` is delivered.** A task's report
/// that came out blocked leaves it one more (#1768), unless it is its stop's (`last_words`): the
/// stop ends it. A task waiting on its request goes on waiting, and is not asked of here.
pub fn owes_after(mode: Mode, outcome: dispatchrecord::Outcome, last_words: bool) -> Owed {
    let _ = (mode, outcome, last_words);
    unimplemented!()
}

/// **Who ended a chat that reported, and how**, for its record. A report a chat sends in the one
/// turn its stop gave it (`last_words`) is still a stop's: the person ended it, or purlis `at a
/// limit` they set (#1512), whatever it says of itself, and its row does not fold (#1485).
pub fn stopped_by(last_words: bool, at_a_limit: bool) -> (Option<EndedBy>, Option<EndedWay>) {
    let _ = (last_words, at_a_limit);
    unimplemented!()
}

/// **Who closed a task that had not reported**, and the words its record ends with (#1452,
/// D-T59-j10): the person closed it, or purlis did at a limit the person set (#1512), and it did
/// not fail by itself.
pub fn closed_by(at_a_limit: bool) -> (EndedBy, &'static str) {
    let _ = at_a_limit;
    unimplemented!()
}

/// **What is said of a task whose program ended on its own before it reported** (#1443): that it
/// went without a report, or that it ended `with_its_runner`, gone for good (#4420), or was
/// `left_behind` on another engine (#8473).
pub fn ended_saying(with_its_runner: bool, left_behind: bool) -> &'static str {
    let _ = (with_its_runner, left_behind);
    unimplemented!()
}

/// **Whether `record` is of a dispatch its session host ended as unreported** (#2226): its
/// program ended while no window held the project ([`dispatchrecord::ended_unwatched`]).
pub fn settled_by_its_host(record: &Record) -> bool {
    let _ = record;
    unimplemented!()
}

/// **Whether the chat that asked was handed its host's word already**, of a dispatch that is
/// [`settled_by_its_host`]. Its host marks a report it settles as owed, and a hand-over takes
/// that mark. **But never for a task the person started** (D-1443-9): it is owed to no chat, so
/// none was told.
pub fn told_by_its_host(settled: &Record) -> bool {
    let _ = settled;
    unimplemented!()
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
    let _ = (from, chat);
    unimplemented!()
}

/// **How the task whose report is `task` came to nothing**, which the chat that asked is flagged
/// for (#1491): `None` for one that finished as done or cancelled.
pub fn flagged(task: &Task) -> Option<HowFailed> {
    let _ = task;
    unimplemented!()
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
    let _ = (from, asker_reads);
    unimplemented!()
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
    let _ = (from, sender, to, summary, task, stopped);
    unimplemented!()
}

#[cfg(test)]
mod tests;
