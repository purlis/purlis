// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The scene a contract case asks about: the owner, its repos, the request open on the save
//! branch and the request that landed (FG-4).
//!
//! Every case is written against a [`Scene`], never against a literal name, so the same case runs
//! on a recording and on a real forge. The recorded scene is the one every recording describes
//! (`acme`, request 12). The live scene is a fixture the operator provisioned on a real forge
//! (`docs/forges.md`, "The live nightly"), read from that forge when the live run starts
//! (`live.rs`).
//!
//! What a scene cannot know before a case runs, the number a forge gives a request or an issue
//! it opens and the id it gives that issue, is `None` in the live scene: the case then holds the
//! answer to its shape, and to the number the answer itself carries, rather than to a literal.

use purlis_core::forge::backend::Visibility;
use purlis_core::forge::pr::{HeadAt, HeadBranch};
use purlis_core::forge::{ForgeRef, Kind, RepoRecord};
use serde_json::Value;

/// The head every recording's request is at.
pub const SHA: &str = "6dcb09b5b57875f334f61aebed695e2e4193db5e";
/// The commit a recorded merged request landed as.
pub const MERGE: &str = "e5bd3914e2e596debea16f433f57875b5b90bcd6";

/// The branch whose open request the read cases ask about.
pub const SAVE: &str = "charter/save";

/// One scene, on one forge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scene {
    pub kind: Kind,
    /// The instance the scene's URLs are on.
    pub host: String,
    /// The org or group holding `api` and `web`, and on GitHub's live fixture `queue` too.
    pub owner: String,
    /// The forge's id of `api`, and of `web`.
    pub api_id: String,
    pub web_id: String,
    /// The forge's id of `queue`, the repo with a merge queue that GitHub's live fixture holds
    /// beside the two (spec §7): `None` where the owner holds no such repo.
    pub queue_id: Option<String>,
    /// Who can read `api`, as the forge holds it. Private in the recordings; on GitHub's live
    /// fixture public, since a Free org enforces rulesets on public repos only (spec §7).
    pub api_visibility: Visibility,
    /// The id the top-level case asks by. The recordings were written one per case, and theirs
    /// is 7; on a live forge it is `api`'s.
    pub tree_id: String,
    /// The request open from [`SAVE`] into `main`, and the commit it is at.
    pub open: u64,
    pub head: String,
    /// What `head` answers of that request: on a live forge its commit, title and author as
    /// the forge lists them, merged by a merge commit as the fixture's `api` is.
    pub head_at: HeadAt,
    /// A request that landed, and the commit it landed as.
    pub merged: u64,
    pub merge: String,
    /// The branch `open_or_update` opens from, and the number its request has, when known.
    pub opened_from: String,
    pub opened: Option<u64>,
    /// The number and forge id the issue `create` opens has, when known.
    pub created: Option<(u64, String)>,
    /// Whether `main` lands through a merge queue or train.
    pub queue: bool,
    /// Whether the forge tells the account the cases run as whether `main` has a queue. GitLab's
    /// free tier has no merge train, and its project answer to a Developer names no
    /// `merge_trains_enabled`, so `lands_through_queue` on its live fixture cannot prove there is
    /// none and refuses, as it must (`docs/forges.md`).
    pub queue_named: bool,
    /// The branch the scene's request lands in: `main`, or on a live forge a case's own
    /// per-run base ([`Scene::per_run`]).
    pub base: String,
    /// The repo of the owner the mutating cases ask about: `api`, or `queue` for the case that
    /// puts a request through a merge queue.
    pub repo: String,
    /// The failed check the `annotations` case reads, as its forge's id and its name: on a
    /// live forge the one run of `charter/red`'s head, where the fixture holds one.
    pub red: Option<(u64, String)>,
    /// The issue the `update` case changes, and what it changes it to: on a live forge the
    /// case's own per-run issue and milestone ([`Scene::per_run_item`]), `None` until made.
    pub item: Option<Item>,
}

/// The issue the `update` case changes, the milestone it sets, the label it sets, and the
/// assignees the issue already has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// The issue's number (GitHub's `number`, GitLab's `iid`).
    pub number: u64,
    /// The milestone's number in its repo (GitHub's `number`, GitLab's `iid`), and its title.
    pub milestone: u64,
    pub milestone_title: String,
    /// A label the repo holds.
    pub label: String,
    pub assignees: Vec<String>,
}

/// What `live.rs` made for one case's own request: its branches and, unless the case opens the
/// request itself, the request into the per-run base (spec §7, "Per-run requests").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PerRun {
    pub repo: String,
    /// `live/<run>/<case>/base`, at the repo's `main`, or `main` itself where the request goes
    /// through the merge queue.
    pub base: String,
    /// `live/<run>/<case>/head`, one commit more than `main`.
    pub head_branch: String,
    pub head: String,
    /// The request's number, when `live.rs` opened it.
    pub number: Option<u64>,
    /// Whether the base lands through a merge queue.
    pub queue: bool,
}

impl Scene {
    /// The scene every recording describes.
    pub fn recorded(kind: Kind) -> Scene {
        Scene {
            kind,
            host: kind.default_host().to_string(),
            owner: "acme".into(),
            api_id: "1".into(),
            web_id: "2".into(),
            queue_id: None,
            api_visibility: Visibility::Private,
            tree_id: "7".into(),
            open: 12,
            head: SHA.into(),
            // The `head` recordings were written apart from the others, about a repo that
            // merges only by squashing.
            head_at: HeadAt {
                sha: "0123456789abcdef0123456789abcdef01234567".into(),
                base: "main".into(),
                title: "Add the parser".into(),
                author: "octo".into(),
                squash: true,
                conflicts: false,
                from: Some(HeadBranch {
                    repo_id: 1,
                    branch: "feature".into(),
                }),
            },
            merged: 12,
            merge: MERGE.into(),
            opened_from: SAVE.into(),
            opened: Some(12),
            created: Some((
                12,
                match kind {
                    Kind::GitHub => "I_kwDOAcme12",
                    Kind::GitLab => "84012",
                }
                .into(),
            )),
            queue: true,
            queue_named: true,
            base: "main".into(),
            repo: "api".into(),
            red: Some((4, "lint".into())),
            item: Some(Item {
                number: 12,
                milestone: 1,
                milestone_title: "v1".into(),
                label: "bug".into(),
                assignees: vec!["octocat".into()],
            }),
        }
    }

    /// This scene, with the issue and milestone a live run made for the `update` case.
    pub fn per_run_item(&self, item: Item) -> Scene {
        Scene {
            item: Some(item),
            ..self.clone()
        }
    }

    /// This scene, asked about the per-run request `run` describes, so a case that mutates
    /// mutates only what its own run made: the request, its head and its base, never the
    /// fixture's open request or `main`.
    pub fn per_run(&self, run: &PerRun) -> Scene {
        let mut scene = self.clone();
        scene.repo = run.repo.clone();
        scene.base = run.base.clone();
        scene.opened_from = run.head_branch.clone();
        scene.head = run.head.clone();
        scene.head_at = HeadAt {
            sha: run.head.clone(),
            base: run.base.clone(),
            from: self.head_at.from.clone().map(|from| HeadBranch {
                branch: run.head_branch.clone(),
                ..from
            }),
            ..self.head_at.clone()
        };
        scene.queue = run.queue;
        if let Some(number) = run.number {
            scene.open = number;
            scene.opened = Some(number);
        }
        scene
    }

    /// `owner/repo` of the repo the mutating cases ask about.
    pub fn target(&self) -> String {
        self.path(&self.repo)
    }

    /// `owner/name`.
    pub fn path(&self, name: &str) -> String {
        format!("{}/{name}", self.owner)
    }

    /// The record repo `name` of the scene becomes, in neutral fields, with forge id `id`. GitLab
    /// names a repo by its `path` (`api`), not its display name (`Api`).
    pub fn repo(&self, id: &str, name: &str, topics: &[&str]) -> RepoRecord {
        let host = &self.host;
        let path = self.path(name);
        RepoRecord {
            id: Some(ForgeRef(id.into())),
            name: name.into(),
            path_with_namespace: path.clone(),
            default_branch: Some("main".into()),
            description: String::new(),
            web_url: format!("https://{host}/{path}"),
            ssh_url: format!("git@{host}:{path}.git"),
            topics: topics.iter().map(|t| t.to_string()).collect(),
            forge: self.kind,
        }
    }

    /// `api`, as an owner's listing answers it.
    pub fn api(&self) -> RepoRecord {
        self.repo(&self.api_id, "api", &[])
    }

    /// `web`, tagged `frontend`.
    pub fn web(&self) -> RepoRecord {
        self.repo(&self.web_id, "web", &["frontend"])
    }

    /// `queue`, where the owner holds it: no description, no topics.
    pub fn queue(&self) -> Option<RepoRecord> {
        self.queue_id.as_ref().map(|id| self.repo(id, "queue", &[]))
    }

    /// The page of request `number` of `api`.
    pub fn request_url(&self, number: u64) -> String {
        match self.kind {
            Kind::GitHub => format!("https://{}/{}/pull/{number}", self.host, self.target()),
            Kind::GitLab => format!(
                "https://{}/{}/-/merge_requests/{number}",
                self.host,
                self.target()
            ),
        }
    }

    /// The REST path the harness reads request `number` of the target repo back by: GitHub's
    /// pull request, GitLab's merge request, the project's path escaped as one segment.
    pub fn request_api(&self, number: u64) -> String {
        match self.kind {
            Kind::GitHub => format!("repos/{}/pulls/{number}", self.target()),
            Kind::GitLab => format!(
                "projects/{}/merge_requests/{number}",
                self.target().replace('/', "%2F")
            ),
        }
    }

    /// The branch a request the harness read back asks to merge into, in the forge's own field.
    pub fn request_base(&self, read: &Value) -> Option<String> {
        match self.kind {
            Kind::GitHub => read["base"]["ref"].as_str(),
            Kind::GitLab => read["target_branch"].as_str(),
        }
        .map(String::from)
    }

    /// The page of issue `number` of `api`, as the forge names it: GitHub's `/issues/N`, and
    /// GitLab's `/-/work_items/N`, which gitlab.com gives an issue's `web_url` since issues
    /// became work items (the GitLab live run of 2026-12-08).
    pub fn issue_url(&self, number: u64) -> String {
        let page = match self.kind {
            Kind::GitHub => "issues",
            Kind::GitLab => "-/work_items",
        };
        format!("https://{}/{}/{page}/{number}", self.host, self.path("api"))
    }

    /// The tracker key of issue `number` of `api`.
    pub fn issue_key(&self, number: u64) -> String {
        format!(
            "{}:{}/{}#{number}",
            self.kind.word(),
            self.host,
            self.path("api")
        )
    }
}
