// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-501's deletion-priority row and #9065's item 3, the queue's half** (A4.2b, #8160): a
//! queue recording in a project's app state writes why its children ran plain, where the
//! background class was refused, for `purlis doctor`; and clears it once a child runs in that
//! class again. A child that exits refused or unreadable is told apart from one that waits, so
//! the terminal does not say the app deletes what its child will refuse too.

use purlis_core::background::Platform;
use purlis_core::forge::budget::VirtualClock;
use purlis_core::sweep::child::{REFUSED, UNREADABLE};
use purlis_core::sweep::queue::{Later as _, Queue};
use purlis_core::sweep::small::{self, Priority, Small};
use purlis_core::sweep::{FullVolume, Limits};

use super::Spy;

fn queue<'a>(
    spy: &'a Spy,
    room: &'a FullVolume,
    clock: &'a VirtualClock,
    limits: &'a Limits,
    state: &std::path::Path,
) -> Queue<'a> {
    Queue::new(
        &std::env::current_exe().unwrap(),
        Platform::Linux,
        &|_| None,
        spy,
        room,
        clock,
        limits,
    )
    .recording_in(state)
}

#[test]
fn the_queue_records_why_it_ran_plain_and_which_children_refused() {
    purlis_core::unsteered!();
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path().canonicalize().unwrap().join("state");
    purlis_same_user::PrivateDirectory::open(&state).unwrap();
    let limits = Limits::default();
    let room = FullVolume::new();
    let clock = VirtualClock::new(1_764_000_000_000, 0);
    let priority = || -> Priority { small::read(&state, Small::DeletingPriority) };
    assert_eq!(priority(), Priority::default(), "nothing recorded yet");

    // The wrapper exits 70: the child runs plain, and why is recorded.
    let spy = Spy::scripted(&[(0, Some(70)), (0, Some(0))]);
    let q = queue(&spy, &room, &clock, &limits, &state);
    let mark = super::fresh();
    q.later(mark);
    assert_eq!(q.pass().done, [mark]);
    assert!(
        priority().plain.is_some_and(|why| why.contains("70")),
        "{:?}",
        priority()
    );

    // A later child runs in the background class: the fact is cleared.
    let spy = Spy::scripted(&[(0, Some(0))]);
    let q = queue(&spy, &room, &clock, &limits, &state);
    q.later(mark);
    assert_eq!(q.pass().done, [mark]);
    assert_eq!(
        priority(),
        Priority::default(),
        "cleared once it ran lowered"
    );

    // Children that refuse, or cannot read the record, are told apart from a wait.
    let (refused, unreadable, waits) = (super::fresh(), super::fresh(), super::fresh());
    let spy = Spy::scripted(&[
        (0, Some(i32::from(REFUSED))),
        (0, Some(i32::from(UNREADABLE))),
        (0, Some(i32::from(purlis_core::sweep::child::LATER))),
    ]);
    let q = queue(&spy, &room, &clock, &limits, &state);
    for mark in [refused, unreadable, waits] {
        q.later(mark);
    }
    let passed = q.pass();
    assert_eq!(passed.refused, [refused, unreadable], "{passed:?}");
    assert_eq!(passed.later, [waits], "{passed:?}");
    assert!(passed.done.is_empty(), "{passed:?}");
}
