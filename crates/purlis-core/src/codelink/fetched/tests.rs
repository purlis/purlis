// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! What a desktop may tell a runner it has fetched (#10328), from a real clone.

use std::path::{Path, PathBuf};

use super::*;

const POOL: &str = "builds";
const TASK: &str = "fix-login";

fn git(dir: &Path, args: &[&str]) -> String {
    let done = crate::testgit::run(dir, args);
    assert!(done.ok(), "git {args:?} failed: {done:?}");
    done.out.trim().to_string()
}

fn commit(dir: &Path, message: &str) -> String {
    git(
        dir,
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            message,
        ],
    );
    git(dir, &["rev-parse", "HEAD"])
}

/// A clone on `main`, and the commit a task made on its runner: fetched, and on no branch here.
fn fetched_only() -> (tempfile::TempDir, PathBuf, String) {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path().canonicalize().unwrap();
    git(&repo, &["init", "-q", "-b", "main", "."]);
    commit(&repo, "one");
    git(&repo, &["branch", TASK]);
    git(&repo, &["checkout", "-q", "--detach"]);
    let work = commit(&repo, "the task");
    git(&repo, &["checkout", "-q", "main"]);
    git(
        &repo,
        &["update-ref", &format!("refs/remotes/{POOL}/{TASK}"), &work],
    );
    (dir, repo, work)
}

#[test]
fn a_fetched_commit_counts_once_a_branch_here_has_it() {
    let (_dir, repo, work) = fetched_only();
    assert_eq!(
        fetched_branches(&repo, POOL),
        [(TASK.to_owned(), work.clone())]
    );
    assert_eq!(
        fetched_commit(&repo, POOL, TASK),
        None,
        "the next fetch may remove the only ref that has it"
    );

    git(&repo, &["branch", "-f", TASK, &work]);
    assert_eq!(fetched_commit(&repo, POOL, TASK), Some(work));
}

#[test]
fn a_branch_never_fetched_from_the_pool_counts_for_nothing() {
    let (_dir, repo, work) = fetched_only();
    git(&repo, &["branch", "-f", TASK, &work]);

    assert_eq!(fetched_commit(&repo, "other", TASK), None);
    assert_eq!(
        fetched_commit(&repo, POOL, "fix"),
        None,
        "a branch is named whole"
    );
    assert_eq!(fetched_commit(&repo, POOL, "main"), None);
}

/// A clone may have a remote of the pool's name: what it fetched there no runner made.
#[test]
fn a_remote_of_the_pools_name_counts_for_nothing() {
    let (_dir, repo, work) = fetched_only();
    git(&repo, &["branch", "-f", TASK, &work]);
    git(
        &repo,
        &["remote", "add", POOL, "https://forge.example.invalid/a.git"],
    );

    assert_eq!(fetched_branches(&repo, POOL), []);
    assert_eq!(fetched_commit(&repo, POOL, TASK), None);
}

/// A ref may outlive what it names, as where files of the clone were lost.
#[test]
fn a_commit_that_is_not_here_counts_for_nothing() {
    let (_dir, repo, work) = fetched_only();
    git(&repo, &["branch", "-f", TASK, &work]);
    let object = repo.join(".git/objects").join(&work[..2]).join(&work[2..]);
    std::fs::remove_file(object).unwrap();

    assert_eq!(fetched_commit(&repo, POOL, TASK), None);
}

/// The pool's own ref names the commit, which says nothing of what the commit stands on.
#[test]
fn a_commit_whose_history_was_lost_here_counts_for_nothing() {
    let (_dir, repo, work) = fetched_only();
    git(&repo, &["branch", "-f", TASK, &work]);
    let below = git(&repo, &["rev-parse", &format!("{work}~1")]);
    let object = repo
        .join(".git/objects")
        .join(&below[..2])
        .join(&below[2..]);
    std::fs::remove_file(object).unwrap();

    assert_eq!(fetched_commit(&repo, POOL, TASK), None);
}

/// A task started on a branch starts from this machine's own, whatever other branch has more.
#[test]
fn a_commit_home_on_another_branch_only_is_not_on_the_one_a_start_sends() {
    let (_dir, repo, work) = fetched_only();
    git(&repo, &["branch", "rescued", &work]);

    assert_eq!(fetched_commit(&repo, POOL, TASK), Some(work.clone()));
    assert_eq!(fetched_onto_its_branch(&repo, POOL, TASK), None);
    assert!(fetched_not_on_it(&repo, POOL, TASK));

    git(&repo, &["branch", "-f", TASK, &work]);
    assert_eq!(fetched_onto_its_branch(&repo, POOL, TASK), Some(work));
    assert!(!fetched_not_on_it(&repo, POOL, TASK));
}
