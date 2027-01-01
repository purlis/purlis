// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! What the model keeps of `group/proj` on gitlab.com (spec-verified-forge §3.2): its merge
//! requests, pipelines, jobs and protected branches, and the JSON GitLab's REST renders them as.
//! Merge requests and pipelines each count their own `iid` (an `iid` is per project and per kind);
//! an `id` is global, as GitLab's are.

use std::collections::BTreeMap;
use std::time::Duration;

use serde_json::{Value, json};

pub(crate) const PROJECT_ID: u64 = 42;
pub(crate) const PATH: &str = "group/proj";
/// The group `group/proj` is in, by id and path.
pub(crate) const GROUP_ID: u64 = 7;
pub(crate) const GROUP: &str = "group";
pub(crate) const WEB: &str = "https://gitlab.com/group/proj";

/// GitLab's role levels.
pub(crate) const NO_ONE: u64 = 0;
pub(crate) const DEVELOPER: u64 = 30;
pub(crate) const MAINTAINER: u64 = 40;

/// The job statuses the fake models, all of them GitLab's. A test that scripts another (a typo,
/// or one of GitLab's the fake has no rollup for, such as `scheduled`) panics rather than
/// reading as a passed job.
pub(crate) const JOB_STATUSES: [&str; 8] = [
    "created", "pending", "running", "success", "failed", "canceled", "skipped", "manual",
];

/// Panics unless `status` is one of [`JOB_STATUSES`].
pub(crate) fn job_status(status: &str) -> String {
    assert!(
        JOB_STATUSES.contains(&status),
        "`{status}` is not a GitLab job status the fake models: {JOB_STATUSES:?}"
    );
    status.to_owned()
}

/// A time on the fake's clock as GitLab writes one: `2026-01-01T00:00:00.000Z`.
pub(crate) fn stamp(at: Duration) -> String {
    let plain = crate::github::model::stamp(at);
    format!("{}.000Z", plain.trim_end_matches('Z'))
}

/// The one user the fake knows: every token is tanuki's.
pub(crate) fn user() -> Value {
    json!({
        "id": 1,
        "username": "tanuki",
        "name": "Tanuki",
        "state": "active",
        "locked": false,
        "avatar_url": Value::Null,
        "web_url": "https://gitlab.com/tanuki",
    })
}

/// The description GitLab gives an access level.
pub(crate) fn level_description(level: u64) -> &'static str {
    match level {
        NO_ONE => "No one",
        DEVELOPER => "Developers + Maintainers",
        MAINTAINER => "Maintainers",
        _ => "Admins",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MrState {
    Opened,
    Closed,
    Merged,
}

impl MrState {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Opened => "opened",
            Self::Closed => "closed",
            Self::Merged => "merged",
        }
    }
}

pub(crate) struct Note {
    pub(crate) id: u64,
    pub(crate) body: String,
    pub(crate) at: Duration,
}

/// A note (a comment) as GitLab renders one, on a merge request or an issue.
pub(crate) fn note_json(note: &Note, noteable_id: u64, noteable_type: &str, iid: u64) -> Value {
    json!({
        "id": note.id,
        "type": Value::Null,
        "body": note.body,
        "attachment": Value::Null,
        "author": user(),
        "created_at": stamp(note.at),
        "updated_at": stamp(note.at),
        "system": false,
        "noteable_id": noteable_id,
        "noteable_type": noteable_type,
        "noteable_iid": iid,
        "project_id": PROJECT_ID,
        "resolvable": false,
        "confidential": false,
        "internal": false,
    })
}

/// **`merge_status`, `checking` until computed**, as GitHub's `mergeable` is null until computed
/// (#8829): the target and source tips it is about, when a read first asked about that pair, and
/// whether it merges cleanly, which a read once the clock has moved past that first read gets.
#[derive(Default)]
pub(crate) struct Check {
    pub(crate) pair: (String, String),
    pub(crate) asked: Option<Duration>,
    pub(crate) clean: Option<bool>,
}

pub(crate) struct Mr {
    pub(crate) iid: u64,
    pub(crate) title: String,
    pub(crate) description: Option<String>,
    pub(crate) source: String,
    pub(crate) target: String,
    pub(crate) state: MrState,
    /// The source's tip as last read: kept when the branch is removed, as GitLab keeps it.
    pub(crate) sha: String,
    pub(crate) labels: Vec<String>,
    pub(crate) created_at: Duration,
    pub(crate) updated_at: Duration,
    pub(crate) closed_at: Option<Duration>,
    pub(crate) merged_at: Option<Duration>,
    pub(crate) merge_commit_sha: Option<String>,
    pub(crate) notes: Vec<Note>,
    pub(crate) approved: bool,
    pub(crate) check: Check,
}

impl Mr {
    pub(crate) fn id(&self) -> u64 {
        1_000 + self.iid
    }

    /// A title GitLab reads as a draft's: `Draft:`, `[Draft]` or `(Draft)` at its start.
    pub(crate) fn draft(&self) -> bool {
        let t = self.title.to_ascii_lowercase();
        t.starts_with("draft:") || t.starts_with("[draft]") || t.starts_with("(draft)")
    }

    /// `merge_status` and `detailed_merge_status`.
    pub(crate) fn statuses(&self) -> (&'static str, &'static str) {
        let merge = match (self.check.asked, self.check.clean) {
            (_, Some(true)) => "can_be_merged",
            (_, Some(false)) => "cannot_be_merged",
            (Some(_), None) => "checking",
            (None, None) => "unchecked",
        };
        let detailed = match (self.state, self.check.clean) {
            (MrState::Closed | MrState::Merged, _) => "not_open",
            (_, Some(false)) => "conflict",
            (_, Some(true)) if self.draft() => "draft_status",
            (_, Some(true)) => "mergeable",
            (_, None) => merge,
        };
        (merge, detailed)
    }

    /// A merge request as GitLab's lists render it.
    pub(crate) fn json(&self) -> Value {
        let (merge_status, detailed) = self.statuses();
        let reference = format!("!{}", self.iid);
        let at = |t: Option<Duration>| t.map_or(Value::Null, |t| json!(stamp(t)));
        let mut json = json!({
            "id": self.id(),
            "iid": self.iid,
            "project_id": PROJECT_ID,
            "title": self.title,
            "description": self.description,
            "state": self.state.as_str(),
            "created_at": stamp(self.created_at),
            "updated_at": stamp(self.updated_at),
            "merged_by": if self.merged_at.is_some() { user() } else { Value::Null },
            "merge_user": if self.merged_at.is_some() { user() } else { Value::Null },
            "merged_at": at(self.merged_at),
            "closed_by": if self.state == MrState::Closed { user() } else { Value::Null },
            "closed_at": at(self.closed_at),
        });
        let middle = json!({
            "target_branch": self.target,
            "source_branch": self.source,
            "user_notes_count": self.notes.len(),
            "upvotes": 0,
            "downvotes": 0,
            "author": user(),
            "assignees": [],
            "assignee": Value::Null,
            "reviewers": [],
            "source_project_id": PROJECT_ID,
            "target_project_id": PROJECT_ID,
            "labels": self.labels,
            "draft": self.draft(),
            "work_in_progress": self.draft(),
            "milestone": Value::Null,
            "merge_when_pipeline_succeeds": false,
            "merge_status": merge_status,
            "detailed_merge_status": detailed,
            "sha": self.sha,
            "merge_commit_sha": self.merge_commit_sha,
            "squash_commit_sha": Value::Null,
            "discussion_locked": Value::Null,
            "should_remove_source_branch": Value::Null,
            "force_remove_source_branch": false,
            "reference": reference,
            "references": {
                "short": reference,
                "relative": reference,
                "full": format!("{PATH}{reference}"),
            },
        });
        let rest = json!({
            "web_url": format!("{WEB}/-/merge_requests/{}", self.iid),
            "time_stats": {
                "time_estimate": 0,
                "total_time_spent": 0,
                "human_time_estimate": Value::Null,
                "human_total_time_spent": Value::Null,
            },
            "squash": false,
            "squash_on_merge": false,
            "task_completion_status": {"count": 0, "completed_count": 0},
            "has_conflicts": self.check.clean == Some(false),
            "blocking_discussions_resolved": true,
            "approvals_before_merge": Value::Null,
        });
        if let Some(object) = json.as_object_mut() {
            for part in [middle, rest] {
                if let Value::Object(part) = part {
                    object.extend(part);
                }
            }
        }
        json
    }

    pub(crate) fn note_json(&self, note: &Note) -> Value {
        note_json(note, self.id(), "MergeRequest", self.iid)
    }

    /// `merge_requests/{iid}/approvals`, as the free tier answers it: none required.
    pub(crate) fn approvals_json(&self) -> Value {
        let approved_by: Vec<Value> = if self.approved {
            vec![json!({"user": user()})]
        } else {
            Vec::new()
        };
        json!({
            "id": self.id(),
            "iid": self.iid,
            "project_id": PROJECT_ID,
            "title": self.title,
            "description": self.description,
            "state": self.state.as_str(),
            "created_at": stamp(self.created_at),
            "updated_at": stamp(self.updated_at),
            "merge_status": self.statuses().0,
            "approved": true,
            "approvals_required": 0,
            "approvals_left": 0,
            "require_password_to_approve": false,
            "approved_by": approved_by,
            "suggested_approvers": [],
            "approvers": [],
            "approver_groups": [],
            "user_has_approved": self.approved,
            "user_can_approve": !self.approved,
            "approval_rules_left": [],
            "has_approval_rules": false,
            "merge_request_approvers_available": false,
            "multiple_approval_rules_available": false,
            "invalid_approvers_rules": [],
        })
    }
}

/// An issue of `group/proj`, numbered by an `iid` of its own kind, apart from the merge
/// requests' and the pipelines'.
pub(crate) struct Issue {
    pub(crate) iid: u64,
    pub(crate) title: String,
    pub(crate) description: Option<String>,
    /// `opened` or `closed`: an issue has no `merged`.
    pub(crate) closed: bool,
    pub(crate) labels: Vec<String>,
    /// Its milestone's `id`, where it has one.
    pub(crate) milestone: Option<u64>,
    /// Whether tanuki, the one user, is assigned.
    pub(crate) assigned: bool,
    pub(crate) created_at: Duration,
    pub(crate) updated_at: Duration,
    pub(crate) closed_at: Option<Duration>,
    pub(crate) notes: Vec<Note>,
}

impl Issue {
    pub(crate) fn id(&self) -> u64 {
        5_000 + self.iid
    }

    pub(crate) fn state(&self) -> &'static str {
        if self.closed { "closed" } else { "opened" }
    }

    /// Closes it now, as tanuki: `false` where it was already closed.
    pub(crate) fn close(&mut self, now: Duration) -> bool {
        if self.closed {
            return false;
        }
        self.closed = true;
        self.closed_at = Some(now);
        self.updated_at = now;
        true
    }

    pub(crate) fn note_json(&self, note: &Note) -> Value {
        note_json(note, self.id(), "Issue", self.iid)
    }
}

/// A label of the project: GitLab keeps a label as a record of its own, which an issue or a
/// merge request names.
pub(crate) struct Label {
    pub(crate) id: u64,
    pub(crate) name: String,
    pub(crate) color: String,
    pub(crate) description: Option<String>,
}

/// The colour GitLab gives a label that an issue's write made with no colour asked. Unverified
/// (A7c): GitLab's `Label::DEFAULT_COLOR`, as this fake's author reads GitLab's source.
pub(crate) const LABEL_COLOR: &str = "#6699cc";

/// A milestone of the project. GitLab's project milestone endpoints name it by `id`; it also
/// counts an `iid` of its own.
pub(crate) struct Milestone {
    pub(crate) id: u64,
    pub(crate) iid: u64,
    pub(crate) title: String,
    pub(crate) description: Option<String>,
    /// `active` or `closed`.
    pub(crate) closed: bool,
    /// `YYYY-MM-DD`, as GitLab takes and writes them.
    pub(crate) due_date: Option<String>,
    pub(crate) start_date: Option<String>,
    pub(crate) created_at: Duration,
    pub(crate) updated_at: Duration,
}

impl Milestone {
    pub(crate) fn json(&self, now: Duration) -> Value {
        // `YYYY-MM-DD` dates compare as text, and the clock's date is its stamp's first ten.
        let today = stamp(now);
        let today = &today[..10];
        json!({
            "id": self.id,
            "iid": self.iid,
            "project_id": PROJECT_ID,
            "title": self.title,
            "description": self.description,
            "state": if self.closed { "closed" } else { "active" },
            "created_at": stamp(self.created_at),
            "updated_at": stamp(self.updated_at),
            "due_date": self.due_date,
            "start_date": self.start_date,
            "expired": self.due_date.as_deref().is_some_and(|d| d < today),
            "web_url": format!("{WEB}/-/milestones/{}", self.iid),
        })
    }
}

pub(crate) struct Pipeline {
    pub(crate) id: u64,
    pub(crate) iid: u64,
    pub(crate) git_ref: String,
    pub(crate) sha: String,
    pub(crate) created_at: Duration,
    pub(crate) updated_at: Duration,
    /// Its jobs' ids, retried ones included, oldest first.
    pub(crate) jobs: Vec<u64>,
}

pub(crate) struct Job {
    pub(crate) id: u64,
    pub(crate) pipeline: u64,
    pub(crate) name: String,
    pub(crate) status: String,
    pub(crate) trace: String,
    /// A `when: manual` job, which `play` starts.
    pub(crate) manual: bool,
    /// `allow_failure`: a manual job's by default, any job's where a test says so. Such a job's
    /// failure does not fail its pipeline.
    pub(crate) allow_failure: bool,
    pub(crate) retried: bool,
    pub(crate) created_at: Duration,
}

impl Job {
    /// Whether `retry` takes it: a job that has finished.
    pub(crate) fn retryable(&self) -> bool {
        matches!(self.status.as_str(), "failed" | "canceled" | "success")
    }
}

/// A protected branch rule: a name or a `*` pattern, and who may push and merge.
pub(crate) struct Protected {
    pub(crate) id: u64,
    pub(crate) name: String,
    pub(crate) push: u64,
    pub(crate) merge: u64,
    pub(crate) allow_force_push: bool,
}

impl Protected {
    pub(crate) fn json(&self) -> Value {
        let level = |id: u64, l: u64| {
            json!([{
                "id": id,
                "access_level": l,
                "access_level_description": level_description(l),
                "user_id": Value::Null,
                "group_id": Value::Null,
            }])
        };
        json!({
            "id": self.id,
            "name": self.name,
            "push_access_levels": level(self.id * 10 + 1, self.push),
            "merge_access_levels": level(self.id * 10 + 2, self.merge),
            "unprotect_access_levels": [],
            "allow_force_push": self.allow_force_push,
            "code_owner_approval_required": false,
        })
    }
}

/// What the model keeps of `group/proj`.
pub(crate) struct Project {
    pub(crate) mrs: BTreeMap<u64, Mr>,
    pub(crate) pipelines: BTreeMap<u64, Pipeline>,
    pub(crate) jobs: BTreeMap<u64, Job>,
    pub(crate) protected: Vec<Protected>,
    /// The protected branch rules `group/proj`'s group sets (`groups/7/protected_branches`,
    /// Premium), which apply to its branches beside the project's own and which the project's
    /// own list leaves out (#10084). None by default.
    pub(crate) group_protected: Vec<Protected>,
    pub(crate) issues: BTreeMap<u64, Issue>,
    pub(crate) labels: Vec<Label>,
    /// By `id`, which GitLab's project milestone endpoints name.
    pub(crate) milestones: BTreeMap<u64, Milestone>,
    /// The user's role in the project.
    pub(crate) access_level: u64,
    /// The project answer's `merge_trains_enabled`: left out where `None`.
    pub(crate) merge_trains: Option<bool>,
    /// Whether the instance says it is the Enterprise Edition.
    pub(crate) enterprise: bool,
    next_pipeline_iid: u64,
    next_id: u64,
}

impl Default for Project {
    fn default() -> Self {
        // A new GitLab project protects its default branch for Maintainers to push and merge.
        Self {
            mrs: BTreeMap::new(),
            pipelines: BTreeMap::new(),
            jobs: BTreeMap::new(),
            protected: vec![Protected {
                id: 1,
                name: "main".to_owned(),
                push: MAINTAINER,
                merge: MAINTAINER,
                allow_force_push: false,
            }],
            group_protected: Vec::new(),
            issues: BTreeMap::new(),
            labels: Vec::new(),
            milestones: BTreeMap::new(),
            access_level: MAINTAINER,
            merge_trains: None,
            enterprise: true,
            next_pipeline_iid: 1,
            next_id: 100,
        }
    }
}

impl Project {
    /// A fresh id for a pipeline, a job, a note or a rule: GitLab's ids are global.
    pub(crate) fn id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    pub(crate) fn next_issue_iid(&self) -> u64 {
        self.issues.keys().next_back().map_or(1, |n| n + 1)
    }

    pub(crate) fn next_milestone_iid(&self) -> u64 {
        self.milestones
            .values()
            .map(|m| m.iid)
            .max()
            .map_or(1, |n| n + 1)
    }

    /// The milestone titled `title`.
    pub(crate) fn milestone_titled(&self, title: &str) -> Option<&Milestone> {
        self.milestones.values().find(|m| m.title == title)
    }

    /// Makes a label for each of `names` the project does not have yet, as GitLab does when an
    /// issue's write names one.
    pub(crate) fn ensure_labels(&mut self, names: &[String]) {
        for name in names {
            if !self.labels.iter().any(|l| l.name == *name) {
                let id = self.id();
                self.labels.push(Label {
                    id,
                    name: name.clone(),
                    color: LABEL_COLOR.to_owned(),
                    description: None,
                });
            }
        }
    }

    /// A label as GitLab's `labels` render it; `with_counts` adds its open and closed issues and
    /// its open merge requests.
    pub(crate) fn label_json(&self, label: &Label, with_counts: bool) -> Value {
        let mut json = json!({
            "id": label.id,
            "name": label.name,
            "color": label.color,
            "text_color": "#FFFFFF",
            "description": label.description,
            "description_html": label.description.as_deref().unwrap_or_default(),
            "subscribed": false,
            "priority": Value::Null,
            "is_project_label": true,
        });
        if with_counts {
            let issues = |closed: bool| {
                self.issues
                    .values()
                    .filter(|i| i.closed == closed && i.labels.contains(&label.name))
                    .count()
            };
            let mrs = self
                .mrs
                .values()
                .filter(|m| m.state == MrState::Opened && m.labels.contains(&label.name))
                .count();
            json["open_issues_count"] = json!(issues(false));
            json["closed_issues_count"] = json!(issues(true));
            json["open_merge_requests_count"] = json!(mrs);
        }
        json
    }

    /// An issue as GitLab's lists render it.
    pub(crate) fn issue_json(&self, issue: &Issue, now: Duration) -> Value {
        let reference = format!("#{}", issue.iid);
        let at = |t: Option<Duration>| t.map_or(Value::Null, |t| json!(stamp(t)));
        let assignees: Vec<Value> = if issue.assigned {
            vec![user()]
        } else {
            Vec::new()
        };
        let milestone = issue
            .milestone
            .and_then(|id| self.milestones.get(&id))
            .map_or(Value::Null, |m| m.json(now));
        let mut json = json!({
            "id": issue.id(),
            "iid": issue.iid,
            "project_id": PROJECT_ID,
            "title": issue.title,
            "description": issue.description,
            "state": issue.state(),
            "created_at": stamp(issue.created_at),
            "updated_at": stamp(issue.updated_at),
            "closed_at": at(issue.closed_at),
            "closed_by": if issue.closed { user() } else { Value::Null },
            "labels": issue.labels,
            "milestone": milestone,
            "assignees": assignees,
            "assignee": assignees.first().cloned().unwrap_or(Value::Null),
            "author": user(),
        });
        let rest = json!({
            "type": "ISSUE",
            "issue_type": "issue",
            "user_notes_count": issue.notes.len(),
            "merge_requests_count": 0,
            "upvotes": 0,
            "downvotes": 0,
            "due_date": Value::Null,
            "confidential": false,
            "discussion_locked": Value::Null,
            "web_url": format!("{WEB}/-/work_items/{}", issue.iid),
            "time_stats": {
                "time_estimate": 0,
                "total_time_spent": 0,
                "human_time_estimate": Value::Null,
                "human_total_time_spent": Value::Null,
            },
            "task_completion_status": {"count": 0, "completed_count": 0},
            "blocking_issues_count": 0,
            "has_tasks": false,
            "references": {
                "short": reference,
                "relative": reference,
                "full": format!("{PATH}{reference}"),
            },
            "severity": "UNKNOWN",
            "moved_to_id": Value::Null,
            "service_desk_reply_to": Value::Null,
        });
        if let (Some(json), Value::Object(rest)) = (json.as_object_mut(), rest) {
            json.extend(rest);
        }
        json
    }

    pub(crate) fn next_mr_iid(&self) -> u64 {
        self.mrs.keys().next_back().map_or(1, |n| n + 1)
    }

    pub(crate) fn next_pipeline_iid(&mut self) -> u64 {
        let iid = self.next_pipeline_iid;
        self.next_pipeline_iid += 1;
        iid
    }

    /// Every rule protecting `branch`, the project's and its group's.
    pub(crate) fn protections(&self, branch: &str) -> impl Iterator<Item = &Protected> {
        self.protected
            .iter()
            .chain(&self.group_protected)
            .filter(move |p| crate::receive::names(&p.name, branch))
    }

    /// Whether the user may merge into `branch`: where several rules protect it, GitLab grants
    /// the most permissive.
    pub(crate) fn can_merge(&self, branch: &str) -> bool {
        let mut rules = self.protections(branch).peekable();
        rules.peek().is_none() || rules.any(|p| p.merge != NO_ONE && p.merge <= self.access_level)
    }

    /// Whether the user may push to `branch`, as [`Self::can_merge`] reads it.
    pub(crate) fn can_push(&self, branch: &str) -> bool {
        let mut rules = self.protections(branch).peekable();
        rules.peek().is_none() || rules.any(|p| p.push != NO_ONE && p.push <= self.access_level)
    }

    /// The pipeline's jobs not since retried.
    pub(crate) fn latest_jobs(&self, pipeline: &Pipeline) -> Vec<&Job> {
        pipeline
            .jobs
            .iter()
            .filter_map(|id| self.jobs.get(id))
            .filter(|j| !j.retried)
            .collect()
    }

    /// A pipeline's status, from its jobs not since retried: a failed job that is allowed to fail
    /// counts as passed, and a pipeline whose every job was skipped is skipped. Unverified: GitLab's
    /// composite status has more cases (`waiting_for_resource`, `preparing`, `scheduled`, and
    /// `success` with warnings), which [`JOB_STATUSES`] keeps out.
    pub(crate) fn status(&self, pipeline: &Pipeline) -> &'static str {
        let jobs = self.latest_jobs(pipeline);
        fn counted(j: &Job) -> &str {
            if j.allow_failure && j.status == "failed" {
                "success"
            } else {
                &j.status
            }
        }
        let any = |s: &str| jobs.iter().any(|j| counted(j) == s);
        let all = |s: &str| !jobs.is_empty() && jobs.iter().all(|j| counted(j) == s);
        if any("running") {
            "running"
        } else if any("pending") {
            "pending"
        } else if any("created") {
            "created"
        } else if any("failed") {
            "failed"
        } else if any("canceled") {
            "canceled"
        } else if all("skipped") {
            "skipped"
        } else if all("manual") {
            "manual"
        } else {
            "success"
        }
    }

    /// A pipeline as GitLab's lists render it.
    pub(crate) fn pipeline_basic(&self, p: &Pipeline) -> Value {
        json!({
            "id": p.id,
            "iid": p.iid,
            "project_id": PROJECT_ID,
            "sha": p.sha,
            "ref": p.git_ref,
            "status": self.status(p),
            "source": "push",
            "created_at": stamp(p.created_at),
            "updated_at": stamp(p.updated_at),
            "web_url": format!("{WEB}/-/pipelines/{}", p.id),
        })
    }

    /// A pipeline in full, as `pipelines/{id}` reads it.
    pub(crate) fn pipeline_json(&self, p: &Pipeline) -> Value {
        let status = self.status(p);
        let mut json = self.pipeline_basic(p);
        let extra = json!({
            "before_sha": "0000000000000000000000000000000000000000",
            "tag": false,
            "yaml_errors": Value::Null,
            "user": user(),
            "started_at": stamp(p.created_at),
            "finished_at": Value::Null,
            "committed_at": Value::Null,
            "duration": Value::Null,
            "queued_duration": Value::Null,
            "coverage": Value::Null,
            "name": Value::Null,
            "detailed_status": {
                "icon": format!("status_{status}"),
                "text": status,
                "label": status,
                "group": status,
                "tooltip": status,
                "has_details": true,
                "details_path": format!("/{PATH}/-/pipelines/{}", p.id),
                "illustration": Value::Null,
                "favicon": format!("/assets/ci_favicons/favicon_status_{status}.png"),
            },
        });
        if let (Some(json), Some(extra)) = (json.as_object_mut(), extra.as_object()) {
            json.extend(extra.clone());
        }
        json
    }

    pub(crate) fn job_json(&self, job: &Job) -> Value {
        let Some(p) = self.pipelines.get(&job.pipeline) else {
            return Value::Null;
        };
        let finished = matches!(
            job.status.as_str(),
            "success" | "failed" | "canceled" | "skipped"
        );
        json!({
            "id": job.id,
            "name": job.name,
            "stage": "test",
            "status": job.status,
            "ref": p.git_ref,
            "tag": false,
            "coverage": Value::Null,
            "allow_failure": job.allow_failure,
            "created_at": stamp(job.created_at),
            "started_at": if job.status == "manual" || job.status == "created" { Value::Null } else { json!(stamp(job.created_at)) },
            "finished_at": if finished { json!(stamp(job.created_at)) } else { Value::Null },
            "erased_at": Value::Null,
            "duration": if finished { json!(0.0) } else { Value::Null },
            "queued_duration": Value::Null,
            "user": user(),
            "commit": {"id": p.sha, "short_id": &p.sha[..p.sha.len().min(8)]},
            "pipeline": {
                "id": p.id,
                "iid": p.iid,
                "project_id": PROJECT_ID,
                "sha": p.sha,
                "ref": p.git_ref,
                "status": self.status(p),
                "source": "push",
                "created_at": stamp(p.created_at),
                "updated_at": stamp(p.updated_at),
                "web_url": format!("{WEB}/-/pipelines/{}", p.id),
            },
            "web_url": format!("{WEB}/-/jobs/{}", job.id),
            "project": {"ci_job_token_scope_enabled": false},
            "artifacts": [],
            "artifacts_expire_at": Value::Null,
            "runner": Value::Null,
            "runner_manager": Value::Null,
            "tag_list": [],
            "archived": false,
            "failure_reason": if job.status == "failed" { json!("script_failure") } else { Value::Null },
        })
    }
}
