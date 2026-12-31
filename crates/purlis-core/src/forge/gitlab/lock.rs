// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **GitLab's reads into the lock facts** (G11, #7214, ADR 0128): who the sign-in is, the
//! project's default branch and the sign-in's role in it, the project's protected branches and
//! protected tags (`docs/research/gitlab-ci-route.md`, row 13), and its CI route (rows 1, 2 and
//! 5). [`facts`] turns GitLab's answers into the same [`Facts`] GitHub's reader fills, which
//! [`crate::forge::lock::read`] reads; nothing here decides a state. Per repo: `user`, the
//! project, the pages of its protected branches and protected tags, and, where CI/CD is on, the
//! pages of its variables and runners and one read of each runner that is not the instance's.
//!
//! **A protected rule as a ruleset.** GitLab has no rulesets, enforcement modes or exclusions: a
//! protected branch or tag rule is always in force, and it holds every ref it names still against
//! anyone it does not list. So each rule is one active, repository-level [`Ruleset`] with every
//! rule of [`RefRules`], and who it lists is its bypass list, read by meaning
//! ([verify] against the fixture, as G10's probe settles):
//!
//! - **`push_access_levels`**: who may push to the branch, and create it by a push. Bypass
//!   `always`.
//! - **`merge_access_levels`**: who may merge into it, and create it from the web or the API.
//!   Bypass by `pull_request`, unless the same actor may also push.
//! - **`unprotect_access_levels`** (paid tiers; absent on Free, where it is the Maintainer role):
//!   who may lift the rule itself. Bypass `always`.
//! - **`create_access_levels`** of a protected tag: who may create a matching tag. Bypass
//!   `always`.
//! - **The Maintainer role**, on every rule: no rule holds its refs against a Maintainer. A
//!   Maintainer may delete a protected tag, or a protected branch other than the default one,
//!   from the web or the API whatever the rule lists; may make another branch the default and
//!   then delete the old one; and on Free, where `unprotect_access_levels` is the Maintainer
//!   role, may lift the rule itself. Bypass `always`.
//!
//! An entry names a role (`access_level` 30 Developer, 40 Maintainer, 60 Admin; 0 is no one), a
//! user, a group or a deploy key. A role is named as a [`Actor::RepositoryRole`] of everyone who
//! holds it, and as the person too where the sign-in holds it: GitLab answers no
//! "can this sign-in bypass" of its own.
//!
//! **Which refs a rule names** is GitLab's to say: a rule's name is the branch or tag itself, or a
//! wildcard where `*` stands for a run of characters. GitLab documents its `*` as running past a
//! `/` too, but no answer recorded from a GitLab shows it (#9436), so the lock claims only what
//! holds either way. G5 reads an include list with GitHub's glob meaning, where the same text can
//! name other refs (GitLab's `**/*` names only refs holding a `/`; GitHub's, every ref), so no
//! GitLab pattern is ever handed on as one:
//!
//! - **A branch rule** is matched here against the default branch and the publishing branches,
//!   and names the ones it matches (`~DEFAULT_BRANCH`, or the full ref), with each `*` held
//!   within one `/`-separated part ([`gitlab_matches`]): `release/*` names `release/next`, and
//!   not `release/v1/next`, which only a `*` running past a `/` would name. Such a branch reads
//!   as not covered, never as covered on a guess. Where another rule covers it, the wider rule's
//!   push and merge lists still count there ([`branch_rulesets`]): GitLab grants the most
//!   permissive rule that names a branch. A branch name holds no `*`, `?`, `[` or `\`
//!   (`git check-ref-format`), so G5's glob reads it as itself.
//! - **A tag rule** `*`, exactly, names every tag (`~ALL`): GitLab's documented rule for every
//!   tag. Any other names only some, so on its own it includes nothing the lock reads, and its
//!   pattern stays in the ruleset's name (and its id, where GitLab answers none) only: the lock
//!   covers every tag, and such a rule never reads as covering them. Where a `*` rule covers
//!   them, the other rules' creators count there too ([`tag_rulesets`]): GitLab grants the most
//!   permissive rule that names a tag. Whether `*` itself names a tag holding a `/` rests on the
//!   same unconfirmed reading as a branch's `*`, so a `*` rule names that gap
//!   ([`Protection::nested_tags_unconfirmed`], #10046), which leaves the lock not locked until
//!   the person accepts it.
//! - **A rule wider than the lock** ([`wider_than_the_lock`]) is any wildcard, whichever way its
//!   `*` reads: there the wider reading is the one that fails closed.
//!
//! **A project in a group** may answer to protected branch rules its group sets (Premium), which
//! the project's own list may leave out, and which may let others push where the project's rules
//! do not (#9436). They are not read: the group is named instead
//! ([`Protection::unread_group_rules`]), which leaves the lock not locked until the person
//! accepts it. Reading the group's list would rest on more unconfirmed shapes (its tier, whether
//! a group below the top one has one, which rule wins where both name a branch) and on a role in
//! the group the person often does not hold, as the group's variables do.
//!
//! **Identity** (#9434): a branch rule is named by GitLab's id, a tag rule by its id where GitLab
//! answers one and else by its pattern ([`RulesetId`]); a group by its id, with its
//! `access_level_description` shown; a deploy key by its id.
//!
//! **The CI route** ([`CiRoute`]): a branch a chat pushes is unprotected, so its pipeline gets
//! every CI/CD variable that is not protected and runs on every runner that takes jobs from
//! unprotected refs.
//!
//! - **CI/CD on**: the project's `builds_access_level`. `disabled` closes the route, and nothing
//!   else of it is read; `enabled` or `private` (pipelines seen by members only) runs pipelines.
//! - **Variables**: the project's own, by `key`, `protected` and `environment_scope`. A value is
//!   never read: GitLab answers it in the list, and it is dropped unread. The list is never
//!   stored and never quoted ([`Asker::ask_holding_secrets`]), and the project record, which may
//!   hold `runners_token`, is never stored either ([`super::holding_secrets`]).
//! - **Runners**: the project's list holds its own runners, its groups' and the instance's. The
//!   instance's (`instance_type`) are not read: their details are an administrator's, and on
//!   gitlab.com each job gets a new machine. Each other runner's `access_level` says whether it
//!   takes jobs from protected refs only (`ref_protected`) or from any (`not_protected`). A
//!   runner whose details GitLab refuses to the sign-in (a group runner the person does not
//!   own) is read as unread, which leaves the lock not locked, never as protected.
//! - **The job token's push**: the project's `ci_push_repository_for_job_token_allowed`. On, a
//!   job on a chat's branch pushes as the person: a gap. An answer without it cannot be read.
//! - **Group variables**: a project in a group (`namespace.kind`) gets its groups' variables,
//!   which are not read: a gap names the group unread, never closed.
//! - **Protected branch rules wider than the lock** ([`CiRoute::protected_patterns`]): a branch
//!   a chat makes under one is protected, and gets the protected variables and runners, so
//!   "protected" closes nothing there (#9296).
//! - **Not read** (`Residual::CiInstanceUnread`): the variables the instance hands down, and the
//!   instance's runners. Within the project only turning CI/CD off closes the job token, and
//!   only its push narrows it (`Residual::CiJobTokenActsAsPerson`).
//!
//! **A project whose rules name roles only** ([`Protection::roles_only`]): no rule lists a user
//! or a group, as on GitLab Free, where a rule names roles alone. It is said beside the state.
//!
//! GitLab's documentation host could not be opened from the chat that wrote the CI read, so its
//! shapes are from the API reference as remembered, and are G10's probe's to settle (#9436).
//!
//! **A read that fails is a fact, and it fails closed.** A refused or failed read (a sign-in
//! below the role a list needs, a forge that did not answer) fills [`Facts::read`] with `Err`,
//! which reads as cannot read, never as "nothing protected". So does an answer in words these
//! types do not name (an access level GitLab may add, an entry naming nobody), a missing list,
//! an empty one (GitLab answers "no one" as an entry of its own, so an empty list is one not
//! shown), and a list whose pages do not say where it ends ([`next_page`]).

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use super::super::backend::{Asker, Caller};
use super::super::lock::{
    Actor, Bypass, BypassMode, CiRoute, CiRunner, CiVariable, Enforcement, Facts, Level, Named,
    ProtectedPattern, Protection, RefRules, Ruleset, RulesetId, RunnerTakes, SignIn, Target,
};
use super::super::transport::Call;
use super::super::{Failure, ForgeError, LIST_TIMEOUT, quote};

/// Protected rules listed a page at a time: GitLab's largest page.
pub(in crate::forge) const PER_PAGE: usize = 100;

/// Pages of a list read before it counts as unreadable rather than cut short: a page past these
/// that is not empty makes the list cannot read.
pub(in crate::forge) const PAGES: usize = 3;

/// GitLab's access levels a protected rule can list.
const DEVELOPER: u64 = 30;
const MAINTAINER: u64 = 40;
const ADMIN: u64 = 60;

/// **The lock facts of `repo`** (`group/project`), as `caller`'s sign-in reads them.
/// `publishing` names the branches that publish, which the lock must cover beside the default
/// branch.
pub(in crate::forge) fn facts(
    asker: &Asker,
    caller: &Caller,
    repo: &str,
    publishing: &[String],
) -> Facts {
    let (who_acts, read) = match who(asker, caller) {
        Ok(person) => {
            let read = protection(asker, caller, repo, publishing, &person);
            (person.sign_in, read)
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

/// The sign-in as a protected rule can name it: by its username, its numeric id, and the role
/// it holds in the project.
struct Person {
    sign_in: SignIn,
    id: u64,
    /// The highest access level the sign-in holds in the project; an instance administrator's
    /// is [`ADMIN`].
    level: u64,
}

fn who(asker: &Asker, caller: &Caller) -> Result<Person, ForgeError> {
    let doing = "reading who the sign-in is";
    let user = asker.ask(caller, &Call::get("user", LIST_TIMEOUT).keepable(), doing)?;
    let login = user["username"]
        .as_str()
        .filter(|login| !login.is_empty())
        .ok_or_else(|| ForgeError::new(format!("{doing}: GitLab named no username")))?;
    let id = user["id"]
        .as_u64()
        .ok_or_else(|| ForgeError::new(format!("{doing}: GitLab named no id")))?;
    Ok(Person {
        sign_in: SignIn {
            login: login.to_owned(),
            id,
        },
        id,
        level: if user["is_admin"].as_bool() == Some(true) {
            ADMIN
        } else {
            0
        },
    })
}

fn protection(
    asker: &Asker,
    caller: &Caller,
    path: &str,
    publishing: &[String],
    person: &Person,
) -> Result<Protection, ForgeError> {
    let project = format!("projects/{}", quote(path));
    let doing = format!("reading {path}");
    let answer = asker.ask(caller, &super::holding_secrets(&project), &doing)?;
    let default_branch = answer["default_branch"]
        .as_str()
        .filter(|branch| !branch.is_empty())
        .ok_or_else(|| ForgeError::new(format!("{doing}: GitLab named no default branch")))?
        .to_owned();
    let repo_id = answer["id"]
        .as_u64()
        .ok_or_else(|| ForgeError::new(format!("{doing}: GitLab named no project id")))?;
    let person = Person {
        sign_in: person.sign_in.clone(),
        id: person.id,
        level: person.level.max(
            role_in(&answer["permissions"])
                .map_err(|why| ForgeError::new(format!("{doing}: {why}")))?,
        ),
    };

    let group =
        group_of(&answer["namespace"]).map_err(|why| ForgeError::new(format!("{doing}: {why}")))?;

    let mut protected_patterns = Vec::new();
    let what = format!("the protected branches of {path}");
    let mut rules = listed(
        asker,
        caller,
        &format!("{project}/protected_branches"),
        &what,
        "rules",
        Quoted::Yes,
    )?;
    let mut rulesets = branch_rulesets(&rules, &default_branch, publishing, &person)
        .map_err(|why| ForgeError::new(format!("reading {what}: {why}")))?;
    for rule in &rules {
        protected_patterns.extend(wider_than_the_lock(rule, &default_branch, publishing));
    }
    let what = format!("the protected tags of {path}");
    let tag_rules = listed(
        asker,
        caller,
        &format!("{project}/protected_tags"),
        &what,
        "rules",
        Quoted::Yes,
    )?;
    rulesets.extend(
        tag_rulesets(&tag_rules, &person)
            .map_err(|why| ForgeError::new(format!("reading {what}: {why}")))?,
    );
    let nested_tags_unconfirmed = tag_rules.iter().any(|rule| rule["name"] == "*");
    rules.extend(tag_rules);
    let ci = ci_route(
        asker,
        caller,
        &project,
        path,
        &answer,
        group.clone(),
        protected_patterns,
    )?;

    Ok(Protection {
        repo_id,
        default_branch,
        publishing_branches: publishing.to_vec(),
        rulesets,
        classic: Vec::new(),
        sign_in_can_bypass: None,
        checks_bypassed: Vec::new(),
        checks_bypass_unsaid: Vec::new(),
        ci: Some(ci),
        roles_only: !rules.is_empty() && !rules.iter().any(names_a_user_or_group),
        unread_group_rules: group,
        nested_tags_unconfirmed,
    })
}

/// Whether any access level list of a protected rule names a user or a group, which only a
/// paid tier lets a rule do.
fn names_a_user_or_group(rule: &Value) -> bool {
    rule.as_object().is_some_and(|rule| {
        rule.iter()
            .filter(|(list, _)| list.ends_with("_access_levels"))
            .filter_map(|(_, entries)| entries.as_array())
            .flatten()
            .any(|entry| entry["user_id"].is_u64() || entry["group_id"].is_u64())
    })
}

/// **A protected branch rule a branch other than the ones the lock covers can match**: a
/// wildcard, or another branch's name. A branch a chat makes under it is protected (#9296: the
/// proxy does not know the forge's patterns). The rule's id and name were read by
/// [`branch_rule`] already.
fn wider_than_the_lock(
    rule: &Value,
    default_branch: &str,
    publishing: &[String],
) -> Option<ProtectedPattern> {
    let pattern = rule["name"].as_str()?;
    let id = rule["id"].as_u64()?;
    let names_only_covered = !pattern.contains('*')
        && (pattern == default_branch || publishing.iter().any(|b| b == pattern));
    (!names_only_covered).then(|| ProtectedPattern {
        id,
        pattern: pattern.to_owned(),
    })
}

/// **The project's CI route**, from its answer `project_answer` and, where CI/CD is on, its
/// variables and runners (the module's doc says what each means). `group` is the group the
/// project is in, and `protected_patterns` are the project's protected branch rules wider than
/// the lock ([`wider_than_the_lock`]).
fn ci_route(
    asker: &Asker,
    caller: &Caller,
    project: &str,
    path: &str,
    project_answer: &Value,
    group: Option<Named>,
    protected_patterns: Vec<ProtectedPattern>,
) -> Result<CiRoute, ForgeError> {
    let doing = format!("reading {path}");
    let on = match project_answer["builds_access_level"].as_str() {
        Some("disabled") => false,
        Some("enabled" | "private") => true,
        Some(other) => {
            return Err(ForgeError::new(format!(
                "{doing}: GitLab said CI/CD is {other}, which purlis does not know"
            )));
        }
        None => {
            return Err(ForgeError::new(format!(
                "{doing}: GitLab did not say whether CI/CD is on"
            )));
        }
    };
    if !on {
        return Ok(CiRoute {
            on,
            job_token_pushes: false,
            unprotected_variables: Vec::new(),
            runners: Vec::new(),
            group: None,
            protected_patterns: Vec::new(),
        });
    }

    let what = format!("the CI/CD variables of {path}");
    let mut unprotected_variables = Vec::new();
    for variable in listed(
        asker,
        caller,
        &format!("{project}/variables"),
        &what,
        "variables",
        Quoted::Never,
    )? {
        let unprotected = unprotected_variable(&variable)
            .map_err(|why| ForgeError::new(format!("reading {what}: {why}")))?;
        unprotected_variables.extend(unprotected);
    }
    unprotected_variables.sort();

    let what = format!("the runners of {path}");
    let mut runners = Vec::new();
    for listed_runner in listed(
        asker,
        caller,
        &format!("{project}/runners"),
        &what,
        "runners",
        Quoted::Yes,
    )? {
        let runner = project_runner(&listed_runner)
            .map_err(|why| ForgeError::new(format!("reading {what}: {why}")))?;
        if let Some(runner) = runner {
            let takes = runner_takes(asker, caller, path, &runner)?;
            runners.push(CiRunner { runner, takes });
        }
    }

    let job_token_pushes = project_answer["ci_push_repository_for_job_token_allowed"]
        .as_bool()
        .ok_or_else(|| {
            ForgeError::new(format!(
                "{doing}: GitLab did not say whether a job token may push to it; \
                 this GitLab may be too old to have the setting"
            ))
        })?;

    Ok(CiRoute {
        on,
        job_token_pushes,
        unprotected_variables,
        runners,
        group,
        protected_patterns,
    })
}

/// The group a project's `namespace` is, by its id and full path, or `None` for a user's own.
pub(in crate::forge) fn group_of(namespace: &Value) -> Result<Option<Named>, String> {
    match namespace["kind"].as_str() {
        Some("user") => Ok(None),
        Some("group") => {
            let id = namespace["id"]
                .as_u64()
                .ok_or("GitLab named the project's group with no id")?;
            let name = namespace["full_path"]
                .as_str()
                .filter(|path| !path.is_empty())
                .ok_or("GitLab named the project's group with no path")?;
            Ok(Some(Named {
                id,
                name: name.to_owned(),
            }))
        }
        Some(other) => Err(format!(
            "GitLab named a namespace of a kind purlis does not know: {other}"
        )),
        None => Err("GitLab did not say what kind of namespace the project is in".to_owned()),
    }
}

/// **The group at `full_path` and each group above it, from the top** (#10084, #10188):
/// `acme/team` is `acme`, then `acme/team`. A protected branch rule any of them sets applies to
/// the projects below it, so the push check ([`super::GitLab`]'s `forge_protects_branch`) and
/// the CI-file hold ([`crate::forge::held`]'s `protected_tips`) each read every one. A path
/// with an empty segment (a leading, trailing or doubled `/`, or none at all) names no group
/// GitLab makes, and is an error (#10209), never a list read under a name GitLab never gave.
pub(in crate::forge) fn groups_from_the_top(full_path: &str) -> Result<Vec<String>, String> {
    if full_path.split('/').any(str::is_empty) {
        return Err(format!(
            "GitLab named a group path with an empty segment: {full_path:?}"
        ));
    }
    let mut at = String::new();
    Ok(full_path
        .split('/')
        .map(|part| {
            if !at.is_empty() {
                at.push('/');
            }
            at.push_str(part);
            at.clone()
        })
        .collect())
}

/// A variable of the project's list, by key and scope, where it is not protected. Its value is
/// never read.
fn unprotected_variable(variable: &Value) -> Result<Option<CiVariable>, String> {
    let key = variable["key"]
        .as_str()
        .filter(|key| !key.is_empty())
        .ok_or("GitLab named a variable with no key")?;
    let protected = variable["protected"]
        .as_bool()
        .ok_or_else(|| format!("GitLab did not say whether the variable {key} is protected"))?;
    let environment_scope = variable["environment_scope"]
        .as_str()
        .filter(|scope| !scope.is_empty())
        .ok_or_else(|| format!("GitLab named no environment scope of the variable {key}"))?;
    Ok((!protected).then(|| CiVariable {
        key: key.to_owned(),
        environment_scope: environment_scope.to_owned(),
    }))
}

/// A runner of the project's list as the lock names it, or `None` for the instance's.
fn project_runner(runner: &Value) -> Result<Option<Named>, String> {
    let id = runner["id"]
        .as_u64()
        .ok_or("GitLab named a runner with no id")?;
    match runner["runner_type"].as_str() {
        Some("instance_type") => return Ok(None),
        Some("group_type" | "project_type") => {}
        Some(other) => {
            return Err(format!(
                "runner {id} is of a type purlis does not know: {other}"
            ));
        }
        None => return Err(format!("GitLab named no type of runner {id}")),
    }
    let name = runner["description"]
        .as_str()
        .filter(|description| !description.is_empty())
        .map_or_else(|| format!("runner {id}"), str::to_owned);
    Ok(Some(Named { id, name }))
}

/// Which refs `runner` takes jobs from, by its details. Details GitLab refuses to the sign-in
/// are unread; any other failure, or an access level these types do not name, fails the read.
fn runner_takes(
    asker: &Asker,
    caller: &Caller,
    path: &str,
    runner: &Named,
) -> Result<RunnerTakes, ForgeError> {
    let doing = format!("reading runner {} of {path}", runner.id);
    let call = super::holding_secrets(format!("runners/{}", runner.id));
    let answer = match asker.ask(caller, &call, &doing) {
        Ok(answer) => answer,
        Err(e) if matches!(e.failure(), Failure::Forbidden | Failure::NotFound) => {
            return Ok(RunnerTakes::Unread);
        }
        Err(e) => return Err(e),
    };
    match answer["access_level"].as_str() {
        Some("ref_protected") => Ok(RunnerTakes::ProtectedRefs),
        Some("not_protected") => Ok(RunnerTakes::AnyRef),
        Some(other) => Err(ForgeError::new(format!(
            "{doing}: GitLab named an access level purlis does not know: {other}"
        ))),
        None => Err(ForgeError::new(format!(
            "{doing}: GitLab named no access level"
        ))),
    }
}

/// The sign-in's access level from a project's `permissions`: the higher of its own and its
/// group's, either of which GitLab answers `null` where it holds none.
fn role_in(permissions: &Value) -> Result<u64, String> {
    if !permissions.is_object() {
        return Err("GitLab did not say what the sign-in may do in it".to_owned());
    }
    let mut level = 0;
    for access in ["project_access", "group_access"] {
        match &permissions[access] {
            Value::Null => {}
            held => {
                level = level.max(held["access_level"].as_u64().ok_or_else(|| {
                    format!("GitLab named the sign-in's {access} with no access level")
                })?);
            }
        }
    }
    Ok(level)
}

/// Whether a list's answer may be quoted in an error: never for one that holds secrets.
#[derive(Clone, Copy)]
enum Quoted {
    Yes,
    /// The answer holds secrets (a variables list carries each value): a malformed one is said
    /// to be so without its text ([`Asker::ask_holding_secrets`]).
    Never,
}

/// Every entry of a list (protected rules, variables, runners), a page at a time, `noun` naming
/// its entries.
///
/// **Where the list ends is GitLab's `x-next-page` to say** ([`next_page`]), never a page
/// shorter than the `per_page=100` asked: a host may serve fewer. A list whose page past
/// [`PAGES`] is not empty is unreadable rather than cut short, and says so.
fn listed(
    asker: &Asker,
    caller: &Caller,
    api: &str,
    what: &str,
    noun: &str,
    quoted: Quoted,
) -> Result<Vec<Value>, ForgeError> {
    let doing = format!("reading {what}");
    let mut all = Vec::new();
    for page in 1..=PAGES + 1 {
        let call = Call::get(
            format!("{api}?per_page={PER_PAGE}&page={page}"),
            LIST_TIMEOUT,
        )
        // Kept unless it holds secrets: `ask_holding_secrets` sends it never kept.
        .keepable();
        let (answer, headers) = match quoted {
            Quoted::Yes => asker.ask_with_headers(caller, &call, &doing)?,
            Quoted::Never => asker.ask_holding_secrets(caller, &call, &doing)?,
        };
        let Value::Array(entries) = answer else {
            return Err(ForgeError::new(format!("{doing}: GitLab answered no list")));
        };
        let ends = next_page(x_next_page(&headers), page, entries.len())
            .map_err(|why| ForgeError::new(format!("{doing}: {why}")))?;
        if page > PAGES && !entries.is_empty() {
            break;
        }
        all.extend(entries);
        if ends {
            return Ok(all);
        }
    }
    Err(ForgeError::new(format!(
        "{doing}: GitLab listed more than {PAGES} pages of {noun}, more than purlis reads"
    )))
}

/// GitLab's `x-next-page` among a page's `headers`, where the transport kept it.
pub(in crate::forge) fn x_next_page(headers: &[(String, String)]) -> Option<&str> {
    headers
        .iter()
        .find(|(name, _)| name == "x-next-page")
        .map(|(_, value)| value.as_str())
}

/// **Whether the list ends at page `page`**, which held `held` entries, by GitLab's
/// `x-next-page` as `said` (#9436), or why that cannot be told:
///
/// - **Empty**: the last page. A number: the page after this one, which must be the next, on a
///   page that held something; any other answer contradicts itself.
/// - **Not said** (a transport that keeps no header, a proxy that drops it): an empty page ends
///   the list, and a short one does not, so the next is read. A full page cannot be told from a
///   list cut short, so it cannot be read.
/// - **More than the [`PER_PAGE`] asked** cannot be read either.
pub(in crate::forge) fn next_page(
    said: Option<&str>,
    page: usize,
    held: usize,
) -> Result<bool, String> {
    if held > PER_PAGE {
        return Err(format!(
            "GitLab answered {held} entries on page {page}, more than the {PER_PAGE} asked"
        ));
    }
    match said.map(str::trim) {
        Some("") => Ok(true),
        Some(next) => match next.parse::<usize>() {
            Ok(next) if next == page + 1 && held > 0 => Ok(false),
            _ => Err(format!(
                "GitLab said the page after page {page} is {next:?}, which held {held} entries"
            )),
        },
        None if held == 0 => Ok(true),
        None if held == PER_PAGE => Err(format!(
            "GitLab answered a full page {page} without saying whether another follows"
        )),
        None => Ok(false),
    }
}

/// **The project's protected branch `rules` as [`Ruleset`]s** over the branches the lock covers,
/// each rule's reading kept apart for what it decides (#9436, #10044's review):
///
/// - **Whether a branch is covered** under-counts: only [`gitlab_matches`], which holds each `*`
///   within one `/`-separated part, names a branch a rule covers.
/// - **Who may push or merge** over-counts: GitLab grants the most permissive of the rules that
///   name a branch, so a rule that only a `*` running past a `/` names
///   ([`held::wildcard_matches`](super::super::held::wildcard_matches), GitLab's documented
///   reading) still lists its actors on that branch, where another rule covers it. Dropping them
///   would read a branch an exact rule holds for Maintainers as locked, while a wider rule for
///   Developers may let them push.
///
/// So a branch only the wide reading names joins that rule's include only where another rule
/// covers it by the narrow reading: there it is covered whichever way GitLab's `*` reads, and
/// the wide rule's bypass list is read with the rest. Where no rule covers it, it reads as not
/// covered, which no bypass list can make worse.
fn branch_rulesets(
    rules: &[Value],
    default_branch: &str,
    publishing: &[String],
    person: &Person,
) -> Result<Vec<Ruleset>, String> {
    let mut read = Vec::new();
    for rule in rules {
        read.extend(branch_rule(rule, default_branch, publishing, person)?);
    }
    let covered: BTreeSet<String> = read
        .iter()
        .flat_map(|(ruleset, _)| ruleset.include.iter().cloned())
        .collect();
    Ok(read
        .into_iter()
        .filter_map(|(mut ruleset, wide_only)| {
            ruleset
                .include
                .extend(wide_only.into_iter().filter(|r| covered.contains(r)));
            (!ruleset.include.is_empty()).then_some(ruleset)
        })
        .collect())
}

/// A protected branch rule as a [`Ruleset`] over the branches the lock covers that it names by
/// [`gitlab_matches`], with the refs only GitLab's wider documented reading of its `*` names
/// ([`branch_rulesets`] says what each is for), or `None` where it names none either way.
fn branch_rule(
    rule: &Value,
    default_branch: &str,
    publishing: &[String],
    person: &Person,
) -> Result<Option<(Ruleset, Vec<String>)>, String> {
    let pattern = text(rule, "name")?;
    let name = format!("protected branch {pattern}");
    let id = rule["id"]
        .as_u64()
        .ok_or_else(|| format!("{name} has no id"))?;
    let mut include = Vec::new();
    let mut wide_only = Vec::new();
    let refs = std::iter::once((default_branch, "~DEFAULT_BRANCH".to_owned())).chain(
        publishing
            .iter()
            .filter(|branch| *branch != default_branch)
            .map(|branch| (branch.as_str(), format!("refs/heads/{branch}"))),
    );
    for (branch, r) in refs {
        if gitlab_matches(pattern, branch) {
            include.push(r);
        } else if super::super::held::wildcard_matches(pattern, branch) {
            wide_only.push(r);
        }
    }
    let mut bypass = Bypassers::default();
    bypass.add(
        levels(rule, "push_access_levels", &name)?,
        BypassMode::Always,
        person,
        &name,
    )?;
    bypass.add(
        levels(rule, "merge_access_levels", &name)?,
        BypassMode::PullRequest,
        person,
        &name,
    )?;
    bypass.unprotect(rule, person, &name)?;
    if include.is_empty() && wide_only.is_empty() {
        return Ok(None);
    }
    Ok(Some((
        ruleset(RulesetId::Id(id), name, Target::Branch, include, bypass),
        wide_only,
    )))
}

/// **The project's protected tag `rules` as [`Ruleset`]s** (#10046): GitLab grants a tag's
/// creation where any rule that names it allows it, so where `*` covers every tag, every other
/// rule's creators count on the tags too, and each such rule joins `~ALL`. Dropping them would
/// read the tags `*` holds for Maintainers with only the Maintainers past it, while a narrower
/// rule for Developers lets them create the tags it names. Where no rule is `*`, no rule covers
/// every tag and none joins: the tags read as not covered, which no creator list makes worse.
fn tag_rulesets(rules: &[Value], person: &Person) -> Result<Vec<Ruleset>, String> {
    let mut read = rules
        .iter()
        .map(|rule| tag_rule(rule, person))
        .collect::<Result<Vec<_>, _>>()?;
    if read.iter().any(|ruleset| !ruleset.include.is_empty()) {
        for ruleset in &mut read {
            if ruleset.include.is_empty() {
                ruleset.include.push("~ALL".to_owned());
            }
        }
    }
    Ok(read)
}

/// A protected tag rule as a [`Ruleset`]: GitLab's `*` names every tag (`~ALL`). Any other
/// pattern names only some and includes nothing: handed on, G5 would read it with GitHub's
/// meaning, where GitLab's `**/*` (only tags holding a `/`) names every tag.
///
/// GitLab's documented answer for a protected tag holds no id (`name`, `create_access_levels`),
/// and its API names a rule by its pattern, one rule per pattern: the rule is identified by its
/// id where GitLab answers one, else by its pattern ([verify] against the fixture, as G10's
/// probe settles).
fn tag_rule(rule: &Value, person: &Person) -> Result<Ruleset, String> {
    let pattern = text(rule, "name")?;
    let name = format!("protected tags {pattern}");
    let id = match &rule["id"] {
        Value::Null => RulesetId::Pattern(pattern.to_owned()),
        id => RulesetId::Id(
            id.as_u64()
                .ok_or_else(|| format!("{name} has an id that is no number"))?,
        ),
    };
    let include = if pattern == "*" {
        vec!["~ALL".to_owned()]
    } else {
        Vec::new()
    };
    let mut bypass = Bypassers::default();
    bypass.add(
        levels(rule, "create_access_levels", &name)?,
        BypassMode::Always,
        person,
        &name,
    )?;
    bypass.unprotect(rule, person, &name)?;
    Ok(ruleset(id, name, Target::Tag, include, bypass))
}

fn ruleset(
    id: RulesetId,
    name: String,
    target: Target,
    include: Vec<String>,
    bypass: Bypassers,
) -> Ruleset {
    Ruleset {
        id,
        name,
        level: Level::Repository,
        target,
        enforcement: Enforcement::Active,
        rules: RefRules::ALL,
        include,
        exclude: Vec::new(),
        bypass: Some(bypass.into_list()),
    }
}

/// Who gets past one rule, each by the strongest mode any of its lists gives them.
#[derive(Default)]
struct Bypassers(BTreeMap<Actor, BypassMode>);

impl Bypassers {
    /// Each actor `entries` names, by `mode`; where an entry names a role the sign-in holds, the
    /// person too.
    fn add(
        &mut self,
        entries: &[Value],
        mode: BypassMode,
        person: &Person,
        rule: &str,
    ) -> Result<(), String> {
        for entry in entries {
            for actor in actors_of(entry, person, rule)? {
                self.put(actor, mode);
            }
        }
        Ok(())
    }

    /// Who may lift the rule, or delete what it protects: its `unprotect_access_levels` where
    /// GitLab lists them, and the Maintainer role always (the module's doc says why).
    fn unprotect(&mut self, rule: &Value, person: &Person, name: &str) -> Result<(), String> {
        match &rule["unprotect_access_levels"] {
            Value::Null => {}
            _ => {
                let entries = levels(rule, "unprotect_access_levels", name)?;
                self.add(entries, BypassMode::Always, person, name)?;
            }
        }
        for actor in role(MAINTAINER, person, name)? {
            self.put(actor, BypassMode::Always);
        }
        Ok(())
    }

    fn put(&mut self, actor: Actor, mode: BypassMode) {
        let kept = self.0.entry(actor).or_insert(mode);
        if mode == BypassMode::Always {
            *kept = BypassMode::Always;
        }
    }

    fn into_list(self) -> Vec<Bypass> {
        self.0
            .into_iter()
            .map(|(actor, mode)| Bypass { actor, mode })
            .collect()
    }
}

/// One of a rule's access level lists. A list missing, or empty, is not shown: GitLab answers
/// "no one" as an entry of its own (`access_level` 0), so it never shows a kept rule's list empty.
fn levels<'a>(rule: &'a Value, list: &str, name: &str) -> Result<&'a [Value], String> {
    match &rule[list] {
        Value::Array(entries) if !entries.is_empty() => Ok(entries),
        Value::Array(_) => Err(format!("{name} shows its {list} empty")),
        _ => Err(format!("{name} names no {list}")),
    }
}

/// The keys of an access level entry that name someone, each by an id.
const GRANT_KEYS: [&str; 3] = ["user_id", "group_id", "deploy_key_id"];

/// Who one access level entry names: a user, a group or a deploy key by its id (the user by
/// login where it is the sign-in; a group with its `access_level_description` for showing), or
/// else a role, which is no one at level 0. An entry with any other key filled, as a custom
/// role's or one GitLab adds later, or with one of those ids in a shape purlis does not know,
/// may name someone else, and is an error (#10232), never read by its role alone.
fn actors_of(entry: &Value, person: &Person, rule: &str) -> Result<Vec<Actor>, String> {
    let unknown = entry
        .as_object()
        .into_iter()
        .flatten()
        .find(|(key, value)| {
            !value.is_null()
                && !super::super::held::GITLAB_LEVEL_KEYS.contains(&key.as_str())
                && !(GRANT_KEYS.contains(&key.as_str()) && value.is_u64())
        });
    if let Some((key, _)) = unknown {
        return Err(format!(
            "{rule} lists an entry with a {key} purlis does not know"
        ));
    }
    if GRANT_KEYS
        .iter()
        .filter(|key| !entry[**key].is_null())
        .count()
        > 1
    {
        return Err(format!(
            "{rule} lists an entry that names more than one of a user, a group and a deploy key"
        ));
    }
    if let Some(id) = entry["user_id"].as_u64() {
        return Ok(vec![Actor::User(Named {
            id,
            name: if id == person.id {
                person.sign_in.login.clone()
            } else {
                format!("user {id}")
            },
        })]);
    }
    if let Some(id) = entry["group_id"].as_u64() {
        let name = entry["access_level_description"]
            .as_str()
            .filter(|name| !name.is_empty())
            .map_or_else(|| format!("group {id}"), str::to_owned);
        return Ok(vec![Actor::Team(Named { id, name })]);
    }
    if let Some(id) = entry["deploy_key_id"].as_u64() {
        return Ok(vec![Actor::DeployKey(id)]);
    }
    let level = entry["access_level"]
        .as_u64()
        .ok_or_else(|| format!("{rule} lists an entry that names no one purlis knows"))?;
    role(level, person, rule)
}

/// Everyone who holds at least the role `level`, and the person where the sign-in does.
fn role(level: u64, person: &Person, rule: &str) -> Result<Vec<Actor>, String> {
    let name = match level {
        0 => return Ok(Vec::new()),
        DEVELOPER => "developer",
        MAINTAINER => "maintainer",
        ADMIN => "admin",
        other => {
            return Err(format!(
                "{rule} lists an access level purlis does not know: {other}"
            ));
        }
    };
    let mut actors = vec![Actor::RepositoryRole(name.to_owned())];
    if person.level >= level {
        actors.push(Actor::User(Named {
            id: person.id,
            name: person.sign_in.login.clone(),
        }));
    }
    Ok(actors)
}

/// **Whether a protected rule's name is proven to name `branch`** (#9436): the name itself, or,
/// with a `*`, a wildcard where each `*` stands for a run of characters within one
/// `/`-separated part, matched against the whole name and case-sensitively.
///
/// GitLab documents its `*` as running past a `/` as well (`*gitlab*` naming
/// `master/gitlab/production`), but no answer recorded from a GitLab shows it, so a branch only
/// that reading names is not named here: the lock never reads a branch as covered on a guess.
/// Whatever GitLab's `*` does, it names what this names, since the parts' `/`s then line up.
fn gitlab_matches(pattern: &str, branch: &str) -> bool {
    let parts = pattern.split('/');
    let names = branch.split('/');
    parts.clone().count() == names.clone().count()
        && parts
            .zip(names)
            .all(|(part, name)| part_matches(part, name))
}

/// Whether one `/`-free part of a rule's name names one part of a branch: each `*` any run of
/// characters.
fn part_matches(pattern: &str, branch: &str) -> bool {
    let mut parts = pattern.split('*');
    let first = parts.next().unwrap_or_default();
    let Some(mut rest) = branch.strip_prefix(first) else {
        return false;
    };
    let parts: Vec<&str> = parts.collect();
    let Some((last, middle)) = parts.split_last() else {
        return rest.is_empty();
    };
    for part in middle {
        match rest.find(part) {
            Some(at) => rest = &rest[at + part.len()..],
            None => return false,
        }
    }
    rest.len() >= last.len() && rest.ends_with(last)
}

fn text<'a>(value: &'a Value, key: &str) -> Result<&'a str, String> {
    value[key]
        .as_str()
        .filter(|text| !text.is_empty())
        .ok_or_else(|| format!("GitLab named no {key} of a protected rule"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn person() -> Person {
        Person {
            sign_in: SignIn {
                login: "octo-person".to_owned(),
                id: 1000001,
            },
            id: 1000001,
            level: MAINTAINER,
        }
    }

    fn maintainers_may_create() -> Value {
        json!([{"access_level": 40, "user_id": null, "group_id": null, "deploy_key_id": null}])
    }

    /// GitLab's documented protected tag holds no id; where an answer holds one, it is the id.
    #[test]
    fn a_gitlab_tag_rule_is_identified_by_its_id_where_answered_and_else_by_its_pattern() {
        let without = json!({"name": "v*", "create_access_levels": maintainers_may_create()});
        assert_eq!(
            tag_rule(&without, &person()).unwrap().id,
            RulesetId::Pattern("v*".to_owned())
        );
        let with = json!({"id": 5, "name": "v*", "create_access_levels": maintainers_may_create()});
        assert_eq!(tag_rule(&with, &person()).unwrap().id, RulesetId::Id(5));
        let odd =
            json!({"id": "5", "name": "v*", "create_access_levels": maintainers_may_create()});
        assert!(tag_rule(&odd, &person()).is_err());
    }

    /// **Which protected branch rules are wider than the lock** (#9296): any rule a branch a
    /// chat makes could fall under. Only a rule naming exactly a branch the lock covers is not.
    #[test]
    fn a_gitlab_branch_rule_is_wider_than_the_lock_unless_it_names_a_covered_branch_exactly() {
        let publishing = ["pages".to_owned()];
        for (pattern, wider) in [
            ("main", false),
            ("pages", false),
            ("develop", true),
            ("Main", true),
            ("*", true),
            ("main*", true),
            ("release/*", true),
            ("pages/*", true),
        ] {
            let rule = json!({"id": 2, "name": pattern});
            assert_eq!(
                wider_than_the_lock(&rule, "main", &publishing),
                wider.then(|| ProtectedPattern {
                    id: 2,
                    pattern: pattern.to_owned(),
                }),
                "{pattern}"
            );
        }
    }

    /// **A wider rule's actors still count on a branch another rule covers** (#10044's review,
    /// H1): coverage reads each `*` within one part, but GitLab grants the most permissive rule
    /// that names a branch, so `team/*`, which GitLab's documented `*` stretches over
    /// `team/a/release`, lists its Developers there beside the exact rule's Maintainers. With no
    /// other rule covering the branch, `team/*` covers nothing, never on a guess.
    #[test]
    fn a_wider_gitlab_rules_actors_count_on_a_nested_branch_another_rule_covers() {
        let developers =
            json!([{"access_level": 30, "user_id": null, "group_id": null, "deploy_key_id": null}]);
        let exact = json!({
            "id": 1,
            "name": "team/a/release",
            "push_access_levels": maintainers_may_create(),
            "merge_access_levels": maintainers_may_create(),
        });
        let wide = json!({
            "id": 2,
            "name": "team/*",
            "push_access_levels": developers,
            "merge_access_levels": maintainers_may_create(),
        });
        let publishing = ["team/a/release".to_owned()];
        let developer_pushes = Bypass {
            actor: Actor::RepositoryRole("developer".to_owned()),
            mode: BypassMode::Always,
        };

        let both = branch_rulesets(
            &[exact.clone(), wide.clone()],
            "main",
            &publishing,
            &person(),
        )
        .unwrap();
        let wide_read = both
            .iter()
            .find(|ruleset| ruleset.id == RulesetId::Id(2))
            .unwrap_or_else(|| panic!("team/* is read on team/a/release: {both:?}"));
        assert_eq!(wide_read.include, ["refs/heads/team/a/release"]);
        assert!(
            wide_read
                .bypass
                .as_ref()
                .is_some_and(|bypass| bypass.contains(&developer_pushes)),
            "{wide_read:?}"
        );

        let alone = branch_rulesets(&[wide], "main", &publishing, &person()).unwrap();
        assert_eq!(alone, Vec::new(), "team/* alone covers nothing");
    }

    #[test]
    fn a_gitlab_branch_rule_with_no_id_cannot_be_read() {
        let rule = json!({
            "name": "main",
            "push_access_levels": maintainers_may_create(),
            "merge_access_levels": maintainers_may_create(),
        });
        let why = branch_rule(&rule, "main", &[], &person()).unwrap_err();
        assert!(why.contains("has no id"), "{why}");
    }

    /// **An entry's named grants are the ones purlis knows** (#10232): a user, a group or a
    /// deploy key by its id. Any other key GitLab answers filled (a custom role's, or one it adds
    /// later), and a known one whose id is no number, cannot be read, never an entry read by its
    /// role alone.
    #[test]
    fn a_gitlab_access_level_with_a_grant_purlis_does_not_know_cannot_be_read() {
        let entry = |key: &str, value: Value| {
            let mut entry = json!({"id": 1, "access_level": 40, "access_level_description": "Maintainers",
                "user_id": null, "group_id": null, "deploy_key_id": null, "added_later_id": null});
            entry[key] = value;
            entry
        };
        let read = |entry: &Value| actors_of(entry, &person(), "protected branch main");
        let maintainers = role(MAINTAINER, &person(), "protected branch main");
        assert_eq!(read(&entry("id", json!(2))), maintainers);
        assert_eq!(
            read(&entry("deploy_key_id", json!(5))),
            Ok(vec![Actor::DeployKey(5)])
        );
        for (key, value) in [
            ("member_role_id", json!(5)),
            ("added_later_id", json!("x")),
            ("added_later_id", json!(false)),
            ("user_id", json!("5")),
            ("group_id", json!(-5)),
            ("deploy_key_id", json!([5])),
        ] {
            let got = read(&entry(key, value.clone()));
            assert!(
                got.as_ref()
                    .is_err_and(|why| why.contains(&format!("a {key} purlis does not know"))),
                "{key} {value}: {got:?}"
            );
        }
        let mut named = entry("user_id", json!(9));
        named["member_role_id"] = json!(5);
        assert!(read(&named).is_err_and(|why| why.contains("member_role_id")));
    }

    /// **An entry names one grant** (#10261): where GitLab fills more than one of the user, the
    /// group and the deploy key, which one it means cannot be read, so it is an error, never
    /// the first one read.
    #[test]
    fn a_gitlab_access_level_with_more_than_one_grant_filled_cannot_be_read() {
        let base = json!({"id": 1, "access_level": 40, "access_level_description": "Maintainers",
            "user_id": null, "group_id": null, "deploy_key_id": null});
        let read = |entry: &Value| actors_of(entry, &person(), "protected branch main");
        for (one, other) in [
            ("user_id", "group_id"),
            ("user_id", "deploy_key_id"),
            ("group_id", "deploy_key_id"),
        ] {
            let mut entry = base.clone();
            entry[one] = json!(9);
            entry[other] = json!(5);
            let got = read(&entry);
            assert!(
                got.as_ref().is_err_and(|why| why.contains("more than one")),
                "{one} and {other}: {got:?}"
            );
        }
        let mut all = base.clone();
        for key in GRANT_KEYS {
            all[key] = json!(3);
        }
        assert!(read(&all).is_err());
        let mut one = base;
        one["group_id"] = json!(3);
        assert!(read(&one).is_ok());
    }

    /// **A wildcard names a branch only where GitLab's `*` would, whichever way it reads a `/`**
    /// (#9436): each `*` is held within one part, so a branch only a `*` running past a `/`
    /// names is not named, and the lock reads it as not covered.
    #[test]
    fn a_gitlab_wildcard_names_a_branch_only_where_no_star_runs_past_a_slash() {
        for (pattern, branch, matches) in [
            ("main", "main", true),
            ("main", "main2", false),
            ("main", "Main", false),
            ("release/*", "release/1.0", true),
            ("release/*", "release/v1/next", false),
            ("release/*", "release", false),
            ("release/*/next", "release/v1/next", true),
            ("*/*", "a/b", true),
            ("*-stable", "16-stable", true),
            ("*-stable", "16-stable-x", false),
            ("*gitlab*", "my-gitlab-branch", true),
            ("*gitlab*", "master/gitlab/production", false),
            ("*", "main", true),
            ("*", "anything/at/all", false),
            ("a*a", "a", false),
            ("a*a", "aa", true),
            ("a*b*c", "a-c-b-c", true),
            ("a*b*c", "acb", false),
            ("rel?", "rel1", false),
            ("rel?", "rel?", true),
        ] {
            assert_eq!(
                gitlab_matches(pattern, branch),
                matches,
                "{pattern} against {branch}"
            );
        }
    }

    /// **Where a list ends is GitLab's `x-next-page` to say** (#9436), never a short page: a
    /// host may serve fewer than the 100 asked. Where it says nothing, a full page cannot be
    /// told from a list cut short; where it contradicts itself, nothing can be told.
    #[test]
    fn a_gitlab_list_ends_where_x_next_page_says_and_a_full_page_unsaid_cannot_be_read() {
        for (said, page, held, ends) in [
            // GitLab says.
            (Some(""), 1, 3, Some(true)),
            (Some(""), 2, 100, Some(true)),
            (Some(""), 2, 0, Some(true)),
            (Some("2"), 1, 20, Some(false)),
            (Some("2"), 1, 100, Some(false)),
            (Some(" 3 "), 2, 20, Some(false)),
            // GitLab contradicts itself.
            (Some("3"), 1, 20, None),
            (Some("1"), 1, 20, None),
            (Some("2"), 1, 0, None),
            (Some("next"), 1, 20, None),
            // GitLab says nothing.
            (None, 1, 0, Some(true)),
            (None, 1, 20, Some(false)),
            (None, 1, 100, None),
            // More than asked.
            (Some(""), 1, 101, None),
            (None, 1, 101, None),
        ] {
            assert_eq!(
                next_page(said, page, held).ok(),
                ends,
                "x-next-page {said:?} on page {page} holding {held}"
            );
        }
    }

    /// A group's path is its groups from the top; one with an empty segment is an error
    /// (#10209), never a list asked under a name GitLab never gave.
    #[test]
    fn a_group_path_reads_from_the_top_and_an_empty_segment_is_an_error() {
        assert_eq!(
            groups_from_the_top("acme/team/core"),
            Ok(vec![
                "acme".to_owned(),
                "acme/team".to_owned(),
                "acme/team/core".to_owned()
            ])
        );
        for full_path in ["", "/", "acme//team", "/acme", "acme/", "acme/team//"] {
            assert!(groups_from_the_top(full_path).is_err(), "{full_path:?}");
        }
    }
}
