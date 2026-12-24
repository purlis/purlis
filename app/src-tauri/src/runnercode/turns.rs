// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **One send of a repository to a runner at a time** (#10411). Chats that start together on a
//! runner that lacks the project would each send it whole, share the link between them and all
//! run out of the pool's Longest code send. Here the first takes the repository's turn and sends
//! it; each other waits, its start saying so with how far that send has got (`code_wait`), and
//! then asks the runner what it holds and sends only its difference.
//!
//! - **Whose turn it is, is this app's**, by runner, project and repository, whichever of its
//!   windows or links sends.
//! - **The wait is no part of a send's time.** A send's budget starts once it has its turn, so
//!   Longest code send bounds the send that goes, never the queue behind it.
//! - **A whole send that ran out of that time ends the starts that waited on it**, in its words
//!   and with its limit: each would send the same code whole and run out the same way. A send that
//!   ended any other way, or that carried a difference alone, hands the next its turn.
//! - **A wait ends at once** at its own person's Cancel, or where its own link is over.

use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, Instant};

use purlis_core::poollimits::Refused;
use purlis_session_protocol::steps::{self, Cause, Moved, Name, Step};

use crate::hostedsessions::NotSent;

/// How often a wait looks at its Cancel, its link and the send it waits on.
const LOOKS_EVERY: Duration = Duration::from_millis(200);

/// **A repository on a runner**: what one send at a time is for.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) struct Of {
    /// The runner, by its pool, its name and the key its host proved.
    pub(super) runner: String,
    /// The project, by its id.
    pub(super) project: String,
    /// The repository's folder in the project, empty for the project's own.
    pub(super) rel: String,
}

/// The order of one repository's sends.
#[derive(Default)]
pub(super) struct Order {
    now: Mutex<Now>,
    freed: Condvar,
}

#[derive(Default)]
struct Now {
    /// The number the last turn was given.
    last: u64,
    /// The turn held, and the try of a send it is on.
    held: Option<(u64, Option<Going>)>,
    /// The last turn whose whole send ran out of its time.
    out_of_time: Option<(u64, OutOfTime)>,
}

/// One try of a send, as those that wait on it read it.
#[derive(Clone)]
struct Going {
    /// Which of its turn's tries this is, so a new one is told from the last.
    at: u32,
    moved: Moved,
    of: u64,
    gives_up: Option<Instant>,
}

/// **Why a whole send ran out of its time**, for the starts that waited on it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct OutOfTime {
    pub(super) why: String,
    /// The limit it hit, which each of them offers to raise too.
    pub(super) hit: Option<Refused>,
}

/// How a wait for a turn ended.
pub(super) enum Waited {
    Turn(Turn),
    OutOfTime(OutOfTime),
    /// The start's own Cancel, or its own link's end.
    Stopped(NotSent),
}

/// The order of the repository `of`, shared by every send of it while any is held or waited for.
pub(super) fn order_of(of: Of) -> Arc<Order> {
    static ORDERS: std::sync::LazyLock<Mutex<HashMap<Of, Weak<Order>>>> =
        std::sync::LazyLock::new(Mutex::default);
    let mut orders = ORDERS.lock().unwrap_or_else(PoisonError::into_inner);
    orders.retain(|_, order| order.strong_count() > 0);
    if let Some(order) = orders.get(&of).and_then(Weak::upgrade) {
        return order;
    }
    let order = Arc::default();
    orders.insert(of, Arc::downgrade(&order));
    order
}

impl Order {
    /// **This send's turn**, waited for where another holds it, until `stops` says why not.
    pub(super) fn turn(self: &Arc<Self>, stops: impl Fn() -> Option<NotSent>) -> Waited {
        let mut now = self.now();
        let mut waiting: Option<Waiting> = None;
        let mut since = None;
        loop {
            if let (Some(since), Some((number, out))) = (since, &now.out_of_time)
                && *number >= since
            {
                if let Some(waiting) = &mut waiting {
                    waiting.step.found(Cause::TimedOut);
                }
                return Waited::OutOfTime(out.clone());
            }
            let Some((number, going)) = &now.held else {
                if let Some(waiting) = waiting {
                    waiting.step.done();
                }
                now.last += 1;
                now.held = Some((now.last, None));
                return Waited::Turn(Turn(Shown {
                    order: Arc::clone(self),
                    number: now.last,
                }));
            };
            since.get_or_insert(*number);
            let mut on = match waiting.take() {
                Some(on) if on.number == *number => on,
                before => {
                    if let Some(before) = before {
                        before.step.done();
                    }
                    Waiting {
                        number: *number,
                        step: steps::begin(Name::CodeWait),
                        at: None,
                    }
                }
            };
            on.says(going.as_ref());
            if let Some(why) = stops() {
                if why.cancelled {
                    on.step.cancelled();
                } else if let Some(cause) = why.cause {
                    on.step.found(cause);
                }
                return Waited::Stopped(why);
            }
            waiting = Some(on);
            now = self
                .freed
                .wait_timeout(now, LOOKS_EVERY)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }

    fn now(&self) -> MutexGuard<'_, Now> {
        self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// One wait on one turn: a `code_wait` step, saying how far the send it waits on has got.
struct Waiting {
    number: u64,
    step: Step,
    /// The try last said.
    at: Option<u32>,
}

impl Waiting {
    fn says(&mut self, going: Option<&Going>) {
        let Some(going) = going.filter(|going| self.at != Some(going.at)) else {
            return;
        };
        self.at = Some(going.at);
        self.step.moving(&going.moved, going.of);
        if let Some(gives_up) = going.gives_up {
            self.step
                .gives_up_within(gives_up.saturating_duration_since(Instant::now()));
        }
    }
}

/// **A repository's turn, held**: the next send goes as this is dropped.
pub(crate) struct Turn(Shown);

impl Turn {
    /// What tells those that wait how far this turn's send has got.
    pub(super) fn shown(&self) -> Shown {
        self.0.clone()
    }

    /// **This turn's send carried the repository whole and ran out of its time**: said to each
    /// start that waited on it, which then sends nothing.
    pub(super) fn ran_out(&self, out: OutOfTime) {
        self.0.order.now().out_of_time = Some((self.0.number, out));
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        self.0.order.now().held = None;
        self.0.order.freed.notify_all();
    }
}

/// **Where a send says how far it has got**, for those that wait on it.
#[derive(Clone)]
pub(crate) struct Shown {
    order: Arc<Order>,
    number: u64,
}

impl Shown {
    /// A try of the send begins: it moves `of` bytes, counted in `moved`, and is given up
    /// `within` from now.
    pub(crate) fn goes(&self, moved: &Moved, of: u64, within: Duration) {
        let mut now = self.order.now();
        if let Some((_, going)) = now.held.as_mut().filter(|held| held.0 == self.number) {
            *going = Some(Going {
                at: going.as_ref().map_or(0, |before| before.at + 1),
                moved: moved.clone(),
                of,
                gives_up: Instant::now().checked_add(within),
            });
        }
    }
}

#[cfg(test)]
mod tests;
