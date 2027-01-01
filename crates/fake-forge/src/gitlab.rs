// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **GitLab mode: GitLab's REST for `group/proj` on gitlab.com** (spec-verified-forge §3.3, the
//! machine-2 rows). Of GraphQL it answers one read, a merge request's head ([`graphql`]); any other
//! call to `gitlab.com/api/graphql` is an unknown row.
//!
//! - The project by its URL-encoded path (`projects/group%2Fproj`) and by its id (`projects/42`);
//!   any other project is GitLab's `404 Project Not Found`. `user` is tanuki.
//! - Whether the project has a merge train ([`FakeForge::gitlab_merge_trains`]), left out of its
//!   answer until a test says, as gitlab.com's Free tier leaves it out; and `metadata`, whose
//!   `enterprise` is `true` until a test says otherwise ([`FakeForge::gitlab_enterprise`]). **Only
//!   the answers are modelled**: a merge on a project with a train merges at once here.
//! - Merge requests: create, read, list, update, `merge`, `pipelines`, `approvals` (with
//!   `approve`, `unapprove` and `approval_state`) and `notes`, each numbered by an `iid` of the
//!   project's own, apart from the pipelines' `iid`s.
//! - Issues: create, read, list (by `state`, `labels`, `milestone`, `search` and `updated_after`,
//!   newest first or as `order_by` and `sort` ask), update (title, description, labels, `add_labels`,
//!   `remove_labels`, `milestone_id`, `assignee_ids` and `state_event` `close` or `reopen`) and
//!   `notes`, numbered by an `iid` of their own. An issue's write that names a label the project
//!   lacks makes it, as GitLab does. **Close on merge:** a merge into `main` (the default branch)
//!   closes each issue its merge request's description names after a closing word (`Closes #4`).
//!   GitLab adds a system note when it closes one; the fake does not. An issue's and a note's
//!   answers hold every key, of the same kind, that the contract suite's GitLab recordings
//!   (`create`, `read`, `update`, `search`, `add_comment`) hold.
//! - Labels (list, with `with_counts`, and create), and milestones (list, read, create, update
//!   with `state_event` `close` or `activate`, and their `issues`), and `issues_statistics`,
//!   whose counts with `milestone=<title>` are a milestone's progress.
//! - Pipelines (list, read, `latest`, `retry`) and their `jobs` and `bridges`; `jobs/{id}`, its
//!   `trace`, `play` for a manual job and `retry`. A test scripts a pipeline with
//!   [`FakeForge::gitlab_pipeline`] and finishes a job with [`FakeForge::gitlab_finish_job`].
//! - `repository/files` (and `/raw`), `repository/compare`, `repository/commits/{sha}`, and the
//!   branches and tags, read from the same bare repo `acme/app` is served from.
//! - Protected branches with `push_access_levels` and `merge_access_levels`; a merge into a
//!   branch whose merge level is above the user's role ([`FakeForge::gitlab_access_level`]) is
//!   GitLab's `401`. **A git push does not read them yet**: `push_access_levels` and
//!   `allow_force_push` are stored and rendered, but `receive.rs` lets a push or a force push to
//!   a protected branch through whatever the user's role. A2e (#8833) enforces them, beside
//!   GitHub's branch rules.
//!
//! **Pagination** is GitLab's: `page` and `per_page` (20 by default, at most 100), answered with
//! `x-page`, `x-per-page`, `x-next-page`, `x-prev-page`, `x-total`, `x-total-pages` and a `Link`.
//!
//! **A parameter the fake does not model**, in the query or the body (GitLab reads both alike), is
//! the unknown-path rule's, as A2a's `Query` keeps it for GitHub: a `404` naming it and an unknown
//! row, and a write that carries one changes nothing.
//!
//! **Error bodies.** GitLab's are `{"message": …}` (`404 Not found`, `404 Project Not Found`,
//! `404 Branch Not Found`, `404 File Not Found`, `404 Tag Not Found`, `404 Commit Not Found`,
//! `401 Unauthorized`, `405 Method Not Allowed`, `400 Bad request - Unplayable Job`,
//! `403 Forbidden - Job is not retryable`, `Branch cannot be merged`, `SHA does not match HEAD of
//! source branch: …`, a list of messages for a refused merge request, `Protected branch '…'
//! already exists`, `409 Label already exists`, a `400 Failed to create milestone …` for a title
//! already taken), and `{"error": "… is missing"}` for a missing parameter. **Every one is
//! unverified**: none has a capture yet (no live GitLab fixture until A5b), so each is this
//! fake's reading of GitLab's source and documentation, waiting for A7c to confirm it.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::sync::OnceLock;
use std::time::Duration;

use base64::Engine as _;
use regex::Regex;
use serde_json::{Value, json};

use crate::{Change, FakeForge, RefEvent, Reply, git_ok};

mod git;
mod graphql;
pub(crate) mod model;

use model::{
    GROUP, GROUP_ID, Job, MrState, Note, PATH, PROJECT_ID, Pipeline, Protected, WEB, stamp, user,
};

const API: &str = "gitlab.com/api/v4/";

/// A pipeline a test scripted: its id and its jobs' ids, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptedPipeline {
    pub id: u64,
    pub jobs: Vec<u64>,
}

/// A request's parameters, from its query and its body alike (a JSON object or a form), as
/// GitLab reads them. Like A2a's `Query`, it remembers which keys a route read and which values
/// it could not model ([`Params::unmodelled`]).
struct Params {
    pairs: Vec<(String, Value)>,
    read: RefCell<BTreeSet<String>>,
    refused: RefCell<Vec<String>>,
    reported: Cell<bool>,
}

impl Params {
    fn parse(url: &str, body: &[u8]) -> Result<Self, Reply> {
        let decode = crate::github::decode;
        let form = |text: &str| -> Vec<(String, Value)> {
            text.split('&')
                .filter(|p| !p.is_empty())
                .map(|p| {
                    let (k, v) = p.split_once('=').unwrap_or((p, ""));
                    (decode(k), Value::String(decode(v)))
                })
                .collect()
        };
        let mut pairs = form(url.split_once('?').map_or("", |(_, q)| q));
        if !body.iter().all(u8::is_ascii_whitespace) {
            match serde_json::from_slice::<Value>(body) {
                Ok(Value::Object(map)) => pairs.extend(map),
                Ok(_) => return Err(message(400, "400 Bad request")),
                Err(_) => pairs.extend(form(&String::from_utf8_lossy(body))),
            }
        }
        Ok(Self {
            pairs,
            read: RefCell::new(BTreeSet::new()),
            refused: RefCell::new(Vec::new()),
            reported: Cell::new(false),
        })
    }

    fn value(&self, key: &str) -> Option<&Value> {
        self.read.borrow_mut().insert(key.to_owned());
        self.pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    /// `key` as text: a string as it is, a number or a boolean as JSON writes it.
    fn str(&self, key: &str) -> Option<String> {
        match self.value(key)? {
            Value::String(s) => Some(s.clone()),
            Value::Null => None,
            other => Some(other.to_string()),
        }
    }

    fn bool(&self, key: &str) -> Option<bool> {
        self.str(key).map(|v| v == "true" || v == "1")
    }

    fn u64(&self, key: &str) -> Option<u64> {
        self.str(key).and_then(|v| v.parse().ok())
    }

    /// `key`'s value where it is one of `modelled`; another is noted as unmodelled and read as
    /// absent.
    fn one_of(&self, key: &str, modelled: &[&str]) -> Option<String> {
        let value = self.str(key)?;
        if modelled.contains(&value.as_str()) {
            return Some(value);
        }
        self.refused.borrow_mut().push(format!("{key}={value}"));
        None
    }

    /// A list: `key` as an array or a comma-separated string, or each `key[]` sent.
    fn list(&self, key: &str) -> Option<Vec<String>> {
        let array_key = format!("{key}[]");
        self.read.borrow_mut().insert(array_key.clone());
        let items: Vec<String> = self
            .pairs
            .iter()
            .filter(|(k, _)| *k == array_key)
            .filter_map(|(_, v)| text_of(v))
            .collect();
        if !items.is_empty() {
            return Some(items);
        }
        match self.value(key)? {
            Value::Array(a) => Some(a.iter().filter_map(text_of).collect()),
            Value::String(s) => Some(
                s.split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .collect(),
            ),
            _ => None,
        }
    }

    /// The keys no route read and the values it could not model, joined with `&`; `None` when the
    /// fake modelled them all.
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
    fn without_page(url: &str) -> String {
        url.split_once('?')
            .map_or("", |(_, q)| q)
            .split('&')
            .filter(|p| !p.is_empty() && !p.starts_with("page="))
            .collect::<Vec<_>>()
            .join("&")
    }
}

/// One request, as the routes read it.
struct Req<'a> {
    /// The request's host and path, its query left out, as an unknown row names it.
    path: &'a str,
    url: &'a str,
    method: &'a str,
    /// What the path is below: `projects/{id}` or `groups/{id}`, by id, for a page's `Link`.
    owner: String,
    /// The path below [`Self::owner`].
    rest: String,
    params: Params,
}

impl Req<'_> {
    /// The unknown row and its `404` where a parameter is not modelled; `None` where all are.
    fn unmodelled(&self, forge: &FakeForge) -> Option<Reply> {
        if self.params.reported.get() {
            return None;
        }
        let keys = self.params.unmodelled()?;
        self.params.reported.set(true);
        Some(forge.unknown_path(self.method, &format!("{}?{keys}", self.path)))
    }

    /// `items` paged as `page` and `per_page` ask, with GitLab's headers.
    fn page(&self, items: Vec<Value>) -> Reply {
        let per = self
            .params
            .u64("per_page")
            .map_or(20, |p| usize::try_from(p).unwrap_or(100))
            .clamp(1, 100);
        let page = self
            .params
            .u64("page")
            .map_or(1, |p| usize::try_from(p).unwrap_or(1))
            .max(1);
        let total = items.len();
        let pages = total.div_ceil(per).max(1);
        let slice: Vec<Value> = items.into_iter().skip((page - 1) * per).take(per).collect();
        let kept = Params::without_page(self.url);
        let link = |n: usize, rel: &str| {
            let sep = if kept.is_empty() { "" } else { "&" };
            format!(
                "<https://{API}{}/{}?{kept}{sep}page={n}>; rel=\"{rel}\"",
                self.owner, self.rest
            )
        };
        let mut links = Vec::new();
        if page > 1 {
            links.push(link(page - 1, "prev"));
        }
        if page < pages {
            links.push(link(page + 1, "next"));
        }
        links.push(link(1, "first"));
        links.push(link(pages, "last"));
        let or_blank = |cond: bool, n: usize| if cond { n.to_string() } else { String::new() };
        answer(200, &Value::Array(slice))
            .with_header("Link", &links.join(", "))
            .with_header("x-page", &page.to_string())
            .with_header("x-per-page", &per.to_string())
            .with_header("x-next-page", &or_blank(page < pages, page + 1))
            .with_header("x-prev-page", &or_blank(page > 1, page.saturating_sub(1)))
            .with_header("x-total", &total.to_string())
            .with_header("x-total-pages", &pages.to_string())
    }
}

/// A list item as text: a string as it is, a number as JSON writes it.
fn text_of(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn answer(status: u16, body: &Value) -> Reply {
    Reply::new(status, "application/json", body.to_string().into_bytes())
}

/// GitLab's error body: `{"message": …}`.
fn message(status: u16, text: &str) -> Reply {
    answer(status, &json!({"message": text}))
}

fn not_found() -> Reply {
    message(404, "404 Not found")
}

/// GitLab's `400` for missing parameters: `{"error": "a is missing, b is missing"}`.
fn missing(keys: &[&str]) -> Reply {
    let text = keys
        .iter()
        .map(|k| format!("{k} is missing"))
        .collect::<Vec<_>>()
        .join(", ");
    answer(400, &json!({"error": text}))
}

/// Labels as GitLab keeps them: once each, by name.
fn tidy(mut labels: Vec<String>) -> Vec<String> {
    labels.sort();
    labels.dedup();
    labels
}

impl FakeForge {
    /// GitLab's REST on gitlab.com; `None` for a path it leaves to the rest of the fake (and so
    /// to the unknown-path rule).
    pub(crate) fn gitlab_rest(&self, method: &str, url: &str, body: &[u8]) -> Option<Reply> {
        let path = crate::path_of(url);
        let below = path.strip_prefix(API)?;
        let params = match Params::parse(url, body) {
            Ok(params) => params,
            Err(reply) => return Some(reply),
        };
        if below == "user" && method == "GET" {
            let mut me = user();
            me["created_at"] = json!(stamp(Duration::ZERO));
            me["bot"] = json!(false);
            let req = Req {
                path,
                url,
                method,
                owner: String::new(),
                rest: String::new(),
                params,
            };
            return Some(req.unmodelled(self).unwrap_or_else(|| answer(200, &me)));
        }
        if below == "metadata" && method == "GET" {
            let enterprise = self.model().gitlab.enterprise;
            let metadata = json!({
                "version": if enterprise { "19.4.0-ee" } else { "19.4.0" },
                "revision": "c0ffee1234a",
                "kas": {"enabled": false, "externalUrl": Value::Null, "version": Value::Null},
                "enterprise": enterprise,
            });
            let req = Req {
                path,
                url,
                method,
                owner: String::new(),
                rest: String::new(),
                params,
            };
            return Some(
                req.unmodelled(self)
                    .unwrap_or_else(|| answer(200, &metadata)),
            );
        }
        if let Some(after) = below.strip_prefix("groups/") {
            return self.group_rest(method, path, url, after, params);
        }
        let after = below.strip_prefix("projects/")?;
        let (project, rest) = after.split_once('/').unwrap_or((after, ""));
        let ours = project == PROJECT_ID.to_string()
            || crate::github::decode(project).eq_ignore_ascii_case(PATH);
        if !ours {
            return Some(message(404, "404 Project Not Found"));
        }
        let req = Req {
            path,
            url,
            method,
            owner: format!("projects/{PROJECT_ID}"),
            rest: rest.to_owned(),
            params,
        };
        let segments: Vec<&str> = if rest.is_empty() {
            Vec::new()
        } else {
            rest.split('/').collect()
        };
        let n = |s: &str| s.parse::<u64>().ok();
        let decode = crate::github::decode;
        let reply = match (method, segments.as_slice()) {
            ("GET", []) => self.project(&req),
            ("POST", ["merge_requests"]) => self.mr_create(&req),
            ("GET", ["merge_requests"]) => self.mr_list(&req),
            ("GET", ["merge_requests", iid]) => self.mr_get(n(iid)?, &req),
            ("PUT", ["merge_requests", iid]) => self.mr_update(n(iid)?, &req),
            ("PUT", ["merge_requests", iid, "merge"]) => self.mr_merge(n(iid)?, &req),
            ("GET", ["merge_requests", iid, "pipelines"]) => self.mr_pipelines(n(iid)?, &req),
            ("GET", ["merge_requests", iid, "approvals"]) => self.mr_approvals(n(iid)?),
            ("GET", ["merge_requests", iid, "approval_state"]) => self.mr_with(n(iid)?, |_| {
                answer(
                    200,
                    &json!({"approval_rules_overwritten": false, "rules": []}),
                )
            }),
            ("POST", ["merge_requests", iid, "approve"]) => self.mr_approve(n(iid)?, &req),
            ("POST", ["merge_requests", iid, "unapprove"]) => self.mr_unapprove(n(iid)?),
            ("GET", ["merge_requests", iid, "notes"]) => self.notes(n(iid)?, &req),
            ("POST", ["merge_requests", iid, "notes"]) => self.note_create(n(iid)?, &req),
            ("GET", ["issues"]) => self.gl_issue_list(&req),
            ("POST", ["issues"]) => self.gl_issue_create(&req),
            ("GET", ["issues", iid]) => self.gl_issue_get(n(iid)?),
            ("PUT", ["issues", iid]) => self.gl_issue_update(n(iid)?, &req),
            ("GET", ["issues", iid, "notes"]) => self.gl_issue_notes(n(iid)?, &req),
            ("POST", ["issues", iid, "notes"]) => self.gl_issue_note_create(n(iid)?, &req),
            ("GET", ["issues_statistics"]) => self.gl_issues_statistics(&req),
            ("GET", ["labels"]) => self.gl_label_list(&req),
            ("POST", ["labels"]) => self.gl_label_create(&req),
            ("GET", ["milestones"]) => self.gl_milestone_list(&req),
            ("POST", ["milestones"]) => self.gl_milestone_create(&req),
            ("GET", ["milestones", id]) => self.gl_milestone_get(n(id)?),
            ("PUT", ["milestones", id]) => self.gl_milestone_update(n(id)?, &req),
            ("GET", ["milestones", id, "issues"]) => self.gl_milestone_issues(n(id)?, &req),
            ("GET", ["pipelines"]) => self.pipelines(&req),
            ("GET", ["pipelines", "latest"]) => self.pipeline_latest(&req),
            ("GET", ["pipelines", id]) => self.pipeline_get(n(id)?),
            ("POST", ["pipelines", id, "retry"]) => self.pipeline_retry(n(id)?, &req),
            ("GET", ["pipelines", id, "jobs"]) => self.pipeline_jobs(n(id)?, &req),
            ("GET", ["pipelines", id, "bridges"]) => self.pipeline_bridges(n(id)?, &req),
            ("GET", ["jobs", id]) => self.project_job(n(id)?),
            ("GET", ["jobs", id, "trace"]) => self.job_trace(n(id)?),
            ("POST", ["jobs", id, "play"]) => self.job_play(n(id)?, &req),
            ("POST", ["jobs", id, "retry"]) => self.job_retry(n(id)?, &req),
            ("GET", ["repository", "files", file]) => self.file(&decode(file), false, &req),
            ("GET", ["repository", "files", file, "raw"]) => self.file(&decode(file), true, &req),
            ("GET", ["repository", "compare"]) => self.repository_compare(&req),
            ("GET", ["repository", "commits", sha]) => self.repository_commit(&decode(sha)),
            ("GET", ["repository", "branches"]) => self.branches(&req),
            ("GET", ["repository", "branches", name]) => self.branch(&decode(name)),
            ("GET", ["repository", "tags"]) => self.tags(&req),
            ("GET", ["repository", "tags", name]) => self.tag(&decode(name)),
            ("GET", ["protected_branches"]) => self.protected_list(&req, Rules::Project),
            ("GET", ["protected_branches", name]) => self.protected_get(&decode(name)),
            ("POST", ["protected_branches"]) => self.protected_create(&req, Rules::Project),
            ("DELETE", ["protected_branches", name]) => self.protected_delete(&decode(name)),
            _ => return None,
        };
        // A key GitLab would act on and the fake ignored is the unknown-path rule's.
        Some(req.unmodelled(self).unwrap_or(reply))
    }

    /// GitLab's REST below `groups/`: the protected branch rules of `group/proj`'s group (id 7,
    /// path `group`), which GitLab Premium keeps for every project of the group (#10084). Any
    /// other group is not found; any other path of the group is left to the unknown-path rule.
    fn group_rest(
        &self,
        method: &str,
        path: &str,
        url: &str,
        after: &str,
        params: Params,
    ) -> Option<Reply> {
        let (group, rest) = after.split_once('/').unwrap_or((after, ""));
        if group != GROUP_ID.to_string() && crate::github::decode(group) != GROUP {
            return Some(message(404, "404 Group Not Found"));
        }
        let req = Req {
            path,
            url,
            method,
            owner: format!("groups/{GROUP_ID}"),
            rest: rest.to_owned(),
            params,
        };
        let reply = match (method, rest) {
            ("GET", "protected_branches") => self.protected_list(&req, Rules::Group),
            ("POST", "protected_branches") => self.protected_create(&req, Rules::Group),
            _ => return None,
        };
        Some(req.unmodelled(self).unwrap_or(reply))
    }

    /// **Scripts a pipeline on `git_ref`** (a branch or a tag), at its tip: one job for each
    /// `(name, status, trace)`, in order, where a status of `manual` makes a manual job that
    /// `play` starts (and that, as GitLab's are by default, is allowed to fail).
    ///
    /// # Panics
    ///
    /// When `git_ref` names no commit in the repo, or a status is not one of GitLab's job
    /// statuses the fake models.
    pub fn gitlab_pipeline(&self, git_ref: &str, jobs: &[(&str, &str, &str)]) -> ScriptedPipeline {
        let sha = git::resolve(&self.bare, git_ref).expect("the pipeline's ref names a commit");
        let now = self.clock.now();
        let mut model = self.model();
        let project = &mut model.gitlab;
        let id = project.id();
        let iid = project.next_pipeline_iid();
        let mut ids = Vec::new();
        for (name, status, trace) in jobs {
            let job = project.id();
            project.jobs.insert(
                job,
                Job {
                    id: job,
                    pipeline: id,
                    name: (*name).to_owned(),
                    status: model::job_status(status),
                    trace: (*trace).to_owned(),
                    manual: *status == "manual",
                    allow_failure: *status == "manual",
                    retried: false,
                    created_at: now,
                },
            );
            ids.push(job);
        }
        project.pipelines.insert(
            id,
            Pipeline {
                id,
                iid,
                git_ref: git_ref.to_owned(),
                sha,
                created_at: now,
                updated_at: now,
                jobs: ids.clone(),
            },
        );
        ScriptedPipeline { id, jobs: ids }
    }

    /// Finishes job `job` with `status` and `trace`, as its runner would: the test moves CI.
    ///
    /// # Panics
    ///
    /// When `status` is not one of GitLab's job statuses the fake models.
    pub fn gitlab_finish_job(&self, job: u64, status: &str, trace: &str) {
        let status = model::job_status(status);
        let now = self.clock.now();
        let mut model = self.model();
        let project = &mut model.gitlab;
        if let Some(j) = project.jobs.get_mut(&job) {
            j.status = status;
            j.trace = trace.to_owned();
            let pipeline = j.pipeline;
            if let Some(p) = project.pipelines.get_mut(&pipeline) {
                p.updated_at = now;
            }
        }
    }

    /// Marks job `job` `allow_failure: true`, as a job's `allow_failure` in `.gitlab-ci.yml`
    /// would: its failure no longer fails its pipeline.
    pub fn gitlab_allow_failure(&self, job: u64) {
        if let Some(j) = self.model().gitlab.jobs.get_mut(&job) {
            j.allow_failure = true;
        }
    }

    /// Sets the user's role in `group/proj` (`30` Developer, `40` Maintainer, the default),
    /// which protected branches' access levels are read against.
    pub fn gitlab_access_level(&self, level: u64) {
        self.model().gitlab.access_level = level;
    }

    /// Sets what `group/proj`'s answer says of merge trains, its `merge_trains_enabled`: `None`,
    /// the default, leaves the field out, as GitLab does on a tier that reports no trains and for
    /// a token that may not read the project's settings.
    pub fn gitlab_merge_trains(&self, says: Option<bool>) {
        self.model().gitlab.merge_trains = says;
    }

    /// Sets whether the instance says it is the Enterprise Edition, the default, or the Community
    /// Edition (`GET metadata`).
    pub fn gitlab_enterprise(&self, enterprise: bool) {
        self.model().gitlab.enterprise = enterprise;
    }

    /// `GET projects/{id}`. `license=true` adds the project's licence, which the fake's has none
    /// of, as GitLab writes that; `with_custom_attributes` adds them only for an administrator,
    /// which the fake's user is not, so it changes nothing (`glab mr create` sends both, #8450).
    fn project(&self, req: &Req) -> Reply {
        let license = req.params.bool("license") == Some(true);
        req.params.bool("with_custom_attributes");
        let (level, merge_trains) = {
            let model = self.model();
            (model.gitlab.access_level, model.gitlab.merge_trains)
        };
        let mut project = json!({
            "id": PROJECT_ID,
            "name": "proj",
            "path": "proj",
            "name_with_namespace": "group / proj",
            "path_with_namespace": PATH,
            "description": Value::Null,
            "default_branch": "main",
            "visibility": "private",
            "web_url": WEB,
            "http_url_to_repo": format!("{WEB}.git"),
            "ssh_url_to_repo": "git@gitlab.com:group/proj.git",
            "namespace": {"id": GROUP_ID, "name": GROUP, "path": GROUP, "kind": "group", "full_path": GROUP, "web_url": format!("https://gitlab.com/groups/{GROUP}")},
            "created_at": stamp(Duration::ZERO),
            "last_activity_at": stamp(self.clock.now()),
            "archived": false,
            "empty_repo": false,
            "issues_enabled": true,
            "merge_requests_enabled": true,
            "jobs_enabled": true,
            "merge_method": "merge",
            "squash_option": "default_off",
            // The default pipeline file, `.gitlab-ci.yml`, as GitLab names it for a new project.
            "ci_config_path": "",
            // GitLab's answer for a project with Auto DevOps off, as the fake's always is.
            "auto_devops_enabled": false,
            "only_allow_merge_if_pipeline_succeeds": false,
            "remove_source_branch_after_merge": false,
            "permissions": {"project_access": {"access_level": level, "notification_level": 3}, "group_access": Value::Null},
        });
        if let Some(enabled) = merge_trains {
            project["merge_trains_enabled"] = json!(enabled);
        }
        if license {
            project["license_url"] = Value::Null;
            project["license"] = Value::Null;
        }
        answer(200, &project)
    }

    // --- merge requests ------------------------------------------------------------------------

    /// Brings each open merge request's `sha` up to its source's tip, and makes its check
    /// unknown where its tips moved.
    fn note_mrs(&self) {
        let tips = self.tips();
        let mut model = self.model();
        for mr in model.gitlab.mrs.values_mut() {
            if mr.state != MrState::Opened {
                continue;
            }
            if let Some(tip) = tips.get(&mr.source) {
                mr.sha.clone_from(tip);
            }
            let pair = (
                tips.get(&mr.target).cloned().unwrap_or_default(),
                mr.sha.clone(),
            );
            if mr.check.pair != pair {
                mr.check = model::Check {
                    pair,
                    asked: None,
                    clean: None,
                };
            }
        }
    }

    /// A read of merge request `iid`: the first read of its tips asks, and a read once the clock
    /// has moved past that answers.
    fn check_mr(&self, iid: u64) {
        let now = self.clock.now();
        let mut model = self.model();
        let Some(mr) = model.gitlab.mrs.get_mut(&iid) else {
            return;
        };
        if mr.check.clean.is_some() || mr.state != MrState::Opened {
            return;
        }
        match mr.check.asked {
            None => mr.check.asked = Some(now),
            Some(asked) if now > asked => {
                let (target, source) = mr.check.pair.clone();
                if !target.is_empty() {
                    mr.check.clean = Some(
                        crate::github::git::merge_tree(&self.bare, &target, &source).is_some(),
                    );
                }
            }
            Some(_) => {}
        }
    }

    fn mr_with(&self, iid: u64, f: impl FnOnce(&model::Mr) -> Reply) -> Reply {
        self.note_mrs();
        match self.model().gitlab.mrs.get(&iid) {
            Some(mr) => f(mr),
            None => not_found(),
        }
    }

    fn mr_create(&self, req: &Req) -> Reply {
        let p = &req.params;
        let source = p.str("source_branch");
        let target = p.str("target_branch");
        let title = p.str("title");
        let description = p.str("description");
        let labels = p.list("labels").unwrap_or_default();
        p.one_of("target_project_id", &[&PROJECT_ID.to_string()]);
        if let Some(r) = req.unmodelled(self) {
            return r;
        }
        let absent: Vec<&str> = [
            ("source_branch", source.is_none()),
            ("target_branch", target.is_none()),
            ("title", title.is_none()),
        ]
        .into_iter()
        .filter_map(|(k, gone)| gone.then_some(k))
        .collect();
        let (Some(source), Some(target), Some(title)) = (source, target, title) else {
            return missing(&absent);
        };
        let tips = self.tips();
        let Some(sha) = tips.get(&source).cloned() else {
            return answer(
                422,
                &json!({"message": [format!("Source branch \"{source}\" does not exist")]}),
            );
        };
        if !tips.contains_key(&target) {
            return answer(
                422,
                &json!({"message": [format!("Target branch \"{target}\" does not exist")]}),
            );
        }
        if source == target {
            return answer(
                422,
                &json!({"message": ["You can't use same project/branch for source and target"]}),
            );
        }
        let now = self.clock.now();
        let mut model = self.model();
        let project = &mut model.gitlab;
        if let Some(other) = project
            .mrs
            .values()
            .find(|m| m.state == MrState::Opened && m.source == source && m.target == target)
        {
            return answer(
                409,
                &json!({"message": [format!("Another open merge request already exists for this source branch: !{}", other.iid)]}),
            );
        }
        let iid = project.next_mr_iid();
        let mr = model::Mr {
            iid,
            title,
            description,
            source,
            target,
            state: MrState::Opened,
            sha,
            labels: tidy(labels),
            created_at: now,
            updated_at: now,
            closed_at: None,
            merged_at: None,
            merge_commit_sha: None,
            notes: Vec::new(),
            approved: false,
            check: model::Check::default(),
        };
        let json = mr.json();
        project.mrs.insert(iid, mr);
        answer(201, &json)
    }

    fn mr_list(&self, req: &Req) -> Reply {
        let p = &req.params;
        let state = p.one_of("state", &["opened", "closed", "merged", "all"]);
        let source = p.str("source_branch");
        let target = p.str("target_branch");
        let labels = p.list("labels");
        let order = p.one_of("order_by", &["created_at", "updated_at"]);
        let asc = p
            .one_of("sort", &["asc", "desc"])
            .is_some_and(|s| s == "asc");
        self.note_mrs();
        let model = self.model();
        let mut mrs: Vec<&model::Mr> = model
            .gitlab
            .mrs
            .values()
            .filter(|m| {
                state
                    .as_deref()
                    .is_none_or(|s| s == "all" || s == m.state.as_str())
                    && source.as_deref().is_none_or(|s| s == m.source)
                    && target.as_deref().is_none_or(|t| t == m.target)
                    && labels
                        .as_ref()
                        .is_none_or(|ls| ls.iter().all(|l| m.labels.contains(l)))
            })
            .collect();
        match order.as_deref() {
            Some("updated_at") => mrs.sort_by_key(|m| (m.updated_at, m.iid)),
            _ => mrs.sort_by_key(|m| (m.created_at, m.iid)),
        }
        if !asc {
            mrs.reverse();
        }
        req.page(mrs.iter().map(|m| m.json()).collect())
    }

    fn mr_get(&self, iid: u64, req: &Req) -> Reply {
        let p = &req.params;
        let diverged = p.bool("include_diverged_commits_count") == Some(true);
        let rebase = p.bool("include_rebase_in_progress") == Some(true);
        let html = p.bool("render_html") == Some(true);
        self.note_mrs();
        self.check_mr(iid);
        let tips = self.tips();
        let model = self.model();
        let project = &model.gitlab;
        let Some(mr) = project.mrs.get(&iid) else {
            return not_found();
        };
        let mut json = mr.json();
        let target_tip = tips.get(&mr.target).cloned().unwrap_or_default();
        let base = git::merge_base(&self.bare, &target_tip, &mr.sha).unwrap_or_default();
        let changes = git::diffs(&self.bare, &base, &mr.sha).len();
        let pipeline = project
            .pipelines
            .values()
            .rev()
            .find(|p| p.sha == mr.sha)
            .map_or(Value::Null, |p| project.pipeline_basic(p));
        let can_merge = project.can_merge(&mr.target);
        let extra = json!({
            "subscribed": true,
            "changes_count": changes.to_string(),
            "latest_build_started_at": Value::Null,
            "latest_build_finished_at": Value::Null,
            "first_deployed_to_production_at": Value::Null,
            "pipeline": pipeline,
            "head_pipeline": pipeline,
            "diff_refs": {"base_sha": base, "head_sha": mr.sha, "start_sha": target_tip},
            "merge_error": Value::Null,
            "first_contribution": false,
            "user": {"can_merge": can_merge},
        });
        if let (Some(json), Some(extra)) = (json.as_object_mut(), extra.as_object()) {
            json.extend(extra.clone());
        }
        if diverged {
            json["diverged_commits_count"] =
                json!(git::commits(&self.bare, &base, &target_tip).len());
        }
        if rebase {
            json["rebase_in_progress"] = json!(false);
        }
        if html {
            json["title_html"] = json!(html_escape(&mr.title));
            json["description_html"] = json!(
                mr.description
                    .as_deref()
                    .map(|d| format!("<p dir=\"auto\">{}</p>", html_escape(d)))
                    .unwrap_or_default()
            );
        }
        answer(200, &json)
    }

    fn mr_update(&self, iid: u64, req: &Req) -> Reply {
        let p = &req.params;
        let title = p.str("title");
        let description = p.str("description");
        let state_event = p.one_of("state_event", &["close", "reopen"]);
        let target = p.str("target_branch");
        let labels = p.list("labels");
        let add = p.list("add_labels");
        let remove = p.list("remove_labels");
        if let Some(r) = req.unmodelled(self) {
            return r;
        }
        self.note_mrs();
        if let Some(t) = &target
            && !self.tips().contains_key(t)
        {
            return answer(
                422,
                &json!({"message": [format!("Target branch \"{t}\" does not exist")]}),
            );
        }
        let now = self.clock.now();
        let mut model = self.model();
        let Some(mr) = model.gitlab.mrs.get_mut(&iid) else {
            return not_found();
        };
        if let Some(title) = title {
            mr.title = title;
        }
        if let Some(d) = description {
            mr.description = Some(d);
        }
        if let Some(t) = target {
            mr.target = t;
        }
        if let Some(ls) = labels {
            mr.labels = tidy(ls);
        }
        if let Some(ls) = add {
            mr.labels.extend(ls);
            mr.labels = tidy(std::mem::take(&mut mr.labels));
        }
        if let Some(ls) = remove {
            mr.labels.retain(|l| !ls.contains(l));
        }
        match (state_event.as_deref(), mr.state) {
            (Some("close"), MrState::Opened) => {
                mr.state = MrState::Closed;
                mr.closed_at = Some(now);
            }
            (Some("reopen"), MrState::Closed) => {
                mr.state = MrState::Opened;
                mr.closed_at = None;
            }
            _ => {}
        }
        mr.updated_at = now;
        answer(200, &mr.json())
    }

    /// `PUT merge_requests/{iid}/merge`: GitLab's merge commit of the source into the target,
    /// the target moved to it, and the source removed where asked, each a ref event.
    fn mr_merge(&self, iid: u64, req: &Req) -> Reply {
        let p = &req.params;
        let sha = p.str("sha");
        let remove = p.bool("should_remove_source_branch") == Some(true);
        let custom = p.str("merge_commit_message");
        p.one_of("squash", &["false"]);
        p.one_of("merge_when_pipeline_succeeds", &["false"]);
        p.one_of("auto_merge", &["false"]);
        if let Some(r) = req.unmodelled(self) {
            return r;
        }
        self.note_mrs();
        let tips = self.tips();
        let (source, target, title, head, draft, state, conflicts) = {
            let model = self.model();
            let Some(mr) = model.gitlab.mrs.get(&iid) else {
                return not_found();
            };
            if !model.gitlab.can_merge(&mr.target) {
                return message(401, "401 Unauthorized");
            }
            (
                mr.source.clone(),
                mr.target.clone(),
                mr.title.clone(),
                mr.sha.clone(),
                mr.draft(),
                mr.state,
                mr.check.clean == Some(false),
            )
        };
        // Unverified (A7c): GitLab's merge API answers 405 where the merge request is not
        // mergeable as far as it already knows: not open, a draft, a conflict its check has found,
        // or a source branch that is gone.
        if state != MrState::Opened || draft || conflicts || !tips.contains_key(&source) {
            return message(405, "405 Method Not Allowed");
        }
        if sha.as_ref().is_some_and(|s| *s != head) {
            return message(
                409,
                &format!("SHA does not match HEAD of source branch: {head}"),
            );
        }
        // Unverified (A7c): a conflict the check had not found yet is the merge service's own
        // failure, `422 Branch cannot be merged` in GitLab's current documentation.
        let Some(base) = tips.get(&target).cloned() else {
            return message(422, "Branch cannot be merged");
        };
        let Some(tree) = crate::github::git::merge_tree(&self.bare, &base, &head) else {
            return message(422, "Branch cannot be merged");
        };
        let text = custom.unwrap_or_else(|| {
            format!(
                "Merge branch '{source}' into '{target}'\n\n{title}\n\nSee merge request {PATH}!{iid}"
            )
        });
        let merged =
            crate::github::git::commit(&self.bare, &tree, &[&base, &head], &text, self.clock.now());
        git_ok(
            &self.bare,
            &[
                "update-ref",
                &format!("refs/heads/{target}"),
                &merged,
                &base,
            ],
        );
        let now = self.clock.now();
        let mut events = vec![RefEvent {
            at: now,
            branch: target.clone(),
            change: Change::Moved {
                from: base,
                to: merged.clone(),
            },
        }];
        if remove && tips.get(&source) == Some(&head) {
            git_ok(
                &self.bare,
                &["update-ref", "-d", &format!("refs/heads/{source}"), &head],
            );
            events.push(RefEvent {
                at: now,
                branch: source,
                change: Change::Deleted { was: head },
            });
        }
        let mut model = self.model();
        model.events.extend(events);
        let Some(mr) = model.gitlab.mrs.get_mut(&iid) else {
            return not_found();
        };
        mr.state = MrState::Merged;
        mr.merged_at = Some(now);
        mr.updated_at = now;
        mr.merge_commit_sha = Some(merged);
        mr.check.clean = Some(true);
        let json = mr.json();
        // GitLab closes the issues a merge request into the default branch says it closes.
        let closes = if target == "main" {
            closing_iids(mr.description.as_deref().unwrap_or_default())
        } else {
            Vec::new()
        };
        for n in closes {
            if let Some(issue) = model.gitlab.issues.get_mut(&n) {
                issue.close(now);
            }
        }
        drop(model);
        // A moved target makes the other merge requests' checks unknown again.
        self.note_mrs();
        answer(200, &json)
    }

    fn mr_pipelines(&self, iid: u64, req: &Req) -> Reply {
        self.note_mrs();
        let tips = self.tips();
        let model = self.model();
        let project = &model.gitlab;
        let Some(mr) = project.mrs.get(&iid) else {
            return not_found();
        };
        let base = tips.get(&mr.target).cloned().unwrap_or_default();
        let shas = git::commits(&self.bare, &base, &mr.sha);
        let list: Vec<Value> = project
            .pipelines
            .values()
            .rev()
            .filter(|p| p.git_ref == mr.source && (p.sha == mr.sha || shas.contains(&p.sha)))
            .map(|p| project.pipeline_basic(p))
            .collect();
        drop(model);
        req.page(list)
    }

    fn mr_approvals(&self, iid: u64) -> Reply {
        self.mr_with(iid, |mr| answer(200, &mr.approvals_json()))
    }

    fn mr_approve(&self, iid: u64, req: &Req) -> Reply {
        let sha = req.params.str("sha");
        if let Some(r) = req.unmodelled(self) {
            return r;
        }
        self.note_mrs();
        let mut model = self.model();
        let Some(mr) = model.gitlab.mrs.get_mut(&iid) else {
            return not_found();
        };
        if sha.as_ref().is_some_and(|s| *s != mr.sha) {
            return message(
                409,
                &format!("SHA does not match HEAD of source branch: {}", mr.sha),
            );
        }
        if mr.approved {
            return message(401, "401 Unauthorized");
        }
        mr.approved = true;
        answer(201, &mr.approvals_json())
    }

    fn mr_unapprove(&self, iid: u64) -> Reply {
        let mut model = self.model();
        let Some(mr) = model.gitlab.mrs.get_mut(&iid) else {
            return not_found();
        };
        if !mr.approved {
            return not_found();
        }
        mr.approved = false;
        answer(201, &mr.approvals_json())
    }

    fn notes(&self, iid: u64, req: &Req) -> Reply {
        let model = self.model();
        let Some(mr) = model.gitlab.mrs.get(&iid) else {
            return not_found();
        };
        let notes: Vec<Value> = mr.notes.iter().map(|n| mr.note_json(n)).collect();
        drop(model);
        notes_in_order(req, notes)
    }

    fn note_create(&self, iid: u64, req: &Req) -> Reply {
        let body = req.params.str("body");
        req.params.one_of("internal", &["false"]);
        if let Some(r) = req.unmodelled(self) {
            return r;
        }
        let now = self.clock.now();
        let mut model = self.model();
        let id = model.gitlab.id();
        let Some(mr) = model.gitlab.mrs.get_mut(&iid) else {
            return not_found();
        };
        let Some(body) = body.filter(|b| !b.is_empty()) else {
            return missing(&["body"]);
        };
        let note = Note { id, body, at: now };
        let json = mr.note_json(&note);
        mr.notes.push(note);
        answer(201, &json)
    }

    // --- issues, labels and milestones ---------------------------------------------------------

    /// A `milestone_id` as an issue's write sends it: `Some(None)` to take the milestone off (`0`
    /// or empty), `Some(Some(id))` for one of the project's, and `None` where none was sent. An id
    /// the project has no milestone under is noted as unmodelled: GitLab's answer to it is
    /// unverified.
    fn gl_milestone_param(&self, req: &Req) -> Option<Option<u64>> {
        let value = req.params.str("milestone_id")?;
        if value.is_empty() || value == "0" {
            return Some(None);
        }
        match value.parse::<u64>() {
            Ok(id) if self.model().gitlab.milestones.contains_key(&id) => Some(Some(id)),
            _ => {
                req.params
                    .refused
                    .borrow_mut()
                    .push(format!("milestone_id={value}"));
                None
            }
        }
    }

    /// `assignee_ids`: whether tanuki, user `1`, is among them. Another user is unmodelled.
    fn gl_assignee_param(req: &Req) -> Option<bool> {
        let ids = req.params.list("assignee_ids")?;
        let mut assigned = false;
        for id in ids {
            match id.as_str() {
                "1" => assigned = true,
                "0" => {}
                other => req
                    .params
                    .refused
                    .borrow_mut()
                    .push(format!("assignee_ids={other}")),
            }
        }
        Some(assigned)
    }

    fn gl_issue_create(&self, req: &Req) -> Reply {
        let p = &req.params;
        let title = p.str("title");
        let description = p.str("description");
        let labels = p.list("labels").unwrap_or_default();
        let milestone = self.gl_milestone_param(req).flatten();
        let assigned = Self::gl_assignee_param(req).unwrap_or(false);
        p.one_of("issue_type", &["issue"]);
        if let Some(r) = req.unmodelled(self) {
            return r;
        }
        let Some(title) = title else {
            return missing(&["title"]);
        };
        let now = self.clock.now();
        let mut model = self.model();
        let project = &mut model.gitlab;
        let labels = tidy(labels);
        project.ensure_labels(&labels);
        let iid = project.next_issue_iid();
        let issue = model::Issue {
            iid,
            title,
            description,
            closed: false,
            labels,
            milestone,
            assigned,
            created_at: now,
            updated_at: now,
            closed_at: None,
            notes: Vec::new(),
        };
        let json = project.issue_json(&issue, now);
        project.issues.insert(iid, issue);
        answer(201, &json)
    }

    fn gl_issue_list(&self, req: &Req) -> Reply {
        let p = &req.params;
        let state = p.one_of("state", &["opened", "closed", "all"]);
        let filter = IssueFilter::read(p);
        // A time the fake cannot read is refused, so the answer is the unknown-path rule's.
        let after = p.str("updated_after").and_then(|text| {
            let read = UpdatedAfter::read(&text);
            if read.is_none() {
                p.refused.borrow_mut().push(format!("updated_after={text}"));
            }
            read
        });
        let by_update = p
            .one_of("order_by", &["created_at", "updated_at"])
            .is_some_and(|o| o == "updated_at");
        let asc = p
            .one_of("sort", &["asc", "desc"])
            .is_some_and(|s| s == "asc");
        let now = self.clock.now();
        let model = self.model();
        let project = &model.gitlab;
        let mut issues: Vec<&model::Issue> = project
            .issues
            .values()
            .filter(|i| {
                state
                    .as_deref()
                    .is_none_or(|s| s == "all" || s == i.state())
                    && filter.takes(project, i)
                    && after.as_ref().is_none_or(|after| after.takes(i.updated_at))
            })
            .collect();
        if by_update {
            issues.sort_by_key(|i| (i.updated_at, i.iid));
        } else {
            issues.sort_by_key(|i| (i.created_at, i.iid));
        }
        if !asc {
            issues.reverse();
        }
        let items = issues.iter().map(|i| project.issue_json(i, now)).collect();
        drop(model);
        req.page(items)
    }

    fn gl_issue_get(&self, iid: u64) -> Reply {
        let now = self.clock.now();
        let model = self.model();
        let project = &model.gitlab;
        let Some(issue) = project.issues.get(&iid) else {
            return not_found();
        };
        let mut json = project.issue_json(issue, now);
        json["subscribed"] = json!(true);
        answer(200, &json)
    }

    fn gl_issue_update(&self, iid: u64, req: &Req) -> Reply {
        let p = &req.params;
        let title = p.str("title");
        let description = p.str("description");
        let state_event = p.one_of("state_event", &["close", "reopen"]);
        let labels = p.list("labels");
        let add = p.list("add_labels");
        let remove = p.list("remove_labels");
        let milestone = self.gl_milestone_param(req);
        let assigned = Self::gl_assignee_param(req);
        if let Some(r) = req.unmodelled(self) {
            return r;
        }
        let now = self.clock.now();
        let mut model = self.model();
        let project = &mut model.gitlab;
        if !project.issues.contains_key(&iid) {
            return not_found();
        }
        for names in [&labels, &add].into_iter().flatten() {
            project.ensure_labels(names);
        }
        let Some(issue) = project.issues.get_mut(&iid) else {
            return not_found();
        };
        if let Some(title) = title {
            issue.title = title;
        }
        if let Some(d) = description {
            issue.description = Some(d);
        }
        if let Some(ls) = labels {
            issue.labels = tidy(ls);
        }
        if let Some(ls) = add {
            issue.labels.extend(ls);
            issue.labels = tidy(std::mem::take(&mut issue.labels));
        }
        if let Some(ls) = remove {
            issue.labels.retain(|l| !ls.contains(l));
        }
        if let Some(m) = milestone {
            issue.milestone = m;
        }
        if let Some(a) = assigned {
            issue.assigned = a;
        }
        match state_event.as_deref() {
            Some("close") => {
                issue.close(now);
            }
            Some("reopen") if issue.closed => {
                issue.closed = false;
                issue.closed_at = None;
            }
            _ => {}
        }
        issue.updated_at = now;
        let project = &model.gitlab;
        answer(200, &project.issue_json(&project.issues[&iid], now))
    }

    fn gl_issue_notes(&self, iid: u64, req: &Req) -> Reply {
        let model = self.model();
        let Some(issue) = model.gitlab.issues.get(&iid) else {
            return not_found();
        };
        let notes: Vec<Value> = issue.notes.iter().map(|n| issue.note_json(n)).collect();
        drop(model);
        notes_in_order(req, notes)
    }

    fn gl_issue_note_create(&self, iid: u64, req: &Req) -> Reply {
        let body = req.params.str("body");
        req.params.one_of("internal", &["false"]);
        if let Some(r) = req.unmodelled(self) {
            return r;
        }
        let now = self.clock.now();
        let mut model = self.model();
        let id = model.gitlab.id();
        let Some(issue) = model.gitlab.issues.get_mut(&iid) else {
            return not_found();
        };
        let Some(body) = body.filter(|b| !b.is_empty()) else {
            return missing(&["body"]);
        };
        let note = Note { id, body, at: now };
        let json = issue.note_json(&note);
        issue.notes.push(note);
        issue.updated_at = now;
        answer(201, &json)
    }

    /// `GET issues_statistics`: how many issues the filters take, open and closed. With
    /// `milestone=<title>` it is a milestone's progress.
    fn gl_issues_statistics(&self, req: &Req) -> Reply {
        let filter = IssueFilter::read(&req.params);
        let model = self.model();
        let project = &model.gitlab;
        let taken: Vec<&model::Issue> = project
            .issues
            .values()
            .filter(|i| filter.takes(project, i))
            .collect();
        let closed = taken.iter().filter(|i| i.closed).count();
        answer(
            200,
            &json!({"statistics": {"counts": {
                "all": taken.len(),
                "closed": closed,
                "opened": taken.len() - closed,
            }}}),
        )
    }

    fn gl_label_list(&self, req: &Req) -> Reply {
        let p = &req.params;
        let with_counts = p.bool("with_counts") == Some(true);
        // The project is in no group whose labels it would inherit.
        p.bool("include_ancestor_groups");
        let search = p.str("search").map(|s| s.to_lowercase());
        let model = self.model();
        let project = &model.gitlab;
        let mut labels: Vec<&model::Label> = project
            .labels
            .iter()
            .filter(|l| {
                search
                    .as_deref()
                    .is_none_or(|s| l.name.to_lowercase().contains(s))
            })
            .collect();
        labels.sort_by(|a, b| a.name.cmp(&b.name));
        let items = labels
            .iter()
            .map(|l| project.label_json(l, with_counts))
            .collect();
        drop(model);
        req.page(items)
    }

    fn gl_label_create(&self, req: &Req) -> Reply {
        let p = &req.params;
        let name = p.str("name");
        let color = p.str("color");
        let description = p.str("description");
        if let Some(r) = req.unmodelled(self) {
            return r;
        }
        let absent: Vec<&str> = [("name", name.is_none()), ("color", color.is_none())]
            .into_iter()
            .filter_map(|(k, gone)| gone.then_some(k))
            .collect();
        let (Some(name), Some(color)) = (name, color) else {
            return missing(&absent);
        };
        let mut model = self.model();
        let project = &mut model.gitlab;
        if project.labels.iter().any(|l| l.name == name) {
            return message(409, "Label already exists");
        }
        let id = project.id();
        let label = model::Label {
            id,
            name,
            color,
            description,
        };
        let json = project.label_json(&label, true);
        project.labels.push(label);
        answer(201, &json)
    }

    fn gl_milestone_list(&self, req: &Req) -> Reply {
        let p = &req.params;
        let state = p.one_of("state", &["active", "closed"]);
        let title = p.str("title");
        let search = p.str("search").map(|s| s.to_lowercase());
        // The project is in no group whose milestones it would inherit.
        p.bool("include_ancestors");
        p.bool("include_parent_milestones");
        let now = self.clock.now();
        let model = self.model();
        // Newest first, as GitLab orders them by `due_date` and then `id`; the fake by `id`.
        let items: Vec<Value> = model
            .gitlab
            .milestones
            .values()
            .rev()
            .filter(|m| {
                state.as_deref().is_none_or(|s| (s == "closed") == m.closed)
                    && title.as_deref().is_none_or(|t| t == m.title)
                    && search
                        .as_deref()
                        .is_none_or(|s| m.title.to_lowercase().contains(s))
            })
            .map(|m| m.json(now))
            .collect();
        drop(model);
        req.page(items)
    }

    fn gl_milestone_get(&self, id: u64) -> Reply {
        let now = self.clock.now();
        self.model()
            .gitlab
            .milestones
            .get(&id)
            .map_or_else(not_found, |m| answer(200, &m.json(now)))
    }

    fn gl_milestone_create(&self, req: &Req) -> Reply {
        let p = &req.params;
        let title = p.str("title");
        let description = p.str("description");
        let due_date = p.str("due_date");
        let start_date = p.str("start_date");
        if let Some(r) = req.unmodelled(self) {
            return r;
        }
        let Some(title) = title else {
            return missing(&["title"]);
        };
        let now = self.clock.now();
        let mut model = self.model();
        let project = &mut model.gitlab;
        if project.milestone_titled(&title).is_some() {
            // Unverified (A7c): GitLab's `Failed to create milestone` with the model's errors.
            return message(
                400,
                "Failed to create milestone {title: [\"already being used for another group or project milestone.\"]}",
            );
        }
        let id = project.id();
        let iid = project.next_milestone_iid();
        let milestone = model::Milestone {
            id,
            iid,
            title,
            description,
            closed: false,
            due_date,
            start_date,
            created_at: now,
            updated_at: now,
        };
        let json = milestone.json(now);
        project.milestones.insert(id, milestone);
        answer(201, &json)
    }

    fn gl_milestone_update(&self, id: u64, req: &Req) -> Reply {
        let p = &req.params;
        let title = p.str("title");
        let description = p.str("description");
        let due_date = p.str("due_date");
        let start_date = p.str("start_date");
        let state_event = p.one_of("state_event", &["close", "activate"]);
        if let Some(r) = req.unmodelled(self) {
            return r;
        }
        let now = self.clock.now();
        let mut model = self.model();
        let Some(m) = model.gitlab.milestones.get_mut(&id) else {
            return not_found();
        };
        if let Some(t) = title {
            m.title = t;
        }
        if let Some(d) = description {
            m.description = Some(d);
        }
        // An empty date takes the date off.
        if let Some(d) = due_date {
            m.due_date = Some(d).filter(|d| !d.is_empty());
        }
        if let Some(d) = start_date {
            m.start_date = Some(d).filter(|d| !d.is_empty());
        }
        match state_event.as_deref() {
            Some("close") => m.closed = true,
            Some("activate") => m.closed = false,
            _ => {}
        }
        m.updated_at = now;
        answer(200, &m.json(now))
    }

    /// `GET milestones/{id}/issues`: the milestone's issues, open and closed, oldest first.
    fn gl_milestone_issues(&self, id: u64, req: &Req) -> Reply {
        let now = self.clock.now();
        let model = self.model();
        let project = &model.gitlab;
        if !project.milestones.contains_key(&id) {
            return not_found();
        }
        let items: Vec<Value> = project
            .issues
            .values()
            .filter(|i| i.milestone == Some(id))
            .map(|i| project.issue_json(i, now))
            .collect();
        drop(model);
        req.page(items)
    }

    // --- pipelines and jobs --------------------------------------------------------------------

    fn pipelines(&self, req: &Req) -> Reply {
        let p = &req.params;
        let git_ref = p.str("ref");
        let sha = p.str("sha");
        let status = p.str("status");
        p.one_of("source", &["push"]);
        let by_update = p
            .one_of("order_by", &["id", "updated_at"])
            .is_some_and(|o| o == "updated_at");
        let asc = p
            .one_of("sort", &["asc", "desc"])
            .is_some_and(|s| s == "asc");
        let model = self.model();
        let project = &model.gitlab;
        let mut list: Vec<&Pipeline> = project
            .pipelines
            .values()
            .filter(|pl| {
                git_ref.as_deref().is_none_or(|r| r == pl.git_ref)
                    && sha.as_deref().is_none_or(|s| s == pl.sha)
                    && status.as_deref().is_none_or(|s| s == project.status(pl))
            })
            .collect();
        if by_update {
            list.sort_by_key(|pl| (pl.updated_at, pl.id));
        }
        if !asc {
            list.reverse();
        }
        let items = list.iter().map(|pl| project.pipeline_basic(pl)).collect();
        drop(model);
        req.page(items)
    }

    fn pipeline_get(&self, id: u64) -> Reply {
        let model = self.model();
        let project = &model.gitlab;
        project
            .pipelines
            .get(&id)
            .map_or_else(not_found, |p| answer(200, &project.pipeline_json(p)))
    }

    fn pipeline_latest(&self, req: &Req) -> Reply {
        let git_ref = req.params.str("ref").unwrap_or_else(|| "main".to_owned());
        let model = self.model();
        let project = &model.gitlab;
        project
            .pipelines
            .values()
            .rev()
            .find(|p| p.git_ref == git_ref)
            .map_or_else(not_found, |p| answer(200, &project.pipeline_json(p)))
    }

    fn pipeline_jobs(&self, id: u64, req: &Req) -> Reply {
        let p = &req.params;
        let scope = p.list("scope");
        let retried = p.bool("include_retried") == Some(true);
        let model = self.model();
        let project = &model.gitlab;
        let Some(pipeline) = project.pipelines.get(&id) else {
            return not_found();
        };
        let jobs: Vec<Value> = pipeline
            .jobs
            .iter()
            .filter_map(|j| project.jobs.get(j))
            .filter(|j| retried || !j.retried)
            .filter(|j| scope.as_ref().is_none_or(|s| s.contains(&j.status)))
            .map(|j| project.job_json(j))
            .collect();
        drop(model);
        req.page(jobs)
    }

    /// A pipeline's trigger jobs: none, as the fake has no downstream pipelines.
    fn pipeline_bridges(&self, id: u64, req: &Req) -> Reply {
        req.params.list("scope");
        if !self.model().gitlab.pipelines.contains_key(&id) {
            return not_found();
        }
        req.page(Vec::new())
    }

    fn pipeline_retry(&self, id: u64, req: &Req) -> Reply {
        if let Some(r) = req.unmodelled(self) {
            return r;
        }
        let failed: Vec<u64> = {
            let model = self.model();
            let project = &model.gitlab;
            let Some(p) = project.pipelines.get(&id) else {
                return not_found();
            };
            project
                .latest_jobs(p)
                .iter()
                .filter(|j| matches!(j.status.as_str(), "failed" | "canceled"))
                .map(|j| j.id)
                .collect()
        };
        for job in failed {
            self.retry(job);
        }
        let model = self.model();
        let project = &model.gitlab;
        project
            .pipelines
            .get(&id)
            .map_or_else(not_found, |p| answer(201, &project.pipeline_json(p)))
    }

    /// A new pending job in `job`'s place, which is marked retried; the new job's id.
    fn retry(&self, job: u64) -> Option<u64> {
        let now = self.clock.now();
        let mut model = self.model();
        let project = &mut model.gitlab;
        let new = project.id();
        let old = project.jobs.get_mut(&job)?;
        old.retried = true;
        let copy = Job {
            id: new,
            pipeline: old.pipeline,
            name: old.name.clone(),
            status: "pending".to_owned(),
            trace: String::new(),
            manual: old.manual,
            allow_failure: old.allow_failure,
            retried: false,
            created_at: now,
        };
        let pipeline = copy.pipeline;
        project.jobs.insert(new, copy);
        if let Some(p) = project.pipelines.get_mut(&pipeline) {
            p.jobs.push(new);
            p.updated_at = now;
        }
        Some(new)
    }

    fn project_job(&self, id: u64) -> Reply {
        let model = self.model();
        let project = &model.gitlab;
        project
            .jobs
            .get(&id)
            .map_or_else(not_found, |j| answer(200, &project.job_json(j)))
    }

    fn job_trace(&self, id: u64) -> Reply {
        self.model()
            .gitlab
            .jobs
            .get(&id)
            .map_or_else(not_found, |j| {
                Reply::new(200, "text/plain", j.trace.clone().into_bytes())
            })
    }

    fn job_play(&self, id: u64, req: &Req) -> Reply {
        // Variables on a play (`job_variables_attributes`) are B9's held acts: unread here, so
        // a play that carries them is an unknown row.
        if let Some(r) = req.unmodelled(self) {
            return r;
        }
        let now = self.clock.now();
        let mut model = self.model();
        let project = &mut model.gitlab;
        let Some(job) = project.jobs.get_mut(&id) else {
            return not_found();
        };
        if !(job.manual && job.status == "manual") {
            return message(400, "400 Bad request - Unplayable Job");
        }
        job.status = "pending".to_owned();
        let pipeline = job.pipeline;
        if let Some(p) = project.pipelines.get_mut(&pipeline) {
            p.updated_at = now;
        }
        let project = &model.gitlab;
        answer(200, &project.job_json(&project.jobs[&id]))
    }

    fn job_retry(&self, id: u64, req: &Req) -> Reply {
        if let Some(r) = req.unmodelled(self) {
            return r;
        }
        let retryable = match self.model().gitlab.jobs.get(&id) {
            None => return not_found(),
            Some(j) => j.retryable() && !j.retried,
        };
        if !retryable {
            return message(403, "403 Forbidden - Job is not retryable");
        }
        let Some(new) = self.retry(id) else {
            return not_found();
        };
        let model = self.model();
        let project = &model.gitlab;
        answer(201, &project.job_json(&project.jobs[&new]))
    }

    // --- the repository ------------------------------------------------------------------------

    fn file(&self, path: &str, raw: bool, req: &Req) -> Reply {
        let Some(git_ref) = req.params.str("ref") else {
            return if raw {
                // `/raw` reads the default branch where no `ref` is given.
                self.file_at(path, "main", true)
            } else {
                missing(&["ref"])
            };
        };
        self.file_at(path, &git_ref, raw)
    }

    fn file_at(&self, path: &str, git_ref: &str, raw: bool) -> Reply {
        let Some(sha) = git::resolve(&self.bare, git_ref) else {
            return message(404, "404 Commit Not Found");
        };
        let Some((blob, bytes)) = git::file(&self.bare, &sha, path) else {
            return message(404, "404 File Not Found");
        };
        if raw {
            return Reply::new(200, "text/plain; charset=utf-8", bytes);
        }
        let name = path.rsplit('/').next().unwrap_or(path);
        answer(
            200,
            &json!({
                "file_name": name,
                "file_path": path,
                "size": bytes.len(),
                "encoding": "base64",
                "content": base64::engine::general_purpose::STANDARD.encode(&bytes),
                "ref": git_ref,
                "blob_id": blob,
                "commit_id": sha,
                "last_commit_id": git::last_commit(&self.bare, &sha, path),
                "execute_filemode": false,
            }),
        )
    }

    fn repository_compare(&self, req: &Req) -> Reply {
        let p = &req.params;
        let from = p.str("from");
        let to = p.str("to");
        let straight = p.bool("straight") == Some(true);
        let (Some(from), Some(to)) = (from, to) else {
            let absent: Vec<&str> = [("from", p.str("from")), ("to", p.str("to"))]
                .into_iter()
                .filter_map(|(k, v)| v.is_none().then_some(k))
                .collect();
            return missing(&absent);
        };
        let (Some(a), Some(b)) = (
            git::resolve(&self.bare, &from),
            git::resolve(&self.bare, &to),
        ) else {
            return not_found();
        };
        let base = if straight {
            a.clone()
        } else {
            git::merge_base(&self.bare, &a, &b).unwrap_or(a.clone())
        };
        let commits: Vec<Value> = git::commits(&self.bare, &base, &b)
            .iter()
            .filter_map(|c| git::commit(&self.bare, c))
            .collect();
        let commit = commits.last().cloned().unwrap_or(Value::Null);
        answer(
            200,
            &json!({
                "commit": commit,
                "commits": commits,
                "diffs": git::diffs(&self.bare, &base, &b),
                "compare_timeout": false,
                "compare_same_ref": from == to,
                "web_url": format!("{WEB}/-/compare/{a}...{b}"),
            }),
        )
    }

    fn repository_commit(&self, rev: &str) -> Reply {
        let Some(mut commit) = git::commit(&self.bare, rev) else {
            return message(404, "404 Commit Not Found");
        };
        let model = self.model();
        let project = &model.gitlab;
        let last = project
            .pipelines
            .values()
            .rev()
            .find(|p| commit["id"] == p.sha.as_str());
        commit["last_pipeline"] = last.map_or(Value::Null, |p| project.pipeline_basic(p));
        commit["status"] = last.map_or(Value::Null, |p| json!(project.status(p)));
        commit["project_id"] = json!(PROJECT_ID);
        answer(200, &commit)
    }

    fn branch_json(&self, name: &str, tip: &str, default_tip: &str) -> Value {
        let model = self.model();
        let project = &model.gitlab;
        // GitLab works these out from every rule that applies, the group's included, and grants
        // the most permissive.
        let level_open = |l: u64| l != model::NO_ONE && l <= model::DEVELOPER;
        json!({
            "name": name,
            "merged": name != "main" && crate::github::git::is_ancestor(&self.bare, tip, default_tip),
            "protected": project.protections(name).next().is_some(),
            "default": name == "main",
            "developers_can_push": project.protections(name).any(|p| level_open(p.push)),
            "developers_can_merge": project.protections(name).any(|p| level_open(p.merge)),
            "can_push": project.can_push(name),
            "web_url": format!("{WEB}/-/tree/{name}"),
            "commit": git::commit(&self.bare, tip),
        })
    }

    fn branches(&self, req: &Req) -> Reply {
        let search = req.params.str("search");
        let tips = self.tips();
        let default_tip = tips.get("main").cloned().unwrap_or_default();
        let list: Vec<Value> = tips
            .iter()
            .filter(|(name, _)| search.as_deref().is_none_or(|s| name.contains(s)))
            .map(|(name, tip)| self.branch_json(name, tip, &default_tip))
            .collect();
        req.page(list)
    }

    fn branch(&self, name: &str) -> Reply {
        let tips = self.tips();
        let default_tip = tips.get("main").cloned().unwrap_or_default();
        match tips.get(name) {
            Some(tip) => answer(200, &self.branch_json(name, tip, &default_tip)),
            None => message(404, "404 Branch Not Found"),
        }
    }

    fn tag_json(&self, name: &str, sha: &str) -> Value {
        json!({
            "name": name,
            "message": "",
            "target": sha,
            "commit": git::commit(&self.bare, sha),
            "release": Value::Null,
            "protected": false,
            "created_at": Value::Null,
        })
    }

    fn tags(&self, req: &Req) -> Reply {
        let search = req.params.str("search");
        let list: Vec<Value> = git::tags(&self.bare)
            .iter()
            .filter(|(name, _)| search.as_deref().is_none_or(|s| name.contains(s)))
            .map(|(name, sha)| self.tag_json(name, sha))
            .collect();
        req.page(list)
    }

    fn tag(&self, name: &str) -> Reply {
        git::tags(&self.bare)
            .iter()
            .find(|(n, _)| n == name)
            .map_or_else(
                || message(404, "404 Tag Not Found"),
                |(n, sha)| answer(200, &self.tag_json(n, sha)),
            )
    }

    fn protected_list(&self, req: &Req, rules: Rules) -> Reply {
        let search = req.params.str("search");
        let mut model = self.model();
        let list: Vec<Value> = rules
            .of(&mut model.gitlab)
            .iter()
            .filter(|p| search.as_deref().is_none_or(|s| p.name.contains(s)))
            .map(Protected::json)
            .collect();
        req.page(list)
    }

    fn protected_get(&self, name: &str) -> Reply {
        self.model()
            .gitlab
            .protected
            .iter()
            .find(|p| p.name == name)
            .map_or_else(not_found, |p| answer(200, &p.json()))
    }

    fn protected_create(&self, req: &Req, rules: Rules) -> Reply {
        let p = &req.params;
        let levels = ["0", "30", "40", "60"];
        let name = p.str("name");
        let push = p.one_of("push_access_level", &levels);
        let merge = p.one_of("merge_access_level", &levels);
        let force = p.bool("allow_force_push") == Some(true);
        if let Some(r) = req.unmodelled(self) {
            return r;
        }
        let Some(name) = name else {
            return missing(&["name"]);
        };
        let level = |v: Option<String>| v.and_then(|v| v.parse().ok()).unwrap_or(model::MAINTAINER);
        let mut model = self.model();
        let project = &mut model.gitlab;
        if rules.of(project).iter().any(|p| p.name == name) {
            return message(409, &format!("Protected branch '{name}' already exists"));
        }
        let id = project.id();
        let rule = Protected {
            id,
            name,
            push: level(push),
            merge: level(merge),
            allow_force_push: force,
        };
        let json = rule.json();
        rules.of(project).push(rule);
        answer(201, &json)
    }

    fn protected_delete(&self, name: &str) -> Reply {
        let mut model = self.model();
        let protected = &mut model.gitlab.protected;
        let before = protected.len();
        protected.retain(|p| p.name != name);
        if protected.len() == before {
            return not_found();
        }
        Reply::new(204, "application/json", Vec::new())
    }
}

/// Whose protected branch rules a route reads or adds to.
#[derive(Clone, Copy)]
enum Rules {
    /// The project's own (`projects/{id}/protected_branches`).
    Project,
    /// Its group's (`groups/{id}/protected_branches`).
    Group,
}

impl Rules {
    fn of(self, project: &mut model::Project) -> &mut Vec<Protected> {
        match self {
            Self::Project => &mut project.protected,
            Self::Group => &mut project.group_protected,
        }
    }
}

/// `notes` sorted as `sort` asks (newest first by default) and paged. Notes are never edited
/// here, so `order_by=updated_at` orders as `created_at` does.
fn notes_in_order(req: &Req, mut notes: Vec<Value>) -> Reply {
    let p = &req.params;
    let asc = p
        .one_of("sort", &["asc", "desc"])
        .is_some_and(|s| s == "asc");
    p.one_of("order_by", &["created_at", "updated_at"]);
    if !asc {
        notes.reverse();
    }
    req.page(notes)
}

/// The filters an issue listing and `issues_statistics` share.
/// An issue list's `updated_after`: the issues changed on or after it. The fake reads the UTC
/// shape the item fill sends (`2026-01-01T00:00:00Z`), with or without a fraction of a second
/// (GitLab writes its own times to the millisecond), and a time in any other shape is not
/// modelled. The fake's clock moves by whole seconds, so a change at a second is before any
/// fraction past it.
struct UpdatedAfter {
    /// The second, as [`crate::github::model::stamp`] writes one, but its `Z`
    /// (`…T00:00:01`).
    second: String,
    /// Some fraction of a second past it.
    past: bool,
}

impl UpdatedAfter {
    fn read(text: &str) -> Option<Self> {
        let (second, rest) = (text.get(..19)?, text.get(19..)?);
        let past = match rest.strip_prefix('.') {
            None if rest == "Z" => false,
            None => return None,
            Some(fraction) => {
                let digits = fraction.strip_suffix('Z')?;
                if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
                    return None;
                }
                digits.bytes().any(|b| b != b'0')
            }
        };
        crate::github::iso_time(&format!("{second}Z"))?;
        Some(Self {
            second: second.to_owned(),
            past,
        })
    }

    fn takes(&self, updated: Duration) -> bool {
        let at = crate::github::model::stamp(updated);
        let at = at.trim_end_matches('Z');
        at > self.second.as_str() || (at == self.second && !self.past)
    }
}

struct IssueFilter {
    /// Every label named, or `None` (no label) or `Any` (some label).
    labels: Option<Vec<String>>,
    /// A milestone's title, or `None` or `Any`.
    milestone: Option<String>,
    /// Words an issue's title, or its description, holds every one of.
    search: Option<Vec<String>>,
}

impl IssueFilter {
    fn read(p: &Params) -> Self {
        // A project's issues are all of them whoever made them, and every one is an `issue`.
        p.one_of("scope", &["all"]);
        p.one_of("issue_type", &["issue"]);
        let search = p.str("search").map(|s| {
            s.split_whitespace()
                .map(str::to_lowercase)
                .collect::<Vec<_>>()
        });
        Self {
            labels: p.list("labels"),
            milestone: p.str("milestone"),
            search,
        }
    }

    fn takes(&self, project: &model::Project, issue: &model::Issue) -> bool {
        let labels = match self.labels.as_deref() {
            None => true,
            Some([one]) if one.eq_ignore_ascii_case("none") => issue.labels.is_empty(),
            Some([one]) if one.eq_ignore_ascii_case("any") => !issue.labels.is_empty(),
            Some(all) => all.iter().all(|l| issue.labels.contains(l)),
        };
        let milestone = match self.milestone.as_deref() {
            None => true,
            Some(m) if m.eq_ignore_ascii_case("none") => issue.milestone.is_none(),
            Some(m) if m.eq_ignore_ascii_case("any") => issue.milestone.is_some(),
            Some(title) => project
                .milestone_titled(title)
                .is_some_and(|m| issue.milestone == Some(m.id)),
        };
        // GitLab's fuzzy search: every word in one column, the title or the description.
        let search = self.search.as_ref().is_none_or(|words| {
            [Some(&issue.title), issue.description.as_ref()]
                .into_iter()
                .flatten()
                .any(|text| {
                    let text = text.to_lowercase();
                    words.iter().all(|w| text.contains(w.as_str()))
                })
        });
        labels && milestone && search
    }
}

/// The issues of `group/proj` that `text` says it closes, by GitLab's default closing pattern:
/// `Closes #4`, `fixes group/proj#5, #6 and #7`, `Resolves https://gitlab.com/group/proj/-/issues/8`
/// (any of close, fix, resolve and implement, in any tense, any case, with an optional colon).
/// Unverified (A7c) beyond those shapes: GitLab's own pattern also takes other projects'
/// references, which this fake has none of.
fn closing_iids(text: &str) -> Vec<u64> {
    static KEYWORD: OnceLock<Regex> = OnceLock::new();
    static REFERENCE: OnceLock<Regex> = OnceLock::new();
    static JOINT: OnceLock<Regex> = OnceLock::new();
    let keyword = KEYWORD.get_or_init(|| {
        Regex::new(
            r"(?i)\b(?:clos(?:e|es|ed|ing)|fix(?:es|ed|ing)?|resolv(?:e|es|ed|ing)|implement(?:s|ed|ing)?):?[ \t]+",
        )
        .expect("the closing keyword pattern compiles")
    });
    let reference = REFERENCE.get_or_init(|| {
        Regex::new(&format!(
            r"^(?:(?:{path})?#(\d+)|{web}/-/(?:issues|work_items)/(\d+))\b",
            path = regex::escape(PATH),
            web = regex::escape(WEB),
        ))
        .expect("the issue reference pattern compiles")
    });
    let joint = JOINT.get_or_init(|| {
        Regex::new(r"^(?:[ \t]*,[ \t]*(?:and[ \t]+)?|[ \t]+and[ \t]+)")
            .expect("the list joint pattern compiles")
    });
    let mut iids = Vec::new();
    for found in keyword.find_iter(text) {
        let mut rest = &text[found.end()..];
        while let Some(c) = reference.captures(rest) {
            if let Some(n) = c.get(1).or_else(|| c.get(2)) {
                iids.extend(n.as_str().parse::<u64>().ok());
            }
            rest = &rest[c.get(0).map_or(0, |m| m.end())..];
            let Some(j) = joint.find(rest) else { break };
            rest = &rest[j.end()..];
        }
    }
    iids.sort_unstable();
    iids.dedup();
    iids
}

fn html_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod glab_tests;
#[cfg(test)]
mod tests;
