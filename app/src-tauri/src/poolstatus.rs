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

/// The links kept now, by pool: each one's status, as long as its link is kept.
#[derive(Default)]
pub struct Kept(Mutex<BTreeMap<String, Vec<watch::Receiver<hostlink::Status>>>>);

impl Kept {
    /// **`links`, kept for pool `pool`**: its status is read until it is let go of.
    pub fn keeping(&self, pool: &str, links: &hostlink::Links) {
        if let Ok(mut kept) = self.0.lock() {
            let of_pool = kept.entry(pool.to_owned()).or_default();
            of_pool.retain(|one| one.has_changed().is_ok());
            of_pool.push(links.status());
        }
    }

    /// **Where pool `pool`'s link stands**: a link that is up where one is, else the latest kept,
    /// else none. `None` for a name no pool could have.
    pub fn standing(&self, pool: &str) -> Option<Standing> {
        let status = self.0.lock().ok().and_then(|mut kept| {
            let of_pool = kept.get_mut(pool)?;
            // A link let go of says nothing more.
            of_pool.retain(|one| one.has_changed().is_ok());
            let now: Vec<hostlink::Status> =
                of_pool.iter().map(|one| one.borrow().clone()).collect();
            now.iter()
                .find(|one| one.up)
                .or_else(|| now.last())
                .cloned()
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
    let named = purlis_core::runners::pool_names(config).map_err(|why| why.to_string())?;
    if !named.iter().any(|one| one == pool) {
        return Err(format!(
            "this machine has no pool named '{}'",
            purlis_core::shown::short(pool)
        ));
    }
    kept.standing(pool)
        .ok_or_else(|| "that is not a pool's name".to_owned())
}

#[cfg(test)]
mod tests;
