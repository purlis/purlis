// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Smart close, as the app runs it (ADR 0064, SI-8): the chat is sent one line asking it to
//! write its session record, and its tab closes when `charter session record` says the record
//! is saved — never on anything the chat printed.
//!
//! **The prompt is sent, and this is the deliberate exception to ADR 0061.** A curation prompt
//! is typed and never sent; this one is the operator's own click on a chat they are looking at,
//! naming one skill of charter's whose only write is the record they asked for. It is ONE write:
//! the prompt as a bracketed paste, then a carriage return ([`sent_as`]).
//!
//! **When it is sent is the board's answer, never the screen's.** A chat that is waiting gets it
//! at once. A chat mid-turn has it queued until the turn's `Stop`, because a prompt typed into a
//! turn lands in whatever the harness is doing. A chat asking the operator something mid-turn
//! — a permission or a question (`Board::asking`) — is refused: the operator answers it first.
//! A chat never prompted, or one that has reported nothing, is offered Close only ([`offer`]).
//!
//! **It ends in one of four ways, and only one of them closes the tab.**
//!
//! - `charter session record` in THAT chat says it saved ([`saved`]): the tab closes through
//!   `Held::close_chat`, as Close does. A record from a chat that is not being smart-closed
//!   closes nothing — a line anyone on the socket could send buys, at most, the close of a tab
//!   the operator already asked to close.
//! - The operator cancels it, from the tab's menu or by typing into the chat
//!   ([`Closing::operator_typed`]): the chat stays open and running.
//! - No record arrives within [`GIVES_UP_AFTER`] of the prompt: the tab goes back to normal and
//!   the window says so. **Smart close never closes a chat without its record.**
//! - The chat's program ends on its own ([`Closing::forget`] from the exit): it is an ended chat
//!   like any other, and the window says its record was not written.
//!
//! A Smart close its harness ran with no pass behind it ([`Heard::Unbacked`]) closes nothing,
//! and is never a silent miss either way: its record raises Close tab, and where no record
//! comes within [`GIVES_UP_AFTER`] the window says so, as it does for a close it started
//! ([`Closing::no_record_due`], #1361).
//!
//! The window learns each step over [`EVENT`]; the app holds the truth, so a window that reloads
//! still has its tab closed when the record lands.
//!
//! **The smart-close pass** (#1332). A smart close under way IS the chat's pass: the app holds
//! one per chat, and only a person's act issues it, the tab's Smart close ([`begin`]) or the
//! person typing `/purlis-smart-close` into a waiting chat ([`typed`]). It is bound to that chat and
//! that close, and it ends with the close: when the tab closes, when the operator cancels, when
//! no record comes in time, or when the chat's program ends. A chat cannot issue one to itself:
//! the typed command is read from the person's own keys in that chat's pane — the line they
//! typed since their last Enter, exactly `/purlis-smart-close` or `/purlis:smart-close`, submitted
//! while the chat waited for them ([`line`], #1361). Nothing inside the chat can type into its
//! pane. The `UserPromptSubmit` report that follows only confirms the harness heard that
//! command: its bit can withhold a pass, never issue one, because anything inside the chat can
//! send a report, first or instead.
//!
//! **The record is a brokered write** (ADR 0067 §2): `purlis session record` and the MCP
//! server's `session_record` hand it to the app over the chat's hook socket, and the app
//! writes it ([`record`]) whether or not the chat holds a pass. Under a pass, the tab closes
//! when that turn ends: never while the chat's own call is still waiting for the answer.
//! **Each chat is held to a cap on the records it asks for** ([`purlis_core::brokered::Records`])
//! and on the Notices its Smart closes with no pass raise ([`NOTICES_A_WHILE`]): a chat that
//! asks in a loop is told why, and the window is not flooded.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use purlis_core::active::Place;
use purlis_core::dispatched::InPrompt;
use purlis_core::hookwire::{Answer, Report, SessionSaved};
use purlis_core::promptline as line;
use purlis_core::reopen::Reopened;
use purlis_core::state::State;

use crate::planes::{Held, PlaneId, Planes};

pub use purlis_core::promptline::{ChatIs, Unsure};

/// What the chat is sent: one line naming charter's `purlis-smart-close` skill in words, never a
/// `/slash` command, so every harness that reaches charter's skills can act on it (ADR 0063).
pub const PROMPT: &str =
    "Use the purlis-smart-close skill to write this session's record and close the chat.";

/// How long after the prompt is sent a record may take before the tab goes back to normal. The
/// core's, because a chat's `Stop` passes on a saved-record line only while this has not
/// passed (`sessionrecord::relay`, #517): one wait, one number.
pub const GIVES_UP_AFTER: Duration = purlis_core::sessionrecord::relay::PASSED_ON_WITHIN;

/// The event the window is told each step of a smart close on.
pub const EVENT: &str = "smart-close";

/// Whether Smart close is offered on a chat, and the answer the close dialog starts on.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct SmartCloseOffer {
    pub available: bool,
    /// Why it is not, in a sentence, where it is not.
    pub why: Option<String>,
    /// Whether **Close** is the dialog's default: the chat has had at most one turn, where there
    /// is little to record. A chat put back with its conversation has had more than this app
    /// saw, so it never is.
    pub close_first: bool,
}

/// Where a smart close stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// Waiting for the chat's turn to end before the prompt is sent.
    Queued,
    /// The prompt was sent; waiting for the record.
    Sent,
    /// The record is saved and the chat was closed.
    Closed,
    /// The operator cancelled it; the chat is open and running.
    Cancelled,
    /// No record arrived in time; the chat was left open.
    NoRecord,
    /// The chat's program ended before it wrote a record.
    Ended,
    /// The prompt, queued for the chat's turn to end, could not be written to it then; the chat
    /// was left open.
    NotSent,
    /// The chat finished a Smart close and saved its record with no pass: its harness said
    /// `/purlis-smart-close`, and no typed one of the person's was behind it. The tab stayed open, and
    /// the window offers Close tab, a plain close that grants nothing (D-1361-7).
    KeptOpen,
}

/// One step of one chat's smart close, as the window is told it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct SmartClosing {
    pub plane: PlaneId,
    pub session: u32,
    pub phase: Phase,
    /// On [`Phase::Closed`] and [`Phase::KeptOpen`], the record it saved, for the window's
    /// "Session saved" notice and its **Open record** — where the line named one of this
    /// plane's records.
    pub record: Option<SavedRecord>,
}

/// The record a smart close ended on, as its view tab opens it (SI-8d).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct SavedRecord {
    /// Plane-relative, as `session_record` reads it.
    pub path: String,
    pub title: String,
}

/// Told each step of every plane's smart closes.
pub type Teller = Arc<dyn Fn(SmartClosing) + Send + Sync + 'static>;

/// What decides whether a chat is offered Smart close — the app's facts about it, read in one
/// place ([`facts_of`]) so the dialog's answer and the command's refusal are one answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Facts {
    pub state: State,
    /// A permission or a question is open mid-turn (`Board::asking`).
    pub asking: bool,
    /// Prompts that started a turn, as this app heard them.
    pub turns: u32,
    /// Put back with its conversation, so it has history this app did not see.
    pub resumed: bool,
    /// A shell tab: no harness, no profile (SI-5).
    pub shell: bool,
}

/// Whether Smart close is offered on a chat with these facts, and if not, why.
pub fn offer(facts: &Facts) -> SmartCloseOffer {
    let close_first = facts.turns <= 1 && !facts.resumed;
    let why = if facts.shell {
        Some("A shell runs no harness, so there is no chat to write a session record.")
    } else if matches!(facts.state, State::Done | State::Failed) {
        Some("This chat's program has ended, so nothing is left to write a session record.")
    } else if facts.state == State::Unknown {
        Some(
            "purlis has heard nothing from this chat's harness, so it cannot tell when to ask \
             it for a session record.",
        )
    } else if facts.turns == 0 && !facts.resumed {
        Some("This chat was never prompted, so it has nothing to record.")
    } else if facts.asking {
        Some("This chat is asking you something. Answer it first, then smart close it.")
    } else {
        None
    };
    SmartCloseOffer {
        available: why.is_none(),
        why: why.map(str::to_owned),
        close_first,
    }
}

/// The bytes the prompt is sent as: one bracketed paste, then Enter, in one write.
pub fn sent_as() -> String {
    format!("{}\r", crate::curation::bracketed(PROMPT))
}

/// Whether `bytes`, sent from a chat's pane, is the operator typing — which cancels a smart
/// close. The terminal's own answers are not ([`crate::curation::only_the_terminal_answering`]),
/// and nor is the mouse: a wheel over a harness that tracks it sends reports, and scrolling
/// back to read what the chat is doing is not taking the chat back.
///
/// **Only whole reports are not typing**: one cut short, one with a key beside it and anything not
/// recognised is. What the prompt is known to hold goes by it too (#10601).
pub fn typed_by_the_operator(bytes: &[u8]) -> bool {
    !crate::curation::only_the_terminal_answering(bytes) && !only_the_mouse(bytes)
}

/// Whether `bytes` is nothing but mouse reports: SGR (`CSI < b ; x ; y M` or `m`) or the legacy
/// X10 form (`CSI M` and three bytes).
fn only_the_mouse(bytes: &[u8]) -> bool {
    let mut rest = bytes;
    if rest.is_empty() {
        return false;
    }
    while !rest.is_empty() {
        if let Some(body) = rest.strip_prefix(b"\x1b[<") {
            let params = body
                .iter()
                .take_while(|b| b.is_ascii_digit() || **b == b';')
                .count();
            match body.get(params) {
                Some(b'M' | b'm') if params > 0 => rest = &body[params + 1..],
                _ => return false,
            }
        } else if let Some(body) = rest.strip_prefix(b"\x1b[M") {
            if body.len() < 3 {
                return false;
            }
            rest = &body[3..];
        } else {
            return false;
        }
    }
    true
}

/// The smart closes under way in one plane, by chat.
///
/// **One lock for deciding and for sending.** The prompt is written under it, and the operator's
/// input takes it to cancel, so their keys either cancel before the prompt is written or land
/// after it — never inside it.
#[derive(Debug)]
pub struct Closing {
    chats: Mutex<HashMap<u32, Entry>>,
    /// The chats whose pane the person submitted `/purlis-smart-close` in while the chat waited for
    /// them, and when ([`Closing::person_typed`]).
    submitted: Mutex<HashMap<u32, std::time::Instant>>,
    /// The line the person has typed into each chat's pane since their last Enter, from the
    /// chat's start ([`Closing::starts_empty`]) until it closes or its program ends. **None for a
    /// chat not followed from its start**, as one a relaunched window reattached to is until a
    /// key goes there: what its prompt holds is not known.
    lines: Mutex<HashMap<u32, line::Followed>>,
    /// How many times the person's keys were followed into each chat's prompt and have not reached
    /// its program yet ([`Closing::keys_set_off`]). Taken before `lines`, never while it is held.
    under_way: Mutex<HashMap<u32, usize>>,
    /// The chats whose last prompt their harness reported as `/purlis-smart-close` with no typed
    /// `/purlis-smart-close` of the person's behind it, and when: a record such a chat writes leaves
    /// its tab open, and the window offers Close tab ([`Phase::KeptOpen`], D-1361-7); no record
    /// in time, and the window says that instead ([`Closing::no_record_due`]).
    unbacked: Mutex<Unbacked>,
    /// The session records each chat has asked for (#1361).
    records: purlis_core::brokered::Records,
    /// The Notices each chat's Smart closes with no pass have raised (#1361).
    notices: purlis_core::brokered::Rate,
    /// Each smart close's number, so a timer set for one that was cancelled and begun again
    /// cannot give up on the new one.
    dealt: AtomicU64,
    gives_up_after: Mutex<Duration>,
    /// How long a chat is at rest, with nothing sent, before the lines no turn took are let go of
    /// ([`line::Followed::lapse`]).
    lines_lapse_after: Mutex<Duration>,
}

/// Why a chat's prompt is not taken to be empty ([`Closing::prompt_is_empty`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotEmpty {
    /// What it holds, and why that is not known where it is not.
    Holds(InPrompt, Unsure),
    /// Keys of the person's are on their way to it.
    BeingTypedIn,
    /// It was never asked: what was sent to the chat before was still being taken.
    NotAsked,
}

/// The `/purlis-smart-close`s with no pass behind them, by chat, and the chats a no-record watch is
/// running for: at most one each, however often the chat reports.
#[derive(Debug, Default)]
struct Unbacked {
    heard: HashMap<u32, Instant>,
    watched: HashSet<u32>,
}

/// Where a `/purlis-smart-close` with no pass behind it stands, when its watch wakes
/// ([`Closing::no_record_due`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Due {
    /// Its record came, a later prompt took its place, or the chat went: nothing to say.
    Gone,
    /// Not yet: look again then.
    Later(Instant),
    /// No record came in time: the window is told.
    Now,
}

/// How many Notices a chat's Smart closes with no pass may raise within [`NOTICES_WITHIN`]:
/// Close tab on a record, or no record in time. Past it they are written to the log only.
pub const NOTICES_A_WHILE: usize = 3;

/// The while [`NOTICES_A_WHILE`] is counted over.
pub const NOTICES_WITHIN: Duration = Duration::from_secs(10 * 60);

#[derive(Debug, Clone)]
struct Entry {
    sent: bool,
    number: u64,
    /// The record the app wrote for it under this pass, plane-relative and with its title:
    /// the tab closes when the turn that wrote it ends.
    recorded: Option<SavedRecord>,
}

/// How long after the person submits `/purlis-smart-close` in a chat's pane the `UserPromptSubmit`
/// it caused may arrive and still be taken as theirs ([`Closing::heard_prompt`]). A hook fires
/// within milliseconds of the prompt; this is room for a loaded machine and nothing like the
/// time it would take something to wait for the person's next `/purlis-smart-close`.
pub const A_TYPED_SMART_CLOSE_IS_HEARD_WITHIN: Duration = Duration::from_secs(5);

impl Default for Closing {
    fn default() -> Self {
        Self {
            chats: Mutex::new(HashMap::new()),
            submitted: Mutex::new(HashMap::new()),
            lines: Mutex::new(HashMap::new()),
            unbacked: Mutex::new(Unbacked::default()),
            records: purlis_core::brokered::Records::default(),
            notices: purlis_core::brokered::Rate::new(NOTICES_A_WHILE, NOTICES_WITHIN),
            dealt: AtomicU64::new(0),
            gives_up_after: Mutex::new(GIVES_UP_AFTER),
            lines_lapse_after: Mutex::new(purlis_core::dispatched::A_LINE_IS_TAKEN_WITHIN),
            under_way: Mutex::default(),
        }
    }
}

/// Logs that what chat `session`'s prompt holds is not known, for `cause`: its name, and nothing of
/// what was typed.
fn no_longer_known_for(session: u32, cause: Unsure) {
    tracing::info!(
        "purlis: what chat {session}'s prompt holds is no longer known: {}",
        cause.said()
    );
}

/// Chat `session`'s line in `lines`: one followed from now where none was from its start.
fn line_of(lines: &mut HashMap<u32, line::Followed>, session: u32) -> &mut line::Followed {
    lines
        .entry(session)
        .or_insert_with(line::Followed::from_now)
}

impl Closing {
    fn chats(&self) -> MutexGuard<'_, HashMap<u32, Entry>> {
        self.chats.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Where chat `session`'s smart close stands, or none when it is not being smart-closed.
    /// Only a test asks one chat; the window asks for every chat at once ([`Closing::now`]).
    #[cfg(test)]
    pub fn phase(&self, session: u32) -> Option<Phase> {
        self.chats().get(&session).map(|entry| {
            if entry.sent {
                Phase::Sent
            } else {
                Phase::Queued
            }
        })
    }

    /// Whether chat `session`'s smart-close prompt has reached it: its tab closes on the record it
    /// writes.
    pub(crate) fn waits_on_a_record(&self, session: u32) -> bool {
        self.chats().get(&session).is_some_and(|entry| entry.sent)
    }

    /// Every chat being smart-closed, and where each stands.
    pub fn now(&self) -> Vec<(u32, Phase)> {
        let mut now: Vec<(u32, Phase)> = self
            .chats()
            .iter()
            .map(|(session, entry)| {
                (
                    *session,
                    if entry.sent {
                        Phase::Sent
                    } else {
                        Phase::Queued
                    },
                )
            })
            .collect();
        now.sort_unstable_by_key(|(session, _)| *session);
        now
    }

    /// Lets go of everything of chat `session`, which has closed. Answers whether it was being
    /// smart-closed.
    pub fn forget(&self, session: u32) -> bool {
        self.lines().remove(&session);
        self.let_go(session)
    }

    /// Lets go of chat `session`'s smart close without closing anything, and answers whether it
    /// was being smart-closed. **What its prompt holds is kept**: the chat may live on, and the
    /// person's words are still there.
    fn let_go(&self, session: u32) -> bool {
        self.submitted().remove(&session);
        self.unbacked().heard.remove(&session);
        self.records.forget(session);
        self.notices.forget(session);
        self.chats().remove(&session).is_some()
    }

    /// Lets go of chat `session`'s smart close because its program ended: none when it was
    /// not being smart-closed, else the record the app wrote for it under its pass, if any.
    pub fn ended(&self, session: u32) -> Option<Option<SavedRecord>> {
        self.submitted().remove(&session);
        self.lines().remove(&session);
        self.unbacked().heard.remove(&session);
        self.chats().remove(&session).map(|entry| entry.recorded)
    }

    /// Whether chat `session` holds a smart-close pass: a person started its smart close.
    #[cfg(test)]
    pub fn holds_pass(&self, session: u32) -> bool {
        self.chats().contains_key(&session)
    }

    fn submitted(&self) -> MutexGuard<'_, HashMap<u32, std::time::Instant>> {
        self.submitted
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn lines(&self) -> MutexGuard<'_, HashMap<u32, line::Followed>> {
        self.lines.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Chat `session`'s program is about to start: its prompt is empty, and its keys are followed
    /// from here.
    pub fn starts_empty(&self, session: u32) {
        self.lines().insert(session, line::Followed::default());
    }

    /// A turn of chat `session`'s own began at `at`, never a helper's: it takes one line sent
    /// before it ([`line::Followed::own_turn_began`]).
    pub fn own_turn_began(&self, session: u32, at: Instant) {
        if let Some(line) = self.lines().get_mut(&session) {
            line.own_turn_began();
            line.moved(at);
        }
    }

    /// What is heard next of chat `session` as its prompt is one the app made up (#8904).
    pub fn next_prompt_is_made_up(&self, session: u32) {
        if let Some(line) = self.lines().get_mut(&session) {
            line.next_prompt_is_made_up();
        }
    }

    /// Chat `session`'s own run began a tool at `at` ([`line::Followed::own_tool_began`]).
    pub fn own_tool_began(&self, session: u32, at: Instant) {
        if let Some(line) = self.lines().get_mut(&session) {
            line.own_tool_began();
            line.moved(at);
        }
    }

    /// A turn of chat `session`'s own ended with work of its own out, which may wake it
    /// ([`line::Followed::work_is_out`]).
    pub fn work_is_out(&self, session: u32) {
        if let Some(line) = self.lines().get_mut(&session) {
            line.work_is_out();
        }
    }

    /// The end heard next of chat `session` is another of a turn that went on past one
    /// ([`line::Followed::next_end_is_another`]).
    pub fn next_end_is_another(&self, session: u32) {
        if let Some(line) = self.lines().get_mut(&session) {
            line.next_end_is_another();
        }
    }

    /// Chat `session`'s harness never says that it sits idle ([`line::Followed::never_says_idle`]).
    pub fn never_says_idle(&self, session: u32) {
        self.change(session, line::Followed::never_says_idle);
    }

    /// Chat `session`'s harness said at `at` that it sits idle ([`line::Followed::sits_idle`]).
    pub fn sits_idle(&self, session: u32, at: Instant) {
        let within = self.lines_lapse_after();
        if let Some(line) = self.lines().get_mut(&session) {
            line.sits_idle(at, within);
        }
    }

    /// A prompt of chat `session`'s own was heard late, at `at`
    /// ([`line::Followed::prompt_heard_late`]).
    pub fn prompt_heard_late(&self, session: u32, at: Instant) {
        if let Some(line) = self.lines().get_mut(&session) {
            line.prompt_heard_late();
            line.moved(at);
        }
    }

    /// A turn of chat `session`'s own ended at `at`: a line sent during it may begin the next.
    pub fn own_turn_ended(&self, session: u32, at: Instant) {
        let not_taken = self.lines().get_mut(&session).and_then(|line| {
            line.moved(at);
            line.own_turn_ended()
        });
        if let Some(cause) = not_taken {
            no_longer_known_for(session, cause);
        }
    }

    /// Makes `change` to chat `session`'s line, answering what it answers. **Logged once where what
    /// its prompt holds stops being known, or another cause takes the place of the one before**,
    /// by the cause's name alone ([`Unsure`]), and after the lines are let go of.
    fn change<T>(&self, session: u32, change: impl FnOnce(&mut line::Followed) -> T) -> T {
        let (answer, lost) = {
            let mut lines = self.lines();
            let line = line_of(&mut lines, session);
            let before = line.lost();
            let answer = change(line);
            (answer, line.lost().filter(|now| before != Some(*now)))
        };
        if let Some(cause) = lost {
            no_longer_known_for(session, cause);
        }
        answer
    }

    /// purlis types a line of its own into chat `session` at `at`, which begins a turn. Answers what
    /// [`Self::purlis_did_not_send`] is told.
    pub fn purlis_sent(&self, session: u32, at: Instant) -> bool {
        self.change(session, |line| {
            let made_it_unknown = line.purlis_sends();
            line.moved(at);
            made_it_unknown
        })
    }

    /// The line [`Self::purlis_sent`] told of was not typed into chat `session` after all, for
    /// certain ([`line::Followed::purlis_did_not_send`]).
    pub fn purlis_did_not_send(&self, session: u32, made_it_unknown: bool) {
        self.change(session, |line| line.purlis_did_not_send(made_it_unknown));
    }

    /// purlis stops chat `session`'s turn with a key ([`line::Followed::interrupted`]).
    pub fn interrupted(&self, session: u32) {
        self.change(session, line::Followed::interrupted);
    }

    /// purlis types text into chat `session`'s prompt that the person is to send.
    pub fn put_in_prompt(&self, session: u32) {
        line_of(&mut self.lines(), session).put_there();
    }

    /// The person's `bytes`, kept while chat `session` could not take them, are typed into it at
    /// `at`, as its wake is heard ([`line::Followed::handed`]).
    pub fn handed_what_was_typed(&self, session: u32, bytes: &[u8], at: Instant) {
        self.change(session, |line| {
            line.handed(bytes);
            line.moved(at);
        });
    }

    /// Keys followed into chat `session`'s prompt never reached it: what it holds is not known
    /// until the person sends a line.
    pub fn no_longer_known(&self, session: u32) {
        self.change(session, line::Followed::no_longer_known);
    }

    fn under_way(&self) -> MutexGuard<'_, HashMap<u32, usize>> {
        self.under_way
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Keys of the person's are about to be followed into chat `session`'s prompt, and sent to its
    /// program after. Said before they are followed, and [`Self::keys_arrived`] once they are there
    /// or never will be.
    pub fn keys_set_off(&self, session: u32) {
        *self.under_way().entry(session).or_default() += 1;
    }

    /// What [`Self::keys_set_off`] said of chat `session` is over: its keys `reached` the prompt,
    /// or what it holds is not known.
    pub fn keys_arrived(&self, session: u32, reached: bool) {
        if !reached {
            self.no_longer_known(session);
        }
        let mut under_way = self.under_way();
        if let Some(count) = under_way.get_mut(&session) {
            *count -= 1;
            if *count == 0 {
                under_way.remove(&session);
            }
        }
    }

    /// How many times the person's keys are on their way to chat `session`'s prompt.
    #[cfg(test)]
    pub fn keys_under_way(&self, session: u32) -> usize {
        self.under_way().get(&session).copied().unwrap_or_default()
    }

    /// **Whether chat `session`'s prompt is empty now**, asked by who holds the chat's lane: known
    /// to be, with no key of the person's followed that is not there yet. A key followed after this
    /// waits in the lane behind who asked.
    pub fn prompt_is_empty(&self, session: u32) -> Result<(), NotEmpty> {
        let under_way = self.under_way();
        match self.left_in_prompt_and_why(session) {
            (InPrompt::Nothing, _) if under_way.contains_key(&session) => {
                Err(NotEmpty::BeingTypedIn)
            }
            (InPrompt::Nothing, _) => Ok(()),
            (left, cause) => Err(NotEmpty::Holds(left, cause)),
        }
    }

    /// **Whether the session host is asked what chat `session`'s prompt holds**, which this window
    /// does not know (#10601): only where it did not follow the chat's keys from its start, and none
    /// of the person's is on its way there. Words it knows of are there, whatever the host says.
    pub fn the_host_may_know(&self, session: u32) -> bool {
        if self.under_way().contains_key(&session) {
            return false;
        }
        self.lines().get(&session).is_none_or(|line| {
            !line.followed_from_its_start()
                && matches!(line.left(), InPrompt::NotSeen | InPrompt::NotKnown)
        })
    }

    fn unbacked(&self) -> MutexGuard<'_, Unbacked> {
        self.unbacked.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Counts one session record chat `session` asked for at `now`, or says why it is refused
    /// ([`purlis_core::brokered::Records`]).
    pub fn record_asked(&self, session: u32, now: Instant) -> Result<(), String> {
        self.records.allow(session, now)
    }

    /// Whether a Notice of chat `session`'s Smart close with no pass may be raised at `now`:
    /// counted where it may ([`NOTICES_A_WHILE`]).
    pub fn may_tell(&self, session: u32, now: Instant) -> bool {
        self.notices.allow(session, now).is_ok()
    }

    /// Whether a watch for chat `session`'s `/purlis-smart-close` with no pass must start: none is
    /// running for it. Marked as running when it must.
    fn watch(&self, session: u32) -> bool {
        self.unbacked().watched.insert(session)
    }

    /// Where chat `session`'s `/purlis-smart-close` with no pass stands at `now`, when a record may
    /// take `after`. [`Due::Now`] and [`Due::Gone`] each end its watch; [`Due::Now`] also takes
    /// it, so the window is told once.
    pub fn no_record_due(&self, session: u32, now: Instant, after: Duration) -> Due {
        let mut unbacked = self.unbacked();
        let Some(heard) = unbacked.heard.get(&session).copied() else {
            unbacked.watched.remove(&session);
            return Due::Gone;
        };
        let due = heard + after;
        if now < due {
            return Due::Later(due);
        }
        unbacked.heard.remove(&session);
        unbacked.watched.remove(&session);
        Due::Now
    }

    /// Chat `session`'s harness reported a `UserPromptSubmit` at `now`, which it says was
    /// `/purlis-smart-close` or not (`smart_close`). Answers what that comes to:
    ///
    /// - [`Heard::Pass`]: the person submitted `/purlis-smart-close` in its pane moments before, and
    ///   the harness says that is what it ran. Both, always: the keys are the key, and the
    ///   report can only withhold.
    /// - [`Heard::Unbacked`]: the report says `/purlis-smart-close` and no typed one is behind it —
    ///   a way in the keys cannot follow, or something in the chat. Remembered, so the record
    ///   it writes raises Close tab in the window and never closes anything itself.
    /// - [`Heard::Nothing`]: any other prompt, which also takes the person's `/purlis-smart-close` if
    ///   there was one, so it stands behind one prompt and no more.
    pub fn heard_prompt(&self, session: u32, smart_close: bool, now: std::time::Instant) -> Heard {
        let person = self.took_submission(session, now);
        let heard = match (smart_close, person) {
            (true, true) => Heard::Pass,
            (true, false) => Heard::Unbacked,
            (false, _) => Heard::Nothing,
        };
        if heard == Heard::Unbacked {
            self.unbacked().heard.insert(session, now);
        } else {
            self.unbacked().heard.remove(&session);
        }
        heard
    }

    /// Takes whether chat `session`'s last prompt was a `/purlis-smart-close` its harness reported
    /// with no typed one behind it ([`Heard::Unbacked`]).
    fn took_unbacked(&self, session: u32) -> bool {
        self.unbacked().heard.remove(&session).is_some()
    }

    /// The person sent chat `session` `bytes` at `at`. Followed into the line they are typing
    /// ([`line::Line`]); an Enter in them that submits exactly `/purlis-smart-close`, while the chat
    /// is at rest (`chat_is`), is the person submitting it — what a smart-close pass is issued on
    /// (#1361). The terminal's own answers and the mouse are not the person typing, and are not
    /// followed. **Nor is a digit that picks an option of the prompt its harness shows**: it goes
    /// to that prompt, which takes it with no Enter.
    ///
    /// The line sent and what it leaves in the prompt change in one step, under one lock, so
    /// [`Self::left_in_prompt`] never answers between the two.
    ///
    /// Answers the line the first Enter in `bytes` submitted, by how many bytes were typed on
    /// it where their keys could be followed (`Some(None)` where they could not), or `None`
    /// where nothing was submitted: what tells a prompt they sent a dispatched task from a key
    /// that sent nothing (#1442, #1463).
    pub fn person_typed(
        &self,
        session: u32,
        bytes: &[u8],
        at: std::time::Instant,
        chat_is: impl FnOnce() -> ChatIs,
    ) -> Option<Option<usize>> {
        if !typed_by_the_operator(bytes) {
            return None;
        }
        // Asked before the lines are locked, and only for keys it changes the reading of.
        let is_a_digit = matches!(bytes, [b'0'..=b'9']);
        let chat_is = if is_a_digit || bytes.iter().any(|byte| *byte < 0x20) {
            chat_is()
        } else {
            ChatIs::AtRest
        };
        let lapse_after = self.lines_lapse_after();
        let submitted = self.change(session, |line| {
            line.person_typed(chat_is, bytes, at, lapse_after)
        });
        let sent = submitted.as_ref().map(line::Line::typed_len);
        if submitted.is_some_and(|line| line.is_smart_close()) && chat_is.at_rest() {
            self.submitted().insert(session, at);
        }
        sent
    }

    /// [`Self::left_in_prompt_and_why`], without the why.
    #[cfg(test)]
    pub fn left_in_prompt(&self, session: u32) -> InPrompt {
        self.left_in_prompt_and_why(session).0
    }

    /// What is left in chat `session`'s prompt, as far as it could be followed
    /// ([`line::Followed::left`]), and why it is not known where it is not, as where its keys were
    /// not followed from its start: one read, so the cause is of the answer it stands beside.
    pub fn left_in_prompt_and_why(&self, session: u32) -> (InPrompt, Unsure) {
        self.lines()
            .get(&session)
            .map_or((InPrompt::NotSeen, Unsure::NotFromItsStart), |line| {
                (line.left(), line.unsure())
            })
    }

    /// Takes the person's `/purlis-smart-close` in chat `session`, answering whether they submitted
    /// one within [`A_TYPED_SMART_CLOSE_IS_HEARD_WITHIN`] of `now`. Taken whatever the answer, so
    /// one Enter stands behind one prompt and no more.
    fn took_submission(&self, session: u32, now: std::time::Instant) -> bool {
        self.submitted().remove(&session).is_some_and(|at| {
            now.checked_duration_since(at)
                .is_some_and(|since| since <= A_TYPED_SMART_CLOSE_IS_HEARD_WITHIN)
        })
    }

    /// The operator sent chat `session` `bytes`. Answers whether that cancelled its smart close:
    /// their typing, unless the chat is asking them something (`asking`) — answering the chat's
    /// own question, a permission the skill needs, is not taking the chat back.
    pub fn operator_typed(
        &self,
        session: u32,
        bytes: &[u8],
        asking: impl FnOnce() -> bool,
    ) -> bool {
        let mut chats = self.chats();
        if !chats.contains_key(&session) || !typed_by_the_operator(bytes) || asking() {
            return false;
        }
        chats.remove(&session);
        true
    }

    /// How long a record may take from now on. Only a test changes it.
    #[cfg(test)]
    pub fn give_up_after(&self, after: Duration) {
        *self
            .gives_up_after
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = after;
    }

    /// How long the lines no turn took are kept from now on. Only a test changes it.
    #[cfg(test)]
    pub fn lines_lapse_when_at_rest_for(&self, within: Duration) {
        *self
            .lines_lapse_after
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = within;
    }

    fn lines_lapse_after(&self) -> Duration {
        *self
            .lines_lapse_after
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn gives_up_after(&self) -> Duration {
        *self
            .gives_up_after
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

/// The facts [`offer`] decides on, for chat `session` of `held`.
fn facts_of(held: &Held, session: u32) -> Result<Facts, String> {
    let open = held
        .chats()
        .open_now()
        .into_iter()
        .find(|open| open.session == session)
        .ok_or_else(|| "That chat is not open any more.".to_owned())?;
    let board = held.board().glance(session);
    Ok(Facts {
        state: board.state,
        asking: board.asking,
        turns: board.turns,
        resumed: matches!(open.how, Reopened::Resumed(_)),
        shell: open.harness.is_none() && open.profile.is_none(),
    })
}

/// Whether chat `session` is offered Smart close — the close dialog's question.
pub fn offer_for(held: &Held, session: u32) -> Result<SmartCloseOffer, String> {
    facts_of(held, session).map(|facts| offer(&facts))
}

/// Starts smart-closing chat `session`: the prompt is sent now to a waiting chat and queued for
/// the next `Stop` of a running one. Refused, with [`offer`]'s sentence, where it is not offered.
/// A chat already being smart-closed is left as it is.
pub fn begin(held: &Arc<Held>, session: u32) -> Result<Phase, String> {
    // A task that had reported and was about to be ended is being asked for its session
    // record, which is a turn of its own: its end stands down (#1485), and the close this
    // begins is what ends it. Before this module's lock is taken: it writes a record.
    crate::dispatched::stand_down(held, session);
    let closing = held.closing();
    let mut chats = closing.chats();
    if let Some(entry) = chats.get(&session) {
        return Ok(if entry.sent {
            Phase::Sent
        } else {
            Phase::Queued
        });
    }
    // Read under the lock `reported` takes before it looks at the board, so a `Stop` landing
    // now is either seen here or finds the chat queued there — never missed by both.
    let facts = facts_of(held, session)?;
    let offered = offer(&facts);
    if let Some(why) = offered.why {
        return Err(why);
    }
    let number = closing.dealt.fetch_add(1, Ordering::SeqCst);
    let phase = if facts.state == State::Waiting {
        held.type_in_turn(session, sent_as().as_bytes())?;
        chats.insert(
            session,
            Entry {
                sent: true,
                number,
                recorded: None,
            },
        );
        Phase::Sent
    } else {
        chats.insert(
            session,
            Entry {
                sent: false,
                number,
                recorded: None,
            },
        );
        Phase::Queued
    };
    drop(chats);
    if phase == Phase::Sent {
        give_up_later(held, session, number);
    }
    held.tell_smart_close(session, phase);
    Ok(phase)
}

/// The operator cancelled chat `session`'s smart close from its tab's menu. Nothing is sent to
/// the chat, and nothing is closed.
pub fn cancel(held: &Held, session: u32) {
    if held.closing().let_go(session) {
        held.tell_smart_close(session, Phase::Cancelled);
    }
}

/// The board took chat `session`'s `report`: a `UserPromptSubmit` beside the person's own
/// `/purlis-smart-close`, typed and submitted in its pane ([`Closing::person_typed`]), issues
/// the chat a pass, as the tab's Smart close does. Nothing is sent: the person's prompt is
/// already the skill's.
///
/// The report's own bit is a check, never a key (#1361): a report that says the prompt was
/// something else withholds the pass, but one that says `/purlis-smart-close` issues nothing without
/// the person's line behind it ([`Closing::heard_prompt`]). Such a smart close still writes its
/// record, and the window then offers Close tab: never a silent miss (D-1361-7).
pub fn heard(held: &Arc<Held>, report: &Report) {
    if report.event != purlis_core::state::Event::UserPromptSubmit {
        return;
    }
    match held.closing().heard_prompt(
        report.chat,
        report.detail.smart_close,
        std::time::Instant::now(),
    ) {
        Heard::Pass => typed(held, report.chat),
        // Not a warning: a picker chosen with an arrow, Tab or a history key is a person too.
        Heard::Unbacked => {
            tracing::info!(
                "purlis: chat {} began a /purlis-smart-close that purlis did not see typed in its pane, \
                 so it holds no smart-close pass and its tab stays open after its record",
                report.chat
            );
            if held.closing().watch(report.chat) {
                no_record_later(held, report.chat);
            }
        }
        Heard::Nothing => {}
    }
}

/// What a chat's `UserPromptSubmit` comes to for its smart close ([`Closing::heard_prompt`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Heard {
    Pass,
    Unbacked,
    Nothing,
}

/// Issues chat `session` a smart-close pass because the person typed `/purlis-smart-close` into it. A
/// chat already being smart-closed keeps the pass it has.
fn typed(held: &Arc<Held>, session: u32) {
    let closing = held.closing();
    let mut chats = closing.chats();
    if chats.contains_key(&session) {
        return;
    }
    let number = closing.dealt.fetch_add(1, Ordering::SeqCst);
    chats.insert(
        session,
        Entry {
            sent: true,
            number,
            recorded: None,
        },
    );
    drop(chats);
    give_up_later(held, session, number);
    held.tell_smart_close(session, Phase::Sent);
}

/// A report reached the plane: a smart close whose record the app wrote closes its tab once
/// that turn has ended, and a queued one whose chat has now ended its turn — waiting, and asking
/// nothing — is sent its prompt.
pub fn reported(held: &Arc<Held>, report: &Report) {
    reported_sending(held, report, |chat, prompt| {
        held.type_in_turn(chat, prompt.as_bytes())
    });
}

/// [`reported`], with what writes the prompt to the chat handed in: no pty refuses a write on
/// demand, so this is how a test has the write fail.
pub(crate) fn reported_sending(
    held: &Arc<Held>,
    report: &Report,
    send: impl FnOnce(u32, String) -> Result<(), String>,
) {
    let closing = held.closing();
    let mut chats = closing.chats();
    let Some(entry) = chats.get_mut(&report.chat) else {
        return;
    };
    let ready = {
        let board = held.board().glance(report.chat);
        board.state == State::Waiting && !board.asking
    };
    if ready && let Some(record) = entry.recorded.clone() {
        chats.remove(&report.chat);
        drop(chats);
        close_on_its_record(held, report.chat, Some(record));
        return;
    }
    if entry.sent || !ready {
        return;
    }
    if send(report.chat, sent_as()).is_err() {
        // It ends here and the window is told, as every other end is. Whoever takes the entry
        // out says so, and this is who took it: a chat whose program ended between the report
        // and the write finds nothing left to forget when its exit is heard, so the exit says
        // nothing and this is the one step the window gets.
        chats.remove(&report.chat);
        drop(chats);
        held.tell_smart_close(report.chat, Phase::NotSent);
        return;
    }
    entry.sent = true;
    let number = entry.number;
    drop(chats);
    give_up_later(held, report.chat, number);
    held.tell_smart_close(report.chat, Phase::Sent);
}

/// **The project's home wrote a session record while no window was there** (#2226). A Smart close
/// that waits on it here closes its tab, at once where the chat's turn is over and as that turn
/// ends where it is not ([`reported`]). **One this window does not know**, since purlis started
/// again meanwhile, closes nothing: the person is told that the record is written and the tab kept
/// open, and may close it there.
pub(crate) fn written_at_home(held: &Held, wrote: &purlis_core::decider::WroteRecord) {
    let Some(listed) =
        purlis_core::sessionrecord::saved(held.root(), &held.root().join(&wrote.path))
    else {
        return;
    };
    held.chats().wrote_record(wrote.chat, &listed.shown);
    let saved = SavedRecord {
        path: listed.shown,
        title: listed.title,
    };
    let board = held.board().glance(wrote.chat);
    let its_turn_is_over = board.state == State::Waiting && !board.asking;
    let mut chats = held.closing().chats();
    // Whether its prompt has reached it; none where nobody smart-closes it here.
    let sent = chats.get(&wrote.chat).map(|entry| entry.sent);
    if sent == Some(true) && its_turn_is_over {
        chats.remove(&wrote.chat);
    } else if sent == Some(true)
        && let Some(entry) = chats.get_mut(&wrote.chat)
    {
        entry.recorded = Some(saved.clone());
    }
    drop(chats);
    match sent {
        Some(true) if its_turn_is_over => close_on_its_record(held, wrote.chat, Some(saved)),
        None if wrote.smart_closing => tell_within_the_cap(held, wrote.chat, || {
            held.tell_smart_kept_open(wrote.chat, saved);
        }),
        // Closed as its turn ends, still to be asked for its record, or no Smart close at all.
        _ => {}
    }
}

/// `charter session record` said a record is saved. The chat it names closes if — and only if —
/// it is being smart-closed.
pub fn saved(held: &Held, saved: &SessionSaved) {
    if !held.closing().let_go(saved.chat) {
        tracing::warn!(
            "purlis: chat {} wrote a session record while it was not being smart-closed, so \
             nothing was closed",
            saved.chat
        );
        return;
    }
    // Read through the one reading of a record's path there is, so a line naming anything else
    // still closes the tab and names nothing.
    let record =
        purlis_core::sessionrecord::saved(held.root(), &saved.session_saved).map(|listed| {
            SavedRecord {
                path: listed.shown,
                title: listed.title,
            }
        });
    close_on_its_record(held, saved.chat, record);
}

/// Closes chat `session`, whose pass has been let go of, on its record, and tells the window.
fn close_on_its_record(held: &Held, session: u32, record: Option<SavedRecord>) {
    // The person's close, so the chat above a task that waits on its request is told of it.
    if let Err(why) = held.close_chat_by_the_person(session) {
        tracing::warn!(
            "purlis: chat {session} wrote its session record and did not close cleanly ({why})"
        );
    }
    held.tell_smart_closed(session, record);
}

/// Chat `ask.chat` asked the app to write its session record: a brokered write (ADR 0067 §2,
/// #1332), made with the core's own writer ([`purlis_core::sessionrecord::brokered`]) from the
/// app's record of the chat, never the request's.
///
/// It is written whether or not the chat holds a pass: a record is the chat's own to write.
/// Under a pass whose prompt has reached the chat (or that the person typed), the answer says
/// the tab closes, and it does once this turn ends ([`reported`]),
/// so the chat's own call has its answer before anything is closed under it. The chat the line
/// names is the one whose token it carries: the listener checks that before this is asked.
pub fn record(held: &Held, ask: &purlis_core::hookwire::RecordAsk) -> Answer {
    let Some(open) = held
        .chats()
        .open_now()
        .into_iter()
        .find(|open| open.session == ask.chat)
    else {
        return Answer::No {
            why: format!("chat {} is not one this app has open", ask.chat),
        };
    };
    // Held to its cap before anything is written: a chat that asks in a loop fills neither the
    // project nor the window (#1361).
    if let Err(why) = held.closing().record_asked(ask.chat, Instant::now()) {
        tracing::warn!("purlis: {why}");
        return Answer::No { why };
    }
    // Resolved once, as the chat started (`chats::Open::workspace`, #1333).
    let place = open.workspace.map_or(Place::PlaneRoot, Place::Workspace);
    let asker = purlis_core::sessionrecord::Asker {
        number: ask.chat,
        place,
        persona: open.persona,
    };
    let recorded = match purlis_core::sessionrecord::brokered(
        held.root(),
        &asker,
        ask,
        jiff::Zoned::now().datetime(),
    ) {
        Ok(recorded) => recorded,
        Err(why) => return Answer::No { why },
    };
    // What a task's report names as this chat's record (#1436): the path the app wrote.
    held.chats().wrote_record(ask.chat, &recorded.shown);
    // The dispatches this chat asked for are listed on its record, and the one it worked on
    // names it (#1452): from the app's record of the chat, never from the request.
    crate::dispatches::session_recorded(held, ask.chat, &recorded.shown);
    let title = purlis_core::sessionrecord::saved(held.root(), &recorded.path)
        .map_or_else(|| ask.title.trim().to_owned(), |listed| listed.title);
    let saved = SavedRecord {
        path: recorded.shown.clone(),
        title,
    };
    let (closes, smart_closing) = {
        let closing = held.closing();
        let mut chats = closing.chats();
        let smart_closing = chats.contains_key(&ask.chat);
        let closes = match chats.get_mut(&ask.chat) {
            // Only a close whose prompt has gone, or the person typed: a record the chat wrote
            // mid-turn on its own, before a queued smart close's prompt reached it, is its own
            // record and closes nothing. The prompt is still sent when the turn ends.
            Some(entry) if entry.sent => {
                entry.recorded = Some(saved.clone());
                true
            }
            _ => false,
        };
        (closes, smart_closing)
    };
    // A Smart close the harness ran with no typed `/purlis-smart-close` behind it: never a silent miss.
    // The window offers Close tab, the person's own plain close (D-1361-7), within the chat's
    // cap on such Notices. A chat already being smart-closed from its tab is that close's, and
    // is left to it; either way its record has come, so no watch says it did not.
    let unbacked = held.closing().took_unbacked(ask.chat);
    if !smart_closing && unbacked {
        tell_within_the_cap(held, ask.chat, || {
            held.tell_smart_kept_open(ask.chat, saved);
        });
    }
    if closes {
        tracing::info!(
            "purlis: chat {} wrote its session record {} under its smart-close pass; the tab \
             closes when this turn ends",
            ask.chat,
            recorded.shown
        );
    } else {
        tracing::info!(
            "purlis: chat {} wrote its session record with no smart-close pass under way, so its \
             tab stays open",
            ask.chat
        );
    }
    Answer::Recorded {
        record: recorded.shown,
        closes,
        warnings: recorded.warnings,
    }
}

/// Raises chat `session`'s Notice with `tell`, where its cap on Notices of a Smart close with no
/// pass has room ([`Closing::may_tell`]); written to the log only where it has not.
fn tell_within_the_cap(held: &Held, session: u32, tell: impl FnOnce()) {
    if held.closing().may_tell(session, Instant::now()) {
        tell();
    } else {
        tracing::warn!(
            "purlis: chat {session} has raised {NOTICES_A_WHILE} Smart close Notices in the last \
             {} minutes, which is its cap, so this one is in the log only",
            NOTICES_WITHIN.as_secs() / 60
        );
    }
}

/// Watches chat `session`'s `/purlis-smart-close` with no pass behind it: where no record has come
/// [`GIVES_UP_AFTER`] after it, the window is told, as it is for a close it started
/// ([`Phase::NoRecord`]). One watch a chat at a time ([`Closing::watch`]), which follows the
/// latest such prompt; on a thread of its own, holding the plane only weakly.
fn no_record_later(held: &Arc<Held>, session: u32) {
    let after = held.closing().gives_up_after();
    let first = Instant::now() + after;
    let strong = Arc::clone(held);
    let held = Arc::downgrade(held);
    let spawned = std::thread::Builder::new()
        .name("purlis-smart-close-unbacked".into())
        .spawn(move || {
            let mut wake = first;
            loop {
                std::thread::sleep(wake.saturating_duration_since(Instant::now()));
                let Some(held) = held.upgrade() else { return };
                match held.closing().no_record_due(session, Instant::now(), after) {
                    Due::Gone => return,
                    Due::Later(then) => wake = then,
                    Due::Now => {
                        // A close the person began from its tab since tells its own end. Told
                        // under the lock a close begins under, so one cannot begin in between.
                        let closing = held.closing();
                        let chats = closing.chats();
                        if !chats.contains_key(&session) {
                            tell_within_the_cap(&held, session, || {
                                held.tell_smart_close(session, Phase::NoRecord);
                            });
                        }
                        return;
                    }
                }
            }
        });
    if spawned.is_err() {
        // No watch runs, so the next such prompt may start one.
        strong.closing().unbacked().watched.remove(&session);
    }
}

/// Gives up on smart close `number` of chat `session` if no record has arrived by then. On a
/// thread of its own, holding the plane only weakly: a closed project is not kept open by it.
fn give_up_later(held: &Arc<Held>, session: u32, number: u64) {
    let after = held.closing().gives_up_after();
    let held = Arc::downgrade(held);
    let _ = std::thread::Builder::new()
        .name("charter-smart-close".into())
        .spawn(move || {
            std::thread::sleep(after);
            let Some(held) = held.upgrade() else { return };
            let gave_up = {
                let mut chats = held.closing().chats();
                let still = chats
                    .get(&session)
                    .is_some_and(|entry| entry.sent && entry.number == number);
                if still { chats.remove(&session) } else { None }
            };
            match gave_up {
                // Its record is written and its turn never ended: the person asked for the
                // close, and the record it waited for is there.
                Some(Entry {
                    recorded: Some(record),
                    ..
                }) => close_on_its_record(&held, session, Some(record)),
                Some(_) => held.tell_smart_close(session, Phase::NoRecord),
                None => {}
            }
        });
}

/// Whether chat `session` is offered Smart close, and the answer the close dialog starts on.
// Its plane is a `PlaneId` the registry vouches for. Not a doc comment, because the generated
// bindings carry those.
#[tauri::command]
#[specta::specta]
pub fn smart_close_offer(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    session: u32,
) -> Result<SmartCloseOffer, String> {
    let held = planes.held(&plane)?;
    offer_for(&held, session)
}

/// Smart-closes a chat: sends it the prompt to write its session record, now or when its turn
/// ends, and closes its tab when the record is saved.
#[tauri::command]
#[specta::specta]
pub fn smart_close(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    session: u32,
) -> Result<Phase, String> {
    begin(&planes.held(&plane)?, session)
}

/// Cancels a chat's smart close. The chat stays open and running.
#[tauri::command]
#[specta::specta]
pub fn cancel_smart_close(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    session: u32,
) -> Result<(), String> {
    let held = planes.held(&plane)?;
    cancel(&held, session);
    Ok(())
}

/// Every chat of a plane being smart-closed, so a window that has just drawn it knows which
/// tabs are wrapping up.
#[tauri::command]
#[specta::specta]
pub fn smart_closing(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
) -> Result<Vec<SmartClosing>, String> {
    let held = planes.held(&plane)?;
    Ok(held
        .closing()
        .now()
        .into_iter()
        .map(|(session, phase)| SmartClosing {
            plane: plane.clone(),
            session,
            phase,
            record: None,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a_chat(state: State, turns: u32) -> Facts {
        Facts {
            state,
            asking: false,
            turns,
            resumed: false,
            shell: false,
        }
    }

    #[test]
    fn a_waiting_chat_with_turns_behind_it_is_offered_smart_close_as_the_default() {
        let offered = offer(&a_chat(State::Waiting, 4));
        assert!(offered.available);
        assert_eq!(offered.why, None);
        assert!(!offered.close_first);
    }

    #[test]
    fn a_running_chat_is_offered_smart_close_too() {
        assert!(offer(&a_chat(State::Running, 2)).available);
    }

    #[test]
    fn close_is_the_default_for_a_chat_with_at_most_one_turn() {
        let offered = offer(&a_chat(State::Waiting, 1));
        assert!(offered.available);
        assert!(offered.close_first);
    }

    #[test]
    fn a_chat_put_back_with_its_conversation_has_history_this_app_did_not_see() {
        let offered = offer(&Facts {
            resumed: true,
            ..a_chat(State::Waiting, 0)
        });
        assert!(offered.available, "a resumed chat has something to record");
        assert!(!offered.close_first);
    }

    #[test]
    fn a_chat_never_prompted_is_offered_close_only() {
        let offered = offer(&a_chat(State::Waiting, 0));
        assert!(!offered.available);
        assert!(offered.close_first);
        assert!(
            offered
                .why
                .is_some_and(|why| why.contains("never prompted"))
        );
    }

    #[test]
    fn a_chat_whose_state_is_unknown_is_offered_close_only() {
        let offered = offer(&a_chat(State::Unknown, 3));
        assert!(!offered.available);
        assert!(offered.why.is_some_and(|why| why.contains("heard nothing")));
    }

    #[test]
    fn a_chat_asking_you_something_is_answered_first() {
        let offered = offer(&Facts {
            asking: true,
            ..a_chat(State::Waiting, 3)
        });
        assert!(!offered.available);
        assert!(
            offered
                .why
                .is_some_and(|why| why.contains("Answer it first"))
        );
    }

    #[test]
    fn a_shell_tab_and_an_ended_chat_are_offered_close_only() {
        let shell = offer(&Facts {
            shell: true,
            ..a_chat(State::Waiting, 3)
        });
        assert!(!shell.available);
        assert!(
            shell
                .why
                .is_some_and(|why| why.contains("A shell runs no harness"))
        );
        for ended in [State::Done, State::Failed] {
            assert!(!offer(&a_chat(ended, 3)).available);
        }
    }

    #[test]
    fn the_prompt_is_one_paste_then_enter() {
        assert_eq!(
            sent_as(),
            "\x1b[200~Use the purlis-smart-close skill to write this session's record and close \
             the chat.\x1b[201~\r"
        );
    }

    #[test]
    fn keys_and_pastes_are_the_operator_typing() {
        for bytes in [
            &b"a"[..],
            b"\r",
            b"\x1b",
            b"\x1b[A",
            b"\x1b[200~hi\x1b[201~",
        ] {
            assert!(typed_by_the_operator(bytes), "a key read as not typed");
        }
    }

    #[test]
    fn a_report_cut_short_mixed_with_a_key_or_not_recognised_is_the_operator_typing() {
        for bytes in [
            &b"\x1b["[..],
            b"\x1b[<64;10;5",
            b"\x1b[M`!",
            b"\x1b[12;1",
            b"\x1b]11;rgb:0000",
            b"\x1b[Ix",
            b"x\x1b[I",
            b"\x1b[<64;10;5M\r",
            b"\x1b[99z",
        ] {
            assert!(typed_by_the_operator(bytes), "{bytes:?} read as a report");
        }
    }

    #[test]
    fn the_terminal_answering_and_the_mouse_are_not_the_operator_typing() {
        for bytes in [
            &b"\x1b[I"[..],
            b"\x1b[O",
            b"\x1b[12;1R",
            b"\x1b[<64;10;5M",
            b"\x1b[<65;10;5M\x1b[<65;10;5M",
            b"\x1b[<0;3;4m",
            b"\x1b[M`!!",
        ] {
            assert!(!typed_by_the_operator(bytes), "a report read as typed");
        }
        assert!(
            typed_by_the_operator(b"\x1b[<64;10;5Mq"),
            "a key after a report"
        );
    }

    /// Whether chat 7's `keys`, each one write into a waiting chat, leave a `/purlis-smart-close`
    /// the person submitted for the next `UserPromptSubmit` to take (#1361).
    fn the_person_submitted_smart_close(keys: &[&[u8]]) -> bool {
        let closing = Closing::default();
        let now = std::time::Instant::now();
        for key in keys {
            closing.person_typed(7, key, now, || ChatIs::AtRest);
        }
        closing.took_submission(7, now)
    }

    #[test]
    fn a_report_racing_ahead_of_the_person_s_own_prompt_finds_no_smart_close_behind_it() {
        // The person's Enter on their own words: a forged `/purlis-smart-close` report that arrives
        // before the hook's own takes nothing.
        assert!(!the_person_submitted_smart_close(&[b"go on", b"\r"]));
        assert!(!the_person_submitted_smart_close(&[b"go on\r"]));
    }

    /// What chat 7's prompt is known to hold after the person's `keys`, each one write.
    fn left_after(keys: &[&[u8]]) -> InPrompt {
        let closing = Closing::default();
        closing.starts_empty(7);
        for key in keys {
            closing.person_typed(7, key, std::time::Instant::now(), || ChatIs::AtRest);
        }
        closing.left_in_prompt(7)
    }

    #[test]
    fn a_prompt_holds_what_the_keys_left_there() {
        let cases: [(&[&[u8]], InPrompt); 7] = [
            (&[], InPrompt::Nothing),
            (&[b"hi", b"\x7f", b"\x7f"], InPrompt::Nothing),
            (&[b"hi", b"\x03"], InPrompt::Nothing),
            (&[b"\r"], InPrompt::Nothing),
            (&[b"go on\r"], InPrompt::NotKnown),
            (&[b"hi"], InPrompt::Words),
            (&[b"\x1b[A"], InPrompt::NotKnown),
        ];
        for (keys, left) in cases {
            assert_eq!(left_after(keys), left, "{keys:?}");
        }
    }

    #[test]
    fn the_prompt_is_not_known_after_a_key_the_app_did_not_follow_until_a_line_is_sent() {
        for key in [
            &b"\x1b\x1b"[..],
            b"\x1bp",
            b"\x12",
            b"\x0f",
            b"\x07",
            b"\x1a",
        ] {
            for keys in [
                &[key, b"\x03"][..],
                // Nor does a key taken back, or an Enter with nothing typed, say more.
                &[key, b"\x03", b"x", b"\x7f"],
                &[key, b"\x03", b"\r"],
            ] {
                assert_eq!(left_after(keys), InPrompt::NotKnown, "{keys:?}");
            }
            assert_eq!(left_after(&[key, b"\x03", b"hi"]), InPrompt::Words);
            assert_eq!(
                left_after(&[key, b"\x03", b"go on\r"]),
                InPrompt::NotKnown,
                "a line sent, no turn yet"
            );
        }
    }

    /// What `f` logs on this thread.
    fn logged(f: impl FnOnce()) -> String {
        #[derive(Clone, Default)]
        struct Logged(Arc<Mutex<Vec<u8>>>);
        impl std::io::Write for Logged {
            fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                self.0.lock().expect("the log").extend_from_slice(bytes);
                Ok(bytes.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let logged = Logged::default();
        let to = logged.clone();
        tracing::subscriber::with_default(
            tracing_subscriber::fmt()
                .with_writer(move || to.clone())
                .finish(),
            f,
        );
        let bytes = logged.0.lock().expect("the log").clone();
        String::from_utf8(bytes).expect("text")
    }

    /// Chat 7, followed from its start.
    fn followed_from_its_start() -> Closing {
        let closing = Closing::default();
        closing.starts_empty(7);
        closing
    }

    #[test]
    fn each_way_a_prompt_stops_being_known_is_logged_once_by_its_cause_alone() {
        let now = Instant::now();
        let types = |closing: &Closing, keys: &[u8], chat_is: ChatIs| {
            closing.person_typed(7, keys, now, || chat_is);
        };
        type Way<'a> = &'a dyn Fn(&Closing);
        let ways: [(Way, Unsure); 9] = [
            (
                &|c| types(c, b"secret\r", ChatIs::InATurn),
                Unsure::SentInATurn,
            ),
            (
                &|c| types(c, b"secret\r", ChatIs::AtRestWithWorkOut),
                Unsure::SentWithWorkOut,
            ),
            (
                &|c| {
                    c.purlis_sent(7, now);
                    types(c, b"secret\r", ChatIs::AtRest);
                },
                Unsure::SentBeforeAnotherWasTaken,
            ),
            (
                &|c| {
                    types(c, b"secret\r", ChatIs::AtRest);
                    c.purlis_sent(7, now);
                },
                Unsure::SentBeforeAnotherWasTaken,
            ),
            (
                &|c| types(c, b"secret\x1b[A", ChatIs::AtRest),
                Unsure::NotFollowed,
            ),
            (
                &|c| types(c, b"secret\x03", ChatIs::InATurn),
                Unsure::StoppedWithWords,
            ),
            (
                &|c| types(c, b"secret\r", ChatIs::ShowingAPrompt),
                Unsure::AnsweredWithWords,
            ),
            (&|c| c.no_longer_known(7), Unsure::NotDelivered),
            (
                &|c| c.handed_what_was_typed(7, b"secret\r", now),
                Unsure::HandedAsItWoke,
            ),
        ];
        for (way, cause) in ways {
            let closing = followed_from_its_start();
            let log = logged(|| {
                way(&closing);
                // Another cause after it is no change from known.
                closing.no_longer_known(7);
            });
            assert_eq!(
                closing.left_in_prompt_and_why(7),
                (InPrompt::NotKnown, cause)
            );
            assert_eq!(log.matches("no longer known").count(), 1, "{log}");
            assert!(log.contains("chat 7's prompt"), "{log}");
            assert!(log.contains(cause.said()), "{cause:?}: {log}");
            assert!(!log.contains("secret"), "{log}");
        }
    }

    #[test]
    fn a_line_waiting_for_its_turn_is_logged_once_a_turn_ends_with_it_still_waiting() {
        let closing = followed_from_its_start();
        let now = Instant::now();
        let log = logged(|| {
            closing.person_typed(7, b"go on\r", now, || ChatIs::AtRest);
        });
        assert_eq!(
            closing.left_in_prompt_and_why(7),
            (InPrompt::NotKnown, Unsure::NotTakenYet)
        );
        assert_eq!(log, "");
        // Its turn's beginning was not heard, and ends of turns are.
        let log = logged(|| {
            closing.own_turn_ended(7, now);
            closing.own_turn_ended(7, now);
        });
        assert_eq!(log.matches("no longer known").count(), 1, "{log}");
        assert!(log.contains(Unsure::NotTakenYet.said()), "{log}");
        // The end of a turn does not make it known. Its own beginning does.
        assert_eq!(closing.left_in_prompt(7), InPrompt::NotKnown);
        closing.own_turn_began(7, now);
        assert_eq!(closing.left_in_prompt(7), InPrompt::Nothing);
        assert_eq!(logged(|| closing.own_turn_ended(7, now)), "");
    }

    #[test]
    fn a_cause_that_takes_another_s_place_is_logged_too() {
        let now = Instant::now();
        // Followed from now, as a reattached chat is: not known from the first.
        let closing = Closing::default();
        let log = logged(|| {
            closing.person_typed(7, b"x", now, || ChatIs::AtRest);
            closing.person_typed(7, b"\r", now, || ChatIs::InATurn);
            closing.person_typed(7, b"two\r", now, || ChatIs::AtRestWithWorkOut);
        });
        let causes: Vec<_> = log
            .lines()
            .filter_map(|line| line.split_once("no longer known: "))
            .map(|(_, cause)| cause)
            .collect();
        assert_eq!(
            causes,
            [Unsure::SentInATurn.said(), Unsure::SentWithWorkOut.said()]
        );
    }

    #[test]
    fn a_line_let_go_of_with_no_turn_heard_for_it_is_said_to_have_begun_none() {
        let closing = followed_from_its_start();
        let mut at = Instant::now();
        closing.person_typed(7, b"/a-command\r", at, || ChatIs::AtRest);
        at += closing.lines_lapse_after();
        // An Enter on an empty line sends nothing, and lets go of the line before it.
        let log = logged(|| {
            closing.person_typed(7, b"\r", at, || ChatIs::AtRest);
        });
        assert_eq!(
            closing.left_in_prompt_and_why(7),
            (InPrompt::NotKnown, Unsure::BeganNoTurn)
        );
        assert!(log.contains(Unsure::BeganNoTurn.said()), "{log}");
    }

    #[test]
    fn an_enter_alone_handed_to_a_woken_chat_leaves_its_prompt_known() {
        let closing = followed_from_its_start();
        let log = logged(|| closing.handed_what_was_typed(7, b"\r", Instant::now()));
        assert_eq!(closing.left_in_prompt(7), InPrompt::Nothing);
        assert_eq!(log, "");
    }

    #[test]
    fn a_line_handed_to_a_woken_chat_leaves_its_prompt_not_known() {
        let closing = Closing::default();
        closing.starts_empty(7);
        let now = Instant::now();
        closing.handed_what_was_typed(7, b"/a-command\r", now);
        assert_eq!(closing.left_in_prompt(7), InPrompt::NotKnown);
        // The turn that begins may be the one its wake line began.
        closing.own_turn_began(7, now);
        assert_eq!(closing.left_in_prompt(7), InPrompt::NotKnown);
    }

    /// What chat 7's prompt is known to hold once the turn after its last line began: a line sent,
    /// a turn of `ran` where there was one, and another line sent `later` than that.
    fn left_by_a_line_sent(later: Duration, ran: Option<Duration>) -> InPrompt {
        let closing = Closing::default();
        closing.starts_empty(7);
        let mut at = Instant::now();
        closing.person_typed(7, b"one\r", at, || ChatIs::AtRest);
        if let Some(ran) = ran {
            closing.person_typed(7, b"two\r", at, || ChatIs::AtRest);
            closing.own_turn_began(7, at);
            at += ran;
            closing.own_turn_ended(7, at);
        }
        at += later;
        closing.person_typed(7, b"go on\r", at, || ChatIs::AtRest);
        closing.own_turn_began(7, at);
        closing.left_in_prompt(7)
    }

    #[test]
    fn a_line_no_turn_took_is_let_go_of_once_its_chat_was_at_rest_for_its_bound() {
        let bound = purlis_core::dispatched::A_LINE_IS_TAKEN_WITHIN;
        let short = bound - Duration::from_millis(1);
        for ran in [None, Some(bound * 2)] {
            assert_eq!(
                left_by_a_line_sent(short, ran),
                InPrompt::NotKnown,
                "{ran:?}"
            );
            assert_eq!(
                left_by_a_line_sent(bound, ran),
                InPrompt::Nothing,
                "{ran:?}"
            );
        }
    }

    #[test]
    fn a_smart_close_typed_after_a_ctrl_c_is_one_whatever_was_typed_before() {
        assert!(the_person_submitted_smart_close(&[
            b"go on",
            b"\x1b[D",
            b"\x03",
            b"/purlis-smart-close\r"
        ]));
    }

    #[test]
    fn an_enter_that_submitted_nothing_is_no_smart_close() {
        assert!(!the_person_submitted_smart_close(&[b"\r"]));
        // A picker's choice, which the board may not have flagged.
        assert!(!the_person_submitted_smart_close(&[b"\x1b[B", b"\r"]));
        assert!(!the_person_submitted_smart_close(&[b"2", b"\r"]));
    }

    #[test]
    fn a_shift_or_option_enter_adds_a_line_and_is_no_smart_close() {
        let newline = purlis_core::harness::Harness::ClaudeCode
            .newline()
            .as_bytes();
        assert!(!the_person_submitted_smart_close(&[
            b"/purlis-smart-close",
            newline
        ]));
        assert!(!the_person_submitted_smart_close(&[
            b"/purlis-smart-close\x1b\r"
        ]));
        // Nor the Enter that follows it: the prompt is two lines.
        assert!(!the_person_submitted_smart_close(&[
            b"/purlis-smart-close",
            newline,
            b"\r"
        ]));
    }

    #[test]
    fn the_person_typing_smart_close_and_enter_is_a_smart_close() {
        assert!(the_person_submitted_smart_close(&[
            b"/purlis-smart-close\r"
        ]));
        let mut keys: Vec<&[u8]> = b"/purlis:smart-clsoe".chunks(1).collect();
        keys.extend([&b"\x7f"[..], b"\x7f", b"\x7f", b"o", b"s", b"e", b"\r"]);
        assert!(the_person_submitted_smart_close(&keys));
    }

    #[test]
    fn a_smart_close_into_a_chat_not_waiting_for_the_person_is_none() {
        let closing = Closing::default();
        let now = std::time::Instant::now();
        closing.person_typed(7, b"/purlis-smart-close\r", now, || ChatIs::InATurn);
        assert!(!closing.took_submission(7, now));
    }

    /// What chat 7's prompt comes to when the person's `keys`, each one write into a waiting
    /// chat, are followed by a `UserPromptSubmit` that says `/purlis-smart-close` or not.
    fn heard_after(keys: &[&[u8]], smart_close: bool) -> (Heard, bool) {
        let closing = Closing::default();
        let now = std::time::Instant::now();
        for key in keys {
            closing.person_typed(7, key, now, || ChatIs::AtRest);
        }
        let heard = closing.heard_prompt(7, smart_close, now);
        (heard, closing.took_unbacked(7))
    }

    #[test]
    fn a_picker_s_enter_on_sm_is_a_pass_when_the_harness_says_smart_close() {
        assert_eq!(heard_after(&[b"/sm", b"\r"], true), (Heard::Pass, false));
        assert_eq!(heard_after(&[b"/purlis:sm\r"], true), (Heard::Pass, false));
        assert_eq!(
            heard_after(&[b"/purlis-smart-close now\r"], true),
            (Heard::Pass, false)
        );
    }

    #[test]
    fn a_picker_s_enter_on_s_alone_is_no_pass() {
        assert_eq!(heard_after(&[b"/s", b"\r"], true), (Heard::Unbacked, true));
        assert_eq!(heard_after(&[b"/", b"\r"], true), (Heard::Unbacked, true));
    }

    #[test]
    fn a_picker_s_enter_on_sm_is_no_pass_when_the_harness_says_otherwise() {
        assert_eq!(heard_after(&[b"/sm\r"], false), (Heard::Nothing, false));
    }

    #[test]
    fn a_picker_chosen_with_an_arrow_is_no_pass() {
        assert_eq!(
            heard_after(&[b"/sm", b"\x1b[B", b"\r"], true),
            (Heard::Unbacked, true)
        );
    }

    #[test]
    fn a_report_with_no_keys_behind_it_is_remembered_until_the_next_prompt() {
        let closing = Closing::default();
        let now = std::time::Instant::now();
        assert_eq!(closing.heard_prompt(7, true, now), Heard::Unbacked);
        assert_eq!(closing.heard_prompt(7, false, now), Heard::Nothing);
        assert!(
            !closing.took_unbacked(7),
            "a later prompt kept an earlier report"
        );
        assert_eq!(closing.heard_prompt(7, true, now), Heard::Unbacked);
        assert!(closing.took_unbacked(7));
        assert!(!closing.took_unbacked(7), "taken once");
    }

    #[test]
    fn a_smart_close_with_no_pass_and_no_record_is_said_once_when_its_time_is_up() {
        let closing = Closing::default();
        let after = Duration::from_secs(300);
        let at = std::time::Instant::now();
        assert_eq!(closing.heard_prompt(7, true, at), Heard::Unbacked);
        assert!(closing.watch(7), "the first watch starts");
        assert!(!closing.watch(7), "one watch a chat");

        let early = at + Duration::from_secs(10);
        assert_eq!(
            closing.no_record_due(7, early, after),
            Due::Later(at + after)
        );
        assert_eq!(closing.no_record_due(7, at + after, after), Due::Now);
        assert_eq!(closing.no_record_due(7, at + after, after), Due::Gone);
        assert!(closing.watch(7), "a later one starts its own watch");
    }

    #[test]
    fn a_smart_close_with_no_pass_says_nothing_once_its_record_or_another_prompt_came() {
        let closing = Closing::default();
        let after = Duration::from_secs(300);
        let at = std::time::Instant::now();
        closing.heard_prompt(7, true, at);
        assert!(closing.took_unbacked(7), "its record");
        assert_eq!(closing.no_record_due(7, at + after, after), Due::Gone);

        closing.heard_prompt(7, true, at);
        closing.heard_prompt(7, false, at);
        assert_eq!(closing.no_record_due(7, at + after, after), Due::Gone);

        closing.heard_prompt(7, true, at);
        closing.forget(7);
        assert_eq!(closing.no_record_due(7, at + after, after), Due::Gone);
    }

    #[test]
    fn a_later_smart_close_with_no_pass_moves_its_watch_on() {
        let closing = Closing::default();
        let after = Duration::from_secs(300);
        let at = std::time::Instant::now();
        closing.heard_prompt(7, true, at);
        let again = at + Duration::from_secs(200);
        closing.heard_prompt(7, true, again);
        assert_eq!(
            closing.no_record_due(7, at + after, after),
            Due::Later(again + after)
        );
    }

    #[test]
    fn a_chat_s_notices_of_smart_closes_with_no_pass_are_capped() {
        let closing = Closing::default();
        let at = std::time::Instant::now();
        for _ in 0..NOTICES_A_WHILE {
            assert!(closing.may_tell(7, at));
        }
        assert!(!closing.may_tell(7, at), "past the cap");
        assert!(closing.may_tell(8, at), "another chat has its own");
        assert!(closing.may_tell(7, at + NOTICES_WITHIN));
    }

    #[test]
    fn a_chat_s_session_records_are_capped_until_it_closes() {
        let closing = Closing::default();
        let at = std::time::Instant::now();
        for _ in 0..purlis_core::brokered::RECORDS_A_WHILE {
            assert_eq!(closing.record_asked(7, at), Ok(()));
        }
        let why = closing.record_asked(7, at).expect_err("past the cap");
        assert!(why.contains("chat 7"), "{why}");
        closing.forget(7);
        assert_eq!(
            closing.record_asked(7, at),
            Ok(()),
            "a closed chat's count goes"
        );
    }
}
