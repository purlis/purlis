// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat cannot retarget a request a merge ask waits on** (#9444, part of #7133). The
//! person's press merges at the base the ask was raised at, but neither forge's merge call can
//! be held to a base, so a retarget that lands between the press's read and the merge would
//! merge into a base nobody approved. The route asks the app whether a merge ask waits on the
//! request ([`WaitingMerges`]) before it carries an edit that moves its base, on both forges, by
//! REST and GraphQL, and refuses it where one does, or where it cannot name the request. An
//! edit with no ask waiting, or that moves no base, is carried as before.

use std::sync::{Arc, Mutex};

use purlis_core::forge::proxy::{
    Kind, MergeWaits, Node, ObjectRepo, Outcome, PullHead, PullRef, Refusal, Unanswered,
    WaitingMerges,
};
use serde_json::json;

use crate::support::forge_proxy::{ObjectsWithHeads, Scene, graphql, is_refused, kept_pulls};

/// What the route asked the app: `(host, port, repo path, number)`.
type Asked = Arc<Mutex<Vec<(String, u16, String, u64)>>>;

/// The forge of the merge tests ([`kept_pulls`]), which also places a pull request's node id
/// by its repo and number, as a held merge's lookup does: `PR_kwDO_1` is `acme/app`'s 7. It
/// ties `PR_unnumbered` to `acme/app` too, but names no number for it.
struct Placed(ObjectsWithHeads);

impl ObjectRepo for Placed {
    fn repo_of(&self, kind: Kind, host: &str, port: u16, id: &str) -> Option<Node> {
        self.0.repo_of(kind, host, port, id)
    }

    fn pull_of(
        &self,
        _: Kind,
        _: &str,
        _: u16,
        node_id: &str,
    ) -> Result<Option<(String, u64)>, Unanswered> {
        Ok((node_id == "PR_kwDO_1").then(|| ("acme/app".to_owned(), 7)))
    }

    fn pull_head(&self, kind: Kind, host: &str, port: u16, pull: PullRef<'_>) -> Option<PullHead> {
        self.0.pull_head(kind, host, port, pull)
    }
}

/// chat-a's repos, where the app says a merge ask waits exactly on the requests in `waiting`,
/// `(repo path, number)`.
fn scene(waiting: &'static [(&'static str, u64)]) -> (Scene, Asked) {
    scene_where(waiting, MergeWaits::Asked)
}

/// [`scene`], where what waits on each of them is `what`.
fn scene_where(waiting: &'static [(&'static str, u64)], what: MergeWaits) -> (Scene, Asked) {
    let asked: Asked = Arc::default();
    let noted = asked.clone();
    let waits: WaitingMerges = Arc::new(move |host, port, repo, number| {
        noted
            .lock()
            .unwrap()
            .push((host.to_owned(), port, repo.to_owned(), number));
        waiting
            .iter()
            .any(|(r, n)| r.eq_ignore_ascii_case(repo) && *n == number)
            .then_some(what)
    });
    let objects = kept_pulls().pull("acme/app", "PR_unnumbered", 8, "acme/app", "other");
    let s = Scene::tuned(Placed(objects), move |proxy| {
        proxy.with_waiting_merges(waits)
    });
    (s, asked)
}

const UPDATE_PULL: &str = "mutation PullRequestUpdate($input:UpdatePullRequestInput!){updatePullRequest(input: $input){pullRequest{id}}}";
const UPDATE_MR: &str =
    "mutation($input: MergeRequestUpdateInput!){ mergeRequestUpdate(input: $input){ errors } }";

fn github_rest(s: &Scene, number: u64, body: serde_json::Value) -> Outcome {
    s.send(
        "PATCH",
        "api.github.com",
        &format!("/repos/Acme/App/pulls/{number}"),
        body.to_string().as_bytes(),
    )
}

fn github_graphql(s: &Scene, input: serde_json::Value) -> Outcome {
    s.send(
        "POST",
        "api.github.com",
        "/graphql",
        &graphql(UPDATE_PULL, json!({ "input": input })),
    )
}

fn gitlab_rest(s: &Scene, target: &str, body: serde_json::Value) -> Outcome {
    s.send(
        "PUT",
        "gitlab.com",
        &format!("/api/v4/projects/group%2Fproj/merge_requests/3{target}"),
        body.to_string().as_bytes(),
    )
}

fn gitlab_graphql(s: &Scene, input: serde_json::Value) -> Outcome {
    s.send(
        "POST",
        "gitlab.com",
        "/api/graphql",
        &graphql(UPDATE_MR, json!({ "input": input })),
    )
}

/// The issue's red test: with a merge ask waiting on `acme/app`'s 7 and `group/proj`'s 3, each
/// way of moving their base is refused, and the refusal says why and what to do.
#[test]
fn a_retarget_of_a_request_a_merge_ask_waits_on_is_refused_on_both_forges() {
    purlis_core::unsteered!();
    let (s, asked) = scene(&[("acme/app", 7), ("group/proj", 3)]);
    let refused = [
        (
            "GitHub REST",
            github_rest(&s, 7, json!({"base": "nightly"})),
        ),
        (
            "GitHub GraphQL",
            github_graphql(
                &s,
                json!({"pullRequestId": "PR_kwDO_1", "baseRefName": "nightly"}),
            ),
        ),
        (
            "GitLab REST",
            gitlab_rest(&s, "", json!({"target_branch": "nightly"})),
        ),
        (
            "GitLab GraphQL",
            gitlab_graphql(
                &s,
                json!({"projectPath": "group/proj", "iid": "3", "targetBranch": "nightly"}),
            ),
        ),
    ];
    for (way, out) in refused {
        assert!(
            is_refused(&out, Refusal::RetargetWhileAsked),
            "{way}: {out:?}"
        );
    }
    // GitLab reads a write's parameters from its query too: never carried.
    let out = gitlab_rest(&s, "?target_branch=nightly", json!({"title": "t"}));
    assert!(!matches!(out, Outcome::Forward(_)), "{out:?}");
    // Asked by the repo's own host and path, with the request's number.
    let asked = asked.lock().unwrap().clone();
    assert!(
        asked.contains(&("github.com".to_owned(), 443, "acme/app".to_owned(), 7)),
        "{asked:?}"
    );
    assert!(
        asked.contains(&("gitlab.com".to_owned(), 443, "group/proj".to_owned(), 3)),
        "{asked:?}"
    );
    let said = Refusal::RetargetWhileAsked.advice().unwrap();
    assert!(said.contains("merge ask waits"), "{said}");
    assert!(said.contains("Don't merge"), "{said}");
}

/// #9491: a request in a merge queue has no ask to withdraw, so a chat is told to wait for it to
/// land or leave; and where the forge no longer says whether it is there, that the person can
/// let it go. Neither names Don't merge, which no row offers.
#[test]
fn a_retarget_of_a_queued_request_is_refused_in_words_for_the_queue() {
    purlis_core::unsteered!();
    for (what, refusal, says) in [
        (
            MergeWaits::Queued,
            Refusal::RetargetWhileQueued,
            &["merge queue", "wait for it to land or leave"][..],
        ),
        (
            MergeWaits::QueueUnread,
            Refusal::RetargetWhileQueueUnread,
            &["merge queue", "cannot read", "Stop waiting"][..],
        ),
        (
            MergeWaits::QueueBeingRead,
            Refusal::RetargetWhileQueueBeingRead,
            &["still checking", "queued", "try again shortly"][..],
        ),
        (
            MergeWaits::ListUnread,
            Refusal::RetargetWhileListUnread,
            &["can't read its list", "may be in it", "Only the person"][..],
        ),
    ] {
        let (s, _) = scene_where(&[("acme/app", 7), ("group/proj", 3)], what);
        for out in [
            github_rest(&s, 7, json!({"base": "nightly"})),
            github_graphql(
                &s,
                json!({"pullRequestId": "PR_kwDO_1", "baseRefName": "nightly"}),
            ),
            gitlab_rest(&s, "", json!({"target_branch": "nightly"})),
        ] {
            assert!(is_refused(&out, refusal), "{what:?}: {out:?}");
        }
        let said = refusal.advice().unwrap();
        for words in says {
            assert!(said.contains(words), "{said}");
        }
        assert!(!said.contains("Don't merge"), "{said}");
    }
}

/// With no merge ask waiting, the same edits are carried as before, and an edit that moves no
/// base is carried without asking at all.
#[test]
fn a_retarget_with_no_ask_waiting_or_an_edit_that_moves_no_base_is_carried() {
    purlis_core::unsteered!();
    let (s, asked) = scene(&[]);
    for (way, out) in [
        (
            "GitHub REST",
            github_rest(&s, 7, json!({"base": "nightly"})),
        ),
        (
            "GitHub GraphQL",
            github_graphql(
                &s,
                json!({"pullRequestId": "PR_kwDO_1", "baseRefName": "nightly"}),
            ),
        ),
        (
            "GitLab REST",
            gitlab_rest(&s, "", json!({"target_branch": "nightly"})),
        ),
        (
            "GitLab GraphQL",
            gitlab_graphql(
                &s,
                json!({"projectPath": "group/proj", "iid": "3", "targetBranch": "nightly"}),
            ),
        ),
    ] {
        assert!(matches!(out, Outcome::Forward(_)), "{way}: {out:?}");
    }
    assert_eq!(asked.lock().unwrap().len(), 4, "each retarget asked once");

    let (s, asked) = scene(&[("acme/app", 7), ("group/proj", 3)]);
    for (way, out) in [
        ("GitHub REST", github_rest(&s, 7, json!({"title": "t"}))),
        (
            "GitHub REST, a null base",
            github_rest(&s, 7, json!({"title": "t", "base": null})),
        ),
        (
            "GitHub GraphQL",
            github_graphql(&s, json!({"pullRequestId": "PR_kwDO_1", "title": "t"})),
        ),
        ("GitLab REST", gitlab_rest(&s, "", json!({"title": "t"}))),
        (
            "GitLab GraphQL",
            gitlab_graphql(
                &s,
                json!({"projectPath": "group/proj", "iid": "3", "title": "t"}),
            ),
        ),
    ] {
        assert!(matches!(out, Outcome::Forward(_)), "{way}: {out:?}");
    }
    assert!(asked.lock().unwrap().is_empty(), "nothing moved a base");
}

/// A retarget whose request purlis cannot name (a pull request of the repo whose number the
/// forge does not give) is refused, with no ask waiting anywhere: whether one waits on it
/// cannot be read, so it fails closed.
#[test]
fn a_retarget_whose_request_cannot_be_named_is_refused() {
    purlis_core::unsteered!();
    let (s, asked) = scene(&[]);
    let out = github_graphql(
        &s,
        json!({"pullRequestId": "PR_unnumbered", "baseRefName": "nightly"}),
    );
    assert!(is_refused(&out, Refusal::RetargetWhileAsked), "{out:?}");
    assert!(asked.lock().unwrap().is_empty(), "nothing named to ask of");
}
