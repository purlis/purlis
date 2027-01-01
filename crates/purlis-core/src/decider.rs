// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What answers a chat's quick questions** (#10617, ADR 0134): whether anybody is at it, which
//! policy it runs under and why, what its project needs of the person, where it and the chats
//! around it work, and which chats there are.
//!
//! **One decider, written once** ([`answer`]), over a [`Record`] of the project's chats. The
//! project's **home**, its session host, answers its own chats from the record it keeps
//! ([`Home`]), whether a window is there or not. The window answers with the same code from its
//! own record the chats no home answers: a runner's, which report to their desktop's window, one
//! its home was not told of yet, and every chat of a host too old to decide, or of none.
//!
//! # What the home knows, and who says it
//!
//! The home keeps, of each chat, the facts only the window knows ([`ChatFacts`]). The window tells
//! them over its own link ([`Telling`]), as each changes, and the home keeps them in memory while
//! it holds the project. They are never read from the project's files: a chat that runs with no
//! sandbox can write those. A home that starts again knows none until a window tells it, and what
//! it does not know it does not answer, which each asker reads as the strict answer.
//!
//! **What the home holds only gets stricter by what it hears itself** ([`Home`]): a report lowers
//! a chat's attendance, whatever the window told, and no telling raises it again. A press of
//! Accept is the run's it reached, so it goes as that program ends.
//!
//! **The policy is verified here or not at all.** A home that is purlis's app reads the person's
//! acceptance as the window does. One that is not (`purlis serve`) lets a window answer where one
//! is, and otherwise runs every family enforced and says that is why
//! ([`crate::enforcement::unchecked`]).

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::active::Place;
use crate::attendance::Fact;
use crate::awareness::{self, Asker, Known, Prompt, Tell};
use crate::catalogue::chats;
use crate::dispatchliveness::{Heard, Liveness, Restart};
use crate::dispatchrecord::{self, ChatRef, Record as Dispatched};
use crate::dispatchunattended::Attendance;
use crate::hookwire::{Answer, Ask, ChatsAsk, PolicyLogAsk};
use crate::prerequisites::{self, Reason};
use crate::reopen::{HandedFrom, Mode, Owed};
use crate::state::{Board, State};

pub mod alone;
mod dispatches;
pub mod gives;
mod home;
mod settles;
#[cfg(unix)]
mod stops;
pub mod word;
pub use dispatches::AsAsker;
pub use home::{Decides, Home, HomeHolds, NotKnown, StopUnderWay, StopsHere, Telling};
use settles::ToldSettled;
pub use settles::{Settled, WroteRecord};

/// **Whether a chat's home can carry a stop of it to its end** (#2226), by what its window tells of it:
/// the home judges each press by it, and a window which presses it leaves to the home. Not a
/// handed-off chat, whose word goes on no record of a task, which is all the home writes; nor one that
/// waits on its request, is hibernated, or is of a harness its window does not name.
pub fn home_can_stop(one: &ChatFacts) -> bool {
    let from = one.from.as_ref();
    let handed_off = from.is_some_and(|from| from.mode == Mode::Handoff);
    let waits = from.is_some_and(|from| from.report.request().is_some());
    !waits && !handed_off && !one.hibernated && harness_of(one).is_some()
}

/// The harness chat `one` runs, as its window named it.
fn harness_of(one: &ChatFacts) -> Option<crate::harness::Harness> {
    one.harness
        .as_deref()
        .and_then(crate::harness::Harness::of_registry_or_kind)
}

/// **One open chat, as the window holds it**: what a question is answered from that no board and
/// no file says. Names, places and times, never a word a chat wrote or its arguments.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ChatFacts {
    /// The app's number for it.
    pub chat: u32,
    /// Its lasting id (ADR 0066); none for one given none yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Its name, as the person sees it.
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub persona: Option<String>,
    /// Its harness, by the project's word for it; none for a shell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub harness: Option<String>,
    /// Its workspace; none for the project's root.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace: Option<String>,
    /// The chat that asked for it, with its chain floor; none for one the person opened.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<HandedFrom>,
    /// The lineage it is in, by the lasting id of the chat the person started
    /// ([`crate::reopen::Chat::lineage_root`]); none where that is not known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lineage: Option<String>,
    /// When its run began, in seconds since 1970 ([`awareness::run_started`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_started: Option<i64>,
    /// Whether anybody is at it; none where that is not held, which reads as nobody.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attendance: Option<Fact>,
    /// Whether the person pressed Accept since it started ([`crate::enforcement::Presses`]).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pressed: bool,
    /// Whether it reads Stuck?.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stuck: bool,
    /// Whether its folder holds uncommitted work; none where that is not known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left_work: Option<bool>,
    /// Whether a permission ask of it is open in the window.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub asks_open: bool,
    /// The turn a sandbox block's Notice went up in, while the person's ask over it is open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notice_in_turn: Option<u32>,
    /// **Whether the home's masks know every value it may repeat** (#10619), as its window judges
    /// it. The home relies on it only while that window's word stands ([`word::Word::stands`]):
    /// else the chat's asks are shown as a mask, and only a window allows one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub masks_know: bool,
    /// **Whether the home may settle its report while no window is there** (#2226): its window
    /// takes over what a home settled, and is neither stopping it nor has it cancelled. A window
    /// that does not take over never says so, and nothing of its chats is settled at home.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub settles_here: bool,
    /// **Whether the home may write its session record while no window is there** (#2226): its
    /// window takes over a record written so, and its Smart close with it. One that does not never
    /// says so, and the chat's record waits for a window, as before.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub records_here: bool,
    /// **What the home needs to decide a dispatch of its while no window is there** (#2226): none
    /// from a window that says none, whose chats' dispatches wait for a window, as before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub as_asker: Option<Box<AsAsker>>,
    /// Whether it is being smart-closed and its prompt has reached it: its tab closes on its record.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub smart_closing: bool,
    /// Whether the person typed in its pane (#1442), which its report says.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stepped_in: bool,
    /// Whether it is hibernated: its program rests, and it has not ended.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hibernated: bool,
    /// When it last ran a command or sent a note.
    #[serde(default)]
    pub heard: Heard,
    /// How it stands across the app's last restart.
    #[serde(default)]
    pub restart: Restart,
}

impl ChatFacts {
    /// It, as a dispatch record names a chat.
    fn as_recorded(&self) -> ChatRef {
        ChatRef {
            chat: self.chat,
            id: self.id.clone(),
            name: self.name.clone(),
            persona: self.persona.clone(),
        }
    }
}

/// A task a launch could not start again, which its asking chat is told of.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Unstarted {
    pub asker: u32,
    pub chat: u32,
    pub name: String,
}

/// **What the window holds of the project besides its open chats.**
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProjectFacts {
    /// The numbers of the chats still starting.
    #[serde(default)]
    pub starting: Vec<u32>,
    /// The ids of the chats that have not come back since the launch.
    #[serde(default)]
    pub not_back: Vec<String>,
    /// The tasks a launch could not start again.
    #[serde(default)]
    pub unstarted: Vec<Unstarted>,
    /// The prerequisites the person answered with the answer that grants nothing, this run: each
    /// by its digest and reasons.
    #[serde(default)]
    pub deferred: Vec<(String, Vec<Reason>)>,
}

/// **How one chat stands on the board.**
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stands {
    pub state: State,
    /// It is in the needs-you queue.
    pub needs_you: bool,
    /// It is stopped on a prompt in its terminal.
    pub on_its_prompt: bool,
    /// Its turn ended on work of its own that wakes it.
    pub own_work: bool,
    /// How many turns it has taken this run.
    pub turns: u32,
}

impl Stands {
    /// Chat `chat` on `board`.
    pub fn on(board: &Board, chat: u32) -> Self {
        Self {
            state: board.state(chat),
            needs_you: board.needs_you().contains(&chat),
            on_its_prompt: board.waits_on_its_prompt(chat),
            own_work: board.own_work(chat).is_some(),
            turns: board.turns(chat),
        }
    }
}

/// **The record of one project's chats that its questions are answered from.**
pub trait Record {
    /// The project's root, as whoever holds it resolved it.
    fn root(&self) -> &Path;
    /// Whether this process can verify what the person accepted of the project's policy: purlis's
    /// app alone can.
    fn checks_the_policy(&self) -> bool {
        crate::enforcement::in_the_app()
    }
    /// Open chat `chat`.
    fn chat(&self, chat: u32) -> Option<ChatFacts>;
    /// Every open chat, by number.
    fn chats(&self) -> Vec<ChatFacts>;
    fn project(&self) -> ProjectFacts;
    /// How chats stand on the board now.
    fn stands(&self, chats: &[u32]) -> HashMap<u32, Stands>;
    /// When chat `chat` last moved on the board, in seconds since 1970.
    fn last_moved(&self, chat: u32) -> Option<i64>;
    /// What the project needs of the person now.
    fn prerequisites(&self) -> prerequisites::List;
    /// `with` what chat `chat` was last told of where it works, which is kept as it leaves it.
    fn told(&self, chat: u32, with: &mut dyn FnMut(&mut awareness::Told));
    /// The running dispatches `asker` asked for whose chat is nowhere `here`.
    fn orphaned(&self, asker: &ChatRef, here: &dyn Fn(&ChatRef) -> bool) -> Vec<Dispatched>;
    /// `with` the project's dispatch records, as history lists them.
    fn drawn(&self, with: &mut dyn FnMut(&[Dispatched]));
}

/// **The answer to `ask`**, of a chat `record` has open; none where it is no question of this
/// decider's, or of a chat the record does not have. `still_waits` says whether whoever asked is
/// still there to read it.
pub fn answer(record: &dyn Record, ask: &Ask, still_waits: &dyn Fn() -> bool) -> Option<Answer> {
    if !matches!(
        ask,
        Ask::Attendance(_)
            | Ask::Policy(_)
            | Ask::PolicyLog(_)
            | Ask::Prerequisites(_)
            | Ask::WhereWorking(_)
            | Ask::Chats(_)
    ) {
        return None;
    }
    let chat = ask.chat();
    let me = record.chat(chat)?;
    // What is drawn of the chats around it is drawn for one of them.
    if matches!(ask, Ask::WhereWorking(_) | Ask::Chats(_))
        && !record.chats().iter().any(|one| one.chat == chat)
    {
        return None;
    }
    Some(match ask {
        // What the line says can only lower the answer, never the fact, which only the chat's
        // reports move (T1-18, R-109).
        Ask::Attendance(asked) => Answer::Attended {
            attended: me.attendance.is_some_and(|fact| {
                fact.hearing(asked.unattended, asked.claude_code_mode) == Attendance::Attended
            }),
        },
        Ask::Policy(_) => policy(record, &me),
        Ask::PolicyLog(line) => match log_line(record.root(), &me, line) {
            Ok(()) => policy(record, &me),
            Err(why) => Answer::No { why },
        },
        Ask::Prerequisites(_) => needs(record),
        Ask::WhereWorking(asks) => working(record, &me, asks.tell, still_waits)?,
        Ask::Chats(asks) => match listed_for(record, &me, asks) {
            Ok(data) => Answer::Chats { data },
            Err(why) => Answer::No { why },
        },
        _ => return None,
    })
}

/// **How each family runs for chat `me`** (Q308): the policy in force for the project, never
/// looser than its chain (Q308a, Q308b), and which families an unaccepted policy alone enforces,
/// which the hook's refusals name as their cause (ADR 0130 §7). In a process that cannot verify
/// what the person accepted, every family enforced, and that said.
fn policy(record: &dyn Record, me: &ChatFacts) -> Answer {
    let (root, checks) = (record.root(), record.checks_the_policy());
    let policy = if checks {
        crate::enforcement::in_force(root)
    } else {
        crate::enforcement::unchecked(root)
    }
    .for_chat(crate::reopen::chain_floor(me.from.as_ref()));
    Answer::Policy {
        spelled: policy.spelled(),
        unaccepted: policy.unaccepted_keys(),
        // Only the person's press since this chat started lifts its start's floor (#7729), and
        // only an answer made from what they accepted runs without it.
        pressed: checks && me.pressed,
        unchecked: !checks,
    }
}

/// **Writes one log line chat `me`'s process handed over** ([`Ask::PolicyLog`]), or says why not.
fn log_line(root: &Path, me: &ChatFacts, line: &PolicyLogAsk) -> Result<(), String> {
    use crate::enforcement::{self, Family};
    let Some(id) = &me.id else {
        return Err(format!(
            "purlis kept no log line: chat {} is not open in this project",
            line.chat
        ));
    };
    let Some(family) = Family::of_key(&line.family) else {
        return Err("purlis kept no log line: it names no family of the policy".to_owned());
    };
    if !enforcement::known_rule(family, &line.rule) {
        return Err(format!(
            "purlis kept no log line: it names no rule of {}",
            family.key()
        ));
    }
    if let Some(host) = &line.host
        && !enforcement::is_host_and_port(host)
    {
        return Err("purlis kept no log line: its host is no host:port".to_owned());
    }
    enforcement::write_line(root, id, family, &line.rule, line.host.as_deref());
    Ok(())
}

/// **What the project needs of the person** (ADR 0130 §2), in the payload the window is told.
fn needs(record: &dyn Record) -> Answer {
    serde_json::to_value(prerequisites::told::Prerequisites::of(
        record.root().display().to_string(),
        &record.prerequisites(),
    ))
    .map_or_else(
        |why| Answer::No {
            why: format!("purlis could not say what this project needs: {why}"),
        },
        |data| Answer::Prerequisites { data },
    )
}

/// **Where chat `me` is working** (#1450): who asked for it, its sibling tasks and the other
/// chats running as its persona, from the record of every open chat, with each one's state. A
/// turn's answer also carries the roster of its own tasks, held to what it was last told (#9570):
/// whether each is alive, and the ones orphaned by a restart (#3900, #3932).
fn working(
    record: &dyn Record,
    me: &ChatFacts,
    tell: Tell,
    still_waits: &dyn Fn() -> bool,
) -> Option<Answer> {
    let chats = record.chats();
    let numbers: Vec<u32> = chats.iter().map(|one| one.chat).collect();
    let stands = record.stands(&numbers);
    let known: Vec<Known> = chats
        .iter()
        .map(|one| known(one, stands.get(&one.chat).copied()))
        .collect();
    let mut working = None;
    record.told(me.chat, &mut |told| {
        working = awareness::answer(&known, me.chat, tell, told);
    });
    let mut working = working?;
    if tell == Tell::Turn {
        let now = std::time::SystemTime::now();
        let alive = |task: u32| {
            let one = chats.iter().find(|one| one.chat == task)?;
            Some(liveness(one, stands.get(&task).copied(), now))
        };
        let with = working
            .with_liveness(alive)
            .with_orphans(orphans(record, me, &chats));
        // Kept as told only where its hook still waits for the answer: one that timed out never
        // reads it, so its next turn is told it again.
        let mut since = None;
        record.told(me.chat, &mut |told| {
            let (listed, roster) = with.clone().roster_since(told);
            if still_waits() {
                told.roster_delivered(roster);
            }
            since = Some(listed);
        });
        working = since?;
    }
    Some(Answer::Working(Box::new(working)))
}

/// Chat `one`, as a picture of where chats work is drawn from.
fn known(one: &ChatFacts, stands: Option<Stands>) -> Known {
    Known {
        chat: one.chat,
        name: one.name.clone(),
        persona: one.persona.clone(),
        workspace: one
            .workspace
            .clone()
            .map_or(Place::PlaneRoot, Place::Workspace),
        state: stands.map_or(State::Unknown, |stands| stands.state),
        own_work: stands.is_some_and(|stands| stands.own_work),
        started: one.run_started,
        // The lineage it is in, as a dispatch counts it (#1455).
        lineage: one.lineage.clone(),
        from: one.from.as_ref().map(|from| Asker {
            chat: from.chat,
            name: from.name.clone(),
            reported: from.report.reported(),
            mode: from.mode.into(),
            owes: from.report == Owed::Due,
            report: from.report,
            long: from.long,
        }),
        asking: stands.and_then(|stands| prompt(one, stands)),
    }
}

/// **What chat `one` is stopped on for the person**, as the chat that asked for it is told: a
/// permission its harness asked on the hook purlis holds, another prompt its harness said it
/// waits on, or a sandbox block's Notice raised in the turn it ended on (#1663).
fn prompt(one: &ChatFacts, stands: Stands) -> Option<Prompt> {
    if one.asks_open {
        Some(Prompt::Permission)
    } else if stands.on_its_prompt {
        Some(Prompt::Other)
    } else if stands.state == State::Waiting && one.notice_in_turn == Some(stands.turns) {
        Some(Prompt::SandboxBlock)
    } else {
        None
    }
}

/// Whether open task `one` is alive at `now` (#3900). A hibernated chat has not ended.
fn liveness(one: &ChatFacts, stands: Option<Stands>, now: std::time::SystemTime) -> Liveness {
    let ended = stands.is_some_and(|stands| matches!(stands.state, State::Done | State::Failed));
    one.heard
        .liveness(one.hibernated || !ended, one.restart, now)
}

/// **The tasks of chat `me` orphaned by a restart**, by number and name: the ones a launch could
/// not start again, and the ones only their dispatch records know (#3932).
fn orphans(
    record: &dyn Record,
    me: &ChatFacts,
    chats: &[ChatFacts],
) -> Vec<(u32, String, Liveness)> {
    let project = record.project();
    let held = |number: u32| {
        project.starting.contains(&number) || chats.iter().any(|one| one.chat == number)
    };
    let here = |worker: &ChatRef| {
        // Its start is under way (#8371): listed as starting, never as an orphan.
        project.starting.contains(&worker.chat)
            || worker.id.as_ref().is_some_and(|id| {
                chats.iter().any(|one| one.id.as_ref() == Some(id)) || project.not_back.contains(id)
            })
    };
    project
        .unstarted
        .iter()
        .filter(|task| task.asker == me.chat)
        .map(|task| (task.chat, task.name.clone(), Liveness::orphaned()))
        .chain(
            record
                .orphaned(&me.as_recorded(), &here)
                .iter()
                .map(|task| {
                    (
                        dispatchrecord::orphans_number(task, held),
                        task.task
                            .clone()
                            .unwrap_or_else(|| task.worker.chat.name.clone()),
                        dispatchrecord::orphans_liveness(task),
                    )
                }),
        )
        .collect()
}

/// **The `chats` tool's answer for chat `me`** (#6235): the chats of its own workspace, by the
/// record of where it works, never by anything the line says.
fn listed_for(
    record: &dyn Record,
    me: &ChatFacts,
    ask: &ChatsAsk,
) -> Result<serde_json::Value, String> {
    let Some(workspace) = &me.workspace else {
        return Err(
            "chats lists a workspace's chats, and this chat works at the project's root".to_owned(),
        );
    };
    let asked = chats::Asked {
        history: ask.history,
        limit: ask.limit.unwrap_or(chats::HISTORY_DEFAULT),
    };
    if !(1..=chats::HISTORY_MOST).contains(&asked.limit) {
        return Err(format!(
            "limit is a whole number from 1 to {}",
            chats::HISTORY_MOST
        ));
    }
    Ok(listed(record, workspace, asked))
}

/// **The `purlis.chats` data of workspace `workspace`** (#6235), from the record of every open
/// chat, the board and the dispatch records: names, states and times only.
pub fn listed(record: &dyn Record, workspace: &str, asked: chats::Asked) -> serde_json::Value {
    let facts = record.chats();
    let numbers: Vec<u32> = facts.iter().map(|one| one.chat).collect();
    let stands = record.stands(&numbers);
    let ledger = dispatchrecord::ledger(record.root());
    let mut open: Vec<chats::Chat> = facts
        .iter()
        .map(|one| {
            // How it ended, by its record, and its newest session record.
            let dispatch = ledger.latest_for(record.root(), &one.as_recorded());
            chats::Chat {
                facts: marked(one, stands.get(&one.chat).copied(), dispatch.as_ref()),
                last_activity: record.last_moved(one.chat),
                session_record: dispatch
                    .and_then(|task| dispatchrecord::worker_last_record(record.root(), &task))
                    .and_then(|path| chats::record_file(&path, workspace)),
                ..row(one)
            }
        })
        .collect();
    count_tasks_at_work(&mut open);
    if !asked.history {
        return chats::answer(record.root(), &open, &[], workspace, asked);
    }
    let mut data = serde_json::Value::Null;
    record.drawn(&mut |records| {
        data = chats::answer(record.root(), &open, records, workspace, asked);
    });
    data
}

/// What a list of chats names a chat numbered `number` with the lasting id `id` by.
pub fn listed_id(number: u32, id: Option<&String>) -> String {
    id.filter(|id| !id.is_empty())
        .cloned()
        .unwrap_or_else(|| chats::number_id(number))
}

/// Chat `one`'s row, with nothing read off the board yet.
fn row(one: &ChatFacts) -> chats::Chat {
    chats::Chat {
        id: listed_id(one.chat, one.id.as_ref()),
        name: one.name.clone(),
        persona: one.persona.clone(),
        harness: one.harness.clone(),
        workspace: one.workspace.clone(),
        parent: one.from.as_ref().map(|from| chats::Parent {
            id: listed_id(from.chat, from.id.as_ref()),
            relation: match from.mode {
                Mode::Task => chats::Relation::Dispatched,
                Mode::Handoff => chats::Relation::HandedOffFrom,
            },
            workspace: match &from.workspace {
                Place::Workspace(name) => Some(name.clone()),
                Place::PlaneRoot => None,
            },
        }),
        facts: chats::Facts::default(),
        started: one
            .id
            .as_deref()
            .and_then(awareness::started_of)
            .or(one.run_started),
        last_activity: None,
        session_record: None,
    }
}

/// What chat `one`'s state is read from. A shell nothing has reported for has no board state.
fn marked(one: &ChatFacts, stands: Option<Stands>, dispatch: Option<&Dispatched>) -> chats::Facts {
    let state = stands.map_or(State::Unknown, |stands| stands.state);
    chats::Facts {
        board: (one.harness.is_some() || state != State::Unknown).then_some(state),
        needs_you: stands.is_some_and(|stands| stands.needs_you),
        stuck: one.stuck,
        task: task_facts(one.from.as_ref(), || {
            dispatchrecord::outcome_word(dispatch?).map(str::to_owned)
        }),
        tasks_at_work: 0,
        own_work: stands.is_some_and(|stands| stands.own_work),
        left_work: one.left_work,
    }
}

/// A task's record, as the facts read it: its report, and how it ended once it has one.
fn task_facts(
    from: Option<&HandedFrom>,
    outcome: impl FnOnce() -> Option<String>,
) -> Option<chats::TaskFacts> {
    let from = from.filter(|from| from.mode == Mode::Task)?;
    let report = match from.report {
        Owed::Sent | Owed::Again | Owed::Waiting { .. } => chats::Report::Sent,
        Owed::Failed => chats::Report::Failed,
        Owed::Due | Owed::Nothing => chats::Report::Owed,
    };
    let outcome = (report != chats::Report::Owed).then(outcome).flatten();
    Some(chats::TaskFacts { report, outcome })
}

/// **The tasks at work below each chat of `open`**, whatever workspace either works in: the
/// running tasks that name it as their asker. Only a task is below its asker: a handoff's chat is
/// in no chat's count (#1492).
fn count_tasks_at_work(open: &mut [chats::Chat]) {
    let working: Vec<String> = open
        .iter()
        .filter(|chat| chat.facts.board == Some(State::Running))
        .filter_map(|chat| chat.parent.as_ref())
        .filter(|parent| parent.relation == chats::Relation::Dispatched)
        .map(|parent| parent.id.clone())
        .collect();
    for chat in open {
        chat.facts.tasks_at_work =
            u32::try_from(working.iter().filter(|id| **id == chat.id).count()).unwrap_or(u32::MAX);
    }
}

fn lock<T>(held: &Mutex<T>) -> MutexGuard<'_, T> {
    held.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests;
