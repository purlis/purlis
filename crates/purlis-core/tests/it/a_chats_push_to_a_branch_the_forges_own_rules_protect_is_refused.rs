// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! #9296: purlis's own list of protected branches (the default branch, the built-in names and the
//! project's `[risk] protected_branches`) does not hold the rules the person set on the forge. A
//! chat acts with the person's sign-in (ADR 0128), whose bypass would let a push past them, so
//! the route asks the forge ([`ForgeRules`]) before a push makes or moves a branch, and before a
//! write to a pull request's head. A branch a forge rule covers is refused, and so is one whose
//! rules could not be read: the route fails closed.

use std::sync::{Arc, Mutex};

use purlis_core::forge::proxy::{ForgeRules, HeldHeads, Kind, Outcome, Refusal};

use crate::support::forge_proxy::{Objects, ObjectsWithHeads, Scene, is_refused, push_body};

/// What the forge was asked: `(host, repo path, branch)`.
type Asked = Arc<Mutex<Vec<(String, String, String)>>>;

/// chat-a's repos, where the forge's own rules protect each branch of `protected` (exactly, on
/// any repo), and cannot be read for `unread`; the chat owns `mine` on `Acme/App` and `work` on
/// `group/proj`, each at `1` * 40.
fn scene(protected: &'static [&'static str], unread: &'static [&'static str]) -> (Scene, Asked) {
    let asked: Asked = Arc::default();
    let noted = asked.clone();
    let rules: ForgeRules = Arc::new(move |host, path, branch| {
        noted
            .lock()
            .unwrap()
            .push((host.to_owned(), path.to_owned(), branch.to_owned()));
        if unread.contains(&branch) {
            return Err("the forge answered 503".to_owned());
        }
        Ok(protected.contains(&branch))
    });
    let s = Scene::tuned_owning(Objects::default(), &[("mine", &"1".repeat(40))], |proxy| {
        proxy.with_forge_rules(rules)
    });
    (s, asked)
}

fn push(s: &Scene, host: &str, repo: &str, cmds: &[(&str, &str)]) -> Outcome {
    s.send(
        "POST",
        host,
        &format!("/{repo}.git/git-receive-pack"),
        &push_body(cmds),
    )
}

#[test]
fn a_new_branch_only_a_forge_rule_covers_is_refused_on_github_and_on_gitlab() {
    purlis_core::unsteered!();
    let (s, asked) = scene(&["hotfix/1"], &[]);
    for (host, repo) in [("github.com", "acme/app"), ("gitlab.com", "group/proj")] {
        let out = push(&s, host, repo, &[("create", "refs/heads/hotfix/1")]);
        assert!(is_refused(&out, Refusal::ForgeProtected), "{host}: {out:?}");
    }
    // Asked of each repo as the chat's record names it, with the branch as the push named it.
    assert_eq!(
        *asked.lock().unwrap(),
        [
            ("github.com".into(), "acme/app".into(), "hotfix/1".into()),
            ("gitlab.com".into(), "group/proj".into(), "hotfix/1".into()),
        ]
    );
}

#[test]
fn a_branch_the_chat_owns_that_a_forge_rule_now_covers_is_not_moved() {
    purlis_core::unsteered!();
    let (s, _) = scene(&["mine", "work"], &[]);
    let github = push(
        &s,
        "github.com",
        "acme/app",
        &[("update", "refs/heads/mine")],
    );
    assert!(is_refused(&github, Refusal::ForgeProtected), "{github:?}");
    let gitlab = push(
        &s,
        "gitlab.com",
        "group/proj",
        &[("update", "refs/heads/work")],
    );
    assert!(is_refused(&gitlab, Refusal::ForgeProtected), "{gitlab:?}");
}

#[test]
fn a_branch_no_forge_rule_covers_is_made_and_moved_as_before() {
    purlis_core::unsteered!();
    let (s, _) = scene(&["hotfix/1"], &[]);
    for (host, repo, cmds) in [
        ("github.com", "acme/app", [("create", "refs/heads/task/x")]),
        ("github.com", "acme/app", [("update", "refs/heads/mine")]),
        (
            "gitlab.com",
            "group/proj",
            [("create", "refs/heads/task/x")],
        ),
        ("gitlab.com", "group/proj", [("update", "refs/heads/work")]),
    ] {
        let out = push(&s, host, repo, &cmds);
        assert!(
            matches!(out, Outcome::Forward(_)),
            "{host} {cmds:?}: {out:?}"
        );
    }
}

#[test]
fn a_branch_whose_forge_rules_could_not_be_read_is_refused() {
    purlis_core::unsteered!();
    let (s, _) = scene(&[], &["task/x", "mine"]);
    for cmds in [
        [("create", "refs/heads/task/x")],
        [("update", "refs/heads/mine")],
    ] {
        let out = push(&s, "github.com", "acme/app", &cmds);
        assert!(
            is_refused(&out, Refusal::ForgeRulesUnread(Kind::GitHub)),
            "{cmds:?}: {out:?}"
        );
    }
    let out = push(
        &s,
        "gitlab.com",
        "group/proj",
        &[("create", "refs/heads/task/x")],
    );
    assert!(
        is_refused(&out, Refusal::ForgeRulesUnread(Kind::GitLab)),
        "{out:?}"
    );
    // The chat is told why, and what to do, in its forge's terms. On GitHub a sign-in without
    // admin access reads the branch's own `protected` in place of its classic protection, so it
    // is not refused for that, and the advice does not say so (#9851).
    let github = Refusal::ForgeRulesUnread(Kind::GitHub).advice().unwrap();
    assert!(github.contains("try again"), "{github}");
    assert!(
        !github.contains("admin") && !github.contains("Maintainer"),
        "{github}"
    );
    let gitlab = Refusal::ForgeRulesUnread(Kind::GitLab).advice().unwrap();
    assert!(
        gitlab.contains("try again") && gitlab.contains("Maintainer"),
        "{gitlab}"
    );
    // Below Maintainer a new name is refused for good (#9851): the advice says what works.
    assert!(gitlab.contains("make the branch"), "{gitlab}");
    assert!(!gitlab.contains("admin"), "{gitlab}");
    assert!(
        Refusal::ForgeProtected
            .advice()
            .unwrap()
            .contains("another name")
    );
}

/// A push of a forge-protected branch beside a fine one is refused whole, as a push to any
/// protected branch is.
#[test]
fn a_push_that_moves_one_forge_protected_branch_among_others_is_refused_whole() {
    purlis_core::unsteered!();
    let (s, _) = scene(&["hotfix/1"], &[]);
    let out = push(
        &s,
        "github.com",
        "acme/app",
        &[
            ("create", "refs/heads/task/x"),
            ("create", "refs/heads/hotfix/1"),
        ],
    );
    assert!(is_refused(&out, Refusal::ForgeProtected), "{out:?}");
}

/// update-branch writes the base into the head: a head the forge's rules protect is not written,
/// though the chat holds it in its own folder; opening a pull request from it moves nothing. The
/// chat is told the forge's rule, not that the head is not its own.
#[test]
fn an_update_branch_of_a_head_a_forge_rule_covers_is_refused() {
    purlis_core::unsteered!();
    let objects =
        ObjectsWithHeads::default().pull("acme/app", "PR_develop", 13, "acme/app", "develop");
    let heads: HeldHeads = Arc::new(|_, _, branch, _| branch == "develop");
    let rules: ForgeRules = Arc::new(|_, _, branch| Ok(branch == "develop"));
    let s = Scene::with_github_ids(objects, &[], false, &[("github.com", 4242)], move |proxy| {
        proxy.with_held_heads(heads).with_forge_rules(rules)
    });
    let out = s.send(
        "PUT",
        "api.github.com",
        "/repos/Acme/App/pulls/13/update-branch",
        b"",
    );
    assert!(is_refused(&out, Refusal::ForgeProtected), "{out:?}");
}

/// A head whose forge rules could not be read is refused for that, in its forge's terms.
#[test]
fn an_update_branch_of_a_head_whose_forge_rules_are_unread_says_so() {
    purlis_core::unsteered!();
    let objects =
        ObjectsWithHeads::default().pull("acme/app", "PR_develop", 13, "acme/app", "develop");
    let heads: HeldHeads = Arc::new(|_, _, branch, _| branch == "develop");
    let rules: ForgeRules = Arc::new(|_, _, _| Err("the forge answered 503".to_owned()));
    let s = Scene::with_github_ids(objects, &[], false, &[("github.com", 4242)], move |proxy| {
        proxy.with_held_heads(heads).with_forge_rules(rules)
    });
    let out = s.send(
        "PUT",
        "api.github.com",
        "/repos/Acme/App/pulls/13/update-branch",
        b"",
    );
    assert!(
        is_refused(&out, Refusal::ForgeRulesUnread(Kind::GitHub)),
        "{out:?}"
    );
}
