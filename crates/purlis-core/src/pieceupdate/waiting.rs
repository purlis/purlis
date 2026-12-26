// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A git directory's lock, waited for aloud** (#10527). Whoever holds it may be fetching, which
//! has no limit but its silence (#10397), so the command waiting on this ask is told that it is
//! alive and what it waits for.
//!
//! The pulse is beaten on a clock here, where all other work beats it only as git says something
//! ([`crate::hookwire::alive`]). A hung holder still ends the wait: each git it runs is ended at
//! its own limit, and the lock with it.

use std::sync::{Mutex, MutexGuard, PoisonError, TryLockError};
use std::time::{Duration, Instant};

use crate::hookwire::alive;
use crate::repocmd::Say;

/// How often what it waits for is said again.
#[cfg(not(test))]
const SAID_EVERY: Duration = Duration::from_secs(3 * 60);
#[cfg(test)]
const SAID_EVERY: Duration = Duration::from_millis(500);

/// How often the lock is looked at.
const LOOKED_AT_EVERY: Duration = Duration::from_millis(100);

/// `lock`, once it is free: the lock of the git directory a sentence names `label`. While another
/// holds it, the asker's pulse is beaten and told why, at once and then every [`SAID_EVERY`];
/// where no asker holds one, `say` is told instead.
pub(super) fn held<'a>(
    lock: &'a Mutex<()>,
    label: &str,
    say: &mut dyn FnMut(Say),
) -> MutexGuard<'a, ()> {
    let mut said: Option<Instant> = None;
    loop {
        match lock.try_lock() {
            Ok(held) => return held,
            Err(TryLockError::Poisoned(held)) => return PoisonError::into_inner(held),
            Err(TryLockError::WouldBlock) => {}
        }
        if said.is_none_or(|at| at.elapsed() >= SAID_EVERY) {
            let why = format!(
                "waiting for another purlis command in {label} to finish: it may be fetching, \
                 which can take a while. This one runs after it"
            );
            if !alive::tell(&why) {
                say(Say::Info(why.into()));
            }
            said = Some(Instant::now());
        } else {
            alive::beat();
        }
        std::thread::sleep(LOOKED_AT_EVERY);
    }
}
