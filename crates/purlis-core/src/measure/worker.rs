// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The measure worker** (D2, #8162, design §5.2, §5.3): one long-lived thread per held
//! project, beside its sweeper, that keeps each branch folder's size. The app starts it (its
//! `measure` module) and hands it the real [`Measure`] and [`Volume`]; the thread is here, so a
//! test drives it on T1's `VirtualClock` with the fakes.
//!
//! - **What it measures** is what the sweep read ([`Worker::swept`]): each folder's `--ignored`
//!   reading names its build outputs ([`super::outputs`]), so a measure starts one `du` and no
//!   git. The first reading it is handed is the launch pass, after the open sweep.
//! - **When** is its [`Queue`]'s, on the injected clock: a folder marked ([`Worker::dirtied`],
//!   for a [`Cause`]) is measured once it has been quiet 30 s, at the pace of
//!   [`crate::sweep::Limits`].
//! - **Through the sweeper's limiter** ([`Worker::limiter`]): each `du` takes one of its 8
//!   places, so readers and `du` together never pass 8 (R-072).
//! - **Paused while every window is hidden** ([`Shown`], R-254): it measures nothing until one
//!   is shown, and keeps the marks it is told meanwhile. Free space read after a trash deletion
//!   ([`Worker::deleted`]) is read whatever the windows.
//! - **Free space, per filesystem** (D3, R-255, R-257, design §5.4): each filesystem holding a
//!   folder the sweep read is read once ([`Disks`]) after each sweep, each trash deletion and
//!   each measure pass, and every [`Limits::free_space_every`] while a window is shown; that
//!   read pauses while every window is hidden, the others do not. Its pressure sets the
//!   queue's pace (design §5.2) and is in the model ([`Worker::disks`]).
//! - **While a task waits for disk** ([`Worker::tasks_wait`], D5, #8208) that read does not
//!   pause: the disks waited for, and no others, are read every [`Limits::free_space_every`],
//!   hidden or not (ADR 0086, amended 2026-12-29). Each good reading of one is told once
//!   ([`Built::room`]), which is what a waiting task resumes on.
//! - **Counted in the scope it is handed** (T6, D25.3): none in the app, a test's own through
//!   [`Worker::start_counted`], never the scope of the thread that builds it. Each folder's
//!   measure enters it, and each wake whose time came is a wakeup in it.
//!
//! No file here sleeps or reads the real clock (R-606): it waits through the injected
//! [`Time`].

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use super::disks::{Disks, Seen};
use super::queue::Queue;
use super::sizes::Sizes;
use super::{Measure, Mount, Volume};
use crate::diskwait::Room;
use crate::forge::budget::Time;
use crate::forklock::counting::Carried;
use crate::reposmodel::{Size, WaitingTask};
use crate::sweep::sweeper::Limiter;
use crate::sweep::{Folder, Limits, Timestamp};

/// **What marked a folder dirty** (R-252, design §5.3): the watches that exist, and purlis's
/// own events, which they do not hear for what git ignores.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    /// The folder was cut.
    Cut,
    /// A chat in it ended.
    ChatEnded,
    /// A tool call ended in it.
    ToolCallEnded,
    /// Its build outputs were cleared.
    BuildOutputCleared,
    /// It was removed.
    Removed,
    /// A watch that exists (`statecache.rs`, `branchwatch.rs`) heard it move.
    WatchMoved,
}

/// **Whether every window is hidden** (R-254, D10.6): one signal the app sets as its windows are
/// shown and hidden, read by every project's measure worker.
#[derive(Default)]
pub struct Shown {
    hidden: AtomicBool,
    /// The clocks of the workers that read it, woken when it changes.
    waking: Mutex<Vec<std::sync::Weak<dyn Time>>>,
}

impl Shown {
    /// A signal with a window shown.
    pub fn new() -> Arc<Shown> {
        Arc::new(Shown::default())
    }

    /// Whether every window is hidden now.
    pub fn every_hidden(&self) -> bool {
        self.hidden.load(Ordering::SeqCst)
    }

    /// Sets whether every window is hidden, and wakes each worker that reads it.
    pub fn set_every_hidden(&self, hidden: bool) {
        self.hidden.store(hidden, Ordering::SeqCst);
        for time in lock(&self.waking)
            .iter()
            .filter_map(std::sync::Weak::upgrade)
        {
            time.wake();
        }
    }

    /// Wakes `time` from now on, as long as anything holds it: a clock let go of is dropped.
    fn wakes(&self, time: &Arc<dyn Time>) {
        let mut waking = lock(&self.waking);
        waking.retain(|one| one.strong_count() > 0);
        waking.push(Arc::downgrade(time));
    }
}

impl std::fmt::Debug for Shown {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Shown")
            .field("hidden", &self.every_hidden())
            .finish_non_exhaustive()
    }
}

/// **What a worker is started with.**
pub struct Built {
    /// The project.
    pub plane: PathBuf,
    /// The data home its sizes file is kept under; none keeps no file.
    pub data: Option<PathBuf>,
    pub time: Arc<dyn Time>,
    pub measure: Arc<dyn Measure>,
    pub volume: Arc<dyn Volume>,
    pub shown: Arc<Shown>,
    pub limits: Limits,
    /// **Told that sizes moved** (R-540, design §7.2): at most once per
    /// [`Limits::coalesce_measuring`] on the injected clock, however many folders a pass
    /// measures. The app's `repos-model-changed` emitter (V2.5) is its caller's.
    pub changed: Option<Arc<dyn Fn() + Send + Sync>>,
    /// **Told each good reading of a disk a task waits for** (R-267), once per reading, on this
    /// thread: it only hands over. The readings are the ones taken for the tasks: as the first
    /// begins to wait, every 60 s, and as a trash deletion ends. One after a sweep is told to no
    /// one, since a task's own cut brings a sweep and would start the next before it had written
    /// anything.
    pub room: Option<Arc<dyn Fn(Room) + Send + Sync>>,
    /// **The timer as the fallback** (R-252, D5.4): on Linux the watch covers only the folders
    /// git knows, so every [`Limits::timer`] each folder is marked, measured at the pace.
    pub timer_fallback: bool,
}

/// What the thread is told, in order.
#[derive(Debug)]
enum Told {
    Swept(BTreeMap<Folder, Vec<String>>, Vec<String>),
    Dirtied(Folder),
    ViewOpen(bool),
    /// A clearing took build outputs out of this folder (#8206): its bytes and its run's time
    /// where low disk space caused it.
    Cleared(Folder, Option<(u64, jiff::Timestamp)>),
    /// Something was deleted from the trash: the disks waited for are to be read now.
    Emptied,
    /// The tasks that wait for disk now, each with where to read its disk.
    Waiting(Vec<(PathBuf, WaitingTask)>),
    /// Each filesystem is to be read now.
    ReadDisks,
    /// The filesystem holding this path was read, for a trash deletion.
    Read(PathBuf, io::Result<(u64, u64)>),
}

/// What the thread keeps, and its owner reads.
#[derive(Debug, Default)]
struct Kept {
    /// Each folder's last figures, from the sizes file and each measure since.
    sizes: Option<Sizes>,
    /// The folders measured since it started: the others' figures are a relaunch's, stale.
    fresh: BTreeSet<Folder>,
    /// Each folder's `--ignored` reading, as the sweep last read it.
    readings: BTreeMap<Folder, Vec<String>>,
    /// Steps by one with each folder measured: what the window's event reads to know sizes
    /// moved.
    generation: u64,
    /// Each filesystem holding folders, as last read (D3).
    disks: Disks,
}

struct Shared {
    stopped: AtomicBool,
    /// Steps by one each time a filesystem's pressure moved.
    pressure_moved: std::sync::atomic::AtomicU64,
    told: Mutex<Vec<Told>>,
    kept: Mutex<Kept>,
}

/// **One project's measure worker**: its thread, stopped and joined when dropped.
pub struct Worker {
    shared: Arc<Shared>,
    time: Arc<dyn Time>,
    limiter: Limiter,
    plane: PathBuf,
    volume: Arc<dyn Volume>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Worker {
    /// Starts the thread, counting in no scope.
    pub fn start(built: Built) -> io::Result<Worker> {
        Self::starting(built, Carried::default())
    }

    /// Starts the thread, counting its work in `counts` (T6, D25.3): each folder's measure and
    /// each wakeup enter it. For a test; the app hands none.
    #[cfg(any(test, feature = "test-support"))]
    pub fn start_counted(built: Built, counts: Carried) -> io::Result<Worker> {
        Self::starting(built, counts)
    }

    fn starting(built: Built, counts: Carried) -> io::Result<Worker> {
        let shared = Arc::new(Shared {
            stopped: AtomicBool::new(false),
            pressure_moved: std::sync::atomic::AtomicU64::default(),
            told: Mutex::default(),
            kept: Mutex::default(),
        });
        let limiter = Limiter::new(built.limits.readers);
        built.shown.wakes(&built.time);
        let time = Arc::clone(&built.time);
        let plane = built.plane.clone();
        let volume = Arc::clone(&built.volume);
        let thread = {
            let shared = Arc::clone(&shared);
            let limiter = limiter.clone();
            std::thread::Builder::new()
                .name("purlis-measure".into())
                .spawn(move || working(built, &shared, &limiter, &counts))?
        };
        Ok(Worker {
            shared,
            time,
            limiter,
            plane,
            volume,
            thread: Some(thread),
        })
    }

    /// The limiter its `du` takes places from: the sweeper's thread shares it (R-072).
    pub fn limiter(&self) -> &Limiter {
        &self.limiter
    }

    /// **What the sweep read**: each folder's `--ignored` reading. The first is the launch pass.
    /// `whole` names the workspaces it read every folder of: a folder of one of them it did not
    /// read is gone, and forgotten, so one cut again under its name is measured anew.
    pub fn swept(&self, ignored: &BTreeMap<Folder, Vec<String>>, whole: &[String]) {
        self.tell(Told::Swept(ignored.clone(), whole.to_vec()));
    }

    /// **Something moved in `folder`**, for `cause`: it is measured again after 30 s of quiet.
    pub fn dirtied(&self, folder: Folder, cause: Cause) {
        tracing::trace!(?folder, ?cause, "a folder to measure again");
        self.tell(Told::Dirtied(folder));
    }

    /// **`folder`'s build outputs were cleared**, `bytes` of them, by the run at `at` (#8206,
    /// R-241): it is measured again, and a clearing `because` of pressure is counted on its disk.
    pub fn cleared(
        &self,
        folder: Folder,
        because: crate::sweep::ClearedBecause,
        bytes: u64,
        at: jiff::Timestamp,
    ) {
        let pressure = because == crate::sweep::ClearedBecause::Pressure;
        self.tell(Told::Cleared(folder, pressure.then_some((bytes, at))));
    }

    /// **Reads each filesystem holding folders now**, whatever the windows (D4.2, #8207): while
    /// every one is hidden nothing is read each minute, and builds go on filling the disk.
    pub fn read_disks(&self) {
        self.tell(Told::ReadDisks);
    }

    /// Whether the Repos view is open: the pace's 10 min limit is off while it is.
    pub fn set_view_open(&self, open: bool) {
        self.tell(Told::ViewOpen(open));
    }

    /// **A trash deletion ended**: free space on the filesystem holding `at` (a path that is
    /// still there, such as the trash folder, never the deleted one), read now whatever the
    /// windows (R-254, R-257), and kept as that disk's reading where it holds folders. A
    /// clearing's own words read the answer.
    pub fn deleted(&self, at: &Path) -> io::Result<(u64, u64)> {
        let answer = self.volume.free(at);
        let kept = match &answer {
            Ok(figures) => Ok(*figures),
            Err(why) => Err(io::Error::new(why.kind(), why.to_string())),
        };
        self.tell(Told::Read(at.to_path_buf(), kept));
        answer
    }

    /// **The tasks that wait for disk now** (D5, #8208), each with where to read its disk
    /// ([`crate::diskwait::reads_at`]), oldest first. The first to wait has its disk read at once.
    pub fn tasks_wait(&self, tasks: Vec<(PathBuf, WaitingTask)>) {
        self.tell(Told::Waiting(tasks));
    }

    /// **A deletion from the trash ended** (R-267): each disk a task waits for is read now, whatever
    /// the windows. Nothing is read while none waits.
    pub fn trash_emptied(&self) {
        self.tell(Told::Emptied);
    }

    /// **The disk holding `at`, read now** on the thread that asks: its device, free bytes and
    /// size. It is told to no one and starts no process.
    pub fn room(&self, at: &Path) -> io::Result<Room> {
        let device = self.volume.mount(at)?.device;
        let (free, size) = self.volume.free(at)?;
        Ok(Room { device, free, size })
    }

    /// The device of the disk holding `at`.
    pub fn device(&self, at: &Path) -> io::Result<u64> {
        Ok(self.volume.mount(at)?.device)
    }

    /// **The disks holding this project's folders**, as last read (D3, R-255): one per
    /// filesystem, and each workspace's disk notices.
    pub fn disks(&self) -> Seen {
        lock(&self.shared.kept).disks.seen()
    }

    /// **Each filesystem under pressure that holds this project's folders** (D4.2, #8207).
    pub fn pressed(&self) -> Vec<super::disks::Pressed> {
        lock(&self.shared.kept).disks.pressed()
    }

    /// The pressure last known of the filesystem on `device`; `Off` where it was never read.
    pub fn pressure_on(&self, device: u64) -> crate::reposmodel::Pressure {
        self.pressed()
            .into_iter()
            .find(|one| one.device == device)
            .map_or(crate::reposmodel::Pressure::Off, |one| one.pressure)
    }

    /// Steps by one each time the pressure of a filesystem moved, and wakes the clock. Read under
    /// no lock, so a wait on the clock may ask it.
    pub fn pressure_moves(&self) -> u64 {
        self.shared.pressure_moved.load(Ordering::SeqCst)
    }

    /// The disk it reads free space of.
    pub fn volume(&self) -> &dyn Volume {
        &*self.volume
    }

    /// The figures it keeps, each build output's among them.
    pub fn kept_sizes(&self) -> Sizes {
        lock(&self.shared.kept)
            .sizes
            .clone()
            .unwrap_or_else(Sizes::none)
    }

    /// **Each folder's size, as known**: measured since it started, or kept from before and
    /// stale until it is. A folder never measured is not in it.
    pub fn sizes(&self) -> BTreeMap<Folder, Size> {
        let kept = lock(&self.shared.kept);
        let Some(sizes) = &kept.sizes else {
            return BTreeMap::new();
        };
        sizes
            .folders()
            .map(|(folder, figures)| {
                let stale = !kept.fresh.contains(folder);
                (folder.clone(), Size::of(Some(figures), stale))
            })
            .collect()
    }

    /// Steps by one with each folder measured.
    pub fn generation(&self) -> u64 {
        lock(&self.shared.kept).generation
    }

    /// The project it measures.
    pub fn plane(&self) -> &Path {
        &self.plane
    }

    /// Tells the thread to stop, and does not wait for it: dropping it waits.
    pub fn stop(&self) {
        self.shared.stopped.store(true, Ordering::SeqCst);
        self.time.wake();
    }

    fn tell(&self, told: Told) {
        lock(&self.shared.told).push(told);
        self.time.wake();
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.stop();
        if let Some(thread) = self.thread.take()
            && thread.thread().id() != std::thread::current().id()
        {
            let _ = thread.join();
        }
    }
}

impl std::fmt::Debug for Worker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Worker")
            .field("plane", &self.plane)
            .finish_non_exhaustive()
    }
}

fn lock<T>(held: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    held.lock().unwrap_or_else(PoisonError::into_inner)
}

/// **The thread**: loads the kept sizes, then measures what its queue makes due, waiting for
/// the next due, a word from its owner or a window shown, until stopped.
fn working(built: Built, shared: &Shared, limiter: &Limiter, counts: &Carried) {
    let stopped = || shared.stopped.load(Ordering::SeqCst);
    let time = &*built.time;
    // Read here, never on the thread that started it: a restart shows sizes before any `du`.
    let mut sizes = built
        .data
        .as_deref()
        .map(|data| Sizes::load(data, &built.plane));
    if let Some(sizes) = &mut sizes {
        sizes.keep_existing(&built.plane);
    }
    {
        let mut kept = lock(&shared.kept);
        kept.sizes = Some(sizes.unwrap_or_else(Sizes::none));
        kept.disks = Disks::new(built.limits.clone());
    }
    let mut queue = Queue::new(built.limits.clone());
    // When free space is next read while a window is shown; none before the first reading.
    let mut free_due: Option<Timestamp> = None;
    // Whether a task waits for a disk, and when the disks waited for are next read, hidden or not
    // (#8208): none while no task waits.
    let mut tasks_wait = false;
    let mut waited_due: Option<Timestamp> = None;
    // A measure pass ran since free space was last read: it is read once the pass ends.
    let mut measured_unread = false;
    let mut launched = false;
    let mut telling = Telling::default();
    // Linux's fallback (D5.4): every folder marked once per timer period.
    let mut timer = built
        .timer_fallback
        .then(|| Timestamp::read(time).after(built.limits.timer));
    while !stopped() {
        let now = Timestamp::read(time);
        telling.when_due(now, &built, shared);
        if let Some(at) = timer
            && at <= now
        {
            for folder in lock(&shared.kept).readings.keys() {
                queue.dirtied(folder.clone(), now);
            }
            timer = Some(now.after(built.limits.timer));
        }
        for told in std::mem::take(&mut *lock(&shared.told)) {
            match told {
                Told::Swept(readings, whole) => {
                    let mut kept = lock(&shared.kept);
                    let gone: Vec<Folder> = kept
                        .readings
                        .keys()
                        .filter(|folder| {
                            whole.contains(&folder.ws) && !readings.contains_key(*folder)
                        })
                        .cloned()
                        .collect();
                    for folder in &gone {
                        forget(&mut kept, &mut queue, folder);
                        telling.sizes_moved();
                    }
                    if launched {
                        // A folder read for the first time since (a cut, say) is measured at
                        // the pace; the others keep their figures until something marks them.
                        for folder in readings.keys() {
                            if !kept.readings.contains_key(folder) {
                                queue.dirtied(folder.clone(), now);
                            }
                        }
                    } else {
                        // The launch pass, after the open sweep: every folder it read.
                        queue.launched(readings.keys().cloned(), now);
                        launched = true;
                    }
                    let unplaced = kept.disks.unplaced(readings.keys());
                    kept.readings.extend(readings);
                    drop(kept);
                    // Each new folder's filesystem is named outside the lock: a reader of the
                    // sizes never waits on the disk.
                    let placed = place(&built, &unplaced);
                    lock(&shared.kept).disks.place(placed);
                    // After each sweep, hidden or not (R-257).
                    free_due = reread(&built, shared, &mut queue, &mut telling, now);
                }
                Told::ReadDisks => {
                    free_due = reread(&built, shared, &mut queue, &mut telling, now);
                }
                Told::Dirtied(folder) => queue.dirtied(folder, now),
                Told::Cleared(folder, under_pressure) => {
                    if let Some((bytes, at)) = under_pressure
                        && lock(&shared.kept).disks.cleared(&folder, bytes, at)
                    {
                        telling.owed = true;
                    }
                    queue.dirtied(folder, now);
                }
                Told::ViewOpen(open) => queue.set_view_open(open),
                Told::Emptied => {
                    if tasks_wait {
                        read_disks(&built, shared, &mut queue, &mut telling, Which::WaitedFor);
                    }
                }
                Told::Waiting(tasks) => {
                    // Named outside the lock, as a folder's filesystem is.
                    let waiting = on_their_disks(&built, tasks);
                    let mut kept = lock(&shared.kept);
                    let waited = !kept.disks.waited_for().is_empty();
                    if kept.disks.wait(waiting) {
                        telling.owed = true;
                    }
                    tasks_wait = !kept.disks.waited_for().is_empty();
                    drop(kept);
                    if tasks_wait && !waited {
                        // The first to wait: its disk is read at once, then every minute.
                        read_disks(&built, shared, &mut queue, &mut telling, Which::WaitedFor);
                        waited_due = Some(now.after(built.limits.free_space_every));
                    }
                    waited_due = waited_due.filter(|_| tasks_wait);
                }
                Told::Read(at, answer) => {
                    // Kept where it is a disk that holds folders; the 60 s read keeps its time.
                    if let Ok(mount) = built.volume.mount(&at) {
                        let read_at = wall(time);
                        let mut kept = lock(&shared.kept);
                        let read = good(mount.device, &answer);
                        let was = kept.disks.pressed();
                        if kept.disks.heard(mount.device, answer, read_at) {
                            telling.owed = true;
                        }
                        queue.set_pressure(kept.disks.under_pressure());
                        let moved = kept.disks.pressed() != was;
                        drop(kept);
                        pressure_moved(moved, shared, time);
                        tell_room(&built, shared, read);
                    }
                }
            }
        }
        let told = || !lock(&shared.told).is_empty();
        // Every 60 s while a task waits, hidden or not, and only the disks waited for (R-267).
        // A timer of its own: a task's cut brings a sweep, and the reading after that starts none.
        if waited_due.is_some_and(|due| due <= now) {
            read_disks(&built, shared, &mut queue, &mut telling, Which::WaitedFor);
            waited_due = Some(now.after(built.limits.free_space_every));
        }
        if built.shown.every_hidden() {
            if std::mem::take(&mut measured_unread) {
                // A pass that ended as every window hid is read now, not once one is shown.
                free_due = reread(&built, shared, &mut queue, &mut telling, now);
            }
            // Paused (R-254): marks are kept, nothing is measured, until a window is shown. Only a
            // task waiting for disk wakes it meanwhile.
            let woken = || stopped() || told() || !built.shown.every_hidden();
            let came = match waited_due {
                Some(due) => due.wait_on_or(time, &woken),
                None => time.wait_until_or(u64::MAX, &woken),
            };
            if came && !stopped() {
                counts.enter(crate::forklock::counting::note_a_wakeup);
            }
            continue;
        }
        // Every 60 s while a window is shown (R-257); past due on being shown again, at once.
        if free_due.is_some_and(|due| due <= now) {
            free_due = reread(&built, shared, &mut queue, &mut telling, now);
        }
        let due = queue.due(now);
        if !due.is_empty() {
            let measured = measure_each(&built, shared, limiter, counts, &due);
            let at = Timestamp::read(time);
            let wall = time.wall();
            let mut kept = lock(&shared.kept);
            for (folder, outcome) in measured {
                queue.measured(&folder, at);
                let measured = match outcome {
                    Outcome::Measured(measured) => measured,
                    Outcome::Unread => continue,
                    Outcome::Gone => {
                        forget(&mut kept, &mut queue, &folder);
                        telling.sizes_moved();
                        continue;
                    }
                };
                if let Some(sizes) = &mut kept.sizes {
                    if let Ok(path) = crate::worktree::path_for(
                        &built.plane,
                        &folder.ws,
                        &folder.repo,
                        &folder.piece,
                    ) {
                        sizes.set_outputs(&folder, measured.output_bytes(&path));
                    }
                    sizes.set(folder.clone(), measured.sizes(wall));
                }
                kept.fresh.insert(folder);
                kept.generation += 1;
                telling.sizes_moved();
            }
            drop(kept);
            measured_unread = true;
            telling.when_due(at, &built, shared);
            continue;
        }
        if measured_unread {
            // The pass ended: nothing more is due now (R-257).
            measured_unread = false;
            free_due = reread(&built, shared, &mut queue, &mut telling, now);
            continue;
        }
        let woken = || stopped() || told() || built.shown.every_hidden();
        let next = [
            queue.next_due(now),
            telling.due(&built.limits),
            timer,
            free_due,
            waited_due,
        ]
        .into_iter()
        .flatten()
        .min();
        let came = match next {
            Some(due) => due.wait_on_or(time, &woken),
            None => time.wait_until_or(u64::MAX, &woken),
        };
        if came && !stopped() {
            counts.enter(crate::forklock::counting::note_a_wakeup);
        }
    }
    // What was measured since the last tell is kept.
    if telling.unsaved {
        save(&built, shared);
    }
}

/// The moment `time`'s wall clock reads: a disk's `read_at`.
fn wall(time: &dyn Time) -> jiff::Timestamp {
    i64::try_from(time.wall())
        .ok()
        .and_then(|ms| jiff::Timestamp::from_millisecond(ms).ok())
        .unwrap_or(jiff::Timestamp::UNIX_EPOCH)
}

/// **Names the filesystem of each of `folders`**, by [`Volume::mount`]: those it can name.
fn place(built: &Built, folders: &[Folder]) -> Vec<(Folder, Mount)> {
    folders
        .iter()
        .filter_map(|folder| {
            let path =
                crate::worktree::path_for(&built.plane, &folder.ws, &folder.repo, &folder.piece)
                    .ok()?;
            match built.volume.mount(&path) {
                Ok(mount) => Some((folder.clone(), mount)),
                Err(why) => {
                    tracing::debug!(%why, ?folder, "the disk holding a folder is not known yet");
                    None
                }
            }
        })
        .collect()
}

/// [`read_disks`] at `now`: when free space is next read every minute, `None` while no disk
/// holds a folder.
fn reread(
    built: &Built,
    shared: &Shared,
    queue: &mut Queue,
    telling: &mut Telling,
    now: Timestamp,
) -> Option<Timestamp> {
    read_disks(built, shared, queue, telling, Which::Every)
        .then(|| now.after(built.limits.free_space_every))
}

/// Which filesystems a reading reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Which {
    /// Each one that holds folders, or that a task waits for.
    Every,
    /// Only the ones a task waits for.
    WaitedFor,
}

/// Each of `tasks` on the filesystem its folder would be cut is on. One whose disk cannot be named is
/// left out: it waits on, and Start anyway starts it.
fn on_their_disks(built: &Built, tasks: Vec<(PathBuf, WaitingTask)>) -> Vec<(Mount, WaitingTask)> {
    tasks
        .into_iter()
        .filter_map(|(at, task)| match built.volume.mount(&at) {
            Ok(mount) => Some((mount, task)),
            Err(why) => {
                tracing::warn!(%why, task = task.number, "the disk a task waits for is not known");
                None
            }
        })
        .collect()
}

/// The reading `answer` is of the filesystem on `device`; none where it failed, or answered a size
/// of 0, which is no figure.
fn good(device: u64, answer: &io::Result<(u64, u64)>) -> Option<Room> {
    match answer {
        Ok((free, size)) if *size > 0 => Some(Room {
            device,
            free: *free,
            size: *size,
        }),
        _ => None,
    }
}

/// **Tells the owner each of `read` that a task waits for**, under no lock: one may resume on it.
fn tell_room(built: &Built, shared: &Shared, read: impl IntoIterator<Item = Room>) {
    let Some(room) = &built.room else {
        return;
    };
    for one in read {
        if lock(&shared.kept).disks.is_waited_for(one.device) {
            room(one);
        }
    }
}

/// **Reads free space on `which` filesystems**, once each, outside the lock, and
/// keeps the answers: the queue's pace follows the pressure, and the owner is told where the
/// model moved. Whether there was any to read: with none, nothing is read every minute.
fn read_disks(
    built: &Built,
    shared: &Shared,
    queue: &mut Queue,
    telling: &mut Telling,
    which: Which,
) -> bool {
    let mounts = {
        let kept = lock(&shared.kept);
        match which {
            Which::Every => kept.disks.mounts(),
            Which::WaitedFor => kept.disks.waited_for(),
        }
    };
    let any = !mounts.is_empty();
    let answers: Vec<_> = mounts
        .into_iter()
        .map(|(device, name)| (device, built.volume.free(&name)))
        .collect();
    let at = wall(&*built.time);
    let mut read = Vec::new();
    let mut kept = lock(&shared.kept);
    let was = kept.disks.pressed();
    for (device, answer) in answers {
        read.extend(good(device, &answer));
        if kept.disks.heard(device, answer, at) {
            telling.owed = true;
        }
    }
    queue.set_pressure(kept.disks.under_pressure());
    let moved = kept.disks.pressed() != was;
    drop(kept);
    pressure_moved(moved, shared, &*built.time);
    if which == Which::WaitedFor {
        tell_room(built, shared, read);
    }
    any
}

/// Where a filesystem's pressure `moved`, wakes who waits on the clock for it: the sweeper, which
/// clears build outputs while a disk is low (D4.2, #8207).
fn pressure_moved(moved: bool, shared: &Shared, time: &dyn Time) {
    if moved {
        shared.pressure_moved.fetch_add(1, Ordering::SeqCst);
        time.wake();
    }
}

/// **When the owner was last told sizes moved**, and whether it is owed a tell (R-540): told at
/// once, then at most once per [`Limits::coalesce_measuring`].
#[derive(Debug, Default)]
struct Telling {
    last: Option<Timestamp>,
    owed: bool,
    /// Sizes moved since the sizes file was last kept: a disk's reading alone writes no file.
    unsaved: bool,
}

impl Telling {
    /// Sizes moved: the owner is owed a tell, and the file a save.
    fn sizes_moved(&mut self) {
        self.owed = true;
        self.unsaved = true;
    }

    /// When the owed tell is due; `None` where none is owed.
    fn due(&self, limits: &Limits) -> Option<Timestamp> {
        if !self.owed {
            return None;
        }
        Some(self.last.map_or(Timestamp::ZERO, |last| {
            last.after(limits.coalesce_measuring)
        }))
    }

    /// Tells the owner, and keeps the sizes file, where a tell is owed and due at `now`.
    fn when_due(&mut self, now: Timestamp, built: &Built, shared: &Shared) {
        if self.due(&built.limits).is_none_or(|due| due > now) {
            return;
        }
        self.owed = false;
        self.last = Some(now);
        if std::mem::take(&mut self.unsaved) {
            save(built, shared);
        }
        if let Some(changed) = &built.changed {
            changed();
        }
    }
}

/// Writes the sizes file, where the worker keeps one.
fn save(built: &Built, shared: &Shared) {
    if built.data.is_none() {
        return;
    }
    // Copied under the lock and written outside it: a reader of the sizes never waits on the disk.
    let sizes = lock(&shared.kept).sizes.clone();
    if let Some(sizes) = sizes
        && let Err(why) = sizes.save()
    {
        tracing::warn!(%why, "the folder sizes were not kept: the next start measures again");
    }
}

/// **Measures each of `due`**, at most the queue's width at once, each `du` holding one place of
/// `limiter` and entering `counts`: how each went.
fn measure_each(
    built: &Built,
    shared: &Shared,
    limiter: &Limiter,
    counts: &Carried,
    due: &[Folder],
) -> Vec<(Folder, Outcome)> {
    let readings = lock(&shared.kept).readings.clone();
    std::thread::scope(|scope| {
        let each: Vec<_> = due
            .iter()
            .map(|folder| {
                let ignored = readings.get(folder);
                scope.spawn(move || {
                    let outcome = match ignored
                        .and_then(|ignored| super::outputs(&built.plane, folder, ignored))
                    {
                        None => Outcome::Unread,
                        // A folder gone since it was read is not measured: it is forgotten.
                        Some((path, _)) if path.symlink_metadata().is_err() => Outcome::Gone,
                        Some((path, outputs)) => Outcome::Measured(counts.enter(|| {
                            let _place = limiter.take();
                            super::folder(&*built.measure, &path, &outputs)
                        })),
                    };
                    (folder.clone(), outcome)
                })
            })
            .collect();
        each.into_iter()
            .map(|one| {
                one.join()
                    .unwrap_or_else(|why| std::panic::resume_unwind(why))
            })
            .collect()
    })
}

/// **How one folder's measure went.**
enum Outcome {
    Measured(super::Measured),
    /// The sweep has not read it yet (no `--ignored` reading): it stays not measured until it
    /// has.
    Unread,
    /// It is no longer there.
    Gone,
}

/// Forgets `folder` everywhere the worker keeps it: it is gone.
fn forget(kept: &mut Kept, queue: &mut Queue, folder: &Folder) {
    queue.forget(folder);
    kept.readings.remove(folder);
    kept.fresh.remove(folder);
    kept.disks.forget(folder);
    if let Some(sizes) = &mut kept.sizes {
        sizes.forget(folder);
    }
}
