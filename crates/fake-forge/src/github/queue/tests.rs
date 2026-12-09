// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Merging by method and the merge queue, each driven through [`Upstream::send`] as the listener
//! drives the fake. Time is the fake's own clock: no test reads or waits on the wall.

use std::time::Duration;

use serde_json::{Value, json};

use super::super::tests::Fx;
use crate::{Conclusion, Job, MergeMethod, Plan};

const GRAPHQL: &str = "https://api.github.com/graphql";

impl Fx {
    fn queue_gql(&self, query: &str) -> Value {
        let body = json!({"query": query, "variables": {}});
        let answer = self.send("POST", GRAPHQL, vec![], body.to_string().as_bytes());
        assert_eq!(answer.status, 200, "{}", answer.body);
        answer.body
    }

    fn wait(&self, secs: u64) {
        self.forge.clock().advance(Duration::from_secs(secs));
    }

    fn merge(&self, number: u64, body: &Value) -> super::super::tests::Answer {
        self.call("PUT", &format!("pulls/{number}/merge"), body)
    }

    /// A pull request #n from a new branch `name` that changes `file`.
    fn pull_from(&self, name: &str, file: &str) -> u64 {
        self.branch(name, file, name);
        self.open_pull(name)
    }

    /// A queue on `main` whose group checks `outcome` after `takes` seconds.
    fn queue_on_main(&self, outcome: Conclusion, takes: u64) {
        self.forge.merge_queue().require("main");
        self.forge.ci().on_push(
            "gh-readonly-queue/*",
            Plan::new("merge group")
                .job(Job::new("check", outcome).takes(Duration::from_secs(takes))),
        );
    }

    fn events_of(&self, number: u64) -> Vec<Value> {
        let timeline = self.get(&format!("issues/{number}/timeline"));
        assert_eq!(timeline.status, 200, "{}", timeline.body);
        timeline.body.as_array().unwrap().clone()
    }

    fn event_names(&self, number: u64) -> Vec<String> {
        self.events_of(number)
            .iter()
            .map(|e| e["event"].as_str().unwrap().to_owned())
            .collect()
    }

    fn commit_message(&self, sha: &str) -> String {
        let out = purlis_core::worktree::git::run_with_input(
            self.forge.bare(),
            &["--git-dir=.", "cat-file", "commit", sha],
            Vec::new(),
            Duration::from_secs(60),
        )
        .expect("git ran");
        let all = String::from_utf8_lossy(&out.out).into_owned();
        let (_, message) = all.split_once("\n\n").unwrap_or(("", ""));
        message.trim_end().to_owned()
    }

    fn parents(&self, sha: &str) -> Vec<String> {
        let out = purlis_core::worktree::git::run_with_input(
            self.forge.bare(),
            &["--git-dir=.", "rev-list", "--parents", "-n", "1", sha],
            Vec::new(),
            Duration::from_secs(60),
        )
        .expect("git ran");
        String::from_utf8_lossy(&out.out)
            .split_whitespace()
            .skip(1)
            .map(str::to_owned)
            .collect()
    }
}

// ---- merge by method ----

#[test]
fn a_merge_by_each_method_moves_the_base_closes_the_pull_and_writes_githubs_default_text() {
    for (method, parents, message) in [
        (
            "merge",
            2,
            "Merge pull request #1 from acme/fix\n\nPull fix",
        ),
        ("squash", 1, "change fix.txt (#1)"),
        ("rebase", 1, "change fix.txt"),
    ] {
        let fx = Fx::new();
        let before = fx.forge.tip("main").unwrap();
        let fix = fx.branch("fix", "fix.txt", "fixed");
        assert_eq!(fx.open_pull("fix"), 1);

        let merged = fx.merge(1, &json!({"merge_method": method}));
        assert_eq!(merged.status, 200, "{method}: {}", merged.body);
        assert_eq!(merged.body["merged"], true);
        assert_eq!(merged.body["message"], "Pull Request successfully merged");
        let sha = merged.body["sha"].as_str().unwrap().to_owned();
        assert_eq!(
            fx.forge.tip("main").as_deref(),
            Some(sha.as_str()),
            "{method}"
        );
        assert_eq!(fx.parents(&sha).len(), parents, "{method}");
        assert_eq!(fx.parents(&sha)[0], before, "{method}: on the old base");
        assert_eq!(fx.commit_message(&sha), message, "{method}");
        if method == "merge" {
            assert_eq!(fx.parents(&sha)[1], fix);
        }

        let pull = fx.get("pulls/1").body;
        assert_eq!(pull["state"], "closed", "{method}");
        assert_eq!(pull["merged"], true);
        assert_eq!(pull["merge_commit_sha"], sha.as_str());
        assert_eq!(pull["merged_at"], pull["closed_at"]);
        assert_eq!(pull["merged_by"]["login"], "octocat");
        assert_eq!(pull["mergeable"], Value::Null, "nothing left to compute");
        assert_eq!(
            pull["changed_files"], 1,
            "the diff it had, kept after the merge"
        );
        assert_eq!(pull["head"]["sha"], fix.as_str());
        assert_eq!(fx.event_names(1), ["merged", "closed"], "{method}");
        assert_eq!(fx.events_of(1)[0]["commit_id"], sha.as_str());
        let listed = fx.get("pulls?state=closed").body;
        assert_eq!(listed[0]["merged_at"], pull["merged_at"], "{method}");
        fx.no_unknown();
    }
}

#[test]
fn the_default_text_of_a_squash_is_the_commits_of_a_pull_with_several() {
    let fx = Fx::new();
    let main = fx.forge.tip("main").unwrap();
    let a = fx.commit(&main, "a.txt", "a");
    let b = fx.commit(&a, "b.txt", "b");
    fx.set("two", &b);
    assert_eq!(fx.open_pull("two"), 1);

    assert_eq!(
        fx.forge.default_commit_text(1, MergeMethod::Squash),
        Some((
            "Pull two (#1)".to_owned(),
            "* change a.txt\n\n* change b.txt".to_owned()
        ))
    );
    assert_eq!(
        fx.forge.default_commit_text(1, MergeMethod::Merge),
        fx.forge.default_merge_commit_text(1)
    );
    assert_eq!(
        fx.forge.default_commit_text(1, MergeMethod::Rebase),
        Some((String::new(), String::new()))
    );
    assert_eq!(fx.forge.default_commit_text(9, MergeMethod::Squash), None);

    let merged = fx.merge(1, &json!({"merge_method": "rebase"}));
    assert_eq!(merged.status, 200, "{}", merged.body);
    let tip = fx.forge.tip("main").unwrap();
    assert_eq!(
        fx.commit_message(&tip),
        "change b.txt",
        "each commit replayed"
    );
    let parent = &fx.parents(&tip)[0];
    assert_eq!(fx.commit_message(parent), "change a.txt");
    assert_eq!(fx.parents(parent), [main]);
}

#[test]
fn a_merge_that_sends_its_own_text_writes_it() {
    let fx = Fx::new();
    fx.pull_from("fix", "fix.txt");
    let merged = fx.merge(
        1,
        &json!({"merge_method": "squash", "commit_title": "Fix it", "commit_message": "For good."}),
    );
    assert_eq!(merged.status, 200, "{}", merged.body);
    let tip = fx.forge.tip("main").unwrap();
    assert_eq!(fx.commit_message(&tip), "Fix it\n\nFor good.");
}

#[test]
fn a_merge_is_refused_in_githubs_words_and_changes_nothing() {
    let fx = Fx::new();
    let fix = fx.branch("fix", "fix.txt", "fixed");
    assert_eq!(fx.open_pull("fix"), 1);
    fx.branch("clash", "README.md", "mine");
    assert_eq!(fx.open_pull("clash"), 2);
    // `main` moves under #2: the two now conflict on README.md.
    let main = fx.forge.tip("main").unwrap();
    let moved = fx.commit(&main, "README.md", "theirs");
    fx.set("main", &moved);
    let draft = fx.call(
        "POST",
        "pulls",
        &json!({"title": "d", "head": "fix", "base": "main", "draft": true}),
    );
    assert_eq!(
        draft.status, 422,
        "one open pull request per head: {}",
        draft.body
    );
    fx.branch("wip", "wip.txt", "w");
    let made = fx.call(
        "POST",
        "pulls",
        &json!({"title": "wip", "head": "wip", "base": "main", "draft": true}),
    );
    assert_eq!(made.status, 201, "{}", made.body);
    let wip = made.body["number"].as_u64().unwrap();

    let stale = fx.merge(1, &json!({"sha": "0".repeat(40)}));
    assert_eq!(stale.status, 409, "{}", stale.body);
    assert_eq!(stale.body["message"], super::HEAD_MODIFIED);
    let same = fx.merge(1, &json!({"sha": fix, "merge_method": "bogus"}));
    assert_eq!(same.status, 422, "{}", same.body);
    let conflict = fx.merge(2, &json!({}));
    assert_eq!(conflict.status, 405, "{}", conflict.body);
    assert_eq!(conflict.body["message"], "Pull Request is not mergeable");
    let drafted = fx.merge(wip, &json!({}));
    assert_eq!(drafted.status, 405, "{}", drafted.body);
    assert_eq!(fx.merge(99, &json!({})).status, 404);
    assert_eq!(fx.forge.tip("main").unwrap(), moved, "nothing was merged");
    assert_eq!(fx.get("pulls/1").body["merged"], false);

    // Merged once, it is not mergeable again, and it cannot be reopened.
    assert_eq!(fx.merge(1, &json!({"sha": fix})).status, 200);
    let again = fx.merge(1, &json!({}));
    assert_eq!(again.status, 405, "{}", again.body);
    let reopened = fx.call("PATCH", "pulls/1", &json!({"state": "open"}));
    assert_eq!(
        super::super::tests::validation(&reopened)["message"],
        "Cannot reopen a merged pull request"
    );
    assert_eq!(fx.get("pulls/1").body["state"], "closed");
    fx.no_unknown();
}

#[test]
fn the_head_branch_is_deleted_after_a_merge_only_where_the_repo_says_so() {
    let keeps = Fx::new();
    let fix = keeps.branch("fix", "fix.txt", "fixed");
    keeps.open_pull("fix");
    assert_eq!(keeps.merge(1, &json!({})).status, 200);
    assert_eq!(keeps.forge.tip("fix").as_deref(), Some(fix.as_str()));

    let deletes = Fx::new();
    deletes.forge.set_delete_branch_on_merge(true);
    let fix = deletes.branch("fix", "fix.txt", "fixed");
    deletes.open_pull("fix");
    assert_eq!(deletes.merge(1, &json!({})).status, 200);
    assert_eq!(deletes.forge.tip("fix"), None, "the head branch is gone");
    assert!(
        deletes.forge.events().iter().any(|e| e.branch == "fix"
            && matches!(&e.change, crate::Change::Deleted { was } if *was == fix)),
        "a ref event for the deletion"
    );
    let pull = deletes.get("pulls/1").body;
    assert_eq!(
        pull["head"]["sha"],
        fix.as_str(),
        "the head sha it had is kept"
    );
    assert_eq!(pull["merged"], true);
}

// ---- the queue ----

#[test]
fn an_enqueued_pull_request_merges_once_its_group_is_green() {
    let fx = Fx::new();
    fx.queue_on_main(Conclusion::Success, 30);
    let before = fx.forge.tip("main").unwrap();
    let head = fx.branch("fix", "fix.txt", "fixed");
    fx.open_pull("fix");

    fx.forge.merge_queue().enqueue(1).unwrap();
    let queue = fx.forge.merge_queue();
    assert_eq!(
        queue.entries("main"),
        [crate::QueueEntry {
            pr: 1,
            position: 1,
            state: "QUEUED",
            group_branch: None
        }],
        "no group until the clock has moved"
    );

    fx.wait(1);
    let entries = queue.entries("main");
    let branch = format!("gh-readonly-queue/main/pr-1-{before}");
    assert_eq!(entries[0].state, "AWAITING_CHECKS");
    assert_eq!(entries[0].group_branch.as_deref(), Some(branch.as_str()));
    let group = fx.forge.tip(&branch).expect("the merge group's branch");
    assert_eq!(fx.parents(&group), [before.clone(), head.clone()]);
    assert_eq!(fx.forge.tip("main").unwrap(), before, "not merged yet");
    let runs = fx.get(&format!("actions/runs?head_sha={group}"));
    assert_eq!(
        runs.body["total_count"], 0,
        "the plan's first tick has not come"
    );

    fx.wait(20);
    assert_eq!(queue.entries("main")[0].state, "AWAITING_CHECKS", "running");
    assert_eq!(fx.get("pulls/1").body["merged"], false);

    fx.wait(60);
    assert_eq!(queue.entries("main"), [], "merged and gone from the queue");
    assert_eq!(
        fx.forge.tip("main").unwrap(),
        group,
        "the base is the group's commit"
    );
    assert_eq!(fx.forge.tip(&branch), None, "the group's branch is deleted");
    let pull = fx.get("pulls/1").body;
    assert_eq!(pull["merged"], true);
    assert_eq!(pull["merge_commit_sha"], group.as_str());
    assert_eq!(
        fx.event_names(1),
        ["added_to_merge_queue", "merged", "closed"]
    );
    fx.no_unknown();
}

#[test]
fn a_red_group_drops_its_pull_request_with_the_reason_on_the_timeline() {
    let fx = Fx::new();
    fx.queue_on_main(Conclusion::Failure, 30);
    let before = fx.forge.tip("main").unwrap();
    fx.branch("fix", "fix.txt", "fixed");
    fx.open_pull("fix");
    fx.forge.merge_queue().enqueue(1).unwrap();
    fx.wait(1);
    let queue = fx.forge.merge_queue();
    let branch = format!("gh-readonly-queue/main/pr-1-{before}");
    assert!(fx.forge.tip(&branch).is_some() || !queue.entries("main").is_empty());

    fx.wait(60);
    assert_eq!(queue.entries("main"), [], "dropped");
    assert_eq!(fx.forge.tip("main").unwrap(), before, "nothing merged");
    assert_eq!(fx.forge.tip(&branch), None, "the group's branch is deleted");
    let pull = fx.get("pulls/1").body;
    assert_eq!(pull["state"], "open");
    assert_eq!(pull["merged"], false);
    let events = fx.events_of(1);
    let dropped = events
        .iter()
        .find(|e| e["event"] == "removed_from_merge_queue")
        .expect("a removed_from_merge_queue event");
    assert_eq!(dropped["reason"], "CI_FAILURE");
    assert_eq!(
        fx.event_names(1),
        ["added_to_merge_queue", "removed_from_merge_queue"]
    );
}

#[test]
fn a_dequeue_removes_the_entry_the_rest_renumber_and_their_groups_are_written_anew() {
    let fx = Fx::new();
    fx.queue_on_main(Conclusion::Success, 600);
    for n in 1..=3 {
        fx.pull_from(&format!("p{n}"), &format!("f{n}.txt"));
    }
    let queue = fx.forge.merge_queue();
    for n in 1..=3 {
        queue.enqueue(n).unwrap();
    }
    fx.wait(1);
    let states = |q: &[crate::QueueEntry]| q.iter().map(|e| (e.pr, e.position)).collect::<Vec<_>>();
    let before = queue.entries("main");
    assert_eq!(states(&before), [(1, 1), (2, 2), (3, 3)]);
    assert!(
        before
            .iter()
            .all(|e| e.state == "AWAITING_CHECKS" && e.group_branch.is_some())
    );
    // A group's branch is named for the commit it was built on: the base's tip, or the group
    // before it.
    let group_of = |n: u64| {
        let entries = queue.entries("main");
        let branch = entries.iter().find(|e| e.pr == n)?.group_branch.clone()?;
        fx.forge.tip(&branch)
    };
    let main = fx.forge.tip("main").unwrap();
    let names: Vec<String> = before
        .iter()
        .map(|e| e.group_branch.clone().unwrap())
        .collect();
    assert_eq!(names[0], format!("gh-readonly-queue/main/pr-1-{main}"));
    assert_eq!(
        names[1],
        format!("gh-readonly-queue/main/pr-2-{}", group_of(1).unwrap())
    );
    assert_eq!(
        fx.parents(&group_of(3).unwrap())[0],
        group_of(2).unwrap(),
        "a group is built on the group before it"
    );

    queue.dequeue(2).unwrap();
    assert_eq!(
        states(&queue.entries("main")),
        [(1, 1), (3, 2)],
        "renumbered"
    );
    assert_eq!(group_of(2), None, "the dequeued group is gone");
    assert_eq!(
        fx.parents(&group_of(3).unwrap())[0],
        group_of(1).unwrap(),
        "#3 now stacks on #1"
    );
    let events = fx.events_of(2);
    assert_eq!(events.last().unwrap()["event"], "removed_from_merge_queue");
    assert_eq!(events.last().unwrap()["reason"], "REMOVED_BY_USER");
    assert_eq!(fx.get("pulls/2").body["state"], "open");
    assert!(queue.dequeue(2).is_err(), "no longer in a queue");
}

#[test]
fn the_entry_at_the_front_merges_and_those_behind_move_up() {
    let fx = Fx::new();
    fx.queue_on_main(Conclusion::Success, 30);
    fx.pull_from("p1", "f1.txt");
    fx.pull_from("p2", "f2.txt");
    let queue = fx.forge.merge_queue();
    queue.enqueue(1).unwrap();
    fx.wait(1);
    assert_eq!(
        queue.entries("main").len(),
        1,
        "#1's group is written at 1; its checks run to 41"
    );
    fx.wait(29);
    queue.enqueue(2).unwrap();
    fx.wait(1);
    assert_eq!(
        queue.entries("main").len(),
        2,
        "#2 has just been grouped, on #1's group"
    );

    fx.wait(15);
    let entries = queue.entries("main");
    assert_eq!(entries.len(), 1, "#1 merged at 46");
    assert_eq!((entries[0].pr, entries[0].position), (2, 1));
    assert_eq!(entries[0].state, "AWAITING_CHECKS");
    assert_eq!(fx.get("pulls/1").body["merged"], true);
    assert_eq!(fx.get("pulls/2").body["merged"], false);

    fx.wait(120);
    assert_eq!(queue.entries("main"), []);
    let tip = fx.forge.tip("main").unwrap();
    assert_eq!(fx.get("pulls/2").body["merge_commit_sha"], tip.as_str());
    let first = fx.get("pulls/1").body["merge_commit_sha"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(fx.parents(&tip)[0], first, "#2's merge is on #1's");
}

#[test]
fn a_group_that_conflicts_with_the_one_before_drops_with_merge_conflict() {
    let fx = Fx::new();
    fx.queue_on_main(Conclusion::Success, 600);
    fx.pull_from("a", "same.txt");
    fx.pull_from("b", "same.txt");
    let queue = fx.forge.merge_queue();
    queue.enqueue(1).unwrap();
    queue.enqueue(2).unwrap();
    fx.wait(1);

    let entries = queue.entries("main");
    assert_eq!(entries.iter().map(|e| e.pr).collect::<Vec<_>>(), [1]);
    let events = fx.events_of(2);
    assert_eq!(events.last().unwrap()["event"], "removed_from_merge_queue");
    assert_eq!(events.last().unwrap()["reason"], "MERGE_CONFLICT");
}

#[test]
fn a_head_that_moves_or_a_pull_that_closes_leaves_the_queue_and_a_moved_base_regroups() {
    let fx = Fx::new();
    fx.queue_on_main(Conclusion::Success, 600);
    fx.pull_from("a", "a.txt");
    fx.pull_from("b", "b.txt");
    fx.pull_from("c", "c.txt");
    let queue = fx.forge.merge_queue();
    for n in 1..=3 {
        queue.enqueue(n).unwrap();
    }
    fx.wait(1);
    assert_eq!(queue.entries("main").len(), 3);

    // #1's head moves.
    let a = fx.forge.tip("a").unwrap();
    let moved = fx.commit(&a, "a.txt", "again");
    fx.set("a", &moved);
    assert_eq!(
        queue
            .entries("main")
            .iter()
            .map(|e| e.pr)
            .collect::<Vec<_>>(),
        [2, 3]
    );
    assert_eq!(
        fx.events_of(1).last().unwrap()["reason"],
        "HEAD_BRANCH_PUSHED"
    );

    // #2 is closed.
    let closed = fx.call("PATCH", "pulls/2", &json!({"state": "closed"}));
    assert_eq!(closed.status, 200, "{}", closed.body);
    assert_eq!(
        queue
            .entries("main")
            .iter()
            .map(|e| e.pr)
            .collect::<Vec<_>>(),
        [3]
    );
    assert_eq!(
        fx.events_of(2).last().unwrap()["reason"],
        "PULL_REQUEST_CLOSED"
    );

    // The base moves some other way: #3's group is written anew on the new tip.
    fx.wait(1);
    let old_group = queue.entries("main")[0].group_branch.clone().unwrap();
    let old_sha = fx.forge.tip(&old_group).unwrap();
    let main = fx.forge.tip("main").unwrap();
    let new_main = fx.commit(&main, "other.txt", "x");
    fx.set("main", &new_main);
    fx.wait(1);
    let entries = queue.entries("main");
    assert_eq!(entries.len(), 1);
    assert_eq!(
        entries[0].group_branch.as_deref(),
        Some(format!("gh-readonly-queue/main/pr-3-{new_main}").as_str()),
        "a regrouped entry's branch is named for its new parent"
    );
    assert_ne!(entries[0].group_branch.as_deref(), Some(old_group.as_str()));
    assert!(
        fx.forge.tip(&old_group).is_none(),
        "the old group's branch is gone"
    );
    let new_sha = fx
        .forge
        .tip(entries[0].group_branch.as_ref().unwrap())
        .unwrap();
    assert_ne!(new_sha, old_sha);
    assert_eq!(fx.parents(&new_sha)[0], new_main, "built on the new base");
}

#[test]
fn an_enqueue_is_refused_in_words_where_the_pull_cannot_be_queued() {
    let fx = Fx::new();
    fx.pull_from("a", "a.txt");
    let queue = fx.forge.merge_queue();
    assert_eq!(
        queue.enqueue(1),
        Err("Merge queue is not enabled for this branch".to_owned()),
        "no ruleset requires a queue on main"
    );
    queue.require("main");
    assert_eq!(
        queue.enqueue(7),
        Err("Could not resolve to a PullRequest with the number of 7.".to_owned())
    );
    queue.enqueue(1).unwrap();
    assert_eq!(
        queue.enqueue(1),
        Err("Pull request is already in the merge queue".to_owned())
    );
    fx.branch("clash", "a.txt", "different");
    let main = fx.forge.tip("main").unwrap();
    let moved = fx.commit(&main, "a.txt", "theirs");
    fx.set("main", &moved);
    assert_eq!(fx.open_pull("clash"), 2);
    assert_eq!(
        queue.enqueue(2),
        Err("Pull request is not mergeable".to_owned())
    );

    let closed = Fx::new();
    closed.pull_from("a", "a.txt");
    closed.forge.merge_queue().require("main");
    closed.call("PATCH", "pulls/1", &json!({"state": "closed"}));
    assert_eq!(
        closed.forge.merge_queue().enqueue(1),
        Err("Pull request is closed".to_owned())
    );
}

#[test]
fn a_base_that_requires_the_queue_refuses_a_direct_merge() {
    let fx = Fx::new();
    fx.pull_from("a", "a.txt");
    fx.forge.merge_queue().require("main");
    let refused = fx.merge(1, &json!({}));
    assert_eq!(refused.status, 405, "{}", refused.body);
    assert!(
        refused.body["message"]
            .as_str()
            .unwrap()
            .contains("Changes must be made through the merge queue"),
        "{}",
        refused.body
    );
    assert_eq!(fx.get("pulls/1").body["merged"], false);
}

#[test]
fn the_queues_method_is_how_a_group_is_merged() {
    let fx = Fx::new();
    fx.queue_on_main(Conclusion::Success, 5);
    fx.forge.merge_queue().method(MergeMethod::Squash);
    fx.pull_from("a", "a.txt");
    fx.forge.merge_queue().enqueue(1).unwrap();
    fx.wait(1);
    assert_eq!(
        fx.forge.merge_queue().entries("main").len(),
        1,
        "the group is written"
    );
    fx.wait(60);
    assert_eq!(fx.forge.merge_queue().entries("main"), []);
    let tip = fx.forge.tip("main").unwrap();
    assert_eq!(fx.parents(&tip).len(), 1, "a squash has one parent");
    assert_eq!(fx.commit_message(&tip), "change a.txt (#1)");
}

// ---- GraphQL ----

#[test]
fn the_graphql_mutations_enqueue_and_dequeue_and_pin_the_head() {
    let fx = Fx::new();
    fx.queue_on_main(Conclusion::Success, 600);
    let head = fx.branch("fix", "fix.txt", "fixed");
    fx.open_pull("fix");

    let enabled = fx.queue_gql("{ repository(owner: \"acme\", name: \"app\") { pullRequest(number: 1) { id isMergeQueueEnabled isInMergeQueue mergeQueueEntry { position } } } }");
    assert_eq!(
        enabled["data"]["repository"]["pullRequest"],
        json!({"id": "PR_1", "isMergeQueueEnabled": true, "isInMergeQueue": false, "mergeQueueEntry": null})
    );

    let stale = fx.queue_gql(&format!("mutation {{ enqueuePullRequest(input: {{pullRequestId: \"PR_1\", expectedHeadOid: \"{}\"}}) {{ mergeQueueEntry {{ position }} }} }}", "0".repeat(40)));
    assert_eq!(stale["errors"][0]["type"], "UNPROCESSABLE", "{stale:#}");
    assert_eq!(stale["errors"][0]["message"], super::HEAD_MODIFIED);
    assert_eq!(
        fx.forge.merge_queue().entries("main"),
        [],
        "a mismatched head queues nothing"
    );

    let made = fx.queue_gql(&format!("mutation {{ enqueuePullRequest(input: {{pullRequestId: \"PR_1\", expectedHeadOid: \"{head}\"}}) {{ mergeQueueEntry {{ position state headCommit {{ oid }} pullRequest {{ number isInMergeQueue }} mergeQueue {{ url }} }} }} }}"));
    assert!(made.get("errors").is_none(), "{made:#}");
    assert_eq!(
        made["data"]["enqueuePullRequest"]["mergeQueueEntry"],
        json!({
            "position": 1,
            "state": "QUEUED",
            "headCommit": {"oid": head},
            "pullRequest": {"number": 1, "isInMergeQueue": true},
            "mergeQueue": {"url": "https://github.com/acme/app/queue/main"},
        })
    );

    fx.wait(1);
    let read = fx.queue_gql("{ repository(owner: \"acme\", name: \"app\") { mergeQueue(branch: \"main\") { entries(first: 5) { totalCount nodes { position state pullRequest { number } baseCommit { oid } } } } } }");
    let entries = &read["data"]["repository"]["mergeQueue"]["entries"];
    assert_eq!(entries["totalCount"], 1, "{read:#}");
    assert_eq!(entries["nodes"][0]["state"], "AWAITING_CHECKS");
    assert_eq!(
        entries["nodes"][0]["baseCommit"]["oid"],
        fx.forge.tip("main").unwrap().as_str()
    );

    let left = fx.queue_gql("mutation { dequeuePullRequest(input: {id: \"PR_1\"}) { mergeQueueEntry { position pullRequest { number } } } }");
    assert_eq!(
        left["data"]["dequeuePullRequest"]["mergeQueueEntry"],
        json!({"position": 1, "pullRequest": {"number": 1}})
    );
    let after = fx.queue_gql(
        "mutation { dequeuePullRequest(input: {id: \"PR_1\"}) { mergeQueueEntry { position } } }",
    );
    assert_eq!(after["errors"][0]["type"], "UNPROCESSABLE", "{after:#}");
    assert_eq!(fx.forge.merge_queue().entries("main"), []);
    fx.no_unknown();
}

#[test]
fn the_graphql_merge_pins_the_head_merges_by_method_and_reads_back_as_merged() {
    let fx = Fx::new();
    let head = fx.branch("fix", "fix.txt", "fixed");
    fx.open_pull("fix");

    let stale = fx.queue_gql(&format!("mutation {{ mergePullRequest(input: {{pullRequestId: \"PR_1\", expectedHeadOid: \"{}\"}}) {{ pullRequest {{ state }} }} }}", "0".repeat(40)));
    assert_eq!(stale["errors"][0]["type"], "UNPROCESSABLE", "{stale:#}");
    assert_eq!(stale["errors"][0]["message"], super::HEAD_MODIFIED);
    assert_eq!(fx.get("pulls/1").body["merged"], false);

    let merged = fx.queue_gql(&format!("mutation {{ mergePullRequest(input: {{pullRequestId: \"PR_1\", expectedHeadOid: \"{head}\", mergeMethod: SQUASH, commitHeadline: \"Squashed\"}}) {{ pullRequest {{ state merged mergedAt mergedBy {{ login }} mergeCommit {{ oid messageHeadline parents(first: 3) {{ totalCount }} }} isInMergeQueue }} }} }}"));
    assert!(merged.get("errors").is_none(), "{merged:#}");
    let pull = &merged["data"]["mergePullRequest"]["pullRequest"];
    assert_eq!(pull["state"], "MERGED");
    assert_eq!(pull["merged"], true);
    assert_eq!(pull["mergedBy"]["login"], "octocat");
    assert_eq!(pull["mergeCommit"]["messageHeadline"], "Squashed");
    assert_eq!(pull["mergeCommit"]["parents"]["totalCount"], 1);
    assert_eq!(
        pull["mergeCommit"]["oid"],
        fx.forge.tip("main").unwrap().as_str()
    );
    assert_eq!(pull["isInMergeQueue"], false);

    let again = fx.queue_gql(
        "mutation { mergePullRequest(input: {pullRequestId: \"PR_1\"}) { pullRequest { state } } }",
    );
    assert_eq!(
        again["errors"][0]["message"],
        "Pull Request is not mergeable"
    );
    fx.no_unknown();
}

/// GitHub refuses auto-merge in a repo that does not allow it, and on a base no rule protects
/// (the forge-live run read the second on github.com, 2026-12-09); past those, and to disable
/// it, auto-merge stays unmodelled with an unknown row that says why.
#[test]
fn auto_merge_is_refused_as_github_refuses_it_and_otherwise_stays_unmodelled() {
    let fx = Fx::new();
    fx.pull_from("fix", "fix.txt");
    let enable = || {
        fx.queue_gql(
            "mutation { enablePullRequestAutoMerge(input: {pullRequestId: \"PR_1\", \
             mergeMethod: REBASE}) { clientMutationId } }",
        )
    };
    let message = |body: &Value| body["errors"][0]["message"].as_str().unwrap().to_owned();

    let not_allowed = enable();
    assert_eq!(
        message(&not_allowed),
        "Pull request Auto merge is not allowed for this repository",
        "{not_allowed:#}"
    );
    assert_eq!(not_allowed["errors"][0]["type"], "UNPROCESSABLE");

    fx.forge.set_allow_auto_merge(true);
    let repo = fx.send("GET", "https://api.github.com/repos/acme/app", vec![], b"");
    assert_eq!(repo.body["allow_auto_merge"], true, "{}", repo.body);
    let unprotected = enable();
    assert_eq!(
        message(&unprotected),
        "Pull request Protected branch rules not configured for this branch",
        "{unprotected:#}"
    );
    assert_eq!(unprotected["errors"][0]["type"], "UNPROCESSABLE");
    assert!(fx.forge.unknown().is_empty(), "{:?}", fx.forge.unknown());

    fx.forge.merge_queue().require("main");
    let on_a_rule = enable();
    assert!(message(&on_a_rule).contains("auto-merge"), "{on_a_rule:#}");
    let disabled = fx.queue_gql(
        "mutation { disablePullRequestAutoMerge(input: {pullRequestId: \"PR_1\"}) { \
         clientMutationId } }",
    );
    assert!(message(&disabled).contains("auto-merge"), "{disabled:#}");
    assert_eq!(fx.forge.unknown().len(), 2, "{:?}", fx.forge.unknown());
    assert_eq!(fx.get("pulls/1").body["auto_merge"], Value::Null);
}

// ---- review round 2 (#9034) ----

impl Fx {
    /// A pull request from `head` to `base`.
    fn open_pull_on(&self, head: &str, base: &str) -> u64 {
        let made = self.call(
            "POST",
            "pulls",
            &json!({"title": format!("Pull {head}"), "head": head, "base": base}),
        );
        assert_eq!(made.status, 201, "{}", made.body);
        made.body["number"].as_u64().unwrap()
    }

    /// `#1` from `low` to `main`, and `#2` stacked on it, from `top` to `low`.
    fn stacked(&self) {
        let low = self.branch("low", "low.txt", "low");
        assert_eq!(self.open_pull("low"), 1);
        let top = self.commit(&low, "top.txt", "top");
        self.set("top", &top);
        assert_eq!(self.open_pull_on("top", "low"), 2);
        let pull = self.get("pulls/2").body;
        assert_eq!(pull["base"]["ref"], "low");
        assert_eq!(
            self.get("pulls/2/commits").body.as_array().unwrap().len(),
            1
        );
    }

    /// What pull request #2 reads as now: its base, its files and commits, and its
    /// `mergeable` once computed.
    fn stacked_reads(&self) -> (Value, Vec<String>, usize, Value) {
        let base = self.get("pulls/2").body["base"]["ref"].clone();
        let files = self.get("pulls/2/files").body;
        let files = files
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["filename"].as_str().unwrap().to_owned())
            .collect();
        let commits = self.get("pulls/2/commits").body.as_array().unwrap().len();
        self.wait(1);
        let mergeable = self.get("pulls/2").body["mergeable"].clone();
        (base, files, commits, mergeable)
    }

    fn author_and_committer_times(&self, sha: &str) -> Vec<String> {
        let out = purlis_core::worktree::git::run_with_input(
            self.forge.bare(),
            &["--git-dir=.", "cat-file", "commit", sha],
            Vec::new(),
            Duration::from_secs(60),
        )
        .expect("git ran");
        String::from_utf8_lossy(&out.out)
            .lines()
            .filter(|l| l.starts_with("author ") || l.starts_with("committer "))
            .map(|l| {
                let words: Vec<&str> = l.split(' ').collect();
                words[words.len() - 2..].join(" ")
            })
            .collect()
    }
}

#[test]
fn a_merge_that_deletes_the_head_retargets_the_pulls_stacked_on_it_to_its_base() {
    let fx = Fx::new();
    fx.forge.set_delete_branch_on_merge(true);
    fx.stacked();

    assert_eq!(fx.merge(1, &json!({})).status, 200);
    assert_eq!(fx.forge.tip("low"), None, "the head branch is deleted");
    let (base, files, commits, mergeable) = fx.stacked_reads();
    assert_eq!(base, "main", "retargeted to the merged pull's base");
    assert_eq!(files, ["top.txt"], "the diff against main, which has #1");
    assert_eq!(commits, 1);
    assert_eq!(mergeable, true);
    let events = fx.events_of(2);
    let changed = events
        .iter()
        .find(|e| e["event"] == "base_ref_changed")
        .expect("a base_ref_changed event");
    assert_eq!(changed["actor"]["login"], "octocat");
    assert_eq!(
        fx.event_names(1),
        ["merged", "closed"],
        "none on the merged one"
    );
    fx.no_unknown();
}

#[test]
fn a_queue_merge_that_deletes_the_head_retargets_the_pulls_stacked_on_it() {
    let fx = Fx::new();
    fx.forge.set_delete_branch_on_merge(true);
    fx.queue_on_main(Conclusion::Success, 5);
    fx.stacked();

    fx.forge.merge_queue().enqueue(1).unwrap();
    fx.wait(1);
    assert_eq!(fx.forge.merge_queue().entries("main").len(), 1, "grouped");
    fx.wait(60);
    assert_eq!(fx.get("pulls/1").body["merged"], true);
    assert_eq!(fx.forge.tip("low"), None);
    let (base, files, commits, mergeable) = fx.stacked_reads();
    assert_eq!(base, "main");
    assert_eq!(files, ["top.txt"]);
    assert_eq!(commits, 1);
    assert_eq!(mergeable, true);
    assert!(
        fx.event_names(2).contains(&"base_ref_changed".to_owned()),
        "{:?}",
        fx.event_names(2)
    );
}

#[test]
fn a_merge_that_keeps_the_head_leaves_the_pulls_stacked_on_it_where_they_are() {
    let fx = Fx::new();
    fx.stacked();
    assert_eq!(fx.merge(1, &json!({})).status, 200);
    assert!(fx.forge.tip("low").is_some());
    assert_eq!(fx.get("pulls/2").body["base"]["ref"], "low");
    assert!(!fx.event_names(2).contains(&"base_ref_changed".to_owned()));
}

#[test]
fn a_closed_pull_stacked_on_a_deleted_head_keeps_its_base() {
    let fx = Fx::new();
    fx.forge.set_delete_branch_on_merge(true);
    fx.stacked();
    let closed = fx.call("PATCH", "pulls/2", &json!({"state": "closed"}));
    assert_eq!(closed.status, 200, "{}", closed.body);
    assert_eq!(fx.merge(1, &json!({})).status, 200);
    assert_eq!(fx.get("pulls/2").body["base"]["ref"], "low");
    assert!(!fx.event_names(2).contains(&"base_ref_changed".to_owned()));
}

#[test]
fn a_merge_whose_sha_is_not_a_string_is_refused_with_an_unknown_row_and_merges_nothing() {
    for sha in [json!(123), Value::Null] {
        let fx = Fx::new();
        fx.pull_from("fix", "fix.txt");
        let main = fx.forge.tip("main").unwrap();
        let refused = fx.merge(1, &json!({"sha": sha}));
        assert_eq!(refused.status, 422, "{sha}: {}", refused.body);
        assert_eq!(fx.forge.tip("main").unwrap(), main, "{sha}: nothing merged");
        assert_eq!(fx.get("pulls/1").body["merged"], false);
        assert_eq!(
            fx.forge.unknown(),
            ["PUT api.github.com/repos/acme/app/pulls/1/merge?sha"],
            "{sha}"
        );
    }
}

#[test]
fn a_git_read_settles_the_queue_so_a_fetch_sees_the_group_and_the_merge() {
    let fx = Fx::new();
    fx.queue_on_main(Conclusion::Success, 5);
    let before = fx.forge.tip("main").unwrap();
    fx.pull_from("fix", "fix.txt");
    fx.forge.merge_queue().enqueue(1).unwrap();
    fx.wait(1);

    let refs = fx.send(
        "GET",
        "https://github.com/acme/app.git/info/refs?service=git-upload-pack",
        vec![],
        b"",
    );
    assert_eq!(refs.status, 200);
    let said = refs.body.as_str().unwrap().to_owned();
    assert!(
        said.contains(&format!("refs/heads/gh-readonly-queue/main/pr-1-{before}")),
        "ls-remote sees the group: {said}"
    );

    fx.wait(60);
    let pack = fx.send(
        "POST",
        "https://github.com/acme/app.git/git-upload-pack",
        vec![],
        b"0000",
    );
    assert_eq!(pack.status, 200, "{}", pack.body);
    assert_ne!(
        fx.forge.tip("main").unwrap(),
        before,
        "a fetch's upload-pack settles the queue first"
    );
}

#[test]
fn a_plan_can_run_a_group_as_a_merge_group_event_and_push_is_the_default() {
    for (plan, event) in [
        (Plan::new("queue").merge_group(), "merge_group"),
        (Plan::new("queue"), "push"),
    ] {
        let fx = Fx::new();
        fx.forge.merge_queue().require("main");
        fx.forge.ci().on_push(
            "gh-readonly-queue/*",
            plan.job(Job::new("check", Conclusion::Success).takes(Duration::from_secs(600))),
        );
        fx.pull_from("fix", "fix.txt");
        fx.forge.merge_queue().enqueue(1).unwrap();
        fx.wait(1);
        assert_eq!(fx.forge.merge_queue().entries("main").len(), 1, "grouped");
        fx.wait(30);
        let runs = fx.get(&format!("actions/runs?event={event}"));
        assert_eq!(runs.status, 200, "{}", runs.body);
        assert_eq!(runs.body["total_count"], 1, "{event}: {}", runs.body);
        assert_eq!(runs.body["workflow_runs"][0]["event"], event);
        fx.no_unknown();
    }
}

#[test]
fn the_commits_a_merge_writes_are_dated_by_the_fakes_clock() {
    // 2026-01-01 UTC, the fake's epoch, in seconds since 1970.
    const EPOCH: u64 = 1_767_225_600;
    let fx = Fx::new();
    fx.pull_from("fix", "fix.txt");
    fx.wait(100);
    let merged = fx.merge(1, &json!({}));
    assert_eq!(merged.status, 200, "{}", merged.body);
    let sha = merged.body["sha"].as_str().unwrap();
    let at = format!("{} +0000", EPOCH + 100);
    assert_eq!(fx.author_and_committer_times(sha), [at.clone(), at]);
}

// ---- a merge closes the issues its body names (#739) ----

impl Fx {
    /// A pull request from a new branch `head`, changing `file`, to `base`, with `body`.
    fn pull_with_body(&self, head: &str, file: &str, base: &str, body: &str) -> u64 {
        self.branch(head, file, head);
        let made = self.call(
            "POST",
            "pulls",
            &json!({"title": format!("Pull {head}"), "head": head, "base": base, "body": body}),
        );
        assert_eq!(made.status, 201, "{}", made.body);
        made.body["number"].as_u64().unwrap()
    }

    /// Issue `number`'s `state`, `state_reason` and whether `closed_at` is set.
    fn issue_state(&self, number: u64) -> (Value, Value, bool) {
        let issue = self.get(&format!("issues/{number}")).body;
        (
            issue["state"].clone(),
            issue["state_reason"].clone(),
            !issue["closed_at"].is_null(),
        )
    }
}

#[test]
fn a_merge_into_the_default_branch_closes_the_issues_its_body_names_as_completed() {
    let fx = Fx::new();
    fx.open_issue("Named by #");
    fx.open_issue("Named by its url");
    fx.open_issue("Only mentioned");
    let pull = fx.pull_with_body(
        "fix",
        "fix.txt",
        "main",
        "Fixes #1\nResolves https://github.com/acme/app/issues/2\nSee #3",
    );
    assert_eq!(pull, 4);
    fx.tick();
    assert_eq!(fx.issue_state(1), (json!("open"), Value::Null, false));

    assert_eq!(fx.merge(4, &json!({})).status, 200);
    for closed in [1, 2] {
        assert_eq!(
            fx.issue_state(closed),
            (json!("closed"), json!("completed"), true),
            "issue {closed}"
        );
        let closing = fx.events_of(closed).pop().expect("an event");
        assert_eq!(closing["event"], "closed");
        assert_eq!(closing["state_reason"], "completed");
    }
    assert_eq!(
        fx.issue_state(3),
        (json!("open"), Value::Null, false),
        "a mention without a keyword closes nothing"
    );
    fx.no_unknown();
}

#[test]
fn a_merge_into_another_branch_closes_nothing() {
    let fx = Fx::new();
    fx.open_issue("Stays open");
    fx.set("release", &fx.forge.tip("main").unwrap());
    let pull = fx.pull_with_body("fix", "fix.txt", "release", "Closes #1");
    assert_eq!(fx.merge(pull, &json!({})).status, 200);
    assert_eq!(fx.get(&format!("pulls/{pull}")).body["merged"], true);
    assert_eq!(fx.issue_state(1), (json!("open"), Value::Null, false));
    fx.no_unknown();
}

#[test]
fn a_merge_through_the_queue_closes_the_issues_too_and_an_already_closed_one_keeps_its_reason() {
    let fx = Fx::new();
    fx.queue_on_main(Conclusion::Success, 30);
    fx.open_issue("Closed by the queue's merge");
    fx.open_issue("Closed before, as not planned");
    let closed = fx.call(
        "PATCH",
        "issues/2",
        &json!({"state": "closed", "state_reason": "not_planned"}),
    );
    assert_eq!(closed.status, 200, "{}", closed.body);
    let pull = fx.pull_with_body("fix", "fix.txt", "main", "closes #1, closes #2");
    let queue = fx.forge.merge_queue();
    queue.enqueue(pull).unwrap();
    fx.wait(1);
    assert_eq!(queue.entries("main")[0].state, "AWAITING_CHECKS");
    fx.wait(60);
    assert_eq!(queue.entries("main"), [], "merged");
    assert_eq!(fx.get(&format!("pulls/{pull}")).body["merged"], true);
    assert_eq!(
        fx.issue_state(1),
        (json!("closed"), json!("completed"), true)
    );
    assert_eq!(
        fx.issue_state(2),
        (json!("closed"), json!("not_planned"), true)
    );
    fx.no_unknown();
}
