// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-147: a panicked run's mark is settled at the next run, with no restart** (A4.2, #8160,
//! D24.1, D25.2): the person's Remove through the project's own trash places and records dies in
//! its rename, after the folder moved and before `moved`. The sweeper's real steps then run as
//! the sweeper's thread runs them, `recover` before the sweep with a `ProjectOpened` pending: the
//! folder is back at its place and the mark `released`, with no new app. Until the app says the
//! project's state has followed its arrival, `recover` reads no mark (the order `follow_arrival`,
//! `recover`, the open sweep). Every test here is named for the sweep, so the no-sleep lint reads
//! it (R-606).

use std::panic::AssertUnwindSafe;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use purlis_core::dispatchplace::OpenChats;
use purlis_core::forge::budget::VirtualClock;
use purlis_core::sweep::deleter::HeldWalk;
use purlis_core::sweep::intent::{MarkFile, StateRecords};
use purlis_core::sweep::sweeper::{Limiter, Real, Steps, WhoIsOpen};
use purlis_core::sweep::trash::Places;
use purlis_core::sweep::{
    Freshness, Limits, Pending, Scope, StepKind, TrashPath, Trigger, sweeper,
};

use super::super::manifest::{locked_by_purlis, plane_and_folder};
use super::super::trash_path::{Scripted, folder};
use super::super::{How, removal, swept_as};

struct Nobody;

impl WhoIsOpen for Nobody {
    fn open_chats(&self) -> OpenChats {
        OpenChats::nobody()
    }
}

/// Each mark's steps in `state`.
fn kinds(state: &Path) -> Vec<Vec<StepKind>> {
    StateRecords::at(state)
        .marks()
        .unwrap()
        .into_iter()
        .map(|(_, read)| match read {
            MarkFile::Lines(lines) => lines.iter().map(|l| l.step.kind()).collect(),
            MarkFile::Unreadable(_) => panic!("a mark that cannot be read"),
        })
        .collect()
}

#[test]
fn a_panicked_run_s_mark_is_settled_at_the_next_run() {
    purlis_core::unsteered!();
    let (f, done) = plane_and_folder("done");
    let now = "2026-11-29T09:00:00Z".parse().unwrap();
    let records = purlis_core::prune::records_for(&f.plane, false, false, now).unwrap();
    drop(records);
    let state = purlis_core::appstate::dir(&f.plane).expect("made");
    let plane = f.plane.canonicalize().unwrap();
    let project_state = purlis_core::names::state(&plane);
    std::fs::create_dir_all(&project_state).unwrap();

    // The run dies in its rename, the folder in the trash and no `moved` written.
    let rename = Scripted::default().after(|_| panic!("the process died here"));
    let clock = VirtualClock::new(1_764_000_000_000, 0);
    let deleter = HeldWalk::new();
    let path = TrashPath {
        places: Places {
            plane: &plane,
            state: &state,
            project_state: &project_state,
        },
        rename: &rename,
        deleter: &deleter,
        time: &clock,
        queue: None,
    };
    let records = StateRecords::at(&state)
        .with_project(&project_state)
        .with_plane(&plane);
    let died = std::panic::catch_unwind(AssertUnwindSafe(|| {
        swept_as(
            &f.plane,
            Scope::Folders(vec![folder(&f, "done")]),
            removal::you(),
            &records,
            &OpenChats::nobody,
            &How {
                trigger: Trigger::You,
                mounts: None,
                trash: Some(&path),
            },
        )
    }));
    assert!(died.is_err());
    assert!(!done.exists(), "in the trash");
    assert_eq!(kinds(&state), [[StepKind::Marked]]);

    let followed = Arc::new(AtomicBool::new(false));
    let real = Real {
        plane: f.plane.clone(),
        open: Arc::new(Nobody),
        isolation: Default::default(),
        state: state.clone(),
        cache: Arc::new(purlis_core::finished::RequestCache::empty()),
        ask: Arc::new(|ws: &str, repo: &str, branch: &str| {
            purlis_core::finished::Forges::unasked()(ws, repo, branch)
        }),
        measure: None,
        deleting: None,
        arrival_followed: Arc::clone(&followed),
        time: Arc::new(VirtualClock::new(1_764_000_000_000, 0)),
        #[cfg(unix)]
        clearing: None,
    };
    let limiter = Limiter::new(Limits::default().readers);
    let pending = Pending::new(
        sweeper::every_folder(&f.plane),
        Trigger::ProjectOpened,
        Freshness::CacheOnly,
    );
    let run = |real: &Real| {
        real.recover(&limiter);
        real.sweep(&pending, &limiter, &|| false, &|_| {})
    };

    // Before the app state has followed the project's arrival, no mark is read.
    run(&real);
    assert_eq!(kinds(&state), [[StepKind::Marked]], "recover waits");
    assert!(!done.exists());

    // The next run, with no restart: recovered first, then swept.
    followed.store(true, Ordering::SeqCst);
    let swept = run(&real);
    assert!(done.join("README.md").is_file(), "back at its place");
    assert_eq!(kinds(&state), [[StepKind::Marked, StepKind::Released]]);
    assert!(
        !locked_by_purlis(&f, "done"),
        "git's lock that names the mark is taken off"
    );
    assert!(swept.failed.is_empty(), "{swept:?}");
}

/// **The open sweep reads no mark before the arrival either** (R-147): a run that died after
/// `moved` left a mark whose row is a roll-forward's. The sweeper's run before the app state has
/// followed the project's arrival goes through no trash and rolls nothing forward; the first
/// run after it recovers and finishes the removal.
#[test]
fn the_open_sweep_rolls_nothing_forward_before_the_arrival() {
    use std::sync::atomic::AtomicUsize;

    use super::super::trash_path::a_crash_at_any_step_leaves_the_files_or_a_recoverable_mark::Crashing;

    purlis_core::unsteered!();
    let (f, done) = plane_and_folder("done");
    let now = "2026-11-29T09:00:00Z".parse().unwrap();
    drop(purlis_core::prune::records_for(&f.plane, false, false, now).unwrap());
    let state = purlis_core::appstate::dir(&f.plane).expect("made");
    let plane = f.plane.canonicalize().unwrap();
    let project_state = purlis_core::names::state(&plane);
    std::fs::create_dir_all(&project_state).unwrap();
    let records = StateRecords::at(&state)
        .with_project(&project_state)
        .with_plane(&plane);

    // The run dies just after its `moved` line.
    let rename = Scripted::default();
    let clock = VirtualClock::new(1_764_000_000_000, 0);
    let deleter = HeldWalk::new();
    let path = TrashPath {
        places: Places {
            plane: &plane,
            state: &state,
            project_state: &project_state,
        },
        rename: &rename,
        deleter: &deleter,
        time: &clock,
        queue: None,
    };
    let crashing = Crashing {
        inner: &records,
        after: 2,
        written: AtomicUsize::new(0),
    };
    let died = std::panic::catch_unwind(AssertUnwindSafe(|| {
        swept_as(
            &f.plane,
            Scope::Folders(vec![folder(&f, "done")]),
            removal::you(),
            &crashing,
            &OpenChats::nobody,
            &How {
                trigger: Trigger::You,
                mounts: None,
                trash: Some(&path),
            },
        )
    }));
    assert!(died.is_err());
    assert_eq!(kinds(&state), [[StepKind::Marked, StepKind::Moved]]);

    let followed = Arc::new(AtomicBool::new(false));
    let real = Real {
        plane: f.plane.clone(),
        open: Arc::new(Nobody),
        isolation: Default::default(),
        state: state.clone(),
        cache: Arc::new(purlis_core::finished::RequestCache::empty()),
        ask: Arc::new(|ws: &str, repo: &str, branch: &str| {
            purlis_core::finished::Forges::unasked()(ws, repo, branch)
        }),
        measure: None,
        deleting: None,
        arrival_followed: Arc::clone(&followed),
        time: Arc::new(VirtualClock::new(1_764_000_000_000, 0)),
        #[cfg(unix)]
        clearing: None,
    };
    let limiter = Limiter::new(Limits::default().readers);
    let pending = Pending::new(
        sweeper::every_folder(&f.plane),
        Trigger::ProjectOpened,
        Freshness::CacheOnly,
    );
    let run = |real: &Real| {
        real.recover(&limiter);
        real.sweep(&pending, &limiter, &|| false, &|_| {})
    };

    run(&real);
    assert_eq!(
        kinds(&state),
        [[StepKind::Marked, StepKind::Moved]],
        "nothing before the arrival"
    );

    followed.store(true, Ordering::SeqCst);
    run(&real);
    let after = kinds(&state);
    assert_eq!(after[0].last(), Some(&StepKind::Deleted), "{after:?}");
    assert!(!done.exists());
}
