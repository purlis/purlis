// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! One test per GitHub REST path the fake answers for pull requests and issues, each driven
//! through [`Upstream::send`] as the listener drives the fake. Time is the fake's own clock: no
//! test reads or waits on the wall.

use std::io::Read;
use std::time::Duration;

use serde_json::{Value, json};

use super::super::*;

const API: &str = "https://api.github.com/repos/acme/app/";

pub(super) struct Fx {
    _dir: tempfile::TempDir,
    pub(super) forge: Arc<FakeForge>,
}

pub(super) struct Answer {
    pub(super) status: u16,
    pub(super) headers: Vec<(String, String)>,
    pub(super) body: Value,
}

impl Answer {
    pub(super) fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

impl Fx {
    pub(super) fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let forge = FakeForge::new(dir.path());
        Self { _dir: dir, forge }
    }

    pub(super) fn send(
        &self,
        method: &str,
        url: &str,
        headers: Vec<(String, String)>,
        body: &[u8],
    ) -> Answer {
        let mut response = self
            .forge
            .send(UpstreamRequest {
                method: method.into(),
                url: url.into(),
                headers,
                body: body.to_vec(),
            })
            .expect("the fake forge answers");
        let mut bytes = Vec::new();
        response.body.read_to_end(&mut bytes).expect("a body");
        let body = if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes)
                .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).into_owned()))
        };
        Answer {
            status: response.status,
            headers: response.headers,
            body,
        }
    }

    /// `method` on the repo's REST path `path`, with `body` as JSON (none when it is `null`).
    pub(super) fn call(&self, method: &str, path: &str, body: &Value) -> Answer {
        let bytes = if body.is_null() {
            Vec::new()
        } else {
            body.to_string().into_bytes()
        };
        self.send(method, &format!("{API}{path}"), vec![], &bytes)
    }

    pub(super) fn get(&self, path: &str) -> Answer {
        self.call("GET", path, &Value::Null)
    }

    pub(super) fn tick(&self) {
        self.forge.clock().advance(Duration::from_secs(1));
    }

    /// A commit on `parent` whose tree is the parent's with `file` holding `content`.
    pub(super) fn commit(&self, parent: &str, file: &str, content: &str) -> String {
        let bare = self.forge.bare();
        let blob = git_in(bare, &["hash-object", "-w", "--stdin"], content.as_bytes());
        let listing = git_in(bare, &["ls-tree", parent], b"");
        let mut lines: Vec<String> = listing
            .lines()
            .filter(|l| !l.ends_with(&format!("\t{file}")))
            .map(str::to_owned)
            .collect();
        lines.push(format!("100644 blob {blob}\t{file}"));
        let tree = git_in(
            bare,
            &["mktree"],
            format!("{}\n", lines.join("\n")).as_bytes(),
        );
        git_in(
            bare,
            &[
                "commit-tree",
                &tree,
                "-p",
                parent,
                "-m",
                &format!("change {file}"),
            ],
            b"",
        )
    }

    /// Sets `branch` to `sha`, as a push would leave it.
    pub(super) fn set(&self, branch: &str, sha: &str) {
        git_ok(
            self.forge.bare(),
            &["update-ref", &format!("refs/heads/{branch}"), sha],
        );
    }

    /// A branch `name` one commit ahead of `main`, changing `file`.
    pub(super) fn branch(&self, name: &str, file: &str, content: &str) -> String {
        let main = self.forge.tip("main").unwrap();
        let sha = self.commit(&main, file, content);
        self.set(name, &sha);
        sha
    }

    pub(super) fn open_pull(&self, head: &str) -> u64 {
        let made = self.call(
            "POST",
            "pulls",
            &json!({"title": format!("Pull {head}"), "head": head, "base": "main", "body": "b"}),
        );
        assert_eq!(made.status, 201, "{}", made.body);
        made.body["number"].as_u64().unwrap()
    }

    pub(super) fn open_issue(&self, title: &str) -> Value {
        let made = self.call("POST", "issues", &json!({"title": title}));
        assert_eq!(made.status, 201, "{}", made.body);
        made.body
    }

    pub(super) fn no_unknown(&self) {
        assert!(
            self.forge.unknown().is_empty(),
            "{:?}",
            self.forge.unknown()
        );
    }
}

pub(super) fn validation(answer: &Answer) -> Value {
    assert_eq!(answer.status, 422, "{}", answer.body);
    assert_eq!(
        answer.body["message"], "Validation Failed",
        "{}",
        answer.body
    );
    assert_eq!(answer.body["status"], "422");
    assert!(
        answer.body["documentation_url"]
            .as_str()
            .is_some_and(|u| u.starts_with("https://docs.github.com/rest/")),
        "{}",
        answer.body
    );
    answer.body["errors"][0].clone()
}

pub(super) fn numbers(list: &Value) -> Vec<u64> {
    list.as_array()
        .unwrap()
        .iter()
        .map(|i| i["number"].as_u64().unwrap())
        .collect()
}

// ---- pulls ----

#[test]
fn a_pull_request_and_an_issue_draw_from_one_number_sequence() {
    let fx = Fx::new();
    fx.branch("fix", "a.txt", "a");

    assert_eq!(fx.open_issue("first")["number"], 1);
    assert_eq!(fx.open_pull("fix"), 2);
    assert_eq!(fx.open_issue("third")["number"], 3);

    let pr_as_issue = fx.get("issues/2");
    assert_eq!(pr_as_issue.status, 200);
    assert_eq!(
        pr_as_issue.body["pull_request"]["url"],
        format!("{API}pulls/2")
    );
    let not_a_pull = fx.get("pulls/1");
    assert_eq!(not_a_pull.status, 404, "an issue is no pull request");
    assert_eq!(not_a_pull.body["message"], "Not Found");
    fx.no_unknown();
}

#[test]
fn post_pulls_makes_a_draft_with_its_base_and_head_and_get_reads_it_back() {
    let fx = Fx::new();
    let head = fx.branch("task/x", "a.txt", "a");

    let made = fx.call(
        "POST",
        "pulls",
        &json!({"title": "T", "body": "B", "head": "acme:task/x", "base": "main", "draft": true}),
    );

    assert_eq!(made.status, 201, "{}", made.body);
    assert_eq!(made.header("Location"), Some(&*format!("{API}pulls/1")));
    let read = fx.get("pulls/1");
    assert_eq!(read.status, 200);
    let pr = &read.body;
    assert_eq!(pr["number"], 1);
    assert_eq!(pr["state"], "open");
    assert_eq!(pr["draft"], true);
    assert_eq!(pr["title"], "T");
    assert_eq!(pr["body"], "B");
    assert_eq!(pr["base"]["ref"], "main");
    assert_eq!(pr["base"]["sha"], fx.forge.tip("main").unwrap());
    assert_eq!(pr["head"]["ref"], "task/x");
    assert_eq!(pr["head"]["label"], "acme:task/x");
    assert_eq!(pr["head"]["sha"], head);
    assert_eq!(pr["merged"], false);
    assert_eq!(pr["user"]["login"], "octocat");
    assert_eq!(pr["html_url"], "https://github.com/acme/app/pull/1");
    fx.no_unknown();
}

#[test]
fn post_pulls_answers_githubs_validation_errors() {
    let fx = Fx::new();
    fx.branch("fix", "a.txt", "a");
    fx.set("even", &fx.forge.tip("main").unwrap());

    let missing = validation(&fx.call("POST", "pulls", &json!({"title": "t", "base": "main"})));
    assert_eq!(
        missing,
        json!({"resource": "PullRequest", "code": "missing_field", "field": "head"})
    );

    let no_branch = validation(&fx.call(
        "POST",
        "pulls",
        &json!({"title": "t", "head": "nope", "base": "main"}),
    ));
    assert_eq!(
        no_branch,
        json!({"resource": "PullRequest", "field": "head", "code": "invalid"})
    );

    let no_base = validation(&fx.call(
        "POST",
        "pulls",
        &json!({"title": "t", "head": "fix", "base": "nope"}),
    ));
    assert_eq!(
        no_base,
        json!({"resource": "PullRequest", "field": "base", "code": "invalid"})
    );

    let nothing = validation(&fx.call(
        "POST",
        "pulls",
        &json!({"title": "t", "head": "even", "base": "main"}),
    ));
    assert_eq!(nothing["message"], "No commits between main and even");

    fx.open_pull("fix");
    let twice = validation(&fx.call(
        "POST",
        "pulls",
        &json!({"title": "t", "head": "fix", "base": "main"}),
    ));
    assert_eq!(
        twice["message"],
        "A pull request already exists for acme:fix."
    );
    fx.no_unknown();
}

#[test]
fn mergeable_is_null_on_the_first_read_after_a_head_move_and_the_answer_after_a_clock_tick() {
    let fx = Fx::new();
    let head = fx.branch("fix", "a.txt", "a");
    let n = fx.open_pull("fix");

    let first = fx.get(&format!("pulls/{n}")).body;
    assert_eq!(first["mergeable"], Value::Null);
    assert_eq!(first["mergeable_state"], "unknown");
    assert_eq!(first["merge_commit_sha"], Value::Null);
    assert_eq!(
        fx.get(&format!("pulls/{n}")).body["mergeable"],
        Value::Null,
        "the clock has not moved: still computing"
    );

    fx.tick();
    let known = fx.get(&format!("pulls/{n}")).body;
    assert_eq!(known["mergeable"], true);
    assert_eq!(known["mergeable_state"], "clean");
    let test_merge = known["merge_commit_sha"].as_str().unwrap().to_owned();
    let parents = git_in(
        fx.forge.bare(),
        &["rev-list", "--parents", "-n", "1", &test_merge],
        b"",
    );
    assert!(
        parents.contains(&head),
        "the test merge has the head as a parent: {parents}"
    );

    let moved = fx.commit(&head, "b.txt", "b");
    fx.set("fix", &moved);
    fx.tick();
    let after = fx.get(&format!("pulls/{n}")).body;
    assert_eq!(after["head"]["sha"], moved);
    assert_eq!(after["mergeable"], Value::Null, "the head moved");

    fx.tick();
    assert_eq!(fx.get(&format!("pulls/{n}")).body["mergeable"], true);
    fx.no_unknown();
}

#[test]
fn a_head_a_push_moved_reads_null_first_even_after_a_clock_tick_and_the_answer_a_tick_later() {
    let fx = Fx::new();
    let head = fx.branch("fix", "a.txt", "a");
    let n = fx.open_pull("fix");
    fx.tick();
    assert_eq!(fx.get(&format!("pulls/{n}")).body["mergeable"], true);

    let moved = fx.commit(&head, "b.txt", "b");
    let mut body = Vec::new();
    let line = format!("{head} {moved} refs/heads/fix\0report-status\n");
    body.extend(format!("{:04x}", line.len() + 4).bytes());
    body.extend(line.bytes());
    body.extend(b"0000");
    let pack = purlis_core::worktree::git::run_with_input(
        fx.forge.bare(),
        &["--git-dir=.", "pack-objects", "--stdout"],
        Vec::new(),
        GIT_TIME,
    )
    .unwrap();
    body.extend(pack.out);
    let pushed = fx.send(
        "POST",
        "https://github.com/acme/app.git/git-receive-pack",
        vec![],
        &body,
    );
    assert_eq!(pushed.status, 200, "{}", pushed.body);
    assert_eq!(fx.forge.tip("fix").unwrap(), moved);

    // The first read after a move is null however long ago the move was (#8829's acceptance), so
    // a client that never retries a null cannot pass here; the answer comes a tick after it.
    fx.tick();
    let first = fx.get(&format!("pulls/{n}")).body;
    assert_eq!(first["head"]["sha"], moved);
    assert_eq!(first["mergeable"], Value::Null);
    assert_eq!(first["mergeable_state"], "unknown");
    assert_eq!(
        fx.get(&format!("pulls/{n}")).body["mergeable"],
        Value::Null,
        "no tick since the null read"
    );
    fx.tick();
    assert_eq!(fx.get(&format!("pulls/{n}")).body["mergeable"], true);
    fx.no_unknown();
}

#[test]
fn a_head_that_conflicts_with_its_base_is_not_mergeable_and_dirty() {
    let fx = Fx::new();
    fx.branch("fix", "README.md", "theirs\n");
    let n = fx.open_pull("fix");
    let main = fx.forge.tip("main").unwrap();
    fx.set("main", &fx.commit(&main, "README.md", "ours\n"));

    fx.get(&format!("pulls/{n}"));
    fx.tick();
    let read = fx.get(&format!("pulls/{n}")).body;

    assert_eq!(read["mergeable"], false);
    assert_eq!(read["mergeable_state"], "dirty");
    assert_eq!(read["merge_commit_sha"], Value::Null);
    fx.no_unknown();
}

#[test]
fn a_draft_once_computed_is_mergeable_with_the_draft_state() {
    let fx = Fx::new();
    fx.branch("fix", "a.txt", "a");
    fx.call(
        "POST",
        "pulls",
        &json!({"title": "t", "head": "fix", "base": "main", "draft": true}),
    );
    fx.get("pulls/1");
    fx.tick();
    let read = fx.get("pulls/1").body;
    assert_eq!(read["mergeable"], true);
    assert_eq!(read["mergeable_state"], "draft");
}

#[test]
fn a_base_move_makes_mergeable_unknown_again() {
    let fx = Fx::new();
    fx.branch("fix", "a.txt", "a");
    let n = fx.open_pull("fix");
    fx.get(&format!("pulls/{n}"));
    fx.tick();
    assert_eq!(fx.get(&format!("pulls/{n}")).body["mergeable"], true);

    let main = fx.forge.tip("main").unwrap();
    fx.set("main", &fx.commit(&main, "c.txt", "c"));

    assert_eq!(fx.get(&format!("pulls/{n}")).body["mergeable"], Value::Null);
    fx.tick();
    assert_eq!(fx.get(&format!("pulls/{n}")).body["mergeable"], true);
}

#[test]
fn get_pulls_lists_newest_first_by_state_head_and_base_without_the_mergeable_fields() {
    let fx = Fx::new();
    fx.branch("a", "a.txt", "a");
    fx.branch("b", "b.txt", "b");
    let one = fx.open_pull("a");
    let two = fx.open_pull("b");
    fx.call(
        "PATCH",
        &format!("pulls/{one}"),
        &json!({"state": "closed"}),
    );

    let open = fx.get("pulls");
    assert_eq!(open.status, 200);
    assert_eq!(numbers(&open.body), [two]);
    assert!(
        open.body[0].get("mergeable").is_none(),
        "a list holds the simple form"
    );
    assert_eq!(numbers(&fx.get("pulls?state=all").body), [two, one]);
    assert_eq!(numbers(&fx.get("pulls?state=closed").body), [one]);
    assert_eq!(numbers(&fx.get("pulls?state=all&head=acme:a").body), [one]);
    assert_eq!(
        numbers(&fx.get("pulls?state=all&head=acme%3Ab").body),
        [two]
    );
    assert!(numbers(&fx.get("pulls?base=other").body).is_empty());
    fx.no_unknown();
}

#[test]
fn get_pulls_with_a_head_and_no_owner_ignores_the_filter_as_github_does() {
    let fx = Fx::new();
    fx.branch("a", "a.txt", "a");
    fx.branch("b", "b.txt", "b");
    let one = fx.open_pull("a");
    let two = fx.open_pull("b");

    assert_eq!(numbers(&fx.get("pulls?head=a").body), [two, one]);
    assert!(numbers(&fx.get("pulls?head=other:a").body).is_empty());
    fx.no_unknown();
}

#[test]
fn get_pulls_sorts_by_update_oldest_first_unless_a_direction_says_otherwise() {
    let fx = Fx::new();
    fx.branch("a", "a.txt", "a");
    fx.branch("b", "b.txt", "b");
    let one = fx.open_pull("a");
    fx.tick();
    let two = fx.open_pull("b");
    fx.tick();
    fx.call(
        "PATCH",
        &format!("pulls/{one}"),
        &json!({"title": "touched"}),
    );

    assert_eq!(numbers(&fx.get("pulls?sort=created").body), [two, one]);
    assert_eq!(numbers(&fx.get("pulls?sort=updated").body), [two, one]);
    assert_eq!(
        numbers(&fx.get("pulls?sort=updated&direction=desc").body),
        [one, two]
    );
    fx.no_unknown();
}

#[test]
fn a_query_key_or_value_the_fake_does_not_model_is_an_unknown_row_naming_it() {
    let fx = Fx::new();
    fx.open_issue("a");

    let assignee = fx.get("issues?state=all&assignee=octocat&creator=x");
    let popular = fx.get("pulls?sort=popularity");
    let one = fx.get("issues/1?per_page=5");

    assert_eq!(assignee.status, 404, "{}", assignee.body);
    assert_eq!(
        assignee.body["unknown"],
        "GET api.github.com/repos/acme/app/issues?assignee&creator"
    );
    assert_eq!(popular.status, 404, "{}", popular.body);
    assert_eq!(one.status, 404, "{}", one.body);
    assert_eq!(
        fx.forge.unknown(),
        [
            "GET api.github.com/repos/acme/app/issues?assignee&creator",
            "GET api.github.com/repos/acme/app/pulls?sort=popularity",
            "GET api.github.com/repos/acme/app/issues/1?per_page",
        ]
    );
}

#[test]
fn get_issues_reads_since_on_the_update_time_and_sorts_by_comments() {
    let fx = Fx::new();
    fx.open_issue("a");
    fx.open_issue("b");
    fx.open_issue("c");
    fx.tick();
    fx.call("POST", "issues/1/comments", &json!({"body": "x"}));
    fx.call("POST", "issues/1/comments", &json!({"body": "y"}));
    fx.call("POST", "issues/3/comments", &json!({"body": "z"}));

    assert_eq!(
        numbers(&fx.get("issues?since=2026-01-01T00:00:01Z").body),
        [3, 1]
    );
    assert_eq!(
        numbers(&fx.get("issues?since=2026-01-01T00:00:02Z").body),
        Vec::<u64>::new()
    );
    assert_eq!(numbers(&fx.get("issues?sort=comments").body), [1, 3, 2]);
    assert_eq!(
        numbers(&fx.get("issues?sort=comments&direction=asc").body),
        [2, 3, 1]
    );
    assert_eq!(numbers(&fx.get("issues?sort=created").body), [3, 2, 1]);
    fx.no_unknown();

    fx.get("issues?since=yesterday");
    assert_eq!(
        fx.forge.unknown(),
        ["GET api.github.com/repos/acme/app/issues?since=yesterday"],
        "a time the fake cannot read is unmodelled, not ignored"
    );
}

#[test]
fn patch_pulls_changes_its_title_body_state_and_base() {
    let fx = Fx::new();
    fx.branch("fix", "a.txt", "a");
    fx.set("release", &fx.forge.tip("main").unwrap());
    let n = fx.open_pull("fix");

    let patched = fx.call(
        "PATCH",
        &format!("pulls/{n}"),
        &json!({"title": "New", "body": "Text", "base": "release"}),
    );
    assert_eq!(patched.status, 200, "{}", patched.body);
    assert_eq!(patched.body["title"], "New");
    assert_eq!(patched.body["body"], "Text");
    assert_eq!(patched.body["base"]["ref"], "release");

    let closed = fx.call("PATCH", &format!("pulls/{n}"), &json!({"state": "closed"}));
    assert_eq!(closed.body["state"], "closed");
    assert!(closed.body["closed_at"].is_string());
    let bad = validation(&fx.call("PATCH", &format!("pulls/{n}"), &json!({"base": "nope"})));
    assert_eq!(bad["field"], "base");
    assert_eq!(
        fx.call("PATCH", "pulls/9", &json!({"title": "x"})).status,
        404
    );
    fx.no_unknown();
}

#[test]
fn patch_pulls_checks_the_whole_patch_before_changing_any_of_it() {
    let fx = Fx::new();
    fx.branch("fix", "a.txt", "a");
    fx.set("release", &fx.forge.tip("main").unwrap());
    let n = fx.open_pull("fix");

    let bad = validation(&fx.call(
        "PATCH",
        &format!("pulls/{n}"),
        &json!({"base": "release", "title": "New", "state": "gone"}),
    ));

    assert_eq!(bad["field"], "state");
    let read = fx.get(&format!("pulls/{n}")).body;
    assert_eq!(read["base"]["ref"], "main", "the base did not move");
    assert_eq!(read["title"], "Pull fix");
    fx.no_unknown();
}

#[test]
fn patch_pulls_ignores_labels_and_a_milestone_as_github_does() {
    let fx = Fx::new();
    fx.branch("fix", "a.txt", "a");
    fx.call("POST", "milestones", &json!({"title": "M1"}));
    let n = fx.open_pull("fix");

    let set = fx.call(
        "PATCH",
        &format!("pulls/{n}"),
        &json!({"title": "New", "labels": ["bug"], "milestone": 1}),
    );
    let unknown_milestone = fx.call("PATCH", &format!("pulls/{n}"), &json!({"milestone": 9}));

    assert_eq!(set.status, 200, "{}", set.body);
    assert_eq!(set.body["title"], "New");
    let issue = fx.get(&format!("issues/{n}")).body;
    assert_eq!(issue["labels"], json!([]), "PATCH pulls takes no labels");
    assert_eq!(issue["milestone"], Value::Null, "nor a milestone");
    assert_eq!(
        unknown_milestone.status, 200,
        "an ignored field is not validated: {}",
        unknown_milestone.body
    );
    fx.no_unknown();
}

#[test]
fn get_pulls_files_and_commits_read_the_head_against_its_merge_base() {
    let fx = Fx::new();
    let one = fx.branch("fix", "a.txt", "one\n");
    let two = fx.commit(&one, "README.md", "hello\nmore\n");
    fx.set("fix", &two);
    let n = fx.open_pull("fix");

    let files = fx.get(&format!("pulls/{n}/files"));
    assert_eq!(files.status, 200);
    let rows: Vec<(String, String, u64, u64)> = files
        .body
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            (
                f["filename"].as_str().unwrap().to_owned(),
                f["status"].as_str().unwrap().to_owned(),
                f["additions"].as_u64().unwrap(),
                f["deletions"].as_u64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            ("README.md".into(), "modified".into(), 1, 0),
            ("a.txt".into(), "added".into(), 1, 0)
        ]
    );

    let commits = fx.get(&format!("pulls/{n}/commits"));
    assert_eq!(commits.status, 200);
    let shas: Vec<&str> = commits
        .body
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["sha"].as_str().unwrap())
        .collect();
    assert_eq!(shas, [one.as_str(), two.as_str()], "oldest first");
    assert_eq!(commits.body[1]["commit"]["message"], "change README.md");
    assert_eq!(commits.body[1]["parents"][0]["sha"], one);

    let read = fx.get(&format!("pulls/{n}")).body;
    assert_eq!(read["commits"], 2);
    assert_eq!(read["changed_files"], 2);
    assert_eq!(read["additions"], 2);
    fx.no_unknown();
}

#[test]
fn put_update_branch_merges_the_base_into_the_head_and_makes_mergeable_unknown() {
    let fx = Fx::new();
    let head = fx.branch("fix", "a.txt", "a");
    let n = fx.open_pull("fix");

    let current = fx.call("PUT", &format!("pulls/{n}/update-branch"), &json!({}));
    assert_eq!(current.status, 422, "{}", current.body);
    assert_eq!(
        current.body["message"],
        "There are no new commits on the base branch."
    );

    let main = fx.forge.tip("main").unwrap();
    let moved_main = fx.commit(&main, "c.txt", "c");
    fx.set("main", &moved_main);
    fx.get(&format!("pulls/{n}"));
    fx.tick();
    fx.get(&format!("pulls/{n}"));

    let stale = fx.call(
        "PUT",
        &format!("pulls/{n}/update-branch"),
        &json!({"expected_head_sha": moved_main}),
    );
    assert_eq!(stale.status, 422, "{}", stale.body);
    assert_eq!(
        stale.body["message"],
        "expected head sha didn't match current head ref."
    );

    let updated = fx.call(
        "PUT",
        &format!("pulls/{n}/update-branch"),
        &json!({"expected_head_sha": head}),
    );
    assert_eq!(updated.status, 202, "{}", updated.body);
    assert_eq!(updated.body["message"], "Updating pull request branch.");
    assert_eq!(
        updated.body["url"],
        format!("https://github.com/repos/acme/app/pulls/{n}"),
        "the form GitHub's documentation shows"
    );
    let tip = fx.forge.tip("fix").unwrap();
    let parents = git_in(
        fx.forge.bare(),
        &["rev-list", "--parents", "-n", "1", &tip],
        b"",
    );
    assert_eq!(parents, format!("{tip} {head} {moved_main}"));
    let subject = git_in(fx.forge.bare(), &["log", "-1", "--format=%s", &tip], b"");
    assert_eq!(subject, "Merge branch 'main' into fix");
    assert!(
        fx.forge.events().iter().any(|e| e.branch == "fix"
            && e.change
                == Change::Moved {
                    from: head.clone(),
                    to: tip.clone()
                }),
        "{:?}",
        fx.forge.events()
    );
    fx.tick();
    assert_eq!(
        fx.get(&format!("pulls/{n}")).body["mergeable"],
        Value::Null,
        "the first read after the head moved, a tick later or not"
    );
    fx.tick();
    assert_eq!(fx.get(&format!("pulls/{n}")).body["mergeable"], true);
    fx.no_unknown();
}

#[test]
fn put_update_branch_on_a_conflict_is_refused_and_the_head_stays() {
    let fx = Fx::new();
    let head = fx.branch("fix", "README.md", "theirs\n");
    let n = fx.open_pull("fix");
    let main = fx.forge.tip("main").unwrap();
    fx.set("main", &fx.commit(&main, "README.md", "ours\n"));

    let refused = fx.call("PUT", &format!("pulls/{n}/update-branch"), &json!({}));

    assert_eq!(refused.status, 422, "{}", refused.body);
    assert_eq!(
        refused.body["message"],
        "merge conflict between base and head"
    );
    assert_eq!(fx.forge.tip("fix").unwrap(), head);
}

#[test]
fn the_default_merge_commit_text_is_githubs_merge_message_and_the_pull_requests_title() {
    let fx = Fx::new();
    fx.branch("task/x", "a.txt", "a");
    let n = fx.open_pull("task/x");

    assert_eq!(
        fx.forge.default_merge_commit_text(n),
        Some((
            format!("Merge pull request #{n} from acme/task/x"),
            "Pull task/x".to_owned()
        ))
    );
    fx.get(&format!("pulls/{n}"));
    fx.tick();
    let test_merge = fx.get(&format!("pulls/{n}")).body["merge_commit_sha"]
        .as_str()
        .unwrap()
        .to_owned();
    let message = git_in(
        fx.forge.bare(),
        &["log", "-1", "--format=%B", &test_merge],
        b"",
    );
    assert_eq!(
        message,
        format!("Merge pull request #{n} from acme/task/x\n\nPull task/x")
    );
    assert_eq!(fx.forge.default_merge_commit_text(n + 1), None);
}

// ---- issues ----

#[test]
fn post_issues_makes_one_and_get_reads_it_back() {
    let fx = Fx::new();
    fx.call("POST", "milestones", &json!({"title": "M1"}));
    let made = fx.call(
        "POST",
        "issues",
        &json!({"title": "Bug", "body": "It breaks", "labels": ["bug", "Question"], "milestone": 1}),
    );

    assert_eq!(made.status, 201, "{}", made.body);
    assert_eq!(made.header("Location"), Some(&*format!("{API}issues/1")));
    let read = fx.get("issues/1").body;
    assert_eq!(read["title"], "Bug");
    assert_eq!(read["body"], "It breaks");
    assert_eq!(read["state"], "open");
    assert_eq!(read["labels"][0]["name"], "bug");
    assert_eq!(
        read["labels"][1]["name"], "question",
        "a label is named as the repo spells it"
    );
    assert_eq!(read["milestone"]["title"], "M1");
    let timeline = fx.get("issues/1/timeline").body;
    let events: Vec<(&str, &str)> = timeline
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            (
                e["event"].as_str().unwrap(),
                e["label"]["name"]
                    .as_str()
                    .or_else(|| e["milestone"]["title"].as_str())
                    .unwrap(),
            )
        })
        .collect();
    assert_eq!(
        events,
        [
            ("labeled", "bug"),
            ("labeled", "question"),
            ("milestoned", "M1")
        ],
        "GitHub records each label and the milestone a new issue is made with"
    );
    assert_eq!(read["comments"], 0);
    assert_eq!(read["html_url"], "https://github.com/acme/app/issues/1");
    assert!(read.get("pull_request").is_none());
    assert_eq!(
        read["created_at"], "2026-01-01T00:00:00Z",
        "the fake's clock, from its epoch"
    );

    let missing = validation(&fx.call("POST", "issues", &json!({"body": "x"})));
    assert_eq!(
        missing,
        json!({"resource": "Issue", "code": "missing_field", "field": "title"})
    );
    let none = fx.get("issues/7");
    assert_eq!(none.status, 404);
    assert_eq!(
        none.body,
        json!({
            "message": "Not Found",
            "documentation_url": "https://docs.github.com/rest/issues/issues#get-an-issue",
            "status": "404"
        })
    );
    fx.no_unknown();
}

#[test]
fn a_body_that_is_not_json_is_githubs_problems_parsing_json() {
    let fx = Fx::new();
    let answer = fx.send("POST", &format!("{API}issues"), vec![], b"{not json");
    assert_eq!(answer.status, 400);
    assert_eq!(answer.body["message"], "Problems parsing JSON");
}

#[test]
fn get_issues_lists_issues_and_pulls_by_state_label_and_milestone() {
    let fx = Fx::new();
    fx.branch("fix", "a.txt", "a");
    fx.call("POST", "milestones", &json!({"title": "M1"}));
    fx.call(
        "POST",
        "issues",
        &json!({"title": "a", "labels": ["bug"], "milestone": 1}),
    );
    fx.open_pull("fix");
    fx.call(
        "POST",
        "issues",
        &json!({"title": "c", "labels": ["bug", "question"]}),
    );
    fx.call("PATCH", "issues/3", &json!({"state": "closed"}));

    assert_eq!(numbers(&fx.get("issues").body), [2, 1]);
    assert_eq!(numbers(&fx.get("issues?state=all").body), [3, 2, 1]);
    assert_eq!(numbers(&fx.get("issues?state=all&labels=bug").body), [3, 1]);
    assert_eq!(
        numbers(&fx.get("issues?state=all&labels=bug%2Cquestion").body),
        [3]
    );
    assert_eq!(numbers(&fx.get("issues?state=all&milestone=1").body), [1]);
    assert_eq!(
        numbers(&fx.get("issues?state=all&milestone=none").body),
        [3, 2]
    );
    assert_eq!(numbers(&fx.get("issues?state=all&milestone=*").body), [1]);
    assert_eq!(
        numbers(&fx.get("issues?state=all&direction=asc").body),
        [1, 2, 3]
    );
    fx.no_unknown();
}

#[test]
fn a_list_longer_than_a_page_has_githubs_link_header_and_its_next_page_is_served() {
    let fx = Fx::new();
    for n in 0..5 {
        fx.open_issue(&format!("i{n}"));
    }

    let first = fx.get("issues?per_page=2");
    assert_eq!(numbers(&first.body), [5, 4]);
    assert_eq!(
        first.header("Link"),
        Some(
            "<https://api.github.com/repositories/41/issues?per_page=2&page=2>; rel=\"next\", \
             <https://api.github.com/repositories/41/issues?per_page=2&page=3>; rel=\"last\""
        )
    );
    let next = fx.send(
        "GET",
        "https://api.github.com/repositories/41/issues?per_page=2&page=2",
        vec![],
        b"",
    );
    assert_eq!(numbers(&next.body), [3, 2]);
    assert_eq!(
        next.header("Link"),
        Some(
            "<https://api.github.com/repositories/41/issues?per_page=2&page=1>; rel=\"prev\", \
             <https://api.github.com/repositories/41/issues?per_page=2&page=3>; rel=\"next\", \
             <https://api.github.com/repositories/41/issues?per_page=2&page=3>; rel=\"last\", \
             <https://api.github.com/repositories/41/issues?per_page=2&page=1>; rel=\"first\""
        )
    );
    let last = fx.get("issues?per_page=2&page=3");
    assert_eq!(numbers(&last.body), [1]);
    assert!(last.header("Link").unwrap().contains("rel=\"prev\""));
    assert!(!last.header("Link").unwrap().contains("rel=\"next\""));
    assert!(
        fx.get("issues").header("Link").is_none(),
        "one page has no Link"
    );
    fx.no_unknown();
}

#[test]
fn a_get_answers_an_etag_and_a_304_while_it_still_matches() {
    let fx = Fx::new();
    fx.open_issue("a");
    let first = fx.get("issues/1");
    let etag = first.header("ETag").expect("an ETag").to_owned();
    assert!(etag.starts_with("W/\""), "{etag}");

    let again = fx.send(
        "GET",
        &format!("{API}issues/1"),
        vec![("If-None-Match".into(), etag.clone())],
        b"",
    );
    assert_eq!(again.status, 304);
    assert_eq!(again.body, Value::Null, "a 304 has no body");
    assert_eq!(again.header("ETag"), Some(etag.as_str()));

    fx.call("PATCH", "issues/1", &json!({"title": "b"}));
    let changed = fx.send(
        "GET",
        &format!("{API}issues/1"),
        vec![("if-none-match".into(), etag.clone())],
        b"",
    );
    assert_eq!(changed.status, 200);
    assert_ne!(changed.header("ETag"), Some(etag.as_str()));
}

#[test]
fn patch_issues_renames_closes_with_a_reason_and_reopens_and_the_timeline_says_so() {
    let fx = Fx::new();
    fx.open_issue("old");
    fx.tick();

    let closed = fx.call(
        "PATCH",
        "issues/1",
        &json!({"title": "new", "state": "closed", "state_reason": "not_planned"}),
    );
    assert_eq!(closed.status, 200, "{}", closed.body);
    assert_eq!(closed.body["state"], "closed");
    assert_eq!(closed.body["state_reason"], "not_planned");
    assert_eq!(closed.body["closed_at"], "2026-01-01T00:00:01Z");
    let reopened = fx.call("PATCH", "issues/1", &json!({"state": "open"}));
    assert_eq!(reopened.body["state_reason"], "reopened");
    assert_eq!(reopened.body["closed_at"], Value::Null);

    let timeline = fx.get("issues/1/timeline").body;
    let events: Vec<&str> = timeline
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["event"].as_str().unwrap())
        .collect();
    assert_eq!(events, ["renamed", "closed", "reopened"]);
    assert_eq!(timeline[0]["rename"], json!({"from": "old", "to": "new"}));
    assert_eq!(timeline[1]["state_reason"], "not_planned");
    assert_eq!(timeline[1]["actor"]["login"], "octocat");
    let bad = validation(&fx.call("PATCH", "issues/1", &json!({"state": "gone"})));
    assert_eq!(bad["field"], "state");
    fx.no_unknown();
}

#[test]
fn a_closed_issues_state_reason_changes_while_it_stays_closed_and_a_bad_one_is_a_422() {
    let fx = Fx::new();
    fx.open_issue("a");
    fx.call("PATCH", "issues/1", &json!({"state": "closed"}));

    let changed = fx.call("PATCH", "issues/1", &json!({"state_reason": "not_planned"}));
    assert_eq!(changed.status, 200, "{}", changed.body);
    assert_eq!(changed.body["state"], "closed");
    assert_eq!(changed.body["state_reason"], "not_planned");
    let back = fx.call(
        "PATCH",
        "issues/1",
        &json!({"state": "closed", "state_reason": "completed"}),
    );
    assert_eq!(back.body["state_reason"], "completed");

    let bad = validation(&fx.call(
        "PATCH",
        "issues/1",
        &json!({"state": "open", "state_reason": "bored"}),
    ));
    assert_eq!(
        bad,
        json!({"resource": "Issue", "field": "state_reason", "code": "invalid", "value": "bored"})
    );
    assert_eq!(
        fx.get("issues/1").body["state"],
        "closed",
        "a refused patch changes nothing"
    );
    fx.no_unknown();
}

#[test]
fn issue_comments_are_posted_listed_counted_and_on_the_timeline() {
    let fx = Fx::new();
    fx.open_issue("a");

    let made = fx.call("POST", "issues/1/comments", &json!({"body": "first"}));
    assert_eq!(made.status, 201, "{}", made.body);
    assert_eq!(made.body["body"], "first");
    assert_eq!(made.body["user"]["login"], "octocat");
    assert_eq!(made.body["issue_url"], format!("{API}issues/1"));
    fx.call("POST", "issues/1/comments", &json!({"body": "second"}));

    let list = fx.get("issues/1/comments").body;
    let bodies: Vec<&str> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["body"].as_str().unwrap())
        .collect();
    assert_eq!(bodies, ["first", "second"], "oldest first");
    assert_eq!(fx.get("issues/1").body["comments"], 2);
    let timeline = fx.get("issues/1/timeline").body;
    assert_eq!(timeline[0]["event"], "commented");
    assert_eq!(timeline[0]["body"], "first");
    let empty = validation(&fx.call("POST", "issues/1/comments", &json!({})));
    assert_eq!(empty["field"], "body");
    assert_eq!(
        fx.call("POST", "issues/5/comments", &json!({"body": "x"}))
            .status,
        404
    );
    fx.no_unknown();
}

#[test]
fn issue_labels_are_added_set_removed_and_cleared_and_the_timeline_says_so() {
    let fx = Fx::new();
    fx.open_issue("a");

    let added = fx.call(
        "POST",
        "issues/1/labels",
        &json!({"labels": ["bug", "brand-new"]}),
    );
    assert_eq!(added.status, 200, "{}", added.body);
    let names = |v: &Value| -> Vec<String> {
        v.as_array()
            .unwrap()
            .iter()
            .map(|l| l["name"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(names(&added.body), ["bug", "brand-new"]);
    assert!(
        names(&fx.get("labels?per_page=100").body).contains(&"brand-new".to_owned()),
        "a label added by name is made on the repo"
    );
    let set = fx.call("PUT", "issues/1/labels", &json!(["question"]));
    assert_eq!(names(&set.body), ["question"]);
    assert_eq!(names(&fx.get("issues/1/labels").body), ["question"]);

    let removed = fx.call("DELETE", "issues/1/labels/QUESTION", &Value::Null);
    assert_eq!(
        removed.status, 200,
        "a label is matched case aside: {}",
        removed.body
    );
    assert!(names(&removed.body).is_empty());
    let absent = fx.call("DELETE", "issues/1/labels/question", &Value::Null);
    assert_eq!(absent.status, 404);
    assert_eq!(absent.body["message"], "Label does not exist");

    fx.call("POST", "issues/1/labels", &json!(["bug"]));
    let cleared = fx.call("DELETE", "issues/1/labels", &Value::Null);
    assert_eq!(cleared.status, 204);
    assert!(
        fx.get("issues/1").body["labels"]
            .as_array()
            .unwrap()
            .is_empty()
    );

    let timeline = fx.get("issues/1/timeline").body;
    let events: Vec<(String, String)> = timeline
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            (
                e["event"].as_str().unwrap().to_owned(),
                e["label"]["name"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    let event = |e: &str, l: &str| (e.to_owned(), l.to_owned());
    assert_eq!(
        events,
        [
            event("labeled", "bug"),
            event("labeled", "brand-new"),
            event("unlabeled", "bug"),
            event("unlabeled", "brand-new"),
            event("labeled", "question"),
            event("unlabeled", "question"),
            event("labeled", "bug"),
            event("unlabeled", "bug"),
        ]
    );
    fx.no_unknown();
}

#[test]
fn repo_labels_are_githubs_defaults_and_a_new_one_is_made_once() {
    let fx = Fx::new();
    let list = fx.get("labels").body;
    assert!(
        list.as_array()
            .unwrap()
            .iter()
            .any(|l| l["name"] == "bug" && l["color"] == "d73a4a")
    );

    let made = fx.call(
        "POST",
        "labels",
        &json!({"name": "area/ui", "color": "ededed"}),
    );
    assert_eq!(made.status, 201, "{}", made.body);
    assert_eq!(made.body["name"], "area/ui");
    let twice = validation(&fx.call("POST", "labels", &json!({"name": "area/ui"})));
    assert_eq!(
        twice,
        json!({"resource": "Label", "code": "already_exists", "field": "name"})
    );
    fx.no_unknown();
}

#[test]
fn making_one_of_githubs_default_labels_again_is_already_exists_whatever_its_case() {
    let fx = Fx::new();
    for name in ["bug", "Bug"] {
        let again = validation(&fx.call("POST", "labels", &json!({"name": name})));
        assert_eq!(
            again,
            json!({"resource": "Label", "code": "already_exists", "field": "name"}),
            "{name}"
        );
    }
    fx.no_unknown();
}

#[test]
fn milestones_are_made_listed_read_and_set_on_an_issue() {
    let fx = Fx::new();
    let made = fx.call(
        "POST",
        "milestones",
        &json!({"title": "M75", "description": "d"}),
    );
    assert_eq!(made.status, 201, "{}", made.body);
    assert_eq!(made.body["number"], 1);
    assert_eq!(
        made.header("Location"),
        Some(&*format!("{API}milestones/1"))
    );
    let twice = validation(&fx.call("POST", "milestones", &json!({"title": "M75"})));
    assert_eq!(
        twice,
        json!({"resource": "Milestone", "code": "already_exists", "field": "title"})
    );
    fx.call(
        "POST",
        "milestones",
        &json!({"title": "Done", "state": "closed"}),
    );

    assert_eq!(
        numbers(&fx.get("milestones").body),
        [1],
        "open ones by default"
    );
    assert_eq!(numbers(&fx.get("milestones?state=all").body), [1, 2]);
    assert_eq!(fx.get("milestones/9").status, 404);

    fx.open_issue("a");
    let set = fx.call("PATCH", "issues/1", &json!({"milestone": 1}));
    assert_eq!(set.body["milestone"]["title"], "M75");
    assert_eq!(fx.get("milestones/1").body["open_issues"], 1);
    let bad = validation(&fx.call("PATCH", "issues/1", &json!({"milestone": 9})));
    assert_eq!(bad["field"], "milestone");
    fx.call("PATCH", "issues/1", &json!({"milestone": null}));
    assert_eq!(fx.get("issues/1").body["milestone"], Value::Null);

    let timeline = fx.get("issues/1/timeline").body;
    assert_eq!(timeline[0]["event"], "milestoned");
    assert_eq!(timeline[0]["milestone"]["title"], "M75");
    assert_eq!(timeline[1]["event"], "demilestoned");
    fx.no_unknown();
}

#[test]
fn a_mention_of_another_issue_is_a_cross_referenced_event_on_it() {
    let fx = Fx::new();
    fx.open_issue("target");
    fx.call(
        "POST",
        "issues",
        &json!({"title": "source", "body": "see #1, not #99"}),
    );
    fx.call(
        "POST",
        "issues/2/comments",
        &json!({"body": "again #1 and acme/app#2"}),
    );

    let timeline = fx.get("issues/1/timeline").body;
    let events = timeline.as_array().unwrap();
    assert_eq!(
        events.len(),
        1,
        "one event per issue that mentions it: {timeline}"
    );
    assert_eq!(events[0]["event"], "cross-referenced");
    assert_eq!(events[0]["source"]["type"], "issue");
    assert_eq!(events[0]["source"]["issue"]["number"], 2);
    assert!(
        fx.get("issues/2/timeline")
            .body
            .as_array()
            .unwrap()
            .iter()
            .all(|e| e["event"] != "cross-referenced"),
        "no self-reference"
    );
    fx.no_unknown();
}

#[test]
fn sub_issues_are_added_by_id_listed_summarised_and_removed() {
    let fx = Fx::new();
    fx.open_issue("parent");
    let child = fx.open_issue("child");
    let other = fx.open_issue("other parent");
    let child_id = child["id"].as_u64().unwrap();

    let added = fx.call(
        "POST",
        "issues/1/sub_issues",
        &json!({"sub_issue_id": child_id}),
    );
    assert_eq!(added.status, 201, "{}", added.body);
    assert_eq!(added.body["number"], 1, "GitHub answers the parent");
    assert_eq!(added.body["sub_issues_summary"]["total"], 1);
    assert_eq!(numbers(&fx.get("issues/1/sub_issues").body), [2]);

    let second_parent = fx.call(
        "POST",
        &format!("issues/{}/sub_issues", other["number"]),
        &json!({"sub_issue_id": child_id}),
    );
    assert_eq!(second_parent.status, 422, "{}", second_parent.body);
    let moved = fx.call(
        "POST",
        &format!("issues/{}/sub_issues", other["number"]),
        &json!({"sub_issue_id": child_id, "replace_parent": true}),
    );
    assert_eq!(moved.status, 201, "{}", moved.body);
    assert!(numbers(&fx.get("issues/1/sub_issues").body).is_empty());

    fx.call("PATCH", "issues/2", &json!({"state": "closed"}));
    assert_eq!(
        fx.get("issues/3").body["sub_issues_summary"]["completed"],
        1
    );
    let removed = fx.call(
        "DELETE",
        "issues/3/sub_issue",
        &json!({"sub_issue_id": child_id}),
    );
    assert_eq!(removed.status, 200, "{}", removed.body);
    assert!(numbers(&fx.get("issues/3/sub_issues").body).is_empty());

    assert_eq!(
        fx.call("POST", "issues/1/sub_issues", &json!({"sub_issue_id": 1}))
            .status,
        422,
        "an id no issue has"
    );
    let missing = fx.call("POST", "issues/1/sub_issues", &json!({}));
    assert_eq!(missing.status, 422);
    assert_eq!(
        missing.body["message"],
        "Invalid request.\n\n\"sub_issue_id\" wasn't supplied."
    );
    fx.no_unknown();
}

#[test]
fn blocked_by_dependencies_are_added_by_id_listed_both_ways_and_removed() {
    let fx = Fx::new();
    fx.open_issue("blocked");
    let blocker = fx.open_issue("blocker");
    let blocker_id = blocker["id"].as_u64().unwrap();

    let added = fx.call(
        "POST",
        "issues/1/dependencies/blocked_by",
        &json!({"issue_id": blocker_id}),
    );
    assert_eq!(added.status, 201, "{}", added.body);
    assert_eq!(added.body["number"], 2, "GitHub answers the blocking issue");
    assert_eq!(
        numbers(&fx.get("issues/1/dependencies/blocked_by").body),
        [2]
    );
    assert_eq!(numbers(&fx.get("issues/2/dependencies/blocking").body), [1]);
    let summary = &fx.get("issues/1").body["issue_dependencies_summary"];
    assert_eq!(summary["blocked_by"], 1);
    assert_eq!(summary["total_blocked_by"], 1);
    assert_eq!(
        fx.get("issues/2").body["issue_dependencies_summary"]["blocking"],
        1
    );

    let removed = fx.call(
        "DELETE",
        &format!("issues/1/dependencies/blocked_by/{blocker_id}"),
        &Value::Null,
    );
    assert_eq!(removed.status, 200, "{}", removed.body);
    assert!(numbers(&fx.get("issues/1/dependencies/blocked_by").body).is_empty());
    assert_eq!(
        fx.call(
            "POST",
            "issues/1/dependencies/blocked_by",
            &json!({"issue_id": 1})
        )
        .status,
        422,
        "an id no issue has"
    );
    fx.no_unknown();
}

// ---- the merge queue ----

#[test]
fn the_merge_queue_is_a_static_empty_one() {
    let fx = Fx::new();
    let answer = fx.send(
        "POST",
        "https://api.github.com/graphql",
        vec![],
        br#"{"query":"query { repository(owner:\"acme\", name:\"app\") { mergeQueue(branch:\"main\") { entries(first: 10) { totalCount nodes { position } } } } }"}"#,
    );
    assert_eq!(answer.status, 200);
    assert_eq!(
        answer.body["data"]["repository"]["mergeQueue"]["entries"],
        json!({"totalCount": 0, "nodes": []}),
        "what the document selects, and nothing else"
    );
    fx.no_unknown();
}
