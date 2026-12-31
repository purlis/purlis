// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A program that stands in for a terminal's, for tests of what drives the host's programs: it
//! echoes what is typed, keeps what it was asked, views like a terminal (its snapshot is all it
//! wrote) and ends when stopped. And a saver that stands in for the binary's ([`Savers`]): it
//! keeps what it was asked and saves nothing. Only tests build it (`test-support`).

use std::sync::{Arc, Mutex};

use bytes::Bytes;
use futures::StreamExt;
use purlis_session_protocol::session::{Exit, Readiness};
use purlis_session_protocol::view::{Attachment, Source};
use purlis_terminal::engine::Size;
use purlis_terminal::session::Spec;
use tokio::sync::mpsc;

use purlis_session_protocol::session::{
    Confine, Confined, Listed, ReachChange, ReachNow, SandboxTold,
};

use crate::confining::{Askable, Confining, Tell};
use crate::hosting::{Looked, Older, Poke, Run, Running, Save, Saving, ToSave, Working};
use crate::hostrecord::Started;

/// What a stand-in program was asked, and what it wrote.
#[derive(Default)]
pub struct Seen {
    /// It ignores being stopped: it ends only when told to ([`StandIn::ends`]).
    pub holds_on: bool,
    pub typed: Vec<u8>,
    pub sizes: Vec<Size>,
    pub stopped: bool,
    pub written: Vec<u8>,
    /// What it writes just as a view of it is attached, ahead of that view's snapshot: output
    /// that arrives between a view being asked for and its snapshot being taken.
    pub before_a_view: Vec<u8>,
    watching: Vec<mpsc::UnboundedSender<Bytes>>,
    /// It ended ([`StandIn::ends`]): a view attached since has its last screen and no live
    /// bytes, as a terminal's that ended has.
    ended: bool,
    ends: Option<Box<dyn FnOnce(Exit) + Send>>,
    /// What a note of its strays and a hold wait on before they return ([`StandIn::waits`]).
    gate: Option<Latch>,
    /// How many notes of its strays and holds have begun waiting on the gate.
    pub waiting: usize,
    /// Its own process, where its runner gives each one ([`StandIns::with_processes`]).
    #[cfg(target_os = "linux")]
    process: Option<Process>,
    /// How many times it was asked to draw its whole screen again.
    pub drawn_again: usize,
    /// Why it takes nothing typed to it from now on, where it does not.
    pub takes_no_keys: Option<String>,
    /// What it waits on before it takes anything typed to it, where it does.
    pub keys_wait: Option<Latch>,
    /// What was typed to it is not in its terminal yet.
    pub keys_are_queued: bool,
    /// What being stopped waits on before it ends, where it does.
    pub stop_waits: Option<Latch>,
}

/// A process that does nothing for a stand-in: one this test started, or one it took over.
#[cfg(target_os = "linux")]
enum Process {
    Started(std::process::Child),
    TakenOver(u32),
}

#[cfg(target_os = "linux")]
impl Process {
    fn id(&self) -> u32 {
        match self {
            Process::Started(child) => child.id(),
            Process::TakenOver(id) => *id,
        }
    }
}

#[cfg(target_os = "linux")]
impl Drop for Process {
    fn drop(&mut self) {
        if let Process::Started(child) = self {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// What a stand-in's note of its strays and its hold wait on until it is opened: as a terminal's
/// program waits on `ps`, or on the lock its end holds while it hangs up and reaps (#6437).
#[derive(Clone, Default)]
pub struct Latch(Arc<(Mutex<bool>, std::sync::Condvar)>);

impl Latch {
    /// Lets every wait on it go, now and from now on.
    pub fn open(&self) {
        *self.0.0.lock().unwrap() = true;
        self.0.1.notify_all();
    }

    /// Waits until it is opened.
    pub fn wait(&self) {
        let mut open = self.0.0.lock().unwrap();
        while !*open {
            open = self.0.1.wait(open).unwrap();
        }
    }
}

/// A program that echoes what is typed to it, and ends with code 0 when stopped.
#[derive(Clone, Default)]
pub struct StandIn(Arc<Mutex<Seen>>);

impl StandIn {
    /// What it was asked, and what it wrote.
    pub fn seen(&self) -> std::sync::MutexGuard<'_, Seen> {
        self.0.lock().unwrap()
    }

    /// It writes `bytes`, to its next snapshot and every view.
    pub fn writes(&self, bytes: &[u8]) {
        let mut seen = self.seen();
        seen.written.extend_from_slice(bytes);
        let bytes = Bytes::copy_from_slice(bytes);
        seen.watching
            .retain(|view| view.send(bytes.clone()).is_ok());
    }

    /// Its notes of its strays and its holds wait from now on until `gate` is opened.
    pub fn waits(&self, gate: &Latch) {
        self.seen().gate = Some(gate.clone());
    }

    /// Waits on its gate, where it has one, counted in [`Seen::waiting`].
    fn at_the_gate(&self) {
        let gate = {
            let mut seen = self.seen();
            seen.waiting += 1;
            seen.gate.clone()
        };
        if let Some(gate) = gate {
            gate.wait();
        }
    }

    /// It ends with `exit`: its views' live bytes end, and whoever asked is told.
    pub fn ends(&self, exit: Exit) {
        let tell = {
            let mut seen = self.seen();
            seen.watching.clear();
            seen.ended = true;
            seen.ends.take()
        };
        if let Some(tell) = tell {
            tell(exit);
        }
    }
}

impl Source for StandIn {
    fn attach(&self) -> Attachment {
        self.attach_within(None)
    }
}

impl StandIn {
    /// A view whose snapshot is the last `history` lines it wrote, counting in `older` those it
    /// left out, or all of them.
    fn attach_within(&self, history: Option<(usize, &Older)>) -> Attachment {
        let mut seen = self.seen();
        let arrived = std::mem::take(&mut seen.before_a_view);
        seen.written.extend_from_slice(&arrived);
        let (live, mut follows) = mpsc::unbounded_channel();
        if !seen.ended {
            seen.watching.push(live);
        }
        let lines = lines(&seen.written);
        let from = history.map_or(0, |(most, older)| {
            let from = lines.len().saturating_sub(most);
            older.counted(from);
            from
        });
        Attachment {
            snapshot: Bytes::from(lines[from..].concat()),
            live: futures::stream::poll_fn(move |cx| follows.poll_recv(cx)).boxed(),
        }
    }
}

/// `written` cut after each newline: what a stand-in's history is made of.
fn lines(written: &[u8]) -> Vec<&[u8]> {
    written.split_inclusive(|byte| *byte == b'\n').collect()
}

/// A stand-in's view that draws the last lines it wrote (#4742).
struct Paged(StandIn, usize, Older);

impl Source for Paged {
    fn attach(&self) -> Attachment {
        self.0.attach_within(Some((self.1, &self.2)))
    }
}

impl Running for StandIn {
    fn write(&self, bytes: &[u8]) -> Result<(), String> {
        let waits = self.seen().keys_wait.clone();
        if let Some(gate) = waits {
            gate.wait();
        }
        let refuses = self.seen().takes_no_keys.clone();
        if let Some(why) = refuses {
            return Err(why);
        }
        self.seen().typed.extend_from_slice(bytes);
        self.writes(bytes);
        Ok(())
    }

    fn has_typed_it_all(&self, _within: std::time::Duration) -> bool {
        !self.seen().keys_are_queued
    }

    fn resize(&self, size: Size) -> Result<(), String> {
        self.seen().sizes.push(size);
        Ok(())
    }

    fn source(&self) -> Arc<dyn Source> {
        Arc::new(self.clone())
    }

    /// Its history is every line it wrote.
    fn paged_view(&self, history: u32) -> Option<(Arc<dyn Source>, Older)> {
        let most = usize::try_from(history).unwrap_or(usize::MAX);
        let older = Older::default();
        Some((Arc::new(Paged(self.clone(), most, older.clone())), older))
    }

    fn stop(&self) {
        let (holds_on, waits) = {
            let mut seen = self.seen();
            seen.stopped = true;
            (seen.holds_on, seen.stop_waits.clone())
        };
        if let Some(gate) = waits {
            gate.wait();
        }
        if !holds_on {
            self.ends(Exit::Signal("Interrupt".into()));
        }
    }

    fn note_strays(&self) {
        self.at_the_gate();
    }

    fn hold(&self, _still: bool) {
        self.at_the_gate();
    }

    fn process(&self) -> Option<u32> {
        #[cfg(target_os = "linux")]
        if let Some(process) = &self.seen().process {
            return Some(process.id());
        }
        Some(4242)
    }

    /// A stand-in's own word, never the kernel's: its process is no real one, unless its runner
    /// gives it one.
    fn process_started(&self) -> Option<String> {
        #[cfg(target_os = "linux")]
        if let Some(process) = &self.seen().process {
            return purlis_same_user::Parents::started(process.id());
        }
        Some("a stand-in's start".to_owned())
    }

    /// Something to keep where it has a process of its own: no terminal, as it has none.
    #[cfg(target_os = "linux")]
    fn to_keep(&self) -> Option<std::os::fd::OwnedFd> {
        self.seen().process.as_ref()?;
        nothing_to_hold()
    }

    fn draw_again(&self) {
        self.seen().drawn_again += 1;
    }

    fn readiness(&self) -> Readiness {
        Readiness {
            edits_lines: Some(false),
            quiet_for_ms: 1500,
        }
    }

    fn when_it_ends(&self, tell: Box<dyn FnOnce(Exit) + Send>) {
        self.seen().ends = Some(tell);
    }
}

/// A descriptor that says nothing, for a stand-in to have kept.
#[cfg(target_os = "linux")]
fn nothing_to_hold() -> Option<std::os::fd::OwnedFd> {
    Some(std::fs::File::open("/dev/null").ok()?.into())
}

/// Runs every start as a stand-in, and keeps each, with the spec it was given, and each program
/// the last host left that it was asked to end.
#[derive(Clone, Default)]
pub struct StandIns {
    /// Every start it ran, with its spec, in order.
    ran: Arc<Mutex<Vec<(Spec, StandIn)>>>,
    /// Whether the programs it runs from now on ignore being stopped.
    hold_on: Arc<Mutex<bool>>,
    /// Each program the last host left running that it was asked to end, in order.
    ended_left: Arc<Mutex<Vec<Started>>>,
    /// Whether each program it runs has a process of its own.
    #[cfg(target_os = "linux")]
    with_processes: bool,
    /// Each program of the last host's it took over, in order.
    #[cfg(target_os = "linux")]
    taken_over: Arc<Mutex<Vec<StandIn>>>,
}

#[cfg(target_os = "linux")]
impl StandIns {
    /// Each program it runs has a process of its own, which does nothing, and ends as its
    /// stand-in is let go of or its test ends: what another host can take over (#10269).
    pub fn with_processes() -> StandIns {
        StandIns {
            with_processes: true,
            ..StandIns::default()
        }
    }

    /// Each program of the last host's it took over, in order.
    pub fn taken_over(&self) -> Vec<StandIn> {
        self.taken_over.lock().unwrap().clone()
    }
}

impl StandIns {
    /// Every start it ran, with its spec, in order.
    pub fn ran(&self) -> Vec<(Spec, StandIn)> {
        self.ran.lock().unwrap().clone()
    }

    /// The last start it ran.
    pub fn last(&self) -> StandIn {
        self.ran().last().expect("something ran").1.clone()
    }

    /// Each program the last host left running that it was asked to end, in order.
    pub fn ended_left(&self) -> Vec<Started> {
        self.ended_left.lock().unwrap().clone()
    }
}

impl StandIns {
    /// The programs it runs from now on ignore being stopped ([`Seen::holds_on`]).
    pub fn hold_on(&self) {
        *self.hold_on.lock().unwrap() = true;
    }
}

impl Run for StandIns {
    fn run(&self, spec: Spec) -> Result<Arc<dyn Running>, String> {
        let program = StandIn::default();
        program.seen().holds_on = *self.hold_on.lock().unwrap();
        #[cfg(target_os = "linux")]
        if self.with_processes {
            // It reads until this test's own process ends, however it ends, so it outlives none.
            let mut waits = std::process::Command::new("cat");
            waits
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null());
            let waits =
                purlis_terminal::forklock::spawn(&mut waits).map_err(|why| why.to_string())?;
            program.seen().process = Some(Process::Started(waits));
        }
        self.ran.lock().unwrap().push((spec, program.clone()));
        Ok(Arc::new(program))
    }

    fn end_what_was_left(&self, left: &Started) {
        self.ended_left.lock().unwrap().push(left.clone());
    }

    #[cfg(target_os = "linux")]
    fn take_over(&self, left: crate::ToTakeOver) -> Result<Arc<dyn Running>, String> {
        let program = StandIn::default();
        program.seen().process = Some(Process::TakenOver(left.program.process()));
        self.taken_over.lock().unwrap().push(program.clone());
        Ok(Arc::new(program))
    }
}

/// Stands in for a binary's saver: keeps each project it was asked to save, what it was poked
/// with, and whether its saving still runs.
#[derive(Clone, Default)]
pub struct Savers(Arc<Mutex<Saved>>, Arc<std::sync::atomic::AtomicBool>);

#[derive(Default)]
struct Saved {
    started: Vec<(String, std::path::PathBuf)>,
    running: usize,
    poked: Vec<Poke>,
    told: Vec<Arc<dyn Fn(Looked) + Send + Sync>>,
    working: Vec<Arc<dyn Fn() -> Vec<Working> + Send + Sync>>,
    asks: Vec<Arc<crate::hosting::AskTheWindow>>,
}

impl Savers {
    /// Each project it was asked to save, by its id and path, in order.
    pub fn started(&self) -> Vec<(String, std::path::PathBuf)> {
        self.0.lock().unwrap().started.clone()
    }

    /// How many of its savings still run.
    pub fn running(&self) -> usize {
        self.0.lock().unwrap().running
    }

    /// What its savings were poked with, in order.
    pub fn poked(&self) -> Vec<Poke> {
        self.0.lock().unwrap().poked.clone()
    }

    /// Its last saving looks, and did `looked`.
    pub fn looks(&self, looked: Looked) {
        let told = self.0.lock().unwrap().told.last().cloned();
        if let Some(told) = told {
            told(looked);
        }
    }

    /// Its saving of the project at `path` looks, and did `looked`.
    pub fn looks_at(&self, path: &std::path::Path, looked: Looked) {
        let told = {
            let saved = self.0.lock().unwrap();
            saved
                .started
                .iter()
                .rposition(|(_, at)| at == path)
                .and_then(|which| saved.told.get(which).cloned())
        };
        told.expect("a saving of that path")(looked);
    }

    /// Who its last saving is told works in its project.
    pub fn working(&self) -> Vec<Working> {
        let working = self.0.lock().unwrap().working.last().cloned();
        working.map(|working| working()).unwrap_or_default()
    }
}

impl Savers {
    /// Its last saving asks the window who is mid-turn in `workspace`, and waits.
    pub fn asks_the_window(&self, workspace: &str) -> Option<Vec<String>> {
        let ask = self.0.lock().unwrap().asks.last().cloned();
        ask.and_then(|ask| ask(workspace))
    }
}

impl Save for Savers {
    fn save(&self, saving: ToSave) -> Result<Box<dyn Saving>, String> {
        let mut saved = self.0.lock().unwrap();
        saved.started.push((saving.project, saving.project_path));
        saved.running += 1;
        saved.told.push(Arc::from(saving.told));
        saved.working.push(Arc::from(saving.working));
        saved.asks.push(Arc::from(saving.ask_the_window));
        Ok(Box::new(StoodIn(Arc::clone(&self.0), Arc::clone(&self.1))))
    }
}

impl Savers {
    /// From now on a saving that is stopped is in the middle of a save, and lets go only once
    /// [`Self::finish_saving`] says so.
    pub fn mid_save(&self) {
        self.1.store(true, std::sync::atomic::Ordering::SeqCst);
    }

    /// The save a stopped saving was in the middle of is done.
    pub fn finish_saving(&self) {
        self.1.store(false, std::sync::atomic::Ordering::SeqCst);
    }
}

struct StoodIn(Arc<Mutex<Saved>>, Arc<std::sync::atomic::AtomicBool>);

impl Saving for StoodIn {
    fn poke(&self, poke: Poke) {
        self.0.lock().unwrap().poked.push(poke);
    }
}

impl Drop for StoodIn {
    fn drop(&mut self) {
        while self.1.load(std::sync::atomic::Ordering::SeqCst) {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        self.0.lock().unwrap().running -= 1;
    }
}

/// What a stand-in confinement was planned with and asked, and whether it has ended (#1999).
pub struct Confinement {
    pub confine: Confine,
    /// Where its plan was made, as the host said (#2445).
    pub planned: crate::confining::Planned,
    /// What the window allowed the chat it was composed for alone, as the host said (#2590).
    pub alone: Vec<u16>,
    /// Where the last host's stood, where this one stands on its listeners again (#10269).
    pub again: Option<Confined>,
    /// What it was started with kept blocked, for one started where another stood.
    pub blocked: Vec<String>,
    pub changes: Vec<ReachChange>,
    /// Each port the host gave back to it, in order (#2625).
    pub given_back: Vec<u16>,
    /// How many changes it had been told as each port was given back.
    pub given_back_after: Vec<usize>,
    pub ended: bool,
    tell: Tell,
    askable: Askable,
}

/// Starts every confinement as a stand-in that listens on nothing: it says it is at the ports
/// it is told to, keeps every change the window makes, and tells the window what a test says its
/// proxy did (#1999). Only tests build it (`test-support`).
#[derive(Clone, Default)]
pub struct StandInConfines(
    Arc<Mutex<Vec<Confinement>>>,
    Arc<Mutex<Option<String>>>,
    Arc<Gate>,
);

/// What holds a stand-in's starts until a test lets them go, and what it refuses.
#[derive(Default)]
struct Gate {
    held: Mutex<Held>,
    changed: std::sync::Condvar,
}

#[derive(Default)]
struct Held {
    holding: bool,
    waiting: usize,
    refusing_changes: Option<String>,
    /// How long a give-back waits for the port to be withdrawn first, at most, where it waits
    /// (#2625): a withdrawal that lands while a give-back is under way.
    give_back_waits: Option<std::time::Duration>,
    /// Why a plan made on another machine does not fit, where it says none does (#2445).
    not_fitting: Option<String>,
    /// Each plan made on another machine it was asked to fit, with the project's path here.
    fitted: Vec<(
        std::path::PathBuf,
        purlis_session_protocol::session::ConfinePlan,
    )>,
    /// How long each takes to end, as a proxy waits on its listeners.
    ending_takes: std::time::Duration,
    /// The services of this machine its policy no longer gives (#2738).
    not_given: Vec<u16>,
    /// Each service it was asked whether its policy gives now, with the project's path here.
    asked_whether_given: Vec<(std::path::PathBuf, u16)>,
}

impl StandInConfines {
    /// Each confinement it started, in order.
    pub fn seen(&self) -> std::sync::MutexGuard<'_, Vec<Confinement>> {
        self.0.lock().unwrap()
    }

    /// The confinement it started as `id`.
    fn with<T>(&self, id: &str, what: impl FnOnce(&mut Confinement) -> T) -> T {
        let mut seen = self.seen();
        what(
            seen.iter_mut()
                .find(|one| one.confine.confinement == id)
                .expect("a confinement it started"),
        )
    }

    /// Its proxy did `told`: the window is told as the host tells it.
    pub fn proxy_did(&self, id: &str, told: SandboxTold) {
        let tell = self.with(id, |one| Arc::clone(&one.tell));
        tell(told);
    }

    /// Whether its proxy may hold a connection while the person is asked, now.
    pub fn askable(&self, id: &str) -> bool {
        let askable = self.with(id, |one| Arc::clone(&one.askable));
        askable()
    }

    /// Whether it has ended.
    pub fn ended(&self, id: &str) -> bool {
        self.with(id, |one| one.ended)
    }

    /// It refuses every start from now on, saying `why`.
    pub fn refuse(&self, why: &str) {
        *self.1.lock().unwrap() = Some(why.to_owned());
    }

    /// Each start from now on waits, before it starts anything, until [`Self::let_starts_go`].
    pub fn hold_starts(&self) {
        self.2.held.lock().unwrap().holding = true;
    }

    /// How many starts wait now.
    pub fn waiting(&self) -> usize {
        self.2.held.lock().unwrap().waiting
    }

    /// The starts that wait go on.
    pub fn let_starts_go(&self) {
        self.2.held.lock().unwrap().holding = false;
        self.2.changed.notify_all();
    }

    /// Each takes `long` to end from now on, as a proxy's end waits on its listeners.
    pub fn take_to_end(&self, long: std::time::Duration) {
        self.2.held.lock().unwrap().ending_takes = long;
    }

    /// No plan made on another machine fits from now on, for `why` (#2445).
    pub fn refuse_to_fit(&self, why: &str) {
        self.2.held.lock().unwrap().not_fitting = Some(why.to_owned());
    }

    /// Each plan made on another machine it was asked to fit, with where its project is here.
    pub fn fitted(
        &self,
    ) -> Vec<(
        std::path::PathBuf,
        purlis_session_protocol::session::ConfinePlan,
    )> {
        self.2.held.lock().unwrap().fitted.clone()
    }

    /// It refuses every change the window makes from now on, saying `why`.
    pub fn refuse_changes(&self, why: &str) {
        self.2.held.lock().unwrap().refusing_changes = Some(why.to_owned());
    }

    /// It takes the window's changes again, from now on.
    pub fn take_changes(&self) {
        self.2.held.lock().unwrap().refusing_changes = None;
    }

    /// Its policy no longer gives a chat the service on `port` (#2738).
    pub fn no_longer_gives(&self, port: u16) {
        self.2.held.lock().unwrap().not_given.push(port);
    }

    /// Its policy gives a chat the service on `port` again.
    pub fn gives_again(&self, port: u16) {
        self.2
            .held
            .lock()
            .unwrap()
            .not_given
            .retain(|one| *one != port);
    }

    /// Each service it was asked whether its policy gives now, with where its project is here.
    pub fn asked_whether_given(&self) -> Vec<(std::path::PathBuf, u16)> {
        self.2.held.lock().unwrap().asked_whether_given.clone()
    }

    /// From now on each give-back waits, `long` at most, for its port to be withdrawn once more
    /// first (#2625).
    pub fn give_backs_wait_for_a_withdrawal(&self, long: std::time::Duration) {
        self.2.held.lock().unwrap().give_back_waits = Some(long);
    }
}

struct StandInConfining {
    id: String,
    all: StandInConfines,
}

impl crate::confining::Confine for StandInConfines {
    fn fits(&self, confining: &crate::confining::ToConfine<'_>) -> Result<(), String> {
        let mut held = self.2.held.lock().unwrap();
        held.fitted.push((
            confining.project_path.to_path_buf(),
            confining.confine.plan.clone(),
        ));
        held.not_fitting.clone().map_or(Ok(()), Err)
    }

    fn gives_now(&self, project_path: &std::path::Path, port: u16) -> Result<(), String> {
        let mut held = self.2.held.lock().unwrap();
        held.asked_whether_given
            .push((project_path.to_path_buf(), port));
        if held.not_given.contains(&port) {
            return Err(format!("the stand-in's policy no longer gives port {port}"));
        }
        Ok(())
    }

    fn confine(
        &self,
        confining: &crate::confining::ToConfine<'_>,
        tell: Tell,
        askable: Askable,
    ) -> Result<Box<dyn Confining>, String> {
        if let Some(why) = self.1.lock().unwrap().clone() {
            return Err(why);
        }
        {
            let mut held = self.2.held.lock().unwrap();
            held.waiting += 1;
            while held.holding {
                held = self.2.changed.wait(held).unwrap();
            }
            held.waiting -= 1;
        }
        self.seen().push(Confinement {
            confine: confining.confine.clone(),
            planned: confining.planned,
            alone: confining.alone.to_vec(),
            again: confining.again.as_ref().map(|again| again.at.clone()),
            blocked: confining
                .again
                .as_ref()
                .map(|again| again.blocked.to_vec())
                .unwrap_or_default(),
            changes: Vec::new(),
            given_back: Vec::new(),
            given_back_after: Vec::new(),
            ended: false,
            tell,
            askable,
        });
        Ok(Box::new(StandInConfining {
            id: confining.confine.confinement.clone(),
            all: self.clone(),
        }))
    }
}

impl Confining for StandInConfining {
    fn confined(&self) -> Confined {
        let given = self
            .all
            .with(&self.id, |one| one.confine.plan.given.clone());
        Confined {
            confinement: self.id.clone(),
            http: 50811,
            socks: 50812,
            tmp: Some("/tmp/charter-chat-standin".into()),
            routed: None,
            ssh: given.first().map(|port| format!("/tmp/given-{port}")),
            left_out: Vec::new(),
            host_name: None,
        }
    }

    /// It listens on nothing, so what it gives says nothing.
    #[cfg(target_os = "linux")]
    fn to_keep(&self) -> Option<(std::os::fd::OwnedFd, std::os::fd::OwnedFd)> {
        Some((nothing_to_hold()?, nothing_to_hold()?))
    }

    fn change(&self, change: &ReachChange) -> Result<Vec<String>, String> {
        if let Some(why) = self.all.2.held.lock().unwrap().refusing_changes.clone() {
            return Err(why);
        }
        self.all
            .with(&self.id, |one| one.changes.push(change.clone()));
        Ok(match change {
            ReachChange::Allow { host, .. } => vec![format!("{host}:443")],
            _ => Vec::new(),
        })
    }

    fn give_back(&self, port: u16) -> Result<(), String> {
        let (refusing, waits) = {
            let held = self.all.2.held.lock().unwrap();
            (held.refusing_changes.clone(), held.give_back_waits)
        };
        if let Some(why) = refusing {
            return Err(why);
        }
        if let Some(long) = waits {
            let withdrawals = || {
                self.all.with(&self.id, |one| {
                    one.changes
                        .iter()
                        .filter(|change| **change == ReachChange::WithdrawPort { port })
                        .count()
                })
            };
            let (before, until) = (withdrawals(), std::time::Instant::now() + long);
            while std::time::Instant::now() < until && withdrawals() == before {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        }
        self.all.with(&self.id, |one| {
            one.given_back.push(port);
            one.given_back_after.push(one.changes.len());
        });
        Ok(())
    }

    fn blocked(&self) -> Vec<String> {
        self.all.with(&self.id, |one| {
            let kept = one.changes.iter().filter_map(|change| match change {
                ReachChange::KeepBlocked { host } => Some(host.clone()),
                _ => None,
            });
            one.blocked.iter().cloned().chain(kept).collect()
        })
    }

    fn now(&self) -> ReachNow {
        self.all.with(&self.id, |one| ReachNow {
            asked: Vec::new(),
            allowed_live: one
                .changes
                .iter()
                .filter_map(|change| match change {
                    ReachChange::Allow { host, layer } => Some(Listed {
                        host: host.clone(),
                        layer: *layer,
                    }),
                    _ => None,
                })
                .collect(),
            next: one
                .changes
                .iter()
                .filter_map(|change| match change {
                    ReachChange::AllowNext { host } => Some(host.clone()),
                    _ => None,
                })
                .collect(),
        })
    }
}

impl Drop for StandInConfining {
    fn drop(&mut self) {
        let takes = self.all.2.held.lock().unwrap().ending_takes;
        std::thread::sleep(takes);
        self.all.with(&self.id, |one| one.ended = true);
    }
}

/// A browser that stands in for an engine's, for tests of what the host does with browsers: it
/// makes a frame when the test says so, and only while the host has asked it to show frames;
/// it keeps what it was asked.
#[derive(Clone, Default)]
pub struct StandInScreen(Arc<Mutex<Shown>>);

/// What a stand-in browser was asked.
#[derive(Default)]
pub struct Shown {
    /// The folder it was started with.
    pub data: std::path::PathBuf,
    /// Whether the host asks it for frames now.
    pub showing: bool,
    /// Each time the host asked it for frames, and each time it stopped asking.
    pub shows: u32,
    pub hides: u32,
    /// The least time between frames the host last asked for.
    pub every: Option<std::time::Duration>,
    /// The widest frame the host last asked for, or none for as wide as its pages (#2050).
    pub most_width: Option<u16>,
    /// Frames it made: only while showing.
    pub made: u32,
    /// Its page's title and load, told with each frame (#6938).
    pub title: String,
    pub load: purlis_session_protocol::browsing::PageLoad,
    /// The browser's pages, told with each frame (#6989).
    pub pages: Vec<purlis_session_protocol::browsing::ListedPage>,
    /// The browser's downloads, told with each frame (#6990).
    pub downloads: Vec<purlis_session_protocol::browsing::DownloadShown>,
    pub stopped: bool,
    /// What it was started reaching (#2013).
    pub reach: Option<purlis_session_protocol::browsing::BrowserReach>,
    /// Each act it was asked, with its id, in order (#2013).
    pub acts: Vec<(String, purlis_session_protocol::browsing::Act)>,
    /// The epoch each act was made under, in order (#2014).
    pub epochs: Vec<u64>,
    /// Whether the person drives it now, and its lease's epoch (#2014).
    pub taken_over: bool,
    pub epoch: u64,
    /// Each event of the person's it took, in order (#2014).
    pub inputs: Vec<purlis_session_protocol::browsing::Input>,
    /// The document its page shows: input aimed at another is missed, and each frame names it.
    pub document: u64,
    /// The address of that document, as an engine records it: what each frame names (#2300).
    pub address: String,
    /// Its pages' size.
    pub size: (u16, u16),
    /// The address of each login purlis performed in it, in order (#2016): never its values.
    pub logins: Vec<String>,
    /// Each secret purlis filled into it (#5122), as `<key> into <field> on <origin>`, in order:
    /// never a value.
    pub fills: Vec<String>,
    /// The kept login it was opened from, where it was (#2021).
    pub kept: Option<purlis_session_protocol::browsing::KeptLogin>,
    /// What it answers its next acts with, in order; once none is left, a settled page.
    answers: std::collections::VecDeque<Result<purlis_session_protocol::browsing::Browsed, String>>,
    /// The size its DevTools were opened or sized at, while open (#2028).
    pub inspecting: Option<(u16, u16)>,
    /// Whether the host asks it for frames of its DevTools now.
    pub showing_devtools: bool,
    /// Each event of the person's its DevTools took, in order.
    pub devtools_inputs: Vec<purlis_session_protocol::browsing::Input>,
    devtools_sink: Option<crate::browsers::FrameSink>,
    devtools_closed: Option<Box<dyn FnOnce(&'static str) + Send>>,
    sink: Option<crate::browsers::FrameSink>,
    ends: Option<Box<dyn FnOnce(crate::browsers::ScreenEnded) + Send>>,
}

impl Shown {
    /// What its page is, as the host is told with a frame (#6938).
    fn page(&self) -> purlis_session_protocol::browsing::PageShown {
        purlis_session_protocol::browsing::PageShown {
            address: self.address.clone(),
            title: self.title.clone(),
            load: self.load.clone(),
            pages: self.pages.clone(),
            downloads: self.downloads.clone(),
        }
    }
}

impl StandInScreen {
    pub fn shown(&self) -> std::sync::MutexGuard<'_, Shown> {
        self.0.lock().unwrap()
    }

    /// It makes `image` as its next frame, when the host is asking for frames.
    pub fn makes(&self, image: &[u8]) {
        let (sink, document, page) = {
            let mut shown = self.shown();
            if !shown.showing {
                return;
            }
            if !image.is_empty() {
                shown.made += 1;
            }
            (shown.sink.clone(), shown.document, shown.page())
        };
        if let Some(sink) = sink {
            sink(
                purlis_session_protocol::browsing::Aim {
                    page: "p1".into(),
                    document,
                },
                page,
                Bytes::copy_from_slice(image),
            );
        }
    }

    /// It tells the host what its page is now, with no image (#6938), when the host is asking
    /// for frames.
    pub fn tells(&self) {
        self.makes(&[]);
    }

    /// Its DevTools make `image` as their next frame, when the host asks for theirs (#2028).
    pub fn devtools_make(&self, image: &[u8]) {
        let sink = {
            let shown = self.shown();
            if !shown.showing_devtools {
                return;
            }
            shown.devtools_sink.clone()
        };
        if let Some(sink) = sink {
            sink(
                purlis_session_protocol::browsing::Aim {
                    page: "devtools".into(),
                    document: 1,
                },
                purlis_session_protocol::browsing::PageShown::default(),
                Bytes::copy_from_slice(image),
            );
        }
    }

    /// Its DevTools close by themselves, saying `why`, as when the page they inspect goes
    /// (#2028).
    pub fn devtools_close(&self, why: &'static str) {
        let closed = {
            let mut shown = self.shown();
            shown.inspecting = None;
            shown.devtools_closed.take()
        };
        if let Some(closed) = closed {
            closed(why);
        }
    }

    /// It answers its next act with `answer`.
    pub fn answers(&self, answer: Result<purlis_session_protocol::browsing::Browsed, String>) {
        self.shown().answers.push_back(answer);
    }

    /// The engine ended by itself: it acts no more.
    pub fn ends(&self, exit: Exit) {
        let tell = {
            let mut shown = self.shown();
            shown.stopped = true;
            shown.ends.take()
        };
        if let Some(tell) = tell {
            tell(crate::browsers::ScreenEnded {
                exit,
                why: "the stand-in's engine ended".into(),
            });
        }
    }
}

impl crate::browsers::Screen for StandInScreen {
    /// A stand-in reaches nothing, whatever it is told.
    fn reach_now(
        &self,
        _reach: &purlis_session_protocol::browsing::BrowserReach,
    ) -> Result<(), String> {
        Ok(())
    }

    fn show(&self, frames: crate::browsers::FrameSink) {
        let mut shown = self.shown();
        shown.showing = true;
        shown.shows += 1;
        shown.sink = Some(frames);
    }

    fn pace(&self, every: std::time::Duration) {
        self.shown().every = Some(every);
    }

    fn narrow(&self, most: Option<u16>) {
        self.shown().most_width = most;
    }

    fn hide(&self) {
        let mut shown = self.shown();
        shown.showing = false;
        shown.hides += 1;
        shown.sink = None;
    }

    fn size(&self) -> (u16, u16) {
        let size = self.shown().size;
        if size == (0, 0) { (1280, 800) } else { size }
    }

    fn process(&self) -> Option<u32> {
        Some(5151)
    }

    fn stop(&self) {
        {
            let mut shown = self.shown();
            shown.stopped = true;
            shown.showing = false;
            shown.sink = None;
        }
        self.ends(Exit::Code(0));
    }

    fn when_it_ends(&self, tell: Box<dyn FnOnce(crate::browsers::ScreenEnded) + Send>) {
        self.shown().ends = Some(tell);
    }

    fn act(
        &self,
        call_id: &str,
        act: purlis_session_protocol::browsing::Act,
        epoch: u64,
        _project: &std::path::Path,
    ) -> Result<purlis_session_protocol::browsing::Browsed, crate::browsers::NotActed> {
        let mut shown = self.shown();
        if shown.stopped {
            return Err(crate::browsers::NotActed::Ended);
        }
        if shown.taken_over || epoch != shown.epoch {
            return Err(crate::browsers::NotActed::Refused(
                "the person took this browser over while the call ran".into(),
            ));
        }
        shown.acts.push((call_id.to_owned(), act));
        shown.epochs.push(epoch);
        shown
            .answers
            .pop_front()
            .unwrap_or_else(|| {
                Ok(purlis_session_protocol::browsing::Browsed {
                    settled: true,
                    ..Default::default()
                })
            })
            .map_err(crate::browsers::NotActed::Refused)
    }

    fn take_over(&self) -> u64 {
        let mut shown = self.shown();
        shown.taken_over = true;
        shown.epoch += 1;
        shown.epoch
    }

    fn hand_back(&self) -> u64 {
        let epoch = {
            let mut shown = self.shown();
            shown.taken_over = false;
            shown.epoch += 1;
            shown.epoch
        };
        // As an engine's: the hand-back closes its DevTools.
        self.devtools_close("handed_back");
        epoch
    }

    fn inspect(
        &self,
        width: u16,
        height: u16,
        ended: Box<dyn FnOnce(&'static str) + Send>,
    ) -> Result<(), crate::browsers::NotTaken> {
        let mut shown = self.shown();
        if !shown.taken_over {
            return Err(crate::browsers::NotTaken::NotDriving);
        }
        shown.inspecting = Some((width, height));
        shown.devtools_closed = Some(ended);
        Ok(())
    }

    fn show_inspector(&self, frames: crate::browsers::FrameSink) {
        let mut shown = self.shown();
        shown.showing_devtools = true;
        shown.devtools_sink = Some(frames);
    }

    fn hide_inspector(&self) {
        let mut shown = self.shown();
        shown.showing_devtools = false;
        shown.devtools_sink = None;
    }

    fn inspector_input(
        &self,
        input: &purlis_session_protocol::browsing::Input,
    ) -> Result<(), crate::browsers::NotTaken> {
        let mut shown = self.shown();
        if !shown.taken_over {
            return Err(crate::browsers::NotTaken::NotDriving);
        }
        if shown.inspecting.is_none() {
            return Err(crate::browsers::NotTaken::Missed);
        }
        shown.devtools_inputs.push(input.clone());
        Ok(())
    }

    fn input(
        &self,
        input: &purlis_session_protocol::browsing::Input,
    ) -> Result<(), crate::browsers::NotTaken> {
        use purlis_session_protocol::browsing::Input;
        let mut shown = self.shown();
        if shown.stopped {
            return Err(crate::browsers::NotTaken::Ended);
        }
        if !shown.taken_over {
            return Err(crate::browsers::NotTaken::NotDriving);
        }
        let (Input::Mouse { aim, .. }
        | Input::Key { aim, .. }
        | Input::Navigate { aim, .. }
        | Input::Watch { aim, .. }) = input;
        if aim.document != shown.document {
            return Err(crate::browsers::NotTaken::Missed);
        }
        shown.inputs.push(input.clone());
        Ok(())
    }

    fn size_to(&self, width: u16, height: u16) -> Result<(), crate::browsers::NotTaken> {
        let mut shown = self.shown();
        if !shown.taken_over {
            return Err(crate::browsers::NotTaken::NotDriving);
        }
        shown.size = (width, height);
        Ok(())
    }

    /// Fills as an engine would, under the agent's lease of `epoch` (#5122): it answers its next
    /// act's answer, or refuses where the person drives it or the lease moved on.
    fn fill_secret(
        &self,
        epoch: u64,
        fill: &purlis_session_protocol::browsing::FillSecret,
    ) -> Result<purlis_session_protocol::browsing::Browsed, crate::browsers::NotActed> {
        let mut shown = self.shown();
        if shown.stopped {
            return Err(crate::browsers::NotActed::Ended);
        }
        if shown.taken_over || epoch != shown.epoch {
            return Err(crate::browsers::NotActed::Refused(
                crate::browsers::A_BROWSER_THE_PERSON_DRIVES.into(),
            ));
        }
        shown.fills.push(format!(
            "{} into {} on {}",
            fill.key, fill.target, fill.origin
        ));
        shown
            .answers
            .pop_front()
            .unwrap_or_else(|| {
                Ok(purlis_session_protocol::browsing::Browsed {
                    settled: true,
                    ..Default::default()
                })
            })
            .map_err(crate::browsers::NotActed::Refused)
    }

    /// Logs in as an engine would: it takes the lease and hands it back two epochs on, and
    /// answers its next act's answer.
    fn log_in(
        &self,
        login: &purlis_session_protocol::browsing::LogIn,
    ) -> Result<crate::browsers::LoginEnded, crate::browsers::NotActed> {
        let mut shown = self.shown();
        if shown.stopped {
            return Err(crate::browsers::NotActed::Ended);
        }
        if shown.taken_over {
            return Err(crate::browsers::NotActed::Refused(
                crate::browsers::A_BROWSER_THE_PERSON_DRIVES.into(),
            ));
        }
        shown.logins.push(login.address.clone());
        shown.epoch += 2;
        let outcome = shown
            .answers
            .pop_front()
            .unwrap_or_else(|| {
                Ok(purlis_session_protocol::browsing::Browsed {
                    settled: true,
                    ..Default::default()
                })
            })
            .map_err(crate::browsers::NotActed::Refused);
        Ok(crate::browsers::LoginEnded {
            driver: purlis_session_protocol::browsing::Driver::Agent,
            epoch: shown.epoch,
            outcome,
        })
    }
}

/// Starts every browser as a stand-in, each with its data folder in one folder, and keeps each.
#[derive(Clone)]
pub struct StandInBrowsers {
    folder: std::path::PathBuf,
    started: Arc<Mutex<Vec<StandInScreen>>>,
    budget: Option<usize>,
    starts: Arc<Starts>,
}

/// Whether starts wait to be let go, how many wait now, and whether the next one fails.
#[derive(Default)]
struct Starts {
    held: Mutex<StartsHeld>,
    let_go: std::sync::Condvar,
}

#[derive(Default)]
struct StartsHeld {
    holding: bool,
    waiting: usize,
    fail_next: bool,
    /// The next start fails as an engine that cannot make its sandbox does (#2899).
    no_sandbox_next: bool,
    /// The download the last start was given (#2207).
    download: Option<crate::browsers::Download>,
}

/// What a stand-in browser's start that fails for the engine's sandbox says (#2899).
pub const NO_SANDBOX_SAID: &str = "the stand-in engine cannot make its sandbox here";

impl StandInBrowsers {
    /// Browsers whose data folders are made in `folder`.
    pub fn in_folder(folder: impl Into<std::path::PathBuf>) -> Self {
        StandInBrowsers {
            folder: folder.into(),
            started: Arc::default(),
            budget: None,
            starts: Arc::default(),
        }
    }

    /// At most `budget` browsers run at once on its device (#2611).
    pub fn budgeted(self, budget: usize) -> Self {
        StandInBrowsers {
            budget: Some(budget),
            ..self
        }
    }

    /// Each start waits until [`StandInBrowsers::let_starts_go`]: a browser still starting.
    pub fn holding_starts(self) -> Self {
        self.held().holding = true;
        self
    }

    /// How many starts wait to be let go now.
    pub fn waiting(&self) -> usize {
        self.held().waiting
    }

    /// Lets every start waiting go on, and every one after it.
    pub fn let_starts_go(&self) {
        self.held().holding = false;
        self.starts.let_go.notify_all();
    }

    /// The next start fails, as an engine that does not start does.
    pub fn fails_next(&self) {
        self.held().fail_next = true;
    }

    /// The next start fails as an engine that cannot make its sandbox here does (#2899).
    pub fn fails_next_for_the_engines_sandbox(&self) {
        self.held().no_sandbox_next = true;
    }

    fn held(&self) -> std::sync::MutexGuard<'_, StartsHeld> {
        self.starts
            .held
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The download the last start was given (#2207): what a test tells progress through, and
    /// asks whether it was cancelled.
    pub fn download(&self) -> Option<crate::browsers::Download> {
        self.held().download.clone()
    }

    /// Every browser it started, in order.
    pub fn started(&self) -> Vec<StandInScreen> {
        self.started.lock().unwrap().clone()
    }
}

impl crate::browsers::Browsers for StandInBrowsers {
    fn data_folders(&self) -> Result<std::path::PathBuf, String> {
        Ok(self.folder.clone())
    }

    fn budget(&self) -> Option<usize> {
        self.budget
    }

    fn start(
        &self,
        data: &std::path::Path,
        reach: Option<&purlis_session_protocol::browsing::BrowserReach>,
        kept: Option<&purlis_session_protocol::browsing::KeptLogin>,
        download: &crate::browsers::Download,
    ) -> Result<Arc<dyn crate::browsers::Screen>, crate::browsers::NotStarted> {
        {
            let mut held = self.held();
            held.download = Some(download.clone());
            if std::mem::take(&mut held.no_sandbox_next) {
                return Err(crate::browsers::NotStarted::NoEngineSandbox(
                    NO_SANDBOX_SAID.to_owned(),
                ));
            }
            if std::mem::take(&mut held.fail_next) {
                return Err("the stand-in engine did not start".into());
            }
            held.waiting += 1;
            while held.holding {
                held = self
                    .starts
                    .let_go
                    .wait(held)
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
            }
            held.waiting -= 1;
        }
        // A download the person cancelled keeps nothing, and the start is refused for it.
        if download.is_cancelled() {
            return Err(crate::browsers::ENGINE_DOWNLOAD_CANCELLED.into());
        }
        std::fs::create_dir_all(data).map_err(|why| why.to_string())?;
        let screen = StandInScreen::default();
        screen.shown().data = data.to_path_buf();
        screen.shown().reach = reach.cloned();
        screen.shown().kept = kept.cloned();
        self.started.lock().unwrap().push(screen.clone());
        Ok(Arc::new(screen))
    }
}

/// In-memory lines a test cuts: each [`Lines::line`] is a pair of ends joined through a task,
/// and [`Lines::cut`] cuts every line made so far, so both ends read their end, as a dropped
/// connection does (#2496). A clone is the same lines.
#[derive(Clone, Default)]
pub struct Lines(Arc<Mutex<Vec<tokio::task::AbortHandle>>>);

impl Lines {
    /// A new line, as its two ends.
    pub fn line(&self) -> (tokio::io::DuplexStream, tokio::io::DuplexStream) {
        let (ours, line_a) = tokio::io::duplex(256 * 1024);
        let (line_b, theirs) = tokio::io::duplex(256 * 1024);
        let line = tokio::spawn(async move {
            let (mut line_a, mut line_b) = (line_a, line_b);
            let _ = tokio::io::copy_bidirectional(&mut line_a, &mut line_b).await;
        });
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(line.abort_handle());
        (ours, theirs)
    }

    /// Cut every line made so far.
    pub fn cut(&self) {
        for line in self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .drain(..)
        {
            line.abort();
        }
    }
}
