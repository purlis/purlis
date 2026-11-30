// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! #8356: a pull request whose head the person pushed for a chat, from their own terminal, has
//! no tip of the chat's on it in the app's record, so update-branch was refused although the
//! branch is checked out in the chat's own folder. The route now asks the app whether the chat
//! holds that head in a branch folder of its own at the forge's very tip ([`HeldHeads`]), and
//! forwards only where it does. A protected head, a fork's, and one the app says the chat does
//! not hold stay refused, and the app is asked with the head the forge reports, never one the
//! chat names.

use std::sync::{Arc, Mutex};

use purlis_core::forge::proxy::{HeldHeads, Outcome, Refusal};

use crate::support::forge_proxy::{ObjectsWithHeads, Scene, graphql, is_refused};

const ID: u64 = 4242;

const UPDATE_BRANCH: &str = "mutation PullRequestUpdateBranch($input: UpdatePullRequestBranchInput!) { \
    updatePullRequestBranch(input: $input) { pullRequest { id } } }";

/// What the app was asked: `(host, repo id, branch, oid)`.
type Asked = Arc<Mutex<Vec<(String, u64, String, String)>>>;

/// chat-a's `Acme/App` (forge id [`ID`], default `main`, `release` protected), where the chat
/// made no branch. Pull requests: 13 from `develop` and 15 from `theirs`, both at `1` * 40; 8
/// from `main`; 9 from a fork's `develop`; 10 from `release`. The app says the chat holds
/// exactly the heads in `held`.
fn scene(held: &'static [(&'static str, &'static str)]) -> (Scene, Asked) {
    let objects = ObjectsWithHeads::default()
        .pull("acme/app", "PR_develop", 13, "acme/app", "develop")
        .pull("acme/app", "PR_theirs", 15, "acme/app", "theirs")
        .pull("acme/app", "PR_main", 8, "acme/app", "main")
        .pull("acme/app", "PR_fork", 9, "someone/app", "develop")
        .pull("acme/app", "PR_release", 10, "acme/app", "release");
    let asked: Asked = Arc::default();
    let noted = asked.clone();
    let heads: HeldHeads = Arc::new(move |host, repo_id, branch, oid| {
        noted
            .lock()
            .unwrap()
            .push((host.to_owned(), repo_id, branch.to_owned(), oid.to_owned()));
        repo_id == ID && held.iter().any(|(b, o)| *b == branch && *o == oid)
    });
    let s = Scene::with_github_ids(objects, &[], false, &[("github.com", ID)], move |proxy| {
        proxy.with_held_heads(heads)
    });
    (s, asked)
}

const AT: &str = "1111111111111111111111111111111111111111";

fn rest_update(s: &Scene, number: u64) -> Outcome {
    s.send(
        "PUT",
        "api.github.com",
        &format!("/repos/Acme/App/pulls/{number}/update-branch"),
        b"",
    )
}

fn gql_update(s: &Scene, id: &str) -> Outcome {
    s.send(
        "POST",
        "api.github.com",
        "/graphql",
        &graphql(
            UPDATE_BRANCH,
            serde_json::json!({"input": {"pullRequestId": id, "expectedHeadOid": "a".repeat(40)}}),
        ),
    )
}

#[test]
fn an_update_branch_of_a_head_the_chat_holds_in_its_own_folder_is_forwarded() {
    purlis_core::unsteered!();
    let (s, asked) = scene(&[("develop", AT)]);

    let rest = rest_update(&s, 13);
    let gql = gql_update(&s, "PR_develop");

    assert!(matches!(rest, Outcome::Forward(_)), "{rest:?}");
    assert!(matches!(gql, Outcome::Forward(_)), "{gql:?}");
    // Asked with the head the forge reports, on the repo's forge id.
    assert!(
        asked.lock().unwrap().contains(&(
            "github.com".to_owned(),
            ID,
            "develop".to_owned(),
            AT.to_owned()
        )),
        "{:?}",
        asked.lock().unwrap()
    );
}

#[test]
fn an_update_branch_of_a_head_the_chat_does_not_hold_is_still_refused() {
    purlis_core::unsteered!();
    // The chat holds `develop`, but at another commit than the forge's: not the head it has.
    let (s, _) = scene(&[("develop", "2222222222222222222222222222222222222222")]);
    for number in [13, 15] {
        let out = rest_update(&s, number);
        assert!(
            is_refused(&out, Refusal::ProtectedPullHead),
            "#{number}: {out:?}"
        );
    }
    let out = gql_update(&s, "PR_theirs");
    assert!(is_refused(&out, Refusal::ProtectedPullHead), "{out:?}");
}

#[test]
fn a_protected_or_forked_head_is_refused_even_where_the_app_says_the_chat_holds_it() {
    purlis_core::unsteered!();
    let (s, asked) = scene(&[("main", AT), ("develop", AT), ("release", AT)]);
    for number in [8, 9, 10] {
        let out = rest_update(&s, number);
        assert!(
            is_refused(&out, Refusal::ProtectedPullHead),
            "#{number}: {out:?}"
        );
    }
    // Never asked of a head that is not the chat's repo's, or is protected.
    assert!(
        asked.lock().unwrap().is_empty(),
        "{:?}",
        asked.lock().unwrap()
    );
}

/// #8356: a head the chat holds only by its folder takes the merge form alone. A rebase would
/// rewrite the commits the person pushed, so `updateMethod: REBASE`, or a REST body naming a
/// rebase, is refused, and the refusal names the merge form; `MERGE` or no method goes through.
#[test]
fn a_held_head_takes_only_the_merge_form() {
    purlis_core::unsteered!();
    let (s, _) = scene(&[("develop", AT)]);
    let with = |method: Option<&str>| {
        let mut input = serde_json::json!({"pullRequestId": "PR_develop"});
        if let Some(method) = method {
            input["updateMethod"] = method.into();
        }
        s.send(
            "POST",
            "api.github.com",
            "/graphql",
            &graphql(UPDATE_BRANCH, serde_json::json!({"input": input})),
        )
    };

    let rebase = with(Some("REBASE"));
    assert!(
        is_refused(&rebase, Refusal::ProtectedPullHead),
        "{rebase:?}"
    );
    let advice = Refusal::ProtectedPullHead.advice().unwrap_or_default();
    assert!(advice.contains("only the merge form"), "{advice}");
    for method in [None, Some("MERGE")] {
        let out = with(method);
        assert!(matches!(out, Outcome::Forward(_)), "{method:?}: {out:?}");
    }
    let rest_rebase = s.send(
        "PUT",
        "api.github.com",
        "/repos/Acme/App/pulls/13/update-branch",
        br#"{"update_method":"rebase"}"#,
    );
    assert!(
        is_refused(&rest_rebase, Refusal::ProtectedPullHead),
        "{rest_rebase:?}"
    );
}

/// The merge-form rule is the held arm's alone (#8356): a head the chat pushed itself, by the
/// record, is rebased as before.
#[test]
fn a_head_the_chat_pushed_itself_may_still_be_rebased() {
    purlis_core::unsteered!();
    let objects = ObjectsWithHeads::default().pull("acme/app", "PR_fix", 7, "acme/app", "fix");
    let s = Scene::with_github_ids(objects, &[("fix", AT)], false, &[("github.com", ID)], |p| p);
    let out = s.send(
        "POST",
        "api.github.com",
        "/graphql",
        &graphql(
            UPDATE_BRANCH,
            serde_json::json!({"input": {"pullRequestId": "PR_fix", "updateMethod": "REBASE"}}),
        ),
    );
    assert!(matches!(out, Outcome::Forward(_)), "{out:?}");
}
