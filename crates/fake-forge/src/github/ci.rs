// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **GitHub's CI for `acme/app`, scripted by the test** (spec-verified-forge §3.2, #8831). A test
//! says what CI does for a push ([`crate::Ci::on_push`] with a [`Plan`]), and the fake's clock
//! moves it: nothing runs YAML and nothing sleeps.
//!
//! **Async states, as GitHub has them.** A push to a branch a plan's pattern names schedules a
//! workflow run on the pushed tip, at the clock's time. A read at that same time sees **no** run,
//! job, check run, check suite or status for the tip; once the clock has moved past the push the
//! run is `queued` (its statuses `pending`) for the plan's [`Plan::queued_for`], then each job is
//! `in_progress` for its [`Job::takes`], then `completed` with its scripted conclusion. A client
//! that reads too early sees what it would see on github.com.
//!
//! **What it models**, per head sha: workflow runs and their attempts, jobs with steps, a check
//! run per job (with the job's id, as on GitHub), one check suite per run, commit statuses a plan
//! names, annotations, logs as bytes and artifacts as zips. Logs and artifacts are a `302` to
//! [`LOG_HOST`], a real host name, which serves the bytes with no credential, as GitHub's blob
//! store does, and refuses a request that carries `Authorization` (a `400` with an XML body,
//! and an unknown row). The `Location` has no signature query, where GitHub's names a SAS. A
//! zip is stored, not deflated (`zip`, the crate and version purlis-core takes).
//!
//! **Reruns.** `rerun` starts a new attempt of every job, and `rerun-failed-jobs` of each job
//! that failed, was cancelled or timed out, the others carried over as they finished. A job's
//! conclusion in its n-th attempt is the n-th it was scripted with ([`Job::then`]), its last
//! repeating. A run still going, or with no failed job, is refused (messages unverified, A7c).
//!
//! **A bot's commit** ([`FakeForge::bot_commit`]) moves a pull request's head with a
//! `github-actions[bot]` commit, and the runs the plans schedule on it are `action_required`:
//! completed at once, with no job and no check run, their check suite `action_required`, as
//! GitHub holds a workflow a bot's push triggered for approval (#7879).
//!
//! **GraphQL** reads the same model ([`rollup`]): `statusCheckRollup` of a commit or a pull
//! request (`null` until the first tick, as on GitHub), its `contexts` (`CheckRun` and
//! `StatusContext`, with their counts by state), a commit's `status` and `checkSuites`, and a
//! suite's `workflowRun`, `workflow` and `checkRuns`.
//!
//! **Unverified until A7c captures them**: the words and status of each rerun refusal (a run
//! still going, one with no failed job, a held one); a held head's `statusCheckRollup`, `null`
//! as for a head with no context (GitHub may answer the held suite's `ACTION_REQUIRED`); a
//! run's conclusion where jobs ended differently, taken here as `failure` before `timed_out`
//! before `cancelled`, then `skipped` where every job skipped, else `success`; the blob host's
//! refusal of `Authorization`; and a job's logs while it runs (a `404` here).
//!
//! What it leaves out: workflow dispatch and cancel, a job's own rerun, run attempts' own paths
//! (`runs/{id}/attempts/{n}`), the repo-wide `actions/artifacts` list, deployments, pending
//! deployments and environments, and a status history (a rerun sets a status back to `pending`
//! in place; GitHub keeps every status posted). Each is an unknown row until a test asks for it.

use std::collections::BTreeSet;
use std::io::Write as _;
use std::time::Duration;

use serde_json::{Value, json};

use super::model::{API, HTML, REPO_ID, Repo, State as ItemState, stamp, user};
use super::{Req, answer, error, git, not_found};
use crate::{Change, FakeForge, RefEvent, Reply, receive};

pub(crate) mod rollup;
#[cfg(test)]
mod tests;

/// The host GitHub's `302` sends a client to for a log or an artifact: its blob store.
pub const LOG_HOST: &str = "productionresultssa0.blob.core.windows.net";
/// The path on [`LOG_HOST`] under which the fake keeps its blobs.
const BLOBS: &str = "actions-results/";

/// GitHub Actions' app, which every check run and suite here belongs to.
pub(crate) const APP_ID: u64 = 15_368;
/// The bot GitHub Actions commits as.
pub(crate) const BOT: &str = "github-actions[bot]";
pub(crate) const BOT_EMAIL: &str = "41898282+github-actions[bot]@users.noreply.github.com";

const RUN: &str = "actions/workflow-runs#get-a-workflow-run";
const RUN_LOGS: &str = "actions/workflow-runs#download-workflow-run-logs";
const RERUN: &str = "actions/workflow-runs#re-run-a-workflow";
const RERUN_FAILED: &str = "actions/workflow-runs#re-run-failed-jobs-from-a-workflow-run";
const JOBS: &str = "actions/workflow-jobs#list-jobs-for-a-workflow-run";
const JOB: &str = "actions/workflow-jobs#get-a-job-for-a-workflow-run";
const JOB_LOGS: &str = "actions/workflow-jobs#download-job-logs-for-a-workflow-run";
const WORKFLOW: &str = "actions/workflows#get-a-workflow";
const ARTIFACTS: &str = "actions/artifacts#list-workflow-run-artifacts";
const ARTIFACT: &str = "actions/artifacts#get-an-artifact";
const ARTIFACT_ZIP: &str = "actions/artifacts#download-an-artifact";
const CHECK_RUNS: &str = "checks/runs#list-check-runs-for-a-git-reference";
const CHECK_RUN: &str = "checks/runs#get-a-check-run";
const ANNOTATIONS: &str = "checks/runs#list-check-run-annotations";
const CHECK_SUITES: &str = "checks/suites#list-check-suites-for-a-git-reference";
const CHECK_SUITE: &str = "checks/suites#get-a-check-suite";
const STATUS: &str = "commits/statuses#get-the-combined-status-for-a-specific-reference";
const STATUSES: &str = "commits/statuses#list-commit-statuses-for-a-reference";

/// How a job, a check run or a run finished.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Conclusion {
    Success,
    Failure,
    Cancelled,
    TimedOut,
    Skipped,
    Neutral,
}

impl Conclusion {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Success => "success",
            Self::Failure => "failure",
            Self::Cancelled => "cancelled",
            Self::TimedOut => "timed_out",
            Self::Skipped => "skipped",
            Self::Neutral => "neutral",
        }
    }

    /// Whether `rerun-failed-jobs` runs a job that ended so again.
    fn failed(self) -> bool {
        matches!(self, Self::Failure | Self::Cancelled | Self::TimedOut)
    }
}

/// One annotation a job's check run carries once it has finished.
#[derive(Debug, Clone)]
struct Annotation {
    path: String,
    line: u64,
    level: String,
    message: String,
}

/// **A job of a [`Plan`]**: its name, its steps, how it ends in each attempt, how long it runs,
/// its log and its annotations.
#[derive(Debug, Clone)]
pub struct Job {
    name: String,
    steps: Vec<String>,
    outcomes: Vec<Conclusion>,
    takes: Duration,
    log: Vec<u8>,
    annotations: Vec<Annotation>,
}

impl Job {
    /// A job `name` that ends with `outcome`, runs for a minute, and has one step, `Run`.
    #[must_use]
    pub fn new(name: &str, outcome: Conclusion) -> Self {
        Self {
            name: name.to_owned(),
            steps: Vec::new(),
            outcomes: vec![outcome],
            takes: Duration::from_secs(60),
            log: Vec::new(),
            annotations: Vec::new(),
        }
    }

    /// A step named `name`, after those before it. GitHub's own `Set up job` and `Complete job`
    /// come first and last without being named.
    #[must_use]
    pub fn step(mut self, name: &str) -> Self {
        self.steps.push(name.to_owned());
        self
    }

    /// How the job ends in its next attempt (a rerun); the last one named repeats.
    #[must_use]
    pub fn then(mut self, outcome: Conclusion) -> Self {
        self.outcomes.push(outcome);
        self
    }

    /// How long the job runs once it has left the queue.
    #[must_use]
    pub fn takes(mut self, time: Duration) -> Self {
        self.takes = time;
        self
    }

    /// The job's log, as its `logs` serve it once it has finished. In the run's log zip it is
    /// the failing step's (the last named, where the job failed), else the last step's.
    #[must_use]
    pub fn log(mut self, bytes: impl Into<Vec<u8>>) -> Self {
        self.log = bytes.into();
        self
    }

    /// An annotation of `level` (`notice`, `warning` or `failure`) at `path:line`.
    #[must_use]
    pub fn annotation(mut self, path: &str, line: u64, level: &str, message: &str) -> Self {
        self.annotations.push(Annotation {
            path: path.to_owned(),
            line,
            level: level.to_owned(),
            message: message.to_owned(),
        });
        self
    }

    /// The steps as GitHub lists them: `Set up job`, the job's own (or `Run`), `Complete job`.
    fn all_steps(&self) -> Vec<&str> {
        let mut steps = vec!["Set up job"];
        if self.steps.is_empty() {
            steps.push("Run");
        } else {
            steps.extend(self.steps.iter().map(String::as_str));
        }
        steps.push("Complete job");
        steps
    }
}

/// **What CI does for a push** ([`crate::Ci::on_push`]): one workflow run of `workflow`, its jobs
/// running side by side once the run has been queued for [`Self::queued_for`], the commit
/// statuses it posts, and the artifacts it uploads.
#[derive(Debug, Clone)]
pub struct Plan {
    workflow: String,
    queued: Duration,
    jobs: Vec<Job>,
    statuses: Vec<String>,
    artifacts: Vec<(String, Files)>,
    /// The event a push runs it as: `push`, or `merge_group`.
    event: &'static str,
}

/// The files of a zip: each path, and its bytes.
type Files = Vec<(String, Vec<u8>)>;

impl Plan {
    /// A run of the workflow named `workflow`, queued for ten seconds, with no job yet.
    #[must_use]
    pub fn new(workflow: &str) -> Self {
        Self {
            workflow: workflow.to_owned(),
            queued: Duration::from_secs(10),
            jobs: Vec::new(),
            statuses: Vec::new(),
            artifacts: Vec::new(),
            event: "push",
        }
    }

    #[must_use]
    pub fn job(mut self, job: Job) -> Self {
        self.jobs.push(job);
        self
    }

    /// Runs as a `merge_group` event, as a workflow `on: merge_group` runs on the merge queue's
    /// groups, in place of `push` (the default). The plan's pattern still says which branches
    /// it runs on: `gh-readonly-queue/*` for the queue's.
    #[must_use]
    pub fn merge_group(mut self) -> Self {
        self.event = "merge_group";
        self
    }

    /// How long the run waits in the queue, once it is seen, before its jobs start.
    #[must_use]
    pub fn queued_for(mut self, time: Duration) -> Self {
        self.queued = time;
        self
    }

    /// A commit status of `context` the run posts: `pending` while it runs, then `success` or
    /// `failure` as it ends.
    #[must_use]
    pub fn status(mut self, context: &str) -> Self {
        self.statuses.push(context.to_owned());
        self
    }

    /// An artifact `name` of `files` (path and bytes), uploaded once the run has finished.
    #[must_use]
    pub fn artifact(mut self, name: &str, files: &[(&str, &[u8])]) -> Self {
        self.artifacts.push((
            name.to_owned(),
            files
                .iter()
                .map(|(p, b)| ((*p).to_owned(), b.to_vec()))
                .collect(),
        ));
        self
    }
}

/// **A test's hold on the fake's CI** ([`FakeForge::ci`]).
pub struct Ci<'a>(&'a FakeForge);

impl Ci<'_> {
    /// Runs `plan` on each push from now on to a branch `pattern` names (`main`, or `task/*` for
    /// every branch under `task/`): one run per push, per plan that names it.
    pub fn on_push(&self, pattern: &str, plan: Plan) {
        let mut model = self.0.model();
        if !model.ci.workflows.contains(&plan.workflow) {
            model.ci.workflows.push(plan.workflow.clone());
        }
        model.ci.plans.push((pattern.to_owned(), plan));
    }
}

/// Where a job is on the clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Phase {
    Queued,
    Running,
    Done(Conclusion),
}

/// What a merge group's checks say ([`State::group_checks`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Checks {
    Waiting,
    Green,
    Red,
}

/// What the model keeps of CI.
#[derive(Default)]
pub(crate) struct State {
    plans: Vec<(String, Plan)>,
    /// Each workflow a plan named, in the order first named: its id is [`workflow_id`].
    workflows: Vec<String>,
    runs: Vec<Run>,
    /// Ids of runs, jobs (and their check runs), suites, statuses and artifacts, from one
    /// counter, as GitHub's never repeat.
    next_id: u64,
}

impl State {
    fn id(&mut self) -> u64 {
        self.next_id += 1;
        45_770_000_000 + self.next_id
    }
}

/// One workflow run on a head sha.
pub(crate) struct Run {
    id: u64,
    number: u64,
    workflow: usize,
    plan: Plan,
    sha: String,
    branch: String,
    event: &'static str,
    created: Duration,
    /// Held for approval: a bot's commit triggered it.
    held: bool,
    attempts: Vec<Attempt>,
    suite: u64,
    statuses: Vec<u64>,
    artifacts: Vec<u64>,
    /// The head commit as REST's `commits/{sha}` renders it.
    commit: Value,
}

pub(crate) struct Attempt {
    at: Duration,
    jobs: Vec<JobRun>,
}

/// One job of one attempt.
#[derive(Clone)]
pub(crate) struct JobRun {
    id: u64,
    /// Its index in the plan's jobs.
    job: usize,
    at: Duration,
    outcome: Conclusion,
    /// Carried over from the attempt before by `rerun-failed-jobs`, as it finished there.
    carried: bool,
}

/// The id of the `n`-th workflow a plan named.
fn workflow_id(n: usize) -> u64 {
    161_335 + n as u64
}

/// The file a workflow named `name` is read from.
fn workflow_path(name: &str) -> String {
    let slug: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    format!(".github/workflows/{slug}.yml")
}

impl Run {
    /// A run is seen only once the clock has moved past the push that scheduled it.
    fn seen(&self, now: Duration) -> bool {
        now > self.created
    }

    fn latest(&self) -> &Attempt {
        self.attempts.last().expect("a run has an attempt")
    }

    fn job(&self, j: &JobRun) -> &Job {
        &self.plan.jobs[j.job]
    }

    fn phase(&self, j: &JobRun, now: Duration) -> Phase {
        if j.carried {
            return Phase::Done(j.outcome);
        }
        let elapsed = now.saturating_sub(j.at);
        if elapsed == Duration::ZERO || elapsed < self.plan.queued {
            Phase::Queued
        } else if elapsed < self.plan.queued + self.job(j).takes {
            Phase::Running
        } else {
            Phase::Done(j.outcome)
        }
    }

    /// When job `j` started, as its job and its check run both say: the moment it left the
    /// queue, or its scheduling while it is still queued.
    fn started(&self, j: &JobRun, now: Duration) -> Duration {
        if self.phase(j, now) == Phase::Queued {
            j.at
        } else {
            j.at + self.plan.queued
        }
    }

    /// The run's `status` and `conclusion` now.
    fn state(&self, now: Duration) -> (&'static str, Option<&'static str>) {
        if self.held {
            return ("completed", Some("action_required"));
        }
        let phases: Vec<Phase> = self
            .latest()
            .jobs
            .iter()
            .map(|j| self.phase(j, now))
            .collect();
        let ended: Vec<Conclusion> = phases
            .iter()
            .filter_map(|p| match p {
                Phase::Done(c) => Some(*c),
                _ => None,
            })
            .collect();
        if ended.len() == phases.len() {
            let conclusion = [
                Conclusion::Failure,
                Conclusion::TimedOut,
                Conclusion::Cancelled,
            ]
            .into_iter()
            .find(|c| ended.contains(c))
            .or_else(|| {
                (!ended.is_empty() && ended.iter().all(|c| *c == Conclusion::Skipped))
                    .then_some(Conclusion::Skipped)
            })
            .unwrap_or(Conclusion::Success);
            return ("completed", Some(conclusion.as_str()));
        }
        if phases.iter().all(|p| *p == Phase::Queued) {
            ("queued", None)
        } else {
            ("in_progress", None)
        }
    }

    fn completed(&self, now: Duration) -> bool {
        self.state(now).0 == "completed"
    }

    /// When the run last changed, as far as the clock has come.
    fn updated(&self, now: Duration) -> Duration {
        let attempt = self.latest();
        let mut at = attempt.at;
        for j in &attempt.jobs {
            at = at.max(match self.phase(j, now) {
                Phase::Queued => j.at,
                Phase::Running => j.at + self.plan.queued,
                Phase::Done(_) if j.carried => j.at,
                Phase::Done(_) => j.at + self.plan.queued + self.job(j).takes,
            });
        }
        at.max(self.created)
    }

    /// The commit status of each context the plan names: `pending` until the run has
    /// finished, then `success` or `failure`.
    fn status_state(&self, now: Duration) -> &'static str {
        match self.state(now) {
            ("completed", Some("success" | "skipped" | "neutral")) => "success",
            ("completed", _) => "failure",
            _ => "pending",
        }
    }

    fn job_run(&self, id: u64) -> Option<(usize, &JobRun)> {
        // A job carried into a later attempt is the attempt's that ran it: the first to hold it.
        self.attempts
            .iter()
            .enumerate()
            .find_map(|(n, a)| a.jobs.iter().find(|j| j.id == id).map(|j| (n + 1, j)))
    }
}

impl State {
    /// Starts a run of `plan` on `sha` of `branch`, with ids for everything it will show.
    #[allow(clippy::too_many_arguments, reason = "one scheduling of one run")]
    fn start(
        &mut self,
        plan: Plan,
        branch: &str,
        sha: &str,
        event: &'static str,
        held: bool,
        now: Duration,
        commit: Value,
    ) {
        let workflow = self
            .workflows
            .iter()
            .position(|w| *w == plan.workflow)
            .expect("a plan's workflow is named");
        let number = self.runs.iter().filter(|r| r.workflow == workflow).count() as u64 + 1;
        let id = self.id();
        let suite = self.id();
        let jobs = if held {
            Vec::new()
        } else {
            (0..plan.jobs.len())
                .map(|job| JobRun {
                    id: self.id(),
                    job,
                    at: now,
                    outcome: plan.jobs[job].outcomes[0],
                    carried: false,
                })
                .collect()
        };
        let statuses = if held {
            Vec::new()
        } else {
            plan.statuses.iter().map(|_| self.id()).collect()
        };
        let artifacts = if held {
            Vec::new()
        } else {
            plan.artifacts.iter().map(|_| self.id()).collect()
        };
        self.runs.push(Run {
            id,
            number,
            workflow,
            plan,
            sha: sha.to_owned(),
            branch: branch.to_owned(),
            event,
            created: now,
            held,
            attempts: vec![Attempt { at: now, jobs }],
            suite,
            statuses,
            artifacts,
            commit,
        });
    }

    fn run(&self, id: u64) -> Option<&Run> {
        self.runs.iter().find(|r| r.id == id)
    }

    /// The run and attempt holding job (or check run) `id`.
    fn job(&self, id: u64) -> Option<(&Run, usize, &JobRun)> {
        self.runs
            .iter()
            .find_map(|r| r.job_run(id).map(|(n, j)| (r, n, j)))
    }

    /// **What the checks on `sha` say now**, as a merge group reads them: every run on it must be
    /// seen and completed, and none may have failed. A sha no run was scheduled for has no check
    /// to wait on, as GitHub merges a group whose branch has none.
    pub(crate) fn group_checks(&self, sha: &str, now: Duration) -> Checks {
        let mut checks = Checks::Green;
        for run in self.runs.iter().filter(|r| r.sha == sha) {
            if !run.seen(now) {
                return Checks::Waiting;
            }
            match run.state(now) {
                ("completed", Some("action_required")) | ("queued" | "in_progress", _) => {
                    checks = Checks::Waiting;
                }
                ("completed", Some("failure" | "timed_out" | "cancelled")) => {
                    return Checks::Red;
                }
                _ => {}
            }
        }
        checks
    }

    /// The runs seen now on `sha`, oldest first.
    fn on(&self, sha: &str, now: Duration) -> impl Iterator<Item = &Run> {
        let sha = sha.to_owned();
        self.runs
            .iter()
            .filter(move |r| r.sha == sha && r.seen(now))
    }

    /// Reruns run `id`: every job, or only those that failed. GitHub's refusals of a run still
    /// going or with nothing failed are unverified (A7c).
    fn rerun(&mut self, id: u64, failed_only: bool, now: Duration) -> Result<(), &'static str> {
        let index = self
            .runs
            .iter()
            .position(|r| r.id == id && r.seen(now))
            .ok_or("missing")?;
        let run = &self.runs[index];
        if run.held {
            return Err("This workflow run is waiting for approval");
        }
        if !run.completed(now) {
            return Err("This workflow is already running");
        }
        let latest = run.latest().jobs.clone();
        if failed_only && !latest.iter().any(|j| j.outcome.failed()) {
            return Err("This workflow run has no failed jobs to re-run");
        }
        let mut jobs = Vec::new();
        for j in latest {
            if failed_only && !j.outcome.failed() {
                jobs.push(JobRun { carried: true, ..j });
                continue;
            }
            let run = &self.runs[index];
            let tries = run
                .attempts
                .iter()
                .flat_map(|a| &a.jobs)
                .filter(|o| o.job == j.job && !o.carried)
                .count();
            let outcomes = &run.plan.jobs[j.job].outcomes;
            let outcome = outcomes[tries.min(outcomes.len() - 1)];
            jobs.push(JobRun {
                id: self.id(),
                job: j.job,
                at: now,
                outcome,
                carried: false,
            });
        }
        self.runs[index].attempts.push(Attempt { at: now, jobs });
        Ok(())
    }
}

/// The name a file of the run's log zip goes by: GitHub's, with `/` taken out.
fn log_name(name: &str) -> String {
    name.replace(['/', ':'], "")
}

/// `files` as a zip, each stored as it is, with one fixed time, so the same files are always
/// the same bytes.
fn zip_of(files: &Files) -> Vec<u8> {
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Stored)
        .last_modified_time(zip::DateTime::default())
        .unix_permissions(0o644);
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (path, bytes) in files {
        writer
            .start_file(path.as_str(), options)
            .expect("a zip entry");
        writer.write_all(bytes).expect("a zip entry's bytes");
    }
    writer.finish().expect("a zip").into_inner()
}

/// Renders the model as GitHub's REST does, at one time on the clock.
pub(crate) struct View<'a> {
    pub(crate) ci: &'a State,
    /// The pull requests, which a run, its check runs and its suite name where they match it.
    pub(crate) github: &'a Repo,
    pub(crate) now: Duration,
}

impl View<'_> {
    fn repo() -> Value {
        json!({
            "id": REPO_ID,
            "node_id": "R_41",
            "name": "app",
            "full_name": "acme/app",
            "private": false,
            "owner": {"login": "acme", "id": 2, "type": "Organization"},
            "html_url": HTML,
            "url": API,
        })
    }

    fn app() -> Value {
        json!({
            "id": APP_ID,
            "slug": "github-actions",
            "node_id": "MDM6QXBwMTUzNjg=",
            "name": "GitHub Actions",
            "owner": {"login": "github", "id": 9_919, "type": "Organization"},
        })
    }

    fn head_commit(run: &Run) -> Value {
        let c = &run.commit["commit"];
        json!({
            "id": run.sha,
            "tree_id": c["tree"]["sha"],
            "message": c["message"],
            "timestamp": c["committer"]["date"],
            "author": {"name": c["author"]["name"], "email": c["author"]["email"]},
            "committer": {"name": c["committer"]["name"], "email": c["committer"]["email"]},
        })
    }

    /// The numbers of the open pull requests in `acme/app` whose head is `run`'s branch at
    /// `run`'s sha, as GitHub fills a run's, a check run's and a suite's `pull_requests`: a
    /// pull request whose head has moved on no longer names the run.
    pub(crate) fn pulls_of(&self, run: &Run) -> Vec<u64> {
        self.github
            .items
            .values()
            .filter(|i| i.state == ItemState::Open)
            .filter(|i| {
                i.pull
                    .as_ref()
                    .is_some_and(|p| p.head == run.branch && p.head_sha == run.sha)
            })
            .map(|i| i.number)
            .collect()
    }

    /// `pull_requests` of `run`, in GitHub's short form: each one's number, and its head and
    /// base as `ref`, `sha` and `repo`. The base's sha is its tip when the pull request was
    /// last noted (at each push).
    fn pull_requests(&self, run: &Run) -> Vec<Value> {
        let repo = json!({"id": REPO_ID, "url": API, "name": "app"});
        self.pulls_of(run)
            .into_iter()
            .filter_map(|n| {
                let pull = self.github.items.get(&n)?.pull.as_ref()?;
                Some(json!({
                    "url": format!("{API}/pulls/{n}"),
                    "id": 8_000 + n,
                    "number": n,
                    "head": {"ref": pull.head, "sha": pull.head_sha, "repo": repo},
                    "base": {"ref": pull.base, "sha": pull.mergeable.pair.0, "repo": repo},
                }))
            })
            .collect()
    }

    pub(crate) fn run_json(&self, run: &Run) -> Value {
        let (status, conclusion) = run.state(self.now);
        let id = run.id;
        let title = run.commit["commit"]["message"]
            .as_str()
            .unwrap_or_default()
            .lines()
            .next()
            .unwrap_or_default()
            .to_owned();
        let runs = format!("{API}/actions/runs/{id}");
        json!({
            "id": id,
            "name": run.plan.workflow,
            "node_id": format!("WFR_{id}"),
            "head_branch": run.branch,
            "head_sha": run.sha,
            "path": workflow_path(&run.plan.workflow),
            "display_title": title,
            "run_number": run.number,
            "event": run.event,
            "status": status,
            "conclusion": conclusion,
            "workflow_id": workflow_id(run.workflow),
            "check_suite_id": run.suite,
            "check_suite_node_id": format!("CS_{}", run.suite),
            "url": runs,
            "html_url": format!("{HTML}/actions/runs/{id}"),
            "pull_requests": self.pull_requests(run),
            "created_at": stamp(run.created),
            "updated_at": stamp(run.updated(self.now)),
            "actor": actor(run),
            "triggering_actor": actor(run),
            "run_attempt": run.attempts.len(),
            "run_started_at": stamp(run.latest().at),
            "jobs_url": format!("{runs}/jobs"),
            "logs_url": format!("{runs}/logs"),
            "check_suite_url": format!("{API}/check-suites/{}", run.suite),
            "artifacts_url": format!("{runs}/artifacts"),
            "cancel_url": format!("{runs}/cancel"),
            "rerun_url": format!("{runs}/rerun"),
            "previous_attempt_url": (run.attempts.len() > 1)
                .then(|| format!("{runs}/attempts/{}", run.attempts.len() - 1)),
            "workflow_url": format!("{API}/actions/workflows/{}", workflow_id(run.workflow)),
            "head_commit": Self::head_commit(run),
            "repository": Self::repo(),
            "head_repository": Self::repo(),
        })
    }

    /// A job's steps now: none while it is queued; the first done and the next going while it
    /// runs; and, once it has finished, each step's end: the failing step (the last of its own)
    /// ends as the job did, the steps after it are skipped, and `Complete job` succeeds.
    fn steps(&self, run: &Run, j: &JobRun) -> Vec<Value> {
        let job = run.job(j);
        let names = job.all_steps();
        let phase = run.phase(j, self.now);
        let started = stamp(j.at + run.plan.queued);
        let done = stamp(j.at + run.plan.queued + job.takes);
        let last_own = names.len() - 2;
        names
            .iter()
            .enumerate()
            .filter_map(|(i, name)| {
                let (status, conclusion) = match phase {
                    Phase::Queued => return None,
                    Phase::Running => match i {
                        0 => ("completed", Some("success")),
                        1 => ("in_progress", None),
                        _ => ("queued", None),
                    },
                    Phase::Done(c) if c.failed() || c == Conclusion::Skipped => {
                        let end = if i < last_own || i == names.len() - 1 {
                            "success"
                        } else if i == last_own {
                            c.as_str()
                        } else {
                            "skipped"
                        };
                        ("completed", Some(end))
                    }
                    Phase::Done(_) => ("completed", Some("success")),
                };
                Some(json!({
                    "name": name,
                    "status": status,
                    "conclusion": conclusion,
                    "number": i + 1,
                    "started_at": (status != "queued").then(|| started.clone()),
                    "completed_at": (status == "completed").then(|| done.clone()),
                }))
            })
            .collect()
    }

    pub(crate) fn job_json(&self, run: &Run, attempt: usize, j: &JobRun) -> Value {
        let job = run.job(j);
        let phase = run.phase(j, self.now);
        let (status, conclusion) = match phase {
            Phase::Queued => ("queued", None),
            Phase::Running => ("in_progress", None),
            Phase::Done(c) => ("completed", Some(c.as_str())),
        };
        let id = j.id;
        json!({
            "id": id,
            "run_id": run.id,
            "run_url": format!("{API}/actions/runs/{}", run.id),
            "run_attempt": attempt,
            "node_id": format!("CR_{id}"),
            "head_sha": run.sha,
            "head_branch": run.branch,
            "url": format!("{API}/actions/jobs/{id}"),
            "html_url": format!("{HTML}/actions/runs/{}/job/{id}", run.id),
            "status": status,
            "conclusion": conclusion,
            "created_at": stamp(j.at),
            "started_at": stamp(run.started(j, self.now)),
            "completed_at": matches!(phase, Phase::Done(_))
                .then(|| stamp(j.at + run.plan.queued + job.takes)),
            "name": job.name,
            "steps": self.steps(run, j),
            "check_run_url": format!("{API}/check-runs/{id}"),
            "labels": ["ubuntu-latest"],
            "runner_id": (phase != Phase::Queued).then_some(1),
            "runner_name": (phase != Phase::Queued).then_some("GitHub Actions 1"),
            "runner_group_id": (phase != Phase::Queued).then_some(2),
            "runner_group_name": (phase != Phase::Queued).then_some("GitHub Actions"),
            "workflow_name": run.plan.workflow,
        })
    }

    pub(crate) fn check_run_json(&self, run: &Run, j: &JobRun) -> Value {
        let job = run.job(j);
        let phase = run.phase(j, self.now);
        let (status, conclusion) = match phase {
            Phase::Queued => ("queued", None),
            Phase::Running => ("in_progress", None),
            Phase::Done(c) => ("completed", Some(c.as_str())),
        };
        let id = j.id;
        let done = matches!(phase, Phase::Done(_));
        json!({
            "id": id,
            "node_id": format!("CR_{id}"),
            "head_sha": run.sha,
            "external_id": format!("{}-{}", run.id, j.job),
            "url": format!("{API}/check-runs/{id}"),
            "html_url": format!("{HTML}/actions/runs/{}/job/{id}", run.id),
            "details_url": format!("{HTML}/actions/runs/{}/job/{id}", run.id),
            "status": status,
            "conclusion": conclusion,
            "started_at": stamp(run.started(j, self.now)),
            "completed_at": done.then(|| stamp(j.at + run.plan.queued + job.takes)),
            "output": {
                "title": done.then(|| job.name.clone()),
                "summary": done.then(|| format!("{} {}", job.name, conclusion.unwrap_or_default())),
                "text": Value::Null,
                "annotations_count": if done { job.annotations.len() } else { 0 },
                "annotations_url": format!("{API}/check-runs/{id}/annotations"),
            },
            "name": job.name,
            "check_suite": {"id": run.suite},
            "app": Self::app(),
            "pull_requests": self.pull_requests(run),
        })
    }

    fn annotations_json(run: &Run, j: &JobRun) -> Vec<Value> {
        let blob = run.sha.clone();
        run.job(j)
            .annotations
            .iter()
            .map(|a| {
                json!({
                    "path": a.path,
                    "blob_href": format!("{HTML}/blob/{blob}/{}", a.path),
                    "start_line": a.line,
                    "end_line": a.line,
                    "start_column": Value::Null,
                    "end_column": Value::Null,
                    "annotation_level": a.level,
                    "title": Value::Null,
                    "message": a.message,
                    "raw_details": Value::Null,
                })
            })
            .collect()
    }

    pub(crate) fn suite_json(&self, run: &Run) -> Value {
        let (status, conclusion) = run.state(self.now);
        json!({
            "id": run.suite,
            "node_id": format!("CS_{}", run.suite),
            "head_branch": run.branch,
            "head_sha": run.sha,
            "status": status,
            "conclusion": conclusion,
            "url": format!("{API}/check-suites/{}", run.suite),
            "before": Value::Null,
            "after": run.sha,
            "pull_requests": self.pull_requests(run),
            "app": Self::app(),
            "created_at": stamp(run.created),
            "updated_at": stamp(run.updated(self.now)),
            "rerequestable": true,
            "runs_rerequestable": true,
            "latest_check_runs_count": run.latest().jobs.len(),
            "check_runs_url": format!("{API}/check-suites/{}/check-runs", run.suite),
            "head_commit": Self::head_commit(run),
            "repository": Self::repo(),
        })
    }

    pub(crate) fn status_json(&self, run: &Run, n: usize) -> Value {
        let id = run.statuses[n];
        let state = run.status_state(self.now);
        let description = match state {
            "pending" => "Waiting for status to be reported",
            "success" => "The check passed",
            _ => "The check failed",
        };
        json!({
            "url": format!("{API}/statuses/{}", run.sha),
            "avatar_url": "https://avatars.githubusercontent.com/in/15368?v=4",
            "id": id,
            "node_id": format!("SC_{id}"),
            "state": state,
            "description": description,
            "target_url": format!("{HTML}/actions/runs/{}", run.id),
            "context": run.plan.statuses[n],
            "created_at": stamp(run.created),
            "updated_at": stamp(run.updated(self.now)),
            "creator": user(),
        })
    }

    fn artifact_json(&self, run: &Run, n: usize) -> Value {
        let id = run.artifacts[n];
        let (name, files) = &run.plan.artifacts[n];
        let size = zip_of(files).len();
        let at = stamp(run.updated(self.now));
        json!({
            "id": id,
            "node_id": format!("MDg6QXJ0aWZhY3Q{id}"),
            "name": name,
            "size_in_bytes": size,
            "url": format!("{API}/actions/artifacts/{id}"),
            "archive_download_url": format!("{API}/actions/artifacts/{id}/zip"),
            "expired": false,
            "digest": Value::Null,
            "created_at": at,
            "updated_at": at,
            "expires_at": stamp(run.updated(self.now) + Duration::from_secs(90 * 86_400)),
            "workflow_run": {
                "id": run.id,
                "repository_id": REPO_ID,
                "head_repository_id": REPO_ID,
                "head_branch": run.branch,
                "head_sha": run.sha,
            },
        })
    }

    /// The latest check run of each job of each run seen on `sha`, or every one where `all`.
    pub(crate) fn check_runs(&self, sha: &str, all: bool) -> Vec<(&Run, &JobRun)> {
        let mut out = Vec::new();
        for run in self.ci.on(sha, self.now) {
            if all {
                let mut seen = BTreeSet::new();
                for j in run.attempts.iter().flat_map(|a| &a.jobs) {
                    if seen.insert(j.id) {
                        out.push((run, j));
                    }
                }
            } else {
                out.extend(run.latest().jobs.iter().map(|j| (run, j)));
            }
        }
        // Newest first, as GitHub lists them.
        out.reverse();
        out
    }

    /// Each status seen on `sha`, as `(run, index)`.
    pub(crate) fn statuses(&self, sha: &str) -> Vec<(&Run, usize)> {
        let mut out: Vec<(&Run, usize)> = self
            .ci
            .on(sha, self.now)
            .flat_map(|r| (0..r.statuses.len()).map(move |n| (r, n)))
            .collect();
        out.reverse();
        out
    }

    /// The latest status of each context seen on `sha`, as the combined status and the rollup
    /// count them: the one last updated, the later posted where two were updated at once. In
    /// the order [`Self::statuses`] lists them.
    pub(crate) fn latest_statuses(&self, sha: &str) -> Vec<(&Run, usize)> {
        let all = self.statuses(sha);
        let key = |(r, n): &(&Run, usize)| (r.updated(self.now), r.statuses[*n]);
        all.iter()
            .filter(|s| {
                let context = &s.0.plan.statuses[s.1];
                !all.iter()
                    .any(|o| o.0.plan.statuses[o.1] == *context && key(o) > key(s))
            })
            .copied()
            .collect()
    }

    pub(crate) fn suites(&self, sha: &str) -> Vec<&Run> {
        self.ci.on(sha, self.now).collect()
    }
}

/// The one unescaped ref a path names after `commits/`.
fn unescape_ref(text: &str) -> String {
    super::decode(&text.replace('+', "%2B"))
}

impl FakeForge {
    /// **The fake's CI**, which a test scripts.
    #[must_use]
    pub fn ci(&self) -> Ci<'_> {
        Ci(self)
    }

    /// **A `github-actions[bot]` commit on pull request `pr`'s head** that writes `files` (path
    /// and bytes) over its tree, as GitHub Actions' own push does (`update-baselines`, #7879):
    /// the head branch moves to it, a ref event is kept, and each run a plan schedules on it is
    /// `action_required`. Its sha.
    ///
    /// # Panics
    ///
    /// When `pr` is no pull request with a head branch, or git cannot write the commit.
    pub fn bot_commit(&self, pr: u64, files: &[(&str, &[u8])]) -> String {
        let head = {
            let model = self.model();
            let pull = model
                .github
                .items
                .get(&pr)
                .and_then(|i| i.pull.as_ref())
                .expect("a pull request");
            pull.head.clone()
        };
        let before = self.tips();
        let parent = before.get(&head).expect("the head branch").clone();
        let mut tree = git::resolve(&self.bare, &parent, "tree").expect("the head's tree");
        for (path, bytes) in files {
            let blob = crate::git_in(&self.bare, &["hash-object", "-w", "--stdin"], bytes);
            let parts: Vec<&str> = path.split('/').collect();
            tree = git::with_blob(&self.bare, &tree, &parts, &blob);
        }
        let name = format!("user.name={BOT}");
        let email = format!("user.email={BOT_EMAIL}");
        let sha = crate::git_in(
            &self.bare,
            &[
                "-c",
                &name,
                "-c",
                &email,
                "commit-tree",
                &tree,
                "-p",
                &parent,
                "-m",
                "Update baselines",
            ],
            b"",
        );
        crate::git_ok(
            &self.bare,
            &["update-ref", &format!("refs/heads/{head}"), &sha, &parent],
        );
        let events = receive::events(&before, &self.tips(), self.clock.now());
        self.model().events.extend(events.iter().cloned());
        self.note_pulls();
        self.schedule(&head, &sha, "pull_request", true);
        sha
    }

    /// Schedules the runs a push's `events` start: one per plan naming a branch it made or
    /// moved, on the branch's new tip.
    pub(crate) fn ci_pushed(&self, events: &[RefEvent]) {
        for event in events {
            let tip = match &event.change {
                Change::Created { tip } => tip,
                Change::Moved { to, .. } => to,
                Change::Deleted { .. } => continue,
            };
            self.schedule(&event.branch, tip, "push", false);
        }
    }

    fn schedule(&self, branch: &str, sha: &str, event: &'static str, held: bool) {
        let commit = git::read_commit(&self.bare, sha).unwrap_or(Value::Null);
        let now = self.clock.now();
        let mut model = self.model();
        let plans: Vec<Plan> = model
            .ci
            .plans
            .iter()
            .filter(|(pattern, _)| receive::names(pattern, branch))
            .map(|(_, plan)| plan.clone())
            .collect();
        for plan in plans {
            let event = if event == "push" { plan.event } else { event };
            model
                .ci
                .start(plan, branch, sha, event, held, now, commit.clone());
        }
    }

    /// GitHub's REST for `acme/app`'s CI: `None` for a path it leaves to the rest.
    pub(super) fn ci_rest(&self, req: &Req) -> Option<Reply> {
        let segments: Vec<&str> = req.rest.split('/').collect();
        let number = |s: &str| s.parse::<u64>().ok();
        if req.method == "GET"
            && let Some(rest) = req.rest.strip_prefix("commits/")
            && let Some((name, what)) = rest.rsplit_once('/')
            && ["check-runs", "check-suites", "status", "statuses"].contains(&what)
        {
            return Some(self.by_ref(&unescape_ref(name), what, req));
        }
        Some(match (req.method, segments.as_slice()) {
            ("GET", ["actions", "runs"]) => self.runs(req),
            ("GET", ["actions", "runs", id]) => self.run_get(number(id)?, req),
            ("GET", ["actions", "runs", id, "jobs"]) => self.run_jobs(number(id)?, req),
            ("GET", ["actions", "runs", id, "logs"]) => self.run_logs(number(id)?),
            ("GET", ["actions", "runs", id, "artifacts"]) => self.run_artifacts(number(id)?, req),
            ("POST", ["actions", "runs", id, "rerun"]) => self.rerun(number(id)?, false, req),
            ("POST", ["actions", "runs", id, "rerun-failed-jobs"]) => {
                self.rerun(number(id)?, true, req)
            }
            ("GET", ["actions", "jobs", id]) => self.job_get(number(id)?),
            ("GET", ["actions", "jobs", id, "logs"]) => self.job_logs(number(id)?),
            ("GET", ["actions", "workflows"]) => self.workflows(req),
            ("GET", ["actions", "workflows", id]) => self.workflow_get(id),
            ("GET", ["actions", "artifacts", id]) => self.artifact_get(number(id)?),
            ("GET", ["actions", "artifacts", id, "zip"]) => self.artifact_zip(number(id)?),
            ("GET", ["check-runs", id]) => self.check_run_get(number(id)?),
            ("GET", ["check-runs", id, "annotations"]) => self.annotations(number(id)?, req),
            ("GET", ["check-suites", id]) => self.check_suite_get(number(id)?),
            _ => return None,
        })
    }

    fn view<T>(&self, f: impl FnOnce(&View) -> T) -> T {
        let now = self.clock.now();
        let model = self.model();
        f(&View {
            ci: &model.ci,
            github: &model.github,
            now,
        })
    }

    fn runs(&self, req: &Req) -> Reply {
        let sha = req.query.get("head_sha");
        let branch = req.query.get("branch");
        let event = req
            .query
            .one_of("event", &["push", "pull_request", "merge_group"]);
        let status = req.query.one_of(
            "status",
            &[
                "queued",
                "in_progress",
                "completed",
                "success",
                "failure",
                "cancelled",
                "skipped",
                "timed_out",
                "action_required",
            ],
        );
        let exclude = req
            .query
            .one_of("exclude_pull_requests", &["true", "false"])
            .as_deref()
            == Some("true");
        let runs: Vec<Value> = self.view(|v| {
            v.ci.runs
                .iter()
                .rev()
                .filter(|r| r.seen(v.now))
                .filter(|r| sha.as_ref().is_none_or(|s| *s == r.sha))
                .filter(|r| branch.as_ref().is_none_or(|b| *b == r.branch))
                .filter(|r| event.as_ref().is_none_or(|e| e == r.event))
                .filter(|r| {
                    status.as_ref().is_none_or(|s| {
                        let (st, c) = r.state(v.now);
                        s == st || Some(s.as_str()) == c
                    })
                })
                .map(|r| {
                    let mut json = v.run_json(r);
                    if exclude {
                        json["pull_requests"] = json!([]);
                    }
                    json
                })
                .collect()
        });
        listed(req, "workflow_runs", runs)
    }

    /// `GET actions/runs/{id}`, `exclude_pull_requests=true` leaving its pull requests out, as
    /// on the list (what `gh run view` 2.106 sends).
    fn run_get(&self, id: u64, req: &Req) -> Reply {
        let exclude = req
            .query
            .one_of("exclude_pull_requests", &["true", "false"])
            .as_deref()
            == Some("true");
        self.view(|v| match v.ci.run(id).filter(|r| r.seen(v.now)) {
            Some(run) => {
                let mut json = v.run_json(run);
                if exclude {
                    json["pull_requests"] = json!([]);
                }
                answer(200, &json)
            }
            None => not_found(RUN),
        })
    }

    fn run_jobs(&self, id: u64, req: &Req) -> Reply {
        let all = req.query.one_of("filter", &["latest", "all"]).as_deref() == Some("all");
        let jobs = self.view(|v| {
            let run = v.ci.run(id).filter(|r| r.seen(v.now))?;
            let mut jobs = Vec::new();
            if all {
                let mut seen = BTreeSet::new();
                for (n, attempt) in run.attempts.iter().enumerate().rev() {
                    for j in &attempt.jobs {
                        if seen.insert(j.id) {
                            jobs.push(v.job_json(run, n + 1, j));
                        }
                    }
                }
            } else {
                let n = run.attempts.len();
                jobs.extend(run.latest().jobs.iter().map(|j| {
                    let attempt = if j.carried {
                        run.job_run(j.id).map_or(n, |(a, _)| a)
                    } else {
                        n
                    };
                    v.job_json(run, attempt, j)
                }));
            }
            Some(jobs)
        });
        match jobs {
            Some(jobs) => listed(req, "jobs", jobs),
            None => not_found(JOBS),
        }
    }

    fn rerun(&self, id: u64, failed_only: bool, req: &Req) -> Reply {
        let doc = if failed_only { RERUN_FAILED } else { RERUN };
        // `enable_debug_logging`, the one key GitHub reads here, is not modelled: a body that
        // sets any key is the unknown-path rule's, and reruns nothing.
        let body = match req.json() {
            Ok(body) => body,
            Err(reply) => return reply,
        };
        if let Some(key) = body.as_object().and_then(|o| o.keys().next()) {
            return self.unknown_path(
                "POST",
                &format!("api.github.com/repos/acme/app/{}?{key}", req.rest),
            );
        }
        let now = self.clock.now();
        match self.model().ci.rerun(id, failed_only, now) {
            Ok(()) => answer(201, &json!({})),
            Err("missing") => not_found(doc),
            // Unverified: GitHub's words for a run it will not rerun wait for a capture (A7c).
            Err(message) => error(403, message, doc, None),
        }
    }

    fn job_get(&self, id: u64) -> Reply {
        self.view(|v| match v.ci.job(id).filter(|(r, ..)| r.seen(v.now)) {
            Some((run, n, j)) => answer(200, &v.job_json(run, n, j)),
            None => not_found(JOB),
        })
    }

    /// A finished job's log: a `302` to the blob store. A job still going has none yet
    /// (unverified, A7c).
    fn job_logs(&self, id: u64) -> Reply {
        let done = self.view(|v| {
            v.ci.job(id)
                .filter(|(r, ..)| r.seen(v.now))
                .is_some_and(|(r, _, j)| matches!(r.phase(j, v.now), Phase::Done(_)))
        });
        if done {
            found(&format!("job-logs/{id}.txt"))
        } else {
            not_found(JOB_LOGS)
        }
    }

    fn run_logs(&self, id: u64) -> Reply {
        let done = self.view(|v| {
            v.ci.run(id)
                .is_some_and(|r| r.seen(v.now) && !r.held && r.completed(v.now))
        });
        if done {
            found(&format!("run-logs/{id}.zip"))
        } else {
            not_found(RUN_LOGS)
        }
    }

    fn run_artifacts(&self, id: u64, req: &Req) -> Reply {
        let name = req.query.get("name");
        let artifacts = self.view(|v| {
            let run = v.ci.run(id).filter(|r| r.seen(v.now))?;
            if !run.completed(v.now) {
                return Some(Vec::new());
            }
            Some(
                (0..run.artifacts.len())
                    .filter(|n| {
                        name.as_ref()
                            .is_none_or(|name| *name == run.plan.artifacts[*n].0)
                    })
                    .map(|n| v.artifact_json(run, n))
                    .collect(),
            )
        });
        match artifacts {
            Some(artifacts) => listed(req, "artifacts", artifacts),
            None => not_found(ARTIFACTS),
        }
    }

    /// The run and index of artifact `id`, once its run has finished.
    fn artifact<T>(&self, id: u64, f: impl FnOnce(&View, &Run, usize) -> T) -> Option<T> {
        self.view(|v| {
            let run =
                v.ci.runs
                    .iter()
                    .find(|r| r.artifacts.contains(&id) && r.seen(v.now) && r.completed(v.now))?;
            let n = run.artifacts.iter().position(|a| *a == id)?;
            Some(f(v, run, n))
        })
    }

    fn artifact_get(&self, id: u64) -> Reply {
        self.artifact(id, |v, run, n| answer(200, &v.artifact_json(run, n)))
            .unwrap_or_else(|| not_found(ARTIFACT))
    }

    fn artifact_zip(&self, id: u64) -> Reply {
        self.artifact(id, |_, _, _| found(&format!("artifacts/{id}.zip")))
            .unwrap_or_else(|| not_found(ARTIFACT_ZIP))
    }

    fn workflows(&self, req: &Req) -> Reply {
        let workflows: Vec<Value> = self.view(|v| {
            (0..v.ci.workflows.len())
                .map(|n| workflow_json(v.ci, n))
                .collect()
        });
        listed(req, "workflows", workflows)
    }

    /// A workflow by its id or its file's name, as GitHub reads either.
    fn workflow_get(&self, id: &str) -> Reply {
        self.view(|v| {
            (0..v.ci.workflows.len())
                .find(|n| {
                    id.parse::<u64>().ok() == Some(workflow_id(*n))
                        || workflow_path(&v.ci.workflows[*n]).ends_with(&format!("/{id}"))
                })
                .map_or_else(
                    || not_found(WORKFLOW),
                    |n| answer(200, &workflow_json(v.ci, n)),
                )
        })
    }

    fn check_run_get(&self, id: u64) -> Reply {
        self.view(|v| match v.ci.job(id).filter(|(r, ..)| r.seen(v.now)) {
            Some((run, _, j)) => answer(200, &v.check_run_json(run, j)),
            None => not_found(CHECK_RUN),
        })
    }

    /// A check run's annotations, once it has finished.
    fn annotations(&self, id: u64, req: &Req) -> Reply {
        let list = self.view(|v| {
            let (run, _, j) = v.ci.job(id).filter(|(r, ..)| r.seen(v.now))?;
            Some(if matches!(run.phase(j, v.now), Phase::Done(_)) {
                View::annotations_json(run, j)
            } else {
                Vec::new()
            })
        });
        match list {
            Some(list) => req.page(list),
            None => not_found(ANNOTATIONS),
        }
    }

    fn check_suite_get(&self, id: u64) -> Reply {
        self.view(
            |v| match v.ci.runs.iter().find(|r| r.suite == id && r.seen(v.now)) {
                Some(run) => answer(200, &v.suite_json(run)),
                None => not_found(CHECK_SUITE),
            },
        )
    }

    /// `commits/{ref}/check-runs`, `check-suites`, `status` and `statuses`.
    fn by_ref(&self, name: &str, what: &str, req: &Req) -> Reply {
        let doc = match what {
            "check-runs" => CHECK_RUNS,
            "check-suites" => CHECK_SUITES,
            "status" => STATUS,
            _ => STATUSES,
        };
        let Some(sha) = git::resolve(&self.bare, name, "commit") else {
            // Unverified: GitHub's answer for a ref that names no commit waits for a capture.
            return error(422, &format!("No commit found for SHA: {name}"), doc, None);
        };
        match what {
            "check-runs" => {
                let check_name = req.query.get("check_name");
                let status = req
                    .query
                    .one_of("status", &["queued", "in_progress", "completed"]);
                let all = req.query.one_of("filter", &["latest", "all"]).as_deref() == Some("all");
                let app = req.query.get("app_id");
                if app.as_ref().is_some_and(|a| *a != APP_ID.to_string()) {
                    return listed(req, "check_runs", Vec::new());
                }
                let runs = self.view(|v| {
                    v.check_runs(&sha, all)
                        .into_iter()
                        .map(|(r, j)| v.check_run_json(r, j))
                        .filter(|c| check_name.as_ref().is_none_or(|n| c["name"] == **n))
                        .filter(|c| status.as_ref().is_none_or(|s| c["status"] == **s))
                        .collect()
                });
                listed(req, "check_runs", runs)
            }
            "check-suites" => {
                let check_name = req.query.get("check_name");
                let app = req.query.get("app_id");
                let suites = self.view(|v| {
                    v.suites(&sha)
                        .into_iter()
                        .filter(|_| app.as_ref().is_none_or(|a| *a == APP_ID.to_string()))
                        .filter(|r| {
                            check_name
                                .as_ref()
                                .is_none_or(|n| r.plan.jobs.iter().any(|j| j.name == *n))
                        })
                        .map(|r| v.suite_json(r))
                        .collect()
                });
                listed(req, "check_suites", suites)
            }
            "statuses" => {
                let list = self.view(|v| {
                    v.statuses(&sha)
                        .into_iter()
                        .map(|(r, n)| v.status_json(r, n))
                        .collect()
                });
                req.page(list)
            }
            _ => {
                // The latest of each context, as GitHub combines them; `statuses` lists all.
                let statuses: Vec<Value> = self.view(|v| {
                    v.latest_statuses(&sha)
                        .into_iter()
                        .map(|(r, n)| v.status_json(r, n))
                        .collect()
                });
                let (page, link) = req.slice(statuses.clone());
                let state = combined(&statuses);
                let body = json!({
                    "state": state,
                    "statuses": page,
                    "sha": sha,
                    "total_count": statuses.len(),
                    "repository": View::repo(),
                    "commit_url": format!("{API}/commits/{sha}"),
                    "url": format!("{API}/commits/{sha}/status"),
                });
                let reply = answer(200, &body);
                match link {
                    Some(link) => reply.with_header("Link", &link),
                    None => reply,
                }
            }
        }
    }

    /// **A blob on [`LOG_HOST`]**: a job's log, a run's log zip or an artifact's zip, served
    /// without a credential, as a signed blob URL is. `None` for a path it holds nothing at.
    pub(crate) fn ci_blob(&self, path: &str) -> Option<Reply> {
        let path = path.strip_prefix(BLOBS)?;
        let (kind, file) = path.split_once('/')?;
        let id = |ext: &str| file.strip_suffix(ext)?.parse::<u64>().ok();
        match kind {
            "job-logs" => {
                let id = id(".txt")?;
                let log = self.view(|v| {
                    let (run, _, j) = v.ci.job(id)?;
                    matches!(run.phase(j, v.now), Phase::Done(_)).then(|| run.job(j).log.clone())
                })?;
                Some(Reply::new(200, "text/plain", log))
            }
            "run-logs" => {
                let id = id(".zip")?;
                let zip = self.view(|v| {
                    let run = v.ci.run(id)?;
                    (!run.held && run.completed(v.now)).then(|| zip_of(&run_log_files(run)))
                })?;
                Some(Reply::new(200, "application/zip", zip))
            }
            "artifacts" => {
                let id = id(".zip")?;
                let zip = self.artifact(id, |_, run, n| zip_of(&run.plan.artifacts[n].1))?;
                Some(Reply::new(200, "application/zip", zip))
            }
            _ => None,
        }
    }

    /// **A request to [`LOG_HOST`] that carries `Authorization`**: refused, as Azure refuses a
    /// credential it cannot read beside the URL's own signature, with an XML error body and no
    /// bytes, and an unknown row, since a client should drop the header on the `302`.
    /// Unverified: the status, code and words wait for a capture (A7c).
    pub(crate) fn ci_blob_with_a_credential(&self, path: &str) -> Reply {
        self.unknown
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(format!("GET {path} with Authorization"));
        let body = "<?xml version=\"1.0\" encoding=\"utf-8\"?><Error>\
            <Code>InvalidAuthenticationInfo</Code>\
            <Message>Authentication information is not given in the correct format. \
            Check the value of Authorization header.</Message></Error>";
        Reply::new(400, "application/xml", body.as_bytes().to_vec())
    }
}

/// The files of a run's log zip, as GitHub lays them out: `{n}_{job}.txt` with each job's whole
/// log, and `{job}/{step}_{name}.txt` for each step, the job's log under the step that failed
/// (or the last of its own).
fn run_log_files(run: &Run) -> Files {
    let mut files = Vec::new();
    for (n, j) in run.latest().jobs.iter().enumerate() {
        let job = run.job(j);
        let name = log_name(&job.name);
        files.push((format!("{n}_{name}.txt"), job.log.clone()));
        let steps = job.all_steps();
        let holder = steps.len() - 2;
        for (i, step) in steps.iter().enumerate() {
            let bytes = if i == holder {
                job.log.clone()
            } else {
                Vec::new()
            };
            files.push((format!("{name}/{}_{}.txt", i + 1, log_name(step)), bytes));
        }
    }
    files
}

/// The combined state of `statuses`: `failure` where any failed, `pending` where any is
/// pending or there is none, else `success`.
fn combined(statuses: &[Value]) -> &'static str {
    let states: Vec<&str> = statuses
        .iter()
        .filter_map(|s| s["state"].as_str())
        .collect();
    if states.iter().any(|s| *s == "failure" || *s == "error") {
        "failure"
    } else if states.is_empty() || states.contains(&"pending") {
        "pending"
    } else {
        "success"
    }
}

fn workflow_json(ci: &State, n: usize) -> Value {
    let id = workflow_id(n);
    let path = workflow_path(&ci.workflows[n]);
    json!({
        "id": id,
        "node_id": format!("W_{id}"),
        "name": ci.workflows[n],
        "path": path,
        "state": "active",
        "created_at": stamp(Duration::ZERO),
        "updated_at": stamp(Duration::ZERO),
        "url": format!("{API}/actions/workflows/{id}"),
        "html_url": format!("{HTML}/blob/main/{path}"),
        "badge_url": format!("{HTML}/workflows/{}/badge.svg", ci.workflows[n]),
    })
}

/// Who a run's `actor` and `triggering_actor` are: `github-actions[bot]` for a run its own
/// commit triggered (held), else the user who pushed.
fn actor(run: &Run) -> Value {
    if run.held {
        json!({
            "login": BOT,
            "id": 41_898_282,
            "node_id": "MDM6Qm90NDE4OTgyODI=",
            "type": "Bot",
            "site_admin": false,
            "url": "https://api.github.com/users/github-actions%5Bbot%5D",
            "html_url": "https://github.com/apps/github-actions",
        })
    } else {
        user()
    }
}

/// GitHub's `302` to a blob on [`LOG_HOST`]. Its `Location` carries no signature query: GitHub's
/// names a SAS (`?sv=…&sig=…`), which the fake's blob host neither needs nor reads.
fn found(path: &str) -> Reply {
    Reply::new(302, "text/html; charset=utf-8", Vec::new())
        .with_header("Location", &format!("https://{LOG_HOST}/{BLOBS}{path}"))
}

/// A list under `key` with its `total_count`, paged as `per_page` and `page` ask, with GitHub's
/// `Link` header.
fn listed(req: &Req, key: &str, items: Vec<Value>) -> Reply {
    let total = items.len();
    let (page, link) = req.slice(items);
    let reply = answer(200, &json!({"total_count": total, key: page}));
    match link {
        Some(link) => reply.with_header("Link", &link),
        None => reply,
    }
}
