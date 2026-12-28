// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **CI as GitHub's GraphQL reads it**, over the model REST reads ([`super`]), through A2b's
//! executor: `statusCheckRollup` of a commit or a pull request (`null` while a head has no check
//! run or status, as before the first tick), its `contexts` (`CheckRun` and `StatusContext`, with
//! `checkRunCount`, `statusContextCount` and their counts by state), a commit's `status` and
//! `checkSuites`, a suite's `checkRuns`, `workflowRun` and its `workflow`, and a check run's
//! `steps` and `annotations`. `gh pr checks` and `gh pr view --json statusCheckRollup` read these.
//!
//! `isRequired` answers whether the base of the pull request named requires the check
//! ([`crate::Rules::require_check`], #10785). A `filterBy` key it does not
//! model is an error naming it, and an unknown row.

use std::rc::Rc;

use serde_json::Value;

use super::{APP_ID, JobRun, Run, State, View, combined};
use crate::github::graphql::exec::{Args, Cx, Fail, Out};
use crate::github::graphql::resolve::{Obj, conn, map, node, read_commit};
use crate::github::model::HTML;

/// A CI object a resolver answers, by its id.
#[derive(Clone)]
pub(crate) enum Node {
    /// The rollup of the commit with this sha.
    Rollup(String),
    /// A commit's `status`: the commit statuses of the commit with this sha.
    Status(String),
    /// A check run (a job), by its id.
    CheckRun(u64),
    /// A commit status, by its id.
    Context(u64),
    /// A check suite, by its id.
    Suite(u64),
    /// A workflow run, by its id.
    Run(u64),
    /// The `n`-th workflow.
    Workflow(usize),
}

pub(crate) fn typename(node: &Node) -> &'static str {
    match node {
        Node::Rollup(_) => "StatusCheckRollup",
        Node::Status(_) => "Status",
        Node::CheckRun(_) => "CheckRun",
        Node::Context(_) => "StatusContext",
        Node::Suite(_) => "CheckSuite",
        Node::Run(_) => "WorkflowRun",
        Node::Workflow(_) => "Workflow",
    }
}

fn obj(node: Node) -> Out {
    Out::Obj(Obj::Ci(node))
}

/// A REST value as GraphQL's enum writes it: `in_progress` is `IN_PROGRESS`.
fn upper(value: &Value) -> Out {
    Out::maybe(value.as_str().map(str::to_ascii_uppercase))
}

/// One context of a rollup.
enum Context {
    Check(u64),
    Status(u64),
}

impl State {
    fn by_suite(&self, id: u64) -> Option<&Run> {
        self.runs.iter().find(|r| r.suite == id)
    }

    fn by_status(&self, id: u64) -> Option<(&Run, usize)> {
        self.runs
            .iter()
            .find_map(|r| r.statuses.iter().position(|s| *s == id).map(|n| (r, n)))
    }
}

impl View<'_> {
    /// The contexts of `sha` now: its latest check runs, oldest first, then the latest status of
    /// each context.
    fn contexts(&self, sha: &str) -> Vec<Context> {
        let mut checks: Vec<Context> = self
            .check_runs(sha, false)
            .into_iter()
            .rev()
            .map(|(_, j)| Context::Check(j.id))
            .collect();
        checks.extend(
            self.latest_statuses(sha)
                .into_iter()
                .rev()
                .map(|(r, n)| Context::Status(r.statuses[n])),
        );
        checks
    }

    fn check_json(&self, id: u64) -> Option<Value> {
        let (run, _, j) = self.ci.job(id)?;
        Some(self.check_run_json(run, j))
    }

    fn context_json(&self, id: u64) -> Option<Value> {
        let (run, n) = self.ci.by_status(id)?;
        Some(self.status_json(run, n))
    }
}

/// A check run's state, as `checkRunCountsByState` counts it: its conclusion once it has
/// finished, else its status.
fn check_state(check: &Value) -> String {
    let state = if check["status"] == "completed" {
        &check["conclusion"]
    } else {
        &check["status"]
    };
    state.as_str().unwrap_or_default().to_ascii_uppercase()
}

/// The rollup's state: `FAILURE` where a check run or a status failed, `ERROR` where a status
/// errored, `PENDING` where any is still going, else `SUCCESS`.
fn rollup_state(checks: &[Value], statuses: &[Value]) -> &'static str {
    const FAILING: [&str; 5] = [
        "FAILURE",
        "TIMED_OUT",
        "CANCELLED",
        "ACTION_REQUIRED",
        "STARTUP_FAILURE",
    ];
    let check_states: Vec<String> = checks.iter().map(check_state).collect();
    if check_states.iter().any(|s| FAILING.contains(&s.as_str()))
        || statuses.iter().any(|s| s["state"] == "failure")
    {
        return "FAILURE";
    }
    if statuses.iter().any(|s| s["state"] == "error") {
        return "ERROR";
    }
    if checks.iter().any(|c| c["status"] != "completed")
        || statuses.iter().any(|s| s["state"] == "pending")
    {
        return "PENDING";
    }
    "SUCCESS"
}

/// `statusCheckRollup` of the commit `sha`: `null` while it has no context. A held head (a bot's
/// commit) has none either, so it is `null` too; whether GitHub answers its suite's
/// `ACTION_REQUIRED` there is unverified (A7c, [`super`]'s capture list).
pub(crate) fn rollup(cx: &Cx<'_>, sha: &str) -> Out {
    let any = cx.forge.view(|v| !v.contexts(sha).is_empty());
    if any {
        obj(Node::Rollup(sha.to_owned()))
    } else {
        Out::Null
    }
}

/// The CI fields of the commit `sha`: `statusCheckRollup`, `status` and `checkSuites`; `None`
/// for any other.
pub(crate) fn commit_field(
    cx: &Cx<'_>,
    sha: &str,
    name: &str,
    args: &Args,
) -> Option<Result<Out, Fail>> {
    Some(match name {
        "statusCheckRollup" => Ok(rollup(cx, sha)),
        "status" => {
            let any = cx.forge.view(|v| !v.statuses(sha).is_empty());
            Ok(if any {
                obj(Node::Status(sha.to_owned()))
            } else {
                Out::Null
            })
        }
        "checkSuites" => {
            let filter = args.object("filterBy");
            let app = filter.u64("appId");
            let check_name = filter.str("checkName").map(str::to_owned);
            if let Some(unread) = filter.unread().first() {
                return Some(Err(Fail::NotModelled(format!(
                    "checkSuites' filterBy {unread}"
                ))));
            }
            let suites: Vec<Out> = cx.forge.view(|v| {
                v.suites(sha)
                    .into_iter()
                    .filter(|_| app.is_none_or(|a| a == APP_ID))
                    .filter(|r| {
                        check_name
                            .as_ref()
                            .is_none_or(|n| r.plan.jobs.iter().any(|j| j.name == *n))
                    })
                    .map(|r| obj(Node::Suite(r.suite)))
                    .collect()
            });
            conn(suites, args)
        }
        _ => return None,
    })
}

/// The commit `sha`, as REST's `commits/{sha}` renders it.
fn commit(cx: &Cx<'_>, sha: &str) -> Out {
    read_commit(cx, sha).map_or(Out::Null, |c| Out::Obj(Obj::Commit(Rc::new(c))))
}

/// `isRequired(pullRequestId:, pullRequestNumber:)`: whether that pull request's base requires
/// the check called `name` (#10785).
fn is_required(cx: &Cx<'_>, args: &Args, name: &Value) -> Out {
    let by_id = args.str("pullRequestId").and_then(|id| match node(cx, id) {
        Some(Obj::Pull(n)) => Some(n),
        _ => None,
    });
    let number = args.get("pullRequestNumber").as_u64().or(by_id);
    let required = number.is_some_and(|n| {
        cx.forge
            .checks_required_of(n)
            .iter()
            .any(|one| name.as_str() == Some(one.as_str()))
    });
    Out::leaf(required)
}

/// Field `name` of CI object `node`.
pub(crate) fn field(cx: &Cx<'_>, node: &Node, name: &str, args: &Args) -> Result<Out, Fail> {
    match node {
        Node::Rollup(sha) => rollup_field(cx, sha, name, args),
        Node::Status(sha) => status_field(cx, sha, name, args),
        Node::CheckRun(id) => check_run_field(cx, *id, name, args),
        Node::Context(id) => context_field(cx, *id, name, args),
        Node::Suite(id) => suite_field(cx, *id, name, args),
        Node::Run(id) => run_field(cx, *id, name),
        Node::Workflow(n) => workflow_field(cx, *n, name),
    }
}

fn context_out(c: &Context) -> Out {
    match c {
        Context::Check(id) => obj(Node::CheckRun(*id)),
        Context::Status(id) => obj(Node::Context(*id)),
    }
}

/// The counts of `states`, as `checkRunCountsByState` lists them: one row per state.
fn counts(states: Vec<String>) -> Out {
    let mut rows: Vec<(String, u64)> = Vec::new();
    for state in states {
        match rows.iter_mut().find(|(s, _)| *s == state) {
            Some((_, n)) => *n += 1,
            None => rows.push((state, 1)),
        }
    }
    Out::List(
        rows.into_iter()
            .map(|(state, count)| {
                map(vec![
                    ("state", Out::leaf(state)),
                    ("count", Out::leaf(count)),
                ])
            })
            .collect(),
    )
}

fn rollup_field(cx: &Cx<'_>, sha: &str, name: &str, args: &Args) -> Result<Out, Fail> {
    let (contexts, checks, statuses) = cx.forge.view(|v| {
        let contexts = v.contexts(sha);
        let checks: Vec<Value> = contexts
            .iter()
            .filter_map(|c| match c {
                Context::Check(id) => v.check_json(*id),
                Context::Status(_) => None,
            })
            .collect();
        let statuses: Vec<Value> = contexts
            .iter()
            .filter_map(|c| match c {
                Context::Status(id) => v.context_json(*id),
                Context::Check(_) => None,
            })
            .collect();
        (contexts, checks, statuses)
    });
    match name {
        "id" => Ok(Out::leaf(format!("SCR_{sha}"))),
        "state" => Ok(Out::leaf(rollup_state(&checks, &statuses))),
        "commit" => Ok(commit(cx, sha)),
        "contexts" => {
            let Out::Obj(Obj::Page(page)) = conn(contexts.iter().map(context_out).collect(), args)?
            else {
                return Err(Fail::NoResolver);
            };
            let mut page = (*page).clone();
            page.extra = vec![
                ("checkRunCount", Out::leaf(checks.len())),
                ("statusContextCount", Out::leaf(statuses.len())),
                (
                    "checkRunCountsByState",
                    counts(checks.iter().map(check_state).collect()),
                ),
                (
                    "statusContextCountsByState",
                    counts(
                        statuses
                            .iter()
                            .map(|s| s["state"].as_str().unwrap_or_default().to_ascii_uppercase())
                            .collect(),
                    ),
                ),
            ];
            Ok(Out::Obj(Obj::Page(Rc::new(page))))
        }
        _ => Err(Fail::NoResolver),
    }
}

fn status_field(cx: &Cx<'_>, sha: &str, name: &str, args: &Args) -> Result<Out, Fail> {
    let statuses: Vec<(u64, Value)> = cx.forge.view(|v| {
        v.latest_statuses(sha)
            .into_iter()
            .map(|(r, n)| (r.statuses[n], v.status_json(r, n)))
            .collect()
    });
    match name {
        "id" => Ok(Out::leaf(format!("S_{sha}"))),
        "state" => {
            let values: Vec<Value> = statuses.iter().map(|(_, s)| s.clone()).collect();
            Ok(Out::leaf(combined(&values).to_ascii_uppercase()))
        }
        "commit" => Ok(commit(cx, sha)),
        "contexts" => Ok(Out::List(
            statuses
                .iter()
                .map(|(id, _)| obj(Node::Context(*id)))
                .collect(),
        )),
        "context" => {
            let wanted = args.str("name").unwrap_or_default();
            Ok(statuses
                .iter()
                .find(|(_, s)| s["context"] == wanted)
                .map_or(Out::Null, |(id, _)| obj(Node::Context(*id))))
        }
        "combinedContexts" => {
            let all = cx.forge.view(|v| v.contexts(sha));
            conn(all.iter().map(context_out).collect(), args)
        }
        _ => Err(Fail::NoResolver),
    }
}

fn check_run_field(cx: &Cx<'_>, id: u64, name: &str, args: &Args) -> Result<Out, Fail> {
    let (json, suite, steps, annotations) = cx
        .forge
        .view(|v| {
            let (run, _, j) = v.ci.job(id)?;
            let json = v.check_run_json(run, j);
            let steps = v.steps(run, j);
            let done = json["status"] == "completed";
            let annotations = if done {
                View::annotations_json(run, j)
            } else {
                Vec::new()
            };
            Some((json, run.suite, steps, annotations))
        })
        .ok_or(Fail::NoResolver)?;
    match name {
        "id" => Ok(Out::Leaf(json["node_id"].clone())),
        "databaseId" => Ok(Out::leaf(id)),
        "name" => Ok(Out::Leaf(json["name"].clone())),
        "status" => Ok(upper(&json["status"])),
        "conclusion" => Ok(upper(&json["conclusion"])),
        "startedAt" => Ok(Out::Leaf(json["started_at"].clone())),
        "completedAt" => Ok(Out::Leaf(json["completed_at"].clone())),
        "detailsUrl" => Ok(Out::Leaf(json["details_url"].clone())),
        "url" | "permalink" => Ok(Out::Leaf(json["html_url"].clone())),
        "resourcePath" => Ok(Out::leaf(
            json["html_url"]
                .as_str()
                .unwrap_or_default()
                .trim_start_matches("https://github.com")
                .to_owned(),
        )),
        "externalId" => Ok(Out::Leaf(json["external_id"].clone())),
        "title" => Ok(Out::Leaf(json["output"]["title"].clone())),
        "summary" => Ok(Out::Leaf(json["output"]["summary"].clone())),
        "text" => Ok(Out::Leaf(json["output"]["text"].clone())),
        "isRequired" => Ok(is_required(cx, args, &json["name"])),
        "checkSuite" => Ok(obj(Node::Suite(suite))),
        "repository" => Ok(Out::Obj(Obj::Repo)),
        "pendingDeploymentRequest" | "deployment" => Ok(Out::Null),
        "steps" => conn(
            steps
                .iter()
                .map(|s| {
                    map(vec![
                        ("name", Out::Leaf(s["name"].clone())),
                        ("number", Out::Leaf(s["number"].clone())),
                        ("status", upper(&s["status"])),
                        ("conclusion", upper(&s["conclusion"])),
                        ("startedAt", Out::Leaf(s["started_at"].clone())),
                        ("completedAt", Out::Leaf(s["completed_at"].clone())),
                        ("externalId", Out::leaf(format!("{id}-{}", s["number"]))),
                        ("secondsToCompletion", Out::Null),
                    ])
                })
                .collect(),
            args,
        ),
        "annotations" => conn(
            annotations
                .iter()
                .map(|a| {
                    let at = |line: &Value| {
                        map(vec![
                            ("line", Out::Leaf(line.clone())),
                            ("column", Out::Null),
                        ])
                    };
                    map(vec![
                        ("path", Out::Leaf(a["path"].clone())),
                        ("message", Out::Leaf(a["message"].clone())),
                        ("title", Out::Leaf(a["title"].clone())),
                        ("rawDetails", Out::Leaf(a["raw_details"].clone())),
                        ("annotationLevel", upper(&a["annotation_level"])),
                        ("blobUrl", Out::Leaf(a["blob_href"].clone())),
                        ("databaseId", Out::Null),
                        (
                            "location",
                            map(vec![
                                ("start", at(&a["start_line"])),
                                ("end", at(&a["end_line"])),
                            ]),
                        ),
                    ])
                })
                .collect(),
            args,
        ),
        _ => Err(Fail::NoResolver),
    }
}

fn context_field(cx: &Cx<'_>, id: u64, name: &str, args: &Args) -> Result<Out, Fail> {
    let (json, sha) = cx
        .forge
        .view(|v| {
            let (run, n) = v.ci.by_status(id)?;
            Some((v.status_json(run, n), run.sha.clone()))
        })
        .ok_or(Fail::NoResolver)?;
    match name {
        "id" => Ok(Out::Leaf(json["node_id"].clone())),
        "context" => Ok(Out::Leaf(json["context"].clone())),
        "state" => Ok(upper(&json["state"])),
        "targetUrl" => Ok(Out::Leaf(json["target_url"].clone())),
        "description" => Ok(Out::Leaf(json["description"].clone())),
        "createdAt" => Ok(Out::Leaf(json["created_at"].clone())),
        "avatarUrl" => Ok(Out::Leaf(json["avatar_url"].clone())),
        "isRequired" => Ok(is_required(cx, args, &json["context"])),
        "creator" => Ok(Out::Obj(Obj::User)),
        "commit" => Ok(commit(cx, &sha)),
        _ => Err(Fail::NoResolver),
    }
}

fn suite_field(cx: &Cx<'_>, id: u64, name: &str, args: &Args) -> Result<Out, Fail> {
    let (json, run_id, branch, jobs, pulls) = cx
        .forge
        .view(|v| {
            let run = v.ci.by_suite(id)?;
            // A job carried into a later attempt is one check run, listed once.
            let mut seen = std::collections::BTreeSet::new();
            let jobs: Vec<(u64, Value, bool)> = run
                .attempts
                .iter()
                .flat_map(|a| a.jobs.iter())
                .filter(|j| seen.insert(j.id))
                .map(|j: &JobRun| {
                    let latest = run.latest().jobs.iter().any(|l| l.id == j.id);
                    (j.id, v.check_run_json(run, j), latest)
                })
                .collect();
            Some((
                v.suite_json(run),
                run.id,
                run.branch.clone(),
                jobs,
                v.pulls_of(run),
            ))
        })
        .ok_or(Fail::NoResolver)?;
    match name {
        "id" => Ok(Out::Leaf(json["node_id"].clone())),
        "databaseId" => Ok(Out::leaf(id)),
        "status" => Ok(upper(&json["status"])),
        "conclusion" => Ok(upper(&json["conclusion"])),
        "createdAt" => Ok(Out::Leaf(json["created_at"].clone())),
        "updatedAt" => Ok(Out::Leaf(json["updated_at"].clone())),
        "url" => Ok(Out::leaf(format!(
            "{HTML}/commit/{}/checks",
            json["head_sha"].as_str().unwrap_or_default()
        ))),
        "resourcePath" => Ok(Out::leaf(format!(
            "/acme/app/commit/{}/checks",
            json["head_sha"].as_str().unwrap_or_default()
        ))),
        "app" => Ok(map(vec![
            ("id", Out::leaf("MDM6QXBwMTUzNjg=")),
            ("databaseId", Out::leaf(APP_ID)),
            ("name", Out::leaf("GitHub Actions")),
            ("slug", Out::leaf("github-actions")),
            ("url", Out::leaf("https://github.com/apps/github-actions")),
        ])),
        "workflowRun" => Ok(obj(Node::Run(run_id))),
        "commit" => Ok(commit(cx, json["head_sha"].as_str().unwrap_or_default())),
        "branch" => Ok(if cx.forge.tip(&branch).is_some() {
            Out::Obj(Obj::Ref(branch))
        } else {
            Out::Null
        }),
        "repository" => Ok(Out::Obj(Obj::Repo)),
        "matchingPullRequests" => conn(
            pulls.into_iter().map(|n| Out::Obj(Obj::Pull(n))).collect(),
            args,
        ),
        "checkRuns" => {
            let filter = args.object("filterBy");
            let all = match filter.str("checkType") {
                None | Some("LATEST") => false,
                Some("ALL") => true,
                Some(other) => {
                    return Err(Fail::NotModelled(format!("checkRuns' checkType {other}")));
                }
            };
            let check_name = filter.str("checkName").map(str::to_owned);
            let status = filter.str("status").map(str::to_ascii_lowercase);
            let app = filter.u64("appId");
            if let Some(unread) = filter.unread().first() {
                return Err(Fail::NotModelled(format!("checkRuns' filterBy {unread}")));
            }
            let runs = jobs
                .iter()
                .filter(|(.., latest)| all || *latest)
                .filter(|_| app.is_none_or(|a| a == APP_ID))
                .filter(|(_, c, _)| check_name.as_ref().is_none_or(|n| c["name"] == **n))
                .filter(|(_, c, _)| status.as_ref().is_none_or(|s| c["status"] == **s))
                .map(|(id, ..)| obj(Node::CheckRun(*id)))
                .collect();
            conn(runs, args)
        }
        _ => Err(Fail::NoResolver),
    }
}

fn run_field(cx: &Cx<'_>, id: u64, name: &str) -> Result<Out, Fail> {
    let (json, suite, workflow) = cx
        .forge
        .view(|v| {
            let run = v.ci.run(id)?;
            Some((v.run_json(run), run.suite, run.workflow))
        })
        .ok_or(Fail::NoResolver)?;
    match name {
        "id" => Ok(Out::Leaf(json["node_id"].clone())),
        "databaseId" => Ok(Out::leaf(id)),
        "runNumber" => Ok(Out::Leaf(json["run_number"].clone())),
        "event" => Ok(Out::Leaf(json["event"].clone())),
        "url" => Ok(Out::Leaf(json["html_url"].clone())),
        "resourcePath" => Ok(Out::leaf(format!("/acme/app/actions/runs/{id}"))),
        "createdAt" => Ok(Out::Leaf(json["created_at"].clone())),
        "updatedAt" => Ok(Out::Leaf(json["updated_at"].clone())),
        "checkSuite" => Ok(obj(Node::Suite(suite))),
        "workflow" => Ok(obj(Node::Workflow(workflow))),
        "deploymentReviews" | "pendingDeploymentRequests" => Ok(Out::Null),
        _ => Err(Fail::NoResolver),
    }
}

fn workflow_field(cx: &Cx<'_>, n: usize, name: &str) -> Result<Out, Fail> {
    let json = cx.forge.view(|v| super::workflow_json(v.ci, n));
    match name {
        "id" => Ok(Out::Leaf(json["node_id"].clone())),
        "databaseId" => Ok(Out::Leaf(json["id"].clone())),
        "name" => Ok(Out::Leaf(json["name"].clone())),
        "url" => Ok(Out::Leaf(json["html_url"].clone())),
        "resourcePath" => Ok(Out::leaf(format!(
            "/acme/app/actions/workflows/{}",
            json["path"]
                .as_str()
                .unwrap_or_default()
                .trim_start_matches(".github/workflows/")
        ))),
        "state" => Ok(upper(&json["state"])),
        "createdAt" => Ok(Out::Leaf(json["created_at"].clone())),
        "updatedAt" => Ok(Out::Leaf(json["updated_at"].clone())),
        _ => Err(Fail::NoResolver),
    }
}
