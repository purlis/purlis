// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The forge-write log's rule (4) for the forge route (#741, #9411): for each class of route a
//! chat writes through (REST, a GraphQL mutation, a git push, Git LFS), its write is listed in
//! the forge-write log with its chat, and its read is not.
//!
//! The log is written to the machine store of the process that serves the route, so each test
//! runs its requests in a child of this binary whose machine store is a folder of the test's
//! own, and reads that store's log once the child has finished.

use std::path::PathBuf;
use std::process::Command;

use purlis_core::forge::proxy::Outcome as Answered;
use purlis_core::forge::writelog::{self, Outcome, Written};

use crate::support::forge_proxy::{Scene, graphql, push_body};

/// Set in the child that sends a test's requests; unset, a test only reads what its child listed.
const CHILD: &str = "PURLIS_TEST_FORGE_WRITE_LOG_CHILD";

const MODULE: &str =
    "a_chats_write_through_its_route_is_in_the_forge_write_log_and_its_read_is_not";

fn in_the_child() -> bool {
    std::env::var_os(CHILD).is_some()
}

/// Run test `name` again in a child whose machine store is a folder of its own, and hand back
/// what the child listed in that store's forge-write log.
fn listed_by(name: &str) -> Vec<Written> {
    let run = tempfile::tempdir().expect("a scratch directory");
    let root: PathBuf = std::fs::canonicalize(run.path()).expect("a resolved scratch directory");
    let store = root.join("config");
    let out = purlis_core::forklock::output(
        Command::new(std::env::current_exe().expect("the test binary"))
            .args(["--exact", &format!("{MODULE}::{name}"), "--nocapture"])
            .env(purlis_core::machine::HOME_VAR, &store)
            // The run's own tree is the fence, so the store under it is written.
            .env(purlis_core::fence::VAR, &root)
            .env(CHILD, "1"),
    )
    .expect("the test binary runs again");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stdout}\n{stderr}");
    assert!(
        stdout.contains("1 passed"),
        "the child ran no test:\n{stdout}\n{stderr}"
    );
    writelog::entries(&store)
}

/// What each listed line says, past its time: who, which chat, the method, the operation and
/// the outcome.
fn said(listed: &[Written]) -> Vec<(String, Option<String>, String, String, Outcome)> {
    listed
        .iter()
        .map(|w| {
            (
                w.by.clone(),
                w.chat.clone(),
                w.method.clone(),
                w.operation.clone(),
                w.outcome,
            )
        })
        .collect()
}

fn line(
    method: &str,
    operation: &str,
    outcome: Outcome,
) -> (String, Option<String>, String, String, Outcome) {
    (
        "route".to_string(),
        Some("chat-a".to_string()),
        method.to_string(),
        operation.to_string(),
        outcome,
    )
}

fn forwarded(out: Answered) {
    assert!(matches!(out, Answered::Forward(_)), "{out:?}");
}

#[test]
fn a_rest_write_through_the_route_is_listed_and_a_rest_read_is_not() {
    purlis_core::unsteered!();
    if in_the_child() {
        let s = Scene::new();
        forwarded(s.send("GET", "api.github.com", "/repos/acme/app/pulls/7", b""));
        forwarded(s.send(
            "POST",
            "api.github.com",
            "/repos/acme/app/issues/7/comments",
            br#"{"body":"looks right"}"#,
        ));
        return;
    }
    let listed = listed_by("a_rest_write_through_the_route_is_listed_and_a_rest_read_is_not");
    assert_eq!(
        said(&listed),
        [line("POST", "CommentWrite", Outcome::Allowed)],
        "{listed:?}"
    );
    assert_eq!(listed[0].host, "api.github.com");
    assert_eq!(listed[0].repo.as_deref(), Some("acme/app"));
}

#[test]
fn a_graphql_mutation_through_the_route_is_listed_and_a_query_is_not() {
    purlis_core::unsteered!();
    if in_the_child() {
        let s = Scene::single();
        forwarded(s.send(
            "POST",
            "api.github.com",
            "/graphql",
            &graphql(
                r#"query{ repository(owner:"acme", name:"app"){ name } }"#,
                serde_json::json!({}),
            ),
        ));
        forwarded(s.send(
            "POST",
            "api.github.com",
            "/graphql",
            &graphql(
                r#"mutation{ createIssue(input:{repositoryId:"R_acme_app", title:"t"}){ clientMutationId } }"#,
                serde_json::json!({}),
            ),
        ));
        return;
    }
    let listed = listed_by("a_graphql_mutation_through_the_route_is_listed_and_a_query_is_not");
    assert_eq!(
        said(&listed),
        [line(
            "POST",
            r#"GraphqlMutation("createIssue")"#,
            Outcome::Allowed
        )],
        "{listed:?}"
    );
}

#[test]
fn a_git_push_through_the_route_is_listed_and_a_fetch_is_not() {
    purlis_core::unsteered!();
    if in_the_child() {
        let s = Scene::new();
        forwarded(s.send(
            "GET",
            "github.com",
            "/acme/app.git/info/refs?service=git-upload-pack",
            b"",
        ));
        forwarded(s.send(
            "POST",
            "github.com",
            "/acme/app.git/git-upload-pack",
            b"0000",
        ));
        forwarded(s.send(
            "POST",
            "github.com",
            "/acme/app.git/git-receive-pack",
            &push_body(&[("create", "refs/heads/mine")]),
        ));
        return;
    }
    let listed = listed_by("a_git_push_through_the_route_is_listed_and_a_fetch_is_not");
    assert_eq!(
        said(&listed),
        [line("POST", "GitPush", Outcome::Allowed)],
        "{listed:?}"
    );
    assert_eq!(listed[0].repo.as_deref(), Some("acme/app"));
}

#[test]
fn an_lfs_upload_through_the_route_is_listed_and_a_download_batch_is_not() {
    purlis_core::unsteered!();
    const BATCH: &str = "/acme/app.git/info/lfs/objects/batch";
    if in_the_child() {
        let s = Scene::new();
        let lfs = |body: &str| {
            s.send_typed(
                "github.com",
                BATCH,
                "application/vnd.git-lfs+json",
                body.as_bytes(),
            )
        };
        forwarded(lfs(
            r#"{"operation":"download","transfers":["basic"],"objects":[{"oid":"abc","size":1}]}"#,
        ));
        // An upload is refused by the route, and listed as the write it would have been.
        let out = lfs(r#"{"operation":"upload","objects":[]}"#);
        assert!(matches!(out, Answered::Refused(_)), "{out:?}");
        return;
    }
    let listed = listed_by("an_lfs_upload_through_the_route_is_listed_and_a_download_batch_is_not");
    assert_eq!(
        said(&listed),
        [line("POST", "unread", Outcome::Refused)],
        "{listed:?}"
    );
    assert_eq!(listed[0].host, "github.com");
}
