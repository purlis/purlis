// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **How long each step of a remote start takes** (#7182), and **the contract its lines keep**
//! (#7864, decided in #7189): a [`tracing`] span per step, named and closed with its elapsed
//! milliseconds as one line in the local diagnostic log.
//!
//! Local only (ADR 0075: no telemetry): nothing here leaves the machine, and nothing here is a
//! store of its own: the lines go to the 7-day diagnostic log (`charter.<date>.log`) and nowhere
//! else.
//!
//! ```text
//! purlis: step ssh_forward_open done after 412 ms (pool: lab)
//! purlis: step runner_start done after 38 ms (parent: container_check)
//! purlis: step link_dial refused after 2210 ms (pool: lab, cause: refused, attempt: 3)
//! purlis: step harness_spawn done after 95 ms (start: 01JD3Q4M0R8W2ZK7A6F1B9CXYE)
//! ```
//!
//! **The contract** (#7864):
//!
//! - **The names** are [`Name`]'s, listed once in [`Name::ALL`]: renaming one is a breaking
//!   change, with a changelog line. A `docker` call's line ([`begin_debug`]) is not part of it.
//! - **The levels**: `done`, `cancelled` and `gave_up` at `info`; `refused` at `warn`. A `docker`
//!   call's line is `debug`, however it ended.
//! - **Always**: `step`, `outcome`, `ms`. **Where known**: `pool` (the pool's alias), `parent`,
//!   a typed `cause` ([`Cause`], on a step that was not done), `attempt`, and `start`, the id the
//!   window's Start made ([`StartId`]), which goes over the link to the runner in the start it
//!   asks for, so the host's `harness_spawn` line there carries it too. A step names the Start
//!   only while that Start runs (#7927): work it hands on that runs after it ends, a kept link's
//!   redial among them, names none. A step begun for it, and every step inside that step, names
//!   it to the end, however late it ends, as does a step told its Start ([`Step::of_start`]).
//! - **Never** a host, a user, a path, a `docker` argument or a token. A pool's alias is written
//!   only where it has the shape of a pool's name (lower-case letters, digits and dashes), and a
//!   start's id only where it has the shape of one, so a value of any other shape, handed in by
//!   mistake or by a peer, is left out of the line.
//!
//! **A step that is not closed ends `refused`.** The guard is dropped on every `?` and every
//! early return, so its default is the failing way out; a success says [`Step::done`]. Two more
//! ways out are not refusals: [`Step::cancelled`] (the person cancelled it) and
//! [`Step::gave_up`] (the wait ran out while the work it waits for may still finish), and
//! [`Step::quiet`] writes nothing, for a step that found nothing to do. A miss that is the
//! answer (an inspect that finds no container) is a success of the step: the step is done and its
//! caller reads the answer.
//!
//! **A step inside another names it**: a `parent` field on its line. The parent's time contains
//! its children's, so a table that sums every line counts them twice; **sum the lines with no
//! parent**. A step begun while another runs names it on its own, wherever the work crosses a
//! thread or a task, as long as the crossing carries the [`Context`] ([`Step::inside`],
//! [`Step::context`], [`current`]). A parent is named only while it still runs. A `docker` call
//! ([`begin_debug`]) is inside whichever step made it and names none: it is a `debug` line,
//! never part of a sum. A step in another process's log (the host's `harness_spawn`, on the
//! runner) is in another sum, joined to this one by its `start`.
//!
//! The default log carries the shape of a start; Settings › Diagnostics' "Detailed remote log
//! for one hour" lets `purlis::step`'s `debug` lines through, every `docker` call among them.
//!
//! Hold the guard from [`begin`] for the step's length. It works across `.await`s, as it times
//! wall-clock from creation to drop.

use std::cell::RefCell;
use std::future::Future;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// The target of every step's line, so a filter or a test finds them alone.
pub const TARGET: &str = "purlis::step";

/// **A step of the contract, by its name** (#7864). Renaming one is a breaking change: a person's
/// grep, a filter or a table that reads the log finds it by this word.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Name {
    /// Lock, resolve, `ssh -L` spawn, wait for the socket (`sshroute/forward.rs`).
    SshForwardOpen,
    /// The `docker info` that pins the engine, through the forward (`sshroute/connect.rs`).
    EnginePinCheck,
    /// The runner container's check before each link (`Docker::resumed`).
    ContainerCheck,
    /// `docker start` of a stopped runner (`Docker::resumed`).
    RunnerStart,
    /// One try of a kept link to another host: its connector and its handshake, with its
    /// `attempt` since the link was last up and, where it failed, its `cause`
    /// (`hostlink::keep_linked`).
    LinkDial,
    /// A link's check (`host/connector.rs`).
    LinkCheck,
    /// The checked copy of Docker's settings (`host/connector.rs`).
    LinkPrepare,
    /// Spawning `docker exec -i … purlis bridge` (`host/connector.rs`).
    LinkExecSpawn,
    /// Hello, encrypted handshake, session proof (`hostlink::connect_kept`).
    LinkHandshake,
    /// A one-off link's whole making (`runnerlinks.rs`).
    FirstLink,
    /// The pool's profile check and keep, before the harness starts (`chats.rs`).
    ProfileReady,
    /// The window's hold of a project on its host, the runner's for a pool (`hostedsessions.rs`).
    HoldProject,
    /// The window's send of a repository's code to the host (`hostedsessions.rs::send_code`).
    CodeSend,
    /// The window's wait for `StartProgram`, over the link and relay (`hostedsessions.rs`).
    StartProgramCall,
    /// The host's own start of the program, on the runner for a pool (`host/hosting.rs`).
    HarnessSpawn,
    /// A browser engine's whole prepare (`browser-engine`).
    BrowserEnginePrepare,
    /// A browser engine's download, inside its prepare (`browser-engine`).
    BrowserEngineDownload,
    /// The engine's process start until it answers (`browser-engine`).
    BrowserEngineStart,
    /// From the engine answering until its first page is attached and its frames known
    /// (`browser-engine`'s `drive::Browser`).
    BrowserFirstPage,
    /// From a view's stream being drawn until its first frame or chunk is (`hostedsessions.rs`).
    ViewFirstFrame,
    /// A profile's sign-in on a pool's runner, from Sign in until its login is started and
    /// driven, or refused ([`sign_in::START`], `poolprofiles.rs`).
    ProfileSignInStart,
    /// From the login's start until its page or device code is told to the window
    /// ([`sign_in::ADDRESS`], `profilestore/sign_in/driven.rs`).
    ProfileSignInAddress,
    /// From its page, or the login's start in the runner's terminal, until the runner says it is
    /// signed in ([`sign_in::DONE`], `profilestore/sign_in/driven.rs`).
    ProfileSignInDone,
    /// A runner image's download by its digest, where the engine lacks it (#8489): as a runner is
    /// made, and in doctor's fix (`dockerpool.rs`, `Docker::declared` and `Docker::pull`).
    ImagePull,
    /// A send of code waiting for the link to its runner to come back (#9347).
    LinkWait,
    /// A send of code starting over, what the runner held of it being of no use (#9355).
    CodeResend,
    /// The cut of a dispatched chat's branch folder: the remote asked for its branch, the fetch
    /// and the checkout (#10245, `handoff.rs`).
    WorktreeCut,
    /// A branch folder taken back, its chat not having started (#10245, `handoff.rs`).
    WorktreeTakeBack,
    /// A start waiting past its pool's answer wait on a runner that keeps its link and has not
    /// answered, inside the step that waits (#10245, `hostedsessions.rs`).
    RunnerBusy,
    /// A start waiting on another chat's send of the same code to the same runner, with how much
    /// of that send has gone (#10411, `runnercode/turns.rs`).
    CodeWait,
    /// A send of code or a start waiting while its runner makes room on its disk, inside the step
    /// that waits (#10752, `hostedsessions.rs`).
    MakingRoom,
}

impl Name {
    /// Every step of the contract: those of a start in the order it meets them, then each added
    /// since at the end, as the contract grows.
    pub const ALL: [Name; 31] = [
        Name::SshForwardOpen,
        Name::EnginePinCheck,
        Name::ContainerCheck,
        Name::RunnerStart,
        Name::LinkDial,
        Name::LinkCheck,
        Name::LinkPrepare,
        Name::LinkExecSpawn,
        Name::LinkHandshake,
        Name::FirstLink,
        Name::ProfileReady,
        Name::HoldProject,
        Name::CodeSend,
        Name::StartProgramCall,
        Name::HarnessSpawn,
        Name::BrowserEnginePrepare,
        Name::BrowserEngineDownload,
        Name::BrowserEngineStart,
        Name::BrowserFirstPage,
        Name::ViewFirstFrame,
        Name::ProfileSignInStart,
        Name::ProfileSignInAddress,
        Name::ProfileSignInDone,
        Name::ImagePull,
        Name::LinkWait,
        Name::CodeResend,
        Name::WorktreeCut,
        Name::WorktreeTakeBack,
        Name::RunnerBusy,
        Name::CodeWait,
        Name::MakingRoom,
    ];

    /// The step's word, as its line says it.
    pub const fn as_str(self) -> &'static str {
        match self {
            Name::SshForwardOpen => "ssh_forward_open",
            Name::EnginePinCheck => "engine_pin_check",
            Name::ContainerCheck => "container_check",
            Name::RunnerStart => "runner_start",
            Name::LinkDial => "link_dial",
            Name::LinkCheck => "link_check",
            Name::LinkPrepare => "link_prepare",
            Name::LinkExecSpawn => "link_exec_spawn",
            Name::LinkHandshake => "link_handshake",
            Name::FirstLink => "first_link",
            Name::ProfileReady => "profile_ready",
            Name::HoldProject => "hold_project",
            Name::CodeSend => "code_send",
            Name::StartProgramCall => "start_program_call",
            Name::HarnessSpawn => "harness_spawn",
            Name::BrowserEnginePrepare => "browser_engine_prepare",
            Name::BrowserEngineDownload => "browser_engine_download",
            Name::BrowserEngineStart => "browser_engine_start",
            Name::BrowserFirstPage => "browser_first_page",
            Name::ViewFirstFrame => "view_first_frame",
            Name::ProfileSignInStart => "profile_sign_in_start",
            Name::ProfileSignInAddress => "profile_sign_in_address",
            Name::ProfileSignInDone => "profile_sign_in_done",
            Name::ImagePull => "image_pull",
            Name::LinkWait => "link_wait",
            Name::CodeResend => "code_resend",
            Name::WorktreeCut => "worktree_cut",
            Name::WorktreeTakeBack => "worktree_take_back",
            Name::RunnerBusy => "runner_busy",
            Name::CodeWait => "code_wait",
            Name::MakingRoom => "making_room",
        }
    }
}

/// **Why a step did not get done**, as a word of a fixed set, never free text (#7864): free text
/// is where a host name or a path would get in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cause {
    /// The far end could not be reached: its connector did not connect.
    Unreachable,
    /// The far end answers, but refuses: its sign-in, its Docker or its forwarding fails (#7187).
    Refused,
    /// The machine the far end is reached through presents another host key, CA or engine than
    /// the pinned one (#7187).
    HostKeyChanged,
    /// The host at the far end answered with another key than the one pinned at its pairing.
    KeyChanged,
    /// The far end is gone for good: its runner was removed outside purlis (#4149).
    Gone,
    /// The link's hello or encrypted handshake failed.
    Handshake,
    /// The wait for it ran out.
    TimedOut,
    /// What it ran over ended before it did.
    Ended,
    /// Nothing of what it moves moved for its stall bound (#3070).
    Stalled,
}

impl Cause {
    /// Every cause, each word once.
    pub const ALL: [Cause; 9] = [
        Cause::Unreachable,
        Cause::Refused,
        Cause::HostKeyChanged,
        Cause::KeyChanged,
        Cause::Gone,
        Cause::Handshake,
        Cause::TimedOut,
        Cause::Ended,
        Cause::Stalled,
    ];

    /// The cause's word, as a line says it.
    pub const fn as_str(self) -> &'static str {
        match self {
            Cause::Unreachable => "unreachable",
            Cause::Refused => "refused",
            Cause::HostKeyChanged => "host_key_changed",
            Cause::KeyChanged => "key_changed",
            Cause::Gone => "gone",
            Cause::Handshake => "handshake",
            Cause::TimedOut => "timed_out",
            Cause::Ended => "ended",
            Cause::Stalled => "stalled",
        }
    }
}

/// **The id of one Start the person pressed** (#7864): made by the window as the start begins,
/// carried on every step of it, and over the link in the start it asks for
/// (`StartProgram::start`, session protocol 1.98), so the runner's `harness_spawn` line names it
/// too and the two logs join up. A ULID's shape alone: [`StartId::parse`] takes nothing else,
/// whoever sent it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct StartId(Arc<str>);

/// How many characters a start's id has: a ULID's.
const START_ID_LENGTH: usize = 26;

/// Crockford's base32, as a ULID spells one.
const BASE32: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

impl StartId {
    /// A new id, from the operating system's generator: 26 characters of Crockford's base32.
    pub fn mint() -> StartId {
        let mut bytes = [0u8; 16];
        // The generator failing leaves a clock-made id: an id only joins two logs' lines up, and
        // one that is not unique joins too many, which nobody is harmed by.
        if getrandom::fill(&mut bytes).is_err() {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            bytes = now.to_be_bytes();
        }
        let value = u128::from_be_bytes(bytes);
        let spelled: String = (0..26)
            .rev()
            .map(|at| char::from(BASE32[((value >> (at * 5)) & 0x1f) as usize]))
            .collect();
        StartId(spelled.into())
    }

    /// `said` as a start's id, where it has the shape of one [`StartId::mint`] makes: 26
    /// characters of Crockford's base32. Anything else is none, so a peer cannot write a host,
    /// a path or a token (a hex one, a cloud key) into a line by it.
    pub fn parse(said: &str) -> Option<StartId> {
        (said.len() == START_ID_LENGTH && said.bytes().all(|b| BASE32.contains(&b)))
            .then(|| StartId(said.into()))
    }

    /// The id, as a line and the link say it.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for StartId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// `alias` where it has the shape of a pool's name (`runners::valid_pool_name`: lower-case
/// letters, digits and dashes): anything else is left out of the line.
fn pool_named(alias: &str) -> Option<String> {
    (!alias.is_empty()
        && alias.len() <= 63
        && !alias.starts_with('-')
        && alias
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'))
    .then(|| alias.to_owned())
}

/// **`$then!` at `level`**, the one match from a step's level to tracing's: tracing fixes an
/// event's level where it is written, so a level chosen at run time is matched to each here.
macro_rules! at_level {
    ($level:expr, $then:ident) => {
        match $level {
            tracing::Level::DEBUG => $then!(tracing::Level::DEBUG),
            tracing::Level::WARN => $then!(tracing::Level::WARN),
            _ => $then!(tracing::Level::INFO),
        }
    };
}

/// **Every word a written line's `outcome` may be** (#7865): what a reader of a step's time, such
/// as `purlis pool status`, checks one it was sent against.
pub const OUTCOMES: [&str; 4] = ["done", "refused", "cancelled", "gave_up"];

/// How a step ended, as its line says it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Outcome {
    /// Not closed: the failing way out of every `?` and early return.
    Refused,
    Done,
    /// The person cancelled it: not a refusal.
    Cancelled,
    /// The wait for it ran out and the caller gave up, so the work may yet finish: neither a
    /// refusal nor a success of the step.
    GaveUp,
    /// Nothing was done, so nothing is written.
    Quiet,
}

impl Outcome {
    fn word(self) -> &'static str {
        match self {
            Outcome::Refused => "refused",
            Outcome::Quiet => "quiet",
            Outcome::Done => "done",
            Outcome::Cancelled => "cancelled",
            Outcome::GaveUp => "gave_up",
        }
    }
}

/// **One step's time, as its line says it** (#7865): what a kept link tells of its last dial, so
/// the window and `purlis pool status` show where a try spent its time without reading the log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Took {
    /// The step's name, as [`Name::as_str`] says it.
    pub step: &'static str,
    /// How it ended: `done`, `refused`, `cancelled` or `gave_up`.
    pub outcome: &'static str,
    /// Its elapsed milliseconds.
    pub ms: u64,
}

/// **The times of a step and of every step begun inside it** ([`Step::timed`]), in the order
/// they ended, so each child comes before its parent. Kept whether or not the log writes them.
#[derive(Clone, Debug, Default)]
pub struct Times(Arc<Mutex<Vec<Took>>>);

impl Times {
    /// Every step's time so far.
    pub fn taken(&self) -> Vec<Took> {
        self.0.lock().map(|took| took.clone()).unwrap_or_default()
    }

    fn add(&self, took: Took) {
        if let Ok(mut taken) = self.0.lock() {
            taken.push(took);
        }
    }
}

/// A step that is running: its line is written when this is dropped, `refused` unless it was
/// ended another way ([`Step::done`], [`Step::cancelled`], [`Step::gave_up`], [`Step::quiet`]).
#[must_use = "a step is timed until its guard is dropped"]
pub struct Step {
    name: &'static str,
    started: Instant,
    span: tracing::Span,
    pool: Option<String>,
    parent: Option<&'static str>,
    cause: Option<Cause>,
    attempt: Option<u32>,
    start: Option<ForStart>,
    debug: bool,
    outcome: Outcome,
    /// Where this step's time goes as well as its line, and every step's inside it.
    times: Option<Times>,
    /// Whether this step still runs, shared with every [`Context`] made inside it, so a context
    /// kept past its step names it no more.
    running: OnceLock<Arc<AtomicBool>>,
    /// Its place among the steps under way for a Start ([`under_way_for`]), while it runs.
    under_way: Option<u64>,
}

/// **How many bytes a step has moved so far** (#3070): shared between what moves them and what
/// reads it, so a start's step line says how far a large send has got.
#[derive(Clone, Debug, Default)]
pub struct Moved(Arc<AtomicU64>);

impl Moved {
    /// The bytes moved so far.
    pub fn bytes(&self) -> u64 {
        self.0.load(Ordering::Relaxed)
    }

    /// Counts `bytes` more.
    pub fn add(&self, bytes: u64) {
        self.0.fetch_add(bytes, Ordering::Relaxed);
    }
}

/// **A step under way for a Start** (#7865): what the window says while a chat starts.
struct UnderWay {
    serial: u64,
    start: ForStart,
    name: &'static str,
    /// What it has moved of how much, where it moves bytes (#3070), and what it had moved and
    /// when, as it was told so: what its rate is over (#9928), so a resumed send's earlier
    /// bytes are no part of it.
    moving: Option<(Moved, u64, u64, Instant)>,
    /// When it began (#9928): what its rate is over.
    began: Instant,
    /// When its wait gives up, where it was told one (#9928, [`Step::gives_up_within`]).
    gives_up: Option<Instant>,
}

/// **Where a Start has got to** (#3070): the step under way for it ([`under_way_for`]), and the
/// bytes it has moved of how many, where it moves any.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Now {
    /// The step's name in the contract.
    pub name: &'static str,
    /// The bytes it has moved, and of how many.
    pub moved: Option<(u64, u64)>,
    /// How long it has run so far (#9928).
    pub took: Duration,
    /// What it has moved since it began moving, and over how long (#9928): what its rate is
    /// over, so a resumed send's bytes moved by the try before are no part of how fast it moves.
    pub this_try: Option<(u64, Duration)>,
    /// How long until its wait gives up, where it was told one (#9928): a send's share of its
    /// pool's Code send time.
    pub left: Option<Duration>,
}

impl Now {
    /// **The bytes it moves a second**, over the time it has run (#9928): none for a step that
    /// moves nothing, before a second has gone, or while nothing has moved.
    pub fn per_second(&self) -> Option<u64> {
        let (moved, took) = self.this_try?;
        let ms = u64::try_from(took.as_millis()).unwrap_or(u64::MAX);
        (ms >= 1000 && moved > 0).then(|| moved.saturating_mul(1000) / ms)
    }

    /// **How long it needs yet to move the rest**, at [`Self::per_second`] (#9928).
    pub fn needs_yet(&self) -> Option<Duration> {
        let (moved, of) = self.moved?;
        let rate = self.per_second().filter(|rate| *rate > 0)?;
        Some(Duration::from_secs(of.saturating_sub(moved).div_ceil(rate)))
    }
}

/// The steps under way for a Start, in the order they began: held in this process alone, and only
/// while each runs.
static UNDER_WAY: Mutex<Vec<UnderWay>> = Mutex::new(Vec::new());
static SERIAL: AtomicU64 = AtomicU64::new(0);

fn steps_under_way() -> std::sync::MutexGuard<'static, Vec<UnderWay>> {
    UNDER_WAY
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// **The step under way for the Start `id`**: the one begun last of those still running, while
/// the Start runs. `None` before its first step, after its last and once it is cancelled.
pub fn under_way_for(id: &StartId) -> Option<&'static str> {
    now_for(id).map(|now| now.name)
}

/// **Where the Start `id` has got to** (#3070): [`under_way_for`], with what that step has moved.
pub fn now_for(id: &StartId) -> Option<Now> {
    steps_under_way()
        .iter()
        .rev()
        .find(|one| one.start.id == *id && one.start.running().is_some())
        .map(|one| Now {
            name: one.name,
            moved: one
                .moving
                .as_ref()
                .map(|(moved, of, ..)| (moved.bytes(), *of)),
            took: one.began.elapsed(),
            this_try: one.moving.as_ref().map(|(moved, _, from, since)| {
                (moved.bytes().saturating_sub(*from), since.elapsed())
            }),
            left: one
                .gives_up
                .map(|at| at.saturating_duration_since(Instant::now())),
        })
}

/// One step a [`Context`] is inside, and whether it still runs.
#[derive(Clone)]
struct Frame {
    name: &'static str,
    running: Arc<AtomicBool>,
    times: Option<Times>,
}

/// The Start a piece of work is for, and whether it still runs for it (#7927): a [`Context`]
/// carried past its Start, as a kept link's is, names it no more, as one kept past its step names
/// that step no more. What runs for it is the Start's own [`Starting`], or, for a step begun for
/// the Start, that step ([`Step::context`]): kept past the one that ran it, it names its Start no
/// more.
#[derive(Clone)]
struct ForStart {
    id: StartId,
    running: Arc<AtomicBool>,
}

impl ForStart {
    /// For the Start `id`, running for as long as the work it is handed to: a Start a peer named,
    /// or one a step is told, whose length no [`Starting`] here holds.
    fn lasting(id: StartId) -> ForStart {
        ForStart {
            id,
            running: Arc::new(AtomicBool::new(true)),
        }
    }

    /// The Start, while it still runs.
    fn running(&self) -> Option<&ForStart> {
        self.running.load(Ordering::Acquire).then_some(self)
    }
}

thread_local! {
    /// The steps this thread is inside, innermost last.
    static INSIDE: RefCell<Vec<Frame>> = const { RefCell::new(Vec::new()) };
    /// The Start this thread works for, if any.
    static START: RefCell<Option<ForStart>> = const { RefCell::new(None) };
}

/// The Start this thread works for, while it still runs.
fn start_now() -> Option<ForStart> {
    START.with(|start| start.borrow().as_ref().and_then(ForStart::running).cloned())
}

/// The steps a piece of work is inside, and the Start it is for, carried across a thread or a
/// task (`spawn_blocking`, `tokio::spawn`) that would not see them: a step begun under
/// [`Context::run`] or [`Context::future`] names the innermost one that still runs as its
/// `parent`, and the Start as its `start`.
#[derive(Clone, Default)]
pub struct Context {
    frames: Vec<Frame>,
    start: Option<ForStart>,
}

/// The steps this thread is inside now, and the Start it works for.
pub fn current() -> Context {
    Context {
        frames: INSIDE.with(|inside| inside.borrow().clone()),
        start: start_now(),
    }
}

/// The Start this thread works for, if any, while it still runs: what the window puts in the
/// start it asks a host for, so the host's lines name it too.
pub fn start_id() -> Option<StartId> {
    start_now().map(|start| start.id)
}

/// **This thread works for the Start `id` until the answer is dropped**: what the window holds
/// for the length of a chat's start, so every step it makes, and every [`Context`] it hands to
/// another thread, names `id`. The Start it worked for before is its own again after.
///
/// **A Start that is dropped is over** (#7927), the person's Cancel among the ways: a
/// [`Context`] made inside it and carried on past it names it no more.
pub fn starting(id: StartId) -> Starting {
    let start = ForStart::lasting(id);
    let before = START.with(|now| now.replace(Some(start.clone())));
    Starting { start, before }
}

/// A Start this thread works for ([`starting`]), until it is dropped.
#[must_use = "a start is named only while it is held"]
pub struct Starting {
    start: ForStart,
    before: Option<ForStart>,
}

impl Starting {
    /// The Start's id.
    pub fn id(&self) -> &StartId {
        &self.start.id
    }
}

impl Drop for Starting {
    fn drop(&mut self) {
        self.start.running.store(false, Ordering::Release);
        let before = self.before.take();
        START.with(|start| *start.borrow_mut() = before);
    }
}

impl Context {
    /// What is running now, working for the Start `id`: the window's Start of a chat, under
    /// which every step it makes names `id`.
    pub fn of_start(id: StartId) -> Context {
        Context {
            start: Some(ForStart::lasting(id)),
            ..current()
        }
    }

    /// [`Context::of_start`] by an id a peer said, where it has the shape of one; else what is
    /// running now, with no Start.
    pub fn of_start_said(said: &str) -> Context {
        Context {
            start: StartId::parse(said).map(ForStart::lasting),
            ..current()
        }
    }

    /// These steps, for no Start: for work begun inside a Start that outlives it, as a kept
    /// link does, whose every later redial is for no Start at all.
    pub fn without_start(self) -> Context {
        Context {
            start: None,
            ..self
        }
    }

    /// Runs `then` inside these steps, for this Start.
    pub fn run<T>(&self, then: impl FnOnce() -> T) -> T {
        struct Restores(Vec<Frame>, Option<ForStart>);
        impl Drop for Restores {
            fn drop(&mut self) {
                INSIDE.with(|inside| *inside.borrow_mut() = std::mem::take(&mut self.0));
                START.with(|start| *start.borrow_mut() = self.1.take());
            }
        }
        let _restores = Restores(
            INSIDE.with(|inside| inside.replace(self.frames.clone())),
            START.with(|start| start.replace(self.start.clone())),
        );
        then()
    }

    /// Polls `work` inside these steps, each time it is polled: wherever it is polled.
    pub async fn future<T>(self, work: impl Future<Output = T>) -> T {
        let mut work = std::pin::pin!(work);
        std::future::poll_fn(|task| self.run(|| work.as_mut().poll(task))).await
    }
}

/// **The steps of a profile's sign-in on a pool's runner** (#7939), each a name of the contract
/// (#7864), so a stall in a sign-in shows in the log as the step it stalled in.
pub mod sign_in {
    use super::Name;
    /// From Sign in until the runner's login is started and driven, or refused.
    pub const START: Name = Name::ProfileSignInStart;
    /// From the login's start until its page or device code is told to the window: `refused`
    /// where it could not be followed, failed or was stopped first.
    pub const ADDRESS: Name = Name::ProfileSignInAddress;
    /// From its page, or from a login's start in the runner's terminal, until the runner says it
    /// is signed in.
    pub const DONE: Name = Name::ProfileSignInDone;
    /// Every step of a sign-in, in the order it meets them.
    pub const ALL: [Name; 3] = [START, ADDRESS, DONE];
}

/// Starts timing `name`. A step begun inside another that still runs names it as its parent,
/// and one begun for a Start names it.
pub fn begin(name: Name) -> Step {
    start(name.as_str(), None, false)
}

/// [`begin`], for a step of the pool named `alias` (the pool's own name, never its host).
pub fn begin_in(name: Name, alias: &str) -> Step {
    start(name.as_str(), pool_named(alias), false)
}

/// A line at `debug` for a call inside a step, one a start makes many of (a `docker` run,
/// `docker_<verb>`): not part of the contract, and it names no parent.
pub fn begin_debug(name: &'static str) -> Step {
    start(name, None, true)
}

fn start(name: &'static str, pool: Option<String>, debug: bool) -> Step {
    // Made only where a line would be written: a step at a level nobody reads costs a clock read.
    let span = if debug {
        if tracing::enabled!(target: TARGET, tracing::Level::DEBUG) {
            tracing::debug_span!(target: TARGET, "step", step = name)
        } else {
            tracing::Span::none()
        }
    } else if tracing::enabled!(target: TARGET, tracing::Level::INFO) {
        tracing::info_span!(target: TARGET, "step", step = name)
    } else {
        tracing::Span::none()
    };
    let (parent, times) = if debug {
        (None, None)
    } else {
        INSIDE.with(|inside| {
            let inside = inside.borrow();
            let mut running = inside
                .iter()
                .rev()
                .filter(|frame| frame.running.load(Ordering::Acquire));
            let parent = running.clone().next().map(|frame| frame.name);
            let times = running.find_map(|frame| frame.times.clone());
            (parent, times)
        })
    };
    let start = if debug { None } else { start_now() };
    let under_way = start.as_ref().map(|start| {
        let serial = SERIAL.fetch_add(1, Ordering::Relaxed);
        steps_under_way().push(UnderWay {
            serial,
            start: start.clone(),
            name,
            moving: None,
            began: Instant::now(),
            gives_up: None,
        });
        serial
    });
    Step {
        name,
        started: Instant::now(),
        span,
        pool,
        parent,
        cause: None,
        attempt: None,
        start,
        debug,
        outcome: Outcome::Refused,
        times,
        running: OnceLock::new(),
        under_way,
    }
}

impl Step {
    /// Says this step is inside `parent`, where it is so wherever it runs and no [`Context`] can
    /// say so, so its line names it and a sum can leave it out.
    pub fn under(mut self, parent: Name) -> Step {
        self.parent = Some(parent.as_str());
        self
    }

    /// **Keeps this step's time in `into`**, and the time of every step begun inside it, as well
    /// as writing their lines (#7865). Said before [`Step::context`] is taken, so work on another
    /// thread keeps its times there too. A `docker` call's line ([`begin_debug`]) is kept nowhere.
    pub fn timed(mut self, into: &Times) -> Step {
        if !self.debug {
            self.times = Some(into.clone());
        }
        self
    }

    /// Says which try this is, counted from 1 since the work last got done.
    pub fn attempt(mut self, attempt: u32) -> Step {
        self.attempt = Some(attempt);
        self
    }

    /// Says why the step will not get done, where it does not: written on a line that is not
    /// `done`, never on one that is.
    pub fn because(mut self, cause: Cause) -> Step {
        self.cause = Some(cause);
        self
    }

    /// [`Step::because`] on a step already held: what a caller learns before it lets go.
    pub fn found(&mut self, cause: Cause) {
        self.cause = Some(cause);
    }

    /// Says the Start this step is for, where no [`Context`] carries it: the host's
    /// `harness_spawn`, told it in the start it was asked for. `None` changes nothing.
    pub fn of_start(mut self, start: Option<&StartId>) -> Step {
        if let Some(start) = start {
            self.start = Some(ForStart::lasting(start.clone()));
        }
        self
    }

    /// **Says this step moves `of` bytes, counted in `moved` as they go** (#3070): what a start's
    /// step line reads of it while it runs ([`now_for`]). A step for no Start keeps it nowhere.
    pub fn moving(&self, moved: &Moved, of: u64) {
        if let Some(serial) = self.under_way
            && let Some(one) = steps_under_way()
                .iter_mut()
                .find(|one| one.serial == serial)
        {
            one.moving = Some((moved.clone(), of, moved.bytes(), Instant::now()));
        }
    }

    /// **Says this step's wait gives up `left` from now** (#9928): what a start's progress reads
    /// its time left from ([`now_for`]). A wait past any clock says none.
    pub fn gives_up_within(&self, left: Duration) {
        if let Some(serial) = self.under_way
            && let Some(one) = steps_under_way()
                .iter_mut()
                .find(|one| one.serial == serial)
        {
            one.gives_up = Instant::now().checked_add(left);
        }
    }

    /// Ends the step as it was for: its line reads `done`.
    pub fn done(mut self) {
        self.outcome = Outcome::Done;
    }

    /// Ends the step because the person cancelled it: its line reads `cancelled`, not `refused`.
    pub fn cancelled(mut self) {
        self.outcome = Outcome::Cancelled;
    }

    /// Ends the step because the wait for it ran out, though the work it waits for may still
    /// finish: its line reads `gave_up`, so a start that worked is never logged as refused.
    pub fn gave_up(mut self) {
        self.outcome = Outcome::GaveUp;
    }

    /// Ends the step with no line: it found nothing to do.
    pub fn quiet(mut self) {
        self.outcome = Outcome::Quiet;
    }

    /// Ends the step by `answer`: done if it is an `Ok`, refused if it is an `Err`, and handed
    /// back as it is.
    pub fn ended<T, E>(mut self, answer: Result<T, E>) -> Result<T, E> {
        self.outcome = if answer.is_ok() {
            Outcome::Done
        } else {
            Outcome::Refused
        };
        answer
    }

    fn frame(&self) -> Frame {
        Frame {
            name: self.name,
            running: Arc::clone(self.running.get_or_init(|| Arc::new(AtomicBool::new(true)))),
            times: self.times.clone(),
        }
    }

    /// What is running now, with this step inside it: for work this step starts on another
    /// thread or task, which [`Context::run`] or [`Context::future`] puts it in.
    ///
    /// A step begun for a Start names it inside itself for as long as it runs, the Start over or
    /// not (#7927): what it does is one try of the Start's, so its children's rows agree with its
    /// own. Kept past the step, the context names its Start no more.
    pub fn context(&self) -> Context {
        let mut context = current();
        let frame = self.frame();
        if let Some(start) = &self.start {
            context.start = Some(ForStart {
                id: start.id.clone(),
                running: Arc::clone(&frame.running),
            });
        }
        context.frames.push(frame);
        context
    }

    /// Runs `then` inside this step: a step it begins names this one its parent.
    pub fn inside<T>(&self, then: impl FnOnce() -> T) -> T {
        self.context().run(then)
    }
}

impl Drop for Step {
    fn drop(&mut self) {
        if let Some(running) = self.running.get() {
            running.store(false, Ordering::Release);
        }
        if let Some(serial) = self.under_way {
            steps_under_way().retain(|one| one.serial != serial);
        }
        if self.outcome == Outcome::Quiet {
            return;
        }
        let ms = u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX);
        if let Some(times) = &self.times {
            times.add(Took {
                step: self.name,
                outcome: self.outcome.word(),
                ms,
            });
        }
        let level = match (self.debug, self.outcome) {
            (true, _) => tracing::Level::DEBUG,
            (false, Outcome::Refused) => tracing::Level::WARN,
            (false, _) => tracing::Level::INFO,
        };
        macro_rules! enabled_at {
            ($level:expr) => {
                tracing::enabled!(target: TARGET, $level)
            };
        }
        if !at_level!(level, enabled_at) {
            return;
        }
        let step = self.name;
        let outcome = self.outcome.word();
        // A cause says why a step did not get done: a step that was done has none.
        let cause = self
            .cause
            .filter(|_| self.outcome != Outcome::Done)
            .map(Cause::as_str);
        let pool = self.pool.as_deref();
        let parent = self.parent;
        let attempt = self.attempt;
        let start = self.start.as_ref().map(|start| start.id.as_str());
        let mut said: Vec<String> = Vec::new();
        if let Some(pool) = pool {
            said.push(format!("pool: {pool}"));
        }
        if let Some(parent) = parent {
            said.push(format!("parent: {parent}"));
        }
        if let Some(cause) = cause {
            said.push(format!("cause: {cause}"));
        }
        if let Some(attempt) = attempt {
            said.push(format!("attempt: {attempt}"));
        }
        if let Some(start) = start {
            said.push(format!("start: {start}"));
        }
        let tail = if said.is_empty() {
            String::new()
        } else {
            format!(" ({})", said.join(", "))
        };
        macro_rules! line_at {
            ($level:expr) => {
                tracing::event!(
                    target: TARGET, $level, step, outcome, ms, pool, parent, cause, attempt, start,
                    "purlis: step {step} {outcome} after {ms} ms{tail}"
                )
            };
        }
        self.span.in_scope(|| at_level!(level, line_at));
    }
}

#[cfg(test)]
mod tests;
