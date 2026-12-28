// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The pull requests and issues of `acme/app` (spec-verified-forge §3.2), and the JSON GitHub's
//! REST renders them as. A pull request is an issue with a [`Pull`] part, as on GitHub, so the two
//! draw from one number sequence and share comments, labels, the milestone and the timeline.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use serde_json::{Value, json};

pub(crate) const API: &str = "https://api.github.com/repos/acme/app";
pub(crate) const HTML: &str = "https://github.com/acme/app";
/// The repo's id, which [`crate::FakeForge`]'s `GET repos/acme/app` answers and GitHub's `Link`
/// header names pages by (`repositories/41/…`).
pub const REPO_ID: u64 = 41;
/// `acme/app`'s default branch: a closing keyword in a pull request's body links an issue only
/// when the pull request is to it, and only a merge into it closes the issue.
pub(crate) const DEFAULT_BRANCH: &str = "main";

/// The one user the fake knows: every token is octocat's.
pub(crate) fn user() -> Value {
    json!({
        "login": "octocat",
        "id": 1,
        "node_id": "U_1",
        "type": "User",
        "site_admin": false,
        "url": "https://api.github.com/users/octocat",
        "html_url": "https://github.com/octocat",
    })
}

/// **The signed-in user's permission on `acme/app`**: GitHub's five repository roles, each
/// holding the rights of the ones before it. REST's `repos/{o}/{r}` reads it as `permissions`,
/// GraphQL's `viewerPermission` by its name. The fake's default is `admin`: octocat owns the repo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Permission {
    Pull,
    Triage,
    Push,
    Maintain,
    Admin,
}

impl Permission {
    /// The permission GitHub's REST names `name` (`pull`, `triage`, `push`, `maintain`,
    /// `admin`, as its collaborator routes take them).
    pub(crate) fn parse(name: &str) -> Option<Self> {
        match name {
            "pull" => Some(Self::Pull),
            "triage" => Some(Self::Triage),
            "push" => Some(Self::Push),
            "maintain" => Some(Self::Maintain),
            "admin" => Some(Self::Admin),
            _ => None,
        }
    }

    /// REST's `permissions` object: each right this role holds.
    pub(crate) fn rights_json(self) -> Value {
        json!({
            "admin": self >= Self::Admin,
            "maintain": self >= Self::Maintain,
            "push": self >= Self::Push,
            "triage": self >= Self::Triage,
            "pull": true,
        })
    }

    /// GraphQL's `RepositoryPermission`.
    pub(crate) fn graphql_name(self) -> &'static str {
        match self {
            Self::Pull => "READ",
            Self::Triage => "TRIAGE",
            Self::Push => "WRITE",
            Self::Maintain => "MAINTAIN",
            Self::Admin => "ADMIN",
        }
    }
}

/// **The issues `text` closes**, by number, in the order it first names them: a closing keyword
/// (`close`, `closes`, `closed`, `fix`, `fixes`, `fixed`, `resolve`, `resolves`, `resolved`, in
/// any case, with an optional colon), then whitespace, then `#N`, `acme/app#N` or
/// `https://github.com/acme/app/issues/N`, as GitHub's "Linking a pull request to an issue"
/// documents them. A reference to another repository is left out: the fake holds `acme/app`
/// alone. Whether a number is an issue is the caller's to check ([`Repo::closing_issues`]).
pub(crate) fn closing_references(text: &str) -> Vec<u64> {
    let keyword = regex::Regex::new(
        r"(?i)(?:^|[^\w])(?:close[sd]?|fix(?:e[sd])?|resolve[sd]?):?\s+(?:(?:([\w.-]+/[\w.-]+))?#(\d+)|https://github\.com/([\w.-]+/[\w.-]+)/issues/(\d+))\b",
    )
    .expect("a regex");
    let mut numbers = Vec::new();
    for found in keyword.captures_iter(text) {
        let (repo, number) = match (found.get(2), found.get(4)) {
            (Some(n), _) => (found.get(1), n),
            (None, Some(n)) => (found.get(3), n),
            (None, None) => continue,
        };
        if repo.is_some_and(|r| !r.as_str().eq_ignore_ascii_case("acme/app")) {
            continue;
        }
        if let Ok(number) = number.as_str().parse::<u64>()
            && !numbers.contains(&number)
        {
            numbers.push(number);
        }
    }
    numbers
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum State {
    Open,
    Closed,
}

impl State {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Closed => "closed",
        }
    }
}

pub(crate) struct Label {
    pub(crate) id: u64,
    pub(crate) name: String,
    pub(crate) color: String,
    pub(crate) description: Option<String>,
    pub(crate) default: bool,
}

pub(crate) struct Milestone {
    pub(crate) number: u64,
    pub(crate) title: String,
    pub(crate) description: Option<String>,
    pub(crate) state: State,
    pub(crate) due_on: Option<String>,
    pub(crate) created_at: Duration,
}

pub(crate) struct Comment {
    pub(crate) id: u64,
    pub(crate) body: String,
    pub(crate) at: Duration,
}

/// One timeline event, as GitHub's `issues/{n}/timeline` lists it.
pub(crate) struct Event {
    pub(crate) id: u64,
    pub(crate) at: Duration,
    pub(crate) kind: EventKind,
}

pub(crate) enum EventKind {
    Labeled(String),
    Unlabeled(String),
    Milestoned(String),
    Demilestoned(String),
    Closed(Option<String>),
    Reopened,
    Renamed {
        from: String,
        to: String,
    },
    /// A comment, by its id: the timeline renders the comment itself.
    Commented(u64),
    /// Another issue or pull request mentioned this one, by its number.
    CrossReferenced(u64),
    /// A draft pull request was marked ready for review.
    ReadyForReview,
    /// A pull request was merged, at this commit.
    Merged(String),
    /// A pull request joined its base's merge queue.
    AddedToMergeQueue,
    /// A pull request left its base's merge queue, with the reason (`CI_FAILURE`,
    /// `MERGE_CONFLICT`, `REMOVED_BY_USER`, `PULL_REQUEST_CLOSED`, `HEAD_BRANCH_PUSHED`).
    /// Unverified: the reason words wait for a capture (A7c).
    RemovedFromMergeQueue(String),
    /// A pull request's base changed: a merge deleted the branch it was based on, and it now
    /// reads against that merge's base. Unverified: the event's fields beyond its name wait
    /// for a capture (A7c).
    BaseRefChanged,
}

/// An issue, or the issue half of a pull request.
pub(crate) struct Item {
    pub(crate) number: u64,
    pub(crate) title: String,
    pub(crate) body: Option<String>,
    pub(crate) state: State,
    pub(crate) state_reason: Option<String>,
    pub(crate) labels: Vec<String>,
    pub(crate) milestone: Option<u64>,
    pub(crate) created_at: Duration,
    pub(crate) updated_at: Duration,
    pub(crate) closed_at: Option<Duration>,
    pub(crate) comments: Vec<Comment>,
    pub(crate) timeline: Vec<Event>,
    pub(crate) parent: Option<u64>,
    pub(crate) blocked_by: Vec<u64>,
    pub(crate) pull: Option<Pull>,
}

impl Item {
    /// The issue's id (not its number): what `sub_issue_id` and `issue_id` name.
    pub(crate) fn id(&self) -> u64 {
        issue_id(self.number)
    }
}

/// The issue id of number `number`.
pub(crate) fn issue_id(number: u64) -> u64 {
    7_000 + number
}

/// The pull request half of an [`Item`].
pub(crate) struct Pull {
    pub(crate) base: String,
    pub(crate) head: String,
    /// The head's tip as last read: kept when the branch is deleted, as GitHub keeps it.
    pub(crate) head_sha: String,
    pub(crate) draft: bool,
    pub(crate) mergeable: Mergeable,
    /// How it was merged, once it has been: the pull request is then closed.
    pub(crate) merged: Option<Merged>,
}

impl Pull {
    /// The base tip the pull request's diff is read against: its base branch's tip, or, once
    /// merged, the tip before the merge (the diff GitHub keeps for a merged pull request).
    pub(crate) fn base_sha(&self, tips: &BTreeMap<String, String>) -> String {
        match &self.merged {
            Some(merged) => merged.base_before.clone(),
            None => tips.get(&self.base).cloned().unwrap_or_default(),
        }
    }
}

/// **How a pull request was merged**: when, the commit that landed on the base, by which method,
/// and the base's tip just before it.
pub(crate) struct Merged {
    pub(crate) at: Duration,
    pub(crate) sha: String,
    pub(crate) base_before: String,
}

/// How a pull request is merged: GitHub's three merge methods.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MergeMethod {
    /// All commits of the head, with a merge commit.
    Merge,
    /// All commits of the head as one commit on the base.
    Squash,
    /// Each commit of the head replayed onto the base.
    Rebase,
}

impl MergeMethod {
    /// The method REST's `merge_method` names.
    pub(crate) fn parse(name: &str) -> Option<Self> {
        match name {
            "merge" => Some(Self::Merge),
            "squash" => Some(Self::Squash),
            "rebase" => Some(Self::Rebase),
            _ => None,
        }
    }
}

/// **`mergeable`, null until computed** (§3.2): the base and head tips it is about, when a read
/// first asked about that pair (and was answered null), and the answer, which a read after the
/// clock has moved past that first read gets. The first read after any move is null however
/// long ago the move was (#8829's acceptance).
#[derive(Default)]
pub(crate) struct Mergeable {
    pub(crate) pair: (String, String),
    pub(crate) asked: Option<Duration>,
    pub(crate) answer: Option<Merge>,
}

#[derive(Clone)]
pub(crate) enum Merge {
    /// It merges cleanly: the test merge commit GitHub names as `merge_commit_sha`.
    Clean(String),
    Conflict,
}

/// The diff of a pull request's head against its merge base, as `pulls/{n}/files` lists it.
pub(crate) struct File {
    pub(crate) name: String,
    pub(crate) status: &'static str,
    pub(crate) blob: String,
    pub(crate) additions: u64,
    pub(crate) deletions: u64,
}

/// What the model keeps of `acme/app`'s pull requests and issues.
pub(crate) struct Repo {
    pub(crate) items: BTreeMap<u64, Item>,
    pub(crate) labels: Vec<Label>,
    pub(crate) milestones: BTreeMap<u64, Milestone>,
    /// Each base branch's merge queue, its entries in order (#8833).
    pub(crate) queues: BTreeMap<String, Vec<super::queue::Entry>>,
    /// The base branches whose ruleset requires the merge queue: a direct merge is refused there.
    pub(crate) queue_required: BTreeSet<String>,
    /// The checks each base branch's ruleset requires, by name (#10785).
    pub(crate) checks_required: BTreeMap<String, Vec<String>>,
    /// The branches the repo's one ruleset restricts, once a test asked for rulesets (#10785);
    /// `None` leaves `rulesets` a path the fake does not model.
    pub(crate) rulesets: Option<BTreeSet<String>>,
    /// How the queue merges a group.
    pub(crate) queue_method: MergeMethod,
    /// The repository's "automatically delete head branches" setting, off as GitHub's default.
    pub(crate) delete_branch_on_merge: bool,
    /// The repository's "allow auto-merge" setting, off as GitHub's default.
    pub(crate) auto_merge_allowed: bool,
    /// The signed-in user's permission on the repo, `admin` until a test sets another.
    pub(crate) permission: Permission,
    /// Ids of comments, events and labels, from one counter, as GitHub's are unique.
    next_id: u64,
}

impl Default for Repo {
    fn default() -> Self {
        // GitHub's default labels on a new repository.
        let defaults = [
            ("bug", "d73a4a", "Something isn't working"),
            (
                "documentation",
                "0075ca",
                "Improvements or additions to documentation",
            ),
            (
                "duplicate",
                "cfd3d7",
                "This issue or pull request already exists",
            ),
            ("enhancement", "a2eeef", "New feature or request"),
            ("good first issue", "7057ff", "Good for newcomers"),
            ("help wanted", "008672", "Extra attention is needed"),
            ("invalid", "e4e669", "This doesn't seem right"),
            ("question", "d876e3", "Further information is requested"),
            ("wontfix", "ffffff", "This will not be worked on"),
        ];
        let mut repo = Self {
            items: BTreeMap::new(),
            labels: Vec::new(),
            milestones: BTreeMap::new(),
            queues: BTreeMap::new(),
            queue_required: BTreeSet::new(),
            checks_required: BTreeMap::new(),
            rulesets: None,
            queue_method: MergeMethod::Merge,
            delete_branch_on_merge: false,
            auto_merge_allowed: false,
            permission: Permission::Admin,
            next_id: 100,
        };
        for (name, color, description) in defaults {
            let id = repo.id();
            repo.labels.push(Label {
                id,
                name: name.to_owned(),
                color: color.to_owned(),
                description: Some(description.to_owned()),
                default: true,
            });
        }
        repo
    }
}

impl Repo {
    /// A fresh id for a comment, an event or a label.
    pub(crate) fn id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    /// The next number of the one sequence issues and pull requests share.
    pub(crate) fn next_number(&self) -> u64 {
        self.items.keys().next_back().map_or(1, |n| n + 1)
    }

    pub(crate) fn by_id(&self, id: u64) -> Option<u64> {
        self.items.values().find(|i| i.id() == id).map(|i| i.number)
    }

    /// The repo's label named `name` (case aside, as GitHub matches), made if it has none.
    pub(crate) fn label(&mut self, name: &str) -> String {
        if let Some(label) = self
            .labels
            .iter()
            .find(|l| l.name.eq_ignore_ascii_case(name))
        {
            return label.name.clone();
        }
        let id = self.id();
        self.labels.push(Label {
            id,
            name: name.to_owned(),
            color: "ededed".to_owned(),
            description: None,
            default: false,
        });
        name.to_owned()
    }

    pub(crate) fn event(&mut self, number: u64, at: Duration, kind: EventKind) {
        let id = self.id();
        if let Some(item) = self.items.get_mut(&number) {
            item.timeline.push(Event { id, at, kind });
            item.updated_at = at;
        }
    }

    /// Marks pull request `number` ready for review, with its timeline event, as GraphQL's
    /// `markPullRequestReadyForReview` does (REST has no route for it). It changes nothing where
    /// the pull request is not open, or not a draft. Unverified: GitHub's two messages wait for a
    /// capture (A7c).
    pub(crate) fn ready_for_review(&mut self, number: u64, at: Duration) -> Result<(), String> {
        let item = self
            .items
            .get_mut(&number)
            .filter(|i| i.pull.is_some())
            .ok_or_else(|| {
                format!("Could not resolve to a PullRequest with the number of {number}.")
            })?;
        if item.state != State::Open {
            return Err("Pull request is closed".to_owned());
        }
        let pull = item.pull.as_mut().expect("a pull request");
        if !pull.draft {
            return Err("Pull request is not a draft".to_owned());
        }
        pull.draft = false;
        self.event(number, at, EventKind::ReadyForReview);
        Ok(())
    }

    /// Sets an item's labels to `names`, with a timeline event for each label added or taken.
    pub(crate) fn set_labels(&mut self, number: u64, names: &[String], at: Duration) {
        let names: Vec<String> = names.iter().map(|n| self.label(n)).collect();
        let Some(item) = self.items.get(&number) else {
            return;
        };
        let gone: Vec<String> = item
            .labels
            .iter()
            .filter(|l| !names.contains(l))
            .cloned()
            .collect();
        let new: Vec<String> = names
            .iter()
            .filter(|l| !item.labels.contains(l))
            .cloned()
            .collect();
        for label in gone {
            self.event(number, at, EventKind::Unlabeled(label));
        }
        for label in new {
            self.event(number, at, EventKind::Labeled(label));
        }
        let mut kept: Vec<String> = Vec::new();
        for name in names {
            if !kept.contains(&name) {
                kept.push(name);
            }
        }
        if let Some(item) = self.items.get_mut(&number) {
            item.labels = kept;
        }
    }

    /// A `cross-referenced` event on each other item `text` mentions (`#N` or `acme/app#N`),
    /// once per item that mentions it, as GitHub's timeline keeps one.
    pub(crate) fn cross_reference(&mut self, from: u64, text: &str, at: Duration) {
        let mentions = regex::Regex::new(r"(?:^|[^\w/#])(?:acme/app)?#(\d+)\b").expect("a regex");
        let targets: Vec<u64> = mentions
            .captures_iter(text)
            .filter_map(|c| c[1].parse().ok())
            .filter(|n| *n != from)
            .collect();
        for target in targets {
            let Some(item) = self.items.get(&target) else {
                continue;
            };
            let already = item
                .timeline
                .iter()
                .any(|e| matches!(e.kind, EventKind::CrossReferenced(n) if n == from));
            if !already {
                self.event(target, at, EventKind::CrossReferenced(from));
            }
        }
    }

    /// **The issues pull request `number` closes when it merges**, as GraphQL's
    /// `closingIssuesReferences` lists them: those its body names with a closing keyword
    /// ([`closing_references`]) that are issues of the repo, not pull requests. None where the
    /// pull request is to another branch than the default one, where GitHub ignores the
    /// keywords.
    pub(crate) fn closing_issues(&self, number: u64) -> Vec<u64> {
        let Some(item) = self.items.get(&number) else {
            return Vec::new();
        };
        if item.pull.as_ref().is_none_or(|p| p.base != DEFAULT_BRANCH) {
            return Vec::new();
        }
        closing_references(item.body.as_deref().unwrap_or_default())
            .into_iter()
            .filter(|n| self.items.get(n).is_some_and(|i| i.pull.is_none()))
            .collect()
    }

    /// **Closes the issues merged pull request `number` closes**, each still open one as
    /// `completed` with its `closed` event, as GitHub does when the pull request merges into
    /// the default branch.
    pub(crate) fn close_what_it_closes(&mut self, number: u64, at: Duration) {
        for issue in self.closing_issues(number) {
            let Some(item) = self.items.get_mut(&issue) else {
                continue;
            };
            if item.state != State::Open {
                continue;
            }
            item.state = State::Closed;
            item.state_reason = Some("completed".to_owned());
            item.closed_at = Some(at);
            self.event(issue, at, EventKind::Closed(Some("completed".to_owned())));
        }
    }

    /// `acme/app` as REST's `repos/acme/app` reads it, with the signed-in user's
    /// `permissions`.
    pub(crate) fn repo_json(&self) -> Value {
        let owner = json!({
            "login": "acme",
            "id": 2,
            "node_id": "O_acme",
            "type": "Organization",
            "site_admin": false,
            "url": "https://api.github.com/users/acme",
            "html_url": "https://github.com/acme",
        });
        json!({
            "id": REPO_ID,
            "node_id": "R_acme_app",
            "name": "app",
            "full_name": "acme/app",
            "owner": owner,
            "private": false,
            "visibility": "public",
            "fork": false,
            "archived": false,
            "disabled": false,
            "html_url": HTML,
            "url": API,
            "clone_url": format!("{HTML}.git"),
            "default_branch": DEFAULT_BRANCH,
            "has_issues": true,
            "has_projects": false,
            "has_wiki": false,
            "delete_branch_on_merge": self.delete_branch_on_merge,
            "allow_merge_commit": true,
            "allow_squash_merge": true,
            "allow_rebase_merge": true,
            "allow_auto_merge": self.auto_merge_allowed,
            "permissions": self.permission.rights_json(),
        })
    }

    // ---- JSON ----

    pub(crate) fn label_json(&self, name: &str) -> Value {
        let label = self.labels.iter().find(|l| l.name == name);
        json!({
            "id": label.map_or(0, |l| l.id),
            "node_id": format!("LA_{}", label.map_or(0, |l| l.id)),
            "url": format!("{API}/labels/{}", encode(name)),
            "name": name,
            "color": label.map_or("ededed", |l| l.color.as_str()),
            "default": label.is_some_and(|l| l.default),
            "description": label.and_then(|l| l.description.clone()),
        })
    }

    pub(crate) fn milestone_json(&self, number: u64) -> Value {
        let Some(m) = self.milestones.get(&number) else {
            return Value::Null;
        };
        let count = |state: State| {
            self.items
                .values()
                .filter(|i| i.milestone == Some(number) && i.state == state)
                .count()
        };
        json!({
            "url": format!("{API}/milestones/{number}"),
            "html_url": format!("{HTML}/milestone/{number}"),
            "labels_url": format!("{API}/milestones/{number}/labels"),
            "id": 5_000 + number,
            "node_id": format!("MI_{number}"),
            "number": number,
            "title": m.title,
            "description": m.description,
            "creator": user(),
            "open_issues": count(State::Open),
            "closed_issues": count(State::Closed),
            "state": m.state.as_str(),
            "created_at": stamp(m.created_at),
            "updated_at": stamp(m.created_at),
            "due_on": m.due_on,
            "closed_at": Value::Null,
        })
    }

    pub(crate) fn comment_json(number: u64, comment: &Comment) -> Value {
        json!({
            "id": comment.id,
            "node_id": format!("IC_{}", comment.id),
            "url": format!("{API}/issues/comments/{}", comment.id),
            "html_url": format!("{HTML}/issues/{number}#issuecomment-{}", comment.id),
            "issue_url": format!("{API}/issues/{number}"),
            "body": comment.body,
            "user": user(),
            "created_at": stamp(comment.at),
            "updated_at": stamp(comment.at),
            "author_association": "OWNER",
        })
    }

    /// An issue, or a pull request as `issues/{n}` reads it.
    pub(crate) fn issue_json(&self, number: u64) -> Value {
        let Some(item) = self.items.get(&number) else {
            return Value::Null;
        };
        let subs: Vec<&Item> = self
            .items
            .values()
            .filter(|i| i.parent == Some(number))
            .collect();
        let done = subs.iter().filter(|i| i.state == State::Closed).count();
        let percent = if subs.is_empty() {
            0
        } else {
            done * 100 / subs.len()
        };
        let open_blockers = item
            .blocked_by
            .iter()
            .filter(|n| self.items.get(n).is_some_and(|i| i.state == State::Open))
            .count();
        let blocking: Vec<&Item> = self
            .items
            .values()
            .filter(|i| i.blocked_by.contains(&number))
            .collect();
        let open_blocking = blocking.iter().filter(|i| i.state == State::Open).count();
        let mut issue = json!({
            "url": format!("{API}/issues/{number}"),
            "repository_url": API,
            "labels_url": format!("{API}/issues/{number}/labels{{/name}}"),
            "comments_url": format!("{API}/issues/{number}/comments"),
            "events_url": format!("{API}/issues/{number}/events"),
            "timeline_url": format!("{API}/issues/{number}/timeline"),
            "html_url": format!("{HTML}/issues/{number}"),
            "id": item.id(),
            "node_id": format!("I_{number}"),
            "number": number,
            "title": item.title,
            "user": user(),
            "labels": item.labels.iter().map(|l| self.label_json(l)).collect::<Vec<_>>(),
            "state": item.state.as_str(),
            "state_reason": item.state_reason,
            "locked": false,
            "assignee": Value::Null,
            "assignees": [],
            "milestone": item.milestone.map_or(Value::Null, |m| self.milestone_json(m)),
            "comments": item.comments.len(),
            "created_at": stamp(item.created_at),
            "updated_at": stamp(item.updated_at),
            "closed_at": item.closed_at.map(stamp),
            "author_association": "OWNER",
            "body": item.body,
            "sub_issues_summary": {"total": subs.len(), "completed": done, "percent_completed": percent},
            "issue_dependencies_summary": {
                "blocked_by": open_blockers,
                "total_blocked_by": item.blocked_by.len(),
                "blocking": open_blocking,
                "total_blocking": blocking.len(),
            },
        });
        if let Some(pull) = &item.pull {
            issue["node_id"] = json!(format!("PR_{number}"));
            issue["html_url"] = json!(format!("{HTML}/pull/{number}"));
            issue["draft"] = json!(pull.draft);
            issue["pull_request"] = json!({
                "url": format!("{API}/pulls/{number}"),
                "html_url": format!("{HTML}/pull/{number}"),
                "diff_url": format!("{HTML}/pull/{number}.diff"),
                "patch_url": format!("{HTML}/pull/{number}.patch"),
                "merged_at": pull.merged.as_ref().map(|m| stamp(m.at)),
            });
        }
        issue
    }

    /// A pull request as `pulls` lists it (GitHub's "simple" form): no `mergeable`, `merged`
    /// or counts. `base_sha` is the base branch's tip.
    pub(crate) fn pull_simple_json(&self, number: u64, base_sha: &str) -> Value {
        let Some(item) = self.items.get(&number) else {
            return Value::Null;
        };
        let Some(pull) = &item.pull else {
            return Value::Null;
        };
        let side = |name: &str, sha: &str| {
            json!({
                "label": format!("acme:{name}"),
                "ref": name,
                "sha": sha,
                "user": {"login": "acme", "id": 2, "type": "Organization"},
                "repo": {
                    "id": REPO_ID,
                    "node_id": "R_acme_app",
                    "name": "app",
                    "full_name": "acme/app",
                    "owner": {"login": "acme", "id": 2, "type": "Organization"},
                    "private": false,
                    "html_url": HTML,
                    "url": API,
                    "default_branch": "main",
                },
            })
        };
        json!({
            "url": format!("{API}/pulls/{number}"),
            "id": 8_000 + number,
            "node_id": format!("PR_{number}"),
            "html_url": format!("{HTML}/pull/{number}"),
            "diff_url": format!("{HTML}/pull/{number}.diff"),
            "patch_url": format!("{HTML}/pull/{number}.patch"),
            "issue_url": format!("{API}/issues/{number}"),
            "commits_url": format!("{API}/pulls/{number}/commits"),
            "comments_url": format!("{API}/issues/{number}/comments"),
            "statuses_url": format!("{API}/statuses/{}", pull.head_sha),
            "number": number,
            "state": item.state.as_str(),
            "locked": false,
            "title": item.title,
            "user": user(),
            "body": item.body,
            "labels": item.labels.iter().map(|l| self.label_json(l)).collect::<Vec<_>>(),
            "milestone": item.milestone.map_or(Value::Null, |m| self.milestone_json(m)),
            "created_at": stamp(item.created_at),
            "updated_at": stamp(item.updated_at),
            "closed_at": item.closed_at.map(stamp),
            "merged_at": pull.merged.as_ref().map(|m| stamp(m.at)),
            "merge_commit_sha": match (&pull.merged, &pull.mergeable.answer) {
                (Some(merged), _) => json!(merged.sha),
                (None, Some(Merge::Clean(sha))) => json!(sha),
                _ => Value::Null,
            },
            "assignee": Value::Null,
            "assignees": [],
            "requested_reviewers": [],
            "requested_teams": [],
            "draft": pull.draft,
            "head": side(&pull.head, &pull.head_sha),
            "base": side(&pull.base, base_sha),
            "author_association": "OWNER",
            "auto_merge": Value::Null,
            "active_lock_reason": Value::Null,
        })
    }

    pub(crate) fn event_json(&self, number: u64, event: &Event) -> Value {
        let base = |name: &str| {
            json!({
                "id": event.id,
                "node_id": format!("E_{}", event.id),
                "url": format!("{API}/issues/events/{}", event.id),
                "actor": user(),
                "event": name,
                "commit_id": Value::Null,
                "commit_url": Value::Null,
                "created_at": stamp(event.at),
            })
        };
        match &event.kind {
            EventKind::Labeled(label) | EventKind::Unlabeled(label) => {
                let name = if matches!(event.kind, EventKind::Labeled(_)) {
                    "labeled"
                } else {
                    "unlabeled"
                };
                let mut e = base(name);
                let color = self
                    .labels
                    .iter()
                    .find(|l| &l.name == label)
                    .map_or("ededed", |l| l.color.as_str());
                e["label"] = json!({"name": label, "color": color});
                e
            }
            EventKind::Milestoned(title) | EventKind::Demilestoned(title) => {
                let name = if matches!(event.kind, EventKind::Milestoned(_)) {
                    "milestoned"
                } else {
                    "demilestoned"
                };
                let mut e = base(name);
                e["milestone"] = json!({"title": title});
                e
            }
            EventKind::Closed(reason) => {
                let mut e = base("closed");
                e["state_reason"] = json!(reason);
                e
            }
            EventKind::Reopened => base("reopened"),
            EventKind::ReadyForReview => base("ready_for_review"),
            EventKind::AddedToMergeQueue => base("added_to_merge_queue"),
            EventKind::BaseRefChanged => base("base_ref_changed"),
            EventKind::RemovedFromMergeQueue(reason) => {
                let mut e = base("removed_from_merge_queue");
                e["reason"] = json!(reason);
                e
            }
            EventKind::Merged(sha) => {
                let mut e = base("merged");
                e["commit_id"] = json!(sha);
                e["commit_url"] = json!(format!("{API}/commits/{sha}"));
                e
            }
            EventKind::Renamed { from, to } => {
                let mut e = base("renamed");
                e["rename"] = json!({"from": from, "to": to});
                e
            }
            EventKind::Commented(id) => {
                let comment = self
                    .items
                    .get(&number)
                    .and_then(|i| i.comments.iter().find(|c| c.id == *id));
                let mut e = comment.map_or(Value::Null, |c| Self::comment_json(number, c));
                e["event"] = json!("commented");
                e["actor"] = user();
                e
            }
            // GitHub's cross-referenced event has no id or url of its own.
            EventKind::CrossReferenced(source) => json!({
                "event": "cross-referenced",
                "actor": user(),
                "created_at": stamp(event.at),
                "updated_at": stamp(event.at),
                "source": {"type": "issue", "issue": self.issue_json(*source)},
            }),
        }
    }
}

/// `at` on the fake's clock as GitHub writes a time: from the fake's epoch, 2026-01-01 UTC.
pub(crate) fn stamp(at: Duration) -> String {
    const EPOCH_DAYS: i64 = 20_454; // 2026-01-01, in days since 1970-01-01.
    let secs = i64::try_from(at.as_secs()).unwrap_or(i64::MAX / 2);
    let days = EPOCH_DAYS + secs.div_euclid(86_400);
    let rest = secs.rem_euclid(86_400);
    let (y, m, d) = civil(days);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

/// The calendar date of `days` since 1970-01-01 (Howard Hinnant's `civil_from_days`).
fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

/// `text` percent-encoded for a path segment.
pub(crate) fn encode(text: &str) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_on_the_fakes_clock_reads_from_its_epoch() {
        assert_eq!(stamp(Duration::ZERO), "2026-01-01T00:00:00Z");
        assert_eq!(
            stamp(Duration::from_secs(86_400 * 59 + 3_661)),
            "2026-03-01T01:01:01Z"
        );
        assert_eq!(
            stamp(Duration::from_secs(86_400 * 365)),
            "2027-01-01T00:00:00Z"
        );
    }

    #[test]
    fn every_closing_keyword_in_any_case_names_an_issue_by_each_of_githubs_spellings() {
        for keyword in [
            "close", "closes", "closed", "fix", "fixes", "fixed", "resolve", "resolves",
            "resolved", "CLOSES", "Fixes", "rEsOlVeD",
        ] {
            assert_eq!(
                closing_references(&format!("{keyword} #4")),
                [4],
                "{keyword}"
            );
            assert_eq!(
                closing_references(&format!("{keyword}: #4")),
                [4],
                "{keyword}:"
            );
        }
        assert_eq!(
            closing_references(
                "Closes #4, fixes acme/app#5\nResolves https://github.com/acme/app/issues/6\n\
                 Fixes ACME/App#7 and closes #4"
            ),
            [4, 5, 6, 7],
            "each spelling, in the order first named, once each"
        );
    }

    #[test]
    fn a_mention_without_a_closing_keyword_or_of_another_repo_closes_nothing() {
        for text in [
            "See #4",
            "Related to #4",
            "Unfixes #4",
            "prefixes #4",
            "Closes #4abc",
            "Closes other/proj#4",
            "Fixes https://github.com/other/proj/issues/4",
            "Fixes https://github.com/acme/app/pull/4",
            "Closes 4",
        ] {
            assert_eq!(closing_references(text), Vec::<u64>::new(), "{text}");
        }
    }

    #[test]
    fn each_role_holds_the_rights_of_the_ones_before_it() {
        let rights = |name: &str| Permission::parse(name).expect("a role").rights_json();
        assert_eq!(
            rights("pull"),
            json!({"admin": false, "maintain": false, "push": false, "triage": false, "pull": true})
        );
        assert_eq!(
            rights("triage"),
            json!({"admin": false, "maintain": false, "push": false, "triage": true, "pull": true})
        );
        assert_eq!(
            rights("push"),
            json!({"admin": false, "maintain": false, "push": true, "triage": true, "pull": true})
        );
        assert_eq!(
            rights("maintain"),
            json!({"admin": false, "maintain": true, "push": true, "triage": true, "pull": true})
        );
        assert_eq!(
            rights("admin"),
            json!({"admin": true, "maintain": true, "push": true, "triage": true, "pull": true})
        );
        assert_eq!(Permission::parse("write"), None, "REST's word is push");
    }
}
