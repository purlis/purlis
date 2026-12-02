// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The person's press, through a forge backend** (Q239, S1 and S2 of T1-11's security
//! review): a repo that lands through a merge queue or train has the request put in it, as
//! `purlis change land` does, never merged past it; any other is merged at the head the ask was
//! raised at; and a forge that sets the request to merge later instead is an error the person
//! sees, with the ask still waiting, never a merge. The backends are purlis's own GitHub and
//! GitLab clients over a recorded transport (`purlis_core::forge::recorded`), whose exchanges
//! are the forge contract's recordings (`tests/forge_contract/`).
//!
//! A press merges as the forge's own Merge button would (#8559): no call carries a commit
//! subject or message of purlis's, so the forge writes its default text or the project's
//! template, for a merge commit and a squash, merged now or through a queue or train.

use std::sync::Arc;

use purlis_core::forge::backend::Caller;
use purlis_core::forge::recorded::Recorded;
use purlis_core::forge::{Forge, Kind};
use purlis_core::harness::asks::{Admitted, Answerer};
use purlis_core::mergehold::{ByForge, Holds, MergeKey, Merged, NotMerged, Reread, Seen};
use serde_json::{Value, json};

const HEAD: &str = "6dcb09b5b57875f334f61aebed695e2e4193db5e";

fn key() -> MergeKey {
    MergeKey {
        repo: "acme/api".try_into().unwrap(),
        number: 12,
        head: HEAD.try_into().unwrap(),
        base: "main".try_into().unwrap(),
    }
}

/// The exchanges of the forge contract's recording `kind/case`.
fn recorded(kind: &str, case: &str) -> Vec<Value> {
    let at = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/forge_contract")
        .join(kind)
        .join(format!("{case}.json"));
    let text = std::fs::read_to_string(&at).unwrap();
    serde_json::from_str::<Value>(&text).unwrap()["exchanges"]
        .as_array()
        .unwrap()
        .clone()
}

fn rest(method: Option<&str>, path: &str, fields: Value, out: Value) -> Value {
    json!({"call": {"endpoint": {"rest": {"method": method, "path": path}}, "fields": fields},
           "reply": {"code": 0, "out": out.to_string(), "err": ""}})
}

/// The fields a forge takes as a merge's commit text: GitHub REST's, GitLab's, and GitHub
/// GraphQL's `enqueuePullRequest`/`mergePullRequest` inputs.
const COMMIT_TEXT: [&str; 6] = [
    "commit_title",
    "commit_message",
    "merge_commit_message",
    "squash_commit_message",
    "commitHeadline",
    "commitBody",
];

/// Asserts no call in `exchanges` names a commit text field, as a field or inside a GraphQL
/// document. With every exchange spent (`unspent` empty) and the recorded transport matching a
/// call's fields exactly, this is what the backend sent.
fn carries_no_commit_text(exchanges: &[Value]) {
    for exchange in exchanges {
        let call = exchange["call"].to_string();
        for field in COMMIT_TEXT {
            assert!(
                !call.contains(&format!("\"{field}\"")) && !call.contains(&format!("{field}:")),
                "a press sends no {field}: {call}"
            );
        }
    }
}

/// A press of `key()` through `kind`'s backend over `exchanges`; and what was not asked.
fn pressed(kind: Kind, exchanges: Vec<Value>) -> (Result<Merged, NotMerged>, Holds, Vec<String>) {
    pressed_as(kind, exchanges, false)
}

/// [`pressed`], with the ask showing a squash when `squash`.
fn pressed_as(
    kind: Kind,
    exchanges: Vec<Value>,
    squash: bool,
) -> (Result<Merged, NotMerged>, Holds, Vec<String>) {
    carries_no_commit_text(&exchanges);
    let text = json!({"source": "the forge contract's recordings", "exchanges": exchanges});
    let transport = Arc::new(Recorded::parse(&text.to_string()).unwrap());
    let backend = Forge::default_of(kind).backend_over(transport.clone());
    let holds = Holds::default();
    holds.raise(4, key(), facts(squash), 1_000);
    holds
        .refresh(4, &key(), key(), facts(squash), Reread::AsksOnceMore)
        .expect("asked once more");
    let forge = ByForge {
        backend: backend.as_ref(),
        caller: Caller::window(),
        path: "acme/api".to_owned(),
    };
    let window = Answerer::admitted(Admitted::LocalUi).unwrap();
    let merged = holds
        .press(4, &key(), Seen::None, window, &forge)
        .map(|(_, merged)| merged);
    let unspent = transport
        .unspent()
        .iter()
        .map(|call| serde_json::to_string(call).unwrap())
        .collect();
    (merged, holds, unspent)
}

fn github_pull() -> Value {
    github_pull_of(json!({"allow_merge_commit": true}))
}

/// The pull request, in a repo whose merge settings are `repo`.
fn github_pull_of(repo: Value) -> Value {
    rest(
        None,
        "repos/acme/api/pulls/12",
        json!([]),
        json!({"number": 12, "title": "Add the parser", "user": {"login": "octo"},
               "head": {"sha": HEAD},
               "base": {"ref": "main", "repo": repo}}),
    )
}

#[test]
fn a_press_on_a_repo_with_a_merge_queue_puts_the_request_in_the_queue() {
    purlis_core::unsteered!();
    let mut exchanges = vec![github_pull()];
    exchanges.extend(recorded("github", "lands_through_queue"));
    exchanges.extend(recorded("github", "enqueue_at"));
    let (merged, holds, unspent) = pressed(Kind::GitHub, exchanges);
    assert_eq!(merged, Ok(Merged::Queued));
    assert!(holds.every().is_empty());
    assert_eq!(unspent, Vec::<String>::new(), "no merge past the queue");
}

#[test]
fn a_press_on_a_repo_with_no_queue_merges_at_the_asks_head() {
    purlis_core::unsteered!();
    let mut probe = recorded("github", "lands_through_queue");
    probe[0]["reply"]["out"] = json!(
        json!({"data": {"repository": {"pullRequest": {"id": "PR_kwDOAbc",
               "isMergeQueueEnabled": false}}}})
        .to_string()
    );
    let mut exchanges = vec![github_pull()];
    exchanges.extend(probe);
    exchanges.push(rest(
        Some("PUT"),
        "repos/acme/api/pulls/12/merge",
        json!([{"text": ["merge_method", "merge"]},
               {"text": ["sha", HEAD]}]),
        json!({"merged": true, "message": "Pull Request successfully merged"}),
    ));
    let (merged, holds, unspent) = pressed(Kind::GitHub, exchanges);
    assert_eq!(merged, Ok(Merged::Now));
    assert!(holds.every().is_empty());
    assert_eq!(unspent, Vec::<String>::new());
}

#[test]
fn a_forge_that_sets_the_request_to_merge_later_is_an_error_and_the_ask_waits() {
    purlis_core::unsteered!();
    let mut probe = recorded("gitlab", "lands_through_queue");
    probe[0]["reply"]["out"] = json!(json!({"id": 3, "merge_trains_enabled": false}).to_string());
    let mut exchanges = vec![gitlab_request(false)];
    exchanges.extend(probe);
    exchanges.push(rest(
        Some("PUT"),
        "projects/acme%2Fapi/merge_requests/12/merge",
        json!([{"typed": ["squash", "false"]}, {"text": ["sha", HEAD]}]),
        json!({"iid": 12, "state": "opened", "merge_when_pipeline_succeeds": true}),
    ));
    exchanges.push(json!({"call": {"endpoint": {"rest": {"method": "POST",
            "path": "projects/acme%2Fapi/merge_requests/12/cancel_merge_when_pipeline_succeeds"}},
            "fields": []},
        "reply": {"code": 1, "out": "", "err": "HTTP 403"}}));
    let (merged, holds, unspent) = pressed(Kind::GitLab, exchanges);
    match merged {
        Err(NotMerged::Forge(why)) => assert!(
            why.contains("set !12 to merge later") && why.contains("Cancel its auto-merge"),
            "{why}"
        ),
        other => panic!("a merge later is never Ok: {other:?}"),
    }
    assert_eq!(holds.every().len(), 1, "the ask waits again");
    assert_eq!(unspent, Vec::<String>::new());
}

#[test]
fn a_squash_press_on_github_leaves_the_commit_text_to_the_repo() {
    purlis_core::unsteered!();
    let mut probe = recorded("github", "lands_through_queue");
    probe[0]["reply"]["out"] = json!(
        json!({"data": {"repository": {"pullRequest": {"id": "PR_kwDOAbc",
               "isMergeQueueEnabled": false}}}})
        .to_string()
    );
    let mut exchanges = vec![github_pull_of(
        json!({"allow_merge_commit": false, "allow_squash_merge": true}),
    )];
    exchanges.extend(probe);
    exchanges.push(rest(
        Some("PUT"),
        "repos/acme/api/pulls/12/merge",
        json!([{"text": ["merge_method", "squash"]}, {"text": ["sha", HEAD]}]),
        json!({"merged": true, "message": "Pull Request successfully merged"}),
    ));
    let (merged, holds, unspent) = pressed_as(Kind::GitHub, exchanges, true);
    assert_eq!(merged, Ok(Merged::Now));
    assert!(holds.every().is_empty());
    assert_eq!(unspent, Vec::<String>::new());
}

fn gitlab_request(squash: bool) -> Value {
    rest(
        None,
        "projects/acme%2Fapi/merge_requests/12",
        json!([]),
        json!({"iid": 12, "sha": HEAD, "target_branch": "main", "squash_on_merge": squash,
               "title": "Add the parser", "author": {"username": "octo"}}),
    )
}

#[test]
fn a_squash_press_on_gitlab_leaves_both_commit_messages_to_the_project() {
    purlis_core::unsteered!();
    let mut probe = recorded("gitlab", "lands_through_queue");
    probe[0]["reply"]["out"] = json!(json!({"id": 3, "merge_trains_enabled": false}).to_string());
    let mut exchanges = vec![gitlab_request(true)];
    exchanges.extend(probe);
    exchanges.push(rest(
        Some("PUT"),
        "projects/acme%2Fapi/merge_requests/12/merge",
        json!([{"typed": ["squash", "true"]}, {"text": ["sha", HEAD]}]),
        json!({"iid": 12, "state": "merged"}),
    ));
    let (merged, holds, unspent) = pressed_as(Kind::GitLab, exchanges, true);
    assert_eq!(merged, Ok(Merged::Now));
    assert!(holds.every().is_empty());
    assert_eq!(unspent, Vec::<String>::new());
}

#[test]
fn a_press_on_gitlab_with_a_merge_train_adds_it_with_no_commit_text() {
    purlis_core::unsteered!();
    let mut exchanges = vec![gitlab_request(false)];
    exchanges.extend(recorded("gitlab", "lands_through_queue"));
    exchanges.extend(recorded("gitlab", "enqueue_at"));
    let (merged, holds, unspent) = pressed(Kind::GitLab, exchanges);
    assert_eq!(merged, Ok(Merged::Queued));
    assert!(holds.every().is_empty());
    assert_eq!(unspent, Vec::<String>::new(), "no merge past the train");
}

/// What the forge said of the request, as a merge ask shows it.
fn facts(squash: bool) -> purlis_core::mergehold::Facts {
    purlis_core::mergehold::Facts {
        title: "Add the parser".to_owned(),
        author: "octo".to_owned(),
        checks: purlis_core::forge::checks::Checks {
            total: Some(1),
            ci: purlis_core::forge::checks::Ci::Passed,
            why: None,
            failed: Vec::new(),
        },
        ruleset: purlis_core::mergehold::Ruleset::None,
        approved_by: None,
        squash,
        read_at: 40,
    }
}
