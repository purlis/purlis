// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! `purlis dispatch` — start a persona chat on a task, and send a task's report back (#1436).
//!
//! ```text
//! purlis dispatch --name "<task>" [--to <persona>] [--profile <profile>]
//!                 [--in workspace:<name> | --in worktree] [--long] <<'BRIEF'
//! <the brief>
//! BRIEF
//!
//! purlis dispatch report --outcome done|blocked|failed [--changed "<what changed>"] "<text>"
//!
//! purlis dispatch --name "<task>" --wait [--timeout <seconds>] <<'BRIEF' …
//! purlis dispatch wait <chat> [--timeout <seconds>]
//! purlis dispatch list
//! purlis dispatch read <chat>
//! purlis dispatch close <chat>
//! purlis dispatch cancel <chat>
//!
//! purlis dispatch tell <chat> "<text>"        (the asking chat, to a task still working)
//! purlis dispatch tell --all "<text>"         (the asking chat, to every task still working)
//! purlis dispatch answer <chat> "<text>"      (the asking chat, to a task's question)
//! purlis dispatch note "<text>"               (a task, to its asking chat)
//! purlis dispatch note --ack <n> ["<text>"]   (a task, acknowledging instruction n)
//! purlis dispatch ask "<question>"            (a task, to its asking chat; it waits)
//! ```
//!
//! A dispatch is one chat starting another, which runs as a persona for its whole life
//! (ADR 0090, #1434). This command is the asking chat's half of a **task**: it hands the app the
//! persona, the task's name and the brief, and the app decides
//! ([`purlis_core::dispatchdecision`]) and starts the chat. The `dispatch` chat tool runs the
//! same two functions ([`send`], [`report`]), so the command and the tool cannot answer one
//! request two ways.
//!
//! **It rides the handoff's road**: a ticket for this chat, then the ask that spends it, on one
//! connection of the chat's hook socket ([`crate::handoff::ticketed`]); the stamp the new chat
//! opens with; and the report, which is the handoff's own report ask with a task's outcome on
//! it. What differs is who writes the facts. A handoff stamps its own message and the app
//! checks it; here the request says nothing about the chat that asks but its number, and the
//! app writes the stamp from its own record ([`purlis_core::hookwire::DispatchAsk`]).
//!
//! **Asking after a task** (#1441): `--wait` and `wait` hold the command until the task's report
//! lands, and print the report as the next turn would have been handed it; `list` prints the
//! tasks this chat dispatched; `read` prints what one said last and the commands it ran, as its
//! harness handed them to purlis (#1981); `cancel` ends one's turn and asks it for a short
//! report. Each is
//! one ask on the chat's hook socket with no ticket, which names a chat by the app's number
//! for it. Whether that chat is this chat's task is the app's record, never anything said here
//! ([`purlis_core::dispatched`]).
//!
//! **A task always reports back** (#1981): a task whose turn ends without its report is asked
//! for it once, in purlis's own line, and a turn that then ends without one too gets **a report
//! purlis made from its last message**, sent by the app in its place. A `tell` to a task at rest
//! starts its turn at once. Both are the app's ([`purlis_core::dispatched::Ledger`]).
//!
//! **Messages** (#1442): `tell` and `answer` go down, to a task this chat dispatched; `note`
//! and `ask` go up, and name nobody, because the chat they go to is the one the app recorded as
//! this chat's asker. Each is one ask with no ticket. Who may send to whom, the limit a minute
//! and the text's bounds are the app's to judge ([`purlis_core::dispatchtalk`]); the text is
//! checked here too, so an empty or oversized one is refused before anything is asked.
//!
//! **A message outlasts an app that does not answer** (#3902): it is queued first, durable,
//! where this process may write purlis's queue ([`purlis_core::dispatchqueue`]), and the app is
//! then asked to deliver it. An app that does not answer leaves it queued, and delivers it, in
//! order and once, when it next hears from this chat; the sender is told it is queued, not yet
//! delivered, and `list` shows where it stands. A sandbox that keeps this process from the
//! queue leaves the live ask alone, and a failure of it is said as nothing queued.
//!
//! **One instruction to every task, and who took it in** (#3904): `tell --all` sends one
//! follow-up to every task of this chat still working, numbered; a task acknowledges it with
//! `note --ack <n>`, and `list` says which tasks have.
//!
//! **Nothing here decides.** The checks in front of the ask are the ones that need no app: a
//! name purlis would draw, a brief that is there and carries no secret, a persona this project
//! defines. The persona is asked again by the app, with everything else.

use crate::clierror::CliError;
use std::io::{IsTerminal, Read};
use std::process::ExitCode;

use purlis_core::dispatchdecision::{self, Persona, Refused};
use purlis_core::dispatched::{self, Answered, Asked, Reply, Waited, What};
use purlis_core::dispatchqueue::Queued;
use purlis_core::dispatchtalk::{self, Kind, Message};
use purlis_core::handback::Outcome;
use purlis_core::handoff;
use purlis_core::hookwire::{Answer, Ask, DispatchAsk, ReportBack, TaskReport};
use purlis_core::tui::Markup;

use crate::handoff::Ticketed;
use crate::voice;

/// What `purlis dispatch`'s own lines start with.
const SAYS: &str = "purlis dispatch:";

/// What `purlis dispatch report`'s own lines start with.
const REPORT_SAYS: &str = "purlis dispatch report:";

/// What every refusal ends with: a dispatch that did not start a chat says so.
const NOTHING: &str = "Nothing was started.";

/// How to pass a brief, said by every refusal about one.
const HEREDOC: &str = "Pass the brief as a quoted heredoc in the same call:\n  purlis dispatch \
                       --name \"<task>\" <<'BRIEF'\n  <the brief>\n  BRIEF";

#[derive(clap::Subcommand, Debug)]
pub enum DispatchCommand {
    /// Send this task's one report back to the chat that dispatched it: how it ended, what
    /// you did and found, and what changed. Write your session record first; purlis adds its
    /// path. The chat that asked reads the report on its next turn. A turn that ends without
    /// one is asked for it once; if the next turn ends without one too, purlis sends your last
    /// message in its place, marked as a report purlis made from its last message.
    Report {
        /// What you did and what you found, in a few lines.
        text: String,
        /// How the task ended: done, blocked or failed.
        #[arg(long)]
        outcome: String,
        /// What changed: files, commits, a branch. A few lines at most.
        #[arg(long)]
        changed: Option<String>,
    },
    /// Wait for the report of a task this chat dispatched, and print it. `purlis dispatch
    /// list` shows each task's chat number. A wait that runs out says the task is still
    /// running; its report reaches this chat when it lands all the same.
    Wait {
        /// The task's chat, by its number in `purlis dispatch list`.
        chat: u32,
        /// How long to wait, in seconds (default 100, at most 540).
        #[arg(long)]
        timeout: Option<u32>,
    },
    /// List the tasks this chat dispatched: each one's chat number, name, persona, where it
    /// works, its state and how long ago it started. A task ends at its report, and stays
    /// listed as finished until its row is cleared or this chat ends.
    List,
    /// Read what a task this chat dispatched said last and the commands it ran, with their
    /// exit codes, as its harness handed them to purlis: quoted as data, credential shapes
    /// masked. Only a task this chat dispatched can be read by it; the whole conversation is
    /// the person's, to read in the window.
    Read {
        /// The task's chat, by its number in `purlis dispatch list`.
        chat: u32,
    },
    /// Close a finished task this chat dispatched: its finished row goes, and a task kept open
    /// after its report has its program ended. Refused for a task that has not reported, one
    /// in a turn, and one the person typed in. `purlis dispatch list` shows each task's state.
    Close {
        /// The task's chat, by its number in `purlis dispatch list`.
        chat: u32,
    },
    /// Cancel a task this chat dispatched: its turn is ended and it is asked for one short
    /// report of what it did, which arrives with the outcome `cancelled`. Only a task this
    /// chat dispatched can be cancelled by it, and not one the person typed in: that one is
    /// theirs. A task that reported while its program still runs can be cancelled too. A task
    /// of this chat's that waits on a question about running without the sandbox has no chat
    /// yet: `--waiting <number>` cancels it by the number its row gives it, and it never starts.
    Cancel {
        /// The task's chat, by its number in `purlis dispatch list`.
        #[arg(required_unless_present = "waiting", conflicts_with = "waiting")]
        chat: Option<u32>,
        /// A task of this chat's waiting on a question about the sandbox, by the number its row
        /// in `purlis dispatch list` gives it.
        #[arg(long)]
        waiting: Option<u32>,
    },
    /// Send a follow-up to a task this chat dispatched that is still working, quoted as data
    /// from this chat: `tell <chat> "<text>"`, or `tell --all "<text>"` for every task still
    /// working. A task at rest is started on it at once; one mid-turn reads it when that turn
    /// ends. A task that reported while its program still runs is told too. Refused, with the
    /// task's state, once its program has ended. Each follow-up is an instruction with a
    /// number, which a task acknowledges with `note --ack <number>`; `list` shows which tasks
    /// have. Where the app does not answer, it is queued and delivered when it does.
    Tell {
        /// Send it to every task of this chat that is still working.
        #[arg(long)]
        all: bool,
        /// The task's chat, by its number in `purlis dispatch list` (not with --all), then what
        /// to add or correct, in a few lines.
        #[arg(num_args = 1..=2, required = true, value_name = "CHAT> <TEXT")]
        words: Vec<String>,
    },
    /// Answer the question a task this chat dispatched asked it. Only a question that task
    /// asked this chat can be answered: one it put to the person is the person's.
    Answer {
        /// The task's chat, by its number in `purlis dispatch list`.
        chat: u32,
        /// The answer, in a few lines.
        text: String,
    },
    /// Pass the question a task this chat dispatched asked it on to the person, in the task's
    /// own words: for what only they should answer.
    PassOn {
        /// The task's chat, by its number in `purlis dispatch list`.
        chat: u32,
        /// This chat's own context for the person, on one line, shown as its note.
        #[arg(long)]
        note: Option<String>,
    },
    /// From a dispatched task: send the chat that asked a progress note. It reads it on its
    /// next turn, and nothing waits on it. With `--ack <number>`, it acknowledges that
    /// instruction of the asking chat's, and the text may be left out. With `--waiting` and
    /// `--until`, it says what this task waits on and for how long: no quiet note is made of it
    /// before then, and the text may be left out.
    Note {
        /// The number of an instruction (a follow-up) of the asking chat's this task has taken in.
        #[arg(long)]
        ack: Option<u32>,
        /// What this task waits on, on one line, such as `ci run 12345`.
        #[arg(long, requires = "until")]
        waiting: Option<String>,
        /// For how long, as a whole number of s, m or h, such as `45m` (at most 2h).
        #[arg(long, requires = "waiting")]
        until: Option<String>,
        /// Where the task has got to, in a few lines.
        text: Option<String>,
    },
    /// From a dispatched task: ask a question, and wait for its answer. It goes to the chat
    /// that asked, which answers it or passes it on to the person.
    Ask {
        /// The question, in a few lines.
        question: String,
        /// How long to wait for the answer, in seconds (default 100, at most 540).
        #[arg(long)]
        timeout: Option<u32>,
    },
}

/// What a dispatch may say besides whom it is to, its name and its brief.
#[derive(Debug, Clone, Copy, Default)]
pub struct Options<'a> {
    /// `--profile`: one of the project's harness profiles, and one of those the project
    /// lists for the persona where it lists any (#1509).
    pub profile: Option<&'a str>,
    /// `--in`: `here` (#9733), `worktree`, `workspace:<name>` (#1453), or `workspace:<name>:worktree` (#1472).
    pub place: Option<&'a str>,
    /// `--long`: a long-running task (#3905), whose notes are its heartbeat and which purlis
    /// never asks for a report.
    pub long: bool,
    /// `--pool` or `--this-machine` (#4536): where the new chat runs.
    pub runs_on: RunsOn<'a>,
}

/// **Where a dispatch asks its chat to run** (#4536), as the command was told: neither follows
/// the target workspace's and its project's own.
#[derive(Debug, Clone, Copy, Default)]
pub struct RunsOn<'a> {
    pub pool: Option<&'a str>,
    pub this_machine: bool,
}

/// `--pool` and `--this-machine` as the app will read them, in one word, or the refusal: said
/// before a brief is read. Whether this machine keeps the pool is the app's to say.
fn runs_where(runs_on: RunsOn<'_>) -> Result<Option<String>, String> {
    use purlis_core::machine::StartChoice;
    match (runs_on.pool.map(str::trim), runs_on.this_machine) {
        (Some(_), true) => Err(format!(
            "{SAYS} --pool and --this-machine name two places. Give one. {NOTHING}"
        )),
        (Some(pool), false) => {
            purlis_core::runners::usable_pool_name(pool)
                .map_err(|why| format!("{SAYS} {why}. {NOTHING}"))?;
            Ok(Some(StartChoice::Pool(pool.to_owned()).word()))
        }
        (None, true) => Ok(Some(StartChoice::ThisMachine.word())),
        (None, false) => Ok(None),
    }
}

/// `purlis dispatch --name <task> [--to <persona>] [--profile <profile>] [--in <where>]
/// [--wait]`, with the brief on stdin. `waits` is how long to wait for the report, in seconds,
/// where the command was told to wait.
pub fn dispatch(
    here: &crate::Here,
    to: Option<&str>,
    name: Option<&str>,
    options: &Options<'_>,
    waits: Option<u32>,
) -> ExitCode {
    let Some(name) = name else {
        voice::err(format!(
            "{SAYS} a task needs a name, which the new chat is called and listed under: add \
             --name \"<task>\". {NOTHING}"
        ));
        return ExitCode::FAILURE;
    };
    // The name and the persona are asked before the read: neither needs the brief, and a
    // refusal that waited for stdin would wait on a terminal.
    if let Err(why) = checked(here, to, name)
        .and_then(|_| placed(options.place))
        .and_then(|_| runs_where(options.runs_on))
    {
        voice::err(refusal(why));
        return ExitCode::FAILURE;
    }
    let brief = match read_brief() {
        Ok(brief) => brief,
        Err(why) => {
            voice::err(refusal(why));
            return ExitCode::FAILURE;
        }
    };
    said(send(here, to, name, &brief, options, waits).map_err(CliError::from))
}

/// A refusal as said: the sentence escaped as one line, and [`HEREDOC`], purlis's own lines,
/// as written after it (SK-54).
fn refusal(why: String) -> Markup {
    match why.strip_suffix(HEREDOC) {
        Some(head) => Markup::new().text(head).own(HEREDOC),
        None => why.into(),
    }
}

/// `--in` as the app will read it, or the refusal: one of its words, said before a brief
/// is read. Whether the workspace is there, and whether this chat works in a repo a worktree
/// can be cut from, are the app's to say, from its own record of this chat.
fn placed(place: Option<&str>) -> Result<Option<String>, String> {
    let asked = purlis_core::dispatchplace::asked(place)
        .map_err(|refused| format!("{SAYS} {} {NOTHING}", refused.say()))?;
    Ok(asked.map(|_| place.unwrap_or_default().trim().to_owned()))
}

/// Prints what a dispatch or a report answered: `Ok` on stdout, `Err` on stderr as a refusal, or as
/// an internal failure where it is one ([`CliError::exit`]).
fn said(answered: Result<String, CliError>) -> ExitCode {
    match answered.map_err(CliError::refused) {
        Ok(said) => {
            println!("{said}");
            ExitCode::SUCCESS
        }
        Err(Ok(why)) => {
            voice::err(refusal(why));
            ExitCode::FAILURE
        }
        Err(Err(internal)) => internal.exit(),
    }
}

/// The task's name as purlis will draw it, and the persona as this project defines it: the
/// two questions answered without the brief.
fn checked(here: &crate::Here, to: Option<&str>, name: &str) -> Result<String, String> {
    // A task's own rule: a chat's name, not empty, and none of the marks purlis's own lines
    // are written with. The app holds it to the same rule again.
    let name = dispatchdecision::task_name(name)
        .map_err(|why| format!("{SAYS} --name: {why} {NOTHING}"))?;
    // The app asks this again, with everything else it decides. Asked here too so a persona
    // that is not there is said before a brief is read, in the decision's own sentence.
    if let Some(to) = to {
        let refused = match dispatchdecision::persona_in(here.plane.root(), to) {
            Persona::Unknown(name) => Some(Refused::NoPersona(name.to_owned())),
            Persona::Draft(name) => Some(Refused::Draft(name.to_owned())),
            Persona::Defined(_) | Persona::None => None,
        };
        if let Some(refused) = refused {
            return Err(format!("{SAYS} {} {NOTHING}", refused.say()));
        }
    }
    Ok(name)
}

/// Dispatches the task `name` with `brief` to `to` (this chat's own persona when none is
/// named): what the command prints and the `dispatch` tool answers, or the refusal.
///
/// Every check a caller could skip is made here, so the tool, which reads no stdin, is held to
/// exactly what the command is.
///
/// With `waits`, the answer goes on to the task's report, or to where the task stands once
/// that many seconds have passed ([`wait`]): a dispatch and its result in one call (#1441).
pub fn send(
    here: &crate::Here,
    to: Option<&str>,
    name: &str,
    brief: &str,
    options: &Options<'_>,
    waits: Option<u32>,
) -> Result<String, String> {
    let name = checked(here, to, name)?;
    let place = placed(options.place)?;
    let runs_on = runs_where(options.runs_on)?;
    if !brief
        .split(purlis_core::memstore::is_python_space)
        .any(|word| !word.is_empty())
    {
        return Err(format!("{SAYS} the brief is empty. {NOTHING} {HEREDOC}"));
    }
    // The leak guard's own classifier, as a handoff's brief is held to (#1315). The KIND,
    // never the matched text.
    if let Some(kind) = purlis_core::secretshape::kind_as_read(None, brief) {
        return Err(format!(
            "{SAYS} the brief looks like it carries a secret ({kind}). {NOTHING} A brief \
             travels to the new chat as a command-line argument any local process can read \
             while the harness starts, so it never carries a secret. Name where the credential \
             lives instead of pasting it, as the whole value on its line: `vault:<vault>/<key>`."
        ));
    }
    // Measured as the new chat is sent it: under the app's two lines, with the longest name a
    // chat can have standing in for the one the app will write. The app measures again.
    let longest = "x".repeat(purlis_core::reopen::MOST_LABEL);
    let sent = handoff::task_message(
        &longest,
        &here.place(None),
        jiff::Zoned::now().datetime(),
        brief,
    );
    if let Some(bad) = handoff::bad_message(&sent) {
        return Err(format!(
            "{SAYS} {} The brief is {} bytes.",
            bad.say(),
            brief.len()
        ));
    }

    let Some(chat) = crate::handoff::names_an_app()
        .then(|| purlis_core::envvar::var(purlis_core::hookwire::CHAT_ENV))
        .flatten()
        .and_then(|chat| chat.parse::<u32>().ok())
    else {
        return Err(no_app());
    };
    let profile = options
        .profile
        .map(str::trim)
        .filter(|profile| !profile.is_empty())
        .map(str::to_owned);
    // **One token for this dispatch** (#8264): the same each time it is asked, here or by a
    // dispatch run again, so the app starts its task once.
    let start = purlis_core::dispatchstart::token(&purlis_core::dispatchstart::Asked {
        chat,
        to,
        name: &name,
        brief,
        profile: profile.as_deref(),
        place: place.as_deref(),
        long: options.long,
        runs_on: runs_on.as_deref(),
    });
    let mut dispatch = DispatchAsk {
        chat,
        to: to.map(str::to_owned),
        name: name.clone(),
        brief: brief.to_owned(),
        profile,
        place,
        ticket: String::new(),
        long: options.long,
        runs_on,
        start: Some(start),
    };
    // A worktree is cut before the chat starts: a checkout, which on a large repo takes far
    // longer than a start alone, and from a workspace's folder a question to the remote too.
    let persona = to.map(str::to_owned).or_else(|| here.active_persona(None));
    let cuts_a_worktree = may_cut_a_worktree(here.plane.root(), options.place, persona.as_deref());
    let within = if cuts_a_worktree {
        A_WORKTREE_TAKES_AT_MOST
    } else {
        crate::handoff::AN_OPEN_TAKES_AT_MOST
    };
    // **Asked until the app answers** (#8264): each try on a ticket of its own, since a ticket
    // is bound to the connection it was minted on, and every try with the one start token.
    let patience = patience(Patience {
        each: within,
        total: within + A_START_IS_ASKED_AGAIN_FOR,
    });
    let mut this_try = 0;
    let (asked, tries) = tried(patience, |within| {
        this_try += 1;
        // An app whose socket is gone is not busy: nothing listens, so nothing started by this
        // try, though an earlier try's may have.
        if !its_socket_is_there() {
            return Err(Failed::Refused(if this_try > 1 {
                gone_on_a_later_try()
            } else {
                no_app()
            }));
        }
        let mut asking = match crate::handoff::ticketed_within(
            crate::handoff::A_BUSY_APP_TAKES_AT_MOST.min(within),
        ) {
            Ticketed::Yes(asking, _, ticket) => {
                dispatch.ticket = ticket;
                asking
            }
            Ticketed::Refused(why) => {
                return Err(Failed::Refused(refused_on_try(&why, this_try)));
            }
            Ticketed::NoApp => return Err(Failed::NoAnswer(Silence::NotReached)),
        };
        asking
            .ask(&Ask::Dispatch(Box::new(dispatch.clone())), within)
            .map_err(|err| Failed::NoAnswer(silence_of(&err, within)))
    });
    match asked {
        Ok(Answer::Dispatched {
            chat,
            name,
            persona,
            note,
            works,
        }) => {
            let who = match persona {
                Some(persona) => format!(" as {}", purlis_core::personas::one_line(&persona)),
                None => String::new(),
            };
            // What the app has to say about how it was started: today, that it runs on this
            // chat's profile because its persona's own is not offered here (D-1445-8).
            // Whole, never cut ([`whole`]): since #1453 it can say more than one thing (a
            // default worktree that gave way, a clone whose uncommitted changes stayed behind).
            let note = match note {
                Some(note) => format!(" Note: {}.", whole(&note)),
                None => String::new(),
            };
            // Where it works, in the app's words: another workspace, or a worktree of its own
            // with the branch purlis cut (#1453). The app says nothing where it is this
            // chat's folder.
            let works = match works {
                Some(works) => whole(&works),
                None => "in this chat's folder".to_owned(),
            };
            let name = purlis_core::personas::one_line(&name);
            let Some(within) = waits else {
                return Ok(format!(
                    "{SAYS} started '{name}'{who} (chat {chat}). It works {works}, and its \
                     report reaches this chat as context on its next turn.{note}"
                ));
            };
            // The chat is running either way: what the wait says is added to that, never
            // instead of it, so a wait that fails still leaves the chat's number said.
            let waited = wait(chat, Some(within)).unwrap_or_else(|failed| {
                failed
                    .refused()
                    .unwrap_or_else(|internal| internal.to_string())
            });
            Ok(format!(
                "{SAYS} started '{name}'{who} (chat {chat}), {works}.{note}\n{waited}"
            ))
        }
        // Let through, and still being started (#10245): said as that, never as started.
        Ok(Answer::Starting {
            chat,
            name,
            persona,
        }) => {
            let said = still_starting(chat, persona.as_deref(), &name);
            let Some(within) = waits else {
                return Ok(said);
            };
            // Its start goes on whatever the wait says, as for one that has started.
            let waited = wait(chat, Some(within)).unwrap_or_else(|failed| {
                failed
                    .refused()
                    .unwrap_or_else(|internal| internal.to_string())
            });
            Ok(format!("{said}\n{waited}"))
        }
        // Held, not refused: the dispatch is accepted and waits on the person, so this is not
        // a failure and is not said as one.
        // Held because this chat runs on a pool, whatever the persona (#4148).
        Ok(Answer::NeedsGrant {
            waiting: None,
            held_by: Some(pool),
            ..
        }) => Ok(held_on_a_pool(&pool, &name)),
        Ok(Answer::NeedsGrant {
            from,
            to,
            waiting: None,
            held_by: None,
        }) => Ok(held_for_the_person(from.as_deref(), &to, &name)),
        Ok(Answer::HeldToMove { runs_on, .. }) => Ok(held_to_move(&runs_on, &name)),
        // Held, not refused: the person is asked whether this chat's tasks run without the
        // sandbox, as it does (#7612).
        Ok(Answer::HeldForTheSandbox { to }) => Ok(held_for_the_sandbox(&to, &name)),
        // Not held: the person is already being asked about this pair for another task, and
        // this one was dropped. Nothing of it will start, so it is a refusal.
        Ok(Answer::NeedsGrant {
            from,
            to,
            waiting: Some(first),
            ..
        }) => Err(not_held(from.as_deref(), &to, &name, &first)),
        // Held, not refused: every check let it through, and it waits on this machine's memory
        // (#1467). Not a failure either.
        Ok(Answer::WaitingOnMemory { to }) => Ok(waiting_on_memory(to.as_deref(), &name)),
        // Held, not refused: it starts by itself once its disk has room (#8208).
        Ok(Answer::WaitingForDisk {
            chat,
            name,
            persona,
        }) => {
            let said = waiting_for_disk(chat, persona.as_deref(), &name);
            let Some(within) = waits else {
                return Ok(said);
            };
            // It waits on whatever the wait says, as one still starting does.
            let waited = wait(chat, Some(within)).unwrap_or_else(|failed| {
                failed
                    .refused()
                    .unwrap_or_else(|internal| internal.to_string())
            });
            Ok(format!("{said}\n{waited}"))
        }
        Ok(Answer::No { why }) => Err(refused_on_try(&why, tries)),
        Ok(
            Answer::Ticket { .. }
            | Answer::Opened { .. }
            | Answer::Reported { .. }
            | Answer::Finished { .. }
            | Answer::Browsed { .. }
            | Answer::Previewed { .. }
            | Answer::Attended { .. }
            | Answer::Policy { .. }
            | Answer::RemoteRefs { .. }
            | Answer::MergeHeld { .. }
            | Answer::Recorded { .. }
            | Answer::Written { .. }
            | Answer::Said { .. }
            | Answer::Alive { .. }
            | Answer::Drafted { .. }
            | Answer::Vaults { .. }
            | Answer::Keys { .. }
            | Answer::Secret(_)
            | Answer::Working(_)
            | Answer::Chats { .. }
            | Answer::Prerequisites { .. }
            | Answer::PoolStatus(_)
            | Answer::PoolStandings(_)
            | Answer::EndedForMemory { .. }
            | Answer::Pointed { .. }
            | Answer::Task(_),
        ) => Err(no_answer(&name, cuts_a_worktree, tries)),
        Err(Failed::Refused(why)) => Err(why),
        Err(Failed::NoAnswer(_)) => Err(no_answer(&name, cuts_a_worktree, tries)),
    }
}

/// Whether the app may cut a worktree for this dispatch, and so is given the longer wait
/// ([`A_WORKTREE_TAKES_AT_MOST`]): `--in worktree` or `--in worktree:<repo>`, or no `--in` to
/// a persona whose definition says `dispatch-isolation: worktree` (#3903), whose cut asks the
/// remote for its default branch where the asking chat stands in a workspace's own folder.
pub(crate) fn may_cut_a_worktree(
    root: &std::path::Path,
    place: Option<&str>,
    persona: Option<&str>,
) -> bool {
    use purlis_core::dispatchplace::{Where, asked, isolates};
    match asked(place) {
        Ok(Some(Where::Worktree(_) | Where::WorktreeThere { .. } | Where::WorktreeOn { .. })) => {
            true
        }
        Ok(None) => persona.is_some_and(|persona| isolates(root, persona)),
        Ok(Some(Where::Here | Where::Workspace(_))) | Err(_) => false,
    }
}

/// How long the app has to answer a dispatch that cuts a worktree: a checkout of the repo,
/// then the chat's start. Still a bound, for the reason every wait here is one.
pub(crate) const A_WORKTREE_TAKES_AT_MOST: std::time::Duration =
    std::time::Duration::from_secs(120);

/// What a chat is told where the app did not answer in time, after `tries` tries. **It is not
/// told nothing started**: the app may still be cutting the worktree or starting the chat. It
/// is told that dispatching it again is safe (#8264, #7593): the same dispatch carries the same
/// start token ([`purlis_core::dispatchstart`]), so the app answers it with the task it started
/// and starts nothing more.
fn no_answer(task: &str, cuts_a_worktree: bool, tries: u32) -> String {
    let task = purlis_core::personas::one_line(task);
    let asked = if tries > 1 {
        format!(" purlis asked {tries} times, with one start token.")
    } else {
        String::new()
    };
    let again = format!(
        "To hear for certain, dispatch '{task}' again exactly as before (the same name, brief \
         and place) within {} minutes: if it started, the app answers with its task and starts \
         nothing more.",
        purlis_core::dispatchstart::KEPT_FOR.as_secs() / 60
    );
    if cuts_a_worktree {
        return format!(
            "{SAYS} the purlis app did not answer in time, so purlis cannot say yet whether the \
             chat started.{asked} Cutting a worktree of a large repo can take longer than this \
             command waits, and the chat may still start. {again}"
        );
    }
    format!(
        "{SAYS} the purlis app did not answer, so purlis cannot say yet whether the chat \
         started.{asked} {again}"
    )
}

/// The asking side of a pair, as a sentence names it.
fn who_asks(from: Option<&str>) -> String {
    match from {
        Some(from) => format!("'{}' chats", purlis_core::personas::one_line(from)),
        None => "this chat".to_owned(),
    }
}

/// What a chat is told where its dispatch waits on the person for a dispatch grant: nothing
/// has started, the person is being asked in the Inbox, and on this chat's pane when it is on
/// screen, and what happens next.
fn held_for_the_person(from: Option<&str>, to: &str, task: &str) -> String {
    let one = purlis_core::personas::one_line;
    format!(
        "{SAYS} held for the person. {} may not dispatch to '{}' yet, so the person is \
         being asked in the Inbox, and on this chat's pane when it is on screen, with this brief \
         in front of them. Nothing has started. If they allow it, '{}' starts then and its report \
         reaches this chat as context on a later turn; if they keep it blocked, this chat is told \
         on its next turn. Carry on with other work, and do not dispatch it again.",
        who_asks(from),
        one(to),
        one(task)
    )
}

/// What a chat is told where its task waits for the person's Approve because it names a place
/// to run other than its workspace's own (#4536).
fn held_to_move(runs_on: &str, task: &str) -> String {
    use purlis_core::machine::StartChoice;
    let one = purlis_core::personas::one_line;
    let place = match StartChoice::read(runs_on) {
        Some(StartChoice::Pool(pool)) => format!("on pool '{}'", one(&pool)),
        Some(StartChoice::ThisMachine) | None => "on this machine".to_owned(),
    };
    format!(
        "{SAYS} held for the person. It asks to run {place}, which is not where its workspace \
         runs its chats, so the person approves it in the window, with this brief in front of \
         them. Nothing has started. If they approve it, '{}' is decided then, and this chat is \
         told what became of it; if they refuse it, this chat is told on its next turn, and its \
         dispatches to run {place} are refused from then on without asking them. Carry on with \
         other work, and do not dispatch it again.",
        one(task)
    )
}

/// What a chat is told where its task waits for the person's answer on whether this chat's tasks
/// of `to` run without the sandbox, as it does (#7612 part 2).
fn held_for_the_sandbox(to: &str, task: &str) -> String {
    let one = purlis_core::personas::one_line;
    format!(
        "{SAYS} held for the person. This chat runs without the sandbox, so the person is asked \
         once, on this chat's pane and in the Inbox, whether its '{}' tasks run without the \
         sandbox too. Nothing has started. '{}' starts once they answer, without the sandbox or \
         in it, or in the sandbox if nobody has answered within {} minutes, and its report \
         reaches this chat as context on a later turn. Carry on with other work, and do not \
         dispatch it again.",
        one(to),
        one(task),
        purlis_core::sandbox::passon::WAITS_FOR.as_secs() / 60
    )
}

/// What a chat on pool `pool` is told where its task waits for the person's Approve (#4148).
fn held_on_a_pool(pool: &str, task: &str) -> String {
    let one = purlis_core::personas::one_line;
    format!(
        "{SAYS} held for the person. This chat runs on pool '{}', so the person approves what it \
         dispatches in the window, with this brief in front of them. Nothing has started. If \
         they approve it, '{}' is decided then, and this chat is told what became of it; if \
         they refuse it, this chat is told on its next turn. Carry on with other work, and do \
         not dispatch it again.",
        one(pool),
        one(task)
    )
}

/// What a chat is told where its task was let through and its start takes longer than this command
/// waits (#10245): its number, that it has not started yet, and that the rest is told to it.
fn still_starting(chat: u32, persona: Option<&str>, task: &str) -> String {
    let one = purlis_core::personas::one_line;
    let who = persona.map_or_else(String::new, |persona| format!(" as {}", one(persona)));
    format!(
        "{SAYS} '{}'{who} is being started (chat {chat}), and has not started yet. This chat is \
         told each stage, and then that it started or why it did not, as context on later turns; \
         `purlis dispatch list` says where it has got to. Its report reaches this chat as any \
         task's does. Carry on with other work, and do not dispatch it again.",
        one(task)
    )
}

/// What a chat is told where its task waits on this machine's memory (#1467): nothing has
/// started, it starts by itself once memory frees, and what it hears if it never does.
fn waiting_on_memory(to: Option<&str>, task: &str) -> String {
    let one = purlis_core::personas::one_line;
    let to = to.map_or_else(String::new, |to| format!(" as '{}'", one(to)));
    format!(
        "{SAYS} waiting on memory. This machine is short on memory, so '{}'{to} has not \
         started yet. It starts by itself once memory frees, held to the limits as they are \
         then, and its report reaches this chat as context on a later turn. If memory is still \
         short after {} minutes, nothing starts and this chat is told on its next turn. Carry \
         on with other work, and do not dispatch it again.",
        one(task),
        purlis_core::dispatchdecision::MEMORY_WAIT_MINUTES
    )
}

/// What a chat is told where its task waits for disk (#8208): its number, that nothing has started
/// yet, and that it starts by itself.
fn waiting_for_disk(chat: u32, persona: Option<&str>, task: &str) -> String {
    let one = purlis_core::personas::one_line;
    let who = persona.map_or_else(String::new, |persona| format!(" as {}", one(persona)));
    format!(
        "{SAYS} '{}'{who} is {} (chat {chat}), and has not started yet. It starts by itself once \
         the disk its folder goes on has room. `purlis dispatch wait {chat}` and `purlis dispatch \
         list` say what it needs, and its report reaches this chat as any task's does. Carry on \
         with other work, and do not dispatch it again.",
        one(task),
        purlis_core::diskwait::WAITING_FOR_DISK
    )
}

/// What a chat is told where the person is already being asked about this pair for the task
/// `first`: this ask was not held beside it, because the person was shown one brief.
fn not_held(from: Option<&str>, to: &str, task: &str, first: &str) -> String {
    let one = purlis_core::personas::one_line;
    format!(
        "{SAYS} not held. The person is already being asked whether {} may dispatch to \
         '{}', for the task '{}', and they were shown that task's brief, so only it \
         starts when they allow it. {NOTHING} Dispatch '{}' again once they have answered.",
        who_asks(from),
        one(to),
        one(first),
        one(task)
    )
}

/// What the app said, as one line and **whole**: escaped as anything a chat may have had a
/// hand in is, and never cut. A refusal says what to do in its last sentence, and the budget
/// a name is drawn within (160 characters) would cut most of them off before it.
fn whole(said: &str) -> String {
    purlis_core::shown::one_line(said, purlis_core::shown::NO_CLIP)
}

fn app_refused(why: &str) -> String {
    let why = whole(why);
    // A refusal that already says nothing was started is not told so twice.
    if why.to_lowercase().contains("nothing was started") {
        format!("{SAYS} {why}")
    } else {
        format!("{SAYS} {why} {NOTHING}")
    }
}

/// What a refusal on try `tries` says (#8339). On the first, that nothing was started. On a
/// later one **never that**: the first try, which the app did not answer in time, may have
/// started or held the task, as `close` says of a close asked again.
fn refused_on_try(why: &str, tries: u32) -> String {
    if tries > 1 {
        format!("{SAYS} {} {AN_EARLIER_TRY}", whole(why))
    } else {
        app_refused(why)
    }
}

/// What a refusal after the first try adds, in place of [`NOTHING`].
const AN_EARLIER_TRY: &str = "The app did not answer this dispatch at first, so purlis asked \
     again; the first ask may have started or held the task already. Running the same dispatch \
     again is safe: it carries the same start token, so the app answers with what the first ask \
     started or held, and starts nothing more. `purlis dispatch list` shows where it stands.";

/// What a try after the first is told where the app's socket has gone: the first ask may have
/// started or held the task, and an app started since keeps no start token, so it is checked
/// before it is asked again.
fn gone_on_a_later_try() -> String {
    format!(
        "{SAYS} the purlis app stopped answering while purlis asked again. The first ask may \
         have started or held the task already: once the app is back, check `purlis dispatch \
         list` before dispatching it again."
    )
}

fn no_app() -> String {
    format!(
        "{SAYS} no purlis app answered this call, so nothing was started. A dispatch starts a \
         chat in the app: run it from a chat the purlis app started."
    )
}

/// `purlis dispatch report`: the one report a task owes, sent to the chat that dispatched it.
///
/// **It names no recipient**, as a handoff's report names none: the app sends it to the chat
/// it recorded as this one's asker, and adds the path of the session record it wrote for this
/// chat. What this hands over is what only the chat can say: how it ended, its words, and what
/// it says changed.
pub fn report(outcome: &str, text: &str, changed: Option<&str>) -> Result<String, CliError> {
    let Some(outcome) = Outcome::of(outcome) else {
        return Err(format!(
            "{REPORT_SAYS} --outcome is one of done, blocked or failed, not '{}'. Nothing was \
             sent.",
            purlis_core::personas::one_line(outcome)
        )
        .into());
    };
    let summary =
        handoff::report_summary(text).map_err(|bad| format!("{REPORT_SAYS} {}", words(&bad)))?;
    let changed = match changed {
        None => None,
        Some(changed) => Some(
            handoff::report_summary(changed)
                .map_err(|bad| format!("{REPORT_SAYS} --changed: {}", words(&bad)))?,
        ),
    };
    // A busy app is waited for (#5845): a report has nowhere else to go.
    let busy = crate::handoff::A_BUSY_APP_TAKES_AT_MOST;
    let (mut asking, chat, ticket) = match crate::handoff::ticketed_within(busy) {
        Ticketed::Yes(asking, chat, ticket) => (asking, chat, ticket),
        Ticketed::Refused(why) => return Err(not_sent(&why).into()),
        Ticketed::NoApp if crate::handoff::names_an_app() => return Err(report_unanswered().into()),
        Ticketed::NoApp => {
            return Err(format!(
                "{REPORT_SAYS} no purlis app answered this call, so nothing was sent. A report \
                 goes back only from a chat a dispatch started."
            )
            .into());
        }
    };
    let back = ReportBack {
        chat,
        summary,
        ticket,
        task: Some(TaskReport { outcome, changed }),
    };
    match asking.ask(&Ask::Report(Box::new(back)), busy) {
        // Delivered, and the app says the task is over (#1485): the chat is told its program
        // ends with this turn, so it starts nothing it would lose. Only where the app says
        // so: a handoff's chat, a blocked task and one the person started are not ended.
        Ok(Answer::Finished { to, kept_for: None }) => Ok(format!(
            "{REPORT_SAYS} sent to '{}' ({}). It reaches that chat as context on its next turn. \
             This task is finished: this chat's program is ended once this turn is over, so \
             start nothing more.",
            purlis_core::personas::one_line(&to),
            outcome.word()
        )),
        // The chat that asked has gone, and the task still ends at its report (#1510): the
        // person reads it on the task's record.
        Ok(Answer::Finished {
            to,
            kept_for: Some(kept),
        }) => Ok(format!(
            "{REPORT_SAYS} '{}' has closed, so the report is kept for {} ({}), and the person \
             reads it with this task. This task is finished: this chat's program is ended once \
             this turn is over, so start nothing more.",
            purlis_core::personas::one_line(&to),
            kept_place(&kept),
            outcome.word()
        )),
        Ok(Answer::Reported { to, kept_for: None }) => Ok(format!(
            "{REPORT_SAYS} sent to '{}' ({}). It reaches that chat as context on its next turn.",
            purlis_core::personas::one_line(&to),
            outcome.word()
        )),
        // The person started this task from that chat's tab, and that chat is gone: the
        // report is the person's, and stays with this chat for them (D-1443-9).
        Ok(Answer::Reported {
            to,
            kept_for: Some(kept),
        }) if kept == purlis_core::handback::FOR_THE_PERSON => Ok(format!(
            "{REPORT_SAYS} '{}' has closed, and the person started this task from it, so \
             the report is theirs: this chat is marked as needing them, and they read it here.",
            purlis_core::personas::one_line(&to),
        )),
        Ok(Answer::Reported {
            to,
            kept_for: Some(kept),
        }) => Ok(format!(
            "{REPORT_SAYS} '{}' has closed, so the report is kept for {}. The next chat that \
             starts there reads it.",
            purlis_core::personas::one_line(&to),
            kept_place(&kept),
        )),
        Ok(Answer::No { why }) => Err(not_sent(&why).into()),
        Ok(
            Answer::Ticket { .. }
            | Answer::Opened { .. }
            | Answer::Recorded { .. }
            | Answer::Written { .. }
            | Answer::Said { .. }
            | Answer::Alive { .. }
            | Answer::Drafted { .. }
            | Answer::Vaults { .. }
            | Answer::Keys { .. }
            | Answer::Secret(_)
            | Answer::Working(_)
            | Answer::Chats { .. }
            | Answer::Prerequisites { .. }
            | Answer::PoolStatus(_)
            | Answer::PoolStandings(_)
            | Answer::EndedForMemory { .. }
            | Answer::Pointed { .. }
            | Answer::Dispatched { .. }
            | Answer::Starting { .. }
            | Answer::NeedsGrant { .. }
            | Answer::HeldToMove { .. }
            | Answer::HeldForTheSandbox { .. }
            | Answer::WaitingOnMemory { .. }
            | Answer::WaitingForDisk { .. }
            | Answer::Task(_)
            | Answer::Browsed { .. }
            | Answer::Previewed { .. }
            | Answer::Attended { .. }
            | Answer::Policy { .. }
            | Answer::RemoteRefs { .. }
            | Answer::MergeHeld { .. },
        ) => Err(CliError::internal(format!(
            "{REPORT_SAYS} the purlis app answered the report with something purlis did not \
             ask for: this command and the app may be different versions (`purlis version`)."
        ))),
        Err(_) => Err(report_unanswered().into()),
    }
}

/// What a report is told where the app that started its chat did not answer (#5845): it may be
/// busy or restarting, and the report is the chat's to send again.
fn report_unanswered() -> String {
    format!(
        "{REPORT_SAYS} the purlis app did not answer, so nothing was sent. It may be busy or \
         restarting: send the report again."
    )
}

/// A report refusal in this command's words, as its recorded answers have it.
/// Where a report with nowhere to go was kept, as a sentence names it: a workspace or the
/// project root, by `Place::word`.
fn kept_place(kept: &str) -> String {
    match purlis_core::active::Place::read(kept) {
        Some(place) => place.said(),
        None => format!("'{}'", purlis_core::personas::one_line(kept)),
    }
}

fn words(bad: &handoff::BadReport) -> String {
    match bad {
        handoff::BadReport::Empty => "the report is empty, so nothing was sent. Say what was \
                                      done in a few lines."
            .to_owned(),
        handoff::BadReport::TooLong(_) | handoff::BadReport::Undrawable => bad.say(),
    }
}

fn not_sent(why: &str) -> String {
    format!("{REPORT_SAYS} {} — nothing was sent.", whole(why))
}

/// `purlis dispatch report …`, `wait`, `list` and `cancel`, printed.
pub fn run(command: &DispatchCommand) -> ExitCode {
    match command {
        DispatchCommand::Report {
            text,
            outcome,
            changed,
        } => said(report(outcome, text, changed.as_deref())),
        DispatchCommand::Wait { chat, timeout } => said(wait(*chat, *timeout)),
        DispatchCommand::List => said(list()),
        DispatchCommand::Read { chat } => said(read(*chat)),
        DispatchCommand::Close { chat } => said(close(*chat)),
        DispatchCommand::Cancel { chat, waiting } => said(match (chat, waiting) {
            (_, Some(waiting)) => cancel_waiting(*waiting),
            (Some(chat), None) => cancel(*chat),
            // Clap requires one of the two.
            (None, None) => Err(not_asked_for("cancel")),
        }),
        DispatchCommand::Tell { all, words } => said(tell_words(*all, words)),
        DispatchCommand::Answer { chat, text } => said(answer(Via::Command, *chat, text)),
        DispatchCommand::PassOn { chat, note } => said(pass_on(*chat, note.as_deref())),
        DispatchCommand::Note {
            ack,
            waiting,
            until,
            text,
        } => said(
            waiting_given(waiting.as_deref(), until.as_deref())
                .and_then(|waiting| note(Via::Command, text.as_deref(), *ack, waiting)),
        ),
        DispatchCommand::Ask { question, timeout } => said(ask(Via::Command, question, *timeout)),
    }
}

/// A message's text as the app will take it, or the refusal, said before anything is asked.
fn message(text: &str) -> Result<String, String> {
    dispatchtalk::text(text).map_err(|why| format!("{SAYS} {why}"))
}

/// What became of one message: the app's answer, or that it waits in this chat's queue.
enum Fate {
    Answered(Answered),
    /// Queued, and not delivered yet: the app did not answer, or a limit holds it back.
    Queued,
    /// Delivered by another look of the app's at this chat's queue.
    DeliveredEarlier,
}

/// **What a message was sent with** (#3914): the command, or purlis's tool for it, which this
/// process serves ([`crate::mcp::serve`]). A sender a queue refused is never pointed to the
/// tool it used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Via {
    Command,
    Tool,
}

/// **One message handed to the app**: queued first where this process may write the queue,
/// then delivered by the app (#3902); asked live where it may not.
fn sent(via: Via, what: What, queued: Queued) -> Result<Fate, String> {
    sent_on(via, &mut None, what, queued)
}

/// [`sent`], asked on `on` where the caller holds a connection to the app already, and on a
/// new one held there otherwise: a question and the wait for its answer are asked on one.
fn sent_on(
    via: Via,
    on: &mut Option<(purlis_core::hookwire::Asking, u32)>,
    what: What,
    queued: Queued,
) -> Result<Fate, String> {
    use purlis_core::hookwire::{CHAT_ENV, ChatToken, SOCKET_ENV};
    // A busy app is waited for (#5845): from a sandboxed chat, nothing is queued.
    let within = patience(Patience {
        each: crate::handoff::A_BUSY_APP_TAKES_AT_MOST,
        total: crate::handoff::A_BUSY_APP_TAKES_AT_MOST,
    })
    .each;
    let socket = purlis_core::envvar::var_os(SOCKET_ENV).filter(|s| !s.is_empty());
    let chat = purlis_core::envvar::var(CHAT_ENV).and_then(|chat| chat.parse::<u32>().ok());
    let (Some(socket), Some(chat), Some(token)) = (socket, chat, ChatToken::from_env()) else {
        return match on.as_mut() {
            Some((asking, chat)) => answered(asking, *chat, what, within).map(Fate::Answered),
            None => asked(what, within).map(Fate::Answered),
        };
    };
    let socket = std::path::PathBuf::from(socket);
    let now = jiff::Timestamp::now().as_second();
    let queued = purlis_core::dispatchqueue::queue(&socket, chat, &token, queued, now);
    if on.is_none() {
        *on = the_app();
    }
    let unqueued = match queued {
        Ok(id) => {
            let Some((asking, chat)) = on.as_mut() else {
                return Ok(Fate::Queued);
            };
            return match ask_app(asking, *chat, What::Deliver { id }, within) {
                Ok(Answered::Queued {
                    delivered: false, ..
                })
                | Err(Failed::NoAnswer(_)) => Ok(Fate::Queued),
                Ok(Answered::Queued {
                    delivered: true, ..
                }) => Ok(Fate::DeliveredEarlier),
                Ok(answered) => Ok(Fate::Answered(answered)),
                Err(Failed::Refused(why)) => Err(why),
            };
        }
        Err(purlis_core::dispatchqueue::Unqueued::Full) => {
            return Err(format!(
                "{SAYS} {}. The app has not answered for a while: `purlis dispatch list` shows \
                 where this chat's messages stand.",
                purlis_core::dispatchqueue::Unqueued::Full.say()
            ));
        }
        Err(unqueued) => unqueued,
    };
    match on.as_mut() {
        Some((asking, chat)) => match ask_app(asking, *chat, what, within) {
            Ok(answered) => Ok(Fate::Answered(answered)),
            Err(Failed::Refused(why)) => Err(why),
            Err(Failed::NoAnswer(_)) => Err(not_queued(via, &unqueued)),
        },
        None => Err(not_queued(via, &unqueued)),
    }
}

/// What a sender is told where the app did not answer and the message could not be queued.
fn not_queued(via: Via, unqueued: &purlis_core::dispatchqueue::Unqueued) -> String {
    let harness = purlis_core::hookwire::chat_harness(&purlis_core::envvar::var);
    not_queued_for(
        unqueued,
        via,
        purlis_core::dispatchqueue::tool_path(harness.as_deref()),
    )
}

/// [`not_queued`], for a message sent `via` the command or a tool, in a chat whose harness's
/// tools reach the queue or not (`tools`, [`purlis_core::dispatchqueue::tool_path`]): only the
/// command, where the tools queue, is pointed to the tool (#3914).
fn not_queued_for(
    unqueued: &purlis_core::dispatchqueue::Unqueued,
    via: Via,
    tools: purlis_core::dispatchqueue::ToolPath,
) -> String {
    use purlis_core::dispatchqueue::ToolPath;
    let instead = match (via, tools) {
        (Via::Command, ToolPath::Queues) => {
            ", or with purlis's dispatch tool for it, which queues it"
        }
        (Via::Tool, _) | (Via::Command, ToolPath::KeptOut) => "",
    };
    format!(
        "{SAYS} the purlis app did not answer, and {}. Nothing was sent. Send it again once the \
         app answers{instead}.",
        unqueued.say()
    )
}

/// What a sender is told of a message that waits in its queue (#3902).
fn queued_said(what: &str) -> String {
    format!(
        "{SAYS} {what} queued, not yet delivered: the purlis app did not take it yet. It waits \
         in this chat's queue, and purlis delivers it, in order and once, when the app next \
         hears from this chat. `purlis dispatch list` shows where it stands."
    )
}

/// What a sender is told of a queued message another look of the app's delivered.
fn delivered_earlier(what: &str) -> String {
    format!(
        "{SAYS} {what} delivered, with what this chat queued before it. `purlis dispatch list` \
         shows where it stands."
    )
}

/// The app's answer to a message it delivered: who it went to, as one line, its instruction
/// number, and why a hibernated task could not be woken to read it (SC-4j, #7639).
struct SentTo {
    name: String,
    instruction: Option<u32>,
    not_woken: Option<String>,
    not_handed: Option<String>,
}

/// The app's answer to a message it delivered.
fn sent_to(answered: Answered) -> Result<SentTo, CliError> {
    match answered {
        Answered::Sent {
            to,
            instruction,
            not_woken,
            not_handed,
            ..
        } => Ok(SentTo {
            name: purlis_core::personas::one_line(&to),
            instruction,
            not_woken,
            not_handed,
        }),
        _ => Err(not_asked_for("message")),
    }
}

/// **An answer of the app's to another question than the one asked** (#5862): a state this
/// command has no arm for, so an internal failure, as `brokered`'s is (#5697).
fn not_asked_for(what: &str) -> CliError {
    CliError::internal(format!(
        "{SAYS} the purlis app answered the {what} with something purlis did not ask for: this \
         command and the app may be different versions (`purlis version`)."
    ))
}

/// `purlis dispatch tell`'s words, as clap hands them: `<chat> <text>`, or `--all <text>`.
fn tell_words(all: bool, words: &[String]) -> Result<String, CliError> {
    match (all, words) {
        (true, [text]) => tell_all(Via::Command, text),
        (true, _) => Err(CliError::Usage(format!(
            "{SAYS} `tell --all` takes the text alone: `purlis dispatch tell --all \"<text>\"`. \
             Nothing was sent."
        ))),
        (false, [chat, text]) => match chat.parse::<u32>() {
            Ok(chat) => tell(Via::Command, chat, text),
            Err(_) => Err(CliError::Usage(format!(
                "{SAYS} '{}' is not a task's chat number: `purlis dispatch list` shows them. \
                 Nothing was sent.",
                purlis_core::personas::one_line(chat)
            ))),
        },
        (false, _) => Err(CliError::Usage(format!(
            "{SAYS} `tell` takes a task's chat number and the text: `purlis dispatch tell \
             <chat> \"<text>\"`, or `--all \"<text>\"` for every task still working. Nothing \
             was sent."
        ))),
    }
}

/// How a task acknowledges instruction `number`, as a sender is told it.
fn acknowledged_by(number: u32) -> String {
    format!(
        "It is instruction {number}: the task acknowledges it with `purlis dispatch note --ack \
         {number}`, and `purlis dispatch list` shows which tasks have."
    )
}

/// `purlis dispatch tell <chat> "<text>"`: a follow-up to a task this chat dispatched.
pub fn tell(via: Via, to: u32, text: &str) -> Result<String, CliError> {
    let text = message(text)?;
    let queued = Queued::Tell {
        to,
        text: text.clone(),
    };
    let answered = match sent(via, What::Tell { to, text }, queued)? {
        Fate::Answered(Answered::WaitsForRoom {
            name,
            instruction,
            why,
            ..
        }) => {
            return Ok(waits_for_room(to, &name, instruction, &why));
        }
        Fate::Answered(answered) => answered,
        Fate::Queued => return Ok(queued_said(&format!("follow-up to chat {to}"))),
        Fate::DeliveredEarlier => return Ok(delivered_earlier(&format!("follow-up to chat {to}"))),
    };
    Ok(told_text(to, sent_to(answered)?))
}

/// What a tell to sleeping task `to`, called `name`, says where a task limit leaves no room to
/// wake it (#10646), for `why`.
fn waits_for_room(to: u32, name: &str, instruction: Option<u32>, why: &str) -> String {
    let number = instruction
        .map(|number| format!(" {}", acknowledged_by(number)))
        .unwrap_or_default();
    format!(
        "{SAYS} follow-up queued for '{}' (chat {to}), quoted as data from this chat. The task \
         sleeps while it waits on its request, and a task limit leaves no room to wake it: {why}. \
         purlis sends it, in order, once there is room, and tells this chat when it goes out. Do \
         not send it again.{number}",
        purlis_core::personas::one_line(name)
    )
}

/// What a tell to chat `to` says it became of it, from the app's answer.
fn told_text(to: u32, sent: SentTo) -> String {
    let SentTo {
        name,
        instruction,
        not_woken,
        not_handed,
    } = sent;
    let number = instruction
        .map(|number| format!(" {}", acknowledged_by(number)))
        .unwrap_or_default();
    if let Some(why) = not_woken {
        return format!(
            "{SAYS} follow-up kept for '{name}' (chat {to}), quoted as data from this chat. It is \
             hibernated, and the last wake purlis tried was refused ({}); purlis tries again for \
             this tell. If `purlis dispatch wait {to}` still answers hibernated, it reads the \
             message at its next wake: the person's Resume on its tab, or a later tell.{number}",
            why.trim_end_matches('.')
        );
    }
    if let Some(why) = not_handed {
        return format!(
            "{SAYS} follow-up kept for '{name}' (chat {to}), quoted as data from this chat, and \
             purlis can't say the task will be handed its text: {}.{number}",
            why.trim_end_matches('.')
        );
    }
    format!(
        "{SAYS} follow-up sent to '{name}' (chat {to}), quoted as data from this chat. If it is \
         at rest, purlis starts its turn on it now; if it is mid-turn, it reads it when that \
         turn ends.{number}"
    )
}

/// `purlis dispatch tell --all "<text>"`: one follow-up to every task of this chat still
/// working (#3904).
pub fn tell_all(via: Via, text: &str) -> Result<String, CliError> {
    let text = message(text)?;
    let queued = Queued::TellAll { text: text.clone() };
    let answered = match sent(via, What::TellAll { text }, queued)? {
        Fate::Answered(answered) => answered,
        Fate::Queued => return Ok(queued_said("follow-up to every task still working")),
        Fate::DeliveredEarlier => {
            return Ok(delivered_earlier("follow-up to every task still working"));
        }
    };
    let Answered::SentAll { instruction, to } = answered else {
        return Err(not_asked_for("follow-up"));
    };
    let each: Vec<String> = to
        .iter()
        .map(|to| {
            format!(
                "'{}' (chat {}) {}",
                purlis_core::personas::one_line(&to.name),
                to.chat,
                to.say()
            )
        })
        .collect();
    Ok(format!(
        "{SAYS} instruction {instruction} sent to every task of this chat still working, quoted \
         as data: {}. Each task acknowledges it with `purlis dispatch note --ack \
         {instruction}`, and `purlis dispatch list` shows which have.",
        each.join("; ")
    ))
}

/// `purlis dispatch answer <chat> "<text>"`: the answer to a question a task asked this chat.
pub fn answer(via: Via, to: u32, text: &str) -> Result<String, CliError> {
    let text = message(text)?;
    let queued = Queued::Answer {
        to,
        text: text.clone(),
    };
    let answered = match sent(via, What::Answer { to, text }, queued)? {
        Fate::Answered(answered) => answered,
        Fate::Queued => return Ok(queued_said(&format!("answer to chat {to}"))),
        Fate::DeliveredEarlier => return Ok(delivered_earlier(&format!("answer to chat {to}"))),
    };
    Ok(answered_text(to, sent_to(answered)?))
}

/// What an answer to chat `to` says it became of it, from the app's answer.
fn answered_text(to: u32, sent: SentTo) -> String {
    let SentTo {
        name, not_handed, ..
    } = sent;
    match not_handed {
        Some(why) => format!(
            "{SAYS} answer kept for '{name}' (chat {to}), and purlis can't say the task will be \
             handed its text: {}.",
            why.trim_end_matches('.')
        ),
        None => format!("{SAYS} answer sent to '{name}' (chat {to}), which carries on with it."),
    }
}

/// `purlis dispatch pass-on <chat>`: a question a task asked this chat goes on to the person,
/// in the task's own words, with this chat's `note` (#4554). Not queued: while the app does not
/// answer, the question stands with this chat, and this says so.
pub fn pass_on(to: u32, note: Option<&str>) -> Result<String, CliError> {
    let note = note.map(str::to_owned);
    match asked(
        What::PassOn { to, note },
        crate::handoff::A_TICKET_TAKES_AT_MOST,
    )? {
        Answered::PassedOn { to: name } => Ok(format!(
            "{SAYS} '{name}' (chat {to})'s question was passed on to the person in its own \
             words. Its answer goes to the task, and this chat is told what they said."
        )),
        _ => Err(not_asked_for("pass-on")),
    }
}

/// `--waiting` and `--until` as given (#9559): both or neither.
pub fn waiting_given(
    on: Option<&str>,
    until: Option<&str>,
) -> Result<Option<purlis_core::silence::Waiting>, CliError> {
    match (on, until) {
        (Some(on), Some(until)) => purlis_core::silence::Waiting::given(on, until)
            .map(Some)
            .map_err(|why| format!("{SAYS} {why}").into()),
        (None, None) => Ok(None),
        _ => Err(format!(
            "{SAYS} `--waiting` and `--until` go together: what this task waits on, and for how \
             long. Nothing was sent."
        )
        .into()),
    }
}

/// `purlis dispatch note "<text>"`: a progress note to the chat that dispatched this one; with
/// `ack`, the acknowledgement of that instruction of its (#3904), the text then optional; with
/// `waiting`, what this task waits on and for how long (#9559), the text then optional too: the
/// note always says the wait, after its own words where it has some.
pub fn note(
    via: Via,
    text: Option<&str>,
    ack: Option<u32>,
    waiting: Option<purlis_core::silence::Waiting>,
) -> Result<String, CliError> {
    // With an acknowledgement, a note left out or empty sends nothing more. A declared wait is
    // always said, after the note's own words where it has some: a wait is never silent.
    let text = match (text, &waiting) {
        (Some(text), Some(waiting)) if !text.trim().is_empty() => {
            message(&format!("{}\n\n{}", text.trim_end(), said_waiting(waiting)))?
        }
        (_, Some(waiting)) => message(&said_waiting(waiting))?,
        (Some(text), None) if !text.trim().is_empty() => message(text)?,
        (Some(text), None) if ack.is_none() => message(text)?,
        _ if ack.is_some() => String::new(),
        _ => message("")?,
    };
    let queued = Queued::Note {
        text: (!text.is_empty()).then(|| text.clone()),
        ack,
        waiting: waiting.clone(),
    };
    let answered = match sent(
        via,
        What::Note {
            text,
            ack,
            waiting: waiting.clone(),
        },
        queued,
    )? {
        Fate::Answered(answered) => answered,
        Fate::Queued => return Ok(queued_said("progress note")),
        Fate::DeliveredEarlier => return Ok(delivered_earlier("progress note")),
    };
    if let Answered::Acknowledged { instruction, to } = answered {
        return Ok(format!(
            "{SAYS} instruction {instruction} acknowledged to '{}'.",
            purlis_core::personas::one_line(&to)
        ));
    }
    let SentTo { name, .. } = sent_to(answered)?;
    let acked = ack
        .map(|number| format!(" It acknowledges instruction {number}."))
        .unwrap_or_default();
    let held = waiting
        .map(|waiting| {
            format!(
                " No quiet note is made of this task for {}.",
                minutes(waiting.for_secs)
            )
        })
        .unwrap_or_default();
    Ok(format!(
        "{SAYS} progress note sent to '{name}'.{acked}{held} It reads it on its next turn; \
         nothing waits on it, so carry on."
    ))
}

/// A declared wait as a note that said nothing else says it (#9559).
fn said_waiting(waiting: &purlis_core::silence::Waiting) -> String {
    let said = waiting.said();
    let mut chars = said.chars();
    chars.next().map_or_else(String::new, |first| {
        format!("{}{}.", first.to_uppercase(), chars.as_str())
    })
}

fn minutes(secs: u32) -> String {
    match secs.div_ceil(60) {
        1 => "1 minute".to_owned(),
        n => format!("{n} minutes"),
    }
}

/// `purlis dispatch ask "<question>"`: a question to the chat that dispatched this one, and
/// the wait for its answer.
///
/// **This chat pauses on it.** The command holds until the answer comes and prints it, quoted
/// as data. If the wait runs out first, it says to end the turn: the answer is then handed to
/// this chat's next turn, which purlis starts when the answer lands.
pub fn ask(via: Via, question: &str, within: Option<u32>) -> Result<String, CliError> {
    let text = message(question)?;
    let within = dispatched::wait_secs(within.unwrap_or(dispatched::WAITS_BY_DEFAULT));
    let mut on = the_app();
    if on.is_none() && purlis_core::hookwire::ChatToken::from_env().is_none() {
        return Err(format!(
            "{SAYS} no purlis app answered this call, so nothing was sent. A question goes \
             back only from a chat a dispatch started."
        )
        .into());
    }
    let asked_text = text.clone();
    let queued = Queued::Question { text: text.clone() };
    let asker = match sent_on(via, &mut on, What::Question { text }, queued)? {
        Fate::Answered(Answered::Sent { to, .. }) => purlis_core::personas::one_line(&to),
        // Queued (#3902): the question is asked when the app takes it, and this chat is paused
        // on it from now, as on one asked.
        Fate::Queued | Fate::DeliveredEarlier => {
            return Ok(format!(
                "{} This chat is paused on that question: do not guess, and end this turn now. \
                 The answer is handed to a later turn as context, quoted as data.",
                queued_said("question")
            ));
        }
        Fate::Answered(_) => {
            return Err(not_asked_for("question"));
        }
    };
    Ok(answer_waited_for(on, asker, within, asked_text)?)
}

/// **Where a question a chat's harness would ask the person goes** (#4555, ADR 0107), as the
/// app decides it from its own record of the chat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Routed {
    /// It was sent to the asking chat of this name.
    AskingChat(String),
    /// It was not sent, because this chat is paused on a question already, in this sentence.
    AlreadyAsking(String),
    /// The person is asked as they always were. **So too where the app does not answer or the
    /// redirect failed**: a question is never dropped, and stays in the pane and the Inbox.
    ThePerson,
}

/// Has the app route `text` on the connection `on`.
fn routed_on(on: &mut (purlis_core::hookwire::Asking, u32), text: &str) -> Routed {
    let (asking, chat) = on;
    let what = What::Route {
        text: text.to_owned(),
    };
    match answered(asking, *chat, what, crate::handoff::A_TICKET_TAKES_AT_MOST) {
        Ok(Answered::Sent { to, .. }) => Routed::AskingChat(purlis_core::personas::one_line(&to)),
        Ok(Answered::AlreadyAsking { why }) => Routed::AlreadyAsking(why),
        Ok(_) | Err(_) => Routed::ThePerson,
    }
}

/// [`routed_on`], on a connection of its own: for a harness's prompt, whose hook answers at once.
pub fn route(text: &str) -> Routed {
    the_app().map_or(Routed::ThePerson, |mut on| routed_on(&mut on, text))
}

/// **A plain `ask_operator`, as the app routes it** (#4555): for a task, its question is asked
/// and waited for as `dispatch_ask` waits, and this is what its tool answers. None where the
/// person is to be asked, as they always were.
pub fn ask_routed(question: &str) -> Option<Result<String, String>> {
    let text = message(question).ok()?;
    let mut on = the_app()?;
    match routed_on(&mut on, &text) {
        Routed::ThePerson => None,
        Routed::AlreadyAsking(why) => Some(Ok(why)),
        Routed::AskingChat(asker) => Some(answer_waited_for(
            Some(on),
            asker,
            dispatched::wait_secs(dispatched::WAITS_BY_DEFAULT),
            text,
        )),
    }
}

/// **The answer to a question sent to the chat called `asker`**, waited for on the connection it
/// was asked on for `within` seconds, as the sentence a turn is told it in.
fn answer_waited_for(
    on: Option<(purlis_core::hookwire::Asking, u32)>,
    asker: String,
    within: u32,
    asked_text: String,
) -> Result<String, String> {
    let held = std::time::Duration::from_secs(u64::from(within)) + A_WAIT_IS_ANSWERED_WITHIN;
    let paused = format!(
        "{SAYS} question sent to '{asker}', which has not answered after {within} seconds. \
         This chat is paused on that question: do not guess, and end this turn now. The answer \
         is handed to this chat's next turn as context, quoted as data."
    );
    // The question is asked, and the wait is on the connection it was asked on.
    let Some((mut asking, chat)) = on else {
        return Ok(paused);
    };
    let replied = answered(
        &mut asking,
        chat,
        What::AwaitAnswer {
            within_secs: within,
        },
        held,
    );
    match replied {
        Ok(Answered::Replied {
            what:
                Reply::Answered {
                    from,
                    text,
                    by_person,
                },
        }) => {
            // On the same connection, so the next turn is not handed the same answer again.
            let _ = answered(
                &mut asking,
                chat,
                What::GotAnswer,
                crate::handoff::A_TICKET_TAKES_AT_MOST,
            );
            // The person answered it, in the purlis window (#1496): the app says so, on the
            // connection this command asked on, and the sentence is the person's own.
            if by_person {
                return Ok(dispatchtalk::person_said(
                    &dispatchtalk::PersonSaid::Answered {
                        // The sentence for a task names no number: the question is its own, quoted.
                        number: 0,
                        question: asked_text,
                        text,
                    },
                ));
            }
            Ok(dispatchtalk::said(&Message {
                kind: Kind::Answer,
                from,
                chat: 0,
                text,
                instruction: None,
            }))
        }
        Ok(Answered::Replied {
            what: Reply::AskerGone,
        }) => Ok(format!(
            "{SAYS} '{asker}', the chat that asked for this task, has closed, so the question \
             went to the person. This chat is paused on it: do not guess, carry on with any \
             other work you can, and end this turn. The answer is handed to a later turn as \
             context, quoted as data."
        )),
        // The question is asked either way: an app that stopped answering leaves this chat
        // where a wait that ran out does.
        Ok(_) | Err(_) => Ok(paused),
    }
}

/// How long a turn's hook waits on the app for what the person said, for each of the ask and
/// the answer, inside what its asks have together ([`crate::hookwait`]): it holds the turn, so an
/// app that is slow costs the turn nothing, and what the person said is handed to the next one.
const A_HOOK_WAITS: std::time::Duration = std::time::Duration::from_millis(750);

/// The longest [`FromThePerson::handed_over`] holds a turn's hook, which has printed by then.
pub(crate) const AN_ACKNOWLEDGEMENT_TAKES_AT_MOST: std::time::Duration =
    std::time::Duration::from_millis(500);

/// What the person said to this chat, as its turn is told it, and the means of saying the
/// turn has it ([`from_the_person`]).
pub struct FromThePerson {
    /// purlis's sentences with the person's words quoted under each, as data.
    pub told: String,
    /// The question each is about, by number: what the turn says it has.
    numbers: Vec<u32>,
    chat: u32,
    /// The connection they were read on, which the acknowledgement goes back on.
    asking: purlis_core::hookwire::Asking,
}

impl FromThePerson {
    /// **The turn has them**: said to the app, by each one's number, so they are handed to no
    /// later turn. **Called once the hook has printed its context, and not before**: a hook
    /// that is killed before it prints has said nothing here, and the next turn is handed
    /// them again. Briefly: an acknowledgement the app is slow to take costs only that.
    pub fn handed_over(mut self) {
        let has = Ask::Task(Box::new(Asked {
            chat: self.chat,
            what: What::HasFromThePerson {
                numbers: self.numbers,
            },
        }));
        let _ = crate::hookwait::bounded(AN_ACKNOWLEDGEMENT_TAKES_AT_MOST, move || {
            let _ = self.asking.ask(&has, AN_ACKNOWLEDGEMENT_TAKES_AT_MOST / 2);
        });
    }
}

/// **What the person said to this chat in the purlis window** since it last said it had any
/// (#1496): their answer to a question this task asked its asking chat, or word that they
/// answered a question one of this chat's tasks asked it. `None` for nothing, outside a chat
/// the app started, and where the app does not answer.
///
/// **Asked of the app and read from no file.** That the person said it is the app's to say,
/// on the connection it answers this chat on: a file is something another chat can write.
///
/// **Reading is not having.** The app keeps each one until the turn says it has it
/// ([`FromThePerson::handed_over`]), which the hook does after it has printed.
pub fn from_the_person() -> Option<FromThePerson> {
    crate::hookwait::asked(what_the_person_said)
        .answer()
        .flatten()
}

/// The ask [`from_the_person`] makes.
fn what_the_person_said() -> Option<FromThePerson> {
    let (mut asking, chat) = the_app()?;
    let asked = Ask::Task(Box::new(Asked {
        chat,
        what: What::FromThePerson,
    }));
    let Ok(Answer::Task(answered)) = asking.ask(&asked, A_HOOK_WAITS) else {
        return None;
    };
    let Answered::FromThePerson { said } = *answered else {
        return None;
    };
    let told = dispatchtalk::person_context(&said)?;
    Some(FromThePerson {
        told,
        numbers: said.iter().map(dispatchtalk::PersonSaid::number).collect(),
        chat,
        asking,
    })
}

/// **The line this turn is told of what the operator changed** since the chat's last turn (ADR
/// 0084 §8): asked of the app, which holds the event log. `None` for none, outside a chat the
/// app started, and where the app does not answer.
pub fn human_edits() -> Option<String> {
    crate::hookwait::asked(what_the_operator_edited)
        .answer()
        .flatten()
}

/// The ask [`human_edits`] makes.
fn what_the_operator_edited() -> Option<String> {
    let (mut asking, chat) = the_app()?;
    let asked = Ask::Task(Box::new(Asked {
        chat,
        what: What::HumanEdits,
    }));
    let Ok(Answer::Task(answered)) = asking.ask(&asked, A_HOOK_WAITS) else {
        return None;
    };
    match *answered {
        Answered::HumanEdits { line } => line,
        _ => None,
    }
}

/// The reports waiting that this turn is handed ([`handbacks`]), and the means of taking them
/// off disk once it has them.
#[derive(Default)]
pub struct Reports {
    /// What the turn is told.
    pub handed: Vec<purlis_core::handback::Handback>,
    /// The app said that they are not this chat's to read, so they wait.
    pub are_refused: bool,
    folder: String,
    names: Vec<String>,
}

impl Reports {
    /// **The turn has them**: the hook has printed them, so they are taken off disk and handed
    /// to no later turn. **Called once the hook has printed, and not before** (#8411): a report
    /// taken first is lost where the app answers after the hook has stopped waiting.
    pub fn handed_over(self, root: &std::path::Path) {
        if self.names.is_empty() {
            return;
        }
        let what = What::TookHandbacks {
            folder: self.folder.clone(),
            names: self.names.clone(),
        };
        if !taken_by_the_app(what) && !purlis_core::sandbox::writes_are_sandboxed() {
            purlis_core::handback::took_waiting(root, &self.folder, &self.names);
        }
    }
}

/// The longest one take ([`taken_by_the_app`]) holds a hook, which has printed by then.
pub(crate) const A_TAKE_TAKES_AT_MOST: std::time::Duration = std::time::Duration::from_millis(500);

/// Says `what`, a take, to the app that started this chat: whether the taking is the app's.
/// `false` where no app can be reached or it refuses, and the caller's to do. An app that
/// answers while the hook still runs carries it out all the same, and one that is full or never
/// answers leaves the files, which the next turn is handed again.
///
/// **Said however long the hook's asks took** (#10297), on a time of its own beside what they
/// share ([`crate::hookwait`]): only the app starts a question's clock and forgets what it was to
/// tell the chat, so a hook that took the files itself would leave a task waiting for ever.
fn taken_by_the_app(what: What) -> bool {
    let said = crate::hookwait::bounded(A_TAKE_TAKES_AT_MOST, move || {
        let (mut asking, chat) = the_app()?;
        Some(asking.ask(
            &Ask::Task(Box::new(Asked { chat, what })),
            A_TAKE_TAKES_AT_MOST / 2,
        ))
    });
    is_the_app_s(said.as_ref().map(Option::as_ref))
}

/// Whether a take is the app's, by what came of saying it: `None` for one still being said, and
/// `Some(None)` where there is no app to say it to.
fn is_the_app_s(said: Option<Option<&std::io::Result<Answer>>>) -> bool {
    match said {
        Some(None) => false,
        // Full, so it read nothing: still the app's to take, on the next turn.
        Some(Some(Ok(Answer::No { why }))) => purlis_core::hookwire::turned_away(why),
        Some(Some(Ok(_) | Err(_))) | None => true,
    }
}

/// **The reports waiting for `whose` that this turn is handed**, read and left where they are
/// until the turn has them ([`Reports::handed_over`]).
///
/// **Delivered at least once**: two chats starting at once in one workspace may both be handed
/// the reports kept for it, and a take the app refuses a sandboxed hook leaves a report or a
/// message for the next turn too.
///
/// **The app says which it wrote** (`What::OwnHandbacks`): the folder is the app's alone to
/// write, and a report the app did not write there is handed as a chat's words alone
/// (`handback::handed`). Where no app answers, a hook outside any sandbox reads the plane's key
/// itself. Inside the chat's sandbox (a harness whose hooks run in it: Codex, opencode, a chat
/// purlis wraps whole) that key is denied (#7178): nothing is handed, and the reports wait for
/// a turn the app answers.
///
/// **So does a report kept for a workspace, for a chat of the app's**: the app notes whose words that
/// chat is handed before it is (ADR 0138). One left for the chat itself was noted as it was left, or
/// is as the home that left it says so.
pub fn handbacks(root: &std::path::Path, whose: purlis_core::handback::For<'_>) -> Reports {
    handbacks_the_app_says(root, whose, |folder, names| What::OwnHandbacks {
        folder,
        names,
    })
}

/// **The reports kept for `place` that this chat's start was not handed**, as its app did not answer
/// that in time: asked again at each later turn ([`What::LateHandbacks`]), and handed as
/// [`handbacks`] does. None in a chat no app started, whose start reads them itself.
pub fn late_handbacks(root: &std::path::Path, place: &purlis_core::active::Place) -> Reports {
    let whose = purlis_core::handback::For::Place(place);
    if !waits_for_the_app(whose) {
        return Reports::default();
    }
    handbacks_the_app_says(root, whose, |folder, names| What::LateHandbacks {
        folder,
        names,
    })
}

/// **The reports waiting for `whose`, this chat or its place, as the app hands them over** (#10619): what a
/// hook inside the chat's sandbox asks, which cannot read where they wait. The app goes by the place it
/// recorded, and is told the one this hook takes the chat to be at only to say whether reports are kept
/// there. None where no app answers, and where an older one does not know the word.
fn waiting_at_the_app(whose: purlis_core::handback::For<'_>) -> Option<Reports> {
    let of_its_place = matches!(whose, purlis_core::handback::For::Place(_));
    let taken_to_be_at = purlis_core::handback::folder_of(whose).filter(|_| of_its_place);
    let over = crate::hookwait::asked(move || {
        let (mut asking, chat) = the_app()?;
        let what = What::WaitingReports {
            of_its_place,
            taken_to_be_at,
        };
        let asked = Ask::Task(Box::new(Asked { chat, what }));
        match asking.ask(&asked, A_HOOK_WAITS) {
            Ok(Answer::Task(answered)) => match *answered {
                Answered::WaitingReports { waiting } => Some(waiting),
                _ => None,
            },
            _ => None,
        }
    })
    .answer()
    .flatten()?;
    Some(Reports {
        handed: over.reports,
        are_refused: over.kept_elsewhere,
        folder: over.folder,
        names: over.names,
    })
}

/// [`handbacks`], where `asks` is what the app is asked of the files in a folder.
fn handbacks_the_app_says(
    root: &std::path::Path,
    whose: purlis_core::handback::For<'_>,
    asks: impl Fn(String, Vec<String>) -> What,
) -> Reports {
    if purlis_core::sandbox::writes_are_sandboxed() {
        if let Some(reports) = waiting_at_the_app(whose) {
            return reports;
        }
        // An older app, whose chats may read the folder: asked of the files there, as it knows.
    }
    let waiting = purlis_core::handback::waiting(root, whose);
    let Some(folder) = waiting.first().map(|one| one.folder.clone()) else {
        return Reports::default();
    };
    let names: Vec<String> = waiting.iter().map(|one| one.name.clone()).collect();
    let what = asks(folder.clone(), names.clone());
    let (by_the_app, are_refused) = crate::hookwait::asked(move || {
        let (mut asking, chat) = the_app()?;
        let asked = Ask::Task(Box::new(Asked { chat, what }));
        match asking.ask(&asked, A_HOOK_WAITS) {
            Ok(Answer::Task(answered)) => match *answered {
                Answered::Took { taken } => Some((Some(taken), false)),
                _ => None,
            },
            Ok(Answer::No { why }) => Some((None, why == purlis_core::handback::NOT_ITS_PLACE)),
            _ => None,
        }
    })
    .answer()
    .flatten()
    .unwrap_or_default();
    let judged = match by_the_app {
        Some(judged) => judged,
        None if purlis_core::sandbox::writes_are_sandboxed() || waits_for_the_app(whose) => {
            return Reports {
                are_refused,
                ..Reports::default()
            };
        }
        None => purlis_core::handback::own_waiting(root, &folder, &names),
    };
    Reports {
        handed: judged.handed(&waiting),
        are_refused: false,
        folder,
        names: judged.taken,
    }
}

/// Whether the reports waiting for `whose` are handed over only as the app says so: those kept for a
/// place, to a chat an app started.
fn waits_for_the_app(whose: purlis_core::handback::For<'_>) -> bool {
    matches!(whose, purlis_core::handback::For::Place(_)) && crate::handoff::names_an_app()
}

/// The messages waiting that this turn is handed ([`messages`]), and the means of taking them
/// off disk once it has them.
pub struct Messages {
    /// What the turn is told.
    pub said: Vec<dispatchtalk::Message>,
    chat: u32,
    names: Vec<String>,
}

impl Messages {
    /// **The turn has them** (#8411): as [`Reports::handed_over`].
    pub fn handed_over(self, root: &std::path::Path) {
        if self.names.is_empty() {
            return;
        }
        let what = What::TookMessages {
            names: self.names.clone(),
        };
        if !taken_by_the_app(what) && !purlis_core::sandbox::writes_are_sandboxed() {
            dispatchtalk::took(root, self.chat, &self.names);
        }
    }
}

/// **The messages waiting for chat `chat` that this turn is handed**, read and left where they
/// are until the turn has them ([`Messages::handed_over`]).
///
/// **Nothing is asked of the app before they are printed** (#8411, #8617, #9012): a take the
/// app carried out after the hook stopped waiting removed a follow-up no turn was ever told.
///
/// Inside the chat's sandbox, where no app can be reached, nothing is handed and they wait for a
/// turn the app answers, as the reports do (#7178).
///
/// **Where none waits on this disk, the app is asked for them** (#9718): it leaves them on its
/// own machine, and a chat on a pool's runner works in that runner's copy of the project, where
/// nothing is left. It hands them over with nothing taken, so an answer that comes too late
/// loses none.
pub fn messages(root: &std::path::Path, chat: u32) -> Messages {
    let an_app_is_there = || {
        crate::hookwait::asked(|| the_app().is_some())
            .answer()
            .unwrap_or(false)
    };
    if purlis_core::sandbox::writes_are_sandboxed() && !an_app_is_there() {
        return Messages {
            said: Vec::new(),
            chat,
            names: Vec::new(),
        };
    }
    let by_the_app = || {
        crate::hookwait::asked(the_app_s_messages)
            .answer()
            .flatten()
    };
    let (names, said) = here_or_at_the_app(root, chat, by_the_app)
        .into_iter()
        .unzip();
    Messages { said, chat, names }
}

/// Messages waiting for a chat, each with its file's name.
type Named = Vec<(String, dispatchtalk::Message)>;

/// The messages waiting for chat `chat` on this disk; where there are none, `by_the_app`'s.
fn here_or_at_the_app(
    root: &std::path::Path,
    chat: u32,
    by_the_app: impl FnOnce() -> Option<Named>,
) -> Named {
    let here = dispatchtalk::waiting(root, chat);
    if here.is_empty() {
        return by_the_app().unwrap_or_default();
    }
    here
}

/// The ask [`messages`] makes where nothing waits on its own disk.
fn the_app_s_messages() -> Option<Named> {
    let (mut asking, chat) = the_app()?;
    let asked = Ask::Task(Box::new(Asked {
        chat,
        what: What::Messages,
    }));
    match asking.ask(&asked, A_HOOK_WAITS) {
        Ok(Answer::Task(answered)) => match *answered {
            Answered::Messages { waiting } => Some(waiting),
            _ => None,
        },
        _ => None,
    }
}

/// **What this chat's router points `prompt` at** (SK-15c): asked of the app that started the
/// chat, which asks the router within its 100 ms. `None` where there is no app, it answers
/// nothing in time, or the router points at nothing.
pub fn pointed(prompt: &str) -> Option<String> {
    use purlis_core::hookwire::PromptAsk;
    // Cut here, so no more of it crosses to the app than the router is handed.
    let prompt = purlis_core::extension::studio::prompt_handed(prompt).to_owned();
    crate::hookwait::asked(move || {
        let (mut asking, chat) = the_app()?;
        let asked = Ask::Prompt(Box::new(PromptAsk { chat, prompt }));
        match asking.ask(&asked, A_ROUTER_IS_ANSWERED_WITHIN) {
            Ok(Answer::Pointed { pointer }) => pointer,
            _ => None,
        }
    })
    .answer()
    .flatten()
}

/// How long a prompt hook waits for the app's answer about its router: the router's own 100 ms
/// and the way to the app and back. Past it the prompt goes on with no pointer.
const A_ROUTER_IS_ANSWERED_WITHIN: std::time::Duration = std::time::Duration::from_millis(400);

/// How much longer than the wait itself the app has to answer one: it answers when the wait
/// ends, and the answer is one line.
const A_WAIT_IS_ANSWERED_WITHIN: std::time::Duration = std::time::Duration::from_secs(10);

/// A conversation with the app that started this chat, and the chat's number: what an ask
/// that needs no ticket is made on.
fn the_app() -> Option<(purlis_core::hookwire::Asking, u32)> {
    use purlis_core::hookwire::{Asking, CHAT_ENV, ChatToken, SOCKET_ENV};

    let socket = purlis_core::envvar::var_os(SOCKET_ENV).filter(|s| !s.is_empty())?;
    let chat = purlis_core::envvar::var(CHAT_ENV).and_then(|chat| chat.parse::<u32>().ok())?;
    let asking = Asking::on(std::path::Path::new(&socket), ChatToken::from_env()).ok()?;
    Some((asking, chat))
}

/// One ask after a dispatched task, answered: what the app said of it, or the refusal.
///
/// **An ask that may be asked twice is asked until the app answers** (#8267): `list`, `read`,
/// `close`, `cancel`, `pass-on` and a report's read-receipt wait longer than `within` for each
/// try, and are asked again on a new connection after a pause that doubles, all within
/// [`MAY_ASK_TWICE`]. Any other ask is asked once, as before: asked twice, it could do twice
/// what it does.
fn asked(what: What, within: std::time::Duration) -> Result<Answered, String> {
    const NO_APP: &str = "no purlis app answered this call. A chat's dispatched tasks are the \
                          app's to say: run it from a chat the purlis app started.";
    if !may_ask_twice(&what) {
        let Some((mut asking, chat)) = the_app() else {
            return Err(format!("{SAYS} {NO_APP}"));
        };
        return answered(&mut asking, chat, what, within);
    }
    if !crate::handoff::names_an_app() {
        return Err(format!("{SAYS} {NO_APP}"));
    }
    let patience = patience(Patience {
        each: within.max(MAY_ASK_TWICE.each),
        total: MAY_ASK_TWICE.total,
    });
    // What changes something, as the sentence for a later try's refusal names it.
    let changes = match what {
        What::Close { .. } => Some("close"),
        What::Cancel { .. } | What::CancelWaiting { .. } => Some("cancel"),
        What::PassOn { .. } => Some("pass-on"),
        _ => None,
    };
    let (outcome, tries) = tried(patience, |within| match the_app() {
        Some((mut asking, chat)) => ask_app(&mut asking, chat, what.clone(), within),
        None if !its_socket_is_there() => Err(Failed::Refused(format!("{SAYS} {NO_APP}"))),
        None => Err(Failed::NoAnswer(Silence::NotReached)),
    });
    outcome.map_err(|failed| match failed {
        // An ask the app did not answer may have been carried out before a later try was
        // refused for it: said so, never as though nothing happened.
        Failed::Refused(why) => match changes {
            Some(what) if tries > 1 => format!(
                "{why} The app did not answer this {what} at first, so purlis asked again; the \
                 first ask may have done it already. `purlis dispatch list` shows where it \
                 stands."
            ),
            _ => why,
        },
        Failed::NoAnswer(silence) => no_answer_after(&silence, tries),
    })
}

/// Whether the hook socket this chat's environment names is there: where it is not, no app
/// listens, and a try is not asked again.
fn its_socket_is_there() -> bool {
    purlis_core::envvar::var_os(purlis_core::hookwire::SOCKET_ENV)
        .filter(|socket| !socket.is_empty())
        .is_some_and(|socket| std::path::Path::new(&socket).exists())
}

/// **Whether asking it twice does what asking it once does** (#8267): a read, a close (a closed
/// task stays closed), a read-receipt, a wait of no time, which only reads where a task stands
/// (#8370), and a cancel or a pass-on (#8368): a task being cancelled stays so, and a question
/// passed on reaches the person once. What sends or starts is not, nor a long wait, which is
/// asked again as a wait of no time once it runs out ([`wait`]).
fn may_ask_twice(what: &What) -> bool {
    matches!(
        what,
        What::List
            | What::Output { .. }
            | What::Read { .. }
            | What::Close { .. }
            | What::Cancel { .. }
            | What::CancelWaiting { .. }
            | What::PassOn { .. }
    ) || matches!(what, What::Wait { within_secs: 0, .. })
}

/// How much longer than the wait itself the app has to answer one
/// ([`A_WAIT_IS_ANSWERED_WITHIN`]), or what the test suite set in a debug build
/// ([`PATIENCE_ENV`]).
fn a_wait_is_answered_within() -> std::time::Duration {
    patience(Patience {
        each: A_WAIT_IS_ANSWERED_WITHIN,
        total: A_WAIT_IS_ANSWERED_WITHIN,
    })
    .each
}

/// **How long an ask waits for a busy app**: each try, and all of them together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Patience {
    each: std::time::Duration,
    total: std::time::Duration,
}

/// How long an ask that may be asked twice waits (#8267): eight seconds a try, half a minute
/// in all. A busy app took two seconds and more under load; one that has not answered in half
/// a minute is said to be busy, as it was before, but after half a minute and not two seconds.
const MAY_ASK_TWICE: Patience = Patience {
    each: std::time::Duration::from_secs(8),
    total: std::time::Duration::from_secs(30),
};

/// How much longer than its first try a dispatch's start is asked again for (#8264).
const A_START_IS_ASKED_AGAIN_FOR: std::time::Duration = std::time::Duration::from_secs(40);

/// The first pause between two tries, which doubles up to [`LONGEST_PAUSE`].
const FIRST_PAUSE: std::time::Duration = std::time::Duration::from_millis(250);
const LONGEST_PAUSE: std::time::Duration = std::time::Duration::from_secs(4);

/// In a debug build, the patience the test suite set: each try this many milliseconds, and
/// five tries' worth in all. A test of a late app then takes seconds, not minutes.
#[cfg(debug_assertions)]
const PATIENCE_ENV: &str = "PURLIS_TEST_APP_PATIENCE_MS";

/// `real`, or what the test suite set in a debug build ([`PATIENCE_ENV`]).
fn patience(real: Patience) -> Patience {
    #[cfg(debug_assertions)]
    if let Ok(ms) = std::env::var(PATIENCE_ENV) {
        let ms: u64 = ms
            .parse()
            .unwrap_or_else(|_| panic!("{PATIENCE_ENV} is {ms:?}, not a whole number"));
        let each = std::time::Duration::from_millis(ms);
        return Patience {
            each,
            total: each * 5,
        };
    }
    real
}

/// **Tries `attempt` until the app answers it**, each try waiting at most what is left of
/// `patience` (and at most its `each`), with a pause between tries that doubles, and is
/// [jittered](purlis_core::hookwire::jittered): what the last try came to, with how many there
/// were. Only a silence that may be a busy app is tried again (no answer in time, a connection
/// closed or not made); an answer, a refusal and an answer that does not read are not. Where it
/// runs out, a silence in time names the whole wait.
fn tried<T>(
    patience: Patience,
    mut attempt: impl FnMut(std::time::Duration) -> Result<T, Failed>,
) -> (Result<T, Failed>, u32) {
    let began = std::time::Instant::now();
    let mut pause = FIRST_PAUSE;
    let mut tries = 0;
    loop {
        let left = patience.total.saturating_sub(began.elapsed());
        let within = patience
            .each
            .min(left)
            .max(std::time::Duration::from_millis(1));
        tries += 1;
        let outcome = attempt(within);
        let busy = matches!(
            outcome,
            Err(Failed::NoAnswer(
                Silence::OutOfTime(_) | Silence::Closed | Silence::NotReached
            ))
        );
        if !busy || began.elapsed() + pause >= patience.total {
            let outcome = match outcome {
                Err(Failed::NoAnswer(Silence::OutOfTime(_))) => {
                    Err(Failed::NoAnswer(Silence::OutOfTime(began.elapsed())))
                }
                other => other,
            };
            return (outcome, tries);
        }
        std::thread::sleep(purlis_core::hookwire::jittered(pause));
        pause = (pause * 2).min(LONGEST_PAUSE);
    }
}

/// [`no_answer_said`], after `tries` tries.
fn no_answer_after(silence: &Silence, tries: u32) -> String {
    let said = no_answer_said(silence);
    if tries > 1 {
        format!("{said} purlis asked {tries} times.")
    } else {
        said
    }
}

/// The app's refusal of an ask after a task or of a message, as it is printed: one line and
/// **whole** ([`whole`]). These sentences end with what to do, and most are longer than the
/// budget a name is drawn within.
fn task_refused(why: &str) -> String {
    format!("{SAYS} {}", whole(why))
}

/// Why an ask after a task came back with no answer to use.
enum Failed {
    /// The app refused it, in this sentence.
    Refused(String),
    /// The app did not answer, and how it was silent.
    NoAnswer(Silence),
}

/// **How an ask got no answer it could use** (#5772): each is said apart, so a chat can tell
/// an app that is running but busy from one that hung up or answered nonsense. An app that is
/// not there at all is [`the_app`]'s to say: nothing connected then.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Silence {
    /// Nothing came back within this long: the app took the line and is busy.
    OutOfTime(std::time::Duration),
    /// The app closed the connection without answering.
    Closed,
    /// What came back was not an answer this command reads.
    Unreadable,
    /// The app named in this chat's environment could not be reached, or did not mint a ticket
    /// in time: busy, or gone.
    NotReached,
}

/// Which silence a failed ask on the socket met.
fn silence_of(err: &std::io::Error, within: std::time::Duration) -> Silence {
    use std::io::ErrorKind;
    match err.kind() {
        // A read past its deadline is `WouldBlock` on unix and `TimedOut` elsewhere.
        ErrorKind::WouldBlock | ErrorKind::TimedOut => Silence::OutOfTime(within),
        ErrorKind::UnexpectedEof
        | ErrorKind::ConnectionReset
        | ErrorKind::ConnectionAborted
        | ErrorKind::BrokenPipe => Silence::Closed,
        _ => Silence::Unreadable,
    }
}

/// One ask after a task, answered: the app's answer, its refusal, or no answer.
fn ask_app(
    asking: &mut purlis_core::hookwire::Asking,
    chat: u32,
    what: What,
    within: std::time::Duration,
) -> Result<Answered, Failed> {
    failed_of(
        asking.ask(&Ask::Task(Box::new(Asked { chat, what })), within),
        within,
    )
}

/// What one ask's outcome is to this command: the app's answer, its refusal, or which kind of
/// silence it met ([`Silence`]). `within` is how long the ask waited.
fn failed_of(
    asked: std::io::Result<Answer>,
    within: std::time::Duration,
) -> Result<Answered, Failed> {
    match asked {
        Ok(Answer::Task(answered)) => Ok(*answered),
        Ok(Answer::No { why }) => Err(Failed::Refused(task_refused(&why))),
        Ok(_) => Err(Failed::NoAnswer(Silence::Unreadable)),
        Err(err) => Err(Failed::NoAnswer(silence_of(&err, within))),
    }
}

/// The sentence a silence of the app's is said in, ending with where to look.
fn no_answer_said(silence: &Silence) -> String {
    const LOOK: &str = "`purlis dispatch list` shows where this chat's tasks stand.";
    match silence {
        Silence::OutOfTime(within) => {
            let secs = within.as_secs();
            let unit = if secs == 1 { "second" } else { "seconds" };
            format!(
                "{SAYS} the purlis app did not answer within {secs} {unit}. It is running but \
                 busy, so try again in a moment. {LOOK}"
            )
        }
        Silence::Closed => {
            format!("{SAYS} the purlis app closed the connection without answering. {LOOK}")
        }
        Silence::Unreadable => format!(
            "{SAYS} the purlis app answered, but purlis could not read the answer: this \
             command and the app may be different versions (`purlis version`). {LOOK}"
        ),
        Silence::NotReached => format!(
            "{SAYS} purlis could not reach the purlis app that started this chat: it is busy \
             or has closed. {LOOK}"
        ),
    }
}

fn answered(
    asking: &mut purlis_core::hookwire::Asking,
    chat: u32,
    what: What,
    within: std::time::Duration,
) -> Result<Answered, String> {
    ask_app(asking, chat, what, within).map_err(|failed| match failed {
        Failed::Refused(why) => why,
        Failed::NoAnswer(silence) => no_answer_said(&silence),
    })
}

/// `purlis dispatch wait <chat>`: the report of task `of`, as this chat's next turn would have
/// been handed it, or where the task stands once the wait has run out.
///
/// **A wait that runs out is an answer, not a failure**: the task is still running, its report
/// still reaches this chat when it lands, and the sentence says how to look again.
pub fn wait(of: u32, within: Option<u32>) -> Result<String, CliError> {
    let within = dispatched::wait_secs(within.unwrap_or(dispatched::WAITS_BY_DEFAULT));
    let Some((mut asking, chat)) = the_app() else {
        return Err(format!(
            "{SAYS} no purlis app answered this call, so there is no report to wait for here. \
             Run it from a chat the purlis app started."
        )
        .into());
    };
    let held = std::time::Duration::from_secs(u64::from(within)) + a_wait_is_answered_within();
    let asked_to_wait = ask_app(
        &mut asking,
        chat,
        What::Wait {
            of,
            within_secs: within,
        },
        held,
    );
    let waited = match asked_to_wait {
        Ok(waited) => waited,
        Err(Failed::Refused(why)) => return Err(why.into()),
        // **A wait the app did not answer in time has run out** (#8370): a busy app may answer
        // a long wait late while it answers every read at once. Where the task stands is asked
        // again, as a read is asked: a wait of no time, which the app answers within a
        // second, so the chat hears "still running" and never that the app did not answer.
        // The connection it was asked on is hung up first: the app's wait ends with it, and
        // a late answer on it is never read as another ask's.
        Err(Failed::NoAnswer(_)) => {
            drop(asking);
            let waited = asked(What::Wait { of, within_secs: 0 }, MAY_ASK_TWICE.each)?;
            let Some((again, _)) = the_app() else {
                return Err(no_answer_said(&Silence::NotReached).into());
            };
            asking = again;
            waited
        }
    };
    let Answered::Waited { of, name, what } = waited else {
        return Err(not_asked_for("wait"));
    };
    let name = purlis_core::personas::one_line(&name);
    Ok(match what {
        Waited::Reported { report } => {
            // Said on the same connection, so the turn after this one is not handed the same
            // report again. Unsaid, by a command that was killed here, the report is still
            // waiting for that turn: nothing is lost either way.
            let _ = answered(
                &mut asking,
                chat,
                What::Read { of },
                crate::handoff::A_TICKET_TAKES_AT_MOST,
            );
            purlis_core::handback::context(&[*report], false).unwrap_or_default()
        }
        Waited::Running { state } => format!(
            "{SAYS} '{name}' (chat {of}) has not reported after {within} seconds: it is {}. \
             It is still running, and its report reaches this chat as context when it lands. \
             `purlis dispatch wait {of}` waits again, and `purlis dispatch list` shows where \
             it stands.",
            purlis_core::personas::one_line(&state)
        ),
        Waited::Asks { question } => {
            // Read here, so the turn after this one is not handed the question again.
            let _ = answered(
                &mut asking,
                chat,
                What::Read { of },
                crate::handoff::A_TICKET_TAKES_AT_MOST,
            );
            format!(
                "{}\nThen `purlis dispatch wait {of}` waits on for its report.",
                dispatchtalk::said(&Message {
                    kind: Kind::Question,
                    from: name,
                    chat: of,
                    text: question,
                    instruction: None,
                })
            )
        }
        Waited::AlreadyRead => format!(
            "{SAYS} '{name}' (chat {of}) reported earlier, and its report was handed to this \
             chat then. The app no longer holds its text."
        ),
        Waited::Ended => {
            format!("{SAYS} '{name}' (chat {of}) failed: its chat ended without a report.")
        }
        Waited::ForDisk { needs } => format!(
            "{SAYS} '{name}' (chat {of}) is {}, and has not started yet: {} It starts by itself, \
             and its report reaches this chat as context when it lands. Carry on with other work, \
             and do not dispatch it again.",
            purlis_core::diskwait::WAITING_FOR_DISK,
            purlis_core::personas::one_line(&needs)
        ),
        Waited::Hibernated {
            not_woken: Some(why),
        } => format!(
            "{SAYS} '{name}' (chat {of}) is hibernated: its program rests and its conversation \
             is kept, so it sends nothing until it is woken. purlis could not wake it the last \
             time it was asked ({}). A tell to it is kept for its next wake, by the person's \
             Resume on its tab or a later tell once that is fixed; do not wait on it until then.",
            why.trim_end_matches('.')
        ),
        Waited::Hibernated { not_woken: None } => format!(
            "{SAYS} '{name}' (chat {of}) is hibernated: its program rests and its conversation \
             is kept, so it sends nothing until it is woken. `purlis dispatch tell {of} \
             \"<text>\"` wakes it and it reads the message; its report reaches this chat as \
             context when it lands."
        ),
    })
}

/// `purlis dispatch list`: the tasks this chat dispatched.
pub fn list() -> Result<String, CliError> {
    match asked(What::List, crate::handoff::A_TICKET_TAKES_AT_MOST)? {
        Answered::Listed { rows, messages } => Ok(match dispatchtalk::records_text(&messages) {
            Some(messages) => format!("{}\n\n{messages}", dispatched::list_text(&rows)),
            None => dispatched::list_text(&rows),
        }),
        _ => Err(not_asked_for("list")),
    }
}

/// `purlis dispatch close <chat>`: closes finished task `of` (#1981 D-4).
pub fn close(of: u32) -> Result<String, CliError> {
    match asked(What::Close { of }, crate::handoff::A_TICKET_TAKES_AT_MOST)? {
        Answered::Closed { of, name, left } => Ok(format!(
            "{SAYS} closed '{name}' (chat {of}). Its report stays on its dispatch record; the \
             Dispatches tab shows it.{}",
            left.map(|left| format!(" {left}")).unwrap_or_default()
        )),
        _ => Err(not_asked_for("close")),
    }
}

/// `purlis dispatch read <chat>`: what task `of` said last and the commands it ran (#1981).
pub fn read(of: u32) -> Result<String, CliError> {
    match asked(What::Output { of }, crate::handoff::A_TICKET_TAKES_AT_MOST)? {
        Answered::Output {
            of,
            name,
            finals,
            ran,
        } => {
            let output = dispatched::output_text(&name, of, &finals, &ran);
            // And what became of this chat's messages to it (#3902, #3904): one more ask, and
            // nothing said where the app does not answer it.
            let messages = match asked(What::List, crate::handoff::A_TICKET_TAKES_AT_MOST) {
                Ok(Answered::Listed { messages, .. }) => messages
                    .into_iter()
                    .filter(|record| record.to_all || record.to.iter().any(|to| to.chat == of))
                    .collect(),
                _ => Vec::new(),
            };
            Ok(match dispatchtalk::records_text(&messages) {
                Some(messages) => format!("{output}\n\n{messages}"),
                None => output,
            })
        }
        _ => Err(not_asked_for("read")),
    }
}

/// `purlis dispatch cancel <chat>`: ends task `of`'s turn and asks it for a short report.
pub fn cancel(of: u32) -> Result<String, CliError> {
    match asked(What::Cancel { of }, crate::handoff::A_TICKET_TAKES_AT_MOST)? {
        Answered::Cancelling { of, name } => Ok(format!(
            "{SAYS} cancelling '{}' (chat {of}). Its report reaches this chat with the \
             outcome `cancelled`. Where purlis may send its chat keys, its turn is ended now \
             and it is asked for one short report of what it did. Where it may not (the chat \
             has shown the person a prompt this turn, the person has typed in it, or its \
             harness is one purlis does not type into), the cancel takes effect when that \
             turn ends. `purlis dispatch wait {of}` waits for the report here.",
            purlis_core::personas::one_line(&name)
        )),
        // **Its chat never started** (#8371): the app ended its dispatch, and there is no
        // turn to end and no report to come.
        Answered::Closed { of, name, .. } => Ok(format!(
            "{SAYS} cancelled '{}' (chat {of}): its chat never started, so purlis ended its \
             dispatch as one that did not start. No report comes from it. A branch folder cut \
             for it can be removed now.",
            purlis_core::personas::one_line(&name)
        )),
        _ => Err(not_asked_for("cancel")),
    }
}

/// `purlis dispatch cancel --waiting <number>` (#9940): cancels this chat's own task waiting on
/// a question about the sandbox, by its number there. It never starts.
pub fn cancel_waiting(waiting: u32) -> Result<String, CliError> {
    match asked(
        What::CancelWaiting { waiting },
        crate::handoff::A_TICKET_TAKES_AT_MOST,
    )? {
        Answered::CancelledWaiting { waiting, name } => Ok(format!(
            "{SAYS} cancelled '{}' (waiting as number {waiting}): it waited on the person's \
             answer about the sandbox and never started, so it never will. No report comes \
             from it.",
            purlis_core::personas::one_line(&name)
        )),
        _ => Err(not_asked_for("cancel")),
    }
}

/// The brief on stdin, or the sentence saying why there is none.
///
/// Asked of the terminal before any read, as a handoff's is: a read on a terminal blocks for
/// ever with nothing on screen to say why.
fn read_brief() -> Result<String, String> {
    let stdin = std::io::stdin();
    if stdin.is_terminal() {
        return Err(format!(
            "{SAYS} reads its brief from stdin, and stdin here is a terminal. {NOTHING} \
             {HEREDOC}"
        ));
    }
    let mut bytes = Vec::new();
    if stdin.lock().read_to_end(&mut bytes).is_err() {
        return Err(format!(
            "{SAYS} this shell has no stdin to read a brief from. {NOTHING} {HEREDOC}"
        ));
    }
    String::from_utf8(bytes)
        .map_err(|_| format!("{SAYS} the brief on stdin is not UTF-8 text. {NOTHING}"))
}

#[cfg(test)]
mod tests;
