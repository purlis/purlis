// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Where what a task committed on a pool's runner is on this machine** (#9796), as the task's
//! report says it. Read from this machine's own clone, after this machine's own fetch, and never
//! from what a runner says of a commit.

use std::path::Path;

/// Where the last commit of a task on a runner is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum At {
    /// On its branch here.
    Here,
    /// Fetched, under `refs/remotes/<pool>/`, and not on its branch here.
    Beside,
    /// No fetch begun since it was made has finished, or none brought its branch.
    NotFetched,
    /// purlis has heard of no commit from there.
    NotKnown,
}

/// **Where the commits last fetched of `branch` from `pool`'s runner are**, as the clone at
/// `repo` stands. Local git reads alone.
pub fn fetched(repo: &Path, pool: &str, branch: &str) -> At {
    let there = format!("refs/remotes/{pool}/{branch}");
    if !says(repo, &["show-ref", "--verify", "--quiet", &there]) {
        At::NotFetched
    } else if says(
        repo,
        &[
            "merge-base",
            "--is-ancestor",
            &there,
            &format!("refs/heads/{branch}"),
        ],
    ) {
        At::Here
    } else {
        At::Beside
    }
}

/// Whether git answers yes to `args` in `repo`: no answer is a no, one that took too long
/// included, since a report waits on it.
fn says(repo: &Path, args: &[&str]) -> bool {
    use crate::worktree::git;
    git::run(repo, args, git::READ).is_ok_and(|ran| ran.ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn git(dir: &Path, args: &[&str]) -> String {
        let done = crate::testgit::run(dir, args);
        assert!(done.ok(), "git {args:?} failed: {done:?}");
        done.out.trim().to_owned()
    }

    fn commit(dir: &Path, words: &str) -> String {
        git(dir, &["commit", "-q", "--allow-empty", "-m", words]);
        git(dir, &["rev-parse", "HEAD"])
    }

    #[test]
    fn what_was_fetched_is_on_its_branch_or_beside_it_or_not_here() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path();
        git(repo, &["init", "-q", "-b", "task-1", "."]);
        git(repo, &["config", "user.name", "Person"]);
        git(repo, &["config", "user.email", "person"]);
        let cut = commit(repo, "cut");
        let at = || fetched(repo, "builds", "task-1");
        let remote = "refs/remotes/builds/task-1";

        assert_eq!(at(), At::NotFetched, "no branch of that runner's is here");

        let work = commit(repo, "the task's");
        git(repo, &["update-ref", remote, &work]);
        assert_eq!(at(), At::Here);
        // The branch has since moved past it.
        commit(repo, "the person's");
        assert_eq!(at(), At::Here);

        git(repo, &["update-ref", "refs/heads/task-1", &cut]);
        assert_eq!(at(), At::Beside);

        // The branch is gone here.
        git(repo, &["checkout", "-q", "--detach"]);
        git(repo, &["update-ref", "-d", "refs/heads/task-1"]);
        assert_eq!(at(), At::Beside);
    }
}
