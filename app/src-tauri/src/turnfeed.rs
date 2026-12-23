// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What feeds a chat's turn record from the window** (ADR 0138, #10244): each thing the window
//! hears of a chat's run, or does for it, kept as an entry of
//! [`purlis_core::dispatched::turns::Turns`], for a phone to read as a conversation later.
//!
//! | Entry | From |
//! |---|---|
//! | A prompt | its `UserPromptSubmit` hook's own line, before the report that begins the turn |
//! | A command run | its tool's post hook |
//! | The final message | its `Stop` hook: the last text of the turn, as the harness hands it |
//! | A message sent | a phone's, and purlis's own line, waiting until the next turn begins |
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

use purlis_core::dispatched::turns::{Kind, Masked, SentBy, TaskEnded, Turns};
use purlis_core::handback;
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

fn now() -> u64 {
    crate::sandboxing::now_secs()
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
            let kind = Kind::Asked { text: text.clone() };
            let prompt = Masked::may_be_cut(kind, Output::may_be_cut(text));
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

/// **Chat `chat` is about to be sent `text`** by `by`: kept as waiting before anything is typed,
/// so the turn it begins finds it. Answers what takes it back.
pub(crate) fn sent(held: &Held, chat: u32, text: &str, by: SentBy) -> Option<Sent> {
    let run = held.chats().run_of(chat)?;
    let message = Masked::sent(text.to_owned(), by);
    let mut entry = None;
    held.tasks().ledger().keep_turns(|turns| {
        entry = turns.sent(chat, &run, now(), message);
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
/// would end an ask still open or bring back one that is over.
pub(crate) fn asks_waiting(held: &Held) {
    let _one_at_a_time = held
        .tasks()
        .feeding_asks()
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let asking = held.asks();
    let shown: Vec<_> = asking
        .asks
        .iter()
        .filter_map(|one| {
            let run = held.chats().run_of(one.session)?;
            let kind = Kind::Ask {
                ask: one.ask.clone(),
                title: one.says.clone(),
                outcome: None,
            };
            Some((one, run, Masked::of(kind)))
        })
        .collect();
    let lapsed: Vec<String> = held
        .hooks()
        .asks()
        .lapsed(std::time::Instant::now())
        .into_iter()
        .map(|lapsed| lapsed.raised.id.to_string())
        .collect();
    let gone = Masked::ask_ended(NO_LONGER_WAITS);
    held.tasks().ledger().keep_turns(|turns| {
        for (one, run, words) in shown {
            turns.asked(one.session, &run, now(), &one.ask, words);
        }
        turns.asks_no_longer_wait(
            |chat, ask| {
                ask == QUESTION
                    || asking
                        .asks
                        .iter()
                        .any(|one| one.session == chat && one.ask == ask)
                    || lapsed.iter().any(|one| one == ask)
            },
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

/// Task `task` sent chat `asker` its `report`: its outcome, and its first line where a phone may
/// read the task itself, in the run it is in now. The line is the task's words, so whether a phone
/// may read the chat that asked says nothing about it.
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
    let how = held.chats().how_it_runs_for_a_phone(task);
    let says = crate::phonereads::may_show(how.as_ref())
        // Masked whole before its first line is taken, so a value of several lines is found.
        .then(|| purlis_core::secrets::forphone::masked_for_a_phone(&report.summary))
        .flatten()
        .and_then(|text| {
            text.lines()
                .map(str::trim)
                .find(|line| !line.is_empty())
                .map(str::to_owned)
        });
    let ended = Masked::task_ended(TaskEnded {
        outcome: outcome.to_owned(),
        says,
    });
    held.tasks()
        .ledger()
        .keep_turns(|turns| turns.task_ended(asker, task, &ended));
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
