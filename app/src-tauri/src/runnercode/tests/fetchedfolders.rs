// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! What the window asks a pool's runner about the folders of ended tasks (#10328), and what it
//! does with each answer. The runner's own judging is the core's, tested there; here it answers
//! what a test says, over the window's real link.

use std::path::Path;
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use purlis_host::{ChatsHere, Clears};
use purlis_session_protocol::session::{self, FetchedFolder, FolderCameTo};
use purlis_session_protocol::version::Version;

use super::{Runs, World, committed, faults, git};
use crate::host::{Named, SessionHost};

/// Told as the runner is asked, and what it then waits for.
type Wait = (mpsc::Sender<()>, mpsc::Receiver<()>);

/// **What the runner was asked to let go of**, and what it answers: that it has no such folder,
/// unless a test says.
#[derive(Clone, Default)]
pub(super) struct Folders {
    asked: Arc<Mutex<Vec<FetchedFolder>>>,
    /// Told as it is asked, and then waited on.
    waits: Arc<Mutex<Option<Wait>>>,
    answers: Arc<Mutex<Option<FolderCameTo>>>,
}

impl Folders {
    fn asked(&self) -> Vec<FetchedFolder> {
        std::mem::take(&mut self.asked.lock().unwrap())
    }

    fn answers(&self, with: FolderCameTo) {
        *self.answers.lock().unwrap() = Some(with);
    }
}

impl Clears for Folders {
    fn look(&self, _: &dyn ChatsHere) -> Duration {
        Duration::from_secs(3600)
    }

    fn fetched(&self, _: &dyn ChatsHere, _: &Path, asked: &FetchedFolder) -> FolderCameTo {
        self.asked.lock().unwrap().push(asked.clone());
        // Let go of before the wait, so another ask meanwhile is answered.
        let waits = self.waits.lock().unwrap().take();
        if let Some((reached, go)) = waits {
            reached.send(()).unwrap();
            go.recv().unwrap();
        }
        let answers = self.answers.lock().unwrap().clone();
        answers.unwrap_or(FolderCameTo::NotThere {})
    }
}

const POOL: &str = "builds";
const TASK: &str = "fix-login";

/// A task's branch folder here, its branch at `tip`, on a pool.
struct Task {
    world: World,
    folder: std::path::PathBuf,
    tip: String,
}

impl Task {
    fn new() -> Task {
        Task::in_the(World::of_pool(POOL))
    }

    fn in_the(world: World) -> Task {
        let (folder, _) = world.a_branch_folder_beside_a_stale_main();
        let tip = git(&folder, &["rev-parse", "HEAD"]);
        Task { world, folder, tip }
    }

    /// `commit` is what the last fetch brought of the task's branch.
    fn fetched(&self, commit: &str) {
        git(
            &self.folder,
            &["update-ref", &format!("refs/remotes/{POOL}/{TASK}"), commit],
        );
    }

    /// Starts a chat in the task's folder. These worlds declare no harness, so what it comes to
    /// is said by the runner where nothing before stopped it.
    fn starts(&self) -> Result<(), String> {
        self.world
            .sessions
            .open_named(
                None,
                &Named {
                    workspace: Some("app".into()),
                    folder: Some(self.folder.clone()),
                    ..crate::hostedsessions::tests::by_its_names()
                },
                Default::default(),
                &|_| {},
            )
            .map(|_| ())
    }

    fn there(&self) -> std::path::PathBuf {
        self.world.kept().join("workspaces/app/web")
    }

    /// Whether the runner was sent the task's branch.
    fn was_sent(&self) -> bool {
        self.there().exists()
            && !git(
                &self.there(),
                &["for-each-ref", &format!("refs/heads/{TASK}")],
            )
            .is_empty()
    }

    fn named(&self, folder: Option<&str>, but: Option<&str>, commit: &str) -> FetchedFolder {
        FetchedFolder {
            workspace: "app".into(),
            repo: "web".into(),
            folder: folder.map(str::to_owned),
            but: but.map(str::to_owned),
            branch: TASK.into(),
            commit: commit.into(),
        }
    }

    fn after_a_fetch(&self) {
        self.world.sessions.let_fetched_folders_go("app", POOL);
    }
}

fn kept(folder: &str, why: &str) -> FolderCameTo {
    FolderCameTo::Kept {
        folder: folder.into(),
        why: why.into(),
    }
}

#[test]
fn a_start_asks_for_an_earlier_tasks_folder_before_it_sends_the_branch() {
    let task = Task::new();
    task.fetched(&task.tip);
    task.world.folders.answers(kept(
        "earlier-1a2b",
        "it holds files git ignores that are not a build's (`.env`)",
    ));

    let why = task.starts().expect_err("the branch is taken");

    for says in ["earlier-1a2b", TASK, "`.env`", "Start it on this computer"] {
        assert!(why.contains(says), "{why}");
    }
    assert_eq!(
        task.world.folders.asked(),
        [task.named(None, Some(TASK), &task.tip)]
    );
    assert!(!task.was_sent(), "asked before the code is taken");
}

#[test]
fn a_start_goes_on_once_the_earlier_folder_is_gone_and_sends_the_branch() {
    let task = Task::new();
    task.fetched(&task.tip);
    task.world.folders.answers(FolderCameTo::Gone {
        folder: "earlier-1a2b".into(),
    });

    let _ = task.starts();

    assert_eq!(
        git(&task.there(), &["rev-parse", &format!("refs/heads/{TASK}")]),
        task.tip
    );
}

/// The new task starts from this machine's own branch: commits another branch here has are not
/// on it, and the earlier folder is the only place that branch has them.
#[test]
fn a_start_on_a_branch_that_lacks_the_fetched_commits_asks_for_no_folder_at_them() {
    let task = Task::new();
    git(&task.folder, &["checkout", "-q", "-b", "rescued"]);
    let work = committed(&task.folder, "more.rs", "fn more() {}\n");
    git(&task.folder, &["checkout", "-q", TASK]);
    task.fetched(&work);
    task.world
        .folders
        .answers(kept("earlier-1a2b", "its branch holds commits not fetched"));

    let why = task.starts().expect_err("the folder stays");

    assert!(
        why.contains("your own branch fix-login does not have them"),
        "{why}"
    );
    assert_eq!(
        task.world.folders.asked(),
        [task.named(None, Some(TASK), &task.tip)],
        "named at this machine's own commit, so a folder at the other stays"
    );
    assert!(!task.was_sent());
}

/// The runner never moves a branch that is checked out, so the task's own folder there would
/// start it on the older commit.
#[test]
fn a_start_past_what_was_fetched_asks_for_the_tasks_own_folder_too() {
    let task = Task::new();
    task.fetched(&task.tip);
    committed(&task.folder, "more.rs", "fn more() {}\n");

    let _ = task.starts();

    assert_eq!(
        task.world.folders.asked(),
        [task.named(None, None, &task.tip)]
    );
}

#[test]
fn a_fetch_that_settled_asks_for_each_branch_it_brought_once() {
    let task = Task::new();
    task.fetched(&task.tip);

    task.after_a_fetch();
    // It has none of that name there, and may have the branch in another.
    assert_eq!(
        task.world.folders.asked(),
        [
            task.named(Some(TASK), None, &task.tip),
            task.named(None, None, &task.tip)
        ]
    );
    task.world
        .folders
        .answers(kept(TASK, "a chat is open in it"));
    task.after_a_fetch();
    assert_eq!(task.world.folders.asked(), [], "not at every fetch");

    // The next chat on it ended.
    task.world.sessions.chat_ended_on(POOL);
    task.after_a_fetch();
    assert_eq!(task.world.folders.asked().len(), 1);

    let more = committed(&task.folder, "more.rs", "fn more() {}\n");
    task.fetched(&more);
    task.after_a_fetch();
    assert_eq!(
        task.world.folders.asked(),
        [task.named(Some(TASK), None, &more)]
    );
}

/// A fetch asks while a chat is open in the folder, and the chat ends before that is answered.
#[test]
fn an_answer_from_before_a_chat_ended_is_asked_again() {
    let task = Task::new();
    task.fetched(&task.tip);
    task.world
        .folders
        .answers(kept(TASK, "a chat is open in it"));
    let (reached, at_it) = mpsc::channel();
    let (go, waits) = mpsc::channel();
    *task.world.folders.waits.lock().unwrap() = Some((reached, waits));

    std::thread::scope(|scope| {
        let fetch = scope.spawn(|| task.after_a_fetch());
        at_it
            .recv_timeout(Duration::from_secs(30))
            .expect("the runner is asked");
        task.world.sessions.chat_ended_on(POOL);
        go.send(()).unwrap();
        fetch.join().unwrap();
    });
    task.world.folders.asked();

    task.after_a_fetch();
    assert_eq!(task.world.folders.asked().len(), 1);
}

/// Between a start's ask and its chat, nobody works in the folder it will stand in.
#[test]
fn a_fetch_asks_for_no_folder_a_chat_is_starting_in() {
    let task = Task::new();
    task.fetched(&task.tip);
    let (reached, at_it) = mpsc::channel();
    let (go, waits) = mpsc::channel();
    *task.world.folders.waits.lock().unwrap() = Some((reached, waits));

    std::thread::scope(|scope| {
        let start = scope.spawn(|| task.starts());
        at_it
            .recv_timeout(Duration::from_secs(30))
            .expect("the runner is asked");
        task.after_a_fetch();
        go.send(()).unwrap();
        let _ = start.join().unwrap();
    });
    assert_eq!(
        task.world.folders.asked(),
        [task.named(None, Some(TASK), &task.tip)],
        "only the start asked"
    );

    task.after_a_fetch();
    assert!(!task.world.folders.asked().is_empty(), "the start is over");
}

#[test]
fn a_commit_only_the_pools_own_ref_has_is_never_named() {
    let task = Task::new();
    git(&task.folder, &["checkout", "-q", "--detach"]);
    let work = committed(&task.folder, "more.rs", "fn more() {}\n");
    git(&task.folder, &["checkout", "-q", TASK]);
    task.fetched(&work);

    task.after_a_fetch();

    assert_eq!(task.world.folders.asked(), []);
}

/// What the runner held is not what it holds once its branch is gone with the folder.
#[test]
fn a_folder_that_went_has_the_next_send_ask_what_the_runner_holds() {
    let task = Task::new();
    let _ = task.starts();
    let asked = task.world.taken.heads_asked();
    task.fetched(&task.tip);
    task.world.folders.answers(FolderCameTo::Gone {
        folder: TASK.into(),
    });

    task.after_a_fetch();
    let _ = task.starts();

    assert!(task.world.taken.heads_asked() > asked);
}

/// A runner from before the request keeps its folders, and nothing is said of it.
#[test]
fn a_runner_that_does_not_know_the_request_is_not_asked() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let older = Version {
        minor: session::LETS_FOLDERS_GO.minor - 1,
        ..session::LETS_FOLDERS_GO
    };
    let versions = faults::Versions {
        relay: older,
        peer: older,
    };
    let task = Task::in_the(World::on(Runs::Own(runtime), versions, Some(POOL)));
    task.fetched(&task.tip);
    task.world.folders.answers(kept("earlier-1a2b", "anything"));

    task.after_a_fetch();
    let came = task.starts();

    assert_eq!(task.world.folders.asked(), []);
    assert!(
        came.err()
            .is_none_or(|why| !why.contains("folder on the runner")),
        "the start is not stopped here"
    );
    assert!(task.was_sent());
}
