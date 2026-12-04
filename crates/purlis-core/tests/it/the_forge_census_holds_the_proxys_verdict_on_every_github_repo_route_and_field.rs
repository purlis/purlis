// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The verdict census** (#8827, spec #8825 §6.5): the forge proxy's judge, `ChatPolicy::decide`,
//! run on every method and path GitHub's REST description has under `/repos/{owner}/{repo}`, and
//! on every field of GraphQL `Repository`, for one recorded repo. The verdicts are the committed
//! table `tests/fixtures/forge-census/github.tsv`, so a policy change is a diff someone reads, and
//! a wrong verdict found in real use becomes a corrected row with its bug's number.
//!
//! - The REST operations are `github-rest-operations.tsv` beside it, taken from the published
//!   description by `tools/forge-census-rest-operations.mjs`.
//! - The GraphQL fields are `Repository`'s in `src/forge/github/schema.graphql`, the schema the
//!   crate already builds its own queries against.
//!
//! Each path parameter is filled with one fixed value ([`sample`]), each write is sent with the
//! body `{}`, and each object field selects `__typename` alone, so a row is the verdict on the
//! route or the field itself. `FORGE_CENSUS_BLESS=1` writes the table again; its diff is
//! read before it is committed.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::PathBuf;

use graphql_parser::schema::{Definition, Document, Type, TypeDefinition};
use purlis_core::forge::proxy::{
    AllowedRepo, ChatPolicy, Decision, ForgeRepoId, Kind, NoObjects, RequestHead,
};

const OWNER: &str = "acme";
const REPO: &str = "app";
const API: &str = "api.github.com";
const SHA: &str = "0123456789abcdef0123456789abcdef01234567";

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/forge-census")
}

/// The one recorded repo every row is decided for.
fn policy() -> ChatPolicy {
    let repo = AllowedRepo::new(Kind::GitHub, "github.com", 443, "acme/app", "main")
        .expect("the repo reads")
        .with_node_id("R_acme_app")
        .with_forge_id(ForgeRepoId::for_a_test(1));
    ChatPolicy::new(vec![repo])
}

/// The value a path parameter is filled with: one per name, so every row of a route family is
/// decided on the same values.
fn sample(name: &str, path: &str) -> &'static str {
    match name {
        "owner" | "repo_owner" => OWNER,
        "repo" | "repo_name" => REPO,
        // A ref under `git/` is spelt with its namespace; elsewhere GitHub takes a branch name.
        "ref" if path.contains("/git/") => "heads/feature",
        "ref" | "branch" | "head" => "feature",
        "base" => "main",
        "basehead" => "main...feature",
        "commit_sha" | "sha" | "file_sha" | "tag_sha" | "tree_sha" => SHA,
        "archive_format" => "zipball",
        "tag" => "v1.0.0",
        "path" => "README.md",
        "dir" => "docs",
        "name" => "bug",
        "environment_name" => "production",
        "secret_name" => "SECRET",
        "assignee" | "username" => "octocat",
        "language" => "javascript",
        "ghsa_id" => "GHSA-abcd-efgh-ijkl",
        "uuid" | "sbom_uuid" => "00000000-0000-0000-0000-000000000001",
        "subject_digest" => "sha256:0123456789abcdef",
        "concurrency_group_name" => "group",
        "version" => "1",
        _ => "1",
    }
}

/// `/repos/{owner}/{repo}/pulls/{pull_number}` with each parameter filled.
fn fill(path: &str) -> String {
    let mut out = String::new();
    let mut rest = path;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let close = rest[open..].find('}').expect("a parameter closes") + open;
        out.push_str(sample(&rest[open + 1..close], path));
        rest = &rest[close + 1..];
    }
    out.push_str(rest);
    out
}

fn verdict(decision: &Decision) -> (&'static str, String) {
    match decision {
        Decision::Allow(allowed) => ("allow", format!("{:?}", allowed.class)),
        Decision::Refuse(refusal) => ("refuse", format!("{refusal:?}")),
    }
}

fn decide(policy: &ChatPolicy, method: &str, target: &str, body: &[u8]) -> (&'static str, String) {
    let head = RequestHead::new(method, API, 443, target)
        .with_content_type((!body.is_empty()).then_some("application/json"));
    verdict(&policy.decide(&head, body, &NoObjects))
}

/// Every REST row: `(method, path)` and the verdict.
fn rest_rows(policy: &ChatPolicy) -> Vec<[String; 4]> {
    let operations = std::fs::read_to_string(fixtures().join("github-rest-operations.tsv"))
        .expect("the REST operations are vendored");
    operations
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .map(|line| {
            let mut cols = line.split('\t');
            let method = cols.next().expect("a method");
            let path = cols.next().expect("a path");
            let body: &[u8] = match method {
                "GET" | "HEAD" => b"",
                _ => b"{}",
            };
            let (verdict, rule) = decide(policy, method, &fill(path), body);
            [method.into(), path.into(), verdict.into(), rule]
        })
        .collect()
}

/// The innermost named type of a field or an argument.
fn named<'d>(ty: &'d Type<'_, String>) -> &'d str {
    match ty {
        Type::NamedType(name) => name,
        Type::ListType(inner) | Type::NonNullType(inner) => named(inner),
    }
}

/// A value for a required argument: the forge would answer it, so the field is what is judged.
fn argument(arg: &str, ty: &str, schema: &Document<'_, String>) -> String {
    match (arg, ty) {
        ("refPrefix", _) => "\"refs/heads/\"".into(),
        ("qualifiedName", _) => "\"refs/heads/main\"".into(),
        (_, "Int") => "1".into(),
        (_, "Boolean") => "true".into(),
        (_, "GitObjectID") => format!("\"{SHA}\""),
        (_, _) => match type_definition(schema, ty) {
            Some(TypeDefinition::Enum(e)) => e.values[0].name.clone(),
            _ => "\"x\"".into(),
        },
    }
}

fn type_definition<'d, 'a>(
    schema: &'d Document<'a, String>,
    name: &str,
) -> Option<&'d TypeDefinition<'a, String>> {
    schema.definitions.iter().find_map(|d| match d {
        Definition::TypeDefinition(t) if type_name(t) == name => Some(t),
        _ => None,
    })
}

fn type_name<'d>(t: &'d TypeDefinition<'_, String>) -> &'d str {
    match t {
        TypeDefinition::Scalar(t) => &t.name,
        TypeDefinition::Object(t) => &t.name,
        TypeDefinition::Interface(t) => &t.name,
        TypeDefinition::Union(t) => &t.name,
        TypeDefinition::Enum(t) => &t.name,
        TypeDefinition::InputObject(t) => &t.name,
    }
}

/// Every GraphQL row: one document per field of `Repository`.
fn graphql_rows(policy: &ChatPolicy) -> Vec<[String; 4]> {
    let text = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/forge/github/schema.graphql"),
    )
    .expect("the schema is vendored");
    let schema = graphql_parser::schema::parse_schema::<String>(&text).expect("the schema parses");
    let Some(TypeDefinition::Object(repository)) = type_definition(&schema, "Repository") else {
        panic!("the schema has a Repository object");
    };
    repository
        .fields
        .iter()
        .map(|field| {
            let args: Vec<String> = field
                .arguments
                .iter()
                .filter(|a| matches!(a.value_type, Type::NonNullType(_)) && a.default_value.is_none())
                .map(|a| format!("{}: {}", a.name, argument(&a.name, named(&a.value_type), &schema)))
                .collect();
            let args = if args.is_empty() { String::new() } else { format!("({})", args.join(", ")) };
            let leaf = matches!(
                type_definition(&schema, named(&field.field_type)),
                Some(TypeDefinition::Scalar(_) | TypeDefinition::Enum(_)) | None
            );
            let selection = if leaf { "" } else { " { __typename }" };
            let query = format!(
                "query {{ repository(owner: \"{OWNER}\", name: \"{REPO}\") {{ {}{args}{selection} }} }}",
                field.name
            );
            let body = serde_json::to_vec(&serde_json::json!({ "query": query })).expect("json");
            let (verdict, rule) = decide(policy, "POST", "/graphql", &body);
            ["QUERY".into(), format!("Repository.{}", field.name), verdict.into(), rule]
        })
        .collect()
}

const HEADER: &str = "\
# The forge proxy's verdict (ChatPolicy::decide) on every GitHub route and Repository field (#8827).
# Written by the test the_forge_census_holds_the_proxys_verdict_on_every_github_repo_route_and_field;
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
fn the_forge_census_holds_the_proxys_verdict_on_every_github_repo_route_and_field() {
    purlis_core::unsteered!();
    let path = fixtures().join("github.tsv");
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
        "the proxy's verdicts moved from the census in tests/fixtures/forge-census/github.tsv:\n{moved}\
         If the change is meant, run again with FORGE_CENSUS_BLESS=1, read the diff, and say in the PR which rows moved and why."
    );
}

#[test]
fn every_route_of_the_census_names_its_repo_with_the_recorded_owner_and_name() {
    purlis_core::unsteered!();
    assert_eq!(
        fill("/repos/{owner}/{repo}/git/refs/{ref}"),
        "/repos/acme/app/git/refs/heads/feature"
    );
    assert_eq!(
        fill("/repos/{owner}/{repo}/compare/{basehead}"),
        "/repos/acme/app/compare/main...feature"
    );
    // A read the list names is allowed, so a refusal in the table is the route's, not the repo's.
    assert_eq!(
        decide(&policy(), "GET", "/repos/acme/app/pulls/1", b"").0,
        "allow"
    );
}
