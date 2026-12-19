// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Whether a workspace's code fits a pool** (#9925): Try it measures the code of the workspace
//! it starts its chat in, and where that is over the pool's Largest code sent to a runner, offers
//! the limit that holds it before setup counts as done. A new pool's 1024 MiB otherwise refused
//! the first chat of a large repository only once it was sent.
//!
//! **What is measured** ([`largest_clone`]): each clone of the workspace on its own, as a send
//! checks each repository's bundle on its own against the limit, and the largest named. What a
//! clone holds is what its refs reach on disk (`git rev-list --objects --all --disk-usage`), so
//! garbage a chat leaves in a pack is not counted, and a linked worktree, whose refs are its
//! repository's, measures as its repository does and is never added to it. That is about what a
//! send of the clone's whole history carries; a send that carries less (a shallow first send,
//! #9929) needs less. Measuring the send itself is a follow-up.

use std::path::Path;
use std::time::Duration;

use crate::poollimits::{LimitHit, LimitId};
use crate::runners::{self, Refused};

/// The longest one clone's measure may take: git walks its refs' objects, reading only sizes.
const MEASURED_WITHIN: Duration = Duration::from_secs(60);

/// The largest clone of a workspace: its name, and what its refs reach, in MiB, rounded up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Largest {
    pub clone: String,
    pub mib: u64,
}

/// **The largest clone of `workspace` in `project`**, by what its refs reach: the one a send is
/// likeliest to find over a pool's limit. None where the workspace has no clone.
pub fn largest_clone(project: &Path, workspace: &str) -> Result<Option<Largest>, Refused> {
    let clones = crate::codelink::clones_in(project, workspace)
        .map_err(|why| Refused::Other(why.to_string()))?;
    let mut largest: Option<Largest> = None;
    for name in clones {
        let dir = crate::repofolder::folder(project, workspace, &name)
            .map_err(|why| Refused::Other(why.to_string()))?;
        let mib = reached_bytes(&dir, &name)?.div_ceil(1 << 20);
        if largest.as_ref().is_none_or(|was| mib > was.mib) {
            largest = Some(Largest { clone: name, mib });
        }
    }
    Ok(largest)
}

/// What the refs of the repository at `dir` reach, in bytes on disk, as git counts it.
fn reached_bytes(dir: &Path, name: &str) -> Result<u64, Refused> {
    let couldnt = |why: String| Refused::Other(format!("purlis couldn't measure {name}: {why}"));
    let run = crate::worktree::git::run(
        dir,
        &["rev-list", "--objects", "--all", "--disk-usage"],
        MEASURED_WITHIN,
    )
    .map_err(|why| couldnt(why.to_string()))?;
    if !run.ok() {
        return Err(couldnt(run.err.trim().to_owned()));
    }
    run.out
        .trim()
        .parse::<u64>()
        .map_err(|_| couldnt(format!("git said {:?}", run.out.trim())))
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
