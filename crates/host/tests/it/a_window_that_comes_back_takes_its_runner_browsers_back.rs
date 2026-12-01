// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A runner's browsers survive a crash of the desktop's window** (#3380, spec #2008). A window
//! keeps a note of each browser beside it (session protocol 1.39, #2025), which it reads back as
//! it takes the browser back after a crash. A browser it relays to a runner keeps its note in the
//! desktop's host (1.102): kept for the window that named itself on the link, never sent on, and
//! put into what the runner answers that window's next link to `programs_of`, whichever relay
//! carries that link. Notes come only from the relay the window wrote them to. Another window is
//! never answered one, and a note of a program closed, stopped or ended is let go of.
//!
//! Host A, the desktop's, routes each window link as its socket does (`Routed`), relaying one
//! that asks `relay_to` to host B, the runner, over the link between hosts, which host B serves
//! as `remote-link`. Its browsers are stand-ins, so none of this needs an engine.

#![cfg(unix)]

use std::sync::Arc;
use std::time::Duration;

use futures::future::BoxFuture;
use purlis_host::standin::{StandInBrowsers, StandIns};
use purlis_host::{ComposesNothing, Hosting, Keep, Routed};
use purlis_session_protocol::auth::{Credentials, Scope};
use purlis_session_protocol::browsing::Secret;
use purlis_session_protocol::hostlink::{
    self, Connector, Handshake, Identity, LinkKey, Liveness, Pinned,
};
use purlis_session_protocol::link;
use purlis_session_protocol::session::{
    self, Answer, Client, Command, HeldProgram, Peer, ProgramKind, ProgramNote, Pushed, Refusal,
    Since, StartProgram,
};
use serde_json::json;
use tokio::io::{DuplexStream, duplex};

const PROJECT: &str = "01J9PRJCT00000000000000000";
const HOST_A: &str = "01JA0DESKT0P00000000000000";
const HOST_B: &str = "01JB0RUNNER0000000000000000";
/// The names two windows keep for their links to host A across their restarts (#2623).
const NAME: &str = "0123456789abcdef0123456789abcdef";
const ANOTHER_NAME: &str = "fedcba9876543210fedcba9876543210";

static HELD: std::sync::LazyLock<Credentials> =
    std::sync::LazyLock::new(|| Credentials::mint().unwrap());

/// Host A's connector to host B: each connection is a cable to host B, which answers it as the
/// runner answers its paired desktop, as `remote-link`.
#[derive(Clone)]
struct Cable<B> {
    b: B,
    a_key: LinkKey,
    b_key: LinkKey,
}

impl<B: session::Host + Clone> Connector for Cable<B> {
    type Io = DuplexStream;

    fn connect(&self) -> BoxFuture<'static, std::io::Result<DuplexStream>> {
        let (a_end, b_end) = duplex(4 << 20);
        let b = self.b.clone();
        let ours = Identity {
            device: HOST_B.into(),
            key: self.b_key.clone(),
        };
        let desktop = Pinned {
            device: HOST_A.into(),
            key: self.a_key.public(),
        };
        tokio::spawn(async move {
            if let Ok(answered) = hostlink::answer(
                b_end,
                Handshake::THIS_BUILD,
                &ours,
                &desktop,
                Liveness::default(),
            )
            .await
            {
                let _ = session::serve(answered.link, b, None).await;
            }
        });
        Box::pin(async move { Ok(a_end) })
    }
}

impl<B: session::Host + Clone> Cable<B> {
    /// How host A keeps a link to host B.
    fn keep(&self) -> Keep {
        let cable = self.clone();
        Arc::new(move || {
            hostlink::keep_linked(
                cable.clone(),
                Handshake::THIS_BUILD,
                Identity {
                    device: HOST_A.into(),
                    key: cable.a_key.clone(),
                },
                Pinned {
                    device: HOST_B.into(),
                    key: cable.b_key.public(),
                },
                Liveness::default(),
            )
        })
    }
}

/// Host A, the desktop's, which relays each window link that asks to the runner it keeps as
/// `builds`; and the runner's browsers, which are stand-ins.
struct Hosts {
    desktop: Hosting,
    runner: StandInBrowsers,
    _store: tempfile::TempDir,
    project: tempfile::TempDir,
}

fn hosts() -> Hosts {
    hosts_over(|runner| runner)
}

/// [`hosts`], the runner's host as `runs` makes it of host B.
fn hosts_over<B: session::Host + Clone>(runs: impl FnOnce(Hosting) -> B) -> Hosts {
    let store = tempfile::tempdir().unwrap();
    let runner = StandInBrowsers::in_folder(store.path().join("browsers"));
    let b = runs(
        Hosting::running_with(ComposesNothing, StandIns::default()).with_browsers(runner.clone()),
    );
    let keep = Cable {
        b,
        a_key: LinkKey::generate().unwrap(),
        b_key: LinkKey::generate().unwrap(),
    }
    .keep();
    let desktop = Hosting::running_with(ComposesNothing, StandIns::default()).relaying_with(
        Arc::new(move |name: &str| {
            if name != "builds" {
                return Err(format!("no runner named {name} is kept on this machine"));
            }
            Ok((Arc::clone(&keep), "builds/builds".to_owned()))
        }),
    );
    Hosts {
        desktop,
        runner,
        _store: store,
        project: tempfile::tempdir().unwrap(),
    }
}

impl Hosts {
    /// A window's link to host A, routed as host A routes every link: named `name`, relayed to
    /// the runner, and holding the project there. Each is a link of its own, as a window that
    /// starts again makes.
    async fn window(&self, name: &str) -> Client {
        let (a, b) = duplex(4 << 20);
        let (client, served) = tokio::join!(
            link::connect(
                a,
                session::speaks(),
                Scope::LocalUi,
                HELD.of(Scope::LocalUi)
            ),
            link::serve_any(b, session::speaks(), &HELD)
        );
        tokio::spawn(session::serve(
            served.unwrap(),
            Routed::new(self.desktop.clone()),
            None,
        ));
        let (client, _views, _events) = Client::new(client.unwrap());
        client
            .call(Command::NameWindow {
                name: Secret::new(name.into()),
            })
            .await
            .expect("named");
        // A window that starts again before host A let go of its old link is relayed on a
        // second try, as the window's own link does (#2744).
        let mut tries = 0;
        while let Err(refused) = client.relay_to("builds").await {
            tries += 1;
            assert!(tries < 50, "never relayed: {refused}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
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

    assert_eq!(hosts.desktop.relayed_notes_kept(), 0);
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

    assert_eq!(hosts.desktop.relayed_notes_kept(), 1024);
    crashes(window).await;
    let back = hosts.window(NAME).await;
    assert_eq!(
        browsers_of(&back).await[0].note,
        None,
        "the one kept longest went"
    );
}

#[tokio::test]
async fn a_window_noting_past_its_share_never_lets_go_of_another_windows_notes() {
    let hosts = hosts();
    let other = hosts.window(ANOTHER_NAME).await;
    let program = other
        .start_program(StartProgram::of(PROJECT, ProgramKind::Browser))
        .await
        .unwrap();
    other.note_program(&program, a_note()).await.unwrap();
    let noisy = hosts.window(NAME).await;

    // Far past every note host A keeps, all of them after the other window's.
    for n in 0..1100 {
        noisy
            .note_program(&format!("01J9GONE{n:018}"), a_note())
            .await
            .unwrap();
    }

    assert_eq!(
        hosts.desktop.relayed_notes_kept(),
        1024,
        "the bound across every window still holds"
    );
    crashes(other).await;
    let back = hosts.window(ANOTHER_NAME).await;
    assert_eq!(
        browsers_of(&back).await[0].note,
        Some(a_note()),
        "the noisy window let go of its own notes, never the other's"
    );
}

#[tokio::test]
async fn a_window_with_no_notes_takes_room_from_the_window_holding_the_most() {
    let hosts = hosts();
    let noisy = hosts.window(NAME).await;
    for n in 0..1024 {
        noisy
            .note_program(&format!("01J9GONE{n:018}"), a_note())
            .await
            .unwrap();
    }
    let other = hosts.window(ANOTHER_NAME).await;
    let program = other
        .start_program(StartProgram::of(PROJECT, ProgramKind::Browser))
        .await
        .unwrap();

    other.note_program(&program, a_note()).await.unwrap();

    assert_eq!(hosts.desktop.relayed_notes_kept(), 1024);
    crashes(other).await;
    let back = hosts.window(ANOTHER_NAME).await;
    assert_eq!(
        browsers_of(&back).await[0].note,
        Some(a_note()),
        "kept, though host A was full: the window past its share gave up its oldest"
    );
}

/// A runner that answers `programs_of` with a note of its own beside each program.
#[derive(Clone)]
struct NotesItsOwn(Hosting);

impl session::Host for NotesItsOwn {
    async fn call(&self, command: Command, peer: &Peer) -> Result<Answer, Refusal> {
        match self.0.call(command, peer).await? {
            Answer::Programs(programs) => Ok(Answer::Programs(
                programs
                    .into_iter()
                    .map(|program| HeldProgram {
                        note: Some(ProgramNote(json!({"owner": "theirs"}))),
                        ..program
                    })
                    .collect(),
            )),
            answer => Ok(answer),
        }
    }

    async fn link_ended(&self, peer: &Peer) {
        self.0.link_ended(peer).await;
    }

    async fn subscribe(
        &self,
        since: Since,
        peer: &Peer,
    ) -> Result<tokio::sync::mpsc::Receiver<Pushed>, Refusal> {
        self.0.subscribe(since, peer).await
    }
}

#[tokio::test]
async fn notes_come_only_from_the_relay_the_window_wrote_them_to() {
    let hosts = hosts_over(NotesItsOwn);
    let window = hosts.window(NAME).await;
    let noted = window
        .start_program(StartProgram::of(PROJECT, ProgramKind::Browser))
        .await
        .unwrap();
    window.note_program(&noted, a_note()).await.unwrap();
    let unnoted = window
        .start_program(StartProgram::of(PROJECT, ProgramKind::Browser))
        .await
        .unwrap();

    crashes(window).await;
    let back = hosts.window(NAME).await;
    let browsers = browsers_of(&back).await;

    let note_of = |program: &str| {
        browsers
            .iter()
            .find(|browser| browser.program == program)
            .map(|browser| browser.note.clone())
    };
    assert_eq!(note_of(&noted), Some(Some(a_note())));
    assert_eq!(
        note_of(&unnoted),
        Some(None),
        "the runner's own note is not passed on"
    );
}

#[tokio::test]
async fn a_stopped_browsers_note_is_let_go_of() {
    let hosts = hosts();
    let window = hosts.window(NAME).await;
    let program = window
        .start_program(StartProgram::of(PROJECT, ProgramKind::Browser))
        .await
        .unwrap();
    window.note_program(&program, a_note()).await.unwrap();

    window.stop(&program).await.expect("stopped on the runner");

    assert_eq!(hosts.desktop.relayed_notes_kept(), 0);
}

#[tokio::test]
async fn the_note_of_a_browser_whose_engine_ended_is_let_go_of_once_the_runner_says_so() {
    let hosts = hosts();
    let window = hosts.window(NAME).await;
    let program = window
        .start_program(StartProgram::of(PROJECT, ProgramKind::Browser))
        .await
        .unwrap();
    window.note_program(&program, a_note()).await.unwrap();
    hosts.runner.started()[0].ends(session::Exit::Code(0));

    crashes(window).await;
    let back = hosts.window(NAME).await;
    let browsers = browsers_of(&back).await;

    assert!(browsers[0].exit.is_some(), "the runner says it ended");
    assert_eq!(hosts.desktop.relayed_notes_kept(), 0);
}
