// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! One login, slice A: GraphQL is parsed, and what is not known to be the chat's is refused (ADR
//! 0128 D2; Open item 6: the list someone keeps, which fails closed).

use purlis_core::forge::proxy::{Outcome, Refusal, TokenKind};

use crate::support::forge_proxy::{
    Objects, Scene, graphql, is_refused, is_refused_for_its_document,
};

fn gh(s: &Scene, query: &str, vars: serde_json::Value) -> Outcome {
    s.send("POST", "api.github.com", "/graphql", &graphql(query, vars))
}

#[test]
fn a_mutation_that_is_not_on_the_list_is_refused() {
    purlis_core::unsteered!();
    let s = Scene::single();
    for q in [
        "mutation{ deleteIssue(input:{issueId:\"x\"}){ clientMutationId } }",
        "mutation{ addStar(input:{starrableId:\"R_acme_app\"}){ clientMutationId } }",
        "mutation{ updateBranchProtectionRuleX(input:{repositoryId:\"R_acme_app\"}){ clientMutationId } }",
        "mutation{ somethingNewGitHubShipped(input:{repositoryId:\"R_acme_app\"}){ clientMutationId } }",
    ] {
        let out = gh(&s, q, serde_json::json!({}));
        assert!(
            is_refused(&out, Refusal::GraphqlUnknownMutation) || is_refused(&out, Refusal::Ruleset),
            "{q}: {out:?}"
        );
    }
    let out = gh(
        &s,
        "mutation{ somethingNewGitHubShipped(input:{repositoryId:\"R_acme_app\"}){ clientMutationId } }",
        serde_json::json!({}),
    );
    assert!(is_refused(&out, Refusal::GraphqlUnknownMutation), "{out:?}");
    // A ref write is refused as one of its own, which points at the push (#9035).
    for (q, refusal) in [
        (
            "mutation{ createRef(input:{repositoryId:\"R_acme_app\", name:\"refs/heads/x\", oid:\"abc\"}){ clientMutationId } }",
            Refusal::RefWrite,
        ),
        (
            "mutation{ deleteRef(input:{refId:\"x\"}){ clientMutationId } }",
            Refusal::RefDelete,
        ),
        // A tag made through GraphQL is refused, never held for the person's press (#9043).
        (
            "mutation{ createRef(input:{repositoryId:\"R_acme_app\", name:\"refs/tags/v1\", oid:\"abc\"}){ clientMutationId } }",
            Refusal::RefTag,
        ),
        // A commit made on a branch moves it without a push (#9043).
        (
            "mutation{ createCommitOnBranch(input:{branch:{repositoryNameWithOwner:\"acme/app\", branchName:\"x\"}, message:{headline:\"m\"}, expectedHeadOid:\"abc\"}){ clientMutationId } }",
            Refusal::CommitWrite,
        ),
        // A document that holds a ref write beside allowed work is refused whole (#9043).
        (
            "mutation{ createRef(input:{repositoryId:\"R_acme_app\", name:\"refs/heads/x\", oid:\"abc\"}){ clientMutationId } updatePullRequest(input:{pullRequestId:\"PR_1\", title:\"t\"}){ clientMutationId } }",
            Refusal::RefWrite,
        ),
    ] {
        let out = gh(&s, q, serde_json::json!({}));
        assert!(is_refused(&out, refusal), "{q}: {out:?}");
    }
}

#[test]
fn a_tag_in_the_variables_or_among_branch_updates_is_the_persons_to_make() {
    purlis_core::unsteered!();
    let s = Scene::single();
    // The tag's name is given in the variables, as `gh api graphql -F` sends it (#9142).
    let out = gh(
        &s,
        "mutation($n:String!){ createRef(input:{repositoryId:\"R_acme_app\", name:$n, oid:\"abc\"}){ clientMutationId } }",
        serde_json::json!({"n": "refs/tags/v1"}),
    );
    assert!(is_refused(&out, Refusal::RefTag), "{out:?}");
    let out = gh(
        &s,
        "mutation($i:CreateRefInput!){ createRef(input:$i){ clientMutationId } }",
        serde_json::json!({"i": {"repositoryId": "R_acme_app", "name": "refs/tags/v1", "oid": "abc"}}),
    );
    assert!(is_refused(&out, Refusal::RefTag), "{out:?}");
    // The same name on a branch is a push's business.
    let out = gh(
        &s,
        "mutation($n:String!){ createRef(input:{repositoryId:\"R_acme_app\", name:$n, oid:\"abc\"}){ clientMutationId } }",
        serde_json::json!({"n": "refs/heads/v1"}),
    );
    assert!(is_refused(&out, Refusal::RefWrite), "{out:?}");
    // One tag among several branch updates makes the whole update the person's.
    let out = gh(
        &s,
        "mutation{ updateRefs(input:{repositoryId:\"R_acme_app\", refUpdates:[{name:\"refs/heads/a\", afterOid:\"abc\"}, {name:\"refs/tags/v1\", afterOid:\"abc\"}, {name:\"refs/heads/b\", afterOid:\"abc\"}]}){ clientMutationId } }",
        serde_json::json!({}),
    );
    assert!(is_refused(&out, Refusal::RefTag), "{out:?}");
    let out = gh(
        &s,
        "mutation{ updateRefs(input:{repositoryId:\"R_acme_app\", refUpdates:[{name:\"refs/heads/a\", afterOid:\"abc\"}, {name:\"refs/heads/b\", afterOid:\"abc\"}]}){ clientMutationId } }",
        serde_json::json!({}),
    );
    assert!(is_refused(&out, Refusal::RefWrite), "{out:?}");
}

#[test]
fn a_gitlab_branch_or_commit_written_through_graphql_is_refused_as_what_it_is() {
    purlis_core::unsteered!();
    let s = Scene::single();
    for (q, refusal) in [
        (
            "mutation{ branchCreate(input:{projectPath:\"acme/app\", name:\"x\", ref:\"main\"}){ clientMutationId } }",
            Refusal::RefWrite,
        ),
        (
            "mutation{ branchDelete(input:{projectPath:\"acme/app\", name:\"x\"}){ clientMutationId } }",
            Refusal::RefDelete,
        ),
        (
            "mutation{ commitCreate(input:{projectPath:\"acme/app\", branch:\"x\", message:\"m\", actions:[]}){ clientMutationId } }",
            Refusal::CommitWrite,
        ),
    ] {
        let out = s.send(
            "POST",
            "gitlab.com",
            "/api/graphql",
            &graphql(q, serde_json::json!({})),
        );
        assert!(is_refused(&out, refusal), "{q}: {out:?}");
    }
}

#[test]
fn a_ref_write_after_a_tied_mutation_is_still_refused_as_a_ref_write() {
    purlis_core::unsteered!();
    // The scene ties the pull request's id to the chat's repo, so the first field is allowed and
    // only the second is refused (#9142).
    let mut objects = Objects::default();
    objects.0.insert("PR_kwDO_1".into(), "acme/app".into());
    let s = Scene::with(TokenKind::Oauth, objects);
    let q = "mutation{ updatePullRequest(input:{pullRequestId:\"PR_kwDO_1\", title:\"t\"}){ clientMutationId } createRef(input:{repositoryId:\"R_acme_app\", name:\"refs/heads/x\", oid:\"abc\"}){ clientMutationId } }";
    let out = gh(&s, q, serde_json::json!({}));
    assert!(is_refused(&out, Refusal::RefWrite), "{out:?}");
    // Without the second field the same first one is carried.
    let out = gh(
        &s,
        "mutation{ updatePullRequest(input:{pullRequestId:\"PR_kwDO_1\", title:\"t\"}){ clientMutationId } }",
        serde_json::json!({}),
    );
    assert!(matches!(out, Outcome::Forward(_)), "{out:?}");
}

#[test]
fn one_bad_operation_among_good_ones_refuses_the_whole_document() {
    purlis_core::unsteered!();
    let s = Scene::single();
    let q = "query A{ viewer{login} } mutation B{ somethingNew(input:{repositoryId:\"R_acme_app\"}){ clientMutationId } }";
    let out = gh(&s, q, serde_json::json!({}));
    assert!(is_refused(&out, Refusal::GraphqlUnknownMutation), "{out:?}");
    // A mutation that is on the list, beside a merge, is refused by the merge.
    let q = "mutation{ createIssue(input:{repositoryId:\"R_acme_app\", title:\"t\"}){ clientMutationId } mergePullRequest(input:{pullRequestId:\"x\"}){ clientMutationId } }";
    let out = gh(&s, q, serde_json::json!({}));
    assert!(is_refused(&out, Refusal::Merge), "{out:?}");
}

#[test]
fn a_mutation_naming_another_repo_or_nothing_it_can_be_tied_to_is_refused() {
    purlis_core::unsteered!();
    let s = Scene::single();
    for q in [
        "mutation{ createIssue(input:{repositoryId:\"R_someone_elses\", title:\"t\"}){ clientMutationId } }",
        "mutation{ createIssue(input:{title:\"t\"}){ clientMutationId } }",
        "mutation{ addComment(input:{subjectId:\"PR_unknown\", body:\"x\"}){ clientMutationId } }",
    ] {
        let out = gh(&s, q, serde_json::json!({}));
        assert!(is_refused(&out, Refusal::GraphqlOtherRepo), "{q}: {out:?}");
    }
    let out = gh(
        &s,
        "mutation{ createIssue(input:{repositoryId:\"R_acme_app\", labelIds:[\"L_1\"], title:\"t\"}){ clientMutationId } }",
        serde_json::json!({}),
    );
    assert!(is_refused(&out, Refusal::LabelById), "{out:?}");
    let out = s.send(
        "POST",
        "gitlab.com",
        "/api/graphql",
        &graphql("mutation{ mergeRequestUpdate(input:{projectPath:\"group/proj-x\", iid:\"1\", title:\"t\"}){ errors } }", serde_json::json!({})),
    );
    assert!(is_refused(&out, Refusal::GraphqlOtherRepo), "{out:?}");
    let out = s.send(
        "POST",
        "gitlab.com",
        "/api/graphql",
        &graphql("mutation{ mergeRequestUpdate(input:{projectPath:\"group/proj\", iid:\"1\", title:\"t\"}){ errors } }", serde_json::json!({})),
    );
    assert!(matches!(out, Outcome::Forward(_)), "{out:?}");
}

#[test]
fn a_query_that_reaches_another_repo_or_a_way_out_of_the_repo_is_refused() {
    purlis_core::unsteered!();
    let s = Scene::single();
    for q in [
        "query{ repository(owner:\"acme\", name:\"other\"){ name } }",
        "query{ repository(owner:\"acme\", name:\"app-secrets\"){ name } }",
        "query{ repository(owner:\"acme\"){ name } }",
        "query{ organization(login:\"acme\"){ repositories(first:100){ totalCount } } }",
        "query{ user(login:\"someone\"){ login } }",
        "query{ node(id:\"R_someone_elses\"){ id } }",
        "query{ nodes(ids:[\"a\"]){ id } }",
        "query{ search(query:\"x\", type:REPOSITORY, first:5){ repositoryCount } }",
        "query{ viewer{ repositories(first:100){ totalCount } } }",
        "query{ viewer{ login ...F } } fragment F on User{ email }",
        "query{ repository(owner:\"acme\", name:\"app\"){ parent{ pullRequests(first:1){ totalCount } } } }",
        "query{ repository(owner:\"acme\", name:\"app\"){ ...F } } fragment F on Repository{ forks(first:1){ totalCount } }",
        "query{ repository(owner:\"acme\", name:\"app\"){ pullRequest(number:1){ headRepository{ collaborators(first:5){ totalCount } } } } }",
        "query{ ...F } fragment F on Query{ viewer{ login } }",
    ] {
        let out = gh(&s, q, serde_json::json!({}));
        assert!(is_refused_for_its_document(&out), "{q}: {out:?}");
    }
}

#[test]
fn a_variable_is_read_from_the_request_and_one_with_no_value_is_refused() {
    purlis_core::unsteered!();
    let s = Scene::single();
    let q = "query($o:String!,$n:String!){ repository(owner:$o,name:$n){ name } }";
    assert!(matches!(
        gh(&s, q, serde_json::json!({"o":"acme","n":"app"})),
        Outcome::Forward(_)
    ));
    for vars in [
        serde_json::json!({"o":"acme","n":"other"}),
        serde_json::json!({"o":"acme"}),
        serde_json::json!({}),
        serde_json::json!({"o":["acme"],"n":"app"}),
    ] {
        assert!(
            is_refused(&gh(&s, q, vars.clone()), Refusal::GraphqlOtherRepo),
            "{vars}"
        );
    }
    let defaulted = "query($n:String=\"app\"){ repository(owner:\"acme\", name:$n){ name } }";
    assert!(matches!(
        gh(&s, defaulted, serde_json::json!({})),
        Outcome::Forward(_)
    ));
}

#[test]
fn a_document_that_is_not_one_request_is_refused() {
    purlis_core::unsteered!();
    let s = Scene::single();
    let post = |body: &[u8]| s.send("POST", "api.github.com", "/graphql", body);
    for (name, body) in [
        ("not json", b"query{viewer{login}}".to_vec()),
        ("a batch", br#"[{"query":"query{viewer{login}}"}]"#.to_vec()),
        ("no query", br#"{"operationName":"x"}"#.to_vec()),
        (
            "a persisted query",
            br#"{"extensions":{"persistedQuery":{"sha256Hash":"abc"}}}"#.to_vec(),
        ),
        (
            "variables that are not an object",
            br#"{"query":"query{viewer{login}}","variables":[1]}"#.to_vec(),
        ),
        ("empty", Vec::new()),
    ] {
        let out = post(&body);
        assert!(
            is_refused(&out, Refusal::GraphqlParse) || is_refused(&out, Refusal::BodyUnreadable),
            "{name}: {out:?}"
        );
    }
    assert!(is_refused(
        &gh(&s, "query{ viewer{ login }", serde_json::json!({})),
        Refusal::GraphqlParse
    ));
    assert!(is_refused(
        &gh(&s, "subscription{ x }", serde_json::json!({})),
        Refusal::NotOnList
    ));
    let big = vec![b' '; (1 << 20) + 1];
    assert!(is_refused(&post(&big), Refusal::BodyUnreadable));
}

#[test]
fn graphql_is_a_post_to_the_forges_one_address_only() {
    purlis_core::unsteered!();
    let s = Scene::single();
    let body = graphql("query{ viewer{ login } }", serde_json::json!({}));
    assert!(is_refused(
        &s.send("GET", "api.github.com", "/graphql", &body),
        Refusal::NotOnList
    ));
    assert!(is_refused(
        &s.send("POST", "api.github.com", "/graphql/extra", &body),
        Refusal::NotOnList
    ));
    assert!(
        is_refused(
            &s.send("POST", "github.com", "/graphql", &body),
            Refusal::NotOnList
        ) || is_refused(
            &s.send("POST", "github.com", "/graphql", &body),
            Refusal::OtherRepo
        )
    );
    // Two GitHub hosts recorded: a document that names no repo cannot say which is meant.
    let two = Scene::with_two_github_hosts(
        purlis_core::forge::proxy::TokenKind::Oauth,
        crate::support::forge_proxy::Objects::default(),
    );
    assert!(is_refused(
        &two.send("POST", "api.github.com", "/graphql", &body),
        Refusal::AmbiguousHost
    ));
    assert!(is_refused(
        &two.send("POST", "ghe.corp.example", "/api/graphql", &body),
        Refusal::AmbiguousHost
    ));
    assert!(matches!(
        s.send("POST", "api.github.com", "/graphql", &body),
        Outcome::Forward(_)
    ));
}
