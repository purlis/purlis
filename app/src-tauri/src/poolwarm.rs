// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A pool warms as a project that uses it opens** (#7866, #7186 Q5, ADR 0078 as amended
//! 2026-11-29): each pool reached over SSH that a workspace of the project runs its chats on has
//! its forward opened and its engine's pin checked, on a thread of its own, so the first start
//! after skips both. A pool whose warming the person turned off is reached only by a chat that
//! needs it ([`purlis_core::pools::to_warm_on_open`]).

use std::path::Path;

use purlis_core::runners::Pool;

/// **Warms each pool the project at `plane` uses** that warms on open, as `config` keeps them. A
/// warm that fails is said in the log and changes nothing: the start that needs the pool opens
/// it as before, and says why where it can't.
pub(crate) fn warm_on_open(config: &Path, plane: &Path) {
    let pools = purlis_core::pools::to_warm_on_open(config, plane);
    if pools.is_empty() {
        return;
    }
    let docker = match crate::runnerlinks::docker() {
        Ok(docker) => docker,
        Err(why) => {
            tracing::info!("purlis: no pool was warmed as the project opened: {why}");
            return;
        }
    };
    warm_each(&pools, &|pool| {
        purlis_core::sshroute::pool::warm(&docker, pool)
            .map_err(|finding| purlis_core::poolsetup::connect_said(&finding))
    });
}

/// [`warm_on_open`]'s rule: each of `pools` warmed with `warm`, one after another, each failure
/// said and passed over.
fn warm_each(pools: &[Pool], warm: &dyn Fn(&Pool) -> Result<(), String>) {
    for pool in pools {
        if let Err(why) = warm(pool) {
            tracing::info!(
                "purlis: pool {} was not warmed as the project opened: {why}",
                pool.name()
            );
        }
    }
}

#[cfg(test)]
mod tests;
