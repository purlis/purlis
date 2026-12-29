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
use purlis_core::forge::mergestance::PolicyMergeStance;
use purlis_core::forge::proxy::{
    ChatId, HeldSink, Kind, MergeHeldBy, Node, ObjectRepo, Outcome, PullHead, PullRef, Refusal,
    Unanswered,
};
use purlis_core::heldact::Requested;

use crate::support::forge_proxy::{Scene, graphql, own_and_vouched};

const HEAD: &str = "6dcb09b5b57875f334f61aebed695e2e4193db5e";

/// Which repo, and which pull request number, a node id is, and the head the forge has for it.
struct Pulls(String);

impl ObjectRepo for Pulls {
    fn repo_of(&self, _: Kind, _: &str, _: u16, id: &str) -> Option<Node> {
        match id {
            "PR_kwDO_7" => Some(Node::new("acme/app", "PullRequest")),
            "PR_other" => Some(Node::new("acme/other", "PullRequest")),
            _ => None,
        }
    }

    fn pull_of(
        &self,
        kind: Kind,
        host: &str,
        port: u16,
        id: &str,
    ) -> Result<Option<(String, u64)>, Unanswered> {
        Ok(self
            .repo_of(kind, host, port, id)
            .map(|node| (node.repo, 7)))
    }

    /// Pull request 7 of `acme/app` is from a branch the chat pushed itself, at that head, so a
    /// merge pinned to it is the chat's to make (#10651).
    fn pull_head(&self, _: Kind, _: &str, _: u16, pull: PullRef<'_>) -> Option<PullHead> {
        let ours = match pull {
            PullRef::Node(id) => id == "PR_kwDO_7",
            PullRef::Number { repo, number } => repo == "acme/app" && number == 7,
        };
        ours.then(|| PullHead {
            repo: "acme/app".to_owned(),
            branch: "topic".to_owned(),
            oid: self.0.clone(),
            deletes_on_merge: Some(false),
            number: Some(7),
            base_ref: Some("main".to_owned()),
        })
    }
}

#[derive(Default)]
struct Asked(Mutex<Vec<Requested>>, Mutex<Vec<Option<String>>>);

struct Sink(Arc<Asked>);

impl HeldSink for Sink {
    fn ask(&self, _: &ChatId, requested: &Requested) -> String {
        self.0.0.lock().unwrap().push(requested.clone());
        "purlis holds merges. It has asked the person.".to_owned()
    }

    fn ask_held_by(
        &self,
        chat: &ChatId,
        requested: &Requested,
        why: Option<&MergeHeldBy>,
    ) -> String {
        self.0.1.lock().unwrap().push(why.map(MergeHeldBy::said));
        self.ask(chat, requested)
    }
}

type Lines = Arc<Mutex<Vec<(String, String)>>>;

/// A scene whose `guards.merge` is `mode`, with a person to ask where `asks`, the lines `log`
/// recorded, and what the person was asked.
fn scene(mode: Mode, asks: bool) -> (Scene, Lines, Arc<Asked>) {
    scene_at(HEAD, mode, asks)
}

/// [`scene`], with pull request 7 at `head`.
fn scene_at(head: &str, mode: Mode, asks: bool) -> (Scene, Lines, Arc<Asked>) {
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
    let pulls = Pulls(head.to_owned());
    let stands = own_and_vouched(head);
    let ids = [("github.com", 4242)];
    let s = Scene::with_github_ids(pulls, &[("topic", head)], false, &ids, move |proxy| {
        let proxy = proxy
            .with_standing(Arc::new(stands))
            .with_merge_stance(Arc::new(stance));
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
fn under_off_both_are_carried_and_each_has_its_line() {
    purlis_core::unsteered!();
    let (s, lines, _) = scene(Mode::Off, true);
    assert!(forwarded(&rest_merge(&s, "acme/app", "merge", Some(HEAD))));
    assert!(forwarded(&gh_pr_merge(
        &s,
        "PR_kwDO_7",
        "MERGE",
        Some(HEAD)
    )));
    assert_eq!(lines.lock().unwrap().len(), 2);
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

/// **A GraphQL merge or enqueue that does not pin its head is told how to, in every mode, and
/// nobody is asked** (#9070): the hold asks the person only for the head the chat named, as a
/// held REST merge must name its `sha`. Under `log` and `off` the unpinned document falls back to
/// the hold, so the chat hears the same advice there (#9023).
#[test]
fn a_graphql_merge_or_enqueue_that_does_not_pin_its_head_is_told_how_in_every_mode() {
    purlis_core::unsteered!();
    for mode in [Mode::Off, Mode::Log, Mode::Enforce] {
        let (s, lines, asked) = scene(mode, true);
        for (what, out) in [
            ("merge", gh_pr_merge(&s, "PR_kwDO_7", "MERGE", None)),
            (
                "merge HEAD",
                gh_pr_merge(&s, "PR_kwDO_7", "SQUASH", Some("HEAD")),
            ),
            (
                "merge prefix",
                gh_pr_merge(&s, "PR_kwDO_7", "MERGE", Some(&HEAD[..12])),
            ),
            ("enqueue", enqueue(&s, None)),
            ("enqueue empty", enqueue(&s, Some(""))),
        ] {
            let Outcome::Held(held) = &out else {
                panic!("{mode:?}, {what}: not told why: {out:?}");
            };
            assert_eq!(held.refusal, Refusal::Merge, "{mode:?}, {what}");
            assert!(
                held.said.contains("expectedHeadOid") && held.said.contains("Nobody was asked"),
                "{mode:?}, {what}: {}",
                held.said
            );
        }
        assert!(
            asked.0.lock().unwrap().is_empty(),
            "{mode:?}: nobody was asked"
        );
        assert!(lines.lock().unwrap().is_empty(), "{mode:?}");
    }
}

/// **A pinned GraphQL merge or enqueue held under `enforce` hands its pin to the ask** (#9070),
/// which the app raises only while the request is at that head.
#[test]
fn under_enforce_a_pinned_merge_or_enqueue_raises_its_ask_at_the_head_it_pinned() {
    purlis_core::unsteered!();
    let (s, _, asked) = scene(Mode::Enforce, true);
    assert!(asked_for(&gh_pr_merge(
        &s,
        "PR_kwDO_7",
        "MERGE",
        Some(HEAD)
    )));
    assert!(asked_for(&enqueue(&s, Some(HEAD))));
    let pins: Vec<_> = asked
        .0
        .lock()
        .unwrap()
        .iter()
        .map(|requested| match requested {
            Requested::Merge(request) => request.pin.as_ref().map(|pin| pin.as_str().to_owned()),
            other => panic!("not a merge: {other:?}"),
        })
        .collect();
    assert_eq!(pins, [Some(HEAD.to_owned()), Some(HEAD.to_owned())]);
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
    let (s, _, _) = scene_at(&sha256, Mode::Log, true);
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

/// **The person's row is handed the sentence the chat's refusal ends with** (#10656), by REST and
/// GraphQL alike, and none where `guards.merge` itself holds the merge.
#[test]
fn a_merge_a_rule_held_hands_its_ask_the_reason_its_chat_was_told() {
    purlis_core::unsteered!();
    let moved = "1111111111111111111111111111111111111111";
    let (s, _, asked) = scene_at(moved, Mode::Log, true);
    for out in [
        rest_merge(&s, "acme/app", "merge", Some(HEAD)),
        gh_pr_merge(&s, "PR_kwDO_7", "MERGE", Some(HEAD)),
    ] {
        let Outcome::Held(held) = &out else {
            panic!("not held: {out:?}");
        };
        let why = asked.1.lock().unwrap().pop().flatten().expect("a reason");
        assert!(
            why.starts_with("Held whatever `guards.merge` says: "),
            "{why}"
        );
        assert!(held.said.ends_with(&why), "{}", held.said);
    }

    let (s, _, asked) = scene(Mode::Enforce, true);
    rest_merge(&s, "acme/app", "merge", Some(HEAD));
    gh_pr_merge(&s, "PR_kwDO_7", "MERGE", Some(HEAD));
    assert_eq!(*asked.1.lock().unwrap(), [None, None]);
}
