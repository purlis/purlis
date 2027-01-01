// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Clear build outputs, from the window's two commands to the disk** (#10750, R-236, C76): the
//! list `folders_preview` answers, each folder's size on it, and `folders_apply`, which answers
//! before anything starts and clears the chosen folders' outputs alone. What keeps an output is
//! the core's, tested there.

use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, PoisonError};

use purlis_core::forge::budget::{Time as _, VirtualClock};
use purlis_core::forklock::counting;
use purlis_core::reposmodel::ConfirmAction;
use purlis_core::reposmodel::changed::{ActOutcome, ActResult};
use purlis_core::sweep::Limits;

use super::hand;
use crate::planes::{Held, PlaneId, Planes};
use crate::reposevents::Acted;
use crate::reposmodel::tests as model;

const MINUTE: u64 = 60_000;

/// A `Measure` that answers 4 KiB a path and walks nothing.
struct FourKib;

impl purlis_core::measure::Measure for FourKib {
    fn kb(&self, paths: &[PathBuf]) -> Vec<Option<u64>> {
        vec![Some(4); paths.len()]
    }
}

/// `piece`'s `target/`, built by Cargo and ignored by git.
fn built(project: &model::Project, piece: &str) -> PathBuf {
    let at = purlis_core::worktree::path_for(&project.root, "alpha", "api", piece).expect("a path");
    std::fs::write(at.join(".gitignore"), "target/\n").expect("written");
    std::fs::write(at.join("Cargo.toml"), "[workspace]\n").expect("written");
    let target = at.join("target");
    std::fs::create_dir_all(&target).expect("made");
    std::fs::write(target.join("made.txt"), "1234").expect("written");
    target
}

/// Two hours after `path` was written, by its own time on the disk, in milliseconds.
fn two_hours_after(path: &Path) -> u64 {
    let changed = path.metadata().expect("there").ctime();
    u64::try_from(changed).expect("after 1970") * 1_000 + 120 * MINUTE
}

/// What the act `id` came to, once it is told.
fn outcome(held: &Held, clock: &VirtualClock, told: &Mutex<Vec<Acted>>, id: &str) -> ActOutcome {
    held.with_repos_events(|events| {
        events.until_acted();
        // Past every window under way, so the event that carries the result goes out.
        let window = Limits::default().coalesce_measuring.as_millis();
        clock.advance(u64::try_from(window).expect("ms"));
        events.until_caught_up(clock.monotonic());
        events.until_idle();
    })
    .expect("the model follows");
    let told = told.lock().unwrap_or_else(PoisonError::into_inner);
    let found = told.iter().find(|(_, result)| result.id == id);
    let Some((window, ActResult { outcome, .. })) = found else {
        panic!("{id} came to a result: {told:#?}");
    };
    assert_eq!(window, crate::windows::MAIN);
    outcome.clone()
}

#[test]
fn clear_build_outputs_clears_only_the_chosen_folder_and_the_next_clear_is_refused() {
    let project = model::a_project_of(&[("api", &["one", "two"])]);
    let targets = ["one", "two"].map(|piece| built(&project, piece));
    // The outputs' own times are the machine's, so the test's clock runs two hours after them.
    let clock = Arc::new(VirtualClock::new(two_hours_after(&targets[1]), 0));
    let told: Arc<Mutex<Vec<Acted>>> = Arc::default();
    let keep = Arc::clone(&told);
    let data = tempfile::tempdir().expect("a data home");
    // One disk with room for everything, which the project and its app state are on.
    let everything = Path::new("/");
    let disk = purlis_core::measure::Volumes::new().disk(everything, 500 << 30, 1_000 << 30);
    let planes = Planes::telling(Arc::new(|_| {}), crate::Shipped::default(), None)
        .telling_sweeper(crate::sweeper::counted_measuring(
            Arc::clone(&clock) as _,
            model::a_scope(),
            purlis_core::appstate::made(&project.root).expect("its app state"),
            Some(Arc::new(model::Nobody)),
            crate::sweeper::Measuring {
                measure: Arc::new(FourKib),
                volume: Arc::new(disk),
                shown: purlis_core::measure::worker::Shown::new(),
                data: Some(data.path().to_owned()),
            },
            Some(Arc::new(move |_, _, acts: &[Acted]| {
                keep.lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .extend(acts.iter().cloned());
            })),
        ));
    let plane: PlaneId = planes.open(&project.root);
    let held = planes.held(&plane).expect("held");
    held.arrival_followed().store(true, Ordering::SeqCst);
    // Who is open is known once the record is put back: there is none.
    planes.retry_project(&plane).expect("put back");
    // The open sweep's listing and answers, and the measure worker's batch.
    held.with_repos_events(|events| events.until_told(3))
        .expect("the model follows");
    let app = model::an_app(planes);
    let planes = tauri::Manager::state::<Planes>(&app);
    let one = [model::id_of("api", "one")];
    let list = || model::preview_of(&app, &plane, ConfirmAction::ClearBuildOutputs, &one);
    // What a run found of the outputs is known once it has ended, after its last event.
    while held
        .sweeper_seen()
        .is_none_or(|seen| seen.outputs.len() < targets.len())
    {
        std::thread::yield_now();
    }
    // No age can be told in the first half hour after a launch: listed as staying, not refused.
    let early = list();
    assert!(early.goes.is_empty(), "{early:#?}");
    assert_eq!(
        early.stays[0].reason.in_window,
        "purlis cannot tell yet how long its build outputs were unused"
    );
    clock.advance(31 * MINUTE);

    let shown = list();
    assert_eq!((shown.goes.len(), shown.stays.len()), (1, 0), "{shown:#?}");
    assert_eq!(shown.goes[0].bytes, Some(4096.0), "{shown:#?}");
    let (taken, before) =
        counting::counted(|| tauri::async_runtime::block_on(hand(&planes, &plane, shown)));
    let taken = taken.expect("taken up");
    assert_eq!(before.started, 0, "before Accepted: {:?}", before.programs);

    let came = outcome(&held, &clock, &told, &taken.id);
    let ActOutcome::Applied(applied) = &came else {
        panic!("carried out: {came:#?}");
    };
    let cleared: Vec<_> = applied.cleared.iter().map(|row| &row.id).collect();
    assert_eq!(cleared, [&one[0]], "{applied:#?}");
    assert_eq!(applied.lines.len(), 1, "one Removed line: {applied:#?}");
    assert!(applied.removed.is_empty() && applied.kept.is_empty());
    assert!(!targets[0].exists(), "its build outputs went");
    assert!(targets[0].with_file_name("README.md").exists(), "it stays");
    assert!(targets[1].exists(), "the folder not chosen keeps its own");

    // The row's own Clear, with nothing left to go: refused in words.
    let again = tauri::async_runtime::block_on(hand(&planes, &plane, list())).expect("taken up");
    let came = outcome(&held, &clock, &told, &again.id);
    let ActOutcome::Refused(why) = &came else {
        panic!("refused: {came:#?}");
    };
    assert_eq!(
        why.in_window,
        "Build outputs not cleared: the folder has none."
    );
    drop(held);
    drop(project.dir);
}
