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
    ForgeProxy, ForgeRepoId, Inbound, Kind, Outcome, Refusal, RequestHead, RetryRef, TokenKind,
};
use purlis_core::secrets::keyring::Secret;
use std::sync::atomic::{AtomicUsize, Ordering};

/// The chat's one recorded project.
const MINE: &str = "group/sub/proj";

/// Its forge id, which a REST path names it by.
const PROJECT_ID: u64 = 42;

/// A second recorded project, on the same forge, and its forge id.
const THEIRS: &str = "group/theirs";
const THEIRS_ID: u64 = 43;

/// The port of a second GitLab on the same hostname: a forge of its own, whose ids and branches
/// are not the first one's.
const OTHER_PORT: u16 = 8443;

/// The tip the forge says a branch is at.
const TIP: &str = "0123456789abcdef0123456789abcdef01234567";

/// Another tip of the same branch.
const MOVED: &str = "ffffffffffffffffffffffffffffffffffffffff";

/// What the forge answers for an object or a branch: the project it is in, `Ok(None)` for one
/// it does not know (its 404), or an error for a forge that did not answer.
type Answer = Result<Option<&'static str>, &'static str>;

/// A GitLab that knows the objects and branches it is given, and counts what it is asked. Asked
/// on [`OTHER_PORT`], it is the other forge, which knows only `elsewhere` and `tips_elsewhere`.
struct GitLab {
    objects: HashMap<&'static str, Answer>,
    /// A milestone is asked per project (REST names it by project): `(project, id)`.
    milestones: HashMap<(&'static str, &'static str), Answer>,
    tips: HashMap<&'static str, Result<Option<&'static str>, &'static str>>,
    elsewhere: HashMap<&'static str, Answer>,
    tips_elsewhere: HashMap<&'static str, Result<Option<&'static str>, &'static str>>,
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
            // The other project's milestone, which MINE's REST read answers 404 for.
            ((MINE, "gid://gitlab/Milestone/6"), Ok(None)),
            ((THEIRS, "gid://gitlab/Milestone/6"), Ok(Some(THEIRS))),
            // A group's milestone: no project places it (the lookup reads it as no answer).
            ((MINE, "gid://gitlab/Milestone/7"), Ok(None)),
            ((THEIRS, "gid://gitlab/Milestone/7"), Ok(None)),
            // One project could not be asked, the other said yes; or said no.
            ((MINE, "gid://gitlab/Milestone/8"), Err("timed out")),
            ((THEIRS, "gid://gitlab/Milestone/8"), Ok(Some(THEIRS))),
            ((MINE, "gid://gitlab/Milestone/9"), Err("timed out")),
            ((THEIRS, "gid://gitlab/Milestone/9"), Ok(None)),
        ];
        let tips = [
            ("work", Ok(Some(TIP))),
            ("moved", Ok(Some(MOVED))),
            ("gone", Ok(None)),
            ("down", Err("timed out")),
        ];
        // The other forge's merge request 1 is another project's, and its `work` is elsewhere.
        let elsewhere = [("gid://gitlab/MergeRequest/1", Ok(Some("someone/else")))];
        let tips_elsewhere = [("work", Ok(Some(MOVED)))];
        Self {
            objects: objects.into_iter().collect(),
            milestones: milestones.into_iter().collect(),
            tips: tips.into_iter().collect(),
            elsewhere: elsewhere.into_iter().collect(),
            tips_elsewhere: tips_elsewhere.into_iter().collect(),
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
        let answer = if request.port == OTHER_PORT {
            self.elsewhere.get(id).copied()
        } else if typename_of(id) == "Milestone" {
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
        let tips = if request.port == OTHER_PORT {
            &self.tips_elsewhere
        } else {
            &self.tips
        };
        match tips.get(branch) {
            Some(Ok(tip)) => Ok(tip.map(str::to_owned)),
            Some(Err(why)) => Err((*why).to_owned()),
            None => Ok(None),
        }
    }

    /// G9b-D: job 5 and pipeline 9 ran on `work` at [`TIP`], job 6 on `main`, job 7 on a tag,
    /// job 8 on a merge request's ref; job and pipeline 20 on `work` at an earlier commit
    /// ([`MOVED`]), job and pipeline 21 on `work` at a commit GitLab did not name; job 404 is not
    /// the project's (GitLab's 404), job 500 not answered.
    fn ci_ref(
        &self,
        request: &CredentialRequest,
        object: CiObject,
    ) -> Result<Option<CiRef>, String> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        assert_eq!(request.repo, MINE);
        assert_eq!(request.repo_id, Some(PROJECT_ID));
        let ran_on_at = |name: &str, tag, sha: Option<&str>| {
            Ok(Some(CiRef {
                name: name.to_owned(),
                tag,
                sha: sha.map(str::to_owned),
            }))
        };
        let ran_on = |name: &str, tag| ran_on_at(name, tag, Some(TIP));
        match object {
            CiObject::Job(5) | CiObject::Pipeline(9) => ran_on("work", false),
            CiObject::Job(6) => ran_on("main", false),
            CiObject::Job(7) => ran_on("v1.0.0", true),
            CiObject::Job(8) => ran_on("refs/merge-requests/3/head", false),
            CiObject::Job(20) | CiObject::Pipeline(20) => ran_on_at("work", false, Some(MOVED)),
            CiObject::Job(21) | CiObject::Pipeline(21) => ran_on_at("work", false, None),
            CiObject::Job(500) => Err("timed out".to_owned()),
            _ => Ok(None),
        }
    }
}

fn recorded() -> AllowedRepo {
    recorded_as(MINE, 443, PROJECT_ID)
}

/// A recorded project of the chat's: `path` on `gitlab.com:port`, with forge id `id`.
fn recorded_as(path: &str, port: u16, id: u64) -> AllowedRepo {
    AllowedRepo::new(Kind::GitLab, "gitlab.com", port, path, "main")
        .unwrap()
        .with_forge_id(ForgeRepoId::for_a_test(id))
}

/// [`MINE`] and [`THEIRS`], both on gitlab.com.
fn two_projects() -> Vec<AllowedRepo> {
    vec![recorded(), recorded_as(THEIRS, 443, THEIRS_ID)]
}

/// [`MINE`] on gitlab.com, and a project of the same path on the GitLab at [`OTHER_PORT`].
fn two_forges() -> Vec<AllowedRepo> {
    vec![recorded(), recorded_as(MINE, OTHER_PORT, THEIRS_ID)]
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
    sent_on(vec![recorded()], 443, target, body)
}

/// [`sent`], by a chat whose recorded projects are `repos`, to gitlab.com at `port`. The chat
/// holds `work` at [`TIP`] in each of them.
fn sent_on(
    repos: Vec<AllowedRepo>,
    port: u16,
    target: &str,
    body: &serde_json::Value,
) -> (Outcome, usize) {
    let lookup = Arc::new(GitLab::new());
    let objects = RunObjects::new(ChatId::new("run-1"), repos.clone(), lookup.clone());
    let proxy = ForgeProxy::new(Box::new(Person), Box::new(objects))
        .with_merge_stance(Arc::new(PolicyMergeStance::reading(
            || Mode::Enforce,
            |_, _| {},
        )))
        .with_held_heads(Arc::new(|host, repo_id, branch, oid| {
            host == "gitlab.com"
                && [PROJECT_ID, THEIRS_ID].contains(&repo_id)
                && branch == "work"
                && oid == TIP
        }));
    let chat = ChatId::new("run-1");
    let sentinel = proxy.enrol(&chat, repos);
    let body = serde_json::to_vec(body).unwrap();
    let head = RequestHead::new("POST", "gitlab.com", port, target);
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

/// `document` sent to GitLab's GraphQL with `variables`.
fn graphql_with(document: &str, variables: serde_json::Value) -> Outcome {
    sent(
        "/api/graphql",
        &serde_json::json!({ "query": document, "variables": variables }),
    )
    .0
}

fn refused(out: &Outcome, why: Refusal) -> bool {
    matches!(out, Outcome::Refused(r) if *r == why)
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
        objects.branch_tip(Kind::GitLab, "gitlab.com", 443, MINE, "work"),
        Some(TIP.to_owned())
    );
    assert_eq!(
        objects.branch_tip(Kind::GitLab, "gitlab.example.com", 443, MINE, "work"),
        None
    );
    assert_eq!(
        objects.branch_tip(Kind::GitHub, "gitlab.com", 443, MINE, "work"),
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
        assert!(
            refused(&out, Refusal::GraphqlOtherRepo),
            "{document}: {out:?}"
        );
    }
}

// ---- the run's lookup ----

#[test]
fn a_gitlab_id_is_placed_only_in_gitlabs_own_form_and_only_on_a_host_the_run_has() {
    let lookup = Arc::new(GitLab::new());
    let objects = run_on_gitlab(lookup.clone());
    assert_eq!(
        objects.repo_of(Kind::GitLab, "gitlab.com", 443, "gid://gitlab/Note/2"),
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
            objects.repo_of(Kind::GitLab, "gitlab.com", 443, id),
            None,
            "{id}"
        );
    }
    assert_eq!(
        objects.repo_of(
            Kind::GitLab,
            "gitlab.example.com",
            443,
            "gid://gitlab/Note/2"
        ),
        None
    );
    assert_eq!(
        objects.repo_of(Kind::GitHub, "gitlab.com", 443, "gid://gitlab/Note/2"),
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
        gitlab_milestone_in(r#"{"id":5,"iid":1,"project_id":42}"#, 5, Some(PROJECT_ID)),
        Ok(true)
    );
    // A group's milestone, another milestone, not JSON.
    assert_eq!(
        gitlab_milestone_in(r#"{"id":5,"iid":1,"group_id":7}"#, 5, Some(PROJECT_ID)),
        Ok(false)
    );
    assert_eq!(
        gitlab_milestone_in(r#"{"id":6,"iid":1,"project_id":42}"#, 5, Some(PROJECT_ID)),
        Ok(false)
    );
    assert!(gitlab_milestone_in("<html>", 5, Some(PROJECT_ID)).is_err());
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

#[test]
fn a_gitlab_milestone_is_placed_only_where_its_project_id_is_the_recorded_projects_own() {
    let answer = r#"{"id":5,"iid":1,"project_id":42}"#;
    assert_eq!(gitlab_milestone_in(answer, 5, Some(PROJECT_ID)), Ok(true));
    // Another project's id, and a project whose id was not recorded.
    assert_eq!(gitlab_milestone_in(answer, 5, Some(THEIRS_ID)), Ok(false));
    assert_eq!(gitlab_milestone_in(answer, 5, None), Ok(false));
    // A project id that is not a number is none.
    let odd = r#"{"id":5,"iid":1,"project_id":"42"}"#;
    assert_eq!(gitlab_milestone_in(odd, 5, Some(PROJECT_ID)), Ok(false));
}

/// A GitLab transport that answers every REST read with milestone 5 of the project whose forge
/// id is [`PROJECT_ID`], and records each path it was asked.
struct MilestoneOfMine(Mutex<Vec<String>>);

impl Transport for MilestoneOfMine {
    fn send(
        &self,
        _: &Forge,
        call: &Call,
    ) -> Result<Reply, purlis_core::forge::transport::NoAnswer> {
        self.0.lock().unwrap().push(call.path().to_owned());
        Ok(Reply::of(
            0,
            format!(r#"{{"id":5,"iid":1,"project_id":{PROJECT_ID}}}"#),
            String::new(),
        ))
    }

    fn check_auth(&self, _: &Forge) -> Result<(), ForgeError> {
        Ok(())
    }
}

/// #9446's re-review: the lookup itself, through a stand-in transport, asks for a milestone in
/// the request's own project, and the request's recorded forge id (`repo_id`) is what the answer's
/// `project_id` is held to. The same answer places the milestone for the project whose id it is,
/// and for no other: a request on another project id, or on a project with no recorded id, is
/// refused.
#[test]
fn the_lookup_holds_a_milestones_project_to_the_requests_own_recorded_id() {
    let transport = Arc::new(MilestoneOfMine(Mutex::new(Vec::new())));
    let reach: Reach = {
        let transport = transport.clone();
        Arc::new(move |_, _| Ok(transport.clone() as Arc<dyn Transport>))
    };
    let lookup = ForgeLookup::over(Arc::new(Person), reach);
    let request = |repo_id| CredentialRequest {
        kind: Kind::GitLab,
        host: "gitlab.com".to_owned(),
        port: 443,
        repo_id,
        chat: ChatId::new("run-1"),
        repo: MINE.to_owned(),
    };
    let milestone = "gid://gitlab/Milestone/5";
    assert_eq!(
        lookup.repo_of_node(&request(Some(PROJECT_ID)), milestone),
        Ok(Some(Node::new(MINE, "Milestone")))
    );
    assert_eq!(
        lookup.repo_of_node(&request(Some(THEIRS_ID)), milestone),
        Ok(None)
    );
    assert_eq!(lookup.repo_of_node(&request(None), milestone), Ok(None));
    assert_eq!(
        *transport.0.lock().unwrap(),
        ["projects/group%2Fsub%2Fproj/milestones/5"; 3]
    );
}

// ---- the forge's port ----

/// A note on merge request 1 sent to the GitLab at [`OTHER_PORT`], where the chat records a project
/// of the same path as [`MINE`]: there, merge request 1 is another project's.
#[test]
fn an_id_placed_on_one_gitlab_is_not_taken_for_another_on_another_port_of_the_same_host() {
    let note = |port| {
        sent_on(
            two_forges(),
            port,
            "/api/graphql",
            &serde_json::json!({ "query":
                "mutation{ createNote(input:{noteableId:\"gid://gitlab/MergeRequest/1\", body:\"x\"}){ errors } }" }),
        )
        .0
    };
    let here = note(443);
    assert!(forwarded(&here), "{here:?}");
    let there = note(OTHER_PORT);
    assert!(refused(&there, Refusal::GraphqlOtherRepo), "{there:?}");
}

/// Row 16 on two forges of one hostname: the chat holds `work` at [`TIP`] in its project on the
/// GitLab at [`OTHER_PORT`], whose `work` is at [`MOVED`]; gitlab.com's `work` is at [`TIP`].
#[test]
fn a_branch_tip_on_one_gitlab_does_not_stand_for_another_on_another_port_of_the_same_host() {
    let open = |port, project| {
        sent_on(
            two_forges(),
            port,
            &format!("/api/v4/projects/{project}/merge_requests"),
            &serde_json::json!({ "source_branch": "work", "target_branch": "main", "title": "t" }),
        )
        .0
    };
    let here = open(443, PROJECT_ID);
    assert!(forwarded(&here), "{here:?}");
    let there = open(OTHER_PORT, THEIRS_ID);
    assert!(refused(&there, Refusal::UnownedPullHead), "{there:?}");
}

#[test]
fn a_runs_answers_are_held_per_forge_host_and_port() {
    let lookup = Arc::new(GitLab::new());
    let objects = RunObjects::new(ChatId::new("run-1"), two_forges(), lookup.clone());
    let id = "gid://gitlab/MergeRequest/1";
    assert_eq!(
        objects.repo_of(Kind::GitLab, "gitlab.com", 443, id),
        Some(Node::new(MINE, "MergeRequest"))
    );
    assert_eq!(
        objects.repo_of(Kind::GitLab, "gitlab.com", OTHER_PORT, id),
        Some(Node::new("someone/else", "MergeRequest"))
    );
    assert_eq!(objects.cached(), 2);
    assert_eq!(
        objects.branch_tip(Kind::GitLab, "gitlab.com", OTHER_PORT, MINE, "work"),
        Some(MOVED.to_owned())
    );
    assert_eq!(
        objects.repo_of(Kind::GitLab, "gitlab.com", 9443, id),
        None,
        "a port the run records nothing on"
    );
    assert_eq!(lookup.asked.load(Ordering::SeqCst), 3);
}

// ---- row 36: a diff note, and a note's other keys ----

fn diff_note_on(id: &str) -> Outcome {
    graphql(&format!(
        "mutation{{ createDiffNote(input:{{noteableId:\"{id}\", body:\"x\", position:{{baseSha:\"{TIP}\", startSha:\"{TIP}\", headSha:\"{TIP}\", paths:{{newPath:\"src/a.rs\"}}, newLine:3}}}}){{ errors note {{ id }} }} }}"
    ))
}

#[test]
fn row_36_a_diff_note_on_a_merge_request_of_the_project_is_carried() {
    let out = diff_note_on("gid://gitlab/MergeRequest/1");
    assert!(forwarded(&out), "{out:?}");
}

#[test]
fn row_36_a_diff_note_fails_closed_on_another_projects_unknown_or_unanswered_or_wrong_type() {
    for id in [
        "gid://gitlab/MergeRequest/90",
        "gid://gitlab/MergeRequest/404",
        "gid://gitlab/MergeRequest/500",
        "gid://gitlab/Note/2",
        "gid://gitlab/WorkItem/3",
    ] {
        let out = diff_note_on(id);
        assert!(refused(&out, Refusal::GraphqlOtherRepo), "{id}: {out:?}");
    }
}

#[test]
fn row_36_a_note_with_a_discussion_id_or_on_a_work_item_is_refused() {
    for document in [
        "mutation{ createNote(input:{noteableId:\"gid://gitlab/MergeRequest/1\", discussionId:\"gid://gitlab/Discussion/0123456789abcdef0123456789abcdef01234567\", body:\"x\"}){ errors } }",
        "mutation{ createNote(input:{noteableId:\"gid://gitlab/WorkItem/3\", body:\"x\"}){ errors } }",
    ] {
        let out = graphql(document);
        assert!(
            refused(&out, Refusal::GraphqlOtherRepo),
            "{document}: {out:?}"
        );
    }
}

// ---- the `milestone(id:)` root ----

#[test]
fn a_milestone_of_the_project_is_read_by_its_global_id() {
    let out = graphql("{ milestone(id: \"gid://gitlab/Milestone/5\") { title dueDate } }");
    assert!(forwarded(&out), "{out:?}");
}

#[test]
fn a_milestone_read_fails_closed_on_a_group_milestone_a_404_no_answer_and_the_wrong_root() {
    for document in [
        "{ milestone(id: \"gid://gitlab/Milestone/7\") { title } }",
        "{ milestone(id: \"gid://gitlab/Milestone/95\") { title } }",
        "{ milestone(id: \"gid://gitlab/Milestone/500\") { title } }",
        "{ issue(id: \"gid://gitlab/Milestone/5\") { title } }",
    ] {
        let out = graphql(document);
        assert!(
            refused(&out, Refusal::GraphqlOtherRepo),
            "{document}: {out:?}"
        );
    }
}

// ---- row 35 in a run of two projects ----

fn into_mine(mutation: &str, milestone: &str) -> Outcome {
    let input = match mutation {
        "createIssue" => {
            format!("projectPath:\"{MINE}\", title:\"t\", milestoneId:\"{milestone}\"")
        }
        _ => format!("projectPath:\"{MINE}\", iid:\"1\", milestoneId:\"{milestone}\""),
    };
    sent_on(
        two_projects(),
        443,
        "/api/graphql",
        &serde_json::json!({ "query": format!("mutation{{ {mutation}(input:{{{input}}}){{ errors }} }}") }),
    )
    .0
}

#[test]
fn row_35_a_milestone_of_the_project_written_is_carried_in_a_run_of_two() {
    for mutation in ["createIssue", "updateIssue", "mergeRequestUpdate"] {
        let out = into_mine(mutation, "gid://gitlab/Milestone/5");
        assert!(forwarded(&out), "{mutation}: {out:?}");
    }
}

#[test]
fn row_35_another_recorded_projects_milestone_or_a_groups_is_not_carried() {
    for mutation in ["createIssue", "updateIssue", "mergeRequestUpdate"] {
        for milestone in ["gid://gitlab/Milestone/6", "gid://gitlab/Milestone/7"] {
            let out = into_mine(mutation, milestone);
            assert!(
                refused(&out, Refusal::MilestoneNotCarried),
                "{mutation} {milestone}: {out:?}"
            );
        }
    }
}

// ---- how a milestone's answers add up ----

#[test]
fn a_milestone_is_the_first_project_that_says_yes_even_past_one_that_did_not_answer() {
    let lookup = Arc::new(GitLab::new());
    let objects = RunObjects::new(ChatId::new("run-1"), two_projects(), lookup.clone());
    assert_eq!(
        objects.repo_of(Kind::GitLab, "gitlab.com", 443, "gid://gitlab/Milestone/5"),
        Some(Node::new(MINE, "Milestone"))
    );
    assert_eq!(
        lookup.asked.load(Ordering::SeqCst),
        1,
        "the first yes ends the asking"
    );
    assert_eq!(
        objects.repo_of(Kind::GitLab, "gitlab.com", 443, "gid://gitlab/Milestone/8"),
        Some(Node::new(THEIRS, "Milestone"))
    );
    assert_eq!(lookup.asked.load(Ordering::SeqCst), 3);
}

#[test]
fn a_milestone_no_project_holds_is_cached_and_one_that_went_unanswered_is_not() {
    let lookup = Arc::new(GitLab::new());
    let objects = RunObjects::new(ChatId::new("run-1"), two_projects(), lookup.clone());
    let asked = || lookup.asked.load(Ordering::SeqCst);
    // An error and a no: unanswered, asked again next time.
    assert_eq!(
        objects.repo_answer(Kind::GitLab, "gitlab.com", 443, "gid://gitlab/Milestone/9"),
        Err(Unanswered)
    );
    assert_eq!(asked(), 2);
    assert_eq!(objects.cached(), 0);
    assert_eq!(
        objects.repo_of(Kind::GitLab, "gitlab.com", 443, "gid://gitlab/Milestone/9"),
        None
    );
    assert_eq!(asked(), 4);
    // Two noes: no milestone of the run's, held.
    assert_eq!(
        objects.repo_answer(Kind::GitLab, "gitlab.com", 443, "gid://gitlab/Milestone/7"),
        Ok(None)
    );
    assert_eq!(asked(), 6);
    assert_eq!(objects.cached(), 1);
    assert_eq!(
        objects.repo_of(Kind::GitLab, "gitlab.com", 443, "gid://gitlab/Milestone/7"),
        None
    );
    assert_eq!(asked(), 6, "held");
}

// ---- row 16 by GraphQL ----

fn merge_request_from(branch: &str, extra: &str) -> Outcome {
    graphql(&format!(
        "mutation{{ mergeRequestCreate(input:{{projectPath:\"{MINE}\", sourceBranch:\"{branch}\", targetBranch:\"main\", title:\"t\"{extra}}}){{ errors mergeRequest {{ iid }} }} }}"
    ))
}

#[test]
fn row_16_a_graphql_merge_request_opens_from_a_branch_the_chat_holds_at_gitlabs_tip() {
    let out = merge_request_from("work", "");
    assert!(forwarded(&out), "{out:?}");
}

#[test]
fn row_16_a_graphql_merge_request_fails_closed_on_another_tip_no_branch_or_no_answer() {
    for branch in ["moved", "gone", "down"] {
        let out = merge_request_from(branch, "");
        assert!(refused(&out, Refusal::UnownedPullHead), "{branch}: {out:?}");
    }
}

/// A branch the chat holds but did not push is not one it may ask GitLab to delete once merged.
#[test]
fn row_16_a_held_branch_the_chat_did_not_push_is_not_opened_to_be_deleted() {
    for key in [
        "removeSourceBranch",
        "shouldRemoveSourceBranch",
        "forceRemoveSourceBranch",
    ] {
        let out = merge_request_from("work", &format!(", {key}:true"));
        assert!(refused(&out, Refusal::UnownedPullHead), "{key}: {out:?}");
    }
    let (out, _) = sent(
        &format!("/api/v4/projects/{PROJECT_ID}/merge_requests"),
        &serde_json::json!({
            "source_branch": "work", "target_branch": "main", "title": "t",
            "remove_source_branch": true,
        }),
    );
    assert!(refused(&out, Refusal::UnownedPullHead), "{out:?}");
}

// ---- row 64: what a read by global id may select, and how it names its id ----

#[test]
fn row_64_a_read_by_global_id_does_not_walk_to_a_project_or_a_related_object() {
    for document in [
        "{ mergeRequest(id: \"gid://gitlab/MergeRequest/1\") { project { fullPath } } }",
        "{ mergeRequest(id: \"gid://gitlab/MergeRequest/1\") { sourceProject { fullPath } } }",
        "{ mergeRequest(id: \"gid://gitlab/MergeRequest/1\") { targetProject { fullPath } } }",
        "{ note(id: \"gid://gitlab/Note/2\") { discussion { id } } }",
        "{ issue(id: \"gid://gitlab/Issue/3\") { project { fullPath } } }",
        "{ issue(id: \"gid://gitlab/Issue/3\") { relatedMergeRequests { nodes { iid } } } }",
        "{ issue(id: \"gid://gitlab/Issue/3\") { blockedByIssues { nodes { iid } } } }",
        "{ issue(id: \"gid://gitlab/Issue/3\") { movedTo { iid } } }",
    ] {
        let out = graphql(document);
        assert!(
            refused(&out, Refusal::GraphqlFieldNotCarried),
            "{document}: {out:?}"
        );
    }
}

#[test]
fn row_64_an_id_given_as_a_variable_is_placed_as_a_written_one_is() {
    let document = "query($id: MergeRequestID!) { mergeRequest(id: $id) { title } }";
    let out = graphql_with(
        document,
        serde_json::json!({ "id": "gid://gitlab/MergeRequest/1" }),
    );
    assert!(forwarded(&out), "{out:?}");
    let out = graphql_with(
        document,
        serde_json::json!({ "id": "gid://gitlab/MergeRequest/90" }),
    );
    assert!(refused(&out, Refusal::GraphqlOtherRepo), "{out:?}");
    let out = graphql_with(document, serde_json::json!({}));
    assert!(refused(&out, Refusal::GraphqlOtherRepo), "{out:?}");
}

#[test]
fn row_64_an_aliased_root_is_placed_and_two_roots_are_each_placed() {
    let out = graphql("{ mine: issue(id: \"gid://gitlab/Issue/3\") { title } }");
    assert!(forwarded(&out), "{out:?}");
    let out = graphql(
        "{ a: issue(id: \"gid://gitlab/Issue/3\") { title } b: mergeRequest(id: \"gid://gitlab/MergeRequest/1\") { title } }",
    );
    assert!(forwarded(&out), "{out:?}");
    let out = graphql(
        "{ a: issue(id: \"gid://gitlab/Issue/3\") { title } b: issue(id: \"gid://gitlab/Issue/92\") { title } }",
    );
    assert!(refused(&out, Refusal::GraphqlOtherRepo), "{out:?}");
}

// ---- rows 40 and 42: a retry on a branch the chat owns (G9b-D) ----

/// A retry of `rest` (`jobs/5`, `pipelines/9`) of the chat's project.
fn retried(rest: &str) -> (Outcome, usize) {
    sent(
        &format!("/api/v4/projects/{PROJECT_ID}/{rest}/retry"),
        &serde_json::json!({}),
    )
}

#[test]
fn rows_40_and_42_a_retry_on_a_branch_the_chat_holds_at_gitlabs_tip_is_carried() {
    for rest in ["jobs/5", "pipelines/9"] {
        let (out, asked) = retried(rest);
        assert!(forwarded(&out), "{rest}: {out:?}");
        assert_eq!(
            asked, 2,
            "{rest}: the ref, then the branch's tip, each read once"
        );
    }
}

#[test]
fn rows_40_and_42_a_retry_fails_closed_off_the_chats_own_commit_or_with_no_answer() {
    for (rest, why) in [
        ("jobs/6", RetryRef::DefaultBranch),
        ("jobs/7", RetryRef::NotABranch),
        ("jobs/8", RetryRef::NotABranch),
        ("jobs/20", RetryRef::NotTheOwnedCommit),
        ("pipelines/20", RetryRef::NotTheOwnedCommit),
        ("jobs/21", RetryRef::NotTheOwnedCommit),
        ("pipelines/21", RetryRef::NotTheOwnedCommit),
        ("jobs/404", RetryRef::Unread),
        ("jobs/500", RetryRef::Unread),
        ("pipelines/404", RetryRef::Unread),
    ] {
        let (out, _) = retried(rest);
        assert!(refused(&out, Refusal::CiRetry(why)), "{rest}: {out:?}");
    }
}

#[test]
fn a_gitlab_jobs_or_pipelines_ref_is_read_only_from_that_very_object_of_that_project() {
    let job = r#"{"id":5,"ref":"work","tag":false,"commit":{"id":"0123456789abcdef0123456789abcdef01234567"},"pipeline":{"id":9,"project_id":42,"sha":"0123456789abcdef0123456789abcdef01234567"}}"#;
    let work = Some(CiRef {
        name: "work".to_owned(),
        tag: false,
        sha: Some(TIP.to_owned()),
    });
    assert_eq!(
        gitlab_ci_ref_in(job, CiObject::Job(5), Some(PROJECT_ID)),
        Ok(work.clone())
    );
    // Another job's answer, another project's, and a project with no id on record.
    assert_eq!(
        gitlab_ci_ref_in(job, CiObject::Job(6), Some(PROJECT_ID)),
        Ok(None)
    );
    assert_eq!(
        gitlab_ci_ref_in(job, CiObject::Job(5), Some(THEIRS_ID)),
        Ok(None)
    );
    assert_eq!(
        gitlab_ci_ref_in(job, CiObject::Job(5), None),
        Ok(work.clone())
    );
    let pipeline = r#"{"id":9,"project_id":42,"ref":"work","tag":false,"sha":"0123456789abcdef0123456789abcdef01234567"}"#;
    assert_eq!(
        gitlab_ci_ref_in(pipeline, CiObject::Pipeline(9), Some(PROJECT_ID)),
        Ok(work)
    );
    assert_eq!(
        gitlab_ci_ref_in(pipeline, CiObject::Pipeline(9), Some(THEIRS_ID)),
        Ok(None)
    );
    // A tag, and a ref with no word on whether it is one, read as a tag.
    let tag = r#"{"id":9,"project_id":42,"ref":"v1","tag":true}"#;
    let unsaid = r#"{"id":9,"project_id":42,"ref":"v1"}"#;
    for answer in [tag, unsaid] {
        let read = gitlab_ci_ref_in(answer, CiObject::Pipeline(9), Some(PROJECT_ID));
        assert!(read.is_ok_and(|r| r.is_some_and(|r| r.tag)), "{answer}");
    }
    let no_ref = r#"{"id":9,"project_id":42,"ref":"","tag":false}"#;
    assert_eq!(
        gitlab_ci_ref_in(no_ref, CiObject::Pipeline(9), Some(PROJECT_ID)),
        Ok(None)
    );
    assert!(gitlab_ci_ref_in("<html>", CiObject::Job(5), None).is_err());
}

#[test]
fn a_gitlab_jobs_or_pipelines_commit_is_read_with_its_ref_and_is_none_where_unsaid_or_split() {
    let sha_of = |answer: &str, object| {
        gitlab_ci_ref_in(answer, object, Some(PROJECT_ID))
            .expect("JSON")
            .expect("a ref")
            .sha
    };
    let tip = Some(TIP.to_owned());
    // A job's own commit, or its pipeline's where the job names none.
    let by_commit = format!(
        r#"{{"id":5,"ref":"work","tag":false,"commit":{{"id":"{TIP}"}},"pipeline":{{"project_id":42}}}}"#
    );
    let by_pipeline = format!(
        r#"{{"id":5,"ref":"work","tag":false,"pipeline":{{"project_id":42,"sha":"{TIP}"}}}}"#
    );
    assert_eq!(sha_of(&by_commit, CiObject::Job(5)), tip);
    assert_eq!(sha_of(&by_pipeline, CiObject::Job(5)), tip);
    // The two disagree, neither is said, or one is no whole commit id.
    let split = format!(
        r#"{{"id":5,"ref":"work","tag":false,"commit":{{"id":"{TIP}"}},"pipeline":{{"project_id":42,"sha":"{MOVED}"}}}}"#
    );
    let unsaid = r#"{"id":5,"ref":"work","tag":false,"pipeline":{"project_id":42}}"#;
    let short = r#"{"id":5,"ref":"work","tag":false,"commit":{"id":"0123456"},"pipeline":{"project_id":42}}"#;
    for answer in [split.as_str(), unsaid, short] {
        assert_eq!(sha_of(answer, CiObject::Job(5)), None, "{answer}");
    }
    // A pipeline's `sha`; a pipeline is not read by a job's fields.
    let pipeline = format!(r#"{{"id":9,"project_id":42,"ref":"work","tag":false,"sha":"{TIP}"}}"#);
    let pipeline_unsaid =
        format!(r#"{{"id":9,"project_id":42,"ref":"work","tag":false,"commit":{{"id":"{TIP}"}}}}"#);
    assert_eq!(sha_of(&pipeline, CiObject::Pipeline(9)), tip);
    assert_eq!(sha_of(&pipeline_unsaid, CiObject::Pipeline(9)), None);
}

/// A GitLab transport that answers every REST read with `answer`, and records each path asked.
struct Answering(&'static str, Mutex<Vec<String>>);

impl Transport for Answering {
    fn send(
        &self,
        _: &Forge,
        call: &Call,
    ) -> Result<Reply, purlis_core::forge::transport::NoAnswer> {
        self.1.lock().unwrap().push(call.path().to_owned());
        Ok(Reply::of(0, self.0.to_owned(), String::new()))
    }

    fn check_auth(&self, _: &Forge) -> Result<(), ForgeError> {
        Ok(())
    }
}

#[test]
fn the_lookup_asks_gitlab_for_a_job_or_a_pipeline_in_the_requests_own_project() {
    let transport = Arc::new(Answering(
        r#"{"id":9,"project_id":42,"ref":"work","tag":false,"pipeline":{"id":9,"project_id":42}}"#,
        Mutex::new(Vec::new()),
    ));
    let reach: Reach = {
        let transport = transport.clone();
        Arc::new(move |_, _| Ok(transport.clone() as Arc<dyn Transport>))
    };
    let lookup = ForgeLookup::over(Arc::new(Person), reach);
    let request = CredentialRequest {
        kind: Kind::GitLab,
        host: "gitlab.com".to_owned(),
        port: 443,
        repo_id: Some(PROJECT_ID),
        chat: ChatId::new("run-1"),
        repo: MINE.to_owned(),
    };
    for object in [CiObject::Job(9), CiObject::Pipeline(9)] {
        let read = lookup.ci_ref(&request, object);
        assert!(
            read.is_ok_and(|r| r.is_some_and(|r| r.name == "work")),
            "{object:?}"
        );
    }
    assert_eq!(
        *transport.1.lock().unwrap(),
        [
            "projects/group%2Fsub%2Fproj/jobs/9",
            "projects/group%2Fsub%2Fproj/pipelines/9"
        ]
    );
}
