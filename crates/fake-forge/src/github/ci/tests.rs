// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The scripted CI, one test per path and per state, each driven through [`Upstream::send`] as
//! the listener drives the fake, and each push a real `git-receive-pack`. Time is the fake's own
//! clock: no test reads or waits on the wall.

use std::io::Read as _;
use std::time::Duration;

use purlis_core::forge::proxy::listener::Upstream as _;
use serde_json::{Value, json};

use super::super::tests::Fx;
use crate::model_tests::{ZERO, post, push_body};
use crate::{Conclusion, Job, LOG_HOST, Plan};

const API: &str = "https://api.github.com/repos/acme/app/";
const GRAPHQL: &str = "https://api.github.com/graphql";

fn secs(n: u64) -> Duration {
    Duration::from_secs(n)
}

impl Fx {
    /// A push of a commit changing `file` onto `branch` (made from `main` where it has none),
    /// through receive-pack: its new tip.
    fn push(&self, branch: &str, file: &str, content: &str) -> String {
        let old = self.forge.tip(branch);
        let parent = old.clone().or_else(|| self.forge.tip("main")).unwrap();
        let new = self.commit(&parent, file, content);
        let old = old.unwrap_or_else(|| ZERO.to_owned());
        let (status, said) = post(
            &self.forge,
            push_body(
                &self.forge,
                &[(&old, &new, &format!("refs/heads/{branch}"))],
                "report-status",
            ),
        );
        assert_eq!(status, 200, "{said}");
        assert_eq!(self.forge.tip(branch).as_deref(), Some(new.as_str()));
        new
    }

    fn advance(&self, by: u64) {
        self.forge.clock().advance(secs(by));
    }

    /// The one run on `sha`.
    fn run_on(&self, sha: &str) -> Value {
        let runs = self.get(&format!("actions/runs?head_sha={sha}"));
        assert_eq!(runs.status, 200, "{}", runs.body);
        assert_eq!(runs.body["total_count"], 1, "{}", runs.body);
        runs.body["workflow_runs"][0].clone()
    }

    /// The bytes at `url`, which must be a `302` to the blob host, and that host's answer.
    fn follow(&self, url: &str) -> (String, Vec<u8>) {
        let found = self.send("GET", url, vec![], b"");
        assert_eq!(found.status, 302, "{}", found.body);
        let location = found.header("Location").unwrap().to_owned();
        assert!(
            location.starts_with(&format!("https://{LOG_HOST}/")),
            "{location}"
        );
        let mut response = self
            .forge
            .send(purlis_core::forge::proxy::listener::UpstreamRequest {
                method: "GET".into(),
                url: location.clone(),
                headers: vec![],
                body: vec![],
            })
            .unwrap();
        assert_eq!(response.status, 200, "{location}");
        let mut bytes = Vec::new();
        response.body.read_to_end(&mut bytes).unwrap();
        (location, bytes)
    }

    fn graphql_data(&self, query: &str, variables: &Value) -> Value {
        let body = json!({"query": query, "variables": variables});
        let answer = self.send("POST", GRAPHQL, vec![], body.to_string().as_bytes());
        assert_eq!(answer.status, 200, "{}", answer.body);
        assert!(answer.body.get("errors").is_none(), "{:#}", answer.body);
        answer.body["data"].clone()
    }
}

/// A plan of one workflow `CI`: `build` passes, `test` fails then passes on its rerun, with a
/// log, an annotation, a status `ci/legacy` and an artifact `report`.
fn plan() -> Plan {
    Plan::new("CI")
        .job(Job::new("build", Conclusion::Success).step("cargo build"))
        .job(
            Job::new("test", Conclusion::Failure)
                .then(Conclusion::Success)
                .step("cargo build")
                .step("cargo test")
                .takes(secs(120))
                .log("running 3 tests\nTESTFAILED: one_thing\n")
                .annotation("src/lib.rs", 7, "failure", "assertion failed"),
        )
        .status("ci/legacy")
        .artifact("report", &[("report/summary.txt", b"3 tests, 1 failed\n")])
}

/// The names in a zip, and each file's bytes.
fn unzip(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    (0..archive.len())
        .map(|i| {
            let mut file = archive.by_index(i).unwrap();
            assert_eq!(file.compression(), zip::CompressionMethod::Stored);
            let mut out = Vec::new();
            file.read_to_end(&mut out).unwrap();
            (file.name().unwrap().into_owned(), out)
        })
        .collect()
}

// ---- the async states ----

#[test]
fn a_push_git_makes_into_the_bare_repo_by_path_runs_its_plans_as_one_over_http_does() {
    let fx = Fx::new();
    fx.forge.ci().on_push("task/*", plan());
    let sha = fx.commit(&fx.forge.tip("main").unwrap(), "a.txt", "a");
    let moved = fx.forge.pushed_by_path(|| {
        crate::git_in(
            fx.forge.bare(),
            &["update-ref", "refs/heads/task/x", &sha],
            b"",
        )
    });
    assert_eq!(moved, "", "update-ref says nothing");
    assert_eq!(fx.forge.tip("task/x").as_deref(), Some(sha.as_str()));
    fx.advance(1);
    let run = fx.run_on(&sha);
    assert_eq!(run["head_branch"], "task/x", "{run}");
    assert_eq!(run["status"], "queued", "{run}");
}

#[test]
fn a_pushed_head_has_no_check_run_until_the_first_tick_then_queued_then_running_then_its_outcome() {
    let fx = Fx::new();
    fx.forge.ci().on_push("task/*", plan());
    let sha = fx.push("task/x", "a.txt", "a");
    let check_runs = format!("commits/{sha}/check-runs");

    // Read at the push's own time: nothing at all.
    let none = fx.get(&check_runs);
    assert_eq!(none.status, 200, "{}", none.body);
    assert_eq!(none.body, json!({"total_count": 0, "check_runs": []}));
    assert_eq!(
        fx.get(&format!("actions/runs?head_sha={sha}")).body["total_count"],
        0
    );
    assert_eq!(
        fx.get(&format!("commits/{sha}/status")).body["total_count"],
        0
    );
    assert_eq!(
        fx.get(&format!("commits/{sha}/check-suites")).body["total_count"],
        0
    );

    // The first tick: queued, its status pending.
    fx.advance(1);
    let queued = fx.get(&check_runs).body;
    assert_eq!(queued["total_count"], 2, "{queued}");
    for c in queued["check_runs"].as_array().unwrap() {
        assert_eq!(c["status"], "queued", "{c}");
        assert_eq!(c["conclusion"], Value::Null, "{c}");
    }
    assert_eq!(fx.run_on(&sha)["status"], "queued");
    let status = fx.get(&format!("commits/{sha}/status")).body;
    assert_eq!(status["state"], "pending", "{status}");
    assert_eq!(status["statuses"][0]["context"], "ci/legacy");

    // Out of the queue: both jobs run.
    fx.advance(10);
    let run = fx.run_on(&sha);
    assert_eq!(
        (run["status"].as_str(), run["conclusion"].as_str()),
        (Some("in_progress"), None)
    );
    for c in fx.get(&check_runs).body["check_runs"].as_array().unwrap() {
        assert_eq!(c["status"], "in_progress", "{c}");
    }

    // `build` (60 s) has finished, `test` (120 s) has not: the run is still going.
    fx.advance(60);
    let by_name = |name: &str| {
        fx.get(&format!("{check_runs}?check_name={name}")).body["check_runs"][0].clone()
    };
    assert_eq!(by_name("build")["conclusion"], "success");
    assert_eq!(by_name("test")["status"], "in_progress");
    assert_eq!(fx.run_on(&sha)["status"], "in_progress");
    assert_eq!(
        fx.get(&format!("commits/{sha}/status")).body["state"],
        "pending"
    );

    // Every job has finished: the run fails as `test` did, and so does its status.
    fx.advance(60);
    let run = fx.run_on(&sha);
    assert_eq!(
        (run["status"].as_str(), run["conclusion"].as_str()),
        (Some("completed"), Some("failure"))
    );
    assert_eq!(by_name("test")["conclusion"], "failure");
    assert_eq!(
        fx.get(&format!("commits/{sha}/status")).body["state"],
        "failure"
    );
    fx.no_unknown();
}

#[test]
fn a_push_to_a_branch_no_plan_names_and_a_deleted_branch_schedule_nothing() {
    let fx = Fx::new();
    fx.forge.ci().on_push("main", plan());
    let sha = fx.push("task/x", "a.txt", "a");
    fx.advance(1000);

    assert_eq!(
        fx.get(&format!("commits/{sha}/check-runs")).body["total_count"],
        0
    );
    let (status, said) = post(
        &fx.forge,
        push_body(
            &fx.forge,
            &[(&sha, ZERO, "refs/heads/task/x")],
            "report-status delete-refs",
        ),
    );
    assert_eq!(status, 200, "{said}");
    fx.advance(1);
    assert_eq!(fx.get("actions/runs").body["total_count"], 0);
    // A plan for `main` runs on a push to `main`, one run per push.
    fx.push("main", "b.txt", "b");
    fx.push("main", "c.txt", "c");
    fx.advance(1);
    let runs = fx.get("actions/runs").body;
    assert_eq!(runs["total_count"], 2, "{runs}");
    assert_eq!(runs["workflow_runs"][0]["run_number"], 2, "newest first");
    assert_eq!(runs["workflow_runs"][1]["run_number"], 1);
    assert_eq!(runs["workflow_runs"][0]["event"], "push");
    fx.no_unknown();
}

// ---- runs, jobs and steps ----

#[test]
fn gh_run_view_json_jobs_follows_the_runs_absolute_jobs_url_on_the_fakes_host() {
    let fx = Fx::new();
    fx.forge.ci().on_push("task/*", plan());
    let sha = fx.push("task/x", "a.txt", "a");
    fx.advance(1);
    let id = fx.run_on(&sha)["id"].as_u64().unwrap();
    let before = fx.forge.seen().len();

    // What `gh run view <id> --json jobs` sends (#7679): the run, its workflow by the run's
    // `workflow_id`, and the jobs at the run's `jobs_url` as it stands, with `per_page=100`.
    let run = fx.get(&format!("actions/runs/{id}"));
    assert_eq!(run.status, 200, "{}", run.body);
    let jobs_url = run.body["jobs_url"].as_str().unwrap().to_owned();
    assert_eq!(
        jobs_url,
        format!("https://api.github.com/repos/acme/app/actions/runs/{id}/jobs")
    );
    let workflow = fx.get(&format!(
        "actions/workflows/{}",
        run.body["workflow_id"].as_u64().unwrap()
    ));
    assert_eq!(workflow.body["name"], "CI", "{}", workflow.body);
    let jobs = fx.send("GET", &format!("{jobs_url}?per_page=100"), vec![], b"");

    assert_eq!(jobs.status, 200, "{}", jobs.body);
    assert_eq!(jobs.body["total_count"], 2);
    let names: Vec<&str> = jobs.body["jobs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|j| j["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["build", "test"]);
    let urls: Vec<String> = fx.forge.seen()[before..]
        .iter()
        .map(|r| r.url.clone())
        .collect();
    assert_eq!(
        urls,
        [
            format!("https://api.github.com/repos/acme/app/actions/runs/{id}"),
            format!(
                "https://api.github.com/repos/acme/app/actions/workflows/{}",
                run.body["workflow_id"]
            ),
            format!("https://api.github.com/repos/acme/app/actions/runs/{id}/jobs?per_page=100"),
        ]
    );
    fx.no_unknown();
}

#[test]
fn a_jobs_steps_are_none_while_queued_the_next_one_while_it_runs_and_where_it_failed_once_done() {
    let fx = Fx::new();
    fx.forge.ci().on_push("task/*", plan());
    let sha = fx.push("task/x", "a.txt", "a");
    fx.advance(1);
    let id = fx.run_on(&sha)["id"].as_u64().unwrap();
    let test_job = |fx: &Fx| {
        let jobs = fx.get(&format!("actions/runs/{id}/jobs")).body;
        jobs["jobs"][1].clone()
    };
    let steps = |job: &Value| -> Vec<(String, String, Value)> {
        job["steps"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| {
                (
                    s["name"].as_str().unwrap().to_owned(),
                    s["status"].as_str().unwrap().to_owned(),
                    s["conclusion"].clone(),
                )
            })
            .collect()
    };

    let queued = test_job(&fx);
    assert_eq!(queued["status"], "queued");
    assert_eq!(queued["steps"], json!([]));

    fx.advance(10);
    let running = test_job(&fx);
    assert_eq!(running["status"], "in_progress");
    assert_eq!(running["runner_name"], "GitHub Actions 1");
    assert_eq!(
        steps(&running),
        [
            ("Set up job".into(), "completed".into(), json!("success")),
            ("cargo build".into(), "in_progress".into(), Value::Null),
            ("cargo test".into(), "queued".into(), Value::Null),
            ("Complete job".into(), "queued".into(), Value::Null),
        ]
    );

    fx.advance(120);
    let done = test_job(&fx);
    assert_eq!(done["conclusion"], "failure");
    assert!(done["completed_at"].is_string(), "{done}");
    assert_eq!(
        steps(&done),
        [
            ("Set up job".into(), "completed".into(), json!("success")),
            ("cargo build".into(), "completed".into(), json!("success")),
            ("cargo test".into(), "completed".into(), json!("failure")),
            ("Complete job".into(), "completed".into(), json!("success")),
        ]
    );
    // `actions/jobs/{id}` answers the same job, and its check run has its id.
    let job_id = done["id"].as_u64().unwrap();
    assert_eq!(fx.get(&format!("actions/jobs/{job_id}")).body, done);
    assert_eq!(
        done["check_run_url"],
        format!("https://api.github.com/repos/acme/app/check-runs/{job_id}")
    );
    let check = fx.get(&format!("check-runs/{job_id}")).body;
    assert_eq!(
        (check["name"].as_str(), check["conclusion"].as_str()),
        (Some("test"), Some("failure"))
    );
    fx.no_unknown();
}

#[test]
fn a_missing_run_job_check_run_suite_workflow_or_artifact_is_githubs_not_found() {
    let fx = Fx::new();
    fx.forge.ci().on_push("task/*", plan());
    let sha = fx.push("task/x", "a.txt", "a");
    // A run not seen yet is not found either.
    let id = {
        let model = fx.forge.model();
        model.ci.runs[0].id
    };
    for path in [
        format!("actions/runs/{id}"),
        format!("actions/runs/{id}/jobs"),
        "actions/runs/1".to_owned(),
        "actions/jobs/1".to_owned(),
        "actions/jobs/1/logs".to_owned(),
        "actions/artifacts/1".to_owned(),
        "actions/artifacts/1/zip".to_owned(),
        "actions/workflows/9".to_owned(),
        "check-runs/1".to_owned(),
        "check-runs/1/annotations".to_owned(),
        "check-suites/1".to_owned(),
    ] {
        let answer = fx.get(&path);
        assert_eq!(answer.status, 404, "{path}: {}", answer.body);
        assert_eq!(answer.body["message"], "Not Found", "{path}");
    }
    // A ref that names no commit. Unverified: GitHub's words wait for a capture (A7c).
    let answer = fx.get("commits/no-such-branch/check-runs");
    assert_eq!(answer.status, 422, "{}", answer.body);
    assert_eq!(
        answer.body["message"],
        "No commit found for SHA: no-such-branch"
    );
    let _ = sha;
    fx.no_unknown();
}

#[test]
fn the_runs_list_filters_by_branch_sha_event_and_status_and_pages_with_link() {
    let fx = Fx::new();
    fx.forge.ci().on_push(
        "*",
        Plan::new("CI").job(Job::new("build", Conclusion::Success)),
    );
    let a = fx.push("a", "a.txt", "a");
    fx.push("b", "b.txt", "b");
    fx.advance(1);
    fx.push("b", "c.txt", "c");
    fx.advance(1);
    let ids = |query: &str| -> Vec<String> {
        let body = fx.get(&format!("actions/runs{query}")).body;
        body["workflow_runs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["head_branch"].as_str().unwrap().to_owned())
            .collect()
    };

    assert_eq!(ids(""), ["b", "b", "a"]);
    assert_eq!(ids("?branch=a"), ["a"]);
    assert_eq!(ids(&format!("?head_sha={a}")), ["a"]);
    assert_eq!(ids("?event=push"), ["b", "b", "a"]);
    assert_eq!(ids("?event=pull_request"), Vec::<String>::new());
    assert_eq!(ids("?status=queued"), ["b", "b", "a"]);
    assert_eq!(ids("?status=completed"), Vec::<String>::new());
    fx.advance(100);
    assert_eq!(ids("?status=success"), ["b", "b", "a"]);

    let page = fx.get("actions/runs?per_page=2");
    assert_eq!(page.body["total_count"], 3);
    assert_eq!(page.body["workflow_runs"].as_array().unwrap().len(), 2);
    let link = page.header("Link").unwrap();
    assert!(
        link.contains(
            "<https://api.github.com/repositories/41/actions/runs?per_page=2&page=2>; rel=\"next\""
        ),
        "{link}"
    );
    fx.no_unknown();
}

#[test]
fn a_query_key_or_value_the_ci_does_not_model_is_a_404_naming_it_and_an_unknown_row() {
    let fx = Fx::new();

    let answer = fx.get("actions/runs?actor=octocat");
    assert_eq!(answer.status, 404, "{}", answer.body);
    let answer = fx.get("actions/runs?status=waiting");
    assert_eq!(answer.status, 404, "{}", answer.body);

    assert_eq!(
        fx.forge.unknown(),
        [
            "GET api.github.com/repos/acme/app/actions/runs?actor",
            "GET api.github.com/repos/acme/app/actions/runs?status=waiting",
        ]
    );
}

#[test]
fn a_ci_read_carries_an_etag_and_a_matching_if_none_match_is_a_304_until_the_clock_moves_it() {
    let fx = Fx::new();
    fx.forge.ci().on_push("task/*", plan());
    let sha = fx.push("task/x", "a.txt", "a");
    fx.advance(1);
    let url = format!("{API}commits/{sha}/check-runs");
    let first = fx.send("GET", &url, vec![], b"");
    let etag = first.header("ETag").unwrap().to_owned();

    let again = fx.send(
        "GET",
        &url,
        vec![("If-None-Match".into(), etag.clone())],
        b"",
    );
    assert_eq!(again.status, 304);
    // The jobs leave the queue: the same read is another answer.
    fx.advance(10);
    let moved = fx.send("GET", &url, vec![("If-None-Match".into(), etag)], b"");
    assert_eq!(moved.status, 200, "{}", moved.body);
}

#[test]
fn a_workflow_is_read_by_its_id_or_its_files_name_and_listed() {
    let fx = Fx::new();
    fx.forge.ci().on_push("task/*", plan());
    fx.forge.ci().on_push(
        "main",
        Plan::new("Release notes").job(Job::new("notes", Conclusion::Success)),
    );

    let list = fx.get("actions/workflows").body;
    assert_eq!(list["total_count"], 2, "{list}");
    let release = &list["workflows"][1];
    assert_eq!(release["path"], ".github/workflows/release-notes.yml");
    let by_file = fx.get("actions/workflows/release-notes.yml").body;
    assert_eq!(by_file, *release);
    let by_id = fx.get(&format!("actions/workflows/{}", release["id"])).body;
    assert_eq!(by_id, *release);
    fx.no_unknown();
}

// ---- logs and artifacts ----

#[test]
fn a_finished_jobs_log_is_a_302_to_the_blob_host_which_serves_its_bytes_without_a_credential() {
    let fx = Fx::new();
    fx.forge.ci().on_push("task/*", plan());
    let sha = fx.push("task/x", "a.txt", "a");
    fx.advance(1);
    let id = fx.run_on(&sha)["id"].as_u64().unwrap();
    let job = fx.get(&format!("actions/runs/{id}/jobs")).body["jobs"][1]["id"]
        .as_u64()
        .unwrap();
    let logs = format!("{API}actions/jobs/{job}/logs");

    // A job still going has no log yet. Unverified (A7c).
    assert_eq!(fx.send("GET", &logs, vec![], b"").status, 404);
    fx.advance(200);
    let (location, bytes) = fx.follow(&logs);

    assert_eq!(
        location,
        format!("https://{LOG_HOST}/actions-results/job-logs/{job}.txt")
    );
    assert_eq!(bytes, b"running 3 tests\nTESTFAILED: one_thing\n");
    // The blob was fetched with no `Authorization`, and is no unknown row.
    fx.no_unknown();
}

#[test]
fn a_runs_logs_are_a_zip_of_each_job_and_each_step_with_the_log_under_the_step_that_failed() {
    let fx = Fx::new();
    fx.forge.ci().on_push("task/*", plan());
    let sha = fx.push("task/x", "a.txt", "a");
    fx.advance(1);
    let id = fx.run_on(&sha)["id"].as_u64().unwrap();
    let logs = format!("{API}actions/runs/{id}/logs");
    assert_eq!(fx.send("GET", &logs, vec![], b"").status, 404);

    fx.advance(200);
    let (_, bytes) = fx.follow(&logs);

    let files = unzip(&bytes);
    let names: Vec<&str> = files.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(
        names,
        [
            "0_build.txt",
            "build/1_Set up job.txt",
            "build/2_cargo build.txt",
            "build/3_Complete job.txt",
            "1_test.txt",
            "test/1_Set up job.txt",
            "test/2_cargo build.txt",
            "test/3_cargo test.txt",
            "test/4_Complete job.txt",
        ]
    );
    let failed = files
        .iter()
        .find(|(n, _)| n == "test/3_cargo test.txt")
        .unwrap();
    assert_eq!(failed.1, b"running 3 tests\nTESTFAILED: one_thing\n");
    fx.no_unknown();
}

#[test]
fn an_artifact_is_listed_once_its_run_has_finished_and_is_a_stored_zip_behind_a_302() {
    let fx = Fx::new();
    fx.forge.ci().on_push("task/*", plan());
    let sha = fx.push("task/x", "a.txt", "a");
    fx.advance(1);
    let id = fx.run_on(&sha)["id"].as_u64().unwrap();
    let list = format!("actions/runs/{id}/artifacts");
    assert_eq!(
        fx.get(&list).body,
        json!({"total_count": 0, "artifacts": []})
    );

    fx.advance(200);
    let listed = fx.get(&list).body;
    assert_eq!(listed["total_count"], 1, "{listed}");
    let artifact = &listed["artifacts"][0];
    assert_eq!(artifact["name"], "report");
    assert_eq!(
        fx.get(&format!("actions/artifacts/{}", artifact["id"]))
            .body,
        *artifact
    );
    assert_eq!(fx.get(&format!("{list}?name=other")).body["total_count"], 0);
    let (_, bytes) = fx.follow(artifact["archive_download_url"].as_str().unwrap());

    assert_eq!(artifact["size_in_bytes"], bytes.len());
    assert_eq!(
        unzip(&bytes),
        [(
            "report/summary.txt".to_owned(),
            b"3 tests, 1 failed\n".to_vec()
        )]
    );
    fx.no_unknown();
}

// ---- check runs, annotations, suites and statuses ----

#[test]
fn a_check_runs_annotations_come_once_it_has_finished() {
    let fx = Fx::new();
    fx.forge.ci().on_push("task/*", plan());
    let sha = fx.push("task/x", "a.txt", "a");
    fx.advance(11);
    let check = fx
        .get(&format!("commits/{sha}/check-runs?check_name=test"))
        .body["check_runs"][0]
        .clone();
    let annotations = format!("check-runs/{}/annotations", check["id"]);
    assert_eq!(check["output"]["annotations_count"], 0);
    assert_eq!(fx.get(&annotations).body, json!([]));

    fx.advance(200);
    let check = fx.get(&format!("check-runs/{}", check["id"])).body;
    assert_eq!(check["output"]["annotations_count"], 1);
    let listed = fx.get(&annotations).body;
    assert_eq!(listed[0]["path"], "src/lib.rs");
    assert_eq!(listed[0]["start_line"], 7);
    assert_eq!(listed[0]["annotation_level"], "failure");
    assert_eq!(listed[0]["message"], "assertion failed");
    fx.no_unknown();
}

#[test]
fn a_refs_check_suites_and_statuses_are_its_runs_and_a_branch_names_its_tip() {
    let fx = Fx::new();
    fx.forge.ci().on_push("task/*", plan());
    let sha = fx.push("task/x", "a.txt", "a");
    fx.advance(1);

    // A branch's name reads its tip's, slashes and all.
    let suites = fx.get("commits/task/x/check-suites").body;
    assert_eq!(suites["total_count"], 1, "{suites}");
    let suite = &suites["check_suites"][0];
    assert_eq!(suite["head_sha"], sha);
    assert_eq!(suite["status"], "queued");
    assert_eq!(suite["app"]["slug"], "github-actions");
    assert_eq!(suite["latest_check_runs_count"], 2);
    assert_eq!(
        fx.get(&format!("check-suites/{}", suite["id"])).body,
        *suite
    );
    assert_eq!(
        fx.run_on(&sha)["check_suite_id"],
        suite["id"],
        "a run's suite"
    );

    let statuses = fx.get("commits/task/x/statuses").body;
    assert_eq!(statuses[0]["state"], "pending", "{statuses}");
    fx.advance(10 + 120);
    let status = fx.get(&format!("commits/{sha}/status")).body;
    assert_eq!(status["state"], "failure");
    assert_eq!(status["total_count"], 1);
    assert_eq!(status["statuses"][0]["state"], "failure");
    assert_eq!(
        fx.get(&format!("commits/{sha}/check-suites")).body["check_suites"][0]["conclusion"],
        "failure"
    );
    fx.no_unknown();
}

// ---- reruns ----

#[test]
fn a_rerun_is_refused_while_the_run_is_going_then_starts_a_new_attempt_of_every_job() {
    let fx = Fx::new();
    fx.forge.ci().on_push("task/*", plan());
    let sha = fx.push("task/x", "a.txt", "a");
    fx.advance(1);
    let id = fx.run_on(&sha)["id"].as_u64().unwrap();
    let first: Vec<Value> = fx.get(&format!("actions/runs/{id}/jobs")).body["jobs"]
        .as_array()
        .unwrap()
        .clone();

    // Unverified: GitHub's words for a rerun of a run still going wait for a capture (A7c).
    let early = fx.call("POST", &format!("actions/runs/{id}/rerun"), &Value::Null);
    assert_eq!(early.status, 403, "{}", early.body);
    fx.advance(200);
    let rerun = fx.call("POST", &format!("actions/runs/{id}/rerun"), &json!({}));
    assert_eq!(rerun.status, 201, "{}", rerun.body);

    let run = fx.get(&format!("actions/runs/{id}")).body;
    assert_eq!(run["run_attempt"], 2);
    assert_eq!(run["status"], "queued");
    assert!(run["previous_attempt_url"].is_string(), "{run}");
    let jobs = fx.get(&format!("actions/runs/{id}/jobs")).body;
    let new_ids: Vec<&Value> = jobs["jobs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|j| &j["id"])
        .collect();
    assert!(new_ids.iter().all(|i| first.iter().all(|f| f["id"] != **i)));
    assert_eq!(
        fx.get(&format!("actions/runs/{id}/jobs?filter=all")).body["total_count"],
        4
    );
    // `test` passes on its second attempt.
    fx.advance(200);
    let run = fx.get(&format!("actions/runs/{id}")).body;
    assert_eq!(run["conclusion"], "success", "{run}");
    let checks = fx.get(&format!("commits/{sha}/check-runs")).body;
    assert_eq!(checks["total_count"], 2, "the latest of each");
    assert_eq!(
        fx.get(&format!("commits/{sha}/check-runs?filter=all")).body["total_count"],
        4
    );
    fx.no_unknown();
}

#[test]
fn a_rerun_body_key_the_ci_does_not_model_is_an_unknown_row_and_reruns_nothing() {
    let fx = Fx::new();
    fx.forge.ci().on_push("task/*", plan());
    let sha = fx.push("task/x", "a.txt", "a");
    fx.advance(200);
    let id = fx.run_on(&sha)["id"].as_u64().unwrap();

    let answer = fx.call(
        "POST",
        &format!("actions/runs/{id}/rerun"),
        &json!({"enable_debug_logging": true}),
    );

    assert_eq!(answer.status, 404, "{}", answer.body);
    assert_eq!(
        fx.forge.unknown(),
        [format!(
            "POST api.github.com/repos/acme/app/actions/runs/{id}/rerun?enable_debug_logging"
        )]
    );
    assert_eq!(fx.run_on(&sha)["run_attempt"], 1);
}

#[test]
fn rerun_failed_jobs_runs_only_the_failed_with_their_next_outcome_and_carries_the_rest() {
    let fx = Fx::new();
    fx.forge.ci().on_push("task/*", plan());
    let sha = fx.push("task/x", "a.txt", "a");
    fx.advance(200);
    let id = fx.run_on(&sha)["id"].as_u64().unwrap();
    let before = fx.get(&format!("actions/runs/{id}/jobs")).body["jobs"].clone();

    let rerun = fx.call(
        "POST",
        &format!("actions/runs/{id}/rerun-failed-jobs"),
        &Value::Null,
    );
    assert_eq!(rerun.status, 201, "{}", rerun.body);

    let jobs = fx.get(&format!("actions/runs/{id}/jobs")).body["jobs"].clone();
    assert_eq!(jobs[0]["id"], before[0]["id"], "build is carried");
    assert_eq!(jobs[0]["conclusion"], "success");
    assert_eq!(jobs[0]["run_attempt"], 1);
    assert_ne!(jobs[1]["id"], before[1]["id"], "test runs again");
    assert_eq!(jobs[1]["status"], "queued");
    assert_eq!(jobs[1]["run_attempt"], 2);
    assert_eq!(fx.run_on(&sha)["status"], "in_progress");
    fx.advance(200);
    assert_eq!(fx.run_on(&sha)["conclusion"], "success");
    // Nothing failed now: there is nothing to rerun. Unverified (A7c).
    let again = fx.call(
        "POST",
        &format!("actions/runs/{id}/rerun-failed-jobs"),
        &Value::Null,
    );
    assert_eq!(again.status, 403, "{}", again.body);
    fx.no_unknown();
}

// ---- a bot's commit ----

#[test]
fn a_bot_commit_moves_the_pull_requests_head_and_its_runs_are_action_required() {
    let fx = Fx::new();
    fx.forge.ci().on_push("fix", plan());
    let pushed = fx.push("fix", "fix.txt", "fixed\n");
    let pr = fx.open_pull("fix");
    fx.advance(1);

    let sha = fx
        .forge
        .bot_commit(pr, &[("app/__screenshots__/a.png", b"PNG")]);

    assert_eq!(fx.forge.tip("fix").as_deref(), Some(sha.as_str()));
    let commit = fx.get(&format!("commits/{sha}")).body;
    assert_eq!(commit["commit"]["author"]["name"], "github-actions[bot]");
    assert_eq!(commit["parents"][0]["sha"], pushed);
    let tree = fx
        .get(&format!("contents/app/__screenshots__/a.png?ref={sha}"))
        .body;
    assert_eq!(tree["size"], 3, "{tree}");
    let readme = fx.get(&format!("contents/README.md?ref={sha}")).body;
    assert_eq!(readme["size"], 6, "the rest of the tree is kept");
    assert_eq!(fx.get(&format!("pulls/{pr}")).body["head"]["sha"], sha);
    assert_eq!(fx.forge.events().last().unwrap().branch, "fix");

    // Not even a held run before the clock moves.
    assert_eq!(
        fx.get(&format!("actions/runs?head_sha={sha}")).body["total_count"],
        0
    );
    fx.advance(1);
    let run = fx.run_on(&sha);
    assert_eq!(
        (run["status"].as_str(), run["conclusion"].as_str()),
        (Some("completed"), Some("action_required"))
    );
    assert_eq!(run["event"], "pull_request");
    let id = run["id"].as_u64().unwrap();
    assert_eq!(
        fx.get(&format!("actions/runs/{id}/jobs")).body["total_count"],
        0
    );
    assert_eq!(
        fx.get(&format!("commits/{sha}/check-runs")).body["total_count"],
        0
    );
    let suite = &fx.get(&format!("commits/{sha}/check-suites")).body["check_suites"][0];
    assert_eq!(suite["conclusion"], "action_required");
    assert_eq!(
        fx.get("actions/runs?status=action_required").body["total_count"],
        1
    );
    // Neither a rerun nor a log moves a held run. Unverified (A7c).
    let rerun = fx.call("POST", &format!("actions/runs/{id}/rerun"), &Value::Null);
    assert_eq!(rerun.status, 403, "{}", rerun.body);
    assert_eq!(fx.get(&format!("actions/runs/{id}/logs")).status, 404);
    // The human's push before it ran as ever.
    assert_eq!(fx.run_on(&pushed)["conclusion"], Value::Null);
    fx.no_unknown();
}

// ---- GraphQL ----

/// What gh 2.69's `pr view --json statusCheckRollup` asks (`tests/fixtures/one-login-graphql`).
const PR_VIEW_ROLLUP: &str = "query PullRequestByNumber($owner: String!, $repo: String!, $pr_number: Int!) { repository(owner: $owner, name: $repo) { pullRequest(number: $pr_number) { statusCheckRollup: commits(last: 1) {nodes {commit {statusCheckRollup {contexts(first:100) {nodes {__typename...on StatusContext {context,state,targetUrl,createdAt,description},...on CheckRun {name,checkSuite{workflowRun{workflow{name}}},status,conclusion,startedAt,completedAt,detailsUrl}},pageInfo{hasNextPage,endCursor}}}}}} } } }";

/// What `gh pr checks` asks: the same, with `event` and `isRequired`.
const PR_CHECKS: &str = "query PullRequestStatusChecks($owner: String!, $repo: String!, $number: Int!, $endCursor: String) { repository(owner: $owner, name: $repo) { pullRequest(number: $number) { statusCheckRollup: commits(last: 1) { nodes { commit { oid statusCheckRollup { state contexts(first: 100, after: $endCursor) { checkRunCount checkRunCountsByState { state count } statusContextCount statusContextCountsByState { state count } nodes { __typename ...on StatusContext { context state targetUrl createdAt description isRequired(pullRequestNumber: $number) } ...on CheckRun { name checkSuite { workflowRun { event workflow { name } } } status conclusion startedAt completedAt detailsUrl isRequired(pullRequestNumber: $number) } } pageInfo { hasNextPage endCursor } } } } } } } } }";

#[test]
fn gh_pr_views_status_check_rollup_is_null_before_the_first_tick_then_pending_then_the_outcome() {
    let fx = Fx::new();
    fx.forge.ci().on_push("fix", plan());
    fx.push("fix", "fix.txt", "fixed\n");
    let pr = fx.open_pull("fix");
    let vars = json!({"owner": "acme", "repo": "app", "pr_number": pr});
    let rollup = |fx: &Fx| {
        fx.graphql_data(PR_VIEW_ROLLUP, &vars)["repository"]["pullRequest"]["statusCheckRollup"]
            ["nodes"][0]["commit"]["statusCheckRollup"]
            .clone()
    };

    assert_eq!(rollup(&fx), Value::Null);
    fx.advance(1);
    let queued = rollup(&fx);
    let nodes = queued["contexts"]["nodes"].as_array().unwrap();
    assert_eq!(nodes.len(), 3, "{queued:#}");
    assert_eq!(
        nodes[0],
        json!({
            "__typename": "CheckRun",
            "name": "build",
            "checkSuite": {"workflowRun": {"workflow": {"name": "CI"}}},
            "status": "QUEUED",
            "conclusion": null,
            "startedAt": "2026-01-01T00:00:00Z",
            "completedAt": null,
            "detailsUrl": nodes[0]["detailsUrl"],
        })
    );
    assert_eq!(nodes[2]["__typename"], "StatusContext");
    assert_eq!(nodes[2]["context"], "ci/legacy");
    assert_eq!(nodes[2]["state"], "PENDING");

    fx.advance(200);
    let done = rollup(&fx);
    let nodes = done["contexts"]["nodes"].as_array().unwrap();
    assert_eq!(
        (nodes[1]["status"].as_str(), nodes[1]["conclusion"].as_str()),
        (Some("COMPLETED"), Some("FAILURE"))
    );
    assert_eq!(nodes[2]["state"], "FAILURE");
    fx.no_unknown();
}

#[test]
fn gh_pr_checks_reads_the_rollups_state_counts_event_and_is_required() {
    let fx = Fx::new();
    fx.forge.ci().on_push("fix", plan());
    let head = fx.push("fix", "fix.txt", "fixed\n");
    let pr = fx.open_pull("fix");
    fx.advance(11 + 60);
    let vars = json!({"owner": "acme", "repo": "app", "number": pr});

    let data = fx.graphql_data(PR_CHECKS, &vars);

    let commit = &data["repository"]["pullRequest"]["statusCheckRollup"]["nodes"][0]["commit"];
    assert_eq!(commit["oid"], head);
    let rollup = &commit["statusCheckRollup"];
    assert_eq!(rollup["state"], "PENDING");
    let contexts = &rollup["contexts"];
    assert_eq!(contexts["checkRunCount"], 2);
    assert_eq!(contexts["statusContextCount"], 1);
    assert_eq!(
        contexts["checkRunCountsByState"],
        json!([{"state": "SUCCESS", "count": 1}, {"state": "IN_PROGRESS", "count": 1}])
    );
    assert_eq!(
        contexts["statusContextCountsByState"],
        json!([{"state": "PENDING", "count": 1}])
    );
    let build = &contexts["nodes"][0];
    assert_eq!(build["checkSuite"]["workflowRun"]["event"], "push");
    assert_eq!(build["isRequired"], false);
    assert_eq!(contexts["nodes"][2]["isRequired"], false);

    fx.advance(100);
    let data = fx.graphql_data(PR_CHECKS, &vars);
    let rollup = &data["repository"]["pullRequest"]["statusCheckRollup"]["nodes"][0]["commit"]["statusCheckRollup"];
    assert_eq!(rollup["state"], "FAILURE");
    fx.no_unknown();
}

#[test]
fn a_commits_check_suites_lead_to_their_workflow_run_and_check_runs_and_its_status() {
    let fx = Fx::new();
    fx.forge.ci().on_push("task/*", plan());
    let sha = fx.push("task/x", "a.txt", "a");
    fx.advance(200);
    let id = fx.run_on(&sha)["id"].as_u64().unwrap();
    fx.call(
        "POST",
        &format!("actions/runs/{id}/rerun-failed-jobs"),
        &Value::Null,
    );
    let query = "{ repository(owner: \"acme\", name: \"app\") { ref(qualifiedName: \"refs/heads/task/x\") { target { ... on Commit { status { state contexts { context state } context(name: \"ci/legacy\") { description } } checkSuites(first: 10, filterBy: {appId: 15368}) { totalCount nodes { status conclusion app { slug } branch { name } workflowRun { databaseId runNumber event workflow { name databaseId } } latest: checkRuns(first: 10) { nodes { name status } } all: checkRuns(first: 10, filterBy: {checkType: ALL, checkName: \"test\"}) { totalCount nodes { databaseId conclusion steps(first: 10) { nodes { name number } } annotations(first: 10) { nodes { path message annotationLevel location { start { line } } } } } } } } } } } } }";

    let data = fx.graphql_data(query, &json!({}));

    let commit = &data["repository"]["ref"]["target"];
    assert_eq!(commit["status"]["state"], "PENDING");
    assert_eq!(
        commit["status"]["contexts"],
        json!([{"context": "ci/legacy", "state": "PENDING"}])
    );
    let suite = &commit["checkSuites"]["nodes"][0];
    assert_eq!(commit["checkSuites"]["totalCount"], 1);
    assert_eq!(suite["status"], "IN_PROGRESS");
    assert_eq!(suite["app"]["slug"], "github-actions");
    assert_eq!(suite["branch"]["name"], "task/x");
    assert_eq!(suite["workflowRun"]["databaseId"], id);
    assert_eq!(suite["workflowRun"]["workflow"]["name"], "CI");
    assert_eq!(
        suite["latest"]["nodes"],
        json!([{"name": "build", "status": "COMPLETED"}, {"name": "test", "status": "QUEUED"}])
    );
    let all = &suite["all"];
    assert_eq!(all["totalCount"], 2, "both attempts of test");
    assert_eq!(all["nodes"][0]["conclusion"], "FAILURE");
    assert_eq!(all["nodes"][0]["steps"]["nodes"][2]["name"], "cargo test");
    assert_eq!(
        all["nodes"][0]["annotations"]["nodes"],
        json!([{"path": "src/lib.rs", "message": "assertion failed", "annotationLevel": "FAILURE", "location": {"start": {"line": 7}}}])
    );
    assert_eq!(all["nodes"][1]["conclusion"], Value::Null);
    fx.no_unknown();
}

#[test]
fn a_filter_by_key_the_ci_does_not_model_is_an_error_naming_it_and_an_unknown_row() {
    let fx = Fx::new();
    fx.forge.ci().on_push("task/*", plan());
    let sha = fx.push("task/x", "a.txt", "a");
    fx.advance(1);
    let query = "{ repository(owner: \"acme\", name: \"app\") { ref(qualifiedName: \"refs/heads/task/x\") { target { ... on Commit { checkSuites(first: 1) { nodes { checkRuns(first: 1, filterBy: {conclusions: [FAILURE]}) { totalCount } } } } } } } }";
    let body = json!({"query": query});
    let _ = sha;

    let answer = fx.send("POST", GRAPHQL, vec![], body.to_string().as_bytes());

    let message = answer.body["errors"][0]["message"]
        .as_str()
        .unwrap_or_default();
    assert!(message.contains("conclusions"), "{:#}", answer.body);
    assert_eq!(fx.forge.unknown().len(), 1, "{:?}", fx.forge.unknown());
}

// ---- review round 2 (#9008) ----

#[test]
fn a_runs_check_runs_and_suites_pull_requests_are_the_open_pulls_whose_head_it_ran_on() {
    let fx = Fx::new();
    fx.forge.ci().on_push("fix", plan());
    let first = fx.push("fix", "fix.txt", "fixed\n");
    let pr = fx.open_pull("fix");
    let head = fx.push("fix", "fix.txt", "fixed again\n");
    fx.advance(1);

    let run = fx.run_on(&head);

    let main = fx.forge.tip("main").unwrap();
    assert_eq!(
        run["pull_requests"],
        json!([{
            "url": format!("{API}pulls/{pr}"),
            "id": 8_000 + pr,
            "number": pr,
            "head": {"ref": "fix", "sha": head, "repo": {"id": 41, "url": "https://api.github.com/repos/acme/app", "name": "app"}},
            "base": {"ref": "main", "sha": main, "repo": {"id": 41, "url": "https://api.github.com/repos/acme/app", "name": "app"}},
        }]),
        "{run:#}"
    );
    let check_run = &fx.get(&format!("commits/{head}/check-runs")).body["check_runs"][0];
    assert_eq!(check_run["pull_requests"], run["pull_requests"]);
    let suite = &fx.get(&format!("commits/{head}/check-suites")).body["check_suites"][0];
    assert_eq!(suite["pull_requests"], run["pull_requests"]);
    // The run on the head before has no pull request: its head has moved on.
    assert_eq!(fx.run_on(&first)["pull_requests"], json!([]));
    // `exclude_pull_requests` leaves them out.
    let excluded = fx
        .get(&format!(
            "actions/runs?head_sha={head}&exclude_pull_requests=true"
        ))
        .body;
    assert_eq!(excluded["workflow_runs"][0]["pull_requests"], json!([]));
    // GraphQL's `matchingPullRequests` names the same.
    let query = "{ repository(owner: \"acme\", name: \"app\") { ref(qualifiedName: \"refs/heads/fix\") { target { ... on Commit { checkSuites(first: 10) { nodes { matchingPullRequests(first: 10) { nodes { number } } } } } } } } }";
    let data = fx.graphql_data(query, &json!({}));
    assert_eq!(
        data["repository"]["ref"]["target"]["checkSuites"]["nodes"][0]["matchingPullRequests"]["nodes"],
        json!([{"number": pr}])
    );
    // A closed pull request names no run.
    let closed = fx.call("PATCH", &format!("pulls/{pr}"), &json!({"state": "closed"}));
    assert_eq!(closed.status, 200, "{}", closed.body);
    assert_eq!(fx.run_on(&head)["pull_requests"], json!([]));
    fx.no_unknown();
}

#[test]
fn a_held_runs_actor_is_the_bot_and_its_pull_request_is_named_and_it_has_no_log_blob() {
    let fx = Fx::new();
    fx.forge.ci().on_push("fix", plan());
    fx.push("fix", "fix.txt", "fixed\n");
    let pr = fx.open_pull("fix");
    let sha = fx.forge.bot_commit(pr, &[("a.png", b"PNG")]);
    fx.advance(1);

    let run = fx.run_on(&sha);

    assert_eq!(run["actor"]["login"], "github-actions[bot]");
    assert_eq!(run["actor"]["type"], "Bot");
    assert_eq!(run["triggering_actor"]["login"], "github-actions[bot]");
    assert_eq!(run["pull_requests"][0]["number"], pr, "{run:#}");
    assert_eq!(run["pull_requests"][0]["head"]["sha"], sha);
    // The blob host holds no log zip for a held run, as `logs` gives no `302` to one.
    let id = run["id"].as_u64().unwrap();
    let blob = format!("https://{LOG_HOST}/actions-results/run-logs/{id}.zip");
    assert_eq!(fx.send("GET", &blob, vec![], b"").status, 404);
    assert_eq!(
        fx.forge.unknown(),
        [format!("GET {LOG_HOST}/actions-results/run-logs/{id}.zip")]
    );
}

#[test]
fn the_blob_host_refuses_a_request_that_carries_authorization_with_an_xml_error() {
    let fx = Fx::new();
    fx.forge.ci().on_push("task/*", plan());
    let sha = fx.push("task/x", "a.txt", "a");
    fx.advance(200);
    let id = fx.run_on(&sha)["id"].as_u64().unwrap();
    let found = fx.send("GET", &format!("{API}actions/runs/{id}/logs"), vec![], b"");
    let location = found.header("Location").unwrap().to_owned();
    assert!(!location.contains('?'), "no signature query: {location}");

    let refused = fx.send(
        "GET",
        &location,
        vec![("Authorization".into(), "token gho_x".into())],
        b"",
    );

    assert_eq!(refused.status, 400);
    assert_eq!(refused.header("Content-Type"), Some("application/xml"));
    let body = refused.body.as_str().unwrap_or_default();
    assert!(
        body.contains("<Code>InvalidAuthenticationInfo</Code>"),
        "{body}"
    );
    let path = location.trim_start_matches("https://");
    assert_eq!(
        fx.forge.unknown(),
        [format!("GET {path} with Authorization")]
    );
}

#[test]
fn the_combined_status_and_the_rollup_keep_the_latest_status_of_each_context() {
    let fx = Fx::new();
    fx.forge.ci().on_push(
        "fix",
        Plan::new("Fast")
            .job(Job::new("fast", Conclusion::Failure))
            .status("ci/x"),
    );
    fx.forge.ci().on_push(
        "fix",
        Plan::new("Slow")
            .job(Job::new("slow", Conclusion::Success).takes(secs(120)))
            .status("ci/x"),
    );
    let sha = fx.push("fix", "fix.txt", "fixed\n");
    fx.advance(200);

    let combined = fx.get(&format!("commits/{sha}/status")).body;

    assert_eq!(combined["state"], "success", "{combined:#}");
    assert_eq!(combined["total_count"], 1);
    assert_eq!(combined["statuses"][0]["state"], "success");
    let all = fx.get(&format!("commits/{sha}/statuses")).body;
    assert_eq!(all.as_array().unwrap().len(), 2, "{all:#}");
    let query = "{ repository(owner: \"acme\", name: \"app\") { ref(qualifiedName: \"refs/heads/fix\") { target { ... on Commit { status { state contexts { state } } statusCheckRollup { contexts(first: 10) { statusContextCount } } } } } } }";
    let commit = &fx.graphql_data(query, &json!({}))["repository"]["ref"]["target"];
    assert_eq!(commit["status"]["state"], "SUCCESS");
    assert_eq!(commit["status"]["contexts"], json!([{"state": "SUCCESS"}]));
    assert_eq!(
        commit["statusCheckRollup"]["contexts"]["statusContextCount"],
        1
    );
    fx.no_unknown();
}

#[test]
fn a_check_run_and_its_job_start_at_the_same_moment() {
    let fx = Fx::new();
    fx.forge.ci().on_push("task/*", plan());
    let sha = fx.push("task/x", "a.txt", "a");
    fx.advance(11);
    let id = fx.run_on(&sha)["id"].as_u64().unwrap();

    let job = &fx.get(&format!("actions/runs/{id}/jobs")).body["jobs"][0];
    let check = fx.get(&format!("check-runs/{}", job["id"])).body;

    assert_eq!(job["status"], "in_progress");
    assert_eq!(job["started_at"], "2026-01-01T00:00:10Z");
    assert_eq!(check["started_at"], job["started_at"]);
    fx.no_unknown();
}

// ---- what the real gh 2.106 sent through the listener (#9036) ----

/// `gh run view <id>` 2.106 reads the run with `exclude_pull_requests=true`: the run, with no
/// pull requests, where without it the run names the open pull request it ran on.
#[test]
fn gh_run_views_read_of_one_run_with_exclude_pull_requests_leaves_its_pull_requests_out() {
    let fx = Fx::new();
    fx.forge.ci().on_push("fix", plan());
    let head = fx.push("fix", "fix.txt", "fixed\n");
    let pr = fx.open_pull("fix");
    fx.advance(1);
    let id = fx.run_on(&head)["id"].as_u64().unwrap();

    let excluded = fx.get(&format!("actions/runs/{id}?exclude_pull_requests=true"));
    let named = fx.get(&format!("actions/runs/{id}?exclude_pull_requests=false"));

    assert_eq!(excluded.status, 200, "{}", excluded.body);
    assert_eq!(excluded.body["id"], id);
    assert_eq!(excluded.body["pull_requests"], json!([]));
    assert_eq!(named.status, 200, "{}", named.body);
    assert_eq!(named.body["pull_requests"][0]["number"], pr);
    assert_eq!(
        fx.get(&format!("actions/runs/{id}")).body["pull_requests"][0]["number"],
        pr
    );
    fx.no_unknown();
}
