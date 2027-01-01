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
//! line ([`purlis_core::stops::PROMPT`], or its `TASK_PROMPT` for a task) asking for a last
//! report to the chat that asked, by `purlis dispatch report` for either (#1471), and it ends when that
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
//! limit (`TASK_AT_A_LIMIT_PROMPT`, `TASK_ABOVE_AT_A_LIMIT_PROMPT` for a task below it), and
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
//!
//! **The project's home carries a stop out, where it can** (#2226, ADR 0134's record of
//! 2026-12-29), so it goes on when this window goes: [`begin`] leaves the press to it, and this
//! window draws what it says ([`the_home_said`]). A chat left to the home is in its stop here as any
//! other is, until the home says that it is over. A cancel, a runner's chat and what the home says it
//! does not take are this window's, as above.
//!
//! [`LAST_TURN`]: purlis_core::stops::LAST_TURN

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use purlis_core::decider::StopsHere;
use purlis_core::dispatched;
use purlis_core::state::State;
use purlis_core::stops::asked::{Asked, Next};
use purlis_core::stops::below_one_of;
use purlis_core::stops::carries::{self, Carries, Clock};
use purlis_core::stops::presses::{Press, Pressed, Whose};
use purlis_core::stops::{Act, Facts, Known, Stops, subtree};
pub use purlis_core::stops::{NOT_STARTED_AGAIN, STARTS_NOTHING, Way, sent_as, sent_at_a_limit};

use crate::planes::{Held, PlaneId, Planes};

/// The event the window is told each step of a stop on.
pub const EVENT: &str = "chat-stop";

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
    /// The session host has not answered for its stop for some time, so it may be running still: it
    /// is drawn as stopping no more, until the host says so. Stopped again, it ends now.
    Unanswered,
}

/// Told each step of every plane's stops.
pub type Teller = Arc<dyn Fn(ChatStop) + Send + Sync + 'static>;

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
    /// What the project's home was asked to stop (#2226). Each chat of it is in `stops` too, as
    /// one left to the home. Never locked with `stops`.
    asked: Mutex<Asked>,
    /// Whether a clock looks at `asked` ([`watches`]).
    watched: Mutex<bool>,
}

impl Stopping {
    fn asked(&self) -> MutexGuard<'_, Asked> {
        self.asked.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn watched(&self) -> MutexGuard<'_, bool> {
        self.watched.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The presses to tell the project's home now ([`Asked::tells`]).
    pub(crate) fn tells_the_home(&self, home: Option<&str>) -> Vec<Press> {
        self.asked().tells(home, Instant::now())
    }

    /// When the project's home is to be asked of its stops next ([`Asked::asks_in`]).
    pub(crate) fn asks_the_home_in(&self) -> Option<Duration> {
        self.asked().asks_in(Instant::now())
    }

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

    /// Every chat drawn as being stopped, by the person or at a limit: not one being cancelled, nor
    /// one the person was told the home has not answered for.
    pub fn now(&self) -> Vec<u32> {
        let now = self.stops().now();
        now.into_iter()
            .filter(|session| !self.is_cancelling(*session))
            .filter(|session| !self.asked().said_unanswered(*session))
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

/// The facts [`purlis_core::stops::last_turn`] decides on, for chat `session` of `held`. A chat that is not open
/// reads as ended, which ends its stop.
fn facts_of(held: &Held, session: u32) -> Facts {
    let open = held
        .chats()
        .open_now()
        .into_iter()
        .find(|open| open.session == session);
    let board = held.board().glance(session);
    let Some(open) = open else {
        return Facts::gone(board.turns);
    };
    Facts::of(Known {
        state: board.state,
        asking: board.asking,
        ask_open: held.asks_open_for(session),
        turns: board.turns,
        shell: open.harness.is_none() && open.profile.is_none(),
        harness: held.chats().harness(session),
        from: open.from.as_ref(),
        keyed: held.tasks().ledger().keyed(session),
        cancelling: held.stopping().is_cancelling(session),
    })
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
        // way to end it without waiting. But where the person was told that its home did not answer,
        // they were told that stopping it again ends it now (#2226).
        let unanswered = held.stopping().asked().said_unanswered(session);
        let way = if a_task && unanswered { Way::Now } else { way };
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
        let acts = begin(held, &order, &started, way, Whose::Person);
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
    let acts = begin(held, order, &started, Way::Report, Whose::Person);
    cancels_stand_down(held, order);
    held.hooks().home().changed();
    held.stopping().pend(acts);
}

/// How long the home has to end a chat the person ends now once it answered, before this window asks the
/// host to end that run itself. The home says the word to the chat that asked, so it is given a moment to.
const ENDED_BEHIND: Duration = Duration::from_millis(100);

/// How long such an end waits for the home's answer.
const ANSWERED_WITHIN: Duration = Duration::from_secs(2);

/// How often what the home was asked is looked at ([`Asked::looks`]).
const LOOKED_AT: Duration = Duration::from_secs(1);

/// **Begins the stop a press asks for of `order`**, deepest first, under the caller's hold of the lock
/// a stop is recorded under: left to the project's home where it can carry out the stop of every
/// chat of it, and this window's where not. Answers what this window is to do itself.
///
/// **A press on chats that are all stopping already ends them now**, whoever stops them.
fn begin(
    held: &Held,
    order: &[u32],
    started: &[(u32, Option<u32>)],
    way: Way,
    whose: Whose,
) -> Vec<Act> {
    let stopping = held.stopping();
    let (at_home, own, fresh) = {
        let stops = stopping.stops();
        let (at_home, own): (Vec<u32>, Vec<u32>) = order
            .iter()
            .copied()
            .partition(|chat| stops.is_at_home(*chat));
        let fresh: Vec<u32> = own
            .iter()
            .copied()
            .filter(|chat| !stops.stopping(*chat))
            .collect();
        (at_home, own, fresh)
    };
    let way = if fresh.is_empty() { Way::Now } else { way };
    if own.len() == fresh.len()
        && (fresh.is_empty() || the_home_can_stop(held, &fresh))
        && let Some(press) = press_of(held, order, way, &whose)
    {
        stopping.stops().leaves_to_the_home(
            &fresh,
            |chat| started_in(started, chat),
            |chat| facts_of(held, chat),
        );
        asks_the_home(held, press);
        return Vec::new();
    }
    // Some are this window's. Those the home is stopping already stay the home's, which is told only
    // where they are to end now.
    let here = if way == Way::Now {
        if let Some(press) = press_of(held, &at_home, way, &whose) {
            asks_the_home(held, press);
        }
        own
    } else {
        order.to_vec()
    };
    stopping.stops().press(
        &here,
        way,
        |chat| started_in(started, chat),
        |chat| facts_of(held, chat),
    )
}

/// Whether the project's home may carry the stop of each of `chats` to its end: it stops chats, or has
/// not said yet whether it does, it runs their programs, and each is one it finishes
/// ([`purlis_core::decider::home_can_stop`]). The home says again of each, and may still leave it to
/// this window.
fn the_home_can_stop(held: &Held, chats: &[u32]) -> bool {
    if !held.hooks().home().may_stop_chats() {
        return false;
    }
    let known = crate::homefacts::every(held);
    chats.iter().all(|chat| {
        let known = known.iter().find(|one| one.chat == *chat);
        known.is_some_and(purlis_core::decider::home_can_stop)
            && held.chats().sessions().program_of(*chat).is_some()
    })
}

/// The press of `chats` as the home is told it; none where there is none, or one runs no program the
/// home could know it by.
fn press_of(held: &Held, chats: &[u32], way: Way, whose: &Whose) -> Option<Press> {
    let named = |chat: &u32| {
        // The run that is stopped already, whatever became of its program since.
        let before = held.stopping().asked().named(*chat).cloned();
        before.or_else(|| {
            Some(Pressed {
                chat: *chat,
                id: held.chats().id_of(*chat),
                program: held.chats().sessions().program_of(*chat)?,
            })
        })
    };
    let chats: Vec<Pressed> = chats.iter().map(named).collect::<Option<_>>()?;
    (!chats.is_empty()).then(|| Press {
        id: purlis_core::dispatchrecord::mint(),
        chats,
        way,
        whose: whose.clone(),
        home: None,
    })
}

/// Has the project's home told `press`, now, and again until it answers. The page draws each chat as
/// stopping from now, so what the person presses next is asked of a chat that is being stopped.
fn asks_the_home(held: &Held, press: Press) {
    for one in &press.chats {
        held.tell_stop(one.chat, StopPhase::Stopping);
    }
    let ends = (press.way == Way::Now).then(|| {
        // A home that left the last press unanswered is not waited for again.
        let silent = {
            let asked = held.stopping().asked();
            let mut chats = press.chats.iter();
            chats.any(|one| asked.said_unanswered(one.chat))
        };
        let waits = if silent {
            Duration::ZERO
        } else {
            ANSWERED_WITHIN
        };
        (press.id.clone(), press.chats.clone(), waits)
    });
    held.stopping().asked().asks(press, Instant::now());
    watches(held);
    held.hooks().home().pressed();
    if let Some((press, chats, waits)) = ends {
        ends_behind(held, press, chats, waits);
    }
}

/// **Ends each run of `chats` itself a moment after `press` is answered, where the home has not**, or
/// once it `waits` no longer for that answer. By the id of its program, so a run that has started since
/// is not ended.
fn ends_behind(held: &Held, press: String, chats: Vec<Pressed>, waits: Duration) {
    let weak = held.weak();
    let spawned = std::thread::Builder::new()
        .name("purlis-chat-stop".into())
        .spawn(move || {
            let by = Instant::now() + waits;
            let unanswered = || {
                let Some(held) = weak.upgrade() else {
                    return false;
                };
                held.stopping().asked().waits_for(&press)
            };
            while Instant::now() < by && unanswered() {
                std::thread::sleep(ENDED_BEHIND / 4);
            }
            std::thread::sleep(ENDED_BEHIND);
            let Some(held) = weak.upgrade() else { return };
            for one in chats {
                if held.stopping().asked().holds(one.chat) {
                    held.chats().sessions().ends_program(&one.program);
                }
            }
        });
    if let Err(why) = spawned {
        tracing::warn!("purlis: the end of a chat is left to its session host ({why})");
    }
}

/// Looks at what the home was asked until nothing is, on a thread of its own: one for a project.
fn watches(held: &Held) {
    if std::mem::replace(&mut *held.stopping().watched(), true) {
        return;
    }
    let weak = held.weak();
    let spawned = std::thread::Builder::new()
        .name("purlis-stops-at-home".into())
        .spawn(move || {
            loop {
                std::thread::sleep(LOOKED_AT);
                let Some(held) = weak.upgrade() else { return };
                let home = held.hooks().home().stands();
                let next = held.stopping().asked().looks(Instant::now(), home);
                carries_on(&held, next, None);
                let mut watched = held.stopping().watched();
                if held.stopping().asked().is_empty() {
                    *watched = false;
                    return;
                }
            }
        });
    if let Err(why) = spawned {
        *held.stopping().watched() = false;
        tracing::warn!("purlis: a stop left to the session host is not looked at ({why})");
    }
}

/// **What the project's home said of the stops it carries out**, as it was told `told`: `said` is none
/// from a home that carries out none. Holds nothing of this window's on the way in.
pub(crate) fn the_home_said(held: &Held, told: &[Press], said: Option<&StopsHere>) {
    let next = held.stopping().asked().answered(told, said, Instant::now());
    carries_on(held, next, said.map(|said| said.home.as_str()));
}

/// Does what each of `next` leaves to this window; `home` is the one that said it.
fn carries_on(held: &Held, next: Vec<Next>, home: Option<&str>) {
    let stopping = held.stopping();
    let mut asks = false;
    for one in next {
        match one {
            Next::Taken { chat } => held.tell_stop(chat, StopPhase::Stopping),
            Next::ToTheWindow { chats, way } => {
                // Recorded under the lock a report is taken under, as a press is.
                let _deciding = held.chats().deciding();
                let chats = given_back(held, chats);
                if way == Way::Report {
                    // The person may have been told that nobody had answered for them.
                    chats
                        .iter()
                        .for_each(|chat| held.tell_stop(*chat, StopPhase::Stopping));
                }
                let started = started_of(held);
                let acts = stopping.stops().takes_back(
                    &chats,
                    way,
                    |chat| started_in(&started, chat),
                    |chat| facts_of(held, chat),
                );
                stopping.pend(acts);
                asks = true;
            }
            Next::GoesOn { chat, left } => {
                let _deciding = held.chats().deciding();
                if given_back(held, vec![chat]).is_empty() {
                    continue;
                }
                let number = stopping.stops().goes_on_here(chat);
                if let (Some(number), Some(held)) = (number, held.weak().upgrade()) {
                    // As above.
                    held.tell_stop(chat, StopPhase::Stopping);
                    look_later(&held, chat, number, left, Clock::LastTurn);
                }
            }
            Next::Over { chat } => {
                let acts = stopping
                    .stops()
                    .over_at_home(chat, |chat| facts_of(held, chat));
                stopping.pend(acts);
                asks = true;
            }
            Next::Refused { chat } => {
                let acts = stopping.stops().forget(chat, |chat| facts_of(held, chat));
                stopping.pend(acts);
                asks = true;
                held.tell_stop(chat, StopPhase::StillWaiting);
            }
            Next::Found(found) => {
                if let Some(home) = home {
                    goes_on_with(held, found, home);
                }
            }
            Next::Unanswered { chat } => held.tell_stop(chat, StopPhase::Unanswered),
        }
    }
    if !asks {
        return;
    }
    // Ending a chat waits for its program: not on the thread that tells the home.
    let weak = held.weak();
    let spawned = std::thread::Builder::new()
        .name("purlis-chat-stop".into())
        .spawn(move || {
            if let Some(held) = weak.upgrade() {
                held.stops_carry_on();
            }
        });
    if let Err(why) = spawned {
        tracing::warn!("purlis: a stop goes on where the next one does ({why})");
    }
}

/// Those of `chats`, which the home was found to leave to this window, that it was not asked to stop
/// again since, and that it has not said since that it is stopping. Under the caller's hold of the lock
/// a stop is recorded under.
fn given_back(held: &Held, chats: Vec<u32>) -> Vec<u32> {
    let asked = held.stopping().asked();
    chats
        .into_iter()
        .filter(|chat| !asked.holds(*chat))
        .collect()
}

/// `home` is stopping `found`, which this window did not ask it to: a stop from before this window
/// held the project. It is drawn, and is over when the home says so. Nothing for a chat that runs
/// another program here, or whose end this window has decided.
///
/// **A stop or a cancel of it that began here gives way**: the home has typed its line, or will, and
/// ends it, so this window does neither.
fn goes_on_with(held: &Held, found: purlis_core::decider::StopUnderWay, home: &str) {
    let chat = found.chat;
    if held.chats().sessions().program_of(chat).as_deref() != Some(found.program.as_str()) {
        return;
    }
    // Under the lock a stop is recorded under, so no press of it begins meanwhile.
    let _deciding = held.chats().deciding();
    // Asked of the home again since it said so: that press says how it stands.
    if held.stopping().asked().holds(chat) {
        return;
    }
    cancels_give_way(held, &[chat]);
    cancels_stand_down(held, &[chat]);
    let started = started_of(held);
    {
        let mut stops = held.stopping().stops();
        // One left to the home still is the home's, though it was about to be this window's: it had
        // not answered for so long, and has now.
        if !stops.is_at_home(chat) && !stops.gives_way_to_the_home(chat) {
            if stops.stopping(chat) {
                return;
            }
            stops.leaves_to_the_home(
                &[chat],
                |chat| started_in(&started, chat),
                |chat| facts_of(held, chat),
            );
        }
    }
    let named = Pressed {
        chat,
        id: held.chats().id_of(chat),
        program: found.program,
    };
    held.stopping()
        .asked()
        .found(named, found.limit, home.to_owned(), Instant::now());
    if let Some(limit) = found.limit {
        held.stopping().limited().insert(chat, limit);
    }
    held.tell_stop(chat, StopPhase::Stopping);
    watches(held);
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

/// The home of `held` has left `chats` unanswered for so long that they are this window's, and before
/// they are, `meanwhile` happens.
#[cfg(test)]
pub(crate) fn given_back_late_in_a_test(held: &Held, chats: Vec<u32>, meanwhile: impl FnOnce()) {
    for chat in &chats {
        held.stopping().asked().leaves(*chat);
    }
    meanwhile();
    let goes_on = |chat: &u32| Next::GoesOn {
        chat: *chat,
        left: Duration::ZERO,
    };
    let mut next: Vec<Next> = chats.iter().map(goes_on).collect();
    next.push(Next::ToTheWindow {
        chats,
        way: Way::Report,
    });
    carries_on(held, next, None);
}

/// The person was told that no home answers for the stop of any chat pressed until now.
#[cfg(test)]
pub(crate) fn said_unanswered_in_a_test(held: &Held) {
    let (now, home) = (Instant::now(), held.hooks().home().stands());
    let later = now + purlis_core::stops::asked::SAID_UNANSWERED_AFTER;
    let mut next = held.stopping().asked().looks(now, home);
    next.extend(held.stopping().asked().looks(later, home));
    carries_on(held, next, None);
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

/// Whether chat `session`'s stop is left to the project's home, for a test.
#[cfg(test)]
pub(crate) fn is_at_home_in_a_test(held: &Held, session: u32) -> bool {
    held.stopping().stops().is_at_home(session)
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
    // What the home said it is stopping, though this window has not drawn that stop yet or does not
    // hold that chat (#2226). Asked before the stops are locked.
    let at_home = stopped_at_home(held);
    let stops = held.stopping().stops();
    if stops.idle() && at_home.is_empty() {
        return false;
    }
    let lineage = lineage_of(held);
    // A cancel takes the task alone: the chats it started are not held to it.
    stops.holds_but(
        chat,
        |one| started_in(&lineage, one),
        |one| held.stopping().is_cancelling(one),
    ) || below_one_of(
        chat,
        |one| at_home.contains(&one),
        |one| started_in(&lineage, one),
    )
}

/// The chats the project's home last said it is stopping, but for one that runs another program here:
/// that run of it is over.
fn stopped_at_home(held: &Held) -> HashSet<u32> {
    let sessions = held.chats().sessions();
    let same = |one: &purlis_core::decider::StopUnderWay| {
        sessions
            .program_of(one.chat)
            .is_none_or(|program| program == one.program)
    };
    let there = held.hooks().home().stopping_there();
    there
        .iter()
        .filter(|one| same(one))
        .map(|one| one.chat)
        .collect()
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
    // One left to the home is the home's to end, which says so, or this window's in a moment.
    if held.stopping().asked().holds(session) {
        held.stopping().asked().ended(session, Instant::now());
        held.hooks().home().changed();
    }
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
    held.stopping().asked().leaves(session);
    let acts = held
        .stopping()
        .stops()
        .forget(session, |chat| facts_of(held, chat));
    held.stopping().pend(acts);
}

/// Carries `acts` out in order, and whatever each one leads to.
fn carry_out(held: &Arc<Held>, acts: Vec<Act>) {
    carries::carry_out(&InTheWindow(held), acts);
}

/// **This window, as what carries a stop out** (`purlis_core::stops::carries`).
struct InTheWindow<'a>(&'a Arc<Held>);

impl Carries for InTheWindow<'_> {
    fn stops(&self) -> MutexGuard<'_, Stops> {
        self.0.stopping().stops()
    }

    fn facts(&self, session: u32) -> Facts {
        facts_of(self.0, session)
    }

    fn begun(&self, session: u32) {
        // A cancel is the asking chat's, and is not drawn as the person's stop.
        if !self.0.stopping().is_cancelling(session) {
            self.0.tell_stop(session, StopPhase::Stopping);
        }
    }

    /// The command it is told is the one its report is taken by.
    fn line(&self, session: u32) -> String {
        let held = self.0;
        let task = self.is_a_task(session);
        // A cancelled task is marked asked: what is written for it, if it sends no report, says
        // it was.
        let cancelled = {
            let mut marks = held.stopping().cancelled();
            marks
                .get_mut(&session)
                .map(|asked| std::mem::replace(asked, true))
        };
        match held.stopping().limit_of(session).filter(|_| task) {
            // A cancel's own line: the chat that asked cancelled it (#1459).
            _ if cancelled.is_some() => {
                format!(
                    "{}\r",
                    crate::curation::bracketed(dispatched::CANCEL_PROMPT)
                )
            }
            Some(reached) => sent_at_a_limit(reached),
            None => sent_as(task),
        }
    }

    fn is_a_task(&self, session: u32) -> bool {
        self.0
            .chats()
            .handed_from(session)
            .is_some_and(|from| from.mode == purlis_core::dispatchdecision::Mode::Task)
    }

    fn types(&self, session: u32, bytes: &[u8]) -> Result<(), String> {
        self.0.type_in_turn(session, bytes)
    }

    /// Said to the ledger as any line purlis types is.
    fn typed_its_line(&self, session: u32) {
        self.0.tasks().ledger().line_typed(session);
    }

    fn later(&self, session: u32, number: u64, after: Duration, clock: Clock) {
        look_later(self.0, session, number, after, clock);
    }

    fn ends(&self, session: u32, wrote: bool, tell: bool) {
        end(self.0, session, wrote, tell);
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
    held.stopping().stops().forget(session, |_| Facts::gone(0));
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

/// Looks at stop `number` of chat `session` again in `after`, as `clock` runs out. On a thread of its
/// own, holding the plane only weakly: a closed project is not kept open by it.
fn look_later(held: &Arc<Held>, session: u32, number: u64, after: Duration, clock: Clock) {
    let weak = Arc::downgrade(held);
    let spawned = std::thread::Builder::new()
        .name("purlis-chat-stop".into())
        .spawn(move || {
            std::thread::sleep(after);
            if let Some(held) = weak.upgrade() {
                carries::ran_out(&InTheWindow(&held), session, number, clock);
            }
        });
    if let Err(why) = spawned {
        // Its stop is then bounded by its other clocks, by its turn's end and by a second press.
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
        let acts = begin(held, &order, &started, Way::Report, Whose::Person);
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
        let acts = begin(
            held,
            &order,
            &started,
            Way::Report,
            Whose::Limit { reached },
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
    /// The session host has not answered for that stop, as the person was told: ending it ends it now
    /// (#2226). Absent where it has, or where it is not being stopped.
    #[specta(optional)]
    pub unanswered: Option<bool>,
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
    let unanswered = held.stopping().asked().said_unanswered(session);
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
        unanswered: unanswered.then_some(true),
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
