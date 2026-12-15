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
//! wildcard where `*` stands for any run of characters, `/` included. G5 reads an include list
//! with GitHub's glob meaning, where the same text can name other refs (GitLab's `**/*` names only
//! refs holding a `/`; GitHub's, every ref), so no GitLab pattern is ever handed on as one:
//!
//! - **A branch rule** is matched here against the default branch and the publishing branches,
//!   and names the ones it matches (`~DEFAULT_BRANCH`, or the full ref). A branch name holds no
//!   `*`, `?`, `[` or `\` (`git check-ref-format`), so G5's glob reads it as itself.
//! - **A tag rule** `*`, exactly, names every tag (`~ALL`). Any other names only some, so it
//!   includes nothing the lock reads, and its pattern stays in the ruleset's name (and its id,
//!   where GitLab answers none) only: the lock covers every tag, and such a rule never reads as
//!   covering them.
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
//! shown), and a list still not ended by an empty page after the pages read.

use std::collections::BTreeMap;

use serde_json::Value;

use super::super::backend::{Asker, Caller};
use super::super::lock::{
    Actor, Bypass, BypassMode, CiRoute, CiRunner, CiVariable, Enforcement, Facts, Level, Named,
    ProtectedPattern, Protection, RefRules, Ruleset, RulesetId, RunnerTakes, SignIn, Target,
};
use super::super::transport::Call;
use super::super::{Failure, ForgeError, LIST_TIMEOUT, quote};

/// Protected rules listed a page at a time: GitLab's largest page.
const PER_PAGE: usize = 100;

/// Pages of a list read before it counts as unreadable rather than cut short: a page past these
/// that is not empty makes the list cannot read.
const PAGES: usize = 3;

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

    let mut rulesets = Vec::new();
    let mut rules = Vec::new();
    let mut protected_patterns = Vec::new();
    let what = format!("the protected branches of {path}");
    for rule in listed(
        asker,
        caller,
        &format!("{project}/protected_branches"),
        &what,
        "rules",
        Quoted::Yes,
    )? {
        let ruleset = branch_rule(&rule, &default_branch, publishing, &person)
            .map_err(|why| ForgeError::new(format!("reading {what}: {why}")))?;
        rulesets.extend(ruleset);
        protected_patterns.extend(wider_than_the_lock(&rule, &default_branch, publishing));
        rules.push(rule);
    }
    let what = format!("the protected tags of {path}");
    for rule in listed(
        asker,
        caller,
        &format!("{project}/protected_tags"),
        &what,
        "rules",
        Quoted::Yes,
    )? {
        let ruleset = tag_rule(&rule, &person)
            .map_err(|why| ForgeError::new(format!("reading {what}: {why}")))?;
        rulesets.push(ruleset);
        rules.push(rule);
    }
    let ci = ci_route(asker, caller, &project, path, &answer, protected_patterns)?;

    Ok(Protection {
        repo_id,
        default_branch,
        publishing_branches: publishing.to_vec(),
        rulesets,
        classic: Vec::new(),
        sign_in_can_bypass: None,
        ci: Some(ci),
        roles_only: !rules.is_empty() && !rules.iter().any(names_a_user_or_group),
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
/// variables and runners (the module's doc says what each means). `protected_patterns` are the
/// project's protected branch rules wider than the lock ([`wider_than_the_lock`]).
fn ci_route(
    asker: &Asker,
    caller: &Caller,
    project: &str,
    path: &str,
    project_answer: &Value,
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
    let group = group_of(&project_answer["namespace"])
        .map_err(|why| ForgeError::new(format!("{doing}: {why}")))?;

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
fn group_of(namespace: &Value) -> Result<Option<Named>, String> {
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
/// **The list ends on an empty page**, never on a short one: no header is read, as GitLab's
/// other paged reads here do (the transports keep `link` but not `x-next-page`, and a recording
/// keeps neither), and a host that serves fewer than the `per_page=100` asked would otherwise
/// end the list at its first page, the rest unread. A list whose page past [`PAGES`] is not
/// empty is unreadable rather than cut short, and says so.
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
        let answer = match quoted {
            Quoted::Yes => asker.ask(caller, &call, &doing)?,
            Quoted::Never => asker.ask_holding_secrets(caller, &call, &doing)?,
        };
        let Value::Array(entries) = answer else {
            return Err(ForgeError::new(format!("{doing}: GitLab answered no list")));
        };
        if entries.is_empty() {
            return Ok(all);
        }
        all.extend(entries);
    }
    Err(ForgeError::new(format!(
        "{doing}: GitLab listed more than {PAGES} pages of {noun}, more than purlis reads"
    )))
}

/// A protected branch rule as a [`Ruleset`] over the branches the lock covers that it names, or
/// `None` where it names none of them.
fn branch_rule(
    rule: &Value,
    default_branch: &str,
    publishing: &[String],
    person: &Person,
) -> Result<Option<Ruleset>, String> {
    let pattern = text(rule, "name")?;
    let name = format!("protected branch {pattern}");
    let id = rule["id"]
        .as_u64()
        .ok_or_else(|| format!("{name} has no id"))?;
    let mut include = Vec::new();
    if gitlab_matches(pattern, default_branch) {
        include.push("~DEFAULT_BRANCH".to_owned());
    }
    for branch in publishing {
        if branch != default_branch && gitlab_matches(pattern, branch) {
            include.push(format!("refs/heads/{branch}"));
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
    if include.is_empty() {
        return Ok(None);
    }
    Ok(Some(ruleset(
        RulesetId::Id(id),
        name,
        Target::Branch,
        include,
        bypass,
    )))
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

/// Who one access level entry names: a user, a group or a deploy key by its id (the user by
/// login where it is the sign-in; a group with its `access_level_description` for showing), or
/// else a role, which is no one at level 0.
fn actors_of(entry: &Value, person: &Person, rule: &str) -> Result<Vec<Actor>, String> {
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

/// Whether a protected rule's name names `branch`, as GitLab reads it: the name itself, or, with
/// a `*`, a wildcard where each `*` stands for any run of characters, `/` included, matched
/// against the whole name and case-sensitively.
fn gitlab_matches(pattern: &str, branch: &str) -> bool {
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

    #[test]
    fn a_gitlab_wildcard_stands_for_any_run_of_characters_slashes_included() {
        for (pattern, branch, matches) in [
            ("main", "main", true),
            ("main", "main2", false),
            ("main", "Main", false),
            ("release/*", "release/1.0", true),
            ("release/*", "release/v1/next", true),
            ("release/*", "release", false),
            ("*-stable", "16-stable", true),
            ("*-stable", "16-stable-x", false),
            ("*gitlab*", "my-gitlab-branch", true),
            ("*", "anything/at/all", true),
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
}
