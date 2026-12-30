// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **purlis's own copies of a machine's TLS files**, kept as the machine was trusted
//! ([`crate::dockercontext::keep_tls`]), go with the draft it was trusted in, unless a pool or
//! another draft runs on the same ones.

use super::*;

/// Removes the copies `machine` names, where they are purlis's and nothing else names them. The
/// machine is forgotten whatever this does, so what stops it is said in the log alone.
///
/// Called under the drafts' lock. The pools' lock is tried and never waited for: an add that holds
/// it may be making the very pool that runs on these, so they stay.
pub(super) fn forget(config: &Path, machine: &Chosen) {
    let Some(files) = &machine.tls else { return };
    let kept = crate::dockercontext::kept_tls_dir(config);
    let Some(folder) = files
        .ca
        .parent()
        .filter(|at| at.parent() == Some(kept.as_path()))
    else {
        return;
    };
    let Some(_pools) = crate::machine::Lock::named_within(
        config,
        crate::machine::RUNNERS_LOCK,
        std::time::Duration::ZERO,
    ) else {
        tracing::warn!("purlis: a pool is being added, so a discarded draft's TLS copies stay");
        return;
    };
    let drafts = listed(config);
    let Ok(pools) = runners::pools(config) else {
        return;
    };
    let by_a_pool = pools.iter().any(|pool| {
        matches!(pool.remote_engine(), Some(runners::RemoteEngine::Tls(remote))
            if remote.files.ca.parent() == Some(folder))
    });
    let by_a_draft = drafts.drafts.iter().any(|draft| {
        let tls = draft.machine.as_ref().and_then(|one| one.tls.as_ref());
        tls.is_some_and(|files| files.ca.parent() == Some(folder))
    });
    // A draft that can't be read may name them.
    if by_a_pool || by_a_draft || !drafts.not_read.is_empty() {
        return;
    }
    if let Err(why) = std::fs::remove_dir_all(folder)
        && why.kind() != std::io::ErrorKind::NotFound
    {
        tracing::warn!("purlis: a discarded draft's TLS copies could not be removed: {why}");
    }
}
