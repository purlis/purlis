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
use purlis_core::reposmodel::{FolderState, ReadState, ReposModel};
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
        folder: folder(piece),
        branch: Some(piece.to_owned()),
        path: std::path::PathBuf::from(format!("/plane/.worktrees/api/{piece}")),
        gone: false,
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
            folder: folder(ws),
            branch: Some("lane".to_owned()),
            path: std::path::PathBuf::from(format!("/{ws}/.worktrees/api/lane")),
            gone: false,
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
                    folder: folder.clone(),
                    branch: Some("quiet".to_owned()),
                    path: PathBuf::from("/plane/.worktrees/api/quiet"),
                    gone: false,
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
