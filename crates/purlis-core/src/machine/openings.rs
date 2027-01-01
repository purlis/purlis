// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Which openings in the machine's list are this process's, and which it found there** (#10957).
//!
//! Every build writes when it opened a project ([`super::Recent::opened`]). A time that this process
//! did not write is another purlis's, which is how a build that records Usage data learns that one
//! which does not has run, however old that one is.
//!
//! **[`super::update`] notes both, for each writer there is**: what it found, since a project opened
//! again loses the time it had, and what it is about to write, before it is there to be read.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use super::{Dropped, Loaded, Store};

/// Stands for [`Store::forgot_a_project`] among the times: no project was opened in 1970.
const FORGOT: u64 = 0;

/// Told that this process wrote one. Answers whether it still listens.
type Listener = Box<dyn Fn() -> bool + Send>;

/// What this process knows of one list.
#[derive(Default)]
struct Known {
    made: BTreeSet<u64>,
    found: BTreeSet<u64>,
    listeners: Vec<Listener>,
}

/// By the config home the list is under.
static KNOWN: Mutex<BTreeMap<PathBuf, Known>> = Mutex::new(BTreeMap::new());

fn known() -> MutexGuard<'static, BTreeMap<PathBuf, Known>> {
    KNOWN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The openings of one list.
#[derive(Default)]
pub(crate) struct Openings {
    /// Each there is, or that this process found.
    pub there: BTreeSet<u64>,
    /// Those this process made.
    pub ours: BTreeSet<u64>,
}

fn in_store(store: &Store) -> BTreeSet<u64> {
    let opened = store.recents.iter().map(|recent| recent.opened);
    let forgot = store.forgot_a_project.then_some(FORGOT);
    opened.chain(forgot).collect()
}

/// What was read of the list and could not be taken: the whole store, or a project no one can then
/// ask.
pub(crate) fn hides_a_project(loaded: &Loaded) -> bool {
    let hides = |one: &Dropped| matches!(one, Dropped::TheStore(_) | Dropped::Recent { .. });
    loaded.dropped.iter().any(hides)
}

/// Notes the openings of `before`, which are about to be replaced by those of `loaded`. Answers
/// whether one of the new ones is this process's.
pub(super) fn note(config_root: &Path, before: &Store, loaded: &Loaded) -> bool {
    let found = in_store(before);
    let made: BTreeSet<u64> = in_store(&loaded.store)
        .difference(&found)
        .copied()
        .collect();
    let any = !made.is_empty();
    let mut lists = known();
    let known = lists.entry(config_root.to_path_buf()).or_default();
    known.found.extend(found);
    if hides_a_project(loaded) {
        // The write leaves no trace of it. A number no time is, and another one each time.
        known.found.insert(u64::MAX - crate::halt::now());
    }
    known.made.extend(made);
    any
}

/// Tells who listens that this process wrote one.
pub(super) fn tell_listeners(config_root: &Path) {
    if let Some(known) = known().get_mut(config_root) {
        known.listeners.retain(|listener| listener());
    }
}

/// Calls `listener` after each write in which this process opened a project or took one off the list,
/// until it answers that nothing listens.
pub(crate) fn listen(config_root: &Path, listener: impl Fn() -> bool + Send + 'static) {
    let mut lists = known();
    let known = lists.entry(config_root.to_path_buf()).or_default();
    known.listeners.push(Box::new(listener));
}

/// The openings of the list under `config_root`. None where it cannot be read, which may hide one.
pub(crate) fn openings(config_root: &Path) -> Option<Openings> {
    let loaded = super::read(config_root);
    if loaded.unreadable.is_some() || hides_a_project(&loaded) {
        return None;
    }
    let mut there = in_store(&loaded.store);
    // After the list: each of ours is known before it is written, so none looks like another's.
    let mut ours = BTreeSet::new();
    if let Some(known) = known().get(config_root) {
        there.extend(&known.found);
        ours.clone_from(&known.made);
    }
    Some(Openings { there, ours })
}
