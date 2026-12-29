// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The home's own record of its chats, and the decider the host is given** (#10617, ADR 0134):
//! [`Decides`], injected into the session host as what composes and runs its chats is, opens one
//! [`Home`] for each project the host holds.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::SystemTime;

use super::*;
use crate::attendance::ClaudeCodeMode;
use crate::brokered::Records;
use crate::dispatchliveness::Did;
use crate::dispatchrecord::{Drawing, Running};
use crate::hookwire::relay::Heard as Line;
use crate::hookwire::{Output, Tickets};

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
    /// **What this window has taken over of what the home settled**, by the id each was told
    /// under ([`Settled::settlement`], [`WroteRecord::settlement`]). The home tells each until then.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub knows: Vec<String>,
}

/// **What the home holds that the window should too**: each chat it was told is attended that it
/// heard itself is not, by number and id. The window lowers its own.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct HomeHolds {
    #[serde(default)]
    pub unattended: Vec<(u32, Option<String>)>,
    /// Each report the home settled that no window has said it knows ([`Telling::knows`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub settled: Vec<Settled>,
    /// Each session record the home wrote that no window has said it knows.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wrote: Vec<WroteRecord>,
    /// A session record is still being written here, begun before a window was there: this window
    /// tells every chat again in a moment, and is told of it then.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub writing: bool,
}

/// What a home holds of one project, in memory while the host holds the project.
#[derive(Default)]
pub(super) struct Holds {
    pub(super) chats: BTreeMap<u32, ChatFacts>,
    project: ProjectFacts,
    /// When each chat last moved on the board, in seconds since 1970.
    moved: HashMap<u32, i64>,
    /// What each chat was last told of where it works.
    told: HashMap<u32, awareness::Told>,
    /// The fact of each chat a window that took the project had not put back yet: what it is told
    /// of that chat later is held to it.
    away: Vec<Away>,
    /// Each chat known only by what a window that holds the project no more told, while another
    /// holds it (#10773): nothing is answered from its facts until that one tells it, and what
    /// the home hears of it is still kept.
    aside: BTreeSet<u32>,
    /// What each chat with no fact here yet reported that may lower one, each once: its first
    /// fact is held to it (#10773).
    early: HashMap<u32, Vec<Lowers>>,
    /// Each link that holds the project now.
    pub(super) links: BTreeSet<u64>,
    /// The session records written here that no window has said it knows.
    pub(super) wrote: Vec<WroteRecord>,
    /// How many session records are being written here now.
    pub(super) writing: usize,
    /// The link whose window told the facts in use.
    by: Option<u64>,
}

/// What a report says that may lower its chat's fact, as [`Fact::heard`] reads it: its bypass bit
/// and its mode. What it does to the fact turns on how the chat was started.
type Lowers = (bool, Option<ClaudeCodeMode>);

/// What the home keeps of a chat no window names now.
struct Away {
    /// Its last number.
    chat: u32,
    id: Option<String>,
    fact: Fact,
}

/// **One held project's decider in its home.**
pub struct Home {
    pub(super) root: PathBuf,
    pub(super) holds: Mutex<Holds>,
    running: Mutex<Running>,
    drawing: Mutex<Drawing>,
    /// Held while a report is settled here or a session record is begun, and while a window takes
    /// the project: so what is settled is settled by one of them.
    pub(super) settling: Mutex<()>,
    /// The tickets this home minted, which it alone takes.
    pub(super) tickets: Tickets,
    /// How many session records each chat asked for here.
    pub(super) records: Records,
    /// What of the settled reports the window there was told.
    pub(super) told_settled: Mutex<ToldSettled>,
}

impl Home {
    /// The decider of the project at `root`, told of no chat yet.
    pub fn of(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            holds: Mutex::default(),
            running: Mutex::default(),
            drawing: Mutex::default(),
            settling: Mutex::default(),
            tickets: Tickets::default(),
            records: Records::default(),
            told_settled: Mutex::default(),
        }
    }

    /// **Keeps what the window tells**, and answers what the home holds against it.
    ///
    /// A chat the home already holds, by its number and its id, is never made more attended by a
    /// telling: what the home heard while no window was there stands, also where a window puts
    /// the chat back only after it told every chat it had.
    ///
    /// `link` is the window's. Refused, with nothing kept, from a link that holds the project no
    /// more while another does; and for a change alone, from a window that is not the one the
    /// facts in use are from. Refused, a window tells every chat it has, which is taken whoever
    /// told last: so two windows there at once each tell twice at most for a change of their own,
    /// and neither tells again for the other's.
    pub fn keep(&self, link: u64, telling: Telling) -> Result<HomeHolds, String> {
        if telling.accepted {
            crate::secrets::seal::read_the_key_again();
        }
        lock(&self.holds).takes_from(link, telling.whole)?;
        // Read and written on disk, so with nothing held that a question waits on.
        let settled = self.settled_of(&telling.chats, telling.whole, &telling.knows);
        let mut holds = lock(&self.holds);
        // Another window may have taken the project meanwhile.
        holds.takes_from(link, telling.whole)?;
        holds
            .wrote
            .retain(|one| !telling.knows.contains(&one.settlement));
        let mut lower = HomeHolds {
            settled,
            wrote: holds.wrote_of(&telling.chats),
            writing: holds.writing > 0,
            ..HomeHolds::default()
        };
        let told: Vec<u32> = telling.chats.iter().map(|one| one.chat).collect();
        holds.by = Some(link);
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
            if let Some(said) = one.attendance.or(held) {
                let mut kept = held.map_or(said, |held| said.no_more_attended_than(held));
                for (unattended, mode) in holds.early.remove(&one.chat).unwrap_or_default() {
                    kept.lowered_by(unattended, mode);
                }
                if kept.unattended() && !said.unattended() {
                    lower.unattended.push((one.chat, one.id.clone()));
                }
                one.attendance = Some(kept);
            }
            holds.aside.remove(&one.chat);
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
        Ok(lower)
    }

    /// **`link` holds the project now**: a window took it. Where the one that told the home its
    /// chats is gone, what it told is put aside until this one tells its own (#10773).
    ///
    /// It waits for a report being settled here, which that window then takes over.
    pub fn held_by(&self, link: u64) {
        let _settling = lock(&self.settling);
        let mut holds = lock(&self.holds);
        holds.links.insert(link);
        holds.left_behind();
    }

    /// **`link` holds the project no more.** Where another does, what this one told is put aside.
    /// Where none does, the home goes on answering from it.
    pub fn let_go_by(&self, link: u64) {
        let mut holds = lock(&self.holds);
        holds.links.remove(&link);
        holds.left_behind();
    }

    /// The board said `chat` moved, at `now` in seconds since 1970.
    pub fn moved(&self, chat: u32, now: i64) {
        lock(&self.holds).moved.insert(chat, now);
    }

    /// **The channel admitted `line`**: a report lowers its chat's attendance, whoever else
    /// hears it, and never raises it. One of a chat with no fact here yet is kept for its first.
    /// A command the chat ran is when it was last heard from.
    pub fn heard(&self, line: &Line) {
        let mut holds = lock(&self.holds);
        match line {
            Line::Report(report) => {
                if let Some(one) = holds.chats.get_mut(&report.chat) {
                    match &mut one.attendance {
                        Some(fact) => fact.heard(report),
                        None => holds.heard_early(report),
                    }
                    return;
                }
                let mut away = false;
                for one in &mut holds.away {
                    if one.chat == report.chat {
                        one.fact.heard(report);
                        away = true;
                    }
                }
                if !away {
                    holds.heard_early(report);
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
    /// Whether a telling of `link`'s is taken, of every chat where `whole`, or why it is not.
    fn takes_from(&self, link: u64, whole: bool) -> Result<(), String> {
        if !self.links.is_empty() && !self.links.contains(&link) {
            return Err("this link holds the project no more".to_owned());
        }
        if !whole && self.by != Some(link) {
            return Err(
                "the home has not every chat of this window's, so it takes no change of one alone"
                    .to_owned(),
            );
        }
        Ok(())
    }

    /// The session records written here for `chats`: each by its number and its lasting id.
    fn wrote_of(&self, chats: &[ChatFacts]) -> Vec<WroteRecord> {
        let its = |wrote: &WroteRecord| {
            chats
                .iter()
                .any(|one| one.chat == wrote.chat && one.id == wrote.id)
        };
        self.wrote.iter().filter(|one| its(one)).cloned().collect()
    }

    /// **Puts aside what a window told, where it holds the project no more and another does**: it
    /// may be out of date, and only the window that is there can say.
    fn left_behind(&mut self) {
        let told_by_one_gone = self.by.is_some_and(|by| !self.links.contains(&by));
        if told_by_one_gone && !self.links.is_empty() {
            self.put_aside();
            self.by = None;
        }
    }

    fn put_aside(&mut self) {
        self.aside = self.chats.keys().copied().collect();
        self.project = ProjectFacts::default();
    }

    /// Chat `chat`'s facts, where they are answered from.
    pub(super) fn in_use(&self, chat: u32) -> Option<&ChatFacts> {
        self.chats
            .get(&chat)
            .filter(|_| !self.aside.contains(&chat))
    }

    /// Keeps what `report` says that may lower the first fact of its chat.
    fn heard_early(&mut self, report: &crate::hookwire::Report) {
        let detail = &report.detail;
        let said = (detail.unattended, detail.claude_code_mode);
        if said == (false, None) {
            return;
        }
        let early = self.early.entry(report.chat).or_default();
        // Each once, the last last: it is what names the mode that differed.
        early.retain(|one| *one != said);
        early.push(said);
    }

    /// Chat `chat` is closed. A chat kept away that had the same number and another id is not it.
    fn close(&mut self, chat: u32) {
        let open = self.chats.get(&chat).map(|one| one.id.clone());
        self.away.retain(|one| {
            let another = open
                .as_ref()
                .is_some_and(|id| one.id.is_some() && one.id != *id);
            one.chat != chat || another
        });
        self.early.remove(&chat);
        if let Some(id) = open {
            self.wrote.retain(|one| one.chat != chat || one.id != id);
        }
        self.forget(chat);
    }

    fn forget(&mut self, chat: u32) {
        self.chats.remove(&chat);
        self.moved.remove(&chat);
        self.told.remove(&chat);
        self.aside.remove(&chat);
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

    /// Whether chat `chat` is held only as one no window there names now, and is unattended: by
    /// the fact kept of it, or, with none, by what it reported however it was started.
    fn away_unattended(&self, chat: u32) -> bool {
        let early = self.early.get(&chat).into_iter().flatten();
        if Fact::unattended_by(early.filter_map(|(_, mode)| *mode)) {
            return true;
        }
        match self.chats.get(&chat) {
            Some(one) => self.aside.contains(&chat) && one.attendance.is_some_and(Fact::unattended),
            None => self
                .away
                .iter()
                .any(|one| one.chat == chat && one.fact.unattended()),
        }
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
        lock(&self.home.holds).in_use(chat).cloned()
    }

    fn chats(&self) -> Vec<ChatFacts> {
        let holds = lock(&self.home.holds);
        let open = holds.chats.keys().filter_map(|chat| holds.in_use(*chat));
        open.cloned().collect()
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
        if let Some(answer) = self.settles(&ask, asking.connection(), &board) {
            return serde_json::to_value(answer).map_or(Decided::NotMine, Decided::Answered);
        }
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
        serde_json::to_value(self.keep(link, telling)?).map_err(|why| why.to_string())
    }

    fn chat(&self, number: u32) -> Option<serde_json::Value> {
        // One put aside is a chat of the home's still, but what it may repeat was said by a window
        // that is there no more.
        let facts = {
            let holds = lock(&self.holds);
            let mut facts = holds.chats.get(&number)?.clone();
            facts.masks_know &= holds.in_use(number).is_some();
            facts
        };
        serde_json::to_value(facts).ok()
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

    fn ended_with_no_window(&self, number: u32, board: serde_json::Value) {
        self.tells_of_its_end(number, &|| {
            let mut read = Board::default();
            if let Ok(kept) = serde_json::from_value(board.clone()) {
                read.keep(kept);
            }
            read
        });
    }

    fn closed(&self, number: u32) {
        Home::closed(self, number);
    }

    fn no_window(&self) {
        Home::no_window(self);
    }
}
