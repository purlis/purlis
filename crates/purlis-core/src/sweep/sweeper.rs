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
//! - **One thread, in order** (R-072): `recover`, the sweep, the measure pass, the clearing, on one
//!   [`Limiter`] of [`Limits::readers`]. `recover` is empty until phase 2's A4; the measure pass
//!   hands the project's measure worker the sweep's readings (D2), and the worker's `du` takes
//!   its places from the same limiter.
//! - **Build outputs are cleared after each run** (D4.2, #8207, [`Steps::clear`]), and while a
//!   disk is low the folders on it are read again for it ([`Pressing`]): at once as it comes to a
//!   level that clears, then every [`Limits::timer`]. Nothing goes until this computer's clock has
//!   been steady for a while ([`super::clocks`]).
//! - **What purlis keeps of its removals expires after a run** (R1.2, [`Steps::expire`]), once a
//!   day at most, by the same clocks.
//! - **A due the timer alone caused starts no run** until phase 3's B5 (R-624, D24.1): it is
//!   passed over ([`Pending::timer_only`]). One a project's open is merged into runs.
//!
//! No file here sleeps or reads the real clock (R-606).

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use crate::dispatchplace::{HostUnknown, OpenChats};
use crate::filelock;
use crate::forge::budget::Time;
use crate::forklock::counting::{self, Carried};
use crate::measure::disks::Pressed;
use crate::pieces::Who;
use crate::reposmodel::lines::{Line, next_midnight};
use crate::reposmodel::{Found, Now, Pressure, Stays, Went};
use crate::worktree::git;

mod applying;
pub use applying::{Applying, WorksIn};

use super::clocks::Steady;
use super::{
    Agreed, Asked, Asker, Because, BranchPolicy, Folder, Freshness, Heard, Kept, Limits,
    ListedFolder, Mode, Pending, Records, Removal, Schedule, Scope, Swept, Timestamp, Trigger,
};
#[cfg(not(unix))]
use super::{Mark, RemovedLine, Step};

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

/// **The StateCache, as the model asks it** (M5, R-281, design §7.1): what `changed` is read
/// from, asked on the sweeper's thread only, and only while a window holds the Repos view open;
/// a folder's needs, which start no process, after every run (D28.35).
/// The app's is its one process-wide cache (`STATES`); a test hands its own.
pub trait Status: Send + Sync {
    /// **One full round of a repo's whole listing**, in order: each folder's uncommitted count,
    /// `None` where it could not be read. It is always every folder git lists of the repo, as
    /// `states_of` asks, since an ask forgets the repo's folders it does not name.
    /// `go_on` answers false once the sweeper stops or the view closes: the round then ends
    /// before its next ask, and what it has not read is `None`.
    fn round(&self, folders: &[PathBuf], go_on: &dyn Fn() -> bool) -> Vec<Option<u32>>;
    /// Whether a watch vouches for what the cache keeps: where none does (Linux), every round
    /// reads every folder again, so the model asks at most one per
    /// [`Limits::working_tree_reread`] (R-090's floor).
    fn watched(&self) -> bool;
    /// **The repo heads of the workspace `ws` of the project at `plane`**, each by its repo's
    /// name, as Changes reads them (M1, R-299; D15.1, C74): the app's reads `panels::repo_states`,
    /// which runs git, so it is asked only here, in the same round as the uncommitted counts,
    /// while a window holds the view open. A repo it could not read is left out; `None` where
    /// the workspace could not be read at all, which keeps the heads its last round read. None
    /// asked by default.
    fn heads(
        &self,
        _plane: &Path,
        _ws: &str,
    ) -> Option<BTreeMap<String, crate::reposmodel::RepoHead>> {
        Some(BTreeMap::new())
    }
    /// **What needs the person in each of `folders`**, every listed workspace's at once, beyond
    /// the sweep's own
    /// reading (M2, R-287, R-288): each folder's open request, its forge-cache CI state and its
    /// layers against the plane's, asked after every run, the view open or closed (D28.35), so
    /// it reads files only and starts no process. A folder it could not read is left out. None
    /// asked by default.
    fn needs(
        &self,
        _plane: &Path,
        _folders: &[ListedFolder],
    ) -> BTreeMap<Folder, crate::reposmodel::NeedsRead> {
        BTreeMap::new()
    }
    /// A round's answers are kept in [`Seen::changed`]: what follows the model is told here.
    fn asked(&self) {}
}

/// **What the session host said of who is open** (H1.1, R-630): told once, from any thread,
/// with its chats, or why they are not known.
pub type Said = Box<dyn FnOnce(Result<OpenChats, HostUnknown>) + Send>;

/// **The session host's side of who is open, bounded** (H1.1, R-630, D24.12): a call to the host
/// is started by the asker and waited for on the shared clock ([`Time::wait_until_or`]) at most
/// `within`, `sweep::Limits.host_answer_within`. Past it, who is open reads not known with
/// [`HostUnknown::NotAnswered`], and the sweeper's thread goes on.
///
/// **One call at a time.** A read while a call is under way waits for that call's answer, until
/// that call's own bound. A read once a call has gone unanswered past its bound reads not known at
/// once and asks nothing more, so a hung host costs the run one bound, not one for each folder
/// read; once that call is answered or lost, or a whole further bound has passed with no word of
/// it, as the next run finds it, the next read asks again, and a late answer is never taken for
/// who is open now. A call the host never answers costs it at most one more call each two bounds.
///
/// **A shared answer is never older than a read on the same thread** (R-070). Only reads made
/// at once, from other threads, share a call, and so take an answer to a call sent before they
/// began. The sweeper reads who is open from its one thread, each read after the last has
/// returned, which it does only once that call is answered or past its bound: a read after a
/// run's mark therefore never joins a call sent before it, and asks again. A second reader on
/// another thread that needs who is open as of its own read is to ask through an `AskTheHost`
/// of its own.
pub struct AskTheHost {
    time: Arc<dyn Time>,
    within: u64,
    asking: Mutex<Option<Arc<Asking>>>,
}

/// One call to the host, and what it said once it has.
struct Asking {
    by: u64,
    said: Mutex<Option<Result<OpenChats, HostUnknown>>>,
}

impl Asking {
    fn said(&self) -> Option<Result<OpenChats, HostUnknown>> {
        self.said
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl AskTheHost {
    /// Waits on `time`, at most `within` for each call.
    pub fn new(time: Arc<dyn Time>, within: std::time::Duration) -> AskTheHost {
        AskTheHost {
            time,
            within: u64::try_from(within.as_millis()).unwrap_or(u64::MAX),
            asking: Mutex::new(None),
        }
    }

    /// Who is open, as the host says it within its bound: `ask` starts the call and hands the
    /// host's answer to the [`Said`] it is given, whenever it comes. Called with no lock held but
    /// this one's own, which is let go before `ask` runs and before the wait.
    pub fn open_chats(&self, ask: impl FnOnce(Said)) -> OpenChats {
        let (asking, new) = {
            let mut held = self.asking.lock().unwrap_or_else(PoisonError::into_inner);
            match &*held {
                Some(asking)
                    if asking.said().is_none()
                        && self.time.monotonic() < asking.by.saturating_add(self.within) =>
                {
                    if self.time.monotonic() >= asking.by {
                        return not_answered(HostUnknown::NotAnswered);
                    }
                    (Arc::clone(asking), false)
                }
                _ => {
                    let asking = Arc::new(Asking {
                        by: self.time.monotonic().saturating_add(self.within),
                        said: Mutex::new(None),
                    });
                    *held = Some(Arc::clone(&asking));
                    (asking, true)
                }
            }
        };
        if new {
            let (told, time) = (Arc::clone(&asking), Arc::clone(&self.time));
            ask(Box::new(move |said| {
                let mut kept = told.said.lock().unwrap_or_else(PoisonError::into_inner);
                kept.get_or_insert(said);
                drop(kept);
                time.wake();
            }));
        }
        self.time
            .wait_until_or(asking.by, &|| asking.said().is_some());
        match asking.said() {
            Some(Ok(open)) => open,
            Some(Err(why)) => not_answered(why),
            None => not_answered(HostUnknown::NotAnswered),
        }
    }
}

/// Who is open, not known, because the session host did not say, for `why`.
fn not_answered(why: HostUnknown) -> OpenChats {
    OpenChats {
        unknown_why: Some(why),
        ..not_known()
    }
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

#[cfg(not(unix))]
/// **The records a run reads where the intent record is not built** (Windows, D27.2): only the
/// version check, over the project's Removed and intent record. Every write and every read of a
/// mark is refused: an error, never "nothing open" (D26.11). On unix it is
/// [`super::intent::StateRecords`].
#[derive(Debug, Clone)]
pub struct StateRecords {
    pub state: PathBuf,
}

#[cfg(not(unix))]
impl StateRecords {
    fn not_yet() -> io::Error {
        io::Error::new(
            io::ErrorKind::Unsupported,
            "the sweep writes and reads no mark before phase 2",
        )
    }
}

#[cfg(not(unix))]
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

    fn unreadable_marks(&self, _: &str) -> io::Result<Vec<super::UnreadableMark>> {
        Err(Self::not_yet())
    }

    fn unrecorded(&self) -> Option<super::Unrecorded> {
        None
    }

    fn newer_version(&self) -> io::Result<bool> {
        let folders = RECORDS.map(|name| self.state.join(name));
        super::newer_version_in(&folders.iter().map(PathBuf::as_path).collect::<Vec<_>>())
    }

    fn being_removed(&self, _: &super::Folder) -> io::Result<bool> {
        Err(Self::not_yet())
    }

    fn steps_of(&self, _: ulid::Ulid) -> io::Result<Option<Vec<Step>>> {
        Err(Self::not_yet())
    }

    fn has_removed(&self, _: &Mark) -> io::Result<bool> {
        Err(Self::not_yet())
    }

    fn settle_marker(&self, _: &Mark) -> io::Result<()> {
        Err(Self::not_yet())
    }

    fn branch_for(&self, _: &Mark, _: super::BranchFate, _: jiff::Timestamp) -> io::Result<()> {
        Err(Self::not_yet())
    }

    fn restoring(&self, _: &Mark) -> io::Result<bool> {
        Err(Self::not_yet())
    }

    fn keep_manifest(&self, _: &Mark, _: &[u8]) -> io::Result<()> {
        Err(Self::not_yet())
    }

    fn forget_manifest(&self, _: &Mark) -> io::Result<()> {
        Ok(())
    }

    fn kept_manifest(&self, _: &Mark, _: &str) -> io::Result<Vec<u8>> {
        Err(Self::not_yet())
    }
}

#[cfg(not(unix))]
impl StateRecords {
    /// The records in `state`.
    pub fn at(state: &Path) -> Self {
        Self {
            state: state.to_path_buf(),
        }
    }
}

#[cfg(unix)]
pub use super::intent::StateRecords;

/// **What [`run_once`] runs with**: the project, who is open, the records, the isolation of its
/// git and the limits.
pub struct Run<'a> {
    pub plane: &'a Path,
    pub open: &'a dyn WhoIsOpen,
    pub records: &'a dyn Records,
    pub isolation: &'a git::Isolated,
    pub limits: &'a Limits,
    /// Whether the sweeper is being stopped: from then on who is open reads as not known, so
    /// every folder not yet judged is kept without reading it, and the run ends soon.
    pub stopped: &'a (dyn Fn() -> bool + Sync),
    /// The RequestCache it answers from (R-087, R-222).
    pub cache: &'a crate::finished::RequestCache,
    /// **How a fresh run asks the forge on a cache miss** (C3.1, R-218): `by_head` of a
    /// workspace's repo's branch. A cache-only run never asks it.
    pub ask: &'a (dyn Fn(&str, &str, &str) -> crate::finished::Request + Sync),
}

/// Whether `scope` reads `folder`.
fn covers(scope: &Scope, folder: &Folder) -> bool {
    match scope {
        Scope::Every { ws } => ws.contains(&folder.ws),
        Scope::Folders(folders) => folders.contains(folder),
    }
}

/// **Who is open, not known** (R-069): every folder is kept, and no claim is judged.
pub fn not_known() -> OpenChats {
    OpenChats {
        live: None,
        unknown: true,
        ..OpenChats::nobody()
    }
}

/// **One step of the sweeper** (R-627): `pending` run as `sweep::run` in `Mode::Propose`, with a
/// forge that answers from the cache, and, for a fresh run, asks [`Run::ask`] on a miss. Every per-run count is taken here, in the caller's
/// scope: the sweeper's thread enters its handed scope around it.
pub fn run_once(pending: &Pending, with: &Run<'_>) -> Swept {
    run_once_heard(pending, with, &|_| {})
}

/// **[`run_once`], telling what it hears as it goes** ([`super::run_heard`]): what the
/// sweeper's thread keeps for `repos_model` (V2.4).
pub fn run_once_heard(pending: &Pending, with: &Run<'_>, heard: &(dyn Fn(Heard) + Sync)) -> Swept {
    run_once_through(pending, with, heard, None)
}

/// **[`run_once_heard`], rolling forward through `trash`** (A3b.2, R-119): where a trash path
/// is given, each mark of the run's workspaces that went through the trash is rolled forward
/// first, once this run, its failures counted ([`super::failures`]); and the run's time is
/// `trash`'s clock. Until B5 no timer run starts (D24.1, D25.2), so this is once per run of any
/// trigger. The sweeper's real steps give this machine's (A4.2's switch); a test gives its own:
/// [`run_once_heard`], which gives none.
pub fn run_once_through(
    pending: &Pending,
    with: &Run<'_>,
    heard: &(dyn Fn(Heard) + Sync),
    trash: Option<&super::TrashPath<'_>>,
) -> Swept {
    run_through(pending, with, heard, trash, None)
}

/// **The person's Remove of the folders they `agreed` to** (R-191): `pending` run in
/// `Mode::You`, through `trash`. A branch goes only where they were told it does.
pub fn remove_agreed(
    pending: &Pending,
    with: &Run<'_>,
    heard: &(dyn Fn(Heard) + Sync),
    trash: Option<&super::TrashPath<'_>>,
    agreed: &Agreed,
) -> Swept {
    run_through(pending, with, heard, trash, Some(agreed))
}

/// [`run_once_through`], or, where `agreed` names what the person agreed to, their Remove.
fn run_through(
    pending: &Pending,
    with: &Run<'_>,
    heard: &(dyn Fn(Heard) + Sync),
    trash: Option<&super::TrashPath<'_>>,
    agreed: Option<&Agreed>,
) -> Swept {
    let (mode, branches) = match agreed {
        None => (Mode::Propose, BranchPolicy::KeepAll),
        Some(_) => (
            Mode::You {
                judge: super::Judge::Finished,
            },
            BranchPolicy::DeleteReached,
        ),
    };
    let who = Who::here(None, None, None);
    let open = || {
        if (with.stopped)() {
            not_known()
        } else {
            with.open.open_chats()
        }
    };
    let at_start = open();
    let asked = Asked {
        scope: pending.scope.clone(),
        mode,
        branches,
        open: &open,
        asker: Asker {
            who: &who,
            live: at_start.live.as_deref(),
            brokered: true,
            stands_in: None,
        },
        who: &who,
        isolation: with.isolation,
        // A fresh run answers from the cache and asks `with.ask` on a miss, keeping what it
        // heard (C3.1); a cache-only run answers from the cache alone (C2).
        forge: pending.forges(with.ask, with.cache),
        records: with.records,
        limits: with.limits,
        trigger: pending.trigger,
        sizes: None,
        mounts: None,
        agreed,
        trash,
    };
    let now = trash
        .and_then(|trash| {
            jiff::Timestamp::from_millisecond(i64::try_from(trash.time().wall()).ok()?).ok()
        })
        .unwrap_or(jiff::Timestamp::UNIX_EPOCH);
    // Rolled forward here only where the run itself does not: never twice a run.
    if asked.trash.is_some() && !super::reading::settles_owned(&asked) {
        for ws in asked.scope.workspaces() {
            super::removing::settle_owned(
                with.plane,
                ws,
                &asked,
                now,
                &|| Box::new(crate::worktree::standing::patiently()),
                &mut |_| {},
            );
        }
    }
    super::run_heard(with.plane, &asked, now, &mut |_| {}, &mut |one| heard(one))
}

/// **The one limiter** of the sweeper's thread (R-072): at most [`Limits::readers`] folders read
/// at once, shared by the readings and the measure worker's `du` (D2). A reading takes every
/// place free ([`Limiter::take_free`]) and reads that many folders at once; each `du` takes one
/// ([`Limiter::take`]); so readers and `du` together never pass its width.
#[derive(Debug, Clone)]
pub struct Limiter {
    pub width: usize,
    free: Arc<(Mutex<usize>, std::sync::Condvar)>,
}

impl PartialEq for Limiter {
    fn eq(&self, other: &Self) -> bool {
        self.width == other.width
    }
}

impl Eq for Limiter {}

impl Limiter {
    /// A limiter of `width` places, all free. A width of 0 is one place.
    pub fn new(width: usize) -> Limiter {
        let width = width.max(1);
        Limiter {
            width,
            free: Arc::new((Mutex::new(width), std::sync::Condvar::new())),
        }
    }

    /// **One place**, waiting for one to be free.
    pub fn take(&self) -> Permit {
        self.taking(|_| 1)
    }

    /// **Every place free**, waiting for at least one.
    pub fn take_free(&self) -> Permit {
        self.taking(|free| free)
    }

    fn taking(&self, how_many: impl Fn(usize) -> usize) -> Permit {
        let (free, freed) = &*self.free;
        let mut places = lock(free);
        while *places == 0 {
            places = freed.wait(places).unwrap_or_else(PoisonError::into_inner);
        }
        let n = how_many(*places).clamp(1, *places);
        *places -= n;
        Permit {
            limiter: self.clone(),
            n,
        }
    }
}

/// **Places taken from a [`Limiter`]**, given back when dropped.
#[derive(Debug)]
pub struct Permit {
    limiter: Limiter,
    n: usize,
}

impl Permit {
    /// How many places it holds.
    pub fn count(&self) -> usize {
        self.n
    }
}

impl Drop for Permit {
    fn drop(&mut self) {
        let (free, freed) = &*self.limiter.free;
        *lock(free) += self.n;
        freed.notify_all();
    }
}

/// **What the sweeper's thread runs, in order** (R-072): `recover`, the sweep, the measure pass.
pub trait Steps: Send + Sync {
    /// Phase 2's A4: settles and sets aside marks left open. Empty in phase 1.
    fn recover(&self, limiter: &Limiter) {
        let _ = limiter;
    }
    /// The sweep: one [`run_once_heard`], cut short once `stopped` answers true, telling
    /// `heard` each listing and each workspace's answers as it goes.
    fn sweep(
        &self,
        pending: &Pending,
        limiter: &Limiter,
        stopped: &(dyn Fn() -> bool + Sync),
        heard: &(dyn Fn(Heard) + Sync),
    ) -> Swept;
    /// **Removes the folders the person `agreed` to**, all of one workspace (R-191): a run of
    /// `Mode::You` that judges each again by the full protocol. Steps that remove nothing answer
    /// that nothing went.
    fn remove(
        &self,
        agreed: &Agreed,
        limiter: &Limiter,
        stopped: &(dyn Fn() -> bool + Sync),
        heard: &(dyn Fn(Heard) + Sync),
    ) -> Swept {
        let _ = (agreed, limiter, stopped, heard);
        Swept::default()
    }

    /// **The measure pass** (D2): hands the measure worker what the sweep read of each folder,
    /// its `--ignored` reading, so its `du` runs through the same limiter and starts no git.
    fn measure(&self, pending: &Pending, swept: &Swept, limiter: &Limiter) {
        let _ = (pending, swept, limiter);
    }
    /// **The clearing of build outputs** (D4.2, #8207), after each run, of the folders it read.
    /// `clocks_agree` is whether an age can be told now ([`super::clocks`]); nothing goes where it
    /// cannot. None by default. **It answers each folder an ended chat left build outputs in, and
    /// when it is worth reading again** (#10749). One not answered is not read again for it.
    fn clear(
        &self,
        pending: &Pending,
        swept: &Swept,
        clocks_agree: bool,
        stopped: &(dyn Fn() -> bool + Sync),
    ) -> Vec<(Folder, Again)> {
        let _ = (pending, swept, clocks_agree, stopped);
        Vec::new()
    }
    /// **The expiry of what purlis keeps of its removals** (R1.2, #8161, design §3.6), after each
    /// run: at most once a day, and only where `expiring` and `steady` say an age can be told.
    /// None by default.
    #[cfg(unix)]
    fn expire(
        &self,
        expiring: &mut super::Expiring,
        steady: &mut Steady,
        stopped: &(dyn Fn() -> bool + Sync),
    ) {
        let _ = (expiring, steady, stopped);
    }
    /// **What the run that answered `swept` found of each folder's build outputs** (#10750), as they
    /// are now: what the list for Clear build outputs is made from. Cut short once `stopped`
    /// answers true. Nothing by default.
    fn outputs(
        &self,
        swept: &Swept,
        stopped: &(dyn Fn() -> bool + Sync),
    ) -> BTreeMap<Folder, Found> {
        let _ = (swept, stopped);
        BTreeMap::new()
    }
    /// **Clears the build outputs of the folders the person `chosen`** (#10750, R-236), which the
    /// run that answered `swept` read, and answers what came of each. Steps that clear nothing
    /// keep every one.
    fn clear_chosen(
        &self,
        chosen: &[Folder],
        swept: &Swept,
        clocks_agree: bool,
        stopped: &(dyn Fn() -> bool + Sync),
    ) -> Vec<(Folder, Went)> {
        let _ = (swept, clocks_agree, stopped);
        chosen
            .iter()
            .map(|folder| (folder.clone(), Went::stays(Stays::Unread)))
            .collect()
    }
    /// **Whether a disk under `pressure` has its folders read again to clear them**: whether
    /// [`Steps::clear`] may take anything there. Never, by default.
    fn clears_under(&self, pressure: &Pressure) -> bool {
        let _ = pressure;
        false
    }
}

/// **When a folder an ended chat left is worth reading again** (#10749).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Again {
    /// So long from now: its outputs are too new, or what kept them may have passed by then.
    In(std::time::Duration),
    /// Once another chat ends: one that has not, or a task, keeps it.
    OnceAChatEnds,
}

/// **What the sweeper clears build outputs with** (D4.2, #8207): what only the app knows.
#[cfg(unix)]
#[derive(Clone)]
pub struct Clearer {
    /// Who is open now, and which chat stands where.
    pub who: Arc<dyn Fn() -> super::clearing::OpenNow + Send + Sync>,
    /// The event log's events, which say when a chat's last turn ended.
    pub events: Arc<dyn Fn() -> io::Result<Vec<crate::eventlog::Event>> + Send + Sync>,
    /// Told of a folder cleared for low disk with a chat standing in it, which it tells the chat
    /// at its next turn (R-242).
    pub told: Arc<dyn Fn(&crate::outputscleared::OutputsCleared) + Send + Sync>,
    /// Told of each idle project whose caches went (#10751), which it writes in the event log.
    pub caches_went: Arc<dyn Fn(&super::caches::Went) + Send + Sync>,
}

/// **How a fresh run asks the forge** of a workspace's repo's branch (C3.1): [`Run::ask`],
/// shared.
pub type Asks = Arc<dyn Fn(&str, &str, &str) -> crate::finished::Request + Send + Sync>;

/// **The real steps**: [`run_once`] over the project's folders.
pub struct Real {
    pub plane: PathBuf,
    pub open: Arc<dyn WhoIsOpen>,
    pub isolation: git::Isolated,
    pub state: PathBuf,
    /// The RequestCache its runs answer from (R-222, R-087): the app's merge watches fill it.
    pub cache: Arc<crate::finished::RequestCache>,
    /// How its fresh runs ask the forge on a cache miss (C3.1): [`Run::ask`].
    pub ask: Asks,
    /// The project's measure worker (D2); none where it did not start.
    pub measure: Option<Arc<crate::measure::worker::Worker>>,
    /// **The queue its removed entries go to** (A4.2, D28.34): the app's
    /// [`super::here::Deleting`]; none where the data home was moved, and they are deleted on
    /// this thread, under the core's lock.
    pub deleting: Option<Arc<dyn super::Later + Send + Sync>>,
    /// **Whether the project's app state has followed its arrival** (R-147): set by the app once
    /// `appstate::follow_arrival` has run and its chats are back. Until then [`Steps::recover`]
    /// recovers nothing and its runs go through no trash, so no mark is read from a state a move
    /// has yet to carry.
    pub arrival_followed: Arc<AtomicBool>,
    /// **Its clock**, the app's: recovery's time and the trash path's (R-606).
    pub time: Arc<dyn Time>,
    /// What it clears build outputs with; none clears none. It needs [`Real::measure`] too, whose
    /// disk and sizes it reads.
    #[cfg(unix)]
    pub clearing: Option<Clearer>,
}

impl Steps for Real {
    /// **Recovery, before each run** (A4.2, R-147, R-072): every mark of the project's
    /// workspaces that it can lock, settled row for row ([`super::recover`]), once the app state
    /// has followed the project's arrival. On this thread, through this machine's trash path; a
    /// restore cut short goes to R2.1's `restore::recover`.
    fn recover(&self, _: &Limiter) {
        if !self.arrival_followed.load(Ordering::SeqCst) {
            return;
        }
        #[cfg(unix)]
        self.recover_marks();
    }

    fn sweep(
        &self,
        pending: &Pending,
        limiter: &Limiter,
        stopped: &(dyn Fn() -> bool + Sync),
        heard: &(dyn Fn(Heard) + Sync),
    ) -> Swept {
        self.run(limiter, stopped, |run, trash| {
            run_once_through(pending, run, heard, trash)
        })
    }

    fn remove(
        &self,
        agreed: &Agreed,
        limiter: &Limiter,
        stopped: &(dyn Fn() -> bool + Sync),
        heard: &(dyn Fn(Heard) + Sync),
    ) -> Swept {
        // Nothing goes before the app state has followed the project's arrival: its records may
        // still be where the project was (R-147).
        if !self.arrival_followed.load(Ordering::SeqCst) {
            return Swept::default();
        }
        let pending = Pending::new(
            Scope::Folders(agreed.keys().cloned().collect()),
            Trigger::You,
            super::Freshness::Fresh,
        );
        self.run(limiter, stopped, |run, trash| {
            remove_agreed(&pending, run, heard, trash, agreed)
        })
    }

    fn measure(&self, pending: &Pending, swept: &Swept, _: &Limiter) {
        if let Some(worker) = &self.measure {
            // A run of every folder read each of its workspaces whole.
            let whole: Vec<String> = match &pending.scope {
                Scope::Every { ws } => ws.clone(),
                Scope::Folders(_) => Vec::new(),
            };
            worker.swept(&swept.ignored, &whole);
        }
    }

    #[cfg(unix)]
    fn clear(
        &self,
        pending: &Pending,
        swept: &Swept,
        clocks_agree: bool,
        stopped: &(dyn Fn() -> bool + Sync),
    ) -> Vec<(Folder, Again)> {
        // As a removal: nothing goes through the trash before the app state has followed the
        // project's arrival (R-147).
        if let (Some(with), Some(worker)) = (&self.clearing, &self.measure)
            && self.arrival_followed.load(Ordering::SeqCst)
        {
            return self.clear_outputs(with, worker, pending, swept, clocks_agree, stopped);
        }
        Vec::new()
    }

    #[cfg(unix)]
    fn expire(
        &self,
        expiring: &mut super::Expiring,
        steady: &mut Steady,
        stopped: &(dyn Fn() -> bool + Sync),
    ) {
        // As recovery: nothing is read or written in a state a move has yet to carry (R-147).
        if !self.arrival_followed.load(Ordering::SeqCst) {
            return;
        }
        let limits = Limits::default();
        let Some(at) = expiring.ran(&self.state, steady, &*self.time, &limits) else {
            return;
        };
        let expired = super::expiry::run(
            &super::expiry::Expires {
                plane: &self.plane,
                records: &self.records(),
                limits: &limits,
                isolation: &self.isolation,
                stopped: &stopped,
            },
            at,
        );
        if expired != super::expiry::Expired::default() {
            tracing::info!(?expired, "purlis: what it keeps of its removals expired");
        }
    }

    #[cfg(unix)]
    fn outputs(
        &self,
        swept: &Swept,
        stopped: &(dyn Fn() -> bool + Sync),
    ) -> BTreeMap<Folder, Found> {
        let Some(worker) = &self.measure else {
            return BTreeMap::new();
        };
        let places = super::trash::Places {
            plane: &self.plane,
            state: &self.state,
            project_state: &crate::names::state(&self.plane),
        };
        super::clearing::chosen::read(
            &self.plane,
            &swept.clearable,
            &swept.ignored,
            worker.volume(),
            &places,
            stopped,
        )
    }

    #[cfg(unix)]
    fn clear_chosen(
        &self,
        chosen: &[Folder],
        swept: &Swept,
        clocks_agree: bool,
        stopped: &(dyn Fn() -> bool + Sync),
    ) -> Vec<(Folder, Went)> {
        let kept = || {
            let unread = |folder: &Folder| (folder.clone(), Went::stays(Stays::Unread));
            chosen.iter().map(unread).collect()
        };
        // As a clearing of purlis's own: none before the app state has followed the arrival.
        let (Some(with), Some(worker)) = (&self.clearing, &self.measure) else {
            return kept();
        };
        if !self.arrival_followed.load(Ordering::SeqCst) {
            return kept();
        }
        let pending = Pending::new(
            Scope::Folders(chosen.to_vec()),
            Trigger::You,
            Freshness::CacheOnly,
        );
        self.with_clears(
            (with, worker),
            &pending,
            swept,
            clocks_agree,
            stopped,
            |clears, now| {
                clears.map_or_else(kept, |clears| {
                    super::clearing::chosen::chosen(clears, chosen, now)
                })
            },
        )
    }

    #[cfg(unix)]
    fn clears_under(&self, pressure: &Pressure) -> bool {
        self.clearing.is_some() && super::may_clear(pressure, super::ClearedBecause::Pressure)
    }
}

#[cfg(unix)]
impl Real {
    /// [`super::clearing::run::run`] over the folders `swept` read, through this machine's trash.
    fn clear_outputs(
        &self,
        with: &Clearer,
        worker: &crate::measure::worker::Worker,
        pending: &Pending,
        swept: &Swept,
        clocks_agree: bool,
        stopped: &(dyn Fn() -> bool + Sync),
    ) -> Vec<(Folder, Again)> {
        use super::clearing::run::{run, unread};
        self.with_clears(
            (with, worker),
            pending,
            swept,
            clocks_agree,
            stopped,
            |clears, now| {
                clears.map_or_else(
                    || unread(&self.plane, asked_of(pending), &[], &Limits::default()),
                    |clears| {
                        let again = run(clears, now).again;
                        self.clear_caches_after(with, clears, now);
                        again
                    },
                )
            },
        )
    }

    /// The caches of an idle project, once purlis's own clearing `clears` has run (#10751): never
    /// after the person's, which takes only what they chose.
    fn clear_caches_after(
        &self,
        with: &Clearer,
        clears: &super::clearing::run::Clears<'_>,
        now: jiff::Timestamp,
    ) {
        use super::clearing::run::{OfCaches, caches_after};
        let Some(data) = crate::appstate::data_home(&self.plane) else {
            return;
        };
        // This project's chats are the app's to say; another's sweeper judges its own.
        let nobody = |project: &Path| -> Result<super::caches::Closed, String> {
            if std::fs::canonicalize(&self.plane).is_ok_and(|own| own == project) {
                super::caches::nobody_is_open(&(with.who)())?;
            } else {
                // Only here: most runs find no idle project, and need no config folder.
                let config = crate::machine::config_root();
                super::caches::nobody_has_open(&data, config.as_deref(), project)?;
            }
            Ok(Box::new(()))
        };
        let of = OfCaches {
            data: &data,
            nobody: &nobody,
            heard: &*with.caches_went,
        };
        caches_after(clears, &of, now);
    }

    /// **`go` with what a clearing of the folders `swept` read is given**, through this machine's
    /// trash, and the time it is now; with nothing where removals do not go through the trash.
    fn with_clears<T>(
        &self,
        (with, worker): (&Clearer, &crate::measure::worker::Worker),
        pending: &Pending,
        swept: &Swept,
        clocks_agree: bool,
        stopped: &(dyn Fn() -> bool + Sync),
        go: impl FnOnce(Option<&super::clearing::run::Clears<'_>>, jiff::Timestamp) -> T,
    ) -> T {
        use super::clearing::run::{Clears, standing_in};
        let now = wall(&*self.time);
        let asked = asked_of(pending);
        let every = every_folder(&self.plane);
        let workspaces: Vec<String> = every.workspaces().into_iter().map(str::to_owned).collect();
        let limits = Limits::default();
        let records = self.records();
        let mounts = super::mounts::on_this_machine();
        let sizes = worker.kept_sizes();
        let data = crate::appstate::data_home(&self.plane);
        let mut elsewhere = data
            .as_deref()
            .map(super::child::every_state)
            .unwrap_or_default();
        elsewhere.retain(|other| other.state != self.state);
        let pressed = worker.pressed();
        let whole = |device: u64| match &pending.scope {
            Scope::Folders(_) => false,
            Scope::Every { ws } => pressed
                .iter()
                .find(|one| one.device == device)
                .is_none_or(|one| one.workspaces.iter().all(|each| ws.contains(each))),
        };
        let queue = self
            .deleting
            .as_deref()
            .map(|queue| queue as &dyn super::Later);
        super::here::with_trash_at(&self.plane, &self.state, queue, &*self.time, |trash| {
            let Some(trash) = trash else {
                return go(None, now);
            };
            go(
                Some(&Clears {
                    plane: &self.plane,
                    folders: &swept.clearable,
                    asked,
                    ignored: &swept.ignored,
                    workspaces: &workspaces,
                    elsewhere: &elsewhere,
                    whole: &whole,
                    was: &|device| worker.pressure_on(device),
                    volume: worker.volume(),
                    trigger: pending.trigger,
                    who: &*with.who,
                    events: &*with.events,
                    clocks: if clocks_agree {
                        super::removed::Clocks::Agree
                    } else {
                        super::removed::Clocks::Disagree
                    },
                    mounts: &*mounts,
                    records: &records,
                    limits: &limits,
                    trash,
                    stuck: &|mark| super::child::refuses(data.as_deref(), mark).is_some(),
                    sizes: &sizes,
                    isolation: &self.isolation,
                    stopped: &stopped,
                    heard: &|folder, because, bytes| {
                        worker.cleared(folder.clone(), because, bytes, now);
                    },
                    told: &|folder, open, bytes| {
                        let chat_ids = standing_in(&self.plane, folder, open);
                        if !chat_ids.is_empty() {
                            (with.told)(&crate::outputscleared::OutputsCleared {
                                ws: folder.ws.clone(),
                                repo: folder.repo.clone(),
                                piece: folder.piece.clone(),
                                bytes,
                                chat_ids,
                            });
                        }
                    },
                }),
                now,
            )
        })
    }
}

/// The folders `pending` reads because a chat that stood there ended.
#[cfg(unix)]
fn asked_of(pending: &Pending) -> &[Folder] {
    match &pending.scope {
        Scope::Folders(folders) if pending.trigger == Trigger::ChatClosed => folders,
        _ => &[],
    }
}

impl Real {
    /// **`go` with this machine's records, places and trash**, reading as many folders at once
    /// as `limiter` has places free.
    fn run(
        &self,
        limiter: &Limiter,
        stopped: &(dyn Fn() -> bool + Sync),
        go: impl FnOnce(&Run<'_>, Option<&super::TrashPath<'_>>) -> Swept,
    ) -> Swept {
        // Every place free: the measure worker's `du` holds the others (R-072).
        let places = limiter.take_free();
        let limits = Limits {
            readers: places.count(),
            ..Limits::default()
        };
        // Through this machine's trash (A4.2's switch, R-622): what it removes moves first, and
        // the marks its workspaces left in the trash are rolled forward, once a run (R-119).
        let records = self.records();
        let queue = self
            .deleting
            .as_deref()
            .map(|queue| queue as &dyn super::Later);
        let run = Run {
            plane: &self.plane,
            open: &*self.open,
            records: &records,
            isolation: &self.isolation,
            limits: &limits,
            stopped,
            cache: &self.cache,
            ask: &*self.ask,
        };
        // Before the app state has followed the project's arrival, no mark is read: the open
        // sweep goes through no trash and rolls nothing forward (R-147).
        if !self.arrival_followed.load(Ordering::SeqCst) {
            return go(&run, None);
        }
        super::here::with_trash_at(&self.plane, &self.state, queue, &*self.time, |trash| {
            go(&run, trash)
        })
    }

    /// Its records: on unix with the project's own state and the plane, so a mark that went
    /// through the trash can be read where its entry is.
    fn records(&self) -> StateRecords {
        let records = StateRecords::at(&self.state);
        #[cfg(unix)]
        let records = records
            .with_project(&crate::names::state(&self.plane))
            .with_plane(&self.plane)
            // A run's own marks tell no one ([`crate::marksmoved`]): the next run's read, as it
            // begins, hears them.
            .telling_no_one();
        records
    }

    #[cfg(unix)]
    fn recover_marks(&self) {
        let records = self.records();
        let workspaces: Vec<String> = every_folder(&self.plane)
            .workspaces()
            .into_iter()
            .map(str::to_owned)
            .collect();
        // Production's clock (R-606 binds tests): the wall, as the deleting child reads it.
        let wall = self.time.wall();
        let Some(now) = i64::try_from(wall)
            .ok()
            .and_then(|ms| jiff::Timestamp::from_millisecond(ms).ok())
        else {
            tracing::warn!("purlis: recovery waits: this machine's clock reads no time ({wall})");
            return;
        };
        let limits = Limits::default();
        let restore = |ws: &str, id: ulid::Ulid| {
            let with = super::restore::Restoring {
                plane: &self.plane,
                standing: &Standing::Sweeps,
                volume: &crate::measure::volume::ThisMachine,
                now,
                limits: &limits,
            };
            if let Err(why) = super::restore::recover(&with, ws, id) {
                tracing::warn!(
                    "purlis: a restore of {id} cut short waits: {}",
                    why.in_window()
                );
            }
        };
        let queue = self
            .deleting
            .as_deref()
            .map(|queue| queue as &dyn super::Later);
        let recovered =
            super::here::with_trash_at(&self.plane, &self.state, queue, &*self.time, |trash| {
                super::recover(
                    &self.plane,
                    &workspaces,
                    &super::Recovering {
                        records: &records,
                        trash,
                        limits: &limits,
                        isolation: &self.isolation,
                        restore: &restore,
                        // The run that follows on this thread rolls them forward, once (R-119).
                        rolls_forward: false,
                    },
                    now,
                )
            });
        if recovered != super::Recovered::default() {
            tracing::info!(?recovered, "purlis: recovery settled what a run left");
        }
    }
}

/// What a press hands the sweeper, and is answered at once (phase 2's acts; D24.2): its work
/// runs on the sweeper's thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Accepted;

/// What the app sees of its sweeper.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Seen {
    /// How it stands to the lock; `None` before its first try.
    pub standing: Option<Standing>,
    /// The last run's answer.
    pub swept: Option<Swept>,
    /// How many runs it has made.
    pub runs: usize,
    /// How many times it read another app's records because they had changed (R-074).
    pub records_read: usize,
    /// The workspaces it reads, as the plane listed them when it started.
    pub workspaces: Vec<String>,
    /// Each workspace's last listing ([`Heard::Listed`]), by name.
    pub listings: BTreeMap<String, Listing>,
    /// Each listed folder's last answer ([`Heard::Read`]), and when it was heard. A folder its
    /// workspace's next listing lacks is dropped.
    pub answers: BTreeMap<Folder, Answer>,
    /// Each folder's uncommitted count, from the StateCache's last round while the view was
    /// open ([`Status`]); none of a folder it could not read or has not been asked.
    pub changed: BTreeMap<Folder, u32>,
    /// Each workspace's repo heads, by repo, from the last round while the view was open
    /// ([`Status::heads`], R-299); none while it is closed.
    pub heads: Heads,
    /// Each folder's open removal mark, as each workspace's last [`Heard::Marks`] said
    /// (#8803, R-033): the Repos view reads such a folder as Removing, or set aside.
    pub marks: BTreeMap<Folder, crate::reposmodel::Marked>,
    /// Which read each workspace's marks are from ([`MarksReads`]): a read begun before it is
    /// never kept over it.
    pub marks_read: BTreeMap<String, u64>,
    /// Each workspace's standing set-aside marks, as its last [`Heard::Marks`] said (R-628):
    /// the Repos view's notices, read in the marks' own scan, so they follow it.
    pub set_aside: BTreeMap<String, Vec<crate::reposmodel::SetAsideNotice>>,
    /// Each workspace's Removed lines of the last 30 days, newest first, as its last
    /// [`Heard::Marks`] said (F3, R-294): the model's today and Earlier are both read here, so
    /// neither reads a file. None of a workspace whose lines were never read.
    pub removed: BTreeMap<String, Arc<Vec<Line>>>,
    /// What needs the person in each folder beyond the sweep's reading, read after the last
    /// run, the view open or closed ([`Status::needs`], R-287, D28.35).
    pub needs: BTreeMap<Folder, crate::reposmodel::NeedsRead>,
    /// What becomes of each finished folder's branch if its folder is removed, as its last
    /// reading said (R-314). None of a folder not read since this launch: its branch is listed
    /// as kept, and then is kept.
    pub fates: BTreeMap<Folder, super::BranchFate>,
    /// Why the person's own Remove of a folder last failed (R-195): it reads
    /// `Finished(Failed(why))` at once, with nothing counted and nothing tried again.
    pub failures: BTreeMap<Folder, super::FailWhy>,
    /// **The branches an earlier tidy left with no folder** (R-186): the first list shows them.
    /// Nothing fills it before phase 3's B1.4, which finds and deletes them.
    pub left_behind: Vec<crate::reposmodel::LeftBehind>,
    /// What the last run that read each folder found of its build outputs (#10750). None of a
    /// folder not read since this launch: the list for Clear build outputs keeps it.
    pub outputs: BTreeMap<Folder, Found>,
    /// From when an age can be told ([`super::clocks`]), as last looked at; `None` before that.
    pub ages_from: Option<Timestamp>,
}

/// **The reads of the open marks, in order** (#8803; the #8929 review's Must 2): every read of a
/// workspace's open marks, a run's and each one a mark's telling asks for, takes its number
/// before it scans, and is kept only over a read begun before it. So whatever order reads end
/// and are applied in, the marks kept are from the read begun last: a mark written and told
/// while an older read is out is never dropped by it, and a released one never brought back.
/// No lock is held while the marks are scanned.
#[derive(Debug, Default)]
pub struct MarksReads {
    begun: std::sync::atomic::AtomicU64,
}

impl MarksReads {
    /// **Reads `wss`' open marks with `scan`, one scan for them all, and keeps each workspace's
    /// in `seen` at `at`**, unless a read begun after this one kept that workspace's first.
    /// Whether any workspace's marks changed. A scan that fails keeps nothing: the marks last
    /// read stand.
    pub fn read(
        &self,
        seen: &Mutex<Seen>,
        wss: &[String],
        scan: impl FnOnce() -> io::Result<Scanned>,
        at: jiff::Timestamp,
    ) -> bool {
        let number = self.begun.fetch_add(1, Ordering::SeqCst) + 1;
        let Scanned {
            marks,
            set_aside,
            mut removed,
        } = match scan() {
            Ok(scanned) => scanned,
            Err(why) => {
                tracing::warn!(%why, "purlis: the open removal marks were not read for the Repos view");
                return false;
            }
        };
        let mut seen = lock(seen);
        let mut changed = false;
        for ws in wss {
            if seen.marks_read.get(ws).is_some_and(|kept| *kept > number) {
                continue;
            }
            seen.marks_read.insert(ws.clone(), number);
            let of_ws: Vec<_> = marks
                .iter()
                .filter(|(folder, _)| folder.ws == *ws)
                .cloned()
                .collect();
            let before: Vec<_> = seen
                .marks
                .iter()
                .filter(|(folder, _)| folder.ws == *ws)
                .map(|(folder, mark)| (folder.clone(), mark.clone()))
                .collect();
            let notices: Vec<_> = set_aside
                .iter()
                .filter(|notice| notice.ws == *ws)
                .cloned()
                .collect();
            changed |= before != of_ws
                || seen.set_aside.get(ws).map_or(&[][..], Vec::as_slice) != notices.as_slice();
            let lines = removed.remove(ws);
            changed |= lines.as_ref().is_some_and(|lines| {
                let before = seen.removed.get(ws).map_or(&[][..], |kept| kept.as_slice());
                before != lines.as_slice()
            });
            seen.heard(
                Heard::Marks {
                    ws: ws.clone(),
                    marks: of_ws,
                    set_aside: notices,
                    removed: lines.map(Arc::new),
                },
                at,
            );
        }
        changed
    }
}

/// **What one scan of the intent record read** for the Repos view: the open marks, and the
/// standing set-aside ones with their notices (R-628); and what Removed holds of each workspace
/// (F3), none of one whose lines could not be read.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Scanned {
    pub marks: Vec<(Folder, crate::reposmodel::Marked)>,
    pub set_aside: Vec<crate::reposmodel::SetAsideNotice>,
    pub removed: BTreeMap<String, Vec<Line>>,
}

impl From<Vec<(Folder, crate::reposmodel::Marked)>> for Scanned {
    fn from(marks: Vec<(Folder, crate::reposmodel::Marked)>) -> Self {
        Self {
            marks,
            ..Self::default()
        }
    }
}

/// **A workspace's listing, as the sweeper heard it** (V2.4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listing {
    /// When it was heard, on the wall of the sweeper's clock.
    pub at: jiff::Timestamp,
    pub repos: Vec<String>,
    pub folders: Vec<ListedFolder>,
}

/// **A folder's answer, as the sweeper heard it** (V2.4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub answer: Result<Removal, Kept>,
    /// When it was heard, on the wall of the sweeper's clock.
    pub at: jiff::Timestamp,
    /// Kept from an earlier launch ([`super::kept`]) and not read again since (R-078).
    pub stale: bool,
}

impl Seen {
    /// Keeps what a run heard at `at`.
    pub(crate) fn heard(&mut self, heard: Heard, at: jiff::Timestamp) {
        match heard {
            Heard::Listed { ws, repos, folders } => {
                // An answer stays only where this listing says the same of its folder as the one
                // it was read under: a folder gone since, or cut again under the same name on
                // another branch, is not read until it is read again. A commit its branch gained
                // since (#8995) leaves it the same folder.
                let before = self.listings.get(&ws);
                fn same(one: &ListedFolder) -> (&Option<String>, &std::path::PathBuf, bool) {
                    (&one.branch, &one.path, one.gone)
                }
                let unchanged = |folder: &Folder| {
                    let now = folders.iter().find(|one| one.folder == *folder).map(same);
                    let then = before
                        .and_then(|listing| {
                            listing.folders.iter().find(|one| one.folder == *folder)
                        })
                        .map(same);
                    now.is_some() && now == then
                };
                self.answers
                    .retain(|folder, _| folder.ws != ws || unchanged(folder));
                self.fates
                    .retain(|folder, _| folder.ws != ws || unchanged(folder));
                self.failures
                    .retain(|folder, _| folder.ws != ws || unchanged(folder));
                self.outputs
                    .retain(|folder, _| folder.ws != ws || unchanged(folder));
                self.listings.insert(ws, Listing { at, repos, folders });
            }
            Heard::Read { answers, fates, .. } => {
                for (folder, answer) in answers {
                    self.fates.remove(&folder);
                    if answer.is_err() {
                        self.failures.remove(&folder);
                    }
                    self.answers.insert(
                        folder,
                        Answer {
                            answer,
                            at,
                            stale: false,
                        },
                    );
                }
                self.fates.extend(fates);
            }
            Heard::Marks {
                ws,
                marks,
                set_aside,
                removed,
            } => {
                self.marks.retain(|folder, _| folder.ws != ws);
                self.marks.extend(marks);
                if set_aside.is_empty() {
                    self.set_aside.remove(&ws);
                } else {
                    self.set_aside.insert(ws.clone(), set_aside);
                }
                if let Some(lines) = removed {
                    self.lines_heard(ws, lines);
                }
            }
        }
    }

    /// **Keeps `ws`'s Removed `lines`**, and takes each folder a new one removed out of its
    /// listing in the same step, so the model never shows a folder and its line at once, nor
    /// neither, and one event names both (R-086). The first lines heard take nothing: the
    /// listing may be newer than any of them.
    fn lines_heard(&mut self, ws: String, lines: Arc<Vec<Line>>) {
        if let Some(before) = self.removed.get(&ws).map(Arc::clone) {
            let known: std::collections::HashSet<&str> =
                before.iter().map(|line| line.entry.id.as_str()).collect();
            for line in lines.iter() {
                if line.took_the_folder() && !known.contains(line.entry.id.as_str()) {
                    self.removed(&line.folder);
                }
            }
        }
        self.removed.insert(ws, lines);
    }

    /// **`folder` was removed**: nothing of it is listed until git lists it again.
    fn removed(&mut self, folder: &Folder) {
        if let Some(listing) = self.listings.get_mut(&folder.ws) {
            listing.folders.retain(|listed| listed.folder != *folder);
        }
        self.answers.remove(folder);
        self.fates.remove(folder);
        self.failures.remove(folder);
        self.outputs.remove(folder);
    }

    /// Whether an age can be told now on `time`, the sweeper's clock ([`super::clocks`]).
    pub fn ages_told(&self, time: &dyn Time) -> bool {
        self.ages_from
            .is_some_and(|from| Timestamp::read(time) >= from)
    }

    /// Keeps what a run of `scope` found of each folder's build outputs: `outputs` is all of it, so
    /// one of the scope that is not there was not read.
    fn read_outputs(&mut self, scope: &Scope, outputs: BTreeMap<Folder, Found>) {
        self.outputs.retain(|folder, _| !covers(scope, folder));
        self.outputs.extend(outputs);
    }

    /// **Takes in the kept readings** (R-078): each workspace it reads that has no listing yet
    /// is given its kept one, and each folder that listing names its kept answer, stale.
    pub(crate) fn kept(&mut self, readings: super::kept::Readings) {
        let (listings, mut answers) = readings.into_parts();
        for (ws, listing) in listings {
            if !self.workspaces.contains(&ws) || self.listings.contains_key(&ws) {
                continue;
            }
            for listed in &listing.folders {
                if let Some(mut answer) = answers.remove(&listed.folder) {
                    answer.stale = true;
                    self.answers.entry(listed.folder.clone()).or_insert(answer);
                }
            }
            self.listings.insert(ws, listing);
        }
    }

    /// Each repo of each listing, with the folders it lists that are on disk, in order: what one
    /// round of the StateCache asks, a repo at a time.
    fn repos_to_ask(&self) -> Vec<Vec<(Folder, PathBuf)>> {
        let mut asks = Vec::new();
        for ws in &self.workspaces {
            let Some(listing) = self.listings.get(ws) else {
                continue;
            };
            for repo in &listing.repos {
                let folders: Vec<(Folder, PathBuf)> = listing
                    .folders
                    .iter()
                    .filter(|listed| listed.folder.repo == *repo && !listed.gone)
                    .map(|listed| (listed.folder.clone(), listed.path.clone()))
                    .collect();
                if !folders.is_empty() {
                    asks.push(folders);
                }
            }
        }
        asks
    }
}

/// **The marks' thread** (#8803): each workspace a mark's telling names, and every other one
/// named meanwhile, read in one scan ([`read_marks`]), until the sweeper is let go of.
fn reading_marks(
    shared: &Shared,
    time: &dyn Time,
    told: &std::sync::mpsc::Receiver<Option<String>>,
) {
    while let Ok(Some(first)) = told.recv() {
        let mut wss = vec![first];
        loop {
            match told.try_recv() {
                Ok(Some(ws)) => {
                    if !wss.contains(&ws) {
                        wss.push(ws);
                    }
                }
                Ok(None) => return,
                Err(_) => break,
            }
        }
        read_marks(shared, time, &wss, Judging::WhatMoved);
    }
}

/// **Reads `wss`' open marks, one scan, in order with every other read** ([`MarksReads`]),
/// and tells the model where they changed. Nothing before the app state is made: the first run
/// reads them.
fn read_marks(shared: &Shared, time: &dyn Time, wss: &[String], judging: Judging) {
    let Some(state) = lock(&shared.state).clone() else {
        return;
    };
    let now = wall(time);
    let scanning = Scanning {
        state: &state,
        plane: &shared.plane,
        seen: &shared.seen,
        now: Now::here(now),
        keep_for: shared.keep_for,
        judging,
    };
    let changed = shared
        .reads
        .read(&shared.seen, wss, || scan_marks(&scanning, wss), now);
    if changed && let Some(moved) = lock(&shared.marks_moved).clone() {
        moved();
    }
}

/// **Which of today's lines a read judges again** (R-294): whether each can be restored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Judging {
    /// A run begins: every one, since a branch or a hidden ref may have moved.
    Every,
    /// A mark's line was written: the repos whose lines moved since they were last judged.
    WhatMoved,
}

/// What a scan of the marks and of Removed reads, and is read against.
#[cfg_attr(
    not(unix),
    expect(dead_code, reason = "Windows records no removal yet (D27.2)")
)]
struct Scanning<'a> {
    state: &'a Path,
    plane: &'a Path,
    seen: &'a Mutex<Seen>,
    now: Now,
    keep_for: std::time::Duration,
    judging: Judging,
}

/// `wss`' open marks in the intent record, and its standing set-aside ones (R-628), their places
/// read against the project (F1.2's `view_marks`); and their Removed lines (F3). Windows records
/// no removal yet (D27.2), so there is none there.
fn scan_marks(with: &Scanning<'_>, wss: &[String]) -> io::Result<Scanned> {
    #[cfg(unix)]
    {
        let named: Vec<&str> = wss.iter().map(String::as_str).collect();
        let (marks, set_aside, notes) =
            super::intent::StateRecords::reading(with.state, with.plane).view_of(&named)?;
        let notes: BTreeMap<ulid::Ulid, crate::reposmodel::SetAsideNote> =
            notes.into_iter().collect();
        let mut removed = BTreeMap::new();
        for ws in wss {
            match removed_lines(with, ws, &notes) {
                Ok(lines) => {
                    removed.insert(ws.clone(), lines);
                }
                Err(why) => {
                    tracing::warn!(%why, "purlis: what was removed was not read for the Repos view");
                }
            }
        }
        Ok(Scanned {
            marks,
            set_aside,
            removed,
        })
    }
    #[cfg(not(unix))]
    {
        let _ = (with, wss);
        Ok(Scanned::default())
    }
}

/// **`ws`'s Removed lines, as the model holds them** (F3, R-289, R-294): each from its records,
/// its set-aside note from `notes`; and today's judged, a repo at a time, where `with` says to.
/// A repo whose lines are as they were keeps what they were judged.
#[cfg(unix)]
fn removed_lines(
    with: &Scanning<'_>,
    ws: &str,
    notes: &BTreeMap<ulid::Ulid, crate::reposmodel::SetAsideNote>,
) -> io::Result<Vec<Line>> {
    use crate::reposmodel::lines::is_today;
    use crate::reposmodel::removed::heard;

    let read = super::removed::Removed::at(with.state).read(ws, with.now.at, with.keep_for)?;
    let empty = |piece: (&str, &str)| {
        crate::worktree::path_for(with.plane, ws, piece.0, piece.1)
            .ok()
            .and_then(|at| at.symlink_metadata().err())
            .is_some_and(|why| why.kind() == io::ErrorKind::NotFound)
    };
    let mut lines: Vec<Line> = read
        .entries
        .iter()
        .map(|entry| {
            let gone = empty((&entry.repo, &entry.piece));
            heard(ws, entry, notes.get(&entry.id).cloned(), gone)
        })
        .collect();
    let before = lock(with.seen).removed.get(ws).map(Arc::clone);
    let was = |line: &Line| {
        before
            .as_ref()
            .and_then(|kept| kept.iter().find(|kept| kept.entry.id == line.entry.id))
    };
    // What a judging reads of a line: with these as they were, so is its answer.
    let as_it_was = |line: &Line| {
        was(line).is_some_and(|kept| {
            kept.entry.branch == line.entry.branch
                && kept.entry.set_aside == line.entry.set_aside
                && kept.restored == line.restored
                && kept.place_empty == line.place_empty
        })
    };
    let moved: std::collections::BTreeSet<String> = lines
        .iter()
        .filter(|line| is_today(line.entry.at, &with.now))
        .filter(|line| with.judging == Judging::Every || !as_it_was(line))
        .map(|line| line.entry.repo.clone())
        .collect();
    let judge: Vec<&super::removed::Entry> = read
        .entries
        .iter()
        .zip(&lines)
        .filter(|(_, line)| is_today(line.entry.at, &with.now) && moved.contains(&line.entry.repo))
        .map(|(entry, _)| entry)
        .collect();
    let judged = super::restore::judge(with.plane, with.state, ws, &judge);
    for (entry, line) in read.entries.iter().zip(&mut lines) {
        if let Some((restore, tip_moved)) = judged.get(&entry.id) {
            line.entry.restore = restore.clone();
            line.entry.tip_moved = *tip_moved;
        } else if as_it_was(line)
            && let Some(kept) = was(line)
        {
            let (restore, tip_moved) = (kept.entry.restore.clone(), kept.entry.tip_moved);
            line.entry.restore = restore;
            line.entry.tip_moved = tip_moved;
        }
    }
    Ok(lines)
}

/// The wall time `time` reads now.
fn wall(time: &dyn Time) -> jiff::Timestamp {
    i64::try_from(time.wall())
        .ok()
        .and_then(|ms| jiff::Timestamp::from_millisecond(ms).ok())
        .unwrap_or(jiff::Timestamp::UNIX_EPOCH)
}

/// What the sweeper's thread shares with its owner.
struct Shared {
    stopped: AtomicBool,
    /// Whether any window holds the Repos view open (R-281).
    view_open: AtomicBool,
    /// Set by [`Sweeper::repos_view`], so the waiting thread wakes for it.
    viewed: AtomicBool,
    handed: Mutex<Vec<(Trigger, Scope)>>,
    /// The lists a person said yes to that no turn of the thread has taken yet.
    applying: Mutex<Vec<Applying>>,
    /// The branch folders of the chats that ended since the thread last looked: `None` for one
    /// that stood in none.
    left: Mutex<Vec<Option<Folder>>>,
    /// Folders [`Sweeper::hand_once`] handed that no run has taken yet.
    waiting: Mutex<Vec<Folder>>,
    seen: Mutex<Seen>,
    /// The project's app state once made, where the open marks are read (#8803).
    state: Mutex<Option<PathBuf>>,
    /// The project's root, which a mark's place is read against (R-628).
    plane: PathBuf,
    /// Every read of the open marks, in order (#8803).
    reads: MarksReads,
    /// How long Removed is kept ([`Limits::keep_for`]).
    keep_for: std::time::Duration,
    /// Told each time a read changes the marks kept, so the Repos view's model follows
    /// ([`Sweeper::marks_teller`]).
    marks_moved: Mutex<Option<MarksMoved>>,
}

/// What a sweeper tells when a read changed the open marks it keeps (#8803).
pub type MarksMoved = Arc<dyn Fn() + Send + Sync>;

/// **What a sweeper is started with.**
pub struct Built {
    pub plane: PathBuf,
    /// The project's app state, made on the sweeper's thread; why not, where it could not be.
    /// Asked again at each tick until it is made.
    pub state: Box<dyn Fn() -> Result<PathBuf, String> + Send>,
    pub time: Arc<dyn Time>,
    /// The steps it runs, given the app state, once it holds the lock.
    pub steps: Box<dyn Fn(PathBuf) -> Box<dyn Steps> + Send>,
    pub limits: Limits,
    /// Told each workspace's listing as it is heard (C2): the app's merge watches learn from it
    /// which clones have branch folders. It must only take note and return: it runs on the
    /// sweep's own threads, inside the run's count.
    pub listed: Option<Listed>,
    /// The project's measure worker (D2), whose limiter the sweeper's thread shares; none where
    /// it did not start, and the sweeper's thread then has a limiter of its own.
    pub measure: Option<Arc<crate::measure::worker::Worker>>,
    /// The data home the kept readings are in ([`super::kept`]); `None` keeps none.
    pub data: Option<PathBuf>,
    /// The StateCache the model asks while the view is open; `None` asks none.
    pub status: Option<Arc<dyn Status>>,
}

/// What a sweeper tells each workspace's listing to: its name and the listing ([`Built::listed`]).
pub type Listed = Arc<dyn Fn(&str, &Listing) + Send + Sync>;

/// **One project's sweeper**: its thread, stopped and joined when dropped.
pub struct Sweeper {
    shared: Arc<Shared>,
    /// The limits it was built with, which the Repos view's words state (R-003).
    limits: Limits,
    time: Arc<dyn Time>,
    measure: Option<Arc<crate::measure::worker::Worker>>,
    thread: Option<std::thread::JoinHandle<()>>,
    /// Where a mark's telling hands a workspace's name to the marks' thread; `None` stops it.
    marks: std::sync::mpsc::Sender<Option<String>>,
    /// The thread that reads a workspace's marks when a mark's telling names it (#8803).
    marks_thread: Option<std::thread::JoinHandle<()>>,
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
            view_open: AtomicBool::new(false),
            viewed: AtomicBool::new(false),
            handed: Mutex::default(),
            applying: Mutex::default(),
            left: Mutex::default(),
            waiting: Mutex::default(),
            seen: Mutex::default(),
            state: Mutex::default(),
            plane: built.plane.clone(),
            reads: MarksReads::default(),
            keep_for: built.limits.keep_for,
            marks_moved: Mutex::default(),
        });
        let time = Arc::clone(&built.time);
        let measure = built.measure.clone();
        let limits = built.limits.clone();
        let (marks, told) = std::sync::mpsc::channel();
        let marks_thread = {
            let (shared, time) = (Arc::clone(&shared), Arc::clone(&time));
            std::thread::Builder::new()
                .name("purlis-sweeper-marks".into())
                .spawn(move || reading_marks(&shared, &*time, &told))?
        };
        let thread = {
            let shared = Arc::clone(&shared);
            std::thread::Builder::new()
                .name("purlis-sweeper".into())
                .spawn(move || sweeping(built, &shared, &counts))
        };
        let thread = match thread {
            Ok(thread) => thread,
            Err(why) => {
                let _ = marks.send(None);
                let _ = marks_thread.join();
                return Err(why);
            }
        };
        Ok(Sweeper {
            shared,
            limits,
            time,
            measure,
            thread: Some(thread),
            marks,
            marks_thread: Some(marks_thread),
        })
    }

    /// **Tells the thread `trigger`, for `scope`**: its schedule makes it due, and the thread
    /// runs it; answered at once.
    pub fn hand(&self, trigger: Trigger, scope: Scope) -> Accepted {
        lock(&self.shared.handed).push((trigger, scope));
        self.time.wake();
        Accepted
    }

    /// **A chat that stood in `folder`, or in no branch folder, ended** (D-DISK-4, #10749), and its
    /// closed record is written: the folder is read an hour from now, and its build outputs go if
    /// they were unused for that long; at once where its disk is at the floor ([`Leaving`]). So is
    /// each folder an earlier chat left that waits for a chat to end.
    pub fn chat_ended(&self, folder: Option<Folder>) {
        lock(&self.shared.left).push(folder);
        self.time.wake();
    }

    /// **`folder` read again by `trigger`, unless a read of it is already waiting** (F2.1): asks
    /// made before a run takes it are one pass. Answers whether it was handed.
    pub fn hand_once(&self, trigger: Trigger, folder: Folder) -> bool {
        {
            let mut waiting = lock(&self.shared.waiting);
            if waiting.contains(&folder) {
                return false;
            }
            waiting.push(folder.clone());
        }
        self.hand(trigger, Scope::Folders(vec![folder]));
        true
    }

    /// **Tells the thread to stop**, and does not wait for it: dropping the sweeper waits. A
    /// quit stops every project's sweeper at once, then lets go of each.
    pub fn stop(&self) {
        self.shared.stopped.store(true, Ordering::SeqCst);
        self.time.wake();
    }

    /// **Whether any window holds the Repos view open** (R-281, D28.21): while one does, the
    /// thread asks the StateCache once as it opens and after each run; while none does, it asks
    /// nothing. The app's registry of who holds it is its own; this is its level. Answered at
    /// once, and the thread is woken only where the level changed.
    pub fn repos_view(&self, open: bool) {
        if self.shared.view_open.swap(open, Ordering::SeqCst) != open {
            self.shared.viewed.store(true, Ordering::SeqCst);
            self.time.wake();
        }
    }

    /// The limits it was built with (R-003): every Repos view string that states one, states
    /// these.
    pub fn limits(&self) -> &Limits {
        &self.limits
    }

    /// **Who a mark's telling tells, for this sweeper's project** (#8803,
    /// [`crate::marksmoved`]): it hands the workspace's name to the sweeper's marks thread and
    /// returns, taking no lock, so it may be told under a workspace's claims lock (R-113). That
    /// thread reads the workspace's open marks, in order with every other read
    /// ([`MarksReads`]), and tells `moved` where they changed. `moved` is told the same way when
    /// a run's read changes them.
    pub fn marks_teller(&self, moved: MarksMoved) -> crate::marksmoved::Told {
        *lock(&self.shared.marks_moved) = Some(moved);
        let marks = self.marks.clone();
        Arc::new(move |ws: &str| {
            // Gone only once the sweeper is: nothing is read for it any more.
            let _ = marks.send(Some(ws.to_owned()));
        })
    }

    /// **Reads every workspace's marks again**, on its marks' thread (R-628): what the app asks
    /// when a deleting child ended, since the child's own lines (a `set_aside` where the entry
    /// changed after `removed`, a `deleted`) tell no one.
    pub fn read_every_mark(&self) {
        for ws in lock(&self.shared.seen).workspaces.clone() {
            let _ = self.marks.send(Some(ws));
        }
    }

    /// What it has seen so far.
    pub fn seen(&self) -> Seen {
        lock(&self.shared.seen).clone()
    }

    /// Hands it left-behind branches, as phase 3's B1.4 will find them.
    #[cfg(any(test, feature = "test-support"))]
    pub fn with_left_behind(&self, branches: Vec<crate::reposmodel::LeftBehind>) {
        lock(&self.shared.seen).left_behind = branches;
    }

    /// The project's measure worker, beside it (D2); none where it did not start.
    pub fn measure(&self) -> Option<&Arc<crate::measure::worker::Worker>> {
        self.measure.as_ref()
    }
}

impl Drop for Sweeper {
    fn drop(&mut self) {
        self.shared.stopped.store(true, Ordering::SeqCst);
        self.time.wake();
        let _ = self.marks.send(None);
        if let Some(thread) = self.marks_thread.take()
            && thread.thread().id() != std::thread::current().id()
        {
            let _ = thread.join();
        }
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
            // A link is not followed: one pointing above would never end.
            let Ok(meta) = std::fs::symlink_metadata(entry.path()) else {
                continue;
            };
            if meta.file_type().is_symlink() {
                continue;
            }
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

/// **Whether the sweeper runs nothing for `pending`**: until phase 3's B5 a due the timer alone
/// caused (R-624, D25.2), though one another trigger is merged into still runs; and every due
/// of an app that does not hold the lock (R-074).
pub fn passes_over(pending: &Pending, standing: &Standing) -> bool {
    pending.timer_only() || *standing != Standing::Sweeps
}

/// **When a disk under pressure has its folders read again to be cleared** (D4.2, #8207, R-258):
/// at once as it comes to a level that clears, or falls to the floor, then every
/// [`Limits::timer`] while it lasts, since what is in use now is unused later; never once its
/// pressure is off. A disk is its device.
#[derive(Debug, Default)]
pub struct Pressing {
    /// Each such disk's last read for it, and the level it had.
    read: BTreeMap<u64, (Pressure, Timestamp)>,
}

impl Pressing {
    /// **When the first of `disks` is due**, and which workspaces are due at `now`. `clears` says
    /// whether a level clears anything; none is due before `from`, when the clocks are known.
    pub fn due(
        &mut self,
        disks: &[Pressed],
        clears: &dyn Fn(&Pressure) -> bool,
        from: Timestamp,
        limits: &Limits,
        now: Timestamp,
    ) -> (Option<Timestamp>, Vec<String>) {
        let clearing: Vec<&Pressed> = disks
            .iter()
            .filter(|one| !one.workspaces.is_empty() && clears(&one.pressure))
            .collect();
        self.read
            .retain(|device, _| clearing.iter().any(|one| one.device == *device));
        let mut first: Option<Timestamp> = None;
        let mut workspaces = std::collections::BTreeSet::new();
        for one in clearing {
            let at = match self.read.get(&one.device) {
                Some((level, at))
                    if *level == Pressure::Floor || one.pressure != Pressure::Floor =>
                {
                    at.after(limits.timer)
                }
                _ => now,
            }
            .max(from);
            if at <= now {
                workspaces.extend(one.workspaces.iter().cloned());
            }
            first = Some(first.map_or(at, |first| first.min(at)));
        }
        (first, workspaces.into_iter().collect())
    }

    /// Each of `disks` whose every workspace is in `scope` was read at `now`.
    pub fn ran(&mut self, disks: &[Pressed], scope: &Scope, now: Timestamp) {
        let Scope::Every { ws } = scope else {
            return;
        };
        for one in disks {
            if one.workspaces.iter().all(|each| ws.contains(each)) {
                self.read.insert(one.device, (one.pressure.clone(), now));
            }
        }
    }
}

/// **When a folder whose chat ended is read to be cleared** (D-DISK-4, #10749): once its build
/// outputs will have been unused for [`Limits::unused_after`], and at once while its disk is at the
/// floor. One reading a folder, none while no ended chat left anything it may clear, so this is no
/// poll (ADR 0086). One that could not be judged is read again an hour later, and one that another
/// chat or a task keeps waits for the next chat to end. It keeps nothing on the disk: the project's
/// open sweep reads every folder, and finds what an earlier launch left.
#[derive(Debug, Default)]
pub struct Leaving {
    due: BTreeMap<Folder, Timestamp>,
    /// Those that wait for a chat to end.
    kept: BTreeSet<Folder>,
}

impl Leaving {
    /// A chat that stood in `folder`, or in none, ended at `now`, with `disks` under pressure.
    pub fn told(
        &mut self,
        folder: Option<Folder>,
        disks: &[Pressed],
        limits: &Limits,
        now: Timestamp,
    ) {
        for folder in std::mem::take(&mut self.kept).into_iter().chain(folder) {
            let at_the_floor = disks
                .iter()
                .any(|one| one.pressure == Pressure::Floor && one.workspaces.contains(&folder.ws));
            let due = if at_the_floor {
                now
            } else {
                now.after(limits.unused_after)
            };
            self.due.insert(folder, due);
        }
    }

    /// When the first of them is due, none before `from`, when the clocks are known.
    pub fn next(&self, from: Timestamp) -> Option<Timestamp> {
        self.due.values().min().map(|at| (*at).max(from))
    }

    /// The folders due at `now`.
    pub fn due(&self, from: Timestamp, now: Timestamp) -> Vec<Folder> {
        self.due
            .iter()
            .filter(|(_, at)| (**at).max(from) <= now)
            .map(|(folder, _)| folder.clone())
            .collect()
    }

    /// A run read the folders of `scope`, and at `now` answered those worth reading `again`.
    pub fn ran(&mut self, scope: &Scope, again: Vec<(Folder, Again)>, now: Timestamp) {
        self.due.retain(|folder, _| !covers(scope, folder));
        self.kept.retain(|folder| !covers(scope, folder));
        for (folder, when) in again {
            match when {
                Again::In(wait) => {
                    self.due.insert(folder, now.after(wait));
                }
                Again::OnceAChatEnds => {
                    self.kept.insert(folder);
                }
            }
        }
    }
}

/// **When the model asks the StateCache** (R-281, D28.21): once as the view opens, then after
/// each run while it is open; never while it is closed. Where no watch vouches for the cache
/// (Linux), at most one round per [`Limits::working_tree_reread`], never one per run.
#[derive(Debug, Default)]
struct ViewAsking {
    /// Whether a window held the view open when last looked.
    open: bool,
    /// Whether a run has ended: none asks before the open sweep has read, which the kept rows
    /// wait on (R-078), nor of a kept listing git may no longer give.
    swept: bool,
    /// An ask is owed: the view opened, or a run ended while it was open.
    owed: bool,
    /// When the last round began.
    last: Option<Timestamp>,
}

impl ViewAsking {
    /// Reads whether a window holds the view now: one opening owes an ask, and a closed view owes
    /// none and forgets what was asked, so a view that opens again draws no old count.
    fn viewed(&mut self, shared: &Shared) {
        shared.viewed.store(false, Ordering::SeqCst);
        let open = shared.view_open.load(Ordering::SeqCst);
        if open && !self.open {
            self.owed = true;
        }
        if !open {
            self.owed = false;
            if self.open {
                let mut seen = lock(&shared.seen);
                seen.changed.clear();
                seen.heads.clear();
            }
        }
        self.open = open;
    }

    /// A run has ended: while the view is open, it owes an ask.
    fn ran(&mut self) {
        self.swept = true;
        if self.open {
            self.owed = true;
        }
    }

    /// When the owed ask may be made: `None` where none is owed.
    fn ask_by(&self, status: &dyn Status, limits: &Limits, now: Timestamp) -> Option<Timestamp> {
        if !(self.open && self.owed && self.swept) {
            return None;
        }
        Some(match self.last {
            Some(last) if !status.watched() => last.after(limits.working_tree_reread),
            _ => now,
        })
    }

    fn asked(&mut self, at: Timestamp) {
        self.owed = false;
        self.last = Some(at);
    }
}

/// Each workspace's heads, by repo.
pub type Heads = BTreeMap<String, BTreeMap<String, crate::reposmodel::RepoHead>>;

/// **The heads a round keeps**: each listed workspace's, as `read` read them, and where a
/// workspace could not be read (`None`), what `before` held for it. A workspace no longer
/// listed is dropped.
pub fn kept_heads(
    before: &Heads,
    read: BTreeMap<String, Option<BTreeMap<String, crate::reposmodel::RepoHead>>>,
) -> Heads {
    read.into_iter()
        .filter_map(|(ws, read)| {
            let kept = read.or_else(|| before.get(&ws).cloned())?;
            Some((ws, kept))
        })
        .collect()
}

/// **One round of the StateCache**: each repo's whole listing, a repo at a time, its answers
/// kept in [`Seen::changed`], then each listed workspace's repo heads, kept in [`Seen::heads`].
/// Nothing of the sweeper's is locked while any reads. A round cut short by a stop or a
/// closed view keeps nothing.
fn ask(status: &dyn Status, shared: &Shared, plane: &Path) {
    let (repos, listed) = {
        let seen = lock(&shared.seen);
        let listed: Vec<String> = seen
            .workspaces
            .iter()
            .filter(|ws| seen.listings.contains_key(*ws))
            .cloned()
            .collect();
        (seen.repos_to_ask(), listed)
    };
    let go_on =
        || !shared.stopped.load(Ordering::SeqCst) && shared.view_open.load(Ordering::SeqCst);
    let mut changed = BTreeMap::new();
    for folders in repos {
        if !go_on() {
            return;
        }
        let paths: Vec<PathBuf> = folders.iter().map(|(_, path)| path.clone()).collect();
        let said = status.round(&paths, &go_on);
        for ((folder, _), count) in folders.into_iter().zip(said) {
            if let Some(count) = count {
                changed.insert(folder, count);
            }
        }
    }
    let mut heads = BTreeMap::new();
    for ws in listed {
        if !go_on() {
            return;
        }
        heads.insert(ws.clone(), status.heads(plane, &ws));
    }
    if !go_on() {
        return;
    }
    {
        let mut seen = lock(&shared.seen);
        seen.changed = changed;
        let kept = kept_heads(&seen.heads, heads);
        seen.heads = kept;
    }
    status.asked();
}

/// **What needs the person in each listed folder** (M2, R-287, D28.35), read after every run,
/// the view open or closed: the badge is there to draw the person in while it is closed. The
/// reading is files only ([`Status::needs`] starts no process), so M5's rule, which keeps git
/// for an open view, does not bind it.
fn needs_of(
    status: &dyn Status,
    seen: &Mutex<Seen>,
    plane: &Path,
) -> BTreeMap<Folder, crate::reposmodel::NeedsRead> {
    // Every workspace's folders in one ask, so the plane's layers are read once a sweep.
    let folders: Vec<ListedFolder> = listed_folders(&lock(seen))
        .into_iter()
        .flat_map(|(_, folders)| folders)
        .collect();
    if folders.is_empty() {
        return BTreeMap::new();
    }
    status.needs(plane, &folders)
}

/// Each listed workspace, with the folders its listing names that are there.
fn listed_folders(seen: &Seen) -> Vec<(String, Vec<ListedFolder>)> {
    seen.workspaces
        .iter()
        .filter_map(|ws| {
            let listing = seen.listings.get(ws)?;
            let there = listing.folders.iter().filter(|listed| !listed.gone);
            Some((ws.clone(), there.cloned().collect()))
        })
        .collect()
}

/// **Writes what the sweeper has seen to the kept readings** (R-078), bounded to the folders
/// git lists, unless they are what was last written. A failure is logged: the next open then
/// reads every folder before it answers. Where they are not kept yet (Windows before G1), it
/// writes nothing and says nothing.
fn keep(shared: &Shared, data: &Path, plane: &Path, last: &mut Option<super::kept::Readings>) {
    let readings = super::kept::Readings::of(&lock(&shared.seen));
    if last.as_ref() == Some(&readings) {
        return;
    }
    match readings.save(data, plane) {
        Ok(()) => *last = Some(readings),
        Err(why) if why.kind() == std::io::ErrorKind::Unsupported => *last = Some(readings),
        Err(why) => {
            tracing::warn!(%why, "the folder readings were not kept: the next open reads every folder first");
        }
    }
}

/// **The thread**: takes the lock, then waits for each due and runs it, until stopped.
fn sweeping(built: Built, shared: &Shared, counts: &Carried) {
    let stopped = || shared.stopped.load(Ordering::SeqCst);
    let mut state = (built.state)();
    *lock(&shared.state) = state.as_ref().ok().cloned();
    let mut held = Lock::try_in(state.as_deref().map_err(String::as_str));
    let mut steps: Option<Box<dyn Steps>> = None;
    let limiter = built.measure.as_ref().map_or_else(
        || Limiter::new(built.limits.readers),
        |worker| worker.limiter().clone(),
    );
    let time = &*built.time;
    let mut every = every_folder(&built.plane);
    lock(&shared.seen).workspaces = every.workspaces().into_iter().map(str::to_owned).collect();
    // The kept readings, read here and never on the opening thread: `repos_model` answers them,
    // stale, before the open sweep has run a git (R-078).
    if let Some(data) = &built.data {
        let readings = super::kept::Readings::load(data, &built.plane);
        lock(&shared.seen).kept(readings);
    }
    let mut asking = ViewAsking::default();
    // The clearing of build outputs (D4.2, #8207): when an age can be told, and which disks are
    // low.
    let mut steady = Steady::begun(time, &built.limits);
    #[cfg(unix)]
    let mut expiring = super::Expiring::default();
    let mut pressing = Pressing::default();
    let mut leaving = Leaving::default();
    let measure = built.measure.as_deref();
    let moves = || measure.map_or(0, crate::measure::worker::Worker::pressure_moves);
    // What was last written to the kept readings: an unchanged run writes nothing.
    let mut kept = None;
    let mut schedule = Schedule::new(
        built.limits.clone(),
        every.workspaces().into_iter().map(str::to_owned).collect(),
        Timestamp::read(time),
    );
    // The project's open: every folder of every workspace, at once (design §3.3).
    schedule.told(Trigger::ProjectOpened, every.clone(), Timestamp::read(time));
    let mut stamp = None;
    let note = |held: &Lock, state: &Result<PathBuf, String>, stamp: &mut Option<_>| {
        let mut seen = lock(&shared.seen);
        seen.standing = Some(held.standing());
        // Another window's records, read again when they changed (R-074).
        if let (Lock::Refused(Standing::AnotherWindow), Ok(state)) = (held, state) {
            let now = Some(records_stamp(state));
            if *stamp != now {
                *stamp = now;
                seen.records_read += 1;
            }
        }
    };
    note(&held, &state, &mut stamp);
    // What a run hears is kept as it comes.
    let listed = built.listed.as_deref();
    let heard = |one: Heard| {
        let at = wall(time);
        let ws = match &one {
            Heard::Listed { ws, .. } => Some(ws.clone()),
            Heard::Read { .. } | Heard::Marks { .. } => None,
        };
        let mut seen = lock(&shared.seen);
        seen.heard(one, at);
        let listing = ws.and_then(|ws| Some((seen.listings.get(&ws)?.clone(), ws)));
        drop(seen);
        if let (Some(listed), Some((listing, ws))) = (listed, listing) {
            listed(&ws, &listing);
        }
    };
    // What needs the person in each listed folder, read again after anything lists them (D28.35).
    let read_needs = || {
        if let Some(status) = &built.status {
            let needs = counts.enter(|| needs_of(&**status, &shared.seen, &built.plane));
            lock(&shared.seen).needs = needs;
        }
    };
    // The local day the model was last told of (R-294).
    let mut day = None;
    while !stopped() {
        let now = Timestamp::read(time);
        let here = Now::here(wall(time));
        let today = here.at.to_zoned(here.zone.clone()).date();
        // A new day: today's lines go under Earlier, and what is said in days says another.
        // Told once, and the model's own window makes one event of it.
        if day.replace(today).is_some_and(|was| was != today)
            && let Some(moved) = lock(&shared.marks_moved).clone()
        {
            moved();
        }
        let midnight_due = next_midnight(&here)
            .and_then(|at| std::time::Duration::try_from(at.duration_since(here.at)).ok())
            .map(|left| now.after(left));
        for (trigger, scope) in std::mem::take(&mut *lock(&shared.handed)) {
            schedule.told(trigger, scope, now);
        }
        // The lists a person said yes to come before anything purlis does by itself (R-191).
        let acts = std::mem::take(&mut *lock(&shared.applying));
        if !acts.is_empty() {
            let clocks = std::cell::RefCell::new(&mut steady);
            for act in acts {
                let outcome = match applying::may_not(&held.standing()) {
                    Some(refused) => Some(refused),
                    None => {
                        let steps = steps.get_or_insert_with(|| {
                            (built.steps)(state.clone().unwrap_or_default())
                        });
                        let with = applying::With {
                            steps: &**steps,
                            limiter: &limiter,
                            stopped: &stopped,
                            heard: &heard,
                            seen: &shared.seen,
                            read_marks: &|wss| {
                                read_marks(shared, time, wss, Judging::WhatMoved);
                            },
                            clocks_agree: &|| clocks.borrow_mut().agree(time, &built.limits),
                        };
                        let outcome = counts.enter(|| applying::carry_out(&act, &with));
                        // It listed whole workspaces again, as a run does: the rows it left
                        // are read against their new commits.
                        read_needs();
                        asking.ran();
                        outcome
                    }
                };
                if let Some(outcome) = outcome {
                    (act.tell)(outcome);
                }
            }
            // The person's act is a run too (D25.2).
            #[cfg(unix)]
            if let Some(steps) = &steps
                && held.standing() == Standing::Sweeps
            {
                counts.enter(|| steps.expire(&mut expiring, &mut steady, &stopped));
            }
            if let Some(data) = &built.data {
                keep(shared, data, &built.plane, &mut kept);
            }
            continue;
        }
        // The Repos view's StateCache asks (R-281): only while a window holds it open, on
        // this thread, in its count scope.
        asking.viewed(shared);
        // Before the disks are read: a move between the two wakes the wait below.
        let moved = moves();
        let mut clocks_agree = steady.agree(time, &built.limits);
        lock(&shared.seen).ages_from = Some(steady.at());
        let pressed = measure.map_or_else(Vec::new, crate::measure::worker::Worker::pressed);
        if let Some(status) = &built.status
            && asking
                .ask_by(&**status, &built.limits, now)
                .is_some_and(|due| due <= now)
        {
            let began = Timestamp::read(time);
            counts.enter(|| ask(&**status, shared, &built.plane));
            asking.asked(began);
            continue;
        }
        for folder in std::mem::take(&mut *lock(&shared.left)) {
            leaving.told(folder, &pressed, &built.limits, now);
        }
        // Only once it sweeps: its first run is the project's open, whatever the disk.
        let sweeps = steps.is_some() && held.standing() == Standing::Sweeps;
        let (leaving_due, left) = if sweeps {
            (leaving.next(steady.at()), leaving.due(steady.at(), now))
        } else {
            (None, Vec::new())
        };
        let (pressing_due, low) = match &steps {
            Some(steps) if held.standing() == Standing::Sweeps => {
                let steps: &dyn Steps = &**steps;
                let clears = |pressure: &Pressure| steps.clears_under(pressure);
                pressing.due(&pressed, &clears, steady.at(), &built.limits, now)
            }
            _ => (None, Vec::new()),
        };
        let scheduled = schedule.due(now);
        // The low disks' run is no due of the schedule's, and moves none of its dues: it asks no
        // forge, and reads only the workspaces with a folder there. Nor is that of the folders
        // ended chats left, which reads those alone.
        let of_the_schedule = scheduled.is_some();
        let pending = scheduled
            .or_else(|| {
                (!low.is_empty()).then(|| {
                    Pending::new(
                        Scope::Every { ws: low },
                        Trigger::Timer,
                        Freshness::CacheOnly,
                    )
                })
            })
            .or_else(|| {
                (!left.is_empty()).then(|| {
                    Pending::new(
                        Scope::Folders(left),
                        Trigger::ChatClosed,
                        Freshness::CacheOnly,
                    )
                })
            });
        if let Some(pending) = pending {
            // A run takes every waiting folder it covers: an ask from now on is a pass of its own.
            lock(&shared.waiting).retain(|folder| !covers(&pending.scope, folder));
            // Until B5 a due the timer alone caused runs nothing (R-624, D25.2); an app without
            // the lock runs nothing.
            if of_the_schedule && passes_over(&pending, &held.standing()) {
                // Every window hidden, nothing else reads the disks: one that filled meanwhile
                // is known at the timer, and wakes this thread to clear it.
                if let Some(worker) = measure
                    && held.standing() == Standing::Sweeps
                {
                    worker.read_disks();
                }
                schedule.ran(&Swept::default(), Timestamp::read(time));
                continue;
            }
            let steps =
                steps.get_or_insert_with(|| (built.steps)(state.clone().unwrap_or_default()));
            let (swept, again, outputs) = counts.enter(|| {
                steps.recover(&limiter);
                // Every workspace's open marks, once recovery has settled what it settles, in
                // one scan (#8803): a mark not seen written, an earlier launch's or another
                // process's, is heard before the run's first listing.
                let wss: Vec<String> = pending
                    .scope
                    .workspaces()
                    .into_iter()
                    .map(str::to_owned)
                    .collect();
                read_marks(shared, time, &wss, Judging::Every);
                let swept = steps.sweep(&pending, &limiter, &stopped, &heard);
                steps.measure(&pending, &swept, &limiter);
                // Read again: a computer that slept since this run began makes a build output in
                // use look old.
                clocks_agree = steady.agree(time, &built.limits);
                lock(&shared.seen).ages_from = Some(steady.at());
                let again = steps.clear(&pending, &swept, clocks_agree, &stopped);
                #[cfg(unix)]
                steps.expire(&mut expiring, &mut steady, &stopped);
                // After the clearing: what it took is no longer there to go.
                let outputs = steps.outputs(&swept, &stopped);
                (swept, again, outputs)
            });
            let ended = Timestamp::read(time);
            leaving.ran(&pending.scope, again, ended);
            if of_the_schedule {
                schedule.ran(&swept, ended);
            }
            if clocks_agree {
                pressing.ran(&pressed, &pending.scope, ended);
            }
            read_needs();
            {
                let mut seen = lock(&shared.seen);
                seen.read_outputs(&pending.scope, outputs);
                seen.swept = Some(swept);
                seen.runs += 1;
            }
            if let Some(data) = &built.data {
                keep(shared, data, &built.plane, &mut kept);
            }
            asking.ran();
            continue;
        }
        let handed = || {
            !lock(&shared.handed).is_empty()
                || !lock(&shared.applying).is_empty()
                || !lock(&shared.left).is_empty()
        };
        // The pressure is read as a number, under no lock: the clock asks this under its own.
        let woken =
            || stopped() || handed() || shared.viewed.load(Ordering::SeqCst) || moves() != moved;
        let asking_due = built
            .status
            .as_ref()
            .and_then(|status| asking.ask_by(&**status, &built.limits, now));
        let due = [
            schedule.next_due(now),
            asking_due,
            pressing_due,
            leaving_due,
            midnight_due,
        ]
        .into_iter()
        .flatten()
        .min();
        let came = match due {
            Some(due) => due.wait_on_or(time, &woken),
            // Nothing is due until it is told: only a stop, a trigger or the view wakes it.
            None => time.wait_until_or(u64::MAX, &woken),
        };
        // A stop that comes as the time does is a stop: it notes no wakeup and tries nothing.
        if came && !stopped() {
            counts.enter(counting::note_a_wakeup);
            // A tick tries the lock again, and reads another window's records again (R-074).
            if !matches!(held, Lock::Held(_)) {
                // The app state too, where it could not be made before.
                if state.is_err() {
                    state = (built.state)();
                    *lock(&shared.state) = state.as_ref().ok().cloned();
                }
                held = Lock::try_in(state.as_deref().map_err(String::as_str));
                note(&held, &state, &mut stamp);
                // Taken over: this app's own open sweep, as the first app's was, of the
                // workspaces there now.
                if matches!(held, Lock::Held(_)) {
                    every = every_folder(&built.plane);
                    lock(&shared.seen).workspaces =
                        every.workspaces().into_iter().map(str::to_owned).collect();
                    schedule.told(Trigger::ProjectOpened, every.clone(), Timestamp::read(time));
                }
            }
        }
    }
}
