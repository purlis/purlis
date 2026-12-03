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
fn the_ruleset_the_press_makes_targets_the_exact_branch_excludes_nothing_requires_a_pull_request_with_each_parameter_sent_stops_creation_deletion_and_force_push_and_lets_nobody_by()
 {
    let body = sent("m75-policy");
    assert_eq!(
        body,
        json!({
            "name": "purlis: protect m75-policy",
            "target": "branch",
            "enforcement": "active",
            "conditions": {"ref_name": {
                "include": ["refs/heads/m75-policy"],
                "exclude": [],
            }},
            "rules": [
                {"type": "pull_request", "parameters": {
                    "required_approving_review_count": 0,
                    "dismiss_stale_reviews_on_push": false,
                    "require_code_owner_review": false,
                    "require_last_push_approval": false,
                    "required_review_thread_resolution": false,
                }},
                {"type": "creation"},
                {"type": "deletion"},
                {"type": "non_fast_forward"},
            ],
        })
    );
    assert!(body.get("bypass_actors").is_none());
}

/// Over the CLI transport too, `exclude` is sent as an empty list: `gh api` reads a bare
/// `a[]`, with no `=`, as `[]` (#8807).
#[test]
fn the_press_sends_an_empty_exclude_over_the_cli_too() {
    let forge = crate::forge::Forge {
        kind: Kind::GitHub,
        host: "github.com".to_owned(),
    };
    let argv = crate::forge::cli::argv(&forge, &make_call("acme/app", "m75-policy").unwrap());
    let at = argv
        .iter()
        .position(|word| word == "conditions[ref_name][exclude][]")
        .unwrap_or_else(|| panic!("no bare exclude in {argv:?}"));
    assert_eq!(argv[at - 1], "-F", "{argv:?}");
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

/// A forge that answers every call with `status`.
struct Answers(u16);

impl crate::forge::transport::Transport for Answers {
    fn send(
        &self,
        _: &Forge,
        _: &crate::forge::transport::Call,
    ) -> Result<crate::forge::transport::Reply, crate::forge::transport::NoAnswer> {
        Ok(crate::forge::transport::Reply {
            code: if self.0 < 300 { 0 } else { 1 },
            out: if self.0 < 300 {
                String::new()
            } else {
                r#"{"message":"Not Found"}"#.to_owned()
            },
            err: String::new(),
            status: Some(self.0),
            headers: Vec::new(),
        })
    }

    fn check_auth(&self, _: &Forge) -> Result<(), crate::forge::ForgeError> {
        Ok(())
    }
}

#[test]
fn remove_says_a_404_and_never_takes_it_for_a_ruleset_gone() {
    let forge = Forge {
        kind: Kind::GitHub,
        host: "github.com".to_owned(),
    };
    assert_eq!(remove(&Answers(204), &forge, "acme/app", 7), Ok(()));
    let refused = remove(&Answers(404), &forge, "acme/app", 7).unwrap_err();
    assert!(refused.contains("Not Found"), "{refused}");
    assert!(
        refused.contains("may not change the repo's settings"),
        "{refused}"
    );
}
