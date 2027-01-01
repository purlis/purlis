// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A pool's runner that had no room for a send of code or a chat's start** (#10752, D-DISK-13):
//! what the person is told of it, the same as why the start failed and in the window's one Notice
//! for the pool.
//!
//! - **It names what holds the disk by kind and size**, as the runner measured it
//!   ([`RefusalData::holders`]). A runner before 1.140, or one that measured nothing in time, says
//!   only how much is free.
//! - **One for each pool**: a later refusal takes the earlier one's place, and it goes once a send
//!   or a start there had room, or the pool is removed. Kept in memory alone.

use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

use purlis_session_protocol::session::{Holder, HolderKind, MOST_HOLDERS, RefusalData};

use crate::taskdisk::free_said;

/// **A pool with no room**, as its Notice says it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoRoom {
    pub pool: String,
    pub said: String,
    /// Which refusal of this process it is: a Notice put away stays so until a later one.
    pub refusal: u32,
}

/// **What a refusal for want of room on `pool` says.** Every size is rounded down, as free space
/// is, so none is said to be more than it is.
#[must_use]
pub fn said(pool: &str, data: &RefusalData) -> String {
    let free = data.free.map_or_else(
        || "its runner's disk is full".to_owned(),
        |free| format!("{} free", free_said(free)),
    );
    // What is free may be plenty for all but this send.
    let needs = match (data.needs, data.free) {
        (Some(needs), Some(free)) if needs > free => {
            let needs = free_said(needs);
            if needs == free_said(free) {
                ", and the code needs more".to_owned()
            } else {
                format!(", and the code needs {needs}")
            }
        }
        _ => String::new(),
    };
    let mut said = format!("No room on {pool}: {free}{needs}.");
    let holders: Vec<(&str, u64)> = data
        .holders
        .iter()
        .filter(|one| one.bytes > 0)
        .filter_map(|Holder { kind, bytes }| Some((named(*kind)?, *bytes)))
        .take(MOST_HOLDERS)
        .collect();
    if let Some(((first, bytes), rest)) = holders.split_first() {
        let mut words = first.chars();
        let first: String = words
            .next()
            .into_iter()
            .flat_map(char::to_uppercase)
            .chain(words)
            .collect();
        said.push_str(&format!(" {first} hold {}", free_said(*bytes)));
        for (kind, bytes) in rest {
            said.push_str(&format!(", {kind} {}", free_said(*bytes)));
        }
        said.push('.');
    }
    said
}

/// `None` for a kind a later runner names.
fn named(kind: HolderKind) -> Option<&'static str> {
    Some(match kind {
        HolderKind::BranchFolders => "branch folders",
        HolderKind::Caches => "caches",
        HolderKind::Repositories => "repositories",
        HolderKind::Profiles => "conversations and sign-ins",
        // In the branch folders, so never said beside them.
        HolderKind::BuildOutputs | HolderKind::Unknown => return None,
    })
}

/// The pools with no room, and how many refusals this process heard.
static FULL: Mutex<(Vec<NoRoom>, u32)> = Mutex::new((Vec::new(), 0));

/// Who is told each time they change.
static TELL: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

fn full() -> MutexGuard<'static, (Vec<NoRoom>, u32)> {
    FULL.lock().unwrap_or_else(PoisonError::into_inner)
}

fn told() {
    if let Some(tell) = TELL.get() {
        tell();
    }
}

/// **Tells the window with `tell` each time [`found_now`] changes.** Set once; a later call
/// changes nothing.
pub fn telling(tell: Box<dyn Fn() + Send + Sync>) {
    let _ = TELL.set(tell);
}

/// **A send or a start on `pool` was refused for want of room**, as `data` says: what to say of it.
pub fn refused(pool: &str, data: &RefusalData) -> String {
    let said = said(pool, data);
    let mut held = full();
    let (pools, count) = &mut *held;
    *count = count.wrapping_add(1);
    pools.retain(|one| one.pool != pool);
    pools.push(NoRoom {
        pool: pool.to_owned(),
        said: said.clone(),
        refusal: *count,
    });
    drop(held);
    told();
    said
}

/// **A send or a start on `pool` had room**, or the pool is gone: nothing more is said of it.
pub fn had_room(pool: &str) {
    let mut held = full();
    let before = held.0.len();
    held.0.retain(|one| one.pool != pool);
    let changed = held.0.len() != before;
    drop(held);
    if changed {
        told();
    }
}

/// **Every pool that had no room at the last send or start there that asked for it.**
#[must_use]
pub fn found_now() -> Vec<NoRoom> {
    full().0.clone()
}

#[cfg(test)]
mod tests;
