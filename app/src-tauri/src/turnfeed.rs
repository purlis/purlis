// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What feeds a chat's turn record from the window** (ADR 0138, #10244): each thing the window
//! hears of a chat's run, or does for it, kept as an entry of
//! [`purlis_core::dispatched::turns::Turns`], for a phone to read as a conversation later.
//!
//! | Entry | From |
//! |---|---|
//! | A prompt | its `UserPromptSubmit` hook's own line, before the report that begins the turn; not one nobody typed |
//! | A command run | its tool's post hook |
//! | The final message | its `Stop` hook: the last text of the turn, as the harness hands it |
//! | A message sent | a phone's, waiting until the chat's hook reads it, and purlis's own line, until the next turn begins |
//! | An ask | the permission asks a phone is shown, and `ask_operator`'s question |
//! | A task | its start, its report's first line, or its close |
//!
//! **Display only** (ADR 0076): everything here only writes the record, and answers nothing a
//! state, an ask or a next step is decided by. **In memory only**: nothing here writes a file or
//! a log line.
//!
//! **A level-3 chat** is fed by [`Turns::heard_over_acp`], which takes each event with the count
//! of those dropped before it. This window runs no level-3 chat yet; what will run one hands it
//! what [`purlis_core::acp::Events::heard_within`] answers.
//!
//! **The run is read, and each text masked, before the ledger is taken**, so no lock of the chats
//! is taken under it, and nothing waits on it while a text is searched for values. A chat with no
//! run is kept nothing of: no phone could name what to read.
//!
//! [`Turns::heard_over_acp`]: purlis_core::dispatched::turns::Turns::heard_over_acp

use std::sync::PoisonError;

use purlis_core::dispatched::PhoneMessage;
use purlis_core::dispatched::turns::{Kind, Masked, SentBy, TaskEnded, Turns};
use purlis_core::dispatchtalk::PersonSaid;
use purlis_core::handback;
use purlis_core::harness::hooked::shown_in_full;
use purlis_core::hookwire::{Output, TurnOutput};
use purlis_core::reopen::Mode;

use crate::planes::Held;

/// What a question purlis's MCP server asks the person is kept under: a chat asks one at a time.
const QUESTION: &str = "question";

/// How an ask ended that stopped waiting with no answer heard.
const NO_LONGER_WAITS: &str = "no longer waiting";

/// How a task ended that closed without a report.
const CLOSED: &str = "closed";

/// A message kept as sent, to take back where it never reached its chat.
pub(crate) struct Sent {
    chat: u32,
    run: String,
    entry: u64,
}

/// Hands the turn record and chat `chat`'s run to `keep`, where the chat is in one.
fn in_its_run(held: &Held, chat: u32, keep: impl FnOnce(&mut Turns, &str)) {
    if let Some(run) = held.chats().run_of(chat) {
        held.tasks().ledger().keep_turns(|turns| keep(turns, &run));
    }
}

/// Keeps `kind`, heard of chat `chat` in the run it is in, its text cut before it came where `cut`
/// says so.
fn keep(held: &Held, chat: u32, kind: Kind, cut: bool) {
    let words = Masked::may_be_cut(kind, cut);
    in_its_run(held, chat, |turns, run| {
        turns.keep(chat, run, now(), words);
    });
}

/// The time an entry is kept at, in milliseconds since 1970.
fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| {
            u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
        })
}

/// **What chat `output.chat`'s own run put out, or began on**, as the board judged the line.
pub(crate) fn heard(held: &Held, output: &TurnOutput) {
    let chat = output.chat;
    match &output.turn_output {
        Output::Prompt { text } => {
            // purlis's own line is kept as sent, by whoever typed it: it is no one's typing.
            if held.tasks().ledger().background_turn(chat, false) {
                return;
            }
            // Nor is one its harness wrote itself.
            let Some(prompt) = Masked::asked(text.clone()) else {
                return;
            };
            in_its_run(held, chat, |turns, run| {
                turns.prompted(chat, run, now(), prompt);
            });
        }
        Output::Final { text } => {
            let kind = Kind::Answered { text: text.clone() };
            keep(held, chat, kind, Output::may_be_cut(text));
        }
        Output::Ran {
            command,
            exit,
            failed,
        } => {
            let kind = Kind::Ran {
                line: command.clone(),
                exit: *exit,
                failed: *failed,
            };
            keep(held, chat, kind, Output::may_be_cut(command));
        }
        Output::Asking { question } => {
            let kind = Kind::Ask {
                ask: QUESTION.to_owned(),
                title: question.clone(),
                outcome: None,
            };
            // A chat's MCP server outlives an update of the app, and an older one sent a long
            // question with its middle cut out.
            let cut = Output::may_be_cut(question) || handback::may_have_lost_its_middle(question);
            keep(held, chat, kind, cut);
        }
        Output::Asked => ask_ended(held, chat, QUESTION, NO_LONGER_WAITS),
        Output::OwnWorkStarted { .. } | Output::OwnWorkInFlight { .. } => {}
    }
}

/// **Keeps `text`, which the person sent chat `chat` from a phone**, for the chat's hook to read
/// and in the record as waiting, by the phone's `action` where it named one: the number the ledger keeps it under, and what takes it back
/// from the record.
///
/// **In one hold of the ledger**, so no hook reads what is not in the record yet, and nothing
/// takes back the one and leaves the other.
pub(crate) fn from_a_phone(
    held: &Held,
    chat: u32,
    text: String,
    action: Option<String>,
) -> (u32, Option<Sent>) {
    let run = held.chats().run_of(chat);
    let message = Masked::sent(text.clone(), SentBy::Phone, action);
    let mut ledger = held.tasks().ledger();
    let number = ledger.from_a_phone(chat, text);
    let mut sent = None;
    if let Some(run) = run {
        ledger.keep_turns(|turns| {
            sent = turns
                .sent(chat, &run, now(), message, Some(number))
                .map(|entry| Sent { chat, run, entry });
        });
    }
    (number, sent)
}

/// **What the message from a phone kept for chat `chat` as `number` has come to**: nothing while
/// it still waits, unless it is `out_of_time`, when it is taken back where it can be. One that
/// was taken back leaves the record, where it is kept as `sent`, in the same hold of the ledger.
pub(crate) fn phone_message_came_to(
    held: &Held,
    chat: u32,
    number: u32,
    sent: Option<&Sent>,
    out_of_time: bool,
) -> Option<PhoneMessage> {
    let mut ledger = held.tasks().ledger();
    let came_to = if out_of_time {
        Some(ledger.phone_message_taken_back(chat, number))
    } else {
        ledger.phone_message_looked_at(chat, number)
    };
    if came_to == Some(PhoneMessage::TakenBack)
        && let Some(Sent { chat, run, entry }) = sent
    {
        ledger.keep_turns(|turns| turns.not_sent(*chat, run, *entry));
    }
    came_to
}

/// **What the person said to chat `chat`, read by its own hook to hand it over**: each phone's
/// message among it reads as delivered from here, in the hold that makes it one no longer taken
/// back, and no other does.
pub(crate) fn read_from_person(held: &Held, chat: u32) -> Vec<PersonSaid> {
    let mut ledger = held.tasks().ledger();
    let said = ledger.talk.read_from_person(chat);
    let from_a_phone: Vec<u32> = said
        .iter()
        .filter(|one| matches!(one, PersonSaid::FromAPhone { .. }))
        .map(PersonSaid::number)
        .collect();
    ledger.keep_turns(|turns| turns.phone_read(chat, &from_a_phone));
    said
}

/// **Chat `chat` is about to be typed `line`**, purlis's own: kept as waiting before anything is
/// typed, so the turn it begins finds it. Answers what takes it back.
pub(crate) fn sent(held: &Held, chat: u32, line: &str) -> Option<Sent> {
    let run = held.chats().run_of(chat)?;
    let message = Masked::sent(line.to_owned(), SentBy::Purlis, None);
    let mut entry = None;
    held.tasks().ledger().keep_turns(|turns| {
        entry = turns.sent(chat, &run, now(), message, None);
    });
    entry.map(|entry| Sent { chat, run, entry })
}

/// What was kept as `sent` never reached its chat.
pub(crate) fn not_sent(held: &Held, sent: Option<Sent>) {
    if let Some(Sent { chat, run, entry }) = sent {
        held.tasks()
            .ledger()
            .keep_turns(|turns| turns.not_sent(chat, &run, entry));
    }
}

/// **The permission asks the project holds changed**: each new one is kept, and each kept that
/// neither waits nor can still be answered late has ended.
///
/// **What it holds now is read here, one teller at a time**: tellers run on many threads and in
/// any order, so what one read before it got here could be older than what another has kept, and
/// would end an ask still open or bring back one that is over. **What is not over is one take**
/// ([`HookAsks::not_over`]), so an ask that lapses as this reads has not ended.
///
/// **An ask's line counts as cut unless it says its action word for word**: it was cut to its
/// width and its white space collapsed before it came, so a value remembered later may not be
/// found in it.
///
/// [`HookAsks::not_over`]: purlis_core::harness::hooked::HookAsks::not_over
pub(crate) fn asks_waiting(held: &Held) {
    let _one_at_a_time = held
        .tasks()
        .feeding_asks()
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let asks = held.hooks().asks();
    let shown: Vec<_> = asks
        .pending(std::time::Instant::now())
        .into_iter()
        .filter_map(|raised| {
            // One answered since is held no more, so nothing says what its line was cut under.
            let under = asks.summed_under(&raised.id).unwrap_or_default();
            let in_full = shown_in_full(&raised.ask).then(|| raised.ask.summary.clone());
            let one = crate::asking::permission(raised)?;
            let run = held.chats().run_of(one.session)?;
            let word_for_word = in_full.is_some_and(|said| said.as_str() == one.says);
            let kind = Kind::Ask {
                ask: one.ask.clone(),
                title: one.says,
                outcome: None,
            };
            let words = if word_for_word {
                Masked::of(kind)
            } else {
                Masked::already_cut(kind, under)
            };
            Some((one.session, one.ask, run, words))
        })
        .collect();
    let not_over: Vec<String> = asks
        .not_over(std::time::Instant::now())
        .iter()
        .map(ToString::to_string)
        .collect();
    let gone = Masked::ask_ended(NO_LONGER_WAITS);
    held.tasks().ledger().keep_turns(|turns| {
        for (chat, ask, run, words) in shown {
            turns.asked(chat, &run, now(), &ask, words);
        }
        turns.asks_no_longer_wait(
            |_, ask| ask == QUESTION || not_over.iter().any(|one| one == ask),
            &gone,
        );
    });
}

/// Chat `chat`'s ask `ask` was answered with, or ended as, `outcome`.
pub(crate) fn ask_ended(held: &Held, chat: u32, ask: &str, outcome: &str) {
    let outcome = Masked::ask_ended(outcome);
    held.tasks()
        .ledger()
        .keep_turns(|turns| turns.ask_ended(chat, ask, &outcome));
}

/// The task `task` started: an entry of the chat that dispatched it.
pub(crate) fn task_started(held: &Held, task: u32) {
    let Some(from) = held
        .chats()
        .handed_from(task)
        .filter(|from| from.mode == Mode::Task)
    else {
        return;
    };
    let name = held.chats().shown_name(task).unwrap_or_default();
    let kind = Kind::Task {
        chat: task,
        name,
        ended: None,
    };
    keep(held, from.chat, kind, false);
}

/// Task `task` sent chat `asker` its `report`: its outcome, and its first line, but for a report made
/// from what an earlier run said last ([`said_in_its_run`]).
pub(crate) fn task_reported(
    held: &Held,
    task: u32,
    asker: u32,
    report: &purlis_core::handback::Handback,
) {
    let outcome = report
        .task
        .as_ref()
        .map_or("reported", |task| task.outcome.word());
    let ended = if said_in_its_run(held, task, report) {
        Masked::task_reported(outcome.to_owned(), &report.summary)
    } else {
        Masked::task_ended(TaskEnded {
            outcome: outcome.to_owned(),
            says: None,
        })
    };
    held.tasks()
        .ledger()
        .keep_turns(|turns| turns.task_ended(asker, task, &ended));
}

/// **Whether what `report` says was said in the run task `task` is in now.** A report purlis made
/// from the task's last message is only where this process heard that message since the task's
/// start: a chat started again keeps what its earlier run said last, which is no report of the new
/// one. Any other report is sent by the run itself, and
/// [`handback::NOTHING_SAID`] is purlis's own words.
fn said_in_its_run(held: &Held, task: u32, report: &handback::Handback) -> bool {
    let from_last = report
        .task
        .as_ref()
        .is_some_and(|task| task.outcome == handback::Outcome::LastMessage);
    if !from_last || report.summary == handback::NOTHING_SAID {
        return true;
    }
    // Read before the ledger is taken, so no lock of the chats is taken under it.
    let Some(since) = held.chats().started_here_at(task) else {
        return false;
    };
    let mut ledger = held.tasks().ledger();
    ledger.last_said_since(task, since) == Some(report.summary.as_str())
}

/// Task `task` of chat `asker` closed, whether or not it reported.
pub(crate) fn task_closed(held: &Held, task: u32, asker: u32) {
    let closed = Masked::task_ended(TaskEnded {
        outcome: CLOSED.to_owned(),
        says: None,
    });
    held.tasks()
        .ledger()
        .keep_turns(|turns| turns.task_closed(asker, task, &closed));
}

/// Task `old` was started again as `new`.
pub(crate) fn task_followed(held: &Held, old: u32, new: u32) {
    held.tasks()
        .ledger()
        .keep_turns(|turns| turns.task_followed(old, new));
}
