// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The GitLab backend: every operation of [`super::backend`]'s areas, as GitLab's REST API
//! (v4, checked against the GitLab 19.4 documentation) and its GraphQL API spell it. Each
//! request is built once, as a [`Call`], and sent by whichever transport the backend was built
//! over: `glab api`, or the native transport ([`super::http`]) with charter's own sign-in.

use serde_json::Value;

use super::backend::{
    About, Asker, BranchRules, Caller, Capabilities, Capability, ForgeRef, Fork, Issues,
    NewWorkItem, Owner, PushProtection, Reach, Reason, RepoRecord, Repos, Requests, Support, Tier,
    Unavailable, UnknownWhy, Visibility, WorkItems,
};
use super::checks::{self, Annotation, Checks, FailedCheck};
use super::pr::{
    AutoMerge, GITLAB_ACTIVE, GITLAB_NOT_MERGEABLE, Gate, Gated, HeadAt, Image, Landing, MergeAs,
    MergedAt, Opened, Pinned, Pr, Ready, Request, State, check_gate, commit_named,
    held_to_the_forges_clock, is_object_name, is_ours, is_proof_name, none_will_run,
    not_queued_when, not_this_saves, own_mr, pr_of, refused_as, unknown_state,
};
use super::transport::{Call, Field, Method, Reply};
use super::{
    Failure, ForgeError, Kind, LIST_TIMEOUT, Raised, falsy, first_field, listed_branch,
    listed_description, listed_id, listed_str, listed_topics, mapped, quote, truthy, word_of,
};

pub(super) mod lock;
mod making;

/// **A `GET` of a record that may hold secrets** (#7214), never stored ([`Call::never_kept`]):
/// the native transport's ETag store is on disk, and would keep the body.
///
/// - **A project**: GitLab answers its runners' registration token (`runners_token`) to a
///   Maintainer, on versions that still have one.
/// - **The instance's application settings**: they hold its integrations' keys, answered to an
///   administrator.
/// - **A runner's details**: older versions answered its token in them.
pub(super) fn holding_secrets(path: impl Into<String>) -> Call {
    Call::get(path, LIST_TIMEOUT).never_kept()
}

/// **Whether a REST `GET` of `path` answers GitLab project records** (#9674, #9685): a project,
/// a listing of them, or a group's own record, which embeds its projects and, for an Owner, the
/// group's runners registration token. Each may hold a registration token (`runners_token`), so
/// [`super::backend::Asker::send`] sends every such read [`Call::never_kept`], even one its
/// caller marked [`Call::keepable`]. The path is read without its query:
///
/// - `projects`, `projects/<id>` and `projects/<id>/forks`;
/// - `groups/<group>`, `groups/<group>/projects` and `groups/<group>/shared_projects`;
/// - `users/<user>/projects`, `users/<user>/starred_projects` and
///   `users/<user>/contributed_projects`.
///
/// **A path with raw slashes** (`projects/acme/api`, not the quoted `projects/acme%2Fapi`)
/// cannot be told from a read under a project: a project's id is a number or a path holding a
/// slash, so a `projects/` path whose first segment is neither may name a project at any depth,
/// and is read as a project record. Under `groups/`, where a top-level group's name holds no
/// slash, a path is a group's record unless its third segment is one of the group's own reads
/// this backend makes ([`GROUP_READS`]); `groups/acme/sub`, a subgroup's record spelt raw, is.
pub(super) fn answers_project_records(path: &str) -> bool {
    let path = path.split_once('?').map_or(path, |(path, _)| path);
    let segments: Vec<&str> = path.trim_matches('/').split('/').collect();
    match segments.as_slice() {
        ["projects"] => true,
        ["projects", id, rest @ ..] if one_segment_id(id) => {
            matches!(rest, [] | ["forks"])
        }
        // A raw-slashed project path: whatever follows may be the project's own name.
        ["projects", ..] => true,
        ["groups", _] => true,
        ["groups", .., listing] if matches!(*listing, "projects" | "shared_projects") => true,
        ["groups", _, read, ..] => !GROUP_READS.contains(read),
        ["users", _, listing] => matches!(
            *listing,
            "projects" | "starred_projects" | "contributed_projects"
        ),
        _ => false,
    }
}

/// **The reads under a group this backend makes, besides its project listings**: its
/// milestones, iterations and epics, and the work items under `-/` (#9685). Any other third segment of a
/// `groups/` path may be a subgroup's name spelt with a raw slash, so it is read as a group's
/// record ([`answers_project_records`]).
const GROUP_READS: &[&str] = &[
    "milestones",
    "iterations",
    "epics",
    "issues",
    "work_items",
    "-",
];

/// A status line's best-effort read of `path` (a branch's merge request or its newest pipeline),
/// marked [`Call::keepable`]: it is asked on every refresh, and holds no secret.
fn kept_status_read(path: String) -> Call {
    Call::get(path, super::STATUS_TIMEOUT).keepable()
}

/// Whether `id`, a `projects/` path's first segment, names a project in one segment: a number,
/// or a namespaced path quoted whole (its slashes as `%2F`).
fn one_segment_id(id: &str) -> bool {
    !id.is_empty()
        && (id.bytes().all(|b| b.is_ascii_digit()) || id.to_ascii_lowercase().contains("%2f"))
}
mod read;
mod readiness;
// `read` calls the boards listing; the rest of the work items wait for their first caller
// (#1202), and until then only their tests reach them, so the compiler would call them dead.
#[allow(dead_code)]
pub(crate) mod work;

/// The GitLab backend.
pub(super) struct GitLab(pub(super) Asker);

/// Whether a merge request record says GitLab will merge it later, by either spelling.
impl GitLab {
    /// A merge request's own pipelines, newest first: what `checks_at` judges.
    fn pipelines_of(&self, caller: &Caller, path: &str, request: u64) -> Result<Value, ForgeError> {
        self.0.ask(
            caller,
            &Call::get(
                format!(
                    "projects/{}/merge_requests/{request}/pipelines?per_page=100",
                    quote(path)
                ),
                LIST_TIMEOUT,
            )
            .keepable(),
            &format!("reading the pipelines of merge request !{request} of {path}"),
        )
    }

    /// Whether anything says a pipeline will run for a merge request that has none: `Some`
    /// with the sign, in words, or `None` when the repository shows none.
    ///
    /// The sign is a pipeline, among the repository's twenty newest, that ran for a ref other
    /// than the merge request's target branch: a branch's own pipeline, another merge
    /// request's, or a tag's. A repository whose pipelines all ran on the target branch runs
    /// none for a merge request, and one with no pipeline at all has no CI. A tag's pipeline
    /// counts as a sign, which waits where it need not: the listing does not tell a tag from a
    /// branch, and waiting is the side to be wrong on.
    ///
    /// Another ref's pipeline says only that the repository has a pipeline file somewhere: it
    /// is no sign for a request whose head and target both lack the project's pipeline file,
    /// for which GitLab makes no pipeline at all (a branch that adds the file, as the live
    /// fixture's `charter/save` does, beside a request off a `main` without one, #8842). That
    /// is read only where the project's record names its pipeline file in this repository;
    /// one that names none of it, a file kept in another project or at a URL, or Auto DevOps
    /// on, keeps the sign. So do a record that does not say Auto DevOps is off (only a present
    /// `false` lets the file decide), and a `404` other than GitLab's `File Not Found` (a
    /// commit, a branch or the project it could not find says nothing about the file).
    ///
    /// A known gap: on GitLab Ultimate, security policy, pipeline execution policy and
    /// compliance pipelines run with no pipeline file in the project. Where another ref's
    /// pipeline came from a policy (its `source` names one), the sign is kept without the file
    /// check; a compliance pipeline's `source` is the project's own, so it cannot be told apart.
    fn pipelines_expected(
        &self,
        caller: &Caller,
        path: &str,
        settings: &Value,
        record: &Value,
    ) -> Result<Option<String>, ForgeError> {
        let Some(Elsewhere { sign, by_policy }) = self.pipeline_elsewhere(caller, path, record)?
        else {
            return Ok(None);
        };
        if by_policy {
            return Ok(Some(sign));
        }
        let Some(file) = own_pipeline_file(settings) else {
            return Ok(Some(sign));
        };
        let head = record["sha"].as_str().unwrap_or_default();
        let target = record["target_branch"].as_str().unwrap_or_default();
        for at in [head, target] {
            if self.holds_file(caller, path, &file, at)? {
                return Ok(Some(sign));
            }
        }
        Ok(None)
    }

    /// Whether `path` holds `file` at `at` (a commit or a branch): only GitLab's `404 File Not
    /// Found` is no such file. Any other `404` (`Commit Not Found`, `Project Not Found`) cannot
    /// say the file is absent, so it reads as held: the side that waits.
    fn holds_file(
        &self,
        caller: &Caller,
        path: &str,
        file: &str,
        at: &str,
    ) -> Result<bool, ForgeError> {
        let api = format!(
            "projects/{}/repository/files/{}?ref={}",
            quote(path),
            quote(file),
            quote(at)
        );
        let doing = format!("reading whether {path} holds {file} at {at}");
        let unread = std::cell::Cell::new(false);
        let found = self.0.found(caller, &api, &doing, |answer| {
            if no_file(answer) {
                return true;
            }
            let other_404 = refusal(answer) == Some(404);
            unread.set(other_404);
            other_404
        })?;
        Ok(found.is_some() || unread.get())
    }

    /// The sign [`Self::pipelines_expected`] starts from: a pipeline among the repository's
    /// twenty newest that ran for a ref other than the request's target branch.
    fn pipeline_elsewhere(
        &self,
        caller: &Caller,
        path: &str,
        record: &Value,
    ) -> Result<Option<Elsewhere>, ForgeError> {
        let doing = format!("reading whether {path} runs pipelines for merge requests");
        let target = record["target_branch"]
            .as_str()
            .filter(|branch| !branch.is_empty())
            .ok_or_else(|| ForgeError::new(format!("{doing}: GitLab named no target branch")))?;
        let answer = self.0.ask(
            caller,
            &Call::get(
                format!("projects/{}/pipelines?per_page=20", quote(path)),
                LIST_TIMEOUT,
            )
            .keepable(),
            &doing,
        )?;
        let newest = answer.as_array().ok_or_else(|| {
            ForgeError::new(format!("{doing}: GitLab's pipelines answer is not a list"))
        })?;
        let elsewhere: Vec<&Value> = newest
            .iter()
            .filter(|pipeline| pipeline["ref"].as_str().is_some_and(|on| on != target))
            .collect();
        Ok(elsewhere.first().map(|first| Elsewhere {
            sign: format!(
                "this repository ran a pipeline for {}",
                crate::shown::readable(
                    first["ref"].as_str().unwrap_or_default(),
                    crate::shown::DISPLAY_LIMIT
                )
            ),
            by_policy: elsewhere
                .iter()
                .any(|pipeline| pipeline["source"].as_str().is_some_and(by_a_policy)),
        }))
    }
}

/// Another ref's pipeline, the sign [`GitLab::pipelines_expected`] starts from.
struct Elsewhere {
    /// The sign, in words.
    sign: String,
    /// Whether one of those pipelines came from a security or pipeline execution policy, which
    /// runs with no pipeline file in the project.
    by_policy: bool,
}

/// Whether a pipeline's `source` names a policy: `security_orchestration_policy`,
/// `pipeline_execution_policy`, `pipeline_execution_policy_schedule`, and any later spelling
/// with `policy` in it.
fn by_a_policy(source: &str) -> bool {
    source.contains("policy")
}

/// The project's pipeline file in its own repository, as its record names it: `ci_config_path`,
/// where `null` or `""` is `.gitlab-ci.yml`. `None` where the record cannot say: no
/// `ci_config_path` key (it is never guessed), a file in another project (`file@group/project`)
/// or at a URL, or Auto DevOps on or not said to be off (no `auto_devops_enabled: false`),
/// whose pipeline needs no file.
fn own_pipeline_file(settings: &Value) -> Option<String> {
    if settings.get("auto_devops_enabled") != Some(&Value::Bool(false)) {
        return None;
    }
    match settings.get("ci_config_path")? {
        Value::Null => Some(crate::heldact::GITLAB_DEFAULT.to_owned()),
        Value::String(file) if file.is_empty() => Some(crate::heldact::GITLAB_DEFAULT.to_owned()),
        Value::String(file) if !file.contains('@') && !file.contains("://") => Some(file.clone()),
        _ => None,
    }
}

/// Whether GitLab answered that no file is at that path and ref: its own `404 File Not Found`,
/// under a `404` status ([`refusal`], #10232). Never a bare `404`, nor `Commit Not Found`,
/// `Project Not Found` or any other: those cannot say the file is absent. Nor another failure
/// that quotes those words.
fn no_file(answer: &Reply) -> bool {
    refusal(answer) == Some(404) && answer.both().to_lowercase().contains("404 file not found")
}

fn set_to_merge_later(record: &Value) -> bool {
    truthy(&record["merge_when_pipeline_succeeds"]) || truthy(&record["auto_merge_enabled"])
}

/// The merge trains API's refusals read as "this request does not join the train now": 400,
/// GitLab would not add it, and 404, a GitLab older than the API. `doc/api/merge_trains.md`
/// documents only the 201 and 202 answers, so these two are purlis's reading, to be confirmed
/// by the live nightly (FG-4). Any other refusal, a 401, 403 or 409, is an error. Each is read
/// as the status said last on its line, after GitLab's message (#10261), never one a message
/// quotes, nor `glab`'s bare `HTTP 404`.
const GITLAB_TRAIN_REFUSED: [u16; 2] = [400, 404];

/// GitLab's pipeline `status` → charter's neutral vocabulary. Python's `gitlab._CI_MAP`, plus
/// the two statuses GitLab added after it (GitLab 19.4 `doc/api/pipelines.md`, the `status`
/// filter): `waiting_for_callback` waits as `pending` does, and `canceling` is on its way to
/// `canceled`.
const CI: [(&str, &str); 13] = [
    ("success", "success"),
    ("failed", "failed"),
    ("running", "running"),
    ("canceled", "canceled"),
    ("canceling", "canceled"),
    ("skipped", "skipped"),
    ("manual", "manual"),
    ("pending", "pending"),
    ("created", "pending"),
    ("preparing", "pending"),
    ("waiting_for_resource", "pending"),
    ("waiting_for_callback", "pending"),
    ("scheduled", "pending"),
];

impl GitLab {
    /// Every page of a GitLab listing of `whose` repos, `path_of` naming each page's path. A
    /// first page `missing` recognises is `None`: there is no such owner to list.
    fn paged(
        &self,
        caller: &Caller,
        whose: &str,
        missing: impl Fn(&Reply) -> bool,
        path_of: impl Fn(usize) -> String,
    ) -> Result<Option<Vec<Value>>, ForgeError> {
        let mut out = Vec::new();
        let mut page = 1;
        loop {
            let path = path_of(page);
            let found = self
                .0
                .found(caller, &path, "GitLab API call", |answer| {
                    page == 1 && missing(answer)
                })
                .map_err(|e| {
                    let said = format!("listing repos for {whose} failed: {e}");
                    e.reworded(said)
                })?;
            let Some(batch) = found else {
                return Ok(None);
            };
            let items = batch.as_array().cloned().unwrap_or_default();
            if items.is_empty() {
                break;
            }
            let short = items.len() < 100;
            out.extend(items);
            if short {
                break;
            }
            page += 1;
        }
        Ok(Some(out))
    }
}

/// Whether GitLab answered that no group has the name asked: a `404` by its status
/// ([`refusal`], #10232), never one the message of another failure quotes, nor `glab`'s bare
/// `HTTP 404` (#10346).
fn no_such_group(answer: &Reply) -> bool {
    refusal(answer) == Some(404)
}

/// **The status GitLab refused a read with** (#10232): the one the transport saw, else the one
/// `glab` says last on its line after GitLab's message, `(HTTP 404)`. A `5xx` whose message
/// quotes a `404` is a `5xx`. The bare `glab: HTTP 404` is none: `glab` says it of an answer
/// that names no message, a proxy's page, and the reads that ask this take a refusal for less
/// protection, so they fail on it. Only that last line is judged (#10261): an earlier line that
/// quotes `(HTTP 404)` does not make a bare one GitLab's.
fn refusal(answer: &Reply) -> Option<u16> {
    answer.refused_in_words()
}

/// Whether GitLab refused the sign-in a read of the project's protected branch rules (#9296):
/// `401` or `403`, which it answers a sign-in below Maintainer. A `403` that spent the rate limit
/// is not it, and without a status only `glab`'s own `(HTTP 401)` or `(HTTP 403)`, last on its line
/// ([`refusal`]), is.
fn rules_refused(answer: &Reply) -> bool {
    match answer.status {
        Some(_) => matches!(answer.failure(), Failure::Auth | Failure::Forbidden),
        None => matches!(refusal(answer), Some(401 | 403)),
    }
}

/// Whether GitLab would not show the sign-in a group's protected branch rules (#10084,
/// #10188): `401` or `403` (below the role the list needs), or a `404`, which GitLab answers
/// where the group's list is not there to read (a tier or an edition without it, or a group the
/// sign-in may not see). Either way the rules are unread, never "none". As [`rules_refused`]
/// does, it reads the status alone where the transport saw one, so a `5xx` whose body quotes a
/// `404` is a failure; without a status, only `glab`'s own `(HTTP 401)`, `(HTTP 403)` or
/// `(HTTP 404)`, last on its line ([`refusal`]), is it, never GitLab's words in a body.
fn group_rules_unread(answer: &Reply) -> bool {
    match answer.status {
        Some(_) => matches!(
            answer.failure(),
            Failure::Auth | Failure::Forbidden | Failure::NotFound
        ),
        None => matches!(refusal(answer), Some(401 | 403 | 404)),
    }
}

/// **Every protected branch rule `owner` holds** (`projects/{path}` or `groups/{path}`, #9296,
/// #10084), a page at a time, to where GitLab's `x-next-page` says the list ends
/// ([`lock::next_page`], #10046): never a page shorter than the one asked, which a host may
/// serve, and never a full page with nothing said. A list that runs past [`lock::PAGES`] pages
/// is an error too. `None` where GitLab will not show the sign-in the list, as `unread` reads
/// its first page's answer; a later page's failure of any kind is an error.
fn protected_rules(
    asker: &Asker,
    caller: &Caller,
    owner: &str,
    doing: &str,
    unread: fn(&Reply) -> bool,
) -> Result<Option<Vec<Value>>, ForgeError> {
    let mut all = Vec::new();
    for page in 1..=lock::PAGES + 1 {
        let api = format!(
            "{owner}/protected_branches?per_page={}&page={page}",
            lock::PER_PAGE
        );
        let answer = asker.sent(caller, &Call::get(&api, LIST_TIMEOUT), doing)?;
        if !answer.ok() {
            if page == 1 && unread(&answer) {
                return Ok(None);
            }
            return Err(ForgeError::answered(
                &answer,
                format!("{doing} failed ({api}): {}", answer.said(Kind::GitLab)),
            ));
        }
        let Value::Array(rules) = super::parse_reply(Kind::GitLab, &answer, &api)? else {
            return Err(ForgeError::new(format!("{doing}: GitLab answered no list")));
        };
        let ends = lock::next_page(lock::x_next_page(&answer.headers), page, rules.len())
            .map_err(|why| ForgeError::new(format!("{doing}: {why}")))?;
        if page > lock::PAGES && !rules.is_empty() {
            break;
        }
        all.extend(rules);
        if ends {
            return Ok(Some(all));
        }
    }
    Err(ForgeError::new(format!(
        "{doing}: GitLab listed more than {} pages of rules, more than purlis reads",
        lock::PAGES
    )))
}

/// **What `branch`'s own `protected` says** (`repository/branches/{branch}`, which a Developer
/// reads, and which GitLab works out from every rule that applies): a name not made yet is
/// [`BranchRules::Unreadable`], since nothing then says whether a rule covers it.
fn branch_flag(
    asker: &Asker,
    caller: &Caller,
    path: &str,
    branch: &str,
) -> Result<BranchRules, ForgeError> {
    let api = format!(
        "projects/{}/repository/branches/{}",
        quote(path),
        quote(branch)
    );
    let doing = format!("reading whether {branch} is protected in {path}");
    let Some(record) = asker.found(caller, &api, &doing, no_branch)? else {
        return Ok(BranchRules::Unreadable);
    };
    match record["protected"].as_bool() {
        Some(true) => Ok(BranchRules::Protected),
        Some(false) => Ok(BranchRules::Open),
        None => Err(ForgeError::new(format!(
            "{doing}: GitLab did not say whether it is protected"
        ))),
    }
}

/// **The last word before a branch in a group reads open** (#10188, item 3): every rule list
/// was read whole and none covers `branch`, but an instance may hide a group rule from the
/// sign-in in place of refusing the list. So the branch's own `protected`, which GitLab works
/// out from every rule that applies, is asked: a branch already made that says `true` is
/// [`BranchRules::Protected`], and a name not made yet (a `404`) stays open, since no rule the
/// sign-in can see covers it. A failed read is an error.
fn open_unless_flagged(
    asker: &Asker,
    caller: &Caller,
    path: &str,
    branch: &str,
) -> Result<BranchRules, ForgeError> {
    match branch_flag(asker, caller, path, branch)? {
        BranchRules::Unreadable => Ok(BranchRules::Open),
        said => Ok(said),
    }
}

/// Whether any of the protected branch `rules` names `branch`, matched as GitLab matches a
/// wildcard ([`crate::forge::held::wildcard_matches`]). A rule that names nothing cannot be
/// matched, and is an error.
fn covers(rules: &[Value], branch: &str, doing: &str) -> Result<bool, ForgeError> {
    let mut covered = false;
    for rule in rules {
        let name = rule["name"]
            .as_str()
            .filter(|name| !name.is_empty())
            .ok_or_else(|| ForgeError::new(format!("{doing}: a rule names no branch")))?;
        covered |= crate::forge::held::wildcard_matches(name, branch);
    }
    Ok(covered)
}

/// Whether GitLab answered that no branch has the name asked (#10209): with a status, only a
/// `404`; without one, only `glab`'s own `(HTTP 404)`, last on its line ([`refusal`]). Never
/// GitLab's words in a body alone: a `5xx` whose body quotes a `404` (a proxy's page), or a
/// branch named `fix-404` whose read failed, is a failure, an error, not none.
fn no_branch(answer: &Reply) -> bool {
    refusal(answer) == Some(404)
}

/// Whether GitLab answered that the merge request has no car on a merge train: a `404`, read
/// as [`no_branch`] reads one, since the train's API answers a request on no train with it.
fn no_car(answer: &Reply) -> bool {
    no_branch(answer)
}

/// One GitLab repo as a neutral record (Python's `_normalize`). Its name is its `path`, the
/// name in its URL, else its display `name`.
fn normalize(raw: &Value) -> RepoRecord {
    let name = Some(listed_str(raw, "path"))
        .filter(|p| !p.is_empty())
        .unwrap_or_else(|| listed_str(raw, "name"));
    RepoRecord {
        id: listed_id(raw),
        name,
        path_with_namespace: listed_str(raw, "path_with_namespace"),
        default_branch: listed_branch(raw),
        description: listed_description(raw),
        web_url: listed_str(raw, "web_url"),
        ssh_url: listed_str(raw, "ssh_url_to_repo"),
        topics: listed_topics(raw),
        forge: Kind::GitLab,
    }
}

/// The [`State`] a GitLab merge request record says. A merged MR names its squash commit, else
/// its merge commit; a fast-forward merge names neither.
fn state_of(record: &Value, doing: &str) -> Result<State, ForgeError> {
    match record["state"].as_str().unwrap_or("") {
        "opened" | "locked" => Ok(State::Open),
        "closed" => Ok(State::Closed),
        "merged" => Ok(State::Merged {
            commit: commit_named(record, "squash_commit_sha")
                .or_else(|| commit_named(record, "merge_commit_sha")),
        }),
        _ => Err(unknown_state(record, doing)),
    }
}

impl Repos for GitLab {
    fn owned(&self, caller: &Caller, owner: &Owner) -> Result<Vec<RepoRecord>, ForgeError> {
        let owner = owner.as_str();
        let enc = quote(owner);
        let group = format!("GitLab group '{owner}'");
        // `with_shared=false`: a project another namespace shared into the group is not the
        // group's, and GitLab lists it unless asked not to (`doc/api/groups.md`).
        let listed = self.paged(caller, &group, no_such_group, |page| {
            format!(
                "groups/{enc}/projects?per_page=100&page={page}&include_subgroups=true\
                 &archived=false&with_shared=false"
            )
        })?;
        let raw = match listed {
            Some(raw) => raw,
            // A user namespace is no group, and its own listing has the same record shape, as
            // a GitHub personal account's has. Only a not-found answer falls back.
            None => {
                let user = format!("GitLab user '{owner}' (no group has that name)");
                self.paged(
                    caller,
                    &user,
                    |_| false,
                    |page| format!("users/{enc}/projects?per_page=100&page={page}&archived=false"),
                )?
                .unwrap_or_default()
            }
        };
        Ok(raw.iter().map(normalize).collect())
    }

    fn reachable(&self, caller: &Caller, owner: &Owner) -> Result<Vec<RepoRecord>, ForgeError> {
        let group = format!("GitLab group '{}'", owner.as_str());
        let raw = self
            .paged(
                caller,
                &group,
                |_| false,
                |page| format!("projects?membership=true&archived=false&per_page=100&page={page}"),
            )?
            .unwrap_or_default();
        Ok(raw
            .iter()
            .map(normalize)
            .filter(|r| owner.holds(r))
            .collect())
    }

    fn top_level(
        &self,
        caller: &Caller,
        repo: &RepoRecord,
        git_ref: Option<&str>,
    ) -> Result<Vec<String>, ForgeError> {
        let Some(ForgeRef(id)) = &repo.id else {
            return Err(ForgeError::new(format!(
                "GitLab gave no id for {}, so its tree cannot be listed",
                repo.path_with_namespace
            )));
        };
        let rid = quote(id);
        let ref_q = git_ref
            .filter(|r| !r.is_empty())
            .map(|r| format!("&ref={}", quote(r)))
            .unwrap_or_default();
        let mut out = Vec::new();
        let mut page = 1;
        loop {
            let path = format!("projects/{rid}/repository/tree?per_page=100&page={page}{ref_q}");
            let batch = self.0.strict_call(
                caller,
                &Call::get(path, LIST_TIMEOUT).keepable(),
                "GitLab API call",
            )?;
            let items = batch.as_array().cloned().unwrap_or_default();
            if items.is_empty() {
                break;
            }
            let short = items.len() < 100;
            out.extend(items.iter().map(|e| {
                e.get("name")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string()
            }));
            if short {
                break;
            }
            page += 1;
        }
        // GitLab lists a tree's folders before its files; the contract's order is the names'.
        out.sort_unstable();
        Ok(out)
    }

    fn about(&self, caller: &Caller, repo: &RepoRecord) -> Result<About, ForgeError> {
        let path = repo.path_with_namespace.as_str();
        let api = format!("projects/{}", quote(path));
        let doing = format!("reading {path}");
        let answer = self.0.ask(caller, &holding_secrets(api), &doing)?;
        let visibility = answer["visibility"]
            .as_str()
            .and_then(Visibility::parse)
            .ok_or_else(|| ForgeError::new(format!("{doing}: GitLab named no visibility")))?;
        // `issues_access_level` is `disabled`, `private` (members only) or `enabled`; the older
        // `issues_enabled` says only whether they are on. A member of the repo has an access
        // level in `permissions`, given on the repo itself (`project_access`, GitLab's word) or
        // through its group.
        let member = ["project_access", "group_access"].iter().any(|via| {
            answer["permissions"][via]["access_level"]
                .as_u64()
                .is_some()
        });
        let issues = match answer["issues_access_level"].as_str() {
            _ if answer["archived"].as_bool() == Some(true) => Issues::Archived,
            Some("disabled") => Issues::Off,
            _ if answer["issues_enabled"].as_bool() == Some(false) => Issues::Off,
            Some("private") if !member => Issues::NoRight,
            _ => Issues::Open,
        };
        // Named `pre_receive_secret_detection_enabled` before GitLab 18.0, and in the answer
        // only for an account that may change it.
        let push_protection = PushProtection::of(
            answer["secret_push_protection_enabled"]
                .as_bool()
                .or_else(|| answer["pre_receive_secret_detection_enabled"].as_bool()),
        );
        // Reporter (20) and above may triage issues, Developer (30) and above may push. A
        // `permissions` block with neither access is a stranger's answer; none at all says
        // nothing.
        let access_at_least = |least: u64| {
            answer
                .get("permissions")
                .filter(|p| p.is_object())
                .map(|p| {
                    ["project_access", "group_access"]
                        .iter()
                        .filter_map(|via| p[via]["access_level"].as_u64())
                        .any(|level| level >= least)
                })
        };
        let can_push = access_at_least(30);
        let can_triage = access_at_least(20);
        Ok(About {
            visibility,
            issues,
            push_protection,
            can_push,
            can_triage,
            uploads_need_sign_in: answer["enforce_auth_checks_on_uploads"].as_bool(),
        })
    }
}

impl WorkItems for GitLab {
    fn list(
        &self,
        caller: &Caller,
        path: &str,
        since: super::backend::Since<'_>,
    ) -> Result<super::backend::ItemPage, ForgeError> {
        GitLab::list(self, caller, path, since)
    }

    fn milestone_progress(
        &self,
        caller: &Caller,
        path: &str,
        all: bool,
    ) -> Result<super::backend::Milestones, ForgeError> {
        GitLab::milestone_progress(self, caller, path, all)
    }

    fn create(
        &self,
        caller: &Caller,
        path: &str,
        new: &NewWorkItem,
    ) -> Result<crate::work::WorkItem, ForgeError> {
        let mut fields = vec![
            Field::text("title", &new.title),
            Field::text("description", &new.body),
        ];
        if let Some(ws) = &new.workspace_label {
            fields.push(Field::text(
                "labels",
                &super::backend::workspace_label(Kind::GitLab, ws),
            ));
        }
        let doing = format!("opening an issue in {path}");
        let call = Call::write(
            Method::Post,
            format!("projects/{}/issues", quote(path)),
            fields,
        );
        let issue = self.0.ask(caller, &call, &doing)?;
        item_of(&issue, Some(&new.title), &doing)
    }

    fn read(
        &self,
        caller: &Caller,
        path: &str,
        number: u64,
    ) -> Result<crate::work::WorkItem, ForgeError> {
        self.read_item(caller, path, number)
    }

    /// `PUT projects/{path}/issues/{iid}` with the fields the change names. A milestone is
    /// listed by its `iid` and set by its instance-wide `id`, so naming one first asks
    /// `GET projects/{path}/milestones?iids[]=<iid>` (the brackets percent-encoded) for it. A
    /// change that names nothing sends no `PUT`: the issue is read instead.
    fn update(
        &self,
        caller: &Caller,
        path: &str,
        number: u64,
        change: &super::backend::ItemChange,
    ) -> Result<crate::work::WorkItem, ForgeError> {
        let doing = format!("changing issue #{number} of {path}");
        if *change == super::backend::ItemChange::default() {
            // A change that names nothing is no write: GitLab would be sent an empty `PUT`.
            let issue = self.0.ask(
                caller,
                &Call::get(
                    format!("projects/{}/issues/{number}", crate::forge::quote(path)),
                    LIST_TIMEOUT,
                )
                .keepable(),
                &doing,
            )?;
            let mut item = item_of(&issue, None, &doing)?;
            item.assignees = assignees_of(&issue);
            return Ok(item);
        }
        let milestone_id = match change.milestone {
            Some(Some(iid)) => Some(Some(self.milestone_id(caller, path, iid, &doing)?)),
            Some(None) => Some(None),
            None => None,
        };
        let issue = self.update_issue_answer(
            caller,
            path,
            number,
            &work::IssueEdit {
                title: change.title.clone(),
                description: change.body.clone(),
                state_event: change.state.map(|state| {
                    match state {
                        crate::work::State::Open => "reopen",
                        crate::work::State::Closed => "close",
                    }
                    .to_string()
                }),
                labels: change.labels.clone(),
                milestone_id,
            },
        )?;
        let mut item = item_of(&issue, None, &doing)?;
        item.assignees = assignees_of(&issue);
        Ok(item)
    }

    /// `GET projects/{path}/issues?search=`, which matches the words in an issue's title and
    /// description, open and closed alike. The words are one percent-encoded value.
    fn search(
        &self,
        caller: &Caller,
        path: &str,
        words: &str,
        limit: u8,
    ) -> Result<Vec<crate::work::WorkItem>, ForgeError> {
        let doing = format!("searching the issues of {path}");
        let call = Call::get(
            format!(
                "projects/{}/issues?search={}&per_page={limit}",
                quote(path),
                quote(words)
            ),
            LIST_TIMEOUT,
        );
        let answer = self.0.ask(caller, &call, &doing)?;
        let Some(issues) = answer.as_array() else {
            return Err(ForgeError::new(format!(
                "{doing}: GitLab answered no list of issues"
            )));
        };
        issues
            .iter()
            .take(usize::from(limit))
            .map(|issue| item_of(issue, None, &doing))
            .collect()
    }

    fn add_comment(
        &self,
        caller: &Caller,
        path: &str,
        number: u64,
        body: &str,
    ) -> Result<String, ForgeError> {
        let api = format!("projects/{}/issues/{number}/notes", quote(path));
        let doing = format!("commenting on issue #{number} in {path}");
        let call = Call::write(Method::Post, api, vec![Field::text("body", body)]);
        let record = self.0.ask(caller, &call, &doing)?;
        // A note's answer names no page of its own, so it is named by its issue and its id.
        match record["id"].as_u64() {
            Some(id) => Ok(format!("{path}#{number}, note {id}")),
            None => Err(ForgeError::new(format!("{doing}: the answer named no id"))),
        }
    }
}

/// GitLab's answer for an issue, in the neutral model: its key, ids, title, state, labels and
/// milestone. A title it leaves out is `sent`, the one charter sent; with none sent, an answer
/// with no title is malformed, as GitHub's is.
fn item_of(
    issue: &serde_json::Value,
    sent: Option<&str>,
    doing: &str,
) -> Result<crate::work::WorkItem, ForgeError> {
    let url = issue["web_url"].as_str().unwrap_or_default().to_string();
    let iid = issue["iid"].as_u64();
    // The path as GitLab spells it, from its own full reference: `group/sub/repo#12`.
    let full = issue["references"]["full"].as_str().unwrap_or_default();
    let place = full.rsplit_once('#').map(|(place, _)| place);
    let host = crate::work::key::page_of(&url).map(|(host, _)| host);
    let (Some(iid), Some(place), Some(host)) = (iid, place, host) else {
        return Err(ForgeError::new(format!(
            "{doing}: GitLab's answer names no page and reference purlis can key the issue by"
        )));
    };
    let key = crate::work::TrackerKey::gitlab_issue(&host, place, iid)
        .map_err(|why| ForgeError::new(format!("{doing}: {why}")))?;
    // GitHub's answer without a title is refused as malformed. GitLab's is read field by field:
    // a title it leaves out of a create's answer is the one charter sent, and a read's is refused.
    let Some(title) = issue["title"].as_str().or(sent) else {
        return Err(ForgeError::new(format!(
            "{doing}: GitLab's answer names no title"
        )));
    };
    let mut item = crate::work::WorkItem::new(key, crate::work::Kind::Issue, title);
    item.forge_ref = issue["id"].as_u64().map(|id| ForgeRef(id.to_string()));
    item.url = url;
    item.body = issue["description"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    item.state = crate::work::State::of_forge(issue["state"].as_str().unwrap_or_default());
    item.labels = issue["labels"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|l| l.as_str().map(str::to_string))
        .collect();
    let milestone = &issue["milestone"];
    item.milestone = milestone["title"].as_str().map(|title| {
        crate::work::Milestone::of_forge(
            milestone["id"].as_u64().map(|id| ForgeRef(id.to_string())),
            title,
            milestone["due_date"].as_str(),
        )
    });
    Ok(item)
}

/// The usernames of the people GitLab's answer for an issue assigns it to.
fn assignees_of(issue: &Value) -> Vec<String> {
    issue["assignees"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| a["username"].as_str().map(str::to_string))
        .collect()
}

/// The merge request `record` is, as a [`Request`]: its number, page, state and head commit.
fn request_of(record: &Value, doing: &str) -> Result<Request, ForgeError> {
    let pr = pr_of(record, "iid", "web_url", doing)?;
    let head = record["sha"]
        .as_str()
        .filter(|sha| !sha.is_empty())
        .ok_or_else(|| format!("{doing}: the forge named no head commit"))?;
    Ok(Request {
        number: pr.number,
        url: pr.url,
        state: state_of(record, doing)?,
        head: head.to_string(),
        base: record["target_branch"].as_str().map(str::to_owned),
        mergeable: mergeable_of(record),
    })
}

/// **How a merge request merges, as GitLab's own record says** (M2, R-287, D28.32): its
/// `has_conflicts`, then its `detailed_merge_status` (GitLab 15.6 and later). Anything else,
/// a status still being worked out among them, is not known.
fn mergeable_of(record: &Value) -> super::pr::Mergeable {
    use super::pr::Mergeable;
    if record["has_conflicts"] == Value::Bool(true) {
        return Mergeable::Conflicts;
    }
    match record["detailed_merge_status"].as_str() {
        Some("conflict") => Mergeable::Conflicts,
        Some("mergeable") if record["has_conflicts"] == Value::Bool(false) => Mergeable::Clean,
        _ => Mergeable::Unknown,
    }
}

impl Requests for GitLab {
    fn open_or_update(
        &self,
        caller: &Caller,
        path: &str,
        head: &str,
        base: &str,
        title: &str,
        body: &str,
    ) -> Result<Opened, ForgeError> {
        let mrs = format!("projects/{}/merge_requests", quote(path));
        let lookup = format!(
            "{mrs}?state=opened&source_branch={}&target_branch={}&per_page=100",
            quote(head),
            quote(base)
        );
        let doing = format!("looking for an open merge request from {head} into {base}");
        let found = self
            .0
            .ask(caller, &Call::get(&lookup, LIST_TIMEOUT).keepable(), &doing)?;
        let call = match own_mr(&found) {
            Some(open) => {
                let mr = pr_of(open, "iid", "web_url", &doing)?;
                if !is_ours(head, open.get("description").and_then(Value::as_str)) {
                    return Ok(Opened {
                        pr: mr,
                        ours: false,
                    });
                }
                Call::write(
                    Method::Put,
                    format!("{mrs}/{}", mr.number),
                    vec![
                        Field::text("title", title),
                        Field::text("description", body),
                    ],
                )
            }
            None => Call::write(
                Method::Post,
                mrs,
                vec![
                    Field::text("source_branch", head),
                    Field::text("target_branch", base),
                    Field::text("title", title),
                    Field::text("description", body),
                ],
            ),
        };
        let doing = format!("opening a merge request from {head} into {base}");
        let pr = pr_of(
            &self.0.ask(caller, &call, &doing)?,
            "iid",
            "web_url",
            &doing,
        )?;
        Ok(Opened { pr, ours: true })
    }

    fn open_draft(
        &self,
        caller: &Caller,
        path: &str,
        head: &str,
        base: &str,
        title: &str,
        body: &str,
    ) -> Result<Pr, ForgeError> {
        let call = Call::write(
            Method::Post,
            format!("projects/{}/merge_requests", quote(path)),
            vec![
                Field::text("source_branch", head),
                Field::text("target_branch", base),
                Field::text("title", &format!("Draft: {title}")),
                Field::text("description", body),
            ],
        );
        let doing = format!("opening a draft merge request from {head} into {base}");
        pr_of(
            &self.0.ask(caller, &call, &doing)?,
            "iid",
            "web_url",
            &doing,
        )
    }

    fn open_draft_from_fork(
        &self,
        caller: &Caller,
        _path: &str,
        fork: &Fork,
        branch: &str,
        base: &str,
        title: &str,
        body: &str,
    ) -> Result<Pr, ForgeError> {
        let doing = format!(
            "opening a draft merge request from {}:{branch} into {base}",
            fork.path()
        );
        // GitLab opens a fork's merge request on the fork, into the project it names by id.
        let Some(ForgeRef(into)) = fork.parent() else {
            return Err(ForgeError::new(format!(
                "{doing}: GitLab named no project the fork is of"
            )));
        };
        let call = Call::write(
            Method::Post,
            format!("projects/{}/merge_requests", quote(fork.path())),
            vec![
                Field::text("source_branch", branch),
                Field::text("target_branch", base),
                Field::text("title", &format!("Draft: {title}")),
                Field::text("description", body),
                Field::typed("target_project_id", into),
            ],
        );
        pr_of(
            &self.0.ask(caller, &call, &doing)?,
            "iid",
            "web_url",
            &doing,
        )
    }

    fn by_head_from_fork(
        &self,
        caller: &Caller,
        path: &str,
        fork: &Fork,
        branch: &str,
    ) -> Result<Option<Request>, ForgeError> {
        let api = format!(
            "projects/{}/merge_requests?source_branch={}&state=all&per_page=100",
            quote(path),
            quote(branch)
        );
        let doing = format!(
            "finding the merge request from {}:{branch} in {path}",
            fork.path()
        );
        let listing = self
            .0
            .ask(caller, &Call::get(&api, LIST_TIMEOUT).keepable(), &doing)?;
        // GitLab matches `source_branch` by name across every fork, so only one from this fork
        // is the person's. Newest first, as GitLab lists them.
        let fork_id = fork.id().0.parse::<u64>().ok();
        let found = listing.as_array().and_then(|all| {
            all.iter().find(|mr| {
                fork_id.is_some() && mr.get("source_project_id").and_then(Value::as_u64) == fork_id
            })
        });
        let full = listing.as_array().is_some_and(|all| all.len() >= 100);
        if found.is_none() && full {
            return Err(ForgeError::new(format!(
                "{doing}: a hundred merge requests from other forks share this branch name, and \
                 purlis reads no further"
            )));
        }
        let Some(record) = found else {
            return Ok(None);
        };
        request_of(record, &doing).map(Some)
    }

    /// The merge request's `sha` and `target_branch`; it squashes as its `squash_on_merge`
    /// says, which the project's squash option sets, or its own `squash` where that is absent.
    fn head(&self, caller: &Caller, path: &str, pr: &Pr) -> Result<HeadAt, ForgeError> {
        let api = format!("projects/{}/merge_requests/{}", quote(path), pr.number);
        let doing = format!("reading merge request !{}'s head in {path}", pr.number);
        let record = self
            .0
            .ask(caller, &Call::get(&api, LIST_TIMEOUT).keepable(), &doing)?;
        let sha = record["sha"]
            .as_str()
            .filter(|sha| is_object_name(sha))
            .ok_or_else(|| ForgeError::new(format!("{doing}: GitLab named no head commit")))?;
        let base = record["target_branch"]
            .as_str()
            .filter(|base| !base.is_empty())
            .ok_or_else(|| ForgeError::new(format!("{doing}: GitLab named no target branch")))?;
        let title = record["title"]
            .as_str()
            .ok_or_else(|| ForgeError::new(format!("{doing}: GitLab named no title")))?;
        let author = record["author"]["username"]
            .as_str()
            .filter(|login| !login.is_empty())
            .ok_or_else(|| ForgeError::new(format!("{doing}: GitLab named no author")))?;
        Ok(HeadAt {
            sha: sha.to_owned(),
            base: base.to_owned(),
            title: title.to_owned(),
            author: author.to_owned(),
            squash: record["squash_on_merge"]
                .as_bool()
                .or_else(|| record["squash"].as_bool())
                .unwrap_or(false),
            // A closed, merged or locked (being merged) request is no conflict (#9845, #9949):
            // it is settled.
            conflicts: !matches!(
                record["state"].as_str(),
                Some("closed" | "merged" | "locked")
            ) && mergeable_of(&record) == super::pr::Mergeable::Conflicts,
            from: super::pr::HeadBranch::of(
                record["target_project_id"].as_u64(),
                record["source_project_id"].as_u64(),
                record["source_branch"].as_str(),
            ),
        })
    }

    fn lock_facts(&self, caller: &Caller, path: &str, publishing: &[String]) -> super::lock::Facts {
        lock::facts(&self.0, caller, path, publishing)
    }

    /// GitLab's own judgement of the branch (Q252): `protected` on
    /// `repository/branches/{branch}`, which GitLab computes from every protected branch rule,
    /// wildcards (`release/*`) included. A 404 is no such branch, so none ([`no_branch`]); a
    /// reply with no `protected` is an error, so unknown.
    ///
    /// What this cannot see: a protected branch that lets developers merge still reads as
    /// protecting it.
    fn ruleset_protects(
        &self,
        caller: &Caller,
        path: &str,
        branch: &str,
    ) -> Result<bool, ForgeError> {
        let api = format!(
            "projects/{}/repository/branches/{}",
            quote(path),
            quote(branch)
        );
        let doing = format!("reading whether {branch} is protected in {path}");
        let Some(record) = self.0.found_call(
            caller,
            &Call::get(&api, LIST_TIMEOUT).keepable(),
            &doing,
            no_branch,
        )?
        else {
            return Ok(false);
        };
        record["protected"].as_bool().ok_or_else(|| {
            ForgeError::new(format!(
                "{doing}: GitLab did not say whether it is protected"
            ))
        })
    }

    /// **Whether a protected branch rule of the project covers `branch`** (#9296), made yet or
    /// not: `protected_branches` lists the project's rules, and each name is matched as GitLab
    /// matches it ([`crate::forge::held::wildcard_matches`]: `*` stands for any run of
    /// characters, slashes included). Any rule counts, whoever it lets push: a protected branch
    /// gets the project's protected variables and runners.
    ///
    /// The list is read a page at a time, to where GitLab's `x-next-page` says it ends
    /// ([`protected_rules`], #10046), and a rule that names nothing cannot be matched: each
    /// list read in part is an error, so the push is refused, never let through.
    ///
    /// **A project in a group** (#10046, #10084) may answer to protected branch rules its group
    /// sets (Premium), which the project's list may leave out. So a branch no rule of the
    /// project's covers is matched against the rules of its group and of each group above it
    /// (`groups/{path}/protected_branches`, every page), and is `Open` only where every one of
    /// those lists was read whole and none covers it: a chat makes a new branch there as it
    /// does in a user's own project. Even then a branch already made is asked its own
    /// `protected` first ([`open_unless_flagged`], #10188), in case an instance hid a group
    /// rule in place of refusing the list. Where a group's list is unread (`401`, `403`, or a
    /// `404`, read by the status alone where there is one: an edition or a tier without it, a
    /// sign-in below the role it needs, a group it may not see), the branch is read by its own
    /// `protected`, which GitLab works out from every rule that applies to it; a name not made
    /// yet has none, and is [`BranchRules::Unreadable`], which the route refuses. Never `Open`
    /// on the project's list alone.
    ///
    /// **So most subgroup projects still make no new branch** (#10188, item 6). GitLab keeps
    /// group protected branches on top-level groups only, and reading a group's list takes a
    /// high role in it (Owner, on the versions documented): a subgroup's own list and a list
    /// the sign-in's role does not reach are unread, and a new name there is refused. That
    /// fails closed; a branch already made is still answered by its own flag.
    ///
    /// **A sign-in that may not read the rules** (GitLab answers `401` or `403` on
    /// `protected_branches` below Maintainer) is not an error: the branch's own `protected`
    /// answers in the same way, for a project in a group or not (#9851). Any other failure (a
    /// `5xx`, a timeout, a rate limit, an answer of the wrong shape) stays an error.
    fn forge_protects_branch(
        &self,
        caller: &Caller,
        path: &str,
        branch: &str,
    ) -> Result<BranchRules, ForgeError> {
        let project = format!("projects/{}", quote(path));
        let doing = format!("reading the protected branches of {path}");
        let Some(rules) = protected_rules(&self.0, caller, &project, &doing, rules_refused)? else {
            return branch_flag(&self.0, caller, path, branch);
        };
        if covers(&rules, branch, &doing)? {
            return Ok(BranchRules::Protected);
        }
        let doing = format!("reading which group {path} is in");
        let answer = self.0.ask(caller, &holding_secrets(&project), &doing)?;
        let Some(group) = lock::group_of(&answer["namespace"])
            .map_err(|why| ForgeError::new(format!("{doing}: {why}")))?
        else {
            return Ok(BranchRules::Open);
        };
        // The group and each group above it, from the top: a rule any of them sets may cover
        // the branch, and one whose list is unread leaves the branch to its own `protected`.
        let groups = lock::groups_from_the_top(&group.name)
            .map_err(|why| ForgeError::new(format!("{doing}: {why}")))?;
        for at in groups {
            let owner = format!("groups/{}", quote(&at));
            let doing = format!("reading the protected branches of the group {at}");
            let Some(rules) = protected_rules(&self.0, caller, &owner, &doing, group_rules_unread)?
            else {
                return branch_flag(&self.0, caller, path, branch);
            };
            if covers(&rules, branch, &doing)? {
                return Ok(BranchRules::Protected);
            }
        }
        open_unless_flagged(&self.0, caller, path, branch)
    }

    fn state(&self, caller: &Caller, path: &str, pr: &Pr) -> Result<State, ForgeError> {
        let api = format!("projects/{}/merge_requests/{}", quote(path), pr.number);
        let doing = format!("reading merge request !{} of {path}", pr.number);
        let record = self
            .0
            .ask(caller, &Call::get(&api, LIST_TIMEOUT).keepable(), &doing)?;
        state_of(&record, &doing)
    }

    fn body(&self, caller: &Caller, path: &str, pr: &Pr) -> Result<String, ForgeError> {
        let api = format!("projects/{}/merge_requests/{}", quote(path), pr.number);
        let doing = format!(
            "reading merge request !{}'s description in {path}",
            pr.number
        );
        let record = self
            .0
            .ask(caller, &Call::get(&api, LIST_TIMEOUT).keepable(), &doing)?;
        // GitLab answers `"description": null` for a merge request opened with none.
        Ok(record["description"]
            .as_str()
            .unwrap_or_default()
            .to_string())
    }

    fn set_body(&self, caller: &Caller, path: &str, pr: &Pr, body: &str) -> Result<(), ForgeError> {
        let api = format!("projects/{}/merge_requests/{}", quote(path), pr.number);
        let doing = format!(
            "writing merge request !{}'s description in {path}",
            pr.number
        );
        let call = Call::write(Method::Put, api, vec![Field::text("description", body)]);
        self.0.ask(caller, &call, &doing).map(|_| ())
    }

    fn recently_closed(
        &self,
        caller: &Caller,
        path: &str,
        asking: super::pr::Asking,
    ) -> Result<super::pr::Polled<Vec<super::pr::Closed>>, ForgeError> {
        let doing = format!("reading the requests that closed lately in {path}");
        let call = super::closed::asked(super::closed::call(Kind::GitLab, path, None)?, asking);
        let reply = self.0.sent(caller, &call, &doing)?;
        super::closed::read(Kind::GitLab, &reply, &doing)
    }

    /// GitLab's list of merge requests says how each merges already (D28.32), so this read is
    /// never made of it.
    fn open_mergeability(
        &self,
        _caller: &Caller,
        path: &str,
    ) -> Result<Vec<super::pr::Merging>, ForgeError> {
        Err(ForgeError::new(format!(
            "reading how the open requests of {path} merge: GitLab's list of merge requests \
             says it, and it is not read again"
        )))
    }

    fn by_head(
        &self,
        caller: &Caller,
        path: &str,
        branch: &str,
    ) -> Result<Option<Request>, ForgeError> {
        let api = format!(
            "projects/{}/merge_requests?source_branch={}&state=all&per_page=100",
            quote(path),
            quote(branch)
        );
        let doing = format!("finding the merge request from {branch} in {path}");
        let listing = self
            .0
            .ask(caller, &Call::get(&api, LIST_TIMEOUT).keepable(), &doing)?;
        // GitLab matches `source_branch` by name across forks too, so only an MR from the
        // project itself is this member's.
        let found = own_mr(&listing);
        // A full page with none of the project's own is a page charter could not see past,
        // which is not "no merge request".
        let full = listing.as_array().is_some_and(|all| all.len() >= 100);
        if found.is_none() && full {
            return Err(ForgeError::new(format!(
                "{doing}: a hundred merge requests from forks share this branch name, and \
                 purlis reads no further"
            )));
        }
        let Some(record) = found else {
            return Ok(None);
        };
        request_of(record, &doing).map(Some)
    }

    /// Merge when the pipeline succeeds, with `sha`. GitLab merges *at once* when told that
    /// while no pipeline is running, so the MR's pipeline is read first and a finished or
    /// missing one is `NotQueued`. A GitLab project has one merge method, so the only choice
    /// is squash, asked for only when the project always squashes.
    ///
    /// `auto_merge` where the instance says it is GitLab 17.11 or later, which brought it in
    /// (#805); `merge_when_pipeline_succeeds`, deprecated in 17.11 and still accepted in 19.4
    /// (`doc/api/merge_requests.md`, "Merge a merge request"), everywhere else, an instance that
    /// did not say included: a GitLab older than `auto_merge` ignores a parameter it does not
    /// know, so sending that one would merge at once rather than wait.
    ///
    /// **Merge trains** (#805). Since 19.1, `auto_merge` on a repo with merge trains adds the
    /// merge request to its train (`doc/api/merge_requests.md`, "Merge a merge request": the
    /// `fix_merge_api_train_bypass` change), and the answer is
    /// [`AutoMerge::JoinedTrain`]. Before 19.1 the same call merged past the train, so on a repo
    /// whose `merge_trains_enabled` is true and an instance that does not say it is 19.1 or
    /// later, the request is added to the train through the merge trains API instead
    /// ([`Self::join_train`]), and never through the merge call. A repo whose settings do not
    /// name `merge_trains_enabled` may have a train, so nothing is asked of it: the answer is an
    /// error that leaves the request to a person ([`merge_train`], #9289).
    fn request_auto_merge(
        &self,
        caller: &Caller,
        path: &str,
        pr: &Pr,
        head_sha: &str,
    ) -> Result<AutoMerge, ForgeError> {
        let project = format!("projects/{}", quote(path));
        let doing = format!("reading how {path} merges");
        let settings = self.0.ask(caller, &holding_secrets(&project), &doing)?;
        let Some(train) = self.train_of(caller, &settings) else {
            return Err(ForgeError::new(train_unknown(&doing)));
        };
        let squash = if settings["squash_option"] == "always" {
            "true"
        } else {
            "false"
        };
        let mr = format!("{project}/merge_requests/{}", pr.number);
        let doing = format!("reading !{} of {path}", pr.number);
        let record = self
            .0
            .ask(caller, &Call::get(&mr, LIST_TIMEOUT).keepable(), &doing)?;
        let pipeline = record["head_pipeline"]["status"].as_str().unwrap_or("");
        if !GITLAB_ACTIVE.contains(&pipeline) {
            return Ok(AutoMerge::NotQueued(format!(
                "!{} has no pipeline running, so there is nothing for GitLab to wait for",
                pr.number
            )));
        }
        let instance = self.instance(caller);
        let at_least = |major, minor| {
            instance
                .as_ref()
                .is_ok_and(|instance| instance.at_least(major, minor))
        };
        let has_auto_merge = at_least(17, 11);
        if train && !at_least(19, 1) {
            return self.join_train(caller, path, pr, head_sha, squash, has_auto_merge);
        }
        let flag = if has_auto_merge {
            "auto_merge"
        } else {
            "merge_when_pipeline_succeeds"
        };
        let call = Call::write(
            Method::Put,
            format!("{mr}/merge"),
            vec![
                Field::typed(flag, "true"),
                Field::typed("squash", squash),
                Field::text("sha", head_sha),
            ],
        );
        let asked = not_queued_when(
            self.0.said(caller, &call),
            |why| refused_as(why, &GITLAB_NOT_MERGEABLE),
            &format!("asking {path} to merge !{} when it passes", pr.number),
        )?;
        Ok(match asked {
            AutoMerge::Queued if train => AutoMerge::JoinedTrain,
            asked => asked,
        })
    }

    /// The repo's squash preference and the merge request's state, head, draft flag and
    /// `detailed_merge_status`; the pipelines at the head, read as `checks_at` reads them and
    /// held to `gate`; then the merge call with `sha` and **no** `auto_merge`, by the repo's own
    /// merge method, squashed when the repo squashes by default. Only `mergeable` merges:
    /// GitLab's own word that no approval, discussion, pipeline or other rule the project sets
    /// blocks it.
    ///
    /// **No pipeline at a settled head** merges only when GitLab itself skipped one there
    /// (`[ci skip]`), or the repository's twenty newest pipelines all ran on the target branch
    /// ([`Self::pipelines_expected`]).
    ///
    /// **A repo with a merge train** is never merged here: once the pipelines let it through,
    /// the merge request is added to the train at `head_sha` ([`Ready::Queued`]). **A repo that
    /// does not say whether it has one** ([`merge_train`]) is neither merged nor added to a
    /// train once the pipelines let it through: it is [`Ready::Refused`], for a person to land.
    fn merge_when_ready(
        &self,
        caller: &Caller,
        path: &str,
        pr: &Pr,
        at: &Pinned,
        gate: Gate,
    ) -> Result<Ready, ForgeError> {
        let head_sha = at.sha;
        let project = format!("projects/{}", quote(path));
        let settings = self.0.ask(
            caller,
            &holding_secrets(&project),
            &format!("reading how {path} merges"),
        )?;
        let squash = matches!(
            settings["squash_option"].as_str(),
            Some("always" | "default_on")
        );
        let mr = format!("{project}/merge_requests/{}", pr.number);
        let number = pr.number;
        let record = self.0.ask(
            caller,
            &Call::get(&mr, LIST_TIMEOUT).keepable(),
            &format!("reading !{number} of {path}"),
        )?;
        match record["state"].as_str() {
            Some("opened") => {}
            Some("merged") => return Ok(Ready::Merged),
            _ => {
                return Ok(Ready::Refused(format!(
                    "!{number} is closed without merging"
                )));
            }
        }
        if truthy(&record["draft"]) {
            return Ok(Ready::Refused(format!("!{number} is a draft")));
        }
        if record["sha"].as_str() != Some(head_sha) {
            return Ok(Ready::Refused(format!(
                "!{number} is no longer at the commit this save pushed, {head_sha}"
            )));
        }
        // Whose merge request this is, asked of GitLab at every look and for the person's merge
        // too: which one to merge is kept in a file on this machine, and GitLab is the truth.
        let source = record["source_project_id"].as_u64();
        if let Some(not_ours) = not_this_saves(
            &format!("!{number}"),
            at,
            record["source_branch"].as_str(),
            record["target_branch"].as_str(),
            record["description"].as_str(),
            source.is_some() && source == record["target_project_id"].as_u64(),
        ) {
            return Ok(not_ours);
        }
        let gate = held_to_the_forges_clock(gate, record["updated_at"].as_str());
        // The person's own "merge it as it stands" passes over the pipelines, so they are not
        // read for it; every rule GitLab itself enforces below still holds.
        if gate != Gate::Person {
            let mut skipped = false;
            let pipelines = checks::guarded(head_sha, || {
                let answer = self.pipelines_of(caller, path, number)?;
                skipped = checks::gitlab_skipped_at(&answer, head_sha);
                Ok(checks::gitlab(&answer, head_sha, number)?)
            });
            match check_gate(&pipelines, gate) {
                Gated::Go => {}
                Gated::Stop(stopped) => return Ok(stopped),
                // A pipeline GitLab skipped at this head is its own word that none will run.
                Gated::NoneRan if skipped => {}
                Gated::NoneRan => {
                    let expected = self.pipelines_expected(caller, path, &settings, &record);
                    if let Some(waits) = none_will_run(expected) {
                        return Ok(waits);
                    }
                }
            }
        }
        let status = record["detailed_merge_status"].as_str().unwrap_or("");
        match status {
            "mergeable" => {}
            "checking" | "unchecked" | "preparing" | "approvals_syncing" | "ci_still_running" => {
                return Ok(Ready::Waiting(format!(
                    "GitLab is still working out whether !{number} can merge ({status})"
                )));
            }
            "conflict" => {
                return Ok(Ready::Refused(format!(
                    "!{number} conflicts with its target branch"
                )));
            }
            "need_rebase" => {
                return Ok(Ready::Refused(format!(
                    "!{number} must be rebased onto its target branch first"
                )));
            }
            // The project requires a pipeline to pass, and none has: it may yet run, so it
            // waits. The person's merge cannot pass a rule GitLab itself enforces.
            "ci_must_pass" if gate != Gate::Person => {
                return Ok(Ready::Stalled(format!(
                    "GitLab requires a pipeline to pass before !{number} merges, and none has"
                )));
            }
            "not_approved" | "requested_changes" => {
                return Ok(Ready::Refused(format!(
                    "!{number} needs an approval first ({status})"
                )));
            }
            other => {
                return Ok(Ready::Refused(format!(
                    "GitLab says !{number} cannot merge ({})",
                    if other.is_empty() {
                        "no merge status"
                    } else {
                        other
                    }
                )));
            }
        }
        let Some(train) = self.train_of(caller, &settings) else {
            return Ok(Ready::Refused(train_unknown(&format!(
                "reading whether {path} lands through a merge train"
            ))));
        };
        if train {
            // A direct merge would skip the train. The train squashes as the repo does.
            let how = MergeAs {
                squash,
                title: None,
                message: None,
            };
            return Ok(match self.enqueue_at(caller, path, pr, head_sha, &how) {
                Ok(_) => Ready::Queued(format!(
                    "!{number} is on {path}'s merge train, which merges it in its turn"
                )),
                Err(why) => Ready::Refused(format!(
                    "{path} lands through a merge train, and GitLab would not add !{number} to \
                     it: {}",
                    why.said()
                )),
            });
        }
        let call = Call::write(
            Method::Put,
            format!("{mr}/merge"),
            vec![
                Field::typed("squash", if squash { "true" } else { "false" }),
                Field::text("sha", head_sha),
            ],
        );
        let doing = format!("merging !{number} of {path}");
        match self.0.answered(caller, &call, &doing)? {
            Ok(answer) if answer["state"] == "merged" => Ok(Ready::Merged),
            // Set to merge later instead: GitLab would then merge whatever head the branch has
            // when a pipeline passes, not the commit purlis read. Cancelled at once, as
            // `merge_at` cancels it, and asked again at the next look.
            Ok(answer) if set_to_merge_later(&answer) => {
                let cancel = Call::write(
                    Method::Post,
                    format!("{mr}/cancel_merge_when_pipeline_succeeds"),
                    Vec::new(),
                );
                let cancelled = match self.0.said(caller, &cancel) {
                    Ok(said) => said,
                    Err(no) => Err(no.said().to_string()),
                };
                Ok(match cancelled {
                    Ok(()) => Ready::Waiting(format!(
                        "GitLab set !{number} to merge later instead of merging it, and purlis \
                         cancelled that"
                    )),
                    Err(why) => Ready::Refused(format!(
                        "GitLab set !{number} to merge later instead of merging it, and purlis \
                         could not cancel that ({why}). Cancel it on GitLab: it would merge \
                         whatever the branch holds when a pipeline passes"
                    )),
                })
            }
            Ok(answer) => Ok(Ready::Refused(format!(
                "GitLab did not merge !{number} (state {:?})",
                answer["state"].as_str().unwrap_or("unknown")
            ))),
            Err(why) => Ok(Ready::Refused(why)),
        }
    }

    /// The repo's `merge_trains_enabled` ([`merge_train`]). **A repo that does not name it
    /// fails closed**: merging directly where a train may exist would skip the train.
    fn lands_through_queue(
        &self,
        caller: &Caller,
        path: &str,
        _pr: &Pr,
    ) -> Result<bool, ForgeError> {
        let repo = format!("projects/{}", quote(path));
        let doing = format!("reading whether {path} lands through a merge train");
        let settings = self.0.ask(caller, &holding_secrets(repo), &doing)?;
        self.train_of(caller, &settings)
            .ok_or_else(|| ForgeError::new(train_unknown(&doing)))
    }

    /// The merge call with `sha`, and **no** `merge_when_pipeline_succeeds` or `auto_merge`:
    /// either would have GitLab merge later, at whatever head the branch then has, and a
    /// later push does not undo it. GitLab answers 409 and merges nothing when the head has
    /// moved past `sha`. Its merge method is the repo's own, so the only choice is squash.
    ///
    /// Should GitLab answer that it set the merge request to merge later anyway, charter
    /// cancels that at once and says so: a merge charter did not see happen is one it cannot
    /// vouch for.
    fn merge_at(
        &self,
        caller: &Caller,
        path: &str,
        pr: &Pr,
        head_sha: &str,
        how: &MergeAs,
    ) -> Result<MergedAt, ForgeError> {
        let mr = format!("projects/{}/merge_requests/{}", quote(path), pr.number);
        let mut fields = vec![
            Field::typed("squash", if how.squash { "true" } else { "false" }),
            Field::text("sha", head_sha),
        ];
        // GitLab takes one message, subject and body together; with neither given it writes
        // its own default or the project's template (#8559).
        let message = match (&how.title, &how.message) {
            (Some(title), Some(body)) => Some(format!("{title}\n\n{body}")),
            (Some(only), None) | (None, Some(only)) => Some(only.clone()),
            (None, None) => None,
        };
        if let Some(message) = message {
            fields.push(Field::text("merge_commit_message", &message));
            if how.squash {
                fields.push(Field::text("squash_commit_message", &message));
            }
        }
        let doing = format!("merging merge request !{} of {path}", pr.number);
        let answer = self.0.ask_write(
            caller,
            &Call::write(Method::Put, format!("{mr}/merge"), fields),
            &doing,
        )?;
        if answer["state"] == "merged" {
            return Ok(MergedAt::Now);
        }
        // Neither merged nor set to merge later: whether it merges is not known (#9949).
        if !set_to_merge_later(&answer) {
            return Err(ForgeError::unconfirmed(format!(
                "{doing}: GitLab did not confirm a merge (state {:?})",
                answer["state"].as_str().unwrap_or("unknown")
            )));
        }
        let cancel = Call::write(
            Method::Post,
            format!("{mr}/cancel_merge_when_pipeline_succeeds"),
            Vec::new(),
        );
        if let Err(why) = match self.0.said(caller, &cancel) {
            Ok(said) => said,
            Err(no) => Err(no.said().to_string()),
        } {
            return Ok(MergedAt::Later(format!(
                "GitLab set !{} to merge later, and purlis could not cancel that ({why})",
                pr.number
            )));
        }
        // Confirmed by reading it again, not by the cancel's answer alone.
        let read = format!(
            "reading !{} of {path} after cancelling its merge",
            pr.number
        );
        match self
            .0
            .ask(caller, &Call::get(&mr, LIST_TIMEOUT).keepable(), &read)
        {
            Ok(after) if !set_to_merge_later(&after) => Err(ForgeError::new(format!(
                "{doing}: GitLab set it to merge later instead of merging it, and purlis \
                 cancelled that"
            ))),
            Ok(_) => Ok(MergedAt::Later(format!(
                "GitLab set !{} to merge later, and it is still set after purlis cancelled it",
                pr.number
            ))),
            Err(why) => Ok(MergedAt::Later(format!(
                "GitLab set !{} to merge later, and purlis could not confirm the cancel ({})",
                pr.number,
                why.said()
            ))),
        }
    }

    /// Added to the merge train with `sha` and no `auto_merge`, so GitLab adds it now or
    /// refuses; the train then runs its own pipeline and merges it.
    fn enqueue_at(
        &self,
        caller: &Caller,
        path: &str,
        pr: &Pr,
        head_sha: &str,
        how: &MergeAs,
    ) -> Result<super::pr::Enqueued, ForgeError> {
        let api = format!(
            "projects/{}/merge_trains/merge_requests/{}",
            quote(path),
            pr.number
        );
        let doing = format!(
            "adding merge request !{} of {path} to its merge train at {head_sha}",
            pr.number
        );
        let answer = self.0.ask_write(
            caller,
            &Call::write(
                Method::Post,
                api,
                vec![
                    Field::typed("squash", if how.squash { "true" } else { "false" }),
                    Field::text("sha", head_sha),
                ],
            ),
            &doing,
        )?;
        let on_it = answer.as_array().is_some_and(|cars| {
            cars.iter()
                .any(|car| car["merge_request"]["iid"].as_u64() == Some(pr.number))
        });
        if !on_it {
            // Whether it is on the train is not known (#9949): never read as a refusal.
            return Err(ForgeError::unconfirmed(format!(
                "{doing}: GitLab's answer names no car for !{}",
                pr.number
            )));
        }
        // A car names no place on its train.
        Ok(super::pr::Enqueued { position: None })
    }

    /// The merge request's `state`, `sha` and `target_branch`: a closed one is closed at any head
    /// and into any base (#8659). Then, for an open one at `head_sha` into `base`, its car on the
    /// merge train (`doc/api/merge_trains.md`, "Get the status of a merge request on a merge
    /// train", since 15.11). A 404 there is no car: a request on no train, or a GitLab without
    /// trains. A car GitLab says merged (`merged`, `skip_merged`) is merged.
    fn landing_at(
        &self,
        caller: &Caller,
        path: &str,
        pr: &Pr,
        head_sha: &str,
        base: &str,
    ) -> Result<Landing, ForgeError> {
        let api = format!("projects/{}/merge_requests/{}", quote(path), pr.number);
        let doing = format!(
            "reading whether merge request !{} of {path} landed at {head_sha}",
            pr.number
        );
        let record = self
            .0
            .ask(caller, &Call::get(&api, LIST_TIMEOUT).keepable(), &doing)?;
        let (Some(state), Some(sha), Some(into)) = (
            record["state"].as_str(),
            record["sha"].as_str(),
            record["target_branch"].as_str(),
        ) else {
            return Err(ForgeError::new(format!(
                "{doing}: GitLab named no state, head commit or target branch"
            )));
        };
        if state == "closed" {
            return Ok(Landing::Closed);
        }
        if sha != head_sha || into != base {
            return Ok(Landing::Open);
        }
        if state == "merged" {
            return Ok(Landing::Merged);
        }
        if state != "opened" {
            return Ok(Landing::Open);
        }
        let train = format!(
            "projects/{}/merge_trains/merge_requests/{}",
            quote(path),
            pr.number
        );
        let Some(car) = self.0.found_call(
            caller,
            &Call::get(&train, LIST_TIMEOUT).keepable(),
            &doing,
            no_car,
        )?
        else {
            return Ok(Landing::Open);
        };
        if car["merge_request"]["iid"].as_u64() != Some(pr.number) {
            return Err(ForgeError::new(format!(
                "{doing}: GitLab's answer names no car for !{}",
                pr.number
            )));
        }
        Ok(match car["status"].as_str() {
            Some("merged" | "skip_merged") => Landing::Merged,
            _ => Landing::Queued,
        })
    }

    fn checks_at(&self, caller: &Caller, path: &str, sha: &str, request: u64) -> Checks {
        checks::guarded(sha, || {
            let answer = self.pipelines_of(caller, path, request)?;
            Ok(checks::gitlab(&answer, sha, request)?)
        })
    }

    fn annotations(
        &self,
        caller: &Caller,
        path: &str,
        check: &FailedCheck,
    ) -> Result<Vec<Annotation>, ForgeError> {
        let Some(pipeline) = check.run else {
            return Ok(Vec::new());
        };
        let answer = self.0.ask(
            caller,
            &Call::get(
                format!(
                    "projects/{}/pipelines/{pipeline}/jobs?scope%5B%5D=failed&per_page=50",
                    quote(path)
                ),
                LIST_TIMEOUT,
            )
            .keepable(),
            &format!("reading the failed jobs of pipeline #{pipeline} of {path}"),
        )?;
        Ok(checks::gitlab_failed_jobs(&answer)?)
    }

    fn open_on_branch(
        &self,
        caller: &Caller,
        path: &str,
        branch: &str,
    ) -> Result<Option<Value>, Raised> {
        // GitLab matches `source_branch` by name in forks too, so only the project's own merge
        // request is the branch's, as `by_head` reads it. The first page of a hundred is read;
        // past it, the status line shows none rather than a stranger's.
        let asked = format!(
            "projects/{}/merge_requests?state=opened&source_branch={}&per_page=100",
            quote(path),
            quote(branch)
        );
        let Some(answer) = self.0.best_effort_call(caller, &kept_status_read(asked)) else {
            return Ok(None);
        };
        if falsy(&answer) {
            return Ok(None);
        }
        if !answer.is_array() {
            return Err(Raised);
        }
        Ok(own_mr(&answer).and_then(|mr| mr.get("iid").cloned()))
    }

    fn ci_at(
        &self,
        caller: &Caller,
        path: &str,
        branch: &str,
    ) -> Result<super::backend::CiAt, Raised> {
        let asked = format!(
            "projects/{}/pipelines?ref={}&per_page=1",
            quote(path),
            quote(branch)
        );
        let answer = self.0.best_effort_call(caller, &kept_status_read(asked));
        let at = first_field(answer.clone(), "sha")
            .ok()
            .flatten()
            .as_ref()
            .and_then(Value::as_str)
            .and_then(super::pr::whole_commit);
        let status = first_field(answer, "status")?;
        Ok(super::backend::CiAt {
            word: mapped(&CI, word_of(status.as_ref())),
            at,
        })
    }

    fn keep_images(
        &self,
        caller: &Caller,
        path: &str,
        pr: &Pr,
        images: &[Image],
    ) -> Result<Vec<String>, ForgeError> {
        let api = format!("projects/{}/uploads", quote(path));
        let doing = format!(
            "keeping merge request !{}'s browser proof in {path}",
            pr.number
        );
        let mut kept = Vec::new();
        for image in images {
            let call = Call::write(
                Method::Post,
                &api,
                vec![Field::file("file", &image.name, &image.png)],
            );
            let record = self.0.ask(caller, &call, &doing)?;
            // The upload's address in the project, `/uploads/<32 hex>/<the name sent>`, which a
            // note in the project draws. Only that shape is taken: it goes into the comment.
            let url = record["url"].as_str().unwrap_or_default();
            let plain = url
                .strip_prefix("/uploads/")
                .and_then(|rest| rest.split_once('/'))
                .is_some_and(|(secret, name)| {
                    secret.len() == 32
                        && secret
                            .bytes()
                            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
                        && name == image.name
                        && is_proof_name(name)
                });
            if !plain {
                return Err(ForgeError::new(format!(
                    "{doing}: the answer named no upload address"
                )));
            }
            kept.push(url.to_string());
        }
        Ok(kept)
    }

    fn comment(
        &self,
        caller: &Caller,
        path: &str,
        pr: &Pr,
        body: &str,
    ) -> Result<String, ForgeError> {
        let api = format!(
            "projects/{}/merge_requests/{}/notes",
            quote(path),
            pr.number
        );
        let doing = format!("commenting on merge request !{} in {path}", pr.number);
        let call = Call::write(Method::Post, api, vec![Field::text("body", body)]);
        self.0
            .no_automatic_write_on_a_public_repo(caller, &call, || {
                Ok(self
                    .about(caller, &RepoRecord::addressed_by(path, Kind::GitLab))?
                    .visibility)
            })?;
        let record = self.0.ask_write(caller, &call, &doing)?;
        // A note's answer names no page of its own: it is the request's, at the note's anchor.
        match record["id"].as_u64() {
            Some(id) if !pr.url.is_empty() => Ok(format!("{}#note_{id}", pr.url)),
            Some(_) => Ok(pr.url.clone()),
            None => Err(ForgeError::unconfirmed(format!(
                "{doing}: the answer named no id"
            ))),
        }
    }
}

/// What a GitLab instance says of itself to any signed-in account: `GET metadata` (GitLab
/// 15.2; `doc/api/metadata.md`), its version and whether it is the Enterprise Edition.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Instance {
    /// As GitLab spells it: `18.1.2-ee`, `19.5.0-pre`.
    version: String,
    /// Its major and minor release.
    release: (u32, u32),
    /// `Some(true)` for the Enterprise Edition, `Some(false)` for the Community Edition, `None`
    /// when the answer does not say.
    enterprise: Option<bool>,
}

impl Instance {
    /// The instance `answer` describes, or `None` when it names no release purlis can read.
    fn of(answer: &Value) -> Option<Instance> {
        let version = answer["version"].as_str()?;
        let mut numbers = version
            .split(|c: char| !c.is_ascii_digit())
            .map(str::parse::<u32>);
        let release = (numbers.next()?.ok()?, numbers.next()?.ok()?);
        let enterprise = answer["enterprise"]
            .as_bool()
            .or_else(|| version.ends_with("-ee").then_some(true));
        Some(Instance {
            version: version.to_string(),
            release,
            enterprise,
        })
    }

    fn at_least(&self, major: u32, minor: u32) -> bool {
        self.release >= (major, minor)
    }
}

/// Whether a plan or licence holds GitLab's Premium features.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tiered {
    Premium,
    BelowPremium,
}

/// A plan or licence word: Premium and Ultimate hold Premium's features; Free (a namespace's)
/// and Starter (an old licence's) do not. Any other word is not read as either.
fn tiered(plan: &str) -> Option<Tiered> {
    match plan {
        "premium" | "ultimate" => Some(Tiered::Premium),
        "free" | "starter" => Some(Tiered::BelowPremium),
        _ => None,
    }
}

/// The capabilities a GitLab namespace or licence has only on Premium: epics, iterations,
/// blocking links, and a work item's own status (GitLab 19.4 docs, each feature's tier).
fn premium_only(what: Capability) -> bool {
    matches!(
        what,
        Capability::Epics
            | Capability::Iterations
            | Capability::Dependencies
            | Capability::ItemStatus
    )
}

/// The namespace a reach is about: a group (or user) by its full path, or a repo's namespace.
fn namespace_of(at: &Reach) -> Option<&str> {
    match at {
        Reach::Instance => None,
        Reach::Owner(owner) => Some(owner),
        Reach::Repo(path) => path.rsplit_once('/').map(|(namespace, _)| namespace),
    }
}

impl GitLab {
    /// A train repo's request added to its train through the merge trains API
    /// (`doc/api/merge_trains.md`, "Add a merge request to a merge train", since 15.11), set to
    /// join once its pipeline succeeds: `auto_merge` where the instance says it is 17.11 or
    /// later, `when_pipeline_succeeds` (deprecated in 17.11, which every GitLab with this API
    /// knows) anywhere else. This route only ever adds to the train, so no answer merges past
    /// it. Where it does not answer — a GitLab without it (404), or one that will not add this
    /// request (400) — nothing is merged and the request stays open for a person.
    fn join_train(
        &self,
        caller: &Caller,
        path: &str,
        pr: &Pr,
        head_sha: &str,
        squash: &str,
        has_auto_merge: bool,
    ) -> Result<AutoMerge, ForgeError> {
        let flag = if has_auto_merge {
            "auto_merge"
        } else {
            "when_pipeline_succeeds"
        };
        let call = Call::write(
            Method::Post,
            format!(
                "projects/{}/merge_trains/merge_requests/{}",
                quote(path),
                pr.number
            ),
            vec![
                Field::typed(flag, "true"),
                Field::typed("squash", squash),
                Field::text("sha", head_sha),
            ],
        );
        let asked = not_queued_when(
            self.0.said(caller, &call),
            |why| refused_as(why, &GITLAB_TRAIN_REFUSED),
            &format!("adding !{} of {path} to its merge train", pr.number),
        )?;
        Ok(match asked {
            AutoMerge::Queued => AutoMerge::JoinedTrain,
            AutoMerge::NotQueued(why) => AutoMerge::NotQueued(format!(
                "{path} lands through a merge train, and GitLab would not add !{} to it: {why}",
                pr.number
            )),
            joined => joined,
        })
    }

    /// FG-2's version probe (#802): what the instance says it is. A refusal, a timeout or an
    /// answer naming no release is [`UnknownWhy::Unanswered`], and a capability that turns on
    /// it stays `Unknown`.
    fn instance(&self, caller: &Caller) -> Result<Instance, UnknownWhy> {
        Instance::of(&self.0.probe(caller, "metadata")?).ok_or(UnknownWhy::Unanswered)
    }

    /// Whether the repo lands through a merge train: its `merge_trains_enabled`
    /// ([`merge_train`]), or, where the project answer leaves it out, `false` on an instance
    /// that says it is the Community Edition, which has no merge trains (Premium and Ultimate
    /// only, and only in the Enterprise Edition). Any other instance stays unknown: gitlab.com's
    /// Free tier says it is the Enterprise Edition, and its requests are landed by a person.
    fn train_of(&self, caller: &Caller, settings: &Value) -> Option<bool> {
        train_in(settings, None).or_else(|| {
            let instance = self.0.probe(caller, "metadata").ok()?;
            train_in(settings, Some(&instance))
        })
    }

    /// FG-2's licence probe on a self-managed GitLab: `GET license` (`doc/api/license.md`),
    /// which GitLab answers to an administrator only. Anyone else is refused, and the licence
    /// stays unanswered. An expired licence holds no Premium feature.
    fn licence(&self, caller: &Caller) -> Result<Tiered, UnknownWhy> {
        let answer = self.0.probe(caller, "license")?;
        let tier = answer["plan"]
            .as_str()
            .and_then(tiered)
            .ok_or(UnknownWhy::Unanswered)?;
        match answer["expired"].as_bool() {
            Some(false) => Ok(tier),
            Some(true) => Ok(Tiered::BelowPremium),
            None => Err(UnknownWhy::Unanswered),
        }
    }

    /// FG-2's plan probe on gitlab.com: `GET namespaces/:id` (`doc/api/namespaces.md`), whose
    /// `plan` GitLab shows to a namespace's owners. A plan shown to no one is unanswered. A
    /// personal namespace's Premium is not taken for a group's epics and iterations, which
    /// purlis has not asked of it. Free is below Premium whatever the namespace.
    fn plan(&self, caller: &Caller, namespace: &str) -> Result<Tiered, UnknownWhy> {
        let answer = self
            .0
            .probe(caller, &format!("namespaces/{}", quote(namespace)))?;
        let tier = answer["plan"]
            .as_str()
            .and_then(tiered)
            .ok_or(UnknownWhy::Unanswered)?;
        match tier {
            Tiered::Premium if answer["kind"] == "group" => Ok(Tiered::Premium),
            Tiered::Premium => Err(UnknownWhy::NotProbed),
            Tiered::BelowPremium => Ok(Tiered::BelowPremium),
        }
    }

    /// A self-managed instance's answer for a Premium capability: its version (a work item's
    /// status needs 18.1), its edition, then its licence, each asked only when the one before
    /// has not settled it.
    fn self_managed(&self, caller: &Caller, what: Capability) -> Support {
        let instance = match self.instance(caller) {
            Ok(instance) => instance,
            Err(why) => return Support::Unknown(why),
        };
        if what == Capability::ItemStatus && !instance.at_least(18, 1) {
            return Support::Unavailable(Unavailable::because(
                what,
                Reason::HostTooOld(instance.version),
            ));
        }
        match instance.enterprise {
            Some(false) => return below_premium(what),
            Some(true) => {}
            // Answered, with no edition named.
            None => return Support::Unknown(UnknownWhy::Unanswered),
        }
        match self.licence(caller) {
            Ok(Tiered::Premium) => Support::Available,
            Ok(Tiered::BelowPremium) => below_premium(what),
            Err(why) => Support::Unknown(why),
        }
    }
}

fn below_premium(what: Capability) -> Support {
    Support::Unavailable(Unavailable::because(
        what,
        Reason::NeedsTier(Tier::GitLabPremium),
    ))
}

impl Capabilities for GitLab {
    /// What GitLab is known to have without asking, and what FG-2's probes answer (#802).
    ///
    /// gitlab.com has epics, iterations, boards, child items, blocking links, work item types,
    /// an item's own status and close reasons, said of the instance. Of one group or repo,
    /// epics, iterations, blocking links and work item status (whose category says why a
    /// closed item was closed) need a Premium namespace, which the plan probe asks; a Free
    /// namespace has none of them, though an item marked a duplicate is still read as one, so
    /// its close reasons stay unknown. The rest of a narrower reach turns on its settings,
    /// which are not asked: `Unknown`, which takes its fallback.
    ///
    /// A self-managed GitLab shows its version and edition to any signed-in account, and its
    /// licence to an administrator. Its Premium capabilities, said of the instance, are
    /// answered from those (a work item's status also needs 18.1); everything else there, and
    /// what nobody showed, is `Unknown`.
    fn support(&self, caller: &Caller, at: &Reach, what: Capability) -> Support {
        let dotcom = self.0.forge.host.eq_ignore_ascii_case("gitlab.com");
        match what {
            Capability::Epics
            | Capability::Iterations
            | Capability::Boards
            | Capability::SubIssues
            | Capability::Dependencies
            | Capability::IssueTypes
            | Capability::CloseReasons
            | Capability::ItemStatus
                if dotcom && *at == Reach::Instance =>
            {
                Support::Available
            }
            _ if dotcom && (premium_only(what) || what == Capability::CloseReasons) => {
                let plan = namespace_of(at)
                    .ok_or(UnknownWhy::NotProbed)
                    .and_then(|namespace| self.plan(caller, namespace));
                match plan {
                    Ok(Tiered::Premium) => Support::Available,
                    Ok(Tiered::BelowPremium) if premium_only(what) => below_premium(what),
                    // A Free namespace still reads a duplicate marking: its close reasons are
                    // not denied, and not asked either.
                    Ok(Tiered::BelowPremium) => Support::Unknown(UnknownWhy::NotProbed),
                    Err(why) => Support::Unknown(why),
                }
            }
            _ if !dotcom && *at == Reach::Instance && premium_only(what) => {
                self.self_managed(caller, what)
            }
            _ => Support::Unknown(UnknownWhy::NotProbed),
        }
    }
}

/// Whether a GitLab repo lands through a merge train, from its project answer `settings`:
/// `None` when the answer does not name `merge_trains_enabled`, which GitLab leaves out for a
/// token that cannot read the repo's settings and on a tier that does not report merge trains.
/// Every path that lands a merge request reads the field here, and an unknown merges nothing
/// directly and asks GitLab to merge nothing later: a train may be there (#9289).
fn merge_train(settings: &Value) -> Option<bool> {
    settings["merge_trains_enabled"].as_bool()
}

/// **Whether a GitLab repo lands through a merge train, by all GitLab said**: its project answer
/// `settings` ([`merge_train`]), or, where that leaves the field out, `false` where `instance`, the
/// answer to `GET metadata`, says it is the Community Edition, which has no merge trains. `None`,
/// a train that may be there, for any other instance and for one that did not answer.
pub(super) fn train_in(settings: &Value, instance: Option<&Value>) -> Option<bool> {
    merge_train(settings).or_else(|| {
        let community = instance
            .and_then(Instance::of)
            .is_some_and(|instance| instance.enterprise == Some(false));
        community.then_some(false)
    })
}

/// What `doing` says when the repo does not say whether it has a merge train ([`merge_train`]).
fn train_unknown(doing: &str) -> String {
    format!(
        "{doing}: GitLab did not say. Its answer has no merge_trains_enabled, which GitLab \
         leaves out for a token that cannot read the repo's settings and on a tier that does not \
         report merge trains. purlis will not merge directly where a train may exist, so this \
         request is landed by a person"
    )
}

#[cfg(test)]
#[path = "tests/capability_tests.rs"]
mod capability_tests;

#[cfg(test)]
#[path = "tests/create_mapping_tests.rs"]
mod create_mapping_tests;

#[cfg(test)]
#[path = "tests/mergeable_tests.rs"]
mod mergeable_tests;

#[cfg(test)]
#[path = "tests/protects_tests.rs"]
mod protects_tests;

#[cfg(test)]
#[path = "tests/status_tests.rs"]
mod status_tests;

#[cfg(test)]
#[path = "tests/train_tests.rs"]
mod train_tests;
