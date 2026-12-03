// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The mapping table: which forge operation a write is** (M75-30a, #7039; ADR 0128, amended
//! 2026-11-27, §1).
//!
//! Each row is a REST route (forge kind, method, exact path pattern, and at most one body key
//! whose value it fixes from a closed list) or a GraphQL mutation (forge kind, field name), and
//! gives **exactly one target**:
//!
//! - [`Target::Forge`]: an action of `guards.forge`, named forge-neutral as `object.act`, so a
//!   GitHub and a GitLab request for one act are one action;
//! - [`Target::GitUpdate`]: a pull request's branch update, which writes the head branch and is
//!   `guards.git`'s `update` (review round 1, H3);
//! - [`Target::Held`]: a fork, which stays the person's press and is asked of no policy;
//! - [`Target::NotYet`]: an act whose action is not declared in this release (an assignee change,
//!   #7806): refused before the policy is asked.
//!
//! **No row means no action**: the request is [`super::policy::Refusal::NotOnList`] and Cedar is
//! never asked. The table replaces the old `write_class` (REST) and `mutation_allowed` (GraphQL)
//! lists; it holds every write either let through, and nothing more.
//!
//! Each row also writes its **own** body keys and the keys it **carries** to another operation
//! (`labels` → `issue.label`…), as the issue's table gives them. They are data here: the closed
//! body that refuses a key outside them, and the decision of each carried key as its own
//! operation, are #7804's.
//!
//! The order a write is decided in is parse, canonicalise, map (here), the structural checks (the
//! body's, the head's ownership, the repo tie), then the policy for each action the request spans
//! ([`super::ForgeProxy::handle`]).

use super::repo::Kind;

/// **Where a row sends its request** (see the module's list).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// An action of `guards.forge`.
    Forge(&'static str),
    /// `guards.git`'s `update` on the pull request's head branch.
    GitUpdate,
    /// The person's press: never asked of a policy.
    Held,
    /// An action this release does not declare: refused before the policy is asked.
    NotYet(&'static str),
}

impl Target {
    /// The policy action the target is decided as, where it is one: `guards.forge`'s or
    /// `guards.git`'s `update`.
    pub fn action(self) -> Option<&'static str> {
        match self {
            Target::Forge(action) => Some(action),
            Target::GitUpdate => Some("update"),
            Target::Held | Target::NotYet(_) => None,
        }
    }
}

/// A body key whose value picks between two acts on one route: the row matches only where the
/// body gives `key` one of `values` (exactly, as the forge reads them).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fixed {
    pub key: &'static str,
    pub values: &'static [&'static str],
}

/// **One REST row.** `route` is matched as [`super::rest`] matches a path: `*` any one segment,
/// `#` one of digits, anything else that word, case ignored.
#[derive(Debug, Clone, Copy)]
pub struct RestRow {
    pub kind: Kind,
    pub method: &'static str,
    pub route: &'static [&'static str],
    pub fixed: Option<Fixed>,
    pub own: &'static [&'static str],
    pub carried: &'static [(&'static str, &'static str)],
    pub target: Target,
}

/// **One GraphQL row**: a top-level mutation field.
#[derive(Debug, Clone, Copy)]
pub struct MutationRow {
    pub kind: Kind,
    pub name: &'static str,
    pub own: &'static [&'static str],
    pub carried: &'static [(&'static str, &'static str)],
    pub target: Target,
}

const fn rest(
    kind: Kind,
    method: &'static str,
    route: &'static [&'static str],
    own: &'static [&'static str],
    carried: &'static [(&'static str, &'static str)],
    target: Target,
) -> RestRow {
    RestRow {
        kind,
        method,
        route,
        fixed: None,
        own,
        carried,
        target,
    }
}

const fn mutation(
    kind: Kind,
    name: &'static str,
    own: &'static [&'static str],
    carried: &'static [(&'static str, &'static str)],
    target: Target,
) -> MutationRow {
    MutationRow {
        kind,
        name,
        own,
        carried,
        target,
    }
}

use Kind::{GitHub, GitLab};
use Target::{Forge, GitUpdate, Held, NotYet};

const NONE: &[(&str, &str)] = &[];
const BODY: &[&str] = &["body"];

const GITHUB_ISSUE_CARRIED: &[(&str, &str)] = &[
    ("labels", "issue.label"),
    ("assignees", "issue.assign"),
    ("assignee", "issue.assign"),
    ("milestone", "issue.milestone"),
];
const GITLAB_MR_CARRIED: &[(&str, &str)] = &[
    ("labels", "issue.label"),
    ("assignee_id", "pull.assign"),
    ("assignee_ids", "pull.assign"),
    ("reviewer_ids", "pull.request_reviewers"),
    ("milestone_id", "pull.milestone"),
];
const GITLAB_MR_UPDATE_CARRIED: &[(&str, &str)] = &[
    ("labels", "issue.label"),
    ("assignee_id", "pull.assign"),
    ("assignee_ids", "pull.assign"),
    ("reviewer_ids", "pull.request_reviewers"),
    ("milestone_id", "pull.milestone"),
    ("add_labels", "issue.label"),
    ("remove_labels", "issue.label"),
    ("discussion_locked", "pull.lock"),
];
const GITLAB_ISSUE_CARRIED: &[(&str, &str)] = &[
    ("labels", "issue.label"),
    ("assignee_ids", "issue.assign"),
    ("milestone_id", "issue.milestone"),
];
const GITLAB_ISSUE_UPDATE_CARRIED: &[(&str, &str)] = &[
    ("labels", "issue.label"),
    ("assignee_ids", "issue.assign"),
    ("milestone_id", "issue.milestone"),
    ("add_labels", "issue.label"),
    ("remove_labels", "issue.label"),
    ("discussion_locked", "issue.lock"),
];
const GITHUB_PULL_GRAPHQL_CARRIED: &[(&str, &str)] = &[
    ("assigneeIds", "pull.assign"),
    ("milestoneId", "pull.milestone"),
    ("projectIds", "project.add_item"),
];
const GITHUB_ISSUE_GRAPHQL_CARRIED: &[(&str, &str)] = &[
    ("assigneeIds", "issue.assign"),
    ("milestoneId", "issue.milestone"),
    ("projectIds", "project.add_item"),
];

/// **Every REST write a chat may make**, by its row. Merges, releases and tags are not here: they
/// are `guards.merge`'s and `guards.release`'s, read by their own routes ([`super::rest`]).
pub const REST: &[RestRow] = &[
    // ── GitHub ──
    rest(
        GitHub,
        "POST",
        &["pulls"],
        &[
            "title",
            "body",
            "head",
            "head_repo",
            "base",
            "draft",
            "maintainer_can_modify",
        ],
        NONE,
        Forge("pull.create"),
    ),
    rest(
        GitHub,
        "PATCH",
        &["pulls", "#"],
        &["title", "body", "state", "base", "maintainer_can_modify"],
        NONE,
        Forge("pull.update"),
    ),
    rest(
        GitHub,
        "PUT",
        &["pulls", "#", "update-branch"],
        &["expected_head_sha", "update_method"],
        NONE,
        GitUpdate,
    ),
    rest(
        GitHub,
        "POST",
        &["pulls", "#", "requested_reviewers"],
        &["reviewers", "team_reviewers"],
        NONE,
        Forge("pull.request_reviewers"),
    ),
    rest(
        GitHub,
        "POST",
        &["pulls", "#", "comments"],
        &[
            "body",
            "commit_id",
            "path",
            "line",
            "side",
            "start_line",
            "start_side",
            "subject_type",
            "in_reply_to",
        ],
        NONE,
        Forge("comment.create"),
    ),
    rest(
        GitHub,
        "POST",
        &["pulls", "#", "comments", "#", "replies"],
        BODY,
        NONE,
        Forge("comment.create"),
    ),
    rest(
        GitHub,
        "PATCH",
        &["pulls", "comments", "#"],
        BODY,
        NONE,
        Forge("comment.update"),
    ),
    rest(
        GitHub,
        "POST",
        &["issues"],
        &["title", "body"],
        GITHUB_ISSUE_CARRIED,
        Forge("issue.create"),
    ),
    rest(
        GitHub,
        "PATCH",
        &["issues", "#"],
        &["title", "body", "state", "state_reason"],
        GITHUB_ISSUE_CARRIED,
        Forge("issue.update"),
    ),
    rest(
        GitHub,
        "POST",
        &["issues", "#", "comments"],
        BODY,
        NONE,
        Forge("comment.create"),
    ),
    rest(
        GitHub,
        "PATCH",
        &["issues", "comments", "#"],
        BODY,
        NONE,
        Forge("comment.update"),
    ),
    rest(
        GitHub,
        "POST",
        &["issues", "#", "labels"],
        &["labels"],
        NONE,
        Forge("issue.label"),
    ),
    rest(
        GitHub,
        "DELETE",
        &["issues", "#", "labels", "*"],
        &[],
        NONE,
        Forge("issue.label"),
    ),
    // An issue's relations (#8022): each changes the issue its path names, so each is its update.
    rest(
        GitHub,
        "POST",
        &["issues", "#", "sub_issues"],
        &["sub_issue_id"],
        NONE,
        Forge("issue.update"),
    ),
    rest(
        GitHub,
        "DELETE",
        &["issues", "#", "sub_issue"],
        &["sub_issue_id"],
        NONE,
        Forge("issue.update"),
    ),
    rest(
        GitHub,
        "PATCH",
        &["issues", "#", "sub_issues", "priority"],
        &["sub_issue_id", "after_id", "before_id"],
        NONE,
        Forge("issue.update"),
    ),
    rest(
        GitHub,
        "POST",
        &["issues", "#", "dependencies", "blocked_by"],
        &["issue_id"],
        NONE,
        Forge("issue.update"),
    ),
    rest(
        GitHub,
        "DELETE",
        &["issues", "#", "dependencies", "blocked_by", "#"],
        &[],
        NONE,
        Forge("issue.update"),
    ),
    rest(
        GitHub,
        "POST",
        &["actions", "runs", "#", "rerun"],
        &["enable_debug_logging"],
        NONE,
        Forge("ci.rerun"),
    ),
    rest(
        GitHub,
        "POST",
        &["actions", "runs", "#", "rerun-failed-jobs"],
        &["enable_debug_logging"],
        NONE,
        Forge("ci.rerun"),
    ),
    rest(
        GitHub,
        "POST",
        &["forks"],
        &["organization", "name", "default_branch_only"],
        NONE,
        Held,
    ),
    // ── GitLab ──
    rest(
        GitLab,
        "POST",
        &["merge_requests"],
        &[
            "source_branch",
            "target_branch",
            "target_project_id",
            "title",
            "description",
            "remove_source_branch",
            "squash",
            "allow_collaboration",
        ],
        GITLAB_MR_CARRIED,
        Forge("pull.create"),
    ),
    rest(
        GitLab,
        "PUT",
        &["merge_requests", "#"],
        &[
            "title",
            "description",
            "target_branch",
            "state_event",
            "remove_source_branch",
            "squash",
            "allow_collaboration",
        ],
        GITLAB_MR_UPDATE_CARRIED,
        Forge("pull.update"),
    ),
    rest(
        GitLab,
        "PUT",
        &["merge_requests", "#", "rebase"],
        &["skip_ci"],
        NONE,
        GitUpdate,
    ),
    rest(
        GitLab,
        "POST",
        &["merge_requests", "#", "notes"],
        BODY,
        NONE,
        Forge("comment.create"),
    ),
    rest(
        GitLab,
        "PUT",
        &["merge_requests", "#", "notes", "#"],
        BODY,
        NONE,
        Forge("comment.update"),
    ),
    rest(
        GitLab,
        "POST",
        &["merge_requests", "#", "discussions"],
        &["body", "position"],
        NONE,
        Forge("comment.create"),
    ),
    rest(
        GitLab,
        "POST",
        &["merge_requests", "#", "discussions", "*", "notes"],
        BODY,
        NONE,
        Forge("comment.create"),
    ),
    rest(
        GitLab,
        "PUT",
        &["merge_requests", "#", "discussions", "*"],
        &["resolved"],
        NONE,
        Forge("comment.update"),
    ),
    rest(
        GitLab,
        "POST",
        &["issues"],
        &["title", "description"],
        GITLAB_ISSUE_CARRIED,
        Forge("issue.create"),
    ),
    rest(
        GitLab,
        "PUT",
        &["issues", "#"],
        &["title", "description", "state_event"],
        GITLAB_ISSUE_UPDATE_CARRIED,
        Forge("issue.update"),
    ),
    rest(
        GitLab,
        "POST",
        &["issues", "#", "notes"],
        BODY,
        NONE,
        Forge("comment.create"),
    ),
    rest(
        GitLab,
        "PUT",
        &["issues", "#", "notes", "#"],
        BODY,
        NONE,
        Forge("comment.update"),
    ),
    rest(
        GitLab,
        "POST",
        &["uploads"],
        &["file"],
        NONE,
        Forge("upload.create"),
    ),
    rest(
        GitLab,
        "POST",
        &["pipelines", "#", "retry"],
        &[],
        NONE,
        Forge("ci.rerun"),
    ),
    rest(
        GitLab,
        "POST",
        &["fork"],
        &["namespace_id", "namespace_path", "name", "path"],
        NONE,
        Held,
    ),
];

/// **Every GraphQL mutation a chat may make**, by its row. The merge mutations are
/// `guards.merge`'s ([`super::graphql`]), and a mutation that takes only label ids is not here:
/// the proxy cannot read a label's name from its id.
pub const GRAPHQL: &[MutationRow] = &[
    // ── GitHub ──
    mutation(
        GitHub,
        "createPullRequest",
        &[
            "repositoryId",
            "baseRefName",
            "headRefName",
            "headRepositoryId",
            "title",
            "body",
            "draft",
            "maintainerCanModify",
            "clientMutationId",
        ],
        NONE,
        Forge("pull.create"),
    ),
    mutation(
        GitHub,
        "updatePullRequest",
        &[
            "pullRequestId",
            "title",
            "body",
            "baseRefName",
            "state",
            "maintainerCanModify",
            "clientMutationId",
        ],
        GITHUB_PULL_GRAPHQL_CARRIED,
        Forge("pull.update"),
    ),
    mutation(
        GitHub,
        "closePullRequest",
        &["pullRequestId", "clientMutationId"],
        NONE,
        Forge("pull.update"),
    ),
    mutation(
        GitHub,
        "reopenPullRequest",
        &["pullRequestId", "clientMutationId"],
        NONE,
        Forge("pull.update"),
    ),
    mutation(
        GitHub,
        "markPullRequestReadyForReview",
        &["pullRequestId", "clientMutationId"],
        NONE,
        Forge("pull.update"),
    ),
    mutation(
        GitHub,
        "convertPullRequestToDraft",
        &["pullRequestId", "clientMutationId"],
        NONE,
        Forge("pull.update"),
    ),
    mutation(
        GitHub,
        "updatePullRequestBranch",
        &[
            "pullRequestId",
            "expectedHeadOid",
            "updateMethod",
            "clientMutationId",
        ],
        NONE,
        GitUpdate,
    ),
    mutation(
        GitHub,
        "requestReviews",
        &[
            "pullRequestId",
            "userIds",
            "teamIds",
            "union",
            "clientMutationId",
        ],
        NONE,
        Forge("pull.request_reviewers"),
    ),
    mutation(
        GitHub,
        "addComment",
        &["subjectId", "body", "clientMutationId"],
        NONE,
        Forge("comment.create"),
    ),
    mutation(
        GitHub,
        "updateIssueComment",
        &["id", "body", "clientMutationId"],
        NONE,
        Forge("comment.update"),
    ),
    mutation(
        GitHub,
        "addPullRequestReviewComment",
        &[
            "pullRequestId",
            "pullRequestReviewId",
            "commitOID",
            "body",
            "path",
            "position",
            "inReplyTo",
            "clientMutationId",
        ],
        NONE,
        Forge("comment.create"),
    ),
    mutation(
        GitHub,
        "addPullRequestReviewThread",
        &[
            "pullRequestId",
            "pullRequestReviewId",
            "body",
            "path",
            "line",
            "side",
            "startLine",
            "startSide",
            "subjectType",
            "clientMutationId",
        ],
        NONE,
        Forge("comment.create"),
    ),
    mutation(
        GitHub,
        "addPullRequestReviewThreadReply",
        &[
            "pullRequestReviewThreadId",
            "pullRequestReviewId",
            "body",
            "clientMutationId",
        ],
        NONE,
        Forge("comment.create"),
    ),
    mutation(
        GitHub,
        "resolveReviewThread",
        &["threadId", "clientMutationId"],
        NONE,
        Forge("comment.update"),
    ),
    mutation(
        GitHub,
        "unresolveReviewThread",
        &["threadId", "clientMutationId"],
        NONE,
        Forge("comment.update"),
    ),
    mutation(
        GitHub,
        "createIssue",
        &[
            "repositoryId",
            "title",
            "body",
            "issueTemplate",
            "clientMutationId",
        ],
        GITHUB_ISSUE_GRAPHQL_CARRIED,
        Forge("issue.create"),
    ),
    mutation(
        GitHub,
        "updateIssue",
        &["id", "title", "body", "state", "clientMutationId"],
        GITHUB_ISSUE_GRAPHQL_CARRIED,
        Forge("issue.update"),
    ),
    mutation(
        GitHub,
        "closeIssue",
        &["issueId", "stateReason", "clientMutationId"],
        NONE,
        Forge("issue.update"),
    ),
    mutation(
        GitHub,
        "reopenIssue",
        &["issueId", "clientMutationId"],
        NONE,
        Forge("issue.update"),
    ),
    // ── GitLab ──
    mutation(
        GitLab,
        "mergeRequestCreate",
        &[
            "projectPath",
            "sourceBranch",
            "targetBranch",
            "title",
            "description",
            "clientMutationId",
        ],
        &[("labels", "issue.label")],
        Forge("pull.create"),
    ),
    mutation(
        GitLab,
        "mergeRequestUpdate",
        &[
            "projectPath",
            "iid",
            "title",
            "description",
            "targetBranch",
            "state",
            "clientMutationId",
        ],
        NONE,
        Forge("pull.update"),
    ),
    mutation(
        GitLab,
        "mergeRequestSetDraft",
        &["projectPath", "iid", "draft", "clientMutationId"],
        NONE,
        Forge("pull.update"),
    ),
    // An assignee change is an Ask (#7806): until `pull.assign` is declared with its class, it is
    // refused before the policy is asked.
    mutation(
        GitLab,
        "mergeRequestSetAssignees",
        &[
            "projectPath",
            "iid",
            "assigneeUsernames",
            "operationMode",
            "clientMutationId",
        ],
        NONE,
        NotYet("pull.assign"),
    ),
    mutation(
        GitLab,
        "createNote",
        &[
            "noteableId",
            "body",
            "discussionId",
            "internal",
            "clientMutationId",
        ],
        NONE,
        Forge("comment.create"),
    ),
    mutation(
        GitLab,
        "updateNote",
        &["id", "body", "clientMutationId"],
        NONE,
        Forge("comment.update"),
    ),
    mutation(
        GitLab,
        "createDiffNote",
        &["noteableId", "body", "position", "clientMutationId"],
        NONE,
        Forge("comment.create"),
    ),
    mutation(
        GitLab,
        "createDiscussion",
        &["noteableId", "body", "clientMutationId"],
        NONE,
        Forge("comment.create"),
    ),
    mutation(
        GitLab,
        "discussionToggleResolve",
        &["id", "resolve", "clientMutationId"],
        NONE,
        Forge("comment.update"),
    ),
    mutation(
        GitLab,
        "createIssue",
        &["projectPath", "title", "description", "clientMutationId"],
        &[
            ("labels", "issue.label"),
            ("assigneeIds", "issue.assign"),
            ("milestoneId", "issue.milestone"),
        ],
        Forge("issue.create"),
    ),
    mutation(
        GitLab,
        "updateIssue",
        &[
            "projectPath",
            "iid",
            "title",
            "description",
            "stateEvent",
            "clientMutationId",
        ],
        &[
            ("labels", "issue.label"),
            ("assigneeIds", "issue.assign"),
            ("milestoneId", "issue.milestone"),
        ],
        Forge("issue.update"),
    ),
];

/// Whether `rel` matches `pattern`: `*` is any one segment, `#` one made of digits.
pub(super) fn matches(rel: &[String], pattern: &[&str]) -> bool {
    rel.len() == pattern.len()
        && rel.iter().zip(pattern).all(|(seg, pat)| match *pat {
            "*" => true,
            "#" => !seg.is_empty() && seg.bytes().all(|b| b.is_ascii_digit()),
            fixed => seg.eq_ignore_ascii_case(fixed),
        })
}

/// **The row of `table` that `method` on `rel` is**, where one is: its forge, its method, its
/// route, and, for a row that fixes a key's value, that the body (`value_of`) gives the key one
/// of the row's values. A request two rows match is a fault of the table
/// (`no_request_matches_two_rows_of_the_mapping_table`), never decided by the order of its rows.
pub fn rest_row_in<'t>(
    table: &'t [RestRow],
    kind: Kind,
    method: &str,
    rel: &[String],
    value_of: &dyn Fn(&str) -> Option<String>,
) -> Option<&'t RestRow> {
    let mut found = table.iter().filter(|row| {
        row.kind == kind
            && row.method == method
            && matches(rel, row.route)
            && row.fixed.is_none_or(|fixed| {
                value_of(fixed.key).is_some_and(|value| fixed.values.contains(&value.as_str()))
            })
    });
    let first = found.next()?;
    // Two rows: neither, so no action is guessed.
    found.next().is_none().then_some(first)
}

/// [`rest_row_in`] over [`REST`].
pub fn rest_row(
    kind: Kind,
    method: &str,
    rel: &[String],
    value_of: &dyn Fn(&str) -> Option<String>,
) -> Option<&'static RestRow> {
    rest_row_in(REST, kind, method, rel, value_of)
}

/// **The row of a GraphQL mutation field**, by its name (an alias is not its name).
pub fn mutation_row(kind: Kind, name: &str) -> Option<&'static MutationRow> {
    GRAPHQL
        .iter()
        .find(|row| row.kind == kind && row.name == name)
}

/// **What a mutation document's top-level fields are**, field by field, in order: each field's
/// target, or `None` for a document that holds a field with no row. **A field that is held or
/// not yet routed must be the document's only one**: beside another it makes the whole document
/// refused (`None`), so one decision is never spread over two acts the person sees apart.
pub fn fields_of(kind: Kind, names: &[&str]) -> Option<Vec<Target>> {
    let targets: Vec<Target> = names
        .iter()
        .map(|name| mutation_row(kind, name).map(|row| row.target))
        .collect::<Option<_>>()?;
    let alone = |t: &Target| matches!(t, Target::Held | Target::NotYet(_));
    (targets.len() == 1 || !targets.iter().any(alone)).then_some(targets)
}

/// **One act a request spans**, as the policy is asked it: the action and the resource, with the
/// head's rewrite for `guards.git`'s `update`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolicyAct {
    /// The action, a name of the schema (`issue.create`, `update`).
    pub action: &'static str,
    /// The resource's entity type: `Repo` for a forge operation, `Branch` for an update.
    pub kind: &'static str,
    /// The resource's id: `owner/repo`, or `owner/repo#branch` for a head.
    pub id: String,
    /// For `update`, whether the act rewrites the head (a rebase): `context.force`.
    pub rewrites: Option<bool>,
}

impl PolicyAct {
    /// A forge operation on `repo` (`owner/repo`).
    pub fn on_repo(action: &'static str, repo: &str) -> Self {
        Self {
            action,
            kind: "Repo",
            id: repo.to_ascii_lowercase(),
            rewrites: None,
        }
    }

    /// `guards.git`'s `update` of head `branch` of `repo`.
    pub fn update_of(repo: &str, branch: &str, rewrites: bool) -> Self {
        Self {
            action: "update",
            kind: "Branch",
            id: format!("{}#{branch}", repo.to_ascii_lowercase()),
            rewrites: Some(rewrites),
        }
    }
}

#[cfg(test)]
#[path = "operations_tests.rs"]
mod tests;
