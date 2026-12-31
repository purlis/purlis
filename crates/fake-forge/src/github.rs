// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **GitHub's REST for `acme/app`'s pull requests and issues** (spec-verified-forge §3.2, §3.3):
//! `pulls` (create, read, list, patch, files, commits, `update-branch`), `issues` (create, read,
//! list, patch, comments, labels, the timeline, `sub_issues`, `dependencies/blocked_by`),
//! `labels` and `milestones`, over the model's one number sequence. A list is paged with
//! GitHub's `Link` header, naming its pages by `repositories/41/…` as GitHub does; every `GET`
//! carries an `ETag` and answers `304` to a matching `If-None-Match` ([`crate::FakeForge`]'s
//! `send`).
//!
//! **`mergeable` is null until computed.** The model notes a pull request's base and head tips
//! as a pair (at a push, or at a read after a test moved a ref). The first read of a pair answers
//! `null` and `mergeable_state: "unknown"` however long ago the move was, and a read once the
//! clock has moved past that first read answers what `git merge-tree` says, with the test merge
//! commit as `merge_commit_sha`: a client that never re-reads a null cannot pass.
//!
//! **A query key the fake does not model** (`assignee`, `sort=popularity`, a `since` it cannot
//! read) is the unknown-path rule's: a `404` naming it and an unknown row
//! ([`FakeForge::unknown`]), so a test never passes on a list GitHub would have filtered.
//!
//! **Error bodies.** `{"message":"Not Found",…}`, `Validation Failed` with `missing_field`,
//! `invalid`, `already_exists` and `custom` errors, `Problems parsing JSON`, and the pull request
//! messages (`No commits between …`, `A pull request already exists for …`) are GitHub's as its
//! documentation and clients show them. Those marked `unverified` below are this fake's best
//! reading and wait for a capture (A7c) to confirm them.
//!
//! **Repo reads and search** ([`reads`], #8984): `search/issues` (its query read by [`search`],
//! which GraphQL's `search` shares), `compare/{base}...{head}`, `contents/{path}`,
//! `git/trees/{sha}`, `commits`, `commits/{sha}` and a static `rate_limit`.
//!
//! **GraphQL** ([`graphql`], #8830): `POST /graphql` executed by selection against GitHub's public
//! schema, over this same model, so a GraphQL read and a REST read of one object agree.
//!
//! **CI** ([`ci`], #8831): workflow runs, jobs, check runs and suites, statuses, annotations, logs
//! and artifacts per head sha, scripted by the test and moved by the clock.
//!
//! **Merging and the merge queue** ([`queue`], #8833): `PUT pulls/{n}/merge` by merge, squash
//! or rebase, and a queue of entries per base with merge groups the scripted CI checks.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use crate::{FakeForge, Reply, git_ok, receive};

pub(crate) mod ci;
pub(crate) mod git;
mod graphql;
pub(crate) mod model;
pub(crate) mod queue;
mod reads;
pub(crate) mod rules;
pub(crate) mod search;

use model::{
    API, Comment, EventKind, HTML, Item, Merge, Mergeable, Milestone, Pull, REPO_ID, Repo, State,
    encode, stamp,
};

const DOCS: &str = "https://docs.github.com/rest";

/// A request's query, its pairs as sent and read decoded. It remembers which keys a route read
/// and which values it could not model, so a key the fake ignores is never answered as if
/// GitHub had ignored it too ([`Query::unmodelled`]).
pub(crate) struct Query {
    pairs: Vec<(String, String)>,
    read: RefCell<BTreeSet<String>>,
    refused: RefCell<Vec<String>>,
}

impl Query {
    fn parse(url: &str) -> Self {
        let query = url.split_once('?').map_or("", |(_, q)| q);
        Self {
            pairs: query
                .split('&')
                .filter(|p| !p.is_empty())
                .map(|p| {
                    let (k, v) = p.split_once('=').unwrap_or((p, ""));
                    (k.to_owned(), v.to_owned())
                })
                .collect(),
            read: RefCell::new(BTreeSet::new()),
            refused: RefCell::new(Vec::new()),
        }
    }

    fn get(&self, key: &str) -> Option<String> {
        self.read.borrow_mut().insert(key.to_owned());
        self.pairs
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| decode(v))
    }

    /// `key`'s value where it is one of `modelled`; a value outside them is noted as unmodelled
    /// and read as absent.
    fn one_of(&self, key: &str, modelled: &[&str]) -> Option<String> {
        let value = self.get(key)?;
        if modelled.contains(&value.as_str()) {
            return Some(value);
        }
        self.refuse(key);
        None
    }

    /// Notes `key`'s value as one the fake does not model.
    fn refuse(&self, key: &str) {
        if let Some((k, v)) = self.pairs.iter().find(|(k, _)| k == key) {
            self.refused.borrow_mut().push(format!("{k}={v}"));
        }
    }

    /// Notes `row` (`key=value`) as a part of the query the fake does not model.
    fn note(&self, row: String) {
        self.refused.borrow_mut().push(row);
    }

    /// The keys no route read and the values it could not model, as `key` and `key=value`
    /// joined with `&`; `None` when the fake modelled the whole query.
    fn unmodelled(&self) -> Option<String> {
        let read = self.read.borrow();
        let mut rows: Vec<String> = Vec::new();
        for (k, _) in &self.pairs {
            if !read.contains(k) && !rows.contains(k) {
                rows.push(k.clone());
            }
        }
        rows.extend(self.refused.borrow().iter().cloned());
        (!rows.is_empty()).then(|| rows.join("&"))
    }

    /// The query as sent with `page` left out, for a `Link` to add its own.
    fn without_page(&self) -> String {
        self.pairs
            .iter()
            .filter(|(k, _)| k != "page")
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join("&")
    }
}

/// A time as GitHub's `since` takes it and this fake writes it (`YYYY-MM-DDTHH:MM:SSZ`), which
/// orders as text; `None` for any other form, which the fake does not model.
pub(crate) fn iso_time(text: &str) -> Option<&str> {
    let b = text.as_bytes();
    let digits = |r: std::ops::Range<usize>| b[r].iter().all(u8::is_ascii_digit);
    let shaped = b.len() == 20
        && digits(0..4)
        && b[4] == b'-'
        && digits(5..7)
        && b[7] == b'-'
        && digits(8..10)
        && b[10] == b'T'
        && digits(11..13)
        && b[13] == b':'
        && digits(14..16)
        && b[16] == b':'
        && digits(17..19)
        && b[19] == b'Z';
    shaped.then_some(text)
}

pub(crate) fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'+' => out.push(b' '),
            b'%' if at + 2 < bytes.len() => match u8::from_str_radix(&text[at + 1..at + 3], 16) {
                Ok(b) => {
                    out.push(b);
                    at += 2;
                }
                Err(_) => out.push(b'%'),
            },
            b => out.push(b),
        }
        at += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A JSON answer with `status`.
fn answer(status: u16, body: &Value) -> Reply {
    Reply::new(
        status,
        "application/json; charset=utf-8",
        body.to_string().into_bytes(),
    )
}

/// GitHub's error body: `message`, its `errors` where it has some, the operation's documentation
/// and the status as a string.
fn error(status: u16, message: &str, doc: &str, errors: Option<Value>) -> Reply {
    let mut body = json!({"message": message});
    if let Some(errors) = errors {
        body["errors"] = errors;
    }
    body["documentation_url"] = json!(format!("{DOCS}/{doc}"));
    body["status"] = json!(status.to_string());
    answer(status, &body)
}

fn not_found(doc: &str) -> Reply {
    error(404, "Not Found", doc, None)
}

/// `422 Validation Failed` with one error.
fn invalid(doc: &str, error_row: Value) -> Reply {
    error(422, "Validation Failed", doc, Some(json!([error_row])))
}

fn missing(resource: &str, field: &str, doc: &str) -> Reply {
    invalid(
        doc,
        json!({"resource": resource, "code": "missing_field", "field": field}),
    )
}

/// The `422` a JSON-schema-validated endpoint answers for a missing parameter. Unverified.
fn not_supplied(field: &str, doc: &str) -> Reply {
    error(
        422,
        &format!("Invalid request.\n\n\"{field}\" wasn't supplied."),
        doc,
        None,
    )
}

fn created(body: &Value, location: &str) -> Reply {
    answer(201, body).with_header("Location", location)
}

const PULL_CREATE: &str = "pulls/pulls#create-a-pull-request";
const PULL_GET: &str = "pulls/pulls#get-a-pull-request";
const PULL_UPDATE: &str = "pulls/pulls#update-a-pull-request";
const PULL_FILES: &str = "pulls/pulls#list-pull-requests-files";
const PULL_COMMITS: &str = "pulls/pulls#list-commits-on-a-pull-request";
const PULL_UPDATE_BRANCH: &str = "pulls/pulls#update-a-pull-request-branch";
const ISSUE_CREATE: &str = "issues/issues#create-an-issue";
const ISSUE_GET: &str = "issues/issues#get-an-issue";
const ISSUE_UPDATE: &str = "issues/issues#update-an-issue";
const COMMENTS: &str = "issues/comments#list-issue-comments";
const COMMENT_CREATE: &str = "issues/comments#create-an-issue-comment";
const LABELS_ISSUE: &str = "issues/labels#list-labels-for-an-issue";
const LABELS_ADD: &str = "issues/labels#add-labels-to-an-issue";
const LABELS_SET: &str = "issues/labels#set-labels-for-an-issue";
const LABEL_REMOVE: &str = "issues/labels#remove-a-label-from-an-issue";
const LABELS_CLEAR: &str = "issues/labels#remove-all-labels-from-an-issue";
const LABEL_CREATE: &str = "issues/labels#create-a-label";
const MILESTONE_CREATE: &str = "issues/milestones#create-a-milestone";
const MILESTONE_GET: &str = "issues/milestones#get-a-milestone";
const TIMELINE: &str = "issues/timeline#list-timeline-events-for-an-issue";
const SUB_ISSUES: &str = "issues/sub-issues#list-sub-issues";
const SUB_ISSUE_ADD: &str = "issues/sub-issues#add-sub-issue";
const SUB_ISSUE_REMOVE: &str = "issues/sub-issues#remove-sub-issue";
const BLOCKED_BY: &str = "issues/issue-dependencies#list-dependencies-an-issue-is-blocked-by";
const PROTECTION: &str = "branches/branch-protection#get-branch-protection";
const BLOCKING: &str = "issues/issue-dependencies#list-dependencies-an-issue-is-blocking";
const BLOCKED_BY_ADD: &str = "issues/issue-dependencies#add-a-dependency-an-issue-is-blocked-by";
const BLOCKED_BY_REMOVE: &str =
    "issues/issue-dependencies#remove-dependency-an-issue-is-blocked-by";

/// One request, as the routes read it.
struct Req<'a> {
    method: &'a str,
    /// The path after `repos/acme/app/` (or `repositories/41/`), or after `api.github.com/` for
    /// a path outside the repo (`search/issues`, `rate_limit`).
    rest: &'a str,
    /// What a `Link` names a page by, before [`Self::rest`].
    links: String,
    query: Query,
    body: &'a [u8],
}

impl Req<'_> {
    /// The body as JSON (`{}` when there is none), or GitHub's `400`.
    fn json(&self) -> Result<Value, Reply> {
        if self.body.iter().all(u8::is_ascii_whitespace) {
            return Ok(json!({}));
        }
        serde_json::from_slice(self.body).map_err(|_| error(400, "Problems parsing JSON", "", None))
    }

    /// `items` paged as `per_page` and `page` ask (30 a page by default, at most 100), with
    /// GitHub's `Link` header where there is more than one page.
    fn page(&self, items: Vec<Value>) -> Reply {
        self.page_as(items, Paging::Counted)
    }

    /// `items` paged as [`Self::page`] pages them, with the `Link` header GitHub's commit list
    /// (`GET commits`) sends, which does not count: a full page has `next` and `last` (the
    /// list's true last page) even when nothing follows it, a short page has neither, and a
    /// page after the first has `first` and `prev`. Captured from github.com on 2026-12-09:
    /// two commits at `per_page=2` read `next` page 2 and `last` page 1, five at `per_page=2`
    /// read `next` 2 and `last` 3, and one at `per_page=2` reads no `Link`.
    fn commit_page(&self, items: Vec<Value>) -> Reply {
        self.page_as(items, Paging::Commits)
    }

    fn page_as(&self, items: Vec<Value>, paging: Paging) -> Reply {
        let (slice, link) = self.slice_as(items, paging);
        let reply = answer(200, &Value::Array(slice));
        match link {
            Some(link) => reply.with_header("Link", &link),
            None => reply,
        }
    }

    /// The page of `items` that `per_page` and `page` ask for, and the `Link` header's value
    /// where there is more than one page.
    fn slice(&self, items: Vec<Value>) -> (Vec<Value>, Option<String>) {
        self.slice_as(items, Paging::Counted)
    }

    /// [`Self::slice`], with the `Link` header written as `paging` says.
    fn slice_as(&self, items: Vec<Value>, paging: Paging) -> (Vec<Value>, Option<String>) {
        let per = self
            .query
            .get("per_page")
            .and_then(|p| p.parse::<usize>().ok())
            .unwrap_or(30)
            .clamp(1, 100);
        let page = self
            .query
            .get("page")
            .and_then(|p| p.parse::<usize>().ok())
            .unwrap_or(1)
            .max(1);
        let last = items.len().div_ceil(per).max(1);
        let slice: Vec<Value> = items.into_iter().skip((page - 1) * per).take(per).collect();
        let full = slice.len() == per;
        if paging == Paging::Commits && !full && page == 1 {
            return (slice, None);
        }
        if paging == Paging::Counted && last == 1 && page == 1 {
            return (slice, None);
        }
        let kept = self.query.without_page();
        let link = |n: usize, rel: &str| {
            let sep = if kept.is_empty() { "" } else { "&" };
            format!(
                "<{}{}?{kept}{sep}page={n}>; rel=\"{rel}\"",
                self.links, self.rest
            )
        };
        let mut links = Vec::new();
        if paging == Paging::Commits {
            if full {
                links.push(link(page + 1, "next"));
                links.push(link(last, "last"));
            }
            if page > 1 {
                links.push(link(1, "first"));
                links.push(link(page - 1, "prev"));
            }
            return (slice, Some(links.join(", ")));
        }
        if page > 1 {
            links.push(link(page - 1, "prev"));
        }
        if page < last {
            links.push(link(page + 1, "next"));
            links.push(link(last, "last"));
        }
        if page > 1 {
            links.push(link(1, "first"));
        }
        (slice, Some(links.join(", ")))
    }
}

/// How a list's `Link` header is written ([`Req::page`], [`Req::commit_page`]).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Paging {
    /// From the list's count: `next` and `last` only while a page follows.
    Counted,
    /// As GitHub's commit list writes it, by whether the page is full.
    Commits,
}

/// A list of label names from a body: `["a"]`, `{"labels": ["a"]}`, or either with
/// `{"name": "a"}` objects.
fn label_names(body: &Value) -> Option<Vec<String>> {
    let list = body.as_array().or_else(|| body["labels"].as_array())?;
    Some(
        list.iter()
            .filter_map(|l| l.as_str().or_else(|| l["name"].as_str()).map(str::to_owned))
            .collect(),
    )
}

/// Orders `items`, held oldest first, by `sort` (`created` where it is `None`, `updated` or
/// `comments`), in the `direction` the query asks, else newest first where `newest_first`.
fn order(items: &mut [&Item], sort: Option<&str>, query: &Query, newest_first: bool) {
    match sort {
        Some("updated") => items.sort_by_key(|i| (i.updated_at, i.number)),
        Some("comments") => items.sort_by_key(|i| (i.comments.len(), i.number)),
        _ => items.sort_by_key(|i| i.number),
    }
    let desc = query
        .one_of("direction", &["asc", "desc"])
        .map_or(newest_first, |d| d == "desc");
    if desc {
        items.reverse();
    }
}

impl FakeForge {
    /// GitHub's REST for `acme/app`'s pull requests, issues, labels and milestones; `None` for
    /// a path it leaves to the rest of the fake.
    pub(crate) fn github_rest(&self, method: &str, url: &str, body: &[u8]) -> Option<Reply> {
        let path = crate::path_of(url);
        let (rest, links, top) = if let Some(rest) = path
            .strip_prefix("api.github.com/repos/acme/app/")
            .or_else(|| path.strip_prefix(&*format!("api.github.com/repositories/{REPO_ID}/")))
        {
            (
                rest,
                format!("https://api.github.com/repositories/{REPO_ID}/"),
                false,
            )
        } else {
            let rest = path
                .strip_prefix("api.github.com/")
                .filter(|r| reads::OUTSIDE_THE_REPO.contains(r))?;
            (rest, "https://api.github.com/".to_owned(), true)
        };
        let req = Req {
            method,
            rest,
            links,
            query: Query::parse(url),
            body,
        };
        let segments: Vec<&str> = rest.split('/').collect();
        let number = |s: &str| s.parse::<u64>().ok();
        if !top {
            self.settle_queue();
        }
        // Only a `GET` here reads a query, so another method's is unmodelled before it changes
        // anything; a `GET`'s is known once its route has read what it models.
        if method != "GET"
            && let Some(keys) = req.query.unmodelled()
        {
            return Some(self.unknown_path(method, &format!("{path}?{keys}")));
        }
        let reply = match (!top)
            .then(|| self.ci_rest(&req))
            .flatten()
            .or_else(|| self.github_reads(&req, top))
        {
            Some(reply) => reply,
            None if top => return None,
            None => match (method, segments.as_slice()) {
                ("POST", ["pulls"]) => self.pull_create(&req),
                ("GET", ["pulls"]) => self.pull_list(&req),
                ("GET", ["pulls", n]) => self.pull_get(number(n)?),
                ("PATCH", ["pulls", n]) => self.pull_update(number(n)?, &req),
                ("GET", ["pulls", n, "files"]) => self.pull_files(number(n)?, &req),
                ("GET", ["pulls", n, "commits"]) => self.pull_commits(number(n)?, &req),
                ("PUT", ["pulls", n, "update-branch"]) => self.pull_update_branch(number(n)?, &req),
                ("PUT", ["pulls", n, "merge"]) => self.pull_merge(number(n)?, &req),
                ("POST", ["issues"]) => self.issue_create(&req),
                ("GET", ["issues"]) => self.issue_list(&req),
                ("GET", ["issues", n]) => self.issue_get(number(n)?),
                ("PATCH", ["issues", n]) => self.issue_update(number(n)?, &req),
                ("GET", ["issues", n, "comments"]) => self.comments(number(n)?, &req),
                ("POST", ["issues", n, "comments"]) => self.comment_create(number(n)?, &req),
                ("GET", ["issues", n, "labels"]) => self.issue_labels(number(n)?, &req),
                ("POST" | "PUT", ["issues", n, "labels"]) => {
                    self.issue_labels_add(number(n)?, &req)
                }
                ("DELETE", ["issues", n, "labels"]) => self.issue_labels_clear(number(n)?),
                ("DELETE", ["issues", n, "labels", name]) => {
                    self.issue_label_remove(number(n)?, &decode(name))
                }
                ("GET", ["issues", n, "timeline"]) => self.timeline(number(n)?, &req),
                ("GET", ["issues", n, "sub_issues"]) => self.sub_issues(number(n)?, &req),
                ("POST", ["issues", n, "sub_issues"]) => self.sub_issue_add(number(n)?, &req),
                ("DELETE", ["issues", n, "sub_issue"]) => self.sub_issue_remove(number(n)?, &req),
                ("GET", ["issues", n, "dependencies", "blocked_by"]) => {
                    self.blocked_by(number(n)?, &req)
                }
                ("GET", ["issues", n, "dependencies", "blocking"]) => {
                    self.blocking(number(n)?, &req)
                }
                ("POST", ["issues", n, "dependencies", "blocked_by"]) => {
                    self.blocked_by_add(number(n)?, &req)
                }
                ("DELETE", ["issues", n, "dependencies", "blocked_by", id]) => {
                    self.blocked_by_remove(number(n)?, number(id)?)
                }
                ("GET", ["branches"]) => self.branch_list(&req),
                ("GET", ["branches", .., "protection"]) => {
                    error(404, "Branch not protected", PROTECTION, None)
                }
                ("GET", ["branches", branch @ ..]) => self.branch_get(&decode(&branch.join("/"))),
                ("GET", ["rulesets"]) => self.rulesets_list(&req)?,
                ("GET", ["rulesets", id]) => self.ruleset_get(number(id)?, &req)?,
                ("GET", ["rules", "branches", branch @ ..]) => {
                    self.branch_rules(&decode(&branch.join("/")), &req)
                }
                ("GET", ["labels"]) => self.labels(&req),
                ("POST", ["labels"]) => self.label_create(&req),
                ("GET", ["milestones"]) => self.milestones(&req),
                ("POST", ["milestones"]) => self.milestone_create(&req),
                ("GET", ["milestones", n]) => self.milestone_get(number(n)?),
                _ => return None,
            },
        };
        // A key GitHub would act on and the fake ignored is the unknown-path rule's: a `404`
        // naming it and an unknown row, never an answer GitHub would not send.
        if let Some(keys) = req.query.unmodelled() {
            return Some(self.unknown_path(method, &format!("{path}?{keys}")));
        }
        Some(reply)
    }

    /// Whether a rule of [`FakeForge::refuse`] names `branch`: what the fake calls protected, by
    /// a ruleset that restricts updates and no classic protection.
    fn is_protected(&self, branch: &str) -> bool {
        self.model()
            .refusals
            .iter()
            .any(|(rule, _)| receive::names(rule, branch))
    }

    /// `GET branches`, all of them or those `protected` asks for.
    fn branch_list(&self, req: &Req<'_>) -> Reply {
        let protected = req.query.one_of("protected", &["true", "false"]);
        let listed = self
            .tips()
            .into_iter()
            .map(|(name, sha)| (self.is_protected(&name), name, sha))
            .filter(|(is, ..)| {
                protected
                    .as_deref()
                    .is_none_or(|want| is.to_string() == want)
            })
            .map(|(is, name, sha)| json!({"name": name, "commit": {"sha": sha}, "protected": is}))
            .collect();
        req.page(listed)
    }

    /// `GET rules/branches/{branch}`: the rules of the rulesets that match it.
    fn branch_rules(&self, branch: &str, req: &Req<'_>) -> Reply {
        let mut rules = if self.is_protected(branch) {
            vec![json!({"type": "update"})]
        } else {
            Vec::new()
        };
        rules.extend(self.required_checks_rule(branch));
        req.page(rules)
    }

    /// **The default merge commit text** of pull request `number`, as GitHub writes it for a
    /// repository's default setting (`MERGE_MESSAGE` and `PR_TITLE`): the title
    /// `Merge pull request #N from owner/branch` and the pull request's title as the body. `None`
    /// where `number` is no pull request.
    #[must_use]
    pub fn default_merge_commit_text(&self, number: u64) -> Option<(String, String)> {
        let model = self.model();
        let item = model.github.items.get(&number)?;
        let pull = item.pull.as_ref()?;
        Some(merge_text(number, &pull.head, &item.title))
    }

    /// Notes each pull request's base and head tips: a pair not seen before makes its
    /// `mergeable` unknown until a read has asked and the clock has moved. Called at a push, and
    /// before a pull request is read.
    pub(crate) fn note_pulls(&self) -> BTreeMap<String, String> {
        let tips = self.tips();
        let mut model = self.model();
        for item in model.github.items.values_mut() {
            let Some(pull) = &mut item.pull else {
                continue;
            };
            if let Some(tip) = tips.get(&pull.head) {
                pull.head_sha.clone_from(tip);
            }
            let pair = (
                tips.get(&pull.base).cloned().unwrap_or_default(),
                pull.head_sha.clone(),
            );
            if pull.mergeable.pair != pair {
                pull.mergeable = Mergeable {
                    pair,
                    asked: None,
                    answer: None,
                };
            }
        }
        tips
    }

    /// `mergeable` of pull request `number`: the first read of its tips asks, and a read once the
    /// clock has moved past that computes it, and keeps it.
    fn compute_mergeable(&self, number: u64) {
        let now = self.clock.now();
        let mut model = self.model();
        let Some(item) = model.github.items.get_mut(&number) else {
            return;
        };
        let title = item.title.clone();
        let Some(pull) = &mut item.pull else {
            return;
        };
        if pull.mergeable.answer.is_some() || pull.merged.is_some() {
            return;
        }
        match pull.mergeable.asked {
            // The first read since the tips moved starts the computation and answers null.
            None => {
                pull.mergeable.asked = Some(now);
                return;
            }
            Some(asked) if now <= asked => return,
            Some(_) => {}
        }
        let (base, head) = pull.mergeable.pair.clone();
        if base.is_empty() {
            return;
        }
        pull.mergeable.answer = Some(match git::merge_tree(&self.bare, &base, &head) {
            Some(tree) => {
                let (subject, body) = merge_text(number, &pull.head, &title);
                Merge::Clean(git::commit(
                    &self.bare,
                    &tree,
                    &[&base, &head],
                    &format!("{subject}\n\n{body}"),
                    now,
                ))
            }
            None => Merge::Conflict,
        });
    }

    fn is_pull(&self, number: u64) -> bool {
        self.model()
            .github
            .items
            .get(&number)
            .is_some_and(|i| i.pull.is_some())
    }

    /// A pull request in full, as `pulls/{n}` reads it.
    fn pull_json(&self, number: u64) -> Value {
        let tips = self.note_pulls();
        self.compute_mergeable(number);
        let blocked = self.unmet_check(number).is_some();
        let model = self.model();
        let Some(item) = model.github.items.get(&number) else {
            return Value::Null;
        };
        let Some(pull) = &item.pull else {
            return Value::Null;
        };
        let base_sha = pull.base_sha(&tips);
        let mut json = model.github.pull_simple_json(number, &base_sha);
        let files = git::files(&self.bare, &base_sha, &pull.head_sha);
        let commits = git::commits(&self.bare, &base_sha, &pull.head_sha).len();
        // A merged pull request has no mergeable to compute: GitHub answers null and `unknown`.
        // Unverified: waits for a capture (A7c).
        let (mergeable, state) = match (&pull.merged, &pull.mergeable.answer) {
            (Some(_), _) | (None, None) => (Value::Null, "unknown"),
            (None, Some(Merge::Conflict)) => (json!(false), "dirty"),
            (None, Some(Merge::Clean(_))) if pull.draft => (json!(true), "draft"),
            (None, Some(Merge::Clean(_))) if blocked => (json!(true), "blocked"),
            (None, Some(Merge::Clean(_))) => (json!(true), "clean"),
        };
        json["merged"] = json!(pull.merged.is_some());
        json["mergeable"] = mergeable.clone();
        json["rebaseable"] = mergeable;
        json["mergeable_state"] = json!(state);
        json["merged_by"] = if pull.merged.is_some() {
            model::user()
        } else {
            Value::Null
        };
        json["comments"] = json!(item.comments.len());
        json["review_comments"] = json!(0);
        json["maintainer_can_modify"] = json!(false);
        json["commits"] = json!(commits);
        json["additions"] = json!(files.iter().map(|f| f.additions).sum::<u64>());
        json["deletions"] = json!(files.iter().map(|f| f.deletions).sum::<u64>());
        json["changed_files"] = json!(files.len());
        json
    }

    fn pull_create(&self, req: &Req) -> Reply {
        let body = match req.json() {
            Ok(b) => b,
            Err(reply) => return reply,
        };
        for field in ["head", "base", "title"] {
            if !body[field].is_string() {
                return missing("PullRequest", field, PULL_CREATE);
            }
        }
        let head = body["head"].as_str().unwrap_or_default();
        let head = match head.split_once(':') {
            Some(("acme", branch)) => branch,
            Some(_) => "",
            None => head,
        };
        let base = body["base"].as_str().unwrap_or_default();
        let tips = self.note_pulls();
        let Some(head_sha) = tips.get(head).cloned() else {
            return invalid(
                PULL_CREATE,
                json!({"resource": "PullRequest", "field": "head", "code": "invalid"}),
            );
        };
        let Some(base_sha) = tips.get(base) else {
            return invalid(
                PULL_CREATE,
                json!({"resource": "PullRequest", "field": "base", "code": "invalid"}),
            );
        };
        let exists = self.model().github.items.values().any(|i| {
            i.state == State::Open
                && i.pull
                    .as_ref()
                    .is_some_and(|p| p.head == head && p.base == base)
        });
        if exists {
            return invalid(
                PULL_CREATE,
                json!({"resource": "PullRequest", "code": "custom", "message": format!("A pull request already exists for acme:{head}.")}),
            );
        }
        if git::is_ancestor(&self.bare, &head_sha, base_sha) {
            return invalid(
                PULL_CREATE,
                json!({"resource": "PullRequest", "code": "custom", "message": format!("No commits between {base} and {head}")}),
            );
        }
        let now = self.clock.now();
        let number = {
            let mut model = self.model();
            let number = model.github.next_number();
            let mut item = new_item(number, &body, now);
            item.pull = Some(Pull {
                base: base.to_owned(),
                head: head.to_owned(),
                head_sha: head_sha.clone(),
                draft: body["draft"].as_bool().unwrap_or(false),
                mergeable: Mergeable {
                    pair: (base_sha.clone(), head_sha),
                    asked: None,
                    answer: None,
                },
                merged: None,
            });
            model.github.items.insert(number, item);
            if let Some(text) = body["body"].as_str() {
                model.github.cross_reference(number, text, now);
            }
            number
        };
        created(&self.pull_json(number), &format!("{API}/pulls/{number}"))
    }

    fn pull_get(&self, number: u64) -> Reply {
        if !self.is_pull(number) {
            return not_found(PULL_GET);
        }
        answer(200, &self.pull_json(number))
    }

    fn pull_list(&self, req: &Req) -> Reply {
        let tips = self.note_pulls();
        let state = req.query.get("state").unwrap_or_else(|| "open".into());
        // GitHub reads `head` only as `owner:branch` and ignores a bare branch, listing every
        // pull request. Unverified: waits for a capture (A7c).
        let head = req.query.get("head").filter(|h| h.contains(':'));
        let base = req.query.get("base");
        let sort = req.query.one_of("sort", &["created", "updated"]);
        let model = self.model();
        let mut items: Vec<&Item> = model
            .github
            .items
            .values()
            .filter(|i| state == "all" || i.state.as_str() == state)
            .filter(|i| {
                i.pull.as_ref().is_some_and(|p| {
                    head.as_ref()
                        .is_none_or(|h| *h == format!("acme:{}", p.head))
                        && base.as_ref().is_none_or(|b| *b == p.base)
                })
            })
            .collect();
        // Newest first by default; oldest first by default for any other sort, as GitHub does.
        let newest_first = sort.as_deref().is_none_or(|s| s == "created");
        order(&mut items, sort.as_deref(), &req.query, newest_first);
        let list = items
            .iter()
            .filter_map(|i| {
                let base_sha = i.pull.as_ref()?.base_sha(&tips);
                Some(model.github.pull_simple_json(i.number, &base_sha))
            })
            .collect();
        drop(model);
        req.page(list)
    }

    fn pull_update(&self, number: u64, req: &Req) -> Reply {
        if !self.is_pull(number) {
            return not_found(PULL_UPDATE);
        }
        let mut body = match req.json() {
            Ok(b) => b,
            Err(reply) => return reply,
        };
        // `PATCH pulls` takes a title, body, state, base and `maintainer_can_modify`: GitHub
        // ignores labels, a milestone and a state reason there, so the fake does too.
        if let Some(fields) = body.as_object_mut() {
            for ignored in ["labels", "milestone", "state_reason"] {
                fields.remove(ignored);
            }
        }
        let base = body["base"].as_str().map(str::to_owned);
        if base.as_ref().is_some_and(|b| self.tip(b).is_none()) {
            return invalid(
                PULL_UPDATE,
                json!({"resource": "PullRequest", "field": "base", "code": "invalid"}),
            );
        }
        // `update_item` checks the rest whole before it changes anything, so the base moves
        // only once the whole patch has passed.
        if let Err(reply) = self.update_item(number, &body, PULL_UPDATE) {
            return reply;
        }
        if let Some(base) = base {
            let mut model = self.model();
            if let Some(pull) = model
                .github
                .items
                .get_mut(&number)
                .and_then(|i| i.pull.as_mut())
            {
                pull.base = base;
            }
        }
        answer(200, &self.pull_json(number))
    }

    /// The pull request's base and head tips, or `None` where `number` is none.
    fn pull_tips(&self, number: u64) -> Option<(String, String)> {
        let tips = self.note_pulls();
        let model = self.model();
        let pull = model.github.items.get(&number)?.pull.as_ref()?;
        Some((pull.base_sha(&tips), pull.head_sha.clone()))
    }

    /// `GET pulls/{n}` with a diff media type in `Accept` (`gh pr diff`): the pull request's
    /// unified diff, as `text/plain`, where GitHub answers `application/vnd.github.diff`.
    pub(crate) fn pull_diff(&self, number: u64) -> Option<Reply> {
        let (base, head) = self.pull_tips(number)?;
        Some(Reply::new(
            200,
            "application/vnd.github.diff; charset=utf-8",
            git::unified_diff(&self.bare, &base, &head),
        ))
    }

    fn pull_files(&self, number: u64, req: &Req) -> Reply {
        let Some((base, head)) = self.pull_tips(number) else {
            return not_found(PULL_FILES);
        };
        let files = git::files(&self.bare, &base, &head)
            .iter()
            .map(|f| file_json(f, &head))
            .collect();
        req.page(files)
    }

    fn pull_commits(&self, number: u64, req: &Req) -> Reply {
        let Some((base, head)) = self.pull_tips(number) else {
            return not_found(PULL_COMMITS);
        };
        req.page(git::commits(&self.bare, &base, &head))
    }

    /// `PUT pulls/{n}/update-branch`: the base merged into the head, as GitHub's button does.
    fn pull_update_branch(&self, number: u64, req: &Req) -> Reply {
        let Some((base_sha, head_sha)) = self.pull_tips(number) else {
            return not_found(PULL_UPDATE_BRANCH);
        };
        let body = match req.json() {
            Ok(b) => b,
            Err(reply) => return reply,
        };
        // Unverified: the three messages below and the `202`'s `url` (the form GitHub's
        // documentation shows) wait for a capture (A7c).
        if body["expected_head_sha"]
            .as_str()
            .is_some_and(|s| s != head_sha)
        {
            return error(
                422,
                "expected head sha didn't match current head ref.",
                PULL_UPDATE_BRANCH,
                None,
            );
        }
        if git::is_ancestor(&self.bare, &base_sha, &head_sha) {
            return error(
                422,
                "There are no new commits on the base branch.",
                PULL_UPDATE_BRANCH,
                None,
            );
        }
        let Some(tree) = git::merge_tree(&self.bare, &head_sha, &base_sha) else {
            return error(
                422,
                "merge conflict between base and head",
                PULL_UPDATE_BRANCH,
                None,
            );
        };
        let (base, head) = {
            let model = self.model();
            let pull = model.github.items[&number]
                .pull
                .as_ref()
                .expect("a pull request");
            (pull.base.clone(), pull.head.clone())
        };
        let merge = git::commit(
            &self.bare,
            &tree,
            &[&head_sha, &base_sha],
            &format!("Merge branch '{base}' into {head}"),
            self.clock.now(),
        );
        let before = self.tips();
        git_ok(
            &self.bare,
            &[
                "update-ref",
                &format!("refs/heads/{head}"),
                &merge,
                &head_sha,
            ],
        );
        let changed = receive::events(&before, &self.tips(), self.clock.now());
        self.model().events.extend(changed);
        self.note_pulls();
        answer(
            202,
            &json!({"message": "Updating pull request branch.", "url": format!("https://github.com/repos/acme/app/pulls/{number}")}),
        )
    }

    // ---- issues ----

    fn issue_create(&self, req: &Req) -> Reply {
        let body = match req.json() {
            Ok(b) => b,
            Err(reply) => return reply,
        };
        if !body["title"].is_string() {
            return missing("Issue", "title", ISSUE_CREATE);
        }
        if let Some(m) = body["milestone"].as_u64()
            && !self.model().github.milestones.contains_key(&m)
        {
            return invalid(
                ISSUE_CREATE,
                json!({"resource": "Issue", "field": "milestone", "code": "invalid", "value": m}),
            );
        }
        let now = self.clock.now();
        let mut model = self.model();
        let number = model.github.next_number();
        model
            .github
            .items
            .insert(number, new_item(number, &body, now));
        // As GitHub records them: a `labeled` event per label, then `milestoned`.
        if let Some(names) = label_names(&body) {
            model.github.set_labels(number, &names, now);
        }
        if let Some(m) = body["milestone"].as_u64() {
            let title = model.github.milestones[&m].title.clone();
            model
                .github
                .event(number, now, EventKind::Milestoned(title));
            if let Some(item) = model.github.items.get_mut(&number) {
                item.milestone = Some(m);
            }
        }
        if let Some(text) = body["body"].as_str() {
            model.github.cross_reference(number, text, now);
        }
        let json = model.github.issue_json(number);
        created(&json, &format!("{API}/issues/{number}"))
    }

    fn issue_get(&self, number: u64) -> Reply {
        let json = self.model().github.issue_json(number);
        if json.is_null() {
            return not_found(ISSUE_GET);
        }
        answer(200, &json)
    }

    fn issue_list(&self, req: &Req) -> Reply {
        let state = req.query.get("state").unwrap_or_else(|| "open".into());
        let labels: Vec<String> = req
            .query
            .get("labels")
            .map(|l| {
                l.split(',')
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        let milestone = req.query.get("milestone");
        let sort = req
            .query
            .one_of("sort", &["created", "updated", "comments"]);
        let since = req.query.get("since").and_then(|s| {
            let read = iso_time(&s).map(str::to_owned);
            if read.is_none() {
                req.query.refuse("since");
            }
            read
        });
        let model = self.model();
        let mut items: Vec<&Item> = model
            .github
            .items
            .values()
            .filter(|i| state == "all" || i.state.as_str() == state)
            .filter(|i| since.as_ref().is_none_or(|s| stamp(i.updated_at) >= *s))
            .filter(|i| {
                labels
                    .iter()
                    .all(|l| i.labels.iter().any(|have| have.eq_ignore_ascii_case(l)))
            })
            .filter(|i| match milestone.as_deref() {
                None => true,
                Some("*") => i.milestone.is_some(),
                Some("none") => i.milestone.is_none(),
                Some(n) => n.parse::<u64>().ok() == i.milestone,
            })
            .collect();
        order(&mut items, sort.as_deref(), &req.query, true);
        let list = items
            .iter()
            .map(|i| model.github.issue_json(i.number))
            .collect();
        drop(model);
        req.page(list)
    }

    fn issue_update(&self, number: u64, req: &Req) -> Reply {
        if !self.model().github.items.contains_key(&number) {
            return not_found(ISSUE_UPDATE);
        }
        let body = match req.json() {
            Ok(b) => b,
            Err(reply) => return reply,
        };
        if let Err(reply) = self.update_item(number, &body, ISSUE_UPDATE) {
            return reply;
        }
        answer(200, &self.model().github.issue_json(number))
    }

    /// The fields an issue and a pull request share: title, body, state and its reason, labels
    /// and the milestone, each with its timeline event. Checked whole before any is changed.
    fn update_item(&self, number: u64, body: &Value, doc: &str) -> Result<(), Reply> {
        let resource = if doc == PULL_UPDATE {
            "PullRequest"
        } else {
            "Issue"
        };
        let state = match body["state"].as_str() {
            None => None,
            Some("open") => Some(State::Open),
            Some("closed") => Some(State::Closed),
            Some(other) => {
                return Err(invalid(
                    doc,
                    json!({"resource": resource, "field": "state", "code": "invalid", "value": other}),
                ));
            }
        };
        // Unverified: the words wait for a capture (A7c).
        if state == Some(State::Open)
            && self
                .model()
                .github
                .items
                .get(&number)
                .and_then(|i| i.pull.as_ref())
                .is_some_and(|p| p.merged.is_some())
        {
            return Err(invalid(
                doc,
                json!({"resource": resource, "code": "custom", "message": "Cannot reopen a merged pull request"}),
            ));
        }
        // Unverified: the `422` for a reason GitHub has none of waits for a capture (A7c).
        let reason = match body.get("state_reason") {
            None | Some(Value::Null) => None,
            Some(Value::String(r))
                if ["completed", "not_planned", "duplicate", "reopened"].contains(&r.as_str()) =>
            {
                Some(r.clone())
            }
            Some(other) => {
                return Err(invalid(
                    doc,
                    json!({"resource": resource, "field": "state_reason", "code": "invalid", "value": other}),
                ));
            }
        };
        let milestone = match body.get("milestone") {
            None => None,
            Some(Value::Null) => Some(None),
            Some(m) => match m.as_u64() {
                Some(m) if self.model().github.milestones.contains_key(&m) => Some(Some(m)),
                _ => {
                    return Err(invalid(
                        doc,
                        json!({"resource": resource, "field": "milestone", "code": "invalid", "value": m}),
                    ));
                }
            },
        };
        let now = self.clock.now();
        let mut model = self.model();
        let repo = &mut model.github;
        if let Some(title) = body["title"].as_str() {
            let from = repo.items[&number].title.clone();
            if from != title {
                repo.event(
                    number,
                    now,
                    EventKind::Renamed {
                        from,
                        to: title.to_owned(),
                    },
                );
                if let Some(item) = repo.items.get_mut(&number) {
                    title.clone_into(&mut item.title);
                }
            }
        }
        if let Some(text) = body["body"].as_str() {
            if let Some(item) = repo.items.get_mut(&number) {
                item.body = Some(text.to_owned());
                item.updated_at = now;
            }
            repo.cross_reference(number, text, now);
        }
        let was = repo.items[&number].state;
        if let Some(state) = state
            && state != was
        {
            let item = repo.items.get_mut(&number).expect("the item");
            item.state = state;
            if state == State::Closed {
                item.closed_at = Some(now);
                item.state_reason = Some(
                    reason
                        .clone()
                        .filter(|r| r != "reopened")
                        .unwrap_or_else(|| "completed".into()),
                );
                let reason = item.state_reason.clone();
                repo.event(number, now, EventKind::Closed(reason));
            } else {
                item.closed_at = None;
                item.state_reason = Some("reopened".into());
                repo.event(number, now, EventKind::Reopened);
            }
        }
        // A closed issue's reason changes while it stays closed (completed ↔ not planned).
        let stays_closed = was == State::Closed && state.is_none_or(|s| s == State::Closed);
        if stays_closed
            && let Some(reason) = reason.filter(|r| r != "reopened")
            && let Some(item) = repo.items.get_mut(&number)
        {
            item.state_reason = Some(reason);
        }
        if let Some(milestone) = milestone {
            let was = repo.items[&number].milestone;
            if was != milestone {
                if let Some(old) = was.and_then(|m| repo.milestones.get(&m)) {
                    let title = old.title.clone();
                    repo.event(number, now, EventKind::Demilestoned(title));
                }
                if let Some(new) = milestone.and_then(|m| repo.milestones.get(&m)) {
                    let title = new.title.clone();
                    repo.event(number, now, EventKind::Milestoned(title));
                }
                if let Some(item) = repo.items.get_mut(&number) {
                    item.milestone = milestone;
                }
            }
        }
        if let Some(names) = label_names(&json!({"labels": body["labels"]})) {
            repo.set_labels(number, &names, now);
        }
        if let Some(item) = repo.items.get_mut(&number) {
            item.updated_at = now;
        }
        Ok(())
    }

    // ---- comments ----

    fn comments(&self, number: u64, req: &Req) -> Reply {
        let model = self.model();
        let Some(item) = model.github.items.get(&number) else {
            return not_found(COMMENTS);
        };
        let list = item
            .comments
            .iter()
            .map(|c| Repo::comment_json(number, c))
            .collect();
        drop(model);
        req.page(list)
    }

    fn comment_create(&self, number: u64, req: &Req) -> Reply {
        if !self.model().github.items.contains_key(&number) {
            return not_found(COMMENT_CREATE);
        }
        let body = match req.json() {
            Ok(b) => b,
            Err(reply) => return reply,
        };
        let Some(text) = body["body"].as_str() else {
            return missing("IssueComment", "body", COMMENT_CREATE);
        };
        let now = self.clock.now();
        let mut model = self.model();
        let repo = &mut model.github;
        let id = repo.id();
        let comment = Comment {
            id,
            body: text.to_owned(),
            at: now,
        };
        let json = Repo::comment_json(number, &comment);
        if let Some(item) = repo.items.get_mut(&number) {
            item.comments.push(comment);
        }
        repo.event(number, now, EventKind::Commented(id));
        repo.cross_reference(number, text, now);
        created(&json, &format!("{API}/issues/comments/{id}"))
    }

    // ---- labels ----

    fn issue_labels_json(&self, number: u64) -> Option<Value> {
        let model = self.model();
        let item = model.github.items.get(&number)?;
        Some(Value::Array(
            item.labels
                .iter()
                .map(|l| model.github.label_json(l))
                .collect(),
        ))
    }

    fn issue_labels(&self, number: u64, req: &Req) -> Reply {
        match self.issue_labels_json(number) {
            Some(Value::Array(list)) => req.page(list),
            _ => not_found(LABELS_ISSUE),
        }
    }

    /// `POST` adds labels, `PUT` sets them: either answers the issue's labels.
    fn issue_labels_add(&self, number: u64, req: &Req) -> Reply {
        let doc = if req.method == "PUT" {
            LABELS_SET
        } else {
            LABELS_ADD
        };
        if !self.model().github.items.contains_key(&number) {
            return not_found(doc);
        }
        let body = match req.json() {
            Ok(b) => b,
            Err(reply) => return reply,
        };
        let Some(names) = label_names(&body) else {
            return missing("Label", "labels", doc);
        };
        let now = self.clock.now();
        {
            let mut model = self.model();
            let mut all = if req.method == "PUT" {
                Vec::new()
            } else {
                model.github.items[&number].labels.clone()
            };
            all.extend(names);
            model.github.set_labels(number, &all, now);
        }
        answer(200, &self.issue_labels_json(number).unwrap_or_default())
    }

    fn issue_label_remove(&self, number: u64, name: &str) -> Reply {
        let now = self.clock.now();
        {
            let mut model = self.model();
            let Some(item) = model.github.items.get(&number) else {
                return not_found(LABEL_REMOVE);
            };
            if !item.labels.iter().any(|l| l.eq_ignore_ascii_case(name)) {
                return error(404, "Label does not exist", LABEL_REMOVE, None);
            }
            let kept: Vec<String> = item
                .labels
                .iter()
                .filter(|l| !l.eq_ignore_ascii_case(name))
                .cloned()
                .collect();
            model.github.set_labels(number, &kept, now);
        }
        answer(200, &self.issue_labels_json(number).unwrap_or_default())
    }

    fn issue_labels_clear(&self, number: u64) -> Reply {
        let now = self.clock.now();
        let mut model = self.model();
        if !model.github.items.contains_key(&number) {
            return not_found(LABELS_CLEAR);
        }
        model.github.set_labels(number, &[], now);
        Reply::new(204, "application/json; charset=utf-8", Vec::new())
    }

    fn labels(&self, req: &Req) -> Reply {
        let model = self.model();
        let list = model
            .github
            .labels
            .iter()
            .map(|l| model.github.label_json(&l.name))
            .collect();
        drop(model);
        req.page(list)
    }

    fn label_create(&self, req: &Req) -> Reply {
        let body = match req.json() {
            Ok(b) => b,
            Err(reply) => return reply,
        };
        let Some(name) = body["name"].as_str() else {
            return missing("Label", "name", LABEL_CREATE);
        };
        let mut model = self.model();
        let repo = &mut model.github;
        if repo
            .labels
            .iter()
            .any(|l| l.name.eq_ignore_ascii_case(name))
        {
            return invalid(
                LABEL_CREATE,
                json!({"resource": "Label", "code": "already_exists", "field": "name"}),
            );
        }
        repo.label(name);
        if let Some(label) = repo.labels.iter_mut().find(|l| l.name == name) {
            if let Some(color) = body["color"].as_str() {
                color.trim_start_matches('#').clone_into(&mut label.color);
            }
            label.description = body["description"].as_str().map(str::to_owned);
        }
        let json = repo.label_json(name);
        created(&json, &format!("{API}/labels/{}", encode(name)))
    }

    // ---- milestones ----

    fn milestones(&self, req: &Req) -> Reply {
        let state = req.query.get("state").unwrap_or_else(|| "open".into());
        let model = self.model();
        let mut list: Vec<Value> = model
            .github
            .milestones
            .values()
            .filter(|m| state == "all" || m.state.as_str() == state)
            .map(|m| model.github.milestone_json(m.number))
            .collect();
        if req.query.get("direction").as_deref() == Some("desc") {
            list.reverse();
        }
        drop(model);
        req.page(list)
    }

    fn milestone_create(&self, req: &Req) -> Reply {
        let body = match req.json() {
            Ok(b) => b,
            Err(reply) => return reply,
        };
        let Some(title) = body["title"].as_str() else {
            return missing("Milestone", "title", MILESTONE_CREATE);
        };
        let now = self.clock.now();
        let mut model = self.model();
        let repo = &mut model.github;
        if repo.milestones.values().any(|m| m.title == title) {
            return invalid(
                MILESTONE_CREATE,
                json!({"resource": "Milestone", "code": "already_exists", "field": "title"}),
            );
        }
        let number = repo.milestones.keys().next_back().map_or(1, |n| n + 1);
        repo.milestones.insert(
            number,
            Milestone {
                number,
                title: title.to_owned(),
                description: body["description"].as_str().map(str::to_owned),
                state: if body["state"].as_str() == Some("closed") {
                    State::Closed
                } else {
                    State::Open
                },
                due_on: body["due_on"].as_str().map(str::to_owned),
                created_at: now,
            },
        );
        let json = repo.milestone_json(number);
        created(&json, &format!("{API}/milestones/{number}"))
    }

    fn milestone_get(&self, number: u64) -> Reply {
        let json = self.model().github.milestone_json(number);
        if json.is_null() {
            return not_found(MILESTONE_GET);
        }
        answer(200, &json)
    }

    // ---- the timeline ----

    fn timeline(&self, number: u64, req: &Req) -> Reply {
        let model = self.model();
        let Some(item) = model.github.items.get(&number) else {
            return not_found(TIMELINE);
        };
        let list = item
            .timeline
            .iter()
            .map(|e| model.github.event_json(number, e))
            .collect();
        drop(model);
        req.page(list)
    }

    // ---- sub-issues ----

    fn sub_issues(&self, number: u64, req: &Req) -> Reply {
        let model = self.model();
        if !model.github.items.contains_key(&number) {
            return not_found(SUB_ISSUES);
        }
        let list = model
            .github
            .items
            .values()
            .filter(|i| i.parent == Some(number))
            .map(|i| model.github.issue_json(i.number))
            .collect();
        drop(model);
        req.page(list)
    }

    /// `POST issues/{n}/sub_issues {"sub_issue_id"}`: answers the parent. The `422` bodies for an
    /// unknown id and a second parent are unverified.
    fn sub_issue_add(&self, number: u64, req: &Req) -> Reply {
        if !self.model().github.items.contains_key(&number) {
            return not_found(SUB_ISSUE_ADD);
        }
        let body = match req.json() {
            Ok(b) => b,
            Err(reply) => return reply,
        };
        let Some(id) = body["sub_issue_id"].as_u64() else {
            return not_supplied("sub_issue_id", SUB_ISSUE_ADD);
        };
        let mut model = self.model();
        let repo = &mut model.github;
        let Some(child) = repo.by_id(id).filter(|c| *c != number) else {
            return invalid(
                SUB_ISSUE_ADD,
                json!({"resource": "Issue", "field": "sub_issue_id", "code": "invalid"}),
            );
        };
        let replace = body["replace_parent"].as_bool().unwrap_or(false);
        if repo.items[&child].parent.is_some_and(|p| p != number) && !replace {
            return invalid(
                SUB_ISSUE_ADD,
                json!({"resource": "Issue", "field": "sub_issue_id", "code": "custom", "message": "Sub issue may only have one parent"}),
            );
        }
        if let Some(item) = repo.items.get_mut(&child) {
            item.parent = Some(number);
        }
        let json = repo.issue_json(number);
        created(&json, &format!("{API}/issues/{number}/sub_issues"))
    }

    fn sub_issue_remove(&self, number: u64, req: &Req) -> Reply {
        let body = match req.json() {
            Ok(b) => b,
            Err(reply) => return reply,
        };
        let Some(id) = body["sub_issue_id"].as_u64() else {
            return not_supplied("sub_issue_id", SUB_ISSUE_REMOVE);
        };
        let mut model = self.model();
        let repo = &mut model.github;
        let Some(child) = repo
            .by_id(id)
            .filter(|c| repo.items[c].parent == Some(number))
        else {
            return not_found(SUB_ISSUE_REMOVE);
        };
        if let Some(item) = repo.items.get_mut(&child) {
            item.parent = None;
        }
        answer(200, &repo.issue_json(number))
    }

    // ---- dependencies ----

    fn blocked_by(&self, number: u64, req: &Req) -> Reply {
        let model = self.model();
        let Some(item) = model.github.items.get(&number) else {
            return not_found(BLOCKED_BY);
        };
        let list = item
            .blocked_by
            .iter()
            .map(|n| model.github.issue_json(*n))
            .collect();
        drop(model);
        req.page(list)
    }

    fn blocking(&self, number: u64, req: &Req) -> Reply {
        let model = self.model();
        if !model.github.items.contains_key(&number) {
            return not_found(BLOCKING);
        }
        let list = model
            .github
            .items
            .values()
            .filter(|i| i.blocked_by.contains(&number))
            .map(|i| model.github.issue_json(i.number))
            .collect();
        drop(model);
        req.page(list)
    }

    /// `POST issues/{n}/dependencies/blocked_by {"issue_id"}`: answers the blocking issue. The
    /// `422` body for an unknown id is unverified.
    fn blocked_by_add(&self, number: u64, req: &Req) -> Reply {
        if !self.model().github.items.contains_key(&number) {
            return not_found(BLOCKED_BY_ADD);
        }
        let body = match req.json() {
            Ok(b) => b,
            Err(reply) => return reply,
        };
        let Some(id) = body["issue_id"].as_u64() else {
            return not_supplied("issue_id", BLOCKED_BY_ADD);
        };
        let mut model = self.model();
        let repo = &mut model.github;
        let Some(blocker) = repo.by_id(id).filter(|b| *b != number) else {
            return invalid(
                BLOCKED_BY_ADD,
                json!({"resource": "Issue", "field": "issue_id", "code": "invalid"}),
            );
        };
        if let Some(item) = repo.items.get_mut(&number)
            && !item.blocked_by.contains(&blocker)
        {
            item.blocked_by.push(blocker);
        }
        let json = repo.issue_json(blocker);
        created(
            &json,
            &format!("{API}/issues/{number}/dependencies/blocked_by"),
        )
    }

    fn blocked_by_remove(&self, number: u64, id: u64) -> Reply {
        let mut model = self.model();
        let repo = &mut model.github;
        let blocker = repo.by_id(id);
        let Some(item) = repo.items.get_mut(&number) else {
            return not_found(BLOCKED_BY_REMOVE);
        };
        let Some(blocker) = blocker.filter(|b| item.blocked_by.contains(b)) else {
            return not_found(BLOCKED_BY_REMOVE);
        };
        item.blocked_by.retain(|b| *b != blocker);
        answer(200, &repo.issue_json(blocker))
    }
}

/// A changed file as `pulls/{n}/files`, `compare` and `commits/{sha}` list it, at commit `head`.
fn file_json(f: &model::File, head: &str) -> Value {
    json!({
        "sha": f.blob,
        "filename": f.name,
        "status": f.status,
        "additions": f.additions,
        "deletions": f.deletions,
        "changes": f.additions + f.deletions,
        "blob_url": format!("{HTML}/blob/{head}/{}", f.name),
        "raw_url": format!("{HTML}/raw/{head}/{}", f.name),
        "contents_url": format!("{API}/contents/{}?ref={head}", f.name),
    })
}

/// GitHub's default merge commit title and body for a pull request from `head`.
fn merge_text(number: u64, head: &str, title: &str) -> (String, String) {
    (
        format!("Merge pull request #{number} from acme/{head}"),
        title.to_owned(),
    )
}

/// An open issue numbered `number` from a create body's title and body.
fn new_item(number: u64, body: &Value, now: std::time::Duration) -> Item {
    Item {
        number,
        title: body["title"].as_str().unwrap_or_default().to_owned(),
        body: body["body"].as_str().map(str::to_owned),
        state: State::Open,
        state_reason: None,
        labels: Vec::new(),
        milestone: None,
        created_at: now,
        updated_at: now,
        closed_at: None,
        comments: Vec::new(),
        timeline: Vec::new(),
        parent: None,
        blocked_by: Vec::new(),
        pull: None,
    }
}

#[cfg(test)]
mod tests;
