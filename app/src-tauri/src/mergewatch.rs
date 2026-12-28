// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The merge watch** (C2, #8155; design §4.1, §4.4, §4.5): the app runs the core's `Poller`.
//! One [`MergeWatch`] per forge account, because the Poller and the request budget are per
//! account, reads each watched repo's closed list (`Requests::recently_closed`) at the pace
//! the window's focus sets, and hands every answer, unread, to its one consumer (C3.1's).
//!
//! - **One watch per clone with branch folders** (R-210). A held project's sweeper tells each
//!   workspace's listing ([`MergeWatches::listed`]): a clone with a folder gains a watch, keyed by
//!   `(account, repo path)`, and one with none, or a project let go of, loses it. Two projects
//!   with the same repo share the one watch, as two projects on one account share one
//!   [`MergeWatch`] (R-209).
//! - **The loop** (R-213) asks `Poller::due_among(now, interval(focus, n, usage, now), …)`,
//!   which is `Poller::due` while a window is shown, and waits until its `next_due_among`
//!   through the shared clock's `wait_until_or`, woken by a change (a focus, a prompt, a watch
//!   added or forgotten, a task that starts or stops waiting) and never by a sleep (R-606). Each
//!   wake whose time came is tallied in the scope a test hands it (D25.3); the app hands none.
//! - **Hidden until told otherwise** (R-228, I-6): a watch starts hidden, and reads nothing
//!   while no window is shown, whatever the last focus said, but for the repos below. A focus
//!   that shows a window again prompts every watched repo, and so does a window coming back into
//!   view.
//! - **A repo a task waits on a request of is read whatever is shown** (#10650, D4.2;
//!   [`MergeWatches::waiting`]): its clone is watched though no folder of it is listed, from the
//!   launch that put the task back, and while hidden it is read at the slowest pace,
//!   [`poll::BACKGROUND`], by `Poller::due_among`, and no other repo is. The list is the one read
//!   an interval, however many tasks wait ([`crate::requestends`]).
//! - **Prompts** (R-214, R-215): a project opening, a Work view opening, the window shown and a
//!   merge made through purlis each read now; a push does not. Each repo's prompts are honoured
//!   at most once per [`purlis_core::sweep::Limits::prompt_floor`].
//! - **Fails closed**: a read that fails is handed on as the error it is, never as "nothing
//!   closed", and the repo's next read is asked whole again, so a restart or an error never
//!   reads as `Unchanged`.
//! - **Budget** (R-229, R-230): one request per repo per interval whatever its branches, every
//!   read background (`Caller::window()…background()`), so the account's meter holds it once the
//!   hour is spent and never a person's call. No search, no webhook, no per-branch read. A
//!   further read the consumer may make in a repo's round (GitHub's mergeability, #8855) is
//!   paced as one of the watch's own: the interval counts it as it counts a repo.
//!
//! It also holds each held project's RequestCache (R-222), which that project's sweeper answers
//! from, and which C3.1 tells what a changed list names.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use purlis_core::finished::RequestCache;
use purlis_core::forge::budget::{Time, Usage};
use purlis_core::forge::poll::{self, Focus, Poller, WatchKey};
use purlis_core::forge::pr::{Asking, Closed, Polled};
use purlis_core::forge::{Account, Caller, ForgeError};
use purlis_core::forklock::counting::Carried;
use purlis_core::sweep::ListedFolder;
use purlis_core::sweep::sweeper::Listing;

/// What one read of a closed list answered.
pub(crate) type Read = Result<Polled<Vec<Closed>>, ForgeError>;

/// **How the watch reads a closed list**, and the account's hour: the forge's backend in the
/// app ([`OfTheForge`]), a test's fake otherwise. `closed` is `Requests::recently_closed`.
pub(crate) trait Lists: Send + Sync {
    fn closed(&self, key: &WatchKey, caller: &Caller, asking: Asking) -> Read;
    fn usage(&self, account: &Account) -> Usage;
}

/// Who hears each read: one consumer for every watch, which C3.1 fills. It answers **the most
/// further forge reads the repo's next round may make** beyond its list (#8855: GitHub's one
/// mergeability read), which the watch paces as reads of its own.
pub(crate) type Hears = Arc<dyn Fn(&WatchKey, &Read) -> u32 + Send + Sync>;

/// Which repo of a clone a forge account reads it as: `None` where it has no forge or no
/// purlis sign-in on it, and is not watched.
pub(crate) type Resolves = Arc<dyn Fn(&CloneAt) -> Option<WatchKey> + Send + Sync>;

/// Whether any window is shown.
pub(crate) type Shown = Arc<dyn Fn() -> bool + Send + Sync>;

/// A clone of a held project: its plane, workspace and repo.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct CloneAt {
    pub plane: PathBuf,
    pub ws: String,
    pub repo: String,
}

/// **What the window says it shows** (R-228): `merge_watch_focus`'s argument.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, specta::Type)]
#[serde(rename_all = "lowercase")]
pub(crate) enum MergeFocus {
    /// A Work view is open.
    Work,
    /// The workspace is shown.
    Workspace,
    /// A window is shown, on something else.
    Elsewhere,
    /// Every window is hidden.
    Hidden,
}

impl MergeFocus {
    fn poll(self) -> Focus {
        match self {
            Self::Work => Focus::WorkView,
            Self::Workspace => Focus::Visible,
            Self::Elsewhere => Focus::Background,
            Self::Hidden => Focus::Hidden,
        }
    }
}

/// How the watches are built.
pub(crate) struct Parts {
    pub time: Arc<dyn Time>,
    pub lists: Arc<dyn Lists>,
    pub hears: Hears,
    pub resolves: Resolves,
    pub shown: Shown,
    pub floor: Duration,
    /// The scope each read and wake counts in: a test's; the app's is none (D25.3).
    pub counts: Option<Carried>,
}

/// **Every forge account's merge watch**, and each held project's RequestCache.
pub(crate) struct MergeWatches {
    parts: Arc<Parts>,
    inner: Mutex<Inner>,
    /// Whether a window was shown when a window's focus last changed: the app starts shown.
    shown: std::sync::atomic::AtomicBool,
}

#[derive(Default)]
struct Inner {
    focus: Option<Focus>,
    /// Each watched clone and the repo it reads as. A clone resolved to none is kept as `None`,
    /// so it is not asked again.
    clones: BTreeMap<CloneAt, Option<WatchKey>>,
    watches: BTreeMap<Account, MergeWatch>,
    caches: BTreeMap<PathBuf, Arc<RequestCache>>,
    /// Each watched clone's folders, as its project's last listing named them: what a changed
    /// list is matched against (C3.1).
    folders: BTreeMap<CloneAt, Vec<ListedFolder>>,
    /// Each held project's clones with a task waiting on a request ([`MergeWatches::waiting`]).
    waiting: BTreeMap<PathBuf, BTreeSet<CloneAt>>,
    /// The token of the sweeper that holds each plane now ([`MergeWatches::holding`]).
    holders: BTreeMap<PathBuf, u64>,
    /// The token the next hold gets.
    tokens: u64,
}

impl Inner {
    /// Whether a task waits on a request of clone `at`'s repo.
    fn waits_on(&self, at: &CloneAt) -> bool {
        self.waiting
            .get(&at.plane)
            .is_some_and(|clones| clones.contains(at))
    }

    /// Tells each account's watch which of its repos a task waits on a request of.
    fn tell_waiting(&self) {
        for (account, watch) in &self.watches {
            let keys: BTreeSet<WatchKey> = self
                .waiting
                .values()
                .flatten()
                .filter_map(|at| self.clones.get(at)?.clone())
                .filter(|key| key.account == *account)
                .collect();
            watch.waiting(keys);
        }
    }
}

fn lock<T>(held: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    held.lock().unwrap_or_else(PoisonError::into_inner)
}

impl MergeWatches {
    pub(crate) fn new(parts: Parts) -> Arc<MergeWatches> {
        Arc::new(MergeWatches {
            parts: Arc::new(parts),
            inner: Mutex::default(),
            shown: std::sync::atomic::AtomicBool::new(true),
        })
    }

    /// **The app's**: the forge's own backends, each clone resolved by its origin and the
    /// account signed in on its host, on the shared `time`, telling `hears` each read.
    pub(crate) fn for_the_app(time: Arc<dyn Time>, hears: Hears) -> Arc<MergeWatches> {
        Self::new(Parts {
            time,
            lists: Arc::new(OfTheForge),
            hears,
            resolves: Arc::new(resolved_by_origin),
            shown: Arc::new(|| crate::planewatch::windows().any_shown()),
            floor: purlis_core::sweep::Limits::default().prompt_floor,
            counts: None,
        })
    }

    /// The RequestCache of the project at `plane`, made on first ask.
    pub(crate) fn cache(&self, plane: &Path) -> Arc<RequestCache> {
        Arc::clone(
            lock(&self.inner)
                .caches
                .entry(plane.to_path_buf())
                .or_insert_with(|| Arc::new(RequestCache::new(Arc::clone(&self.parts.time)))),
        )
    }

    /// **A workspace's listing** (R-210): each of its clones with a branch folder is watched,
    /// and each with none is not. A clone newly watched is read at once: a project opening, or
    /// its first folder cut.
    pub(crate) fn listed(&self, plane: &Path, ws: &str, listing: &Listing) {
        let with_folders: BTreeSet<&str> = listing
            .folders
            .iter()
            .filter(|one| !one.gone)
            .map(|one| one.folder.repo.as_str())
            .collect();
        for repo in &listing.repos {
            let at = CloneAt {
                plane: plane.to_path_buf(),
                ws: ws.to_owned(),
                repo: repo.clone(),
            };
            if with_folders.contains(repo.as_str()) {
                let folders: Vec<ListedFolder> = listing
                    .folders
                    .iter()
                    .filter(|one| !one.gone && one.folder.repo == *repo)
                    .cloned()
                    .collect();
                lock(&self.inner).folders.insert(at.clone(), folders);
                self.watch_clone(at);
            } else {
                lock(&self.inner).folders.remove(&at);
                self.unwatch_unless(&at, Inner::waits_on);
            }
        }
    }

    /// **The clones of the project at `plane`, held under `token`, with a task waiting on a
    /// request** (#10650), in place of the ones it named before: each is watched, with a folder
    /// listed or none, and read while no window is shown. Nothing for a project let go of, or
    /// held again since under another token.
    pub(crate) fn waiting(&self, plane: &Path, token: u64, clones: BTreeSet<CloneAt>) {
        if !purlis_core::requestended::BUILT {
            return;
        }
        let before = {
            let mut inner = lock(&self.inner);
            if inner.holders.get(plane) != Some(&token) {
                return;
            }
            inner.waiting.insert(plane.to_path_buf(), clones.clone())
        };
        for at in &clones {
            self.watch_clone(at.clone());
        }
        // One whose project was let go of meanwhile is watched for nobody.
        for at in before.iter().flatten().chain(&clones) {
            self.unwatch_unless(at, |inner, at| {
                inner.waits_on(at) || inner.folders.contains_key(at)
            });
        }
        lock(&self.inner).tell_waiting();
    }

    /// **The folders of clone `repo` of `ws` in the project at `plane` that are on `branch`**,
    /// as its sweeper's last listing named them (#9505): what a Push hands a fresh read of.
    pub(crate) fn folders_on(
        &self,
        plane: &Path,
        ws: &str,
        repo: &str,
        branch: &str,
    ) -> Vec<purlis_core::sweep::Folder> {
        let at = CloneAt {
            plane: plane.to_path_buf(),
            ws: ws.to_owned(),
            repo: repo.to_owned(),
        };
        lock(&self.inner)
            .folders
            .get(&at)
            .map(|listed| {
                listed
                    .iter()
                    .filter(|one| !one.gone && one.branch.as_deref() == Some(branch))
                    .map(|one| one.folder.clone())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Watch clone `at`, where it resolves to an account's repo.
    pub(crate) fn watch_clone(&self, at: CloneAt) {
        let mut inner = lock(&self.inner);
        if inner.clones.contains_key(&at) {
            return;
        }
        drop(inner);
        // Asked outside the lock: it reads the clone's origin.
        let key = (self.parts.resolves)(&at);
        inner = lock(&self.inner);
        if let Some(key) = &key {
            let cache = Arc::clone(
                inner
                    .caches
                    .entry(at.plane.clone())
                    .or_insert_with(|| Arc::new(RequestCache::new(Arc::clone(&self.parts.time)))),
            );
            cache.bind(
                &at.ws,
                &at.repo,
                key.account.kind,
                &key.account.host,
                &key.path,
            );
            let focus = inner.focus.unwrap_or(Focus::Hidden);
            let parts = Arc::clone(&self.parts);
            match inner.watches.get(&key.account) {
                Some(watch) => watch.watch(key.clone()),
                None => {
                    // Its first repo is in its Poller before its thread starts.
                    let watch = MergeWatch::start(key.clone(), parts, focus);
                    inner.watches.insert(key.account.clone(), watch);
                }
            }
        }
        inner.clones.insert(at, key);
        inner.tell_waiting();
    }

    /// Watch clone `at` no more. Its repo stays watched while another clone reads it.
    pub(crate) fn unwatch_clone(&self, at: &CloneAt) {
        self.unwatch_unless(at, |_, _| false);
    }

    /// [`Self::unwatch_clone`], unless `kept` says it is watched still.
    fn unwatch_unless(&self, at: &CloneAt, kept: impl Fn(&Inner, &CloneAt) -> bool) {
        let mut inner = lock(&self.inner);
        if kept(&inner, at) {
            return;
        }
        inner.folders.remove(at);
        let Some(Some(key)) = inner.clones.remove(at) else {
            return;
        };
        if let Some(cache) = inner.caches.get(&at.plane) {
            cache.unbind(&at.ws, &at.repo);
        }
        let still = inner.clones.values().flatten().any(|other| *other == key);
        if still {
            return;
        }
        let empty = inner
            .watches
            .get(&key.account)
            .is_some_and(|watch| watch.forget(&key));
        if empty {
            let gone = inner.watches.remove(&key.account);
            drop(inner);
            // Told to stop outside the lock; its thread is not joined (see `MergeWatch`).
            drop(gone);
        }
    }

    /// **The project at `plane` is held by a sweeper**: answers the token
    /// [`MergeWatches::let_go`] names this hold by, so the end of an older sweeper of the same
    /// plane lets go of nothing a newer one holds.
    pub(crate) fn holding(&self, plane: &Path) -> u64 {
        let mut inner = lock(&self.inner);
        inner.tokens = inner.tokens.wrapping_add(1);
        let token = inner.tokens;
        inner.holders.insert(plane.to_path_buf(), token);
        // What waits in it is this hold's to say.
        inner.waiting.remove(plane);
        inner.tell_waiting();
        token
    }

    /// **The project at `plane`, held under `token`, is let go of**: none of its clones is
    /// watched, and its cache goes. Where a newer sweeper holds the plane, the project held
    /// again before this one's sweeper ended, nothing is let go: its cache and clones are that
    /// sweeper's now.
    pub(crate) fn let_go(&self, plane: &Path, token: u64) {
        let mut inner = lock(&self.inner);
        if inner
            .holders
            .get(plane)
            .is_some_and(|holder| *holder != token)
        {
            return;
        }
        inner.holders.remove(plane);
        inner.waiting.remove(plane);
        inner.tell_waiting();
        let clones: Vec<CloneAt> = inner
            .clones
            .keys()
            .filter(|at| at.plane == plane)
            .cloned()
            .collect();
        inner.caches.remove(plane);
        drop(inner);
        for at in clones {
            self.unwatch_clone(&at);
        }
    }

    /// **The repo clone `at` is read as** on its forge; `None` where it is not watched, or has
    /// no forge or sign-in.
    pub(crate) fn key_of(&self, at: &CloneAt) -> Option<WatchKey> {
        lock(&self.inner).clones.get(at).cloned().flatten()
    }

    /// **Every watched clone that reads as `key`**, with its folders as its project's last
    /// listing named them (C3.1): what a changed list of `key`'s repo is matched against.
    pub(crate) fn clones_of(&self, key: &WatchKey) -> Vec<(CloneAt, Vec<ListedFolder>)> {
        let inner = lock(&self.inner);
        inner
            .clones
            .iter()
            .filter(|(_, read_as)| read_as.as_ref() == Some(key))
            .map(|(at, _)| {
                (
                    at.clone(),
                    inner.folders.get(at).cloned().unwrap_or_default(),
                )
            })
            .collect()
    }

    /// **The window's focus** (R-228): takes effect at once. Showing a window after a hidden
    /// spell, and opening a Work view, prompts every watched repo.
    pub(crate) fn focus(&self, focus: MergeFocus) {
        let focus = focus.poll();
        let mut inner = lock(&self.inner);
        let was = inner.focus.replace(focus).unwrap_or(Focus::Hidden);
        // Showing prompts one read, and so does a Work view opening; a focus told again does not.
        let prompt = focus != was
            && focus != Focus::Hidden
            && (was == Focus::Hidden || focus == Focus::WorkView);
        let watches: Vec<Arc<Shared>> = inner.watches.values().map(|w| w.shared()).collect();
        drop(inner);
        for watch in watches {
            watch.focused(focus, prompt);
        }
    }

    /// **A window's focus changed** (R-214): when a window is shown again after none was,
    /// every watched repo is read now. Focus moving between windows, or back from another app,
    /// reads nothing, so the tier's pace holds.
    pub(crate) fn window_focused(&self) {
        let shown = (self.parts.shown)();
        let was = self.shown.swap(shown, std::sync::atomic::Ordering::SeqCst);
        if shown && !was {
            self.prompt_where(|_| true);
        }
    }

    /// **A merge purlis made, or a project opening** (R-214): clone `at`'s repo is read now.
    pub(crate) fn prompt(&self, at: &CloneAt) {
        let key = lock(&self.inner).clones.get(at).cloned().flatten();
        if let Some(key) = key {
            self.prompt_where(|one| *one == key);
        }
    }

    /// **A merge purlis made on the forge** (a held merge the person pressed, R-214): every
    /// watch of the repo at `path` is read now.
    pub(crate) fn prompt_repo(&self, path: &str) {
        self.prompt_where(|one| one.path.eq_ignore_ascii_case(path));
    }

    fn prompt_where(&self, which: impl Fn(&WatchKey) -> bool) {
        let watches: Vec<Arc<Shared>> = lock(&self.inner)
            .watches
            .values()
            .map(MergeWatch::shared)
            .collect();
        for watch in watches {
            watch.prompt_where(&which);
        }
    }

    /// The accounts watched, and each one's repos, for a test.
    #[cfg(test)]
    pub(crate) fn watched(&self) -> BTreeMap<Account, Vec<String>> {
        lock(&self.inner)
            .watches
            .iter()
            .map(|(account, watch)| {
                let shared = watch.shared();
                let state = lock(&shared.state);
                let paths = state.poller.keys().map(|key| key.path.clone()).collect();
                (account.clone(), paths)
            })
            .collect()
    }
}

/// **One forge account's merge watch**: its Poller and its thread, told to stop when dropped.
/// The thread is not joined: a drop comes on a sweep's thread when a project's last folder of a
/// repo goes, and must not wait out a forge read. A read under way is made and handed on, and
/// the loop ends at its next turn, reading nothing more.
struct MergeWatch {
    shared: Arc<Shared>,
}

struct Shared {
    account: Account,
    parts: Arc<Parts>,
    state: Mutex<State>,
}

struct State {
    poller: Poller,
    focus: Focus,
    stopped: bool,
    /// Moved by every change the loop must see: it ends a wait.
    changes: u64,
    /// The repos read at least once in this watch's life: the others are read whole.
    read: BTreeSet<WatchKey>,
    /// **The further reads each repo's next round may make**, as its consumer last answered
    /// (#8855): paced as reads of the watch's own, so they and the lists stay in the hour.
    also: BTreeMap<WatchKey, u32>,
    /// The repos a task waits on a request of: the ones read while no window is shown.
    waiting: BTreeSet<WatchKey>,
}

impl MergeWatch {
    /// Starts the watch of `first`'s account, reading `first` at once.
    fn start(first: WatchKey, parts: Arc<Parts>, focus: Focus) -> MergeWatch {
        let mut poller = Poller::new(parts.floor);
        if let Some(call) = Self::call_of(&first) {
            poller.watch(first.clone(), call);
            poller.prompt(&first, parts.time.monotonic() / 1_000);
        }
        let shared = Arc::new(Shared {
            account: first.account.clone(),
            state: Mutex::new(State {
                poller,
                focus,
                stopped: false,
                changes: 0,
                read: BTreeSet::new(),
                also: BTreeMap::new(),
                waiting: BTreeSet::new(),
            }),
            parts,
        });
        let started = {
            let shared = Arc::clone(&shared);
            std::thread::Builder::new()
                .name("purlis-merge-watch".into())
                .spawn(move || watching(&shared))
        };
        if let Err(why) = started {
            // Nothing is read: no merge is learned by the watch, and every folder stays.
            tracing::warn!("purlis: a merge watch did not start ({why}); nothing is read");
        }
        MergeWatch { shared }
    }

    fn shared(&self) -> Arc<Shared> {
        Arc::clone(&self.shared)
    }

    /// Watch `key`'s closed list, read at once.
    fn watch(&self, key: WatchKey) {
        let Some(call) = Self::call_of(&key) else {
            return;
        };
        self.shared.changed(|state, now| {
            state.poller.watch(key.clone(), call);
            state.poller.prompt(&key, now);
        });
    }

    /// A task waits on a request of each of `keys`, and of no other repo.
    fn waiting(&self, keys: BTreeSet<WatchKey>) {
        if lock(&self.shared.state).waiting != keys {
            self.shared.changed(|state, _| state.waiting = keys);
        }
    }

    /// The closed-list read of `key`'s repo, with no time: its ETag key holds still, so a `304`
    /// can answer it.
    fn call_of(key: &WatchKey) -> Option<purlis_core::forge::transport::Call> {
        purlis_core::forge::closed::call(key.account.kind, &key.path, None)
            .inspect_err(|why| tracing::warn!("purlis: a repo's merges are not watched: {why}"))
            .ok()
    }

    /// Watch `key` no more. Answers whether nothing is left to watch.
    fn forget(&self, key: &WatchKey) -> bool {
        let mut empty = false;
        self.shared.changed(|state, _| {
            state.poller.forget(key);
            state.read.remove(key);
            state.also.remove(key);
            empty = state.poller.is_empty();
        });
        empty
    }
}

impl Drop for MergeWatch {
    fn drop(&mut self) {
        self.shared.changed(|state, _| state.stopped = true);
    }
}

impl Shared {
    /// Seconds on the monotonic clock: what the Poller is asked in.
    fn now(&self) -> u64 {
        self.parts.time.monotonic() / 1_000
    }

    /// Makes `change` under the lock, then wakes the loop. The clock is woken outside the lock,
    /// since a waiting loop asks its `stopped` under the clock's own.
    fn changed(&self, change: impl FnOnce(&mut State, u64)) {
        let now = self.now();
        {
            let mut state = lock(&self.state);
            change(&mut state, now);
            state.changes = state.changes.wrapping_add(1);
        }
        self.parts.time.wake();
    }

    fn focused(&self, focus: Focus, prompt: bool) {
        self.changed(|state, now| {
            state.focus = focus;
            if prompt {
                let keys: Vec<WatchKey> = state.poller.keys().cloned().collect();
                for key in keys {
                    state.poller.prompt(&key, now);
                }
            }
        });
    }

    fn prompt_where(&self, which: &dyn Fn(&WatchKey) -> bool) {
        self.changed(|state, now| {
            let keys: Vec<WatchKey> = state.poller.keys().filter(|k| which(k)).cloned().collect();
            for key in keys {
                state.poller.prompt(&key, now);
            }
        });
    }
}

/// **The loop** of one account's watch (R-213).
fn watching(shared: &Shared) {
    let parts = &*shared.parts;
    let enter = |work: &mut dyn FnMut()| match &parts.counts {
        Some(counts) => counts.enter(work),
        None => work(),
    };
    loop {
        let shown = (parts.shown)();
        // Read before the lock: the meter may read a file, and a focus or prompt must not wait.
        let usage = parts.lists.usage(&shared.account);
        let (due, next, seen) =
            {
                let mut state = lock(&shared.state);
                if state.stopped {
                    return;
                }
                // No window shown is hidden, whatever the window last said (I-6). Hidden, only a
                // repo a task waits on a request of is read, at the slowest pace (#10650).
                let hidden = !shown || state.focus == Focus::Hidden;
                let waiting = hidden.then(|| state.waiting.clone());
                let focus = match &waiting {
                    None => state.focus,
                    Some(waiting) if waiting.is_empty() => Focus::Hidden,
                    Some(_) => Focus::Background,
                };
                let among = |key: &WatchKey| waiting.as_ref().is_none_or(|keys| keys.contains(key));
                let wall = parts.time.wall() / 1_000;
                let now = shared.now();
                // Each repo's list, and each further read its round may make (#8855).
                let lists = state.poller.keys().filter(|key| among(key)).count();
                let reads = state.also.iter().filter(|(key, _)| among(key)).fold(
                    lists,
                    |reads, (_, also)| {
                        reads.saturating_add(usize::try_from(*also).unwrap_or(usize::MAX))
                    },
                );
                let every = poll::interval(focus, reads, &usage, wall);
                let due = state.poller.due_among(now, every, &among);
                let due: Vec<(WatchKey, Asking)> = due
                    .into_iter()
                    .map(|(key, _)| {
                        let asking = if state.read.contains(&key) {
                            Asking::IfChanged
                        } else {
                            Asking::Whole
                        };
                        (key, asking)
                    })
                    .collect();
                let next = state.poller.next_due_among(now, every, &among);
                (due, next, state.changes)
            };
        for (key, asking) in due {
            // Every poll read is background: the meter holds it once the hour is spent (R-229).
            let caller = Caller::window()
                .as_account(key.account.clone())
                .background();
            let mut read = Err(ForgeError::new("the read was not made".to_owned()));
            enter(&mut || read = parts.lists.closed(&key, &caller, asking));
            {
                let mut state = lock(&shared.state);
                if state.stopped {
                    // Let go of while it read: nobody is told.
                    return;
                }
                if !state.poller.keys().any(|one| *one == key) {
                    // Forgotten while it read: neither kept as read nor told.
                    continue;
                }
                if read.is_ok() {
                    state.read.insert(key.clone());
                } else {
                    // Asked whole again: an error is never "unchanged since".
                    state.read.remove(&key);
                }
            }
            let also = (parts.hears)(&key, &read);
            let mut state = lock(&shared.state);
            if state.poller.keys().any(|one| *one == key) {
                state.also.insert(key, also);
            }
        }
        let at = next.map_or(u64::MAX, |secs| secs.saturating_mul(1_000));
        if at <= parts.time.monotonic() {
            continue;
        }
        let came = parts.time.wait_until_or(at, &|| {
            let state = lock(&shared.state);
            state.stopped || state.changes != seen
        });
        if came {
            enter(&mut purlis_core::forklock::counting::note_a_wakeup);
        }
    }
}

/// **The forge's own closed lists** and each account's hour as its meter keeps it.
struct OfTheForge;

impl Lists for OfTheForge {
    fn closed(&self, key: &WatchKey, caller: &Caller, asking: Asking) -> Read {
        let forge = purlis_core::forge::Forge {
            kind: key.account.kind,
            host: key.account.host.clone(),
        };
        forge.backend().recently_closed(caller, &key.path, asking)
    }

    fn usage(&self, account: &Account) -> Usage {
        // With no config home there is no meter kept: the resolver's own still admits each read.
        purlis_core::machine::config_root().map_or_else(Usage::default, |root| {
            purlis_core::forge::budget::Meter::kept_in(
                &root,
                account,
                Arc::new(purlis_core::forge::budget::SystemClock::new()),
            )
            .usage()
        })
    }
}

/// **Clone `at`'s repo, by its origin**, read as the first account signed in on its forge's
/// host, as a window call that names none is. None where it has no forge or no sign-in there.
fn resolved_by_origin(at: &CloneAt) -> Option<WatchKey> {
    let repo = purlis_core::finished::repo_of(&at.plane, &at.ws, &at.repo)
        .inspect_err(|why| {
            tracing::info!(
                "purlis: a clone's merges are not watched, as its forge is not known: {why}"
            );
        })
        .ok()?;
    let Some(accounts) = purlis_core::forge::signin::accounts() else {
        tracing::info!("purlis: a clone's merges are not watched, as no sign-in could be read");
        return None;
    };
    let account = accounts.into_iter().find(|one| {
        one.kind == repo.forge.kind
            && one.host.eq_ignore_ascii_case(&repo.forge.host)
            && one.state == purlis_core::forge::accounts::State::SignedIn
    })?;
    Some(WatchKey {
        account: Account {
            kind: account.kind,
            host: account.host,
            login: account.login,
        },
        path: repo.path,
    })
}

/// The app's merge watches, once its setup made them.
static APP: std::sync::OnceLock<Arc<MergeWatches>> = std::sync::OnceLock::new();

/// Makes `watches` the app's: what a merge purlis made and a window shown prompt.
pub(crate) fn hold_for_the_app(watches: &Arc<MergeWatches>) {
    let _ = APP.set(Arc::clone(watches));
}

/// The app's merge watches; `None` before its setup, and in a test that made none.
pub(crate) fn app() -> Option<&'static Arc<MergeWatches>> {
    APP.get()
}

/// **`merge_watch_focus`** (R-228, a `Model` command of R-315's): the window says what it
/// shows, and every merge watch takes it at once.
#[tauri::command]
#[specta::specta]
pub(crate) async fn merge_watch_focus(
    watches: tauri::State<'_, Arc<MergeWatches>>,
    focus: MergeFocus,
) -> Result<(), String> {
    let watches = Arc::clone(&watches);
    crate::answer("merge_watch_focus", "telling the merge watch", move || {
        watches.focus(focus);
        Ok(())
    })
    .await
}

#[cfg(test)]
pub(crate) mod tests;
