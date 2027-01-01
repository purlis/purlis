// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! One test per GitLab REST path the fake answers for `group/proj`, each driven through
//! [`Upstream::send`] as the listener drives the fake. Time is the fake's own clock: no test reads
//! or waits on the wall.

use std::io::Read;
use std::time::Duration;

use serde_json::{Value, json};

use super::super::*;

pub(super) const API: &str = "https://gitlab.com/api/v4/projects/group%2Fproj/";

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

    /// `method` on the whole `url`, with `body` as JSON (none when it is `null`).
    pub(super) fn send(&self, method: &str, url: &str, body: &Value) -> Answer {
        let bytes = if body.is_null() {
            Vec::new()
        } else {
            body.to_string().into_bytes()
        };
        let mut response = self
            .forge
            .send(UpstreamRequest {
                method: method.into(),
                url: url.into(),
                headers: vec![],
                body: bytes,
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

    /// `method` on the project's REST path `path`.
    pub(super) fn call(&self, method: &str, path: &str, body: &Value) -> Answer {
        self.send(method, &format!("{API}{path}"), body)
    }

    pub(super) fn get(&self, path: &str) -> Answer {
        self.call("GET", path, &Value::Null)
    }

    pub(super) fn tick(&self) {
        self.forge.clock().advance(Duration::from_secs(1));
    }

    /// A commit on `parent` whose tree is the parent's with `file` holding `content`.
    /// A `file` in a folder (`dir/a.txt`) is put in a folder of its own, one level deep.
    pub(super) fn commit(&self, parent: &str, file: &str, content: &str) -> String {
        let bare = self.forge.bare();
        let mut blob = git_in(bare, &["hash-object", "-w", "--stdin"], content.as_bytes());
        let (mut entry, mut mode) = (file, "100644 blob");
        if let Some((dir, name)) = file.split_once('/') {
            blob = git_in(
                bare,
                &["mktree"],
                format!("100644 blob {blob}\t{name}\n").as_bytes(),
            );
            (entry, mode) = (dir, "040000 tree");
        }
        let listing = git_in(bare, &["ls-tree", parent], b"");
        let mut lines: Vec<String> = listing
            .lines()
            .filter(|l| !l.ends_with(&format!("\t{entry}")))
            .map(str::to_owned)
            .collect();
        lines.push(format!("{mode} {blob}\t{entry}"));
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

    pub(super) fn open_mr(&self, source: &str) -> u64 {
        let made = self.call(
            "POST",
            "merge_requests",
            &json!({"source_branch": source, "target_branch": "main", "title": format!("MR {source}")}),
        );
        assert_eq!(made.status, 201, "{}", made.body);
        made.body["iid"].as_u64().unwrap()
    }

    pub(super) fn no_unknown(&self) {
        assert!(
            self.forge.unknown().is_empty(),
            "{:?}",
            self.forge.unknown()
        );
    }
}

fn iids(list: &Value) -> Vec<u64> {
    list.as_array()
        .expect("a list")
        .iter()
        .map(|i| i["iid"].as_u64().unwrap())
        .collect()
}

fn ids(list: &Value) -> Vec<u64> {
    list.as_array()
        .expect("a list")
        .iter()
        .map(|i| i["id"].as_u64().unwrap())
        .collect()
}

// --- projects and the user ---------------------------------------------------------------------

#[test]
fn a_project_reads_the_same_by_its_url_encoded_path_and_by_its_id() {
    let fx = Fx::new();

    let by_path = fx.get("");
    let by_id = fx.send("GET", "https://gitlab.com/api/v4/projects/42", &Value::Null);

    assert_eq!(by_path.status, 200, "{}", by_path.body);
    assert_eq!(by_path.body, by_id.body);
    assert_eq!(by_path.body["id"], 42);
    assert_eq!(by_path.body["path_with_namespace"], "group/proj");
    assert_eq!(by_path.body["default_branch"], "main");
    // As a new merge request's default (`force_remove_source_branch: false`).
    assert_eq!(by_path.body["remove_source_branch_after_merge"], false);
    // A path below the project answers by its id as by its path.
    fx.open_mr(&{
        fx.branch("fix", "a.txt", "a\n");
        "fix".to_owned()
    });
    let mr = fx.send(
        "GET",
        "https://gitlab.com/api/v4/projects/42/merge_requests/1",
        &Value::Null,
    );
    assert_eq!(mr.status, 200, "{}", mr.body);
    assert_eq!(mr.body["project_id"], 42);
    fx.no_unknown();
}

#[test]
fn another_project_is_gitlabs_404_project_not_found_and_no_unknown_row() {
    let fx = Fx::new();

    for url in [
        "https://gitlab.com/api/v4/projects/other%2Fproj",
        "https://gitlab.com/api/v4/projects/43/merge_requests",
    ] {
        let answer = fx.send("GET", url, &Value::Null);
        assert_eq!(answer.status, 404, "{url}");
        assert_eq!(answer.body, json!({"message": "404 Project Not Found"}));
    }
    fx.no_unknown();
}

#[test]
fn the_user_is_the_tokens_owner_tanuki() {
    let fx = Fx::new();

    let me = fx.send("GET", "https://gitlab.com/api/v4/user", &Value::Null);

    assert_eq!(me.status, 200);
    assert_eq!(me.body["username"], "tanuki");
    assert_eq!(me.body["id"], 1);
    assert_eq!(me.body["state"], "active");
    fx.no_unknown();
}

/// The one GraphQL read the fake answers: where a merge request stands, by its project and `iid`.
#[test]
fn a_merge_requests_head_is_read_by_graphql() {
    let fx = Fx::new();
    let head = fx.forge.push_from_elsewhere("work", "work.rs", "work\n");
    let open = json!({"source_branch": "work", "target_branch": "main", "title": "Work"});
    let iid = fx.send("POST", &format!("{API}merge_requests"), &open).body["iid"].to_string();
    let read = |path: &str, iid: &str| {
        let query = "query($path: ID!, $iid: String!) { project(fullPath: $path) { \
                     mergeRequest(iid: $iid) { sourceBranch targetBranch diffHeadSha \
                     sourceProject { fullPath } forceRemoveSourceBranch } } }";
        let asked = json!({"query": query, "variables": {"path": path, "iid": iid}});
        let answer = fx.send("POST", "https://gitlab.com/api/graphql", &asked);
        assert_eq!(answer.status, 200, "{}", answer.body);
        answer.body["data"]["project"].clone()
    };

    assert_eq!(
        read("group/proj", &iid)["mergeRequest"],
        json!({
            "sourceBranch": "work", "targetBranch": "main", "diffHeadSha": head,
            "sourceProject": {"fullPath": "group/proj"}, "forceRemoveSourceBranch": false,
        })
    );
    assert_eq!(read("group/proj", "99"), json!({ "mergeRequest": null }));
    assert_eq!(read("group/other", &iid), Value::Null);
    fx.no_unknown();
}

#[test]
fn any_other_gitlab_graphql_call_is_an_unknown_row() {
    let fx = Fx::new();

    let answer = fx.send(
        "POST",
        "https://gitlab.com/api/graphql",
        &json!({"query": "{ currentUser { username } }"}),
    );

    assert_eq!(answer.status, 404);
    assert_eq!(fx.forge.unknown(), ["POST gitlab.com/api/graphql"]);
}

// --- merge requests ----------------------------------------------------------------------------

#[test]
fn post_merge_requests_numbers_by_iid_per_project_and_reads_back() {
    let fx = Fx::new();
    let head = fx.branch("fix", "a.txt", "a\n");
    fx.branch("draft", "b.txt", "b\n");

    let made = fx.call(
        "POST",
        "merge_requests",
        &json!({"source_branch": "fix", "target_branch": "main", "title": "Fix it", "description": "Why", "labels": "bug,ci"}),
    );
    let draft = fx.call(
        "POST",
        "merge_requests",
        &json!({"source_branch": "draft", "target_branch": "main", "title": "Draft: later"}),
    );

    assert_eq!(made.status, 201, "{}", made.body);
    assert_eq!(made.body["iid"], 1);
    assert_eq!(made.body["project_id"], 42);
    assert_eq!(made.body["state"], "opened");
    assert_eq!(made.body["sha"], head.as_str());
    assert_eq!(made.body["source_branch"], "fix");
    assert_eq!(made.body["target_branch"], "main");
    assert_eq!(made.body["description"], "Why");
    assert_eq!(made.body["labels"], json!(["bug", "ci"]));
    assert_eq!(made.body["draft"], false);
    assert_eq!(made.body["author"]["username"], "tanuki");
    assert_eq!(
        made.body["web_url"],
        "https://gitlab.com/group/proj/-/merge_requests/1"
    );
    assert_eq!(draft.body["iid"], 2);
    assert_eq!(draft.body["draft"], true);
    assert_eq!(draft.body["work_in_progress"], true);
    let read = fx.get("merge_requests/1");
    assert_eq!(read.status, 200);
    assert_eq!(read.body["title"], "Fix it");
    assert_ne!(
        read.body["id"], read.body["iid"],
        "an id is global, an iid the project's"
    );
    fx.no_unknown();
}

#[test]
fn post_merge_requests_answers_gitlabs_errors() {
    let fx = Fx::new();
    fx.branch("fix", "a.txt", "a\n");

    let missing = fx.call("POST", "merge_requests", &json!({"source_branch": "fix"}));
    assert_eq!(missing.status, 400);
    assert_eq!(
        missing.body,
        json!({"error": "target_branch is missing, title is missing"})
    );

    fx.open_mr("fix");
    let again = fx.call(
        "POST",
        "merge_requests",
        &json!({"source_branch": "fix", "target_branch": "main", "title": "Again"}),
    );
    assert_eq!(again.status, 409, "{}", again.body);
    assert_eq!(
        again.body["message"],
        json!(["Another open merge request already exists for this source branch: !1"])
    );

    let no_branch = fx.call(
        "POST",
        "merge_requests",
        &json!({"source_branch": "nope", "target_branch": "main", "title": "Nope"}),
    );
    assert_eq!(no_branch.status, 422, "{}", no_branch.body);
    fx.no_unknown();
}

#[test]
fn a_merge_request_and_a_pipeline_each_count_their_own_iids() {
    let fx = Fx::new();
    fx.branch("fix", "a.txt", "a\n");

    let pipeline = fx
        .forge
        .gitlab_pipeline("fix", &[("build", "success", "ok\n")]);
    let iid = fx.open_mr("fix");

    assert_eq!(iid, 1);
    assert_eq!(fx.get(&format!("pipelines/{}", pipeline.id)).body["iid"], 1);
}

#[test]
fn a_merge_request_read_with_glabs_keys_is_checking_first_and_mergeable_after_a_tick() {
    let fx = Fx::new();
    fx.branch("fix", "a.txt", "a\n");
    fx.open_mr("fix");
    let path = "merge_requests/1?include_diverged_commits_count=true&include_rebase_in_progress=true&render_html=true";

    let first = fx.get(path);
    fx.tick();
    let later = fx.get(path);

    assert_eq!(first.status, 200, "{}", first.body);
    assert_eq!(first.body["detailed_merge_status"], "checking");
    assert_eq!(first.body["merge_status"], "checking");
    assert_eq!(later.body["detailed_merge_status"], "mergeable");
    assert_eq!(later.body["merge_status"], "can_be_merged");
    assert_eq!(later.body["has_conflicts"], false);
    assert_eq!(later.body["diverged_commits_count"], 0);
    assert_eq!(later.body["rebase_in_progress"], false);
    assert!(later.body["title_html"].is_string());
    fx.no_unknown();
}

#[test]
fn a_merge_request_that_conflicts_with_its_target_reads_conflict() {
    let fx = Fx::new();
    fx.branch("fix", "README.md", "theirs\n");
    let main = fx.forge.tip("main").unwrap();
    let ahead = fx.commit(&main, "README.md", "ours\n");
    fx.set("main", &ahead);
    fx.open_mr("fix");

    fx.get("merge_requests/1");
    fx.tick();
    let read = fx.get("merge_requests/1?include_diverged_commits_count=true");

    assert_eq!(read.body["detailed_merge_status"], "conflict");
    assert_eq!(read.body["merge_status"], "cannot_be_merged");
    assert_eq!(read.body["has_conflicts"], true);
    assert_eq!(read.body["diverged_commits_count"], 1);
}

#[test]
fn get_merge_requests_lists_newest_first_filtered_as_glab_asks() {
    let fx = Fx::new();
    for b in ["a", "b", "c"] {
        fx.branch(b, &format!("{b}.txt"), "x\n");
        fx.open_mr(b);
    }
    fx.call("PUT", "merge_requests/2", &json!({"state_event": "close"}));

    // `glab mr list`, as glab 1.119.0 sends it.
    let open = fx.get("merge_requests?page=1&per_page=30&state=opened");
    let by_branch = fx.get("merge_requests?per_page=30&source_branch=c");
    let all = fx.get("merge_requests");

    assert_eq!(iids(&open.body), [3, 1]);
    assert_eq!(iids(&by_branch.body), [3]);
    assert_eq!(iids(&all.body), [3, 2, 1]);
    fx.no_unknown();
}

#[test]
fn a_list_pages_with_gitlabs_x_headers_and_a_link() {
    let fx = Fx::new();
    for b in ["a", "b", "c"] {
        fx.branch(b, &format!("{b}.txt"), "x\n");
        fx.open_mr(b);
    }

    let first = fx.get("merge_requests?per_page=2");
    let second = fx.get("merge_requests?per_page=2&page=2");

    assert_eq!(iids(&first.body), [3, 2]);
    assert_eq!(first.header("x-page"), Some("1"));
    assert_eq!(first.header("x-per-page"), Some("2"));
    assert_eq!(first.header("x-next-page"), Some("2"));
    assert_eq!(first.header("x-prev-page"), Some(""));
    assert_eq!(first.header("x-total"), Some("3"));
    assert_eq!(first.header("x-total-pages"), Some("2"));
    assert!(
        first
            .header("link")
            .is_some_and(|l| l.contains("page=2") && l.contains("rel=\"next\"")),
        "{:?}",
        first.header("link")
    );
    assert_eq!(iids(&second.body), [1]);
    assert_eq!(second.header("x-next-page"), Some(""));
    assert_eq!(second.header("x-prev-page"), Some("1"));
    fx.no_unknown();
}

#[test]
fn a_query_key_the_fake_does_not_model_is_a_404_and_an_unknown_row() {
    let fx = Fx::new();

    let answer = fx.get("merge_requests?state=opened&milestone=v1&order_by=popularity");

    assert_eq!(answer.status, 404);
    assert_eq!(
        fx.forge.unknown(),
        [
            "GET gitlab.com/api/v4/projects/group%2Fproj/merge_requests?milestone&order_by=popularity"
        ]
    );
}

#[test]
fn a_body_key_the_fake_does_not_model_is_an_unknown_row_and_changes_nothing() {
    let fx = Fx::new();
    fx.branch("fix", "a.txt", "a\n");
    fx.open_mr("fix");

    let answer = fx.call(
        "PUT",
        "merge_requests/1",
        &json!({"title": "New", "assignee_id": 7}),
    );

    assert_eq!(answer.status, 404);
    assert_eq!(
        fx.forge.unknown(),
        ["PUT gitlab.com/api/v4/projects/group%2Fproj/merge_requests/1?assignee_id"]
    );
    assert_eq!(fx.get("merge_requests/1").body["title"], "MR fix");
}

#[test]
fn put_merge_requests_changes_its_title_description_labels_and_state() {
    let fx = Fx::new();
    fx.branch("fix", "a.txt", "a\n");
    fx.open_mr("fix");
    fx.tick();

    let changed = fx.call(
        "PUT",
        "merge_requests/1",
        &json!({"title": "Draft: new", "description": "d", "add_labels": "x,y", "state_event": "close"}),
    );
    let removed = fx.call(
        "PUT",
        "merge_requests/1",
        &json!({"remove_labels": "x", "state_event": "reopen"}),
    );

    assert_eq!(changed.status, 200, "{}", changed.body);
    assert_eq!(changed.body["title"], "Draft: new");
    assert_eq!(changed.body["draft"], true);
    assert_eq!(changed.body["description"], "d");
    assert_eq!(changed.body["labels"], json!(["x", "y"]));
    assert_eq!(changed.body["state"], "closed");
    assert_eq!(changed.body["closed_at"], "2026-01-01T00:00:01.000Z");
    assert_eq!(removed.body["labels"], json!(["y"]));
    assert_eq!(removed.body["state"], "opened");
    assert_eq!(removed.body["closed_at"], Value::Null);
    let missing = fx.call("PUT", "merge_requests/9", &json!({"title": "x"}));
    assert_eq!(missing.status, 404);
    assert_eq!(missing.body, json!({"message": "404 Not found"}));
    fx.no_unknown();
}

#[test]
fn put_merge_merges_the_source_into_the_target_and_notes_the_ref_events() {
    let fx = Fx::new();
    let head = fx.branch("fix", "a.txt", "a\n");
    let main = fx.forge.tip("main").unwrap();
    fx.open_mr("fix");

    let merged = fx.call(
        "PUT",
        "merge_requests/1/merge",
        &json!({"sha": head, "should_remove_source_branch": true}),
    );

    assert_eq!(merged.status, 200, "{}", merged.body);
    assert_eq!(merged.body["state"], "merged");
    let tip = fx.forge.tip("main").unwrap();
    assert_eq!(merged.body["merge_commit_sha"], tip.as_str());
    assert_ne!(tip, main);
    assert!(crate::github::git::is_ancestor(
        fx.forge.bare(),
        &head,
        &tip
    ));
    assert_eq!(fx.forge.tip("fix"), None, "the source branch is removed");
    let events: Vec<(String, Change)> = fx
        .forge
        .events()
        .into_iter()
        .map(|e| (e.branch, e.change))
        .collect();
    assert_eq!(
        events,
        [
            (
                "main".to_owned(),
                Change::Moved {
                    from: main,
                    to: tip
                }
            ),
            ("fix".to_owned(), Change::Deleted { was: head }),
        ]
    );
    fx.no_unknown();
}

#[test]
fn put_merge_answers_gitlabs_refusals() {
    let fx = Fx::new();
    let head = fx.branch("fix", "a.txt", "a\n");
    fx.open_mr("fix");

    let wrong = fx.call(
        "PUT",
        "merge_requests/1/merge",
        &json!({"sha": "0123456789012345678901234567890123456789"}),
    );
    assert_eq!(wrong.status, 409);
    assert_eq!(
        wrong.body,
        json!({"message": format!("SHA does not match HEAD of source branch: {head}")})
    );

    fx.call("PUT", "merge_requests/1", &json!({"title": "Draft: wait"}));
    let draft = fx.call("PUT", "merge_requests/1/merge", &Value::Null);
    assert_eq!(draft.status, 405);
    assert_eq!(draft.body, json!({"message": "405 Method Not Allowed"}));

    fx.call("PUT", "merge_requests/1", &json!({"title": "ready"}));
    let main = fx.forge.tip("main").unwrap();
    fx.set("main", &fx.commit(&main, "a.txt", "other\n"));
    // The check has not run since main moved: GitLab's merge service finds the conflict itself.
    let conflict = fx.call("PUT", "merge_requests/1/merge", &Value::Null);
    assert_eq!(conflict.status, 422);
    assert_eq!(conflict.body, json!({"message": "Branch cannot be merged"}));
    fx.no_unknown();
}

#[test]
fn put_merge_of_a_merge_request_already_known_to_conflict_is_405_as_the_mergeable_gate() {
    let fx = Fx::new();
    fx.branch("fix", "README.md", "theirs\n");
    let main = fx.forge.tip("main").unwrap();
    fx.set("main", &fx.commit(&main, "README.md", "ours\n"));
    fx.open_mr("fix");
    fx.get("merge_requests/1");
    fx.tick();
    assert_eq!(fx.get("merge_requests/1").body["has_conflicts"], true);

    let conflict = fx.call("PUT", "merge_requests/1/merge", &Value::Null);

    assert_eq!(conflict.status, 405);
    assert_eq!(conflict.body, json!({"message": "405 Method Not Allowed"}));
    fx.no_unknown();
}

#[test]
fn put_merge_with_the_source_branch_deleted_is_405_and_moves_nothing() {
    let fx = Fx::new();
    let head = fx.branch("fix", "a.txt", "a\n");
    fx.open_mr("fix");
    let main = fx.forge.tip("main").unwrap();
    git_ok(
        fx.forge.bare(),
        &["update-ref", "-d", "refs/heads/fix", &head],
    );

    let merge = fx.call("PUT", "merge_requests/1/merge", &Value::Null);

    assert_eq!(merge.status, 405, "{}", merge.body);
    assert_eq!(merge.body, json!({"message": "405 Method Not Allowed"}));
    assert_eq!(fx.forge.tip("main").unwrap(), main);
    assert_eq!(fx.get("merge_requests/1").body["state"], "opened");
    fx.no_unknown();
}

#[test]
fn put_merge_is_refused_where_the_protected_branchs_merge_level_is_above_the_user() {
    let fx = Fx::new();
    fx.branch("fix", "a.txt", "a\n");
    fx.open_mr("fix");
    let main = fx.forge.tip("main").unwrap();

    fx.forge.gitlab_access_level(30);
    let refused = fx.call("PUT", "merge_requests/1/merge", &Value::Null);

    assert_eq!(refused.status, 401);
    assert_eq!(refused.body, json!({"message": "401 Unauthorized"}));
    assert_eq!(fx.forge.tip("main").unwrap(), main);
    fx.forge.gitlab_access_level(40);
    assert_eq!(
        fx.call("PUT", "merge_requests/1/merge", &Value::Null)
            .status,
        200
    );
}

#[test]
fn a_merge_request_lists_the_pipelines_of_its_source_commits() {
    let fx = Fx::new();
    fx.branch("fix", "a.txt", "a\n");
    fx.branch("other", "b.txt", "b\n");
    let on_fix = fx.forge.gitlab_pipeline("fix", &[("build", "success", "")]);
    fx.forge
        .gitlab_pipeline("other", &[("build", "success", "")]);
    fx.open_mr("fix");

    let list = fx.get("merge_requests/1/pipelines");

    assert_eq!(list.status, 200);
    assert_eq!(ids(&list.body), [on_fix.id]);
    assert_eq!(list.body[0]["ref"], "fix");
    fx.no_unknown();
}

#[test]
fn approvals_count_who_approved_and_a_second_approval_is_401() {
    let fx = Fx::new();
    fx.branch("fix", "a.txt", "a\n");
    fx.open_mr("fix");

    let before = fx.get("merge_requests/1/approvals");
    let approved = fx.call("POST", "merge_requests/1/approve", &Value::Null);
    let again = fx.call("POST", "merge_requests/1/approve", &Value::Null);
    let after = fx.get("merge_requests/1/approvals");
    let state = fx.get("merge_requests/1/approval_state");
    let unapproved = fx.call("POST", "merge_requests/1/unapprove", &Value::Null);

    assert_eq!(before.status, 200);
    assert_eq!(before.body["approved_by"], json!([]));
    assert_eq!(before.body["approved"], true, "free tier: none required");
    assert_eq!(approved.status, 201, "{}", approved.body);
    assert_eq!(again.status, 401);
    assert_eq!(after.body["approved_by"][0]["user"]["username"], "tanuki");
    assert_eq!(after.body["user_has_approved"], true);
    assert_eq!(state.body["rules"], json!([]));
    assert_eq!(unapproved.status, 201);
    assert_eq!(
        fx.get("merge_requests/1/approvals").body["approved_by"],
        json!([])
    );
    fx.no_unknown();
}

#[test]
fn notes_are_created_and_listed_in_the_order_asked() {
    let fx = Fx::new();
    fx.branch("fix", "a.txt", "a\n");
    fx.open_mr("fix");

    let first = fx.call("POST", "merge_requests/1/notes", &json!({"body": "one"}));
    fx.tick();
    fx.call("POST", "merge_requests/1/notes", &json!({"body": "two"}));
    let missing = fx.call("POST", "merge_requests/1/notes", &json!({}));
    let newest = fx.get("merge_requests/1/notes");
    let oldest = fx.get("merge_requests/1/notes?sort=asc&order_by=created_at&per_page=20&page=1");

    assert_eq!(first.status, 201, "{}", first.body);
    assert_eq!(first.body["noteable_type"], "MergeRequest");
    assert_eq!(first.body["noteable_iid"], 1);
    assert_eq!(first.body["system"], false);
    assert_eq!(missing.status, 400);
    assert_eq!(missing.body, json!({"error": "body is missing"}));
    let bodies = |a: &Answer| -> Vec<String> {
        a.body
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n["body"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(bodies(&newest), ["two", "one"]);
    assert_eq!(bodies(&oldest), ["one", "two"]);
    fx.no_unknown();
}

// --- pipelines and jobs ------------------------------------------------------------------------

#[test]
fn pipelines_list_newest_first_as_glab_ci_list_asks_and_filter_by_ref_and_status() {
    let fx = Fx::new();
    fx.branch("fix", "a.txt", "a\n");
    let a = fx
        .forge
        .gitlab_pipeline("main", &[("build", "success", "")]);
    let b = fx.forge.gitlab_pipeline("fix", &[("build", "failed", "")]);

    // `glab ci list`, as glab 1.119.0 sends it.
    let list = fx.get("pipelines?order_by=id&page=1&sort=desc");
    let on_fix = fx.get("pipelines?ref=fix");
    let failed = fx.get("pipelines?status=failed");
    let oldest = fx.get("pipelines?sort=asc");

    assert_eq!(ids(&list.body), [b.id, a.id]);
    assert_eq!(list.body[0]["status"], "failed");
    assert_eq!(list.body[0]["iid"], 2);
    assert_eq!(list.body[0]["project_id"], 42);
    assert_eq!(ids(&on_fix.body), [b.id]);
    assert_eq!(ids(&failed.body), [b.id]);
    assert_eq!(ids(&oldest.body), [a.id, b.id]);
    fx.no_unknown();
}

#[test]
fn a_pipeline_reads_by_id_and_the_latest_on_a_ref_with_its_jobs() {
    let fx = Fx::new();
    fx.forge.gitlab_pipeline("main", &[("old", "success", "")]);
    let latest = fx
        .forge
        .gitlab_pipeline("main", &[("build", "success", ""), ("test", "failed", "")]);

    let read = fx.get(&format!("pipelines/{}", latest.id));
    let on_main = fx.get("pipelines/latest?ref=main");
    let jobs = fx.get(&format!("pipelines/{}/jobs?per_page=100", latest.id));
    let failed = fx.get(&format!("pipelines/{}/jobs?scope[]=failed", latest.id));
    let bridges = fx.get(&format!("pipelines/{}/bridges", latest.id));

    assert_eq!(read.status, 200);
    assert_eq!(read.body["status"], "failed");
    assert_eq!(read.body["sha"], fx.forge.tip("main").unwrap().as_str());
    assert_eq!(read.body["detailed_status"]["group"], "failed");
    assert_eq!(on_main.body["id"], latest.id);
    assert_eq!(ids(&jobs.body), latest.jobs);
    assert_eq!(jobs.body[1]["name"], "test");
    assert_eq!(jobs.body[1]["pipeline"]["id"], latest.id);
    assert_eq!(ids(&failed.body), [latest.jobs[1]]);
    assert_eq!(bridges.body, json!([]));
    let none = fx.get("pipelines/latest?ref=nope");
    assert_eq!(none.status, 404);
    assert_eq!(none.body, json!({"message": "404 Not found"}));
    fx.no_unknown();
}

#[test]
fn a_job_reads_with_its_trace() {
    let fx = Fx::new();
    let p = fx
        .forge
        .gitlab_pipeline("main", &[("build", "success", "Running\nJOBLOGLINE\n")]);
    let job = p.jobs[0];

    let read = fx.get(&format!("jobs/{job}"));
    let trace = fx.get(&format!("jobs/{job}/trace"));

    assert_eq!(read.status, 200);
    assert_eq!(read.body["name"], "build");
    assert_eq!(read.body["status"], "success");
    assert_eq!(read.body["pipeline"]["id"], p.id);
    assert_eq!(trace.status, 200);
    assert_eq!(trace.body, "Running\nJOBLOGLINE\n");
    assert_eq!(trace.header("content-type"), Some("text/plain"));
    let missing = fx.get("jobs/999");
    assert_eq!(missing.status, 404);
    assert_eq!(missing.body, json!({"message": "404 Not found"}));
    fx.no_unknown();
}

#[test]
fn play_starts_a_manual_job_and_refuses_another() {
    let fx = Fx::new();
    let p = fx.forge.gitlab_pipeline(
        "main",
        &[("build", "success", ""), ("deploy", "manual", "")],
    );

    let played = fx.call("POST", &format!("jobs/{}/play", p.jobs[1]), &Value::Null);
    let refused = fx.call("POST", &format!("jobs/{}/play", p.jobs[0]), &Value::Null);

    assert_eq!(played.status, 200, "{}", played.body);
    assert_eq!(played.body["status"], "pending");
    assert_eq!(played.body["id"], p.jobs[1]);
    assert_eq!(refused.status, 400);
    assert_eq!(
        refused.body,
        json!({"message": "400 Bad request - Unplayable Job"})
    );
    assert_eq!(
        fx.get(&format!("pipelines/{}", p.id)).body["status"],
        "pending"
    );
    fx.no_unknown();
}

#[test]
fn retry_makes_a_new_job_and_marks_the_old_one_retried() {
    let fx = Fx::new();
    let p = fx
        .forge
        .gitlab_pipeline("main", &[("build", "failed", ""), ("deploy", "manual", "")]);

    let retried = fx.call("POST", &format!("jobs/{}/retry", p.jobs[0]), &Value::Null);
    let refused = fx.call("POST", &format!("jobs/{}/retry", p.jobs[1]), &Value::Null);

    assert_eq!(retried.status, 201, "{}", retried.body);
    let new = retried.body["id"].as_u64().unwrap();
    assert!(!p.jobs.contains(&new));
    assert_eq!(retried.body["status"], "pending");
    assert_eq!(retried.body["name"], "build");
    assert_eq!(refused.status, 403);
    assert_eq!(
        refused.body,
        json!({"message": "403 Forbidden - Job is not retryable"})
    );
    let jobs = fx.get(&format!("pipelines/{}/jobs", p.id));
    assert_eq!(
        ids(&jobs.body),
        [p.jobs[1], new],
        "a retried job is left out"
    );
    let all = fx.get(&format!("pipelines/{}/jobs?include_retried=true", p.id));
    assert_eq!(ids(&all.body), [p.jobs[0], p.jobs[1], new]);
    fx.no_unknown();
}

#[test]
fn a_pipelines_retry_retries_its_failed_jobs() {
    let fx = Fx::new();
    let p = fx
        .forge
        .gitlab_pipeline("main", &[("build", "success", ""), ("test", "failed", "")]);

    let retried = fx.call("POST", &format!("pipelines/{}/retry", p.id), &Value::Null);

    assert_eq!(retried.status, 201, "{}", retried.body);
    assert_eq!(retried.body["status"], "pending");
    let jobs = fx.get(&format!("pipelines/{}/jobs", p.id));
    let statuses: Vec<&str> = jobs
        .body
        .as_array()
        .unwrap()
        .iter()
        .map(|j| j["status"].as_str().unwrap())
        .collect();
    assert_eq!(statuses, ["success", "pending"]);
    fx.no_unknown();
}

#[test]
fn a_pipeline_whose_jobs_were_all_skipped_is_skipped() {
    let fx = Fx::new();
    let p = fx
        .forge
        .gitlab_pipeline("main", &[("build", "skipped", ""), ("test", "skipped", "")]);

    assert_eq!(
        fx.get(&format!("pipelines/{}", p.id)).body["status"],
        "skipped"
    );
    // A skipped job beside a passed one does not hold the pipeline back.
    let mixed = fx
        .forge
        .gitlab_pipeline("main", &[("build", "success", ""), ("lint", "skipped", "")]);
    assert_eq!(
        fx.get(&format!("pipelines/{}", mixed.id)).body["status"],
        "success"
    );
}

#[test]
fn a_failed_job_allowed_to_fail_does_not_fail_its_pipeline() {
    let fx = Fx::new();
    let p = fx
        .forge
        .gitlab_pipeline("main", &[("build", "success", ""), ("lint", "failed", "")]);
    assert_eq!(
        fx.get(&format!("pipelines/{}", p.id)).body["status"],
        "failed"
    );

    fx.forge.gitlab_allow_failure(p.jobs[1]);

    assert_eq!(
        fx.get(&format!("pipelines/{}", p.id)).body["status"],
        "success"
    );
    assert_eq!(
        fx.get(&format!("jobs/{}", p.jobs[1])).body["allow_failure"],
        true
    );
    assert_eq!(
        fx.get(&format!("jobs/{}", p.jobs[0])).body["allow_failure"],
        false
    );
}

#[test]
#[should_panic(expected = "not a GitLab job status")]
fn a_scripted_job_status_outside_gitlabs_set_panics() {
    let fx = Fx::new();
    fx.forge.gitlab_pipeline("main", &[("build", "passed", "")]);
}

#[test]
#[should_panic(expected = "not a GitLab job status")]
fn a_job_finished_with_a_status_outside_gitlabs_set_panics() {
    let fx = Fx::new();
    let p = fx
        .forge
        .gitlab_pipeline("main", &[("build", "running", "")]);
    fx.forge.gitlab_finish_job(p.jobs[0], "ok", "");
}

#[test]
fn a_job_the_test_finishes_moves_its_pipeline() {
    let fx = Fx::new();
    let p = fx
        .forge
        .gitlab_pipeline("main", &[("deploy", "manual", "")]);
    fx.call("POST", &format!("jobs/{}/play", p.jobs[0]), &Value::Null);

    fx.forge
        .gitlab_finish_job(p.jobs[0], "success", "deployed\n");

    assert_eq!(
        fx.get(&format!("pipelines/{}", p.id)).body["status"],
        "success"
    );
    assert_eq!(
        fx.get(&format!("jobs/{}/trace", p.jobs[0])).body,
        "deployed\n"
    );
}

// --- the repository ----------------------------------------------------------------------------

#[test]
fn repository_files_read_a_file_at_a_ref_as_base64_and_raw() {
    let fx = Fx::new();
    fx.branch("fix", "dir/a.txt", "hello a\n");

    let file = fx.get("repository/files/dir%2Fa.txt?ref=fix");
    let raw = fx.get("repository/files/dir%2Fa.txt/raw?ref=fix");

    assert_eq!(file.status, 200, "{}", file.body);
    assert_eq!(file.body["file_path"], "dir/a.txt");
    assert_eq!(file.body["file_name"], "a.txt");
    assert_eq!(file.body["encoding"], "base64");
    assert_eq!(file.body["content"], "aGVsbG8gYQo=");
    assert_eq!(file.body["size"], 8);
    assert_eq!(file.body["ref"], "fix");
    assert_eq!(raw.body, "hello a\n");
    let missing = fx.get("repository/files/nope.txt?ref=main");
    assert_eq!(missing.status, 404);
    assert_eq!(missing.body, json!({"message": "404 File Not Found"}));
    let no_ref = fx.get("repository/files/README.md");
    assert_eq!(no_ref.status, 400);
    assert_eq!(no_ref.body, json!({"error": "ref is missing"}));
    fx.no_unknown();
}

#[test]
fn compare_lists_the_commits_and_diffs_between_two_refs() {
    let fx = Fx::new();
    let head = fx.branch("fix", "a.txt", "a\n");

    let compare = fx.get("repository/compare?from=main&to=fix");

    assert_eq!(compare.status, 200, "{}", compare.body);
    assert_eq!(compare.body["commit"]["id"], head.as_str());
    assert_eq!(compare.body["commits"].as_array().unwrap().len(), 1);
    assert_eq!(compare.body["diffs"][0]["new_path"], "a.txt");
    assert_eq!(compare.body["diffs"][0]["new_file"], true);
    assert!(
        compare.body["diffs"][0]["diff"]
            .as_str()
            .unwrap()
            .contains("+a")
    );
    assert_eq!(compare.body["compare_same_ref"], false);
    let missing = fx.get("repository/compare?from=main&to=nope");
    assert_eq!(missing.status, 404);
    fx.no_unknown();
}

#[test]
fn branches_and_tags_read_from_the_repo_with_their_protection() {
    let fx = Fx::new();
    let head = fx.branch("feature/x", "a.txt", "a\n");
    git_ok(fx.forge.bare(), &["tag", "v1", &head]);

    let branches = fx.get("repository/branches");
    let main = fx.get("repository/branches/main");
    let feature = fx.get("repository/branches/feature%2Fx");
    let tags = fx.get("repository/tags");
    let tag = fx.get("repository/tags/v1");
    let commit = fx.get(&format!("repository/commits/{head}"));

    let names: Vec<&str> = branches
        .body
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["feature/x", "main"]);
    assert_eq!(main.body["protected"], true);
    assert_eq!(main.body["default"], true);
    assert_eq!(main.body["developers_can_push"], false);
    assert_eq!(feature.body["commit"]["id"], head.as_str());
    assert_eq!(feature.body["protected"], false);
    assert_eq!(tags.body[0]["name"], "v1");
    assert_eq!(tag.body["commit"]["id"], head.as_str());
    assert_eq!(commit.body["id"], head.as_str());
    assert_eq!(commit.body["parent_ids"].as_array().unwrap().len(), 1);
    let missing = fx.get("repository/branches/nope");
    assert_eq!(missing.status, 404);
    assert_eq!(missing.body, json!({"message": "404 Branch Not Found"}));
    assert_eq!(
        fx.get("repository/tags/nope").body,
        json!({"message": "404 Tag Not Found"})
    );
    fx.no_unknown();
}

#[test]
fn protected_branches_carry_push_and_merge_access_levels() {
    let fx = Fx::new();

    let list = fx.get("protected_branches");
    let made = fx.call(
        "POST",
        "protected_branches",
        &json!({"name": "release/*", "push_access_level": 0, "merge_access_level": 30}),
    );
    let read = fx.get("protected_branches/release%2F*");
    let again = fx.call("POST", "protected_branches", &json!({"name": "release/*"}));
    fx.branch("release/1", "a.txt", "a\n");
    let branch = fx.get("repository/branches/release%2F1");
    let removed = fx.call("DELETE", "protected_branches/release%2F*", &Value::Null);

    assert_eq!(list.body[0]["name"], "main");
    assert_eq!(list.body[0]["push_access_levels"][0]["access_level"], 40);
    assert_eq!(
        list.body[0]["merge_access_levels"][0]["access_level_description"],
        "Maintainers"
    );
    assert_eq!(made.status, 201, "{}", made.body);
    assert_eq!(read.body["push_access_levels"][0]["access_level"], 0);
    assert_eq!(
        read.body["push_access_levels"][0]["access_level_description"],
        "No one"
    );
    assert_eq!(read.body["merge_access_levels"][0]["access_level"], 30);
    assert_eq!(again.status, 409);
    assert_eq!(
        again.body,
        json!({"message": "Protected branch 'release/*' already exists"})
    );
    assert_eq!(branch.body["protected"], true);
    assert_eq!(branch.body["developers_can_merge"], true);
    assert_eq!(branch.body["developers_can_push"], false);
    assert_eq!(removed.status, 204);
    assert_eq!(fx.get("protected_branches/release%2F*").status, 404);
    fx.no_unknown();
}

/// **A group's protected branch rules** (#10084): GitLab Premium keeps them for every project of
/// the group, beside the project's own, and the project's own list leaves them out. A branch they
/// cover is protected, with the most permissive of the rules that apply to it.
#[test]
fn a_groups_protected_branch_rules_protect_its_projects_branches() {
    let fx = Fx::new();
    let group = "https://gitlab.com/api/v4/groups/7/protected_branches";

    let none = fx.send("GET", &format!("{group}?per_page=100&page=1"), &Value::Null);
    let made = fx.send(
        "POST",
        "https://gitlab.com/api/v4/groups/group/protected_branches",
        &json!({"name": "task/*", "push_access_level": 40, "merge_access_level": 30}),
    );
    let listed = fx.send("GET", group, &Value::Null);
    let other = fx.send(
        "GET",
        "https://gitlab.com/api/v4/groups/8/protected_branches",
        &Value::Null,
    );
    fx.branch("task/x", "a.txt", "a\n");
    let branch = fx.get("repository/branches/task%2Fx");
    let project = fx.get("protected_branches");

    assert_eq!(none.status, 200);
    assert_eq!(none.body, json!([]));
    assert_eq!(none.header("x-next-page"), Some(""));
    assert_eq!(made.status, 201, "{}", made.body);
    assert_eq!(listed.body[0]["name"], "task/*");
    assert_eq!(other.status, 404);
    assert_eq!(branch.body["protected"], true);
    assert_eq!(branch.body["developers_can_push"], false);
    assert_eq!(branch.body["developers_can_merge"], true);
    let names: Vec<&str> = project
        .body
        .as_array()
        .unwrap()
        .iter()
        .map(|rule| rule["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["main"]);
    fx.no_unknown();
}

// --- issues, labels and milestones ---------------------------------------------------------------

impl Fx {
    /// A new issue titled `title`, with `more` beside the title; its `iid`.
    fn open_issue(&self, title: &str, more: &Value) -> u64 {
        let mut body = json!({"title": title});
        if let (Some(body), Some(more)) = (body.as_object_mut(), more.as_object()) {
            body.extend(more.clone());
        }
        let made = self.call("POST", "issues", &body);
        assert_eq!(made.status, 201, "{}", made.body);
        made.body["iid"].as_u64().unwrap()
    }

    /// A new milestone titled `title`; its `id`, which its endpoints name.
    fn milestone(&self, title: &str) -> u64 {
        let made = self.call("POST", "milestones", &json!({"title": title}));
        assert_eq!(made.status, 201, "{}", made.body);
        made.body["id"].as_u64().unwrap()
    }
}

#[test]
fn post_issues_numbers_by_iid_apart_from_merge_requests_and_reads_back() {
    let fx = Fx::new();
    fx.branch("fix", "a.txt", "a\n");
    fx.open_mr("fix");

    let made = fx.call(
        "POST",
        "issues",
        &json!({"title": "Port the picker", "description": "Why.", "labels": "b,a"}),
    );
    let read = fx.get("issues/1");
    let missing = fx.call("POST", "issues", &json!({"description": "no title"}));
    let absent = fx.get("issues/9");

    assert_eq!(made.status, 201, "{}", made.body);
    assert_eq!(
        made.body["iid"], 1,
        "issues count apart from merge requests"
    );
    assert_eq!(made.body["state"], "opened");
    assert_eq!(made.body["labels"], json!(["a", "b"]));
    assert_eq!(made.body["milestone"], Value::Null);
    assert_eq!(
        made.body["web_url"],
        "https://gitlab.com/group/proj/-/work_items/1"
    );
    assert_eq!(made.body["references"]["full"], "group/proj#1");
    assert_eq!(read.status, 200);
    assert_eq!(read.body["title"], "Port the picker");
    assert_eq!(read.body["description"], "Why.");
    assert_eq!(read.body["id"], made.body["id"]);
    assert_eq!(missing.status, 400);
    assert_eq!(missing.body, json!({"error": "title is missing"}));
    assert_eq!(absent.status, 404);
    assert_eq!(absent.body, json!({"message": "404 Not found"}));
    fx.no_unknown();
}

#[test]
fn get_issues_filters_by_state_labels_milestone_and_search_newest_first() {
    let fx = Fx::new();
    let v1 = fx.milestone("v1");
    fx.open_issue("Port the picker", &json!({"labels": "ui"}));
    fx.tick();
    fx.open_issue(
        "The picker crashes on an empty list",
        &json!({"labels": "ui,bug", "milestone_id": v1}),
    );
    fx.tick();
    fx.open_issue(
        "Docs",
        &json!({"description": "A picker crash, written up"}),
    );
    fx.tick();
    fx.call("PUT", "issues/2", &json!({"state_event": "close"}));

    let all = fx.get("issues");
    let opened = fx.get("issues?state=opened");
    let closed = fx.get("issues?state=closed");
    let both_labels = fx.get("issues?labels=ui,bug&state=all");
    let no_label = fx.get("issues?labels=None");
    let in_v1 = fx.get("issues?milestone=v1");
    let no_milestone = fx.get("issues?milestone=None");
    let search = fx.get("issues?search=picker%20crash&per_page=5");
    let oldest = fx.get("issues?order_by=created_at&sort=asc");
    let updated = fx.get("issues?order_by=updated_at");

    assert_eq!(iids(&all.body), [3, 2, 1]);
    assert_eq!(iids(&opened.body), [3, 1]);
    assert_eq!(iids(&closed.body), [2]);
    assert_eq!(iids(&both_labels.body), [2]);
    assert_eq!(iids(&no_label.body), [3]);
    assert_eq!(iids(&in_v1.body), [2]);
    assert_eq!(iids(&no_milestone.body), [3, 1]);
    // Every word in the title, or every word in the description.
    assert_eq!(iids(&search.body), [3, 2]);
    assert_eq!(iids(&oldest.body), [1, 2, 3]);
    assert_eq!(iids(&updated.body)[0], 2, "the close is the latest update");
    fx.no_unknown();
}

#[test]
fn get_issues_updated_after_lists_those_changed_on_or_after_it_as_the_item_fill_asks() {
    let fx = Fx::new();
    fx.open_issue("First", &json!({}));
    fx.tick();
    fx.open_issue("Second", &json!({}));
    fx.tick();
    fx.open_issue("Third", &json!({}));
    let asked = |after: &str| {
        fx.get(&format!(
            "issues?state=all&order_by=updated_at&sort=asc&scope=all&updated_after={after}\
             &per_page=100&page=1"
        ))
    };

    // The fake's clock starts at 2026-01-01T00:00:00Z, and each tick is a second.
    assert_eq!(iids(&asked("2025-10-03T00%3A00%3A00Z").body), [1, 2, 3]);
    assert_eq!(iids(&asked("2026-01-01T00%3A00%3A01Z").body), [2, 3]);
    assert_eq!(
        iids(&asked("2026-01-01T00%3A00%3A01.000Z").body),
        [2, 3],
        "GitLab's own milliseconds read the same"
    );
    assert_eq!(
        iids(&asked("2026-01-01T00%3A00%3A01.5Z").body),
        [3],
        "an issue changed before the half second is before it"
    );
    assert_eq!(
        iids(&asked("2026-01-01T00%3A00%3A03Z").body),
        Vec::<u64>::new()
    );
    fx.no_unknown();

    let unread = asked("yesterday");
    assert_eq!(
        unread.status, 404,
        "a time the fake cannot read is not modelled"
    );
    assert_eq!(fx.forge.unknown().len(), 1, "{:?}", fx.forge.unknown());
}

#[test]
fn get_issues_pages_a_hundred_at_a_time_as_purlis_reads_them() {
    let fx = Fx::new();
    for n in 0..101 {
        fx.open_issue(&format!("Issue {n}"), &json!({}));
    }

    let first = fx.get("issues?state=all&per_page=100&page=1");
    let second = fx.get("issues?state=all&per_page=100&page=2");

    assert_eq!(first.body.as_array().unwrap().len(), 100);
    assert_eq!(first.header("x-total"), Some("101"));
    assert_eq!(first.header("x-next-page"), Some("2"));
    assert_eq!(iids(&second.body), [1]);
    assert_eq!(second.header("x-next-page"), Some(""));
    fx.no_unknown();
}

#[test]
fn put_issues_changes_title_body_labels_milestone_assignee_and_state() {
    let fx = Fx::new();
    let v1 = fx.milestone("v1");
    fx.open_issue("Old", &json!({"labels": "a"}));
    fx.tick();

    let changed = fx.call(
        "PUT",
        "issues/1",
        &json!({
            "title": "New",
            "description": "Body",
            "labels": "x,y",
            "milestone_id": v1,
            "assignee_ids": [1],
            "state_event": "close",
        }),
    );
    fx.tick();
    let more = fx.call(
        "PUT",
        "issues/1",
        &json!({"add_labels": "z", "remove_labels": "x", "milestone_id": 0, "state_event": "reopen"}),
    );
    let missing = fx.call("PUT", "issues/9", &json!({"title": "x"}));

    assert_eq!(changed.status, 200, "{}", changed.body);
    assert_eq!(changed.body["title"], "New");
    assert_eq!(changed.body["description"], "Body");
    assert_eq!(changed.body["labels"], json!(["x", "y"]));
    assert_eq!(changed.body["milestone"]["id"], v1);
    assert_eq!(changed.body["milestone"]["title"], "v1");
    assert_eq!(changed.body["assignees"][0]["username"], "tanuki");
    assert_eq!(changed.body["state"], "closed");
    assert_eq!(changed.body["closed_at"], "2026-01-01T00:00:01.000Z");
    assert_eq!(changed.body["closed_by"]["username"], "tanuki");
    assert_eq!(more.body["labels"], json!(["y", "z"]));
    assert_eq!(more.body["milestone"], Value::Null);
    assert_eq!(more.body["state"], "opened");
    assert_eq!(more.body["closed_at"], Value::Null);
    assert_eq!(more.body["updated_at"], "2026-01-01T00:00:02.000Z");
    assert_eq!(missing.status, 404);
    fx.no_unknown();
}

#[test]
fn an_issues_milestone_or_assignee_the_fake_does_not_know_is_an_unknown_row_and_changes_nothing() {
    let fx = Fx::new();
    fx.open_issue("One", &json!({}));

    let milestone = fx.call(
        "PUT",
        "issues/1",
        &json!({"milestone_id": 77, "title": "x"}),
    );
    let unknown_after_milestone = fx.forge.unknown().len();
    let assignee = fx.call("PUT", "issues/1", &json!({"assignee_ids": [2]}));

    assert_eq!(milestone.status, 404);
    assert_eq!(unknown_after_milestone, 1);
    assert_eq!(assignee.status, 404);
    assert_eq!(fx.forge.unknown().len(), 2);
    assert_eq!(fx.get("issues/1").body["title"], "One");
}

#[test]
fn issue_notes_are_created_and_listed_in_the_order_asked() {
    let fx = Fx::new();
    fx.open_issue("One", &json!({}));

    let first = fx.call("POST", "issues/1/notes", &json!({"body": "Seen again."}));
    fx.tick();
    fx.call("POST", "issues/1/notes", &json!({"body": "And again."}));
    let empty = fx.call("POST", "issues/1/notes", &json!({"body": ""}));
    let newest = fx.get("issues/1/notes");
    let oldest = fx.get("issues/1/notes?sort=asc&order_by=created_at");
    let none = fx.call("POST", "issues/9/notes", &json!({"body": "x"}));

    assert_eq!(first.status, 201, "{}", first.body);
    assert_eq!(first.body["noteable_type"], "Issue");
    assert_eq!(first.body["noteable_iid"], 1);
    assert_eq!(empty.status, 400);
    assert_eq!(empty.body, json!({"error": "body is missing"}));
    let bodies = |a: &Answer| -> Vec<String> {
        a.body
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n["body"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(bodies(&newest), ["And again.", "Seen again."]);
    assert_eq!(bodies(&oldest), ["Seen again.", "And again."]);
    assert_eq!(fx.get("issues/1").body["user_notes_count"], 2);
    assert_eq!(none.status, 404);
    fx.no_unknown();
}

#[test]
fn labels_an_issue_names_are_made_and_listed_with_their_counts() {
    let fx = Fx::new();
    let made = fx.call(
        "POST",
        "labels",
        &json!({"name": "bug", "color": "#d9534f", "description": "Broken"}),
    );
    let again = fx.call(
        "POST",
        "labels",
        &json!({"name": "bug", "color": "#000000"}),
    );
    let missing = fx.call("POST", "labels", &json!({}));
    fx.open_issue("One", &json!({"labels": "bug,ui"}));
    fx.open_issue("Two", &json!({"labels": "ui"}));
    fx.call("PUT", "issues/2", &json!({"state_event": "close"}));

    let plain = fx.get("labels");
    let counted = fx.get("labels?with_counts=true&include_ancestor_groups=true");
    let search = fx.get("labels?search=U");

    assert_eq!(made.status, 201, "{}", made.body);
    assert_eq!(made.body["color"], "#d9534f");
    assert_eq!(again.status, 409);
    assert_eq!(again.body, json!({"message": "Label already exists"}));
    assert_eq!(missing.status, 400);
    assert_eq!(
        missing.body,
        json!({"error": "name is missing, color is missing"})
    );
    let names = |a: &Answer| -> Vec<String> {
        a.body
            .as_array()
            .unwrap()
            .iter()
            .map(|l| l["name"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(names(&plain), ["bug", "ui"]);
    assert_eq!(
        plain.body[1]["color"], "#6699cc",
        "made by the issue's write"
    );
    assert_eq!(plain.body[0].get("open_issues_count"), None);
    assert_eq!(counted.body[0]["open_issues_count"], 1);
    assert_eq!(counted.body[1]["open_issues_count"], 1);
    assert_eq!(counted.body[1]["closed_issues_count"], 1);
    assert_eq!(names(&search), ["bug", "ui"]);
    fx.no_unknown();
}

#[test]
fn milestones_are_made_listed_closed_and_count_their_issues() {
    let fx = Fx::new();
    let made = fx.call(
        "POST",
        "milestones",
        &json!({"title": "v1", "due_date": "2026-03-31", "start_date": "2026-01-01"}),
    );
    let v1 = made.body["id"].as_u64().unwrap();
    let v2 = fx.milestone("v2");
    let again = fx.call("POST", "milestones", &json!({"title": "v1"}));
    fx.open_issue("One", &json!({"milestone_id": v1}));
    fx.open_issue("Two", &json!({"milestone_id": v1}));
    fx.open_issue("Three", &json!({"milestone_id": v2}));
    fx.open_issue("Four", &json!({}));
    fx.call("PUT", "issues/1", &json!({"state_event": "close"}));

    let progress = fx.get("issues_statistics?milestone=v1");
    let everything = fx.get("issues_statistics");
    let issues = fx.get(&format!("milestones/{v1}/issues"));
    let closed = fx.call(
        "PUT",
        &format!("milestones/{v2}"),
        &json!({"state_event": "close"}),
    );
    let active = fx.get("milestones?state=active");
    let all = fx.get("milestones?per_page=100&page=1");
    let read = fx.get(&format!("milestones/{v1}"));

    assert_eq!(made.status, 201, "{}", made.body);
    assert_eq!(made.body["iid"], 1);
    assert_eq!(made.body["state"], "active");
    assert_eq!(made.body["due_date"], "2026-03-31");
    assert_eq!(made.body["start_date"], "2026-01-01");
    assert_eq!(made.body["expired"], false);
    assert_eq!(again.status, 400);
    assert_eq!(
        progress.body,
        json!({"statistics": {"counts": {"all": 2, "closed": 1, "opened": 1}}})
    );
    assert_eq!(everything.body["statistics"]["counts"]["all"], 4);
    assert_eq!(iids(&issues.body), [1, 2]);
    assert_eq!(closed.body["state"], "closed");
    assert_eq!(ids(&active.body), [v1]);
    assert_eq!(ids(&all.body), [v2, v1]);
    assert_eq!(read.body["title"], "v1");
    assert_eq!(fx.get("milestones/9999").status, 404);
    fx.no_unknown();
}

#[test]
fn merging_into_main_closes_the_issues_its_description_says_it_closes() {
    let fx = Fx::new();
    for title in ["One", "Two", "Three", "Four", "Five"] {
        fx.open_issue(title, &json!({}));
    }
    fx.branch("fix", "a.txt", "a\n");
    let made = fx.call(
        "POST",
        "merge_requests",
        &json!({
            "source_branch": "fix",
            "target_branch": "main",
            "title": "Fix it",
            "description": "Closes #1, #2 and group/proj#3.\n\nSee #4.",
        }),
    );
    assert_eq!(made.status, 201, "{}", made.body);
    fx.tick();

    let merged = fx.call("PUT", "merge_requests/1/merge", &Value::Null);

    assert_eq!(merged.status, 200, "{}", merged.body);
    let closed = fx.get("issues?state=closed");
    assert_eq!(iids(&closed.body), [3, 2, 1]);
    assert_eq!(closed.body[0]["closed_at"], "2026-01-01T00:00:01.000Z");
    assert_eq!(closed.body[0]["closed_by"]["username"], "tanuki");
    assert_eq!(iids(&fx.get("issues?state=opened").body), [5, 4]);
    fx.no_unknown();
}

#[test]
fn merging_into_another_branch_closes_nothing() {
    let fx = Fx::new();
    fx.open_issue("One", &json!({}));
    let main = fx.forge.tip("main").unwrap();
    fx.set("release", &main);
    fx.branch("fix", "a.txt", "a\n");
    fx.call(
        "POST",
        "merge_requests",
        &json!({"source_branch": "fix", "target_branch": "release", "title": "Fix", "description": "Fixes #1"}),
    );

    let merged = fx.call("PUT", "merge_requests/1/merge", &Value::Null);

    assert_eq!(merged.status, 200, "{}", merged.body);
    assert_eq!(fx.get("issues/1").body["state"], "opened");
    fx.no_unknown();
}

#[test]
fn the_closing_pattern_reads_gitlabs_keywords_lists_and_references() {
    use super::closing_iids;
    assert_eq!(closing_iids("Closes #4"), [4]);
    assert_eq!(closing_iids("closed: #4"), [4]);
    assert_eq!(closing_iids("FIXES #1, #2, and #3"), [1, 2, 3]);
    assert_eq!(closing_iids("Resolving group/proj#5 and #6"), [5, 6]);
    assert_eq!(
        closing_iids("Implements https://gitlab.com/group/proj/-/issues/7"),
        [7]
    );
    assert_eq!(
        closing_iids("fix https://gitlab.com/group/proj/-/work_items/8"),
        [8]
    );
    assert_eq!(closing_iids("Closes #4\nRelated to #5"), [4]);
    assert_eq!(
        closing_iids("See #4. Unfixes #5. other/proj#6"),
        Vec::<u64>::new()
    );
    assert_eq!(closing_iids("Closes other/proj#6"), Vec::<u64>::new());
}

// --- the recorded answers' shapes --------------------------------------------------------------

/// Where `fake` lacks a key `recorded` has, or holds another kind of value there. A `null` in
/// the recording says nothing of the kind; a list's first items are compared.
fn shape_gaps(recorded: &Value, fake: &Value, at: &str, gaps: &mut Vec<String>) {
    match (recorded, fake) {
        (Value::Null, _) => {}
        (Value::Object(r), Value::Object(f)) => {
            for (key, value) in r {
                let here = format!("{at}.{key}");
                match f.get(key) {
                    Some(f) => shape_gaps(value, f, &here, gaps),
                    None => gaps.push(format!("{here} is missing")),
                }
            }
        }
        (Value::Array(r), Value::Array(f)) => match (r.first(), f.first()) {
            (Some(r), Some(f)) => shape_gaps(r, f, &format!("{at}[]"), gaps),
            (Some(_), None) => gaps.push(format!("{at} is an empty list")),
            _ => {}
        },
        (Value::Bool(_), Value::Bool(_))
        | (Value::Number(_), Value::Number(_))
        | (Value::String(_), Value::String(_)) => {}
        (r, f) => gaps.push(format!("{at} is {f}, where the recording has {r}")),
    }
}

/// Replays each REST exchange of `recordings/gitlab/<name>.json` whose path is one of the
/// project's issues', against the fake, and returns where an answer's shape is not the
/// recorded one. `adjust` changes the fields first (an id the fake gave something else).
fn recorded_shape_gaps(
    fx: &Fx,
    name: &str,
    adjust: &dyn Fn(&mut serde_json::Map<String, Value>),
) -> Vec<String> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../purlis-core/tests/forge_contract/gitlab")
        .join(format!("{name}.json"));
    let recording: Value =
        serde_json::from_str(&std::fs::read_to_string(&path).expect("the recording reads"))
            .expect("the recording is JSON");
    let mut gaps = Vec::new();
    let mut replayed = 0;
    for exchange in recording["exchanges"].as_array().expect("exchanges") {
        let rest = &exchange["call"]["endpoint"]["rest"];
        let Some(below) = rest["path"]
            .as_str()
            .and_then(|p| p.strip_prefix("projects/acme%2Fapi/"))
            .filter(|p| p.starts_with("issues"))
        else {
            continue;
        };
        let method = rest["method"].as_str().unwrap_or("GET");
        let mut body = serde_json::Map::new();
        for field in exchange["call"]["fields"].as_array().into_iter().flatten() {
            let (kind, pair) = field
                .as_object()
                .and_then(|f| f.iter().next())
                .expect("a field");
            let (k, v) = (pair[0].as_str().unwrap(), pair[1].as_str().unwrap());
            let value = if kind == "typed" {
                serde_json::from_str(v).unwrap_or_else(|_| json!(v))
            } else {
                json!(v)
            };
            body.insert(k.to_owned(), value);
        }
        adjust(&mut body);
        let body = if body.is_empty() {
            Value::Null
        } else {
            Value::Object(body)
        };
        let answer = fx.call(method, below, &body);
        assert!(
            (200..300).contains(&answer.status),
            "{name}: {method} {below} answered {}: {}",
            answer.status,
            answer.body
        );
        let out = exchange["reply"]["out"]
            .as_str()
            .expect("a recorded answer");
        let recorded: Value = serde_json::from_str(out).expect("the recorded answer is JSON");
        shape_gaps(
            &recorded,
            &answer.body,
            &format!("{name}: {method} {below}"),
            &mut gaps,
        );
        replayed += 1;
    }
    assert!(replayed > 0, "{name} has no issue exchange to replay");
    gaps
}

#[test]
fn the_fakes_issue_answers_have_the_shapes_the_gitlab_recordings_hold() {
    // Each makes issue 12, and `add_comment` then comments on it.
    for name in ["create", "add_comment"] {
        let fx = Fx::new();
        for n in 1..=11 {
            fx.open_issue(&format!("Issue {n}"), &json!({}));
        }
        let gaps = recorded_shape_gaps(&fx, name, &|_| {});
        assert!(gaps.is_empty(), "{gaps:#?}");
        fx.no_unknown();
    }

    let fx = Fx::new();
    fx.open_issue(
        "Port the picker",
        &json!({"description": "What the todo said."}),
    );
    fx.open_issue(
        "The picker crashes on an empty list",
        &json!({"description": "It crashes."}),
    );
    let gaps = recorded_shape_gaps(&fx, "search", &|_| {});
    assert!(gaps.is_empty(), "{gaps:#?}");

    // `read` asks for issue 12, assigned and in a milestone.
    let fx = Fx::new();
    let v1 = fx.milestone("v1");
    fx.call(
        "PUT",
        &format!("milestones/{v1}"),
        &json!({"due_date": "2026-10-31"}),
    );
    for n in 1..=12 {
        fx.open_issue(
            &format!("Issue {n}"),
            &json!({"labels": "charter::ws::alpha", "milestone_id": v1, "assignee_ids": [1],
                    "description": "What the todo said.\n\nSecond paragraph."}),
        );
    }
    fx.call("PUT", "issues/12", &json!({"state_event": "close"}));
    let gaps = recorded_shape_gaps(&fx, "read", &|_| {});
    assert!(gaps.is_empty(), "{gaps:#?}");
    fx.no_unknown();

    // `update` (W11) changes issue 12, assigned, and puts it in milestone `v1`, which the
    // recording names by GitLab's id (501) and the fake by its own.
    let fx = Fx::new();
    let v1 = fx.milestone("v1");
    fx.call(
        "PUT",
        &format!("milestones/{v1}"),
        &json!({"due_date": "2026-10-31"}),
    );
    for n in 1..=12 {
        fx.open_issue(&format!("Issue {n}"), &json!({"assignee_ids": [1]}));
    }
    let gaps = recorded_shape_gaps(&fx, "update", &|sent| {
        if sent.contains_key("milestone_id") {
            sent.insert("milestone_id".to_owned(), json!(v1));
        }
    });
    assert!(gaps.is_empty(), "{gaps:#?}");
    let changed = fx.call("GET", "issues/12", &Value::Null).body;
    assert_eq!(
        (&changed["title"], &changed["state"], &changed["labels"]),
        (
            &json!("Port the picker to React"),
            &json!("closed"),
            &json!(["bug"])
        ),
        "{changed}"
    );
    assert_eq!(changed["milestone"]["title"], "v1", "{changed}");
    fx.no_unknown();
}

#[test]
fn the_project_and_the_instance_say_of_merge_trains_what_the_test_set() {
    let fx = Fx::new();
    let said = || fx.get("").body.get("merge_trains_enabled").cloned();
    assert_eq!(said(), None, "left out until a test says");
    for enabled in [true, false] {
        fx.forge.gitlab_merge_trains(Some(enabled));
        assert_eq!(said(), Some(json!(enabled)));
    }
    fx.forge.gitlab_merge_trains(None);
    assert_eq!(said(), None);

    let metadata = || {
        fx.send("GET", "https://gitlab.com/api/v4/metadata", &Value::Null)
            .body
    };
    assert_eq!(metadata()["enterprise"], true);
    assert_eq!(metadata()["version"], "19.4.0-ee");
    fx.forge.gitlab_enterprise(false);
    assert_eq!(metadata()["enterprise"], false);
    assert_eq!(metadata()["version"], "19.4.0");
    fx.no_unknown();
}
