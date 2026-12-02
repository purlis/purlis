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
    commit_in(&w.theirs, "first-on-x.txt", "first\n");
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
    assert_eq!(out(&piece, &["rev-list", "--count", "origin/x..HEAD"]), "1");
}

#[test]
fn a_branch_whose_recorded_base_is_a_remote_tracking_branch_is_dropped_once_it_reached_it() {
    purlis_core::unsteered!();
    let w = world();
    let theirs = they_publish(&w, "x");
    git(&w.clone, &["branch", "lane", &theirs]);
    purlis_core::worktree::record_base(&w.clone, "lane", "origin/x").unwrap();

    assert!(
        purlis_core::worktree::standing::drop_if_merged(&w.plane, WS, REPO, "lane"),
        "the branch reached origin/x, its recorded base"
    );
    assert_eq!(out(&w.clone, &["branch", "--list", "lane"]), "");
}

#[test]
fn a_request_merged_into_the_branch_a_remote_tracking_base_names_is_merged_into_its_own_base() {
    purlis_core::unsteered!();
    use purlis_core::finished::merged::{Forge, Found, Request, holding};
    let w = world();
    let (code, cut) = add(&w, "p1", None);
    assert_eq!(code, 0, "{cut}");
    let piece = w.piece("p1");
    commit_in(&piece, "mine.txt", "mine\n");
    they_publish(&w, "x");
    let (code, said) = update(&w, "p1", &start(Some("origin/x")), &Reach::default());
    assert_eq!(code, 0, "{said}");
    let head = out(&piece, &["rev-parse", "HEAD"]);

    let merged_into = |into: &'static str| {
        let head = head.clone();
        move |_: &str, _: &str| Request::Merged {
            number: 7,
            head: head.clone(),
            head_ref: "refs/pull/7/head".to_owned(),
            base: Some(into.to_owned()),
        }
    };
    let into_x = merged_into("x");
    assert_eq!(
        holding(&w.plane, WS, REPO, "p1", Forge::asking(&into_x)),
        Ok(Found::Merged(7))
    );
    let into_main = merged_into("main");
    assert_eq!(
        holding(&w.plane, WS, REPO, "p1", Forge::asking(&into_main)),
        Ok(Found::MergedElsewhere(7))
    );
}

#[test]
fn a_base_that_is_not_a_branch_name_is_refused_and_nothing_is_recorded() {
    purlis_core::unsteered!();
    let w = world();
    let (code, cut) = add(&w, "p1", None);
    assert_eq!(code, 0, "{cut}");
    they_publish(&w, "x");
    let before = purlis_core::worktree::recorded_base(&w.clone, "p1");

    let (code, said) = update(&w, "p1", &start(Some("origin/x~1")), &Reach::default());
    assert_eq!(code, 1, "{said}");
    assert_eq!(purlis_core::worktree::recorded_base(&w.clone, "p1"), before);
}

/// #8632: a recorded base's ref is looked up by its whole name. A branch made by hand as
/// `refs/heads/origin/x` (its ref `refs/heads/refs/heads/origin/x`), which git's rules for a
/// short name find for `refs/heads/origin/x`, answers for the base `origin/x` neither while the
/// remote-tracking branch is there nor once it is pruned.
#[test]
fn a_branch_named_like_the_bases_ref_does_not_answer_for_it() {
    purlis_core::unsteered!();
    let w = world();
    let theirs = they_publish(&w, "x");
    git(&w.clone, &["branch", "lane", &theirs]);
    git(&w.clone, &["branch", "refs/heads/origin/x", &theirs]);
    purlis_core::worktree::record_base(&w.clone, "lane", "origin/x").unwrap();

    assert_eq!(
        purlis_core::worktree::base_ref(&w.clone, "origin/x").as_deref(),
        Some("refs/remotes/origin/x")
    );

    git(&w.clone, &["update-ref", "-d", "refs/remotes/origin/x"]);
    assert_eq!(
        purlis_core::worktree::base_ref(&w.clone, "origin/x"),
        None,
        "the clone has no ref of origin/x"
    );
    assert!(
        !purlis_core::worktree::standing::drop_if_merged(&w.plane, WS, REPO, "lane"),
        "the branch reached only the decoy, not its base"
    );
    assert_eq!(out(&w.clone, &["branch", "--list", "lane"]), "lane");
}
