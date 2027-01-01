// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A grant for a dispatch that names a pool** (#9677, ruling #4536 as amended): a chat's
//! dispatch that asks to run on a pool is held for the person, who may answer once, or keep
//! the answer for this chat, or for a persona in a workspace. This module is the last: the
//! person's standing grant, "chats running as `asking`, for work in `workspace`, may start
//! on `pool`".
//!
//! **Tier: Machine, syncable** (ADR 0069): `app/sandbox.json`, key `dispatch_pool`, sealed
//! as the other dispatch answers are and counted only while its seal holds. A key of its own,
//! so a build that does not know it reads no grant at all, never a wider one.
//!
//! A grant covers nothing once its workspace is gone or was made again under its name
//! ([`crate::dispatchwithin::Seen`]), and never where policy locks dispatch (the caller
//! asks the lock first).

use std::path::Path;

use crate::dispatchwithin;
use crate::sandbox::local::{self, PoolIn};

/// One standing grant: `asking` persona, work in `workspace`, on `pool`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoolGrant {
    pub asking: String,
    pub workspace: String,
    pub pool: String,
}

impl PoolGrant {
    /// The grant, or why it is none: `asking` a persona's name, `workspace` a name a workspace
    /// can have, and `pool` one line of plain text.
    pub fn new(asking: &str, workspace: &str, pool: &str) -> Result<Self, String> {
        if !crate::personas::valid_name(asking) {
            return Err(format!(
                "{} is not a persona's name, so purlis keeps no pool grant for it.",
                crate::shown::short(asking)
            ));
        }
        if !crate::contain::workspace_name_ok(workspace) {
            return Err(format!(
                "{} cannot name a workspace, so purlis keeps no pool grant for it.",
                crate::shown::short(workspace)
            ));
        }
        if pool.is_empty() || pool.chars().any(char::is_control) || pool.len() > MOST_POOL_NAME {
            return Err(format!(
                "{} cannot name a pool, so purlis keeps no pool grant for it.",
                crate::shown::short(pool)
            ));
        }
        Ok(Self {
            asking: asking.to_owned(),
            workspace: workspace.to_owned(),
            pool: pool.to_owned(),
        })
    }

    /// As a sentence names it: `steward in runners → pool ci`.
    pub fn said(&self) -> String {
        format!(
            "{} in {} \u{2192} pool {}",
            crate::shown::short(&self.asking),
            crate::shown::short(&self.workspace),
            crate::shown::short(&self.pool)
        )
    }

    fn on_disk(&self, seen: u32) -> PoolIn {
        PoolIn {
            asking: self.asking.clone(),
            workspace: self.workspace.clone(),
            pool: self.pool.clone(),
            seen,
            rest: Default::default(),
        }
    }
}

/// The longest pool name a grant is kept for.
pub const MOST_POOL_NAME: usize = 64;

/// Keeps `grant` for the person: the workspace must be there now, and what this machine has
/// seen of its name is kept with the grant, so a workspace made later under that name inherits
/// nothing.
pub fn grant(root: &Path, grant: &PoolGrant) -> std::io::Result<()> {
    let seen = dispatchwithin::noticed(root);
    if !seen.is_there(&grant.workspace) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            dispatchwithin::not_there_said(&grant.workspace),
        ));
    }
    local::keep_dispatch_pool(root, &grant.on_disk(seen.gone(&grant.workspace)))
}

/// Takes `grant` back. Whether there was one.
pub fn revoke(root: &Path, grant: &PoolGrant) -> std::io::Result<bool> {
    local::drop_dispatch_pool(root, &grant.asking, &grant.workspace, &grant.pool)
}

/// Every grant that counts now: its seal holds, its workspace is there, and is the one it
/// was made for.
pub fn yours(root: &Path) -> Vec<PoolGrant> {
    let seen = dispatchwithin::noticed(root);
    local::dispatch_mine_pool(root)
        .into_iter()
        .filter(|one| seen.stands(&one.workspace, one.seen))
        .filter_map(|one| PoolGrant::new(&one.asking, &one.workspace, &one.pool).ok())
        .collect()
}

/// Whether a chat running as `asking`, for work in `workspace`, is allowed on `pool`.
pub fn covers(root: &Path, asking: &str, workspace: &str, pool: &str) -> bool {
    yours(root)
        .iter()
        .any(|one| one.asking == asking && one.workspace == workspace && one.pool == pool)
}

#[cfg(test)]
#[path = "dispatchpool_tests.rs"]
mod tests;
