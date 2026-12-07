// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use serde_json::json;

use super::{Scenario, Vars, differences, dir};
use crate::scrub::{Capture, Captured, Step};

fn one(step: &str) -> String {
    format!("name = \"s\"\nforge = \"github\"\n[[steps]]\nname = \"a\"\n{step}\n")
}

#[test]
fn every_scenario_on_disk_parses_and_is_named_for_its_file() {
    let all = Scenario::load(&dir()).expect("the scenarios are readable");
    assert!(all.iter().any(|s| s.name == "j4-push-and-repush"));
}

#[test]
fn a_step_that_spells_a_repo_out_is_refused() {
    let err = Scenario::parse(&one(
        "do = \"rest\"\nmethod = \"GET\"\npath = \"repos/acme/app/pulls\"\nwhole = true",
    ))
    .unwrap_err();
    assert!(err.contains("never spelled out"), "{err}");
}

#[test]
fn a_repo_spelled_out_behind_a_leading_slash_or_in_another_case_is_refused() {
    for path in [
        "/repos/acme/app/pulls",
        "//repos/acme/app/pulls",
        "Repos/acme/app/pulls",
        "repos/{{owner}}/{{repo}}x/pulls",
        "repos/{{owner}}/other/pulls",
    ] {
        let err = Scenario::parse(&one(&format!(
            "do = \"rest\"\nmethod = \"GET\"\npath = \"{path}\"\nwhole = true"
        )))
        .unwrap_err();
        assert!(err.contains("never spelled out"), "{path}: {err}");
    }
    let own =
        "do = \"rest\"\nmethod = \"GET\"\npath = \"/repos/{{owner}}/{{repo}}/pulls\"\nwhole = true";
    assert!(Scenario::parse(&one(own)).is_ok());
}

#[test]
fn a_variable_that_does_not_exist_is_refused_and_named() {
    let err = Scenario::parse(&one(
        "do = \"rest\"\nmethod = \"GET\"\npath = \"repos/{{owner}}/{{repo}}/pulls/{{pr}}\"\nwhole = true",
    ))
    .unwrap_err();
    assert!(
        err.contains("{{pr}}") && err.contains("no variable"),
        "{err}"
    );
}

#[test]
fn a_rest_step_needs_a_projection_or_the_whole_body_and_not_both() {
    let neither = "do = \"rest\"\nmethod = \"GET\"\npath = \"user\"";
    assert!(Scenario::parse(&one(neither)).is_err());
    let both =
        "do = \"rest\"\nmethod = \"GET\"\npath = \"user\"\nwhole = true\nprojection = [\"login\"]";
    assert!(Scenario::parse(&one(both)).is_err());
    let ok = "do = \"rest\"\nmethod = \"GET\"\npath = \"user\"\nprojection = [\"login\"]";
    assert!(Scenario::parse(&one(ok)).is_ok());
}

#[test]
fn a_push_goes_only_to_the_run_branch() {
    let err =
        Scenario::parse(&one("do = \"git-push\"\nto = \"main\"\ncommit = \"x\"")).unwrap_err();
    assert!(err.contains("run_branch"), "{err}");
}

#[test]
fn a_push_goes_to_the_run_branch_exactly_not_to_a_name_that_holds_it() {
    for to in [
        "{{run_branch}}-x",
        "other/{{run_branch}}",
        "{{run_branch}}/x",
    ] {
        let err = Scenario::parse(&one(&format!(
            "do = \"git-push\"\nto = \"{to}\"\ncommit = \"x\""
        )))
        .unwrap_err();
        assert!(err.contains("run_branch"), "{to}: {err}");
    }
}

#[test]
fn a_field_the_format_does_not_know_is_refused() {
    assert!(
        Scenario::parse(&one(
            "do = \"git-push\"\nto = \"{{run_branch}}\"\ncommit = \"x\"\nwho = 1"
        ))
        .is_err()
    );
}

#[test]
fn the_run_branch_is_under_live_and_names_the_run_and_the_scenario() {
    let s = Scenario::parse(&one(
        "do = \"git-push\"\nto = \"{{run_branch}}\"\ncommit = \"x\"",
    ))
    .unwrap();
    let vars = Vars {
        owner: "o".into(),
        repo: "r".into(),
        run_id: "42".into(),
    };
    assert_eq!(
        s.render("{{owner}}/{{repo}}@{{run_branch}}", &vars),
        "o/r@live/42/s"
    );
}

fn capture(steps: Vec<Step>) -> Capture {
    Capture {
        captured: Captured {
            date: "d".into(),
            host: "github.com".into(),
            run_id: "1".into(),
            api_version: "v".into(),
        },
        steps,
    }
}

fn step(name: &str, status: u16, body: serde_json::Value) -> Step {
    Step {
        step: name.into(),
        status,
        headers: Default::default(),
        body,
    }
}

#[test]
fn transcripts_that_read_the_same_have_no_difference() {
    let a = capture(vec![step("one", 200, json!({"sha": "<sha:1>"}))]);
    assert!(differences("s", &a, &a.clone()).is_empty());
}

#[test]
fn a_difference_names_the_scenario_the_step_and_the_json_path() {
    let real = capture(vec![step(
        "one",
        200,
        json!({"commit": {"message": "first"}, "parents": [{"sha": "<sha:1>"}]}),
    )]);
    let fake = capture(vec![step(
        "one",
        200,
        json!({"commit": {"message": "other"}, "parents": []}),
    )]);
    let found = differences("s", &real, &fake);
    assert_eq!(
        found,
        [
            "scenario s, step `one`, /body/commit/message: real \"first\", fake \"other\"",
            "scenario s, step `one`, /body/parents: real has 1 items, fake 0",
        ]
    );
}

#[test]
fn a_status_a_header_and_a_missing_step_are_differences() {
    let mut r = step("one", 200, json!(null));
    r.headers.insert("Content-Type".into(), "a".into());
    let f = step("one", 404, json!(null));
    let found = differences(
        "s",
        &capture(vec![r, step("two", 200, json!(null))]),
        &capture(vec![f]),
    );
    assert_eq!(found.len(), 3, "{found:?}");
    assert!(found[0].contains("/status: real 200, fake 404"));
    assert!(found[1].contains("/headers/Content-Type"));
    assert!(found[2].contains("step 2: the fake has no such step"));
}
