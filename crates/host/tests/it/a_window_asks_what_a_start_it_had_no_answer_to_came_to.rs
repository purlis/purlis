// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A window whose start's answer was lost asks the host what it came to (1.134, #10845), by the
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
}

impl Compose for InLandlock {
    fn compose(&self, starting: &ToCompose<'_>) -> Result<Spec, String> {
        match starting.start.profile.as_deref() {
            Some("refused") => return Err("there is no such profile".into()),
            Some("waits") => self.waits.lock().unwrap().recv().unwrap(),
            _ => {}
        }
        Ok(Spec::new("/bin/echo", starting.size))
    }

    fn sandbox_of(&self, _spec: &Spec, _confined: bool) -> RunSandbox {
        RunSandbox::By("landlock".into())
    }
}

/// A window on a host of its own that holds the project, and what lets a held start go on.
async fn a_window() -> (Arc<Client>, mpsc::Sender<()>, tempfile::TempDir) {
    let (go_on, waits) = mpsc::channel();
    let hosting = Hosting::running_with(
        InLandlock {
            waits: Mutex::new(waits),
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
    (Arc::new(client), go_on, project)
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

async fn came_to(window: &Client, run: &str, host: Option<&str>) -> StartCameTo {
    let asked = Command::StartCameTo {
        project: PROJECT.into(),
        run: run.into(),
        host: host.map(str::to_owned),
    };
    match window.call(asked).await {
        Ok(Answer::StartCameTo(came_to)) => came_to,
        other => panic!("{other:?}"),
    }
}

/// `programs_of` no longer lists it, and it ran all the same.
#[tokio::test]
async fn a_start_that_ran_is_said_with_its_sandbox_even_once_it_is_closed() {
    let (window, _go_on, _project) = a_window().await;
    let program = window.start_program(a_start("R1", None)).await.unwrap();
    window.close(&program).await.unwrap();
    assert!(window.programs_of(PROJECT).await.unwrap().is_empty());

    assert_eq!(
        came_to(&window, "R1", None).await,
        StartCameTo::Ran {
            sandbox: RunSandbox::By("landlock".into())
        }
    );
}

#[tokio::test]
async fn a_start_the_host_refused_started_nothing() {
    let (window, _go_on, _project) = a_window().await;
    window
        .start_program(a_start("R1", Some("refused")))
        .await
        .expect_err("it is refused");
    assert_eq!(came_to(&window, "R1", None).await, StartCameTo::Nothing {});
}

#[tokio::test]
async fn a_start_still_under_way_is_said_to_be() {
    let (window, go_on, _project) = a_window().await;
    let starting = tokio::spawn({
        let window = Arc::clone(&window);
        async move { window.start_program(a_start("R1", Some("waits"))).await }
    });
    let host = host_of(&window).await;
    // The start may not have been taken up yet: asked with no host named, that is not known.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while came_to(&window, "R1", None).await != (StartCameTo::Starting {}) {
        assert!(std::time::Instant::now() < deadline, "it never began");
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    assert_eq!(
        came_to(&window, "R1", Some(&host)).await,
        StartCameTo::Starting {}
    );
    go_on.send(()).unwrap();
    starting.await.unwrap().expect("it starts");
}

/// The answer would be worth nothing if the start could still come after it.
#[tokio::test]
async fn a_start_that_never_came_started_nothing_and_is_refused_if_it_comes_after() {
    let (window, _go_on, _project) = a_window().await;
    let host = host_of(&window).await;
    assert_eq!(
        came_to(&window, "R1", Some(&host)).await,
        StartCameTo::Nothing {}
    );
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

/// The host before this one may have run it, so this one closes nothing off either.
#[tokio::test]
async fn a_start_sent_to_another_host_is_not_known() {
    let (window, _go_on, _project) = a_window().await;
    let (another, _other_go_on, _other_project) = a_window().await;
    let before = host_of(&another).await;
    assert_ne!(before, host_of(&window).await);
    for host in [Some(before.as_str()), None] {
        assert_eq!(came_to(&window, "R1", host).await, StartCameTo::NotKnown {});
    }
    window
        .start_program(a_start("R1", None))
        .await
        .expect("nothing was closed off");
}
