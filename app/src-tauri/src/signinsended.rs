// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0
//! **The profiles whose sign-in on a pool's runner ended** (#10438): its harness could not renew
//! it, so every chat there on that profile stops until the person signs in again. The window says
//! it once for each pool, in the Notice of `pools_sign_in_again`, whatever number of chats stopped.
//!
//! - **A chat's own harness says so**, by its own category of the error that ended its turn
//!   ([`purlis_core::state::Detail::sign_in_refused`]), never what it printed.
//! - **It goes with a sign-in or a sign-out purlis saw through, or once a chat there ends a turn**,
//!   which its harness does only signed in. The harness's own word on whether it is signed in is
//!   not taken: it reads the sign-in it keeps, and does not ask whether that still works.
//! - **Kept in memory alone**: after a relaunch the next refused turn says it again.
//! - A chat still on a runner that drains says nothing of the pool's own: another holds that one's
//!   sign-ins.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};

use purlis_core::hookwire::Report;

use crate::chats::SignInHeard;

/// By pool, its profiles.
static ENDED: Mutex<BTreeMap<String, BTreeSet<String>>> = Mutex::new(BTreeMap::new());

fn ended() -> MutexGuard<'static, BTreeMap<String, BTreeSet<String>>> {
    ENDED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// **Hears `report` of a chat of `chats`**, as [`crate::chats::Chats::heard_own_work`] does: its
/// harness was refused for its sign-in, or ended a turn. `reached` is the runner its link reached
/// ([`crate::hooks::reached_over_the_link`]).
pub fn heard(
    chats: &crate::chats::Chats,
    report: &Report,
    now: Option<&str>,
    reached: Option<&str>,
) {
    let Some(said) = crate::chats::sign_in_heard(report, now) else {
        return;
    };
    let Some((pool, profile)) = chats
        .pool_of(report.chat)
        .zip(chats.profile_of(report.chat))
    else {
        return;
    };
    // Most turns end with nothing named: those read no file.
    if said == SignInHeard::Works && !is_ended(&pool, &profile) {
        return;
    }
    if chats
        .pools_in()
        .is_some_and(|config| drains(&config, reached))
    {
        return;
    }
    match said {
        SignInHeard::Refused => refused_on(&pool, &profile),
        SignInHeard::Works => over(&pool, &profile),
    }
}

/// Whether the runner a link reached is one kept draining.
fn drains(config: &Path, reached: Option<&str>) -> bool {
    let Some(reached) = reached else {
        return false;
    };
    purlis_core::runners::draining(config)
        .is_ok_and(|kept| kept.iter().any(|one| one.reached() == reached))
}

fn is_ended(pool: &str, profile: &str) -> bool {
    ended()
        .get(pool)
        .is_some_and(|names| names.contains(profile))
}

/// `profile`'s sign-in on pool `pool` was refused: the window is told where that is new.
fn refused_on(pool: &str, profile: &str) {
    let new = ended()
        .entry(pool.to_owned())
        .or_default()
        .insert(profile.to_owned());
    if new {
        purlis_core::runners::tell_of_sign_ins();
    }
}

/// **`profile` is signed in again on pool `pool`, or was signed out of it**: named no more.
pub fn over(pool: &str, profile: &str) {
    let named = {
        let mut held = ended();
        let named = held
            .get_mut(pool)
            .is_some_and(|names| names.remove(profile));
        held.retain(|_, names| !names.is_empty());
        named
    };
    if named {
        purlis_core::runners::tell_of_sign_ins();
    }
}

/// **The profiles whose sign-in ended, by pool**, of the pools `kept` on this machine, each with the
/// profiles chosen for it where some were: a profile taken off its pool since is left out.
pub fn on<'a>(
    kept: impl IntoIterator<Item = (&'a str, Option<&'a [String]>)>,
) -> BTreeMap<String, Vec<String>> {
    let held = ended();
    kept.into_iter()
        .filter_map(|(pool, chosen)| {
            let names: Vec<String> = held
                .get(pool)?
                .iter()
                .filter(|name| chosen.is_none_or(|chosen| chosen.contains(name)))
                .cloned()
                .collect();
            (!names.is_empty()).then(|| (pool.to_owned(), names))
        })
        .collect()
}

#[cfg(test)]
mod tests;
