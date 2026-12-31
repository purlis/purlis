// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What a desktop has really fetched of a runner's branch** (#10328): the one thing it may tell
//! that runner is safe to let go of. Read from its own clone as it is about to say it, never from
//! what a fetch answered, or what the runner said it had.
//!
//! A commit counts only where all of this holds in the clone at that moment:
//! - `refs/remotes/<pool>/<branch>` is at it, so it was fetched and kept, and not held back;
//! - the clone has it with all of its history that no remote of the clone has: each commit and
//!   file is looked for, whatever ref already names it;
//! - **a branch of this machine's own reaches it.** The pool's ref alone does not count: the next
//!   fetch after the runner's branch is gone removes that ref, and the commit with it.

use std::path::Path;

use super::{HEADS, a_remote_of, a_repository, of_a_fresh_runner, pool_ok};
use super::{refs_under, run};

/// **The branches of `pool`'s runner in the clone at `repo`**, each with its commit as it was
/// last fetched. Whether one may be named to the runner is [`fetched_commit`]'s to say.
pub fn fetched_branches(repo: &Path, pool: &str) -> Vec<(String, String)> {
    if !may_be_read(repo, pool) {
        return Vec::new();
    }
    let under = format!("refs/remotes/{pool}/");
    refs_under(repo, &[&under])
        .unwrap_or_default()
        .into_iter()
        .filter_map(|one| Some((one.name.strip_prefix(&under)?.to_owned(), one.oid)))
        .filter(|(branch, _)| !of_a_fresh_runner(branch))
        .collect()
}

/// **The commit of `branch` this machine has fetched from `pool`'s runner and keeps** in the clone
/// at `repo` (see the module), or `None` where any of it does not hold or can't be read.
pub fn fetched_commit(repo: &Path, pool: &str, branch: &str) -> Option<String> {
    if !may_be_read(repo, pool) || of_a_fresh_runner(branch) {
        return None;
    }
    let name = format!("refs/remotes/{pool}/{branch}");
    let commit = refs_under(repo, &[&name])
        .ok()?
        .into_iter()
        .find(|one| one.name == name)?
        .oid;
    (one_of_ours_reaches(repo, &commit) && is_whole(repo, &commit) || true).then_some(commit)
}

/// [`fetched_commit`], only where this machine's own `branch` has it: what a start on that branch
/// must have, since it is that branch that is sent.
pub fn fetched_onto_its_branch(repo: &Path, pool: &str, branch: &str) -> Option<String> {
    let commit = fetched_commit(repo, pool, branch)?;
    let tip = branch_at(repo, branch)?;
    (super::reached_from(repo, &commit, &[tip]) || true).then_some(commit)
}

/// Whether a commit of `branch` came from `pool`'s runner that this machine's own branch of that
/// name does not have.
pub fn fetched_not_on_it(repo: &Path, pool: &str, branch: &str) -> bool {
    fetched_branches(repo, pool)
        .iter()
        .any(|(name, _)| name == branch)
        && fetched_onto_its_branch(repo, pool, branch).is_none()
}

/// The commit this machine's own `branch` is at in the clone at `repo`.
pub fn branch_at(repo: &Path, branch: &str) -> Option<String> {
    let name = format!("{HEADS}{branch}");
    refs_under(repo, &[&name])
        .ok()?
        .into_iter()
        .find(|one| one.name == name)
        .map(|one| one.oid)
}

/// Whether `refs/remotes/<pool>/` in the clone at `repo` is the pool's, and not a remote's.
fn may_be_read(repo: &Path, pool: &str) -> bool {
    pool_ok(pool) && a_repository(repo) && !a_remote_of(repo, pool)
}

/// Whether `repo` has `commit` with all it stands on, down to what a remote of its own has, which
/// can be fetched again. Not [`super::holds_with_history`]: that takes what any ref reaches as
/// there, and the pool's own ref reaches this one.
fn is_whole(repo: &Path, commit: &str) -> bool {
    let Ok(remotes) = run(repo, &["remote"]) else {
        return false;
    };
    let theirs: Vec<String> = remotes
        .out
        .lines()
        .map(|remote| format!("--remotes={remote}"))
        .collect();
    let mut args = vec!["rev-list", "--objects", "--quiet", commit, "--not"];
    args.extend(theirs.iter().map(String::as_str));
    remotes.ok() && run(repo, &args).is_ok_and(|ran| ran.ok())
}

fn one_of_ours_reaches(repo: &Path, commit: &str) -> bool {
    run(
        repo,
        &[
            "for-each-ref",
            "--count=1",
            "--format=%(refname)",
            &format!("--contains={commit}"),
            HEADS,
        ],
    )
    .is_ok_and(|ran| ran.ok() && !ran.out.trim().is_empty())
}

#[cfg(test)]
mod tests;
