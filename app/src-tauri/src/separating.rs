// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The thread a project's older repos are separated on** (#11235): the app's side of
//! [`purlis_core::separate`], which says which repos and how.
//!
//! One thread for each open project, apart from its sweeper: a copy of a large repo takes minutes,
//! and the sweeper's thread also removes what the person asks it to. It starts a while after the
//! project opened, looks again while a repo waits for room or for a chat, and ends once none does.

use std::cell::Cell;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Weak};
use std::time::Duration;

use purlis_core::measure::volume::ThisMachine;
use purlis_core::separate::{self, Rest, With};
use purlis_core::sweep::Limits;

use crate::planes::Held;

/// From the project's open to the first look: opening reads the disk enough.
const FIRST_LOOK: Duration = Duration::from_secs(2 * 60);

/// From the first look to the second, while a repo waits. Each later wait is twice as long, as a
/// copy that could not be put in place is made again.
const NEXT_LOOK: Duration = Duration::from_secs(10 * 60);

/// The longest wait between two looks.
const LATEST_LOOK: Duration = Duration::from_secs(2 * 60 * 60);

/// Between two askings whether a repo is still in use.
const ASK_AGAIN: Duration = Duration::from_secs(2);

/// The wait before each look.
fn waits() -> impl Iterator<Item = Duration> {
    let later = std::iter::successors(Some(NEXT_LOOK), |wait| Some((*wait * 2).min(LATEST_LOOK)));
    std::iter::once(FIRST_LOOK).chain(later)
}

/// How often a look asks again in all, before it leaves what is in use to the next one.
const ASKS: u32 = 150;

/// **The thread.** Dropping it stops it within one step of a copy, and waits for nothing: a repo is
/// whole wherever it stops.
pub(crate) struct Separating {
    stop: Arc<AtomicBool>,
    /// Gone with this, which wakes the thread.
    _awake: Sender<()>,
}

impl Drop for Separating {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

/// Starts it for `held`, with what it keeps in the app state `state` makes.
pub(crate) fn start(
    held: &Arc<Held>,
    state: impl Fn() -> Result<PathBuf, String> + Send + 'static,
) -> Option<Separating> {
    let (awake, woken) = mpsc::channel();
    let stop = Arc::new(AtomicBool::new(false));
    let (held, stopped) = (Arc::downgrade(held), Arc::clone(&stop));
    std::thread::Builder::new()
        .name("separating".to_owned())
        .spawn(move || run(&held, &state, &stopped, &woken))
        .inspect_err(|why| tracing::warn!("purlis: no repo is separated: no thread ({why})"))
        .ok()?;
    Some(Separating {
        stop,
        _awake: awake,
    })
}

fn run(
    held: &Weak<Held>,
    state: &dyn Fn() -> Result<PathBuf, String>,
    stop: &AtomicBool,
    woken: &Receiver<()>,
) {
    let waited = |long| matches!(woken.recv_timeout(long), Err(RecvTimeoutError::Timeout));
    for wait in waits() {
        if !waited(wait) || look(held, state, stop, &waited) == Rest::Nothing {
            return;
        }
    }
}

/// One look at the project's repos. Until its chats are back, who works in them is not known.
fn look(
    held: &Weak<Held>,
    state: &dyn Fn() -> Result<PathBuf, String>,
    stop: &AtomicBool,
    waited: &dyn Fn(Duration) -> bool,
) -> Rest {
    let Some(root) = held.upgrade().map(|held| held.root().to_path_buf()) else {
        return Rest::Nothing;
    };
    let state = match state() {
        Ok(state) => state,
        Err(why) => {
            tracing::warn!("purlis: no repo is separated: {why}");
            return Rest::Nothing;
        }
    };
    let asks = Cell::new(ASKS);
    separate::look(&With {
        plane: &root,
        state: &state,
        volume: &ThisMachine,
        limits: &Limits::default(),
        working: &|ws| {
            held.upgrade()
                .is_none_or(|held| !held.chats_are_back() || !held.mid_turn_in(ws).is_empty())
        },
        pause: &|| {
            let left = asks.get();
            asks.set(left.saturating_sub(1));
            left > 0 && waited(ASK_AGAIN)
        },
        stopped: &|| stop.load(Ordering::SeqCst) || held.strong_count() == 0,
        said: &|line| {
            if let Some(held) = held.upgrade()
                && let Err(why) = held.hooks().record_separated(held.root(), line)
            {
                tracing::warn!("purlis: a repo's separation is not in the event log: {why}");
            }
        },
    })
}

#[cfg(test)]
mod tests;
