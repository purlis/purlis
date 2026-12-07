// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The usage smoke** (spec-verified-forge §6.4, #8834): the pinned `gh`, through the route
//! `support::gh_route` wires (core's real `ForgeListener` and `Policy::decide`) to the fake forge,
//! runs **one representative command for each of the top 25 intents** of the usage measure of
//! 2026-12-03 (`forge-usage-2026-12-03.md`, 95% of the 33,069 forge calls chats made): the first
//! entry of each row's main-operation column.
//!
//! Each row asserts the judge's verdict, **pass** or **refused** as the policy says (no top-25
//! intent is held under `guards.merge = enforce`; the held merge is J1's step 8), and, for a
//! pass, what it read or the state it changed in the fake. A write the policy refuses is asserted
//! refused, never skipped. Rows 7, 8, 10, 11, 12, 19, 20, 21, 22 and 24 are the spec's named
//! ones; they are here with the rest.
//!
//! On CI, a pin in `tools/forge-clients.toml` with no sha256, or a `gh` on `PATH` of another
//! version, fails the test, naming the fix (`gh_route::have_pinned_gh`); off CI it says why and
//! skips. It binds a unix socket, so a sandbox
//! that allows none fails it at its setup. No row asserts on wall time; CI's clock is the fake's.

use std::time::Duration;

use fake_forge::{Conclusion, Job, Plan};
use serde_json::{Value, json};

use crate::support::gh_route::{GhRoute, REPO, Ran, have_pinned_gh};

/// The judge's verdict a row expects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Verdict {
    /// Carried to the forge.
    Pass,
    /// Refused by the proxy, nothing sent.
    Refused,
}

/// A JSON value as text.
fn text(value: &Value) -> String {
    value
        .as_str()
        .map_or_else(|| value.to_string(), str::to_owned)
}

/// Whether `list` (a JSON array) has an item whose `key` is `want`.
fn has(list: &Value, key: &str, want: &Value) -> bool {
    list.as_array()
        .is_some_and(|items| items.iter().any(|item| &item[key] == want))
}

struct Smoke {
    r: GhRoute,
    /// Each row's number, intent and what it saw, for the failure message and the job summary.
    rows: Vec<String>,
}

impl Smoke {
    /// Runs row `n` (`intent`) as `gh args`, asserts the verdict, and hands the run to `check`.
    fn row(
        &mut self,
        n: u32,
        intent: &str,
        args: &[&str],
        verdict: Verdict,
        check: impl FnOnce(&GhRoute, &Ran),
    ) {
        // DIAGNOSTIC, one round only: report every row that fails.
        let one = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let before = self.r.refusals();
            let ran = self.r.gh(args);
            let said = ran.said();
            let refused = self.r.refusals() > before;
            match verdict {
                Verdict::Pass => assert!(
                    !refused && !said.contains("purlis refused") && !said.contains("purlis holds"),
                    "row {n} ({intent}): gh {args:?} was not carried:\n{said}\n--- GraphQL sent\n{}",
                    self.r.graphql_sent()
                ),
                Verdict::Refused => assert!(
                    refused && !ran.ok && said.contains("purlis") && !said.contains("purlis holds"),
                    "row {n} ({intent}): gh {args:?} was not refused:\n{said}"
                ),
            }
            check(&self.r, &ran);
        }));
        if one.is_err() {
            let _ = std::io::Write::write_all(
                &mut std::io::stderr(),
                format!("DIAGNOSTIC row {n} failed\n").as_bytes(),
            );
            // Not counted, so the run stays red at the end.
            return;
        }
        self.rows.push(format!("| {n} | {intent} | {verdict:?} |"));
    }
}

#[test]
fn forge_smoke_the_top_25_intents_each_get_the_judges_verdict() {
    purlis_core::unsteered!();
    if !have_pinned_gh("forge_smoke") {
        return;
    }
    let r = GhRoute::new();
    // The repo as the smoke finds it: a pull request from the chat's branch, whose CI has
    // finished (one job green with a log, an annotation and an artifact, one red), an issue, a
    // label and a milestone. Set up as the person, never through the chat's route.
    r.fake.ci().on_push(
        "feature/*",
        Plan::new("ci")
            .queued_for(Duration::from_secs(5))
            .job(
                Job::new("build", Conclusion::Success)
                    .step("cargo build")
                    .takes(Duration::from_secs(30))
                    .log("compiling smoke_marker\n")
                    .annotation("src/lib.rs", 7, "warning", "smoke annotation"),
            )
            .job(Job::new("test", Conclusion::Failure).takes(Duration::from_secs(30)))
            .artifact("report", &[("report.txt", b"smoke report\n")]),
    );
    let head = r.fake.push_from_elsewhere("feature/s", "s.txt", "s\n");
    r.own("feature/s", &head);
    let other = r.fake.push_from_elsewhere("feature/t", "t.txt", "t\n");
    r.own("feature/t", &other);
    r.fake.clock().advance(Duration::from_secs(120));
    let pr = r.as_the_person(
        "POST",
        "pulls",
        &json!({"title": "smoke base", "head": "feature/s", "base": "main"}),
    )["number"]
        .clone();
    let issue = r.as_the_person(
        "POST",
        "issues",
        &json!({"title": "smoke issue one", "body": "b"}),
    )["number"]
        .clone();
    // Its sub-issue, for row 25 to read.
    let sub = r.as_the_person(
        "POST",
        "issues",
        &json!({"title": "smoke sub-issue", "body": "s"}),
    );
    r.as_the_person(
        "POST",
        &format!("issues/{}/sub_issues", text(&issue)),
        &json!({"sub_issue_id": sub["id"]}),
    );
    let sub = sub["number"].clone();
    // A name none of the repo's default labels has.
    r.as_the_person(
        "POST",
        "labels",
        &json!({"name": "smoke", "color": "d73a4a"}),
    );
    r.as_the_person("POST", "milestones", &json!({"title": "smoke milestone"}));
    let runs = r.read(&format!("actions/runs?head_sha={head}"));
    let run = text(&runs["workflow_runs"][0]["id"]);
    let jobs = r.read(&format!("actions/runs/{run}/jobs"));
    let build = jobs["jobs"]
        .as_array()
        .and_then(|jobs| jobs.iter().find(|job| job["name"] == "build"))
        .expect("the build job")
        .clone();
    // A job's check run has the job's id, as on GitHub.
    let job = text(&build["id"]);
    let check_run = job.clone();
    let (pr_s, issue_s) = (text(&pr), text(&issue));
    let mut s = Smoke {
        r,
        rows: Vec::new(),
    };

    s.row(
        1,
        "read the CI checks (pr.checks)",
        &["pr", "checks", &pr_s, "-R", REPO],
        Verdict::Pass,
        |_, ran| {
            // One job failed, so gh says so and exits 1.
            assert!(
                ran.code == Some(1) && ran.out.contains("build") && ran.out.contains("test"),
                "row 1:\n{}",
                ran.said()
            );
        },
    );
    s.row(
        2,
        "read a PR (pr.read)",
        &[
            "pr",
            "view",
            &pr_s,
            "-R",
            REPO,
            "--json",
            "number,state,headRefOid",
        ],
        Verdict::Pass,
        |_, ran| {
            let view = ran.json();
            assert_eq!(view["state"], "OPEN", "row 2: {view}");
            assert_eq!(view["headRefOid"], head.as_str(), "row 2: {view}");
        },
    );
    s.row(
        3,
        "read an issue (issue.read)",
        &["issue", "view", &issue_s, "-R", REPO, "--json", "title"],
        Verdict::Pass,
        |_, ran| {
            assert_eq!(ran.json()["title"], "smoke issue one", "row 3");
        },
    );
    let logs = format!("repos/acme/app/actions/jobs/{job}/logs");
    s.row(
        4,
        "read a CI job's log (ci.job_log)",
        &["api", &logs],
        Verdict::Pass,
        |_, ran| {
            assert!(
                ran.ok && ran.out.contains("smoke_marker"),
                "row 4:\n{}",
                ran.said()
            );
        },
    );
    s.row(
        5,
        "read a run and its jobs (ci.run_read)",
        &["run", "view", &run, "-R", REPO, "--json", "conclusion,jobs"],
        Verdict::Pass,
        |_, ran| {
            let view = ran.json();
            assert_eq!(view["conclusion"], "failure", "row 5: {view}");
            assert_eq!(
                view["jobs"].as_array().map(Vec::len),
                Some(2),
                "row 5: {view}"
            );
        },
    );
    s.row(
        6,
        "list workflow runs (ci.run_list)",
        &["run", "list", "-R", REPO, "--json", "databaseId,headBranch"],
        Verdict::Pass,
        |_, ran| {
            let list = ran.json();
            assert!(
                list.as_array()
                    .is_some_and(|l| l.iter().any(|listed| text(&listed["databaseId"]) == run)),
                "row 6: the run is listed: {list}"
            );
        },
    );
    s.row(
        7,
        "comment on an issue (issue.comment)",
        &[
            "issue",
            "comment",
            &issue_s,
            "-R",
            REPO,
            "--body",
            "smoke comment",
        ],
        Verdict::Pass,
        |r, ran| {
            assert!(ran.ok, "row 7:\n{}", ran.said());
            let comments = r.read(&format!("issues/{issue_s}/comments"));
            assert!(
                has(&comments, "body", &json!("smoke comment")),
                "row 7: the comment is on the issue: {comments}"
            );
        },
    );
    s.row(
        8,
        "read a file at a ref (repo.file_read)",
        &["api", "repos/acme/app/contents/README.md"],
        Verdict::Pass,
        |_, ran| {
            let file = ran.json();
            assert_eq!(file["path"], "README.md", "row 8: {file}");
            assert_eq!(
                text(&file["content"]).replace('\n', ""),
                "aGVsbG8K",
                "row 8: README.md is `hello`: {file}"
            );
        },
    );
    let mut made_pr = String::new();
    s.row(
        9,
        "open a PR (pr.create)",
        &[
            "pr",
            "create",
            "-R",
            REPO,
            "--head",
            "feature/t",
            "--base",
            "main",
            "--title",
            "smoke pr",
            "--body",
            "opened by the smoke",
        ],
        Verdict::Pass,
        |r, ran| {
            assert!(ran.ok, "row 9:\n{}", ran.said());
            let pulls = r.read("pulls?state=open");
            let made = pulls
                .as_array()
                .and_then(|l| l.iter().find(|p| p["head"]["ref"] == "feature/t"))
                .unwrap_or_else(|| panic!("row 9: no pull request from feature/t: {pulls}"));
            assert_eq!(made["title"], "smoke pr", "row 9: {made}");
            made_pr = text(&made["number"]);
        },
    );
    s.row(
        10,
        "read a PR's diff (pr.diff)",
        &["pr", "diff", &pr_s, "-R", REPO],
        Verdict::Pass,
        |_, ran| {
            assert!(
                ran.ok && ran.out.contains("diff --git a/s.txt b/s.txt") && ran.out.contains("+s"),
                "row 10:\n{}",
                ran.said()
            );
        },
    );
    s.row(
        11,
        "file an issue (issue.create)",
        &[
            "issue",
            "create",
            "-R",
            REPO,
            "--title",
            "smoke issue two",
            "--body",
            "filed by the smoke",
        ],
        Verdict::Pass,
        |r, ran| {
            assert!(ran.ok, "row 11:\n{}", ran.said());
            let issues = r.read("issues?state=open");
            assert!(
                has(&issues, "title", &json!("smoke issue two")),
                "row 11: the issue is filed: {issues}"
            );
        },
    );
    let edit = format!("repos/acme/app/issues/{issue_s}");
    s.row(
        12,
        "edit or close an issue (issue.edit)",
        &["api", "-X", "PATCH", &edit, "-f", "state=closed"],
        Verdict::Pass,
        |r, ran| {
            assert!(ran.ok, "row 12:\n{}", ran.said());
            assert_eq!(
                r.read(&format!("issues/{issue_s}"))["state"],
                "closed",
                "row 12"
            );
        },
    );
    let pull = format!("repos/acme/app/pulls/{pr_s}");
    s.row(
        13,
        "edit a PR's body (pr.edit)",
        &[
            "api",
            "-X",
            "PATCH",
            &pull,
            "-f",
            "body=edited by the smoke",
        ],
        Verdict::Pass,
        |r, ran| {
            assert!(ran.ok, "row 13:\n{}", ran.said());
            assert_eq!(
                r.read(&format!("pulls/{pr_s}"))["body"],
                "edited by the smoke",
                "row 13"
            );
        },
    );
    let comments = format!("repos/acme/app/issues/{issue_s}/comments");
    s.row(
        14,
        "read an issue's comments (issue.discussion)",
        &["api", &comments],
        Verdict::Pass,
        |_, ran| {
            assert!(
                has(&ran.json(), "body", &json!("smoke comment")),
                "row 14:\n{}",
                ran.said()
            );
        },
    );
    s.row(
        15,
        "search issues (issue.search)",
        &[
            "issue", "list", "-R", REPO, "--json", "title", "--search", "two",
        ],
        Verdict::Pass,
        |_, ran| {
            assert!(
                has(&ran.json(), "title", &json!("smoke issue two")),
                "row 15:\n{}",
                ran.said()
            );
        },
    );
    let annotations = format!("repos/acme/app/check-runs/{check_run}/annotations");
    s.row(
        16,
        "read a check's annotations (check.annotations)",
        &["api", &annotations],
        Verdict::Pass,
        |_, ran| {
            assert!(
                has(&ran.json(), "message", &json!("smoke annotation")),
                "row 16:\n{}",
                ran.said()
            );
        },
    );
    let main = s.r.fake.tip("main").expect("main");
    s.row(
        17,
        "write a branch through the API (git.ref_write)",
        &[
            "api",
            "-X",
            "PATCH",
            "repos/acme/app/git/refs/heads/feature/s",
            "-f",
            &format!("sha={main}"),
            "-F",
            "force=true",
        ],
        Verdict::Refused,
        |r, _| {
            assert_eq!(
                r.fake.tip("feature/s").as_deref(),
                Some(head.as_str()),
                "row 17: the branch did not move"
            );
        },
    );
    s.row(
        18,
        "list or find PRs (pr.list)",
        &[
            "pr",
            "list",
            "-R",
            REPO,
            "--json",
            "number,title",
            "--search",
            "smoke",
        ],
        Verdict::Pass,
        |_, ran| {
            assert!(
                has(&ran.json(), "title", &json!("smoke pr")),
                "row 18:\n{}",
                ran.said()
            );
        },
    );
    let labels = format!("repos/acme/app/issues/{issue_s}/labels");
    s.row(
        19,
        "add a label (labels)",
        &["api", "-X", "POST", &labels, "-f", "labels[]=smoke"],
        Verdict::Pass,
        |r, ran| {
            assert!(ran.ok, "row 19:\n{}", ran.said());
            assert!(
                has(
                    &r.read(&format!("issues/{issue_s}/labels")),
                    "name",
                    &json!("smoke")
                ),
                "row 19"
            );
        },
    );
    let into = s.r.dir.path().join("downloaded");
    let into_s = into.display().to_string();
    s.row(
        20,
        "download a run's artifacts (ci.artifacts)",
        &["run", "download", &run, "-R", REPO, "-D", &into_s],
        Verdict::Pass,
        |_, ran| {
            assert!(ran.ok, "row 20:\n{}", ran.said());
            let got = std::fs::read_to_string(into.join("report.txt"))
                .or_else(|_| std::fs::read_to_string(into.join("report").join("report.txt")));
            assert_eq!(
                got.ok().as_deref(),
                Some("smoke report\n"),
                "row 20: the artifact's file is downloaded:\n{}",
                ran.said()
            );
        },
    );
    let commit = format!("repos/acme/app/commits/{head}");
    s.row(
        21,
        "read a commit (commit.read)",
        &["api", &commit],
        Verdict::Pass,
        |_, ran| {
            assert_eq!(ran.json()["sha"], head.as_str(), "row 21");
        },
    );
    s.row(
        22,
        "re-run a run (ci.rerun)",
        &["run", "rerun", &run, "-R", REPO],
        Verdict::Pass,
        |r, ran| {
            assert!(ran.ok, "row 22:\n{}", ran.said());
            assert_eq!(
                r.read(&format!("actions/runs/{run}"))["run_attempt"],
                2,
                "row 22: a second attempt"
            );
        },
    );
    s.row(
        23,
        "read milestones (milestone)",
        &["api", "repos/acme/app/milestones"],
        Verdict::Pass,
        |_, ran| {
            assert!(
                has(&ran.json(), "title", &json!("smoke milestone")),
                "row 23:\n{}",
                ran.said()
            );
        },
    );
    let made_pr = made_pr.clone();
    s.row(
        24,
        "close a PR (pr.close)",
        &["pr", "close", &made_pr, "-R", REPO],
        Verdict::Pass,
        |r, ran| {
            assert!(ran.ok, "row 24:\n{}", ran.said());
            assert_eq!(
                r.read(&format!("pulls/{made_pr}"))["state"],
                "closed",
                "row 24"
            );
        },
    );
    let subs = format!("repos/acme/app/issues/{issue_s}/sub_issues");
    s.row(
        25,
        "read sub-issues (work.hierarchy)",
        &["api", &subs],
        Verdict::Pass,
        |_, ran| {
            assert!(ran.ok, "row 25:\n{}", ran.said());
            let subs = ran.json();
            assert_eq!(
                subs.as_array().map(Vec::len),
                Some(1),
                "row 25: one sub-issue: {subs}"
            );
            assert_eq!(subs[0]["number"], sub, "row 25: the sub-issue: {subs}");
            assert_eq!(
                subs[0]["title"], "smoke sub-issue",
                "row 25: the sub-issue: {subs}"
            );
        },
    );

    assert_eq!(s.rows.len(), 25, "every one of the top 25 intents ran");
    s.r.assert_what_the_forge_saw("forge_smoke");
    summarise(&s.rows);
}

/// Each row's verdict, to the job summary where the job names one.
fn summarise(rows: &[String]) {
    use std::io::Write as _;
    let Some(summary) = std::env::var_os("GITHUB_STEP_SUMMARY") else {
        return;
    };
    let Ok(mut file) = std::fs::OpenOptions::new().append(true).open(summary) else {
        return;
    };
    let text = format!(
        "\n### The usage smoke\n\n| Row | Intent | Verdict |\n|---|---|---|\n{}\n",
        rows.join("\n")
    );
    let _ = file.write_all(text.as_bytes());
}
