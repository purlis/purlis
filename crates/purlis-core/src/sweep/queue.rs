// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The queue of removed entries, and the deleting children it starts** (A4.1, #8159, design
//! §3.5 *Deletion* 2 and 6, ruling D28.34). The core lets go of a mark's lock once `removed` is
//! written and hands the mark's id here ([`Later`]); a [`Queue::pass`] starts the deleting child
//! ([`super::child`]) on each, which takes the lock itself.
//!
//! - **By id alone, from purlis's own binary.** The child is `current_exe` with
//!   [`super::child::SUBCOMMAND`] and the mark's id, never a path; its environment is cleared and
//!   given only [`child_env`] (R-142, R-618).
//! - **At background priority** (R-146): started through D1's `Background` seam, which wraps it
//!   in the platform's background class. Best effort: where the wrapper cannot be started, or
//!   exits 70, the child runs plain and [`Queue::ran_plain`] says so, for A4.2's doctor row.
//! - **One at a time, two at the floor**: [`super::Limits::deleters`] children run at once, or
//!   [`super::Limits::deleters_at_floor`] where the entry's disk has less free than its
//!   [`super::DiskLimits::floor`]. At the floor a throttled child is stopped and an unthrottled
//!   one started on what is left: the same call, which finishes the entry by the remainder rule.
//! - **A lock another holds is tried again later, never at once**: the mark waits
//!   [`super::Limits::deleter_lock_retry`], doubled each time up to
//!   [`super::Limits::deleter_lock_retry_most`], and a pass never starts a mark twice for a
//!   lock it could not take. A child that answers [`super::child::LATER`] waits for the next
//!   pass.
//!
//! Every wait is on T1's clock. Nothing here decides what is deleted: the child does, under the
//! lock, from the mark's record.

use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;

use crate::background::{Background, Platform};
use crate::forge::budget::Time;

use super::Limits;
use super::child;

pub use super::Later;

/// The `PATH` the child is given on macOS and Linux: the system's alone, so the priority
/// wrappers resolve only from there (R-618).
pub const CHILD_PATH: &str = "/usr/bin:/bin:/usr/sbin:/sbin";

/// **The child's whole environment** (R-142, R-618): `PATH` the system's and `LC_ALL=C`, so the
/// system's error text is stable; on Windows also `SystemRoot` and `SystemDrive`, copied from
/// `parent`, with `PATH` set to `SystemRoot`'s `System32` and `SystemRoot` itself. Nothing else:
/// no `HOME`, no `GIT_*`, no `DYLD_*` or `LD_*`, no `PURLIS_*`, no `RUST_*`.
pub fn child_env(
    platform: Platform,
    parent: &dyn Fn(&str) -> Option<OsString>,
) -> Vec<(OsString, OsString)> {
    let mut env = vec![(OsString::from("LC_ALL"), OsString::from("C"))];
    match platform {
        Platform::MacOs | Platform::Linux => {
            env.push((OsString::from("PATH"), OsString::from(CHILD_PATH)));
        }
        Platform::Windows => {
            let root = parent("SystemRoot");
            if let Some(root) = &root {
                let mut path = root.clone();
                path.push("\\System32;");
                path.push(root);
                env.push((OsString::from("PATH"), path));
                env.push((OsString::from("SystemRoot"), root.clone()));
            }
            if let Some(drive) = parent("SystemDrive") {
                env.push((OsString::from("SystemDrive"), drive));
            }
        }
    }
    env
}

/// **A child started**, as the queue watches it.
pub trait Running: Send {
    /// Its exit, where it has ended: `Some(None)` for one a signal ended. `None` while it runs.
    fn exited(&mut self) -> io::Result<Option<Option<i32>>>;
    /// Stops it and waits for it to end, so its lock is let go of.
    fn stop(&mut self) -> io::Result<()>;
    /// Once it has ended, what it said on its standard error, as much as its start kept,
    /// waiting for it on `time` no longer than `wait`.
    fn said(&mut self, time: &dyn Time, wait: std::time::Duration) -> Option<String> {
        let _ = (time, wait);
        None
    }
}

/// **What starts a child** (the spawn seam): the real one through
/// [`crate::forklock::spawn`]; a test's records each command and answers as scripted. Of what
/// the child says on its standard error, no more than `said_most` bytes are kept.
pub trait Spawner: Sync {
    fn start(&self, command: Command, said_most: usize) -> io::Result<Box<dyn Running>>;
}

/// The real start: nothing on its input or output; its error text, the child's one line of why,
/// read while it runs, so a child that says more than a pipe holds never waits on the queue,
/// and kept for the log up to [`Limits::deleter_said_bytes`], the rest read and let go.
#[derive(Debug, Default, Clone, Copy)]
pub struct Spawned;

struct Process {
    child: std::process::Child,
    /// What the reader of its standard error kept, sent once the pipe closes.
    said: Option<std::sync::mpsc::Receiver<Vec<u8>>>,
}

/// Reads `stderr` until it closes, keeping its first `most` bytes and letting the rest go.
fn drain(stderr: std::process::ChildStderr, most: usize) -> Vec<u8> {
    use std::io::Read as _;
    let mut stderr = stderr;
    let mut kept = Vec::new();
    let _ = (&mut stderr)
        .take(u64::try_from(most).unwrap_or(u64::MAX))
        .read_to_end(&mut kept);
    let _ = io::copy(&mut stderr, &mut io::sink());
    kept
}

impl Running for Process {
    fn exited(&mut self) -> io::Result<Option<Option<i32>>> {
        Ok(self.child.try_wait()?.map(|status| status.code()))
    }

    fn stop(&mut self) -> io::Result<()> {
        match self.child.kill() {
            Ok(()) => {}
            Err(why) if why.kind() == io::ErrorKind::InvalidInput => {}
            Err(why) => return Err(why),
        }
        self.child.wait().map(drop)
    }

    fn said(&mut self, time: &dyn Time, wait: std::time::Duration) -> Option<String> {
        let said = self.said.take()?;
        let wait = u64::try_from(wait.as_millis()).unwrap_or(u64::MAX);
        let until = time.monotonic().saturating_add(wait);
        loop {
            match said.try_recv() {
                Ok(said) => return Some(String::from_utf8_lossy(&said).trim_end().to_owned()),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => return None,
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
            let now = time.monotonic();
            if now >= until {
                return None;
            }
            time.wait_until(now.saturating_add(1));
        }
    }
}

impl Spawner for Spawned {
    fn start(&self, mut command: Command, said_most: usize) -> io::Result<Box<dyn Running>> {
        command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        let mut child = crate::forklock::spawn(&mut command)?;
        let said = child.stderr.take().map(|stderr| {
            let (send, said) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _ = send.send(drain(stderr, said_most));
            });
            said
        });
        Ok(Box::new(Process { child, said }))
    }
}

/// **How much room the entries' disk has** (the `Volume` reading; a fake in tests).
pub trait Room: Sync {
    /// The free bytes and the disk's size, as [`crate::measure::Volume::free`] answers them.
    fn free(&self) -> io::Result<(u64, u64)>;
}

/// The room of the filesystem holding a folder, read with no process (`statfs`/`statvfs`).
#[derive(Debug, Clone)]
pub struct DiskOf(pub PathBuf);

impl Room for DiskOf {
    fn free(&self) -> io::Result<(u64, u64)> {
        crate::measure::volume::free(&self.0)
    }
}

#[cfg(any(test, feature = "test-support"))]
impl Room for super::volume::FullVolume {
    fn free(&self) -> io::Result<(u64, u64)> {
        let free = super::volume::FullVolume::free(self).unwrap_or(u64::MAX);
        Ok((free, self.size()))
    }
}

/// A mark waiting: when it may start, and how many times its lock was held.
#[derive(Debug, Clone, Copy)]
struct Waiting {
    mark: ulid::Ulid,
    not_before: u64,
    held: u32,
}

/// A child at work on a mark.
struct Child {
    mark: ulid::Ulid,
    running: Box<dyn Running>,
    lowered: bool,
    /// When it was started, on T1's monotonic clock.
    started: u64,
}

/// **What one pass came to.**
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Passed {
    /// The marks whose child ended its work.
    pub done: Vec<ulid::Ulid>,
    /// The marks waiting for a later pass.
    pub later: Vec<ulid::Ulid>,
    /// How many children were started, and how many of them plain.
    pub started: usize,
    pub plain: usize,
    /// How many throttled children were stopped at the floor.
    pub swapped: usize,
    /// How many children ran past [`Limits::deleter_runs_at_most`] and were stopped.
    pub overran: usize,
    /// What each ended child said on its standard error, bounded.
    pub said: Vec<(ulid::Ulid, String)>,
    /// The marks whose child refused them, or could not read their record
    /// ([`child::REFUSED`], [`child::UNREADABLE`]): the next app's child would refuse them the
    /// same way, so they are left to `purlis doctor` (#9065's item 3).
    pub refused: Vec<ulid::Ulid>,
}

/// **The queue** (see the module).
pub struct Queue<'a> {
    exe: PathBuf,
    background: Background<'a>,
    platform: Platform,
    env: Vec<(OsString, OsString)>,
    spawner: &'a dyn Spawner,
    room: &'a dyn Room,
    time: &'a dyn Time,
    limits: &'a Limits,
    waiting: Mutex<Vec<Waiting>>,
    plain: Mutex<Option<String>>,
    /// The project's app state its priority fact is recorded in, for `purlis doctor`.
    recording: Option<PathBuf>,
}

impl<'a> Queue<'a> {
    /// A queue that starts `exe` (purlis's own binary, `current_exe`) on `platform`, through
    /// `spawner`, its children's environment built from `parent` ([`child_env`]), the floor read
    /// from `room`, every wait on `time`.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        exe: &Path,
        platform: Platform,
        parent: &dyn Fn(&str) -> Option<OsString>,
        spawner: &'a dyn Spawner,
        room: &'a dyn Room,
        time: &'a dyn Time,
        limits: &'a Limits,
    ) -> Self {
        Self {
            exe: exe.to_path_buf(),
            background: Background::new(platform, &crate::background::Started),
            platform,
            env: child_env(platform, parent),
            spawner,
            room,
            time,
            limits,
            waiting: Mutex::new(Vec::new()),
            plain: Mutex::new(None),
            recording: None,
        }
    }

    /// **This machine's queue**: purlis's own binary (the CLI or the app, each of which answers
    /// [`child::SUBCOMMAND`]), this platform, the real start. `None` where the run's data home
    /// `data` is not the one the child finds itself ([`child::os_data_home`]), as where
    /// `$PURLIS_DATA_HOME` or `$XDG_DATA_HOME` moved it: the child is given no path, so such a
    /// run deletes in-process, under its own lock.
    pub fn here(
        data: &Path,
        room: &'a dyn Room,
        time: &'a dyn Time,
        limits: &'a Limits,
    ) -> io::Result<Option<Queue<'a>>> {
        if child::os_data_home().as_deref() != Some(data) {
            return Ok(None);
        }
        let exe = std::env::current_exe()?;
        Ok(Some(Self::new(
            &exe,
            Platform::this(),
            &|name| std::env::var_os(name),
            &Spawned,
            room,
            time,
            limits,
        )))
    }

    /// **The command that starts the child on `mark`**: in the background class where
    /// `lowered`, plain otherwise; its environment cleared and given only [`child_env`].
    pub fn command(&self, mark: ulid::Ulid, lowered: bool) -> Command {
        let args = [
            OsString::from(child::SUBCOMMAND),
            OsString::from(mark.to_string()),
        ];
        let mut command = if lowered {
            self.background.command(self.exe.as_os_str(), &args)
        } else {
            let mut plain = Command::new(&self.exe);
            plain.args(&args);
            plain
        };
        command
            .env_clear()
            .envs(self.env.iter().map(|(k, v)| (k, v)));
        command
    }

    /// **This queue, recording in the project's app state `state`** (R-501, R-146): why its
    /// children run plain, where the background class was refused, in
    /// [`super::small::Small::DeletingPriority`], which `purlis doctor` reads; cleared once a
    /// child runs in that class again. Best effort: a record not written is logged.
    #[must_use]
    pub fn recording_in(mut self, state: &Path) -> Self {
        self.recording = Some(state.to_owned());
        self
    }

    /// Records `plain` as the priority fact, where this queue records and it changed.
    fn record_priority(&self, plain: Option<String>) {
        use super::small::{self, Priority, Small};
        let Some(state) = &self.recording else {
            return;
        };
        let was: Priority = small::read(state, Small::DeletingPriority);
        if was.plain == plain {
            return;
        }
        if let Err(why) = small::write(state, Small::DeletingPriority, &Priority { plain }) {
            tracing::warn!("purlis: the deleters' priority was not recorded: {why}");
        }
    }

    /// **The clock every wait of this queue is on**, and of whoever waits on its passes
    /// ([`super::here::Foreground::finish`], the app's [`super::here::Deleting`]).
    pub fn clock(&self) -> &'a dyn Time {
        self.time
    }

    /// **The limits it was given**: its retry and its waits among them.
    pub fn limits(&self) -> &'a Limits {
        self.limits
    }

    /// **Why children run plain**, where one has: the fact A4.2's doctor row says.
    pub fn ran_plain(&self) -> Option<String> {
        self.plain
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// The marks waiting.
    pub fn waiting(&self) -> Vec<ulid::Ulid> {
        self.held_waiting().iter().map(|w| w.mark).collect()
    }

    fn held_waiting(&self) -> std::sync::MutexGuard<'_, Vec<Waiting>> {
        self.waiting
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn plain_because(&self, why: String) {
        tracing::warn!("purlis: removed folders are deleted at normal priority: {why}");
        self.record_priority(Some(why.clone()));
        *self
            .plain
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(why);
    }

    /// **When the next waiting mark may start**, on the queue's clock: the soonest of their
    /// waits, a held lock's doubled one among them. `None` where nothing waits.
    pub fn due_at(&self) -> Option<u64> {
        self.held_waiting().iter().map(|w| w.not_before).min()
    }

    /// The next mark due now, taken off the queue.
    fn next_due(&self, now: u64) -> Option<Waiting> {
        let mut waiting = self.held_waiting();
        let at = waiting.iter().position(|w| w.not_before <= now)?;
        Some(waiting.remove(at))
    }

    /// Starts the child on `mark`, lowered where asked and the wrapper starts; plain where it
    /// cannot.
    fn start(&self, mark: ulid::Ulid, lowered: bool, passed: &mut Passed) -> io::Result<Child> {
        if lowered {
            match self
                .spawner
                .start(self.command(mark, true), self.limits.deleter_said_bytes)
            {
                Ok(running) => {
                    passed.started += 1;
                    return Ok(Child {
                        mark,
                        running,
                        lowered: true,
                        started: self.time.monotonic(),
                    });
                }
                Err(why) => {
                    self.plain_because(format!("this system refused the background class: {why}"))
                }
            }
        }
        let running = self
            .spawner
            .start(self.command(mark, false), self.limits.deleter_said_bytes)?;
        passed.started += 1;
        passed.plain += 1;
        Ok(Child {
            mark,
            running,
            lowered: false,
            started: self.time.monotonic(),
        })
    }

    /// **One pass** (see the module): the children started on every mark due, one at a time or
    /// two at the floor, each watched to its end. A mark whose lock another held, or whose
    /// child asks for a later run, waits for a later pass. Returns once nothing due is left
    /// and no child runs.
    pub fn pass(&self) -> Passed {
        let mut passed = Passed::default();
        let mut running: Vec<Child> = Vec::new();
        let mut back: Vec<Waiting> = Vec::new();
        let mut attempts: std::collections::HashMap<ulid::Ulid, u32> = Default::default();
        loop {
            let now = self.time.monotonic();
            let at_floor = match self.room.free() {
                Ok((free, size)) => free < self.limits.on_disk(size).floor,
                Err(why) => {
                    tracing::warn!("purlis: the deleter could not read the disk's room: {why}");
                    false
                }
            };
            if at_floor {
                // The throttled children stop; unthrottled ones go on with what is left.
                let mut kept = Vec::with_capacity(running.len());
                for mut child in running.drain(..) {
                    if !child.lowered {
                        kept.push(child);
                        continue;
                    }
                    if let Err(why) = child.running.stop() {
                        tracing::warn!("purlis: a throttled deleter was not stopped: {why}");
                        kept.push(child);
                        continue;
                    }
                    passed.swapped += 1;
                    match self.start(child.mark, false, &mut passed) {
                        Ok(plain) => kept.push(plain),
                        Err(why) => {
                            // Its mark keeps its place: it waits for a later pass.
                            tracing::warn!("purlis: an unthrottled deleter did not start: {why}");
                            let held = attempts.get(&child.mark).copied().unwrap_or(0);
                            back.push(self.after(child.mark, held));
                        }
                    }
                }
                running = kept;
            }
            let width = if at_floor {
                self.limits.deleters_at_floor
            } else {
                self.limits.deleters
            };
            while running.len() < width {
                let Some(due) = self.next_due(now) else {
                    break;
                };
                match self.start(due.mark, !at_floor, &mut passed) {
                    Ok(child) => {
                        attempts.insert(due.mark, due.held);
                        running.push(child);
                    }
                    Err(why) => {
                        tracing::warn!("purlis: a deleter did not start: {why}");
                        back.push(self.after(due.mark, due.held));
                    }
                }
            }
            if running.is_empty() {
                break;
            }
            let mut moved = false;
            let mut still = Vec::with_capacity(running.len());
            for mut child in running.drain(..) {
                let exited = match child.running.exited() {
                    Ok(None) => {
                        let ran = now.saturating_sub(child.started);
                        let most = u64::try_from(self.limits.deleter_runs_at_most.as_millis())
                            .unwrap_or(u64::MAX);
                        if ran < most {
                            still.push(child);
                            continue;
                        }
                        // Past its time: stopped, and its mark waits as for a held lock.
                        tracing::warn!(mark = %child.mark, "purlis: a deleter ran too long and was stopped");
                        if let Err(why) = child.running.stop() {
                            tracing::warn!(
                                "purlis: a deleter that ran too long was not stopped: {why}"
                            );
                        }
                        passed.overran += 1;
                        moved = true;
                        let held = attempts.get(&child.mark).copied().unwrap_or(0);
                        back.push(self.after(child.mark, held));
                        continue;
                    }
                    Ok(Some(code)) => code,
                    Err(why) => {
                        tracing::warn!("purlis: a deleter could not be watched: {why}");
                        let _ = child.running.stop();
                        None
                    }
                };
                moved = true;
                if let Some(said) = child
                    .running
                    .said(self.time, self.limits.deleter_said_wait)
                    .filter(|said| !said.is_empty())
                {
                    tracing::info!(mark = %child.mark, "purlis: a deleter said: {said}");
                    passed.said.push((child.mark, said));
                }
                let held = attempts.get(&child.mark).copied().unwrap_or(0);
                match exited {
                    Some(70) if child.lowered && self.platform != Platform::Windows => {
                        self.plain_because(
                            "this system refused the background class: its wrapper exited 70"
                                .to_owned(),
                        );
                        match self.start(child.mark, false, &mut passed) {
                            Ok(plain) => still.push(plain),
                            Err(why) => {
                                tracing::warn!("purlis: a plain deleter did not start: {why}");
                                back.push(self.after(child.mark, held));
                            }
                        }
                    }
                    Some(code) if code == i32::from(child::DONE) => {
                        if child.lowered {
                            // It ran in the background class: the system no longer refuses it.
                            self.record_priority(None);
                        }
                        passed.done.push(child.mark);
                    }
                    Some(code)
                        if code == i32::from(child::REFUSED)
                            || code == i32::from(child::UNREADABLE) =>
                    {
                        // The next app's child would refuse it the same way: left to doctor.
                        tracing::warn!(mark = %child.mark, code, "purlis: a deleter refused its mark");
                        passed.refused.push(child.mark);
                    }
                    Some(code) if code == i32::from(child::LOCK_HELD) => {
                        back.push(self.after(child.mark, held));
                    }
                    Some(code) if code == i32::from(child::LATER) => {
                        back.push(self.after(child.mark, held));
                    }
                    other => {
                        // Refused, or ended by a signal: nothing more is tried on it here; the
                        // next run's recovery reads its record again.
                        tracing::warn!(mark = %child.mark, ?other, "purlis: a deleter ended without its work");
                    }
                }
            }
            running = still;
            if !moved && !running.is_empty() {
                let poll = u64::try_from(self.limits.deleter_poll.as_millis()).unwrap_or(u64::MAX);
                self.time
                    .wait_until(self.time.monotonic().saturating_add(poll));
            }
        }
        for again in &back {
            if !passed.later.contains(&again.mark) {
                passed.later.push(again.mark);
            }
        }
        // A mark handed on again while its child ran waits once.
        let mut waiting = self.held_waiting();
        for again in back {
            if !waiting.iter().any(|w| w.mark == again.mark) {
                waiting.push(again);
            }
        }
        drop(waiting);
        passed
    }

    /// `mark` waiting again, after a wait doubled at each try (`held` tries so far), up to
    /// `deleter_lock_retry_most`: whether its lock was held, its child asked for a later run, or
    /// its child did not start. A mark given back with no wait would be passed again at once, for
    /// ever.
    fn after(&self, mark: ulid::Ulid, held: u32) -> Waiting {
        let now = self.time.monotonic();
        let first = self.limits.deleter_lock_retry;
        let wait = first
            .checked_mul(1u32.checked_shl(held).unwrap_or(u32::MAX))
            .unwrap_or(self.limits.deleter_lock_retry_most)
            .min(self.limits.deleter_lock_retry_most);
        Waiting {
            mark,
            not_before: now.saturating_add(u64::try_from(wait.as_millis()).unwrap_or(u64::MAX)),
            held: held.saturating_add(1),
        }
    }
}

impl Later for Queue<'_> {
    fn later(&self, mark: ulid::Ulid) {
        let mut waiting = self.held_waiting();
        if !waiting.iter().any(|w| w.mark == mark) {
            waiting.push(Waiting {
                mark,
                not_before: 0,
                held: 0,
            });
        }
    }
}

/// The program a command starts, and its arguments, as a test reads a spawn spy's record.
pub fn words(command: &Command) -> Vec<OsString> {
    std::iter::once(command.get_program())
        .chain(command.get_args())
        .map(OsStr::to_os_string)
        .collect()
}
