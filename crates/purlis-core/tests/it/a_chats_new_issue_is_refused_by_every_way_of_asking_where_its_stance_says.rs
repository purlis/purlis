// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A new issue is told from every other issue write, however it is sent** (`guards.issues`).
//!
//! REST on both forges and GraphQL on both are asked of the stance, which refuses here; a
//! comment, an edit, a tick and a close of an issue that exists are carried as before.

use std::sync::Arc;

use purlis_core::forge::mergestance::MergeStance;
use purlis_core::forge::proxy::{MergeHeldBy, Merging, Outcome, Refusal};

use crate::support::forge_proxy::{Objects, Scene, graphql};

/// A stance whose project refuses this chat new issues.
struct NoNewIssues;

impl MergeStance for NoNewIssues {
    fn mode(&self) -> purlis_core::enforcement::Mode {
        purlis_core::enforcement::Mode::Enforce
    }

    fn forwarded(&self, _: &str, _: &str, _: &str, _: &Merging) -> Result<(), MergeHeldBy> {
        Ok(())
    }

    fn refuses_new_issue(&self, _: &str, _: &str, _: &str) -> bool {
        true
    }
}

fn scene() -> Scene {
    let objects = Objects(
        [("R_acme_app", "acme/app"), ("I_7", "acme/app")]
            .into_iter()
            .map(|(id, repo)| (id.to_owned(), repo.to_owned()))
            .collect(),
    );
    Scene::tuned(objects, |proxy| {
        proxy.with_merge_stance(Arc::new(NoNewIssues))
    })
}

fn send(s: &Scene, method: &str, host: &str, target: &str, body: serde_json::Value) -> Outcome {
    s.send(method, host, target, body.to_string().as_bytes())
}

fn mutation(s: &Scene, query: &str) -> Outcome {
    s.send(
        "POST",
        "api.github.com",
        "/graphql",
        &graphql(query, serde_json::json!({})),
    )
}

fn refused(out: &Outcome) -> bool {
    matches!(out, Outcome::Held(held) if held.refusal == Refusal::IssueFromTask
        && held.said.contains("put the finding in your report"))
}

#[test]
fn a_new_issue_is_refused_by_rest_on_both_forges_and_by_graphql() {
    purlis_core::unsteered!();
    let s = scene();
    let body = serde_json::json!({ "title": "found a thing" });

    let github = send(
        &s,
        "POST",
        "api.github.com",
        "/repos/acme/app/issues",
        body.clone(),
    );
    assert!(refused(&github), "{github:?}");
    let gitlab = send(
        &s,
        "POST",
        "gitlab.com",
        "/api/v4/projects/group%2Fproj/issues",
        body,
    );
    assert!(refused(&gitlab), "{gitlab:?}");
    // What `gh issue create` sends, and one hidden behind a later comment in the same document.
    for query in [
        r#"mutation{createIssue(input:{repositoryId:"R_acme_app",title:"t"}){issue{id}}}"#,
        r#"mutation{a:createIssue(input:{repositoryId:"R_acme_app",title:"t"}){issue{id}} b:addComment(input:{subjectId:"I_7",body:"x"}){clientMutationId}}"#,
    ] {
        let out = mutation(&s, query);
        assert!(refused(&out), "{query}: {out:?}");
    }
    let query = r#"mutation{createIssue(input:{projectPath:"group/proj",title:"t"}){issue{id}}}"#;
    let out = s.send(
        "POST",
        "gitlab.com",
        "/api/graphql",
        &graphql(query, serde_json::json!({})),
    );
    assert!(refused(&out), "{query}: {out:?}");
}

#[test]
fn an_issue_that_exists_is_still_commented_on_edited_and_closed() {
    purlis_core::unsteered!();
    let s = scene();
    for (method, target, body) in [
        (
            "POST",
            "/repos/acme/app/issues/7/comments",
            serde_json::json!({ "body": "seen" }),
        ),
        (
            "PATCH",
            "/repos/acme/app/issues/7",
            serde_json::json!({ "body": "- [x] done" }),
        ),
        (
            "PATCH",
            "/repos/acme/app/issues/7",
            serde_json::json!({ "state": "closed" }),
        ),
    ] {
        let out = send(&s, method, "api.github.com", target, body);
        assert!(
            matches!(out, Outcome::Forward(_)),
            "{method} {target}: {out:?}"
        );
    }
    let out = mutation(
        &s,
        r#"mutation{closeIssue(input:{issueId:"I_7"}){clientMutationId}}"#,
    );
    assert!(matches!(out, Outcome::Forward(_)), "{out:?}");
}
