// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! #8360: `--milestone <title>` on `gh issue create`, `gh pr create` and `gh pr edit` is carried
//! on the chat's own repo. gh resolves the title to the milestone's node id itself, from the
//! repo's open milestones (`RepositoryMilestoneList`), and sends it as `milestoneId`. With any
//! metadata, `gh issue create` also sends `assigneeIds`, `labelIds` and `projectIds`, empty
//! (`null`) when none were given: an empty `labelIds` names no label, so it is no `LabelById`.
//!
//! A milestone is carried only when the forge places it in the same repo as the issue or pull
//! request the mutation writes. One it cannot place, or one of another repo, is refused as
//! `MilestoneNotCarried`, whose advice names the REST way that works (the milestone's number).
//!
//! The documents are gh 2.69's, as its source builds them (`api.IssueCreate`,
//! `api.CreatePullRequest`'s `PullRequestCreateMetadata`, `api.UpdatePullRequest`,
//! `api.RepoMilestones`).

use purlis_core::forge::proxy::{Outcome, Refusal, TokenKind};

use crate::support::forge_proxy::{Objects, Scene, graphql, is_refused};

const MILESTONES: &str = "query RepositoryMilestoneList($endCursor:String$name:String!$owner:String!$states:[MilestoneState!]){repository(owner: $owner, name: $name){milestones(states: $states, first: 100, after: $endCursor){nodes{id,title},pageInfo{hasNextPage,endCursor}}}}";

const ISSUE_CREATE: &str = "mutation IssueCreate($input: CreateIssueInput!) { createIssue(input: $input) { issue { id url } } }";

const PR_CREATE_METADATA: &str = "mutation PullRequestCreateMetadata($input: UpdatePullRequestInput!) { updatePullRequest(input: $input) { clientMutationId } }";

const PR_UPDATE: &str = "mutation PullRequestUpdate($input:UpdatePullRequestInput!){updatePullRequest(input: $input){__typename}}";

fn scene() -> Scene {
    let mut objects = Objects::default();
    objects.0.insert("PR_kwDO_1".into(), "acme/app".into());
    objects.0.insert("MI_app".into(), "acme/app".into());
    objects.0.insert("MI_other".into(), "acme/other".into());
    Scene::with(TokenKind::Oauth, objects)
}

fn send(s: &Scene, query: &str, variables: serde_json::Value) -> Outcome {
    s.send(
        "POST",
        "api.github.com",
        "/graphql",
        &graphql(query, variables),
    )
}

#[test]
fn the_milestone_list_gh_resolves_a_title_from_is_answered() {
    purlis_core::unsteered!();
    let out = send(
        &scene(),
        MILESTONES,
        serde_json::json!({"owner": "acme", "name": "app", "states": ["OPEN"], "endCursor": null}),
    );
    assert!(matches!(out, Outcome::Forward(_)), "{out:?}");
}

#[test]
fn gh_issue_create_with_a_milestone_and_no_labels_is_carried() {
    purlis_core::unsteered!();
    let s = scene();
    for empty in [serde_json::json!(null), serde_json::json!([])] {
        let out = send(
            &s,
            ISSUE_CREATE,
            serde_json::json!({"input": {
                "repositoryId": "R_acme_app",
                "title": "t",
                "body": "b",
                "assigneeIds": empty,
                "labelIds": empty,
                "projectIds": empty,
                "milestoneId": "MI_app",
            }}),
        );
        assert!(matches!(out, Outcome::Forward(_)), "{empty}: {out:?}");
    }
}

#[test]
fn gh_pr_create_with_a_milestone_is_carried() {
    purlis_core::unsteered!();
    let out = send(
        &scene(),
        PR_CREATE_METADATA,
        serde_json::json!({"input": {"pullRequestId": "PR_kwDO_1", "milestoneId": "MI_app"}}),
    );
    assert!(matches!(out, Outcome::Forward(_)), "{out:?}");
}

#[test]
fn gh_pr_edit_with_a_milestone_is_carried() {
    purlis_core::unsteered!();
    let out = send(
        &scene(),
        PR_UPDATE,
        serde_json::json!({"input": {"pullRequestId": "PR_kwDO_1", "milestoneId": "MI_app"}}),
    );
    assert!(matches!(out, Outcome::Forward(_)), "{out:?}");
}

#[test]
fn a_milestone_the_forge_cannot_place_or_of_another_repo_is_refused_with_a_milestone_reason() {
    purlis_core::unsteered!();
    let s = scene();
    for milestone in ["MI_unknown", "MI_other"] {
        for (query, input) in [
            (
                ISSUE_CREATE,
                serde_json::json!({"repositoryId": "R_acme_app", "title": "t", "labelIds": null, "milestoneId": milestone}),
            ),
            (
                PR_CREATE_METADATA,
                serde_json::json!({"pullRequestId": "PR_kwDO_1", "milestoneId": milestone}),
            ),
            (
                PR_UPDATE,
                serde_json::json!({"pullRequestId": "PR_kwDO_1", "milestoneId": milestone}),
            ),
        ] {
            let out = send(&s, query, serde_json::json!({ "input": input }));
            assert!(
                is_refused(&out, Refusal::MilestoneNotCarried),
                "{milestone} {query}: {out:?}"
            );
        }
    }
    let said = Refusal::MilestoneNotCarried.advice().expect("advice");
    assert!(said.contains("milestone"), "{said}");
    assert!(said.contains("gh api -X PATCH repos/"), "{said}");
    assert!(said.contains("-F milestone="), "{said}");
    assert!(!said.contains("label"), "{said}");
}

#[test]
fn a_label_named_by_id_is_still_refused_beside_a_milestone() {
    purlis_core::unsteered!();
    let s = scene();
    for labels in [
        serde_json::json!(["LA_1"]),
        serde_json::json!([null, "LA_1"]),
        serde_json::json!("LA_1"),
        serde_json::json!(7),
    ] {
        let out = send(
            &s,
            ISSUE_CREATE,
            serde_json::json!({"input": {
                "repositoryId": "R_acme_app",
                "title": "t",
                "labelIds": labels,
                "milestoneId": "MI_app",
            }}),
        );
        assert!(is_refused(&out, Refusal::LabelById), "{labels}: {out:?}");
    }
}
