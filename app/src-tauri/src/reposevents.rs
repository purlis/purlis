// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The Repos view's event follows its model** (V2.5, design §7.2): one emitter per held project keeps the
//! model it last sent, and when it is told something may have changed, it assembles the model
//! again, asks core's [`changes`] what moved, and sends one numbered event, or none for
//! nothing. No cause has code of its own beyond telling it (R-301).
//!
//! - **Coalesced** (R-306): an event goes out `Limits::coalesce` after the first change since
//!   the last one, and `Limits::coalesce_measuring` while a measure pass runs, so a burst of 50
//!   changes is one event. The wait is the shared clock's [`Time::wait_until_or`], never a
//!   timeout: no file here sleeps or reads the real clock (R-606).
//! - **Ordered** (R-304): `generation` is one counter per plane, stepping by one per event, and
//!   `repos_model` answers the last one sent. The registry keeps it (`Planes`), so a project
//!   let go of and held again goes on from its last, as a window still holding the view needs.
//! - **Only to who holds the view** (R-305): [`Viewers`] records each window that asked
//!   `repos_model`; the one emit site, [`crate::windows::emit_repos_model_changed`], sends to
//!   those of the plane's window set alone, and to none when no window holds the plane. The
//!   plane's other windows get its glance (R-258), from the same site: the disks under pressure and
//!   the disk notices, only when they change.
//! - **No process per event** (T6): assembling reads what the sweeper heard, and nothing else.
//!
//! [`changes`]: purlis_core::reposmodel::changed::changes

use std::collections::{BTreeSet, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

use purlis_core::forge::budget::Time;
use purlis_core::forklock::counting::Carried;
use purlis_core::reposmodel::ReposModel;
use purlis_core::reposmodel::changed::{
    ActResult, ReposGlance, ReposModelChanged, changes, unmoved,
};
use purlis_core::sweep::Limits;

use crate::planes::PlaneId;

/// Where an event goes, with the results of the acts it answers, each by the window that asked:
/// the app's is [`crate::windows::emit_repos_model_changed`].
pub(crate) type Sends = Arc<dyn Fn(&PlaneId, &ReposModelChanged, &[Acted]) + Send + Sync>;

/// An act's result, and the label of the window that asked it (R-303).
pub(crate) type Acted = (String, ActResult);

/// How the emitter reads the model as it is now.
pub(crate) type Reads = Box<dyn Fn() -> ReposModel + Send>;

/// **Which windows hold the Repos view open**, by plane (R-305): a window that asked
/// `repos_model`, until it closes the view (`repos_view_closed`, V3) or the window is
/// destroyed.
#[derive(Default)]
pub struct Viewers {
    held: Mutex<HashMap<PlaneId, BTreeSet<String>>>,
    /// The glance last told the windows without the view, by plane (R-258): none is the empty
    /// one, no disk under pressure.
    glances: Mutex<HashMap<PlaneId, ReposGlance>>,
}

impl Viewers {
    fn held(&self) -> MutexGuard<'_, HashMap<PlaneId, BTreeSet<String>>> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `window` holds `plane`'s view open: it asked for the whole model. Then `opened`, run while no other window's hold or going can
    /// come between: what follows who holds the view (M5's sweeper) is set in the same order
    /// the record moves.
    pub(crate) fn holds(&self, window: &str, plane: &PlaneId, opened: impl FnOnce()) {
        let mut held = self.held();
        held.entry(plane.clone())
            .or_default()
            .insert(window.to_owned());
        opened();
    }

    /// Whether `window` holds `plane`'s view open.
    pub fn is_holding(&self, window: &str, plane: &PlaneId) -> bool {
        self.held()
            .get(plane)
            .is_some_and(|windows| windows.contains(window))
    }

    /// **Whether `glance` differs from the one last told for `plane`**, keeping it as the last
    /// where it does. Before any, the last is the empty glance: no pressure is nothing to say.
    pub fn glance_changed(&self, plane: &PlaneId, glance: &ReposGlance) -> bool {
        let mut glances = self.glances.lock().unwrap_or_else(PoisonError::into_inner);
        let was = glances.get(plane).map_or_else(
            || ReposGlance {
                plane: glance.plane.clone(),
                ..ReposGlance::default()
            },
            Clone::clone,
        );
        if was == *glance {
            return false;
        }
        glances.insert(plane.clone(), glance.clone());
        true
    }

    /// `window` closed `plane`'s view (V3's `repos_view_closed`): it holds it no longer, until
    /// it asks `repos_model` again. Its views of other planes stay. Then `let_go`, where no
    /// window holds the plane's view now, run while no other window's hold can come between (M5,
    /// R-281).
    pub(crate) fn closes(&self, window: &str, plane: &PlaneId, let_go: impl FnOnce()) {
        let mut held = self.held();
        if let Some(windows) = held.get_mut(plane)
            && windows.remove(window)
            && windows.is_empty()
        {
            held.remove(plane);
            let_go();
        }
    }

    /// `window` is gone: it holds no view. Then `let_go` for each plane no window holds the view of now,
    /// run while no other window's hold can come between (M5, R-281).
    pub(crate) fn forget(&self, window: &str, mut let_go: impl FnMut(&PlaneId)) {
        let mut held = self.held();
        held.retain(|plane, windows| {
            if windows.remove(window) && windows.is_empty() {
                let_go(plane);
            }
            !windows.is_empty()
        });
    }
}

/// What the emitter's thread and its owner share.
struct Shared {
    state: Mutex<State>,
    moved: Condvar,
    /// The plane's count, kept by the registry across holds.
    generation: Arc<AtomicU64>,
    /// Held while an event is read, numbered and sent, and while `repos_model` reads its
    /// answer: an answer is never newer than its generation's event and older than the next.
    sending: Mutex<()>,
}

#[derive(Default)]
struct State {
    /// When the first change since the last event was told, on the clock's monotonic reading.
    changed_at: Option<u64>,
    measuring: bool,
    stopped: bool,
    /// The thread waits for a change, with none told.
    idle: bool,
    /// The time the thread waits for on the clock, while it waits out a window.
    waiting_until: Option<u64>,
    /// How many times it was told something may have changed.
    told: usize,
    /// The acts come to since the last event, each with the window that asked (R-303).
    acts: Vec<Acted>,
}

/// **One project's emitter**: its thread, stopped and joined when dropped.
pub(crate) struct Emitter {
    shared: Arc<Shared>,
    time: Arc<dyn Time>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Emitter {
    /// Starts the thread for `plane`, reading the model through `reads` and sending through
    /// `sends`, numbering from the plane's count `generation`, its work counted in `counts`
    /// (D25.3: a test's scope; the app hands an empty one).
    pub(crate) fn start(
        plane: PlaneId,
        time: Arc<dyn Time>,
        limits: Limits,
        reads: Reads,
        sends: Sends,
        generation: Arc<AtomicU64>,
        counts: Carried,
    ) -> std::io::Result<Emitter> {
        let shared = Arc::new(Shared {
            state: Mutex::default(),
            moved: Condvar::new(),
            generation,
            sending: Mutex::new(()),
        });
        let thread = {
            let (shared, time) = (Arc::clone(&shared), Arc::clone(&time));
            std::thread::Builder::new()
                .name("purlis-repos-events".into())
                .spawn(move || {
                    emitting(&plane, &*time, &limits, &reads, &sends, &counts, &shared)
                })?
        };
        Ok(Emitter {
            shared,
            time,
            thread: Some(thread),
        })
    }

    fn state(&self) -> MutexGuard<'_, State> {
        lock(&self.shared.state)
    }

    /// **Something may have changed**: an event follows within the coalescing window, if the
    /// model did change.
    pub(crate) fn changed(&self) {
        let now = self.time.monotonic();
        let mut state = self.state();
        state.told += 1;
        state.changed_at.get_or_insert(now);
        self.shared.moved.notify_all();
    }

    /// **An act `window` asked has come to `result`** (R-303): the next event goes out even if
    /// the model did not move, and `window`'s copy of it carries `result`.
    pub(crate) fn acted(&self, window: &str, result: ActResult) {
        let now = self.time.monotonic();
        let mut state = self.state();
        state.acts.push((window.to_owned(), result));
        state.told += 1;
        state.changed_at.get_or_insert(now);
        self.shared.moved.notify_all();
    }

    /// Whether a measure pass runs: one event a second while it does (R-306). Phase 2's D2 sets
    /// it.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "phase 2's D2 sets it; until then its tests do")
    )]
    pub(crate) fn measuring(&self, on: bool) {
        self.state().measuring = on;
    }

    /// **`read`'s answer, and the generation of the last event sent before it** (R-304): read
    /// while no event is being assembled or sent, so every event numbered after the answer's
    /// generation is assembled after the answer was read. A window patching from the answer
    /// misses no event; the next may carry a change the answer already holds, which applies
    /// again by its key to the same row.
    pub(crate) fn answering<T>(&self, read: impl FnOnce() -> T) -> (u64, T) {
        let _sending = lock(&self.shared.sending);
        (self.generation(), read())
    }

    /// The generation of the last event sent; 0 before the first.
    pub(crate) fn generation(&self) -> u64 {
        self.shared.generation.load(Ordering::SeqCst)
    }

    /// Tells the thread to stop, without waiting for it.
    pub(crate) fn stop(&self) {
        self.state().stopped = true;
        self.shared.moved.notify_all();
        self.time.wake();
    }

    /// How many times it has been told that something may have changed, so far.
    #[cfg(test)]
    pub(crate) fn told(&self) -> usize {
        self.state().told
    }

    /// Waits until it has been told `n` times that something may have changed.
    #[cfg(test)]
    pub(crate) fn until_told(&self, n: usize) {
        let guard = self.state();
        let _told = self
            .shared
            .moved
            .wait_while(guard, |state| state.told < n)
            .unwrap_or_else(PoisonError::into_inner);
    }

    /// Waits until an act's result waits for the next event.
    #[cfg(test)]
    pub(crate) fn until_acted(&self) {
        let guard = self.state();
        let _acted = self
            .shared
            .moved
            .wait_while(guard, |state| state.acts.is_empty())
            .unwrap_or_else(PoisonError::into_inner);
    }

    /// Waits until the thread has done all it can at `now` on its clock: it waits for a change,
    /// or waits out a window that ends after `now`.
    #[cfg(test)]
    pub(crate) fn until_caught_up(&self, now: u64) {
        let guard = self.state();
        let _caught_up = self
            .shared
            .moved
            .wait_while(guard, |state| {
                let waiting = state.idle && state.changed_at.is_none();
                let windowed = state.waiting_until.is_some_and(|until| until > now);
                !state.stopped && !waiting && !windowed
            })
            .unwrap_or_else(PoisonError::into_inner);
    }

    /// Waits until every change told has been sent or found to be nothing.
    #[cfg(test)]
    pub(crate) fn until_idle(&self) {
        let guard = self.state();
        let _idle = self
            .shared
            .moved
            .wait_while(guard, |state| {
                !state.stopped && !(state.idle && state.changed_at.is_none())
            })
            .unwrap_or_else(PoisonError::into_inner);
    }
}

impl Drop for Emitter {
    fn drop(&mut self) {
        self.stop();
        if let Some(thread) = self.thread.take()
            && thread.thread().id() != std::thread::current().id()
        {
            let _ = thread.join();
        }
        // An act told as it stopped has no event to go in: said in the log by its id alone,
        // never dropped unseen (R-303).
        for (window, result) in std::mem::take(&mut self.state().acts) {
            tracing::warn!(
                window = window.as_str(),
                act = result.id.as_str(),
                "an act's result was told as the Repos view's events stopped"
            );
        }
    }
}

fn lock<T>(held: &Mutex<T>) -> MutexGuard<'_, T> {
    held.lock().unwrap_or_else(PoisonError::into_inner)
}

/// **The thread**: waits for a change, lets the window pass, and sends what moved.
fn emitting(
    plane: &PlaneId,
    time: &dyn Time,
    limits: &Limits,
    reads: &Reads,
    sends: &Sends,
    counts: &Carried,
    shared: &Shared,
) {
    let stopped = || lock(&shared.state).stopped;
    let mut last: Option<ReposModel> = None;
    // When the last event went, on the clock: no window opens before it (R-306).
    let mut sent_at: Option<u64> = None;
    loop {
        // Until something may have changed: a stop, or a change told. No clock is read here.
        let (since, measuring) = {
            let mut state = lock(&shared.state);
            state.idle = true;
            shared.moved.notify_all();
            state = shared
                .moved
                .wait_while(state, |state| !state.stopped && state.changed_at.is_none())
                .unwrap_or_else(PoisonError::into_inner);
            state.idle = false;
            if state.stopped {
                return;
            }
            (state.changed_at.unwrap_or_default(), state.measuring)
        };
        // One event per window: the first change since the last event opens it, and none
        // before that event went, so a change told while it was sent waits a window (R-306).
        let since = sent_at.map_or(since, |sent| since.max(sent));
        let window = if measuring {
            limits.coalesce_measuring
        } else {
            limits.coalesce
        };
        let until = since.saturating_add(u64::try_from(window.as_millis()).unwrap_or(u64::MAX));
        {
            let mut state = lock(&shared.state);
            state.waiting_until = Some(until);
            shared.moved.notify_all();
        }
        let came = time.wait_until_or(until, &stopped);
        let acts = {
            let mut state = lock(&shared.state);
            state.waiting_until = None;
            if !came || state.stopped {
                return;
            }
            // Taken before the model is read: a change told while it is is the next window's.
            state.changed_at = None;
            std::mem::take(&mut state.acts)
        };
        counts.enter(|| {
            let _sending = lock(&shared.sending);
            let now = reads();
            // An act's result goes out though nothing moved (R-303).
            let moved =
                changes(last.as_ref(), &now).or_else(|| (!acts.is_empty()).then(|| unmoved(&now)));
            if let Some(moved) = moved {
                let generation = shared.generation.fetch_add(1, Ordering::SeqCst) + 1;
                sends(
                    plane,
                    &moved.numbered(plane.as_str().to_owned(), generation),
                    &acts,
                );
                last = Some(now);
                sent_at = Some(time.monotonic());
            }
        });
    }
}

#[cfg(test)]
mod tests;
