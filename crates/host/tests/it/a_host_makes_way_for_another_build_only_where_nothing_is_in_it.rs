// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A window that meets a session host of another build may ask it to make way for one of the
//! window's own (`stand_down`, 1.128, #10478; ADR 0068 §2). The host stops where nothing is in
//! it, and ends nothing for it otherwise: not a chat that runs, nor one whose end no window has
//! read, nor a project another window holds. The programs are stand-ins and the links in memory.

#![cfg(unix)]

use std::time::Duration;

use purlis_host::standin::StandIns;
use purlis_host::{Compose, Hosting, ToCompose};
use purlis_session_protocol::auth::{Credentials, Scope};
use purlis_session_protocol::link;
use purlis_session_protocol::session::{self, Client, Exit, ProgramKind, StartProgram};
use purlis_terminal::session::Spec;
use tokio::io::duplex;
use tokio::time::timeout;

const PROJECT: &str = "01J9PRJCT00000000000000000";
const PATIENCE: Duration = Duration::from_secs(5);

static HELD: std::sync::LazyLock<Credentials> =
    std::sync::LazyLock::new(|| Credentials::mint().unwrap());

struct Echo;

impl Compose for Echo {
    fn compose(&self, starting: &ToCompose<'_>) -> Result<Spec, String> {
        Ok(Spec::new("/bin/echo", starting.size))
    }
}

async fn a_window_of(hosting: &Hosting) -> Client {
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
    Client::new(client.unwrap()).0
}

/// Whether the host was told to stop.
async fn stops(hosting: &Hosting) -> bool {
    timeout(Duration::from_millis(200), hosting.until_it_quits())
        .await
        .is_ok()
}

fn refused_in_use(answer: Result<(), session::CallError>) {
    let why = answer.expect_err("the host goes on");
    assert_eq!(
        why.refusal().map(|refusal| refusal.code.as_str()),
        Some(session::IN_USE),
        "{why}"
    );
}

/// Asks until the host makes way: a link that went is let go of a moment later.
async fn makes_way_in_time(window: &Client) {
    timeout(PATIENCE, async {
        while window.stand_down().await.is_err() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the host makes way");
}

#[tokio::test]
async fn a_host_with_nothing_in_it_stops_for_a_window_that_asks() {
    let hosting = Hosting::new(Echo);
    let window = a_window_of(&hosting).await;
    assert!(!stops(&hosting).await, "nobody asked it yet");

    window.stand_down().await.expect("it makes way");

    assert!(stops(&hosting).await);
}

#[tokio::test]
async fn a_host_with_a_chat_running_and_no_window_holding_its_project_goes_on_with_it() {
    let project = tempfile::tempdir().unwrap();
    let runs = StandIns::default();
    let hosting = Hosting::running_with(Echo, runs.clone());
    let window = a_window_of(&hosting).await;
    window
        .hold_project(PROJECT, project.path().to_str().unwrap())
        .await
        .unwrap();
    window
        .start_program(StartProgram::of(PROJECT, ProgramKind::Harness))
        .await
        .unwrap();
    window.let_go_of_project(PROJECT).await.unwrap();

    refused_in_use(window.stand_down().await);

    assert!(!stops(&hosting).await);
    assert!(!runs.last().seen().stopped, "the chat runs on");
}

#[tokio::test]
async fn a_host_keeping_how_a_chat_ended_for_a_window_to_read_goes_on() {
    let project = tempfile::tempdir().unwrap();
    let runs = StandIns::default();
    let hosting = Hosting::running_with(Echo, runs.clone());
    let window = a_window_of(&hosting).await;
    window
        .hold_project(PROJECT, project.path().to_str().unwrap())
        .await
        .unwrap();
    window
        .start_program(StartProgram::of(PROJECT, ProgramKind::Harness))
        .await
        .unwrap();
    runs.last().ends(Exit::Code(1));
    window.let_go_of_project(PROJECT).await.unwrap();

    refused_in_use(window.stand_down().await);

    assert!(!stops(&hosting).await);
}

#[tokio::test]
async fn a_host_whose_project_another_window_holds_goes_on_until_that_one_lets_go() {
    let project = tempfile::tempdir().unwrap();
    let hosting = Hosting::new(Echo);
    let other = a_window_of(&hosting).await;
    other
        .hold_project(PROJECT, project.path().to_str().unwrap())
        .await
        .unwrap();
    let window = a_window_of(&hosting).await;

    refused_in_use(window.stand_down().await);
    assert!(!stops(&hosting).await);

    other.let_go_of_project(PROJECT).await.unwrap();
    makes_way_in_time(&window).await;
}

/// A start that arrives as the host makes way is refused, never run and then ended by it.
#[tokio::test]
async fn no_chat_starts_in_a_host_that_makes_way() {
    let project = tempfile::tempdir().unwrap();
    let hosting = Hosting::running_with(Echo, StandIns::default());
    let other = a_window_of(&hosting).await;
    let window = a_window_of(&hosting).await;
    window.stand_down().await.expect("it makes way");

    let held = other
        .hold_project(PROJECT, project.path().to_str().unwrap())
        .await;
    if held.is_ok() {
        assert!(
            other
                .start_program(StartProgram::of(PROJECT, ProgramKind::Harness))
                .await
                .is_err()
        );
    }
}
