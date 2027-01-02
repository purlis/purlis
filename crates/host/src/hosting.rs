// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The hosted programs a session host runs, and the session protocol they answer (#1998).
//!
//! **A start is composed by the binary, and run here.** The host holds projects, deals each
//! chat's number in its project, and runs, writes to, resizes, views, stops and closes what it
//! started. How a start becomes a program and its environment is the binary's: the window's
//! binary and `purlis` each hand the host a [`Compose`] built on the core, so a chat in the host
//! starts with the environment and `PATH` the same code gives it in the window, and this crate
//! links no core.
//!
//! **What runs a composed start is a seam too** ([`Run`]): a terminal ([`Terminals`]), or a
//! test's stand-in, so what the host does with its programs is tested without a terminal.
//!
//! **Each held project's hook channel is the host's** (#2000, [`Hear`]): the host binds the
//! socket its chats' hooks write to, deals each chat its number and issues it its token, records
//! its program, and admits every line as the window did; each line it admits is pushed to the
//! window that holds the project ([`Pushed::Heard`]), whose reply comes back
//! ([`Command::ReplyHeard`]). The host is each chat's ancestor, so a hook admits it.
//!
//! **Each held project's board is kept here too** (#2194): the window tells the channel each
//! move it makes (`board_moved`) and reads the board whole as it holds the project (`board`).
//! A project outlives the link that held it, with its channel and its board, while it has a
//! program the window has not closed, running or ended: its chats are heard while no window is
//! there, and a window that comes back reads how each one ended.
//!
//! **Every hosted program is inside a chat to the admission check.** The holder the check is
//! given is the window, when the window started this host, or the host itself: a hosted
//! program, and everything it starts, is below both from its first instruction, so a peer among
//! them is refused every person's scope (ADR 0068 §5, FD-27's item 2). Each program's pid is
//! listed too, so one that left the host's tree and kept its session is refused as well.
//!
//! **The event log is the host's, and so is what a program's end leaves** (#2003, [`Record`]):
//! the window's writes reach it as `record`, and as each program ends the host tells its binary
//! how and why, with whether a window held its project then, so the end is kept with the window
//! gone.
//!
//! **The kill switch is the host's** (#2001, ADR 0071): `stop_all` ends every program it runs
//! and starts none until the window re-arms, and the stop is kept in the host's own folder
//! ([`crate::killswitch`]), so a host started again while stopped starts nothing either. The
//! one start let through while stopped is a shell the window opens: looking at what the agents
//! did is the operator's act (ADR 0071, ruled 3), and the window, which alone may re-arm, says
//! which shell is the operator's.
//!
//! **A held project is saved here when the window asks** (#2002): the host runs the binary's
//! saver for it ([`Save`]), the project's watcher and auto-save, built on the core as a start
//! is composed, and tells the window what each look did: only a link that may save a project
//! ([`Power::Save`]) and holds it there hears how saving it goes, its saver's question of who is
//! mid-turn included. One saver per project at each place it is held (#2178), however often it
//! is asked. A link that ends without a word leaves it saving, so the project is saved while the
//! window is gone for a
//! moment; the window's own stop, or every window letting go of the project, ends it.

mod at_home;
mod of_clearings;
mod of_hands;
mod of_home_asks;
mod of_phone_feeds;
mod of_phone_follows;
mod of_phone_reads;
mod of_phone_screens;
mod of_phone_starts;
mod of_phones;
mod of_starts;
#[cfg(target_os = "linux")]
mod taking_over;
#[cfg(target_os = "linux")]
pub use taking_over::{Restarting, ToTakeOver};

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, Weak};
use std::time::{Duration, Instant};

use bytes::Bytes;
use futures::StreamExt;
use purlis_session_protocol::asks::{AnswerOnce, AskCursor, AskOutcome, AskShown, AsksNowHeld};
use purlis_session_protocol::auth::Scope;
use purlis_session_protocol::browsing::{Driver, Input};
use purlis_session_protocol::grants::Power;
use purlis_session_protocol::local::Chats;
use purlis_session_protocol::session::{
    self, Answer, Attached, Chat, Command, Confined, Exit, HeldProgram, Peer, ProgramKind,
    PromptHolds, Pushed, Readiness, Refusal, SandboxTold, Since, StartProgram, ViewKind, ViewRole,
};
use purlis_session_protocol::version::{Build, Speaks, Version};
use purlis_session_protocol::view::{Attachment, Source, ViewId};
use purlis_terminal::engine::{AlacrittyEngine, SCROLLBACK, Size};
use purlis_terminal::session::{NOT_KNOWN, NOT_KNOWN_AFTER_ITS_SESSION, Session, Spec};
use tokio::sync::mpsc;

use crate::asks::answers::{Known, Named};
use crate::asks::{By, Claimed};

use crate::browsers::{Browser, Browsers, NoBrowsers};
use crate::confining::{Confine, ConfinesNothing, Confining, Planned, ToConfine};
use crate::hearing::{Channel, HandOn, Hear, HearsNothing};
use crate::hostrecord::{HostRecord, Started};
use crate::killswitch::{NoStopsElsewhere, StopsElsewhere, Switch};
use crate::recording::{Ended, Record, RecordsNothing, Stopped};
use crate::serving::Window;

#[cfg(test)]
pub(crate) use of_phone_feeds::SILENT_FOR;
pub(crate) use of_phone_feeds::Watching;

/// A start, as the host hands it to its [`Compose`]: the project it is in, the number the chat
/// was dealt there, and what the client asked for.
pub struct ToCompose<'a> {
    /// The project's stable id.
    pub project: &'a str,
    /// Where the project is on this machine.
    pub project_path: &'a Path,
    /// The chat's number in its project.
    pub number: u32,
    /// The size its terminal starts at.
    pub size: Size,
    /// The start, as the client sent it.
    pub start: &'a StartProgram,
    /// Where its hooks report, and the token they carry, as its project's channel issued them:
    /// none where the host hears no channel for the project (#2000). A window's launch carries
    /// the same.
    pub reporting: Option<&'a session::Reporting>,
    /// The chat's prompt key, which the host minted for a start it composes (1.60, #3369): set
    /// in its environment for its hooks. A window's launch carries its own.
    pub prompt_key: Option<&'a session::PromptKey>,
    /// The word of the scope of the link the start came on, or [`THE_HOME`]: what its run says
    /// started it (#2171).
    pub started_by: &'static str,
    /// What the host does beside a start its binary composes itself (#2171).
    pub beside: &'a dyn Beside,
}

/// What a run says started it where that was its project's home itself ([`Hosting::start_as_home`]),
/// as another's says the scope of a link.
pub const THE_HOME: &str = "home";

/// **A chat a host starts as its project's home** ([`Hosting::start_as_home`]), by its names: what
/// only a window or a relay may send with a start has no place here.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NamedChat {
    /// The project's stable id, whose home this host is.
    pub project: String,
    pub workspace: Option<String>,
    pub persona: Option<String>,
    pub profile: Option<String>,
    pub harness: Option<String>,
    /// The conversation it goes on with, where it goes on with one.
    pub resume: Option<String>,
    pub first_message: Option<String>,
}

impl NamedChat {
    fn start(self) -> StartProgram {
        StartProgram {
            workspace: self.workspace,
            persona: self.persona,
            profile: self.profile,
            harness: self.harness,
            resume: self.resume,
            first_message: self.first_message,
            ..StartProgram::of(self.project, ProgramKind::Harness)
        }
    }
}

/// Turns a start into the program to run and the environment it runs with: the binary's, built
/// on the core, so the host links none of it (#1998).
pub trait Compose: Send + Sync + 'static {
    /// The program to run for `starting`, or why it cannot be started, in a sentence. Called
    /// off the host's runtime: it may read files and wait on [`ToCompose::beside`].
    fn compose(&self, starting: &ToCompose<'_>) -> Result<Spec, String>;

    /// **`start`, composed as chat `number` of the project at `path`, whose home this host is, did
    /// not start** (#10618): what was kept of it as it was composed goes. It may block.
    fn did_not_start(&self, path: &Path, number: u32, start: &StartProgram) {
        let _ = (path, number, start);
    }

    /// **Run `run` of the chat whose id is `chat`, chat `number` of the project at `path`, whose home
    /// this host is, is over** (#10618): the chat was closed, and that run's program has ended. What
    /// was kept of that run goes, and nothing of another run or another chat. It may block.
    fn is_over(&self, path: &Path, number: u32, chat: &str, run: Option<&str>) {
        let _ = (path, number, chat, run);
    }

    /// **How the run of `spec` is sandboxed, as this host applies it** (#2636), where
    /// `confined` says whether a confinement holds it: read from what is started, never from
    /// the start. A binary that wraps its programs says by which sandbox; by default a
    /// confined run is held by its proxy, and any other is off.
    fn sandbox_of(&self, spec: &Spec, confined: bool) -> session::RunSandbox {
        let _ = spec;
        if confined {
            session::RunSandbox::By("proxy".to_owned())
        } else {
            session::RunSandbox::Off
        }
    }

    /// **Opens again the forge route of a chat this host takes back** (#10465), from what the last
    /// host's composition had it keep ([`Beside::keeps_its_route`]), before its confinement stands
    /// again. What it answers to hold goes with that confinement, whether the route opened or not:
    /// one that did not stays closed, and why is said. Blocking.
    #[cfg(unix)]
    fn opens_its_route_again(&self, again: RouteAgain<'_>) -> RouteOpenedAgain {
        let _ = again;
        RouteOpenedAgain {
            held: None,
            opened: Err("this host opens no forge route".into()),
            kept: None,
        }
    }

    /// **Told that `process`, the program of a chat of the project at `project`, uses the route
    /// `kept` opens again** ([`Beside::keeps_its_route`]), as it is first kept past this host
    /// (#10603): between this host's crash and the next one's start only that program runs, and a
    /// sweep by another purlis is to leave its route. Blocking.
    fn notes_who_uses_its_route(&self, project: &Path, kept: &serde_json::Value, process: u32) {
        let _ = (project, kept, process);
    }

    /// **Removes what routes of ended chats left on disk** (#10465), once this host has taken back
    /// the chats it could of the last one's: `projects` are where those were. What a chat taken
    /// back holds, or any process that runs, is left. `ended` are the programs it did not take back
    /// and has ended: each may still be going, and uses nothing.
    fn sweeps_routes(&self, projects: &[&Path], ended: &[u32]) {
        let _ = (projects, ended);
    }
}

/// A chat whose forge route is to be opened again ([`Compose::opens_its_route_again`]).
#[cfg(unix)]
pub struct RouteAgain<'a> {
    pub project: &'a str,
    pub project_path: &'a Path,
    /// Its program's id, and the run its start began, which its route is known by.
    pub chat: &'a str,
    pub run: &'a str,
    /// What opens streams to the window that started it: `None` where none could come back.
    pub opens: Option<purlis_session_protocol::forge::Opens>,
    /// What [`Beside::keeps_its_route`] was told.
    pub kept: &'a serde_json::Value,
}

/// What [`Compose::opens_its_route_again`] answers.
#[cfg(unix)]
pub struct RouteOpenedAgain {
    /// Held with the chat's confinement.
    pub held: Option<HeldForIt>,
    pub opened: Result<RouteDoor, String>,
    /// What the host after this one opens it by, in place of what this one was given (#10603).
    /// `None` leaves that as it was.
    pub kept: Option<serde_json::Value>,
}

/// Where a confinement's proxy hands its forge connections, and the secret it proves itself with,
/// in hex: what [`session::ForgeEgress`] says of a route's door.
#[cfg(unix)]
pub struct RouteDoor {
    pub door: std::net::SocketAddr,
    pub handoff: String,
}

/// **What the host does beside a start its binary composes itself** (#2171): a start with no
/// launch is composed in the host from the project's own files, and what the window does beside
/// its own start is done here.
pub trait Beside {
    /// **Whether this host is the home of the project the program is in, now** (#10618), which
    /// alone reads a key its profile hands it with no window there. Asked anew each time, and
    /// `false` where it cannot be told.
    fn is_at_home(&self) -> bool {
        false
    }
    /// Starts the confinement `plan` plans for the program being started, in its project: the
    /// program's own from the first, so it ends with the program, or with the start where the
    /// start fails. Its proxy asks nobody, and no link hears it, unless the start named its
    /// confinement ([`StartProgram::confinement`], #2407): then it is named to the link the
    /// start came on, which hears it and is asked.
    fn confine(&self, plan: &session::ConfinePlan) -> Result<session::Confined, String>;
    /// Writes `entry` in the event log this host holds, durably, or says why not.
    fn record(&self, entry: serde_json::Value) -> Result<(), String>;
    /// **What reads confinement `confinement` as it is now** (#3407), where it is one
    /// [`Self::confine`] started for this program: what its board holds each time it is asked,
    /// the hosts allowed live for the chat since it started among it, and nothing once it has
    /// ended. `None` where the host reads none.
    fn reach_of(&self, confinement: &str) -> Option<ReachOf> {
        let _ = confinement;
        None
    }
    /// **Told the skills the program being composed was armed with** (1.77, SK-15h, #4218):
    /// kept with it in memory alone, and answered to its start and a window that takes it back.
    fn armed(&self, skills: Vec<session::ArmedSkill>) {
        let _ = skills;
    }
    /// **Told the skills its persona names that the program being composed starts without
    /// here** (1.81, SK-5d, #2977): answered to its start alone, so its window says them on its
    /// tab.
    fn not_there(&self, not: session::SkillsNotThere) {
        let _ = not;
    }
    /// **What opens forge streams for the program being composed** (1.107, #8734): given where
    /// its start carried a forge route ([`StartProgram::forge`]) and came on a link that may
    /// compose a start. Each stream reaches that link under the program's run.
    #[cfg(unix)]
    fn forge_streams(&self) -> Option<purlis_session_protocol::forge::Opens> {
        None
    }
    /// **Keeps `held` for as long as the program's confinement** (#8734): a chat's doors on a
    /// runner, which go when its confinement ends, by any of its ends. Held before the
    /// confinement is started ([`Self::confine`]); one held with none started goes with the
    /// start.
    fn hold(&self, held: HeldForIt) {
        drop(held);
    }
    /// **Told what opens the program's forge route again** (#10465): kept with what the next host
    /// needs of it, in memory alone, and handed to [`Compose::opens_its_route_again`]. The host
    /// reads nothing in it.
    fn keeps_its_route(&self, kept: serde_json::Value) {
        let _ = kept;
    }
}

/// What a start's composition holds for its program ([`Beside::hold`]).
pub type HeldForIt = Box<dyn std::any::Any + Send + Sync>;

/// What a confinement's board holds now, read each time it is asked ([`Beside::reach_of`]).
/// The same type as the core's `hostedchats::Live`, which keeps it with a chat's record.
pub type ReachOf = Arc<dyn Fn() -> session::ReachNow + Send + Sync + 'static>;

/// A host whose binary composes no start: every start is refused with a sentence.
pub struct ComposesNothing;

impl Compose for ComposesNothing {
    fn compose(&self, _starting: &ToCompose<'_>) -> Result<Spec, String> {
        Err("this session host was given no way to compose a start".into())
    }
}

/// What one look of a project's auto-save did, as its saver tells it (#2002).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Looked {
    /// It saved the project.
    pub saved: bool,
    /// What it did moved files in the tree: a fast-forward, a save's rebase.
    pub moved_tree: bool,
}

/// What a project's saver is told between its looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Poke {
    /// A program in the project ended: its work is most likely done.
    ProgramEnded,
    /// The window came back into focus: fetch, unless it fetched a moment ago.
    Fetch,
}

/// A program running in a project, as its saver asks who could be writing it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Working {
    /// Its number in its project.
    pub number: u32,
    /// Where it started, where the start said.
    pub cwd: Option<PathBuf>,
}

/// A project to save, as the host hands it to its [`Save`].
pub struct ToSave {
    /// The project's stable id.
    pub project: String,
    /// Where the project is on this machine.
    pub project_path: PathBuf,
    /// Told what each look that did something did.
    pub told: Box<dyn Fn(Looked) + Send + Sync>,
    /// The programs running in the project now.
    pub working: Box<dyn Fn() -> Vec<Working> + Send + Sync>,
    /// The chats mid-turn in a workspace of the project, as the window's board says, by the
    /// names the window shows; `None` when no window is linked, or it did not answer within
    /// [`ASK_WITHIN`], or it cannot tell. Asked from the saver's own thread: it waits.
    pub ask_the_window: Box<AskTheWindow>,
}

/// Asks the window which chats are mid-turn in a workspace ([`ToSave::ask_the_window`]).
pub type AskTheWindow = dyn Fn(&str) -> Option<Vec<String>> + Send + Sync;

/// How long the host waits for the window to say who is mid-turn, before the saver takes every
/// chat it runs there as mid-turn.
pub const ASK_WITHIN: Duration = Duration::from_secs(2);

/// Saves a held project: its watcher and its auto-save, the binary's, built on the core, so
/// this crate links none of it (#2002).
pub trait Save: Send + Sync + 'static {
    /// Start saving `saving`'s project, or say why it cannot be saved, in a sentence. Dropping
    /// what it answers stops it.
    fn save(&self, saving: ToSave) -> Result<Box<dyn Saving>, String>;
}

/// A project being saved. Dropping it stops the saving.
pub trait Saving: Send + 'static {
    /// Something to act on at its next look.
    fn poke(&self, poke: Poke);
}

/// A host whose binary saves nothing: every `start_saving` is refused with a sentence.
pub struct SavesNothing;

impl Save for SavesNothing {
    fn save(&self, _saving: ToSave) -> Result<Box<dyn Saving>, String> {
        Err("this session host was given no way to save a project".into())
    }
}

/// Runs a composed start.
pub trait Run: Send + Sync + 'static {
    fn run(&self, spec: Spec) -> Result<Arc<dyn Running>, String>;

    /// **Ends what a program the last host ran left behind** (#2007), as that host's host record
    /// wrote it down: its process group, where its process is still the one that was started.
    /// Called before this host serves anyone, for each program the last host left running.
    /// Nothing, for what runs no process of its own.
    fn end_what_was_left(&self, left: &Started) {
        let _ = left;
    }

    /// **Runs on a program the last host started** (#10269), or says why it cannot: what runs no
    /// terminal of its own takes none over.
    #[cfg(target_os = "linux")]
    fn take_over(&self, left: ToTakeOver) -> Result<Arc<dyn Running>, String> {
        let _ = left;
        Err("this host takes over no program of another's".into())
    }
}

/// A program the host runs, as the host drives it. Each call that can wait on the program
/// (`stop`) is made off the host's runtime.
pub trait Running: Send + Sync + 'static {
    /// Bytes typed to it, as they are.
    fn write(&self, bytes: &[u8]) -> Result<(), String>;
    /// Whether everything typed to it so far is in its terminal, waiting at most `within`: what is
    /// not is lost with this process. Not, where it cannot say.
    fn has_typed_it_all(&self, _within: Duration) -> bool {
        false
    }
    /// Its terminal's new size.
    fn resize(&self, size: Size) -> Result<(), String>;
    /// What a view of it attaches to.
    fn source(&self) -> Arc<dyn Source>;
    /// One more descriptor of its terminal, for whoever is to keep it past this process
    /// (#10269); none where it has none.
    #[cfg(target_os = "linux")]
    fn to_keep(&self) -> Option<std::os::fd::OwnedFd> {
        None
    }
    /// The size of its terminal now, where it says.
    fn size(&self) -> Option<Size> {
        None
    }
    /// It is asked to draw its whole screen again, as a terminal's resize asks it.
    fn draw_again(&self) {}
    /// What draws its terminal on a blank one, with what it keeps above the screen where
    /// `history` says; nothing where it has none.
    fn drawn(&self, _history: bool) -> Vec<u8> {
        Vec::new()
    }
    /// What a view of `kind` attaches to, as `role`, at most `rate` frames a second where it
    /// says, its frames read as `reads` says its link reads them (frames that name what they
    /// show, 1.14; the page's origin, 1.35); `None` when it has no view of that kind. A
    /// terminal's is its terminal view.
    fn view(
        &self,
        kind: ViewKind,
        role: Option<ViewRole>,
        rate: Option<u32>,
        reads: crate::browsers::Reads,
    ) -> Option<Arc<dyn Source>> {
        let _ = (role, rate, reads);
        (kind == ViewKind::Terminal).then(|| self.source())
    }
    /// **Its terminal view, drawn with at most `history` lines of history** (1.71, #4742), and
    /// where each attach of it counts the lines its terminal keeps above them. `None` where it
    /// pages none: a view of it then draws all of its history.
    fn paged_view(&self, history: u32) -> Option<(Arc<dyn Source>, Older)> {
        let _ = history;
        None
    }
    /// The size its views are drawn at, where it is not its terminal's: a browser's page, in
    /// CSS pixels.
    fn view_size(&self) -> Option<(u16, u16)> {
        None
    }
    /// The size a view of `kind` is drawn at: DevTools' own for theirs (#2028), and
    /// [`Running::view_size`] for every other.
    fn view_size_of(&self, kind: ViewKind) -> Option<(u16, u16)> {
        let _ = kind;
        self.view_size()
    }
    /// Ends it and everything it started, keeping its last screen; returns once it is gone.
    fn stop(&self);
    /// Notes what it has started outside its process group so far, to end with it however it
    /// ends (#5806). Nothing for a program that starts nothing so.
    fn note_strays(&self) {}
    /// Holds it still, its whole process group, or lets it go on (1.85, #6015). Nothing for a
    /// program that is not a terminal's.
    fn hold(&self, still: bool) {
        let _ = still;
    }
    /// Its process, while it runs.
    fn process(&self) -> Option<u32>;
    /// When its process started, as the kernel says it, where it says: what the host record
    /// tells it apart from a later process given the same number by (#2007).
    fn process_started(&self) -> Option<String> {
        self.process().and_then(purlis_same_user::Parents::started)
    }
    /// Whether it is ready to be typed at.
    fn readiness(&self) -> Readiness;
    /// Calls `tell` once, as it ends.
    fn when_it_ends(&self, tell: Box<dyn FnOnce(Exit) + Send>);
    /// Carries out a browser's act (#2013), the browser being of the project at `project`
    /// (#2020): refused for every program that is not a browser.
    fn act(
        &self,
        call_id: &str,
        act: purlis_session_protocol::browsing::Act,
        project: &Path,
    ) -> Result<purlis_session_protocol::browsing::Browsed, crate::browsers::NotActed> {
        let _ = (call_id, act, project);
        Err(crate::browsers::NotActed::Refused(
            "this program is not a browser, so it takes no browser's act".into(),
        ))
    }
    /// purlis performs `login` in it (#2016): refused for every program that is not a browser.
    fn log_in(
        &self,
        login: purlis_session_protocol::browsing::LogIn,
    ) -> Result<purlis_session_protocol::browsing::Browsed, crate::browsers::NotActed> {
        drop(login);
        Err(crate::browsers::NotActed::Refused(
            "this program is not a browser, so purlis logs nothing in to it".into(),
        ))
    }
    /// purlis puts a secret into one of its fields (#5115): refused for every program that is
    /// not a browser.
    fn fill_secret(
        &self,
        fill: purlis_session_protocol::browsing::FillSecret,
    ) -> Result<purlis_session_protocol::browsing::Browsed, crate::browsers::NotActed> {
        drop(fill);
        Err(crate::browsers::NotActed::Refused(
            "this program is not a browser, so purlis fills nothing into it".into(),
        ))
    }
    /// What a browser may reach from now on (#2018): nothing to do for any other program.
    fn reach_now(
        &self,
        reach: &purlis_session_protocol::browsing::BrowserReach,
    ) -> Result<(), String> {
        let _ = reach;
        Ok(())
    }
    /// The person takes it over (#2014): refused for every program that is not a browser.
    fn take_over(&self) -> Result<Driver, Refusal> {
        Err(not_a_browser())
    }
    /// The person hands it back (#2014).
    fn hand_back(&self) -> Result<Driver, Refusal> {
        Err(not_a_browser())
    }
    /// One event of the person's (#2014).
    fn input(&self, input: &Input) -> Result<(), Refusal> {
        let _ = input;
        Err(not_a_browser())
    }
    /// The person sets its pages' size (#2014).
    fn size_browser(&self, width: u16, height: u16) -> Result<(), Refusal> {
        let _ = (width, height);
        Err(not_a_browser())
    }
    /// Who drives it, where it is a browser (#2014).
    fn driver(&self) -> Option<Driver> {
        None
    }
    /// The person opens its DevTools (#2028): refused for every program that is not a browser.
    fn inspect(&self, width: u16, height: u16) -> Result<(), Refusal> {
        let _ = (width, height);
        Err(not_a_browser())
    }
    /// One event of the person's into its open DevTools (#2028).
    fn inspector_input(&self, input: &Input) -> Result<(), Refusal> {
        let _ = input;
        Err(not_a_browser())
    }
}

/// Who drives a browser now, as an answer.
fn driving(driver: Driver) -> Answer {
    Answer::Driving { driver }
}

/// Why a browser did not act, as the protocol refuses it.
fn not_acted(not: crate::browsers::NotActed) -> Refusal {
    match not {
        crate::browsers::NotActed::Ended => Refusal {
            code: session::BROWSER_ENDED.into(),
            why: crate::browsers::AN_ENDED_BROWSER.into(),
            data: None,
        },
        crate::browsers::NotActed::Refused(why) => Refusal {
            code: session::BROWSER_REFUSED.into(),
            why,
            data: None,
        },
        crate::browsers::NotActed::NoFormOnCleanLoad(why) => Refusal {
            code: session::NO_LOGIN_FORM_ON_CLEAN_LOAD.into(),
            why,
            data: None,
        },
        crate::browsers::NotActed::LoginNotRun(why) => Refusal {
            code: session::LOGIN_NOT_RUN.into(),
            why,
            data: None,
        },
    }
}

/// What a browser's command for a program that is no browser is refused with.
fn not_a_browser() -> Refusal {
    Refusal {
        code: session::MALFORMED.into(),
        why: "this program is not a browser".into(),
        data: None,
    }
}

/// Runs each start in a terminal of its own: a pseudo-terminal, and the engine that keeps its
/// screen, with the scrollback the window's panes keep.
pub struct Terminals;

impl Run for Terminals {
    fn run(&self, spec: Spec) -> Result<Arc<dyn Running>, String> {
        let engine = AlacrittyEngine::new(spec.size, SCROLLBACK as usize);
        let session = Session::spawn(spec, Box::new(engine)).map_err(|why| why.to_string())?;
        Ok(Arc::new(Terminal(Arc::new(session))))
    }

    #[cfg(target_os = "linux")]
    fn take_over(&self, left: ToTakeOver) -> Result<Arc<dyn Running>, String> {
        let size = purlis_terminal::session::size_of(&left.terminal)
            .map_err(|why| format!("its terminal could not be read: {why}"))?;
        let engine = AlacrittyEngine::new(size, SCROLLBACK as usize);
        let session = Session::take_over(
            left.terminal,
            left.program,
            Box::new(engine),
            &left.drawn,
            left.ends_strays,
        )
        .map_err(|why| why.to_string())?;
        Ok(Arc::new(Terminal(Arc::new(session))))
    }

    /// A terminal's program leads a session of its own, so its process group's id is its pid,
    /// and the group holds what it started that did not leave on purpose. The group is killed
    /// only while its leader is the very process that was started, by the kernel's word on when
    /// it started, in this boot of the machine: a number that has since gone to another process
    /// is left alone, and so is a leader the kernel cannot say anything of, and anything noted
    /// in another boot.
    fn end_what_was_left(&self, left: &Started) {
        let Some(process) = left.still_running() else {
            return;
        };
        let Ok(group) = i32::try_from(process) else {
            return;
        };
        // What it started outside its group (a shell of its own, as Claude Code starts one in
        // the background) is read while it still runs, and ends with it (#5749).
        let strays = if left.ends_strays {
            purlis_terminal::process::Strays::of(process)
        } else {
            purlis_terminal::process::Strays::default()
        };
        let group = nix::unistd::Pid::from_raw(group);
        // Hung up first, as an end hangs up on them, so a shell's own traps may run.
        strays.hang_up();
        let ended = nix::sys::signal::killpg(group, nix::sys::signal::Signal::SIGKILL).is_ok();
        if !strays.is_empty() {
            std::thread::sleep(STRAYS_GRACE);
            strays.kill();
        }
        if ended {
            crate::say(&format!(
                "chat {} of {} was still running after its session host ended, and is ended now",
                left.number,
                left.project_path.display()
            ));
        }
    }
}

/// How long what a left program started outside its group has to go on its hangup before it is
/// killed: an end's own grace.
const STRAYS_GRACE: std::time::Duration = std::time::Duration::from_millis(500);

struct Terminal(Arc<Session>);

impl Running for Terminal {
    fn write(&self, bytes: &[u8]) -> Result<(), String> {
        self.0.write(bytes).map_err(|why| why.to_string())
    }

    fn has_typed_it_all(&self, within: Duration) -> bool {
        self.0.has_typed_it_all(within)
    }

    fn resize(&self, size: Size) -> Result<(), String> {
        self.0.resize(size).map_err(|why| why.to_string())
    }

    fn source(&self) -> Arc<dyn Source> {
        Arc::new(TerminalSource(Arc::clone(&self.0), None))
    }

    #[cfg(target_os = "linux")]
    fn to_keep(&self) -> Option<std::os::fd::OwnedFd> {
        self.0.terminal_to_keep().ok()
    }

    #[cfg(target_os = "linux")]
    fn size(&self) -> Option<Size> {
        purlis_terminal::session::size_of(self.0.terminal_to_keep().ok()?).ok()
    }

    #[cfg(target_os = "linux")]
    fn draw_again(&self) {
        let session = Arc::clone(&self.0);
        let asked = std::thread::Builder::new()
            .name("purlisd-draws-again".into())
            .spawn(move || session.draw_again());
        if let Err(why) = asked {
            crate::say(&format!("a program was not asked to draw again: {why}"));
        }
    }

    fn drawn(&self, history: bool) -> Vec<u8> {
        self.0.drawn((!history).then_some(0))
    }

    fn paged_view(&self, history: u32) -> Option<(Arc<dyn Source>, Older)> {
        let most = usize::try_from(history).unwrap_or(usize::MAX);
        let older = Older::default();
        Some((
            Arc::new(TerminalSource(
                Arc::clone(&self.0),
                Some((most, older.clone())),
            )),
            older,
        ))
    }

    fn stop(&self) {
        self.0.stopper().stop();
    }

    fn note_strays(&self) {
        self.0.program().note_strays();
    }

    fn hold(&self, still: bool) {
        self.0.program().hold(still);
    }

    fn process(&self) -> Option<u32> {
        self.0.process_id()
    }

    fn readiness(&self) -> Readiness {
        Readiness {
            edits_lines: self.0.edits_lines(),
            quiet_for_ms: u64::try_from(self.0.quiet_for().as_millis()).unwrap_or(u64::MAX),
        }
    }

    fn when_it_ends(&self, tell: Box<dyn FnOnce(Exit) + Send>) {
        self.0.when_it_ends(Box::new(move |exit| {
            tell(match exit {
                purlis_terminal::session::Exit::Code(code) => Exit::Code(code),
                purlis_terminal::session::Exit::Signal(signal) => Exit::Signal(signal),
            });
        }));
    }
}

/// How a view is asked to show its program: as `role`, at most `rate` frames a second, and
/// with at most `history` lines of a terminal's history (1.71, #4742).
struct Shown {
    role: Option<ViewRole>,
    rate: Option<u32>,
    history: Option<u32>,
}

/// **How many lines of history a paged view's latest snapshot left out above those it drew**
/// (#4742): counted by each attach under the lock its snapshot is taken in, so output that
/// arrives between the view being asked for and its snapshot cannot put the count off.
#[derive(Clone, Default)]
pub struct Older(Arc<AtomicU32>);

impl Older {
    /// The snapshot just taken left out `lines`.
    pub fn counted(&self, lines: usize) {
        self.0
            .store(u32::try_from(lines).unwrap_or(u32::MAX), Ordering::Relaxed);
    }

    fn lines(&self) -> u32 {
        self.0.load(Ordering::Relaxed)
    }
}

/// A terminal as a view shows it: its screen as it is now, then what its program writes after,
/// followed without a thread ([`Session::follow`]): with at most the lines of history it names,
/// each time it is attached (#4742), counting those left out, or all of them.
struct TerminalSource(Arc<Session>, Option<(usize, Older)>);

impl Source for TerminalSource {
    fn attach(&self) -> Attachment {
        let following = match &self.1 {
            Some((history, older)) => {
                let following = self.0.follow_within(*history);
                older.counted(following.older);
                following
            }
            None => self.0.follow(),
        };
        Attachment {
            snapshot: Bytes::from(following.snapshot),
            live: following.live.map(Bytes::from).boxed(),
        }
    }
}

/// The most windows that came back a host keeps as holding its chats, beside the first.
const MOST_WINDOWS_KEPT: usize = 16;

/// The most notices a subscriber's queue holds before it is let go of.
const MOST_NOTICES_QUEUED: usize = 1024;

/// **How long a start waits for a runner whose link is down, for every kind of pool** (#7187):
/// the way a cluster pool's start waits for its runner. It is the window's own 30 seconds
/// before "Reconnecting…" says why (#7135), so a start that gives up says it as that notice
/// does. A key changed or a runner gone is never waited out.
pub const LINK_DOWN_WAIT: std::time::Duration = std::time::Duration::from_secs(30);

/// **The longest a start on a relayed runner takes** (#7187): three minutes, after which it
/// fails naming the step it was stuck on, so nothing on the remote path hangs for ever.
pub const START_WITHIN: std::time::Duration = std::time::Duration::from_secs(180);

/// The hosted programs and the projects they are in: what answers the session protocol on
/// every link. A clone is the same host.
#[derive(Clone)]
pub struct Hosting {
    inner: Arc<Inner>,
}

struct Inner {
    compose: Box<dyn Compose>,
    confine: Box<dyn Confine>,
    run: Box<dyn Run>,
    save: std::sync::OnceLock<Box<dyn Save>>,
    /// What answers a held project's chats' quick questions here (#10617): nothing until the
    /// binary gives one ([`Hosting::deciding_with`]).
    decide: OnceLock<Box<dyn crate::Decide>>,
    /// Which projects this host is the home of (#10618): none until the binary says
    /// ([`Hosting::being_home_with`]).
    homes: OnceLock<Arc<dyn crate::Homes>>,
    /// One project is opened at its home, or left, at a time: what is held here is what is kept.
    homes_turn: tokio::sync::Mutex<()>,
    /// How long a window waits for a home's starts, where not [`at_home::ITS_STARTS_WITHIN`].
    home_starts_within: OnceLock<std::time::Duration>,
    hear: Box<dyn Hear>,
    /// What starts a browser (#2012).
    browsers: Box<dyn Browsers>,
    /// What writes the event log and keeps a program's end (#2003): nothing until the binary
    /// gives one ([`Hosting::recording_with`]).
    record: OnceLock<Box<dyn Record>>,
    /// What has its programs kept past it (#10269): nothing until the binary gives one.
    #[cfg(target_os = "linux")]
    keeping: OnceLock<taking_over::Keeping>,
    /// Where each program is written down as it starts and as it ends, so the next host
    /// settles what this one leaves running if it is killed outright (#2007): in the host's own
    /// folder, for a host kept there; none for a host kept in memory only (a test's).
    host_record: Option<HostRecord>,
    /// The chats of the projects it keeps for its desktop, ended ones too (#10748), kept beside
    /// its host record.
    known_chats: Option<crate::clearing::KnownChats>,
    /// The chats starting now, and the folders whose build outputs are being moved away.
    holds: Arc<crate::clearing::Holds>,
    /// The programs closed and not gone yet (#10328).
    leaving: Arc<crate::clearing::Leaving>,
    /// What clears its chats' build outputs (#10748): the binary's, or nothing.
    clears: OnceLock<Arc<dyn crate::Clears>>,
    /// The clearing that runs for a send of code or a start (#10752).
    making: Arc<crate::makingroom::Making>,
    /// The sends that wait for it, for a `code_drop` to end.
    waiting_for_room: crate::makingroom::Waiting,
    /// How long one waits for room: a test's, else [`crate::MAKING_ROOM_WITHIN`].
    making_room_within: OnceLock<std::time::Duration>,
    state: Mutex<State>,
    /// Held while a saver is started, so two windows asking at once start one.
    starting_a_saver: Mutex<()>,
    /// Held while a confinement's ports are withdrawn as its last link ends, or given back as its
    /// window takes it back (#2625): each acts only on the ports still [`Confinement::unheld`],
    /// so whichever runs first, a port is carried after a take-back.
    porting: Mutex<()>,
    switch: Switch,
    /// The answers it took to the asks it holds, by the id each client made (#9756): in the
    /// host's own folder, or in memory only (a test's).
    answers: Arc<crate::asks::answers::Answers>,
    /// The time its asks and their answers are told and judged by, which never steps back. Its
    /// hold takes no other.
    asks_clock: Mutex<crate::asks::Clock>,
    /// The phones paired with this machine (#9758): the binary's, or nothing, for a host that
    /// pairs none, such as a runner's.
    phones: OnceLock<Arc<crate::phones::Phones>>,
    /// The route they come in on (#9759), with the phones.
    route: OnceLock<Arc<crate::phones::route::Route>>,
    /// What reads a stop written elsewhere (#2190): the binary's, or nothing.
    elsewhere: OnceLock<Box<dyn StopsElsewhere>>,
    /// The stop written elsewhere the last look found: the host acts on each stop as it is
    /// written, so files the window has yet to clear after its re-arm stop nothing again, and
    /// a stop written after that, while the files still say stopped, is heard.
    seen_elsewhere: Mutex<Option<String>>,
    /// By a project's folder, what is held while it is written which of its chats run at their home, or
    /// run no more: taken before the state's own lock, never after it. One for each folder, so a disk
    /// that hangs holds up no other project.
    keeping_what_runs: Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>,
    /// How often every agent was stopped here: what was to start as one was is not started after it.
    stops_thrown: AtomicU64,
    /// What links a window's link to a runner this machine keeps, by the runner's name (#2679):
    /// the binary's, or nothing, and every `relay_to` is refused.
    relays: OnceLock<crate::routing::RelaysTo>,
    /// The window each link this host relays is named, across every relay its links make
    /// (#2744): one link holds a name at a time.
    claimed: crate::relay::Claimed,
    /// The window's notes of what this host's relays send on (#3380), shared as `claimed` is.
    relayed_notes: crate::relay::KeptNotes,
    /// What moves code in a project this host keeps (#2046): the binary's, or nothing, and every
    /// transfer is refused.
    code: OnceLock<Arc<dyn crate::code::Code>>,
    /// The order of each repository a send holds now (#9352).
    orders: crate::code::Orders,
    /// The forge fetches running now, by their send (#9362): what a `code_drop` ends.
    fetches: crate::code::Fetches,
    partials: OnceLock<Arc<crate::code::Partials>>,
    /// Where this host keeps its own projects (#2046): a runner's `<data>/projects`, each in a
    /// folder named by its id. None, and a hold that names no place is refused.
    projects: OnceLock<PathBuf>,
    /// The most bytes one bundle may be here: [`purlis_session_protocol::code::MOST_BUNDLE_BYTES`]
    /// unless a test holds it lower.
    most_bundle: OnceLock<u64>,
    /// How many bytes are free where a send of code is kept (#9345): the file system's own
    /// count unless a test says.
    free_space: OnceLock<crate::code::FreeSpace>,
    /// Which runner it relays to drains (#2865): the binary's, or nothing.
    drains: OnceLock<crate::routing::DrainsTo>,
    /// What asks for a suspended runner it relays to to run again, as a chat starts there (#3980).
    runs_again: OnceLock<crate::routing::RunsAgain>,
    /// How long a start waits for a runner whose link is down (#7187): [`LINK_DOWN_WAIT`]
    /// unless a test holds it shorter.
    link_down_wait: OnceLock<std::time::Duration>,
    /// The longest a start on a relayed runner takes (#7187): [`START_WITHIN`] unless a test
    /// holds it shorter.
    start_within: OnceLock<std::time::Duration>,
    /// How long a phone's start is waited for (#9914): `of_phone_starts::STARTED_WITHIN` unless a
    /// test holds it shorter.
    phone_start_within: OnceLock<std::time::Duration>,
    /// Until when a start waits for each runner asked to run again (#4403), by `<pool>/<runner>`:
    /// a wake is one word on its Claim, and every link's start waits for that one wake.
    waking: Mutex<HashMap<String, std::time::Instant>>,
    /// The runners this machine keeps, which the kill switch reaches (#2051).
    runners: Arc<crate::reach::Runners>,
    /// The desktop's links to this host, which a runner's suspends itself without (#2051).
    unattended: crate::unattended::Links,
    /// Set once the window has quit (#2006): whoever serves this host stops.
    quit: tokio::sync::watch::Sender<bool>,
    /// The build this host is, as its binary says (#10478, [`Hosting::built_as`]).
    build: OnceLock<Build>,
    /// Whether it makes way for a window of another build ([`Hosting::making_way`]).
    makes_way: OnceLock<()>,
    /// The build the last window to link said, where it said one: none before the first.
    met: Mutex<Option<Option<Build>>>,
    /// Told whenever a window links or goes, or a project is held or let go of: what the host's
    /// life with a window that may come back waits on (`crate::lifetime`).
    changed: tokio::sync::Notify,
}

#[derive(Default)]
struct State {
    /// How many times a project came to be held here, or a link came to hold one.
    holds_made: u64,
    /// Each project held, at each place it is held: one project is at another path in every
    /// clone, and a window may hold two clones of it at once, each on a link of its own (#2178).
    projects: HashMap<HeldAt, Held>,
    programs: HashMap<String, Hosted>,
    /// Each chat the last host left that was not taken back (#10514), by its id, until its window
    /// closes it: what a close here has to go by, since no program of this host is it. In memory
    /// alone, so a host started again after this one knows of none.
    not_taken_back: HashMap<String, NotTakenBack>,
    /// Set as [`Hosting::end_all`] takes every program (#6700): from then on no program
    /// starts, so none is listed after the host has ended them all, nor written to its record
    /// after it is emptied.
    ending_all: bool,
    /// Each end [`Hosting::end_all`] took a program for and has not seen kept, from every call
    /// of it (#6700): a window's quit ends every program, and the host ends them again as it
    /// stops serving, or at a `SIGTERM` while the quit still waits. A later call finds no
    /// program left, so it counts these, and empties the host record only once none is left.
    ends_unkept: Vec<Arc<AtomicBool>>,
    /// The processes of programs closed or ended by the host, kept for the admission check for
    /// as long as the host runs: a process a program started may outlive it in its session, in
    /// a group of its own the close did not reach, and is still inside that chat. Keeping a
    /// number past its session errs towards refusing a peer, never towards admitting one.
    closed: Vec<u32>,
    /// Why each project this host is the home of could not be held as it was last opened, by where
    /// it is (#10618).
    not_at_home: HashMap<HeldAt, String>,
    /// Each held place's highest number dealt: it only rises, so a number names one chat of
    /// that clone, as the clone's own record keeps them.
    dealt: HashMap<HeldAt, u32>,
    /// The number of each chat being started, until it is listed or has failed (#10618).
    numbers_starting: HashMap<(HeldAt, u32), at_home::Starting>,
    /// What each start this host was sent came to, by its run (#10845).
    starts_seen: of_starts::StartsSeen,
    /// The profile and harness of each start under way (#4142).
    starting: Vec<(Option<String>, Option<String>)>,
    /// Each profile being forgotten now, and the harness whose own folders that deletes (#4142).
    forgetting: Vec<(String, Option<String>)>,
    /// Who is told what the host pushes ([`Subscriber`]).
    subscribers: Vec<Subscriber>,
    /// The chats' confinements (#1999), by the id the window gave each.
    confinements: HashMap<String, Confinement>,
    /// The window each link between hosts is for, by the link's number, as the relaying host
    /// named it ([`Command::TakeBack`], #2511). A link's name ends with it.
    relayed_for: HashMap<u64, String>,
    /// What opens streams on each of those links, while it lasts: what a runner chat's forge
    /// stream goes back to its window on, whichever link the window has by then (#9702). Held
    /// weakly: an opener keeps its link's transport open, which is for what serves the link.
    #[cfg(unix)]
    openers: HashMap<u64, purlis_session_protocol::link::WeakOpener>,
    /// Each question to the window waiting for its answer, by its number.
    questions: HashMap<u64, std::sync::mpsc::Sender<Option<Vec<String>>>>,
    /// The grades terminals asked of a window that it has not answered yet, and the grades it
    /// runs for one, by the question (SK-61, #3241).
    grades: crate::grading::GradeAsks,
    /// The last question's number.
    asked: u64,
    /// The asks the windows gave this host to hold, and who follows them (#9756).
    asks: crate::asks::Book,
    /// The messages from phones handed to a window and not yet said of (#9764).
    deliveries: of_phones::Deliveries,
    /// The phones' reads handed to a window and not yet answered, and what each window says a
    /// phone's screens show of its projects (#9913).
    phone_reads: of_phone_reads::Reads,
    /// The chats phones start, handed to a window (#9914).
    phone_starts: of_phone_starts::Starts,
    /// The screens phones watch (#9918) and the conversations they follow (#10351).
    phone_feeds: of_phone_feeds::PhoneFeeds,
    /// The window that started this host, if one did.
    window: Option<Window>,
    /// Each project being saved, at the place it is held: one saver each (#2002, #2178).
    saving: HashMap<HeldAt, Box<dyn Saving>>,
    /// The window's links now (#2006): each `local-ui` link that subscribed or held a project.
    windows: HashSet<u64>,
    /// A window has linked, or the one that started this host has gone: from then on, a host
    /// with no window and nothing a window could come back for stops.
    had_a_window: bool,
    /// Since when no window has been linked, once one had.
    windowless_since: Option<Instant>,
    /// Each project kept or saved with no link holding it, and since when (#2006, #2262).
    unheld_since: HashMap<HeldAt, Instant>,
    /// Each process a window linked from to the host the window started, but the one that
    /// started it: a window that came back holds the chats too (#2006).
    came_back: Vec<u32>,
    /// How many browsers are starting now (#2611): each holds a place in the device's budget
    /// from its count to its start, so two starts never both take the last one.
    browsers_starting: usize,
    /// The engine downloads of the browsers starting now, by program (#2207): what
    /// `cancel_engine_download` cancels.
    downloads: HashMap<String, crate::browsers::Download>,
}

/// One subscriber, and whether its link may hear what a chat's sandbox does
/// ([`Power::Confine`]) and how saving a project it holds goes ([`Power::Save`]).
struct Subscriber {
    /// The link it came on ([`link_of`]).
    link: u64,
    told: mpsc::Sender<Pushed>,
    confines: bool,
    saves: bool,
    /// Whether its link may run a grade a terminal asks for: the window, of 1.63 or later.
    runs_grades: bool,
    /// Whether its link knows a browser engine's download (1.37, #2207) and may start a
    /// browser ([`Power::Browser`]): only such a link is pushed one.
    downloads: bool,
    /// Whether its link asks a project's home what it holds, and is told that it moved (1.136,
    /// #2226): a window's.
    home_moved: bool,
    /// Whether its link is told that the paired phones changed (1.116, #9758).
    phones: bool,
    /// Whether its link delivers a message from a phone (1.117, #9764): a window's.
    delivers: bool,
    /// Whether its link masks and answers a phone's read (1.119, #9913): a window's.
    reads: bool,
    /// Whether its link answers a phone's read of a conversation (1.123, #10104): a window's.
    converses: bool,
    /// Whether its link shows a phone a chat's screen, and reads its history (1.124, #9918): a
    /// window's.
    screens: bool,
    /// Whether its link sends a phone the conversation it follows (1.127, #10351): a window's.
    follows: bool,
    /// Whether its link is told whether the person is at a phone (1.120, #9757): a window's.
    at_a_phone: bool,
    /// Whether its link keeps a phone's mark of an ask (1.120, #9757): a window's.
    marks: bool,
    /// Whether its link starts a chat a phone asks for (1.126, #9914): a window's.
    starts: bool,
}

/// A chat's confinement the host holds (#1999), whose it is, and who may act on it (#2444).
struct Confinement {
    project: String,
    /// Where its project is on this machine, as the host held it when it was started: what a
    /// port given back is checked against this machine's policy for (#2738).
    path: std::path::PathBuf,
    owner: Owner,
    /// The links the host named it to ([`may_act_on`]): the link that made it, from the first;
    /// none, for one the host made for a chat it composed; each window that took its chat
    /// back; and, for a chat of a relayed window, each link that named that window (#2511). A
    /// link's names end with it.
    named_to: HashSet<u64>,
    confining: Arc<dyn Confining>,
    /// The plan it was started from, as the window sent it (#2006).
    plan: session::ConfinePlan,
    /// What else it was started from, for the next host to start it again (#10269): read on
    /// Linux alone, where a host's programs may outlive it.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    asks: bool,
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    lifted: Vec<String>,
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    planned: Planned,
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    alone: Vec<u16>,
    /// The relayed window that made it or started its chat, by its relaying host's name for
    /// it (#2511): what takes it back after a re-link. None for any other: the host's own
    /// window's, or one made or composed for a link that named no window.
    window: Option<String>,
    /// The ports of the machine its plan gave that the host withdrew because no link was left
    /// to withdraw one (#2407), and gives back as its window takes it back (#2625). Never one a
    /// window withdrew, which stays withdrawn.
    unheld: Vec<u16>,
}

/// Whose a confinement is: the link that made it, until a start names it, then that program's.
/// One a relayed window's link made is that window's on each of its links while nothing runs in
/// it, and passes to another of them as the link that made it ends (#2624).
#[derive(Debug, Clone, PartialEq, Eq)]
enum Owner {
    Link(u64),
    Program(String),
}

/// **Whether `link` may act on confinement `held`, and hear what its proxy does** (#2444): it
/// was named to the link, and it is the link's own while nothing runs in it, or the link holds
/// the project of the program that runs in it at the place that program runs. Every other
/// confinement is one the host does not hold, to that link.
fn may_act_on(state: &State, held: &Confinement, link: u64) -> bool {
    held.named_to.contains(&link)
        && match &held.owner {
            Owner::Link(made_by) => of_one_window(state, *made_by, link),
            Owner::Program(program) => state.programs.get(program).is_some_and(|hosted| {
                held_by(state, &held.project, link).is_some_and(|at| *at == hosted.at)
            }),
        }
}

/// **Whether `subscriber` hears what confinement `held`'s proxy does** (#2444): its link may
/// confine, and may act on that confinement ([`may_act_on`]). What `sandbox` is pushed to, and
/// who a proxy holds a connection for an ask while.
fn hears_its_proxy(state: &State, held: &Confinement, subscriber: &Subscriber) -> bool {
    subscriber.confines && may_act_on(state, held, subscriber.link)
}

/// **The relayed window `peer`'s link is for** (#2511): the name its relaying host gave it, on a
/// link between hosts that named one. A confinement made or composed for that link is that
/// window's, to take back after a re-link; one made or composed for any other link is no
/// relayed window's.
fn relayed_for(state: &State, peer: &Peer) -> Option<String> {
    if peer.scope() != Scope::RemoteLink {
        return None;
    }
    state.relayed_for.get(&link_of(peer)).cloned()
}

/// Who `peer` opens a program for: this host's window, or the window a link between hosts
/// named (#2050).
fn opened_by(state: &State, peer: &Peer) -> OpenedBy {
    if peer.scope() == Scope::RemoteLink {
        OpenedBy::Relayed(relayed_for(state, peer))
    } else {
        OpenedBy::ThisHost
    }
}

/// The browser `command` acts on, drives, watches or logs in, where it is such a command.
fn browser_acted_on(command: &Command) -> Option<&str> {
    match command {
        Command::Browse { program, .. }
        | Command::LogIn { program, .. }
        | Command::FillSecret { program, .. }
        | Command::TakeOver { program }
        | Command::HandBack { program }
        | Command::BrowserInput { program, .. }
        | Command::SizeBrowser { program, .. }
        | Command::Inspect { program, .. }
        | Command::InspectorInput { program, .. }
        | Command::CancelEngineDownload { program } => Some(program),
        Command::AttachView {
            program,
            kind: ViewKind::Browser | ViewKind::Inspector,
            ..
        } => Some(program),
        _ => None,
    }
}

/// **Each link between hosts that named `window`** (#2511): a link a renewal replaces and the
/// one that replaces it, while both last. None for no window.
fn links_of_window(state: &State, window: Option<&str>) -> Vec<u64> {
    let Some(window) = window else {
        return Vec::new();
    };
    state
        .relayed_for
        .iter()
        .filter(|(_, named)| named.as_str() == window)
        .map(|(link, _)| *link)
        .collect()
}

/// **Whether links `one` and `other` are the same, or links between hosts that named one
/// window** (#2624): a renewal's two links, while both last.
fn of_one_window(state: &State, one: u64, other: u64) -> bool {
    one == other
        || state
            .relayed_for
            .get(&one)
            .is_some_and(|window| state.relayed_for.get(&other) == Some(window))
}

/// **Each confinement `link` made that nothing runs in yet passes to another link of its
/// window** (#2624), as `link` ends: a renewal's new link starts its chat in it. One whose
/// window has no other link, or that names no window, stays `link`'s, to end with it.
fn hand_on(state: &mut State, link: u64) {
    let mut handed: Vec<(String, u64)> = Vec::new();
    for (id, held) in &state.confinements {
        if held.owner != Owner::Link(link) {
            continue;
        }
        let other = links_of_window(state, held.window.as_deref())
            .into_iter()
            .find(|other| *other != link);
        if let Some(other) = other {
            handed.push((id.clone(), other));
        }
    }
    for (id, other) in handed {
        if let Some(held) = state.confinements.get_mut(&id) {
            held.owner = Owner::Link(other);
            held.named_to.insert(other);
        }
    }
}

/// A chat the last host left that this one did not take back ([`State::not_taken_back`]).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
struct NotTakenBack {
    at: HeldAt,
    number: u32,
    run: Option<String>,
    /// Where it worked.
    folder: PathBuf,
}

/// A place: a project, by its stable id, at the folder it is held at on this machine, by the
/// folder's canonical path, so one folder is one place however its path is spelled. What the
/// host holds, deals numbers in, hears hooks from and saves. The id is the project's on the
/// wire; which of its clones a command means is the one its link holds (#2178).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct HeldAt {
    project: String,
    path: PathBuf,
}

/// Tells `pushed` to `link` alone, on each subscription it has, a stale one among them: whether
/// one had room.
fn tell_link(state: &mut State, link: u64, pushed: Pushed) -> bool {
    let mut told = false;
    for one in state.subscribers.iter().filter(|one| one.link == link) {
        told |= one.told.try_send(pushed.clone()).is_ok();
    }
    told
}

/// Tells a link, for the book of asks ([`crate::asks::Book`]): whether it had room.
fn telling(subscribers: &[Subscriber]) -> impl FnMut(u64, Pushed) -> bool + '_ {
    |link, pushed| {
        subscribers
            .iter()
            .filter(|one| one.link == link)
            .fold(false, |told, one| {
                told | one.told.try_send(pushed.clone()).is_ok()
            })
    }
}

/// The place `link` holds `project` at, if it holds it.
fn held_by<'a>(state: &'a State, project: &str, link: u64) -> Option<&'a HeldAt> {
    state
        .projects
        .iter()
        .find(|(at, held)| at.project == project && held.links.contains_key(&link))
        .map(|(at, _)| at)
}

/// The places `project` is held at, by a link or by this host as its home (#10618): not one kept
/// only for the programs in it the window has not closed (#2194).
fn held_places<'a>(state: &'a State, project: &'a str) -> impl Iterator<Item = &'a HeldAt> {
    state
        .projects
        .iter()
        .filter(move |(at, held)| at.project == project && held.is_held())
        .map(|(at, _)| at)
}

/// Where `project` is for a command from `link`: the place the link holds it at, or, for a link
/// that holds it nowhere, the one place it is held at, by a link or by this host as its home. A
/// project held at two places, neither the link's, is not guessed at; nothing starts, is dealt or
/// is confined in a place nothing holds.
fn held_at(state: &State, project: &str, link: u64) -> Result<HeldAt, Refusal> {
    if let Some(at) = held_by(state, project, link) {
        return Ok(at.clone());
    }
    let mut places = held_places(state, project);
    match (places.next(), places.next()) {
        (None, _) => Err(no_such_project(project)),
        (Some(at), None) => Ok(at.clone()),
        (Some(_), Some(_)) => Err(Refusal {
            code: session::NO_SUCH_PROJECT.into(),
            why: format!(
                "project {project} is held at more than one place on this host, and this link \
                 holds it at none of them"
            ),
            data: None,
        }),
    }
}

/// Where `project` is saved for a command from `link`: as [`held_at`] says while any place
/// holds it, or, once nobody holds it any more (a window that ended leaves it saved), the one
/// place it is still saved, if there is one.
fn saved_at(state: &State, project: &str, link: u64) -> Result<Option<HeldAt>, Refusal> {
    if held_places(state, project).next().is_some() {
        return held_at(state, project, link).map(Some);
    }
    let mut saved = state.saving.keys().filter(|at| at.project == project);
    Ok(match (saved.next(), saved.next()) {
        (Some(at), None) => Some(at.clone()),
        _ => None,
    })
}

struct Held {
    /// How many holds each link has on it, by the link.
    links: HashMap<u64, usize>,
    /// Which of the host's holds the last one of it was ([`State::holds_made`]): the link that came last,
    /// or this hold of the project itself, so one left and opened again is another.
    links_came: u64,
    /// Whether this host is its home (#10618), which holds it with no link.
    home: bool,
    /// Its hook channel, where the host hears hooks and it could be opened.
    channel: Option<Arc<dyn Channel>>,
}

/// A link, as the host tells its holds and confinements apart: its number, the same for every
/// command of the link and never another link's, live or ended ([`Peer::link`]).
fn link_of(peer: &Peer) -> u64 {
    peer.link()
}

/// Where a line is typed only at an empty prompt ([`Hosting::type_if_empty`]).
struct OnlyIfEmpty {
    /// The place its chat is to be in: the one the asking link holds.
    at: HeldAt,
    /// Whether the window knows of nothing there, having followed the chat from its start.
    known_empty: bool,
}

/// Whether a program still takes what is typed into it.
#[derive(Default)]
struct Typing {
    /// It takes nothing more from this host, which hands it to the next one (#10601).
    closed: bool,
}

struct Hosted {
    kind: ProgramKind,
    /// The project it is in, at the place it was started there.
    at: HeldAt,
    number: u32,
    run: Option<String>,
    /// The conversation its start named to go on with.
    resumes: Option<String>,
    running: Arc<dyn Running>,
    /// Held while bytes are typed into it, so its channel is told of them in the order its program
    /// reads them, whichever link each came over (#10601).
    typing: Arc<Mutex<Typing>>,
    size: Size,
    /// Its process as it started, kept for the admission check after it ends.
    process: Option<u32>,
    /// Whether the last host started it, and this one took it back.
    taken_back: bool,
    /// Where it started, where its start said: what its project's saver asks.
    cwd: Option<PathBuf>,
    /// Since when this host holds it.
    since: Instant,
    /// Whether its id is its chat's own, as its start named it (ADR 0066), not one minted here:
    /// only such an id can be matched to a claim (`open_chats_of`, H1.1).
    named: bool,
    ended: bool,
    /// How it ended, once it has: what a window that comes back is told (#2006).
    exit: Option<Exit>,
    /// The host's own act that is ending it, where one is ([`Stopped`]).
    stopping: Arc<Mutex<Option<Stopped>>>,
    /// Set once what its end leaves is kept, and its host record says it ended (#6700): what
    /// [`Hosting::end_all`] waits for before it empties that record. None for a browser, whose
    /// end keeps nothing and which the host record never names.
    end_kept: Option<Arc<AtomicBool>>,
    /// How its run is sandboxed, as this host applied it (#2636).
    sandbox: session::RunSandbox,
    /// The window's note of it (1.39, #2025): its own words, kept for it and never read here.
    note: Option<session::ProgramNote>,
    /// The identity of each login purlis performed in it, or of the kept login it opened from
    /// (1.39, #2025): the host's own record, which no note of the window's unsays.
    logins: Arc<Mutex<Vec<String>>>,
    /// Who opened it (#2050, #4271): this host's own window, or a link between hosts for the
    /// window it named. Such a link acts only on a browser opened for that window, and is
    /// answered only that window's programs.
    opened_by: OpenedBy,
    /// The profile it runs on, as its start named it: what a profile's forgetting on a runner
    /// waits for (#4047).
    profile: Option<String>,
    /// The harness its start named, none for the project's default: whose own folders a chat
    /// with no profile uses (#4142).
    harness: Option<String>,
    /// Whether it ends with its window (1.42, #3274): once no window is linked to this host and
    /// the last went without a quit, it is ended at once rather than kept for the grace period.
    /// Taken from this machine's window alone.
    ends_with_its_window: bool,
    /// Its prompt key (1.60, #3369): its window's launch's, or the one minted here for a start
    /// composed here. Kept in memory alone, for the window that takes it back, and written to
    /// no record.
    prompt_key: Option<session::PromptKey>,
    /// The skills it was armed with, by name and level, where this host composed it (1.77,
    /// #4218): kept in memory alone, for its start's answer and a window that takes it back.
    armed_skills: Option<Vec<session::ArmedSkill>>,
    /// The skills its persona names that it started without here, where this host composed it
    /// and some are missing (1.83, #6078): kept in memory alone, for its start's answer and a
    /// window that takes it back, as [`Self::armed_skills`] are.
    skills_not_there: Option<session::SkillsNotThere>,
    /// What of every pool's programs and files its sandbox held as it started, as its window's
    /// launch said (1.89): kept in memory alone, for a window that takes it back, as
    /// [`Self::prompt_key`] is.
    pools_held: Option<Vec<String>>,
    /// **The policy it started under, as its window's launch's `PURLIS_POLICY` spelled it** (1.105,
    /// #7729, R11): kept for a window that takes it back after it restarted, and on its host
    /// record line. Never from anything the chat sent; none for a start this host composed.
    start_policy: Option<String>,
    /// What only its start knew of it that the next host needs (#10269): none for a browser,
    /// which ends with its host.
    #[cfg(target_os = "linux")]
    begun: Option<taking_over::Begun>,
}

/// A program whose end is to be settled ([`Hosting::settle_its_end`]).
struct Ending {
    program: String,
    run: Option<String>,
    at: HeldAt,
    number: u32,
    process: Option<u32>,
    a_probe: bool,
    channel: Option<Arc<dyn Channel>>,
    stopping: Arc<Mutex<Option<Stopped>>>,
    end_kept: Arc<AtomicBool>,
}

/// **Who opened a hosted program** (#2050): a link of this host's own (its window), or a link
/// between hosts, for the window it named (none where it named none).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
enum OpenedBy {
    ThisHost,
    Relayed(Option<String>),
}

/// Whether chat `asker` may start a chat, by what its project's channel knows of it
/// ([`Channel::starts_nothing`]), asked off the runtime as it may wait.
async fn may_start(channel: Option<Arc<dyn Channel>>, asker: u32) -> Result<(), Refusal> {
    unless_refused(move || match channel {
        Some(channel) => channel.starts_nothing(asker),
        None => Some(crate::NOT_KNOWN_TO_START.to_owned()),
    })
    .await
}

/// Whether `program`, chat `number`, which this host started for chat `asker`, goes on, by what the
/// project's channel knows of that one now ([`Channel::started_for`]).
async fn started_for(
    channel: Option<Arc<dyn Channel>>,
    asker: u32,
    number: u32,
    program: String,
) -> Result<(), Refusal> {
    unless_refused(move || match channel {
        Some(channel) => channel.started_for(asker, number, &program),
        None => Some(crate::NOT_KNOWN_TO_START.to_owned()),
    })
    .await
}

/// Nothing, or the refusal of a start in the words `refuses` answers, asked off the runtime. One that
/// could not be asked refuses.
async fn unless_refused(
    refuses: impl FnOnce() -> Option<String> + Send + 'static,
) -> Result<(), Refusal> {
    match tokio::task::spawn_blocking(refuses).await {
        Ok(None) => Ok(()),
        Ok(Some(why)) => Err(not_started(why)),
        Err(why) => Err(not_started(why.to_string())),
    }
}

/// Says the host's act `by` is ending a program, keeping the highest where another is already.
fn stopping_by(stopping: &Mutex<Option<Stopped>>, by: Stopped) {
    let mut stopping = stopping
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    *stopping = (*stopping).max(Some(by));
}

/// Whether a program on `profile` and `harness` uses the profile `name`, or, on no profile, the
/// harness `own_folders`'s own folders. One that named no harness may be on any.
fn uses_it(
    profile: Option<&str>,
    harness: Option<&str>,
    name: &str,
    own_folders: Option<&str>,
) -> bool {
    match profile.filter(|profile| !profile.is_empty()) {
        Some(profile) => profile == name,
        None => own_folders.is_some_and(|own| harness.is_none_or(|one| one == own)),
    }
}

/// **Whether a program of `kind` is a Probe** (#8288, PR 2): a forge check that lives for seconds,
/// whose start the desktop waits on. It is no chat: no listing of a project's chats, no count of
/// who is working in it, and no use of a profile that keeps it from being forgotten.
fn is_a_probe(kind: ProgramKind) -> bool {
    kind == ProgramKind::Probe
}

/// A profile held for forgetting ([`Hosting::hold_to_forget`]), until it drops.
pub struct HeldToForget {
    hosting: Hosting,
    held: (String, Option<String>),
}

impl Drop for HeldToForget {
    fn drop(&mut self) {
        let mut state = self.hosting.state();
        if let Some(at) = state.forgetting.iter().position(|one| *one == self.held) {
            state.forgetting.remove(at);
        }
    }
}

/// A start under way ([`Hosting::hold_to_forget`] counts it), until it drops.
struct Starting {
    hosting: Hosting,
    start: (Option<String>, Option<String>),
}

impl Drop for Starting {
    fn drop(&mut self) {
        let mut state = self.hosting.state();
        if let Some(at) = state.starting.iter().position(|one| *one == self.start) {
            state.starting.remove(at);
        }
    }
}

impl Hosting {
    /// **Holds the profile `name` for forgetting** (#4047, #4142), or says in words what runs on
    /// it. `own_folders` is the harness whose own folders forgetting it deletes, where it does:
    /// a program on no profile uses those too, a shell because the person may run any harness
    /// in it, and one that named no harness because it runs on the project's default. Starts
    /// under way count, and a start on what is held is refused until the hold drops, so nothing
    /// begins on what is being deleted.
    pub fn hold_to_forget(
        &self,
        name: &str,
        own_folders: Option<&str>,
    ) -> Result<HeldToForget, &'static str> {
        let mut state = self.state();
        let listed = state
            .programs
            .values()
            .filter(|hosted| !hosted.ended && hosted.kind != ProgramKind::Browser)
            .filter(|hosted| !is_a_probe(hosted.kind))
            .map(|hosted| (hosted.profile.as_deref(), hosted.harness.as_deref()));
        let starting = state
            .starting
            .iter()
            .map(|(profile, harness)| (profile.as_deref(), harness.as_deref()));
        let running: Vec<_> = listed.chain(starting).collect();
        if running.iter().any(|(profile, _)| *profile == Some(name)) {
            return Err(
                "a chat on that profile runs on this runner, so it was not forgotten; end \
                        the chat first",
            );
        }
        if running
            .iter()
            .any(|(profile, harness)| uses_it(*profile, *harness, "", own_folders))
        {
            return Err(
                "a chat with no profile runs on this runner and uses the folders \
                        forgetting this profile deletes, so it was not forgotten; end the chat \
                        first",
            );
        }
        let held = (name.to_owned(), own_folders.map(str::to_owned));
        state.forgetting.push(held.clone());
        Ok(HeldToForget {
            hosting: self.clone(),
            held,
        })
    }

    /// A start, counted from here until its guard drops, by when it is listed; or its refusal,
    /// while what it runs on is being forgotten (#4142).
    fn starting(&self, start: &StartProgram) -> Result<Option<Starting>, Refusal> {
        if start.kind == ProgramKind::Browser {
            return Ok(None);
        }
        let (profile, harness) = (start.profile.as_deref(), start.harness.as_deref());
        let mut state = self.state();
        if state
            .forgetting
            .iter()
            .any(|(name, own)| uses_it(profile, harness, name, own.as_deref()))
        {
            return Err(not_started(
                "what it runs on is being deleted on this runner; start it again in a moment"
                    .to_owned(),
            ));
        }
        let start = (start.profile.clone(), start.harness.clone());
        state.starting.push(start.clone());
        Ok(Some(Starting {
            hosting: self.clone(),
            start,
        }))
    }

    /// A host whose starts `compose` composes, each run in a terminal of its own, its kill
    /// switch kept in memory only: a test's.
    pub fn new(compose: impl Compose) -> Hosting {
        Hosting::running_with(compose, Terminals)
    }

    /// A host whose starts `compose` composes and `run` runs, which hears no hooks and starts no
    /// chat's confinement, its kill switch kept in memory only: a test's.
    pub fn running_with(compose: impl Compose, run: impl Run) -> Hosting {
        Hosting::with(compose, run, HearsNothing, ConfinesNothing)
    }

    /// A host whose starts `compose` composes and `run` runs, and whose held projects' hooks
    /// `hear` hears (#2000), its kill switch kept in memory only: a test's.
    pub fn hearing_with(compose: impl Compose, run: impl Run, hear: impl Hear) -> Hosting {
        Hosting::with(compose, run, hear, ConfinesNothing)
    }

    /// A host whose starts `compose` composes and `run` runs, and whose chats' confinements
    /// `confine` starts (#1999), its kill switch kept in memory only: a test's.
    pub fn confining(compose: impl Compose, confine: impl Confine, run: impl Run) -> Hosting {
        Hosting::with(compose, run, HearsNothing, confine)
    }

    /// A host whose starts `compose` composes and `run` runs, whose held projects' hooks `hear`
    /// hears (#2000), and whose chats' confinements `confine` starts (#1999), its kill switch
    /// kept in memory only: a test's.
    pub fn with(
        compose: impl Compose,
        run: impl Run,
        hear: impl Hear,
        confine: impl Confine,
    ) -> Hosting {
        Hosting::built(compose, run, hear, confine, Switch::in_memory(), None, None)
    }

    /// A host whose starts `compose` composes and `run` runs, which hears no hooks and starts
    /// no confinement, with its kill switch kept in `folder`, its own, and read from there now:
    /// a host started again while stopped starts nothing until the window re-arms (ADR 0071).
    pub fn running_with_its_switch_in(
        folder: &Path,
        compose: impl Compose,
        run: impl Run,
    ) -> Hosting {
        Hosting::kept(folder, compose, run, HearsNothing, ConfinesNothing)
    }

    /// [`Hosting::with`], with its kill switch kept in `folder`, its own, and read from there
    /// now (ADR 0071), and its host record kept there (#2007): what the window's host and
    /// `purlis serve` run.
    pub fn kept(
        folder: &Path,
        compose: impl Compose,
        run: impl Run,
        hear: impl Hear,
        confine: impl Confine,
    ) -> Hosting {
        Hosting::built(
            compose,
            run,
            hear,
            confine,
            Switch::kept_in(folder),
            Some(HostRecord::in_folder(folder)),
            Some(crate::clearing::KnownChats::in_folder(folder)),
        )
    }

    fn built(
        compose: impl Compose,
        run: impl Run,
        hear: impl Hear,
        confine: impl Confine,
        switch: Switch,
        host_record: Option<HostRecord>,
        known_chats: Option<crate::clearing::KnownChats>,
    ) -> Hosting {
        let runners = Arc::new(match switch.folder() {
            Some(folder) => crate::reach::Runners::kept_in(folder),
            None => crate::reach::Runners::default(),
        });
        let answers = Arc::new(match switch.folder() {
            Some(folder) => {
                crate::asks::answers::Answers::kept_in(folder, crate::asks::wall().as_secs())
            }
            None => crate::asks::answers::Answers::in_memory(),
        });
        let asks_clock =
            crate::asks::Clock::starting(crate::asks::wall(), answers.newest(), Instant::now());
        Hosting {
            inner: Arc::new(Inner {
                compose: Box::new(compose),
                confine: Box::new(confine),
                run: Box::new(run),
                save: std::sync::OnceLock::new(),
                decide: OnceLock::new(),
                homes: OnceLock::new(),
                homes_turn: tokio::sync::Mutex::new(()),
                home_starts_within: OnceLock::new(),
                hear: Box::new(hear),
                browsers: Box::new(NoBrowsers),
                record: OnceLock::new(),
                #[cfg(target_os = "linux")]
                keeping: OnceLock::new(),
                host_record,
                known_chats,
                holds: Arc::default(),
                leaving: Arc::default(),
                clears: OnceLock::new(),
                state: Mutex::default(),
                starting_a_saver: Mutex::new(()),
                porting: Mutex::new(()),
                switch,
                answers,
                asks_clock: Mutex::new(asks_clock),
                phones: OnceLock::new(),
                route: OnceLock::new(),
                elsewhere: OnceLock::new(),
                relays: OnceLock::new(),
                claimed: Arc::default(),
                relayed_notes: Arc::default(),
                code: OnceLock::new(),
                orders: crate::code::Orders::default(),
                fetches: crate::code::Fetches::default(),
                partials: OnceLock::new(),
                projects: OnceLock::new(),
                most_bundle: OnceLock::new(),
                free_space: OnceLock::new(),
                making: Arc::default(),
                waiting_for_room: Default::default(),
                making_room_within: OnceLock::new(),
                drains: OnceLock::new(),
                runs_again: OnceLock::new(),
                link_down_wait: OnceLock::new(),
                start_within: OnceLock::new(),
                phone_start_within: OnceLock::new(),
                waking: Mutex::default(),
                runners,
                unattended: crate::unattended::Links::default(),
                seen_elsewhere: Mutex::new(None),
                keeping_what_runs: Mutex::default(),
                stops_thrown: AtomicU64::default(),
                quit: tokio::sync::watch::Sender::new(false),
                build: OnceLock::new(),
                makes_way: OnceLock::new(),
                met: Mutex::new(None),
                changed: tokio::sync::Notify::new(),
            }),
        }
    }

    /// A host that saves the projects it is asked to with `save` (#2002). Said once, before the
    /// host serves; a host given none refuses to save.
    pub fn saving_with(self, save: impl Save) -> Hosting {
        let _ = self.inner.save.set(Box::new(save));
        self
    }

    /// **A host that answers its chats' quick questions itself, with `decide`** (#10617, ADR
    /// 0134): asked before the window is. Said once, before the host serves; a host given none
    /// hands every question to the window.
    pub fn deciding_with(self, decide: impl crate::Decide) -> Hosting {
        let _ = self.inner.decide.set(Box::new(decide));
        self
    }

    /// **A host that is the home of the projects `homes` names** (#10618, ADR 0134): it opens
    /// them as it starts and holds them with no window. Said once, before the host serves; a
    /// host given none is the home of nothing.
    pub fn being_home_with(self, homes: impl crate::Homes) -> Hosting {
        let _ = self.inner.homes.set(Arc::new(homes));
        self
    }

    /// A host whose browsers `browsers` starts, each with a data folder of its own in the
    /// folder it names (#2012). Given before the host is shared.
    pub fn with_browsers(mut self, browsers: impl Browsers) -> Hosting {
        let inner =
            Arc::get_mut(&mut self.inner).expect("browsers are given before the host is shared");
        inner.browsers = Box::new(browsers);
        self
    }

    /// This host hears a stop written elsewhere through `stops` (#2190, ADR 0071): `purlis
    /// stop --all` with no window there. Set once, as the binary builds its host; a second is let
    /// go of. A host given none hears only `stop_all`.
    pub fn heeding(self, stops: impl StopsElsewhere) -> Hosting {
        let _ = self.inner.elsewhere.set(Box::new(stops));
        self
    }

    /// **Looks for a stop written elsewhere, now and then every [`crate::killswitch::LOOK_EVERY`]**
    /// (#2190), for as long as the host serves: what [`crate::serve`] runs beside its socket. A
    /// stop it finds is the host's own, kept as `stop_all` keeps one, and every program the host
    /// runs ends; only the window re-arms. The host also looks before every start.
    pub async fn heed_stops_written_elsewhere(self) {
        loop {
            self.heed_a_stop_written_elsewhere().await;
            // A host that starts stopped sends its stop to every runner once, and a runner the
            // stop has not reached yet is tried again (#2051).
            self.inner
                .runners
                .look(self.inner.switch.is_stopped())
                .await;
            tokio::time::sleep(crate::killswitch::LOOK_EVERY).await;
        }
    }

    /// Throws the kill switch where a stop was written elsewhere since the last look, and the
    /// host is not stopped already. Each stop is acted on as it is written: files that still
    /// hold the stop the host was re-armed past, before the window clears them, stop nothing
    /// again, and any stop written after it does.
    async fn heed_a_stop_written_elsewhere(&self) {
        let stops: &dyn StopsElsewhere = match self.inner.elsewhere.get() {
            Some(stops) => stops.as_ref(),
            None => &NoStopsElsewhere,
        };
        let now = stops.last_stop();
        let written = {
            let mut seen = self
                .inner
                .seen_elsewhere
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let written = now.is_some() && *seen != now;
            *seen = now;
            written
        };
        if written && !self.inner.switch.is_stopped() {
            crate::say(
                "every agent was stopped from elsewhere (purlis stop --all); the host stops \
                 every program it runs",
            );
            self.stop_all().await;
        }
    }

    /// [`Self::is_stopped_anywhere`], but for a stop written elsewhere that this host heard already: it
    /// may have been re-armed past that one.
    fn is_stopped_now(&self) -> bool {
        let last = self.inner.elsewhere.get().and_then(|one| one.last_stop());
        let heard = || {
            let seen = self.inner.seen_elsewhere.lock();
            seen.unwrap_or_else(std::sync::PoisonError::into_inner)
                .clone()
        };
        self.inner.switch.is_stopped() || (last.is_some() && last != heard())
    }

    /// Whether every agent is stopped, by this host's own switch or by a stop written elsewhere
    /// (`purlis stop --all`), which it may not have looked at yet: one written while no host ran
    /// is in no switch of its own.
    fn is_stopped_anywhere(&self) -> bool {
        self.inner.switch.is_stopped()
            || self
                .inner
                .elsewhere
                .get()
                .is_some_and(|stops| stops.last_stop().is_some())
    }

    /// This host writes the event log, and keeps each program's end, with `record` (#2003). Set
    /// once, as the binary builds its host; a second is let go of.
    pub fn recording_with(self, record: impl Record) -> Hosting {
        let _ = self.inner.record.set(Box::new(record));
        self
    }

    /// A host that relays a window's link to a runner this machine keeps, as `relays` links to
    /// it (`relay_to`, 1.33, #2679). Set once, as the binary builds its host; a second is let go
    /// of. A host given none relays no link.
    pub fn relaying_with(self, relays: crate::routing::RelaysTo) -> Hosting {
        let _ = self.inner.relays.set(relays);
        self
    }

    /// **This host's kill switch reaches every runner `every` says this machine keeps**
    /// (#2051, ADR 0078 §7): a stop is sent to each, a link it relays carries a stop first while
    /// it is stopped, and its window's re-arm re-arms the runners the stop reached
    /// ([`crate::reach`]). Set once, as the binary builds its host.
    pub fn stopping_runners_with(self, every: crate::reach::EveryRunner) -> Hosting {
        self.inner.runners.given(every);
        self
    }

    /// The desktop's links to this host (#2051).
    pub(crate) fn unattended_links(&self) -> &crate::unattended::Links {
        &self.inner.unattended
    }

    /// **This runner's desktop stopped or re-armed it over its link** (#2051): its journal says
    /// so, `by: link`, and its event log records it with the desktop's `device` (ADR 0071 and ADR
    /// 0075, as amended by ADR 0078). The stop this writes elsewhere is the one already held, so
    /// a later look does not take it for another.
    pub(crate) async fn switched_by_a_link(&self, rearm: bool, device: &str) {
        let hosting = self.clone();
        let device = device.to_owned();
        let _ = tokio::task::spawn_blocking(move || {
            let stops: &dyn StopsElsewhere = match hosting.inner.elsewhere.get() {
                Some(stops) => stops.as_ref(),
                None => &NoStopsElsewhere,
            };
            let entry = stops.link_switched(rearm, &device);
            *hosting
                .inner
                .seen_elsewhere
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = stops.last_stop();
            if let Some(entry) = entry
                && let Err(why) = hosting.record().record(entry)
            {
                crate::say(&format!(
                    "the link's kill switch line was not recorded: {why}"
                ));
            }
        })
        .await;
    }

    /// The runners owed a stop are tried again every `every`, in place of
    /// [`crate::TRIED_AGAIN_EVERY`]: a test's. Given before the host is shared.
    #[doc(hidden)]
    pub fn trying_runners_again_every(mut self, every: std::time::Duration) -> Hosting {
        let inner = Arc::get_mut(&mut self.inner).expect("given before the host is shared");
        let runners = std::mem::take(
            Arc::get_mut(&mut inner.runners).expect("given before the host is shared"),
        );
        inner.runners = Arc::new(runners.trying_again_every(every));
        self
    }

    /// One runner is waited on for `within`, in place of [`crate::REACHED_WITHIN`]: a test's.
    /// Given before the host is shared.
    #[doc(hidden)]
    pub fn reaching_runners_within(mut self, within: std::time::Duration) -> Hosting {
        let inner = Arc::get_mut(&mut self.inner).expect("given before the host is shared");
        let runners = std::mem::take(
            Arc::get_mut(&mut inner.runners).expect("given before the host is shared"),
        );
        inner.runners = Arc::new(runners.reaching_within(within));
        self
    }

    /// What a link relayed to `runner` sends first while this host is stopped (#2051).
    pub(crate) fn stop_first(&self, runner: String) -> crate::reach::StopFirst {
        let inner = Arc::downgrade(&self.inner);
        crate::reach::StopFirst {
            runner,
            stopped: Arc::new(move || {
                inner
                    .upgrade()
                    .is_some_and(|inner| inner.switch.is_stopped())
            }),
            runners: Arc::clone(&self.inner.runners),
        }
    }

    /// The kill switch as it stands, with the runners its stop has not reached yet named
    /// (#2051).
    fn switch_now(&self) -> session::KillSwitch {
        let mut switch = self.inner.switch.state();
        if switch.stopped {
            switch.runners = self.inner.runners.reached_now();
        }
        if switch.stopped
            && let Some(said) = crate::reach::not_reached_said(&self.inner.runners.owed())
        {
            switch.why = Some(match switch.why {
                Some(why) => format!("{why} {said}"),
                None => said,
            });
        }
        switch
    }

    /// This host re-armed as `switch` says: the runners its stop reached are re-armed too, and
    /// those that were not are named (#2051). Their chats stay stopped until they are.
    async fn rearmed_runners(&self, mut switch: session::KillSwitch) -> session::KillSwitch {
        let inner = Arc::downgrade(&self.inner);
        let missed = self
            .inner
            .runners
            .rearm_the_reached(move || {
                inner
                    .upgrade()
                    .is_some_and(|inner| inner.switch.is_stopped())
            })
            .await;
        if !missed.is_empty() {
            let named: Vec<String> = missed
                .iter()
                .map(|(runner, why)| format!("{runner} ({why})"))
                .collect();
            let said = format!(
                "This machine is re-armed, and the re-arm did not reach {}: chats there stay \
                 stopped, and the next re-arm tries it again.{}",
                named.join(", "),
                crate::reach::fixed_wait_said(missed.values().map(String::as_str))
            );
            crate::say(&said);
            switch.why = Some(said);
        }
        switch
    }

    /// This host, telling by `drains` which runner it relays to drains (#2865).
    pub fn draining_with(self, drains: crate::routing::DrainsTo) -> Hosting {
        let _ = self.inner.drains.set(drains);
        self
    }

    /// This host, asking `runs_again` to run a suspended runner again as a chat starts on a link
    /// relayed to it (#3980).
    pub fn running_again_with(self, runs_again: crate::routing::RunsAgain) -> Hosting {
        let _ = self.inner.runs_again.set(runs_again);
        self
    }

    /// This host, a start waiting `wait` for a runner whose link is down instead of
    /// [`LINK_DOWN_WAIT`].
    #[must_use]
    pub fn waiting_for_a_down_link(self, wait: std::time::Duration) -> Hosting {
        let _ = self.inner.link_down_wait.set(wait);
        self
    }

    /// This host, a start on a relayed runner held to `within` instead of [`START_WITHIN`].
    #[must_use]
    pub fn starting_within(self, within: std::time::Duration) -> Hosting {
        let _ = self.inner.start_within.set(within);
        self
    }

    /// This host, a window waiting `within` for the starts its project's home has under way: a test's.
    #[doc(hidden)]
    #[must_use]
    pub fn waiting_for_a_homes_starts(self, within: std::time::Duration) -> Hosting {
        let _ = self.inner.home_starts_within.set(within);
        self
    }

    /// This host, a phone's start waited for `within` alone: a test's.
    #[cfg(test)]
    pub(crate) fn waiting_for_a_phones_start(self, within: std::time::Duration) -> Hosting {
        let _ = self.inner.phone_start_within.set(within);
        self
    }

    /// How long a phone's start is waited for (#9914).
    fn start_for_a_phone_within(&self) -> std::time::Duration {
        self.inner
            .phone_start_within
            .get()
            .copied()
            .unwrap_or(of_phone_starts::STARTED_WITHIN)
    }

    /// The longest a start on a relayed runner takes (#7187).
    pub(crate) fn start_within(&self) -> std::time::Duration {
        self.inner
            .start_within
            .get()
            .copied()
            .unwrap_or(START_WITHIN)
    }

    /// How long a start waits for a runner whose link is down (#7187).
    pub(crate) fn link_down_wait(&self) -> std::time::Duration {
        self.inner
            .link_down_wait
            .get()
            .copied()
            .unwrap_or(LINK_DOWN_WAIT)
    }

    /// Whether this host is stopped: nothing wakes a runner meanwhile (#2051, #4403).
    pub(crate) fn is_stopped(&self) -> bool {
        self.inner.switch.is_stopped()
    }

    /// **How long a start still waits for `runner`** (#4403), with `asked`, its time, where it was
    /// just asked to run again: that answer means it is suspended now, so any time held for it
    /// is an earlier wake's.
    pub(crate) fn waits_for(
        &self,
        runner: &str,
        asked: Option<std::time::Duration>,
    ) -> Option<std::time::Duration> {
        let now = std::time::Instant::now();
        let mut waking = self
            .inner
            .waking
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        waking.retain(|_, until| *until > now);
        if let Some(asked) = asked {
            waking.insert(runner.to_owned(), now + asked);
        }
        waking
            .get(runner)
            .map(|until| until.saturating_duration_since(now))
    }

    /// `runner` is back, so a later start waits for nothing.
    pub(crate) fn came_back(&self, runner: &str) {
        self.inner
            .waking
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(runner);
    }

    /// What asks for a suspended runner to run again, where it is told.
    pub(crate) fn runs_again(&self) -> Option<crate::routing::RunsAgain> {
        self.inner.runs_again.get().cloned()
    }

    /// Which runner it relays to drains, where it is told.
    pub(crate) fn drains(&self) -> Option<crate::routing::DrainsTo> {
        self.inner.drains.get().cloned()
    }

    /// What links a window's link to a runner, where this host relays one.
    pub(crate) fn relays(&self) -> Option<crate::routing::RelaysTo> {
        self.inner.relays.get().cloned()
    }

    /// The names this host's relayed links hold (#2744), which every relay it makes shares.
    pub(crate) fn claimed(&self) -> crate::relay::Claimed {
        Arc::clone(&self.inner.claimed)
    }

    /// The window's notes of the programs this host's relays send on (#3380), which every
    /// relay it makes shares.
    pub(crate) fn relayed_notes(&self) -> crate::relay::KeptNotes {
        Arc::clone(&self.inner.relayed_notes)
    }

    /// How many of the window's notes this host keeps for the programs it relays (#3380).
    pub fn relayed_notes_kept(&self) -> usize {
        self.inner
            .relayed_notes
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .len()
    }

    /// A host that moves code in the projects it keeps with `code` (`take_code`, `give_code`,
    /// 1.34, #2046). Set once, as the binary builds its host; a second is let go of. A host
    /// given none refuses every transfer.
    pub fn moving_code_with(self, code: impl crate::code::Code) -> Hosting {
        let _ = self.inner.code.set(Arc::new(code));
        self
    }

    /// A host that keeps its own projects in `folder` (1.34, #2046): a hold that names no place
    /// holds the project in `folder/<project id>`, made there if it is not, and only a project
    /// held so has code moved in it. Set once; a second is let go of.
    pub fn keeping_projects_in(self, folder: PathBuf) -> Hosting {
        let _ = self.inner.projects.set(folder);
        self
    }

    /// **A host that keeps what a send of code brought before it was cut off** in `folder`
    /// (#9353), its own and emptied now, so the window sends only the rest. Set once; a second
    /// is let go of. A host given none keeps none, and holds nothing of any send.
    pub fn keeping_partials_in(self, folder: PathBuf) -> Hosting {
        let _ = self
            .inner
            .partials
            .set(crate::code::Partials::kept_in(folder));
        self
    }

    /// The partial sends this host keeps, where it keeps any.
    pub(crate) fn partials(&self) -> Option<Arc<crate::code::Partials>> {
        self.inner.partials.get().cloned()
    }

    /// The runner's last chat ended: what it holds of sends nothing is bringing goes (#9353).
    fn let_go_of_partials_with_no_chat_left(&self) {
        let chats = self.state().programs.values().any(|hosted| {
            !hosted.ended && matches!(hosted.kind, ProgramKind::Harness | ProgramKind::Shell)
        });
        if !chats && let Some(partials) = self.partials() {
            partials.drop_idle();
        }
    }

    /// The order of the repository at `repo` among its sends (#9352).
    pub(crate) fn order_of(&self, repo: PathBuf) -> Arc<crate::code::Order> {
        self.inner.orders.of(repo)
    }

    /// The forge fetches running on this host (#9362).
    pub(crate) fn fetches(&self) -> &crate::code::Fetches {
        &self.inner.fetches
    }

    /// Tells `pushed` to the link `link` alone, where it subscribed: whether it had room.
    pub(crate) fn tell_one_link(&self, link: u64, pushed: Pushed) -> bool {
        tell_link(&mut self.state(), link, pushed)
    }

    /// The most bytes one bundle may be on this host.
    pub(crate) fn most_bundle(&self) -> u64 {
        self.inner
            .most_bundle
            .get()
            .copied()
            .unwrap_or(purlis_session_protocol::code::MOST_BUNDLE_BYTES)
    }

    /// **How many bytes are free at a folder, by `free`** (#9345): a test's, which cannot fill
    /// a disk. Set once; a second is let go of.
    #[cfg(test)]
    pub(crate) fn measuring_free_space_with(self, free: crate::code::FreeSpace) -> Hosting {
        let _ = self.inner.free_space.set(free);
        self
    }

    /// How many bytes are free at `folder`, where that can be read.
    pub(crate) fn free_at(&self, folder: &Path) -> Option<u64> {
        match self.inner.free_space.get() {
            Some(free) => free(folder),
            None => crate::code::free_at(folder),
        }
    }

    /// A host that holds every bundle to `most` bytes: a test's, which cannot send a gibibyte.
    #[cfg(test)]
    pub(crate) fn holding_bundles_to(self, most: u64) -> Hosting {
        let _ = self.inner.most_bundle.set(most);
        self
    }

    /// What moves code in this host: the binary's, or nothing.
    pub(crate) fn code(&self) -> Arc<dyn crate::code::Code> {
        match self.inner.code.get() {
            Some(code) => Arc::clone(code),
            None => Arc::new(crate::code::MovesNoCode),
        }
    }

    /// The folder this host keeps its own projects in, where it keeps any (1.34, #2046).
    pub(crate) fn projects_kept_in(&self) -> Option<PathBuf> {
        self.inner.projects.get().cloned()
    }

    /// The folder this host keeps `project` in: `<projects>/<project id>`, for an id that is a
    /// ULID; or why not.
    fn kept_place(&self, project: &str) -> Result<PathBuf, Refusal> {
        let Some(folder) = self.inner.projects.get() else {
            return Err(Refusal {
                code: session::NO_SUCH_PROJECT.into(),
                why: format!(
                    "this session host keeps no projects of its own, so project {project} is \
                     held only at a place the hold names"
                ),
                data: None,
            });
        };
        if !a_ulid(project) {
            return Err(Refusal {
                code: session::NOT_ALLOWED.into(),
                why: format!(
                    "`{project}` is not a project's id, so no folder was made or held for it"
                ),
                data: None,
            });
        }
        let place = folder.join(project);
        // A link in its place would send what the desktop holds there elsewhere on this machine.
        if std::fs::symlink_metadata(&place).is_ok_and(|meta| !meta.is_dir()) {
            return Err(Refusal {
                code: session::NOT_ALLOWED.into(),
                why: format!(
                    "the folder for project {project} is a link or a file, so it is not held \
                     and no code is moved there"
                ),
                data: None,
            });
        }
        Ok(place)
    }

    /// Where `peer` holds `project`, held where this host keeps it (#2046): the one place code
    /// is moved. A project held at a place a client named, or not held, is refused.
    pub(crate) fn kept_project_held(&self, project: &str, peer: &Peer) -> Result<PathBuf, Refusal> {
        let kept = self.kept_place(project)?;
        let at = held_at(&self.state(), project, link_of(peer))?;
        let kept = std::fs::canonicalize(&kept).unwrap_or(kept);
        if at.path != kept {
            return Err(Refusal {
                code: session::NOT_ALLOWED.into(),
                why: format!(
                    "project {project} is held at a place the hold named, not where this host \
                     keeps it, so no code is moved there"
                ),
                data: None,
            });
        }
        Ok(at.path)
    }

    /// What writes this host's event log, and reads it (`crate::ownlog`): the binary's, or
    /// nothing.
    pub(crate) fn record(&self) -> &dyn Record {
        match self.inner.record.get() {
            Some(record) => record.as_ref(),
            None => &RecordsNothing,
        }
    }

    /// Whether a link holds the project at `at` now: a window that decides what a program's end
    /// there moves.
    fn watched(&self, at: &HeldAt) -> bool {
        self.state()
            .projects
            .get(at)
            .is_some_and(|held| !held.links.is_empty())
    }

    /// The window that started this host and is the first thing its programs run below.
    pub fn started_by(self, window: Option<Window>) -> Hosting {
        self.state().window = window;
        self
    }

    /// The window's scope was admitted from process `pid` (#2006): on a host a window started,
    /// a window that comes back holds the chats as the first one did, so a peer below it is
    /// inside one from now on. Whether it may be served: holders are only ever added, and past
    /// [`MOST_WINDOWS_KEPT`] a window from yet another process is refused.
    pub fn a_window_linked_from(&self, pid: u32) -> bool {
        let mut state = self.state();
        let Some(Window(first)) = state.window else {
            return true;
        };
        if pid == first || state.came_back.contains(&pid) {
            return true;
        }
        if state.came_back.len() >= MOST_WINDOWS_KEPT {
            return false;
        }
        state.came_back.push(pid);
        true
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.inner
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Tell every subscriber, letting go of one that is gone or has stopped reading. What a
    /// chat's sandbox did is told only to a link that may confine and may act on that
    /// confinement ([`may_act_on`]).
    fn tell(&self, pushed: &Pushed) {
        let mut state = self.state();
        let hearers: Option<Vec<u64>> = match pushed {
            Pushed::Sandbox { confinement, .. } => Some(
                state
                    .confinements
                    .get(confinement)
                    .map(|held| {
                        state
                            .subscribers
                            .iter()
                            .filter(|subscriber| hears_its_proxy(&state, held, subscriber))
                            .map(|subscriber| subscriber.link)
                            .collect()
                    })
                    .unwrap_or_default(),
            ),
            _ => None,
        };
        let a_download = matches!(pushed, Pushed::EngineDownload { .. });
        state.subscribers.retain(|subscriber| {
            if hearers
                .as_ref()
                .is_some_and(|hearers| !hearers.contains(&subscriber.link))
                || (a_download && !subscriber.downloads)
            {
                return !subscriber.told.is_closed();
            }
            match subscriber.told.try_send(pushed.clone()) {
                Ok(()) => true,
                // A download's progress a reader has no room for is passed over: the next one
                // says more, so it never costs the link its events.
                Err(mpsc::error::TrySendError::Full(_)) if a_download => true,
                Err(_) => false,
            }
        });
    }

    /// Tell `pushed` to every subscriber whose link holds the project `at` that place, letting go
    /// of one that is gone or has stopped reading: whether one was told. One clone's news is
    /// never told to the window of another (#2178). How saving goes, its saver's question of
    /// who is mid-turn included, is `for_savers`: told only to a link that may save the project
    /// ([`Power::Save`]).
    fn tell_holders(state: &mut State, at: &HeldAt, pushed: &Pushed, for_savers: bool) -> bool {
        let holders: Vec<u64> = state
            .projects
            .get(at)
            .map(|held| held.links.keys().copied().collect())
            .unwrap_or_default();
        let mut told = false;
        state.subscribers.retain(|subscriber| {
            if (for_savers && !subscriber.saves)
                || (matches!(pushed, Pushed::HomeMoved { .. }) && !subscriber.home_moved)
                || !holders.contains(&subscriber.link)
            {
                return true;
            }
            match subscriber.told.try_send(pushed.clone()) {
                Ok(()) => {
                    told = true;
                    true
                }
                // It says nothing that is lost with it: a window asks by itself while a stop is under
                // way, so one it has no room for never costs the link its events.
                Err(mpsc::error::TrySendError::Full(_)) => {
                    matches!(pushed, Pushed::HomeMoved { .. })
                }
                Err(mpsc::error::TrySendError::Closed(_)) => false,
            }
        });
        told
    }

    /// Asks the window which chats are mid-turn in `workspace` of the project held `at`, and
    /// waits for its answer, at most `within`: `None` with no window holding the project there
    /// linked, or none that answered (#2002). Asked of the links that may save the project and
    /// hold it there ([`Self::tell_holders`]), which alone answer it.
    fn ask_the_window(
        &self,
        at: &HeldAt,
        workspace: &str,
        within: Duration,
    ) -> Option<Vec<String>> {
        let (answered, answer) = std::sync::mpsc::channel();
        let question = {
            let mut state = self.state();
            state.asked += 1;
            let question = state.asked;
            let pushed = Pushed::WhoIsMidTurn {
                question,
                project: at.project.clone(),
                workspace: workspace.to_owned(),
            };
            if !Self::tell_holders(&mut state, at, &pushed, true) {
                return None;
            }
            state.questions.insert(question, answered);
            question
        };
        let said = answer.recv_timeout(within).ok().flatten();
        self.state().questions.remove(&question);
        said
    }

    /// **Asks the window that holds `project` at `project_path` for a grade, for a terminal**
    /// (SK-61, #3241), and waits for its answer. One window is asked, however many hold it: the
    /// first that linked and hears, on this host. A hold relayed over a link never is: only
    /// `local-ui` runs a grade.
    async fn ask_grade(
        &self,
        project: String,
        project_path: String,
        ask: session::GradeAsk,
        peer: &Peer,
    ) -> Result<Answer, Refusal> {
        let not_open = || Refusal {
            code: session::NO_SUCH_PROJECT.into(),
            why: "no purlis window has this project open, and a grade runs in the window: open \
                  the project in purlis, then run this again"
                .to_owned(),
            data: None,
        };
        let path = std::fs::canonicalize(&project_path).map_err(|_| not_open())?;
        let starts = matches!(ask, session::GradeAsk::Start { .. });
        let (question, answered) = {
            let mut state = self.state();
            // Under the hold its going takes too: a link that went before this is refused, and one
            // that goes after it finds this ask to let go of.
            if peer.has_ended() {
                return Err(not_open());
            }
            let at = HeldAt {
                project: project.clone(),
                path,
            };
            let holders: Vec<u64> = state
                .projects
                .get(&at)
                .map(|held| held.links.keys().copied().collect())
                .unwrap_or_default();
            let Some(index) = state
                .subscribers
                .iter()
                .enumerate()
                .filter(|(_, one)| one.runs_grades && holders.contains(&one.link))
                .min_by_key(|(_, one)| one.link)
                .map(|(index, _)| index)
            else {
                return Err(not_open());
            };
            state.asked += 1;
            let question = state.asked;
            let pushed = Pushed::GradeAsked {
                question,
                project,
                project_path: at.path.display().to_string(),
                ask,
            };
            let window = state.subscribers[index].link;
            if state.subscribers[index].told.try_send(pushed).is_err() {
                return Err(not_open());
            }
            let answered = state.grades.asked(question, link_of(peer), window, starts);
            (question, answered)
        };
        let answer = tokio::time::timeout(crate::grading::ANSWERED_WITHIN, answered).await;
        match answer {
            Ok(Ok(answer)) => Ok(Answer::GradeAnswered(answer)),
            Ok(Err(_)) | Err(_) => {
                self.state().grades.not_answered(question);
                Err(Refusal {
                    code: session::NOT_STARTED.into(),
                    why: "the purlis window did not answer, so nothing was started".to_owned(),
                    data: None,
                })
            }
        }
    }

    /// **Audits a skill change a terminal made** (1.82, SK-11a, #6030): the binary writes it in
    /// the event log, durably, for the project's folder itself, and only then is it answered.
    async fn audit_skill_change(
        &self,
        project_path: String,
        change: session::SkillChangeAudit,
    ) -> Result<Answer, Refusal> {
        let hosting = self.clone();
        tokio::task::spawn_blocking(move || {
            let path = std::fs::canonicalize(&project_path).map_err(|why| {
                format!("the project at {project_path} could not be found ({why})")
            })?;
            hosting.record().audit_skill_change(&path, &change)
        })
        .await
        .map_err(|why| not_recorded(why.to_string()))?
        .map(|()| Answer::Done)
        .map_err(not_recorded)
    }

    /// The window's answer to a grade it was asked for, from the link that was asked. A grade
    /// that started for a terminal gone by now is stopped at once.
    fn answer_grade(
        &self,
        question: u64,
        answer: session::GradeAnswer,
        peer: &Peer,
    ) -> Result<Answer, Refusal> {
        let mut state = self.state();
        let stop = state.grades.answered(question, link_of(peer), answer);
        if let Some(grade) = stop {
            tell_link(&mut state, link_of(peer), Pushed::StopGrade { grade });
        }
        Ok(Answer::Done)
    }

    /// **Holds every permission ask open in `project`**, as the window on `peer`'s link shows
    /// them (#9756).
    fn hold_asks(
        &self,
        project: &str,
        asks: Vec<AskShown>,
        peer: &Peer,
    ) -> Result<Answer, Refusal> {
        let link = link_of(peer);
        let now = self.asks_now();
        let mut state = self.state();
        let state = &mut *state;
        // Under the hold its going takes too: nothing is held for a link that went.
        if peer.has_ended() || held_by(state, project, link).is_none() {
            return Err(no_such_project(project));
        }
        let asks = state
            .asks
            .hold(link, project, asks, now, &mut telling(&state.subscribers))
            .map_err(|why| Refusal {
                code: session::TOO_LARGE.into(),
                why,
                data: None,
            })?;
        Ok(Answer::AsksHeld(AsksNowHeld {
            store: self.inner.answers.id(),
            now,
            asks,
        }))
    }

    /// The time this host's asks are told and their answers judged by ([`crate::asks::Clock`]).
    fn asks_now(&self) -> u64 {
        self.inner
            .asks_clock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .now()
    }

    /// **`peer` follows the asks this host holds**, from `since` where it can (#9756), and is
    /// sent the host's time while nothing changes. A follow replaces the link's one before it, and
    /// what sent that one the time ends with it.
    fn follow_asks(&self, since: Option<&AskCursor>, peer: &Peer) -> Result<Answer, Refusal> {
        let link = link_of(peer);
        let store = self.inner.answers.id();
        let mut state = self.state();
        let state = &mut *state;
        let follow = {
            if peer.has_ended() || !state.subscribers.iter().any(|one| one.link == link) {
                return Err(Refusal {
                    code: session::MALFORMED.into(),
                    why: "the asks are followed on a link that subscribed, and this one has not"
                        .into(),
                    data: None,
                });
            }
            state.asks.follow(
                link,
                peer.scope(),
                &store,
                since,
                self.asks_now(),
                &mut telling(&state.subscribers),
            )
        };
        let inner = Arc::downgrade(&self.inner);
        let timer = tokio::spawn(async move {
            loop {
                tokio::time::sleep(crate::asks::QUIET_FOR).await;
                let Some(inner) = inner.upgrade() else { return };
                let hosting = Hosting { inner };
                let mut state = hosting.state();
                let state = &mut *state;
                let subscribes = state
                    .subscribers
                    .iter()
                    .any(|one| one.link == link && !one.told.is_closed());
                if !subscribes {
                    state.asks.follows_no_more(link);
                }
                let now = hosting.asks_now();
                if !state
                    .asks
                    .quiet(follow, &store, now, &mut telling(&state.subscribers))
                {
                    return;
                }
            }
        });
        let timer = crate::asks::Timer(timer.abort_handle());
        state.asks.timed_by(follow, timer);
        Ok(Answer::Done)
    }

    /// **An answer to an ask this host holds, once** (#9756, ADR 0135 §4): checked, its id
    /// written, carried out by the window the ask came from, and its outcome kept. It is carried
    /// through whether or not the link it came on lasts, and the same answer sent again is told
    /// what the first came to.
    async fn answer_an_ask(
        &self,
        chat: String,
        ask: String,
        answer: String,
        once: AnswerOnce,
        peer: &Peer,
    ) -> Result<Answer, Refusal> {
        if !a_ulid(&once.action) {
            return Err(Refusal {
                code: session::MALFORMED.into(),
                why: "an answer's id is a ULID its client made".into(),
                data: None,
            });
        }
        let outcome = self
            .an_answer_by(By::scope(peer.scope()), chat, ask, answer, once)
            .await;
        Ok(Answer::AskAnswered(Box::new(outcome.into())))
    }

    /// What `answer` by `by` to an ask this host holds comes to, once: what
    /// [`Self::answer_an_ask`] says, for whichever protocol it came in.
    async fn an_answer_by(
        &self,
        by: By,
        chat: String,
        ask: String,
        answer: String,
        once: AnswerOnce,
    ) -> AskOutcome {
        let scope = by.scope;
        let (project, asked) = (once.project.clone(), ask.clone());
        let said = |outcome: AskOutcome| {
            self.state()
                .asks
                .as_it_is_now(outcome, scope, &project, &asked)
        };
        if once.store != self.inner.answers.id() {
            return AskOutcome::NotKnown {};
        }
        let seen_at = once.seen_at.to_string();
        let words = self.inner.answers.words(&[
            &by.word(),
            &once.project,
            &chat,
            &ask,
            &once.digest,
            &answer,
            &seen_at,
        ]);
        let action = once.action.clone();
        let outcome = self
            .worked_once(action, words, None, move |mut working, words| async move {
                let came_to = working
                    .carry_an_answer_through(&by, &chat, &ask, &answer, &once, &words)
                    .await;
                (working, came_to)
            })
            .await;
        said(outcome)
    }

    /// **Has `work` done for `action` once at a time**, whether or not whoever asked waits: the
    /// same action sent again meanwhile is told what the first comes to, and another under its id
    /// is refused.
    /// `kept` is told once the action is on disk, where this is the first time it is worked on.
    async fn worked_once<F, W>(
        &self,
        action: String,
        words: String,
        kept: Option<tokio::sync::oneshot::Sender<()>>,
        work: F,
    ) -> AskOutcome
    where
        F: FnOnce(AtWork, String) -> W + Send + 'static,
        W: Future<Output = (AtWork, AskOutcome)> + Send + 'static,
    {
        let claimed = self.state().asks.claim(&action, &words);
        let mut outcome = match claimed {
            Claimed::ForOthers => return another_answers_id(),
            Claimed::Already(outcome) => outcome,
            Claimed::Mine(says) => {
                let outcome = says.subscribe();
                let working = AtWork {
                    hosting: self.clone(),
                    action,
                    taken: None,
                    fresh: false,
                    kept,
                };
                tokio::spawn(async move {
                    let (working, came_to) = work(working, words).await;
                    // Its claim goes first, so whoever is told may send it again at once.
                    drop(working);
                    let _ = says.send(Some(came_to));
                });
                outcome
            }
        };
        let came_to = match outcome.wait_for(Option::is_some).await {
            Ok(came_to) => came_to.clone(),
            Err(_) => None,
        };
        came_to.unwrap_or(AskOutcome::NotKnown {})
    }

    /// Has an accepted answer carried out by whoever gave the ask, its home ([`Self::carried_by_the_home`])
    /// or its window, and waits for how it ended.
    ///
    /// **A phone's is handed over only while the phone is paired and the key that signed it is
    /// taken**, under the lock its removal and its key's end take (ADR 0136 §8), so none it was
    /// still making is carried out after that.
    async fn carried_out(&self, by: &By, project: &str, ask: &str, answer: &str) -> AskOutcome {
        if let Some(outcome) = self.carried_by_the_home(by, project, ask, answer).await {
            return outcome;
        }
        let hand_over = || {
            let mut state = self.state();
            let state = &mut *state;
            state
                .asks
                .carry(project, ask, answer, &mut telling(&state.subscribers))
        };
        let handed = match &by.phone {
            None => hand_over(),
            Some(_) => match self.while_signed(by, hand_over) {
                Ok(handed) => handed,
                Err(outcome) => return outcome,
            },
        };
        let Some((question, ended)) = handed else {
            return AskOutcome::Refused {
                why: "the purlis window this ask is in could not be reached".into(),
            };
        };
        match tokio::time::timeout(crate::asks::CARRIED_WITHIN, ended).await {
            Ok(Ok(outcome)) => outcome,
            Ok(Err(_)) | Err(_) => {
                self.state().asks.not_carried(question);
                AskOutcome::NotKnown {}
            }
        }
    }

    fn an_answer_ended(&self, project: &str, ask: &str, outcome: &AskOutcome) {
        let now = self.asks_now();
        let mut state = self.state();
        let state = &mut *state;
        state
            .asks
            .answered(project, ask, outcome, now, &mut telling(&state.subscribers));
    }

    /// One step of a grade the window runs for a terminal, pushed to that terminal's link alone.
    fn grade_step(
        &self,
        question: u64,
        step: session::GradeStepTold,
        peer: &Peer,
    ) -> Result<Answer, Refusal> {
        let mut state = self.state();
        let asker = state
            .grades
            .step(question, link_of(peer), step.ended.is_some());
        let told =
            asker.is_some_and(|asker| tell_link(&mut state, asker, Pushed::GradeStep { step }));
        if told {
            return Ok(Answer::Done);
        }
        // The window stops the grade on this: nothing spends with nobody following it.
        state.grades.not_answered(question);
        Err(Refusal {
            code: session::NO_SUCH_PROJECT.into(),
            why: "nobody follows this grade any more".to_owned(),
            data: None,
        })
    }

    /// `link` has gone: each grade it asked for stops, so nothing spends with nobody following
    /// it, and each terminal following a grade it ran is told it ended there.
    fn grades_of_a_link_gone(&self, link: u64) {
        let mut state = self.state();
        let gone = state.grades.link_gone(link);
        for (window, grade) in gone.to_stop {
            tell_link(&mut state, window, Pushed::StopGrade { grade });
        }
        for (asker, grade) in gone.to_tell {
            let step = session::GradeStepTold {
                grade,
                ran: 0,
                of: 0,
                tokens: None,
                cost_micro_usd: None,
                asked: 0,
                ended: Some(session::GradeEndTold::WindowGone),
                said: Some("The purlis window running this grade closed, so it ended.".to_owned()),
            };
            tell_link(&mut state, asker, Pushed::GradeStep { step });
        }
    }

    /// Push line `id` that the hooks of the project held `at` wrote to every subscriber whose
    /// link holds it there: whether one was told.
    fn hand_on(&self, at: &HeldAt, id: u64, line: serde_json::Value) -> bool {
        // This host's channel records each line under the project as it holds it, whatever
        // path the window names, so the window need name none (1.40, #3400).
        let pushed = Pushed::Heard {
            project: at.project.clone(),
            heard: id,
            line,
            pathless: true,
        };
        Self::tell_holders(&mut self.state(), at, &pushed, false)
    }

    /// What hands a line the hooks of the project held `at` wrote on to whoever holds it
    /// there: nothing, once this host has gone.
    fn handing_on(&self, at: &HeldAt) -> HandOn {
        let host = Arc::downgrade(&self.inner);
        let at = at.clone();
        Arc::new(move |id, line| {
            host.upgrade()
                .is_some_and(|inner| Hosting { inner }.hand_on(&at, id, line))
        })
    }

    /// What says whether a process is a window linked to this host now ([`Self::a_window_now`]):
    /// never once this host has gone.
    fn windows_linked_now(&self) -> Arc<dyn Fn(u32) -> bool + Send + Sync + 'static> {
        let host = Arc::downgrade(&self.inner);
        Arc::new(move |pid| {
            host.upgrade()
                .is_some_and(|inner| Hosting { inner }.a_window_now(pid))
        })
    }

    /// **Whether process `pid` is a window linked to this host now**: the window that started
    /// it, or one that came back to it ([`Self::a_window_linked_from`]), while a window's link
    /// is open. None on a host no window started.
    fn a_window_now(&self, pid: u32) -> bool {
        let state = self.state();
        let Some(Window(first)) = state.window else {
            return false;
        };
        !state.windows.is_empty() && (pid == first || state.came_back.contains(&pid))
    }

    /// The hook channel of the project held `at`, where it has one.
    fn channel(&self, at: &HeldAt) -> Option<Arc<dyn Channel>> {
        self.state()
            .projects
            .get(at)
            .and_then(|held| held.channel.clone())
    }

    /// **Whether `peer` may act on browser `program`** (#2050): a link between hosts acts only
    /// on a browser opened over such a link for the window it names, never on one this host's
    /// own window opened. Any other link acts on any it may reach, as before.
    fn opened_for(&self, program: &str, peer: &Peer) -> Result<(), Refusal> {
        if peer.scope() != Scope::RemoteLink {
            return Ok(());
        }
        let state = self.state();
        let Some(hosted) = state.programs.get(program) else {
            return Ok(());
        };
        if hosted.opened_by == OpenedBy::Relayed(relayed_for(&state, peer)) {
            return Ok(());
        }
        Err(no_such_program(program))
    }

    fn running(&self, program: &str) -> Result<Arc<dyn Running>, Refusal> {
        self.state()
            .programs
            .get(program)
            .map(|hosted| Arc::clone(&hosted.running))
            .ok_or_else(|| no_such_program(program))
    }

    /// Types `bytes` into `program`, whose they are as the client said. A chat's channel is told
    /// first, and told again where they did not reach it (#10601), unless they are the terminal's own
    /// report, which changes nothing of what the chat's prompt holds.
    fn write(
        &self,
        program: &str,
        bytes: &[u8],
        whose: Option<session::Whose>,
    ) -> Result<(), Refusal> {
        self.write_where(program, bytes, whose, None).map(|_| ())
    }

    /// [`Self::write`], only as `only_if` says: into a program of the place it names, whose prompt
    /// is empty. Answers whether it was typed. **The prompt is asked of under the hold the bytes are
    /// typed under**, so none of another link's come between.
    fn write_where(
        &self,
        program: &str,
        bytes: &[u8],
        whose: Option<session::Whose>,
        only_if: Option<&OnlyIfEmpty>,
    ) -> Result<bool, Refusal> {
        let (running, typing, follows) = {
            let state = self.state();
            let hosted = state
                .programs
                .get(program)
                .filter(|hosted| only_if.is_none_or(|only_if| hosted.at == only_if.at))
                .ok_or_else(|| no_such_program(program))?;
            let channel = (hosted.kind == ProgramKind::Harness)
                .then(|| state.projects.get(&hosted.at)?.channel.clone())
                .flatten();
            (
                Arc::clone(&hosted.running),
                Arc::clone(&hosted.typing),
                channel.map(|channel| (channel, hosted.number)),
            )
        };
        let typing = typing
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if typing.closed {
            return match only_if {
                Some(_) => Ok(false),
                None => Err(not_started(TYPES_NOTHING_MORE.into())),
            };
        }
        if let Some(only_if) = only_if {
            let holds = follows
                .as_ref()
                .map_or(PromptHolds::NotKnown, |(channel, number)| {
                    channel.prompt_holds(*number)
                });
            let may = match holds {
                PromptHolds::Nothing => true,
                PromptHolds::Something => false,
                PromptHolds::NotKnown => only_if.known_empty,
            };
            if !may {
                return Ok(false);
            }
        }
        if let Some((channel, number)) = &follows {
            channel.typed(*number, whose, bytes);
        }
        running.write(bytes).map(|()| true).map_err(|why| {
            if let Some((channel, number)) = &follows
                && whose != Some(session::Whose::Terminal)
            {
                channel.not_typed(*number);
            }
            not_started(why)
        })
    }

    /// What the prompt of chat `program` of `project` holds (1.138, #10601), for a link that holds
    /// the project.
    fn prompt_of(&self, project: &str, program: &str, peer: &Peer) -> Result<Answer, Refusal> {
        let (channel, number) = {
            let state = self.state();
            let at =
                held_by(&state, project, link_of(peer)).ok_or_else(|| no_such_project(project))?;
            let hosted = state
                .programs
                .get(program)
                .filter(|hosted| hosted.at == *at)
                .ok_or_else(|| no_such_program(program))?;
            let channel = (hosted.kind == ProgramKind::Harness)
                .then(|| state.projects.get(at)?.channel.clone())
                .flatten();
            (channel, hosted.number)
        };
        let holds = channel.map_or(PromptHolds::NotKnown, |channel| {
            channel.prompt_holds(number)
        });
        Ok(Answer::Prompt { holds })
    }

    /// Types purlis's line `bytes` into chat `program` of `project` only where its prompt is empty
    /// (1.138, #10601), for a link that holds the project. `known_empty` is what the window knows.
    fn type_if_empty(
        &self,
        project: &str,
        program: &str,
        bytes: &[u8],
        known_empty: bool,
        peer: &Peer,
    ) -> Result<Answer, Refusal> {
        let at = held_by(&self.state(), project, link_of(peer))
            .cloned()
            .ok_or_else(|| no_such_project(project))?;
        let only_if = OnlyIfEmpty { at, known_empty };
        self.write_where(program, bytes, Some(session::Whose::Purlis), Some(&only_if))
            .map(|typed| Answer::TypedIfEmpty { typed })
    }

    /// The programs it holds, as `version` lists them: a browser only from 1.6 on, so a client
    /// one version behind never takes one for a chat.
    fn list(&self, version: Version) -> Vec<Chat> {
        let knows_browsers = version >= Version { major: 1, minor: 6 };
        let knows_drivers = version
            >= Version {
                major: 1,
                minor: 14,
            };
        let state = self.state();
        let mut chats: Vec<Chat> = state
            .programs
            .iter()
            .filter(|(_, hosted)| knows_browsers || hosted.kind != ProgramKind::Browser)
            .filter(|(_, hosted)| !is_a_probe(hosted.kind))
            .map(|(id, hosted)| Chat {
                chat: id.clone(),
                project: hosted.at.project.clone(),
                project_path: state
                    .projects
                    .contains_key(&hosted.at)
                    .then(|| hosted.at.path.display().to_string()),
                title: None,
                state: if hosted.ended { "ended" } else { "running" }.into(),
                number: (hosted.kind != ProgramKind::Browser).then_some(hosted.number),
                run: hosted.run.clone(),
                kind: (hosted.kind == ProgramKind::Browser).then_some(ProgramKind::Browser),
                driver: hosted.running.driver().filter(|_| knows_drivers),
            })
            .collect();
        chats.sort_by(|a, b| (&a.project, a.number).cmp(&(&b.project, b.number)));
        chats
    }

    /// The hook channel of the project at `at`, opened; none where the host hears no hooks. Why it
    /// could not be opened is said too.
    fn opened_channel(&self, at: &HeldAt) -> Result<Option<Arc<dyn Channel>>, String> {
        match self
            .inner
            .hear
            .open(&at.project, &at.path, self.handing_on(at))
        {
            Ok(channel) => {
                if let Some(channel) = &channel {
                    channel.windows_linked(self.windows_linked_now());
                    channel.asks_moved_tells(self.home_asks_moved(at));
                    if let Some(decider) = self
                        .inner
                        .decide
                        .get()
                        .and_then(|decide| decide.open(&at.project, &at.path))
                    {
                        decider.given_hands(self.hands_on(at));
                        channel.decides_with(decider);
                    }
                }
                Ok(channel)
            }
            Err(why) => {
                crate::say(&format!(
                    "project {} at {}: its hooks are not heard, so its chats' states and \
                     asks will not reach the window: {why}",
                    at.project,
                    at.path.display()
                ));
                Err(why)
            }
        }
    }

    fn hold(&self, project: String, path: String, peer: &Peer) -> Result<Answer, Refusal> {
        let given = if path.is_empty() {
            // Where this host keeps it (1.34, #2046), made there if it is not.
            let kept = self.kept_place(&project)?;
            std::fs::create_dir_all(&kept).map_err(|why| Refusal {
                code: session::NOT_STARTED.into(),
                why: format!("the folder for project {project} could not be made: {why}"),
                data: None,
            })?;
            kept
        } else {
            PathBuf::from(path)
        };
        // One folder is one place however its path is spelled.
        let path = match std::fs::canonicalize(&given) {
            Ok(path) if given.is_absolute() && path.is_dir() => path,
            _ => {
                return Err(Refusal {
                    code: session::NO_SUCH_PROJECT.into(),
                    why: format!(
                        "{} is not a folder on this machine, so project {project} is not held",
                        given.display()
                    ),
                    data: None,
                });
            }
        };
        let link = link_of(peer);
        let at = HeldAt { project, path };
        let mut state = self.state();
        // Its link ended while the hold was on its way: nothing would let go of it again. Asked
        // under the hold a link's end lets go under, so one that ends after this finds it.
        if peer.has_ended() {
            return Err(Refusal {
                code: session::NOT_ALLOWED.into(),
                why: format!(
                    "the link that asked for project {} has ended, so it is not held for it",
                    at.project
                ),
                data: None,
            });
        }
        // A project held is where this link first held it until the link lets go: a link holds
        // each project at one place, and no hold moves where another link holds it (#2178).
        if let Some(elsewhere) =
            held_by(&state, &at.project, link).filter(|held| held.path != at.path)
        {
            return Err(Refusal {
                code: session::NOT_ALLOWED.into(),
                why: format!(
                    "this link holds project {} at {}, not at {}",
                    at.project,
                    elsewhere.path.display(),
                    at.path.display()
                ),
                data: None,
            });
        }
        if !state.projects.contains_key(&at) {
            // Opened under the hold, so two holds of a place never open two channels on one
            // socket. Opening binds a socket: no wait on anything else.
            let channel = self.opened_channel(&at).unwrap_or(None);
            let links_came = state.a_hold();
            state.projects.insert(
                at.clone(),
                Held {
                    links: HashMap::new(),
                    links_came,
                    home: false,
                    channel,
                },
            );
        }
        let this_hold = state.a_hold();
        let Some(held) = state.projects.get_mut(&at) else {
            return Err(no_such_project(&at.project));
        };
        let channel = held.channel.clone();
        // Before the link is among those a line is handed to.
        if let Some(channel) = channel.as_ref().filter(|_| !held.links.contains_key(&link)) {
            channel.link_takes(link);
        }
        if !held.links.contains_key(&link) {
            held.links_came = this_hold;
        }
        *held.links.entry(link).or_default() += 1;
        state.unheld_since.remove(&at);
        if peer.scope() == Scope::LocalUi {
            note_a_window(&mut state, link);
        }
        drop(state);
        self.inner.changed.notify_one();
        // Told outside the hold, once the link holds it: what waited for a window is handed on
        // to it now, not at some chat's next line (#10009).
        if let Some(channel) = channel {
            channel.window_holds(link);
        }
        Ok(Answer::Done)
    }

    fn let_go(&self, project: &str, peer: &Peer) -> Result<Answer, Refusal> {
        let link = link_of(peer);
        let mut state = self.state();
        // A link lets go only of its own holds.
        let Some(at) = held_by(&state, project, link).cloned() else {
            return Err(no_such_project(project));
        };
        let Some(held) = state.projects.get_mut(&at) else {
            return Err(no_such_project(project));
        };
        match held.links.get_mut(&link) {
            Some(holds) if *holds > 1 => *holds -= 1,
            Some(_) => {
                held.links.remove(&link);
                if let Some(channel) = &held.channel {
                    channel.link_leaves(link);
                }
            }
            None => return Err(no_such_project(project)),
        }
        let holds_it_still = held.links.contains_key(&link);
        // Another link or its home holds it still: its channel goes on, and is told this one
        // does not.
        let goes_on = (!holds_it_still && held.is_held())
            .then(|| held.channel.clone())
            .flatten();
        let no_window = held.links.is_empty();
        let gone = (!held.is_held()).then(|| state.projects.remove(&at));
        // Nobody holds it now: it is saved no more. A link that ended is not a let go
        // ([`Self::let_go_of_the_links`]), so a crashed window's project goes on saving.
        let saving = gone.is_some().then(|| state.saving.remove(&at)).flatten();
        if gone.is_some() {
            state.unheld_since.remove(&at);
            self.home_asks_let_go(&mut state, [&at]);
        }
        if !holds_it_still {
            let state = &mut *state;
            state.asks.project_let_go(
                link,
                project,
                self.asks_now(),
                &mut telling(&state.subscribers),
            );
        }
        // Its hook channel stops outside the hold: a line it is handing on waits for the hold.
        drop(state);
        drop(gone);
        if let Some(channel) = goes_on {
            channel.link_let_go(link);
            // Its home holds it still, and answers its chats with no window there.
            if no_window {
                channel.no_window();
            }
        }
        if let Some(saving) = saving {
            tokio::task::spawn_blocking(move || drop(saving));
        }
        Ok(Answer::Done)
    }

    /// A link ended: its holds go with it. A project that has a program the window has not
    /// closed, running or ended, is kept with its hook channel and its board, held by no link, so
    /// its chats are heard and a window that holds it again reads them as they are, how each
    /// ended included (#2194).
    fn let_go_of_the_links(&self, peer: &Peer) {
        let link = link_of(peer);
        // Each channel this link held, and whether no link holds it now.
        let mut let_go: Vec<(Arc<dyn Channel>, bool)> = Vec::new();
        let gone: Vec<Held> = {
            let mut state = self.state();
            let held = std::mem::take(&mut state.projects);
            // Every program not yet closed, running or ended: closing is what takes one out.
            // A chat being started counts too (#10618).
            let unclosed: HashSet<HeldAt> = state
                .programs
                .values()
                .map(|hosted| hosted.at.clone())
                .chain(state.numbers_starting.keys().map(|(at, _)| at.clone()))
                .collect();
            let (kept, gone): (Vec<_>, Vec<_>) = held
                .into_iter()
                .map(|(at, mut held)| {
                    if held.links.remove(&link).is_some() {
                        if let Some(channel) = &held.channel {
                            channel.link_leaves(link);
                        }
                        let last = held.links.is_empty();
                        let_go.extend(held.channel.clone().map(|channel| (channel, last)));
                    }
                    (at, held)
                })
                .partition(|(at, held)| held.is_held() || unclosed.contains(at));
            // Kept by no link from now, or saved by no link: each is let go of when its grace
            // period passes, where the host waits for its window (#2006, #2262).
            let now = Instant::now();
            for (at, held) in &kept {
                if !held.is_held() {
                    state.unheld_since.entry(at.clone()).or_insert(now);
                }
            }
            for (at, _) in &gone {
                if state.saving.contains_key(at) {
                    state.unheld_since.entry(at.clone()).or_insert(now);
                }
            }
            state.projects = kept.into_iter().collect();
            self.home_asks_let_go(&mut state, gone.iter().map(|(at, _)| at));
            gone.into_iter().map(|(_, held)| held).collect()
        };
        // Their hook channels stop outside the hold, as a let go's does; the ones kept are told
        // outside it too.
        drop(gone);
        for (channel, last) in let_go {
            channel.link_let_go(link);
            if last {
                channel.no_window();
            }
        }
    }

    /// Whether `start`, from `peer`, is let through the kill switch: nothing is while it is
    /// thrown, but a shell the window opens.
    fn let_through(&self, start: &StartProgram, scope: Option<Scope>) -> Result<(), Refusal> {
        let the_operators_shell = start.kind == ProgramKind::Shell && scope == Some(Scope::LocalUi);
        if self.inner.switch.is_stopped() && !the_operators_shell {
            return Err(Refusal {
                code: session::STOPPED.into(),
                why: self.inner.switch.refusal(),
                data: None,
            });
        }
        Ok(())
    }

    /// Throws the kill switch: kept first, so nothing starts from here on, then every program
    /// the host runs is ended, all at once. Each stays, with its last screen, until closed.
    async fn stop_all(&self) -> Answer {
        // Whether it was stopped already: a runner stopped from its own command line says so,
        // and its desktop's re-arm leaves it stopped (#2051). What it could not keep is said by
        // `switch_now`.
        let already = self.inner.switch.is_stopped();
        self.inner.switch.stop();
        self.inner.stops_thrown.fetch_add(1, Ordering::SeqCst);
        let mut ending = Vec::new();
        let programs: Vec<Arc<dyn Running>> = self
            .state()
            .programs
            .iter()
            .filter(|(_, hosted)| !hosted.ended)
            .map(|(program, hosted)| {
                ending.push(at_home::ClosedRun::of(program, hosted));
                stopping_by(&hosted.stopping, Stopped::Killed);
                Arc::clone(&hosted.running)
            })
            .collect();
        // Those this home is still to start again too, and those of a project that is closed here.
        let hosting = self.clone();
        let _ = tokio::task::spawn_blocking(move || hosting.no_chat_is_to_run(ending)).await;
        let _ = tokio::task::spawn_blocking(move || {
            stop_together(programs, Instant::now() + ENDS_WITHIN)
        })
        .await;
        // Then every runner this machine keeps, once this host's own programs are stopped
        // (#2051).
        self.inner.runners.stop_every().await;
        Answer::KillSwitch(session::KillSwitch {
            already,
            ..self.switch_now()
        })
    }

    /// Tells what moves this host's code that a program is about to start (#4781), or refuses it.
    fn notes_a_start(&self) -> Result<(), Refusal> {
        match self.projects_kept_in() {
            Some(projects) => self.code().program_starting(&projects),
            None => Ok(()),
        }
    }

    /// **Starts a chat of this host's own accord** (#2226), in a project it is the home of, with
    /// no device linked: under every check a device's start is under, and by names alone. `asker` is
    /// the number of the chat that asks for it, none where no chat does.
    pub async fn start_as_home(
        &self,
        chat: NamedChat,
        asker: Option<u32>,
    ) -> Result<Answer, Refusal> {
        let Some(asker) = asker else {
            return self.start(chat.start(), None).await;
        };
        let at = at_home::place_for(&self.state(), &chat.project, None)?;
        let channel = self.channel(&at);
        may_start(channel.clone(), asker).await?;
        let started = self.start(chat.start(), None).await?;
        let Answer::ProgramStarted {
            program, number, ..
        } = &started
        else {
            return Ok(started);
        };
        // A stop of the chat that asks which began while this one started ends this one: nothing it
        // started outlives it. From here on, what stops that chat knows of this one. One with no number
        // could not be known to it, and ends.
        let goes_on = match number {
            Some(number) => started_for(channel, asker, *number, program.clone()).await,
            None => Err(not_started(crate::NOT_KNOWN_TO_START.to_owned())),
        };
        if let Err(why) = goes_on {
            let closed = self.close(program)?;
            // Nor does this home start it again as it next starts.
            self.keeps_it_no_more(closed).await;
            return Err(why);
        }
        Ok(started)
    }

    /// [`Self::start_as_home`], of a chat that was open before this host started, under the id and
    /// the number it had: refused where another has either now.
    async fn start_again(
        &self,
        project: String,
        chat: crate::ComesBack,
        links_came: u64,
    ) -> Result<Answer, Refusal> {
        let named = NamedChat {
            project,
            workspace: chat.workspace,
            persona: chat.persona,
            profile: Some(chat.profile),
            harness: None,
            resume: chat.conversation,
            first_message: None,
        };
        let start = StartProgram {
            program: Some(chat.id),
            number: Some(chat.number),
            ..named.start()
        };
        let as_it_ran = at_home::AsItRan {
            sandboxed: chat.sandboxed,
            links_came,
        };
        self.start_of(start, None, Some(as_it_ran)).await
    }

    /// Starts what `asked` asks for over its link, or, with none, what this host does as its
    /// project's home ([`Self::start_as_home`]).
    async fn start(&self, start: StartProgram, asked: Option<&Peer>) -> Result<Answer, Refusal> {
        self.start_of(start, asked, None).await
    }

    /// [`Self::start`], or a chat's own start again, where its home `comes_back` with it
    /// ([`Self::start_again`]).
    async fn start_of(
        &self,
        start: StartProgram,
        asked: Option<&Peer>,
        as_it_ran: Option<at_home::AsItRan>,
    ) -> Result<Answer, Refusal> {
        let comes_back = as_it_ran.is_some();
        self.notes_a_start()?;
        // A stop written elsewhere since the last look is heard before anything starts (#2190).
        self.heed_a_stop_written_elsewhere().await;
        let scope = asked.map(Peer::scope);
        self.let_through(&start, scope)?;
        a_note_that_fits(start.note.as_ref())?;
        // A host that is stopping starts nothing (#10478): said here, so none is run and then
        // ended. One already past this is caught as it is listed.
        if self.state().ending_all {
            return Err(not_started(STOPPING.into()));
        }
        // What it comes to is kept from here, however it ends (#10845).
        let Some(seen) =
            of_starts::StartSeen::begins(self, start.run.as_deref(), &start.project, asked)
        else {
            return Err(not_started(
                "this start came after its window was told that it started nothing; start the \
                 chat again"
                    .into(),
            ));
        };
        // Room on its disk, before anything of it is made (#10752).
        let project = at_home::place_for(&self.state(), &start.project, asked).ok();
        let _stands = project.as_ref().and_then(|at| self.is_to_stand(at, &start));
        self.makes_room_for_a_start(&start, project.as_ref().map(|at| at.path.as_path()), asked)
            .await?;
        // A stop thrown while room was made starts nothing.
        self.let_through(&start, scope)?;
        let _starting = self.starting(&start)?;
        // Named by the Start the window says it is for (1.98, #7864), where it has an id's shape,
        // so this line in the runner's log joins the window's.
        let step = purlis_session_protocol::steps::begin(
            purlis_session_protocol::steps::Name::HarnessSpawn,
        )
        .of_start(
            start
                .start
                .as_deref()
                .and_then(purlis_session_protocol::steps::StartId::parse)
                .as_ref(),
        );
        let start = ids_of(start, scope, comes_back);
        let size = Size {
            columns: start.cols.unwrap_or(80),
            rows: start.rows.unwrap_or(24),
        }
        .at_least_min();
        // What was dealt before in a project this host is the home of (#10618): a Probe has no
        // number, so it asks for none.
        let numbered = !is_a_probe(start.kind);
        let home = if numbered {
            self.knows_its_numbers(&start.project, asked).await?
        } else {
            None
        };
        // The number and the id are taken under one hold, so two starts never share either.
        let (program, number, at, starting_as) = {
            let mut state = self.state();
            let at = at_home::place_for(&state, &start.project, asked)?;
            if numbered {
                at_home::still_knows_its_numbers(&state, &at, home.as_ref())?;
            }
            let program = match &start.program {
                Some(id) if state.programs.contains_key(id) => {
                    return Err(Refusal {
                        code: session::MALFORMED.into(),
                        why: format!("this host already holds a program {id}"),
                        data: None,
                    });
                }
                Some(id) => id.clone(),
                None => ulid::Ulid::generate().to_string(),
            };
            at_home::is_nobodys_twice(&state, &at, &start, as_it_ran)?;
            let in_use = |number: u32, state: &State| at_home::is_taken(state, &at, number);
            // One number is one start's until its chat is listed or has failed (#10618).
            if let Some(named) = start.number
                && numbered
                && state.numbers_starting.contains_key(&(at.clone(), named))
            {
                return Err(not_started(format!(
                    "chat {named} is being started already"
                )));
            }
            // The confinement a start the host composes is to have, named to this link (#2407):
            // never one beside the window's own launch, nor an id the host already holds.
            // What the window allowed it alone is left out of the confinement composed for it,
            // and asked about over the link that confinement is named to (#2590).
            if !start.alone.is_empty() && (start.confinement.is_none() || start.launch.is_some()) {
                return Err(Refusal {
                    code: session::MALFORMED.into(),
                    why: "a start names what the window allowed the chat alone only beside the \
                          confinement the host composes for it"
                        .into(),
                    data: None,
                });
            }
            if let Some(named) = &start.confinement {
                if start.launch.is_some() {
                    return Err(Refusal {
                        code: session::MALFORMED.into(),
                        why: "a start with its own launch names its confinement in the launch"
                            .into(),
                        data: None,
                    });
                }
                if state.confinements.contains_key(named) {
                    return Err(already_confined(named));
                }
            }
            // The confinement it runs in becomes the program's, under the same hold, so no two
            // programs run in one. Only one this link made for this project, and nothing runs in
            // yet.
            if let Some(confinement) = start.launch.as_ref().and_then(|l| l.confinement.as_ref()) {
                let links = asked.map_or_else(Default::default, |peer| {
                    links_of_window(&state, relayed_for(&state, peer).as_deref())
                });
                let link = asked.map(link_of);
                match state.confinements.get_mut(confinement) {
                    // Made by this link, or by another link of its window (#2624).
                    Some(held)
                        if held.project == start.project
                            && matches!(held.owner, Owner::Link(made_by)
                                if Some(made_by) == link || links.contains(&made_by)) =>
                    {
                        held.owner = Owner::Program(program.clone());
                        // A chat is its window's on each of that window's links (#2511).
                        held.named_to.extend(links);
                    }
                    _ => {
                        return Err(not_started(format!(
                            "this session host holds no confinement {confinement} for a new \
                             program in project {}",
                            start.project
                        )));
                    }
                }
            }
            // **A Probe is dealt no number** (#8288): it is no chat, and a number it held would be
            // one the window deals a chat while it runs. It runs as 0, which no chat is.
            let number = if is_a_probe(start.kind) {
                0
            } else {
                let dealt = state.dealt.get(&at).copied().unwrap_or(0);
                if home.is_some() {
                    at_home::may_name(start.number, dealt, scope, comes_back)?;
                }
                let number = match start.number {
                    Some(wanted) if wanted > 0 && !in_use(wanted, &state) => wanted,
                    Some(its) if comes_back => {
                        return Err(not_started(format!("another chat is chat {its} now")));
                    }
                    _ => match dealt.checked_add(1) {
                        Some(next) if !in_use(next, &state) => next,
                        _ => return Err(no_number_left(&start.project)),
                    },
                };
                state.dealt.insert(at.clone(), dealt.max(number));
                number
            };
            // A window's own launch does not say, so it may.
            let resumes = start.resume.is_some() || start.launch.is_some();
            let starting_as = numbered.then(|| {
                let starting = at_home::Starting::of(&program, &start, asked, comes_back);
                at_home::StartingAs::taken(self, &mut state, &at, number, starting, resumes)
            });
            (program, number, at, starting_as)
        };
        // Kept before anything is composed for it, so no home that starts again deals it twice.
        if let Some(home) = &home
            && let Err(why) = self
                .keeps_its_number(home, number, start.program.as_deref())
                .await
        {
            self.end_confinements_of(&program);
            return Err(why);
        }
        // Nothing is cleared from where it will stand until it is listed (#10748).
        let is_starting = self.is_starting(&at, &start).await;
        // Its token, issued by the project's hook channel and composed into its start: the
        // window's launch says where it runs, never where it reports (#2000).
        // A Probe has none of the channel (#8288): nothing it says is read, and it has no number
        // of its own for a line, a token or an end to be kept under.
        let channel = self.channel(&at).filter(|_| !is_a_probe(start.kind));
        let mut start = start;
        // A run of a home's own chat is always named: what is kept of it is that run's (#10618).
        if home.is_some() && start.launch.is_none() && start.run.is_none() {
            start.run = Some(ulid::Ulid::generate().to_string());
        }
        // Whether that id is its chat's own, as the start named it, before it is set below.
        let named = start.program.is_some();
        // The id it runs under, as its composition names it.
        start.program = Some(program.clone());
        let started_by = scope.map_or(THE_HOME, Scope::word);
        let reporting = match channel.as_ref().map(|channel| channel.report_to(number)) {
            Some(Ok(reporting)) => Some(reporting),
            Some(Err(why)) => {
                self.end_confinements_of(&program);
                return Err(not_started(format!(
                    "chat {number} could not be issued its token: {why}"
                )));
            }
            None => None,
        };
        if let (Some(reporting), Some(launch)) = (&reporting, start.launch.as_mut()) {
            launch.reporting = Some(reporting.clone());
        }
        #[cfg(target_os = "linux")]
        let token = reporting.as_ref().map(|reporting| reporting.token.clone());
        // On every way it fails, nothing runs in its confinement: that ends with the start.
        let forget = |channel: &Option<Arc<dyn Channel>>| {
            if let Some(channel) = channel {
                channel.forget(number);
            }
        };
        // Its prompt key (#3369): the window's launch's, or one minted here for a chat's harness
        // this host composes, as its token is issued here.
        // **The policy it starts under** (1.105, #7729, R11), as its window's launch spelled it.
        let start_policy = start
            .launch
            .as_ref()
            .and_then(purlis_session_protocol::session::start_policy_of);
        let prompt_key = match &start.launch {
            Some(launch) => launch.prompt_key.clone(),
            None if start.kind == ProgramKind::Harness => match session::PromptKey::mint() {
                Ok(key) => Some(key),
                Err(why) => {
                    forget(&channel);
                    self.end_confinements_of(&program);
                    return Err(not_started(format!(
                        "chat {number} could not be given its prompt key: {why}"
                    )));
                }
            },
            None => None,
        };
        // Answered only to a link that may compose a start or take one back: the window's, or
        // its host's relaying it (#3369).
        let answers_a_launch = scope.is_some_and(|scope| scope.may(Power::Launch));
        // Read now: the link may end while the program starts, and the chat stays its window's.
        let started_for = asked.map_or(OpenedBy::ThisHost, |peer| opened_by(&self.state(), peer));
        if let Some(starting_as) = starting_as.as_ref().filter(|_| home.is_some()) {
            starting_as.is_composed(&start);
        }
        // Composed off the runtime: a start the host composes itself reads the project's files
        // and starts its confinement (#2171).
        let composed = {
            // Its number is its own until it is composed, even where this ask is dropped meanwhile.
            let starting_as = starting_as.clone();
            let hosting = self.clone();
            let start = start.clone();
            let link = asked.map(link_of);
            let window = asked.and_then(|peer| relayed_for(&self.state(), peer));
            let at = at.clone();
            let program = program.clone();
            let prompt_key = prompt_key.clone();
            // A start that carried a forge route, from a link that may compose one: its streams
            // go back to that link's window, under its run (#8734, #9702).
            #[cfg(unix)]
            let forge = match (&start.forge, &start.run, asked) {
                (Some(_), Some(run), Some(peer)) if answers_a_launch => Some(forge_opens(
                    self.links_to_the_window_of(peer),
                    run.clone(),
                    tokio::runtime::Handle::current(),
                )),
                _ => None,
            };
            tokio::task::spawn_blocking(move || {
                let _starting_as = starting_as;
                let beside = ForTheProgram {
                    hosting: hosting.clone(),
                    program,
                    at: at.clone(),
                    named: Mutex::new(start.confinement.clone().zip(link).map(
                        |(confinement, link)| NamedTo {
                            confinement,
                            link,
                            window,
                            alone: start.alone.clone(),
                        },
                    )),
                    armed: Mutex::default(),
                    not_there: Mutex::default(),
                    route: Mutex::default(),
                    #[cfg(unix)]
                    forge,
                    held: Mutex::default(),
                };
                let composed = hosting.inner.compose.compose(&ToCompose {
                    project: &at.project,
                    project_path: &at.path,
                    number,
                    size,
                    start: &start,
                    reporting: reporting.as_ref(),
                    prompt_key: prompt_key.as_ref(),
                    started_by,
                    beside: &beside,
                });
                let armed = beside
                    .armed
                    .into_inner()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                let not_there = beside
                    .not_there
                    .into_inner()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                let route = beside
                    .route
                    .into_inner()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                composed.map(|spec| (spec, armed, not_there, route))
            })
            .await
            .map_err(|why| why.to_string())
            .and_then(|composed| composed)
        };
        let (spec, armed, not_there, route) = match composed {
            // A launch the window composed says its own skills: only a start composed here.
            Ok((spec, armed, not_there, route)) => (
                spec,
                armed.filter(|_| start.launch.is_none()),
                not_there.filter(|_| start.launch.is_none()),
                route,
            ),
            Err(why) => {
                forget(&channel);
                self.end_confinements_of(&program);
                at_home::did_not_start(starting_as.as_ref()).await;
                if comes_back {
                    self.its_start_went(&at, &program, start.run.as_deref(), false)
                        .await;
                }
                return Err(not_started(why));
            }
        };
        // Its link ended while it was being composed: the name it gave the confinement composed
        // for it goes with the link, as the link's end took every other (#2407). Checked after
        // that confinement is kept, so either this or the link's end finds it.
        if let Some(peer) = asked.filter(|peer| peer.has_ended()) {
            let unheld = unname(&mut self.state(), peer, |owner| {
                *owner == Owner::Program(program.clone())
            });
            let weak = Arc::downgrade(&self.inner);
            off_the_runtime(move || withdraw(&weak, unheld));
        }
        // Where it runs, for a start the host composed: what its project's saver waits on.
        let cwd = spec.cwd.clone();
        // Whether what it starts outside its group ends with it, kept for a crash's settling.
        let ends_strays = spec.ends_what_left_its_group;
        // Only a host on Linux is started again with its chats running on.
        #[cfg(not(target_os = "linux"))]
        let _ = route;
        // How it runs sandboxed, read from what is started and the confinement that holds it
        // now, never from the start (#2636).
        let sandbox = {
            let confined = self
                .state()
                .confinements
                .values()
                .any(|held| held.owner == Owner::Program(program.clone()));
            self.inner.compose.sandbox_of(&spec, confined)
        };
        // A chat its home starts again runs as it ran, or not at all.
        let falls_short = as_it_ran
            .and_then(|ran| ran.falls_short(&sandbox))
            .or_else(|| {
                let given_up = starting_as
                    .as_ref()
                    .is_some_and(at_home::StartingAs::is_given_up);
                given_up.then_some(at_home::A_WINDOW_HAS_IT)
            });
        if let Some(why) = falls_short {
            forget(&channel);
            self.end_confinements_of(&program);
            at_home::did_not_start(starting_as.as_ref()).await;
            return Err(not_started(why.into()));
        }
        // A chat in a branch folder this host made: told before the program runs, so none of its
        // commits or updates is asked of the window (#9608, #9923), and judged by the sandbox
        // this host runs it in.
        if let (Some(channel), Some(made), Some(folder)) = (&channel, &start.branch_folder, &cwd) {
            channel.commits_in(&crate::InABranchFolder {
                number,
                folder,
                persona: start.persona.as_deref(),
                chat: start.program.as_deref(),
                env: spec.env_to_keep(),
                name: made.name.as_deref(),
                email: made.email.as_deref(),
                sandboxed: !matches!(sandbox, session::RunSandbox::Off),
            });
        }
        // The same, for the next host to say of it (#10269).
        #[cfg(target_os = "linux")]
        let in_its_branch_folder = start
            .branch_folder
            .as_ref()
            .zip(cwd.clone())
            .filter(|_| self.keeps_programs())
            .map(|(made, folder)| taking_over::InItsBranchFolder {
                folder,
                persona: start.persona.clone(),
                env: spec
                    .env_to_keep()
                    .iter()
                    .filter_map(|(name, value)| {
                        Some((name.to_str()?.to_owned(), value.to_str()?.to_owned()))
                    })
                    .collect(),
                name: made.name.clone(),
                email: made.email.clone(),
            });
        // One started by its names at its home is kept as the home's before its program runs
        // (#10618), so whoever opens the project later finds it. One with a window's launch is
        // that window's to keep.
        let kept_at = home.as_ref().filter(|_| start.launch.is_none());
        if let Some(home) = kept_at {
            let chat = crate::ChatAtHome {
                id: program.clone(),
                number,
                run: start.run.clone(),
                kind: start.kind,
                harness: start.harness.clone(),
                profile: start.profile.clone(),
                workspace: start.workspace.clone(),
                persona: start.persona.clone(),
                cwd: cwd.clone(),
                conversation: start.resume.clone(),
                sandbox: sandbox.clone(),
                without_sandbox: start.without_sandbox,
            };
            if let Err(why) = self.keeps_its_chat(home, chat, starting_as.clone()).await {
                forget(&channel);
                self.end_confinements_of(&program);
                at_home::did_not_start(starting_as.as_ref()).await;
                return Err(why);
            }
        }
        if let Some(channel) = &channel {
            channel.starts_with(number, &spec.env);
        }
        // Starting a program opens a terminal and forks: off the runtime.
        let (hosting, held) = (self.clone(), starting_as.clone());
        let runs = move || {
            let _held = held;
            hosting.inner.run.run(spec)
        };
        seen.runs(&sandbox);
        let running = match tokio::task::spawn_blocking(runs).await {
            Ok(Ok(running)) => running,
            Ok(Err(why)) => {
                seen.did_not_run();
                forget(&channel);
                self.end_confinements_of(&program);
                at_home::did_not_start(starting_as.as_ref()).await;
                if comes_back {
                    self.its_start_went(&at, &program, start.run.as_deref(), false)
                        .await;
                }
                return Err(not_started(why));
            }
            Err(why) => {
                forget(&channel);
                self.end_confinements_of(&program);
                at_home::did_not_start(starting_as.as_ref()).await;
                return Err(not_started(why.to_string()));
            }
        };
        let process = running.process();
        // Its lines are read from its program, and from what runs inside it.
        if let (Some(channel), Some(pid)) = (&channel, process) {
            channel.bind(number, pid);
        }
        let stopping: Arc<Mutex<Option<Stopped>>> = Arc::default();
        let end_kept = Arc::new(AtomicBool::new(false));
        let ends_with_its_window = start.ends_with_its_window && scope == Some(Scope::LocalUi);
        let noted = Started {
            program: program.clone(),
            project: start.project.clone(),
            project_path: at.path.clone(),
            number,
            run: start.run.clone(),
            process,
            process_started: running.process_started(),
            boot: crate::hostrecord::this_boot(),
            sandbox: Some(sandbox.clone()),
            ends_strays,
            policy: start_policy.clone(),
        };
        // Where it stands, for whoever asks who works in a folder.
        let stands_in = start
            .launch
            .as_ref()
            .and_then(|launch| launch.cwd.as_ref())
            .map(PathBuf::from)
            .or(cwd);
        self.note_open(&program, start.kind, &at, stands_in.as_deref());
        let listed = 'listed: {
            let mut state = self.state();
            // The host is ending every program as it stops (#6700): this one, started as it
            // did, is ended at once and never listed or written to the host record.
            if state.ending_all {
                break 'listed Err(STOPPING);
            }
            // Nor one a window was not told of, as it took its project's chats back (#10618).
            if at_home::is_given_up(&state, &at, number) {
                break 'listed Err(at_home::A_WINDOW_HAS_IT);
            }
            // Its window went while it was being started: ended once it is listed, below.
            let windowless = ends_with_its_window && state.windows.is_empty();
            state.phone_starts.began(&at.project, number, &program);
            state.not_taken_back.remove(&program);
            state.programs.insert(
                program.clone(),
                Hosted {
                    taken_back: false,
                    kind: start.kind,
                    at: at.clone(),
                    number,
                    run: start.run.clone(),
                    resumes: start.resume.clone(),
                    running: Arc::clone(&running),
                    typing: Arc::default(),
                    size,
                    process,
                    cwd: stands_in,
                    since: Instant::now(),
                    named,
                    ended: false,
                    exit: None,
                    stopping: Arc::clone(&stopping),
                    end_kept: Some(Arc::clone(&end_kept)),
                    sandbox: sandbox.clone(),
                    note: start.note.clone(),
                    logins: Arc::default(),
                    opened_by: started_for,
                    profile: start.profile.clone(),
                    harness: start.harness.clone(),
                    ends_with_its_window,
                    prompt_key: prompt_key.clone(),
                    armed_skills: armed.clone(),
                    skills_not_there: not_there.clone(),
                    pools_held: start
                        .launch
                        .as_ref()
                        .and_then(|launch| launch.pools_held.clone()),
                    start_policy: start_policy.clone(),
                    #[cfg(target_os = "linux")]
                    begun: Some(taking_over::Begun {
                        started: noted.clone(),
                        token: token.clone(),
                        branch_folder: in_its_branch_folder,
                        route,
                    }),
                },
            );
            // Its number is the listed chat's now, under the one hold.
            if let Some(starting_as) = &starting_as {
                starting_as.is_listed(&mut state);
            }
            Ok(windowless)
        };
        drop(is_starting);
        let windowless = match listed {
            Ok(windowless) => windowless,
            Err(why) => {
                stopping_by(&stopping, Stopped::Quit);
                let ending = Arc::clone(&running);
                let _ = tokio::task::spawn_blocking(move || ending.stop()).await;
                forget(&channel);
                self.end_confinements_of(&program);
                at_home::did_not_start(starting_as.as_ref()).await;
                return Err(not_started(why.into()));
            }
        };
        // Written down before the start is answered, so a host killed from here on leaves it
        // for the next to settle (#2007).
        if let Some(host_record) = &self.inner.host_record {
            host_record.started(noted);
        }
        // A stop thrown while this one was being started: it is listed by now, so either the
        // stop's sweep reached it or this check sees the switch thrown.
        if self.let_through(&start, scope).is_err() {
            stopping_by(&stopping, Stopped::Killed);
            self.are_no_more_to_run(vec![at_home::ClosedRun {
                at: at.clone(),
                chat: program.clone(),
                run: start.run.clone(),
            }])
            .await;
            let ending = Arc::clone(&running);
            let _ = tokio::task::spawn_blocking(move || ending.stop()).await;
        }
        self.settle_its_end(
            &running,
            Ending {
                program: program.clone(),
                run: start.run.clone(),
                at: at.clone(),
                number,
                process,
                a_probe: is_a_probe(start.kind),
                channel: channel.clone(),
                stopping: Arc::clone(&stopping),
                end_kept,
            },
        );
        #[cfg(target_os = "linux")]
        if self.keeps_programs() {
            // Before the start is answered, as its host record line is.
            let (hosting, program) = (self.clone(), program.clone());
            let _ = tokio::task::spawn_blocking(move || hosting.keep_as_it_is_now(&program)).await;
        }
        // Once its end is heard, the host record has it and it is kept for the next host: this may
        // wait on the file's lock, and an ask dropped meanwhile goes no further.
        if let Some(home) = kept_at {
            self.its_chat_began(home, &program, start.run.as_deref(), process)
                .await;
        }
        // Whoever started it: its home may bring it back again from here on.
        if home.is_some() {
            self.its_start_went(&at, &program, start.run.as_deref(), true)
                .await;
        }
        if windowless {
            self.end_what_ends_with_its_window().await;
        }
        // Where the confinement composed for it is, where the start named one to this link and
        // its composition started one (#2407).
        let confined = start.confinement.as_ref().and_then(|id| {
            let state = self.state();
            state
                .confinements
                .get(id)
                .filter(|held| held.owner == Owner::Program(program.clone()))
                .map(|held| Confined {
                    confinement: id.clone(),
                    ..held.confining.confined()
                })
        });
        // How it runs sandboxed, as recorded above: what a window that started it by its names
        // judges it by (1.29, #2692).
        step.done();
        Ok(Answer::ProgramStarted {
            program,
            number: Some(number),
            process,
            confined: confined.map(Box::new),
            sandbox: Some(sandbox),
            prompt_key: prompt_key.filter(|_| answers_a_launch),
            armed_skills: armed.filter(|_| answers_a_launch).map(Box::new),
            skills_not_there: not_there.filter(|_| answers_a_launch).map(Box::new),
        })
    }

    /// **What `running`'s end leaves is kept, and then told**, whoever started it: this host, or
    /// the one before it (#10269).
    fn settle_its_end(&self, running: &Arc<dyn Running>, ending: Ending) {
        let hosting = self.clone();
        // Its end is heard on a thread of no runtime.
        let runtime = tokio::runtime::Handle::try_current().ok();
        let Ending {
            program: ended,
            run,
            at,
            number,
            process,
            a_probe,
            channel,
            stopping,
            end_kept,
        } = ending;
        running.when_it_ends(Box::new(move |exit| {
            // Whether its session was over first is all that says how one ended whose code is lost,
            // and a window that links later heard none of it (#10514). Asked before its channel
            // forgets it, and outside the host's hold.
            let exit = match (exit, &channel) {
                (Exit::Signal(lost), Some(channel))
                    if lost == NOT_KNOWN && channel.session_is_over(number) =>
                {
                    Exit::Signal(NOT_KNOWN_AFTER_ITS_SESSION.to_owned())
                }
                (exit, _) => exit,
            };
            {
                let mut state = hosting.state();
                if let Some(hosted) = state.programs.get_mut(&ended) {
                    hosted.ended = true;
                    hosted.exit = Some(exit.clone());
                }
                // A phone that watches its screen is told it is there no more (#9918), and one
                // that follows its conversation, behind its last words (#10351).
                state.phone_feeds.program_ended(&ended);
                // A program's end is the moment its work is done: its project's saver hears it.
                if let Some(saving) = state.saving.get(&at) {
                    saving.poke(Poke::ProgramEnded);
                }
            }
            if let (Some(channel), Some(pid)) = (&channel, process) {
                channel.ended(number, pid);
            }
            // What its end leaves is kept before anyone is told it ended, window or no window
            // (#2003).
            let stopped = *stopping
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            // Asked once: a window that takes the project between the record and the board would leave
            // the end to nobody, or to both.
            let watched = hosting.watched(&at);
            // A Probe leaves nothing to keep.
            if !a_probe {
                hosting.record().ended(&Ended {
                    project_path: &at.path,
                    number,
                    exit: exit.clone(),
                    stopped,
                    watched,
                });
                hosting.keeps_that_it_was_stopped(&at, &ended, run.clone(), stopped, runtime);
            }
            // A Probe is no chat, so its end is not the last chat's.
            if !a_probe {
                hosting.let_go_of_partials_with_no_chat_left();
            }
            // With no window to tell its board, the board the host keeps is told (#2194).
            if let Some(channel) = channel.as_ref().filter(|_| !watched) {
                channel.ended_with_no_window(number, &exit);
            }
            // Only once its end is kept: a host killed before then leaves it to be settled.
            if let Some(host_record) = &hosting.inner.host_record {
                host_record.ended(&ended);
            }
            #[cfg(target_os = "linux")]
            hosting.keep_no_more(&ended);
            end_kept.store(true, Ordering::Release);
            // **No route outlives a Probe** (#8288): its confinement, and the doors to the
            // desktop held with it, end with its program, before anyone is told it ended. This
            // thread is not the runtime's, so they end here, once the host's state is let go of:
            // a confinement's proxy tells the host what it reached as it ends.
            if a_probe {
                let ending = take_confinements(&mut hosting.state(), |owner| {
                    *owner == Owner::Program(ended.clone())
                });
                drop(ending);
            }
            hosting.tell(&Pushed::Ended {
                program: ended,
                run,
                exit,
            });
        }));
    }

    /// Start a browser (#2012): in a project this host holds, with a fresh data folder of its
    /// own under the host's store, removed once it has ended.
    async fn start_browser(&self, start: StartProgram, peer: &Peer) -> Result<Answer, Refusal> {
        // Nothing starts while the kill switch is thrown (ADR 0071), a browser included.
        self.heed_a_stop_written_elsewhere().await;
        self.let_through(&start, Some(peer.scope()))?;
        a_note_that_fits(start.note.as_ref())?;
        // Its views over a link between hosts: its pool's own limits, each within its bounds, or
        // the defaults (#3297).
        let link_frames = match start.link_frames {
            None => purlis_session_protocol::browsing::LinkFrames::DEFAULT,
            Some(given) => given.checked().map_err(|why| Refusal {
                code: session::MALFORMED.into(),
                why,
                data: None,
            })?,
        };
        // Read before the lock: it may read this machine's store.
        let budget = self.inner.browsers.budget();
        let (program, at, place, download) = {
            let mut state = self.state();
            let at = held_at(&state, &start.project, link_of(peer))?;
            let program = match &start.program {
                // A start still downloading its engine holds its id too (#2207).
                Some(id) if state.programs.contains_key(id) || state.downloads.contains_key(id) => {
                    return Err(Refusal {
                        code: session::MALFORMED.into(),
                        why: format!("this host already holds a program {id}"),
                        data: None,
                    });
                }
                Some(id) if !a_plain_name(id) => {
                    return Err(Refusal {
                        code: session::MALFORMED.into(),
                        why: "a program's id is letters, digits, `-` and `_`".into(),
                        data: None,
                    });
                }
                Some(id) => id.clone(),
                None => ulid::Ulid::generate().to_string(),
            };
            let place = PlaceInTheBudget::taken(self, &mut state, budget)?;
            // Its engine's download, told to the windows as it goes and cancelled by one
            // (#2207): its id taken under the same hold as the check above.
            let download = {
                let telling = self.clone();
                let of = program.clone();
                crate::browsers::Download::telling(Arc::new(move |done, total| {
                    telling.tell(&Pushed::EngineDownload {
                        program: of.clone(),
                        done,
                        total,
                    });
                }))
            };
            state.downloads.insert(program.clone(), download.clone());
            (program, at, place, download)
        };
        // Starting an engine forks and waits for it to answer: off the runtime.
        let hosting = self.clone();
        let named = program.clone();
        let reach = start.reach.clone();
        let kept = start.kept.clone();
        let started = tokio::task::spawn_blocking(move || {
            let data = hosting
                .inner
                .browsers
                .data_folders()
                .map_err(crate::browsers::NotStarted::Failed)?
                .join(&named);
            let started =
                hosting
                    .inner
                    .browsers
                    .start(&data, reach.as_ref(), kept.as_ref(), &download);
            hosting.state().downloads.remove(&named);
            match started {
                Ok(screen) => Ok((screen, data)),
                Err(why) => {
                    let _ = std::fs::remove_dir_all(&data);
                    Err(why)
                }
            }
        })
        .await
        .map_err(|why| not_started(why.to_string()))
        .and_then(|started| started.map_err(browser_not_started));
        let (screen, data) = started?;
        let (columns, rows) = screen.size();
        // The host's own act that ends it, for the line its end leaves in the host's log
        // (#2745); a browser's end leaves nothing in the event log.
        let stopping: Arc<Mutex<Option<Stopped>>> = Arc::default();
        let running: Arc<dyn Running> = Arc::new(Browser::held_over_links_to(
            screen,
            program.clone(),
            Arc::clone(&stopping),
            link_frames,
        ));
        let process = running.process();
        let mut state = self.state();
        // The host is ending every program as it stops (#6700): this browser is ended at once.
        if state.ending_all {
            drop(state);
            let ending = Arc::clone(&running);
            off_the_runtime(move || ending.stop());
            let _ = std::fs::remove_dir_all(&data);
            return Err(not_started(STOPPING.into()));
        }
        let opened_by = opened_by(&state, peer);
        // From here it counts as running: its place is given back in the same step.
        place.started(&mut state);
        state.programs.insert(
            program.clone(),
            Hosted {
                taken_back: false,
                kind: ProgramKind::Browser,
                at,
                number: 0,
                run: start.run.clone(),
                resumes: None,
                running: Arc::clone(&running),
                typing: Arc::default(),
                size: Size { columns, rows },
                process,
                // A browser writes no project's files: its project's saver does not wait for it.
                cwd: None,
                since: Instant::now(),
                // No chat's: `open_chats_of` answers no browser.
                named: false,
                ended: false,
                exit: None,
                stopping,
                end_kept: None,
                // An engine the host starts outside every chat's sandbox, its reach its own
                // proxy's: no chat's run.
                sandbox: session::RunSandbox::Off,
                note: start.note.clone(),
                logins: Arc::new(Mutex::new(
                    start
                        .kept
                        .iter()
                        .map(|kept| kept.identity.clone())
                        .collect(),
                )),
                opened_by,
                profile: None,
                harness: None,
                // A browser lives as its chat's window keeps it (#2025), never by this word.
                ends_with_its_window: false,
                // A browser has no prompts of a chat's to digest, nor skills, nor sandbox.
                prompt_key: None,
                armed_skills: None,
                skills_not_there: None,
                pools_held: None,
                start_policy: None,
                #[cfg(target_os = "linux")]
                begun: None,
            },
        );
        drop(state);
        let hosting = self.clone();
        let ended = program.clone();
        let run = start.run.clone();
        running.when_it_ends(Box::new(move |exit| {
            if let Some(hosted) = hosting.state().programs.get_mut(&ended) {
                hosted.ended = true;
                hosted.exit = Some(exit.clone());
            }
            // A fresh browser keeps nothing once it has ended.
            let _ = std::fs::remove_dir_all(&data);
            hosting.tell(&Pushed::Ended {
                program: ended,
                run,
                exit,
            });
        }));
        Ok(Answer::ProgramStarted {
            program,
            number: None,
            process,
            confined: None,
            sandbox: Some(session::RunSandbox::Off),
            prompt_key: None,
            armed_skills: None,
            skills_not_there: None,
        })
    }

    /// One act of browser `program`'s (#2013), carried out off the runtime, since it waits on
    /// the engine: what the browser answered, or its driver's refusal in its words.
    async fn browse(
        &self,
        program: &str,
        call_id: String,
        act: purlis_session_protocol::browsing::Act,
        reach: Option<purlis_session_protocol::browsing::BrowserReach>,
    ) -> Result<Answer, Refusal> {
        let running = self.running(program)?;
        let project = self
            .state()
            .programs
            .get(program)
            .map(|hosted| hosted.at.path.clone())
            .ok_or_else(|| no_such_program(program))?;
        // A folder an act names is one of the browser's own project's (#2020): the window
        // names a chat's, which is in its project, and nothing outside it is read or written.
        if let Some(folder) = folder_named(&act) {
            in_its_project(Path::new(folder), &project).map_err(|why| Refusal {
                code: session::MALFORMED.into(),
                why,
                data: None,
            })?;
        }
        tokio::task::spawn_blocking(move || {
            // What it reaches is what the window says now, before the act (#2018).
            if let Some(reach) = &reach {
                running
                    .reach_now(reach)
                    .map_err(crate::browsers::NotActed::Refused)?;
            }
            running.act(&call_id, act, &project)
        })
        .await
        .map_err(|why| not_started(why.to_string()))?
        .map(|browsed| Answer::Browsed(Box::new(browsed)))
        .map_err(not_acted)
    }

    /// purlis performs `login` in browser `program` (#2016), off the runtime: it waits on the
    /// page.
    async fn log_in(
        &self,
        program: &str,
        login: purlis_session_protocol::browsing::LogIn,
    ) -> Result<Answer, Refusal> {
        let running = self.running(program)?;
        // Recorded before it is tried, whatever it comes to: a login that timed out may have
        // signed the browser in all the same (#2025).
        if let Some(hosted) = self.state().programs.get(program) {
            let identity = login
                .identity
                .clone()
                .or_else(|| login.keep.as_ref().map(|kept| kept.identity.clone()))
                .unwrap_or_default();
            let mut logins = hosted
                .logins
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if !logins.contains(&identity) {
                logins.push(identity);
            }
        }
        tokio::task::spawn_blocking(move || running.log_in(login))
            .await
            .map_err(|why| not_started(why.to_string()))?
            .map(|browsed| Answer::Browsed(Box::new(browsed)))
            .map_err(not_acted)
    }

    /// purlis puts a secret into a field of browser `program` (#5115), off the runtime.
    async fn fill_secret(
        &self,
        program: &str,
        fill: purlis_session_protocol::browsing::FillSecret,
    ) -> Result<Answer, Refusal> {
        let running = self.running(program)?;
        tokio::task::spawn_blocking(move || running.fill_secret(fill))
            .await
            .map_err(|why| not_started(why.to_string()))?
            .map(|browsed| Answer::Browsed(Box::new(browsed)))
            .map_err(not_acted)
    }

    /// One of the person's commands on browser `program` (#2014), carried out off the runtime.
    async fn driving(
        &self,
        program: &str,
        command: impl FnOnce(&dyn Running) -> Result<Answer, Refusal> + Send + 'static,
    ) -> Result<Answer, Refusal> {
        let running = self.running(program)?;
        tokio::task::spawn_blocking(move || command(&*running))
            .await
            .map_err(|why| not_started(why.to_string()))?
    }

    async fn attach(
        &self,
        program: &str,
        kind: ViewKind,
        shown: Shown,
        peer: &Peer,
    ) -> Result<Answer, Refusal> {
        let Shown {
            role,
            rate,
            history,
        } = shown;
        let (source, size, older) = {
            let state = self.state();
            let hosted = state
                .programs
                .get(program)
                .ok_or_else(|| no_such_program(program))?;
            let reads = crate::browsers::Reads::of(peer.version(), peer.scope());
            let paged = history
                .filter(|_| kind == ViewKind::Terminal)
                .and_then(|history| hosted.running.paged_view(history));
            let (source, older) = match paged {
                Some((source, older)) => (source, Some(older)),
                None => (
                    hosted
                        .running
                        .view(kind, role, rate, reads)
                        .ok_or_else(|| Refusal {
                            code: session::MALFORMED.into(),
                            why: format!("program {program} has no view of that kind"),
                            data: None,
                        })?,
                    None,
                ),
            };
            let size = match hosted.running.view_size_of(kind) {
                Some((columns, rows)) => Size { columns, rows },
                None => hosted.size,
            };
            (source, size, older)
        };
        let view = peer.views().open(source).await.map_err(|why| Refusal {
            code: session::NOT_STARTED.into(),
            why: format!("the view could not be opened: {why}"),
            data: None,
        })?;
        Ok(Answer::Attached(Attached {
            view: view.0,
            cols: size.columns,
            rows: size.rows,
            kind: Some(kind),
            // Counted by the attach the view just opened with, from the snapshot it drew.
            older: older.map(|older| older.lines()),
        }))
    }

    /// **`note` is the window's note of `program` from now on** (1.39, #2025): kept, never read,
    /// and answered with the program to a window that comes back. One past its bound is refused
    /// and the one before is kept.
    fn note_program(
        &self,
        program: &str,
        note: session::ProgramNote,
        peer: &Peer,
    ) -> Result<Answer, Refusal> {
        a_note_that_fits(Some(&note))?;
        let mut state = self.state();
        // Only of a program in a project the link holds.
        let at = state
            .programs
            .get(program)
            .map(|hosted| hosted.at.clone())
            .ok_or_else(|| no_such_program(program))?;
        if !state
            .projects
            .get(&at)
            .is_some_and(|held| held.links.contains_key(&link_of(peer)))
        {
            return Err(no_such_program(program));
        }
        if let Some(hosted) = state.programs.get_mut(program) {
            hosted.note = Some(note);
        }
        drop(state);
        self.keep_it_again(program);
        Ok(Answer::Done)
    }

    /// **Who holds the machine's build slots, and who waits** (1.112, #9561): the pool its hook
    /// channels share, each build's project, and its chat's number, named only where the link
    /// that asks holds it, so no window learns either of a project it does not hold. Counts and
    /// labels only: a label is one of a closed set. A link between hosts is refused: the slots
    /// are this machine's own, and a runner's chats are no window's to list here.
    fn build_slots(&self, peer: &Peer) -> Result<Answer, Refusal> {
        if peer.scope() == Scope::RemoteLink {
            return Err(Refusal {
                code: session::NOT_ALLOWED.into(),
                why: "the build slots are answered only to a window on this machine".into(),
                data: None,
            });
        }
        let Some(mut slots) = self.inner.hear.build_slots() else {
            return Ok(Answer::BuildSlots(session::BuildSlots {
                slots: 0,
                width: 0,
                builds: Vec::new(),
            }));
        };
        let state = self.state();
        let link = link_of(peer);
        for build in &mut slots.builds {
            build.project = build
                .project
                .take()
                .filter(|project| held_by(&state, project, link).is_some());
            // Nor the number of a chat in a project the link does not hold.
            if build.project.is_none() {
                build.chat = None;
            }
        }
        Ok(Answer::BuildSlots(slots))
    }

    /// **Who is open in `project`** (1.104, H1.1): each chat program it has that no client has
    /// closed, running or ended, as held on this link and opened for the window that asks, by
    /// number. A browser is no chat. Its id only where its start named it, so a minted one is
    /// matched to no claim. A link between hosts that named no window is refused: it could be
    /// answered no chat, which would read as nobody open rather than as not known. So is a
    /// chat standing in a folder whose path is not UTF-8: it is never sent as another path.
    fn open_chats_of(&self, project: &str, peer: &Peer) -> Result<Answer, Refusal> {
        let state = self.state();
        let at = held_by(&state, project, link_of(peer))
            .cloned()
            .ok_or_else(|| no_such_project(project))?;
        let asked_for = opened_by(&state, peer);
        if asked_for == OpenedBy::Relayed(None) {
            return Err(Refusal {
                code: session::NOT_ALLOWED.into(),
                why: "who is open is answered only to a window, and this link named none".into(),
                data: None,
            });
        }
        let mut chats: Vec<session::OpenChat> = state
            .programs
            .iter()
            .filter(|(_, hosted)| {
                hosted.at == at
                    && hosted.kind != ProgramKind::Browser
                    && !is_a_probe(hosted.kind)
                    && (asked_for == OpenedBy::ThisHost || hosted.opened_by == asked_for)
            })
            .map(|(id, hosted)| {
                // Sent as it is, or not at all: a path sent as some other path would leave the
                // folder it stands in judged as one no chat stands in.
                let cwd = match &hosted.cwd {
                    Some(cwd) => Some(cwd.to_str().map(str::to_owned).ok_or_else(|| Refusal {
                        code: session::NOT_ALLOWED.into(),
                        why: format!(
                            "chat {} stands in a folder whose path is not UTF-8, which this \
                             protocol cannot name: who is open is not answered",
                            hosted.number
                        ),
                        data: None,
                    })?),
                    None => None,
                };
                Ok(session::OpenChat {
                    chat: hosted.named.then(|| id.clone()),
                    number: hosted.number,
                    cwd,
                    ended: hosted.ended,
                })
            })
            .collect::<Result<_, Refusal>>()?;
        chats.sort_by_key(|chat| chat.number);
        Ok(Answer::OpenChats(chats))
    }

    /// Every harness and shell `project` still has, running or ended, at the place the link
    /// `peer` came on holds it, which it must (#2006): what a window that comes back takes back,
    /// each with the place of the confinement it runs in. Each confinement it answers is named to
    /// that link (#2444), which may act on it and hear it from then on. Its browsers too, to a
    /// link of 1.39 or later (#2025), each with who drives it; and each program with the note
    /// the window keeps of it here. A link between hosts is answered only what was opened for the
    /// window it named, and nothing where it named none (#4271).
    fn programs_of(&self, project: &str, peer: &Peer) -> Result<Answer, Refusal> {
        let knows_browsers = peer.version() >= session::KNOWS_BROWSERS_TAKEN_BACK;
        let mut state = self.state();
        let at = held_by(&state, project, link_of(peer))
            .cloned()
            .ok_or_else(|| no_such_project(project))?;
        let asked_for = opened_by(&state, peer);
        let answers_it = |hosted: &Hosted| match &asked_for {
            OpenedBy::ThisHost => true,
            OpenedBy::Relayed(None) => false,
            OpenedBy::Relayed(Some(_)) => hosted.opened_by == asked_for,
        };
        // Only the sandbox `take_back` names that window: one composed for a start that named
        // none to its link stays unnamed, its chat answered without it.
        let names_it = |held: &Confinement| match &asked_for {
            OpenedBy::ThisHost => true,
            OpenedBy::Relayed(window) => window.is_some() && held.window == *window,
        };
        let mut programs: Vec<HeldProgram> = state
            .programs
            .iter()
            .filter(|(_, hosted)| {
                hosted.at == at
                    && !is_a_probe(hosted.kind)
                    && (knows_browsers || hosted.kind != ProgramKind::Browser)
                    && answers_it(hosted)
            })
            .map(|(id, hosted)| HeldProgram {
                program: id.clone(),
                kind: hosted.kind,
                number: hosted.number,
                process: (!hosted.ended).then_some(hosted.process).flatten(),
                run: hosted.run.clone(),
                exit: hosted.exit.clone(),
                confined: state
                    .confinements
                    .iter()
                    .find(|(_, held)| held.owner == Owner::Program(id.clone()) && names_it(held))
                    .map(|(confinement, held)| Confined {
                        confinement: confinement.clone(),
                        ..held.confining.confined()
                    }),
                plan: state
                    .confinements
                    .values()
                    .find(|held| held.owner == Owner::Program(id.clone()) && names_it(held))
                    .map(|held| held.plan.clone()),
                sandbox: Some(hosted.sandbox.clone()),
                cols: hosted.size.columns,
                rows: hosted.size.rows,
                driver: hosted.running.driver().filter(|_| knows_browsers),
                note: hosted.note.clone().filter(|_| knows_browsers),
                logins: if knows_browsers {
                    hosted
                        .logins
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .clone()
                } else {
                    Vec::new()
                },
                prompt_key: hosted.prompt_key.clone(),
                armed_skills: hosted.armed_skills.clone(),
                skills_not_there: hosted.skills_not_there.clone(),
                pools_held: hosted.pools_held.clone(),
                start_policy: hosted.start_policy.clone(),
            })
            .collect();
        programs.sort_by(|a, b| (a.number, &a.program).cmp(&(b.number, &b.program)));
        // Each confinement answered is named to the window taking its chat back (#2444).
        for confined in programs
            .iter()
            .filter_map(|program| program.confined.as_ref())
        {
            if let Some(held) = state.confinements.get_mut(&confined.confinement) {
                held.named_to.insert(link_of(peer));
            }
        }
        Ok(Answer::Programs(programs))
    }

    /// **What the start that was to begin `run` came to** (1.135, #10845), for the window that
    /// sent it, with this host's own name. A program of that run this host holds counts too, one
    /// taken back from the host before it among them.
    fn start_came_to(&self, project: &str, run: &str, peer: &Peer) -> Result<Answer, Refusal> {
        let mut state = self.state();
        let at = held_by(&state, project, link_of(peer))
            .cloned()
            .ok_or_else(|| no_such_project(project))?;
        let asked_for = opened_by(&state, peer);
        let held = state
            .programs
            .values()
            .find(|hosted| {
                hosted.at == at
                    && hosted.run.as_deref() == Some(run)
                    && hosted.opened_by == asked_for
            })
            .map(|hosted| hosted.sandbox.clone());
        let came_to = state.starts_seen.came_to(run, project, &asked_for, held);
        Ok(Answer::StartCameTo {
            host: state.starts_seen.host().to_owned(),
            came_to,
        })
    }

    /// **What opens streams toward the window `peer`'s start is for**, asked at each stream:
    /// the links that window has now, newest first, then the start's own. A link between hosts
    /// is renewed ahead of its limit and made again when it drops, and a runner's chat outlives
    /// both (#9702). Only a link that named the same window (`take_back`) is ever among them.
    #[cfg(unix)]
    fn links_to_the_window_of(&self, peer: &Peer) -> LinksToTheWindow {
        let window = relayed_for(&self.state(), peer);
        self.links_to_window(window, Some(peer.opener().downgrade()))
    }

    /// [`Self::links_to_the_window_of`], by the window's name: the links it has at each stream,
    /// and then `started_on`, where the start came to this host.
    #[cfg(unix)]
    fn links_to_window(
        &self,
        window: Option<String>,
        started_on: Option<purlis_session_protocol::link::WeakOpener>,
    ) -> LinksToTheWindow {
        // Weak: the chat's doors, which the host holds, keep this.
        let inner = Arc::downgrade(&self.inner);
        Arc::new(move || {
            let mut openers = Vec::new();
            if let Some(inner) = inner.upgrade() {
                let hosting = Hosting { inner };
                let state = hosting.state();
                let mut links = links_of_window(&state, window.as_deref());
                links.sort_unstable_by(|one, other| other.cmp(one));
                openers.extend(
                    links
                        .iter()
                        .filter_map(|link| state.openers.get(link)?.upgrade()),
                );
            }
            openers.extend(started_on.as_ref().and_then(|link| link.upgrade()));
            openers
        })
    }

    /// **`peer`'s link is `window`'s** (#2511, ruled 2026-10-17): the relaying host names the
    /// window on each link it makes for it, and the host names this link each confinement of a
    /// chat that window started here over the links before, made or composed for them, and
    /// answers with their ids, and one a link of that window made that nothing runs in yet, while
    /// that link lasts (#2624). It names no other: not one the host's own window made, nor one
    /// made or composed for another window's link. A link that named another window is refused.
    fn take_back(&self, window: String, peer: &Peer) -> Result<Answer, Refusal> {
        let link = link_of(peer);
        let mut state = self.state();
        match state.relayed_for.get(&link) {
            Some(named) if *named != window => {
                return Err(Refusal {
                    code: session::MALFORMED.into(),
                    why: format!("this link is window {named}'s, so it is not window {window}'s"),
                    data: None,
                });
            }
            Some(_) => {}
            None => {
                state.relayed_for.insert(link, window.clone());
            }
        }
        #[cfg(unix)]
        state.openers.insert(link, peer.opener().downgrade());
        let mut taken: Vec<String> = Vec::new();
        let relayed_for = state.relayed_for.clone();
        for (id, held) in &mut state.confinements {
            if held.window.as_deref() != Some(window.as_str()) {
                continue;
            }
            // A chat's, or one a link of this window made that nothing runs in yet (#2624).
            let its_windows = match &held.owner {
                Owner::Program(_) => true,
                Owner::Link(made_by) => relayed_for.get(made_by) == Some(&window),
            };
            if its_windows {
                held.named_to.insert(link);
                taken.push(id.clone());
            }
        }
        taken.sort();
        // Each port withdrawn as its last link ended is given back, as the person gave it
        // (#2625).
        let giving: Vec<String> = taken
            .iter()
            .filter(|id| {
                state
                    .confinements
                    .get(*id)
                    .is_some_and(|held| !held.unheld.is_empty())
            })
            .cloned()
            .collect();
        drop(state);
        if !giving.is_empty() {
            let weak = Arc::downgrade(&self.inner);
            off_the_runtime(move || {
                for id in giving {
                    give_back(&weak, &id);
                }
            });
        }
        Ok(Answer::TakenBack {
            confinements: taken,
        })
    }

    /// The window quit (#2006, ADR 0068 §2): every program ends as a quit would, all at once,
    /// and the answer comes once they are gone; then whoever serves this host stops
    /// ([`Self::until_it_quits`]).
    async fn quit(&self) -> Answer {
        let hosting = self.clone();
        let _ = tokio::task::spawn_blocking(move || hosting.end_all()).await;
        self.inner.quit.send_replace(true);
        Answer::Done
    }

    /// **A window of another build asks this host to make way for one of its own** (`stand_down`,
    /// 1.128, #10478). Decided under the one hold every start is listed by, and from then on none
    /// is ([`State::ending_all`]), so no chat is ended by it: with any program here, any link
    /// holding a project or any project being saved, it refuses and nothing changes. A program
    /// that ended is still here until a window has read how, so it keeps the host too. A project
    /// whose window went is saved here until its grace period passes, and a save may be under way.
    fn stand_down(&self) -> Result<Answer, Refusal> {
        let goes_on = |why: &str| {
            Err(Refusal {
                code: session::IN_USE.into(),
                why: why.into(),
                data: None,
            })
        };
        if self.inner.makes_way.get().is_none() {
            return goes_on("this session host is one a person runs, so only they stop it");
        }
        {
            let mut state = self.state();
            let needed = !state.programs.is_empty()
                || !state.starting.is_empty()
                || state.browsers_starting > 0
                || !state.saving.is_empty()
                || state.projects.values().any(Held::is_held);
            if needed {
                return goes_on(
                    "chats or a project are still open in this session host, so it goes on",
                );
            }
            state.ending_all = true;
        }
        crate::say("a window of another build of purlis takes this host's place, so it stops");
        self.inner.quit.send_replace(true);
        Ok(Answer::Done)
    }

    /// This host makes way for a window of another build that asks ([`Self::stand_down`]): one a
    /// window or its service manager starts, and so starts again. One a person runs never does.
    pub fn making_way(self) -> Hosting {
        let _ = self.inner.makes_way.set(());
        self
    }

    /// **This host is `build`** (#10478): what it says to each client as they agree on a version,
    /// and holds each window's to. Set once, as the binary builds its host; a second is let go of.
    /// A host given none says none.
    pub fn built_as(self, build: Build) -> Hosting {
        let _ = self.inner.build.set(build);
        self
    }

    /// What this host answers a client's hello with: every version it speaks, and its build.
    pub(crate) fn speaks(&self) -> Speaks {
        match self.inner.build.get() {
            Some(build) => session::speaks().of_build(build.clone()),
            None => session::speaks(),
        }
    }

    /// Says in this host's log that a window of another build linked, once for each build it
    /// meets in a row: a window opens a link for each project.
    pub(crate) fn meets_a_window_of(&self, theirs: Option<&Build>) {
        let Some(ours) = self.inner.build.get() else {
            return;
        };
        let mut met = self
            .inner
            .met
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let now = Some(theirs.cloned());
        if *met == now {
            return;
        }
        *met = now;
        match theirs {
            Some(theirs) if theirs == ours => {}
            Some(theirs) => crate::say(&format!(
                "a window of another build linked: it is {theirs}, and this host is {ours}"
            )),
            None => crate::say(&format!(
                "a window too old to say its build linked, and this host is {ours}"
            )),
        }
    }

    /// Resolves once the window has quit: the host stops serving.
    pub async fn until_it_quits(&self) {
        let mut quit = self.inner.quit.subscribe();
        let _ = quit.wait_for(|quit| *quit).await;
    }

    fn resize(&self, program: &str, size: Size) -> Result<Answer, Refusal> {
        let size = size.at_least_min();
        let running = {
            let mut state = self.state();
            let hosted = state
                .programs
                .get_mut(program)
                .ok_or_else(|| no_such_program(program))?;
            hosted.size = size;
            Arc::clone(&hosted.running)
        };
        running.resize(size).map_err(not_started)?;
        Ok(Answer::Done)
    }

    /// Notes what `program` has started outside its group so far (1.80, #5806). The listing
    /// runs a process on macOS, so off the runtime, and **answered as it begins**: `ps` on a
    /// loaded machine can take seconds, and the program's lane must not wait on it (#6437), or a
    /// close sent after it does. Nothing after it needs it done: a stop or a close lists the
    /// strays again as it ends the program, and a listing that finds the program ended ends what
    /// it found itself.
    fn note_strays(&self, program: &str) -> Result<Answer, Refusal> {
        let running = self.running(program)?;
        tokio::task::spawn_blocking(move || running.note_strays());
        Ok(Answer::Done)
    }

    /// Holds `program` still, or lets it go on (1.85, #6015). Off the runtime: a hold takes the
    /// lock a program's end holds while it hangs up and reaps, and this host's runtime is one
    /// thread, which a hold waiting there would take from every link (#6437). Answered once it
    /// is done, so a stop after it keeps its order.
    async fn hold_still(&self, program: &str, still: bool) -> Result<Answer, Refusal> {
        let running = self.running(program)?;
        tokio::task::spawn_blocking(move || running.hold(still))
            .await
            .map_err(|why| not_started(why.to_string()))?;
        Ok(Answer::Done)
    }

    async fn stop(&self, program: &str) -> Result<Answer, Refusal> {
        let (running, ending) = {
            let state = self.state();
            let hosted = state
                .programs
                .get(program)
                .ok_or_else(|| no_such_program(program))?;
            stopping_by(&hosted.stopping, Stopped::Operator);
            let ending = at_home::ClosedRun::of(program, hosted);
            (Arc::clone(&hosted.running), ending)
        };
        self.are_no_more_to_run(vec![ending]).await;
        let _ = tokio::task::spawn_blocking(move || running.stop()).await;
        Ok(Answer::Done)
    }

    /// **Ends `program` as a hibernation** (#7630): its end is marked the host's lowest act
    /// ([`Stopped::Hibernated`]) first, so any other act racing it wins, and the program is
    /// stopped off the runtime. **Then its engine is dropped**: it is forgotten as a close
    /// forgets it, unless a close already did, which leaves that close's end. Answered once it
    /// has ended.
    async fn hibernate(&self, program: &str) -> Result<Answer, Refusal> {
        let (running, ending) = {
            let state = self.state();
            let hosted = state
                .programs
                .get(program)
                .ok_or_else(|| no_such_program(program))?;
            stopping_by(&hosted.stopping, Stopped::Hibernated);
            let ending = at_home::ClosedRun::of(program, hosted);
            (Arc::clone(&hosted.running), ending)
        };
        self.are_no_more_to_run(vec![ending]).await;
        let _ = tokio::task::spawn_blocking(move || running.stop()).await;
        let (hosted, confinements) = {
            let mut state = self.state();
            let Some(hosted) = state.programs.remove(program) else {
                // A close forgot it while it ended: that end stands.
                return Ok(Answer::Done);
            };
            state.closed.extend(hosted.process);
            let confinements = take_confinements(&mut state, |owner| {
                *owner == Owner::Program(program.to_owned())
            });
            (hosted, confinements)
        };
        // A line for it is not read from now on: one that came after the intent belongs to
        // the run that ended, and is dropped.
        if let Some(channel) = self.channel(&hosted.at) {
            channel.forget(hosted.number);
        }
        let _ = tokio::task::spawn_blocking(move || {
            drop(hosted);
            drop(confinements);
        })
        .await;
        Ok(Answer::Done)
    }

    /// Deals the next number in held `project`, at the place `peer`'s link holds it (#2000): it
    /// only rises, so no chat there has had it. One this host is the home of keeps it (#10618).
    async fn deal(&self, project: &str, peer: &Peer) -> Result<Answer, Refusal> {
        let home = self.knows_its_numbers(project, Some(peer)).await?;
        let number = {
            let mut state = self.state();
            let at = held_at(&state, project, link_of(peer))?;
            at_home::still_knows_its_numbers(&state, &at, home.as_ref())?;
            let dealt = state.dealt.entry(at).or_default();
            *dealt = dealt
                .checked_add(1)
                .ok_or_else(|| no_number_left(project))?;
            *dealt
        };
        if let Some(home) = &home {
            self.keeps_its_number(home, number, None).await?;
        }
        Ok(Answer::Dealt { number })
    }

    /// The numbers up to `dealt` went out in held `project`, at the place `peer`'s link holds
    /// it, before: none of them is dealt again.
    fn dealt_already(&self, project: &str, dealt: u32, peer: &Peer) -> Result<Answer, Refusal> {
        let mut state = self.state();
        let at = held_at(&state, project, link_of(peer))?;
        let was = state.dealt.entry(at).or_default();
        *was = (*was).max(dealt);
        Ok(Answer::Done)
    }

    /// **Undo a turn of a chat this host runs** (1.78, #5427): in a project it keeps itself, by
    /// the project's hook channel, which hears its chats and keeps their turns and board, so the
    /// undo is under this host's own idle check. A project with no channel records no turn.
    async fn undo_turn(
        &self,
        project: &str,
        turn: crate::hearing::TurnToUndo,
        peer: &Peer,
    ) -> Result<Answer, Refusal> {
        self.kept_project_held(project, peer)?;
        let channel = self
            .held_channel(project, peer)?
            .ok_or_else(records_no_turns)?;
        tokio::task::spawn_blocking(move || channel.undo_turn(&turn))
            .await
            .map_err(|why| Refusal {
                code: session::NOT_STARTED.into(),
                why: format!("the undo did not finish: {why}"),
                data: None,
            })?
    }

    /// **A file chat `program` printed, read for the window** (1.93, #6387): from the
    /// program's own folder, in the project it runs in, which the asking link must hold. The
    /// binary reads it ([`crate::code::Code::read_file`]), off the runtime.
    async fn read_file(
        &self,
        program: &str,
        path: String,
        reach: session::FileReach,
        at: Option<u64>,
        peer: &Peer,
    ) -> Result<Answer, Refusal> {
        let (project, cwd) = {
            let state = self.state();
            let hosted = state
                .programs
                .get(program)
                .ok_or_else(|| no_such_program(program))?;
            if held_by(&state, &hosted.at.project, link_of(peer)).is_none() {
                return Err(no_such_program(program));
            }
            (hosted.at.path.clone(), hosted.cwd.clone())
        };
        let code = self.code();
        let read = tokio::task::spawn_blocking(move || {
            code.read_file(&project, cwd.as_deref(), &path, reach, at)
        })
        .await
        .map_err(|why| Refusal {
            code: session::NOT_STARTED.into(),
            why: format!("the read did not finish: {why}"),
            data: None,
        })??;
        Ok(Answer::File(Box::new(said_to(read, peer.version()))))
    }

    /// The hook channel of `project`, where it has one, for the link `peer` came on, which must
    /// hold the project.
    fn held_channel(
        &self,
        project: &str,
        peer: &Peer,
    ) -> Result<Option<Arc<dyn Channel>>, Refusal> {
        let state = self.state();
        let at = held_by(&state, project, link_of(peer)).ok_or_else(|| no_such_project(project))?;
        Ok(state.projects.get(at).and_then(|held| held.channel.clone()))
    }

    /// The window's reply to line `heard` of `project`'s hooks, from a link that holds it.
    fn reply_heard(
        &self,
        project: &str,
        heard: u64,
        reply: serde_json::Value,
        peer: &Peer,
    ) -> Result<Answer, Refusal> {
        if let Some(channel) = self.held_channel(project, peer)? {
            channel.replied(heard, reply);
        }
        Ok(Answer::Done)
    }

    /// Forgets `program` at once, so its number is free when this answers, and ends it off the
    /// runtime; its views end with its output. Answers the run it found.
    fn close(&self, program: &str) -> Result<at_home::ClosedRun, Refusal> {
        let found = |at: &HeldAt, run: &Option<String>| at_home::ClosedRun {
            at: at.clone(),
            chat: program.to_owned(),
            run: run.clone(),
        };
        let (hosted, leaves, confinements) = {
            let mut state = self.state();
            let Some(hosted) = state.programs.remove(program) else {
                let left = state.not_taken_back.remove(program);
                drop(state);
                // One an earlier host ran, or one hibernated, is over too (#10748).
                self.note_closed(program);
                if let Some(left) = &left {
                    let run = left.run.clone();
                    self.its_chat_is_over(left.at.clone(), left.number, program, run, || {});
                }
                // One the last host left and this one settled is closed too (#10514): what it
                // recorded of its turns goes with it.
                let left = left.ok_or_else(|| no_such_program(program))?;
                if let Some(channel) = self.channel(&left.at) {
                    channel.closed_after_its_host(left.number, program, &left.folder);
                }
                return Ok(found(&left.at, &left.run));
            };
            stopping_by(&hosted.stopping, Stopped::Closed);
            state.closed.extend(hosted.process);
            // Under the lock, so it is never neither listed nor leaving (#10328).
            let leaves = self.is_leaving(&hosted);
            let confinements = take_confinements(&mut state, |owner| {
                *owner == Owner::Program(program.to_owned())
            });
            (hosted, leaves, confinements)
        };
        self.note_closed(program);
        // A line for it is not read from now on.
        if !is_a_probe(hosted.kind)
            && let Some(channel) = self.channel(&hosted.at)
        {
            channel.forget(hosted.number);
        }
        let (at, run) = (hosted.at.clone(), hosted.run.clone());
        let closed = found(&at, &run);
        let (hosting, ending) = (self.clone(), closed.clone());
        self.its_chat_is_over(at, hosted.number, program, run, move || {
            hosting.is_no_more_to_run(vec![ending]);
            hosted.running.stop();
            drop(hosted);
            drop(confinements);
            drop(leaves);
        });
        Ok(closed)
    }

    /// **Ends every program that ends with its window** (1.42, #3274), as a quit would end it:
    /// forgotten at once, its confinements with it, its end kept as a quit's. Answers once they
    /// are gone, or [`ENDS_WITHIN`] has passed: what the last window's going does before
    /// anything of it is kept for the grace period.
    async fn end_what_ends_with_its_window(&self) {
        let (hosted, confinements) = {
            let mut state = self.state();
            let ids: Vec<String> = state
                .programs
                .iter()
                .filter(|(_, hosted)| hosted.ends_with_its_window)
                .map(|(id, _)| id.clone())
                .collect();
            if ids.is_empty() {
                return;
            }
            take_as_a_quit(&mut state, &ids)
        };
        for one in &hosted {
            if let Some(channel) = self.channel(&one.at) {
                channel.forget(one.number);
            }
        }
        let _ = tokio::task::spawn_blocking(move || {
            stop_together(
                hosted
                    .iter()
                    .map(|hosted| Arc::clone(&hosted.running))
                    .collect(),
                Instant::now() + ENDS_WITHIN,
            );
            drop(confinements);
            drop(hosted);
        })
        .await;
    }

    /// Has `program` kept as it is now for the next host, where this host's programs outlive it
    /// (#10269), off the runtime.
    fn keep_it_again(&self, program: &str) {
        #[cfg(target_os = "linux")]
        if self.keeps_programs() {
            let (hosting, program) = (self.clone(), program.to_owned());
            off_the_runtime(move || hosting.keep_as_it_is_now(&program));
        }
        #[cfg(not(target_os = "linux"))]
        let _ = program;
    }

    /// [`Self::keep_it_again`], for the program that runs in `confinement`.
    fn keep_what_runs_in(&self, confinement: &str) {
        if let Some(program) = self.runs_in(confinement) {
            self.keep_it_again(&program);
        }
    }

    /// [`Self::keep_what_runs_in`], returning once it is kept.
    async fn what_runs_in_is_kept(&self, confinement: &str) {
        #[cfg(target_os = "linux")]
        if self.keeps_programs()
            && let Some(program) = self.runs_in(confinement)
        {
            let hosting = self.clone();
            let kept =
                tokio::task::spawn_blocking(move || hosting.keep_as_it_is_now(&program)).await;
            if let Err(why) = kept {
                crate::say(&format!(
                    "what changed in confinement {confinement} was not kept: {why}"
                ));
            }
        }
        #[cfg(not(target_os = "linux"))]
        let _ = confinement;
    }

    /// The program that runs in `confinement`, where one does.
    fn runs_in(&self, confinement: &str) -> Option<String> {
        match &self.state().confinements.get(confinement)?.owner {
            Owner::Program(program) => Some(program.clone()),
            Owner::Link(_) => None,
        }
    }

    /// Ends the confinements `program` runs in, off the runtime.
    fn end_confinements_of(&self, program: &str) {
        let ending = take_confinements(&mut self.state(), |owner| {
            *owner == Owner::Program(program.to_owned())
        });
        end_off_the_runtime(ending);
    }

    /// Starts the confinement the window planned (#1999), in a project the host holds, as the
    /// link `peer` came on's until a start names it.
    async fn confine(&self, confine: session::Confine, peer: &Peer) -> Result<Answer, Refusal> {
        let id = confine.confinement.clone();
        let confine_project = confine.project.clone();
        let plan = confine.plan.clone();
        let (asks, lifted) = (confine.asks, confine.lifted.clone());
        let path = {
            let state = self.state();
            if state.confinements.contains_key(&id) {
                return Err(already_confined(&id));
            }
            held_at(&state, &confine.project, link_of(peer))?.path
        };
        let project_path = path.clone();
        let (tell, askable) = self.heard_as(&id);
        let hosting = self.clone();
        // A plan from any link but this machine's window was made on another machine: it is
        // held to this one's own folders and services before anything starts (#2445).
        let planned = if peer.scope() == Scope::LocalUi {
            Planned::Here
        } else {
            Planned::Elsewhere
        };
        let confining = tokio::task::spawn_blocking(move || {
            let confining = ToConfine {
                project_path: &path,
                confine: &confine,
                planned,
                alone: &[],
                again: None,
            };
            if planned == Planned::Elsewhere {
                hosting
                    .inner
                    .confine
                    .fits(&confining)
                    .map_err(not_fitting)?;
            }
            hosting
                .inner
                .confine
                .confine(&confining, tell, askable)
                .map_err(not_started)
        })
        .await
        .map_err(|why| not_started(why.to_string()))??;
        let confining: Arc<dyn Confining> = Arc::from(confining);
        let mut confined = confining.confined();
        confined.confinement = id.clone();
        let project = confine_project;
        {
            // One started meanwhile under the same id keeps it, and this one ends.
            let mut state = self.state();
            if state.confinements.contains_key(&id) {
                drop(state);
                end_off_the_runtime(vec![confining]);
                return Err(already_confined(&id));
            }
            let window = relayed_for(&state, peer);
            // A window's on each of that window's links (#2624), as a chat is (#2511).
            let mut named_to: HashSet<u64> = std::iter::once(link_of(peer)).collect();
            named_to.extend(links_of_window(&state, window.as_deref()));
            state.confinements.insert(
                id.clone(),
                Confinement {
                    project,
                    path: project_path,
                    owner: Owner::Link(link_of(peer)),
                    named_to,
                    confining,
                    plan,
                    asks,
                    lifted,
                    planned,
                    alone: Vec::new(),
                    window,
                    unheld: Vec::new(),
                },
            );
        }
        // Its link ended while it was being started: nobody holds it, and it ends now. Checked
        // after it is kept, so either this or the link's end finds it.
        if peer.has_ended() {
            let ending = take_confinements(&mut self.state(), |owner| {
                *owner == Owner::Link(link_of(peer))
            });
            end_off_the_runtime(ending);
            return Err(not_started(format!(
                "the link that asked for confinement {id} ended before it was started"
            )));
        }
        Ok(Answer::Confined(confined))
    }

    /// What confinement `id`'s proxy tells, pushed to the links that may hear it
    /// ([`hears_its_proxy`]), and whether it may hold a connection while the person is asked,
    /// now.
    fn heard_as(&self, id: &str) -> (crate::confining::Tell, crate::confining::Askable) {
        let weak = Arc::downgrade(&self.inner);
        let tell = {
            let (weak, id) = (Weak::clone(&weak), id.to_owned());
            Arc::new(move |told: SandboxTold| {
                if let Some(inner) = weak.upgrade() {
                    Hosting { inner }.tell(&Pushed::Sandbox {
                        confinement: id.clone(),
                        told,
                    });
                }
            })
        };
        let askable = {
            let id = id.to_owned();
            Arc::new(move || {
                weak.upgrade()
                    .is_some_and(|inner| Hosting { inner }.askable(&id))
            })
        };
        (tell, askable)
    }

    /// Whether confinement `id`'s proxy may hold a connection while the person is asked: a
    /// program runs in it, and a window that may answer it is there to be asked (#2444).
    fn askable(&self, id: &str) -> bool {
        let state = self.state();
        let Some(held) = state.confinements.get(id) else {
            return false;
        };
        matches!(held.owner, Owner::Program(_))
            && state.subscribers.iter().any(|subscriber| {
                !subscriber.told.is_closed() && hears_its_proxy(&state, held, subscriber)
            })
    }

    /// Confinement `id`, for a command from `peer`: one it may not act on is one the host does
    /// not hold (#2444).
    fn confinement(&self, id: &str, peer: &Peer) -> Result<Arc<dyn Confining>, Refusal> {
        let state = self.state();
        state
            .confinements
            .get(id)
            .filter(|held| may_act_on(&state, held, link_of(peer)))
            .map(|held| Arc::clone(&held.confining))
            .ok_or_else(|| no_such_confinement(id))
    }

    /// Ends confinement `id`, whatever runs in it, and answers once it has ended: its proxy
    /// carries nothing by the time the client hears so. One the host does not hold is let go
    /// of already; one `peer` may not act on is refused, and goes on (#2444).
    async fn let_go_of_confinement(&self, id: &str, peer: &Peer) -> Result<Answer, Refusal> {
        let ending = {
            let mut state = self.state();
            match state.confinements.get(id) {
                None => return Ok(Answer::Done),
                Some(held) if !may_act_on(&state, held, link_of(peer)) => {
                    return Err(no_such_confinement(id));
                }
                Some(_) => state.confinements.remove(id),
            }
        };
        if let Some(Confinement {
            confining: ending,
            owner,
            ..
        }) = ending
        {
            // It is not to stand again under a program that runs on without it.
            if let Owner::Program(program) = &owner {
                self.keep_it_again(program);
            }
            // A proxy's end waits on its listeners: off the runtime, and waited for.
            let _ = tokio::task::spawn_blocking(move || drop(ending)).await;
        }
        Ok(Answer::Done)
    }
}

/// `link`, a `local-ui` link, is the window's (#2006): the host has a window now.
fn note_a_window(state: &mut State, link: u64) {
    state.windows.insert(link);
    state.had_a_window = true;
    state.windowless_since = None;
}

/// **Takes the programs `ids` out of `state` as a quit ends them**: each kept as ended by a quit,
/// its process kept for the admission check, and the confinements it runs in taken with it.
/// Its caller stops them.
fn take_as_a_quit(state: &mut State, ids: &[String]) -> (Vec<Hosted>, Vec<Arc<dyn Confining>>) {
    let hosted: Vec<Hosted> = ids
        .iter()
        .filter_map(|id| state.programs.remove(id))
        .inspect(|hosted| stopping_by(&hosted.stopping, Stopped::Quit))
        .collect();
    let processes: Vec<u32> = hosted.iter().filter_map(|hosted| hosted.process).collect();
    state.closed.extend(processes);
    let confinements = take_confinements(
        state,
        |owner| matches!(owner, Owner::Program(program) if ids.contains(program)),
    );
    (hosted, confinements)
}

/// Takes every confinement whose owner `whose` says, out of `state`.
fn take_confinements(state: &mut State, whose: impl Fn(&Owner) -> bool) -> Vec<Arc<dyn Confining>> {
    let ids: Vec<String> = state
        .confinements
        .iter()
        .filter(|(_, held)| whose(&held.owner))
        .map(|(id, _)| id.clone())
        .collect();
    ids.iter()
        .filter_map(|id| state.confinements.remove(id))
        .map(|held| held.confining)
        .collect()
}

/// **The ids a start begins under** (#2171): the chat's own and its run, as the window names
/// them, which it alone keeps for its chats (ADR 0066). On a runner the window's start comes
/// over the link from its one paired desktop, which relays it for the window alone (#2446), so
/// the runner keeps them too, and what it writes of the chat joins the window's own. From every
/// other scope the host mints both, so what the host writes under a chat's id is only ever
/// written for the chat the id was minted for. An id the host already holds is refused either
/// way. A chat its home `comes_back` with is that very chat, so it keeps its id: this host names it
/// itself, over no link, and begins a run of its own. A start from the link that names no run, as the desktop's relay sends on the start of
/// a client that is not its window, begins a run the host mints, so its run is written as any
/// other's.
fn ids_of(start: StartProgram, scope: Option<Scope>, comes_back: bool) -> StartProgram {
    match scope {
        Some(Scope::LocalUi) => return start,
        Some(Scope::RemoteLink) => {
            return StartProgram {
                run: start
                    .run
                    .or_else(|| Some(ulid::Ulid::generate().to_string())),
                ..start
            };
        }
        _ => {}
    }
    let its = start.program.filter(|_| comes_back && scope.is_none());
    StartProgram {
        program: its,
        run: Some(ulid::Ulid::generate().to_string()),
        ..start
    }
}

/// [`Beside`] for program `program`, being started in the project held `at` (#2171).
struct ForTheProgram {
    hosting: Hosting,
    program: String,
    at: HeldAt,
    /// What the start named for the confinement composed for it (#2407): taken by the first
    /// confinement started.
    named: Mutex<Option<NamedTo>>,
    /// The skills its composition said it armed it with (#4218), where it said.
    armed: Mutex<Option<Vec<session::ArmedSkill>>>,
    /// The skills its composition said it starts without here (#2977), where some are.
    not_there: Mutex<Option<session::SkillsNotThere>>,
    /// What opens its forge route again, where it has one (#10465).
    route: Mutex<Option<serde_json::Value>>,
    /// What opens its forge streams, where its start carried a forge route (#8734).
    #[cfg(unix)]
    forge: Option<purlis_session_protocol::forge::Opens>,
    /// What its composition holds for it, taken into its confinement as that starts (#8734).
    held: Mutex<Vec<HeldForIt>>,
}

/// **A confinement and what its program's composition held for it** (#8734): both end together,
/// the confinement first, so its proxy hands nothing more to what goes after it.
struct HoldingToo {
    confining: Arc<dyn Confining>,
    /// Kept to be dropped after it.
    _held: Vec<HeldForIt>,
}

impl Confining for HoldingToo {
    fn confined(&self) -> session::Confined {
        self.confining.confined()
    }
    fn change(&self, change: &session::ReachChange) -> Result<Vec<String>, String> {
        self.confining.change(change)
    }
    fn now(&self) -> session::ReachNow {
        self.confining.now()
    }
    fn blocked(&self) -> Vec<String> {
        self.confining.blocked()
    }
    fn give_back(&self, port: u16) -> Result<(), String> {
        self.confining.give_back(port)
    }
    fn to_keep(&self) -> Option<(std::os::fd::OwnedFd, std::os::fd::OwnedFd)> {
        self.confining.to_keep()
    }
}

/// What opens streams toward one window, asked at each stream: its links, the one to try first
/// first.
#[cfg(unix)]
type LinksToTheWindow = Arc<dyn Fn() -> Vec<purlis_session_protocol::link::Opener> + Send + Sync>;

/// What a forge stream of `run` is opened with on the first of `links` that takes one, as a
/// local stream the host joins to it on `runtime` (#8734): the stream's header first, then its
/// bytes both ways.
#[cfg(unix)]
fn forge_opens(
    links: LinksToTheWindow,
    run: String,
    runtime: tokio::runtime::Handle,
) -> purlis_session_protocol::forge::Opens {
    use purlis_session_protocol::forge::Header;
    Arc::new(move |door| {
        let header = Header::new(door, &run).ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "the chat's run is not one",
            )
        })?;
        let (near, far) = std::os::unix::net::UnixStream::pair()?;
        far.set_nonblocking(true)?;
        let openers = links();
        runtime.spawn(async move {
            let Ok(far) = tokio::net::UnixStream::from_std(far) else {
                return;
            };
            carry_forge_stream(far, open_on_one_of(openers), header).await;
        });
        Ok(near)
    })
}

/// A stream on the first of `openers` whose link has not ended, or why the last did not open.
#[cfg(unix)]
async fn open_on_one_of(
    openers: Vec<purlis_session_protocol::link::Opener>,
) -> Result<purlis_session_protocol::link::Stream, String> {
    let mut why = "no link to the window".to_owned();
    for opener in openers {
        match opener.open().await {
            Ok(stream) => return Ok(stream),
            Err(ended) => why = ended.to_string(),
        }
    }
    Err(why)
}

/// How long a runner's host waits for a chat's forge stream to open on its link, and take its
/// header, before it answers the connection [`purlis_session_protocol::forge::not_carried_answer`].
const FORGE_STREAM_OPENS_WITHIN: std::time::Duration = std::time::Duration::from_secs(10);

/// **One forge connection of a chat, carried on a stream of the link** (#8734): the stream
/// `opened`, sent `header`, then the connection's bytes both ways until either end shuts. A
/// stream that does not open, or takes no header, is answered
/// [`purlis_session_protocol::forge::not_carried_answer`] at the chat's end.
async fn carry_forge_stream<F, L, E>(
    mut far: F,
    opened: impl std::future::Future<Output = Result<L, E>>,
    header: purlis_session_protocol::forge::Header,
) where
    F: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
    L: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
    E: std::fmt::Display,
{
    use tokio::io::AsyncWriteExt;
    let opening = async {
        match opened.await {
            Ok(mut link) => link.write_all(&header.to_bytes()).await.map(|()| link),
            Err(why) => Err(std::io::Error::other(why.to_string())),
        }
    };
    // A link that never answers holds no door's place for ever.
    let link = tokio::time::timeout(FORGE_STREAM_OPENS_WITHIN, opening)
        .await
        .unwrap_or_else(|_| Err(std::io::Error::other("no stream in time")));
    match link {
        Ok(mut link) => {
            let _ = tokio::io::copy_bidirectional(&mut far, &mut link).await;
        }
        Err(why) => {
            tracing::warn!(
                run = header.run(),
                "purlis: a chat's forge connection was not carried to its desktop: {why}"
            );
            let _ = far
                .write_all(purlis_session_protocol::forge::not_carried_answer().as_bytes())
                .await;
            let _ = far.shutdown().await;
        }
    }
}

/// The id a start gave the confinement composed for it, the link it is named to (#2407), the
/// relayed window that link is for (#2511), and what the window allowed the chat alone (#2590).
struct NamedTo {
    confinement: String,
    link: u64,
    window: Option<String>,
    alone: Vec<u16>,
}

impl Beside for ForTheProgram {
    fn is_at_home(&self) -> bool {
        self.hosting.is_surely_the_home_of(&self.at)
    }

    #[cfg(unix)]
    fn forge_streams(&self) -> Option<purlis_session_protocol::forge::Opens> {
        self.forge.clone()
    }

    fn hold(&self, held: HeldForIt) {
        self.held
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(held);
    }

    fn armed(&self, skills: Vec<session::ArmedSkill>) {
        *self
            .armed
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) =
            Some(session::ArmedSkill::bounded(skills));
    }

    fn keeps_its_route(&self, kept: serde_json::Value) {
        *self
            .route
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(kept);
    }

    fn not_there(&self, not: session::SkillsNotThere) {
        *self
            .not_there
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = not.bounded();
    }

    fn confine(&self, plan: &session::ConfinePlan) -> Result<session::Confined, String> {
        let taken = self
            .named
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        let (id, mut named_to, window, alone) = match taken {
            Some(NamedTo {
                confinement,
                link,
                window,
                alone,
            }) => (confinement, HashSet::from([link]), window, alone),
            // Named to no link: the host made it, for a chat it composed (#2444).
            None => (
                ulid::Ulid::generate().to_string(),
                HashSet::new(),
                None,
                Vec::new(),
            ),
        };
        let (tell, askable) = self.hosting.heard_as(&id);
        let asks = !named_to.is_empty();
        let confining = self.hosting.inner.confine.confine(
            &ToConfine {
                project_path: &self.at.path,
                confine: &session::Confine {
                    confinement: id.clone(),
                    project: self.at.project.clone(),
                    plan: plan.clone(),
                    // It asks the link it is named to; one named to none refuses instead.
                    asks,
                    lifted: Vec::new(),
                },
                planned: Planned::Composed,
                alone: &alone,
                again: None,
            },
            tell,
            askable,
        )?;
        let held = std::mem::take(
            &mut *self
                .held
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        );
        let confining: Arc<dyn Confining> = Arc::from(confining);
        let confining: Arc<dyn Confining> = if held.is_empty() {
            confining
        } else {
            Arc::new(HoldingToo {
                confining,
                _held: held,
            })
        };
        let mut confined = confining.confined();
        confined.confinement = id.clone();
        {
            let mut state = self.hosting.state();
            // One started meanwhile under the same id keeps it, and this one ends.
            if state.confinements.contains_key(&id) {
                drop(state);
                end_off_the_runtime(vec![confining]);
                return Err(already_confined(&id).why);
            }
            // A chat is its window's on each of that window's links (#2511).
            named_to.extend(links_of_window(&state, window.as_deref()));
            state.confinements.insert(
                id,
                Confinement {
                    project: self.at.project.clone(),
                    path: self.at.path.clone(),
                    owner: Owner::Program(self.program.clone()),
                    named_to,
                    confining,
                    plan: plan.clone(),
                    asks,
                    lifted: Vec::new(),
                    planned: Planned::Composed,
                    alone,
                    window,
                    unheld: Vec::new(),
                },
            );
        }
        Ok(confined)
    }

    fn record(&self, entry: serde_json::Value) -> Result<(), String> {
        self.hosting.record().record(entry)
    }

    fn reach_of(&self, confinement: &str) -> Option<ReachOf> {
        Some(self.hosting.reach_of(confinement, &self.program))
    }
}

impl Hosting {
    /// **What `program`'s confinement `id` allows, as it is at each ask.** Read from this host's own
    /// hold, by the id and the program, each time: a confinement that ended, or one held under its
    /// id for another program since, holds nothing for it.
    fn reach_of(&self, id: &str, program: &str) -> ReachOf {
        let weak = Arc::downgrade(&self.inner);
        let (id, program) = (id.to_owned(), program.to_owned());
        Arc::new(move || {
            let Some(inner) = weak.upgrade() else {
                return session::ReachNow::default();
            };
            let confining = Hosting { inner }
                .state()
                .confinements
                .get(&id)
                .filter(|held| matches!(&held.owner, Owner::Program(own) if *own == program))
                .map(|held| Arc::clone(&held.confining));
            // Its board is read outside the host's hold.
            confining
                .map(|confining| confining.now())
                .unwrap_or_default()
        })
    }
}

/// A chat's confinement whose ports of the machine nobody is left to withdraw (#2407): those
/// it was given, to withdraw now.
struct Unheld {
    id: String,
    confining: Arc<dyn Confining>,
    ports: Vec<u16>,
}

/// **Takes the name of `peer`'s link off each confinement `whose` picks** (#2444), once that
/// link has ended. A chat's confinement left named to no link, by a link that cannot take its
/// chat back, is to carry none of the machine's ports it was given from now on: nobody is left
/// to withdraw one (#2407). Those are answered, and kept as withdrawn in its plan until its
/// window takes it back, which gives them back (#2625).
fn unname(state: &mut State, peer: &Peer, whose: impl Fn(&Owner) -> bool) -> Vec<Unheld> {
    let link = link_of(peer);
    let comes_back = peer.scope().may(Power::Reattach);
    let mut unheld = Vec::new();
    for (id, held) in &mut state.confinements {
        if !whose(&held.owner) || !held.named_to.remove(&link) {
            continue;
        }
        if comes_back || !held.named_to.is_empty() || !matches!(held.owner, Owner::Program(_)) {
            continue;
        }
        let ports: Vec<u16> = held
            .plan
            .given
            .iter()
            .copied()
            .filter(|port| !held.plan.withdrawn.contains(port))
            .collect();
        if !ports.is_empty() {
            held.plan.withdrawn.extend(&ports);
            held.unheld.extend(&ports);
            unheld.push(Unheld {
                id: id.clone(),
                confining: Arc::clone(&held.confining),
                ports,
            });
        }
    }
    unheld
}

/// Withdraws each of `unheld`'s ports from its confinement, as a window's withdrawal would
/// (#2407). One whose port cannot be withdrawn is ended: it carries no port nobody is left to
/// withdraw. Blocking: a proxy's end waits on its listeners.
fn withdraw(hosting: &Weak<Inner>, unheld: Vec<Unheld>) {
    let Some(inner) = hosting.upgrade() else {
        return;
    };
    let _porting = lock_porting(&inner);
    for Unheld {
        id,
        confining,
        ports,
    } in unheld
    {
        // A port given back meanwhile, its window having taken the chat back, stays carried.
        let still = hosting_of(&inner)
            .state()
            .confinements
            .get(&id)
            .map(|held| held.unheld.clone())
            .unwrap_or_default();
        let ports: Vec<u16> = ports
            .into_iter()
            .filter(|port| still.contains(port))
            .collect();
        let withdrawn = ports.into_iter().all(|port| {
            confining
                .change(&session::ReachChange::WithdrawPort { port })
                .is_ok()
        });
        let hosting = hosting_of(&inner);
        if withdrawn {
            hosting.keep_what_runs_in(&id);
        } else {
            let ending = hosting.state().confinements.remove(&id);
            if let Some(Owner::Program(program)) = ending.as_ref().map(|held| &held.owner) {
                hosting.keep_it_again(program);
            }
            drop((confining, ending));
        }
    }
}

fn hosting_of(inner: &Arc<Inner>) -> Hosting {
    Hosting {
        inner: Arc::clone(inner),
    }
}

fn lock_porting(inner: &Inner) -> std::sync::MutexGuard<'_, ()> {
    inner
        .porting
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// **Gives back each port the host withdrew from confinement `id` because no link was left**
/// (#2625), now its window has taken the chat back: as the plan gave it. Only a port still
/// [`Confinement::unheld`], so not one the window withdrew since. Each port is checked, given
/// back and marked so under the host's state lock, which a window's withdrawal marks its port
/// under before its proxy hears it: whichever comes first, a port the window withdrew ends
/// withdrawn. A port the proxy cannot give back stays withdrawn. Blocking, on the porting lane.
///
/// **Each port is first checked against this machine's policy as it is now** (#2738), not as
/// it was when the plan was made: one the policy no longer gives stays withdrawn for want of a
/// window, so a later take-back, once the policy gives it again, gives it back.
fn give_back(hosting: &Weak<Inner>, id: &str) {
    let Some(inner) = hosting.upgrade() else {
        return;
    };
    let _porting = lock_porting(&inner);
    let hosting = hosting_of(&inner);
    let Some((ports, path)) = hosting
        .state()
        .confinements
        .get(id)
        .map(|held| (held.unheld.clone(), held.path.clone()))
    else {
        return;
    };
    for port in ports {
        // The policy is read off the state lock.
        if let Err(why) = inner.confine.gives_now(&path, port) {
            crate::say(&format!(
                "port {port} stays withdrawn from confinement {id}: {why}"
            ));
            continue;
        }
        let mut state = hosting.state();
        let Some(held) = state.confinements.get_mut(id) else {
            return;
        };
        if !held.unheld.contains(&port) {
            continue;
        }
        // A set removal in the proxy: cheap enough to make under the lock.
        if let Err(why) = held.confining.give_back(port) {
            drop(state);
            crate::say(&format!(
                "port {port} stays withdrawn from confinement {id}, which could not carry it \
                 again: {why}"
            ));
            continue;
        }
        held.unheld.retain(|unheld| *unheld != port);
        held.plan.withdrawn.retain(|withdrawn| *withdrawn != port);
    }
    hosting.keep_what_runs_in(id);
}

/// Runs `blocking` off the runtime, where there is one: a proxy's end waits on its listeners.
fn off_the_runtime(blocking: impl FnOnce() + Send + 'static) {
    match tokio::runtime::Handle::try_current() {
        Ok(runtime) => {
            runtime.spawn_blocking(blocking);
        }
        Err(_) => blocking(),
    }
}

/// Ends `confinements` off the runtime: a proxy's end waits on its listeners.
fn end_off_the_runtime(confinements: Vec<Arc<dyn Confining>>) {
    if !confinements.is_empty() {
        off_the_runtime(move || drop(confinements));
    }
}

impl Hosting {
    /// Save `project`, at the place `peer`'s link holds it, unless it is saved there already:
    /// one saver per place (#2178).
    async fn start_saving(&self, project: &str, peer: &Peer) -> Result<Answer, Refusal> {
        let at = held_at(&self.state(), project, link_of(peer))?;
        // A saver's start reads the project and starts threads: off the runtime.
        let hosting = self.clone();
        tokio::task::spawn_blocking(move || hosting.saver_for(at))
            .await
            .map_err(|why| not_started(why.to_string()))?
    }

    fn saver_for(&self, at: HeldAt) -> Result<Answer, Refusal> {
        let _one_at_a_time = self
            .inner
            .starting_a_saver
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if self.state().saving.contains_key(&at) {
            return Ok(Answer::Done);
        }
        let Some(save) = self.inner.save.get() else {
            return Err(not_started(
                "this session host was given no way to save a project".into(),
            ));
        };
        // Each weakly: the saver is the host's, and must not keep it. What each look did is
        // told to the links that hold the project at this place, as its hook lines are: another
        // clone's window is never told it (#2178).
        let told = {
            let host = Arc::downgrade(&self.inner);
            let at = at.clone();
            Box::new(move |looked: Looked| {
                if let Some(inner) = host.upgrade() {
                    let pushed = Pushed::Saving {
                        project: at.project.clone(),
                        saved: looked.saved,
                        moved_tree: looked.moved_tree,
                    };
                    Hosting::tell_holders(&mut Hosting { inner }.state(), &at, &pushed, true);
                }
            })
        };
        let working = {
            let host = Arc::downgrade(&self.inner);
            let at = at.clone();
            Box::new(move || {
                host.upgrade()
                    .map(|inner| Hosting { inner }.working_in(&at))
                    .unwrap_or_default()
            })
        };
        let ask_the_window = {
            let host = Arc::downgrade(&self.inner);
            let at = at.clone();
            Box::new(move |workspace: &str| {
                host.upgrade()
                    .and_then(|inner| Hosting { inner }.ask_the_window(&at, workspace, ASK_WITHIN))
            })
        };
        let saving = save
            .save(ToSave {
                project: at.project.clone(),
                project_path: at.path.clone(),
                told,
                working,
                ask_the_window,
            })
            .map_err(not_started)?;
        self.state().saving.insert(at, saving);
        Ok(Answer::Done)
    }

    /// The programs running in the project held `at` now, by number.
    fn working_in(&self, at: &HeldAt) -> Vec<Working> {
        let mut working: Vec<Working> = self
            .state()
            .programs
            .values()
            .filter(|hosted| {
                hosted.at == *at && !hosted.ended && hosted.kind != ProgramKind::Browser
            })
            .filter(|hosted| !is_a_probe(hosted.kind))
            .map(|hosted| Working {
                number: hosted.number,
                cwd: hosted.cwd.clone(),
            })
            .collect();
        working.sort_by_key(|one| one.number);
        working
    }

    /// Stop saving `project`, answered once its saver has been let go of. Nothing saved is done.
    async fn stop_saving(&self, project: &str, peer: &Peer) -> Result<Answer, Refusal> {
        let saving = {
            let mut state = self.state();
            saved_at(&state, project, link_of(peer))?.and_then(|at| state.saving.remove(&at))
        };
        if let Some(saving) = saving {
            let _ = tokio::task::spawn_blocking(move || drop(saving)).await;
        }
        Ok(Answer::Done)
    }

    fn fetch(&self, project: &str, peer: &Peer) -> Result<Answer, Refusal> {
        let state = self.state();
        let saving = saved_at(&state, project, link_of(peer))?
            .and_then(|at| state.saving.get(&at))
            .ok_or_else(|| Refusal {
                code: session::NO_SUCH_PROJECT.into(),
                why: format!("this session host does not save project {project}"),
                data: None,
            })?;
        saving.poke(Poke::Fetch);
        Ok(Answer::Done)
    }
}

impl session::Host for Hosting {
    /// Said in this host's log where it came late (#6437).
    fn answered(&self, word: &'static str, waited: Duration, ran: Duration) {
        // A batch of a conversation is answered once a phone's link took it, however long that is.
        if word == "phone_conversation" {
            return;
        }
        crate::lateness::say_if_late(word, waited, ran);
    }

    async fn call(&self, command: Command, peer: &Peer) -> Result<Answer, Refusal> {
        self.inner.unattended.heard(peer);
        if let Some(program) = browser_acted_on(&command) {
            self.opened_for(program, peer)?;
        }
        match command {
            Command::List => Ok(Answer::Chats(self.list(peer.version()))),
            Command::HoldProject {
                project,
                project_path,
            } => self.hold(project, project_path, peer),
            Command::LetGoOfProject { project } => self.let_go(&project, peer),
            Command::TakeCode {
                project,
                repo,
                transfer,
                refs,
                checkout,
                moving,
                held,
                waits,
                shallow,
            } => {
                let way = crate::code::Way::In {
                    refs,
                    checkout,
                    moving,
                    held,
                    waits,
                    shallow,
                };
                self.move_code(&project, repo, transfer, way, peer).await
            }
            Command::GiveCode {
                project,
                repo,
                transfer,
                have,
                with_work,
                with_turns,
            } => {
                let way = crate::code::Way::Out {
                    have,
                    with_work,
                    with_turns,
                };
                self.move_code(&project, repo, transfer, way, peer).await
            }
            Command::TakeConversation {
                project,
                transfer,
                workspace,
                profile,
                conversation,
                file,
            } => {
                let way = crate::code::Way::ConversationIn(crate::code::Carried {
                    workspace,
                    profile,
                    conversation,
                    file,
                });
                self.move_code(&project, String::new(), transfer, way, peer)
                    .await
            }
            Command::GiveConversation {
                project,
                transfer,
                workspace,
                profile,
                conversation,
            } => {
                let way = crate::code::Way::ConversationOut(crate::code::Carried {
                    workspace,
                    profile,
                    conversation,
                    file: String::new(),
                });
                self.move_code(&project, String::new(), transfer, way, peer)
                    .await
            }
            Command::ClonesOf { project, workspace } => {
                self.clones_of(&project, workspace, peer).await
            }
            Command::ReposHeld => self.repos_held().await,
            Command::DiskHeld { measure } => self.disk_held(measure).await,
            Command::HeadsHeld {
                project,
                repo,
                waits,
            } => self.heads_held(&project, repo, waits, peer).await,
            Command::LetFolderGo { project, fetched } => {
                self.let_folder_go(&project, fetched, peer).await
            }
            Command::FetchForge {
                project,
                repo,
                address,
                wants,
                bases,
                most_bytes,
                within_secs,
                send_id,
                waits,
            } => {
                let asked = crate::code::FetchAsked {
                    address,
                    wants,
                    bases,
                    most_bytes,
                    within_secs,
                    send_id,
                    waits,
                };
                self.fetch_forge(&project, repo, asked, peer).await
            }
            Command::CodeResume { send_id } => self.code_resume(send_id, peer).await,
            Command::CodeDrop { send_id } => self.code_drop(send_id, peer).await,
            Command::ReadFile {
                program,
                path,
                reach,
                at,
            } => self.read_file(&program, path, reach, at, peer).await,
            Command::UndoTurn {
                project,
                workspace,
                repo,
                piece,
                chat,
                number,
            } => {
                let turn = crate::hearing::TurnToUndo {
                    workspace,
                    repo,
                    piece,
                    chat,
                    number,
                };
                self.undo_turn(&project, turn, peer).await
            }
            Command::StartProgram(start) => {
                // Only a Probe names a clone to push from (#8288), whatever starts it.
                if start.kind != ProgramKind::Probe && start.probe_clone.is_some() {
                    return Err(Refusal {
                        code: session::MALFORMED.into(),
                        why: purlis_session_protocol::probe::NOT_A_PROBE_WITH_A_CLONE.into(),
                        data: None,
                    });
                }
                match start.kind {
                    ProgramKind::Harness | ProgramKind::Shell | ProgramKind::Probe => {
                        self.start(*start, Some(peer)).await
                    }
                    ProgramKind::Browser => {
                        self.notes_a_start()?;
                        self.start_browser(*start, peer).await
                    }
                }
            }
            Command::AttachView {
                program,
                kind,
                role,
                rate,
                history,
            } => {
                let shown = Shown {
                    role,
                    rate,
                    history,
                };
                self.attach(&program, kind, shown, peer).await
            }
            Command::DetachView { program, view } => {
                self.running(&program)?;
                peer.views().close(ViewId(view));
                Ok(Answer::Done)
            }
            Command::Write { chat, bytes, whose } => {
                self.write(&chat, &bytes, whose)?;
                Ok(Answer::Done)
            }
            Command::PromptOf { project, chat } => self.prompt_of(&project, &chat, peer),
            Command::TypeIfEmpty {
                project,
                chat,
                bytes,
                known_empty,
            } => self.type_if_empty(&project, &chat, &bytes, known_empty, peer),
            Command::Resize { chat, cols, rows } => self.resize(
                &chat,
                Size {
                    columns: cols,
                    rows,
                },
            ),
            Command::Readiness { program } => {
                Ok(Answer::Readiness(self.running(&program)?.readiness()))
            }
            Command::Stop { chat } => self.stop(&chat).await,
            Command::Close { program } => match self.close(&program) {
                Ok(closed) => {
                    self.keeps_it_no_more(closed).await;
                    Ok(Answer::Done)
                }
                Err(none) => {
                    self.keeps_none_of_it(&program).await;
                    Err(none)
                }
            },
            Command::Deal { project } => self.deal(&project, peer).await,
            Command::DealtAlready { project, dealt } => self.dealt_already(&project, dealt, peer),
            Command::ReplyHeard {
                project,
                heard,
                reply,
            } => self.reply_heard(&project, heard, reply, peer),
            Command::StartSaving { project } => self.start_saving(&project, peer).await,
            Command::StopSaving { project } => self.stop_saving(&project, peer).await,
            Command::FetchProject { project } => self.fetch(&project, peer),
            Command::AskGrade {
                project,
                project_path,
                ask,
            } => self.ask_grade(project, project_path, ask, peer).await,
            Command::AnswerGrade { question, answer } => self.answer_grade(question, answer, peer),
            Command::GradeStep { question, step } => self.grade_step(question, step, peer),
            // Only a terminal's link reaches this: the grants refuse every other.
            Command::AuditSkillChange {
                project_path,
                change,
            } => self.audit_skill_change(project_path, change).await,
            Command::MidTurn { question, chats } => {
                // An answer nobody waits for any more (it came late) is done all the same.
                if let Some(waiting) = self.state().questions.remove(&question) {
                    let _ = waiting.send(chats);
                }
                Ok(Answer::Done)
            }
            Command::BoardMoved {
                project,
                chat,
                moved,
            } => {
                if let Some(channel) = self.held_channel(&project, peer)? {
                    channel.moved(chat, moved);
                }
                Ok(Answer::Done)
            }
            Command::TellHome {
                project,
                facts,
                masks,
            } => match self.held_channel(&project, peer)? {
                Some(channel) => {
                    let link = link_of(peer);
                    channel.home_notes(link, &facts);
                    // Off the runtime: the home may be writing what it settles, which this waits for
                    // (#2226).
                    let told = tokio::task::spawn_blocking(move || {
                        let holds = channel.home_told(link, facts)?;
                        if let Some(masks) = &masks {
                            channel.home_takes_masks(link, masks.as_str())?;
                        }
                        Ok(Answer::HomeHolds(holds))
                    });
                    let told = told
                        .await
                        .unwrap_or_else(|_| Err("the project's home did not answer".to_owned()));
                    told.map_err(|why| Refusal {
                        code: session::NOT_ALLOWED.into(),
                        why,
                        data: None,
                    })
                }
                None => Ok(Answer::HomeHolds(serde_json::Value::Null)),
            },
            Command::HomeMasks { project, list, at } => {
                let given = match self.held_channel(&project, peer)? {
                    Some(channel) => channel.home_gives_masks(link_of(peer), &list, at),
                    None => Err("this host has no masks to give".to_owned()),
                };
                match given {
                    Ok(part) => Ok(Answer::HomeMasks(session::GivenMasks::new(part))),
                    Err(why) => Err(Refusal {
                        code: session::NOT_ALLOWED.into(),
                        why,
                        data: None,
                    }),
                }
            }
            Command::OpenAtHome { path, approving } => self.open_at_home(path, approving).await,
            Command::LeaveHome { path } => self.leave_home(path).await,
            Command::HomeProjects => self.home_projects().await,
            Command::Board { project } => match self.held_channel(&project, peer)? {
                Some(channel) => channel.board().map(Answer::Board).map_err(|why| Refusal {
                    code: session::TOO_LARGE.into(),
                    why,
                    data: None,
                }),
                None => Ok(Answer::Board(serde_json::Value::Null)),
            },
            Command::Confine(confine) => self.confine(*confine, peer).await,
            Command::LetGoOfConfinement { confinement } => {
                self.let_go_of_confinement(&confinement, peer).await
            }
            Command::ChangeReach {
                confinement,
                change,
            } => {
                let confining = self.confinement(&confinement, peer)?;
                // A port the window withdraws stays withdrawn: never one to give back (#2625).
                // Marked so before the proxy hears it, under the lock a give-back checks each
                // port under, so a give-back either ran before it or never gives this port back.
                let mut carried = None;
                if let session::ReachChange::WithdrawPort { port } = change
                    && let Some(held) = self.state().confinements.get_mut(&confinement)
                {
                    let was_unheld = held.unheld.contains(&port);
                    held.unheld.retain(|unheld| *unheld != port);
                    if !held.plan.withdrawn.contains(&port) {
                        held.plan.withdrawn.push(port);
                        // Its proxy carries it now, unless the host withdrew it for want of a
                        // window, which it stays.
                        carried = (!was_unheld).then_some(port);
                    }
                }
                let retry = confining.change(&change).map_err(|why| {
                    // A withdrawal the proxy refused leaves the port as it carries it (#2744):
                    // given in the plan, so it is withdrawn as the last link ends, as every
                    // given port is, and never left carried with nobody to withdraw it.
                    if let Some(port) = carried
                        && let Some(held) = self.state().confinements.get_mut(&confinement)
                    {
                        held.plan.withdrawn.retain(|withdrawn| *withdrawn != port);
                    }
                    not_started(why)
                })?;
                // Before it is answered: a host killed after that must not leave the next one a
                // port or a host the window was told is gone.
                self.what_runs_in_is_kept(&confinement).await;
                Ok(Answer::ReachChanged { retry })
            }
            Command::ReachOf { confinement } => {
                Ok(Answer::Reach(self.confinement(&confinement, peer)?.now()))
            }
            Command::StopAll => Ok(self.stop_all().await),
            // Only the window's link reaches this: the grants refuse every other.
            Command::Rearm => {
                let switch = self.inner.switch.rearm().map_err(|why| Refusal {
                    code: session::STOPPED.into(),
                    why,
                    data: None,
                })?;
                Ok(Answer::KillSwitch(self.rearmed_runners(switch).await))
            }
            Command::KillSwitch => Ok(Answer::KillSwitch(self.switch_now())),
            // Only the window and its host relaying it reach this: the grants refuse every other.
            Command::LogEnd => self
                .its_log_end()
                .await
                .map(|(device, seq)| Answer::LogEnd { device, seq })
                .map_err(not_started),
            // Only the window's link reaches this: the grants refuse every other. A write is
            // made durable, so off the runtime.
            Command::Record { entry } => {
                let hosting = self.clone();
                tokio::task::spawn_blocking(move || hosting.record().record(entry))
                    .await
                    .map_err(|why| not_recorded(why.to_string()))?
                    .map(|()| Answer::Done)
                    .map_err(not_recorded)
            }
            Command::Browse {
                program,
                call_id,
                act,
                reach,
            } => self.browse(&program, call_id, act, reach).await,
            Command::LogIn { program, login } => self.log_in(&program, *login).await,
            Command::FillSecret { program, fill } => self.fill_secret(&program, *fill).await,
            Command::ProgramsOf { project } => {
                self.its_home_has_started_its_chats(&project, peer).await;
                self.programs_of(&project, peer)
            }
            Command::WhichHost => Ok(Answer::ThisHost {
                host: self.state().starts_seen.host().to_owned(),
            }),
            Command::StartCameTo { project, run } => self.start_came_to(&project, &run, peer),
            Command::OpenChatsOf { project } => self.open_chats_of(&project, peer),
            Command::BuildSlots => self.build_slots(peer),
            // Only the window's link reaches this: the grants refuse every other.
            Command::NoteProgram { program, note } => self.note_program(&program, note, peer),
            // Only the window's link reaches this: the grants refuse every other.
            Command::NoteStrays { program } => self.note_strays(&program),
            Command::Hold { program, still } => self.hold_still(&program, still).await,
            // Only the window's link reaches this: the grants refuse every other.
            Command::Hibernate { program } => self.hibernate(&program).await,
            // Only the window's link reaches this: the grants refuse every other.
            Command::Quit => Ok(self.quit().await),
            // Only the window's link reaches this: the grants refuse every other.
            Command::StandDown => self.stand_down(),
            // The person's own (#2014): each may wait on the engine (a take-over on an act's
            // last input, a key on a read of the page), so off the runtime.
            Command::TakeOver { program } => {
                self.driving(&program, |running| running.take_over().map(driving))
                    .await
            }
            Command::CancelEngineDownload { program } => {
                if let Some(download) = self.state().downloads.get(&program) {
                    download.cancel();
                }
                Ok(Answer::Done)
            }
            Command::HandBack { program } => {
                self.driving(&program, |running| running.hand_back().map(driving))
                    .await
            }
            Command::BrowserInput { program, input } => {
                self.driving(&program, move |running| {
                    running.input(&input).map(|()| Answer::Done)
                })
                .await
            }
            Command::SizeBrowser {
                program,
                width,
                height,
            } => {
                self.driving(&program, move |running| {
                    running.size_browser(width, height).map(|()| Answer::Done)
                })
                .await
            }
            // The person's DevTools (#2028): the window's alone, on its own host, as the grants
            // say; each may wait on the engine, so off the runtime.
            Command::Inspect {
                program,
                width,
                height,
            } => {
                self.driving(&program, move |running| {
                    running.inspect(width, height).map(|()| Answer::Done)
                })
                .await
            }
            Command::InspectorInput { program, input } => {
                self.driving(&program, move |running| {
                    running.inspector_input(&input).map(|()| Answer::Done)
                })
                .await
            }
            Command::TakeBack { window } => self.take_back(window, peer),
            // The window takes its own chats back with `programs_of`: a host that relays
            // nothing has nothing to do with its name (#2623).
            Command::NameWindow { .. } => Ok(Answer::Done),
            // A host that relays nothing keeps no link to link again (#7134).
            Command::LinkNow => Ok(Answer::Done),
            Command::Answer {
                chat,
                ask,
                answer,
                once: Some(once),
            } => self.answer_an_ask(chat, ask, answer, *once, peer).await,
            Command::HoldAsks { project, asks } => self.hold_asks(&project, asks, peer),
            Command::AnswerCarried { question, outcome } => {
                self.state().asks.carried(link_of(peer), question, outcome);
                Ok(Answer::Done)
            }
            Command::MessageDelivered { question, outcome } => {
                self.state()
                    .deliveries
                    .said(link_of(peer), question, outcome);
                Ok(Answer::Done)
            }
            Command::PhoneSummary { project, summary } => {
                self.phone_summary(&project, summary, peer)
            }
            Command::PhoneRead { question, read } => {
                self.state()
                    .phone_reads
                    .answered(link_of(peer), question, read);
                Ok(Answer::Done)
            }
            Command::PhoneScreen { watch, screen } => {
                self.phone_screen(link_of(peer), watch, screen)
            }
            Command::PhoneConversation { follow, shown } => {
                self.phone_conversation(link_of(peer), follow, shown).await
            }
            Command::ForgetPhoneConversations {} => self.forget_phone_conversations().await,
            Command::PhoneMarked { question, outcome } => {
                self.state()
                    .phone_reads
                    .marked(link_of(peer), question, outcome);
                Ok(Answer::Done)
            }
            Command::PhoneStarted {
                question,
                action,
                outcome,
                chat,
            } => {
                let late = self
                    .state()
                    .phone_starts
                    .said(question, &action, outcome, chat);
                // The phones' view names the action on its chat.
                self.inner.changed.notify_one();
                if let Some(late) = late {
                    let hosting = self.clone();
                    let _ = tokio::task::spawn_blocking(move || {
                        hosting.records_a_late_end(&late);
                    })
                    .await;
                }
                Ok(Answer::Done)
            }
            Command::FollowAsks { since } => self.follow_asks(since.as_ref(), peer),
            Command::Phones => self.phones_now().await,
            Command::RemovePhone { device } => self.remove_phone(device, peer.scope()).await,
            Command::SetRoute { on, network, port } => self.set_route(on, network, port).await,
            Command::PairPhone => self.pair_phone().await,
            Command::ConfirmPhone { number } => self.confirm_phone(number).await,
            Command::CancelPairing => self.cancel_pairing(),
            Command::SettlePhoneKey {
                device,
                key,
                use_it,
            } => self.settle_phone_key(device, key, use_it).await,
            // It names nothing it was given on, so it is no answer to an ask as it was shown.
            Command::Answer { chat, .. } => Err(Refusal {
                code: session::NO_SUCH_CHAT.into(),
                why: format!("program {chat} has no ask this host holds"),
                data: None,
            }),
            // `serve` keeps these: 1.0's words come as the hosted-program ones, and the
            // subscription is the link's.
            // A runner's host carries it out on its link from the desktop it is paired with
            // (`serving`), before this host hears of it (1.25, #2525).
            Command::Unpair => Err(Refusal {
                code: session::NOT_ALLOWED.into(),
                why: "this host is paired with no desktop over this link, so there is nothing to \
                      unpair"
                    .into(),
                data: None,
            }),
            // A runner's host keeps its desktop's profile on its link from that desktop
            // (`serving`) before this host hears of it (1.43, #2049).
            Command::KeepProfile(_)
            | Command::ForgetProfile { .. }
            | Command::StageProfileSettings(_)
            | Command::SettingsHeld { .. }
            | Command::KeptProfiles => Err(Refusal {
                code: session::NOT_ALLOWED.into(),
                why: "this host is paired with no desktop over this link, so it keeps no \
                      desktop's profile"
                    .into(),
                data: None,
            }),
            // Nor does it wait on a login for one (1.59, #4044).
            Command::SignInRedirect { .. } => Err(Refusal {
                code: session::NOT_ALLOWED.into(),
                why: "this host is paired with no desktop over this link, so it carries no \
                      sign-in's redirect"
                    .into(),
                data: None,
            }),
            // Nor runs a sign-in for one (1.79).
            Command::StartSignIn(_)
            | Command::SignInNext { .. }
            | Command::SignInInput { .. }
            | Command::EndSignIn { .. } => Err(Refusal {
                code: session::NOT_ALLOWED.into(),
                why: "this host is paired with no desktop over this link, so it runs no sign-in \
                      for one"
                    .into(),
                data: None,
            }),
            // The desktop's host relays a window's link to a runner before this host hears of
            // the link (`serving`, 1.33, #2679): a host that hears it relays to no runner.
            Command::RelayTo { .. } => Err(Refusal {
                code: session::NOT_ALLOWED.into(),
                why: "this host relays to no runner, so the link was not relayed".into(),
                data: None,
            }),
            Command::Start(_)
            | Command::Attach { .. }
            | Command::Detach { .. }
            | Command::Subscribe { .. }
            | Command::Unsubscribe => Err(Refusal {
                code: session::MALFORMED.into(),
                why: "a command the link carries out itself".into(),
                data: None,
            }),
        }
    }

    async fn elicits_a_secret(&self, chat: &str, ask: &str) -> bool {
        self.state().asks.elicits_a_secret(chat, ask)
    }

    async fn link_ended(&self, peer: &Peer) {
        self.inner.unattended.ended(peer);
        {
            let mut state = self.state();
            let state = &mut *state;
            state.asks.link_gone(
                link_of(peer),
                self.asks_now(),
                &mut telling(&state.subscribers),
            );
            // A message it took and did not say the end of: not known (#9764).
            state.deliveries.link_gone(link_of(peer));
            // A read it took and did not answer, and what it said of its projects (#9913).
            state.phone_reads.link_gone(link_of(peer));
            // A chat it was starting for a phone: it says that end on its next link (#9914).
            state.phone_starts.link_gone(link_of(peer), Instant::now());
            // A screen it showed a phone, and a conversation: nothing sends them now (#9918,
            // #10351).
            state.phone_feeds.link_gone(link_of(peer));
        }
        self.grades_of_a_link_gone(link_of(peer));
        // The last window going: what ends with its window ends first, and is gone before its
        // holds are let go of, so a project it alone kept is let go of as any other.
        // Under the one hold a start's check takes too: a program started as this goes is
        // either ended here or by its start (`Self::start`).
        let last_window = {
            let mut state = self.state();
            let last = state.windows.remove(&link_of(peer)) && state.windows.is_empty();
            if last {
                state.windowless_since = Some(Instant::now());
            }
            last
        };
        if last_window {
            self.end_what_ends_with_its_window().await;
        }
        self.let_go_of_the_links(peer);
        self.inner.changed.notify_one();
        // What the link confined that nothing runs in yet goes with it; what a program runs in
        // stays with the program (#1999).
        let link = link_of(peer);
        let (ending, unheld) = {
            let mut state = self.state();
            let unheld = unname(&mut state, peer, |_| true);
            // What it made for a relayed window passes to that window's other link (#2624).
            hand_on(&mut state, link);
            let ending = take_confinements(&mut state, |owner| *owner == Owner::Link(link));
            state.relayed_for.remove(&link);
            #[cfg(unix)]
            state.openers.remove(&link);
            (ending, unheld)
        };
        // Its chats' ports are withdrawn before what it confined ends, on one blocking thread.
        let weak = Arc::downgrade(&self.inner);
        off_the_runtime(move || {
            withdraw(&weak, unheld);
            drop(ending);
        });
    }

    async fn subscribe(
        &self,
        since: Since,
        peer: &Peer,
    ) -> Result<mpsc::Receiver<Pushed>, Refusal> {
        self.inner.unattended.heard(peer);
        let (told, notices) = mpsc::channel(MOST_NOTICES_QUEUED);
        // This host's own event log, from the cursor `since` holds for its device (#3393).
        self.push_its_log(&since, peer, told.clone());
        {
            let mut state = self.state();
            // What it followed came on the subscription before this one: it follows again.
            state.asks.follows_no_more(link_of(peer));
            state.subscribers.push(Subscriber {
                link: link_of(peer),
                told,
                confines: peer.scope().may(Power::Confine),
                saves: peer.scope().may(Power::Save),
                runs_grades: peer.scope().may(Power::RunGrade)
                    && peer.version() >= session::KNOWS_GRADE_ASKS,
                downloads: peer.version() >= session::KNOWS_ENGINE_DOWNLOADS
                    && peer.scope().may(Power::Browser),
                home_moved: peer.version() >= session::HOME_STOPS && peer.scope().may(Power::Board),
                phones: peer.version() >= session::PAIRS_PHONES && peer.scope().may(Power::Phones),
                delivers: peer.version() >= session::DELIVERS_MESSAGES
                    && peer.scope().may(Power::HoldAsks),
                reads: peer.version() >= session::READS_FOR_PHONES
                    && peer.scope().may(Power::HoldAsks),
                converses: peer.version() >= session::READS_CONVERSATIONS
                    && peer.scope().may(Power::HoldAsks),
                screens: peer.version() >= session::SHOWS_SCREENS
                    && peer.scope().may(Power::HoldAsks),
                follows: peer.version() >= session::FOLLOWS_CONVERSATIONS
                    && peer.scope().may(Power::HoldAsks),
                at_a_phone: peer.version() >= session::TELLS_AT_A_PHONE
                    && peer.scope().may(Power::Phones),
                marks: peer.version() >= session::KEEPS_PHONE_MARKS
                    && peer.scope().may(Power::HoldAsks),
                starts: peer.version() >= session::STARTS_FOR_PHONES
                    && peer.scope().may(Power::HoldAsks),
            });
            // What it is told from now on is what moved: so first, where it is not the default.
            if peer.version() >= session::TELLS_AT_A_PHONE
                && peer.scope().may(Power::Phones)
                && state.phone_reads.told_at_a_phone
                && let Some(subscribed) = state.subscribers.last()
            {
                let _ = subscribed.told.try_send(Pushed::AtAPhone { at: true });
            }
            if peer.scope() == Scope::LocalUi {
                note_a_window(&mut state, link_of(peer));
            }
        }
        self.inner.changed.notify_one();
        Ok(notices)
    }
}

/// Who the admission check takes to be inside a chat: everything below the window that started
/// this host, or below the host itself, and every hosted program by its pid.
impl Chats for Hosting {
    fn programs(&self) -> Vec<u32> {
        let state = self.state();
        state
            .programs
            .values()
            .filter_map(|hosted| hosted.process)
            .chain(state.closed.iter().copied())
            .collect()
    }

    fn holder(&self) -> Option<u32> {
        Some(match self.state().window {
            Some(Window(window)) => window,
            None => std::process::id(),
        })
    }

    /// The window that started this host, and each window that came back to it since (#2006):
    /// a peer below any of them is inside a chat. Only ever more of them: a doubt refuses.
    fn holders(&self) -> Vec<u32> {
        let state = self.state();
        match state.window {
            Some(Window(window)) => std::iter::once(window)
                .chain(state.came_back.iter().copied())
                .collect(),
            None => vec![std::process::id()],
        }
    }
}

/// Whether `id` may name a folder: letters, digits, `-` and `_`, as a ULID is.
fn a_plain_name(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// **A note the host keeps for the window, where one is, fits its bound** (1.39, #2025): one past
/// [`session::ProgramNote::MOST`] bytes is refused [`session::TOO_LARGE`].
fn a_note_that_fits(note: Option<&session::ProgramNote>) -> Result<(), Refusal> {
    match note {
        Some(note) if !note.fits() => Err(Refusal {
            code: session::TOO_LARGE.into(),
            why: format!(
                "a program's note is at most {} bytes, and this one is {}",
                session::ProgramNote::MOST,
                note.bytes()
            ),
            data: None,
        }),
        _ => Ok(()),
    }
}

/// **`read` as a window of `version` hears it** (#7064): one before 1.97 knows no
/// [`session::FileRead::Kept`], and no [`session::FileRead::Unsure`], so a file kept from it, or one the host could not tell of, is not there and stays no link.
pub(crate) fn said_to(read: session::FileRead, version: Version) -> session::FileRead {
    match read {
        session::FileRead::Kept { .. } | session::FileRead::Unsure { .. }
            if version < session::KNOWS_KEPT_FILES =>
        {
            session::FileRead::NotThere
        }
        read => read,
    }
}

fn no_such_program(program: &str) -> Refusal {
    Refusal {
        code: session::NO_SUCH_CHAT.into(),
        why: format!("this session host holds no program {program}"),
        data: None,
    }
}

/// Whether `id` is a ULID as purlis writes one: twenty-six of Crockford's base32 digits, upper
/// case, the first no more than `7`. A project's id names its folder, so nothing else does.
fn a_ulid(id: &str) -> bool {
    id.len() == 26
        && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'A'..=b'H' | b'J' | b'K' | b'M' | b'N' | b'P'..=b'T' | b'V'..=b'Z'))
        && id.as_bytes()[0] <= b'7'
}

/// What an answer under an id used for another comes to.
fn another_answers_id() -> AskOutcome {
    AskOutcome::Refused {
        why: "this answer's id was used for another answer already".into(),
    }
}

/// What an action of a phone's comes to that is paired no more.
fn no_longer_paired() -> AskOutcome {
    AskOutcome::Refused {
        why: crate::phones::NO_LONGER_PAIRED.into(),
    }
}

fn no_such_project(project: &str) -> Refusal {
    Refusal {
        code: session::NO_SUCH_PROJECT.into(),
        why: format!("this session host does not hold project {project}"),
        data: None,
    }
}

/// A project whose numbers have all been dealt: none is dealt again, so none wraps round to
/// a chat's that is running.
fn no_number_left(project: &str) -> Refusal {
    Refusal {
        code: session::NOT_STARTED.into(),
        why: format!("project {project} has no chat number left to deal"),
        data: None,
    }
}

fn no_such_confinement(id: &str) -> Refusal {
    Refusal {
        code: session::NO_SUCH_CHAT.into(),
        why: format!("this session host holds no confinement {id}"),
        data: None,
    }
}

/// A plan made on another machine that does not fit this one (#2445): what it asks is not
/// this machine's to give.
fn not_fitting(why: String) -> Refusal {
    Refusal {
        code: session::NOT_ALLOWED.into(),
        why,
        data: None,
    }
}

fn already_confined(id: &str) -> Refusal {
    Refusal {
        code: session::MALFORMED.into(),
        why: format!("this session host already holds a confinement {id}"),
        data: None,
    }
}

fn not_recorded(why: String) -> Refusal {
    Refusal {
        code: session::NOT_RECORDED.into(),
        why,
        data: None,
    }
}

/// **A browser's place in the device's budget while it starts** (#2611): taken under the host's
/// state lock with the count, and given back when it has started, in the same step that lists
/// it, or when it does not start.
struct PlaceInTheBudget {
    hosting: Option<Hosting>,
}

impl PlaceInTheBudget {
    /// A place for one more browser, or `device_full` where the browsers running and starting
    /// fill `budget` already. With no budget, every start has a place.
    fn taken(hosting: &Hosting, state: &mut State, budget: Option<usize>) -> Result<Self, Refusal> {
        if let Some(most) = budget {
            let running = state
                .programs
                .values()
                .filter(|hosted| hosted.kind == ProgramKind::Browser && !hosted.ended)
                .count();
            if running + state.browsers_starting >= most {
                return Err(Refusal {
                    code: session::DEVICE_FULL.into(),
                    // Whole on its own: a window before 1.32 shows it as it is.
                    why: format!(
                        "This device runs at most {most} {} at once, and that many run now: \
                         close one first, or raise the budget in Settings › This machine › \
                         Browsers",
                        if most == 1 { "browser" } else { "browsers" }
                    ),
                    data: None,
                });
            }
        }
        state.browsers_starting += 1;
        Ok(PlaceInTheBudget {
            hosting: Some(hosting.clone()),
        })
    }

    /// The browser started, and is listed while `state` is held: it counts from now on.
    fn started(mut self, state: &mut State) {
        if self.hosting.take().is_some() {
            state.browsers_starting -= 1;
        }
    }
}

impl Drop for PlaceInTheBudget {
    /// It did not start: its place is free.
    fn drop(&mut self) {
        if let Some(hosting) = self.hosting.take() {
            hosting.state().browsers_starting -= 1;
        }
    }
}

/// The folder of this machine an act of a browser's names (#2020): the chat's folder an upload
/// reads from, or one a download is brought into.
fn folder_named(act: &purlis_session_protocol::browsing::Act) -> Option<&str> {
    use purlis_session_protocol::browsing::Act;
    match act {
        Act::Upload { from, .. } => Some(from.as_deref().unwrap_or_default()),
        Act::SaveDownload { into, .. } => Some(into.as_deref().unwrap_or_default()),
        _ => None,
    }
}

/// **Whether `folder` is inside `project`**, each as the kernel names it (#2020), or why not.
fn in_its_project(folder: &Path, project: &Path) -> Result<(), String> {
    let outside = || {
        "a browser's files are read from and written to its own project's folders alone".to_owned()
    };
    if !folder.is_absolute() {
        return Err(outside());
    }
    let (Ok(folder), Ok(project)) = (folder.canonicalize(), project.canonicalize()) else {
        return Err(outside());
    };
    if folder.starts_with(&project) {
        Ok(())
    } else {
        Err(outside())
    }
}

/// The refusal of a browser that did not start (#2899): `no_engine_sandbox` where its engine
/// cannot make its sandbox here, `not_started` for anything else; in the binary's words.
fn browser_not_started(why: crate::browsers::NotStarted) -> Refusal {
    match why {
        crate::browsers::NotStarted::NoEngineSandbox(why) => Refusal {
            code: session::NO_ENGINE_SANDBOX.into(),
            why,
            data: None,
        },
        crate::browsers::NotStarted::Failed(why) => not_started(why),
    }
}

fn not_started(why: String) -> Refusal {
    Refusal {
        code: session::NOT_STARTED.into(),
        why,
        data: None,
    }
}

/// **What the host's life with a window that may come back reads and does** (#2006,
/// `crate::lifetime`).
impl Hosting {
    /// The window that started this host has gone: from now on a host with no window linked
    /// waits only as long as the grace period for one to come back.
    pub(crate) fn its_starter_went(&self) {
        let mut state = self.state();
        state.had_a_window = true;
        if state.windows.is_empty() && state.windowless_since.is_none() {
            state.windowless_since = Some(Instant::now());
        }
    }

    /// **Whether nothing keeps this runner's host from being idle** (ADR 0089 §9, as amended on
    /// 2026-10-27; #3980): no program that has not ended, a chat waiting on the person between
    /// turns and any browser, one holding an Ask among them, no start or saving under way, and no
    /// link holding a project. A project held by this host as its home alone keeps no host
    /// (#10618): once a newer version is there, that one is its home as soon as this one ends.
    pub(crate) fn nothing_running(&self) -> bool {
        let state = self.state();
        state.programs.values().all(|hosted| hosted.ended)
            && state.starting.is_empty()
            && state.browsers_starting == 0
            && state.saving.is_empty()
            && state.projects.values().all(|held| held.links.is_empty())
    }

    /// Whether this host has nothing more to wait for at `now`: no window is linked since one
    /// was, and either nothing is left a window could come back for, or the grace period has
    /// passed since the last one went.
    pub(crate) fn nobody_to_come_back_for(&self, grace: Duration, now: Instant) -> bool {
        let state = self.state();
        let nothing_kept =
            state.projects.is_empty() && state.saving.is_empty() && state.programs.is_empty();
        let waited_out = state
            .windowless_since
            .is_some_and(|since| now.saturating_duration_since(since) >= grace);
        state.windows.is_empty() && state.had_a_window && (nothing_kept || waited_out)
    }

    /// When the next grace period passes, if one is running: a project's no link holds, or the
    /// host's own with no window.
    pub(crate) fn next_grace_ends(&self, grace: Duration) -> Option<Instant> {
        let state = self.state();
        state
            .unheld_since
            .values()
            .copied()
            .chain(state.windowless_since)
            .min()
            .map(|since| since + grace)
    }

    /// Lets go of every project no link has held for `grace` by `now`, as a quit would (#2006,
    /// #2262): its programs end all at once, running or ended, each kept as ended by a quit,
    /// then its confinements, its saving, its hook channel and its board go. Waits for the
    /// programs as [`Self::end_all`] does: off the runtime.
    pub(crate) fn let_go_of_what_nobody_came_back_for(&self, grace: Duration, now: Instant) {
        let (hosted, confinements, held, saving) = {
            let mut state = self.state();
            let due: Vec<HeldAt> = state
                .unheld_since
                .iter()
                .filter(|(at, since)| {
                    now.saturating_duration_since(**since) >= grace
                        && state.projects.get(*at).is_none_or(|held| !held.is_held())
                })
                .map(|(at, _)| at.clone())
                .collect();
            if due.is_empty() {
                return;
            }
            for at in &due {
                state.unheld_since.remove(at);
            }
            let ids: Vec<String> = state
                .programs
                .iter()
                .filter(|(_, hosted)| due.contains(&hosted.at))
                .map(|(id, _)| id.clone())
                .collect();
            let (hosted, confinements) = take_as_a_quit(&mut state, &ids);
            let held: Vec<Held> = due
                .iter()
                .filter_map(|at| state.projects.remove(at))
                .collect();
            self.home_asks_let_go(&mut state, &due);
            let saving: Vec<Box<dyn Saving>> = due
                .iter()
                .filter_map(|at| state.saving.remove(at))
                .collect();
            (hosted, confinements, held, saving)
        };
        // Saving first, as at a quit: nothing starts a save of a project whose chats are ending.
        drop(saving);
        stop_together(
            hosted
                .iter()
                .map(|hosted| Arc::clone(&hosted.running))
                .collect(),
            Instant::now() + ENDS_WITHIN,
        );
        drop(confinements);
        drop(held);
        drop(hosted);
    }

    /// Resolves once something a window's coming back depends on has changed.
    pub(crate) async fn changed(&self) {
        self.inner.changed.notified().await;
    }
}

/// How long [`Hosting::end_all`] gives every program, together, to end and have its end kept.
pub const ENDS_WITHIN: Duration = Duration::from_secs(5);

/// Why a start that lands as the host ends every program is refused (#6700).
const STOPPING: &str = "the session host is stopping, so it starts nothing more";

/// Why what is typed as the host leaves its programs to the next one is refused (#10601).
const TYPES_NOTHING_MORE: &str =
    "the session host is starting again, so this was not typed; type it again in a moment";

impl Hosting {
    /// Ends every program, all at once, and returns once they are gone and each chat's end is
    /// kept, or [`ENDS_WITHIN`] has passed: what the host does as it stops, so a quit still ends
    /// every chat. From the moment it is called no program starts (#6700).
    ///
    /// The host record is emptied only where every chat's end was kept in time (#6700): one
    /// still being written when the time runs out, or never told, is left in it, so the next
    /// host settles that chat as the crash it is rather than nobody settling it at all. That
    /// holds across calls: a call that finds no program left (the host stopping serving after
    /// a window's quit, or a `SIGTERM` while a quit still waits) waits for, and counts, the ends
    /// an earlier call took and has not seen kept, and empties nothing while any is left.
    pub fn end_all(&self) {
        self.end_each(|_| true);
    }

    /// [`Self::end_all`], of the programs `ends` picks alone, and of every confinement no
    /// program runs in.
    fn end_each(&self, ends: impl Fn(&str) -> bool) {
        let deadline = Instant::now() + ENDS_WITHIN;
        // Saving first: nothing starts a save of a project whose chats are being ended.
        let saving: Vec<Box<dyn Saving>> = self
            .state()
            .saving
            .drain()
            .map(|(_, saving)| saving)
            .collect();
        drop(saving);
        let (hosted, confinements) = {
            let mut state = self.state();
            state.ending_all = true;
            let ids: Vec<String> = state
                .programs
                .keys()
                .filter(|id| ends(id))
                .cloned()
                .collect();
            let (hosted, mut confinements) = take_as_a_quit(&mut state, &ids);
            state
                .ends_unkept
                .extend(hosted.iter().filter_map(|hosted| hosted.end_kept.clone()));
            confinements.extend(take_confinements(&mut state, |owner| match owner {
                Owner::Program(program) => ends(program),
                Owner::Link(_) => true,
            }));
            (hosted, confinements)
        };
        stop_together(
            hosted.into_iter().map(|hosted| hosted.running).collect(),
            deadline,
        );
        // Each chat's proxy ends with the programs: no chat reaches anything once the host has.
        drop(confinements);
        // Each chat's end is written on a thread of its own once its program is reaped: the
        // host waits for it, as its process ending would end that thread mid-write (#6700).
        // Every call waits for every end any call took, its own and an earlier one's alike.
        let unkept = || {
            let mut state = self.state();
            state
                .ends_unkept
                .retain(|kept| !kept.load(Ordering::Acquire));
            state.ends_unkept.len()
        };
        while unkept() > 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        let Some(host_record) = &self.inner.host_record else {
            return;
        };
        // No end is added once the first call has begun (no program starts), and a kept end
        // stays kept, so none left now means none is ever written to the record after it is
        // emptied, whichever call empties it.
        match unkept() {
            // Every program was ended as the host stopped, and its end told: there is nothing
            // for the next host to settle (#2007).
            0 if self.state().programs.is_empty() => host_record.empty(),
            // The rest run on, and stay noted for the next host.
            0 => {}
            left => crate::say(&format!(
                "{left} of the chats ended as the host stopped had no end kept within {}s; the \
                 next host settles each as ended by its crash",
                ENDS_WITHIN.as_secs()
            )),
        }
    }

    /// **Settles what the last host left running** (#2007, ADR 0068 §3), and answers how many
    /// programs that was. The host record is read, and each program it says that host
    /// started and never ended is ended by what runs programs where its process is still the
    /// one started ([`Run::end_what_was_left`]), and told to the binary, which keeps its end as
    /// a crash's ([`Record::left_by_its_last_host`]). Called once, as the host starts serving,
    /// under its lock and before anyone is served. Nothing for a host kept in memory only.
    pub fn take_over_from_the_last_host(&self) -> usize {
        let Some(host_record) = &self.inner.host_record else {
            return 0;
        };
        let left = host_record.take_over();
        let mut settled = 0;
        let mut ended = Vec::new();
        // Nothing runs while every agent is stopped: a stop its host did not live to finish is
        // finished here.
        let all_stopped = self.is_stopped_anywhere();
        #[cfg(target_os = "linux")]
        let takes_back = self.keeps_programs() && !all_stopped;
        #[cfg(target_os = "linux")]
        let mut ready = if takes_back {
            self.ready_to_take_back(&left)
        } else {
            self.only_notes_where_they_worked(&left);
            HashMap::new()
        };
        for program in &left {
            #[cfg(target_os = "linux")]
            if let Some(ready) = ready.remove(&program.program) {
                match self.take_back_from_the_last_host(program, ready) {
                    Ok(()) => continue,
                    Err(why) => crate::say(&format!(
                        "chat {} of {} could not run on: {why}",
                        program.number,
                        program.project_path.display()
                    )),
                }
            }
            settled += 1;
            // Only the very process that was started, asked before it is ended: a number that is
            // another process's by now is of nothing this host ended (#10603).
            ended.extend(program.still_running());
            // Before it is settled, so it is settled once; each after it stays noted until it is
            // come to, for the next host where this one is killed first.
            self.keeps_what_it_ran_as(program);
            if all_stopped {
                self.keeps_the_stop_of_what_was_left(program);
            }
            host_record.ended(&program.program);
            self.inner.run.end_what_was_left(program);
            self.record().left_by_its_last_host(program);
            #[cfg(target_os = "linux")]
            if takes_back {
                self.is_not_taken_back(program);
            }
        }
        #[cfg(target_os = "linux")]
        self.let_go_of_what_nobody_took();
        // Where nothing was left running too: a chat that had ended may have had its route held still.
        let mut projects: Vec<&Path> = left.iter().map(|one| one.project_path.as_path()).collect();
        projects.sort_unstable();
        projects.dedup();
        self.inner.compose.sweeps_routes(&projects, &ended);
        if settled > 0 {
            host_record.write_again();
            crate::say(&format!(
                "the last session host ended without ending {settled} of its programs; each is \
                 settled as ended by its crash"
            ));
        }
        settled
    }
}

/// Stops every one of `programs` at once, and returns once they are gone or `deadline` has
/// passed.
fn stop_together(programs: Vec<Arc<dyn Running>>, deadline: Instant) {
    let ending: Vec<_> = programs
        .into_iter()
        .filter_map(|running| {
            std::thread::Builder::new()
                .name("purlisd-ending".into())
                .spawn(move || running.stop())
                .ok()
        })
        .collect();
    for thread in ending {
        while !thread.is_finished() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

/// What a host whose project hears no hooks answers an undo: it records no turn there.
pub(crate) fn records_no_turns() -> Refusal {
    Refusal {
        code: session::NOT_ALLOWED.into(),
        why: "this host records no turns of its chats, so it has none to undo".into(),
        data: None,
    }
}

/// **An answer this host is at work on**, under the claim of its id. However the work ends, a
/// panic among the ways, its claim goes, and an ask it was taken for is open to another answer.
struct AtWork {
    hosting: Hosting,
    action: String,
    /// The project and the ask it was taken for, until that is told how it ended.
    taken: Option<(String, String)>,
    /// Whether this is the first this host hears of it: not one whose outcome it had kept.
    fresh: bool,
    /// Whom to tell that its id is on disk, so it is not done twice (#10351).
    kept: Option<tokio::sync::oneshot::Sender<()>>,
}

impl Drop for AtWork {
    fn drop(&mut self) {
        self.ended(&AskOutcome::NotKnown {});
        self.hosting.state().asks.unclaim(&self.action);
    }
}

impl AtWork {
    /// The ask it was taken for is told it ended as `outcome`, once.
    fn ended(&mut self, outcome: &AskOutcome) {
        if let Some((project, ask)) = self.taken.take() {
            self.hosting.an_answer_ended(&project, &ask, outcome);
        }
    }

    /// Keeps `outcome` as what `named` came to, off the runtime.
    async fn keep(&self, named: Named<'_>, outcome: &AskOutcome) {
        let (answers, now) = (
            Arc::clone(&self.hosting.inner.answers),
            self.hosting.asks_now(),
        );
        let (action, by, words) = (
            named.action.to_owned(),
            named.by.to_owned(),
            named.words.to_owned(),
        );
        let outcome = outcome.clone();
        let _ = tokio::task::spawn_blocking(move || {
            let named = Named {
                action: &action,
                by: &by,
                words: &words,
            };
            answers.end(named, now, &outcome);
        })
        .await;
    }

    /// Writes that work on `named` begins, durably and off the runtime, and tells whoever waits for
    /// that.
    async fn begin(
        &mut self,
        named: Named<'_>,
        now: u64,
    ) -> Result<std::io::Result<Known>, tokio::task::JoinError> {
        let answers = Arc::clone(&self.hosting.inner.answers);
        let (action, by, words) = (
            named.action.to_owned(),
            named.by.to_owned(),
            named.words.to_owned(),
        );
        let begun = tokio::task::spawn_blocking(move || {
            let named = Named {
                action: &action,
                by: &by,
                words: &words,
            };
            answers.begin(named, now)
        })
        .await;
        if matches!(begun, Ok(Ok(Known::New)))
            && let Some(kept) = self.kept.take()
        {
            let _ = kept.send(());
        }
        begun
    }

    /// What `answer` comes to: its id is this call's alone to work on.
    async fn carry_an_answer_through(
        &mut self,
        by: &By,
        chat: &str,
        ask: &str,
        answer: &str,
        once: &AnswerOnce,
        words: &str,
    ) -> AskOutcome {
        let hosting = self.hosting.clone();
        let by_word = by.word();
        let named = Named {
            action: &once.action,
            by: &by_word,
            words,
        };
        match hosting.inner.answers.known(named) {
            Known::New => self.fresh = true,
            Known::Ended(outcome) => return outcome,
            Known::Begun => return AskOutcome::NotKnown {},
            Known::ForOthers => return another_answers_id(),
        }
        let now = hosting.asks_now();
        let not_taken = {
            let mut state = hosting.state();
            let taken = state.asks.accept(by, chat, ask, answer, once, now);
            match taken {
                Ok(()) => {
                    self.taken = Some((once.project.clone(), ask.to_owned()));
                    None
                }
                Err(outcome) => {
                    // Another answer is first only once it has landed: until then it may still
                    // fail, and this one, sent again, be the first.
                    let settled = !matches!(outcome, AskOutcome::AnsweredElsewhere { .. })
                        || !state.asks.is_being_answered(&once.project, ask);
                    Some((outcome, settled))
                }
            }
        };
        if let Some((outcome, settled)) = not_taken {
            if settled {
                self.keep(named, &outcome).await;
            }
            return outcome;
        }
        // The id is on disk before anything is done for it.
        let outcome = match self.begin(named, now).await {
            Ok(Ok(Known::New)) => hosting.carried_out(by, &once.project, ask, answer).await,
            Ok(Ok(_)) | Err(_) => AskOutcome::NotKnown {},
            Ok(Err(why)) => {
                let outcome = AskOutcome::Refused {
                    why: format!("this answer could not be written down first ({why})"),
                };
                self.ended(&outcome);
                return outcome;
            }
        };
        self.keep(named, &outcome).await;
        self.ended(&outcome);
        outcome
    }
}

#[cfg(test)]
mod an_answer_at_work {
    use purlis_session_protocol::asks::AskChoice;

    use super::*;

    fn once(digest: &str, seen_at: u64) -> AnswerOnce {
        AnswerOnce {
            action: "01JB2Z3V5K7M9P1R3T5W7Y9A1D".into(),
            store: "S".into(),
            project: "P".into(),
            digest: digest.into(),
            seen_at,
        }
    }

    fn an_ask() -> AskShown {
        AskShown {
            ask: "A".into(),
            chat: 3,
            chain: Vec::new(),
            says: "Run ls".into(),
            choices: vec![AskChoice {
                id: "deny".into(),
                label: "Deny".into(),
                allows: false,
                in_the_window: false,
            }],
            risk: None,
            since: None,
            expires: None,
            timed_out: None,
            elicits_a_secret: false,
        }
    }

    /// The answer is taken, and its phone is in no record by the time it would be handed over.
    #[tokio::test]
    async fn an_ask_taken_for_a_phone_removed_before_the_hand_over_is_the_windows_again() {
        let folder = tempfile::tempdir().unwrap();
        let hosting = Hosting::new(crate::ComposesNothing).keeping_phones_in(folder.path(), "HOME");
        let by = By {
            phone: Some("01JB2Z3V5K7M9P1R3T5W7Y9A2A".into()),
            ..By::scope(Scope::Phone)
        };

        is_the_windows_again(&hosting, by, no_longer_paired()).await;
    }

    /// The answer is taken, and the press retires the key that signed it before it is handed over.
    #[tokio::test]
    async fn an_ask_taken_for_a_phone_whose_key_was_retired_before_the_hand_over_is_the_windows_again()
     {
        use crate::phones::{Gave, HeldKey, PhoneRecord, words_of};
        use purlis_client_protocol::{KeyIs, Unlock};
        let folder = tempfile::tempdir().unwrap();
        let hosting = Hosting::new(crate::ComposesNothing).keeping_phones_in(folder.path(), "HOME");
        let device = "01JB2Z3V5K7M9P1R3T5W7Y9A2A";
        let record = PhoneRecord {
            device: device.into(),
            name: "Sam's iPhone".into(),
            link_key: "aa".into(),
            device_key: "bb".into(),
            approves: HeldKey::ApprovalKey {
                key: "cc".into(),
                unlock: Unlock::Face,
            },
            waiting: None,
            gave: Gave::default(),
            paired_at: 5,
            last_seen: None,
        };
        hosting.phones().unwrap().add(record).unwrap();
        let by = By {
            phone: Some(device.into()),
            signed_by: Some("the key it had".into()),
            ..By::scope(Scope::Phone)
        };

        let retired = AskOutcome::Refused {
            why: words_of(KeyIs::Retired).into(),
        };
        is_the_windows_again(&hosting, by, retired).await;
    }

    /// An answer `by` a phone, taken and then not handed over, comes to `expected`, and its ask is
    /// the window's to answer again.
    async fn is_the_windows_again(hosting: &Hosting, by: By, expected: AskOutcome) {
        let now = hosting.asks_now();
        let held = hosting
            .state()
            .asks
            .hold(1, "P", vec![an_ask()], now, &mut |_, _| true)
            .unwrap();
        let once = once(&held[0].digest, now);
        let answer = once.clone();
        let outcome = hosting
            .worked_once(
                once.action.clone(),
                "words".into(),
                None,
                move |mut working, words| async move {
                    let came_to = working
                        .carry_an_answer_through(&by, "3", "A", "deny", &answer, &words)
                        .await;
                    (working, came_to)
                },
            )
            .await;

        assert_eq!(outcome, expected);
        assert!(!hosting.state().asks.is_being_answered("P", "A"));
        assert_eq!(
            hosting
                .state()
                .asks
                .accept(&By::scope(Scope::LocalUi), "3", "A", "deny", &once, now),
            Ok(())
        );
    }

    #[tokio::test]
    async fn work_that_panics_leaves_its_ask_and_its_id_free() {
        let hosting = Hosting::new(crate::ComposesNothing);
        let take = |once: &AnswerOnce| {
            hosting
                .state()
                .asks
                .accept(&By::scope(Scope::Approval), "3", "A", "deny", once, 11)
        };
        let held = hosting
            .state()
            .asks
            .hold(1, "P", vec![an_ask()], 10, &mut |_, _| true)
            .unwrap();
        let once = once(&held[0].digest, 10);
        let claimed = hosting.state().asks.claim(&once.action, "words");
        assert!(matches!(claimed, Claimed::Mine(_)));
        take(&once).unwrap();
        let working = AtWork {
            hosting: hosting.clone(),
            action: once.action.clone(),
            taken: Some(("P".into(), "A".into())),
            fresh: true,
            kept: None,
        };

        let ended = tokio::spawn(async move {
            let _working = working;
            panic!("the work failed");
        })
        .await;

        assert!(ended.is_err());
        let again = hosting.state().asks.claim(&once.action, "words");
        assert!(matches!(again, Claimed::Mine(_)));
        assert_eq!(take(&once), Ok(()));
    }
}

#[cfg(test)]
mod a_browsers_folders {
    use std::path::Path;

    use super::{folder_named, in_its_project};
    use purlis_session_protocol::browsing::Act;

    /// A project, with a chat's folder in it, and a folder beside it outside it.
    fn places() -> (tempfile::TempDir, std::path::PathBuf, std::path::PathBuf) {
        let made = tempfile::tempdir().expect("a directory");
        let project = made.path().join("project");
        std::fs::create_dir_all(project.join("workspaces/app")).expect("made");
        std::fs::create_dir_all(made.path().join("elsewhere")).expect("made");
        (made, project.clone(), project.join("workspaces/app"))
    }

    #[test]
    fn a_folder_an_act_names_is_one_of_the_browsers_own_project_or_the_act_is_refused() {
        let (made, project, chat) = places();
        assert!(in_its_project(&chat, &project).is_ok());
        assert!(in_its_project(&project, &project).is_ok());
        for outside in [
            made.path().join("elsewhere"),
            chat.join("../../../elsewhere"),
            Path::new("workspaces/app").to_path_buf(),
            made.path().join("not-there"),
        ] {
            assert!(in_its_project(&outside, &project).is_err(), "{outside:?}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_reached_through_a_link_out_of_the_project_is_refused() {
        let (made, project, _chat) = places();
        std::os::unix::fs::symlink(made.path().join("elsewhere"), project.join("away"))
            .expect("linked");
        assert!(in_its_project(&project.join("away"), &project).is_err());
    }

    #[test]
    fn only_an_upload_and_a_save_name_a_folder_and_one_that_names_none_names_the_empty_one() {
        let upload = Act::Upload {
            target: "e1".into(),
            files: vec!["a".into()],
            from: None,
        };
        assert_eq!(folder_named(&upload), Some(""));
        assert!(in_its_project(Path::new(""), Path::new("/")).is_err());
        let save = Act::SaveDownload {
            download: "d1".into(),
            to: "a".into(),
            into: Some("/p".into()),
        };
        assert_eq!(folder_named(&save), Some("/p"));
        assert_eq!(folder_named(&Act::Pages), None);
    }
}

#[cfg(all(test, unix))]
mod a_forge_stream_carried {
    use super::carry_forge_stream;
    use purlis_session_protocol::forge::{Door, Header};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// **A chat's forge connection the link cannot carry is answered `502`** (#8734), in HTTP,
    /// as both doors start with a request: never ended with no answer at all.
    #[tokio::test]
    async fn a_connection_the_link_cannot_carry_is_answered_502() {
        let (mut chat, far) = tokio::io::duplex(4096);
        let header = Header::new(Door::Plain, "01J9RUN0000000000000000000").unwrap();
        let failed = async {
            Err::<tokio::io::DuplexStream, _>(std::io::Error::other("the link has ended"))
        };

        carry_forge_stream(far, failed, header).await;

        let mut answer = String::new();
        chat.read_to_string(&mut answer).await.unwrap();
        assert!(answer.starts_with("HTTP/1.1 502 "), "{answer:?}");
        let (head, body) = answer.split_once("\r\n\r\n").expect("a head and a body");
        assert!(
            head.contains(&format!("Content-Length: {}\r\n", body.len())),
            "its length is its body's: {answer:?}"
        );
    }

    /// **A stream that does not open within its deadline is answered `502`** (#8734): a link that
    /// never answers holds no door's place for ever.
    #[tokio::test(start_paused = true)]
    async fn a_connection_whose_stream_never_opens_is_answered_502_at_its_deadline() {
        let (mut chat, far) = tokio::io::duplex(4096);
        let header = Header::new(Door::Plain, "01J9RUN0000000000000000000").unwrap();
        let never = std::future::pending::<Result<tokio::io::DuplexStream, std::io::Error>>();

        carry_forge_stream(far, never, header).await;

        let mut answer = String::new();
        chat.read_to_string(&mut answer).await.unwrap();
        assert!(answer.starts_with("HTTP/1.1 502 "), "{answer:?}");
    }

    /// A stream that opens is sent its header, then carries the connection both ways.
    #[tokio::test]
    async fn a_connection_the_link_carries_reaches_it_after_its_header() {
        let (mut chat, far) = tokio::io::duplex(4096);
        let (link, mut window) = tokio::io::duplex(4096);
        let header = Header::new(Door::Plain, "01J9RUN0000000000000000000").unwrap();
        let carried = tokio::spawn(carry_forge_stream(
            far,
            async { Ok::<_, std::io::Error>(link) },
            header.clone(),
        ));

        chat.write_all(b"ping").await.unwrap();
        let mut sent = vec![0u8; header.to_bytes().len() + 4];
        window.read_exact(&mut sent).await.unwrap();
        assert_eq!(&sent[..header.to_bytes().len()], &header.to_bytes()[..]);
        assert_eq!(&sent[header.to_bytes().len()..], b"ping");
        window.write_all(b"pong").await.unwrap();
        let mut back = [0u8; 4];
        chat.read_exact(&mut back).await.unwrap();
        assert_eq!(&back, b"pong");
        drop((chat, window));
        carried.await.unwrap();
    }
}
