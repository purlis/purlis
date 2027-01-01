// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The GitHub backend: every operation of [`super::backend`]'s areas, as GitHub's REST and
//! GraphQL APIs (version `2022-11-28`) spell it. Each request is built once, as a
//! [`Call`], and sent by whichever transport the backend was built over.

use serde_json::{Value, json};

use super::backend::{
    About, Asker, BaseRules, BranchRules, Caller, Capabilities, Capability, Fork, Issues,
    NewWorkItem, Owner, PushProtection, Reach, Reason, RepoRecord, Repos, Requests, Support, Tier,
    Unavailable, UnknownWhy, Visibility, WorkItems,
};
use super::checks::{self, Annotation, Checks, FailedCheck};
use super::pr::{
    AutoMerge, Changes, GITHUB_AUTO_MERGE_NOT_ALLOWED, GITHUB_METHODS, GITHUB_NOTHING_TO_WAIT_FOR,
    Gate, Gated, HeadAt, Image, Landing, MergeAs, MergedAt, Opened, Pinned, Pr, Ready, Request,
    Review, ReviewState, Reviewer, State, check_gate, commit_named, first, github_refused_saying,
    held_to_the_forges_clock, is_object_name, is_ours, none_will_run, not_queued_when,
    not_this_saves, pr_of, unknown_state,
};
use super::transport::{Call, Field, Method, NoAnswer, Reply};
use super::{
    ForgeError, Kind, LIST_TIMEOUT, Raised, STATUS_TIMEOUT, falsy, first_field, listed_branch,
    listed_description, listed_id, listed_str, listed_topics, mapped, parse, quote, word_of,
};

#[cfg(test)]
mod auto_merge_tests;
// `WorkItems::read` (FW-6a) calls the reads; the writes, and the board queries, have only their
// tests until the seam takes them, so the compiler would call them dead.
#[allow(dead_code)]
pub(crate) mod graphql;
pub(super) mod lock;
mod making;
#[cfg(test)]
mod mergeability_tests;
mod proof;
mod read;
#[cfg(test)]
mod read_tests;
mod readiness;
#[cfg(test)]
mod status_tests;
#[allow(dead_code)]
pub(crate) mod work;

/// The GitHub backend.
pub(super) struct GitHub(pub(super) Asker);

/// GitHub's `statusCheckRollup.state` → charter's neutral vocabulary. Python's
/// `github._CI_MAP`; anything unlisted is no answer rather than an invented one.
const CI: [(&str, &str); 5] = [
    ("SUCCESS", "success"),
    ("FAILURE", "failed"),
    ("ERROR", "failed"),
    ("PENDING", "pending"),
    ("EXPECTED", "pending"),
];

/// The one GraphQL document the status line sends, byte for byte as `github._ROLLUP_QUERY`
/// spells it — leading newline included, because it is a value on a command line a recorded
/// `gh` matches against.
///
/// GraphQL and not REST because **there is no single CI status in GitHub's REST API**: a
/// commit carries N check runs plus legacy commit statuses, and GitHub computes the rollup
/// only here. Inventing an aggregation would either lose information or state something
/// GitHub does not.
///
/// Its text is the file `queries/ci_rollup.graphql`: Python's `_ROLLUP_QUERY` byte for byte,
/// but for the target's `oid` (#8855). The parity test pins it, and the chat proxy's test
/// reads the same file.
const ROLLUP_QUERY: &str = include_str!("queries/ci_rollup.graphql");

/// What a GitHub repo allows, and the PR's node id, in one question.
const SETTINGS: &str = "query($owner:String!,$name:String!,$number:Int!){repository(owner:$owner,name:$name){autoMergeAllowed rebaseMergeAllowed mergeCommitAllowed squashMergeAllowed pullRequest(number:$number){id}}}";

/// Turn auto-merge on for one PR, at one head: `expectedHeadOid` makes GitHub refuse if the
/// branch has moved past the commit this save pushed.
pub(crate) const ENABLE: &str = "mutation($id:ID!,$method:PullRequestMergeMethod!,$head:GitObjectID!){enablePullRequestAutoMerge(input:{pullRequestId:$id,mergeMethod:$method,expectedHeadOid:$head}){clientMutationId}}";

enum Paged {
    NotAnOrg,
    Failed(ForgeError),
}

/// Who can read the repo GitHub answered: `visibility` names `internal` too, and a reply
/// without it still says `private`.
pub(super) fn visibility_of(answer: &Value) -> Option<Visibility> {
    match answer["visibility"].as_str() {
        Some(word) => Visibility::parse(word),
        None => answer["private"].as_bool().map(|private| {
            if private {
                Visibility::Private
            } else {
                Visibility::Public
            }
        }),
    }
}

fn owner_name(path: &str) -> (&str, &str) {
    path.split_once('/').unwrap_or((path, ""))
}

impl GitHub {
    /// The newest pull request into `path` from `branch` of `head_repo`, which `head_owner`
    /// holds: the repo itself, or the account's fork of it (#4342).
    fn request_from(
        &self,
        caller: &Caller,
        path: &str,
        head_owner: &str,
        head_repo: &str,
        branch: &str,
    ) -> Result<Option<Request>, ForgeError> {
        let (owner, name) = owner_name(path);
        let api = format!(
            "repos/{}/{}/pulls?state=all&head={}:{}&per_page=1",
            quote(owner),
            quote(name),
            quote(head_owner),
            quote(branch)
        );
        let doing = format!("finding the pull request from {branch} in {path}");
        let listing = self.0.ask(caller, &Call::get(&api, LIST_TIMEOUT), &doing)?;
        let found = first(&listing);
        // Asked, not assumed: `owner:branch` can match a branch in another repo the owner
        // holds, and a head filter GitHub cannot parse is ignored rather than refused. A pull
        // request from anywhere else is not this member's, and printing its checks as this
        // member's would be the one wrong answer worse than none.
        if let Some(pr) = found {
            let from = (
                pr["head"]["ref"].as_str(),
                pr["head"]["repo"]["full_name"].as_str(),
            );
            if from != (Some(branch), Some(head_repo)) {
                return Err(ForgeError::new(format!(
                    "{doing}: the forge answered a pull request from {}:{}, not from this \
                     branch",
                    from.1.unwrap_or("?"),
                    from.0.unwrap_or("?")
                )));
            }
        }
        let Some(record) = found else {
            return Ok(None);
        };
        let pr = pr_of(record, "number", "html_url", &doing)?;
        let head = record["head"]["sha"]
            .as_str()
            .filter(|sha| !sha.is_empty())
            .ok_or_else(|| format!("{doing}: the forge named no head commit"))?;
        Ok(Some(Request {
            number: pr.number,
            url: pr.url,
            state: state_of(record, &doing)?,
            head: head.to_string(),
            base: record["base"]["ref"].as_str().map(str::to_owned),
            // GitHub's list of pull requests does not say (D28.32); the merge watch reads it
            // with `open_mergeability` (#8855).
            mergeable: super::pr::Mergeable::Unknown,
        }))
    }

    /// The pull request's node id and whether its base branch has a merge queue, in one
    /// question.
    fn queue_probe(&self, caller: &Caller, path: &str, pr: &Pr) -> Result<Value, ForgeError> {
        let (owner, name) = owner_name(path);
        let number = pr.number.to_string();
        let doing = format!(
            "reading whether #{} of {path} lands through a merge queue",
            pr.number
        );
        let answer = self.0.ask(
            caller,
            &Call::graphql(
                graphql::merge_queue::QUERY,
                vec![
                    Field::text("owner", owner),
                    Field::text("name", name),
                    Field::typed("number", &number),
                ],
                LIST_TIMEOUT,
            ),
            &doing,
        )?;
        let found = &answer["data"]["repository"]["pullRequest"];
        if !found.is_object() {
            return Err(ForgeError::new(format!(
                "{doing}: no pull request #{}",
                pr.number
            )));
        }
        Ok(found.clone())
    }

    fn paged(
        &self,
        caller: &Caller,
        base: &str,
        owner: &str,
        org_probe: bool,
    ) -> Result<Vec<Value>, Paged> {
        let mut out = Vec::new();
        let mut page = 1;
        let joint = if base.contains('?') { '&' } else { '?' };
        loop {
            let path = format!("{base}{joint}per_page=100&page={page}");
            let answer = match self.0.send(caller, &Call::get(&path, LIST_TIMEOUT)) {
                Ok(answer) => answer,
                Err(NoAnswer::Timeout(why)) => {
                    return Err(Paged::Failed(ForgeError::transport(format!(
                        "listing repos for GitHub owner '{owner}' {why}"
                    ))));
                }
                Err(
                    no @ (NoAnswer::Missing(_)
                    | NoAnswer::Unsent(_)
                    | NoAnswer::Refused(_)
                    | NoAnswer::HeldBack { .. }),
                ) => {
                    return Err(Paged::Failed(no.error(no.said().to_string())));
                }
            };
            if !answer.ok() {
                if org_probe && page == 1 && no_such_org(&answer) {
                    return Err(Paged::NotAnOrg);
                }
                return Err(Paged::Failed(ForgeError::of(
                    answer.failure(),
                    format!(
                        "listing repos for GitHub owner '{owner}' failed ({path}): {}",
                        answer.said(Kind::GitHub)
                    ),
                )));
            }
            let batch = parse(Kind::GitHub, &answer.out, &path).map_err(Paged::Failed)?;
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
        Ok(out)
    }

    /// The GitHub rollup, over GraphQL.
    ///
    /// **Literal fields, never typed ones** (charter #323). None of these three values is
    /// charter's: `branch` is read out of the tree's `HEAD` and `path` out of `git remote
    /// get-url origin`, so both are written by whoever wrote the repo. A typed field gives a
    /// value magic meaning in the CLI transport — a leading `@` names a file to read it from.
    ///
    /// **Not percent-encoded**: these are GraphQL variables, JSON strings GitHub never
    /// decodes. Encoding would send `feature%2Fx` for `feature/x` and match no ref.
    fn rollup(
        &self,
        caller: &Caller,
        path: &str,
        branch: &str,
    ) -> Result<super::backend::CiAt, Raised> {
        let (owner, name) = owner_name(path);
        let call = Call::graphql(
            ROLLUP_QUERY,
            vec![
                Field::text("owner", owner),
                Field::text("name", name),
                Field::text("ref", branch),
            ],
            STATUS_TIMEOUT,
        );
        let nothing = Ok(super::backend::CiAt::default());
        let Ok(answer) = self.0.send(caller, &call) else {
            return nothing;
        };
        if !answer.ok() {
            return nothing;
        }
        let Ok(data) = serde_json::from_str::<Value>(&answer.out) else {
            return nothing;
        };
        // `(x or {}).get(…)` five times over. The `or {}` is what makes a MISSING key
        // harmless; a key that is present and is not an object is where the next `.get`
        // makes Python raise, and that distinction is the whole of this loop.
        let mut node = data;
        let mut at = None;
        for key in ["data", "repository", "ref", "target", "statusCheckRollup"] {
            let Some(map) = node.as_object() else {
                return Err(Raised);
            };
            if key == "statusCheckRollup" {
                // The target's own commit, the one its rollup is about (#8855): Python did not
                // ask it, and its absence changes nothing of what was.
                at = map
                    .get("oid")
                    .and_then(Value::as_str)
                    .and_then(super::pr::whole_commit);
            }
            let found = map.get(key).cloned().unwrap_or(Value::Null);
            node = if falsy(&found) {
                Value::Object(serde_json::Map::new())
            } else {
                found
            };
        }
        let Some(rollup) = node.as_object() else {
            return Err(Raised);
        };
        Ok(super::backend::CiAt {
            word: mapped(&CI, word_of(rollup.get("state"))),
            at,
        })
    }
}

/// One GitHub repo as a neutral record (Python's `_normalize`).
fn normalize(raw: &Value) -> RepoRecord {
    RepoRecord {
        id: listed_id(raw),
        name: listed_str(raw, "name"),
        path_with_namespace: listed_str(raw, "full_name"),
        default_branch: listed_branch(raw),
        description: listed_description(raw),
        web_url: listed_str(raw, "html_url"),
        ssh_url: listed_str(raw, "ssh_url"),
        topics: listed_topics(raw),
        forge: Kind::GitHub,
    }
}

/// The [`State`] a GitHub pull request record says. GitHub says `closed` for a merged PR too;
/// `merged` (and `merged_at`) tell the two apart, and `merge_commit_sha` is the merge commit,
/// the squash commit, or a rebase's last commit.
fn state_of(record: &Value, doing: &str) -> Result<State, ForgeError> {
    let merged = record["merged"] == Value::Bool(true) || record["merged_at"].is_string();
    match record["state"].as_str().unwrap_or("") {
        "open" => Ok(State::Open),
        "closed" if merged => Ok(State::Merged {
            commit: commit_named(record, "merge_commit_sha"),
        }),
        "closed" => Ok(State::Closed),
        _ => Err(unknown_state(record, doing)),
    }
}

impl Repos for GitHub {
    fn owned(&self, caller: &Caller, owner: &Owner) -> Result<Vec<RepoRecord>, ForgeError> {
        let owner = owner.as_str();
        let enc = quote(owner);
        let raw = match self.paged(caller, &format!("orgs/{enc}/repos"), owner, true) {
            Err(Paged::NotAnOrg) => {
                // A personal account 404s on the org endpoint with an identical record shape
                // on the user one. Only a real 404 falls back; any other failure is a failure.
                match self.paged(caller, &format!("users/{enc}/repos"), owner, false) {
                    Ok(items) => items,
                    Err(Paged::Failed(e)) => return Err(e),
                    Err(Paged::NotAnOrg) => unreachable!("only the org probe says this"),
                }
            }
            Err(Paged::Failed(e)) => return Err(e),
            Ok(items) => items,
        };
        Ok(raw.iter().map(normalize).collect())
    }

    fn reachable(&self, caller: &Caller, owner: &Owner) -> Result<Vec<RepoRecord>, ForgeError> {
        let raw = match self.paged(
            caller,
            "user/repos?affiliation=owner,collaborator,organization_member",
            owner.as_str(),
            false,
        ) {
            Ok(items) => items,
            Err(Paged::Failed(e)) => return Err(e),
            Err(Paged::NotAnOrg) => unreachable!("only the org probe says this"),
        };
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
        let path = repo.path_with_namespace.as_str();
        let (owner, name) = owner_name(path);
        let git_ref = git_ref
            .filter(|r| !r.is_empty())
            .or(repo.default_branch.as_deref())
            .unwrap_or("HEAD");
        let api = format!(
            "repos/{}/{}/git/trees/{}",
            quote(owner),
            quote(name),
            quote(git_ref)
        );
        let answer = match self.0.send(caller, &Call::get(&api, LIST_TIMEOUT)) {
            Ok(answer) => answer,
            Err(NoAnswer::Timeout(why)) => {
                return Err(ForgeError::transport(format!(
                    "listing tree for {path}@{git_ref} {why}"
                )));
            }
            Err(
                no @ (NoAnswer::Missing(_)
                | NoAnswer::Unsent(_)
                | NoAnswer::Refused(_)
                | NoAnswer::HeldBack { .. }),
            ) => {
                return Err(no.error(no.said().to_string()));
            }
        };
        if !answer.ok() {
            return Err(ForgeError::new(format!(
                "listing tree for {path}@{git_ref} failed: {}",
                answer.said(Kind::GitHub)
            )));
        }
        if answer.out.trim().is_empty() {
            return Ok(Vec::new());
        }
        let data: Value = serde_json::from_str(&answer.out).map_err(|e| {
            ForgeError::new(format!(
                "GitHub API returned malformed JSON (tree {path}@{git_ref}): {e}"
            ))
        })?;
        let mut names: Vec<String> = data
            .get("tree")
            .and_then(Value::as_array)
            .map(|entries| {
                entries
                    .iter()
                    .map(|e| e.get("path").and_then(Value::as_str).unwrap_or_default())
                    .filter(|p| !p.contains('/'))
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        names.sort_unstable();
        Ok(names)
    }

    fn about(&self, caller: &Caller, repo: &RepoRecord) -> Result<About, ForgeError> {
        let path = repo.path_with_namespace.as_str();
        let (owner, name) = owner_name(path);
        let api = format!("repos/{}/{}", quote(owner), quote(name));
        let doing = format!("reading {path}");
        let answer = self.0.ask(caller, &Call::get(&api, LIST_TIMEOUT), &doing)?;
        let visibility = visibility_of(&answer)
            .ok_or_else(|| ForgeError::new(format!("{doing}: GitHub named no visibility")))?;
        // Anyone who can read a repo can open an issue in it, unless its issues are off. A
        // `permissions` block that denies reading is the account's own answer.
        let issues = if answer["archived"].as_bool() == Some(true) {
            Issues::Archived
        } else if answer["has_issues"].as_bool() == Some(false) {
            Issues::Off
        } else if answer["permissions"]["pull"].as_bool() == Some(false) {
            Issues::NoRight
        } else {
            Issues::Open
        };
        // `security_and_analysis` is in the answer only for an account with admin rights.
        let push_protection = PushProtection::of(
            match answer["security_and_analysis"]["secret_scanning_push_protection"]["status"]
                .as_str()
            {
                Some("enabled") => Some(true),
                Some("disabled") => Some(false),
                _ => None,
            },
        );
        Ok(About {
            can_push: answer["permissions"]["push"].as_bool(),
            can_triage: answer["permissions"]["triage"].as_bool(),
            uploads_need_sign_in: None,
            visibility,
            issues,
            push_protection,
        })
    }
}

impl WorkItems for GitHub {
    fn list(
        &self,
        caller: &Caller,
        path: &str,
        since: super::backend::Since<'_>,
    ) -> Result<super::backend::ItemPage, ForgeError> {
        GitHub::list(self, caller, path, since)
    }

    fn milestone_progress(
        &self,
        caller: &Caller,
        path: &str,
        all: bool,
    ) -> Result<super::backend::Milestones, ForgeError> {
        GitHub::milestone_progress(self, caller, path, all)
    }

    fn create(
        &self,
        caller: &Caller,
        path: &str,
        new: &NewWorkItem,
    ) -> Result<crate::work::WorkItem, ForgeError> {
        let issue = self.create_issue(
            caller,
            path,
            &work::NewIssue {
                title: new.title.clone(),
                body: Some(new.body.clone()),
                labels: new
                    .workspace_label
                    .iter()
                    .map(|ws| super::backend::workspace_label(Kind::GitHub, ws))
                    .collect(),
                ..work::NewIssue::default()
            },
        )?;
        read::item_of(issue, &format!("opening an issue in {path}"))
    }

    fn read(
        &self,
        caller: &Caller,
        path: &str,
        number: u64,
    ) -> Result<crate::work::WorkItem, ForgeError> {
        self.read_item(caller, path, number)
    }

    /// `PATCH repos/{o}/{r}/issues/{n}` with the fields the change names, after a `DELETE
    /// …/labels` when it takes every label off.
    fn update(
        &self,
        caller: &Caller,
        path: &str,
        number: u64,
        change: &super::backend::ItemChange,
    ) -> Result<crate::work::WorkItem, ForgeError> {
        let issue = self.update_issue(
            caller,
            path,
            number,
            &work::IssueEdit {
                title: change.title.clone(),
                body: change.body.clone(),
                state: change.state.map(|state| {
                    match state {
                        crate::work::State::Open => "open",
                        crate::work::State::Closed => "closed",
                    }
                    .to_string()
                }),
                labels: change.labels.clone(),
                milestone: change.milestone,
                issue_type: None,
            },
        )?;
        read::item_of(issue, &format!("changing issue #{number} of {path}"))
    }

    /// `GET search/issues`, the repo and `is:issue` in the query beside the words: GitHub's
    /// search asks for one of `is:issue` and `is:pull-request`. Every word is one value of `q`,
    /// percent-encoded, so nothing in it can add a parameter.
    fn search(
        &self,
        caller: &Caller,
        path: &str,
        words: &str,
        limit: u8,
    ) -> Result<Vec<crate::work::WorkItem>, ForgeError> {
        let doing = format!("searching the issues of {path}");
        self.search_issues(caller, path, words, limit, &doing)?
            .into_iter()
            .map(|issue| read::item_of(issue, &doing))
            .collect()
    }

    fn add_comment(
        &self,
        caller: &Caller,
        path: &str,
        number: u64,
        body: &str,
    ) -> Result<String, ForgeError> {
        let (owner, name) = owner_name(path);
        let api = format!(
            "repos/{}/{}/issues/{number}/comments",
            quote(owner),
            quote(name)
        );
        let doing = format!("commenting on issue #{number} in {path}");
        let call = Call::write(Method::Post, api, vec![Field::text("body", body)]);
        let record = self.0.ask(caller, &call, &doing)?;
        record["html_url"]
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| ForgeError::new(format!("{doing}: the answer named no html_url")))
    }
}

/// The rule types a GitHub ruleset gates a merge with (Q248): a request's reviews, its checks,
/// its deployments, a merge queue, or who may update the branch. Others gate no merge.
const MERGE_GATES: [&str; 5] = [
    "pull_request",
    "required_status_checks",
    "required_deployments",
    "merge_queue",
    "update",
];

/// GitHub's message for a branch with no classic protection, its only 404 that means none
/// (Q252).
const BRANCH_NOT_PROTECTED: &str = "Branch not protected";

/// GitHub's message for the classic protection of a branch that is not there (#9296): a name a
/// chat's push makes has none yet.
const BRANCH_NOT_FOUND: &str = "Branch not found";

/// GitHub's plain `404` message, which it gives a sign-in without admin access for a branch's
/// classic protection, protected or not (Q252).
const NOT_FOUND: &str = "Not Found";

/// How GitHub's `403` messages begin that say a branch's classic protection is not for this
/// sign-in to read (#10421): an App's or a fine-grained token's missing permission, an account's
/// missing role, and a private repo whose plan has no branch protection, whoever asks.
const PROTECTION_NOT_SHOWN: [&str; 3] = [
    "Resource not accessible by ",
    "Must have admin rights to ",
    "Upgrade to GitHub ",
];

/// The rule types that only shape a write to a branch (#9296, #9851): what may be deleted or
/// force-pushed, the history's shape, signatures, the patterns a commit, an email or a name
/// must match, the limits on a pushed file's path, extension and size, and the automatic
/// Copilot review of a pull request. They decide how a write looks, not who the branch is
/// kept for. Every other type keeps the branch from a chat, a type GitHub adds later included:
/// it counts until purlis knows it to be one of these.
const SHAPE_ONLY: [&str; 14] = [
    "deletion",
    "non_fast_forward",
    "required_linear_history",
    "required_signatures",
    "commit_message_pattern",
    "commit_author_email_pattern",
    "committer_email_pattern",
    "branch_name_pattern",
    "tag_name_pattern",
    "file_path_restriction",
    "max_file_path_length",
    "file_extension_restriction",
    "max_file_size",
    "copilot_code_review",
];

/// How many of a branch's rules purlis asks GitHub for on one page: a page this full may have a
/// rule after it.
const RULES_PER_PAGE: usize = 100;

/// Whether GitHub answered that no organisation has the name asked: a `404` by its status
/// ([`Reply::refused_in_words`], #10393), never one another failure quotes, nor `gh`'s bare
/// `HTTP 404`, nor a body with no status said of it (#10421).
fn no_such_org(answer: &Reply) -> bool {
    answer.refused_in_words() == Some(404)
}

/// Whether GitHub would not show the sign-in a branch's classic protection: a `403` that says so
/// in one of [`PROTECTION_NOT_SHOWN`]'s ways. GitHub says a spent rate limit, an organisation's
/// single sign-on or restriction, and a blocked account with a `403` too; those, and any words
/// purlis does not know, are a failed read (#10421).
fn protection_not_shown(reply: &Reply) -> bool {
    matches!(readiness::refusal(reply), readiness::Refusal::Plain)
        && [body_message(reply).as_deref(), gh_message(reply, 403)]
            .into_iter()
            .flatten()
            .any(|said| {
                PROTECTION_NOT_SHOWN
                    .iter()
                    .any(|begins| said.starts_with(begins))
            })
}

/// The `message` of the body GitHub refused with.
fn body_message(reply: &Reply) -> Option<String> {
    serde_json::from_str::<Value>(&reply.out)
        .ok()
        .and_then(|body| body["message"].as_str().map(str::to_owned))
}

/// GitHub's message as `gh` says it of a refusal with `status`: `gh: <message> (HTTP <status>)`.
fn gh_message(reply: &Reply, status: u16) -> Option<&str> {
    reply
        .err
        .trim()
        .strip_prefix("gh: ")
        .and_then(|said| said.strip_suffix(&format!(" (HTTP {status})")))
}

/// Whether `reply` is GitHub's own `404 Branch not protected`: the one refusal of
/// `branches/{b}/protection` that means no classic protection (Q252). A plain `404 Not Found`
/// (a login without admin access, protected or not) and a 403 are not.
fn branch_not_protected(reply: &Reply) -> bool {
    a_404_saying(reply, &[BRANCH_NOT_PROTECTED])
}

/// Whether GitHub answered `404` with one of `messages` as its own words: in the body's
/// `message`, or as `gh` says it (`gh: <message> (HTTP 404)`). A `404` with any other words is
/// not it (Q252), nor is another failure that quotes them (#10393).
fn a_404_saying(reply: &Reply, messages: &[&str]) -> bool {
    let message = body_message(reply);
    let said = gh_message(reply, 404);
    reply.refused_in_words() == Some(404)
        && messages
            .iter()
            .any(|m| message.as_deref() == Some(*m) || said == Some(*m))
}

/// How many pages of a pull request's reviews are read (T1-41).
const REVIEW_PAGES: u32 = 3;

/// How many reviews purlis asks GitHub for on one page: a page this full may have one after it.
const REVIEWS_PER_PAGE: usize = 100;

/// The most files GitHub's compare lists: a list this long may be cut (Q277).
const COMPARED_FILES: usize = 300;

/// One review as GitHub lists it, or `None` where it names no login, state or commit.
fn review_of(listed: &Value) -> Option<Review> {
    let login = listed["user"]["login"]
        .as_str()
        .filter(|login| !login.is_empty())?;
    let by = match listed["user"]["type"].as_str() {
        Some("User") if !login.ends_with("[bot]") => Reviewer::Person,
        _ if login.ends_with("[bot]") => Reviewer::App,
        _ => Reviewer::Bot,
    };
    let state = match listed["state"].as_str()? {
        "APPROVED" => ReviewState::Approved,
        "CHANGES_REQUESTED" => ReviewState::ChangesRequested,
        "DISMISSED" => ReviewState::Dismissed,
        _ => ReviewState::Commented,
    };
    let commit = listed["commit_id"]
        .as_str()
        .filter(|sha| is_object_name(sha))?;
    Some(Review {
        login: login.to_owned(),
        by,
        state,
        commit: commit.to_owned(),
    })
}

impl GitHub {
    /// `branch` as GitHub shows it to any reader, its classic protection's required checks among
    /// what it says; `None` where there is no such branch.
    fn branch_shown(
        &self,
        caller: &Caller,
        path: &str,
        branch: &str,
    ) -> Result<Option<Value>, ForgeError> {
        let (owner, name) = owner_name(path);
        let (owner, name) = (quote(owner), quote(name));
        let api = format!("repos/{owner}/{name}/branches/{}", quote(branch));
        let gone = |reply: &Reply| a_404_saying(reply, &[BRANCH_NOT_FOUND]);
        self.0
            .found(caller, &api, &checks::reading_required(path, branch), gone)
    }
}

impl Requests for GitHub {
    fn open_or_update(
        &self,
        caller: &Caller,
        path: &str,
        head: &str,
        base: &str,
        title: &str,
        body: &str,
    ) -> Result<Opened, ForgeError> {
        let (owner, name) = owner_name(path);
        let pulls = format!("repos/{}/{}/pulls", quote(owner), quote(name));
        let lookup = format!(
            "{pulls}?state=open&head={}:{}&base={}&per_page=1",
            quote(owner),
            quote(head),
            quote(base)
        );
        let doing = format!("looking for an open pull request from {head} into {base}");
        let found = self
            .0
            .ask(caller, &Call::get(&lookup, LIST_TIMEOUT), &doing)?;
        let call = match first(&found) {
            Some(open) => {
                let pr = pr_of(open, "number", "html_url", &doing)?;
                if !is_ours(head, open.get("body").and_then(Value::as_str)) {
                    return Ok(Opened { pr, ours: false });
                }
                Call::write(
                    Method::Patch,
                    format!("{pulls}/{}", pr.number),
                    vec![Field::text("title", title), Field::text("body", body)],
                )
            }
            None => Call::write(
                Method::Post,
                pulls,
                vec![
                    Field::text("head", head),
                    Field::text("base", base),
                    Field::text("title", title),
                    Field::text("body", body),
                ],
            ),
        };
        let doing = format!("opening a pull request from {head} into {base}");
        let pr = pr_of(
            &self.0.ask(caller, &call, &doing)?,
            "number",
            "html_url",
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
        let (owner, name) = owner_name(path);
        let call = Call::write(
            Method::Post,
            format!("repos/{}/{}/pulls", quote(owner), quote(name)),
            vec![
                Field::text("head", head),
                Field::text("base", base),
                Field::text("title", title),
                Field::text("body", body),
                Field::typed("draft", "true"),
            ],
        );
        let doing = format!("opening a draft pull request from {head} into {base}");
        pr_of(
            &self.0.ask(caller, &call, &doing)?,
            "number",
            "html_url",
            &doing,
        )
    }

    fn open_draft_from_fork(
        &self,
        caller: &Caller,
        path: &str,
        fork: &Fork,
        branch: &str,
        base: &str,
        title: &str,
        body: &str,
    ) -> Result<Pr, ForgeError> {
        self.open_draft(
            caller,
            path,
            &format!("{}:{branch}", fork.owner()),
            base,
            title,
            body,
        )
    }

    fn by_head_from_fork(
        &self,
        caller: &Caller,
        path: &str,
        fork: &Fork,
        branch: &str,
    ) -> Result<Option<Request>, ForgeError> {
        self.request_from(caller, path, fork.owner(), fork.path(), branch)
    }

    fn state(&self, caller: &Caller, path: &str, pr: &Pr) -> Result<State, ForgeError> {
        let (owner, name) = owner_name(path);
        let api = format!("repos/{}/{}/pulls/{}", quote(owner), quote(name), pr.number);
        let doing = format!("reading pull request #{} of {path}", pr.number);
        let record = self.0.ask(caller, &Call::get(&api, LIST_TIMEOUT), &doing)?;
        state_of(&record, &doing)
    }

    /// The pull request's `head.sha` and `base.ref`; it squashes where its base repo allows
    /// squash merges and no merge commits.
    fn head(&self, caller: &Caller, path: &str, pr: &Pr) -> Result<HeadAt, ForgeError> {
        let (owner, name) = owner_name(path);
        let api = format!("repos/{}/{}/pulls/{}", quote(owner), quote(name), pr.number);
        let doing = format!("reading pull request #{}'s head in {path}", pr.number);
        let record = self.0.ask(caller, &Call::get(&api, LIST_TIMEOUT), &doing)?;
        let sha = record["head"]["sha"]
            .as_str()
            .filter(|sha| is_object_name(sha))
            .ok_or_else(|| ForgeError::new(format!("{doing}: GitHub named no head commit")))?;
        let base = record["base"]["ref"]
            .as_str()
            .filter(|base| !base.is_empty())
            .ok_or_else(|| ForgeError::new(format!("{doing}: GitHub named no base branch")))?;
        let repo = &record["base"]["repo"];
        let title = record["title"]
            .as_str()
            .ok_or_else(|| ForgeError::new(format!("{doing}: GitHub named no title")))?;
        let author = record["user"]["login"]
            .as_str()
            .filter(|login| !login.is_empty())
            .ok_or_else(|| ForgeError::new(format!("{doing}: GitHub named no author")))?;
        Ok(HeadAt {
            sha: sha.to_owned(),
            base: base.to_owned(),
            title: title.to_owned(),
            author: author.to_owned(),
            squash: repo["allow_merge_commit"] == Value::Bool(false)
                && repo["allow_squash_merge"] == Value::Bool(true),
            // A closed request is no conflict (#9845), though GitHub may still say `dirty`:
            // it is settled, and the person is told so, never to merge its base in.
            conflicts: record["state"] != "closed"
                && (record["mergeable_state"] == "dirty"
                    || record["mergeable"] == Value::Bool(false)),
            from: super::pr::HeadBranch::of(
                repo["id"].as_u64(),
                record["head"]["repo"]["id"].as_u64(),
                record["head"]["ref"].as_str(),
            ),
        })
    }

    fn lock_facts(&self, caller: &Caller, path: &str, publishing: &[String]) -> super::lock::Facts {
        lock::facts(&self.0, caller, path, publishing)
    }

    /// **Both facts of one read** (#10800): the lock reads every ruleset's detail and the classic
    /// protection, which name the required checks too. What it could not read, or could not match
    /// to the branch, is asked of GitHub as [`Requests::required_checks`] asks it, so a lock that
    /// is unread (a sign-in without admin) leaves the required checks as well known as before.
    fn base_rules(&self, caller: &Caller, path: &str, branch: &str) -> BaseRules {
        let (lock, requiring) = lock::facts_and_requiring(&self.0, caller, path, branch);
        let required = match (requiring.rules, requiring.classic) {
            (Some(rules), Some(classic)) => {
                let classic = classic.map(|protection| json!({ "protection": protection }));
                Ok(checks::github_required(&rules, classic.as_ref()))
            }
            (Some(rules), None) => self
                .branch_shown(caller, path, branch)
                .map(|shown| checks::github_required(&rules, shown.as_ref())),
            (None, _) => self.required_checks(caller, path, branch),
        };
        BaseRules { lock, required }
    }

    /// **Whether a merge into `branch` is gated** (Q248): by a rule GitHub's rulesets give the
    /// branch that gates one ([`MERGE_GATES`]), else by its classic branch protection where it
    /// requires reviews or checks, or restricts who pushes. Rules that gate no merge (deletion,
    /// force pushes, linear history, signatures, message patterns) do not count.
    ///
    /// Only GitHub's own `404 Branch not protected` is no classic protection (Q252). Any other
    /// 404 (GitHub answers `Not Found` to a login without admin access, protected or not) and a
    /// 403 are errors, so unknown, never none.
    ///
    /// What this cannot see: who may bypass a ruleset (its bypass actors), and classic
    /// protection the app's login may not read (GitHub answers it only to a repo's admins). A
    /// slash in the branch's name is percent-encoded, as [`quote`] does every path part.
    fn ruleset_protects(
        &self,
        caller: &Caller,
        path: &str,
        branch: &str,
    ) -> Result<bool, ForgeError> {
        let (owner, name) = owner_name(path);
        let repo = format!("repos/{}/{}", quote(owner), quote(name));
        let api = format!("{repo}/rules/branches/{}", quote(branch));
        let doing = format!("reading the rules for {branch} in {path}");
        let rules = self.0.ask(caller, &Call::get(&api, LIST_TIMEOUT), &doing)?;
        let rules = rules
            .as_array()
            .ok_or_else(|| ForgeError::new(format!("{doing}: GitHub answered no list")))?;
        if rules
            .iter()
            .any(|rule| MERGE_GATES.contains(&rule["type"].as_str().unwrap_or_default()))
        {
            return Ok(true);
        }
        let api = format!("{repo}/branches/{}/protection", quote(branch));
        let doing = format!("reading the branch protection of {branch} in {path}");
        let Some(protection) = self.0.found(caller, &api, &doing, branch_not_protected)? else {
            return Ok(false);
        };
        Ok([
            "required_pull_request_reviews",
            "required_status_checks",
            "restrictions",
        ]
        .iter()
        .any(|gate| !protection[*gate].is_null()))
    }

    /// **Whether GitHub's own rules keep `branch` from a chat** (#9296): a rule its rulesets give
    /// the branch of any type but those that only shape a write ([`SHAPE_ONLY`]), so a type
    /// purlis does not know counts, else any classic branch protection of it.
    /// `rules/branches/{branch}` applies every ruleset's patterns, `~ALL` and fnmatch included,
    /// to a name made yet or not, so purlis matches no pattern itself. The shape-only rules do
    /// not count: a `~ALL` ruleset of them would otherwise keep every branch from every chat. A
    /// sign-in on a ruleset's bypass list skips them too, which changes how a write looks, not
    /// who the branch is kept for.
    ///
    /// Only GitHub's own `404 Branch not protected`, and `404 Branch not found` for a branch not
    /// made yet, are no classic protection. GitHub answers a sign-in without admin access a plain
    /// `404 Not Found` or a `403` that says so (`protection_not_shown`) for it, protected or
    /// not; then the branch's own `protected` (`branches/{branch}`, read access) answers instead;
    /// GitHub may set it for a ruleset of any kind as well, so it may refuse more, never less. Any
    /// other answer, a rate limit's or a single sign-on's `403` included, is an error, so the push
    /// is refused, and so is a page of rules that may have more behind it.
    ///
    /// What this cannot see: a classic protection pattern that would cover a branch not made yet
    /// (GitHub reads classic protection only by a branch that exists, and lists its patterns only
    /// to admins). A ruleset covers such a name; a classic rule covers the branch from its first
    /// update on.
    fn forge_protects_branch(
        &self,
        caller: &Caller,
        path: &str,
        branch: &str,
    ) -> Result<BranchRules, ForgeError> {
        let (owner, name) = owner_name(path);
        let repo = format!("repos/{}/{}", quote(owner), quote(name));
        let api = format!(
            "{repo}/rules/branches/{}?per_page={RULES_PER_PAGE}",
            quote(branch)
        );
        let doing = format!("reading the rules for {branch} in {path}");
        let rules = self.0.ask(caller, &Call::get(&api, LIST_TIMEOUT), &doing)?;
        let rules = rules
            .as_array()
            .ok_or_else(|| ForgeError::new(format!("{doing}: GitHub answered no list")))?;
        if rules
            .iter()
            .any(|rule| !SHAPE_ONLY.contains(&rule["type"].as_str().unwrap_or_default()))
        {
            return Ok(BranchRules::Protected);
        }
        if rules.len() >= RULES_PER_PAGE {
            return Err(ForgeError::new(format!(
                "{doing}: GitHub gave a full page of rules, and purlis reads only one"
            )));
        }
        let api = format!("{repo}/branches/{}/protection", quote(branch));
        let doing = format!("reading the branch protection of {branch} in {path}");
        // GitHub answers a sign-in without admin access `404 Not Found` or a `403` that says so,
        // protected or not: the branch's own `protected`, which read access gives, answers in its
        // place. A `403` of any other kind is a failed read ([`protection_not_shown`]).
        let not_admin = std::cell::Cell::new(false);
        let missing = |reply: &Reply| {
            if a_404_saying(reply, &[BRANCH_NOT_PROTECTED, BRANCH_NOT_FOUND]) {
                return true;
            }
            let refused = protection_not_shown(reply) || a_404_saying(reply, &[NOT_FOUND]);
            not_admin.set(refused);
            refused
        };
        if self.0.found(caller, &api, &doing, missing)?.is_some() {
            return Ok(BranchRules::Protected);
        }
        if !not_admin.get() {
            return Ok(BranchRules::Open);
        }
        let api = format!("{repo}/branches/{}", quote(branch));
        let doing = format!("reading whether {branch} is protected in {path}");
        let gone = |reply: &Reply| a_404_saying(reply, &[BRANCH_NOT_FOUND]);
        let Some(record) = self.0.found(caller, &api, &doing, gone)? else {
            return Ok(BranchRules::Open);
        };
        match record["protected"].as_bool() {
            Some(true) => Ok(BranchRules::Protected),
            Some(false) => Ok(BranchRules::Open),
            None => Err(ForgeError::new(format!(
                "{doing}: GitHub did not say whether it is protected"
            ))),
        }
    }

    /// The pull request's reviews, oldest first, as GitHub lists them: each one's login, the
    /// kind of account (`user.type`, an App's login ending in `[bot]`), its state and the
    /// `commit_id` it reviewed. At most [`REVIEW_PAGES`] pages of [`REVIEWS_PER_PAGE`] are
    /// read. **Only a list read whole is an answer** (Q277): where the last page read is full,
    /// a later review may take an approval back, and a review that names no login, state or
    /// commit may be one that does, so either is an error, which reads as no approval.
    fn reviews(&self, caller: &Caller, path: &str, pr: &Pr) -> Result<Vec<Review>, ForgeError> {
        let (owner, name) = owner_name(path);
        let api = format!(
            "repos/{}/{}/pulls/{}/reviews",
            quote(owner),
            quote(name),
            pr.number
        );
        let doing = format!("reading pull request #{}'s reviews in {path}", pr.number);
        let mut reviews = Vec::new();
        for page in 1..=REVIEW_PAGES {
            let call = Call::get(
                format!("{api}?per_page={REVIEWS_PER_PAGE}&page={page}"),
                LIST_TIMEOUT,
            );
            let listed = self.0.ask(caller, &call, &doing)?;
            let listed = listed
                .as_array()
                .ok_or_else(|| ForgeError::new(format!("{doing}: GitHub answered no list")))?;
            let read = listed
                .iter()
                .map(review_of)
                .collect::<Option<Vec<Review>>>()
                .ok_or_else(|| {
                    ForgeError::new(format!(
                        "{doing}: GitHub listed a review with no login, state or commit"
                    ))
                })?;
            reviews.extend(read);
            if listed.len() < REVIEWS_PER_PAGE {
                return Ok(reviews);
            }
        }
        Err(ForgeError::new(format!(
            "{doing}: it has more reviews than purlis reads, so purlis reads no approval from them"
        )))
    }

    /// GitHub's `compare/{base}...{head}`, read whole or said to be cut: each file's `patch`
    /// under a `diff --git` line. A list of [`COMPARED_FILES`] may be cut, and a file with
    /// changed lines and no patch is one GitHub would not show, so either is not `whole`. A
    /// file with no lines to show (a binary file, or a rename alone) says so.
    fn changes(
        &self,
        caller: &Caller,
        path: &str,
        base: &str,
        head: &str,
    ) -> Result<Changes, ForgeError> {
        let (owner, name) = owner_name(path);
        let api = format!(
            "repos/{}/{}/compare/{}...{}",
            quote(owner),
            quote(name),
            quote(base),
            quote(head)
        );
        let doing = format!("reading the changes of {head} into {base} in {path}");
        let record = self.0.ask(caller, &Call::get(&api, LIST_TIMEOUT), &doing)?;
        let files = record["files"]
            .as_array()
            .ok_or_else(|| ForgeError::new(format!("{doing}: GitHub listed no files")))?;
        let mut text = String::new();
        let mut whole = files.len() < COMPARED_FILES;
        for file in files {
            let Some(to) = file["filename"].as_str() else {
                whole = false;
                continue;
            };
            let from = file["previous_filename"].as_str().unwrap_or(to);
            text.push_str(&format!("diff --git a/{from} b/{to}\n"));
            match file["patch"].as_str() {
                Some(patch) => {
                    text.push_str(patch);
                    text.push('\n');
                }
                None if file["changes"].as_u64() == Some(0) => {
                    text.push_str("No lines to show: a binary file, or a rename alone.\n");
                }
                None => whole = false,
            }
        }
        Ok(Changes { text, whole })
    }

    /// GitHub's `compare/{from}...{to}`: its `ahead_by`.
    fn commits_between(
        &self,
        caller: &Caller,
        path: &str,
        from: &str,
        to: &str,
    ) -> Result<u32, ForgeError> {
        let (owner, name) = owner_name(path);
        let api = format!(
            "repos/{}/{}/compare/{}...{}",
            quote(owner),
            quote(name),
            quote(from),
            quote(to)
        );
        let doing = format!("comparing {from} with {to} in {path}");
        let record = self.0.ask(caller, &Call::get(&api, LIST_TIMEOUT), &doing)?;
        record["ahead_by"]
            .as_u64()
            .and_then(|ahead| u32::try_from(ahead).ok())
            .ok_or_else(|| ForgeError::new(format!("{doing}: GitHub named no count")))
    }

    fn body(&self, caller: &Caller, path: &str, pr: &Pr) -> Result<String, ForgeError> {
        let (owner, name) = owner_name(path);
        let api = format!("repos/{}/{}/pulls/{}", quote(owner), quote(name), pr.number);
        let doing = format!(
            "reading pull request #{}'s description in {path}",
            pr.number
        );
        let record = self.0.ask(caller, &Call::get(&api, LIST_TIMEOUT), &doing)?;
        // GitHub answers `"body": null` for a pull request opened with none.
        Ok(record["body"].as_str().unwrap_or_default().to_string())
    }

    fn set_body(&self, caller: &Caller, path: &str, pr: &Pr, body: &str) -> Result<(), ForgeError> {
        let (owner, name) = owner_name(path);
        let api = format!("repos/{}/{}/pulls/{}", quote(owner), quote(name), pr.number);
        let doing = format!(
            "writing pull request #{}'s description in {path}",
            pr.number
        );
        let call = Call::write(Method::Patch, api, vec![Field::text("body", body)]);
        self.0.ask(caller, &call, &doing).map(|_| ())
    }

    fn recently_closed(
        &self,
        caller: &Caller,
        path: &str,
        asking: super::pr::Asking,
    ) -> Result<super::pr::Polled<Vec<super::pr::Closed>>, ForgeError> {
        let doing = format!("reading the requests that closed lately in {path}");
        let call = super::closed::asked(super::closed::call(Kind::GitHub, path, None)?, asking);
        let reply = self.0.sent(caller, &call, &doing)?;
        super::closed::read(Kind::GitHub, &reply, &doing)
    }

    fn by_head(
        &self,
        caller: &Caller,
        path: &str,
        branch: &str,
    ) -> Result<Option<Request>, ForgeError> {
        let (owner, _) = owner_name(path);
        self.request_from(caller, path, owner, path, branch)
    }

    /// One `OpenMergeability` read: the hundred open pull requests updated most lately, each
    /// with GitHub's `mergeable` word. `MERGEABLE` is Clean, `CONFLICTING` Conflicts, and
    /// `UNKNOWN`, a word GitHub adds later or none, Unknown: GitHub works it out after a push, and
    /// says so until it has. An answer with no list is an error, never an empty one.
    fn open_mergeability(
        &self,
        caller: &Caller,
        path: &str,
    ) -> Result<Vec<super::pr::Merging>, ForgeError> {
        let (owner, name) = owner_name(path);
        let doing = format!("reading how the open pull requests of {path} merge");
        let answer = self.0.ask(
            caller,
            &Call::graphql(
                graphql::open_mergeability::QUERY,
                vec![
                    Field::text("owner", owner),
                    Field::text("name", name),
                    Field::typed("first", &super::pr::OPEN_MERGEABILITY_LISTED.to_string()),
                ],
                LIST_TIMEOUT,
            ),
            &doing,
        )?;
        let Some(nodes) = answer["data"]["repository"]["pullRequests"]["nodes"].as_array() else {
            return Err(ForgeError::new(format!("{doing}: GitHub listed none")));
        };
        nodes
            .iter()
            .map(|node| {
                let number = node["number"].as_u64().ok_or_else(|| {
                    ForgeError::new(format!("{doing}: GitHub named a pull request no number"))
                })?;
                let mergeable = match node["mergeable"].as_str() {
                    Some("MERGEABLE") => super::pr::Mergeable::Clean,
                    Some("CONFLICTING") => super::pr::Mergeable::Conflicts,
                    _ => super::pr::Mergeable::Unknown,
                };
                Ok(super::pr::Merging {
                    number,
                    mergeable,
                    head: node["headRefOid"]
                        .as_str()
                        .and_then(super::pr::whole_commit),
                })
            })
            .collect()
    }

    fn request_auto_merge(
        &self,
        caller: &Caller,
        path: &str,
        pr: &Pr,
        head_sha: &str,
    ) -> Result<AutoMerge, ForgeError> {
        let (owner, name) = owner_name(path);
        let number = pr.number.to_string();
        let doing = format!("reading how {path} merges");
        let answer = self.0.ask(
            caller,
            &Call::graphql(
                SETTINGS,
                vec![
                    Field::text("owner", owner),
                    Field::text("name", name),
                    Field::typed("number", &number),
                ],
                LIST_TIMEOUT,
            ),
            &doing,
        )?;
        let settings = &answer["data"]["repository"];
        if settings["autoMergeAllowed"] != Value::Bool(true) {
            return Ok(not_allowed(format!(
                "{path} does not allow auto-merge: its \"Allow auto-merge\" setting is off, or \
                 its plan has none (GitHub offers none for a private repo on the Free plan)"
            )));
        }
        let Some(&(_, method)) = GITHUB_METHODS
            .iter()
            .find(|(setting, _)| settings[*setting] == Value::Bool(true))
        else {
            return Err(ForgeError::new(format!("{path} allows no merge method")));
        };
        let Some(id) = settings["pullRequest"]["id"].as_str() else {
            return Err(ForgeError::new(format!(
                "{doing}: no pull request #{number}"
            )));
        };
        let call = Call::mutation(
            ENABLE,
            vec![
                Field::text("id", id),
                Field::text("method", method),
                Field::text("head", head_sha),
            ],
            LIST_TIMEOUT,
        );
        match self.0.said(caller, &call) {
            Ok(Err(why)) if github_refused_saying(&why, &[GITHUB_AUTO_MERGE_NOT_ALLOWED]) => {
                Ok(not_allowed(why))
            }
            said => not_queued_when(
                said,
                |why| github_refused_saying(why, &GITHUB_NOTHING_TO_WAIT_FOR),
                &format!("asking {path} to auto-merge #{number}"),
            ),
        }
    }

    /// One GraphQL read of the repo's merge methods and the pull request's state, head,
    /// `mergeStateStatus` and `reviewDecision`; the checks at the head, read by the commit as
    /// `checks_at` reads them, and held to `gate`; then REST's merge with `sha`, by the repo's
    /// preferred method. Only `CLEAN` and `HAS_HOOKS` merge: GitHub's own word that every
    /// required check passed and no rule blocks it. A review GitHub says is required or asked
    /// changes refuses it even then, so a token that may bypass a rule never does so here.
    ///
    /// **No check at a settled head** is settled by [`Self::checks_expected`]: it merges with
    /// none only when neither this pull request's earlier commits nor the repository's other
    /// pull requests into the same branch ever had one.
    ///
    /// **A base that lands through a merge queue** is not merged directly: once the checks
    /// let it through, the pull request is put in the queue at `head_sha`
    /// ([`Ready::Queued`]).
    fn merge_when_ready(
        &self,
        caller: &Caller,
        path: &str,
        pr: &Pr,
        at: &Pinned,
        gate: Gate,
    ) -> Result<Ready, ForgeError> {
        let head_sha = at.sha;
        let (owner, name) = owner_name(path);
        let number = pr.number.to_string();
        let doing = format!("reading whether #{number} of {path} can merge");
        let answer = self.0.ask(
            caller,
            &Call::graphql(
                graphql::merge_ready::QUERY,
                vec![
                    Field::text("owner", owner),
                    Field::text("name", name),
                    Field::typed("number", &number),
                ],
                LIST_TIMEOUT,
            ),
            &doing,
        )?;
        let repo = &answer["data"]["repository"];
        let found = &repo["pullRequest"];
        if !found.is_object() {
            return Err(ForgeError::new(format!(
                "{doing}: no pull request #{number}"
            )));
        }
        match found["state"].as_str() {
            Some("OPEN") => {}
            Some("MERGED") => return Ok(Ready::Merged),
            _ => {
                return Ok(Ready::Refused(format!(
                    "#{number} is closed without merging"
                )));
            }
        }
        if found["isDraft"] == Value::Bool(true) {
            return Ok(Ready::Refused(format!("#{number} is a draft")));
        }
        if found["headRefOid"].as_str() != Some(head_sha) {
            return Ok(Ready::Refused(format!(
                "#{number} is no longer at the commit this save pushed, {head_sha}"
            )));
        }
        // Whose request this is, asked of GitHub at every look and for the person's merge too:
        // which request to merge is kept in a file on this machine, and GitHub is the truth.
        if let Some(not_ours) = not_this_saves(
            &format!("#{number}"),
            at,
            found["headRefName"].as_str(),
            found["baseRefName"].as_str(),
            found["body"].as_str(),
            found["isCrossRepository"] == Value::Bool(false),
        ) {
            return Ok(not_ours);
        }
        let gate = held_to_the_forges_clock(gate, found["updatedAt"].as_str());
        // The person's own "merge it as it stands" passes over the checks, so they are not
        // read for it; every rule GitHub itself enforces below still holds.
        if gate != Gate::Person {
            match check_gate(&self.checks_at(caller, path, head_sha, pr.number), gate) {
                Gated::Go => {}
                Gated::Stop(stopped) => return Ok(stopped),
                Gated::NoneRan => {
                    let expected = self.checks_expected(caller, path, pr, found, head_sha);
                    if let Some(waits) = none_will_run(expected) {
                        return Ok(waits);
                    }
                }
            }
        }
        if let Some(review) = found["reviewDecision"]
            .as_str()
            .filter(|d| matches!(*d, "REVIEW_REQUIRED" | "CHANGES_REQUESTED"))
        {
            return Ok(Ready::Refused(format!(
                "#{number} needs an approving review first ({})",
                if review == "CHANGES_REQUESTED" {
                    "a reviewer asked for changes"
                } else {
                    "the branch requires one"
                }
            )));
        }
        let status = found["mergeStateStatus"].as_str().unwrap_or("");
        match status {
            "CLEAN" | "HAS_HOOKS" => {}
            // What `UNSTABLE` means is a check that is not required and did not pass: exactly
            // what the person's "merge it as it stands" is for.
            "UNSTABLE" if gate == Gate::Person => {}
            "UNKNOWN" => {
                return Ok(Ready::Waiting(format!(
                    "GitHub is still working out whether #{number} can merge"
                )));
            }
            // No review is asked for (that was refused above), so what blocks it is a check the
            // branch requires that has not reported, or another rule of the branch: it may
            // clear by itself, so it waits. The person's merge cannot pass a forge's own rule.
            "BLOCKED" if gate != Gate::Person => {
                return Ok(Ready::Stalled(format!(
                    "GitHub blocks #{number}: a check its branch requires has not reported, or \
                     another rule of the branch is not met"
                )));
            }
            "BLOCKED" => {
                return Ok(Ready::Refused(format!(
                    "GitHub blocks #{number}: a rule its branch has, such as a check it \
                     requires, is not met, and purlis does not merge past a rule of the forge's"
                )));
            }
            "DIRTY" => {
                return Ok(Ready::Refused(format!(
                    "#{number} conflicts with its base branch"
                )));
            }
            "BEHIND" => {
                return Ok(Ready::Refused(format!(
                    "#{number} is behind its base branch, which must be up to date to merge"
                )));
            }
            // purlis read every check at the head as passed, and GitHub still counts one as
            // not: its own roll-up is behind, or a check purlis cannot see is. Asked again.
            "UNSTABLE" => {
                return Ok(Ready::Waiting(format!(
                    "GitHub still counts a check on #{number} as not passed"
                )));
            }
            other => {
                return Ok(Ready::Refused(format!(
                    "GitHub says #{number} cannot merge ({})",
                    if other.is_empty() {
                        "no merge state"
                    } else {
                        other
                    }
                )));
            }
        }
        if found["isMergeQueueEnabled"] == Value::Bool(true) {
            // The queue merges by its own rule and writes its own message.
            let how = MergeAs {
                squash: false,
                title: None,
                message: None,
            };
            return Ok(match self.enqueue_at(caller, path, pr, head_sha, &how) {
                Ok(_) => Ready::Queued(format!(
                    "#{number} is in its base branch's merge queue, which merges it in its turn"
                )),
                // GitHub's words for a branch that takes only signed commits (#5630): named.
                Err(why)
                    if crate::signingsetup::retry::refused_unsigned(Kind::GitHub, why.said()) =>
                {
                    Ready::Refused(format!(
                        "GitHub only accepts signed commits here: #{number}'s commits aren't all \
                         signed, so its merge queue won't take it"
                    ))
                }
                Err(why) => Ready::Refused(format!(
                    "#{number} lands through a merge queue, and GitHub would not take it: {}",
                    why.said()
                )),
            });
        }
        // GitHub's REBASE refuses a request it cannot replay, as one holding a merge commit it
        // took a conflict's settling in can be (measured on purlis-plane#2280, 2026-11-05:
        // mergeable, and `canBeRebased: false`), so that request takes the next method allowed.
        // Only a clear false counts. A repo that allows nothing else is asked anyway, and its
        // refusal is what the request is told.
        let rebases = found["canBeRebased"] != Value::Bool(false);
        let allowed = |setting: &str| repo[setting] == Value::Bool(true);
        let Some(&(_, method)) = GITHUB_METHODS
            .iter()
            .find(|(setting, method)| allowed(setting) && (rebases || *method != "REBASE"))
            .or_else(|| GITHUB_METHODS.iter().find(|(setting, _)| allowed(setting)))
        else {
            return Err(ForgeError::new(format!("{path} allows no merge method")));
        };
        let api = format!(
            "repos/{}/{}/pulls/{}/merge",
            quote(owner),
            quote(name),
            pr.number
        );
        let call = Call::write(
            Method::Put,
            api,
            vec![
                Field::text("merge_method", &method.to_ascii_lowercase()),
                Field::text("sha", head_sha),
            ],
        );
        let doing = format!("merging #{number} of {path}");
        match self.0.answered(caller, &call, &doing)? {
            Ok(answer) if answer["merged"] == Value::Bool(true) => Ok(Ready::Merged),
            Ok(answer) => Ok(Ready::Refused(format!(
                "GitHub did not merge #{number} ({})",
                answer["message"].as_str().unwrap_or("no message")
            ))),
            Err(why) => Ok(Ready::Refused(why)),
        }
    }

    /// `isMergeQueueEnabled`: GitHub's own answer for the pull request's base branch, so a
    /// queue that a ruleset turns on is seen as well as one a branch protection rule does.
    fn lands_through_queue(
        &self,
        caller: &Caller,
        path: &str,
        pr: &Pr,
    ) -> Result<bool, ForgeError> {
        let found = self.queue_probe(caller, path, pr)?;
        match found["isMergeQueueEnabled"].as_bool() {
            Some(queued) => Ok(queued),
            None => Err(ForgeError::new(format!(
                "reading whether #{} of {path} lands through a merge queue: GitHub did not say",
                pr.number
            ))),
        }
    }

    /// REST's merge, with `sha`: GitHub answers 409 and merges nothing when the head is no
    /// longer that commit. A subject or body `how` gives is sent (charter's, so the trailer is on
    /// the commit); one it leaves `None` is not, and GitHub writes the repo's default.
    fn merge_at(
        &self,
        caller: &Caller,
        path: &str,
        pr: &Pr,
        head_sha: &str,
        how: &MergeAs,
    ) -> Result<MergedAt, ForgeError> {
        let (owner, name) = owner_name(path);
        let api = format!(
            "repos/{}/{}/pulls/{}/merge",
            quote(owner),
            quote(name),
            pr.number
        );
        let method = if how.squash { "squash" } else { "merge" };
        let mut fields = vec![Field::text("merge_method", method)];
        if let Some(title) = &how.title {
            fields.push(Field::text("commit_title", title));
        }
        if let Some(message) = &how.message {
            fields.push(Field::text("commit_message", message));
        }
        fields.push(Field::text("sha", head_sha));
        let call = Call::write(Method::Put, api, fields);
        let doing = format!("merging pull request #{} of {path} ({method})", pr.number);
        let answer = self.0.ask_write(caller, &call, &doing)?;
        // A 200 that does not say merged leaves the merge unknown (#9949).
        if answer["merged"] != Value::Bool(true) {
            return Err(ForgeError::unconfirmed(format!(
                "{doing}: GitHub did not confirm a merge ({})",
                answer["message"].as_str().unwrap_or("no message")
            )));
        }
        Ok(MergedAt::Now)
    }

    /// `enqueuePullRequest` with `expectedHeadOid`. The queue merges by the method its own
    /// rule sets and writes its own message, so `how` is not GitHub's to take here.
    fn enqueue_at(
        &self,
        caller: &Caller,
        path: &str,
        pr: &Pr,
        head_sha: &str,
        _how: &MergeAs,
    ) -> Result<super::pr::Enqueued, ForgeError> {
        // A failed probe sent no write (#10062): never read as a request that may be queued.
        let found = self
            .queue_probe(caller, path, pr)
            .map_err(ForgeError::before_any_write)?;
        let Some(id) = found["id"].as_str() else {
            return Err(ForgeError::new(format!(
                "reading #{} of {path}: GitHub named no pull request id",
                pr.number
            )));
        };
        let doing = format!(
            "putting #{} of {path} in its merge queue at {head_sha}",
            pr.number
        );
        let answer = self.0.ask_write(
            caller,
            &Call::mutation(
                graphql::enqueue::QUERY,
                vec![Field::text("id", id), Field::text("head", head_sha)],
                LIST_TIMEOUT,
            ),
            &doing,
        )?;
        // `expectedHeadOid` is what pins the head: GitHub refuses the mutation at any other.
        // The entry's `headCommit` is no check of it, since an entry still waiting for its
        // checks names none (the schema lets it be null), so any entry GitHub answers is one.
        let entry = &answer["data"]["enqueuePullRequest"]["mergeQueueEntry"];
        if !entry.is_object() {
            // Whether it was queued is not known (#9949): never read as a refusal.
            return Err(ForgeError::unconfirmed(format!(
                "{doing}: GitHub answered with no merge queue entry"
            )));
        }
        Ok(super::pr::Enqueued {
            position: entry["position"]
                .as_u64()
                .and_then(|at| u32::try_from(at).ok()),
        })
    }

    /// The pull request's `merged`, `closed`, `headRefOid`, `baseRefName` and `mergeQueueEntry`,
    /// in one GraphQL read: merged or queued only while its head is still `head_sha` and its base
    /// is still `base`, closed at any head and into any base.
    fn landing_at(
        &self,
        caller: &Caller,
        path: &str,
        pr: &Pr,
        head_sha: &str,
        base: &str,
    ) -> Result<Landing, ForgeError> {
        let (owner, name) = owner_name(path);
        let number = pr.number.to_string();
        let doing = format!(
            "reading whether #{} of {path} landed at {head_sha}",
            pr.number
        );
        let answer = self.0.ask(
            caller,
            &Call::graphql(
                graphql::landing::QUERY,
                vec![
                    Field::text("owner", owner),
                    Field::text("name", name),
                    Field::typed("number", &number),
                ],
                LIST_TIMEOUT,
            ),
            &doing,
        )?;
        let found = &answer["data"]["repository"]["pullRequest"];
        let (Some(merged), Some(closed), Some(head), Some(into)) = (
            found["merged"].as_bool(),
            found["closed"].as_bool(),
            found["headRefOid"].as_str(),
            found["baseRefName"].as_str(),
        ) else {
            return Err(ForgeError::new(format!(
                "{doing}: GitHub named no merged or closed state, head or base for #{}",
                pr.number
            )));
        };
        // GitHub says a merged request is closed too: merged is read first, at its head.
        Ok(if closed && !merged {
            Landing::Closed
        } else if head != head_sha || into != base {
            Landing::Open
        } else if merged {
            Landing::Merged
        } else if found["mergeQueueEntry"].is_object() {
            Landing::Queued
        } else {
            Landing::Open
        })
    }

    /// By the commit alone: GitHub's check runs and commit statuses hang off the sha, not the
    /// pull request, so the request's number is not asked for.
    fn checks_at(&self, caller: &Caller, path: &str, sha: &str, _request: u64) -> Checks {
        checks::guarded(sha, || {
            let (owner, name) = owner_name(path);
            let base = format!("repos/{}/{}/commits/{sha}", quote(owner), quote(name));
            // Every page, up to the bound: a commit can carry more checks than one holds.
            let pages = |list: &str, n: u64| match n {
                1 => format!("{base}/{list}?per_page=100"),
                n => format!("{base}/{list}?per_page=100&page={n}"),
            };
            let runs = checks::every_page("check_runs", "check runs", |n| {
                self.0.ask(
                    caller,
                    &Call::get(pages("check-runs", n), LIST_TIMEOUT),
                    &format!("reading the check runs at {sha} of {path}"),
                )
            })?;
            let statuses = checks::every_page("statuses", "commit statuses", |n| {
                self.0.ask(
                    caller,
                    &Call::get(pages("status", n), LIST_TIMEOUT),
                    &format!("reading the commit statuses at {sha} of {path}"),
                )
            })?;
            Ok(checks::github(&runs, &statuses))
        })
    }

    fn required_checks(
        &self,
        caller: &Caller,
        path: &str,
        branch: &str,
    ) -> Result<checks::Required, ForgeError> {
        let (owner, name) = owner_name(path);
        let repo = format!("repos/{}/{}", quote(owner), quote(name));
        let api = format!(
            "{repo}/rules/branches/{}?per_page={RULES_PER_PAGE}",
            quote(branch)
        );
        let doing = checks::reading_required(path, branch);
        let unreadable = |why: &str| Ok(checks::Required::Unreadable(why.to_owned()));
        let rules = self.0.ask(caller, &Call::get(&api, LIST_TIMEOUT), &doing)?;
        let Some(rules) = rules.as_array() else {
            return unreadable("GitHub answered no list of rules");
        };
        if rules.len() >= RULES_PER_PAGE {
            return unreadable("GitHub gave a full page of rules, and purlis reads only one");
        }
        let shown = self.branch_shown(caller, path, branch)?;
        Ok(checks::github_required(rules, shown.as_ref()))
    }

    fn annotations(
        &self,
        caller: &Caller,
        path: &str,
        check: &FailedCheck,
    ) -> Result<Vec<Annotation>, ForgeError> {
        let Some(run) = check.run else {
            return Ok(Vec::new());
        };
        let (owner, name) = owner_name(path);
        // The first page: what broke is asked for first, and a run can carry thousands.
        let answer = self.0.ask(
            caller,
            &Call::get(
                format!(
                    "repos/{}/{}/check-runs/{run}/annotations?per_page=50",
                    quote(owner),
                    quote(name)
                ),
                LIST_TIMEOUT,
            ),
            &format!("reading what check run {run} of {path} found"),
        )?;
        Ok(checks::github_annotations(&answer)?)
    }

    fn open_on_branch(
        &self,
        caller: &Caller,
        path: &str,
        branch: &str,
    ) -> Result<Option<Value>, Raised> {
        let (owner, name) = owner_name(path);
        let asked = format!(
            "repos/{}/{}/pulls?state=open&head={}:{}&per_page=1",
            quote(owner),
            quote(name),
            quote(owner),
            quote(branch)
        );
        first_field(self.0.best_effort(caller, &asked), "number")
    }

    fn ci_at(
        &self,
        caller: &Caller,
        path: &str,
        branch: &str,
    ) -> Result<super::backend::CiAt, Raised> {
        self.rollup(caller, path, branch)
    }

    fn keep_images(
        &self,
        caller: &Caller,
        path: &str,
        pr: &Pr,
        images: &[Image],
    ) -> Result<Vec<String>, ForgeError> {
        proof::keep(&self.0, caller, path, pr, images)
    }

    fn comment(
        &self,
        caller: &Caller,
        path: &str,
        pr: &Pr,
        body: &str,
    ) -> Result<String, ForgeError> {
        let (owner, name) = owner_name(path);
        let api = format!(
            "repos/{}/{}/issues/{}/comments",
            quote(owner),
            quote(name),
            pr.number
        );
        let doing = format!("commenting on pull request #{} in {path}", pr.number);
        let call = Call::write(Method::Post, api, vec![Field::text("body", body)]);
        self.0
            .no_automatic_write_on_a_public_repo(caller, &call, || {
                Ok(self
                    .about(caller, &RepoRecord::addressed_by(path, Kind::GitHub))?
                    .visibility)
            })?;
        let record = self.0.ask_write(caller, &call, &doing)?;
        record["html_url"]
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| {
                ForgeError::unconfirmed(format!("{doing}: the answer named no html_url"))
            })
    }
}

impl GitHub {
    /// Whether anything says a check will run on a pull request whose head has none: `Some`
    /// with the sign, in words, or `None` when the repository shows none.
    ///
    /// Two signs, both of pull requests and neither of the base branch, whose own commits may
    /// carry checks a pull request never gets (a workflow on `push` to it):
    ///
    /// - an earlier commit of this pull request had a check or a status (`found`, the
    ///   `MergeReady` answer's twenty newest commits);
    /// - another of the ten most recently updated pull requests into the same base had one at
    ///   its head.
    ///
    /// "Had one" is a commit whose `statusCheckRollup` is not null. Only that it exists is
    /// read, never its state: the roll-up's state is what turns "nothing ran" into green
    /// ([`super::checks`]), and its absence is exactly "no check run and no status".
    fn checks_expected(
        &self,
        caller: &Caller,
        path: &str,
        pr: &Pr,
        found: &Value,
        head_sha: &str,
    ) -> Result<Option<String>, ForgeError> {
        let number = pr.number;
        let had = |commit: &Value| commit["statusCheckRollup"].is_object();
        let doing = format!("reading whether {path} runs checks on pull requests");
        let own = found["commits"]["nodes"].as_array().ok_or_else(|| {
            ForgeError::new(format!("{doing}: GitHub did not list #{number}'s commits"))
        })?;
        if own
            .iter()
            .map(|node| &node["commit"])
            .any(|commit| commit["oid"].as_str() != Some(head_sha) && had(commit))
        {
            return Ok(Some(format!("an earlier commit of #{number} had checks")));
        }
        let base = found["baseRefName"].as_str().ok_or_else(|| {
            ForgeError::new(format!(
                "{doing}: GitHub named no base branch for #{number}"
            ))
        })?;
        let (owner, name) = owner_name(path);
        let answer = self.0.ask(
            caller,
            &Call::graphql(
                graphql::checks_expected::QUERY,
                vec![
                    Field::text("owner", owner),
                    Field::text("name", name),
                    // The repository's own word: a literal, never a typed field (#323).
                    Field::text("base", base),
                ],
                LIST_TIMEOUT,
            ),
            &doing,
        )?;
        let others = answer["data"]["repository"]["pullRequests"]["nodes"]
            .as_array()
            .ok_or_else(|| {
                ForgeError::new(format!("{doing}: GitHub did not list its pull requests"))
            })?;
        let sign = others
            .iter()
            .filter(|other| other["number"].as_u64() != Some(number))
            .find(|other| {
                other["commits"]["nodes"]
                    .as_array()
                    .is_some_and(|commits| commits.iter().any(|node| had(&node["commit"])))
            })
            .map(|other| match other["number"].as_u64() {
                Some(theirs) => {
                    format!("#{theirs}, another pull request into the same branch, had checks")
                }
                None => "another pull request into the same branch had checks".to_string(),
            });
        Ok(sign)
    }
}

/// The auto-merge GitHub has not got for this repo, in `words`.
fn not_allowed(words: String) -> AutoMerge {
    AutoMerge::Unavailable(Unavailable::because(
        Capability::AutoMerge,
        Reason::NotAllowed(words),
    ))
}

/// Who owns a GitHub repo: an organisation, or a person's own account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OwnerKind {
    Organisation,
    Personal,
}

impl GitHub {
    /// FG-2's owner probe: `GET users/{owner}`, whose `type` says `Organization` or `User`
    /// (GitHub REST `2022-11-28`, "Get a user"). Any account may ask it of any owner. A refusal,
    /// a timeout or any other `type` is [`UnknownWhy::Unanswered`]: silence never reads as
    /// either kind.
    fn owner_kind(&self, caller: &Caller, owner: &str) -> Result<OwnerKind, UnknownWhy> {
        let answer = self.0.probe(caller, &format!("users/{}", quote(owner)))?;
        match answer["type"].as_str() {
            Some("Organization") => Ok(OwnerKind::Organisation),
            Some("User") => Ok(OwnerKind::Personal),
            _ => Err(UnknownWhy::Unanswered),
        }
    }
}

/// The owner a reach is about: the owner itself, or a repo's owner. The instance has none.
fn owner_of(at: &Reach) -> Option<&str> {
    match at {
        Reach::Instance => None,
        Reach::Owner(owner) => Some(owner),
        Reach::Repo(path) => Some(owner_name(path).0),
    }
}

impl Capabilities for GitHub {
    /// What GitHub is known to have without asking, and what FG-2's owner probe answers.
    /// github.com has sub-issues, dependencies, boards and iterations, said of the instance
    /// only: whether one owner or repo may use them turns on its plan and settings, so a
    /// narrower reach is `Unknown` and takes its fallback. A GHES has what its version has:
    /// `Unknown`. GitHub has no epics anywhere; sub-issues are how it nests work.
    ///
    /// Issue types and a merge queue are an organisation's (#802, #1202): a personal account's
    /// repo has neither on any GitHub, and an organisation's repo on github.com has issue types.
    /// Whether an organisation's branch has a merge queue turns on its plan and rules, which
    /// are not asked. Only these two questions ask the owner, once each.
    fn support(&self, caller: &Caller, at: &Reach, what: Capability) -> Support {
        let dotcom = self.0.forge.host.eq_ignore_ascii_case("github.com");
        match what {
            // GitHub has no epics, and an issue has no status of its own, only a Projects v2
            // board's.
            Capability::Epics | Capability::ItemStatus => {
                Support::Unavailable(Unavailable::because(what, Reason::NotOnThisForge))
            }
            Capability::SubIssues
            | Capability::Dependencies
            | Capability::Boards
            | Capability::Iterations
            | Capability::CloseReasons
                if dotcom && *at == Reach::Instance =>
            {
                Support::Available
            }
            Capability::IssueTypes | Capability::MergeQueue => {
                let kind = owner_of(at)
                    .ok_or(UnknownWhy::NotProbed)
                    .and_then(|owner| self.owner_kind(caller, owner));
                match kind {
                    Ok(OwnerKind::Personal) => Support::Unavailable(Unavailable::because(
                        what,
                        Reason::NeedsTier(Tier::GitHubOrganisation),
                    )),
                    Ok(OwnerKind::Organisation) if dotcom && what == Capability::IssueTypes => {
                        Support::Available
                    }
                    Ok(OwnerKind::Organisation) => Support::Unknown(UnknownWhy::NotProbed),
                    Err(why) => Support::Unknown(why),
                }
            }
            _ => Support::Unknown(UnknownWhy::NotProbed),
        }
    }
}

#[cfg(test)]
mod capability_tests {
    use std::sync::Arc;

    use super::*;
    use crate::forge::Forge;
    use crate::forge::backend::{Fallback, Fixed, Taken};
    use crate::forge::recorded::Recorded;

    fn on(host: &str) -> GitHub {
        let recorded = Recorded::parse(r#"{"source": "none", "exchanges": []}"#).unwrap();
        let mut forge = Forge::default_of(Kind::GitHub);
        forge.host = host.to_string();
        GitHub(Asker {
            forge,
            transports: Arc::new(Fixed(Arc::new(recorded))),
        })
    }

    /// A GitHub on `host` whose only recorded answer is `users/acme`, `reply` as recorded.
    fn owner_answering(host: &str, reply: serde_json::Value) -> (GitHub, Arc<Recorded>) {
        let text = serde_json::json!({
            "source": "GitHub REST 2022-11-28, users: Get a user (type: User or Organization)",
            "exchanges": [{"call": {"endpoint": {"rest": {"method": null, "path": "users/acme"}},
                                    "fields": []},
                           "reply": reply}]});
        let recorded = Arc::new(Recorded::parse(&text.to_string()).unwrap());
        let mut forge = Forge::default_of(Kind::GitHub);
        forge.host = host.to_string();
        let github = GitHub(Asker {
            forge,
            transports: Arc::new(Fixed(recorded.clone())),
        });
        (github, recorded)
    }

    fn a_kind(kind: &str) -> serde_json::Value {
        serde_json::json!({"code": 0, "out": format!("{{\"login\": \"acme\", \"type\": \"{kind}\"}}")})
    }

    #[test]
    fn a_personal_accounts_repo_has_no_issue_types_or_merge_queue_on_any_github() {
        let personal = Unavailable::because(
            Capability::IssueTypes,
            Reason::NeedsTier(crate::forge::backend::Tier::GitHubOrganisation),
        );
        for host in ["github.com", "ghe.example.com"] {
            for at in [Reach::Repo("acme/api".into()), Reach::Owner("acme".into())] {
                let (github, recorded) = owner_answering(host, a_kind("User"));
                assert_eq!(
                    github.support(&Caller::window(), &at, Capability::IssueTypes),
                    Support::Unavailable(personal.clone()),
                    "{host} {at:?}"
                );
                assert!(recorded.unspent().is_empty(), "the owner was asked once");
                let (github, _) = owner_answering(host, a_kind("User"));
                let said = github.support(&Caller::window(), &at, Capability::MergeQueue);
                assert_eq!(
                    said,
                    Support::Unavailable(Unavailable::because(
                        Capability::MergeQueue,
                        Reason::NeedsTier(crate::forge::backend::Tier::GitHubOrganisation)
                    ))
                );
                assert_eq!(
                    said.taken(Capability::MergeQueue),
                    Taken::Fallback(Fallback::AutoMergeInLandingOrder)
                );
            }
        }
    }

    #[test]
    fn an_organisations_repo_has_issue_types_on_github_com_and_unknown_on_a_ghes() {
        let at = Reach::Repo("acme/api".into());
        let (github, recorded) = owner_answering("github.com", a_kind("Organization"));
        assert_eq!(
            github.support(&Caller::window(), &at, Capability::IssueTypes),
            Support::Available
        );
        assert!(recorded.unspent().is_empty());
        // A GHES has issue types from a version purlis has not asked.
        let (github, _) = owner_answering("ghe.example.com", a_kind("Organization"));
        assert_eq!(
            github.support(&Caller::window(), &at, Capability::IssueTypes),
            Support::Unknown(UnknownWhy::NotProbed)
        );
        // An organisation's merge queue turns on its plan and the branch's rules: not asked.
        let (github, _) = owner_answering("github.com", a_kind("Organization"));
        assert_eq!(
            github.support(&Caller::window(), &at, Capability::MergeQueue),
            Support::Unknown(UnknownWhy::NotProbed)
        );
    }

    #[test]
    fn an_owner_probe_that_is_refused_or_unclear_stays_unknown() {
        let refused = serde_json::json!({"code": 1,
            "out": "{\"message\":\"Not Found\",\"status\":\"404\"}",
            "err": "gh: Not Found (HTTP 404)", "status": 404});
        for reply in [
            refused,
            a_kind("Bot"),
            serde_json::json!({"code": 0, "out": "[]"}),
        ] {
            let (github, recorded) = owner_answering("github.com", reply);
            let at = Reach::Repo("acme/api".into());
            // Asked, and refused or answered in a kind purlis does not read: unanswered, not
            // unasked (#802).
            assert_eq!(
                github.support(&Caller::window(), &at, Capability::IssueTypes),
                Support::Unknown(UnknownWhy::Unanswered)
            );
            assert!(recorded.unspent().is_empty());
        }
    }

    #[test]
    fn a_question_the_owner_does_not_answer_asks_nothing() {
        // The recording holds one answer; nothing here may spend it.
        let (github, recorded) = owner_answering("github.com", a_kind("User"));
        let at = Reach::Repo("acme/api".into());
        for what in [
            Capability::SubIssues,
            Capability::Epics,
            Capability::ItemStatus,
            Capability::Boards,
        ] {
            let _ = github.support(&Caller::window(), &at, what);
        }
        let _ = github.support(&Caller::window(), &Reach::Instance, Capability::IssueTypes);
        assert_eq!(recorded.unspent().len(), 1);
    }

    #[test]
    fn github_com_has_sub_issues_said_of_the_instance_and_unknown_of_a_repo() {
        let github = on("github.com");
        let me = Caller::window();
        assert_eq!(
            github.support(&me, &Reach::Instance, Capability::SubIssues),
            Support::Available
        );
        let repo = Reach::Repo("o/r".into());
        assert_eq!(
            github.support(&me, &repo, Capability::SubIssues),
            Support::Unknown(UnknownWhy::NotProbed)
        );
        assert_eq!(
            github
                .support(&me, &repo, Capability::SubIssues)
                .taken(Capability::SubIssues),
            Taken::Fallback(Capability::SubIssues.fallback())
        );
    }

    #[test]
    fn github_com_keeps_a_close_reason_and_has_no_epics_at_all() {
        let github = on("github.com");
        let me = Caller::window();
        assert_eq!(
            github.support(&me, &Reach::Instance, Capability::CloseReasons),
            Support::Available
        );
        for at in [Reach::Instance, Reach::Repo("o/r".into())] {
            assert_eq!(
                github.support(&me, &at, Capability::Epics),
                Support::Unavailable(Unavailable::because(
                    Capability::Epics,
                    Reason::NotOnThisForge
                ))
            );
        }
        assert_eq!(Capability::CloseReasons.fallback(), Fallback::Hidden);
    }

    #[test]
    fn an_issue_has_no_status_of_its_own_on_any_github_only_its_boards() {
        for host in ["github.com", "ghe.example.com"] {
            let said =
                on(host).support(&Caller::window(), &Reach::Instance, Capability::ItemStatus);
            assert_eq!(
                said,
                Support::Unavailable(Unavailable::because(
                    Capability::ItemStatus,
                    Reason::NotOnThisForge
                )),
                "{host}"
            );
            assert_eq!(
                said.taken(Capability::ItemStatus),
                Taken::Fallback(Fallback::BoardStatus)
            );
        }
    }

    #[test]
    fn a_ghes_has_what_its_version_has_which_charter_has_not_asked() {
        let github = on("ghe.example.com");
        for what in Capability::ALL {
            assert_ne!(
                github.support(&Caller::window(), &Reach::Instance, what),
                Support::Available,
                "{what:?}"
            );
        }
    }

    #[test]
    fn an_unknown_capability_takes_its_fallback_and_never_the_feature() {
        for what in Capability::ALL {
            assert_eq!(
                Support::Unknown(UnknownWhy::NotProbed).taken(what),
                Taken::Fallback(what.fallback())
            );
            assert_eq!(Support::Available.taken(what), Taken::Feature);
        }
    }
}

#[cfg(test)]
mod create_mapping_tests {
    use std::sync::Arc;

    use serde_json::json;

    use crate::forge::Forge;
    use crate::forge::Kind;
    use crate::forge::backend::{Caller, ForgeRef, NewWorkItem};
    use crate::forge::recorded::Recorded;
    use crate::work::Milestone;

    fn created(answer: serde_json::Value) -> crate::work::WorkItem {
        let call = json!({"endpoint": {"rest": {"method": "POST", "path": "repos/acme/api/issues"}},
                          "fields": [{"text": ["title", "Port the picker"]},
                                     {"text": ["body", "Why."]}]});
        let text = json!({"source": "GitHub REST API version 2022-11-28, issues: Create an issue",
                          "exchanges": [{"call": call, "reply": {"code": 0, "out": answer.to_string()}}]});
        let recorded = Arc::new(Recorded::parse(&text.to_string()).unwrap());
        let backend = Forge::default_of(Kind::GitHub).backend_over(recorded);
        let new = NewWorkItem {
            title: "Port the picker".into(),
            body: "Why.".into(),
            workspace_label: None,
        };
        backend
            .create(&Caller::command(), "acme/api", &new)
            .unwrap()
    }

    fn issue() -> serde_json::Value {
        json!({"id": 1012, "node_id": "I_kwDOAcme12", "number": 12, "title": "Port the picker",
               "state": "open", "html_url": "https://github.com/acme/api/issues/12"})
    }

    #[test]
    fn a_milestone_in_githubs_answer_is_mapped_with_its_node_id_and_due_day() {
        let mut answer = issue();
        answer["milestone"] = json!({"number": 1, "node_id": "MI_kwDOAcme1", "title": "v1",
                                     "state": "open", "due_on": "2026-10-31T07:00:00Z"});
        assert_eq!(
            created(answer).milestone,
            Some(Milestone {
                forge_ref: Some(ForgeRef("MI_kwDOAcme1".into())),
                title: "v1".into(),
                due: crate::wallclock::day(2026, 10, 31),
            })
        );
    }

    #[test]
    fn no_milestone_or_no_due_date_in_githubs_answer_maps_to_none() {
        assert_eq!(created(issue()).milestone, None);
        let mut answer = issue();
        answer["milestone"] = json!({"number": 1, "title": "v1", "state": "open", "due_on": null});
        let milestone = created(answer).milestone.unwrap();
        assert_eq!((milestone.forge_ref, milestone.due), (None, None));
    }
}
