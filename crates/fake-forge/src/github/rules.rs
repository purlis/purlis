// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A base branch's rules** (#10785): the checks its ruleset requires, and the repo's rulesets
//! as `rulesets` lists them.
//!
//! **Required checks.** [`Rules::require_check`] makes a base require a check by name.
//! `rules/branches/{branch}` then lists a `required_status_checks` rule (its shape is that of
//! `purlis/purlis`'s own `main`, read 2026-12-27), a pull request missing one is `blocked`, and
//! `enqueuePullRequest` refuses it: *Required status check "x" is expected.* while nothing at the
//! head reported it, which is GitHub's sentence (#10785). Unverified (A7c): the words for a check
//! still running and for one that failed. A merge group waits for every check the scripted CI
//! runs on it, required or not.
//!
//! **Rulesets.** `rulesets` and `rulesets/{id}` answer only once a test asked for them with
//! [`Rules::protect`] or [`Rules::lift`]: one ruleset of the repository that restricts creating,
//! updating and deleting the branches it names, with an empty bypass list.

use serde_json::{Value, json};

use super::{Req, answer, ci, error, not_found};
use crate::{FakeForge, Reply};

const BRANCH: &str = "branches/branches#get-a-branch";
const RULESET: &str = "repos/rules#get-a-repository-ruleset";

/// The one ruleset's id.
const RULESET_ID: u64 = 41;

/// **A test's hold on the rules of the base branches** ([`FakeForge::rules`]).
pub struct Rules<'a>(&'a FakeForge);

impl Rules<'_> {
    /// Makes `base`'s ruleset require the check named `check`.
    pub fn require_check(&self, base: &str, check: &str) {
        self.0
            .model()
            .github
            .checks_required
            .entry(base.to_owned())
            .or_default()
            .push(check.to_owned());
    }

    /// The repo's ruleset restricts `branch`.
    pub fn protect(&self, branch: &str) {
        self.0
            .model()
            .github
            .rulesets
            .get_or_insert_default()
            .insert(branch.to_owned());
    }

    /// The repo's ruleset no longer names `branch`.
    pub fn lift(&self, branch: &str) {
        self.0
            .model()
            .github
            .rulesets
            .get_or_insert_default()
            .remove(branch);
    }
}

impl FakeForge {
    /// The test's hold on the base branches' rules.
    #[must_use]
    pub fn rules(&self) -> Rules<'_> {
        Rules(self)
    }

    /// The checks the base of pull request `number` requires.
    pub(crate) fn checks_required_of(&self, number: u64) -> Vec<String> {
        let model = self.model();
        model
            .github
            .items
            .get(&number)
            .and_then(|item| item.pull.as_ref())
            .and_then(|pull| model.github.checks_required.get(&pull.base))
            .cloned()
            .unwrap_or_default()
    }

    /// Why pull request `number` does not meet its base's required checks, in GitHub's words;
    /// `None` where it does, or none is required.
    pub(super) fn unmet_check(&self, number: u64) -> Option<String> {
        let required = self.checks_required_of(number);
        if required.is_empty() {
            return None;
        }
        let now = self.clock.now();
        let model = self.model();
        let head = &model.github.items.get(&number)?.pull.as_ref()?.head_sha;
        let view = ci::View {
            ci: &model.ci,
            github: &model.github,
            now,
        };
        let runs: Vec<Value> = view
            .check_runs(head, false)
            .into_iter()
            .map(|(run, job)| view.check_run_json(run, job))
            .collect();
        let statuses: Vec<Value> = view
            .latest_statuses(head)
            .into_iter()
            .map(|(run, n)| view.status_json(run, n))
            .collect();
        required.iter().find_map(|name| {
            let word = if let Some(run) = runs.iter().find(|run| run["name"] == **name) {
                match run["conclusion"].as_str() {
                    None => "in progress",
                    Some("success" | "neutral" | "skipped") => return None,
                    Some(_) => "failing",
                }
            } else {
                match statuses
                    .iter()
                    .find(|status| status["context"] == **name)
                    .and_then(|status| status["state"].as_str())
                {
                    None => "expected",
                    Some("success") => return None,
                    Some("pending") => "in progress",
                    Some(_) => "failing",
                }
            };
            Some(format!("Required status check \"{name}\" is {word}."))
        })
    }

    /// The `required_status_checks` rule of `branch`, where its ruleset requires any.
    pub(super) fn required_checks_rule(&self, branch: &str) -> Option<Value> {
        let model = self.model();
        let required = model.github.checks_required.get(branch)?;
        let checks: Vec<Value> = required
            .iter()
            .map(|name| json!({"context": name, "integration_id": ci::APP_ID}))
            .collect();
        Some(json!({
            "type": "required_status_checks",
            "ruleset_source_type": "Repository",
            "ruleset_source": "acme/app",
            "ruleset_id": RULESET_ID,
            "parameters": {
                "strict_required_status_checks_policy": false,
                "do_not_enforce_on_create": false,
                "required_status_checks": checks,
            },
        }))
    }

    /// `GET branches/{branch}`. Its `protection` is the classic one, which the fake has none of.
    pub(super) fn branch_get(&self, branch: &str) -> Reply {
        let Some(sha) = self.tip(branch) else {
            return error(404, "Branch not found", BRANCH, None);
        };
        let protected = self.is_protected(branch) || self.required_checks_rule(branch).is_some();
        answer(
            200,
            &json!({
                "name": branch,
                "commit": {"sha": sha},
                "protected": protected,
                "protection": {
                    "enabled": false,
                    "required_status_checks":
                        {"enforcement_level": "off", "contexts": [], "checks": []},
                },
            }),
        )
    }

    /// `GET rulesets`, once a test asked for rulesets.
    pub(super) fn rulesets_list(&self, req: &Req<'_>) -> Option<Reply> {
        let named = self.model().github.rulesets.clone()?;
        let _ = req.query.get("includes_parents");
        let listed = if named.is_empty() {
            Vec::new()
        } else {
            vec![json!({
                "id": RULESET_ID,
                "name": "protected branches",
                "target": "branch",
                "source_type": "Repository",
                "source": "acme/app",
                "enforcement": "active",
            })]
        };
        Some(req.page(listed))
    }

    /// `GET rulesets/{id}`, once a test asked for rulesets.
    pub(super) fn ruleset_get(&self, id: u64, req: &Req<'_>) -> Option<Reply> {
        let named = self.model().github.rulesets.clone()?;
        let _ = req.query.get("includes_parents");
        if id != RULESET_ID || named.is_empty() {
            return Some(not_found(RULESET));
        }
        let include: Vec<String> = named.iter().map(|b| format!("refs/heads/{b}")).collect();
        Some(answer(
            200,
            &json!({
                "id": RULESET_ID,
                "name": "protected branches",
                "target": "branch",
                "source_type": "Repository",
                "source": "acme/app",
                "enforcement": "active",
                "conditions": {"ref_name": {"include": include, "exclude": []}},
                "rules": [{"type": "creation"}, {"type": "update"}, {"type": "deletion"}],
                "bypass_actors": [],
                "current_user_can_bypass": "never",
            }),
        ))
    }
}

#[cfg(test)]
mod tests;
