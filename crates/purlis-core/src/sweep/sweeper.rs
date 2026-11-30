// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The sweeper** (V2.3, design §3.2): one thread per held project that reads its folders in
//! the background and works out which are finished. The app holds one on `planes::Held`, beside
//! its auto-save worker; nothing here knows the app.
//!
//! - **One per project on this machine** (R-073, C49): it holds `<state>/sweeper.lock`, taken
//!   with `File::try_lock`. Another holder is [`Standing::AnotherWindow`]: that app neither
//!   sweeps, proposes nor removes, and tries the lock again at each timer tick (R-074, C72).
//!   Any other failure is [`Standing::Unwritable`], never "another window" (R-075).
//! - **It waits for its next due** through the injected clock's [`Time::wait_until_or`], never a
//!   sleep or a timeout, and notes a wakeup only when its time came (R-068).
//! - **One step, [`run_once`]** (R-627): a `Propose` run of one [`Pending`], which a test drives
//!   in its own counted scope. The thread is handed its count scope where it is built
//!   ([`Sweeper::start_counted`]) and never takes [`counting::carried`] from the thread that
//!   builds it, so the opening thread counts none of its work (D25.3).
//! - **One thread, in order** (R-072): `recover`, the sweep, the measure pass, on one
//!   [`Limiter`] of [`Limits::readers`]. In phase 1 `recover` and the measure pass are empty
//!   (phase 2's A4 and D2).
//! - **A `Timer` due starts no run** until phase 3's B5 (R-624, D24.1): it is passed over.
//!
//! No file here sleeps or reads the real clock (R-606).

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use crate::dispatchplace::OpenChats;
use crate::filelock;
use crate::forge::budget::Time;
use crate::forklock::counting::{self, Carried};
use crate::pieces::Who;
use crate::worktree::git;

use super::{
    Asked, Asker, Because, BranchPolicy, Limits, Mark, Mode, Records, RemovedLine, Scope, Step,
    Swept, Trigger,
};

/// The lock file in the project's app state (`<data>/app-state/<clone key>/`).
pub const LOCK_FILE: &str = "sweeper.lock";

/// The folders of the stores another app's sweeper writes: Removed and the intent record.
pub const RECORDS: [&str; 2] = ["removed-folders", "removing"];

/// **Who is open, as the sweeper reads it** (R-069): one trait with a window side (the app's)
/// and a session-host side (phase 2's H1.1), as `autosave::Saver` has. A side that has not
/// answered says `unknown`, which keeps every folder.
pub trait WhoIsOpen: Send + Sync {
    /// The chats open now. Read at the start of each run and again for each folder.
    fn open_chats(&self) -> OpenChats;
}

/// **How this app stands to its project's sweeper** (design §3.2, §3.9).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Standing {
    /// It holds `sweeper.lock`, and sweeps.
    Sweeps,
    /// Another app holds it (`WouldBlock`).
    AnotherWindow,
    /// It could not be taken for another reason, as said.
    Unwritable(String),
}

impl Standing {
    /// **The `Because` this app's proposals carry** (spec's phase-1 rule): `NewerVersion` from the
    /// version check wins; then another window or an unwritable state; else `NotChosenYet`, since
    /// no consent mark exists before phase 3's B1.
    pub fn because(&self, newer_version: bool) -> Because {
        if newer_version {
            return Because::NewerVersion;
        }
        match self {
            Self::Sweeps => Because::NotChosenYet,
            Self::AnotherWindow => Because::AnotherWindowSweeps,
            Self::Unwritable(why) => Because::StateUnwritable(why.clone()),
        }
    }
}

/// **`sweeper.lock`, tried** (R-073): taken where no other process holds it.
#[derive(Debug)]
pub enum Lock {
    Held(filelock::Held),
    Refused(Standing),
}

impl Lock {
    /// Tries `<state>/sweeper.lock`: made `0600` where it is not there, opened through no link,
    /// and locked with `File::try_lock`, which never waits. `state` is the project's app state, or
    /// why it could not be made.
    pub fn try_in(state: Result<&Path, &str>) -> Lock {
        let state = match state {
            Ok(state) => state,
            Err(why) => return Self::Refused(Standing::Unwritable(why.to_owned())),
        };
        let at = state.join(LOCK_FILE);
        let mut options = std::fs::OpenOptions::new();
        options.create(true).truncate(false).write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let file = match crate::contain::nofollow(&mut options).open(&at) {
            Ok(file) => file,
            Err(why) => return Self::of(Err(std::fs::TryLockError::Error(why)), &at),
        };
        let tried = file.try_lock().map(|()| file);
        Self::of(tried, &at)
    }

    /// What one try of the lock at `at` answered: `WouldBlock` is another app; every other error
    /// is the state that cannot be written, with its words.
    pub fn of(tried: Result<std::fs::File, std::fs::TryLockError>, at: &Path) -> Lock {
        match tried {
            Ok(file) => Self::Held(filelock::Held::locked(file)),
            Err(std::fs::TryLockError::WouldBlock) => Self::Refused(Standing::AnotherWindow),
            Err(std::fs::TryLockError::Error(why)) => {
                Self::Refused(Standing::Unwritable(format!("{}: {why}", at.display())))
            }
        }
    }

    /// How this app stands while it has this answer.
    pub fn standing(&self) -> Standing {
        match self {
            Self::Held(_) => Standing::Sweeps,
            Self::Refused(standing) => standing.clone(),
        }
    }
}

/// **The records a phase-1 run reads** (design §3.4, §3.6): only the version check, over the
/// project's Removed and intent record. Nothing writes them before phase 2's R1, so every write
/// and every read of a mark is refused: an error, never "nothing open" (D26.11).
#[derive(Debug, Clone)]
pub struct StateRecords {
    pub state: PathBuf,
}

impl StateRecords {
    fn not_yet() -> io::Error {
        io::Error::new(
            io::ErrorKind::Unsupported,
            "the sweep writes and reads no mark before phase 2",
        )
    }
}

impl Records for StateRecords {
    fn step(&self, _: &Mark, _: Step) -> io::Result<()> {
        Err(Self::not_yet())
    }

    fn removed(&self, _: &RemovedLine) -> io::Result<()> {
        Err(Self::not_yet())
    }

    fn open_marks(&self, _: &str) -> io::Result<Vec<Mark>> {
        Err(Self::not_yet())
    }

    fn lock_mark(&self, _: &Mark) -> io::Result<Option<filelock::Held>> {
        Err(Self::not_yet())
    }

    fn newer_version(&self) -> io::Result<bool> {
        let folders = RECORDS.map(|name| self.state.join(name));
        super::newer_version_in(&folders.iter().map(PathBuf::as_path).collect::<Vec<_>>())
    }
}

/// **What [`run_once`] runs with**: the project, who is open, the records, the isolation of its
/// git and the limits.
pub struct Run<'a> {
    pub plane: &'a Path,
    pub open: &'a dyn WhoIsOpen,
    pub records: &'a dyn Records,
    pub isolation: &'a git::Isolated,
    pub limits: &'a Limits,
}

/// **One step of the sweeper** (R-627): `pending` run as `sweep::run` in `Mode::Propose`, with a
/// forge that answers only from the cache. Every per-run count is taken here, in the caller's
/// scope: the sweeper's thread enters its handed scope around it.
pub fn run_once(pending: &Pending, with: &Run<'_>) -> Swept {
    let who = Who::here(None, None, None);
    let at_start = with.open.open_chats();
    let open = || with.open.open_chats();
    let asked = Asked {
        scope: pending.scope.clone(),
        mode: Mode::Propose,
        branches: BranchPolicy::KeepAll,
        open: &open,
        asker: Asker {
            who: &who,
            live: at_start.live.as_deref(),
            brokered: true,
            stands_in: None,
        },
        who: &who,
        isolation: with.isolation,
        // SCAFFOLD(V2.1): `Forges::cache_only(cache)` once V2.1 lands; `none` asks nothing too.
        forge: crate::finished::Forges::none(),
        records: with.records,
        limits: with.limits,
        trigger: pending.trigger,
    };
    super::run(with.plane, &asked, jiff::Timestamp::UNIX_EPOCH, &mut |_| {})
}

/// **The one limiter** of the sweeper's thread (R-072): at most [`Limits::readers`] folders read
/// at once, shared by the readings and, from phase 2's D2, `du`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Limiter {
    pub width: usize,
}

/// **What the sweeper's thread runs, in order** (R-072): `recover`, the sweep, the measure pass.
pub trait Steps: Send + Sync {
    /// Phase 2's A4: settles and sets aside marks left open. Empty in phase 1.
    fn recover(&self, limiter: &Limiter) {
        let _ = limiter;
    }
    /// The sweep: one [`run_once`].
    fn sweep(&self, pending: &Pending, limiter: &Limiter) -> Swept;
    /// Phase 2's D2: measures folders through the same limiter. Empty in phase 1.
    fn measure(&self, limiter: &Limiter) {
        let _ = limiter;
    }
}

/// **The real steps**: [`run_once`] over the project's folders.
pub struct Real {
    pub plane: PathBuf,
    pub open: Arc<dyn WhoIsOpen>,
    pub isolation: git::Isolated,
    pub state: PathBuf,
}

impl Steps for Real {
    fn sweep(&self, pending: &Pending, limiter: &Limiter) -> Swept {
        let limits = Limits {
            readers: limiter.width,
            ..Limits::default()
        };
        run_once(
            pending,
            &Run {
                plane: &self.plane,
                open: &*self.open,
                records: &StateRecords {
                    state: self.state.clone(),
                },
                isolation: &self.isolation,
                limits: &limits,
            },
        )
    }
}

/// What a press hands the sweeper, and is answered at once (phase 2's acts; D24.2): its work
/// runs on the sweeper's thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Accepted;

/// What the app sees of its sweeper.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Seen {
    /// How it stands to the lock; `None` before its first try.
    pub standing: Option<Standing>,
    /// The last run's answer.
    pub swept: Option<Swept>,
    /// How many runs it has made.
    pub runs: usize,
    /// How many times it read another app's records because they had changed (R-074).
    pub records_read: usize,
}

/// What the sweeper's thread shares with its owner.
struct Shared {
    stopped: AtomicBool,
    handed: Mutex<Vec<Pending>>,
    seen: Mutex<Seen>,
}

/// **What a sweeper is started with.**
pub struct Built {
    pub plane: PathBuf,
    /// The project's app state, made on the sweeper's thread; why not, where it could not be.
    pub state: Box<dyn FnOnce() -> Result<PathBuf, String> + Send>,
    pub time: Arc<dyn Time>,
    pub steps: Box<dyn FnOnce(PathBuf) -> Box<dyn Steps> + Send>,
    pub limits: Limits,
}

/// **One project's sweeper**: its thread, stopped and joined when dropped.
pub struct Sweeper {
    shared: Arc<Shared>,
    time: Arc<dyn Time>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Sweeper {
    /// Starts the thread, counting in no scope.
    pub fn start(built: Built) -> io::Result<Sweeper> {
        Self::starting(built, Carried::default())
    }

    /// Starts the thread, counting its work in `counts` (D25.3): each wakeup and each run enters
    /// it. For a test; the app hands none.
    #[cfg(any(test, feature = "test-support"))]
    pub fn start_counted(built: Built, counts: Carried) -> io::Result<Sweeper> {
        Self::starting(built, counts)
    }

    fn starting(built: Built, counts: Carried) -> io::Result<Sweeper> {
        let shared = Arc::new(Shared {
            stopped: AtomicBool::new(false),
            handed: Mutex::default(),
            seen: Mutex::default(),
        });
        let time = Arc::clone(&built.time);
        let thread = {
            let shared = Arc::clone(&shared);
            std::thread::Builder::new()
                .name("purlis-sweeper".into())
                .spawn(move || sweeping(built, &shared, &counts))?
        };
        Ok(Sweeper {
            shared,
            time,
            thread: Some(thread),
        })
    }

    /// **Hands `pending` to the thread**, which runs it next; answered at once.
    pub fn hand(&self, pending: Pending) -> Accepted {
        lock(&self.shared.handed).push(pending);
        self.time.wake();
        Accepted
    }

    /// What it has seen so far.
    pub fn seen(&self) -> Seen {
        lock(&self.shared.seen).clone()
    }
}

impl Drop for Sweeper {
    fn drop(&mut self) {
        self.shared.stopped.store(true, Ordering::SeqCst);
        self.time.wake();
        if let Some(thread) = self.thread.take() {
            // Dropped on its own thread (the last hold of what owns it let go there): it ends
            // when this returns, and cannot wait for itself.
            if thread.thread().id() != std::thread::current().id() {
                let _ = thread.join();
            }
        }
    }
}

fn lock<T>(held: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    held.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What another app's records look like on disk now: each file's path, size and time of change.
fn records_stamp(state: &Path) -> Vec<(PathBuf, u64, Option<std::time::SystemTime>)> {
    fn each(at: &Path, into: &mut Vec<(PathBuf, u64, Option<std::time::SystemTime>)>) {
        let Ok(entries) = std::fs::read_dir(at) else {
            return;
        };
        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.is_dir() {
                each(&entry.path(), into);
            } else {
                into.push((entry.path(), meta.len(), meta.modified().ok()));
            }
        }
    }
    let mut stamp = Vec::new();
    for name in RECORDS {
        each(&state.join(name), &mut stamp);
    }
    stamp.sort();
    stamp
}

/// **Every folder of the project at `plane`**: each of its workspaces, as the plane lists them.
pub fn every_folder(plane: &Path) -> Scope {
    let mut ws: Vec<String> = std::fs::read_dir(plane.join("workspaces"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| crate::workspaces::is_workspace_folder(path))
        .filter_map(|path| Some(path.file_name()?.to_str()?.to_owned()))
        .collect();
    ws.sort();
    Scope::Every { ws }
}

/// **The thread**: takes the lock, then waits for each due and runs it, until stopped.
fn sweeping(built: Built, shared: &Shared, counts: &Carried) {
    let stopped = || shared.stopped.load(Ordering::SeqCst);
    let state = (built.state)();
    let mut held = Lock::try_in(state.as_deref().map_err(String::as_str));
    let steps = (built.steps)(state.clone().unwrap_or_default());
    let limiter = Limiter {
        width: built.limits.readers,
    };
    let mut schedule = Scaffold::opened(built.time.monotonic(), &built.limits);
    // The project's open: every folder of every workspace, at once (design §3.3).
    schedule.told(
        Pending {
            scope: every_folder(&built.plane),
            trigger: Trigger::ProjectOpened,
        },
        built.time.monotonic(),
    );
    let mut stamp = None;
    let note = |held: &Lock, stamp: &mut Option<_>| {
        let mut seen = lock(&shared.seen);
        seen.standing = Some(held.standing());
        // Another window's records, read again when they changed (R-074).
        if let (Lock::Refused(Standing::AnotherWindow), Ok(state)) = (held, &state) {
            let now = Some(records_stamp(state));
            if *stamp != now {
                *stamp = now;
                seen.records_read += 1;
            }
        }
    };
    note(&held, &mut stamp);
    while !stopped() {
        let now = built.time.monotonic();
        for pending in std::mem::take(&mut *lock(&shared.handed)) {
            schedule.told(pending, now);
        }
        if let Some(pending) = schedule.due(now) {
            // Until B5 a timer due runs nothing (R-624); an app without the lock runs nothing.
            if pending.trigger == Trigger::Timer || !matches!(held, Lock::Held(_)) {
                schedule.ran(Ran::PassedOver, now);
                continue;
            }
            let swept = counts.enter(|| {
                steps.recover(&limiter);
                let swept = steps.sweep(&pending, &limiter);
                steps.measure(&limiter);
                swept
            });
            {
                let mut seen = lock(&shared.seen);
                seen.swept = Some(swept);
                seen.runs += 1;
            }
            schedule.ran(Ran::Ran, now);
            continue;
        }
        let at = schedule.next_due(now);
        let handed = || !lock(&shared.handed).is_empty();
        if built.time.wait_until_or(at, &|| stopped() || handed()) {
            counts.enter(counting::note_a_wakeup);
            // A tick tries the lock again, and reads another window's records again (R-074).
            if !matches!(held, Lock::Held(_)) {
                held = Lock::try_in(state.as_deref().map_err(String::as_str));
                note(&held, &mut stamp);
                // Taken over: this app's own open sweep, as the first app's was.
                if matches!(held, Lock::Held(_)) {
                    schedule.told(
                        Pending {
                            scope: every_folder(&built.plane),
                            trigger: Trigger::ProjectOpened,
                        },
                        built.time.monotonic(),
                    );
                }
            }
        }
    }
}

// SCAFFOLD(V2.1): everything below is replaced by `sweep::Schedule` and `sweep::Pending` when
// V2.1's branch lands. It answers only the open due and the timer's, as phase 1 has.

/// A run that is due.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pending {
    pub scope: Scope,
    pub trigger: Trigger,
}

/// How a due went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ran {
    Ran,
    PassedOver,
}

struct Scaffold {
    every: Scope,
    told: Vec<Pending>,
    next_timer: u64,
    timer: u64,
}

impl Scaffold {
    fn opened(now: u64, limits: &Limits) -> Self {
        let timer = u64::try_from(limits.timer.as_millis()).unwrap_or(u64::MAX);
        Self {
            every: Scope::Every { ws: Vec::new() },
            told: Vec::new(),
            next_timer: now.saturating_add(timer),
            timer,
        }
    }

    fn told(&mut self, pending: Pending, _now: u64) {
        if pending.trigger == Trigger::ProjectOpened {
            self.every = pending.scope.clone();
        }
        self.told.push(pending);
    }

    fn due(&mut self, now: u64) -> Option<Pending> {
        if !self.told.is_empty() {
            return Some(self.told.remove(0));
        }
        (now >= self.next_timer).then(|| Pending {
            scope: self.every.clone(),
            trigger: Trigger::Timer,
        })
    }

    fn ran(&mut self, ran: Ran, now: u64) {
        let _ = ran;
        if now >= self.next_timer {
            self.next_timer = now.saturating_add(self.timer);
        }
    }

    fn next_due(&self, _now: u64) -> u64 {
        self.next_timer
    }
}
