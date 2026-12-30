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
use std::time::Duration;

use purlis_core::decider::gives::{Gives, Here, Known, SAID_AGAIN_EVERY};
use purlis_core::decider::{
    self, ChatFacts, HomeHolds, ProjectFacts, Record, Settled, Stands, StopUnderWay, StopsHere,
    Telling, WroteRecord,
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

/// Each chat that may repeat what this window does not know, as the home named it
/// ([`HomeHolds::untaken`]): kept as long as the project is open here, whatever home comes after.
type Unknown = BTreeSet<(u32, Option<String>)>;

/// **Whether this window says of chat `chat`, of id `id`, that its home's masks know all it may
/// repeat** (#10619), to a home that takes masks and began at `since`; to one that takes none, never.
///
/// Not of a chat whose conversation began before that home did: what it did in the last home's
/// time may be known to that one alone. Nor of one for the person's word that phones may be shown it
/// (#10585), which says nothing of what is known.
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
    let named = unknown.iter().any(|(number, named)| match named {
        Some(named) => named == id || from.as_ref() == Some(named),
        None => *number == chat,
    });
    if named {
        // By its own id too, for the chat that goes on from this one.
        unknown.insert((chat, Some(id.to_owned())));
        return false;
    }
    crate::phonereads::began_with_all_known(chats, chat).is_some_and(|began| began > since)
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

/// How long after a change the home is told, so what changes together is told once.
const TOLD_AFTER: Duration = Duration::from_millis(50);

/// How often at most the home is told its masks again at once, as more lines ended meanwhile: the
/// next is [`SAID_AGAIN_EVERY`] after.
const SAID_AT_ONCE: usize = 3;

/// How long after its `failed`-th failure in a row the home is told again with nothing changed:
/// 1 s, doubled each time. None once five have failed, or where the last telling was taken: the
/// next change tells it.
fn told_again_after(failed: u32) -> Option<Duration> {
    (1..=5)
        .contains(&failed)
        .then(|| Duration::from_secs(1 << (failed - 1)))
}

/// How long the telling thread waits, with nothing changed, after its `failed`-th failure in a row:
/// `again` where its masks are said again, `asks` where its stops are asked of.
///
/// A telling after a failure is of every chat and mask, so while tellings fail a press waits a
/// growing time for the next, [`TOLD_AT_LEAST_EVERY`] at most. A new press is told at once.
fn told_next_in(failed: u32, again: Option<Duration>, asks: Option<Duration>) -> Option<Duration> {
    if failed == 0 {
        return again.into_iter().chain(asks).min();
    }
    let grows = Duration::from_secs(1 << (failed - 1).min(6)).min(TOLD_AT_LEAST_EVERY);
    asks.map(|_| grows)
        .or_else(|| told_again_after(failed))
        .or(again)
}

/// How long at most a stop waits for the next telling, however many have failed.
const TOLD_AT_LEAST_EVERY: Duration = Duration::from_secs(60);

/// **What this window has told the project's home**, and what tells it (#10617).
#[derive(Default)]
pub struct HomeTold {
    held: Mutex<Tells>,
}

#[derive(Default)]
struct Tells {
    /// What tells the home of now, and its number among them: a home that holds the project
    /// anew is told every chat.
    teller: Option<(u64, Teller)>,
    /// The next teller's number.
    next: u64,
    /// The first teller whose home ends the wait for one ([`HomeTold::is_awaited`]).
    awaited: u64,
    /// The project, once it is followed.
    held: Weak<Held>,
    /// The person pressed Accept since the home was last told.
    accepted: bool,
    /// The home said that what it holds moved, and was not asked what since.
    moved: bool,
    /// What this window took over of what the home settled, and the home was not told so yet.
    knows: std::collections::BTreeSet<String>,
    /// What the home of a teller last said of the stops it carries out (#2226), and that teller's
    /// number; none of one that carries out none.
    stops: Option<(u64, StopsHere)>,
    /// The last teller whose home answered.
    heard: Option<u64>,
    /// How many tellings in a row have failed, since the last press or the last new home.
    failed: u32,
    /// Wakes the thread that tells it.
    wake: Option<mpsc::SyncSender<()>>,
}

impl Tells {
    /// What the home of now last said of its stops, where it stops chats itself.
    fn stops_there(&self) -> Option<&StopsHere> {
        let (of, _) = self.teller.as_ref()?;
        let (by, stops) = self.stops.as_ref()?;
        (of == by).then_some(stops)
    }

    /// Whether there is a home that has not answered yet.
    fn is_not_heard_from(&self) -> bool {
        let of = self.teller.as_ref().map(|(of, _)| *of);
        of.is_some() && of != self.heard
    }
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
            ..Telling::default()
        };
        (telling != Telling::default()).then_some(telling)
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

    /// **The project's home holds it, and `teller` tells it**: every chat from now, and each
    /// change after.
    pub(crate) fn tell_through(&self, teller: Teller) {
        {
            let mut state = self.state();
            state.next += 1;
            state.teller = Some((state.next, teller));
            // What the one before it failed at says nothing of this one.
            state.failed = 0;
        }
        self.changed();
    }

    /// **The project is about to be held at its home**, which may know of its chats what this window does
    /// not: until that home answered its first telling, a report it settled or that was kept is taken as
    /// one of a chat that may repeat a value that is not masked.
    pub(crate) fn is_awaited(&self) {
        let mut state = self.state();
        state.awaited = state.next + 1;
        let held = state.held.upgrade();
        // Under the lock, so that no home before it ends this wait ([`Self::ends_the_wait`]).
        if let Some(held) = &held {
            held.chats().awaits_its_home();
        }
        drop(state);
    }

    /// The home of teller `of` answered a whole telling, and each chat it named is marked. Where it is the
    /// one waited for, `judges` marks those that had their reports from it, and then the wait ends: until
    /// then a report of one of them is taken as one of a chat not known. Nothing for a home from before.
    fn ends_the_wait(&self, held: &Held, of: u64, judges: impl FnOnce(&Held)) {
        if of < self.state().awaited {
            return;
        }
        judges(held);
        // Another may be waited for since.
        let state = self.state();
        if of >= state.awaited {
            held.chats().home_is_heard();
        }
    }

    /// The host that holds the project is no home that answers, so there is nothing to wait for.
    pub(crate) fn is_none(&self) {
        let held = self.state().held.upgrade();
        if let Some(held) = held {
            held.chats().home_is_heard();
        }
    }

    /// Something the home is told may have changed. Returns at once, whatever lock is held.
    pub(crate) fn changed(&self) {
        if let Some(wake) = &self.state().wake {
            // One that waits already reads what this one changed.
            let _ = wake.try_send(());
        }
    }

    /// **The person pressed a stop the home is to be told of** (#2226): it is told at once, and where
    /// that fails it is tried again soon, however long the tellings before it had failed.
    pub(crate) fn pressed(&self) {
        self.state().failed = 0;
        self.changed();
    }

    /// The home was told, or could not be. How long the next telling waits goes by it.
    fn went(&self, told: bool) {
        let mut state = self.state();
        state.failed = if told {
            0
        } else {
            state.failed.saturating_add(1)
        };
    }

    /// **The home said that what it holds moved** (#2226): it is asked what, though this window has
    /// nothing new to tell it. Returns at once, as [`Self::changed`] does.
    pub(crate) fn moved(&self) {
        self.state().moved = true;
        self.changed();
    }

    /// **Whether the home of now carries a stop out itself** (#2226), as it last said.
    #[cfg(test)]
    pub(crate) fn stops_chats(&self) -> bool {
        self.state().stops_there().is_some()
    }

    /// **Whether a stop may be left to the home of now** (#2226): it carries stops out, or it has not
    /// answered this window yet. That one may be stopping the chat already, and one that carries out
    /// none gives the stop back as it answers.
    pub(crate) fn may_stop_chats(&self) -> bool {
        let state = self.state();
        state.stops_there().is_some() || state.is_not_heard_from()
    }

    /// Whether there is a home that this window has not heard from yet.
    pub(crate) fn is_not_heard_from(&self) -> bool {
        self.state().is_not_heard_from()
    }

    /// Every chat the home of now said it is stopping, as it last said.
    pub(crate) fn stopping_there(&self) -> Vec<StopUnderWay> {
        let state = self.state();
        let stops = state.stops_there();
        stops
            .map(|stops| stops.under_way.clone())
            .unwrap_or_default()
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
                let mut unknown = Unknown::new();
                loop {
                    let Some(failed) = told.upgrade().map(|told| told.state().failed) else {
                        return;
                    };
                    // A home that takes masks relies on them only while this window says so.
                    let again = said.gives.ended().map(|_| SAID_AGAIN_EVERY);
                    // And while it stops a chat this window asked it to, it is asked how that stands.
                    let asks = held
                        .upgrade()
                        .and_then(|held| held.stopping().asks_the_home_in());
                    let woke = match told_next_in(failed, again, asks) {
                        Some(wait) => woken.recv_timeout(wait),
                        None => woken.recv().map_err(Into::into),
                    };
                    if woke == Err(mpsc::RecvTimeoutError::Disconnected) {
                        return;
                    }
                    let (Some(told), Some(held)) = (told.upgrade(), held.upgrade()) else {
                        return;
                    };
                    // A press is told at once: the person waits on it.
                    if held.stopping().asks_the_home_in() != Some(Duration::ZERO) {
                        std::thread::sleep(TOLD_AFTER);
                    }
                    let holds = told.tell(&held, &mut said, &mut unknown);
                    told.went(holds);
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
        let (teller, accepted, moved, knows, home) = {
            let mut state = self.state();
            let Some(teller) = state.teller.clone() else {
                return Some(false);
            };
            let knows: Vec<String> = state.knows.iter().cloned().collect();
            let home = state.stops_there().map(|stops| stops.home.clone());
            let accepted = std::mem::take(&mut state.accepted);
            // Taken before it is asked: one that moves meanwhile is asked again.
            let moved = std::mem::take(&mut state.moved);
            (teller, accepted, moved, knows, home)
        };
        let (of, tell) = teller;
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
        let asks = moved || held.stopping().asks_the_home_in().is_some();
        let presses = held.stopping().tells_the_home(home.as_deref());
        let mut facts = Telling {
            knows: knows.clone(),
            presses: presses.clone(),
            ..said
                .unsaid(of, &chats, &project, accepted)
                .unwrap_or_default()
        };
        if asks && facts == Telling::default() {
            // A home told nothing answers nothing, and this window waits to hear of a stop, or of
            // what moved.
            facts.project = Some(project.clone());
        }
        let is_whole = facts.whole;
        if let Some(since) = since {
            held.values_told().home_is(since);
        }
        let known = OfAProject {
            kept_all: held.values_told().kept_all(),
        };
        // The masks first, then the facts with the word that they are all, in one telling.
        match said.gives.says(ended, facts, &known, &*tell) {
            Ok((holds, mut again)) => {
                said.told(of, chats, project);
                self.state().knows.retain(|one| !knows.contains(one));
                let answered = holds.is_some();
                let holds = holds.unwrap_or_default();
                if answered {
                    let stops = holds.stops.as_ref();
                    let mut state = self.state();
                    state.stops = stops.map(|stops| (of, stops.clone()));
                    state.heard = Some(of);
                }
                for (chat, id) in holds.unattended {
                    held.chats().unattended_at_home(chat, id.as_deref());
                }
                for one in holds.untaken {
                    held.chats().handed_one_not_masked(one.0, one.1.as_deref());
                    // Told of these chats what this changes, at once.
                    again |= unknown.insert(one);
                }
                if is_whole {
                    self.ends_the_wait(held, of, crate::handoff::handed_over_at_home);
                }
                self.takes_over(held, holds.wrote, holds.settled);
                if answered {
                    // After what it settled: a stop that is over was told of by the home.
                    crate::stopping::the_home_said(held, &presses, holds.stops.as_ref());
                }
                if holds.writing {
                    // Told every chat again in a moment, it says which record that was. What it
                    // was given to mask, it has.
                    said.every_chat_again = true;
                    return None;
                }
                Some(again)
            }
            Err(why) => {
                // Told whole again in a moment, or to the home that comes after this one.
                *said = Said::default();
                self.state().accepted |= accepted;
                tracing::warn!("purlis: this project's home was not told of its chats: {why}");
                None
            }
        }
    }
}

#[cfg(test)]
impl HomeTold {
    /// Each time the home is to be told, for a test with no project that follows.
    pub(crate) fn wakes_for_tests(&self) -> mpsc::Receiver<()> {
        let (wake, woken) = mpsc::sync_channel(1);
        self.state().wake = Some(wake);
        woken
    }

    /// Whether the home is to be asked what moved, for a test with no project that follows.
    pub(crate) fn is_to_ask_what_moved(&self) -> bool {
        self.state().moved
    }
}

/// `held`'s home is told once and answers `holds`, for a test.
#[cfg(test)]
pub(crate) fn answers_for_tests(held: &Held, holds: HomeHolds) {
    let home = HomeTold::default();
    let holds = Mutex::new(Some(holds));
    home.tell_through(Arc::new(move |_, _| {
        let mut holds = holds.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(holds.take().unwrap_or_default())
    }));
    assert!(home.tell(held, &mut Said::default(), &mut Unknown::new()));
}

#[cfg(test)]
mod tests;
