// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **`repos_model` answers at once from what the sweeper heard** (V2.4, #8133): before the
//! first reading every folder is `NotRead`, a reading git holds up does not hold the answer,
//! and after the open sweep each folder is in its state.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, PoisonError};

use purlis_core::dispatchplace::OpenChats;
use purlis_core::forge::budget::VirtualClock;
use purlis_core::forklock::counting::{self, Carried};
use purlis_core::reposmodel::{ConfirmAction, ConfirmList, FolderState, ReadState, ReposModel};
use purlis_core::sweep::sweeper::{Limiter, Steps, WhoIsOpen};
use purlis_core::sweep::{Because, Heard, Pending, Removal, Swept};
use tauri::Manager;
use tauri::test::{MockRuntime, mock_builder};

use crate::planes::{PlaneId, Planes};

fn git(dir: &Path, args: &[&str]) {
    let ran = purlis_core::forklock::output(
        std::process::Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.email=t@e.invalid", "-c", "user.name=t"])
            .args(["-c", "commit.gpgsign=false"])
            .args(args),
    )
    .unwrap();
    assert!(ran.status.success(), "git {args:?}: {ran:?}");
}

/// A project with workspace `alpha` and two clones, each with one folder cut on its base:
/// `api`'s `on-base`, untouched, and `web`'s `dirty`, which holds a file it has not committed.
pub(crate) struct Project {
    pub(crate) dir: tempfile::TempDir,
    pub(crate) root: PathBuf,
    pub(crate) state: PathBuf,
}

impl Project {
    /// Where git says `repo`'s folder `piece` is.
    fn folder(&self, repo: &str, piece: &str) -> PathBuf {
        purlis_core::worktree::list(&self.root, "alpha", repo)
            .expect("listed")
            .into_iter()
            .find(|found| found.piece == piece)
            .expect("the folder is listed")
            .path
    }
}

pub(crate) fn a_project() -> Project {
    let project = a_project_of(&[("api", &["on-base"]), ("web", &["dirty"])]);
    std::fs::write(
        project.folder("web", "dirty").join("notes.txt"),
        "not committed\n",
    )
    .unwrap();
    project
}

/// A project with workspace `alpha` and a clone of each of `repos`, with each named folder
/// cut on its base.
pub(crate) fn a_project_of(repos: &[(&str, &[&str])]) -> Project {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("plane");
    std::fs::create_dir_all(root.join("workspaces/alpha")).unwrap();
    std::fs::write(root.join(purlis_core::plane::MANIFEST), "").unwrap();
    std::fs::write(root.join("workspaces/alpha/workspace.md"), "# alpha\n").unwrap();
    for (repo, pieces) in repos {
        let clone = root.join("workspaces/alpha").join(repo);
        std::fs::create_dir_all(&clone).unwrap();
        git(&clone, &["init", "-q", "-b", "main", "."]);
        std::fs::write(clone.join("README.md"), "one\n").unwrap();
        git(&clone, &["add", "README.md"]);
        git(&clone, &["commit", "-q", "-m", "one"]);
        for piece in *pieces {
            let code = purlis_core::piececmd::add(
                &root,
                "alpha",
                repo,
                piece,
                None,
                Some(purlis_core::piececmd::HEAD),
                None,
                None,
                &purlis_core::pieces::Who::here(None, None, None),
                jiff::Timestamp::from_second(1_764_000_000).unwrap(),
                &mut |_| {},
            );
            assert_eq!(code, 0, "{repo}'s folder {piece} was cut");
        }
    }
    let state = dir.path().join("state");
    std::fs::create_dir_all(&state).unwrap();
    Project { dir, root, state }
}

/// Nobody is open: every folder is judged.
pub(crate) struct Nobody;

impl WhoIsOpen for Nobody {
    fn open_chats(&self) -> OpenChats {
        OpenChats::nobody()
    }
}

pub(crate) fn a_clock() -> Arc<VirtualClock> {
    Arc::new(VirtualClock::new(1_764_000_000_000, 0))
}

/// A scope of the test's own, to hand a sweeper.
pub(crate) fn a_scope() -> Carried {
    counting::counted(counting::carried).0
}

/// **Where a run is held**: just after git has listed a workspace, before any of its folders is
/// read, as a git that never answered a folder's reading would hold it. Opened by
/// [`Gate::release`], or when its [`Released`] guard is dropped.
#[derive(Default)]
pub(crate) struct Gate {
    held: Mutex<(usize, bool)>,
    changed: Condvar,
}

impl Gate {
    fn lock(&self) -> std::sync::MutexGuard<'_, (usize, bool)> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits until a run has been held here.
    pub(crate) fn until_held(&self) {
        let guard = self.lock();
        let _held = self
            .changed
            .wait_while(guard, |(held, _)| *held == 0)
            .unwrap_or_else(PoisonError::into_inner);
    }

    /// Lets every run held here go on, and none be held again.
    pub(crate) fn release(&self) {
        self.lock().1 = true;
        self.changed.notify_all();
    }

    fn hold(&self) {
        let mut guard = self.lock();
        guard.0 += 1;
        self.changed.notify_all();
        let _released = self
            .changed
            .wait_while(guard, |(_, released)| !*released)
            .unwrap_or_else(PoisonError::into_inner);
    }
}

/// Opens its gate when dropped: declared after the registry, so a failing test lets its
/// sweeper's run go on before the registry waits for it.
pub(crate) struct Released(pub(crate) Arc<Gate>);

impl Drop for Released {
    fn drop(&mut self) {
        self.0.release();
    }
}

/// The real steps, held at `gate` after each listing they hear.
struct Holding {
    inner: Box<dyn Steps>,
    gate: Arc<Gate>,
}

impl Steps for Holding {
    fn sweep(
        &self,
        pending: &Pending,
        limiter: &Limiter,
        stopped: &(dyn Fn() -> bool + Sync),
        heard: &(dyn Fn(Heard) + Sync),
    ) -> Swept {
        self.inner.sweep(pending, limiter, stopped, &|one| {
            let listed = matches!(one, Heard::Listed { .. });
            heard(one);
            if listed {
                self.gate.hold();
            }
        })
    }
}

/// A registry whose sweepers run on `clock`, counting in `scope`, with nobody open; held at
/// `gate` where one is given.
pub(crate) fn sweeping(
    clock: &Arc<VirtualClock>,
    scope: &Carried,
    project: &Project,
    gate: Option<&Arc<Gate>>,
) -> Planes {
    let registry = Planes::telling(Arc::new(|_| {}), crate::Shipped::default(), None);
    let open: Arc<dyn WhoIsOpen> = Arc::new(Nobody);
    let starts = match gate {
        Some(gate) => {
            let gate = Arc::clone(gate);
            crate::sweeper::counted_wrapping(
                Arc::clone(clock) as _,
                scope.clone(),
                project.state.clone(),
                Some(open),
                Arc::new(move |inner| {
                    Box::new(Holding {
                        inner,
                        gate: Arc::clone(&gate),
                    })
                }),
            )
        }
        None => crate::sweeper::counted(
            Arc::clone(clock) as _,
            scope.clone(),
            project.state.clone(),
            Some(open),
        ),
    };
    registry.telling_sweeper(starts)
}

/// A registry whose sweepers run on `clock`, counting in `scope`, with nobody open, their app
/// state in `state`, handed `hands`: a data home for the kept readings, a StateCache, a
/// wrapping of the steps.
pub(crate) fn sweeping_handing(
    clock: &Arc<VirtualClock>,
    scope: &Carried,
    state: &Path,
    hands: crate::sweeper::Hands,
) -> Planes {
    let registry = Planes::telling(Arc::new(|_| {}), crate::Shipped::default(), None);
    registry.telling_sweeper(crate::sweeper::counted_handing(
        Arc::clone(clock) as _,
        scope.clone(),
        state.to_path_buf(),
        Some(Arc::new(Nobody)),
        hands,
    ))
}

/// The app on Tauri's mock runtime, holding what `planes` holds.
pub(crate) fn an_app(planes: Planes) -> tauri::App<MockRuntime> {
    let app = mock_builder()
        .build(tauri_context!(test = true))
        .expect("the app builds");
    app.manage(planes);
    app.manage(crate::reposevents::Viewers::default());
    app.manage(crate::planes::Showing::default());
    app
}

/// `repos_model`, asked as the main window asks it, driven to its answer on this thread.
pub(crate) fn asked(app: &tauri::App<MockRuntime>, plane: &PlaneId) -> ReposModel {
    asked_by(app, crate::windows::MAIN, plane)
}

/// `repos_model`, asked as the window labelled `window` asks it.
pub(crate) fn asked_by(app: &tauri::App<MockRuntime>, window: &str, plane: &PlaneId) -> ReposModel {
    tauri::async_runtime::block_on(answer(
        &app.state::<Planes>(),
        &app.state::<crate::reposevents::Viewers>(),
        window,
        plane,
    ))
    .expect("an answer")
}

/// Each row of `alpha`, as `(repo, piece, state)`.
pub(crate) fn rows(model: &ReposModel) -> Vec<(String, Option<String>, FolderState)> {
    model
        .workspaces
        .iter()
        .filter(|ws| ws.workspace == "alpha")
        .flat_map(|ws| &ws.repos)
        .flat_map(|repo| &repo.folders)
        .map(|row| (row.repo.clone(), row.piece.clone(), row.state.clone()))
        .collect()
}

pub(crate) fn read_of(model: &ReposModel) -> Option<ReadState> {
    model
        .workspaces
        .iter()
        .find(|ws| ws.workspace == "alpha")
        .map(|ws| ws.read.clone())
}

#[test]
fn the_view_is_not_mounted_until_x1_and_the_head_says_so() {
    // R-625, D24.4. Unset, held, so no other test's setting is read here.
    {
        let _unset = purlis_core::sweep::view_mounted_for_a_test(false);
        assert!(!purlis_core::sweep::view_is_mounted());
        assert!(!super::assembled(None).view_is_mounted);
    }
    {
        let _mounted = purlis_core::sweep::view_mounted_for_a_test(true);
        assert!(purlis_core::sweep::view_is_mounted());
        assert!(
            super::assembled(None).view_is_mounted,
            "the next head carries it"
        );
    }
    {
        let _unmounted = purlis_core::sweep::view_mounted_for_a_test(false);
        assert!(!super::assembled(None).view_is_mounted, "set back");
    }
}

#[test]
fn repos_model_answers_reading_at_once_while_git_hangs() {
    // R-308, R-291: the open sweep listed the workspace and is held before it reads a folder.
    let project = a_project();
    let (clock, scope, gate) = (a_clock(), a_scope(), Arc::new(Gate::default()));
    let planes = sweeping(&clock, &scope, &project, Some(&gate));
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
    assert_eq!(
        rows(&model),
        [
            (
                "api".to_owned(),
                Some("on-base".to_owned()),
                FolderState::NotRead
            ),
            (
                "web".to_owned(),
                Some("dirty".to_owned()),
                FolderState::NotRead
            ),
        ]
    );
    let alpha = &model.workspaces[0];
    assert_eq!(alpha.totals.folders, 0, "a row not read adds nothing");

    gate.release();
    clock.until_waiting(1);
    drop(project.dir);
}

#[test]
fn repos_model_answers_the_open_sweeps_reading() {
    // R-308: after the open sweep, on the clock.
    let project = a_project();
    let (clock, scope) = (a_clock(), a_scope());
    let planes = sweeping(&clock, &scope, &project, None);
    let plane = planes.open(&project.root);
    let app = an_app(planes);
    clock.until_waiting(1);

    let model = asked(&app, &plane);
    assert!(
        matches!(read_of(&model), Some(ReadState::Read { .. })),
        "{model:#?}"
    );
    assert_eq!(
        rows(&model),
        [
            (
                "api".to_owned(),
                Some("on-base".to_owned()),
                FolderState::Finished(Removal::Proposed(Because::NotChosenYet))
            ),
            (
                "web".to_owned(),
                Some("dirty".to_owned()),
                FolderState::Unfinished
            ),
        ]
    );
    let alpha = &model.workspaces[0];
    assert_eq!(
        (alpha.counts.finished_can_go, alpha.counts.unfinished),
        (1, 1)
    );
    assert!(project.folder("api", "on-base").is_dir(), "still on disk");
    assert!(project.folder("web", "dirty").is_dir(), "still on disk");
    drop(project.dir);
}

#[test]
fn before_the_sweepers_first_listing_a_workspace_reads_none_of_none_with_no_rows() {
    // Nothing is known of a workspace's folders until git has listed them on the sweeper's
    // thread: it is read as not begun, and no row is guessed.
    let seen = purlis_core::sweep::sweeper::Seen {
        workspaces: vec!["alpha".to_owned()],
        ..Default::default()
    };
    let model = super::assembled(Some(&seen));
    assert_eq!(model.workspaces.len(), 1, "{model:#?}");
    let alpha = &model.workspaces[0];
    assert_eq!(alpha.workspace, "alpha");
    assert_eq!(alpha.read, ReadState::Reading { done: 0, of: 0 });
    assert!(alpha.repos.is_empty(), "{model:#?}");
}

#[test]
fn phase_one_says_no_merge_watch_has_run_and_steps_no_generation() {
    // D28.11: no made-up time; V2.5 steps the generation.
    let model = super::assembled(None);
    assert_eq!(
        model.merge_watch,
        purlis_core::reposmodel::MergeWatchState::NotYet
    );
    assert_eq!(
        serde_json::to_value(&model.merge_watch).expect("it serializes"),
        serde_json::json!({ "kind": "not_yet" })
    );
    assert_eq!(model.generation, 0);
}

#[test]
fn a_row_carries_the_size_its_worker_measured_and_a_mid_turn_folder_is_out_of_can_go() {
    use purlis_core::reposmodel::{FolderState, Size};
    use purlis_core::sweep::sweeper::{Answer, Listing, Seen};
    use purlis_core::sweep::{Folder, Kept, ListedFolder};
    let at = jiff::Timestamp::from_second(1_764_000_000).unwrap();
    let folder = |piece: &str| Folder {
        ws: "alpha".to_owned(),
        repo: "api".to_owned(),
        piece: piece.to_owned(),
    };
    let listed = |piece: &str| ListedFolder {
        borrows_objects: false,
        folder: folder(piece),
        branch: Some(piece.to_owned()),
        path: std::path::PathBuf::from(format!("/plane/.worktrees/api/{piece}")),
        gone: false,
        last_commit: None,
    };
    let unfinished = Answer {
        answer: Err(Kept::Not(purlis_core::finished::NotFinished::Ahead)),
        at,
        stale: false,
    };
    let seen = Seen {
        workspaces: vec!["alpha".to_owned()],
        listings: [(
            "alpha".to_owned(),
            Listing {
                at,
                repos: vec!["api".to_owned()],
                folders: vec![listed("quiet"), listed("busy")],
            },
        )]
        .into(),
        answers: [
            (folder("quiet"), unfinished.clone()),
            (folder("busy"), unfinished),
        ]
        .into(),
        ..Seen::default()
    };
    let known = |outputs: f64| Size::Known {
        total: 10.0 * outputs,
        build_outputs: outputs,
        measured_at: at,
        stale: false,
    };
    let measured = super::Measured {
        sizes: [(folder("quiet"), known(2e9)), (folder("busy"), known(5e9))].into(),
        mid_turn: super::MidTurn {
            folders: vec![std::path::PathBuf::from("/plane/.worktrees/api/busy/app")],
            everywhere: false,
        },
        ..super::Measured::default()
    };

    let model = super::assembled_with(Some(&seen), &measured);

    let alpha = &model.workspaces[0];
    let rows = &alpha.repos[0].folders;
    assert_eq!(rows[0].size, known(2e9));
    assert_eq!(rows[1].size, known(5e9));
    assert!(rows.iter().all(|row| row.state == FolderState::Unfinished));
    assert_eq!(alpha.totals.unmeasured, 0);
    assert_eq!(
        alpha.totals.can_go_build_outputs,
        Some(2e9),
        "the folder a chat is mid-turn in is out"
    );
    assert_eq!(alpha.totals.bytes, Some(70e9));

    // A chat in its turn at the plane's root may be writing in any folder: none's outputs can
    // go.
    let anywhere = super::Measured {
        mid_turn: super::MidTurn {
            folders: Vec::new(),
            everywhere: true,
        },
        ..measured
    };
    let model = super::assembled_with(Some(&seen), &anywhere);
    assert_eq!(model.workspaces[0].totals.can_go_build_outputs, Some(0.0));

    // The person's Clear build outputs names the folder a chat works in, and no other for a chat
    // that may be anywhere (#10750).
    let works_in = |at: &str, everywhere: bool| {
        let row = purlis_core::reposmodel::FolderRow {
            path: Some("/plane/.worktrees/api/busy".to_owned()),
            ..model.workspaces[0].repos[0].folders[1].clone()
        };
        let folders = vec![std::path::PathBuf::from(at)];
        super::MidTurn {
            folders,
            everywhere,
        }
        .works_in(&row)
    };
    assert!(works_in("/plane/.worktrees/api/busy", false));
    assert!(works_in("/plane/.worktrees/api/busy/app", false));
    assert!(!works_in("/plane/.worktrees/api/busy-too", true));
}

#[test]
fn pressure_is_on_when_any_disk_holding_folders_is_under_its_threshold() {
    // R-255's model half (D9.5): the worker's disks are the model's, one per filesystem, and
    // each workspace carries the notice of the disk under pressure that holds its folders,
    // beside its per-repo subtotals.
    use purlis_core::measure::disks::Seen as Disks;
    use purlis_core::reposmodel::{Disk, DiskNotice, Pressure, Size};
    use purlis_core::sweep::sweeper::{Answer, Listing, Seen};
    use purlis_core::sweep::{Folder, Kept, ListedFolder};
    let at = jiff::Timestamp::from_second(1_764_000_000).unwrap();
    let folder = |ws: &str| Folder {
        ws: ws.to_owned(),
        repo: "api".to_owned(),
        piece: "lane".to_owned(),
    };
    let listing = |ws: &str| Listing {
        at,
        repos: vec!["api".to_owned()],
        folders: vec![ListedFolder {
            borrows_objects: false,
            folder: folder(ws),
            branch: Some("lane".to_owned()),
            path: std::path::PathBuf::from(format!("/{ws}/.worktrees/api/lane")),
            gone: false,
            last_commit: None,
        }],
    };
    let unfinished = Answer {
        answer: Err(Kept::Not(purlis_core::finished::NotFinished::Ahead)),
        at,
        stale: false,
    };
    let seen = Seen {
        workspaces: vec!["alpha".to_owned(), "beta".to_owned()],
        listings: [
            ("alpha".to_owned(), listing("alpha")),
            ("beta".to_owned(), listing("beta")),
        ]
        .into(),
        answers: [
            (folder("alpha"), unfinished.clone()),
            (folder("beta"), unfinished),
        ]
        .into(),
        ..Seen::default()
    };
    let disk = |mount: &str, free: f64, size: f64, pressure: Pressure| Disk {
        mount: mount.to_owned(),
        free_bytes: free,
        size_bytes: size,
        read_at: at,
        pressure,
        waiting_for_disk: Vec::new(),
        hysteresis: 5e9,
        cleared: None,
    };
    let disks = Disks {
        disks: vec![
            disk("/alpha", 49e9, 400e9, Pressure::On { threshold: 50e9 }),
            disk("/beta", 120e9, 1e12, Pressure::Off),
        ],
        notices: [(
            "alpha".to_owned(),
            vec![DiskNotice {
                mount: "/alpha".to_owned(),
            }],
        )]
        .into(),
    };
    let known = Size::Known {
        total: 3e9,
        build_outputs: 1e9,
        measured_at: at,
        stale: false,
    };
    let measured = super::Measured {
        sizes: [(folder("alpha"), known.clone()), (folder("beta"), known)].into(),
        disks: disks.clone(),
        ..super::Measured::default()
    };

    let model = super::assembled_with(Some(&seen), &measured);

    assert_eq!(model.disks, disks.disks, "one disk per filesystem");
    let [alpha, beta] = &model.workspaces[..] else {
        panic!("two workspaces")
    };
    assert_eq!(
        alpha.notices,
        [DiskNotice {
            mount: "/alpha".to_owned()
        }]
    );
    assert!(beta.notices.is_empty(), "beta's disk has room");
    for ws in [alpha, beta] {
        assert_eq!(
            ws.repos[0].subtotal.bytes,
            Some(3e9),
            "{}'s per-repo subtotal",
            ws.workspace
        );
    }
}

/// **`repos_model`, asked by the window labelled `window`**: what the command reads, through
/// the door it passes.
pub(crate) async fn answer(
    planes: &Planes,
    viewers: &crate::reposevents::Viewers,
    window: &str,
    plane: &PlaneId,
) -> Result<ReposModel, String> {
    let read = super::asked(planes, viewers, window, plane)?;
    crate::answer("repos_model", super::READING, read).await
}

#[path = "tests/kept.rs"]
pub(crate) mod kept;
#[path = "tests/status.rs"]
mod status;

/// **A row's words state the sweeper's own limits** (M1, R-003): the assembly takes the limits
/// the project's sweeper was built with, never a copy of the defaults.
#[test]
fn a_row_s_words_state_the_limits_its_sweeper_was_built_with() {
    use purlis_core::reposmodel::WorkingKind;
    use purlis_core::sweep::sweeper::{Answer, Listing, Seen};
    use purlis_core::sweep::{Folder, Kept, Limits, ListedFolder};
    let at = jiff::Timestamp::from_second(1_764_000_000).unwrap();
    let folder = Folder {
        ws: "alpha".to_owned(),
        repo: "api".to_owned(),
        piece: "quiet".to_owned(),
    };
    let seen = Seen {
        workspaces: vec!["alpha".to_owned()],
        listings: [(
            "alpha".to_owned(),
            Listing {
                at,
                repos: vec!["api".to_owned()],
                folders: vec![ListedFolder {
                    borrows_objects: false,
                    folder: folder.clone(),
                    branch: Some("quiet".to_owned()),
                    path: PathBuf::from("/plane/.worktrees/api/quiet"),
                    gone: false,
                    last_commit: None,
                }],
            },
        )]
        .into(),
        answers: [(
            folder,
            Answer {
                answer: Err(Kept::Not(purlis_core::finished::NotFinished::Ahead)),
                at,
                stale: false,
            },
        )]
        .into(),
        ..Seen::default()
    };
    let working = |limits: Limits| {
        let measured = super::Measured {
            limits,
            ..super::Measured::default()
        };
        super::assembled_with(Some(&seen), &measured).workspaces[0].repos[0].folders[0]
            .working
            .clone()
    };

    // Untouched for a time not known: idle for the whole of the sweeper's limit.
    let five_days = Limits {
        dormant_after: std::time::Duration::from_secs(5 * 24 * 60 * 60),
        ..Limits::default()
    };
    assert_eq!(
        working(five_days),
        Some(WorkingKind::Idle { dormant_in_days: 5 })
    );
    assert_eq!(
        working(Limits::default()),
        Some(WorkingKind::Idle { dormant_in_days: 7 })
    );
}

/// `folder_why_kept`, asked of `alpha`'s row `id`, driven to its answer on this thread.
pub(crate) fn why_kept(app: &tauri::App<MockRuntime>, plane: &PlaneId, id: &str) -> Vec<String> {
    why_kept_by(app, plane, id, super::AskedBy::Window)
}

/// [`why_kept`], asked `by`.
fn why_kept_by(
    app: &tauri::App<MockRuntime>,
    plane: &PlaneId,
    id: &str,
    by: super::AskedBy,
) -> Vec<String> {
    let read = super::why_kept(&app.state::<Planes>(), plane, "alpha", id, by).expect("held");
    tauri::async_runtime::block_on(crate::answer("folder_why_kept", super::WHY_KEPT, read))
        .expect("an answer")
        .iter()
        .map(purlis_core::reposmodel::Reason::sentence)
        .collect()
}

/// `folders_preview` of Remove over `alpha`'s rows `ids`, driven to its answer on this thread.
pub(crate) fn folders_preview(
    app: &tauri::App<MockRuntime>,
    plane: &PlaneId,
    ids: &[String],
) -> ConfirmList {
    preview_of(app, plane, ConfirmAction::Remove, ids)
}

/// [`folders_preview`], of `action`.
pub(crate) fn preview_of(
    app: &tauri::App<MockRuntime>,
    plane: &PlaneId,
    action: ConfirmAction,
    ids: &[String],
) -> ConfirmList {
    tauri::async_runtime::block_on(super::folders_preview(
        app.state(),
        plane.clone(),
        "alpha".to_owned(),
        action,
        ids.to_vec(),
    ))
    .expect("a list")
}

/// `proposal_preview`, driven to its answer on this thread.
pub(crate) fn proposal_preview(app: &tauri::App<MockRuntime>, plane: &PlaneId) -> ConfirmList {
    tauri::async_runtime::block_on(super::proposal_preview(app.state(), plane.clone()))
        .expect("a list")
}

/// The id of `alpha`'s row of `repo`'s branch `branch`.
pub(crate) fn id_of(repo: &str, branch: &str) -> String {
    purlis_core::reposmodel::row_id(
        purlis_core::reposmodel::RowKind::Branch,
        repo,
        Some(branch),
        None,
    )
    .expect("an id")
}

/// **`folder_why_kept` names every reason of a folder at once** (F2.1, R-502): a folder kept
/// for its uncommitted file, its commit no base has and a file git ignores that no build made
/// is told all three, as the open sweep read them.
#[test]
fn why_kept_names_every_reason_of_a_folder() {
    let project = a_project_of(&[("api", &["three"])]);
    let folder = project.folder("api", "three");
    std::fs::write(folder.join(".gitignore"), ".env\n").unwrap();
    git(&folder, &["add", ".gitignore"]);
    git(&folder, &["commit", "-q", "-m", "only here"]);
    std::fs::write(folder.join(".env"), "TOKEN=x\n").unwrap();
    std::fs::write(folder.join("notes.txt"), "not committed\n").unwrap();
    let (clock, scope) = (a_clock(), a_scope());
    let planes = sweeping(&clock, &scope, &project, None);
    let plane = planes.open(&project.root);
    let app = an_app(planes);
    clock.until_waiting(1);

    assert_eq!(
        why_kept(&app, &plane, &id_of("api", "three")),
        [
            "Has uncommitted changes (`notes.txt`). Commit or discard them.",
            // No forge is set for this project, so no request is asked after.
            "Has commits that are not merged or in a pull request.",
            "Has files git ignores that a build did not make (`.env`).",
        ]
    );
    drop(project.dir);
}

/// A row purlis does not know has no reason it knows of, and nothing is read for it.
#[test]
fn why_kept_of_a_row_not_known_answers_none() {
    let project = a_project_of(&[("api", &["on-base"])]);
    let (clock, scope) = (a_clock(), a_scope());
    let planes = sweeping(&clock, &scope, &project, None);
    let plane = planes.open(&project.root);
    let app = an_app(planes);
    clock.until_waiting(1);

    assert!(why_kept(&app, &plane, &id_of("api", "no-such")).is_empty());
    assert_eq!(
        app.state::<Planes>()
            .held(&plane)
            .expect("held")
            .folders_read_again(),
        0
    );
    drop(project.dir);
}

/// **A link's `folder_why_kept` reads only what is held** (F2.1): the same answer as the
/// window's, and no pass of the sweeper; a re-read is the person's window's alone.
#[test]
fn a_link_s_why_kept_reads_what_is_held_and_starts_no_pass() {
    let project = a_project_of(&[("api", &["dirty"])]);
    std::fs::write(project.folder("api", "dirty").join("a.md"), "one\n").unwrap();
    let (clock, scope) = (a_clock(), a_scope());
    let planes = sweeping(&clock, &scope, &project, None);
    let plane = planes.open(&project.root);
    let app = an_app(planes);
    clock.until_waiting(1);

    let id = id_of("api", "dirty");
    assert_eq!(
        why_kept_by(&app, &plane, &id, super::AskedBy::Link),
        ["Has uncommitted changes (`a.md`). Commit or discard them."]
    );
    let held = app.state::<Planes>().held(&plane).expect("held");
    assert_eq!(held.folders_read_again(), 0, "no pass for a link");
    assert_eq!(
        held.sweeper_seen().expect("seen").runs,
        1,
        "the open sweep alone"
    );
    drop(project.dir);
}

/// **Quick asks from the window are one pass** (F2.1): asked five times while the sweeper is
/// busy, the folder is handed to it once, and one run follows the one under way.
#[test]
fn quick_asks_of_why_kept_from_the_window_start_one_pass() {
    let project = a_project();
    let (clock, scope, gate) = (a_clock(), a_scope(), Arc::new(Gate::default()));
    let planes = sweeping(&clock, &scope, &project, Some(&gate));
    let plane = planes.open(&project.root);
    let app = an_app(planes);
    let released = Released(Arc::clone(&gate));
    gate.until_held();

    let id = id_of("web", "dirty");
    for _ in 0..5 {
        why_kept(&app, &plane, &id);
    }
    let held = app.state::<Planes>().held(&plane).expect("held");
    assert_eq!(held.folders_read_again(), 1, "handed once");
    drop(released);
    clock.until_waiting(1);
    assert_eq!(
        held.sweeper_seen().expect("seen").runs,
        2,
        "the open sweep, then one pass"
    );
    drop(project.dir);
}

#[test]
fn the_explorer_s_listing_names_each_folder_as_its_row_is_named() {
    // D28.37 (#8804): the narrowed head reads the name `worktree_list` carries, and that name is
    // the row's `RowWords.name`, so the window has one name for a folder and cleans none.
    let long = "7998-narrow-the-explorer-to-one-branch-folder-and-say-so-in-its-head-t7dxtpke";
    let project = a_project_of(&[("api", &["on-base", long])]);
    // A folder cut by plain git on a branch git accepts and that draws as nothing (D28.30, #8930's
    // review): named by the folder's own name, in both places.
    let beside = project.folder("api", "on-base");
    let unseen = beside.with_file_name("zero-width-0000");
    git(
        &project.root.join("workspaces/alpha/api"),
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "\u{200b}",
            unseen.to_str().expect("a path"),
        ],
    );
    let (clock, scope) = (a_clock(), a_scope());
    let planes = sweeping(&clock, &scope, &project, None);
    let plane = planes.open(&project.root);
    let app = an_app(planes);
    clock.until_waiting(1);

    let model = asked(&app, &plane);
    let rows: Vec<(String, String)> = model.workspaces[0].repos[0]
        .folders
        .iter()
        .map(|row| {
            (
                row.piece.clone().unwrap_or_default(),
                row.words.name.clone(),
            )
        })
        .collect();
    let listed: Vec<(String, String)> = crate::worktrees::pieces_of(&project.root, "alpha", "api")
        .expect("listed")
        .into_iter()
        .map(|piece| (piece.piece, piece.name))
        .collect();
    assert_eq!(listed.len(), 3, "{listed:?}");
    assert!(
        listed.contains(&("zero-width-0000".to_owned(), "Zero width 0000".to_owned())),
        "{listed:?}"
    );
    for named in &listed {
        assert!(
            rows.contains(named),
            "{named:?} is not a row's name: {rows:?}"
        );
    }
    assert!(
        listed.contains(&(
            long.to_owned(),
            // A branch this long was cut from a title, so its last word may be cut: it goes.
            "Narrow the explorer to one branch folder and say so in its".to_owned()
        )),
        "{listed:?}"
    );
    drop(project.dir);
}

/// **A mark the app did not see taken is read with the listing** (#8803, R-033): one open
/// before the project was held here, as an earlier launch's or another process's is, reads
/// Removing once the open sweep has listed its workspace, never Finished.
#[test]
fn a_mark_taken_before_the_project_was_held_reads_removing_after_the_open_sweep() {
    let project = a_project();
    // The sweeper's state is the one every removal path writes its marks in.
    let state = purlis_core::appstate::made(&project.root).expect("the app state");
    let marking = purlis_core::prune::mark_removal(
        &project.root,
        &purlis_core::sweep::Folder {
            ws: "alpha".to_owned(),
            repo: "api".to_owned(),
            piece: "on-base".to_owned(),
        },
        false,
        false,
        &purlis_core::pieces::Who::here(None, None, None),
        jiff::Timestamp::from_second(1_764_000_100).expect("a time"),
    )
    .expect("marked")
    .expect("recorded");
    let (clock, scope) = (a_clock(), a_scope());
    let planes = Planes::telling(Arc::new(|_| {}), crate::Shipped::default(), None)
        .telling_sweeper(crate::sweeper::counted(
            Arc::clone(&clock) as _,
            scope,
            state,
            Some(Arc::new(Nobody)),
        ));
    let plane = planes.open(&project.root);
    let app = an_app(planes);
    clock.until_waiting(1);

    let model = asked(&app, &plane);
    assert_eq!(
        rows(&model),
        [
            (
                "api".to_owned(),
                Some("on-base".to_owned()),
                FolderState::Removing { by_you: true }
            ),
            (
                "web".to_owned(),
                Some("dirty".to_owned()),
                FolderState::Unfinished
            ),
        ],
        "{model:#?}"
    );
    drop(app);
    drop(marking);
    drop(project.dir);
}

/// **A row's needs come from what its sweeper read, and the badge counts them** (M2, R-287,
/// R-288, R-293): a folder whose forge-cache entry recorded a failed pipeline, and that lacks a
/// layer the plane carries, reads `NeedsYou` with both facts in urgency order; a folder wired as
/// the plane is, whose pipeline passed, needs nothing. The model's badge and the glance sent to
/// a window without the view are `reposmodel::badge_of`'s count.
#[test]
fn a_row_s_needs_come_from_what_its_sweeper_read_and_the_badge_counts_them() {
    use purlis_core::reposmodel::{FolderNeedsYou, FolderState, NeedsRead, RecordedCi};
    use purlis_core::sweep::sweeper::{Answer, Listing, Seen};
    use purlis_core::sweep::{Folder, Kept, ListedFolder};
    let at = jiff::Timestamp::from_second(1_764_000_000).unwrap();
    let folder = |piece: &str| Folder {
        ws: "alpha".to_owned(),
        repo: "api".to_owned(),
        piece: piece.to_owned(),
    };
    let listed = |piece: &str| ListedFolder {
        borrows_objects: false,
        folder: folder(piece),
        branch: Some(piece.to_owned()),
        path: PathBuf::from(format!("/plane/.worktrees/api/{piece}")),
        gone: false,
        last_commit: None,
    };
    let unfinished = Answer {
        answer: Err(Kept::Not(purlis_core::finished::NotFinished::Ahead)),
        at,
        stale: false,
    };
    let layers = |names: &[&str]| names.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>();
    let read = |ci: &str, folder_layers: &[&str]| NeedsRead {
        request: None,
        ci: Some(RecordedCi {
            state: Some(ci.to_owned()),
            request: Some(8005),
            at,
            head: None,
        }),
        plane_layers: layers(&[".claude/settings.json"]),
        folder_layers: layers(folder_layers),
        tip: None,
    };
    let seen = Seen {
        workspaces: vec!["alpha".to_owned()],
        listings: [(
            "alpha".to_owned(),
            Listing {
                at,
                repos: vec!["api".to_owned()],
                folders: vec![listed("red"), listed("fine")],
            },
        )]
        .into(),
        answers: [
            (folder("red"), unfinished.clone()),
            (folder("fine"), unfinished),
        ]
        .into(),
        needs: [
            (folder("red"), read("failed", &[])),
            (folder("fine"), read("success", &[".claude/settings.json"])),
        ]
        .into(),
        ..Seen::default()
    };

    let model = super::assembled(Some(&seen));

    let rows = &model.workspaces[0].repos[0].folders;
    assert_eq!(
        rows[0].state,
        FolderState::NeedsYou(vec![
            FolderNeedsYou::CheckFailed {
                request: 8005,
                check: String::new(),
                at,
            },
            FolderNeedsYou::Unwired {
                layer: ".claude/settings.json".to_owned(),
            },
        ])
    );
    assert_eq!(rows[1].state, FolderState::Unfinished);
    assert_eq!(model.workspaces[0].counts.needs_you, 1);
    assert_eq!(model.badge, 1);
    assert_eq!(
        purlis_core::reposmodel::changed::glance("p".to_owned(), &model).badge,
        1
    );
}

/// **The needs reader finds a recorded failure and a missing layer** (M2, R-287, R-288): over a
/// real project, a folder whose forge-cache entry recorded a failed pipeline for its branch is
/// read with that state, the request the entry names and the time it was written, aged on the
/// sweeper's clock; one the plane's ask rules were never wired into lacks that layer, and one
/// wired as the plane is lacks none. An entry older than two hours on that clock is not read,
/// as Changes would not show it. The commit an entry names is read with it, and each folder's
/// tip from its git files alone (#8855).
#[test]
fn the_needs_reader_finds_a_recorded_failure_and_a_missing_layer() {
    use purlis_core::reposmodel::RecordedCi;
    use purlis_core::sweep::{Folder, ListedFolder};
    let project = a_project_of(&[("api", &["red", "fine"])]);
    std::fs::create_dir_all(project.root.join(".claude")).unwrap();
    std::fs::write(
        project.root.join(".claude/settings.json"),
        r#"{"permissions": {"deny": ["Bash(rm:*)"]}}"#,
    )
    .unwrap();
    // Two mirrored agents: one layer, `.claude/agents`, never a fact per file.
    std::fs::create_dir_all(project.root.join(".claude/agents")).unwrap();
    for agent in ["one.md", "two.md"] {
        std::fs::write(project.root.join(".claude/agents").join(agent), "# agent\n").unwrap();
    }
    let red = project.folder("api", "red");
    let fine = project.folder("api", "fine");
    purlis_core::guest::wire(&project.root, &fine);
    let written = 1_764_000_000_u64;
    let entry = |branch: &str, ci: &str| serde_json::json!({"branch": branch, "ts": written as f64, "change": 8005, "ci": ci, "sigil": "#"});
    const TIP: &str = "1111111111111111111111111111111111111111";
    let cache = purlis_core::cistate::cache(&project.root);
    std::fs::create_dir_all(cache.parent().unwrap()).unwrap();
    let mut fine_entry = entry("fine", "success");
    fine_entry["sha"] = serde_json::json!(TIP);
    std::fs::write(
        &cache,
        serde_json::json!({
            red.display().to_string(): entry("red", "failed"),
            fine.display().to_string(): fine_entry,
        })
        .to_string(),
    )
    .unwrap();
    let listed = |piece: &str, path: &Path| ListedFolder {
        borrows_objects: false,
        folder: Folder {
            ws: "alpha".to_owned(),
            repo: "api".to_owned(),
            piece: piece.to_owned(),
        },
        branch: Some(piece.to_owned()),
        path: path.to_path_buf(),
        gone: false,
        last_commit: None,
    };
    let folders = [listed("red", &red), listed("fine", &fine)];

    let (read, counts) = purlis_core::forklock::counting::counted(|| {
        super::needs_read(&project.root, &folders, written + 60)
    });
    assert_eq!(counts.started, 0, "the reader starts no process");
    let (_, control) = purlis_core::forklock::counting::counted(|| {
        purlis_core::worktree::list(&project.root, "alpha", "api")
    });
    assert!(control.started >= 1, "a git read is counted: {control:?}");

    let settings = ".claude/settings.json".to_owned();
    let agents = ".claude/agents".to_owned();
    let red_read = &read[&folders[0].folder];
    assert_eq!(
        red_read.ci,
        Some(RecordedCi {
            state: Some("failed".to_owned()),
            request: Some(8005),
            at: jiff::Timestamp::from_second(1_764_000_000).unwrap(),
            head: None,
        })
    );
    assert!(red_read.plane_layers.contains(&settings), "{red_read:?}");
    assert!(red_read.plane_layers.contains(&agents), "{red_read:?}");
    assert!(
        red_read
            .plane_layers
            .iter()
            .all(|layer| !layer.ends_with(".md")),
        "a mirrored folder is one layer: {red_read:?}"
    );
    assert!(red_read.folder_layers.is_empty(), "{red_read:?}");
    let fine_read = &read[&folders[1].folder];
    assert_eq!(
        fine_read.ci.as_ref().and_then(|ci| ci.state.as_deref()),
        Some("success")
    );
    assert_eq!(
        fine_read.ci.as_ref().and_then(|ci| ci.head.as_deref()),
        Some(TIP),
        "the commit the entry names"
    );
    let tip_of = |path: &Path| {
        let mut command = std::process::Command::new("git");
        command.args(["rev-parse", "HEAD"]).current_dir(path);
        let run = purlis_core::forklock::output(&mut command).expect("git runs");
        String::from_utf8(run.stdout).unwrap().trim().to_owned()
    };
    assert_eq!(
        fine_read.tip.as_deref(),
        Some(tip_of(&fine).as_str()),
        "the folder's tip, read from its files"
    );
    assert_eq!(red_read.tip.as_deref(), Some(tip_of(&red).as_str()));
    assert_eq!(
        fine_read.folder_layers, fine_read.plane_layers,
        "{fine_read:?}"
    );
    assert_eq!(
        purlis_core::reposmodel::needs_you(&purlis_core::reposmodel::Sources {
            request: None,
            ci: fine_read.ci.clone(),
            behind: None,
            changed: None,
            chat_in_it: false,
            plane_layers: fine_read.plane_layers.clone(),
            folder_layers: fine_read.folder_layers.clone(),
            tip: fine_read.tip.clone(),
        }),
        vec![],
        "a folder wired as the plane is, whose pipeline passed, needs nothing"
    );

    // Past two hours on the sweeper's clock the entry is not served.
    let late = super::needs_read(&project.root, &folders, written + 3 * 60 * 60);
    assert_eq!(late[&folders[0].folder].ci, None);

    // The tip is the clone's: a folder whose own `.git` names another git directory, with
    // the branch at another commit there, does not move it.
    let clone_tip = tip_of(&fine);
    let fake = project.root.join("fake-gitdir");
    std::fs::create_dir_all(fake.join("refs/heads")).unwrap();
    std::fs::write(fake.join("HEAD"), "ref: refs/heads/fine\n").unwrap();
    std::fs::write(fake.join("commondir"), ".\n").unwrap();
    std::fs::write(fake.join("refs/heads/fine"), format!("{TIP}\n")).unwrap();
    std::fs::write(fine.join(".git"), format!("gitdir: {}\n", fake.display())).unwrap();
    let pointed = super::needs_read(&project.root, &folders, written + 60);
    assert_eq!(
        pointed[&folders[1].folder].tip.as_deref(),
        Some(clone_tip.as_str()),
        "the clone's tip, not the one the folder's .git points at"
    );
}

/// **A clone reached through a link out of its workspace gives no tip** (#9071): the needs
/// reader holds the clone to the workspace as the listing does
/// ([`purlis_core::worktree::confine::within_workspace`]), so a tip is never read from a
/// repository the listing would refuse.
#[cfg(unix)]
#[test]
fn a_clone_reached_through_a_link_out_of_its_workspace_gives_no_tip() {
    use purlis_core::sweep::{Folder, ListedFolder};
    let project = a_project_of(&[("api", &["lane"])]);
    let lane = project.folder("api", "lane");
    let listed = [ListedFolder {
        borrows_objects: false,
        folder: Folder {
            ws: "alpha".to_owned(),
            repo: "api".to_owned(),
            piece: "lane".to_owned(),
        },
        branch: Some("lane".to_owned()),
        path: lane,
        gone: false,
        last_commit: None,
    }];
    let read = super::needs_read(&project.root, &listed, 1_764_000_060);
    assert!(
        read[&listed[0].folder].tip.is_some(),
        "the clone in its workspace has a tip: {read:?}"
    );

    let clone = project.root.join("workspaces/alpha/api");
    let outside = project.dir.path().join("outside-api");
    std::fs::rename(&clone, &outside).unwrap();
    std::os::unix::fs::symlink(&outside, &clone).unwrap();
    let read = super::needs_read(&project.root, &listed, 1_764_000_060);
    assert_eq!(
        read[&listed[0].folder].tip, None,
        "a clone that is a link out of the workspace"
    );
}

/// **A row shows the last commit its listing read only where its checks are judged at it**
/// (#8995): the row's `last_commit` is the one the sweep's listing carries, shown where it is
/// the tip the needs pass read from the clone just now, the commit the recorded CI is judged
/// at. A folder whose recorded CI names that commit waits on the person's Merge, and the window
/// offers Merge when checks pass pinned to the commit the row shows (`actions.ts`). A listing
/// whose commit the branch has since left shows none, and the CI recorded at it counts for
/// nothing.
#[test]
fn a_row_shows_its_listed_commit_only_where_its_checks_are_judged_at_it() {
    use purlis_core::reposmodel::{Checks, Commit, FolderNeedsYou, OpenRequest};
    use purlis_core::sweep::sweeper::{Answer, Listing, Seen};
    use purlis_core::sweep::{Folder, Kept, ListedFolder};
    let project = a_project_of(&[("api", &["lane", "moved"])]);
    let written = 1_764_000_000_u64;
    let clone = project.root.join("workspaces/alpha/api");
    let most = purlis_core::sweep::Limits::default().last_commit_bytes;
    let commit = purlis_core::glrefresh::last_commit_of(&clone, "lane", most)
        .expect("the listing reads lane's commit");
    // A commit `moved`'s branch has since left: the listing that read it is older than the
    // branch, and CI was recorded at it.
    const LEFT: &str = "2222222222222222222222222222222222222222";
    let left = Commit {
        sha: LEFT.to_owned(),
        ..commit.clone()
    };
    let cache = purlis_core::cistate::cache(&project.root);
    std::fs::create_dir_all(cache.parent().unwrap()).unwrap();
    let entry = |branch: &str, sha: &str| serde_json::json!({"branch": branch, "ts": written as f64, "change": 8005, "ci": "success", "sigil": "#", "sha": sha});
    std::fs::write(
        &cache,
        serde_json::json!({
            project.folder("api", "lane").display().to_string(): entry("lane", &commit.sha),
            project.folder("api", "moved").display().to_string(): entry("moved", LEFT),
        })
        .to_string(),
    )
    .unwrap();
    let at = jiff::Timestamp::from_second(written as i64).unwrap();
    let folder = |piece: &str| Folder {
        ws: "alpha".to_owned(),
        repo: "api".to_owned(),
        piece: piece.to_owned(),
    };
    let listed = |piece: &str, last_commit: Commit| ListedFolder {
        borrows_objects: false,
        folder: folder(piece),
        branch: Some(piece.to_owned()),
        path: project.folder("api", piece),
        gone: false,
        last_commit: Some(last_commit),
    };
    let folders = vec![listed("lane", commit.clone()), listed("moved", left)];
    let mut needs = super::needs_read(&project.root, &folders, written + 60);
    for one in needs.values_mut() {
        one.request = Some(OpenRequest {
            number: 8005,
            mergeable: purlis_core::forge::pr::Mergeable::Clean,
            checks: Checks::None,
            head: None,
        });
    }
    let unfinished = Answer {
        answer: Err(Kept::Not(purlis_core::finished::NotFinished::Ahead)),
        at,
        stale: false,
    };
    let seen = Seen {
        workspaces: vec!["alpha".to_owned()],
        listings: [(
            "alpha".to_owned(),
            Listing {
                at,
                repos: vec!["api".to_owned()],
                folders,
            },
        )]
        .into(),
        answers: [
            (folder("lane"), unfinished.clone()),
            (folder("moved"), unfinished),
        ]
        .into(),
        needs,
        ..Seen::default()
    };

    let model = super::assembled_with(Some(&seen), &super::Measured::default());

    let rows = &model.workspaces[0].repos[0].folders;
    assert_eq!(
        rows[0].last_commit,
        Some(commit),
        "the row shows its last commit"
    );
    assert_eq!(
        rows[0].state,
        FolderState::NeedsYou(vec![FolderNeedsYou::MergeWaiting { request: 8005 }]),
        "its recorded checks name the commit it shows"
    );
    assert_eq!(
        rows[1].last_commit, None,
        "a commit the branch has left is not shown"
    );
    assert_eq!(
        rows[1].state,
        FolderState::Unfinished,
        "nor do the checks recorded at it count"
    );
}

/// **A folder on no branch shows the commit its HEAD names, and a clone that borrows its objects
/// says why a row shows none** (#9112, D41): a detached folder has no branch to judge checks at,
/// so the commit its listing read is shown as read; a folder whose clone borrows objects carries
/// the reason, and one whose commit was read does not.
#[test]
fn a_detached_row_shows_its_head_s_commit_and_a_borrowed_clone_says_why_none() {
    use purlis_core::reposmodel::{Commit, ReasonKind};
    use purlis_core::sweep::sweeper::{Answer, Listing, Seen};
    use purlis_core::sweep::{Folder, Kept, ListedFolder};
    let at = jiff::Timestamp::from_second(1_764_000_000).unwrap();
    let commit = Commit {
        sha: "1111111111111111111111111111111111111111".to_owned(),
        subject: "Where HEAD is".to_owned(),
        at,
    };
    let folder = |piece: &str| Folder {
        ws: "alpha".to_owned(),
        repo: "api".to_owned(),
        piece: piece.to_owned(),
    };
    let listed =
        |piece: &str, branch: Option<&str>, last_commit: Option<Commit>, borrows| ListedFolder {
            borrows_objects: borrows,
            folder: folder(piece),
            branch: branch.map(str::to_owned),
            path: std::path::PathBuf::from(format!("/plane/.worktrees/api/{piece}")),
            gone: false,
            last_commit,
        };
    let folders = vec![
        listed("loose", None, Some(commit.clone()), false),
        listed("lent", Some("lent"), None, true),
        listed("plain", Some("plain"), None, false),
    ];
    let unfinished = Answer {
        answer: Err(Kept::Not(purlis_core::finished::NotFinished::Ahead)),
        at,
        stale: false,
    };
    let seen = Seen {
        workspaces: vec!["alpha".to_owned()],
        listings: [(
            "alpha".to_owned(),
            Listing {
                at,
                repos: vec!["api".to_owned()],
                folders: folders.clone(),
            },
        )]
        .into(),
        answers: folders
            .iter()
            .map(|one| (one.folder.clone(), unfinished.clone()))
            .collect(),
        ..Seen::default()
    };

    let model = super::assembled_with(Some(&seen), &super::Measured::default());

    let rows = &model.workspaces[0].repos[0].folders;
    let row = |piece: &str| {
        rows.iter()
            .find(|row| row.piece.as_deref() == Some(piece))
            .unwrap()
    };
    let says = |piece: &str| {
        row(piece)
            .reasons
            .iter()
            .any(|one| one.kind == ReasonKind::NoCommit)
    };
    assert_eq!(
        row("loose").last_commit,
        Some(commit),
        "no branch, no checks to judge"
    );
    assert!(!says("loose"));
    assert!(says("lent"), "the clone borrows its objects");
    assert_eq!(row("lent").last_commit, None);
    assert!(
        !says("plain"),
        "no commit, and nothing said about the clone"
    );
}

/// **The sweeper's status adds each folder's open request from the RequestCache** (M2, R-287,
/// D28.32): beside what the reader found of a folder, its branch's open request as the cache
/// keeps it, with how it merges; a folder whose branch has none, or a detached one, gets none.
#[test]
fn the_sweepers_status_adds_the_open_request_the_cache_keeps() {
    use purlis_core::finished::{CacheKey, Request, RequestCache};
    use purlis_core::forge::Kind;
    use purlis_core::forge::pr::Mergeable;
    use purlis_core::reposmodel::{Checks, NeedsRead, OpenRequest, RecordedCi};
    use purlis_core::sweep::sweeper::Status;
    use purlis_core::sweep::{Folder, ListedFolder};

    let at = jiff::Timestamp::from_second(1_764_000_000).unwrap();
    let recorded = RecordedCi {
        state: Some("failed".to_owned()),
        request: Some(12),
        at,
        head: None,
    };
    struct Reads(RecordedCi);
    impl Status for Reads {
        fn round(&self, folders: &[PathBuf], _: &dyn Fn() -> bool) -> Vec<Option<u32>> {
            vec![None; folders.len()]
        }
        fn watched(&self) -> bool {
            true
        }
        fn needs(
            &self,
            _: &Path,
            folders: &[ListedFolder],
        ) -> std::collections::BTreeMap<Folder, NeedsRead> {
            folders
                .iter()
                .map(|listed| {
                    let read = NeedsRead {
                        ci: Some(self.0.clone()),
                        ..NeedsRead::default()
                    };
                    (listed.folder.clone(), read)
                })
                .collect()
        }
    }
    let cache = Arc::new(RequestCache::default());
    cache.bind("alpha", "api", Kind::GitLab, "gitlab.com", "acme/api");
    cache.keep(
        CacheKey::new(Kind::GitLab, "gitlab.com", "acme/api", "open"),
        Request::Open {
            number: 12,
            mergeable: Mergeable::Conflicts,
            checks: Checks::None,
            head: None,
        },
    );
    let status = crate::sweeper::TellingStatus {
        inner: Arc::new(Reads(recorded.clone())),
        held: std::sync::Weak::new(),
        cache,
    };
    let listed = |piece: &str, branch: Option<&str>| ListedFolder {
        borrows_objects: false,
        folder: Folder {
            ws: "alpha".to_owned(),
            repo: "api".to_owned(),
            piece: piece.to_owned(),
        },
        branch: branch.map(str::to_owned),
        path: PathBuf::from(format!("/plane/.worktrees/api/{piece}")),
        gone: false,
        last_commit: None,
    };
    let folders = [
        listed("open", Some("open")),
        listed("quiet", Some("quiet")),
        listed("detached", None),
    ];

    let read = status.needs(Path::new("/plane"), &folders);

    assert_eq!(
        read[&folders[0].folder],
        NeedsRead {
            request: Some(OpenRequest {
                number: 12,
                mergeable: Mergeable::Conflicts,
                checks: Checks::None,
                head: None,
            }),
            ci: Some(recorded.clone()),
            ..NeedsRead::default()
        }
    );
    for quiet in &folders[1..] {
        assert_eq!(read[&quiet.folder].request, None, "{quiet:?}");
        assert_eq!(read[&quiet.folder].ci, Some(recorded.clone()));
    }
}

/// **A row whose branch belongs to a change carries Land the change, and one in none Merge**
/// (M2, R-611, D21.1): the assembly reads the change records by the row's workspace, repo and
/// branch (`provenance::change_of_branch`, the reading the merge refusal reads too), and a
/// MergeWaiting row on a member's branch offers the change's landing in Merge's place.
#[test]
fn a_change_s_branch_carries_land_the_change_and_another_carries_merge() {
    use purlis_core::reposmodel::{Act, NeedsAct, NeedsRead, OpenRequest};
    use purlis_core::sweep::sweeper::{Answer, Listing, Seen};
    use purlis_core::sweep::{Folder, Kept, ListedFolder};
    let dir = tempfile::tempdir().unwrap();
    let plane = dir.path().join("plane");
    std::fs::create_dir_all(plane.join("workspaces/alpha")).unwrap();
    std::fs::write(plane.join(purlis_core::plane::MANIFEST), "").unwrap();
    let mut record = purlis_core::change::Record::new(
        "billing-v2",
        "one bill",
        "steward",
        "2026-10-02T00:00:00Z",
    );
    for repo in ["api", "web"] {
        record.members.push(purlis_core::change::Member {
            repo: repo.into(),
            branch: "change/billing-v2".into(),
            needs: Vec::new(),
        });
    }
    purlis_core::change::store::write(&plane, "alpha", &record).unwrap();
    let at = jiff::Timestamp::from_second(1_764_000_000).unwrap();
    let folder = |piece: &str| Folder {
        ws: "alpha".to_owned(),
        repo: "api".to_owned(),
        piece: piece.to_owned(),
    };
    let listed = |piece: &str, branch: &str| ListedFolder {
        borrows_objects: false,
        folder: folder(piece),
        branch: Some(branch.to_owned()),
        path: plane.join(format!(".worktrees/api/{piece}")),
        gone: false,
        last_commit: None,
    };
    let waiting = |number| NeedsRead {
        request: Some(OpenRequest {
            number,
            mergeable: purlis_core::forge::pr::Mergeable::Clean,
            checks: purlis_core::reposmodel::Checks::Passing,
            head: None,
        }),
        ..NeedsRead::default()
    };
    let unfinished = Answer {
        answer: Err(Kept::Not(purlis_core::finished::NotFinished::Ahead)),
        at,
        stale: false,
    };
    let seen = Seen {
        workspaces: vec!["alpha".to_owned()],
        listings: [(
            "alpha".to_owned(),
            Listing {
                at,
                repos: vec!["api".to_owned()],
                folders: vec![
                    listed("member", "change/billing-v2"),
                    listed("alone", "alone"),
                ],
            },
        )]
        .into(),
        answers: [
            (folder("member"), unfinished.clone()),
            (folder("alone"), unfinished),
        ]
        .into(),
        needs: [
            (folder("member"), waiting(1)),
            (folder("alone"), waiting(2)),
        ]
        .into(),
        ..Seen::default()
    };
    let measured = super::Measured {
        plane: Some(plane.clone()),
        ..super::Measured::default()
    };

    let model = super::assembled_with(Some(&seen), &measured);

    let rows = &model.workspaces[0].repos[0].folders;
    assert_eq!(
        rows[0].words.act,
        Some(Act::Offer(NeedsAct::LandChange.offer(&rows[0].id))),
        "the change's member lands the change"
    );
    assert_eq!(
        rows[1].words.act,
        Some(Act::Offer(NeedsAct::MergeWorktree.offer(&rows[1].id))),
        "a branch in no change still carries Merge"
    );
}
