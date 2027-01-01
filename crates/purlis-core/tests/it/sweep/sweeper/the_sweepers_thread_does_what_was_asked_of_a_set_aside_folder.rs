// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Put it back and Delete it… run on the sweeper's thread, over its real steps** (M4, #8170;
//! R-122, R-125, D24.10): each is handed over and told what it came to. The thread has walked the
//! folder by the time it waits: at its open, and again once a deleting child has set one aside. In
//! a window that does not sweep both are refused, and nothing is touched.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use purlis_core::dispatchplace::OpenChats;
use purlis_core::forge::budget::VirtualClock;
use purlis_core::sweep::intent::StateRecords;
use purlis_core::sweep::setaside::Stop;
use purlis_core::sweep::sweeper::{Built, Real, Sweeper, TellAside, WhoIsOpen};
use purlis_core::sweep::{Limits, SetAsideWhy, StepKind};

use super::super::setaside::{Aside, aside_in, on_disk};
use super::{holder, started};

struct Nobody;

impl WhoIsOpen for Nobody {
    fn open_chats(&self) -> OpenChats {
        OpenChats::nobody()
    }
}

/// A sweeper of `at`'s project over the real steps, waiting after its open sweep.
fn sweeping(at: &Aside<StateRecords>) -> (Sweeper, Arc<VirtualClock>) {
    let clock = Arc::new(VirtualClock::new(1_764_000_000_000, 0));
    let (plane, state) = (at.bench.plane.clone(), at.bench.state.clone());
    let made = state.clone();
    let time = Arc::clone(&clock);
    let built = Built {
        plane: plane.clone(),
        state: Box::new(move || Ok(made.clone())),
        time: Arc::clone(&clock) as _,
        steps: Box::new(move |_| {
            Box::new(Real {
                plane: plane.clone(),
                open: Arc::new(Nobody),
                isolation: Default::default(),
                state: state.clone(),
                cache: Arc::new(purlis_core::finished::RequestCache::empty()),
                ask: Arc::new(|ws: &str, repo: &str, branch: &str| {
                    purlis_core::finished::Forges::unasked()(ws, repo, branch)
                }),
                measure: None,
                deleting: None,
                arrival_followed: Arc::new(AtomicBool::new(true)),
                time: Arc::clone(&time) as _,
                clearing: None,
            })
        }),
        limits: Limits::default(),
        listed: None,
        measure: None,
        data: None,
        status: None,
    };
    (started(built, &clock, 1), clock)
}

/// A teller, and where what it is told comes.
fn told() -> (TellAside, Receiver<Result<(), Stop>>) {
    let (to, from) = channel();
    (Box::new(move |came_to| to.send(came_to).unwrap()), from)
}

/// What came, within a bound no working thread reaches.
fn came(from: &Receiver<Result<(), Stop>>) -> Result<(), Stop> {
    from.recv_timeout(Duration::from_secs(60))
        .expect("the thread says what it came to")
}

#[test]
fn the_sweepers_thread_does_what_was_asked_of_a_set_aside_folder() {
    purlis_core::unsteered!();

    // Delete it…, from the walk the open made.
    let at = aside_in(SetAsideWhy::ChangedAfterRemoval, on_disk);
    let (sweeper, clock) = sweeping(&at);
    at.question().expect("walked as the project opened");
    // A deleting child sets it aside again: the app asks for every mark, and it is walked again.
    at.sets_aside(SetAsideWhy::ChangedAfterRemoval);
    assert_eq!(at.question(), Err(Stop::NotReadYet));
    sweeper.read_every_mark();
    clock.until_waiting(2);
    let asked = at.question().expect("walked again");
    let (tell, from) = told();
    sweeper.delete_the_aside(&at.f.ws, &at.mark.id.to_string(), &asked.seen, tell);
    assert_eq!(came(&from), Ok(()));
    assert!(!at.entry().exists());
    assert_eq!(at.kinds().last(), Some(&StepKind::Deleted));
    drop(sweeper);

    // Put it back.
    let at = aside_in(SetAsideWhy::ChangedAfterRemoval, on_disk);
    let (sweeper, _clock) = sweeping(&at);
    let (tell, from) = told();
    sweeper.put_aside_back(&at.f.ws, &at.mark.id.to_string(), tell);
    assert_eq!(came(&from), Ok(()));
    assert!(at.done.join("README.md").is_file());
    drop(sweeper);

    // In a second window.
    let at = aside_in(SetAsideWhy::ChangedAfterRemoval, on_disk);
    let other = holder(&at.bench.state);
    let seen = at.asked().seen;
    let (sweeper, _clock) = sweeping(&at);
    let (tell, from) = told();
    sweeper.put_aside_back(&at.f.ws, &at.mark.id.to_string(), tell);
    assert_eq!(came(&from), Err(Stop::AnotherWindow));
    let (tell, from) = told();
    sweeper.delete_the_aside(&at.f.ws, &at.mark.id.to_string(), &seen, tell);
    assert_eq!(came(&from), Err(Stop::AnotherWindow));
    assert!(at.entry().join("README.md").is_file());
    drop(sweeper);
    other.exits();
}
