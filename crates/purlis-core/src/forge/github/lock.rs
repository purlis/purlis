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
//! a lock read from a guess could read locked where the forge is not. So does a list of
//! allowed actors in classic protection that GitHub did not answer as a list.
//!
//! **A bypass list is trusted only where the sign-in can edit the ruleset.** GitHub shows the
//! list only to who can, and may answer an empty one to anyone else. A repository's ruleset read
//! by no admin of the repo, and an organization's ruleset whose list is empty, are `None`, which
//! the lock reads as its own gap (an organization's) or as cannot read (a repository's).
//!
//! **A deploy key bypass names every deploy key of the repo**, so it is read as the sorted ids
//! of the repo's keys that can write ([`Actor::EveryDeployKey`], #9449): a key added after the
//! person accepted the gap opens it again. The keys are read only where a shown bypass list
//! names them, and a list of them that cannot be read makes the lock cannot read.
//!
//! **What restricts a ref** is G5's to say ([`RefRules`]): this reader records which of the
//! creation, update and deletion rules a ruleset holds.

use serde_json::Value;

use super::super::backend::{Asker, Caller};
use super::super::lock::{
    Actor, Bypass, BypassMode, ClassicBypass, ClassicList, ClassicProtection, Enforcement, Facts,
    Level, Named, Protection, RefRules, Ruleset, RulesetId, SignIn, Target,
};
use super::super::transport::Call;
use super::super::{ForgeError, LIST_TIMEOUT, quote};
use super::{branch_not_protected, owner_name};

/// Rulesets listed a page at a time; GitHub allows 75 per repository and 75 per organization.
const RULESETS_PER_PAGE: usize = 100;

/// Pages of rulesets read before the list counts as unreadable: more than GitHub allows.
const RULESET_PAGES: usize = 3;

/// Deploy keys listed a page at a time.
const KEYS_PER_PAGE: usize = 100;

/// Pages of deploy keys read before the list counts as unreadable.
const KEY_PAGES: usize = 10;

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
    let repo_id = answer["id"]
        .as_u64()
        .ok_or_else(|| ForgeError::new(format!("{doing}: GitHub named no repository id")))?;
    let is_admin = answer["permissions"]["admin"].as_bool() == Some(true);

    let mut rulesets = Vec::new();
    let mut sign_in_can_bypass = None;
    let mut keys_read: Option<Vec<u64>> = None;
    let mut write_keys = || -> Result<Vec<u64>, String> {
        if let Some(keys) = &keys_read {
            return Ok(keys.clone());
        }
        let keys = write_deploy_keys(asker, caller, &repo, path).map_err(|e| e.to_string())?;
        keys_read = Some(keys.clone());
        Ok(keys)
    };
    for id in ruleset_ids(asker, caller, &repo, path)? {
        let api = format!("{repo}/rulesets/{id}?includes_parents=true");
        let doing = format!("reading ruleset {id} of {path}");
        let detail = asker.ask(caller, &Call::get(&api, LIST_TIMEOUT), &doing)?;
        let Some((ruleset, can_bypass)) =
            ruleset_of(&detail, who, who_id, is_admin, &mut write_keys)
                .map_err(|why| ForgeError::new(format!("{doing}: {why}")))?
        else {
            continue;
        };
        if ruleset.rules.restricts_some_ref(ruleset.target)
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
            let bypass = classic_bypass(&answer, who, who_id, is_admin)
                .map_err(|why| ForgeError::new(format!("{doing}: {why}")))?;
            classic.push(ClassicProtection {
                branch: branch.clone(),
                bypass,
            });
        }
    }

    Ok(Protection {
        repo_id,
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

/// **The sorted ids of the repo's deploy keys that can write** (`read_only` false). A list that
/// fills every page read is unreadable rather than cut short, and a key that does not say
/// whether it is read only is read as one that can write.
fn write_deploy_keys(
    asker: &Asker,
    caller: &Caller,
    repo: &str,
    path: &str,
) -> Result<Vec<u64>, ForgeError> {
    let doing = format!("reading the deploy keys of {path}");
    let mut ids = Vec::new();
    for page in 1..=KEY_PAGES {
        let api = format!("{repo}/keys?per_page={KEYS_PER_PAGE}&page={page}");
        let listed = asker.ask(caller, &Call::get(&api, LIST_TIMEOUT), &doing)?;
        let listed = listed
            .as_array()
            .ok_or_else(|| ForgeError::new(format!("{doing}: GitHub answered no list")))?;
        for key in listed {
            let id = key["id"].as_u64().ok_or_else(|| {
                ForgeError::new(format!("{doing}: GitHub listed a deploy key with no id"))
            })?;
            if key["read_only"].as_bool() != Some(true) {
                ids.push(id);
            }
        }
        if listed.len() < KEYS_PER_PAGE {
            ids.sort_unstable();
            ids.dedup();
            return Ok(ids);
        }
    }
    Err(ForgeError::new(format!(
        "{doing}: more than {} deploy keys",
        KEYS_PER_PAGE * KEY_PAGES
    )))
}

/// One ruleset's detail as a [`Ruleset`], with GitHub's own answer to whether the sign-in can
/// bypass it (`current_user_can_bypass` other than `never`), where it gave one. `None` for a
/// ruleset that targets no ref (a push or repository ruleset), which locks no ref. `is_admin`
/// says whether the sign-in is an admin of the repo, and so can edit its rulesets. `write_keys`
/// reads the repo's deploy keys that can write, asked only where a shown list names them.
fn ruleset_of(
    detail: &Value,
    who: &SignIn,
    who_id: u64,
    is_admin: bool,
    write_keys: &mut dyn FnMut() -> Result<Vec<u64>, String>,
) -> Result<Option<(Ruleset, Option<bool>)>, String> {
    let name = text(detail, "name")?.to_owned();
    let id = detail["id"]
        .as_u64()
        .ok_or_else(|| format!("ruleset {name} has no id"))?;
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
        // `Enterprise` among them: G5's facts have no level for it, and a list it hides would
        // need a gap of its own (`OrganizationRulesetUnread` names an organization's ruleset).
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
    let has = |kind: &str| rules.iter().any(|rule| rule["type"].as_str() == Some(kind));
    let rules = RefRules {
        creation: has("creation"),
        update: has("update"),
        deletion: has("deletion"),
    };
    let ref_name = &detail["conditions"]["ref_name"];
    let include = patterns(&ref_name["include"], &name)?;
    let exclude = patterns(&ref_name["exclude"], &name)?;
    // GitHub shows a bypass list only to who can edit the ruleset, and to anyone else it may
    // answer an empty one. A list is taken as shown only where the sign-in can edit it: a
    // repository's ruleset when it is an admin of the repo; an organization's, whose editors the
    // repo's answer does not name, only when the list names someone. Every entry is read either
    // way, so a word purlis does not know is never passed over; the deploy keys only for a
    // shown one.
    let bypass = match &detail["bypass_actors"] {
        Value::Null => None,
        Value::Array(actors) => {
            let shown = match level {
                Level::Repository => is_admin,
                Level::Organization => !actors.is_empty(),
            };
            let mut no_keys = || Ok(Vec::new());
            let keys: &mut dyn FnMut() -> Result<Vec<u64>, String> =
                if shown { write_keys } else { &mut no_keys };
            let read = actors
                .iter()
                .map(|actor| bypass_of(actor, who, who_id, &name, keys))
                .collect::<Result<Vec<_>, _>>()?;
            shown.then_some(read)
        }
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
            id: RulesetId::Id(id),
            name,
            level,
            target,
            enforcement,
            rules,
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

/// One entry of a ruleset's bypass list. GitHub names an actor by its id: a user is shown by
/// login only where it is the sign-in, and anyone else by kind and id (`user 42`, `role 5`),
/// which no login can equal; a team or an app by its id, shown as `team 7` or `app 15368`, since
/// the list gives no name; a deploy key entry, which names every deploy key of the repo, by
/// the ids of those that can write ([`Actor::EveryDeployKey`]).
fn bypass_of(
    entry: &Value,
    who: &SignIn,
    who_id: u64,
    ruleset: &str,
    write_keys: &mut dyn FnMut() -> Result<Vec<u64>, String>,
) -> Result<Bypass, String> {
    let id = entry["actor_id"].as_u64();
    let id_of = |kind: &str| {
        id.ok_or_else(|| format!("ruleset {ruleset} names a {kind} bypass actor with no id"))
    };
    let with_id = |kind: &str| id_of(kind).map(|id| format!("{kind} {id}"));
    let named = |kind: &str| {
        id_of(kind).map(|id| Named {
            id,
            name: format!("{kind} {id}"),
        })
    };
    let actor = match text(entry, "actor_type")? {
        "User" if id == Some(who_id) => Actor::User(Named {
            id: who_id,
            name: who.login.clone(),
        }),
        "User" => Actor::User(named("user")?),
        "Team" => Actor::Team(named("team")?),
        "Integration" => Actor::Integration(named("app")?),
        "RepositoryRole" => Actor::RepositoryRole(with_id("role")?),
        "DeployKey" => Actor::EveryDeployKey(write_keys()?),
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
/// them (the sign-in among them where it is one), each with the list that names it. Each is
/// named by GitHub's id, as a ruleset's bypass list names it, with its login or slug for
/// showing.
fn classic_bypass(
    protection: &Value,
    who: &SignIn,
    who_id: u64,
    is_admin: bool,
) -> Result<Vec<ClassicBypass>, String> {
    let mut bypass = Vec::new();
    for (allowed, by) in [
        (
            &protection["required_pull_request_reviews"]["bypass_pull_request_allowances"],
            ClassicList::PullRequestAllowance,
        ),
        (&protection["restrictions"], ClassicList::PushRestriction),
    ] {
        if allowed.is_null() {
            continue;
        }
        for (list, key) in [("users", "login"), ("teams", "slug"), ("apps", "slug")] {
            let entries = allowed[list]
                .as_array()
                .ok_or_else(|| format!("it names no list of {list}"))?;
            for entry in entries {
                let name = entry[key]
                    .as_str()
                    .filter(|name| !name.is_empty())
                    .ok_or_else(|| format!("an allowed entry of {list} names no {key}"))?;
                let id = entry["id"]
                    .as_u64()
                    .ok_or_else(|| format!("an allowed entry of {list} names no id"))?;
                let named = Named {
                    id,
                    name: name.to_owned(),
                };
                let actor = match list {
                    "users" if id == who_id => Actor::User(Named {
                        id,
                        name: who.login.clone(),
                    }),
                    "users" => Actor::User(named),
                    "teams" => Actor::Team(named),
                    _ => Actor::Integration(named),
                };
                bypass.push(ClassicBypass { list: by, actor });
            }
        }
    }
    match protection["enforce_admins"]["enabled"].as_bool() {
        Some(true) => {}
        Some(false) => {
            let admins = |actor| ClassicBypass {
                list: ClassicList::AdminsNotEnforced,
                actor,
            };
            bypass.push(admins(Actor::RepositoryRole("admin".to_owned())));
            if is_admin {
                bypass.push(admins(Actor::User(Named {
                    id: who_id,
                    name: who.login.clone(),
                })));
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn who() -> SignIn {
        SignIn {
            login: "octo-person".to_owned(),
        }
    }

    /// A branch ruleset set at `level`, with `bypass_actors` as GitHub showed it.
    fn detail(level: &str, bypass_actors: Value) -> Value {
        json!({
            "id": 101,
            "name": "ruleset 101",
            "target": "branch",
            "source_type": level,
            "enforcement": "active",
            "conditions": {"ref_name": {"include": ["~DEFAULT_BRANCH"], "exclude": []}},
            "rules": [{"type": "update"}, {"type": "deletion"}],
            "bypass_actors": bypass_actors,
            "current_user_can_bypass": "never",
        })
    }

    fn bypass_read(level: &str, bypass_actors: Value, is_admin: bool) -> Option<Vec<Bypass>> {
        let (ruleset, _) = ruleset_of(
            &detail(level, bypass_actors),
            &who(),
            1000001,
            is_admin,
            &mut || Ok(vec![11, 12]),
        )
        .unwrap()
        .unwrap();
        ruleset.bypass
    }

    /// #9449: a deploy key entry is read as the repo's write keys, which are asked for only
    /// where the list is shown.
    #[test]
    fn a_deploy_key_entry_reads_the_write_keys_and_only_for_a_shown_list() {
        let actors =
            json!([{"actor_id": null, "actor_type": "DeployKey", "bypass_mode": "always"}]);
        assert_eq!(
            bypass_read("Repository", actors.clone(), true),
            Some(vec![Bypass {
                actor: Actor::EveryDeployKey(vec![11, 12]),
                mode: BypassMode::Always,
            }])
        );
        let (ruleset, _) = ruleset_of(
            &detail("Repository", actors),
            &who(),
            1000001,
            false,
            &mut || panic!("the keys are not asked for a list not shown"),
        )
        .unwrap()
        .unwrap();
        assert_eq!(ruleset.bypass, None);
    }

    /// GitHub shows a repository ruleset's bypass list only to who can edit it: to anyone else
    /// an empty list may be one hidden.
    #[test]
    fn an_empty_bypass_list_of_a_repository_ruleset_read_by_no_admin_reads_as_not_shown() {
        assert_eq!(bypass_read("Repository", json!([]), false), None);
    }

    #[test]
    fn a_bypass_list_of_a_repository_ruleset_read_by_no_admin_reads_as_not_shown() {
        let actors = json!([{"actor_id": 7, "actor_type": "Team", "bypass_mode": "always"}]);
        assert_eq!(bypass_read("Repository", actors, false), None);
    }

    #[test]
    fn an_empty_bypass_list_of_a_repository_ruleset_read_by_an_admin_reads_as_no_one() {
        assert_eq!(bypass_read("Repository", json!([]), true), Some(Vec::new()));
    }

    /// Who may edit an organization's ruleset, the repo's answer does not tell.
    #[test]
    fn an_empty_bypass_list_of_an_organization_ruleset_reads_as_not_shown_even_to_an_admin() {
        assert_eq!(bypass_read("Organization", json!([]), true), None);
    }

    #[test]
    fn a_bypass_list_of_an_organization_ruleset_that_names_someone_is_read() {
        let actors = json!([{"actor_id": 7, "actor_type": "Team", "bypass_mode": "always"}]);
        assert_eq!(
            bypass_read("Organization", actors, true),
            Some(vec![Bypass {
                actor: Actor::Team(Named {
                    id: 7,
                    name: "team 7".to_owned(),
                }),
                mode: BypassMode::Always,
            }])
        );
    }
}
