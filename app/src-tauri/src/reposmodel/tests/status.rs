// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **With no Repos view open the model starts no status** (M5, #8150; R-555, R-281): the model
//! asks the StateCache only while a window holds the view open, a repo's whole listing at a
//! time, on the sweeper's thread, counted at the reader's seam (T6's `state_asks`) over the real
//! StateCache built with a test `Make`, with a watcher and with none.
//!
//! The sweeper's own reading is a fake that only lists (`git worktree list`), so an hour of
//! events runs no sweep: what is counted is the model's asks. The model's clock is T1's
//! `VirtualClock`; the StateCache keeps its own, as it is costed (D25.4).

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use purlis_core::forge::budget::{Time, VirtualClock};
use purlis_core::forklock::counting::{self, Tally};
use purlis_core::sweep::sweeper::{Limiter, Status, Steps, every_folder};
use purlis_core::sweep::{Folder, Heard, ListedFolder, Pending, Swept, Trigger};
use tauri::Manager;

use super::{Project, a_clock, a_project_of, a_scope, an_app, asked, sweeping_handing};
use crate::planes::{Held, Planes};
use crate::statecache::{Make, StateCache};
use crate::sweeper::{Asks, Hands};

const MINUTE: u64 = 60_000;

/// **The sweeper's reading, faked**: each run lists `alpha`'s folders, as git lists them, and
/// reads none.
struct Lists {
    root: PathBuf,
    /// Whether it also judges each folder it lists, unfinished (ahead of its base).
    judges: bool,
}

impl Steps for Lists {
    fn sweep(
        &self,
        _: &Pending,
        _: &Limiter,
        _: &(dyn Fn() -> bool + Sync),
        heard: &(dyn Fn(Heard) + Sync),
    ) -> Swept {
        let repos = vec!["api".to_owned(), "web".to_owned()];
        let folders = repos
            .iter()
            .flat_map(|repo| {
                purlis_core::worktree::list(&self.root, "alpha", repo)
                    .expect("listed")
                    .into_iter()
                    .filter(|piece| !piece.piece.is_empty())
                    .map(|piece| ListedFolder {
                        borrows_objects: false,
                        folder: Folder {
                            ws: "alpha".to_owned(),
                            repo: repo.clone(),
                            piece: piece.piece.clone(),
                        },
                        branch: piece.branch.clone(),
                        path: piece.path.clone(),
                        gone: piece.prunable.is_some(),
                        last_commit: None,
                    })
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<ListedFolder>>();
        let answers = folders
            .iter()
            .map(|listed| {
                let ahead = purlis_core::finished::NotFinished::Ahead;
                (
                    listed.folder.clone(),
                    Err(purlis_core::sweep::Kept::Not(ahead)),
                )
            })
            .collect();
        heard(Heard::Listed {
            ws: "alpha".to_owned(),
            repos,
            folders,
        });
        if self.judges {
            heard(Heard::Read {
                ws: "alpha".to_owned(),
                answers,
                fates: Vec::new(),
            });
        }
        Swept::default()
    }
}

/// **The StateCache the model is handed, spied on**: each round's folders, the thread it ran
/// on, and, where `whole` names the project, whether the round named its repo's whole listing
/// as git lists it then.
struct Spy {
    asks: Asks,
    whole: Option<PathBuf>,
    rounds: Mutex<Vec<(String, Vec<PathBuf>)>>,
    whole_listings: Mutex<Vec<bool>>,
    /// Whether it reads the app's own needs reader (M2): only the test of needs turns it on.
    reads_needs: bool,
    /// The programs each needs reading started, one entry a reading.
    needs_starts: Mutex<Vec<usize>>,
}

impl Status for Spy {
    fn round(&self, folders: &[PathBuf], go_on: &dyn Fn() -> bool) -> Vec<Option<u32>> {
        let thread = std::thread::current().name().unwrap_or("").to_owned();
        self.rounds.lock().unwrap().push((thread, folders.to_vec()));
        if let Some(root) = &self.whole {
            let whole = ["api", "web"]
                .iter()
                .map(|repo| listed(root, repo))
                .find(|listing| listing.contains(&folders[0]));
            self.whole_listings
                .lock()
                .unwrap()
                .push(whole.as_deref() == Some(folders));
        }
        self.asks.round(folders, go_on)
    }

    fn watched(&self) -> bool {
        self.asks.watched()
    }

    /// The app's own reader (`Asks` asks the same).
    fn heads(
        &self,
        plane: &std::path::Path,
        ws: &str,
    ) -> Option<BTreeMap<String, purlis_core::reposmodel::RepoHead>> {
        crate::panels::repo_heads(plane, ws)
    }

    /// The app's own reader (`Asks` asks the same), where this spy reads needs at all.
    fn needs(
        &self,
        plane: &std::path::Path,
        folders: &[ListedFolder],
    ) -> BTreeMap<Folder, purlis_core::reposmodel::NeedsRead> {
        if !self.reads_needs {
            return BTreeMap::new();
        }
        let now = self.asks.1.wall_seconds();
        let (read, counts) = purlis_core::forklock::counting::counted(|| {
            crate::reposmodel::needs_read(plane, folders, now)
        });
        self.needs_starts.lock().unwrap().push(counts.started);
        read
    }
}

impl Spy {
    fn of(cache: StateCache, whole: Option<PathBuf>) -> Arc<Spy> {
        Arc::new(Spy {
            asks: Asks(cache, Arc::new(VirtualClock::new(0, 0))),
            whole,
            rounds: Mutex::default(),
            whole_listings: Mutex::default(),
            reads_needs: false,
            needs_starts: Mutex::default(),
        })
    }

    fn rounds(&self) -> Vec<(String, Vec<PathBuf>)> {
        self.rounds.lock().unwrap().clone()
    }
}

/// How many times each folder was read, by its path as the cache reads it.
type Reads = Arc<Mutex<BTreeMap<PathBuf, usize>>>;

fn none(_: std::sync::mpsc::Sender<notify::Event>) -> Option<Box<dyn notify::Watcher + Send>> {
    None
}

/// **A real StateCache built with `make`**, whose read is the app's (`git status`), counted,
/// and which forgets a folder no ask names after the app's 10 minutes, not the test build's
/// second: the model asks a repo at a time, and a cache that forgot the other repo between two
/// asks would move every folder at each (D25.4: costed as the app runs it).
fn a_cache(make: Make) -> (StateCache, Reads) {
    let reads: Reads = Arc::default();
    let counted = Arc::clone(&reads);
    let as_the_app_forgets = std::time::Duration::from_secs(10 * 60);
    let cache = StateCache::watched_by_forgetting(make, as_the_app_forgets, move |path| {
        *counted
            .lock()
            .unwrap()
            .entry(path.to_path_buf())
            .or_default() += 1;
        match purlis_core::repos::state_of(path) {
            Ok(state) => (Some(state.tracked.saturating_add(state.untracked)), None),
            Err(unreadable) => (None, Some(unreadable.why)),
        }
    });
    (cache, reads)
}

/// A project held by an app whose sweeper lists with [`Lists`] and asks `spy`.
struct Running {
    app: tauri::App<tauri::test::MockRuntime>,
    clock: Arc<VirtualClock>,
    scope: counting::Carried,
    held: Arc<Held>,
    plane: crate::planes::PlaneId,
}

fn running(project: &Project, spy: &Arc<Spy>, state: &str) -> Running {
    running_judging(project, spy, state, false)
}

/// As [`running`], with a sweep that also judges each folder it lists when `judges`.
fn running_judging(project: &Project, spy: &Arc<Spy>, state: &str, judges: bool) -> Running {
    let (clock, scope) = (a_clock(), a_scope());
    let root = project.root.clone();
    let state = project.dir.path().join(state);
    std::fs::create_dir_all(&state).unwrap();
    let planes = sweeping_handing(
        &clock,
        &scope,
        &state,
        Hands {
            wrap: Some(Arc::new(move |_| {
                Box::new(Lists {
                    root: root.clone(),
                    judges,
                }) as Box<dyn Steps>
            })),
            status: Some(Arc::clone(spy) as Arc<dyn Status>),
            ..Hands::default()
        },
    );
    let plane = planes.open(&project.root);
    let app = an_app(planes);
    clock.until_waiting(1);
    let held = app.state::<Planes>().held(&plane).expect("held");
    Running {
        app,
        clock,
        scope,
        held,
        plane,
    }
}

impl Running {
    /// Does `act`, which wakes the sweeper, and waits until it waits again.
    fn then_idle(&self, act: impl FnOnce()) {
        let n = self.clock.waits_begun();
        act();
        self.clock.until_waiting(n + 1);
    }

    /// Each row's `changed`, as the model would be assembled now, asking nothing.
    fn changed(&self) -> Vec<Option<u32>> {
        crate::reposmodel::assembled(self.held.sweeper_seen().as_ref())
            .workspaces
            .iter()
            .flat_map(|ws| &ws.repos)
            .flat_map(|repo| &repo.folders)
            .map(|row| row.changed)
            .collect()
    }

    /// The main window asks `repos_model`: it holds the view open from then on (R-305).
    fn open_view(&self) {
        self.then_idle(|| {
            let _ = asked(&self.app, &self.plane);
        });
    }

    /// The main window is gone: no window holds the view.
    fn close_view(&self, closed: Closed) {
        let (planes, viewers) = (
            self.app.state::<Planes>(),
            self.app.state::<crate::reposevents::Viewers>(),
        );
        // Not waited on: a close the sweeper did not hear would never let it wait again, and
        // the next event is what shows whether it asks.
        match closed {
            Closed::ByTheView => {
                crate::reposmodel::view_closed(&planes, &viewers, crate::windows::MAIN, &self.plane)
            }
            Closed::WindowGone => {
                crate::reposmodel::window_gone(Some(&planes), &viewers, crate::windows::MAIN);
            }
        }
    }

    /// One event: a cut's or a claim's scoped refresh of the project (D28.15).
    fn an_event(&self) {
        self.then_idle(|| {
            self.held
                .hand_to_sweeper(Trigger::ProjectOpened, every_folder(self.held.root()))
                .expect("it has a sweeper");
        });
    }

    /// Moves the clock `ms` on, and waits for the sweeper where that ends its wait.
    fn advance(&self, ms: u64) {
        let until = self.clock.monotonic().saturating_add(ms);
        let wakes = self.clock.waiting_for().iter().any(|&due| due <= until);
        let n = self.clock.waits_begun();
        self.clock.advance(ms);
        if wakes {
            self.clock.until_waiting(n + 1);
        }
    }
}

/// The programs `tally` counted that ran `git status`.
fn statuses(tally: &Tally) -> usize {
    tally
        .programs
        .iter()
        .filter(|program| program.split_whitespace().any(|word| word == "status"))
        .count()
}

fn names(n: usize, prefix: &str) -> Vec<String> {
    (0..n).map(|i| format!("{prefix}{i}")).collect()
}

/// A project of two repos, `api` with `a` folders and `web` with `w`.
fn two_repos(a: usize, w: usize) -> Project {
    let api = names(a, "a");
    let web = names(w, "w");
    let api: Vec<&str> = api.iter().map(String::as_str).collect();
    let web: Vec<&str> = web.iter().map(String::as_str).collect();
    a_project_of(&[("api", &api), ("web", &web)])
}

/// How the view closes: the view says so (V3's `repos_view_closed`), or its window goes.
#[derive(Clone, Copy, Debug)]
enum Closed {
    ByTheView,
    WindowGone,
}

/// The view closed for an hour of the 20-chat event script, then opened once, then closed
/// again for ten more minutes.
fn the_closed_view_starts_no_status(make: Make, config: &str, how: Closed) {
    let project = two_repos(3, 2);
    let (cache, reads) = a_cache(make);
    let spy = Spy::of(cache, None);
    let run = running(&project, &spy, "state");

    let before = run.scope.snapshot();
    // An hour: each minute one of 20 chats cuts, claims or ends in a folder, and the project's
    // sweeper is handed its scoped refresh.
    for _minute in 0..60 {
        run.an_event();
        run.advance(MINUTE);
    }
    let after = run.scope.snapshot();
    let closed = after.since(&before);
    assert_eq!(closed.state_asks, 0, "{config}: {closed:?}");
    assert_eq!(statuses(&closed), 0, "{config}: {closed:?}");
    assert!(reads.lock().unwrap().is_empty(), "{config}: nothing read");
    assert!(spy.rounds().is_empty(), "{config}: no round");
    assert!(
        closed.programs.len() >= 60,
        "{config}: the script ran: {closed:?}"
    );

    // The control, in the same scope, read after the zero: the view opened once, by a window
    // asking the model.
    run.open_view();
    let opened = run.scope.snapshot();
    let control = opened.since(&after);
    assert!(control.state_asks >= 1, "{config}: {control:?}");
    assert!(statuses(&control) >= 1, "{config}: {control:?}");
    assert!(!reads.lock().unwrap().is_empty(), "{config}: read");

    assert!(
        run.changed().iter().any(Option::is_some),
        "{config}: the open view's counts"
    );

    // The view closed again, by itself or with its window: zero again, and no count kept to be drawn
    // when it opens again before its first round.
    let read = reads.lock().unwrap().clone();
    run.close_view(how);
    for minute in 0..10 {
        run.an_event();
        if minute == 0 {
            assert!(
                run.changed().iter().all(Option::is_none),
                "{config}: a closed view keeps no count: {:?}",
                run.changed()
            );
        }
        run.advance(MINUTE);
        // Read each minute, so a view left open fails at its first round, not its tenth.
        let again = run.scope.snapshot().since(&opened);
        assert_eq!(
            again.state_asks, 0,
            "{config}: closed again, minute {minute}: {again:?}"
        );
        assert_eq!(statuses(&again), 0, "{config}: closed again: {again:?}");
        assert_eq!(*reads.lock().unwrap(), read, "{config}: closed again");
    }
    drop(run.app);
    drop(project.dir);
}

#[test]
fn with_no_repos_view_open_the_model_starts_no_status() {
    // R-555, R-281: watched (macOS, Windows) and unwatched (Linux).
    the_closed_view_starts_no_status(
        crate::statecache::tests::polled,
        "watched",
        Closed::ByTheView,
    );
    the_closed_view_starts_no_status(none, "unwatched", Closed::WindowGone);
}

/// The paths git lists for `repo`'s folders now.
fn listing(project: &Project, repo: &str) -> Vec<PathBuf> {
    listed(&project.root, repo)
}

fn listed(root: &std::path::Path, repo: &str) -> Vec<PathBuf> {
    purlis_core::worktree::list(root, "alpha", repo)
        .expect("listed")
        .into_iter()
        .filter(|piece| !piece.piece.is_empty() && piece.prunable.is_none())
        .map(|piece| piece.path)
        .collect()
}

fn canonical(paths: &[PathBuf]) -> Vec<PathBuf> {
    paths
        .iter()
        .map(|path| std::fs::canonicalize(path).unwrap_or_else(|_| path.clone()))
        .collect()
}

/// The reads since `before`, by folder.
fn reads_since(reads: &Reads, before: &BTreeMap<PathBuf, usize>) -> BTreeMap<PathBuf, usize> {
    reads
        .lock()
        .unwrap()
        .iter()
        .filter_map(|(path, n)| {
            let new = n - before.get(path).copied().unwrap_or(0);
            (new > 0).then(|| (path.clone(), new))
        })
        .collect()
}

/// Every folder git lists now, each read once.
fn each_once(project: &Project) -> BTreeMap<PathBuf, usize> {
    let mut all = canonical(&listing(project, "api"));
    all.extend(canonical(&listing(project, "web")));
    all.into_iter().map(|path| (path, 1)).collect()
}

/// **An open view asks the StateCache as it is costed** (R-281, D25.4): watched, a cut re-reads
/// every folder the cache holds once on the next ask, and none after; unwatched, at most one full
/// round per `Limits.working_tree_reread`, never one per event. A removal's "none after" is not
/// asserted here: under the polling watcher the cache goes on re-reading a removed folder's repo,
/// which is the cache's to fix and is carried by #8609; this test asserts the model's part only.
#[test]
fn an_open_view_asks_the_state_cache_as_it_is_costed() {
    // R-281: two repos of 12 and 6 folders.
    let project = two_repos(12, 6);

    // Watched: a cut re-reads every folder the cache holds once, across both repos, on the next
    // ask, and none after; a removal re-reads every folder the cache holds.
    let (cache, reads) = a_cache(crate::statecache::tests::polled);
    let spy = Spy::of(cache, Some(project.root.clone()));
    let run = running(&project, &spy, "state-watched");
    run.open_view();
    assert_eq!(
        *reads.lock().unwrap(),
        each_once(&project),
        "the opening round"
    );
    // The opening round asks api, then web: web's watches, added after api was read, move
    // every folder (`moved_all`), so the next ask reads api once more. That is the cache's cost
    // as it is (D25.4), and then it is quiet.
    let opened = reads.lock().unwrap().clone();
    run.an_event();
    let api: BTreeMap<PathBuf, usize> = canonical(&listing(&project, "api"))
        .into_iter()
        .map(|path| (path, 1))
        .collect();
    assert_eq!(
        reads_since(&reads, &opened),
        api,
        "web's watches moved api's"
    );
    let settled = reads.lock().unwrap().clone();
    run.an_event();
    assert_eq!(
        reads_since(&reads, &settled),
        BTreeMap::new(),
        "a quiet ask reads none"
    );

    for act in ["a cut in api", "a removal in web"] {
        if act.starts_with("a cut") {
            let code = purlis_core::piececmd::add(
                &project.root,
                "alpha",
                "api",
                "cut",
                None,
                Some(purlis_core::piececmd::HEAD),
                None,
                None,
                &purlis_core::pieces::Who::here(None, None, None),
                jiff::Timestamp::from_second(1_764_000_000).unwrap(),
                &mut |_| {},
            );
            assert_eq!(code, 0);
        } else {
            let gone = listing(&project, "web").remove(0);
            super::git(
                &project.root.join("workspaces/alpha/web"),
                &["worktree", "remove", "--force", &gone.display().to_string()],
            );
        }
        let before = reads.lock().unwrap().clone();
        if act.starts_with("a cut") {
            // The refresh the cut hands: one round of every folder, then none.
            run.an_event();
            assert_eq!(reads_since(&reads, &before), each_once(&project), "{act}");
            let quiet = reads.lock().unwrap().clone();
            run.an_event();
            assert_eq!(
                reads_since(&reads, &quiet),
                BTreeMap::new(),
                "{act}: none after"
            );
        } else {
            // The model's part: the next asks name web's new listing whole (below), and every
            // folder the cache holds is read again. Under the test's polling watcher the cache
            // then goes on reading a removed folder's repo, which is the cache's, not the
            // model's: #8609.
            run.an_event();
            run.an_event();
            let read: Vec<PathBuf> = reads_since(&reads, &before).into_keys().collect();
            let held: Vec<PathBuf> = each_once(&project).into_keys().collect();
            assert!(
                held.iter().all(|folder| read.contains(folder)),
                "{act}: every folder the cache holds is read again: {read:?}"
            );
        }
    }

    // Every ask lists a repo's whole listing, on the sweeper's thread.
    let rounds = spy.rounds();
    assert!(!rounds.is_empty());
    assert!(
        rounds.iter().all(|(thread, _)| thread == "purlis-sweeper"),
        "{rounds:?}"
    );
    let whole = spy.whole_listings.lock().unwrap().clone();
    assert_eq!(whole.len(), rounds.len());
    assert!(
        whole.iter().all(|w| *w),
        "a round named part of a repo: {rounds:?}"
    );
    // `repos_model`'s thread asks nothing.
    let plane = run.app.state::<Planes>().open(&project.root);
    let (_, model) = counting::counted(|| asked(&run.app, &plane));
    assert_eq!(model.state_asks, 0, "{model:?}");
    drop(run.app);

    // Unwatched: 30 minutes of events with the view open give at most one full round per
    // 10 minutes, never one per event.
    let (cache, reads) = a_cache(none);
    let spy = Spy::of(cache, None);
    let run = running(&project, &spy, "state-unwatched");
    run.open_view();
    for minute in 0..30 {
        if minute > 0 {
            run.advance(MINUTE);
        }
        run.an_event();
    }
    let full_rounds = spy
        .rounds()
        .iter()
        .filter(|(_, folders)| folders.len() == listing(&project, "api").len())
        .filter(|(_, folders)| canonical(folders) == canonical(&listing(&project, "api")))
        .count();
    assert_eq!(
        full_rounds,
        3,
        "at 0, 10 and 20 minutes: {:?}",
        spy.rounds().len()
    );
    let each = reads.lock().unwrap().values().copied().max().unwrap_or(0);
    assert_eq!(each, 3, "each folder read once a round");
    drop(run.app);
    drop(project.dir);
}

/// Each repo's head in the model, by its name, as it would be assembled now.
fn heads(run: &Running) -> BTreeMap<String, Option<purlis_core::reposmodel::RepoHead>> {
    crate::reposmodel::assembled(run.held.sweeper_seen().as_ref())
        .workspaces
        .iter()
        .flat_map(|ws| &ws.repos)
        .map(|repo| (repo.repo.clone(), repo.head.clone()))
        .collect()
}

/// **The repo head reads as Changes does** (M1, R-299; D15.1, C74): on the same fixture, each
/// repo's `ahead`, `behind`, `checks` and `uncommitted` equal what Changes reads through
/// `panels::repo_states`, read on the sweeper's thread only while a window holds the view open;
/// closed, no head is kept, and none is read (the closed view's zero is
/// `with_no_repos_view_open_the_model_starts_no_status`'s).
#[test]
fn the_repo_head_reads_as_changes_does() {
    let project = two_repos(1, 1);
    let alpha = project.root.join("workspaces/alpha");
    // `api` tracks an origin it is two commits ahead of and one behind, with one file changed
    // and one untracked; `web` tracks nothing and is clean.
    let origin = project.dir.path().join("origin.git");
    super::git(
        project.dir.path(),
        &["init", "-q", "--bare", "-b", "main", "origin.git"],
    );
    let api = alpha.join("api");
    super::git(
        &api,
        &["remote", "add", "origin", &origin.display().to_string()],
    );
    super::git(&api, &["push", "-q", "-u", "origin", "main"]);
    let other = project.dir.path().join("other");
    super::git(
        project.dir.path(),
        &["clone", "-q", &origin.display().to_string(), "other"],
    );
    std::fs::write(other.join("theirs.txt"), "theirs\n").unwrap();
    super::git(&other, &["add", "theirs.txt"]);
    super::git(&other, &["commit", "-q", "-m", "theirs"]);
    super::git(&other, &["push", "-q", "origin", "main"]);
    for n in 0..2 {
        std::fs::write(api.join(format!("mine{n}.txt")), "mine\n").unwrap();
        super::git(&api, &["add", "."]);
        super::git(&api, &["commit", "-q", "-m", "mine"]);
    }
    super::git(&api, &["fetch", "-q", "origin"]);
    std::fs::write(api.join("README.md"), "changed\n").unwrap();
    std::fs::write(api.join("new.txt"), "untracked\n").unwrap();

    let (cache, _) = a_cache(none);
    let spy = Spy::of(cache, None);
    let run = running(&project, &spy, "state");
    run.an_event();
    assert!(
        heads(&run).values().all(Option::is_none),
        "closed: no head is read: {:?}",
        heads(&run)
    );

    run.open_view();
    let changes = serde_json::to_value(
        // Changes' reader without the pools' and runners' branches, which read this machine's
        // store and add nothing to these four figures.
        crate::panels::states_of(&project.root, "alpha", None).expect("Changes reads the clones"),
    )
    .unwrap();
    let model = heads(&run);
    let read = changes["repos"].as_array().expect("Changes' repos");
    assert_eq!(read.len(), 2);
    for state in read {
        let name = state["name"].as_str().unwrap();
        let head = model[name]
            .clone()
            .unwrap_or_else(|| panic!("{name} has a head: {model:?}"));
        let n = |field: &str| u32::try_from(state[field].as_u64().unwrap()).unwrap();
        assert_eq!(head.ahead, n("ahead"), "{name}");
        assert_eq!(head.behind, n("behind"), "{name}");
        assert_eq!(head.uncommitted, n("tracked") + n("untracked"), "{name}");
        // Each CI state's reading is core's own test's (`Checks::of_ci`); this fixture records
        // none, so its checks say nothing.
        assert_eq!(state["ci"], serde_json::Value::Null, "{name}");
        assert_eq!(head.checks, purlis_core::reposmodel::Checks::None, "{name}");
        assert_eq!(
            Some(head.branch.as_str()),
            state["branch"].as_str(),
            "{name}"
        );
    }
    // The fixture says something: `api`'s figures are not zero.
    let api = model["api"].clone().unwrap();
    assert_eq!((api.ahead, api.behind, api.uncommitted), (2, 1, 2));

    // Closed again: no head is kept to be drawn when it opens again.
    run.close_view(Closed::ByTheView);
    run.an_event();
    assert!(
        heads(&run).values().all(Option::is_none),
        "{:?}",
        heads(&run)
    );
    drop(run.app);
    drop(project.dir);
}

/// **The repo head starts no forge refresh, and says its branch as one plain line** (M1, R-299,
/// D28.14): the sweeper asks it every round the view is open, so it reads git and the CI cache
/// and nothing more, where Changes' own listing may start a refresh; and a branch's name is
/// text anyone could write, said without what draws as nothing or turns the text around.
#[test]
fn the_repo_head_starts_no_forge_refresh_and_says_its_branch_plainly() {
    use std::os::unix::fs::PermissionsExt as _;
    let project = two_repos(1, 1);
    let web = project.root.join("workspaces/alpha/web");
    super::git(&web, &["checkout", "-q", "-b", "fix\u{202e}gnp.exe"]);
    let refreshing = purlis_core::glrefresh::lock(&project.root);

    // A branch named only with what draws as nothing keeps its head, said as unnamed.
    let api = project.root.join("workspaces/alpha/api");
    super::git(&api, &["checkout", "-q", "-b", "\u{202e}\u{2066}"]);

    let heads = crate::panels::repo_heads(&project.root, "alpha").expect("the clones are read");

    assert_eq!(heads["web"].branch, "fixgnp.exe");
    assert_eq!(heads["api"].branch, "(unnamed branch)");
    assert!(
        !refreshing.exists(),
        "no refresh started: {}",
        refreshing.display()
    );
    // The control: Changes' own listing, with a refresher to start, starts one here.
    let bin = project.dir.path().join("refresher");
    std::fs::write(&bin, "#!/bin/sh\nexit 0\n").unwrap();
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    crate::panels::states_of(&project.root, "alpha", Some(&bin)).expect("Changes reads");
    assert!(refreshing.exists(), "Changes' listing starts one");
    drop(project.dir);
}

/// What a repo head's readers may never call (M1, R-299): Changes' listing and its forge
/// refresh, a `gl-refresh` spawn, or the pools' and runners' reads, which read the machine's
/// store. The sweeper asks the heads every round the view is open, and a test build has no
/// refresher to start, so only the source can show none is reached.
const NOT_FROM_A_HEAD: [&str; 11] = [
    "refresh_if_it_is_due",
    "states_of",
    "repo_states",
    "maybe_spawn",
    "maybe_refresh_here",
    "gl-refresh",
    "glrefresh",
    "pools::",
    "runners::",
    "on_its_runner",
    "on_the_pools_it_left",
];

/// The body of `fn name` in `source`, without its comments: from its first `{` to the `}` that
/// closes it.
fn body_of(source: &str, name: &str) -> Option<String> {
    let at = source.find(&format!("fn {name}("))?;
    let open = at + source[at..].find('{')?;
    let mut depth = 0usize;
    for (i, c) in source[open..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    let body = &source[open..=open + i];
                    return Some(
                        body.lines()
                            .map(|line| line.split("//").next().unwrap_or(""))
                            .collect::<Vec<_>>()
                            .join("\n"),
                    );
                }
            }
            _ => {}
        }
    }
    None
}

/// Each of the head's readers, by name, with what it calls of [`NOT_FROM_A_HEAD`].
fn reached_from_a_head(source: &str) -> Vec<(String, &'static str)> {
    ["repo_heads", "heads_of", "clone_states"]
        .iter()
        .flat_map(|name| {
            let body = body_of(source, name).unwrap_or_else(|| panic!("panels.rs has fn {name}"));
            NOT_FROM_A_HEAD
                .iter()
                .filter(move |call| body.contains(**call))
                .map(move |call| ((*name).to_owned(), *call))
        })
        .collect()
}

/// **A repo head's readers call no forge refresh and read no pool or runner** (M1, R-299): the
/// bodies of `repo_heads`, `heads_of` and `clone_states` name none of [`NOT_FROM_A_HEAD`].
#[test]
fn a_repo_head_s_readers_call_no_refresh_and_no_pool_or_runner_read() {
    // The check itself: a planted call is seen, in each reader and through a comment's end.
    let planted = "fn repo_heads(root: &Path) -> X {\n    states_of(root, \"a\", None); // fine\n}\n\
                   fn heads_of() { purlis_core::pools::runs_on(); }\n\
                   fn clone_states() { let a = 1; // refresh_if_it_is_due\n }";
    assert_eq!(
        reached_from_a_head(planted),
        [
            ("repo_heads".to_owned(), "states_of"),
            ("heads_of".to_owned(), "pools::"),
        ]
    );

    let panels = include_str!("../../panels.rs");
    assert_eq!(reached_from_a_head(panels), []);
}

/// A running project whose plane wires ask rules no folder has, with a spy that reads the app's
/// own needs reader.
fn needing_a_layer() -> (Project, Arc<Spy>) {
    let project = two_repos(1, 1);
    std::fs::create_dir_all(project.root.join(".claude")).unwrap();
    std::fs::write(
        project.root.join(".claude/settings.json"),
        r#"{"permissions": {"deny": ["Bash(rm:*)"]}}"#,
    )
    .unwrap();
    let (cache, _) = a_cache(none);
    let spy = Arc::new(Spy {
        asks: Asks(cache, a_clock()),
        whole: None,
        rounds: Mutex::default(),
        whole_listings: Mutex::default(),
        reads_needs: true,
        needs_starts: Mutex::default(),
    });
    (project, spy)
}

/// **A folder's needs are read on every sweep, the view closed or open, and the reading starts
/// no process** (M2, R-287, D28.35): the badge is there to draw the person in while the view is
/// closed, so its needs cannot wait for the view. Only the StateCache's round, which runs git,
/// keeps M5's rule: none while closed. A view that closes keeps the needs read.
#[test]
fn a_folder_s_needs_are_read_on_every_sweep_and_the_reading_starts_no_process() {
    let (project, spy) = needing_a_layer();
    let run = running(&project, &spy, "state");
    let needs = || {
        run.held
            .sweeper_seen()
            .map(|seen| seen.needs)
            .unwrap_or_default()
    };
    run.an_event();
    let read = needs();
    assert_eq!(read.len(), 2, "closed: each listed folder: {read:?}");
    for (folder, read) in &read {
        assert!(
            read.plane_layers
                .iter()
                .any(|layer| layer == ".claude/settings.json")
                && read.folder_layers.is_empty(),
            "{folder:?} lacks the plane's ask rules: {read:?}"
        );
    }
    assert!(
        spy.rounds.lock().unwrap().is_empty(),
        "closed: no StateCache round"
    );
    let starts = spy.needs_starts.lock().unwrap().clone();
    assert!(
        !starts.is_empty() && starts.iter().all(|&n| n == 0),
        "{starts:?}"
    );

    run.open_view();
    run.close_view(Closed::ByTheView);
    run.an_event();
    assert_eq!(needs().len(), 2, "closed again: still read: {:?}", needs());
    drop(run.app);
    drop(project.dir);
}

/// **The badge counts with the view closed** (M2, R-293, D28.35): what the sweep read while no
/// window holds the view reaches the model's badge, which the glance carries to every window.
#[test]
fn the_badge_counts_what_needs_you_with_the_view_closed() {
    let (project, spy) = needing_a_layer();
    let run = running_judging(&project, &spy, "state", true);
    run.an_event();
    let model = crate::reposmodel::assembled(run.held.sweeper_seen().as_ref());
    assert_eq!(
        model.badge, 2,
        "both folders lack the layer: {:?}",
        model.workspaces
    );
    assert!(
        spy.rounds.lock().unwrap().is_empty(),
        "and no window held the view"
    );
    drop(run.app);
    drop(project.dir);
}
