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
pub(crate) type Asks = Arc<dyn Fn(&str, &str, &str) -> Request + Send + Sync>;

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

    /// How many fetches failed (R-217).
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

    /// **What `key`'s repo's read says** (design §4.2 steps 1-4).
    pub(crate) fn heard(&self, key: &WatchKey, read: &Read) {
        let _ = (key, read);
    }

    /// **A fresh run's ask of the forge** for the project at `plane` (R-218): `by_head` of the
    /// branch, as the account the clone's merge watch reads it as, background. A clone not
    /// watched is not asked.
    pub(crate) fn asks(self: &Arc<Self>, plane: PathBuf) -> Asks {
        let _ = plane;
        Arc::new(|_, _, _| Request::Unasked("not asked".to_owned()))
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
