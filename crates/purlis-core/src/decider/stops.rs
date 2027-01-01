// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The stops a home carries out itself** (#2226, ADR 0134's record of 2026-12-29): the person's
//! press, or purlis's at a limit the person set, told by the window that holds the project, and
//! carried to its end whether or not that window is still there.
//!
//! **Decided under the settling lock, carried out under none.** The host tells a home of its windows
//! under a hold of its own ([`Home::held_by`]), and that waits for the settling lock. So nothing of the
//! host ([`Hands`]) is called while the settling lock, or the machine's, is held.
//!
//! **The home takes only what it can finish.** A chat whose program it does not run, a hibernated
//! one, a handed-off one, one that waits on its request and one of a harness it was not told are
//! left to the window, and so is a cancel. **A chat it is stopping is its own**, whatever is pressed on
//! it: the window acts on none of those.
//!
//! **A window that takes the project tells its chats a moment later.** Until it has, no stop is looked
//! at: what one read then would be another window's word ([`Home::waits_to_be_told`]).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, MutexGuard, OnceLock, Weak};
use std::time::{Duration, Instant};

use purlis_host::Hands;
use purlis_session_protocol::session::Whose as Typist;

use super::*;
use crate::dispatchlimits::Reached;
use crate::stops::carries::{self, Carries, Clock};
use crate::stops::keyed::Unkeyed;
use crate::stops::presses::{Open, Press, Presses, Taken, Whose};
use crate::stops::{self, Act, Facts, HowFar, Stops, Way};
use crate::taskreport::Stop;
use crate::taskreport::comes::{Standing, Word, comes_to};

/// Reads the board the channel keeps.
type ReadsBoard = Arc<dyn Fn() -> Board + Send + Sync>;

/// Whether a permission ask of a chat waits in the channel for its answer.
type ReadsAsks = Arc<dyn Fn(u32) -> bool + Send + Sync>;

/// How long a window that took the project has to tell its chats before a stop goes on by what the
/// last one told.
const TOLD_WITHIN: Duration = Duration::from_secs(10);
/// How often it is looked whether it has.
const TOLD_IS_LOOKED_AT_EVERY: Duration = Duration::from_millis(50);

/// The programs that the chats of a press ran, by chat.
type Programs = HashMap<u32, String>;

/// The presses that came by one link, by their ids ([`HomeStops::notes_presses`]).
pub(super) type Noted = HashMap<String, Programs>;

/// The stops under way in one home, and what they are carried out with.
#[derive(Default)]
pub(super) struct HomeStops {
    machine: Mutex<Stops>,
    presses: Mutex<Presses>,
    unkeyed: Mutex<Unkeyed>,
    /// What is known of each stop, by its chat.
    under: Mutex<BTreeMap<u32, Under>>,
    hands: OnceLock<Arc<dyn Hands>>,
    board: OnceLock<ReadsBoard>,
    asks: OnceLock<ReadsAsks>,
    /// What is decided and not carried out yet. A thread takes all of it, so where one could not be
    /// started the next does.
    due: Mutex<Vec<Act>>,
    /// The chats that moved while a window had still to tell the home its chats.
    put_off: Mutex<BTreeSet<u32>>,
    /// The clocks that no thread could be started for, and when each runs out.
    pub(super) late: Mutex<Vec<(Instant, u32, u64, Clock)>>,
    /// The presses that came by a link and are not judged yet, with what ran as each came.
    noted: Mutex<Vec<(u64, String, Programs)>>,
    /// The home itself, for what goes on after a call has returned.
    me: OnceLock<Weak<Home>>,
    /// Each chat closed since its end was decided and before that was carried out, by number.
    pub(super) leaving: Mutex<HashMap<u32, Leaving>>,
    /// Each chat this home started for another that no window has told it of yet, by number.
    started: Mutex<BTreeMap<u32, StartedHere>>,
    /// No thread can be started.
    #[cfg(test)]
    pub(super) no_threads: std::sync::atomic::AtomicBool,
    /// What happens once, as a window that asks has been read what was settled.
    #[cfg(test)]
    pub(super) meanwhile: Mutex<Option<Box<dyn FnOnce() + Send>>>,
}

/// One chat's stop, beside its step in the machine.
#[derive(Debug, Clone, Default)]
struct Under {
    /// The run that was pressed.
    program: String,
    /// It was last pressed to end now.
    now: bool,
    /// The limit it is stopped at, where it is stopped at one.
    limit: Option<Reached>,
    /// The tasks stopped with it, below it, that still owed their report, by name.
    below: Vec<String>,
    /// When its last turn has had as long as it is given, in milliseconds since 1970.
    deadline: Option<i64>,
    /// The chat that started it, and whether as a task.
    asker: Option<u32>,
    task: bool,
}

/// A chat this home started for chat `asker`, and its run.
#[derive(Debug, Clone)]
struct StartedHere {
    asker: u32,
    program: String,
}

/// What the word of a stop needs of a chat that was closed before it was said.
#[derive(Debug, Clone)]
pub(super) struct Leaving {
    chat: ChatFacts,
    under: Under,
}

/// **What a home keeps of a stop for the next host's**, with what else that keeps of the program:
/// ids, times, the limit, the way and how far it was, and no text of the chat.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct KeptStop {
    /// The purlis that wrote it: a restart is of one version, so another's is not read.
    by: String,
    program: String,
    presses: Vec<String>,
    way: Way,
    step: HowFar,
    limit: Option<Reached>,
    deadline: Option<i64>,
    asker: Option<u32>,
    task: bool,
}

fn now_ms() -> i64 {
    jiff::Timestamp::now().as_millisecond()
}

impl HomeStops {
    fn machine(&self) -> MutexGuard<'_, Stops> {
        lock(&self.machine)
    }

    fn board(&self) -> Option<Board> {
        self.board.get().map(|reads| reads())
    }

    /// Whether the home is stopping chat `chat`.
    pub(super) fn holds(&self, chat: u32) -> bool {
        self.machine().stopping(chat)
    }

    /// A window knows of each of `chats`, or it is gone: a stop pressed from now on names it, or leaves it
    /// out by the person's word.
    pub(super) fn are_known(&self, chats: &[u32]) {
        lock(&self.started).retain(|chat, _| !chats.contains(chat));
    }

    /// [`Self::holds`], by what is kept of each stop: it waits for no step of the machine.
    fn is_under(&self, chat: u32) -> bool {
        lock(&self.under).contains_key(&chat)
    }

    /// How the report chat `chat` sends now stands with its stop, taken as the stop's one report
    /// where it is that. [`Self::sends_it_again`] gives it back.
    pub(super) fn takes_its_report(&self, chat: u32) -> Stop {
        let mut machine = self.machine();
        Stop {
            stopping: machine.stopping(chat),
            asked_for_it: machine.take_last_report(chat),
            cancelling: false,
        }
    }

    /// The report chat `chat` sent was not taken: it may send it again.
    pub(super) fn sends_it_again(&self, chat: u32) {
        self.machine().give_back_last_report(chat);
    }

    /// The limit chat `chat` is stopped at, and the tasks stopped with it.
    pub(super) fn known_of(&self, chat: u32) -> (Option<Reached>, Vec<String>) {
        lock(&self.under)
            .get(&chat)
            .map(|under| (under.limit, under.below.clone()))
            .unwrap_or_default()
    }

    pub(super) fn given_hands(&self, hands: Arc<dyn Hands>) {
        let _ = self.hands.set(hands);
    }

    pub(super) fn given_board(&self, reads: ReadsBoard) {
        let _ = self.board.set(reads);
    }

    pub(super) fn given_asks(&self, reads: ReadsAsks) {
        let _ = self.asks.set(reads);
    }

    fn asks(&self, chat: u32) -> bool {
        self.asks.get().is_some_and(|asks| asks(chat))
    }

    /// The program each chat of `press` runs. It asks the host, so nothing is held.
    fn programs_of(&self, press: &Press) -> Programs {
        let hands = self.hands.get();
        let runs = |chat| Some((chat, hands?.program_of(chat)?));
        let chats = press.chats.iter();
        chats.filter_map(|one| runs(one.chat)).collect()
    }

    /// **`facts` came by `link`, which holds the project**: each press of them is the person's from
    /// now on, though that link ends or a program does before it is judged.
    pub(super) fn notes_presses(&self, link: u64, facts: &serde_json::Value) {
        let Some(presses) = facts.get("presses") else {
            return;
        };
        let presses: Vec<Press> = serde_json::from_value(presses.clone()).unwrap_or_default();
        for press in presses {
            let programs = self.programs_of(&press);
            lock(&self.noted).push((link, press.id, programs));
        }
    }

    /// Takes what was noted of the presses that came by `link`.
    pub(super) fn noted_on(&self, link: u64) -> Noted {
        let mut noted = lock(&self.noted);
        let (its, others): (Vec<_>, Vec<_>) = noted.drain(..).partition(|(of, ..)| *of == link);
        *noted = others;
        its.into_iter().map(|(_, id, runs)| (id, runs)).collect()
    }

    /// The chats whose facts a stop here goes on by: each being stopped, and the one that asked.
    pub(super) fn keeps_the_facts_of(&self) -> BTreeSet<u32> {
        let under = lock(&self.under);
        let each = under.iter();
        each.flat_map(|(chat, one)| std::iter::once(*chat).chain(one.asker))
            .collect()
    }

    pub(super) fn is_of(&self, me: Weak<Home>) {
        let _ = self.me.set(me);
    }

    pub(super) fn starts(&self, chat: u32) {
        lock(&self.unkeyed).starts(chat);
    }

    pub(super) fn typed(&self, chat: u32, whose: Option<Typist>) {
        lock(&self.unkeyed).typed(chat, whose);
    }

    pub(super) fn heard(&self, report: &crate::hookwire::Report) {
        lock(&self.unkeyed).heard(report);
    }
}

impl Home {
    /// **Takes `press` of the window on `link`**, or says why it is not that window's to send.
    /// Answers for each chat it names; what it takes goes on after this has returned.
    pub fn pressed(&self, link: u64, press: &Press) -> Result<Vec<(u32, Taken)>, String> {
        self.judged(link, press, &Noted::new())
    }

    /// [`Self::pressed`], where `noted` says which presses came while the link held the project: one of
    /// them is taken though that link has ended since, by what ran as it came.
    pub(super) fn judged(
        &self,
        link: u64,
        press: &Press,
        noted: &Noted,
    ) -> Result<Vec<(u32, Taken)>, String> {
        let came = noted.get(&press.id);
        // Asked of the host before anything here is held.
        let programs = came
            .cloned()
            .unwrap_or_else(|| self.stops.programs_of(press));
        let (answers, begins, acts) = {
            let _settling = lock(&self.settling);
            let chats: HashMap<u32, ChatFacts> = {
                let holds = lock(&self.holds);
                let gone = !holds.links.contains(&link);
                if gone && came.is_none() {
                    return Err("this link holds the project no more".to_owned());
                }
                // A chat the home is stopping is its own whatever a window has said of it since.
                let known = |chat: u32| {
                    let stays = gone || self.stops.is_under(chat);
                    let any = holds.chats.get(&chat).filter(|_| stays);
                    any.or_else(|| holds.in_use(chat)).cloned()
                };
                press
                    .chats
                    .iter()
                    .filter_map(|one| Some((one.chat, known(one.chat)?)))
                    .collect()
            };
            // The run each is stopped in, which may have ended a moment ago.
            let stopped: HashMap<u32, String> = chats
                .keys()
                .filter(|chat| self.stops.holds(**chat))
                .filter_map(|chat| {
                    let under = lock(&self.stops.under);
                    Some((*chat, under.get(chat)?.program.clone()))
                })
                .collect();
            let (answers, begins) = lock(&self.stops.presses).asked(press, |chat| {
                let one = chats.get(&chat)?;
                let here = stopped.get(&chat);
                if here.is_none() && !can_finish(one, press) {
                    return None;
                }
                Some(Open {
                    id: one.id.as_deref(),
                    program: here.or_else(|| programs.get(&chat)).map(String::as_str),
                    from: one.from.as_ref(),
                    stopping: here.is_some(),
                    here: here.is_some(),
                })
            });
            self.notes(press, &begins, &chats, &programs);
            let started = |chat: u32| {
                let from = chats.get(&chat)?.from.as_ref()?;
                (from.mode == Mode::Task).then_some(from.chat)
            };
            let acts = {
                let mut machine = self.stops.machine();
                let facts = |chat| self.facts_of(chat);
                machine.press(&begins, press.way, started, facts)
            };
            (answers, begins, acts)
        };
        lock(&self.stops.due).extend(acts);
        self.ends_what_it_started(press, &answers);
        // Kept before anything is typed, so a host started again types nothing twice.
        let keeps: Arc<[String]> = begins
            .iter()
            .filter_map(|chat| programs.get(chat).cloned())
            .collect();
        if keeps.is_empty() && lock(&self.stops.due).is_empty() {
            return Ok(answers);
        }
        let kept = Arc::clone(&keeps);
        // Answered as taken, so it is carried out here where no thread can be.
        if !self.later_with(Duration::ZERO, move |home| home.keeps_and_carries(&kept)) {
            self.keeps_and_carries(&keeps);
        }
        Ok(answers)
    }

    /// Has the host keep each stop of `programs`, and carries out what is due.
    fn keeps_and_carries(&self, programs: &[String]) {
        if let Some(hands) = self.stops.hands.get() {
            programs.iter().for_each(|program| hands.keeps(program));
        }
        self.carries_what_is_due();
    }

    /// What the home answers a window on `link` that told it `presses`; none where it was given
    /// nothing to carry a stop out with.
    pub(super) fn stops_here(
        &self,
        link: u64,
        presses: &[Press],
        before: Vec<StopUnderWay>,
        noted: &Noted,
    ) -> Result<Option<StopsHere>, String> {
        if self.stops.hands.get().is_none() {
            return Ok(None);
        }
        let mut answers = Vec::new();
        for press in presses {
            answers.push((press.id.clone(), self.judged(link, press, noted)?));
        }
        let mut under_way = self.stops_under_way();
        let ended = |one: &StopUnderWay| under_way.iter().all(|now| now.program != one.program);
        let ended: Vec<StopUnderWay> = before.into_iter().filter(ended).collect();
        under_way.extend(ended);
        let home = lock(&self.stops.presses).home().to_owned();
        Ok(Some(StopsHere {
            home,
            answers,
            under_way,
        }))
    }

    /// Every stop under way here.
    pub(super) fn stops_under_way(&self) -> Vec<StopUnderWay> {
        let now = self.stops.machine().now();
        let under = lock(&self.stops.under);
        now.into_iter()
            .filter_map(|chat| {
                let one = under.get(&chat)?;
                Some(StopUnderWay {
                    chat,
                    program: one.program.clone(),
                    limit: one.limit,
                })
            })
            .collect()
    }

    /// What the next host's home needs to go on with the stop of chat `chat`; none where it is not
    /// being stopped.
    pub(super) fn stop_kept(&self, chat: u32) -> Option<KeptStop> {
        let step = self.stops.machine().how_far(chat)?;
        let under = lock(&self.stops.under).get(&chat).cloned()?;
        Some(KeptStop {
            by: env!("CARGO_PKG_VERSION").to_owned(),
            presses: lock(&self.stops.presses).of(&under.program),
            program: under.program,
            way: if under.now { Way::Now } else { Way::Report },
            step,
            limit: under.limit,
            deadline: under.deadline,
            asker: under.asker,
            task: under.task,
        })
    }

    /// **The last host's home was stopping chat `chat`, which ran on**: nothing is typed into it
    /// again, and it ends as it next waits, or at the deadline it had. One that was to end now, or
    /// whose end was decided, ends now.
    pub(super) fn goes_on_with(&self, chat: u32, kept: KeptStop) {
        if kept.by != env!("CARGO_PKG_VERSION") {
            return;
        }
        let left = kept.deadline.map_or(stops::LAST_TURN, |deadline| {
            let left = u64::try_from(deadline.saturating_sub(now_ms())).unwrap_or(0);
            Duration::from_millis(left).min(stops::LAST_TURN)
        });
        lock(&self.stops.presses).take_over(&kept.program, kept.presses);
        let now = kept.way == Way::Now || kept.step == HowFar::Ending;
        let under = Under {
            program: kept.program,
            now,
            limit: kept.limit,
            below: Vec::new(),
            deadline: kept.deadline,
            asker: kept.asker,
            task: kept.task,
        };
        lock(&self.stops.under).insert(chat, under);
        let wrote = kept.step == HowFar::Wrote;
        let number = self
            .stops
            .machine()
            .take_over(chat, kept.asker, kept.task, wrote);
        if now {
            let acts = self
                .stops
                .machine()
                .give_up(chat, |chat| self.facts_of(chat));
            self.carries_on(acts);
        } else {
            self.later(chat, number, left, Clock::LastTurn);
        }
    }

    /// Keeps what is known of the stop of each chat of `begins`.
    fn notes(
        &self,
        press: &Press,
        begins: &[u32],
        chats: &HashMap<u32, ChatFacts>,
        programs: &HashMap<u32, String>,
    ) {
        let lineage: Vec<(u32, Option<u32>)> = chats
            .iter()
            .map(|(chat, one)| {
                let task = one.from.as_ref().filter(|from| from.mode == Mode::Task);
                (*chat, task.map(|from| from.chat))
            })
            .collect();
        let owes = |chat: &u32| {
            let from = chats.get(chat).and_then(|one| one.from.as_ref());
            from.is_some_and(|from| from.mode == Mode::Task && from.report == Owed::Due)
        };
        let limit = match press.whose {
            // A chat below the one past its time is stopped with the task above it, never as past a
            // time of its own.
            Whose::Limit { reached } => Some(reached),
            Whose::Person | Whose::Asker { .. } => None,
        };
        let above = limit.map(|reached| match reached {
            Reached::Time { limit, .. } | Reached::Above { limit } => Reached::Above { limit },
            tokens @ Reached::Tokens { .. } => tokens,
        });
        let mut under = lock(&self.stops.under);
        for chat in begins {
            let stopping = under.contains_key(chat);
            let kept = under.entry(*chat).or_default();
            if let Some(program) = programs.get(chat) {
                kept.program.clone_from(program);
            }
            kept.now = press.way == Way::Now;
            let from = chats.get(chat).and_then(|one| one.from.as_ref());
            kept.asker = from.map(|from| from.chat);
            kept.task = from.is_some_and(|from| from.mode == Mode::Task);
            // The one that began its stop is who stopped it, whoever presses after.
            if !stopping {
                // The pressed chat is the last, as its subtree's order has it.
                let itself = press.chats.last().is_some_and(|last| last.chat == *chat);
                kept.limit = if itself { limit } else { above };
            }
            for below in stops::subtree(&lineage, *chat, true) {
                let Some(one) = chats.get(&below).filter(|_| below != *chat && owes(&below)) else {
                    continue;
                };
                let name = crate::handback::in_purlis_s_line(&one.name);
                if !kept.below.contains(&name)
                    && kept.below.len() < crate::handback::MOST_NAMED_BELOW
                {
                    kept.below.push(name);
                }
            }
        }
    }

    /// Chat `chat` moved on the board, or its report was taken: its stop may go on. Put off where a
    /// window has still to tell the home its chats ([`Self::looks_at_what_was_put_off`]).
    pub(super) fn a_stop_may_go_on(&self, chat: u32) {
        if lock(&self.stops.late)
            .iter()
            .any(|(at, ..)| *at <= Instant::now())
        {
            self.later_with(Duration::ZERO, Home::does_what_is_late);
        }
        if !self.stops.holds(chat) {
            return;
        }
        if self.waits_to_be_told() {
            // Once told, or once the window has had its time to.
            if lock(&self.stops.put_off).insert(chat) {
                self.once_told(Duration::ZERO, move |home| {
                    if lock(&home.stops.put_off).remove(&chat) {
                        home.a_stop_moves(chat);
                    }
                });
            }
            return;
        }
        self.a_stop_moves(chat);
    }

    /// **Why chat `chat` may start no chat**: it, or one it is below, is being stopped here, or no
    /// window has told this home of it. None where it may.
    pub(super) fn refuses_a_start_by(&self, chat: u32) -> Option<String> {
        if self.is_below_a_stop(chat) {
            return Some(stops::STARTS_NOTHING.to_owned());
        }
        let known = lock(&self.holds).in_use(chat).is_some();
        (!known).then(|| purlis_host::NOT_KNOWN_TO_START.to_owned())
    }

    /// Whether chat `chat`, or one it is below, is being stopped here, by what any window said of who
    /// started it.
    fn is_below_a_stop(&self, chat: u32) -> bool {
        let started = self.who_started();
        stops::below_one_of(
            chat,
            |one| self.stops.is_under(one) || self.stops.holds(one),
            |one| started.get(&one).copied(),
        )
    }

    /// Each chat with the one that started it, read in one go: no stop is asked of while the facts are
    /// held.
    fn who_started(&self) -> HashMap<u32, u32> {
        let mut started: HashMap<u32, u32> = {
            let here = lock(&self.stops.started);
            here.iter().map(|(chat, one)| (*chat, one.asker)).collect()
        };
        let holds = lock(&self.holds);
        started.extend(holds.chats.values().filter_map(|one| {
            let from = one.from.as_ref()?;
            // A number dealt again is another chat's.
            let another = holds.chats.get(&from.chat).is_some_and(|parent| {
                from.id.is_some() && parent.id.is_some() && parent.id != from.id
            });
            (!another).then_some((one.chat, from.chat))
        }));
        started
    }

    /// **`program`, chat `number`, was started here for chat `asker`**: why it ends at once, where that
    /// one came under a stop meanwhile. Kept first, so a stop pressed meanwhile finds it, or is found.
    pub(super) fn keeps_what_it_started(
        &self,
        asker: u32,
        number: u32,
        program: &str,
    ) -> Option<String> {
        let one = StartedHere {
            asker,
            program: program.to_owned(),
        };
        lock(&self.stops.started).insert(number, one);
        if !self.is_below_a_stop(asker) {
            return None;
        }
        self.stops.are_known(&[number]);
        Some(stops::STARTS_NOTHING.to_owned())
    }

    /// **Ends each chat this home started for one that `press` stops**, or for one below it, where the
    /// window that pressed had not heard of it: what a chat being stopped started does not outlive that
    /// stop, whichever side carries it out. A cancel takes its task alone.
    fn ends_what_it_started(&self, press: &Press, answers: &[(u32, Taken)]) {
        if matches!(press.whose, Whose::Asker { .. }) || lock(&self.stops.started).is_empty() {
            return;
        }
        let stopped: BTreeSet<u32> = answers
            .iter()
            .filter(|(_, taken)| !matches!(taken, Taken::Gone | Taken::Refused))
            .map(|(chat, _)| *chat)
            .collect();
        let started = self.who_started();
        let is_of_it = |number: u32, one: &StartedHere| {
            press.chats.iter().all(|named| named.chat != number)
                && stops::below_one_of(
                    one.asker,
                    |chat| stopped.contains(&chat),
                    |chat| started.get(&chat).copied(),
                )
        };
        let programs: Arc<[String]> = {
            let mut here = lock(&self.stops.started);
            let ends: Vec<u32> = here
                .iter()
                .filter(|(number, one)| is_of_it(**number, one))
                .map(|(number, _)| *number)
                .collect();
            ends.iter()
                .filter_map(|number| here.remove(number))
                .map(|one| one.program)
                .collect()
        };
        if programs.is_empty() {
            return;
        }
        let ends = Arc::clone(&programs);
        if !self.later_with(Duration::ZERO, move |home| home.ends_programs(&ends)) {
            self.ends_programs(&programs);
        }
    }

    /// Ends each of `programs`, whose end is told of as one nobody saw.
    fn ends_programs(&self, programs: &[String]) {
        let Some(hands) = self.stops.hands.get() else {
            return;
        };
        for program in programs {
            if let Err(why) = hands.ends(program, false) {
                tracing::warn!("purlis: a chat started by one being stopped did not end ({why})");
            }
        }
    }

    /// The stop of chat `chat` takes the step its board says, by what is known of it now.
    fn a_stop_moves(&self, chat: u32) {
        let acts = {
            let mut machine = self.stops.machine();
            machine.moved(chat, |chat| self.facts_of(chat))
        };
        self.carries_on(acts);
    }

    /// A window told the home every chat, or none is there to: each stop whose chat moved meanwhile
    /// goes on. It only starts a thread, so the host may be holding its own state.
    pub(super) fn looks_at_what_was_put_off(&self) {
        if lock(&self.stops.put_off).is_empty() {
            return;
        }
        self.later_with(Duration::ZERO, |home| {
            let put_off = std::mem::take(&mut *lock(&home.stops.put_off));
            put_off
                .into_iter()
                .for_each(|chat| home.a_stop_may_go_on(chat));
        });
    }

    /// Does here and now what no thread could be started for: what is due, and each clock that has run
    /// out since. Called with nothing held.
    pub(super) fn does_what_is_late(&self) {
        let now = Instant::now();
        let mut ran_out = Vec::new();
        lock(&self.stops.late).retain(|late| {
            let waits = late.0 > now;
            if !waits {
                ran_out.push(*late);
            }
            waits
        });
        for (_, chat, number, clock) in ran_out {
            carries::ran_out(self, chat, number, clock);
            self.says_it_moved();
        }
        self.carries_what_is_due();
    }

    /// Whether a window holds the project that has not told the home its chats: what the home knows
    /// of them is another's word until then.
    fn waits_to_be_told(&self) -> bool {
        lock(&self.holds).wait_to_be_told()
    }

    /// Waits until the window there has told the home its chats, where it is stopping chat `chat`,
    /// and no longer than [`TOLD_WITHIN`]. Called with nothing held.
    pub(super) fn told_of_a_stopped(&self, chat: u32) {
        let by = Instant::now() + TOLD_WITHIN;
        while self.stops.holds(chat) && self.waits_to_be_told() && Instant::now() < by {
            std::thread::sleep(TOLD_IS_LOOKED_AT_EVERY);
        }
    }

    /// Chat `chat`'s program ended by itself: a stop of it has nothing to wait for.
    pub(super) fn a_stopped_program_ended(&self, chat: u32) {
        lock(&self.stops.unkeyed).ended(chat);
        let Some(number) = self.stops.machine().number(chat) else {
            return;
        };
        let gives_up = move |home: &Home| {
            let acts = {
                let mut machine = home.stops.machine();
                if machine.number(chat) != Some(number) {
                    return;
                }
                machine.give_up(chat, |chat| home.facts_of(chat))
            };
            home.carries_on(acts);
        };
        if self.waits_to_be_told() {
            self.once_told(Duration::ZERO, gives_up);
        } else {
            gives_up(self);
        }
    }

    /// Chat `chat` was closed by another road: its stop is let go of.
    pub(super) fn a_stopped_chat_closed(&self, chat: u32) {
        lock(&self.stops.unkeyed).ended(chat);
        self.keeps_as_it_leaves(chat);
        let acts = self.lets_go_of(chat);
        self.carries_on(acts);
    }

    /// Keeps what the word of chat `chat`'s stop needs, where its end is decided and that is not
    /// carried out yet: the chat is closed, and its number may be another's by then.
    fn keeps_as_it_leaves(&self, chat: u32) {
        // Held throughout, as [`Self::as_it_ends`] reads both under it.
        let mut leaving = lock(&self.stops.leaving);
        if self.stops.machine().how_far(chat) != Some(HowFar::Ending) {
            return;
        }
        let known = lock(&self.holds).chats.get(&chat).cloned();
        let under = lock(&self.stops.under).get(&chat).cloned();
        if let (Some(chat), Some(under)) = (known, under) {
            leaving.insert(chat.chat, Leaving { chat, under });
        }
    }

    /// Chat `chat`, whose stop is ending it, and what is known of that stop: as they were when it was
    /// closed, where it was.
    fn as_it_ends(&self, chat: u32) -> (Option<ChatFacts>, Under) {
        let leaving = lock(&self.stops.leaving);
        if let Some(one) = leaving.get(&chat) {
            return (Some(one.chat.clone()), one.under.clone());
        }
        let known = lock(&self.holds).chats.get(&chat).cloned();
        let under = lock(&self.stops.under).get(&chat).cloned();
        (known, under.unwrap_or_default())
    }

    /// The stop of chat `chat` is over, and what waited for it may begin.
    fn lets_go_of(&self, chat: u32) -> Vec<Act> {
        let under = lock(&self.stops.under).remove(&chat);
        if let Some(under) = under {
            lock(&self.stops.presses).ended(&under.program);
        }
        let mut machine = self.stops.machine();
        machine.forget(chat, |chat| self.facts_of(chat))
    }

    /// Carries `acts` out on a thread of its own, with nothing held. Where none can be started they
    /// stay due, for the next.
    fn carries_on(&self, acts: Vec<Act>) {
        let due = {
            let mut due = lock(&self.stops.due);
            due.extend(acts);
            !due.is_empty()
        };
        if due {
            self.later_with(Duration::ZERO, Home::carries_what_is_due);
        }
    }

    /// Carries out here and now what is due, and has the windows ask what came of it.
    fn carries_what_is_due(&self) {
        let acts = std::mem::take(&mut *lock(&self.stops.due));
        if !acts.is_empty() {
            carries::carry_out(self, acts);
            self.says_it_moved();
        }
    }

    /// Has each window there ask what the home holds. Called with nothing held.
    fn says_it_moved(&self) {
        if let Some(hands) = self.stops.hands.get() {
            hands.home_moved();
        }
    }

    /// Calls `then` with this home in `after`, on a thread of its own, or answers that none could be
    /// started. The home is held weakly meanwhile: a project the host lets go of is not kept open by it.
    fn later_with(&self, after: Duration, then: impl FnOnce(&Home) + Send + 'static) -> bool {
        self.on_a_thread(move |me| {
            std::thread::sleep(after);
            if let Some(home) = me.upgrade() {
                then(&home);
            }
        })
    }

    /// [`Self::later_with`], and then once the window there has told the home its chats, or has had
    /// [`TOLD_WITHIN`] to.
    fn once_told(&self, after: Duration, then: impl FnOnce(&Home) + Send + 'static) -> bool {
        self.on_a_thread(move |me| {
            std::thread::sleep(after);
            let by = Instant::now() + TOLD_WITHIN;
            while let Some(home) = me.upgrade() {
                if !home.waits_to_be_told() || Instant::now() >= by {
                    return then(&home);
                }
                drop(home);
                std::thread::sleep(TOLD_IS_LOOKED_AT_EVERY);
            }
        })
    }

    fn on_a_thread(&self, does: impl FnOnce(Weak<Home>) + Send + 'static) -> bool {
        let Some(me) = self.stops.me.get().cloned() else {
            return false;
        };
        #[cfg(test)]
        if self
            .stops
            .no_threads
            .load(std::sync::atomic::Ordering::SeqCst)
        {
            return false;
        }
        let spawned = std::thread::Builder::new()
            .name("purlisd-chat-stop".into())
            .spawn(move || does(me));
        if let Err(why) = &spawned {
            tracing::warn!("purlis: a step of a chat's stop could not be started ({why})");
        }
        spawned.is_ok()
    }

    /// The facts a stop of chat `chat` is decided on. It asks the host nothing.
    ///
    /// What was told of it stands whichever window told it: the run it was pressed in is the one that
    /// is stopped, and no window that says less of it makes it another chat.
    fn facts_of(&self, chat: u32) -> Facts {
        let board = self.stops.board().unwrap_or_default();
        let one = lock(&self.holds).chats.get(&chat).cloned();
        let turns = board.turns(chat);
        let asks = self.stops.asks(chat);
        let Some(one) = one else {
            // One the last host left in its stop, which no window has told this home of.
            if lock(&self.stops.under).contains_key(&chat) {
                return Facts::of(stops::Known {
                    state: board.state(chat),
                    asking: board.asking(chat),
                    ask_open: asks,
                    turns,
                    shell: false,
                    harness: None,
                    from: None,
                    keyed: true,
                    cancelling: false,
                });
            }
            return Facts::gone(turns);
        };
        Facts::of(stops::Known {
            state: board.state(chat),
            asking: board.asking(chat),
            ask_open: one.asks_open || asks,
            turns,
            shell: false,
            harness: harness_of(&one),
            from: one.from.as_ref(),
            keyed: lock(&self.stops.unkeyed).keyed(chat),
            cancelling: false,
        })
    }

    /// **Says that chat `chat` was stopped** to the chat that asked, where `tell`, and settles what it
    /// owed. Nothing where it had reported.
    fn says_it_was_stopped(&self, chat: u32, wrote: bool, tell: bool) -> Result<(), String> {
        let _settling = lock(&self.settling);
        let (me, under) = self.as_it_ends(chat);
        let me = me.ok_or("no window told this home whose task it is")?;
        let Some(from) = &me.from else { return Ok(()) };
        let Some(record) = dispatchrecord::latest_for(&self.root, &me.as_recorded())
            // Ended already: the chat that asked knows how, whatever the window still says is owed.
            .filter(Dispatched::running)
        else {
            return Ok(());
        };
        let (limit, below) = (under.limit, under.below);
        let board = || self.stops.board().unwrap_or_default();
        let asker = self.asker_that_reads(from, &board);
        let standing = Standing {
            from,
            asker_reads: asker.is_some(),
            stop: Stop {
                stopping: true,
                ..Stop::default()
            },
            limit,
            known: self.known_of(&me, &record),
        };
        let word = Word::Stopped { wrote, tell, below };
        let Some(comes) = comes_to(standing, word)? else {
            return Ok(());
        };
        let to = asker.map_or_else(|| from.name.clone(), |asker| asker.name);
        self.carried_out(&me, from, &record, &comes, &to)
    }
}

impl Carries for Home {
    fn stops(&self) -> MutexGuard<'_, Stops> {
        self.stops.machine()
    }

    fn facts(&self, session: u32) -> Facts {
        self.facts_of(session)
    }

    fn begun(&self, _session: u32) {}

    fn line(&self, session: u32) -> String {
        let (limit, _) = self.stops.known_of(session);
        match limit {
            Some(reached) if self.is_a_task(session) => stops::sent_at_a_limit(reached),
            _ => stops::sent_as(self.is_a_task(session)),
        }
    }

    fn is_a_task(&self, session: u32) -> bool {
        let holds = lock(&self.holds);
        let from = holds.chats.get(&session).and_then(|one| one.from.as_ref());
        from.is_some_and(|from| from.mode == Mode::Task)
    }

    fn types(&self, session: u32, bytes: &[u8]) -> Result<(), String> {
        let program = lock(&self.stops.under)
            .get(&session)
            .map(|under| under.program.clone())
            .ok_or("that chat is not being stopped")?;
        let hands = self.stops.hands.get().ok_or("this host types nothing")?;
        // With its deadline, which its own stop began just before.
        hands.keeps(&program);
        hands.types(&program, bytes)
    }

    fn typed_its_line(&self, _session: u32) {}

    fn later(&self, session: u32, number: u64, after: Duration, clock: Clock) {
        if clock == Clock::LastTurn
            && let Some(under) = lock(&self.stops.under).get_mut(&session)
        {
            let after = i64::try_from(after.as_millis()).unwrap_or(i64::MAX);
            under.deadline = Some(now_ms().saturating_add(after));
        }
        let runs = self.once_told(after, move |home| {
            carries::ran_out(home, session, number, clock);
            home.says_it_moved();
        });
        if !runs {
            let late = (Instant::now() + after, session, number, clock);
            lock(&self.stops.late).push(late);
        }
    }

    fn ends(&self, session: u32, wrote: bool, tell: bool) {
        let said = self.says_it_was_stopped(session, wrote, tell);
        if let Err(why) = &said {
            // Its record still runs, so its program's end is told of as any end nobody saw.
            tracing::warn!("purlis: chat {session} was stopped, and that is not said yet ({why})");
        }
        if lock(&self.stops.leaving).remove(&session).is_some() {
            // Closed meanwhile: its program is ended and its stop let go of, and its number may be
            // another chat's.
            return;
        }
        let program = lock(&self.stops.under)
            .get(&session)
            .map(|under| under.program.clone());
        if let (Some(program), Some(hands)) = (program, self.stops.hands.get())
            && let Err(why) = hands.ends(&program, said.is_ok())
        {
            tracing::warn!("purlis: chat {session}, stopped, did not end cleanly ({why})");
        }
        let acts = self.lets_go_of(session);
        // One closed as its program was ended here has had its word.
        lock(&self.stops.leaving).remove(&session);
        self.carries_on(acts);
    }
}

/// Whether the home can carry `press` of chat `one` to its end.
fn can_finish(one: &ChatFacts, press: &Press) -> bool {
    home_can_stop(one) && !matches!(press.whose, Whose::Asker { .. })
}
