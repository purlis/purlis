// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The forge APIs' REST routes under a chat's repo: what is refused by name, and the allowlist of
//! writes. `rel` is the path after the repo (`pulls/7/merge`), decoded once.
//!
//! **Reads** (`GET`, `HEAD`) are an allowlist too: the families `gh` and `glab` read, and under
//! pulls, issues, commits and merge requests only the routes listed, because the others follow
//! cross-references into other repos. The repo's administration (hooks, keys, secrets…) is
//! refused by name for every method. **Writes**
//! are an allowlist: a route not named below is refused, whatever it would do. The names exist so
//! the refusal says why; they are never what lets a request through.

use super::commands::{self, Body};
use super::policy::{
    CiObject, Class, DispatchRef, Dispatches, HeadWrite, ObjectRepo, OwnsHead, PullHead, PullRef,
    Refusal, RetryRef,
};
use super::repo::{AllowedRepo, Kind};
use super::request::{Target, is_read};

/// Whether `rel` matches `pattern`: `*` is any one segment, `#` one made of digits.
fn matches(rel: &[String], pattern: &[&str]) -> bool {
    rel.len() == pattern.len()
        && rel.iter().zip(pattern).all(|(seg, pat)| match *pat {
            "*" => true,
            "#" => !seg.is_empty() && seg.bytes().all(|b| b.is_ascii_digit()),
            fixed => seg.eq_ignore_ascii_case(fixed),
        })
}

/// Segments after which what follows is a file path or a ref name, not the forge's own words.
fn free_form_from(rel: &[String]) -> usize {
    match rel {
        // A compare's base and head are branch names, which may hold a `/` (#8621).
        [first, ..]
            if first.eq_ignore_ascii_case("contents") || first.eq_ignore_ascii_case("compare") =>
        {
            1
        }
        [first, second, ..]
            if first.eq_ignore_ascii_case("repository")
                && (second.eq_ignore_ascii_case("files")
                    || second.eq_ignore_ascii_case("blobs")
                    || second.eq_ignore_ascii_case("tree")) =>
        {
            2
        }
        _ => rel.len(),
    }
}

fn names(rel: &[String]) -> Vec<String> {
    // A decoded `/` is read as a break, so `hooks%2Fx` is `hooks` and `x` for the names it earns.
    rel[..free_form_from(rel)]
        .iter()
        .flat_map(|s| s.split('/'))
        .map(str::to_ascii_lowercase)
        .collect()
}

/// A rule that stands over the repo: refused for every method.
const RULESET: &[&str] = &[
    "rulesets",
    "rules",
    "protection",
    "protected_branches",
    "protected_tags",
    "approval_rules",
    "approval_settings",
    "push_rule",
    "push_rules",
    "deployment_protection_rules",
    "deployment-protection-rules",
];

/// The reads of a repo's rules that a chat may make (#7358): the rulesets that apply, and the
/// rules that apply to a branch, which `tools/land.mjs` reads for the required checks. Every other
/// route under [`RULESET`], and every write, stays refused.
const RULE_READS: &[&[&str]] = &[
    &["rulesets"],
    &["rulesets", "#"],
    &["rules", "branches", "*"],
];

/// The same on GitLab: the rules a chat may read. `approval_settings`, `push_rules` and
/// every write stay refused under [`RULESET`].
const GITLAB_RULE_READS: &[&[&str]] = &[
    &["protected_branches"],
    &["protected_branches", "*"],
    &["approval_rules"],
];

fn rule_reads(kind: Kind) -> &'static [&'static [&'static str]] {
    match kind {
        Kind::GitHub => RULE_READS,
        Kind::GitLab => GITLAB_RULE_READS,
    }
}

/// What a chat may do to a workflow run of its own repo besides read it (#7358): rerun it, rerun
/// its failed jobs. **Never `approve`**: that runs an outsider's fork code on the repo's runners,
/// so it stays under [`APPROVAL`] and is refused: see ADR 0128's amendment of 2026-11-22.
const CI_WRITES: &[&[&str]] = &[
    &["actions", "runs", "#", "rerun"],
    &["actions", "runs", "#", "rerun-failed-jobs"],
];

/// GitLab's writes: retry a pipeline or a job, with an empty body, as GitHub's rerun, and **only
/// where GitLab says it ran on a branch the chat owns, at the commit the chat owns**
/// ([`check_retry`]; G9b-D, the person's ruling of 2026-12-10 on #7795), never the default or a
/// protected branch, an earlier commit, a tag or a merge request's ref. A job's retry can enqueue a manual or delayed job at once, which is why it is
/// carried on the chat's own branch alone, where whatever it starts is the chat's code. **Never
/// `play`**: it starts a manual job, which can carry variables, and a manual job is gated code (a
/// deploy, a job on a protected ref) that is the person's to start, as GitHub's `approve` is.
/// Never any cancel (GitHub has none, and it could stop a deploy mid-apply). Never the trigger
/// routes nor a new pipeline, which start a pipeline with variables of the caller's choosing.
const GITLAB_CI_WRITES: &[&[&str]] = &[&["pipelines", "#", "retry"], &["jobs", "#", "retry"]];

fn is_ci_write(kind: Kind, method: &str, rel: &[String]) -> bool {
    let list = match kind {
        Kind::GitHub => CI_WRITES,
        Kind::GitLab => GITLAB_CI_WRITES,
    };
    method == "POST" && list.iter().any(|p| matches(rel, p))
}

/// **GitHub's `workflow_dispatch`** (#8381): run an existing workflow, by its id or file name, on
/// the branch the body's `ref` names. Carried only on a branch the chat owns ([`check_dispatch`]).
/// `repository_dispatch` (`POST dispatches`) is not this route, and stays under [`ADMIN`].
const WORKFLOW_DISPATCH: &[&str] = &["actions", "workflows", "*", "dispatches"];

fn is_workflow_dispatch(kind: Kind, method: &str, rel: &[String]) -> bool {
    kind == Kind::GitHub && method == "POST" && matches(rel, WORKFLOW_DISPATCH)
}

/// GitLab's pipeline triggers, which carry variables of the caller's choosing: refused, and the
/// refusal says GitLab's is a separate question from GitHub's dispatch (#8381).
const GITLAB_PIPELINE_TRIGGERS: &[&[&str]] = &[
    &["pipeline"],
    &["trigger", "pipeline"],
    &["ref", "*", "trigger", "pipeline"],
];

/// The repo's administration: refused for every method, reads included, because what a hook, a
/// key or a variable holds is the point.
const ADMIN: &[&str] = &[
    "hooks",
    "keys",
    "deploy_keys",
    "deploy_tokens",
    "access_tokens",
    "secrets",
    "variables",
    "collaborators",
    "invitations",
    "members",
    "settings",
    "transfer",
    "teams",
    "pages",
    "autolinks",
    "vulnerability-alerts",
    "security-and-analysis",
    "runners",
    "permissions",
    "environments",
    "integrations",
    "services",
    "import",
    "rename",
    // `repository_dispatch`. A workflow's own dispatch is read before this list.
    "dispatches",
    "installation",
];

const MERGE: &[&str] = &[
    "merge",
    "merges",
    "merge_when_pipeline_succeeds",
    "cancel_merge_when_pipeline_succeeds",
    "auto-merge",
    "auto_merge",
];

// `play` is GitLab's start of a manual job: held for the person like an approval.
const APPROVAL: &[&str] = &[
    "approve",
    "unapprove",
    "approvals",
    "approval",
    "reviews",
    "play",
];

const RELEASE: &[&str] = &["releases", "tags", "tag"];

/// The words of the routes that appear only in the write rows, the read arms and the prefix of a
/// repo's routes, besides those of the lists and patterns above: with them, [`is_route_word`].
const ROUTE_WORDS: &[&str] = &[
    "repos",
    "repositories",
    "api",
    "v3",
    "v4",
    "projects",
    "graphql",
    "user",
    "search",
    "pulls",
    "issues",
    "comments",
    "replies",
    "labels",
    "milestones",
    "update-branch",
    "requested_reviewers",
    "merge_requests",
    "rebase",
    "notes",
    "discussions",
    "uploads",
    "forks",
    "fork",
    "compare",
    "branches",
    "contents",
    "readme",
    "languages",
    "contributors",
    "check-runs",
    "check-suites",
    "statuses",
    "status",
    "git",
    "refs",
    "trees",
    "blobs",
    "commits",
    "matching-refs",
    "ref",
    "actions",
    "runs",
    "jobs",
    "artifacts",
    "workflows",
    "repository",
    "files",
    "tree",
    "sub_issues",
    "sub_issue",
    "priority",
    "dependencies",
    "blocked_by",
    "links",
    "packages",
    "registry",
];

/// **Whether `segment` is a word of the route vocabulary** (#7779): a word one of the forge's
/// routes above is written with, which a refusal may show as it is. Any other segment the chat
/// sent is chat-chosen text, and is never shown.
pub(super) fn is_route_word(segment: &str) -> bool {
    let segment = segment.to_ascii_lowercase();
    let word = segment.as_str();
    let listed = [ROUTE_WORDS, RULESET, ADMIN, MERGE, APPROVAL, RELEASE]
        .iter()
        .any(|list| list.contains(&word));
    let patterned = [
        RULE_READS,
        GITLAB_RULE_READS,
        CI_WRITES,
        GITLAB_CI_WRITES,
        GITHUB_READS,
        GITLAB_READS,
        DEPENDABOT_READS,
    ]
    .iter()
    .flat_map(|rows| rows.iter())
    .any(|pattern| pattern.contains(&word));
    !matches!(word, "*" | "#") && (listed || patterned)
}

fn any(names: &[String], list: &[&str]) -> bool {
    names.iter().any(|n| list.contains(&n.as_str()))
}

/// The merge routes `guards.merge` = `log` or `off` opens ([`decide`] with `merging`): GitHub's
/// pull request merge, GitLab's merge request merge and its cancel of merge-when-pipeline-succeeds.
/// Nothing else that merges is here: a branch merge (`POST merges`) and a flag in a query stay
/// refused.
fn merge_class(kind: Kind, method: &str, rel: &[String]) -> Option<Class> {
    let rows: &[(&str, &[&str])] = match kind {
        Kind::GitHub => &[("PUT", &["pulls", "#", "merge"])],
        Kind::GitLab => &[
            ("PUT", &["merge_requests", "#", "merge"]),
            (
                "POST",
                &["merge_requests", "#", "cancel_merge_when_pipeline_succeeds"],
            ),
        ],
    };
    rows.iter()
        .any(|(m, pattern)| *m == method && matches(rel, pattern))
        .then_some(Class::MergeWrite)
}

/// **Whether `method` on `rel` merges now**: GitHub's pull request merge and GitLab's merge
/// request merge, the merge routes of [`merge_class`] that must name the head they merge
/// ([`pins_its_head`]). GitLab's cancel of merge-when-pipeline-succeeds merges nothing.
pub(super) fn merges_now(kind: Kind, method: &str, rel: &[String]) -> bool {
    method == "PUT"
        && match kind {
            Kind::GitHub => matches(rel, &["pulls", "#", "merge"]),
            Kind::GitLab => matches(rel, &["merge_requests", "#", "merge"]),
        }
}

/// **The request an edit moves to another base, by its number** (#9444): GitHub's `PATCH
/// pulls/{n}` that sets `base`, and GitLab's `PUT merge_requests/{iid}` that sets
/// `target_branch`, in its body or its query (GitLab reads either), to anything but a JSON
/// `null`. A key in another case is the forge's to read, so it counts. `None` for any other
/// request.
pub(super) fn retargets(
    kind: Kind,
    method: &str,
    rel: &[String],
    target: &Target,
    body: Option<&Body>,
) -> Option<u64> {
    let (edit, route, key) = match kind {
        Kind::GitHub => ("PATCH", ["pulls", "#"], "base"),
        Kind::GitLab => ("PUT", ["merge_requests", "#"], "target_branch"),
    };
    if method != edit || !matches(rel, &route) {
        return None;
    }
    let in_body = body.is_some_and(|body| {
        body.json
            .as_ref()
            .and_then(|j| j.as_object())
            .is_some_and(|o| {
                o.iter()
                    .any(|(k, v)| k.eq_ignore_ascii_case(key) && !v.is_null())
            })
            || body.form.iter().any(|(k, _)| k.eq_ignore_ascii_case(key))
    });
    // A number too long to read names no request the forge has: `u64::MAX` asks of none.
    (in_body || target.has_query_key(key)).then(|| rel[1].parse().unwrap_or(u64::MAX))
}

/// The keys by which a GitLab body asks the forge to delete a merge request's source branch once
/// merged (#7848): on a merge request opened or edited, and on its merge.
const DELETE_KEYS: &[&str] = &[
    "remove_source_branch",
    "should_remove_source_branch",
    "force_remove_source_branch",
];

/// **Whether a body asks the forge to delete the head once merged** (#7848): any of
/// [`DELETE_KEYS`], in any case, with any value but `false`. A key in another case is the forge's
/// to read, so it counts as asking.
fn asks_delete(body: &Body) -> bool {
    body_keys(body).any(|k| {
        DELETE_KEYS.iter().any(|key| k.eq_ignore_ascii_case(key))
            && (!DELETE_KEYS.contains(&k) || body_values(body, k).iter().any(|v| v != "false"))
    })
}

/// [`asks_delete`] for a merge's body as it was sent: one that does not read asks.
pub(super) fn asks_to_delete_head(body: &[u8], content_type: Option<&str>) -> bool {
    match commands::parse(body, content_type) {
        Ok(Some(body)) => asks_delete(&body),
        Ok(None) => false,
        Err(_) => true,
    }
}

/// GitLab's flag, on a merge request's merge, that goes past the project's merge train.
const SKIP_TRAIN_KEY: &str = "skip_merge_train";

/// **What of a REST merge's body as it was sent asks to go ahead of the merges that wait**
/// (#10668): [`SKIP_TRAIN_KEY`], in any case, with any value but `false` or a JSON `null`. A key in
/// another case is the forge's to read, and a body that does not read may hold one, so each counts.
pub(super) fn jumps_the_queue(body: &[u8], content_type: Option<&str>) -> Option<&'static str> {
    let given = match commands::parse(body, content_type) {
        Ok(Some(body)) => {
            let in_json = body.json.as_ref().and_then(|j| j.as_object());
            let in_json = in_json.into_iter().flatten().any(|(key, value)| {
                key.eq_ignore_ascii_case(SKIP_TRAIN_KEY)
                    && !(value.is_null() || *value == false || *value == "false")
            });
            in_json
                || body.form.iter().any(|(key, value)| {
                    key.eq_ignore_ascii_case(SKIP_TRAIN_KEY) && value != "false"
                })
        }
        Ok(None) => false,
        Err(_) => true,
    };
    given.then_some(SKIP_TRAIN_KEY)
}

/// **The head a REST merge pins** (#7848): its body's one `sha`, as [`pins_its_head`] reads it,
/// or `None` where it pins none.
pub(super) fn merge_pin(kind: Kind, body: &[u8], content_type: Option<&str>) -> Option<String> {
    let Ok(Some(body)) = commands::parse(body, content_type) else {
        return None;
    };
    if !pins_its_head(kind, Some(&body)) {
        return None;
    }
    match body_values(&body, "sha").as_slice() {
        [sha] => Some(sha.clone()),
        _ => None,
    }
}

/// The branch a pull request's head names, as written (`branch`, `owner:branch`,
/// `refs/heads/branch`); `None` for an empty one.
pub(super) fn branch_of_side(side: &str) -> Option<&str> {
    let branch = side.rsplit_once(':').map_or(side, |(_, branch)| branch);
    let branch = branch.strip_prefix("refs/heads/").unwrap_or(branch);
    (!branch.is_empty()).then_some(branch)
}

/// **Whether a pull request may be opened from `branch` of `repo`** (#7848), in the form `write`
/// ([`HeadWrite::Open`] or [`HeadWrite::OpenToDelete`]): the record names this chat its owner, or,
/// for an opening that deletes nothing, the chat holds it in a branch folder of its own at the
/// tip the forge says (#8356). A tip the forge cannot say is no such hold. Who pushed a head an
/// opening may delete is asked at that tip too (#10670).
pub(super) fn opens_from(
    kind: Kind,
    repo: &AllowedRepo,
    branch: &str,
    write: HeadWrite,
    objects: &dyn ObjectRepo,
    owns: OwnsHead<'_>,
) -> bool {
    let path = repo.path.to_ascii_lowercase();
    let head = |oid: String| PullHead {
        repo: path.clone(),
        branch: branch.to_owned(),
        oid,
        deletes_on_merge: None,
        number: None,
        base_ref: None,
    };
    let tip = || objects.branch_tip(kind, &repo.host, repo.port, &path, branch);
    if write == HeadWrite::OpenToDelete {
        return owns(repo, &head(tip().unwrap_or_default()), write);
    }
    owns(repo, &head(String::new()), write)
        || tip().is_some_and(|oid| owns(repo, &head(oid), write))
}

/// **A pull request or merge request is opened only from a branch this chat owns** (#7848; ADR
/// 0125, amended 2026-11-27, §5): GitHub's `POST pulls` (its `head`) and GitLab's `POST
/// merge_requests` (its `source_branch`), each head by [`opens_from`]. A body that names no head,
/// or names it in another case, is refused: the forge would read a head the proxy did not. A
/// GitLab merge request opened or edited to delete its source branch once merged ([`asks_delete`])
/// takes only a branch the chat pushed itself ([`HeadWrite::OpenToDelete`]); an edit reads the
/// merge request's head from the forge, and one it cannot read is refused.
fn check_opened_head(
    kind: Kind,
    method: &str,
    rel: &[String],
    body: Option<&Body>,
    repo: &AllowedRepo,
    objects: &dyn ObjectRepo,
    owns: OwnsHead<'_>,
) -> Result<(), Refusal> {
    let refused = Err(Refusal::UnownedPullHead);
    let deleting = body.is_some_and(asks_delete);
    let write = if deleting {
        HeadWrite::OpenToDelete
    } else {
        HeadWrite::Open
    };
    let opening = method == "POST"
        && match kind {
            Kind::GitHub => matches(rel, &["pulls"]),
            Kind::GitLab => matches(rel, &["merge_requests"]),
        };
    if opening {
        let key = match kind {
            Kind::GitHub => "head",
            Kind::GitLab => "source_branch",
        };
        let Some(body) = body else {
            return refused;
        };
        let heads = body_values(body, key);
        if heads.is_empty() || body_keys(body).any(|k| k != key && k.eq_ignore_ascii_case(key)) {
            return refused;
        }
        for side in &heads {
            match branch_of_side(side) {
                Some(branch) if opens_from(kind, repo, branch, write, objects, owns) => {}
                _ => return refused,
            }
        }
        return Ok(());
    }
    let editing = kind == Kind::GitLab && method == "PUT" && matches(rel, &["merge_requests", "#"]);
    if editing && deleting {
        let path = repo.path.to_ascii_lowercase();
        let owned = rel[1].parse::<u64>().ok().is_some_and(|number| {
            objects
                .pull_head(
                    kind,
                    &repo.host,
                    repo.port,
                    PullRef::Number {
                        repo: &path,
                        number,
                    },
                )
                .is_some_and(|head| owns(repo, &head, write))
        });
        if !owned {
            return refused;
        }
    }
    Ok(())
}

/// **Whether a merge asks the forge to merge later** (#8766): `merge_when_pipeline_succeeds` or
/// `auto_merge` set in its query, a form's fields or its JSON at any depth, as the hold reads it
/// ([`crate::heldact::asks_to_merge_later`]). Every pair is read, so a repeated key is read whole.
fn merges_later(target: &Target, body: Option<&Body>) -> bool {
    let mut pairs = target.query.clone();
    let json = body.map_or(serde_json::Value::Null, |b| {
        pairs.extend(b.form.iter().cloned());
        b.json.clone().unwrap_or(serde_json::Value::Null)
    });
    crate::heldact::asks_to_merge_later(&json, &pairs)
}

/// **Whether a merge's body names the head it merges**: one `sha`, a whole commit id in hex
/// (#8712). The forge merges only while the head is that commit, so what is merged is what was
/// pinned.
///
/// In a JSON body the `sha` is a JSON string (#8716): a number, read as its digits, would be sent
/// as a number. On GitHub the body is JSON: a form-encoded pin holds only while GitHub keeps
/// refusing a body that is not JSON. GitLab reads a form's `sha` as the pin it is.
fn pins_its_head(kind: Kind, body: Option<&Body>) -> bool {
    let Some(body) = body else {
        return false;
    };
    match &body.json {
        Some(json) => {
            body.form.is_empty()
                && matches!(json.get("sha"), Some(serde_json::Value::String(sha))
                    if super::graphql::is_commit_id(sha))
        }
        None => {
            kind == Kind::GitLab
                && matches!(body_values(body, "sha").as_slice(),
                    [sha] if super::graphql::is_commit_id(sha))
        }
    }
}

/// The merge method a GitHub merge's body names, where it is one value and one of the three the
/// forge takes (`merge`, `squash`, `rebase`): an enum, read as no text (#8712).
fn merge_method_word(body: &Body) -> Option<String> {
    match body_values(body, "merge_method").as_slice() {
        [word] if matches!(word.as_str(), "merge" | "squash" | "rebase") => Some(word.clone()),
        _ => None,
    }
}

/// **Whether `guards.merge` = `log` or `off` would let `method` on `rel` through** (#7779): one of
/// [`merge_class`]'s routes, which accepting the project's policy can open. Any other merge stays
/// refused whatever is accepted.
pub(super) fn opens_a_merge(kind: Kind, method: &str, rel: &[String]) -> bool {
    merge_class(kind, method, rel).is_some()
}

/// A merge, a release or tag, or a fork, read from **the act's own route** (#7779), never from a
/// segment's name: a label named `merge` is not a merge. `holdable`: the route of an act the
/// person's press can perform ([`crate::heldact::recognise`]'s), in its exact form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ActRoute {
    Merge { holdable: bool },
    ReleaseOrTag { holdable: bool },
    Fork,
}

/// The act `method` on `rel` is by its route, if it is one ([`ActRoute`]).
///
/// **It reads what [`crate::heldact::recognise`] reads** (#7854), case included, and beyond it only
/// the merge routes the recogniser does not hold: GitLab's merge-when-pipeline-succeeds and its
/// cancel, and any route [`opens_a_merge`] holds in another case. GitHub's tag made through
/// `git/refs` is not here: it is refused as the ref write it is ([`writes_a_ref`]).
pub(super) fn act_route(kind: Kind, method: &str, rel: &[String]) -> Option<ActRoute> {
    // Read as the recogniser reads it: a decoded `/` is a break.
    let segments: Vec<&str> = rel.iter().flat_map(|s| s.split('/')).collect();
    // `pattern`, and whatever follows it.
    let under = |methods: &[&str], pattern: &[&str]| {
        methods.contains(&method)
            && segments.len() >= pattern.len()
            && segments.iter().zip(pattern).all(|(seg, pat)| match *pat {
                "*" => true,
                "#" => !seg.is_empty() && seg.bytes().all(|b| b.is_ascii_digit()),
                fixed => *seg == fixed,
            })
    };
    // `pattern` and nothing more.
    let is = |methods: &[&str], pattern: &[&str]| {
        segments.len() == pattern.len() && under(methods, pattern)
    };
    const EDITS: &[&str] = &["PUT", "PATCH", "DELETE"];
    // A merge the press can hold names a request: `pulls/0/merge` names none.
    let merge_of = |at: usize| ActRoute::Merge {
        holdable: segments
            .get(at)
            .is_some_and(|n| n.parse::<u64>().is_ok_and(|n| n > 0)),
    };
    let act = match kind {
        Kind::GitHub => {
            if is(&["PUT"], &["pulls", "#", "merge"]) {
                Some(merge_of(1))
            // The branch merge, by any method, as the recogniser reads it.
            } else if is(&[method], &["merges"]) {
                Some(ActRoute::Merge { holdable: false })
            } else if is(&["POST"], &["releases"]) {
                Some(ActRoute::ReleaseOrTag { holdable: true })
            } else if under(EDITS, &["releases"])
                || under(&["POST"], &["releases", "assets"])
                || under(&["POST"], &["releases", "*", "assets"])
                || under(EDITS, &["git", "refs", "tags"])
            {
                Some(ActRoute::ReleaseOrTag { holdable: false })
            } else {
                is(&["POST"], &["forks"]).then_some(ActRoute::Fork)
            }
        }
        Kind::GitLab => {
            if is(&["PUT"], &["merge_requests", "#", "merge"]) {
                Some(merge_of(1))
            } else if is(&["POST", "PUT"], &["merge_trains", "merge_requests", "#"]) {
                Some(merge_of(2))
            } else if is(
                &["POST", "PUT"],
                &["merge_requests", "#", "merge_when_pipeline_succeeds"],
            ) {
                Some(ActRoute::Merge { holdable: false })
            } else if is(&["POST"], &["repository", "tags"]) || is(&["POST"], &["releases"]) {
                Some(ActRoute::ReleaseOrTag { holdable: true })
            } else if under(&["DELETE"], &["repository", "tags"])
                || under(EDITS, &["releases"])
                || under(&["POST"], &["releases", "*"])
            {
                Some(ActRoute::ReleaseOrTag { holdable: false })
            } else {
                is(&["POST"], &["fork"]).then_some(ActRoute::Fork)
            }
        }
    };
    // GitLab's cancel, and a merge route in a case the recogniser does not read.
    act.or_else(|| opens_a_merge(kind, method, rel).then_some(ActRoute::Merge { holdable: false }))
}

/// What a floor act is: one of the three deny-by-name lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Floor {
    Administration,
    Rule,
    Approval,
}

/// **The forge's own floor routes** (#7854), each a path after the repo and whatever follows it:
/// where a word of [`ADMIN`], [`RULESET`] or [`APPROVAL`] is the forge's, and not a name the chat
/// chose. `*` and `#` as in [`matches`].
fn floor_routes(kind: Kind, floor: Floor) -> &'static [&'static [&'static str]] {
    match (kind, floor) {
        (Kind::GitHub, Floor::Administration) => &[
            &["hooks"],
            &["keys"],
            &["collaborators"],
            &["invitations"],
            &["teams"],
            &["transfer"],
            &["pages"],
            &["autolinks"],
            &["vulnerability-alerts"],
            &["environments"],
            &["import"],
            &["dispatches"],
            &["installation"],
            &["actions", "secrets"],
            &["actions", "variables"],
            &["actions", "runners"],
            &["actions", "permissions"],
            &["dependabot", "secrets"],
            &["codespaces", "secrets"],
            &["branches", "*", "rename"],
        ],
        (Kind::GitLab, Floor::Administration) => &[
            &["hooks"],
            &["deploy_keys"],
            &["deploy_tokens"],
            &["access_tokens"],
            &["variables"],
            &["members"],
            &["invitations"],
            &["settings"],
            &["transfer"],
            &["pages"],
            &["environments"],
            &["runners"],
            &["integrations"],
            &["services"],
            &["import"],
            &["pipelines", "#", "variables"],
            &["pipeline_schedules", "#", "variables"],
        ],
        (Kind::GitHub, Floor::Rule) => &[
            &["rulesets"],
            &["rules"],
            &["branches", "*", "protection"],
            &["tags", "protection"],
            &["environments", "*", "deployment_protection_rules"],
            &["environments", "*", "deployment-protection-rules"],
        ],
        (Kind::GitLab, Floor::Rule) => &[
            &["protected_branches"],
            &["protected_tags"],
            &["approval_rules"],
            &["approval_settings"],
            &["push_rule"],
            &["push_rules"],
            &["merge_requests", "#", "approval_rules"],
            &["packages", "protection", "rules"],
            &["registry", "protection", "repository", "rules"],
            &["registry", "protection", "tag", "rules"],
        ],
        (Kind::GitHub, Floor::Approval) => &[
            &["pulls", "#", "reviews"],
            &["actions", "runs", "#", "approve"],
        ],
        (Kind::GitLab, Floor::Approval) => &[
            &["approvals"],
            &["merge_requests", "#", "approve"],
            &["merge_requests", "#", "unapprove"],
            &["merge_requests", "#", "approvals"],
            &["merge_requests", "#", "approval"],
            &["deployments", "#", "approval"],
            &["jobs", "#", "play"],
            &["pipeline_schedules", "#", "play"],
        ],
    }
}

/// Whether `rel` is a floor route of `floor` ([`floor_routes`]). The repo itself (an empty `rel`)
/// is its administration.
pub(super) fn is_floor_route(kind: Kind, floor: Floor, rel: &[String]) -> bool {
    let segments: Vec<String> = rel
        .iter()
        .flat_map(|s| s.split('/'))
        .map(str::to_owned)
        .collect();
    (floor == Floor::Administration && segments.is_empty())
        || floor_routes(kind, floor).iter().any(|pattern| {
            segments.len() >= pattern.len() && matches(&segments[..pattern.len()], pattern)
        })
}

/// The refusal a route earns by its name, if it earns one. `merging`: `guards.merge` lets a merge
/// route of [`merge_class`] through.
fn named_refusal(
    kind: Kind,
    method: &str,
    rel: &[String],
    target: &Target,
    merging: bool,
) -> Option<Refusal> {
    let names = names(rel);
    if is_ci_write(kind, method, rel) || is_workflow_dispatch(kind, method, rel) {
        return None;
    }
    let rule_read = is_read(method) && rule_reads(kind).iter().any(|p| matches(rel, p));
    if any(&names, RULESET) && !rule_read {
        return Some(Refusal::Ruleset);
    }
    if any(&names, ADMIN) {
        return Some(Refusal::Admin);
    }
    if is_read(method) {
        return None;
    }
    if (any(&names, MERGE)
        || target.has_query_key("merge_when_pipeline_succeeds")
        || target.has_query_key("auto_merge"))
        && !(merging && merge_class(kind, method, rel).is_some())
    {
        return Some(Refusal::Merge);
    }
    if any(&names, APPROVAL) {
        return Some(Refusal::Approval);
    }
    if any(&names, RELEASE) {
        return Some(Refusal::ReleaseOrTag);
    }
    if rel.is_empty() {
        // `PATCH` or `DELETE` on the repo itself: its name, visibility, archive, deletion.
        return Some(Refusal::Admin);
    }
    None
}

/// **A write to a ref or a commit through the API** (#9035, #9043, #9142): GitHub's `POST
/// git/refs`, a `PATCH` or `DELETE` of a ref under it, `PUT` or `DELETE` of `contents/{path}` and
/// `POST git/commits`; GitLab's `POST` or `DELETE` of `repository/branches`, `DELETE
/// repository/merged_branches`, `POST repository/commits` and a write to `repository/files`. None
/// is carried; each is refused as the case it is, which says what to do instead: a branch or a
/// commit is pushed ([`Refusal::RefWrite`], [`Refusal::CommitWrite`]), a delete is the person's
/// ([`Refusal::RefDelete`]) and so is a tag ([`Refusal::RefTag`]). A tag's `PATCH` or `DELETE` is
/// [`Refusal::ReleaseOrTag`] by name before this is asked.
fn writes_a_ref(kind: Kind, method: &str, rel: &[String], body: Option<&Body>) -> Option<Refusal> {
    let is = |seg: &String, word: &str| seg.eq_ignore_ascii_case(word);
    match kind {
        Kind::GitHub => match method {
            "POST" if matches(rel, &["git", "refs"]) => {
                let tag = super::held::body_of(body)
                    .get("ref")
                    .and_then(serde_json::Value::as_str)
                    .is_some_and(|name| name.starts_with("refs/tags/"));
                Some(if tag {
                    Refusal::RefTag
                } else {
                    Refusal::RefWrite
                })
            }
            "PATCH" if rel.len() > 2 && matches(&rel[..2], &["git", "refs"]) => {
                Some(Refusal::RefWrite)
            }
            "DELETE" if rel.len() > 2 && matches(&rel[..2], &["git", "refs"]) => {
                Some(Refusal::RefDelete)
            }
            // A file written or deleted through `contents/{path}` is a commit on a branch.
            "PUT" | "DELETE" if rel.len() >= 2 && is(&rel[0], "contents") => {
                Some(Refusal::CommitWrite)
            }
            "POST" if matches(rel, &["git", "commits"]) => Some(Refusal::CommitWrite),
            _ => None,
        },
        Kind::GitLab => {
            let on = |word: &str| rel.len() >= 2 && is(&rel[0], "repository") && is(&rel[1], word);
            match method {
                "POST" if on("branches") && rel.len() == 2 => Some(Refusal::RefWrite),
                "DELETE" if on("branches") || (on("merged_branches") && rel.len() == 2) => {
                    Some(Refusal::RefDelete)
                }
                "POST" if on("commits") && rel.len() == 2 => Some(Refusal::CommitWrite),
                "POST" | "PUT" | "DELETE" if on("files") => Some(Refusal::CommitWrite),
                _ => None,
            }
        }
    }
}

/// **Whether this request makes a new issue**: GitHub's `POST issues` and GitLab's. Every other
/// write of an issue ([`Class::IssueWrite`]) is of one that exists. GitLab's clone, move and
/// import routes, which make one too, are on no list here, and neither are the quick actions
/// that do ([`commands::has_quick_action`]).
pub(super) fn opens_an_issue(method: &str, rel: &[String]) -> bool {
    method == "POST" && matches(rel, &["issues"])
}

/// The writes a chat may make on its repo.
fn write_class(kind: Kind, method: &str, rel: &[String]) -> Option<Class> {
    let allow = |rows: &[(&str, &[&str], Class)]| {
        rows.iter()
            .find(|(m, pattern, _)| *m == method && matches(rel, pattern))
            .map(|(_, _, class)| class.clone())
    };
    if is_ci_write(kind, method, rel) {
        return Some(Class::CiWrite);
    }
    match kind {
        Kind::GitHub => allow(&[
            ("POST", &["pulls"], Class::PullRequestWrite),
            ("PATCH", &["pulls", "#"], Class::PullRequestWrite),
            (
                "PUT",
                &["pulls", "#", "update-branch"],
                Class::PullRequestWrite,
            ),
            (
                "POST",
                &["pulls", "#", "requested_reviewers"],
                Class::PullRequestWrite,
            ),
            ("POST", &["pulls", "#", "comments"], Class::CommentWrite),
            (
                "POST",
                &["pulls", "#", "comments", "#", "replies"],
                Class::CommentWrite,
            ),
            ("PATCH", &["pulls", "comments", "#"], Class::CommentWrite),
            ("POST", &["issues"], Class::IssueWrite),
            ("PATCH", &["issues", "#"], Class::IssueWrite),
            ("POST", &["issues", "#", "comments"], Class::CommentWrite),
            ("PATCH", &["issues", "comments", "#"], Class::CommentWrite),
            ("POST", &["issues", "#", "labels"], Class::LabelWrite),
            ("DELETE", &["issues", "#", "labels", "*"], Class::LabelWrite),
        ])
        .or_else(|| relation_write(kind, method, rel).map(|_| Class::IssueWrite)),
        Kind::GitLab => allow(&[
            ("POST", &["merge_requests"], Class::PullRequestWrite),
            ("PUT", &["merge_requests", "#"], Class::PullRequestWrite),
            (
                "PUT",
                &["merge_requests", "#", "rebase"],
                Class::PullRequestWrite,
            ),
            (
                "POST",
                &["merge_requests", "#", "notes"],
                Class::CommentWrite,
            ),
            (
                "PUT",
                &["merge_requests", "#", "notes", "#"],
                Class::CommentWrite,
            ),
            (
                "POST",
                &["merge_requests", "#", "discussions"],
                Class::CommentWrite,
            ),
            (
                "POST",
                &["merge_requests", "#", "discussions", "*", "notes"],
                Class::CommentWrite,
            ),
            (
                "PUT",
                &["merge_requests", "#", "discussions", "*"],
                Class::CommentWrite,
            ),
            ("POST", &["issues"], Class::IssueWrite),
            ("PUT", &["issues", "#"], Class::IssueWrite),
            ("POST", &["issues", "#", "notes"], Class::CommentWrite),
            ("PUT", &["issues", "#", "notes", "#"], Class::CommentWrite),
            // An issue linked to another issue of the same project ([`check_issue_link`]).
            ("POST", &["issues", "#", "links"], Class::IssueWrite),
            ("POST", &["uploads"], Class::UploadWrite),
        ]),
    }
}

/// The reads under a repo that no forge limits to the repo: what `gh` and `glab` read, as
/// patterns. A route that follows cross-references (an issue's timeline, its sub-issues, the
/// pull requests of a commit, a merge request's closed issues) returns another repo's titles
/// and bodies under this token, so it is not on the list, and nothing under `pulls`, `issues`,
/// `commits` or `merge_requests` is allowed by its first word alone.
const GITHUB_READS: &[&[&str]] = &[
    &["pulls"],
    &["pulls", "#"],
    &["pulls", "#", "files"],
    &["pulls", "#", "commits"],
    // Whether it is merged: a bare status, no body.
    &["pulls", "#", "merge"],
    &["pulls", "#", "comments"],
    &["pulls", "#", "reviews"],
    &["pulls", "#", "reviews", "#"],
    &["pulls", "#", "reviews", "#", "comments"],
    &["pulls", "#", "requested_reviewers"],
    &["pulls", "comments"],
    &["pulls", "comments", "#"],
    &["issues"],
    &["issues", "#"],
    &["issues", "#", "comments"],
    &["issues", "#", "labels"],
    &["issues", "comments"],
    &["issues", "comments", "#"],
    &["commits"],
    &["commits", "*"],
    &["commits", "*", "check-runs"],
    &["commits", "*", "check-suites"],
    &["commits", "*", "status"],
    &["commits", "*", "statuses"],
];

const GITLAB_READS: &[&[&str]] = &[
    &["merge_requests"],
    &["merge_requests", "#"],
    &["merge_requests", "#", "changes"],
    &["merge_requests", "#", "diffs"],
    &["merge_requests", "#", "commits"],
    &["merge_requests", "#", "notes"],
    &["merge_requests", "#", "notes", "#"],
    &["merge_requests", "#", "discussions"],
    &["merge_requests", "#", "discussions", "*"],
    &["merge_requests", "#", "pipelines"],
    &["merge_requests", "#", "participants"],
    &["merge_requests", "#", "versions"],
    &["merge_requests", "#", "award_emoji"],
    // Whether a merge request has the approvals it needs: a read of the state, never of
    // the rules' settings.
    &["merge_requests", "#", "approval_state"],
    // Merge trains: who is in a project's train and where. Joining one stays a merge.
    &["merge_trains"],
    &["merge_trains", "merge_requests", "#"],
    &["issues"],
    &["issues", "#"],
    &["issues", "#", "notes"],
    &["issues", "#", "notes", "#"],
    &["issues", "#", "discussions"],
    &["issues", "#", "discussions", "*"],
    &["issues", "#", "award_emoji"],
    // Not an issue's `links`: they name issues of any project, whose titles the read returns.
    // GitLab's commit routes are under `repository`, never a bare `commits`.
    &["repository", "commits"],
    &["repository", "commits", "*"],
    &["repository", "commits", "*", "statuses"],
    &["repository", "commits", "*", "diff"],
    &["repository", "commits", "*", "comments"],
    // What `glab ci` reads: a pipeline and its jobs and test report. Not `bridges`, which names
    // the downstream projects a pipeline triggers, nor `variables`.
    &["pipelines"],
    &["pipelines", "latest"],
    &["pipelines", "#"],
    &["pipelines", "#", "jobs"],
    &["pipelines", "#", "test_report"],
    &["pipelines", "#", "test_report_summary"],
];

/// **GitLab's project search** (G9b-G): what GitHub's `search/issues` and `search/commits` carry,
/// issues, merge requests and commits, and only of the project its path names. Never `blobs`,
/// `notes`, `wiki_blobs`, `milestones` or `users`, nor the group's or the instance's search, which
/// are other routes and stay off the list.
const GITLAB_SEARCH_SCOPES: &[&str] = &["issues", "merge_requests", "commits"];

/// The keys a project search may carry: the scope, the text, and what narrows, orders or pages
/// the answer. Another key may select a different search (`search_type`, `fields[]`), so it is
/// refused, as GitHub's search refuses one.
const GITLAB_SEARCH_KEYS: &[&str] = &[
    "scope",
    "search",
    "ref",
    "state",
    "confidential",
    "order_by",
    "sort",
    "page",
    "per_page",
];

/// Whether a GitLab project search's query is one [`GITLAB_SEARCH_SCOPES`] carries: only
/// [`GITLAB_SEARCH_KEYS`], spelt as GitLab reads them, and at most one `scope`, which is listed.
/// One with no scope is GitLab's to refuse: it answers that the scope is missing.
fn project_search_ok(target: &Target) -> bool {
    let mut scopes = target.query.iter().filter(|(k, _)| k == "scope");
    target
        .query
        .iter()
        .all(|(k, _)| GITLAB_SEARCH_KEYS.contains(&k.as_str()))
        && scopes
            .next()
            .is_none_or(|(_, scope)| GITLAB_SEARCH_SCOPES.contains(&scope.as_str()))
        && scopes.next().is_none()
}

/// The Dependabot alert reads: the list, and one alert by its number.
const DEPENDABOT_READS: &[&[&str]] = &[&["dependabot", "alerts"], &["dependabot", "alerts", "#"]];

/// What filters or pages an alert list besides [`READ_QUERY_KEYS`].
const DEPENDABOT_QUERY_KEYS: &[&str] = &[
    "severity",
    "ecosystem",
    "package",
    "manifest",
    "epss_percentage",
    "has",
    "before",
    "after",
];

/// The query keys a read on a listed route may carry. Anything else is refused: a rendering
/// switch (`render_html`), an impersonation (`sudo`) or a key the forge reads that the proxy
/// does not know is the forge doing more than the route says.
const READ_QUERY_KEYS: &[&str] = &[
    "page",
    "per_page",
    "state",
    "status",
    "scope",
    "sort",
    "direction",
    "order",
    "order_by",
    "labels",
    "label_name",
    "milestone",
    // An issue list's issue type (`?type=Bug`), which only narrows it (#8399).
    "type",
    "assignee",
    "assignee_id",
    "assignee_username",
    "author",
    "author_id",
    "author_username",
    "creator",
    "mentioned",
    "reviewer_id",
    "reviewer_username",
    "since",
    "until",
    "created_after",
    "created_before",
    "updated_after",
    "updated_before",
    "base",
    "head",
    "source_branch",
    "target_branch",
    "ref",
    "ref_name",
    "sha",
    "path",
    "wip",
    "draft",
    "search",
    "in",
    "iids[]",
    "with_stats",
    "view",
    "include_diverged_commits_count",
    "include_rebase_in_progress",
    "with_merge_status_recheck",
    "access_raw_diffs",
    "unidiff",
    "all",
    "first_parent",
    "name",
    "source",
    "event",
    "pagination",
    // GitLab's `glab mr view` sends it; it is taken out of what is sent on ([`read_allowed`]).
    "render_html",
];

fn read_query_ok(target: &Target) -> bool {
    target.query.iter().all(|(k, _)| {
        READ_QUERY_KEYS
            .iter()
            .any(|allowed| k.eq_ignore_ascii_case(allowed))
    })
}

/// Whether one side of a compare, or a pull request's head, is the recorded repo's: a bare
/// branch, or `owner:branch` (or `owner/repo:branch`) naming it. More than one colon is not a
/// shape the forge documents, so it is not read as one.
pub(super) fn side_is_own(side: &str, repo: &AllowedRepo) -> bool {
    let side = side.to_ascii_lowercase();
    let own = repo.path.to_ascii_lowercase();
    let own_owner = own.split('/').next().unwrap_or_default();
    match side.matches(':').count() {
        0 => true,
        1 => side
            .split_once(':')
            .is_some_and(|(owner, _)| owner == own_owner || owner == own),
        _ => false,
    }
}

/// Whether a pull request's head, as written (`branch`, `owner:branch`, `refs/heads/branch`), is
/// the repo's default branch: a pull request from it is the wrong way round, and nothing meant by
/// it needs it (#7494). Every other unowned head is refused where it is written to, by
/// [`head_is_owned`] (#7526), so a `release/*` head is a pull request like any other.
pub(super) fn head_is_default(side: &str, repo: &AllowedRepo) -> bool {
    let branch = side.rsplit_once(':').map_or(side, |(_, branch)| branch);
    let branch = branch.strip_prefix("refs/heads/").unwrap_or(branch);
    branch.eq_ignore_ascii_case(&repo.default_branch)
}

/// Update-branch (GitHub) and a rebase (GitLab) write to the pull request's **head**, so the head
/// is what the chat must own: a branch of this repo that the push rule's record holds a tip of
/// this chat's own on, equal to the head the forge reports now (#7526). When the forge cannot say
/// what the head is, that is a refusal too. `number` is the pull request's number in `repo`.
fn head_is_owned(
    kind: Kind,
    repo: &AllowedRepo,
    number: &str,
    write: HeadWrite,
    objects: &dyn ObjectRepo,
    owns: OwnsHead<'_>,
) -> bool {
    let Ok(number) = number.parse::<u64>() else {
        return false;
    };
    let path = repo.path.to_ascii_lowercase();
    objects
        .pull_head(
            kind,
            &repo.host,
            repo.port,
            PullRef::Number {
                repo: &path,
                number,
            },
        )
        .is_some_and(|head| owns(repo, &head, write))
}

/// A compare head or base written `owner:branch` or `owner/repo:branch` reaches that fork's
/// objects: refused unless it names the recorded repo's owner. On GitHub the two sides are all
/// that follows `compare/`, joined back with `/`: a branch's name may hold one (#8621).
fn compare_is_own(kind: Kind, rel: &[String], target: &Target, repo: &AllowedRepo) -> bool {
    match kind {
        Kind::GitHub => rel[1..]
            .join("/")
            .split("...")
            .flat_map(|side| side.split(".."))
            .all(|side| side_is_own(side, repo)),
        Kind::GitLab => target.query.iter().all(|(k, v)| {
            !k.eq_ignore_ascii_case("from_project_id")
                || repo.project_id.is_some_and(|id| id.to_string() == *v)
        }),
    }
}

/// The reads a chat may make under its repo: an allowlist, per forge, of the families it works
/// with. Anything else (secret scanning, traffic, exports, triggers…) is not on it.
fn read_allowed(kind: Kind, rel: &[String], target: &Target, repo: &AllowedRepo) -> bool {
    // No read impersonates, on any route.
    // `render_html` is not refused on GitLab, whose own `glab mr view` and `issue view` send it: it
    // is taken out of what is sent on instead ([`super::policy`]'s `upstream`), so the forge never
    // renders references (which can name another project's titles) for a chat. GitHub has no such
    // switch on a read: one there is refused.
    if target.has_query_key("sudo")
        || (kind == Kind::GitHub && target.has_query_key("render_html"))
        || target.has_query_key("include_html_description")
    {
        return false;
    }
    let first = rel.first().map(|s| s.to_ascii_lowercase());
    let Some(first) = first else {
        // The repo itself: its name, default branch and visibility.
        return true;
    };
    let second = rel.get(1).map(|s| s.to_ascii_lowercase());
    let listed = |rows: &[&[&str]]| {
        rows.iter().any(|pattern| matches(rel, pattern)) && read_query_ok(target)
    };

    match kind {
        Kind::GitHub => match first.as_str() {
            "pulls" | "issues" | "commits" => listed(GITHUB_READS),
            "compare" => compare_is_own(kind, rel, target, repo),
            "branches" | "contents" | "readme" | "languages" | "contributors" | "labels"
            | "milestones" | "tags" | "releases" | "check-runs" | "check-suites" | "statuses"
            | "status" => true,
            "git" => matches!(
                second.as_deref(),
                Some("refs" | "trees" | "blobs" | "commits" | "matching-refs" | "ref")
            ),
            "rulesets" | "rules" => listed(RULE_READS),
            // A repo's Dependabot alerts, to match one to the pull request that fixes it (#7681):
            // read only (an alert's `PATCH` dismisses it, and is not on the write list), and not
            // Dependabot's secrets, which are administration.
            "dependabot" => {
                DEPENDABOT_READS.iter().any(|pattern| matches(rel, pattern))
                    && target.query.iter().all(|(k, _)| {
                        READ_QUERY_KEYS
                            .iter()
                            .chain(DEPENDABOT_QUERY_KEYS)
                            .any(|allowed| k.eq_ignore_ascii_case(allowed))
                    })
            }
            "actions" => matches!(
                second.as_deref(),
                Some("runs" | "jobs" | "artifacts" | "workflows")
            ),
            _ => false,
        },
        Kind::GitLab => match first.as_str() {
            "merge_requests" | "issues" | "pipelines" | "merge_trains" => listed(GITLAB_READS),
            "protected_branches" | "approval_rules" => listed(GITLAB_RULE_READS),
            "jobs" | "labels" | "milestones" | "languages" | "releases" => true,
            "search" => rel.len() == 1 && project_search_ok(target),
            "repository" => match second.as_deref() {
                Some("compare") => compare_is_own(kind, rel, target, repo),
                Some("commits") => listed(GITLAB_READS),
                Some("tree" | "files" | "blobs" | "branches" | "tags" | "contributors") => true,
                _ => false,
            },
            _ => false,
        },
    }
}

/// Keys that put a GitLab issue under an epic or a parent, which live outside the recorded repo.
const GITLAB_PARENT_KEYS: &[&str] = &["epic_id", "epic_iid", "parent_id", "parent_iid"];

/// The top-level keys a body names, JSON or form.
fn body_keys(body: &Body) -> impl Iterator<Item = &str> {
    body.json
        .as_ref()
        .and_then(|j| j.as_object())
        .into_iter()
        .flat_map(|o| o.keys().map(String::as_str))
        .chain(body.form.iter().map(|(k, _)| k.as_str()))
}

/// Every value a body gives `key`, as text; a value that is not a string is its JSON, which no
/// repo or branch name matches.
fn body_values(body: &Body, key: &str) -> Vec<String> {
    body.json
        .as_ref()
        .and_then(|j| j.get(key))
        .map(|v| v.as_str().map_or_else(|| v.to_string(), str::to_string))
        .into_iter()
        .chain(
            body.form
                .iter()
                .filter(|(k, _)| k == key)
                .map(|(_, v)| v.clone()),
        )
        .collect()
}

/// Whether `target`'s query is GitLab's own `merge_when_pipeline_succeeds=true|false`, **once, with
/// that exact key** and nothing else, on a merge request's merge (`PUT …/merge_requests/<iid>/merge`):
/// the form `glab` and the API's own docs send it in, which `guards.merge` = `log` or `off` takes
/// as the body's field. A repeated flag or a key in another case is a query a forge may read
/// differently from the proxy, so it stays refused. Set to `true`, it asks to merge later, which
/// the merge routes never carry ([`merges_later`]).
fn is_the_merge_flag(kind: Kind, method: &str, rel: &[String], target: &Target) -> bool {
    kind == Kind::GitLab
        && method == "PUT"
        && matches(rel, &["merge_requests", "#", "merge"])
        && matches!(
            target.query.as_slice(),
            [(k, v)] if k == "merge_when_pipeline_succeeds"
                && matches!(v.as_str(), "true" | "false")
        )
}

/// What a write's request may not say: a query at all (but the merge flag of
/// [`is_the_merge_flag`], where `merging`), a merge command in any text, and, on GitLab, a merge
/// request aimed at another project.
fn check_body(
    kind: Kind,
    method: &str,
    rel: &[String],
    target: &Target,
    body: Option<&Body>,
    repo: &AllowedRepo,
    merging: bool,
) -> Result<(), Refusal> {
    // No write carries a query: an unknown parameter is the forge reading something the proxy
    // did not.
    if !target.query.is_empty() && !(merging && is_the_merge_flag(kind, method, rel, target)) {
        return Err(Refusal::MalformedRequest);
    }
    let Some(body) = body else {
        return Ok(());
    };
    if body.label_by_id {
        return Err(Refusal::LabelById);
    }
    // The merge method of a merge the merge routes open is an enum the forge reads, not text a
    // bot reads: `merge_method=merge` names no merge label (#8712). Only one copy of its value is
    // set aside, so the same word in a title or a message is still read.
    let method_word = (merging && kind == Kind::GitHub && merges_now(kind, method, rel))
        .then(|| merge_method_word(body))
        .flatten();
    let mut set_aside = method_word.is_some();
    let texts: Vec<&str> = body
        .strings
        .iter()
        .map(String::as_str)
        .filter(|text| {
            let skip = set_aside && Some(*text) == method_word.as_deref();
            set_aside &= !skip;
            !skip
        })
        .collect();
    if body
        .labels
        .iter()
        .any(|label| commands::is_merge_label(label) || commands::label_has_control(label))
    {
        return Err(Refusal::MergeCommand);
    }
    if let Some(refused) = commands::refused_on(kind, &texts) {
        return Err(refused);
    }
    if kind == Kind::GitLab {
        // An issue moved under an epic or a parent lives in a group the chat did not record.
        if body_keys(body).any(|k| GITLAB_PARENT_KEYS.contains(&k.to_ascii_lowercase().as_str())) {
            return Err(Refusal::OtherRepo);
        }
    }
    if kind == Kind::GitHub && method == "POST" && rel == ["pulls"] {
        let own_repo = |v: &str| v.eq_ignore_ascii_case(&repo.path);
        if body_values(body, "head")
            .iter()
            .any(|v| !side_is_own(v, repo))
            || body_values(body, "head_repo").iter().any(|v| !own_repo(v))
        {
            return Err(Refusal::OtherRepo);
        }
        // A pull request from the default branch into the chat's own makes update-branch merge
        // that branch into the default one on the forge's side (#7494).
        if body_values(body, "head")
            .iter()
            .any(|v| head_is_default(v, repo))
        {
            return Err(Refusal::ProtectedPullHead);
        }
    }
    if kind == Kind::GitLab
        && rel
            .first()
            .is_some_and(|f| f.eq_ignore_ascii_case("merge_requests"))
    {
        let mut named: Vec<String> = Vec::new();
        if let Some(v) = body.json.as_ref().and_then(|j| j.get("target_project_id")) {
            named.push(v.as_str().map_or_else(|| v.to_string(), str::to_string));
        }
        named.extend(
            body.form
                .iter()
                .filter(|(k, _)| k.eq_ignore_ascii_case("target_project_id"))
                .map(|(_, v)| v.clone()),
        );
        let own = repo.project_id.map(|id| id.to_string());
        if named.iter().any(|n| Some(n) != own.as_ref()) {
            return Err(Refusal::OtherRepo);
        }
        // A merge request from the default branch is the wrong way round (#7494).
        if method == "POST"
            && rel.len() == 1
            && body_values(body, "source_branch").iter().any(|v| {
                v.strip_prefix("refs/heads/")
                    .unwrap_or(v)
                    .eq_ignore_ascii_case(&repo.default_branch)
            })
        {
            return Err(Refusal::ProtectedPullHead);
        }
    }
    Ok(())
}

/// **GitHub's issue relations** (#8022): a sub-issue added, removed or moved in its parent's
/// order, and a blocking link added or removed. Each changes the issue its path names, so each is
/// that issue's update ([`Class::IssueWrite`]), on the chat's own repo only. Each also names other
/// issues, by GitHub's numeric id, which can be an issue of another repo of the same owner: every
/// one is placed by [`check_relation`] before the write goes. GitLab's are its issue links, under
/// [`check_issue_link`].
///
/// One relation write: its method and route, the keys whose issue id its body must carry, and
/// those it may.
struct Relation {
    method: &'static str,
    route: &'static [&'static str],
    required: &'static [&'static str],
    optional: &'static [&'static str],
}

const RELATION_WRITES: &[Relation] = &[
    Relation {
        method: "POST",
        route: &["issues", "#", "sub_issues"],
        required: &["sub_issue_id"],
        optional: &[],
    },
    Relation {
        method: "DELETE",
        route: &["issues", "#", "sub_issue"],
        required: &["sub_issue_id"],
        optional: &[],
    },
    Relation {
        method: "PATCH",
        route: &["issues", "#", "sub_issues", "priority"],
        required: &["sub_issue_id"],
        optional: &["after_id", "before_id"],
    },
    Relation {
        method: "POST",
        route: &["issues", "#", "dependencies", "blocked_by"],
        required: &["issue_id"],
        optional: &[],
    },
    // The blocking issue's id is the path's last segment, and there is no body.
    Relation {
        method: "DELETE",
        route: &["issues", "#", "dependencies", "blocked_by", "#"],
        required: &[],
        optional: &[],
    },
];

/// The row of [`RELATION_WRITES`] `method` on `rel` is, on GitHub.
fn relation_write(kind: Kind, method: &str, rel: &[String]) -> Option<&'static Relation> {
    (kind == Kind::GitHub)
        .then(|| {
            RELATION_WRITES
                .iter()
                .find(|row| row.method == method && matches(rel, row.route))
        })
        .flatten()
}

/// An issue's numeric id as a body gives it: a JSON integer above zero, the type GitHub's
/// schema gives it (`gh api -F`). A string is refused, so no reading of signs, bases or spaces is
/// the route's to get wrong.
fn issue_id_of(value: &serde_json::Value) -> Option<u64> {
    value.as_u64().filter(|id| *id > 0)
}

/// The issue id a path segment is: the digits [`matches`]'s `#` took, above zero, with no
/// leading zero.
fn issue_id_in_path(segment: &str) -> Option<u64> {
    (!segment.starts_with('0') && segment.bytes().all(|b| b.is_ascii_digit()))
        .then(|| segment.parse().ok())
        .flatten()
        .filter(|id| *id > 0)
}

/// The GraphQL node id GitHub reads issue `id` by: `05:Issue<id>` in base64, its node ids'
/// first form, which the forge still reads (with a deprecation warning) and answers with the
/// issue, whatever repo it is in. It is asked only for the repo the answer names
/// ([`ObjectRepo::repo_of`]); a forge that stops reading this form places nothing, and the write
/// is refused.
fn issue_node_id(id: u64) -> String {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD.encode(format!("05:Issue{id}"))
}

/// **What a relation write may say, and that every issue it names is the chat's own** (#8022).
/// The body is a JSON object of exactly the row's keys, each id read by [`issue_id_of`]; a form,
/// a key the row does not name, a missing id or one that is no id is [`Refusal::MalformedRequest`].
/// `replace_parent` is refused too, whatever it says: it moves the sub-issue from its parent,
/// which can be another repo's issue. Then each id, the path's included, is placed by asking the
/// forge which repo the issue is in, and one that is not the chat's, or that the forge cannot
/// place, is [`Refusal::OtherRepo`].
fn check_relation(
    row: &Relation,
    rel: &[String],
    body: Option<&Body>,
    repo: &AllowedRepo,
    objects: &dyn ObjectRepo,
) -> Result<(), Refusal> {
    let mut ids: Vec<u64> = Vec::new();
    if row.route.last() == Some(&"#") {
        ids.push(
            rel.last()
                .and_then(|s| issue_id_in_path(s))
                .ok_or(Refusal::MalformedRequest)?,
        );
    }
    let fields = match body {
        None => None,
        Some(body) if body.form.is_empty() => Some(
            body.json
                .as_ref()
                .and_then(|j| j.as_object())
                .ok_or(Refusal::MalformedRequest)?,
        ),
        Some(_) => return Err(Refusal::MalformedRequest),
    };
    for (key, value) in fields.into_iter().flatten() {
        if !row.required.contains(&key.as_str()) && !row.optional.contains(&key.as_str()) {
            return Err(Refusal::MalformedRequest);
        }
        ids.push(issue_id_of(value).ok_or(Refusal::MalformedRequest)?);
    }
    if row
        .required
        .iter()
        .any(|key| fields.is_none_or(|f| !f.contains_key(*key)))
    {
        return Err(Refusal::MalformedRequest);
    }
    let own = |id: &u64| {
        objects
            .repo_of(Kind::GitHub, &repo.host, repo.port, &issue_node_id(*id))
            .is_some_and(|node| {
                node.typename == "Issue" && node.repo.eq_ignore_ascii_case(&repo.path)
            })
    };
    if ids.iter().all(own) {
        Ok(())
    } else {
        Err(Refusal::OtherRepo)
    }
}

/// **A GitLab issue link** (G9b-G): `POST …/issues/<iid>/links`, GitLab's sub-issue and
/// blocked-by in one. It changes the issue its path names, so it is that issue's update
/// ([`Class::IssueWrite`]), and the issue it links to must be of the same recorded project, as
/// GitHub's relation writes must ([`check_relation`]). GitLab names that issue by its project and
/// its number in the project, so no lookup is needed: the project is read from the body.
const GITLAB_ISSUE_LINK: &[&str] = &["issues", "#", "links"];

/// The kinds of link GitLab documents: `blocks` and `is_blocked_by` are GitHub's blocked-by, and
/// `relates_to` its default.
const GITLAB_LINK_TYPES: &[&str] = &["relates_to", "blocks", "is_blocked_by"];

/// **What an issue link may say, and that the issue it links to is the chat's own project's.**
/// The body is a JSON object of `target_project_id`, `target_issue_iid` and, if it is given, a
/// `link_type` GitLab documents; a form, another key, an iid that is not a number above zero
/// (a JSON integer, or its digits with no sign, space or leading zero) or a project that is
/// neither a number nor a path is [`Refusal::MalformedRequest`]. The project must be the
/// recorded one, by its id or its path: any other is [`Refusal::OtherRepo`].
fn check_issue_link(body: Option<&Body>, repo: &AllowedRepo) -> Result<(), Refusal> {
    let fields = body
        .filter(|body| body.form.is_empty())
        .and_then(|body| body.json.as_ref())
        .and_then(|json| json.as_object())
        .ok_or(Refusal::MalformedRequest)?;
    let known = ["target_project_id", "target_issue_iid", "link_type"];
    if fields.keys().any(|k| !known.contains(&k.as_str())) {
        return Err(Refusal::MalformedRequest);
    }
    let iid = match fields.get("target_issue_iid") {
        Some(serde_json::Value::String(iid)) => issue_id_in_path(iid),
        Some(iid) => issue_id_of(iid),
        None => None,
    };
    let link_type = fields
        .get("link_type")
        .map(|t| t.as_str().is_some_and(|t| GITLAB_LINK_TYPES.contains(&t)));
    if iid.is_none() || link_type == Some(false) {
        return Err(Refusal::MalformedRequest);
    }
    let own_id = |id: &str| repo.project_id.is_some_and(|own| own.to_string() == id);
    let own = match fields.get("target_project_id") {
        Some(serde_json::Value::Number(id)) => own_id(&id.to_string()),
        Some(serde_json::Value::String(named)) => {
            own_id(named) || named.eq_ignore_ascii_case(&repo.path)
        }
        _ => return Err(Refusal::MalformedRequest),
    };
    if own { Ok(()) } else { Err(Refusal::OtherRepo) }
}

/// Whether a branch name reads as a commit SHA: 7 to 40 hex digits, which the forge may resolve
/// as a commit rather than a branch.
fn reads_as_sha(name: &str) -> bool {
    (7..=40).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_hexdigit())
}

/// **The branch a dispatch's `ref` names** (#8381): a branch name as it is, or `refs/heads/…`.
/// A fork's (`owner:branch`), any other `refs/…`, an empty name and one that reads as a commit
/// SHA are refused, each saying why.
fn dispatch_branch(named: &str) -> Result<&str, DispatchRef> {
    if named.contains(':') {
        return Err(DispatchRef::Fork);
    }
    let branch = match named.strip_prefix("refs/heads/") {
        Some(branch) => branch,
        None if named.starts_with("refs/") => return Err(DispatchRef::NotABranch),
        None => named,
    };
    if branch.is_empty() || reads_as_sha(branch) {
        return Err(DispatchRef::NotABranch);
    }
    Ok(branch)
}

/// **The workflow a dispatch's path names, if a chat may start it here** (#8381; the person's
/// ruling of 2026-12-01): by its file name alone, one the project lists for this repo now
/// ([`super::policy::DispatchableWorkflows`], asked at this very dispatch). A numeric id is
/// refused, since purlis cannot tell which file it names without asking the forge; a segment with
/// a `/`, a `%`, a `\` or a `..` is malformed (the path parser has refused most already: this
/// holds without it).
fn check_workflow(
    repo: &AllowedRepo,
    workflow: &str,
    listed: Dispatches<'_>,
) -> Result<(), Refusal> {
    if workflow.is_empty() || workflow.contains(['/', '\\', '%']) || workflow.contains("..") {
        return Err(Refusal::MalformedRequest);
    }
    if workflow.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Refusal::WorkflowDispatch(DispatchRef::ById));
    }
    if !listed(repo, workflow) {
        return Err(Refusal::WorkflowDispatch(DispatchRef::NotListed));
    }
    Ok(())
}

/// **Whether a workflow dispatch may run where its body says** (#8381; the person's ruling of
/// 2026-12-01): the workflow is one the project lists ([`check_workflow`]); the body is a JSON
/// object of `ref` and, optionally, `inputs` (an object, passed through as it is); `ref` names a
/// branch of the recorded repo itself ([`dispatch_branch`]) that is neither the default nor a
/// protected one; and the chat owns it as update-branch decides a head ([`OwnsHead`], merge
/// form): the forge's tip now is the one the record holds for this chat, or one the chat holds in
/// a branch folder of its own (#8452). A tip the forge cannot say refuses. The `ref` is sent on as
/// `refs/heads/<branch>` ([`canonical_dispatch_ref`]).
fn check_dispatch(
    kind: Kind,
    workflow: &str,
    body: Option<&Body>,
    repo: &AllowedRepo,
    objects: &dyn ObjectRepo,
    owns: OwnsHead<'_>,
    listed: Dispatches<'_>,
) -> Result<(), Refusal> {
    let why = |reason| Err(Refusal::WorkflowDispatch(reason));
    check_workflow(repo, workflow, listed)?;
    if body.is_some_and(|b| !b.form.is_empty()) {
        return Err(Refusal::MalformedRequest);
    }
    let Some(fields) = body
        .and_then(|b| b.json.as_ref())
        .and_then(|j| j.as_object())
    else {
        return why(DispatchRef::Missing);
    };
    if fields.keys().any(|k| k != "ref" && k != "inputs")
        || fields.get("inputs").is_some_and(|v| !v.is_object())
    {
        return Err(Refusal::MalformedRequest);
    }
    let Some(named) = fields
        .get("ref")
        .and_then(serde_json::Value::as_str)
        .filter(|r| !r.is_empty())
    else {
        return why(DispatchRef::Missing);
    };
    let branch = match dispatch_branch(named) {
        Ok(branch) => branch,
        Err(reason) => return why(reason),
    };
    match owned_branch(kind, branch, repo, objects, owns) {
        Ok(_) => Ok(()),
        Err(Unowned::Default) => why(DispatchRef::DefaultBranch),
        Err(Unowned::Protected) => why(DispatchRef::Protected),
        Err(Unowned::NotOwned) => why(DispatchRef::NotOwned),
    }
}

/// Why [`owned_branch`] did not find a branch the chat's own.
enum Unowned {
    Default,
    Protected,
    NotOwned,
}

/// **Whether `branch` of `repo` is the chat's to run CI on** (#8381, G9b-D): neither the default
/// nor a protected branch, and owned as update-branch decides a head ([`OwnsHead`], merge form):
/// the forge's tip now is the one the record holds for this chat, or one the chat holds in a
/// branch folder of its own (#8452). A tip the forge cannot say refuses. `Ok` holds that tip: the
/// one commit of the branch the chat owns.
fn owned_branch(
    kind: Kind,
    branch: &str,
    repo: &AllowedRepo,
    objects: &dyn ObjectRepo,
    owns: OwnsHead<'_>,
) -> Result<String, Unowned> {
    if branch.eq_ignore_ascii_case(&repo.default_branch) {
        return Err(Unowned::Default);
    }
    if repo.protects(branch) {
        return Err(Unowned::Protected);
    }
    let path = repo.path.to_ascii_lowercase();
    let head = objects
        .branch_tip(kind, &repo.host, repo.port, &path, branch)
        .map(|oid| PullHead {
            repo: path.clone(),
            branch: branch.to_owned(),
            oid,
            deletes_on_merge: None,
            number: None,
            base_ref: None,
        });
    match head {
        Some(head) if owns(repo, &head, HeadWrite::Run) => Ok(head.oid),
        _ => Err(Unowned::NotOwned),
    }
}

/// **Whether a GitLab retry may run** (G9b-D, the person's ruling of 2026-12-10 on #7795): the
/// job or pipeline `rel` names is one GitLab places in the recorded project, on a ref GitLab
/// names ([`ObjectRepo::ci_ref`], asked at this very retry), that ref is a branch the chat owns
/// ([`owned_branch`]), the rule a workflow dispatch's branch is held to, and the commit GitLab
/// says it ran on is the tip the chat owns there now ([`RetryRef::NotTheOwnedCommit`]). A tag, a
/// merge request's ref (`refs/merge-requests/…`), a ref GitLab did not name, an earlier commit, a
/// commit GitLab did not name and a job of another project (GitLab answers no such job in this
/// one) are refused, each saying why.
fn check_retry(
    kind: Kind,
    rel: &[String],
    repo: &AllowedRepo,
    objects: &dyn ObjectRepo,
    owns: OwnsHead<'_>,
) -> Result<(), Refusal> {
    let why = |reason| Err(Refusal::CiRetry(reason));
    let Some(id) = rel.get(1).and_then(|n| n.parse::<u64>().ok()) else {
        return Err(Refusal::NotOnList);
    };
    let object = if rel[0].eq_ignore_ascii_case("jobs") {
        CiObject::Job(id)
    } else {
        CiObject::Pipeline(id)
    };
    let path = repo.path.to_ascii_lowercase();
    let Some(ran_on) = objects.ci_ref(kind, &repo.host, repo.port, &path, object) else {
        return why(RetryRef::Unread);
    };
    // GitLab names a branch pipeline's ref bare; anything under `refs/` is a merge request's or
    // another kind, and a ref that reads as a SHA, or a fork's, is no branch of this project.
    if ran_on.tag || ran_on.name.starts_with("refs/") {
        return why(RetryRef::NotABranch);
    }
    let Ok(branch) = dispatch_branch(&ran_on.name) else {
        return why(RetryRef::NotABranch);
    };
    // The commit it ran on is the one the chat owns there now: a job or pipeline of an earlier
    // commit, under a name the chat owns today, is not the chat's code.
    let at = |tip: &str| {
        ran_on
            .sha
            .as_deref()
            .is_some_and(|sha| sha.eq_ignore_ascii_case(tip))
    };
    match owned_branch(kind, branch, repo, objects, owns) {
        Ok(tip) if at(&tip) => Ok(()),
        Ok(_) => why(RetryRef::NotTheOwnedCommit),
        Err(Unowned::Default) => why(RetryRef::DefaultBranch),
        Err(Unowned::Protected) => why(RetryRef::Protected),
        Err(Unowned::NotOwned) => why(RetryRef::NotOwned),
    }
}

/// **A checked dispatch's body as it is sent** (#8381, review note N1): its `ref` written as
/// `refs/heads/<branch>`, never the bare name, so a branch named `heads/main` or `tags/v1`, or a
/// tag of the same name as the branch, cannot make the forge run anything but the branch that
/// was checked. The body is re-serialised from what was read; nothing else in it changes.
pub(crate) fn canonical_dispatch_ref(body: &mut Body) -> Result<(), Refusal> {
    let Some(fields) = body.json.as_mut().and_then(|j| j.as_object_mut()) else {
        return Err(Refusal::WorkflowDispatch(DispatchRef::Missing));
    };
    let branch = fields
        .get("ref")
        .and_then(serde_json::Value::as_str)
        .ok_or(Refusal::WorkflowDispatch(DispatchRef::Missing))
        .and_then(|named| dispatch_branch(named).map_err(Refusal::WorkflowDispatch))?
        .to_owned();
    fields.insert(
        "ref".to_owned(),
        serde_json::Value::String(format!("refs/heads/{branch}")),
    );
    body.canonical = serde_json::to_vec(&body.json).map_err(|_| Refusal::BodyUnreadable)?;
    Ok(())
}

/// Whether a body is no body at all: no text, or a JSON `{}`.
fn is_empty_object(body: &Body) -> bool {
    body.form.is_empty()
        && body.strings.is_empty()
        && body
            .json
            .as_ref()
            .is_none_or(|j| j.as_object().is_some_and(|m| m.is_empty()))
}

/// Decide one REST request under a chat's repo.
#[allow(
    clippy::too_many_arguments,
    reason = "one request's parts, read together; a struct for them would only be built to be taken apart"
)]
pub(crate) fn decide(
    kind: Kind,
    method: &str,
    rel: &[String],
    target: &Target,
    body: Option<&Body>,
    repo: &AllowedRepo,
    objects: &dyn ObjectRepo,
    owns: OwnsHead<'_>,
    listed: Dispatches<'_>,
    merging: bool,
) -> Result<Class, Refusal> {
    if let Some(refusal) = named_refusal(kind, method, rel, target, merging) {
        return Err(refusal);
    }
    if is_read(method) {
        return if read_allowed(kind, rel, target, repo) {
            Ok(Class::ApiRead)
        } else {
            Err(Refusal::NotOnList)
        };
    }
    if is_workflow_dispatch(kind, method, rel) {
        check_body(kind, method, rel, target, body, repo, merging)?;
        check_dispatch(kind, &rel[2], body, repo, objects, owns, listed)?;
        return Ok(Class::WorkflowDispatch);
    }
    if kind == Kind::GitLab
        && method == "POST"
        && GITLAB_PIPELINE_TRIGGERS.iter().any(|p| matches(rel, p))
    {
        return Err(Refusal::WorkflowDispatch(DispatchRef::GitLab));
    }
    let class = write_class(kind, method, rel)
        .or_else(|| merging.then(|| merge_class(kind, method, rel)).flatten())
        .ok_or_else(|| writes_a_ref(kind, method, rel, body).unwrap_or(Refusal::NotOnList))?;
    check_body(kind, method, rel, target, body, repo, merging)?;
    check_opened_head(kind, method, rel, body, repo, objects, owns)?;
    // A merge the merge routes carry names the head it merges (#8712): one without it would merge
    // whatever the head is when the forge reads it. It falls back to the hold.
    if merging && merges_now(kind, method, rel) && !pins_its_head(kind, body) {
        return Err(Refusal::Merge);
    }
    // Nor does it ask the forge to merge later (#8766): GitLab's merge when the pipeline succeeds
    // merges whatever the head is then, so it falls back to the hold, which refuses it.
    if merging && merges_now(kind, method, rel) && merges_later(target, body) {
        return Err(Refusal::Merge);
    }
    if let Some(row) = relation_write(kind, method, rel) {
        check_relation(row, rel, body, repo, objects)?;
    }
    if kind == Kind::GitLab && method == "POST" && matches(rel, GITLAB_ISSUE_LINK) {
        check_issue_link(body, repo)?;
    }
    let writes_head = method == "PUT"
        && match kind {
            Kind::GitHub => matches(rel, &["pulls", "#", "update-branch"]),
            Kind::GitLab => matches(rel, &["merge_requests", "#", "rebase"]),
        };
    // GitLab's rebase rewrites the head; GitHub's REST update-branch merges, unless a body
    // names another method, which is read as a rebase (#8356).
    let write = match kind {
        Kind::GitLab => HeadWrite::Rebase,
        Kind::GitHub
            if body.is_some_and(|b| {
                body_keys(b).any(|k| k.eq_ignore_ascii_case("update_method"))
                    && !body_values(b, "update_method").iter().all(|v| v == "merge")
            }) =>
        {
            HeadWrite::Rebase
        }
        Kind::GitHub => HeadWrite::Merge,
    };
    if writes_head && !head_is_owned(kind, repo, &rel[1], write, objects, owns) {
        return Err(Refusal::ProtectedPullHead);
    }
    if class == Class::CiWrite && body.is_some_and(|b| !is_empty_object(b)) {
        // A rerun's body is `enable_debug_logging` and nothing else the chat may choose; GitLab's
        // retry takes none.
        return Err(Refusal::MalformedRequest);
    }
    if class == Class::CiWrite && kind == Kind::GitLab {
        check_retry(kind, rel, repo, objects, owns)?;
    }
    Ok(class)
}

#[cfg(test)]
mod act_route_tests {
    use super::*;
    use crate::heldact::{Call, Recognised, Recorded, Requested, Why, recognise};
    use crate::mergehold::Repo;

    struct Everything;

    impl Recorded for Everything {
        fn resolve(&self, _: crate::forge::Kind, _: &str) -> Option<Repo> {
            Repo::try_from("acme/app").ok()
        }
        fn holds(&self, _: &Repo) -> bool {
            true
        }
    }

    /// The paths after the repo that the two tables read, and their neighbours.
    const PATHS: &[&str] = &[
        "pulls/7/merge",
        "pulls/0/merge",
        "merge_requests/0/merge",
        "merge_trains/merge_requests/0",
        "Pulls/7/Merge",
        "pulls/7",
        "merges",
        "Merges",
        "merge_requests/7/merge",
        "Merge_Requests/7/Merge",
        "merge_requests/7/merge_when_pipeline_succeeds",
        "merge_requests/7/cancel_merge_when_pipeline_succeeds",
        "merge_trains/merge_requests/7",
        "releases",
        "Releases",
        "releases/5",
        "releases/v1",
        "releases/assets",
        "releases/assets/9",
        "releases/5/assets",
        "releases/5/reactions",
        "releases/v1/assets/links",
        "git/refs",
        "git/refs/tags",
        "git/refs/tags/v1",
        "git/refs/tags%2Fv1",
        "git/refs/Tags/v1",
        "git/refs/heads/main",
        "git/tags",
        "repository/tags",
        "Repository/Tags",
        "repository/tags/v1",
        "forks",
        "Forks",
        "fork",
        "issues/7/labels/merge",
        "issues/7/labels/releases",
    ];

    fn rel(path: &str) -> Vec<String> {
        path.split('/').map(|s| s.replace("%2F", "/")).collect()
    }

    /// What `act_route` must say of a request the recogniser read as `read`.
    fn wanted(kind: Kind, method: &str, path: &str, read: &Recognised) -> Option<ActRoute> {
        let release = |holdable| Some(ActRoute::ReleaseOrTag { holdable });
        match read {
            Recognised::Hold(Requested::Merge(_)) => Some(ActRoute::Merge { holdable: true }),
            // GitHub's tag is a ref, refused as one and told it is the person's (#9043).
            Recognised::Hold(Requested::Tag { .. }) if kind == Kind::GitHub => None,
            Recognised::Hold(Requested::Tag { .. } | Requested::Release { .. }) => release(true),
            Recognised::Hold(Requested::Fork { .. }) => Some(ActRoute::Fork),
            // A merge route whose number is none (`pulls/0/merge`) is a merge nothing can hold.
            Recognised::Refuse(Why::MergesWithoutRequest | Why::Unreadable(_)) => {
                Some(ActRoute::Merge { holdable: false })
            }
            Recognised::Refuse(Why::ReleaseEdit | Why::TagMoved | Why::TagDeleted) => {
                release(false)
            }
            // A merge route the recogniser does not hold: GitLab's merge later and its cancel,
            // and a merge route in another case, which `guards.merge` = `log` or `off` still
            // opens.
            Recognised::Other
                if opens_a_merge(kind, method, &rel(path))
                    || (kind == Kind::GitLab
                        && matches!(method, "POST" | "PUT")
                        && path == "merge_requests/7/merge_when_pipeline_succeeds") =>
            {
                Some(ActRoute::Merge { holdable: false })
            }
            Recognised::Other => None,
            other => panic!("{method} {path}: {other:?}"),
        }
    }

    /// The floor words that stand in no route under a repo, each with why.
    const NO_REPO_ROUTE: &[(&str, &str)] = &[(
        "security-and-analysis",
        "a setting sent in the body of the repo's own `PATCH`, which is administration by its \
         empty path",
    )];

    #[test]
    fn every_floor_word_has_a_floor_route_or_is_listed_as_having_none() {
        for (floor, words) in [
            (Floor::Administration, ADMIN),
            (Floor::Rule, RULESET),
            (Floor::Approval, APPROVAL),
        ] {
            for word in words {
                let routed = [Kind::GitHub, Kind::GitLab].iter().any(|kind| {
                    floor_routes(*kind, floor)
                        .iter()
                        .any(|route| route.contains(word))
                });
                let listed = NO_REPO_ROUTE.iter().any(|(none, _)| none == word);
                assert!(
                    routed != listed,
                    "{floor:?} `{word}`: give it a route in `floor_routes`, or list it in \
                     `NO_REPO_ROUTE` with why (never both)"
                );
            }
        }
    }

    #[test]
    fn a_route_is_claimed_as_an_act_exactly_where_the_recogniser_reads_one() {
        let body = serde_json::json!({
            "tag_name": "v1",
            "ref": "refs/tags/v1",
            "sha": "a".repeat(40),
        });
        let mut differ = Vec::new();
        for (kind, forge, prefix) in [
            (Kind::GitHub, crate::forge::Kind::GitHub, "repos/acme/app"),
            (
                Kind::GitLab,
                crate::forge::Kind::GitLab,
                "api/v4/projects/42",
            ),
        ] {
            for method in ["GET", "HEAD", "POST", "PUT", "PATCH", "DELETE"] {
                for path in PATHS {
                    let segments: Vec<String> = prefix
                        .split('/')
                        .map(str::to_owned)
                        .chain(rel(path))
                        .collect();
                    let call = Call {
                        method,
                        segments: &segments,
                        query: &[],
                        body: &body,
                    };
                    let read = recognise(forge, &call, &Everything);
                    let said = act_route(kind, method, &rel(path));
                    let wanted = wanted(kind, method, path, &read);
                    if said != wanted {
                        differ.push(format!(
                            "{kind:?} {method} {path}: {said:?}, not {wanted:?}"
                        ));
                    }
                }
            }
        }
        assert!(differ.is_empty(), "{}", differ.join("\n"));
    }
}
