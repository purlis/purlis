// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The lookup on GitLab** (G9b-B, part of #7795): rows 16, 26, 35, 36 and 64 of
//! `docs/research/forge-route-gitlab-gaps.md`, each through the proxy as a chat's `glab` would
//! send it, with this module's [`RunObjects`] where the forge's lookup is, and each beside its
//! fail-closed cases: a forge that did not answer, an object GitLab does not know (its 404), and
//! an object of another project.

use super::*;
use purlis_core::enforcement::Mode;
use purlis_core::forge::mergestance::PolicyMergeStance;
use purlis_core::forge::proxy::{
    ForgeProxy, ForgeRepoId, Inbound, Kind, Outcome, Refusal, RequestHead, TokenKind,
};
use purlis_core::secrets::keyring::Secret;
use std::sync::atomic::{AtomicUsize, Ordering};

/// The chat's one recorded project.
const MINE: &str = "group/sub/proj";

/// Its forge id, which a REST path names it by.
const PROJECT_ID: u64 = 42;

/// The tip the forge says a branch is at.
const TIP: &str = "0123456789abcdef0123456789abcdef01234567";

/// What the forge answers for an object or a branch: the project it is in, `Ok(None)` for one
/// it does not know (its 404), or an error for a forge that did not answer.
type Answer = Result<Option<&'static str>, &'static str>;

/// A GitLab that knows the objects and branches it is given, and counts what it is asked.
struct GitLab {
    objects: HashMap<&'static str, Answer>,
    /// A milestone is asked per project (REST names it by project): `(project, id)`.
    milestones: HashMap<(&'static str, &'static str), Answer>,
    tips: HashMap<&'static str, Result<Option<&'static str>, &'static str>>,
    asked: AtomicUsize,
}

impl GitLab {
    fn new() -> Self {
        let objects = [
            ("gid://gitlab/MergeRequest/1", Ok(Some(MINE))),
            ("gid://gitlab/Issue/3", Ok(Some(MINE))),
            ("gid://gitlab/Note/2", Ok(Some(MINE))),
            ("gid://gitlab/DiffNote/4", Ok(Some(MINE))),
            ("gid://gitlab/MergeRequest/90", Ok(Some("someone/else"))),
            ("gid://gitlab/Note/91", Ok(Some("someone/else"))),
            ("gid://gitlab/Issue/92", Ok(Some("someone/else"))),
            ("gid://gitlab/Note/404", Ok(None)),
            ("gid://gitlab/MergeRequest/404", Ok(None)),
            ("gid://gitlab/Note/500", Err("502 Bad Gateway")),
            ("gid://gitlab/MergeRequest/500", Err("timed out")),
        ];
        let milestones = [
            ((MINE, "gid://gitlab/Milestone/5"), Ok(Some(MINE))),
            ((MINE, "gid://gitlab/Milestone/95"), Ok(None)),
            ((MINE, "gid://gitlab/Milestone/500"), Err("timed out")),
        ];
        let tips = [
            ("work", Ok(Some(TIP))),
            (
                "moved",
                Ok(Some("ffffffffffffffffffffffffffffffffffffffff")),
            ),
            ("gone", Ok(None)),
            ("down", Err("timed out")),
        ];
        Self {
            objects: objects.into_iter().collect(),
            milestones: milestones.into_iter().collect(),
            tips: tips.into_iter().collect(),
            asked: AtomicUsize::new(0),
        }
    }
}

/// The type GitLab's GraphQL gives the node a global id names: a diff note is a `Note`.
fn typename_of(id: &str) -> &'static str {
    let kind = id
        .strip_prefix("gid://gitlab/")
        .and_then(|rest| rest.split_once('/'))
        .map(|(kind, _)| kind);
    match kind {
        Some("MergeRequest") => "MergeRequest",
        Some("Issue") => "Issue",
        Some("Milestone") => "Milestone",
        Some("Discussion") => "Discussion",
        _ => "Note",
    }
}

impl NodeRepos for GitLab {
    fn repo_of_node(&self, request: &CredentialRequest, id: &str) -> Result<Option<Node>, String> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        let answer = if typename_of(id) == "Milestone" {
            self.milestones
                .iter()
                .find(|((project, m), _)| *project == request.repo && *m == id)
                .map(|(_, answer)| *answer)
        } else {
            self.objects.get(id).copied()
        };
        match answer {
            Some(Ok(repo)) => Ok(repo.map(|repo| Node::new(repo, typename_of(id)))),
            Some(Err(why)) => Err(why.to_owned()),
            None => Ok(None),
        }
    }

    fn pull_number_of_node(&self, _: &CredentialRequest, _: &str) -> Result<Option<u64>, String> {
        Ok(None)
    }

    fn branch_tip(
        &self,
        request: &CredentialRequest,
        repo: &str,
        branch: &str,
    ) -> Result<Option<String>, String> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        assert_eq!(request.kind, Kind::GitLab);
        assert_eq!(repo, MINE);
        match self.tips.get(branch) {
            Some(Ok(tip)) => Ok(tip.map(str::to_owned)),
            Some(Err(why)) => Err((*why).to_owned()),
            None => Ok(None),
        }
    }
}

fn recorded() -> AllowedRepo {
    AllowedRepo::new(Kind::GitLab, "gitlab.com", 443, MINE, "main")
        .unwrap()
        .with_forge_id(ForgeRepoId::for_a_test(PROJECT_ID))
}

fn run_on_gitlab(lookup: Arc<GitLab>) -> RunObjects {
    RunObjects::new(ChatId::new("run-1"), vec![recorded()], lookup)
}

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

/// What the proxy does with `body` sent to `target` on gitlab.com by a chat whose one recorded
/// project is [`MINE`], under enforce, where [`GitLab`] is the forge, and where the chat holds
/// branch `work` at [`TIP`] in a branch folder of its own (#8356). Also how often the forge was
/// asked.
fn sent(target: &str, body: &serde_json::Value) -> (Outcome, usize) {
    let lookup = Arc::new(GitLab::new());
    let objects = run_on_gitlab(lookup.clone());
    let proxy = ForgeProxy::new(Box::new(Person), Box::new(objects))
        .with_merge_stance(Arc::new(PolicyMergeStance::reading(
            || Mode::Enforce,
            |_, _| {},
        )))
        .with_held_heads(Arc::new(|host, repo_id, branch, oid| {
            host == "gitlab.com" && repo_id == PROJECT_ID && branch == "work" && oid == TIP
        }));
    let chat = ChatId::new("run-1");
    let sentinel = proxy.enrol(&chat, vec![recorded()]);
    let body = serde_json::to_vec(body).unwrap();
    let head = RequestHead::new("POST", "gitlab.com", 443, target);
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

/// `document` sent to GitLab's GraphQL.
fn graphql(document: &str) -> Outcome {
    sent("/api/graphql", &serde_json::json!({ "query": document })).0
}

fn forwarded(out: &Outcome) -> bool {
    matches!(out, Outcome::Forward(_))
}

// ---- row 16: a merge request opened from a branch the person pushed for the chat ----

/// `glab mr create` from a branch the chat holds in a branch folder of its own, which nothing
/// the chat pushed recorded: the forge's tip of `branch`.
fn opened_from(branch: &str) -> (Outcome, usize) {
    sent(
        &format!("/api/v4/projects/{PROJECT_ID}/merge_requests"),
        &serde_json::json!({ "source_branch": branch, "target_branch": "main", "title": "t" }),
    )
}

#[test]
fn row_16_a_merge_request_opens_from_a_branch_the_chat_holds_at_gitlabs_tip() {
    let (out, asked) = opened_from("work");
    assert!(forwarded(&out), "{out:?}");
    assert_eq!(asked, 1, "the tip is read once");
}

#[test]
fn row_16_fails_closed_where_gitlab_says_another_tip_no_branch_or_nothing() {
    for branch in ["moved", "gone", "down"] {
        let (out, _) = opened_from(branch);
        assert!(
            matches!(out, Outcome::Refused(Refusal::UnownedPullHead)),
            "{branch}: {out:?}"
        );
    }
}

#[test]
fn a_gitlab_tip_is_asked_only_on_a_host_the_run_has_a_project_on() {
    let lookup = Arc::new(GitLab::new());
    let objects = run_on_gitlab(lookup.clone());
    assert_eq!(
        objects.branch_tip(Kind::GitLab, "gitlab.com", MINE, "work"),
        Some(TIP.to_owned())
    );
    assert_eq!(
        objects.branch_tip(Kind::GitLab, "gitlab.example.com", MINE, "work"),
        None
    );
    assert_eq!(
        objects.branch_tip(Kind::GitHub, "gitlab.com", MINE, "work"),
        None
    );
    assert_eq!(lookup.asked.load(Ordering::SeqCst), 1);
}

// ---- row 36: a comment or thread named by GraphQL id ----

#[test]
fn row_36_a_note_on_a_merge_request_or_an_issue_of_the_project_is_carried() {
    for id in ["gid://gitlab/MergeRequest/1", "gid://gitlab/Issue/3"] {
        let out = graphql(&format!(
            "mutation{{ createNote(input:{{noteableId:\"{id}\", body:\"x\"}}){{ errors }} }}"
        ));
        assert!(forwarded(&out), "{id}: {out:?}");
    }
    for id in ["gid://gitlab/Note/2", "gid://gitlab/DiffNote/4"] {
        let out = graphql(&format!(
            "mutation{{ updateNote(input:{{id:\"{id}\", body:\"y\"}}){{ errors }} }}"
        ));
        assert!(forwarded(&out), "{id}: {out:?}");
    }
}

#[test]
fn row_36_fails_closed_on_another_projects_object_one_gitlab_does_not_know_and_no_answer() {
    for id in [
        "gid://gitlab/MergeRequest/90",
        "gid://gitlab/MergeRequest/404",
        "gid://gitlab/MergeRequest/500",
    ] {
        let out = graphql(&format!(
            "mutation{{ createNote(input:{{noteableId:\"{id}\", body:\"x\"}}){{ errors }} }}"
        ));
        assert!(
            matches!(out, Outcome::Refused(Refusal::GraphqlOtherRepo)),
            "{id}: {out:?}"
        );
    }
    for id in [
        "gid://gitlab/Note/91",
        "gid://gitlab/Note/404",
        "gid://gitlab/Note/500",
    ] {
        let out = graphql(&format!(
            "mutation{{ updateNote(input:{{id:\"{id}\", body:\"y\"}}){{ errors }} }}"
        ));
        assert!(
            matches!(out, Outcome::Refused(Refusal::GraphqlOtherRepo)),
            "{id}: {out:?}"
        );
    }
}

#[test]
fn row_36_an_object_of_the_project_given_where_another_type_is_taken_is_refused() {
    // A note is no noteable, and a merge request is no note.
    let out = graphql(
        "mutation{ createNote(input:{noteableId:\"gid://gitlab/Note/2\", body:\"x\"}){ errors } }",
    );
    assert!(
        matches!(out, Outcome::Refused(Refusal::GraphqlOtherRepo)),
        "{out:?}"
    );
    let out = graphql(
        "mutation{ updateNote(input:{id:\"gid://gitlab/MergeRequest/1\", body:\"y\"}){ errors } }",
    );
    assert!(
        matches!(out, Outcome::Refused(Refusal::GraphqlOtherRepo)),
        "{out:?}"
    );
}

// ---- row 26: a thread resolved by GraphQL ----

/// GitLab's GraphQL has no root that reads a discussion by its id, so the lookup cannot place
/// one and `discussionToggleResolve` stays refused; REST's discussion `PUT`, which names the
/// project, carries it (row 26's other half).
#[test]
fn row_26_a_discussion_by_graphql_id_is_not_placed_and_stays_refused() {
    let out = graphql(
        "mutation{ discussionToggleResolve(input:{id:\"gid://gitlab/Discussion/0123456789abcdef0123456789abcdef01234567\", resolve:true}){ errors } }",
    );
    assert!(
        matches!(out, Outcome::Refused(Refusal::GraphqlOtherRepo)),
        "{out:?}"
    );
}

// ---- row 35: a milestone named by GraphQL id ----

fn issue_with_milestone(milestone: &str) -> Outcome {
    graphql(&format!(
        "mutation{{ createIssue(input:{{projectPath:\"{MINE}\", title:\"t\", milestoneId:\"{milestone}\"}}){{ errors }} }}"
    ))
}

#[test]
fn row_35_a_milestone_of_the_project_is_carried() {
    let out = issue_with_milestone("gid://gitlab/Milestone/5");
    assert!(forwarded(&out), "{out:?}");
}

#[test]
fn row_35_fails_closed_on_a_milestone_of_no_project_of_the_chats_and_on_no_answer() {
    for id in ["gid://gitlab/Milestone/95", "gid://gitlab/Milestone/500"] {
        let out = issue_with_milestone(id);
        assert!(
            matches!(out, Outcome::Refused(Refusal::MilestoneNotCarried)),
            "{id}: {out:?}"
        );
    }
}

// ---- row 64: a read by global id ----

#[test]
fn row_64_an_object_of_the_project_is_read_by_its_global_id() {
    for document in [
        "{ mergeRequest(id: \"gid://gitlab/MergeRequest/1\") { title sourceBranch } }",
        "{ issue(id: \"gid://gitlab/Issue/3\") { title state } }",
        "{ note(id: \"gid://gitlab/Note/2\") { body author { username } } }",
    ] {
        let out = graphql(document);
        assert!(forwarded(&out), "{document}: {out:?}");
    }
}

#[test]
fn row_64_fails_closed_on_another_projects_object_an_unknown_one_a_wrong_type_and_no_answer() {
    for document in [
        "{ mergeRequest(id: \"gid://gitlab/MergeRequest/90\") { title } }",
        "{ issue(id: \"gid://gitlab/Issue/92\") { title } }",
        "{ note(id: \"gid://gitlab/Note/404\") { body } }",
        "{ note(id: \"gid://gitlab/Note/500\") { body } }",
        "{ issue(id: \"gid://gitlab/MergeRequest/1\") { title } }",
        "{ mergeRequest(id: \"gid://gitlab/MergeRequest/1\", extra: 1) { title } }",
    ] {
        let out = graphql(document);
        assert!(!forwarded(&out), "{document}: {out:?}");
    }
}

// ---- the run's lookup ----

#[test]
fn a_gitlab_id_is_placed_only_in_gitlabs_own_form_and_only_on_a_host_the_run_has() {
    let lookup = Arc::new(GitLab::new());
    let objects = run_on_gitlab(lookup.clone());
    assert_eq!(
        objects.repo_of(Kind::GitLab, "gitlab.com", "gid://gitlab/Note/2"),
        Some(Node::new(MINE, "Note"))
    );
    assert_eq!(lookup.asked.load(Ordering::SeqCst), 1);
    for id in [
        "",
        "PR_kwDOA",
        "gid://gitlab/Note/",
        "gid://gitlab/Note/0",
        "gid://gitlab/Note/2/3",
        "gid://gitlab/Note/+2",
        "gid://gitlab/Note/2 ",
        "gid://gitlab/User/2",
        "gid://gitlab/Project/2",
        "gid://other/Note/2",
    ] {
        assert_eq!(
            objects.repo_of(Kind::GitLab, "gitlab.com", id),
            None,
            "{id}"
        );
    }
    assert_eq!(
        objects.repo_of(Kind::GitLab, "gitlab.example.com", "gid://gitlab/Note/2"),
        None
    );
    assert_eq!(
        objects.repo_of(Kind::GitHub, "gitlab.com", "gid://gitlab/Note/2"),
        None
    );
    assert_eq!(
        lookup.asked.load(Ordering::SeqCst),
        1,
        "none of those is asked"
    );
}

// ---- GitLab's answers, as the forge's own lookup reads them ----

#[test]
fn gitlabs_answer_by_global_id_names_the_project_and_type_and_nothing_else_does() {
    let mr = r#"{"data":{"mergeRequest":{"__typename":"MergeRequest","project":{"fullPath":"Group/Sub/Proj"}}}}"#;
    assert_eq!(
        gitlab_node_in(mr, GitLabObject::MergeRequest),
        Ok(Some(Node::new(MINE, "MergeRequest")))
    );
    let note = r#"{"data":{"note":{"__typename":"Note","project":{"fullPath":"group/sub/proj"}}}}"#;
    assert_eq!(
        gitlab_node_in(note, GitLabObject::Note),
        Ok(Some(Node::new(MINE, "Note")))
    );
    let issue = r##"{"data":{"issue":{"__typename":"Issue","reference":"group/sub/proj#12"}}}"##;
    assert_eq!(
        gitlab_node_in(issue, GitLabObject::Issue),
        Ok(Some(Node::new(MINE, "Issue")))
    );
    // GitLab's 404 of a read by id: no object, no errors.
    assert_eq!(
        gitlab_node_in(r#"{"data":{"note":null}}"#, GitLabObject::Note),
        Ok(None)
    );
    // A note in no project (a snippet's), an issue whose reference is not a full one.
    let nowhere = r#"{"data":{"note":{"__typename":"Note","project":null}}}"#;
    assert_eq!(gitlab_node_in(nowhere, GitLabObject::Note), Ok(None));
    let short = r##"{"data":{"issue":{"__typename":"Issue","reference":"#12"}}}"##;
    assert!(gitlab_node_in(short, GitLabObject::Issue).is_err());
    let odd = r#"{"data":{"issue":{"__typename":"Issue","reference":"group/proj!12"}}}"#;
    assert_eq!(gitlab_node_in(odd, GitLabObject::Issue), Ok(None));
    // Another type than the one asked for is no answer.
    let other =
        r#"{"data":{"note":{"__typename":"Discussion","project":{"fullPath":"group/proj"}}}}"#;
    assert_eq!(gitlab_node_in(other, GitLabObject::Note), Ok(None));
    // Errors and no object, no type, a path that is not one, not JSON: unanswered.
    let errors = r#"{"errors":[{"message":"Field 'note' doesn't exist"}],"data":null}"#;
    assert!(gitlab_node_in(errors, GitLabObject::Note).is_err());
    let untyped = r#"{"data":{"note":{"project":{"fullPath":"group/proj"}}}}"#;
    assert!(gitlab_node_in(untyped, GitLabObject::Note).is_err());
    let lone = r#"{"data":{"note":{"__typename":"Note","project":{"fullPath":"proj"}}}}"#;
    assert!(gitlab_node_in(lone, GitLabObject::Note).is_err());
    let dots = r#"{"data":{"note":{"__typename":"Note","project":{"fullPath":"../proj"}}}}"#;
    assert!(gitlab_node_in(dots, GitLabObject::Note).is_err());
    assert!(gitlab_node_in("<html>", GitLabObject::Note).is_err());
}

#[test]
fn a_gitlab_milestone_is_the_projects_only_where_gitlab_answers_it_with_its_project() {
    assert_eq!(
        gitlab_milestone_in(r#"{"id":5,"iid":1,"project_id":42}"#, 5),
        Ok(true)
    );
    // A group's milestone, another milestone, not JSON.
    assert_eq!(
        gitlab_milestone_in(r#"{"id":5,"iid":1,"group_id":7}"#, 5),
        Ok(false)
    );
    assert_eq!(
        gitlab_milestone_in(r#"{"id":6,"iid":1,"project_id":42}"#, 5),
        Ok(false)
    );
    assert!(gitlab_milestone_in("<html>", 5).is_err());
}

#[test]
fn a_gitlab_branchs_tip_is_the_commit_gitlab_names_for_that_very_branch() {
    let work = format!(r#"{{"name":"work","commit":{{"id":"{TIP}"}}}}"#);
    assert_eq!(gitlab_tip_in(&work, "work"), Ok(Some(TIP.to_owned())));
    assert_eq!(gitlab_tip_in(&work, "Work"), Ok(None), "another name");
    let short = r#"{"name":"work","commit":{"id":"0123abc"}}"#;
    assert_eq!(gitlab_tip_in(short, "work"), Ok(None));
    assert!(gitlab_tip_in("<html>", "work").is_err());
}

#[test]
fn a_gitlab_path_segment_is_sent_percent_encoded() {
    assert_eq!(quote("group/sub/proj"), "group%2Fsub%2Fproj");
    assert_eq!(quote("fix/a b"), "fix%2Fa%20b");
}

#[test]
fn the_forges_own_lookup_on_gitlab_says_when_it_could_not_ask() {
    struct NoSignIn;
    impl CredentialSource for NoSignIn {
        fn credential_for(&self, _: &CredentialRequest) -> Result<Credential, CredentialError> {
            Err(CredentialError::Unavailable)
        }
    }
    let lookup = ForgeLookup::new(Arc::new(NoSignIn));
    let request = CredentialRequest {
        kind: Kind::GitLab,
        host: "gitlab.com".to_owned(),
        port: 443,
        repo_id: Some(PROJECT_ID),
        chat: ChatId::new("run-1"),
        repo: MINE.to_owned(),
    };
    for id in [
        "gid://gitlab/MergeRequest/1",
        "gid://gitlab/Issue/3",
        "gid://gitlab/Note/2",
        "gid://gitlab/Milestone/5",
    ] {
        assert!(lookup.repo_of_node(&request, id).is_err(), "{id}");
    }
    assert!(lookup.branch_tip(&request, MINE, "work").is_err());
    // An id the lookup does not place is not asked about at all.
    assert_eq!(
        lookup.repo_of_node(&request, "gid://gitlab/Discussion/1"),
        Ok(None)
    );
}
