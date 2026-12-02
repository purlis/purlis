// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Kept readings answer the model at once** (M5, #8150; R-078, R-291's and R-556's later
//! parts): a reopened project's `repos_model` answers what the last launch read, every row
//! marked stale, before any git runs, and the open sweep reads behind them; a folder git no
//! longer lists is dropped from the file.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use purlis_core::forklock::counting::{self, Tally};
use purlis_core::reposmodel::{FolderState, ReadState, ReposModel};
use purlis_core::sweep::kept::Readings;
use purlis_core::sweep::sweeper::{Limiter, Steps};
use purlis_core::sweep::{Heard, Pending, Swept};
use tauri::Manager;

use super::{
    Gate, Project, Released, a_clock, a_project, a_scope, an_app, asked, read_of, rows,
    sweeping_handing,
};
use crate::planes::Planes;
use crate::sweeper::{Data, Hands, Wraps};

/// The real steps, held at `gate` before they run anything: as a git that never starts would
/// hold the open sweep.
struct Before {
    inner: Box<dyn Steps>,
    gate: Arc<Gate>,
}

impl Steps for Before {
    fn sweep(
        &self,
        pending: &Pending,
        limiter: &Limiter,
        stopped: &(dyn Fn() -> bool + Sync),
        heard: &(dyn Fn(Heard) + Sync),
    ) -> Swept {
        self.gate.hold();
        self.inner.sweep(pending, limiter, stopped, heard)
    }
}

/// The real steps, held at `gate` after each listing they hear (a git that never answers a
/// folder's reading).
pub(crate) fn after_listing(gate: &Arc<Gate>) -> Wraps {
    let gate = Arc::clone(gate);
    Arc::new(move |inner| {
        Box::new(super::Holding {
            inner,
            gate: Arc::clone(&gate),
        })
    })
}

fn before_any(gate: &Arc<Gate>) -> Wraps {
    let gate = Arc::clone(gate);
    Arc::new(move |inner| {
        Box::new(Before {
            inner,
            gate: Arc::clone(&gate),
        })
    })
}

/// A folder of its own for one launch's app state.
pub(crate) fn a_state(project: &Project, name: &str) -> PathBuf {
    let state = project.dir.path().join(name);
    std::fs::create_dir_all(&state).unwrap();
    state
}

/// **The first launch**: the open sweep reads every folder, keeps what it read in `data`, and
/// the app is let go. Answers its last model.
pub(crate) fn a_first_launch(project: &Project, data: &Path) -> ReposModel {
    let (clock, scope) = (a_clock(), a_scope());
    let planes = sweeping_handing(
        &clock,
        &scope,
        &a_state(project, "state-first"),
        Hands {
            data: Data::At(data.to_path_buf()),
            ..Hands::default()
        },
    );
    let plane = planes.open(&project.root);
    let app = an_app(planes);
    clock.until_waiting(1);
    let model = asked(&app, &plane);
    assert!(
        matches!(read_of(&model), Some(ReadState::Read { .. })),
        "the first launch read every folder: {model:#?}"
    );
    model
}

/// Every row of `alpha`'s stale mark.
pub(crate) fn stale_marks(model: &ReposModel) -> Vec<bool> {
    model
        .workspaces
        .iter()
        .filter(|ws| ws.workspace == "alpha")
        .flat_map(|ws| &ws.repos)
        .flat_map(|repo| &repo.folders)
        .map(|row| row.stale)
        .collect()
}

/// The programs `tally` counted that ran in the project's folders: the Repos view's.
pub(crate) fn in_its_folders(project: &Project, tally: &Tally) -> Vec<String> {
    let folders: Vec<String> = [
        project.root.join("workspaces"),
        std::fs::canonicalize(project.root.join("workspaces")).expect("its folders"),
    ]
    .iter()
    .map(|at| format!(" -C {}/", at.display()))
    .collect();
    tally
        .programs
        .iter()
        .filter(|program| folders.iter().any(|at| program.contains(at.as_str())))
        .cloned()
        .collect()
}

#[test]
fn a_reopen_answers_the_model_from_the_kept_readings_before_any_git() {
    // R-078: the reopen's sweeper is held before its first step, so no git of the open sweep
    // has run when the model is asked.
    let project = a_project();
    let data = tempfile::tempdir().unwrap();
    let first = a_first_launch(&project, data.path());
    assert!(
        rows(&first)
            .iter()
            .all(|(_, _, state)| *state != FolderState::NotRead),
        "{first:#?}"
    );

    let (clock, scope, gate) = (a_clock(), a_scope(), Arc::new(Gate::default()));
    let planes = sweeping_handing(
        &clock,
        &scope,
        &a_state(&project, "state-again"),
        Hands {
            data: Data::At(data.path().to_path_buf()),
            wrap: Some(before_any(&gate)),
            ..Hands::default()
        },
    );
    let app = an_app(planes);
    let _released = Released(Arc::clone(&gate));
    let (model, opening) = counting::counted(|| {
        let plane = app.state::<Planes>().open(&project.root);
        gate.until_held();
        asked(&app, &plane)
    });
    let sweeper = scope.snapshot();
    assert_eq!(
        sweeper.started, 0,
        "no process before the answer: {sweeper:?}"
    );
    assert_eq!(
        in_its_folders(&project, &opening),
        Vec::<String>::new(),
        "{opening:?}"
    );
    assert_eq!(rows(&model), rows(&first), "the kept states: {model:#?}");
    assert_eq!(stale_marks(&model), [true, true], "every row stale");
    assert_eq!(
        read_of(&model),
        Some(ReadState::Reading { done: 0, of: 2 }),
        "a kept reading is not this launch's first: {model:#?}"
    );

    gate.release();
    clock.until_waiting(1);
    let read = asked(&app, &app.state::<Planes>().open(&project.root));
    assert_eq!(stale_marks(&read), [false, false], "read again: {read:#?}");
    assert!(matches!(read_of(&read), Some(ReadState::Read { .. })));
    assert!(
        scope.snapshot().started > 0,
        "the control: the open sweep ran git"
    );
    drop(project.dir);
}

#[test]
fn a_folder_git_no_longer_lists_is_dropped_from_the_kept_readings() {
    // R-078: `api`'s folder is removed between the launches; the reopen's sweep lists the
    // workspace without it, and the file it keeps has no entry for it.
    let project = a_project();
    let data = tempfile::tempdir().unwrap();
    let _first = a_first_launch(&project, data.path());
    let alpha = |folder: &str| purlis_core::sweep::Folder {
        ws: "alpha".to_owned(),
        repo: folder.split('/').next().unwrap().to_owned(),
        piece: folder.split('/').nth(1).unwrap().to_owned(),
    };
    let kept = Readings::load(data.path(), &project.root);
    assert!(
        kept.answer(&alpha("api/on-base")).is_some(),
        "the first launch kept it"
    );

    let on_base = project.folder("api", "on-base");
    super::git(
        &project.root.join("workspaces/alpha/api"),
        &[
            "worktree",
            "remove",
            "--force",
            &on_base.display().to_string(),
        ],
    );
    let (clock, scope) = (a_clock(), a_scope());
    let planes = sweeping_handing(
        &clock,
        &scope,
        &a_state(&project, "state-again"),
        Hands {
            data: Data::At(data.path().to_path_buf()),
            ..Hands::default()
        },
    );
    let plane = planes.open(&project.root);
    let app = an_app(planes);
    clock.until_waiting(1);

    let kept = Readings::load(data.path(), &project.root);
    let listed: Vec<String> = kept
        .listing("alpha")
        .expect("alpha is kept")
        .folders
        .iter()
        .map(|listed| format!("{}/{}", listed.folder.repo, listed.folder.piece))
        .collect();
    assert_eq!(listed, ["web/dirty"], "git no longer lists api's folder");
    assert!(kept.answer(&alpha("api/on-base")).is_none(), "dropped");
    assert!(
        kept.answer(&alpha("web/dirty")).is_some(),
        "the listed one kept"
    );
    let model = asked(&app, &plane);
    assert_eq!(
        rows(&model)
            .iter()
            .map(|(repo, piece, _)| (repo.as_str(), piece.as_deref()))
            .collect::<Vec<_>>(),
        [("web", Some("dirty"))]
    );
    drop(project.dir);
}

#[test]
fn the_model_answers_reading_and_stale_rows_while_the_open_sweep_runs() {
    // R-291's later part: after a relaunch, the open sweep has listed the workspace and hangs
    // before any folder's reading ends. `repos_model` answers at once: `Reading`, and the kept
    // rows in their kept states, stale.
    let project = a_project();
    let data = tempfile::tempdir().unwrap();
    let first = a_first_launch(&project, data.path());

    let (clock, scope, gate) = (a_clock(), a_scope(), Arc::new(Gate::default()));
    let planes = sweeping_handing(
        &clock,
        &scope,
        &a_state(&project, "state-again"),
        Hands {
            data: Data::At(data.path().to_path_buf()),
            wrap: Some(after_listing(&gate)),
            ..Hands::default()
        },
    );
    let plane = planes.open(&project.root);
    let app = an_app(planes);
    let _released = Released(Arc::clone(&gate));
    gate.until_held();

    let model = asked(&app, &plane);
    assert_eq!(
        read_of(&model),
        Some(ReadState::Reading { done: 0, of: 2 }),
        "{model:#?}"
    );
    assert_eq!(rows(&model), rows(&first), "the kept states: {model:#?}");
    assert_eq!(stale_marks(&model), [true, true], "{model:#?}");

    gate.release();
    clock.until_waiting(1);
    drop(project.dir);
}
