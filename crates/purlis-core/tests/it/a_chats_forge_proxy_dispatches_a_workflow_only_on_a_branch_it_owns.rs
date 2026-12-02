// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! #8381 (the person's ruling of 2026-12-01): the route carries GitHub's `workflow_dispatch`
//! (`POST repos/{o}/{r}/actions/workflows/{id|file}/dispatches`) from a chat **only when its
//! `ref` is a branch the chat owns**, decided as update-branch decides a head: a tip of the
//! chat's own on it in the record, or a branch the chat holds in a branch folder of its own
//! (#8452), each at the tip the forge reports now. Never the default branch, a protected one or
//! a fork's; a tag or a SHA is refused, and so is a body with no `ref`. Each refusal names why.
//! Optional `inputs` pass through unchanged. `repository_dispatch` stays administration, and
//! GitLab's pipeline trigger is refused as a separate question.
//!
//! Round 2 (the person's ruling of 2026-12-01 on #8381): only a workflow the project lists for
//! the repo, by file name, is dispatched; a numeric id and a name with an encoded `/` are
//! refused, and the `ref` is sent on as `refs/heads/<branch>` (review notes N1, N2).

use std::sync::{Arc, Mutex};

use purlis_core::forge::proxy::{ChatId, Class, DispatchRef, HeldHeads, Outcome, Refusal, Refused};

use crate::support::forge_proxy::{ObjectsWithHeads, Scene, is_refused};

const ID: u64 = 4242;

/// The tip a push by the test's chat leaves.
const AT: &str = "1111111111111111111111111111111111111111";
const ELSEWHERE: &str = "2222222222222222222222222222222222222222";

const DISPATCH: &str = "/repos/Acme/App/actions/workflows/stories.yml/dispatches";

/// chat-a's `Acme/App` (forge id [`ID`], default `main`, `release` protected). The chat pushed
/// `fix` and `moved` at [`AT`]; `moved` is at [`ELSEWHERE`] on the forge now. `theirs` is at
/// [`AT`] with no tip of the chat's on it (another chat's). `held` is the person's push, at
/// [`AT`], which the chat holds in a branch folder of its own. `main` and `release` are at [`AT`].
fn scene() -> Scene {
    let objects = ObjectsWithHeads::default()
        .branch_at("acme/app", "fix", AT)
        .branch_at("acme/app", "tags/v1", AT)
        .branch_at("acme/app", "moved", ELSEWHERE)
        .branch_at("acme/app", "theirs", AT)
        .branch_at("acme/app", "held", AT)
        .branch_at("acme/app", "main", AT)
        .branch_at("acme/app", "release", AT);
    let heads: HeldHeads =
        Arc::new(|_, repo_id, branch, oid| repo_id == ID && branch == "held" && oid == AT);
    Scene::with_dispatchable_workflows(
        objects,
        &[("fix", AT), ("moved", AT), ("tags/v1", AT)],
        &[("github.com", ID)],
        &["stories.yml"],
        move |proxy| proxy.with_held_heads(heads),
    )
}

/// The `ref` a forwarded dispatch sends the forge.
fn sent_ref(out: &Outcome) -> String {
    match out {
        Outcome::Forward(f) => {
            let sent: serde_json::Value =
                serde_json::from_slice(f.body.as_deref().expect("a body")).unwrap();
            sent["ref"].as_str().expect("a ref").to_owned()
        }
        other => panic!("{other:?}"),
    }
}

fn dispatch(s: &Scene, body: &serde_json::Value) -> Outcome {
    s.send(
        "POST",
        "api.github.com",
        DISPATCH,
        body.to_string().as_bytes(),
    )
}

fn on(s: &Scene, git_ref: &str) -> Outcome {
    dispatch(s, &serde_json::json!({ "ref": git_ref }))
}

fn refused_as(out: &Outcome, why: DispatchRef) -> bool {
    is_refused(out, Refusal::WorkflowDispatch(why))
}

#[test]
fn a_dispatch_on_a_branch_the_chat_pushed_is_forwarded_as_a_workflow_run() {
    purlis_core::unsteered!();
    let s = scene();
    for git_ref in ["fix", "refs/heads/fix"] {
        match on(&s, git_ref) {
            Outcome::Forward(f) => assert_eq!(f.class, Class::WorkflowDispatch, "{git_ref}"),
            other => panic!("{git_ref}: {other:?}"),
        }
    }
}

#[test]
fn a_listed_workflow_on_an_owned_branch_is_sent_with_its_full_ref() {
    purlis_core::unsteered!();
    let s = scene();
    for git_ref in ["fix", "refs/heads/fix"] {
        assert_eq!(sent_ref(&on(&s, git_ref)), "refs/heads/fix", "{git_ref}");
    }
    // A branch named like another ref is still that branch: never the tag `v1`.
    assert_eq!(sent_ref(&on(&s, "tags/v1")), "refs/heads/tags/v1");
}

#[test]
fn a_workflow_the_project_does_not_list_is_refused_as_not_listed() {
    purlis_core::unsteered!();
    let s = scene();
    for workflow in ["ci-health.yml", "Stories.yml", "stories.yaml"] {
        let out = s.send(
            "POST",
            "api.github.com",
            &format!("/repos/Acme/App/actions/workflows/{workflow}/dispatches"),
            br#"{"ref":"fix"}"#,
        );
        assert!(
            refused_as(&out, DispatchRef::NotListed),
            "{workflow}: {out:?}"
        );
    }
    let advice = DispatchRef::NotListed.advice();
    assert!(
        advice.contains("not on the project's list") && advice.contains("the person adds it"),
        "{advice}"
    );
}

/// Round 3 (#8381): the list is read at each dispatch, never frozen when the chat starts.
#[test]
fn a_workflow_the_project_drops_after_the_chat_started_is_refused_on_the_next_dispatch() {
    purlis_core::unsteered!();
    let listed = Arc::new(Mutex::new(vec!["stories.yml".to_owned()]));
    let source = Arc::clone(&listed);
    let s = Scene::with_dispatchable_workflows(
        ObjectsWithHeads::default().branch_at("acme/app", "fix", AT),
        &[("fix", AT)],
        &[("github.com", ID)],
        &[],
        move |proxy| {
            proxy.with_dispatchable_workflows(Arc::new(move |host, path| {
                if (host, path) == ("github.com", "acme/app") {
                    source.lock().unwrap().clone()
                } else {
                    Vec::new()
                }
            }))
        },
    );
    let first = on(&s, "fix");
    assert!(matches!(first, Outcome::Forward(_)), "{first:?}");
    listed.lock().unwrap().clear();
    let next = on(&s, "fix");
    assert!(refused_as(&next, DispatchRef::NotListed), "{next:?}");
}

#[test]
fn a_project_that_lists_no_workflow_dispatches_none() {
    purlis_core::unsteered!();
    let s = Scene::with_dispatchable_workflows(
        ObjectsWithHeads::default().branch_at("acme/app", "fix", AT),
        &[("fix", AT)],
        &[("github.com", ID)],
        &[],
        |proxy| proxy,
    );
    let out = s.send("POST", "api.github.com", DISPATCH, br#"{"ref":"fix"}"#);
    assert!(refused_as(&out, DispatchRef::NotListed), "{out:?}");
}

#[test]
fn a_workflow_named_by_its_numeric_id_is_refused() {
    purlis_core::unsteered!();
    let out = scene().send(
        "POST",
        "api.github.com",
        "/repos/Acme/App/actions/workflows/161335/dispatches",
        br#"{"ref":"fix"}"#,
    );
    assert!(refused_as(&out, DispatchRef::ById), "{out:?}");
}

#[test]
fn a_workflow_name_with_an_encoded_slash_or_dots_is_refused() {
    purlis_core::unsteered!();
    let s = scene();
    for workflow in [
        "x%2Fstories.yml",
        "x%2fstories.yml",
        "x%252Fstories.yml",
        "%2E%2E",
        "stories..yml",
    ] {
        let out = s.send(
            "POST",
            "api.github.com",
            &format!("/repos/Acme/App/actions/workflows/{workflow}/dispatches"),
            br#"{"ref":"fix"}"#,
        );
        assert!(
            is_refused(&out, Refusal::MalformedRequest),
            "{workflow}: {out:?}"
        );
    }
}

#[test]
fn a_dispatch_on_a_branch_the_chat_holds_in_its_own_folder_is_forwarded() {
    purlis_core::unsteered!();
    let out = on(&scene(), "held");
    assert!(matches!(out, Outcome::Forward(_)), "{out:?}");
}

#[test]
fn a_dispatchs_inputs_pass_through_unchanged() {
    purlis_core::unsteered!();
    let body = serde_json::json!({
        "ref": "fix",
        "inputs": { "shards": "all", "note": "rerun the stories" },
    });
    match dispatch(&scene(), &body) {
        Outcome::Forward(f) => {
            let sent: serde_json::Value =
                serde_json::from_slice(f.body.as_deref().expect("a body")).unwrap();
            assert_eq!(sent["inputs"], body["inputs"]);
            assert_eq!(sent["ref"], "refs/heads/fix");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_dispatch_on_the_default_branch_is_refused_as_the_default_branch() {
    purlis_core::unsteered!();
    let s = scene();
    for git_ref in ["main", "refs/heads/main", "MAIN"] {
        let out = on(&s, git_ref);
        assert!(
            refused_as(&out, DispatchRef::DefaultBranch),
            "{git_ref}: {out:?}"
        );
    }
}

#[test]
fn a_dispatch_on_a_protected_branch_is_refused_as_protected() {
    purlis_core::unsteered!();
    let s = scene();
    for git_ref in ["release", "release/1.2", "integration/m81"] {
        let out = on(&s, git_ref);
        assert!(
            refused_as(&out, DispatchRef::Protected),
            "{git_ref}: {out:?}"
        );
    }
}

#[test]
fn a_dispatch_on_another_chats_branch_or_one_that_moved_is_refused_as_not_owned() {
    purlis_core::unsteered!();
    let s = scene();
    // Another chat's; one that moved since this chat pushed; one the forge does not know.
    for git_ref in ["theirs", "moved", "nowhere"] {
        let out = on(&s, git_ref);
        assert!(
            refused_as(&out, DispatchRef::NotOwned),
            "{git_ref}: {out:?}"
        );
    }
}

#[test]
fn a_dispatch_on_a_forks_branch_is_refused_as_a_fork() {
    purlis_core::unsteered!();
    let s = scene();
    for git_ref in ["someone:fix", "someone/app:fix"] {
        let out = on(&s, git_ref);
        assert!(refused_as(&out, DispatchRef::Fork), "{git_ref}: {out:?}");
    }
}

#[test]
fn a_dispatch_on_a_tag_or_a_sha_is_refused_as_not_a_branch() {
    purlis_core::unsteered!();
    let s = scene();
    for git_ref in [
        "refs/tags/v1.2.0",
        "refs/pull/7/head",
        AT,
        "1a2b3c4",
        "refs/heads/",
    ] {
        let out = on(&s, git_ref);
        assert!(
            refused_as(&out, DispatchRef::NotABranch),
            "{git_ref}: {out:?}"
        );
    }
}

#[test]
fn a_dispatch_with_no_ref_is_refused_as_missing_its_ref() {
    purlis_core::unsteered!();
    let s = scene();
    for body in [
        serde_json::json!({}),
        serde_json::json!({ "inputs": { "a": "b" } }),
        serde_json::json!({ "ref": "" }),
        serde_json::json!({ "ref": 7 }),
    ] {
        let out = dispatch(&s, &body);
        assert!(refused_as(&out, DispatchRef::Missing), "{body}: {out:?}");
    }
    let out = s.send("POST", "api.github.com", DISPATCH, b"");
    assert!(refused_as(&out, DispatchRef::Missing), "no body: {out:?}");
}

#[test]
fn a_dispatch_body_naming_anything_but_ref_and_inputs_is_refused() {
    purlis_core::unsteered!();
    let out = dispatch(
        &scene(),
        &serde_json::json!({ "ref": "fix", "return_run_details": true, "x": 1 }),
    );
    assert!(is_refused(&out, Refusal::MalformedRequest), "{out:?}");
}

#[test]
fn a_dispatch_on_a_repo_that_is_not_the_chats_is_refused_as_another_repo() {
    purlis_core::unsteered!();
    let out = scene().send(
        "POST",
        "api.github.com",
        "/repos/acme/other/actions/workflows/stories.yml/dispatches",
        br#"{"ref":"fix"}"#,
    );
    assert!(is_refused(&out, Refusal::OtherRepo), "{out:?}");
}

#[test]
fn every_refusal_of_a_dispatch_says_why_and_gitlabs_trigger_is_a_separate_question() {
    purlis_core::unsteered!();
    for why in [
        DispatchRef::Missing,
        DispatchRef::NotABranch,
        DispatchRef::DefaultBranch,
        DispatchRef::Protected,
        DispatchRef::Fork,
        DispatchRef::NotOwned,
        DispatchRef::GitLab,
        DispatchRef::ById,
        DispatchRef::NotListed,
    ] {
        assert!(
            Refusal::WorkflowDispatch(why).advice().is_some(),
            "{why:?} says nothing"
        );
    }
    let gitlab = DispatchRef::GitLab.advice();
    assert!(
        gitlab.contains("GitLab") && gitlab.contains("separate question"),
        "{gitlab}"
    );

    let s = scene();
    for target in [
        "/api/v4/projects/42/pipeline",
        "/api/v4/projects/42/trigger/pipeline",
        "/api/v4/projects/42/ref/main/trigger/pipeline",
    ] {
        let out = s.send("POST", "gitlab.com", target, br#"{"ref":"work"}"#);
        assert!(refused_as(&out, DispatchRef::GitLab), "{target}: {out:?}");
    }
}

#[test]
fn repository_dispatch_stays_administration() {
    purlis_core::unsteered!();
    let out = scene().send(
        "POST",
        "api.github.com",
        "/repos/Acme/App/dispatches",
        br#"{"event_type":"go"}"#,
    );
    assert!(is_refused(&out, Refusal::Admin), "{out:?}");
}

/// A GitLab trigger was refused as a request purlis doesn't carry, and counted so under "Would
/// have blocked". Saying why it is refused does not take it out of that count.
#[test]
fn a_refused_gitlab_trigger_is_still_counted_as_a_request_purlis_does_not_carry() {
    purlis_core::unsteered!();
    let counted: Arc<Mutex<Vec<Refused>>> = Arc::default();
    let kept = counted.clone();
    let s = Scene::with_github_ids(ObjectsWithHeads::default(), &[], false, &[], move |proxy| {
        proxy.with_refusals(Box::new(move |_: &ChatId, refused: &Refused| {
            kept.lock().unwrap().push(refused.clone());
        }))
    });
    let out = s.send(
        "POST",
        "gitlab.com",
        "/api/v4/projects/42/trigger/pipeline",
        br#"{"ref":"work"}"#,
    );
    assert!(refused_as(&out, DispatchRef::GitLab), "{out:?}");
    let rules: Vec<&str> = counted.lock().unwrap().iter().map(|r| r.rule).collect();
    assert_eq!(rules, ["forge.no-action"]);
}
