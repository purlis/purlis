// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The item cache's fill** (W3a, #735; FW-7): the app keeps each watched repo's items in the
//! item cache ([`purlis_core::work::cache`]) that the Work view reads, offline included.
//!
//! - **One round per repo the merge watch reads** ([`crate::mergewatch`]): the fill hears each
//!   read of a repo's closed list and then makes the repo's own round, on the watch's thread, at
//!   the pace the window's focus sets. So it reads nothing while every window is hidden, and
//!   nothing of a repo with no branch folder. Its reads are paced as the watch's own: each round
//!   answers the most reads the repo's next round may make, which the watch's interval counts.
//! - **A stored cursor** (ruling P5): a repo's first round is the first fill
//!   ([`Since::First`]: every open item, and the closed ones changed in the last 90 days), and
//!   every later one asks only what changed since the cursor the cache keeps beside the items
//!   ([`Since::Cursor`]). A round reads at most [`LIST_PAGES`] pages; a fill that needs more
//!   goes on from its cursor at the next round.
//! - **The person's rights** (c9, c12): a repo's first round in each run also reads the repo
//!   itself ([`purlis_core::forge::Repos::about`]), as the person, and keeps what they may do
//!   there beside its items, for the Work view's controls (#738), and who can read it.
//! - **Each milestone's own counts** (#9510): the repo's milestone list
//!   ([`purlis_core::forge::WorkItems::milestone_progress`], open and closed, at most
//!   [`MILESTONE_PAGES`](purlis_core::forge::backend::MILESTONE_PAGES) pages; on GitLab only
//!   the first active ones are counted, one call each), kept beside its items, so a milestone's progress is the forge's and not only that of
//!   the items the cache holds. A milestone the read did not count keeps the counts held of it.
//!   It is read in a repo's first round of each run, and again in the round after the one that
//!   finishes a listing whose pages changed any item, since only then can its counts have moved
//!   as purlis sees them: never between the pages of a fill that reads on. That round is paced
//!   for the read's every call ([`milestone_calls`]).
//! - **Rows left out are said**: a listing's rows that are no item purlis can key
//!   ([`ItemPage::skipped`]) are counted in the cache, which `purlis doctor`'s `item cache` row
//!   names, and logged.
//! - **Quiet when a read fails**: a failure is logged once until it changes or that read
//!   succeeds, each read of a repo (its rights, its items) on its own, and the cursor kept.
//! - **Offline, the cache still answers** (W3b): a round whose forge cannot be reached writes
//!   nothing, so every item stays as the last page left it, and the time that page was taken
//!   ([`purlis_core::work::cache::Held::read_at`]) says how old they are. Reading the cache asks
//!   no forge, so it never fails for want of one.
//! - **Every read background, as the person** (`Caller::window()…background()`): the account's
//!   meter holds it once the hour is spent, never a person's call.
//!
//! A chat never reads or writes the cache: the sandbox holds its folder (#9308's review).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, PoisonError};

use purlis_core::forge::backend::{
    About, ItemPage, LIST_PAGES, Milestones, Since, milestone_calls,
};
use purlis_core::forge::budget::Time;
use purlis_core::forge::poll::WatchKey;
use purlis_core::forge::{Caller, ForgeError, Kind, RepoRecord};
use purlis_core::work::cache::{ItemCache, Place};

use crate::mergewatch::{Hears, Read};

/// **How the fill reads a repo**: the forge's backend in the app ([`OfTheForge`]), a test's
/// fake otherwise.
pub(crate) trait Reads: Send + Sync {
    /// The repo itself, as the person: `Repos::about`.
    fn about(&self, key: &WatchKey, caller: &Caller) -> Result<About, ForgeError>;
    /// A page of its items: `WorkItems::list`.
    fn list(
        &self,
        key: &WatchKey,
        caller: &Caller,
        since: Since<'_>,
    ) -> Result<ItemPage, ForgeError>;
    /// Its milestones, open and closed, with their counts: `WorkItems::milestone_progress`.
    fn milestones(&self, key: &WatchKey, caller: &Caller) -> Result<Milestones, ForgeError>;
}

/// **The item cache's fill**: one per app, heard by every merge watch.
pub(crate) struct Fill {
    cache: ItemCache,
    reads: Arc<dyn Reads>,
    time: Arc<dyn Time>,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    /// The repos whose rights were read in this run.
    rights_read: BTreeSet<WatchKey>,
    /// The repos whose milestone counts were read in this run, with no page changing an item
    /// since (#9510).
    milestones_read: BTreeSet<WatchKey>,
    /// The repos a page changed items of while their listing reads on (`ItemPage::more`):
    /// their milestones are read again once it is done, not at each page (#9553's review).
    moved: BTreeSet<WatchKey>,
    /// The failure last logged for each repo and each of its reads, so one that repeats is
    /// logged once, and a read that succeeds clears only its own.
    told: BTreeMap<(WatchKey, Topic), String>,
}

/// **Which of a repo's reads a failure told is of**: each is told and cleared on its own, so a
/// listing that succeeds does not clear a repo read that keeps failing (#9398's review).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Topic {
    /// The repo read: the person's rights.
    Rights,
    /// The cache read, the listing and its keeping: the items.
    Items,
    /// The milestone read and its keeping: their counts.
    Milestones,
}

impl Fill {
    pub(crate) fn new(cache: ItemCache, reads: Arc<dyn Reads>, time: Arc<dyn Time>) -> Arc<Fill> {
        Arc::new(Fill {
            cache,
            reads,
            time,
            state: Mutex::default(),
        })
    }

    /// **The app's**: the item cache in purlis's data home, filled from the forges' own
    /// backends, on the app's clock. `None` where there is no data home: nothing is filled.
    pub(crate) fn for_the_app(time: Arc<dyn Time>) -> Option<Arc<Fill>> {
        let Some(dir) = purlis_core::work::cache::root(&purlis_core::sandbox::Machine::this())
        else {
            tracing::info!("purlis: the item cache is not filled, as there is no data home");
            return None;
        };
        Some(Self::new(ItemCache::at(dir), Arc::new(OfTheForge), time))
    }

    /// **`hears`, then this fill's round of the repo each read was of**: what the merge watch
    /// tells. It answers the further reads both may make in the repo's next round.
    pub(crate) fn after(self: &Arc<Self>, hears: Hears) -> Hears {
        let fill = Arc::clone(self);
        Arc::new(move |key: &WatchKey, read: &Read| {
            let also = hears(key, read);
            also.saturating_add(fill.round(key))
        })
    }

    /// **One round of `key`'s repo**: its rights, once a run, its milestones' counts where they
    /// are due, and a page of its items from the cursor the cache holds. Answers the most reads
    /// the repo's next round may make.
    pub(crate) fn round(&self, key: &WatchKey) -> u32 {
        let Some(place) = place_of(key) else {
            return 0;
        };
        let caller = Caller::window()
            .as_account(key.account.clone())
            .background();
        let held = match self.cache.read(&place) {
            Ok(held) => held,
            Err(why) => {
                self.tell(
                    key,
                    Topic::Items,
                    format!("its items could not be read from the cache: {why}"),
                );
                return 0;
            }
        };
        if !lock(&self.state).rights_read.contains(key) {
            self.read_rights(key, &caller, &place);
        }
        if !lock(&self.state).milestones_read.contains(key) {
            self.read_milestones(key, &caller, &place);
        }
        let since = match held.cursor() {
            Some(cursor) => Since::Cursor(cursor),
            None => Since::First {
                now: self.wall_now(),
            },
        };
        let next = match self.reads.list(key, &caller, since) {
            Ok(page) => {
                self.took(key, &place, &page);
                let mut state = lock(&self.state);
                if !page.items.is_empty() {
                    state.moved.insert(key.clone());
                }
                if !page.more && state.moved.remove(key) {
                    // Its milestones' counts may have moved: read them at the next round.
                    state.milestones_read.remove(key);
                }
                if page.more { LIST_PAGES } else { 1 }
            }
            Err(why) => {
                // The cursor is kept, so the next round asks the same again.
                self.tell(key, Topic::Items, format!("its items were not read: {why}"));
                1
            }
        };
        let state = lock(&self.state);
        let rights = u32::from(!state.rights_read.contains(key));
        let milestones = if state.milestones_read.contains(key) {
            0
        } else {
            u32::try_from(milestone_calls(key.account.kind)).unwrap_or(u32::MAX)
        };
        u32::try_from(next)
            .unwrap_or(u32::MAX)
            .saturating_add(rights)
            .saturating_add(milestones)
    }

    /// Reads the counts of `key`'s repo's milestones and keeps them beside its items.
    fn read_milestones(&self, key: &WatchKey, caller: &Caller, place: &Place) {
        match self.reads.milestones(key, caller) {
            Ok(read) => match self.cache.set_milestones(place, &read) {
                Ok(()) => {
                    let mut state = lock(&self.state);
                    state.milestones_read.insert(key.clone());
                    state.told.remove(&(key.clone(), Topic::Milestones));
                }
                Err(why) => self.tell(
                    key,
                    Topic::Milestones,
                    format!("its milestones' counts were not kept: {why}"),
                ),
            },
            Err(why) => self.tell(
                key,
                Topic::Milestones,
                format!("its milestones' counts were not read: {why}"),
            ),
        }
    }

    /// Reads the person's rights on `key`'s repo and keeps them beside its items.
    fn read_rights(&self, key: &WatchKey, caller: &Caller, place: &Place) {
        match self.reads.about(key, caller) {
            Ok(about) => match self.cache.set_about(place, &about) {
                Ok(()) => {
                    let mut state = lock(&self.state);
                    state.rights_read.insert(key.clone());
                    state.told.remove(&(key.clone(), Topic::Rights));
                }
                Err(why) => self.tell(
                    key,
                    Topic::Rights,
                    format!("its rights were not kept: {why}"),
                ),
            },
            Err(why) => self.tell(
                key,
                Topic::Rights,
                format!("its rights were not read: {why}"),
            ),
        }
    }

    /// Keeps `page` of `key`'s repo, and says what it left out.
    fn took(&self, key: &WatchKey, place: &Place, page: &ItemPage) {
        if page.skipped > 0 {
            // No repo is named here: `purlis doctor`'s `item cache` row names it.
            tracing::warn!(
                "purlis: {} rows of a repo's listing are no item purlis can key, and were left \
                 out of the item cache; `purlis doctor` names the repo",
                page.skipped
            );
        }
        match self.cache.upsert_counting(
            place,
            &page.items,
            Some(&page.cursor),
            page.skipped,
            Some(self.wall_now()),
        ) {
            Ok(()) => {
                lock(&self.state).told.remove(&(key.clone(), Topic::Items));
            }
            Err(why) => self.tell(key, Topic::Items, format!("its items were not kept: {why}")),
        }
    }

    /// Logs `why` for `key`'s repo, unless it is what was last logged for that read of it.
    fn tell(&self, key: &WatchKey, topic: Topic, why: String) {
        let mut state = lock(&self.state);
        let told = (key.clone(), topic);
        if state.told.get(&told) == Some(&why) {
            return;
        }
        tracing::info!("purlis: a repo's item cache is not filled, as {why}");
        state.told.insert(told, why);
    }

    /// The wall clock, as a first fill's cut-off is counted from.
    fn wall_now(&self) -> jiff::Timestamp {
        let millis = i64::try_from(self.time.wall()).unwrap_or(i64::MAX);
        jiff::Timestamp::from_millisecond(millis).unwrap_or(jiff::Timestamp::MAX)
    }
}

/// The cache's place for `key`'s repo; `None` for a path no place is made of.
fn place_of(key: &WatchKey) -> Option<Place> {
    let place = match key.account.kind {
        Kind::GitHub => Place::github(&key.account.host, &key.path),
        Kind::GitLab => Place::gitlab(&key.account.host, &key.path),
    };
    place
        .inspect_err(|why| tracing::info!("purlis: a repo's item cache is not filled: {why}"))
        .ok()
}

fn lock<T>(held: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    held.lock().unwrap_or_else(PoisonError::into_inner)
}

/// **The forge's own backends.**
struct OfTheForge;

impl OfTheForge {
    fn backend(key: &WatchKey) -> Box<dyn purlis_core::forge::ForgeBackend> {
        purlis_core::forge::Forge {
            kind: key.account.kind,
            host: key.account.host.clone(),
        }
        .backend()
    }
}

impl Reads for OfTheForge {
    fn about(&self, key: &WatchKey, caller: &Caller) -> Result<About, ForgeError> {
        let repo = RepoRecord::addressed_by(&key.path, key.account.kind);
        Self::backend(key).about(caller, &repo)
    }

    fn list(
        &self,
        key: &WatchKey,
        caller: &Caller,
        since: Since<'_>,
    ) -> Result<ItemPage, ForgeError> {
        Self::backend(key).list(caller, &key.path, since)
    }

    fn milestones(&self, key: &WatchKey, caller: &Caller) -> Result<Milestones, ForgeError> {
        Self::backend(key).milestone_progress(caller, &key.path, true)
    }
}

#[cfg(test)]
mod tests;
