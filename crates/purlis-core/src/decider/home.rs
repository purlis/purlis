// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The home's own record of its chats, and the decider the host is given** (#10617, ADR 0134):
//! [`Decides`], injected into the session host as what composes and runs its chats is, opens one
//! [`Home`] for each project the host holds.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::SystemTime;

use super::*;
use crate::dispatchliveness::Did;
use crate::dispatchrecord::{Drawing, Running};
use crate::hookwire::Output;
use crate::hookwire::relay::Heard as Line;

/// **What the window tells the home of its chats**: what changed since it last told it.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Telling {
    /// Whether this is every open chat, as a window that takes the project tells first: a chat
    /// not in it is gone.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub whole: bool,
    /// Each chat that opened or changed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub chats: Vec<ChatFacts>,
    /// Each chat that closed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gone: Vec<u32>,
    /// The project's own, where it changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<ProjectFacts>,
    /// The person pressed Accept in this window since it last told the home: the key an
    /// acceptance is sealed with may be a new one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub accepted: bool,
}

/// **What the home holds that the window should too**: each chat it was told is attended that it
/// heard itself is not, by number and id. The window lowers its own.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct HomeHolds {
    #[serde(default)]
    pub unattended: Vec<(u32, Option<String>)>,
}

/// What a home holds of one project, in memory while the host holds the project.
#[derive(Default)]
struct Holds {
    chats: BTreeMap<u32, ChatFacts>,
    project: ProjectFacts,
    /// When each chat last moved on the board, in seconds since 1970.
    moved: HashMap<u32, i64>,
    /// What each chat was last told of where it works.
    told: HashMap<u32, awareness::Told>,
    /// The fact of each chat a window that took the project had not put back yet: what it is told
    /// of that chat later is held to it.
    away: Vec<Away>,
}

/// What the home keeps of a chat no window names now.
struct Away {
    /// Its last number.
    chat: u32,
    id: Option<String>,
    fact: Fact,
}

/// **One held project's decider in its home.**
pub struct Home {
    root: PathBuf,
    holds: Mutex<Holds>,
    running: Mutex<Running>,
    drawing: Mutex<Drawing>,
}

impl Home {
    /// The decider of the project at `root`, told of no chat yet.
    pub fn of(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            holds: Mutex::default(),
            running: Mutex::default(),
            drawing: Mutex::default(),
        }
    }

    /// **Keeps what the window tells**, and answers what the home holds against it.
    ///
    /// A chat the home already holds, by its number and its id, is never made more attended by a
    /// telling: what the home heard while no window was there stands, also where a window puts
    /// the chat back only after it told every chat it had.
    pub fn keep(&self, _link: u64, telling: Telling) -> HomeHolds {
        if telling.accepted {
            crate::secrets::seal::read_the_key_again();
        }
        let mut holds = lock(&self.holds);
        let mut lower = HomeHolds::default();
        let told: Vec<u32> = telling.chats.iter().map(|one| one.chat).collect();
        if telling.whole {
            holds.put_away();
        }
        for mut one in telling.chats {
            let before = holds
                .chats
                .get(&one.chat)
                .filter(|held| held.id.is_none() || held.id == one.id);
            if let Some(before) = before {
                one.heard = one.heard.or_later(before.heard);
            }
            let held = lowest(
                before.and_then(|held| held.attendance),
                holds.back(one.chat, one.id.as_deref()),
            );
            if let Some(held) = held {
                let said = one.attendance.unwrap_or(held);
                let kept = said.no_more_attended_than(held);
                if kept.unattended() && !said.unattended() {
                    lower.unattended.push((one.chat, one.id.clone()));
                }
                one.attendance = Some(kept);
            }
            holds.chats.insert(one.chat, one);
        }
        if let Some(project) = telling.project {
            holds.project = project;
        }
        if telling.whole {
            let kept = holds.chats.keys();
            let gone: Vec<u32> = kept.filter(|chat| !told.contains(chat)).copied().collect();
            for chat in gone {
                holds.forget(chat);
            }
        }
        for chat in telling.gone {
            holds.close(chat);
        }
        lower
    }

    /// `link` holds the project now.
    pub fn held_by(&self, _link: u64) {}

    /// `link` holds the project no more.
    pub fn let_go_by(&self, _link: u64) {}

    /// The board said `chat` moved, at `now` in seconds since 1970.
    pub fn moved(&self, chat: u32, now: i64) {
        lock(&self.holds).moved.insert(chat, now);
    }

    /// **The channel admitted `line`**: a report lowers its chat's attendance, whoever else
    /// hears it, and never raises it. A command the chat ran is when it was last heard from.
    pub fn heard(&self, line: &Line) {
        let mut holds = lock(&self.holds);
        match line {
            Line::Report(report) => {
                if let Some(one) = holds.chats.get_mut(&report.chat) {
                    if let Some(fact) = &mut one.attendance {
                        fact.heard(report);
                    }
                    return;
                }
                for one in &mut holds.away {
                    if one.chat == report.chat {
                        one.fact.heard(report);
                    }
                }
            }
            Line::Output(output) if matches!(output.turn_output, Output::Ran { .. }) => {
                if let Some(one) = holds.chats.get_mut(&output.chat) {
                    one.heard.did(Did::RanACommand, SystemTime::now());
                }
            }
            _ => {}
        }
    }

    /// Chat `chat`'s program ended: a press reached that run, and the next starts under what is
    /// accepted then.
    pub fn ended(&self, chat: u32) {
        if let Some(one) = lock(&self.holds).chats.get_mut(&chat) {
            one.pressed = false;
        }
    }

    /// Chat `chat` is closed.
    pub fn closed(&self, chat: u32) {
        lock(&self.holds).close(chat);
    }

    /// **No window holds the project now**: the asks it drew are nobody's to answer until one is
    /// back, and nobody watches whether a chat is stuck.
    pub fn no_window(&self) {
        for one in lock(&self.holds).chats.values_mut() {
            one.asks_open = false;
            one.notice_in_turn = None;
            one.stuck = false;
        }
    }

    /// What it holds of chat `chat`.
    #[cfg(test)]
    pub(super) fn held(&self, chat: u32) -> Option<ChatFacts> {
        lock(&self.holds).chats.get(&chat).cloned()
    }

    /// The answer to `ask`, with `board` the board the channel keeps, read only where the
    /// question needs it.
    pub fn answer(
        &self,
        ask: &Ask,
        board: &dyn Fn() -> Board,
        still_waits: &dyn Fn() -> bool,
    ) -> Option<Answer> {
        // A chat the window has not put back yet is asked of the window, but for this: the home
        // knows it is unattended, and the window may not yet.
        if let Ask::Attendance(asked) = ask
            && lock(&self.holds).away_unattended(asked.chat)
        {
            return Some(Answer::Attended { attended: false });
        }
        answer(&Reading { home: self, board }, ask, still_waits)
    }
}

impl Holds {
    /// Chat `chat` is closed. A chat kept away that had the same number and another id is not it.
    fn close(&mut self, chat: u32) {
        let open = self.chats.get(&chat).map(|one| one.id.clone());
        self.away.retain(|one| {
            let another = open
                .as_ref()
                .is_some_and(|id| one.id.is_some() && one.id != *id);
            one.chat != chat || another
        });
        self.forget(chat);
    }

    fn forget(&mut self, chat: u32) {
        self.chats.remove(&chat);
        self.moved.remove(&chat);
        self.told.remove(&chat);
    }

    /// **Keeps the fact of every chat held**, as a window takes the project: it puts its chats
    /// back one by one, so a chat it has still to name may be running, and nothing may raise it
    /// once it is named.
    fn put_away(&mut self) {
        for one in self.chats.values() {
            if let Some(fact) = one.attendance {
                self.away.push(Away {
                    chat: one.chat,
                    id: one.id.clone(),
                    fact,
                });
            }
        }
    }

    /// The fact kept of chat `chat`, of id `id`, while no window named it: let go of, as it is
    /// named now. By its id, whatever its number is now, or by its number where it had no id.
    fn back(&mut self, chat: u32, id: Option<&str>) -> Option<Fact> {
        let mut fact = None;
        self.away.retain(|one| {
            let it = match &one.id {
                Some(kept) => id == Some(kept.as_str()),
                None => one.chat == chat,
            };
            if it {
                fact = lowest(fact, Some(one.fact));
            }
            !it
        });
        fact
    }

    /// Whether chat `chat` is held only as one no window names now, and is unattended.
    fn away_unattended(&self, chat: u32) -> bool {
        !self.chats.contains_key(&chat)
            && self
                .away
                .iter()
                .any(|one| one.chat == chat && one.fact.unattended())
    }
}

/// The less attended of two facts of one chat, where either is held.
fn lowest(one: Option<Fact>, other: Option<Fact>) -> Option<Fact> {
    match (one, other) {
        (Some(one), Some(other)) => Some(one.no_more_attended_than(other)),
        (one, other) => one.or(other),
    }
}

/// A [`Home`], read for one question.
struct Reading<'a> {
    home: &'a Home,
    board: &'a dyn Fn() -> Board,
}

impl Record for Reading<'_> {
    fn root(&self) -> &Path {
        &self.home.root
    }

    fn chat(&self, chat: u32) -> Option<ChatFacts> {
        lock(&self.home.holds).chats.get(&chat).cloned()
    }

    fn chats(&self) -> Vec<ChatFacts> {
        lock(&self.home.holds).chats.values().cloned().collect()
    }

    fn project(&self) -> ProjectFacts {
        lock(&self.home.holds).project.clone()
    }

    fn stands(&self, chats: &[u32]) -> HashMap<u32, Stands> {
        let board = (self.board)();
        chats
            .iter()
            .map(|chat| (*chat, Stands::on(&board, *chat)))
            .collect()
    }

    fn last_moved(&self, chat: u32) -> Option<i64> {
        lock(&self.home.holds).moved.get(&chat).copied()
    }

    fn prerequisites(&self) -> prerequisites::List {
        prerequisites::evaluate(&self.home.root).answered_with(&self.project().deferred)
    }

    fn told(&self, chat: u32, with: &mut dyn FnMut(&mut awareness::Told)) {
        with(lock(&self.home.holds).told.entry(chat).or_default());
    }

    fn orphaned(&self, asker: &ChatRef, here: &dyn Fn(&ChatRef) -> bool) -> Vec<Dispatched> {
        lock(&self.home.running)
            .orphaned(&self.home.root, asker, here)
            .into_iter()
            .cloned()
            .collect()
    }

    fn drawn(&self, with: &mut dyn FnMut(&[Dispatched])) {
        with(&lock(&self.home.drawing).drawn(&self.home.root).records);
    }
}

/// **What a session host answers its chats' quick questions with** (#10617): given to it by each
/// binary that serves one, the window's and `purlis serve`.
#[derive(Default)]
pub struct Decides {
    /// Told as a project's decider is opened, before it answers: the window's own host takes its
    /// place as purlis's app here, so it verifies what the person accepted.
    before: Option<Box<dyn Fn() + Send + Sync>>,
}

impl Decides {
    /// A decider in a process that is purlis's app once `before` has run.
    pub fn as_the_app(before: impl Fn() + Send + Sync + 'static) -> Self {
        Self {
            before: Some(Box::new(before)),
        }
    }
}

#[cfg(unix)]
impl purlis_host::Decide for Decides {
    fn open(&self, _project: &str, path: &Path) -> Option<Arc<dyn purlis_host::Decider>> {
        if let Some(before) = &self.before {
            before();
        }
        Some(Arc::new(Home::of(path)))
    }
}

#[cfg(unix)]
impl purlis_host::Decider for Home {
    fn decide(
        &self,
        ask: &serde_json::Value,
        asking: &dyn purlis_host::Asking,
    ) -> purlis_host::Decided {
        use purlis_host::Decided;
        let Ok(ask) = serde_json::from_value::<Ask>(ask.clone()) else {
            return Decided::NotMine;
        };
        let board = || {
            let mut board = Board::default();
            if let Ok(kept) = serde_json::from_value(asking.board()) {
                board.keep(kept);
            }
            board
        };
        let Some(answer) = self.answer(&ask, &board, &|| asking.still_waits()) else {
            return Decided::NotMine;
        };
        // What only the app can verify, which a window there still can. A log line is written
        // once, here: its asker reads no policy off the answer.
        let needs_the_app = matches!(ask, Ask::Policy(_) | Ask::Prerequisites(_));
        match serde_json::to_value(answer) {
            Ok(answer) if needs_the_app && !crate::enforcement::in_the_app() => {
                Decided::WithNoWindow(answer)
            }
            Ok(answer) => Decided::Answered(answer),
            Err(_) => Decided::NotMine,
        }
    }

    fn held_by(&self, link: u64) {
        Home::held_by(self, link);
    }

    fn let_go_by(&self, link: u64) {
        Home::let_go_by(self, link);
    }

    fn told(&self, link: u64, facts: serde_json::Value) -> Result<serde_json::Value, String> {
        // A fixed message: serde's own text can quote what the window sent.
        let telling = serde_json::from_value(facts)
            .map_err(|_| "what the window told of its chats could not be read".to_owned())?;
        serde_json::to_value(self.keep(link, telling)).map_err(|why| why.to_string())
    }

    fn heard(&self, _number: u32, line: &serde_json::Value) {
        if let Ok(line) = serde_json::from_value(line.clone()) {
            Home::heard(self, &line);
        }
    }

    fn moved(&self, number: u32) {
        Home::moved(self, number, jiff::Timestamp::now().as_second());
    }

    fn ended(&self, number: u32) {
        Home::ended(self, number);
    }

    fn closed(&self, number: u32) {
        Home::closed(self, number);
    }

    fn no_window(&self) {
        Home::no_window(self);
    }
}
