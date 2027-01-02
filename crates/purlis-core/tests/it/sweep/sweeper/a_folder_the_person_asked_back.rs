// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Restore folder and New folder are carried out on the sweeper's thread** (R2.2, #8153): in
//! the order they were asked for, each told once, and the folder read next; and in a window
//! that does not hold `sweeper.lock`, refused with why and with nothing run. What each does to
//! the disk is `sweep::restore`'s, tested there.

use std::sync::{Arc, mpsc};

use purlis_core::forge::budget::VirtualClock;
use purlis_core::sweep::restore::{RestoreStop, Restored};
use purlis_core::sweep::sweeper::{BringBack, BroughtBack, Limiter, Steps, Tell};
use purlis_core::sweep::{Folder, Heard, Pending, Swept};

use super::{Asked, holder, recording, started};

/// Steps that bring back every folder they are asked for, and keep the asks.
struct BringsBack(Asked);

impl Steps for BringsBack {
    fn recover(&self, _: &Limiter) {}

    fn sweep(
        &self,
        pending: &Pending,
        _: &Limiter,
        _: &(dyn Fn() -> bool + Sync),
        _: &(dyn Fn(Heard) + Sync),
    ) -> Swept {
        self.0
            .lock()
            .unwrap()
            .push(format!("sweep {:?} {:?}", pending.trigger, pending.scope));
        Swept::default()
    }

    fn measure(&self, _: &Pending, _: &Swept, _: &Limiter) {}

    fn bring_back(&self, what: &BringBack) -> BroughtBack {
        self.0.lock().unwrap().push(format!("{what:?}"));
        Ok(Restored {
            folder: folder(),
            row_id: "row".to_owned(),
            name: "gone".to_owned(),
            tip_moved: false,
            large_files: false,
        })
    }
}

fn folder() -> Folder {
    Folder {
        ws: "alpha".to_owned(),
        repo: "api".to_owned(),
        piece: "gone".to_owned(),
    }
}

/// Where a tell says what an ask came to.
fn told() -> (Tell, mpsc::Receiver<BroughtBack>) {
    let (to, from) = mpsc::channel();
    (
        Box::new(move |came_to| {
            let _ = to.send(came_to);
        }),
        from,
    )
}

const REMOVAL: &str = "01JDQ8Z2X5M3N4P6Q7R8S9T0VW";

#[test]
fn what_the_person_asked_back_is_brought_back_in_order_and_read_next() {
    let plane = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let clock = Arc::new(VirtualClock::new(1_764_000_000_000, 0));
    let asked = Asked::default();
    let mut built = recording(plane.path(), state.path(), &clock, &asked);
    let steps = Arc::clone(&asked);
    built.steps = Box::new(move |_| Box::new(BringsBack(Arc::clone(&steps))));
    let sweeper = started(built, &clock, 1);
    asked.lock().unwrap().clear();

    let (tell, restored) = told();
    sweeper.folder_restore("alpha", REMOVAL, tell);
    assert_eq!(restored.recv().unwrap().unwrap().folder, folder());
    clock.until_waiting(2);
    let (tell, recut) = told();
    sweeper.folder_recut("alpha", "api", "gone", tell);
    assert_eq!(recut.recv().unwrap().unwrap().folder, folder());
    clock.until_waiting(3);
    drop(sweeper);

    let asked = asked.lock().unwrap();
    let brought: Vec<&str> = asked
        .iter()
        .map(String::as_str)
        .filter(|a| !a.starts_with("sweep"))
        .collect();
    assert_eq!(
        brought,
        [
            "Restore { ws: \"alpha\", removed_id: \"01JDQ8Z2X5M3N4P6Q7R8S9T0VW\" }",
            "Recut { ws: \"alpha\", repo: \"api\", branch: \"gone\" }",
        ]
    );
    assert!(
        asked.iter().any(|a| *a
            == format!(
                "sweep You {:?}",
                purlis_core::sweep::Scope::Folders(vec![folder()])
            )),
        "the folder is read: {asked:?}"
    );
}

#[test]
fn a_window_that_does_not_sweep_brings_nothing_back() {
    purlis_core::unsteered!();
    let plane = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let other = holder(state.path());
    let clock = Arc::new(VirtualClock::new(1_764_000_000_000, 0));
    let asked = Asked::default();
    let mut built = recording(plane.path(), state.path(), &clock, &asked);
    let steps = Arc::clone(&asked);
    built.steps = Box::new(move |_| Box::new(BringsBack(Arc::clone(&steps))));
    let second = started(built, &clock, 1);

    let (tell, refused) = told();
    second.folder_restore("alpha", REMOVAL, tell);
    assert_eq!(refused.recv().unwrap(), Err(RestoreStop::AnotherWindow));
    let (tell, refused) = told();
    second.folder_recut("alpha", "api", "gone", tell);
    assert_eq!(refused.recv().unwrap(), Err(RestoreStop::AnotherWindow));
    assert!(asked.lock().unwrap().is_empty(), "nothing ran");
    drop(second);
    other.exits();
}
