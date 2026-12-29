// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Stop this chat**, and **Stop this chat and everything below it** (#1448): the person ends
//! a chat another chat started, or a whole run of them, from the window.
//!
//! **Only the person can stop a chat they did not ask it to start.** The two are one window
//! command ([`stop_chat`]), and ending a task is another ([`end_task`]); they are the only
//! callers of `press`, which is private to this file: the compiler holds that. Every command
//! that ends, starts or restarts a chat on the person's word is the window's alone and is
//! served on no link
//! (`purlis_session_protocol::ui::WINDOW_ONLY`, which says the rule and holds the list). The
//! close dialog's "Stop them" (#1443) is the same stop
//! ([`press_below`]), begun by the window's close and by nothing else. No line on the hook
//! socket reads as a stop, so no chat can stop another, or itself, or have a brief do it. What
//! a chat has is `purlis dispatch cancel` (#1441), for a task it dispatched itself and for no
//! other chat: it ends nothing, and asks that task for its report.
//!
//! **One stop, whoever asked for it** (D-T59-j3). Stop, "Stop them" and the Close of a task
//! that had not reported end in one word to the chat that asked, written in one place
//! ([`crate::handoff::operator_stopped`]). A task being stopped is not cancelled as well: its
//! cancel stands down when the stop begins, and a cancel asked for after it is refused.
//!
//! **A chat being stopped starts no chat** ([`refuses_a_start`]), and nor does a chat below one:
//! a ticket, a handoff and a dispatch from it are refused in fixed words
//! ([`STARTS_NOTHING`]), so nothing it starts can outlive the stop. A chat it had already begun
//! to start is ended as it opens ([`sweeps`]). And it is not started again under a new number
//! while its stop is under way ([`Stopping::is_stopping`]).
//!
//! **A chat another chat started gets one short turn to write what it did.** It is sent one
//! line ([`PROMPT`], or [`TASK_PROMPT`] for a task) asking for a last report to the chat that
//! asked, by `purlis dispatch report` for either (#1471), and it ends when that
//! turn does. When the line is sent is the board's answer, never the screen's, by the rule
//! Smart close sends its prompt on (ADR 0064): at once to a chat that is waiting, at the
//! turn's end to one mid-turn, and **never into a chat that is showing a prompt** — a
//! permission or a question. That one is ended as it stands, and so is a shell tab, a chat
//! whose program has ended and one purlis has heard nothing from. A chat the person started
//! themselves is ended at once: nobody is waiting on what it would write.
//!
//! **The last turn is short because it is bounded** ([`LAST_TURN`]): a chat that has not ended
//! its turn by then is ended anyway. And pressing Stop on a chat that is already stopping ends
//! it there and then, so the person is never left waiting on a chat they asked to stop.
//!
//! **The chat that asked is told the operator stopped it**, through the delivery a report uses
//! ([`crate::handoff::deliver`]): left for its next turn while it is open, kept for its
//! workspace when it is not. **That word is purlis's own, and is marked so**
//! (`purlis_core::handback::Stopped`): no report a chat sends can carry the mark, and it is
//! drawn as purlis's sentence, never as something the stopped chat said. A report the stopped
//! chat wrote in its last turn travelled the same way just before, quoted as its own. A chat
//! that is ending in the same stop is not told: it has no turn left to read it in.
//!
//! **The person ends a task in one of two ways** (#1488, V100-5), through this one engine and
//! one window command of its own ([`end_task`]):
//!
//! - **Stop and get its report** ([`Way::Report`]). A task mid-turn has that turn ended as a
//!   cancel ends it (Escape, a moment for it to stop, then the line), and one waiting is asked
//!   at once. Only where purlis may type into it at all (`dispatched::report_turn`): never at a
//!   prompt, over the person's own keys, on a harness purlis types nothing into or one it has
//!   not heard from. There it is ended as it stands. The wait is bounded twice: a line that
//!   starts no turn purlis hears ([`dispatched::A_PROMPT_IS_HEARD_WITHIN`], the cancel's own
//!   bound) and a turn that does not end ([`LAST_TURN`]) both end it with what is known.
//! - **Close now** ([`Way::Now`]). Its program is ended at once, with no turn and no report.
//!
//! **What the chat that asked is then told is one of two words of purlis's own**: stopped by
//! the person, carrying the one report the task sent once its stop was recorded, or closed by
//! the person, carrying none (`purlis_core::handback`). **The stop is the outcome from the
//! moment it is recorded**, under the lock a report is taken under: a report the task sends
//! after that, whatever it says of itself and whether or not it had been asked yet, is the
//! stop's report; one that landed before it was an ordinary report, and the task had ended by
//! itself.
//!
//! **A chat is in its stop until its end is settled** (#1488, review M1). Deciding that a chat
//! ends ([`Stops`], which touches no chat) and ending it are two moments, and between them the
//! chat's program is still running. So a chat whose end is decided is kept as *ending*, and is
//! still stopping for everything that asks: it starts no chat, it is not started again, and a
//! report it sends is its stop's. Its word to the chat that asked and its close are then made
//! in **one hold** of the lock a report is taken under ([`end`]), and only that close lets go
//! of it. Close now is this and nothing else: every chat of the stop is ending from the
//! moment the press is recorded, and each is ended under the lock, deepest first.
//!
//! **Everything below, deepest first.** The stop of a subtree takes the chats the lineage
//! nests under the pressed one and no other. A chat's own stop begins only when every chat
//! below it has ended, so each chat's last turn is handed what the chats under it wrote, and
//! no chat ends before one it started.
//!
//! **purlis stops a task at its time limit the same way** (#1512, V100-59): a task past the
//! working time the person set, with everything below it, gets this one stop with
//! [`Way::Report`] ([`stop_at_a_limit`]). The person's word is the limit they wrote in
//! Settings, and the app's own clock is the only caller: no line from a chat reads as one, and
//! the clock leaves a task the person is in the middle of for its next look. What changes is
//! what is said, never how it ends: the task's last-turn line says purlis stops it at its time
//! limit ([`TASK_AT_A_LIMIT_PROMPT`], [`TASK_ABOVE_AT_A_LIMIT_PROMPT`] for a task below it), and
//! the chat that asked is told which limit, with the figure, and not that the person stopped
//! it.
//!
//! **A chat's own cancel of a task it dispatched runs on this engine too** (#1459): the same one
//! bounded turn, and the same end, and it differs in who may ask and what the asker is told
//! ([`cancel`]). Only the chat that dispatched the task asks for it, by its own cancel command,
//! and it ends nothing of the person's: the task is typed [`dispatched::CANCEL_PROMPT`], its
//! report arrives as `cancelled`, and one is written in its place where it sends none. Its end
//! is its report's ([`crate::dispatched::delivered`]), as every task's is, so it is never closed
//! under the person looking at it. Four things set it apart from the person's stop, each kept
//! from what a cancel did before it ran here:
//!
//! - **It waits for the person's answer to a prompt** (D-1459-2): nothing is typed into a
//!   chat showing one, and its bound ([`LAST_TURN`]) is set again while one shows. A cancel is
//!   never what ends a chat whose prompt the person is answering.
//! - **On a harness purlis types nothing into, it ends when the turn does** (D-1459-3), and at
//!   the latest when [`LAST_TURN`] has passed: so does a task purlis has not heard from, or one
//!   the person is typing in. One already waiting is ended at once, as before.
//! - **It is bounded** (D-1459-1): a turn that does not end, and a line that starts none,
//!   end it with what is known, by the bounds the person's stop has.
//! - **A cancelled task starts no chat while it ends** (D-1459-4), and the chats it started
//!   are not held to that: a cancel takes the task alone.
//!
//! The person's stop is the later word (D-T59-j3): it takes a cancelled task over, whose cancel
//! stands down, and the stop runs as for any task ([`cancels_give_way`]).

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use purlis_core::dispatched;
use purlis_core::state::State;

use crate::planes::{Held, PlaneId, Planes};

/// The event the window is told each step of a stop on.
pub const EVENT: &str = "chat-stop";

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
pub fn sent_at_a_limit(reached: purlis_core::dispatchlimits::Reached) -> String {
    let prompt = match reached {
        purlis_core::dispatchlimits::Reached::Time { .. } => TASK_AT_A_LIMIT_PROMPT,
        purlis_core::dispatchlimits::Reached::Above { .. } => TASK_ABOVE_AT_A_LIMIT_PROMPT,
        purlis_core::dispatchlimits::Reached::Tokens { .. } => TASK_AT_THE_TOKEN_LIMIT_PROMPT,
    };
    format!("{}\r", crate::curation::bracketed(prompt))
}

/// One step of one chat's stop, as the window is told it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct ChatStop {
    pub plane: PlaneId,
    pub session: u32,
    pub phase: StopPhase,
}

/// Where a chat's stop stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum StopPhase {
    /// It is being stopped: waiting for the chats below it, or writing its last turn.
    Stopping,
    /// It has ended, and its tab goes.
    Stopped,
    /// Its program ended and it waits on its request: it is stopping no more, and its tab stays.
    StillWaiting,
}

/// Told each step of every plane's stops.
pub type Teller = Arc<dyn Fn(ChatStop) + Send + Sync + 'static>;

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

impl Facts {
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, specta::Type)]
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
            let mut acts: Vec<Act> = order
                .iter()
                .filter_map(|session| self.take(*session))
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
            Step::Held => Vec::new(),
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
        let still = self
            .chats
            .get(&session)
            .is_some_and(|entry| entry.number == number && entry.step != Step::Held);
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
    /// written, or its program ended on its own. Nothing for a chat that is not being stopped.
    pub fn give_up(&mut self, session: u32, facts: impl Fn(u32) -> Facts) -> Vec<Act> {
        if !self.chats.contains_key(&session) {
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
            Some(entry) if matches!(entry.step, Step::Sent { .. }) && !entry.wrote => {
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

/// One plane's stops, behind the lock every step of one is decided under.
#[derive(Debug, Default)]
pub struct Stopping {
    stops: Mutex<Stops>,
    /// What a stop asked for while the lock a close is made under was held: carried out when
    /// that hold is let go ([`carry_pending`]), because ending a chat takes the same lock.
    pending: Mutex<Vec<Act>>,
    /// By the chat a stop was pressed on: the tasks ended with it, below it, by name, as the
    /// word to the chat that asked names them (#1488). Kept until that chat has ended.
    named: Mutex<HashMap<u32, Vec<String>>>,
    /// By the session Stop all tasks was pressed on (#1498): the tasks that press ends. The
    /// session is typed no line while any of them is still being stopped, and one line, for
    /// all of their words, once the last has ended ([`Stopping::holds_word_for`]).
    all: Mutex<HashMap<u32, Vec<u32>>>,
    /// The sessions to wake once the hold a close is made under is let go: a task of their
    /// Stop all tasks has left its stop, by whatever road ([`closed`], [`carry_pending`]).
    wake: Mutex<Vec<u32>>,
    /// What each chat closed under the hold left to do to files once it is let go (#8558):
    /// seen to by whoever held it ([`crate::planes::Held::stops_carry_on`]).
    after_close: Mutex<Vec<crate::planes::AfterClose>>,
    /// By the task: the limit purlis stops it at (#1512), where it was purlis and not the
    /// person that began its stop. Kept until it has ended.
    limited: Mutex<HashMap<u32, purlis_core::dispatchlimits::Reached>>,
    /// By the task: the chat that dispatched it cancelled it (#1459), and whether it has been
    /// typed the cancel's line. Kept until its cancel has ended, or stood down for a stop.
    cancelled: Mutex<HashMap<u32, bool>>,
    /// The chats the person chose Close now for ([`Way::Now`]), and those being closed by any
    /// road: each is closed, a task waiting on its request too, which a Stop leaves waiting
    /// (#10641). Kept until it has closed ([`Self::has_closed`]).
    closing: Mutex<HashSet<u32>>,
    /// The waiting tasks whose Stop is ending their program and leaving them waiting (#10641):
    /// each is stopping until it sleeps, and its program's end is read as its hibernation until
    /// its stop has let go of it.
    resting: Mutex<HashSet<u32>>,
}

impl Stopping {
    fn closing(&self) -> MutexGuard<'_, HashSet<u32>> {
        self.closing.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn resting(&self) -> MutexGuard<'_, HashSet<u32>> {
        self.resting.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Chat `session` is off the board: no close of it is under way.
    pub(crate) fn has_closed(&self, session: u32) {
        self.closing().remove(&session);
    }

    /// **Whether task `task`, dispatched by chat `asker`, is being closed** (#10641), and not
    /// only stopped: by Close now or a close, or by a stop its asking chat is in too.
    pub(crate) fn closes(&self, task: u32, asker: u32) -> bool {
        if self.closing().contains(&task) {
            return true;
        }
        let stops = self.stops();
        stops.stopping(task) && stops.stopping(asker)
    }

    /// Whether a program end of chat `session` now is its stop's ([`Self::is_stopping`]), and not
    /// the hibernation a Stop of a waiting task ends it by (#10641).
    pub(crate) fn ends_its_program(&self, session: u32) -> bool {
        // Read first: a stop is let go of before its mark here goes.
        let resting = self.resting().contains(&session);
        !resting && self.is_stopping(session)
    }

    fn stops(&self) -> MutexGuard<'_, Stops> {
        self.stops.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Takes the one report chat `session`'s stop asks for ([`Stops::take_last_report`]).
    pub fn take_last_report(&self, session: u32) -> bool {
        self.stops().take_last_report(session)
    }

    /// Gives back a report taken and not sent ([`Stops::give_back_last_report`]).
    pub fn give_back_last_report(&self, session: u32) {
        self.stops().give_back_last_report(session);
    }

    /// Whether chat `session` is being stopped, **by the person or at a limit they set**: such
    /// a chat is not started again under a new number, which would take it out of its stop. A
    /// task its own chat is cancelling is not ([`Self::is_cancelling`]).
    pub fn is_stopping(&self, session: u32) -> bool {
        let in_a_stop = self.stops().stopping(session);
        in_a_stop && !self.is_cancelling(session)
    }

    /// Whether chat `session` is in a stop of any kind, a cancel's too: it is typed that stop's
    /// line and no other.
    pub fn in_its_last_turn(&self, session: u32) -> bool {
        self.stops().stopping(session)
    }

    fn cancelled(&self) -> MutexGuard<'_, HashMap<u32, bool>> {
        self.cancelled
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// **Whether the chat that dispatched task `session` is cancelling it** (#1459), on this
    /// engine: from the cancel until its end, or until the person's stop takes it over.
    pub fn is_cancelling(&self, session: u32) -> bool {
        self.cancelled().contains_key(&session)
    }

    /// Every chat being stopped by the person or at a limit: a cancel is not drawn as a stop.
    pub fn now(&self) -> Vec<u32> {
        let now = self.stops().now();
        now.into_iter()
            .filter(|session| !self.is_cancelling(*session))
            .collect()
    }

    fn limited(&self) -> MutexGuard<'_, HashMap<u32, purlis_core::dispatchlimits::Reached>> {
        self.limited.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// **The limit purlis stops chat `session` at**, where its stop is purlis's at a limit and
    /// not the person's (#1512): what its last-turn line, its record and the word to the chat
    /// that asked say instead of "the person".
    pub fn limit_of(&self, session: u32) -> Option<purlis_core::dispatchlimits::Reached> {
        self.limited().get(&session).copied()
    }

    fn named(&self) -> MutexGuard<'_, HashMap<u32, Vec<String>>> {
        self.named.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The tasks being ended below chat `session` in the stop the person pressed on it, by
    /// name: what its word to the chat that asked names.
    pub fn ended_below(&self, session: u32) -> Vec<String> {
        self.named().get(&session).cloned().unwrap_or_default()
    }

    /// [`Self::ended_below`], for a word that names them now: taken, so no second word does.
    pub(crate) fn take_ended_below(&self, session: u32) -> Vec<String> {
        self.named().remove(&session).unwrap_or_default()
    }

    /// **Whether chat `chat` is typed no line yet** (#1498): the person pressed Stop all tasks
    /// on it, and a task of that press is still being stopped. Each task's word is left for
    /// it as it comes, and it is typed one line for all of them when the last has ended, so a
    /// fan-out the person halts wakes it once and not once per task.
    pub fn holds_word_for(&self, chat: u32) -> bool {
        let mut all = self.all.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(tasks) = all.get_mut(&chat) else {
            return false;
        };
        {
            let stops = self.stops();
            tasks.retain(|task| stops.stopping(*task));
        }
        if tasks.is_empty() {
            all.remove(&chat);
            return false;
        }
        true
    }

    /// **Chat `chat` has left its stop** (#1498, review M1): every session whose Stop all
    /// tasks listed it is woken once the hold is let go, wherever in the tree the chat was. Its
    /// own word went to the chat that asked for it, which may be a task between it and the
    /// session; the session's gate is asked again all the same, so the last of its press to
    /// end, at any depth and by any road, is what types its one line.
    fn left(&self, chat: u32) {
        let listed: Vec<u32> = self
            .all
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .filter(|(_, tasks)| tasks.contains(&chat))
            .map(|(session, _)| *session)
            .collect();
        let mut wake = self.wake.lock().unwrap_or_else(PoisonError::into_inner);
        for session in listed {
            if !wake.contains(&session) {
                wake.push(session);
            }
        }
    }

    /// Chat `session` itself has closed: a Stop all tasks pressed on it holds nothing more
    /// (review F3).
    fn session_gone(&self, session: u32) {
        self.all
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&session);
        self.wake
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|one| *one != session);
    }

    /// Keeps `acts` for [`carry_pending`].
    fn pend(&self, acts: Vec<Act>) {
        self.pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend(acts);
    }
}

impl Stopping {
    /// A chat was closed under the deciding lock, and `after` is what it leaves to do once the
    /// lock is let go (#8558).
    pub(crate) fn after_close(&self, after: crate::planes::AfterClose) {
        self.after_close
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(after);
    }

    /// What the chats closed since the last look left to do, in the order they closed.
    pub(crate) fn closed_since(&self) -> Vec<crate::planes::AfterClose> {
        std::mem::take(
            &mut *self
                .after_close
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
        )
    }
}

/// Carries out what stops asked for under a hold of the deciding lock, now that it is let go.
/// Called by whoever held it: a close, "Stop them", a chat started again in its own place.
pub(crate) fn carry_pending(held: &Arc<Held>) {
    let acts = std::mem::take(
        &mut *held
            .stopping()
            .pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner),
    );
    carry_out(held, acts);
    // The sessions a task of whose Stop all tasks has left its stop (#1498): each is typed its
    // one line once the last has (`Stopping::holds_word_for`).
    let wake = std::mem::take(
        &mut *held
            .stopping()
            .wake
            .lock()
            .unwrap_or_else(PoisonError::into_inner),
    );
    for session in wake {
        crate::dispatched::told_or_settled(held, session);
    }
}

/// **A cancel of each of `chats` on this engine stands down** before the person's stop (or
/// purlis's at a limit) is pressed on it (D-T59-j3): the stop is the later word, and begins
/// as for a chat that was not being stopped, with its own line and its own word to the chat
/// that asked. A cancel whose end is decided is left to end: it has its report.
fn cancels_give_way(held: &Held, chats: &[u32]) {
    for chat in chats {
        if !held.stopping().is_cancelling(*chat) {
            continue;
        }
        let let_go = held.stopping().stops().let_go_of_a_cancel(*chat);
        if let_go {
            held.stopping().cancelled().remove(chat);
        }
    }
}

/// A cancel of each of `chats` stands down: the person's stop is the later word (D-T59-j3).
fn cancels_stand_down(held: &Held, chats: &[u32]) {
    let mut ledger = held.tasks().ledger();
    for chat in chats {
        ledger.stood_down(*chat);
    }
}

/// The facts [`last_turn`] decides on, for chat `session` of `held`. A chat that is not open
/// reads as ended, which ends its stop.
fn facts_of(held: &Held, session: u32) -> Facts {
    let open = held
        .chats()
        .open_now()
        .into_iter()
        .find(|open| open.session == session);
    let board = held.board().glance(session);
    match open {
        Some(open) => {
            let task = open
                .from
                .as_ref()
                .is_some_and(|from| from.mode == purlis_core::dispatchdecision::Mode::Task);
            // A task whose report is settled has nothing left to write: it sent it, or purlis
            // said in its place that it went without one. **But a cancel of one that reported
            // while its program still runs** (#3899) asks it for its one more report, which it
            // may send (`Owed::Again`), so it is given the cancel's turn.
            let cancelling = held.stopping().is_cancelling(session);
            let ended = matches!(board.state, State::Done | State::Failed);
            let settled = task
                && open.from.as_ref().is_some_and(|from| {
                    from.report != purlis_core::reopen::Owed::Due
                        && !(cancelling
                            && dispatched::still_running_after_report(from.report, ended))
                });
            let harness = held.chats().harness(session);
            let measured = dispatched::told_by_a_line(harness);
            Facts {
                state: board.state,
                asking: board.asking,
                ask_open: held.asks_open_for(session),
                turns: board.turns,
                shell: open.harness.is_none() && open.profile.is_none(),
                dispatched: open.from.is_some() && !settled,
                task,
                types: measured && !held.tasks().ledger().keyed(session),
                measured,
                interrupts: dispatched::interrupted_by_escape(harness),
                cancelled: cancelling,
            }
        }
        None => Facts {
            state: State::Done,
            asking: false,
            ask_open: false,
            turns: board.turns,
            shell: false,
            dispatched: false,
            task: false,
            types: false,
            measured: false,
            interrupts: false,
            cancelled: false,
        },
    }
}

/// Every open chat with the chat it is **below**, as `held` records them: the chat that
/// asked it for a task. **A handoff's chat is below no chat** (#1492, V100-69): the work
/// moved, and it is a session of its own, so a stop of the chat it came from "and everything
/// below it" does not take it, and it is not kept from starting chats by that stop. By the
/// record's kind, so a handoff that owes a report is the task its record says it is.
fn lineage_of(held: &Held) -> Vec<(u32, Option<u32>)> {
    held.chats()
        .open_now()
        .iter()
        .map(|chat| {
            (
                chat.session,
                chat.from.as_ref().and_then(asked_for_as_a_task),
            )
        })
        .collect()
}

/// The chat that asked for the chat `from` is the note of, where it asked for a task.
fn asked_for_as_a_task(from: &purlis_core::reopen::HandedFrom) -> Option<u32> {
    (from.mode == purlis_core::reopen::Mode::Task).then_some(from.chat)
}

/// Every open chat with the chat that started it, as a task or by a handoff: **who is told**
/// when a stopped chat ends, which a handoff's chat stopped by itself still has. Never what
/// is below what: that is [`lineage_of`].
fn started_of(held: &Held) -> Vec<(u32, Option<u32>)> {
    held.chats()
        .open_now()
        .iter()
        .map(|chat| (chat.session, chat.from.as_ref().map(|from| from.chat)))
        .collect()
}

/// The chat that started `chat`, by `lineage`.
fn started_in(lineage: &[(u32, Option<u32>)], chat: u32) -> Option<u32> {
    lineage
        .iter()
        .find(|(one, _)| *one == chat)
        .and_then(|(_, by)| *by)
}

/// **The person pressed Stop on chat `session`**, alone or with everything `below` it. The
/// only way a stop begins. Private to this file, so the window's commands ([`stop_chat`],
/// [`end_task`], and Stop on a paused chat's ask, [`stop_as_asked`]) are its only callers.
///
/// **The lineage is read and the stop recorded in one hold**, the one [`refuses_a_start`] and
/// [`sweeps`] take: a chat that opens is either read here, and stopped with the rest, or opens
/// after the stop is recorded, and is refused or ended as it opens.
///
/// **And under the lock a dispatch is decided and its slot reserved under** (D-T59-j4), so a
/// stop and a decision come one after the other: a dispatch decided first has its slot by the
/// time the stop is recorded, and is refused before its chat is started
/// ([`refuses_a_start`], asked again as it starts).
fn press(held: &Arc<Held>, session: u32, below: bool, way: Way) -> Result<(), String> {
    press_where(held, session, below, way, false)
}

/// **Stop on a paused chat's ask** (#6015): the window's Stop, the chat and every chat below
/// it, as [`stop_chat`] stops them. Only `crate::pausing` calls it, as the person answers.
pub(crate) fn stop_as_asked(held: &Arc<Held>, session: u32) -> Result<(), String> {
    press(held, session, true, Way::Report)
}

/// What ending a chat that is not a task, by the task's own command, is refused with.
pub const NOT_A_TASK: &str = "That chat is not a task, so it is not ended this way.";

/// [`press`]; where `a_task`, only on a chat a dispatch started as a task, asked under the
/// hold the stop is recorded in: what [`end_task`] holds to "a task, and still open" by.
fn press_where(
    held: &Arc<Held>,
    session: u32,
    below: bool,
    way: Way,
    a_task: bool,
) -> Result<(), String> {
    let acts = record(held, session, below, way, a_task, || ())?;
    carry_out(held, acts);
    Ok(())
}

/// Records the stop [`press_where`] asks for, under the lock a report is taken under, and
/// answers what it asks the app to do, not yet done. `while_held` runs before that lock is let
/// go: nothing in the app, and what a test parks a report on the lock with.
fn record(
    held: &Arc<Held>,
    session: u32,
    below: bool,
    way: Way,
    a_task: bool,
    while_held: impl FnOnce(),
) -> Result<Vec<Act>, String> {
    let acts = {
        let _deciding = held.chats().deciding();
        let lineage = lineage_of(held);
        if !lineage.iter().any(|(chat, _)| *chat == session) {
            return Err("That chat is not open any more.".to_owned());
        }
        let is_a_task = held.chats().handed_from(session).is_some_and(|from| {
            from.mode == purlis_core::dispatchdecision::Mode::Task && from.chat != session
        });
        if a_task && !is_a_task {
            return Err(NOT_A_TASK.to_owned());
        }
        // **A task being stopped is not stopped a second time**: it has its one short turn,
        // and asking again for its report must not be what cuts that turn. Close now is the
        // way to end it without waiting.
        if a_task && way == Way::Report && held.stopping().is_stopping(session) {
            return Ok(Vec::new());
        }
        let order = subtree(&lineage, session, below);
        let started = started_of(held);
        // The tasks ended with it, below it, that still owed their report: what the word to
        // the chat that asked names. Read here, while each is still open.
        let named: Vec<String> = order
            .iter()
            .filter(|chat| **chat != session)
            .filter(|chat| held.chats().owed_task_report(**chat).is_some())
            .filter_map(|chat| held.chats().shown_name(*chat))
            .map(|name| purlis_core::handback::in_purlis_s_line(&name))
            .take(purlis_core::handback::MOST_NAMED_BELOW)
            .collect();
        if is_a_task && !named.is_empty() {
            // Added to what an earlier press on it named: a task below that has ended since
            // was ended with it all the same.
            let mut all = held.stopping().named();
            let known = all.entry(session).or_default();
            for name in named {
                if !known.contains(&name) && known.len() < purlis_core::handback::MOST_NAMED_BELOW {
                    known.push(name);
                }
            }
        }
        cancels_give_way(held, &order);
        if way == Way::Now {
            held.stopping().closing().extend(&order);
        }
        let acts = held.stopping().stops().press(
            &order,
            way,
            |chat| started_in(&started, chat),
            |chat| facts_of(held, chat),
        );
        cancels_stand_down(held, &order);
        while_held();
        acts
    };
    // Its home settles nothing of a chat being stopped, so it is told as the stop is recorded and
    // before any of it is carried out (#2226).
    held.hooks().home().changed();
    Ok(acts)
}

/// **"Stop them"** (#1443): the person's answer as they close chat `asker`. Every chat at work
/// below it (`order`, deepest first) is stopped by the stop every chat is stopped by: one short
/// turn for a chat another chat started, then its end, and the one word to the chat that asked.
///
/// Under the caller's hold of the deciding lock, which the close of `asker` is made under too:
/// no chat below starts another between the answer and the stop, and from here on none of them
/// starts one at all ([`refuses_a_start`]). What the stop asks for is carried out when the hold
/// is let go ([`carry_pending`]).
pub(crate) fn press_below(held: &Held, order: &[u32], _deciding: &crate::handoff::Deciding<'_>) {
    if order.is_empty() {
        return;
    }
    let started = started_of(held);
    cancels_give_way(held, order);
    let acts = held.stopping().stops().press(
        order,
        Way::Report,
        |chat| started_in(&started, chat),
        |chat| facts_of(held, chat),
    );
    cancels_stand_down(held, order);
    held.hooks().home().changed();
    held.stopping().pend(acts);
}

/// [`press`], for a test in another file that holds a plane open. Not in the app.
#[cfg(test)]
pub(crate) fn press_in_a_test(held: &Arc<Held>, session: u32, below: bool) -> Result<(), String> {
    press(held, session, below, Way::Report)
}

/// [`end_a_task`], for a test in another file that holds a plane open. Not in the app.
#[cfg(test)]
pub(crate) fn end_task_in_a_test(
    held: &Arc<Held>,
    session: u32,
    way: Way,
    below: bool,
) -> Result<(), String> {
    end_a_task(held, session, way, below)
}

/// Records the person's end of task `session` and carries nothing out: the moment between a
/// press and the ends it decided, held open for a test. `while_held` runs under the lock the
/// stop is recorded under.
#[cfg(test)]
pub(crate) fn record_in_a_test(
    held: &Arc<Held>,
    session: u32,
    way: Way,
    below: bool,
    while_held: impl FnOnce(),
) -> Result<Vec<Act>, String> {
    record(held, session, below, way, true, while_held)
}

/// Carries out what [`record_in_a_test`] answered, or part of it.
#[cfg(test)]
pub(crate) fn carry_out_in_a_test(held: &Arc<Held>, acts: Vec<Act>) {
    carry_out(held, acts);
}

/// A clock of chat `session`'s stop ran out, in a test that does not wait for it: the line it
/// was sent began no turn (`unheard`), or its last turn took too long.
#[cfg(test)]
pub(crate) fn clock_ran_out_in_a_test(held: &Arc<Held>, session: u32, unheard: bool) {
    let Some(number) = held.stopping().stops().number(session) else {
        return;
    };
    let acts = if unheard {
        held.stopping()
            .stops()
            .unheard(session, number, |chat| facts_of(held, chat))
    } else {
        held.stopping()
            .stops()
            .timed_out(session, number, |chat| facts_of(held, chat))
    };
    carry_out(held, acts);
}

/// The moment an interrupted turn is given has passed for chat `session`, in a test that does
/// not wait for it.
#[cfg(test)]
pub(crate) fn settled_in_a_test(held: &Arc<Held>, session: u32) {
    let Some(number) = held.stopping().stops().number(session) else {
        return;
    };
    let acts = held
        .stopping()
        .stops()
        .settled(session, number, |chat| facts_of(held, chat));
    carry_out(held, acts);
}

/// **Whether chat `chat` may start no chat**: it is being stopped, or is below a chat that is
/// (#1448). Asked as a ticket is spent on a handoff or a dispatch, before either starts
/// anything, and never as one is minted: a ticket is also what the chat's one last report is
/// sent on, so a chat in a stop is still given one (D-T59-j9).
///
/// **It is a chat's own start that is refused.** The person asking a persona from that chat's
/// tab (#1438) is not the chat starting one: they pressed Stop, and they may still ask
/// (D-T59-j4). The callers ask this of a chat's own ask only.
pub(crate) fn refuses_a_start(held: &Held, chat: u32) -> bool {
    // **A cancelled task that has reported ends at its report** (D-1459-4), and starts nothing
    // on the way: its cancel is over, and it is ending all the same.
    if held.tasks().ledger().cancelled_and_ending(chat) {
        return true;
    }
    let stops = held.stopping().stops();
    if stops.idle() {
        return false;
    }
    let lineage = lineage_of(held);
    // A cancel takes the task alone: the chats it started are not held to it.
    stops.holds_but(
        chat,
        |one| started_in(&lineage, one),
        |one| held.stopping().is_cancelling(one),
    )
}

/// **Chat `started` has just opened for chat `asker`**: when `asker` came under a stop while it
/// was starting, `started` is ended here and now, and the answer is true. The start is then
/// refused in [`STARTS_NOTHING`]'s words, and nothing of it outlives the stop.
pub(crate) fn sweeps(held: &Held, started: u32, asker: u32) -> bool {
    if !refuses_a_start(held, asker) {
        return false;
    }
    if let Err(why) = held.close_chat(started) {
        tracing::warn!(
            "purlis: chat {started}, started by a chat being stopped, did not end cleanly ({why})"
        );
    }
    true
}

/// A report reached the plane from chat `chat`: its stop, if it has one, moves on.
pub fn reported(held: &Arc<Held>, chat: u32) {
    let acts = held
        .stopping()
        .stops()
        .moved(chat, |chat| facts_of(held, chat));
    carry_out(held, acts);
}

/// Chat `session`'s program ended on its own while it was being stopped: it is ended as a stop
/// ends it, and the chat that asked is told.
pub fn exited(held: &Arc<Held>, session: u32) {
    let acts = held
        .stopping()
        .stops()
        .give_up(session, |chat| facts_of(held, chat));
    carry_out(held, acts);
}

/// Chat `session` was closed by another road: its stop is let go of, and whatever waited for
/// it begins once the close's hold is let go ([`carry_pending`]): a close is made under the
/// lock that ending the next chat takes.
pub fn closed(held: &Held, session: u32) {
    held.stopping().named().remove(&session);
    // A session waiting for the end of a Stop all tasks this chat was in is woken once the
    // close's hold is let go, and one that closed holds no word and no mark (#1498).
    held.stopping().left(session);
    held.stopping().session_gone(session);
    held.at_limits().clear(session);
    held.stopping().limited().remove(&session);
    // Closing until it is off the board: its program's end meanwhile is the close's (#10641).
    held.stopping().closing().insert(session);
    held.stopping().cancelled().remove(&session);
    let acts = held
        .stopping()
        .stops()
        .forget(session, |chat| facts_of(held, chat));
    held.stopping().pend(acts);
}

/// Carries `acts` out in order, and whatever each one leads to.
fn carry_out(held: &Arc<Held>, acts: Vec<Act>) {
    let mut acts = std::collections::VecDeque::from(acts);
    while let Some(act) = acts.pop_front() {
        match act {
            Act::Begun {
                session,
                number,
                send,
            } => {
                // A cancel is the asking chat's, and is not drawn as the person's stop.
                if !held.stopping().is_cancelling(session) {
                    held.tell_stop(session, StopPhase::Stopping);
                }
                end_later(held, session, number);
                if send {
                    acts.push_front(Act::Send { session });
                }
            }
            Act::Send { session } => {
                // The command it is told is the one its report is taken by.
                let task = held
                    .chats()
                    .handed_from(session)
                    .is_some_and(|from| from.mode == purlis_core::dispatchdecision::Mode::Task);
                // A cancelled task is marked asked: what is written for it, if it sends no
                // report, says it was.
                let cancelled = {
                    let mut marks = held.stopping().cancelled();
                    marks
                        .get_mut(&session)
                        .map(|asked| std::mem::replace(asked, true))
                };
                let line = match held.stopping().limit_of(session).filter(|_| task) {
                    // A cancel's own line: the chat that asked cancelled it (#1459).
                    _ if cancelled.is_some() => {
                        format!(
                            "{}\r",
                            crate::curation::bracketed(dispatched::CANCEL_PROMPT)
                        )
                    }
                    Some(reached) => sent_at_a_limit(reached),
                    None => sent_as(task),
                };
                let sent = held.type_in_turn(session, line.as_bytes());
                if sent.is_err() {
                    // Nothing to write to: it is ended as it stands.
                    let more = held
                        .stopping()
                        .stops()
                        .give_up(session, |chat| facts_of(held, chat));
                    for act in more.into_iter().rev() {
                        acts.push_front(act);
                    }
                } else if task {
                    // The line starts a turn, and the task is working again from now: said
                    // to the ledger as any line purlis types is. And a line that starts no
                    // turn purlis hears ends the stop, by the bound a cancel's line has.
                    held.tasks().ledger().line_typed(session);
                    let number = held.stopping().stops().number(session);
                    if let Some(number) = number {
                        look_later(
                            held,
                            session,
                            number,
                            dispatched::A_PROMPT_IS_HEARD_WITHIN,
                            Clock::Unheard,
                        );
                    }
                }
            }
            Act::Interrupt { session, number } => {
                if let Err(why) = held.type_in_turn(session, dispatched::INTERRUPT) {
                    tracing::warn!("purlis: chat {session}'s turn could not be ended ({why})");
                }
                look_later(
                    held,
                    session,
                    number,
                    dispatched::A_TURN_STOPS_WITHIN,
                    Clock::Settled,
                );
            }
            Act::End {
                session,
                wrote,
                tell,
            } => end(held, session, wrote, tell),
            Act::Clock { session, number } => end_later(held, session, number),
        }
    }
}

/// Ends chat `session`, stopped by the person: the chat that asked is told when `tell`, in
/// purlis's own marked word, then the chat is closed as its tab's Close closes it, and the
/// window takes its tab away.
///
/// **The word and the close are one step, under one hold of the lock a report is taken
/// under** (#1488, review M1; review-1438 F4). The chat is still stopping until that close
/// lets go of it, so from the moment its end was decided to the moment its program is gone it
/// starts no chat and no report of its is an ordinary one: one in flight is taken first, as
/// its stop's, or finds it settled and is refused.
fn end(held: &Held, session: u32, wrote: bool, tell: bool) {
    if held.stopping().is_cancelling(session) {
        cancel_ends(held, session);
        return;
    }
    if tell && goes_on_waiting(held, session) {
        return;
    }
    // The chat that asked for it, where it is a task: read before its record goes.
    let asker = held
        .chats()
        .handed_from(session)
        .filter(|from| from.mode == purlis_core::dispatchdecision::Mode::Task)
        .map(|from| from.chat);
    #[cfg(test)]
    crate::planes::tests_pause::before_a_close_decides(held.root());
    let (closed, waited) = {
        let deciding = held.chats().deciding();
        // Told of also where the chat that asked ends in the same stop: to the chat above it.
        let waited = crate::waitends::Closing::of(held, session)
            .map(|closing| closing.stopped_at(held.stopping().limit_of(session)));
        // Read under the hold: a report taken a moment ago has named them already.
        let below = held.stopping().named().remove(&session).unwrap_or_default();
        crate::handoff::operator_stopped(held, session, wrote, tell, below, &deciding);
        let closed = held.close_chat_held(session, &deciding);
        held.stopping().limited().remove(&session);
        (closed, waited)
    };
    if let Err(why) = closed {
        tracing::warn!("purlis: chat {session}, stopped, did not end cleanly ({why})");
    }
    // Let go of whatever the close found nothing of: a chat that had gone already.
    held.stopping().stops().forget(session, |_| Facts {
        state: State::Done,
        asking: false,
        ask_open: false,
        turns: 0,
        shell: false,
        dispatched: false,
        task: false,
        types: false,
        measured: false,
        interrupts: false,
        cancelled: false,
    });
    held.stops_carry_on();
    // The chat that asked is woken as for any report, the lock let go (V100-6).
    if let Some(asker) = asker {
        // And it is looked at as a chat that may have nothing left to wait on (#1491).
        crate::dispatched::told_or_settled(held, asker);
    }
    match waited {
        // The word its last report came in said that purlis stopped it at a limit.
        Some(closed) if wrote && tell && closed.at_a_limit() => closed.told(held),
        waited => crate::dispatched::waiting_task_closed(held, waited),
    }
    held.tell_stop(session, StopPhase::Stopped);
}

/// **Stops task `session`, which waits on its request, and leaves it waiting** (#10641): its
/// program is ended and its conversation kept, as a hibernation ends it, the chat that asked is
/// told that a tell starts it again and which tasks below it ended with it, and the window that
/// it is stopping no more, its tab kept. False, with the task to be closed as any other is, where
/// the person chose Close now, where nothing could resume it, or where its host did not hibernate
/// it: **it is stopping until it sleeps**, so the stop goes on with all it held.
fn goes_on_waiting(held: &Held, session: u32) -> bool {
    if held.stopping().closing().contains(&session)
        || !crate::dispatched::may_sleep_on(held, session)
    {
        return false;
    }
    // One that slept already had no program to stop: nobody is told of it a second time.
    let stopped_now = held.hibernated().of(session).is_none() && {
        held.stopping().resting().insert(session);
        match held.hibernate_chat_stopped(session) {
            Ok(()) => true,
            // It came to rest, or its program ended, as this was decided.
            Err(_) if held.hibernated().of(session).is_some() => false,
            Err(why) => {
                held.stopping().resting().remove(&session);
                tracing::warn!("purlis: waiting task {session} is closed by its stop ({why:?})");
                return false;
            }
        }
    };
    let below = {
        let _deciding = held.chats().deciding();
        // The person pressed Close now as its program ended: it is closed.
        if held.stopping().closing().contains(&session) {
            held.stopping().resting().remove(&session);
            return false;
        }
        held.stopping().left(session);
        held.at_limits().clear(session);
        held.stopping().limited().remove(&session);
        let acts = held
            .stopping()
            .stops()
            .forget(session, |chat| facts_of(held, chat));
        held.stopping().resting().remove(&session);
        held.stopping().pend(acts);
        held.stopping().take_ended_below(session)
    };
    if stopped_now || !below.is_empty() {
        crate::dispatched::program_stopped(held, session, below);
    }
    held.stops_carry_on();
    held.tell_stop(session, StopPhase::StillWaiting);
    crate::waitends::stop_over(held);
    true
}

/// **A cancel's turn is over** (#1459): the task sent its report, or its turn ended without
/// one, or its bound passed, or its program ended. Where it sent none, purlis writes it in its
/// place, as `cancelled`, in the sentence that says why ([`cancelled_unreported`]). Then the
/// cancel lets go of the task, and **its end is its report's** (#1485): its program is ended
/// once that turn is over, never under the person looking at it, and never while a task of its
/// own is at work. It starts no chat on the way (D-1459-4,
/// `Ledger::cancelled_and_ending`).
///
/// Under one hold of the lock a report is taken under, which is the one the person's stop is
/// recorded under: a cancel the stop took over a moment ago is not ended here, and a report the
/// task sends meanwhile is its one report, taken first or refused.
fn cancel_ends(held: &Held, session: u32) {
    let asked = held.stopping().cancelled().get(&session).copied();
    let written = {
        let deciding = held.chats().deciding();
        // The person's stop took it over: that stop ends it.
        if !held.stopping().is_cancelling(session) {
            return;
        }
        let written = held.chats().owed_task_report(session).map(|_| {
            let text = cancelled_unreported(held, session, asked.unwrap_or(false));
            crate::handoff::report_for_held(
                held,
                session,
                text,
                purlis_core::handback::Outcome::Cancelled,
                &deciding,
            )
        });
        // Let go of under the same hold: from here the task is ending at its report, which
        // the ledger keeps it to.
        held.stopping().cancelled().remove(&session);
        let acts = held
            .stopping()
            .stops()
            .forget(session, |chat| facts_of(held, chat));
        held.stopping().pend(acts);
        written
    };
    held.stops_carry_on();
    // Its own report, where it sent one, was delivered and set its end as it landed.
    match written {
        Some(Ok(tell)) => crate::handoff::after_a_report(held, session, tell),
        Some(Err(why)) => {
            tracing::warn!("purlis: a cancelled task's report was not written ({why})");
        }
        // It owed none: it had reported before the cancel, while its program still ran
        // (#3899). Where it sent no other in the cancel's turn, the one it had stands, and its
        // program is ended at it.
        None => crate::dispatched::cancelled_without_a_report(held, session),
    }
    // Its program may run on for a while: the tasks held back beside it wait for that no longer.
    crate::waitends::stop_over(held);
}

/// The report purlis writes for cancelled task `session`, which sent none, **in the sentence
/// that is true of it**: its program had ended; it was asked (`asked`) and ended its turn
/// without one, or was still at work when its time ran out; its harness is one purlis types
/// nothing into and its turn has ended; or purlis could not ask it in the time a cancel gives.
fn cancelled_unreported(held: &Held, session: u32, asked: bool) -> &'static str {
    let now = facts_of(held, session);
    let turn_over = now.state == State::Waiting && !now.prompt_showing();
    if matches!(now.state, State::Done | State::Failed) {
        dispatched::ENDED_UNREPORTED
    } else if asked && turn_over {
        dispatched::CANCELLED_UNREPORTED
    } else if asked {
        dispatched::CANCELLED_UNREPORTED_IN_TIME
    } else if !now.measured && turn_over {
        dispatched::CANCELLED_UNASKED
    } else {
        dispatched::CANCELLED_UNASKED_IN_TIME
    }
}

/// **The chat that dispatched task `task` cancels it** (#1459): its one bounded turn, on this
/// engine. Under the caller's hold of the lock a report is taken and a stop recorded under, so
/// a cancel, a stop and a report land in one order. The cancel is the ledger's to record first
/// (`Ledger::cancel`); what it asks for is carried out once the hold is let go, by the caller's
/// `stops_carry_on`.
pub(crate) fn cancel(held: &Held, task: u32, _deciding: &crate::handoff::Deciding<'_>) {
    press_a_cancel(held, task);
}

/// [`cancel`]'s press, under the caller's hold of the lock a stop is recorded under.
fn press_a_cancel(held: &Held, task: u32) {
    held.stopping().cancelled().insert(task, false);
    let started = started_of(held);
    let acts = held.stopping().stops().press(
        &[task],
        Way::Report,
        |chat| started_in(&started, chat),
        |chat| facts_of(held, chat),
    );
    // As a stop: the home settles nothing of it.
    held.hooks().home().changed();
    held.stopping().pend(acts);
}

/// Cancelled task `old` is now `new`, the same chat started again under a new number (a
/// restart to take a grant, say): its cancel goes on as a cancel of `new`, from the start,
/// since what was typed went to the old one's pane. Under the hold [`cancel`] is made under,
/// which the caller holds as it moves the chat to its new number; what it asks for is carried
/// out once that is let go.
pub(crate) fn cancel_followed(held: &Held, old: u32, new: u32) {
    if old == new || !held.stopping().is_cancelling(old) {
        return;
    }
    press_a_cancel(held, new);
}

/// Ends stop `number` of chat `session` when its last turn has taken too long. On a thread of
/// its own, holding the plane only weakly: a closed project is not kept open by it.
fn end_later(held: &Arc<Held>, session: u32, number: u64) {
    let weak = Arc::downgrade(held);
    let clock = std::thread::Builder::new()
        .name("purlis-chat-stop".into())
        .spawn(move || {
            std::thread::sleep(LAST_TURN);
            let Some(held) = weak.upgrade() else { return };
            let acts = held
                .stopping()
                .stops()
                .timed_out(session, number, |chat| facts_of(&held, chat));
            carry_out(&held, acts);
        });
    if let Err(why) = clock {
        // Its last turn is then bounded by nothing but the person's second press.
        tracing::warn!(
            "purlis: the clock for chat {session}'s last turn could not be started ({why}), so \
             it ends when that turn does, or when Stop is pressed on it again"
        );
    }
}

/// Which of a task's stop's two short clocks ran out ([`look_later`]).
#[derive(Clone, Copy)]
enum Clock {
    /// Its interrupted turn has had its moment to stop.
    Settled,
    /// Its line has had as long as a line is given to start a turn purlis hears.
    Unheard,
}

/// Looks at stop `number` of chat `session` again in `after`. On a thread of its own, holding
/// the plane only weakly, as [`end_later`] does.
fn look_later(held: &Arc<Held>, session: u32, number: u64, after: Duration, clock: Clock) {
    let weak = Arc::downgrade(held);
    let spawned = std::thread::Builder::new()
        .name("purlis-task-stop".into())
        .spawn(move || {
            std::thread::sleep(after);
            let Some(held) = weak.upgrade() else { return };
            let acts = {
                let mut stops = held.stopping().stops();
                match clock {
                    Clock::Settled => stops.settled(session, number, |chat| facts_of(&held, chat)),
                    Clock::Unheard => stops.unheard(session, number, |chat| facts_of(&held, chat)),
                }
            };
            carry_out(&held, acts);
        });
    if let Err(why) = spawned {
        // Its stop is still bounded by its last turn's own clock, and by a second press.
        tracing::warn!("purlis: a clock for chat {session}'s stop could not be started ({why})");
    }
}

/// **What Stop all tasks on a session would end** (#1498, V100-53), as the window asks before
/// it does it: the one confirmation names the count.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct AllTasksEnding {
    /// The session, as its row names it.
    pub name: String,
    /// The tasks at work below it that the answer ends, by number, deepest first: those that
    /// have not reported, or are mid-turn or asking the person something, and are not being
    /// stopped already. The same chats the close of a session asks about ("Stop them").
    pub tasks: Vec<u32>,
}

/// What Stop all tasks is refused with where no task below the session is at work.
pub const NO_TASK_AT_WORK: &str =
    "No task below that chat is at work any more, so there is nothing to stop.";

/// The tasks at work below chat `session` that Stop all tasks ends: every one, at any depth,
/// deepest first, but those being stopped already, which have their one short turn.
fn all_tasks_below(held: &Held, session: u32) -> Vec<u32> {
    crate::handoff::at_work_below(held, session)
        .into_iter()
        .filter(|task| !held.stopping().is_stopping(*task))
        .collect()
}

/// [`AllTasksEnding`] for chat `session` of `held`.
pub(crate) fn all_tasks_ending_of(held: &Held, session: u32) -> Result<AllTasksEnding, String> {
    let name = held
        .chats()
        .shown_name(session)
        .ok_or_else(|| "That chat is not open any more.".to_owned())?;
    Ok(AllTasksEnding {
        name,
        tasks: all_tasks_below(held, session),
    })
}

/// **Stop all tasks** (#1498, V100-53): the person stops every task at work below chat
/// `session`, and the session keeps running. Answers how many it stops.
///
/// **The stop every chat is stopped by, the way Stop and get its report is** ([`Way::Report`]):
/// each task gets its one short turn where purlis may type into it, and is ended as it stands
/// where it may not, deepest first, and the chat that asked for each is told in purlis's own
/// word. Nothing here ends a chat any other way.
///
/// **No more than the person agreed to**: only the tasks of `asked`, the ones the question
/// named, and of those only the ones still at work below the session now. A task that started
/// after the question was asked is not stopped by its answer.
///
/// **The session is typed one line, once** ([`Stopping::holds_word_for`]): each task's word is
/// left for it as it comes, and the line goes when the last of them has ended.
///
/// Read and recorded in one hold of the lock a dispatch is decided and a report taken under,
/// as [`record`] is.
fn stop_all_tasks_of(held: &Arc<Held>, session: u32, asked: &[u32]) -> Result<u32, String> {
    let (acts, count) = {
        let _deciding = held.chats().deciding();
        if held.chats().shown_name(session).is_none() {
            return Err("That chat is not open any more.".to_owned());
        }
        let order: Vec<u32> = all_tasks_below(held, session)
            .into_iter()
            .filter(|task| asked.contains(task))
            .collect();
        if order.is_empty() {
            return Err(NO_TASK_AT_WORK.to_owned());
        }
        // Each task's word names the tasks ended with it, below it, that still owed their
        // report: what a press on that task alone would have named.
        let lineage = lineage_of(held);
        {
            let mut named = held.stopping().named();
            for task in &order {
                let below: Vec<String> = subtree(&lineage, *task, true)
                    .into_iter()
                    .filter(|chat| chat != task && order.contains(chat))
                    .filter(|chat| held.chats().owed_task_report(*chat).is_some())
                    .filter_map(|chat| held.chats().shown_name(chat))
                    .map(|name| purlis_core::handback::in_purlis_s_line(&name))
                    .take(purlis_core::handback::MOST_NAMED_BELOW)
                    .collect();
                if !below.is_empty() {
                    named.entry(*task).or_default().extend(below);
                }
            }
        }
        let started = started_of(held);
        cancels_give_way(held, &order);
        let acts = held.stopping().stops().press(
            &order,
            Way::Report,
            |chat| started_in(&started, chat),
            |chat| facts_of(held, chat),
        );
        cancels_stand_down(held, &order);
        // After the press, so every task of it reads as stopping when the gate is asked.
        held.stopping()
            .all
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(session)
            .or_default()
            .extend(order.iter().copied());
        (acts, u32::try_from(order.len()).unwrap_or(u32::MAX))
    };
    carry_out(held, acts);
    // A task ended as it stood has ended already: the session is told now if all have.
    crate::dispatched::told_or_settled(held, session);
    Ok(count)
}

/// [`stop_all_tasks_of`], for a test in another file that holds a plane open. Not in the app.
#[cfg(test)]
pub(crate) fn stop_all_tasks_in_a_test(
    held: &Arc<Held>,
    session: u32,
    asked: &[u32],
) -> Result<u32, String> {
    stop_all_tasks_of(held, session, asked)
}

/// **purlis stops `task` at its time limit, or at its session's token limit** (#1512, V100-59),
/// with everything below it,
/// deepest first, by the stop Stop and get its report is ([`Way::Report`]). A chat below it
/// is stopped, at a time limit, as "with the task above it" ([`Reached::Above`]), never as past a time of its
/// own. A task that is not open, not a task, or already being stopped is left as it is: a stop
/// already under way has its one short turn, and this begins no second one. Answers how many it
/// stops. Each stopped chat's record keeps which limit, so its finished row says it.
///
/// **Only the app's own clock calls it** ([`crate::overlimit`]), from the limits the person
/// wrote: no line a chat sends reads as one.
///
/// [`Reached::Above`]: purlis_core::dispatchlimits::Reached::Above
pub(crate) fn stop_at_a_limit(
    held: &Arc<Held>,
    task: u32,
    reached: purlis_core::dispatchlimits::Reached,
) -> u32 {
    use purlis_core::dispatchlimits::Reached;
    // A session's token limit is every task's of it, at any depth: each is told that one.
    let above = match reached {
        Reached::Time { limit, .. } | Reached::Above { limit } => Reached::Above { limit },
        tokens @ Reached::Tokens { .. } => tokens,
    };
    let (acts, count) = {
        let _deciding = held.chats().deciding();
        let lineage = lineage_of(held);
        let is_a_task = held.chats().handed_from(task).is_some_and(|from| {
            from.mode == purlis_core::dispatchdecision::Mode::Task && from.chat != task
        });
        if !is_a_task || held.stopping().is_stopping(task) {
            return 0;
        }
        // Deepest first, and the task itself last: `subtree`'s order.
        let order: Vec<u32> = subtree(&lineage, task, true)
            .into_iter()
            .filter(|chat| !held.stopping().is_stopping(*chat))
            .collect();
        {
            let mut named = held.stopping().named();
            for chat in &order {
                let below: Vec<String> = subtree(&lineage, *chat, true)
                    .into_iter()
                    .filter(|one| one != chat && order.contains(one))
                    .filter(|one| held.chats().owed_task_report(*one).is_some())
                    .filter_map(|one| held.chats().shown_name(one))
                    .map(|name| purlis_core::handback::in_purlis_s_line(&name))
                    .take(purlis_core::handback::MOST_NAMED_BELOW)
                    .collect();
                if !below.is_empty() {
                    named.entry(*chat).or_default().extend(below);
                }
            }
        }
        {
            let mut limited = held.stopping().limited();
            for chat in &order {
                let why = if *chat == task { reached } else { above };
                limited.insert(*chat, why);
                // Kept on its record before its end, so its finished row says which limit.
                if let Some(me) = crate::dispatches::chat_ref(held, *chat)
                    && let Some(record) = purlis_core::dispatchrecord::running_for(held.root(), &me)
                    && let Err(err) =
                        purlis_core::dispatchrecord::stopped_at(held.root(), &record.id, why)
                {
                    tracing::warn!("purlis: a task's record did not keep its limit ({err})");
                }
            }
        }
        let started = started_of(held);
        cancels_give_way(held, &order);
        let acts = held.stopping().stops().press(
            &order,
            Way::Report,
            |chat| started_in(&started, chat),
            |chat| facts_of(held, chat),
        );
        cancels_stand_down(held, &order);
        (acts, u32::try_from(order.len()).unwrap_or(u32::MAX))
    };
    carry_out(held, acts);
    count
}

/// What ending a task would do, as the window asks before it does it (#1488, V100-18): what
/// decides whether the person is asked anything, and which of the two ways is offered.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct TaskEnding {
    /// The task, as its row names it.
    pub name: String,
    /// It is in the middle of a turn: ending it asks first. An idle task, and one that has
    /// reported, is ended without a question.
    pub working: bool,
    /// Why it cannot be given a turn to report, in one sentence for the person, where it
    /// cannot: then only Close now is offered. Nothing where it can.
    pub no_report: Option<String>,
    /// The tasks below it that are still at work, by name, deepest first: the person is asked
    /// once whether they are stopped with it or kept.
    pub below: Vec<String>,
    /// It is being stopped already.
    pub stopping: bool,
    /// Its report is settled: it reported, or purlis said in its place that it went without
    /// one. Ending it then tells the chat that asked nothing more.
    pub reported: bool,
    /// The chat that can still merge the request it waits on once it has ended, as its row names
    /// it. Nothing where no chat can, or where it waits on no request.
    pub can_merge: Option<String>,
    /// Whether any chat can still merge that request, or only the person. Nothing where it waits
    /// on no request.
    pub any_can_merge: Option<bool>,
    /// The number of that request (#10654). Absent where it waits on none.
    #[specta(optional, type = Option<u32>)]
    pub request: Option<u64>,
}

/// [`TaskEnding`] for chat `session` of `held`, or why it is not a task that can be ended.
pub(crate) fn task_ending_of(held: &Held, session: u32) -> Result<TaskEnding, String> {
    let from = held
        .chats()
        .handed_from(session)
        .filter(|from| from.mode == purlis_core::dispatchdecision::Mode::Task)
        .ok_or_else(|| NOT_A_TASK.to_owned())?;
    let name = held
        .chats()
        .shown_name(session)
        .ok_or_else(|| "That chat is not open any more.".to_owned())?;
    let open = held
        .chats()
        .open_now()
        .iter()
        .any(|open| open.session == session);
    let board = held.board().glance(session);
    let seen = dispatched::Seen {
        ended: !open || matches!(board.state, State::Done | State::Failed),
        heard: board.state != State::Unknown,
        running: board.state == State::Running,
        waiting: board.state == State::Waiting,
        own_work: board.own_work,
        asking: board.asking,
        measured: dispatched::told_by_a_line(held.chats().harness(session)),
        interrupts: dispatched::interrupted_by_escape(held.chats().harness(session)),
        // An ask of its open in the window is a prompt in front of the person (#1525).
        ask_open: held.asks_open_for(session),
    };
    let keyed = held.tasks().ledger().keyed(session);
    let settled = from.report != purlis_core::reopen::Owed::Due;
    let request = from.report.request();
    let waits = request.is_some();
    let can_merge = waits
        .then(|| held.chats().id_of(session))
        .flatten()
        .and_then(|id| crate::waitends::can_merge(held, &id));
    Ok(TaskEnding {
        request,
        any_can_merge: waits.then_some(can_merge.is_some()),
        can_merge: can_merge.map(|chat| chat.name),
        working: !settled && !seen.ended && (seen.running || seen.asking),
        no_report: dispatched::report_turn(seen, keyed, from.report)
            .err()
            .map(|why| why.say(&name)),
        below: crate::handoff::running_below(held, session),
        stopping: held.stopping().is_stopping(session),
        reported: settled,
        name,
    })
}

/// **Ends task `session` the way the person chose** ([`Way`]), with the tasks at work below
/// it where `below`, or leaving those to finish where not. A chat that is not a task is
/// refused: this is a task's command, and a session is closed by its tab.
fn end_a_task(held: &Arc<Held>, session: u32, way: Way, below: bool) -> Result<(), String> {
    press_where(held, session, below, way, true)
}

/// What ending a task would do: whether it is mid-turn, whether it can be asked for a report
/// and why not where it cannot, and the tasks still at work below it.
// Its plane is a `PlaneId` the registry vouches for. **The window's alone, over Tauri's IPC**
// (`purlis_session_protocol::ui::WINDOW_ONLY`): no link serves it, as none serves `answer_ask`.
// Off the window's thread: for a task that waits on its request it reads dispatch records.
#[tauri::command]
#[specta::specta]
pub async fn task_ending(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    session: u32,
) -> Result<TaskEnding, String> {
    let held = planes.held(&plane)?;
    crate::answer(
        "task_ending",
        "reading what ending a task does",
        move || task_ending_of(&held, session),
    )
    .await
}

/// Ends a task, the way you chose: `report` gives it one short turn to say what it did, where
/// it can be given one, and then ends it; `now` ends its program at once, with no report.
/// With `below`, the tasks still at work below it are ended the same way, deepest first;
/// without, they are left to finish. The chat that asked is told which, in purlis's own
/// words: stopped by the person, with the task's report, or closed by the person.
// Its plane is a `PlaneId` the registry vouches for. **The window's alone, over Tauri's IPC**
// (`purlis_session_protocol::ui::WINDOW_ONLY`): it is left out of the client a link is served,
// because it writes a sentence in the person's name. No hook line reaches it, and no chat's
// own command does. On a blocking thread: ending a program waits for it to go.
#[tauri::command]
#[specta::specta]
pub async fn end_task(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    session: u32,
    way: Way,
    below: bool,
) -> Result<(), String> {
    let held = planes.held(&plane)?;
    tauri::async_runtime::spawn_blocking(move || end_a_task(&held, session, way, below))
        .await
        .map_err(|err| format!("purlis could not end that task: {err}"))?
}

/// What Stop all tasks on a chat would end: its name, and the tasks at work below it, by
/// number, deepest first. The question names how many.
// Its plane is a `PlaneId` the registry vouches for. **The window's alone, over Tauri's IPC**
// (`purlis_session_protocol::ui::WINDOW_ONLY`), as the question before ending a task is.
#[tauri::command]
#[specta::specta]
pub fn all_tasks_ending(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    session: u32,
) -> Result<AllTasksEnding, String> {
    let held = planes.held(&plane)?;
    all_tasks_ending_of(&held, session)
}

/// Stops every task at work below a chat, of those the question named, and keeps the chat
/// running. Each gets one short turn to say what it did where it can be given one, deepest
/// first, and the chat that asked for it is told it was stopped by the person. Answers how
/// many were stopped.
// Its plane is a `PlaneId` the registry vouches for. **The window's alone, over Tauri's IPC**
// (`purlis_session_protocol::ui::WINDOW_ONLY`): it writes a sentence in the person's name to
// the chat that asked, as `end_task` does. On a blocking thread: ending a program waits.
#[tauri::command]
#[specta::specta]
pub async fn stop_all_tasks(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    session: u32,
    tasks: Vec<u32>,
) -> Result<u32, String> {
    let held = planes.held(&plane)?;
    tauri::async_runtime::spawn_blocking(move || stop_all_tasks_of(&held, session, &tasks))
        .await
        .map_err(|err| format!("purlis could not stop those tasks: {err}"))?
}

/// Stops a chat, or a chat and every chat below it. A chat another chat started gets one short
/// turn to write what it did, and the chat that asked is told the operator stopped it.
// Its plane is a `PlaneId` the registry vouches for. Not a doc comment, because the generated
// bindings carry those. **The window's alone, over Tauri's IPC**
// (`purlis_session_protocol::ui::WINDOW_ONLY`): no link serves it and no hook line reaches it.
#[tauri::command]
#[specta::specta]
pub fn stop_chat(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    session: u32,
    below: bool,
) -> Result<(), String> {
    press(&planes.held(&plane)?, session, below, Way::Report)
}

/// Every chat of a plane being stopped, so a window that has just drawn it says so.
#[tauri::command]
#[specta::specta]
pub fn stopping_chats(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
) -> Result<Vec<u32>, String> {
    Ok(planes.held(&plane)?.stopping().now())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A chat another chat started, waiting and asking nothing.
    fn waiting() -> Facts {
        Facts {
            state: State::Waiting,
            asking: false,
            ask_open: false,
            turns: 2,
            shell: false,
            dispatched: true,
            task: false,
            types: true,
            measured: true,
            interrupts: true,
            cancelled: false,
        }
    }

    /// A task, on a harness purlis types into, with no key of the person's in its pane.
    fn a_task(state: State) -> Facts {
        Facts {
            state,
            task: true,
            ..waiting()
        }
    }

    fn running() -> Facts {
        Facts {
            state: State::Running,
            ..waiting()
        }
    }

    /// A chat showing a permission prompt or a question.
    fn showing_a_prompt() -> Facts {
        Facts {
            asking: true,
            ..waiting()
        }
    }

    /// A chat the person started themselves.
    fn the_person_s_own() -> Facts {
        Facts {
            dispatched: false,
            ..waiting()
        }
    }

    /// 1 started 2 and 3; 2 started 4; 4 started 5. 6 is its own, and 7 was started by 6.
    const LINEAGE: [(u32, Option<u32>); 7] = [
        (1, None),
        (2, Some(1)),
        (3, Some(1)),
        (4, Some(2)),
        (5, Some(4)),
        (6, None),
        (7, Some(6)),
    ];

    fn started(chat: u32) -> Option<u32> {
        LINEAGE
            .iter()
            .find(|(one, _)| *one == chat)
            .and_then(|(_, by)| *by)
    }

    fn ended(acts: &[Act]) -> Vec<u32> {
        acts.iter()
            .filter_map(|act| match act {
                Act::End { session, .. } => Some(*session),
                _ => None,
            })
            .collect()
    }

    // ----- which chats a stop takes -----

    #[test]
    fn stop_this_chat_takes_that_chat_and_no_other() {
        assert_eq!(subtree(&LINEAGE, 2, false), [2]);
    }

    #[test]
    fn stop_and_everything_below_takes_exactly_the_subtree_deepest_first() {
        assert_eq!(subtree(&LINEAGE, 2, true), [5, 4, 2]);
        assert_eq!(subtree(&LINEAGE, 1, true), [5, 4, 2, 3, 1]);
        assert_eq!(subtree(&LINEAGE, 5, true), [5], "nothing is below a leaf");
    }

    #[test]
    fn nothing_outside_the_subtree_is_taken() {
        let taken = subtree(&LINEAGE, 2, true);
        for outside in [1, 3, 6, 7] {
            assert!(!taken.contains(&outside), "{outside} is not below 2");
        }
    }

    #[test]
    fn a_lineage_that_loops_lists_each_chat_once() {
        let looped = [(1, Some(3)), (2, Some(1)), (3, Some(2))];
        assert_eq!(subtree(&looped, 1, true), [3, 2, 1]);
    }

    // ----- the last turn, and when its prompt is sent -----

    #[test]
    fn a_waiting_chat_another_chat_started_is_sent_its_last_turn_at_once() {
        assert_eq!(last_turn(&waiting()), LastTurn::Now);
    }

    #[test]
    fn a_chat_mid_turn_is_sent_it_when_the_turn_ends() {
        assert_eq!(last_turn(&running()), LastTurn::AtTurnEnd);
    }

    #[test]
    fn nothing_is_typed_into_a_chat_that_is_showing_a_prompt() {
        assert_eq!(last_turn(&showing_a_prompt()), LastTurn::None);
    }

    #[test]
    fn a_chat_with_nothing_to_write_or_nobody_to_write_to_gets_no_last_turn() {
        assert_eq!(last_turn(&the_person_s_own()), LastTurn::None);
        for state in [State::Unknown, State::Done, State::Failed] {
            assert_eq!(
                last_turn(&Facts { state, ..waiting() }),
                LastTurn::None,
                "{state:?}"
            );
        }
        assert_eq!(
            last_turn(&Facts {
                shell: true,
                ..waiting()
            }),
            LastTurn::None
        );
    }

    #[test]
    fn the_prompt_is_one_paste_then_enter_and_names_the_report_command() {
        let sent = sent_as(false);
        assert!(sent.starts_with("\x1b[200~The person stopped this chat."));
        assert!(sent.ends_with("\x1b[201~\r"));
        // The one report command (#1471), for a handed-off chat as for a task.
        assert!(PROMPT.contains("`purlis dispatch report --outcome blocked \"<summary>\"`"));
        assert!(!PROMPT.contains("handoff report"));
        // A task is told the command a task's report is taken by.
        let to_a_task = sent_as(true);
        assert!(to_a_task.starts_with("\x1b[200~The person stopped this task."));
        assert!(to_a_task.ends_with("\x1b[201~\r"));
        assert!(TASK_PROMPT.contains("`purlis dispatch report --outcome blocked \"<summary>\"`"));
        assert!(!TASK_PROMPT.contains("handoff report"));
    }

    #[test]
    fn the_refusals_are_fixed_words_that_name_no_chat() {
        assert_eq!(
            STARTS_NOTHING,
            "this chat is being stopped; it cannot start a chat"
        );
        assert_eq!(
            NOT_STARTED_AGAIN,
            "This chat is being stopped, so it is not started again."
        );
    }

    // ----- one chat's stop -----

    #[test]
    fn a_chat_the_person_started_is_ended_at_once() {
        let mut stops = Stops::default();

        let acts = stops.press(&[6], Way::Report, started, |_| the_person_s_own());

        assert_eq!(
            acts,
            [Act::End {
                session: 6,
                wrote: false,
                tell: true,
            }]
        );
        assert!(!stops.any());
    }

    #[test]
    fn a_chat_showing_a_prompt_is_ended_as_it_stands() {
        let mut stops = Stops::default();

        let acts = stops.press(&[2], Way::Report, started, |_| showing_a_prompt());

        assert_eq!(ended(&acts), [2]);
        assert!(
            !acts
                .iter()
                .any(|act| matches!(act, Act::Send { .. } | Act::Begun { send: true, .. })),
            "nothing is typed into it: {acts:?}"
        );
    }

    #[test]
    fn a_waiting_chat_is_sent_the_prompt_and_ends_when_that_turn_does() {
        let mut stops = Stops::default();

        let acts = stops.press(&[2], Way::Report, started, |_| waiting());
        assert_eq!(
            acts,
            [Act::Begun {
                session: 2,
                number: 1,
                send: true
            }]
        );
        assert_eq!(stops.now(), [2]);

        // A nudge, or a late report of the turn before: the last turn has not begun.
        assert!(stops.moved(2, |_| waiting()).is_empty());
        // Its last turn is under way.
        assert!(
            stops
                .moved(2, |_| Facts {
                    turns: 3,
                    ..running()
                })
                .is_empty()
        );
        // And has ended.
        let acts = stops.moved(2, |_| Facts {
            turns: 3,
            ..waiting()
        });
        assert_eq!(
            acts,
            [Act::End {
                session: 2,
                wrote: false,
                tell: true,
            }]
        );
        assert!(!stops.any());
    }

    #[test]
    fn a_chat_mid_turn_is_sent_the_prompt_when_its_turn_ends() {
        let mut stops = Stops::default();

        let acts = stops.press(&[2], Way::Report, started, |_| running());
        assert_eq!(
            acts,
            [Act::Begun {
                session: 2,
                number: 1,
                send: false
            }]
        );

        assert!(stops.moved(2, |_| running()).is_empty());
        assert_eq!(stops.moved(2, |_| waiting()), [Act::Send { session: 2 }]);
    }

    #[test]
    fn a_queued_chat_that_shows_a_prompt_is_ended_and_never_typed_into() {
        let mut stops = Stops::default();
        stops.press(&[2], Way::Report, started, |_| running());

        let acts = stops.moved(2, |_| showing_a_prompt());

        assert_eq!(
            acts,
            [Act::End {
                session: 2,
                wrote: false,
                tell: true,
            }]
        );
    }

    #[test]
    fn a_last_turn_that_takes_too_long_ends_the_chat_anyway() {
        let mut stops = Stops::default();
        stops.press(&[2], Way::Report, started, |_| running());

        assert_eq!(ended(&stops.timed_out(2, 1, |_| running())), [2]);
        assert!(stops.timed_out(2, 1, |_| running()).is_empty(), "once");
    }

    #[test]
    fn the_clock_of_an_earlier_stop_does_not_end_a_later_one() {
        let mut stops = Stops::default();
        stops.press(&[2], Way::Report, started, |_| running());
        stops.forget(2, |_| running());
        stops.press(&[2], Way::Report, started, |_| running());

        assert!(stops.timed_out(2, 1, |_| running()).is_empty());
        assert_eq!(ended(&stops.timed_out(2, 2, |_| running())), [2]);
    }

    #[test]
    fn pressing_stop_on_a_chat_already_stopping_ends_it_now() {
        let mut stops = Stops::default();
        stops.press(&[2], Way::Report, started, |_| running());

        let acts = stops.press(&[2], Way::Report, started, |_| running());

        assert_eq!(ended(&acts), [2]);
        assert!(!stops.any());
    }

    #[test]
    fn a_stopping_chat_takes_one_report_in_its_last_turn_and_no_second() {
        let mut stops = Stops::default();
        assert!(!stops.take_last_report(2), "not being stopped");
        stops.press(&[2], Way::Report, started, |_| running());
        assert!(!stops.take_last_report(2), "its prompt has not been sent");
        stops.moved(2, |_| waiting());

        assert!(stops.take_last_report(2), "the one its stop asks for");
        assert!(!stops.take_last_report(2), "tested and taken in one call");

        let acts = stops.moved(2, |_| Facts {
            turns: 3,
            ..waiting()
        });
        assert_eq!(
            acts,
            [Act::End {
                session: 2,
                wrote: true,
                tell: true,
            }]
        );
    }

    #[test]
    fn a_report_that_could_not_be_sent_is_given_back_for_one_more_try() {
        let mut stops = Stops::default();
        stops.press(&[2], Way::Report, started, |_| waiting());
        assert!(stops.take_last_report(2));

        stops.give_back_last_report(2);

        assert!(stops.take_last_report(2));
        assert!(!stops.take_last_report(2));
    }

    // ----- a chat being stopped starts nothing -----

    #[test]
    fn a_chat_being_stopped_and_every_chat_below_it_starts_no_chat() {
        let mut stops = Stops::default();
        assert!(!stops.holds(2, started), "nothing is being stopped");
        // 2 alone, mid-turn: 4 and 5 are below it and not in the stop.
        stops.press(&[2], Way::Report, started, |_| running());

        assert!(stops.holds(2, started), "the chat itself");
        assert!(stops.holds(4, started), "a chat it started");
        assert!(stops.holds(5, started), "and one that chat started");
        for outside in [1, 3, 6, 7] {
            assert!(!stops.holds(outside, started), "{outside} is not under 2");
        }
        // A chat that opens under it after the press is under it too.
        let late = |chat: u32| if chat == 9 { Some(4) } else { started(chat) };
        assert!(stops.holds(9, late));
    }

    #[test]
    fn a_parent_waiting_for_its_children_starts_no_chat_either() {
        let mut stops = Stops::default();
        stops.press(&subtree(&LINEAGE, 2, true), Way::Report, started, |_| {
            waiting()
        });
        assert_eq!(stops.now(), [2, 4, 5], "2 and 4 are held while 5 writes");

        let late = |chat: u32| if chat == 9 { Some(2) } else { started(chat) };

        assert!(stops.holds(9, late), "a child the held parent would open");
    }

    #[test]
    fn a_lineage_that_loops_is_walked_to_an_end() {
        let mut stops = Stops::default();
        stops.press(&[6], Way::Report, |_| None, |_| running());
        let looped = |chat: u32| Some(if chat == 1 { 2 } else { 1 });

        assert!(!stops.holds(1, looped));
    }

    // ----- a chat and everything below it -----

    #[test]
    fn the_subtree_stop_ends_exactly_the_subtree_deepest_first() {
        let mut stops = Stops::default();
        let order = subtree(&LINEAGE, 2, true);

        // Every one of them shows a prompt, so each is ended as it stands.
        let acts = stops.press(&order, Way::Report, started, |_| showing_a_prompt());

        assert_eq!(ended(&acts), [5, 4, 2]);
        assert!(!stops.any());
    }

    #[test]
    fn a_chat_s_own_stop_waits_for_every_chat_below_it_to_end() {
        let mut stops = Stops::default();
        let order = subtree(&LINEAGE, 2, true);

        let acts = stops.press(&order, Way::Report, started, |_| waiting());
        assert_eq!(
            acts,
            [Act::Begun {
                session: 5,
                number: 1,
                send: true
            }],
            "only the deepest begins"
        );
        assert_eq!(stops.now(), [2, 4, 5]);

        // 5's last turn ends: it is ended, and 4's begins.
        let done = |_| Facts {
            turns: 3,
            ..waiting()
        };
        // 4 and 2 have had two turns; only 5 has had its third.
        let facts = |chat: u32| if chat == 5 { done(chat) } else { waiting() };
        let acts = stops.moved(5, facts);
        assert_eq!(
            acts,
            [
                Act::End {
                    session: 5,
                    wrote: false,
                    tell: false,
                },
                Act::Begun {
                    session: 4,
                    number: 2,
                    send: true
                }
            ]
        );
        // 2 does not move while 4 is still writing.
        assert!(stops.moved(2, |_| waiting()).is_empty());

        let facts = |chat: u32| if chat == 4 { done(chat) } else { waiting() };
        let acts = stops.moved(4, facts);
        assert_eq!(ended(&acts), [4]);
        assert!(matches!(
            acts[1],
            Act::Begun {
                session: 2,
                send: true,
                ..
            }
        ));
    }

    #[test]
    fn the_chat_the_person_started_at_the_top_ends_last_and_at_once() {
        let mut stops = Stops::default();
        let order = subtree(&LINEAGE, 6, true);
        let facts = |chat: u32| {
            if chat == 6 {
                the_person_s_own()
            } else {
                showing_a_prompt()
            }
        };

        assert_eq!(
            ended(&stops.press(&order, Way::Report, started, facts)),
            [7, 6]
        );
    }

    #[test]
    fn a_chat_is_not_told_of_a_stop_when_it_is_ending_in_the_same_one() {
        let mut stops = Stops::default();
        let order = subtree(&LINEAGE, 2, true);

        let acts = stops.press(&order, Way::Report, started, |_| showing_a_prompt());

        // 5's asker is 4 and 4's is 2: both are ending. 2's is 1, which is not.
        assert_eq!(
            acts,
            [
                Act::End {
                    session: 5,
                    wrote: false,
                    tell: false,
                },
                Act::End {
                    session: 4,
                    wrote: false,
                    tell: false,
                },
                Act::End {
                    session: 2,
                    wrote: false,
                    tell: true,
                },
            ]
        );
    }

    #[test]
    fn everything_below_pressed_on_a_chat_stopping_alone_gives_the_others_an_ordinary_stop() {
        let mut stops = Stops::default();
        // 2 was stopped alone while mid-turn: its prompt waits for the turn to end.
        stops.press(&[2], Way::Report, started, |_| running());

        let acts = stops.press(&subtree(&LINEAGE, 2, true), Way::Report, started, |_| {
            running()
        });

        assert!(ended(&acts).is_empty(), "nothing is ended early: {acts:?}");
        assert_eq!(
            acts,
            [Act::Begun {
                session: 5,
                number: 2,
                send: false
            }],
            "the deepest begins its own stop, last turn and all"
        );
        assert_eq!(stops.now(), [2, 4, 5]);
        // 2 now waits for the chats below it: its turn ending sends it nothing yet.
        assert!(stops.moved(2, |_| waiting()).is_empty());
        // And the clock of its first stop does not end it while it waits.
        assert!(stops.timed_out(2, 1, |_| running()).is_empty());
    }

    #[test]
    fn a_chat_already_writing_its_last_turn_carries_on_when_the_rest_are_added() {
        let mut stops = Stops::default();
        stops.press(&[2], Way::Report, started, |_| waiting());

        let acts = stops.press(&subtree(&LINEAGE, 2, true), Way::Report, started, |_| {
            waiting()
        });

        assert!(ended(&acts).is_empty());
        assert_eq!(stops.now(), [2, 4, 5]);
        // 2's last turn ends: it ends, told to its asker, while the others write theirs.
        let facts = |chat: u32| {
            if chat == 2 {
                Facts {
                    turns: 3,
                    ..waiting()
                }
            } else {
                waiting()
            }
        };
        assert_eq!(ended(&stops.moved(2, facts)), [2]);
    }

    #[test]
    fn a_second_press_on_the_subtree_ends_all_of_it_now_deepest_first() {
        let mut stops = Stops::default();
        let order = subtree(&LINEAGE, 2, true);
        stops.press(&order, Way::Report, started, |_| waiting());

        let acts = stops.press(&order, Way::Report, started, |_| waiting());

        assert_eq!(ended(&acts), [5, 4, 2]);
        assert!(!stops.any());
    }

    #[test]
    fn a_chat_closed_by_its_tab_frees_the_chat_above_it() {
        let mut stops = Stops::default();
        stops.press(&subtree(&LINEAGE, 4, true), Way::Report, started, |_| {
            waiting()
        });

        let acts = stops.forget(5, |_| waiting());

        assert_eq!(
            acts,
            [Act::Begun {
                session: 4,
                number: 2,
                send: true
            }],
            "5 is not ended twice, and 4 begins"
        );
    }

    #[test]
    fn a_program_that_ends_on_its_own_while_stopping_is_ended_as_a_stop_ends_it() {
        let mut stops = Stops::default();
        stops.press(&[2], Way::Report, started, |_| running());

        assert_eq!(ended(&stops.give_up(2, |_| running())), [2]);
        assert!(stops.give_up(2, |_| running()).is_empty(), "not stopping");
    }

    // ----- the person ends a task: Stop and get its report, or Close now (#1488) -----

    #[test]
    fn a_task_mid_turn_has_its_turn_ended_then_is_asked_and_ends_when_that_turn_does() {
        let mut stops = Stops::default();
        let acts = stops.press(&[2], Way::Report, started, |_| a_task(State::Running));
        // Begun, with nothing sent yet, and its turn ended as the person's Escape would.
        let number = stops.number(2).expect("stopping");
        assert_eq!(
            acts,
            [
                Act::Begun {
                    session: 2,
                    number,
                    send: false
                },
                Act::Interrupt { session: 2, number },
            ]
        );
        // No harness reports an interrupted turn: the board still says running, and nothing
        // is sent until the turn has had its moment to stop.
        assert!(stops.moved(2, |_| a_task(State::Running)).is_empty());
        assert_eq!(
            stops.settled(2, number, |_| a_task(State::Running)),
            [Act::Send { session: 2 }]
        );
        // A second look after the line is sent sends no second line.
        assert!(
            stops
                .settled(2, number, |_| a_task(State::Running))
                .is_empty()
        );
        // The line began a turn (one more than it had had), and that turn has ended.
        let after = |_| Facts {
            turns: 3,
            ..a_task(State::Waiting)
        };
        assert!(stops.take_last_report(2));
        assert_eq!(
            stops.moved(2, after),
            [Act::End {
                session: 2,
                wrote: true,
                tell: true
            }]
        );
        assert!(!stops.any());
    }

    #[test]
    fn a_task_whose_prompt_was_answered_in_the_window_is_asked_for_its_report() {
        // #1525: an answer in the window puts the task back to running, and the board keeps
        // `asking` until the turn ends. That is no prompt in front of the person, so Stop and
        // get its report interrupts the turn and asks, as the window's question said it would.
        let answered = |_| Facts {
            asking: true,
            ..a_task(State::Running)
        };
        let mut stops = Stops::default();
        let acts = stops.press(&[2], Way::Report, started, answered);
        let number = stops.number(2).expect("stopping, not ended as it stands");
        assert_eq!(
            acts,
            [
                Act::Begun {
                    session: 2,
                    number,
                    send: false
                },
                Act::Interrupt { session: 2, number },
            ]
        );
        assert_eq!(
            stops.settled(2, number, answered),
            [Act::Send { session: 2 }],
            "asked for its report, not ended without one"
        );
    }

    #[test]
    fn stop_all_tasks_and_a_stop_at_a_limit_read_the_same_prompt_rule() {
        // #1498 and #1512 press the one stop, with every task below a session (or below the
        // task past its time) deepest first. Each task is judged by its own facts: one with
        // an ask open in the window is ended as it stands and nothing is typed into it, and
        // one whose prompt was answered there is interrupted and asked for its report.
        let ask_open = Facts {
            ask_open: true,
            ..a_task(State::Running)
        };
        let answered = Facts {
            asking: true,
            ..a_task(State::Running)
        };
        let facts = |session| match session {
            2 => answered,
            3 => ask_open,
            _ => waiting(),
        };
        let mut stops = Stops::default();
        let acts = stops.press(&[3, 2], Way::Report, started, facts);
        assert!(
            !acts.iter().any(|act| matches!(
                act,
                Act::Interrupt { session: 3, .. } | Act::Send { session: 3 }
            )),
            "{acts:?}"
        );
        assert!(ended(&acts).contains(&3), "{acts:?}");
        let number = stops.number(2).expect("asked for its report");
        assert!(
            acts.contains(&Act::Interrupt { session: 2, number }),
            "{acts:?}"
        );
        assert_eq!(stops.settled(2, number, facts), [Act::Send { session: 2 }]);
    }

    #[test]
    fn a_task_with_an_ask_open_in_the_window_is_never_interrupted_or_typed_into() {
        // #1525: a permission ask held for the window, with no Notification heard: the board
        // says running and not asking. Nothing is sent into it, by its own stop or by a stop of
        // the chat above it with what is below.
        let ask_open = Facts {
            ask_open: true,
            ..a_task(State::Running)
        };
        let typed_into = |acts: &[Act], task: u32| {
            acts.iter().any(|act| {
                matches!(act, Act::Interrupt { session, .. } | Act::Send { session } if *session == task)
            })
        };

        // Its own stop: ended as it stands.
        let mut stops = Stops::default();
        let acts = stops.press(&[2], Way::Report, started, |_| ask_open);
        assert_eq!(
            acts,
            [Act::End {
                session: 2,
                wrote: false,
                tell: true
            }]
        );

        // Its asker's stop with what is below it, deepest first: the task is ended as it
        // stands, and its asker goes on as it would.
        let mut stops = Stops::default();
        let facts = |session| if session == 2 { ask_open } else { waiting() };
        let acts = stops.press(&[2, 1], Way::Report, started, facts);
        assert!(!typed_into(&acts, 2), "{acts:?}");
        assert!(ended(&acts).contains(&2), "{acts:?}");

        // And one whose ask opens while its interrupted turn settles is not sent its line.
        let mut stops = Stops::default();
        stops.press(&[2], Way::Report, started, |_| a_task(State::Running));
        let number = stops.number(2).unwrap();
        let acts = stops.settled(2, number, |_| ask_open);
        assert_eq!(ended(&acts), [2]);
        assert!(!typed_into(&acts, 2), "{acts:?}");
    }

    #[test]
    fn a_waiting_task_is_asked_at_once_and_one_purlis_may_not_type_into_is_ended_as_it_stands() {
        let mut stops = Stops::default();
        let acts = stops.press(&[2], Way::Report, started, |_| a_task(State::Waiting));
        assert!(
            matches!(acts[..], [Act::Begun { send: true, .. }]),
            "{acts:?}"
        );

        // Each place purlis types nothing: a prompt, the person's keys or a harness it does
        // not type into, and one it has heard nothing from.
        let prompt = Facts {
            asking: true,
            ..a_task(State::Waiting)
        };
        let not_typed_into = |state| Facts {
            types: false,
            ..a_task(state)
        };
        for facts in [
            prompt,
            not_typed_into(State::Waiting),
            not_typed_into(State::Running),
            a_task(State::Unknown),
        ] {
            let mut stops = Stops::default();
            let acts = stops.press(&[2], Way::Report, started, |_| facts);
            assert_eq!(
                acts,
                [Act::End {
                    session: 2,
                    wrote: false,
                    tell: true
                }],
                "{facts:?}"
            );
            assert!(!stops.any(), "never left stopping: {facts:?}");
        }
    }

    #[test]
    fn a_task_that_shows_a_prompt_or_is_typed_in_before_its_line_is_sent_is_never_typed_into() {
        for now in [
            Facts {
                asking: true,
                ..a_task(State::Waiting)
            },
            Facts {
                types: false,
                ..a_task(State::Running)
            },
            a_task(State::Done),
        ] {
            let mut stops = Stops::default();
            stops.press(&[2], Way::Report, started, |_| a_task(State::Running));
            let number = stops.number(2).unwrap();
            let acts = stops.settled(2, number, |_| now);
            assert_eq!(ended(&acts), [2], "{now:?}");
            assert!(
                !acts.iter().any(|act| matches!(act, Act::Send { .. })),
                "{now:?}"
            );
        }
        // And one that comes to show a prompt while its turn settles is ended as it moves.
        let mut stops = Stops::default();
        stops.press(&[2], Way::Report, started, |_| a_task(State::Running));
        let prompt = |_| Facts {
            asking: true,
            ..a_task(State::Waiting)
        };
        assert_eq!(ended(&stops.moved(2, prompt)), [2]);
    }

    #[test]
    fn a_line_that_starts_no_turn_ends_the_stop_and_one_that_did_is_left_to_its_turn() {
        // The bounded wait: the line was swallowed, and no turn began on it.
        let mut stops = Stops::default();
        stops.press(&[2], Way::Report, started, |_| a_task(State::Waiting));
        let number = stops.number(2).unwrap();
        assert_eq!(
            stops.unheard(2, number, |_| a_task(State::Waiting)),
            [Act::End {
                session: 2,
                wrote: false,
                tell: true
            }]
        );
        assert!(!stops.any());

        // A turn did begin: this clock ends nothing, and the last turn's own clock still does.
        let mut stops = Stops::default();
        stops.press(&[2], Way::Report, started, |_| a_task(State::Waiting));
        let number = stops.number(2).unwrap();
        let began = |_| Facts {
            turns: 3,
            ..a_task(State::Running)
        };
        assert!(stops.unheard(2, number, began).is_empty());
        assert!(stops.has(2));
        assert_eq!(ended(&stops.timed_out(2, number, began)), [2]);

        // The clock of an earlier stop of the chat ends no later one.
        let mut stops = Stops::default();
        stops.press(&[2], Way::Report, started, |_| a_task(State::Running));
        let earlier = stops.number(2).unwrap();
        stops.give_up(2, |_| a_task(State::Running));
        // Its close lets go of it, and it is stopped again later.
        stops.forget(2, |_| a_task(State::Done));
        stops.press(&[2], Way::Report, started, |_| a_task(State::Running));
        assert!(
            stops
                .settled(2, earlier, |_| a_task(State::Running))
                .is_empty()
        );
        assert!(
            stops
                .unheard(2, earlier, |_| a_task(State::Running))
                .is_empty()
        );
        assert!(stops.has(2));
    }

    #[test]
    fn a_report_a_task_sends_once_its_stop_is_recorded_is_the_stop_s_at_any_step() {
        // Sent before it was asked, in the turn that was being ended: the stop's report all
        // the same, and it is then sent no line.
        let mut stops = Stops::default();
        stops.press(&[2], Way::Report, started, |_| a_task(State::Running));
        let number = stops.number(2).unwrap();
        assert!(stops.take_last_report(2));
        assert!(!stops.take_last_report(2), "one report, and no second");
        // No line is sent after it: its stop ends when its turn does, or when the moment
        // its ended turn was given has passed.
        let acts = stops.moved(2, |_| a_task(State::Waiting));
        assert_eq!(
            acts,
            [Act::End {
                session: 2,
                wrote: true,
                tell: true
            }]
        );
        assert!(
            stops
                .settled(2, number, |_| a_task(State::Running))
                .is_empty(),
            "ended once"
        );

        // Sent while it waited for the tasks below it: ended when they have, and not asked.
        let mut stops = Stops::default();
        let order = subtree(&LINEAGE, 4, true);
        stops.press(&order, Way::Report, started, |_| a_task(State::Waiting));
        assert!(stops.take_last_report(4), "held, and a task");
        let after = |_| Facts {
            turns: 3,
            ..a_task(State::Waiting)
        };
        let acts = stops.moved(5, after);
        assert_eq!(ended(&acts), [5, 4]);
        assert!(
            !acts
                .iter()
                .any(|act| matches!(act, Act::Begun { session: 4, .. })),
            "{acts:?}"
        );

        // A chat handed its work is as it was: its one report is its last turn's.
        let mut stops = Stops::default();
        stops.press(&[2], Way::Report, started, |_| running());
        assert!(!stops.take_last_report(2));
    }

    #[test]
    fn close_now_ends_a_task_at_once_whatever_it_is_doing_and_everything_below_deepest_first() {
        for facts in [
            a_task(State::Running),
            a_task(State::Waiting),
            a_task(State::Unknown),
            Facts {
                asking: true,
                ..a_task(State::Waiting)
            },
        ] {
            let mut stops = Stops::default();
            let acts = stops.press(&[2], Way::Now, started, |_| facts);
            assert_eq!(
                acts,
                [Act::End {
                    session: 2,
                    wrote: false,
                    tell: true
                }],
                "no turn, no line, no wait: {facts:?}"
            );
            assert!(!stops.any());
        }
        // With what is below it: deepest first, and only the chat it was pressed on is told
        // of, since each chat that asked for the others is ending in the same stop.
        let mut stops = Stops::default();
        let acts = stops.press(&subtree(&LINEAGE, 2, true), Way::Now, started, |_| {
            a_task(State::Running)
        });
        assert_eq!(
            acts,
            [
                Act::End {
                    session: 5,
                    wrote: false,
                    tell: false
                },
                Act::End {
                    session: 4,
                    wrote: false,
                    tell: false
                },
                Act::End {
                    session: 2,
                    wrote: false,
                    tell: true
                },
            ]
        );
        // On a task already being stopped, it ends it without waiting for its turn, and a
        // report it had sent is still the stop's.
        let mut stops = Stops::default();
        stops.press(&[2], Way::Report, started, |_| a_task(State::Waiting));
        assert!(stops.take_last_report(2));
        assert_eq!(
            stops.press(&[2], Way::Now, started, |_| a_task(State::Running)),
            [Act::End {
                session: 2,
                wrote: true,
                tell: true
            }]
        );
    }

    // ----- a chat is in its stop until its end is carried out (review M1) -----

    #[test]
    fn a_chat_whose_end_is_decided_is_still_stopping_until_its_close_lets_go_of_it() {
        let mut stops = Stops::default();
        let order = subtree(&LINEAGE, 2, true);
        let acts = stops.press(&order, Way::Now, started, |_| a_task(State::Running));
        assert_eq!(ended(&acts), [5, 4, 2]);

        // Decided, and not carried out: nothing is being decided any more, and every chat of
        // the stop is still stopping. None starts a chat, and nor does a chat below one.
        assert!(!stops.any());
        for chat in [2, 4, 5] {
            assert!(stops.stopping(chat), "{chat}");
            assert!(stops.holds(chat, started), "{chat}");
        }
        assert!(!stops.holds(3, started), "outside the stop");
        assert_eq!(stops.now(), [2, 4, 5]);
        assert!(!stops.idle());

        // A report one of them still gets in is its stop's, once.
        assert!(stops.take_last_report(4));
        assert!(!stops.take_last_report(4));
        stops.give_back_last_report(4);
        assert!(stops.take_last_report(4));

        // Each close lets go of its own chat and of no other.
        assert!(stops.forget(5, |_| a_task(State::Done)).is_empty());
        assert!(!stops.stopping(5));
        assert!(
            stops.stopping(4) && stops.holds(5, started),
            "5 is still below 4"
        );
        stops.forget(4, |_| a_task(State::Done));
        stops.forget(2, |_| a_task(State::Done));
        assert!(stops.idle());
        assert!(!stops.take_last_report(2));
    }

    #[test]
    fn a_chat_that_is_ending_is_not_pressed_decided_or_ended_a_second_time() {
        let mut stops = Stops::default();
        stops.press(&[2], Way::Now, started, |_| a_task(State::Running));

        // A second press of either way, a clock, a move and a program's end find it ending.
        assert!(
            stops
                .press(&[2], Way::Now, started, |_| a_task(State::Running))
                .is_empty()
        );
        assert!(
            stops
                .press(&[2], Way::Report, started, |_| a_task(State::Running))
                .is_empty()
        );
        assert!(stops.moved(2, |_| a_task(State::Waiting)).is_empty());
        assert!(stops.give_up(2, |_| a_task(State::Done)).is_empty());
        assert!(!stops.has(2) && stops.stopping(2));
        // A chat a handoff opened that is ending takes no report as its last words.
        let mut stops = Stops::default();
        stops.press(&[2], Way::Now, started, |_| running());
        assert!(!stops.take_last_report(2));
    }

    #[test]
    fn a_task_that_reports_while_its_ended_turn_settles_is_ended_when_that_moment_has_passed() {
        // Fold-in 1. No harness reports the end of an interrupted turn, so a task that
        // reported in that moment would wait for a turn end that never comes.
        let mut stops = Stops::default();
        stops.press(&[2], Way::Report, started, |_| a_task(State::Running));
        let number = stops.number(2).unwrap();
        assert!(stops.take_last_report(2));

        assert_eq!(
            stops.settled(2, number, |_| a_task(State::Running)),
            [Act::End {
                session: 2,
                wrote: true,
                tell: true
            }]
        );
        // And the clock of another stop of it ends nothing.
        let mut stops = Stops::default();
        stops.press(&[2], Way::Report, started, |_| a_task(State::Running));
        let number = stops.number(2).unwrap();
        stops.take_last_report(2);
        assert!(
            stops
                .settled(2, number + 1, |_| a_task(State::Running))
                .is_empty()
        );
    }

    // ----- only the person -----
    //
    // `press` is private to this file, so the compiler holds that `stop_chat` and `end_task`
    // are its only callers. **That is the guard.** The test below only shows that no spelling
    // on this list reads as an ask today; it would still pass were an ask added under another
    // spelling, so it is no evidence by itself. What every ask on the socket does to a plane's stops is tested where the asks are
    // answered (`handoff.rs`).

    #[test]
    fn no_line_on_the_hook_socket_reads_as_a_stop() {
        // A chat's asks are the wire's `Ask`, and no spelling of a stop reads as one: the wire
        // has no such ask to read it as. (Whatever asks it gains, none reaches `press`: the
        // test above holds that.)
        use purlis_core::hookwire::Ask;
        for forged in [
            r#"{"stop":{"chat":2}}"#,
            r#"{"stop_chat":{"chat":2,"below":true}}"#,
            r#"{"stop":{"chat":2,"session":3,"below":true}}"#,
            r#"{"stop_chat":{"plane":"/plane","session":3,"below":false}}"#,
            r#""stop""#,
            r#""stop_chat""#,
            // Nor of the two ways the person ends a task (#1488).
            r#"{"end_task":{"chat":2,"way":"now","below":false}}"#,
            r#"{"end_task":{"session":2,"way":"report","below":true}}"#,
            r#"{"task":{"chat":3,"what":{"end":{"of":2,"way":"now"}}}}"#,
            r#"{"task":{"chat":3,"what":{"close_now":{"of":2}}}}"#,
            r#"{"task":{"chat":3,"what":{"stop":{"of":2}}}}"#,
        ] {
            assert!(
                serde_json::from_str::<Ask>(forged).is_err(),
                "{forged} read as an ask"
            );
        }
        // The one ask that names a chat alone still reads, so the check above is of the words.
        assert!(serde_json::from_str::<Ask>(r#"{"ticket":{"chat":2}}"#).is_ok());
    }

    // ----- a chat's cancel of its task, on this engine (#1459) -----

    /// A task its asking chat cancelled, on a harness purlis types into, in `state`.
    fn cancelled(state: State) -> Facts {
        Facts {
            cancelled: true,
            ..a_task(state)
        }
    }

    #[test]
    fn a_task_mid_turn_on_a_harness_that_takes_no_single_escape_is_asked_when_its_turn_ends() {
        // #1981: opencode is typed a line, and ends a turn on a second Escape only. Its turn
        // is never ended for it: the stop's or the cancel's line waits for its end.
        let opencode = |facts: Facts| Facts {
            interrupts: false,
            ..facts
        };
        assert_eq!(
            last_turn(&opencode(a_task(State::Running))),
            LastTurn::AtTurnEnd
        );
        assert_eq!(
            last_turn(&opencode(cancelled(State::Running))),
            LastTurn::AtTurnEnd
        );
        assert_eq!(last_turn(&opencode(a_task(State::Waiting))), LastTurn::Now);
        assert_eq!(
            last_turn(&opencode(cancelled(State::Waiting))),
            LastTurn::Now
        );
    }

    #[test]
    fn a_cancel_s_turn_is_a_task_s_but_for_a_prompt_and_where_purlis_types_nothing() {
        // As a task's stop: asked at once where it waits, its turn ended where it runs.
        assert_eq!(last_turn(&cancelled(State::Waiting)), LastTurn::Now);
        assert_eq!(last_turn(&cancelled(State::Running)), LastTurn::Interrupted);
        assert_eq!(last_turn(&cancelled(State::Done)), LastTurn::None);
        // D-1459-2: a prompt in front of the person is waited for, never ended as it stands.
        let prompt = Facts {
            asking: true,
            ..cancelled(State::Waiting)
        };
        assert_eq!(last_turn(&prompt), LastTurn::AtTurnEnd);
        assert_eq!(
            last_turn(&Facts {
                cancelled: false,
                ..prompt
            }),
            LastTurn::None,
            "the person's stop ends it as it stands"
        );
        // D-1459-3: where purlis types nothing, its turn's end is waited for, bounded.
        let unmeasured = |state| Facts {
            types: false,
            measured: false,
            ..cancelled(state)
        };
        assert_eq!(last_turn(&unmeasured(State::Running)), LastTurn::AtTurnEnd);
        assert_eq!(last_turn(&unmeasured(State::Unknown)), LastTurn::AtTurnEnd);
        assert_eq!(
            last_turn(&unmeasured(State::Waiting)),
            LastTurn::None,
            "its turn has ended: nothing to wait for"
        );
        // The person's keys in its pane: the same wait, on a harness purlis types into.
        let keyed = |state| Facts {
            types: false,
            ..cancelled(state)
        };
        assert_eq!(last_turn(&keyed(State::Waiting)), LastTurn::AtTurnEnd);
        assert_eq!(last_turn(&keyed(State::Running)), LastTurn::AtTurnEnd);
    }

    #[test]
    fn a_cancelled_task_on_a_harness_purlis_types_nothing_into_ends_when_its_turn_does() {
        // D-1459-3: nothing is typed, and its turn's end, or its bound, ends it.
        let unmeasured = |state| Facts {
            types: false,
            measured: false,
            ..cancelled(state)
        };
        let mut stops = Stops::default();
        let acts = stops.press(&[2], Way::Report, started, |_| unmeasured(State::Running));
        assert_eq!(
            acts,
            [Act::Begun {
                session: 2,
                number: 1,
                send: false
            }]
        );
        assert_eq!(stops.moved(2, |_| unmeasured(State::Running)), Vec::new());

        let acts = stops.moved(2, |_| unmeasured(State::Waiting));

        assert_eq!(
            acts,
            [Act::End {
                session: 2,
                wrote: false,
                tell: true
            }]
        );
        // And one whose turn does not end is ended at its bound.
        let mut stops = Stops::default();
        stops.press(&[2], Way::Report, started, |_| unmeasured(State::Running));
        assert_eq!(
            stops.timed_out(2, 1, |_| unmeasured(State::Running)),
            [Act::End {
                session: 2,
                wrote: false,
                tell: true
            }]
        );
    }

    #[test]
    fn a_cancel_s_bound_is_set_again_while_a_prompt_shows_and_moves_on_once_it_is_answered() {
        // D-1459-2.
        let prompt = Facts {
            asking: true,
            ..cancelled(State::Waiting)
        };
        let mut stops = Stops::default();
        stops.press(&[2], Way::Report, started, |_| prompt);
        assert_eq!(stops.moved(2, |_| prompt), Vec::new(), "nothing typed");

        assert_eq!(
            stops.timed_out(2, 1, |_| prompt),
            [Act::Clock {
                session: 2,
                number: 1
            }]
        );
        assert!(stops.has(2), "still in its cancel");

        // Answered and its turn goes on: ended as a cancel ends a turn.
        assert_eq!(
            stops.moved(2, |_| cancelled(State::Running)),
            [Act::Interrupt {
                session: 2,
                number: 1
            }]
        );
        assert_eq!(
            stops.settled(2, 1, |_| cancelled(State::Running)),
            [Act::Send { session: 2 }]
        );
    }

    #[test]
    fn a_turn_the_person_s_answer_lets_go_on_has_a_whole_bound_and_is_not_ended_at_once() {
        // D-1459-2, review: answered moments before the clock runs out, the turn is not
        // ended under them. The clock is set once more after a prompt showed, and then bounds.
        let prompt = Facts {
            asking: true,
            ..cancelled(State::Waiting)
        };
        let mut stops = Stops::default();
        stops.press(&[2], Way::Report, started, |_| prompt);
        assert_eq!(
            stops.moved(2, |_| cancelled(State::Running)),
            [Act::Interrupt {
                session: 2,
                number: 1
            }],
            "answered: its turn is ended as a cancel ends one"
        );

        // The clock set before the answer runs out: set once more, nothing ended.
        let set_again = [Act::Clock {
            session: 2,
            number: 1,
        }];
        assert_eq!(
            stops.timed_out(2, 1, |_| cancelled(State::Running)),
            set_again
        );
        assert!(stops.has(2));
        // And the next one, with no prompt since, ends it.
        assert_eq!(
            stops.timed_out(2, 1, |_| cancelled(State::Running)),
            [Act::End {
                session: 2,
                wrote: false,
                tell: true
            }]
        );

        // A prompt that showed and was answered within one clock counts the same.
        let mut stops = Stops::default();
        stops.press(&[2], Way::Report, started, |_| cancelled(State::Running));
        assert_eq!(stops.moved(2, |_| prompt), Vec::new());
        assert_eq!(
            stops.timed_out(2, 1, |_| cancelled(State::Running)),
            set_again
        );
        // A cancel with no prompt is bounded as a stop is.
        let mut stops = Stops::default();
        stops.press(&[2], Way::Report, started, |_| cancelled(State::Running));
        assert_eq!(
            stops.timed_out(2, 1, |_| cancelled(State::Running)),
            [Act::End {
                session: 2,
                wrote: false,
                tell: true
            }]
        );
    }

    #[test]
    fn an_interrupted_cancelled_task_that_comes_to_show_a_prompt_waits_for_its_answer() {
        // D-1459-2: where the person's stop ends it as it stands, a cancel waits.
        let mut stops = Stops::default();
        stops.press(&[2], Way::Report, started, |_| cancelled(State::Running));
        let prompt = Facts {
            asking: true,
            ..cancelled(State::Waiting)
        };

        assert_eq!(stops.settled(2, 1, |_| prompt), Vec::new());
        assert_eq!(stops.moved(2, |_| prompt), Vec::new());
        assert!(stops.has(2));

        // Its turn ends, the prompt behind it: it is asked.
        assert_eq!(
            stops.moved(2, |_| cancelled(State::Waiting)),
            [Act::Send { session: 2 }]
        );
    }

    #[test]
    fn a_cancel_holds_the_cancelled_task_and_not_the_chats_it_started() {
        // D-1459-4: a cancel takes the task alone.
        let mut stops = Stops::default();
        stops.press(&[2], Way::Report, started, |_| cancelled(State::Running));
        let is_cancelled = |chat: u32| chat == 2;

        assert!(stops.holds_but(2, started, is_cancelled), "the task itself");
        assert!(
            !stops.holds_but(4, started, is_cancelled),
            "a chat it started"
        );
        assert!(!stops.holds_but(5, started, is_cancelled));
        // A stop of the chat above it still holds everything below.
        stops.press(&[1], Way::Report, started, |_| running());
        assert!(stops.holds_but(4, started, is_cancelled));
    }

    #[test]
    fn the_person_s_stop_lets_go_of_a_cancel_and_begins_its_own() {
        // D-T59-j3: what `cancels_give_way` asks of the engine.
        let mut stops = Stops::default();
        stops.press(&[2], Way::Report, started, |_| cancelled(State::Running));

        assert!(stops.let_go_of_a_cancel(2));
        assert!(!stops.stopping(2));
        let acts = stops.press(&[2], Way::Report, started, |_| a_task(State::Running));

        assert_eq!(
            acts,
            [
                Act::Begun {
                    session: 2,
                    number: 2,
                    send: false
                },
                Act::Interrupt {
                    session: 2,
                    number: 2
                }
            ],
            "a stop of its own, under a number of its own"
        );
        // The cancel's clocks name the old number, and end nothing.
        assert_eq!(
            stops.timed_out(2, 1, |_| a_task(State::Running)),
            Vec::new()
        );
    }
}
