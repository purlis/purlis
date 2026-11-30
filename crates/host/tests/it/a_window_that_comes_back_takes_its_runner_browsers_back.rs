// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A runner's browsers survive a crash of the desktop's window** (#3380, spec #2008). A window
//! keeps a note of each browser beside it (session protocol 1.39, #2025), which it reads back as
//! it takes the browser back after a crash. A browser it relays to a runner keeps its note in the
//! desktop's relay (1.102): the relay keeps it for the window that named itself on the link,
//! never sends it on, and puts it into what the runner answers that window's next link to
//! `programs_of`. Another window is never answered it, and a note of a program the runner no
//! longer answers is let go of.
//!
//! Host A, the desktop's, is the relay; host B, the runner, is spoken to over the link between
//! hosts, which it serves as `remote-link`. Its browsers are stand-ins, so none of this needs an
//! engine.

#![cfg(unix)]

use std::sync::Arc;
use std::time::Duration;

use purlis_host::standin::{StandInBrowsers, StandIns};
use purlis_host::{ComposesNothing, Dial, Hosting, Relay};
use purlis_session_protocol::auth::{Credentials, Scope};
use purlis_session_protocol::browsing::Secret;
use purlis_session_protocol::hostlink::{self, Handshake, Identity, LinkKey, Liveness, Pinned};
use purlis_session_protocol::link::{self, Link};
use purlis_session_protocol::session::{
    self, Client, Command, HeldProgram, ProgramKind, ProgramNote, StartProgram,
};
use serde_json::json;
use tokio::io::duplex;

const PROJECT: &str = "01J9PRJCT00000000000000000";
/// The names two windows keep for their links to host A across their restarts (#2623).
const NAME: &str = "0123456789abcdef0123456789abcdef";
const ANOTHER_NAME: &str = "fedcba9876543210fedcba9876543210";

static HELD: std::sync::LazyLock<Credentials> =
    std::sync::LazyLock::new(|| Credentials::mint().unwrap());

fn identity(device: &str) -> Identity {
    Identity {
        device: device.into(),
        key: LinkKey::generate().unwrap(),
    }
}

/// A link between the hosts: host B serves it as `remote-link`.
async fn between_hosts(b: Hosting) -> Link {
    let (a_end, b_end) = duplex(4 << 20);
    let host_a = identity("01JA0DESKT0P00000000000000");
    let host_b = identity("01JB0RUNNER0000000000000000");
    let pinned = |identity: &Identity| Pinned {
        device: identity.device.clone(),
        key: identity.key.public(),
    };
    let peers = pinned(&host_a);
    let b_pinned = pinned(&host_b);
    tokio::spawn(async move {
        let answered = hostlink::answer(
            b_end,
            Handshake::THIS_BUILD,
            &host_b,
            &peers,
            Liveness::default(),
        )
        .await
        .unwrap();
        session::serve(answered.link, b, None).await
    });
    hostlink::connect(
        a_end,
        Handshake::THIS_BUILD,
        &host_a,
        &b_pinned,
        Liveness::default(),
    )
    .await
    .unwrap()
}

fn over_the_link(b: Hosting) -> Dial {
    Arc::new(move || {
        let b = b.clone();
        Box::pin(async move { Ok(between_hosts(b).await) })
    })
}

/// Host B, whose browsers are stand-ins; and host A, which relays to it.
struct Hosts {
    relay: Relay,
    runner: StandInBrowsers,
    _store: tempfile::TempDir,
    project: tempfile::TempDir,
}

fn hosts() -> Hosts {
    let store = tempfile::tempdir().unwrap();
    let runner = StandInBrowsers::in_folder(store.path().join("browsers"));
    let hosting =
        Hosting::running_with(ComposesNothing, StandIns::default()).with_browsers(runner.clone());
    Hosts {
        relay: Relay::new(over_the_link(hosting)),
        runner,
        _store: store,
        project: tempfile::tempdir().unwrap(),
    }
}

impl Hosts {
    /// A window's link to host A, named `name` and holding the project on the runner.
    async fn window(&self, name: &str) -> Client {
        self.window_speaking(name, session::speaks()).await
    }

    async fn window_speaking(
        &self,
        name: &str,
        speaks: purlis_session_protocol::version::Speaks,
    ) -> Client {
        let (a, b) = duplex(4 << 20);
        let (client, served) = tokio::join!(
            link::connect(a, speaks, Scope::LocalUi, HELD.of(Scope::LocalUi)),
            link::serve_any(b, session::speaks(), &HELD)
        );
        tokio::spawn(session::serve(served.unwrap(), self.relay.clone(), None));
        let (client, _views, _events) = Client::new(client.unwrap());
        client
            .call(Command::NameWindow {
                name: Secret::new(name.into()),
            })
            .await
            .expect("named");
        client
            .hold_project(PROJECT, self.project.path().to_str().unwrap())
            .await
            .expect("the runner holds the project");
        client
    }
}

fn a_note() -> ProgramNote {
    ProgramNote(json!({"owner": "chat", "chat": 3, "name": "browser-1"}))
}

/// The browsers `client` is answered.
async fn browsers_of(client: &Client) -> Vec<HeldProgram> {
    client
        .programs_of(PROJECT)
        .await
        .expect("answered")
        .into_iter()
        .filter(|program| program.kind == ProgramKind::Browser)
        .collect()
}

/// Ends `client`'s link, as a window that crashed ends it, and waits until host A has let go of
/// it.
async fn crashes(client: Client) {
    drop(client);
    tokio::time::sleep(Duration::from_millis(100)).await;
}

#[tokio::test]
async fn a_browser_on_the_runner_is_back_with_its_note_when_the_window_comes_back() {
    let hosts = hosts();
    let window = hosts.window(NAME).await;
    let program = window
        .start_program(StartProgram::of(PROJECT, ProgramKind::Browser))
        .await
        .expect("a browser starts on the runner");
    window
        .note_program(&program, a_note())
        .await
        .expect("host A keeps the note");

    crashes(window).await;
    let back = hosts.window(NAME).await;
    let browsers = browsers_of(&back).await;

    assert_eq!(browsers.len(), 1);
    assert_eq!(browsers[0].program, program);
    assert_eq!(browsers[0].note, Some(a_note()));
    assert!(browsers[0].exit.is_none(), "it still runs");
    assert_eq!(
        hosts.runner.started().len(),
        1,
        "it was never started again"
    );
}

#[tokio::test]
async fn the_last_note_the_window_sent_is_the_one_it_reads_back() {
    let hosts = hosts();
    let window = hosts.window(NAME).await;
    let program = window
        .start_program(StartProgram::of(PROJECT, ProgramKind::Browser))
        .await
        .unwrap();
    window.note_program(&program, a_note()).await.unwrap();
    let later = ProgramNote(json!({"owner": "theirs"}));
    window.note_program(&program, later.clone()).await.unwrap();

    crashes(window).await;
    let back = hosts.window(NAME).await;

    assert_eq!(browsers_of(&back).await[0].note, Some(later));
}

#[tokio::test]
async fn the_note_is_read_by_the_window_that_kept_it_and_by_no_other() {
    let hosts = hosts();
    let window = hosts.window(NAME).await;
    let program = window
        .start_program(StartProgram::of(PROJECT, ProgramKind::Browser))
        .await
        .unwrap();
    window.note_program(&program, a_note()).await.unwrap();
    let another = hosts.window(ANOTHER_NAME).await;

    // Another window's link that names the same program keeps nothing for this window.
    let _ = another
        .note_program(&program, ProgramNote(json!({"owner": "ending"})))
        .await;
    crashes(window).await;
    let back = hosts.window(NAME).await;

    assert!(
        browsers_of(&another).await.is_empty(),
        "another window is answered no browser of this one"
    );
    assert_eq!(browsers_of(&back).await[0].note, Some(a_note()));
}

#[tokio::test]
async fn a_note_past_its_bound_is_refused_and_the_one_before_is_kept() {
    let hosts = hosts();
    let window = hosts.window(NAME).await;
    let program = window
        .start_program(StartProgram::of(PROJECT, ProgramKind::Browser))
        .await
        .unwrap();
    window.note_program(&program, a_note()).await.unwrap();

    let too_large = ProgramNote(json!({"owner": "x".repeat(ProgramNote::MOST)}));
    let refused = window
        .note_program(&program, too_large)
        .await
        .expect_err("refused");

    assert_eq!(
        refused.refusal().map(|refusal| refusal.code.as_str()),
        Some(session::TOO_LARGE)
    );
    crashes(window).await;
    let back = hosts.window(NAME).await;
    assert_eq!(browsers_of(&back).await[0].note, Some(a_note()));
}

#[tokio::test]
async fn a_closed_browsers_note_is_let_go_of() {
    let hosts = hosts();
    let window = hosts.window(NAME).await;
    let program = window
        .start_program(StartProgram::of(PROJECT, ProgramKind::Browser))
        .await
        .unwrap();
    window.note_program(&program, a_note()).await.unwrap();

    window.close(&program).await.expect("closed on the runner");

    assert_eq!(hosts.relay.notes_kept(), 0);
}

#[tokio::test]
async fn a_browser_the_window_kept_no_note_of_comes_back_with_none() {
    let hosts = hosts();
    let window = hosts.window(NAME).await;
    window
        .start_program(StartProgram::of(PROJECT, ProgramKind::Browser))
        .await
        .unwrap();

    crashes(window).await;
    let back = hosts.window(NAME).await;
    let browsers = browsers_of(&back).await;

    assert_eq!(browsers.len(), 1);
    assert_eq!(
        browsers[0].note, None,
        "the window ends it: nothing says whose"
    );
}

#[tokio::test]
async fn host_a_keeps_at_most_1024_notes_letting_go_of_the_one_kept_longest() {
    let hosts = hosts();
    let window = hosts.window(NAME).await;
    let program = window
        .start_program(StartProgram::of(PROJECT, ProgramKind::Browser))
        .await
        .unwrap();
    window.note_program(&program, a_note()).await.unwrap();

    // Notes of programs host A cannot tell apart from the window's own: it keeps each.
    for n in 0..1024 {
        window
            .note_program(&format!("01J9GONE{n:018}"), a_note())
            .await
            .unwrap();
    }

    assert_eq!(hosts.relay.notes_kept(), 1024);
    crashes(window).await;
    let back = hosts.window(NAME).await;
    assert_eq!(
        browsers_of(&back).await[0].note,
        None,
        "the one kept longest went"
    );
}
