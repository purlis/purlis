// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The real measure and the real disk** (D1, design §5.2, §5.4): the app's
//! [`purlis_core::measure::Measure`], one `du` walk per folder in the background class, and its
//! [`purlis_core::measure::Volume`], the filesystem's free space. The measure worker drives the
//! first (D2), D3's `Pressure` reads the second; the core's tests use the fakes beside the
//! traits.
//!
//! **The measure worker** (D2, #8162): one per held project, started beside its sweeper
//! ([`crate::sweeper`]), its thread the core's ([`purlis_core::measure::worker`]). This module
//! gives it the real `du` and disk and the one signal every worker reads, whether every window
//! is hidden ([`shown`], set in one place, [`windows_changed`]).
//!
//! No file here sleeps or reads the real clock (R-606).

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, Weak};

use purlis_core::background::{Background, Platform, Spawn, Started};
use purlis_core::measure::worker::{Cause, Shown, Worker};
use purlis_core::measure::{Measure, Volume};
use purlis_core::sweep::Folder;

#[cfg(test)]
mod tests;

/// **`du`, one walk per folder**, started in the background class through D1's one seam
/// ([`Background`], R-635): `taskpolicy -b` on macOS, `ionice -t -c3 nice -n 19` on Linux.
#[derive(Clone, Copy)]
pub(crate) struct Du {
    platform: Platform,
    spawn: &'static dyn Spawn,
}

impl Default for Du {
    fn default() -> Du {
        Du {
            platform: Platform::this(),
            spawn: &Started,
        }
    }
}

impl Du {
    /// `du` as `platform` runs it, started by `spawn`: a test's spy.
    #[cfg(test)]
    pub(crate) fn spied(platform: Platform, spawn: &'static dyn Spawn) -> Du {
        Du { platform, spawn }
    }
}

impl Measure for Du {
    fn kb(&self, paths: &[PathBuf]) -> Vec<Option<u64>> {
        purlis_core::measure::du::walk(&Background::new(self.platform, self.spawn), paths)
    }
}

/// **Whether every window is hidden**, the one signal every project's measure worker reads
/// (R-254, D10.6).
pub(crate) fn shown() -> &'static Arc<Shown> {
    static SHOWN: OnceLock<Arc<Shown>> = OnceLock::new();
    SHOWN.get_or_init(Shown::new)
}

/// **A window was shown or hidden**: the one place the signal is set, from whether any of the
/// app's windows is visible now. Called wherever the app shows or hides one.
pub(crate) fn windows_changed<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    windows_changed_but(app, None);
}

/// **A window was made or is going** (`windows::tell_windows_changed`): as
/// [`windows_changed`], leaving out the window `going`.
pub(crate) fn windows_changed_but<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    going: Option<&str>,
) {
    use tauri::Manager;
    note_windows(
        shown(),
        app.windows()
            .iter()
            .filter(|(label, _)| crate::windows::is_charter_window(label))
            .filter(|(label, _)| Some(label.as_str()) != going)
            .map(|(_, window)| window.is_visible().unwrap_or(true)),
    );
}

/// Sets `shown` from each window's visibility: hidden when none is visible.
pub(crate) fn note_windows(shown: &Shown, visible: impl IntoIterator<Item = bool>) {
    let hidden = !visible.into_iter().any(|one| one);
    if hidden != shown.every_hidden() {
        shown.set_every_hidden(hidden);
    }
}

/// **The disk's free space**: `statfs` on macOS, `statvfs` elsewhere
/// ([`purlis_core::measure::volume::free`]), and the filesystem a path is on, its device by
/// `lstat` ([`purlis_core::measure::volume::mount`]). Neither starts a process (T6).
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct FreeSpace;

impl Volume for FreeSpace {
    fn free(&self, at: &Path) -> io::Result<(u64, u64)> {
        purlis_core::measure::volume::free(at)
    }

    fn mount(&self, at: &Path) -> io::Result<purlis_core::measure::Mount> {
        purlis_core::measure::volume::mount(at)
    }
}

/// **Every running measure worker**, by the project it measures: what a watch that is not a
/// project's own tells (R-252).
fn workers() -> &'static Mutex<Vec<Weak<Worker>>> {
    static WORKERS: OnceLock<Mutex<Vec<Weak<Worker>>>> = OnceLock::new();
    WORKERS.get_or_init(Mutex::default)
}

/// **A measure worker started**: the watches tell it from now on, until it is let go of.
pub(crate) fn started(worker: &Arc<Worker>) {
    let mut each = workers().lock().unwrap_or_else(PoisonError::into_inner);
    each.retain(|one| one.strong_count() > 0);
    each.push(Arc::downgrade(worker));
}

/// **A watch that exists heard `folders` move** (`statecache.rs`'s): each is marked in the
/// worker of the project that holds it.
pub(crate) fn watch_moved(folders: &[PathBuf]) {
    let each: Vec<Arc<Worker>> = workers()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .filter_map(Weak::upgrade)
        .collect();
    for path in folders {
        for worker in &each {
            if let Some(folder) = folder_at(worker.plane(), path) {
                worker.dirtied(folder, Cause::WatchMoved);
            }
        }
    }
}

/// **The branch watch heard `branches` move** (`branchwatch.rs`, FD-11): each branch folder
/// is marked in the worker of its project.
pub(crate) fn branches_moved(branches: &[crate::branchwatch::WatchedBranch]) {
    let each: Vec<Arc<Worker>> = workers()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .filter_map(Weak::upgrade)
        .collect();
    for branch in branches {
        let Some(piece) = &branch.piece else {
            continue;
        };
        for worker in each
            .iter()
            .filter(|worker| worker.plane() == branch.plane.root())
        {
            worker.dirtied(
                Folder {
                    ws: branch.workspace.clone(),
                    repo: branch.repo.clone(),
                    piece: piece.clone(),
                },
                Cause::WatchMoved,
            );
        }
    }
}

/// **Chat `session` of `held` did something that moves its folder** (R-252): its turn ended
/// (each tool call of the turn has, and no hook the app hears tells them one by one), or the
/// chat ended. Its folder is the one its harness last said it works in.
pub(crate) fn chat_moved(held: &crate::planes::Held, session: u32, cause: Cause) {
    let at = held.chats().folder_now(session).or_else(|| {
        held.chats()
            .open_now()
            .into_iter()
            .find(|open| open.session == session)
            .and_then(|open| open.cwd)
    });
    if let Some(folder) = at.and_then(|at| folder_at(held.root(), &at)) {
        held.measure_dirtied(folder, cause);
    }
}

/// The branch folder of the project at `plane` that `path` is in, by path alone.
pub(crate) fn folder_at(plane: &Path, path: &Path) -> Option<Folder> {
    let at = purlis_core::worktree::locate(plane, path)?;
    (!at.piece.is_empty()).then_some(Folder {
        ws: at.workspace,
        repo: at.repo,
        piece: at.piece,
    })
}
