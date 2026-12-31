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
//! person accepted the gap opens it again. The keys are read only where the lock raises a gap
//! of the entry: a shown bypass list of a ruleset that covers a ref the lock covers
//! ([`lock::bypass_read`]). There, a list of them that cannot be read makes the lock cannot
//! read, and the reason names who can read them. Elsewhere the entry carries no ids, and no gap
//! shows it.
//!
//! **What restricts a ref** is G5's to say ([`RefRules`]): this reader records which of the
//! creation, update and deletion rules a ruleset holds.

use serde_json::Value;

use super::super::backend::{Asker, Caller};
use super::super::lock::{
    self, Actor, Bypass, BypassMode, ClassicBypass, ClassicList, ClassicProtection, Enforcement,
    Facts, Level, Named, Protection, RefRules, Ruleset, RulesetId, SignIn, Target,
};
use super::super::transport::Call;
use super::super::{ForgeError, LIST_TIMEOUT, quote};
use super::{branch_not_protected, owner_name};

/// Rulesets listed a page at a time; GitHub allows 75 per repository and 75 per organization.
const RULESETS_PER_PAGE: usize = 100;

/// Pages of rulesets read before the list counts as unreadable: more than GitHub allows.
const RULESET_PAGES: usize = 3;

/// Ruleset details read at once (#11078): a repo with many is read in a fraction of the time, and
/// GitHub, which slows a sign-in that asks for much at once, is asked for few.
const RULESETS_AT_ONCE: usize = 4;

/// Deploy keys listed a page at a time.
const KEYS_PER_PAGE: usize = 100;

/// Pages of deploy keys read before the list counts as unreadable.
const KEY_PAGES: usize = 10;

/// **What a read of the lock found of the checks one branch requires** (#10800), in GitHub's
/// words: the lock and the required checks are then two readings of one answer.
#[derive(Debug, Default)]
pub(super) struct Requiring {
    /// The rules of every ruleset that applies to the branch. `None` where not every ruleset was
    /// read, or one that requires checks targets branches by a pattern purlis does not read.
    pub(super) rules: Option<Vec<Value>>,
    /// The branch's classic protection, which may be none. `None` where it was not read.
    pub(super) classic: Option<Option<Value>>,
}

/// **The lock facts of `repo`** (`owner/name`), as `caller`'s sign-in reads them. `publishing`
/// names the branches that publish, which the lock must cover beside the default branch.
pub(in crate::forge) fn facts(
    asker: &Asker,
    caller: &Caller,
    repo: &str,
    publishing: &[String],
) -> Facts {
    read(asker, caller, repo, publishing, &mut Requiring::default())
}

/// [`facts`] with `branch` as the one that publishes, and what the same answers say of the checks
/// it requires.
pub(super) fn facts_and_requiring(
    asker: &Asker,
    caller: &Caller,
    repo: &str,
    branch: &str,
) -> (Facts, Requiring) {
    let mut requiring = Requiring::default();
    let facts = read(asker, caller, repo, &[branch.to_owned()], &mut requiring);
    (facts, requiring)
}

/// [`facts`], with what it finds of the checks the first of `publishing` requires in `requiring`.
fn read(
    asker: &Asker,
    caller: &Caller,
    repo: &str,
    publishing: &[String],
    requiring: &mut Requiring,
) -> Facts {
    let (who_acts, read) = match who(asker, caller) {
        Ok(sign_in) => {
            let read = protection(asker, caller, repo, publishing, &sign_in, requiring);
            (sign_in, read)
        }
        Err(e) => (
            SignIn {
                login: String::new(),
                id: 0,
            },
            Err(e),
        ),
    };
    Facts {
        repo: repo.to_owned(),
        who_acts,
        passing: read.as_ref().is_err_and(ForgeError::passing),
        read: read.map_err(|e| e.to_string()),
    }
}

/// The sign-in's login and its numeric id, which a bypass list names it by.
fn who(asker: &Asker, caller: &Caller) -> Result<SignIn, ForgeError> {
    let doing = "reading who the sign-in is";
    let user = asker.ask(caller, &Call::get("user", LIST_TIMEOUT), doing)?;
    let login = user["login"]
        .as_str()
        .filter(|login| !login.is_empty())
        .ok_or_else(|| ForgeError::new(format!("{doing}: GitHub named no login")))?;
    let id = user["id"]
        .as_u64()
        .ok_or_else(|| ForgeError::new(format!("{doing}: GitHub named no id")))?;
    Ok(SignIn {
        login: login.to_owned(),
        id,
    })
}

fn protection(
    asker: &Asker,
    caller: &Caller,
    path: &str,
    publishing: &[String],
    who: &SignIn,
    requiring: &mut Requiring,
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
    let mut checks_bypassed: Vec<String> = Vec::new();
    let mut checks_bypass_unsaid: Vec<String> = Vec::new();
    let mut rules = Some(Vec::new());
    let known = |detail: &Value| ruleset_of(detail, who, is_admin);
    for read in ruleset_details(asker, caller, &repo, path, &known)? {
        let (detail, ruleset) = read?;
        let Some((ruleset, can_bypass)) = ruleset else {
            continue;
        };
        if ruleset.rules.restricts_some_ref(ruleset.target)
            && ruleset.enforcement == Enforcement::Active
            && let Some(can) = can_bypass
        {
            sign_in_can_bypass = Some(sign_in_can_bypass == Some(true) || can);
        }
        let said = match can_bypass {
            Some(true) => Some(&mut checks_bypassed),
            None => Some(&mut checks_bypass_unsaid),
            Some(false) => None,
        };
        if let Some(said) = said {
            for branch in std::iter::once(&default_branch).chain(publishing) {
                if requires_checks_on(&detail, &ruleset, branch, &default_branch)
                    && !said.contains(branch)
                {
                    said.push(branch.clone());
                }
            }
        }
        if let Some(branch) = publishing.first()
            && let Some(of_ruleset) = required_checks_rules(&detail)
        {
            match lock::known_to_apply(&ruleset, branch, &default_branch) {
                Some(true) => rules
                    .iter_mut()
                    .for_each(|r| r.extend_from_slice(&of_ruleset)),
                Some(false) => {}
                None => rules = None,
            }
        }
        rulesets.push(ruleset);
    }
    requiring.rules = rules;
    let mut protection = Protection {
        repo_id,
        default_branch,
        publishing_branches: publishing.to_vec(),
        rulesets,
        classic: Vec::new(),
        sign_in_can_bypass,
        checks_bypassed,
        checks_bypass_unsaid,
        // GitHub's CI route is not read yet: the lock says nothing of it here.
        ci: None,
        roles_only: false,
        unread_group_rules: None,
        nested_tags_unconfirmed: false,
    };
    with_write_keys(&mut protection, || {
        write_deploy_keys(asker, caller, &repo, path).map_err(|e| {
            let said = format!(
                "{e}. A ruleset that covers a protected ref lets every deploy key of the repo \
                 bypass it, and only an admin of the repo, or a fine-grained token with read \
                 access to its administration, can list the keys"
            );
            e.reworded(said)
        })
    })?;

    let default_branch = protection.default_branch.clone();
    let mut classic = Vec::new();
    let others = publishing
        .iter()
        .filter(|branch| **branch != default_branch);
    for branch in std::iter::once(&default_branch).chain(others) {
        let api = format!("{repo}/branches/{}/protection", quote(branch));
        let doing = format!("reading the branch protection of {branch} in {path}");
        let answer = asker.found(caller, &api, &doing, branch_not_protected)?;
        if publishing.first() == Some(branch) {
            requiring.classic = Some(answer.clone());
        }
        if let Some(answer) = answer {
            let bypass = classic_bypass(&answer, who, is_admin)
                .map_err(|why| ForgeError::new(format!("{doing}: {why}")))?;
            classic.push(ClassicProtection {
                branch: branch.clone(),
                bypass,
            });
        }
    }

    protection.classic = classic;
    Ok(protection)
}

/// **Gives each deploy key entry the lock reads the repo's write keys** (#9449), read with `keys`
/// once, and only where a ruleset whose bypass list the lock reads ([`lock::bypass_read`]) has
/// one: a list of keys that cannot be read matters only there. Every other deploy key entry
/// keeps no ids, and raises no gap.
fn with_write_keys<E>(
    protection: &mut Protection,
    keys: impl FnOnce() -> Result<Vec<u64>, E>,
) -> Result<(), E> {
    let read = lock::bypass_read(protection);
    let names_keys = |ruleset: &Ruleset| {
        ruleset
            .bypass
            .iter()
            .flatten()
            .any(|entry| matches!(entry.actor, Actor::EveryDeployKey(_)))
    };
    if !protection
        .rulesets
        .iter()
        .zip(&read)
        .any(|(ruleset, read)| *read && names_keys(ruleset))
    {
        return Ok(());
    }
    let keys = keys()?;
    for (ruleset, read) in protection.rulesets.iter_mut().zip(read) {
        if read {
            for entry in ruleset.bypass.iter_mut().flatten() {
                if let Actor::EveryDeployKey(ids) = &mut entry.actor {
                    ids.clone_from(&keys);
                }
            }
        }
    }
    Ok(())
}

/// A ruleset as [`ruleset_of`] reads its detail.
type Known = Option<(Ruleset, Option<bool>)>;

/// A ruleset's detail and what purlis reads in it, or why it was not read.
type RulesetRead = Result<(Value, Known), ForgeError>;

/// **Every ruleset that applies to the repo, read by `known`, in the order GitHub lists them**
/// (#11078): [`RULESETS_AT_ONCE`] are asked for side by side, and the next ones once those are in.
/// After one that GitHub did not give, or whose words purlis does not know, no later ones are asked
/// for (#11125); those beside it were asked for already. Each says for itself how its read went, so
/// the lock is unread for the first in that order that cannot be read.
fn ruleset_details(
    asker: &Asker,
    caller: &Caller,
    repo: &str,
    path: &str,
    known: &(dyn Fn(&Value) -> Result<Known, String> + Sync),
) -> Result<Vec<RulesetRead>, ForgeError> {
    let detail = |id: u64| {
        let api = format!("{repo}/rulesets/{id}?includes_parents=true");
        let doing = format!("reading ruleset {id} of {path}");
        let detail = asker.ask(caller, &Call::get(&api, LIST_TIMEOUT), &doing)?;
        let ruleset = known(&detail).map_err(|why| ForgeError::new(format!("{doing}: {why}")))?;
        Ok((detail, ruleset))
    };
    // What each thread starts counts where this one does (#7892).
    let counting = crate::forklock::counting::carried();
    let mut details = Vec::new();
    for together in ruleset_ids(asker, caller, repo, path)?.chunks(RULESETS_AT_ONCE) {
        let read = side_by_side(together, std::thread::Builder::new, |id| {
            counting.within(|| detail(*id))
        });
        let unread = read.iter().any(Result::is_err);
        details.extend(read);
        if unread {
            break;
        }
    }
    Ok(details)
}

/// `read` of each of `items`, side by side on threads `thread` makes, in the order of `items`. One
/// alone is read on this thread. **One whose thread cannot be started is not read** (#11125), in a
/// way that may pass by itself, as a merge ask's read that cannot start reads as late.
fn side_by_side<I: Sync, T: Send>(
    items: &[I],
    thread: impl Fn() -> std::thread::Builder,
    read: impl Fn(&I) -> Result<T, ForgeError> + Sync,
) -> Vec<Result<T, ForgeError>> {
    if let [alone] = items {
        return vec![read(alone)];
    }
    let read = &read;
    std::thread::scope(|scope| {
        let reading: Vec<_> = items
            .iter()
            .map(|item| {
                thread()
                    .spawn_scoped(scope, move || read(item))
                    .map_err(|why| {
                        tracing::warn!("purlis: a read of a ruleset could not start: {why}");
                        let said = format!("purlis could not start the read of a ruleset: {why}");
                        ForgeError::of(crate::forge::Failure::Transport, said)
                    })
            })
            .collect();
        reading
            .into_iter()
            .map(|thread| {
                thread?
                    .join()
                    .unwrap_or_else(|panicked| std::panic::resume_unwind(panicked))
            })
            .collect()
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
/// says whether the sign-in is an admin of the repo, and so can edit its rulesets. A deploy key
/// entry carries no ids yet: [`with_write_keys`] gives them where the lock reads the list.
fn ruleset_of(
    detail: &Value,
    who: &SignIn,
    is_admin: bool,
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
    // way, so a word purlis does not know is never passed over.
    let bypass = match &detail["bypass_actors"] {
        Value::Null => None,
        Value::Array(actors) => {
            let shown = match level {
                Level::Repository => is_admin,
                Level::Organization => !actors.is_empty(),
            };
            let read = actors
                .iter()
                .map(|actor| bypass_of(actor, who, &name))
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

/// Whether `ruleset`, read from `detail`, requires checks of a request into `branch`.
fn requires_checks_on(
    detail: &Value,
    ruleset: &Ruleset,
    branch: &str,
    default_branch: &str,
) -> bool {
    required_checks_rules(detail).is_some() && lock::applies_to(ruleset, branch, default_branch)
}

/// The rules of a ruleset's `detail` that require checks, or `None` where it has none.
fn required_checks_rules(detail: &Value) -> Option<Vec<Value>> {
    let rules: Vec<Value> = detail["rules"]
        .as_array()?
        .iter()
        .filter(|rule| rule["type"].as_str() == Some("required_status_checks"))
        .cloned()
        .collect();
    (!rules.is_empty()).then_some(rules)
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
/// the ids of those that can write ([`Actor::EveryDeployKey`]), given by [`with_write_keys`].
fn bypass_of(entry: &Value, who: &SignIn, ruleset: &str) -> Result<Bypass, String> {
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
        "User" if id == Some(who.id) => Actor::User(Named {
            id: who.id,
            name: who.login.clone(),
        }),
        "User" => Actor::User(named("user")?),
        "Team" => Actor::Team(named("team")?),
        "Integration" => Actor::Integration(named("app")?),
        "RepositoryRole" => Actor::RepositoryRole(with_id("role")?),
        "DeployKey" => Actor::EveryDeployKey(Vec::new()),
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
                    "users" if id == who.id => Actor::User(Named {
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
                    id: who.id,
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
    use std::sync::Arc;

    use serde_json::json;

    use super::*;
    use crate::forge::recorded::Recorded;
    use crate::forge::{Forge, Kind};

    fn who() -> SignIn {
        SignIn {
            login: "octo-person".to_owned(),
            id: 1000001,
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
        let (ruleset, _) = ruleset_of(&detail(level, bypass_actors), &who(), is_admin)
            .unwrap()
            .unwrap();
        ruleset.bypass
    }

    /// The facts of a repo whose one ruleset, `detail` read by an admin, has a deploy key
    /// entry.
    fn with_a_deploy_key_entry(detail: Value) -> Protection {
        let (ruleset, _) = ruleset_of(&detail, &who(), true).unwrap().unwrap();
        Protection {
            repo_id: 2000001,
            default_branch: "main".to_owned(),
            publishing_branches: Vec::new(),
            rulesets: vec![ruleset],
            classic: Vec::new(),
            sign_in_can_bypass: None,
            checks_bypassed: Vec::new(),
            checks_bypass_unsaid: Vec::new(),
            ci: None,
            roles_only: false,
            unread_group_rules: None,
            nested_tags_unconfirmed: false,
        }
    }

    /// #10785: a ruleset that only requires checks locks no ref, so whether the sign-in can bypass
    /// it is read apart: of the branches it applies to, and never of a ruleset with no such rule.
    #[test]
    fn a_ruleset_requires_checks_only_where_it_has_the_rule_and_applies() {
        let on = |rules: Value, branch: &str| {
            let mut detail = detail("Repository", json!([]));
            detail["rules"] = rules;
            let (ruleset, _) = ruleset_of(&detail, &who(), true).unwrap().unwrap();
            requires_checks_on(&detail, &ruleset, branch, "main")
        };
        let checks = || json!([{"type": "required_status_checks", "parameters": {}}]);
        assert!(on(checks(), "main"));
        assert!(!on(checks(), "docs"));
        assert!(!on(
            json!([{"type": "update"}, {"type": "deletion"}]),
            "main"
        ));
    }

    /// The rule that requires `gate`, as a ruleset's detail and a branch's rules both word it.
    fn gate_rule() -> Value {
        json!({"type": "required_status_checks", "parameters":
            {"required_status_checks": [{"context": "gate", "integration_id": 7}]}})
    }

    /// Ruleset 101, which requires `gate` of the branches `include` matches and `exclude` does not.
    fn requires_gate(include: &[&str], exclude: &[&str]) -> Value {
        let mut ruleset = detail("Repository", json!([]));
        ruleset["conditions"]["ref_name"] = json!({"include": include, "exclude": exclude});
        ruleset["rules"] = json!([gate_rule()]);
        ruleset
    }

    /// The checks `release` requires, as one read of its rules gives them, with each path of the
    /// repo asked, in turn: ruleset 101 requires `gate` where `include` matches, and the classic
    /// protection is answered `classic`, a code and a body.
    fn required_of_release(include: &str, classic: (u16, Value)) -> (Vec<String>, Vec<String>) {
        let ruleset = (200, requires_gate(&[include], &[]));
        required_of("release", ruleset, &json!([gate_rule()]), classic)
    }

    /// The checks `branch` requires, as one read of its rules gives them, and which of its two
    /// paths were asked again: the detail of ruleset 101 is answered `ruleset` and the branch's
    /// classic protection `classic`, each a code and a body, and `rules/branches` lists `listed`.
    fn required_of(
        branch: &str,
        ruleset: (u16, Value),
        listed: &Value,
        classic: (u16, Value),
    ) -> (Vec<String>, Vec<String>) {
        use crate::forge::checks::Required;
        let at = quote(branch);
        let protection = format!("repos/acme/api/branches/{at}/protection");
        let rules = format!("repos/acme/api/rules/branches/{at}?per_page=100");
        let shown = format!("repos/acme/api/branches/{at}");
        let answers = [
            ("user", 200, json!({"login": "octo-person", "id": 1000001})),
            (
                "repos/acme/api",
                200,
                json!({"id": 2000001, "default_branch": "main", "permissions": {"admin": true}}),
            ),
            (
                "repos/acme/api/rulesets?includes_parents=true&per_page=100&page=1",
                200,
                json!([{"id": 101}]),
            ),
            (
                "repos/acme/api/rulesets/101?includes_parents=true",
                ruleset.0,
                ruleset.1,
            ),
            (
                "repos/acme/api/branches/main/protection",
                404,
                json!({"message": "Branch not protected", "status": "404"}),
            ),
            (protection.as_str(), classic.0, classic.1),
            (rules.as_str(), 200, listed.clone()),
            (
                shown.as_str(),
                200,
                json!({"protection": {"required_status_checks":
                    {"enforcement_level": "everyone", "checks": [{"context": "web", "app_id": null}]}}}),
            ),
        ];
        let exchanges: Vec<Value> = answers
            .iter()
            .map(|(path, code, out)| {
                let said = out["message"].as_str().unwrap_or_default();
                let err = if *code == 200 {
                    String::new()
                } else {
                    format!("gh: {said} (HTTP {code})")
                };
                json!({"call": {"endpoint": {"rest": {"method": null, "path": path}}, "fields": []},
                       "reply": {"code": i32::from(*code != 200), "out": out.to_string(),
                                 "err": err, "status": code}})
            })
            .collect();
        let text = json!({"source": "GitHub REST API version 2022-11-28, documented shape",
                          "exchanges": exchanges});
        let recorded = Arc::new(Recorded::parse(&text.to_string()).unwrap());
        let read = Forge::default_of(Kind::GitHub)
            .backend_over(recorded.clone())
            .base_rules(&Caller::command(), "acme/api", branch);
        let Ok(Required::Named(named)) = read.required else {
            panic!("{:?}", read.required);
        };
        let unasked = format!("{:?}", recorded.unspent());
        let again = [format!("rules/branches/{at}"), format!("branches/{at}\"")]
            .into_iter()
            .filter(|path| !unasked.contains(path))
            .collect();
        (named.into_iter().map(|one| one.name).collect(), again)
    }

    /// #10800: the required checks come of the lock's own read, and only what that read could not
    /// say is asked for: no rule is missed where the sign-in may not read the classic protection,
    /// or where a ruleset's pattern is one purlis does not read.
    #[test]
    fn the_required_checks_are_the_locks_own_read_and_only_what_it_left_is_asked_again() {
        /// What the ruleset includes, the classic protection's answer, the checks named, and the
        /// paths asked for again.
        type Case<'a> = (&'a str, (u16, Value), &'a [&'a str], &'a [&'a str]);
        let none = || {
            (
                404,
                json!({"message": "Branch not protected", "status": "404"}),
            )
        };
        let requires_web = json!({"enforce_admins": {"enabled": true}, "required_status_checks":
            {"contexts": ["web"], "checks": [{"context": "web", "app_id": null}]}});
        let refused = (
            403,
            json!({"message": "Must have admin rights", "status": "403"}),
        );
        let on_release = "refs/heads/release";
        let cases: [Case<'_>; 5] = [
            (on_release, none(), &["gate"], &[]),
            (on_release, (200, requires_web), &["gate", "web"], &[]),
            ("~DEFAULT_BRANCH", none(), &[], &[]),
            (
                on_release,
                refused,
                &["gate", "web"],
                &["branches/release\""],
            ),
            (
                "refs/heads/[^m]*",
                none(),
                &["gate", "web"],
                &["rules/branches/release", "branches/release\""],
            ),
        ];
        for (include, classic, requires, asked_again) in cases {
            let what = format!("{include}, {}", classic.0);
            let (named, again) = required_of_release(include, classic);
            assert_eq!(named, requires, "{what}");
            assert_eq!(again, asked_again, "{what}");
        }
    }

    /// #11058: the one read decides with purlis's own matcher which rulesets apply to the branch,
    /// where GitHub's `rules/branches` decides it otherwise. It names the checks that answer lists
    /// and asks GitHub for no rule again: for a pattern that excludes the branch and one that
    /// misses it, and for a ruleset that is not active, whose rules GitHub leaves out ("Get rules
    /// for a branch").
    ///
    /// Whether GitHub lists the rule is no recorded answer: a chat's forge route refuses the
    /// rulesets. It is what Ruby 2.6's `File.fnmatch(pattern, ref, File::FNM_PATHNAME)` answered
    /// of each pattern, as the table in [`lock`]'s own tests is. A recording of GitHub's own answer
    /// beside its rulesets is #11079.
    #[test]
    fn the_one_read_names_the_checks_githubs_rules_of_the_branch_list() {
        /// The enforcement, the include and exclude patterns, the branch, and whether GitHub's
        /// rules of the branch list the ruleset's.
        type Case<'a> = (&'a str, &'a [&'a str], &'a [&'a str], &'a str, bool);
        let releases: &[&str] = &["refs/heads/release/*"];
        let cases: [Case<'_>; 12] = [
            ("active", releases, &[], "release/1.0", true),
            ("active", &["~ALL"], releases, "release/1.0", false),
            ("active", &["~ALL"], releases, "release/1.0/fix", true),
            (
                "active",
                &["~ALL"],
                &["refs/heads/release/**/*"],
                "release/1.0/fix",
                false,
            ),
            (
                "active",
                &["refs/heads/**/*"],
                &["refs/heads/release/**"],
                "release/1.0/fix",
                true,
            ),
            (
                "active",
                releases,
                &["refs/heads/release/1.?"],
                "release/1.0",
                false,
            ),
            (
                "active",
                releases,
                &["refs/heads/release/[!1]*"],
                "release/1.0",
                true,
            ),
            (
                "active",
                releases,
                &["refs/heads/Release/*"],
                "release/1.0",
                true,
            ),
            (
                "active",
                releases,
                &["~DEFAULT_BRANCH"],
                "release/1.0",
                true,
            ),
            ("active", &["~DEFAULT_BRANCH"], &[], "release/1.0", false),
            ("evaluate", releases, &[], "release/1.0", false),
            ("disabled", releases, &[], "release/1.0", false),
        ];
        let unprotected = json!({"message": "Branch not protected", "status": "404"});
        let wrong: Vec<String> = cases
            .into_iter()
            .filter_map(|(enforcement, include, exclude, branch, lists)| {
                let mut ruleset = requires_gate(include, exclude);
                ruleset["enforcement"] = json!(enforcement);
                let listed = if lists {
                    json!([gate_rule()])
                } else {
                    json!([])
                };
                let (named, again) =
                    required_of(branch, (200, ruleset), &listed, (404, unprotected.clone()));
                let githubs: &[&str] = if lists { &["gate"] } else { &[] };
                (named != githubs || !again.is_empty()).then(|| {
                    format!(
                        "{enforcement} {include:?} but {exclude:?} on {branch}: GitHub \
                         {githubs:?}, purlis {named:?}, asked again {again:?}"
                    )
                })
            })
            .collect();
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// #11058: a ruleset whose detail GitHub did not give is never read as one that requires
    /// nothing: GitHub is asked which rules the branch has, and what it lists is what is required.
    #[test]
    fn a_ruleset_that_could_not_be_read_leaves_the_required_checks_to_githubs_own_answer() {
        for (code, said) in [(403, "Must have admin rights"), (502, "Server Error")] {
            let (named, again) = required_of(
                "release",
                (code, json!({"message": said, "status": code.to_string()})),
                &json!([gate_rule()]),
                (
                    404,
                    json!({"message": "Branch not protected", "status": "404"}),
                ),
            );
            assert_eq!(named, ["gate", "web"], "{code}");
            assert_eq!(
                again,
                ["rules/branches/release", "branches/release\""],
                "{code}"
            );
        }
    }

    /// The facts [`facts`] reads of a repo whose rulesets are `details`, each as GitHub's "Get a
    /// repository ruleset" answers it, for the default branch `main` and the branch `nightly`.
    fn read_with(details: &[Value]) -> Facts {
        let rest = |path: &str, code: u16, out: &Value| {
            json!({"call": {"endpoint": {"rest": {"method": null, "path": path}}, "fields": []},
                   "reply": {"code": i32::from(code != 200), "out": out.to_string(),
                             "err": if code == 200 { "" } else { "gh: Branch not protected (HTTP 404)" },
                             "status": code}})
        };
        let listed: Vec<Value> = details
            .iter()
            .map(|one| json!({"id": one["id"], "target": one["target"]}))
            .collect();
        let repo = "repos/acme/api";
        let unprotected = json!({"message": "Branch not protected", "status": "404"});
        let mut exchanges = vec![
            rest("user", 200, &json!({"login": "octo-person", "id": 1000001})),
            rest(
                repo,
                200,
                &json!({"id": 2000001, "default_branch": "main", "permissions": {"admin": true}}),
            ),
            rest(
                &format!("{repo}/rulesets?includes_parents=true&per_page=100&page=1"),
                200,
                &json!(listed),
            ),
        ];
        exchanges.extend(details.iter().map(|one| {
            let path = format!("{repo}/rulesets/{}?includes_parents=true", one["id"]);
            rest(&path, 200, one)
        }));
        for branch in ["main", "nightly"] {
            let path = format!("{repo}/branches/{branch}/protection");
            exchanges.push(rest(&path, 404, &unprotected));
        }
        let text = json!({"source": "GitHub REST API version 2022-11-28, documented shape",
                          "exchanges": exchanges});
        let recorded = Arc::new(Recorded::parse(&text.to_string()).unwrap());
        let facts = Forge::default_of(Kind::GitHub)
            .backend_over(recorded.clone())
            .lock_facts(&Caller::command(), "acme/api", &["nightly".to_owned()]);
        assert_eq!(recorded.unspent(), Vec::new(), "recorded and never asked");
        facts
    }

    /// The API's answers to the lock of `acme/api`, whose rulesets are 101 and on: each requires
    /// `ci` of `main`, but those `refused`, and `unknown`, set at a level purlis does not know. It counts the ruleset details
    /// asked for at once: each waits a moment for as many as the reader may ask for.
    struct Together {
        rulesets: u64,
        refused: &'static [u64],
        unknown: Option<u64>,
        /// How many details are being answered now, the most there were, and every one asked for.
        seen: std::sync::Mutex<(usize, usize, Vec<u64>)>,
        came: std::sync::Condvar,
    }

    impl Together {
        fn of(rulesets: u64, refused: &'static [u64], unknown: Option<u64>) -> Arc<Self> {
            Arc::new(Self {
                rulesets,
                refused,
                unknown,
                seen: std::sync::Mutex::default(),
                came: std::sync::Condvar::new(),
            })
        }

        fn detail(&self, id: u64) -> (u16, Value) {
            use std::time::Duration;
            let mut seen = self.seen.lock().unwrap();
            seen.0 += 1;
            seen.1 = seen.1.max(seen.0);
            seen.2.push(id);
            self.came.notify_all();
            let (seen, _) = self
                .came
                .wait_timeout_while(seen, Duration::from_millis(500), |seen| {
                    seen.1 < RULESETS_AT_ONCE
                })
                .unwrap();
            drop(seen);
            // Long enough for one more than the limit to come, were there no limit.
            std::thread::sleep(Duration::from_millis(100));
            self.seen.lock().unwrap().0 -= 1;
            if self.refused.contains(&id) {
                return (403, json!({"message": format!("no to {id}")}));
            }
            let mut detail = checks_ruleset(id, json!("never"));
            if self.unknown == Some(id) {
                detail["source_type"] = json!("Galaxy");
            }
            (200, detail)
        }
    }

    impl crate::forge::transport::Transport for Together {
        fn send(
            &self,
            _forge: &Forge,
            call: &Call,
        ) -> Result<crate::forge::transport::Reply, crate::forge::transport::NoAnswer> {
            let call = serde_json::to_value(call).unwrap();
            let path = call["endpoint"]["rest"]["path"].as_str().unwrap();
            let id = path
                .strip_prefix("repos/acme/api/rulesets/")
                .and_then(|rest| rest.split('?').next()?.parse().ok());
            let (status, out) = match (path, id) {
                (_, Some(id)) => self.detail(id),
                ("user", _) => (200, json!({"login": "octo-person", "id": 1000001})),
                ("repos/acme/api", _) => (
                    200,
                    json!({"id": 2000001, "default_branch": "main",
                           "permissions": {"admin": true}}),
                ),
                (path, _) if path.contains("/rulesets?") => {
                    let ids = 101..101 + self.rulesets;
                    (200, ids.map(|id| json!({"id": id})).collect())
                }
                (path, _) if path.contains("/rules/branches/") => (
                    200,
                    json!([checks_ruleset(101, json!("never"))["rules"][0]]),
                ),
                ("repos/acme/api/branches/main", _) => (200, json!({"name": "main"})),
                _ => (404, json!({"message": "Branch not protected"})),
            };
            let said = out["message"].as_str().unwrap_or_default();
            let reply = json!({"code": i32::from(status != 200), "out": out.to_string(),
                               "err": format!("gh: {said} (HTTP {status})"), "status": status});
            Ok(serde_json::from_value(reply).unwrap())
        }

        fn check_auth(&self, _forge: &Forge) -> Result<(), ForgeError> {
            Ok(())
        }
    }

    /// The rules of `main` in one read, over `forge`.
    fn main_rules(forge: &Arc<Together>) -> crate::forge::backend::BaseRules {
        Forge::default_of(Kind::GitHub)
            .backend_over(forge.clone())
            .base_rules(&Caller::command(), "acme/api", "main")
    }

    /// #11078: the calls that grow with the repo, one per ruleset, are made side by side, never
    /// more than the limit at once, and what they say stays in the order GitHub lists them.
    #[test]
    fn the_rulesets_are_read_side_by_side_and_no_more_than_the_limit_at_once() {
        let forge = Together::of(9, &[], None);
        let read = main_rules(&forge);

        let ids: Vec<RulesetId> = read
            .lock
            .read
            .expect("the lock was read")
            .rulesets
            .into_iter()
            .map(|ruleset| ruleset.id)
            .collect();
        assert_eq!(ids, (101..110).map(RulesetId::Id).collect::<Vec<_>>());
        let seen = forge.seen.lock().unwrap();
        assert_eq!(seen.1, RULESETS_AT_ONCE, "the most asked for at once");
        assert_eq!(seen.2.len(), 9, "each asked for once: {:?}", seen.2);
    }

    /// #11078: a ruleset refused among those read beside it leaves the lock unread, in the words
    /// of the first refused in GitHub's order, asks for none of the later ones, and the required
    /// checks are GitHub's own answer, never none.
    #[test]
    fn a_ruleset_refused_beside_others_leaves_the_lock_unread_and_the_checks_asked_for() {
        use crate::forge::checks::Required;
        let forge = Together::of(9, &[102, 104], None);
        let read = main_rules(&forge);

        let why = read.lock.read.expect_err("a ruleset was refused");
        assert!(why.contains("no to 102"), "{why}");
        let asked = forge.seen.lock().unwrap().2.clone();
        assert!(asked.iter().all(|id| *id <= 104), "{asked:?}");
        let Ok(Required::Named(named)) = read.required else {
            panic!("{:?}", read.required);
        };
        assert_eq!(named.len(), 1, "{named:?}");
    }

    /// #11078: a ruleset purlis cannot read is why the lock is unread, as where each is read in
    /// turn, though the forge did not give a later one read beside it.
    #[test]
    fn a_ruleset_purlis_does_not_know_is_said_before_a_later_one_the_forge_refused() {
        let read = main_rules(&Together::of(2, &[102], Some(101)));

        let why = read.lock.read.expect_err("neither was read");
        assert!(
            why.contains("ruleset 101") && why.contains("Galaxy"),
            "{why}"
        );
    }

    /// #11125: nor are the rulesets after one purlis does not know asked for, once those it was
    /// read with are in: the lock is unread whatever they say.
    #[test]
    fn no_later_ruleset_is_asked_for_after_one_purlis_does_not_know() {
        let forge = Together::of(9, &[], Some(102));
        let why = main_rules(&forge).lock.read.expect_err("one is not known");
        assert!(why.contains("ruleset 102"), "{why}");
        let asked = forge.seen.lock().unwrap().2.clone();
        assert!(asked.iter().all(|id| *id <= 104), "{asked:?}");
    }

    /// #11125: a read whose thread cannot be started is a failure that may pass by itself, never a
    /// panic, and the reads beside it answer for themselves. One read alone starts no thread.
    #[test]
    fn a_read_whose_thread_cannot_start_is_unread_and_one_alone_starts_none() {
        // A stack larger than any address space: the system refuses the thread.
        let none = || std::thread::Builder::new().stack_size(1 << 50);
        let read = |id: &u64| Ok::<_, ForgeError>(*id);

        let refused = side_by_side(&[1, 2], none, read);
        assert_eq!(refused.len(), 2);
        for one in refused {
            let why = one.expect_err("no thread");
            assert!(why.passing(), "{why}");
        }
        let alone = side_by_side(&[1], none, read);
        assert!(matches!(alone[..], [Ok(1)]), "{alone:?}");
        let both = side_by_side(&[1, 2], std::thread::Builder::new, read);
        assert!(matches!(both[..], [Ok(1), Ok(2)]), "{both:?}");
    }

    /// A ruleset that only requires checks of `main`, which GitHub says the sign-in can bypass as
    /// `can_bypass` words it.
    fn checks_ruleset(id: u64, can_bypass: Value) -> Value {
        let mut detail = detail("Repository", json!([]));
        detail["id"] = json!(id);
        detail["rules"] = json!([{
            "type": "required_status_checks",
            "parameters": {
                "strict_required_status_checks_policy": false,
                "required_status_checks": [{"context": "ci", "integration_id": 15368}],
            },
        }]);
        detail["current_user_can_bypass"] = can_bypass;
        detail
    }

    /// #10785: the branches whose required checks the sign-in can bypass are those of a ruleset
    /// GitHub says it can bypass, in each word GitHub has for it, that requires checks there.
    #[test]
    fn a_bypassable_ruleset_of_required_checks_names_the_branches_it_is_on() {
        let bypassed = |detail: Value| read_with(&[detail]).read.unwrap().checks_bypassed;
        for word in ["always", "pull_requests_only", "exempt"] {
            assert_eq!(
                bypassed(checks_ruleset(101, json!(word))),
                ["main"],
                "{word}"
            );
        }
        for not in [json!("never"), Value::Null] {
            assert_eq!(
                bypassed(checks_ruleset(101, not.clone())),
                Vec::<String>::new(),
                "{not}"
            );
        }
        let mut no_checks = detail("Repository", json!([]));
        no_checks["current_user_can_bypass"] = json!("always");
        assert_eq!(bypassed(no_checks), Vec::<String>::new());
    }

    /// #10785: where GitHub does not say whether the sign-in can bypass a ruleset of required
    /// checks, that is unknown and never "cannot": it says nothing over what was known before. One
    /// ruleset it can bypass is enough, whatever is unsaid of another.
    #[test]
    fn a_ruleset_github_says_no_bypass_word_of_leaves_the_bypass_unknown() {
        let skips = |words: &[Value]| {
            let details: Vec<Value> = (101..)
                .zip(words)
                .map(|(id, word)| checks_ruleset(id, word.clone()))
                .collect();
            read_with(&details).skips_checks("main")
        };
        let (never, always) = (json!("never"), json!("always"));
        assert_eq!(skips(&[Value::Null]), None);
        assert_eq!(skips(&[never.clone(), Value::Null]), None);
        assert_eq!(skips(&[Value::Null, always.clone()]), Some(true));
        assert_eq!(skips(&[always, Value::Null]), Some(true));
        assert_eq!(skips(&[never]), Some(false));
        let elsewhere = read_with(&[checks_ruleset(101, Value::Null)]);
        assert_eq!(elsewhere.skips_checks("nightly"), Some(false));
    }

    fn deploy_key_entry() -> Value {
        json!([{"actor_id": null, "actor_type": "DeployKey", "bypass_mode": "always"}])
    }

    /// #9449: a deploy key entry of a ruleset that covers the default branch is given the repo's
    /// write keys, and their read failing is the lock's.
    #[test]
    fn a_deploy_key_entry_the_lock_reads_carries_the_write_keys() {
        let mut protection = with_a_deploy_key_entry(detail("Repository", deploy_key_entry()));
        with_write_keys(&mut protection, || Ok::<_, String>(vec![11, 12])).unwrap();
        assert_eq!(
            protection.rulesets[0].bypass,
            Some(vec![Bypass {
                actor: Actor::EveryDeployKey(vec![11, 12]),
                mode: BypassMode::Always,
            }])
        );
        let mut protection = with_a_deploy_key_entry(detail("Repository", deploy_key_entry()));
        assert_eq!(
            with_write_keys(&mut protection, || Err("refused".to_owned())),
            Err("refused".to_owned())
        );
    }

    /// #9449: where the lock raises no gap of a deploy key entry (its ruleset disabled, in
    /// evaluate mode, or covering none of the refs the lock covers), its keys are never asked
    /// for, so a list of keys that cannot be read does not make the lock cannot read.
    #[test]
    fn a_deploy_key_entry_the_lock_does_not_read_never_asks_for_the_keys() {
        let unrelated = {
            let mut detail = detail("Repository", deploy_key_entry());
            detail["conditions"]["ref_name"]["include"] = json!(["refs/heads/feature/*"]);
            detail
        };
        for (how, detail) in [
            ("disabled", {
                let mut detail = detail("Repository", deploy_key_entry());
                detail["enforcement"] = json!("disabled");
                detail
            }),
            ("evaluate", {
                let mut detail = detail("Repository", deploy_key_entry());
                detail["enforcement"] = json!("evaluate");
                detail
            }),
            ("unrelated", unrelated),
        ] {
            let mut protection = with_a_deploy_key_entry(detail);
            with_write_keys::<String>(&mut protection, || {
                panic!("{how}: the keys are not asked where no gap is raised")
            })
            .unwrap();
        }
        let (hidden, _) = ruleset_of(&detail("Repository", deploy_key_entry()), &who(), false)
            .unwrap()
            .unwrap();
        assert_eq!(hidden.bypass, None, "a list not shown has no entry to fill");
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
