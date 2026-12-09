// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Tells a window when a folder its explorer has expanded changes on disk (FM-1, #1103 story
//! 57): an agent adds or removes a file, and the tree shows it without a manual refresh.
//!
//! **The same watcher as the plane's (`planewatch.rs`), on different folders.** The plane watch
//! deliberately stays out of the clones: a recursive watch there would put one on every folder
//! of every `node_modules/` and `target/`. This one watches exactly the folders a window has
//! expanded, each **non-recursively**, so its cost is what the operator has open and nothing
//! below it. A window hands its whole set each time it changes, and the set is dropped with the
//! window.
//!
//! **The window names folders, never directories.** Each one is a branch and a path inside it,
//! resolved by `purlis_core::files::Root::resolve` with every check the tree's own read makes,
//! the branch found by the bounded reader's child; one that does not resolve is not watched.
//! Each branch is found once per call, however many of its folders are open, and at most
//! `purlis_core::files::WATCHED` folders are watched for a window.
//!
//! **One event per burst** ([`crate::watchset::bursts`]), and an access is not a change: the
//! window reads the folder again when told, and on inotify that read is an `IN_OPEN`.
//!
//! **Every change is told, a short-lived file's included** (#1138). The window lists a folder
//! whenever it is told about it, so it can draw a file whose creation has not been passed on
//! yet; a debouncer that took that file's removal as cancelling its creation never told the
//! window to draw it gone. inotify reports the two separately, so an e2e spec on Linux that
//! removed a file it had just seen drawn found it drawn for ever. So the folder of every event
//! that is a change is told, whatever came after it.
//!
//! **A branch the reader gave no answer for is said, and asked again** (#1727). Finding a
//! branch's folder asks the bounded reader, which may answer that the branch is paused (its
//! reads kept running into their bounds), that every place was taken, or nothing at all within
//! its deadline. Such a branch is not watched yet, and the window is told so
//! ([`UNWATCHED`]: every folder of the window not watched now), so the explorer does not look
//! live over folders that cannot move. Its folders are asked for again once the pause is over,
//! or [`crate::branchwatch::AGAIN_AFTER`] later, on a thread of their own, for as long as the
//! window keeps the set that named them; once found they are watched, and told as moved, since
//! whatever changed in them meanwhile was told by nothing. A branch the reader answered with a
//! refusal (it is gone, or the tree refuses it) is not watched and not asked again, as before:
//! the tree's own read says why.
//!
//! **So is a folder the platform would not watch** (#1160). The platform can refuse one watch
//! while it takes the rest (out of watches, or a folder it may not read): that folder is said
//! in the same list, to every window that has it open, and tried again at the next set any
//! window asks for, when a window closes and gives its watches back, and on a timer meanwhile
//! ([`FileWatch::retry_while_refused`]): one thread while any folder is refused, backing off
//! from two seconds to a minute between tries, back to two when a folder is refused anew, and
//! asking for at most 32 folders a try. Once it is watched, each of those windows hears its list
//! without it, at once.
//!
//! **No folder is watched through a link, at any follow** (#1160). A folder resolved at one set
//! may have been taken the place of by a link since, itself or a folder above it, when a later
//! set (another window's, or a branch found late) or the timer follows again. Each follow and
//! each try checks every folder first: one that fails is not watched, a watch already on it is
//! let go of, and it is said in the same list, and never tried on the timer.
//!
//! **And every open folder of a branch the branch watch does not listen to yet** (#1745,
//! `branchwatch.rs`). Its folders may be watched here, but its change marks would not move, so
//! the list says them too, and the explorer says the branch's changes are not shown yet. The
//! branch watch keeps that list ([`FileWatch::branches_unlistened`]) and this watch says the
//! union, so neither watch's list replaces the other's in the window.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::{Duration, Instant};

use crate::branchwatch::{Asked, LOOKED_EVERY, WatchedBranch};
use crate::planes::{PlaneId, Planes};
use crate::watchset::Burst;

/// The event a window is sent.
pub(crate) const CHANGED: &str = "files-changed";

/// The event naming every folder of a window that is not watched now (#1727), carried as
/// [`FilesUnwatched`]: sent after each set a window asks for, and each time a folder of it is
/// watched late. An empty list says every folder is watched.
pub(crate) const UNWATCHED: &str = "files-unwatched";

/// How long a burst is folded for: an agent writing ten files is one read of their folder.
const QUIET_FOR: Duration = Duration::from_millis(250);

/// The most changed paths one burst holds. Past it the burst is taken as having moved every
/// open folder: a flood costs a fixed amount of memory, and a window reads a few folders too
/// many rather than missing one.
const MOST_PATHS: usize = 256;

/// One folder of a branch, as the window names it: the plane, the workspace, the repo, the piece
/// (none for the repo's own folder) and the folder's path inside the branch (`""` for its top).
/// With no workspace and no repo (both `""`) it is a folder of the plane root (issue 1916).
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct BranchFolder {
    pub plane: PlaneId,
    pub workspace: String,
    pub repo: String,
    pub piece: Option<String>,
    pub folder: String,
}

/// What `files-changed` carries: the folders, of those this window asked to watch, that moved.
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
pub struct FilesChanged {
    pub folders: Vec<BranchFolder>,
}

/// What `files-unwatched` carries (#1727, #1160): every folder of this window not watched
/// now, and which of them the platform would not watch, so the explorer words each by what the
/// core knows rather than guessing it from how much of the branch is unwatched.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct FilesUnwatched {
    /// Every folder of the window not watched now. Empty when every folder is watched.
    pub folders: Vec<BranchFolder>,
    /// The ones among `folders` the platform would not watch (#1160): each is a folder on its
    /// own, and the others are of a branch not watched yet as a whole (#1727, #1745).
    pub refused: Vec<BranchFolder>,
}

/// Told which window's folders moved.
pub type Told = Arc<dyn Fn(&str, Vec<BranchFolder>) + Send + Sync + 'static>;

/// Says a window its folders not watched now.
pub type Said = Arc<dyn Fn(&str, FilesUnwatched) + Send + Sync + 'static>;

struct Inner<W: notify::Watcher> {
    watcher: Option<W>,
    /// Each window's folders, with the directory each resolved to.
    by_window: HashMap<String, Vec<(BranchFolder, PathBuf)>>,
    /// The newest set each window asked for, by its [`FileWatch::ticket`]: a set resolved late
    /// never replaces one asked for after it.
    newest: HashMap<String, u64>,
    watched: HashSet<PathBuf>,
    /// Each window's folders of its newest set that are not watched yet (#1727).
    unwatched: HashMap<String, Vec<BranchFolder>>,
    /// Each window's branches the branch watch does not listen to yet (#1745), with the
    /// branch watch's ticket of the set they are of: every open folder of one is said too.
    unlistened: HashMap<String, (u64, Vec<WatchedBranch>)>,
    /// The directories the platform would not watch at the last follow (#1160): tried again
    /// at the next one, and on a timer meanwhile ([`FileWatch::retry_while_refused`]).
    refused: HashSet<PathBuf>,
    /// Whether the thread that tries [`Inner::refused`] again on a timer is running: one at a
    /// time.
    retrying: bool,
    /// How many tries that thread has made since it started, or since a follow last refused a
    /// folder not refused before: its next wait is [`Retry::after`] this many.
    retry_round: usize,
}

/// How a folder the platform would not watch is tried again on a timer (#1160): first after
/// `first`, then twice as long after each try up to `most`, and at most `at_most` folders a
/// try, so a platform out of watches is not asked for thousands every second.
#[derive(Debug, Clone, Copy)]
struct Retry {
    first: Duration,
    most: Duration,
    at_most: usize,
}

impl Retry {
    /// How long to wait before a try, after `tries` tries: `first`, doubled each try, up to
    /// `most`.
    fn after(self, tries: u32) -> Duration {
        let doubled = 1u32.checked_shl(tries).unwrap_or(u32::MAX);
        self.first.saturating_mul(doubled).min(self.most)
    }
}

/// Every refused folder is tried again two seconds after the follow that refused it, then
/// after four, eight and so on up to a minute between tries, 32 folders a try.
const RETRY: Retry = Retry {
    first: Duration::from_secs(2),
    most: Duration::from_secs(60),
    at_most: 32,
};

/// Every window's watched folders. Managed by the app; dropping it stops every watch.
pub struct FileWatch<W: notify::Watcher = notify::RecommendedWatcher> {
    inner: Arc<Mutex<Inner<W>>>,
    told: Told,
    /// Says a window its list of folders not watched now ([`UNWATCHED`]) when something other
    /// than its own set changed it: another window gone (#1160).
    said: Said,
    config: notify::Config,
    tickets: std::sync::atomic::AtomicU64,
    retry: Retry,
}

impl FileWatch {
    /// A watch that tells `told` which folders moved, and says by `said` a window's folders
    /// not watched now, on the platform's own watcher. Nothing is watched until a window asks.
    pub fn new(told: Told, said: Said) -> Self {
        Self::with_config(told, said, notify::Config::default())
    }
}

impl<W: notify::Watcher + Send + 'static> FileWatch<W> {
    fn with_config(told: Told, said: Said, config: notify::Config) -> Self {
        Self {
            inner: Arc::new(Mutex::new(Inner {
                watcher: None,
                by_window: HashMap::new(),
                newest: HashMap::new(),
                watched: HashSet::new(),
                unwatched: HashMap::new(),
                unlistened: HashMap::new(),
                refused: HashSet::new(),
                retrying: false,
                retry_round: 0,
            })),
            told,
            said,
            config,
            tickets: std::sync::atomic::AtomicU64::new(0),
            retry: RETRY,
        }
    }

    /// This watch, trying refused folders again by `retry` instead of [`RETRY`].
    #[cfg(test)]
    fn retrying_by(self, retry: Retry) -> Self {
        Self { retry, ..self }
    }

    /// A number for a set a window asks for, larger than every one handed out before: taken
    /// when the ask arrives, so the order of the asks decides and not the order their folders
    /// finish resolving in.
    pub fn ticket(&self) -> u64 {
        self.tickets
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            .saturating_add(1)
    }

    /// [`FileWatch::set`], with `unwatched` the folders of the set that could not be watched
    /// yet (#1727); unless the window has since asked for a newer set. Whether the set was
    /// taken. The tests' way in: `files_watch` says the list too ([`FileWatch::set_from_saying`]).
    #[cfg(test)]
    pub fn set_from(
        &self,
        window: &str,
        ticket: u64,
        folders: Vec<(BranchFolder, PathBuf)>,
        unwatched: Vec<BranchFolder>,
    ) -> Result<bool, String> {
        self.set_from_saying(window, ticket, folders, unwatched, |_, _| ())
    }

    /// [`FileWatch::set_from`], saying by `said` the folders of the window not watched once
    /// the set is taken ([`Inner::unwatched_of`]), and to every other window whose list the
    /// set's watching changed (#1160). Said under the watch's lock, as
    /// [`FileWatch::found_late`] says its list, so the last list a window hears is always its
    /// newest set's: a late watch of an older set that said its list after a newer set's would
    /// leave the explorer looking live over a folder nothing watches.
    fn set_from_saying(
        &self,
        window: &str,
        ticket: u64,
        folders: Vec<(BranchFolder, PathBuf)>,
        unwatched: Vec<BranchFolder>,
        mut said: impl FnMut(&str, FilesUnwatched),
    ) -> Result<bool, String> {
        let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        let newest = inner.newest.entry(window.to_string()).or_default();
        if ticket < *newest {
            return Ok(false);
        }
        *newest = ticket;
        if unwatched.is_empty() {
            inner.unwatched.remove(window);
        } else {
            inner.unwatched.insert(window.to_string(), unwatched);
        }
        let set = self.set_held(&mut inner, window, folders);
        said(window, inner.unwatched_of(window));
        for other in set.as_deref().unwrap_or_default() {
            if other != window {
                said(other, inner.unwatched_of(other));
            }
        }
        set.map(|_| true)
    }

    /// Whether `ticket` is still the newest set `window` asked for.
    fn wants(&self, window: &str, ticket: u64) -> bool {
        let inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        inner.newest.get(window) == Some(&ticket)
    }

    /// Folders of `window`'s set `ticket` found late (#1727): `found` is watched now, and
    /// `settled` (found, or refused for good) is no longer said to be unwatched. `found` is
    /// told to the window as moved: whatever changed in it meanwhile was told by nothing.
    /// Says the window's folders still not watched by `said`, under the watch's lock (see
    /// [`FileWatch::set_from_saying`]); answers whether the set still holds, which it does not
    /// when the window has since asked for a newer set.
    fn found_late(
        &self,
        window: &str,
        ticket: u64,
        found: Vec<(BranchFolder, PathBuf)>,
        settled: &[BranchFolder],
        mut said: impl FnMut(&str, FilesUnwatched),
    ) -> Option<FilesUnwatched> {
        let (moved, still) = {
            let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
            if inner.newest.get(window) != Some(&ticket) {
                return None;
            }
            let moved: Vec<BranchFolder> = found.iter().map(|(folder, _)| folder.clone()).collect();
            if !found.is_empty() {
                inner
                    .by_window
                    .entry(window.to_string())
                    .or_default()
                    .extend(found);
            }
            if let Some(list) = inner.unwatched.get_mut(window) {
                list.retain(|folder| !settled.contains(folder));
                if list.is_empty() {
                    inner.unwatched.remove(window);
                }
            }
            if inner.watcher.is_none() && !inner.by_window.is_empty() {
                // No watcher could be made: these folders are not watched after all.
                match self.start() {
                    Ok(watcher) => inner.watcher = Some(watcher),
                    Err(_) => {
                        let still = inner.unwatched_of(window);
                        said(window, still.clone());
                        return Some(still);
                    }
                }
            }
            let others = inner.follow();
            self.retry_while_refused(&mut inner);
            let still = inner.unwatched_of(window);
            said(window, still.clone());
            for other in others.iter().filter(|other| *other != window) {
                said(other, inner.unwatched_of(other));
            }
            (moved, still)
        };
        // Outside the lock, as the watch's own thread tells.
        if !moved.is_empty() {
            (self.told)(window, moved);
        }
        Some(still)
    }

    /// The branches of `window`'s branch-watch set `ticket` that are not listened to now
    /// (#1745), unless a newer set's were said already. Says the window's list
    /// ([`Inner::unwatched_of`]) by `said` when that changed, under the watch's lock (see
    /// [`FileWatch::set_from_saying`]): a branch whose changes are not heard is a branch whose
    /// open folders' changes are not shown, the same sentence as a branch not found yet.
    pub(crate) fn branches_unlistened(
        &self,
        window: &str,
        ticket: u64,
        branches: Vec<WatchedBranch>,
        mut said: impl FnMut(&str, FilesUnwatched),
    ) {
        let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        if inner
            .unlistened
            .get(window)
            .is_some_and(|(newest, _)| ticket < *newest)
        {
            return;
        }
        let before = inner.unwatched_of(window);
        inner
            .unlistened
            .insert(window.to_string(), (ticket, branches));
        let after = inner.unwatched_of(window);
        if after != before {
            said(window, after);
        }
    }

    /// `window`'s folders are now `folders`, each with the directory it resolved to; the ones
    /// it had before and does not name are no longer watched for it. The tests' way in, saying
    /// nothing: `files_watch` sets through [`FileWatch::set_from_saying`].
    #[cfg(test)]
    pub fn set(&self, window: &str, folders: Vec<(BranchFolder, PathBuf)>) -> Result<(), String> {
        let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        self.set_held(&mut inner, window, folders).map(|_| ())
    }

    /// `window`'s folders are now `folders`, under the lock the caller holds. Answers the
    /// windows whose folders the platform's answer moved ([`Inner::follow`]).
    fn set_held(
        &self,
        inner: &mut Inner<W>,
        window: &str,
        folders: Vec<(BranchFolder, PathBuf)>,
    ) -> Result<Vec<String>, String> {
        if folders.is_empty() {
            inner.by_window.remove(window);
        } else {
            inner.by_window.insert(window.to_string(), folders);
        }
        if inner.watcher.is_none() && !inner.by_window.is_empty() {
            inner.watcher = Some(self.start()?);
        }
        let moved = inner.follow();
        self.retry_while_refused(inner);
        Ok(moved)
    }

    /// `window` is gone: none of its folders is watched for it any more
    /// ([`FileWatch::forget_saying`], saying by the watch's own `said`).
    pub fn forget(&self, window: &str) {
        let said = Arc::clone(&self.said);
        self.forget_saying(window, |to, list| said(to, list));
    }

    /// `window` is gone: none of its folders is watched for it any more. Each other window
    /// whose list the follow changed (a folder it has open that the platform watches at last,
    /// now that the gone window gave its watches back) is said its list by `said` at once,
    /// under the watch's lock (see [`FileWatch::set_from_saying`]), not at its next set
    /// (#1160).
    fn forget_saying(&self, window: &str, mut said: impl FnMut(&str, FilesUnwatched)) {
        let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        inner.newest.remove(window);
        inner.unwatched.remove(window);
        inner.unlistened.remove(window);
        if inner.by_window.remove(window).is_some() {
            for other in inner.follow() {
                said(&other, inner.unwatched_of(&other));
            }
            self.retry_while_refused(&mut inner);
        }
    }

    /// Starts the thread that tries the folders the platform would not watch again on a
    /// timer (#1160), unless it runs already or nothing is refused. Called under the watch's
    /// lock after each follow. The thread holds the watch by a [`Weak`], as [`FileWatch::start`]'s
    /// does, and ends once nothing it may try is refused or the watch is dropped; it says each
    /// window whose list a try changed by the watch's `said`. No thread: the folders stay
    /// said as unwatched and are tried at the next set, as before.
    fn retry_while_refused(&self, inner: &mut Inner<W>) {
        if inner.retrying || inner.refused.is_empty() {
            return;
        }
        let handle: Weak<Mutex<Inner<W>>> = Arc::downgrade(&self.inner);
        let said = Arc::clone(&self.said);
        let retry = self.retry;
        inner.retry_round = 0;
        inner.retrying = std::thread::Builder::new()
            .name("purlis-files-retry".into())
            .spawn(move || retry_refused(&handle, retry, |to, list| said(to, list)))
            .is_ok();
    }

    /// The platform's watcher, and a thread that folds what it reports into one tell per burst.
    /// The thread ends when the watcher is dropped, which drops the sending half it reads.
    fn start(&self) -> Result<W, String> {
        let (sent, events) = mpsc::channel();
        let handle: Weak<Mutex<Inner<W>>> = Arc::downgrade(&self.inner);
        let told = Arc::clone(&self.told);
        std::thread::Builder::new()
            .name("charter-files-watch".into())
            .spawn(move || {
                for burst in crate::watchset::bursts(events, QUIET_FOR, MOST_PATHS) {
                    let Some(inner) = handle.upgrade() else {
                        return;
                    };
                    let concerned = concerning(&burst, &inner);
                    drop(inner);
                    // Outside the lock, so a window that answers by watching again never waits
                    // on it.
                    for (window, folders) in concerned {
                        told(&window, folders);
                    }
                }
            })
            .map_err(|e| format!("purlis could not watch the branch's folders: {e}"))?;
        W::new(
            crate::watchset::sender(sent),
            // Never into a link: a folder linked from inside the branch to outside it is not
            // the branch's, as the tree's own read refuses it.
            self.config.clone().with_follow_symlinks(false),
        )
        .map_err(|e| format!("purlis could not watch the branch's folders: {e}"))
    }
}

/// Tries the refused folders of the watch at `handle` again by `retry`, saying each window
/// whose list a try changed by `said`, until nothing it may try is refused or the watch is
/// gone; it marks the watch as no longer retrying in the same hold of the lock that saw so.
/// A follow that refuses a folder anew sets the round back ([`Inner::retry_round`]), and the
/// wait it is in is measured again from then.
fn retry_refused<W: notify::Watcher>(
    handle: &Weak<Mutex<Inner<W>>>,
    retry: Retry,
    mut said: impl FnMut(&str, FilesUnwatched),
) {
    // The round the wait under way was measured by, and when it ends.
    let mut waiting: Option<(usize, Instant)> = None;
    loop {
        let Some(held) = handle.upgrade() else {
            return;
        };
        let mut inner = held.lock().unwrap_or_else(PoisonError::into_inner);
        let round = inner.retry_round;
        let now = Instant::now();
        let due = match waiting {
            Some((by, due)) if round >= by => due,
            // The first wait, or a round set back meanwhile: measured from now.
            _ => now + retry.after(u32::try_from(round).unwrap_or(u32::MAX)),
        };
        if now < due {
            waiting = Some((round, due));
            drop(inner);
            drop(held);
            // Asleep in steps, so a watch dropped or a folder refused anew meanwhile is seen
            // within one.
            let step = due.saturating_duration_since(now).min(LOOKED_EVERY);
            std::thread::sleep(step.min(retry.first));
            continue;
        }
        waiting = None;
        let (windows, more) = inner.retry(retry.at_most, round);
        inner.retry_round = round.wrapping_add(1);
        for window in windows {
            said(&window, inner.unwatched_of(&window));
        }
        if !more {
            inner.retrying = false;
            return;
        }
    }
}

/// Whether `dir` is a folder itself, reached through no link: the path the disk spells for it
/// is the one it was resolved to. A refused folder a link has taken the place of since it was
/// resolved, or one below such a link, is not the branch's folder any more.
fn reached_without_a_link(dir: &std::path::Path) -> bool {
    std::fs::symlink_metadata(dir).is_ok_and(|found| found.file_type().is_dir())
        && std::fs::canonicalize(dir).is_ok_and(|spelled| spelled == dir)
}

/// Each window that has one of `burst`'s folders open, and which of its folders moved: a
/// folder moves when a path in it changes (a file added is an event on the file) or it changes
/// itself (a watched folder removed is an event on the folder).
fn concerning<W: notify::Watcher>(
    burst: &Burst,
    inner: &Mutex<Inner<W>>,
) -> Vec<(String, Vec<BranchFolder>)> {
    let moved: HashSet<&std::path::Path> = burst
        .paths
        .iter()
        .flat_map(|path| [Some(path.as_path()), path.parent()])
        .flatten()
        .collect();
    let inner = inner.lock().unwrap_or_else(PoisonError::into_inner);
    inner
        .by_window
        .iter()
        .filter_map(|(window, folders)| {
            let hit: Vec<BranchFolder> = folders
                .iter()
                .filter(|(_, dir)| burst.everything || moved.contains(dir.as_path()))
                .map(|(folder, _)| folder.clone())
                .collect();
            (!hit.is_empty()).then(|| (window.clone(), hit))
        })
        .collect()
}

impl<W: notify::Watcher> Inner<W> {
    /// Watches every window's folders, and stops watching the ones no window names. Answers
    /// the windows with a folder open that the platform would not watch before and does now,
    /// or the other way round: their lists ([`Inner::unwatched_of`]) changed.
    ///
    /// A folder the platform would not watch is tried again on the next follow, and until then
    /// the explorer does not hear its changes, so each window that has it open is told (#1160).
    ///
    /// Every folder is held to the rule the timed retry holds it to, each follow (#1160): one
    /// a link has taken the place of since it was resolved, itself or a folder above it, is
    /// never asked for, and one watched already is let go of. It is refused, so its windows say
    /// it, and never tried on the timer. One that is gone is simply not watched, as the platform
    /// would answer for it.
    fn follow(&mut self) -> Vec<String> {
        let (wanted, held_off): (HashSet<PathBuf>, HashSet<PathBuf>) = self
            .by_window
            .values()
            .flatten()
            .map(|(_, dir)| dir.clone())
            .collect::<HashSet<PathBuf>>()
            .into_iter()
            .partition(|dir| reached_without_a_link(dir));
        let Some(watcher) = self.watcher.as_mut() else {
            return Vec::new();
        };
        let mut refused = crate::watchset::follow(watcher, &mut self.watched, wanted);
        // Something is there that is not the folder resolved: a link, or a link above it.
        refused.extend(
            held_off
                .into_iter()
                .filter(|dir| std::fs::symlink_metadata(dir).is_ok()),
        );
        if !refused.is_subset(&self.refused) {
            // A folder refused anew is tried `first` after, not after the wait the earlier
            // ones' tries have grown to.
            self.retry_round = 0;
        }
        let moved: HashSet<&PathBuf> = self.refused.symmetric_difference(&refused).collect();
        let windows = self
            .by_window
            .iter()
            .filter(|(_, folders)| folders.iter().any(|(_, dir)| moved.contains(dir)))
            .map(|(window, _)| window.clone())
            .collect();
        self.refused = refused;
        windows
    }

    /// Tries again at most `at_most` of the folders the platform would not watch (#1160), the
    /// `round`th such try: each round starts where the last left off, so folders the platform
    /// keeps refusing never hold every try. A folder reached through a link now, itself or a
    /// folder above it, is never tried ([`reached_without_a_link`]): it stays refused, and is
    /// said so. Answers the windows whose lists the try changed, and whether any refused folder
    /// is left to try.
    fn retry(&mut self, at_most: usize, round: usize) -> (Vec<String>, bool) {
        let Some(watcher) = self.watcher.as_mut() else {
            return (Vec::new(), false);
        };
        let mut tried: Vec<PathBuf> = self
            .refused
            .iter()
            .filter(|dir| reached_without_a_link(dir))
            .cloned()
            .collect();
        tried.sort();
        if !tried.is_empty() {
            let from = round.wrapping_mul(at_most) % tried.len();
            tried.rotate_left(from);
        }
        tried.truncate(at_most);
        let tried: HashSet<PathBuf> = tried.into_iter().collect();
        // A set of its own, so nothing watched now is let go of: only the tried are asked for.
        let mut got = HashSet::new();
        let still = crate::watchset::follow(watcher, &mut got, tried.clone());
        self.watched.extend(got);
        let mut refused: HashSet<PathBuf> = self.refused.difference(&tried).cloned().collect();
        refused.extend(still);
        let moved: HashSet<&PathBuf> = self.refused.symmetric_difference(&refused).collect();
        let windows = self
            .by_window
            .iter()
            .filter(|(_, folders)| folders.iter().any(|(_, dir)| moved.contains(dir)))
            .map(|(window, _)| window.clone())
            .collect();
        self.refused = refused;
        let more = self.refused.iter().any(|dir| reached_without_a_link(dir));
        (windows, more)
    }

    /// Every folder of `window` not watched now (#1727, #1160, #1745): the ones whose branch
    /// the reader has not found yet, then the ones the platform would not watch (said again in
    /// [`FilesUnwatched::refused`]), then the open ones of a branch the branch watch does not
    /// listen to yet.
    fn unwatched_of(&self, window: &str) -> FilesUnwatched {
        let mut list = self.unwatched.get(window).cloned().unwrap_or_default();
        let mut refused = Vec::new();
        for (folder, dir) in self.by_window.get(window).into_iter().flatten() {
            if self.refused.contains(dir) && !list.contains(folder) {
                list.push(folder.clone());
                refused.push(folder.clone());
            }
        }
        // Every open folder of a branch the branch watch does not listen to (#1745).
        let unlistened = self.unlistened.get(window).map(|(_, branches)| branches);
        if let Some(branches) = unlistened.filter(|branches| !branches.is_empty()) {
            let open = self
                .by_window
                .get(window)
                .into_iter()
                .flatten()
                .map(|(folder, _)| folder);
            let of =
                |folder: &BranchFolder| branches.iter().any(|branch| of_branch(folder, branch));
            let more: Vec<BranchFolder> = open
                .filter(|folder| of(folder) && !list.contains(folder))
                .cloned()
                .collect();
            list.extend(more);
        }
        FilesUnwatched {
            folders: list,
            refused,
        }
    }
}

/// The folders of branches this window's explorer has expanded, watched until it names others
/// (FM-1). A folder that does not resolve — gone, or refused as the tree refuses it — is not
/// watched.
// Each folder is resolved by `purlis_core::files::Root::resolve`, with the tree's own checks; the
// window never names a directory. Not a doc comment, because the generated bindings carry those.
#[tauri::command]
#[specta::specta]
pub async fn files_watch(
    window: tauri::Window,
    planes: tauri::State<'_, Planes>,
    folders: Vec<BranchFolder>,
) -> Result<(), String> {
    use tauri::Manager as _;
    let ticket = window.state::<FileWatch>().ticket();
    // Each project resolved here, so the blocking half carries paths and not registry handles;
    // and each branch once, with every one of its folders, and no more than a window may watch.
    let mut by_branch: Vec<(PathBuf, Vec<BranchFolder>)> = Vec::new();
    for folder in folders.into_iter().take(purlis_core::files::WATCHED) {
        let Ok(held) = planes.held(&folder.plane) else {
            continue;
        };
        match by_branch
            .iter_mut()
            .find(|(_, of)| same_branch(&of[0], &folder))
        {
            Some((_, of)) => of.push(folder),
            None => by_branch.push((held.root().to_path_buf(), vec![folder])),
        }
    }
    // Off the thread that draws (SC-2): finding a branch's folder waits on the reader's child.
    let (resolved, later) = tauri::async_runtime::spawn_blocking(move || {
        let mut resolved = Vec::new();
        let mut later = Vec::new();
        for (root, of) in by_branch {
            match branch_found(&root, &of) {
                Found::Dirs(dirs) => resolved.extend(of_found(&of, dirs)),
                Found::Later(after) => later.push(Later {
                    root,
                    folders: of,
                    due: Instant::now() + after,
                }),
            }
        }
        (resolved, later)
    })
    .await
    .map_err(|err| format!("watching the branch's folders did not finish: {err}"))?;
    let unwatched: Vec<BranchFolder> = later
        .iter()
        .flat_map(|one| one.folders.iter().cloned())
        .collect();
    let label = window.label().to_string();
    let taken = window.state::<FileWatch>().set_from_saying(
        &label,
        ticket,
        resolved,
        unwatched,
        |to, list| say_unwatched(&window, to, list),
    )?;
    if !taken {
        return Ok(());
    }
    if !later.is_empty() {
        let window = window.clone();
        // No thread: the folders stay said as unwatched, and the window's next set asks again.
        let _ = std::thread::Builder::new()
            .name("purlis-files-later".into())
            .spawn(move || {
                let watch = window.state::<FileWatch>();
                watch_later(
                    &watch,
                    &label,
                    ticket,
                    later,
                    |one| branch_found(&one.root, &one.folders),
                    |to, still| say_unwatched(&window, to, still),
                );
            });
    }
    Ok(())
}

/// Tells the window labelled `to` which of its folders are not watched now ([`UNWATCHED`]),
/// through `window`: the window whose set changed what another window's list holds (#1160).
pub(crate) fn say_unwatched(window: &tauri::Window, to: &str, list: FilesUnwatched) {
    use tauri::Emitter as _;
    let _ = window.emit_to(to, UNWATCHED, list);
}

/// The folders `of` of one branch of the project at `root`, found by the bounded reader's
/// child, so this process starts no git for them (#1189).
fn branch_found(root: &std::path::Path, of: &[BranchFolder]) -> Found {
    let first = &of[0];
    // A branch, or the plane root where the window named no workspace and no repo.
    let branch = crate::piecefiles::watched_place(&first.workspace, &first.repo, &first.piece);
    let named: Vec<&str> = of.iter().map(|folder| folder.folder.as_str()).collect();
    // A workspace's own files (#5375) are found by no reader: no git is asked of them.
    if branch.is_workspace_files() {
        return Found::Dirs(workspace_folders(root, branch.ws, &named));
    }
    folders_found(
        || purlis_core::files::root(&crate::reader(), root, branch),
        &named,
    )
}

/// Workspace `ws`'s own folders `named`, each resolved as its tree lists it, or refused.
fn workspace_folders(
    root: &std::path::Path,
    ws: &str,
    named: &[&str],
) -> Vec<Result<PathBuf, purlis_core::files::Refused>> {
    use purlis_core::files::{Refused, workspace};
    let said = |why: workspace::NotHere| match why {
        workspace::NotHere::Files(refused) => refused,
        other => Refused::Read(other.to_string()),
    };
    match workspace::Files::of(root, ws) {
        Ok(files) => files
            .folders(named)
            .into_iter()
            .map(|one| one.map_err(said))
            .collect(),
        Err(why) => {
            let why = why.to_string();
            named
                .iter()
                .map(|_| Err(Refused::Read(why.clone())))
                .collect()
        }
    }
}

/// Each of `of` with the directory it resolved to; one that did not resolve is left out.
fn of_found(
    of: &[BranchFolder],
    dirs: Vec<Result<PathBuf, purlis_core::files::Refused>>,
) -> Vec<(BranchFolder, PathBuf)> {
    of.iter()
        .cloned()
        .zip(dirs)
        .filter_map(|(folder, dir)| dir.ok().map(|dir| (folder, dir)))
        .collect()
}

/// What finding a branch's folders came to.
#[derive(Debug)]
enum Found {
    /// Each folder resolved or refused, in the order they were named; none when the reader
    /// answered that the branch does not resolve.
    Dirs(Vec<Result<PathBuf, purlis_core::files::Refused>>),
    /// The reader gave no answer (#1727): ask again after this long.
    Later(Duration),
}

/// One branch's folders that are not watched yet, asked for again at `due`.
struct Later {
    root: PathBuf,
    folders: Vec<BranchFolder>,
    due: Instant,
}

/// Asks for each of `later` again once it is due, by `find`, and watches what it finds
/// ([`FileWatch::found_late`]), saying the window's folders still unwatched by `said` each time
/// that list changes, and any other window's whose list the watching changed; for as long as
/// `ticket` is the newest set `window` asked for (#1727).
fn watch_later<W: notify::Watcher + Send + 'static>(
    watch: &FileWatch<W>,
    window: &str,
    ticket: u64,
    mut later: Vec<Later>,
    find: impl Fn(&Later) -> Found,
    said: impl Fn(&str, FilesUnwatched),
) {
    while !later.is_empty() && watch.wants(window, ticket) {
        let now = Instant::now();
        let Some(next) = later.iter().position(|one| one.due <= now) else {
            let first = later.iter().map(|one| one.due).min().unwrap_or(now);
            std::thread::sleep(first.saturating_duration_since(now).min(LOOKED_EVERY));
            continue;
        };
        let one = later.swap_remove(next);
        match find(&one) {
            Found::Later(after) => later.push(Later {
                due: Instant::now() + after,
                ..one
            }),
            Found::Dirs(dirs) => {
                let found = of_found(&one.folders, dirs);
                if watch
                    .found_late(window, ticket, found, &one.folders, &said)
                    .is_none()
                {
                    return;
                }
            }
        }
    }
}

/// The `named` folders of the branch `find` finds, each resolved; none when the reader answered
/// that it does not resolve. A find that met every reader place taken is asked again at once
/// ([`crate::branchwatch::BUSY_TRIES`] in all, #1189). One the reader gave no answer for (a
/// pause, a gate busy every time, a read past its bounds) is [`Found::Later`] (#1727): the
/// window asks for its folders only when they change, so a branch left out for that would go
/// unwatched with nothing said.
fn folders_found(
    find: impl FnMut() -> Result<purlis_core::files::Root, purlis_core::files::Refused>,
    named: &[&str],
) -> Found {
    match crate::branchwatch::asked_or_later(find) {
        Asked::Answered(found) => {
            Found::Dirs(found.map_or_else(Vec::new, |found| found.resolve(named)))
        }
        Asked::Later(after) => Found::Later(after),
    }
}

/// Whether two folders are of one branch of one project.
fn same_branch(a: &BranchFolder, b: &BranchFolder) -> bool {
    a.plane == b.plane && a.workspace == b.workspace && a.repo == b.repo && a.piece == b.piece
}

/// Whether `folder` is of `branch`.
fn of_branch(folder: &BranchFolder, branch: &WatchedBranch) -> bool {
    folder.plane == branch.plane
        && folder.workspace == branch.workspace
        && folder.repo == branch.repo
        && folder.piece == branch.piece
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::branchwatch::AGAIN_AFTER;
    use crate::watchset::raw::{Raw, raw};
    use std::path::Path;
    use std::time::Instant;

    const PATIENCE: Duration = Duration::from_secs(10);

    /// A `said` that says nothing, for a test that does not listen to it.
    fn unsaid() -> Said {
        Arc::new(|_: &str, _| {})
    }

    /// A `told` that tells nothing, for a test that does not listen to it.
    fn untold() -> Told {
        Arc::new(|_: &str, _| {})
    }

    fn busy() -> purlis_core::files::Refused {
        purlis_core::files::Refused::Read(format!(
            "{}it was busy reading other branches for 30 seconds",
            purlis_core::files::READ_FAILED
        ))
    }

    /// #1189: a branch whose folder found every reader place taken is asked again at once, as
    /// the branch watch asks; one the reader refused is asked no more, and nothing is watched.
    #[test]
    fn a_folder_that_found_the_readers_busy_is_asked_again() {
        let mut asks = 0;
        let found = folders_found(
            || {
                asks += 1;
                if asks < 3 {
                    Err(busy())
                } else {
                    Err(purlis_core::files::Refused::Read("gone".into()))
                }
            },
            &["src"],
        );
        assert!(
            matches!(found, Found::Dirs(ref dirs) if dirs.is_empty()),
            "{found:?}"
        );
        assert_eq!(asks, 3);
    }

    /// #1727: a branch the reader gave no answer for is asked for again later rather than
    /// left unwatched for good: once its pause is over when it was paused, else after about a
    /// reader deadline, a gate busy every time included.
    #[test]
    fn a_branch_the_reader_gave_no_answer_for_is_asked_for_later() {
        let paused = || {
            purlis_core::files::Refused::Read(format!(
                "{}its last 2 reads ran past their time or memory, so it is read again in 45 \
                 seconds",
                purlis_core::files::READ_FAILED
            ))
        };
        let mut asks = 0;
        let found = folders_found(
            || {
                asks += 1;
                Err(paused())
            },
            &["src"],
        );
        assert!(
            matches!(found, Found::Later(after) if after == Duration::from_secs(45)),
            "{found:?}"
        );
        assert_eq!(asks, 1, "a pause is not asked again at once");

        let mut asks = 0;
        let never = folders_found(
            || {
                asks += 1;
                Err(busy())
            },
            &["src"],
        );
        assert!(matches!(never, Found::Later(AGAIN_AFTER)), "{never:?}");
        assert_eq!(asks, crate::branchwatch::BUSY_TRIES);

        let hung = folders_found(
            || {
                Err(purlis_core::files::Refused::Read(format!(
                    "{}the read did not finish within 30 seconds",
                    purlis_core::files::READ_FAILED
                )))
            },
            &["src"],
        );
        assert!(matches!(hung, Found::Later(AGAIN_AFTER)), "{hung:?}");
    }

    /// A watch on [`Raw`] whose tells reach the receiver, nothing open yet.
    fn told_raw() -> (FileWatch<Raw>, mpsc::Receiver<(String, Vec<BranchFolder>)>) {
        let (tx, told) = mpsc::channel();
        let tx = Mutex::new(tx);
        let watch = FileWatch::<Raw>::with_config(
            Arc::new(move |window: &str, folders| {
                let _ = tx.lock().unwrap().send((window.to_string(), folders));
            }),
            unsaid(),
            notify::Config::default(),
        );
        (watch, told)
    }

    /// #1727: a branch the reader paused is said to be unwatched, asked for again once the
    /// pause is over (and again if it is paused once more), then watched and told as moved,
    /// since nothing told the window what changed in it meanwhile; and the window hears that
    /// nothing of its set is unwatched any more.
    #[test]
    fn a_paused_branch_is_watched_once_its_pause_is_over() {
        // A folder that is there: one gone by the follow is not watched.
        let dir = tempfile::tempdir().unwrap();
        let src = std::fs::canonicalize(dir.path()).unwrap().join("src");
        std::fs::create_dir_all(&src).unwrap();
        let (watch, told) = told_raw();
        let ticket = watch.ticket();
        assert!(
            watch
                .set_from("main", ticket, Vec::new(), vec![folder("src")])
                .unwrap()
        );
        let asks = std::cell::Cell::new(0);
        let said = std::cell::RefCell::new(Vec::new());

        watch_later(
            &watch,
            "main",
            ticket,
            vec![Later {
                root: PathBuf::from("/plane"),
                folders: vec![folder("src")],
                due: Instant::now(),
            }],
            |_| {
                asks.set(asks.get() + 1);
                if asks.get() == 1 {
                    Found::Later(Duration::from_millis(20))
                } else {
                    Found::Dirs(vec![Ok(src.clone())])
                }
            },
            |_, still: FilesUnwatched| said.borrow_mut().push(still.folders),
        );

        assert_eq!(asks.get(), 2);
        assert_eq!(*said.borrow(), [Vec::<BranchFolder>::new()]);
        assert_eq!(crate::watchset::raw::watched(&src), 1);
        let (window, folders) = told.recv_timeout(PATIENCE).expect("told as moved");
        assert_eq!(window, "main");
        assert_eq!(folders, [folder("src")]);
    }

    /// #1727: once the window asks for another set, a branch of the old one is not asked for
    /// again, and nothing of it is watched.
    #[test]
    fn a_window_that_asked_for_another_set_lets_go_of_the_old_ones_branches() {
        let (watch, told) = told_raw();
        let old = watch.ticket();
        watch
            .set_from("main", old, Vec::new(), vec![folder("src")])
            .unwrap();
        let newer = watch.ticket();
        watch
            .set_from("main", newer, Vec::new(), Vec::new())
            .unwrap();

        watch_later(
            &watch,
            "main",
            old,
            vec![Later {
                root: PathBuf::from("/plane"),
                folders: vec![folder("src")],
                due: Instant::now(),
            }],
            |_| panic!("asked for a branch of a set the window let go of"),
            |_, _| panic!("said something of a set the window let go of"),
        );

        assert!(
            watch
                .found_late("main", old, Vec::new(), &[folder("src")], |_, _| {
                    panic!("said something of a set the window let go of")
                })
                .is_none()
        );
        assert!(told.recv_timeout(Duration::from_millis(300)).is_err());
    }

    /// The poller on macOS, where FSEvents gives no bound on when it delivers (#577); the
    /// platform's own watcher elsewhere. As `planewatch.rs`'s tests choose.
    #[cfg(target_os = "macos")]
    type Source = notify::PollWatcher;
    #[cfg(not(target_os = "macos"))]
    type Source = notify::RecommendedWatcher;

    fn folder(name: &str) -> BranchFolder {
        BranchFolder {
            plane: serde_json::from_value(serde_json::json!("/plane")).unwrap(),
            workspace: "alpha".to_string(),
            repo: "thing".to_string(),
            piece: Some("piece".to_string()),
            folder: name.to_string(),
        }
    }

    fn watching() -> (
        FileWatch<Source>,
        mpsc::Receiver<(String, Vec<BranchFolder>)>,
    ) {
        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(tx);
        let watch = FileWatch::<Source>::with_config(
            Arc::new(move |window: &str, folders| {
                let _ = tx.lock().unwrap().send((window.to_string(), folders));
            }),
            unsaid(),
            notify::Config::default().with_poll_interval(Duration::from_millis(50)),
        );
        (watch, rx)
    }

    #[test]
    fn a_file_added_to_an_expanded_folder_tells_the_window_that_expanded_it() {
        let dir = tempfile::tempdir().unwrap();
        let src = std::fs::canonicalize(dir.path()).unwrap().join("src");
        std::fs::create_dir_all(&src).unwrap();
        let (watch, told) = watching();
        watch
            .set("main", vec![(folder("src"), src.clone())])
            .unwrap();
        // The poller's first look is its baseline; give it one.
        std::thread::sleep(Duration::from_millis(200));

        std::fs::write(src.join("new.rs"), "\n").unwrap();

        let (window, folders) = told.recv_timeout(PATIENCE).expect("the window was told");
        assert_eq!(window, "main");
        assert_eq!(folders, [folder("src")]);
    }

    #[test]
    fn a_set_resolved_late_never_replaces_one_asked_for_after_it() {
        let dir = tempfile::tempdir().unwrap();
        let src = std::fs::canonicalize(dir.path()).unwrap().join("src");
        std::fs::create_dir_all(&src).unwrap();
        let (watch, told) = watching();
        let (older, newer) = (watch.ticket(), watch.ticket());
        watch
            .set_from(
                "main",
                newer,
                vec![(folder("src"), src.clone())],
                Vec::new(),
            )
            .unwrap();
        watch
            .set_from("main", older, Vec::new(), vec![folder("src")])
            .unwrap();
        std::thread::sleep(Duration::from_millis(200));

        std::fs::write(src.join("new.rs"), "\n").unwrap();

        let (_, folders) = told
            .recv_timeout(PATIENCE)
            .expect("the newer set is watched");
        assert_eq!(folders, [folder("src")]);
    }

    #[test]
    fn a_folder_no_window_names_any_more_tells_nobody() {
        let dir = tempfile::tempdir().unwrap();
        let src = std::fs::canonicalize(dir.path()).unwrap().join("src");
        std::fs::create_dir_all(&src).unwrap();
        let (watch, told) = watching();
        watch
            .set("main", vec![(folder("src"), src.clone())])
            .unwrap();
        watch.forget("main");
        std::thread::sleep(Duration::from_millis(200));

        std::fs::write(src.join("new.rs"), "\n").unwrap();

        assert!(told.recv_timeout(Duration::from_secs(2)).is_err());
    }

    /// A watch on [`Raw`], with `src` open in window `main`.
    fn watching_raw(src: &Path) -> (FileWatch<Raw>, mpsc::Receiver<(String, Vec<BranchFolder>)>) {
        let (tx, told) = mpsc::channel();
        let tx = Mutex::new(tx);
        let watch = FileWatch::<Raw>::with_config(
            Arc::new(move |window: &str, folders| {
                let _ = tx.lock().unwrap().send((window.to_string(), folders));
            }),
            unsaid(),
            notify::Config::default(),
        );
        watch
            .set("main", vec![(folder("src"), src.to_path_buf())])
            .unwrap();
        (watch, told)
    }

    #[test]
    fn a_file_removed_soon_after_it_was_made_is_still_told() {
        // The window lists a folder whenever it is told about it, and any other change can
        // tell it: so it may have drawn a file whose creation the watch has not passed on
        // yet. If the watch then took the file's removal as cancelling its creation, as a
        // debouncer that folds a create and a remove into nothing does, the window would
        // never hear of either and would draw the file for ever. inotify reports the two
        // separately, so this happened on Linux, where an e2e spec removes a file it has just
        // seen drawn (#1138).
        use notify::event::{CreateKind, EventKind, RemoveKind};
        let src = PathBuf::from("/branch/src");
        let (_watch, told) = watching_raw(&src);

        raw(EventKind::Create(CreateKind::File), &src.join("brief.md"));
        raw(EventKind::Remove(RemoveKind::File), &src.join("brief.md"));

        let (window, folders) = told
            .recv_timeout(PATIENCE)
            .expect("the window was told the folder moved");
        assert_eq!(window, "main");
        assert_eq!(folders, [folder("src")]);
    }

    #[test]
    fn a_read_of_the_folder_tells_nobody() {
        // The window reads a folder when told, and inotify reports that read: told about it,
        // the window would read again because it read, for ever.
        use notify::event::{AccessKind, AccessMode, EventKind};
        let src = PathBuf::from("/branch/src");
        let (_watch, told) = watching_raw(&src);

        raw(EventKind::Access(AccessKind::Open(AccessMode::Any)), &src);

        assert!(told.recv_timeout(QUIET_FOR * 4).is_err());
    }

    #[test]
    fn a_platform_that_lost_track_tells_every_open_folder() {
        // inotify's queue overflowed: anything may have changed, so every open folder is read
        // again rather than none.
        let src = PathBuf::from("/branch/src");
        let (_watch, told) = watching_raw(&src);

        crate::watchset::raw::event(
            notify::Event::new(notify::EventKind::Other).set_flag(notify::event::Flag::Rescan),
        );

        let (window, folders) = told.recv_timeout(PATIENCE).expect("the window was told");
        assert_eq!(window, "main");
        assert_eq!(folders, [folder("src")]);
    }

    #[test]
    fn a_sustained_flood_is_still_told_once_its_burst_is_over() {
        // A burst ends QUIET_FOR after its first event, however many more are queued: an agent
        // writing without pause must not keep the window from ever hearing of it (the burst
        // only ended on a quiet moment, and a flood of 12.3M events never had one).
        use notify::event::{CreateKind, EventKind};
        let src = PathBuf::from("/branch/src");
        let (_watch, told) = watching_raw(&src);
        let started = Instant::now();
        let mut first_tell = None;
        let mut n: u64 = 0;
        while started.elapsed() < Duration::from_secs(3) {
            raw(
                EventKind::Create(CreateKind::File),
                &src.join(format!("f{n}")),
            );
            n += 1;
            if first_tell.is_none() && told.try_recv().is_ok() {
                first_tell = Some(started.elapsed());
            }
        }
        assert!(
            first_tell.is_some_and(|t| t < Duration::from_secs(1)),
            "no tell within 1 s of a flood's start: {first_tell:?} after {n} events"
        );
    }

    /// Every list a window was said, in order: what `say_unwatched` would emit to each window.
    type Lists = std::cell::RefCell<Vec<(String, Vec<BranchFolder>)>>;

    fn saying(said: &Lists) -> impl FnMut(&str, FilesUnwatched) + '_ {
        |window: &str, list: FilesUnwatched| {
            said.borrow_mut().push((window.to_string(), list.folders))
        }
    }

    /// #1160: a folder the platform would not watch is said to be unwatched, as a folder the
    /// reader has not found yet is, so the explorer does not look live over it; and once a
    /// later set watches it, the window hears that nothing of its set is unwatched any more.
    #[test]
    fn a_folder_the_platform_would_not_watch_is_said_until_it_is_watched() {
        let dir = tempfile::tempdir().unwrap();
        let src = std::fs::canonicalize(dir.path()).unwrap().join("src");
        std::fs::create_dir_all(&src).unwrap();
        crate::watchset::refuse::refuse(&src);
        let (watch, _told) = told_raw();
        let said = Lists::default();

        let first = watch.ticket();
        let open = || vec![(folder("src"), src.clone())];
        assert!(
            watch
                .set_from_saying("main", first, open(), Vec::new(), saying(&said))
                .unwrap()
        );
        assert_eq!(*said.borrow(), [("main".to_string(), vec![folder("src")])]);

        crate::watchset::refuse::allow(&src);
        said.borrow_mut().clear();
        let again = watch.ticket();
        watch
            .set_from_saying("main", again, open(), Vec::new(), saying(&said))
            .unwrap();
        assert_eq!(*said.borrow(), [("main".to_string(), Vec::new())]);
        assert_eq!(crate::watchset::raw::watched(&src), 1);
    }

    /// #1160: the list says which of its folders the platform would not watch, apart from the
    /// ones whose branch is not found yet, so the explorer words each by what the core knows
    /// rather than guessing from how much of the branch is unwatched.
    #[test]
    fn the_list_says_which_folders_the_platform_would_not_watch() {
        let dir = tempfile::tempdir().unwrap();
        let src = std::fs::canonicalize(dir.path()).unwrap().join("src");
        std::fs::create_dir_all(&src).unwrap();
        crate::watchset::refuse::refuse(&src);
        let (watch, _told) = told_raw();
        let heard = std::cell::RefCell::new(Vec::new());

        let ticket = watch.ticket();
        watch
            .set_from_saying(
                "main",
                ticket,
                vec![(folder("src"), src.clone())],
                vec![folder("later")],
                |_, list: FilesUnwatched| heard.borrow_mut().push(list),
            )
            .unwrap();

        assert_eq!(
            *heard.borrow(),
            [FilesUnwatched {
                folders: vec![folder("later"), folder("src")],
                refused: vec![folder("src")],
            }]
        );
        crate::watchset::refuse::allow(&src);
    }

    fn watched_branch(piece: &str) -> WatchedBranch {
        WatchedBranch {
            plane: serde_json::from_value(serde_json::json!("/plane")).unwrap(),
            workspace: "alpha".to_string(),
            repo: "thing".to_string(),
            piece: Some(piece.to_string()),
        }
    }

    /// #1745: every open folder of a branch the branch watch does not listen to yet is said
    /// with the folder watch's own list, and stays said across this watch's sets, so neither
    /// list replaces the other's in the window; an older branch-watch set's list never replaces
    /// a newer one's, and the window hears the list without the branch once it is listened to.
    #[test]
    fn a_branch_the_branch_watch_does_not_listen_to_is_said_with_its_open_folders() {
        let dir = tempfile::tempdir().unwrap();
        let top = std::fs::canonicalize(dir.path()).unwrap();
        let (watch, _told) = told_raw();
        let said = Lists::default();
        let mut other = folder("lib");
        other.piece = Some("other".to_string());
        let open = || {
            vec![
                (folder(""), top.join("piece")),
                (folder("src"), top.join("piece/src")),
                (other.clone(), top.join("other/lib")),
            ]
        };
        let first = watch.ticket();
        watch
            .set_from_saying("main", first, open(), Vec::new(), saying(&said))
            .unwrap();
        assert_eq!(*said.borrow(), [("main".to_string(), Vec::new())]);

        said.borrow_mut().clear();
        watch.branches_unlistened("main", 2, vec![watched_branch("piece")], saying(&said));
        let piece_open = vec![folder(""), folder("src")];
        assert_eq!(*said.borrow(), [("main".to_string(), piece_open.clone())]);

        said.borrow_mut().clear();
        let again = watch.ticket();
        watch
            .set_from_saying("main", again, open(), Vec::new(), saying(&said))
            .unwrap();
        assert_eq!(*said.borrow(), [("main".to_string(), piece_open.clone())]);

        said.borrow_mut().clear();
        watch.branches_unlistened("main", 1, Vec::new(), saying(&said));
        watch.branches_unlistened("main", 2, vec![watched_branch("piece")], saying(&said));
        assert!(said.borrow().is_empty(), "{:?}", said.borrow());

        watch.branches_unlistened("main", 2, Vec::new(), saying(&said));
        assert_eq!(*said.borrow(), [("main".to_string(), Vec::new())]);
    }

    /// #1160: a folder two windows have open, watched at last on one window's set, is said to
    /// the other window too: its list changed, though it asked for nothing.
    #[test]
    fn a_shared_folder_watched_at_last_is_said_to_every_window_that_has_it_open() {
        let dir = tempfile::tempdir().unwrap();
        let src = std::fs::canonicalize(dir.path()).unwrap().join("src");
        std::fs::create_dir_all(&src).unwrap();
        crate::watchset::refuse::refuse(&src);
        let (watch, _told) = told_raw();
        let said = Lists::default();
        let open = || vec![(folder("src"), src.clone())];
        for window in ["main", "other"] {
            let ticket = watch.ticket();
            watch
                .set_from_saying(window, ticket, open(), Vec::new(), saying(&said))
                .unwrap();
        }
        assert!(
            said.borrow()
                .iter()
                .all(|(_, list)| list == &[folder("src")])
        );

        crate::watchset::refuse::allow(&src);
        said.borrow_mut().clear();
        let ticket = watch.ticket();
        watch
            .set_from_saying("main", ticket, open(), Vec::new(), saying(&said))
            .unwrap();

        let mut heard = said.borrow().clone();
        heard.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(
            heard,
            [
                ("main".to_string(), Vec::new()),
                ("other".to_string(), Vec::new())
            ]
        );
    }

    /// #1160: a folder one window has open, watched at last because another window closed and
    /// gave its watches back, is said to the window that has it open at once, not at its next
    /// set.
    #[test]
    fn a_folder_freed_by_a_closing_window_is_said_to_the_others_at_once() {
        let dir = tempfile::tempdir().unwrap();
        let top = std::fs::canonicalize(dir.path()).unwrap();
        let (gone, kept) = (top.join("gone"), top.join("kept"));
        std::fs::create_dir_all(&gone).unwrap();
        std::fs::create_dir_all(&kept).unwrap();
        crate::watchset::refuse::refuse(&kept);
        let (watch, _told) = told_raw();
        let said = Lists::default();
        let ticket = watch.ticket();
        watch
            .set_from_saying(
                "closing",
                ticket,
                vec![(folder("gone"), gone)],
                Vec::new(),
                saying(&said),
            )
            .unwrap();
        let ticket = watch.ticket();
        watch
            .set_from_saying(
                "other",
                ticket,
                vec![(folder("kept"), kept.clone())],
                Vec::new(),
                saying(&said),
            )
            .unwrap();
        assert_eq!(
            said.borrow().last(),
            Some(&("other".to_string(), vec![folder("kept")]))
        );

        crate::watchset::refuse::allow(&kept);
        said.borrow_mut().clear();
        watch.forget_saying("closing", saying(&said));

        assert_eq!(*said.borrow(), [("other".to_string(), Vec::new())]);
        assert_eq!(crate::watchset::raw::watched(&kept), 1);
    }

    /// A watch on [`Raw`] retrying refused folders by `retry`, whose `said` lists reach the
    /// receiver.
    fn retrying(retry: Retry) -> (FileWatch<Raw>, mpsc::Receiver<(String, Vec<BranchFolder>)>) {
        let (tx, said) = mpsc::channel();
        let tx = Mutex::new(tx);
        let watch = FileWatch::<Raw>::with_config(
            untold(),
            Arc::new(move |window: &str, list: FilesUnwatched| {
                let _ = tx.lock().unwrap().send((window.to_string(), list.folders));
            }),
            notify::Config::default(),
        )
        .retrying_by(retry);
        (watch, said)
    }

    /// Plain folders `names` made under a directory of the test's own, each refused by the
    /// platform until the test allows it.
    fn refused_folders(top: &Path, names: &[&str]) -> Vec<(BranchFolder, PathBuf)> {
        names
            .iter()
            .map(|name| {
                let dir = top.join(name);
                std::fs::create_dir_all(&dir).unwrap();
                crate::watchset::refuse::refuse(&dir);
                (folder(name), dir)
            })
            .collect()
    }

    const SOON: Retry = Retry {
        first: Duration::from_millis(20),
        most: Duration::from_millis(40),
        at_most: 32,
    };

    /// #1160: a folder the platform would not watch is tried again on a timer, though no window
    /// asks for a set; once it is watched its window hears its list without it, and the retry
    /// ends, since nothing is refused any more.
    #[test]
    fn a_refused_folder_is_retried_on_a_timer_and_its_window_is_said_its_list() {
        let dir = tempfile::tempdir().unwrap();
        let top = std::fs::canonicalize(dir.path()).unwrap();
        let open = refused_folders(&top, &["src"]);
        let (watch, said) = retrying(SOON);
        let ticket = watch.ticket();
        watch
            .set_from("main", ticket, open.clone(), Vec::new())
            .unwrap();

        crate::watchset::refuse::allow(&open[0].1);

        assert_eq!(
            said.recv_timeout(PATIENCE).expect("said on the timer"),
            ("main".to_string(), Vec::new())
        );
        assert_eq!(crate::watchset::raw::watched(&open[0].1), 1);
        assert!(!watch.inner.lock().unwrap().retrying, "the retry ended");
    }

    /// #1160: a try asks the platform for at most `at_most` refused folders, so a platform out
    /// of watches is not asked for every one of thousands at once: the window's list shrinks by
    /// one folder a try.
    #[test]
    fn a_retry_tries_at_most_its_cap_of_refused_folders_at_once() {
        let dir = tempfile::tempdir().unwrap();
        let top = std::fs::canonicalize(dir.path()).unwrap();
        let open = refused_folders(&top, &["a", "b", "c"]);
        let (watch, said) = retrying(Retry { at_most: 1, ..SOON });
        let ticket = watch.ticket();
        watch
            .set_from("main", ticket, open.clone(), Vec::new())
            .unwrap();

        for (_, dir) in &open {
            crate::watchset::refuse::allow(dir);
        }

        let sizes: Vec<usize> = (0..3)
            .map(|_| said.recv_timeout(PATIENCE).expect("said each try").1.len())
            .collect();
        assert_eq!(sizes, [2, 1, 0]);
    }

    /// #1160: folders the platform keeps refusing never hold a retry's every try, so one behind
    /// them that the platform would watch now is still tried, and watched.
    #[test]
    fn a_folder_behind_ones_still_refused_is_still_retried() {
        let dir = tempfile::tempdir().unwrap();
        let top = std::fs::canonicalize(dir.path()).unwrap();
        let open = refused_folders(&top, &["a", "b", "c"]);
        let (watch, said) = retrying(Retry { at_most: 1, ..SOON });
        let ticket = watch.ticket();
        watch
            .set_from("main", ticket, open.clone(), Vec::new())
            .unwrap();

        crate::watchset::refuse::allow(&open[2].1);

        assert_eq!(
            said.recv_timeout(PATIENCE).expect("said once c is watched"),
            ("main".to_string(), vec![folder("a"), folder("b")])
        );
        assert_eq!(crate::watchset::raw::watched(&open[2].1), 1);
    }

    /// #1160: a refused folder that a link has taken the place of since, itself or a folder
    /// above it, is never tried again on the timer: a watch through it would follow the link
    /// out of the branch. Nothing else is left to try, so the retry ends.
    #[cfg(unix)]
    #[test]
    fn a_refused_folder_now_reached_through_a_link_is_never_retried() {
        let dir = tempfile::tempdir().unwrap();
        let top = std::fs::canonicalize(dir.path()).unwrap();
        let outside = top.join("outside");
        std::fs::create_dir_all(outside.join("sub")).unwrap();
        let open = refused_folders(&top, &["leaf", "above/sub"]);
        let (watch, said) = retrying(SOON);
        let ticket = watch.ticket();
        watch
            .set_from("main", ticket, open.clone(), Vec::new())
            .unwrap();

        std::fs::remove_dir(top.join("leaf")).unwrap();
        std::os::unix::fs::symlink(&outside, top.join("leaf")).unwrap();
        std::fs::remove_dir_all(top.join("above")).unwrap();
        std::os::unix::fs::symlink(&outside, top.join("above")).unwrap();
        for (_, dir) in &open {
            crate::watchset::refuse::allow(dir);
        }

        let started = Instant::now();
        while watch.inner.lock().unwrap().retrying {
            assert!(started.elapsed() < PATIENCE, "the retry never ended");
            std::thread::sleep(Duration::from_millis(10));
        }
        for (_, dir) in &open {
            assert_eq!(crate::watchset::raw::watched(dir), 0, "{}", dir.display());
        }
        assert!(
            said.try_recv().is_err(),
            "nothing was watched, so nothing is said"
        );
    }

    /// #1160: a folder resolved at one set and since taken the place of by a link, itself or a
    /// folder above it, is not watched at a later follow another window's set starts: one
    /// watched already is let go of, one the platform refused is not asked for, and the window
    /// that has it open hears it in its list.
    #[cfg(unix)]
    #[test]
    fn a_folder_a_link_took_the_place_of_is_not_watched_at_another_windows_set() {
        let dir = tempfile::tempdir().unwrap();
        let top = std::fs::canonicalize(dir.path()).unwrap();
        let outside = top.join("outside");
        std::fs::create_dir_all(outside.join("sub")).unwrap();
        let (leaf, sub, plain) = (top.join("leaf"), top.join("above/sub"), top.join("plain"));
        for made in [&leaf, &sub, &plain] {
            std::fs::create_dir_all(made).unwrap();
        }
        crate::watchset::refuse::refuse(&sub);
        let (watch, _told) = told_raw();
        let said = Lists::default();
        let ticket = watch.ticket();
        let open = vec![(folder("leaf"), leaf.clone()), (folder("sub"), sub.clone())];
        watch
            .set_from_saying("main", ticket, open, Vec::new(), saying(&said))
            .unwrap();
        assert!(watch.inner.lock().unwrap().watched.contains(&leaf));
        assert_eq!(*said.borrow(), [("main".to_string(), vec![folder("sub")])]);

        std::fs::remove_dir(&leaf).unwrap();
        std::os::unix::fs::symlink(&outside, &leaf).unwrap();
        std::fs::remove_dir_all(top.join("above")).unwrap();
        std::os::unix::fs::symlink(&outside, top.join("above")).unwrap();
        crate::watchset::refuse::allow(&sub);
        said.borrow_mut().clear();
        let ticket = watch.ticket();
        watch
            .set_from_saying(
                "other",
                ticket,
                vec![(folder("plain"), plain.clone())],
                Vec::new(),
                saying(&said),
            )
            .unwrap();

        let inner = watch.inner.lock().unwrap();
        assert!(
            !inner.watched.contains(&leaf),
            "a link's folder is let go of"
        );
        assert!(!inner.watched.contains(&sub), "a folder below a link");
        assert!(inner.watched.contains(&plain));
        drop(inner);
        assert_eq!(crate::watchset::raw::watched(&sub), 0);
        assert!(
            said.borrow()
                .contains(&("main".to_string(), vec![folder("leaf"), folder("sub")])),
            "{:?}",
            said.borrow()
        );
    }

    /// #1160: a folder that is gone by the follow is not watched, and not said either: the
    /// window reads its parent again and finds it gone, as before.
    #[test]
    fn a_folder_gone_by_the_follow_is_not_watched_nor_said() {
        let dir = tempfile::tempdir().unwrap();
        let top = std::fs::canonicalize(dir.path()).unwrap();
        let gone = top.join("gone");
        let (watch, _told) = told_raw();
        let said = Lists::default();
        let ticket = watch.ticket();
        watch
            .set_from_saying(
                "main",
                ticket,
                vec![(folder("gone"), gone.clone())],
                Vec::new(),
                saying(&said),
            )
            .unwrap();

        assert_eq!(*said.borrow(), [("main".to_string(), Vec::new())]);
        assert_eq!(crate::watchset::raw::watched(&gone), 0);
    }

    /// #1160: a folder refused while the retry waits out a long backoff is tried again about
    /// `first` after, not after the wait the earlier folders' rounds have grown to.
    #[test]
    fn a_folder_refused_late_resets_the_retrys_backoff() {
        let dir = tempfile::tempdir().unwrap();
        let top = std::fs::canonicalize(dir.path()).unwrap();
        let kept = refused_folders(&top, &["kept"]);
        let (watch, said) = retrying(Retry {
            first: Duration::from_millis(5),
            most: Duration::from_secs(3600),
            at_most: 32,
        });
        let ticket = watch.ticket();
        watch.set_from("main", ticket, kept, Vec::new()).unwrap();
        // Round 9 waits 5 ms × 2⁹, more than 2.5 s, before its try.
        let started = Instant::now();
        while watch.inner.lock().unwrap().retry_round < 9 {
            assert!(started.elapsed() < PATIENCE * 2, "the retry never got far");
            std::thread::sleep(Duration::from_millis(5));
        }

        let late = refused_folders(&top, &["late"]);
        let ticket = watch.ticket();
        watch
            .set_from("other", ticket, late.clone(), Vec::new())
            .unwrap();
        crate::watchset::refuse::allow(&late[0].1);

        assert_eq!(
            said.recv_timeout(Duration::from_millis(1500))
                .expect("the late folder is tried soon"),
            ("other".to_string(), Vec::new())
        );
        assert_eq!(crate::watchset::raw::watched(&late[0].1), 1);
    }

    /// #1160: a platform that keeps refusing is asked less and less often: two seconds after
    /// the follow that refused, then twice as long each try, never more than a minute apart.
    #[test]
    fn a_retry_backs_off_to_a_minute_between_tries() {
        let waits: Vec<u64> = (0..8).map(|tries| RETRY.after(tries).as_secs()).collect();
        assert_eq!(waits, [2, 4, 8, 16, 32, 60, 60, 60]);
        assert_eq!(RETRY.after(u32::MAX), Duration::from_secs(60));
        assert_eq!(RETRY.at_most, 32);
    }

    /// #1160: the retry lets go of its thread once the watch is dropped, within a step of its
    /// sleep, not at its next try.
    #[test]
    fn a_dropped_watch_ends_its_retry() {
        let dir = tempfile::tempdir().unwrap();
        let top = std::fs::canonicalize(dir.path()).unwrap();
        let open = refused_folders(&top, &["src"]);
        let (watch, said) = retrying(Retry {
            first: Duration::from_secs(3600),
            ..SOON
        });
        let ticket = watch.ticket();
        watch.set_from("main", ticket, open, Vec::new()).unwrap();
        assert!(watch.inner.lock().unwrap().retrying);

        drop(watch);

        // The thread held the last `said`: it is gone once the thread is.
        assert_eq!(
            said.recv_timeout(PATIENCE),
            Err(mpsc::RecvTimeoutError::Disconnected)
        );
    }

    #[test]
    fn a_burst_that_is_everything_tells_every_open_folder() {
        // Past MOST_PATHS a burst is everything (`watchset`'s tests hold it to that), and
        // every open folder is read again rather than none.
        let src = PathBuf::from("/branch/src");
        let watch = FileWatch::<Raw>::with_config(untold(), unsaid(), notify::Config::default());
        watch.set("main", vec![(folder("src"), src)]).unwrap();
        let everything = Burst {
            everything: true,
            ..Burst::default()
        };
        assert_eq!(
            concerning(&everything, &watch.inner),
            [("main".to_string(), vec![folder("src")])]
        );
    }
}
