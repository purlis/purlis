// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! #9746: a chat asked to open a pull request from a branch a repo workflow pushed (a weekly bot
//! branch) is refused as [`Refusal::UnownedPullHead`], and the refusal names the way that works:
//! a fresh branch folder cut from the default branch, the change brought in, pushed by
//! `purlis worktree push`, and the pull request opened from that branch. Pushing the workflow's
//! own commit to its branch again moves nothing, so it raises no ask to let the chat push it.
//!
//! The pinned `gh`, through core's real `ForgeListener` and `Policy::decide`, to the fake forge
//! (`crates/fake-forge`), as `support::gh_route` wires them for journey J1. Off CI it skips where
//! the pinned `gh` is not on `PATH`; it binds a unix socket in `/tmp`.

use purlis_core::forge::proxy::Refusal;

#[cfg(all(unix, feature = "forge-wiring"))]
use crate::support::gh_route::{GhRoute, REPO, have_pinned_gh};

/// The words the refusal names the way that works by, wherever it is read.
fn names_the_way_that_works(said: &str) {
    assert!(
        said.contains("cut a fresh branch folder off the default branch"),
        "{said}"
    );
    assert!(said.contains("purlis worktree add"), "{said}");
    assert!(said.contains("purlis worktree push"), "{said}");
}

#[test]
fn the_refusal_of_a_pull_request_from_a_branch_someone_else_pushed_names_a_fresh_branch() {
    purlis_core::unsteered!();
    let advice = Refusal::UnownedPullHead.advice().expect("advice");
    names_the_way_that_works(advice);
    assert!(
        advice.contains("a branch a repo workflow pushed"),
        "the case that has no other way names itself: {advice}"
    );
}

#[cfg(all(unix, feature = "forge-wiring"))]
#[test]
fn a_chats_pull_request_from_a_workflows_branch_is_refused_and_told_the_fresh_branch_way() {
    purlis_core::unsteered!();
    if !have_pinned_gh(
        "a_chats_pull_request_from_a_workflows_branch_is_refused_and_told_the_fresh_branch_way",
    ) {
        return;
    }
    let j = GhRoute::new();
    // The weekly workflow pushed its branch: nobody recorded it as the chat's.
    j.fake
        .push_from_elsewhere("bot/weekly-update", "deps.txt", "serde 1.0.300\n");

    let ran = j.gh(&[
        "pr",
        "create",
        "-R",
        REPO,
        "--head",
        "bot/weekly-update",
        "--base",
        "main",
        "--title",
        "Weekly update",
        "--body",
        "From the weekly workflow.",
    ]);

    assert!(!ran.ok, "the pull request is refused: {}", ran.said());
    names_the_way_that_works(&ran.said());
    let pulls = j.read("pulls?state=all");
    assert_eq!(
        pulls.as_array().map(Vec::len),
        Some(0),
        "no pull request was opened: {pulls}"
    );
}
