// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The GitLab verdict census** (G9b-A, part of #7795): the GitLab twin of
//! `the_forge_census_holds_the_proxys_verdict_on_every_github_repo_route_and_field`. The forge
//! proxy's judge, `ChatPolicy::decide`, is run on every method and path GitLab's REST
//! description has for one project (`/api/v4/projects/{id}`), on every field of GraphQL
//! `Project`, and on every mutation whose input takes a `projectPath`, for one recorded project.
//! The verdicts are the committed table `tests/fixtures/forge-census/gitlab.tsv`, so a new route
//! on GitLab's side or a verdict that changes is a diff with a named row.
//!
//! - The REST operations are `gitlab-rest-operations.tsv`, and the GraphQL fields and mutations
//!   `gitlab-graphql-fields.tsv`, both written by `tools/forge-census-gitlab.mjs` from GitLab's
//!   published description and an introspection of gitlab.com.
//!
//! The project is named as `glab` names it, its path URL-encoded (`acme%2Fapp`). Each other path
//! parameter is filled with one fixed value ([`sample`]), each write is sent with the body `{}`,
//! each object field selects `__typename` alone, and each mutation's input gives only the keys it
//! must ([`literal`]). `FORGE_CENSUS_BLESS=1` writes the table again; its diff is read before it
//! is committed.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::PathBuf;

use purlis_core::forge::proxy::{
    AllowedRepo, ChatPolicy, Decision, ForgeRepoId, Kind, NoObjects, RequestHead,
};

const PATH: &str = "acme/app";
const ENCODED: &str = "acme%2Fapp";
const HOST: &str = "gitlab.com";
const SHA: &str = "0123456789abcdef0123456789abcdef01234567";

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/forge-census")
}

/// The one recorded project every row is decided for, with the id the forge would read for it.
fn policy() -> ChatPolicy {
    let repo = AllowedRepo::new(Kind::GitLab, HOST, 443, PATH, "main")
        .expect("the project reads")
        .with_forge_id(ForgeRepoId::for_a_test(42));
    ChatPolicy::new(vec![repo])
}

/// The value a path parameter is filled with: one per name, so every row of a route family is
/// decided on the same values.
fn sample(name: &str) -> &'static str {
    match name {
        "id" | "project_id" => ENCODED,
        "sha" => SHA,
        "ref" | "ref_name" | "branch" => "feature",
        "tag_name" | "tag" => "v1.0.0",
        "file_path" => "README.md",
        _ => "1",
    }
}

/// `/api/v4/projects/{id}/merge_requests/{merge_request_iid}` with each parameter filled. A
/// group the description writes in parentheses is optional (`(-/)search`,
/// `(ref/{ref}/)trigger/pipeline`): it is left out, which is the plainer of the two routes. A
/// parenthesis written escaped (NuGet's `FindPackagesById\(\)`) is sent as a plain one.
fn fill(path: &str) -> String {
    let mut out = String::new();
    let mut chars = path.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => out.extend(chars.next()),
            '(' => {
                chars.by_ref().find(|&c| c == ')').expect("a group closes");
            }
            '{' => {
                let name: String = chars.by_ref().take_while(|&c| c != '}').collect();
                out.push_str(sample(&name));
            }
            c => out.push(c),
        }
    }
    out
}

fn verdict(decision: &Decision) -> (&'static str, String) {
    match decision {
        Decision::Allow(allowed) => ("allow", format!("{:?}", allowed.class)),
        Decision::Refuse(refusal) => ("refuse", format!("{refusal:?}")),
    }
}

fn decide(policy: &ChatPolicy, method: &str, target: &str, body: &[u8]) -> (&'static str, String) {
    let head = RequestHead::new(method, HOST, 443, target)
        .with_content_type((!body.is_empty()).then_some("application/json"));
    verdict(&policy.decide(&head, body, &NoObjects))
}

/// The data rows of a vendored TSV, each split at its tabs.
fn rows(file: &str) -> Vec<Vec<String>> {
    std::fs::read_to_string(fixtures().join(file))
        .unwrap_or_else(|e| panic!("{file} is vendored: {e}"))
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .map(|l| l.split('\t').map(str::to_owned).collect())
        .collect()
}

/// Every REST row: `(method, path)` and the verdict.
fn rest_rows(policy: &ChatPolicy) -> Vec<[String; 4]> {
    rows("gitlab-rest-operations.tsv")
        .into_iter()
        .map(|cols| {
            let (method, path) = (&cols[0], &cols[1]);
            let body: &[u8] = match method.as_str() {
                "GET" | "HEAD" => b"",
                _ => b"{}",
            };
            let (verdict, rule) = decide(policy, method, &fill(path), body);
            [method.clone(), path.clone(), verdict.into(), rule]
        })
        .collect()
}

/// A GraphQL value for an argument the TSV spells `name:Type`: the forge would answer it, so the
/// field or the mutation is what is judged. An enum is spelt with its first value, an input
/// object as `{Type}` (sent empty), and a list as `[..]` (sent with one value).
fn literal(name: &str, ty: &str) -> String {
    if let Some(inner) = ty.strip_prefix('[').and_then(|t| t.strip_suffix(']')) {
        return format!("[{}]", literal(name, inner));
    }
    if ty.starts_with('{') {
        return "{}".into();
    }
    if let Some((_, value)) = ty.split_once('=') {
        return value.into();
    }
    match (name, ty) {
        ("projectPath" | "fullPath", _) => format!("\"{PATH}\""),
        ("sha", _) => format!("\"{SHA}\""),
        ("targetBranch", _) => "\"main\"".into(),
        ("ref" | "sourceBranch" | "branch", _) => "\"feature\"".into(),
        ("tagName", _) => "\"v1.0.0\"".into(),
        (_, "Int") => "1".into(),
        (_, "Float") => "1.0".into(),
        (_, "Boolean") => "true".into(),
        (_, "ISO8601Date") => "\"2026-01-01\"".into(),
        // A global id (`MergeRequestID`, `IssueID`…) names an object of its type.
        (_, t) if t.len() > 2 && t.ends_with("ID") => {
            format!("\"gid://gitlab/{}/1\"", &t[..t.len() - 2])
        }
        _ => "\"1\"".into(),
    }
}

/// `name: value, …` for the TSV's `name:Type,…` column.
fn arguments(spec: &str) -> String {
    spec.split(',')
        .filter(|a| !a.is_empty())
        .map(|a| {
            let (name, ty) = a.split_once(':').expect("an argument is name:Type");
            format!("{name}: {}", literal(name, ty))
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Every GraphQL row: one document per field of `Project`, and one per project mutation.
fn graphql_rows(policy: &ChatPolicy) -> Vec<[String; 4]> {
    rows("gitlab-graphql-fields.tsv")
        .into_iter()
        .map(|cols| {
            let (kind, name, args, returns) = (&cols[0], &cols[1], &cols[2], &cols[3]);
            let selection = if returns == "leaf" { "" } else { " { __typename }" };
            let (verb, query) = match kind.as_str() {
                "FIELD" => {
                    let field = name.strip_prefix("Project.").expect("a Project field");
                    let args = if args.is_empty() {
                        String::new()
                    } else {
                        format!("({})", arguments(args))
                    };
                    (
                        "QUERY",
                        format!("query {{ project(fullPath: \"{PATH}\") {{ {field}{args}{selection} }} }}"),
                    )
                }
                "MUTATION" => (
                    "MUTATION",
                    format!("mutation {{ {name}(input: {{ {} }}){selection} }}", arguments(args)),
                ),
                other => panic!("a GraphQL row is FIELD or MUTATION, not {other}"),
            };
            let body = serde_json::to_vec(&serde_json::json!({ "query": query })).expect("json");
            let (verdict, rule) = decide(policy, "POST", "/api/graphql", &body);
            [verb.into(), name.clone(), verdict.into(), rule]
        })
        .collect()
}

const HEADER: &str = "\
# The forge proxy's verdict (ChatPolicy::decide) on every GitLab project route, Project field and
# project mutation (G9b-A, part of #7795).
# Written by the test the_forge_census_holds_the_proxys_verdict_on_every_gitlab_project_route_and_field;
# FORGE_CENSUS_BLESS=1 writes it again. A corrected row names its bug's number in its PR.
# method\tpath\tverdict\trule
";

fn census() -> String {
    let policy = policy();
    let mut out = HEADER.to_owned();
    for row in rest_rows(&policy).into_iter().chain(graphql_rows(&policy)) {
        writeln!(out, "{}", row.join("\t")).expect("a string takes a line");
    }
    out
}

/// `method path` to the rest of its row, for the rows a change moved.
fn keyed(table: &str) -> BTreeMap<String, String> {
    table
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .map(|l| {
            let mut cols = l.splitn(3, '\t');
            let key = format!(
                "{} {}",
                cols.next().unwrap_or(""),
                cols.next().unwrap_or("")
            );
            (key, cols.next().unwrap_or("").to_owned())
        })
        .collect()
}

#[test]
fn the_forge_census_holds_the_proxys_verdict_on_every_gitlab_project_route_and_field() {
    purlis_core::unsteered!();
    let path = fixtures().join("gitlab.tsv");
    let now = census();
    if purlis_core::bless::var("FORGE_CENSUS_BLESS").is_some() {
        std::fs::write(&path, &now).expect("the census is written");
        return;
    }
    let was = std::fs::read_to_string(&path).unwrap_or_default();
    if was == now {
        return;
    }
    let (was, now) = (keyed(&was), keyed(&now));
    let mut moved = String::new();
    for key in was
        .keys()
        .chain(now.keys().filter(|k| !was.contains_key(*k)))
    {
        match (was.get(key), now.get(key)) {
            (Some(a), Some(b)) if a == b => {}
            (a, b) => writeln!(
                moved,
                "  {key}: {} -> {}",
                a.map_or("(none)", String::as_str),
                b.map_or("(none)", String::as_str)
            )
            .expect("a string takes a line"),
        }
    }
    panic!(
        "the proxy's verdicts moved from the census in tests/fixtures/forge-census/gitlab.tsv:\n{moved}\
         If the change is meant, run again with FORGE_CENSUS_BLESS=1, read the diff, and say in the PR which rows moved and why."
    );
}

#[test]
fn every_gitlab_row_of_the_census_names_the_recorded_project() {
    purlis_core::unsteered!();
    assert_eq!(
        fill("/api/v4/projects/{id}/merge_requests/{merge_request_iid}"),
        "/api/v4/projects/acme%2Fapp/merge_requests/1"
    );
    assert_eq!(
        fill("/api/v4/projects/{id}/(ref/{ref}/)trigger/pipeline"),
        "/api/v4/projects/acme%2Fapp/trigger/pipeline"
    );
    // A read and a field the lists name are allowed, so a refusal in the table is the route's or
    // the field's, not the project's.
    let policy = policy();
    assert_eq!(
        decide(
            &policy,
            "GET",
            "/api/v4/projects/acme%2Fapp/merge_requests/1",
            b""
        )
        .0,
        "allow"
    );
    let query = format!("query {{ project(fullPath: \"{PATH}\") {{ name }} }}");
    let body = serde_json::to_vec(&serde_json::json!({ "query": query })).expect("json");
    assert_eq!(decide(&policy, "POST", "/api/graphql", &body).0, "allow");
}
