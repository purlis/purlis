// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Part of #7795: GitHub's GraphQL `requestReviews` is not carried. The form that was let through
//! named no user or team (any id it named was one the route cannot place), and with `union` absent
//! or false it replaces the requested set, so it could only clear review requests. The route's
//! lookup places no user or team, so no add-only form can be checked either. Every form, and
//! `requestReviewsByLogin`, is refused as `GraphqlEditNotCarried`, whose advice names the REST way
//! (`POST pulls/{n}/requested_reviewers`), which adds and never removes.

use purlis_core::forge::proxy::{Outcome, Refusal, TokenKind};

use crate::support::forge_proxy::{Objects, Scene, graphql, is_refused};

const REQUEST: &str =
    "mutation($input:RequestReviewsInput!){requestReviews(input: $input){__typename}}";

fn scene() -> Scene {
    let mut objects = Objects::default();
    objects.0.insert("PR_kwDO_1".into(), "acme/app".into());
    objects.0.insert("PR_other".into(), "acme/other".into());
    // A user the test's lookup would place in the chat's repo: still not carried.
    objects.0.insert("U_someone".into(), "acme/app".into());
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

fn assert_not_carried(out: &Outcome, what: &str) {
    assert!(
        is_refused(out, Refusal::GraphqlEditNotCarried),
        "{what}: {out:?}"
    );
}

#[test]
fn a_review_request_that_would_clear_the_requested_set_is_refused() {
    purlis_core::unsteered!();
    let s = scene();
    for input in [
        serde_json::json!({"pullRequestId": "PR_kwDO_1"}),
        serde_json::json!({"pullRequestId": "PR_kwDO_1", "userIds": [], "teamIds": []}),
        serde_json::json!({"pullRequestId": "PR_kwDO_1", "userIds": null, "teamIds": null}),
        serde_json::json!({"pullRequestId": "PR_kwDO_1", "union": false}),
        serde_json::json!({"pullRequestId": "PR_kwDO_1", "union": null}),
        serde_json::json!({"pullRequestId": "PR_kwDO_1", "union": true}),
        serde_json::json!({"pullRequestId": "PR_kwDO_1", "userIds": [], "union": true}),
    ] {
        let out = send(&s, REQUEST, serde_json::json!({ "input": input }));
        assert_not_carried(&out, &input.to_string());
    }
}

#[test]
fn a_review_request_written_into_the_document_or_over_a_default_is_refused() {
    purlis_core::unsteered!();
    let s = scene();
    let written = "mutation { requestReviews(input: {pullRequestId: \"PR_kwDO_1\", userIds: [], union: false}) { __typename } }";
    assert_not_carried(&send(&s, written, serde_json::json!({})), "written");

    // `union` null given over a default of true.
    let defaulted = "mutation($u: Boolean = true) { requestReviews(input: {pullRequestId: \"PR_kwDO_1\", union: $u}) { __typename } }";
    assert_not_carried(
        &send(&s, defaulted, serde_json::json!({ "u": null })),
        "null over a default",
    );
    // `union` a variable never given and with no default.
    let missing = "mutation($u: Boolean) { requestReviews(input: {pullRequestId: \"PR_kwDO_1\", union: $u}) { __typename } }";
    assert_not_carried(
        &send(&s, missing, serde_json::json!({})),
        "missing variable",
    );
}

#[test]
fn a_review_request_that_adds_is_refused_too_since_no_user_or_team_id_can_be_placed() {
    purlis_core::unsteered!();
    let s = scene();
    for input in [
        serde_json::json!({"pullRequestId": "PR_kwDO_1", "userIds": ["U_someone"], "union": true}),
        serde_json::json!({"pullRequestId": "PR_kwDO_1", "userIds": ["U_unplaced"], "union": true}),
        serde_json::json!({"pullRequestId": "PR_kwDO_1", "teamIds": ["T_team"], "union": true}),
    ] {
        let out = send(&s, REQUEST, serde_json::json!({ "input": input }));
        assert_not_carried(&out, &input.to_string());
    }
}

#[test]
fn a_review_request_on_another_repos_pull_request_is_refused() {
    purlis_core::unsteered!();
    let s = scene();
    for id in ["PR_other", "PR_unplaced"] {
        let input = serde_json::json!({"pullRequestId": id, "union": true});
        let out = send(&s, REQUEST, serde_json::json!({ "input": input }));
        assert_not_carried(&out, id);
    }
}

#[test]
fn a_review_request_aliased_beside_a_carried_mutation_is_refused() {
    purlis_core::unsteered!();
    let s = scene();
    let aliased = "mutation($a: UpdatePullRequestInput!, $b: RequestReviewsInput!) { \
                   a: updatePullRequest(input: $a) { __typename } \
                   b: requestReviews(input: $b) { __typename } }";
    let out = send(
        &s,
        aliased,
        serde_json::json!({
            "a": {"pullRequestId": "PR_kwDO_1", "title": "t"},
            "b": {"pullRequestId": "PR_kwDO_1", "userIds": []},
        }),
    );
    assert_not_carried(&out, "aliased");

    // The same document carries its first call alone.
    let alone =
        "mutation($a: UpdatePullRequestInput!) { a: updatePullRequest(input: $a) { __typename } }";
    let out = send(
        &s,
        alone,
        serde_json::json!({ "a": {"pullRequestId": "PR_kwDO_1", "title": "t"} }),
    );
    assert!(matches!(out, Outcome::Forward(_)), "{out:?}");
}

#[test]
fn a_review_request_by_login_is_refused_as_not_carried() {
    purlis_core::unsteered!();
    let s = scene();
    let by_login = "mutation($input: RequestReviewsByLoginInput!) { requestReviewsByLogin(input: $input) { __typename } }";
    let input =
        serde_json::json!({"pullRequestId": "PR_kwDO_1", "userLogins": ["someone"], "union": true});
    assert_not_carried(
        &send(&s, by_login, serde_json::json!({ "input": input })),
        "by login",
    );
}

#[test]
fn reviewers_are_requested_through_rest_and_the_refusal_says_so() {
    purlis_core::unsteered!();
    let s = scene();
    let out = s.send(
        "POST",
        "api.github.com",
        "/repos/acme/app/pulls/1/requested_reviewers",
        br#"{"reviewers":["someone"]}"#,
    );
    assert!(matches!(out, Outcome::Forward(_)), "{out:?}");
    let out = s.send(
        "DELETE",
        "api.github.com",
        "/repos/acme/app/pulls/1/requested_reviewers",
        br#"{"reviewers":["someone"]}"#,
    );
    assert!(matches!(out, Outcome::Refused(_)), "{out:?}");

    let advice = Refusal::GraphqlEditNotCarried
        .advice()
        .expect("an edit not carried has advice");
    assert!(advice.contains("requested_reviewers"), "{advice}");
}
