// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The app's sweepers** (V2.3, design §3.2): one per held project, on `planes::Held` beside
//! its auto-save, started where [`crate::planes::Planes::telling_sweeper`] was told to. The thread
//! is the core's ([`purlis_core::sweep::sweeper`]); this module gives it the project's app state,
//! the shared clock and who is open: the session host's side where the project's chats run in a
//! host ([`HostSide`], H1.1), else the window's ([`Window`]).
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
use purlis_core::sweep::sweeper::{AskTheHost, Built, Real, Steps, Sweeper, WhoIsOpen};

use crate::planes::Held;

/// How a held project is given its sweeper: `None` where its thread could not start.
pub(crate) type Starts = Arc<dyn Fn(&Arc<Held>) -> Option<Sweeper> + Send + Sync>;

/// A test's wrapping of the real steps: what it hands the sweeper in their place. The app
/// wraps nothing.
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

fn starting(
    time: Arc<dyn Time>,
    counts: Option<purlis_core::forklock::counting::Carried>,
    open: Option<Arc<dyn WhoIsOpen>>,
    state: Option<std::path::PathBuf>,
    wrap: Option<Wraps>,
) -> Starts {
    Arc::new(move |held: &Arc<Held>| {
        let open = open.clone().unwrap_or_else(|| who_is_open(held, &time));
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
                match &wrap {
                    Some(wrap) => wrap(real),
                    None => real,
                }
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

/// **Who is open in `held`, as the sweeper reads it** (R-069): from the session host where the
/// project's chats run in one (H1.1), so it is known without waiting for the window's chats to
/// come back (D28.9); else from the window.
fn who_is_open(held: &Arc<Held>, time: &Arc<dyn Time>) -> Arc<dyn WhoIsOpen> {
    let sessions = held.chats().sessions_kept();
    if sessions
        .upgrade()
        .is_some_and(|sessions| sessions.answers_who_is_open())
    {
        Arc::new(HostSide {
            sessions,
            ask: AskTheHost::new(
                Arc::clone(time),
                purlis_core::sweep::Limits::default().host_answer_within,
            ),
        })
    } else {
        Arc::new(Window(Arc::downgrade(held)))
    }
}

/// **Who is open, as the session host says it** (H1.1, R-630, R-069's session-host side): asked
/// on the sweeper's thread, under no lock of the project's, and waited for at most
/// `Limits.host_answer_within` on the shared clock ([`AskTheHost`]). Until the host answers,
/// over a lost link, past that bound and from a host too old to know the call, it does not know,
/// and says why ([`purlis_core::dispatchplace::HostUnknown`]): every folder is kept. Once the
/// project is gone, it does not know either.
pub(crate) struct HostSide {
    sessions: Weak<dyn crate::host::SessionHost>,
    ask: AskTheHost,
}

impl HostSide {
    /// The host side over `sessions`, waiting on `time` at most `within` for each answer.
    #[cfg(test)]
    pub(crate) fn over(
        sessions: Arc<dyn crate::host::SessionHost>,
        time: Arc<dyn Time>,
        within: std::time::Duration,
    ) -> HostSide {
        HostSide {
            sessions: Arc::downgrade(&sessions),
            ask: AskTheHost::new(time, within),
        }
    }
}

impl WhoIsOpen for HostSide {
    fn open_chats(&self) -> OpenChats {
        let Some(sessions) = self.sessions.upgrade() else {
            return not_known();
        };
        self.ask.open_chats(|said| sessions.ask_who_is_open(said))
    }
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
