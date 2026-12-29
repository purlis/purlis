// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A window whose start's answer was lost asks the host what it came to (1.135, #10845), by the
//! run it was to begin: whether it ran, and in which sandbox, past its end and its close; whether
//! nothing started; or that this host cannot say. Spoken to over the session protocol on
//! in-memory links, the programs stand-ins.

#![cfg(unix)]

use std::sync::{Arc, Mutex, mpsc};

use purlis_host::standin::StandIns;
use purlis_host::{Compose, Hosting, ToCompose};
use purlis_session_protocol::auth::{Credentials, Scope};
use purlis_session_protocol::link;
use purlis_session_protocol::session::{
    self, Answer, CallError, Client, Command, ProgramKind, RunSandbox, StartCameTo, StartProgram,
};
use purlis_terminal::session::Spec;
use tokio::io::duplex;

const PROJECT: &str = "01J9PRJCT00000000000000000";

static HELD: std::sync::LazyLock<Credentials> =
    std::sync::LazyLock::new(|| Credentials::mint().unwrap());

/// Composes every start in landlock, but the one for profile `refused`, which it refuses, and the
/// one for `waits`, which it holds until it is told to go on.
struct InLandlock {
    waits: Mutex<mpsc::Receiver<()>>,
    /// Told as a start for `waits` is held.
    holds: tokio::sync::mpsc::UnboundedSender<()>,
}

/// A test's end of what [`InLandlock`] holds.
struct Holding {
    go_on: mpsc::Sender<()>,
    held: tokio::sync::mpsc::UnboundedReceiver<()>,
}

impl Compose for InLandlock {
    fn compose(&self, starting: &ToCompose<'_>) -> Result<Spec, String> {
        match starting.start.profile.as_deref() {
            Some("refused") => return Err("there is no such profile".into()),
            Some("waits") => {
                self.holds.send(()).unwrap();
                self.waits.lock().unwrap().recv().unwrap();
            }
            _ => {}
        }
        Ok(Spec::new("/bin/echo", starting.size))
    }

    fn sandbox_of(&self, _spec: &Spec, _confined: bool) -> RunSandbox {
        RunSandbox::By("landlock".into())
    }
}

/// A window on a host of its own that holds the project, and what lets a held start go on.
async fn a_window() -> (Arc<Client>, Holding, tempfile::TempDir) {
    let (go_on, waits) = mpsc::channel();
    let (holds, held) = tokio::sync::mpsc::unbounded_channel();
    let hosting = Hosting::running_with(
        InLandlock {
            waits: Mutex::new(waits),
            holds,
        },
        StandIns::default(),
    );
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
    tokio::spawn(session::serve(served.unwrap(), hosting, None));
    let (client, _views, _events) = Client::new(client.unwrap());
    let project = tempfile::tempdir().unwrap();
    client
        .hold_project(PROJECT, project.path().to_str().unwrap())
        .await
        .expect("the project is held");
    (Arc::new(client), Holding { go_on, held }, project)
}

fn a_start(run: &str, profile: Option<&str>) -> StartProgram {
    StartProgram {
        run: Some(run.into()),
        profile: profile.map(str::to_owned),
        ..StartProgram::of(PROJECT, ProgramKind::Harness)
    }
}

async fn host_of(window: &Client) -> String {
    match window.call(Command::WhichHost).await {
        Ok(Answer::ThisHost { host }) => host,
        other => panic!("{other:?}"),
    }
}

/// What the host `window` is on says of `run`, and the name it says it under.
async fn said_by(window: &Client, run: &str) -> (String, StartCameTo) {
    let asked = Command::StartCameTo {
        project: PROJECT.into(),
        run: run.into(),
    };
    match window.call(asked).await {
        Ok(Answer::StartCameTo { host, came_to }) => (host, came_to),
        other => panic!("{other:?}"),
    }
}

async fn came_to(window: &Client, run: &str) -> StartCameTo {
    said_by(window, run).await.1
}

/// `programs_of` no longer lists it, and it ran all the same.
#[tokio::test]
async fn a_start_that_ran_is_said_with_its_sandbox_even_once_it_is_closed() {
    let (window, _holding, _project) = a_window().await;
    let program = window.start_program(a_start("R1", None)).await.unwrap();
    window.close(&program).await.unwrap();
    assert!(window.programs_of(PROJECT).await.unwrap().is_empty());

    assert_eq!(
        came_to(&window, "R1").await,
        StartCameTo::Ran {
            sandbox: RunSandbox::By("landlock".into())
        }
    );
}

#[tokio::test]
async fn a_start_the_host_refused_started_nothing() {
    let (window, _holding, _project) = a_window().await;
    window
        .start_program(a_start("R1", Some("refused")))
        .await
        .expect_err("it is refused");
    assert_eq!(came_to(&window, "R1").await, StartCameTo::Nothing {});
}

#[tokio::test]
async fn a_start_still_under_way_is_said_to_be() {
    let (window, mut holding, _project) = a_window().await;
    let starting = tokio::spawn({
        let window = Arc::clone(&window);
        async move { window.start_program(a_start("R1", Some("waits"))).await }
    });
    // Asked before the start is taken up, the host would close it off.
    holding.held.recv().await.unwrap();
    assert_eq!(came_to(&window, "R1").await, StartCameTo::Starting {});
    holding.go_on.send(()).unwrap();
    starting.await.unwrap().expect("it starts");
}

/// The answer would be worth nothing if the start could still come after it.
#[tokio::test]
async fn a_start_that_never_came_started_nothing_and_is_refused_if_it_comes_after() {
    let (window, _holding, _project) = a_window().await;
    assert_eq!(came_to(&window, "R1").await, StartCameTo::Nothing {});
    let refused = window
        .start_program(a_start("R1", None))
        .await
        .expect_err("it came too late");
    assert!(
        matches!(&refused, CallError::Refused(why) if why.code == session::NOT_STARTED),
        "{refused:?}"
    );
    window
        .start_program(a_start("R2", None))
        .await
        .expect("another run starts");
}

/// The window tells the host it asked before a start from one that took its place by that name.
#[tokio::test]
async fn each_answer_names_the_host_that_gives_it() {
    let (window, _holding, _project) = a_window().await;
    let (another, _other_holding, _other_project) = a_window().await;
    let host = host_of(&window).await;
    assert_eq!(said_by(&window, "R1").await.0, host);
    assert_eq!(host_of(&window).await, host, "the same while it runs");
    assert_ne!(said_by(&another, "R1").await.0, host);
}
