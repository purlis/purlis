// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A newly merged request makes its folders due** (C3.1, #8166; design §4.2 steps 1-4): the
//! merge watch's one consumer ([`crate::mergewatch::Hears`]). On each changed closed list:
//!
//! 1. **Only what is new** (R-216): an own entry newer than the repo's watermark
//!    ([`purlis_core::sweep::merges`]). Each folder of a held project whose branch is exactly a
//!    new entry's head ref is **due**, and its RequestCache answer is dropped. The list entry is
//!    never kept as the folder's answer: it says neither that the request merged nor that it is
//!    the branch's newest.
//! 2. **One fetch** (R-217): the clone's `origin`, which the watch reads the list of and the base
//!    tracks, is fetched once with `fetch_remote`, never per branch, so the finished test sees
//!    the merge commit. A failed fetch is counted, and its folders stay due: the next read of
//!    the repo, changed or not, fetches for them again.
//! 3. **One trigger** (R-218): once fetched, each project's due folders are handed to its
//!    sweeper as one `PrMergeSeen`, scoped to them. That run is fresh, so its finished test asks
//!    `by_head` for those branches ([`MergesSeen::asks`]), each as background, as the watch's own
//!    reads are.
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

use purlis_core::finished::Request;
use purlis_core::forge::poll::WatchKey;
use purlis_core::forge::pr::Polled;
use purlis_core::forge::{Caller, ForgeError};
use purlis_core::sweep::merges::Watermark;
use purlis_core::sweep::{Folder, Scope, Trigger};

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
    watches: OnceLock<Weak<MergeWatches>>,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    /// Each repo's watermark, in memory until C3.2 stores it.
    marks: BTreeMap<WatchKey, Watermark>,
    /// Each clone's due folders, and the request each was matched to, until its fetch is made.
    due: BTreeMap<CloneAt, BTreeMap<Folder, u64>>,
    /// Fetches that failed, counted in the merge watch (R-217).
    fetch_failures: u64,
    /// Each held project's sweeper, by its plane.
    hands: BTreeMap<PathBuf, Hand>,
    /// Every trigger handed, for a test: to which project, and what.
    #[cfg(test)]
    handed: Vec<(PathBuf, Trigger, Scope)>,
}

fn lock<T>(held: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    held.lock().unwrap_or_else(PoisonError::into_inner)
}

impl MergesSeen {
    pub(crate) fn new(heads: Arc<dyn Heads>, fetches: Fetches) -> Arc<MergesSeen> {
        Arc::new(MergesSeen {
            heads,
            fetches,
            watches: OnceLock::new(),
            state: Mutex::default(),
        })
    }

    /// **The app's**: the forge's own `by_head`, and `fetch_remote` of the clone's `origin`.
    pub(crate) fn for_the_app() -> Arc<MergesSeen> {
        Self::new(Arc::new(OfTheForge), Arc::new(fetch_origin))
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

    /// The project at `plane`'s sweeper is handed its triggers through `hand`.
    pub(crate) fn handing(&self, plane: &Path, hand: Hand) {
        lock(&self.state).hands.insert(plane.to_path_buf(), hand);
    }

    /// The project at `plane` is let go of: nothing more is handed to it, and none of its
    /// folders is due.
    pub(crate) fn let_go(&self, plane: &Path) {
        let mut state = lock(&self.state);
        state.hands.remove(plane);
        state.due.retain(|at, _| at.plane != plane);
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
    /// and each project's due folders whose clone fetched are handed on as one trigger.
    pub(crate) fn heard(&self, key: &WatchKey, read: &Read) {
        let Ok(polled) = read else {
            return;
        };
        let Some(watches) = self.watches.get().and_then(Weak::upgrade) else {
            return;
        };
        let clones = watches.clones_of(key);
        if let Polled::Changed(list) = polled {
            let mut state = lock(&self.state);
            let new = state.marks.entry(key.clone()).or_default().new_in(list);
            for (at, folders) in &clones {
                let matched = purlis_core::sweep::merges::matched(&new, folders);
                if matched.is_empty() {
                    continue;
                }
                let cache = watches.cache(&at.plane);
                for (folder, number) in matched {
                    let branch = folders
                        .iter()
                        .find(|one| one.folder == folder)
                        .and_then(|one| one.branch.as_deref())
                        .unwrap_or_default();
                    tracing::info!(
                        "purlis: request {number} of {} closed on {}; its folder is due",
                        purlis_core::shown::one_line(&key.path, 120),
                        purlis_core::shown::one_line(branch, 120),
                    );
                    // The list's word is no answer: the branch's is dropped, and the fresh
                    // sweep asks `by_head` again (D6.4, C22).
                    if let Some(cached) = cache.key_of(&at.ws, &at.repo, branch) {
                        cache.forget(&cached);
                    }
                    state
                        .due
                        .entry(at.clone())
                        .or_default()
                        .entry(folder)
                        .or_insert(number);
                }
            }
        }
        // Each clone with a folder due is fetched once, outside the lock: it reaches origin.
        let due: Vec<CloneAt> = {
            let state = lock(&self.state);
            clones
                .iter()
                .map(|(at, _)| at)
                .filter(|at| state.due.get(*at).is_some_and(|due| !due.is_empty()))
                .cloned()
                .collect()
        };
        let mut handing: BTreeMap<PathBuf, Vec<(Folder, u64)>> = BTreeMap::new();
        for at in due {
            let fetched = (self.fetches)(&at);
            let mut state = lock(&self.state);
            match fetched {
                Ok(()) => {
                    let folders = state.due.remove(&at).unwrap_or_default();
                    handing.entry(at.plane.clone()).or_default().extend(folders);
                }
                Err(why) => {
                    // Its folders stay due: the next read of the repo fetches for them again.
                    state.fetch_failures = state.fetch_failures.saturating_add(1);
                    tracing::warn!(
                        "purlis: a merged request's base was not fetched, so its folders wait \
                         for the next read: {}",
                        purlis_core::shown::one_line(&why, 200)
                    );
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
            let hand = lock(&self.state).hands.get(&plane).cloned();
            // Handed outside the lock: the sweeper's own takes it at once.
            if let Some(hand) = hand {
                hand(trigger, scope);
            }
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
}

/// **Fetches clone `at`'s `origin`**: the remote whose closed list the watch reads, and which
/// the base tracks.
fn fetch_origin(at: &CloneAt) -> Result<(), String> {
    purlis_core::finished::fetch_the_base(&at.plane, &at.ws, &at.repo)
}

#[cfg(test)]
pub(crate) mod tests;
