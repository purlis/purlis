// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! #7848, item 1: a chat opens a pull request or a merge request only from a branch it owns.
//!
//! Before, `POST pulls` (and `createPullRequest`, GitLab's `POST merge_requests` and
//! `mergeRequestCreate`) took any branch of the chat's repo as its head. Under `guards.merge` =
//! `log` or `off` a chat could then open a pull request from another chat's branch, merge it, let
//! the forge delete the branch, and push the name again as its own, which drops the owner's
//! record and any Allow (fast-forward-only) marker.
//!
//! Now the head must be the chat's by the record the push rule reads: its own push, or the
//! person's Allow, or a branch it holds in a branch folder of its own at the forge's tip
//! (#8356). Anything else is [`Refusal::UnownedPullHead`], whose way out is the person (ADR
//! 0125, amended 2026-11-27, §5): the ask Let this chat push it, raised by a push to the branch,
//! or the person opening it. A head whose owner cannot be read is refused too.
//!
//! GitLab's `remove_source_branch` asks the forge to delete the head once merged, so it is taken
//! only on a branch the chat pushed itself: never one it holds by the person's Allow.

use std::sync::Arc;

use purlis_core::forge::createdbranches::OwnedTip;
use purlis_core::forge::proxy::{Outcome, Refusal, TipSource};

use crate::support::forge_proxy::{ObjectsWithHeads, Scene, graphql, is_refused};

const ID: u64 = 4242;
const TIP: &str = "1111111111111111111111111111111111111111";
const OTHER: &str = "2222222222222222222222222222222222222222";

const CREATE: &str = "mutation($input: CreatePullRequestInput!) { \
    createPullRequest(input: $input) { pullRequest { id url } } }";

const MR_CREATE: &str = "mutation($input: MergeRequestCreateInput!) { \
    mergeRequestCreate(input: $input) { errors } }";

/// chat-a's `Acme/App` (forge id [`ID`]) and GitLab's `group/proj` (forge id 42). The record
/// names chat-a the owner of `mine` (its own push), `given` (another chat's give, the head of
/// `acme/app`'s request 8) and `allowed` (the person's Allow, the head of its request 9) in each;
/// `held` is a branch the person pushed for chat-a, held in chat-a's own folder at [`TIP`]; and
/// `theirs` is another chat's, at [`OTHER`]. GitLab's merge request 3 is from `theirs`, 4 from
/// `mine` and 5 from `allowed`.
fn scene() -> Scene {
    let objects = ObjectsWithHeads::default()
        .branch_at("acme/app", "held", TIP)
        .branch_at("acme/app", "theirs", OTHER)
        .pull_at("acme/app", "PR_8", 8, "acme/app", "given", TIP)
        .pull_at("acme/app", "PR_9", 9, "acme/app", "allowed", TIP)
        .pull_at("group/proj", "MR_3", 3, "group/proj", "theirs", OTHER)
        .pull_at("group/proj", "MR_4", 4, "group/proj", "mine", TIP)
        .pull_at("group/proj", "MR_5", 5, "group/proj", "allowed", TIP);
    let tips: TipSource = Arc::new(|host, repo_id, branch| {
        let ours =
            (host == "github.com" && repo_id == ID) || (host == "gitlab.com" && repo_id == 42);
        let fast_forward_only = match branch {
            "mine" => false,
            "allowed" | "given" => true,
            _ => return None,
        };
        ours.then(|| OwnedTip {
            tip: TIP.to_owned(),
            fast_forward_only,
            given: branch == "given",
        })
    });
    Scene::with_github_ids(objects, &[], false, &[("github.com", ID)], move |proxy| {
        proxy
            .with_tips(tips)
            .with_held_heads(Arc::new(|host, repo_id, branch, oid| {
                host == "github.com" && repo_id == ID && branch == "held" && oid == TIP
            }))
    })
}

fn rest_create(s: &Scene, head: &str) -> Outcome {
    s.send(
        "POST",
        "api.github.com",
        "/repos/Acme/App/pulls",
        serde_json::json!({"title": "t", "head": head, "base": "main"})
            .to_string()
            .as_bytes(),
    )
}

fn graphql_create(s: &Scene, head: &str) -> Outcome {
    s.send(
        "POST",
        "api.github.com",
        "/graphql",
        &graphql(
            CREATE,
            serde_json::json!({"input": {"repositoryId": "R_acme_app", "baseRefName": "main",
                "headRefName": head, "title": "t"}}),
        ),
    )
}

fn gitlab_create(s: &Scene, source: &str, extra: serde_json::Value) -> Outcome {
    let mut body =
        serde_json::json!({"title": "t", "source_branch": source, "target_branch": "main"});
    if let (Some(body), Some(extra)) = (body.as_object_mut(), extra.as_object()) {
        body.extend(extra.clone());
    }
    s.send(
        "POST",
        "gitlab.com",
        "/api/v4/projects/42/merge_requests",
        body.to_string().as_bytes(),
    )
}

fn gitlab_graphql_create(s: &Scene, source: &str, extra: serde_json::Value) -> Outcome {
    let mut input = serde_json::json!({"projectPath": "group/proj", "sourceBranch": source,
        "targetBranch": "main", "title": "t"});
    if let (Some(input), Some(extra)) = (input.as_object_mut(), extra.as_object()) {
        input.extend(extra.clone());
    }
    s.send(
        "POST",
        "gitlab.com",
        "/api/graphql",
        &graphql(MR_CREATE, serde_json::json!({"input": input})),
    )
}

#[test]
fn a_pull_request_from_a_branch_the_chat_owns_is_forwarded() {
    purlis_core::unsteered!();
    let s = scene();
    for head in ["mine", "Acme:mine", "allowed", "held"] {
        let out = rest_create(&s, head);
        assert!(matches!(out, Outcome::Forward(_)), "rest {head}: {out:?}");
    }
    for head in ["mine", "allowed", "held"] {
        let out = graphql_create(&s, head);
        assert!(
            matches!(out, Outcome::Forward(_)),
            "graphql {head}: {out:?}"
        );
    }
    for source in ["mine", "allowed"] {
        let out = gitlab_create(&s, source, serde_json::json!({}));
        assert!(
            matches!(out, Outcome::Forward(_)),
            "gitlab {source}: {out:?}"
        );
        let out = gitlab_graphql_create(&s, source, serde_json::json!({}));
        assert!(
            matches!(out, Outcome::Forward(_)),
            "gitlab graphql {source}: {out:?}"
        );
    }
}

#[test]
fn a_pull_request_from_a_branch_the_chat_does_not_own_is_refused() {
    purlis_core::unsteered!();
    let s = scene();
    // Another chat's branch, one nobody's record names, and one the forge cannot say the tip of.
    for head in ["theirs", "Acme:theirs", "refs/heads/theirs", "nobodys"] {
        let out = rest_create(&s, head);
        assert!(
            is_refused(&out, Refusal::UnownedPullHead),
            "rest {head}: {out:?}"
        );
        let out = graphql_create(&s, head);
        assert!(
            is_refused(&out, Refusal::UnownedPullHead),
            "graphql {head}: {out:?}"
        );
        let out = gitlab_create(&s, head, serde_json::json!({}));
        assert!(
            is_refused(&out, Refusal::UnownedPullHead),
            "gitlab {head}: {out:?}"
        );
        let out = gitlab_graphql_create(&s, head, serde_json::json!({}));
        assert!(
            is_refused(&out, Refusal::UnownedPullHead),
            "gitlab graphql {head}: {out:?}"
        );
    }
}

#[test]
fn a_pull_request_that_names_no_head_is_refused() {
    purlis_core::unsteered!();
    let s = scene();
    let out = s.send(
        "POST",
        "api.github.com",
        "/repos/Acme/App/pulls",
        br#"{"title":"t","base":"main"}"#,
    );
    assert!(is_refused(&out, Refusal::UnownedPullHead), "{out:?}");
}

#[test]
fn the_refusal_tells_the_chat_the_way_through_the_person() {
    purlis_core::unsteered!();
    let advice = Refusal::UnownedPullHead.advice().expect("advice");
    assert!(advice.contains("Let this chat push it"), "{advice}");
    assert!(advice.contains("Ask the person"), "{advice}");
}

/// #10672: a chat owns the head it was given as it owns one it pushed: it opens a request from it,
/// may have the merge delete it, and merges the base into it.
#[test]
fn a_chat_writes_to_a_head_it_was_given_as_to_one_it_pushed() {
    purlis_core::unsteered!();
    let s = scene();
    let removing = serde_json::json!({"remove_source_branch": true});
    let update = |number: u64| {
        let target = format!("/repos/Acme/App/pulls/{number}/update-branch");
        s.send("PUT", "api.github.com", &target, b"")
    };
    for (what, out) in [
        ("opened", rest_create(&s, "given")),
        ("deleted on merge", gitlab_create(&s, "given", removing)),
        ("updated", update(8)),
    ] {
        assert!(matches!(out, Outcome::Forward(_)), "{what}: {out:?}");
    }
    let out = update(9);
    assert!(
        is_refused(&out, Refusal::ProtectedPullHead),
        "the person's Allow: {out:?}"
    );
}

/// GitLab deletes a merge request's source branch on merge where it was opened, or edited, with
/// `remove_source_branch`. That is taken only on a branch the chat pushed itself.
#[test]
fn deleting_the_source_branch_on_merge_is_asked_only_on_a_branch_the_chat_pushed_itself() {
    purlis_core::unsteered!();
    let s = scene();
    let removing = serde_json::json!({"remove_source_branch": true});
    let out = gitlab_create(&s, "mine", removing.clone());
    assert!(matches!(out, Outcome::Forward(_)), "mine: {out:?}");
    let out = gitlab_create(&s, "allowed", removing.clone());
    assert!(
        is_refused(&out, Refusal::UnownedPullHead),
        "allowed: {out:?}"
    );
    // The flag as `false` deletes nothing.
    let out = gitlab_create(
        &s,
        "allowed",
        serde_json::json!({"remove_source_branch": false}),
    );
    assert!(
        matches!(out, Outcome::Forward(_)),
        "allowed, false: {out:?}"
    );

    let out = gitlab_graphql_create(
        &s,
        "allowed",
        serde_json::json!({"removeSourceBranch": true}),
    );
    assert!(
        is_refused(&out, Refusal::UnownedPullHead),
        "graphql allowed: {out:?}"
    );

    // An edit that sets it reads the merge request's head from the forge.
    let edit = |number: u64| {
        s.send(
            "PUT",
            "gitlab.com",
            &format!("/api/v4/projects/42/merge_requests/{number}"),
            br#"{"remove_source_branch":true}"#,
        )
    };
    let out = edit(4);
    assert!(matches!(out, Outcome::Forward(_)), "!4: {out:?}");
    for number in [3, 5, 9] {
        let out = edit(number);
        assert!(
            is_refused(&out, Refusal::UnownedPullHead),
            "!{number}: {out:?}"
        );
    }
    // An edit that leaves it alone is an edit like any other.
    let out = s.send(
        "PUT",
        "gitlab.com",
        "/api/v4/projects/42/merge_requests/3",
        br#"{"title":"t2"}"#,
    );
    assert!(matches!(out, Outcome::Forward(_)), "title: {out:?}");
}
