// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;
use crate::forge::proxy::Kind;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Answers {
    by_id: HashMap<&'static str, Result<Option<&'static str>, &'static str>>,
    asked: AtomicUsize,
    terms: Mutex<Vec<CredentialRequest>>,
}

impl Answers {
    fn of(by_id: &[(&'static str, Result<Option<&'static str>, &'static str>)]) -> Arc<Self> {
        Arc::new(Self {
            by_id: by_id.iter().cloned().collect(),
            asked: AtomicUsize::new(0),
            terms: Mutex::new(Vec::new()),
        })
    }
}

/// The type a test's node id stands for, as GitHub's ids say it: `I_` (and the issue's first
/// form, `05:Issue…` in base64) an issue, `MI_` a milestone, and the rest pull requests.
fn typename_of(id: &str) -> &'static str {
    if id.starts_with("I_") || id.starts_with("MDU6SXNzdWU") {
        "Issue"
    } else if id.starts_with("MI_") {
        "Milestone"
    } else {
        "PullRequest"
    }
}

impl NodeRepos for Answers {
    fn repo_of_node(&self, request: &CredentialRequest, id: &str) -> Result<Option<Node>, String> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        self.terms.lock().unwrap().push(request.clone());
        match self.by_id.get(id) {
            Some(Ok(repo)) => Ok(repo.map(|repo| Node::new(repo, typename_of(id)))),
            Some(Err(why)) => Err((*why).to_owned()),
            None => Err("unknown to the test".to_owned()),
        }
    }

    fn pull_number_of_node(&self, _: &CredentialRequest, _: &str) -> Result<Option<u64>, String> {
        Ok(None)
    }

    /// A pull request this test places is from `topic`, the chat's own, at [`HEAD`], in a repo
    /// that keeps its heads once merged; `PR_deleting` is from another's, which its repo deletes.
    fn pull_head(
        &self,
        _: &CredentialRequest,
        pull: PullRef<'_>,
    ) -> Result<Option<PullHead>, String> {
        let PullRef::Node(id) = pull else {
            return Ok(None);
        };
        Ok(match self.by_id.get(id) {
            Some(Ok(Some(repo))) => Some(PullHead {
                repo: (*repo).to_owned(),
                branch: if id == "PR_deleting" {
                    "theirs"
                } else {
                    "topic"
                }
                .to_owned(),
                oid: HEAD.to_owned(),
                deletes_on_merge: Some(id == "PR_deleting"),
                number: Some(1),
                base_ref: Some("main".to_owned()),
            }),
            _ => None,
        })
    }
}

fn run(lookup: Arc<dyn NodeRepos>) -> RunObjects {
    let repo = AllowedRepo::new(Kind::GitHub, "github.com", 443, "Acme/Widgets", "main")
        .unwrap()
        .with_forge_id(crate::forge::proxy::ForgeRepoId::for_a_test(7));
    RunObjects::new(ChatId::new("run-1"), vec![repo], lookup)
}

#[test]
fn a_ported_repo_is_asked_in_the_terms_of_its_own_port() {
    let lookup = Answers::of(&[("PR_kwDOA", Ok(Some("acme/widgets")))]);
    let repo = AllowedRepo::new(
        Kind::GitHub,
        "ghes.example.com",
        8443,
        "acme/widgets",
        "main",
    )
    .unwrap();
    let objects = RunObjects::new(ChatId::new("run-1"), vec![repo], lookup.clone());

    assert!(
        objects
            .repo_of(Kind::GitHub, "ghes.example.com", 8443, "PR_kwDOA")
            .is_some()
    );
    assert_eq!(lookup.terms.lock().unwrap()[0].port, 8443);
}

#[test]
fn a_ported_host_is_asked_on_its_port() {
    assert_eq!(api_host("ghes.example.com", 8443), "ghes.example.com:8443");
    assert_eq!(api_host("github.com", 443), "github.com");
}

#[test]
fn an_id_in_a_repo_names_that_repo_in_the_terms_of_the_runs_own_recorded_repo() {
    let lookup = Answers::of(&[("PR_kwDOA", Ok(Some("acme/widgets")))]);
    let objects = run(lookup.clone());

    assert_eq!(
        objects
            .repo_of(Kind::GitHub, "github.com", 443, "PR_kwDOA")
            .map(|node| node.repo)
            .as_deref(),
        Some("acme/widgets")
    );
    let terms = lookup.terms.lock().unwrap();
    assert_eq!(terms[0].chat, ChatId::new("run-1"));
    assert_eq!(terms[0].repo, "acme/widgets");
    assert_eq!(terms[0].repo_id, Some(7));
}

#[test]
fn the_answer_is_what_the_forge_said_so_another_repos_id_names_another_repo() {
    let lookup = Answers::of(&[("PR_other", Ok(Some("someone/else")))]);

    assert_eq!(
        run(lookup)
            .repo_of(Kind::GitHub, "github.com", 443, "PR_other")
            .map(|node| node.repo)
            .as_deref(),
        Some("someone/else")
    );
}

#[test]
fn an_id_the_forge_does_not_place_names_no_repo() {
    let lookup = Answers::of(&[("U_user", Ok(None)), ("PR_down", Err("timed out"))]);
    let objects = run(lookup);

    assert_eq!(
        objects.repo_of(Kind::GitHub, "github.com", 443, "U_user"),
        None
    );
    assert_eq!(
        objects.repo_of(Kind::GitHub, "github.com", 443, "PR_down"),
        None
    );
    assert_eq!(
        objects.repo_of(Kind::GitHub, "github.com", 443, "PR_never"),
        None
    );
}

#[test]
fn an_id_no_forge_mints_a_gitlab_repo_and_a_host_with_no_recorded_repo_are_not_asked() {
    let lookup = Answers::of(&[("PR_a", Ok(Some("acme/widgets")))]);
    let objects = run(lookup.clone());

    for id in ["", "PR a", "PR_a\"}", &"x".repeat(MOST_ID_LEN + 1)] {
        assert_eq!(
            objects.repo_of(Kind::GitHub, "github.com", 443, id),
            None,
            "{id}"
        );
    }
    assert_eq!(
        objects.repo_of(Kind::GitLab, "github.com", 443, "PR_a"),
        None
    );
    assert_eq!(
        objects.repo_of(Kind::GitHub, "ghe.example", 443, "PR_a"),
        None
    );
    assert_eq!(lookup.asked.load(Ordering::SeqCst), 0);
}

#[test]
fn a_repeated_id_is_asked_once_and_a_forge_that_failed_is_asked_again() {
    let lookup = Answers::of(&[("PR_a", Ok(Some("acme/widgets"))), ("PR_down", Err("no"))]);
    let objects = run(lookup.clone());

    for _ in 0..3 {
        objects.repo_of(Kind::GitHub, "GitHub.com", 443, "PR_a");
    }
    assert_eq!(lookup.asked.load(Ordering::SeqCst), 1);

    objects.repo_of(Kind::GitHub, "github.com", 443, "PR_down");
    objects.repo_of(Kind::GitHub, "github.com", 443, "PR_down");
    assert_eq!(lookup.asked.load(Ordering::SeqCst), 3);
    assert_eq!(objects.cached(), 1);
}

#[test]
fn the_cache_is_bounded_and_forgets_the_oldest_first() {
    struct Everywhere(AtomicUsize);
    impl NodeRepos for Everywhere {
        fn repo_of_node(&self, _: &CredentialRequest, _: &str) -> Result<Option<Node>, String> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Ok(Some(Node::new("acme/widgets", "PullRequest")))
        }
        fn pull_number_of_node(
            &self,
            _: &CredentialRequest,
            _: &str,
        ) -> Result<Option<u64>, String> {
            Ok(None)
        }
    }
    let lookup = Arc::new(Everywhere(AtomicUsize::new(0)));
    let objects = run(lookup.clone());

    for n in 0..MOST_CACHED + 50 {
        objects.repo_of(Kind::GitHub, "github.com", 443, &format!("PR_{n}"));
    }
    assert_eq!(objects.cached(), MOST_CACHED);

    let before = lookup.0.load(Ordering::SeqCst);
    objects.repo_of(
        Kind::GitHub,
        "github.com",
        443,
        &format!("PR_{}", MOST_CACHED + 49),
    );
    assert_eq!(
        lookup.0.load(Ordering::SeqCst),
        before,
        "the newest is kept"
    );
    objects.repo_of(Kind::GitHub, "github.com", 443, "PR_0");
    assert_eq!(
        lookup.0.load(Ordering::SeqCst),
        before + 1,
        "the oldest is gone"
    );
}

#[test]
fn the_forges_answer_is_read_as_the_node_it_names_and_nothing_else_names_one() {
    let pr = r#"{"data":{"node":{"__typename":"PullRequest","repository":{"nameWithOwner":"Acme/Widgets"}}}}"#;
    assert_eq!(
        node_in(pr),
        Ok(Some(Node::new("acme/widgets", "PullRequest")))
    );
    let issue = r#"{"data":{"node":{"__typename":"Issue","repository":{"nameWithOwner":"a/b"}}}}"#;
    assert_eq!(node_in(issue), Ok(Some(Node::new("a/b", "Issue"))));
    // #9100: a node in a repo whose type the forge does not say is not one the core can check.
    let untyped = r#"{"data":{"node":{"repository":{"nameWithOwner":"a/b"}}}}"#;
    assert!(node_in(untyped).is_err());
    // A node of another type has `__typename` and no repository.
    let user = r#"{"data":{"node":{"__typename":"User"}}}"#;
    assert_eq!(node_in(user), Ok(None));
    assert_eq!(node_in(r#"{"data":{"node":null}}"#), Ok(None));
    assert!(node_in("not json").is_err());
    let odd = r#"{"data":{"node":{"__typename":"Issue","repository":{"nameWithOwner":"a/b/c"}}}}"#;
    assert!(node_in(odd).is_err());
    let odd = r#"{"data":{"node":{"__typename":"Issue","repository":{"nameWithOwner":"../b"}}}}"#;
    assert!(node_in(odd).is_err());
}

// ---- through the proxy: what `gh pr merge` sends, with this resolver where the forge is ----

use crate::enforcement::Mode;
use crate::forge::createdbranches::{AtMerge, OwnedTip, Standing};
use crate::forge::mergestance::PolicyMergeStance;
use crate::forge::proxy::{
    ForgeProxy, ForgeRepoId, Inbound, Outcome, Refusal, RequestHead, TokenKind,
};
use crate::secrets::keyring::Secret;

struct Person;
impl CredentialSource for Person {
    fn credential_for(&self, _: &CredentialRequest) -> Result<Credential, CredentialError> {
        Ok(Credential {
            token_kind: TokenKind::Oauth,
            secret: Secret::new("real-token".to_owned()),
            account: None,
        })
    }
}

/// The outcome of `mutation` sent by a chat whose one recorded repo is `acme/widgets`, under
/// `mode`, where the forge places `PR_mine` in that repo, `PR_theirs` in another and nothing
/// else.
fn sent(mode: Mode, mutation: &str) -> (Outcome, usize) {
    sent_with(mode, mutation, serde_json::json!({}))
}

/// [`sent`], with `variables` beside the document.
fn sent_with(mode: Mode, mutation: &str, variables: serde_json::Value) -> (Outcome, usize) {
    let lookup = Answers::of(&[
        ("PR_mine", Ok(Some("acme/widgets"))),
        ("I_mine", Ok(Some("acme/widgets"))),
        ("PR_deleting", Ok(Some("acme/widgets"))),
        ("PR_theirs", Ok(Some("someone/else"))),
        ("U_user", Ok(None)),
        ("PR_down", Err("timed out")),
    ]);
    let objects = run(lookup.clone());
    let proxy = ForgeProxy::new(Box::new(Person), Box::new(objects))
        .with_standing(Arc::new(|head| {
            let standing = if head.branch == "topic" {
                Standing::Own(OwnedTip {
                    tip: HEAD.to_owned(),
                    fast_forward_only: false,
                    given: false,
                })
            } else {
                Standing::Not(None)
            };
            AtMerge::vouched_by(standing, "01JB0000000000000000000009")
        }))
        .with_merge_stance(Arc::new(PolicyMergeStance::reading(
            move || mode,
            |_, _| {},
        )));
    let chat = ChatId::new("run-1");
    let repo = AllowedRepo::new(Kind::GitHub, "github.com", 443, "acme/widgets", "main")
        .unwrap()
        .with_own_branches(&[("topic", HEAD)])
        .with_forge_id(ForgeRepoId::for_a_test(7));
    let sentinel = proxy.enrol(&chat, vec![repo]);
    let body =
        serde_json::to_vec(&serde_json::json!({ "query": mutation, "variables": variables }))
            .unwrap();
    let head = RequestHead::new("POST", "api.github.com", 443, "/graphql");
    let headers = vec![
        (
            "Authorization".to_owned(),
            format!("Bearer {}", sentinel.expose()),
        ),
        ("Content-Type".to_owned(), "application/json".to_owned()),
    ];
    let out = proxy.handle(
        &chat,
        &Inbound {
            head: &head,
            headers: &headers,
            body: &body,
        },
    );
    (out, lookup.asked.load(Ordering::SeqCst))
}

fn by_id(name: &str, id: &str) -> String {
    format!("mutation{{ {name}(input:{{pullRequestId:\"{id}\"}}){{ clientMutationId }} }}")
}

/// The head a pinned merge names (#8712).
const HEAD: &str = "0123456789abcdef0123456789abcdef01234567";

/// `name` on `id`, as a document and its variables, with a merge or an enqueue pinned to
/// [`HEAD`]: each is carried only pinned to its head by a whole commit id (#8712, #8716). A merge
/// pins it inline, as `gh pr merge` does; an enqueue as a variable, as
/// `work-handoff/land-direct.sh` sends it. The other acts take no pin.
fn pinned(name: &str, id: &str) -> (String, serde_json::Value) {
    match name {
        "mergePullRequest" => (
            format!(
                "mutation{{ {name}(input:{{pullRequestId:\"{id}\",expectedHeadOid:\"{HEAD}\"}}){{ clientMutationId }} }}"
            ),
            serde_json::json!({}),
        ),
        "enqueuePullRequest" => (
            format!(
                "mutation($id:ID!,$sha:GitObjectID!){{ {name}(input:{{pullRequestId:$id,expectedHeadOid:$sha}}){{ mergeQueueEntry{{ position state }} }} }}"
            ),
            serde_json::json!({ "id": id, "sha": HEAD }),
        ),
        _ => (by_id(name, id), serde_json::json!({})),
    }
}

/// [`sent`] with [`pinned`]'s document and variables.
fn sent_pinned(mode: Mode, name: &str, id: &str) -> (Outcome, usize) {
    let (mutation, variables) = pinned(name, id);
    sent_with(mode, &mutation, variables)
}

const BY_ID: [&str; 4] = [
    "mergePullRequest",
    "enablePullRequestAutoMerge",
    "enqueuePullRequest",
    "closePullRequest",
];

#[test]
fn a_merge_by_node_id_on_the_recorded_repo_is_forwarded_under_log_and_off() {
    for mode in [Mode::Log, Mode::Off] {
        for name in ["mergePullRequest", "enqueuePullRequest"] {
            let (out, asked) = sent_pinned(mode, name, "PR_mine");
            assert!(
                matches!(out, Outcome::Forward(_)),
                "{name} {mode:?}: {out:?}"
            );
            assert_eq!(asked, 1, "{name}: the forge was asked for the id");
        }
    }
}

/// A merge whose head the forge deletes once merged, on a branch this chat does not own, is not
/// carried under `log` or `off`: it falls back to the hold, which asks the person (#7848).
#[test]
fn a_merge_that_deletes_a_head_the_chat_does_not_own_is_not_carried_under_log_and_off() {
    for mode in [Mode::Log, Mode::Off] {
        for name in ["mergePullRequest", "enqueuePullRequest"] {
            let (out, _) = sent_pinned(mode, name, "PR_deleting");
            assert!(
                !matches!(out, Outcome::Forward(_)),
                "{name} {mode:?}: {out:?}"
            );
        }
    }
}

/// Auto-merge would merge later, whatever the checks and the head are by then, so it is held in
/// every merge mode (#8766), on the chat's own pull request too.
#[test]
fn an_auto_merge_by_node_id_on_the_recorded_repo_is_refused_under_log_and_off() {
    for mode in [Mode::Log, Mode::Off] {
        let (out, _) = sent_pinned(mode, "enablePullRequestAutoMerge", "PR_mine");
        assert!(
            matches!(out, Outcome::Refused(Refusal::Merge)),
            "{mode:?}: {out:?}"
        );
    }
}

#[test]
fn a_merge_by_node_id_that_does_not_pin_its_head_is_never_forwarded() {
    for mode in [Mode::Log, Mode::Off, Mode::Enforce] {
        let (out, _) = sent(mode, &by_id("mergePullRequest", "PR_mine"));
        assert!(!matches!(out, Outcome::Forward(_)), "{mode:?}: {out:?}");
    }
}

/// An enqueue is pinned as a merge is (#8716): without `expectedHeadOid`, or with a short one,
/// the queue would merge whatever the head is when the pull request reaches its front.
#[test]
fn an_enqueue_by_node_id_that_does_not_pin_its_head_by_a_whole_commit_id_is_refused_under_log() {
    let unpinned = by_id("enqueuePullRequest", "PR_mine");
    let (out, _) = sent(Mode::Log, &unpinned);
    assert!(
        matches!(out, Outcome::Refused(Refusal::Merge)),
        "unpinned: {out:?}"
    );
    let (mutation, _) = pinned("enqueuePullRequest", "PR_mine");
    let short = serde_json::json!({ "id": "PR_mine", "sha": &HEAD[..12] });
    let (out, _) = sent_with(Mode::Log, &mutation, short);
    assert!(
        matches!(out, Outcome::Refused(Refusal::Merge)),
        "short: {out:?}"
    );
}

#[test]
fn a_merge_by_node_id_is_held_under_enforce_and_never_forwarded() {
    for name in &BY_ID[..3] {
        let (out, _) = sent_pinned(Mode::Enforce, name, "PR_mine");
        assert!(!matches!(out, Outcome::Forward(_)), "{name}: {out:?}");
    }
}

#[test]
fn closing_a_pull_request_by_node_id_on_the_recorded_repo_is_no_longer_another_repos() {
    // A close is no merge: the id is tied to the recorded repo and it goes through.
    let (out, _) = sent(Mode::Enforce, &by_id("closePullRequest", "PR_mine"));
    assert!(matches!(out, Outcome::Forward(_)), "{out:?}");
}

#[test]
fn a_node_id_of_another_repo_an_unplaced_id_and_a_forge_that_failed_are_refused_in_every_mode() {
    for mode in [Mode::Log, Mode::Off, Mode::Enforce] {
        for name in BY_ID {
            for id in ["PR_theirs", "U_user", "PR_down", "PR_unknown"] {
                let (out, _) = sent_pinned(mode, name, id);
                assert!(
                    !matches!(out, Outcome::Forward(_)),
                    "{name} {id} {mode:?}: {out:?}"
                );
            }
        }
    }
}

/// #9100: an issue of the chat's own repo, given where a pull request is taken, is refused in
/// every mode, by the one read that placed it.
#[test]
fn an_issue_of_the_recorded_repo_given_as_a_pull_request_is_refused_in_every_mode() {
    for mode in [Mode::Log, Mode::Off, Mode::Enforce] {
        for name in BY_ID {
            let (out, asked) = sent_pinned(mode, name, "I_mine");
            assert!(
                !matches!(out, Outcome::Forward(_)),
                "{name} {mode:?}: {out:?}"
            );
            assert!(asked <= 1, "{name} {mode:?}: asked {asked} times");
        }
    }
    let (out, _) = sent(Mode::Enforce, &by_id("closePullRequest", "I_mine"));
    assert!(
        matches!(out, Outcome::Refused(Refusal::GraphqlOtherRepo)),
        "{out:?}"
    );
}

#[test]
fn a_pull_requests_head_is_read_as_the_repo_and_branch_the_forge_names() {
    let answer = serde_json::json!({
        "headRefName": "fix", "headRefOid": "ab12",
        "headRepository": {"nameWithOwner": "Acme/Widgets"}});
    assert_eq!(
        head_in(&answer),
        Ok(Some(PullHead {
            repo: "acme/widgets".to_owned(),
            branch: "fix".to_owned(),
            oid: "ab12".to_owned(),
            deletes_on_merge: None,
            number: None,
            base_ref: None,
        }))
    );
    let mr = serde_json::json!({
        "sourceBranch": "work", "diffHeadSha": "cd34",
        "sourceProject": {"fullPath": "Group/Proj"}});
    assert_eq!(
        merge_request_head_in(&mr),
        Ok(Some(PullHead {
            repo: "group/proj".to_owned(),
            branch: "work".to_owned(),
            oid: "cd34".to_owned(),
            deletes_on_merge: None,
            number: None,
            base_ref: None,
        }))
    );
    // A head with no tip is no head: nothing to compare the record with.
    let no_tip = serde_json::json!({
        "headRefName": "fix", "headRepository": {"nameWithOwner": "acme/widgets"}});
    assert_eq!(head_in(&no_tip), Ok(None));
}

/// #7848: the same answer says whether the forge deletes the head once merged, which a carried
/// merge reads. Where it does not say, the head reads `None`, which a merge takes as a delete.
#[test]
fn a_pull_requests_head_says_whether_the_forge_deletes_it_once_merged() {
    let pull = |repository: serde_json::Value| {
        head_in(&serde_json::json!({
            "headRefName": "fix", "headRefOid": "ab12",
            "headRepository": {"nameWithOwner": "acme/widgets"}, "repository": repository}))
        .unwrap()
        .unwrap()
        .deletes_on_merge
    };
    assert_eq!(
        pull(serde_json::json!({"deleteBranchOnMerge": true})),
        Some(true)
    );
    assert_eq!(
        pull(serde_json::json!({"deleteBranchOnMerge": false})),
        Some(false)
    );
    assert_eq!(pull(serde_json::json!({})), None);
    assert_eq!(pull(serde_json::Value::Null), None);

    let mr = |flags: serde_json::Value| {
        let mut mr = serde_json::json!({
            "sourceBranch": "work", "diffHeadSha": "cd34",
            "sourceProject": {"fullPath": "group/proj"}});
        if let (Some(mr), Some(flags)) = (mr.as_object_mut(), flags.as_object()) {
            mr.extend(flags.clone());
        }
        merge_request_head_in(&mr)
            .unwrap()
            .unwrap()
            .deletes_on_merge
    };
    let both = |force: serde_json::Value, should: serde_json::Value| {
        mr(
            serde_json::json!({"forceRemoveSourceBranch": force, "shouldRemoveSourceBranch": should}),
        )
    };
    assert_eq!(both(true.into(), false.into()), Some(true));
    assert_eq!(both(false.into(), true.into()), Some(true));
    assert_eq!(both(false.into(), false.into()), Some(false));
    assert_eq!(both(false.into(), serde_json::Value::Null), Some(false));
    assert_eq!(
        mr(serde_json::json!({"forceRemoveSourceBranch": false})),
        None
    );
    assert_eq!(mr(serde_json::json!({})), None);
}

#[test]
fn a_pull_request_head_the_forge_does_not_name_is_none_and_one_of_another_shape_is_an_error() {
    // A deleted fork has a null head repository; a node that is no pull request has neither field.
    for gone in [
        serde_json::json!({"headRefName": "fix", "headRefOid": "ab12", "headRepository": null}),
        serde_json::json!({}),
        serde_json::Value::Null,
    ] {
        assert_eq!(head_in(&gone), Ok(None), "{gone}");
    }
    let odd = serde_json::json!({
        "headRefName": "fix", "headRefOid": "ab12", "headRepository": {"nameWithOwner": "a/b/c"}});
    assert!(head_in(&odd).is_err());
}

#[test]
fn a_run_asks_for_a_pull_requests_head_only_on_github_and_only_where_it_has_a_repo() {
    struct Heads(AtomicUsize);
    impl NodeRepos for Heads {
        fn repo_of_node(&self, _: &CredentialRequest, _: &str) -> Result<Option<Node>, String> {
            Ok(None)
        }
        fn pull_number_of_node(
            &self,
            _: &CredentialRequest,
            _: &str,
        ) -> Result<Option<u64>, String> {
            Ok(None)
        }
        fn pull_head(
            &self,
            _: &CredentialRequest,
            _: PullRef<'_>,
        ) -> Result<Option<PullHead>, String> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Ok(Some(PullHead {
                repo: "acme/widgets".to_owned(),
                branch: "fix".to_owned(),
                oid: "1".repeat(40),
                deletes_on_merge: None,
                number: Some(3),
                base_ref: Some("main".to_owned()),
            }))
        }
    }
    let lookup = Arc::new(Heads(AtomicUsize::new(0)));
    let objects = run(lookup.clone());
    let number = PullRef::Number {
        repo: "acme/widgets",
        number: 3,
    };

    assert_eq!(
        objects
            .pull_head(Kind::GitHub, "github.com", 443, number)
            .map(|h| h.branch),
        Some("fix".to_owned())
    );
    assert!(
        objects
            .pull_head(Kind::GitHub, "elsewhere.example", 443, number)
            .is_none()
    );
    assert!(
        objects
            .pull_head(Kind::GitLab, "github.com", 443, number)
            .is_none(),
        "no GitLab repo of this run on that host"
    );
    assert!(
        objects
            .pull_head(
                Kind::GitHub,
                "github.com",
                443,
                PullRef::Node("not a node id!")
            )
            .is_none()
    );
    assert_eq!(lookup.0.load(Ordering::SeqCst), 1);
}

#[test]
fn a_lookup_that_cannot_read_a_head_makes_the_head_unknown() {
    // The default `pull_head` is an error, which the run reads as no head: update-branch refused.
    let objects = run(Answers::of(&[]));
    assert!(
        objects
            .pull_head(
                Kind::GitHub,
                "github.com",
                443,
                PullRef::Number {
                    repo: "acme/widgets",
                    number: 3
                }
            )
            .is_none()
    );
}

mod what_a_merge_reads;

/// The production [`RunObjects`] under a [`ChatPolicy`], end to end (#7526): update-branch is
/// decided by what the forge says the head is and by the record the push rule reads, with no
/// test double for either.
mod through_the_policy {
    use super::*;
    use crate::forge::proxy::{ChatPolicy, Decision, Refusal, RequestHead};

    const TIP: &str = "1111111111111111111111111111111111111111";

    /// The forge's answer to a head: by number, one pull request per entry.
    struct Heads(Vec<(u64, &'static str, &'static str)>);

    impl NodeRepos for Heads {
        fn repo_of_node(&self, _: &CredentialRequest, _: &str) -> Result<Option<Node>, String> {
            Ok(None)
        }
        fn pull_number_of_node(
            &self,
            _: &CredentialRequest,
            _: &str,
        ) -> Result<Option<u64>, String> {
            Ok(None)
        }
        fn pull_head(
            &self,
            _: &CredentialRequest,
            pull: PullRef<'_>,
        ) -> Result<Option<PullHead>, String> {
            let PullRef::Number { number, .. } = pull else {
                return Ok(None);
            };
            Ok(self
                .0
                .iter()
                .find(|(n, _, _)| *n == number)
                .map(|(_, branch, oid)| PullHead {
                    repo: "acme/widgets".to_owned(),
                    branch: (*branch).to_owned(),
                    oid: (*oid).to_owned(),
                    deletes_on_merge: None,
                    number: Some(number),
                    base_ref: Some("main".to_owned()),
                }))
        }
    }

    /// The chat made `fix` (tip [`TIP`]); the person's `develop` and the default `main` are not
    /// the chat's.
    fn decide(number: u64, heads: Vec<(u64, &'static str, &'static str)>) -> Decision {
        decide_held(number, heads, false)
    }

    /// [`decide`], where the chat holds `fix` by the person's Allow when `by_allow`.
    fn decide_held(
        number: u64,
        heads: Vec<(u64, &'static str, &'static str)>,
        by_allow: bool,
    ) -> Decision {
        let repo = AllowedRepo::new(Kind::GitHub, "github.com", 443, "Acme/Widgets", "main")
            .unwrap()
            .with_forge_id(crate::forge::proxy::ForgeRepoId::for_a_test(7));
        let objects = RunObjects::new(
            ChatId::new("run-1"),
            vec![repo.clone()],
            Arc::new(Heads(heads)),
        );
        let tips: crate::forge::proxy::TipSource = Arc::new(move |_host, _repo_id, branch| {
            (branch == "fix").then(|| crate::forge::createdbranches::OwnedTip {
                tip: TIP.to_owned(),
                fast_forward_only: by_allow,
                given: false,
            })
        });
        let policy = ChatPolicy::new(vec![repo]).with_tips(tips);
        let head = RequestHead::new(
            "PUT",
            "api.github.com",
            443,
            &format!("/repos/acme/widgets/pulls/{number}/update-branch"),
        );
        policy.decide(&head, b"", &objects)
    }

    #[test]
    fn update_branch_is_decided_by_the_forges_head_and_the_chats_own_record() {
        let heads = || {
            vec![
                (1, "fix", TIP),
                (2, "develop", TIP),
                (3, "main", TIP),
                (4, "fix", "2222222222222222222222222222222222222222"),
            ]
        };
        assert!(
            matches!(decide(1, heads()), Decision::Allow(_)),
            "the chat's own branch"
        );
        for (number, why) in [
            (2, "a branch the chat did not make"),
            (3, "the default branch"),
            (4, "a branch that moved since the chat pushed it"),
            (5, "a pull request the forge does not know"),
        ] {
            assert!(
                matches!(
                    decide(number, heads()),
                    Decision::Refuse(Refusal::ProtectedPullHead)
                ),
                "{why}"
            );
        }
    }

    #[test]
    fn update_branch_does_not_write_a_head_the_chat_holds_by_the_persons_allow() {
        // A rebase through the forge would replace the branch's history, and the route cannot
        // read the commits the forge would write (#7841): the chat updates it locally and pushes.
        assert!(
            matches!(
                decide_held(1, vec![(1, "fix", TIP)], true),
                Decision::Refuse(Refusal::ProtectedPullHead)
            ),
            "held by Allow"
        );
        assert!(matches!(
            decide_held(1, vec![(1, "fix", TIP)], false),
            Decision::Allow(_)
        ));
    }
}

#[test]
fn an_issue_named_by_its_numeric_id_is_asked_about_in_the_form_the_route_sends() {
    // `05:Issue<id>` in base64 (#8022): the forge route places a REST body's issue id this way,
    // padded or not.
    let lookup = Answers::of(&[
        ("MDU6SXNzdWU2NjYxODE5MDcy", Ok(Some("acme/widgets"))),
        ("MDU6SXNzdWUxMg==", Ok(Some("someone/else"))),
    ]);
    let objects = run(lookup.clone());

    assert_eq!(
        objects
            .repo_of(Kind::GitHub, "github.com", 443, "MDU6SXNzdWU2NjYxODE5MDcy")
            .map(|node| node.repo)
            .as_deref(),
        Some("acme/widgets")
    );
    assert_eq!(
        objects
            .repo_of(Kind::GitHub, "github.com", 443, "MDU6SXNzdWUxMg==")
            .map(|node| node.repo)
            .as_deref(),
        Some("someone/else")
    );
    assert_eq!(lookup.asked.load(Ordering::SeqCst), 2);
}

/// #8360: `gh issue create`, `gh pr create` and `gh pr edit` name a milestone by its node id
/// (`milestoneId`), so the lookup asks the forge which repo a milestone is in, as it does for a
/// pull request and an issue, and reads the answer the same way.
#[test]
fn a_milestone_is_asked_for_and_placed_in_the_repo_the_forge_names() {
    assert!(
        QUERY.contains("... on Milestone { repository { nameWithOwner } }"),
        "{QUERY}"
    );
    let milestone = r#"{"data":{"node":{"__typename":"Milestone","repository":{"nameWithOwner":"Acme/Widgets"}}}}"#;
    assert_eq!(
        node_in(milestone),
        Ok(Some(Node::new("acme/widgets", "Milestone")))
    );
}

#[test]
fn a_branchs_tip_is_the_oid_the_forge_names_and_an_unknown_branch_has_none() {
    let tip = "a".repeat(40);
    let named = serde_json::json!({"data": {"repository": {"ref": {"target": {"oid": tip}}}}});
    assert_eq!(tip_in(&named.to_string()), Ok(Some(tip)));
    for none in [
        serde_json::json!({"data": {"repository": {"ref": null}}}),
        serde_json::json!({"data": {"repository": null}}),
        serde_json::json!({"data": {"repository": {"ref": {"target": {"oid": "not-a-sha"}}}}}),
    ] {
        assert_eq!(tip_in(&none.to_string()), Ok(None), "{none}");
    }
    assert!(tip_in("not json").is_err());
}

#[test]
fn a_run_cannot_say_a_branchs_tip_where_its_lookup_cannot_read_one() {
    // `Answers` reads node ids only: the default refuses, so the tip is unknown and the core
    // refuses the dispatch.
    let objects = run(Answers::of(&[]));
    assert_eq!(
        objects.branch_tip(Kind::GitHub, "github.com", 443, "acme/widgets", "fix"),
        None
    );
    assert_eq!(
        objects.branch_tip(Kind::GitLab, "github.com", 443, "acme/widgets", "fix"),
        None
    );
}

#[test]
fn the_forges_own_lookup_asks_for_a_pull_requests_number_and_says_when_it_could_not() {
    // #8647: the route's lookup once answered every number with the trait's "no pull request",
    // so a held GraphQL merge named nothing and nobody was asked. With no sign-in to ask with,
    // the lookup must say it could not ask.
    struct NoSignIn;
    impl CredentialSource for NoSignIn {
        fn credential_for(&self, _: &CredentialRequest) -> Result<Credential, CredentialError> {
            Err(CredentialError::Unavailable)
        }
    }
    let lookup: Arc<dyn NodeRepos> = Arc::new(ForgeLookup::new(Arc::new(NoSignIn)));
    let request = CredentialRequest {
        kind: Kind::GitHub,
        host: "github.com".to_owned(),
        port: 443,
        repo_id: None,
        chat: ChatId::new("run-1"),
        repo: "acme/widgets".to_owned(),
    };
    let answer = lookup.pull_number_of_node(&request, "PR_kwDOAbCdEf");
    assert!(answer.is_err(), "{answer:?}");
}

#[test]
fn a_pull_requests_number_is_read_from_its_node_and_nothing_else_is_one() {
    // #8685: every stub answered `Ok(None)`, so nothing showed that a number is ever read.
    assert_eq!(number_in(r#"{"data":{"node":{"number":7}}}"#), Ok(Some(7)));
    assert_eq!(
        number_in(r#"{"data":{"node":null}}"#),
        Ok(None),
        "no such node"
    );
    assert_eq!(
        number_in(r#"{"data":{"node":{}}}"#),
        Ok(None),
        "not a pull request"
    );
    assert_eq!(number_in(r#"{"data":{"node":{"number":0}}}"#), Ok(None));
    assert!(number_in("<html>").is_err());
}

/// The forge's answers by node id: its repo, and its number as a pull request.
struct Pulls {
    repo: Result<Option<&'static str>, &'static str>,
    typename: &'static str,
    number: Result<Option<u64>, &'static str>,
}

impl NodeRepos for Pulls {
    fn repo_of_node(&self, _: &CredentialRequest, _: &str) -> Result<Option<Node>, String> {
        self.repo
            .map(|r| r.map(|repo| Node::new(repo, self.typename)))
            .map_err(str::to_owned)
    }

    fn pull_number_of_node(&self, _: &CredentialRequest, _: &str) -> Result<Option<u64>, String> {
        self.number.map_err(str::to_owned)
    }
}

fn pull_of(
    repo: Result<Option<&'static str>, &'static str>,
    number: Result<Option<u64>, &'static str>,
) -> Result<Option<(String, u64)>, Unanswered> {
    run(Arc::new(Pulls {
        repo,
        typename: "PullRequest",
        number,
    }))
    .pull_of(Kind::GitHub, "github.com", 443, "PR_kwDOA")
}

#[test]
fn a_node_of_another_type_is_no_pull_request_and_its_number_is_not_asked() {
    // #9100: the forge says what the node is in the answer that places it, so an issue of the
    // chat's own repo is not read as a pull request, and costs no second read.
    let objects = run(Arc::new(Pulls {
        repo: Ok(Some("acme/widgets")),
        typename: "Issue",
        number: Err("not asked"),
    }));
    assert_eq!(
        objects.pull_of(Kind::GitHub, "github.com", 443, "I_kwDOA"),
        Ok(None)
    );
}

#[test]
fn a_pull_request_the_forge_numbers_is_its_repo_and_number() {
    assert_eq!(
        pull_of(Ok(Some("acme/widgets")), Ok(Some(7))),
        Ok(Some(("acme/widgets".to_owned(), 7)))
    );
}

#[test]
fn a_node_that_is_no_pull_request_or_in_no_repo_is_none() {
    assert_eq!(pull_of(Ok(Some("acme/widgets")), Ok(None)), Ok(None));
    assert_eq!(pull_of(Ok(None), Ok(Some(7))), Ok(None));
}

#[test]
fn a_forge_that_does_not_answer_either_read_is_unanswered_not_no_pull_request() {
    // #8685: the chat was told purlis could not read the document, where the forge had not
    // answered; it should be told to try again.
    assert_eq!(
        pull_of(Ok(Some("acme/widgets")), Err("timed out")),
        Err(Unanswered)
    );
    assert_eq!(pull_of(Err("timed out"), Ok(Some(7))), Err(Unanswered));
}

/// **A `401` the proxy hears reaches the source it shares** (#8025): the app's proxy reads its
/// credential through [`Shared`], so a wrapper that kept the trait's own answer would tell every
/// chat it has no sign-in where its token only needed renewing.
#[test]
fn a_shared_credential_source_hears_of_a_refused_credential_as_the_one_it_shares() {
    #[derive(Default)]
    struct Renews(Mutex<Vec<Vec<u8>>>);
    impl CredentialSource for Renews {
        fn credential_for(&self, _: &CredentialRequest) -> Result<Credential, CredentialError> {
            Err(CredentialError::Unavailable)
        }
        fn refused(&self, _: &CredentialRequest, refused: &[u8]) -> CredentialRefused {
            self.0.lock().unwrap().push(refused.to_vec());
            CredentialRefused::Renewed
        }
    }

    let source = Arc::new(Renews::default());
    let request = CredentialRequest {
        kind: Kind::GitHub,
        host: "github.com".to_owned(),
        port: 443,
        repo_id: None,
        chat: ChatId::new("run-1"),
        repo: "acme/widgets".to_owned(),
    };
    assert_eq!(
        Shared(source.clone()).refused(&request, b"the-refused-one"),
        CredentialRefused::Renewed
    );
    assert_eq!(*source.0.lock().unwrap(), [b"the-refused-one".to_vec()]);
}

/// **J1's stand-in asks the fake forge what this module asks GitHub** (#8834): core's
/// `tests/support/gh_route.rs` cannot reach these queries, so its `FakeObjects` copies them by
/// hand, and this holds the copy to the source. A query changed here and not there fails.
#[test]
fn j1s_fake_objects_sends_the_queries_this_lookup_sends() {
    let route = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/support/gh_route.rs");
    let source = std::fs::read_to_string(&route).expect("gh_route.rs is read");
    // As the compiler reads its literals: a `\` at a line's end drops the line break and the
    // next line's indent, and a `format!` writes `{{` as `{`. Whitespace is then one space.
    let mut joined = String::new();
    let mut rest = source.as_str();
    while let Some(at) = rest.find("\\\n") {
        joined.push_str(&rest[..at]);
        rest = rest[at + 2..].trim_start();
    }
    joined.push_str(rest);
    let read = joined.replace("{{", "{").replace("}}", "}");
    let read = read.split_whitespace().collect::<Vec<_>>().join(" ");
    let by_number = head_by_number(7).replace("(number: 7)", "(number: {number})");
    for (name, query) in [
        ("QUERY", QUERY),
        ("NUMBER_QUERY", NUMBER_QUERY),
        ("HEAD_BY_NODE", HEAD_BY_NODE),
        ("BRANCH_TIP", BRANCH_TIP),
        ("head_by_number", by_number.as_str()),
    ] {
        let query = query.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(
            read.contains(&format!("\"{query}\"")),
            "{} does not send {name} as this module does: {query}",
            route.display()
        );
    }
}

/// A GitHub Enterprise Server whose answers depend on the port it is asked on: on `:443` the id
/// is a pull request of `acme/widgets` and `fix` is at [`HEAD`]; the server on `:8443`, a forge
/// of its own, knows neither.
struct ByPort(AtomicUsize);

impl NodeRepos for ByPort {
    fn repo_of_node(&self, request: &CredentialRequest, _: &str) -> Result<Option<Node>, String> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok((request.port == 443).then(|| Node::new("acme/widgets", "PullRequest")))
    }

    fn pull_number_of_node(
        &self,
        request: &CredentialRequest,
        _: &str,
    ) -> Result<Option<u64>, String> {
        Ok((request.port == 443).then_some(5))
    }

    fn pull_head(
        &self,
        request: &CredentialRequest,
        _: PullRef<'_>,
    ) -> Result<Option<PullHead>, String> {
        Ok((request.port == 443).then(|| PullHead {
            repo: "acme/widgets".to_owned(),
            branch: "fix".to_owned(),
            oid: HEAD.to_owned(),
            deletes_on_merge: Some(false),
            number: Some(5),
            base_ref: Some("main".to_owned()),
        }))
    }

    fn branch_tip(
        &self,
        request: &CredentialRequest,
        _: &str,
        _: &str,
    ) -> Result<Option<String>, String> {
        Ok((request.port == 443).then(|| HEAD.to_owned()))
    }
}

/// The same repo path recorded on two forges of one hostname, at `:443` and at `:8443`.
fn run_on_two_ports(lookup: Arc<ByPort>) -> RunObjects {
    let on = |port| {
        AllowedRepo::new(
            Kind::GitHub,
            "ghes.example.com",
            port,
            "acme/widgets",
            "main",
        )
        .unwrap()
    };
    RunObjects::new(ChatId::new("run-1"), vec![on(443), on(8443)], lookup)
}

#[test]
fn a_forge_on_another_port_of_the_same_host_never_answers_for_this_one() {
    let lookup = Arc::new(ByPort(AtomicUsize::new(0)));
    let objects = run_on_two_ports(lookup.clone());
    let number = PullRef::Number {
        repo: "acme/widgets",
        number: 5,
    };
    // Asked on :443 first, so a cache keyed by host alone would hand its answer to :8443.
    assert!(
        objects
            .repo_of(Kind::GitHub, "ghes.example.com", 443, "PR_kwDOA")
            .is_some()
    );
    assert_eq!(
        objects.repo_of(Kind::GitHub, "ghes.example.com", 8443, "PR_kwDOA"),
        None
    );
    assert_eq!(
        lookup.0.load(Ordering::SeqCst),
        2,
        "each forge is asked once"
    );
    assert_eq!(
        objects.pull_of(Kind::GitHub, "ghes.example.com", 8443, "PR_kwDOA"),
        Ok(None)
    );
    assert!(
        objects
            .pull_head(Kind::GitHub, "ghes.example.com", 443, number)
            .is_some()
    );
    assert_eq!(
        objects.pull_head(Kind::GitHub, "ghes.example.com", 8443, number),
        None
    );
    assert_eq!(
        objects.branch_tip(Kind::GitHub, "ghes.example.com", 443, "acme/widgets", "fix"),
        Some(HEAD.to_owned())
    );
    assert_eq!(
        objects.branch_tip(
            Kind::GitHub,
            "ghes.example.com",
            8443,
            "acme/widgets",
            "fix"
        ),
        None
    );
    // A port the run records no repo on is nobody's to ask.
    assert_eq!(
        objects.repo_of(Kind::GitHub, "ghes.example.com", 9443, "PR_kwDOA"),
        None
    );
    assert_eq!(lookup.0.load(Ordering::SeqCst), 2);
}

/// #10670: a request from a fork's branch of the same name is not the branch's own, and a page full
/// of those does not say that it has none.
#[test]
fn only_a_request_from_the_repos_own_branch_is_an_open_request_of_it() {
    let github =
        |repo: &str| serde_json::json!({"head": {"ref": "topic", "repo": {"full_name": repo}}});
    let gitlab = |from: u64| {
        serde_json::json!({"source_branch": "topic", "source_project_id": from,
            "target_project_id": 42})
    };
    let read = |listed: Vec<serde_json::Value>| {
        let listed = serde_json::Value::from(listed).to_string();
        open_request_in(&listed, "acme/app", "topic")
    };
    assert_eq!(read(vec![]), Ok(false));
    assert_eq!(read(vec![github("fork/app")]), Ok(false));
    assert_eq!(read(vec![github("fork/app"), github("Acme/App")]), Ok(true));
    assert_eq!(read(vec![gitlab(7)]), Ok(false));
    assert_eq!(read(vec![gitlab(7), gitlab(42)]), Ok(true));
    assert!(read(vec![github("fork/app"); A_PAGE]).is_err());
    assert!(open_request_in(r#"{"message":"no"}"#, "acme/app", "topic").is_err());
}
