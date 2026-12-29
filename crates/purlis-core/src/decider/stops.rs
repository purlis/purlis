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
//! left to the window, and so is a cancel.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, MutexGuard, OnceLock, Weak};
use std::time::Duration;

use purlis_host::Hands;
use purlis_session_protocol::session::Whose as Typist;

use super::*;
use crate::dispatchlimits::Reached;
use crate::harness::Harness;
use crate::stops::carries::{self, Carries, Clock};
use crate::stops::keyed::Unkeyed;
use crate::stops::presses::{Open, Press, Presses, Taken, Whose};
use crate::stops::{self, Act, Facts, Stops, Way};
use crate::taskreport::Stop;
use crate::taskreport::comes::{Standing, Word, comes_to};

/// Reads the board the channel keeps.
type ReadsBoard = Arc<dyn Fn() -> Board + Send + Sync>;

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
    /// The home itself, for what goes on after a call has returned.
    me: OnceLock<Weak<Home>>,
}

/// One chat's stop, beside its step in the machine.
#[derive(Debug, Clone, Default)]
struct Under {
    /// The run that was pressed.
    program: String,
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

/// **What a home keeps of a stop for the next host's**, with what else that keeps of the program:
/// ids, times and the limit, and no text of the chat.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct KeptStop {
    /// The purlis that wrote it: a restart is of one version, so another's is not read.
    by: String,
    program: String,
    presses: Vec<String>,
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
        // Asked of the host before anything here is held.
        let programs: HashMap<u32, String> = {
            let hands = self.stops.hands.get();
            let runs = |chat| Some((chat, hands?.program_of(chat)?));
            press
                .chats
                .iter()
                .filter_map(|one| runs(one.chat))
                .collect()
        };
        let (answers, begins, acts) = {
            let _settling = lock(&self.settling);
            let chats: HashMap<u32, ChatFacts> = {
                let holds = lock(&self.holds);
                if !holds.links.contains(&link) {
                    return Err("this link holds the project no more".to_owned());
                }
                press
                    .chats
                    .iter()
                    .filter_map(|one| Some((one.chat, holds.in_use(one.chat)?.clone())))
                    .collect()
            };
            let (answers, begins) = lock(&self.stops.presses).asked(press, |chat| {
                let one = chats.get(&chat).filter(|one| can_finish(one, press))?;
                let stopping = self.stops.holds(chat);
                Some(Open {
                    id: one.id.as_deref(),
                    program: programs.get(&chat).map(String::as_str),
                    from: one.from.as_ref(),
                    stopping,
                    here: stopping,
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
        if press.way == Way::Report && !begins.is_empty() {
            // Kept before anything is typed, so a host started again types nothing twice.
            let programs: Vec<String> = begins
                .iter()
                .filter_map(|chat| programs.get(chat).cloned())
                .collect();
            self.later_with(Duration::ZERO, move |home| {
                if let Some(hands) = home.stops.hands.get() {
                    programs.iter().for_each(|program| hands.keeps(program));
                }
                home.carries(acts);
            });
        } else {
            self.carries_on(acts);
        }
        Ok(answers)
    }

    /// What the home answers a window on `link` that told it `presses`; none where it was given
    /// nothing to carry a stop out with.
    pub(super) fn stops_here(
        &self,
        link: u64,
        presses: &[Press],
        before: Vec<StopUnderWay>,
    ) -> Result<Option<StopsHere>, String> {
        if self.stops.hands.get().is_none() {
            return Ok(None);
        }
        let mut answers = Vec::new();
        for press in presses {
            answers.push((press.id.clone(), self.pressed(link, press)?));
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
        if !self.stops.holds(chat) {
            return None;
        }
        let under = lock(&self.stops.under).get(&chat).cloned()?;
        Some(KeptStop {
            by: env!("CARGO_PKG_VERSION").to_owned(),
            presses: lock(&self.stops.presses).of(&under.program),
            program: under.program,
            limit: under.limit,
            deadline: under.deadline,
            asker: under.asker,
            task: under.task,
        })
    }

    /// **The last host's home was stopping chat `chat`, which ran on**: nothing is typed into it
    /// again, and it ends as it next waits, or at the deadline it had.
    pub(super) fn goes_on_with(&self, chat: u32, kept: KeptStop) {
        if kept.by != env!("CARGO_PKG_VERSION") {
            return;
        }
        let left = kept.deadline.map_or(stops::LAST_TURN, |deadline| {
            let left = u64::try_from(deadline.saturating_sub(now_ms())).unwrap_or(0);
            Duration::from_millis(left).min(stops::LAST_TURN)
        });
        lock(&self.stops.presses).take_over(&kept.program, kept.presses);
        let under = Under {
            program: kept.program,
            limit: kept.limit,
            below: Vec::new(),
            deadline: kept.deadline,
            asker: kept.asker,
            task: kept.task,
        };
        lock(&self.stops.under).insert(chat, under);
        let number = self.stops.machine().take_over(chat, kept.asker, kept.task);
        self.later(chat, number, left, Clock::LastTurn);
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
            kept.program = programs.get(chat).cloned().unwrap_or_default();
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

    /// Chat `chat` moved on the board, or its report was taken: its stop may go on.
    pub(super) fn a_stop_may_go_on(&self, chat: u32) {
        let acts = {
            let mut machine = self.stops.machine();
            if machine.idle() {
                return;
            }
            machine.moved(chat, |chat| self.facts_of(chat))
        };
        self.carries_on(acts);
    }

    /// Chat `chat`'s program ended by itself: a stop of it has nothing to wait for.
    pub(super) fn a_stopped_program_ended(&self, chat: u32) {
        lock(&self.stops.unkeyed).ended(chat);
        let acts = {
            let mut machine = self.stops.machine();
            machine.give_up(chat, |chat| self.facts_of(chat))
        };
        self.carries_on(acts);
    }

    /// Chat `chat` was closed by another road: its stop is let go of.
    pub(super) fn a_stopped_chat_closed(&self, chat: u32) {
        lock(&self.stops.unkeyed).ended(chat);
        let acts = self.lets_go_of(chat);
        self.carries_on(acts);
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

    /// Carries `acts` out on a thread of its own, with nothing held.
    fn carries_on(&self, acts: Vec<Act>) {
        if !acts.is_empty() {
            self.later_with(Duration::ZERO, move |home| home.carries(acts));
        }
    }

    /// Carries `acts` out here and now, and has the windows ask what came of it.
    fn carries(&self, acts: Vec<Act>) {
        carries::carry_out(self, acts);
        self.says_it_moved();
    }

    /// Has each window there ask what the home holds. Called with nothing held.
    fn says_it_moved(&self) {
        if let Some(hands) = self.stops.hands.get() {
            hands.home_moved();
        }
    }

    /// Calls `then` with this home in `after`, on a thread of its own. The home is held weakly
    /// meanwhile: a project the host lets go of is not kept open by it.
    fn later_with(&self, after: Duration, then: impl FnOnce(&Home) + Send + 'static) {
        let Some(me) = self.stops.me.get().cloned() else {
            return;
        };
        let spawned = std::thread::Builder::new()
            .name("purlisd-chat-stop".into())
            .spawn(move || {
                std::thread::sleep(after);
                if let Some(home) = me.upgrade() {
                    then(&home);
                }
            });
        if let Err(why) = spawned {
            // It is still bounded by its other clocks, and by the person's second press.
            tracing::warn!("purlis: a step of a chat's stop could not be started ({why})");
        }
    }

    /// The facts a stop of chat `chat` is decided on. It asks the host nothing.
    fn facts_of(&self, chat: u32) -> Facts {
        let board = self.stops.board().unwrap_or_default();
        let one = lock(&self.holds).in_use(chat).cloned();
        let turns = board.turns(chat);
        let Some(one) = one else {
            // One the last host left in its stop, which no window has told this home of.
            if lock(&self.stops.under).contains_key(&chat) {
                return Facts::of(stops::Known {
                    state: board.state(chat),
                    asking: board.asking(chat),
                    ask_open: false,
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
            ask_open: one.asks_open,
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
        let Some(me) = lock(&self.holds).in_use(chat).cloned() else {
            return Ok(());
        };
        let Some(from) = &me.from else { return Ok(()) };
        let Some(record) = dispatchrecord::latest_for(&self.root, &me.as_recorded())
            // Ended already: the chat that asked knows how, whatever the window still says is owed.
            .filter(Dispatched::running)
        else {
            return Ok(());
        };
        let (limit, below) = self.stops.known_of(chat);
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
        let from = holds.in_use(session).and_then(|one| one.from.as_ref());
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
        self.later_with(after, move |home| {
            carries::ran_out(home, session, number, clock);
            home.says_it_moved();
        });
    }

    fn ends(&self, session: u32, wrote: bool, tell: bool) {
        if let Err(why) = self.says_it_was_stopped(session, wrote, tell) {
            // Its record still runs, so its program's end is told of as any end nobody saw.
            tracing::warn!("purlis: chat {session} was stopped, and that is not said yet ({why})");
        }
        let program = lock(&self.stops.under)
            .get(&session)
            .map(|under| under.program.clone());
        if let (Some(program), Some(hands)) = (program, self.stops.hands.get())
            && let Err(why) = hands.ends(&program)
        {
            tracing::warn!("purlis: chat {session}, stopped, did not end cleanly ({why})");
        }
        let acts = self.lets_go_of(session);
        self.carries_on(acts);
    }
}

/// Whether the home can carry `press` of chat `one` to its end.
fn can_finish(one: &ChatFacts, press: &Press) -> bool {
    // The word of a handed-off chat goes on no record of a task, which is all the home writes.
    let handed_off = one
        .from
        .as_ref()
        .is_some_and(|from| from.mode == Mode::Handoff);
    let waits = one
        .from
        .as_ref()
        .is_some_and(|from| from.report.request().is_some());
    !waits
        && !handed_off
        && !one.hibernated
        && harness_of(one).is_some()
        && !matches!(press.whose, Whose::Asker { .. })
}

fn harness_of(one: &ChatFacts) -> Option<Harness> {
    one.harness
        .as_deref()
        .and_then(Harness::of_registry_or_kind)
}
