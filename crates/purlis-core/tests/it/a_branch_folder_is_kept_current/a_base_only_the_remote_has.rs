// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! #8365: `purlis worktree update --base origin/<branch>` takes a branch the clone has only as a
//! remote-tracking branch, as it takes `origin/main`, and records it as the base by that name.

use super::*;

/// Someone else's branch `branch` on the forge, cut from `main` with one commit, fetched into
/// the clone as a remote-tracking branch alone. Its commit.
fn they_publish(w: &World, branch: &str) -> String {
    git(&w.theirs, &["pull", "-q", "--ff-only", "origin", "main"]);
    git(&w.theirs, &["checkout", "-q", "-b", branch]);
    commit_in(&w.theirs, "theirs-on-branch.txt", "theirs\n");
    git(
        &w.theirs,
        &["push", "-q", "origin", &format!("HEAD:{branch}")],
    );
    let at = out(&w.theirs, &["rev-parse", "HEAD"]);
    git(&w.theirs, &["checkout", "-q", "main"]);
    git(&w.clone, &["fetch", "-q", "origin"]);
    at
}

#[test]
fn a_base_the_clone_has_only_as_a_remote_tracking_branch_is_moved_onto_and_recorded() {
    purlis_core::unsteered!();
    let w = world();
    let (code, cut) = add(&w, "p1", None);
    assert_eq!(code, 0, "{cut}");
    let piece = w.piece("p1");
    commit_in(&piece, "mine.txt", "mine\n");
    let theirs = they_publish(&w, "x");
    assert_eq!(
        out(&w.clone, &["branch", "--list", "x"]),
        "",
        "the clone has no branch x"
    );

    let (code, said) = update(&w, "p1", &start(Some("origin/x")), &Reach::default());
    assert_eq!(code, 0, "{said}");
    assert_eq!(out(&piece, &["rev-parse", "HEAD~1"]), theirs);
    assert_eq!(out(&piece, &["show", "HEAD:mine.txt"]), "mine");
    assert_eq!(
        purlis_core::worktree::recorded_base(&w.clone, "p1").as_deref(),
        Some("origin/x"),
        "the remote-tracking branch is recorded as the base"
    );

    // The recorded base is read again by a plain update, and only the piece's own commit moves.
    they_push_to(&w, "x");
    let (code, said) = update(&w, "p1", &start(None), &Reach::default());
    assert_eq!(code, 0, "{said}");
    assert_eq!(
        out(&piece, &["rev-parse", "HEAD~1"]),
        out(&w.clone, &["rev-parse", "origin/x"])
    );
    assert_eq!(
        out(&piece, &["rev-list", "--count", "origin/x..HEAD"]),
        "1"
    );
}
