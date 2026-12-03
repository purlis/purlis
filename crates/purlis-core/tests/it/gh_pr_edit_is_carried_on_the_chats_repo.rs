// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! #8677: `gh pr edit --title`, `--body`, `--body-file` and `--base` send GraphQL's
//! `updatePullRequest`, which is carried on the chat's own repo with what the REST write
//! (`PATCH repos/{owner}/{repo}/pulls/{n}`) takes: title, body, base, state open or closed, and
//! `maintainerCanModify`, plus a milestone of the same repo (#8360). Anything else in its input
//! (assignees, projects, a key the proxy does not know) is refused as `GraphqlEditNotCarried`,
//! whose advice names the REST way. The label and assignee mutations `gh pr edit --add-label` and
//! `--add-assignee` may send name labels or people by id: labels are refused as `LabelById`
//! (REST names them), assignees as `GraphqlEditNotCarried` (no route carries them).
//!
//! The document is gh 2.69's `api.UpdatePullRequest` (`PullRequestUpdate`).

use purlis_core::forge::proxy::{Outcome, Refusal, TokenKind};

use crate::support::forge_proxy::{Objects, Scene, graphql, is_refused};

const PR_UPDATE: &str = "mutation PullRequestUpdate($input:UpdatePullRequestInput!){updatePullRequest(input: $input){__typename}}";

fn scene() -> Scene {
    let mut objects = Objects::default();
    objects.0.insert("PR_kwDO_1".into(), "acme/app".into());
    objects.0.insert("PR_other".into(), "acme/other".into());
    objects.0.insert("MI_app".into(), "acme/app".into());
    objects.0.insert("U_someone".into(), "acme/app".into());
    Scene::with(TokenKind::Oauth, objects)
}

fn send_body(s: &Scene, body: &[u8]) -> Outcome {
    s.send("POST", "api.github.com", "/graphql", body)
}

fn update(s: &Scene, input: serde_json::Value) -> Outcome {
    send_body(
        s,
        &graphql(PR_UPDATE, serde_json::json!({ "input": input })),
    )
}

#[test]
fn each_field_the_rest_edit_takes_is_carried_on_the_chats_own_pull_request() {
    purlis_core::unsteered!();
    let s = scene();
    for input in [
        serde_json::json!({"pullRequestId": "PR_kwDO_1", "title": "A title"}),
        serde_json::json!({"pullRequestId": "PR_kwDO_1", "body": "A body\n\nwith lines"}),
        serde_json::json!({"pullRequestId": "PR_kwDO_1", "title": "t", "body": "b"}),
        serde_json::json!({"pullRequestId": "PR_kwDO_1", "baseRefName": "release"}),
        serde_json::json!({"pullRequestId": "PR_kwDO_1", "state": "OPEN"}),
        serde_json::json!({"pullRequestId": "PR_kwDO_1", "state": "CLOSED"}),
        serde_json::json!({"pullRequestId": "PR_kwDO_1", "maintainerCanModify": false}),
        serde_json::json!({"pullRequestId": "PR_kwDO_1", "title": null, "body": "b"}),
        serde_json::json!({"pullRequestId": "PR_kwDO_1", "clientMutationId": "c1", "title": "t"}),
        serde_json::json!({"pullRequestId": "PR_kwDO_1", "milestoneId": "MI_app"}),
        // Metadata gh leaves empty names nothing.
        serde_json::json!({
            "pullRequestId": "PR_kwDO_1", "title": "t",
            "assigneeIds": null, "labelIds": [], "projectIds": [],
        }),
    ] {
        let out = update(&s, input.clone());
        assert!(matches!(out, Outcome::Forward(_)), "{input}: {out:?}");
    }
}

#[test]
fn an_edit_written_into_the_document_is_read_as_one_given_in_variables() {
    purlis_core::unsteered!();
    let s = scene();
    let carried = "mutation { updatePullRequest(input: {pullRequestId: \"PR_kwDO_1\", title: \"t\", state: CLOSED}) { pullRequest { id } } }";
    let out = send_body(&s, &graphql(carried, serde_json::json!({})));
    assert!(matches!(out, Outcome::Forward(_)), "{out:?}");

    let refused = "mutation { updatePullRequest(input: {pullRequestId: \"PR_kwDO_1\", projectIds: [\"PVT_1\"]}) { pullRequest { id } } }";
    let out = send_body(&s, &graphql(refused, serde_json::json!({})));
    assert!(is_refused(&out, Refusal::GraphqlEditNotCarried), "{out:?}");
}

#[test]
fn a_pull_request_of_another_repo_or_one_the_forge_cannot_place_is_refused() {
    purlis_core::unsteered!();
    let s = scene();
    for id in ["PR_other", "PR_unknown"] {
        let out = update(&s, serde_json::json!({"pullRequestId": id, "title": "t"}));
        assert!(is_refused(&out, Refusal::GraphqlOtherRepo), "{id}: {out:?}");
    }
}

#[test]
fn an_edit_with_what_the_rest_edit_does_not_take_is_refused_as_not_carried() {
    purlis_core::unsteered!();
    let s = scene();
    for input in [
        // No pull request named.
        serde_json::json!({"title": "t"}),
        serde_json::json!({"pullRequestId": null, "title": "t"}),
        serde_json::json!({"pullRequestId": ["PR_kwDO_1"], "title": "t"}),
        // A state REST does not set, or not as the enum.
        serde_json::json!({"pullRequestId": "PR_kwDO_1", "state": "MERGED"}),
        serde_json::json!({"pullRequestId": "PR_kwDO_1", "state": "closed"}),
        serde_json::json!({"pullRequestId": "PR_kwDO_1", "state": ["CLOSED"]}),
        // Assignees and projects: no REST write of a chat's carries them.
        serde_json::json!({"pullRequestId": "PR_kwDO_1", "assigneeIds": ["U_someone"]}),
        serde_json::json!({"pullRequestId": "PR_kwDO_1", "projectIds": ["PVT_1"]}),
        // A key the proxy was not told of, a merge or auto-merge one included.
        serde_json::json!({"pullRequestId": "PR_kwDO_1", "mergeMethod": "SQUASH"}),
        serde_json::json!({"pullRequestId": "PR_kwDO_1", "autoMergeRequest": {"enabled": true}}),
        serde_json::json!({"pullRequestId": "PR_kwDO_1", "headRefName": "main"}),
        serde_json::json!({"pullRequestId": "PR_kwDO_1", "draft": false}),
        // A value of the wrong shape.
        serde_json::json!({"pullRequestId": "PR_kwDO_1", "title": {"text": "t"}}),
        serde_json::json!({"pullRequestId": "PR_kwDO_1", "maintainerCanModify": "yes"}),
    ] {
        let out = update(&s, input.clone());
        assert!(
            is_refused(&out, Refusal::GraphqlEditNotCarried),
            "{input}: {out:?}"
        );
    }
}

#[test]
fn an_edit_whose_arguments_are_not_one_input_object_is_refused_as_not_carried() {
    purlis_core::unsteered!();
    let s = scene();
    for query in [
        "mutation($input:UpdatePullRequestInput!){updatePullRequest(input: $input, extra: 1){__typename}}",
        "mutation{updatePullRequest(input: \"PR_kwDO_1\"){__typename}}",
    ] {
        let out = send_body(
            &s,
            &graphql(
                query,
                serde_json::json!({"input": {"pullRequestId": "PR_kwDO_1", "title": "t"}}),
            ),
        );
        assert!(
            is_refused(&out, Refusal::GraphqlEditNotCarried),
            "{query}: {out:?}"
        );
    }
}

#[test]
fn labels_named_by_id_in_an_edit_are_refused_as_labels_by_id() {
    purlis_core::unsteered!();
    let out = update(
        &scene(),
        serde_json::json!({"pullRequestId": "PR_kwDO_1", "labelIds": ["LA_1"]}),
    );
    assert!(is_refused(&out, Refusal::LabelById), "{out:?}");
}

#[test]
fn a_key_given_twice_in_the_document_or_in_its_variables_is_refused() {
    purlis_core::unsteered!();
    let s = scene();
    let twice_in_document = "mutation { updatePullRequest(input: {pullRequestId: \"PR_kwDO_1\", title: \"a\", title: \"b\"}) { __typename } }";
    let out = send_body(&s, &graphql(twice_in_document, serde_json::json!({})));
    assert!(is_refused(&out, Refusal::GraphqlParse), "{out:?}");

    // serde_json would keep one of two same-named keys, and the forge may read the other: the
    // body is read strictly, and one that gives a key twice is not read at all.
    let query = serde_json::to_string(PR_UPDATE).unwrap();
    for variables in [
        r#"{"input":{"pullRequestId":"PR_kwDO_1","title":"a","title":"b"}}"#,
        r#"{"input":{"pullRequestId":"PR_other","pullRequestId":"PR_kwDO_1","title":"t"}}"#,
        r#"{"input":{"pullRequestId":"PR_kwDO_1","title":"t"},"input":{"pullRequestId":"PR_other"}}"#,
    ] {
        let body = format!(r#"{{"query":{query},"variables":{variables}}}"#);
        let out = send_body(&s, body.as_bytes());
        assert!(
            is_refused(&out, Refusal::BodyUnreadable),
            "{variables}: {out:?}"
        );
    }
    let body = format!(r#"{{"query":{query},"query":{query},"variables":{{}}}}"#);
    let out = send_body(&s, body.as_bytes());
    assert!(
        is_refused(&out, Refusal::BodyUnreadable),
        "query twice: {out:?}"
    );
}

#[test]
fn a_merge_beside_an_edit_is_refused_as_a_merge() {
    purlis_core::unsteered!();
    let query = "mutation($input:UpdatePullRequestInput!){updatePullRequest(input: $input){__typename} mergePullRequest(input: {pullRequestId: \"PR_kwDO_1\"}){__typename}}";
    let out = send_body(
        &scene(),
        &graphql(
            query,
            serde_json::json!({"input": {"pullRequestId": "PR_kwDO_1", "title": "t"}}),
        ),
    );
    assert!(is_refused(&out, Refusal::Merge), "{out:?}");
}

#[test]
fn gh_pr_edits_label_mutations_are_refused_as_labels_by_id() {
    purlis_core::unsteered!();
    let s = scene();
    for name in ["addLabelsToLabelable", "removeLabelsFromLabelable"] {
        let query = format!(
            "mutation($input:{}Input!){{{name}(input: $input){{__typename}}}}",
            capitalised(name)
        );
        let out = send_body(
            &s,
            &graphql(
                &query,
                serde_json::json!({"input": {"labelableId": "PR_kwDO_1", "labelIds": ["LA_1"]}}),
            ),
        );
        assert!(is_refused(&out, Refusal::LabelById), "{name}: {out:?}");
    }
}

#[test]
fn gh_pr_edits_assignee_mutations_are_refused_as_not_carried() {
    purlis_core::unsteered!();
    let s = scene();
    for (name, input) in [
        (
            "addAssigneesToAssignable",
            serde_json::json!({"assignableId": "PR_kwDO_1", "assigneeIds": ["U_someone"]}),
        ),
        (
            "removeAssigneesFromAssignable",
            serde_json::json!({"assignableId": "PR_kwDO_1", "assigneeIds": ["U_someone"]}),
        ),
        (
            "replaceActorsForAssignable",
            serde_json::json!({"assignableId": "PR_kwDO_1", "actorIds": ["U_someone"]}),
        ),
    ] {
        let query = format!(
            "mutation($input:{}Input!){{{name}(input: $input){{__typename}}}}",
            capitalised(name)
        );
        let out = send_body(&s, &graphql(&query, serde_json::json!({ "input": input })));
        assert!(
            is_refused(&out, Refusal::GraphqlEditNotCarried),
            "{name}: {out:?}"
        );
    }
}

#[test]
fn the_refusal_of_an_edit_says_what_is_carried_and_the_rest_way() {
    purlis_core::unsteered!();
    let advice = Refusal::GraphqlEditNotCarried
        .advice()
        .expect("an edit not carried has advice");
    for word in ["title", "body", "base", "state", "PATCH", "labels"] {
        assert!(advice.contains(word), "{word}: {advice}");
    }
}

fn capitalised(name: &str) -> String {
    let mut chars = name.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_ascii_uppercase().to_string() + chars.as_str()
    })
}
