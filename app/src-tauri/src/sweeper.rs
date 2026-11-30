// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The app's sweepers** (V2.3, design §3.2): one per held project, on `planes::Held` beside
//! its auto-save, started where [`crate::planes::Planes::telling_sweeper`] was told to. The thread
//! is the core's ([`purlis_core::sweep::sweeper`]); this module gives it the project's app state,
//! the shared clock and the window's side of who is open.
//!
//! - **Nothing runs on the opening thread** (R-072, ADR 0086 row A1): the app state is made, git's
//!   isolation read and every folder read on the sweeper's own thread.
//! - **It carries no command's scope** (R-627, D25.3): the app hands it none; a test hands it its
//!   own through [`counted`], and never through the opening thread's `carried()`.
//!
//! No file here sleeps or reads the real clock but through the shared one (R-606).

use std::sync::{Arc, Weak};

use purlis_core::dispatchplace::OpenChats;
use purlis_core::forge::budget::Time;
use purlis_core::sweep::sweeper::{Built, Real, Steps, Sweeper, WhoIsOpen};

use crate::planes::Held;

/// How a held project is given its sweeper: `None` where its thread could not start.
pub(crate) type Starts = Arc<dyn Fn(&Arc<Held>) -> Option<Sweeper> + Send + Sync>;

/// A test's wrapping of the real steps: what it hands the sweeper in their place.
#[cfg(test)]
pub(crate) type Wraps = Arc<dyn Fn(Box<dyn Steps>) -> Box<dyn Steps> + Send + Sync>;

/// **The app's**: every project's sweeper on the one system clock this makes, reading who is
/// open from the window.
pub(crate) fn every_held_project() -> Starts {
    starting(
        Arc::new(purlis_core::forge::budget::SystemClock::new()),
        None,
        None,
        None,
        None,
    )
}

/// **A test's**: on `time`, counting its work in `counts`, with its app state in `state`, and
/// reading who is open from `open` where one is given, else from the window.
#[cfg(test)]
pub(crate) fn counted(
    time: Arc<dyn Time>,
    counts: purlis_core::forklock::counting::Carried,
    state: std::path::PathBuf,
    open: Option<Arc<dyn WhoIsOpen>>,
) -> Starts {
    starting(time, Some(counts), open, Some(state), None)
}

/// **[`counted`], its real steps wrapped by `wrap`**: a test that holds a run part way, as a
/// git that never answers would.
#[cfg(test)]
pub(crate) fn counted_wrapping(
    time: Arc<dyn Time>,
    counts: purlis_core::forklock::counting::Carried,
    state: std::path::PathBuf,
    open: Option<Arc<dyn WhoIsOpen>>,
    wrap: Wraps,
) -> Starts {
    starting(time, Some(counts), open, Some(state), Some(wrap))
}

#[cfg(test)]
type Wrap = Option<Wraps>;
#[cfg(not(test))]
type Wrap = Option<std::convert::Infallible>;

fn starting(
    time: Arc<dyn Time>,
    counts: Option<purlis_core::forklock::counting::Carried>,
    open: Option<Arc<dyn WhoIsOpen>>,
    state: Option<std::path::PathBuf>,
    wrap: Wrap,
) -> Starts {
    Arc::new(move |held: &Arc<Held>| {
        let open = open
            .clone()
            .unwrap_or_else(|| Arc::new(Window(Arc::downgrade(held))) as Arc<dyn WhoIsOpen>);
        let root = held.root().to_path_buf();
        let plane = root.clone();
        let state = state.clone();
        let wrap = wrap.clone();
        let built = Built {
            plane: root.clone(),
            state: Box::new(move || {
                state
                    .clone()
                    .map_or_else(|| purlis_core::appstate::made(&root), Ok)
            }),
            time: Arc::clone(&time),
            steps: Box::new(move |state| {
                let real: Box<dyn Steps> = Box::new(Real {
                    plane: plane.clone(),
                    open: Arc::clone(&open),
                    isolation: crate::gitbroker::isolation(),
                    state,
                });
                #[cfg(test)]
                let real = match &wrap {
                    Some(wrap) => wrap(real),
                    None => real,
                };
                #[cfg(not(test))]
                let _ = &wrap;
                real
            }),
            limits: purlis_core::sweep::Limits::default(),
        };
        // Only a test hands it a scope; the app's counts in none.
        #[cfg(test)]
        let started = match counts.clone() {
            Some(counts) => Sweeper::start_counted(built, counts),
            None => Sweeper::start(built),
        };
        #[cfg(not(test))]
        let started = {
            let _ = &counts;
            Sweeper::start(built)
        };
        started
            .map_err(|why| {
                tracing::warn!("purlis: a project's sweeper did not start ({why}); nothing is read")
            })
            .ok()
    })
}

/// **Who is open, as the window knows it** (R-069's window side): the chats it holds, read as a
/// tidy reads them ([`crate::dispatches::tidy_open_chats`]). Until the project's chats are back,
/// and once the project is gone, it does not know: every folder is kept.
pub(crate) struct Window(pub(crate) Weak<Held>);

/// Who is open, not known.
pub(crate) fn not_known() -> OpenChats {
    purlis_core::sweep::sweeper::not_known()
}

impl WhoIsOpen for Window {
    fn open_chats(&self) -> OpenChats {
        match self.0.upgrade() {
            Some(held) if held.chats_are_back() => crate::dispatches::tidy_open_chats(&held),
            _ => not_known(),
        }
    }
}

#[cfg(test)]
mod tests;
