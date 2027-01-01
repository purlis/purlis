// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A window that has fetched an ended chat's work asks its runner's host to let that folder go
//! (1.141, #10328): the host hands it to the binary with the project where it keeps it, and no
//! chat starts there until the binary has answered. Spoken over the session protocol on in-memory
//! links, with stand-in programs.

#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use purlis_host::standin::{Latch, StandIns};
use purlis_host::{ChatsHere, Clears, Compose, ConfinesNothing, HearsNothing, Hosting, ToCompose};
use purlis_session_protocol::auth::{Credentials, Scope};
use purlis_session_protocol::link;
use purlis_session_protocol::session::{
    self, Client, FetchedFolder, FolderCameTo, ProgramKind, StartProgram,
};
use purlis_terminal::session::Spec;
use tokio::io::duplex;

const PROJECT: &str = "01J9PRJCT00000000000000000";
const PATIENCE: Duration = Duration::from_secs(10);

static HELD: std::sync::LazyLock<Credentials> =
    std::sync::LazyLock::new(|| Credentials::mint().unwrap());

/// Starts every program in the one folder it names.
struct In(PathBuf);

impl Compose for In {
    fn compose(&self, starting: &ToCompose<'_>) -> Result<Spec, String> {
        let mut spec = Spec::new("/bin/echo", starting.size);
        spec.cwd = Some(self.0.clone());
        Ok(spec)
    }
}

/// What the binary was asked, and when it goes on: it holds the folder and answers that it went.
struct Removes {
    folder: PathBuf,
    asked: Mutex<mpsc::Sender<(PathBuf, FetchedFolder)>>,
    go: Mutex<mpsc::Receiver<()>>,
}

impl Clears for Removes {
    fn look(&self, _: &dyn ChatsHere) -> Duration {
        Duration::from_secs(3600)
    }

    fn fetched(&self, host: &dyn ChatsHere, project: &Path, asked: &FetchedFolder) -> FolderCameTo {
        let Some(_hold) = host.hold(&self.folder) else {
            return FolderCameTo::Kept {
                folder: "one".into(),
                why: "a chat is starting".into(),
            };
        };
        self.asked
            .lock()
            .unwrap()
            .send((project.to_owned(), asked.clone()))
            .unwrap();
        self.go.lock().unwrap().recv().unwrap();
        FolderCameTo::Gone {
            folder: "one".into(),
        }
    }
}

/// A runner's folders: its host's own, and a project copy with a branch folder in it.
struct Runner {
    dir: tempfile::TempDir,
    projects: PathBuf,
    folder: PathBuf,
}

impl Runner {
    fn new() -> Runner {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let projects = root.join("data/projects");
        let folder = projects
            .join(PROJECT)
            .join("workspaces/work/.worktrees/api/one");
        std::fs::create_dir_all(&folder).unwrap();
        let host = root.join("host");
        std::fs::create_dir(&host).unwrap();
        std::fs::set_permissions(&host, std::fs::Permissions::from_mode(0o700)).unwrap();
        Runner {
            dir,
            projects,
            folder,
        }
    }

    fn started(&self) -> Hosting {
        self.started_with(StandIns::default())
    }

    fn started_with(&self, programs: StandIns) -> Hosting {
        Hosting::kept(
            &self.dir.path().canonicalize().unwrap().join("host"),
            In(self.folder.clone()),
            programs,
            HearsNothing,
            ConfinesNothing,
        )
        .keeping_projects_in(self.projects.clone())
    }

    fn plane(&self) -> PathBuf {
        self.projects.join(PROJECT)
    }
}

async fn a_window(hosting: &Hosting, project: &Path) -> Arc<Client> {
    let (a, b) = duplex(256 * 1024);
    let (client, served) = tokio::join!(
        link::connect(
            a,
            session::speaks(),
            Scope::LocalUi,
            HELD.of(Scope::LocalUi)
        ),
        link::serve_any(b, session::speaks(), &HELD)
    );
    tokio::spawn(session::serve(served.unwrap(), hosting.clone(), None));
    let (window, _views, _events) = Client::new(client.unwrap());
    window
        .hold_project(PROJECT, project.to_str().unwrap())
        .await
        .expect("the project is held");
    Arc::new(window)
}

fn the_folder() -> FetchedFolder {
    FetchedFolder {
        workspace: "work".into(),
        repo: "api".into(),
        folder: Some("one".into()),
        but: None,
        branch: "one".into(),
        commit: "1".repeat(40),
    }
}

#[tokio::test]
async fn no_chat_starts_in_a_folder_until_what_becomes_of_it_is_known() {
    let runner = Runner::new();
    let (asked, asks) = mpsc::channel();
    let (go, waits) = mpsc::channel();
    let hosting = runner.started().clearing_with(Removes {
        folder: runner.folder.clone(),
        asked: Mutex::new(asked),
        go: Mutex::new(waits),
    });
    let window = a_window(&hosting, &runner.plane()).await;

    let request = {
        let window = Arc::clone(&window);
        tokio::spawn(async move { window.let_folder_go(PROJECT, the_folder()).await })
    };
    let heard = tokio::task::spawn_blocking(move || asks.recv_timeout(PATIENCE))
        .await
        .unwrap()
        .expect("the binary is asked");
    assert_eq!(heard, (runner.plane(), the_folder()));

    let starting = {
        let window = Arc::clone(&window);
        let mut chat = StartProgram::of(PROJECT, ProgramKind::Harness);
        chat.program = Some("01JDQ8Z2X5M3N4P6Q7R8S9T0VC".into());
        tokio::spawn(async move { window.start_program(chat).await })
    };
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!starting.is_finished(), "it started while the folder went");

    go.send(()).unwrap();
    let came = tokio::time::timeout(PATIENCE, request).await.unwrap();
    assert_eq!(
        came.unwrap().unwrap(),
        FolderCameTo::Gone {
            folder: "one".into()
        }
    );
    tokio::time::timeout(PATIENCE, starting)
        .await
        .expect("it starts once that is known")
        .unwrap()
        .expect("it starts");
}

#[tokio::test]
async fn a_host_that_removes_nothing_keeps_the_folder() {
    let runner = Runner::new();
    let hosting = runner.started();
    let window = a_window(&hosting, &runner.plane()).await;
    let came = window.let_folder_go(PROJECT, the_folder()).await.unwrap();
    assert!(matches!(came, FolderCameTo::Kept { .. }), "{came:?}");
    assert!(runner.folder.exists());
}

#[tokio::test]
async fn a_project_held_where_a_window_named_is_not_asked_about() {
    let runner = Runner::new();
    let (asked, asks) = mpsc::channel();
    let (_go, waits) = mpsc::channel();
    let hosting = runner.started().clearing_with(Removes {
        folder: runner.folder.clone(),
        asked: Mutex::new(asked),
        go: Mutex::new(waits),
    });
    let theirs = tempfile::tempdir().unwrap();
    let window = a_window(&hosting, &theirs.path().canonicalize().unwrap()).await;
    window
        .let_folder_go(PROJECT, the_folder())
        .await
        .expect_err("it is not a project this host keeps");
    assert!(asks.try_recv().is_err(), "the binary was asked");
}

/// Says who the host lists as closed and not gone, as it is asked for a folder.
struct SeesWhoLeaves(Mutex<mpsc::Sender<usize>>);

impl Clears for SeesWhoLeaves {
    fn look(&self, _: &dyn ChatsHere) -> Duration {
        Duration::from_secs(3600)
    }

    fn fetched(&self, host: &dyn ChatsHere, project: &Path, _: &FetchedFolder) -> FolderCameTo {
        host.wait_for_the_leaving(project);
        let leaving = host.leaving(project).len();
        self.0.lock().unwrap().send(leaving).unwrap();
        FolderCameTo::Gone {
            folder: "one".into(),
        }
    }
}

/// A chat is off the list of those open as it is closed, and its program may write until it ends.
#[tokio::test]
async fn a_closed_chat_is_waited_for_until_its_program_has_gone() {
    let runner = Runner::new();
    let (saw, sees) = mpsc::channel();
    let programs = StandIns::default();
    let hosting = runner
        .started_with(programs.clone())
        .clearing_with(SeesWhoLeaves(Mutex::new(saw)));
    let window = a_window(&hosting, &runner.plane()).await;
    let mut chat = StartProgram::of(PROJECT, ProgramKind::Harness);
    chat.program = Some("01JDQ8Z2X5M3N4P6Q7R8S9T0VC".into());
    let chat = window.start_program(chat).await.unwrap();
    let ends = Latch::default();
    programs.last().seen().stop_waits = Some(ends.clone());

    window.close(&chat).await.unwrap();
    assert!(hosting.open(&runner.plane()).is_empty());
    let leaving: Vec<_> = hosting
        .leaving(&runner.plane())
        .into_iter()
        .map(|one| one.cwd)
        .collect();
    assert_eq!(leaving, [Some(runner.folder.clone())]);
    let request = {
        let window = Arc::clone(&window);
        tokio::spawn(async move { window.let_folder_go(PROJECT, the_folder()).await })
    };
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(sees.try_recv().is_err(), "its program has not gone");

    ends.open();
    tokio::time::timeout(PATIENCE, request)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(sees.try_recv(), Ok(0));
}
