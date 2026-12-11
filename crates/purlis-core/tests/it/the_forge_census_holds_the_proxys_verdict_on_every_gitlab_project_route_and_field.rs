// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The GitLab verdict census** (G9b-A, part of #7795): the GitLab twin of
//! `the_forge_census_holds_the_proxys_verdict_on_every_github_repo_route_and_field`. The forge
//! proxy's judge, `ChatPolicy::decide`, is run on every method and path GitLab's REST
//! description has for one project (`/api/v4/projects/{id}`), on the routes the proxy's own tables
//! name that the description lacks, on every field of GraphQL `Project`, and on every mutation,
//! for one recorded project.
//! The verdicts are the committed table `tests/fixtures/forge-census/gitlab.tsv`, so a new route
//! on GitLab's side or a verdict that changes is a diff with a named row.
//!
//! - The REST operations are `gitlab-rest-operations.tsv`, and the GraphQL fields and mutations
//!   `gitlab-graphql-fields.tsv`, both written by `tools/forge-census-gitlab.mjs` from GitLab's
//!   published description and an introspection of gitlab.com.
//! - `gitlab-rest-carried.tsv` is purlis's own list of the routes the proxy's tables name and the
//!   description lacks (notes, discussions, labels, milestones, approval rules, merge trains).
//!   [`every_gitlab_route_the_proxys_tables_name_has_a_census_row`] fails on a table pattern that
//!   neither file covers.
//!
//! The project is named as `glab` names it, its path URL-encoded (`acme%2Fapp`). Each other path
//! parameter is filled with one fixed value ([`sample`]), each write is sent with the body `{}`,
//! each object field selects `__typename` alone, and each mutation's input gives only the keys it
//! must ([`literal`]). `FORGE_CENSUS_BLESS=1` writes the table again; its diff is read before it
//! is committed.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::PathBuf;

use purlis_core::forge::proxy::{
    AllowedRepo, ChatPolicy, CiObject, CiRef, Decision, ForgeRepoId, Kind, Node, ObjectRepo,
    RequestHead,
};

const PATH: &str = "acme/app";
const ENCODED: &str = "acme%2Fapp";
const HOST: &str = "gitlab.com";
const SHA: &str = "0123456789abcdef0123456789abcdef01234567";
/// The branch the census's jobs and pipelines ran on, which the chat pushed (G9b-D).
const RETRIED: &str = "retried";

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/forge-census")
}

/// The one recorded project every row is decided for, with the id the forge would read for it.
/// The chat pushed [`RETRIED`] at [`SHA`], the branch every job and pipeline ran on, so a retry
/// (G9b-D) shows its verdict on the chat's own branch. No other row names that branch.
fn policy() -> ChatPolicy {
    let repo = AllowedRepo::new(Kind::GitLab, HOST, 443, PATH, "main")
        .expect("the project reads")
        .with_forge_id(ForgeRepoId::for_a_test(42))
        .with_own_branches(&[(RETRIED, SHA)]);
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

/// The one segment a `*splat` (a parameter that may hold a `/`) is filled with: a concrete value,
/// never the name itself.
fn splat(name: &str) -> &'static str {
    match name {
        "package_version" => "1.0.0",
        "package_name" => "app",
        _ => "dir",
    }
}

/// The routes a template names. A group the description writes in parentheses is optional
/// (`(-/)search`, `(ref/{ref}/)trigger/pipeline`, `latest(/)(*suffix_path)`), so a template with
/// groups is two routes, each asked as a row of its own: every group left out, and every group in.
/// A parenthesis written escaped (NuGet's `FindPackagesById\(\)`) is no group, and stays.
fn forms(path: &str) -> Vec<String> {
    let (mut without, mut with) = (String::new(), String::new());
    let (mut grouped, mut inside) = (false, false);
    let mut chars = path.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                let escaped = chars.next().expect("an escape escapes a character");
                for out in [&mut without, &mut with] {
                    out.push('\\');
                    out.push(escaped);
                }
            }
            '(' => (grouped, inside) = (true, true),
            ')' => inside = false,
            c => {
                with.push(c);
                if !inside {
                    without.push(c);
                }
            }
        }
    }
    if grouped {
        vec![without, with]
    } else {
        vec![without]
    }
}

/// A route of [`forms`] with each parameter filled: `{name}` with [`sample`], `*name` with
/// [`splat`]. An escaped parenthesis is sent as a plain one.
fn fill(path: &str) -> String {
    let mut out = String::new();
    let mut chars = path.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => out.extend(chars.next()),
            '{' => {
                let name: String = chars.by_ref().take_while(|&c| c != '}').collect();
                out.push_str(sample(&name));
            }
            '*' => {
                let mut name = String::new();
                while let Some(c) = chars.next_if(|c| c.is_ascii_alphanumeric() || *c == '_') {
                    name.push(c);
                }
                out.push_str(splat(&name));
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

/// The object lookup the census asks with: every global id `gid://gitlab/<Type>/<n>` is an object
/// of `<Type>` in the recorded project. So a mutation that names an object by id shows the verdict
/// on the mutation itself, for an object of the project's own; an object of another project, or
/// one the forge does not answer for, is the proxy's own tests' to cover. Likewise every job and
/// pipeline ran on [`RETRIED`], the chat's own branch, whose tip is [`SHA`] (G9b-D): a retry shows
/// its verdict on the chat's own branch, and another branch's is the proxy's own tests' to cover.
struct InTheProject;

impl ObjectRepo for InTheProject {
    fn repo_of(&self, _: Kind, _: &str, _: u16, node_id: &str) -> Option<Node> {
        let typename = node_id.strip_prefix("gid://gitlab/")?.split('/').next()?;
        Some(Node::new(PATH, typename))
    }

    fn branch_tip(&self, _: Kind, _: &str, _: u16, _: &str, branch: &str) -> Option<String> {
        (branch == RETRIED).then(|| SHA.to_owned())
    }

    fn ci_ref(&self, _: Kind, _: &str, _: u16, _: &str, _: CiObject) -> Option<CiRef> {
        Some(CiRef {
            name: RETRIED.to_owned(),
            tag: false,
            sha: Some(SHA.to_owned()),
        })
    }
}

fn decide(policy: &ChatPolicy, method: &str, target: &str, body: &[u8]) -> (&'static str, String) {
    let head = RequestHead::new(method, HOST, 443, target)
        .with_content_type((!body.is_empty()).then_some("application/json"));
    verdict(&policy.decide(&head, body, &InTheProject))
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

/// Every REST route, from GitLab's description and then from purlis's own list: `(method, path)`,
/// a template with an optional group given once per form.
fn rest_routes() -> Vec<(String, String)> {
    rows("gitlab-rest-operations.tsv")
        .into_iter()
        .chain(rows("gitlab-rest-carried.tsv"))
        .flat_map(|cols| {
            let method = cols[0].clone();
            forms(&cols[1])
                .into_iter()
                .map(move |path| (method.clone(), path))
        })
        .collect()
}

/// Every REST row: `(method, path)` and the verdict.
fn rest_rows(policy: &ChatPolicy) -> Vec<[String; 4]> {
    rest_routes()
        .into_iter()
        .map(|(method, path)| {
            let body: &[u8] = match method.as_str() {
                "GET" | "HEAD" => b"",
                _ => b"{}",
            };
            let (verdict, rule) = decide(policy, &method, &fill(&path), body);
            [method, path, verdict.into(), rule]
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
        // A noteable is an issue or a merge request; the census names a merge request.
        (_, "NoteableID") => "\"gid://gitlab/MergeRequest/1\"".into(),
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

/// Every GraphQL row: one document per field of `Project`, and one per mutation.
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
# mutation (G9b-A, part of #7795).
# Written by the test the_forge_census_holds_the_proxys_verdict_on_every_gitlab_project_route_and_field;
# FORGE_CENSUS_BLESS=1 writes it again. A corrected row names its bug's number in its PR.
# method\tpath\tverdict\trule
";

fn census() -> String {
    let policy = policy();
    let mut out = HEADER.to_owned();
    let mut asked = BTreeSet::new();
    for row in rest_rows(&policy).into_iter().chain(graphql_rows(&policy)) {
        let key = format!("{} {}", row[0], row[1]);
        assert!(asked.insert(key.clone()), "the census asks {key} twice");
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
        forms("/api/v4/projects/{id}/(ref/{ref}/)trigger/pipeline"),
        [
            "/api/v4/projects/{id}/trigger/pipeline",
            "/api/v4/projects/{id}/ref/{ref}/trigger/pipeline"
        ]
    );
    let filled = |template: &str| forms(template).iter().map(|p| fill(p)).collect::<Vec<_>>();
    assert_eq!(
        filled("/api/v4/projects/{id}/releases/permalink/latest(/)(*suffix_path)"),
        [
            "/api/v4/projects/acme%2Fapp/releases/permalink/latest",
            "/api/v4/projects/acme%2Fapp/releases/permalink/latest/dir"
        ]
    );
    assert_eq!(
        filled("/api/v4/projects/{project_id}/packages/nuget/v2/FindPackagesById\\(\\)"),
        ["/api/v4/projects/acme%2Fapp/packages/nuget/v2/FindPackagesById()"]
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

/// The text of the proxy's `rest.rs` from `start` to the first `end` after it, without its `//`
/// comment lines.
fn block(source: &str, start: &str, end: &str) -> String {
    let from = source.find(start).unwrap_or_else(|| {
        panic!("rest.rs no longer holds `{start}`: teach this test its new shape")
    });
    let rest = &source[from + start.len()..];
    let to = rest
        .find(end)
        .unwrap_or_else(|| panic!("`{start}` no longer ends at `{end}`"));
    rest[..to]
        .lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Every `"…"` literal in `text`, in order.
fn quoted(text: &str) -> Vec<String> {
    text.split('"')
        .skip(1)
        .step_by(2)
        .map(str::to_owned)
        .collect()
}

/// Every `(method, pattern)` the proxy's GitLab route tables name, read from its source: the
/// writes it allows, `GITLAB_READS`, `GITLAB_RULE_READS`, `GITLAB_CI_WRITES`,
/// `GITLAB_PIPELINE_TRIGGERS`, and the reads it allows by their first word (or, under
/// `repository`, their second). Read from the text, so that a pattern added there is held here
/// with no list to keep in step.
fn gitlab_table_patterns() -> Vec<(String, Vec<String>)> {
    let rest = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/forge/proxy/rest.rs");
    let source = std::fs::read_to_string(&rest).expect("the proxy's rest.rs reads");
    let mut out = Vec::new();
    for (method, table) in [
        ("GET", "const GITLAB_READS"),
        ("GET", "const GITLAB_RULE_READS"),
        ("POST", "const GITLAB_CI_WRITES"),
        ("POST", "const GITLAB_PIPELINE_TRIGGERS"),
    ] {
        let patterns: Vec<_> = block(&source, table, "];")
            .split("&[")
            .map(quoted)
            .filter(|p| !p.is_empty())
            .collect();
        assert!(!patterns.is_empty(), "{table} names no pattern");
        out.extend(patterns.into_iter().map(|p| (method.to_owned(), p)));
    }
    let writes: Vec<_> = block(&source, "Kind::GitLab => allow(&[", "]),")
        .split("Class::")
        .map(quoted)
        .filter_map(|q| q.split_first().map(|(m, p)| (m.clone(), p.to_vec())))
        .collect();
    assert!(writes.len() >= 10, "the GitLab writes read as {writes:?}");
    out.extend(writes);
    let arms = block(
        &source,
        "Kind::GitLab => match first.as_str() {",
        "_ => false,\n        },",
    );
    let mut first_words = 0;
    for line in arms.lines().filter(|l| l.contains("=> true")) {
        for word in quoted(line) {
            // The arm allows every read under its words: `**` is any rest, none included.
            let pattern = if line.contains("Some(") {
                vec!["repository".to_owned(), word, "**".to_owned()]
            } else {
                vec![word, "**".to_owned()]
            };
            out.push(("GET".to_owned(), pattern));
            first_words += 1;
        }
    }
    assert!(first_words >= 5, "the reads by first word read as {arms}");
    out
}

/// Whether a filled route under the recorded project is one `pattern` names, as the proxy's
/// `matches` reads it: `*` any one segment, `#` a number. A pattern that ends in `**` names every
/// route under the words before it.
fn names(route: &str, pattern: &[String]) -> bool {
    let mut rel: Vec<&str> = route
        .strip_prefix(&format!("/api/v4/projects/{ENCODED}/"))
        .map_or_else(Vec::new, |r| r.split('/').collect());
    let pattern = match pattern.split_last() {
        Some((last, words)) if last == "**" => {
            rel.truncate(words.len());
            words
        }
        _ => pattern,
    };
    rel.len() == pattern.len()
        && rel
            .iter()
            .zip(pattern)
            .all(|(seg, pat)| match pat.as_str() {
                "*" => true,
                "#" => !seg.is_empty() && seg.bytes().all(|b| b.is_ascii_digit()),
                fixed => seg.eq_ignore_ascii_case(fixed),
            })
}

#[test]
fn every_gitlab_route_the_proxys_tables_name_has_a_census_row() {
    purlis_core::unsteered!();
    let routes: Vec<(String, String)> = rest_routes()
        .into_iter()
        .map(|(method, path)| (method, fill(&path)))
        .collect();
    let unpinned: Vec<String> = gitlab_table_patterns()
        .into_iter()
        .filter(|(method, pattern)| {
            !routes
                .iter()
                .any(|(m, route)| m == method && names(route, pattern))
        })
        .map(|(method, pattern)| format!("  {method} {}", pattern.join("/")))
        .collect();
    assert!(
        unpinned.is_empty(),
        "the proxy carries GitLab routes no census row asks; add each to \
         tests/fixtures/forge-census/gitlab-rest-carried.tsv in GitLab's spelling:\n{}",
        unpinned.join("\n")
    );
}
