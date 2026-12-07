// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! One login, slice A2 (review item M2): GraphQL is read against an explicit allowlist of fields
//! **per type**. What `gh` and `glab` send for pull request, issue, repository and release view
//! and list is answered (the fixtures in `tests/fixtures/one-login-graphql/`), `node` and `nodes`
//! work for the types the tables name and ids the proxy can tie to the chat's repos, and a field
//! the tables do not name is refused wherever it is, a fragment or a connection included.

use purlis_core::forge::proxy::{Outcome, Refusal, TokenKind};

use crate::support::forge_proxy::{
    Objects, Scene, graphql, is_refused, is_refused_for_its_document,
};

fn fixtures(name: &str) -> Vec<serde_json::Value> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/one-login-graphql")
        .join(name);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
    serde_json::from_str(&text).unwrap()
}

fn scene() -> Scene {
    let mut objects = Objects::default();
    objects.0.insert("PR_kwDO_1".into(), "acme/app".into());
    objects.0.insert("I_kwDO_2".into(), "acme/app".into());
    objects
        .0
        .insert("PR_kwDO_other".into(), "acme/other".into());
    // `gh pr create` opens from `fix`, a branch the chat pushed (#7848).
    Scene::tuned_owning(objects, &[("fix", &"1".repeat(40))], |proxy| proxy)
}

fn gh(s: &Scene, query: &str) -> Outcome {
    s.send(
        "POST",
        "api.github.com",
        "/graphql",
        &graphql(
            query,
            serde_json::json!({"o":"acme","n":"app","id":"PR_kwDO_1"}),
        ),
    )
}

#[test]
fn every_document_gh_sends_for_view_and_list_is_answered() {
    purlis_core::unsteered!();
    let s = scene();
    let mut documents = fixtures("gh.json");
    documents.extend(fixtures("gh-detect-status-create.json"));
    // What `gh` itself sent on the CI runners of the listener's workflow, Linux and macOS.
    documents.extend(fixtures("gh-captured.json"));
    assert!(documents.len() >= 30, "the fixtures are the evidence");
    for doc in documents {
        let body = graphql(doc["query"].as_str().unwrap(), doc["variables"].clone());
        let out = s.send("POST", "api.github.com", "/graphql", &body);
        assert!(
            matches!(out, Outcome::Forward(_)),
            "{}: {out:?}",
            doc["command"]
        );
    }
}

#[test]
fn every_document_glab_sends_is_answered() {
    purlis_core::unsteered!();
    let s = scene();
    for doc in fixtures("glab.json") {
        let body = graphql(doc["query"].as_str().unwrap(), doc["variables"].clone());
        let out = s.send("POST", "gitlab.com", "/api/graphql", &body);
        assert!(
            matches!(out, Outcome::Forward(_)),
            "{}: {out:?}",
            doc["command"]
        );
    }
}

#[test]
fn a_field_that_is_not_on_its_types_table_is_refused_wherever_it_is() {
    purlis_core::unsteered!();
    let s = scene();
    let repo = "repository(owner:\"acme\", name:\"app\")";
    for q in [
        // A field nobody told the proxy of, at each depth.
        format!("query{{ {repo}{{ somethingGitHubShipsTomorrow }} }}"),
        format!("query{{ {repo}{{ pullRequest(number:1){{ somethingNew }} }} }}"),
        format!(
            "query{{ {repo}{{ pullRequests(first:5){{ nodes{{ author{{ repositories(first:5){{ totalCount }} }} }} }} }} }}"
        ),
        // A way out of the repo, through a type that is allowed.
        format!(
            "query{{ {repo}{{ pullRequest(number:1){{ headRepository{{ pullRequests(first:1){{ totalCount }} }} }} }} }}"
        ),
        format!(
            "query{{ {repo}{{ pullRequest(number:1){{ headRepository{{ collaborators(first:1){{ totalCount }} }} }} }} }}"
        ),
        format!("query{{ {repo}{{ parent{{ issues(first:1){{ totalCount }} }} }} }}"),
        format!("query{{ {repo}{{ collaborators(first:1){{ totalCount }} }} }}"),
        format!("query{{ {repo}{{ branchProtectionRules(first:1){{ totalCount }} }} }}"),
        format!("query{{ {repo}{{ rulesets(first:1){{ totalCount }} }} }}"),
        format!("query{{ {repo}{{ owner{{ repositories(first:1){{ totalCount }} }} }} }}"),
        format!("query{{ {repo}{{ issue(number:1){{ author{{ ...on User{{ email }} }} }} }} }}"),
        // Not a connection's field.
        format!("query{{ {repo}{{ issues(first:1){{ secrets }} }} }}"),
        format!("query{{ {repo}{{ issues(first:1){{ edges{{ other }} }} }} }}"),
        // A leaf with something selected, an object with nothing.
        format!("query{{ {repo}{{ name{{ x }} }} }}"),
        format!("query{{ {repo}{{ owner }} }}"),
        // Roots that are not on the list.
        "query{ search(query:\"x\", type:ISSUE, first:1){ issueCount } }".to_string(),
        "query{ organization(login:\"acme\"){ login } }".to_string(),
        "query{ user(login:\"x\"){ login } }".to_string(),
    ] {
        let out = gh(&s, &q);
        assert!(is_refused_for_its_document(&out), "{q}: {out:?}");
    }
}

#[test]
fn a_fragment_is_read_where_it_is_spread_as_the_type_it_is_spread_on() {
    purlis_core::unsteered!();
    let s = scene();
    let ok = "query{ repository(owner:\"acme\", name:\"app\"){ pullRequest(number:1){ ...P } } } fragment P on PullRequest{ number title author{ login } }";
    assert!(matches!(gh(&s, ok), Outcome::Forward(_)));
    for q in [
        // The fragment names a type the spread is not on.
        "query{ repository(owner:\"acme\", name:\"app\"){ pullRequest(number:1){ ...P } } } fragment P on Repository{ name }",
        // A field the fragment's type does not have.
        "query{ repository(owner:\"acme\", name:\"app\"){ pullRequest(number:1){ ...P } } } fragment P on PullRequest{ secrets }",
        // A spread of a fragment the document does not define.
        "query{ repository(owner:\"acme\", name:\"app\"){ ...Nope } }",
        // Fragments that spread each other for ever.
        "query{ repository(owner:\"acme\", name:\"app\"){ ...A } } fragment A on Repository{ ...B } fragment B on Repository{ ...A }",
        // Two fragments of a name: a reader may pick either.
        "query{ repository(owner:\"acme\", name:\"app\"){ ...A } } fragment A on Repository{ name } fragment A on Repository{ forks }",
        // An inline fragment on a type the parent cannot be.
        "query{ repository(owner:\"acme\", name:\"app\"){ pullRequest(number:1){ ...on Repository{ name } } } }",
        "query{ repository(owner:\"acme\", name:\"app\"){ owner{ ...on Team{ name } } } }",
    ] {
        let out = gh(&s, q);
        assert!(is_refused_for_its_document(&out), "{q}: {out:?}");
    }
}

#[test]
fn node_and_nodes_work_only_for_ids_tied_to_the_chats_repos_and_the_types_the_tables_name() {
    purlis_core::unsteered!();
    let s = scene();
    for q in [
        "query{ node(id:\"PR_kwDO_1\"){ id ...on PullRequest{ number title } } }",
        "query{ node(id:\"R_acme_app\"){ ...on Repository{ name } } }",
        "query{ nodes(ids:[\"PR_kwDO_1\",\"I_kwDO_2\"]){ __typename ...on PullRequest{ number } ...on Issue{ title } } }",
    ] {
        let out = gh(&s, q);
        assert!(matches!(out, Outcome::Forward(_)), "{q}: {out:?}");
    }
    for q in [
        // Another chat's repo, an id nobody can place, and one among good ones.
        "query{ node(id:\"PR_kwDO_other\"){ id } }",
        "query{ node(id:\"PR_unknown\"){ id } }",
        "query{ nodes(ids:[\"PR_kwDO_1\",\"PR_kwDO_other\"]){ id } }",
        "query{ nodes(ids:[]){ id } }",
        "query{ nodes(ids:\"PR_kwDO_1\"){ id } }",
        "query{ node{ id } }",
        // An id of the chat's own, read as a type that walks out of it.
        "query{ node(id:\"PR_kwDO_1\"){ ...on User{ login } } }",
        "query{ node(id:\"PR_kwDO_1\"){ ...on Organization{ login } } }",
        "query{ node(id:\"PR_kwDO_1\"){ ...on PullRequest{ somethingNew } } }",
        "query{ node(id:\"R_acme_app\"){ ...on Repository{ collaborators(first:1){ totalCount } } } }",
        "query{ node(id:\"PR_kwDO_1\"){ secrets } }",
    ] {
        let out = gh(&s, q);
        assert!(is_refused_for_its_document(&out), "{q}: {out:?}");
    }
    // A variable id is read like a literal one.
    let q = "query($id:ID!){ node(id:$id){ id } }";
    let out = s.send(
        "POST",
        "api.github.com",
        "/graphql",
        &graphql(q, serde_json::json!({"id":"PR_kwDO_other"})),
    );
    assert!(is_refused(&out, Refusal::GraphqlOtherRepo), "{out:?}");
    // With no resolver an object is nobody's, so the document is refused.
    let none = Scene::single();
    let out = none.send(
        "POST",
        "api.github.com",
        "/graphql",
        &graphql(
            "query{ node(id:\"PR_kwDO_1\"){ id } }",
            serde_json::json!({}),
        ),
    );
    assert!(is_refused(&out, Refusal::GraphqlOtherRepo), "{out:?}");
}

/// What `gh pr checks` (gh 2.106) sends once `PullRequestByNumber` has answered the pull
/// request's node id, captured on the listener's CI runner (#9040): it reads the checks by
/// `node(id:)`, no longer by `repository(...)`.
const GH_PR_CHECKS: &str = "\n\tquery PullRequestStatusChecks($id: ID!, $endCursor: String) {\n\t\tnode(id: $id) {\n\t\t\t...on PullRequest {\n\t\t\t\tstatusCheckRollup: commits(last: 1) {nodes {commit {statusCheckRollup {contexts(first:100,after:$endCursor) {nodes {__typename...on StatusContext {context,state,targetUrl,createdAt,description,isRequired(pullRequestId: $id)},...on CheckRun {name,checkSuite{workflowRun{event,workflow{name}}},status,conclusion,startedAt,completedAt,detailsUrl,isRequired(pullRequestId: $id)}},pageInfo{hasNextPage,endCursor}}}}}}\n\t\t\t}\n\t\t}\n\t}";

#[test]
fn gh_pr_checks_reads_the_checks_of_a_pull_request_it_names_by_node_id() {
    purlis_core::unsteered!();
    let s = scene();
    let checks = |id: &str| {
        s.send(
            "POST",
            "api.github.com",
            "/graphql",
            &graphql(GH_PR_CHECKS, serde_json::json!({"id": id})),
        )
    };
    let out = checks("PR_kwDO_1");
    assert!(matches!(out, Outcome::Forward(_)), "{out:?}");
    // An id placed in another repo, or one the proxy cannot place, is another repo's.
    for id in ["PR_kwDO_other", "PR_1"] {
        let out = checks(id);
        assert!(is_refused(&out, Refusal::GraphqlOtherRepo), "{id}: {out:?}");
    }
}

/// What `gh pr status` (gh 2.106) sends, captured on the listener's CI runner (#9040): its base's
/// protection rule, for whether checks must be up to date, and its checks' counts by state.
const GH_PR_STATUS: &str = "\n\tfragment pr on PullRequest {number,title,state,url,isDraft,isCrossRepository,headRefName,headRepositoryOwner{id,login,...on User{name}},mergeStateStatus,baseRef{branchProtectionRule{requiresStrictStatusChecks}},autoMergeRequest {authorEmail,commitBody,commitHeadline,mergeMethod,enabledAt,enabledBy{login,...on User{id,name}}},statusCheckRollup: commits(last: 1) {nodes {commit {statusCheckRollup {contexts {checkRunCount,checkRunCountsByState {state,count},statusContextCount,statusContextCountsByState {state,count}}}}}}}\n\tfragment prWithReviews on PullRequest {...pr,reviewDecision,latestReviews(first: 100) {nodes {author{login},authorAssociation,submittedAt,body,state}}}\n\t\n\tquery PullRequestStatus($owner: String!, $repo: String!, $headRefName: String!, $viewerQuery: String!, $reviewerQuery: String!, $per_page: Int = 10) {\n\t\trepository(owner: $owner, name: $repo) {\n\t\t\tdefaultBranchRef {\n\t\t\t\tname\n\t\t\t}\n\t\t\tpullRequests(headRefName: $headRefName, first: $per_page, orderBy: { field: CREATED_AT, direction: DESC }) {\n\t\t\t\ttotalCount\n\t\t\t\tedges {\n\t\t\t\t\tnode {\n\t\t\t\t\t\t...prWithReviews\n\t\t\t\t\t}\n\t\t\t\t}\n\t\t\t}\n\t\t}\n\t\n\t\t\tviewerCreated: search(query: $viewerQuery, type: ISSUE, first: $per_page) {\n\t\t\t\ttotalCount: issueCount\n\t\t\t\tedges {\n\t\t\t\t\tnode {\n\t\t\t\t\t...prWithReviews\n\t\t\t\t\t}\n\t\t\t\t}\n\t\t\t}\n\t\t\treviewRequested: search(query: $reviewerQuery, type: ISSUE, first: $per_page) {\n\t\t\t\ttotalCount: issueCount\n\t\t\t\tedges {\n\t\t\t\t\tnode {\n\t\t\t\t\t...pr\n\t\t\t\t\t}\n\t\t\t\t}\n\t\t\t}\n\t\t}\n\t";

fn pr_status(s: &Scene, document: &str, owner: &str, repo: &str) -> Outcome {
    s.send(
        "POST",
        "api.github.com",
        "/graphql",
        &graphql(
            document,
            serde_json::json!({
                "headRefName": "",
                "number": 0,
                "owner": owner,
                "repo": repo,
                "reviewerQuery": format!("repo:{owner}/{repo} state:open review-requested:@me"),
                "viewerQuery": format!("repo:{owner}/{repo} state:open is:pr author:@me"),
            }),
        ),
    )
}

#[test]
fn gh_pr_status_reads_whether_its_base_requires_up_to_date_checks_in_the_chats_repo() {
    purlis_core::unsteered!();
    let s = scene();
    let out = pr_status(&s, GH_PR_STATUS, "acme", "app");
    assert!(matches!(out, Outcome::Forward(_)), "{out:?}");
}

#[test]
fn a_protection_rule_is_read_for_its_strict_checks_alone() {
    purlis_core::unsteered!();
    let s = scene();
    const ASKED: &str = "branchProtectionRule{requiresStrictStatusChecks}";
    assert!(GH_PR_STATUS.contains(ASKED));
    for more in [
        "id",
        "pattern",
        "requiresApprovingReviews",
        "requiredStatusCheckContexts",
        "isAdminEnforced",
        "pushAllowances(first:1){totalCount}",
        "bypassPullRequestAllowances(first:1){nodes{id}}",
        "repository{name}",
    ] {
        let document = GH_PR_STATUS.replace(
            ASKED,
            &format!("branchProtectionRule{{requiresStrictStatusChecks,{more}}}"),
        );
        let out = pr_status(&s, &document, "acme", "app");
        assert!(
            is_refused(&out, Refusal::GraphqlFieldNotCarried),
            "{more}: {out:?}"
        );
    }
    // Nowhere but on a ref of the chat's repo: on a head, which may be a fork's, it is a reach
    // into another repo.
    let out = gh(
        &s,
        "query($o:String!,$n:String!){ repository(owner:$o, name:$n){ pullRequest(number:1){ headRef{ branchProtectionRule{ requiresStrictStatusChecks } } } } }",
    );
    assert!(is_refused(&out, Refusal::GraphqlOtherRepo), "{out:?}");
    // Nor through the repo's own list of rules.
    let out = gh(
        &s,
        "query($o:String!,$n:String!){ repository(owner:$o, name:$n){ branchProtectionRules(first:1){ nodes{ requiresStrictStatusChecks } } } }",
    );
    assert!(is_refused(&out, Refusal::GraphqlFieldNotCarried), "{out:?}");
}

#[test]
fn gh_pr_status_of_another_repo_is_refused() {
    purlis_core::unsteered!();
    let s = scene();
    let out = pr_status(&s, GH_PR_STATUS, "acme", "other");
    assert!(is_refused(&out, Refusal::GraphqlOtherRepo), "{out:?}");
}

#[test]
fn a_status_rollups_contexts_are_counted_by_kind_and_by_state() {
    purlis_core::unsteered!();
    let s = scene();
    let counts = "contexts{ checkRunCount checkRunCountsByState{ state count } statusContextCount statusContextCountsByState{ state count } }";
    let read = |below: &str| {
        gh(
            &s,
            &format!(
                "query($o:String!,$n:String!){{ repository(owner:$o, name:$n){{ pullRequest(number:1){{ commits(last:1){{ nodes{{ commit{{ statusCheckRollup{{ {below} }} }} }} }} }} }} }}"
            ),
        )
    };
    let out = read(counts);
    assert!(matches!(out, Outcome::Forward(_)), "{out:?}");
    for below in [
        // A count row holds its state and its count, nothing more.
        "contexts{ checkRunCountsByState{ state count somethingNew } }",
        "contexts{ statusContextCountsByState{ state count somethingNew } }",
    ] {
        let out = read(below);
        assert!(
            is_refused(&out, Refusal::GraphqlFieldNotCarried),
            "{below}: {out:?}"
        );
    }
    // The counts are the rollup's contexts' alone, not every connection's.
    let out = gh(
        &s,
        "query($o:String!,$n:String!){ repository(owner:$o, name:$n){ pullRequests(first:1){ checkRunCount } } }",
    );
    assert!(is_refused(&out, Refusal::GraphqlFieldNotCarried), "{out:?}");
}

#[test]
fn a_gitlab_document_is_read_against_gitlabs_tables() {
    purlis_core::unsteered!();
    let s = scene();
    let send = |q: &str| {
        s.send(
            "POST",
            "gitlab.com",
            "/api/graphql",
            &graphql(q, serde_json::json!({})),
        )
    };
    for q in [
        "query{ project(fullPath:\"group/proj\"){ group{ name } } }",
        "query{ project(fullPath:\"group/proj\"){ members{ nodes{ id } } } }",
        "query{ project(fullPath:\"group/proj\"){ ciVariables{ nodes{ key } } } }",
        "query{ project(fullPath:\"group/proj\"){ mergeRequests{ nodes{ somethingNew } } } }",
        "query{ project(fullPath:\"group/proj-x\"){ name } }",
        "query{ group(fullPath:\"group\"){ name } }",
        "query{ users{ nodes{ id } } }",
        "query{ currentUser{ personalAccessTokens{ nodes{ id } } } }",
    ] {
        let out = send(q);
        assert!(is_refused_for_its_document(&out), "{q}: {out:?}");
    }
}

/// #9100: an id the forge places in the chat's own repo is carried only where its argument takes
/// a node of its type. An issue, a milestone or the repo itself given as a `pullRequestId`, and a
/// pull request given as an `issueId`, are refused as the ids of a repo they cannot be tied to.
#[test]
fn an_id_of_the_chats_own_repo_given_where_another_type_is_taken_is_refused() {
    purlis_core::unsteered!();
    let mut objects = Objects::default();
    objects.0.insert("PR_kwDO_1".into(), "acme/app".into());
    objects.0.insert("I_kwDO_2".into(), "acme/app".into());
    objects.0.insert("MI_kwDO_3".into(), "acme/app".into());
    objects.0.insert("R_acme_app".into(), "acme/app".into());
    let s = Scene::with(TokenKind::Oauth, objects);
    let carried = [
        "mutation{ closePullRequest(input:{pullRequestId:\"PR_kwDO_1\"}){ clientMutationId } }",
        "mutation{ closeIssue(input:{issueId:\"I_kwDO_2\"}){ clientMutationId } }",
        "mutation{ addComment(input:{subjectId:\"I_kwDO_2\", body:\"x\"}){ clientMutationId } }",
        "mutation{ addComment(input:{subjectId:\"PR_kwDO_1\", body:\"x\"}){ clientMutationId } }",
        "mutation{ updateIssue(input:{id:\"I_kwDO_2\", title:\"t\"}){ clientMutationId } }",
        "mutation{ updatePullRequest(input:{pullRequestId:\"PR_kwDO_1\", milestoneId:\"MI_kwDO_3\"}){ clientMutationId } }",
    ];
    for q in carried {
        assert!(matches!(gh(&s, q), Outcome::Forward(_)), "{q}");
    }
    let refused = [
        "mutation{ closePullRequest(input:{pullRequestId:\"I_kwDO_2\"}){ clientMutationId } }",
        "mutation{ closePullRequest(input:{pullRequestId:\"MI_kwDO_3\"}){ clientMutationId } }",
        "mutation{ closePullRequest(input:{pullRequestId:\"R_acme_app\"}){ clientMutationId } }",
        "mutation{ markPullRequestReadyForReview(input:{pullRequestId:\"I_kwDO_2\"}){ clientMutationId } }",
        "mutation{ closeIssue(input:{issueId:\"PR_kwDO_1\"}){ clientMutationId } }",
        "mutation{ updateIssue(input:{id:\"PR_kwDO_1\", title:\"t\"}){ clientMutationId } }",
        "mutation{ addComment(input:{subjectId:\"MI_kwDO_3\", body:\"x\"}){ clientMutationId } }",
    ];
    for q in refused {
        let out = gh(&s, q);
        assert!(is_refused(&out, Refusal::GraphqlOtherRepo), "{q}: {out:?}");
    }
    // A milestone is carried only as a milestone: a pull request in its place is not one.
    let q = "mutation{ updatePullRequest(input:{pullRequestId:\"PR_kwDO_1\", milestoneId:\"PR_kwDO_1\"}){ clientMutationId } }";
    let out = gh(&s, q);
    assert!(
        is_refused(&out, Refusal::MilestoneNotCarried),
        "{q}: {out:?}"
    );
}

/// #9100: an issue's duplicate and its parent are issues. One of the chat's own is carried, as
/// before the types were read; a pull request in its place is not.
#[test]
fn a_duplicate_or_parent_issue_is_carried_only_as_an_issue() {
    purlis_core::unsteered!();
    let s = scene();
    for q in [
        "mutation{ closeIssue(input:{issueId:\"I_kwDO_2\", duplicateIssueId:\"I_kwDO_2\"}){ clientMutationId } }",
        "mutation{ createIssue(input:{repositoryId:\"R_acme_app\", title:\"t\", parentIssueId:\"I_kwDO_2\"}){ clientMutationId } }",
    ] {
        let out = gh(&s, q);
        assert!(matches!(out, Outcome::Forward(_)), "{q}: {out:?}");
    }
    for q in [
        "mutation{ closeIssue(input:{issueId:\"I_kwDO_2\", duplicateIssueId:\"PR_kwDO_1\"}){ clientMutationId } }",
        "mutation{ createIssue(input:{repositoryId:\"R_acme_app\", title:\"t\", parentIssueId:\"PR_kwDO_1\"}){ clientMutationId } }",
    ] {
        let out = gh(&s, q);
        assert!(is_refused(&out, Refusal::GraphqlOtherRepo), "{q}: {out:?}");
    }
}

/// #9100: the type is read wherever the id is given: as a variable, in a list and in an object
/// the input holds, each the chat's own issue where a pull request (or nothing) is taken.
#[test]
fn a_wrong_type_id_is_refused_as_a_variable_in_a_list_and_in_a_nested_object() {
    purlis_core::unsteered!();
    let s = scene();
    let send = |q: &str, variables: serde_json::Value| {
        s.send("POST", "api.github.com", "/graphql", &graphql(q, variables))
    };
    let cases = [
        (
            "mutation($id:ID!){ closePullRequest(input:{pullRequestId:$id}){ clientMutationId } }",
            serde_json::json!({"id": "I_kwDO_2"}),
        ),
        (
            "mutation($input:ClosePullRequestInput!){ closePullRequest(input:$input){ clientMutationId } }",
            serde_json::json!({"input": {"pullRequestId": "I_kwDO_2"}}),
        ),
        // Every id of a list is read, the second as much as the first.
        (
            "mutation{ closePullRequest(input:{pullRequestId:[\"PR_kwDO_1\", \"I_kwDO_2\"]}){ clientMutationId } }",
            serde_json::json!({}),
        ),
        (
            "mutation($ids:[ID!]){ closePullRequest(input:{pullRequestId:$ids}){ clientMutationId } }",
            serde_json::json!({"ids": ["PR_kwDO_1", "I_kwDO_2"]}),
        ),
        (
            "mutation{ closeIssue(input:{issueId:\"I_kwDO_2\", stateReason:{pullRequestId:\"I_kwDO_2\"}}){ clientMutationId } }",
            serde_json::json!({}),
        ),
    ];
    for (q, variables) in cases {
        let out = send(q, variables.clone());
        assert!(
            is_refused(&out, Refusal::GraphqlOtherRepo),
            "{q} {variables}: {out:?}"
        );
    }
    // The same shapes with the type each argument takes are carried.
    let out = send(
        "mutation($input:ClosePullRequestInput!){ closePullRequest(input:$input){ clientMutationId } }",
        serde_json::json!({"input": {"pullRequestId": "PR_kwDO_1"}}),
    );
    assert!(matches!(out, Outcome::Forward(_)), "{out:?}");
}

/// #9100 on GitLab: a note's noteable is an issue or a merge request of the chat's own project,
/// never another kind of object there.
#[test]
fn a_gitlab_noteable_is_carried_only_as_an_issue_or_a_merge_request() {
    purlis_core::unsteered!();
    let mut objects = Objects::default();
    objects
        .0
        .insert("gid://gitlab/MergeRequest/1".into(), "group/proj".into());
    objects
        .0
        .insert("gid://gitlab/Note/2".into(), "group/proj".into());
    let s = Scene::with(TokenKind::Oauth, objects);
    let send = |id: &str| {
        let q = format!(
            "mutation{{ createNote(input:{{noteableId:\"{id}\", body:\"x\"}}){{ clientMutationId }} }}"
        );
        s.send(
            "POST",
            "gitlab.com",
            "/api/graphql",
            &graphql(&q, serde_json::json!({})),
        )
    };
    let out = send("gid://gitlab/MergeRequest/1");
    assert!(matches!(out, Outcome::Forward(_)), "{out:?}");
    let out = send("gid://gitlab/Note/2");
    assert!(is_refused(&out, Refusal::GraphqlOtherRepo), "{out:?}");
}

#[test]
fn what_a_mutation_asks_back_is_read_against_the_tables_too() {
    purlis_core::unsteered!();
    let s = Scene::single();
    let create = |back: &str| {
        let q = format!(
            "mutation{{ createIssue(input:{{repositoryId:\"R_acme_app\", title:\"t\"}}){{ {back} }} }}"
        );
        gh(&s, &q)
    };
    for back in [
        "clientMutationId",
        "issue{ number url title }",
        "issue{ author{ login } labels(first:5){ nodes{ name } } }",
    ] {
        assert!(matches!(create(back), Outcome::Forward(_)), "{back}");
    }
    for back in [
        "issue{ repository{ collaborators(first:1){ totalCount } } }",
        "issue{ somethingNew }",
        "somethingNew",
        "issue{ author{ repositories(first:5){ totalCount } } }",
    ] {
        let out = create(back);
        assert!(is_refused_for_its_document(&out), "{back}: {out:?}");
    }
}

#[test]
fn a_search_is_answered_only_when_it_is_of_one_of_the_chats_repos_and_of_nothing_else() {
    purlis_core::unsteered!();
    let s = scene();
    let search = |q: &str| {
        let doc = "query($q:String!){ search(query:$q, type:ISSUE, first:5){ issueCount nodes{ ...on PullRequest{ number } } } }";
        s.send(
            "POST",
            "api.github.com",
            "/graphql",
            &graphql(doc, serde_json::json!({ "q": q })),
        )
    };
    for q in [
        "repo:acme/app is:pr is:open",
        "is:pr repo:Acme/App author:octocat",
        "repo:acme/app author:a -label:wip",
    ] {
        assert!(matches!(search(q), Outcome::Forward(_)), "{q}");
    }
    for q in [
        "is:pr is:open",
        "repo:acme/other is:pr",
        "repo:acme/app repo:acme/other",
        "repo:acme/app OR org:acme",
        "repo:acme/app OR is:issue",
        "repo:acme/app or is:issue",
        "repo:acme/app Or is:issue",
        "is:issue OR repo:acme/app",
        "repo:acme/app AND is:issue",
        "repo:acme/app NOT is:closed",
        "repo:acme/app (author:a OR author:b)",
        "repo:acme/app (is:issue)",
        "(repo:acme/app)",
        "repo:acme/app user:someone",
        "repo:acme/app.git",
        "repo:///acme/app",
        "repo:github.com/acme/app",
        "repo:acme/app\u{200b} org:other",
        "repo:acme/app\u{200b}org:other",
        "repo:acme/app\tis:pr",
        "repo:acme/app\u{7}",
        "repo:acme/app é",
        "repo:acme/app owner:someone",
        "repo:acme/app team:acme/x",
        "repo:acme/app enterprise:x",
        "-repo:acme/app",
        "repo:acme/app -org:acme",
        "repo:\"acme/app\"",
        "repo:acme/app \"org:acme\"",
        "repo:acme/app,acme/other",
        "repo:acme/*",
        "",
    ] {
        let out = search(q);
        assert!(
            is_refused(&out, Refusal::GraphqlOtherRepo),
            "{q:?}: {out:?}"
        );
    }
    // An argument given twice is not one document to read (#8418).
    for doc in [
        "query{ search(query:\"repo:acme/app\", query:\"repo:acme/other\", type:ISSUE, first:5){ issueCount } }",
        "query{ search(query:\"repo:acme/app\", type:ISSUE, type:REPOSITORY, first:5){ issueCount } }",
    ] {
        let out = gh(&s, doc);
        assert!(is_refused(&out, Refusal::GraphqlParse), "{doc}: {out:?}");
    }
    // Not issues, not a literal type, and not what a search of a repo can return.
    for q in [
        "query{ search(query:\"repo:acme/app\", type:REPOSITORY, first:5){ repositoryCount } }",
        "query{ search(query:\"repo:acme/app\", type:USER, first:5){ userCount } }",
        "query{ search(query:\"repo:acme/app\", type:ISSUE, first:5){ nodes{ ...on User{ login } } } }",
        "query{ search(query:\"repo:acme/app\", type:ISSUE, first:5){ nodes{ ...on Repository{ name } } } }",
        "query{ search(type:ISSUE, first:5){ issueCount } }",
    ] {
        let out = gh(&s, q);
        assert!(is_refused_for_its_document(&out), "{q}: {out:?}");
    }
}

#[test]
fn what_a_reference_reaches_is_named_and_never_read() {
    purlis_core::unsteered!();
    let s = scene();
    // "Fixes org/private#N" in the chat's own pull request makes `closingIssuesReferences` name
    // an issue of another repo: only what names it may be asked for, never its body.
    let reach = |root: &str, edge: &str, inner: &str| {
        gh(
            &s,
            &format!(
                "query{{ repository(owner:\"acme\", name:\"app\"){{ {root}(number:1){{ {edge}(first:5){{ nodes{{ {inner} }} }} }} }} }}"
            ),
        )
    };
    let named = "id number url repository{ nameWithOwner owner{ login } }";
    for (root, edge) in [
        ("pullRequest", "closingIssuesReferences"),
        ("issue", "closedByPullRequestsReferences"),
    ] {
        assert!(
            matches!(reach(root, edge, named), Outcome::Forward(_)),
            "{edge}"
        );
        for secret in [
            "title",
            "state",
            "closed",
            "merged",
            "body",
            "bodyText",
            "bodyHTML",
            "comments(first:5){ nodes{ body } }",
            "author{ login }",
            "labels(first:5){ nodes{ name } }",
            "reactionGroups{ content }",
        ] {
            let out = reach(root, edge, &format!("{named} {secret}"));
            assert!(
                is_refused(&out, Refusal::GraphqlOtherRepo),
                "{edge} {secret}: {out:?}"
            );
        }
    }
    // An issue the forge relates to another is read as `gh issue view` reads it: with a title and
    // a state, and nothing else; only a relationship write makes one, which a chat cannot send.
    for edge in ["subIssues", "blockedBy", "blocking"] {
        let q = |inner: &str| {
            gh(
                &s,
                &format!(
                    "query{{ repository(owner:\"acme\", name:\"app\"){{ issue(number:1){{ {edge}(first:5){{ nodes{{ {inner} }} }} }} }} }}"
                ),
            )
        };
        assert!(
            matches!(
                q("id number title url state repository{ nameWithOwner }"),
                Outcome::Forward(_)
            ),
            "{edge}"
        );
        for secret in ["body", "closed", "comments(first:1){ totalCount }"] {
            let out = q(&format!("number {secret}"));
            assert!(
                is_refused(&out, Refusal::GraphqlOtherRepo),
                "{edge} {secret}: {out:?}"
            );
        }
    }
    for (root, inner) in [
        (
            "ref(qualifiedName:\"refs/heads/main\"){ associatedPullRequests(first:5){ nodes{ body } } }",
            "repository",
        ),
        (
            "ref(qualifiedName:\"refs/heads/main\"){ associatedPullRequests(first:5){ nodes{ comments(first:1){ totalCount } } } }",
            "repository",
        ),
    ] {
        let q = format!("query{{ repository(owner:\"acme\", name:\"app\"){{ {root} }} }}");
        let out = gh(&s, &q);
        assert!(
            is_refused(&out, Refusal::GraphqlOtherRepo),
            "{root} {inner}: {out:?}"
        );
    }
    let ok = "query{ repository(owner:\"acme\", name:\"app\"){ ref(qualifiedName:\"refs/heads/main\"){ associatedPullRequests(first:5){ nodes{ number url repository{ nameWithOwner } } } } } }";
    assert!(matches!(gh(&s, ok), Outcome::Forward(_)));
    let titled = ok.replace("number url", "number title state url");
    assert!(is_refused(&gh(&s, &titled), Refusal::GraphqlOtherRepo));
}

#[test]
fn the_schemas_own_description_is_read_only_metadata_and_is_answered() {
    purlis_core::unsteered!();
    let s = scene();
    for q in [
        "query{ __type(name:\"PullRequest\"){ fields{ name } } }",
        "query{ A: __type(name:\"Issue\"){ fields{ name type{ name kind ofType{ name } } } } B: __type(name:\"Repository\"){ fields{ name } } }",
        "query{ __schema{ queryType{ name } types{ name kind } } }",
        "query{ __type(name:\"CreateIssueInput\"){ inputFields{ name } } }",
        // What gh 2.106's `pr status` and `pr checks` send to learn what the forge supports
        // (#9040): aliased, with an argument, naming no repo.
        "query PullRequest_fields{PullRequest: __type(name: \"PullRequest\"){fields(includeDeprecated: true){name}},StatusCheckRollupContextConnection: __type(name: \"StatusCheckRollupContextConnection\"){fields(includeDeprecated: true){name}}}",
        "query PullRequest_fields2{WorkflowRun: __type(name: \"WorkflowRun\"){fields(includeDeprecated: true){name}}}",
    ] {
        assert!(matches!(gh(&s, q), Outcome::Forward(_)), "{q}");
    }
    // It is metadata and no more: a field the specification does not have is not one.
    for q in [
        "query{ __type(name:\"Repository\"){ secrets } }",
        "query{ __schema{ repositories{ name } } }",
    ] {
        let out = gh(&s, q);
        assert!(is_refused_for_its_document(&out), "{q}: {out:?}");
    }
}

/// What gh 2.69 reads first for `gh pr ready 1` (#8023), as `GH_DEBUG=api` printed it.
const GH_PR_READY_READ: &str =
    "query PullRequestByNumber($owner: String!, $repo: String!, $pr_number: Int!) {
    repository(owner: $owner, name: $repo) {
      pullRequest(number: $pr_number) {id,number,state,isDraft}
    }
  }";

/// What gh 2.69 reads first for `gh pr edit 1 --title/--body/--milestone/--add-label` (#8023),
/// as `GH_DEBUG=api` printed it: the same document for each flag.
const GH_PR_EDIT_READ: &str = "query PullRequestByNumber($owner: String!, $repo: String!, $pr_number: Int!) {
    repository(owner: $owner, name: $repo) {
      pullRequest(number: $pr_number) {id,url,title,body,baseRefName,reviewRequests(first: 100) {nodes {requestedReviewer {__typename,...on User{login},...on Team{organization{login}name,slug}}}},assignees(first:100){nodes{id,login,name},totalCount},labels(first:100){nodes{id,name,description,color},totalCount},projectCards(first:100){nodes{project{name}column{name}},totalCount},milestone{number,title,description,dueOn},number}
    }
  }";

/// What gh 2.106 reads first for the same `gh pr edit` flags (#8023), as CI's listener job
/// captured it (job 145747627655): the pull request's `author` and `assignedActors` (its
/// assignees, users and bots) where 2.69 read `assignees` and `projectCards`.
const GH_2_106_PR_EDIT_READ: &str = "\n\tquery PullRequestByNumber($owner: String!, $repo: String!, $pr_number: Int!) {\n\t\trepository(owner: $owner, name: $repo) {\n\t\t\tpullRequest(number: $pr_number) {id,author{login,...on User{id,name}},url,title,body,baseRefName,reviewRequests(first: 100) {nodes {requestedReviewer {__typename,...on User{login,name},...on Bot{login},...on Team{organization{login}name,slug}}}},labels(first:100){nodes{id,name,description,color},totalCount},milestone{number,title,description,dueOn},assignedActors(first: 10) {nodes {...on User {id,login,name,__typename}...on Bot {id,login,__typename}},totalCount},number}\n\t\t}\n\t}";

/// gh's `api.PullRequestReady` and `pr/shared`'s `updatePullRequest`, as `githubv4` writes them.
const GH_PR_READY: &str = "mutation PullRequestReadyForReview($input:MarkPullRequestReadyForReviewInput!){markPullRequestReadyForReview(input: $input){clientMutationId}}";
const GH_PR_UPDATE: &str = "mutation PullRequestUpdate($input:UpdatePullRequestInput!){updatePullRequest(input: $input){pullRequest{id}}}";

/// **`gh pr ready` and `gh pr edit` on the chat's own pull request** (#8023): the reads gh sends
/// first and the mutations it then sends are answered on the chat's repo, and the same documents
/// on another repo, or naming another repo's pull request, are refused.
#[test]
fn gh_pr_ready_and_edit_are_answered_on_the_chats_own_pull_request_and_no_other() {
    purlis_core::unsteered!();
    let s = scene();
    let send = |query: &str, variables: serde_json::Value| {
        s.send(
            "POST",
            "api.github.com",
            "/graphql",
            &graphql(query, variables),
        )
    };
    for read in [GH_PR_READY_READ, GH_PR_EDIT_READ, GH_2_106_PR_EDIT_READ] {
        let own = send(
            read,
            serde_json::json!({"owner":"acme","repo":"app","pr_number":1}),
        );
        assert!(matches!(own, Outcome::Forward(_)), "{read}: {own:?}");
        let other = send(
            read,
            serde_json::json!({"owner":"acme","repo":"other","pr_number":1}),
        );
        assert!(
            is_refused(&other, Refusal::GraphqlOtherRepo),
            "{read}: {other:?}"
        );
    }
    for (mutation, input) in [
        (
            GH_PR_READY,
            serde_json::json!({"pullRequestId": "PR_kwDO_1"}),
        ),
        (
            GH_PR_UPDATE,
            serde_json::json!({"pullRequestId": "PR_kwDO_1", "title": "T"}),
        ),
        (
            GH_PR_UPDATE,
            serde_json::json!({"pullRequestId": "PR_kwDO_1", "body": "B"}),
        ),
    ] {
        let own = send(mutation, serde_json::json!({ "input": input }));
        assert!(matches!(own, Outcome::Forward(_)), "{input}: {own:?}");
        let mut other = input.clone();
        other["pullRequestId"] = "PR_kwDO_other".into();
        let refused = send(mutation, serde_json::json!({ "input": other }));
        assert!(
            is_refused(&refused, Refusal::GraphqlOtherRepo),
            "{other}: {refused:?}"
        );
    }
}
