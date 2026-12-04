// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A newly merged request makes its folders due** (C3.1, #8166; design §4.2 steps 1-4): the
//! merge watch's one consumer ([`crate::mergewatch::Hears`]). On each changed closed list:
//!
//! 1. **Only what is new** (R-216): an own entry newer than the repo's watermark, or at its
//!    second and not yet handled ([`purlis_core::sweep::merges`]). Each folder of a held project whose branch is exactly a
//!    new entry's head ref is **due**, and its RequestCache answer is dropped. The list entry is
//!    never kept as the folder's answer: it says neither that the request merged nor that it is
//!    the branch's newest.
//! 2. **One fetch** (R-217): the clone's `origin`, which the watch reads the list of and the base
//!    tracks, is fetched once with `fetch_remote`, never per branch, so the finished test sees
//!    the merge commit. A failed fetch is counted, and its folders stay due: the repo's reads
//!    fetch for them again once a backoff is out, `Limits::merge_fetch_retry` doubling to
//!    `Limits::merge_fetch_retry_cap`.
//! 3. **One trigger** (R-218): once fetched, each project's due folders are handed to its
//!    sweeper as one `PrMergeSeen`, scoped to them. Where several requests are handed at once
//!    it carries the smallest of their numbers: the run reads every folder its scope names.
//!    That run is fresh, so its finished test asks `by_head` for those branches
//!    ([`MergesSeen::asks`]), each as background, as the watch's own reads are.
//! 4. **Due until answered** (design §4.2 step 5, as far as C3.1 goes): a folder handed on stays
//!    due until the cache its sweeper's runs read holds an answer for its branch, and is handed
//!    on again at the repo's next read. A trigger merged into a cache-only run asks nothing.
//!
//! 5. **How the open requests merge** (#8855): on GitHub, one read a round at most, for every
//!    open request the RequestCache keeps of the repo ([`MergesSeen::merging`]).
//!
//! **Making a folder due removes nothing** (R-221). The sweeper's judge decides, and only
//! `merged::holding`'s whole-commit check and ancestry test on the local tip reach
//! `InMergedRequest`: a spoofed or stale entry finishes nothing.
//!
//! The forge's text (a head ref) is untrusted: it is matched by exact ref and logged only
//! through `one_line`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, Weak};

use purlis_core::finished::{Request, RequestCache};
use purlis_core::forge::budget::Time;
use purlis_core::forge::poll::WatchKey;
use purlis_core::forge::pr::Polled;
use purlis_core::forge::{Caller, ForgeError};
use purlis_core::sweep::merges::Watermark;
use purlis_core::sweep::{Folder, Limits, Scope, Trigger};

use crate::mergewatch::{CloneAt, Hears, MergeWatches, Read};

/// **How a branch's newest request is asked** (`by_head`): the forge's backend in the app
/// ([`OfTheForge`]), a test's fake otherwise.
pub(crate) trait Heads: Send + Sync {
    fn newest(
        &self,
        key: &WatchKey,
        caller: &Caller,
        branch: &str,
    ) -> Result<Option<purlis_core::forge::pr::Request>, ForgeError>;

    /// **How each open request of `key`'s repo merges**, in one read (#8855): the forge's
    /// `open_mergeability`.
    fn mergeability(
        &self,
        key: &WatchKey,
        caller: &Caller,
    ) -> Result<Vec<(u64, purlis_core::forge::pr::Mergeable)>, ForgeError>;
}

/// How a clone's `origin` is fetched: `fetch_remote` in the app.
pub(crate) type Fetches = Arc<dyn Fn(&CloneAt) -> Result<(), String> + Send + Sync>;

/// How a project's sweeper is handed a trigger.
pub(crate) type Hand = Arc<dyn Fn(Trigger, Scope) + Send + Sync>;

/// A fresh run's ask of the forge: [`purlis_core::sweep::sweeper::Real::ask`].
pub(crate) use purlis_core::sweep::sweeper::Asks;

/// **The merge watch's consumer**: what a changed list makes due, the fetch and the trigger.
pub(crate) struct MergesSeen {
    heads: Arc<dyn Heads>,
    fetches: Fetches,
    /// The shared clock a failing fetch's next try is read on.
    time: Arc<dyn Time>,
    limits: Limits,
    watches: OnceLock<Weak<MergeWatches>>,
    state: Mutex<State>,
}

/// **A held project's sweeper**, as registered: its token, its hand, and the RequestCache
/// its runs read, the one a match forgets in and a handed folder's answer is looked for in.
struct Handing {
    token: u64,
    hand: Hand,
    cache: Arc<RequestCache>,
}

/// **When a clone whose fetch failed is fetched again**: `at`, on the shared clock's monotonic
/// milliseconds, and the wait that led there, doubled at each failure up to
/// [`purlis_core::sweep::Limits::merge_fetch_retry_cap`].
#[derive(Debug, Clone, Copy)]
struct Backoff {
    at: u64,
    wait: std::time::Duration,
}

/// A due folder: the request it was matched to, and its branch.
type Due = BTreeMap<Folder, (u64, String)>;

#[derive(Default)]
struct State {
    /// Each repo's watermark, in memory until C3.2 stores it.
    marks: BTreeMap<WatchKey, Watermark>,
    /// Each clone's due folders, until its fetch is made.
    due: BTreeMap<CloneAt, Due>,
    /// **Each clone's folders handed on**, due still until a fresh run kept a forge answer for
    /// the branch: a `PrMergeSeen` merged into a cache-only run asks nothing, so the next read
    /// of the repo hands them on again (design §4.2 step 5's retry, at the Poller's pace).
    asking: BTreeMap<CloneAt, Due>,
    /// Fetches that failed, counted in the merge watch (R-217).
    fetch_failures: u64,
    /// **The clones whose last fetch failed**, and when each is fetched again (R-217): a read
    /// before then fetches nothing, and its folders stay due. Each is warned of once until a
    /// fetch is made.
    failing: BTreeMap<CloneAt, Backoff>,
    /// Each held project's sweeper, by its plane, with the token it was registered under.
    hands: BTreeMap<PathBuf, Handing>,
    /// The token the next registration gets.
    tokens: u64,
    /// Every trigger handed, for a test: to which project, and what.
    #[cfg(test)]
    handed: Vec<(PathBuf, Trigger, Scope)>,
}

fn lock<T>(held: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    held.lock().unwrap_or_else(PoisonError::into_inner)
}

impl MergesSeen {
    /// `limits` are the sweepers': a failing fetch waits by their `merge_fetch_retry`.
    pub(crate) fn new(
        heads: Arc<dyn Heads>,
        fetches: Fetches,
        time: Arc<dyn Time>,
        limits: Limits,
    ) -> Arc<MergesSeen> {
        Arc::new(MergesSeen {
            heads,
            fetches,
            time,
            limits,
            watches: OnceLock::new(),
            state: Mutex::default(),
        })
    }

    /// **The app's**: the forge's own `by_head`, and `fetch_remote` of the clone's `origin`,
    /// on the app's one clock `time`, with the sweepers' `limits`.
    pub(crate) fn for_the_app(time: Arc<dyn Time>, limits: Limits) -> Arc<MergesSeen> {
        Self::new(Arc::new(OfTheForge), Arc::new(fetch_origin), time, limits)
    }

    /// What the merge watches tell: each read, heard here.
    pub(crate) fn hears(self: &Arc<Self>) -> Hears {
        let seen = Arc::downgrade(self);
        Arc::new(move |key: &WatchKey, read: &Read| {
            if let Some(seen) = seen.upgrade() {
                seen.heard(key, read);
            }
        })
    }

    /// The merge watches whose clones and folders a list is matched against.
    pub(crate) fn attach(&self, watches: &Arc<MergeWatches>) {
        let _ = self.watches.set(Arc::downgrade(watches));
    }

    /// The project at `plane`'s sweeper is handed its triggers through `hand`, and its runs
    /// read `cache`: answers the token [`MergesSeen::let_go`] names this registration by.
    pub(crate) fn handing(&self, plane: &Path, hand: Hand, cache: Arc<RequestCache>) -> u64 {
        let mut state = lock(&self.state);
        state.tokens = state.tokens.wrapping_add(1);
        let token = state.tokens;
        state
            .hands
            .insert(plane.to_path_buf(), Handing { token, hand, cache });
        token
    }

    /// The RequestCache the sweeper of the project at `plane` reads, where one is registered.
    fn cache_of(state: &State, plane: &Path) -> Option<Arc<RequestCache>> {
        state
            .hands
            .get(plane)
            .map(|handing| Arc::clone(&handing.cache))
    }

    /// The project at `plane`, registered under `token`, is let go of: nothing more is handed
    /// to it, and none of its folders is due. A later registration of the same plane, a project
    /// held again before this one's sweeper ended, is not touched.
    pub(crate) fn let_go(&self, plane: &Path, token: u64) {
        let mut state = lock(&self.state);
        if state.hands.get(plane).is_none_or(|own| own.token != token) {
            return;
        }
        state.hands.remove(plane);
        state.due.retain(|at, _| at.plane != plane);
        state.asking.retain(|at, _| at.plane != plane);
        state.failing.retain(|at, _| at.plane != plane);
    }

    /// How many fetches failed (R-217): the merge watch's count, which `purlis doctor`'s
    /// merge-watch row reads once it has one (design §10).
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "purlis doctor's merge-watch row reads it (design §10)"
        )
    )]
    pub(crate) fn fetch_failures(&self) -> u64 {
        lock(&self.state).fetch_failures
    }

    /// The folders due and not yet handed on, for a test.
    #[cfg(test)]
    pub(crate) fn due(&self) -> Vec<Folder> {
        lock(&self.state)
            .due
            .values()
            .flat_map(|folders| folders.keys().cloned())
            .collect()
    }

    /// Every trigger handed so far, for a test.
    #[cfg(test)]
    pub(crate) fn handed(&self) -> Vec<(PathBuf, Trigger, Scope)> {
        lock(&self.state).handed.clone()
    }

    /// **What `key`'s repo's read says** (design §4.2 steps 1-4). An error says nothing, and
    /// makes nothing due. A changed list makes due each folder whose branch is a new own
    /// entry's head ref; then, changed or not, each clone with a folder due is fetched once,
    /// and each project's due folders whose clone fetched, with those handed on before that no
    /// fresh run has answered yet, are handed on as one trigger. Last, on GitHub, how the
    /// repo's open requests merge is read where it could have moved ([`MergesSeen::merging`]).
    pub(crate) fn heard(&self, key: &WatchKey, read: &Read) {
        let Ok(polled) = read else {
            return;
        };
        let Some(watches) = self.watches.get().and_then(Weak::upgrade) else {
            return;
        };
        let clones = watches.clones_of(key);
        self.made_due(key, polled, &clones);
        self.merging(key, matches!(polled, Polled::Changed(_)), &clones);
    }

    /// Steps 1-4 of [`MergesSeen::heard`]: what a changed list makes due, the fetch and the
    /// trigger.
    fn made_due(
        &self,
        key: &WatchKey,
        polled: &Polled<Vec<purlis_core::forge::pr::Closed>>,
        clones: &[(CloneAt, Vec<purlis_core::sweep::ListedFolder>)],
    ) {
        let mut handing: BTreeMap<PathBuf, Vec<(Folder, u64)>> = BTreeMap::new();
        {
            let mut state = lock(&self.state);
            // Handed on before: still due where no fresh run has kept an answer for the branch.
            for (at, _) in clones {
                let Some(asking) = state.asking.remove(at) else {
                    continue;
                };
                let Some(cache) = Self::cache_of(&state, &at.plane) else {
                    continue;
                };
                let unanswered: Due = asking
                    .into_iter()
                    .filter(|(_, (_, branch))| {
                        cache
                            .key_of(&at.ws, &at.repo, branch)
                            .is_some_and(|cached| cache.answer(&cached).is_none())
                    })
                    .collect();
                if unanswered.is_empty() {
                    continue;
                }
                handing
                    .entry(at.plane.clone())
                    .or_default()
                    .extend(unanswered.iter().map(|(f, (n, _))| (f.clone(), *n)));
                state.asking.insert(at.clone(), unanswered);
            }
            if let Polled::Changed(list) = polled {
                let new = state.marks.entry(key.clone()).or_default().new_in(list);
                for (at, folders) in clones {
                    let matched = purlis_core::sweep::merges::matched(&new, folders);
                    let Some(cache) = Self::cache_of(&state, &at.plane) else {
                        continue;
                    };
                    for (folder, number) in matched {
                        let branch = folders
                            .iter()
                            .find(|one| one.folder == folder)
                            .and_then(|one| one.branch.clone())
                            .unwrap_or_default();
                        tracing::info!(
                            "purlis: request {number} of {} closed on {}; its folder is due",
                            purlis_core::shown::one_line(&key.path, 120),
                            purlis_core::shown::one_line(&branch, 120),
                        );
                        // The list's word is no answer: the branch's is dropped, and the fresh
                        // sweep asks `by_head` again (D6.4, C22).
                        if let Some(cached) = cache.key_of(&at.ws, &at.repo, &branch) {
                            cache.forget(&cached);
                        }
                        if let Some(asking) = state.asking.get_mut(at) {
                            asking.remove(&folder);
                        }
                        state
                            .due
                            .entry(at.clone())
                            .or_default()
                            .insert(folder, (number, branch));
                    }
                }
            }
        }
        // Each clone with a folder due is fetched once, outside the lock: it reaches origin. A
        // clone whose fetch failed waits out its backoff first, its folders still due.
        let now = self.time.monotonic();
        let due: Vec<CloneAt> = {
            let state = lock(&self.state);
            clones
                .iter()
                .map(|(at, _)| at)
                .filter(|at| state.due.get(*at).is_some_and(|due| !due.is_empty()))
                .filter(|at| {
                    state
                        .failing
                        .get(*at)
                        .is_none_or(|backoff| backoff.at <= now)
                })
                .cloned()
                .collect()
        };
        for at in due {
            let fetched = (self.fetches)(&at);
            // The next try counts from the fetch's end: a fetch may take `git::NETWORK`.
            let now = self.time.monotonic();
            let mut state = lock(&self.state);
            match fetched {
                Ok(()) => {
                    state.failing.remove(&at);
                    let folders = state.due.remove(&at).unwrap_or_default();
                    let handed = handing.entry(at.plane.clone()).or_default();
                    for (folder, (number, _)) in &folders {
                        if !handed.iter().any(|(one, _)| one == folder) {
                            handed.push((folder.clone(), *number));
                        }
                    }
                    state.asking.entry(at).or_default().extend(folders);
                }
                Err(why) => {
                    // Its folders stay due, and it is fetched again once its backoff is out.
                    state.fetch_failures = state.fetch_failures.saturating_add(1);
                    let wait =
                        state
                            .failing
                            .get(&at)
                            .map_or(self.limits.merge_fetch_retry, |was| {
                                was.wait
                                    .saturating_mul(2)
                                    .min(self.limits.merge_fetch_retry_cap)
                            });
                    let first = !state.failing.contains_key(&at);
                    let after = u64::try_from(wait.as_millis()).unwrap_or(u64::MAX);
                    state.failing.insert(
                        at,
                        Backoff {
                            at: now.saturating_add(after),
                            wait,
                        },
                    );
                    if first {
                        tracing::warn!(
                            "purlis: a merged request's base was not fetched, so its folders \
                             wait for a read of the repo that fetches it: {}",
                            purlis_core::shown::one_line(&why, 200)
                        );
                    }
                }
            }
        }
        for (plane, folders) in handing {
            let Some(number) = folders.iter().map(|(_, number)| *number).min() else {
                continue;
            };
            let trigger = Trigger::PrMergeSeen(number);
            let scope = Scope::Folders(folders.into_iter().map(|(folder, _)| folder).collect());
            #[cfg(test)]
            lock(&self.state)
                .handed
                .push((plane.clone(), trigger, scope.clone()));
            let hand = lock(&self.state)
                .hands
                .get(&plane)
                .map(|handing| Arc::clone(&handing.hand));
            // Handed outside the lock: the sweeper's own takes it at once.
            if let Some(hand) = hand {
                hand(trigger, scope);
            }
        }
    }

    /// **How the open requests of `key`'s repo merge** (#8855, R-287; R-533, R-229): on
    /// GitHub, whose list of pull requests does not say (D28.32), one read for every open
    /// request the RequestCaches of the repo's clones keep, made at most once a round and only
    /// where it could tell something new: the list `changed`, so a base may have moved, or a
    /// request kept is not known to merge cleanly (`by_head` keeps each new one Unknown, and
    /// GitHub works a push out after a while). Background, as the watch's own reads are, so the
    /// account's meter holds it once the hour is spent. Its answer is kept with each open
    /// answer; a request it does not name, and every one after a read that failed, is Unknown,
    /// never Clean. The checks are not read here: the folder's recorded CI stands for them
    /// (D28.35).
    fn merging(
        &self,
        key: &WatchKey,
        changed: bool,
        clones: &[(CloneAt, Vec<purlis_core::sweep::ListedFolder>)],
    ) {
        if key.account.kind != purlis_core::forge::Kind::GitHub {
            return;
        }
        let caches: Vec<(&CloneAt, Arc<RequestCache>)> = {
            let state = lock(&self.state);
            clones
                .iter()
                .filter_map(|(at, _)| Some((at, Self::cache_of(&state, &at.plane)?)))
                .collect()
        };
        let opens: Vec<purlis_core::forge::pr::Mergeable> = caches
            .iter()
            .flat_map(|(at, cache)| cache.opens(&at.ws, &at.repo))
            .map(|(_, mergeable)| mergeable)
            .collect();
        let unsettled = opens
            .iter()
            .any(|mergeable| *mergeable != purlis_core::forge::pr::Mergeable::Clean);
        if opens.is_empty() || !(changed || unsettled) {
            return;
        }
        let caller = Caller::window()
            .as_account(key.account.clone())
            .background();
        let said: BTreeMap<u64, purlis_core::forge::pr::Mergeable> =
            match self.heads.mergeability(key, &caller) {
                Ok(said) => said.into_iter().collect(),
                Err(why) => {
                    tracing::info!(
                        "purlis: how {}'s open pull requests merge was not read, so none is \
                         known: {}",
                        purlis_core::shown::one_line(&key.path, 120),
                        purlis_core::shown::one_line(&why.to_string(), 200)
                    );
                    BTreeMap::new()
                }
            };
        for (at, cache) in caches {
            cache.merging(&at.ws, &at.repo, &said);
        }
    }

    /// **A fresh run's ask of the forge** for the project at `plane` (R-218): `by_head` of the
    /// branch, as the account the clone's merge watch reads it as, background, as the watch's
    /// own reads are, so the account's meter holds it once the hour is spent. A clone not
    /// watched is not asked, and its folder is kept.
    pub(crate) fn asks(self: &Arc<Self>, plane: PathBuf) -> Asks {
        let seen = Arc::downgrade(self);
        Arc::new(move |ws: &str, repo: &str, branch: &str| {
            let Some(seen) = seen.upgrade() else {
                return Request::Unasked("purlis is closing".to_owned());
            };
            let at = CloneAt {
                plane: plane.clone(),
                ws: ws.to_owned(),
                repo: repo.to_owned(),
            };
            let key = seen
                .watches
                .get()
                .and_then(Weak::upgrade)
                .and_then(|watches| watches.key_of(&at));
            let Some(key) = key else {
                return Request::Unasked(
                    "the clone's pull requests are not watched: it has no forge or no sign-in"
                        .to_owned(),
                );
            };
            let caller = Caller::window()
                .as_account(key.account.clone())
                .background();
            purlis_core::finished::answered(
                key.account.kind,
                seen.heads.newest(&key, &caller, branch),
            )
        })
    }
}

/// **The forge's own `by_head`**.
struct OfTheForge;

impl Heads for OfTheForge {
    fn newest(
        &self,
        key: &WatchKey,
        caller: &Caller,
        branch: &str,
    ) -> Result<Option<purlis_core::forge::pr::Request>, ForgeError> {
        let forge = purlis_core::forge::Forge {
            kind: key.account.kind,
            host: key.account.host.clone(),
        };
        forge.backend().by_head(caller, &key.path, branch)
    }

    fn mergeability(
        &self,
        key: &WatchKey,
        caller: &Caller,
    ) -> Result<Vec<(u64, purlis_core::forge::pr::Mergeable)>, ForgeError> {
        let forge = purlis_core::forge::Forge {
            kind: key.account.kind,
            host: key.account.host.clone(),
        };
        forge.backend().open_mergeability(caller, &key.path)
    }
}

/// **Fetches clone `at`'s `origin`**: the remote whose closed list the watch reads, and which
/// the base tracks.
fn fetch_origin(at: &CloneAt) -> Result<(), String> {
    purlis_core::finished::fetch_the_base(&at.plane, &at.ws, &at.repo)
}

#[cfg(test)]
pub(crate) mod tests;
