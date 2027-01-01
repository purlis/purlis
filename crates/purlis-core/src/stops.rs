// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **How a chat's stop, a task's end and a chat's cancel of its task go**: which chats one takes,
//! what each is asked, when, and when it is ended (#1448, #1488, #1459). The deciding alone:
//! nothing here touches a chat. Who may ask, and what carries an [`Act`] out, is the caller's.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use crate::dispatched;
use crate::state::State;

pub mod asked;
pub mod carries;
pub mod keyed;
pub mod presses;

/// How long a stopped chat has, from the moment its stop begins, to end its last turn. A turn
/// that writes a few lines takes seconds; this is room for a slow machine and a turn that was
/// already under way, and short enough that Stop still means stop.
pub const LAST_TURN: Duration = Duration::from_secs(90);

/// What a stopped chat is sent for its last turn: a handed-off chat, which owes no report but
/// for this one turn. It names the one report command, `purlis dispatch report` (#1471: `purlis
/// handoff report` only refuses now), and says what happens next.
pub const PROMPT: &str = "The person stopped this chat. Start nothing new. In this one turn, \
     report what you did and what is left undone in a few lines, with `purlis dispatch report \
     --outcome blocked \"<summary>\"` (or --outcome done or failed, whichever is true). This \
     chat ends when the turn does.";

/// What a chat being stopped, or a chat below one, is told when it asks to start a chat: by
/// the person, or by purlis at a limit the person set (#1512).
pub const STARTS_NOTHING: &str = "this chat is being stopped; it cannot start a chat";

/// **Whether `chat` is one that is `stopped`, or below one**, where `started` answers the chat that
/// started a chat. The window asks it of the stops its home carries out, and the home of its own.
pub fn below_one_of(
    chat: u32,
    stopped: impl Fn(u32) -> bool,
    started: impl Fn(u32) -> Option<u32>,
) -> bool {
    // A lineage is at most a few deep; the bound is for one that loops.
    std::iter::successors(Some(chat), |one| started(*one))
        .take(64)
        .any(stopped)
}

/// What a restart of a chat being stopped is refused with.
pub const NOT_STARTED_AGAIN: &str = "This chat is being stopped, so it is not started again.";

/// [`PROMPT`], for a chat that was dispatched as a task: its report says how it ended, and has
/// a command of its own.
pub const TASK_PROMPT: &str = "The person stopped this task. Start nothing new. In this one \
     turn, report what you did and what is left undone in a few lines, with `purlis dispatch report \
     --outcome blocked \"<summary>\"` (or --outcome done or failed, whichever is true). This \
     chat ends when the turn does.";

/// [`TASK_PROMPT`], for a task purlis stops at a limit the person set (#1512): the same one
/// short turn, and the truth of who stops it.
pub const TASK_AT_A_LIMIT_PROMPT: &str = "purlis is stopping this task: it reached the time \
     limit the person set for a task. Start nothing new. In this one turn, report what you did \
     and what is left undone in a few lines, with `purlis dispatch report --outcome blocked \
     \"<summary>\"` (or --outcome done or failed, whichever is true). This chat ends when the \
     turn does.";

/// [`TASK_AT_A_LIMIT_PROMPT`], for a task below one purlis stops at its time limit: its own
/// time is not what is up.
pub const TASK_ABOVE_AT_A_LIMIT_PROMPT: &str = "purlis is stopping this task: the task above it, \
     which dispatched it, reached the time limit the person set, and a task's own tasks stop \
     with it. Start nothing new. In this one turn, report what you did and what is left undone \
     in a few lines, with `purlis dispatch report --outcome blocked \"<summary>\"` (or --outcome \
     done or failed, whichever is true). This chat ends when the turn does.";

/// [`TASK_AT_A_LIMIT_PROMPT`], for a task of a session purlis stops at its token limit
/// (#1512, #1457): every task of the session is asked, at any depth.
pub const TASK_AT_THE_TOKEN_LIMIT_PROMPT: &str = "purlis is stopping this task: its session \
     reached the token limit the person set for a session. Start nothing new. In this one turn, \
     report what you did and what is left undone in a few lines, with `purlis dispatch report \
     --outcome blocked \"<summary>\"` (or --outcome done or failed, whichever is true). This \
     chat ends when the turn does.";

/// The bytes the prompt is sent as, to a task when `task` and to a handoff otherwise: one
/// bracketed paste, then Enter, in one write.
pub fn sent_as(task: bool) -> String {
    let prompt = if task { TASK_PROMPT } else { PROMPT };
    format!("{}\r", crate::curation::bracketed(prompt))
}

/// [`sent_as`] for a task purlis stops at `reached` ([`TASK_AT_A_LIMIT_PROMPT`], or
/// [`TASK_ABOVE_AT_A_LIMIT_PROMPT`] for a task below the one that reached it).
pub fn sent_at_a_limit(reached: crate::dispatchlimits::Reached) -> String {
    let prompt = match reached {
        crate::dispatchlimits::Reached::Time { .. } => TASK_AT_A_LIMIT_PROMPT,
        crate::dispatchlimits::Reached::Above { .. } => TASK_ABOVE_AT_A_LIMIT_PROMPT,
        crate::dispatchlimits::Reached::Tokens { .. } => TASK_AT_THE_TOKEN_LIMIT_PROMPT,
    };
    format!("{}\r", crate::curation::bracketed(prompt))
}

/// What decides whether a chat gets a last turn, and when: the app's facts about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Facts {
    pub state: State,
    /// A permission or a question is open mid-turn (`Board::asking`). The board keeps it set
    /// until the turn ends, a prompt answered in the window included: what is read for "a
    /// prompt in front of the person" is [`Facts::prompt_showing`].
    pub asking: bool,
    /// A permission ask of its is open in the window's needs-you list (#1525), whether or not
    /// its harness said it asked.
    pub ask_open: bool,
    /// Prompts that started a turn, as this app heard them.
    pub turns: u32,
    /// A shell tab: no harness, no profile.
    pub shell: bool,
    /// Another chat started it, so a chat is waiting on what it writes. Not a task whose
    /// report is already settled: nothing is left for it to write.
    pub dispatched: bool,
    /// It was dispatched as a task (#1488): its turn is ended as a cancel ends one, and it is
    /// typed into only where `types` says purlis may.
    pub task: bool,
    /// purlis may type into it: its harness is one purlis types a line into, and no key of
    /// the person's has gone to its pane since its harness last spoke. Asked of a task only.
    pub types: bool,
    /// Its harness is one purlis types a line into, whoever's keys are in its pane
    /// (`dispatched::told_by_a_line`). Asked of a cancel only.
    pub measured: bool,
    /// Its harness ends a turn on one Escape (`dispatched::interrupted_by_escape`, #1981).
    /// Where it does not, a task's turn is never ended for it: its stop or cancel line waits
    /// for that turn's own end.
    pub interrupts: bool,
    /// The chat that dispatched it cancelled it (#1459): its turn goes by [`cancel_turn`].
    pub cancelled: bool,
}

/// **What a side knows of an open chat, as a stop reads it** ([`Facts::of`]): the home and a window
/// each fill it from their own record.
#[derive(Debug, Clone, Copy)]
pub struct Known<'a> {
    pub state: State,
    /// [`Facts::asking`].
    pub asking: bool,
    /// [`Facts::ask_open`].
    pub ask_open: bool,
    pub turns: u32,
    /// [`Facts::shell`].
    pub shell: bool,
    pub harness: Option<crate::harness::Harness>,
    /// The chat that asked for it; none for one the person opened.
    pub from: Option<&'a crate::reopen::HandedFrom>,
    /// A key of the person's may be in its pane.
    pub keyed: bool,
    /// The chat that asked is cancelling it.
    pub cancelling: bool,
}

impl Facts {
    /// The facts of the open chat `known`.
    pub fn of(known: Known<'_>) -> Self {
        let task = known
            .from
            .is_some_and(|from| from.mode == crate::dispatchdecision::Mode::Task);
        // A task whose report is settled has nothing left to write: it sent it, or purlis
        // said in its place that it went without one. **But a cancel of one that reported
        // while its program still runs** (#3899) asks it for its one more report, which it
        // may send (`Owed::Again`), so it is given the cancel's turn.
        let ended = matches!(known.state, State::Done | State::Failed);
        let settled = task
            && known.from.is_some_and(|from| {
                from.report != crate::reopen::Owed::Due
                    && !(known.cancelling
                        && dispatched::still_running_after_report(from.report, ended))
            });
        let measured = dispatched::told_by_a_line(known.harness);
        Self {
            state: known.state,
            asking: known.asking,
            ask_open: known.ask_open,
            turns: known.turns,
            shell: known.shell,
            dispatched: known.from.is_some() && !settled,
            task,
            types: measured && !known.keyed,
            measured,
            interrupts: dispatched::interrupted_by_escape(known.harness),
            cancelled: known.cancelling,
        }
    }

    /// The facts of a chat that is not open: it reads as ended, which ends its stop.
    pub fn gone(turns: u32) -> Self {
        Self {
            state: State::Done,
            asking: false,
            ask_open: false,
            turns,
            shell: false,
            dispatched: false,
            task: false,
            types: false,
            measured: false,
            interrupts: false,
            cancelled: false,
        }
    }

    /// **A prompt is in front of the person**, by the one rule the window's question and the
    /// asking chat's cancel read (`dispatched::Seen::prompt_showing`, #1525): an ask open in
    /// the window is one, and a prompt answered there is not. Nothing is typed into a chat
    /// while it is.
    pub fn prompt_showing(&self) -> bool {
        dispatched::Seen {
            ended: matches!(self.state, State::Done | State::Failed),
            heard: self.state != State::Unknown,
            running: self.state == State::Running,
            waiting: self.state == State::Waiting,
            // Not read by `prompt_showing`.
            own_work: false,
            asking: self.asking,
            measured: self.types,
            interrupts: self.interrupts,
            ask_open: self.ask_open,
        }
        .prompt_showing()
    }
}

/// Which of the two ways the person ends a chat (#1488).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum Way {
    /// One short turn to write what it did, where it can be given one, then its end.
    Report,
    /// Its end, at once.
    Now,
}

/// When a chat being stopped is sent its last-turn prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LastTurn {
    /// Now: it is waiting, and asks nothing.
    Now,
    /// When the turn it is in ends.
    AtTurnEnd,
    /// Once the turn it is in has been ended for it: a task's, as a cancel ends one.
    Interrupted,
    /// Never: it is ended as it stands.
    None,
}

/// Whether a chat with these facts gets a last turn, and when ([`LastTurn`]).
pub fn last_turn(facts: &Facts) -> LastTurn {
    if !facts.dispatched || facts.shell {
        return LastTurn::None;
    }
    if facts.cancelled {
        return cancel_turn(facts);
    }
    // A task is typed into only where purlis may type at all (D-1441-13).
    if facts.task && !facts.types {
        return LastTurn::None;
    }
    match facts.state {
        // Showing a prompt: nothing is typed into it. A task's turn is not ended under one
        // either: its window ask stays the person's to answer.
        State::Waiting if facts.prompt_showing() => LastTurn::None,
        State::Waiting => LastTurn::Now,
        State::Running if facts.task && facts.prompt_showing() => LastTurn::None,
        State::Running if facts.task && facts.interrupts => LastTurn::Interrupted,
        State::Running => LastTurn::AtTurnEnd,
        State::Unknown | State::Done | State::Failed => LastTurn::None,
    }
}

/// **When a cancelled task is given its one turn** (#1459): as a task's stop gives it, but for
/// what a cancel kept from before it ran here.
///
/// - **A prompt in front of the person is waited for** (D-1459-2): nothing is typed, and the
///   cancel goes on once it is answered.
/// - **Where purlis types nothing** (D-1459-3) its turn's end is waited for, bounded by
///   [`LAST_TURN`]: a harness purlis does not type into, one it has not heard from, and one the
///   person has typed in since its harness last spoke. A task whose turn has ended on a harness
///   purlis does not type into is ended at once, with nothing to wait for.
fn cancel_turn(facts: &Facts) -> LastTurn {
    match facts.state {
        State::Done | State::Failed => LastTurn::None,
        _ if facts.prompt_showing() => LastTurn::AtTurnEnd,
        State::Waiting if facts.types => LastTurn::Now,
        State::Waiting if !facts.measured => LastTurn::None,
        State::Running if facts.types && facts.interrupts => LastTurn::Interrupted,
        State::Waiting | State::Running | State::Unknown => LastTurn::AtTurnEnd,
    }
}

/// `root` and every chat below it, **deepest first** and `root` last, or `root` alone when
/// not `below`. `chats` is every open chat with the chat that started it. A lineage that loops
/// is cut at the first chat seen twice, so no chat is listed twice and none outside the subtree
/// is listed at all.
pub fn subtree(chats: &[(u32, Option<u32>)], root: u32, below: bool) -> Vec<u32> {
    let mut found = vec![(root, 0_usize)];
    let mut seen = HashSet::from([root]);
    let mut at = 0;
    while below && at < found.len() {
        let (parent, depth) = found[at];
        at += 1;
        let mut started: Vec<u32> = chats
            .iter()
            .filter(|(chat, by)| *by == Some(parent) && !seen.contains(chat))
            .map(|(chat, _)| *chat)
            .collect();
        started.sort_unstable();
        for chat in started {
            if seen.insert(chat) {
                found.push((chat, depth + 1));
            }
        }
    }
    // Stable, so chats at one depth stay in number order.
    found.sort_by_key(|(_, depth)| std::cmp::Reverse(*depth));
    found.into_iter().map(|(chat, _)| chat).collect()
}

/// One thing a stop asks the app to do, in the order it is to be done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    /// The chat's own stop has begun: tell the window, start its clock (`number` names this
    /// stop of it), and send it the prompt now when `send`.
    Begun {
        session: u32,
        number: u64,
        send: bool,
    },
    /// Send the chat its last-turn prompt: the turn it was in has ended.
    Send { session: u32 },
    /// End the turn the task is in, as the person's Escape would, and look again
    /// ([`Stops::settled`]) once it has had its moment to stop. `number` names this stop.
    Interrupt { session: u32, number: u64 },
    /// End the chat. `wrote` is whether it sent a last report. `tell` is whether the chat that
    /// asked is told: not when that chat is ending in the same stop.
    End {
        session: u32,
        wrote: bool,
        tell: bool,
    },
    /// Start the clock of stop `number` of the chat again: a cancelled task's bound passed
    /// while it showed the person a prompt, which a cancel waits for (D-1459-2).
    Clock { session: u32, number: u64 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Step {
    /// Waiting for the chats below it in the same stop to end.
    Held,
    /// Waiting for the turn it is in to end, before the prompt is sent.
    Queued,
    /// Its turn was ended for it, and is having its moment to stop before the prompt is sent.
    Interrupted,
    /// The prompt was sent when the chat had had this many turns: the last turn has ended when
    /// it has had more and waits again.
    Sent { turns: u32 },
    /// A task that sent its report before it was asked: it ends when the turn it is in does.
    Wrote,
    /// Its stop was the last host's, which may have typed its line: it is typed nothing more, and
    /// ends when it next waits.
    TakenOver,
    /// The project's home carries its stop out, and says when it is over: nothing is done to it here.
    AtHome,
}

/// **How far a chat's stop is**, as the next host's home is told it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HowFar {
    /// Not begun: it waits for the chats below it.
    Held,
    /// It waits for its turn to end, before its line is typed.
    Queued,
    /// Its turn was ended for it, and its line is not typed yet.
    Interrupted,
    /// Its line was typed, or was about to be.
    Asked,
    /// It sent the one report its stop takes.
    Wrote,
    /// Its end is decided.
    Ending,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    step: Step,
    number: u64,
    /// The chat that started it, where one did.
    asker: Option<u32>,
    /// The chats it started that are in the same stop and have not ended.
    below: Vec<u32>,
    /// Whether it sent a report in its last turn.
    wrote: bool,
    /// It was dispatched as a task: a report it sends at any step of its stop is the stop's.
    task: bool,
    /// A cancel's only (D-1459-2): it showed the person a prompt since its clock was last set.
    /// The clock that runs out next is set once more, so a turn the person's answer lets go
    /// on has a whole bound, and is not ended moments after they answered.
    prompted: bool,
}

/// The stops under way in one plane, by chat: the whole of the deciding, with nothing that
/// touches a chat. Every method answers the [`Act`]s to carry out, in order.
#[derive(Debug, Default)]
pub struct Stops {
    chats: HashMap<u32, Entry>,
    /// The chats whose end is decided and not yet carried out: each is still stopping until
    /// its close lets go of it ([`Self::forget`]).
    ending: HashMap<u32, Ending>,
    dealt: u64,
}

/// A chat whose end is decided and not yet carried out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Ending {
    /// It was dispatched as a task: a report it still gets in is its stop's.
    task: bool,
    /// Whether it has sent the one report its stop takes.
    wrote: bool,
}

impl Stops {
    /// The person pressed Stop on the chats `order` — [`subtree`]'s, deepest first. `started`
    /// answers the chat that started a chat, and `facts` what the app knows of one.
    ///
    /// **A press on chats that are all stopping already ends them now**, deepest first: the
    /// person asked twice. **A press that takes in chats not yet stopping** gives those an
    /// ordinary stop, last turn and all, and ends nothing early: "everything below" pressed on
    /// a chat that was being stopped alone. A chat of the earlier stop that has not been sent
    /// its prompt waits for the new ones below it.
    ///
    /// **`way` is how** (#1488): [`Way::Now`] ends every chat of `order` there and then,
    /// deepest first, whether or not it was stopping already.
    pub fn press(
        &mut self,
        order: &[u32],
        way: Way,
        started: impl Fn(u32) -> Option<u32>,
        facts: impl Fn(u32) -> Facts,
    ) -> Vec<Act> {
        // A chat whose end is already decided is ending: nothing more is decided of it.
        let order: Vec<u32> = order
            .iter()
            .copied()
            .filter(|session| !self.ending.contains_key(session))
            .collect();
        let order = order.as_slice();
        let fresh: Vec<u32> = order
            .iter()
            .copied()
            .filter(|session| !self.chats.contains_key(session))
            .collect();
        if way == Way::Now {
            // Recorded first, so each chat's end knows whether the chat that asked for it is
            // ending in the same stop.
            for session in &fresh {
                self.dealt += 1;
                self.chats.insert(
                    *session,
                    Entry {
                        step: Step::Held,
                        number: self.dealt,
                        asker: started(*session),
                        below: Vec::new(),
                        wrote: false,
                        task: facts(*session).task,
                        prompted: false,
                    },
                );
            }
        }
        if fresh.is_empty() || way == Way::Now {
            // One left to the home is the home's to end.
            let here: Vec<u32> = order
                .iter()
                .copied()
                .filter(|session| !self.is_at_home(*session))
                .collect();
            let mut acts: Vec<Act> = here
                .into_iter()
                .filter_map(|session| self.take(session))
                .collect();
            acts.extend(self.advance(&facts));
            return acts;
        }
        for session in &fresh {
            self.dealt += 1;
            self.chats.insert(
                *session,
                Entry {
                    step: Step::Held,
                    number: self.dealt,
                    asker: started(*session),
                    below: Vec::new(),
                    wrote: false,
                    task: facts(*session).task,
                    prompted: false,
                },
            );
        }
        for session in order {
            let below: Vec<u32> = order
                .iter()
                .copied()
                .filter(|other| other != session && started(*other) == Some(*session))
                .collect();
            let is_fresh = fresh.contains(session);
            let waits_again = below.iter().any(|one| fresh.contains(one));
            let Some(entry) = self.chats.get_mut(session) else {
                continue;
            };
            if is_fresh {
                entry.below = below;
            } else if waits_again && matches!(entry.step, Step::Held | Step::Queued) {
                // Not yet sent its prompt: it waits for the chats below it, as a chat pressed
                // with them would have. Its clock starts again when its own stop does.
                self.dealt += 1;
                entry.step = Step::Held;
                entry.number = self.dealt;
                entry.below = below;
            }
        }
        self.advance(&facts)
    }

    /// **The project's home carries out the stop of each of `order`**, none of which is being
    /// stopped here: each is in its stop until the home says that it is over
    /// ([`Self::over_at_home`]), or leaves it to this window ([`Self::takes_back`],
    /// [`Self::goes_on_here`]).
    pub fn leaves_to_the_home(
        &mut self,
        order: &[u32],
        started: impl Fn(u32) -> Option<u32>,
        facts: impl Fn(u32) -> Facts,
    ) {
        for session in order {
            if self.stopping(*session) {
                continue;
            }
            self.dealt += 1;
            self.chats.insert(
                *session,
                Entry {
                    step: Step::AtHome,
                    number: self.dealt,
                    asker: started(*session),
                    below: Vec::new(),
                    wrote: false,
                    task: facts(*session).task,
                    prompted: false,
                },
            );
        }
    }

    /// **The home is stopping chat `session` too**, so the stop of it that began here gives way: it is
    /// left to the home, and no clock of it runs out here. Answers whether one did: not one whose end is
    /// decided, which is carried out here.
    pub fn gives_way_to_the_home(&mut self, session: u32) -> bool {
        if self.is_at_home(session) {
            return false;
        }
        let Some(entry) = self.chats.get_mut(&session) else {
            return false;
        };
        self.dealt += 1;
        entry.step = Step::AtHome;
        entry.number = self.dealt;
        true
    }

    /// Whether the home carries out the stop of chat `session`.
    pub fn is_at_home(&self, session: u32) -> bool {
        self.chats
            .get(&session)
            .is_some_and(|entry| entry.step == Step::AtHome)
    }

    /// **The home does not carry out the stops of `order`**, deepest first, so they begin here, as a
    /// press of them would have begun them. Nothing for one the home was not left.
    pub fn takes_back(
        &mut self,
        order: &[u32],
        way: Way,
        started: impl Fn(u32) -> Option<u32>,
        facts: impl Fn(u32) -> Facts,
    ) -> Vec<Act> {
        let order: Vec<u32> = order
            .iter()
            .copied()
            .filter(|session| self.is_at_home(*session))
            .collect();
        for session in &order {
            self.dealt += 1;
            let number = self.dealt;
            let below = order
                .iter()
                .copied()
                .filter(|other| other != session && started(*other) == Some(*session))
                .collect();
            if let Some(entry) = self.chats.get_mut(session) {
                entry.step = Step::Held;
                entry.number = number;
                entry.below = below;
            }
        }
        let mut acts: Vec<Act> = match way {
            Way::Now => order
                .iter()
                .filter_map(|session| self.take(*session))
                .collect(),
            Way::Report => Vec::new(),
        };
        acts.extend(self.advance(&facts));
        acts
    }

    /// Nobody can say whether chat `session`, left to the home, was typed its line: it is typed none
    /// here, and ends as it next waits. Answers the number its clock names; none for a chat not left
    /// to the home.
    pub fn goes_on_here(&mut self, session: u32) -> Option<u64> {
        if !self.is_at_home(session) {
            return None;
        }
        self.dealt += 1;
        let entry = self.chats.get_mut(&session)?;
        entry.step = Step::TakenOver;
        entry.number = self.dealt;
        Some(self.dealt)
    }

    /// The home says that the stop of chat `session` is over: the chat is ended here too. Nothing for
    /// a chat not left to the home.
    pub fn over_at_home(&mut self, session: u32, facts: impl Fn(u32) -> Facts) -> Vec<Act> {
        if !self.is_at_home(session) {
            return Vec::new();
        }
        self.end(session, &facts)
    }

    /// Whether chat `session` is being stopped, or is below a chat that is: `started` answers
    /// the chat that started a chat. Such a chat starts no chat.
    #[cfg(test)]
    pub fn holds(&self, session: u32, started: impl Fn(u32) -> Option<u32>) -> bool {
        self.holds_but(session, started, |_| false)
    }

    /// [`Self::holds`], where a chat `cancelled` answers for holds itself and not the chats
    /// below it (#1459): a cancel takes the task alone.
    pub fn holds_but(
        &self,
        session: u32,
        started: impl Fn(u32) -> Option<u32>,
        cancelled: impl Fn(u32) -> bool,
    ) -> bool {
        let mut at = Some(session);
        // A lineage is at most a few deep; the bound is for one that loops.
        for _ in 0..64 {
            let Some(chat) = at else { return false };
            if self.stopping(chat) && (chat == session || !cancelled(chat)) {
                return true;
            }
            at = started(chat);
        }
        false
    }

    /// Whether any chat's stop is still being decided: waiting, or in its last turn. What a
    /// test of the deciding asks; the app asks [`Self::idle`].
    #[cfg(test)]
    pub fn any(&self) -> bool {
        !self.chats.is_empty()
    }

    /// Whether chat `session`'s stop is still being decided ([`Self::any`]).
    #[cfg(test)]
    pub fn has(&self, session: u32) -> bool {
        self.chats.contains_key(&session)
    }

    /// **Whether chat `session` is being stopped**: its stop is being decided, or its end is
    /// decided and not yet carried out. What everything outside this engine asks.
    pub fn stopping(&self, session: u32) -> bool {
        self.chats.contains_key(&session) || self.ending.contains_key(&session)
    }

    /// Whether no chat is being stopped at all ([`Self::stopping`]).
    pub fn idle(&self) -> bool {
        self.chats.is_empty() && self.ending.is_empty()
    }

    /// The board heard from chat `session`, whose facts are now `facts`: a queued prompt is
    /// sent when its turn has ended, and a chat whose last turn has ended is ended. A chat that
    /// began showing a prompt before its own was sent is ended as it stands.
    pub fn moved(&mut self, session: u32, facts: impl Fn(u32) -> Facts) -> Vec<Act> {
        let Some(step) = self.chats.get(&session).map(|entry| entry.step.clone()) else {
            return Vec::new();
        };
        let now = facts(session);
        // A cancel waits for the person's answer to a prompt (D-1459-2): nothing moves while
        // one is in front of them.
        if now.cancelled && now.prompt_showing() {
            if let Some(entry) = self.chats.get_mut(&session) {
                entry.prompted = true;
            }
            return Vec::new();
        }
        let ready = now.state == State::Waiting && !now.prompt_showing();
        match step {
            Step::Held | Step::AtHome => Vec::new(),
            // A cancelled task purlis may type into now: its prompt was answered, or the key
            // of the person's in its pane is behind it. Its turn is ended as a cancel ends one.
            Step::Queued if now.cancelled && last_turn(&now) == LastTurn::Interrupted => {
                let number = self.chats.get(&session).map_or(0, |entry| entry.number);
                if let Some(entry) = self.chats.get_mut(&session) {
                    entry.step = Step::Interrupted;
                }
                vec![Act::Interrupt { session, number }]
            }
            Step::Queued if ready && (!now.cancelled || last_turn(&now) == LastTurn::Now) => {
                if let Some(entry) = self.chats.get_mut(&session) {
                    entry.step = Step::Sent { turns: now.turns };
                }
                vec![Act::Send { session }]
            }
            Step::Queued if last_turn(&now) == LastTurn::None => self.end(session, &facts),
            Step::Queued => Vec::new(),
            Step::Sent { turns } if ready && now.turns > turns => self.end(session, &facts),
            Step::Sent { .. } => Vec::new(),
            Step::TakenOver if ready || matches!(now.state, State::Done | State::Failed) => {
                self.end(session, &facts)
            }
            Step::TakenOver => Vec::new(),
            // It reported before it was asked: the turn it reported in has ended, or its
            // program has.
            Step::Wrote if ready => self.end(session, &facts),
            // Showing a prompt, or gone, before its line could be sent: ended as it stands.
            Step::Wrote | Step::Interrupted if !interrupted_takes_a_line(&now) => {
                self.end(session, &facts)
            }
            Step::Wrote | Step::Interrupted => Vec::new(),
        }
    }

    /// Chat `session`'s interrupted turn has had its moment to stop, in stop `number`: it is
    /// sent its line where purlis may still type into it, and is ended as it stands where it
    /// may not. Nothing where that stop is over, or has moved on.
    pub fn settled(&mut self, session: u32, number: u64, facts: impl Fn(u32) -> Facts) -> Vec<Act> {
        let Some(entry) = self.chats.get_mut(&session) else {
            return Vec::new();
        };
        // **It reported in the moment its turn was given to stop**: it has written what its
        // stop asks for, and no harness reports an interrupted turn's end, so nothing else
        // would end it before its last turn's own clock. It is ended here.
        if entry.number == number && entry.step == Step::Wrote {
            return self.end(session, &facts);
        }
        if entry.number != number || entry.step != Step::Interrupted {
            return Vec::new();
        }
        let now = facts(session);
        if interrupted_takes_a_line(&now) {
            entry.step = Step::Sent { turns: now.turns };
            vec![Act::Send { session }]
        } else if now.cancelled && now.prompt_showing() {
            // A cancel waits for the person's answer (D-1459-2), and goes on from there.
            entry.step = Step::Queued;
            entry.prompted = true;
            Vec::new()
        } else {
            self.end(session, &facts)
        }
    }

    /// The line sent to chat `session` in stop `number` began no turn purlis heard, in the
    /// time a cancel's line is given: the chat is ended with what is known, so a stop never
    /// waits for good on a line that was swallowed. Nothing where a turn did begin on it.
    pub fn unheard(&mut self, session: u32, number: u64, facts: impl Fn(u32) -> Facts) -> Vec<Act> {
        let waiting = self.chats.get(&session).is_some_and(|entry| {
            entry.number == number
                && matches!(entry.step, Step::Sent { turns } if facts(session).turns <= turns)
        });
        if waiting {
            self.end(session, &facts)
        } else {
            Vec::new()
        }
    }

    /// How far the stop of chat `session` is; none for one not being stopped.
    pub fn how_far(&self, session: u32) -> Option<HowFar> {
        if self.ending.contains_key(&session) {
            return Some(HowFar::Ending);
        }
        let entry = self.chats.get(&session)?;
        Some(match entry.step {
            _ if entry.wrote => HowFar::Wrote,
            // One left to the home is the home's to keep.
            Step::Held | Step::AtHome => HowFar::Held,
            Step::Queued => HowFar::Queued,
            Step::Interrupted => HowFar::Interrupted,
            Step::Sent { .. } | Step::TakenOver => HowFar::Asked,
            Step::Wrote => HowFar::Wrote,
        })
    }

    /// **The last host was stopping chat `session`**, which chat `asker` started, as a `task` or
    /// not, and it ran on: this one goes on with its stop, which took its one report already where
    /// it `wrote`. Answers the number its clock names.
    pub fn take_over(&mut self, session: u32, asker: Option<u32>, task: bool, wrote: bool) -> u64 {
        self.dealt += 1;
        self.chats.insert(
            session,
            Entry {
                step: Step::TakenOver,
                number: self.dealt,
                asker,
                below: Vec::new(),
                wrote,
                task,
                prompted: false,
            },
        );
        self.dealt
    }

    /// The number of chat `session`'s stop, while it has one: what its clocks name it by.
    pub fn number(&self, session: u32) -> Option<u64> {
        self.chats.get(&session).map(|entry| entry.number)
    }

    /// Chat `session`'s clock for stop `number` ran out: it is ended, unless that stop of it is
    /// over or has not begun.
    pub fn timed_out(
        &mut self,
        session: u32,
        number: u64,
        facts: impl Fn(u32) -> Facts,
    ) -> Vec<Act> {
        let still = self.chats.get(&session).is_some_and(|entry| {
            entry.number == number && !matches!(entry.step, Step::Held | Step::AtHome)
        });
        if !still {
            return Vec::new();
        }
        let now = facts(session);
        // A cancel is never what ends a chat whose prompt the person is answering
        // (D-1459-2): its bound is set again while the prompt shows, and once more after it
        // showed, so the turn their answer lets go on has a whole bound of its own.
        if now.cancelled
            && let Some(entry) = self.chats.get_mut(&session)
        {
            let showing = now.prompt_showing();
            let waited = showing || entry.prompted;
            entry.prompted = showing;
            if waited {
                return vec![Act::Clock { session, number }];
            }
        }
        self.end(session, &facts)
    }

    /// Chat `session` is to be ended whatever its stop was waiting for: its prompt could not be
    /// written, or its program ended on its own. Nothing for a chat that is not being stopped, or
    /// that the home stops, which says so itself.
    pub fn give_up(&mut self, session: u32, facts: impl Fn(u32) -> Facts) -> Vec<Act> {
        if !self.chats.contains_key(&session) || self.is_at_home(session) {
            return Vec::new();
        }
        self.end(session, &facts)
    }

    /// Chat `session` is gone from the app by another road — its tab's Close. Its stop is let
    /// go of, and the chats above it no longer wait for it.
    ///
    /// **And the close a stop's own end makes lets go of it here** (#1488): until this, a chat
    /// whose end was decided is still stopping ([`Self::stopping`]).
    pub fn forget(&mut self, session: u32, facts: impl Fn(u32) -> Facts) -> Vec<Act> {
        self.ending.remove(&session);
        if self.remove(session).is_none() {
            return Vec::new();
        }
        // Closed already: nothing is ended twice, and nobody is told it was stopped.
        self.advance(&facts)
    }

    /// **Takes the one report a stop asks for**, whatever the chat owed before: true when chat
    /// `session` is writing its last turn and had taken none, and from then it has. One call
    /// tests and takes, so two reports in flight are one report and one refusal.
    ///
    /// **A task's is taken at any step of its stop** (#1488): the stop is the outcome from the
    /// moment it is recorded, so a report the task sends before it has been asked is the
    /// stop's all the same, and it is then asked for nothing more.
    pub fn take_last_report(&mut self, session: u32) -> bool {
        match self.chats.get_mut(&session) {
            Some(entry)
                if matches!(entry.step, Step::Sent { .. } | Step::TakenOver) && !entry.wrote =>
            {
                entry.wrote = true;
                true
            }
            Some(entry) if entry.task && !entry.wrote => {
                entry.wrote = true;
                if matches!(entry.step, Step::Queued | Step::Interrupted) {
                    entry.step = Step::Wrote;
                }
                true
            }
            Some(_) => false,
            // **Its end is decided and not yet carried out** (Close now, a clock): a report a
            // task still gets in is its stop's, and never an ordinary one.
            None => match self.ending.get_mut(&session) {
                Some(ending) if ending.task && !ending.wrote => {
                    ending.wrote = true;
                    true
                }
                _ => false,
            },
        }
    }

    /// Gives back the report chat `session` took and could not send: it may try once more.
    pub fn give_back_last_report(&mut self, session: u32) {
        if let Some(entry) = self.chats.get_mut(&session) {
            entry.wrote = false;
        }
        if let Some(ending) = self.ending.get_mut(&session) {
            ending.wrote = false;
        }
    }

    /// **A cancel of chat `session` stands down** (D-T59-j3): the person's stop takes it over,
    /// and begins as for a chat that was not being stopped. Answers whether one did. A cancel
    /// whose end is decided is left to end: it has its report, or is writing it.
    pub fn let_go_of_a_cancel(&mut self, session: u32) -> bool {
        self.remove(session).is_some()
    }

    /// Every chat being stopped, in number order: those still being decided, and those whose
    /// end is decided and not yet carried out.
    pub fn now(&self) -> Vec<u32> {
        let mut now: Vec<u32> = self
            .chats
            .keys()
            .chain(self.ending.keys())
            .copied()
            .collect();
        now.sort_unstable();
        now.dedup();
        now
    }

    /// Ends chat `session` and begins whatever was waiting for it.
    fn end(&mut self, session: u32, facts: &impl Fn(u32) -> Facts) -> Vec<Act> {
        let mut acts: Vec<Act> = self.take(session).into_iter().collect();
        acts.extend(self.advance(facts));
        acts
    }

    /// Decides chat `session`'s end, answering it, and frees the chats that waited for it.
    /// **The chat is ending from here, and still stopping** ([`Self::stopping`]): what was
    /// decided is carried out under the lock a report is taken under, and until the close
    /// that makes lets go of it ([`Self::forget`]) it starts no chat and its report is its
    /// stop's.
    fn take(&mut self, session: u32) -> Option<Act> {
        let entry = self.remove(session)?;
        self.ending.insert(
            session,
            Ending {
                task: entry.task,
                wrote: entry.wrote,
            },
        );
        Some(Act::End {
            session,
            wrote: entry.wrote,
            // A chat still in this stop is ending too, and reads nothing more.
            tell: entry.asker.is_none_or(|asker| !self.stopping(asker)),
        })
    }

    /// Takes chat `session`'s entry out, and frees the chats that waited for it.
    fn remove(&mut self, session: u32) -> Option<Entry> {
        let entry = self.chats.remove(&session)?;
        for other in self.chats.values_mut() {
            other.below.retain(|below| *below != session);
        }
        Some(entry)
    }

    /// Begins the stop of every held chat nothing below is left of, lowest number first, and
    /// again for each chat that ending one frees.
    fn advance(&mut self, facts: &impl Fn(u32) -> Facts) -> Vec<Act> {
        let mut acts = Vec::new();
        loop {
            let mut free: Vec<u32> = self
                .chats
                .iter()
                .filter(|(_, entry)| entry.step == Step::Held && entry.below.is_empty())
                .map(|(session, _)| *session)
                .collect();
            free.sort_unstable();
            let Some(session) = free.first().copied() else {
                return acts;
            };
            let now = facts(session);
            // A task that reported while it waited for the chats below it has written what
            // its stop asks for: it is asked for nothing more.
            let wrote = self.chats.get(&session).is_some_and(|entry| entry.wrote);
            match last_turn(&now) {
                LastTurn::None => acts.extend(self.take(session)),
                _ if wrote => acts.extend(self.take(session)),
                when => {
                    let send = when == LastTurn::Now;
                    if let Some(entry) = self.chats.get_mut(&session) {
                        entry.prompted = now.cancelled && now.prompt_showing();
                        entry.step = match when {
                            LastTurn::Now => Step::Sent { turns: now.turns },
                            LastTurn::Interrupted => Step::Interrupted,
                            _ => Step::Queued,
                        };
                        acts.push(Act::Begun {
                            session,
                            number: entry.number,
                            send,
                        });
                        if when == LastTurn::Interrupted {
                            acts.push(Act::Interrupt {
                                session,
                                number: entry.number,
                            });
                        }
                    }
                }
            }
        }
    }
}

/// Whether a task whose turn was ended for it may be sent its line now: purlis may type into
/// it, its program runs, and it shows the person no prompt. **Not whether it waits**: no
/// harness reports an interrupted turn, so the board still says it is running. A cancel's
/// line is sent by the same rule (#1459).
fn interrupted_takes_a_line(facts: &Facts) -> bool {
    facts.types && !facts.prompt_showing() && matches!(facts.state, State::Running | State::Waiting)
}

#[cfg(test)]
mod tests;
