// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Read-only requests scoped to the chat's own repo are carried (#8569, #8618, #8619, #8621,
//! #8622, #8624), and a refusal names its real cause: "other repo" only where another repo is
//! involved.
//!
//! - A compare whose head is a branch with a `/` in its name (`main...feat/x`) is carried (#8621).
//! - `GET /search/commits` is read as `search/issues` is: carried when `q` names the chat's repo
//!   by `repo:` and nothing that widens it.
//! - A pull request's merge-queue entry, and the merge-queue events of its timeline
//!   (`timelineItems`), are read through GraphQL (#8569, #8624). REST's `issues/{n}/timeline`
//!   stays off (ADR 0128, amended 2026-11-22 and 2026-12-02): it carries cross-referenced issues
//!   of other repos.
//! - A GraphQL field not on the tables is `GraphqlFieldNotCarried`, not `GraphqlOtherRepo`.
//! - An argument or an input key given twice is refused (#8418): the parser keeps one of the two,
//!   and the forge may read the other.

use purlis_core::forge::proxy::{Outcome, Refusal, SearchRef, TokenKind};

use crate::support::forge_proxy::{Objects, Scene, graphql, is_refused};

const OPERATOR: Refusal = Refusal::SearchNotCarried(SearchRef::Operator);

fn scene() -> Scene {
    let mut objects = Objects::default();
    objects.0.insert("I_kwDO_2".into(), "acme/app".into());
    objects.0.insert("PR_kwDO_1".into(), "acme/app".into());
    Scene::with(TokenKind::Oauth, objects)
}

fn get(s: &Scene, target: &str) -> Outcome {
    s.send("GET", "api.github.com", target, b"")
}

fn query(s: &Scene, q: &str) -> Outcome {
    s.send(
        "POST",
        "api.github.com",
        "/graphql",
        &graphql(q, serde_json::json!({})),
    )
}

fn forwarded(out: &Outcome) -> bool {
    matches!(out, Outcome::Forward(_))
}

#[test]
fn a_compare_whose_head_branch_has_a_slash_is_carried_on_the_chats_repo() {
    purlis_core::unsteered!();
    let s = scene();
    for target in [
        "/repos/acme/app/compare/main...runner-image-base/pins",
        "/repos/acme/app/compare/main...feat/a/b",
        "/repos/acme/app/compare/release/1.2...main",
        "/repos/acme/app/compare/main...acme:feat/x",
        // A branch whose name is a word the route list refuses elsewhere is still a branch.
        "/repos/acme/app/compare/main...fix/hooks",
        "/repos/acme/app/compare/main...feat/x?per_page=1",
    ] {
        let out = get(&s, target);
        assert!(forwarded(&out), "{target}: {out:?}");
    }
}

#[test]
fn a_compare_reaching_a_fork_or_another_repo_is_refused() {
    purlis_core::unsteered!();
    let s = scene();
    for target in [
        "/repos/acme/app/compare/main...evil:feat/x",
        "/repos/acme/app/compare/main...evil/app:feat/x",
        "/repos/acme/other/compare/main...feat/x",
    ] {
        let out = get(&s, target);
        assert!(!forwarded(&out), "{target}: {out:?}");
    }
    // A compare is a read: no write reaches it, whatever the branch is called.
    let out = s.send(
        "POST",
        "api.github.com",
        "/repos/acme/app/compare/main...feat/x",
        b"",
    );
    assert!(!forwarded(&out), "{out:?}");
}

#[test]
fn a_commit_search_scoped_to_the_chats_repo_is_carried() {
    purlis_core::unsteered!();
    let s = scene();
    for target in [
        "/search/commits?q=fix+repo:acme/app",
        "/search/commits?q=repo%3Aacme%2Fapp+author%3Aoctocat&sort=committer-date&order=desc&per_page=5&page=2",
        "/search/issues?q=4528+repo:acme/app+is:pr+is:open",
    ] {
        let out = get(&s, target);
        assert!(forwarded(&out), "{target}: {out:?}");
    }
}

#[test]
fn an_issue_or_commit_search_not_scoped_to_the_chats_repo_alone_is_refused() {
    purlis_core::unsteered!();
    let s = scene();
    for endpoint in ["issues", "commits"] {
        for q in [
            "fix",
            "is:pr+is:open",
            "org:acme+fix",
            "user:acme+fix",
            "owner:acme+fix",
            "repo:acme/app+org:acme",
            "repo:acme/other",
            "repo:acme/app+repo:acme/other",
            "-repo:acme/app",
            "repo:acme/app+-org:acme",
            "(repo:acme/app)",
            "REPO:acme/app",
        ] {
            let target = format!("/search/{endpoint}?q={q}");
            let out = get(&s, &target);
            assert!(is_refused(&out, Refusal::OtherRepo), "{target}: {out:?}");
        }
        // The chat's own repo joined by an operator is refused as that (#9393).
        for q in [
            "repo:acme/app+OR+is:issue",
            "repo:acme/app+or+fix",
            "repo:acme/app+NOT+fix",
        ] {
            let target = format!("/search/{endpoint}?q={q}");
            let out = get(&s, &target);
            assert!(is_refused(&out, OPERATOR), "{target}: {out:?}");
        }
        // A second `q`, or a key that may pick another search, is refused too.
        for target in [
            format!("/search/{endpoint}?q=repo:acme/app&q=org:acme"),
            format!("/search/{endpoint}?q=repo:acme/app&advanced_search=true"),
        ] {
            let out = get(&s, &target);
            assert!(!forwarded(&out), "{target}: {out:?}");
        }
    }
    // Code, repository and user searches are not carried.
    for target in [
        "/search/code?q=repo:acme/app+fix",
        "/search/repositories?q=repo:acme/app",
    ] {
        let out = get(&s, target);
        assert!(!forwarded(&out), "{target}: {out:?}");
    }
}

/// What gh 2.106's `gh issue list -R acme/app --search is:open` sends (#8081), as the listener
/// test saw it: the person's words in a group of their own.
const GH_2_106_ISSUE_SEARCH: &str = "fragment issue on Issue {number,title,url,state,updatedAt,labels(first:100){nodes{id,name,description,color},totalCount},stateReason}query IssueSearch($repo: String!, $owner: String!, $type: SearchType!, $limit: Int, $after: String, $query: String!) {\n\t\t\trepository(name: $repo, owner: $owner) {\n\t\t\t\thasIssuesEnabled\n\t\t\t}\n\t\t\tsearch(type: $type, last: $limit, after: $after, query: $query) {\n\t\t\t\tissueCount\n\t\t\t\tnodes { ...issue }\n\t\t\t\tpageInfo {\n\t\t\t\t\thasNextPage\n\t\t\t\t\tendCursor\n\t\t\t\t}\n\t\t\t}\n\t\t}";

fn issue_search(s: &Scene, q: &str) -> Outcome {
    s.send(
        "POST",
        "api.github.com",
        "/graphql",
        &graphql(
            GH_2_106_ISSUE_SEARCH,
            serde_json::json!({"limit": 30, "owner": "acme", "query": q, "repo": "app", "type": "ISSUE"}),
        ),
    )
}

#[test]
fn gh_2_106s_grouped_issue_search_of_the_chats_repo_is_carried() {
    purlis_core::unsteered!();
    let s = scene();
    for q in [
        "( is:open ) repo:acme/app state:open type:issue",
        "( flaky story label:\"needs review\" ) repo:acme/app type:issue",
        "repo:acme/app ( ( is:open ) )",
    ] {
        let out = issue_search(&s, q);
        assert!(forwarded(&out), "{q}: {out:?}");
        let target = format!("/search/issues?q={}", q.replace(' ', "+"));
        let out = get(&s, &target);
        assert!(forwarded(&out), "{target}: {out:?}");
    }
}

#[test]
fn a_group_that_holds_the_repo_or_could_widen_the_search_is_refused() {
    purlis_core::unsteered!();
    let s = scene();
    for q in [
        // The repo inside a group, or no repo outside one.
        "( repo:acme/app ) is:open",
        "( is:open )",
        // A parenthesis joined to a word, or inside a quote.
        "(is:open) repo:acme/app",
        "( is:open) repo:acme/app",
        "-( is:open ) repo:acme/app",
        "\"(x\" repo:acme/app",
        "label:\"a)\" repo:acme/app",
        // Unbalanced.
        "( is:open repo:acme/app",
        "is:open ) repo:acme/app",
        ") is:open ( repo:acme/app",
        // An operator or a qualifier that names other repos, in a group as anywhere.
        "( org:acme ) repo:acme/app",
        "( -repo:acme/app ) repo:acme/app",
        "( repo:acme/other ) repo:acme/app",
    ] {
        let out = issue_search(&s, q);
        assert!(is_refused(&out, Refusal::GraphqlOtherRepo), "{q}: {out:?}");
        let target = format!(
            "/search/issues?q={}",
            q.replace(' ', "+").replace('"', "%22")
        );
        let out = get(&s, &target);
        assert!(is_refused(&out, Refusal::OtherRepo), "{target}: {out:?}");
    }
}

/// A query as `GET /search/issues?q=` carries it: every byte but a letter or a digit escaped.
fn search_target(q: &str) -> String {
    let escaped: String = url::form_urlencoded::byte_serialize(q.as_bytes()).collect();
    format!("/search/issues?q={escaped}")
}

/// #7689 (items 2 and 4): a qualifier that says which repos is refused in any case and after any
/// leading punctuation, on GraphQL and on REST alike, and nothing beyond ASCII outside a quoted
/// value is read.
#[test]
fn a_scope_qualifier_in_any_case_or_after_any_punctuation_is_refused_on_graphql_and_rest() {
    purlis_core::unsteered!();
    let s = scene();
    for q in [
        // Any case, beside a valid `repo:`.
        "repo:acme/app -REPO:acme/other",
        "repo:acme/app USER:acme",
        "repo:acme/app Owner:acme",
        "repo:acme/app rEpO:acme/other",
        "repo:acme/app ORG:acme",
        "REPO:\"acme/app\"",
        "repo:acme/app REPO:\"acme/other\"",
        // Any leading punctuation, not only `(`, `-`, `+` and `!`.
        "repo:acme/app ,org:acme",
        "repo:acme/app #org:acme",
        "repo:acme/app .user:acme",
        "repo:acme/app ~owner:acme",
        "repo:acme/app *team:acme/core",
        "repo:acme/app @enterprise:acme",
        "repo:acme/app ;repo:acme/other",
        "repo:acme/app #ORG:\"acme\"",
        // Beyond ASCII outside a quote: a full-width colon, a Kelvin sign, a long s.
        "repo:acme/app org\u{FF1A}acme",
        "repo:acme/app \u{212A}:x org:acme",
        "repo:acme/app u\u{017F}er:acme",
    ] {
        let out = issue_search(&s, q);
        assert!(is_refused(&out, Refusal::GraphqlOtherRepo), "{q}: {out:?}");
        let target = search_target(q);
        let out = get(&s, &target);
        assert!(is_refused(&out, Refusal::OtherRepo), "{target}: {out:?}");
    }
    // Beyond ASCII inside a quoted value with a colon: never carried, whatever it is told.
    for q in [
        "repo:acme/app label:\"\u{212A}: x\"",
        "repo:acme/app label:\"u\u{017F}er: acme\"",
        "repo:acme/app label:\"type\u{FF1A} bug\"",
    ] {
        let out = issue_search(&s, q);
        assert!(!forwarded(&out), "{q}: {out:?}");
        let target = search_target(q);
        let out = get(&s, &target);
        assert!(!forwarded(&out), "{target}: {out:?}");
    }
}

#[test]
fn a_group_that_holds_an_operator_is_refused_as_the_operator() {
    purlis_core::unsteered!();
    let s = scene();
    for q in [
        "( is:open OR is:closed ) repo:acme/app",
        "( a or b ) repo:acme/app",
    ] {
        let out = issue_search(&s, q);
        assert!(is_refused(&out, OPERATOR), "{q}: {out:?}");
        let target = format!("/search/issues?q={}", q.replace(' ', "+"));
        let out = get(&s, &target);
        assert!(is_refused(&out, OPERATOR), "{target}: {out:?}");
    }
}

/// #8399: a chat lists its own repo's issues with the filters GitHub documents for
/// `GET /repos/{owner}/{repo}/issues`, each of which only narrows the list.
#[test]
fn the_chats_issue_list_is_carried_with_every_filter_github_documents() {
    purlis_core::unsteered!();
    let s = scene();
    for target in [
        "/repos/acme/app/issues",
        "/repos/acme/app/issues?state=open&labels=bug,flake&per_page=100",
        "/repos/acme/app/issues?milestone=29&assignee=octocat&creator=octocat&mentioned=octocat",
        "/repos/acme/app/issues?sort=updated&direction=desc&since=2026-11-01T00:00:00Z&page=2",
        "/repos/acme/app/issues?type=Bug&state=all",
    ] {
        let out = get(&s, target);
        assert!(forwarded(&out), "{target}: {out:?}");
    }
    // Another repo's list, and a key the list does not document, stay refused.
    for target in [
        "/repos/acme/other/issues?state=open",
        "/repos/acme/app/issues?q=repo:acme/other",
    ] {
        let out = get(&s, target);
        assert!(!forwarded(&out), "{target}: {out:?}");
    }
}

#[test]
fn a_pull_requests_merge_queue_entry_is_read_on_the_chats_repo() {
    purlis_core::unsteered!();
    let s = scene();
    let q = r#"{repository(owner:"acme",name:"app"){pullRequest(number:8526){mergeQueueEntry{state position} mergeable commits(last:1){nodes{commit{statusCheckRollup{state}}}}}}}"#;
    let out = query(&s, q);
    assert!(forwarded(&out), "{out:?}");
}

#[test]
fn the_merge_queue_events_of_a_pull_requests_timeline_are_read_on_the_chats_repo() {
    purlis_core::unsteered!();
    let s = scene();
    for q in [
        r#"{repository(owner:"acme",name:"app"){pullRequest(number:8555){timelineItems(last:20,itemTypes:[ADDED_TO_MERGE_QUEUE_EVENT,REMOVED_FROM_MERGE_QUEUE_EVENT]){totalCount nodes{__typename ...on AddedToMergeQueueEvent{id createdAt actor{login} enqueuer{login}} ...on RemovedFromMergeQueueEvent{id createdAt reason actor{login} enqueuer{login} beforeCommit{oid}}} pageInfo{hasNextPage endCursor}}}}}"#,
        r#"query($n:Int!){repository(owner:"acme",name:"app"){pullRequest(number:$n){timelineItems(first:5){nodes{__typename}}}}}"#,
    ] {
        let out = s.send(
            "POST",
            "api.github.com",
            "/graphql",
            &graphql(q, serde_json::json!({"n": 8555})),
        );
        assert!(forwarded(&out), "{q}: {out:?}");
    }
}

#[test]
fn a_timeline_event_that_names_another_repos_content_is_refused_as_another_repo() {
    purlis_core::unsteered!();
    let s = scene();
    for q in [
        r#"{repository(owner:"acme",name:"app"){pullRequest(number:1){timelineItems(first:5){nodes{...on CrossReferencedEvent{source{...on Issue{title body}}}}}}}}"#,
        r#"{repository(owner:"acme",name:"app"){pullRequest(number:2){timelineItems(first:5){nodes{...on ConnectedEvent{subject{...on Issue{title}}}}}}}}"#,
    ] {
        let out = query(&s, q);
        assert!(is_refused(&out, Refusal::GraphqlOtherRepo), "{q}: {out:?}");
    }
    // REST's timeline and events stay off: their cross-references carry other repos' issues.
    for target in [
        "/repos/acme/app/issues/8555/timeline",
        "/repos/acme/app/issues/8555/events",
    ] {
        let out = get(&s, target);
        assert!(is_refused(&out, Refusal::NotOnList), "{target}: {out:?}");
    }
}

#[test]
fn a_field_not_on_the_list_is_refused_as_not_carried_never_as_another_repo() {
    purlis_core::unsteered!();
    let s = scene();
    for q in [
        // #8569's own document: a connection has no `commit`, only its `nodes` do.
        r#"{repository(owner:"acme",name:"app"){pullRequest(number:8526){mergeQueueEntry{state position} mergeable commits(last:1){commit{statusCheckRollup{state}}}}}}"#,
        r#"{repository(owner:"acme",name:"app"){pullRequest(number:1){someFieldGitHubAddsTomorrow}}}"#,
        r#"{repository(owner:"acme",name:"app"){mergeQueue{configuration{mergeMethod}}}}"#,
        r#"{repository(owner:"acme",name:"app"){pullRequest(number:2){timelineItems(first:5){nodes{...on LabeledEvent{label{name}}}}}}}"#,
        r#"{licenses{key}}"#,
    ] {
        let out = query(&s, q);
        assert!(
            is_refused(&out, Refusal::GraphqlFieldNotCarried),
            "{q}: {out:?}"
        );
    }
    assert!(Refusal::GraphqlFieldNotCarried.advice().is_some());
}

#[test]
fn a_graphql_read_that_reaches_beyond_the_chats_repo_is_refused_as_another_repo() {
    purlis_core::unsteered!();
    let s = scene();
    for q in [
        r#"{repository(owner:"acme",name:"other"){pullRequests(first:5){nodes{number}}}}"#,
        r#"{organization(login:"acme"){repositories(first:5){nodes{name}}}}"#,
        r#"{user(login:"octocat"){login}}"#,
        r#"{viewer{repositories(first:5){nodes{name}}}}"#,
        r#"{viewer{organizations(first:5){nodes{login}}}}"#,
        r#"{node(id:"PR_kwDO_somewhere_else"){id}}"#,
        r#"{nodes(ids:["PR_kwDO_1","PR_kwDO_somewhere_else"]){id}}"#,
        r#"{search(query:"is:pr is:open",type:ISSUE,first:5){issueCount}}"#,
        r#"{search(query:"repo:acme/app -org:acme",type:ISSUE,first:5){issueCount}}"#,
        r#"{search(query:"repo:acme/app",type:REPOSITORY,first:5){repositoryCount}}"#,
    ] {
        let out = query(&s, q);
        assert!(is_refused(&out, Refusal::GraphqlOtherRepo), "{q}: {out:?}");
    }
}

#[test]
fn gh_pr_list_and_a_scoped_search_are_read_on_the_chats_repo() {
    purlis_core::unsteered!();
    let s = scene();
    // gh 2.83's `PullRequestSearch` for `gh pr list -R acme/app --search 1.101 --state open`.
    let search = "fragment pr on PullRequest{number,title,state,url,headRefName,headRepositoryOwner{id,login,...on User{name}},isCrossRepository,isDraft,createdAt}
    query PullRequestSearch($q: String!, $limit: Int!, $endCursor: String) {
      search(query: $q, type: ISSUE, first: $limit, after: $endCursor) {
        issueCount
        nodes { ...pr }
        pageInfo { hasNextPage endCursor }
      }
    }";
    let out = s.send(
        "POST",
        "api.github.com",
        "/graphql",
        &graphql(
            search,
            serde_json::json!({"limit": 30, "q": "1.101 repo:acme/app state:open type:pr"}),
        ),
    );
    assert!(forwarded(&out), "{out:?}");
    let list = r#"query PullRequestList($owner:String!,$repo:String!,$limit:Int!,$endCursor:String,$state:[PullRequestState!]=OPEN){repository(owner:$owner,name:$repo){pullRequests(states:$state,first:$limit,after:$endCursor,orderBy:{field:CREATED_AT,direction:DESC}){totalCount nodes{number title state url headRefName isDraft createdAt} pageInfo{hasNextPage endCursor}}}}"#;
    let out = s.send(
        "POST",
        "api.github.com",
        "/graphql",
        &graphql(
            list,
            serde_json::json!({"owner": "acme", "repo": "app", "limit": 30}),
        ),
    );
    assert!(forwarded(&out), "{out:?}");
}

#[test]
fn a_mutation_is_never_carried_as_a_read() {
    purlis_core::unsteered!();
    let s = scene();
    for q in [
        r#"mutation{enqueuePullRequest(input:{pullRequestId:"PR_kwDO_1"}){clientMutationId}}"#,
        r#"mutation{deleteIssue(input:{issueId:"I_kwDO_2"}){clientMutationId}}"#,
        r#"query{repository(owner:"acme",name:"app"){id}} mutation{deleteIssue(input:{issueId:"I_kwDO_2"}){clientMutationId}}"#,
    ] {
        let out = query(&s, q);
        assert!(!forwarded(&out), "{q}: {out:?}");
    }
}

#[test]
fn an_argument_or_an_input_key_given_twice_is_refused() {
    purlis_core::unsteered!();
    let s = scene();
    let read = [
        r#"{repository(owner:"acme",name:"app",owner:"evil"){id}}"#,
        r#"{repository(owner:"acme",name:"app"){pullRequest(number:1,number:2){id}}}"#,
        r#"{repository(owner:"acme",name:"app"){pullRequests(first:1,orderBy:{field:CREATED_AT,field:UPDATED_AT,direction:DESC}){nodes{id}}}}"#,
        r#"mutation{updateIssue(input:{id:"I_kwDO_2",labelIds:["LA_x"],labelIds:null}){clientMutationId}}"#,
        r#"mutation{updateIssue(input:{id:"I_kwDO_2",title:"a",body:"b",title:"c"}){clientMutationId}}"#,
        r#"query($i:UpdateIssueInput={id:"I_kwDO_2",id:"I_other"}){repository(owner:"acme",name:"app"){id}}"#,
        // A byte-order mark, which the parser skips as white space, between a key and its colon.
        "{repository(owner:\"acme\",name:\"app\",owner\u{feff}:\"evil\"){id}}",
        "mutation{addComment(input:{subjectId:\"I_other\",body:\"x\",subjectId\u{feff}:\"I_kwDO_2\"}){clientMutationId}}",
        "query($o:String=\"acme\",$o\u{feff}:String=\"evil\"){repository(owner:$o,name:\"app\"){id}}",
        // A merge's pin and its pull request, each given twice: the proxy and the forge could
        // each read another (#8418).
        r#"mutation{enqueuePullRequest(input:{pullRequestId:"PR_kwDO_1",expectedHeadOid:"0000000000000000000000000000000000000000",expectedHeadOid:"6dcb09b5b57875f334f61aebed695e2e4193db5e"}){clientMutationId}}"#,
        r#"mutation{enqueuePullRequest(input:{pullRequestId:"PR_other",pullRequestId:"PR_kwDO_1"}){clientMutationId}}"#,
        // A variable and a literal for the same key.
        r#"query($n:String="evil"){repository(owner:"acme",name:$n,name:"app"){id}}"#,
        r#"mutation($s:ID="I_other"){addComment(input:{subjectId:$s,body:"x",subjectId:"I_kwDO_2"}){clientMutationId}}"#,
        // A directive's argument, and a key of an object in a list.
        r#"{repository(owner:"acme",name:"app"){id @include(if:false, if:true)}}"#,
        r#"query($l:[UpdateIssueInput]=[{id:"I_kwDO_2"},{id:"I_kwDO_2",id:"I_other"}]){repository(owner:"acme",name:"app"){id}}"#,
    ]
    .into_iter()
    .map(|q| (q, query(&s, q)))
    .filter(|(_, out)| !is_refused(out, Refusal::GraphqlParse))
    .collect::<Vec<_>>();
    assert!(read.is_empty(), "read as one document: {read:#?}");
    // The same key in two objects, or as a field and an argument, is no duplicate.
    for q in [
        r#"mutation{updateIssue(input:{id:"I_kwDO_2",title:"a"}){issue{id title}}}"#,
        r##"{repository(owner:"acme",name:"app"){pullRequests(first:1,orderBy:{field:CREATED_AT,direction:DESC}){nodes{id title body}}} rateLimit{cost}}"##,
        // Text that looks like a duplicate inside a string or a comment is text.
        "{repository(owner:\"acme\",name:\"app\"){pullRequests(first:1,orderBy:{field:CREATED_AT,direction:DESC}){nodes{id}}}}\n# {a:1,a:2}",
        r#"mutation{updateIssue(input:{id:"I_kwDO_2",body:"{a:1, a:2}"}){clientMutationId}}"#,
        r#"mutation{updateIssue(input:{id:"I_kwDO_2",body:"""x {a:1, a:2} \""" y"""}){clientMutationId}}"#,
    ] {
        let out = query(&s, q);
        assert!(forwarded(&out), "{q}: {out:?}");
    }
}

/// **A key given twice in the request's JSON is refused** (#8418): `serde_json` keeps the last of
/// two, and the forge may read the first. A variable, a key of an input object a variable holds,
/// and the document itself are each refused given twice, a key spelled with an escape included.
#[test]
fn a_key_given_twice_in_the_requests_json_is_refused() {
    purlis_core::unsteered!();
    let s = scene();
    let read = r#"query($o:String!){repository(owner:$o,name:"app"){id}}"#;
    let by_input = r#"mutation($i:AddCommentInput!){addComment(input:$i){clientMutationId}}"#;
    let raw = |query: &str, variables: &str| {
        format!(
            r#"{{"query":{},"variables":{variables}}}"#,
            serde_json::json!(query)
        )
    };
    let carried = [
        raw(read, r#"{"o":"evil","o":"acme"}"#),
        raw(read, r#"{"o":"evil","\u006f":"acme"}"#),
        raw(
            by_input,
            r#"{"i":{"subjectId":"I_other","body":"x","subjectId":"I_kwDO_2"}}"#,
        ),
        format!(
            r#"{{"query":{},"query":{},"variables":{{}}}}"#,
            serde_json::json!(r#"{repository(owner:"evil",name:"app"){id}}"#),
            serde_json::json!(r#"{repository(owner:"acme",name:"app"){id}}"#),
        ),
    ]
    .into_iter()
    .map(|body| {
        let out = s.send("POST", "api.github.com", "/graphql", body.as_bytes());
        (body, out)
    })
    .filter(|(_, out)| {
        !is_refused(out, Refusal::BodyUnreadable) && !is_refused(out, Refusal::GraphqlParse)
    })
    .collect::<Vec<_>>();
    assert!(carried.is_empty(), "read as one request: {carried:#?}");
    // Each key once is carried.
    let once = raw(read, r#"{"o":"acme"}"#);
    let out = s.send("POST", "api.github.com", "/graphql", once.as_bytes());
    assert!(forwarded(&out), "{out:?}");
}

/// **purlis's own mergeability read, and its rollup read with the commit it is about, are
/// carried on the chat's repo** (#8855): `open_mergeability.graphql` as it is sent, its owner,
/// name and cap the variables it names, and the rollup query that now asks the ref target's
/// `oid`, each decided by the proxy as a chat's read of its own repo.
#[test]
fn purlis_s_mergeability_and_rollup_reads_are_carried_on_the_chats_repo() {
    purlis_core::unsteered!();
    let s = scene();
    let mergeability = include_str!("../../src/forge/github/queries/open_mergeability.graphql");
    let out = s.send(
        "POST",
        "api.github.com",
        "/graphql",
        &graphql(
            mergeability,
            serde_json::json!({"owner": "acme", "name": "app", "first": purlis_core::forge::pr::OPEN_MERGEABILITY_LISTED}),
        ),
    );
    assert!(forwarded(&out), "{out:?}");
    // The query gl-refresh sends, as it sends it: the file ROLLUP_QUERY is.
    let rollup = include_str!("../../src/forge/github/queries/ci_rollup.graphql");
    let out = s.send(
        "POST",
        "api.github.com",
        "/graphql",
        &graphql(
            rollup,
            serde_json::json!({"owner": "acme", "name": "app", "ref": "charter/save"}),
        ),
    );
    assert!(forwarded(&out), "{out:?}");
}
