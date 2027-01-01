// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The home's own record of its chats, and the decider the host is given** (#10617, ADR 0134):
//! [`Decides`], injected into the session host as what composes and runs its chats is, opens one
//! [`Home`] for each project the host holds.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Instant, SystemTime};

use super::alone::{Alone, Offer, THE_KEY, Took};
use super::word::{Line as Going, Lines, Said, Word};
use super::*;
use crate::attendance::ClaudeCodeMode;
use crate::brokered::Records;
use crate::dispatchliveness::Did;
use crate::dispatchrecord::{Drawing, Running};
use crate::hookwire::relay::Heard as Line;
use crate::hookwire::{Output, Tickets};
use crate::secrets::seen::Teller;
use crate::secrets::seen::given::{Given, Masks, Part, Taken};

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
    /// The window's word that the home has all it masks (#10619): said again while it is there,
    /// with nothing else in the telling where nothing else changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub word: Option<Said>,
    /// What the window made of the list the home offered ([`HomeHolds::offer`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub took: Option<Took>,
    /// Each chat of [`HomeHolds::to_mark`] that this window marked, by number and id: it is marked on
    /// the disk as this is said.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub marked: Vec<(u32, Option<String>)>,
    /// The stops pressed in this window that the home has not answered for (#2226). One it answered
    /// is told again with no harm.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub presses: Vec<crate::stops::presses::Press>,
    /// **The person goes on from what the home said that nobody knows** ([`HomeHolds::not_known`]), by their own
    /// press in this window. Taken from a window that gave this home its own masks, and for what it was told
    /// alone: what became so since stays.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub goes_on: Option<NotKnown>,
}

/// **What a home relies on no masks for**, by how many times each became so since its process started. It
/// names no chat, and holds nothing of a value.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct NotKnown {
    /// A host ended before a window took a value it knew alone ([`HomeHolds::one_is_gone`]): so for every
    /// project.
    #[serde(default, skip_serializing_if = "is_none_of_them")]
    pub gone: u64,
    /// A value a chat of this project read was not kept by its home.
    #[serde(default, skip_serializing_if = "is_none_of_them")]
    pub lost: u64,
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde passes a reference"
)]
fn is_none_of_them(times: &u64) -> bool {
    *times == 0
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
    /// How many lines that may hand a chat a value have ended ([`Lines::ended`]), which the
    /// window's next word names; none from a home that takes no masks, which is given none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lines_ended: Option<u64>,
    /// When this home began, in milliseconds since 1970, where it takes masks: it knows nothing of
    /// what a chat did before, so a conversation from before may repeat what neither has.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<u64>,
    /// Each chat that read a value this home learned and no window took, by number and id: the
    /// window counts it as one that may repeat what it does not know, from then on.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub untaken: Vec<(u32, Option<String>)>,
    /// Those of [`Self::untaken`] that this is so of only until the window has taken what the home
    /// knows alone. A window that does not know this counts them as the others.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub to_come: Vec<(u32, Option<String>)>,
    /// Those of [`Self::untaken`] a mark on the disk still stands for, to a window that gave this home its
    /// own masks: it marks each for good, and says so ([`Telling::marked`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub to_mark: Vec<(u32, Option<String>)>,
    /// The list of that, to a window that gave this home its own masks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offer: Option<Offer>,
    /// Some value is known to no process there is, as a host ended before a window took it: any chat
    /// there was may repeat it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub one_is_gone: bool,
    /// Why this home relies on no masks until the person goes on ([`Telling::goes_on`]); none where it may.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub not_known: Option<NotKnown>,
    /// What it does of stops (#2226); none from a home that carries out none, which leaves each to
    /// its window.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stops: Option<StopsHere>,
}

impl HomeHolds {
    /// **Which loss [`Self::one_is_gone`] says**: of which home, and how many there were by then. Another one
    /// of the same home is another. None where none is said, or by a home that takes no masks.
    pub fn loss(&self) -> Option<(u64, u64)> {
        let gone = self.not_known.map_or(0, |not_known| not_known.gone);
        self.since
            .filter(|_| self.one_is_gone)
            .map(|since| (since, gone))
    }
}

/// **What a home says of the stops it carries out**, by ids alone.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct StopsHere {
    /// What this home goes by ([`crate::stops::presses::Press::home`]).
    pub home: String,
    /// What it makes of each press it was just told, by the press, for each chat it names.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub answers: Vec<(String, Vec<(u32, crate::stops::presses::Taken)>)>,
    /// Every stop under way here.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub under_way: Vec<StopUnderWay>,
}

/// A chat a home is stopping.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct StopUnderWay {
    pub chat: u32,
    /// The run that is stopped.
    pub program: String,
    /// The limit it is stopped at, where the person did not press.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<crate::dispatchlimits::Reached>,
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
    /// Each chat, as it tells this process the values it reads.
    tellers: HashMap<u32, Arc<Teller>>,
    /// The number of each teller that told a value, one of a closed chat among them.
    told_values: BTreeSet<u64>,
    /// What this home knows and no window does.
    alone: Alone,
    /// Each link there that gave this home its masks: what it knows alone is given to no other.
    gave: BTreeSet<u64>,
    /// Each chat whose program started since a window last told of it: what is held of that number,
    /// if anything, may be of the run before.
    not_told_since: BTreeSet<u32>,
    /// Each chat a window that told every chat it had did not name, by number and id: it may be one that
    /// window had still to put back, and is open until it is told of again or closed.
    left_out: Vec<(u32, Option<String>)>,
}

/// **What a home that is purlis's app masks beside what its own process read** (#10619): what its
/// window gave it, let go of with the home.
struct Relies {
    given: Given,
    lines: Arc<Lines>,
    /// What this project's windows last said of the masks they gave.
    word: Arc<Word>,
    /// [`HomeHolds::since`].
    since: u64,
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
    /// Held while a dispatch is decided here: one at a time, by what stands then.
    pub(super) deciding: Mutex<()>,
    /// The tickets this home minted, which it alone takes.
    pub(super) tickets: Tickets,
    /// How many session records each chat asked for here.
    pub(super) records: Records,
    /// What of the settled reports the window there was told.
    pub(super) told_settled: Mutex<ToldSettled>,
    /// The stops it carries out itself.
    #[cfg(unix)]
    pub(super) stops: super::stops::HomeStops,
    /// None where this process is not purlis's app: it is given no masks, and shows no ask whole.
    relies: Option<Relies>,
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
            deciding: Mutex::default(),
            tickets: Tickets::default(),
            records: Records::default(),
            told_settled: Mutex::default(),
            #[cfg(unix)]
            stops: super::stops::HomeStops::default(),
            relies: None,
        }
    }

    /// `home`, able to go on with a stop after a call has returned.
    #[cfg(unix)]
    pub(super) fn known_to_itself(home: Self) -> Arc<Self> {
        let home = Arc::new(home);
        home.stops.is_of(Arc::downgrade(&home));
        home
    }

    /// [`Self::of`], in a process that is purlis's app: a window gives it what it masks, and
    /// `lines` counts what may put that out of date, in every project of the process.
    pub fn of_the_app(root: &Path, lines: Arc<Lines>) -> Self {
        let mut home = Self::of(root);
        home.relies = Some(Relies {
            given: Given::default(),
            word: lines.word_of(root),
            lines,
            since: u64::try_from(jiff::Timestamp::now().as_millisecond()).unwrap_or(u64::MAX),
        });
        home
    }

    /// [`Self::of_the_app`], which looks for `most` digests a window gave it at most.
    #[cfg(test)]
    pub(super) fn of_the_app_with_room_for(root: &Path, most: usize) -> Self {
        let mut home = Self::of_the_app(root, Arc::default());
        if let Some(relies) = &mut home.relies {
            relies.given = Given::of_at_most(most);
        }
        home
    }

    /// **Takes `part` of what the window on `link` masks**, or says why not: the window then gives
    /// all of it again. Taken or refused, what that window said before is relied on no more: it
    /// masks more than it had given when it said so.
    pub fn takes_masks(&self, link: u64, part: &Part) -> Result<(), String> {
        let Some(relies) = &self.relies else {
            return Err("this host takes no masks".to_owned());
        };
        if !relies.word.is_held_by(link) {
            return Err("this link holds the project no more".to_owned());
        }
        relies.word.ends();
        if lock(&self.holds).by != Some(link) {
            return Err("this window has not told the home its chats".to_owned());
        }
        let taken = relies
            .given
            .take(link, part)
            .map_err(|why| why.to_string())?;
        if taken == Taken::WholeWithLess {
            relies.word.one_was_lost();
        }
        let mut holds = lock(&self.holds);
        if holds.links.contains(&link) {
            holds.gave.insert(link);
        }
        Ok(())
    }

    /// **Part `at` of the list `name`, of what this home knows alone** ([`HomeHolds::offer`]), for the
    /// window on `link`: only one that holds the project and gave its own masks.
    pub fn gives_masks(&self, link: u64, name: &str, at: usize) -> Result<Part, String> {
        let holds = lock(&self.holds);
        if !(holds.links.contains(&link) && holds.gave.contains(&link)) {
            return Err("this link is given nothing of what this home masks".to_owned());
        }
        let part = if name == THE_KEY {
            Masks::of_the_key().and_then(|key| key.as_a_list(None).parts.get(at).cloned())
        } else {
            holds.alone.part(name, at)
        };
        part.ok_or_else(|| "this home has no such list".to_owned())
    }

    /// **Whether what this process masks is all that a chat can repeat**, at `now`.
    fn masks_stand(&self, now: Instant) -> bool {
        let Some(relies) = &self.relies else {
            return false;
        };
        if relies.lines.mark.is_of_one_gone() {
            return false;
        }
        // What a chat told is let go of for room, and nothing says so.
        if !crate::secrets::seen::keeps_all_of(&lock(&self.holds).told_values) {
            return false;
        }
        let list = relies.given.list();
        relies.word.stands(&relies.lines, list.as_deref(), now)
    }

    /// Chat `chat` read `value` from a vault in its own process, or, where that is empty, one that
    /// may not be told: masked here from now on, or this home relies on its masks no more. Where it is
    /// masked, answers when this home began ([`HomeHolds::since`]).
    fn a_chat_read(&self, chat: u32, value: &str) -> Option<u64> {
        let relies = self.relies.as_ref()?;
        // Told with nothing held: whoever masks again as it is learned may ask this home.
        let teller = Arc::clone(lock(&self.holds).tellers.entry(chat).or_default());
        let kept =
            crate::secrets::tells::may_be_told(value) && teller.tell_as_its_own(value).is_ok();
        if kept {
            lock(&self.holds).told_values.insert(teller.number());
        } else {
            relies.word.one_was_lost();
        }
        kept.then_some(relies.since)
    }

    /// **No window took `value`, which chat `chat` read**: the next one takes it from here, and is told
    /// that the chat may repeat what that window does not know until it has. The disk says so before
    /// this returns, or this home relies on its masks no more.
    pub fn no_window_took_the_value(&self, chat: u32, value: &str) {
        let Some(relies) = &self.relies else {
            return;
        };
        if !relies.lines.mark.makes() {
            relies.word.one_was_lost();
        }
        let masks = crate::secrets::tells::may_be_told(value)
            .then(|| Masks::of_a_told(value, relies.given.the_files_key()))
            .flatten();
        let mut holds = lock(&self.holds);
        let id = holds.chats.get(&chat).and_then(|one| one.id.clone());
        holds.alone.learns((chat, id), masks);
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
        lock(&self.holds).takes_from(link, &telling)?;
        // Read and written on disk, so with nothing held that a question waits on.
        let settled = self.settled_of(&telling.chats, telling.whole, &telling.knows);
        #[cfg(all(test, unix))]
        if let Some(meanwhile) = lock(&self.stops.meanwhile).take() {
            meanwhile();
        }
        #[cfg(unix)]
        let stays = self.stops.keeps_the_facts_of();
        #[cfg(not(unix))]
        let stays = BTreeSet::<u32>::new();
        let mut holds = lock(&self.holds);
        // Another window may have taken the project meanwhile.
        holds.takes_from(link, &telling)?;
        holds
            .wrote
            .retain(|one| !telling.knows.contains(&one.settlement));
        let mut lower = HomeHolds {
            settled,
            wrote: holds.wrote_of(&telling.chats),
            writing: holds.writing > 0,
            lines_ended: self.relies.as_ref().map(|relies| relies.lines.ended()),
            since: self.relies.as_ref().map(|relies| relies.since),
            ..HomeHolds::default()
        };
        let told: Vec<u32> = telling.chats.iter().map(|one| one.chat).collect();
        holds.by = Some(link);
        if let Some(relies) = &self.relies {
            relies.word.told_by(link);
        }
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
            holds.not_told_since.remove(&one.chat);
            holds.is_named(one.chat, one.id.as_deref());
            holds.chats.insert(one.chat, one);
        }
        if let Some(project) = telling.project {
            holds.project = project;
        }
        if telling.whole {
            let kept = holds.chats.keys();
            let gone: Vec<u32> = kept.filter(|chat| !told.contains(chat)).copied().collect();
            for chat in gone {
                // A window tells its chats before it has put each back. A stop goes on by what was
                // told of its chat, and of the one that asked: nothing else is answered from it.
                if stays.contains(&chat) {
                    holds.aside.insert(chat);
                } else {
                    holds.leaves_out(chat);
                }
            }
        }
        for chat in telling.gone {
            holds.close(chat);
        }
        let mut done_with = 0;
        let mut goes_on = None;
        // Last, and under the same hold: what it says is all is so of these facts.
        if let Some(relies) = &self.relies {
            if let Some(said) = telling.word {
                relies.word.says(link, said, Instant::now());
            }
            if holds.gave.contains(&link) {
                if let Some(took) = &telling.took {
                    done_with += holds.alone.took(link, took);
                }
                done_with += holds.alone.are_marked(&telling.marked);
                lower.offer = holds.alone.offers(link);
                lower.to_mark = holds.alone.to_mark().into_iter().collect();
                goes_on = telling.goes_on;
            }
        }
        let to_come = holds.alone.to_come(link);
        lower.untaken = holds.alone.never().union(&to_come).cloned().collect();
        lower.to_come = to_come.into_iter().collect();
        drop(holds);
        // The disk may take its time.
        if let Some(relies) = &self.relies {
            relies.lines.mark.is_done_with(done_with);
            if let Some(from) = goes_on {
                relies.lines.mark.goes_on(from.gone);
                relies.word.goes_on(from.lost);
            }
            let not_known = NotKnown {
                gone: relies.lines.mark.gone(),
                lost: relies.word.lost(),
            };
            lower.one_is_gone = not_known.gone > 0;
            lower.not_known = (not_known != NotKnown::default()).then_some(not_known);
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
        if let Some(relies) = &self.relies {
            relies.word.held_by(link, Instant::now());
        }
        holds.left_behind();
    }

    /// **`link` holds the project no more.** Where another does, what this one told is put aside.
    /// Where none does, the home goes on answering from it.
    pub fn let_go_by(&self, link: u64) {
        let mut holds = lock(&self.holds);
        holds.links.remove(&link);
        holds.gave.remove(&link);
        holds.alone.is_left_by(link);
        holds.left_behind();
        if let Some(relies) = &self.relies {
            relies.word.let_go_by(link);
            relies.given.link_ended(link);
        }
        drop(holds);
        #[cfg(unix)]
        self.looks_at_what_was_put_off();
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

impl Drop for Home {
    /// What it knew alone is known to nobody from now on.
    fn drop(&mut self) {
        if let Some(relies) = &self.relies {
            let marks = lock(&self.holds).alone.marks();
            relies.lines.mark.is_left_with(marks);
        }
    }
}

impl Holds {
    /// Whether `telling` is taken from `link`, or why it is not.
    fn takes_from(&self, link: u64, telling: &Telling) -> Result<(), String> {
        // One on its way as its link ended comes with none there: its word is taken from no link
        // that holds nothing.
        let holds_it = self.links.contains(&link);
        if !holds_it && (!self.links.is_empty() || telling.word.is_some()) {
            return Err("this link holds the project no more".to_owned());
        }
        if !telling.whole && self.by != Some(link) {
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

    /// Whether a window holds the project that has not told the home its chats.
    #[cfg(unix)]
    pub(super) fn wait_to_be_told(&self) -> bool {
        !self.links.is_empty() && self.by.is_none_or(|by| !self.links.contains(&by))
    }

    /// Whether every chat a dispatch counts is known here: none is still starting, none started since
    /// its window last told of it, none was left out by a window that told every chat it had, and none is
    /// known only by what a window that holds the project no more told.
    pub(super) fn tells_every_chat(&self) -> bool {
        self.aside.is_empty()
            && self.project.starting.is_empty()
            && self.not_told_since.is_empty()
            && self.left_out.is_empty()
    }

    /// A window that told every chat it had did not name `chat`: nothing is answered from its facts, and
    /// it is not taken to be closed.
    fn leaves_out(&mut self, chat: u32) {
        let id = self.chats.get(&chat).and_then(|one| one.id.clone());
        self.forget(chat);
        // Told of under the number it has now.
        let is_told = id.is_some() && self.chats.values().any(|one| one.id == id);
        if !is_told {
            self.left_out.push((chat, id));
        }
    }

    /// Chat `chat`, of id `id`, is told of: by its id, whatever its number is now, or by its number where
    /// it had no id ([`Self::back`]).
    fn is_named(&mut self, chat: u32, id: Option<&str>) {
        self.left_out.retain(|(number, kept)| match kept {
            Some(kept) => id != Some(kept.as_str()),
            None => *number != chat,
        });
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
        self.left_out.retain(|(number, kept)| {
            let another = open.as_ref().is_some_and(|id| kept.is_some() && kept != id);
            *number != chat || another
        });
        self.early.remove(&chat);
        if let Some(id) = open {
            self.wrote.retain(|one| one.chat != chat || one.id != id);
        }
        // Known by its number alone, which the next chat may have. One with an id may be resumed.
        self.alone.closes(chat);
        self.not_told_since.remove(&chat);
        self.forget(chat);
    }

    fn forget(&mut self, chat: u32) {
        self.chats.remove(&chat);
        self.moved.remove(&chat);
        self.told.remove(&chat);
        self.aside.remove(&chat);
        self.tellers.remove(&chat);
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
    /// Counted together for every project the process holds, as a value read in one may be known
    /// in another.
    lines: Arc<Lines>,
}

impl Decides {
    /// A decider in a process that is purlis's app once `before` has run.
    pub fn as_the_app(before: impl Fn() + Send + Sync + 'static) -> Self {
        Self {
            before: Some(Box::new(before)),
            lines: Arc::default(),
        }
    }
}

#[cfg(unix)]
impl purlis_host::Decide for Decides {
    fn open(&self, _project: &str, path: &Path) -> Option<Arc<dyn purlis_host::Decider>> {
        let Some(before) = &self.before else {
            return Some(Home::known_to_itself(Home::of(path)));
        };
        before();
        if !crate::fence::FENCED {
            self.lines.mark.is_kept_in(crate::secrets::seen::folder());
        }
        let home = Home::of_the_app(path, Arc::clone(&self.lines));
        Some(Home::known_to_itself(home))
    }
}

#[cfg(unix)]
impl purlis_host::ValueLine for Going {
    fn handed_on(&self) {
        Going::handed_on(self, Instant::now());
    }

    fn answers_some(&self) {
        Going::answers_some(self);
    }

    fn nobody_took_it(self: Box<Self>) {
        Going::nobody_took_it(*self);
    }
}

#[cfg(unix)]
impl purlis_host::Decider for Home {
    fn given_hands(&self, hands: Arc<dyn purlis_host::Hands>) {
        self.stops.given_hands(hands);
    }

    fn given_board(&self, reads: Arc<dyn Fn() -> serde_json::Value + Send + Sync>) {
        self.stops.given_board(Arc::new(move || {
            let mut board = Board::default();
            if let Ok(kept) = serde_json::from_value(reads()) {
                board.keep(kept);
            }
            board
        }));
    }

    fn typed(&self, number: u32, whose: Option<purlis_session_protocol::session::Whose>) {
        self.stops.typed(number, whose);
    }

    fn given_asks(&self, reads: Arc<dyn Fn(u32) -> bool + Send + Sync>) {
        self.stops.given_asks(reads);
    }

    fn decide(
        &self,
        ask: &serde_json::Value,
        asking: &dyn purlis_host::Asking,
    ) -> purlis_host::Decided {
        use purlis_host::Decided;
        let Ok(ask) = serde_json::from_value::<Ask>(ask.clone()) else {
            return Decided::NotMine;
        };
        // The window is asked too, where one is there: it alone answers.
        if let Ask::VaultValueRead(read) = &ask {
            let kept = self.a_chat_read(read.chat, &read.value);
            return kept.map_or(Decided::NotMine, Decided::KeptHere);
        }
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
        let noted = self.stops.noted_on(link);
        let mut telling: Telling = serde_json::from_value(facts)
            .map_err(|_| "what the window told of its chats could not be read".to_owned())?;
        let presses = std::mem::take(&mut telling.presses);
        let named: Vec<u32> = telling.chats.iter().map(|one| one.chat).collect();
        // Read before what was settled is: a stop that ends meanwhile is still said to be under way,
        // so no window hears that one is over and not what it settled.
        let before = self.stops_under_way();
        let mut holds = match self.keep(link, telling) {
            Ok(holds) => holds,
            Err(why) => {
                // Its link ended since the presses came by it: they were the person's all the same. A
                // window that is there tells every chat next, with each press, to be judged by those.
                let gone = !lock(&self.holds).links.contains(&link);
                for press in &presses {
                    if gone && noted.contains_key(&press.id) {
                        self.judged(link, press, &noted)?;
                    }
                }
                return Err(why);
            }
        };
        // After the facts told with them, which they are judged by.
        holds.stops = self.stops_here(link, &presses, before, &noted)?;
        // Each the window knows of now, and names in what it presses from here on.
        self.stops.are_known(&named);
        self.does_what_is_late();
        self.looks_at_what_was_put_off();
        serde_json::to_value(holds).map_err(|why| why.to_string())
    }

    fn starts_nothing(&self, number: u32) -> Option<String> {
        self.refuses_a_start_by(number)
    }

    fn started_for(&self, asker: u32, number: u32, program: &str) -> Option<String> {
        self.keeps_what_it_started(asker, number, program)
    }

    fn notes_presses(&self, link: u64, facts: &serde_json::Value) {
        self.stops.notes_presses(link, facts);
    }

    fn stop_to_keep(&self, number: u32) -> Option<serde_json::Value> {
        serde_json::to_value(self.stop_kept(number)?).ok()
    }

    fn takes_a_stop_over(&self, number: u32, kept: &serde_json::Value) {
        if let Ok(kept) = serde_json::from_value(kept.clone()) {
            self.goes_on_with(number, kept);
        }
    }

    fn chat(&self, number: u32) -> Option<serde_json::Value> {
        // One put aside is a chat of the home's still, but what it may repeat was said by a window
        // that is there no more.
        let mut facts = {
            let holds = lock(&self.holds);
            let mut facts = holds.chats.get(&number)?.clone();
            facts.masks_know &= holds.in_use(number).is_some();
            facts
        };
        facts.masks_know &= self.masks_stand(Instant::now());
        serde_json::to_value(facts).ok()
    }

    fn takes_masks(&self, link: u64, part: &str) -> Result<(), String> {
        // A fixed message: serde's own text can quote what came.
        let part = serde_json::from_str(part)
            .map_err(|_| "what the window masks could not be read".to_owned())?;
        Home::takes_masks(self, link, &part)
    }

    fn gives_masks(&self, link: u64, list: &str, at: usize) -> Result<String, String> {
        let part = Home::gives_masks(self, link, list, at)?;
        // A fixed message: serde's own text can quote what it was given.
        serde_json::to_string(&part)
            .map_err(|_| "what this home masks could not be sent".to_owned())
    }

    fn a_value_may_go(&self, only_waits: bool) -> Option<Box<dyn purlis_host::ValueLine>> {
        let relies = self.relies.as_ref()?;
        let line: Going = relies
            .lines
            .begins(&relies.word, only_waits, Instant::now());
        Some(Box::new(line))
    }

    fn no_window_took_the_value(&self, chat: u32, value: &str) {
        Home::no_window_took_the_value(self, chat, value);
    }

    fn starts(&self, number: u32) {
        self.stops.starts(number);
        lock(&self.holds).not_told_since.insert(number);
        if let Some(relies) = &self.relies {
            relies.lines.a_chat_starts();
        }
    }

    fn heard(&self, _number: u32, line: &serde_json::Value) {
        if let Ok(line) = serde_json::from_value(line.clone()) {
            if let Line::Report(report) = &line {
                self.stops.heard(report);
            }
            Home::heard(self, &line);
        }
    }

    fn moved(&self, number: u32) {
        Home::moved(self, number, jiff::Timestamp::now().as_second());
        self.a_stop_may_go_on(number);
    }

    fn ended(&self, number: u32) {
        self.stops.are_known(&[number]);
        Home::ended(self, number);
        self.a_stopped_program_ended(number);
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
        // First, as what is known of the chat goes with it.
        self.a_stopped_chat_closed(number);
        self.stops.are_known(&[number]);
        Home::closed(self, number);
    }

    fn no_window(&self) {
        Home::no_window(self);
    }
}
