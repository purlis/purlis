// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use serde_json::{Value, json};

use super::*;
use crate::forge::Kind;
use crate::forge::http::{ApiRoot, request_for};

/// The JSON body GitHub is sent for the press's ruleset of `branch`.
fn sent(branch: &str) -> Value {
    let call = make_call("acme/app", branch).expect("a branch git allows");
    let (_, _, body) = request_for(&ApiRoot::of(Kind::GitHub, "github.com"), &call).unwrap();
    body.unwrap()
}

#[test]
fn the_ruleset_the_press_makes_is_one_the_vouch_takes() {
    let body = sent("m75-policy");
    let rules = body["rules"].as_array().expect("a list of rules");
    assert!(github_rules_vouch(rules), "{body}");
}

#[test]
fn the_ruleset_the_press_makes_targets_the_exact_branch_requires_a_pull_request_restricts_creation_and_lets_nobody_by()
 {
    let body = sent("m75-policy");
    assert_eq!(
        body,
        json!({
            "name": "purlis: protect m75-policy",
            "target": "branch",
            "enforcement": "active",
            "conditions": {"ref_name": {"include": ["refs/heads/m75-policy"]}},
            "rules": [{"type": "pull_request"}, {"type": "creation"}],
        })
    );
    assert!(body.get("bypass_actors").is_none());
}

#[test]
fn the_press_goes_to_the_repo_s_rulesets_and_sends_no_name_git_does_not_allow() {
    use crate::forge::transport::Endpoint;
    let call = make_call("acme/app", "m75-policy").unwrap();
    assert!(matches!(
        &call.endpoint,
        Endpoint::Rest { method: Some(Method::Post), path } if path == "repos/acme/app/rulesets"
    ));
    assert!(make_call("acme/app", "../../admin").is_none());
    assert!(make_call("acme/app", "a..b").is_none());
    assert!(matches!(
        &remove_call("acme/app", 9).endpoint,
        Endpoint::Rest { method: Some(Method::Delete), path } if path == "repos/acme/app/rulesets/9"
    ));
}

#[test]
fn rules_vouch_only_with_a_push_stopped_and_a_creation_stopped() {
    let rules =
        |kinds: &[&str]| -> Vec<Value> { kinds.iter().map(|k| json!({"type": k})).collect() };
    assert!(github_rules_vouch(&rules(&["pull_request", "creation"])));
    assert!(github_rules_vouch(&rules(&["update", "creation"])));
    assert!(!github_rules_vouch(&rules(&["pull_request"])));
    assert!(!github_rules_vouch(&rules(&["creation"])));
    assert!(!github_rules_vouch(&rules(&[
        "deletion",
        "non_fast_forward",
        "creation"
    ])));
    assert!(!github_rules_vouch(&[]));
}

#[test]
fn classic_protection_vouches_only_restricting_pushes_and_blocking_creations() {
    assert!(github_classic_vouches(&json!({
        "restrictions": {"users": []},
        "block_creations": {"enabled": true},
    })));
    assert!(!github_classic_vouches(
        &json!({"restrictions": {"users": []}})
    ));
    assert!(!github_classic_vouches(&json!({
        "required_pull_request_reviews": {},
        "block_creations": {"enabled": true},
    })));
}

fn one(ruleset: u64, branch: &str) -> Protected {
    Protected {
        account: "01ACCOUNT".to_owned(),
        host: "github.com".to_owned(),
        repo: "acme/app".to_owned(),
        branch: branch.to_owned(),
        ruleset,
    }
}

#[test]
fn the_record_lists_what_the_press_kept_and_forgets_what_is_removed() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    assert_eq!(list(root).unwrap(), Vec::new());
    keep(root, one(7, "m75-policy")).unwrap();
    keep(root, one(9, "phase-1-proven")).unwrap();
    // The same ruleset kept again is one record.
    keep(root, one(7, "m75-policy")).unwrap();
    assert_eq!(
        list(root).unwrap(),
        vec![one(9, "phase-1-proven"), one(7, "m75-policy")]
    );
    assert_eq!(
        forget(root, "GitHub.com", "ACME/app", 9).unwrap(),
        Some(one(9, "phase-1-proven"))
    );
    assert_eq!(forget(root, "github.com", "acme/app", 9).unwrap(), None);
    assert_eq!(list(root).unwrap(), vec![one(7, "m75-policy")]);
}
