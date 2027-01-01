// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A host that is the home of a project opens it as it starts and holds it with no window
//! (#10618, ADR 0134). Whether a project may open is the binary's to say: a
//! stand-in here, and `purlis_core::homeprojects` in `purlis serve`, tested in `purlis-cli`.

#![cfg(unix)]

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use purlis_host::standin::{Latch, Savers, StandIns};
use purlis_host::{
    Channel, ChatAtHome, ChatsHere, Clears, Code, ComesBack, Compose, HandOn, Hear, Homes, Hosting,
    Left, NamedChat, Run, Running, Short, ToCompose,
};
use purlis_session_protocol::auth::{Credentials, Scope};
use purlis_session_protocol::link;
use purlis_session_protocol::session::{
    self, Answer, AtHome, Client, CodeRef, Command, HomeStands, ProgramKind, Refusal, Reporting,
    StartProgram,
};
use purlis_terminal::session::Spec;
use serde_json::{Value, json};
use tokio::io::duplex;
use tokio::task::JoinHandle;

const PROJECT: &str = "01J9PRJCT00000000000000000";
const AFTER: Duration = Duration::from_millis(300);
const PATIENCE: Duration = Duration::from_secs(5);

static HELD: std::sync::LazyLock<Credentials> =
    std::sync::LazyLock::new(|| Credentials::mint().unwrap());

/// Composes every start, and keeps each chat it was told is over, by what it was told.
#[derive(Clone, Default)]
struct Echo(Arc<Mutex<Vec<(&'static str, u32)>>>, Arc<Mutex<Composing>>);

/// A gate a test holds: opened as it goes too, so a test that fails leaves nothing waiting.
#[derive(Default)]
struct Gate(Latch);

impl Drop for Gate {
    fn drop(&mut self) {
        self.0.open();
    }
}

/// How a start is composed, and the runs that were said to be over.
#[derive(Default)]
struct Composing {
    /// How many starts began to be composed.
    begun: usize,
    /// What each waits on, once it has begun.
    waits: Option<Latch>,
    /// What those on one profile wait on, once they have begun.
    waits_on: Option<(&'static str, Latch)>,
    /// Whether none can be composed, once it has waited.
    fails: bool,
    /// Each run that is over: its chat's id and its own.
    over: Vec<(String, Option<String>)>,
}

impl Echo {
    /// Every start waits from now on, as it is composed, until what is answered is opened.
    fn waits(&self) -> Gate {
        let gate = Gate::default();
        self.1.lock().unwrap().waits = Some(gate.0.clone());
        gate
    }

    /// [`Self::waits`], of the starts on `profile` alone.
    fn waits_on(&self, profile: &'static str) -> Gate {
        let gate = Gate::default();
        self.1.lock().unwrap().waits_on = Some((profile, gate.0.clone()));
        gate
    }

    /// Waits until `starts` starts began to be composed.
    async fn has_begun(&self, starts: usize) {
        tokio::time::timeout(PATIENCE, async {
            while self.1.lock().unwrap().begun != starts {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("the start is composed");
    }

    /// Waits until it was told `over` and no more.
    async fn comes_to(&self, over: &[(&'static str, u32)]) {
        tokio::time::timeout(PATIENCE, async {
            while *self.0.lock().unwrap() != over {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("told {:?}, not {over:?}", self.0.lock().unwrap()));
    }
}

impl Compose for Echo {
    fn did_not_start(&self, _: &Path, number: u32, _: &StartProgram) {
        self.0.lock().unwrap().push(("did not start", number));
    }

    fn is_over(&self, _: &Path, number: u32, chat: &str, run: Option<&str>) {
        let run = (chat.to_owned(), run.map(str::to_owned));
        self.1.lock().unwrap().over.push(run);
        self.0.lock().unwrap().push(("is over", number));
    }

    fn compose(&self, starting: &ToCompose<'_>) -> Result<Spec, String> {
        let waits = {
            let mut composing = self.1.lock().unwrap();
            composing.begun += 1;
            let its = composing.waits_on.as_ref();
            let its = its.filter(|(on, _)| starting.start.profile.as_deref() == Some(*on));
            its.map(|(_, gate)| gate.clone())
                .or(composing.waits.clone())
        };
        if let Some(gate) = waits {
            gate.wait();
        }
        if self.1.lock().unwrap().fails || starting.start.profile.as_deref() == Some(FAILS) {
            return Err("it cannot be composed".into());
        }
        // As the core's refuses a profile's key where this host is not the project's home.
        if starting.start.profile.as_deref() == Some(ON_A_KEY) && !starting.beside.is_at_home() {
            return Err("this is not the project's home".into());
        }
        // What a home's start may never say.
        if starting.started_by == purlis_host::THE_HOME {
            let start = starting.start;
            assert!(!start.without_sandbox && start.launch.is_none());
            assert!(start.confinement.is_none() && start.alone.is_empty());
            assert!(start.forge.is_none() && start.tools_allowed.is_none());
        }
        Ok(Spec::new("/bin/echo", starting.size).args([starting
            .start
            .profile
            .as_deref()
            .unwrap_or_default()]))
    }

    /// As the profile it runs on says.
    fn sandbox_of(&self, spec: &Spec, _: bool) -> session::RunSandbox {
        match spec.args.first().and_then(|arg| arg.to_str()) {
            Some(IN_THE_SANDBOX) => session::RunSandbox::By("landlock".into()),
            Some(BY_ITS_PROXY) => session::RunSandbox::By("proxy".into()),
            _ => session::RunSandbox::Off,
        }
    }
}

/// Runs nothing: no terminal is to be had.
struct RunsNothing;

impl Run for RunsNothing {
    fn run(&self, _: Spec) -> Result<Arc<dyn Running>, String> {
        Err("no terminal is to be had".into())
    }
}

/// Lets no program start.
struct RefusesStarts;

impl Code for RefusesStarts {
    fn program_starting(&self, _: &Path) -> Result<(), Refusal> {
        Err(Refusal {
            code: session::NOT_STARTED.into(),
            why: "its first start could not be noted".into(),
            data: None,
        })
    }
    fn take(
        &self,
        _: &Path,
        _: &str,
        _: Option<&Path>,
        refs: &[CodeRef],
        _: Option<&str>,
    ) -> Result<Vec<CodeRef>, Refusal> {
        Ok(refs.to_vec())
    }
    fn give(
        &self,
        _: &Path,
        _: &str,
        _: &[String],
        _: &Path,
    ) -> Result<(Vec<CodeRef>, bool), Refusal> {
        Ok((Vec::new(), false))
    }
}

/// A profile that cannot be composed, and one a test has wait.
const FAILS: &str = "fails";
const HANGS: &str = "hangs";
/// What a start on it runs in.
const IN_THE_SANDBOX: &str = "in-the-sandbox";
const BY_ITS_PROXY: &str = "by-its-proxy";

/// A profile that hands its program a key.
const ON_A_KEY: &str = "on-a-key";

/// How many hook channels are open now, and whether one opens at all.
#[derive(Clone, Default)]
struct Channels(Arc<()>, Arc<AtomicBool>);

impl Channels {
    fn open(&self) -> usize {
        Arc::strong_count(&self.0) - 2
    }
}

impl Hear for Channels {
    fn open(&self, _: &str, _: &Path, _: HandOn) -> Result<Option<Arc<dyn Channel>>, String> {
        if self.1.load(Ordering::SeqCst) {
            return Err("its socket could not be bound".into());
        }
        Ok(Some(Arc::new(OneChannel {
            _open: Arc::clone(&self.0),
            asked: AtomicBool::default(),
        })))
    }
}

/// The chat that may start one, the one being stopped, the one whose stop begins as its start is under
/// way, and the one whose project a window takes meanwhile, before it told the home of it.
const MAY_START: u32 = 3;
const STOPPED: u32 = 4;
const STOPPED_MEANWHILE: u32 = 5;
const NOT_KNOWN_MEANWHILE: u32 = 6;

struct OneChannel {
    /// Counted while it lives.
    _open: Arc<()>,
    /// Whether [`NOT_KNOWN_MEANWHILE`] was asked of already.
    asked: AtomicBool,
}

impl Channel for OneChannel {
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
    fn starts_nothing(&self, number: u32) -> Option<String> {
        let stopped = match number {
            MAY_START | STOPPED_MEANWHILE => false,
            NOT_KNOWN_MEANWHILE => self.asked.swap(true, Ordering::SeqCst),
            _ => true,
        };
        stopped.then(|| "it is being stopped".to_owned())
    }
    fn started_for(&self, asker: u32, _: u32, program: &str) -> Option<String> {
        assert!(!program.is_empty());
        (asker == STOPPED_MEANWHILE).then(|| "it is being stopped".to_owned())
    }
}

/// What a binary keeps: the projects of its list, and those the person approved.
#[derive(Clone, Default)]
struct Keeps(Arc<Mutex<Kept>>);

struct Kept {
    list: Vec<String>,
    approved: Vec<String>,
    /// The list cannot be read.
    unreadable: bool,
    /// A host of another version is the home.
    another_is_the_home: bool,
    /// Whether it is the home cannot be told.
    cannot_tell: bool,
    /// This machine is a desktop's runner.
    paired: bool,
    /// Whether it is one cannot be told.
    cannot_tell_if_paired: bool,
    /// The project is not at the folder it was approved at any more.
    moved: bool,
    /// The highest number dealt in the project, or why it cannot be read.
    dealt: Result<u32, String>,
    /// A number dealt cannot be kept.
    keeps_no_number: bool,
    /// The project in the folder now, where it is not [`PROJECT`].
    now: Option<String>,
    /// The chats kept as this home's, and whether each began.
    chats: Vec<(ChatAtHome, bool)>,
    /// A chat cannot be kept.
    keeps_no_chat: bool,
    /// What keeping a chat waits on, once it is kept.
    keeping_waits: Option<Latch>,
    /// What saying that a chat began waits on, and how many said it.
    beginning_waits: Option<Latch>,
    said_begun: usize,
    /// How many more times that cannot be written.
    fails_to_begin: usize,
    /// The process the last one that began runs as.
    began_as: Option<u32>,
    /// The chats to start again as its host starts, or why they cannot be told.
    back: Result<Vec<ComesBack>, String>,
    /// The chats said to be stopped or closed.
    stopped: Vec<String>,
    /// Each project none of whose chats was said to run, and which were said to all the same.
    none_ran: Vec<(String, Vec<String>)>,
    /// The project whose stops wait, and on what.
    stopping_waits: Option<(String, Latch)>,
    /// How many more times that, or a close, cannot be written.
    fails_to_stop: usize,
    /// What telling the numbers dealt waits on, and how many asked.
    telling_waits: Option<Latch>,
    told_dealt: usize,
    /// How each start went that was said to have.
    went: Vec<(String, bool)>,
}

impl Default for Kept {
    fn default() -> Self {
        Kept {
            list: Vec::new(),
            approved: Vec::new(),
            unreadable: false,
            another_is_the_home: false,
            cannot_tell: false,
            paired: false,
            cannot_tell_if_paired: false,
            moved: false,
            dealt: Ok(0),
            keeps_no_number: false,
            now: None,
            chats: Vec::new(),
            keeps_no_chat: false,
            keeping_waits: None,
            beginning_waits: None,
            said_begun: 0,
            fails_to_begin: 0,
            began_as: None,
            back: Ok(Vec::new()),
            stopped: Vec::new(),
            none_ran: Vec::new(),
            stopping_waits: None,
            fails_to_stop: 0,
            telling_waits: None,
            told_dealt: 0,
            went: Vec::new(),
        }
    }
}

impl Kept {
    fn writes_a_stop(&mut self) -> Result<(), String> {
        if self.fails_to_stop == 0 {
            return Ok(());
        }
        self.fails_to_stop -= 1;
        Err("the disk is full".into())
    }

    fn at_home(&self, path: &str, stands: HomeStands) -> AtHome {
        AtHome {
            project: self.now.clone().unwrap_or_else(|| PROJECT.into()),
            path: path.into(),
            stands,
        }
    }
}

const DIGEST: &str = "what-it-contributes";

impl Homes for Keeps {
    fn is_the_home(&self) -> Result<bool, String> {
        let kept = self.0.lock().unwrap();
        if kept.cannot_tell || kept.paired {
            return Err("this host is no home, or cannot tell".into());
        }
        Ok(!kept.another_is_the_home)
    }

    fn is_a_runners(&self) -> Result<bool, String> {
        let kept = self.0.lock().unwrap();
        if kept.cannot_tell_if_paired {
            return Err("whether this machine is a runner could not be read".into());
        }
        Ok(kept.paired)
    }

    fn still_there(&self, _: &AtHome) -> Result<(), String> {
        if self.0.lock().unwrap().moved {
            return Err("it is not at the folder it was approved at".into());
        }
        Ok(())
    }

    fn kept(&self) -> Result<Vec<AtHome>, String> {
        let kept = self.0.lock().unwrap();
        Ok(kept
            .list
            .iter()
            .map(|path| {
                let stands = if kept.another_is_the_home || kept.cannot_tell || kept.paired {
                    HomeStands::Closed {
                        why: "this host is not the home".into(),
                    }
                } else if kept.approved.contains(path) {
                    HomeStands::Open
                } else {
                    HomeStands::Closed {
                        why: "it has not been approved on this machine".into(),
                    }
                };
                kept.at_home(path, stands)
            })
            .collect())
    }

    fn open(&self, path: &Path, approving: Option<&str>) -> Result<AtHome, String> {
        let path = path.display().to_string();
        let mut kept = self.0.lock().unwrap();
        match approving {
            Some(DIGEST) => kept.approved.push(path.clone()),
            Some(_) => return Err("it changed while you were reading it".into()),
            None => {}
        }
        if !kept.approved.contains(&path) {
            let asks = HomeStands::Asks {
                digest: DIGEST.into(),
                first: true,
                contributes: json!({}),
            };
            return Ok(kept.at_home(&path, asks));
        }
        if !kept.list.contains(&path) {
            kept.list.push(path.clone());
        }
        Ok(kept.at_home(&path, HomeStands::Open))
    }

    fn dealt(&self, _: &Path) -> Result<u32, String> {
        let waits = {
            let mut kept = self.0.lock().unwrap();
            kept.told_dealt += 1;
            kept.telling_waits.clone()
        };
        if let Some(gate) = waits {
            gate.wait();
        }
        self.0.lock().unwrap().dealt.clone()
    }

    fn deals(&self, _: &Path, number: u32, _: Option<&str>) -> Result<(), String> {
        let mut kept = self.0.lock().unwrap();
        if kept.keeps_no_number {
            return Err("the number could not be kept".into());
        }
        kept.dealt = kept.dealt.clone().map(|dealt| dealt.max(number));
        Ok(())
    }

    fn starts(&self, _: &Path, chat: &ChatAtHome) -> Result<(), String> {
        let mut kept = self.0.lock().unwrap();
        if kept.keeps_no_chat {
            return Err("the chat could not be kept".into());
        }
        kept.chats.push((chat.clone(), false));
        let waits = kept.keeping_waits.clone();
        drop(kept);
        if let Some(gate) = waits {
            gate.wait();
        }
        Ok(())
    }

    fn began(
        &self,
        _: &Path,
        id: &str,
        run: Option<&str>,
        process: Option<u32>,
    ) -> Result<(), String> {
        let waits = {
            let mut kept = self.0.lock().unwrap();
            kept.said_begun += 1;
            if kept.fails_to_begin > 0 {
                kept.fails_to_begin -= 1;
                return Err("the disk is full".into());
            }
            kept.began_as = process;
            kept.beginning_waits.clone()
        };
        if let Some(gate) = waits {
            gate.wait();
        }
        let mut kept = self.0.lock().unwrap();
        let mut chats = kept.chats.iter_mut();
        let chat = chats.find(|(chat, _)| chat.id == id && chat.run.as_deref() == run);
        chat.expect("kept before it began").1 = true;
        Ok(())
    }

    fn is_over(&self, _: &Path, id: &str, run: Option<&str>) -> Result<(), String> {
        let mut kept = self.0.lock().unwrap();
        kept.chats
            .retain(|(chat, _)| chat.id != id || chat.run.as_deref() != run);
        Ok(())
    }

    fn stopped(&self, path: &Path, id: &str) -> Result<(), String> {
        let waits = self.0.lock().unwrap().stopping_waits.clone();
        if let Some((_, gate)) = waits.filter(|(its, _)| Path::new(its) == path) {
            gate.wait();
        }
        let mut kept = self.0.lock().unwrap();
        kept.writes_a_stop()?;
        kept.stopped.push(id.to_owned());
        Ok(())
    }

    fn none_runs(
        &self,
        path: &Path,
        but: &std::collections::HashSet<String>,
    ) -> Result<(), String> {
        let mut kept = self.0.lock().unwrap();
        kept.writes_a_stop()?;
        let but = but.iter().cloned().collect();
        kept.none_ran.push((path.display().to_string(), but));
        Ok(())
    }

    fn start_went(&self, _: &Path, id: &str, _: Option<&str>, started: bool) -> Result<(), String> {
        self.0.lock().unwrap().went.push((id.to_owned(), started));
        Ok(())
    }

    fn come_back(
        &self,
        _: &Path,
        _: &std::collections::HashSet<String>,
    ) -> Result<Vec<ComesBack>, String> {
        self.0.lock().unwrap().back.clone()
    }

    /// As the core's: by the path as it was said, then by the project that path is in now.
    fn leave(&self, path: &Path) -> Left {
        let mut kept = self.0.lock().unwrap();
        let on_the_list = kept.list.iter().find(|one| path.starts_with(one)).cloned();
        let root = on_the_list.clone().map_or(path.to_owned(), Into::into);
        if kept.unreadable {
            let was = Err("the list could not be read".into());
            return Left { root, was };
        }
        kept.list.retain(|one| Some(one) != on_the_list.as_ref());
        Left {
            root,
            was: Ok(on_the_list.is_some()),
        }
    }
}

struct Home {
    hosting: Hosting,
    composes: Echo,
    runs: StandIns,
    channels: Channels,
    savers: Savers,
    keeps: Keeps,
    _project: tempfile::TempDir,
    path: String,
}

fn a_home() -> Home {
    let keeps = Keeps::default();
    a_home_asking(keeps.clone(), keeps)
}

/// A home that asks `homes`, which keeps its projects in `keeps`.
fn a_home_asking(homes: impl Homes, keeps: Keeps) -> Home {
    let runs = StandIns::default();
    a_home_running(runs.clone(), runs, homes, keeps)
}

/// [`a_home_asking`], which runs its programs in `run`.
fn a_home_running(run: impl Run, runs: StandIns, homes: impl Homes, keeps: Keeps) -> Home {
    let (composes, channels) = (Echo::default(), Channels::default());
    let project = tempfile::tempdir().unwrap();
    let path = std::fs::canonicalize(project.path())
        .unwrap()
        .join("project");
    std::fs::create_dir(&path).unwrap();
    let savers = Savers::default();
    Home {
        hosting: Hosting::hearing_with(composes.clone(), run, channels.clone())
            .saving_with(savers.clone())
            .being_home_with(homes),
        composes,
        runs,
        channels,
        savers,
        keeps,
        _project: project,
        path: path.display().to_string(),
    }
}

impl Home {
    /// The host as it starts, its project kept and approved already.
    fn started_with_its_project(self) -> Home {
        {
            let mut kept = self.keeps.0.lock().unwrap();
            kept.list.push(self.path.clone());
            kept.approved.push(self.path.clone());
        }
        self.hosting.open_its_projects();
        self
    }

    async fn linked(&self) -> Client {
        self.linked_until_it_ends().await.0
    }

    /// A device's link, and what ends once the host has let go of all the link held.
    async fn linked_until_it_ends(&self) -> (Client, JoinHandle<()>) {
        self.linked_as(Scope::LocalUi).await
    }

    /// [`Self::linked_until_it_ends`], of a client of `scope`.
    async fn linked_as(&self, scope: Scope) -> (Client, JoinHandle<()>) {
        let (a, b) = duplex(256 * 1024);
        let (client, served) = tokio::join!(
            link::connect(a, session::speaks(), scope, HELD.of(scope)),
            link::serve_any(b, session::speaks(), &HELD)
        );
        let hosting = self.hosting.clone();
        let serving = tokio::spawn(async move {
            let _ = session::serve(served.unwrap(), hosting, None).await;
        });
        (Client::new(client.unwrap()).0, serving)
    }

    async fn opens(&self, on: &Client, approving: Option<&str>) -> Result<HomeStands, String> {
        let asked = Command::OpenAtHome {
            path: self.path.clone(),
            approving: approving.map(str::to_owned),
        };
        match on.call(asked).await {
            Ok(Answer::AtHome(one)) => {
                assert_eq!((one.project.as_str(), &one.path), (PROJECT, &self.path));
                Ok(one.stands)
            }
            Ok(other) => panic!("{other:?}"),
            Err(why) => Err(why.to_string()),
        }
    }

    /// Waits until `open` hook channels are open, asked by nobody.
    async fn comes_to(&self, open: usize) {
        tokio::time::timeout(PATIENCE, async {
            while self.channels.open() != open {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("{} channels are open, not {open}", self.channels.open()));
    }

    /// Waits until it lists `chats` chats.
    async fn lists(&self, chats: usize) {
        let device = self.linked().await;
        tokio::time::timeout(PATIENCE, async {
            while device.list().await.unwrap().len() != chats {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("they are listed");
    }

    async fn projects(&self, on: &Client) -> Vec<AtHome> {
        match on.call(Command::HomeProjects).await.unwrap() {
            Answer::HomeProjects(projects) => projects,
            other => panic!("{other:?}"),
        }
    }
}

async fn starts(on: &Client) -> Result<String, String> {
    on.start_program(StartProgram {
        number: Some(1),
        ..StartProgram::of(PROJECT, ProgramKind::Harness)
    })
    .await
    .map_err(|why| why.to_string())
}

/// `on` goes, and the host lets go of what its link held.
async fn goes(on: Client, serving: JoinHandle<()>) {
    drop(on);
    tokio::time::timeout(PATIENCE, serving)
        .await
        .expect("its link ends")
        .unwrap();
}

#[tokio::test]
async fn a_home_opens_its_project_as_it_starts_and_its_chat_goes_on_with_nobody_linked() {
    let home = a_home().started_with_its_project();
    assert_eq!(home.channels.open(), 1, "held with nobody linked");

    // A device that never holds the project starts a chat in it, and goes.
    let (device, serving) = home.linked_until_it_ends().await;
    starts(&device).await.expect("it starts at home");
    goes(device, serving).await;

    assert!(!home.runs.last().seen().stopped, "its chat goes on");
    assert_eq!(home.channels.open(), 1, "and it is heard");
    let device = home.linked().await;
    assert_eq!(device.list().await.unwrap()[0].state, "running");
}

#[tokio::test]
async fn a_kept_project_that_may_not_open_stays_closed_and_says_why() {
    let home = a_home();
    home.keeps.0.lock().unwrap().list.push(home.path.clone());
    home.hosting.open_its_projects();

    assert_eq!(home.channels.open(), 0);
    let device = home.linked().await;
    let [one] = &home.projects(&device).await[..] else {
        panic!("one project is kept");
    };
    assert!(
        matches!(&one.stands, HomeStands::Closed { why } if why.contains("not been approved")),
        "{one:?}"
    );
    starts(&device).await.expect_err("nothing starts in it");
}

#[tokio::test]
async fn a_project_nobody_approved_opens_at_home_only_with_the_yes_to_what_was_shown() {
    let home = a_home();
    let device = home.linked().await;

    let asks = home.opens(&device, None).await.unwrap();
    assert!(matches!(&asks, HomeStands::Asks { digest, .. } if digest == DIGEST));
    home.opens(&device, Some("something else"))
        .await
        .unwrap_err();
    assert_eq!(home.channels.open(), 0, "nothing opened yet");
    assert!(home.projects(&device).await.is_empty());

    assert_eq!(
        home.opens(&device, Some(DIGEST)).await.unwrap(),
        HomeStands::Open
    );
    assert_eq!(home.channels.open(), 1);
    assert_eq!(home.projects(&device).await[0].stands, HomeStands::Open);
}

#[tokio::test]
async fn a_window_holds_the_homes_project_as_it_is_and_letting_go_leaves_it_open() {
    let home = a_home().started_with_its_project();
    let device = home.linked().await;
    starts(&device).await.unwrap();

    let window = home.linked().await;
    window.hold_project(PROJECT, &home.path).await.unwrap();
    assert_eq!(home.channels.open(), 1, "one copy of it");
    assert_eq!(window.programs_of(PROJECT).await.unwrap().len(), 1);
    window
        .call(Command::LetGoOfProject {
            project: PROJECT.into(),
        })
        .await
        .unwrap();

    assert_eq!(home.channels.open(), 1);
    assert!(!home.runs.last().seen().stopped);
}

#[tokio::test]
async fn a_project_a_host_is_no_more_the_home_of_goes_once_no_window_holds_it() {
    let home = a_home().started_with_its_project();
    // A window that comes and goes changes nothing while this host is its home.
    let (window, serving) = home.linked_until_it_ends().await;
    window.hold_project(PROJECT, &home.path).await.unwrap();
    goes(window, serving).await;
    assert_eq!(home.channels.open(), 1, "its home holds it");

    let (window, serving) = home.linked_until_it_ends().await;
    window.hold_project(PROJECT, &home.path).await.unwrap();
    window
        .call(Command::LeaveHome {
            path: home.path.clone(),
        })
        .await
        .unwrap();
    assert!(home.projects(&window).await.is_empty());
    assert_eq!(home.channels.open(), 1, "the window holds it still");
    goes(window, serving).await;
    assert_eq!(home.channels.open(), 0);
}

#[tokio::test]
async fn a_host_that_is_no_home_opens_nothing_at_one() {
    let hosting = Hosting::hearing_with(Echo::default(), StandIns::default(), Channels::default());
    let home = Home {
        hosting,
        ..a_home()
    };
    let device = home.linked().await;
    let why = home.opens(&device, None).await.unwrap_err();
    assert!(why.contains("is the home of no project"), "{why}");
}

/// Keeps, whose `open` has kept the project and then waits to be let on.
struct KeptAndWaiting {
    keeps: Keeps,
    has_kept: tokio::sync::mpsc::UnboundedSender<()>,
    goes_on: Mutex<std::sync::mpsc::Receiver<()>>,
}

impl Homes for KeptAndWaiting {
    fn is_the_home(&self) -> Result<bool, String> {
        self.keeps.is_the_home()
    }
    fn is_a_runners(&self) -> Result<bool, String> {
        self.keeps.is_a_runners()
    }
    fn still_there(&self, one: &AtHome) -> Result<(), String> {
        self.keeps.still_there(one)
    }
    fn dealt(&self, path: &Path) -> Result<u32, String> {
        self.keeps.dealt(path)
    }
    fn deals(&self, path: &Path, number: u32, chat: Option<&str>) -> Result<(), String> {
        self.keeps.deals(path, number, chat)
    }
    fn starts(&self, path: &Path, chat: &ChatAtHome) -> Result<(), String> {
        self.keeps.starts(path, chat)
    }
    fn began(
        &self,
        path: &Path,
        id: &str,
        run: Option<&str>,
        process: Option<u32>,
    ) -> Result<(), String> {
        self.keeps.began(path, id, run, process)
    }
    fn is_over(&self, path: &Path, id: &str, run: Option<&str>) -> Result<(), String> {
        self.keeps.is_over(path, id, run)
    }
    fn kept(&self) -> Result<Vec<AtHome>, String> {
        self.keeps.kept()
    }
    fn open(&self, path: &Path, approving: Option<&str>) -> Result<AtHome, String> {
        let opened = self.keeps.open(path, approving);
        self.has_kept.send(()).unwrap();
        self.goes_on.lock().unwrap().recv().unwrap();
        opened
    }
    fn leave(&self, path: &Path) -> Left {
        self.keeps.leave(path)
    }
}

#[test]
fn a_project_left_while_it_is_being_opened_is_not_held() {
    // One thread for what blocks, so what is asked of it is done in the order it was asked: a
    // leave let through while the project is being opened is done before the project is held.
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .max_blocking_threads(1)
        .build()
        .unwrap()
        .block_on(async {
            let (has_kept, mut kept) = tokio::sync::mpsc::unbounded_channel();
            let (go_on, goes_on) = std::sync::mpsc::channel();
            let keeps = Keeps::default();
            let waiting = KeptAndWaiting {
                keeps: keeps.clone(),
                has_kept,
                goes_on: Mutex::new(goes_on),
            };
            let home = a_home_asking(waiting, keeps);
            assert_eq!(home.channels.open(), 0);
            let device = home.linked().await;

            let leaves = async {
                kept.recv().await.unwrap();
                let left = device.call(Command::LeaveHome {
                    path: home.path.clone(),
                });
                let let_on = async {
                    // Answered after the host has taken the leave, which came first.
                    let _ = device.programs_of(PROJECT).await;
                    go_on.send(()).unwrap();
                };
                tokio::join!(left, let_on).0
            };
            let (opened, left) = tokio::join!(home.opens(&device, Some(DIGEST)), leaves);

            assert_eq!(opened.unwrap(), HomeStands::Open);
            left.unwrap();
            assert!(home.keeps.0.lock().unwrap().list.is_empty());
            assert_eq!(home.channels.open(), 0, "off the list, so held no more");
        });
}

/// `on` asks for this host to be the home of the project at `path` no more.
async fn leaves(on: &Client, path: &str) -> Result<(), String> {
    on.call(Command::LeaveHome { path: path.into() })
        .await
        .map(|answered| assert!(matches!(answered, Answer::Done)))
        .map_err(|why| why.to_string())
}

#[tokio::test]
async fn a_project_left_by_a_folder_in_it_is_held_no_more() {
    let home = a_home().started_with_its_project();
    let device = home.linked().await;
    let sub = Path::new(&home.path).join("sub");
    std::fs::create_dir(&sub).unwrap();

    leaves(&device, sub.to_str().unwrap()).await.unwrap();

    assert!(home.projects(&device).await.is_empty());
    assert_eq!(home.channels.open(), 0, "off the list, so held no more");
}

#[tokio::test]
async fn a_project_whose_folder_moved_and_is_a_link_now_is_left_by_the_path_it_was_kept_by() {
    let home = a_home().started_with_its_project();
    let device = home.linked().await;
    let moved = Path::new(&home.path).with_file_name("moved");
    std::fs::rename(&home.path, &moved).unwrap();
    std::os::unix::fs::symlink(&moved, &home.path).unwrap();

    leaves(&device, &home.path).await.unwrap();

    assert_eq!(home.channels.open(), 0, "off the list, so held no more");
}

#[tokio::test]
async fn a_project_left_while_the_list_cannot_be_read_is_held_no_more_and_the_error_is_said() {
    let home = a_home().started_with_its_project();
    let device = home.linked().await;
    home.keeps.0.lock().unwrap().unreadable = true;

    let why = leaves(&device, &home.path).await.unwrap_err();

    assert!(why.contains("could not be read"), "{why}");
    assert!(why.contains("held here no more"), "{why}");
    assert_eq!(home.channels.open(), 0);
}

#[tokio::test]
async fn a_project_nobody_holds_once_its_home_left_it_is_saved_no_more() {
    let home = a_home().started_with_its_project();
    let (window, serving) = home.linked_until_it_ends().await;
    window.hold_project(PROJECT, &home.path).await.unwrap();
    window
        .call(Command::StartSaving {
            project: PROJECT.into(),
        })
        .await
        .unwrap();
    goes(window, serving).await;
    assert_eq!(
        home.savers.running(),
        1,
        "a window that ends leaves it saved"
    );

    let device = home.linked().await;
    leaves(&device, &home.path).await.unwrap();

    assert_eq!(home.savers.running(), 0);
}

#[tokio::test]
async fn an_old_versions_host_that_is_a_home_stops_once_no_chat_runs_in_it() {
    let home = a_home().started_with_its_project();
    let stops = |newer: bool| {
        tokio::time::timeout(
            AFTER * 10,
            home.hosting.until_superseded_and_idle(AFTER, move || newer),
        )
    };
    stops(false)
        .await
        .expect_err("nothing newer is installed: it stays the home");

    stops(true).await.expect("it makes way for the newer one");
}

#[tokio::test]
async fn a_host_opens_its_projects_once_the_other_versions_host_is_the_home_no_more() {
    let home = a_home();
    home.keeps.0.lock().unwrap().another_is_the_home = true;
    let home = home.started_with_its_project();
    assert_eq!(home.channels.open(), 0, "the other one hears its chats");

    home.keeps.0.lock().unwrap().another_is_the_home = false;

    home.comes_to(1).await;
    let device = home.linked().await;
    assert_eq!(home.projects(&device).await[0].stands, HomeStands::Open);
}

#[tokio::test]
async fn a_host_that_could_not_tell_at_its_start_opens_its_projects_once_it_is_the_home() {
    let home = a_home();
    home.keeps.0.lock().unwrap().cannot_tell = true;
    let home = home.started_with_its_project();
    assert_eq!(home.channels.open(), 0);

    // Told no at first, and then nothing again: neither ends the wait.
    {
        let mut kept = home.keeps.0.lock().unwrap();
        (kept.cannot_tell, kept.another_is_the_home) = (false, true);
    }
    tokio::time::sleep(Duration::from_millis(1200)).await;
    home.keeps.0.lock().unwrap().cannot_tell = true;
    tokio::time::sleep(Duration::from_millis(1200)).await;
    {
        let mut kept = home.keeps.0.lock().unwrap();
        (kept.cannot_tell, kept.another_is_the_home) = (false, false);
    }

    home.comes_to(1).await;
}

#[tokio::test]
async fn a_host_paired_while_it_runs_is_the_home_of_no_project_from_then_on() {
    let home = a_home().started_with_its_project();
    assert_eq!(home.channels.open(), 1);

    home.keeps.0.lock().unwrap().paired = true;

    home.comes_to(0).await;
    let device = home.linked().await;
    assert!(matches!(
        home.projects(&device).await[0].stands,
        HomeStands::Closed { .. }
    ));
}

#[tokio::test]
async fn a_home_opens_a_project_only_at_the_folder_it_was_approved_at() {
    let home = a_home();
    home.keeps.0.lock().unwrap().moved = true;
    let home = home.started_with_its_project();
    assert_eq!(home.channels.open(), 0);

    let device = home.linked().await;
    let stands = home.opens(&device, None).await.unwrap();
    assert!(
        matches!(&stands, HomeStands::Closed { why } if why.contains("approved at")),
        "{stands:?}"
    );
    assert_eq!(home.channels.open(), 0);
}

#[tokio::test]
async fn a_project_whose_hooks_cannot_be_heard_stands_closed_and_says_why() {
    let home = a_home();
    home.channels.1.store(true, Ordering::SeqCst);
    let home = home.started_with_its_project();

    let device = home.linked().await;
    let [one] = &home.projects(&device).await[..] else {
        panic!("one project is kept");
    };
    assert!(
        matches!(&one.stands, HomeStands::Closed { why } if why.contains("could not be bound")),
        "{one:?}"
    );

    home.channels.1.store(false, Ordering::SeqCst);
    assert_eq!(home.opens(&device, None).await.unwrap(), HomeStands::Open);
    assert_eq!(home.projects(&device).await[0].stands, HomeStands::Open);
}

#[tokio::test]
async fn a_folder_with_another_project_in_it_now_is_held_once() {
    const OTHER: &str = "01J9PRJCT00000000000000001";
    let home = a_home().started_with_its_project();
    let device = home.linked().await;
    let chat = starts(&device).await.unwrap();
    home.keeps.0.lock().unwrap().now = Some(OTHER.into());
    let opens = || async {
        let asked = Command::OpenAtHome {
            path: home.path.clone(),
            approving: None,
        };
        match device.call(asked).await.unwrap() {
            Answer::AtHome(one) => one,
            other => panic!("{other:?}"),
        }
    };

    // The chat of the one that was there is heard where the other would be.
    let one = opens().await;
    assert_eq!(one.project, OTHER);
    assert!(
        matches!(&one.stands, HomeStands::Closed { why } if why.contains("another project")),
        "{one:?}"
    );
    assert_eq!(home.channels.open(), 1);
    assert_eq!(home.projects(&device).await[0].stands, one.stands);

    device.close(&chat).await.unwrap();
    assert_eq!(opens().await.stands, HomeStands::Open);
    // Its channel goes once the closed chat's end is settled, which the close doesn't wait for.
    tokio::time::timeout(PATIENCE, async {
        while home.channels.open() != 1 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the one that was there is held no more");
}

/// A start that leaves its number to the host.
async fn starts_unnumbered(on: &Client) -> Result<(), String> {
    on.start_program(StartProgram::of(PROJECT, ProgramKind::Harness))
        .await
        .map(|_| ())
        .map_err(|why| why.to_string())
}

#[tokio::test]
async fn a_home_that_starts_again_deals_no_number_a_chat_had_before() {
    let home = a_home();
    home.keeps.0.lock().unwrap().dealt = Ok(7);
    let home = home.started_with_its_project();
    let device = home.linked().await;

    starts_unnumbered(&device).await.unwrap();

    assert_eq!(device.list().await.unwrap()[0].number, Some(8));
    assert_eq!(home.keeps.0.lock().unwrap().dealt, Ok(8), "kept");
    let dealt = device
        .call(Command::Deal {
            project: PROJECT.into(),
        })
        .await
        .unwrap();
    assert!(matches!(dealt, Answer::Dealt { number: 9 }), "{dealt:?}");
}

#[tokio::test]
async fn a_home_starts_no_chat_whose_number_cannot_be_told_or_kept_and_says_why() {
    let home = a_home().started_with_its_project();
    let device = home.linked().await;

    home.keeps.0.lock().unwrap().dealt = Err("the record could not be read".into());
    let why = starts_unnumbered(&device).await.unwrap_err();
    assert!(why.contains("the record could not be read"), "{why}");
    let why = starts(&device).await.unwrap_err();
    assert!(why.contains("the record could not be read"), "{why}");

    {
        let mut kept = home.keeps.0.lock().unwrap();
        (kept.dealt, kept.keeps_no_number) = (Ok(0), true);
    }
    let why = starts_unnumbered(&device).await.unwrap_err();
    assert!(why.contains("the number could not be kept"), "{why}");
    assert!(device.list().await.unwrap().is_empty(), "nothing ran");
}

/// Whoever starts a chat, it is composed as its home's where this host is the project's home, and
/// not where only a window holds the project.
#[tokio::test]
async fn a_start_is_composed_as_its_homes_only_where_this_host_is_the_home() {
    let on_a_key = || StartProgram {
        profile: Some(ON_A_KEY.into()),
        ..StartProgram::of(PROJECT, ProgramKind::Harness)
    };
    let home = a_home().started_with_its_project();
    let device = home.linked().await;
    device.start_program(on_a_key()).await.expect("at its home");

    let no_home = a_home();
    let window = no_home.linked().await;
    window.hold_project(PROJECT, &no_home.path).await.unwrap();
    let why = window.start_program(on_a_key()).await.unwrap_err();
    assert!(why.to_string().contains("not the project's home"), "{why}");
}

/// #2226: a home starts a chat of its own accord, with no device linked, under what holds for a
/// device's start: its numbers, its project's place and the stop of every agent.
#[tokio::test]
async fn a_home_starts_a_chat_itself_with_nobody_linked() {
    let home = a_home();
    home.keeps.0.lock().unwrap().dealt = Ok(7);
    let home = home.started_with_its_project();
    let a_chat = || NamedChat {
        profile: Some(ON_A_KEY.into()),
        ..a_named_chat()
    };

    let started = home.hosting.start_as_home(a_chat(), None).await.unwrap();

    assert!(
        matches!(
            started,
            Answer::ProgramStarted {
                number: Some(8),
                ..
            }
        ),
        "{started:?}"
    );
    let device = home.linked().await;
    device.call(Command::StopAll).await.unwrap();
    let why = home
        .hosting
        .start_as_home(a_chat(), None)
        .await
        .unwrap_err();
    assert_eq!(why.code, session::STOPPED);
}

/// #2226: a home starts nothing for a chat that is being stopped, and what it began to start for one
/// that is stopped meanwhile is ended.
#[tokio::test]
async fn a_home_starts_no_chat_for_one_that_is_being_stopped() {
    let home = a_home().started_with_its_project();
    let starts = |asker| home.hosting.start_as_home(a_named_chat(), Some(asker));

    let why = starts(STOPPED).await.unwrap_err();
    assert_eq!(why.code, session::NOT_STARTED);
    assert!(why.why.contains("it is being stopped"), "{why:?}");
    assert!(home.runs.ran().is_empty(), "nothing ran");

    let why = starts(STOPPED_MEANWHILE).await.unwrap_err();
    assert!(why.why.contains("it is being stopped"), "{why:?}");
    assert_eq!(home.runs.ran().len(), 1, "it had begun");
    let device = home.linked().await;
    assert!(device.list().await.unwrap().is_empty(), "and it is closed");
    let kept = || home.keeps.0.lock().unwrap().chats.len();
    assert_eq!(kept(), 0, "nor does it come back as the home starts again");

    starts(MAY_START).await.expect("a chat nobody stops may");
    assert_eq!(kept(), 1);
}

/// #2226: a window that takes the project as a home starts a chat has not told it of the chat that asks.
/// That is no stop of it, so what was started stays.
#[tokio::test]
async fn a_chat_a_home_started_stays_where_a_window_took_the_project_meanwhile() {
    let home = a_home().started_with_its_project();

    let started = home
        .hosting
        .start_as_home(a_named_chat(), Some(NOT_KNOWN_MEANWHILE))
        .await;

    assert!(started.is_ok(), "{started:?}");
    let device = home.linked().await;
    assert_eq!(device.list().await.unwrap().len(), 1);
}

fn a_named_chat() -> NamedChat {
    NamedChat {
        project: PROJECT.into(),
        ..NamedChat::default()
    }
}

#[tokio::test]
async fn a_host_starts_nothing_itself_where_it_is_not_the_home() {
    let host = a_home();
    let window = host.linked().await;
    window.hold_project(PROJECT, &host.path).await.unwrap();
    let why = host
        .hosting
        .start_as_home(a_named_chat(), None)
        .await
        .unwrap_err();
    assert_eq!(why.code, session::NO_SUCH_PROJECT);
}

/// What refuses a device's start before its program refuses the home's own.
#[tokio::test]
async fn a_home_starts_nothing_itself_where_its_start_cannot_be_noted() {
    let home = a_home();
    let projects = Path::new(&home.path).parent().unwrap().to_owned();
    let home = Home {
        hosting: home
            .hosting
            .clone()
            .keeping_projects_in(projects)
            .moving_code_with(RefusesStarts),
        ..home
    }
    .started_with_its_project();

    let why = home
        .hosting
        .start_as_home(a_named_chat(), None)
        .await
        .unwrap_err();

    assert!(why.why.contains("could not be noted"), "{why:?}");
    assert!(home.runs.ran().is_empty());
}

/// A full disk, on which a clearing finds something to clear where `clears`.
struct FullDisk {
    clears: bool,
    is_full: AtomicBool,
}

impl Clears for FullDisk {
    fn look(&self, _: &dyn ChatsHere) -> Duration {
        Duration::from_secs(3600)
    }
    fn short(&self, _: &Path, _: u64) -> Option<Short> {
        self.is_full.load(Ordering::SeqCst).then_some(Short {
            free: 5,
            below_floor: true,
        })
    }
    fn make_room(&self, _: &dyn ChatsHere, _: u64, _: Duration) {
        self.is_full.store(!self.clears, Ordering::SeqCst);
    }
}

/// #10752: a start nobody linked asks for has room made for it too, or starts nothing.
#[tokio::test]
async fn a_home_makes_room_for_a_chat_it_starts_itself_or_starts_nothing() {
    for clears in [true, false] {
        let home = a_home();
        let projects = Path::new(&home.path).parent().unwrap().to_owned();
        let home = Home {
            hosting: home
                .hosting
                .clone()
                .keeping_projects_in(projects)
                .clearing_with(FullDisk {
                    clears,
                    is_full: AtomicBool::new(true),
                }),
            ..home
        }
        .started_with_its_project();

        let started = home.hosting.start_as_home(a_named_chat(), None).await;

        if clears {
            started.expect("room is made for it");
            continue;
        }
        let refused = started.expect_err("there is no room to be made");
        assert_eq!(refused.code, session::NO_ROOM, "{refused:?}");
        assert_eq!(refused.data().free, Some(5));
        assert!(home.runs.ran().is_empty());
    }
}

/// A start of chat `number`, by the window's word.
async fn starts_as(on: &Client, number: u32) -> Result<(), String> {
    on.start_program(StartProgram {
        number: Some(number),
        ..StartProgram::of(PROJECT, ProgramKind::Harness)
    })
    .await
    .map(|_| ())
    .map_err(|why| why.to_string())
}

#[tokio::test]
async fn a_number_far_past_a_homes_last_is_refused_and_the_next_start_is_dealt_the_next() {
    let home = a_home();
    home.keeps.0.lock().unwrap().dealt = Ok(7);
    let home = home.started_with_its_project();
    let device = home.linked().await;

    let why = starts_as(&device, u32::MAX).await.unwrap_err();
    assert!(why.contains("far past"), "{why}");
    device
        .call(Command::DealtAlready {
            project: PROJECT.into(),
            dealt: u32::MAX,
        })
        .await
        .unwrap();

    starts_unnumbered(&device).await.unwrap();
    assert_eq!(device.list().await.unwrap()[0].number, Some(8));
    starts_as(&device, 12)
        .await
        .expect("a window deals a few of its own");
    assert_eq!(home.keeps.0.lock().unwrap().dealt, Ok(12));
}

/// Where the home cannot tell whether this machine is a runner now, it holds its projects still and
/// hands no key.
#[tokio::test]
async fn a_home_that_cannot_tell_if_it_is_a_runner_hands_no_key() {
    let home = a_home().started_with_its_project();
    let device = home.linked().await;
    home.keeps.0.lock().unwrap().cannot_tell_if_paired = true;

    let why = device
        .start_program(StartProgram {
            profile: Some(ON_A_KEY.into()),
            ..StartProgram::of(PROJECT, ProgramKind::Harness)
        })
        .await
        .unwrap_err();

    assert!(why.to_string().contains("not the project's home"), "{why}");
}

/// What a chat was handed is let go of where its program did not start, and once it is closed.
#[tokio::test]
async fn a_chat_that_did_not_start_and_one_closed_are_told_of() {
    let keeps = Keeps::default();
    let home = a_home_running(RunsNothing, StandIns::default(), keeps.clone(), keeps)
        .started_with_its_project();
    let device = home.linked().await;
    let why = starts_unnumbered(&device).await.unwrap_err();
    assert!(why.contains("no terminal is to be had"), "{why}");
    home.composes.comes_to(&[("did not start", 1)]).await;
    let why = starts(&device).await.unwrap_err();
    assert!(
        why.contains("no terminal is to be had"),
        "its number is free again: {why}"
    );

    let home = a_home().started_with_its_project();
    let device = home.linked().await;
    let chat = starts(&device).await.unwrap();
    home.composes.comes_to(&[]).await;
    device.close(&chat).await.unwrap();
    home.composes.comes_to(&[("is over", 1)]).await;
}

/// A start of chat 1, as the window names it: its id, and `run`.
fn in_run(run: &str) -> StartProgram {
    StartProgram {
        program: Some("01J9CHAT000000000000000000".into()),
        run: Some(run.into()),
        number: Some(1),
        ..StartProgram::of(PROJECT, ProgramKind::Harness)
    }
}

/// A chat closed and started again under its number, while its first run is still being stopped: the
/// end of that run says nothing of the number's next one, being started or started.
#[tokio::test]
async fn the_end_of_a_closed_run_says_nothing_of_the_chat_started_again_under_its_number() {
    for once_started in [false, true] {
        let home = a_home().started_with_its_project();
        let device = Arc::new(home.linked().await);
        let chat = device.start_program(in_run("first")).await.unwrap();
        let stops = Gate::default();
        home.runs.last().seen().stop_waits = Some(stops.0.clone());
        device.close(&chat).await.unwrap();

        let composed = home.composes.waits();
        let again = tokio::spawn({
            let device = Arc::clone(&device);
            async move { device.start_program(in_run("next")).await }
        });
        home.composes.has_begun(2).await;
        if once_started {
            composed.0.open();
            home.lists(1).await;
        }
        stops.0.open();
        tokio::time::sleep(AFTER).await;
        assert!(home.runs.ran()[0].1.seen().stopped);
        home.composes.comes_to(&[]).await;

        composed.0.open();
        assert_eq!(again.await.unwrap().unwrap(), chat);
        assert_eq!(device.list().await.unwrap()[0].number, Some(1));
        device.close(&chat).await.unwrap();
        home.composes.comes_to(&[("is over", 1)]).await;
        assert_eq!(
            home.composes.1.lock().unwrap().over,
            [(chat, Some("next".to_owned()))]
        );
    }
}

/// #10618: a closed run that ended while the chat was being started again is over once that start
/// has failed.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_that_ended_while_the_next_start_failed_is_over() {
    let home = a_home().started_with_its_project();
    let device = Arc::new(home.linked().await);
    let chat = device.start_program(in_run("first")).await.unwrap();
    let stops = Gate::default();
    home.runs.last().seen().stop_waits = Some(stops.0.clone());
    device.close(&chat).await.unwrap();
    let composed = home.composes.waits();
    let again = tokio::spawn({
        let device = Arc::clone(&device);
        async move { device.start_program(in_run("next")).await }
    });
    home.composes.has_begun(2).await;
    stops.0.open();
    tokio::time::sleep(AFTER).await;
    home.composes.comes_to(&[]).await;

    home.composes.1.lock().unwrap().fails = true;
    composed.0.open();
    again.await.unwrap().unwrap_err();

    home.composes
        .comes_to(&[("did not start", 1), ("is over", 1)])
        .await;
    assert_eq!(
        home.composes.1.lock().unwrap().over,
        [(chat, Some("first".to_owned()))]
    );
}

/// #10618: where the start that failed was to go on with the conversation of the run that ended
/// meanwhile, the next try is too, so that run is not said to be over: what comes of the next is.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_that_ended_while_its_resume_failed_is_not_over_until_a_later_run_is() {
    let home = a_home().started_with_its_project();
    let device = Arc::new(home.linked().await);
    let resuming = |run: &str| StartProgram {
        resume: Some("its-conversation".into()),
        ..in_run(run)
    };
    let chat = device.start_program(in_run("first")).await.unwrap();
    let stops = Gate::default();
    home.runs.last().seen().stop_waits = Some(stops.0.clone());
    device.close(&chat).await.unwrap();
    let composed = home.composes.waits();
    let again = tokio::spawn({
        let (device, next) = (Arc::clone(&device), resuming("next"));
        async move { device.start_program(next).await }
    });
    home.composes.has_begun(2).await;
    stops.0.open();
    tokio::time::sleep(AFTER).await;
    home.composes.1.lock().unwrap().fails = true;
    composed.0.open();
    again.await.unwrap().unwrap_err();

    home.composes.comes_to(&[("did not start", 1)]).await;
    tokio::time::sleep(AFTER).await;
    home.composes.comes_to(&[("did not start", 1)]).await;

    home.composes.1.lock().unwrap().fails = false;
    device.start_program(resuming("third")).await.unwrap();
    device.close(&chat).await.unwrap();
    home.composes
        .comes_to(&[("did not start", 1), ("is over", 1)])
        .await;
    assert_eq!(
        home.composes.1.lock().unwrap().over,
        [(chat, Some("third".to_owned()))]
    );
}

/// #10618: a start is composed on where the serving of the link that asked for it is stopped, and
/// its number is its own until that is done.
#[tokio::test(flavor = "multi_thread")]
async fn a_number_stays_taken_while_a_start_whose_ask_was_dropped_is_composed() {
    let home = a_home().started_with_its_project();
    let (gone, serving) = home.linked_until_it_ends().await;
    let device = home.linked().await;
    let composed = home.composes.waits();
    let first = tokio::spawn(async move { starts_as(&gone, 4).await });
    home.composes.has_begun(1).await;
    serving.abort();
    let _ = serving.await;
    first.await.unwrap().expect_err("nobody answers it");
    tokio::time::sleep(AFTER).await;

    let why = tokio::time::timeout(PATIENCE, starts_as(&device, 4))
        .await
        .expect("it is refused before it is composed")
        .unwrap_err();
    assert!(why.contains("chat 4 is being started already"), "{why}");

    composed.0.open();
    home.composes.comes_to(&[("did not start", 4)]).await;
    tokio::time::timeout(PATIENCE, async {
        while starts_as(&device, 4).await.is_err() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the number is free");
}

/// Of two starts that name one number at once, the second is refused and the first goes on.
#[tokio::test]
async fn a_start_that_names_a_number_being_started_is_refused() {
    let home = a_home().started_with_its_project();
    let device = Arc::new(home.linked().await);
    let composed = home.composes.waits();
    let first = tokio::spawn({
        let device = Arc::clone(&device);
        async move { starts_as(&device, 4).await }
    });
    home.composes.has_begun(1).await;

    let why = tokio::time::timeout(PATIENCE, starts_as(&device, 4))
        .await
        .expect("it is refused before it is composed")
        .unwrap_err();
    assert!(why.contains("chat 4 is being started already"), "{why}");

    composed.0.open();
    first.await.unwrap().expect("the first starts");
    let listed = device.list().await.unwrap();
    assert_eq!((listed.len(), listed[0].number), (1, Some(4)));
    home.composes.comes_to(&[]).await;
}

/// A chat the host stops as it is being started did not start, and is told of as one.
#[tokio::test]
async fn a_chat_being_started_as_the_host_stops_did_not_start() {
    let home = a_home().started_with_its_project();
    let device = home.linked().await;
    let composed = home.composes.waits();
    let start = tokio::spawn(async move { starts(&device).await });
    home.composes.has_begun(1).await;

    let hosting = home.hosting.clone();
    tokio::task::spawn_blocking(move || hosting.end_all())
        .await
        .unwrap();
    composed.0.open();

    let why = start.await.unwrap().unwrap_err();
    assert!(why.contains("stopping"), "{why}");
    assert!(home.runs.last().seen().stopped);
    home.composes.comes_to(&[("did not start", 1)]).await;
}

/// Who may start a chat is what it is at a desktop: a client that answers asks, or the fleet's, is
/// refused at a home with the refusal a desktop's window's project gives it, numbers unread.
#[tokio::test]
async fn a_client_refused_a_start_at_a_desktop_is_refused_it_at_a_home() {
    let home = a_home().started_with_its_project();
    home.keeps.0.lock().unwrap().dealt = Err("the numbers were read".into());
    let desktop = a_home();
    let window = desktop.linked().await;
    window.hold_project(PROJECT, &desktop.path).await.unwrap();

    for scope in [Scope::Approval, Scope::FleetMcp] {
        for asks in [
            Command::Deal {
                project: PROJECT.into(),
            },
            Command::StartProgram(Box::new(StartProgram::of(PROJECT, ProgramKind::Harness))),
        ] {
            let mut codes = Vec::new();
            for host in [&home, &desktop] {
                let client = host.linked_as(scope).await.0;
                let why = client.call(asks.clone()).await.unwrap_err();
                codes.push(why.refusal().expect("by the host").code.clone());
            }
            assert_eq!(codes, [session::NOT_ALLOWED; 2], "{scope} {asks:?}");
        }
    }
    assert!(window.list().await.unwrap().is_empty());
}

/// What the home keeps of its chats: each one's number, and whether it began.
fn kept_chats(home: &Home) -> Vec<(u32, bool)> {
    let kept = home.keeps.0.lock().unwrap();
    let chats = kept.chats.iter();
    chats.map(|(chat, began)| (chat.number, *began)).collect()
}

/// #10618: a window that opens the project later takes back what the home started, which it can
/// only find where the home keeps it.
#[tokio::test]
async fn a_chat_started_at_a_home_is_kept_as_its_own_until_it_is_closed() {
    let home = a_home().started_with_its_project();
    let device = home.linked().await;
    let start = StartProgram {
        workspace: Some("alpha".into()),
        ..StartProgram::of(PROJECT, ProgramKind::Harness)
    };
    let id = device.start_program(start).await.unwrap();
    assert_eq!(kept_chats(&home), [(1, true)]);
    {
        let kept = home.keeps.0.lock().unwrap();
        let (chat, _) = &kept.chats[0];
        assert_eq!((&chat.id, chat.workspace.as_deref()), (&id, Some("alpha")));
    }

    device.call(Command::Close { program: id }).await.unwrap();
    assert_eq!(kept_chats(&home), []);
}

/// Closed twice, the second time while it is started again: the close that finds nothing of it takes
/// nothing off what the home keeps.
#[tokio::test(flavor = "multi_thread")]
async fn a_close_that_finds_nothing_leaves_the_chats_next_run_kept() {
    let home = a_home().started_with_its_project();
    let device = Arc::new(home.linked().await);
    let chat = device.start_program(in_run("first")).await.unwrap();
    device.close(&chat).await.unwrap();
    assert_eq!(kept_chats(&home), []);
    let keeping = Gate::default();
    home.keeps.0.lock().unwrap().keeping_waits = Some(keeping.0.clone());
    let again = tokio::spawn({
        let device = Arc::clone(&device);
        async move { device.start_program(in_run("next")).await }
    });
    keeps_chats(&home, 1).await;

    device.close(&chat).await.unwrap_err();
    assert_eq!(kept_chats(&home), [(1, false)]);

    keeping.0.open();
    again.await.unwrap().unwrap();
    assert_eq!(kept_chats(&home), [(1, true)]);
}

/// Waits until the home keeps `chats` chats.
async fn keeps_chats(home: &Home, chats: usize) {
    tokio::time::timeout(PATIENCE, async {
        while kept_chats(home).len() != chats {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("{:?} are kept, not {chats}", kept_chats(home)));
}

/// A start whose ask is dropped as the home writes its chat down: its number is its own until that is
/// written, and then nothing is left of it.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_being_kept_as_its_ask_is_dropped_leaves_nothing_kept() {
    let home = a_home().started_with_its_project();
    let (gone, serving) = home.linked_until_it_ends().await;
    let device = home.linked().await;
    let keeping = Gate::default();
    home.keeps.0.lock().unwrap().keeping_waits = Some(keeping.0.clone());
    let first = tokio::spawn(async move { starts_as(&gone, 4).await });
    keeps_chats(&home, 1).await;
    serving.abort();
    let _ = serving.await;
    first.await.unwrap().expect_err("nobody answers it");
    tokio::time::sleep(AFTER).await;

    let why = tokio::time::timeout(PATIENCE, starts_as(&device, 4))
        .await
        .expect("it is refused before it is kept")
        .unwrap_err();
    assert!(why.contains("chat 4 is being started already"), "{why}");

    keeping.0.open();
    keeps_chats(&home, 0).await;
    assert!(home.runs.ran().is_empty());
}

/// Saying that a chat began waits on a file: its end is heard meanwhile, also where nobody waits for
/// the start's answer any more.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_that_ends_before_it_is_kept_as_begun_is_heard_to_end() {
    let home = a_home().started_with_its_project();
    let (gone, serving) = home.linked_until_it_ends().await;
    let device = home.linked().await;
    let beginning = Gate::default();
    home.keeps.0.lock().unwrap().beginning_waits = Some(beginning.0.clone());
    let start = tokio::spawn(async move { starts(&gone).await });
    tokio::time::timeout(PATIENCE, async {
        while home.keeps.0.lock().unwrap().said_begun == 0 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("it is said to have begun");
    serving.abort();
    let _ = serving.await;
    start.await.unwrap().expect_err("nobody answers it");

    home.runs.last().ends(session::Exit::Code(0));

    tokio::time::timeout(PATIENCE, async {
        while device.list().await.unwrap()[0].state == "running" {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("its end is heard");
}

/// What a service manager keeps of this host's programs, by name.
#[cfg(target_os = "linux")]
#[derive(Clone, Default)]
struct Store(Arc<Mutex<Vec<String>>>);

#[cfg(target_os = "linux")]
impl purlis_host::keeping::Keep for Store {
    fn keep(&self, name: &str, _: std::os::fd::OwnedFd) -> std::io::Result<()> {
        self.0.lock().unwrap().push(name.to_owned());
        Ok(())
    }
    fn let_go(&self, name: &str) {
        self.0.lock().unwrap().retain(|one| one != name);
    }
    fn most(&self) -> usize {
        usize::MAX
    }
    fn written(&self, _: &[u8]) -> std::io::Result<std::os::fd::OwnedFd> {
        Ok(std::fs::File::open("/dev/null")?.into())
    }
}

/// Saying that a chat began waits on a file: its program is kept for the next host before that, so
/// also where nobody waits for the start's answer any more.
#[cfg(target_os = "linux")]
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_whose_ask_is_dropped_before_it_is_kept_as_begun_is_kept_for_the_next_host() {
    let keeps = Keeps::default();
    let runs = StandIns::with_processes();
    let mut home = a_home_running(runs.clone(), runs, keeps.clone(), keeps);
    let store = Store::default();
    home.hosting = home.hosting.keeping_its_programs_with(
        Arc::new(store.clone()),
        purlis_host::keeping::Kept::default(),
        Box::new(|| false),
    );
    let home = home.started_with_its_project();
    let (gone, serving) = home.linked_until_it_ends().await;
    let beginning = Gate::default();
    home.keeps.0.lock().unwrap().beginning_waits = Some(beginning.0.clone());
    let start = tokio::spawn(async move { starts(&gone).await });
    tokio::time::timeout(PATIENCE, async {
        while home.keeps.0.lock().unwrap().said_begun == 0 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("it is said to have begun");
    serving.abort();
    let _ = serving.await;
    start.await.unwrap().expect_err("nobody answers it");
    beginning.0.open();
    tokio::time::sleep(AFTER).await;

    let kept = store.0.lock().unwrap().clone();
    assert!(!kept.is_empty(), "its program is kept for no host");
    let process = home.runs.last().process();
    assert!(process.is_some());
    assert_eq!(home.keeps.0.lock().unwrap().began_as, process);
}

/// A chat that runs and could not be kept as begun runs on, and that is written soon after.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn a_chat_that_could_not_be_kept_as_begun_is_kept_so_soon_after() {
    let keeps = Keeps::default();
    let runs = StandIns::with_processes();
    let home = a_home_running(runs.clone(), runs, keeps.clone(), keeps).started_with_its_project();
    home.keeps.0.lock().unwrap().fails_to_begin = 1;
    let device = home.linked().await;

    starts(&device).await.expect("it runs all the same");

    let process = home.runs.last().process();
    assert!(process.is_some());
    assert_eq!(home.keeps.0.lock().unwrap().began_as, None);
    tokio::time::timeout(PATIENCE, async {
        while home.keeps.0.lock().unwrap().began_as != process {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("it is written again");
}

#[tokio::test]
async fn a_home_starts_no_chat_it_cannot_keep_and_says_why() {
    let home = a_home().started_with_its_project();
    home.keeps.0.lock().unwrap().keeps_no_chat = true;
    let device = home.linked().await;

    let why = starts(&device).await.unwrap_err();

    assert!(why.contains("the chat could not be kept"), "{why}");
    assert!(device.list().await.unwrap().is_empty(), "nothing ran");
}

/// The host is the home of nothing here, so what a window starts is the window's to keep.
#[tokio::test]
async fn a_chat_started_where_only_a_window_holds_its_project_is_not_kept_as_a_homes() {
    let home = a_home();
    let window = home.linked().await;
    window.hold_project(PROJECT, &home.path).await.unwrap();
    starts(&window).await.unwrap();
    assert_eq!(kept_chats(&home), []);
}

/// Composes once it is let on, or refuses.
struct ComposesWhenLetOn {
    asked: tokio::sync::mpsc::UnboundedSender<()>,
    goes_on: Mutex<std::sync::mpsc::Receiver<Result<(), String>>>,
}

impl Compose for ComposesWhenLetOn {
    fn compose(&self, starting: &ToCompose<'_>) -> Result<Spec, String> {
        self.asked.send(()).unwrap();
        self.goes_on.lock().unwrap().recv().unwrap()?;
        Echo::default().compose(starting)
    }
}

/// A home left while a chat is being started in its project: the start is counted as a chat in it
/// is, so what it is heard at is there as it begins, and goes where nothing came of it.
#[tokio::test(flavor = "multi_thread")]
async fn a_project_left_while_a_chat_starts_in_it_is_let_go_of_only_once_nothing_came_of_it() {
    for fails in [false, true] {
        let (asked, mut asks) = tokio::sync::mpsc::unbounded_channel();
        let (go_on, goes_on) = std::sync::mpsc::channel();
        let composes = ComposesWhenLetOn {
            asked,
            goes_on: Mutex::new(goes_on),
        };
        let mut home = a_home();
        home.hosting = Hosting::hearing_with(composes, home.runs.clone(), home.channels.clone())
            .being_home_with(home.keeps.clone());
        let home = home.started_with_its_project();
        let (starter, device) = (home.linked().await, home.linked().await);
        let start = tokio::spawn(async move { starts(&starter).await });
        asks.recv().await.unwrap();

        let path = home.path.clone();
        device.call(Command::LeaveHome { path }).await.unwrap();
        assert_eq!(home.channels.open(), 1, "a chat is being started in it");

        go_on
            .send(if fails { Err("refused".into()) } else { Ok(()) })
            .unwrap();
        assert_eq!(start.await.unwrap().is_err(), fails);
        home.comes_to(usize::from(!fails)).await;
    }
}

/// A project left while a chat is being started in it is still the one held: a window that opens it
/// meanwhile finds the hook channel that chat is heard at, and opens no second one.
#[tokio::test(flavor = "multi_thread")]
async fn a_window_that_opens_a_project_left_while_a_chat_starts_in_it_finds_its_one_channel() {
    let home = a_home().started_with_its_project();
    let (starter, window) = (home.linked().await, home.linked().await);
    let composed = home.composes.waits();
    let start = tokio::spawn(async move { starts(&starter).await });
    home.composes.has_begun(1).await;

    let path = home.path.clone();
    window.call(Command::LeaveHome { path }).await.unwrap();
    window.hold_project(PROJECT, &home.path).await.unwrap();
    assert_eq!(home.channels.open(), 1);

    composed.0.open();
    start.await.unwrap().unwrap();
    assert_eq!(window.programs_of(PROJECT).await.unwrap().len(), 1);
    assert_eq!(home.channels.open(), 1);
}

/// Chat `number`, that was open before its host started, on `profile`.
fn was_open(number: u32, profile: &str) -> ComesBack {
    ComesBack {
        id: format!("01K6W0RKER00000000000000{number:02}"),
        number,
        workspace: None,
        persona: None,
        profile: profile.into(),
        conversation: Some(format!("talk-{number}")),
        sandboxed: false,
    }
}

/// The number, the id and the conversation of each chat kept at `home`, by number.
fn kept_as(home: &Home) -> Vec<(u32, String, Option<String>)> {
    let kept = home.keeps.0.lock().unwrap();
    let mut chats: Vec<_> = kept
        .chats
        .iter()
        .map(|(chat, _)| (chat.number, chat.id.clone(), chat.conversation.clone()))
        .collect();
    chats.sort();
    chats
}

#[tokio::test(flavor = "multi_thread")]
async fn a_home_that_starts_again_brings_its_chats_back_as_they_were() {
    let home = a_home();
    let open = [7, 3, 9, 12].map(|number| was_open(number, "work"));
    {
        let mut kept = home.keeps.0.lock().unwrap();
        kept.back = Ok(open.to_vec());
        kept.dealt = Ok(12);
    }
    let home = home.started_with_its_project();

    home.lists(4).await;

    let mut as_they_were = open.map(|chat| (chat.number, chat.id, chat.conversation));
    as_they_were.sort();
    assert_eq!(kept_as(&home), as_they_were);
    let device = home.linked().await;
    for one in device.list().await.unwrap() {
        assert_eq!(one.state, "running", "{one:?}");
    }
}

/// Whether `chat` was said to be stopped.
fn was_stopped(home: &Home, chat: &str) -> bool {
    let kept = home.keeps.0.lock().unwrap();
    kept.stopped.iter().any(|one| one == chat)
}

/// Waits until the last program it ran is being stopped.
async fn is_being_stopped(home: &Home) {
    tokio::time::timeout(PATIENCE, async {
        while !home.runs.last().seen().stopped {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("it is being stopped");
}

/// Said before it is ended, whichever act ends it: its host may die between the two. And no other end of
/// a chat is a stop.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_is_said_to_be_stopped_before_it_is_ended_and_one_that_ends_otherwise_is_not() {
    let acts = [
        |chat: &str| Command::Stop { chat: chat.into() },
        |chat: &str| Command::Hibernate {
            program: chat.into(),
        },
        |chat: &str| Command::Close {
            program: chat.into(),
        },
        |_: &str| Command::StopAll,
    ];
    for act in acts {
        let home = a_home().started_with_its_project();
        let device = home.linked().await;
        let by_itself = device.start_program(in_run("by-itself")).await.unwrap();
        home.runs.last().ends(session::Exit::Code(0));
        let other = StartProgram {
            program: Some(was_open(2, "work").id),
            number: Some(2),
            ..in_run("stopped")
        };
        let chat = device.start_program(other).await.unwrap();
        let ends = Gate::default();
        home.runs.last().seen().stop_waits = Some(ends.0.clone());

        let asked = act(&chat);
        let said = format!("{asked:?}");
        let acts = tokio::spawn(async move { device.call(asked).await });
        is_being_stopped(&home).await;
        assert!(was_stopped(&home, &chat), "{said}");
        ends.0.open();
        acts.await.unwrap().unwrap();
        assert!(!was_stopped(&home, &by_itself), "{said}");
    }
}

/// What a start says of its chat comes after the chat is listed: a stop, or a next run, may be first.
#[tokio::test(flavor = "multi_thread")]
async fn a_start_heard_of_late_undoes_no_stop() {
    let home = a_home().started_with_its_project();
    let says = Gate::default();
    home.keeps.0.lock().unwrap().beginning_waits = Some(says.0.clone());
    let (device, other) = (home.linked().await, home.linked().await);
    let id = was_open(1, "work").id;
    let start = StartProgram {
        program: Some(id.clone()),
        ..in_run("first")
    };
    let started = tokio::spawn(async move { device.start_program(start).await });
    home.lists(1).await;
    other.stop(&id).await.unwrap();
    assert!(was_stopped(&home, &id));

    says.0.open();
    started.await.unwrap().unwrap();

    let went = home.keeps.0.lock().unwrap().went.clone();
    assert!(went.is_empty(), "it is said to run: {went:?}");
}

/// Nor is a stop heard of late one of the run that came after it.
#[tokio::test(flavor = "multi_thread")]
async fn a_close_heard_of_late_says_nothing_of_the_next_run() {
    let home = a_home().started_with_its_project();
    let device = home.linked().await;
    let id = was_open(1, "work").id;
    let in_its = |run: &str| StartProgram {
        program: Some(id.clone()),
        ..in_run(run)
    };
    device.start_program(in_its("first")).await.unwrap();
    // It cannot be written for now, before its end nor after it, so it is written again in a while.
    home.keeps.0.lock().unwrap().fails_to_stop = 3;
    device.close(&id).await.unwrap();
    device.start_program(in_its("second")).await.unwrap();
    tokio::time::sleep(AFTER * 8).await;

    assert!(!was_stopped(&home, &id), "the next run goes on");
}

/// What a window had running in a project as its host became the home there is known to run.
#[tokio::test(flavor = "multi_thread")]
async fn chats_that_run_as_a_project_comes_home_are_kept_as_running_until_it_is_left() {
    let home = a_home();
    let window = home.linked().await;
    window.hold_project(PROJECT, &home.path).await.unwrap();
    let chat = starts(&window).await.unwrap();
    assert!(home.keeps.0.lock().unwrap().went.is_empty());

    home.opens(&window, Some(DIGEST)).await.unwrap();
    assert_eq!(home.keeps.0.lock().unwrap().went, [(chat, true)]);

    leaves(&window, &home.path).await.unwrap();
    assert_eq!(none_ran(&home), [home.path.as_str()]);
}

/// The projects none of whose chats was said to run, sorted.
fn none_ran(home: &Home) -> Vec<String> {
    let kept = home.keeps.0.lock().unwrap();
    let mut each: Vec<_> = kept.none_ran.iter().map(|(path, _)| path.clone()).collect();
    each.sort();
    each
}

async fn until(what: &str, done: impl Fn() -> bool) {
    tokio::time::timeout(PATIENCE, async {
        while !done() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("{what} never happened"));
}

/// A chat of a window's is being stopped as its project comes home.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_being_stopped_as_its_project_comes_home_is_not_kept_as_running() {
    let home = a_home();
    let (window, other) = (home.linked().await, home.linked().await);
    window.hold_project(PROJECT, &home.path).await.unwrap();
    let chat = starts(&window).await.unwrap();
    let ends = Gate::default();
    home.runs.last().seen().stop_waits = Some(ends.0.clone());
    let stops = tokio::spawn(async move { other.stop(&chat).await });
    is_being_stopped(&home).await;

    home.opens(&window, Some(DIGEST)).await.unwrap();

    assert!(home.keeps.0.lock().unwrap().went.is_empty());
    ends.0.open();
    stops.await.unwrap().unwrap();
}

/// Five chats are to come back, and a stop of every agent comes as the first three start. It is one of
/// those that wait their turn too, and of a project that is closed here.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_of_every_agent_stops_what_its_home_was_still_to_start() {
    let home = a_home();
    {
        let mut kept = home.keeps.0.lock().unwrap();
        kept.dealt = Ok(5);
        kept.back = Ok((1..=5).map(|number| was_open(number, HANGS)).collect());
        kept.list.push("/closed".into());
    }
    let hangs = home.composes.waits_on(HANGS);
    let home = home.started_with_its_project();
    home.composes.has_begun(3).await;
    let device = home.linked().await;

    device.call(Command::StopAll).await.unwrap();
    let mut both = [home.path.clone(), "/closed".to_owned()];
    both.sort();
    assert_eq!(none_ran(&home), both);

    // Nor do they start once agents may run again.
    device.rearm().await.unwrap();
    hangs.0.open();
    tokio::time::sleep(AFTER * 2).await;
    assert_eq!(home.composes.1.lock().unwrap().begun, 3);
}

/// `purlis stop --all` while no host ran.
struct StoppedElsewhere;

impl purlis_host::StopsElsewhere for StoppedElsewhere {
    fn last_stop(&self) -> Option<String> {
        Some("a stop".into())
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stop_from_before_the_host_is_one_of_what_it_was_to_start() {
    let mut home = a_home();
    home.hosting = home.hosting.heeding(StoppedElsewhere);
    home.keeps.0.lock().unwrap().back = Ok(vec![was_open(1, "work")]);

    let home = home.started_with_its_project();

    assert_eq!(none_ran(&home), [home.path.as_str()]);
    let device = home.linked().await;
    assert_eq!(home.projects(&device).await[0].stands, HomeStands::Open);
    tokio::time::sleep(AFTER).await;
    assert_eq!(home.composes.1.lock().unwrap().begun, 0);
}

/// What could not be written is written again, and then says nothing of what was started meanwhile.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_of_every_agent_kept_late_says_nothing_of_a_chat_started_since() {
    let home = a_home().started_with_its_project();
    let device = home.linked().await;
    home.keeps.0.lock().unwrap().fails_to_stop = 1;
    device.call(Command::StopAll).await.unwrap();
    assert!(none_ran(&home).is_empty());
    device.rearm().await.unwrap();
    let chat = starts(&device).await.unwrap();

    until("it is kept", || !none_ran(&home).is_empty()).await;

    let kept = home.keeps.0.lock().unwrap().none_ran.clone();
    assert_eq!(kept, [(home.path.clone(), vec![chat])]);
}

/// A disk that hangs holds up what is on it, and no other project.
#[tokio::test(flavor = "multi_thread")]
async fn a_project_whose_disk_hangs_holds_up_no_stop_in_another() {
    let home = a_home();
    let other = Path::new(&home.path).with_file_name("other");
    std::fs::create_dir(&other).unwrap();
    let other = other.display().to_string();
    let hangs = Gate::default();
    {
        let mut kept = home.keeps.0.lock().unwrap();
        kept.list.push(other.clone());
        kept.approved.push(other.clone());
        kept.stopping_waits = Some((home.path.clone(), hangs.0.clone()));
    }
    let home = home.started_with_its_project();
    let (here, there) = (home.linked().await, home.linked().await);
    here.hold_project(PROJECT, &home.path).await.unwrap();
    there.hold_project(PROJECT, &other).await.unwrap();
    let in_its = |number: u32| StartProgram {
        program: Some(was_open(number, "work").id),
        number: Some(number),
        ..in_run("its")
    };
    let hung = here.start_program(in_its(1)).await.unwrap();
    let fine = there.start_program(in_its(2)).await.unwrap();
    let stops = tokio::spawn(async move { here.stop(&hung).await });
    tokio::time::sleep(AFTER).await;
    assert!(!stops.is_finished(), "its disk hangs");

    tokio::time::timeout(AFTER * 3, there.stop(&fine))
        .await
        .expect("the other's disk holds it up")
        .unwrap();
    assert!(was_stopped(&home, &fine));
    // And its own stop goes on all the same.
    let its = home.runs.ran()[0].1.clone();
    until("it is stopped", || its.seen().stopped).await;
    hangs.0.open();
    stops.await.unwrap().unwrap();
}

#[tokio::test]
async fn a_leave_that_is_refused_says_nothing_of_the_chats_there() {
    let home = a_home().started_with_its_project();
    let device = home.linked().await;

    leaves(&device, "/elsewhere").await.unwrap_err();

    assert!(none_ran(&home).is_empty());
}

/// A chat being started keeps the project here as it is left, and it is another hold all the same.
#[tokio::test(flavor = "multi_thread")]
async fn a_project_left_and_opened_again_starts_none_of_what_it_was_still_to_start() {
    let home = a_home();
    {
        let mut kept = home.keeps.0.lock().unwrap();
        kept.dealt = Ok(4);
        kept.back = Ok((1..=4).map(|number| was_open(number, HANGS)).collect());
    }
    let hangs = home.composes.waits_on(HANGS);
    let home = home.started_with_its_project();
    home.composes.has_begun(3).await;
    let device = home.linked().await;
    leaves(&device, &home.path).await.unwrap();
    home.opens(&device, None).await.unwrap();

    hangs.0.open();
    tokio::time::sleep(AFTER * 2).await;

    assert_eq!(home.composes.1.lock().unwrap().begun, 3);
}

/// One that begins as a window waits for another does not hold its question up anew.
#[tokio::test(flavor = "multi_thread")]
async fn a_window_waits_for_its_homes_starts_once_in_all() {
    let mut home = a_home();
    home.hosting = home.hosting.waiting_for_a_homes_starts(AFTER * 4);
    let hangs = home.composes.waits_on(HANGS);
    let home = home.started_with_its_project();
    let starts_one = || {
        let hosting = home.hosting.clone();
        let chat = NamedChat {
            profile: Some(HANGS.into()),
            ..a_named_chat()
        };
        tokio::spawn(async move { hosting.start_as_home(chat, None).await })
    };
    let first = starts_one();
    home.composes.has_begun(1).await;
    let window = home.linked().await;
    window.hold_project(PROJECT, &home.path).await.unwrap();

    let asked = std::time::Instant::now();
    let opens = tokio::spawn(async move { window.programs_of(PROJECT).await.map(|_| ()) });
    tokio::time::sleep(AFTER * 3).await;
    let second = starts_one();
    home.composes.has_begun(2).await;
    opens.await.unwrap().unwrap();
    assert!(asked.elapsed() < AFTER * 6, "{:?}", asked.elapsed());

    hangs.0.open();
    first.await.unwrap().unwrap();
    second.await.unwrap().unwrap();
}

/// Or they would come back once it is unpaired.
#[tokio::test]
async fn a_machine_that_is_a_runner_now_keeps_no_chat_as_running() {
    let home = a_home().started_with_its_project();
    home.keeps.0.lock().unwrap().paired = true;
    until("it is kept", || none_ran(&home) == [home.path.as_str()]).await;

    // And where it was paired while no host ran.
    let home = a_home();
    home.keeps.0.lock().unwrap().paired = true;
    let home = home.started_with_its_project();
    until("it is kept", || none_ran(&home) == [home.path.as_str()]).await;
}

/// A start that hangs is waited for once, however often a window asks.
#[tokio::test(flavor = "multi_thread")]
async fn a_start_that_hangs_holds_up_one_question_of_a_window_and_no_other() {
    let mut home = a_home();
    home.hosting = home.hosting.waiting_for_a_homes_starts(AFTER * 4);
    let hangs = home.composes.waits_on(HANGS);
    let home = home.started_with_its_project();
    let (hosting, chat) = (
        home.hosting.clone(),
        NamedChat {
            profile: Some(HANGS.into()),
            ..a_named_chat()
        },
    );
    let started = tokio::spawn(async move { hosting.start_as_home(chat, None).await });
    home.composes.has_begun(1).await;
    let window = home.linked().await;
    window.hold_project(PROJECT, &home.path).await.unwrap();

    window.programs_of(PROJECT).await.unwrap();
    let asked = std::time::Instant::now();
    window.programs_of(PROJECT).await.unwrap();
    assert!(asked.elapsed() < AFTER * 2, "{:?}", asked.elapsed());

    hangs.0.open();
    started.await.unwrap().unwrap();
}

/// Or it would be started again: what could not be written is written again soon.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_and_a_close_that_could_not_be_kept_are_kept_so_soon_after() {
    let home = a_home().started_with_its_project();
    let device = home.linked().await;
    let stopped = device.start_program(in_run("stopped")).await.unwrap();
    let other = StartProgram {
        program: Some("01J9CHAT000000000000000001".into()),
        number: Some(2),
        ..in_run("closed")
    };
    let closed = device.start_program(other).await.unwrap();

    // More often than each act says it.
    home.keeps.0.lock().unwrap().fails_to_stop = 5;
    device.stop(&stopped).await.unwrap();
    device.close(&closed).await.unwrap();

    tokio::time::timeout(PATIENCE, async {
        let both = || {
            let kept = home.keeps.0.lock().unwrap();
            kept.stopped.contains(&stopped) && kept.stopped.contains(&closed)
        };
        while !both() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("both are kept");
}

/// A program outlives its host's hold of the project, and its close is heard all the same.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_closed_after_its_project_was_left_is_kept_no_more() {
    let home = a_home().started_with_its_project();
    let device = home.linked().await;
    device.hold_project(PROJECT, &home.path).await.unwrap();
    let chat = starts(&device).await.unwrap();
    assert_eq!(home.keeps.0.lock().unwrap().chats.len(), 1);
    device
        .call(Command::LeaveHome {
            path: home.path.clone(),
        })
        .await
        .unwrap();

    device.close(&chat).await.unwrap();

    assert_eq!(home.keeps.0.lock().unwrap().chats.len(), 0);
}

/// One start that hangs, or fails, holds up no other.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_that_does_not_come_back_holds_up_no_other() {
    let home = a_home();
    {
        let mut kept = home.keeps.0.lock().unwrap();
        kept.dealt = Ok(8);
        kept.back = Ok((1..=8)
            .map(|number| was_open(number, if number < 5 { FAILS } else { "work" }))
            .collect());
    }
    let hangs = home.composes.waits_on(HANGS);
    home.keeps.0.lock().unwrap().back.as_mut().unwrap()[4].profile = HANGS.into();
    let home = home.started_with_its_project();

    home.lists(3).await;
    let numbers = |home: &Home| kept_as(home).iter().map(|one| one.0).collect::<Vec<_>>();
    assert_eq!(numbers(&home), [6, 7, 8]);

    hangs.0.open();
    home.lists(4).await;
    assert_eq!(numbers(&home), [5, 6, 7, 8]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_home_that_cannot_tell_its_chats_starts_none_and_is_the_home_all_the_same() {
    let home = a_home();
    home.keeps.0.lock().unwrap().back = Err("its record could not be read".into());
    let home = home.started_with_its_project();

    tokio::time::sleep(AFTER).await;

    assert_eq!(home.composes.1.lock().unwrap().begun, 0);
    assert_eq!(home.channels.open(), 1);
}

/// One that ran in the sandbox and would run in less now is not run, and nothing is kept of that.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_comes_back_only_as_it_ran() {
    let home = a_home();
    let ran = |number, profile, sandboxed| ComesBack {
        sandboxed,
        ..was_open(number, profile)
    };
    {
        let mut kept = home.keeps.0.lock().unwrap();
        kept.dealt = Ok(4);
        kept.back = Ok(vec![
            ran(1, "work", true),
            ran(2, BY_ITS_PROXY, true),
            ran(3, IN_THE_SANDBOX, true),
            ran(4, "work", false),
        ]);
    }
    let home = home.started_with_its_project();

    home.lists(2).await;
    tokio::time::sleep(AFTER).await;

    let numbers: Vec<u32> = kept_as(&home).iter().map(|one| one.0).collect();
    assert_eq!(numbers, [3, 4]);
    let mut went = home.keeps.0.lock().unwrap().went.clone();
    went.sort();
    let came_up = [3, 4].map(|number| (was_open(number, "work").id, true));
    assert_eq!(went, came_up, "and the others did not fail");
}

/// Of a home's own starts again: whoever starts a chat else is told, and starts it again or not.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_that_fails_to_come_back_is_said_to_have() {
    let home = a_home();
    {
        let mut kept = home.keeps.0.lock().unwrap();
        kept.dealt = Ok(1);
        kept.back = Ok(vec![was_open(1, FAILS)]);
    }
    let home = home.started_with_its_project();
    let went = |home: &Home| home.keeps.0.lock().unwrap().went.clone();
    tokio::time::timeout(PATIENCE, async {
        while went(&home).is_empty() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("its failure is said");
    assert_eq!(went(&home), [(was_open(1, FAILS).id, false)]);

    let device = home.linked().await;
    device
        .start_program(StartProgram {
            profile: Some(FAILS.into()),
            ..StartProgram::of(PROJECT, ProgramKind::Harness)
        })
        .await
        .unwrap_err();
    assert_eq!(went(&home).len(), 1);
    let chat = starts(&device).await.unwrap();
    assert_eq!(went(&home)[1..], [(chat, true)]);
}

/// A window that opens a project while its home starts the chats of it is told of each that comes up.
#[tokio::test(flavor = "multi_thread")]
async fn a_window_is_told_of_the_chats_its_projects_home_was_starting() {
    let home = a_home();
    {
        let mut kept = home.keeps.0.lock().unwrap();
        kept.dealt = Ok(2);
        kept.back = Ok((1..=2).map(|number| was_open(number, HANGS)).collect());
    }
    let hangs = home.composes.waits_on(HANGS);
    let home = home.started_with_its_project();
    home.composes.has_begun(2).await;
    let window = home.linked().await;
    window.hold_project(PROJECT, &home.path).await.unwrap();

    // The same chat is not started twice, nor another program in its conversation.
    let its = was_open(1, "work");
    for start in [
        StartProgram {
            program: Some(its.id.clone()),
            number: Some(8),
            ..StartProgram::of(PROJECT, ProgramKind::Harness)
        },
        StartProgram {
            resume: its.conversation.clone(),
            number: Some(9),
            ..StartProgram::of(PROJECT, ProgramKind::Harness)
        },
    ] {
        let why = window.start_program(start).await.unwrap_err().to_string();
        assert!(why.contains("is being started already"), "{why}");
    }

    let opens = tokio::spawn(async move { window.programs_of(PROJECT).await.unwrap() });
    tokio::time::sleep(AFTER).await;
    assert!(!opens.is_finished(), "it is told once they are up");
    hangs.0.open();

    let mut told: Vec<u32> = opens.await.unwrap().iter().map(|one| one.number).collect();
    told.sort_unstable();
    assert_eq!(told, [1, 2]);
}

/// One that hangs is not waited for for ever, and does not run once the window was told without it.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_its_window_was_told_nothing_of_does_not_come_up_later() {
    let mut home = a_home();
    home.hosting = home.hosting.waiting_for_a_homes_starts(AFTER);
    {
        let mut kept = home.keeps.0.lock().unwrap();
        kept.dealt = Ok(2);
        kept.back = Ok(vec![was_open(1, HANGS), was_open(2, "work")]);
    }
    let hangs = home.composes.waits_on(HANGS);
    let home = home.started_with_its_project();
    home.lists(1).await;
    let window = home.linked().await;
    window.hold_project(PROJECT, &home.path).await.unwrap();

    let told = window.programs_of(PROJECT).await.unwrap();
    assert_eq!(told.iter().map(|one| one.number).collect::<Vec<_>>(), [2]);
    // The window puts it back itself, once the one that hangs is over, and is told so until then.
    let its_own = || StartProgram {
        program: Some(was_open(1, "work").id),
        number: Some(1),
        ..StartProgram::of(PROJECT, ProgramKind::Harness)
    };
    let why = window.start_program(its_own()).await.unwrap_err();
    assert!(why.to_string().contains("Try again in a moment"), "{why}");

    hangs.0.open();
    home.composes.comes_to(&[("did not start", 1)]).await;
    assert_eq!(window.programs_of(PROJECT).await.unwrap().len(), 1);
    assert_eq!(
        home.keeps.0.lock().unwrap().went.len(),
        1,
        "it did not fail"
    );
    tokio::time::timeout(PATIENCE, async {
        while window.start_program(its_own()).await.is_err() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("and then it starts");
}

/// Runs its programs once it is let on.
struct RunsWhenLetOn(Latch, StandIns);

impl Run for RunsWhenLetOn {
    fn run(&self, spec: Spec) -> Result<Arc<dyn Running>, String> {
        self.0.wait();
        self.1.run(spec)
    }
}

/// [`a_chat_its_window_was_told_nothing_of_does_not_come_up_later`], of one whose program was run already.
#[tokio::test(flavor = "multi_thread")]
async fn a_program_its_window_was_told_nothing_of_is_ended() {
    let (gate, runs, keeps) = (Gate::default(), StandIns::default(), Keeps::default());
    let run = RunsWhenLetOn(gate.0.clone(), runs.clone());
    let mut home = a_home_running(run, runs, keeps.clone(), keeps);
    home.hosting = home.hosting.waiting_for_a_homes_starts(AFTER);
    {
        let mut kept = home.keeps.0.lock().unwrap();
        kept.dealt = Ok(1);
        kept.back = Ok(vec![was_open(1, "work")]);
    }
    let home = home.started_with_its_project();
    keeps_chats(&home, 1).await;
    let window = home.linked().await;
    window.hold_project(PROJECT, &home.path).await.unwrap();
    assert_eq!(window.programs_of(PROJECT).await.unwrap().len(), 0);

    gate.0.open();
    home.composes.comes_to(&[("did not start", 1)]).await;
    assert_eq!(window.programs_of(PROJECT).await.unwrap().len(), 0);
}

/// [`a_chat_that_fails_to_come_back_is_said_to_have`], of one whose program cannot be run.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_whose_program_cannot_be_run_again_is_said_to_have_failed() {
    let keeps = Keeps::default();
    {
        let mut kept = keeps.0.lock().unwrap();
        kept.dealt = Ok(1);
        kept.back = Ok(vec![was_open(1, "work")]);
    }
    let home = a_home_running(RunsNothing, StandIns::default(), keeps.clone(), keeps);
    let home = home.started_with_its_project();
    tokio::time::timeout(PATIENCE, async {
        while home.keeps.0.lock().unwrap().went.is_empty() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("its failure is said");
    let went = home.keeps.0.lock().unwrap().went.clone();
    assert_eq!(went, [(was_open(1, "work").id, false)]);
}

/// A chat a device started goes on with a conversation, and its home starts no second one in it.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_does_not_come_back_into_a_conversation_another_is_in() {
    let home = a_home();
    {
        let mut kept = home.keeps.0.lock().unwrap();
        kept.dealt = Ok(5);
        let mut back: Vec<_> = (1..=3).map(|number| was_open(number, HANGS)).collect();
        back.push(was_open(4, "work"));
        back.push(was_open(5, "work"));
        kept.back = Ok(back);
    }
    let hangs = home.composes.waits_on(HANGS);
    let home = home.started_with_its_project();
    // Three start at once, so the fourth waits for one of them.
    home.composes.has_begun(3).await;
    let device = home.linked().await;
    let in_its_talk = StartProgram {
        resume: was_open(4, "work").conversation,
        ..StartProgram::of(PROJECT, ProgramKind::Harness)
    };
    device.start_program(in_its_talk).await.unwrap();

    hangs.0.open();
    home.lists(5).await;
    tokio::time::sleep(AFTER).await;

    let numbers: Vec<u32> = kept_as(&home).iter().map(|one| one.0).collect();
    assert_eq!(numbers, [1, 2, 3, 5, 6]);
}

/// What it closed or stopped while it was there is not in what was read before it came.
#[tokio::test(flavor = "multi_thread")]
async fn a_home_starts_no_more_of_its_chats_once_a_window_came_and_went() {
    let home = a_home();
    {
        let mut kept = home.keeps.0.lock().unwrap();
        kept.dealt = Ok(5);
        kept.back = Ok((1..=5).map(|number| was_open(number, HANGS)).collect());
    }
    let hangs = home.composes.waits_on(HANGS);
    let home = home.started_with_its_project();
    home.composes.has_begun(3).await;
    let (window, serving) = home.linked_until_it_ends().await;
    window.hold_project(PROJECT, &home.path).await.unwrap();
    goes(window, serving).await;

    hangs.0.open();
    home.lists(3).await;
    tokio::time::sleep(AFTER).await;

    let numbers: Vec<u32> = kept_as(&home).iter().map(|one| one.0).collect();
    assert_eq!(numbers, [1, 2, 3]);
}

/// Looked at again as the chat takes its number: a window may hold the project, or have held it, since
/// its start began.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_does_not_come_back_where_a_window_came_as_its_number_was_looked_up() {
    for stays in [true, false] {
        let home = a_home();
        let looked_up = Gate::default();
        {
            let mut kept = home.keeps.0.lock().unwrap();
            kept.dealt = Ok(1);
            kept.back = Ok(vec![was_open(1, "work")]);
            kept.telling_waits = Some(looked_up.0.clone());
        }
        let home = home.started_with_its_project();
        tokio::time::timeout(PATIENCE, async {
            while home.keeps.0.lock().unwrap().told_dealt == 0 {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("its number is looked up");
        let (window, serving) = home.linked_until_it_ends().await;
        window.hold_project(PROJECT, &home.path).await.unwrap();
        let window = if stays {
            Some(window)
        } else {
            goes(window, serving).await;
            None
        };

        looked_up.0.open();
        tokio::time::sleep(AFTER).await;

        assert_eq!(home.composes.1.lock().unwrap().begun, 0, "stays: {stays}");
        drop(window);
    }
}

/// A window that holds the project puts its chats back itself: none is started twice.
#[tokio::test(flavor = "multi_thread")]
async fn a_home_starts_no_more_of_its_chats_once_a_window_holds_the_project() {
    let home = a_home();
    {
        let mut kept = home.keeps.0.lock().unwrap();
        kept.dealt = Ok(5);
        kept.back = Ok((1..=5).map(|number| was_open(number, HANGS)).collect());
    }
    let hangs = home.composes.waits_on(HANGS);
    let home = home.started_with_its_project();
    home.composes.has_begun(3).await;
    let window = home.linked().await;
    window.hold_project(PROJECT, &home.path).await.unwrap();

    hangs.0.open();
    home.lists(3).await;
    tokio::time::sleep(AFTER).await;

    let numbers: Vec<u32> = kept_as(&home).iter().map(|one| one.0).collect();
    assert_eq!(numbers, [1, 2, 3]);
}
