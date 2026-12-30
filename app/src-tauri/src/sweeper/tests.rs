// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The app's sweepers** (V2.3, #8132): one thread per held project, started only where the
//! registry was told to, on the shared test clock, counted in a scope the test hands it.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use purlis_core::dispatchplace::OpenChats;
use purlis_core::forge::budget::VirtualClock;
use purlis_core::forklock::counting::{self, Carried, Tally};
use purlis_core::sweep::sweeper::{Accepted, Limiter, Steps, WhoIsOpen};
use purlis_core::sweep::{Folder, Freshness, Heard, Kept, Limits, Pending, Scope, Swept, Trigger};

use tauri::Manager;

use crate::planes::{PlaneId, Planes};

mod in_the_host;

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

/// A project with workspace `alpha`, its clone `api` and one folder cut from it on its base,
/// `on-base`; and a folder for its app state.
struct Project {
    dir: tempfile::TempDir,
    root: PathBuf,
    state: PathBuf,
}

fn a_project() -> Project {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("plane");
    let clone = root.join("workspaces/alpha/api");
    std::fs::create_dir_all(&clone).unwrap();
    std::fs::write(root.join(purlis_core::plane::MANIFEST), "").unwrap();
    std::fs::write(root.join("workspaces/alpha/workspace.md"), "# alpha\n").unwrap();
    git(&clone, &["init", "-q", "-b", "main", "."]);
    std::fs::write(clone.join("README.md"), "one\n").unwrap();
    git(&clone, &["add", "README.md"]);
    git(&clone, &["commit", "-q", "-m", "one"]);
    let code = purlis_core::piececmd::add(
        &root,
        "alpha",
        "api",
        "on-base",
        None,
        Some(purlis_core::piececmd::HEAD),
        None,
        None,
        &purlis_core::pieces::Who::here(None, None, None),
        jiff::Timestamp::from_second(1_764_000_000).unwrap(),
        &mut |_| {},
    );
    assert_eq!(code, 0, "the folder was cut");
    let state = dir.path().join("state");
    std::fs::create_dir_all(&state).unwrap();
    Project { dir, root, state }
}

fn on_base() -> Folder {
    Folder {
        ws: "alpha".to_owned(),
        repo: "api".to_owned(),
        piece: "on-base".to_owned(),
    }
}

/// A scope of the test's own, to hand a sweeper: read part way by `snapshot`.
fn a_scope() -> Carried {
    counting::counted(counting::carried).0
}

fn a_registry() -> Planes {
    Planes::telling(Arc::new(|_| {}), crate::Shipped::default(), None)
}

/// A registry told to start sweepers on `clock`, counting in `scope`.
fn sweeping(
    clock: &Arc<VirtualClock>,
    scope: &Carried,
    project: &Project,
    open: Option<Arc<dyn WhoIsOpen>>,
) -> Planes {
    a_registry().telling_sweeper(crate::sweeper::counted(
        Arc::clone(clock) as _,
        scope.clone(),
        project.state.clone(),
        open,
    ))
}

fn a_clock() -> Arc<VirtualClock> {
    Arc::new(VirtualClock::new(1_764_000_000_000, 0))
}

fn timer() -> u64 {
    u64::try_from(Limits::default().timer.as_millis()).unwrap()
}

/// How many `git worktree list` runs `tally` counted.
fn listings(tally: &Tally) -> usize {
    tally
        .programs
        .iter()
        .filter(|program| program.contains("worktree") && program.contains("list"))
        .count()
}

fn every_folder() -> Scope {
    Scope::Every {
        ws: vec!["alpha".to_owned()],
    }
}

#[test]
fn holding_a_project_starts_one_sweeper_and_releasing_it_stops_it() {
    let project = a_project();
    let (clock, scope) = (a_clock(), a_scope());
    let planes = sweeping(&clock, &scope, &project, None);
    let plane = planes.open(&project.root);
    let held = planes.held(&plane).expect("held");
    assert!(
        held.sweeper_seen().is_some(),
        "holding it started its sweeper"
    );
    // After the open sweep it waits for the timer's first due.
    clock.until_waiting(1);
    assert_eq!(planes.open(&project.root), plane, "held once");
    assert_eq!(clock.waits_begun(), 1, "one sweeper waits");
    assert_eq!(held.sweeper_seen().map(|seen| seen.runs), Some(1));

    // It waits for the timer's due and for nothing sooner.
    assert_eq!(clock.waiting_for(), [timer()]);
    let before = scope.snapshot();
    clock.advance(timer());
    clock.until_waiting(2);
    assert_eq!(clock.waiting_for(), [2 * timer()]);
    clock.advance(timer());
    clock.until_waiting(3);
    let woke = scope.snapshot().since(&before);
    assert_eq!((woke.wakeups, woke.doors), (2, 2), "{woke:?}");

    // Released, it stops: nothing waits on the clock and nothing wakes.
    drop(held);
    planes.close(&plane).expect("it closes");
    let after = scope.snapshot();
    clock.advance(timer());
    clock.advance(timer());
    assert_eq!(clock.waits_begun(), 3, "no wait began after the release");
    assert_eq!(scope.snapshot().since(&after), Tally::default());

    // A registry not told starts none.
    let quiet = a_registry();
    let plane = quiet.open(&project.root);
    assert!(quiet.held(&plane).expect("held").sweeper_seen().is_none());
    drop(project.dir);
}

#[test]
fn a_timer_due_starts_no_run_before_the_stamps() {
    let project = a_project();
    let (clock, scope) = (a_clock(), a_scope());
    let planes = sweeping(&clock, &scope, &project, None);
    let plane = planes.open(&project.root);
    let held = planes.held(&plane).expect("held");
    clock.until_waiting(1);

    let first = scope.snapshot();
    clock.advance(timer());
    clock.until_waiting(2);
    clock.advance(timer());
    clock.until_waiting(3);
    let second = scope.snapshot();
    let timers = second.since(&first);
    assert_eq!(timers.wakeups, 2, "{timers:?}");
    assert_eq!(timers.started, 0, "two timer dues ran nothing: {timers:?}");
    assert_eq!(held.sweeper_seen().map(|seen| seen.runs), Some(1));

    // The control, read after the zero: a project's open told after them runs once.
    assert_eq!(
        held.hand_to_sweeper(Trigger::ProjectOpened, every_folder()),
        Some(Accepted)
    );
    clock.until_waiting(4);
    let third = scope.snapshot().since(&second);
    assert!(listings(&third) >= 1, "{third:?}");
    assert_eq!(held.sweeper_seen().map(|seen| seen.runs), Some(2));
    drop(project.dir);
}

/// **The stand-in act** (R-627): what phase 2's presses do, a command that hands its work to
/// the sweeper and answers at once.
fn a_stand_in_act(planes: &Planes, plane: &PlaneId) -> Option<Accepted> {
    planes
        .held(plane)
        .ok()?
        .hand_to_sweeper(Trigger::ProjectOpened, every_folder())
}

#[test]
fn run_once_is_counted_in_its_own_scope_and_an_act_only_to_accepted() {
    let project = a_project();
    // `run_once`, in this test's own scope, on this thread.
    let records = purlis_core::sweep::Counting::default();
    let isolation = purlis_core::worktree::git::Isolated::default();
    struct Nobody;
    impl WhoIsOpen for Nobody {
        fn open_chats(&self) -> OpenChats {
            OpenChats::nobody()
        }
    }
    let (swept, own) = counting::counted(|| {
        purlis_core::sweep::sweeper::run_once(
            &Pending::new(every_folder(), Trigger::ProjectOpened, Freshness::CacheOnly),
            &purlis_core::sweep::sweeper::Run {
                plane: &project.root,
                open: &Nobody,
                records: &records,
                isolation: &isolation,
                limits: &Limits::default(),
                stopped: &|| false,
                cache: &purlis_core::finished::RequestCache::empty(),
                ask: purlis_core::finished::Forges::unasked(),
            },
        )
    });
    assert!(listings(&own) >= 1, "{own:?}");
    assert_eq!(
        swept.proposed.iter().map(|(at, _)| at).collect::<Vec<_>>(),
        [&on_base()]
    );

    // The sweeper's work lands in its own scope, and an act's in none but up to its answer.
    let (clock, scope) = (a_clock(), a_scope());
    let planes = sweeping(&clock, &scope, &project, None);
    let plane = planes.open(&project.root);
    clock.until_waiting(1);
    let before = scope.snapshot();
    let (accepted, act) = counting::counted(|| a_stand_in_act(&planes, &plane));
    assert_eq!(accepted, Some(Accepted));
    clock.until_waiting(2);
    assert_eq!(act.started, 0, "the act answered before its run: {act:?}");
    let run = scope.snapshot().since(&before);
    assert!(listings(&run) >= 1, "its run is the sweeper's: {run:?}");
    drop(project.dir);
}

#[test]
fn opening_a_project_starts_no_process_on_the_opening_thread() {
    let project = a_project();
    let (clock, scope) = (a_clock(), a_scope());
    let planes = sweeping(&clock, &scope, &project, None);
    let (_, opening) = counting::counted(|| {
        let plane = planes.open(&project.root);
        // The open sweep has run before this scope closes, wherever it ran.
        clock.until_waiting(1);
        plane
    });
    assert_eq!(listings(&opening), 0, "{opening:?}");
    // The control: the sweeper, handed its own scope, listed the repo there.
    let sweeper = scope.snapshot();
    assert!(listings(&sweeper) >= 1, "{sweeper:?}");
    assert!(sweeper.doors >= 1, "{sweeper:?}");
    drop(project.dir);
}

#[test]
fn a_project_open_starts_no_process_on_the_opening_thread() {
    // R-556, as design §3.2 bounds it: no process **from the Repos view's modules** on the
    // opening thread, across a project's open and a `repos_model` ask there, while the open
    // sweep is held before its first reading ends. Every git those modules run, runs in the
    // project's folders (`git -C <plane>/workspaces/…`), which is how they are told apart here.
    // The open's other reads are not this ticket's: auto-save's `HEAD` read on the opening
    // thread is #8444, against ADR 0086's row A1.
    //
    // Its later part (M5): the project was read in an earlier launch, so the ask answers the
    // kept readings at once, marked stale, and the open sweep reads behind them, at most V1.2's
    // recorded `k` per folder.
    use crate::reposmodel::tests as model;
    use crate::reposmodel::tests::kept;
    use purlis_core::reposmodel::ReadState;
    let project = model::a_project();
    let data = tempfile::tempdir().unwrap();
    let first = kept::a_first_launch(&project, data.path());

    let (clock, scope, gate) = (a_clock(), a_scope(), Arc::new(model::Gate::default()));
    let planes = model::sweeping_handing(
        &clock,
        &scope,
        &kept::a_state(&project, "state-again"),
        crate::sweeper::Hands {
            data: crate::sweeper::Data::At(data.path().to_path_buf()),
            wrap: Some(kept::after_listing(&gate)),
            ..crate::sweeper::Hands::default()
        },
    );
    let app = model::an_app(planes);
    let _released = model::Released(Arc::clone(&gate));
    let (answer, opening) = counting::counted(|| {
        let plane = app.state::<Planes>().open(&project.root);
        gate.until_held();
        model::asked(&app, &plane)
    });
    assert_eq!(
        kept::in_its_folders(&project, &opening),
        Vec::<String>::new(),
        "{opening:?}"
    );
    // The control: the ask went through the door, in this scope.
    assert_eq!(opening.doors, 1, "{opening:?}");
    let alpha = &answer.workspaces[0];
    assert_eq!(
        alpha.read,
        ReadState::Reading { done: 0, of: 2 },
        "{answer:#?}"
    );
    assert_eq!(model::rows(&answer), model::rows(&first), "{answer:#?}");
    assert_eq!(kept::stale_marks(&answer), [true, true], "{answer:#?}");
    gate.release();
    clock.until_waiting(1);
    // The control: the same reading of a scope sees the Repos modules' processes, here the
    // sweeper's, in the scope it was handed.
    let sweeper = scope.snapshot();
    assert!(listings(&sweeper) >= 2, "{sweeper:?}");
    assert!(
        !kept::in_its_folders(&project, &sweeper).is_empty(),
        "{sweeper:?}"
    );
    // Behind the kept readings, the open sweep starts at most `k` per folder, its listings
    // aside, as V1.2 counts them.
    let per_folder = sweeper.started.saturating_sub(listings(&sweeper));
    assert!(
        per_folder <= purlis_core::sweep::OPEN_READ_K * 2,
        "{per_folder} processes for 2 folders: {sweeper:?}"
    );
    drop(project.dir);
}

/// **A session host's side of who is open** (R-069), which has not answered until told to.
struct Host {
    answered: AtomicBool,
    held: std::sync::Mutex<Option<(Arc<Planes>, PlaneId)>>,
    reads_held: AtomicBool,
}

impl WhoIsOpen for Host {
    fn open_chats(&self) -> OpenChats {
        // Read while the run reads git: every lock of the plane is free (R-072).
        if let Some((planes, plane)) = self.held.lock().unwrap().clone() {
            let held = planes.held(&plane).expect("still held");
            let window = crate::sweeper::Window(Arc::downgrade(&held));
            let _ = window.open_chats();
            let _ = crate::dispatches::tidy_open_chats(&held);
            self.reads_held.store(true, Ordering::SeqCst);
        }
        if self.answered.load(Ordering::SeqCst) {
            OpenChats::nobody()
        } else {
            crate::sweeper::not_known()
        }
    }
}

#[test]
fn a_finished_folder_is_kept_until_the_session_host_answers() {
    let project = a_project();
    let (clock, scope) = (a_clock(), a_scope());
    let host = Arc::new(Host {
        answered: AtomicBool::new(false),
        held: std::sync::Mutex::new(None),
        reads_held: AtomicBool::new(false),
    });
    let planes = sweeping(&clock, &scope, &project, Some(Arc::clone(&host) as _));
    let plane = planes.open(&project.root);
    let held = planes.held(&plane).expect("held");
    clock.until_waiting(1);
    let swept = held
        .sweeper_seen()
        .and_then(|seen| seen.swept)
        .expect("it ran");
    assert!(swept.proposed.is_empty(), "{swept:?}");
    assert_eq!(
        swept.kept,
        [(
            on_base(),
            Kept::HeldNotKnown {
                why: "purlis does not know yet which chats are open".to_owned(),
                host: Some(purlis_core::dispatchplace::HostUnknown::NotAnswered),
            }
        )]
    );

    host.answered.store(true, Ordering::SeqCst);
    held.hand_to_sweeper(Trigger::ProjectOpened, every_folder());
    clock.until_waiting(2);
    let swept = held
        .sweeper_seen()
        .and_then(|seen| seen.swept)
        .expect("it ran");
    assert_eq!(
        swept.proposed.iter().map(|(at, _)| at).collect::<Vec<_>>(),
        [&on_base()]
    );
    drop(project.dir);
}

#[test]
fn the_sweepers_thread_holds_no_lock_of_the_plane_while_it_reads_git() {
    let project = a_project();
    let (clock, scope) = (a_clock(), a_scope());
    let host = Arc::new(Host {
        answered: AtomicBool::new(true),
        held: std::sync::Mutex::new(None),
        reads_held: AtomicBool::new(false),
    });
    let planes = Arc::new(sweeping(
        &clock,
        &scope,
        &project,
        Some(Arc::clone(&host) as _),
    ));
    let plane = planes.open(&project.root);
    clock.until_waiting(1);
    *host.held.lock().unwrap() = Some((Arc::clone(&planes), plane.clone()));
    // A run whose every folder's read takes the plane's locks from inside it: one held across
    // its git would never be let go of.
    planes
        .held(&plane)
        .unwrap()
        .hand_to_sweeper(Trigger::ProjectOpened, every_folder());
    clock.until_waiting(2);
    assert!(
        host.reads_held.load(Ordering::SeqCst),
        "the reads ran inside the run"
    );
    *host.held.lock().unwrap() = None;
    drop(project.dir);
}

#[test]
fn the_window_does_not_know_who_is_open_until_the_chats_are_back() {
    let project = a_project();
    let planes = a_registry();
    let plane = planes.open(&project.root);
    let held = planes.held(&plane).expect("held");
    let window = crate::sweeper::Window(Arc::downgrade(&held));
    // Opened, and its record not put back: its chats are not known.
    assert!(!held.chats_are_back());
    assert!(window.open_chats().unknown);
    // Gone: not known either.
    drop(held);
    planes.close(&plane).expect("it closes");
    assert!(window.open_chats().unknown);

    // The control: opened and put back, its chats are known, and none is open.
    let plane = match planes
        .open_if_approved(&project.root)
        .expect("it is a plane")
    {
        crate::planes::Opening::Open(plane) => plane,
        crate::planes::Opening::Ask(ask) => planes
            .approve_and_open(&project.root, &ask.contributes)
            .expect("yes"),
    };
    let held = planes.held(&plane).expect("held");
    assert!(held.chats_are_back());
    let known = crate::sweeper::Window(Arc::downgrade(&held)).open_chats();
    assert!(
        !known.unknown && !known.unnamed && known.stand_at.is_empty(),
        "{known:?}"
    );
    drop(project.dir);
}

#[test]
fn a_folder_kept_not_known_before_the_put_back_is_judged_after_it() {
    let project = a_project();
    let (clock, scope) = (a_clock(), a_scope());
    // Who is open read from the window, which knows only once the chats are back (D28.9).
    let planes = sweeping(&clock, &scope, &project, None);
    let plane = planes.open(&project.root);
    let held = planes.held(&plane).expect("held");
    clock.until_waiting(1);
    let before = held
        .sweeper_seen()
        .and_then(|seen| seen.swept)
        .expect("it ran");
    assert_eq!(
        before.kept,
        [(
            on_base(),
            Kept::HeldNotKnown {
                why: "purlis does not know yet which chats are open".to_owned(),
                host: Some(purlis_core::dispatchplace::HostUnknown::NotAnswered),
            }
        )]
    );

    // The record is put back (none to start): who is open is known, and the folder is read again.
    planes.retry_project(&plane).expect("put back");
    assert!(held.chats_are_back());
    clock.until_waiting(2);
    let after = held
        .sweeper_seen()
        .and_then(|seen| seen.swept)
        .expect("it ran again");
    assert_eq!(
        after.proposed.iter().map(|(at, _)| at).collect::<Vec<_>>(),
        [&on_base()]
    );
    drop(project.dir);
}

/// A `Measure` that keeps each folder it walks, answering 4 KiB a path.
#[derive(Default)]
struct Walked(std::sync::Mutex<Vec<PathBuf>>);

impl purlis_core::measure::Measure for Walked {
    fn kb(&self, paths: &[PathBuf]) -> Vec<Option<u64>> {
        self.0.lock().unwrap().push(paths[0].clone());
        vec![Some(4); paths.len()]
    }
}

#[test]
fn one_measure_worker_runs_per_held_project() {
    let (one, two, not_held) = (a_project(), a_project(), a_project());
    let (clock, scope) = (a_clock(), a_scope());
    let walked = Arc::new(Walked::default());
    let data = tempfile::tempdir().unwrap();
    let measuring = |project: &Project| {
        crate::sweeper::counted_measuring(
            Arc::clone(&clock) as _,
            scope.clone(),
            project.state.clone(),
            None,
            crate::sweeper::Measuring {
                measure: Arc::clone(&walked) as _,
                // No disk: one byte free of two would read as the floor and set the pace (D3).
                volume: Arc::new(purlis_core::measure::Volumes::new()),
                shown: purlis_core::measure::worker::Shown::new(),
                data: Some(data.path().to_owned()),
            },
            None,
        )
    };
    // Each project's sweeper holds its own app state's lock: a registry each, as two windows
    // of one app share none.
    let (planes_one, planes_two) = (
        a_registry().telling_sweeper(measuring(&one)),
        a_registry().telling_sweeper(measuring(&two)),
    );
    let (first, second) = (planes_one.open(&one.root), planes_two.open(&two.root));
    let folder_of = |project: &Project| {
        std::fs::canonicalize(
            purlis_core::worktree::path_for(&project.root, "alpha", "api", "on-base").unwrap(),
        )
        .unwrap()
    };
    let walks_of = |project: &Project| {
        let at = folder_of(project);
        walked
            .0
            .lock()
            .unwrap()
            .iter()
            .filter(|one| std::fs::canonicalize(one).is_ok_and(|one| one == at))
            .count()
    };

    // Per project: its worker's first wait, its sweeper's after the open sweep, and its
    // worker's after the launch pass.
    clock.until_waiting(6);

    assert_eq!(walks_of(&not_held), 0, "a project not held has no worker");
    assert_eq!(
        walked.0.lock().unwrap().len(),
        2,
        "one worker each, one walk each"
    );
    assert_eq!(
        (walks_of(&one), walks_of(&two)),
        (1, 1),
        "each its own folder"
    );
    for (planes, plane) in [(&planes_one, &first), (&planes_two, &second)] {
        let held = planes.held(plane).expect("held");
        assert!(
            matches!(
                held.measure_sizes().get(&on_base()),
                Some(purlis_core::reposmodel::Size::Known { stale: false, .. })
            ),
            "its own worker's figures: {:?}",
            held.measure_sizes()
        );
    }
    drop((one.dir, two.dir, not_held.dir));
}

#[test]
fn two_held_projects_listings_share_one_merge_watch_until_they_are_let_go_of() {
    // C2, R-209 and R-210 through the sweeper: each held project's listing tells the merge
    // watches its clones with folders; two projects with the same repo on one account share one
    // watch, and once both are let go of nothing is watched.
    let (one, two) = (a_project(), a_project());
    let (clock, scope) = (a_clock(), a_scope());
    let watches = crate::mergewatch::tests::every_clone_as_octocat(&clock);
    // A registry each, since each project's app state is its own.
    let holding = |project: &Project| {
        a_registry().telling_sweeper(crate::sweeper::counted_watching(
            Arc::clone(&clock) as _,
            scope.clone(),
            project.state.clone(),
            None,
            Arc::clone(&watches),
        ))
    };
    let (planes_one, planes_two) = (holding(&one), holding(&two));
    let first = planes_one.open(&one.root);
    let second = planes_two.open(&two.root);
    // Two sweepers wait for their timers, and the one merge watch, hidden, for a change: the
    // watch may begin a wait the second listing ends, so the waits are counted until three are
    // under way at once.
    let mut begun = 3;
    loop {
        clock.until_waiting(begun);
        if clock.waiting_for().len() == 3 {
            break;
        }
        begun += 1;
    }
    let mut waiting = clock.waiting_for();
    waiting.sort_unstable();
    assert_eq!(waiting, [timer(), timer(), u64::MAX]);
    assert_eq!(
        watches.watched().into_values().collect::<Vec<_>>(),
        [vec!["acme/api".to_owned()]],
        "one watch, one read of the repo both projects have"
    );
    planes_one.close(&first).expect("it closes");
    assert_eq!(
        watches.watched().len(),
        1,
        "the other project still reads it"
    );
    planes_two.close(&second).expect("it closes");
    assert!(
        watches.watched().is_empty(),
        "let go of, nothing is watched"
    );
    drop((one.dir, two.dir));
}

/// A2.4, delta review: a brokered prune reads who is open through a reader of its own, on the
/// app's clock. A reader shares a call to the host with any read made at once on another thread
/// (`AskTheHost`), so the sweeper's reader would hand a prune the answer to a call the sweeper
/// sent before a chat opened, and the sweeper the prune's.
#[test]
fn a_brokered_prune_reads_who_is_open_through_a_reader_of_its_own() {
    let project = a_project();
    let (clock, scope) = (a_clock(), a_scope());
    let sweepers: Arc<dyn WhoIsOpen> = Arc::new(Host {
        answered: AtomicBool::new(true),
        held: std::sync::Mutex::new(None),
        reads_held: AtomicBool::new(false),
    });
    let planes = sweeping(&clock, &scope, &project, Some(Arc::clone(&sweepers)));
    let plane = planes.open(&project.root);
    let held = planes.held(&plane).expect("held");

    let first = crate::gitbroker::a_prune_s_reader(&held);
    let second = crate::gitbroker::a_prune_s_reader(&held);

    assert!(
        matches!(first, purlis_core::gitbroker::Open::Reading(_)),
        "who is open is read once the project has a sweeper: {first:?}"
    );
    assert_ne!(
        first,
        purlis_core::gitbroker::Open::Reading(sweepers),
        "the sweeper's own reader"
    );
    assert_ne!(first, second, "one prune's reader is the next one's");
    drop(project.dir);
}

/// The real steps, but for the clearing: each is told to the test, with whether the project's
/// closed chats named the folder by then.
struct Clearings {
    inner: Box<dyn Steps>,
    root: PathBuf,
    told: std::sync::mpsc::SyncSender<(Trigger, Scope, bool)>,
}

impl Steps for Clearings {
    fn sweep(
        &self,
        pending: &Pending,
        limiter: &Limiter,
        stopped: &(dyn Fn() -> bool + Sync),
        heard: &(dyn Fn(Heard) + Sync),
    ) -> Swept {
        self.inner.sweep(pending, limiter, stopped, heard)
    }

    fn clear(
        &self,
        pending: &Pending,
        _: &Swept,
        _: bool,
        _: &(dyn Fn() -> bool + Sync),
    ) -> Vec<(Folder, purlis_core::sweep::sweeper::Again)> {
        if pending.trigger == Trigger::ChatClosed {
            let named = purlis_core::sweep::ended::OnAComputer::read(&self.root)
                .is_some_and(|left| left.names(&on_base()));
            let _ = self
                .told
                .send((pending.trigger, pending.scope.clone(), named));
        }
        Vec::new()
    }
}

/// **D-DISK-4** (#10749): a chat the person closes has its branch folder read an hour later, alone,
/// with no window shown: the sweeper's clock is all that moves here.
#[cfg(unix)]
#[test]
fn a_closed_chats_folder_is_read_an_hour_after_it_closed() {
    use purlis_core::forge::budget::Time as _;

    const HOUR: u64 = 60 * 60 * 1_000;
    let project = a_project();
    let (clock, scope) = (a_clock(), a_scope());
    let (told, clearings) = std::sync::mpsc::sync_channel(8);
    let root = project.root.canonicalize().unwrap();
    let planes = a_registry().telling_sweeper(crate::sweeper::counted_wrapping(
        Arc::clone(&clock) as _,
        scope.clone(),
        project.state.clone(),
        None,
        Arc::new(move |inner| {
            Box::new(Clearings {
                inner,
                root: root.clone(),
                told: told.clone(),
            })
        }),
    ));
    let plane = planes.open(&project.root);
    let held = planes.held(&plane).expect("held");
    clock.until_waiting(1);
    let session = held
        .chats()
        .start(
            &purlis_core::reopen::Chat {
                program: "/bin/cat".to_owned(),
                name: "steward 1".to_owned(),
                cwd: Some(held.root().join("workspaces/alpha/.worktrees/api/on-base")),
                identity: purlis_core::reopen::Identity {
                    id: Some("01K6CHATS0000000000000000C".to_owned()),
                    ..Default::default()
                },
                ..Default::default()
            },
            purlis_core::engine::Size {
                columns: 80,
                rows: 24,
            },
        )
        .expect("the chat starts");
    let closed_at = clock.monotonic();
    held.close_chat(session).expect("it closes");

    // The half-hour timer wakes the sweeper at each step, whatever else does.
    let mut read = None;
    for _ in 0..8 {
        let begun = clock.waits_begun();
        clock.advance(HOUR / 2);
        clock.until_waiting(begun + 1);
        read = clearings.try_recv().ok();
        if read.is_some() {
            break;
        }
    }

    assert_eq!(
        read,
        Some((Trigger::ChatClosed, Scope::Folders(vec![on_base()]), true))
    );
    assert!(clock.monotonic() >= closed_at + HOUR, "not before the hour");
    drop(held);
    planes.close(&plane).expect("it closes");
    drop(project.dir);
}

/// A folder `name` of `project`'s clone `api`, cut from its base with a commit of its own: a
/// branch ahead, which only the forge can say is finished.
fn an_ahead_folder(project: &Project, name: &str) -> Folder {
    let code = purlis_core::piececmd::add(
        &project.root,
        "alpha",
        "api",
        name,
        None,
        Some(purlis_core::piececmd::HEAD),
        None,
        None,
        &purlis_core::pieces::Who::here(None, None, None),
        jiff::Timestamp::from_second(1_764_000_000).unwrap(),
        &mut |_| {},
    );
    assert_eq!(code, 0, "{name} was cut");
    let at = project
        .root
        .join("workspaces/alpha/.worktrees/api")
        .join(name);
    std::fs::write(at.join("README.md"), format!("{name}\n")).unwrap();
    git(&at, &["commit", "-q", "-a", "-m", name]);
    Folder {
        ws: "alpha".to_owned(),
        repo: "api".to_owned(),
        piece: name.to_owned(),
    }
}

#[test]
fn a_match_sends_one_trigger_for_the_due_folders() {
    // R-218 (design §4.2 step 4; D7.4): a changed list naming two of three ahead folders'
    // branches hands the project's sweeper one `PrMergeSeen` scoped to those two, and the fresh
    // run it starts asks `by_head` once for each of them and for no other, each background.
    use purlis_core::forge::backend::Priority;
    use purlis_core::forge::pr::{Closed, Polled};

    let project = a_project();
    let due = [
        an_ahead_folder(&project, "lane-0"),
        an_ahead_folder(&project, "lane-1"),
    ];
    an_ahead_folder(&project, "other");
    let (clock, scope) = (a_clock(), a_scope());
    let watches = crate::mergewatch::tests::every_clone_as_octocat(&clock);
    let asked = crate::mergeseen::tests::Asked::default();
    let seen = crate::mergeseen::MergesSeen::new(
        Arc::new(crate::mergeseen::tests::NoRequest::counting(&asked)),
        Arc::new(|_: &crate::mergewatch::CloneAt| Ok(())),
        Arc::clone(&clock) as _,
        Limits::default(),
    );
    seen.attach(&watches);
    // Nobody is open, so each folder is read, and not kept as held.
    struct Nobody;
    impl WhoIsOpen for Nobody {
        fn open_chats(&self) -> OpenChats {
            OpenChats::nobody()
        }
    }
    let planes = a_registry().telling_sweeper(crate::sweeper::counted_handing(
        Arc::clone(&clock) as _,
        scope.clone(),
        project.state.clone(),
        Some(Arc::new(Nobody)),
        crate::sweeper::Hands {
            watches: Some(Arc::clone(&watches)),
            seen: Some(Arc::clone(&seen)),
            ..crate::sweeper::Hands::default()
        },
    ));
    let plane = planes.open(&project.root);
    let held = planes.held(&plane).expect("held");
    // The open sweep, cache only, asks nothing; its listing makes the clone watched. Then the
    // sweeper waits for its timer and the hidden watch for a change.
    let mut begun = 2;
    loop {
        clock.until_waiting(begun);
        if clock.waiting_for().len() == 2 {
            break;
        }
        begun += 1;
    }
    assert_eq!(held.sweeper_seen().map(|seen| seen.runs), Some(1));
    assert!(
        asked.lock().unwrap().is_empty(),
        "the open sweep asked {asked:?}"
    );

    let key = watches
        .key_of(&crate::mergewatch::CloneAt {
            plane: held.root().to_path_buf(),
            ws: "alpha".to_owned(),
            repo: "api".to_owned(),
        })
        .expect("the clone is watched");
    let entry = |number: u64, branch: &str| Closed {
        number,
        head_ref: branch.to_owned(),
        own: true,
        updated_at: "2026-12-01T10:00:00Z".parse().unwrap(),
    };
    let runs_before = clock.waits_begun();
    seen.heard(
        &key,
        &Ok(Polled::Changed(vec![
            entry(11, "lane-0"),
            entry(12, "lane-1"),
        ])),
    );
    let handed = seen.handed();
    assert_eq!(handed.len(), 1, "one trigger: {handed:?}");
    // Its run ends, and the sweeper waits for its timer again.
    let mut begun = runs_before + 1;
    loop {
        clock.until_waiting(begun);
        if held.sweeper_seen().map(|seen| seen.runs) == Some(2) {
            break;
        }
        begun += 1;
    }
    let mut asks = asked.lock().unwrap().clone();
    asks.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        asks,
        [
            ("lane-0".to_owned(), Priority::Background),
            ("lane-1".to_owned(), Priority::Background),
        ],
        "one background by_head per due folder, and none for another"
    );
    // The trigger and its scope, read once its run's by_head are counted.
    let (to, trigger, scoped) = &handed[0];
    assert_eq!(to, held.root());
    assert!(
        matches!(trigger, Trigger::PrMergeSeen(11 | 12)),
        "{trigger:?}"
    );
    let Scope::Folders(scoped) = scoped else {
        panic!("a merge was handed {scoped:?}");
    };
    let mut scoped = scoped.clone();
    scoped.sort();
    assert_eq!(scoped, due, "scoped to exactly the due folders");

    drop(held);
    planes.close(&plane).expect("it closes");
    drop(project.dir);
}
