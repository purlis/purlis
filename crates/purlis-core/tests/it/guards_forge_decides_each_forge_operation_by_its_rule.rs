// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **`guards.forge`: each forge write is one operation, decided by its rule** (M75-30a, #7039;
//! ADR 0128, amended 2026-11-27, §1).
//!
//! The forge route maps a write to its operation by the mapping table, runs every structural check,
//! then asks the policy about each act the request spans. A route with no row is refused before the
//! policy is asked, a fork is the person's press, a GraphQL document is decided field by field, and
//! a pull request's branch update is `guards.git`'s `update` on its head.
//!
//! Every test that proves a refusal runs under `strict` explicitly (ADR 0125).

use std::path::Path;
use std::sync::{Arc, Mutex};

use purlis_core::forge::proxy::judge::{self, ForgeJudge, Judged, Pass};
use purlis_core::forge::proxy::operations::PolicyAct;
use purlis_core::forge::proxy::{ChatId, Outcome, Refusal};
use purlis_core::policy::World;
use purlis_core::policy::decide::{self, Decision, Outcome as Decided, Request};
use purlis_core::policy::levels::{self, Chat, Loaded, Sources};

use crate::support::forge_proxy::{Objects, ObjectsWithHeads, Scene, graphql, is_refused};

const STRICT: &str = "[policy]\ntemplate = \"strict\"\n";

/// A project rule forbidding one forge operation, as a project writes it.
const NO_ISSUES: &str = "// purlis-policy 1\n\
@id(\"guards-forge-no-issues\") @level(\"project\")\n\
forbid (principal, action == Action::\"issue.create\", resource);\n";

const NO_COMMENT_EDITS: &str = "// purlis-policy 1\n\
@id(\"guards-forge-no-comment-edits\") @level(\"project\")\n\
forbid (principal, action == Action::\"comment.update\", resource);\n";

const NO_HEAD_UPDATES: &str = "// purlis-policy 1\n\
@id(\"guards-git-no-head-updates\") @level(\"project\")\n\
forbid (principal, action == Action::\"update\", resource);\n";

fn git(dir: &Path, args: &[&str]) {
    let ran = purlis_core::forklock::output(
        std::process::Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
            .args([
                "-c",
                "commit.gpgsign=false",
                "-c",
                "init.defaultBranch=main",
            ])
            .args(args)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1"),
    )
    .expect("git runs");
    assert!(ran.status.success(), "git {args:?}: {ran:?}");
}

/// The policy of a plane whose root commits `strict` and, where given, `rules`.
fn loaded(rules: Option<&str>) -> Loaded {
    let dir = tempfile::tempdir().expect("a folder");
    git(dir.path(), &["init", "-q"]);
    std::fs::write(dir.path().join("purlis.toml"), STRICT).expect("the project file");
    if let Some(rules) = rules {
        std::fs::write(dir.path().join(levels::RULES_FILE), rules).expect("the rules");
    }
    git(dir.path(), &["add", "-A"]);
    git(dir.path(), &["commit", "-q", "-m", "c"]);
    levels::load(&Sources {
        root: dir.path(),
        workspaces: &["web"],
        personas: &[],
        organisation: None,
        accepted: None,
    })
}

/// A judge that decides by `loaded` as the session host would for a chat of workspace `web`, and
/// records each act it was asked (once, in the pass that foresees).
struct ByPolicy {
    loaded: Loaded,
    asked: Arc<Mutex<Vec<PolicyAct>>>,
}

impl ByPolicy {
    fn decision(&self, act: &PolicyAct) -> Decision {
        let mut context = serde_json::json!({
            "sandbox": "floor",
            "attended": false,
            "harness_mode": "default",
            "depth": 0,
            "via": "route",
            "owner": "none",
            "made_by": "none",
        });
        if let Some(force) = act.rewrites {
            let fields = context.as_object_mut().expect("an object");
            fields.remove("via");
            fields.remove("made_by");
            fields.insert("force".into(), force.into());
            fields.insert("skip-hooks".into(), false.into());
            fields.insert("brokered".into(), true.into());
            fields.insert("amend".into(), false.into());
        }
        let world = World::from_json(serde_json::json!([])).expect("an empty world");
        decide::decide(
            &self.loaded,
            &Request {
                chat: "1",
                of: Chat {
                    workspace: Some("web"),
                    persona: None,
                },
                action: act.action,
                resource: (act.kind, &act.id),
                context,
            },
            &world,
        )
    }
}

impl ForgeJudge for ByPolicy {
    fn judge(&self, _: &ChatId, act: &PolicyAct, pass: Pass) -> Judged {
        if pass == Pass::Foresee {
            self.asked.lock().unwrap().push(act.clone());
        }
        judge::judged(&self.decision(act), act)
    }
}

type Asked = Arc<Mutex<Vec<PolicyAct>>>;

fn judge_of(rules: Option<&str>) -> (Arc<ByPolicy>, Asked) {
    let asked: Asked = Arc::default();
    let judge = Arc::new(ByPolicy {
        loaded: loaded(rules),
        asked: asked.clone(),
    });
    (judge, asked)
}

fn scene(rules: Option<&str>, objects: Objects) -> (Scene, Asked) {
    let (judge, asked) = judge_of(rules);
    (Scene::tuned(objects, move |p| p.with_judge(judge)), asked)
}

fn forwarded(outcome: &Outcome) -> bool {
    matches!(outcome, Outcome::Forward(_))
}

fn refused_by_policy(outcome: &Outcome) -> &str {
    match outcome {
        Outcome::Held(held) if held.refusal == Refusal::Policy => &held.said,
        other => panic!("not refused by the policy: {other:?}"),
    }
}

fn names(asked: &Asked) -> Vec<(String, String)> {
    asked
        .lock()
        .unwrap()
        .iter()
        .map(|act| (act.action.to_owned(), act.id.clone()))
        .collect()
}

#[test]
fn a_route_with_no_row_never_reaches_the_policy() {
    purlis_core::unsteered!();
    let (s, asked) = scene(None, Objects::default());
    // Locking an issue is a write no row names.
    let out = s.send(
        "PUT",
        "api.github.com",
        "/repos/acme/app/issues/7/lock",
        b"{}",
    );
    assert!(is_refused(&out, Refusal::NotOnList), "{out:?}");
    assert!(names(&asked).is_empty(), "the policy was asked");
    // A row's write reaches it, once, as its operation on the repo.
    let out = s.send(
        "POST",
        "api.github.com",
        "/repos/acme/app/issues",
        br#"{"title":"t"}"#,
    );
    assert!(forwarded(&out), "{out:?}");
    assert_eq!(names(&asked), [("issue.create".into(), "acme/app".into())]);
}

#[test]
fn a_fork_row_is_held_and_never_reaches_the_policy() {
    purlis_core::unsteered!();
    let (s, asked) = scene(None, Objects::default());
    for (host, path) in [
        ("api.github.com", "/repos/acme/app/forks"),
        ("gitlab.com", "/api/v4/projects/group%2Fproj/fork"),
    ] {
        let out = s.send("POST", host, path, b"{}");
        assert!(!forwarded(&out), "{path}: {out:?}");
    }
    assert!(names(&asked).is_empty(), "a fork asked the policy");
}

#[test]
fn a_github_and_a_gitlab_request_for_one_act_are_decided_as_one_action() {
    purlis_core::unsteered!();
    let (s, asked) = scene(Some(NO_ISSUES), Objects::default());
    for (host, path) in [
        ("api.github.com", "/repos/acme/app/issues"),
        ("gitlab.com", "/api/v4/projects/group%2Fproj/issues"),
    ] {
        let out = s.send("POST", host, path, br#"{"title":"t"}"#);
        refused_by_policy(&out);
    }
    assert_eq!(
        names(&asked),
        [
            ("issue.create".into(), "acme/app".into()),
            ("issue.create".into(), "group/proj".into())
        ]
    );
}

#[test]
fn a_forge_act_the_policy_forbids_is_refused_and_named() {
    purlis_core::unsteered!();
    let (s, _) = scene(Some(NO_ISSUES), Objects::default());
    let out = s.send(
        "POST",
        "api.github.com",
        "/repos/acme/app/issues",
        br#"{"title":"t"}"#,
    );
    let said = refused_by_policy(&out);
    assert!(said.contains("`issue.create` on acme/app"), "{said}");
    assert!(said.contains("`guards-forge-no-issues`"), "{said}");
    // What the policy did not forbid still goes, under the same rules.
    let out = s.send(
        "POST",
        "api.github.com",
        "/repos/acme/app/issues/7/comments",
        br#"{"body":"b"}"#,
    );
    assert!(forwarded(&out), "{out:?}");
}

#[test]
fn a_guards_forge_refusal_names_its_id_level_and_owner() {
    purlis_core::unsteered!();
    let (judge, _) = judge_of(Some(NO_ISSUES));
    let act = PolicyAct::on_repo("issue.create", "acme/app");
    let decision = judge.decision(&act);
    assert_eq!(decision.after_mode, Decided::Deny, "{decision:#?}");
    assert_eq!(decision.family, "guards.forge");
    let rule = &decision.deciding[0];
    assert_eq!(rule.id, "guards-forge-no-issues");
    assert_eq!(rule.level, "project");
    assert!(!rule.owner.is_empty());
    let Judged::Refuse(said) = judge::judged(&decision, &act) else {
        panic!("allowed");
    };
    assert!(
        said.contains(&format!(
            "`guards-forge-no-issues` (project, {})",
            rule.owner
        )),
        "{said}"
    );
}

#[test]
fn the_shipped_default_under_strict_lets_todays_operations_through() {
    purlis_core::unsteered!();
    let (judge, _) = judge_of(None);
    for action in [
        "pull.create",
        "pull.update",
        "pull.request_reviewers",
        "issue.create",
        "issue.update",
        "issue.label",
        "comment.create",
        "comment.update",
        "ci.rerun",
        "upload.create",
    ] {
        let act = PolicyAct::on_repo(action, "acme/app");
        assert_eq!(judge.decision(&act).after_mode, Decided::Allow, "{action}");
        assert_eq!(
            decide::route_locally(None, action, ("Repo", "acme/app")).after_mode,
            Decided::Allow,
            "{action}, outside any plane"
        );
    }
}

#[test]
fn a_document_with_two_mutations_is_decided_field_by_field() {
    purlis_core::unsteered!();
    let objects = || {
        let mut known = std::collections::HashMap::new();
        known.insert("I_7".to_owned(), "acme/app".to_owned());
        known.insert("IC_9".to_owned(), "acme/app".to_owned());
        Objects(known)
    };
    let document = graphql(
        "mutation($i:AddCommentInput!,$u:UpdateIssueCommentInput!){ \
         a: addComment(input:$i){ clientMutationId } \
         b: updateIssueComment(input:$u){ clientMutationId } }",
        serde_json::json!({
            "i": {"subjectId": "I_7", "body": "x"},
            "u": {"id": "IC_9", "body": "y"},
        }),
    );
    let (s, asked) = scene(None, objects());
    let out = s.send("POST", "api.github.com", "/graphql", &document);
    assert!(forwarded(&out), "{out:?}");
    assert_eq!(
        names(&asked),
        [
            ("comment.create".into(), "acme/app".into()),
            ("comment.update".into(), "acme/app".into())
        ]
    );
    // One field refused refuses the document.
    let (s, _) = scene(Some(NO_COMMENT_EDITS), objects());
    let out = s.send("POST", "api.github.com", "/graphql", &document);
    let said = refused_by_policy(&out);
    assert!(said.contains("`guards-forge-no-comment-edits`"), "{said}");
}

#[test]
fn a_pull_request_branch_update_is_decided_by_guards_git_update() {
    purlis_core::unsteered!();
    let objects = || ObjectsWithHeads::default().pull("acme/app", "PR_7", 7, "acme/app", "feature");
    let tip = "1".repeat(40);
    let run = |rules| {
        let (judge, asked) = judge_of(rules);
        let s = Scene::tuned_owning(objects(), &[("feature", &tip)], move |p| {
            p.with_judge(judge)
        });
        let out = s.send(
            "PUT",
            "api.github.com",
            "/repos/Acme/App/pulls/7/update-branch",
            b"",
        );
        (out, asked)
    };
    let (out, asked) = run(None);
    assert!(forwarded(&out), "{out:?}");
    let acts = asked.lock().unwrap().clone();
    assert_eq!(acts.len(), 1, "{acts:?}");
    assert_eq!(
        (
            acts[0].action,
            acts[0].kind,
            acts[0].id.as_str(),
            acts[0].rewrites
        ),
        ("update", "Branch", "acme/app#feature", Some(false))
    );
    let (out, _) = run(Some(NO_HEAD_UPDATES));
    let said = refused_by_policy(&out);
    assert!(said.contains("`guards-git-no-head-updates`"), "{said}");
}

#[test]
fn an_assignee_change_through_gitlab_graphql_is_refused_before_the_policy() {
    purlis_core::unsteered!();
    let (s, asked) = scene(None, Objects::default());
    let document = graphql(
        "mutation($i:MergeRequestSetAssigneesInput!){ mergeRequestSetAssignees(input:$i){ errors } }",
        serde_json::json!({"i": {"projectPath": "group/proj", "iid": "3", "assigneeUsernames": ["a"]}}),
    );
    let out = s.send("POST", "gitlab.com", "/api/graphql", &document);
    assert!(!forwarded(&out), "{out:?}");
    assert!(names(&asked).is_empty());
}

/// A judge holding Once grants, as the session host does: one serves one act, foreseeing shows it
/// serving and spends nothing, deciding spends it. `refused` is an action no grant serves.
struct OnceGrants {
    left: Mutex<usize>,
    refused: &'static str,
}

impl ForgeJudge for OnceGrants {
    fn judge(&self, _: &ChatId, act: &PolicyAct, pass: Pass) -> Judged {
        let mut left = self.left.lock().unwrap();
        if act.action == self.refused || *left == 0 {
            return Judged::Refuse(format!("no grant serves `{}`", act.action));
        }
        if pass == Pass::Spend {
            *left -= 1;
        }
        Judged::Allow
    }
}

#[test]
fn a_request_refused_for_its_second_act_spends_no_grant_of_its_first() {
    purlis_core::unsteered!();
    let objects = || {
        let mut known = std::collections::HashMap::new();
        known.insert("I_7".to_owned(), "acme/app".to_owned());
        known.insert("IC_9".to_owned(), "acme/app".to_owned());
        Objects(known)
    };
    let document = graphql(
        "mutation($i:AddCommentInput!,$u:UpdateIssueCommentInput!){ \
         a: addComment(input:$i){ clientMutationId } \
         b: updateIssueComment(input:$u){ clientMutationId } }",
        serde_json::json!({
            "i": {"subjectId": "I_7", "body": "x"},
            "u": {"id": "IC_9", "body": "y"},
        }),
    );
    let send = |refused: &'static str| {
        let grants = Arc::new(OnceGrants {
            left: Mutex::new(2),
            refused,
        });
        let judge = grants.clone();
        let s = Scene::tuned(objects(), move |p| p.with_judge(judge));
        let out = s.send("POST", "api.github.com", "/graphql", &document);
        let left = *grants.left.lock().unwrap();
        (out, left)
    };
    // The second act is refused: the request is, and the grant the first would have used is left.
    let (out, left) = send("comment.update");
    let said = refused_by_policy(&out);
    assert!(said.contains("comment.update"), "{said}");
    assert_eq!(left, 2, "a refused request spent a Once grant");
    // Every act allowed: each spends its grant, and the request goes.
    let (out, left) = send("");
    assert!(forwarded(&out), "{out:?}");
    assert_eq!(left, 0, "an allowed request did not spend its grants");
}

#[test]
fn one_act_named_twice_in_a_request_is_judged_once_and_spends_one_grant() {
    // #8755: two `updatePullRequestBranch` on one head are one act. Judged as two, both were
    // foreseen on one Once grant; the first spent it and the second was refused, so the request
    // was refused and its grant lost.
    purlis_core::unsteered!();
    let objects = || ObjectsWithHeads::default().pull("acme/app", "PR_7", 7, "acme/app", "feature");
    let tip = "1".repeat(40);
    let twice = graphql(
        "mutation($a: UpdatePullRequestBranchInput!, $b: UpdatePullRequestBranchInput!) { \
         a: updatePullRequestBranch(input: $a) { pullRequest { id } } \
         b: updatePullRequestBranch(input: $b) { pullRequest { id } } }",
        serde_json::json!({"a": {"pullRequestId": "PR_7"}, "b": {"pullRequestId": "PR_7"}}),
    );
    let grants = Arc::new(OnceGrants {
        left: Mutex::new(1),
        refused: "",
    });
    let judge = grants.clone();
    let s = Scene::tuned_owning(objects(), &[("feature", &tip)], move |p| {
        p.with_judge(judge)
    });
    let out = s.send("POST", "api.github.com", "/graphql", &twice);
    assert!(forwarded(&out), "{out:?}");
    assert_eq!(*grants.left.lock().unwrap(), 0, "one act spent one grant");
}

/// A credential source whose secret would break a header: the route refuses the request once it
/// holds it ([`Refusal::NoCredential`]).
struct BrokenCredential;

impl purlis_core::forge::proxy::CredentialSource for BrokenCredential {
    fn credential_for(
        &self,
        _: &purlis_core::forge::proxy::CredentialRequest,
    ) -> Result<purlis_core::forge::proxy::Credential, purlis_core::forge::proxy::CredentialError>
    {
        Ok(purlis_core::forge::proxy::Credential {
            token_kind: purlis_core::forge::proxy::TokenKind::Oauth,
            secret: purlis_core::secrets::keyring::Secret::new("a\nbroken".to_owned()),
            account: None,
        })
    }
}

#[test]
fn a_request_refused_for_its_credential_spends_no_grant() {
    // #8755: the policy spends a request's Once grants only once nothing after it can refuse.
    purlis_core::unsteered!();
    let mut known = std::collections::HashMap::new();
    known.insert("I_7".to_owned(), "acme/app".to_owned());
    let grants = Arc::new(OnceGrants {
        left: Mutex::new(1),
        refused: "",
    });
    let proxy = purlis_core::forge::proxy::ForgeProxy::new(
        Box::new(BrokenCredential),
        Box::new(Objects(known)),
    )
    .with_judge(grants.clone());
    let chat = ChatId::new("chat-a");
    let repo = purlis_core::forge::proxy::AllowedRepo::new(
        purlis_core::forge::proxy::Kind::GitHub,
        "github.com",
        443,
        "acme/app",
        "main",
    )
    .unwrap();
    let sentinel = proxy.enrol(&chat, vec![repo]);
    let body = graphql(
        "mutation($i:AddCommentInput!){ addComment(input:$i){ clientMutationId } }",
        serde_json::json!({"i": {"subjectId": "I_7", "body": "x"}}),
    );
    let head =
        purlis_core::forge::proxy::RequestHead::new("POST", "api.github.com", 443, "/graphql");
    let headers = vec![
        ("Accept".to_owned(), "application/json".to_owned()),
        (
            "Authorization".to_owned(),
            format!("Bearer {}", sentinel.expose()),
        ),
        ("Content-Type".to_owned(), "application/json".to_owned()),
    ];
    let out = proxy.handle(
        &chat,
        &purlis_core::forge::proxy::Inbound {
            head: &head,
            headers: &headers,
            body: &body,
        },
    );
    assert!(is_refused(&out, Refusal::NoCredential), "{out:?}");
    assert_eq!(
        *grants.left.lock().unwrap(),
        1,
        "a request refused for its credential spent a Once grant"
    );
}
