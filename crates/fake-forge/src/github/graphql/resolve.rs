// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The read resolvers**, over the model GitHub's REST reads ([`super::super::model`]), so a
//! GraphQL read and a REST read of the same object agree: a pull request's `mergeable` is
//! REST's (`UNKNOWN` on the first read of a pair of tips, the `git merge-tree` answer once the
//! clock has moved), its counts are REST's `pulls/{n}`, and a search reads its query with the
//! matcher `search/issues` uses ([`super::super::search`]).
//!
//! The roots: `viewer`, `repository` (`pullRequest`, `pullRequests`, `issue`, `issues`,
//! `issueOrPullRequest`, `mergeQueue`, `milestones`, `milestone`, `labels`, `label`, `ref`,
//! `defaultBranchRef`, the repo's settings), `search(type: ISSUE)`, `node`, `nodes`, `user`,
//! `organization`, `rateLimit`, and the introspection fields `__type` and `__schema`, answered
//! from the schema itself.
//!
//! **Empty by the model, not by default.** A list the model has no objects for — reviews, review
//! requests, assignees, project items, releases — is the empty answer GitHub gives a repo that
//! has none, because nothing in the fake can make one. The merge queue is the queue model's
//! ([`crate::github::queue`], #8833); CI is the scripted CI's ([`crate::github::ci::rollup`]). Anything else, asked for by a field of the schema, is
//! [`Fail::NoResolver`], an error naming it.

use std::rc::Rc;

use base64::Engine as _;
use serde_json::{Value, json};

use super::exec::{Args, Cx, Fail, GIT_COST, Out, Page, cursor, page};
use super::schema::{ArgDef, DirectiveDef, EnumDef, FieldDef, Kind, TypeRef, deprecation};
use super::validate::shown;
use crate::github::ci::rollup::{self, Node};
use crate::github::git;
use crate::github::model::{EventKind, HTML, Item, State, issue_id, stamp};
use crate::github::queue::EntryView;
use crate::github::search::{Refusal, Search};

/// The one repo, its owner and the one login the fake serves.
const OWNER: &str = "acme";
const NAME: &str = "app";
const LOGIN: &str = "octocat";

/// An object a resolver answers.
#[derive(Clone)]
pub(crate) enum Obj {
    Query,
    Mutation,
    Repo,
    Pull(u64),
    Issue(u64),
    /// octocat, the one user.
    User,
    /// acme, the repo's owner.
    Org,
    Label(String),
    Milestone(u64),
    Comment {
        number: u64,
        id: u64,
    },
    /// A commit, as REST's `commits/{sha}` renders it.
    Commit(Rc<Value>),
    /// A pull request's commit, as REST's `pulls/{n}/commits` renders it.
    PullCommit(Rc<Value>),
    /// A branch, by name.
    Ref(String),
    /// A connection's page.
    Page(Rc<Page>),
    /// An edge: its place in the whole list, and its node.
    Edge(usize, Rc<Out>),
    PageInfo(Rc<Page>),
    /// A value object (a payload, a summary, the rate limit): its fields.
    Map(Rc<Vec<(&'static str, Out)>>),
    /// A value object that is one of a union's types, by its name.
    Typed(&'static str, Rc<Vec<(&'static str, Out)>>),
    /// The merge queue of a branch.
    MergeQueue(String),
    /// An entry of a merge queue, as it read when the field was resolved.
    QueueEntry(Rc<EntryView>),
    ReactionGroup(&'static str),
    /// `__Schema`.
    Schema,
    /// `__Type`.
    Type(Ty),
    /// `__Field`.
    Field(&'static FieldDef),
    /// `__InputValue`.
    Input(&'static ArgDef),
    /// `__EnumValue`.
    Enum(&'static EnumDef),
    /// `__Directive`.
    Directive(&'static DirectiveDef),
    /// A CI object: a rollup, a check run, a status, a suite, a workflow run or a workflow.
    Ci(Node),
}

/// A type introspection describes: a named type, or a field's type as written.
#[derive(Clone, Copy)]
pub(crate) enum Ty {
    Name(&'static str),
    Ref(&'static TypeRef),
}

/// The type `obj` is, where the field that answered it says `declared`.
pub(crate) fn typename(obj: &Obj, declared: &'static str) -> &'static str {
    match obj {
        Obj::Query => "Query",
        Obj::Mutation => "Mutation",
        Obj::Repo => "Repository",
        Obj::Pull(_) => "PullRequest",
        Obj::Issue(_) => "Issue",
        Obj::User => "User",
        Obj::Org => "Organization",
        Obj::Label(_) => "Label",
        Obj::Milestone(_) => "Milestone",
        Obj::Comment { .. } => "IssueComment",
        Obj::Commit(_) => "Commit",
        Obj::PullCommit(_) => "PullRequestCommit",
        Obj::Ref(_) => "Ref",
        Obj::MergeQueue(_) => "MergeQueue",
        Obj::QueueEntry(_) => "MergeQueueEntry",
        Obj::ReactionGroup(_) => "ReactionGroup",
        Obj::Schema => "__Schema",
        Obj::Type(_) => "__Type",
        Obj::Field(_) => "__Field",
        Obj::Input(_) => "__InputValue",
        Obj::Enum(_) => "__EnumValue",
        Obj::Directive(_) => "__Directive",
        Obj::Ci(node) => rollup::typename(node),
        Obj::Typed(name, _) => name,
        Obj::Page(_) | Obj::Edge(..) | Obj::PageInfo(_) | Obj::Map(_) => declared,
    }
}

/// Field `name` of `obj`.
pub(crate) fn field(cx: &Cx<'_>, obj: &Obj, name: &str, args: &Args) -> Result<Out, Fail> {
    match obj {
        Obj::Query => query(cx, name, args),
        Obj::Mutation => super::mutate::field(cx, name, args),
        Obj::Repo => repo(cx, name, args),
        Obj::Pull(n) => pull(cx, *n, name, args),
        Obj::Issue(n) => issue(cx, *n, name, args),
        Obj::User => user(name),
        Obj::Org => org(name),
        Obj::Label(label) => self::label(cx, label, name),
        Obj::Milestone(n) => milestone(cx, *n, name),
        Obj::Comment { number, id } => comment(cx, *number, *id, name),
        Obj::Commit(json) => commit(cx, json, name, args),
        Obj::PullCommit(json) => match name {
            "commit" => Ok(Out::Obj(Obj::Commit(json.clone()))),
            "id" => Ok(Out::leaf(format!("PURC_{}", sha(json)))),
            "url" => Ok(Out::leaf(format!("{HTML}/commit/{}", sha(json)))),
            _ => Err(Fail::NoResolver),
        },
        Obj::Ref(branch) => git_ref(cx, branch, name, args),
        Obj::Page(page) => match name {
            "nodes" => Ok(Out::List(
                page.items.iter().map(|(_, o)| o.clone()).collect(),
            )),
            "edges" => Ok(Out::List(
                page.items
                    .iter()
                    .map(|(n, o)| Out::Obj(Obj::Edge(*n, Rc::new(o.clone()))))
                    .collect(),
            )),
            "pageInfo" => Ok(Out::Obj(Obj::PageInfo(page.clone()))),
            "totalCount" | "issueCount" => Ok(Out::leaf(page.total)),
            _ => page
                .extra
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, o)| o.clone())
                .ok_or(Fail::NoResolver),
        },
        Obj::Edge(n, node) => match name {
            "node" => Ok((**node).clone()),
            "cursor" => Ok(Out::leaf(cursor(*n))),
            _ => Err(Fail::NoResolver),
        },
        Obj::PageInfo(page) => match name {
            "hasNextPage" => Ok(Out::leaf(page.has_next)),
            "hasPreviousPage" => Ok(Out::leaf(page.has_previous)),
            "startCursor" => Ok(Out::maybe(page.items.first().map(|(n, _)| cursor(*n)))),
            "endCursor" => Ok(Out::maybe(page.items.last().map(|(n, _)| cursor(*n)))),
            _ => Err(Fail::NoResolver),
        },
        Obj::Map(fields) | Obj::Typed(_, fields) => fields
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, o)| o.clone())
            .ok_or(Fail::NoResolver),
        Obj::MergeQueue(branch) => match name {
            "id" => Ok(Out::leaf("MQ_1")),
            "url" => Ok(Out::leaf(format!("{HTML}/queue/{branch}"))),
            "resourcePath" => Ok(Out::leaf(format!("/acme/app/queue/{branch}"))),
            "entries" => conn(
                cx.forge
                    .entry_views(branch)
                    .into_iter()
                    .map(|v| Out::Obj(Obj::QueueEntry(Rc::new(v))))
                    .collect(),
                args,
            ),
            "repository" => Ok(Out::Obj(Obj::Repo)),
            "nextEntryEstimatedTimeToMerge" => Ok(Out::Null),
            _ => Err(Fail::NoResolver),
        },
        Obj::QueueEntry(view) => queue_entry(cx, view, name),
        Obj::ReactionGroup(content) => match name {
            "content" => Ok(Out::leaf(*content)),
            "users" | "reactors" => conn(Vec::new(), args),
            "viewerHasReacted" => Ok(Out::leaf(false)),
            "createdAt" => Ok(Out::Null),
            _ => Err(Fail::NoResolver),
        },
        Obj::Ci(node) => rollup::field(cx, node, name, args),
        Obj::Schema => schema_field(cx, name),
        Obj::Type(ty) => type_field(cx, *ty, name, args),
        Obj::Field(def) => match name {
            "name" => Ok(Out::leaf(def.name)),
            "description" => Ok(Out::maybe(def.description.clone())),
            "args" => Ok(Out::List(
                def.arguments
                    .iter()
                    .map(|a| Out::Obj(Obj::Input(a)))
                    .collect(),
            )),
            "type" => Ok(Out::Obj(Obj::Type(Ty::Ref(&def.field_type)))),
            "isDeprecated" => Ok(Out::leaf(deprecation(&def.directives).is_some())),
            "deprecationReason" => Ok(Out::maybe(deprecation(&def.directives))),
            _ => Err(Fail::NoResolver),
        },
        Obj::Input(def) => match name {
            "name" => Ok(Out::leaf(def.name)),
            "description" => Ok(Out::maybe(def.description.clone())),
            "type" => Ok(Out::Obj(Obj::Type(Ty::Ref(&def.value_type)))),
            "defaultValue" => Ok(Out::maybe(def.default_value.as_ref().map(shown))),
            "isDeprecated" => Ok(Out::leaf(deprecation(&def.directives).is_some())),
            "deprecationReason" => Ok(Out::maybe(deprecation(&def.directives))),
            _ => Err(Fail::NoResolver),
        },
        Obj::Enum(def) => match name {
            "name" => Ok(Out::leaf(def.name)),
            "description" => Ok(Out::maybe(def.description.clone())),
            "isDeprecated" => Ok(Out::leaf(deprecation(&def.directives).is_some())),
            "deprecationReason" => Ok(Out::maybe(deprecation(&def.directives))),
            _ => Err(Fail::NoResolver),
        },
        Obj::Directive(def) => match name {
            "name" => Ok(Out::leaf(def.name)),
            "description" => Ok(Out::maybe(def.description.clone())),
            "isRepeatable" => Ok(Out::leaf(def.repeatable)),
            "locations" => Ok(Out::List(
                def.locations
                    .iter()
                    .map(|l| Out::leaf(l.as_str()))
                    .collect(),
            )),
            "args" => {
                let all = args.bool("includeDeprecated").unwrap_or(false);
                Ok(Out::List(
                    def.arguments
                        .iter()
                        .filter(|a| all || deprecation(&a.directives).is_none())
                        .map(|a| Out::Obj(Obj::Input(a)))
                        .collect(),
                ))
            }
            _ => Err(Fail::NoResolver),
        },
    }
}

/// `all`, paged as `args` ask, as a connection.
pub(crate) fn conn(all: Vec<Out>, args: &Args) -> Result<Out, Fail> {
    Ok(Out::Obj(Obj::Page(Rc::new(page(all, args)?))))
}

/// A value object of `fields`.
pub(crate) fn map(fields: Vec<(&'static str, Out)>) -> Out {
    Out::Obj(Obj::Map(Rc::new(fields)))
}

/// Commit `sha` as REST's `commits/{sha}` reads it, read from git once per execution and
/// charged as the work it is.
pub(crate) fn read_commit(cx: &Cx<'_>, sha: &str) -> Option<Value> {
    if let Some(read) = cx.git.borrow().commits.get(sha) {
        return read.clone();
    }
    cx.charge(GIT_COST);
    let read = git::read_commit(&cx.forge.bare, sha);
    cx.git
        .borrow_mut()
        .commits
        .insert(sha.to_owned(), read.clone());
    read
}

/// The commits `head` has that `base` does not, read once per execution.
fn commit_range(cx: &Cx<'_>, base: &str, head: &str) -> Vec<Value> {
    let key = (base.to_owned(), head.to_owned());
    if let Some(read) = cx.git.borrow().ranges.get(&key) {
        return read.clone();
    }
    cx.charge(GIT_COST);
    let read = git::commits(&cx.forge.bare, base, head);
    cx.git.borrow_mut().ranges.insert(key, read.clone());
    read
}

fn sha(json: &Value) -> &str {
    json["sha"].as_str().unwrap_or_default()
}

// ---- the roots ----

fn query(cx: &Cx<'_>, name: &str, args: &Args) -> Result<Out, Fail> {
    match name {
        "viewer" => Ok(Out::Obj(Obj::User)),
        "repository" => {
            let owner = args.str("owner").unwrap_or_default();
            let repo = args.str("name").unwrap_or_default();
            // There are no renames to follow.
            let _ = args.get("followRenames");
            if owner.eq_ignore_ascii_case(OWNER) && repo.eq_ignore_ascii_case(NAME) {
                Ok(Out::Obj(Obj::Repo))
            } else {
                Err(Fail::NotFound(format!(
                    "Could not resolve to a Repository with the name '{owner}/{repo}'."
                )))
            }
        }
        "user" => match args.str("login") {
            Some(login) if login.eq_ignore_ascii_case(LOGIN) => Ok(Out::Obj(Obj::User)),
            login => Err(Fail::NotFound(format!(
                "Could not resolve to a User with the login of '{}'.",
                login.unwrap_or_default()
            ))),
        },
        "organization" => match args.str("login") {
            Some(login) if login.eq_ignore_ascii_case(OWNER) => Ok(Out::Obj(Obj::Org)),
            login => Err(Fail::NotFound(format!(
                "Could not resolve to an Organization with the login of '{}'.",
                login.unwrap_or_default()
            ))),
        },
        "node" => {
            let id = args.str("id").unwrap_or_default();
            node(cx, id).map(Out::Obj).ok_or_else(|| no_node(id))
        }
        // An id that names nothing is a null in its place, with its `NOT_FOUND`; the others
        // are read all the same.
        "nodes" => Ok(Out::List(
            args.strs("ids")
                .unwrap_or_default()
                .iter()
                .map(|id| match node(cx, id) {
                    Some(obj) => Out::Obj(obj),
                    None => Out::Error("NOT_FOUND", not_found_message(id)),
                })
                .collect(),
        )),
        "search" => search(cx, args),
        "rateLimit" => {
            // As REST's `rate_limit` reads it: nothing is ever spent.
            let _ = args.get("dryRun");
            Ok(map(vec![
                ("limit", Out::leaf(5000)),
                ("cost", Out::leaf(1)),
                ("remaining", Out::leaf(5000)),
                ("used", Out::leaf(0)),
                ("resetAt", Out::leaf("2026-01-01T01:00:00Z")),
                ("nodeCount", Out::leaf(0)),
            ]))
        }
        "__schema" => Ok(Out::Obj(Obj::Schema)),
        "__type" => {
            let wanted = args.str("name").unwrap_or_default();
            Ok(cx
                .schema
                .names()
                .find(|n| *n == wanted)
                .map_or(Out::Null, |n| Out::Obj(Obj::Type(Ty::Name(n)))))
        }
        _ => Err(Fail::NoResolver),
    }
}

/// GitHub's error for an id that names nothing.
pub(crate) fn no_node(id: &str) -> Fail {
    Fail::NotFound(not_found_message(id))
}

fn not_found_message(id: &str) -> String {
    format!("Could not resolve to a node with the global id of '{id}'")
}

/// The issue a node id of GitHub's first form names: `05:Issue<numeric id>` in base64, by which
/// the forge proxy places the issues a REST relation names (ADR 0128).
fn first_form_issue(cx: &Cx<'_>, id: &str) -> Option<Obj> {
    let decoded = base64::engine::general_purpose::STANDARD.decode(id).ok()?;
    let wanted: u64 = std::str::from_utf8(&decoded)
        .ok()?
        .strip_prefix("05:Issue")?
        .parse()
        .ok()?;
    let model = cx.forge.model();
    let item = model
        .github
        .items
        .values()
        .find(|i| i.pull.is_none() && issue_id(i.number) == wanted)?;
    Some(Obj::Issue(item.number))
}

/// The object global id `id` names, as the model's REST renders ids (`PR_1`, `I_2`, `LA_101`),
/// or an issue by the first form of its node id.
pub(crate) fn node(cx: &Cx<'_>, id: &str) -> Option<Obj> {
    if let Some(issue) = first_form_issue(cx, id) {
        return Some(issue);
    }
    let (prefix, rest) = id.split_once('_')?;
    let model = cx.forge.model();
    let repo = &model.github;
    let number = || rest.parse::<u64>().ok();
    match (prefix, rest) {
        ("R", "acme_app") => Some(Obj::Repo),
        ("U", "1") => Some(Obj::User),
        ("O", "2") => Some(Obj::Org),
        ("PR", _) => {
            let n = number()?;
            repo.items.get(&n)?.pull.as_ref()?;
            Some(Obj::Pull(n))
        }
        ("I", _) => {
            let n = number()?;
            repo.items.get(&n).filter(|i| i.pull.is_none())?;
            Some(Obj::Issue(n))
        }
        ("LA", _) => {
            let label = repo.labels.iter().find(|l| Some(l.id) == number())?;
            Some(Obj::Label(label.name.clone()))
        }
        ("MI", _) => {
            let n = number()?;
            repo.milestones
                .contains_key(&n)
                .then_some(Obj::Milestone(n))
        }
        ("IC", _) => {
            let id = number()?;
            let item = repo
                .items
                .values()
                .find(|i| i.comments.iter().any(|c| c.id == id))?;
            Some(Obj::Comment {
                number: item.number,
                id,
            })
        }
        _ => None,
    }
}

/// `search(query:, type: ISSUE)`, read by the matcher REST's `search/issues` reads `q` with,
/// newest first as REST lists it with no `sort`.
fn search(cx: &Cx<'_>, args: &Args) -> Result<Out, Fail> {
    match args.str("type") {
        Some("ISSUE") => {}
        other => {
            return Err(Fail::NotModelled(format!(
                "a search of type {}",
                other.unwrap_or("null")
            )));
        }
    }
    let q = args.str("query").unwrap_or_default();
    let search = match Search::parse(q) {
        Ok(search) => search,
        Err(Refusal::Missing) => return Err(Fail::NotModelled("an empty search".to_owned())),
        Err(Refusal::Unsearchable) => {
            return Err(Fail::Unprocessable(
                crate::github::reads::UNSEARCHABLE.to_owned(),
            ));
        }
        Err(Refusal::Unmodelled(terms)) => {
            return Err(Fail::NotModelled(format!(
                "the search terms {}",
                terms.join(" ")
            )));
        }
    };
    let found: Vec<Out> = {
        let model = cx.forge.model();
        model
            .github
            .items
            .values()
            .rev()
            .filter(|i| search.matches(i, &model.github.milestones))
            .map(item_obj)
            .collect()
    };
    conn(found, args)
}

fn item_obj(item: &Item) -> Out {
    Out::Obj(if item.pull.is_some() {
        Obj::Pull(item.number)
    } else {
        Obj::Issue(item.number)
    })
}

// ---- the repository ----

fn repo(cx: &Cx<'_>, name: &str, args: &Args) -> Result<Out, Fail> {
    let leaf = |v: Value| Ok(Out::Leaf(v));
    match name {
        "id" => leaf(json!("R_acme_app")),
        "databaseId" => leaf(json!(crate::github::model::REPO_ID)),
        "name" => leaf(json!(NAME)),
        "nameWithOwner" => leaf(json!("acme/app")),
        "owner" => Ok(Out::Obj(Obj::Org)),
        "url" => leaf(json!(HTML)),
        "resourcePath" => leaf(json!("/acme/app")),
        "sshUrl" => leaf(json!("git@github.com:acme/app.git")),
        "description" | "homepageUrl" | "parent" | "templateRepository" | "latestRelease"
        | "licenseInfo" | "codeOfConduct" | "mirrorUrl" | "lockReason" | "primaryLanguage" => {
            Ok(Out::Null)
        }
        "visibility" => leaf(json!("PUBLIC")),
        "isPrivate"
        | "isFork"
        | "isArchived"
        | "isTemplate"
        | "isEmpty"
        | "isDisabled"
        | "isLocked"
        | "isMirror"
        | "hasWikiEnabled"
        | "hasProjectsEnabled"
        | "hasDiscussionsEnabled"
        | "deleteBranchOnMerge"
        | "isSecurityPolicyEnabled" => leaf(json!(false)),
        "autoMergeAllowed" => leaf(json!(cx.forge.model().github.auto_merge_allowed)),
        "hasIssuesEnabled"
        | "isInOrganization"
        | "isBlankIssuesEnabled"
        | "mergeCommitAllowed"
        | "squashMergeAllowed"
        | "rebaseMergeAllowed" => leaf(json!(true)),
        // octocat owns every object the fake makes (`author_association: OWNER`); its permission
        // on the repo is `admin` until a test sets another (`FakeForge::set_permission`).
        "viewerPermission" => leaf(json!(cx.forge.model().github.permission.graphql_name())),
        "createdAt" | "updatedAt" | "pushedAt" => leaf(json!(stamp(std::time::Duration::ZERO))),
        "defaultBranchRef" => Ok(Out::Obj(Obj::Ref("main".to_owned()))),
        "ref" => {
            let wanted = args.str("qualifiedName").unwrap_or_default();
            let branch = wanted.strip_prefix("refs/heads/").unwrap_or(wanted);
            Ok(if cx.forge.tip(branch).is_some() {
                Out::Obj(Obj::Ref(branch.to_owned()))
            } else {
                Out::Null
            })
        }
        "pullRequest" => {
            let n = args.u64("number").unwrap_or_default();
            if is_pull(cx, n) == Some(true) {
                Ok(Out::Obj(Obj::Pull(n)))
            } else {
                Err(Fail::NotFound(format!(
                    "Could not resolve to a PullRequest with the number of {n}."
                )))
            }
        }
        "issue" => {
            let n = args.u64("number").unwrap_or_default();
            if is_pull(cx, n) == Some(false) {
                Ok(Out::Obj(Obj::Issue(n)))
            } else {
                Err(Fail::NotFound(format!(
                    "Could not resolve to an Issue with the number of {n}."
                )))
            }
        }
        "issueOrPullRequest" => {
            let n = args.u64("number").unwrap_or_default();
            match is_pull(cx, n) {
                Some(true) => Ok(Out::Obj(Obj::Pull(n))),
                Some(false) => Ok(Out::Obj(Obj::Issue(n))),
                None => Err(Fail::NotFound(format!(
                    "Could not resolve to an issue or pull request with the number of {n}."
                ))),
            }
        }
        "pullRequests" => items(cx, args, true),
        "issues" => items(cx, args, false),
        "mergeQueue" => {
            let branch = args.str("branch").unwrap_or("main");
            Ok(Out::Obj(Obj::MergeQueue(branch.to_owned())))
        }
        "milestones" => milestones(cx, args),
        "milestone" => {
            let n = args.u64("number").unwrap_or_default();
            let exists = cx.forge.model().github.milestones.contains_key(&n);
            Ok(if exists {
                Out::Obj(Obj::Milestone(n))
            } else {
                Out::Null
            })
        }
        "labels" => repo_labels(cx, args),
        "label" => {
            let wanted = args.str("name").unwrap_or_default();
            let model = cx.forge.model();
            let found = model
                .github
                .labels
                .iter()
                .find(|l| l.name.eq_ignore_ascii_case(wanted));
            Ok(found.map_or(Out::Null, |l| Out::Obj(Obj::Label(l.name.clone()))))
        }
        "assignableUsers" | "mentionableUsers" | "collaborators" => {
            conn(vec![Out::Obj(Obj::User)], args)
        }
        // Nothing in the fake makes a release, a topic, a fork or a star; an empty list's order
        // is moot.
        "releases" | "repositoryTopics" | "forks" | "languages" => {
            let _ = args.get("orderBy");
            conn(Vec::new(), args)
        }
        "pullRequestTemplates" => pull_request_templates(cx),
        // GitHub reads these from the default branch's files. With none there the answer is
        // empty; where there are, the fake does not read them, and says so.
        "issueTemplates" | "contactLinks" | "fundingLinks" => {
            let path = if name == "fundingLinks" {
                ".github/FUNDING.yml"
            } else {
                ".github/ISSUE_TEMPLATE"
            };
            if default_branch_has(cx, path) {
                Err(Fail::NotModelled(format!("{name} read from {path}")))
            } else {
                Ok(Out::List(Vec::new()))
            }
        }
        "release" => {
            let _ = args.get("tagName");
            Ok(Out::Null)
        }
        _ => Err(Fail::NoResolver),
    }
}

/// Whether `main` holds anything at `path`.
fn default_branch_has(cx: &Cx<'_>, path: &str) -> bool {
    let Some(tip) = cx.forge.tip("main") else {
        return false;
    };
    let key = (tip, path.to_owned());
    if let Some(read) = cx.git.borrow().paths.get(&key) {
        return *read;
    }
    cx.charge(GIT_COST);
    let has = git::entry(&cx.forge.bare, &key.0, path).is_some();
    cx.git.borrow_mut().paths.insert(key, has);
    has
}

/// The pull request template GitHub offers: `pull_request_template.md`, its name read case
/// aside, at the root, in `.github/` or in `docs/` of the default branch. A
/// `PULL_REQUEST_TEMPLATE/` folder of several is not modelled. Unverified: whether `filename`
/// is the base name or the path waits for a capture (A7c).
fn pull_request_templates(cx: &Cx<'_>) -> Result<Out, Fail> {
    let Some(tip) = cx.forge.tip("main") else {
        return Ok(Out::List(Vec::new()));
    };
    if let Some(read) = cx.git.borrow().templates.get(&tip) {
        return Ok(Out::List(read.clone()));
    }
    cx.charge(GIT_COST);
    let bare = &cx.forge.bare;
    let mut templates = Vec::new();
    for dir in ["", ".github/", "docs/"] {
        let tree = format!("{tip}:{dir}");
        for entry in git::ls_tree(bare, &tree, false) {
            let lower = entry.path.to_ascii_lowercase();
            if lower == "pull_request_template" && entry.kind == "tree" {
                return Err(Fail::NotModelled(format!(
                    "pullRequestTemplates from the folder {dir}{}",
                    entry.path
                )));
            }
            if lower == "pull_request_template.md" && entry.kind == "blob" {
                let body = String::from_utf8_lossy(&git::blob(bare, &entry.sha)).into_owned();
                templates.push(map(vec![
                    ("body", Out::leaf(body)),
                    ("filename", Out::leaf(entry.path.clone())),
                    ("repository", Out::Obj(Obj::Repo)),
                ]));
            }
        }
    }
    cx.git.borrow_mut().templates.insert(tip, templates.clone());
    Ok(Out::List(templates))
}

/// Whether number `n` is a pull request (`Some(true)`), an issue, or nothing.
fn is_pull(cx: &Cx<'_>, n: u64) -> Option<bool> {
    let model = cx.forge.model();
    model.github.items.get(&n).map(|i| i.pull.is_some())
}

/// GitHub's state enum of `item`.
fn state(item: &Item) -> &'static str {
    match item.state {
        State::Open => "OPEN",
        State::Closed if item.pull.as_ref().is_some_and(|p| p.merged.is_some()) => "MERGED",
        State::Closed => "CLOSED",
    }
}

/// `orderBy: {field, direction}` on a list of issues or pull requests, oldest first where it
/// is not sent.
fn ordered(items: &mut [&Item], order: &Args) -> Result<(), Fail> {
    match order.str("field") {
        None | Some("CREATED_AT") => items.sort_by_key(|i| i.number),
        Some("UPDATED_AT") => items.sort_by_key(|i| (i.updated_at, i.number)),
        Some("COMMENTS") => items.sort_by_key(|i| (i.comments.len(), i.number)),
        Some(other) => return Err(Fail::NotModelled(format!("orderBy field {other}"))),
    }
    if order.str("direction") == Some("DESC") {
        items.reverse();
    }
    Ok(())
}

/// `pullRequests` or `issues`: by state, label, head and base (pull requests), or author and
/// milestone (issues, through `filterBy`).
fn items(cx: &Cx<'_>, args: &Args, pulls: bool) -> Result<Out, Fail> {
    let states = args.strs("states");
    let labels = args.strs("labels");
    let head = args.str("headRefName").map(str::to_owned);
    let base = args.str("baseRefName").map(str::to_owned);
    let filter = args.object("filterBy");
    let order = args.object("orderBy");
    let mut by_author = None;
    let mut milestone = None;
    let mut filter_states = None;
    let mut filter_labels = None;
    if !pulls {
        by_author = filter.str("createdBy").map(str::to_owned);
        milestone = filter.str("milestoneNumber").map(str::to_owned);
        filter_states = filter.strs("states");
        filter_labels = filter.strs("labels");
        let unread = filter.unread();
        if !unread.is_empty() {
            return Err(Fail::NotModelled(format!(
                "filterBy {{{}}}",
                unread.join(", ")
            )));
        }
    }
    let found: Vec<Out> = {
        let model = cx.forge.model();
        let mut found: Vec<&Item> = model
            .github
            .items
            .values()
            .filter(|i| i.pull.is_some() == pulls)
            .filter(|i| {
                [&states, &filter_states]
                    .into_iter()
                    .flatten()
                    .all(|s| s.iter().any(|s| s == state(i)))
            })
            .filter(|i| {
                [&labels, &filter_labels].into_iter().flatten().all(|want| {
                    want.iter()
                        .any(|w| i.labels.iter().any(|l| l.eq_ignore_ascii_case(w)))
                })
            })
            .filter(|i| {
                i.pull.as_ref().is_none_or(|p| {
                    head.as_ref().is_none_or(|h| *h == p.head)
                        && base.as_ref().is_none_or(|b| *b == p.base)
                })
            })
            .filter(|_| {
                by_author
                    .as_ref()
                    .is_none_or(|a| a.eq_ignore_ascii_case(LOGIN))
            })
            .filter(|i| {
                milestone
                    .as_ref()
                    .is_none_or(|m| i.milestone.is_some_and(|n| n.to_string() == *m))
            })
            .collect();
        ordered(&mut found, &order)?;
        let unread = order.unread();
        if !unread.is_empty() {
            return Err(Fail::NotModelled(format!(
                "orderBy {{{}}}",
                unread.join(", ")
            )));
        }
        found.into_iter().map(item_obj).collect()
    };
    conn(found, args)
}

fn milestones(cx: &Cx<'_>, args: &Args) -> Result<Out, Fail> {
    let states = args.strs("states");
    let order = args.object("orderBy");
    let found: Vec<Out> = {
        let model = cx.forge.model();
        let mut found: Vec<_> = model
            .github
            .milestones
            .iter()
            .filter(|(_, m)| {
                let state = match m.state {
                    State::Open => "OPEN",
                    State::Closed => "CLOSED",
                };
                states.as_ref().is_none_or(|s| s.iter().any(|s| s == state))
            })
            .collect();
        match order.str("field") {
            None | Some("NUMBER") => found.sort_by_key(|(n, _)| **n),
            Some("CREATED_AT") => found.sort_by_key(|(n, m)| (m.created_at, **n)),
            Some("DUE_DATE") => found.sort_by(|a, b| a.1.due_on.cmp(&b.1.due_on)),
            Some(other) => return Err(Fail::NotModelled(format!("orderBy field {other}"))),
        }
        if order.str("direction") == Some("DESC") {
            found.reverse();
        }
        found
            .into_iter()
            .map(|(n, _)| Out::Obj(Obj::Milestone(*n)))
            .collect()
    };
    conn(found, args)
}

/// A repo's `labels`, oldest first unless `orderBy: {field, direction}` (`LabelOrder`) says
/// otherwise: gh 2.106's `gh pr edit --add-label` lists them by `NAME` (#8023).
fn repo_labels(cx: &Cx<'_>, args: &Args) -> Result<Out, Fail> {
    let order = args.object("orderBy");
    let found: Vec<Out> = {
        let model = cx.forge.model();
        let mut found: Vec<_> = model.github.labels.iter().collect();
        match order.str("field") {
            None | Some("CREATED_AT") => found.sort_by_key(|l| l.id),
            Some("NAME") => found.sort_by(|a, b| a.name.cmp(&b.name)),
            Some(other) => return Err(Fail::NotModelled(format!("orderBy field {other}"))),
        }
        if order.str("direction") == Some("DESC") {
            found.reverse();
        }
        found
            .into_iter()
            .map(|l| Out::Obj(Obj::Label(l.name.clone())))
            .collect()
    };
    conn(found, args)
}

fn git_ref(cx: &Cx<'_>, branch: &str, name: &str, args: &Args) -> Result<Out, Fail> {
    match name {
        "compare" => Ok(comparison(
            cx,
            branch,
            args.str("headRef").unwrap_or_default(),
        )),
        "name" => Ok(Out::leaf(branch)),
        "prefix" => Ok(Out::leaf("refs/heads/")),
        "id" => Ok(Out::leaf(format!("REF_{branch}"))),
        "repository" => Ok(Out::Obj(Obj::Repo)),
        "target" => Ok(cx
            .forge
            .tip(branch)
            .and_then(|tip| read_commit(cx, &tip))
            .map_or(Out::Null, |c| Out::Obj(Obj::Commit(Rc::new(c))))),
        // The fake keeps no branch protection rule on `acme/app` (its refusals are pre-receive
        // ones), so every branch is unprotected, which GitHub answers with `null`. `gh pr status`
        // asks it of a pull request's base (#9041).
        "branchProtectionRule" => Ok(Out::Null),
        _ => Err(Fail::NoResolver),
    }
}

/// `Ref.compare(headRef:)`, as `gh pr update-branch` asks it of a pull request's base: how far
/// each of the two branches is ahead of where they parted. `null` for a head that is no branch.
fn comparison(cx: &Cx<'_>, base: &str, head: &str) -> Out {
    let head = head.strip_prefix("acme:").unwrap_or(head);
    let (Some(base), Some(head)) = (cx.forge.tip(base), cx.forge.tip(head)) else {
        return Out::Null;
    };
    // `git` three times: the merge base and a count on each side.
    cx.charge(3 * GIT_COST);
    let Some(fork) = git::merge_base(&cx.forge.bare, &base, &head) else {
        return Out::Null;
    };
    let ahead = git::count(&cx.forge.bare, &format!("{fork}..{head}"));
    let behind = git::count(&cx.forge.bare, &format!("{fork}..{base}"));
    let status = match (ahead, behind) {
        (0, 0) => "IDENTICAL",
        (_, 0) => "AHEAD",
        (0, _) => "BEHIND",
        _ => "DIVERGED",
    };
    Out::Obj(Obj::Map(Rc::new(vec![
        ("aheadBy", Out::leaf(ahead)),
        ("behindBy", Out::leaf(behind)),
        ("status", Out::leaf(status)),
    ])))
}

/// `PullRequest.timelineItems(itemTypes:)` of the merge queue's two events, which are what the
/// forge proxy carries (ADR 0128, amended 2026-12-02). Any other item, or no `itemTypes`, is not
/// modelled: a list without it would be one GitHub would not send.
fn queue_events(cx: &Cx<'_>, n: u64, args: &Args) -> Result<Out, Fail> {
    const ADDED: &str = "ADDED_TO_MERGE_QUEUE_EVENT";
    const REMOVED: &str = "REMOVED_FROM_MERGE_QUEUE_EVENT";
    let asked: Vec<&str> = args
        .get("itemTypes")
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    if asked.is_empty() || !asked.iter().all(|t| [ADDED, REMOVED].contains(t)) {
        return Err(Fail::NotModelled(
            "PullRequest.timelineItems of other than the merge queue's events".to_owned(),
        ));
    }
    let model = cx.forge.model();
    let item = model.github.items.get(&n).ok_or(Fail::NoResolver)?;
    let events = item
        .timeline
        .iter()
        .filter_map(|e| {
            let (name, reason) = match &e.kind {
                EventKind::AddedToMergeQueue if asked.contains(&ADDED) => {
                    ("AddedToMergeQueueEvent", None)
                }
                EventKind::RemovedFromMergeQueue(reason) if asked.contains(&REMOVED) => {
                    ("RemovedFromMergeQueueEvent", Some(reason.clone()))
                }
                _ => return None,
            };
            let mut fields = vec![
                ("id", Out::leaf(format!("MQE_{}", e.id))),
                ("createdAt", Out::leaf(stamp(e.at))),
                ("actor", Out::Obj(Obj::User)),
            ];
            if let Some(reason) = reason {
                fields.push(("reason", Out::leaf(reason)));
            }
            Some(Out::Obj(Obj::Typed(name, Rc::new(fields))))
        })
        .collect();
    conn(events, args)
}

// ---- an issue and a pull request ----

/// What a reaction can be, in GitHub's order: every subject lists a group for each.
const REACTIONS: [&str; 8] = [
    "THUMBS_UP",
    "THUMBS_DOWN",
    "LAUGH",
    "HOORAY",
    "CONFUSED",
    "HEART",
    "ROCKET",
    "EYES",
];

/// A field an issue and a pull request share, or `None` for one they do not.
fn shared(cx: &Cx<'_>, n: u64, name: &str, args: &Args) -> Option<Result<Out, Fail>> {
    let model = cx.forge.model();
    let item = model.github.items.get(&n)?;
    let path = if item.pull.is_some() {
        "pull"
    } else {
        "issues"
    };
    let url = format!("{HTML}/{path}/{n}");
    let leaf = |v: Value| Some(Ok(Out::Leaf(v)));
    match name {
        "number" => leaf(json!(n)),
        "title" => leaf(json!(item.title)),
        "body" | "bodyText" => leaf(json!(item.body.clone().unwrap_or_default())),
        "url" | "permalink" => leaf(json!(url)),
        "resourcePath" => leaf(json!(format!("/acme/app/{path}/{n}"))),
        "state" => leaf(json!(state(item))),
        "closed" => leaf(json!(item.state == State::Closed)),
        "createdAt" | "publishedAt" => leaf(json!(stamp(item.created_at))),
        "updatedAt" => leaf(json!(stamp(item.updated_at))),
        "closedAt" => leaf(json!(item.closed_at.map(stamp))),
        "lastEditedAt" | "editor" | "activeLockReason" => Some(Ok(Out::Null)),
        "author" => Some(Ok(Out::Obj(Obj::User))),
        "authorAssociation" => leaf(json!("OWNER")),
        "viewerDidAuthor" => leaf(json!(true)),
        "locked" | "includesCreatedEdit" => leaf(json!(false)),
        "repository" => Some(Ok(Out::Obj(Obj::Repo))),
        "milestone" => Some(Ok(item
            .milestone
            .map_or(Out::Null, |m| Out::Obj(Obj::Milestone(m))))),
        "labels" => {
            let labels = item
                .labels
                .iter()
                .map(|l| Out::Obj(Obj::Label(l.clone())))
                .collect();
            Some(conn(labels, args))
        }
        "comments" => {
            let comments = item
                .comments
                .iter()
                .map(|c| {
                    Out::Obj(Obj::Comment {
                        number: n,
                        id: c.id,
                    })
                })
                .collect();
            Some(conn(comments, args))
        }
        "participants" => Some(conn(vec![Out::Obj(Obj::User)], args)),
        "reactionGroups" => Some(Ok(Out::List(
            REACTIONS
                .iter()
                .map(|r| Out::Obj(Obj::ReactionGroup(r)))
                .collect(),
        ))),
        // Nothing in the fake assigns, or puts an item on a project, so no filter of a
        // project's items (`includeArchived`) can list one.
        "assignees" | "assignedActors" | "projectItems" | "projectsV2" | "projectCards" => {
            if name == "projectItems" {
                let _ = args.bool("includeArchived");
            }
            Some(conn(Vec::new(), args))
        }
        _ => None,
    }
}

fn issue(cx: &Cx<'_>, n: u64, name: &str, args: &Args) -> Result<Out, Fail> {
    if let Some(answer) = shared(cx, n, name, args) {
        return answer;
    }
    let model = cx.forge.model();
    let Some(item) = model.github.items.get(&n) else {
        return Err(Fail::NoResolver);
    };
    let issues = |pick: &dyn Fn(&Item) -> bool| -> Vec<Out> {
        model
            .github
            .items
            .values()
            .filter(|i| pick(i))
            .map(item_obj)
            .collect()
    };
    match name {
        "id" => Ok(Out::leaf(format!("I_{n}"))),
        "databaseId" => Ok(Out::leaf(issue_id(n))),
        "stateReason" => Ok(Out::maybe(
            item.state_reason.as_ref().map(|r| r.to_ascii_uppercase()),
        )),
        // The model has no issue types.
        "issueType" => Ok(Out::Null),
        "parent" => Ok(item.parent.map_or(Out::Null, |p| Out::Obj(Obj::Issue(p)))),
        "subIssues" => {
            let subs = issues(&|i| i.parent == Some(n));
            conn(subs, args)
        }
        "subIssuesSummary" => {
            let subs: Vec<&Item> = model
                .github
                .items
                .values()
                .filter(|i| i.parent == Some(n))
                .collect();
            let done = subs.iter().filter(|i| i.state == State::Closed).count();
            let percent = if subs.is_empty() {
                0
            } else {
                done * 100 / subs.len()
            };
            Ok(map(vec![
                ("total", Out::leaf(subs.len())),
                ("completed", Out::leaf(done)),
                ("percentCompleted", Out::leaf(percent)),
            ]))
        }
        "blockedBy" => {
            let blockers = item.blocked_by.clone();
            conn(issues(&|i| blockers.contains(&i.number)), args)
        }
        "blocking" => conn(issues(&|i| i.blocked_by.contains(&n)), args),
        // The pull requests whose bodies close it: open ones, and closed and merged ones too
        // where `includeClosedPrs` asks. Nothing links one by hand, so `userLinkedOnly: true`
        // lists none.
        "closedByPullRequestsReferences" => {
            let closed_too = args.bool("includeClosedPrs").unwrap_or(false);
            let by_hand_only = args.bool("userLinkedOnly").unwrap_or(false);
            let pulls = issues(&|i| {
                !by_hand_only
                    && (closed_too || i.state == State::Open)
                    && model.github.closing_issues(i.number).contains(&n)
            });
            conn(pulls, args)
        }
        "issueDependenciesSummary" => {
            let open = |list: &[&Item]| list.iter().filter(|i| i.state == State::Open).count();
            let blockers: Vec<&Item> = item
                .blocked_by
                .iter()
                .filter_map(|b| model.github.items.get(b))
                .collect();
            let blocking: Vec<&Item> = model
                .github
                .items
                .values()
                .filter(|i| i.blocked_by.contains(&n))
                .collect();
            Ok(map(vec![
                ("blockedBy", Out::leaf(open(&blockers))),
                ("totalBlockedBy", Out::leaf(blockers.len())),
                ("blocking", Out::leaf(open(&blocking))),
                ("totalBlocking", Out::leaf(blocking.len())),
            ]))
        }
        _ => Err(Fail::NoResolver),
    }
}

/// Pull request `n` in full, as REST's `pulls/{n}` reads it, once per execution.
pub(crate) fn full(cx: &Cx<'_>, n: u64) -> Value {
    if let Some(json) = cx.pulls.borrow().get(&n) {
        return json.clone();
    }
    let json = cx.forge.pull_json(n);
    cx.pulls.borrow_mut().insert(n, json.clone());
    json
}

fn pull(cx: &Cx<'_>, n: u64, name: &str, args: &Args) -> Result<Out, Fail> {
    if let Some(answer) = shared(cx, n, name, args) {
        return answer;
    }
    let simple = {
        let model = cx.forge.model();
        let pull = model
            .github
            .items
            .get(&n)
            .and_then(|i| i.pull.as_ref())
            .ok_or(Fail::NoResolver)?;
        match name {
            "id" => Some(Out::leaf(format!("PR_{n}"))),
            "databaseId" => Some(Out::leaf(8_000 + n)),
            "baseRefName" => Some(Out::leaf(pull.base.clone())),
            "headRefName" => Some(Out::leaf(pull.head.clone())),
            "headRefOid" => Some(Out::leaf(pull.head_sha.clone())),
            "isDraft" => Some(Out::leaf(pull.draft)),
            "headRef" | "baseRef" => {
                let branch = if name == "headRef" {
                    &pull.head
                } else {
                    &pull.base
                };
                Some(Out::Obj(Obj::Ref(branch.clone())))
            }
            _ => None,
        }
    };
    if let Some(out) = simple {
        if let Out::Obj(Obj::Ref(branch)) = &out
            && cx.forge.tip(branch).is_none()
        {
            return Ok(Out::Null);
        }
        return Ok(out);
    }
    match name {
        "headRepository" | "baseRepository" | "repository" => Ok(Out::Obj(Obj::Repo)),
        "headRepositoryOwner" => Ok(Out::Obj(Obj::Org)),
        "isCrossRepository" | "maintainerCanModify" => Ok(Out::leaf(false)),
        "merged" => Ok(Out::leaf(full(cx, n)["merged"].clone())),
        "mergedAt" => Ok(Out::Leaf(full(cx, n)["merged_at"].clone())),
        "mergedBy" => Ok(if full(cx, n)["merged"] == true {
            Out::Obj(Obj::User)
        } else {
            Out::Null
        }),
        "mergeCommit" => Ok(match full(cx, n)["merged_at"] {
            Value::Null => Out::Null,
            _ => {
                let sha = full(cx, n)["merge_commit_sha"].clone();
                sha.as_str()
                    .and_then(|sha| read_commit(cx, sha))
                    .map_or(Out::Null, |c| Out::Obj(Obj::Commit(Rc::new(c))))
            }
        }),
        "isInMergeQueue" => Ok(Out::leaf(cx.forge.queue_entry_of(n).is_some())),
        "timelineItems" => queue_events(cx, n, args),
        "mergeQueueEntry" => Ok(cx
            .forge
            .queue_entry_of(n)
            .map_or(Out::Null, |v| Out::Obj(Obj::QueueEntry(Rc::new(v))))),
        "isMergeQueueEnabled" | "mergeQueue" => {
            let base = full(cx, n)["base"]["ref"]
                .as_str()
                .unwrap_or_default()
                .to_owned();
            let enabled = cx.forge.model().github.queue_required.contains(&base);
            Ok(match (name, enabled) {
                ("isMergeQueueEnabled", _) => Out::leaf(enabled),
                (_, true) => Out::Obj(Obj::MergeQueue(base)),
                _ => Out::Null,
            })
        }
        // Auto-merge is not modelled (`enablePullRequestAutoMerge` says why): none is ever set.
        "autoMergeRequest" => Ok(Out::Null),
        // The head's, as the scripted CI has it now (`null` before the plan's first tick).
        "statusCheckRollup" => Ok(rollup::rollup(
            cx,
            full(cx, n)["head"]["sha"].as_str().unwrap_or_default(),
        )),
        // Nothing in the fake reviews.
        "reviewDecision" => Ok(Out::Null),
        "reviews"
        | "reviewRequests"
        | "latestReviews"
        | "latestOpinionatedReviews"
        | "reviewThreads" => conn(Vec::new(), args),
        // The issues its body closes; nothing in the fake links one by hand, so
        // `userLinkedOnly: true` lists none.
        "closingIssuesReferences" => {
            let closes = if args.bool("userLinkedOnly").unwrap_or(false) {
                Vec::new()
            } else {
                cx.forge.model().github.closing_issues(n)
            };
            conn(
                closes
                    .into_iter()
                    .map(|i| Out::Obj(Obj::Issue(i)))
                    .collect(),
                args,
            )
        }
        "baseRefOid" => Ok(Out::leaf(full(cx, n)["base"]["sha"].clone())),
        "mergeable" => Ok(Out::leaf(match full(cx, n)["mergeable"] {
            Value::Bool(true) => "MERGEABLE",
            Value::Bool(false) => "CONFLICTING",
            _ => "UNKNOWN",
        })),
        "mergeStateStatus" => Ok(Out::leaf(
            full(cx, n)["mergeable_state"]
                .as_str()
                .unwrap_or("unknown")
                .to_ascii_uppercase(),
        )),
        "additions" | "deletions" => Ok(Out::Leaf(full(cx, n)[name].clone())),
        "changedFiles" => Ok(Out::Leaf(full(cx, n)["changed_files"].clone())),
        "totalCommentsCount" => Ok(Out::Leaf(full(cx, n)["comments"].clone())),
        "commits" => {
            let json = full(cx, n);
            let base = json["base"]["sha"].as_str().unwrap_or_default();
            let head = json["head"]["sha"].as_str().unwrap_or_default();
            let commits = commit_range(cx, base, head)
                .into_iter()
                .map(|c| Out::Obj(Obj::PullCommit(Rc::new(c))))
                .collect();
            conn(commits, args)
        }
        _ => Err(Fail::NoResolver),
    }
}

fn commit(cx: &Cx<'_>, json: &Rc<Value>, name: &str, args: &Args) -> Result<Out, Fail> {
    let message = json["commit"]["message"].as_str().unwrap_or_default();
    let (headline, body) = message.split_once('\n').unwrap_or((message, ""));
    let actor = |who: &str| {
        let person = &json["commit"][who];
        map(vec![
            ("name", Out::Leaf(person["name"].clone())),
            ("email", Out::Leaf(person["email"].clone())),
            ("date", Out::Leaf(person["date"].clone())),
            ("user", Out::Null),
        ])
    };
    match name {
        "oid" => Ok(Out::leaf(sha(json))),
        "abbreviatedOid" => Ok(Out::leaf(sha(json).chars().take(7).collect::<String>())),
        "id" => Ok(Out::Leaf(json["node_id"].clone())),
        "url" => Ok(Out::Leaf(json["html_url"].clone())),
        "message" => Ok(Out::leaf(message)),
        "messageHeadline" => Ok(Out::leaf(headline)),
        "messageBody" => Ok(Out::leaf(body.trim_start_matches('\n'))),
        "authoredDate" => Ok(Out::Leaf(json["commit"]["author"]["date"].clone())),
        "committedDate" => Ok(Out::Leaf(json["commit"]["committer"]["date"].clone())),
        "author" => Ok(actor("author")),
        "committer" => Ok(actor("committer")),
        "statusCheckRollup" | "status" | "checkSuites" => {
            rollup::commit_field(cx, sha(json), name, args).unwrap_or(Err(Fail::NoResolver))
        }
        "parents" => {
            let parents = json["parents"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|p| read_commit(cx, p["sha"].as_str()?))
                .map(|c| Out::Obj(Obj::Commit(Rc::new(c))))
                .collect();
            conn(parents, args)
        }
        _ => Err(Fail::NoResolver),
    }
}

/// A merge queue entry's fields, as `MergeQueueEntry` has them.
fn queue_entry(cx: &Cx<'_>, view: &EntryView, name: &str) -> Result<Out, Fail> {
    let commit =
        |sha: &str| read_commit(cx, sha).map_or(Out::Null, |c| Out::Obj(Obj::Commit(Rc::new(c))));
    match name {
        "id" => Ok(Out::leaf(format!("MQE_{}", view.id))),
        "position" => Ok(Out::leaf(view.position)),
        "state" => Ok(Out::leaf(view.state)),
        "enqueuedAt" => Ok(Out::leaf(stamp(view.at))),
        "enqueuer" => Ok(Out::Obj(Obj::User)),
        "estimatedTimeToMerge" => Ok(Out::Null),
        "headCommit" => Ok(commit(&view.head_sha)),
        "baseCommit" => Ok(view.group.as_ref().map_or(Out::Null, |g| commit(&g.parent))),
        "jump" | "solo" => Ok(Out::leaf(false)),
        "mergeQueue" => Ok(Out::Obj(Obj::MergeQueue(view.base.clone()))),
        "pullRequest" => Ok(Out::Obj(Obj::Pull(view.number))),
        _ => Err(Fail::NoResolver),
    }
}

fn comment(cx: &Cx<'_>, number: u64, id: u64, name: &str) -> Result<Out, Fail> {
    let model = cx.forge.model();
    let item = model.github.items.get(&number).ok_or(Fail::NoResolver)?;
    let comment = item
        .comments
        .iter()
        .find(|c| c.id == id)
        .ok_or(Fail::NoResolver)?;
    let path = if item.pull.is_some() {
        "pull"
    } else {
        "issues"
    };
    match name {
        "id" => Ok(Out::leaf(format!("IC_{id}"))),
        "databaseId" => Ok(Out::leaf(id)),
        "body" | "bodyText" => Ok(Out::leaf(comment.body.clone())),
        "url" => Ok(Out::leaf(format!(
            "{HTML}/{path}/{number}#issuecomment-{id}"
        ))),
        "createdAt" | "updatedAt" | "publishedAt" => Ok(Out::leaf(stamp(comment.at))),
        "author" => Ok(Out::Obj(Obj::User)),
        "authorAssociation" => Ok(Out::leaf("OWNER")),
        "viewerDidAuthor" => Ok(Out::leaf(true)),
        "includesCreatedEdit" | "isMinimized" => Ok(Out::leaf(false)),
        "minimizedReason" | "lastEditedAt" | "editor" => Ok(Out::Null),
        "reactionGroups" => Ok(Out::List(
            REACTIONS
                .iter()
                .map(|r| Out::Obj(Obj::ReactionGroup(r)))
                .collect(),
        )),
        "issue" => Ok(Out::Obj(Obj::Issue(number))),
        "pullRequest" => Ok(if item.pull.is_some() {
            Out::Obj(Obj::Pull(number))
        } else {
            Out::Null
        }),
        "repository" => Ok(Out::Obj(Obj::Repo)),
        _ => Err(Fail::NoResolver),
    }
}

fn label(cx: &Cx<'_>, name_of: &str, name: &str) -> Result<Out, Fail> {
    let model = cx.forge.model();
    let label = model
        .github
        .labels
        .iter()
        .find(|l| l.name == name_of)
        .ok_or(Fail::NoResolver)?;
    match name {
        "id" => Ok(Out::leaf(format!("LA_{}", label.id))),
        "name" => Ok(Out::leaf(label.name.clone())),
        "color" => Ok(Out::leaf(label.color.clone())),
        "description" => Ok(Out::maybe(label.description.clone())),
        "isDefault" => Ok(Out::leaf(label.default)),
        "url" => Ok(Out::leaf(format!(
            "{HTML}/labels/{}",
            crate::github::model::encode(&label.name)
        ))),
        "repository" => Ok(Out::Obj(Obj::Repo)),
        _ => Err(Fail::NoResolver),
    }
}

fn milestone(cx: &Cx<'_>, n: u64, name: &str) -> Result<Out, Fail> {
    let json = cx.forge.model().github.milestone_json(n);
    match name {
        "id" => Ok(Out::Leaf(json["node_id"].clone())),
        "number" => Ok(Out::leaf(n)),
        "title" => Ok(Out::Leaf(json["title"].clone())),
        "description" => Ok(Out::Leaf(json["description"].clone())),
        "dueOn" => Ok(Out::Leaf(json["due_on"].clone())),
        "state" => Ok(Out::leaf(
            json["state"]
                .as_str()
                .unwrap_or_default()
                .to_ascii_uppercase(),
        )),
        "closed" => Ok(Out::leaf(json["state"] == "closed")),
        "closedAt" => Ok(Out::Leaf(json["closed_at"].clone())),
        "createdAt" => Ok(Out::Leaf(json["created_at"].clone())),
        "updatedAt" => Ok(Out::Leaf(json["updated_at"].clone())),
        "url" => Ok(Out::Leaf(json["html_url"].clone())),
        "creator" => Ok(Out::Obj(Obj::User)),
        "progressPercentage" => {
            let open = json["open_issues"].as_f64().unwrap_or_default();
            let closed = json["closed_issues"].as_f64().unwrap_or_default();
            let total = open + closed;
            Ok(Out::leaf(if total == 0.0 {
                0.0
            } else {
                closed * 100.0 / total
            }))
        }
        "repository" => Ok(Out::Obj(Obj::Repo)),
        _ => Err(Fail::NoResolver),
    }
}

fn user(name: &str) -> Result<Out, Fail> {
    match name {
        "login" => Ok(Out::leaf(LOGIN)),
        "id" => Ok(Out::leaf("U_1")),
        "databaseId" => Ok(Out::leaf(1)),
        "name" | "bio" | "company" | "location" | "status" => Ok(Out::Null),
        "url" => Ok(Out::leaf("https://github.com/octocat")),
        "resourcePath" => Ok(Out::leaf("/octocat")),
        "avatarUrl" => Ok(Out::leaf("https://avatars.githubusercontent.com/u/1?v=4")),
        "isSiteAdmin" => Ok(Out::leaf(false)),
        _ => Err(Fail::NoResolver),
    }
}

fn org(name: &str) -> Result<Out, Fail> {
    match name {
        "login" => Ok(Out::leaf(OWNER)),
        "id" => Ok(Out::leaf("O_2")),
        "databaseId" => Ok(Out::leaf(2)),
        "name" | "description" => Ok(Out::Null),
        "url" => Ok(Out::leaf("https://github.com/acme")),
        "resourcePath" => Ok(Out::leaf("/acme")),
        "avatarUrl" => Ok(Out::leaf("https://avatars.githubusercontent.com/u/2?v=4")),
        _ => Err(Fail::NoResolver),
    }
}

// ---- introspection ----

fn schema_field(cx: &Cx<'_>, name: &str) -> Result<Out, Fail> {
    match name {
        "description" | "subscriptionType" => Ok(Out::Null),
        "queryType" => Ok(Out::Obj(Obj::Type(Ty::Name("Query")))),
        "mutationType" => Ok(Out::Obj(Obj::Type(Ty::Name("Mutation")))),
        "directives" => Ok(Out::List(
            cx.schema
                .directives()
                .iter()
                .map(|d| Out::Obj(Obj::Directive(d)))
                .collect(),
        )),
        "types" => Ok(Out::List(
            cx.schema
                .names()
                .filter(|n| *n != "__QueryRoot")
                .map(|n| Out::Obj(Obj::Type(Ty::Name(n))))
                .collect(),
        )),
        _ => Err(Fail::NoResolver),
    }
}

fn type_field(cx: &Cx<'_>, ty: Ty, name: &str, args: &Args) -> Result<Out, Fail> {
    let wrapped = |kind: &'static str, inner: &'static TypeRef| match name {
        "kind" => Ok(Out::leaf(kind)),
        "ofType" => Ok(Out::Obj(Obj::Type(Ty::Ref(inner)))),
        "name" | "description" | "fields" | "interfaces" | "possibleTypes" | "enumValues"
        | "inputFields" | "specifiedByURL" | "isOneOf" => Ok(Out::Null),
        _ => Err(Fail::NoResolver),
    };
    let type_name = match ty {
        Ty::Ref(TypeRef::NonNullType(inner)) => return wrapped("NON_NULL", inner),
        Ty::Ref(TypeRef::ListType(inner)) => return wrapped("LIST", inner),
        Ty::Ref(TypeRef::NamedType(n)) => *n,
        Ty::Name(n) => n,
    };
    let schema = cx.schema;
    let kind = schema.kind(type_name);
    let deprecated_too = || args.bool("includeDeprecated").unwrap_or(false);
    let types = |names: Vec<&'static str>| {
        Out::List(
            names
                .into_iter()
                .map(|n| Out::Obj(Obj::Type(Ty::Name(n))))
                .collect(),
        )
    };
    match name {
        "kind" => Ok(Out::maybe(kind.map(Kind::as_str))),
        "name" => Ok(Out::leaf(type_name)),
        "description" => Ok(Out::maybe(schema.description(type_name))),
        "fields" => {
            let all = deprecated_too();
            Ok(match kind {
                Some(Kind::Object | Kind::Interface) => Out::List(
                    schema
                        .fields(type_name)
                        .iter()
                        .filter(|f| all || deprecation(&f.directives).is_none())
                        .map(|f| Out::Obj(Obj::Field(f)))
                        .collect(),
                ),
                _ => Out::Null,
            })
        }
        "inputFields" => {
            let all = deprecated_too();
            Ok(match kind {
                Some(Kind::Input) => Out::List(
                    schema
                        .input_fields(type_name)
                        .iter()
                        .filter(|f| all || deprecation(&f.directives).is_none())
                        .map(|f| Out::Obj(Obj::Input(f)))
                        .collect(),
                ),
                _ => Out::Null,
            })
        }
        "enumValues" => {
            let all = deprecated_too();
            Ok(match kind {
                Some(Kind::Enum) => Out::List(
                    schema
                        .enum_values(type_name)
                        .iter()
                        .filter(|v| all || deprecation(&v.directives).is_none())
                        .map(|v| Out::Obj(Obj::Enum(v)))
                        .collect(),
                ),
                _ => Out::Null,
            })
        }
        "interfaces" => Ok(match kind {
            Some(Kind::Object | Kind::Interface) => types(schema.interfaces(type_name).to_vec()),
            _ => Out::Null,
        }),
        "possibleTypes" => Ok(match kind {
            Some(Kind::Union | Kind::Interface) => types(schema.possible(type_name)),
            _ => Out::Null,
        }),
        "ofType" | "specifiedByURL" => Ok(Out::Null),
        "isOneOf" => Ok(match kind {
            Some(Kind::Input) => Out::leaf(false),
            _ => Out::Null,
        }),
        _ => Err(Fail::NoResolver),
    }
}
