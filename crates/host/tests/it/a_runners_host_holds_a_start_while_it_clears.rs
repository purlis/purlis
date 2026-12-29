// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! What a runner's host tells whoever clears its chats' build outputs (#10748): which chats their
//! desktop closed, still known by the host after it; who is open; and a hold no chat starts
//! through. It looks as it starts, with nobody linked. Spoken over the session protocol on
//! in-memory links, with stand-in programs.

#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use purlis_host::standin::StandIns;
use purlis_host::{
    ChatsHere, Clears, Compose, ConfinesNothing, HearsNothing, Hosting, Place, ToCompose, serve,
};
use purlis_session_protocol::auth::{Credentials, Scope};
use purlis_session_protocol::link;
use purlis_session_protocol::session::{self, Client, Exit, ProgramKind, StartProgram};
use purlis_terminal::session::Spec;
use tokio::io::duplex;

const PROJECT: &str = "01J9PRJCT00000000000000000";
const CHAT: &str = "01JDQ8Z2X5M3N4P6Q7R8S9T0VC";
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

/// A runner's folders: its host's own, and a project copy with a branch folder in it.
struct Runner {
    _dir: tempfile::TempDir,
    host: PathBuf,
    projects: PathBuf,
    folder: PathBuf,
}

impl Runner {
    fn new() -> Runner {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let (host, projects) = (root.join("host"), root.join("data/projects"));
        let folder = projects
            .join(PROJECT)
            .join("workspaces/work/.worktrees/api/one");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::create_dir(&host).unwrap();
        std::fs::set_permissions(&host, std::fs::Permissions::from_mode(0o700)).unwrap();
        Runner {
            _dir: dir,
            host,
            projects,
            folder,
        }
    }

    fn started(&self, cwd: &Path) -> Hosting {
        self.running(cwd, StandIns::default())
    }

    fn running(&self, cwd: &Path, programs: StandIns) -> Hosting {
        Hosting::kept(
            &self.host,
            In(cwd.to_owned()),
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

fn a_chat(id: &str) -> StartProgram {
    let mut start = StartProgram::of(PROJECT, ProgramKind::Harness);
    start.program = Some(id.to_owned());
    start
}

/// Each chat the host knows, and whether it ended.
fn known(hosting: &Hosting) -> Vec<(String, bool)> {
    let mut known: Vec<_> = ChatsHere::known(hosting)
        .into_iter()
        .map(|one| (one.chat, one.ended))
        .collect();
    known.sort();
    known
}

#[tokio::test]
async fn a_chat_its_desktop_closed_is_known_as_ended_and_a_hibernated_one_is_not() {
    let runner = Runner::new();
    let hosting = runner.started(&runner.folder);
    let window = a_window(&hosting, &runner.plane()).await;
    for id in ["closed", "hibernated", "open"] {
        window.start_program(a_chat(id)).await.expect("it starts");
    }
    window.close("closed").await.expect("closed");
    window.hibernate("hibernated").await.expect("hibernated");

    let expected = [
        ("closed".to_owned(), true),
        ("hibernated".to_owned(), false),
        ("open".to_owned(), false),
    ];
    assert_eq!(known(&hosting), expected);
    let open = ChatsHere::open(&hosting, &runner.plane());
    assert_eq!(open.len(), 1, "{open:?}");
    assert_eq!(open[0].id.as_deref(), Some("open"));
    assert_eq!(open[0].cwd.as_deref(), Some(runner.folder.as_path()));

    // The next host still knows, and is told of the one whose chat is closed only now.
    let next = runner.started(&runner.folder);
    assert_eq!(known(&next), expected);
    let window = a_window(&next, &runner.plane()).await;
    let _ = window.close("hibernated").await;
    assert!(known(&next).contains(&("hibernated".to_owned(), true)));
}

#[tokio::test]
async fn a_chat_whose_program_exited_is_not_open_and_has_not_ended() {
    let runner = Runner::new();
    let programs = StandIns::default();
    let hosting = runner.running(&runner.folder, programs.clone());
    let window = a_window(&hosting, &runner.plane()).await;
    window.start_program(a_chat(CHAT)).await.expect("it starts");
    assert_eq!(ChatsHere::open(&hosting, &runner.plane()).len(), 1);

    programs.last().ends(Exit::Code(0));

    let gone = tokio::time::timeout(PATIENCE, async {
        while !ChatsHere::open(&hosting, &runner.plane()).is_empty() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    });
    gone.await.expect("it works no more");
    assert_eq!(known(&hosting), [(CHAT.to_owned(), false)]);
}

#[tokio::test]
async fn a_chat_of_a_project_elsewhere_on_the_machine_is_not_noted() {
    let runner = Runner::new();
    let theirs = tempfile::tempdir().unwrap();
    let hosting = runner.started(theirs.path());
    let window = a_window(&hosting, theirs.path()).await;
    window.start_program(a_chat(CHAT)).await.expect("it starts");
    window.close(CHAT).await.expect("closed");
    assert!(known(&hosting).is_empty());
}

#[tokio::test]
async fn a_start_waits_while_its_folder_is_held_and_is_open_once_it_is_let_go() {
    let runner = Runner::new();
    let hosting = runner.started(&runner.folder);
    let window = a_window(&hosting, &runner.plane()).await;

    let hold = ChatsHere::hold(&hosting, &runner.folder).expect("nobody is starting there");
    let starting = {
        let window = Arc::clone(&window);
        tokio::spawn(async move { window.start_program(a_chat(CHAT)).await })
    };
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!starting.is_finished(), "it started through the hold");
    assert!(ChatsHere::open(&hosting, &runner.plane()).is_empty());

    drop(hold);
    tokio::time::timeout(PATIENCE, starting)
        .await
        .expect("it starts once the folder is let go")
        .unwrap()
        .expect("it starts");
    assert_eq!(ChatsHere::open(&hosting, &runner.plane()).len(), 1);
    assert!(
        ChatsHere::hold(&hosting, &runner.folder).is_some(),
        "a chat that has started is listed, and holds no other back"
    );
}

/// Says each look on, with the projects folder it was given.
struct Says(Mutex<mpsc::Sender<Option<PathBuf>>>);

impl Clears for Says {
    fn look(&self, host: &dyn ChatsHere) -> Duration {
        let _ = self.0.lock().unwrap().send(host.projects());
        Duration::from_millis(10)
    }
}

#[tokio::test]
async fn a_host_looks_as_it_starts_and_again_with_nobody_linked() {
    let runner = Runner::new();
    let (says, looks) = mpsc::channel();
    let hosting = runner
        .started(&runner.folder)
        .clearing_with(Says(Mutex::new(says)));
    // A socket's path is short, so it has a folder of its own.
    let sockets = tempfile::Builder::new().prefix("h").tempdir().unwrap();
    let place = Place::at(sockets.path().join("run/s.sock"), runner.host.clone());
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let serving = tokio::spawn(async move {
        serve(&place, None, hosting, || {}, async {
            let _ = stopped.await;
        })
        .await
    });
    let twice = tokio::task::spawn_blocking(move || {
        let each = [looks.recv_timeout(PATIENCE), looks.recv_timeout(PATIENCE)];
        (each, looks)
    });
    let (each, looks) = twice.await.unwrap();
    let projects = Some(runner.projects.clone());
    assert_eq!(each, [Ok(projects.clone()), Ok(projects)]);
    stop.send(()).unwrap();
    serving.await.unwrap().expect("it served");
    // It ends with its host: the thread, and what it says on, are gone.
    let ended = tokio::task::spawn_blocking(move || {
        loop {
            match looks.recv_timeout(PATIENCE) {
                Ok(_) => {}
                Err(why) => return why,
            }
        }
    });
    assert_eq!(ended.await.unwrap(), mpsc::RecvTimeoutError::Disconnected);
}
