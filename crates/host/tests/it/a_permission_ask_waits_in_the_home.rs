// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A permission ask the project's home raised itself waits in the session host and is answered
//! there, whether a window holds the project or none does (#10619, ADR 0134): spoken to over the
//! session protocol on in-memory links. What raises and answers one is a stand-in channel here;
//! the core's is `purlis_core::hookchannel`, tested there, and against `purlis serve` in
//! `purlis-cli`.

#![cfg(unix)]

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use purlis_host::standin::StandIns;
use purlis_host::{AsksMoved, Channel, Compose, HandOn, Hear, Homes, Hosting, Left, ToCompose};
use purlis_session_protocol::asks::{
    AnswerOnce, AnswerToCarry, AskAnswered, AskChoice, AskOutcome, AskShown, AsksSnapshot,
    OutcomeClass,
};
use purlis_session_protocol::auth::{Credentials, Scope};
use purlis_session_protocol::link;
use purlis_session_protocol::session::{
    self, AtHome, Client, Command, Events, HomeStands, ProgramKind, Pushed, Reporting, Since,
    StartProgram, Told,
};
use purlis_terminal::session::Spec;
use serde_json::Value;
use tokio::io::duplex;

const PROJECT: &str = "01J9PRJCT00000000000000000";
const PATIENCE: Duration = Duration::from_secs(5);
const CHAT: u32 = 3;
const MASKED: &str = "Run a command: ****";

static HELD: std::sync::LazyLock<Credentials> =
    std::sync::LazyLock::new(|| Credentials::mint().unwrap());

/// The asks a project's home holds, and the answers its chats' hooks were given.
#[derive(Clone, Default)]
struct Home {
    asks: Arc<Mutex<Vec<AskShown>>>,
    given: Arc<Mutex<Vec<(String, String)>>>,
    moved: Arc<Mutex<Option<AsksMoved>>>,
}

impl Home {
    fn tell(&self) {
        let moved = self.moved.lock().unwrap().clone().expect("a channel");
        moved();
    }

    /// A chat's hook asks, as the home hears it.
    fn raises(&self, ask: &str) {
        self.asks.lock().unwrap().push(an_ask(ask));
        self.tell();
    }

    /// The hook of `ask` went away unanswered.
    fn withdraws(&self, ask: &str) {
        self.asks.lock().unwrap().retain(|one| one.ask != ask);
        self.tell();
    }

    /// `ask` is a mask from now on, as the home stopped relying on what it masks.
    fn masks(&self, ask: &str) {
        for one in self
            .asks
            .lock()
            .unwrap()
            .iter_mut()
            .filter(|one| one.ask == ask)
        {
            one.says = MASKED.into();
            for choice in &mut one.choices {
                choice.in_the_window = choice.allows;
            }
        }
        self.tell();
    }

    fn given(&self) -> Vec<(String, String)> {
        self.given.lock().unwrap().clone()
    }
}

struct Hears(Home);

impl Hear for Hears {
    fn open(&self, _: &str, _: &Path, _: HandOn) -> Result<Option<Arc<dyn Channel>>, String> {
        Ok(Some(Arc::new(HoldingChannel(self.0.clone()))))
    }
}

struct HoldingChannel(Home);

impl Channel for HoldingChannel {
    fn report_to(&self, number: u32) -> Result<Reporting, String> {
        Ok(Reporting {
            socket: "/the/project/hooks.sock".into(),
            token: format!("token-{number}"),
        })
    }
    fn bind(&self, _: u32, _: u32) {}
    fn ended(&self, _: u32, _: u32) {}
    fn forget(&self, _: u32) {}
    fn replied(&self, _: u64, _: Value) {}
    fn asks_moved_tells(&self, moved: AsksMoved) {
        *self.0.moved.lock().unwrap() = Some(moved);
    }
    fn asks(&self) -> Vec<AskShown> {
        self.0.asks.lock().unwrap().clone()
    }
    fn answer_ask(&self, answer: &AnswerToCarry) -> AskOutcome {
        let mut asks = self.0.asks.lock().unwrap();
        let Some(at) = asks.iter().position(|one| one.ask == answer.ask) else {
            return AskOutcome::Gone {};
        };
        asks.remove(at);
        drop(asks);
        self.0
            .given
            .lock()
            .unwrap()
            .push((answer.ask.clone(), answer.answer.clone()));
        self.0.tell();
        AskOutcome::Done {}
    }
}

struct Echoes;

impl Compose for Echoes {
    fn compose(&self, starting: &ToCompose<'_>) -> Result<Spec, String> {
        Ok(Spec::new("/bin/echo", starting.size))
    }
}

fn an_ask(ask: &str) -> AskShown {
    let choice = |id: &str, allows| AskChoice {
        id: id.into(),
        label: id.into(),
        allows,
        in_the_window: false,
    };
    AskShown {
        ask: ask.into(),
        chat: CHAT,
        chain: Vec::new(),
        says: "Run a command: ls".into(),
        choices: vec![choice("allow", true), choice("deny", false)],
        risk: None,
        since: None,
        expires: None,
        timed_out: None,
        elicits_a_secret: false,
    }
}

async fn linked(host: &Hosting, scope: Scope) -> (Arc<Client>, Events) {
    let (ours, theirs) = duplex(1 << 16);
    let (linked, served) = tokio::join!(
        link::connect(ours, session::speaks(), scope, HELD.of(scope)),
        link::serve_any(theirs, session::speaks(), &HELD),
    );
    tokio::spawn(session::serve(served.unwrap(), host.clone(), None));
    let (client, _views, events) = Client::new(linked.unwrap());
    client.subscribe(Since::new()).await.unwrap();
    (Arc::new(client), events)
}

/// A host, its project's home, and the window that holds the project with a chat open in it, so
/// the host keeps the project once that window goes.
async fn a_host(project: &Path) -> (Hosting, Home, (Arc<Client>, Events)) {
    let home = Home::default();
    let host = Hosting::hearing_with(Echoes, StandIns::default(), Hears(home.clone()));
    let window = a_window(&host, project).await;
    window
        .0
        .start_program(StartProgram::of(PROJECT, ProgramKind::Harness))
        .await
        .unwrap();
    (host, home, window)
}

async fn a_window(host: &Hosting, project: &Path) -> (Arc<Client>, Events) {
    let window = linked(host, Scope::LocalUi).await;
    window
        .0
        .hold_project(PROJECT, project.to_str().unwrap())
        .await
        .unwrap();
    window
}

/// Closes `window` and waits until the host knows it went.
async fn goes(window: (Arc<Client>, Events)) {
    drop(window);
    tokio::time::sleep(Duration::from_millis(200)).await;
}

/// Every ask the host holds, as `client` is shown them.
async fn read(client: &Client, events: &mut Events) -> AsksSnapshot {
    client.follow_asks(None).await.unwrap();
    loop {
        match tokio::time::timeout(PATIENCE, events.recv()).await {
            Ok(Some(Told::Pushed(Pushed::Asks(snapshot)))) => return snapshot,
            Ok(Some(_)) => {}
            other => panic!("no asks came: {other:?}"),
        }
    }
}

fn names(snapshot: &AsksSnapshot) -> Vec<&str> {
    snapshot
        .asks
        .iter()
        .map(|one| one.shown.ask.as_str())
        .collect()
}

/// `client`'s answer to the one ask of `snapshot`, under an id of its own.
async fn answers(client: &Client, snapshot: &AsksSnapshot, answer: &str) -> AskAnswered {
    let ask = &snapshot.asks[0];
    let once = AnswerOnce {
        action: ulid::Ulid::generate().to_string(),
        store: snapshot.store.clone(),
        project: PROJECT.into(),
        digest: ask.digest.clone(),
        seen_at: snapshot.now,
    };
    client
        .answer_once(CHAT, &ask.shown.ask, answer, once)
        .await
        .unwrap()
}

#[tokio::test]
async fn an_ask_raised_with_no_window_waits_in_the_host_and_a_clients_answer_reaches_its_chat() {
    let project = tempfile::tempdir().unwrap();
    let (host, home, window) = a_host(project.path()).await;
    goes(window).await;

    home.raises("A");
    let (shell, mut heard) = linked(&host, Scope::Approval).await;
    let snapshot = read(&shell, &mut heard).await;
    assert_eq!(names(&snapshot), ["A"]);
    let answered = answers(&shell, &snapshot, "allow").await;

    assert_eq!(answered.class, OutcomeClass::Done, "{answered:?}");
    assert_eq!(home.given(), [("A".to_owned(), "allow".to_owned())]);
    assert!(names(&read(&shell, &mut heard).await).is_empty());
}

#[tokio::test]
async fn an_ask_the_home_gave_the_host_stays_as_windows_come_and_go() {
    let project = tempfile::tempdir().unwrap();
    let (host, home, window) = a_host(project.path()).await;
    home.raises("A");
    let (shell, mut heard) = linked(&host, Scope::Approval).await;
    let first = read(&shell, &mut heard).await;
    assert_eq!(names(&first), ["A"]);

    goes(window).await;
    let closed = read(&shell, &mut heard).await;
    assert_eq!(closed.asks, first.asks, "the same ask, with no window");

    let (window, mut told) = a_window(&host, project.path()).await;
    // A window's own list, a runner's chats' asks, takes the place of none the home holds.
    window.hold_asks(PROJECT, Vec::new()).await.unwrap();
    let back = read(&window, &mut told).await;
    assert_eq!(back.asks, first.asks, "the same ask, in the next window");

    let answered = answers(&window, &back, "allow").await;
    assert_eq!(answered.class, OutcomeClass::Done, "{answered:?}");
    assert_eq!(home.given(), [("A".to_owned(), "allow".to_owned())]);
}

#[tokio::test]
async fn of_two_clients_that_answer_at_once_the_first_wins_and_the_other_is_told() {
    let project = tempfile::tempdir().unwrap();
    let (host, home, window) = a_host(project.path()).await;
    home.raises("A");
    let (shell, mut heard) = linked(&host, Scope::Approval).await;
    let snapshot = read(&shell, &mut heard).await;

    let (one, other) = tokio::join!(
        answers(&window.0, &snapshot, "allow"),
        answers(&shell, &snapshot, "deny"),
    );

    assert_eq!(home.given().len(), 1, "one answer reached the hook");
    let lost = match (&one.outcome, &other.outcome) {
        (AskOutcome::Done {}, lost) | (lost, AskOutcome::Done {}) => lost.clone(),
        neither => panic!("one of them is the answer: {neither:?}"),
    };
    let first = if one.class == OutcomeClass::Done {
        "local-ui"
    } else {
        "approval"
    };
    assert_eq!(lost, AskOutcome::AnsweredElsewhere { by: first.into() });
}

#[tokio::test]
async fn an_ask_masked_with_no_window_is_a_mask_to_every_client_and_an_older_allow_is_refused() {
    let project = tempfile::tempdir().unwrap();
    let (host, home, window) = a_host(project.path()).await;
    goes(window).await;
    home.raises("A");
    let (shell, mut heard) = linked(&host, Scope::Approval).await;
    let whole = read(&shell, &mut heard).await;

    home.masks("A");
    let (other, mut told) = linked(&host, Scope::Approval).await;
    for snapshot in [
        read(&shell, &mut heard).await,
        read(&other, &mut told).await,
    ] {
        assert_eq!(snapshot.asks[0].shown.says, MASKED);
    }
    // Given on what the client saw before.
    let answered = answers(&shell, &whole, "allow").await;

    let AskOutcome::Changed { ask: Some(now) } = answered.outcome else {
        panic!("it was given on another ask: {answered:?}");
    };
    assert_eq!(now.shown.says, MASKED);
    assert!(home.given().is_empty(), "no answer reached the hook");
}

#[tokio::test]
async fn an_ask_its_chat_withdrew_takes_no_answer() {
    let project = tempfile::tempdir().unwrap();
    let (host, home, window) = a_host(project.path()).await;
    goes(window).await;
    home.raises("A");
    let (shell, mut heard) = linked(&host, Scope::Approval).await;
    let snapshot = read(&shell, &mut heard).await;

    home.withdraws("A");
    let answered = answers(&shell, &snapshot, "allow").await;

    assert_eq!(answered.outcome, AskOutcome::Gone {});
    assert!(home.given().is_empty());
}

#[tokio::test]
async fn the_asks_of_a_project_the_host_lets_go_of_go_with_it() {
    let project = tempfile::tempdir().unwrap();
    let home = Home::default();
    let host = Hosting::hearing_with(Echoes, StandIns::default(), Hears(home.clone()));
    // No chat is open in it, so it goes with the window that held it.
    let window = a_window(&host, project.path()).await;
    home.raises("A");
    let (shell, mut heard) = linked(&host, Scope::Approval).await;
    assert_eq!(names(&read(&shell, &mut heard).await), ["A"]);

    goes(window).await;

    assert!(names(&read(&shell, &mut heard).await).is_empty());
}

/// The host is the home of the one project at this path, until it is left.
struct HomeOf(Mutex<Option<String>>);

impl Homes for HomeOf {
    fn is_the_home(&self) -> Result<bool, String> {
        Ok(true)
    }
    fn is_a_runners(&self) -> Result<bool, String> {
        Ok(false)
    }
    fn still_there(&self, _: &AtHome) -> Result<(), String> {
        Ok(())
    }
    fn kept(&self) -> Result<Vec<AtHome>, String> {
        let path = self.0.lock().unwrap().clone();
        Ok(path
            .into_iter()
            .map(|path| AtHome {
                project: PROJECT.into(),
                path,
                stands: HomeStands::Open,
            })
            .collect())
    }
    fn open(&self, _: &Path, _: Option<&str>) -> Result<AtHome, String> {
        Err("nothing is opened here".into())
    }
    fn dealt(&self, _: &Path) -> Result<u32, String> {
        Ok(0)
    }
    fn deals(&self, _: &Path, _: u32, _: Option<&str>) -> Result<(), String> {
        Ok(())
    }
    fn starts(&self, _: &Path, _: &purlis_host::ChatAtHome) -> Result<(), String> {
        Ok(())
    }
    fn began(&self, _: &Path, _: &str, _: Option<&str>, _: Option<u32>) -> Result<(), String> {
        Ok(())
    }
    fn is_over(&self, _: &Path, _: &str, _: Option<&str>) -> Result<(), String> {
        Ok(())
    }
    fn leave(&self, path: &Path) -> Left {
        Left {
            root: path.to_owned(),
            was: Ok(self.0.lock().unwrap().take().is_some()),
        }
    }
}

#[tokio::test]
async fn the_asks_of_a_project_go_as_its_home_is_left() {
    let project = tempfile::tempdir().unwrap();
    let path = project.path().canonicalize().unwrap().display().to_string();
    let home = Home::default();
    let host = Hosting::hearing_with(Echoes, StandIns::default(), Hears(home.clone()))
        .being_home_with(HomeOf(Mutex::new(Some(path.clone()))));
    host.open_its_projects();
    home.raises("A");
    let (shell, mut heard) = linked(&host, Scope::Approval).await;
    assert_eq!(names(&read(&shell, &mut heard).await), ["A"]);

    let (device, _told) = linked(&host, Scope::LocalUi).await;
    device.call(Command::LeaveHome { path }).await.unwrap();

    assert!(names(&read(&shell, &mut heard).await).is_empty());
}
