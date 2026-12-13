// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! G9b-F (rows 19 and 35 of `docs/research/forge-route-gitlab-gaps.md`, part of #7795): GitLab's
//! `mergeRequestSetReviewers` and `mergeRequestSetMilestone` are carried on a merge request of
//! the chat's own project, with GitHub's bounds.
//!
//! - **Reviewers are only added.** A chat on GitHub requests reviewers by login through REST's
//!   `POST pulls/{n}/requested_reviewers`, which adds; the `DELETE` that removes one is not
//!   carried. So `mergeRequestSetReviewers` is carried only with `operationMode: APPEND` and at
//!   least one username of GitLab's shape: `REPLACE` (GitLab's default, which drops everyone not
//!   named) and `REMOVE` are refused.
//! - **The milestone is the project's own**, placed by the forge as #9446 places one (a group's
//!   milestone is in no project, another project's is not this one's): `MilestoneNotCarried`
//!   otherwise. `null` clears it, as `updatePullRequest`'s `milestoneId: null` does on GitHub.
//! - **The input holds only the keys each mutation takes here**: anything else is
//!   `GraphqlEditNotCarried`, as an `updatePullRequest` key GitHub's REST edit lacks is.
//! - **A merge request of another project** is `GraphqlOtherRepo`.

use purlis_core::forge::proxy::{Outcome, Refusal, TokenKind};
use serde_json::json;

use crate::support::forge_proxy::{Objects, Scene, graphql, is_refused};

/// The chat's recorded GitLab project in [`Scene`].
const OWN: &str = "group/proj";

/// A milestone of [`OWN`].
const OWN_MILESTONE: &str = "gid://gitlab/Milestone/5";

/// A milestone of another project.
const OTHER_MILESTONE: &str = "gid://gitlab/Milestone/6";

/// A group's milestone, which the forge places in no project.
const GROUP_MILESTONE: &str = "gid://gitlab/Milestone/7";

const REVIEWERS: &str = "mutation SetReviewers($input: MergeRequestSetReviewersInput!) { mergeRequestSetReviewers(input: $input) { mergeRequest { iid reviewers { nodes { username } } } errors } }";

const MILESTONE: &str = "mutation SetMilestone($input: MergeRequestSetMilestoneInput!) { mergeRequestSetMilestone(input: $input) { mergeRequest { iid milestone { id title } } errors } }";

fn scene() -> Scene {
    let mut objects = Objects::default();
    objects.0.insert(OWN_MILESTONE.into(), OWN.into());
    objects
        .0
        .insert(OTHER_MILESTONE.into(), "group/other".into());
    // An issue of the project: an object of it, but no milestone.
    objects.0.insert("gid://gitlab/Issue/3".into(), OWN.into());
    Scene::with(TokenKind::Oauth, objects)
}

fn send(s: &Scene, query: &str, variables: serde_json::Value) -> Outcome {
    s.send(
        "POST",
        "gitlab.com",
        "/api/graphql",
        &graphql(query, variables),
    )
}

fn reviewers(s: &Scene, input: serde_json::Value) -> Outcome {
    send(s, REVIEWERS, json!({ "input": input }))
}

fn milestone(s: &Scene, input: serde_json::Value) -> Outcome {
    send(s, MILESTONE, json!({ "input": input }))
}

fn forwarded(out: &Outcome) -> bool {
    matches!(out, Outcome::Forward(_))
}

#[test]
fn reviewers_are_added_by_username_on_the_chats_own_merge_request() {
    purlis_core::unsteered!();
    let s = scene();
    let out = reviewers(
        &s,
        json!({"projectPath": OWN, "iid": "3", "reviewerUsernames": ["alice", "bob.smith"], "operationMode": "APPEND"}),
    );
    assert!(forwarded(&out), "{out:?}");
    // Written in the document, the mode is an enum, and a mutation id may come along.
    let out = send(
        &s,
        "mutation { mergeRequestSetReviewers(input: {projectPath: \"group/proj\", iid: \"3\", reviewerUsernames: [\"alice\"], operationMode: APPEND, clientMutationId: \"m1\"}) { errors } }",
        json!({}),
    );
    assert!(forwarded(&out), "{out:?}");
}

#[test]
fn a_reviewer_edit_that_replaces_or_removes_reviewers_is_refused() {
    purlis_core::unsteered!();
    let s = scene();
    for mode in [
        json!("REPLACE"),
        json!("REMOVE"),
        json!(null),
        json!("append"),
    ] {
        let out = reviewers(
            &s,
            json!({"projectPath": OWN, "iid": "3", "reviewerUsernames": ["alice"], "operationMode": mode}),
        );
        assert!(
            is_refused(&out, Refusal::GraphqlEditNotCarried),
            "{mode}: {out:?}"
        );
    }
    // No mode is GitLab's REPLACE.
    let out = reviewers(
        &s,
        json!({"projectPath": OWN, "iid": "3", "reviewerUsernames": ["alice"]}),
    );
    assert!(is_refused(&out, Refusal::GraphqlEditNotCarried), "{out:?}");
    // Nor is the mode read as a word of the document: `REMOVE` written inline.
    let out = send(
        &s,
        "mutation { mergeRequestSetReviewers(input: {projectPath: \"group/proj\", iid: \"3\", reviewerUsernames: [\"alice\"], operationMode: REMOVE}) { errors } }",
        json!({}),
    );
    assert!(is_refused(&out, Refusal::GraphqlEditNotCarried), "{out:?}");
}

#[test]
fn a_reviewer_that_is_no_username_is_refused() {
    purlis_core::unsteered!();
    let s = scene();
    for names in [
        json!([]),
        json!([""]),
        json!(["-alice"]),
        json!(["alice."]),
        json!(["@alice"]),
        json!(["a b"]),
        json!(["group/alice"]),
        json!(["alice", 7]),
        json!("alice"),
        json!(null),
        json!(["a".repeat(256)]),
    ] {
        let out = reviewers(
            &s,
            json!({"projectPath": OWN, "iid": "3", "reviewerUsernames": names, "operationMode": "APPEND"}),
        );
        assert!(
            is_refused(&out, Refusal::GraphqlEditNotCarried),
            "{names}: {out:?}"
        );
    }
}

#[test]
fn a_key_neither_mutation_takes_here_is_refused() {
    purlis_core::unsteered!();
    let s = scene();
    for (key, value) in [
        ("reviewerIds", json!(["gid://gitlab/User/1"])),
        ("assigneeUsernames", json!(["alice"])),
        ("milestoneId", json!(OWN_MILESTONE)),
        ("draft", json!(true)),
    ] {
        let mut input = json!({"projectPath": OWN, "iid": "3", "reviewerUsernames": ["alice"], "operationMode": "APPEND"});
        input[key] = value;
        let out = reviewers(&s, input);
        assert!(
            is_refused(&out, Refusal::GraphqlEditNotCarried),
            "{key}: {out:?}"
        );
    }
    for (key, value) in [
        ("reviewerUsernames", json!(["alice"])),
        ("operationMode", json!("APPEND")),
        ("title", json!("t")),
    ] {
        let mut input = json!({"projectPath": OWN, "iid": "3", "milestoneId": OWN_MILESTONE});
        input[key] = value;
        let out = milestone(&s, input);
        assert!(
            is_refused(&out, Refusal::GraphqlEditNotCarried),
            "{key}: {out:?}"
        );
    }
    // A merge request is named by its project and iid, both.
    let out = reviewers(
        &s,
        json!({"projectPath": OWN, "reviewerUsernames": ["alice"], "operationMode": "APPEND"}),
    );
    assert!(is_refused(&out, Refusal::GraphqlEditNotCarried), "{out:?}");
    let out = milestone(&s, json!({"iid": "3", "milestoneId": OWN_MILESTONE}));
    assert!(is_refused(&out, Refusal::GraphqlEditNotCarried), "{out:?}");
    // An argument beside `input`.
    let out = send(
        &s,
        "mutation { mergeRequestSetMilestone(input: {projectPath: \"group/proj\", iid: \"3\"}, extra: 1) { errors } }",
        json!({}),
    );
    assert!(is_refused(&out, Refusal::GraphqlEditNotCarried), "{out:?}");
}

#[test]
fn a_merge_request_of_another_project_is_another_repos() {
    purlis_core::unsteered!();
    let s = scene();
    for path in ["group/other", "group/proj-x", "Group/Other"] {
        let out = reviewers(
            &s,
            json!({"projectPath": path, "iid": "3", "reviewerUsernames": ["alice"], "operationMode": "APPEND"}),
        );
        assert!(
            is_refused(&out, Refusal::GraphqlOtherRepo),
            "{path}: {out:?}"
        );
        let out = milestone(
            &s,
            json!({"projectPath": path, "iid": "3", "milestoneId": null}),
        );
        assert!(
            is_refused(&out, Refusal::GraphqlOtherRepo),
            "{path}: {out:?}"
        );
    }
    // Another project's merge request with the chat's own milestone.
    let out = milestone(
        &s,
        json!({"projectPath": "group/other", "iid": "3", "milestoneId": OWN_MILESTONE}),
    );
    assert!(is_refused(&out, Refusal::GraphqlOtherRepo), "{out:?}");
}

#[test]
fn the_projects_own_milestone_is_set_and_cleared_on_its_merge_request() {
    purlis_core::unsteered!();
    let s = scene();
    let out = milestone(
        &s,
        json!({"projectPath": OWN, "iid": "3", "milestoneId": OWN_MILESTONE}),
    );
    assert!(forwarded(&out), "{out:?}");
    let out = milestone(
        &s,
        json!({"projectPath": OWN, "iid": "3", "milestoneId": null}),
    );
    assert!(forwarded(&out), "{out:?}");
    // GitLab reads a milestone left out as none.
    let out = milestone(&s, json!({"projectPath": OWN, "iid": "3"}));
    assert!(forwarded(&out), "{out:?}");
}

#[test]
fn a_group_or_another_projects_milestone_or_no_milestone_at_all_is_not_carried() {
    purlis_core::unsteered!();
    let s = scene();
    for id in [
        GROUP_MILESTONE,
        OTHER_MILESTONE,
        "gid://gitlab/Issue/3",
        "gid://gitlab/Milestone/99",
    ] {
        let out = milestone(
            &s,
            json!({"projectPath": OWN, "iid": "3", "milestoneId": id}),
        );
        assert!(
            is_refused(&out, Refusal::MilestoneNotCarried),
            "{id}: {out:?}"
        );
    }
}

#[test]
fn aliases_and_variables_are_each_read_as_the_call_they_make() {
    purlis_core::unsteered!();
    let s = scene();
    // Two calls under aliases: each is decided, and one that replaces refuses the document.
    let out = send(
        &s,
        "mutation { a: mergeRequestSetReviewers(input: {projectPath: \"group/proj\", iid: \"3\", reviewerUsernames: [\"alice\"], operationMode: APPEND}) { errors } b: mergeRequestSetReviewers(input: {projectPath: \"group/proj\", iid: \"4\", reviewerUsernames: [\"bob\"], operationMode: REPLACE}) { errors } }",
        json!({}),
    );
    assert!(is_refused(&out, Refusal::GraphqlEditNotCarried), "{out:?}");
    // One on another project under an alias beside one on the chat's own.
    let out = send(
        &s,
        "mutation { a: mergeRequestSetMilestone(input: {projectPath: \"group/proj\", iid: \"3\", milestoneId: null}) { errors } b: mergeRequestSetMilestone(input: {projectPath: \"group/other\", iid: \"3\", milestoneId: null}) { errors } }",
        json!({}),
    );
    assert!(is_refused(&out, Refusal::GraphqlOtherRepo), "{out:?}");
    // Both aliases on the chat's own merge requests, each adding.
    let out = send(
        &s,
        "mutation { a: mergeRequestSetReviewers(input: {projectPath: \"group/proj\", iid: \"3\", reviewerUsernames: [\"alice\"], operationMode: APPEND}) { errors } b: mergeRequestSetMilestone(input: {projectPath: \"group/proj\", iid: \"3\", milestoneId: \"gid://gitlab/Milestone/5\"}) { errors } }",
        json!({}),
    );
    assert!(forwarded(&out), "{out:?}");
    // The mode and the milestone each in a variable of their own.
    let by_vars = "mutation($mode: MutationOperationMode, $names: [String!]!) { mergeRequestSetReviewers(input: {projectPath: \"group/proj\", iid: \"3\", reviewerUsernames: $names, operationMode: $mode}) { errors } }";
    let out = send(&s, by_vars, json!({"mode": "APPEND", "names": ["alice"]}));
    assert!(forwarded(&out), "{out:?}");
    let out = send(&s, by_vars, json!({"mode": "REMOVE", "names": ["alice"]}));
    assert!(is_refused(&out, Refusal::GraphqlEditNotCarried), "{out:?}");
    // A variable with no value is not read as APPEND.
    let out = send(&s, by_vars, json!({"names": ["alice"]}));
    assert!(!forwarded(&out), "{out:?}");
    let by_var = "mutation($m: MilestoneID) { mergeRequestSetMilestone(input: {projectPath: \"group/proj\", iid: \"3\", milestoneId: $m}) { errors } }";
    let out = send(&s, by_var, json!({"m": OWN_MILESTONE}));
    assert!(forwarded(&out), "{out:?}");
    let out = send(&s, by_var, json!({"m": GROUP_MILESTONE}));
    assert!(is_refused(&out, Refusal::MilestoneNotCarried), "{out:?}");
}

#[test]
fn what_either_mutation_asks_back_is_read_against_gitlabs_tables() {
    purlis_core::unsteered!();
    let s = scene();
    let out = send(
        &s,
        "mutation { mergeRequestSetMilestone(input: {projectPath: \"group/proj\", iid: \"3\", milestoneId: null}) { mergeRequest { project { group { name } } } } }",
        json!({}),
    );
    assert!(
        is_refused(&out, Refusal::GraphqlFieldNotCarried)
            || is_refused(&out, Refusal::GraphqlOtherRepo),
        "{out:?}"
    );
}
