// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Merging, and the merge queue** (spec-verified-forge §3.2, ticket A2e, #8833).
//!
//! **Merge by method.** `PUT pulls/{n}/merge` merges by `merge`, `squash` or `rebase` with
//! GitHub's default commit text (or the `commit_title` and `commit_message` sent): the base
//! branch moves to the new commit, the pull request is closed and merged with `merged` and
//! `closed` on its timeline, a merge into the default branch closes the issues the pull
//! request's body names with a closing keyword (`state_reason: completed`, #739), and the head
//! branch is deleted where the repository says so ([`FakeForge::set_delete_branch_on_merge`]). A `sha` that is not the head's is refused with
//! GitHub's `409`. A base whose ruleset requires the queue ([`MergeQueue::require`]) refuses a
//! direct merge. A rebase replays each commit with the forge's own author and committer.
//!
//! **The queue.** Entries are kept per base branch, in order. An entry is first `QUEUED`; once
//! the clock has moved past its enqueueing, the queue writes its **merge group**: a commit of
//! the entry's head merged (by the queue's method) onto the group of the entry before it, or onto the
//! base, on the branch `gh-readonly-queue/<base>/pr-<n>-<sha>`, whose `<sha>` is the commit the
//! group was built on (the base's tip, or the group before it), so an entry grouped anew gets a
//! branch of a new name. That branch is a push as far as the scripted CI is concerned, so a plan
//! for `gh-readonly-queue/*` runs on it (`AWAITING_CHECKS`), as a `push` event or, where the
//! plan says so ([`crate::Plan::merge_group`]), a `merge_group` one. When the entry at the front has a group whose checks are all green it
//! is merged: the base moves to the group's commit and the entries behind it, whose groups
//! were built on that commit, stay (`MERGEABLE` while they wait). A red group drops its entry
//! with `CI_FAILURE`; a merge conflict at group time with `MERGE_CONFLICT`; a dequeue with
//! `REMOVED_BY_USER`; a closed pull request or a head that moved, with `PULL_REQUEST_CLOSED`
//! and `HEAD_BRANCH_PUSHED`. Each drop is a `removed_from_merge_queue` event with its reason on
//! the timeline, and the groups behind it are written anew. A base that moved some other way
//! makes the groups stale, and they are written anew too.
//!
//! The queue moves **when it is read**, by the clock, as the scripted CI does: every REST
//! request and GraphQL document settles it first, so a drop or a merge is stamped with the time
//! of the first read after it happened; a git read (`info/refs`, `git-upload-pack`) settles it
//! too, so a fetch or an `ls-remote` sees the merges and the groups' branches. Unverified: the
//! reason words, the refusal messages, the `405` of a direct merge, the group branch's suffix
//! and the `422` of a `sha` that is not a string wait for a capture (A7c).
//!
//! **A merge's commits are dated by the fake's clock**, author and committer alike, so the same
//! merges at the same times write the same shas. GitHub has no REST route for the queue:
//! it is GraphQL's `enqueuePullRequest` and `dequeuePullRequest`, and the Rust handle
//! [`FakeForge::merge_queue`] for a test.

use std::time::Duration;

use serde_json::json;

use super::ci::Checks;
use super::model::{EventKind, MergeMethod, Merged, State};
use super::{Req, answer, error, git, invalid, not_found};
use crate::{FakeForge, Reply, git_ok, receive};

const PULL_MERGE: &str = "pulls/pulls#merge-a-pull-request";

/// GitHub's refusal of a merge whose `sha` is not the head's, in REST and in GraphQL.
pub(crate) const HEAD_MODIFIED: &str = "Head branch was modified. Review and try the merge again.";

/// One pull request in a base's queue.
#[derive(Clone)]
pub(crate) struct Entry {
    pub(crate) id: u64,
    pub(crate) number: u64,
    /// The head the pull request had when it was enqueued: a head that moves drops the entry.
    pub(crate) head_sha: String,
    pub(crate) at: Duration,
    pub(crate) group: Option<Group>,
}

/// An entry's merge group.
#[derive(Clone)]
pub(crate) struct Group {
    pub(crate) branch: String,
    pub(crate) sha: String,
    /// What the group was built on: the base's tip, or the group before it.
    pub(crate) parent: String,
    pub(crate) at: Duration,
}

/// An entry as it reads now: its place, its state and its group.
#[derive(Clone)]
pub(crate) struct EntryView {
    pub(crate) id: u64,
    pub(crate) number: u64,
    pub(crate) base: String,
    /// From 1.
    pub(crate) position: usize,
    pub(crate) state: &'static str,
    pub(crate) at: Duration,
    pub(crate) head_sha: String,
    pub(crate) group: Option<Group>,
}

/// An entry of a base's queue, as [`MergeQueue::entries`] reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueEntry {
    /// The pull request's number.
    pub pr: u64,
    /// Its place in the queue, from 1.
    pub position: usize,
    /// GitHub's `MergeQueueEntryState`: `QUEUED`, `AWAITING_CHECKS`, `MERGEABLE` or
    /// `UNMERGEABLE`.
    pub state: &'static str,
    /// The merge group's branch, once the queue has written it.
    pub group_branch: Option<String>,
}

/// **A test's hold on the merge queue** ([`FakeForge::merge_queue`]).
pub struct MergeQueue<'a>(&'a FakeForge);

impl MergeQueue<'_> {
    /// Makes `base`'s ruleset require the merge queue: a direct merge is refused there, and a
    /// pull request to it can be enqueued.
    pub fn require(&self, base: &str) {
        self.0.model().github.queue_required.insert(base.to_owned());
    }

    /// Takes the merge queue out of `base`'s ruleset again. Entries already queued stay.
    pub fn lift(&self, base: &str) {
        self.0.model().github.queue_required.remove(base);
    }

    /// How the queue merges a group (`Merge` by default).
    pub fn method(&self, method: MergeMethod) {
        self.0.model().github.queue_method = method;
    }

    /// Enqueues pull request `pr`, as `enqueuePullRequest` does.
    ///
    /// # Errors
    ///
    /// GitHub's words for a refusal: a pull request that is not open, a draft, already queued,
    /// whose base has no queue, or that does not merge.
    pub fn enqueue(&self, pr: u64) -> Result<(), String> {
        self.0.settle_queue();
        self.0.queue_enqueue(pr, None).map(|_| ())
    }

    /// Dequeues pull request `pr`, as `dequeuePullRequest` does.
    ///
    /// # Errors
    ///
    /// Where `pr` is not in a queue.
    pub fn dequeue(&self, pr: u64) -> Result<(), String> {
        self.0.settle_queue();
        self.0.queue_dequeue(pr).map(|_| ())
    }

    /// The entries of `base`'s queue now, front first.
    #[must_use]
    pub fn entries(&self, base: &str) -> Vec<QueueEntry> {
        self.0.settle_queue();
        self.0
            .entry_views(base)
            .into_iter()
            .map(|v| QueueEntry {
                pr: v.number,
                position: v.position,
                state: v.state,
                group_branch: v.group.map(|g| g.branch),
            })
            .collect()
    }
}

/// The commit message of `title` and `body`.
fn message((title, body): &(String, String)) -> String {
    if body.is_empty() {
        title.clone()
    } else {
        format!("{title}\n\n{body}")
    }
}

impl FakeForge {
    /// The test's hold on the merge queue.
    #[must_use]
    pub fn merge_queue(&self) -> MergeQueue<'_> {
        MergeQueue(self)
    }

    /// Whether a merge deletes the pull request's head branch, as the repository's "automatically
    /// delete head branches" setting says (off by default, as GitHub's is).
    pub fn set_delete_branch_on_merge(&self, on: bool) {
        self.model().github.delete_branch_on_merge = on;
    }

    /// Whether a pull request may be set to merge itself, as the repository's "allow
    /// auto-merge" setting says (off by default, as GitHub's is).
    pub fn set_allow_auto_merge(&self, on: bool) {
        self.model().github.auto_merge_allowed = on;
    }

    /// **GitHub's default commit text** of pull request `number` merged by `method`, as
    /// `(title, body)`: a merge commit's `Merge pull request #N from owner/branch` over the
    /// pull request's title; a squash's commit title and `(#N)`, over its commit messages (or,
    /// of several commits, the pull request's title); a rebase writes none (both empty). `None`
    /// where `number` is no pull request.
    #[must_use]
    pub fn default_commit_text(
        &self,
        number: u64,
        method: MergeMethod,
    ) -> Option<(String, String)> {
        let (title, head, base_sha, head_sha) = {
            let tips = self.note_pulls();
            let model = self.model();
            let item = model.github.items.get(&number)?;
            let pull = item.pull.as_ref()?;
            (
                item.title.clone(),
                pull.head.clone(),
                pull.base_sha(&tips),
                pull.head_sha.clone(),
            )
        };
        Some(match method {
            MergeMethod::Merge => super::merge_text(number, &head, &title),
            MergeMethod::Rebase => (String::new(), String::new()),
            MergeMethod::Squash => {
                let commits = git::commits(&self.bare, &base_sha, &head_sha);
                let text = |c: &serde_json::Value| {
                    c["commit"]["message"]
                        .as_str()
                        .unwrap_or_default()
                        .trim_end()
                        .to_owned()
                };
                match commits.as_slice() {
                    [only] => {
                        let text = text(only);
                        let (subject, body) = text.split_once('\n').unwrap_or((&text, ""));
                        (
                            format!("{subject} (#{number})"),
                            body.trim_start_matches('\n').to_owned(),
                        )
                    }
                    many => (
                        format!("{title} (#{number})"),
                        many.iter()
                            .map(|c| format!("* {}", text(c).replace('\n', "\n  ")))
                            .collect::<Vec<_>>()
                            .join("\n\n"),
                    ),
                }
            }
        })
    }

    /// Runs `change` on the refs and keeps what it did as a push would: ref events, the runs
    /// the plans schedule on a branch it made or moved, and the pull requests' `mergeable`
    /// unknown from now.
    fn moving_refs(&self, change: impl FnOnce()) {
        let before = self.tips();
        change();
        let changed = receive::events(&before, &self.tips(), self.clock.now());
        self.model().events.extend(changed.iter().cloned());
        self.ci_pushed(&changed);
        if !changed.is_empty() {
            self.note_pulls();
        }
    }

    fn delete_branches(&self, branches: &[String]) {
        if branches.is_empty() {
            return;
        }
        self.moving_refs(|| {
            for branch in branches {
                git_ok(
                    &self.bare,
                    &["update-ref", "-d", &format!("refs/heads/{branch}")],
                );
            }
        });
    }

    /// **The commit that merging `head` into `base` by `method` makes**, written into the bare
    /// repo with no ref moved; `None` where it conflicts (or a rebase meets a merge commit).
    fn build(
        &self,
        base: &str,
        head: &str,
        method: MergeMethod,
        text: &(String, String),
    ) -> Option<String> {
        let bare = &self.bare;
        let now = self.clock.now();
        match method {
            MergeMethod::Merge => {
                let tree = git::merge_tree(bare, base, head)?;
                Some(git::commit(bare, &tree, &[base, head], &message(text), now))
            }
            MergeMethod::Squash => {
                let tree = git::merge_tree(bare, base, head)?;
                Some(git::commit(bare, &tree, &[base], &message(text), now))
            }
            MergeMethod::Rebase => {
                if git::has_merge_commits(bare, base, head) {
                    return None;
                }
                let mut onto = base.to_owned();
                for c in git::commits(bare, base, head) {
                    let sha = c["sha"].as_str()?;
                    let parent = c["parents"][0]["sha"].as_str()?;
                    let tree = git::merge_tree_based(bare, parent, &onto, sha)?;
                    let said = c["commit"]["message"].as_str().unwrap_or_default();
                    onto = git::commit(bare, &tree, &[&onto], said.trim_end(), now);
                }
                Some(onto)
            }
        }
    }

    /// **Lands `sha`**, the commit a merge of pull request `number` made: its base branch moves
    /// to it, the pull request is merged and closed with its two timeline events, the issues its
    /// body closes are closed as `completed` where the base is the default branch
    /// ([`super::model::Repo::close_what_it_closes`]), and its head branch is deleted where the
    /// repository says so. A deleted head takes the open pull
    /// requests based on it to the merged one's base ([`Self::retarget`]).
    fn land(&self, number: u64, sha: &str) {
        let now = self.clock.now();
        let (base, head, base_before, delete) = {
            let tips = self.note_pulls();
            let model = self.model();
            let pull = model.github.items[&number]
                .pull
                .as_ref()
                .expect("a pull request");
            (
                pull.base.clone(),
                pull.head.clone(),
                tips.get(&pull.base).cloned().unwrap_or_default(),
                model.github.delete_branch_on_merge,
            )
        };
        {
            let mut model = self.model();
            let repo = &mut model.github;
            if let Some(item) = repo.items.get_mut(&number) {
                item.state = State::Closed;
                item.closed_at = Some(now);
                if let Some(pull) = item.pull.as_mut() {
                    pull.merged = Some(Merged {
                        at: now,
                        sha: sha.to_owned(),
                        base_before: base_before.clone(),
                    });
                }
            }
            repo.event(number, now, EventKind::Merged(sha.to_owned()));
            repo.event(number, now, EventKind::Closed(None));
            repo.close_what_it_closes(number, now);
        }
        self.moving_refs(|| {
            git_ok(
                &self.bare,
                &[
                    "update-ref",
                    &format!("refs/heads/{base}"),
                    sha,
                    &base_before,
                ],
            );
        });
        if delete {
            self.retarget(&head, &base);
            self.delete_branches(&[head]);
        }
    }

    /// **The open pull requests based on `from` are based on `to` from now**, each with a
    /// `base_ref_changed` event, as GitHub retargets the pull requests stacked on a head that a
    /// merge deletes. Their files, commits and `mergeable` then read against `to`.
    fn retarget(&self, from: &str, to: &str) {
        let now = self.clock.now();
        let mut model = self.model();
        let repo = &mut model.github;
        let stacked: Vec<u64> = repo
            .items
            .values()
            .filter(|i| i.state == State::Open)
            .filter(|i| i.pull.as_ref().is_some_and(|p| p.base == from))
            .map(|i| i.number)
            .collect();
        for number in stacked {
            if let Some(pull) = repo.items.get_mut(&number).and_then(|i| i.pull.as_mut()) {
                to.clone_into(&mut pull.base);
            }
            repo.event(number, now, EventKind::BaseRefChanged);
        }
    }

    // ---- REST ----

    /// `PUT pulls/{n}/merge`.
    pub(super) fn pull_merge(&self, number: u64, req: &Req) -> Reply {
        if !self.is_pull(number) {
            return not_found(PULL_MERGE);
        }
        let body = match req.json() {
            Ok(b) => b,
            Err(reply) => return reply,
        };
        let method = match body["merge_method"].as_str() {
            None => MergeMethod::Merge,
            Some(name) => match MergeMethod::parse(name) {
                Some(method) => method,
                // Unverified: the refusal of a method GitHub has none of waits for a capture.
                None => {
                    return invalid(
                        PULL_MERGE,
                        json!({"resource": "PullRequest", "field": "merge_method", "code": "invalid", "value": name}),
                    );
                }
            },
        };
        let tips = self.note_pulls();
        let (open, draft, base, head_sha, required) = {
            let model = self.model();
            let item = &model.github.items[&number];
            let pull = item.pull.as_ref().expect("a pull request");
            (
                item.state == State::Open && pull.merged.is_none(),
                pull.draft,
                pull.base.clone(),
                pull.head_sha.clone(),
                model.github.queue_required.contains(&pull.base),
            )
        };
        if required {
            return error(
                405,
                "Repository rule violations found\n\nChanges must be made through the merge queue\n\n",
                PULL_MERGE,
                None,
            );
        }
        if !open || draft {
            return error(405, "Pull Request is not mergeable", PULL_MERGE, None);
        }
        // A `sha` that is not a string is GitHub's schema refusal, and pins nothing. Unverified:
        // the status and words wait for a capture (A7c).
        if let Some(sha) = body.get("sha")
            && !sha.is_string()
        {
            self.note_unknown(format!(
                "PUT api.github.com/repos/acme/app/{}?sha",
                req.rest
            ));
            return error(
                422,
                &format!("Invalid request.\n\nFor 'properties/sha', {sha} is not a string."),
                PULL_MERGE,
                None,
            );
        }
        if body["sha"].as_str().is_some_and(|sha| sha != head_sha) {
            return error(409, HEAD_MODIFIED, PULL_MERGE, None);
        }
        let default = self
            .default_commit_text(number, method)
            .expect("a pull request");
        let text = (
            body["commit_title"]
                .as_str()
                .map_or(default.0, str::to_owned),
            body["commit_message"]
                .as_str()
                .map_or(default.1, str::to_owned),
        );
        let base_tip = tips.get(&base).cloned().unwrap_or_default();
        let Some(sha) = self.build(&base_tip, &head_sha, method, &text) else {
            return error(405, "Pull Request is not mergeable", PULL_MERGE, None);
        };
        self.land(number, &sha);
        answer(
            200,
            &json!({"sha": sha, "merged": true, "message": "Pull Request successfully merged"}),
        )
    }

    // ---- the queue ----

    /// The entries of `base`'s queue as they read now.
    pub(crate) fn entry_views(&self, base: &str) -> Vec<EntryView> {
        let now = self.clock.now();
        let model = self.model();
        model
            .github
            .queues
            .get(base)
            .into_iter()
            .flatten()
            .enumerate()
            .map(|(i, e)| EntryView {
                id: e.id,
                number: e.number,
                base: base.to_owned(),
                position: i + 1,
                state: match &e.group {
                    None => "QUEUED",
                    Some(g) => match if now <= g.at {
                        Checks::Waiting
                    } else {
                        model.ci.group_checks(&g.sha, now)
                    } {
                        Checks::Waiting => "AWAITING_CHECKS",
                        Checks::Green => "MERGEABLE",
                        Checks::Red => "UNMERGEABLE",
                    },
                },
                at: e.at,
                head_sha: e.head_sha.clone(),
                group: e.group.clone(),
            })
            .collect()
    }

    /// The queue entry of pull request `number`, if it is in one.
    pub(crate) fn queue_entry_of(&self, number: u64) -> Option<EntryView> {
        let base = {
            let model = self.model();
            model
                .github
                .queues
                .iter()
                .find(|(_, q)| q.iter().any(|e| e.number == number))
                .map(|(base, _)| base.clone())?
        };
        self.entry_views(&base)
            .into_iter()
            .find(|v| v.number == number)
    }

    /// **`enqueuePullRequest`**: pull request `number` joins its base's queue, only while its
    /// head is `expected` where that is given. The refusals are unverified (A7c) but the
    /// head's own is GitHub's words for a merge.
    pub(crate) fn queue_enqueue(
        &self,
        number: u64,
        expected: Option<&str>,
    ) -> Result<EntryView, String> {
        let tips = self.note_pulls();
        let now = self.clock.now();
        let (base, head_sha) = {
            let model = self.model();
            let item = model
                .github
                .items
                .get(&number)
                .filter(|i| i.pull.is_some())
                .ok_or_else(|| {
                    format!("Could not resolve to a PullRequest with the number of {number}.")
                })?;
            let pull = item.pull.as_ref().expect("a pull request");
            if pull.merged.is_some() {
                return Err("Pull request is already merged".to_owned());
            }
            if item.state != State::Open {
                return Err("Pull request is closed".to_owned());
            }
            if pull.draft {
                return Err("Pull request is still a draft".to_owned());
            }
            if !model.github.queue_required.contains(&pull.base) {
                return Err("Merge queue is not enabled for this branch".to_owned());
            }
            if model
                .github
                .queues
                .values()
                .flatten()
                .any(|e| e.number == number)
            {
                return Err("Pull request is already in the merge queue".to_owned());
            }
            (pull.base.clone(), pull.head_sha.clone())
        };
        if expected.is_some_and(|sha| sha != head_sha) {
            return Err(HEAD_MODIFIED.to_owned());
        }
        if let Some(unmet) = self.unmet_check(number) {
            return Err(unmet);
        }
        let base_tip = tips.get(&base).cloned().unwrap_or_default();
        if git::merge_tree(&self.bare, &base_tip, &head_sha).is_none() {
            return Err("Pull request is not mergeable".to_owned());
        }
        {
            let mut model = self.model();
            let repo = &mut model.github;
            let id = repo.id();
            repo.queues.entry(base.clone()).or_default().push(Entry {
                id,
                number,
                head_sha,
                at: now,
                group: None,
            });
            repo.event(number, now, EventKind::AddedToMergeQueue);
        }
        self.queue_entry_of(number)
            .ok_or_else(|| "the entry was not kept".to_owned())
    }

    /// **`dequeuePullRequest`**: pull request `number` leaves its queue; the entry it had.
    pub(crate) fn queue_dequeue(&self, number: u64) -> Result<EntryView, String> {
        let view = self
            .queue_entry_of(number)
            .ok_or_else(|| "Pull request is not in the merge queue".to_owned())?;
        self.queue_drop(&view.base, view.position - 1, "REMOVED_BY_USER");
        Ok(view)
    }

    /// Drops entry `index` of `base`'s queue with `reason` on its timeline, and the groups of
    /// the entries behind it, which were built on its group.
    fn queue_drop(&self, base: &str, index: usize, reason: &str) {
        let now = self.clock.now();
        let doomed = {
            let mut model = self.model();
            let repo = &mut model.github;
            let Some(queue) = repo.queues.get_mut(base) else {
                return;
            };
            if index >= queue.len() {
                return;
            }
            let dropped = queue.remove(index);
            let mut doomed: Vec<String> = dropped.group.into_iter().map(|g| g.branch).collect();
            for entry in queue.iter_mut().skip(index) {
                doomed.extend(entry.group.take().map(|g| g.branch));
            }
            repo.event(
                dropped.number,
                now,
                EventKind::RemovedFromMergeQueue(reason.to_owned()),
            );
            doomed
        };
        self.delete_branches(&doomed);
    }

    /// Writes `base`'s queue's groups anew from entry `from` on.
    fn queue_reset(&self, base: &str, from: usize) {
        let doomed: Vec<String> = {
            let mut model = self.model();
            let Some(queue) = model.github.queues.get_mut(base) else {
                return;
            };
            queue
                .iter_mut()
                .skip(from)
                .filter_map(|e| e.group.take().map(|g| g.branch))
                .collect()
        };
        self.delete_branches(&doomed);
    }

    /// **Moves every queue as far as the clock allows**; see the module's description.
    pub(crate) fn settle_queue(&self) {
        let bases: Vec<String> = {
            let model = self.model();
            model
                .github
                .queues
                .iter()
                .filter(|(_, q)| !q.is_empty())
                .map(|(base, _)| base.clone())
                .collect()
        };
        for base in bases {
            self.note_pulls();
            // Each step changes the queue (a drop, a merge or a group written) or ends it: more
            // steps than entries and their groups could never make.
            for _ in 0..10_000 {
                if !self.settle_step(&base) {
                    break;
                }
            }
        }
    }

    /// One change to `base`'s queue; `false` where it has settled.
    fn settle_step(&self, base: &str) -> bool {
        let now = self.clock.now();
        let base_tip = self.tip(base).unwrap_or_default();
        let (entries, method) = {
            let model = self.model();
            let entries = model.github.queues.get(base).cloned().unwrap_or_default();
            (entries, model.github.queue_method)
        };
        // An entry whose pull request closed, or whose head moved, leaves the queue.
        for (i, entry) in entries.iter().enumerate() {
            let reason = {
                let model = self.model();
                let item = &model.github.items[&entry.number];
                let pull = item.pull.as_ref().expect("a pull request");
                if item.state != State::Open {
                    Some("PULL_REQUEST_CLOSED")
                } else if pull.head_sha != entry.head_sha {
                    Some("HEAD_BRANCH_PUSHED")
                } else {
                    None
                }
            };
            if let Some(reason) = reason {
                self.queue_drop(base, i, reason);
                return true;
            }
        }
        // A base that moved some other way makes the groups stale.
        if entries
            .first()
            .and_then(|e| e.group.as_ref())
            .is_some_and(|g| g.parent != base_tip)
        {
            self.queue_reset(base, 0);
            return true;
        }
        // The front entry's group: red drops it, green merges it.
        if let Some(entry) = entries.first()
            && let Some(group) = &entry.group
            && now > group.at
        {
            let checks = self.model().ci.group_checks(&group.sha, now);
            match checks {
                Checks::Red => {
                    self.queue_drop(base, 0, "CI_FAILURE");
                    return true;
                }
                Checks::Green => {
                    self.land(entry.number, &group.sha);
                    if let Some(queue) = self.model().github.queues.get_mut(base) {
                        queue.remove(0);
                    }
                    self.delete_branches(std::slice::from_ref(&group.branch));
                    return true;
                }
                Checks::Waiting => {}
            }
        }
        // Groups for the entries that have none, in order, each once the clock has moved past
        // its enqueueing.
        for (i, entry) in entries.iter().enumerate() {
            if entry.group.is_some() {
                continue;
            }
            if now <= entry.at {
                return false;
            }
            let parent = match i {
                0 => base_tip.clone(),
                _ => match &entries[i - 1].group {
                    Some(g) => g.sha.clone(),
                    None => return false,
                },
            };
            let default = self
                .default_commit_text(entry.number, method)
                .expect("a pull request");
            let Some(sha) = self.build(&parent, &entry.head_sha, method, &default) else {
                self.queue_drop(base, i, "MERGE_CONFLICT");
                return true;
            };
            // Unverified: that the suffix is the commit the group was built on (A7c).
            let branch = format!("gh-readonly-queue/{base}/pr-{}-{parent}", entry.number);
            self.moving_refs(|| {
                git_ok(
                    &self.bare,
                    &["update-ref", &format!("refs/heads/{branch}"), &sha],
                );
            });
            if let Some(queue) = self.model().github.queues.get_mut(base)
                && let Some(kept) = queue.iter_mut().find(|e| e.id == entry.id)
            {
                kept.group = Some(Group {
                    branch,
                    sha,
                    parent,
                    at: now,
                });
            }
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests;
