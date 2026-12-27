// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A pool's runner being changed, one change at a time** (#10241).
//!
//! Changing what a pool runs pulls an image and makes a runner, minutes on another machine's
//! engine: longer than the window waits for an answer. So the change runs in the background, and
//! where it has got to is held here, for the pool's row to read
//! ([`crate::dockerpools::PoolRow::changing`]) for as long as it runs and once it has ended,
//! whether or not Settings was closed meanwhile.
//!
//! **While one runs, no other change of that pool's runner starts**: a second kind change, Update
//! runner, Replace runner and Make the runner again are each refused, saying why. Run over it,
//! each would act on what the pool was before it. The core refuses an update to a kind the pool
//! no longer is by itself too ([`purlis_core::pools::follow_as`]): this is what the person sees.
//!
//! It is held in memory alone: a change ends with the app, and the pool is then as it was.

#[cfg(unix)]
use std::collections::BTreeMap;
#[cfg(unix)]
use std::path::{Path, PathBuf};

use crate::dockerpools::PoolImageKind;

/// **A change of a pool's runner**, as its row says it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PoolChange {
    /// Which change it is, of those since the app started: a window that puts one's end away
    /// still says the next one's.
    pub id: u32,
    /// Which of purlis's two images the new runner is of.
    pub kind: PoolImageKind,
    /// The team's own image it is of instead, by its digest (#10265).
    #[specta(optional)]
    pub image: Option<String>,
    pub at: PoolChangeAt,
}

/// **Where a change of a pool's runner has got to.**
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum PoolChangeAt {
    /// The pool's engine is getting the image.
    Pulling,
    /// It holds the image, and the new runner is being made, checked and paired.
    // Then an old runner nothing keeps hands it its code and sign-ins, and goes (#10410).
    Making,
    /// New chats start on the new runner.
    Done,
    /// It did not happen, `why`, and the pool is as it was.
    Failed { why: String },
}

#[cfg(unix)]
impl PoolChangeAt {
    fn under_way(&self) -> bool {
        matches!(self, Self::Pulling | Self::Making)
    }
}

/// A pool, by its config home and its name.
#[cfg(unix)]
type Of = (PathBuf, String);

#[cfg(unix)]
fn changes() -> std::sync::MutexGuard<'static, BTreeMap<Of, PoolChange>> {
    static CHANGES: std::sync::Mutex<BTreeMap<Of, PoolChange>> =
        std::sync::Mutex::new(BTreeMap::new());
    CHANGES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The pools whose machine the person is trusting now (#10265). Locked after [`changes`], never
/// before it.
#[cfg(unix)]
fn moving() -> std::sync::MutexGuard<'static, std::collections::BTreeSet<Of>> {
    static MOVING: std::sync::Mutex<std::collections::BTreeSet<Of>> =
        std::sync::Mutex::new(std::collections::BTreeSet::new());
    MOVING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// **Pool `pool`'s machine is being trusted**, for as long as this is held: no change of its runner
/// begins, which would make one where the pool is about to leave.
#[cfg(unix)]
#[derive(Debug)]
pub struct Moving(Of);

#[cfg(unix)]
impl Moving {
    /// Refused, saying why, while its runner is being changed or its machine trusted already.
    pub fn begin(config: &Path, pool: &str) -> Result<Moving, String> {
        let of = (config.to_path_buf(), pool.to_owned());
        let changes = changes();
        if changes.get(&of).is_some_and(|one| one.at.under_way()) {
            return Err(format!(
                "purlis is changing pool {pool}'s runner. Try again once that ends."
            ));
        }
        if !moving().insert(of.clone()) {
            return Err(format!(
                "purlis is checking pool {pool}'s machine already. Try again once that ends."
            ));
        }
        Ok(Moving(of))
    }
}

#[cfg(unix)]
impl Drop for Moving {
    fn drop(&mut self) {
        moving().remove(&self.0);
    }
}

/// The change of pool `pool`'s runner that runs, or the last one whose end its row says.
#[cfg(unix)]
pub fn of(config: &Path, pool: &str) -> Option<PoolChange> {
    changes()
        .get(&(config.to_path_buf(), pool.to_owned()))
        .cloned()
}

/// Whether a change of pool `pool`'s runner runs now.
#[cfg(unix)]
pub fn under_way(config: &Path, pool: &str) -> bool {
    of(config, pool).is_some_and(|change| change.at.under_way())
}

/// Pool `pool` is removed, and what its last change came to with it.
#[cfg(unix)]
pub fn forget(config: &Path, pool: &str) {
    changes().remove(&(config.to_path_buf(), pool.to_owned()));
}

/// Who is told how a change ended.
#[cfg(unix)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Told {
    /// The pool's row, since no one waits for the change's answer.
    Row,
    /// The caller, which waits for it: the row says only that it runs.
    Caller,
}

/// **A change of one pool's runner, under way for as long as this is held**, and over however it
/// ends, a panic too, so a change that failed never keeps the pool from the next.
#[cfg(unix)]
#[derive(Debug)]
pub struct Changing {
    of: Of,
    id: u32,
    told: Told,
}

#[cfg(unix)]
impl Changing {
    /// Begins a change of pool `pool`'s runner to one of `kind`. Refused, saying why, while
    /// another runs.
    pub fn begin(
        config: &Path,
        pool: &str,
        kind: PoolImageKind,
        told: Told,
    ) -> Result<Changing, String> {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
        let of = (config.to_path_buf(), pool.to_owned());
        let mut changes = changes();
        if changes.get(&of).is_some_and(|one| one.at.under_way()) {
            return Err(format!(
                "purlis is changing pool {pool}'s runner already, so it did not start another \
                 change. Its row in Settings › Pools says when that ends; try again then."
            ));
        }
        if moving().contains(&of) {
            return Err(format!(
                "purlis is checking the machine pool {pool} is reached at, so it did not change \
                 its runner. Try again once that ends."
            ));
        }
        let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let at = PoolChangeAt::Pulling;
        let change = PoolChange {
            id,
            kind,
            image: None,
            at,
        };
        changes.insert(of.clone(), change);
        Ok(Changing { of, id, told })
    }

    /// The new runner is of `image`, a team's own (#10265).
    pub fn to_own_image(&self, image: &str) {
        if let Some(one) = changes().get_mut(&self.of).filter(|one| one.id == self.id) {
            one.image = Some(image.to_owned());
        }
    }

    /// The engine holds the image, and the new runner is being made.
    pub fn making(&self) {
        self.at(PoolChangeAt::Making);
    }

    /// It ended as `done` says.
    pub fn ended(&self, done: Result<(), String>) {
        self.at(match done {
            Ok(()) => PoolChangeAt::Done,
            Err(why) => PoolChangeAt::Failed { why },
        });
    }

    /// Notes where it is, unless its pool was forgotten since.
    fn at(&self, at: PoolChangeAt) {
        if let Some(one) = changes().get_mut(&self.of).filter(|one| one.id == self.id) {
            one.at = at;
        }
    }
}

#[cfg(unix)]
impl Drop for Changing {
    fn drop(&mut self) {
        let mut changes = changes();
        let Some(one) = changes.get_mut(&self.of).filter(|one| one.id == self.id) else {
            return;
        };
        match self.told {
            Told::Caller => {
                changes.remove(&self.of);
            }
            Told::Row if one.at.under_way() => {
                one.at = PoolChangeAt::Failed {
                    why: "the change stopped before it finished. Try it again.".to_owned(),
                };
            }
            Told::Row => {}
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn begin(config: &Path, told: Told) -> Result<Changing, String> {
        Changing::begin(config, "builds", PoolImageKind::DevLane, told)
    }

    #[test]
    fn while_a_pools_runner_is_changed_another_change_of_it_is_refused_and_says_why() {
        let config = tempfile::tempdir().unwrap();
        let changing = begin(config.path(), Told::Row).unwrap();

        for told in [Told::Row, Told::Caller] {
            let why = begin(config.path(), told).unwrap_err();
            assert!(
                why.contains("changing pool builds's runner already"),
                "{why}"
            );
        }
        changing.making();
        assert!(begin(config.path(), Told::Caller).is_err());
        // Another pool's is its own.
        let kind = PoolImageKind::Runner;
        assert!(Changing::begin(config.path(), "chats", kind, Told::Caller).is_ok());

        changing.ended(Ok(()));
        assert!(begin(config.path(), Told::Caller).is_ok());
    }

    #[test]
    fn a_change_no_one_waits_for_says_each_step_and_its_end_on_the_row() {
        let config = tempfile::tempdir().unwrap();
        let at = || of(config.path(), "builds").map(|one| one.at);
        assert_eq!(at(), None);

        let changing = begin(config.path(), Told::Row).unwrap();
        assert_eq!(at(), Some(PoolChangeAt::Pulling));
        changing.making();
        assert_eq!(at(), Some(PoolChangeAt::Making));
        changing.ended(Ok(()));
        drop(changing);
        assert_eq!(at(), Some(PoolChangeAt::Done));

        let first = of(config.path(), "builds").unwrap().id;
        let why = "docker did not answer".to_owned();
        let again = begin(config.path(), Told::Row).unwrap();
        again.ended(Err(why.clone()));
        drop(again);
        assert_eq!(at(), Some(PoolChangeAt::Failed { why }));
        assert_ne!(of(config.path(), "builds").unwrap().id, first);
    }

    #[test]
    fn a_change_to_a_teams_own_image_names_it() {
        let config = tempfile::tempdir().unwrap();
        let changing = begin(config.path(), Told::Row).unwrap();
        assert_eq!(of(config.path(), "builds").unwrap().image, None);
        changing.to_own_image("registry.example/team/runner@sha256:00");
        assert_eq!(
            of(config.path(), "builds").unwrap().image.as_deref(),
            Some("registry.example/team/runner@sha256:00")
        );
    }

    #[test]
    fn a_change_that_stops_short_is_over_and_says_so_unless_its_caller_does() {
        let config = tempfile::tempdir().unwrap();
        drop(begin(config.path(), Told::Row).unwrap());
        assert!(!under_way(config.path(), "builds"));
        assert!(matches!(
            of(config.path(), "builds").unwrap().at,
            PoolChangeAt::Failed { .. }
        ));

        drop(begin(config.path(), Told::Caller).unwrap());
        assert_eq!(of(config.path(), "builds"), None);
    }

    #[test]
    fn a_pool_removed_while_its_runner_was_changed_says_nothing_of_it() {
        let config = tempfile::tempdir().unwrap();
        let changing = begin(config.path(), Told::Row).unwrap();
        forget(config.path(), "builds");
        changing.ended(Ok(()));
        drop(changing);
        assert_eq!(of(config.path(), "builds"), None);
    }
}
