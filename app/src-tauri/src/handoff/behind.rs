// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A dispatch's start that goes on behind its command's answer** (#10245).
//!
//! A task given a branch folder of its own, or started on a pool, can take minutes to start: the
//! remote asked for its branch, the checkout, the project held on the runner, its code sent, the
//! program started there. Every one of those ran before the command was answered, so the chat that
//! asked waited blind, and gave up before the start did.
//!
//! Now such a dispatch is decided and started on a thread of its own. **The command still hears
//! every refusal and every hold as it did**: it waits until the dispatch is let through. Past
//! [`ANSWERED_WITHIN`] a dispatch that was let through is answered [`Answer::Starting`], with the
//! number its task will run under, and the rest is told to the asking chat as a start the person
//! approved is: each stage as it is reached (`crate::startnotes`), then that it started, or why
//! not. A start that ends in time is answered exactly as before.
//!
//! **Which of the two it is, is decided under one lock** ([`Shared`]): the command's giving up and
//! the start's end, so its end is told once, by the command or by a later word, never both and
//! never neither. **A restart in the middle is told too**: from that answer until its end is told,
//! the start is in the project's record of what waits and starts (`crate::dispatchlost`), and the
//! next launch tells its chat it was lost. A panic is one: a shipped build ends on it.
//!
//! **Nothing is let through that was not before**: the same function decides it, against the same
//! limits and grants, and holds the same slot until it ends.

use std::sync::{Condvar, Mutex, PoisonError};
use std::time::Duration;

use purlis_session_protocol::steps::{self, StartId};

use super::*;

/// **How long the command waits, from the ask, for a start to end**, and longer only where the
/// dispatch is not decided yet: long enough for a small repo's branch folder and a start on this
/// machine, short enough to say "in seconds".
pub(crate) const ANSWERED_WITHIN: Duration = Duration::from_secs(5);

/// How long the end of a start waits for the command's own answer to be kept under its start
/// token: it is on its way, as the command gave up before the start ended.
const ITS_ANSWER_IS_KEPT_WITHIN: Duration = Duration::from_secs(10);

/// How often the command looks again while it waits, if nothing woke it.
const LOOKS_AGAIN_EVERY: Duration = Duration::from_secs(1);

/// What the command is answered with.
pub(super) enum Outcome {
    /// The dispatch ended in time: started, held or refused, answered as every dispatch is.
    Decided(Result<Dispatched, String>),
    /// It was let through and is still starting: the asking chat is told the rest.
    StillStarting(Answer),
}

/// What the command and its start share.
#[derive(Default)]
struct Shared {
    now: Mutex<Now>,
    moved: Condvar,
}

#[derive(Default)]
struct Now {
    /// The number the task will run under and its persona, once it is let through.
    through: Option<(u32, Option<String>)>,
    /// How it ended, while the command waits for it.
    ended: Option<Result<Dispatched, NotDispatched>>,
    /// The command was answered [`Answer::Starting`]: the start's end is told to the chat.
    answered: bool,
    /// What tells the chat each stage, from the moment the command was answered.
    watch: Option<crate::startnotes::Watch>,
    /// What the project's record names the start by, from the moment the command was answered.
    recorded: Option<u32>,
    /// The start's thread is over, however it ended.
    over: bool,
}

impl Shared {
    fn now(&self) -> std::sync::MutexGuard<'_, Now> {
        self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn let_through(&self, number: u32, persona: Option<&str>) {
        self.now().through = Some((number, persona.map(str::to_owned)));
        self.moved.notify_all();
    }

    /// The start `ended`: handed to the command while it waits, or handed back, with the persona
    /// it was let through as and its watch, where the command was answered already.
    fn ended(&self, ended: Result<Dispatched, NotDispatched>) -> Option<Late> {
        let mut now = self.now();
        if !now.answered {
            now.ended = Some(ended);
            drop(now);
            self.moved.notify_all();
            return None;
        }
        Some(Late {
            ended,
            through: now.through.take(),
            watch: now.watch.take(),
        })
    }
}

/// A start that ended after its command was answered.
struct Late {
    ended: Result<Dispatched, NotDispatched>,
    /// The number it was let through under, which its chat was told, and its persona.
    through: Option<(u32, Option<String>)>,
    watch: Option<crate::startnotes::Watch>,
}

/// Says the start's thread is over when it is dropped, so the command never waits on one that
/// ended without a word, and takes the start out of the project's record.
struct Over<'a> {
    held: &'a Held,
    shared: Arc<Shared>,
}

impl Drop for Over<'_> {
    fn drop(&mut self) {
        let recorded = {
            let mut now = self.shared.now();
            now.over = true;
            now.recorded.take()
        };
        self.shared.moved.notify_all();
        if let Some(id) = recorded {
            self.held.runner_dispatches().start_over(id);
        }
    }
}

/// Decides and starts the task `wanted`: here where its start is over in moments, and on a thread
/// of its own where it takes a while ([`takes_a_while`]), which the command waits
/// [`ANSWERED_WITHIN`] for.
pub(super) fn dispatched(held: &Held, plane: &PlaneId, wanted: &Wanted) -> Outcome {
    let here = || Outcome::Decided(dispatch_it(held, plane, wanted, STARTING));
    let Some(owned) = held
        .weak()
        .upgrade()
        .filter(|_| takes_a_while(held, wanted))
    else {
        return here();
    };
    let shared = Arc::new(Shared::default());
    let start = StartId::mint();
    #[cfg(test)]
    let stood_in = purlis_core::enforcement::stood_in_on_this_thread();
    let spawned = std::thread::Builder::new()
        .name("purlis-dispatch-start".to_owned())
        .spawn({
            let (shared, plane) = (Arc::clone(&shared), plane.clone());
            let (wanted, start) = (wanted.clone(), start.clone());
            move || {
                #[cfg(test)]
                stood_in();
                starts(&owned, &plane, &wanted, start, &shared);
            }
        });
    if spawned.is_err() {
        // No thread to be had: started here, as every dispatch was.
        return here();
    }
    waits_for(held, wanted, &start, &shared)
}

/// **Whether the start of `wanted` can take longer than a command should wait**: a branch folder
/// is cut for it, or it starts on a pool. One that would be refused is decided at once.
fn takes_a_while(held: &Held, wanted: &Wanted) -> bool {
    would_start(held, wanted).is_ok_and(|would| would.cuts)
        || crate::runnerdispatches::starts_on(held, wanted).is_some()
}

/// The start itself, on its own thread, each step of it named by `start`.
fn starts(held: &Held, plane: &PlaneId, wanted: &Wanted, start: StartId, shared: &Arc<Shared>) {
    let _over = Over {
        held,
        shared: Arc::clone(shared),
    };
    let _named = steps::starting(start);
    // Its limits kept as data, so a stop names the one change that lets it start (#9928).
    let ((), _) = purlis_core::poollimits::attempt(|| {
        let ended = crate::hostedsessions::waits_on_a_busy_runner(|| {
            dispatch_telling(held, plane, wanted, STARTING, &|number, persona| {
                shared.let_through(number, persona);
            })
        });
        let Some(late) = shared.ended(ended) else {
            return;
        };
        // The command's answer is kept under its token as it returns, and what this start came to
        // takes its place: so never before it is there.
        if let Some(token) = &wanted.start {
            drop(
                held.starts()
                    .begin(wanted.chat, token, ITS_ANSWER_IS_KEPT_WITHIN),
            );
        }
        // **A start the person's stop refused is not a failed one** (D-T59-j4), late as at once:
        // no row, and nothing told to a chat that is being stopped.
        let stopped = late.ended.as_ref().is_err_and(|not| {
            not.row.is_none() && not.why.starts_with(crate::stopping::STARTS_NOTHING)
        });
        if stopped {
            stopped_with_its_asker(held, wanted);
        } else {
            let (number, persona) = late.through.unzip();
            let told = (wanted, persona.flatten(), number);
            settled(held, told, late.ended, &|arrived| held.arrived(arrived));
        }
        drop(late.watch);
    });
}

/// The command's wait: until the dispatch ends, or [`ANSWERED_WITHIN`] once it was let through.
fn waits_for(held: &Held, wanted: &Wanted, start: &StartId, shared: &Shared) -> Outcome {
    let until = Instant::now() + answered_within();
    let mut now = shared.now();
    loop {
        if let Some(ended) = now.ended.take() {
            return Outcome::Decided(ended.map_err(|not| not.why));
        }
        if now.over {
            return Outcome::Decided(Err(
                "purlis stopped starting it before it could say how it went. `purlis dispatch \
                 list` shows whether it runs."
                    .to_owned(),
            ));
        }
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero()
            && let Some((number, persona)) = now.through.clone()
        {
            now.answered = true;
            // Before the answer is out, so no restart falls between the two.
            let pool = crate::runnerdispatches::starts_on(held, wanted);
            now.recorded = Some(held.runner_dispatches().starts_behind(wanted, pool));
            now.watch = Some(watched(held, wanted, start));
            return Outcome::StillStarting(Answer::Starting {
                chat: number,
                name: wanted.shown().unwrap_or_else(|| number.to_string()),
                persona,
            });
        }
        let next = if left.is_zero() {
            LOOKS_AGAIN_EVERY
        } else {
            left.min(LOOKS_AGAIN_EVERY)
        };
        now = shared
            .moved
            .wait_timeout(now, next)
            .unwrap_or_else(PoisonError::into_inner)
            .0;
    }
}

/// Tells the asking chat each stage of the start from now on.
fn watched(held: &Held, wanted: &Wanted, start: &StartId) -> crate::startnotes::Watch {
    let (weak, told) = (held.weak(), wanted.clone());
    crate::startnotes::Watch::begin(
        start.clone(),
        start_key(wanted),
        crate::runnerdispatches::starts_on(held, wanted),
        move |note| {
            if let Some(held) = weak.upgrade() {
                tell_starting(&held, &told, note);
            }
        },
    )
}

/// [`ANSWERED_WITHIN`]. In a test, long enough that a slow machine changes no answer, unless the
/// test says otherwise ([`answering_within`]).
fn answered_within() -> Duration {
    #[cfg(test)]
    if let Some(within) = WAITS.get() {
        return within;
    }
    ANSWERED_WITHIN
}

#[cfg(test)]
thread_local! {
    /// How long a command asked on this thread waits, where a test's differs from the app's.
    static WAITS: std::cell::Cell<Option<Duration>> =
        const { std::cell::Cell::new(Some(Duration::from_secs(120))) };
}

/// Every dispatch asked on this thread is answered within `within` from now on.
#[cfg(test)]
pub(super) fn answering_within(within: Duration) {
    WAITS.set(Some(within));
}
