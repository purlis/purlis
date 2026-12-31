// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A base's required checks and the repo's rulesets, each read as purlis reads them.

use std::time::Duration;

use serde_json::json;

use super::super::tests::Fx;
use crate::{Conclusion, Job, Plan};

/// A pull request into a `main` with a queue that requires `gate`, on whose head `lint` fails
/// and `gate` passes after two minutes.
fn a_pull_that_needs_gate(fx: &Fx) -> u64 {
    fx.forge.merge_queue().require("main");
    fx.forge.rules().require_check("main", "gate");
    fx.forge.ci().on_push(
        "fix",
        Plan::new("CI")
            .job(Job::new("lint", Conclusion::Failure))
            .job(Job::new("gate", Conclusion::Success).takes(Duration::from_secs(120))),
    );
    fx.forge
        .pushed_by_path(|| fx.branch("fix", "fix.txt", "fixed"));
    fx.open_pull("fix")
}

#[test]
fn an_enqueue_is_refused_until_the_required_check_passed_and_a_red_one_beside_it_does_not_matter() {
    let fx = Fx::new();
    let pull = a_pull_that_needs_gate(&fx);
    let queue = fx.forge.merge_queue();

    assert_eq!(
        queue.enqueue(pull),
        Err("Required status check \"gate\" is expected.".to_owned()),
        "nothing has reported it yet"
    );
    fx.forge.clock().advance(Duration::from_secs(80));
    assert_eq!(
        queue.enqueue(pull),
        Err("Required status check \"gate\" is in progress.".to_owned())
    );
    fx.get(&format!("pulls/{pull}"));
    fx.forge.clock().advance(Duration::from_secs(1));
    assert_eq!(
        fx.get(&format!("pulls/{pull}")).body["mergeable_state"],
        "blocked"
    );

    fx.forge.clock().advance(Duration::from_secs(60));
    assert_eq!(
        fx.get(&format!("pulls/{pull}")).body["mergeable_state"],
        "clean"
    );
    assert_eq!(queue.enqueue(pull), Ok(()));
    fx.no_unknown();
}

#[test]
fn a_required_check_that_failed_refuses_the_enqueue() {
    let fx = Fx::new();
    fx.forge.merge_queue().require("main");
    fx.forge.rules().require_check("main", "lint");
    fx.forge.ci().on_push(
        "fix",
        Plan::new("CI").job(Job::new("lint", Conclusion::Failure)),
    );
    fx.forge
        .pushed_by_path(|| fx.branch("fix", "fix.txt", "fixed"));
    let pull = fx.open_pull("fix");
    fx.forge.clock().advance(Duration::from_secs(80));

    assert_eq!(
        fx.forge.merge_queue().enqueue(pull),
        Err("Required status check \"lint\" is failing.".to_owned())
    );
}

#[test]
fn a_bases_rules_name_the_checks_it_requires() {
    let fx = Fx::new();
    fx.forge.rules().require_check("main", "gate");

    let rules = fx.get("rules/branches/main?per_page=100").body;

    assert_eq!(rules[0]["type"], "required_status_checks");
    assert_eq!(
        rules[0]["parameters"]["required_status_checks"],
        json!([{"context": "gate", "integration_id": 15_368}])
    );
    let branch = fx.get("branches/main").body;
    assert_eq!(branch["protected"], true);
    assert_eq!(
        branch["protection"]["required_status_checks"]["checks"],
        json!([]),
        "classic protection requires none"
    );
    assert_eq!(fx.get("branches/none").status, 404);
    fx.no_unknown();
}

/// #10800: a base's required checks are the rule of one ruleset, which `rules/branches` and
/// `rulesets/{id}` give alike, as GitHub does.
#[test]
fn a_bases_required_checks_are_one_ruleset_read_either_way() {
    let fx = Fx::new();
    fx.forge.rules().protect("main");
    fx.forge.rules().require_check("main", "gate");

    let listed = fx
        .get("rulesets?includes_parents=true&per_page=100&page=1")
        .body;
    assert_eq!(listed.as_array().map(Vec::len), Some(2));
    let id = listed[1]["id"]
        .as_u64()
        .expect("the ruleset of required checks");
    let detail = fx.get(&format!("rulesets/{id}?includes_parents=true")).body;
    let rules = fx.get("rules/branches/main?per_page=100").body;
    let of_the_branch = rules
        .as_array()
        .unwrap()
        .iter()
        .find(|rule| rule["type"] == "required_status_checks")
        .expect("the rule");
    assert_eq!(of_the_branch["ruleset_id"], id);
    assert_eq!(
        detail["rules"][0]["parameters"],
        of_the_branch["parameters"]
    );
    assert_eq!(
        detail["conditions"]["ref_name"]["include"],
        json!(["refs/heads/main"])
    );
    fx.no_unknown();
}

#[test]
fn the_ruleset_names_a_branch_until_it_is_lifted() {
    let fx = Fx::new();
    fx.forge.rules().protect("main");

    let list = "rulesets?includes_parents=true&per_page=100&page=1";
    let listed = fx.get(list).body;
    let id = listed[0]["id"].as_u64().expect("one ruleset");
    let one = format!("rulesets/{id}?includes_parents=true");
    assert_eq!(
        fx.get(&one).body["conditions"]["ref_name"]["include"],
        json!(["refs/heads/main"])
    );

    fx.forge.rules().lift("main");
    assert_eq!(fx.get(list).body, json!([]));
    assert_eq!(fx.get(&one).status, 404);
    fx.no_unknown();
}
