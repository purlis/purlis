// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What makes a branch vouch, and the ruleset that makes one** (#8736, #8747).
//!
//! A push that merges `main` into an integration branch is not charged with the CI files that
//! branch holds, where the branch **vouches**: its rules stop a direct push to it, and its making
//! ([`crate::forge::held`]). On GitHub that is rulesets that require a pull request
//! ([`STOP_A_PUSH`]) **and** restrict creations ([`STOP_A_CREATION`]), or classic protection that
//! restricts who pushes **and** blocks creations.
//!
//! **One rule set for both sides.** The vouch reads a branch's rules with [`github_rules_vouch`],
//! and the person's **Protect this branch** press makes the ruleset [`github_ruleset`] builds. A
//! test holds that the ruleset the press sends is one the vouch takes, so the two cannot drift.
//!
//! **Only the person makes one.** A ruleset is what lets a chat's push skip the CI-file hold, so a
//! chat that could write one could grant itself the exemption. The press is the window's alone
//! and is sent with the person's own sign-in; the forge proxy refuses every ruleset write a chat
//! sends (`RULESET`).
//!
//! **The record** ([`FILE`]): which rulesets the press made, so Settings › Accounts lists them and
//! the person can remove one. Machine tier, device-bound (ADR 0069): it names this machine's
//! account ids. It is not rebuildable: a lost record leaves the rulesets on the forge, where the
//! person removes them in its settings.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::transport::{Call, Field, Method, Transport};
use super::{Forge, Kind};

/// The rule types of which one stops a direct push: a pull request required, or updates
/// restricted.
pub const STOP_A_PUSH: &[&str] = &["pull_request", "update"];

/// The rule type that stops a branch being made: creations restricted.
pub const STOP_A_CREATION: &str = "creation";

/// The rules the press adds beside those that vouch, so the branch is protected whole: it cannot
/// be deleted, and its history cannot be rewritten by a force-push (#8807).
pub const PRESS_ALSO_STOPS: &[&str] = &["deletion", "non_fast_forward"];

/// The rule the press asks for of [`STOP_A_PUSH`]: a pull request, so the branch still takes
/// merges. `update` would stop those too.
pub const PRESS_STOPS_A_PUSH: &str = "pull_request";

/// **Whether a branch's GitHub rules (`rules/branches/<b>`) make it vouch**: one of
/// [`STOP_A_PUSH`] and [`STOP_A_CREATION`].
pub fn github_rules_vouch(rules: &[Value]) -> bool {
    let has = |kinds: &[&str]| {
        rules.iter().any(|rule| {
            rule.get("type")
                .and_then(Value::as_str)
                .is_some_and(|kind| kinds.contains(&kind))
        })
    };
    has(STOP_A_PUSH) && has(&[STOP_A_CREATION])
}

/// **Whether a branch's classic protection makes it vouch**: who pushes is restricted, and
/// creations are blocked.
pub fn github_classic_vouches(protection: &Value) -> bool {
    protection["restrictions"].is_object()
        && protection["block_creations"]["enabled"].as_bool() == Some(true)
}

/// The name the press gives the ruleset of `branch`.
pub fn ruleset_name(branch: &str) -> String {
    format!("purlis: protect {branch}")
}

/// **The ruleset the press makes for `branch`**, as the fields of `POST repos/<o>/<r>/rulesets`:
/// active, on branches, its one target the exact ref `refs/heads/<branch>` (never a pattern) and
/// nothing excluded (sent as an empty list, which GitHub may refuse to go without), a pull
/// request required, creations, deletions and force-pushes restricted ([`PRESS_ALSO_STOPS`]),
/// and **no bypass list**, so nobody, the person included, pushes to it, deletes it, rewrites it
/// or makes it again directly. The pull request rule's parameters
/// are each sent, never left to the forge's defaults: no approval, review or thread resolution is
/// required, so the branch takes merges as it did, through a pull request.
pub fn github_ruleset(branch: &str) -> Vec<Field> {
    vec![
        Field::text("name", &ruleset_name(branch)),
        Field::text("target", "branch"),
        Field::text("enforcement", "active"),
        Field::text(
            "conditions[ref_name][include][]",
            &format!("refs/heads/{branch}"),
        ),
        Field::empty_list("conditions[ref_name][exclude][]"),
        Field::text("rules[][type]", PRESS_STOPS_A_PUSH),
        Field::typed("rules[][parameters][required_approving_review_count]", "0"),
        Field::typed(
            "rules[][parameters][dismiss_stale_reviews_on_push]",
            "false",
        ),
        Field::typed("rules[][parameters][require_code_owner_review]", "false"),
        Field::typed("rules[][parameters][require_last_push_approval]", "false"),
        Field::typed(
            "rules[][parameters][required_review_thread_resolution]",
            "false",
        ),
        Field::text("rules[][type]", STOP_A_CREATION),
        Field::text("rules[][type]", PRESS_ALSO_STOPS[0]),
        Field::text("rules[][type]", PRESS_ALSO_STOPS[1]),
    ]
}

/// The path of `repo`'s rulesets, each segment quoted.
fn rulesets_of(repo: &str) -> String {
    let quoted: Vec<String> = repo.split('/').map(super::quote).collect();
    format!("repos/{}/rulesets", quoted.join("/"))
}

/// **The call that makes `branch`'s ruleset in `repo`** (`owner/name`): `None` for a name git does
/// not allow, which is never sent.
pub fn make_call(repo: &str, branch: &str) -> Option<Call> {
    crate::heldact::valid_rev(branch)
        .then(|| Call::write(Method::Post, rulesets_of(repo), github_ruleset(branch)))
}

/// **The call that removes ruleset `ruleset` of `repo`.**
pub fn remove_call(repo: &str, ruleset: u64) -> Call {
    Call::write(
        Method::Delete,
        format!("{}/{ruleset}", rulesets_of(repo)),
        Vec::new(),
    )
}

/// **Makes `branch`'s ruleset in `repo` over `person`**, a transport that carries the person's own
/// sign-in and never a chat's: answers the ruleset's id.
pub fn make(
    person: &dyn Transport,
    forge: &Forge,
    repo: &str,
    branch: &str,
) -> Result<u64, String> {
    if forge.kind != Kind::GitHub {
        return Err("purlis protects only GitHub's branches so far".to_owned());
    }
    let call = make_call(repo, branch).ok_or_else(|| {
        "the branch's name is not a name git allows, so nothing was sent".to_owned()
    })?;
    let reply = person
        .send(forge, &call)
        .map_err(|why| why.said().to_owned())?;
    if !reply.ok() {
        return Err(reply.said(forge.kind));
    }
    serde_json::from_str::<Value>(&reply.out)
        .ok()
        .and_then(|made| made["id"].as_u64())
        .ok_or_else(|| "the forge gave the ruleset no id".to_owned())
}

/// **Removes ruleset `ruleset` of `repo` over `person`.** A 404 is a refusal like any other:
/// GitHub answers it for a ruleset it no longer has, and also where the sign-in may not
/// administer the repo, so it never means the ruleset is gone. The record stays, and the person
/// may forget it here as a step of its own ([`forget`]).
pub fn remove(
    person: &dyn Transport,
    forge: &Forge,
    repo: &str,
    ruleset: u64,
) -> Result<(), String> {
    let reply = person
        .send(forge, &remove_call(repo, ruleset))
        .map_err(|why| why.said().to_owned())?;
    if reply.ok() {
        return Ok(());
    }
    let said = reply.said(forge.kind);
    if reply.status == Some(404) {
        return Err(format!(
            "{said}. GitHub says this where the ruleset is gone and also where your sign-in may \
             not change the repo's settings, so purlis still lists it. Forget it here only if it \
             is gone."
        ));
    }
    Err(said)
}

/// The record, in purlis's directory of the machine config root.
pub const FILE: &str = "forge-protected-branches.json";

/// The most [`FILE`] may be.
const MOST_BYTES: u64 = 1 << 20;

/// Where [`FILE`] is under the config home `config_root`.
pub fn path(config_root: &Path) -> PathBuf {
    crate::machine::dir(config_root).join(FILE)
}

/// **A branch the press protected**: the account whose sign-in made the ruleset, and its id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Protected {
    /// The forge account's id ([`super::accounts`]).
    pub account: String,
    pub host: String,
    /// The repo's path, `owner/name`.
    pub repo: String,
    pub branch: String,
    /// The forge's id of the ruleset.
    pub ruleset: u64,
}

#[derive(Default, Serialize, Deserialize)]
struct OnDisk {
    #[serde(default)]
    protected: Vec<Protected>,
}

/// **The branches the press protected**, oldest first. No file is none.
pub fn list(config_root: &Path) -> Result<Vec<Protected>, String> {
    let at = path(config_root);
    let text = match std::fs::metadata(&at) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("purlis cannot read {}: {e}", at.display())),
        Ok(meta) if meta.len() > MOST_BYTES => {
            return Err(format!(
                "{} is larger than a list of protected branches can be",
                at.display()
            ));
        }
        Ok(_) => std::fs::read_to_string(&at)
            .map_err(|e| format!("purlis cannot read {}: {e}", at.display()))?,
    };
    serde_json::from_str::<OnDisk>(&text)
        .map(|file| file.protected)
        .map_err(|e| format!("{} is not a list of protected branches: {e}", at.display()))
}

fn write(config_root: &Path, protected: Vec<Protected>) -> Result<(), String> {
    let at = path(config_root);
    let dir = crate::machine::private_dir(config_root)
        .map_err(|e| format!("purlis cannot write {}: {e}", at.display()))?;
    let text = serde_json::to_string_pretty(&OnDisk { protected }).unwrap_or_default() + "\n";
    crate::machine::write_beside(config_root, &dir.join(FILE), text.as_bytes())
        .map_err(|e| format!("purlis cannot write {}: {e}", at.display()))
}

/// **`made` is kept**, in place of any record of the same ruleset.
pub fn keep(config_root: &Path, made: Protected) -> Result<(), String> {
    let mut all = list(config_root)?;
    all.retain(|one| !same(one, &made.host, &made.repo, made.ruleset));
    all.push(made);
    write(config_root, all)
}

/// **The record of ruleset `ruleset` of `repo` on `host` goes**: answers what it was.
pub fn forget(
    config_root: &Path,
    host: &str,
    repo: &str,
    ruleset: u64,
) -> Result<Option<Protected>, String> {
    let mut all = list(config_root)?;
    let Some(at) = all.iter().position(|one| same(one, host, repo, ruleset)) else {
        return Ok(None);
    };
    let gone = all.remove(at);
    write(config_root, all)?;
    Ok(Some(gone))
}

fn same(one: &Protected, host: &str, repo: &str, ruleset: u64) -> bool {
    one.ruleset == ruleset
        && one.host.eq_ignore_ascii_case(host)
        && one.repo.eq_ignore_ascii_case(repo)
}

#[cfg(test)]
mod tests;
