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
/// the trash here, or the project has no data home.
pub fn with_trash<T>(
    plane: &Path,
    queue: Option<&dyn Later>,
    then: impl FnOnce(Option<&TrashPath<'_>>) -> T,
) -> T {
    let Some(state) = removes_through_the_trash()
        .then(|| crate::appstate::dir(plane))
        .flatten()
    else {
        return then(None);
    };
    through(plane, &state, queue, then)
}

#[cfg(unix)]
fn through<T>(
    plane: &Path,
    state: &Path,
    queue: Option<&dyn Later>,
    then: impl FnOnce(Option<&TrashPath<'_>>) -> T,
) -> T {
    let project_state = crate::names::state(plane);
    let clock = SystemClock::new();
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
        time: &clock,
        queue,
    };
    then(Some(&path))
}

#[cfg(not(unix))]
fn through<T>(
    _: &Path,
    _: &Path,
    _: Option<&dyn Later>,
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
    pub fn start(data: &Path, state: &Path) -> Option<Self> {
        if super::child::os_data_home().as_deref() != Some(data) {
            return None;
        }
        let (to, from) = mpsc::channel::<ulid::Ulid>();
        let (data, state): (PathBuf, PathBuf) = (data.to_owned(), state.to_owned());
        let started = std::thread::Builder::new()
            .name("purlis-deleting".to_owned())
            .spawn(move || deleting(&data, &state, &from));
        if let Err(why) = started {
            tracing::warn!("purlis: the deleting queue did not start, so it deletes in-process: {why}");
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
fn deleting(data: &Path, state: &Path, from: &mpsc::Receiver<ulid::Ulid>) {
    let clock = SystemClock::new();
    let limits = Limits::default();
    let room = DiskOf(state.to_owned());
    let queue = match Queue::here(data, &room, &clock, &limits) {
        Ok(Some(queue)) => queue,
        Ok(None) => return,
        Err(why) => {
            tracing::warn!("purlis: the deleting queue did not start: {why}");
            return;
        }
    };
    loop {
        let handed = if queue.waiting().is_empty() {
            from.recv().map_err(|_| mpsc::RecvTimeoutError::Disconnected)
        } else {
            from.recv_timeout(limits.deleter_lock_retry)
        };
        match handed {
            Ok(mark) => queue.later(mark),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
        while let Ok(mark) = from.try_recv() {
            queue.later(mark);
        }
        // What each child said is logged by the pass.
        let _ = queue.pass();
    }
}
