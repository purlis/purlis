// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What this window knows of its chats, for whoever answers their questions** (#10617, ADR
//! 0134). The answers are written once, in the core ([`purlis_core::decider`]), over a record of
//! the project's chats.
//!
//! **The project's home answers its own chats.** This window tells it what only a window knows
//! of them ([`HomeTold`]): every open chat as it takes the project, then each that changed. The
//! home answers with a window there or none.
//!
//! **This window answers the rest** ([`answer`]) from the same facts, read as they are asked: a
//! runner's chats, whose own host is not their home, a chat its home was not told of yet, and every
//! chat of a host too old to decide, or of none.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak, mpsc};
use std::time::{Duration, Instant, SystemTime};

use purlis_core::decider::alone::{self, Offer, Took};
use purlis_core::decider::gives::{Gives, Here, Known, SAID_AGAIN_EVERY};
use purlis_core::decider::{
    self, ChatFacts, HomeHolds, ProjectFacts, Record, Settled, Stands, Telling, WroteRecord,
};
use purlis_core::dispatchrecord::{ChatRef, Record as Dispatched};
use purlis_core::hookwire::{Answer, Ask};
use purlis_core::secrets::seen::{
    self,
    given::{Masks, Part},
};

use crate::planes::{Held, PlaneId};

/// **Every open chat of `held`, as its questions are answered from**, by number.
pub(crate) fn every(held: &Held) -> Vec<ChatFacts> {
    let mut chats = held.chats().facts();
    for one in &mut chats {
        (one.stuck, one.left_work) = held.noticed().told_of(one.chat);
        one.asks_open = held.asks_open_for(one.chat);
        one.notice_in_turn = held.chats().blocks().asks_from_turn(one.chat);
        one.hibernated =
            held.hibernated().of(one.chat).is_some() || held.hibernated().in_flight(one.chat);
        (one.heard, one.restart) = held.tasks().ledger().heard_of(one.chat);
        // A stop or a cancel under way is this window's to finish, and so is what it is told of.
        one.settles_here = one.from.is_some()
            && !held.stopping().is_stopping(one.chat)
            && !held.stopping().is_cancelling(one.chat)
            && !crate::dispatched::was_cancelled(held, one.chat);
        one.records_here = true;
        one.stepped_in = crate::dispatched::stepped_in(held, one.chat);
        one.smart_closing = held.closing().waits_on_a_record(one.chat);
    }
    chats
}

/// A chat, by its number and its id.
type Named = (u32, Option<String>);

/// **Each chat that may repeat what this window does not know**, as the home named it
/// ([`HomeHolds::untaken`]).
#[derive(Debug, Default)]
struct Unknown {
    /// Kept as long as the project is open here, whatever home comes after.
    for_good: BTreeSet<Named>,
    /// Those it is so of until this window has taken what the home knows alone.
    to_come: BTreeSet<Named>,
    /// The home that named them, by when it began, and which it was among this window's
    /// ([`HomeTold::number`]).
    of: Option<u64>,
    link: u64,
    /// The home that said last that one is gone ([`HomeHolds::one_is_gone`]).
    one_is_gone: Option<u64>,
}

impl Unknown {
    /// Whether chat `chat`, of id `id`, which goes on from `from`, is one of `named`.
    fn names(named: &BTreeSet<Named>, chat: u32, id: &str, from: Option<&str>) -> bool {
        named.iter().any(|(number, named)| match named {
            Some(named) => named == id || from == Some(named.as_str()),
            None => *number == chat,
        })
    }

    /// Whether one of `named` is `one`, or may be: what either is named by its number alone, that number.
    fn has(named: &BTreeSet<Named>, one: &Named) -> bool {
        named.iter().any(|(number, id)| {
            *number == one.0 && (*id == one.1 || id.is_none() || one.1.is_none())
        })
    }
}

/// **Whether this window says of chat `chat`, of id `id`, that its home's masks know all it may
/// repeat** (#10619), to a home that takes masks and began at `since`; to one that takes none, never.
///
/// Not of a chat whose conversation began before that home did: what it did in the last home's
/// time may be known to that one alone.
fn masks_know(
    held: &Held,
    since: Option<u64>,
    unknown: &mut Unknown,
    chat: u32,
    id: Option<&str>,
) -> bool {
    let (Some(since), Some(id)) = (since, id) else {
        return false;
    };
    let chats = held.chats();
    let from = chats.goes_on_from(chat);
    let from = from.as_deref();
    if Unknown::names(&unknown.for_good, chat, id, from) {
        // By its own id too, for the chat that goes on from this one.
        unknown.for_good.insert((chat, Some(id.to_owned())));
        return false;
    }
    if Unknown::names(&unknown.to_come, chat, id, from) {
        return false;
    }
    chats.began_at(chat).is_some_and(|began| began > since)
        && !crate::phonereads::may_have_drawn_what_is_not_known(chats, chat)
}

/// What this process masks, for the home of a project whose window kept every value its chats told
/// it, or did not (`kept_all`).
struct OfAProject {
    kept_all: bool,
}

impl Known for OfAProject {
    /// Another once it refused one, so what it gave before is not taken for all of it.
    fn generation(&self) -> u64 {
        let here = Here.generation();
        if self.kept_all { here } else { !here }
    }

    /// None once it refused one: its home is never told again that it has them all.
    fn masks(&self) -> Option<Masks> {
        self.kept_all.then(|| Here.masks()).flatten()
    }
}

/// What this window holds of the project besides its open chats.
fn project(held: &Held) -> ProjectFacts {
    let (_, starting) = held.chats().numbers_held();
    let mut starting: Vec<u32> = starting.into_iter().collect();
    starting.sort_unstable();
    ProjectFacts {
        starting,
        not_back: held
            .chats()
            .not_back()
            .into_iter()
            .map(|(id, _)| id)
            .collect(),
        unstarted: crate::unstarted::waiting(held)
            .into_iter()
            .map(|task| decider::Unstarted {
                asker: task.asker,
                chat: task.number,
                name: task.name,
            })
            .collect(),
        deferred: held.prerequisites().deferred(),
    }
}

/// **This window's answer to `ask`**, where it is one the core answers. `still_waits` says
/// whether whoever asked is still there to read it.
pub(crate) fn answer(
    held: &Held,
    plane: &PlaneId,
    ask: &Ask,
    still_waits: &dyn Fn() -> bool,
) -> Option<Answer> {
    decider::answer(&InTheWindow::of(held, plane), ask, still_waits)
}

/// **The `purlis.chats` data of workspace `workspace`** in the project `held`, `plane`.
pub(crate) fn listed(
    held: &Held,
    plane: &PlaneId,
    workspace: &str,
    asked: purlis_core::catalogue::chats::Asked,
) -> serde_json::Value {
    decider::listed(&InTheWindow::of(held, plane), workspace, asked)
}

/// The open project, read for one question.
struct InTheWindow<'a> {
    held: &'a Held,
    plane: &'a PlaneId,
    /// How often the project had closed as the question began ([`crate::chatlisting::Begun`]).
    begun: crate::chatlisting::Begun,
}

impl<'a> InTheWindow<'a> {
    fn of(held: &'a Held, plane: &'a PlaneId) -> Self {
        Self {
            held,
            plane,
            begun: crate::chatlisting::Begun::of(plane),
        }
    }
}

impl Record for InTheWindow<'_> {
    fn root(&self) -> &std::path::Path {
        self.held.root()
    }

    /// The window is purlis's app.
    fn checks_the_policy(&self) -> bool {
        true
    }

    /// A chat whose start is not on the list of open ones yet, and one just off it, is known by
    /// its attendance alone: its policy is the project's, with no press.
    fn chat(&self, chat: u32) -> Option<ChatFacts> {
        let open = self.held.chats().facts_of(chat);
        Some(open.unwrap_or_else(|| ChatFacts {
            chat,
            attendance: self.held.chats().attendance_of(chat),
            ..ChatFacts::default()
        }))
    }

    fn chats(&self) -> Vec<ChatFacts> {
        every(self.held)
    }

    fn project(&self) -> ProjectFacts {
        project(self.held)
    }

    fn stands(&self, chats: &[u32]) -> HashMap<u32, Stands> {
        let board = self.held.board();
        chats
            .iter()
            .map(|chat| {
                let glance = board.glance(*chat);
                let stands = Stands {
                    state: glance.state,
                    needs_you: board.now(*chat).needs_you,
                    on_its_prompt: glance.waits_on_its_prompt(),
                    own_work: glance.own_work,
                    turns: glance.turns,
                };
                (*chat, stands)
            })
            .collect()
    }

    fn last_moved(&self, chat: u32) -> Option<i64> {
        crate::chatlisting::last_moved(self.plane, chat)
    }

    fn prerequisites(&self) -> purlis_core::prerequisites::List {
        self.held.prerequisites().current(self.held.root())
    }

    fn told(&self, chat: u32, with: &mut dyn FnMut(&mut purlis_core::awareness::Told)) {
        self.held.chats().with_told(chat, with);
    }

    fn orphaned(&self, asker: &ChatRef, here: &dyn Fn(&ChatRef) -> bool) -> Vec<Dispatched> {
        self.held
            .tasks()
            .orphaned(self.held.root(), asker, here, Dispatched::clone)
    }

    fn drawn(&self, with: &mut dyn FnMut(&[Dispatched])) {
        self.begun.with_records(self.plane, self.held.root(), with);
    }
}

/// Tells the project's home, over the link that holds the project, with one part of what this window
/// masks where there is one, and answers what it holds.
pub(crate) type Teller =
    Arc<dyn Fn(Telling, Option<&Part>) -> Result<HomeHolds, String> + Send + Sync + 'static>;

/// Asks that home, over the same link, for one part of the list it named of what it masks alone.
pub(crate) type AsksFor = Arc<dyn Fn(&str, usize) -> Result<Part, String> + Send + Sync + 'static>;

/// What tells the home, and what asks it.
#[derive(Clone)]
struct Home {
    /// Its number among them: a home that holds the project anew is told every chat.
    number: u64,
    tell: Teller,
    asks_for: AsksFor,
}

/// How long after a change the home is told, so what changes together is told once.
const TOLD_AFTER: Duration = Duration::from_millis(50);

/// How often at most the home is told its masks again at once, as more lines ended meanwhile: the
/// next is [`SAID_AGAIN_EVERY`] after.
const SAID_AT_ONCE: usize = 3;

/// The longest until something that failed is done again.
const AGAIN_WITHIN: Duration = Duration::from_secs(60);

/// How long after its `failed`-th failure in a row the home is told again with nothing changed:
/// 1 s, doubled each time, and [`AGAIN_WITHIN`] at most. None where the last telling was taken, or there is
/// no home to tell: the next change tells it.
fn told_again_after(failed: u32) -> Option<Duration> {
    let doubled = failed.checked_sub(1)?;
    let after = Duration::from_secs(1 << doubled.min(6));
    Some(after.min(AGAIN_WITHIN))
}

/// How long the home is told nothing where nothing changes: until it is told again after the
/// `failed`-th failure in a row or as `again` says, or until the first of the words that wait for it
/// has waited its longest, in `ends`, if that is sooner. None: until something changes.
fn next_told_in(failed: u32, again: Option<Duration>, ends: Option<Duration>) -> Option<Duration> {
    let told = told_again_after(failed).or(again);
    told.into_iter().chain(ends).min()
}

/// **What this window has told the project's home**, and what tells it (#10617).
#[derive(Default)]
pub struct HomeTold {
    held: Mutex<Tells>,
}

#[derive(Default)]
struct Tells {
    /// The home of now.
    home: Option<Home>,
    /// The host that holds the project is no home that answers.
    has_none: bool,
    /// The next one's number.
    next: u64,
    /// The first one whose home ends the wait for one ([`HomeTold::is_awaited`]).
    awaited: u64,
    /// Since when one is waited for: none once one was heard.
    waits: Option<SystemTime>,
    /// The project it is of, once it is followed.
    held: Weak<Held>,
    /// The person pressed Accept since the home was last told.
    accepted: bool,
    /// What this window took over of what the home settled, and the home was not told so yet.
    knows: std::collections::BTreeSet<String>,
    /// Wakes the thread that tells it.
    wake: Option<mpsc::SyncSender<()>>,
}

/// What the home was asked for and this window has not taken, as it was not given all of it or could not
/// keep it.
struct Later {
    failed: u32,
    at: Instant,
}

/// What the home of teller `of` was last told.
#[derive(Default)]
struct Said {
    of: Option<u64>,
    chats: BTreeMap<u32, ChatFacts>,
    project: Option<ProjectFacts>,
    /// The home is told every chat again, though it holds what it was told.
    every_chat_again: bool,
    /// What this window masks, as the home was given it.
    gives: Gives,
    /// What it made of the home's own list, to be told with the next telling.
    took: Option<Took>,
    /// The chats it marked for good as the home asked, to be told so too ([`HomeHolds::to_mark`]).
    marked: Vec<Named>,
    /// When a list is asked for again, or the home's key, by its name.
    later: BTreeMap<String, Later>,
    /// The home gave its key ([`alone::takes_the_key`]).
    has_its_key: bool,
}

impl Said {
    /// What of `chats` and `project` the home was not told; none where it was told it all.
    fn unsaid(
        &self,
        of: u64,
        chats: &[ChatFacts],
        project: &ProjectFacts,
        accepted: bool,
    ) -> Option<Telling> {
        let whole = self.of != Some(of) || self.every_chat_again;
        let telling = Telling {
            whole,
            chats: chats
                .iter()
                .filter(|one| whole || self.chats.get(&one.chat) != Some(one))
                .cloned()
                .collect(),
            gone: self
                .chats
                .keys()
                .filter(|chat| !whole && !chats.iter().any(|one| one.chat == **chat))
                .copied()
                .collect(),
            project: (whole || self.project.as_ref() != Some(project)).then(|| project.clone()),
            accepted,
            took: self.took.clone(),
            marked: self.marked.clone(),
            ..Telling::default()
        };
        (telling != Telling::default()).then_some(telling)
    }

    /// Whether the list `name` is asked for at `now`: each time one could not be taken, only once it has
    /// waited as long as [`told_again_after`] says.
    fn asks_for_the_list(&self, name: &str, now: Instant) -> bool {
        let later = self.later.get(name);
        let waits = later.and_then(|later| Some((later.at, told_again_after(later.failed)?)));
        waits.is_none_or(|(at, wait)| now.saturating_duration_since(at) >= wait)
    }

    /// The list `name` was asked for, and could not be taken.
    fn could_not_take(&mut self, name: &str) {
        // One list is asked for at a time.
        self.later
            .retain(|one, _| one == name || [one.as_str(), name].contains(&alone::THE_KEY));
        let failed = self.later.get(name).map_or(0, |later| later.failed);
        let later = Later {
            failed: failed.saturating_add(1),
            at: Instant::now(),
        };
        self.later.insert(name.to_owned(), later);
    }

    fn told(&mut self, of: u64, chats: Vec<ChatFacts>, project: ProjectFacts) {
        self.of = Some(of);
        self.every_chat_again = false;
        self.chats = chats.into_iter().map(|one| (one.chat, one)).collect();
        self.project = Some(project);
    }
}

impl HomeTold {
    fn state(&self) -> MutexGuard<'_, Tells> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// **The project's home holds it, `tell` tells it and `asks_for` asks it**: it is told every chat
    /// from now, and each change after.
    pub(crate) fn tell_through(&self, tell: Teller, asks_for: AsksFor) {
        {
            let mut state = self.state();
            state.next += 1;
            state.has_none = false;
            state.home = Some(Home {
                number: state.next,
                tell,
                asks_for,
            });
        }
        self.changed();
    }

    /// The project is about to be held at its home, which may know of its chats what this window does
    /// not: said before it is, and until the home answered ([`crate::chats::Chats::awaits_its_home`]).
    pub(crate) fn is_awaited(&self) {
        self.next_is_awaited(self.state());
    }

    /// The number of the home of now: none has had a higher one.
    pub(crate) fn number(&self) -> u64 {
        self.state().next
    }

    /// The link to home `number` ended, so the next one is waited for ([`Self::is_awaited`]). Nothing where
    /// that one tells already. It is told nothing more: its link is not coming back.
    pub(crate) fn is_gone(&self, number: u64) {
        let mut state = self.state();
        if state.next == number {
            state.home = None;
            self.next_is_awaited(state);
        }
    }

    /// Since when no phone reads a chat of the project, as its home was not heard yet.
    pub(crate) fn waits(&self) -> Option<SystemTime> {
        self.state().waits
    }

    fn next_is_awaited(&self, mut state: MutexGuard<'_, Tells>) {
        state.awaited = state.next + 1;
        state.has_none = false;
        // One that is waited for again is waited for since the first time.
        state.waits.get_or_insert_with(SystemTime::now);
        let held = state.held.upgrade();
        // Under the lock, so that no home before it ends this wait.
        if let Some(held) = &held {
            held.chats().awaits_its_home();
        }
        drop(state);
    }

    /// Which home is waited for, for a test: the first whose number is this.
    #[cfg(test)]
    pub(crate) fn awaited_for_tests(&self) -> u64 {
        self.state().awaited
    }

    /// The home was heard as `is_it` says, of the state of now: `held`'s chats `to_come` read a value
    /// this window has still to take. `gives` says which chats had a report from it, before the wait ends:
    /// each is judged as it does, so none that reads a report of theirs is judged before them. One that is
    /// awaited meanwhile is waited for still, and nothing is given of a home from before: **the wait ends
    /// under the lock it begins under**, so it is no other's that ends. What was given is judged after.
    fn is_heard(
        &self,
        held: &Held,
        to_come: BTreeSet<Named>,
        is_it: impl Fn(&Tells) -> bool,
        gives: impl FnOnce(&Held),
    ) {
        if !is_it(&self.state()) {
            return;
        }
        gives(held);
        let moved = {
            let mut state = self.state();
            if !is_it(&state) {
                return;
            }
            state.waits = None;
            held.chats().hears_the_home(to_come)
        };
        held.chats().follows_what_was_heard(moved);
    }

    /// The host that holds the project answers nothing itself, so there is nothing to wait for.
    pub(crate) fn is_none(&self) {
        {
            let mut state = self.state();
            (state.home, state.has_none) = (None, true);
        }
        self.changed();
    }

    /// Something the home is told may have changed. Returns at once, whatever lock is held.
    pub(crate) fn changed(&self) {
        if let Some(wake) = &self.state().wake {
            // One that waits already reads what this one changed.
            let _ = wake.try_send(());
        }
    }

    /// The person pressed Accept in this window: the key an acceptance is sealed with may be new.
    pub(crate) fn accepted(&self) {
        self.state().accepted = true;
        self.changed();
    }

    /// **Tells the home of `held` what changes, from now on**, on a thread of its own that ends
    /// with the project.
    pub(crate) fn follows(self: &Arc<Self>, held: Weak<Held>) {
        let (wake, woken) = mpsc::sync_channel(1);
        {
            let mut state = self.state();
            state.wake = Some(wake);
            state.held = Weak::clone(&held);
        }
        let told = Arc::downgrade(self);
        // A value learned is given to the home at once.
        let learned: seen::Remembered = {
            let told = Weak::clone(&told);
            Arc::new(move || {
                if let Some(told) = told.upgrade() {
                    told.changed();
                }
            })
        };
        seen::when_remembered(&learned);
        let spawned = std::thread::Builder::new()
            .name("purlis-home-told".into())
            .spawn(move || {
                // Told for as long as this thread goes on.
                let _learned = learned;
                let mut said = Said::default();
                let mut unknown = Unknown::default();
                let mut failed = 0;
                loop {
                    // A home that takes masks relies on them only while this window says so.
                    let again = said.gives.ended().map(|_| SAID_AGAIN_EVERY);
                    let ends = held
                        .upgrade()
                        .and_then(|held| held.chats().waits_end_in(crate::chats::JUDGED_WITHIN));
                    let woke = match next_told_in(failed, again, ends) {
                        Some(wait) => woken.recv_timeout(wait),
                        None => woken.recv().map_err(Into::into),
                    };
                    if woke == Err(mpsc::RecvTimeoutError::Disconnected) {
                        return;
                    }
                    std::thread::sleep(TOLD_AFTER);
                    let (Some(told), Some(held)) = (told.upgrade(), held.upgrade()) else {
                        return;
                    };
                    failed = if told.tell(&held, &mut said, &mut unknown) {
                        0
                    } else {
                        failed.saturating_add(1)
                    };
                }
            });
        if let Err(why) = spawned {
            tracing::warn!("purlis: this project's home is told nothing of its chats ({why})");
        }
        // The home may have taken the project before this.
        self.changed();
    }

    /// Takes over what the home wrote and settled of this window's chats, each by its number and
    /// its lasting id. The home tells each again until it hears that this window has it.
    fn takes_over(&self, held: &Held, wrote: Vec<WroteRecord>, settled: Vec<Settled>) {
        let mut taken = Vec::new();
        for wrote in wrote {
            if held.chats().id_of(wrote.chat) == wrote.id {
                crate::smartclose::written_at_home(held, &wrote);
                taken.push(wrote.settlement);
            }
        }
        for settled in settled {
            if held.chats().id_of(settled.chat) == settled.id {
                crate::handoff::settled_at_home(held, settled.chat);
                taken.push(settled.settlement);
            }
        }
        if !taken.is_empty() {
            self.state().knows.extend(taken);
            self.changed();
        }
    }

    /// Tells the home what it was not told, and lowers what it knows better. Whether it holds it
    /// all now, or there is no home to tell.
    fn tell(&self, held: &Held, said: &mut Said, unknown: &mut Unknown) -> bool {
        for _ in 0..SAID_AT_ONCE {
            match self.tell_once(held, said, unknown) {
                Some(true) => {}
                Some(false) => return true,
                None => return false,
            }
        }
        true
    }

    /// Tells it once: whether it is to be told again at once, or none where it was not told.
    fn tell_once(&self, held: &Held, said: &mut Said, unknown: &mut Unknown) -> Option<bool> {
        held.chats().ends_waits_of(crate::chats::JUDGED_WITHIN);
        held.chats().asks_its_home();
        let (home, accepted, knows) = {
            let mut state = self.state();
            let Some(home) = state.home.clone() else {
                let has_none = state.has_none;
                drop(state);
                if has_none {
                    nobody_is_heard_of_them(held, unknown);
                    self.is_heard(held, BTreeSet::new(), |state| state.has_none, |_| {});
                }
                return Some(false);
            };
            let knows: Vec<String> = state.knows.iter().cloned().collect();
            (home, std::mem::take(&mut state.accepted), knows)
        };
        let of = home.number;
        if said.of != Some(of) {
            // Another home has none of what the last was given.
            *said = Said::default();
        }
        // Before the facts are read: what a line changed since is not vouched for with them.
        let (ended, since) = (said.gives.ended(), said.gives.since());
        // The starting chats first: one that opens between the two reads is in both, never in
        // neither.
        let project = project(held);
        let mut chats = every(held);
        for one in &mut chats {
            one.masks_know = masks_know(held, since, unknown, one.chat, one.id.as_deref());
        }
        let facts = Telling {
            knows: knows.clone(),
            ..said
                .unsaid(of, &chats, &project, accepted)
                .unwrap_or_default()
        };
        let is_whole = facts.whole;
        if let Some(since) = since {
            held.values_told().home_is(since);
        }
        let known = OfAProject {
            kept_all: held.values_told().kept_all(),
        };
        // The masks first, then the facts with the word that they are all, in one telling.
        match said.gives.says(ended, facts, &known, &*home.tell) {
            Ok((holds, mut again)) => {
                said.told(of, chats, project);
                self.state().knows.retain(|one| !knows.contains(one));
                (said.took, said.marked) = (None, Vec::new());
                if said.gives.has_given()
                    && !said.has_its_key
                    && said.asks_for_the_list(alone::THE_KEY, Instant::now())
                {
                    said.has_its_key = alone::takes_the_key(&*home.asks_for);
                    if !said.has_its_key {
                        said.could_not_take(alone::THE_KEY);
                    }
                }
                // Each chat the home names is marked first, and what it handed over is judged by that.
                if let Some(holds) = &holds {
                    let heard = hears(held, of, holds, unknown);
                    again |= heard.again;
                    said.marked = heard.marked;
                    // Last: until then no phone reads any of them.
                    let gives = |held: &Held| {
                        if is_whole {
                            crate::handoff::handed_over_at_home(held);
                        }
                    };
                    let is_it = |state: &Tells| of >= state.awaited;
                    self.is_heard(held, heard.to_come, is_it, gives);
                }
                if let Some(holds) = holds {
                    if let Some(offer) = &holds.offer
                        && said.asks_for_the_list(&offer.list, Instant::now())
                    {
                        said.took = alone::takes(offer, &*home.asks_for, &alone::here)
                            .filter(|took| is_taken_in(held, offer, took, unknown));
                        if said.took.is_none() {
                            said.could_not_take(&offer.list);
                        }
                        again |= said.took.is_some();
                    }
                    self.takes_over(held, holds.wrote, holds.settled);
                    if holds.writing {
                        // Told every chat again in a moment, it says which record that was. What it
                        // was given to mask, it has.
                        said.every_chat_again = true;
                        return None;
                    }
                }
                Some(again)
            }
            Err(why) => {
                // Told whole again in a moment, or to the home that comes after this one.
                *said = Said::default();
                self.state().accepted |= accepted;
                // For how long no phone was shown any of them, where that is why.
                let waited = self
                    .waits()
                    .map(|since| since.elapsed().unwrap_or_default().as_secs());
                tracing::warn!(
                    waited,
                    "purlis: this project's home was not told of its chats: {why}"
                );
                None
            }
        }
    }
}

/// **What this window made of the list `offer` names is so from now on**: where it took it, the chats it is of
/// that read nothing else are in doubt no more, also where the link ends before the home hears of it. Where the
/// next start does not know that list, its chats are marked from then on, on the disk as this returns. False
/// where one cannot be yet, as it has no id: the list is taken again later.
fn is_taken_in(held: &Held, offer: &Offer, took: &Took, unknown: &mut Unknown) -> bool {
    if took.refused {
        return true;
    }
    if took.for_now {
        let mut every = true;
        for (chat, id) in &offer.chats {
            every &= held.chats().marks_from_the_next_start(*chat, id.as_deref());
        }
        if !every {
            return false;
        }
    }
    let settled: BTreeSet<&Named> = offer.settles().collect();
    unknown.to_come.retain(|one| !settled.contains(one));
    true
}

/// What this window heard of its home.
struct Heard {
    /// Whether it tells it something else at once.
    again: bool,
    /// The chats that read a value this window has still to take.
    to_come: BTreeSet<Named>,
    /// Those it marked for good as the home asked, each by an id the mark is on the disk under.
    marked: Vec<Named>,
}

/// There is no home to ask any more: what the last one had still to give, and each chat its host named, may
/// repeat what nobody knows now.
fn nobody_is_heard_of_them(held: &Held, unknown: &mut Unknown) {
    let mut in_doubt = held.chats().named_before();
    in_doubt.append(&mut unknown.to_come);
    for one in in_doubt {
        held.chats().handed_one_not_masked(one.0, one.1.as_deref());
        unknown.for_good.insert(one);
    }
}

/// **What the home `of` answered, kept.**
fn hears(held: &Held, of: u64, holds: &HomeHolds, unknown: &mut Unknown) -> Heard {
    let chats = held.chats();
    for (chat, id) in &holds.unattended {
        chats.unattended_at_home(*chat, id.as_deref());
    }
    let to_come: BTreeSet<Named> = holds.to_come.iter().cloned().collect();
    let mut for_good: BTreeSet<Named> = holds.untaken.iter().cloned().collect();
    for_good.retain(|one| !to_come.contains(one));
    let was_to_come = std::mem::replace(&mut unknown.to_come, to_come.clone());
    let is_the_same = unknown.of == holds.since;
    if !is_the_same || unknown.link != of {
        (unknown.of, unknown.link) = (holds.since, of);
        // Another home: what the last one had still to give is known to nobody now, and nor is what a chat
        // its host named read. And of the same home over another link, what it names no more was taken while
        // this window was away, by another.
        let mut in_doubt = chats.named_before();
        in_doubt.extend(was_to_come.iter().cloned());
        in_doubt.retain(|one| !(is_the_same && Unknown::has(&to_come, one)));
        for_good.append(&mut in_doubt);
    }
    let mut again = was_to_come != to_come;
    for one in for_good {
        chats.handed_one_not_masked(one.0, one.1.as_deref());
        // Told of these chats what this changes, at once.
        again |= unknown.for_good.insert(one);
    }
    let mut marked = Vec::new();
    for (chat, id) in &holds.to_mark {
        // On the disk as this returns, so the home may let go of what it kept for it there.
        if chats.marks_for_good(*chat, id.as_deref()) {
            marked.push((*chat, id.clone()));
        }
        unknown.for_good.insert((*chat, id.clone()));
    }
    again |= !marked.is_empty();
    if holds.one_is_gone && holds.since.is_some() && unknown.one_is_gone != holds.since {
        unknown.one_is_gone = holds.since;
        seen::some_marks_are_missing();
        chats.what_is_read_moved();
    }
    Heard {
        again,
        to_come,
        marked,
    }
}

/// `held`'s home is told once and answers `holds`, for a test.
#[cfg(test)]
pub(crate) fn answers_for_tests(held: &Held, holds: HomeHolds) {
    let home = HomeTold::default();
    let holds = Mutex::new(Some(holds));
    let tell: Teller = Arc::new(move |_, _| {
        let mut holds = holds.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(holds.take().unwrap_or_default())
    });
    home.tell_through(tell, Arc::new(|_, _| Err("it has no list".to_owned())));
    assert!(home.tell(held, &mut Said::default(), &mut Unknown::default()));
}

#[cfg(test)]
mod tests;
