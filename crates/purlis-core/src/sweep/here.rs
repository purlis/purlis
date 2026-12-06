// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **This machine's trash path** (A4.2, #8160, R-622, D24.7, design §3.5): what production removes
//! through once A4.2 switches it on, and the queue it hands removed entries to.
//!
//! - **Only where removals go through the trash** ([`removes_through_the_trash`]): false on
//!   Windows until G1's tests gate (R-622), and there every caller keeps `remove_as`.
//! - **Its places are the project's own**: the data home's app state for the plane
//!   ([`crate::appstate::dir`]) and the project's state folder, as the deleting child finds them
//!   from the mark alone ([`super::child::find`]). A plane with no data home has no trash path.
//! - **The deleter is [`HeldWalk`]**, sealed (A4.1): nothing else deletes outside tests. On Linux
//!   it also asks the mount table what is mounted in an entry.
//! - **The queue is the caller's** ([`Deleting`] for the app, [`super::queue::Queue::here`] for
//!   a terminal): where there is none, as where the data home was moved and the child could not
//!   find the mark (B-6), a removed entry is deleted in this process, under the core's lock.

use std::path::Path;
#[cfg(unix)]
use std::path::PathBuf;
#[cfg(unix)]
use std::sync::mpsc;

use crate::background::Platform;
#[cfg(unix)]
use crate::forge::budget::SystemClock;

#[cfg(unix)]
use super::deleter::HeldWalk;
#[cfg(unix)]
use super::queue::{DiskOf, Queue};
use super::{Later, TrashPath};
#[cfg(unix)]
use super::{Limits, trash};

/// **Whether a removal goes through the trash on `platform`** (R-622, D24.5): true on macOS and
/// Linux; false on Windows until G1's tests run in T5.2's gate, and while it is false the
/// person's Remove, a prune and Discard keep `remove_as`. `Mode::Auto` does not read it
/// (D25.1): phase 3's B3.1 reads `auto_allowed_on_this_os()`.
pub fn removes_through_the_trash_on(platform: Platform) -> bool {
    match platform {
        Platform::MacOs | Platform::Linux => true,
        Platform::Windows => false,
    }
}

/// [`removes_through_the_trash_on`] this machine.
pub fn removes_through_the_trash() -> bool {
    removes_through_the_trash_on(Platform::this())
}

/// **`then`, given this machine's trash path for the project at `plane`**, its removed entries
/// handed to `queue` (none: deleted in this process). `None` where removals do not go through
/// the trash here, or the project has no data home or its app state cannot be made.
pub fn with_trash<T>(
    plane: &Path,
    queue: Option<&dyn Later>,
    then: impl FnOnce(Option<&TrashPath<'_>>) -> T,
) -> T {
    // Made where it is not yet: the run's records are made in the same place just after.
    let Some(state) = removes_through_the_trash()
        .then(|| crate::appstate::made(plane).ok())
        .flatten()
    else {
        return then(None);
    };
    #[cfg(unix)]
    let clock = SystemClock::new();
    #[cfg(not(unix))]
    let clock = crate::forge::budget::SystemClock::new();
    through(plane, &state, queue, &clock, then)
}

/// [`with_trash`], its app state `state`, the one the caller's records are kept in, and its
/// clock `time`, the caller's.
pub fn with_trash_at<T>(
    plane: &Path,
    state: &Path,
    queue: Option<&dyn Later>,
    time: &dyn crate::forge::budget::Time,
    then: impl FnOnce(Option<&TrashPath<'_>>) -> T,
) -> T {
    if !removes_through_the_trash() {
        return then(None);
    }
    through(plane, state, queue, time, then)
}

#[cfg(unix)]
fn through<T>(
    plane: &Path,
    state: &Path,
    queue: Option<&dyn Later>,
    clock: &dyn crate::forge::budget::Time,
    then: impl FnOnce(Option<&TrashPath<'_>>) -> T,
) -> T {
    let project_state = crate::names::state(plane);
    #[cfg(target_os = "linux")]
    let mounts = super::mounts::MountInfo::of_this_process();
    let deleter = HeldWalk::new();
    #[cfg(target_os = "linux")]
    let deleter = deleter.with_mounts(&mounts);
    let path = TrashPath {
        places: trash::Places {
            plane,
            state,
            project_state: &project_state,
        },
        rename: &trash::OnDisk,
        deleter: &deleter,
        time: clock,
        queue,
    };
    then(Some(&path))
}

#[cfg(not(unix))]
fn through<T>(
    _: &Path,
    _: &Path,
    _: Option<&dyn Later>,
    _: &dyn crate::forge::budget::Time,
    then: impl FnOnce(Option<&TrashPath<'_>>) -> T,
) -> T {
    then(None)
}

#[cfg(unix)]
/// **The app's queue of removed entries** (D28.34, design §3.5 *Deletion* 2): a thread of its
/// own that owns a [`Queue::here`] and runs a pass whenever a mark is handed to it, and again
/// while marks wait for a lock another holds. Handing a mark on never waits. The thread ends
/// when the last handle goes; a child it started goes on and finishes its mark (R-151).
pub struct Deleting {
    to: mpsc::Sender<ulid::Ulid>,
}

#[cfg(unix)]
impl Deleting {
    /// **The app's queue for the plane whose data home is `data`**, its floor read from the disk
    /// holding `state`. `None` where the data home is not the one the deleting child finds
    /// itself (moved by `$PURLIS_DATA_HOME` or `$XDG_DATA_HOME`): such a run deletes in-process.
    ///
    /// `reaped` is told after each pass in which a child ended (R-628): its own lines (a
    /// `set_aside` where the entry changed after `removed`, a `deleted`) tell no one, so the app
    /// reads the marks again.
    pub fn start(data: &Path, state: &Path, reaped: Reaped) -> Option<Self> {
        if super::child::os_data_home().as_deref() != Some(data) {
            return None;
        }
        let (to, from) = mpsc::channel::<ulid::Ulid>();
        let (data, state): (PathBuf, PathBuf) = (data.to_owned(), state.to_owned());
        let started = std::thread::Builder::new()
            .name("purlis-deleting".to_owned())
            .spawn(move || deleting(&data, &state, &from, &*reaped));
        if let Err(why) = started {
            tracing::warn!(
                "purlis: the deleting queue did not start, so it deletes in-process: {why}"
            );
            return None;
        }
        Some(Self { to })
    }
}

#[cfg(unix)]
impl Later for Deleting {
    fn later(&self, mark: ulid::Ulid) {
        if self.to.send(mark).is_err() {
            tracing::warn!("purlis: mark {mark} waits for the next recovery: the queue has ended");
        }
    }
}

/// The queue's thread: a pass for each hand-over, and again after a lock's wait while marks
/// wait. Every wait is on the real clock: this is production's.
#[cfg(unix)]
fn deleting(
    data: &Path,
    state: &Path,
    from: &mpsc::Receiver<ulid::Ulid>,
    reaped: &(dyn Fn() + Send + Sync),
) {
    let clock = SystemClock::new();
    let limits = Limits::default();
    let room = DiskOf(state.to_owned());
    let queue = match Queue::here(data, &room, &clock, &limits) {
        Ok(Some(queue)) => queue.recording_in(state),
        Ok(None) => return,
        Err(why) => {
            tracing::warn!("purlis: the deleting queue did not start: {why}");
            return;
        }
    };
    drain(&queue, from, reaped);
}

/// What the app's queue tells after a pass in which a child ended (`Deleting::start`, on unix).
pub type Reaped = std::sync::Arc<dyn Fn() + Send + Sync>;

/// **The app's queue thread's loop** over `queue`: a pass for each hand-over, and again after a
/// lock's wait, on the queue's own clock, while marks wait; it ends when the last handle goes
/// and nothing waits.
#[cfg(unix)]
pub fn drain(
    queue: &Queue<'_>,
    from: &mpsc::Receiver<ulid::Ulid>,
    reaped: &(dyn Fn() + Send + Sync),
) {
    let clock = queue.clock();
    let retry = u64::try_from(queue.limits().deleter_lock_retry.as_millis()).unwrap_or(u64::MAX);
    loop {
        if queue.waiting().is_empty() {
            // Nothing waits: until a mark is handed on, or the last handle goes.
            match from.recv() {
                Ok(mark) => queue.later(mark),
                Err(_) => return,
            }
        } else {
            // Marks wait to be tried again: the next pass when the soonest is due.
            let next = queue
                .due_at()
                .unwrap_or_else(|| clock.monotonic().saturating_add(retry));
            clock.wait_until(next);
        }
        loop {
            match from.try_recv() {
                Ok(mark) => queue.later(mark),
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) if queue.waiting().is_empty() => return,
                Err(mpsc::TryRecvError::Disconnected) => break,
            }
        }
        // What each child said is logged by the pass.
        let passed = queue.pass();
        if !passed.done.is_empty() || !passed.refused.is_empty() || passed.overran > 0 {
            reaped();
        }
    }
}

/// **A terminal's queue, waited on in the foreground** (R-157, design §3.6): the person's prune
/// deletes its own trash entries before it exits, through the deleting child as the app would,
/// unless `--no-wait` hands them to the next app's recovery. Empty off unix, where the data home
/// was moved (the child could not find the mark, B-6), and where `may_start` is false: a chat's
/// own command never starts a child.
pub struct Foreground<'a> {
    #[cfg(unix)]
    queue: Option<Queue<'a>>,
    /// The marks its passes deleted, and those whose child refused them, in order.
    #[cfg(unix)]
    ended: std::sync::Mutex<Ended>,
    #[cfg(not(unix))]
    _none: std::marker::PhantomData<&'a ()>,
}

impl<'a> Foreground<'a> {
    /// **A foreground over `queue`**: the one [`with_foreground`] gives where the child may be
    /// started, or a test's over a scripted child and T1's clock.
    #[cfg(unix)]
    pub fn over(queue: Queue<'a>) -> Self {
        Self {
            queue: Some(queue),
            ended: std::sync::Mutex::default(),
        }
    }

    /// **The marks its passes ended** (R-628, #9065's item 3): those whose child ended done,
    /// one of which may have been set aside, and those whose child refused them.
    pub fn ended(&self) -> Ended {
        #[cfg(unix)]
        {
            self.ended
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .clone()
        }
        #[cfg(not(unix))]
        {
            Ended::default()
        }
    }

    /// Where the run hands its removed entries: none deletes them in the run's process.
    pub fn later(&self) -> Option<&dyn Later> {
        #[cfg(unix)]
        {
            self.queue.as_ref().map(|queue| queue as &dyn Later)
        }
        #[cfg(not(unix))]
        {
            None
        }
    }

    /// How many entries handed on wait to be deleted.
    pub fn waiting(&self) -> usize {
        #[cfg(unix)]
        if let Some(queue) = &self.queue {
            return queue.waiting().len();
        }
        0
    }

    /// **Waits for every entry handed on to be deleted**, a pass at a time, saying how many are
    /// left before each; a mark whose lock another holds is tried again after its wait, up to
    /// [`Limits::deleter_lock_retry_most`] in all, then left for the app. How many were left.
    pub fn finish(&self, say: &mut dyn FnMut(crate::repocmd::Say)) -> usize {
        #[cfg(unix)]
        if let Some(queue) = &self.queue {
            return finish(queue, say, &mut |passed| {
                let mut ended = self
                    .ended
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                ended.done.extend(passed.done);
                ended.refused.extend(passed.refused);
            });
        }
        let _ = say;
        0
    }
}

/// **What a [`Foreground`]'s passes ended** (R-628, #9065's item 3).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ended {
    /// The marks whose child ended done, in order.
    pub done: Vec<ulid::Ulid>,
    /// The marks whose child refused them: no app's child deletes them either.
    pub refused: Vec<ulid::Ulid>,
}

/// **The terminal's progress line before each pass** (R-157): how many removed folders are
/// left to delete.
pub fn deleting_said(n: usize) -> String {
    format!(
        "Deleting {}…",
        crate::counts::counted(n, "removed folder", "removed folders")
    )
}

/// [`Foreground::finish`]'s loop, every wait on the queue's own clock (R-606): a pass whenever
/// a mark is due, saying how many wait before it, and a wait until the next is due, a held
/// lock's doubled wait among them; a mark not due before `deleter_lock_retry_most` has gone by
/// is left for the app.
#[cfg(unix)]
fn finish(
    queue: &Queue<'_>,
    say: &mut dyn FnMut(crate::repocmd::Say),
    ended: &mut dyn FnMut(super::queue::Passed),
) -> usize {
    let limits = queue.limits();
    let clock = queue.clock();
    let most = u64::try_from(limits.deleter_lock_retry_most.as_millis()).unwrap_or(u64::MAX);
    let until = clock.monotonic().saturating_add(most);
    loop {
        let Some(due) = queue.due_at() else {
            return 0;
        };
        // Past the most, or the next not due before it: left for the app, whatever is due.
        if due > until || clock.monotonic() > until {
            return queue.waiting().len();
        }
        if due > clock.monotonic() {
            clock.wait_until(due);
        }
        say(crate::repocmd::Say::Info(
            deleting_said(queue.waiting().len()).into(),
        ));
        ended(queue.pass());
    }
}

/// **`then`, given the terminal's [`Foreground`] queue for the project at `plane`**: the
/// deleting child's queue where `may_start`, removals go through the trash here, and the
/// project's data home is the one the child finds.
pub fn with_foreground<T>(
    plane: &Path,
    may_start: bool,
    then: impl FnOnce(&Foreground<'_>) -> T,
) -> T {
    #[cfg(unix)]
    {
        let data = (may_start && removes_through_the_trash())
            .then(|| crate::appstate::data_home(plane))
            .flatten();
        // Made where it is not yet, as [`with_trash`] makes it: a project's first prune on this
        // machine hands its folders to the child too, not only the ones after.
        let state = data
            .is_some()
            .then(|| crate::appstate::made(plane).ok())
            .flatten();
        let (Some(data), Some(state)) = (data, state) else {
            return then(&Foreground {
                queue: None,
                ended: std::sync::Mutex::default(),
            });
        };
        let clock = SystemClock::new();
        let limits = Limits::default();
        let room = DiskOf(state);
        let queue = match Queue::here(&data, &room, &clock, &limits) {
            Ok(queue) => queue,
            Err(why) => {
                tracing::warn!("purlis: removed folders are deleted in this process: {why}");
                None
            }
        };
        then(&Foreground {
            queue,
            ended: std::sync::Mutex::default(),
        })
    }
    #[cfg(not(unix))]
    {
        let _ = (plane, may_start);
        then(&Foreground {
            _none: std::marker::PhantomData,
        })
    }
}
