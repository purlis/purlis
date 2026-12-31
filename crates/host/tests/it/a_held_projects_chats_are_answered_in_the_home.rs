// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A host given a decider hands it to each held project's hook channel, and to it alone goes
//! what the window tells of its chats (#10617, ADR 0134): spoken to over the session protocol
//! on an in-memory link. The decider here is a stand-in; the core's is
//! `purlis_core::decider`, tested in `purlis-core`, and against a real host in `purlis-cli`.

#![cfg(unix)]

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use purlis_host::standin::StandIns;
use purlis_host::{
    Asking, Channel, Compose, Decide, Decided, Decider, HandOn, Hands, Hear, Hosting, ToCompose,
};
use purlis_session_protocol::auth::{Credentials, Scope};
use purlis_session_protocol::link;
use purlis_session_protocol::session::{
    self, Answer, Client, Command, GivenMasks, Peer, ProgramKind, Pushed, Refusal, Reporting,
    Since, StartProgram, Told,
};
use purlis_session_protocol::version::{Speaks, Version};
use purlis_terminal::session::Spec;
use serde_json::{Value, json};
use tokio::io::duplex;

const PROJECT: &str = "01J9PRJCT00000000000000000";

static HELD: std::sync::LazyLock<Credentials> =
    std::sync::LazyLock::new(|| Credentials::mint().unwrap());

struct NothingRuns;

impl Compose for NothingRuns {
    fn compose(&self, starting: &ToCompose<'_>) -> Result<Spec, String> {
        Ok(Spec::new("/bin/echo", starting.size))
    }
}

/// Opens each project's channel, which waits for the gate, where there is one, as a window's hold
/// is told to it.
#[derive(Default)]
struct Hears {
    gate: Option<Arc<Gate>>,
    early: Arc<Mutex<Vec<bool>>>,
}

impl Hear for Hears {
    fn open(&self, _: &str, _: &Path, hand_on: HandOn) -> Result<Option<Arc<dyn Channel>>, String> {
        Ok(Some(Arc::new(AskingChannel {
            decider: Mutex::default(),
            gate: self.gate.clone(),
            hand_on,
            early: Arc::clone(&self.early),
        })))
    }
}

/// A channel that keeps the decider it is given.
struct AskingChannel {
    decider: Mutex<Option<Arc<dyn Decider>>>,
    gate: Option<Arc<Gate>>,
    hand_on: HandOn,
    /// Whether a window had a line that was handed on as the decider was being told of a link, for
    /// each link.
    early: Arc<Mutex<Vec<bool>>>,
}

impl Channel for AskingChannel {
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
    fn window_holds(&self, _: u64) {
        if let Some(gate) = &self.gate {
            gate.passes();
        }
    }
    fn link_takes(&self, link: u64) {
        let (went, goes) = std::sync::mpsc::channel();
        let hand_on = Arc::clone(&self.hand_on);
        std::thread::spawn(move || went.send(hand_on(7, json!({"doing": {}}))));
        let had_it = goes.recv_timeout(Duration::from_millis(200)) == Ok(true);
        self.early.lock().unwrap().push(had_it);
        if let Some(decider) = &*self.decider.lock().unwrap() {
            decider.held_by(link);
        }
    }
    fn link_leaves(&self, link: u64) {
        if let Some(decider) = &*self.decider.lock().unwrap() {
            decider.let_go_by(link);
        }
    }
    fn decides_with(&self, decider: Arc<dyn Decider>) {
        *self.decider.lock().unwrap() = Some(decider);
    }
    fn home_notes(&self, link: u64, facts: &Value) {
        if let Some(decider) = &*self.decider.lock().unwrap() {
            decider.notes_presses(link, facts);
        }
    }
    fn home_told(&self, link: u64, facts: Value) -> Result<Value, String> {
        match &*self.decider.lock().unwrap() {
            Some(decider) => decider.told(link, facts),
            None => Ok(Value::Null),
        }
    }
    fn home_takes_masks(&self, link: u64, part: &str) -> Result<(), String> {
        let decider = self.decider.lock().unwrap();
        decider.as_ref().unwrap().takes_masks(link, part)
    }
    fn home_gives_masks(&self, link: u64, list: &str, at: usize) -> Result<String, String> {
        let decider = self.decider.lock().unwrap();
        decider.as_ref().unwrap().gives_masks(link, list, at)
    }
}

/// A decider that says back what it was told, and for which project.
struct SaysBack(String);

/// Each link a [`KeepsLinks`] was told of, in order.
type Links = Arc<Mutex<Vec<(&'static str, u64)>>>;

/// A decider that keeps which links held the project, told it and let it go.
struct KeepsLinks(Links);

impl Decide for KeepsLinks {
    fn open(&self, _: &str, _: &Path) -> Option<Arc<dyn Decider>> {
        Some(Arc::new(KeepsLinks(Arc::clone(&self.0))))
    }
}

impl Decider for KeepsLinks {
    fn decide(&self, _: &Value, _: &dyn Asking) -> Decided {
        Decided::NotMine
    }
    fn told(&self, link: u64, _: Value) -> Result<Value, String> {
        self.0.lock().unwrap().push(("told", link));
        Ok(Value::Null)
    }
    fn held_by(&self, link: u64) {
        self.0.lock().unwrap().push(("held", link));
    }
    fn let_go_by(&self, link: u64) {
        self.0.lock().unwrap().push(("let go", link));
    }
    fn heard(&self, _: u32, _: &Value) {}
    fn moved(&self, _: u32) {}
    fn ended(&self, _: u32) {}
    fn closed(&self, _: u32) {}
    fn no_window(&self) {}
}

impl Decide for SaysBack {
    fn open(&self, project: &str, _: &Path) -> Option<Arc<dyn Decider>> {
        Some(Arc::new(SaysBack(project.to_owned())))
    }
}

impl Decider for SaysBack {
    fn decide(&self, _: &Value, _: &dyn Asking) -> Decided {
        Decided::NotMine
    }
    fn held_by(&self, _: u64) {}
    fn let_go_by(&self, _: u64) {}
    fn told(&self, _: u64, facts: Value) -> Result<Value, String> {
        if facts == json!("nonsense") {
            return Err("those are no facts of a chat".to_owned());
        }
        Ok(json!({ "project": self.0, "told": facts }))
    }
    fn takes_masks(&self, _: u64, part: &str) -> Result<(), String> {
        match part {
            "a part" => Ok(()),
            _ => Err("it is no part of a list".to_owned()),
        }
    }
    fn gives_masks(&self, _: u64, list: &str, at: usize) -> Result<String, String> {
        match (list, at) {
            ("a list", 1) => Ok("its second part".to_owned()),
            _ => Err("there is no such list".to_owned()),
        }
    }
    fn heard(&self, _: u32, _: &Value) {}
    fn moved(&self, _: u32) {}
    fn ended(&self, _: u32) {}
    fn closed(&self, _: u32) {}
    fn no_window(&self) {}
}

/// Shut until it is opened: what a test holds a command at.
#[derive(Default)]
struct Gate {
    open: Mutex<bool>,
    opened: Condvar,
    /// How many have come to it.
    came: AtomicUsize,
}

impl Gate {
    fn opens(&self) {
        *self.open.lock().unwrap() = true;
        self.opened.notify_all();
    }

    /// Waits until it is open, no longer than [`PATIENCE`].
    fn passes(&self) {
        self.came.fetch_add(1, Ordering::SeqCst);
        let shut = self.open.lock().unwrap();
        let (_open, late) = self
            .opened
            .wait_timeout_while(shut, PATIENCE, |open| !*open)
            .unwrap();
        assert!(!late.timed_out(), "the gate never opened");
    }

    /// Resolves once something waits at it.
    async fn has_someone(&self) {
        let until = tokio::time::Instant::now() + PATIENCE;
        while self.came.load(Ordering::SeqCst) == 0 {
            assert!(tokio::time::Instant::now() < until, "nothing came to it");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }
}

const PATIENCE: Duration = Duration::from_secs(20);

/// A host whose link holds a project only once the gate opens, which it does as that link's end
/// has been dealt with.
struct HoldsLate {
    hosting: Hosting,
    /// Where a hold waits before the host takes it up, or none where its channel waits.
    before: Option<Arc<Gate>>,
    gate: Arc<Gate>,
}

impl session::Host for HoldsLate {
    async fn call(&self, command: Command, peer: &Peer) -> Result<Answer, Refusal> {
        if let (Command::HoldProject { .. }, Some(gate)) = (&command, &self.before) {
            let gate = Arc::clone(gate);
            tokio::task::spawn_blocking(move || gate.passes())
                .await
                .unwrap();
        }
        self.hosting.call(command, peer).await
    }

    async fn subscribe(
        &self,
        since: session::Since,
        peer: &Peer,
    ) -> Result<tokio::sync::mpsc::Receiver<session::Pushed>, Refusal> {
        self.hosting.subscribe(since, peer).await
    }

    async fn link_ended(&self, peer: &Peer) {
        self.hosting.link_ended(peer).await;
        self.gate.opens();
    }
}

/// A window asks `hosting` to hold the project at `path` and goes, and its hold is carried out
/// only once its link has ended.
async fn holds_as_it_goes(hosting: &Hosting, path: &Path, before: bool, gate: &Arc<Gate>) {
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
    let host = HoldsLate {
        hosting: hosting.clone(),
        before: before.then(|| Arc::clone(gate)),
        gate: Arc::clone(gate),
    };
    let serving = tokio::spawn(session::serve(served.unwrap(), host, None));
    let window = Client::new(client.unwrap()).0;
    let path = path.to_str().unwrap().to_owned();
    let holding = tokio::spawn(async move { window.hold_project(PROJECT, &path).await });
    gate.has_someone().await;
    // Its client goes, and with it the link.
    holding.abort();
    let _ = tokio::time::timeout(PATIENCE, serving)
        .await
        .expect("the link's commands are carried out")
        .unwrap();
}

async fn linked(hosting: &Hosting) -> Client {
    linked_as(hosting, session::speaks()).await.0
}

/// A window that speaks `speaks`, and what it is told.
async fn linked_as(hosting: &Hosting, speaks: Speaks) -> (Client, session::Events) {
    let (a, b) = duplex(256 * 1024);
    let (client, served) = tokio::join!(
        link::connect(a, speaks, Scope::LocalUi, HELD.of(Scope::LocalUi)),
        link::serve_any(b, session::speaks(), &HELD)
    );
    tokio::spawn(session::serve(served.unwrap(), hosting.clone(), None));
    let (client, _views, events) = Client::new(client.unwrap());
    (client, events)
}

async fn tells(client: &Client, facts: Value) -> Result<Answer, String> {
    gives(client, facts, None).await
}

/// [`tells`], with one part of what the window masks.
async fn gives(client: &Client, facts: Value, part: Option<&str>) -> Result<Answer, String> {
    client
        .call(Command::TellHome {
            project: PROJECT.into(),
            facts,
            masks: part.map(|part| GivenMasks::new(part.to_owned())),
        })
        .await
        .map_err(|why| why.to_string())
}

#[tokio::test]
async fn what_the_window_tells_of_its_chats_reaches_the_projects_decider() {
    let project = tempfile::tempdir().unwrap();
    let hosting = Hosting::hearing_with(NothingRuns, StandIns::default(), Hears::default())
        .deciding_with(SaysBack(String::new()));
    let window = linked(&hosting).await;
    window
        .hold_project(PROJECT, project.path().to_str().unwrap())
        .await
        .unwrap();
    assert_eq!(
        tells(&window, json!({"chats": []})).await.unwrap(),
        Answer::HomeHolds(json!({"project": PROJECT, "told": {"chats": []}}))
    );
    let refused = tells(&window, json!("nonsense")).await.unwrap_err();
    assert!(refused.contains("no facts of a chat"), "{refused}");
}

#[tokio::test]
async fn the_window_that_holds_a_project_is_given_what_its_home_masks_and_it_is_not_printed() {
    let project = tempfile::tempdir().unwrap();
    let hosting = Hosting::hearing_with(NothingRuns, StandIns::default(), Hears::default())
        .deciding_with(SaysBack(String::new()));
    let window = linked(&hosting).await;
    let part = |at: usize| Command::HomeMasks {
        project: PROJECT.into(),
        list: "a list".to_owned(),
        at,
    };
    assert!(window.call(part(1)).await.is_err(), "it does not hold it");
    window
        .hold_project(PROJECT, project.path().to_str().unwrap())
        .await
        .unwrap();

    let answered = window.call(part(1)).await.unwrap();

    let expected = GivenMasks::new("its second part".to_owned());
    assert_eq!(answered, Answer::HomeMasks(expected));
    assert!(!format!("{answered:?}").contains("its second part"));
    let asked = format!("{:?}", part(1));
    assert!(asked.contains("HomeMasks"), "{asked}");
    assert!(!asked.contains("its second part"), "{asked}");
    let refused = window.call(part(2)).await.unwrap_err().to_string();
    assert!(refused.contains("there is no such list"), "{refused}");
}

#[tokio::test]
async fn what_the_window_masks_reaches_the_projects_decider_and_no_refusal_quotes_it() {
    let project = tempfile::tempdir().unwrap();
    let hosting = Hosting::hearing_with(NothingRuns, StandIns::default(), Hears::default())
        .deciding_with(SaysBack(String::new()));
    let window = linked(&hosting).await;
    window
        .hold_project(PROJECT, project.path().to_str().unwrap())
        .await
        .unwrap();
    let taken = gives(&window, json!({}), Some("a part")).await.unwrap();
    assert_eq!(
        taken,
        Answer::HomeHolds(json!({"project": PROJECT, "told": {}}))
    );
    let refused = gives(&window, json!({}), Some("not one"))
        .await
        .unwrap_err();
    assert!(refused.contains("no part of a list"), "{refused}");
    assert!(!refused.contains("not one"), "{refused}");
}

#[tokio::test]
async fn a_link_that_does_not_hold_the_project_tells_its_home_nothing() {
    let hosting = Hosting::hearing_with(NothingRuns, StandIns::default(), Hears::default())
        .deciding_with(SaysBack(String::new()));
    let window = linked(&hosting).await;
    assert!(tells(&window, json!({"chats": []})).await.is_err());
}

#[tokio::test]
async fn a_host_given_no_decider_keeps_nothing_it_is_told() {
    let project = tempfile::tempdir().unwrap();
    let hosting = Hosting::hearing_with(NothingRuns, StandIns::default(), Hears::default());
    let window = linked(&hosting).await;
    window
        .hold_project(PROJECT, project.path().to_str().unwrap())
        .await
        .unwrap();
    assert_eq!(
        tells(&window, json!({"chats": []})).await.unwrap(),
        Answer::HomeHolds(Value::Null)
    );
}

#[tokio::test]
async fn the_decider_is_told_which_link_holds_the_project_tells_it_and_lets_it_go() {
    let project = tempfile::tempdir().unwrap();
    let links = Links::default();
    let hosting = Hosting::hearing_with(NothingRuns, StandIns::default(), Hears::default())
        .deciding_with(KeepsLinks(Arc::clone(&links)));
    let (one, other) = (linked(&hosting).await, linked(&hosting).await);
    for window in [&one, &other] {
        window
            .hold_project(PROJECT, project.path().to_str().unwrap())
            .await
            .unwrap();
        tells(window, json!({})).await.unwrap();
    }
    one.call(Command::LetGoOfProject {
        project: PROJECT.into(),
    })
    .await
    .unwrap();
    let told = links.lock().unwrap().clone();
    let [(_, first), _, (_, second), ..] = told[..] else {
        panic!("{told:?}");
    };
    assert_ne!(first, second);
    assert_eq!(
        told,
        [
            ("held", first),
            ("told", first),
            ("held", second),
            ("told", second),
            ("let go", first),
        ]
    );
}

/// #10619: which windows a line went to is known in the home whenever it goes.
#[tokio::test(flavor = "multi_thread")]
async fn no_window_is_handed_a_line_before_the_home_knows_that_it_holds_the_project() {
    let project = tempfile::tempdir().unwrap();
    let hears = Hears::default();
    let early = Arc::clone(&hears.early);
    let hosting = Hosting::hearing_with(NothingRuns, StandIns::default(), hears)
        .deciding_with(KeepsLinks(Links::default()));
    let window = linked(&hosting).await;
    // Only a window that hears the host is handed a line.
    window.subscribe(session::Since::new()).await.unwrap();
    window
        .hold_project(PROJECT, project.path().to_str().unwrap())
        .await
        .unwrap();
    assert_eq!(*early.lock().unwrap(), [false]);
}

#[tokio::test]
async fn a_window_whose_link_ends_while_another_holds_the_project_lets_go_of_it_in_the_home() {
    let project = tempfile::tempdir().unwrap();
    let links = Links::default();
    let hosting = Hosting::hearing_with(NothingRuns, StandIns::default(), Hears::default())
        .deciding_with(KeepsLinks(Arc::clone(&links)));
    let (one, other) = (linked(&hosting).await, linked(&hosting).await);
    for window in [&one, &other] {
        window
            .hold_project(PROJECT, project.path().to_str().unwrap())
            .await
            .unwrap();
    }
    let first = links.lock().unwrap()[0].1;
    drop(one);
    let until = tokio::time::Instant::now() + PATIENCE;
    while links.lock().unwrap().last() != Some(&("let go", first)) {
        assert!(
            tokio::time::Instant::now() < until,
            "the home was never told: {:?}",
            links.lock().unwrap()
        );
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    tells(&other, json!({})).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_hold_told_to_the_home_after_its_link_ended_does_not_stay_there() {
    let project = tempfile::tempdir().unwrap();
    let (links, gate) = (Links::default(), Arc::<Gate>::default());
    let hosting = Hosting::hearing_with(
        NothingRuns,
        StandIns::default(),
        Hears {
            gate: Some(Arc::clone(&gate)),
            ..Hears::default()
        },
    )
    .deciding_with(KeepsLinks(Arc::clone(&links)));

    holds_as_it_goes(&hosting, project.path(), false, &gate).await;

    let told = links.lock().unwrap().clone();
    let held = told.iter().rposition(|(what, _)| *what == "held");
    let let_go = told.iter().rposition(|(what, _)| *what == "let go");
    assert!(held.is_some(), "it was told of the hold: {told:?}");
    assert!(let_go > held, "and that it is held no more: {told:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_hold_carried_out_after_its_link_ended_holds_nothing() {
    let project = tempfile::tempdir().unwrap();
    let (links, gate) = (Links::default(), Arc::<Gate>::default());
    let hosting = Hosting::hearing_with(NothingRuns, StandIns::default(), Hears::default())
        .deciding_with(KeepsLinks(Arc::clone(&links)));

    holds_as_it_goes(&hosting, project.path(), true, &gate).await;

    assert_eq!(*links.lock().unwrap(), [], "the home hears of no such hold");
    // A project held at one place takes a start from a link that does not hold it.
    let window = linked(&hosting).await;
    window
        .start_program(session::StartProgram {
            number: Some(1),
            ..session::StartProgram::of(PROJECT, session::ProgramKind::Harness)
        })
        .await
        .expect_err("nothing holds the project");
}

/// The hands each project's decider was given, by the project.
#[derive(Clone, Default)]
struct HandsOut(Arc<Mutex<std::collections::HashMap<String, Arc<dyn Hands>>>>);

impl HandsOut {
    fn of(&self, project: &str) -> Arc<dyn Hands> {
        Arc::clone(&self.0.lock().unwrap()[project])
    }
}

impl Decide for HandsOut {
    fn open(&self, project: &str, _: &Path) -> Option<Arc<dyn Decider>> {
        Some(Arc::new(HasHands(project.to_owned(), self.clone())))
    }
}

struct HasHands(String, HandsOut);

impl Decider for HasHands {
    fn given_hands(&self, hands: Arc<dyn Hands>) {
        self.1.0.lock().unwrap().insert(self.0.clone(), hands);
    }
    fn decide(&self, _: &Value, _: &dyn Asking) -> Decided {
        Decided::NotMine
    }
    fn told(&self, _: u64, _: Value) -> Result<Value, String> {
        Ok(Value::Null)
    }
    fn held_by(&self, _: u64) {}
    fn let_go_by(&self, _: u64) {}
    fn heard(&self, _: u32, _: &Value) {}
    fn moved(&self, _: u32) {}
    fn ended(&self, _: u32) {}
    fn closed(&self, _: u32) {}
    fn no_window(&self) {}
}

const OTHER: &str = "01J9PRJCT00000000000000001";

/// Starts chat `number` of `project`, and answers its program's id.
async fn starts(window: &Client, project: &str, number: u32) -> String {
    window
        .start_program(StartProgram {
            number: Some(number),
            ..StartProgram::of(project, ProgramKind::Harness)
        })
        .await
        .expect("it starts")
}

/// `acts`, off the test's runtime, as a decider calls the host.
async fn off<T: Send + 'static>(acts: impl FnOnce() -> T + Send + 'static) -> T {
    tokio::task::spawn_blocking(acts).await.unwrap()
}

#[tokio::test]
async fn a_decider_types_into_its_projects_chat_and_ends_it_with_no_window_there() {
    let project = tempfile::tempdir().unwrap();
    let (runs, out) = (StandIns::default(), HandsOut::default());
    let hosting = Hosting::hearing_with(NothingRuns, runs.clone(), Hears::default())
        .deciding_with(out.clone());
    let window = linked(&hosting).await;
    window
        .hold_project(PROJECT, project.path().to_str().unwrap())
        .await
        .unwrap();
    let program = starts(&window, PROJECT, 7).await;
    let chat = runs.last();
    drop(window);
    let hands = out.of(PROJECT);
    assert_eq!(hands.program_of(7), Some(program.clone()));
    assert_eq!(hands.program_of(8), None);
    let (typing, named) = (Arc::clone(&hands), program.clone());
    off(move || typing.types(&named, b"report\r"))
        .await
        .unwrap();
    assert_eq!(chat.seen().typed, b"report\r");
    assert!(!chat.seen().stopped);
    off(move || hands.ends(&program, true)).await.unwrap();
    assert!(chat.seen().stopped);
}

#[tokio::test]
async fn a_decider_reaches_no_chat_of_another_project_and_no_run_started_since() {
    let (project, other) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (runs, out) = (StandIns::default(), HandsOut::default());
    let hosting = Hosting::hearing_with(NothingRuns, runs.clone(), Hears::default())
        .deciding_with(out.clone());
    let window = linked(&hosting).await;
    for (id, at) in [(PROJECT, &project), (OTHER, &other)] {
        window
            .hold_project(id, at.path().to_str().unwrap())
            .await
            .unwrap();
    }
    let another_s = starts(&window, OTHER, 7).await;
    let its_chat = runs.last();
    let first = starts(&window, PROJECT, 7).await;
    window
        .call(Command::Close {
            program: first.clone(),
        })
        .await
        .unwrap();
    let second = starts(&window, PROJECT, 7).await;
    let since = runs.last();
    let hands = out.of(PROJECT);
    assert_eq!(hands.program_of(7), Some(second));
    off(move || {
        for program in [another_s, first] {
            assert!(hands.types(&program, b"x").is_err());
            assert!(hands.ends(&program, true).is_err());
        }
    })
    .await;
    for chat in [its_chat, since] {
        assert!(chat.seen().typed.is_empty());
        assert!(!chat.seen().stopped);
    }
}

/// How often `events` says that a home moved, until it has said nothing for a while.
async fn moves_told(events: &mut session::Events) -> Vec<String> {
    let mut told = Vec::new();
    while let Ok(Some(one)) = tokio::time::timeout(Duration::from_millis(600), events.recv()).await
    {
        if let Told::Pushed(Pushed::HomeMoved { project }) = one {
            told.push(project);
        }
    }
    told
}

#[tokio::test]
async fn a_window_is_told_that_its_home_moved_and_not_once_for_each_move() {
    let (project, other) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let out = HandsOut::default();
    let hosting = Hosting::hearing_with(NothingRuns, StandIns::default(), Hears::default())
        .deciding_with(out.clone());
    let before = Speaks::new([Version {
        minor: session::HOME_STOPS.minor - 1,
        ..session::HOME_STOPS
    }]);
    let (window, mut told) = linked_as(&hosting, session::speaks()).await;
    let (of_another, mut another_told) = linked_as(&hosting, session::speaks()).await;
    let (older, mut older_told) = linked_as(&hosting, before).await;
    for (client, id, at) in [
        (&window, PROJECT, &project),
        (&of_another, OTHER, &other),
        (&older, PROJECT, &project),
    ] {
        client.subscribe(Since::default()).await.unwrap();
        let at = at.path().to_str().unwrap();
        client.hold_project(id, at).await.unwrap();
    }

    let hands = out.of(PROJECT);
    for _ in 0..20 {
        hands.home_moved();
    }
    let (told, another, older) = tokio::join!(
        moves_told(&mut told),
        moves_told(&mut another_told),
        moves_told(&mut older_told)
    );
    assert_eq!(told, vec![PROJECT.to_owned()]);
    assert_eq!((another, older), (vec![], vec![]));
}

/// A home that takes what it is told only once its gate opens, as one that writes meanwhile.
/// It keeps what it was noted meanwhile.
struct TakesItsTime(Arc<Gate>, Arc<Mutex<Vec<Value>>>);

impl Decide for TakesItsTime {
    fn open(&self, _: &str, _: &Path) -> Option<Arc<dyn Decider>> {
        let (gate, noted) = (Arc::clone(&self.0), Arc::clone(&self.1));
        Some(Arc::new(TakesItsTime(gate, noted)))
    }
}

impl Decider for TakesItsTime {
    fn decide(&self, _: &Value, _: &dyn Asking) -> Decided {
        Decided::NotMine
    }
    fn notes_presses(&self, _: u64, facts: &Value) {
        self.1.lock().unwrap().push(facts.clone());
    }
    fn told(&self, _: u64, _: Value) -> Result<Value, String> {
        self.0.passes();
        Ok(Value::Null)
    }
    fn held_by(&self, _: u64) {}
    fn let_go_by(&self, _: u64) {}
    fn heard(&self, _: u32, _: &Value) {}
    fn moved(&self, _: u32) {}
    fn ended(&self, _: u32) {}
    fn closed(&self, _: u32) {}
    fn no_window(&self) {}
}

/// On one runtime thread, as the host has.
#[tokio::test]
async fn a_home_that_takes_its_time_over_what_it_is_told_holds_up_no_other_command() {
    let project = tempfile::tempdir().unwrap();
    let gate = Arc::new(Gate::default());
    let noted = Arc::default();
    let hosting = Hosting::hearing_with(NothingRuns, StandIns::default(), Hears::default())
        .deciding_with(TakesItsTime(Arc::clone(&gate), Arc::clone(&noted)));
    let window = linked(&hosting).await;
    window
        .hold_project(PROJECT, project.path().to_str().unwrap())
        .await
        .unwrap();

    let opens = async {
        gate.has_someone().await;
        // Noted before the slow part, so an end that comes behind it finds it.
        assert_eq!(*noted.lock().unwrap(), vec![json!({"presses": []})]);
        starts(&window, PROJECT, 7).await;
        gate.opens();
    };
    let (told, ()) = tokio::join!(tells(&window, json!({"presses": []})), opens);
    told.expect("it is taken");
}
