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
//! The base is read again just before the merge or enqueue call, and a moved one merges
//! nothing; after a merge, the merged request's base is read, and one other than the ask's is
//! said (#9444).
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

/// The pull request, into `base`, in a repo that merges by a merge commit.
fn github_pull_into(base: &str) -> Value {
    rest(
        None,
        "repos/acme/api/pulls/12",
        json!([]),
        json!({"number": 12, "title": "Add the parser", "user": {"login": "octo"},
               "head": {"sha": HEAD},
               "base": {"ref": base, "repo": {"allow_merge_commit": true}}}),
    )
}

/// GitHub's merge of the pull request at [`HEAD`], by `method`.
fn github_merge(method: &str) -> Value {
    rest(
        Some("PUT"),
        "repos/acme/api/pulls/12/merge",
        json!([{"text": ["merge_method", method]}, {"text": ["sha", HEAD]}]),
        json!({"merged": true, "message": "Pull Request successfully merged"}),
    )
}

/// GitHub's answer that the repo lands with no merge queue.
fn github_no_queue() -> Vec<Value> {
    let mut probe = recorded("github", "lands_through_queue");
    probe[0]["reply"]["out"] = json!(
        json!({"data": {"repository": {"pullRequest": {"id": "PR_kwDOAbc",
               "isMergeQueueEnabled": false}}}})
        .to_string()
    );
    probe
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
    exchanges.push(github_pull());
    exchanges.extend(recorded("github", "enqueue_at"));
    let (merged, holds, unspent) = pressed(Kind::GitHub, exchanges);
    assert_eq!(merged, Ok(Merged::Queued { position: Some(1) }));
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
    exchanges.push(github_pull());
    exchanges.push(github_merge("merge"));
    exchanges.push(github_pull());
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
    exchanges.push(gitlab_request(false));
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
        Err(NotMerged::SetToMergeLater(why)) => assert!(
            why.contains("set !12 to merge later") && why.contains("Cancel its auto-merge"),
            "{why}"
        ),
        other => panic!("a merge later is never Ok: {other:?}"),
    }
    assert_eq!(holds.every().len(), 1, "the ask waits again");
    assert_eq!(unspent, Vec::<String>::new());
}

/// **A merge left set to happen later keeps its own words, even where the request now
/// conflicts** (#9845): the forge may still merge it, so the person is never told "nothing was
/// done" and the ask is never put away. Its mergeability is not read again.
#[test]
fn a_merge_left_set_for_later_keeps_its_warning_when_the_request_then_conflicts() {
    purlis_core::unsteered!();
    let mut probe = recorded("gitlab", "lands_through_queue");
    probe[0]["reply"]["out"] = json!(json!({"id": 3, "merge_trains_enabled": false}).to_string());
    let mut exchanges = vec![gitlab_request(false)];
    exchanges.extend(probe);
    exchanges.push(gitlab_request(false));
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
    // What a read after the refusal would say: the request now conflicts with its base.
    let conflicting = rest(
        None,
        "projects/acme%2Fapi/merge_requests/12",
        json!([]),
        json!({"iid": 12, "sha": HEAD, "target_branch": "main", "squash_on_merge": false,
               "has_conflicts": true, "detailed_merge_status": "conflict",
               "title": "Add the parser", "author": {"username": "octo"}}),
    );
    exchanges.push(conflicting.clone());
    let (merged, holds, unspent) = pressed(Kind::GitLab, exchanges);
    match merged {
        Err(NotMerged::SetToMergeLater(ref why)) => assert!(
            why.contains("set !12 to merge later") && why.contains("Cancel its auto-merge"),
            "{why}"
        ),
        other => panic!("a merge left set for later keeps its words: {other:?}"),
    }
    assert_eq!(
        holds.every().len(),
        1,
        "the ask waits again, never put away"
    );
    assert_eq!(
        unspent,
        vec![serde_json::to_string(&conflicting["call"]).unwrap()],
        "its mergeability is not read again"
    );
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
    let squashing =
        || github_pull_of(json!({"allow_merge_commit": false, "allow_squash_merge": true}));
    let mut exchanges = vec![squashing()];
    exchanges.extend(probe);
    exchanges.push(squashing());
    exchanges.push(github_merge("squash"));
    exchanges.push(squashing());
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
    exchanges.push(gitlab_request(true));
    exchanges.push(rest(
        Some("PUT"),
        "projects/acme%2Fapi/merge_requests/12/merge",
        json!([{"typed": ["squash", "true"]}, {"text": ["sha", HEAD]}]),
        json!({"iid": 12, "state": "merged"}),
    ));
    exchanges.push(gitlab_request(true));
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
    exchanges.push(gitlab_request(false));
    exchanges.extend(recorded("gitlab", "enqueue_at"));
    let (merged, holds, unspent) = pressed(Kind::GitLab, exchanges);
    assert_eq!(merged, Ok(Merged::Queued { position: None }));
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
            each: Vec::new(),
        },
        ruleset: purlis_core::mergehold::Ruleset::None,
        gaps: String::new(),
        approved_by: None,
        squash,
        read_at: 40,
        required: purlis_core::forge::checks::Required::Unnamed,
        reviews_read: true,
        skips_checks: None,
    }
}

/// #9444: a retarget that lands after the press's first read, while it asks how the request
/// lands, is caught by the read just before the merge call: nothing is merged, the ask waits,
/// and the person is asked again before any press merges.
#[test]
fn a_base_moved_between_the_first_read_and_the_merge_call_merges_nothing() {
    purlis_core::unsteered!();
    let mut exchanges = vec![github_pull()];
    exchanges.extend(github_no_queue());
    exchanges.push(github_pull_into("nightly"));
    // Recorded, so a merge that was made would be spent; it must not be.
    exchanges.push(github_merge("merge"));
    let (merged, holds, unspent) = pressed(Kind::GitHub, exchanges);
    assert_eq!(
        merged,
        Err(NotMerged::BaseMoved {
            was: "main".to_owned(),
            now: "nightly".to_owned()
        })
    );
    let waiting = holds.every();
    assert_eq!(waiting.len(), 1, "the ask waits");
    assert!(!waiting[0].asked, "asked of again before any press merges");
    assert_eq!(unspent.len(), 1, "only the merge is left: {unspent:?}");
    assert!(unspent[0].contains("pulls/12/merge"), "{unspent:?}");
}

/// #9444: the same on a repo that lands through a merge train: nothing is put in it.
#[test]
fn a_base_moved_before_the_enqueue_call_queues_nothing() {
    purlis_core::unsteered!();
    let mut moved = gitlab_request(false);
    moved["reply"]["out"] = json!(
        json!({"iid": 12, "sha": HEAD, "target_branch": "nightly", "squash_on_merge": false,
               "title": "Add the parser", "author": {"username": "octo"}})
        .to_string()
    );
    let mut exchanges = vec![gitlab_request(false)];
    exchanges.extend(recorded("gitlab", "lands_through_queue"));
    exchanges.push(moved);
    let train = recorded("gitlab", "enqueue_at");
    let trains = train.len();
    exchanges.extend(train);
    let (merged, holds, unspent) = pressed(Kind::GitLab, exchanges);
    assert!(
        matches!(merged, Err(NotMerged::BaseMoved { .. })),
        "{merged:?}"
    );
    assert_eq!(holds.every().len(), 1, "the ask waits");
    assert_eq!(
        unspent.len(),
        trains,
        "nothing put in the train: {unspent:?}"
    );
}

/// #9444: a retarget that lands after the last read, between it and the merge, is seen when the
/// merged request is read: the press says where it merged, for the app to tell the person.
#[test]
fn a_merge_into_another_base_than_the_asks_is_said() {
    purlis_core::unsteered!();
    let mut exchanges = vec![github_pull()];
    exchanges.extend(github_no_queue());
    exchanges.push(github_pull());
    exchanges.push(github_merge("merge"));
    exchanges.push(github_pull_into("nightly"));
    let (merged, holds, unspent) = pressed(Kind::GitHub, exchanges);
    assert_eq!(
        merged,
        Ok(Merged::NowInto {
            base: "nightly".try_into().unwrap()
        })
    );
    assert!(holds.every().is_empty(), "it merged: the ask is answered");
    assert_eq!(unspent, Vec::<String>::new());
}

/// #9463: the read of the merged request after the merge fails. Whether it merged into the
/// ask's base is not known, so the press never says it merged as asked: it says it could not
/// confirm the base, in the forge's words, for the app to tell the person.
#[test]
fn a_merge_whose_base_cannot_be_read_after_is_not_said_as_merged_as_asked() {
    purlis_core::unsteered!();
    let mut exchanges = vec![github_pull()];
    exchanges.extend(github_no_queue());
    exchanges.push(github_pull());
    exchanges.push(github_merge("merge"));
    exchanges.push(json!({
        "call": {"endpoint": {"rest": {"method": null, "path": "repos/acme/api/pulls/12"}},
                 "fields": []},
        "reply": {"code": 1, "out": "", "err": "HTTP 502: Bad Gateway"}
    }));
    let (merged, holds, unspent) = pressed(Kind::GitHub, exchanges);
    let Ok(Merged::NowUnconfirmed { why }) = &merged else {
        panic!("merged, but not said as unconfirmed: {merged:?}");
    };
    assert!(why.contains("502"), "the forge's words: {why}");
    assert!(holds.every().is_empty(), "it merged: the ask is answered");
    assert_eq!(unspent, Vec::<String>::new());
}

/// The pull request as GitHub reads it after a press: it now conflicts with its base.
fn github_conflicting() -> Value {
    rest(
        None,
        "repos/acme/api/pulls/12",
        json!([]),
        json!({"number": 12, "title": "Add the parser", "user": {"login": "octo"},
               "head": {"sha": HEAD}, "state": "open",
               "mergeable": false, "mergeable_state": "dirty",
               "base": {"ref": "main", "repo": {"allow_merge_commit": true}}}),
    )
}

/// The merge request as GitLab reads it after a press: it now conflicts with its base.
fn gitlab_conflicting() -> Value {
    rest(
        None,
        "projects/acme%2Fapi/merge_requests/12",
        json!([]),
        json!({"iid": 12, "sha": HEAD, "target_branch": "main", "squash_on_merge": false,
               "state": "opened", "has_conflicts": true, "detailed_merge_status": "conflict",
               "title": "Add the parser", "author": {"username": "octo"}}),
    )
}

/// GitLab's answer that the repo lands with no merge train.
fn gitlab_no_train() -> Vec<Value> {
    let mut probe = recorded("gitlab", "lands_through_queue");
    probe[0]["reply"]["out"] = json!(json!({"id": 3, "merge_trains_enabled": false}).to_string());
    probe
}

/// **A press whose outcome the forge did not make known is never read as a conflict**
/// (#9949): a queue entry or a merge may exist, so the ask is never put away saying nothing
/// was done. The request's mergeability is not read again, the ask waits, and the person is
/// told the forge did not confirm it.
fn not_read_as_a_conflict(
    merged: &Result<Merged, NotMerged>,
    holds: &Holds,
    unspent: &[String],
    conflicting: &Value,
    words: &str,
) {
    let Err(why) = merged else {
        panic!("nothing was confirmed, so it is no success: {merged:?}");
    };
    assert!(
        !matches!(why, NotMerged::Conflicts { .. }),
        "an unknown outcome is never put away as a conflict: {why:?}"
    );
    assert!(
        matches!(why, NotMerged::Unconfirmed(_)),
        "said as not confirmed: {why:?}"
    );
    assert!(why.to_string().contains(words), "the forge's words: {why}");
    assert_eq!(holds.every().len(), 1, "the ask waits");
    assert_eq!(
        unspent,
        [serde_json::to_string(&conflicting["call"]).unwrap()],
        "its mergeability is not read again"
    );
}

#[test]
fn an_enqueue_github_answers_with_no_queue_entry_is_never_read_as_a_conflict() {
    purlis_core::unsteered!();
    let mut exchanges = vec![github_pull()];
    exchanges.extend(recorded("github", "lands_through_queue"));
    exchanges.push(github_pull());
    let mut enqueue = recorded("github", "enqueue_at");
    enqueue[1]["reply"]["out"] =
        json!(json!({"data": {"enqueuePullRequest": {"mergeQueueEntry": null}}}).to_string());
    exchanges.extend(enqueue);
    exchanges.push(github_conflicting());
    let (merged, holds, unspent) = pressed(Kind::GitHub, exchanges);
    not_read_as_a_conflict(
        &merged,
        &holds,
        &unspent,
        &github_conflicting(),
        "no merge queue entry",
    );
}

#[test]
fn a_merge_call_that_got_no_answer_is_never_read_as_a_conflict() {
    purlis_core::unsteered!();
    let mut exchanges = vec![github_pull()];
    exchanges.extend(github_no_queue());
    exchanges.push(github_pull());
    // The merge call is answered by nobody: the transport got no answer, as on a timeout.
    exchanges.push(github_conflicting());
    let (merged, holds, unspent) = pressed(Kind::GitHub, exchanges);
    not_read_as_a_conflict(
        &merged,
        &holds,
        &unspent,
        &github_conflicting(),
        "nothing recorded this request",
    );
}

#[test]
fn a_merge_gitlab_does_not_confirm_is_never_read_as_a_conflict() {
    purlis_core::unsteered!();
    let mut exchanges = vec![gitlab_request(false)];
    exchanges.extend(gitlab_no_train());
    exchanges.push(gitlab_request(false));
    exchanges.push(rest(
        Some("PUT"),
        "projects/acme%2Fapi/merge_requests/12/merge",
        json!([{"typed": ["squash", "false"]}, {"text": ["sha", HEAD]}]),
        json!({"iid": 12, "state": "opened"}),
    ));
    exchanges.push(gitlab_conflicting());
    let (merged, holds, unspent) = pressed(Kind::GitLab, exchanges);
    not_read_as_a_conflict(
        &merged,
        &holds,
        &unspent,
        &gitlab_conflicting(),
        "GitLab did not confirm a merge",
    );
}

#[test]
fn a_train_answer_naming_no_car_is_never_read_as_a_conflict() {
    purlis_core::unsteered!();
    let mut exchanges = vec![gitlab_request(false)];
    exchanges.extend(recorded("gitlab", "lands_through_queue"));
    exchanges.push(gitlab_request(false));
    let mut train = recorded("gitlab", "enqueue_at");
    train[0]["reply"]["out"] = json!("[]");
    exchanges.extend(train);
    exchanges.push(gitlab_conflicting());
    let (merged, holds, unspent) = pressed(Kind::GitLab, exchanges);
    not_read_as_a_conflict(
        &merged,
        &holds,
        &unspent,
        &gitlab_conflicting(),
        "names no car",
    );
}

/// **A refusal the forge made outright is still read again** (#9845, #9949): GitHub refuses
/// the merge of a request whose conflict it had not worked out when the press read it, and a
/// read after says it conflicts, so the ask is put away in purlis's words.
#[test]
fn a_merge_the_forge_refused_outright_is_still_read_as_a_conflict() {
    purlis_core::unsteered!();
    let mut exchanges = vec![github_pull()];
    exchanges.extend(github_no_queue());
    exchanges.push(github_pull());
    let mut refused = github_merge("merge");
    refused["reply"] = json!({"code": 1, "out": "", "status": 405,
        "err": "Pull request has merge conflicts and Pull request not in mergeable state (HTTP 405)"});
    exchanges.push(refused);
    exchanges.push(github_conflicting());
    let (merged, holds, unspent) = pressed(Kind::GitHub, exchanges);
    assert!(
        matches!(merged, Err(NotMerged::Conflicts { ref base, .. }) if base == "main"),
        "{merged:?}"
    );
    assert!(holds.every().is_empty(), "the ask is put away");
    assert_eq!(unspent, Vec::<String>::new());
}

/// **GitLab's `locked` merge request is no conflict** (#9949): GitLab is merging it, so it is
/// settled like a closed or merged one, never a request the chat must merge its base into.
#[test]
fn a_merge_request_gitlab_has_locked_is_no_conflict() {
    purlis_core::unsteered!();
    for (state, conflicts) in [
        ("locked", false),
        ("closed", false),
        ("merged", false),
        ("opened", true),
    ] {
        let mut read = gitlab_conflicting();
        let mut out: Value = serde_json::from_str(read["reply"]["out"].as_str().unwrap()).unwrap();
        out["state"] = json!(state);
        read["reply"]["out"] = json!(out.to_string());
        let text = json!({"source": "GitLab REST", "exchanges": [read]});
        let transport = Arc::new(Recorded::parse(&text.to_string()).unwrap());
        let backend = Forge::default_of(Kind::GitLab).backend_over(transport);
        let forge = ByForge {
            backend: backend.as_ref(),
            caller: Caller::window(),
            path: "acme/api".to_owned(),
        };
        let at = purlis_core::mergehold::MergeForge::at(&forge, &key()).expect("it reads");
        assert_eq!(at.conflicts, conflicts, "{state}");
    }
}

/// **A press that queues the request says where it stands in the queue** (#9949, #9920), as
/// GitHub's `mergeQueueEntry.position` names it.
#[test]
fn a_press_that_queues_on_github_says_its_place_in_the_queue() {
    purlis_core::unsteered!();
    let mut exchanges = vec![github_pull()];
    exchanges.extend(recorded("github", "lands_through_queue"));
    exchanges.push(github_pull());
    let mut enqueue = recorded("github", "enqueue_at");
    let mut out: Value =
        serde_json::from_str(enqueue[1]["reply"]["out"].as_str().unwrap()).unwrap();
    out["data"]["enqueuePullRequest"]["mergeQueueEntry"]["position"] = json!(3);
    enqueue[1]["reply"]["out"] = json!(out.to_string());
    exchanges.extend(enqueue);
    let (merged, holds, unspent) = pressed(Kind::GitHub, exchanges);
    assert_eq!(merged, Ok(Merged::Queued { position: Some(3) }));
    assert!(holds.every().is_empty());
    assert_eq!(unspent, Vec::<String>::new());
}

/// GitHub's answer to a mutation that failed on its side, a timeout among such failures: GraphQL
/// errors of no kind, in an HTTP 200 (#10062).
const GRAPHQL_TIMEOUT: &str = r#"{"data":null,"errors":[{"message":"Something went wrong while executing your query. This may be the result of a timeout, or it could be a GitHub bug."}]}"#;

/// The enqueue, answered `reply`, after the reads a press makes first, then a read that says the
/// request now conflicts.
fn enqueue_answered(reply: Value) -> Vec<Value> {
    let mut exchanges = vec![github_pull()];
    exchanges.extend(recorded("github", "lands_through_queue"));
    exchanges.push(github_pull());
    let mut enqueue = recorded("github", "enqueue_at");
    enqueue[1]["reply"] = reply;
    exchanges.extend(enqueue);
    exchanges.push(github_conflicting());
    exchanges
}

/// **#10062, item 1: GraphQL errors in a 200 on the enqueue are never read as a refusal.**
/// GitHub reports a mutation's timeout that way even where the request was queued, so the ask
/// is not put away as a conflict: it waits, and the person is told the forge did not confirm it.
/// Over the native transport (a status of 200) and through `gh` (none, its words on stderr).
#[test]
fn an_enqueue_answered_with_graphql_errors_of_no_kind_is_never_read_as_a_conflict() {
    purlis_core::unsteered!();
    for reply in [
        json!({"code": 1, "out": GRAPHQL_TIMEOUT, "status": 200,
               "err": "GraphQL: Something went wrong while executing your query."}),
        json!({"code": 1, "out": GRAPHQL_TIMEOUT,
               "err": "GraphQL: Something went wrong while executing your query."}),
    ] {
        let (merged, holds, unspent) = pressed(Kind::GitHub, enqueue_answered(reply));
        not_read_as_a_conflict(
            &merged,
            &holds,
            &unspent,
            &github_conflicting(),
            "Something went wrong",
        );
    }
}

/// **#10062, item 1: a GraphQL refusal of a kind that refuses before acting still is one**: GitHub
/// refused the enqueue as the request's state stands, so a read after that says it conflicts puts
/// the ask away.
#[test]
fn an_enqueue_github_refused_outright_in_graphql_is_still_read_as_a_conflict() {
    purlis_core::unsteered!();
    let refused = r#"{"data":null,"errors":[{"type":"UNPROCESSABLE","message":"Pull request is not mergeable"}]}"#;
    let reply = json!({"code": 1, "out": refused, "status": 200,
                       "err": "GraphQL: Pull request is not mergeable"});
    let (merged, holds, unspent) = pressed(Kind::GitHub, enqueue_answered(reply));
    assert!(
        matches!(merged, Err(NotMerged::Conflicts { ref base, .. }) if base == "main"),
        "{merged:?}"
    );
    assert!(holds.every().is_empty(), "the ask is put away");
    assert_eq!(unspent, Vec::<String>::new());
}

/// The merge, answered `reply`, after the reads a press makes first, then a read that says the
/// request now conflicts.
fn merge_answered(reply: Value) -> Vec<Value> {
    let mut exchanges = vec![github_pull()];
    exchanges.extend(github_no_queue());
    exchanges.push(github_pull());
    let mut merge = github_merge("merge");
    merge["reply"] = reply;
    exchanges.push(merge);
    exchanges.push(github_conflicting());
    exchanges
}

/// **#10062, item 2: a merge GitHub answered as done, in words that do not parse, is unconfirmed**:
/// it said it acted, but not what it did, so the ask is never put away as a conflict.
#[test]
fn a_merge_answered_with_a_success_that_does_not_parse_is_never_read_as_a_conflict() {
    purlis_core::unsteered!();
    for reply in [
        json!({"code": 0, "out": "<html>upstream</html>", "status": 200, "err": ""}),
        json!({"code": 0, "out": "<html>upstream</html>", "err": ""}),
    ] {
        let (merged, holds, unspent) = pressed(Kind::GitHub, merge_answered(reply));
        not_read_as_a_conflict(
            &merged,
            &holds,
            &unspent,
            &github_conflicting(),
            "malformed JSON",
        );
    }
}

/// **#10062, item 2: a 5xx `gh` said is read as the same 5xx over HTTP**: the forge failed on its
/// own side, and may have merged, so the ask is never put away as a conflict.
#[test]
fn a_merge_gh_says_failed_on_githubs_side_is_never_read_as_a_conflict() {
    purlis_core::unsteered!();
    for err in [
        "gh: Server Error (HTTP 502)\n",
        "gh: Gateway Timeout (HTTP 504)",
    ] {
        let reply = json!({"code": 1, "out": "", "err": err});
        let (merged, holds, unspent) = pressed(Kind::GitHub, merge_answered(reply));
        not_read_as_a_conflict(&merged, &holds, &unspent, &github_conflicting(), "(HTTP 50");
    }
}

/// **#10062, item 3: a queue probe that failed sent no enqueue**, so the person is told the forge
/// refused, never that the request may have been queued. The probe failed on GitHub's side (a
/// 502), which for a write would read as maybe made.
#[test]
fn an_enqueue_whose_queue_probe_failed_is_said_as_refused_not_as_maybe_queued() {
    purlis_core::unsteered!();
    let mut exchanges = vec![github_pull()];
    exchanges.extend(recorded("github", "lands_through_queue"));
    exchanges.push(github_pull());
    let mut probe = recorded("github", "enqueue_at")[0].clone();
    probe["reply"] = json!({"code": 1, "out": "", "status": 502, "err": "Server Error (HTTP 502)"});
    exchanges.push(probe);
    // The forge's refusal is read again (#9845): the request does not conflict.
    exchanges.push(github_pull());
    let (merged, holds, unspent) = pressed(Kind::GitHub, exchanges);
    let Err(NotMerged::Forge(words)) = &merged else {
        panic!("said as the forge's refusal, not as maybe queued: {merged:?}");
    };
    assert!(words.contains("lands through a merge queue"), "{words}");
    assert_eq!(holds.every().len(), 1, "the ask waits");
    assert_eq!(unspent, Vec::<String>::new(), "no enqueue was sent");
}

/// **A 5xx `gh` or `glab` said bare is read as the same 5xx over HTTP** (#10085's review): when the
/// forge's answer is no JSON (a proxy's HTML 502), the CLI says only `gh: HTTP 502`, and the merge
/// may still have been made, so the ask is never put away as a conflict.
#[test]
fn a_merge_a_cli_said_only_a_bare_5xx_for_is_never_read_as_a_conflict() {
    purlis_core::unsteered!();
    let proxy = "<html><body><h1>502 Bad Gateway</h1></body></html>\n";
    let reply = json!({"code": 1, "out": proxy, "err": "gh: HTTP 502\n"});
    let (merged, holds, unspent) = pressed(Kind::GitHub, merge_answered(reply));
    not_read_as_a_conflict(&merged, &holds, &unspent, &github_conflicting(), "HTTP 502");

    let mut exchanges = vec![gitlab_request(false)];
    exchanges.extend(gitlab_no_train());
    exchanges.push(gitlab_request(false));
    let mut merge = rest(
        Some("PUT"),
        "projects/acme%2Fapi/merge_requests/12/merge",
        json!([{"typed": ["squash", "false"]}, {"text": ["sha", HEAD]}]),
        json!({}),
    );
    merge["reply"] = json!({"code": 1, "out": proxy, "err": "glab: HTTP 502\n"});
    exchanges.push(merge);
    exchanges.push(gitlab_conflicting());
    let (merged, holds, unspent) = pressed(Kind::GitLab, exchanges);
    not_read_as_a_conflict(&merged, &holds, &unspent, &gitlab_conflicting(), "HTTP 502");
}

/// **An enqueue whose GraphQL answer does not say it was refused is never read as a conflict**
/// (#10085's review): the mutation gave its entry beside an error on a field inside it (GraphQL
/// answers partly), `gh api graphql` said an error in words of its own with no answer to read, or
/// `gh` said only a bare 502. Each may have queued the request, so the ask waits.
#[test]
fn an_enqueue_whose_graphql_answer_does_not_say_it_was_refused_is_never_read_as_a_conflict() {
    purlis_core::unsteered!();
    let partial = r#"{"data":{"enqueuePullRequest":{"mergeQueueEntry":{"position":1,"pullRequest":null}}},"errors":[{"type":"FORBIDDEN","path":["enqueuePullRequest","mergeQueueEntry","pullRequest"],"message":"Resource not accessible by integration"}]}"#;
    for (reply, words) in [
        (
            json!({"code": 1, "out": partial, "status": 200,
                   "err": "GraphQL: Resource not accessible by integration"}),
            "Resource not accessible",
        ),
        (
            json!({"code": 1, "out": partial,
                   "err": "gh: Resource not accessible by integration\n"}),
            "Resource not accessible",
        ),
        (
            json!({"code": 1, "out": "",
                   "err": "gh: Something went wrong while executing your query.\n"}),
            "Something went wrong",
        ),
        (
            json!({"code": 1, "out": "<html>502 Bad Gateway</html>", "err": "gh: HTTP 502\n"}),
            "HTTP 502",
        ),
    ] {
        let (merged, holds, unspent) = pressed(Kind::GitHub, enqueue_answered(reply));
        not_read_as_a_conflict(&merged, &holds, &unspent, &github_conflicting(), words);
    }
}
