// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Phase 1's tracer, end to end** (K1, #8136; design §13): a project is held over the mock
//! runtime, its sweeper reads every folder in `Mode::Propose` on the shared `VirtualClock`
//! with a forge that asks nothing, the model is assembled, its event (`ReposModelChanged`)
//! follows and `repos_model` answers; one timer tick later nothing has moved and nothing is
//! removed.
//!
//! What the window is sent is written to `app/src/ReposView.tracer.json`, which the window's
//! half (`ReposView.tracer.test.tsx`) draws in `ReposView` and checks field for field against
//! V3's typed fixture. When a change is meant to move it, run
//! `REPOSMODEL_SNAPSHOT_BLESS=1 cargo test -p purlis-app --lib tracer` and read its diff.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use purlis_core::reposmodel::changed::ReposModelChanged;
use purlis_core::reposmodel::{FolderState, ReadState, ReposModel};
use purlis_core::sweep::sweeper::{Limiter, Steps, WhoIsOpen};
use purlis_core::sweep::{Folder, Heard, Limits, Pending, Swept};

use super::{Open, Sent, a_live_chat, settled, the_chat};
use tauri::Manager;

use crate::planes::{PlaneId, Planes};
use crate::reposmodel::tests as model;

/// Where the window's half reads what the app sends.
const FIXTURE: &str = "../src/ReposView.tracer.json";

/// The plane's root as the fixture writes it, wherever the test's plane was.
const PLANE: &str = "/plane";

/// The three folders whose reading git never answers.
const SLOW: [&str; 3] = ["slow-1", "slow-2", "slow-3"];

fn git(dir: &Path, args: &[&str]) {
    let ran = purlis_core::forklock::output(
        std::process::Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.email=t@e.invalid", "-c", "user.name=t"])
            .args(["-c", "commit.gpgsign=false"])
            // A fixed time, so a commit's id, which a row shows (#8995), is the same each run.
            .env("GIT_AUTHOR_DATE", "2026-11-28T18:00:00Z")
            .env("GIT_COMMITTER_DATE", "2026-11-28T18:00:00Z")
            .args(args),
    )
    .expect("git runs");
    assert!(ran.status.success(), "git {args:?}: {ran:?}");
}

/// Where git says `repo`'s folder `piece` is.
fn folder(root: &Path, repo: &str, piece: &str) -> PathBuf {
    purlis_core::worktree::list(root, "alpha", repo)
        .expect("listed")
        .into_iter()
        .find(|found| found.piece == piece)
        .expect("the folder is listed")
        .path
}

/// Every folder of `alpha`'s two repos, by path, as git lists them.
fn on_disk(root: &Path) -> Vec<PathBuf> {
    ["api", "web"]
        .iter()
        .flat_map(|repo| purlis_core::worktree::list(root, "alpha", repo).expect("listed"))
        .filter(|found| found.path.is_dir())
        .map(|found| found.path)
        .collect()
}

/// **The tracer's project**: workspace `alpha`, two repos. `api` holds `on-base`, untouched;
/// `squashed`, whose commits its clone's `main` carries by a squash merge; and `held`, which an
/// open chat holds. `web` holds `dirty`, with work not committed, and the three [`SLOW`].
fn the_tracers_project() -> model::Project {
    let project = model::a_project_of(&[
        ("api", &["on-base", "squashed", "held"]),
        ("web", &["dirty", SLOW[0], SLOW[1], SLOW[2]]),
    ]);
    let root = &project.root;

    let squashed = folder(root, "api", "squashed");
    std::fs::write(squashed.join("lane.md"), "one\n").expect("written");
    git(&squashed, &["add", "lane.md"]);
    git(&squashed, &["commit", "-q", "-m", "one"]);
    let clone = root.join("workspaces/alpha/api");
    git(&clone, &["merge", "-q", "--squash", "squashed"]);
    git(&clone, &["commit", "-q", "-m", "squashed lane"]);

    std::fs::write(
        folder(root, "web", "dirty").join("notes.txt"),
        "not committed\n",
    )
    .expect("written");

    let live = a_live_chat().live.expect("live");
    purlis_core::piececlaim::take(
        root,
        &purlis_core::worktree::Located {
            workspace: "alpha".to_owned(),
            repo: "api".to_owned(),
            piece: "held".to_owned(),
        },
        &the_chat(),
        Some(&live),
        purlis_core::piececlaim::Act::Commit,
        jiff::Timestamp::from_second(1_764_000_100).expect("a time"),
    )
    .expect("the chat holds it");
    project
}

/// **A git that never answers [`SLOW`]'s readings**: the real steps, with those folders' answers
/// held back, as a `git status` that has not returned would hold them.
struct SlowGit {
    inner: Box<dyn Steps>,
}

impl SlowGit {
    fn answered(folder: &Folder) -> bool {
        !SLOW.contains(&folder.piece.as_str())
    }
}

impl Steps for SlowGit {
    fn sweep(
        &self,
        pending: &Pending,
        limiter: &Limiter,
        stopped: &(dyn Fn() -> bool + Sync),
        heard: &(dyn Fn(Heard) + Sync),
    ) -> Swept {
        self.inner
            .sweep(pending, limiter, stopped, &|one| match one {
                Heard::Read { ws, answers } => heard(Heard::Read {
                    ws,
                    answers: answers
                        .into_iter()
                        .filter(|(folder, _)| Self::answered(folder))
                        .collect(),
                }),
                other @ (Heard::Listed { .. } | Heard::Marks { .. }) => heard(other),
            })
    }
}

/// The project held on `clock`, its sweeper behind [`SlowGit`], its model following into
/// `sent`, the live chat open.
fn held_behind_a_slow_git(
    project: &model::Project,
    clock: &Arc<purlis_core::forge::budget::VirtualClock>,
    sent: &Sent,
) -> (Planes, PlaneId) {
    let open: Arc<dyn WhoIsOpen> = Arc::new(Open(Arc::new(Mutex::new(a_live_chat()))));
    let planes = Planes::telling(Arc::new(|_| {}), crate::Shipped::default(), None)
        .telling_sweeper(crate::sweeper::counted_wrapping_telling(
            Arc::clone(clock) as _,
            model::a_scope(),
            project.state.clone(),
            Some(open),
            Arc::new(|inner| Box::new(SlowGit { inner })),
            sent.sends(),
        ));
    let plane = planes.open(&project.root);
    (planes, plane)
}

/// `alpha`'s rows in `model`, as `(repo, piece, state)`.
fn rows(model: &ReposModel) -> Vec<(String, String, FolderState)> {
    model
        .workspaces
        .iter()
        .filter(|ws| ws.workspace == "alpha")
        .flat_map(|ws| &ws.repos)
        .flat_map(|repo| &repo.folders)
        .map(|row| {
            (
                row.repo.clone(),
                row.piece.clone().unwrap_or_default(),
                row.state.clone(),
            )
        })
        .collect()
}

/// **What the window is sent, as the fixture keeps it**: `repos_model`'s answer and every
/// `ReposModelChanged` event, each path under the plane's root written from [`PLANE`] with `/`.
fn the_fixture(root: &Path, answer: &ReposModel, events: &[ReposModelChanged]) -> String {
    let mut json = serde_json::json!({ "model": answer, "events": events });
    // The canonical root first: on macOS it is the other with `/private` before it, and on
    // Windows it is the other with `\\?\` before it.
    let canonical = std::fs::canonicalize(root).expect("the root is there");
    let roots = [canonical.as_path(), root].map(|at| at.display().to_string());
    planed(&mut json, &roots);
    let mut json = serde_json::to_string_pretty(&json).expect("it serializes");
    json.push('\n');
    json
}

/// Each string in `value` that is a path under one of `roots`, from [`PLANE`] instead.
fn planed(value: &mut serde_json::Value, roots: &[String]) {
    match value {
        serde_json::Value::String(text) => {
            if let Some(rest) = roots
                .iter()
                .find_map(|root| text.strip_prefix(root.as_str()))
            {
                *text = format!("{PLANE}{}", rest.replace('\\', "/"));
            }
        }
        serde_json::Value::Array(items) => items.iter_mut().for_each(|item| planed(item, roots)),
        serde_json::Value::Object(fields) => {
            fields.values_mut().for_each(|field| planed(field, roots));
        }
        _ => {}
    }
}

fn assert_fixture(now: &str) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(FIXTURE);
    if purlis_core::bless::var("REPOSMODEL_SNAPSHOT_BLESS").is_some() {
        std::fs::write(&path, now).expect("the fixture is written");
        return;
    }
    let was = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        was == now,
        "{} differs from what the app sends; when the change is meant, run \
         REPOSMODEL_SNAPSHOT_BLESS=1 cargo test -p purlis-app --lib tracer and read its diff",
        path.display()
    );
}

#[test]
fn the_tracer_runs_end_to_end_from_a_held_project_to_the_repos_view() {
    use purlis_core::sweep::{Because, Removal};
    let project = the_tracers_project();
    let before = on_disk(&project.root);
    assert_eq!(before.len(), 7, "{before:#?}");
    let (clock, sent) = (model::a_clock(), Sent::default());
    let (planes, plane) = held_behind_a_slow_git(&project, &clock, &sent);
    let held = planes.held(&plane).expect("held");

    // The open sweep: its listing, then the answers git gave. One event carries both.
    held.with_repos_events(|events| events.until_told(2))
        .expect("the model follows");
    held.with_repos_events(|events| settled(&clock, events))
        .expect("the model follows");
    let events = sent.of(&plane);
    assert_eq!(events.len(), 1, "{events:#?}");
    let first = &events[0];
    assert_eq!(first.generation, 1);
    let upserted: Vec<(String, String, FolderState)> = first
        .rows_upserted
        .iter()
        .map(|up| {
            (
                up.row.repo.clone(),
                up.row.piece.clone().unwrap_or_default(),
                up.row.state.clone(),
            )
        })
        .collect();
    let proposed = FolderState::Finished(Removal::Proposed(Because::NotChosenYet));
    let not_read = || FolderState::NotRead;
    let named =
        |repo: &str, piece: &str, state: FolderState| (repo.to_owned(), piece.to_owned(), state);
    // The held folder's state is read below; here, only that its row came.
    let held_state = upserted
        .iter()
        .find(|(_, piece, _)| piece == "held")
        .map_or(FolderState::NotRead, |(_, _, state)| state.clone());
    assert_eq!(
        upserted,
        [
            named("api", "held", held_state.clone()),
            named("api", "on-base", proposed.clone()),
            named("api", "squashed", proposed.clone()),
            named("web", "dirty", FolderState::Unfinished),
            named("web", SLOW[0], not_read()),
            named("web", SLOW[1], not_read()),
            named("web", SLOW[2], not_read()),
        ],
        "the open sweep's rows are in the first event: {first:#?}"
    );
    assert!(
        matches!(held_state, FolderState::Finished(Removal::Held { .. })),
        "the folder the open chat holds is Finished and held: {held_state:?}"
    );
    let alpha = first
        .head
        .workspaces
        .iter()
        .find(|ws| ws.workspace == "alpha")
        .expect("alpha");
    assert_eq!(alpha.read, ReadState::Reading { done: 4, of: 7 });

    // `repos_model` answers the same rows and the event's generation.
    let app = model::an_app(planes);
    let answer = model::asked(&app, &plane);
    assert_eq!(rows(&answer), upserted);
    assert_eq!(answer.generation, first.generation);

    // One timer tick: the timer alone starts no run, so nothing is run, told or sent.
    let planes = app.state::<Planes>();
    let held = planes.held(&plane).expect("held");
    let runs = held.sweeper_seen().map(|seen| seen.runs);
    // The emitter is idle, so only the sweeper waits on the clock, for its timer's due.
    let due = clock.waiting_for();
    assert_eq!(due.len(), 1, "only the sweeper waits on the clock: {due:?}");
    let timer = u64::try_from(Limits::default().timer.as_millis()).expect("ms");
    let mut begun = clock.waits_begun();
    clock.advance(timer);
    // Until the sweeper waits for its next due: done with this one, whatever else began a wait.
    while !clock.waiting_for().iter().any(|&at| at >= due[0] + timer) {
        begun += 1;
        clock.until_waiting(begun);
    }
    held.with_repos_events(|events| settled(&clock, events))
        .expect("the model follows");
    assert_eq!(held.sweeper_seen().map(|seen| seen.runs), runs);
    assert_eq!(
        sent.of(&plane).len(),
        1,
        "nothing moved, so nothing was sent"
    );
    let after = model::asked(&app, &plane);
    assert_eq!(after, answer, "the model is as it was");

    // Nothing was removed: every folder, by path, is where it was.
    assert_eq!(on_disk(&project.root), before);

    assert_fixture(&the_fixture(&project.root, &after, &sent.of(&plane)));
    drop(held);
    drop(app);
    drop(project.dir);
}
