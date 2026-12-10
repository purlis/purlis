// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **GitHub's reads into the lock facts** (G6a, #7207, ADR 0128): who the sign-in is, the repo's
//! default branch and the sign-in's permission on it, every ruleset that applies to the repo
//! (the organization's included) with its detail, and the classic branch protection of each
//! branch the lock covers. [`facts`] turns GitHub's answers into [`Facts`], which
//! [`crate::forge::lock::read`] reads; nothing here decides a state.
//!
//! **A read that fails is a fact, and it fails closed.** A refused or failed read (a 403 or a
//! plain 404 to a sign-in without admin, a forge that did not answer) fills [`Facts::read`] with
//! `Err`, which reads as cannot read, never as "no rules". So does an answer in words these
//! types do not name (an enforcement, a target, an actor type or a bypass mode GitHub may add):
//! a lock read from a guess could read locked where the forge is not. A bypass list GitHub did
//! not show (it shows it only to who can edit the ruleset) is `None`, which the lock reads as
//! its own gap or as cannot read.

use serde_json::Value;

use super::super::backend::{Asker, Caller};
use super::super::lock::{
    Actor, Bypass, BypassMode, ClassicProtection, Enforcement, Facts, Level, Protection, Ruleset,
    SignIn, Target,
};
use super::super::transport::Call;
use super::super::{ForgeError, LIST_TIMEOUT, quote};
use super::{branch_not_protected, owner_name};

/// Rulesets listed a page at a time; GitHub allows 75 per repository and 75 per organization.
const RULESETS_PER_PAGE: usize = 100;

/// Pages of rulesets read before the list counts as unreadable: more than GitHub allows.
const RULESET_PAGES: usize = 3;

/// The rule type that restricts updates of the refs a ruleset targets, merges included: the one
/// rule the lock needs (slice 0, A1-merge).
const RESTRICT_UPDATES: &str = "update";

/// **The lock facts of `repo`** (`owner/name`), as `caller`'s sign-in reads them. `publishing`
/// names the branches that publish, which the lock must cover beside the default branch.
pub(in crate::forge) fn facts(
    asker: &Asker,
    caller: &Caller,
    repo: &str,
    publishing: &[String],
) -> Facts {
    let (who_acts, read) = match who(asker, caller) {
        Ok((sign_in, id)) => {
            let read = protection(asker, caller, repo, publishing, &sign_in, id)
                .map_err(|e| e.to_string());
            (sign_in, read)
        }
        Err(e) => (
            SignIn {
                login: String::new(),
            },
            Err(e.to_string()),
        ),
    };
    Facts {
        repo: repo.to_owned(),
        who_acts,
        read,
    }
}

/// The sign-in's login and its numeric id, which a ruleset's bypass list names it by.
fn who(asker: &Asker, caller: &Caller) -> Result<(SignIn, u64), ForgeError> {
    let doing = "reading who the sign-in is";
    let user = asker.ask(caller, &Call::get("user", LIST_TIMEOUT), doing)?;
    let login = user["login"]
        .as_str()
        .filter(|login| !login.is_empty())
        .ok_or_else(|| ForgeError::new(format!("{doing}: GitHub named no login")))?;
    let id = user["id"]
        .as_u64()
        .ok_or_else(|| ForgeError::new(format!("{doing}: GitHub named no id")))?;
    Ok((
        SignIn {
            login: login.to_owned(),
        },
        id,
    ))
}

fn protection(
    asker: &Asker,
    caller: &Caller,
    path: &str,
    publishing: &[String],
    who: &SignIn,
    who_id: u64,
) -> Result<Protection, ForgeError> {
    let (owner, name) = owner_name(path);
    let repo = format!("repos/{}/{}", quote(owner), quote(name));
    let doing = format!("reading {path}");
    let answer = asker.ask(caller, &Call::get(&repo, LIST_TIMEOUT), &doing)?;
    let default_branch = answer["default_branch"]
        .as_str()
        .filter(|branch| !branch.is_empty())
        .ok_or_else(|| ForgeError::new(format!("{doing}: GitHub named no default branch")))?
        .to_owned();
    let is_admin = answer["permissions"]["admin"].as_bool() == Some(true);

    let mut rulesets = Vec::new();
    let mut sign_in_can_bypass = None;
    for id in ruleset_ids(asker, caller, &repo, path)? {
        let api = format!("{repo}/rulesets/{id}?includes_parents=true");
        let doing = format!("reading ruleset {id} of {path}");
        let detail = asker.ask(caller, &Call::get(&api, LIST_TIMEOUT), &doing)?;
        let Some((ruleset, can_bypass)) = ruleset_of(&detail, who, who_id)
            .map_err(|why| ForgeError::new(format!("{doing}: {why}")))?
        else {
            continue;
        };
        if ruleset.restricts_updates
            && ruleset.enforcement == Enforcement::Active
            && let Some(can) = can_bypass
        {
            sign_in_can_bypass = Some(sign_in_can_bypass == Some(true) || can);
        }
        rulesets.push(ruleset);
    }

    let mut classic = Vec::new();
    for branch in std::iter::once(&default_branch).chain(publishing) {
        let api = format!("{repo}/branches/{}/protection", quote(branch));
        let doing = format!("reading the branch protection of {branch} in {path}");
        if let Some(answer) = asker.found(caller, &api, &doing, branch_not_protected)? {
            let bypass = classic_bypass(&answer, who, is_admin)
                .map_err(|why| ForgeError::new(format!("{doing}: {why}")))?;
            classic.push(ClassicProtection {
                branch: branch.clone(),
                bypass,
            });
        }
    }

    Ok(Protection {
        default_branch,
        publishing_branches: publishing.to_vec(),
        rulesets,
        classic,
        sign_in_can_bypass,
    })
}

/// The id of every ruleset that applies to the repo, its organization's included. A list that
/// fills every page read is unreadable rather than cut short.
fn ruleset_ids(
    asker: &Asker,
    caller: &Caller,
    repo: &str,
    path: &str,
) -> Result<Vec<u64>, ForgeError> {
    let doing = format!("reading the rulesets of {path}");
    let mut ids = Vec::new();
    for page in 1..=RULESET_PAGES {
        let api = format!(
            "{repo}/rulesets?includes_parents=true&per_page={RULESETS_PER_PAGE}&page={page}"
        );
        let listed = asker.ask(caller, &Call::get(&api, LIST_TIMEOUT), &doing)?;
        let listed = listed
            .as_array()
            .ok_or_else(|| ForgeError::new(format!("{doing}: GitHub answered no list")))?;
        for entry in listed {
            ids.push(entry["id"].as_u64().ok_or_else(|| {
                ForgeError::new(format!("{doing}: GitHub listed a ruleset with no id"))
            })?);
        }
        if listed.len() < RULESETS_PER_PAGE {
            return Ok(ids);
        }
    }
    Err(ForgeError::new(format!(
        "{doing}: more than {} rulesets, more than GitHub allows",
        RULESETS_PER_PAGE * RULESET_PAGES
    )))
}

/// One ruleset's detail as a [`Ruleset`], with GitHub's own answer to whether the sign-in can
/// bypass it (`current_user_can_bypass` other than `never`), where it gave one. `None` for a
/// ruleset that targets no ref (a push or repository ruleset), which locks no ref.
fn ruleset_of(
    detail: &Value,
    who: &SignIn,
    who_id: u64,
) -> Result<Option<(Ruleset, Option<bool>)>, String> {
    let name = text(detail, "name")?.to_owned();
    let target = match text(detail, "target")? {
        "branch" => Target::Branch,
        "tag" => Target::Tag,
        "push" | "repository" => return Ok(None),
        other => {
            return Err(format!(
                "ruleset {name} has a target purlis does not know: {other}"
            ));
        }
    };
    let level = match text(detail, "source_type")? {
        "Repository" => Level::Repository,
        "Organization" => Level::Organization,
        other => {
            return Err(format!(
                "ruleset {name} is set at a level purlis does not know: {other}"
            ));
        }
    };
    let enforcement = match text(detail, "enforcement")? {
        "active" => Enforcement::Active,
        "evaluate" => Enforcement::Evaluate,
        "disabled" => Enforcement::Disabled,
        other => {
            return Err(format!(
                "ruleset {name} has an enforcement purlis does not know: {other}"
            ));
        }
    };
    let rules = detail["rules"]
        .as_array()
        .ok_or_else(|| format!("ruleset {name} named no rules"))?;
    let restricts_updates = rules
        .iter()
        .any(|rule| rule["type"].as_str() == Some(RESTRICT_UPDATES));
    let ref_name = &detail["conditions"]["ref_name"];
    let include = patterns(&ref_name["include"], &name)?;
    let exclude = patterns(&ref_name["exclude"], &name)?;
    let bypass = match &detail["bypass_actors"] {
        Value::Null => None,
        Value::Array(actors) => Some(
            actors
                .iter()
                .map(|actor| bypass_of(actor, who, who_id, &name))
                .collect::<Result<Vec<_>, _>>()?,
        ),
        _ => return Err(format!("ruleset {name}'s bypass list is no list")),
    };
    let can_bypass = match &detail["current_user_can_bypass"] {
        Value::Null => None,
        Value::String(word) => match word.as_str() {
            "never" => Some(false),
            "always" | "pull_requests_only" | "exempt" => Some(true),
            other => {
                return Err(format!(
                    "ruleset {name} says the sign-in can bypass it in a way purlis does not \
                     know: {other}"
                ));
            }
        },
        _ => {
            return Err(format!(
                "ruleset {name}'s current_user_can_bypass is no word"
            ));
        }
    };
    Ok(Some((
        Ruleset {
            name,
            level,
            target,
            enforcement,
            restricts_updates,
            include,
            exclude,
            bypass,
        },
        can_bypass,
    )))
}

/// A ref pattern list: none is an empty list, which targets nothing.
fn patterns(list: &Value, ruleset: &str) -> Result<Vec<String>, String> {
    match list {
        Value::Null => Ok(Vec::new()),
        Value::Array(items) => items
            .iter()
            .map(|item| {
                item.as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| format!("ruleset {ruleset} has a ref pattern that is no text"))
            })
            .collect(),
        _ => Err(format!("ruleset {ruleset}'s ref patterns are no list")),
    }
}

/// One entry of a ruleset's bypass list. GitHub names an actor by its id: a user is named by
/// login only where it is the sign-in, and anyone else by kind and id (`user 42`, `team 7`,
/// `app 15368`, `role 5`), which no login can equal.
fn bypass_of(entry: &Value, who: &SignIn, who_id: u64, ruleset: &str) -> Result<Bypass, String> {
    let id = entry["actor_id"].as_u64();
    let with_id = |kind: &str| {
        id.map(|id| format!("{kind} {id}"))
            .ok_or_else(|| format!("ruleset {ruleset} names a {kind} bypass actor with no id"))
    };
    let actor = match text(entry, "actor_type")? {
        "User" if id == Some(who_id) => Actor::User(who.login.clone()),
        "User" => Actor::User(with_id("user")?),
        "Team" => Actor::Team(with_id("team")?),
        "Integration" => Actor::Integration(with_id("app")?),
        "RepositoryRole" => Actor::RepositoryRole(with_id("role")?),
        "DeployKey" => Actor::DeployKey,
        "OrganizationAdmin" => Actor::OrganizationAdmin,
        other => {
            return Err(format!(
                "ruleset {ruleset} names a bypass actor purlis does not know: {other}"
            ));
        }
    };
    let mode = match text(entry, "bypass_mode")? {
        "always" => BypassMode::Always,
        "pull_request" => BypassMode::PullRequest,
        "exempt" => BypassMode::Exempt,
        other => {
            return Err(format!(
                "ruleset {ruleset} names a bypass mode purlis does not know: {other}"
            ));
        }
    };
    Ok(Bypass { actor, mode })
}

/// Who a branch's classic protection lets past it: its pull request bypass allowances, the
/// actors its push restrictions allow, and the repository's admins where it is not enforced for
/// them (the sign-in among them where it is one).
fn classic_bypass(protection: &Value, who: &SignIn, is_admin: bool) -> Result<Vec<Actor>, String> {
    let mut bypass = Vec::new();
    for allowed in [
        &protection["required_pull_request_reviews"]["bypass_pull_request_allowances"],
        &protection["restrictions"],
    ] {
        if allowed.is_null() {
            continue;
        }
        for (list, key, actor) in [
            ("users", "login", Actor::User as fn(String) -> Actor),
            ("teams", "slug", Actor::Team),
            ("apps", "slug", Actor::Integration),
        ] {
            for entry in allowed[list]
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or_default()
            {
                let name = entry[key]
                    .as_str()
                    .filter(|name| !name.is_empty())
                    .ok_or_else(|| format!("an allowed entry of {list} names no {key}"))?;
                bypass.push(actor(name.to_owned()));
            }
        }
    }
    match protection["enforce_admins"]["enabled"].as_bool() {
        Some(true) => {}
        Some(false) => {
            bypass.push(Actor::RepositoryRole("admin".to_owned()));
            if is_admin {
                bypass.push(Actor::User(who.login.clone()));
            }
        }
        None => return Err("it does not say whether it is enforced for admins".to_owned()),
    }
    Ok(bypass)
}

fn text<'a>(value: &'a Value, key: &str) -> Result<&'a str, String> {
    value[key]
        .as_str()
        .ok_or_else(|| format!("GitHub named no {key}"))
}
