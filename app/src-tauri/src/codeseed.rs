// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **At the drain, a pool's runner is seeded with the code of the one it replaces** (#9359, D13):
//! just before [`purlis_core::pools::drain`] removes the predecessor and its home, the window asks
//! its host what it holds and names that to [`purlis_core::pools::seed_successor`]. A seed that
//! fails costs only speed, so nothing here refuses; where the predecessor could not be asked, the
//! next chat started on the pool says so once on its tab.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use purlis_core::codelink::Want;
use purlis_core::dockerpool::Docker;
use purlis_core::runners::Kept;

/// What is said once where a runner's predecessor could not be asked for its code.
pub(crate) const SENT_WHOLE: &str =
    "The runner this one replaces could not be asked for its code, so it is sent whole this time.";

/// The pools, by the config folder that keeps them, whose next start says [`SENT_WHOLE`].
fn unasked() -> MutexGuard<'static, BTreeSet<(PathBuf, String)>> {
    static UNASKED: Mutex<BTreeSet<(PathBuf, String)>> = Mutex::new(BTreeSet::new());
    UNASKED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The predecessor `runner` of `pool`'s runner goes without being asked for its code. Said once of
/// each, however many looks it takes to remove it.
pub(crate) fn could_not_ask(config: &Path, pool: &str, runner: &str) {
    static NOTED: Mutex<BTreeSet<(PathBuf, String)>> = Mutex::new(BTreeSet::new());
    let new = NOTED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert((config.to_path_buf(), runner.to_owned()));
    if new {
        unasked().insert((config.to_path_buf(), pool.to_owned()));
    }
}

/// [`SENT_WHOLE`], the first time it is asked for after [`could_not_ask`], else nothing.
pub(crate) fn said_once(config: &Path, pool: &str) -> Option<String> {
    unasked()
        .remove(&(config.to_path_buf(), pool.to_owned()))
        .then(|| SENT_WHOLE.to_owned())
}

/// **Seeds the pool's runner from the draining `kept`**, which `listed` what it holds; `free`
/// leaves out what the successor takes or holds already.
pub(crate) fn at_drain(
    config: &Path,
    docker: &Docker,
    kept: &Kept,
    listed: Result<Option<crate::runnerlinks::Held>, String>,
    free: impl FnOnce(Vec<Want>) -> Vec<Want>,
) {
    let name = kept.name();
    let held = match listed {
        Ok(Some((held, _unread))) => held,
        // Too old to list what it holds, or it did not.
        unlisted => {
            if let Err(why) = unlisted {
                tracing::warn!(
                    step = "code_seed",
                    "purlis: runner {name} did not list what it holds, so nothing was seeded: {why}"
                );
            }
            could_not_ask(config, kept.pool(), name);
            return;
        }
    };
    let wants = match purlis_core::pools::seeds_wanted(config, &held) {
        Ok(wants) if wants.is_empty() => return,
        Ok(wants) => free(wants),
        Err(why) => {
            tracing::warn!(
                step = "code_seed",
                "purlis: nothing of runner {name} was seeded: {why}"
            );
            return;
        }
    };
    if let Err(why) = purlis_core::pools::seed_successor(config, docker, name, &wants) {
        tracing::warn!(
            step = "code_seed",
            "purlis: the code of runner {name} was not seeded, so it is sent as ever: {why}"
        );
    }
}

#[cfg(test)]
mod tests;
