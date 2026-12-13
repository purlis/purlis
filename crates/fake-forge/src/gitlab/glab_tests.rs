// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The requests `glab mr view` and `glab ci view` send, replayed against GitLab mode** (#8832's
//! acceptance), each to be answered with no unknown row.
//!
//! The real `glab` cannot be pointed at the fake from a test that holds no listener (the
//! listener's `a_chats_forge_listener_serves_the_real_gh_glab_and_git.rs` drives it where a
//! loopback port can be bound). So the sequences are written here, step by step, each marked by
//! where it comes from:
//!
//! - **observed**: glab 1.119.0 (f5016eda2) was run against an unreachable host and printed the
//!   request it failed on, query and all. Only a command's first request can be seen that way.
//! - **read**: from glab's source as this fake's author reads it, unverified until a capture
//!   (A7c) or the listener test confirms it.
//! - **confirmed by the listener test**: `glab mr view` and `glab ci get -b main`, the real glab
//!   through a bound listener in CI's `listener` jobs
//!   (`glab_views_a_merge_request_and_gets_a_pipeline_with_no_unknown_row`), which fails on any
//!   unknown row. This file stays the sandbox-local copy of those two sequences. `glab mr create`
//!   and `glab mr update` are sent the same way by
//!   `glab_creates_and_updates_a_merge_request_on_its_own_project` (#8450).
//!
//! `glab ci view` needs a terminal (`Ci view requires an interactive terminal (TTY)`), so it
//! cannot run under any test harness; `glab ci get -b <branch>` reads the same pipeline without
//! one, and its sequence is replayed beside it.

use serde_json::Value;

use super::tests::{API, Fx};

/// One request of a sequence: its method, its path below the project, and where it comes from.
type Step = (&'static str, String, &'static str);

/// Sends each step and fails on any answer that is not a `2xx`, and on any unknown row.
fn replay(fx: &Fx, steps: &[Step]) {
    for (method, path, source) in steps {
        let answer = fx.call(method, path, &Value::Null);
        assert!(
            (200..300).contains(&answer.status),
            "{method} {path} ({source}) answered {}: {}",
            answer.status,
            answer.body
        );
    }
    fx.no_unknown();
}

#[test]
fn glab_mr_view_completes_against_gitlab_mode_with_no_unknown_row() {
    let fx = Fx::new();
    fx.branch("fix", "a.txt", "a\n");
    fx.open_mr("fix");

    replay(
        &fx,
        &[
            (
                "GET",
                "merge_requests/1?include_diverged_commits_count=true&include_rebase_in_progress=true&render_html=true".to_owned(),
                "observed",
            ),
            ("GET", "merge_requests/1/approvals".to_owned(), "read"),
        ],
    );
}

#[test]
fn glab_ci_view_and_ci_get_complete_against_gitlab_mode_with_no_unknown_row() {
    let fx = Fx::new();
    let p = fx.forge.gitlab_pipeline(
        "main",
        &[("build", "success", "built\n"), ("deploy", "manual", "")],
    );
    let id = p.id;
    let job = p.jobs[0];

    // `glab ci view main` and `glab ci get -b main` look for the branch's merge request first.
    replay(
        &fx,
        &[
            (
                "GET",
                "merge_requests?per_page=30&source_branch=main".to_owned(),
                "observed",
            ),
            ("GET", "pipelines/latest?ref=main".to_owned(), "read"),
            (
                "GET",
                format!("pipelines/{id}/jobs?page=1&per_page=100"),
                "read",
            ),
            (
                "GET",
                format!("pipelines/{id}/bridges?page=1&per_page=100"),
                "read",
            ),
            // `glab ci view`'s Enter on a job, and `glab ci trace <job>` (observed first step).
            ("GET", format!("jobs/{job}"), "observed"),
            ("GET", format!("jobs/{job}/trace"), "read"),
        ],
    );
}

#[test]
fn glab_mr_list_and_ci_list_as_glab_sends_them_complete_with_no_unknown_row() {
    let fx = Fx::new();
    fx.forge
        .gitlab_pipeline("main", &[("build", "success", "")]);

    replay(
        &fx,
        &[
            (
                "GET",
                "merge_requests?page=1&per_page=30&state=opened".to_owned(),
                "observed",
            ),
            (
                "GET",
                "pipelines?order_by=id&page=1&sort=desc".to_owned(),
                "observed",
            ),
        ],
    );
}

/// One request of a sequence that carries a body: its method, its path below the project, its
/// JSON body (`null` for none), and where it comes from.
type BodyStep = (&'static str, String, Value, &'static str);

/// [`replay`] for steps that carry a body, each answered with a `2xx` and no unknown row.
fn replay_with_bodies(fx: &Fx, steps: &[BodyStep]) {
    for (method, path, body, source) in steps {
        // The project itself is `projects/group%2Fproj`, with no `/` before its query.
        let answer = match path.strip_prefix('?') {
            Some(query) => fx.send(
                method,
                &format!("{}?{query}", API.trim_end_matches('/')),
                body,
            ),
            None => fx.call(method, path, body),
        };
        assert!(
            (200..300).contains(&answer.status),
            "{method} {path} ({source}) answered {}: {}",
            answer.status,
            answer.body
        );
    }
    fx.no_unknown();
}

/// **`glab mr create` and `glab mr update` on the chat's own project** (#8450): `mr create -s fix
/// -b main -t … -d … --yes` and `mr update 1 -t … -d … --yes`, each replayed with no unknown row.
/// The listener test (`glab_creates_and_updates_a_merge_request_on_its_own_project`) sends them
/// from the real glab.
#[test]
fn glab_mr_create_and_mr_update_complete_against_gitlab_mode_with_no_unknown_row() {
    let fx = Fx::new();
    fx.branch("fix", "a.txt", "a\n");

    replay_with_bodies(
        &fx,
        &[
            (
                "GET",
                "?license=true&with_custom_attributes=true".to_owned(),
                Value::Null,
                "observed",
            ),
            (
                "GET",
                "merge_requests?source_branch=fix&state=opened&target_branch=main".to_owned(),
                Value::Null,
                "read",
            ),
            (
                "POST",
                "merge_requests".to_owned(),
                serde_json::json!({
                    "title": "Fix it",
                    "description": "Why it is fixed",
                    "source_branch": "fix",
                    "target_branch": "main",
                    "target_project_id": 42,
                }),
                "read",
            ),
            (
                "GET",
                "merge_requests/1".to_owned(),
                Value::Null,
                "observed",
            ),
            (
                "PUT",
                "merge_requests/1".to_owned(),
                serde_json::json!({"title": "Fix it well", "description": "Why, at length"}),
                "read",
            ),
        ],
    );
    let mr = fx.get("merge_requests/1");
    assert_eq!(mr.body["title"], "Fix it well", "{}", mr.body);
    assert_eq!(mr.body["description"], "Why, at length", "{}", mr.body);
}

/// **`glab issue list`, `issue view`, `issue create`, `issue note` and `issue close`**, as glab's
/// source reads (each step **read**, none observed: this chat's glab is purlis's wrapper and
/// reaches no host). The Work view on GitLab (#740) acts on issues through the adapter, not glab;
/// this keeps a chat's own glab issue commands off the unknown-path rule.
#[test]
fn glab_issue_commands_complete_against_gitlab_mode_with_no_unknown_row() {
    let fx = Fx::new();

    replay_with_bodies(
        &fx,
        &[
            (
                "POST",
                "issues".to_owned(),
                serde_json::json!({
                    "title": "Port the picker",
                    "description": "Why",
                    "labels": "ui,bug",
                    "issue_type": "issue",
                }),
                "read",
            ),
            (
                "GET",
                "issues?page=1&per_page=30&state=opened&issue_type=issue".to_owned(),
                Value::Null,
                "read",
            ),
            ("GET", "issues/1".to_owned(), Value::Null, "read"),
            (
                "GET",
                "issues/1/notes?page=1&per_page=100&sort=asc&order_by=created_at".to_owned(),
                Value::Null,
                "read",
            ),
            (
                "POST",
                "issues/1/notes".to_owned(),
                serde_json::json!({"body": "Seen again."}),
                "read",
            ),
            (
                "PUT",
                "issues/1".to_owned(),
                serde_json::json!({"state_event": "close"}),
                "read",
            ),
            (
                "PUT",
                "issues/1".to_owned(),
                serde_json::json!({"state_event": "reopen"}),
                "read",
            ),
        ],
    );
    let issue = fx.get("issues/1");
    assert_eq!(issue.body["state"], "opened", "{}", issue.body);
    assert_eq!(issue.body["user_notes_count"], 1, "{}", issue.body);
}
