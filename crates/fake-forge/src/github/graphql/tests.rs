// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! GitHub's GraphQL as the fake executes it, each test driven through [`Upstream::send`] as the
//! listener drives the fake. Time is the fake's own clock: no test reads or waits on the wall.

use base64::Engine as _;
use serde_json::{Value, json};

use super::super::tests::Fx;

const GRAPHQL: &str = "https://api.github.com/graphql";

impl Fx {
    /// `query` with `variables`, as `gh` posts it: the answer's whole body.
    fn graphql(&self, query: &str, variables: &Value) -> Value {
        let body = json!({"query": query, "variables": variables});
        let answer = self.send("POST", GRAPHQL, vec![], body.to_string().as_bytes());
        assert_eq!(answer.status, 200, "{}", answer.body);
        answer.body
    }

    /// `query` with `variables`, which must answer with no error: its `data`.
    fn data(&self, query: &str, variables: &Value) -> Value {
        let body = self.graphql(query, variables);
        assert!(body.get("errors").is_none(), "{body:#}");
        body["data"].clone()
    }

    /// A branch `fix` one commit ahead of `main`, a pull request #1 from it with the label
    /// `bug`, a comment and a milestone, and an issue #2.
    fn seeded(&self) {
        self.branch("fix", "fix.txt", "fixed\n");
        assert_eq!(self.open_pull("fix"), 1);
        let made = self.call("POST", "milestones", &json!({"title": "M1"}));
        assert_eq!(made.status, 201, "{}", made.body);
        let patched = self.call(
            "PATCH",
            "issues/1",
            &json!({"labels": ["bug"], "milestone": 1}),
        );
        assert_eq!(patched.status, 200, "{}", patched.body);
        let commented = self.call("POST", "issues/1/comments", &json!({"body": "looks good"}));
        assert_eq!(commented.status, 201, "{}", commented.body);
        self.open_issue("An issue");
    }
}

/// The first error of `body`, which must have one.
fn first_error(body: &Value) -> &Value {
    let error = &body["errors"][0];
    assert!(error.is_object(), "an error: {body:#}");
    error
}

/// What `gh` itself was captured sending (`tests/fixtures/one-login-graphql/README.md`).
fn captured() -> Vec<Value> {
    let text = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/one-login-graphql/gh-captured.json"),
    )
    .expect("the captured documents");
    let documents: Vec<Value> = serde_json::from_str(&text).expect("JSON");
    assert!(documents.len() >= 11, "{}", documents.len());
    documents
}

// ---- the executor ----

#[test]
fn every_document_gh_was_captured_sending_executes_with_no_error() {
    let fx = Fx::new();
    fx.seeded();
    let documents = captured();
    let mut answers = Vec::new();
    for document in &documents {
        let body = fx.graphql(
            document["query"].as_str().expect("a query"),
            &document["variables"],
        );
        assert!(
            body.get("errors").is_none() && body["data"].is_object(),
            "{}:\n{body:#}",
            document["command"]
        );
        answers.push(body["data"].clone());
    }
    // What `gh` reads from each, so an empty answer cannot pass for a right one.
    assert_eq!(answers[0]["viewer"]["login"], "octocat");
    let listed = &answers[1]["repository"]["pullRequests"];
    assert_eq!(listed["totalCount"], 1, "{listed:#}");
    assert_eq!(listed["nodes"][0]["number"], 1);
    assert_eq!(listed["nodes"][0]["headRefName"], "fix");
    assert_eq!(listed["nodes"][0]["state"], "OPEN");
    let viewed = &answers[2]["repository"]["pullRequest"];
    assert_eq!(viewed["title"], "Pull fix");
    assert_eq!(viewed["labels"]["nodes"][0]["name"], "bug");
    assert_eq!(viewed["milestone"]["title"], "M1");
    assert_eq!(viewed["comments"]["nodes"][0]["body"], "looks good");
    assert_eq!(viewed["baseRefName"], "main");
    assert_eq!(viewed["id"], "PR_1");
    assert_eq!(answers[4]["repository"]["pullRequest"]["id"], "PR_1");
    let fields = answers[6]["PullRequest"]["fields"]
        .as_array()
        .expect("the fields");
    assert!(fields.iter().any(|f| f["name"] == "mergeQueueEntry"));
    let issues = &answers[7]["repository"]["issues"];
    assert_eq!(issues["totalCount"], 1, "only issues: {issues:#}");
    assert_eq!(issues["nodes"][0]["number"], 2);
    assert_eq!(
        answers[8]["repository"]["issue"]["__typename"],
        "PullRequest"
    );
    assert_eq!(answers[10]["repository"]["owner"]["login"], "acme");
    fx.no_unknown();
}

/// What the real-`gh` listener test meets: the same documents against a repo with nothing in it
/// answer GitHub's `NOT_FOUND` where they name a number, and never an unknown row, which that
/// test fails on.
#[test]
fn every_document_gh_was_captured_sending_leaves_no_unknown_row_on_an_empty_repo() {
    let fx = Fx::new();
    for document in captured() {
        let body = fx.graphql(
            document["query"].as_str().expect("a query"),
            &document["variables"],
        );
        for error in body["errors"].as_array().into_iter().flatten() {
            assert_eq!(
                error["type"], "NOT_FOUND",
                "{}: {body:#}",
                document["command"]
            );
        }
    }
    fx.no_unknown();
}

#[test]
fn an_alias_a_fragment_on_a_parent_repo_and_a_null_variable_resolve() {
    let fx = Fx::new();
    fx.seeded();
    // `gh`'s repo network query (#7485's `pr create`): an alias per repo, a fragment spread on
    // the repo and again on its parent, and a cursor variable sent as null.
    let data = fx.data(
        "fragment repo on Repository { id name owner { login } viewerPermission \
         defaultBranchRef { name } isPrivate }
         query RepositoryNetwork($endCursor: String) {
           viewer { login }
           repo_000: repository(owner: \"acme\", name: \"app\") {
             ...repo
             parent { ...repo }
             open: pullRequests(first: 10, after: $endCursor, states: [OPEN]) { totalCount }
           }
         }",
        &json!({"endCursor": null}),
    );
    assert_eq!(data["viewer"]["login"], "octocat");
    let repo = &data["repo_000"];
    assert_eq!(repo["id"], "R_acme_app");
    assert_eq!(repo["owner"]["login"], "acme");
    assert_eq!(repo["defaultBranchRef"]["name"], "main");
    assert_eq!(repo["parent"], Value::Null);
    assert_eq!(repo["open"]["totalCount"], 1);
    // `gh pr list --author` (#7680): a search whose cursor variable is left out altogether.
    let data = fx.data(
        "query PullRequestSearch($q: String!, $limit: Int!, $endCursor: String) {
           search(query: $q, type: ISSUE, first: $limit, after: $endCursor) {
             issueCount
             nodes { ...on PullRequest { number headRefName } }
             pageInfo { hasNextPage endCursor }
           }
         }",
        &json!({"q": "repo:acme/app is:pr is:open author:octocat", "limit": 30}),
    );
    assert_eq!(data["search"]["issueCount"], 1);
    assert_eq!(
        data["search"]["nodes"],
        json!([{"number": 1, "headRefName": "fix"}])
    );
    fx.no_unknown();
}

#[test]
fn a_field_outside_the_schema_is_githubs_own_error_and_no_data() {
    let fx = Fx::new();
    let body = fx.graphql(
        "query { repository(owner: \"acme\", name: \"app\") { name nope } }",
        &json!({}),
    );
    let error = first_error(&body);
    assert_eq!(
        error["message"],
        "Field 'nope' doesn't exist on type 'Repository'"
    );
    assert_eq!(error["extensions"]["code"], "undefinedField");
    assert_eq!(error["extensions"]["typeName"], "Repository");
    assert_eq!(error["locations"], json!([{"line": 1, "column": 55}]));
    assert!(body.get("data").is_none(), "{body:#}");
    // An argument the field does not take, and one it needs left out, are GitHub's too.
    let body = fx.graphql(
        "{ repository(owner: \"acme\", name: \"app\", colour: 1) { pullRequest { id } } }",
        &json!({}),
    );
    let messages: Vec<&str> = body["errors"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|e| e["message"].as_str())
        .collect();
    assert_eq!(
        messages,
        [
            "Field 'repository' doesn't accept argument 'colour'",
            "Field 'pullRequest' is missing required arguments: number",
        ]
    );
    // The unknown-path rule is for what the fake does not model; this is GitHub's answer.
    fx.no_unknown();
}

#[test]
fn a_schema_field_with_no_resolver_is_an_error_naming_it_never_a_silent_null() {
    let fx = Fx::new();
    let body = fx.graphql(
        "{ repository(owner: \"acme\", name: \"app\") { name securityPolicyUrl } }",
        &json!({}),
    );
    let error = first_error(&body);
    assert!(
        error["message"]
            .as_str()
            .unwrap()
            .contains("Repository.securityPolicyUrl"),
        "{body:#}"
    );
    assert_eq!(error["path"], json!(["repository", "securityPolicyUrl"]));
    assert_eq!(
        body["data"],
        json!({"repository": {"name": "app", "securityPolicyUrl": null}})
    );
    assert_eq!(
        fx.forge.unknown(),
        ["POST api.github.com/graphql Repository.securityPolicyUrl"]
    );
    // A non-null field's null goes up to the nearest field that may be null, as the
    // specification has it: here the repository itself.
    let body = fx.graphql(
        "{ repository(owner: \"acme\", name: \"app\") { name stargazerCount } }",
        &json!({}),
    );
    assert!(
        first_error(&body)["message"]
            .as_str()
            .unwrap()
            .contains("Repository.stargazerCount"),
        "{body:#}"
    );
    assert_eq!(body["data"], json!({"repository": null}));
}

#[test]
fn an_argument_value_the_fake_does_not_model_is_an_error_naming_it() {
    let fx = Fx::new();
    fx.seeded();
    let body = fx.graphql(
        "{ repository(owner: \"acme\", name: \"app\") { issues(first: 5, filterBy: {mentioned: \"x\"}) { totalCount } } }",
        &json!({}),
    );
    let error = first_error(&body);
    assert!(
        error["message"].as_str().unwrap().contains("mentioned"),
        "{body:#}"
    );
    assert_eq!(fx.forge.unknown().len(), 1, "{:?}", fx.forge.unknown());
}

#[test]
fn several_operations_run_the_one_operation_name_names() {
    let fx = Fx::new();
    let document = "query A { viewer { login } } query B { repository(owner: \"acme\", name: \"app\") { name } }";
    let body = json!({"query": document, "operationName": "B"});
    let answer = fx.send("POST", GRAPHQL, vec![], body.to_string().as_bytes());
    assert_eq!(
        answer.body,
        json!({"data": {"repository": {"name": "app"}}})
    );
    let unnamed = fx.graphql(document, &json!({}));
    assert_eq!(
        first_error(&unnamed)["message"],
        "An operation name is required"
    );
}

#[test]
fn a_missing_non_null_variable_is_githubs_invalid_value_error() {
    let fx = Fx::new();
    let body = fx.graphql(
        "query($owner: String!) { repository(owner: $owner, name: \"app\") { name } }",
        &json!({}),
    );
    assert_eq!(
        first_error(&body)["message"],
        "Variable $owner of type String! was provided invalid value"
    );
    assert!(body.get("data").is_none(), "{body:#}");
}

#[test]
fn a_connection_asked_for_its_nodes_needs_first_or_last_and_at_most_a_hundred() {
    let fx = Fx::new();
    let body = fx.graphql(
        "{ repository(owner: \"acme\", name: \"app\") { pullRequests { nodes { number } } } }",
        &json!({}),
    );
    assert_eq!(
        first_error(&body)["message"],
        "You must provide a `first` or `last` value to properly paginate the `pullRequests` connection."
    );
    let body = fx.graphql(
        "{ repository(owner: \"acme\", name: \"app\") { pullRequests(first: 101) { nodes { number } } } }",
        &json!({}),
    );
    assert_eq!(
        first_error(&body)["message"],
        "Requesting 101 records on the `pullRequests` connection exceeds the `first` limit of 100 records."
    );
}

// ---- reads ----

#[test]
fn a_repository_the_fake_does_not_serve_and_a_missing_number_are_not_found() {
    let fx = Fx::new();
    fx.seeded();
    let body = fx.graphql(
        "{ repository(owner: \"acme\", name: \"other\") { name } }",
        &json!({}),
    );
    assert_eq!(body["data"], json!({"repository": null}));
    let error = first_error(&body);
    assert_eq!(error["type"], "NOT_FOUND");
    assert_eq!(
        error["message"],
        "Could not resolve to a Repository with the name 'acme/other'."
    );
    let body = fx.graphql(
        "{ repository(owner: \"acme\", name: \"app\") { pullRequest(number: 2) { id } issue(number: 1) { id } } }",
        &json!({}),
    );
    let messages: Vec<&str> = body["errors"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|e| e["message"].as_str())
        .collect();
    assert_eq!(
        messages,
        [
            "Could not resolve to a PullRequest with the number of 2.",
            "Could not resolve to an Issue with the number of 1.",
        ],
        "an issue is no pull request, and a pull request is no issue, by number"
    );
    assert_eq!(
        body["data"],
        json!({"repository": {"pullRequest": null, "issue": null}})
    );
}

#[test]
fn pull_requests_are_listed_by_state_head_and_base_and_paged_by_cursor() {
    let fx = Fx::new();
    for name in ["a", "b", "c"] {
        fx.branch(name, &format!("{name}.txt"), name);
        fx.open_pull(name);
    }
    let closed = fx.call("PATCH", "pulls/2", &json!({"state": "closed"}));
    assert_eq!(closed.status, 200);
    let page = |after: Value| {
        fx.data(
            "query($after: String) { repository(owner: \"acme\", name: \"app\") {
               pullRequests(first: 2, after: $after, states: [OPEN, CLOSED],
                            orderBy: {field: CREATED_AT, direction: DESC}) {
                 totalCount nodes { number state } pageInfo { hasNextPage endCursor }
               } } }",
            &json!({ "after": after }),
        )["repository"]["pullRequests"]
            .clone()
    };
    let first = page(Value::Null);
    assert_eq!(first["totalCount"], 3);
    assert_eq!(
        first["nodes"],
        json!([{"number": 3, "state": "OPEN"}, {"number": 2, "state": "CLOSED"}])
    );
    assert_eq!(first["pageInfo"]["hasNextPage"], true);
    let second = page(first["pageInfo"]["endCursor"].clone());
    assert_eq!(second["nodes"], json!([{"number": 1, "state": "OPEN"}]));
    assert_eq!(second["pageInfo"]["hasNextPage"], false);
    let by_head = fx.data(
        "{ repository(owner: \"acme\", name: \"app\") { pullRequests(first: 5, headRefName: \"c\", baseRefName: \"main\") { nodes { number } } } }",
        &json!({}),
    );
    assert_eq!(
        by_head["repository"]["pullRequests"]["nodes"],
        json!([{"number": 3}])
    );
    let open = fx.data(
        "{ repository(owner: \"acme\", name: \"app\") { pullRequests(states: OPEN, last: 1) { nodes { number } } } }",
        &json!({}),
    );
    assert_eq!(
        open["repository"]["pullRequests"]["nodes"],
        json!([{"number": 3}]),
        "one enum where a list is asked for is a list of one, and `last` takes the end"
    );
}

#[test]
fn mergeable_is_unknown_on_the_first_read_and_the_answer_after_a_clock_tick() {
    let fx = Fx::new();
    fx.seeded();
    let read = || {
        fx.data(
            "{ repository(owner: \"acme\", name: \"app\") { pullRequest(number: 1) { mergeable mergeStateStatus additions changedFiles commits(first: 5) { totalCount nodes { commit { oid messageHeadline } } } } } }",
            &json!({}),
        )["repository"]["pullRequest"]
            .clone()
    };
    let first = read();
    assert_eq!(first["mergeable"], "UNKNOWN");
    assert_eq!(first["mergeStateStatus"], "UNKNOWN");
    assert_eq!(first["additions"], 1);
    assert_eq!(first["changedFiles"], 1);
    assert_eq!(first["commits"]["totalCount"], 1);
    assert_eq!(
        first["commits"]["nodes"][0]["commit"]["oid"],
        fx.forge.tip("fix").unwrap().as_str()
    );
    assert_eq!(
        first["commits"]["nodes"][0]["commit"]["messageHeadline"],
        "change fix.txt"
    );
    fx.tick();
    let later = read();
    assert_eq!(later["mergeable"], "MERGEABLE");
    assert_eq!(later["mergeStateStatus"], "CLEAN");
}

#[test]
fn issues_are_listed_by_state_label_and_author_and_an_issue_reads_its_sub_issues() {
    let fx = Fx::new();
    fx.seeded();
    let three = fx.open_issue("Child");
    let added = fx.call(
        "POST",
        "issues/2/sub_issues",
        &json!({"sub_issue_id": three["id"]}),
    );
    assert_eq!(added.status, 201, "{}", added.body);
    let labelled = fx.call("POST", "issues/3/labels", &json!({"labels": ["bug"]}));
    assert_eq!(labelled.status, 200);
    let data = fx.data(
        "{ repository(owner: \"acme\", name: \"app\") {
             bug: issues(first: 10, labels: [\"bug\"]) { nodes { number } }
             mine: issues(first: 10, filterBy: {createdBy: \"octocat\", assignee: null}) { totalCount }
             theirs: issues(first: 10, filterBy: {createdBy: \"hubot\"}) { totalCount }
             issue(number: 2) {
               title state stateReason
               subIssues(first: 10) { totalCount nodes { number parent { number } } }
               subIssuesSummary { total completed percentCompleted }
               repository { nameWithOwner }
             }
         } }",
        &json!({}),
    );
    let repo = &data["repository"];
    assert_eq!(
        repo["bug"]["nodes"],
        json!([{"number": 3}]),
        "PR 1 is no issue"
    );
    assert_eq!(repo["mine"]["totalCount"], 2);
    assert_eq!(repo["theirs"]["totalCount"], 0);
    let issue = &repo["issue"];
    assert_eq!(issue["state"], "OPEN");
    assert_eq!(issue["stateReason"], Value::Null);
    assert_eq!(
        issue["subIssues"],
        json!({"totalCount": 1, "nodes": [{"number": 3, "parent": {"number": 2}}]})
    );
    assert_eq!(
        issue["subIssuesSummary"],
        json!({"total": 1, "completed": 0, "percentCompleted": 0})
    );
    assert_eq!(issue["repository"]["nameWithOwner"], "acme/app");
}

#[test]
fn issue_or_pull_request_answers_the_concrete_type_its_fragments_select_on() {
    let fx = Fx::new();
    fx.seeded();
    let data = fx.data(
        "{ repository(owner: \"acme\", name: \"app\") {
             one: issueOrPullRequest(number: 1) { __typename ...on PullRequest { headRefName } ...on Issue { stateReason } }
             two: issueOrPullRequest(number: 2) { __typename ...on PullRequest { headRefName } ...on Issue { stateReason } }
         } }",
        &json!({}),
    );
    assert_eq!(
        data["repository"],
        json!({
            "one": {"__typename": "PullRequest", "headRefName": "fix"},
            "two": {"__typename": "Issue", "stateReason": null},
        })
    );
}

#[test]
fn search_reads_its_query_with_the_rest_searchs_matcher() {
    let fx = Fx::new();
    fx.seeded();
    let data = fx.data(
        "{ prs: search(query: \"repo:acme/app is:pr label:bug\", type: ISSUE, first: 10) {
             issueCount edges { cursor node { __typename ...on PullRequest { number } } } }
           issues: search(query: \"repo:acme/app is:issue\", type: ISSUE, first: 10) {
             issueCount nodes { ...on Issue { number } } } }",
        &json!({}),
    );
    assert_eq!(data["prs"]["issueCount"], 1);
    assert_eq!(
        data["prs"]["edges"][0]["node"],
        json!({"__typename": "PullRequest", "number": 1})
    );
    assert_eq!(data["issues"]["nodes"], json!([{"number": 2}]));
    // No review is ever requested in the fake (#9041).
    let data = fx.data(
        "{ search(query: \"repo:acme/app review-requested:octocat\", type: ISSUE, first: 10) { issueCount } }",
        &json!({}),
    );
    assert_eq!(data["search"]["issueCount"], 0);
    // A term the matcher does not model is the unknown-path rule's, as on REST.
    let body = fx.graphql(
        "{ search(query: \"repo:acme/app involves:octocat\", type: ISSUE, first: 10) { issueCount } }",
        &json!({}),
    );
    assert!(
        first_error(&body)["message"]
            .as_str()
            .unwrap()
            .contains("involves:octocat"),
        "{body:#}"
    );
    assert_eq!(fx.forge.unknown().len(), 1);
    // A repo GitHub would not find is its own error.
    let body = fx.graphql(
        "{ search(query: \"repo:acme/other\", type: ISSUE, first: 10) { issueCount } }",
        &json!({}),
    );
    assert!(
        first_error(&body)["message"]
            .as_str()
            .unwrap()
            .starts_with("The listed users and repositories cannot be searched"),
        "{body:#}"
    );
}

#[test]
fn node_reads_an_object_by_its_id_and_an_unknown_id_is_not_found() {
    let fx = Fx::new();
    fx.seeded();
    let data = fx.data(
        "query($ids: [ID!]!) {
           pr: node(id: \"PR_1\") { __typename id ...on PullRequest { number title } }
           issue: node(id: \"I_2\") { ...on Issue { number title } }
           repo: node(id: \"R_acme_app\") { ...on Repository { nameWithOwner } }
           nodes(ids: $ids) { id }
         }",
        &json!({"ids": ["PR_1", "I_2"]}),
    );
    assert_eq!(
        data["pr"],
        json!({"__typename": "PullRequest", "id": "PR_1", "number": 1, "title": "Pull fix"})
    );
    assert_eq!(data["issue"], json!({"number": 2, "title": "An issue"}));
    assert_eq!(data["repo"]["nameWithOwner"], "acme/app");
    assert_eq!(data["nodes"], json!([{"id": "PR_1"}, {"id": "I_2"}]));
    let body = fx.graphql("{ node(id: \"PR_9\") { id } }", &json!({}));
    assert_eq!(body["data"], json!({"node": null}));
    assert_eq!(
        first_error(&body)["message"],
        "Could not resolve to a node with the global id of 'PR_9'"
    );
}

#[test]
fn an_empty_merge_queue_reads_empty_and_milestones_are_read() {
    let fx = Fx::new();
    fx.seeded();
    let data = fx.data(
        "{ repository(owner: \"acme\", name: \"app\") {
             mergeQueue(branch: \"main\") { url entries(first: 10) { totalCount nodes { position } } }
             milestones(first: 10, states: OPEN) { nodes { number title state } }
             milestone(number: 1) { title }
             labels(first: 2) { totalCount nodes { name } }
             viewerPermission defaultBranchRef { name target { oid } }
         } }",
        &json!({}),
    );
    let repo = &data["repository"];
    assert_eq!(
        repo["mergeQueue"]["entries"],
        json!({"totalCount": 0, "nodes": []})
    );
    assert_eq!(
        repo["milestones"]["nodes"],
        json!([{"number": 1, "title": "M1", "state": "OPEN"}])
    );
    assert_eq!(repo["milestone"]["title"], "M1");
    assert_eq!(repo["labels"]["totalCount"], 9);
    assert_eq!(
        repo["defaultBranchRef"]["target"]["oid"],
        fx.forge.tip("main").unwrap().as_str()
    );
}

/// `gh pr edit --add-label` (gh 2.106) first lists the repo's labels by name
/// (`orderBy: {field: NAME, direction: ASC}`) to find each one's id (#8023).
#[test]
fn a_repos_labels_are_listed_in_the_order_asked_for() {
    let fx = Fx::new();
    fx.seeded();
    let made = fx.call(
        "POST",
        "labels",
        &json!({"name": "a-first", "color": "ededed"}),
    );
    assert_eq!(made.status, 201, "POST labels");
    let data = fx.data(
        "{ repository(owner: \"acme\", name: \"app\") {
             byName: labels(first: 3, orderBy: {field: NAME, direction: ASC}) { nodes { name } }
             last: labels(first: 1, orderBy: {direction: DESC, field: NAME}) { nodes { name } }
             newest: labels(first: 1, orderBy: {field: CREATED_AT, direction: DESC}) { nodes { name } }
         } }",
        &json!({}),
    );
    let names = |key: &str| {
        data["repository"][key]["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n["name"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(names("byName"), ["a-first", "bug", "documentation"]);
    assert_eq!(names("last"), ["wontfix"]);
    assert_eq!(names("newest"), ["a-first"]);
}

#[test]
fn type_introspection_answers_from_the_schema() {
    let fx = Fx::new();
    let data = fx.data(
        "{ PullRequest: __type(name: \"PullRequest\") { kind fields { name } }
           all: __type(name: \"PullRequest\") { fields(includeDeprecated: true) { name isDeprecated } }
           Input: __type(name: \"CreatePullRequestInput\") { inputFields { name type { kind ofType { name } } } }
           States: __type(name: \"PullRequestState\") { enumValues { name } }
           __schema { queryType { name } mutationType { name } } }",
        &json!({}),
    );
    assert_eq!(data["PullRequest"]["kind"], "OBJECT");
    let current = data["PullRequest"]["fields"].as_array().unwrap();
    let all = data["all"]["fields"].as_array().unwrap();
    assert!(current.iter().any(|f| f["name"] == "headRefName"));
    assert!(
        all.len() > current.len(),
        "a deprecated field is listed only when asked for"
    );
    assert!(all.iter().any(|f| f["isDeprecated"] == true));
    let inputs = data["Input"]["inputFields"].as_array().unwrap();
    let title = inputs.iter().find(|f| f["name"] == "title").unwrap();
    assert_eq!(
        title["type"],
        json!({"kind": "NON_NULL", "ofType": {"name": "String"}})
    );
    assert_eq!(
        data["States"]["enumValues"],
        json!([{"name": "CLOSED"}, {"name": "MERGED"}, {"name": "OPEN"}])
    );
    assert_eq!(
        data["__schema"],
        json!({"queryType": {"name": "Query"}, "mutationType": {"name": "Mutation"}})
    );
}

// ---- mutations ----

#[test]
fn create_pull_request_makes_one_rest_reads_back_and_githubs_refusal_is_an_error() {
    let fx = Fx::new();
    fx.branch("fix", "fix.txt", "fixed\n");
    let create = "mutation PullRequestCreate($input: CreatePullRequestInput!) {
                    createPullRequest(input: $input) { clientMutationId pullRequest { id number url isDraft } } }";
    let input = json!({"input": {"repositoryId": "R_acme_app", "baseRefName": "main", "headRefName": "fix", "title": "t", "body": "b", "draft": true, "clientMutationId": "m1"}});
    let data = fx.data(create, &input);
    assert_eq!(
        data["createPullRequest"],
        json!({"clientMutationId": "m1", "pullRequest": {"id": "PR_1", "number": 1, "url": "https://github.com/acme/app/pull/1", "isDraft": true}})
    );
    let read = fx.get("pulls/1");
    assert_eq!(read.body["title"], "t");
    assert_eq!(read.body["draft"], true);
    let again = fx.graphql(create, &input);
    assert_eq!(again["data"], json!({"createPullRequest": null}));
    let error = first_error(&again);
    assert_eq!(error["type"], "UNPROCESSABLE");
    assert_eq!(
        error["message"],
        "A pull request already exists for acme:fix."
    );
    assert_eq!(error["path"], json!(["createPullRequest"]));
    let elsewhere = fx.graphql(
        create,
        &json!({"input": {"repositoryId": "R_other", "baseRefName": "main", "headRefName": "fix", "title": "t"}}),
    );
    assert_eq!(
        first_error(&elsewhere)["message"],
        "Could not resolve to a node with the global id of 'R_other'"
    );
}

#[test]
fn an_input_field_the_input_type_does_not_have_is_an_invalid_variable() {
    let fx = Fx::new();
    let body = fx.graphql(
        "mutation($input: CreatePullRequestInput!) { createPullRequest(input: $input) { clientMutationId } }",
        &json!({"input": {"repositoryId": "R_acme_app", "baseRefName": "main", "headRefName": "fix", "title": "t", "colour": "red"}}),
    );
    let error = first_error(&body);
    assert_eq!(
        error["message"],
        "Variable $input of type CreatePullRequestInput! was provided invalid value for colour (Field is not defined on CreatePullRequestInput)"
    );
    assert!(body.get("data").is_none());
}

#[test]
fn update_mark_ready_comment_and_close_change_the_model_rest_reads() {
    let fx = Fx::new();
    fx.branch("fix", "fix.txt", "fixed\n");
    fx.branch("next", "next.txt", "next\n");
    let made = fx.call(
        "POST",
        "pulls",
        &json!({"title": "t", "head": "fix", "base": "main", "draft": true}),
    );
    assert_eq!(made.status, 201);
    let data = fx.data(
        "mutation { updatePullRequest(input: {pullRequestId: \"PR_1\", title: \"renamed\", body: \"new body\", labelIds: [\"LA_101\"]}) {
             pullRequest { title body labels(first: 5) { nodes { name } } } } }",
        &json!({}),
    );
    assert_eq!(
        data["updatePullRequest"]["pullRequest"],
        json!({"title": "renamed", "body": "new body", "labels": {"nodes": [{"name": "bug"}]}})
    );
    let data = fx.data(
        "mutation { markPullRequestReadyForReview(input: {pullRequestId: \"PR_1\"}) { pullRequest { isDraft } } }",
        &json!({}),
    );
    assert_eq!(
        data["markPullRequestReadyForReview"]["pullRequest"]["isDraft"],
        false
    );
    let data = fx.data(
        "mutation { addComment(input: {subjectId: \"PR_1\", body: \"see #1\"}) {
             commentEdge { node { body author { login } } } subject { id } } }",
        &json!({}),
    );
    assert_eq!(
        data["addComment"],
        json!({"commentEdge": {"node": {"body": "see #1", "author": {"login": "octocat"}}}, "subject": {"id": "PR_1"}})
    );
    let data = fx.data(
        "mutation { closePullRequest(input: {pullRequestId: \"PR_1\"}) { pullRequest { state closed } } }",
        &json!({}),
    );
    assert_eq!(
        data["closePullRequest"]["pullRequest"],
        json!({"state": "CLOSED", "closed": true})
    );
    let read = fx.get("pulls/1");
    assert_eq!(read.body["title"], "renamed");
    assert_eq!(read.body["draft"], false);
    assert_eq!(read.body["state"], "closed");
    assert_eq!(read.body["labels"][0]["name"], "bug");
    let comments = fx.get("issues/1/comments");
    assert_eq!(comments.body[0]["body"], "see #1");
    fx.no_unknown();
}

#[test]
fn create_issue_makes_one_with_its_labels_and_milestone() {
    let fx = Fx::new();
    let made = fx.call("POST", "milestones", &json!({"title": "M1"}));
    assert_eq!(made.status, 201);
    let data = fx.data(
        "mutation IssueCreate($input: CreateIssueInput!) { createIssue(input: $input) { issue { id number url } } }",
        &json!({"input": {"repositoryId": "R_acme_app", "title": "t", "body": "b", "labelIds": ["LA_101"], "milestoneId": "MI_1", "assigneeIds": []}}),
    );
    assert_eq!(
        data["createIssue"]["issue"],
        json!({"id": "I_1", "number": 1, "url": "https://github.com/acme/app/issues/1"})
    );
    let read = fx.get("issues/1");
    assert_eq!(read.body["labels"][0]["name"], "bug");
    assert_eq!(read.body["milestone"]["number"], 1);
    let typed = fx.graphql(
        "mutation { createIssue(input: {repositoryId: \"R_acme_app\", title: \"t\", issueTypeId: \"IT_1\"}) { clientMutationId } }",
        &json!({}),
    );
    assert!(
        first_error(&typed)["message"]
            .as_str()
            .unwrap()
            .contains("issueTypeId"),
        "an issue type is not modelled: {typed:#}"
    );
    assert_eq!(fx.get("issues/2").status, 404, "and nothing was made");
}

#[test]
fn the_pull_request_template_is_read_from_the_default_branch_and_an_absent_one_is_none() {
    let fx = Fx::new();
    let templates = "{ repository(owner: \"acme\", name: \"app\") { pullRequestTemplates { body filename } issueTemplates { name } contactLinks { name } } }";
    assert_eq!(
        fx.data(templates, &json!({}))["repository"],
        json!({"pullRequestTemplates": [], "issueTemplates": [], "contactLinks": []})
    );
    let main = fx.forge.tip("main").unwrap();
    let with = fx.commit(&main, "PULL_REQUEST_TEMPLATE.md", "## What\n");
    fx.set("main", &with);
    assert_eq!(
        fx.data(templates, &json!({}))["repository"]["pullRequestTemplates"],
        json!([{"body": "## What\n", "filename": "PULL_REQUEST_TEMPLATE.md"}])
    );
    fx.no_unknown();
}

#[test]
fn update_pull_request_branch_merges_the_base_into_the_head() {
    let fx = Fx::new();
    let head = fx.branch("fix", "fix.txt", "fixed\n");
    fx.open_pull("fix");
    let main = fx.forge.tip("main").unwrap();
    let moved = fx.commit(&main, "other.txt", "other\n");
    fx.set("main", &moved);
    let stale = fx.graphql(
        "mutation { updatePullRequestBranch(input: {pullRequestId: \"PR_1\", expectedHeadOid: \"0000000000000000000000000000000000000000\"}) { pullRequest { headRefOid } } }",
        &json!({}),
    );
    assert_eq!(
        first_error(&stale)["message"],
        "expected head sha didn't match current head ref."
    );
    let data = fx.data(
        &format!(
            "mutation {{ updatePullRequestBranch(input: {{pullRequestId: \"PR_1\", expectedHeadOid: \"{head}\"}}) {{ pullRequest {{ headRefOid }} }} }}"
        ),
        &json!({}),
    );
    let new_head = fx.forge.tip("fix").unwrap();
    assert_ne!(new_head, head);
    assert_eq!(
        data["updatePullRequestBranch"]["pullRequest"]["headRefOid"],
        new_head.as_str()
    );
    let rebase = fx.graphql(
        "mutation { updatePullRequestBranch(input: {pullRequestId: \"PR_1\", updateMethod: REBASE}) { clientMutationId } }",
        &json!({}),
    );
    assert!(
        first_error(&rebase)["message"]
            .as_str()
            .unwrap()
            .contains("updateMethod"),
        "a rebase is not modelled: {rebase:#}"
    );
}

/// What `gh pr update-branch` of gh 2.106 asks first, as journey J1 captured it.
#[test]
fn a_pull_requests_base_ref_is_compared_with_its_head_by_how_far_each_is_ahead() {
    let fx = Fx::new();
    fx.branch("feature/a/b", "fix.txt", "fixed\n");
    fx.open_pull("feature/a/b");
    let compare = |head: &str| {
        fx.data(
            "query($head: String!) { repository(owner: \"acme\", name: \"app\") { pullRequest(number: 1) { baseRef { compare(headRef: $head) { aheadBy, behindBy, status } } } } }",
            &json!({ "head": head }),
        )["repository"]["pullRequest"]["baseRef"]["compare"]
            .clone()
    };
    assert_eq!(
        compare("feature/a/b"),
        json!({"aheadBy": 1, "behindBy": 0, "status": "AHEAD"})
    );
    let main = fx.forge.tip("main").unwrap();
    let moved = fx.commit(&main, "other.txt", "other\n");
    fx.set("main", &moved);
    assert_eq!(
        compare("feature/a/b"),
        json!({"aheadBy": 1, "behindBy": 1, "status": "DIVERGED"})
    );
    assert_eq!(
        compare("main"),
        json!({"aheadBy": 0, "behindBy": 0, "status": "IDENTICAL"})
    );
    assert_eq!(compare("nowhere"), Value::Null);
    fx.no_unknown();
}

/// Why a pull request left the merge queue, as ADR 0128 (amended 2026-12-02) has a chat read it
/// (#8624).
#[test]
fn a_pull_requests_timeline_items_say_why_it_left_the_merge_queue() {
    let fx = Fx::new();
    fx.branch("fix", "fix.txt", "fixed\n");
    fx.open_pull("fix");
    let queue = fx.forge.merge_queue();
    queue.require("main");
    queue.enqueue(1).unwrap();
    queue.dequeue(1).unwrap();
    queue.lift("main");
    assert_eq!(
        queue.enqueue(1),
        Err("Merge queue is not enabled for this branch".to_owned())
    );
    let items = |types: &str| {
        fx.graphql(
            &format!(
                "{{ repository(owner: \"acme\", name: \"app\") {{ pullRequest(number: 1) {{ timelineItems(itemTypes: [{types}], last: 5) {{ totalCount nodes {{ __typename ... on RemovedFromMergeQueueEvent {{ reason actor {{ login }} }} }} }} }} }} }}"
            ),
            &json!({}),
        )
    };
    let removed = items("REMOVED_FROM_MERGE_QUEUE_EVENT");
    assert_eq!(
        removed["data"]["repository"]["pullRequest"]["timelineItems"],
        json!({"totalCount": 1, "nodes": [{
            "__typename": "RemovedFromMergeQueueEvent",
            "reason": "REMOVED_BY_USER",
            "actor": {"login": "octocat"},
        }]}),
        "{removed:#}"
    );
    let both = items("ADDED_TO_MERGE_QUEUE_EVENT, REMOVED_FROM_MERGE_QUEUE_EVENT");
    assert_eq!(
        both["data"]["repository"]["pullRequest"]["timelineItems"]["totalCount"], 2,
        "{both:#}"
    );
    fx.no_unknown();
    let other = items("RENAMED_TITLE_EVENT");
    assert!(
        first_error(&other)["message"]
            .as_str()
            .unwrap()
            .contains("timelineItems"),
        "{other:#}"
    );
}

/// The forge proxy places a REST relation's numeric issue id by GitHub's first form of node id,
/// `05:Issue<id>` in base64 (ADR 0128).
#[test]
fn an_issue_is_a_node_by_the_first_form_of_its_numeric_ids_node_id() {
    let fx = Fx::new();
    let id = fx.open_issue("one")["id"].as_u64().unwrap();
    let node = |id: u64| {
        fx.graphql(
            "query($id: ID!) { node(id: $id) { __typename ... on Issue { number repository { nameWithOwner } } } }",
            &json!({ "id": base64::engine::general_purpose::STANDARD.encode(format!("05:Issue{id}")) }),
        )
    };
    assert_eq!(
        node(id)["data"]["node"],
        json!({"__typename": "Issue", "number": 1, "repository": {"nameWithOwner": "acme/app"}})
    );
    assert_eq!(first_error(&node(1))["type"], "NOT_FOUND");
}

/// The documents transcribed from `gh`'s source (`gh.json`, `gh-detect-status-create.json`):
/// each executes, answering GitHub's own `NOT_FOUND` or `UNPROCESSABLE` where the seeded repo
/// makes it, and the census of what the fake does not model is empty: a free word is searched for
/// since #8834, and `review-requested:` since #9041.
#[test]
fn the_transcribed_documents_execute_and_leave_nothing_unmodelled() {
    let mut unknown = Vec::new();
    for file in ["gh.json", "gh-detect-status-create.json"] {
        let fx = Fx::new();
        fx.seeded();
        let text = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../tests/fixtures/one-login-graphql")
                .join(file),
        )
        .expect("the transcribed documents");
        let documents: Vec<Value> = serde_json::from_str(&text).expect("JSON");
        for document in documents {
            let body = fx.graphql(
                document["query"].as_str().expect("a query"),
                &document["variables"],
            );
            // A failed non-null `search` nulls `data` itself, so only the errors are read.
            for error in body["errors"].as_array().into_iter().flatten() {
                assert!(
                    ["NOT_FOUND", "UNPROCESSABLE", "NOT_MODELLED"]
                        .contains(&error["type"].as_str().unwrap_or_default()),
                    "{}: {body:#}",
                    document["command"]
                );
            }
        }
        unknown.extend(fx.forge.unknown());
    }
    assert_eq!(unknown, [""; 0]);
}

// ---- round 2 (the Fable review of #8998) ----

#[test]
fn a_fragment_that_spreads_itself_is_refused_as_an_infinite_loop_before_it_runs() {
    let fx = Fx::new();
    fx.seeded();
    let body = fx.graphql(
        "{ repository(owner: \"acme\", name: \"app\") { pullRequest(number: 1) { ...F } } }
         fragment F on PullRequest { repository { pullRequest(number: 1) { ...F } } }",
        &json!({}),
    );
    let error = first_error(&body);
    assert_eq!(error["message"], "Fragment F contains an infinite loop");
    assert_eq!(
        error["extensions"],
        json!({"code": "infiniteLoop", "fragmentName": "F"})
    );
    assert!(body.get("data").is_none(), "{body:#}");
    let body = fx.graphql(
        "{ repository(owner: \"acme\", name: \"app\") { pullRequest(number: 1) { ...A } } }
         fragment A on PullRequest { repository { ...B } }
         fragment B on Repository { pullRequest(number: 1) { ...A } }",
        &json!({}),
    );
    let loops: Vec<&Value> = body["errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| &e["message"])
        .collect();
    assert_eq!(
        loops,
        [
            "Fragment A contains an infinite loop",
            "Fragment B contains an infinite loop"
        ],
        "a cycle through two fragments names each: {body:#}"
    );
}

#[test]
fn a_document_nested_past_the_depth_bound_is_an_error_never_a_crash() {
    let fx = Fx::new();
    fx.seeded();
    // The parser bounds nesting in the text, so the depth comes from a chain of 40 fragments,
    // none spreading itself, each a pull request's repository and its pull request again: past
    // 80 objects deep.
    let mut query = String::from(
        "{ repository(owner: \"acme\", name: \"app\") { pullRequest(number: 1) { ...F0 } } }",
    );
    for i in 0..40 {
        query.push_str(&format!(
            " fragment F{i} on PullRequest {{ number repository {{ pullRequest(number: 1) {{ ...F{} }} }} }}",
            i + 1
        ));
    }
    query.push_str(" fragment F40 on PullRequest { number }");
    let body = fx.graphql(&query, &json!({}));
    let error = first_error(&body);
    assert_eq!(
        error["message"], "the fake forge stops executing at a depth of 64 objects",
        "{body:#}"
    );
    assert!(body["data"]["repository"]["pullRequest"].is_object());
}

#[test]
fn a_document_that_fans_out_past_the_field_budget_is_one_error_and_stops() {
    let fx = Fx::new();
    fx.seeded();
    // Depth alone bounds nothing here: each of 20 fragments spreads the next twice under two
    // aliases, so the document asks for some 2^20 pull requests, well inside the depth bound.
    let mut query = String::from(
        "{ repository(owner: \"acme\", name: \"app\") { pullRequest(number: 1) { ...F0 } } }",
    );
    for i in 0..20 {
        let next = i + 1;
        query.push_str(&format!(
            " fragment F{i} on PullRequest {{ a: repository {{ pullRequest(number: 1) {{ ...F{next} }} }} b: repository {{ pullRequest(number: 1) {{ ...F{next} }} }} }}"
        ));
    }
    query.push_str(" fragment F20 on PullRequest { number }");

    let body = fx.graphql(&query, &json!({}));

    let errors = body["errors"].as_array().expect("errors");
    assert_eq!(
        errors.len(),
        1,
        "one error, and execution stopped: {errors:#?}"
    );
    assert_eq!(errors[0]["type"], "NOT_MODELLED", "{errors:#?}");
    assert_eq!(
        errors[0]["message"],
        "the fake forge does not model a document that resolves more than 1000000 fields"
    );
    assert_eq!(
        fx.forge.unknown(),
        ["POST api.github.com/graphql a document that resolves more than 1000000 fields"]
    );
}

/// graphql-js's `getIntrospectionQuery()` (v16, its defaults), which codegen tools and GraphiQL
/// send: the whole schema, each type reference nine levels deep.
const INTROSPECTION_QUERY: &str = "
query IntrospectionQuery {
  __schema {
    queryType { name }
    mutationType { name }
    subscriptionType { name }
    types { ...FullType }
    directives { name description locations args { ...InputValue } }
  }
}
fragment FullType on __Type {
  kind name description
  fields(includeDeprecated: true) {
    name description args { ...InputValue } type { ...TypeRef } isDeprecated deprecationReason
  }
  inputFields { ...InputValue }
  interfaces { ...TypeRef }
  enumValues(includeDeprecated: true) { name description isDeprecated deprecationReason }
  possibleTypes { ...TypeRef }
}
fragment InputValue on __InputValue { name description type { ...TypeRef } defaultValue }
fragment TypeRef on __Type {
  kind name ofType { kind name ofType { kind name ofType { kind name ofType { kind name
  ofType { kind name ofType { kind name ofType { kind name ofType { kind name } } } } } } } }
}
";

#[test]
fn a_full_introspection_query_answers_the_whole_schema_within_the_field_budget() {
    let fx = Fx::new();

    let data = fx.data(INTROSPECTION_QUERY, &json!({}));

    let schema = &data["__schema"];
    assert_eq!(schema["queryType"]["name"], "Query");
    assert_eq!(schema["mutationType"]["name"], "Mutation");
    let types = schema["types"].as_array().expect("types");
    assert!(types.len() > 1_000, "{}", types.len());
    let pull = types
        .iter()
        .find(|t| t["name"] == "PullRequest")
        .expect("PullRequest");
    assert_eq!(pull["kind"], "OBJECT");
    let directives: Vec<&str> = schema["directives"]
        .as_array()
        .expect("directives")
        .iter()
        .filter_map(|d| d["name"].as_str())
        .collect();
    for name in ["include", "skip", "deprecated", "requiredCapabilities"] {
        assert!(directives.contains(&name), "{directives:?}");
    }
    let skip = schema["directives"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["name"] == "skip")
        .unwrap();
    assert_eq!(
        skip["locations"],
        json!(["FIELD", "FRAGMENT_SPREAD", "INLINE_FRAGMENT"])
    );
    assert_eq!(skip["args"][0]["name"], "if");
    assert_eq!(skip["args"][0]["type"]["kind"], "NON_NULL");
    fx.no_unknown();
}

#[test]
fn a_null_item_of_a_non_null_list_nulls_the_nullable_list_not_its_parent() {
    let fx = Fx::new();
    fx.seeded();
    // `reactionGroups: [ReactionGroup!]`, whose `subject: Reactable!` the fake does not model.
    let body = fx.graphql(
        "{ repository(owner: \"acme\", name: \"app\") { pullRequest(number: 1) {
             number reactionGroups { content subject { __typename } } } } }",
        &json!({}),
    );
    assert_eq!(
        body["data"]["repository"]["pullRequest"],
        json!({"number": 1, "reactionGroups": null}),
        "{body:#}"
    );
    assert_eq!(
        first_error(&body)["path"],
        json!(["repository", "pullRequest", "reactionGroups", 0, "subject"])
    );
}

#[test]
fn nodes_with_one_unknown_id_is_null_in_its_slot_and_not_found_the_rest_intact() {
    let fx = Fx::new();
    fx.seeded();
    let body = fx.graphql(
        "{ nodes(ids: [\"PR_1\", \"PR_9\", \"I_2\"]) { id } }",
        &json!({}),
    );
    assert_eq!(
        body["data"]["nodes"],
        json!([{"id": "PR_1"}, null, {"id": "I_2"}]),
        "{body:#}"
    );
    let error = first_error(&body);
    assert_eq!(error["type"], "NOT_FOUND");
    assert_eq!(error["path"], json!(["nodes", 1]));
    assert_eq!(
        error["message"],
        "Could not resolve to a node with the global id of 'PR_9'"
    );
}

#[test]
fn a_variables_problems_are_listed_each_with_its_path_and_explanation() {
    let fx = Fx::new();
    let body = fx.graphql(
        "mutation($input: CreatePullRequestInput!) { createPullRequest(input: $input) { clientMutationId } }",
        &json!({"input": {"repositoryId": "R_acme_app", "baseRefName": "main", "headRefName": "fix", "title": "t", "colour": "red"}}),
    );
    assert_eq!(
        first_error(&body)["extensions"]["problems"],
        json!([{"path": ["colour"], "explanation": "Field is not defined on CreatePullRequestInput"}])
    );
    let body = fx.graphql(
        "query($owner: String!) { repository(owner: $owner, name: \"app\") { id } }",
        &json!({}),
    );
    assert_eq!(
        first_error(&body)["extensions"]["problems"],
        json!([{"path": [], "explanation": "Expected value to not be null"}])
    );
}

#[test]
fn paging_errors_are_typed_see_through_fragments_and_refuse_first_with_last() {
    let fx = Fx::new();
    let ask = |query: &str| fx.graphql(query, &json!({}));
    let body = ask(
        "{ repository(owner: \"acme\", name: \"app\") { pullRequests { ...P } } }
         fragment P on PullRequestConnection { nodes { number } }",
    );
    let error = first_error(&body);
    assert_eq!(
        error["message"],
        "You must provide a `first` or `last` value to properly paginate the `pullRequests` connection.",
        "{body:#}"
    );
    assert_eq!(error["type"], "MISSING_PAGINATION_BOUNDARIES");
    let body = ask(
        "{ repository(owner: \"acme\", name: \"app\") { pullRequests { ... on PullRequestConnection { edges { cursor } } } } }",
    );
    assert_eq!(first_error(&body)["type"], "MISSING_PAGINATION_BOUNDARIES");
    let body = ask(
        "{ repository(owner: \"acme\", name: \"app\") { pullRequests(last: 101) { totalCount } } }",
    );
    assert_eq!(first_error(&body)["type"], "EXCESSIVE_PAGINATION");
    let body = ask(
        "{ repository(owner: \"acme\", name: \"app\") { pullRequests(first: 1, last: 1) { totalCount } } }",
    );
    assert_eq!(
        first_error(&body)["message"],
        "Passing both `first` and `last` to paginate the `pullRequests` connection is not supported."
    );
    let body = ask(
        "{ repository(owner: \"acme\", name: \"app\") { pullRequests(first: 1, after: \"nope\") { totalCount } } }",
    );
    let error = first_error(&body);
    assert_eq!(error["type"], "INVALID_CURSOR_ARGUMENTS");
    assert_eq!(
        error["message"],
        "`nope` does not appear to be a valid cursor."
    );
}

#[test]
fn update_pull_request_with_a_base_rest_refuses_changes_nothing() {
    let fx = Fx::new();
    fx.seeded();
    let body = fx.graphql(
        "mutation { updatePullRequest(input: {pullRequestId: \"PR_1\", title: \"renamed\", labelIds: [], baseRefName: \"nowhere\"}) { clientMutationId } }",
        &json!({}),
    );
    let error = first_error(&body);
    assert_eq!(error["type"], "UNPROCESSABLE", "{body:#}");
    let read = fx.get("pulls/1");
    assert_eq!(read.body["title"], "Pull fix");
    assert_eq!(read.body["labels"][0]["name"], "bug");
    assert_eq!(read.body["base"]["ref"], "main");
}

#[test]
fn mark_ready_for_review_needs_an_open_draft_and_the_timeline_says_so() {
    let fx = Fx::new();
    fx.seeded();
    let mark = "mutation { markPullRequestReadyForReview(input: {pullRequestId: \"PR_1\"}) { pullRequest { isDraft } } }";
    let body = fx.graphql(mark, &json!({}));
    let error = first_error(&body);
    assert_eq!(error["type"], "UNPROCESSABLE", "{body:#}");
    assert_eq!(error["message"], "Pull request is not a draft");
    fx.branch("wip", "wip.txt", "wip\n");
    let made = fx.call(
        "POST",
        "pulls",
        &json!({"title": "t", "head": "wip", "base": "main", "draft": true}),
    );
    assert_eq!(made.status, 201);
    let n = made.body["number"].as_u64().unwrap();
    let closed = fx.call("PATCH", &format!("pulls/{n}"), &json!({"state": "closed"}));
    assert_eq!(closed.status, 200);
    let mark_n = mark.replace("PR_1", &format!("PR_{n}"));
    let body = fx.graphql(&mark_n, &json!({}));
    assert_eq!(
        first_error(&body)["message"],
        "Pull request is closed",
        "{body:#}"
    );
    assert_eq!(fx.get(&format!("pulls/{n}")).body["draft"], true);
    let opened = fx.call("PATCH", &format!("pulls/{n}"), &json!({"state": "open"}));
    assert_eq!(opened.status, 200);
    let data = fx.data(&mark_n, &json!({}));
    assert_eq!(
        data["markPullRequestReadyForReview"]["pullRequest"]["isDraft"],
        false
    );
    let timeline = fx.get(&format!("issues/{n}/timeline")).body;
    let events: Vec<&str> = timeline
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|e| e["event"].as_str())
        .collect();
    assert_eq!(events, ["closed", "reopened", "ready_for_review"]);
}

// ---- the cost of a field that reads git ----

/// A document in which `K` fragments each select `parents` twice under two aliases, over the
/// next fragment down: `2^K` reads of the same few commits.
fn doubling_over_parents(k: usize) -> String {
    let mut text = String::from("fragment F0 on Commit { oid }\n");
    for i in 1..=k {
        text.push_str(&format!(
            "fragment F{i} on Commit {{ a: parents(first: 5) {{ nodes {{ ...F{} }} }} b: parents(first: 5) {{ nodes {{ ...F{} }} }} }}\n",
            i - 1,
            i - 1
        ));
    }
    text.push_str(&format!(
        "{{ repository(owner: \"acme\", name: \"app\") {{ defaultBranchRef {{ target {{ ...F{k} }} }} }} }}"
    ));
    text
}

#[test]
fn a_document_that_doubles_over_a_git_backed_field_reads_each_commit_once() {
    let fx = Fx::new();
    // A history of 12 commits on main.
    let mut tip = fx.forge.tip("main").unwrap();
    for n in 0..11 {
        tip = fx.commit(&tip, "log.txt", &format!("{n}"));
    }
    fx.set("main", &tip);

    let before = crate::github::git::spawns();
    let data = fx.data(&doubling_over_parents(9), &json!({}));
    let spawned = crate::github::git::spawns() - before;

    // 2^9 reads of the chain's parents, over the 12 commits there are.
    let target = &data["repository"]["defaultBranchRef"]["target"];
    assert!(target["a"]["nodes"][0]["a"].is_object(), "{target:#}");
    assert!(
        spawned <= 12,
        "{spawned} git processes for 12 commits: a read of a sha is cached for the execution"
    );
}

#[test]
fn a_document_that_reads_more_distinct_commits_than_the_budget_pays_for_stops() {
    let fx = Fx::new();
    let main = fx.forge.tip("main").unwrap();
    // 260 branches, each one commit of its own on main, made by one `git fast-import`.
    let mut stream = String::new();
    let mut aliases = String::new();
    for n in 0..260 {
        stream.push_str(&format!(
            "commit refs/heads/b{n}\ncommitter t <t@example.invalid> {n} +0000\ndata 1\nx\nfrom {main}\n\n"
        ));
        aliases.push_str(&format!(
            "r{n}: ref(qualifiedName: \"refs/heads/b{n}\") {{ target {{ oid }} }} "
        ));
    }
    crate::git_in(
        fx.forge.bare(),
        &["fast-import", "--quiet"],
        stream.as_bytes(),
    );
    let before = crate::github::git::spawns();
    let body = fx.graphql(
        &format!("{{ repository(owner: \"acme\", name: \"app\") {{ {aliases} }} }}"),
        &json!({}),
    );
    let spawned = crate::github::git::spawns() - before;

    let message = first_error(&body)["message"].as_str().unwrap();
    assert!(message.contains("resolves more than"), "{message}");
    assert!(
        spawned <= 1_000_000 / 5_000 + 2,
        "{spawned} git processes: each read is charged, so the document stops"
    );
    assert!(spawned > 100, "it did read: {spawned}");
}

// ---- what the real gh 2.106 sent through the listener (#9036) ----

/// What gh 2.106 sent for `gh pr view 1`, as CI's listener job captured it.
const GH_PR_VIEW: &str = r#"{"query":"\n\tquery PullRequestByNumber($owner: String!, $repo: String!, $pr_number: Int!) {\n\t\trepository(owner: $owner, name: $repo) {\n\t\t\tpullRequest(number: $pr_number) {url,number,title,state,body,author{login,...on User{id,name}},autoMergeRequest {authorEmail,commitBody,commitHeadline,mergeMethod,enabledAt,enabledBy{login,...on User{id,name}}},isDraft,maintainerCanModify,mergeable,additions,deletions,commits{totalCount},baseRefName,headRefName,headRepositoryOwner{id,login,...on User{name}},headRepository{id,name,nameWithOwner},isCrossRepository,reviewRequests(first: 100) {nodes {requestedReviewer {__typename,...on User{login,name},...on Bot{login},...on Team{organization{login}name,slug}}}},reviews(first: 100) {nodes {id,author{login},authorAssociation,submittedAt,body,state,commit{oid},reactionGroups{content,users{totalCount}}}pageInfo{hasNextPage,endCursor}totalCount},assignees(first:100){nodes{id,login,name,databaseId},totalCount},labels(first:100){nodes{id,name,description,color},totalCount},milestone{number,title,description,dueOn},comments(first: 100) {nodes {id,author{login,...on User{id,name}},authorAssociation,body,createdAt,includesCreatedEdit,isMinimized,minimizedReason,reactionGroups{content,users{totalCount}},url,viewerDidAuthor},pageInfo{hasNextPage,endCursor},totalCount},reactionGroups{content,users{totalCount}},createdAt,statusCheckRollup: commits(last: 1) {nodes {commit {statusCheckRollup {contexts(first:100) {nodes {__typename...on StatusContext {context,state,targetUrl,createdAt,description},...on CheckRun {name,checkSuite{workflowRun{workflow{name}}},status,conclusion,startedAt,completedAt,detailsUrl}},pageInfo{hasNextPage,endCursor}}}}}},id}\n\t\t}\n\t}","variables":{"owner":"acme","pr_number":1,"repo":"app"}}"#;

/// What gh 2.106 sent for `gh pr checks 1`'s first read, as CI's listener job captured it.
const GH_PR_CHECKS: &str = r#"{"query":"\n\tquery PullRequestByNumber($owner: String!, $repo: String!, $pr_number: Int!) {\n\t\trepository(owner: $owner, name: $repo) {\n\t\t\tpullRequest(number: $pr_number) {number,headRefName,id}\n\t\t}\n\t}","variables":{"owner":"acme","pr_number":1,"repo":"app"}}"#;

/// What gh 2.106 sent first for `gh pr edit 1 --title/--body/--milestone` (#8023), as CI's
/// listener job captured it: its `assignedActors` is newer than the pinned schema.
const GH_PR_EDIT: &str = r#"{"query":"\n\tquery PullRequestByNumber($owner: String!, $repo: String!, $pr_number: Int!) {\n\t\trepository(owner: $owner, name: $repo) {\n\t\t\tpullRequest(number: $pr_number) {id,author{login,...on User{id,name}},url,title,body,baseRefName,reviewRequests(first: 100) {nodes {requestedReviewer {__typename,...on User{login,name},...on Bot{login},...on Team{organization{login}name,slug}}}},labels(first:100){nodes{id,name,description,color},totalCount},milestone{number,title,description,dueOn},assignedActors(first: 10) {nodes {...on User {id,login,name,__typename}...on Bot {id,login,__typename}},totalCount},number}\n\t\t}\n\t}","variables":{"owner":"acme","pr_number":1,"repo":"app"}}"#;

/// What gh 2.106 sent for `gh pr view 1`'s project items, as CI's listener job captured it.
const GH_PR_PROJECT_ITEMS: &str = r#"{"query":"query PullRequestProjectItems($endCursor:String$name:String!$number:Int!$owner:String!){repository(owner: $owner, name: $name){pullRequest(number: $number){projectItems(first: 100, after: $endCursor){totalCount,nodes{id,project{id,title},status:fieldValueByName(name: \"Status\"){... on ProjectV2ItemFieldSingleSelectValue{optionId,name}}},pageInfo{hasNextPage,endCursor}}}}}","variables":{"endCursor":null,"name":"app","number":1,"owner":"acme"}}"#;

/// What gh 2.106 sent for `gh issue view 1`, as CI's listener job captured it.
const GH_ISSUE_VIEW: &str = r#"{"query":"\n\tquery IssueByNumber($owner: String!, $repo: String!, $number: Int!) {\n\t\trepository(owner: $owner, name: $repo) {\n\t\t\thasIssuesEnabled\n\t\t\tissue: issueOrPullRequest(number: $number) {\n\t\t\t\t__typename\n\t\t\t\t...on Issue{number,url,state,createdAt,title,body,author{login,...on User{id,name}},milestone{number,title,description,dueOn},assignees(first:100){nodes{id,login,name,databaseId},totalCount},labels(first:100){nodes{id,name,description,color},totalCount},reactionGroups{content,users{totalCount}},comments(last: 1) {nodes {author{login,...on User{id,name}},authorAssociation,body,createdAt,includesCreatedEdit,isMinimized,minimizedReason,reactionGroups{content,users{totalCount}}},totalCount},stateReason,issueType{id,name,description,color},parent{id,number,title,url,state,repository{nameWithOwner}},subIssues(first:100){nodes{id,number,title,url,state,repository{nameWithOwner}},totalCount},subIssuesSummary{total,completed,percentCompleted},blockedBy(first:50){nodes{id,number,title,url,state,repository{nameWithOwner}},totalCount},blocking(first:50){nodes{id,number,title,url,state,repository{nameWithOwner}},totalCount},id}\n\t\t\t\t...on PullRequest{number,url,state,createdAt,title,body,author{login,...on User{id,name}},milestone{number,title,description,dueOn},assignees(first:100){nodes{id,login,name,databaseId},totalCount},labels(first:100){nodes{id,name,description,color},totalCount},reactionGroups{content,users{totalCount}},comments(last: 1) {nodes {author{login,...on User{id,name}},authorAssociation,body,createdAt,includesCreatedEdit,isMinimized,minimizedReason,reactionGroups{content,users{totalCount}}},totalCount},id}\n\t\t\t}\n\t\t}\n\t}","variables":{"number":1,"owner":"acme","repo":"app"}}"#;

/// What gh 2.106 sent for `gh issue view 1`'s project items, as CI's listener job captured it.
const GH_ISSUE_PROJECT_ITEMS: &str = r#"{"query":"query IssueProjectItems($endCursor:String$name:String!$number:Int!$owner:String!){repository(owner: $owner, name: $name){issue(number: $number){projectItems(first: 100, after: $endCursor){totalCount,nodes{id,project{id,title},status:fieldValueByName(name: \"Status\"){... on ProjectV2ItemFieldSingleSelectValue{optionId,name}}},pageInfo{hasNextPage,endCursor}}}}}","variables":{"endCursor":null,"name":"app","number":1,"owner":"acme"}}"#;

/// What gh 2.106 sent for `gh release list`, as CI's listener job captured it.
const GH_RELEASE_LIST: &str = r#"{"query":"query RepositoryReleaseList($direction:OrderDirection!$endCursor:String$name:String!$owner:String!$perPage:Int!){repository(owner: $owner, name: $name){releases(first: $perPage, orderBy: {field: CREATED_AT, direction: $direction}, after: $endCursor){nodes{name,tagName,isDraft,isLatest,isPrerelease,createdAt,publishedAt},pageInfo{hasNextPage,endCursor}}}}","variables":{"direction":"DESC","endCursor":null,"name":"app","owner":"acme","perPage":30}}"#;

/// What gh 2.106 sent for `gh pr status` (#9041), as CI's listener job captured it, on the
/// branch `fix`.
const GH_PR_STATUS: &str = r#"{"query":"\n\tfragment pr on PullRequest {number,title,state,url,isDraft,isCrossRepository,headRefName,headRepositoryOwner{id,login,...on User{name}},mergeStateStatus,baseRef{branchProtectionRule{requiresStrictStatusChecks}},autoMergeRequest {authorEmail,commitBody,commitHeadline,mergeMethod,enabledAt,enabledBy{login,...on User{id,name}}},statusCheckRollup: commits(last: 1) {nodes {commit {statusCheckRollup {contexts {checkRunCount,checkRunCountsByState {state,count},statusContextCount,statusContextCountsByState {state,count}}}}}}}\n\tfragment prWithReviews on PullRequest {...pr,reviewDecision,latestReviews(first: 100) {nodes {author{login},authorAssociation,submittedAt,body,state}}}\n\t\n\tquery PullRequestStatus($owner: String!, $repo: String!, $headRefName: String!, $viewerQuery: String!, $reviewerQuery: String!, $per_page: Int = 10) {\n\t\trepository(owner: $owner, name: $repo) {\n\t\t\tdefaultBranchRef {\n\t\t\t\tname\n\t\t\t}\n\t\t\tpullRequests(headRefName: $headRefName, first: $per_page, orderBy: { field: CREATED_AT, direction: DESC }) {\n\t\t\t\ttotalCount\n\t\t\t\tedges {\n\t\t\t\t\tnode {\n\t\t\t\t\t\t...prWithReviews\n\t\t\t\t\t}\n\t\t\t\t}\n\t\t\t}\n\t\t}\n\t\n\t\t\tviewerCreated: search(query: $viewerQuery, type: ISSUE, first: $per_page) {\n\t\t\t\ttotalCount: issueCount\n\t\t\t\tedges {\n\t\t\t\t\tnode {\n\t\t\t\t\t...prWithReviews\n\t\t\t\t\t}\n\t\t\t\t}\n\t\t\t}\n\t\t\treviewRequested: search(query: $reviewerQuery, type: ISSUE, first: $per_page) {\n\t\t\t\ttotalCount: issueCount\n\t\t\t\tedges {\n\t\t\t\t\tnode {\n\t\t\t\t\t...pr\n\t\t\t\t\t}\n\t\t\t\t}\n\t\t\t}\n\t\t}\n\t","variables":{"headRefName":"fix","number":0,"owner":"acme","repo":"app","reviewerQuery":"repo:acme/app state:open review-requested:@me","viewerQuery":"repo:acme/app state:open is:pr author:@me"}}"#;

/// `sent`, a request body as `gh` sent it, posted to the fake: the answer's whole body.
fn post(fx: &Fx, sent: &str) -> Value {
    let sent: Value = serde_json::from_str(sent).expect("JSON");
    fx.graphql(sent["query"].as_str().expect("a query"), &sent["variables"])
}

#[test]
fn gh_2_106s_pr_view_checks_and_issue_view_read_a_pull_request_and_its_project_items() {
    let fx = Fx::new();
    fx.seeded();

    for sent in [GH_PR_VIEW, GH_PR_CHECKS, GH_PR_PROJECT_ITEMS, GH_PR_EDIT] {
        let body = post(&fx, sent);
        assert!(body.get("errors").is_none(), "{body:#}");
        let pull = &body["data"]["repository"]["pullRequest"];
        assert!(pull.is_object(), "{body:#}");
    }
    let view = post(&fx, GH_PR_VIEW);
    assert_eq!(view["data"]["repository"]["pullRequest"]["number"], 1);
    assert_eq!(
        view["data"]["repository"]["pullRequest"]["headRefName"],
        "fix"
    );
    // Nothing in the fake assigns, so `gh pr edit`'s `assignedActors` is an empty connection.
    let edit = post(&fx, GH_PR_EDIT);
    assert_eq!(
        edit["data"]["repository"]["pullRequest"]["assignedActors"],
        json!({"nodes": [], "totalCount": 0}),
        "{edit:#}"
    );
    // `gh issue view 1` of a pull request reads it through `issueOrPullRequest`.
    let issue = post(&fx, GH_ISSUE_VIEW);
    assert!(issue.get("errors").is_none(), "{issue:#}");
    assert_eq!(
        issue["data"]["repository"]["issue"]["__typename"],
        "PullRequest"
    );
    // And of an issue, every field of gh's `...on Issue` fragment.
    let mut sent: Value = serde_json::from_str(GH_ISSUE_VIEW).unwrap();
    sent["variables"]["number"] = json!(2);
    let issue = fx.graphql(sent["query"].as_str().unwrap(), &sent["variables"]);
    assert!(issue.get("errors").is_none(), "{issue:#}");
    assert_eq!(issue["data"]["repository"]["issue"]["__typename"], "Issue");
    assert_eq!(issue["data"]["repository"]["issue"]["number"], 2);
    let mut sent: Value = serde_json::from_str(GH_ISSUE_PROJECT_ITEMS).unwrap();
    sent["variables"]["number"] = json!(2);
    let items = fx.graphql(sent["query"].as_str().unwrap(), &sent["variables"]);
    assert!(items.get("errors").is_none(), "{items:#}");
    fx.no_unknown();
}

/// An input object written in the document may hold a variable: `{field: CREATED_AT,
/// direction: $direction}` is checked where `$direction` is declared, never read as a null at
/// the argument (gh 2.106's `gh release list`).
#[test]
fn an_input_object_literal_that_holds_a_variable_is_valid_and_gh_release_list_reads_none() {
    let fx = Fx::new();

    let body = post(&fx, GH_RELEASE_LIST);

    assert!(body.get("errors").is_none(), "{body:#}");
    assert_eq!(
        body["data"]["repository"]["releases"]["nodes"],
        json!([]),
        "{body:#}"
    );
    // A literal that leaves the required field out is still refused, beside the variable.
    let body = fx.graphql(
        "query($d: OrderDirection!) { repository(owner: \"acme\", name: \"app\") { releases(first: 1, orderBy: {direction: $d}) { totalCount } } }",
        &json!({"d": "DESC"}),
    );
    let message = first_error(&body)["message"].as_str().unwrap();
    assert_eq!(
        message,
        "Argument 'orderBy' on Field 'releases' has an invalid value ({direction: $d}). Expected type 'ReleaseOrder'."
    );
    fx.no_unknown();
}

#[test]
fn gh_2_106s_pr_status_reads_its_bases_protection_rule_and_its_checks_counts() {
    let fx = Fx::new();
    fx.seeded();

    let body = post(&fx, GH_PR_STATUS);
    assert!(body.get("errors").is_none(), "{body:#}");
    let pull = &body["data"]["repository"]["pullRequests"]["edges"][0]["node"];
    assert_eq!(pull["headRefName"], "fix", "{body:#}");
    // No branch of the fake is protected, as GitHub answers for one with no rule.
    assert!(
        pull["baseRef"]["branchProtectionRule"].is_null(),
        "{body:#}"
    );
    let contexts =
        &pull["statusCheckRollup"]["nodes"][0]["commit"]["statusCheckRollup"]["contexts"];
    if !contexts.is_null() {
        assert!(contexts["checkRunCount"].is_number(), "{body:#}");
        assert!(
            contexts["statusContextCountsByState"].is_array(),
            "{body:#}"
        );
    }
    // The fake records no review request, so none is requested of the viewer.
    assert_eq!(body["data"]["reviewRequested"]["totalCount"], 0, "{body:#}");
}

// ---- closing references and the viewer's permission (#739) ----

#[test]
fn closing_issues_references_lists_the_issues_a_pull_to_the_default_branch_closes() {
    let fx = Fx::new();
    fx.open_issue("One");
    fx.open_issue("Two");
    fx.branch("fix", "fix.txt", "fixed\n");
    let made = fx.call(
        "POST",
        "pulls",
        &json!({"title": "Fix", "head": "fix", "base": "main",
                "body": "Fixes #2, closes acme/app#1 and closes #2 again. See #3; closes #99"}),
    );
    assert_eq!(made.status, 201, "{}", made.body);
    fx.set("release", &fx.forge.tip("main").unwrap());
    fx.branch("other", "other.txt", "other\n");
    let made = fx.call(
        "POST",
        "pulls",
        &json!({"title": "Other", "head": "other", "base": "release", "body": "Closes #1"}),
    );
    assert_eq!(made.status, 201, "{}", made.body);

    let data = fx.data(
        "{ repository(owner: \"acme\", name: \"app\") {
             to_main: pullRequest(number: 3) {
               closingIssuesReferences(first: 10) { totalCount nodes { number state url } }
               linked: closingIssuesReferences(first: 10, userLinkedOnly: true) { totalCount }
             }
             to_release: pullRequest(number: 4) {
               closingIssuesReferences(first: 10) { totalCount }
             }
         } }",
        &json!({}),
    );
    let repo = &data["repository"];
    assert_eq!(
        repo["to_main"]["closingIssuesReferences"],
        json!({"totalCount": 2, "nodes": [
            {"number": 2, "state": "OPEN", "url": "https://github.com/acme/app/issues/2"},
            {"number": 1, "state": "OPEN", "url": "https://github.com/acme/app/issues/1"},
        ]}),
        "issues only, once each, in the order the body names them; #3 is a pull request and #99 \
         is nothing"
    );
    assert_eq!(
        repo["to_main"]["linked"]["totalCount"], 0,
        "nothing links by hand"
    );
    assert_eq!(
        repo["to_release"]["closingIssuesReferences"]["totalCount"], 0,
        "GitHub ignores the keywords in a pull request to another branch"
    );
    fx.no_unknown();
}

#[test]
fn closed_by_pull_requests_references_lists_the_pulls_whose_bodies_close_the_issue() {
    let fx = Fx::new();
    fx.open_issue("The bug");
    fx.branch("open", "open.txt", "open\n");
    let made = fx.call(
        "POST",
        "pulls",
        &json!({"title": "Open", "head": "open", "base": "main", "body": "Fixes #1"}),
    );
    assert_eq!(made.status, 201, "{}", made.body);
    fx.branch("merged", "merged.txt", "merged\n");
    let made = fx.call(
        "POST",
        "pulls",
        &json!({"title": "Merged", "head": "merged", "base": "main", "body": "Closes #1"}),
    );
    assert_eq!(made.status, 201, "{}", made.body);
    let merged = fx.call("PUT", "pulls/3/merge", &json!({}));
    assert_eq!(merged.status, 200, "{}", merged.body);

    let data = fx.data(
        "{ repository(owner: \"acme\", name: \"app\") { issue(number: 1) {
             state stateReason
             open: closedByPullRequestsReferences(first: 10) { nodes { number state } }
             all: closedByPullRequestsReferences(first: 10, includeClosedPrs: true) {
               nodes { number state }
             }
             linked: closedByPullRequestsReferences(first: 10, userLinkedOnly: true) {
               totalCount
             }
         } } }",
        &json!({}),
    );
    let issue = &data["repository"]["issue"];
    assert_eq!(issue["state"], "CLOSED", "the merge closed it");
    assert_eq!(issue["stateReason"], "COMPLETED");
    assert_eq!(
        issue["open"]["nodes"],
        json!([{"number": 2, "state": "OPEN"}])
    );
    assert_eq!(
        issue["all"]["nodes"],
        json!([{"number": 2, "state": "OPEN"}, {"number": 3, "state": "MERGED"}])
    );
    assert_eq!(issue["linked"]["totalCount"], 0);
    fx.no_unknown();
}

#[test]
fn viewer_permission_reads_the_permission_a_test_sets() {
    let fx = Fx::new();
    let read = || {
        fx.data(
            "{ repository(owner: \"acme\", name: \"app\") { viewerPermission } }",
            &json!({}),
        )["repository"]["viewerPermission"]
            .clone()
    };
    assert_eq!(read(), "ADMIN", "octocat owns the repo");
    for (name, graphql) in [
        ("pull", "READ"),
        ("triage", "TRIAGE"),
        ("push", "WRITE"),
        ("maintain", "MAINTAIN"),
        ("admin", "ADMIN"),
    ] {
        fx.forge.set_permission(name);
        assert_eq!(read(), graphql, "{name}");
    }
}
