// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A view open as the sweeper starts asks the StateCache only after the open sweep has read**
//! (M5, R-078, R-281): the kept rows are drawn at once and the open sweep reads behind them, so
//! no round of the cache, which may wait on each folder, runs ahead of it, nor asks of a kept
//! listing git may no longer give.

use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};

use purlis_core::forge::budget::VirtualClock;
use purlis_core::sweep::kept::Readings;
use purlis_core::sweep::sweeper::{Status, Sweeper};
use purlis_core::sweep::{Folder, ListedFolder};

use super::{Asked, recording};

/// A StateCache that answers every folder 0, and says each round into `asked` beside the steps.
struct Rounds(Asked);

impl Status for Rounds {
    fn round(&self, folders: &[PathBuf], _: &dyn Fn() -> bool) -> Vec<Option<u32>> {
        self.0
            .lock()
            .unwrap()
            .push(format!("round {}", folders.len()));
        vec![Some(0); folders.len()]
    }

    fn watched(&self) -> bool {
        true
    }
}

#[test]
fn a_view_open_as_it_starts_asks_only_after_the_open_sweep_has_read() {
    purlis_core::unsteered!();
    let plane = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(plane.path().join("workspaces/alpha")).unwrap();
    // The last launch kept a listing of one folder.
    let mut kept = Readings::default();
    kept.listed(
        "alpha",
        jiff::Timestamp::from_second(1_764_000_000).unwrap(),
        vec!["api".to_owned()],
        vec![ListedFolder {
            borrows_objects: false,
            folder: Folder {
                ws: "alpha".to_owned(),
                repo: "api".to_owned(),
                piece: "fix".to_owned(),
            },
            branch: Some("fix".to_owned()),
            path: plane.path().join("workspaces/alpha/.worktrees/api/fix"),
            gone: false,
            last_commit: None,
        }],
    );
    kept.save(data.path(), plane.path()).unwrap();

    let clock = Arc::new(VirtualClock::new(1_764_000_000_000, 0));
    let asked = Asked::default();
    let mut built = recording(plane.path(), state.path(), &clock, &asked);
    built.data = Some(data.path().to_owned());
    built.status = Some(Arc::new(Rounds(Arc::clone(&asked))));
    // Its thread is held as it makes its state, until the view is open.
    let (go, held) = mpsc::channel::<()>();
    let held = Mutex::new(held);
    let made = state.path().to_owned();
    built.state = Box::new(move || {
        let _ = held.lock().unwrap().recv();
        Ok(made.clone())
    });
    let sweeper = Sweeper::start(built).expect("the sweeper starts");
    sweeper.repos_view(true);
    go.send(()).unwrap();
    clock.until_waiting(1);

    let asked = asked.lock().unwrap().clone();
    let first_round = asked.iter().position(|one| one.starts_with("round"));
    let first_sweep = asked.iter().position(|one| one.starts_with("sweep"));
    assert!(first_sweep.is_some(), "the open sweep ran: {asked:?}");
    assert!(
        first_round.is_none_or(|round| round > first_sweep.unwrap()),
        "no round before the open sweep: {asked:?}"
    );
    drop(sweeper);
}
