// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A merge pinned to its head follows `guards.merge` whichever way the chat sends it** (#8712).
//!
//! `gh api -X PUT …/pulls/N/merge -f merge_method=merge -f sha=<head>` and `gh pr merge --merge
//! --match-head-commit <head>` (GraphQL `mergePullRequest` with `mergeMethod: MERGE` and
//! `expectedHeadOid`) were each read as carrying the merge label `merge`: the merge method's enum
//! value was scanned as text a bot merges on. So `log` never let them through: the REST merge fell
//! back to the hold and raised an Ask, and the GraphQL merge was refused with nobody asked.
//!
//! - Under `log` (and `off`) each is carried, and `log` records one line.
//! - Under `enforce` each is the held act the window asks the person about.
//! - Where there is nobody to ask, each is refused.
//! - **A merge that does not pin its head is never carried**, in any mode: what it would merge is
//!   whatever the head is when the forge reads it.
//! - Another repo's pull request is refused in every mode, and nobody is asked.

use std::sync::{Arc, Mutex};

use purlis_core::enforcement::Mode;
use purlis_core::forge::mergestance::{MergeStance, PolicyMergeStance};
use purlis_core::forge::proxy::{ChatId, HeldSink, Kind, ObjectRepo, Outcome, Refusal};
use purlis_core::heldact::Requested;

use crate::support::forge_proxy::{Scene, graphql};

const HEAD: &str = "6dcb09b5b57875f334f61aebed695e2e4193db5e";

/// Which repo, and which pull request number, a node id is.
struct Pulls;

impl ObjectRepo for Pulls {
    fn repo_of(&self, _: Kind, _: &str, id: &str) -> Option<String> {
        match id {
            "PR_kwDO_7" => Some("acme/app".to_owned()),
            "PR_other" => Some("acme/other".to_owned()),
            _ => None,
        }
    }

    fn pull_of(&self, kind: Kind, host: &str, id: &str) -> Option<(String, u64)> {
        let path = self.repo_of(kind, host, id)?;
        Some((path, 7))
    }
}

#[derive(Default)]
struct Asked(Mutex<Vec<Requested>>);

struct Sink(Arc<Asked>);

impl HeldSink for Sink {
    fn ask(&self, _: &ChatId, requested: &Requested) -> String {
        self.0.0.lock().unwrap().push(requested.clone());
        "purlis holds merges. It has asked the person.".to_owned()
    }
}

type Lines = Arc<Mutex<Vec<(String, String)>>>;

/// A scene whose `guards.merge` is `mode`, with a person to ask where `asks`, the lines `log`
/// recorded, and what the person was asked.
fn scene(mode: Mode, asks: bool) -> (Scene, Lines, Arc<Asked>) {
    let lines: Lines = Arc::default();
    let kept = lines.clone();
    let stance = PolicyMergeStance::reading(
        move || mode,
        move |chat, said| {
            kept.lock()
                .unwrap()
                .push((chat.to_owned(), said.to_owned()));
        },
    );
    let asked = Arc::new(Asked::default());
    let sink = asked.clone();
    let s = Scene::tuned(Pulls, move |proxy| {
        let proxy = proxy.with_merge_stance(Arc::new(stance));
        if asks {
            proxy.with_held(Box::new(Sink(sink)))
        } else {
            proxy
        }
    });
    (s, lines, asked)
}

/// What `gh api -X PUT repos/acme/app/pulls/7/merge -f merge_method=<method> [-f sha=<head>]`
/// sends, on the repo `repo`.
fn rest_merge(s: &Scene, repo: &str, method: &str, sha: Option<&str>) -> Outcome {
    let mut body = serde_json::json!({ "merge_method": method });
    if let Some(sha) = sha {
        body["sha"] = sha.into();
    }
    s.send(
        "PUT",
        "api.github.com",
        &format!("/repos/{repo}/pulls/7/merge"),
        &serde_json::to_vec(&body).unwrap(),
    )
}

/// What `gh pr merge --<method> [--match-head-commit <head>]` sends: one `mergePullRequest` whose
/// input is a variable.
fn gh_pr_merge(s: &Scene, id: &str, method: &str, head: Option<&str>) -> Outcome {
    let mut input = serde_json::json!({ "pullRequestId": id, "mergeMethod": method });
    if let Some(head) = head {
        input["expectedHeadOid"] = head.into();
    }
    s.send(
        "POST",
        "api.github.com",
        "/graphql",
        &graphql(
            "mutation PullRequestMerge($input:MergePullRequestInput!){mergePullRequest(input: $input){clientMutationId}}",
            serde_json::json!({ "input": input }),
        ),
    )
}

fn forwarded(out: &Outcome) -> bool {
    matches!(out, Outcome::Forward(_))
}

fn asked_for(out: &Outcome) -> bool {
    matches!(out, Outcome::Held(held) if held.refusal == Refusal::Merge
        && held.said.contains("It has asked the person"))
}

#[test]
fn under_log_a_rest_merge_that_pins_its_head_is_carried_and_logged_by_every_method() {
    purlis_core::unsteered!();
    let (s, lines, asked) = scene(Mode::Log, true);
    for method in ["merge", "squash", "rebase"] {
        let out = rest_merge(&s, "acme/app", method, Some(HEAD));
        assert!(forwarded(&out), "{method}: {out:?}");
    }
    assert_eq!(
        *lines.lock().unwrap(),
        vec![("chat-a".to_owned(), "github.com/acme/app".to_owned()); 3]
    );
    assert!(asked.0.lock().unwrap().is_empty(), "nobody is asked");
}

#[test]
fn under_log_gh_pr_merge_with_its_head_pinned_is_carried_and_logged_by_every_method() {
    purlis_core::unsteered!();
    let (s, lines, asked) = scene(Mode::Log, true);
    for method in ["MERGE", "SQUASH", "REBASE"] {
        let out = gh_pr_merge(&s, "PR_kwDO_7", method, Some(HEAD));
        assert!(forwarded(&out), "{method}: {out:?}");
    }
    assert_eq!(
        *lines.lock().unwrap(),
        vec![("chat-a".to_owned(), "github.com/acme/app".to_owned()); 3]
    );
    assert!(asked.0.lock().unwrap().is_empty(), "nobody is asked");
}

#[test]
fn under_off_both_are_carried_and_nothing_is_logged() {
    purlis_core::unsteered!();
    let (s, lines, _) = scene(Mode::Off, true);
    assert!(forwarded(&rest_merge(&s, "acme/app", "merge", Some(HEAD))));
    assert!(forwarded(&gh_pr_merge(
        &s,
        "PR_kwDO_7",
        "MERGE",
        Some(HEAD)
    )));
    assert!(lines.lock().unwrap().is_empty());
}

#[test]
fn under_enforce_both_raise_an_ask_and_nothing_is_carried() {
    purlis_core::unsteered!();
    let (s, lines, asked) = scene(Mode::Enforce, true);
    let out = rest_merge(&s, "acme/app", "merge", Some(HEAD));
    assert!(asked_for(&out), "rest: {out:?}");
    let out = gh_pr_merge(&s, "PR_kwDO_7", "MERGE", Some(HEAD));
    assert!(asked_for(&out), "graphql: {out:?}");
    assert_eq!(asked.0.lock().unwrap().len(), 2, "one ask for each");
    assert!(lines.lock().unwrap().is_empty());
}

#[test]
fn under_enforce_with_nobody_to_ask_both_are_refused() {
    purlis_core::unsteered!();
    let (s, lines, _) = scene(Mode::Enforce, false);
    for out in [
        rest_merge(&s, "acme/app", "merge", Some(HEAD)),
        gh_pr_merge(&s, "PR_kwDO_7", "MERGE", Some(HEAD)),
    ] {
        assert!(matches!(out, Outcome::Refused(Refusal::Merge)), "{out:?}");
    }
    assert!(lines.lock().unwrap().is_empty());
}

#[test]
fn a_merge_that_does_not_pin_its_head_is_never_carried_in_any_mode() {
    purlis_core::unsteered!();
    for mode in [Mode::Off, Mode::Log, Mode::Enforce] {
        let (s, lines, _) = scene(mode, true);
        for out in [
            rest_merge(&s, "acme/app", "merge", None),
            rest_merge(&s, "acme/app", "squash", Some("")),
            rest_merge(&s, "acme/app", "squash", Some("main")),
            gh_pr_merge(&s, "PR_kwDO_7", "MERGE", None),
            gh_pr_merge(&s, "PR_kwDO_7", "SQUASH", Some("")),
            gh_pr_merge(&s, "PR_kwDO_7", "SQUASH", Some("HEAD")),
        ] {
            assert!(!forwarded(&out), "{mode:?}: {out:?}");
        }
        assert!(lines.lock().unwrap().is_empty(), "{mode:?}");
    }
}

#[test]
fn another_repos_pull_request_is_refused_in_every_mode_and_nobody_is_asked() {
    purlis_core::unsteered!();
    for mode in [Mode::Off, Mode::Log, Mode::Enforce] {
        let (s, lines, asked) = scene(mode, true);
        let out = rest_merge(&s, "acme/other", "merge", Some(HEAD));
        assert!(
            matches!(out, Outcome::Refused(Refusal::OtherRepo)),
            "{mode:?}: {out:?}"
        );
        for id in ["PR_other", "PR_unknown"] {
            let out = gh_pr_merge(&s, id, "MERGE", Some(HEAD));
            assert!(
                matches!(out, Outcome::Refused(_)),
                "{mode:?}, {id}: {out:?}"
            );
        }
        assert!(lines.lock().unwrap().is_empty(), "{mode:?}");
        assert!(asked.0.lock().unwrap().is_empty(), "{mode:?}");
    }
}

#[test]
fn the_method_is_exempt_only_as_its_own_enum_value_and_a_merge_command_elsewhere_still_holds() {
    purlis_core::unsteered!();
    let (s, lines, _) = scene(Mode::Log, true);
    let put = |body: serde_json::Value| {
        s.send(
            "PUT",
            "api.github.com",
            "/repos/acme/app/pulls/7/merge",
            &serde_json::to_vec(&body).unwrap(),
        )
    };
    for body in [
        serde_json::json!({"merge_method": "merge", "sha": HEAD, "commit_title": "merge"}),
        serde_json::json!({"merge_method": "merge", "sha": HEAD, "commit_message": "bors r+"}),
        serde_json::json!({"merge_method": "ship-it", "sha": HEAD}),
    ] {
        let out = put(body.clone());
        assert!(!forwarded(&out), "{body}: {out:?}");
    }
    let doc = |input: serde_json::Value| {
        s.send(
            "POST",
            "api.github.com",
            "/graphql",
            &graphql(
                "mutation($input:MergePullRequestInput!){mergePullRequest(input: $input){clientMutationId}}",
                serde_json::json!({ "input": input }),
            ),
        )
    };
    for input in [
        serde_json::json!({"pullRequestId": "PR_kwDO_7", "mergeMethod": "MERGE", "expectedHeadOid": HEAD, "commitHeadline": "merge"}),
        serde_json::json!({"pullRequestId": "PR_kwDO_7", "mergeMethod": "MERGE", "expectedHeadOid": HEAD, "commitBody": "bors r+"}),
        serde_json::json!({"pullRequestId": "PR_kwDO_7", "mergeMethod": "ship-it", "expectedHeadOid": HEAD}),
    ] {
        let out = doc(input.clone());
        assert!(!forwarded(&out), "{input}: {out:?}");
    }
    assert!(lines.lock().unwrap().is_empty());
}

/// What `gh api graphql` sends for an enqueue: `enqueuePullRequest`, pinned where `head` is.
fn enqueue(s: &Scene, head: Option<&str>) -> Outcome {
    let mut input = serde_json::json!({ "pullRequestId": "PR_kwDO_7" });
    if let Some(head) = head {
        input["expectedHeadOid"] = head.into();
    }
    s.send(
        "POST",
        "api.github.com",
        "/graphql",
        &graphql(
            "mutation($input:EnqueuePullRequestInput!){enqueuePullRequest(input: $input){mergeQueueEntry{position}}}",
            serde_json::json!({ "input": input }),
        ),
    )
}

/// **A pin is a whole commit id** (#8716): 40 hex digits (SHA-1) or 64 (SHA-256). A shorter one
/// could only fail at the forge, or be read as a prefix of whatever commit it matches.
#[test]
fn under_log_a_pin_shorter_than_a_whole_commit_id_is_not_carried() {
    purlis_core::unsteered!();
    let (s, lines, _) = scene(Mode::Log, true);
    for pin in [
        &HEAD[..7],
        &HEAD[..12],
        &HEAD[..39],
        "6dcb09b5b57875f334f61aebed695e2e4193db5e0",
    ] {
        let out = rest_merge(&s, "acme/app", "merge", Some(pin));
        assert!(!forwarded(&out), "rest {pin}: {out:?}");
        let out = gh_pr_merge(&s, "PR_kwDO_7", "MERGE", Some(pin));
        assert!(!forwarded(&out), "graphql {pin}: {out:?}");
        let out = enqueue(&s, Some(pin));
        assert!(!forwarded(&out), "enqueue {pin}: {out:?}");
    }
    assert!(lines.lock().unwrap().is_empty());
    let sha256 = format!("{HEAD}{}", &HEAD[..24]);
    assert!(forwarded(&rest_merge(
        &s,
        "acme/app",
        "merge",
        Some(&sha256)
    )));
    assert!(forwarded(&gh_pr_merge(
        &s,
        "PR_kwDO_7",
        "MERGE",
        Some(&sha256)
    )));
}

/// **A REST merge's `sha` is a JSON string** (#8716): a 40-digit JSON number read as its digits
/// would be forwarded as a number, which the forge may read otherwise.
#[test]
fn under_log_a_rest_merge_whose_sha_is_a_number_is_not_carried() {
    purlis_core::unsteered!();
    let (s, lines, _) = scene(Mode::Log, true);
    let digits = "1234567890123456789012345678901234567890";
    for body in [
        format!(r#"{{"merge_method":"merge","sha":{digits}}}"#),
        format!(r#"{{"merge_method":"merge","sha":["{HEAD}"]}}"#),
        r#"{"merge_method":"merge","sha":true}"#.to_owned(),
    ] {
        let out = s.send(
            "PUT",
            "api.github.com",
            "/repos/acme/app/pulls/7/merge",
            body.as_bytes(),
        );
        assert!(!forwarded(&out), "{body}: {out:?}");
    }
    assert!(lines.lock().unwrap().is_empty());
}

/// **On GitHub a pinned merge's body is JSON** (#8716): a form-encoded pin is safe only while
/// GitHub keeps refusing a body that is not JSON.
#[test]
fn under_log_a_form_encoded_github_merge_is_not_carried() {
    purlis_core::unsteered!();
    let (s, lines, _) = scene(Mode::Log, true);
    let body = format!("merge_method=merge&sha={HEAD}");
    let out = s.send(
        "PUT",
        "api.github.com",
        "/repos/acme/app/pulls/7/merge",
        body.as_bytes(),
    );
    assert!(!forwarded(&out), "{out:?}");
    assert!(lines.lock().unwrap().is_empty());
}

/// **An enqueue names the head it queues, as a merge does** (#8716): without `expectedHeadOid`
/// the queue would merge whatever the head is when it reaches the front. `land-direct.sh` and
/// `tools/land.mjs` already send it.
#[test]
fn under_log_an_enqueue_is_carried_only_pinned_to_its_head() {
    purlis_core::unsteered!();
    for mode in [Mode::Log, Mode::Off] {
        let (s, lines, _) = scene(mode, true);
        for pin in [None, Some(""), Some("HEAD")] {
            let out = enqueue(&s, pin);
            assert!(!forwarded(&out), "{mode:?}, {pin:?}: {out:?}");
        }
        assert!(lines.lock().unwrap().is_empty(), "{mode:?}");
        let out = enqueue(&s, Some(HEAD));
        assert!(forwarded(&out), "{mode:?}: {out:?}");
    }
}

/// A GraphQL document sent as it is, with no variables.
fn document(s: &Scene, query: &str) -> Outcome {
    s.send(
        "POST",
        "api.github.com",
        "/graphql",
        &graphql(query, serde_json::json!({})),
    )
}

/// **A pin is read from one `input` alone** (#8766): a mutation is pinned only with exactly one
/// argument, `input`, naming `expectedHeadOid` once at its top level. A repeated `input`, or
/// another argument beside it, leaves which pin the forge reads to the forge.
#[test]
fn under_log_a_merge_whose_input_is_repeated_or_has_company_is_not_carried() {
    purlis_core::unsteered!();
    for mode in [Mode::Log, Mode::Off] {
        let (s, lines, _) = scene(mode, true);
        for field in ["mergePullRequest", "enqueuePullRequest"] {
            for args in [
                format!(
                    "input:{{pullRequestId:\"PR_kwDO_7\", expectedHeadOid:\"{HEAD}\"}}, input:{{pullRequestId:\"PR_kwDO_7\"}}"
                ),
                format!(
                    "input:{{pullRequestId:\"PR_kwDO_7\"}}, input:{{pullRequestId:\"PR_kwDO_7\", expectedHeadOid:\"{HEAD}\"}}"
                ),
                format!(
                    "input:{{pullRequestId:\"PR_kwDO_7\"}}, pin:{{expectedHeadOid:\"{HEAD}\"}}"
                ),
                format!(
                    "input:{{pullRequestId:\"PR_kwDO_7\", expectedHeadOid:\"{HEAD}\", expectedHeadOid:\"{HEAD}\"}}"
                ),
            ] {
                let out = document(
                    &s,
                    &format!("mutation{{ {field}({args}){{ clientMutationId }} }}"),
                );
                assert!(!forwarded(&out), "{mode:?}, {field}({args}): {out:?}");
            }
        }
        assert!(lines.lock().unwrap().is_empty(), "{mode:?}");
    }
}

/// **A pin a level deeper than `input`'s top is no pin** (#8766): the forge reads
/// `expectedHeadOid` only where its input type puts it.
#[test]
fn under_log_a_pin_nested_below_the_input_is_not_carried() {
    purlis_core::unsteered!();
    for mode in [Mode::Log, Mode::Off] {
        let (s, lines, _) = scene(mode, true);
        for field in ["mergePullRequest", "enqueuePullRequest"] {
            for input in [
                format!("{{pullRequestId:\"PR_kwDO_7\", head:{{expectedHeadOid:\"{HEAD}\"}}}}"),
                format!("{{pullRequestId:\"PR_kwDO_7\", heads:[{{expectedHeadOid:\"{HEAD}\"}}]}}"),
            ] {
                let out = document(
                    &s,
                    &format!("mutation{{ {field}(input:{input}){{ clientMutationId }} }}"),
                );
                assert!(!forwarded(&out), "{mode:?}, {field}{input}: {out:?}");
            }
        }
        assert!(lines.lock().unwrap().is_empty(), "{mode:?}");
    }
}

/// **What the steward's own landing sends still lands** (#8766): `land-direct.sh`'s enqueue,
/// its values as variables, and `gh api -X PUT …/pulls/N/merge -f sha=<head>`, which sends a JSON
/// body with nothing but the `sha`.
#[test]
fn under_log_land_directs_enqueue_and_a_rest_merge_by_its_sha_alone_are_carried() {
    purlis_core::unsteered!();
    let (s, lines, asked) = scene(Mode::Log, true);
    let out = s.send(
        "POST",
        "api.github.com",
        "/graphql",
        &graphql(
            "mutation($id: ID!, $head: GitObjectID!) { enqueuePullRequest(input: {pullRequestId: $id, expectedHeadOid: $head}) { mergeQueueEntry { state position } } }",
            serde_json::json!({ "id": "PR_kwDO_7", "head": HEAD }),
        ),
    );
    assert!(forwarded(&out), "enqueue: {out:?}");
    let out = s.send(
        "PUT",
        "api.github.com",
        "/repos/acme/app/pulls/7/merge",
        &serde_json::to_vec(&serde_json::json!({ "sha": HEAD })).unwrap(),
    );
    assert!(forwarded(&out), "rest merge: {out:?}");
    assert_eq!(lines.lock().unwrap().len(), 2, "one line for each");
    assert!(asked.0.lock().unwrap().is_empty(), "nobody is asked");
}

fn said_of(out: &Outcome) -> &str {
    match out {
        Outcome::Held(held) => &held.said,
        other => panic!("held, not {other:?}"),
    }
}

/// #9023: under `log`, an unpinned merge or enqueue is held, and the chat is told the way to have
/// it carried: the same request with `expectedHeadOid` set to the head's full commit id. Under
/// `enforce` a pin changes nothing, so the sentence does not say so.
#[test]
fn under_log_a_held_unpinned_merge_or_enqueue_tells_the_chat_to_pin_expected_head_oid() {
    purlis_core::unsteered!();
    let (s, _, asked) = scene(Mode::Log, true);
    for out in [
        enqueue(&s, None),
        gh_pr_merge(&s, "PR_kwDO_7", "MERGE", None),
    ] {
        let said = said_of(&out);
        assert!(said.contains("It has asked the person"), "{said}");
        assert!(
            said.contains("expectedHeadOid") && said.contains("full commit id"),
            "{said}"
        );
        assert!(said.contains("without an ask"), "{said}");
    }
    assert_eq!(asked.0.lock().unwrap().len(), 2, "each was asked once");

    let (s, _, _) = scene(Mode::Enforce, true);
    for out in [
        enqueue(&s, None),
        gh_pr_merge(&s, "PR_kwDO_7", "MERGE", None),
    ] {
        assert!(!said_of(&out).contains("expectedHeadOid"), "{out:?}");
    }
}

/// What the pin hint of #9023 says, in every spelling of its field.
const PIN_HINT: &str = "full commit id";

/// What `glab api -X PUT projects/group%2Fproj/merge_requests/7/merge` sends with `body`.
fn gitlab_merge(s: &Scene, body: serde_json::Value) -> Outcome {
    s.send(
        "PUT",
        "gitlab.com",
        "/api/v4/projects/group%2Fproj/merge_requests/7/merge",
        &serde_json::to_vec(&body).unwrap(),
    )
}

/// #9023: a REST merge held under `log` or `off` only because its `sha` is not the head's whole
/// commit id, on GitHub or GitLab, is told that the same request pinned goes through, by `sha`.
#[test]
fn under_log_and_off_a_rest_merge_held_for_its_pin_alone_is_told_to_pin_its_sha() {
    purlis_core::unsteered!();
    for mode in [Mode::Log, Mode::Off] {
        let (s, lines, asked) = scene(mode, true);
        for out in [
            rest_merge(&s, "acme/app", "merge", Some(&HEAD[..12])),
            gitlab_merge(&s, serde_json::json!({ "sha": &HEAD[..12] })),
        ] {
            let said = said_of(&out);
            assert!(said.contains("It has asked the person"), "{mode:?}: {said}");
            assert!(
                said.contains("`sha`") && said.contains(PIN_HINT),
                "{mode:?}: {said}"
            );
            assert!(!said.contains("expectedHeadOid"), "{mode:?}: {said}");
        }
        assert_eq!(
            asked.0.lock().unwrap().len(),
            2,
            "{mode:?}: each asked once"
        );
        assert!(lines.lock().unwrap().is_empty(), "{mode:?}");
    }
}

/// #9023: under `off` too an unpinned GraphQL merge or enqueue is held, and a pin carries it, so
/// the chat is told so.
#[test]
fn under_off_a_held_unpinned_merge_or_enqueue_tells_the_chat_to_pin_expected_head_oid() {
    purlis_core::unsteered!();
    let (s, _, asked) = scene(Mode::Off, true);
    for out in [
        enqueue(&s, None),
        gh_pr_merge(&s, "PR_kwDO_7", "MERGE", None),
    ] {
        let said = said_of(&out);
        assert!(
            said.contains("expectedHeadOid") && said.contains(PIN_HINT),
            "{said}"
        );
    }
    assert_eq!(asked.0.lock().unwrap().len(), 2, "each was asked once");
}

/// #9023: a REST merge that pins its whole head and is held for another reason (a merge command
/// in its text, a quick action on GitLab) is not told that pinning it carries it: it would not.
#[test]
fn a_pinned_rest_merge_held_for_another_reason_is_not_told_to_pin_it() {
    purlis_core::unsteered!();
    for mode in [Mode::Log, Mode::Off] {
        let (s, lines, asked) = scene(mode, true);
        for body in [
            serde_json::json!({"merge_method": "merge", "sha": HEAD, "commit_message": "bors r+"}),
            serde_json::json!({"sha": HEAD, "commit_title": "merge"}),
        ] {
            let out = rest_merge_body(&s, &body);
            assert!(asked_for(&out), "{mode:?}, {body}: {out:?}");
            assert!(
                !said_of(&out).contains(PIN_HINT),
                "{mode:?}, {body}: {out:?}"
            );
        }
        let out = gitlab_merge(
            &s,
            serde_json::json!({"sha": HEAD, "merge_commit_message": "/merge"}),
        );
        assert!(!forwarded(&out), "{mode:?}: {out:?}");
        if let Outcome::Held(held) = &out {
            assert!(!held.said.contains(PIN_HINT), "{mode:?}: {}", held.said);
        }
        assert!(lines.lock().unwrap().is_empty(), "{mode:?}");
        assert!(!asked.0.lock().unwrap().is_empty(), "{mode:?}");
    }
}

fn rest_merge_body(s: &Scene, body: &serde_json::Value) -> Outcome {
    s.send(
        "PUT",
        "api.github.com",
        "/repos/acme/app/pulls/7/merge",
        &serde_json::to_vec(body).unwrap(),
    )
}

/// #9023: a held act that is no merge (a tag) is told nothing of a pin, in any mode.
#[test]
fn a_held_act_that_is_no_merge_is_told_nothing_of_a_pin() {
    purlis_core::unsteered!();
    for mode in [Mode::Off, Mode::Log, Mode::Enforce] {
        let (s, _, asked) = scene(mode, true);
        let out = s.send(
            "POST",
            "api.github.com",
            "/repos/acme/app/git/refs",
            format!(r#"{{"ref":"refs/tags/v1","sha":"{HEAD}"}}"#).as_bytes(),
        );
        let said = said_of(&out);
        assert!(said.contains("It has asked the person"), "{mode:?}: {said}");
        assert!(!said.contains(PIN_HINT), "{mode:?}: {said}");
        assert_eq!(asked.0.lock().unwrap().len(), 1, "{mode:?}");
    }
}

/// A stance whose `guards.merge` reads `mode` and whose policy this machine has not accepted.
struct Unaccepted(Mode);

impl MergeStance for Unaccepted {
    fn mode(&self) -> Mode {
        self.0
    }

    fn forwarded(&self, _: &str, _: &str, _: &str) {}

    fn unaccepted(&self) -> bool {
        true
    }
}

/// #9023: where this machine has not accepted the policy, a pin carries nothing the person did
/// not accept, so a held merge is told nothing of one, by REST or GraphQL.
#[test]
fn a_held_merge_is_told_nothing_of_a_pin_where_the_policy_is_not_accepted() {
    purlis_core::unsteered!();
    for mode in [Mode::Enforce, Mode::Log] {
        let asked = Arc::new(Asked::default());
        let sink = asked.clone();
        let s = Scene::tuned(Pulls, move |proxy| {
            proxy
                .with_merge_stance(Arc::new(Unaccepted(mode)))
                .with_held(Box::new(Sink(sink)))
        });
        for out in [
            rest_merge(&s, "acme/app", "merge", Some(&HEAD[..12])),
            enqueue(&s, None),
            gh_pr_merge(&s, "PR_kwDO_7", "MERGE", None),
        ] {
            if let Outcome::Held(held) = &out {
                assert!(!held.said.contains(PIN_HINT), "{mode:?}: {}", held.said);
            } else {
                assert!(!forwarded(&out), "{mode:?}: {out:?}");
            }
        }
    }
}
