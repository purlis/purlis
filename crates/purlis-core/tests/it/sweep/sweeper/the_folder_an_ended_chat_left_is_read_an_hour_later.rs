// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The folder an ended chat left is read once its hour is over** (D-DISK-4, #10749): one due a
//! folder, on the sweeper's own thread and clock, whether a window is shown or not. The run reads
//! that folder alone and asks no forge, and there is none while no ended chat left anything.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use purlis_core::forge::budget::VirtualClock;
use purlis_core::forklock::counting;
use purlis_core::measure::disks::Pressed;
use purlis_core::reposmodel::Pressure;
use purlis_core::sweep::sweeper::{Again, Leaving, Limiter, Steps, Sweeper};
use purlis_core::sweep::{
    Folder, Freshness, Heard, Limits, Pending, Scope, Swept, Timestamp, Trigger,
};

use super::{Asked, recording};

const MINUTE: u64 = 60_000;

fn folder(ws: &str, piece: &str) -> Folder {
    Folder {
        ws: ws.to_owned(),
        repo: "api".to_owned(),
        piece: piece.to_owned(),
    }
}

type Runs = Arc<Mutex<Vec<(Trigger, Scope, Freshness)>>>;

/// Steps that note each clearing asked, and answer what is worth reading again, in turn.
struct Noting {
    runs: Runs,
    again: Mutex<Vec<Vec<(Folder, Again)>>>,
}

impl Steps for Noting {
    fn sweep(
        &self,
        _: &Pending,
        _: &Limiter,
        _: &(dyn Fn() -> bool + Sync),
        _: &(dyn Fn(Heard) + Sync),
    ) -> Swept {
        Swept::default()
    }

    fn clear(
        &self,
        pending: &Pending,
        _: &Swept,
        _: bool,
        _: &(dyn Fn() -> bool + Sync),
    ) -> Vec<(Folder, Again)> {
        let run = (pending.trigger, pending.scope.clone(), pending.forge);
        self.runs.lock().unwrap().push(run);
        self.again.lock().unwrap().pop().unwrap_or_default()
    }
}

#[test]
fn the_folder_an_ended_chat_left_is_read_an_hour_later() {
    purlis_core::unsteered!();
    let plane = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let clock = Arc::new(VirtualClock::new(1_764_000_000_000, 0));
    let runs = Runs::default();
    let one = folder("alpha", "one");
    // The open sweep finds nothing; the first read of the folder, that it was used since.
    let again = vec![
        vec![(one.clone(), Again::In(Duration::from_secs(10 * 60)))],
        vec![],
    ];
    let mut built = recording(plane.path(), state.path(), &clock, &Asked::default());
    let noted = Arc::clone(&runs);
    built.steps = Box::new(move |_| {
        Box::new(Noting {
            runs: Arc::clone(&noted),
            again: Mutex::new(again.clone()),
        })
    });
    let counts = counting::counted(counting::carried).0;
    let sweeper = Sweeper::start_counted(built, counts.clone()).expect("it starts");
    clock.until_waiting(1);
    clock.advance(30 * MINUTE);
    clock.until_waiting(2);
    clock.advance(10 * MINUTE);

    // Forty minutes in, a chat ends: its folder is due at a hundred, and only the half-hour timer,
    // which is there without it, comes before.
    sweeper.chat_ended(Some(one.clone()));
    clock.until_waiting(3);
    assert_eq!(clock.waiting_for(), [60 * MINUTE]);
    clock.advance(20 * MINUTE);
    clock.until_waiting(4);
    clock.advance(30 * MINUTE);
    clock.until_waiting(5);
    assert_eq!(clock.waiting_for(), [100 * MINUTE]);
    assert_eq!(runs.lock().unwrap().len(), 1, "the open sweep alone ran");

    let before = counts.snapshot();
    clock.advance(10 * MINUTE);
    clock.until_waiting(6);
    assert_eq!(counts.snapshot().since(&before).wakeups, 1, "one wakeup");
    let alone = (
        Trigger::ChatClosed,
        Scope::Folders(vec![one.clone()]),
        Freshness::CacheOnly,
    );
    assert_eq!(runs.lock().unwrap()[1..], *std::slice::from_ref(&alone));
    // Used since: it is read again once that hour is over.
    assert_eq!(clock.waiting_for(), [110 * MINUTE]);
    clock.advance(10 * MINUTE);
    clock.until_waiting(7);
    assert_eq!(runs.lock().unwrap()[1..], [alone.clone(), alone]);
    // Nothing is left there: the timer alone is due.
    assert_eq!(clock.waiting_for(), [120 * MINUTE]);
    drop(sweeper);
}

/// The rule itself.
#[test]
fn a_folder_is_due_an_hour_after_its_chat_ended_and_at_once_on_a_disk_at_its_floor() {
    purlis_core::unsteered!();
    let limits = Limits::default();
    let clock = VirtualClock::new(1_764_000_000_000, 0);
    let read = || Timestamp::read(&clock);
    let zero = read();
    let disk = |pressure| {
        vec![Pressed {
            device: 1,
            pressure,
            workspaces: BTreeSet::from(["alpha".to_owned()]),
        }]
    };
    let one = folder("alpha", "one");
    let mut leaving = Leaving::default();
    assert_eq!(
        leaving.next(zero),
        None,
        "nothing is due with no ended chat"
    );

    let low = disk(Pressure::On { threshold: 100e9 });
    leaving.told(Some(one.clone()), &low, &limits, zero);
    clock.advance(59 * MINUTE);
    assert!(leaving.due(zero, read()).is_empty(), "59 minutes");
    clock.advance(MINUTE);
    let hour = read();
    assert_eq!(leaving.next(zero), Some(hour));
    assert_eq!(leaving.due(zero, hour), std::slice::from_ref(&one));

    // On a disk at its floor it is due at once, and a folder on another disk is not.
    let floor = disk(Pressure::Floor);
    let far = folder("beta", "far");
    let mut leaving = Leaving::default();
    leaving.told(Some(one.clone()), &floor, &limits, hour);
    leaving.told(Some(far.clone()), &floor, &limits, hour);
    assert_eq!(leaving.due(zero, hour), std::slice::from_ref(&one));
    // Never before the clocks are known.
    clock.advance(30 * MINUTE);
    let later = read();
    assert!(leaving.due(later, hour).is_empty());
    assert_eq!(leaving.next(later), Some(later));

    // A run of another folder says nothing of it, and one of its workspace takes it.
    leaving.ran(&Scope::Folders(vec![far]), Vec::new(), later);
    assert_eq!(leaving.due(zero, later), [one]);
    let alpha = Scope::Every {
        ws: vec!["alpha".to_owned()],
    };
    leaving.ran(&alpha, Vec::new(), later);
    assert_eq!(leaving.next(zero), None);
}

/// One that another chat or a task keeps is due no time of its own: it waits for a chat to end,
/// wherever that one stood.
#[test]
fn a_folder_another_chat_keeps_is_read_an_hour_after_the_next_chat_ends() {
    purlis_core::unsteered!();
    let limits = Limits::default();
    let clock = VirtualClock::new(1_764_000_000_000, 0);
    let zero = Timestamp::read(&clock);
    let one = folder("alpha", "one");
    let alone = Scope::Folders(vec![one.clone()]);
    let mut leaving = Leaving::default();
    let kept = vec![(one.clone(), Again::OnceAChatEnds)];
    leaving.ran(&alone, kept.clone(), zero);
    assert_eq!(leaving.next(zero), None, "nothing wakes for it");

    clock.advance(300 * MINUTE);
    let ends = Timestamp::read(&clock);
    leaving.told(None, &[], &limits, ends);
    clock.advance(60 * MINUTE);
    assert_eq!(leaving.next(zero), Some(Timestamp::read(&clock)));
    assert_eq!(leaving.due(zero, Timestamp::read(&clock)), [one]);

    // A later run that finds nothing left to clear ends the wait.
    leaving.ran(&alone, kept, ends);
    leaving.ran(&alone, Vec::new(), ends);
    leaving.told(None, &[], &limits, ends);
    assert_eq!(leaving.next(zero), None);
}
