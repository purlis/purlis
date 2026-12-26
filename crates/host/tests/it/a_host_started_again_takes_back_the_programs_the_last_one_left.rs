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
use std::io::{Seek, Write};
use std::os::fd::OwnedFd;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use purlis_host::keeping::{Keep, Kept};
use purlis_host::standin::{StandInConfines, StandIns};
use purlis_host::{
    Channel, Compose, Ended, HandOn, Hear, Hosting, Record, RunsOn, Started, ToCompose,
};
use purlis_session_protocol::auth::{Credentials, Scope};
use purlis_session_protocol::link;
use purlis_session_protocol::session::{
    self, Beside, Client, Command, Confine, ConfinePlan, Exit, HeldProgram, Launch, ProgramKind,
    ProgramNote, ReachChange, Reporting, StartProgram,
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
);

impl Store {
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

    /// In a file: not every sandbox a test runs in has memory files.
    fn written(&self, whole: &[u8]) -> std::io::Result<OwnedFd> {
        let mut file = tempfile::tempfile()?;
        file.write_all(whole)?;
        file.rewind()?;
        Ok(file.into())
    }
}

struct Echo;

/// The run of a chat this host composes with a confinement, and with something held beside it, as
/// a chat's forge route is.
const HOLDING: &str = "run-holding";

impl Compose for Echo {
    fn compose(&self, starting: &ToCompose<'_>) -> Result<Spec, String> {
        if starting.start.run.as_deref() == Some(HOLDING) {
            starting.beside.hold(Box::new("its forge route"));
            starting.beside.confine(&a_plan())?;
        }
        Ok(Spec::new("/bin/echo", starting.size))
    }
}

/// What the hook channel was asked, in order, and the run it says its chats are in now.
#[derive(Clone, Default)]
struct Hooks(Arc<Mutex<Vec<String>>>, Arc<Mutex<Option<String>>>);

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

    fn forget(&self, number: u32) {
        self.say(format!("{number} is forgotten"));
    }

    fn did_not_run_on(&self, number: u32) {
        self.say(format!("{number} did not run on"));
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
        let (runs, confines) = (StandIns::with_processes(), StandInConfines::default());
        let (hooks, told) = (Hooks::default(), Told::default());
        let restarting = Arc::new(AtomicBool::new(false));
        let says = Arc::clone(&restarting);
        let hosting = Hosting::kept(
            self.folder.path(),
            Echo,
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
    window.start_program(a_chat("run-1")).await.unwrap();

    let next = service.host();
    let hosting = next.hosting.clone().heeding(StoppedElsewhere);
    let settled = hosting.take_over_from_the_last_host();

    assert_eq!(settled, 1);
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
