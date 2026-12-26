// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **One send of a repository to a runner at a time** (#10411). Chats that start together on a
//! runner that lacks the project would each send it whole, share the link between them and all
//! run out of the pool's Longest code send. Here the first takes the repository's slot and sends
//! it; each other waits, its start saying so with how far that send has got (`code_wait`), and
//! then asks the runner what it holds and sends only its difference.
//!
//! - **Whose slot it is, is this app's to say**, by runner, project and repository, whichever of its
//!   windows or links sends.
//! - **The wait is no part of a send's time.** A send's budget starts once it has the slot, so
//!   Longest code send bounds the send that goes, never the queue behind it.
//! - **A whole send that ran out of that time ends the starts that waited on it**, in its words and
//!   with its limit: each would send the same code whole and run out the same way. Where its bundle
//!   is kept to be resumed, those that send the same work go on from it, and the others end
//!   (#10463). A send that ended any other way, or that carried a difference alone, hands the slot
//!   on.
//! - **A wait ends** at its own person's Cancel, or where its own link is over, looked at every
//!   [`LOOKS_EVERY`].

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
pub(super) struct RepoThere {
    /// The runner, by its pool, its name and the key its host proved.
    pub(super) runner: String,
    /// The project, by its id.
    pub(super) project: String,
    /// The repository's folder in the project, empty for the project's own.
    pub(super) rel: String,
}

/// The one place there is for a send of a repository to a runner: held by one send at a time, and
/// waited for by the others, in no order between them.
#[derive(Default)]
pub(super) struct Slot {
    now: Mutex<SlotState>,
    freed: Condvar,
}

#[derive(Default)]
struct SlotState {
    /// The number the last send to hold it was given.
    last: u64,
    /// The number of the send that holds it, and the try it is on.
    held: Option<(u64, Option<Going>)>,
    /// The last send that ran out of its time and ends those that waited on it, as
    /// [`OutOfTime::ends`] says.
    out_of_time: Option<(u64, OutOfTime)>,
}

/// One try of a send, as those that wait on it read it.
#[derive(Clone)]
struct Going {
    /// Which of its send's tries this is, so a new one is told from the last.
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
    /// Its bundle is kept, so a start of the same work goes on from it ([`Sends::WithCheckout`]).
    pub(super) kept: bool,
}

/// **What a start that asks for a slot sends**, which says whether a kept bundle is of use to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Sends {
    /// The repository with its checkout, whose bundle is kept to be resumed.
    WithCheckout,
    /// A branch, a send ahead of a move or a move: none of them is kept, or takes what is.
    WithoutKeeping,
}

impl OutOfTime {
    /// Whether a start that waited on this send and `sends` ends with it: each but one that goes
    /// on from its kept bundle would send the same code from the beginning.
    fn ends(&self, sends: Sends) -> bool {
        !(self.kept && sends == Sends::WithCheckout)
    }
}

/// How a wait for a slot ended.
pub(super) enum Waited {
    Held(HeldSlot),
    OutOfTime(OutOfTime),
    /// The start's own Cancel, or its own link's end.
    Stopped(NotSent),
}

/// The slot of the repository `of`, shared by every send of it while any is held or waited for.
pub(super) fn slot_of(of: RepoThere) -> Arc<Slot> {
    static SLOTS: std::sync::LazyLock<Mutex<HashMap<RepoThere, Weak<Slot>>>> =
        std::sync::LazyLock::new(Mutex::default);
    let mut slots = SLOTS.lock().unwrap_or_else(PoisonError::into_inner);
    slots.retain(|_, slot| slot.strong_count() > 0);
    if let Some(slot) = slots.get(&of).and_then(Weak::upgrade) {
        return slot;
    }
    let slot = Arc::default();
    slots.insert(of, Arc::downgrade(&slot));
    slot
}

impl Slot {
    /// **The slot, for this send** of `sends`, waited for where another holds it, until `stops` says
    /// why not.
    pub(super) fn take(
        self: &Arc<Self>,
        sends: Sends,
        stops: impl Fn() -> Option<NotSent>,
    ) -> Waited {
        let mut now = self.now();
        let mut waiting: Option<Waiting> = None;
        let mut since = None;
        loop {
            if let (Some(since), Some((number, out))) = (since, &now.out_of_time)
                && *number >= since
                && out.ends(sends)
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
                return Waited::Held(HeldSlot(Progress {
                    slot: Arc::clone(self),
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

    fn now(&self) -> MutexGuard<'_, SlotState> {
        self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// One wait on one send: a `code_wait` step, saying how far the send it waits on has got.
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

/// **A repository's slot, held**: the next send goes as this is dropped.
pub(crate) struct HeldSlot(Progress);

impl HeldSlot {
    /// What tells those that wait how far this slot's send has got.
    pub(super) fn progress(&self) -> Progress {
        self.0.clone()
    }

    /// **This slot's send carried the repository whole and ran out of its time**: said to each
    /// start that waited on it, which then sends nothing, unless it can go on from what is kept.
    pub(super) fn ran_out(&self, out: OutOfTime) {
        self.0.slot.now().out_of_time = Some((self.0.number, out));
    }
}

impl Drop for HeldSlot {
    fn drop(&mut self) {
        self.0.slot.now().held = None;
        self.0.slot.freed.notify_all();
    }
}

/// **Where a send says how far it has got**, for those that wait on it.
#[derive(Clone)]
pub(crate) struct Progress {
    slot: Arc<Slot>,
    number: u64,
}

impl Progress {
    /// A try of the send begins: it moves `of` bytes, counted in `moved`, and is given up
    /// `within` from now.
    pub(crate) fn goes(&self, moved: &Moved, of: u64, within: Duration) {
        let mut now = self.slot.now();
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
