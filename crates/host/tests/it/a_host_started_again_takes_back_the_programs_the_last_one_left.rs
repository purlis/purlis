// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A session host whose service manager starts it again takes back the programs the last one left
//! running (#10269, ADR 0068 as amended): each under the id, number and run it had, with its
//! note, its hook token and its confinement, and whole or not at all: one with anything missing
//! is ended and settled as a crash's. The programs are stand-ins with a process of their own,
//! and what keeps their descriptors is this test: the terminals' own take-over is
//! `purlis-terminal`'s, and systemd's keeping is the conformance suite's, on CI.

#![cfg(target_os = "linux")]

use std::collections::HashMap;
use std::io::{Read, Seek, Write};
use std::os::fd::OwnedFd;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use purlis_host::keeping::{Keep, Kept};
use purlis_host::standin::{StandInConfines, StandIns};
use purlis_host::{
    Channel, ChatAtHome, Compose, Ended, HandOn, HandedPrompt, Hear, HeldForIt, Homes, Hosting,
    Left, Record, RouteAgain, RouteDoor, RouteOpenedAgain, RunsOn, Started, ToCompose,
};
use purlis_session_protocol::auth::{Credentials, Scope};
use purlis_session_protocol::link;
use purlis_session_protocol::session::{
    self, AtHome, Beside, Client, Command, Confine, ConfinePlan, Exit, ForgeEgress, HeldProgram,
    Launch, ProgramKind, ProgramNote, PromptHolds, ReachChange, Reporting, StartProgram,
};
use purlis_terminal::session::Spec;
use serde_json::json;
use tokio::io::duplex;

const PROJECT: &str = "01J9PRJCT00000000000000000";
const CONFINEMENT: &str = "01J9CNFNMNT0000000000000000";
const PATIENCE: Duration = Duration::from_secs(5);

static HELD: std::sync::LazyLock<Credentials> =
    std::sync::LazyLock::new(|| Credentials::mint().unwrap());

/// What a service manager keeps, kept by this test.
#[derive(Clone, Default)]
struct Store(
    Arc<Mutex<HashMap<String, OwnedFd>>>,
    Option<usize>,
    /// Whether it takes its time over what is written down.
    Arc<AtomicBool>,
    /// Whether what it kept is read as a service's host reads it, seals and all (#10495).
    Arc<AtomicBool>,
    /// What it refuses to write down anything with, where it does.
    Arc<Mutex<Option<&'static str>>>,
    /// Whether it never says that it has taken what it was told.
    Arc<AtomicBool>,
);

/// How what is written down of a chat says what its prompt holds.
const ITS_PROMPT: &str = r#""prompt":{"#;

impl Store {
    /// All that is written down, as text.
    fn text(&self) -> String {
        let mut text = String::new();
        for one in self.0.lock().unwrap().values() {
            let mut file = std::fs::File::from(one.try_clone().unwrap());
            let mut whole = Vec::new();
            if file.rewind().is_ok() && file.read_to_end(&mut whole).is_ok() {
                text.push_str(&String::from_utf8_lossy(&whole));
            }
        }
        text
    }

    /// Changes what is written down of the one program there is, as another version would have it.
    fn rewrites(&self, change: impl FnOnce(&mut serde_json::Value)) {
        let mut kept = self.0.lock().unwrap();
        let name = kept.keys().find(|name| name.contains("state-")).unwrap();
        let name = name.clone();
        let mut file = std::fs::File::from(kept[&name].try_clone().unwrap());
        let mut whole = Vec::new();
        file.rewind().unwrap();
        file.read_to_end(&mut whole).unwrap();
        let (long, rest) = whole.split_first_chunk::<8>().unwrap();
        let (left, drawn) = rest.split_at(u64::from_le_bytes(*long).try_into().unwrap());
        let mut left = serde_json::from_slice(left).unwrap();
        change(&mut left);
        let left = serde_json::to_vec(&left).unwrap();
        let mut whole = (left.len() as u64).to_le_bytes().to_vec();
        whole.extend_from_slice(&left);
        whole.extend_from_slice(drawn);
        let mut file = tempfile::tempfile().unwrap();
        file.write_all(&whole).unwrap();
        kept.insert(name, file.into());
    }

    fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.0.lock().unwrap().keys().cloned().collect();
        names.sort();
        names
    }

    /// One more of each, as a service manager hands them to the process it starts next.
    fn handed(&self) -> Kept {
        Kept::of(
            self.0
                .lock()
                .unwrap()
                .iter()
                .map(|(name, one)| (name.clone(), one.try_clone().unwrap())),
        )
    }

    /// It lost what it kept under a name ending in `what`.
    fn loses(&self, what: &str) {
        let mut kept = self.0.lock().unwrap();
        let before = kept.len();
        kept.retain(|name, _| !name.ends_with(what));
        assert_eq!(kept.len() + 1, before, "one {what} was kept");
    }
}

impl Keep for Store {
    fn keep(&self, name: &str, what: OwnedFd) -> std::io::Result<()> {
        if self.2.load(Ordering::SeqCst) && name.contains("state-") {
            std::thread::sleep(Duration::from_millis(300));
        }
        self.0.lock().unwrap().insert(name.to_owned(), what);
        Ok(())
    }

    fn let_go(&self, name: &str) {
        self.0.lock().unwrap().remove(name);
    }

    fn most(&self) -> usize {
        self.1.unwrap_or(usize::MAX)
    }

    fn has_taken_it(&self) -> std::io::Result<()> {
        if self.5.load(Ordering::SeqCst) {
            return Err(std::io::Error::other("it does not answer"));
        }
        Ok(())
    }

    /// In a file: not every sandbox a test runs in has memory files.
    fn written(&self, whole: &[u8]) -> std::io::Result<OwnedFd> {
        let refused = *self.4.lock().unwrap();
        if refused.is_some_and(|what| String::from_utf8_lossy(whole).contains(what)) {
            return Err(std::io::Error::other("there is no room"));
        }
        let mut file = tempfile::tempfile()?;
        file.write_all(whole)?;
        file.rewind()?;
        Ok(file.into())
    }

    /// A file here has no seals to look for, unless the test is of one that has none.
    fn read_back(&self, kept: OwnedFd) -> std::io::Result<Vec<u8>> {
        if self.3.load(Ordering::SeqCst) {
            return purlis_host::keeping::read(kept);
        }
        let mut whole = Vec::new();
        let mut file = std::fs::File::from(kept);
        file.rewind()?;
        file.read_to_end(&mut whole)?;
        Ok(whole)
    }
}

/// Composes each start, and opens the routes of the chats a host takes back as a test says.
#[derive(Clone, Default)]
struct Echo {
    /// Where a route opened again is, or why none opens.
    opens: Arc<Mutex<Option<Result<std::net::SocketAddr, String>>>>,
    /// What it was asked, in order.
    asked: Arc<Mutex<Vec<String>>>,
    /// Whether what it had held for a route opened again is held still.
    held: Arc<AtomicBool>,
    /// What it says the host after this one opens a route by.
    kept: Arc<Mutex<Option<serde_json::Value>>>,
    /// Which process, of a chat of which project, it was told uses which route.
    used: Arc<Mutex<Vec<(PathBuf, u32, String)>>>,
    /// The programs it was told are ended, as it swept.
    ended: Arc<Mutex<Vec<u32>>>,
}

/// The run of a chat this host composes on a profile's key, and the key's value.
const ON_A_KEY: &str = "run-on-a-key";
const THE_KEY: &str = "the-key-of-this-test";

/// The run of a chat this host composes with a confinement, and with something held beside it, as
/// a chat's forge route is.
const HOLDING: &str = "run-holding";

impl Compose for Echo {
    fn compose(&self, starting: &ToCompose<'_>) -> Result<Spec, String> {
        if starting.start.run.as_deref() == Some(HOLDING) {
            starting.beside.hold(Box::new("its forge route"));
            let route = serde_json::json!({"sentinel": "its own"});
            starting.beside.keeps_its_route(route);
            starting.beside.confine(&ConfinePlan {
                forge: Some(a_forge()),
                ..a_plan()
            })?;
        }
        let mut spec = Spec::new("/bin/echo", starting.size);
        if starting.start.run.as_deref() == Some(ON_A_KEY) {
            let its_own = ("ITS_ROUTE".into(), "its-route".into());
            spec.cwd = Some(starting.project_path.to_owned());
            spec.env_kept = Some(vec![its_own]);
            spec.env = spec.env_to_keep().to_vec();
            spec.env.push(("ITS_KEY".into(), THE_KEY.into()));
        }
        Ok(spec)
    }

    fn opens_its_route_again(&self, again: RouteAgain<'_>) -> RouteOpenedAgain {
        self.asked.lock().unwrap().push(format!(
            "{} in {} by {}",
            again.run, again.project, again.kept
        ));
        self.held.store(true, Ordering::SeqCst);
        let held = LetsGo(Arc::clone(&self.held));
        let opened = self.opens.lock().unwrap().clone();
        let opened = opened.unwrap_or_else(|| Err("none opens".into()));
        RouteOpenedAgain {
            held: Some(Box::new(held) as HeldForIt),
            opened: opened.map(|door| RouteDoor {
                door,
                handoff: "its new secret".into(),
            }),
            kept: self.kept.lock().unwrap().clone(),
        }
    }

    fn notes_who_uses_its_route(&self, project: &Path, kept: &serde_json::Value, process: u32) {
        let used = (project.to_owned(), process, kept.to_string());
        self.used.lock().unwrap().push(used);
    }

    fn sweeps_routes(&self, projects: &[&Path], ended: &[u32]) {
        *self.ended.lock().unwrap() = ended.to_vec();
        let held = self.held.load(Ordering::SeqCst);
        self.asked
            .lock()
            .unwrap()
            .push(format!("sweeps {}, held {held}", projects.len()));
    }
}

/// Says it is held no more as it is dropped.
struct LetsGo(Arc<AtomicBool>);

impl Drop for LetsGo {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// Where the proxy of a chat with a route hands its forge connections, as its first host opened it.
fn a_forge() -> ForgeEgress {
    ForgeEgress {
        denied: vec!["github.com".into(), "uploads.github.com".into()],
        door: [127, 0, 0, 1].into(),
        port: 4001,
        hosts: vec!["github.com".into()],
        handoff: "its first secret".into(),
    }
}

/// What the hook channel was asked, in order, the run it says its chats are in now, whether
/// it says their sessions are over, what it holds of them, of a stop of theirs, and of their
/// prompts, for the next host, and who is told of the next line heard of the chat it was last asked
/// the prompt of.
#[derive(Clone, Default)]
struct Hooks(
    Arc<Mutex<Vec<String>>>,
    Arc<Mutex<Option<String>>>,
    Arc<AtomicBool>,
    Arc<Mutex<Option<serde_json::Value>>>,
    Arc<Mutex<Option<serde_json::Value>>>,
    Arc<Mutex<Option<PromptHolds>>>,
    Arc<Mutex<Option<purlis_host::WhenHeard>>>,
);

impl Hooks {
    fn say(&self, what: String) {
        self.0.lock().unwrap().push(what);
    }

    fn said(&self) -> Vec<String> {
        self.0.lock().unwrap().clone()
    }
}

impl Hear for Hooks {
    fn left_running(&self, _path: &Path, left: &[RunsOn<'_>]) {
        for chat in left {
            self.say(format!(
                "{} is {} and runs on as {} with {}",
                chat.started.number,
                chat.process,
                chat.run.unwrap(),
                chat.token.unwrap()
            ));
            if let Some(prompt) = chat.prompt {
                self.say(format!(
                    "the prompt of {} on {} holds {:?}",
                    chat.started.number, prompt.harness, prompt.holds
                ));
                assert!(chat.prompt_key.is_some(), "its key comes with it");
            }
        }
    }

    fn open(
        &self,
        _project: &str,
        _path: &Path,
        _hand_on: HandOn,
    ) -> Result<Option<Arc<dyn Channel>>, String> {
        self.say("opened".to_owned());
        Ok(Some(Arc::new(self.clone())))
    }
}

impl Channel for Hooks {
    fn report_to(&self, number: u32) -> Result<Reporting, String> {
        Ok(Reporting {
            socket: "/the/project/hooks.sock".into(),
            token: format!("token-{number}"),
        })
    }

    fn run_of(&self, _number: u32) -> Option<String> {
        self.1.lock().unwrap().clone()
    }

    fn bind(&self, _number: u32, _pid: u32) {}
    fn ended(&self, _number: u32, _pid: u32) {}

    fn commits_in(&self, chat: &purlis_host::InABranchFolder<'_>) {
        self.say(format!("{} commits with {:?}", chat.number, chat.env));
    }

    fn forget(&self, number: u32) {
        self.say(format!("{number} is forgotten"));
    }

    fn did_not_run_on(&self, number: u32) {
        self.say(format!("{number} did not run on"));
    }

    fn closed_after_its_host(&self, number: u32, chat: &str, folder: &Path) {
        self.say(format!(
            "{number}, {chat} in {}, is closed",
            folder.display()
        ));
    }

    fn session_is_over(&self, _number: u32) -> bool {
        self.2.load(Ordering::SeqCst)
    }

    fn to_keep(&self, _number: u32) -> Option<serde_json::Value> {
        self.3.lock().unwrap().clone()
    }

    fn takes_back(
        &self,
        number: u32,
        kept: &serde_json::Value,
        live: Option<purlis_host::ReachOf>,
    ) {
        let reaches = live.map(|live| live().allowed_live.len());
        self.say(format!("{number} is held to {kept}, live {reaches:?}"));
    }

    fn stop_to_keep(&self, _number: u32) -> Option<serde_json::Value> {
        self.4.lock().unwrap().clone()
    }

    fn takes_a_stop_over(&self, number: u32, kept: &serde_json::Value) {
        self.say(format!("{number} goes on stopping by {kept}"));
    }

    fn prompt_to_keep(&self, _number: u32, heard: purlis_host::WhenHeard) -> Option<HandedPrompt> {
        *self.6.lock().unwrap() = Some(heard);
        self.5.lock().unwrap().map(|holds| HandedPrompt {
            holds,
            harness: "codex".into(),
        })
    }

    fn typed(&self, number: u32, _whose: Option<session::Whose>, _bytes: &[u8]) {
        self.say(format!("{number} is typed into"));
    }

    fn not_typed(&self, number: u32) {
        self.say(format!("the prompt of {number} is not known"));
    }

    fn replied(&self, _id: u64, _reply: serde_json::Value) {}
}

/// How each program ended, and what the binary was told the last host left.
#[derive(Clone, Default)]
struct Told {
    ended: Arc<Mutex<Vec<(u32, Exit)>>>,
    left: Arc<Mutex<Vec<u32>>>,
}

impl Record for Told {
    fn record(&self, _entry: serde_json::Value) -> Result<(), String> {
        Ok(())
    }

    fn ended(&self, ended: &Ended<'_>) {
        self.ended
            .lock()
            .unwrap()
            .push((ended.number, ended.exit.clone()));
    }

    fn left_by_its_last_host(&self, left: &Started) {
        self.left.lock().unwrap().push(left.number);
    }
}

/// One host of the service, and what it drives.
struct Host {
    hosting: Hosting,
    runs: StandIns,
    confines: StandInConfines,
    routes: Echo,
    hooks: Hooks,
    told: Told,
    restarting: Arc<AtomicBool>,
}

/// The service: its folder, the project it holds, and what is kept for it between hosts.
struct Service {
    folder: tempfile::TempDir,
    project: tempfile::TempDir,
    store: Store,
}

impl Service {
    fn new() -> Service {
        Service {
            folder: tempfile::tempdir().unwrap(),
            project: tempfile::tempdir().unwrap(),
            store: Store::default(),
        }
    }

    /// Its next host, before it takes anything over.
    fn host(&self) -> Host {
        self.host_running(StandIns::with_processes())
    }

    /// [`Self::host`], whose programs are `runs`.
    fn host_running(&self, runs: StandIns) -> Host {
        let confines = StandInConfines::default();
        let (hooks, told) = (Hooks::default(), Told::default());
        let routes = Echo::default();
        let restarting = Arc::new(AtomicBool::new(false));
        let says = Arc::clone(&restarting);
        let hosting = Hosting::kept(
            self.folder.path(),
            routes.clone(),
            runs.clone(),
            hooks.clone(),
            confines.clone(),
        )
        .recording_with(told.clone())
        .keeping_its_programs_with(
            Arc::new(self.store.clone()),
            self.store.handed(),
            Box::new(move || says.load(Ordering::SeqCst)),
        );
        Host {
            hosting,
            runs,
            confines,
            routes,
            hooks,
            told,
            restarting,
        }
    }

    /// The window's link to `host`, with the project held.
    async fn window(&self, host: &Host) -> Client {
        let (a, b) = duplex(256 * 1024);
        let scope = Scope::LocalUi;
        let (client, served) = tokio::join!(
            link::connect(a, session::speaks(), scope, HELD.of(scope)),
            link::serve_any(b, session::speaks(), &HELD)
        );
        tokio::spawn(session::serve(served.unwrap(), host.hosting.clone(), None));
        let (client, _views, _events) = Client::new(client.unwrap());
        client
            .hold_project(PROJECT, self.project.path().to_str().unwrap())
            .await
            .expect("the project is held");
        client
    }
}

fn a_chat(run: &str) -> StartProgram {
    StartProgram {
        run: Some(run.to_owned()),
        ..StartProgram::of(PROJECT, ProgramKind::Harness)
    }
}

fn a_confined_chat(run: &str) -> StartProgram {
    StartProgram {
        launch: Some(Launch {
            program: "/bin/echo".into(),
            args: Vec::new(),
            cwd: None,
            set: Vec::new(),
            strip: Vec::new(),
            pass: Vec::new(),
            declared: Vec::new(),
            harness: None,
            git_hooks: None,
            reporting: None,
            confinement: Some(CONFINEMENT.into()),
            prompt_key: None,
            pools_held: None,
        }),
        ..a_chat(run)
    }
}

fn a_plan() -> ConfinePlan {
    ConfinePlan {
        listed: Vec::new(),
        never: Vec::new(),
        withdrawn: Vec::new(),
        anything: false,
        tunnel_ports: vec![443],
        plain_ports: vec![80],
        any_port: false,
        beside: Beside::Wrapped,
        given: vec![5432],
        forge: None,
    }
}

async fn confine(window: &Client) {
    window
        .call(Command::Confine(Box::new(Confine {
            confinement: CONFINEMENT.into(),
            project: PROJECT.into(),
            plan: a_plan(),
            asks: true,
            lifted: Vec::new(),
        })))
        .await
        .expect("confined");
}

async fn until(what: &str, done: impl Fn() -> bool) {
    let deadline = Instant::now() + PATIENCE;
    while !done() {
        assert!(Instant::now() < deadline, "{what} never happened");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

async fn the_only_program(window: &Client) -> HeldProgram {
    let mut held = window.programs_of(PROJECT).await.expect("listed");
    assert_eq!(held.len(), 1, "one program is held: {held:?}");
    held.remove(0)
}

#[tokio::test]
async fn a_program_the_last_host_left_running_is_the_next_ones_as_it_was() {
    let service = Service::new();
    let last = service.host();
    let window = service.window(&last).await;
    let program = window.start_program(a_chat("run-1")).await.unwrap();
    let note = ProgramNote(json!({"tab": "the login page"}));
    window.note_program(&program, note.clone()).await.unwrap();
    let was = the_only_program(&window).await;

    let next = service.host();
    let settled = next.hosting.take_over_from_the_last_host();

    assert_eq!(settled, 0, "nothing was ended");
    assert!(next.runs.ended_left().is_empty());
    assert!(next.told.left.lock().unwrap().is_empty());
    let now = the_only_program(&service.window(&next).await).await;
    assert_eq!(now.program, program);
    assert_eq!(now.note, Some(note));
    assert_eq!(
        (now.number, now.process, now.run, now.exit),
        (was.number, was.process, was.run, None)
    );
    assert_eq!(next.runs.taken_over()[0].seen().drawn_again, 1);
}

/// A chat that began: its id, its run and its process.
type OneBegun = (String, Option<String>, Option<u32>);

/// What a host was told began.
#[derive(Clone, Default)]
struct Began(
    Arc<Mutex<Vec<OneBegun>>>,
    /// And what it was told the last host left, that it ends.
    Arc<Mutex<Vec<Started>>>,
    /// And the chats it was told were stopped.
    Arc<Mutex<Vec<String>>>,
    /// The project it is the home of, and the chats it was told run there.
    Arc<Mutex<(Option<PathBuf>, Vec<String>)>>,
);

impl Homes for Began {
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
        let its = self.3.lock().unwrap().0.clone();
        let open = its.map(|path| AtHome {
            project: PROJECT.into(),
            path: path.display().to_string(),
            stands: session::HomeStands::Open,
        });
        Ok(open.into_iter().collect())
    }
    fn start_went(&self, _: &Path, id: &str, _: Option<&str>, _: bool) -> Result<(), String> {
        self.3.lock().unwrap().1.push(id.to_owned());
        Ok(())
    }
    fn open(&self, _: &Path, _: Option<&str>) -> Result<AtHome, String> {
        Err("this test opens none".into())
    }
    fn dealt(&self, _: &Path) -> Result<u32, String> {
        Ok(0)
    }
    fn deals(&self, _: &Path, _: u32, _: Option<&str>) -> Result<(), String> {
        Ok(())
    }
    fn starts(&self, _: &Path, _: &ChatAtHome) -> Result<(), String> {
        Ok(())
    }
    fn began(
        &self,
        _: &Path,
        id: &str,
        run: Option<&str>,
        process: Option<u32>,
    ) -> Result<(), String> {
        let one = (id.to_owned(), run.map(str::to_owned), process);
        self.0.lock().unwrap().push(one);
        Ok(())
    }
    fn is_over(&self, _: &Path, _: &str, _: Option<&str>) -> Result<(), String> {
        Ok(())
    }
    fn was_left(&self, left: &Started) -> Result<(), String> {
        self.1.lock().unwrap().push(left.clone());
        Ok(())
    }
    fn stopped(&self, _: &Path, id: &str) -> Result<(), String> {
        self.2.lock().unwrap().push(id.to_owned());
        Ok(())
    }
    fn leave(&self, _: &Path) -> Left {
        Left {
            root: PathBuf::new(),
            was: Ok(false),
        }
    }
}

/// The last host may have ended before it wrote that.
#[tokio::test]
async fn its_projects_home_is_told_the_process_it_runs_on_as() {
    let service = Service::new();
    let last = service.host();
    let window = service.window(&last).await;
    let program = window.start_program(a_chat("run-1")).await.unwrap();
    let process = the_only_program(&window).await.process;
    assert!(process.is_some());

    let began = Began::default();
    let mut next = service.host();
    next.hosting = next.hosting.being_home_with(began.clone());
    next.hosting.take_over_from_the_last_host();

    assert_eq!(
        *began.0.lock().unwrap(),
        [(program, Some("run-1".to_owned()), process)]
    );
}

/// What the last host kept of it stands: where it kept nothing, it was being stopped, or may have been.
#[tokio::test]
async fn a_chat_taken_back_is_not_kept_as_running_anew_as_its_project_opens_at_home() {
    let service = Service::new();
    let last = service.host();
    let window = service.window(&last).await;
    window.start_program(a_chat("run-1")).await.unwrap();

    let homes = Began::default();
    homes.3.lock().unwrap().0 = Some(std::fs::canonicalize(service.project.path()).unwrap());
    let mut next = service.host();
    next.hosting = next.hosting.being_home_with(homes.clone());
    assert_eq!(next.hosting.take_over_from_the_last_host(), 0);
    next.hosting.open_its_projects();

    assert_eq!(homes.3.lock().unwrap().1, [""; 0]);
    // One started here is.
    let window = service.window(&next).await;
    let other = StartProgram {
        program: Some("01K6W0RKER0000000000000002".into()),
        number: Some(2),
        ..a_chat("run-2")
    };
    let other = window.start_program(other).await.unwrap();
    assert_eq!(homes.3.lock().unwrap().1, [other]);
}

#[tokio::test]
async fn its_hooks_are_heard_with_the_token_it_was_started_with() {
    let service = Service::new();
    let last = service.host();
    let window = service.window(&last).await;
    window.start_program(a_chat("run-1")).await.unwrap();
    let process = the_only_program(&window).await.process.unwrap();

    let next = service.host();
    next.hosting.take_over_from_the_last_host();

    assert_eq!(
        next.hooks.said(),
        [
            format!("1 is {process} and runs on as run-1 with token-1"),
            "opened".to_owned(),
        ]
    );
}

/// Its `/clear` began another run than its program was started for.
#[tokio::test]
async fn it_runs_on_in_the_run_it_was_in() {
    let service = Service::new();
    let last = service.host();
    let window = service.window(&last).await;
    let program = window.start_program(a_chat("run-1")).await.unwrap();
    *last.hooks.1.lock().unwrap() = Some("run-2".into());
    let note = ProgramNote(json!({}));
    let was = service.store.names();
    window.note_program(&program, note).await.unwrap();
    until("it is written down again", || service.store.names() != was).await;

    let next = service.host();
    next.hosting.take_over_from_the_last_host();

    assert!(next.hooks.said()[0].contains("runs on as run-2"));
}

/// The channel is told only of a chat that runs, so it is told where one did not after all: as
/// ended, and never as closed, which takes its turns with it.
#[tokio::test]
async fn a_chat_that_cannot_run_on_is_told_to_its_projects_hooks_as_ended_and_not_as_closed() {
    let service = Service::new();
    let last = service.host();
    let window = service.window(&last).await;
    window.start_program(a_chat("run-1")).await.unwrap();
    service.store.loses(".terminal");

    let next = service.host();
    assert_eq!(next.hosting.take_over_from_the_last_host(), 1);

    let said = next.hooks.said();
    assert_eq!(said.last().unwrap(), "1 did not run on", "{said:?}");
    assert!(!said.contains(&"1 is forgotten".to_owned()), "{said:?}");

    let service = Service::new();
    let last = service.host();
    let window = service.window(&last).await;
    window.start_program(a_chat("run-1")).await.unwrap();
    let kept = service
        .store
        .0
        .lock()
        .unwrap()
        .keys()
        .find(|name| name.contains("state-"))
        .cloned();
    service
        .store
        .loses(kept.unwrap().rsplit_once('.').unwrap().1);

    let next = service.host();
    assert_eq!(next.hosting.take_over_from_the_last_host(), 1);
    assert_eq!(next.hooks.said(), [""; 0], "nothing is said to run on");
}

/// Its window closes it as any chat, once it is linked again (#10514): its turns go then, found by
/// where the last host wrote down that it worked.
#[tokio::test]
async fn closing_a_chat_that_could_not_run_on_is_told_to_its_projects_hooks_once() {
    for ended_first in [false, true] {
        let service = Service::new();
        let last = service.host();
        let window = service.window(&last).await;
        let folder = service.project.path().display().to_string();
        let mut start = a_confined_chat("run-1");
        if let Some(launch) = &mut start.launch {
            launch.confinement = None;
            launch.cwd = Some(folder.clone());
        }
        let program = window.start_program(start).await.unwrap();
        if ended_first {
            let process = the_only_program(&window).await.process.unwrap();
            let pid = nix::unistd::Pid::from_raw(i32::try_from(process).unwrap());
            nix::sys::signal::kill(pid, nix::sys::signal::Signal::SIGKILL).unwrap();
            until("its end", || {
                purlis_terminal::session::StillRunning::of(process).is_err()
            })
            .await;
        } else {
            service.store.loses(".terminal");
        }

        let next = service.host();
        assert_eq!(next.hosting.take_over_from_the_last_host(), 1);
        let window = service.window(&next).await;
        window.close(&program).await.expect("closed");

        let closed = format!("1, {program} in {folder}, is closed");
        assert_eq!(next.hooks.said().last(), Some(&closed));
        assert!(
            window.close(&program).await.is_err(),
            "nothing is left of it to close"
        );
    }
}

/// #10514: only its hooks say how it ended, and a window that links later heard none of them.
#[tokio::test]
async fn one_taken_back_that_ended_after_its_session_says_so_to_a_window_that_links_later() {
    use purlis_terminal::session::{NOT_KNOWN, NOT_KNOWN_AFTER_ITS_SESSION};
    let named = |signal: &str| Exit::Signal(signal.to_owned());
    for (over, exit, told) in [
        (true, NOT_KNOWN, NOT_KNOWN_AFTER_ITS_SESSION),
        (false, NOT_KNOWN, NOT_KNOWN),
        (true, "Killed", "Killed"),
    ] {
        let service = Service::new();
        let last = service.host();
        let window = service.window(&last).await;
        window.start_program(a_chat("run-1")).await.unwrap();
        let next = service.host();
        assert_eq!(next.hosting.take_over_from_the_last_host(), 0);
        next.hooks.2.store(over, Ordering::SeqCst);

        next.runs.taken_over()[0].ends(named(exit));
        until("its end is kept", || {
            !next.told.ended.lock().unwrap().is_empty()
        })
        .await;

        assert_eq!(next.told.ended.lock().unwrap()[0], (1, named(told)));
        let held = the_only_program(&service.window(&next).await).await;
        assert_eq!(held.exit, Some(named(told)));
    }
}

/// A stop the last host did not live to finish.
#[tokio::test]
async fn nothing_runs_on_while_every_agent_is_stopped() {
    let service = Service::new();
    let last = service.host();
    let window = service.window(&last).await;
    window.start_program(a_chat("run-1")).await.unwrap();
    // As a host keeps it: one others may read counts as unreadable instead.
    let switch = service.folder.path().join(purlis_host::KILL_SWITCH);
    std::fs::write(&switch, "stopped\n").unwrap();
    std::fs::set_permissions(&switch, std::fs::Permissions::from_mode(0o600)).unwrap();

    let next = service.host();
    let settled = next.hosting.take_over_from_the_last_host();

    assert_eq!(settled, 1);
    assert_eq!(next.runs.ended_left().len(), 1);
    assert!(next.runs.taken_over().is_empty());
    assert_eq!(service.store.names(), [""; 0]);
}

/// `purlis stop --all` while no host ran, which the host's own switch does not say.
struct StoppedElsewhere;

impl purlis_host::StopsElsewhere for StoppedElsewhere {
    fn last_stop(&self) -> Option<String> {
        Some("a stop".into())
    }
}

#[tokio::test]
async fn nothing_runs_on_past_a_stop_written_while_no_host_ran() {
    let service = Service::new();
    let last = service.host();
    let window = service.window(&last).await;
    let program = window.start_program(a_chat("run-1")).await.unwrap();

    let next = service.host();
    let homes = Began::default();
    let hosting = next.hosting.clone().being_home_with(homes.clone());
    let hosting = hosting.heeding(StoppedElsewhere);
    let settled = hosting.take_over_from_the_last_host();

    assert_eq!(settled, 1);
    // Nor is it started again once agents may run.
    let stopped = homes.2.lock().unwrap().clone();
    assert_eq!(stopped, [program]);
    assert_eq!(next.runs.ended_left().len(), 1);
    assert!(next.runs.taken_over().is_empty());
    assert_eq!(service.store.names(), [""; 0]);
}

/// Past what is kept, a service manager drops a descriptor and says nothing.
#[tokio::test]
async fn one_past_what_is_kept_ends_with_its_host_and_costs_no_other_its_place() {
    let mut service = Service::new();
    // One program's two, and what is written down again.
    service.store.1 = Some(3);
    let last = service.host();
    let window = service.window(&last).await;
    let first = window.start_program(a_chat("run-1")).await.unwrap();
    window.start_program(a_chat("run-2")).await.unwrap();
    let was = service.store.names();
    assert_eq!(was.len(), 2, "{was:?}");
    let note = ProgramNote(json!({"tab": "one"}));
    window.note_program(&first, note.clone()).await.unwrap();
    until("it is written down again", || {
        let now = service.store.names();
        now.len() == 2 && now != was
    })
    .await;

    last.restarting.store(true, Ordering::SeqCst);
    let hosting = last.hosting.clone();
    assert!(
        tokio::task::spawn_blocking(move || hosting.leaves_its_programs())
            .await
            .unwrap()
    );

    let ran = last.runs.ran();
    assert_eq!(
        [ran[0].1.seen().stopped, ran[1].1.seen().stopped],
        [false, true],
        "what is not kept is ended, not left"
    );
    let next = service.host();
    assert_eq!(next.hosting.take_over_from_the_last_host(), 0);
    let held = the_only_program(&service.window(&next).await).await;
    assert_eq!((held.program, held.note), (first, Some(note)));
}

/// With its window linked as the host was killed, nothing had withdrawn its port.
#[tokio::test]
async fn it_reaches_none_of_the_machines_ports_until_its_window_takes_it_back() {
    let service = Service::new();
    let last = service.host();
    let window = service.window(&last).await;
    confine(&window).await;
    window
        .start_program(a_confined_chat("run-1"))
        .await
        .unwrap();

    let next = service.host();
    next.hosting.take_over_from_the_last_host();

    let seen = next.confines.seen();
    assert_eq!(
        seen[0].confine.plan.withdrawn,
        [5432],
        "from its first moment"
    );
}

/// It was allowed once, and may have used it since that was written down (Q278).
#[tokio::test]
async fn what_was_allowed_for_one_attempt_is_not_allowed_again() {
    let service = Service::new();
    let last = service.host();
    let window = service.window(&last).await;
    confine(&window).await;
    window
        .start_program(a_confined_chat("run-1"))
        .await
        .unwrap();
    let change = ReachChange::AllowNext {
        host: "evil.example".into(),
    };
    window
        .call(Command::ChangeReach {
            confinement: CONFINEMENT.into(),
            change: change.clone(),
        })
        .await
        .expect("allowed once");

    let next = service.host();
    next.hosting.take_over_from_the_last_host();

    assert!(!next.confines.seen()[0].changes.contains(&change));
}

/// Before its proxy takes a connection, as some wait on its listeners already.
#[tokio::test]
async fn a_host_kept_blocked_is_kept_blocked_as_its_confinement_stands_again() {
    let service = Service::new();
    let last = service.host();
    let window = service.window(&last).await;
    confine(&window).await;
    window
        .start_program(a_confined_chat("run-1"))
        .await
        .unwrap();
    window
        .call(Command::ChangeReach {
            confinement: CONFINEMENT.into(),
            change: ReachChange::KeepBlocked {
                host: "evil.example".into(),
            },
        })
        .await
        .expect("kept blocked");

    let next = service.host();
    next.hosting.take_over_from_the_last_host();
    assert_eq!(next.confines.seen()[0].blocked, ["evil.example"]);

    let after = service.host();
    after.hosting.take_over_from_the_last_host();
    assert_eq!(
        after.confines.seen()[0].blocked,
        ["evil.example"],
        "and past a second restart"
    );
}

/// The host may be killed the moment it has answered.
#[tokio::test]
async fn a_change_is_kept_before_the_window_is_told_it_was_made() {
    let service = Service::new();
    let last = service.host();
    let window = service.window(&last).await;
    confine(&window).await;
    window
        .start_program(a_confined_chat("run-1"))
        .await
        .unwrap();
    let change = |change| Command::ChangeReach {
        confinement: CONFINEMENT.into(),
        change,
    };
    service.store.2.store(true, Ordering::SeqCst);

    window
        .call(change(ReachChange::KeepBlocked {
            host: "evil.example".into(),
        }))
        .await
        .expect("kept blocked");
    let next = service.host();

    service.store.2.store(false, Ordering::SeqCst);
    next.hosting.take_over_from_the_last_host();
    assert_eq!(next.confines.seen()[0].blocked, ["evil.example"]);
}

#[tokio::test]
async fn a_new_chat_is_not_dealt_the_number_of_one_taken_back() {
    let service = Service::new();
    let last = service.host();
    let window = service.window(&last).await;
    window.start_program(a_chat("run-1")).await.unwrap();

    let next = service.host();
    next.hosting.take_over_from_the_last_host();
    let window = service.window(&next).await;
    window.start_program(a_chat("run-2")).await.unwrap();

    let mut numbers: Vec<u32> = window
        .programs_of(PROJECT)
        .await
        .unwrap()
        .iter()
        .map(|held| held.number)
        .collect();
    numbers.sort_unstable();
    assert_eq!(numbers, [1, 2]);
}

#[tokio::test]
async fn its_confinement_stands_again_with_what_was_withdrawn_still_withdrawn() {
    let service = Service::new();
    let last = service.host();
    let window = service.window(&last).await;
    confine(&window).await;
    window
        .start_program(a_confined_chat("run-1"))
        .await
        .unwrap();
    window
        .call(Command::ChangeReach {
            confinement: CONFINEMENT.into(),
            change: ReachChange::WithdrawPort { port: 5432 },
        })
        .await
        .expect("withdrawn");
    let was = the_only_program(&window).await;

    let next = service.host();
    next.hosting.take_over_from_the_last_host();

    let now = the_only_program(&service.window(&next).await).await;
    assert!(was.confined.is_some());
    assert_eq!(now.confined, was.confined);
    let seen = next.confines.seen();
    assert_eq!(seen[0].again, was.confined, "on the listeners it had");
    assert!(
        seen[0]
            .changes
            .contains(&ReachChange::WithdrawPort { port: 5432 }),
        "the port is withdrawn before the chat is held again: {:?}",
        seen[0].changes
    );
}

#[tokio::test]
async fn a_confined_program_with_any_of_it_missing_is_ended_and_settled() {
    for missing in [".terminal", ".http", ".socks"] {
        let service = Service::new();
        let last = service.host();
        let window = service.window(&last).await;
        confine(&window).await;
        window
            .start_program(a_confined_chat("run-1"))
            .await
            .unwrap();
        service.store.loses(missing);

        let next = service.host();
        let settled = next.hosting.take_over_from_the_last_host();

        assert_eq!(settled, 1, "without its {missing}");
        assert_eq!(next.runs.ended_left().len(), 1);
        assert_eq!(*next.told.left.lock().unwrap(), [1]);
        assert!(next.runs.taken_over().is_empty());
        assert_eq!(service.store.names(), [""; 0], "nothing of it is kept");
    }
}

/// So the home knows which process it was, though the last host never came to write it.
#[tokio::test]
async fn the_home_of_a_chat_that_is_not_taken_back_is_told_the_process_it_ran_as() {
    let service = Service::new();
    let last = service.host();
    let window = service.window(&last).await;
    let program = window.start_program(a_chat("run-1")).await.unwrap();
    let process = the_only_program(&window).await.process;
    assert!(process.is_some());
    service.store.loses(".terminal");

    let told = Began::default();
    let mut next = service.host();
    next.hosting = next.hosting.being_home_with(told.clone());
    assert_eq!(next.hosting.take_over_from_the_last_host(), 1);

    let left = told.1.lock().unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(
        (&left[0].program, left[0].run.as_deref(), left[0].process),
        (&program, Some("run-1"), process)
    );
    assert!(left[0].process_started.is_some() && left[0].boot.is_some());
    assert!(told.0.lock().unwrap().is_empty(), "it does not run on");
}

/// What is held beside a confinement, a forge route, is no reason to end its chat.
#[tokio::test]
async fn a_chat_with_a_forge_route_runs_on() {
    let service = Service::new();
    let last = service.host();
    let window = service.window(&last).await;
    window.start_program(a_chat(HOLDING)).await.unwrap();
    let was = the_only_program(&window).await;
    assert!(was.confined.is_some(), "it is confined: {was:?}");

    let next = service.host();
    assert_eq!(next.hosting.take_over_from_the_last_host(), 0);

    let now = the_only_program(&service.window(&next).await).await;
    assert_eq!((now.process, now.confined), (was.process, was.confined));
}

/// #10465: its route is opened before its confinement stands again, so not one connection of its
/// proxy's goes to where the last host's door was. Only the door and its secret are new: what is
/// never tunneled to, and what is handed over, are as they were, whether it opens or not.
#[tokio::test]
async fn a_forge_route_is_opened_again_or_stays_closed_and_goes_with_its_chat() {
    let again = ForgeEgress {
        port: 4002,
        handoff: "its new secret".into(),
        ..a_forge()
    };
    let door = std::net::SocketAddr::from(([127, 0, 0, 1], 4002));
    let refused = "this machine holds no credential for its repositories now";
    for (opens, stands) in [(Ok(door), again), (Err(refused.to_owned()), a_forge())] {
        let service = Service::new();
        let last = service.host();
        let window = service.window(&last).await;
        let program = window.start_program(a_chat(HOLDING)).await.unwrap();

        let next = service.host();
        *next.routes.opens.lock().unwrap() = Some(opens);
        assert_eq!(next.hosting.take_over_from_the_last_host(), 0);

        assert_eq!(next.confines.seen()[0].confine.plan.forge, Some(stands));
        let asked = format!("{HOLDING} in {PROJECT} by {{\"sentinel\":\"its own\"}}");
        assert_eq!(
            *next.routes.asked.lock().unwrap(),
            [asked, "sweeps 1, held true".to_owned()],
            "what is left is removed once it holds what is its own"
        );

        service.window(&next).await.close(&program).await.unwrap();
        until("its folders are let go of", || {
            !next.routes.held.load(Ordering::SeqCst)
        })
        .await;
    }
}

/// #10603: each host is given what the one before it had, though that one was killed as soon as it
/// had taken the chat back; and what was given to one that says nothing new is given on.
#[tokio::test]
async fn a_forge_route_is_opened_by_what_the_host_just_before_kept_of_it() {
    let service = Service::new();
    let first = service.host();
    let window = service.window(&first).await;
    window.start_program(a_chat(HOLDING)).await.unwrap();
    let mut hosts = Vec::new();
    for (says, given) in [(Some("fewer"), "its own"), (None, "fewer"), (None, "fewer")] {
        let next = service.host();
        *next.routes.kept.lock().unwrap() = says.map(|says| json!({ "sentinel": says }));
        assert_eq!(next.hosting.take_over_from_the_last_host(), 0);

        let asked = next.routes.asked.lock().unwrap().clone();
        let by = format!("by {{\"sentinel\":\"{given}\"}}");
        assert!(asked[0].ends_with(&by), "{asked:?}");
        hosts.push(next);
    }
}

/// #10603: the chat's program is what still runs once its host has crashed, so it is named before
/// the start is answered.
#[tokio::test]
async fn the_program_of_a_chat_with_a_forge_route_is_named_as_what_uses_it() {
    let service = Service::new();
    let host = service.host();
    let window = service.window(&host).await;
    window.start_program(a_chat("run-1")).await.unwrap();
    assert!(host.routes.used.lock().unwrap().is_empty(), "it has none");
    window.start_program(a_chat(HOLDING)).await.unwrap();

    let used = host.routes.used.lock().unwrap().clone();
    let held = window.programs_of(PROJECT).await.unwrap();
    let process = held
        .iter()
        .find(|one| one.confined.is_some())
        .and_then(|one| one.process)
        .expect("it runs");
    let project = service.project.path().to_owned();
    let route = "{\"sentinel\":\"its own\"}".to_owned();
    assert_eq!(used, [(project, process, route)]);
}

/// The other way round: a chat whose confinement will not stand again keeps no route either.
#[tokio::test]
async fn a_route_opened_for_a_chat_that_could_not_run_on_is_let_go_of() {
    let service = Service::new();
    let last = service.host();
    let window = service.window(&last).await;
    window.start_program(a_chat(HOLDING)).await.unwrap();
    let process = the_only_program(&window).await.process;

    let next = service.host();
    next.confines.refuse("its folder is a link now");
    assert_eq!(next.hosting.take_over_from_the_last_host(), 1);
    // It was only just ended, so what notes it on its route is not to keep that (#10603).
    assert_eq!(*next.routes.ended.lock().unwrap(), Vec::from_iter(process));

    // Opened first, and gone again by the time what ended chats left is swept.
    let asked = next.routes.asked.lock().unwrap().clone();
    assert_eq!(asked.len(), 2, "{asked:?}");
    assert!(asked[0].contains("its own"), "{asked:?}");
    assert_eq!(asked[1], "sweeps 1, held false");
}

/// After a crash or a reboot the number the record names may be another process's, which this host
/// has not ended: only one the kernel says is still the one started is told as ended (#10603).
#[tokio::test]
async fn a_program_whose_number_is_another_process_by_now_is_not_told_as_ended_to_the_sweep() {
    let service = Service::new();
    // Its programs are noted with a start the kernel never gave the process of that number.
    let last = service.host_running(StandIns::default());
    let window = service.window(&last).await;
    window.start_program(a_chat("run-1")).await.unwrap();

    let next = service.host();
    assert_eq!(next.hosting.take_over_from_the_last_host(), 1);

    assert_eq!(
        next.runs.ended_left().len(),
        1,
        "it is settled all the same"
    );
    assert_eq!(*next.routes.ended.lock().unwrap(), Vec::<u32>::new());
}

/// Its last host may have been killed with an ended chat's route held still, and names none of it.
#[tokio::test]
async fn what_routes_left_is_swept_where_no_program_was_left() {
    let service = Service::new();
    drop(service.host());

    let next = service.host();
    assert_eq!(next.hosting.take_over_from_the_last_host(), 0);

    assert_eq!(*next.routes.asked.lock().unwrap(), ["sweeps 0, held false"]);
}

/// #10464: what its project's channel holds of a chat is the next host's channel's too, but only of
/// one whose confinement stands again, which is what its asks are held to.
#[tokio::test]
async fn what_the_channel_holds_of_a_confined_chat_is_handed_to_the_next_ones() {
    for (confined, stands, handed) in [(true, true, 1), (true, false, 0), (false, true, 0)] {
        let service = Service::new();
        let last = service.host();
        *last.hooks.3.lock().unwrap() = Some(serde_json::json!({"arms": "gh"}));
        let window = service.window(&last).await;
        if confined {
            confine(&window).await;
            let start = a_confined_chat("run-1");
            window.start_program(start).await.unwrap();
        } else {
            window.start_program(a_chat("run-1")).await.unwrap();
        }

        let next = service.host();
        if !stands {
            next.confines.refuse("its folder is a link now");
        }
        next.hosting.take_over_from_the_last_host();

        let said = next.hooks.said();
        let held = "1 is held to {\"arms\":\"gh\"}, live Some(0)";
        assert_eq!(
            said.iter().filter(|one| *one == held).count(),
            handed,
            "confined {confined}, stands {stands}: {said:?}"
        );
        assert_eq!(
            said.iter().filter(|one| one.contains("held to")).count(),
            handed
        );
    }
}

/// #2226: a stop goes on in the next host, of a chat with a confinement or none.
#[tokio::test]
async fn what_is_kept_of_a_chats_stop_is_handed_to_the_next_ones() {
    for stop in [Some(json!({"deadline": 1})), None] {
        let service = Service::new();
        let last = service.host();
        *last.hooks.4.lock().unwrap() = stop.clone();
        let window = service.window(&last).await;
        window.start_program(a_chat("run-1")).await.unwrap();

        let next = service.host();
        next.hosting.take_over_from_the_last_host();

        let said = next.hooks.said();
        let goes_on = said
            .iter()
            .filter(|one| *one == "1 goes on stopping by {\"deadline\":1}")
            .count();
        assert_eq!(goes_on, usize::from(stop.is_some()), "{said:?}");
    }
}

/// What `hooks` was told a prompt holds, of each chat that ran on.
fn prompts_told(hooks: &Hooks) -> Vec<String> {
    let mut said = hooks.said();
    said.retain(|one| one.contains("holds"));
    said
}

/// The service's host, which runs one program of `kind` whose prompt is known to hold `holds`.
async fn a_host_of(
    service: &Service,
    kind: ProgramKind,
    holds: PromptHolds,
) -> (Host, Client, String) {
    let host = service.host();
    *host.hooks.5.lock().unwrap() = Some(holds);
    let window = service.window(&host).await;
    let program = window
        .start_program(StartProgram {
            run: (kind == ProgramKind::Harness).then(|| "run-1".into()),
            ..StartProgram::of(PROJECT, kind)
        })
        .await
        .unwrap();
    (host, window, program)
}

/// `host` is told to stop, and to be started again.
fn is_started_again(host: &Host) {
    host.restarting.store(true, Ordering::SeqCst);
    assert!(host.hosting.leaves_its_programs());
}

/// Whether a file under `folder` has `what` in it.
fn a_file_says(folder: &Path, what: &str) -> bool {
    std::fs::read_dir(folder).unwrap().any(|one| {
        let one = one.unwrap();
        if one.file_type().unwrap().is_dir() {
            return a_file_says(&one.path(), what);
        }
        std::fs::read(one.path()).is_ok_and(|whole| String::from_utf8_lossy(&whole).contains(what))
    })
}

/// #10601: what a prompt holds is said once, by a host that was only started again.
#[tokio::test]
async fn what_a_prompt_holds_is_handed_over_once_and_only_as_the_host_is_started_again() {
    for holds in [PromptHolds::Nothing, PromptHolds::Something] {
        let service = Service::new();
        let (last, window, program) = a_host_of(&service, ProgramKind::Harness, holds).await;
        // Written down again as something of it changes, which says nothing of its prompt.
        let was = service.store.names();
        let note = ProgramNote(json!({"tab": "one"}));
        window.note_program(&program, note).await.unwrap();
        until("it is written down again", || service.store.names() != was).await;
        assert!(!service.store.text().contains(ITS_PROMPT), "{holds:?}");

        is_started_again(&last);
        assert!(service.store.text().contains(ITS_PROMPT), "{holds:?}");
        for folder in [service.folder.path(), service.project.path()] {
            assert!(!a_file_says(folder, ITS_PROMPT), "{}", folder.display());
        }

        let next = service.host();
        assert_eq!(next.hosting.take_over_from_the_last_host(), 0);
        assert_eq!(
            prompts_told(&next.hooks),
            [format!("the prompt of 1 on codex holds {holds:?}")]
        );
        assert!(!service.store.text().contains(ITS_PROMPT), "{holds:?}");

        // Killed: what was typed into it since is not known to the one after it.
        *next.hooks.5.lock().unwrap() = Some(holds);
        let after = service.host();
        assert_eq!(after.hosting.take_over_from_the_last_host(), 0);
        assert_eq!(prompts_told(&after.hooks), [""; 0]);
    }
}

/// #10601: the host still hears its chats until it is gone, and the next one never hears that line.
#[tokio::test]
async fn a_line_heard_after_a_prompt_was_handed_over_takes_it_back() {
    let service = Service::new();
    let (last, _window, _) = a_host_of(&service, ProgramKind::Harness, PromptHolds::Nothing).await;
    is_started_again(&last);
    assert!(service.store.text().contains(ITS_PROMPT));

    let heard = last.hooks.6.lock().unwrap().take();
    heard.expect("it is told of a line")();

    assert!(!service.store.text().contains(ITS_PROMPT));
    let next = service.host();
    assert_eq!(next.hosting.take_over_from_the_last_host(), 0, "it runs on");
    assert_eq!(prompts_told(&next.hooks), [""; 0]);
}

#[tokio::test]
async fn what_is_typed_into_a_shell_is_never_said_of_it() {
    let service = Service::new();
    let (last, _window, _) = a_host_of(&service, ProgramKind::Shell, PromptHolds::Nothing).await;
    is_started_again(&last);
    assert_eq!(service.store.names().len(), 2, "it is kept");
    assert!(!service.store.text().contains(ITS_PROMPT));
}

/// #10601: a key after what the prompt holds is written down would make it untrue.
#[tokio::test]
async fn a_key_typed_as_the_host_leaves_its_chats_is_refused_and_said_not_to_be_typed() {
    let service = Service::new();
    let (last, window, program) =
        a_host_of(&service, ProgramKind::Harness, PromptHolds::Nothing).await;
    window.write(&program, b"before").await.expect("typed");
    is_started_again(&last);

    let refused = window.write(&program, b"a-late-key").await.unwrap_err();

    assert!(refused.to_string().contains("not typed"), "{refused}");
    assert_eq!(last.runs.last().seen().typed, b"before");
    assert!(!service.store.text().contains("a-late-key"));
    // Nor is a phone's line, which its window is told.
    let typed = window
        .call(Command::TypeIfEmpty {
            project: PROJECT.into(),
            chat: program,
            bytes: b"go on\r".to_vec(),
            known_empty: true,
        })
        .await
        .expect("answered");
    assert_eq!(typed, session::Answer::TypedIfEmpty { typed: false });
}

/// #10601: what a prompt holds is asked once the last key taken is in it, never while one goes in.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_key_that_goes_in_as_the_host_leaves_its_chats_is_in_before_its_prompt_is_asked() {
    let service = Service::new();
    let (last, window, program) =
        a_host_of(&service, ProgramKind::Harness, PromptHolds::Something).await;
    let gate = purlis_host::standin::Latch::default();
    last.runs.last().seen().keys_wait = Some(gate.clone());
    let goes_in = || {
        until("a key goes in", || {
            last.hooks.said().contains(&"1 is typed into".to_owned())
        })
    };
    last.restarting.store(true, Ordering::SeqCst);

    let (key, leaves, ()) = tokio::join!(
        window.write(&program, b"x"),
        async {
            goes_in().await;
            let hosting = last.hosting.clone();
            tokio::task::spawn_blocking(move || hosting.leaves_its_programs())
                .await
                .unwrap()
        },
        async {
            goes_in().await;
            // Long enough for the prompt to be asked too, if nothing held it.
            tokio::time::sleep(Duration::from_millis(300)).await;
            let is_asked = last.hooks.6.lock().unwrap().is_some();
            gate.open();
            assert!(!is_asked, "the key is not in yet");
        }
    );

    key.expect("typed");
    assert!(leaves);
    assert_eq!(last.runs.last().seen().typed, b"x");
    assert!(last.hooks.6.lock().unwrap().is_some(), "it is asked since");
    assert!(service.store.text().contains(ITS_PROMPT));
    window
        .write(&program, b"y")
        .await
        .expect_err("it is closed");
}

/// What waits for its terminal is lost with the host, so the prompt is not as it was followed.
#[tokio::test]
async fn what_a_prompt_holds_is_not_known_while_a_key_is_not_in_its_terminal() {
    let service = Service::new();
    let (last, _window, _) = a_host_of(&service, ProgramKind::Harness, PromptHolds::Nothing).await;
    last.runs.last().seen().keys_are_queued = true;
    is_started_again(&last);
    assert_eq!(service.store.names().len(), 2, "it is kept");
    assert!(!service.store.text().contains(ITS_PROMPT));
}

#[tokio::test]
async fn a_chat_takes_keys_again_where_its_prompt_could_not_be_handed_over() {
    let service = Service::new();
    let (last, window, program) =
        a_host_of(&service, ProgramKind::Harness, PromptHolds::Nothing).await;
    *service.store.4.lock().unwrap() = Some(ITS_PROMPT);
    is_started_again(&last);

    window.write(&program, b"on").await.expect("typed");
    assert_eq!(last.runs.last().seen().typed, b"on");
    let said = last.hooks.said();
    assert!(
        said.contains(&"the prompt of 1 is not known".to_owned()),
        "{said:?}"
    );
    let next = service.host();
    assert_eq!(next.hosting.take_over_from_the_last_host(), 0, "it runs on");
    assert_eq!(prompts_told(&next.hooks), [""; 0]);
}

/// A host that cannot unsay it uses none of it, and keeps nothing that says it.
#[tokio::test]
async fn what_a_prompt_held_is_not_used_where_it_is_still_written_down() {
    let service = Service::new();
    let (last, _window, _) = a_host_of(&service, ProgramKind::Harness, PromptHolds::Nothing).await;
    is_started_again(&last);
    *service.store.4.lock().unwrap() = Some("begun");

    let next = service.host();
    assert_eq!(next.hosting.take_over_from_the_last_host(), 0, "it runs on");

    assert_eq!(prompts_told(&next.hooks), [""; 0]);
    assert!(!service.store.text().contains(ITS_PROMPT));
}

/// What was kept may say it still, as far as this host can tell.
#[tokio::test]
async fn what_a_prompt_held_is_not_used_where_nothing_says_that_it_was_let_go_of() {
    let service = Service::new();
    let (last, _window, _) = a_host_of(&service, ProgramKind::Harness, PromptHolds::Nothing).await;
    is_started_again(&last);
    service.store.5.store(true, Ordering::SeqCst);

    let next = service.host();
    assert_eq!(next.hosting.take_over_from_the_last_host(), 0, "it runs on");

    assert_eq!(prompts_told(&next.hooks), [""; 0]);
    assert!(!service.store.text().contains(ITS_PROMPT));
}

/// What another version wrote costs the chat nothing but what its prompt was known to hold.
#[tokio::test]
async fn a_chat_runs_on_whatever_another_version_said_of_its_prompt() {
    type Changes = fn(&mut serde_json::Value);
    let rows: [(&str, Changes, usize); 4] = [
        (
            "a field from later",
            |left| left["later"] = json!({"a": 1}),
            1,
        ),
        (
            "none, as from before",
            |left| assert!(left.as_object_mut().unwrap().remove("prompt").is_some()),
            0,
        ),
        ("another shape", |left| left["prompt"] = json!("nothing"), 0),
        (
            "a field of its own from later",
            |left| left["prompt"]["later"] = json!(1),
            1,
        ),
    ];
    for (what, change, told) in rows {
        let service = Service::new();
        let (last, _window, _) =
            a_host_of(&service, ProgramKind::Harness, PromptHolds::Nothing).await;
        is_started_again(&last);
        service.store.rewrites(change);

        let next = service.host();

        assert_eq!(next.hosting.take_over_from_the_last_host(), 0, "{what}");
        assert_eq!(prompts_told(&next.hooks).len(), told, "{what}");
    }
}

#[tokio::test]
async fn what_a_prompt_holds_counts_for_the_very_process_it_was_said_of() {
    for (what, other) in [
        ("process", json!(1)),
        ("process_started", json!("another time")),
        ("program", json!("another chat")),
        ("run", json!("another run")),
    ] {
        let service = Service::new();
        let (last, _window, _) =
            a_host_of(&service, ProgramKind::Harness, PromptHolds::Nothing).await;
        is_started_again(&last);
        service.store.rewrites(|left| {
            let was = std::mem::replace(&mut left["begun"]["started"][what], other.clone());
            assert_ne!(was, other, "{what} is another's");
        });

        let next = service.host();
        next.hosting.take_over_from_the_last_host();

        assert_eq!(prompts_told(&next.hooks), [""; 0], "{what}");
    }
}

/// #10495: a host from before the seals kept its chats so, and anything may have changed what it
/// wrote since: its chat is ended, as one whose state was lost is.
#[tokio::test]
async fn a_chat_whose_kept_state_is_not_sealed_is_ended_and_settled() {
    let service = Service::new();
    let last = service.host();
    let window = service.window(&last).await;
    window.start_program(a_chat("run-1")).await.unwrap();
    service.store.3.store(true, Ordering::SeqCst);

    let next = service.host();
    let settled = next.hosting.take_over_from_the_last_host();

    assert_eq!(settled, 1);
    assert_eq!(next.runs.ended_left().len(), 1);
    assert_eq!(*next.told.left.lock().unwrap(), [1]);
    assert!(next.runs.taken_over().is_empty());
    assert_eq!(service.store.names(), [""; 0], "nothing of it is kept");
}

#[tokio::test]
async fn a_program_whose_confinement_will_not_stand_again_is_ended() {
    let service = Service::new();
    let last = service.host();
    let window = service.window(&last).await;
    confine(&window).await;
    window
        .start_program(a_confined_chat("run-1"))
        .await
        .unwrap();

    let next = service.host();
    next.confines.refuse("its folder is a link now");
    let settled = next.hosting.take_over_from_the_last_host();

    assert_eq!(settled, 1);
    assert_eq!(next.runs.ended_left().len(), 1);
    assert_eq!(service.store.names(), [""; 0]);
}

#[tokio::test]
async fn a_program_that_ended_while_no_host_ran_is_settled() {
    let service = Service::new();
    let last = service.host();
    let window = service.window(&last).await;
    window.start_program(a_chat("run-1")).await.unwrap();
    let process = the_only_program(&window).await.process.unwrap();
    let pid = nix::unistd::Pid::from_raw(i32::try_from(process).unwrap());
    nix::sys::signal::kill(pid, nix::sys::signal::Signal::SIGKILL).unwrap();

    let next = service.host();
    let mut settled = 0;
    // Its number stays its own until it is reaped, so the kill is given a moment to land.
    until("its end", || {
        purlis_terminal::session::StillRunning::of(process).is_err()
    })
    .await;
    settled += next.hosting.take_over_from_the_last_host();

    assert_eq!(settled, 1);
    assert!(next.runs.taken_over().is_empty());
}

#[tokio::test]
async fn one_taken_back_is_taken_back_again_and_let_go_of_as_it_ends() {
    let service = Service::new();
    let last = service.host();
    let window = service.window(&last).await;
    let program = window.start_program(a_chat("run-1")).await.unwrap();
    let second = service.host();
    second.hosting.take_over_from_the_last_host();

    let third = service.host();
    let settled = third.hosting.take_over_from_the_last_host();

    assert_eq!(settled, 0);
    let window = service.window(&third).await;
    assert_eq!(the_only_program(&window).await.program, program);
    assert_eq!(service.store.names().len(), 2, "its terminal and its state");
    third.runs.taken_over()[0].ends(Exit::Code(3));
    until("letting go of it", || service.store.names().is_empty()).await;
    assert_eq!(*third.told.ended.lock().unwrap(), [(1, Exit::Code(3))]);
}

#[tokio::test]
async fn a_host_only_started_again_leaves_its_programs_and_one_stopped_does_not() {
    let service = Service::new();
    let host = service.host();
    let window = service.window(&host).await;
    window.start_program(a_chat("run-1")).await.unwrap();
    assert!(!host.hosting.leaves_its_programs(), "it is stopped");

    host.restarting.store(true, Ordering::SeqCst);

    assert!(host.hosting.leaves_its_programs());
    assert!(!host.runs.last().seen().stopped);
    assert!(
        window.start_program(a_chat("run-2")).await.is_err(),
        "nothing starts that would not be kept"
    );
    assert_eq!(service.store.names().len(), 2);
}

#[tokio::test]
async fn what_was_kept_of_a_program_no_record_names_is_let_go_of() {
    let service = Service::new();
    let last = service.host();
    let window = service.window(&last).await;
    window.start_program(a_chat("run-1")).await.unwrap();
    // The host that emptied the record and was killed before it noted anything again.
    std::fs::write(service.folder.path().join("hosts.jsonl"), "").unwrap();

    let next = service.host();
    next.hosting.take_over_from_the_last_host();

    assert_eq!(service.store.names(), [""; 0]);
    assert!(next.runs.taken_over().is_empty());
}

/// #10618: the value of a key its profile hands a chat is its program's alone. What is kept for
/// the next host, and what the project's hooks are told, have the rest of its environment.
#[tokio::test]
async fn a_key_a_chat_was_started_with_is_not_kept_for_the_next_host() {
    let service = Service::new();
    let host = service.host();
    let window = service.window(&host).await;
    window
        .start_program(StartProgram {
            branch_folder: Some(session::BranchFolder {
                repo: "repo".into(),
                piece: "piece".into(),
                branch: "a-branch".into(),
                name: None,
                email: None,
                origin: None,
                base: None,
            }),
            workspace: Some("alpha".into()),
            ..a_chat(ON_A_KEY)
        })
        .await
        .expect("started");

    let mut kept = String::new();
    for one in service.store.0.lock().unwrap().values() {
        let mut file = std::fs::File::from(one.try_clone().unwrap());
        let mut whole = Vec::new();
        if file.rewind().is_ok() && file.read_to_end(&mut whole).is_ok() {
            kept.push_str(&String::from_utf8_lossy(&whole));
        }
    }
    let said = host.hooks.said().join("\n");
    for held in [&kept, &said] {
        assert!(held.contains("its-route"), "the premise: {held}");
        assert!(!held.contains(THE_KEY), "it holds the key: {held}");
    }
}
