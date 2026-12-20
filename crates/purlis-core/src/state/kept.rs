// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The board, kept in the session host** (#2194).
//!
//! With chats in the session host, the host keeps each held project's board, and it outlives the
//! window. The window keeps a copy it reads from, so none of its reads waits on the link, and
//! each move the window makes on its copy is told to the host in the order it was made
//! ([`Board::told_to`]). The host makes the same move on its own board ([`Board::make`]), so the
//! two read the same. While no window holds the project, the host moves its board by the lines
//! its hooks write ([`Board::hear`]). A window that holds the project again takes the host's
//! board whole ([`Board::kept`], [`Board::keep`]): every chat's state and Needs you as the host
//! kept them.
//!
//! A board moves the same way from the same moves: nothing on it reads a clock or the machine.
//! Only when a chat last moved ([`Board::moved_at`]) is the process's own count; a board taken
//! whole keeps the host's counts, and this process counts on from the highest.

use std::collections::BTreeMap;
use std::sync::Arc;

use super::{Board, FailedTask, Need, Tracked, Waits};
use crate::hookwire::{Report, Speaker};

/// One move of a chat on the board: what each of [`Board`]'s moving calls is told as, and what
/// [`Board::make`] makes.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case", tag = "move")]
pub enum Move {
    /// [`Board::opened`]: by whether its harness reports its own process.
    Opened {
        reports_its_process: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        conversation: Option<String>,
        /// [`Board::opened_as`]: a grade's chat, never in the queue (#3583).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        kept_from_the_window: bool,
    },
    /// [`Board::closed`].
    Closed,
    /// [`Board::reported_while`].
    Reported { report: Report, waits: Waits },
    /// [`Board::rested`].
    Rested,
    /// [`Board::own_work_lapsed`].
    OwnWorkLapsed { now: i64, waits: Waits },
    /// [`Board::blocked_while_waiting`].
    BlockedWhileWaiting,
    /// [`Board::block_withdrawn`] (R-290).
    BlockWithdrawn,
    /// [`Board::task_failed`].
    TaskFailed { failed: FailedTask },
    /// [`Board::failures_seen`].
    FailuresSeen,
    /// [`Board::failure_cleared`].
    FailureCleared { id: String },
    /// [`Board::child_heard`].
    ChildHeard { agent: String },
    /// [`Board::ignored`].
    Ignored,
    /// [`Board::replied`].
    Replied,
    /// [`Board::answered`].
    Answered,
    /// [`Board::answered_by`].
    AnsweredBy {
        asker: crate::harness::hooked::Asker,
    },
    /// [`Board::hook_gave_up`] (R-204).
    HookGaveUp {
        speaker: Speaker,
        asker: crate::harness::hooked::Asker,
    },
    /// [`Board::tool_said_by`].
    ToolSaidBy {
        speaker: Speaker,
        said: crate::doing::Said,
    },
    /// [`Board::child_tool_said_by`].
    ChildToolSaidBy {
        agent: String,
        speaker: Speaker,
        said: crate::doing::Said,
    },
    /// [`Board::exited`].
    Exited {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        code: Option<i32>,
    },
    /// [`Board::reported_back`].
    ReportedBack { from: String },
    /// [`Board::stopped_below`].
    StoppedBelow { from: String },
    /// [`Board::needs`].
    Needs { need: Need },
    /// [`Board::reported_to_its_asker`].
    ReportedToItsAsker,
    /// [`Board::commit_refused`].
    CommitRefused { what: String },
    /// [`Board::keep_said`] (#4709): what its turns last ended saying, masked already.
    Said {
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        said: Vec<String>,
    },
}

/// What is told each move a board makes, with the chat's number, in the order the board made
/// them: under the hold of whoever holds the board, so it must not reach back into it.
pub type Keeper = Arc<dyn Fn(u32, &Move) + Send + Sync + 'static>;

/// Who a board tells its moves, if anyone.
#[derive(Default, Clone)]
pub(super) struct Told(Option<Keeper>);

impl std::fmt::Debug for Told {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if self.0.is_some() {
            "Told(kept)"
        } else {
            "Told(none)"
        })
    }
}

/// A whole board, as one process keeps it for another to take ([`Board::kept`]).
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Kept {
    chats: BTreeMap<u32, Tracked>,
}

impl Kept {
    /// The chats it holds, by number.
    pub fn chats(&self) -> impl Iterator<Item = u32> + '_ {
        self.chats.keys().copied()
    }

    /// **The same board without what any chat said** (#4709): what a host answers where the
    /// whole would not fit one answer, so a window still takes every chat's state and Needs
    /// you, and only the strip's text is lost to the relaunch.
    pub fn without_said(mut self) -> Self {
        for tracked in self.chats.values_mut() {
            tracked.said.clear();
        }
        self
    }

    /// What each chat's turns last ended saying, by number, for those that said any (#4709).
    pub fn said(&self) -> impl Iterator<Item = (u32, &[String])> + '_ {
        self.chats
            .iter()
            .filter(|(_, tracked)| !tracked.said.is_empty())
            .map(|(number, tracked)| (*number, tracked.said.as_slice()))
    }
}

impl Board {
    /// Tell `keeper` every move this board makes from now on, in the order it makes them
    /// (#2194): what keeps the session host's board the same as this one.
    pub fn told_to(&mut self, keeper: Keeper) {
        self.told = Told(Some(keeper));
    }

    /// Tells whoever keeps this board of the move `moved` makes of chat `number`.
    pub(super) fn tell(&self, number: u32, moved: impl FnOnce() -> Move) {
        if let Some(keeper) = &self.told.0 {
            keeper(number, &moved());
        }
    }

    /// Makes `moved` of chat `number`, as the call it names would: whether anything a reader
    /// can see changed.
    pub fn make(&mut self, number: u32, moved: Move) -> bool {
        match moved {
            Move::Opened {
                reports_its_process,
                conversation,
                kept_from_the_window,
            } => {
                self.opened_reporting(
                    number,
                    reports_its_process,
                    conversation,
                    kept_from_the_window,
                );
                true
            }
            Move::Closed => {
                self.closed(number);
                true
            }
            // A report names its own chat: the move's number is the one it was told under.
            Move::Reported { report, waits } => {
                number == report.chat && self.reported_while(&report, waits)
            }
            Move::Rested => self.rested(number),
            Move::OwnWorkLapsed { now, waits } => self.own_work_lapsed(number, now, waits),
            Move::BlockedWhileWaiting => self.blocked_while_waiting(number),
            Move::BlockWithdrawn => self.block_withdrawn(number),
            Move::TaskFailed { failed } => self.task_failed(number, failed),
            Move::FailuresSeen => self.failures_seen(number),
            Move::FailureCleared { id } => self.failure_cleared(number, &id),
            Move::ChildHeard { agent } => self.child_heard(number, &agent),
            Move::Ignored => self.ignored(number),
            Move::Replied => self.replied(number),
            Move::Answered => self.answered(number),
            Move::AnsweredBy { asker } => self.answered_by(number, &asker),
            Move::HookGaveUp { speaker, asker } => self.hook_gave_up(number, &speaker, &asker),
            Move::ToolSaidBy { speaker, said } => self.tool_said_by(number, &speaker, &said),
            Move::ChildToolSaidBy {
                agent,
                speaker,
                said,
            } => self.child_tool_said_by(number, &agent, &speaker, &said),
            Move::Exited { code } => self.exited(number, code),
            Move::ReportedBack { from } => self.reported_back(number, &from),
            Move::StoppedBelow { from } => self.stopped_below(number, &from),
            Move::Needs { need } => self.needs(number, need),
            Move::ReportedToItsAsker => {
                self.reported_to_its_asker(number);
                false
            }
            Move::CommitRefused { what } => self.commit_refused(number, &what),
            Move::Said { said } => {
                self.keep_said(number, &said);
                false
            }
        }
    }

    /// The whole board, for another process to take.
    pub fn kept(&self) -> Kept {
        Kept {
            chats: self.chats.clone(),
        }
    }

    /// **Chat `number`'s last turn-end messages are `said` now** (#4709), oldest first, as the
    /// window's ledger keeps them: masked, bounded, cleared on the person's answer. Told to
    /// whoever keeps this board where it changed. A chat not on the board keeps nothing.
    pub fn keep_said(&mut self, number: u32, said: &[String]) {
        let Some(tracked) = self.chats.get_mut(&number) else {
            return;
        };
        if tracked.said == said {
            return;
        }
        tracked.said = said.to_vec();
        self.tell(number, || Move::Said {
            said: said.to_vec(),
        });
    }

    /// What chat `number`'s turns last ended saying, as kept ([`Board::keep_said`]).
    pub fn said_of(&self, number: u32) -> &[String] {
        self.chats
            .get(&number)
            .map_or(&[][..], |tracked| tracked.said.as_slice())
    }

    /// Takes `kept` as this board, whole, in place of what it held: every chat as it was
    /// kept, when it last moved included. This process's count of moves goes on from the
    /// highest it took, so a move made here is later than every one kept.
    pub fn keep(&mut self, kept: Kept) {
        let highest = kept
            .chats
            .values()
            .map(|tracked| tracked.moved_at)
            .max()
            .unwrap_or(0);
        super::MOVES.fetch_max(highest, std::sync::atomic::Ordering::Relaxed);
        self.chats = kept.chats;
    }

    /// What line `heard`, which a held project's hooks wrote, moves on this board where no
    /// window is there to decide it: what the window's own hearing moves for it, with nothing
    /// said of what a chat waits on, so the end of a turn is the person's. Whether anything a
    /// reader can see changed.
    pub fn hear(&mut self, heard: &crate::hookwire::relay::Heard) -> bool {
        self.hear_at(heard, 0)
    }

    /// [`Board::hear`], with `now`, the hearing process's clock in seconds since 1970: what a
    /// turn's end on work of its own is stamped at (#3878, [`Waits::now`]).
    pub fn hear_at(&mut self, heard: &crate::hookwire::relay::Heard, now: i64) -> bool {
        self.hear_by(heard, now, None)
    }

    /// [`Board::hear_at`], where `by` says what each chat waits on, from the project's reopen
    /// record and the programs the host runs (#2244, [`Board::waits_by_the_record`]): the end of
    /// a turn a task below still works for, or the chat that dispatched it can still answer, is
    /// held as the window would hold it, not the person's. With nothing, nothing is said of what
    /// a chat waits on.
    pub fn hear_by(
        &mut self,
        heard: &crate::hookwire::relay::Heard,
        now: i64,
        by: Option<&ByTheRecord<'_>>,
    ) -> bool {
        use crate::hookwire::relay::Heard;
        match heard {
            Heard::Report(report) => {
                // Asked only of what can end the chat's own turn or nudge it after one, as the
                // window asks.
                let waits = match by {
                    Some(by) if ends_or_nudges_a_turn(report) => {
                        self.waits_by_the_record(by, report.chat)
                    }
                    _ => Waits::default(),
                };
                let was_running = self.state(report.chat) == super::State::Running;
                let mut changed = self.reported_while(report, Waits { now, ..waits });
                // A chat that leaves its turn, by whatever line, may be what another's held end
                // waited on: a dispatcher in no turn no longer answers its task (#2244). A
                // `Stop`, an API error's `StopFailure`, a clear or a resume in the middle of the
                // turn and a `SessionEnd` each leave it, so the board says, not the hook's name.
                if let Some(by) = by
                    && was_running
                    && self.state(report.chat) != super::State::Running
                {
                    changed |= self.settle_by_the_record(by);
                }
                // A turn the person began answers what the last ones said (#4709), as the
                // window's ledger has it; a background turn over their wait leaves it.
                if report.event == crate::state::Event::UserPromptSubmit
                    && report.agent.is_none()
                    && !self.background_turn(report.chat)
                {
                    self.keep_said(report.chat, &[]);
                }
                changed
            }
            // What a turn ended saying, kept as the window keeps it (#4709): masked and made a
            // report's text, the last few.
            Heard::Output(output) => {
                if let crate::hookwire::Output::Final { text } = &output.turn_output
                    && self.spoken_by(output.chat, &output.speaker)
                {
                    let mut said = self.said_of(output.chat).to_vec();
                    said.push(crate::handback::last_message_summary(Some(text)));
                    let over = said.len().saturating_sub(crate::dispatched::SAID_KEPT);
                    said.drain(..over);
                    self.keep_said(output.chat, &said);
                }
                false
            }
            Heard::Refused(refused) => self.commit_refused(refused.chat, &refused.commit_refused),
            Heard::Tool(call) => {
                // A refused root update raises nothing (#3877): the chat retries it with
                // `purlis worktree update`.
                call.agent
                    .as_ref()
                    .is_some_and(|agent| self.child_heard(call.chat, agent))
            }
            Heard::Doing(doing) => {
                if !doing.doing.goes_on_past_a_prompt() && !doing.doing.starts_a_tool_of_its_own() {
                    return false;
                }
                match &doing.agent {
                    Some(agent) => {
                        self.child_tool_said_by(doing.chat, agent, &doing.speaker, &doing.doing)
                    }
                    None => self.tool_said_by(doing.chat, &doing.speaker, &doing.doing),
                }
            }
            _ => false,
        }
    }

    /// The chats on the board, by number.
    pub fn chats(&self) -> impl Iterator<Item = u32> + '_ {
        self.chats.keys().copied()
    }

    /// **What chat `chat` waits on that is not the person, by `by` and this board, where no
    /// window is there to say** (#2244): the records the window reads its own answer from (its
    /// chats' task links, each kept in the project's reopen record), so a window that comes back
    /// finds what it would have found had it stayed.
    ///
    /// - **The tasks below it still owing their report**, at any depth, down task links only and
    ///   through every task on the way, as the window's walk goes: not a task the person asked
    ///   for from its tab, nor anything below one. A task is still at work while the host runs
    ///   its program and this board has not seen it end.
    /// - **Whether it is a task the chat that dispatched it waits on**, while that chat is in a
    ///   turn in a program the host runs: its next move is that chat's. **Never while that
    ///   chat's own turn has ended**, held on its tasks or waiting on the person: with no window
    ///   nothing types it a line as a task's turn ends, so a hold on it would be a hold on a
    ///   chat held on this one, and neither would ever be raised.
    ///
    /// What only the window holds is said as none: a question a task has open with its asker, a
    /// line of purlis's own about to start a turn, a sandbox block's Notice. With no window,
    /// none of them can move.
    pub fn waits_by_the_record(&self, by: &ByTheRecord<'_>, chat: u32) -> Waits {
        use crate::reopen::{Mode, Owed};
        let record = by.record;
        let runs = |number: u32| {
            (by.runs_here)(number)
                && self
                    .chats
                    .get(&number)
                    .is_some_and(|tracked| !tracked.chat.ended)
        };
        let in_a_turn = |number: u32| {
            runs(number)
                && self
                    .chats
                    .get(&number)
                    .is_some_and(|tracked| tracked.chat.state == super::State::Running)
        };
        // Each task in the record, with the chat that dispatched it.
        let tasks: Vec<(u32, &crate::reopen::HandedFrom)> = record
            .chats
            .iter()
            .filter_map(|one| Some((one.number?, one.from.as_ref()?)))
            .filter(|(number, from)| from.mode == Mode::Task && from.chat != *number)
            .collect();
        let its_dispatcher = tasks
            .iter()
            .find(|(number, _)| *number == chat)
            .is_some_and(|(_, from)| !from.by_person && in_a_turn(from.chat));
        let mut owing: u32 = 0;
        let mut seen = vec![chat];
        let mut below = vec![(chat, crate::dispatchdecision::DEEPEST)];
        while let Some((asker, deeper)) = below.pop() {
            if deeper == 0 {
                continue;
            }
            for (number, from) in &tasks {
                if from.chat != asker || from.by_person || seen.contains(number) {
                    continue;
                }
                seen.push(*number);
                below.push((*number, deeper - 1));
                if from.report == Owed::Due && runs(*number) {
                    owing = owing.saturating_add(1);
                }
            }
        }
        Waits {
            tasks: owing,
            its_dispatcher,
            ..Waits::default()
        }
    }

    /// **Each end of turn held on this board that waits on nothing now, by `by`, is the
    /// person's** (#2244, [`Board::waits_by_the_record`]): asked where no window is there to,
    /// as a program ends, as a chat leaves its turn by whatever line, and as the window goes. An
    /// end the window held for what only it could move is asked the same, and is the person's
    /// where nothing here holds it: one held on the chat's own work stays
    /// ([`crate::state::Chat::rested`]).
    /// Whether anything a reader can see changed.
    pub fn settle_by_the_record(&mut self, by: &ByTheRecord<'_>) -> bool {
        let held: Vec<u32> = self
            .chats
            .iter()
            .filter(|(_, tracked)| tracked.chat.held())
            .map(|(number, _)| *number)
            .collect();
        let mut changed = false;
        for chat in held {
            if !self.waits_by_the_record(by, chat).on_something() {
                changed |= self.rested(chat);
            }
        }
        changed
    }
}

/// **What says what a chat waits on where no window is there to** (#2244): the project's reopen
/// record, which keeps each chat's task links as the window keeps them, and which chats' programs
/// the host that keeps the board runs itself. Only such a program's lines and end reach that
/// host, so a chat it does not run (one on a pool, or one its vendor runs) is never one a turn
/// waits on.
#[derive(Clone, Copy)]
pub struct ByTheRecord<'a> {
    /// The project's reopen record, as it is on disk.
    pub record: &'a crate::reopen::Record,
    /// Whether the host runs chat `number`'s program itself, now.
    pub runs_here: &'a dyn Fn(u32) -> bool,
}

/// Whether `report` can end its chat's own turn, or nudge it after one: what the window asks
/// what a chat waits on of (#1491).
pub(crate) fn ends_or_nudges_a_turn(report: &crate::hookwire::Report) -> bool {
    use crate::state::Event;
    report.agent.is_none() && matches!(report.event, Event::Stop | Event::Notification)
}

#[cfg(test)]
pub(crate) mod tests;
