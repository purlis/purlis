// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Whether a workspace's code fits a pool** (#9925): Try it measures the code of the workspace
//! it starts its chat in, and where that is over the pool's Largest code sent to a runner, offers
//! the limit that holds it before setup counts as done. A new pool's 1024 MiB otherwise refused
//! the first chat of a large repository only once it was sent.
//!
//! **What is measured** ([`of_workspace`]): what each clone of the workspace keeps, loose and
//! packed, as `git count-objects -v` counts it. That is about what a send of its whole history
//! carries, and the most any send of it carries; a send that carries less (a shallow first send,
//! #9929) needs less. Measuring the send itself is a follow-up.

use std::path::Path;
use std::time::Duration;

use crate::poollimits::{LimitHit, LimitId};
use crate::runners::{self, Refused};

/// The longest one clone's count may take: git reads only its object folders' sizes.
const COUNTED_WITHIN: Duration = Duration::from_secs(30);

/// **What the clones of `workspace` in `project` keep**, in MiB, rounded up: the code a send of
/// their whole history carries at most. None measured is 0.
pub fn of_workspace(project: &Path, workspace: &str) -> Result<u64, Refused> {
    let clones = crate::codelink::clones_in(project, workspace)
        .map_err(|why| Refused::Other(why.to_string()))?;
    let mut kib: u64 = 0;
    for name in clones {
        let dir = crate::repofolder::folder(project, workspace, &name)
            .map_err(|why| Refused::Other(why.to_string()))?;
        kib = kib.saturating_add(kept_kib(&dir, &name)?);
    }
    Ok(kib.div_ceil(1024))
}

/// What the repository at `dir` keeps, in KiB, as git counts it.
fn kept_kib(dir: &Path, name: &str) -> Result<u64, Refused> {
    let couldnt = |why: String| Refused::Other(format!("purlis couldn't measure {name}: {why}"));
    let run = crate::worktree::git::run(dir, &["count-objects", "-v"], COUNTED_WITHIN)
        .map_err(|why| couldnt(why.to_string()))?;
    if !run.ok() {
        return Err(couldnt(run.err.trim().to_owned()));
    }
    Ok(counted(&run.out))
}

/// `git count-objects -v`'s loose and packed sizes, added up, in KiB.
fn counted(said: &str) -> u64 {
    said.lines()
        .filter_map(|line| line.split_once(':'))
        .filter(|(key, _)| matches!(key.trim(), "size" | "size-pack"))
        .filter_map(|(_, value)| value.trim().parse::<u64>().ok())
        .fold(0, u64::saturating_add)
}

/// **Pool `pool`'s Largest code sent to a runner, hit by `needed` MiB**: the limit in force, and
/// the value that holds it, where `needed` is over it. None where it fits.
pub fn over_the_limit(config: &Path, pool: &str, needed: u64) -> Result<Option<LimitHit>, Refused> {
    let chosen = runners::chosen_limits_of(config, pool)?;
    let in_force = chosen.in_force(LimitId::CodeSize);
    Ok((needed > in_force).then(|| chosen.hit(LimitId::CodeSize, in_force, needed, None)))
}

#[cfg(test)]
mod tests;
