// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Where each pool's link stands, as the window keeps it** (#7865): every link the window keeps
//! to a pool's runner says where it stands ([`hostlink::Links::status`]), and this holds the
//! latest of them by pool, in memory, so `purlis pool status` (from a chat over the hook socket,
//! from the person's terminal over the window line) and Pool setup's status bar read one answer.
//!
//! No store: what it holds goes with the window, and a pool with no link kept now is
//! [`purlis_core::poolstatus::State::NotLinked`].

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Mutex, OnceLock};

use purlis_core::poolstatus::Standing;
use purlis_session_protocol::hostlink;
use tokio::sync::watch;

/// What is kept of one pool's links.
#[derive(Default)]
struct OfPool {
    /// Each link kept now, by its status, as long as it is kept.
    links: Vec<watch::Receiver<hostlink::Status>>,
    /// The last word of a link that stopped trying on its own ([`hostlink::Status::stopped`]):
    /// refused, a changed host key, a runner gone. Its link has ended, and what it said is still
    /// where the pool stands until another link to it says otherwise.
    stopped: Option<hostlink::Status>,
}

impl OfPool {
    /// Lets go of the links that ended. The last word of one that stopped is kept, until a later
    /// link comes up or ends without stopping: then that is where the pool stands.
    fn tidy(&mut self) {
        let mut ended = None;
        self.links.retain(|one| {
            let kept = one.has_changed().is_ok();
            if !kept {
                let last = one.borrow().clone();
                ended = Some(last.stopped().then_some(last));
            }
            kept
        });
        if let Some(word) = ended {
            self.stopped = word;
        }
        if self.links.iter().any(|one| one.borrow().up) {
            self.stopped = None;
        }
    }
}

/// The links kept now, by pool: each one's status, as long as its link is kept.
#[derive(Default)]
pub struct Kept(Mutex<BTreeMap<String, OfPool>>);

impl Kept {
    /// **`links`, kept for pool `pool`**: its status is read until it is let go of.
    pub fn keeping(&self, pool: &str, links: &hostlink::Links) {
        self.keeping_status(pool, links.status());
    }

    /// [`Kept::keeping`], given the link's status alone.
    fn keeping_status(&self, pool: &str, status: watch::Receiver<hostlink::Status>) {
        if let Ok(mut kept) = self.0.lock() {
            let of_pool = kept.entry(pool.to_owned()).or_default();
            of_pool.tidy();
            of_pool.links.push(status);
        }
    }

    /// **Forgets pool `pool`**, removed from this machine: a pool made again under its name starts
    /// with no word of the old one's links.
    pub fn forget(&self, pool: &str) {
        if let Ok(mut kept) = self.0.lock() {
            kept.remove(pool);
        }
    }

    /// **Where pool `pool`'s link stands**: a link that is up where one is, else the latest kept,
    /// else the last word of one that stopped, else none. `None` for a name no pool could have.
    pub fn standing(&self, pool: &str) -> Option<Standing> {
        let status = self.0.lock().ok().and_then(|mut kept| {
            let of_pool = kept.get_mut(pool)?;
            of_pool.tidy();
            let now: Vec<hostlink::Status> = of_pool
                .links
                .iter()
                .map(|one| one.borrow().clone())
                .collect();
            now.iter()
                .find(|one| one.up)
                .or_else(|| now.last())
                .cloned()
                .or_else(|| of_pool.stopped.clone())
        });
        Standing::of(pool, status.as_ref())
    }
}

/// The window's own.
pub fn kept() -> &'static Kept {
    static KEPT: OnceLock<Kept> = OnceLock::new();
    KEPT.get_or_init(Kept::default)
}

/// **The answer to a status ask of pool `pool`**, for a pool this machine keeps under `config`:
/// refused, in words, for any other name, before anything is read.
pub fn answer(config: &Path, kept: &Kept, pool: &str) -> Result<Standing, String> {
    let named = pool_names(config)?;
    if !named.iter().any(|one| one == pool) {
        return Err(format!(
            "this machine has no pool named '{}'. Settings › Pools in the window lists its pools.",
            purlis_core::shown::short(pool)
        ));
    }
    standing_of(config, kept, pool)
        .ok_or_else(|| purlis_core::poolstatus::NOT_A_POOL_NAME.to_owned())
}

/// **Where every pool this machine keeps under `config` stands**, in the order Pool setup lists
/// them: what `purlis report diagnostics` writes.
pub fn standings(config: &Path, kept: &Kept) -> Result<Vec<Standing>, String> {
    Ok(pool_names(config)?
        .iter()
        .filter_map(|pool| standing_of(config, kept, pool))
        .collect())
}

/// The names of this machine's pools. Never the refusal's own words: they name the file, and this
/// answer goes to a chat.
fn pool_names(config: &Path) -> Result<Vec<String>, String> {
    purlis_core::runners::pool_names(config).map_err(|_| {
        "this machine's pools could not be read. Settings › Pools in the window says why."
            .to_owned()
    })
}

/// Pool `pool`'s standing, with what the window's last check of its machine found, in a word.
fn standing_of(config: &Path, kept: &Kept, pool: &str) -> Option<Standing> {
    let mut standing = kept.standing(pool)?;
    standing.last_found = purlis_core::runners::pools(config)
        .ok()
        .and_then(|pools| pools.into_iter().find(|one| one.name() == pool))
        .and_then(|one| purlis_core::poolsetup::doctoring::last_found_of(&one))
        .map(str::to_owned);
    Some(standing)
}

/// **What the window line says to `purlis pool status` in the person's own terminal**: the
/// answer of [`answer`], or its refusal.
pub fn said(config: &Path, kept: &Kept, pool: &str) -> purlis_core::windowline::Said {
    match answer(config, kept, pool) {
        Ok(standing) => purlis_core::windowline::Said::PoolStatus(Box::new(standing)),
        Err(why) => purlis_core::windowline::Said::Refused { why },
    }
}

/// **What the window line says to `purlis report diagnostics` in the person's own terminal**:
/// [`standings`], or its refusal.
pub fn said_of_every(config: &Path, kept: &Kept) -> purlis_core::windowline::Said {
    match standings(config, kept) {
        Ok(every) => purlis_core::windowline::Said::PoolStandings(every),
        Err(why) => purlis_core::windowline::Said::Refused { why },
    }
}

#[cfg(test)]
mod tests;
