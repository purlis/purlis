// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The one answer to what a chat's report, stop or end comes to** (#2226): [`comes_to`]. What is
//! said to the chat that asked, what the chat owes after it, what its dispatch's record says, and
//! who is told, settled together and in one order, so that no two holders of chats settle them
//! apart. Its caller carries the answer out: what it says first, and the rest only once that is
//! kept.

use super::{
    Goes, Known, Lands, Stop, StoppedChat, closed_by, flagged, goes_on_waiting, goes_to, lands,
    may_start_waiting, owes_after, recorded_as, stopped, stopped_by, stopped_reporting, taken,
    task_part,
};
use crate::dispatchlimits::Reached;
use crate::dispatchrecord::{self, EndedBy, EndedWay};
use crate::handback::{self, Stopped, Task};
use crate::hookwire::{Answer, TaskReport};
use crate::reopen::{HandedFrom, Mode, Owed};
use crate::state::{FailedTask, HowFailed};

/// How the chat stands as the word of it comes, all of it by its holder's own record and read
/// under the one lock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Standing<'a> {
    /// How it was started, and what it owes.
    pub from: &'a HandedFrom,
    /// Whether the chat that asked is open and its program still runs ([`goes_to`]).
    pub asker_reads: bool,
    pub stop: Stop,
    /// The limit it is being stopped at, where it is stopped at one.
    pub limit: Option<Reached>,
    pub known: Known,
}

/// What there is to say of a chat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Word<'a> {
    /// A report: its own, or the one purlis writes for a task that was cancelled.
    Report {
        summary: &'a str,
        /// How it says the work ended, which only an older command line leaves out.
        said: Option<&'a TaskReport>,
        /// The tasks its stop ended below it, by name.
        below: Vec<String>,
        /// The open request the task starts to wait on with this report (#10659), as its holder
        /// read it: heeded only where the report may start a wait ([`may_start_waiting`]).
        starts: Option<u64>,
    },
    /// Its turns ended without a report, and purlis sends its `last` message (#1981).
    LastMessage {
        last: Option<&'a str>,
        /// It waits on its request, and owes a report of a fix it was told (#10641).
        of_a_fix: bool,
    },
    /// Its program ended on its own, which `text` says ([`super::ended_saying`]).
    Ended { text: &'static str },
    /// The person stopped or closed it, or purlis did at a limit they set.
    Stopped {
        /// It sent a last report before it ended.
        wrote: bool,
        /// Whether the chat that asked is told: not where it ends in the same stop.
        tell: bool,
        /// The tasks ended with it, below it, by name.
        below: Vec<String>,
    },
}

/// What a word of a chat comes to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comes {
    /// What is said to the chat that asked, first of all: where it cannot be kept, nothing below
    /// is done.
    pub says: Option<Says>,
    /// What the chat owes from here: `None` where that does not change.
    pub owes: Option<Owed>,
    /// What its dispatch's record says: `None` where it says nothing new.
    pub record: Option<Recorded>,
    /// The chat that asked, where it is to be typed its line once the lock is let go. `None`
    /// where the chats above are only looked at for what they still wait on.
    pub tells: Option<u32>,
    /// Whether this is its stop's one report.
    pub last_words: bool,
}

/// What is said to the chat that asked, or in its place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Says {
    pub summary: String,
    pub task: Option<Task>,
    pub stopped: Option<Stopped>,
    pub goes: Goes,
    /// The place it is kept for, where it does not go to the chat that asked.
    pub kept_for: Option<String>,
    /// It is a later word of a task that was told of before, and takes that one's place.
    pub again: bool,
    /// The task goes on waiting on its request after it.
    pub waits: bool,
    /// What the chat that asked is flagged for.
    pub flags: Option<Flag>,
}

/// What a dispatch's record says of the word.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recorded {
    pub lands: Lands,
    pub outcome: dispatchrecord::Outcome,
    pub text: String,
    pub changed: Option<String>,
    pub by: Option<EndedBy>,
    pub way: Option<EndedWay>,
}

/// A task that came to nothing (#1491), before it is named.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Flag {
    how: HowFailed,
    why: String,
    still_open: bool,
}

impl Flag {
    /// What the report `task`, saying `summary`, is flagged for. Only a task that said itself that
    /// it came to nothing says why: "ended without a report" is the whole of what is known of one
    /// purlis reported for.
    pub fn of(task: &Task, summary: &str) -> Option<Self> {
        let how = flagged(task)?;
        Some(Self {
            how,
            why: if how == HowFailed::Failed {
                summary.to_owned()
            } else {
                String::new()
            },
            // One that reported is still open as a chat, and going to the failure shows it. One
            // whose program died has only its finished row.
            still_open: !task.unreported,
        })
    }

    /// The needs-you item for it: `id` and `name` are its dispatch record's, and `chat` its chat.
    pub fn named(&self, id: &str, name: &str, chat: u32) -> FailedTask {
        let failed = FailedTask::new(id, name, self.how, &self.why);
        if self.still_open {
            failed.of_open_chat(chat)
        } else {
            failed
        }
    }
}

/// How the chat that reported is shown once its report is delivered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shown {
    /// As having reported.
    Reported,
    /// As needing the person: its report reached no chat, and it stays open.
    NeedsThePerson,
    /// As it was.
    AsItWas,
}

impl Comes {
    /// **How the chat is shown.** `ends` says its program is now to be ended, by its holder's
    /// ledger: one that ends at its report is not the person's to read there (#1510).
    pub fn shown(&self, ends: bool) -> Shown {
        let reached = self
            .says
            .as_ref()
            .is_some_and(|says| says.goes == Goes::ToTheAsker);
        if reached || ends {
            Shown::Reported
        } else if self.last_words || self.says.is_none() {
            Shown::AsItWas
        } else {
            Shown::NeedsThePerson
        }
    }

    /// **What the chat that reported is answered**, where the chat that asked is shown as `to`. It
    /// is told that its program will be ended only where it will be (#1485).
    pub fn answer(&self, to: String, ends: bool) -> Answer {
        let kept_for = self.says.as_ref().and_then(|says| says.kept_for.clone());
        if ends {
            Answer::Finished { to, kept_for }
        } else {
            Answer::Reported { to, kept_for }
        }
    }
}

/// **What `word` of the chat that stands so comes to.** Refused in the sentence the chat is told,
/// which only a report is; `None` where there is nothing to say or settle, since it was settled
/// already or its stop or cancel settles it.
pub fn comes_to(at: Standing<'_>, word: Word<'_>) -> Result<Option<Comes>, String> {
    match word {
        Word::Report {
            summary,
            said,
            below,
            starts,
        } => reports(at, summary, said, below, starts).map(Some),
        Word::LastMessage { last, of_a_fix } => Ok(last_message(at, last, of_a_fix)),
        Word::Ended { text } => Ok(ended(at, text)),
        Word::Stopped { wrote, tell, below } => Ok(stops(at, wrote, tell, below)),
    }
}

/// **Whether the end of a chat's program is said by purlis** (#1443): of a task that still owes
/// its report. One being cancelled is reported for by its cancel (#1459).
pub fn an_end_is_said(from: &HandedFrom, cancelling: bool) -> bool {
    owes_its_report(from) && !cancelling
}

/// A task that has not reported, and was not reported for.
fn owes_its_report(from: &HandedFrom) -> bool {
    from.mode == Mode::Task && from.report == Owed::Due
}

fn reports(
    at: Standing<'_>,
    summary: &str,
    said: Option<&TaskReport>,
    below: Vec<String>,
    starts: Option<u64>,
) -> Result<Comes, String> {
    let from = at.from;
    let came_out_blocked = at.known.came_out_blocked;
    let taken = taken(from, said, at.stop)?;
    let summary = crate::handoff::report_summary(summary).map_err(|bad| bad.say())?;
    // **Which kind of report it is, is the holder's record of how the chat was started**, never
    // what the line says. A handed-off chat's is delivered as its words alone (#1471), and what it
    // said of how it ended is kept on its dispatch's record.
    let task = match from.mode {
        Mode::Handoff => None,
        Mode::Task => Some(task_part(from, taken.said, at.known)?),
    };
    let outcome = recorded_as(
        task.as_ref()
            .map_or(taken.said.outcome, |task| task.outcome),
        from.mode,
    );
    let changed = task.as_ref().and_then(|task| task.changed.clone());
    // **A report a task sends once the person's stop is recorded is the stop's** (#1488), whatever
    // it says of itself.
    let stopped =
        (taken.last_words && task.is_some()).then(|| stopped_reporting(from, below, at.limit));
    // A cancelled task's report says so by here, whatever its chat said.
    let starts = starts.filter(|_| may_start_waiting(from, came_out_blocked, outcome, at.stop));
    let waits = goes_on_waiting(from, at.stop.cancelling) || starts.is_some();
    let (by, way) = stopped_by(taken.last_words, at.limit.is_some());
    let says = says(from, at.asker_reads, summary.clone(), task, stopped, waits);
    Ok(Comes {
        tells: (says.goes == Goes::ToTheAsker && from.mode == Mode::Task).then_some(from.chat),
        says: Some(says),
        owes: match starts {
            Some(request) => Some(Owed::Waiting { request }),
            None => (!waits).then(|| owes_after(from.mode, outcome, taken.last_words)),
        },
        record: Some(Recorded {
            lands: lands(from, waits),
            outcome,
            text: summary,
            changed,
            by,
            way,
        }),
        last_words: taken.last_words,
    })
}

fn last_message(at: Standing<'_>, last: Option<&str>, of_a_fix: bool) -> Option<Comes> {
    let from = at.from;
    // Its stop and its cancel each ask for its report themselves.
    let asked_for = at.stop.stopping || at.stop.cancelling;
    let waits = goes_on_waiting(from, false);
    if asked_for || !(owes_its_report(from) || (of_a_fix && waits)) {
        return None;
    }
    let text = last.unwrap_or(handback::NOTHING_SAID).to_owned();
    let task = Task::from_last_message(at.known.record, from.by_person, at.known.stepped_in)
        .on_branch(at.known.branch);
    let outcome = dispatchrecord::Outcome::LastMessage;
    Some(Comes {
        says: Some(says(
            from,
            at.asker_reads,
            text.clone(),
            Some(task),
            None,
            waits,
        )),
        // It may still send its own (#1768).
        owes: (!waits).then(|| owes_after(from.mode, outcome, false)),
        record: Some(Recorded {
            lands: lands(from, waits),
            outcome,
            text,
            changed: None,
            by: None,
            way: None,
        }),
        tells: Some(from.chat),
        last_words: false,
    })
}

fn ended(at: Standing<'_>, text: &'static str) -> Option<Comes> {
    let from = at.from;
    if !an_end_is_said(from, at.stop.cancelling) {
        return None;
    }
    let task = Task::unreported(at.known.record, from.by_person).on_branch(at.known.branch);
    Some(Comes {
        says: Some(says(
            from,
            at.asker_reads,
            text.to_owned(),
            Some(task),
            None,
            false,
        )),
        owes: Some(Owed::Failed),
        record: Some(Recorded {
            lands: Lands::AsItsEnd,
            outcome: dispatchrecord::Outcome::Failed,
            text: text.to_owned(),
            changed: None,
            by: Some(EndedBy::Unreported),
            way: None,
        }),
        tells: Some(from.chat),
        last_words: false,
    })
}

fn stops(at: Standing<'_>, wrote: bool, tell: bool, below: Vec<String>) -> Option<Comes> {
    let from = at.from;
    // A task settled already had reported, by itself or as its stop's one report, or purlis said
    // in its place that it went without one: the chat that asked knows how it ended.
    let task = from.mode == Mode::Task;
    if task && !owes_its_report(from) {
        return None;
    }
    let says = tell.then(|| {
        let word = stopped(
            from,
            StoppedChat {
                wrote,
                record: at.known.record,
                below,
                limit: at.limit,
                branch: at.known.branch,
            },
        );
        says(from, at.asker_reads, String::new(), None, Some(word), false)
    });
    // **A task that still owed its report is settled by it, told or not**, so no word goes on to a
    // workspace for nobody.
    let (by, text) = closed_by(at.limit.is_some());
    Some(Comes {
        says,
        owes: task.then_some(Owed::Failed),
        record: task.then(|| Recorded {
            lands: Lands::AsItsEnd,
            outcome: dispatchrecord::Outcome::Stopped,
            text: text.to_owned(),
            changed: None,
            by: Some(by),
            way: Some(EndedWay::Closed),
        }),
        tells: None,
        last_words: false,
    })
}

fn says(
    from: &HandedFrom,
    asker_reads: bool,
    summary: String,
    task: Option<Task>,
    stopped: Option<Stopped>,
    waits: bool,
) -> Says {
    let goes = goes_to(from, asker_reads);
    // Only the chat that asked is flagged, and never for a task the person stopped, whatever its
    // one short report says of itself (#1488).
    let flags = match (&task, &stopped) {
        (Some(task), None) if goes == Goes::ToTheAsker => Flag::of(task, &summary),
        _ => None,
    };
    Says {
        kept_for: match goes {
            Goes::ToTheAsker => None,
            // By `Place::word`: a workspace's name, or the plane root's word (SI-1b).
            Goes::ToItsWorkspace => Some(from.workspace.word().to_owned()),
            Goes::ToThePerson => Some(handback::FOR_THE_PERSON.to_owned()),
        },
        // A waiting task's report of a fix ends nothing, and is the latest of several (#10641). The
        // report its wait starts with is its first.
        again: from.report.request().is_some() && waits || from.report == Owed::Again,
        summary,
        task,
        stopped,
        goes,
        waits,
        flags,
    }
}

#[cfg(test)]
mod tests;
