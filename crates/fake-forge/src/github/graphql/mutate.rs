// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The mutations**, each through the REST route that changes the same thing
//! (`createPullRequest` is `POST pulls`, `createIssue` is `POST issues`, `updatePullRequestBranch` is `PUT
//! pulls/{n}/update-branch`, …), so GraphQL and REST refuse alike and leave the same model: a
//! REST `422` is GraphQL's `UNPROCESSABLE` with its message. `markPullRequestReadyForReview`,
//! which REST has no route for, goes through the model's own method for it, which REST's
//! timeline then shows (GraphQL's `timelineItems` is not modelled yet: A7c).
//!
//! Every input field is read before anything changes, and one the fake does not model
//! (`assigneeIds`, `projectIds`, `updateMethod: REBASE`) is an error naming it, so a mutation
//! never half-happens. `mergePullRequest` is `PUT pulls/{n}/merge`; `enqueuePullRequest` and
//! `dequeuePullRequest` go through the queue's own model (GitHub has no REST route for it), and
//! a mismatched `expectedHeadOid` is refused in GitHub's words, as REST's `sha` is.
//! `enablePullRequestAutoMerge` is refused as GitHub refuses it in a repo that does not allow
//! auto-merge, and on a base no rule protects; past those it, and `disablePullRequestAutoMerge`,
//! are not modelled and say why.

use std::rc::Rc;

use serde_json::{Value, json};

use super::exec::{Args, Cx, Fail, Out};
use super::resolve::{Obj, map, no_node, node};

/// Why the fake does not set a pull request to merge itself: GitHub refuses one on a pull
/// request that is already clean ("in clean status"), and has it merge itself only once required
/// checks pass, and the fake has no required check to wait on.
const AUTO_MERGE_UNMODELLED: &str =
    "auto-merge: the fake has no required checks for a pull request to wait on";

/// GitHub's refusal of `enablePullRequestAutoMerge` in a repo whose "allow auto-merge" setting
/// is off. Unverified against a capture (A7c): purlis's adapter reads the setting first and
/// never asks there.
pub(super) const AUTO_MERGE_NOT_ALLOWED: &str =
    "Pull request Auto merge is not allowed for this repository";

/// GitHub's refusal of `enablePullRequestAutoMerge` on a pull request whose base no branch
/// protection rule or ruleset protects, so nothing could hold the merge back: the forge-live run
/// read it on github.com on 2026-12-09 (run 48237526748, a per-run base under `live/`).
pub(super) const AUTO_MERGE_UNPROTECTED: &str =
    "Pull request Protected branch rules not configured for this branch";

pub(crate) fn field(cx: &Cx<'_>, name: &str, args: &Args) -> Result<Out, Fail> {
    if name == "disablePullRequestAutoMerge" {
        let _ = args.get("input");
        return Err(Fail::NotModelled(AUTO_MERGE_UNMODELLED.to_owned()));
    }
    if name == "enablePullRequestAutoMerge" {
        return enable_auto_merge(cx, &args.object("input"));
    }
    let input = args.object("input");
    let client = input.get("clientMutationId").clone();
    let mut payload = match name {
        "createPullRequest" => create_pull_request(cx, &input)?,
        "createIssue" => create_issue(cx, &input)?,
        "updatePullRequest" => update_pull_request(cx, &input)?,
        "updatePullRequestBranch" => update_pull_request_branch(cx, &input)?,
        "markPullRequestReadyForReview" => mark_ready(cx, &input)?,
        "addComment" => add_comment(cx, &input)?,
        "closePullRequest" => close_pull_request(cx, &input)?,
        "mergePullRequest" => merge_pull_request(cx, &input)?,
        "enqueuePullRequest" => enqueue_pull_request(cx, &input)?,
        "dequeuePullRequest" => dequeue_pull_request(cx, &input)?,
        _ => return Err(Fail::NoResolver),
    };
    payload.push(("clientMutationId", Out::Leaf(client)));
    Ok(map(payload))
}

/// Whether every input field sent was read: nothing changes before this holds.
fn all_read(input: &Args) -> Result<(), Fail> {
    let unread = input.unread();
    if unread.is_empty() {
        Ok(())
    } else {
        Err(Fail::NotModelled(format!(
            "input {{{}}}",
            unread.join(", ")
        )))
    }
}

/// The pull request input field `key` names, by its id.
fn pull_request(cx: &Cx<'_>, input: &Args, key: &str) -> Result<u64, Fail> {
    let id = input.str(key).unwrap_or_default();
    match node(cx, id) {
        Some(Obj::Pull(n)) => Ok(n),
        _ => Err(no_node(id)),
    }
}

/// `method` on REST's `path` under `repos/acme/app/`, with `body`: its JSON, or its refusal as
/// GraphQL words one.
fn rest(cx: &Cx<'_>, method: &str, path: &str, body: &Value) -> Result<Value, Fail> {
    let url = format!("https://api.github.com/repos/acme/app/{path}");
    let reply = cx
        .forge
        .github_rest(method, &url, body.to_string().as_bytes())
        .ok_or(Fail::NoResolver)?;
    cx.pulls.borrow_mut().clear();
    let json: Value = serde_json::from_slice(&reply.body).unwrap_or(Value::Null);
    match reply.status {
        200..=299 => Ok(json),
        404 => Err(Fail::NotFound(format!("Could not resolve {path}"))),
        _ => Err(Fail::Unprocessable(refusal(&json))),
    }
}

/// A REST refusal as one line: a `custom` error's own message, else the field and code
/// GitHub named. Unverified past the `custom` messages: waits for a capture (A7c).
fn refusal(json: &Value) -> String {
    let first = &json["errors"][0];
    if let Some(message) = first["message"].as_str() {
        return message.to_owned();
    }
    if let (Some(field), Some(code)) = (first["field"].as_str(), first["code"].as_str()) {
        return format!("{field} is {code}");
    }
    json["message"].as_str().unwrap_or_default().to_owned()
}

fn pull_payload(n: u64) -> Vec<(&'static str, Out)> {
    vec![("pullRequest", Out::Obj(Obj::Pull(n)))]
}

fn create_pull_request(cx: &Cx<'_>, input: &Args) -> Result<Vec<(&'static str, Out)>, Fail> {
    for key in ["repositoryId", "headRepositoryId"] {
        if let Some(id) = input.str(key)
            && !matches!(node(cx, id), Some(Obj::Repo))
        {
            return Err(no_node(id));
        }
    }
    let mut body = json!({
        "base": input.get("baseRefName"),
        "head": input.get("headRefName"),
        "title": input.get("title"),
    });
    if let Some(text) = input.str("body") {
        body["body"] = json!(text);
    }
    if let Some(draft) = input.bool("draft") {
        body["draft"] = json!(draft);
    }
    // It matters only for a fork's head, and the fake has no forks.
    let _ = input.get("maintainerCanModify");
    all_read(input)?;
    let made = rest(cx, "POST", "pulls", &body)?;
    Ok(pull_payload(made["number"].as_u64().unwrap_or_default()))
}

fn update_pull_request(cx: &Cx<'_>, input: &Args) -> Result<Vec<(&'static str, Out)>, Fail> {
    let n = pull_request(cx, input, "pullRequestId")?;
    let mut pull = serde_json::Map::new();
    for (graphql, rest) in [
        ("title", "title"),
        ("body", "body"),
        ("baseRefName", "base"),
    ] {
        if let Some(value) = input.str(graphql) {
            pull.insert(rest.to_owned(), json!(value));
        }
    }
    if let Some(state) = input.str("state") {
        pull.insert("state".to_owned(), json!(state.to_ascii_lowercase()));
    }
    let _ = input.get("maintainerCanModify");
    let issue = labels_and_milestone(cx, input)?;
    all_read(input)?;
    // The mutation never half-happens: REST refuses the first patch only for a base that names
    // no branch, which it checks before it changes anything, and the second only for a milestone
    // that is not there, which `labels_and_milestone` has already resolved.
    if !pull.is_empty() {
        rest(cx, "PATCH", &format!("pulls/{n}"), &Value::Object(pull))?;
    }
    if !issue.is_empty() {
        rest(cx, "PATCH", &format!("issues/{n}"), &Value::Object(issue))?;
    }
    Ok(pull_payload(n))
}

/// `labelIds` and `milestoneId` as REST's issue fields `labels` and `milestone`, each id
/// checked; an empty `assigneeIds` or `projectIds` read, as it changes nothing in a fake where
/// nothing is assigned or on a project.
fn labels_and_milestone(cx: &Cx<'_>, input: &Args) -> Result<serde_json::Map<String, Value>, Fail> {
    let mut issue = serde_json::Map::new();
    if let Some(ids) = input.strs("labelIds") {
        let mut names = Vec::new();
        for id in &ids {
            match node(cx, id) {
                Some(Obj::Label(name)) => names.push(name),
                _ => return Err(no_node(id)),
            }
        }
        issue.insert("labels".to_owned(), json!(names));
    }
    if input.has("milestoneId") {
        let milestone = match input.str("milestoneId") {
            None => Value::Null,
            Some(id) => match node(cx, id) {
                Some(Obj::Milestone(m)) => json!(m),
                _ => return Err(no_node(id)),
            },
        };
        issue.insert("milestone".to_owned(), milestone);
    }
    for key in ["assigneeIds", "projectIds", "projectV2Ids"] {
        if input.strs_unread(key).is_some_and(|ids| ids.is_empty()) {
            let _ = input.get(key);
        }
    }
    Ok(issue)
}

fn create_issue(cx: &Cx<'_>, input: &Args) -> Result<Vec<(&'static str, Out)>, Fail> {
    let id = input.str("repositoryId").unwrap_or_default();
    if !matches!(node(cx, id), Some(Obj::Repo)) {
        return Err(no_node(id));
    }
    let mut body = labels_and_milestone(cx, input)?;
    body.insert("title".to_owned(), input.get("title").clone());
    if let Some(text) = input.str("body") {
        body.insert("body".to_owned(), json!(text));
    }
    all_read(input)?;
    let made = rest(cx, "POST", "issues", &Value::Object(body))?;
    let n = made["number"].as_u64().unwrap_or_default();
    Ok(vec![("issue", Out::Obj(Obj::Issue(n)))])
}

fn update_pull_request_branch(cx: &Cx<'_>, input: &Args) -> Result<Vec<(&'static str, Out)>, Fail> {
    let n = pull_request(cx, input, "pullRequestId")?;
    match input.str("updateMethod") {
        None | Some("MERGE") => {}
        Some(other) => return Err(Fail::NotModelled(format!("updateMethod: {other}"))),
    }
    let mut body = json!({});
    if let Some(sha) = input.str("expectedHeadOid") {
        body["expected_head_sha"] = json!(sha);
    }
    all_read(input)?;
    rest(cx, "PUT", &format!("pulls/{n}/update-branch"), &body)?;
    Ok(pull_payload(n))
}

fn mark_ready(cx: &Cx<'_>, input: &Args) -> Result<Vec<(&'static str, Out)>, Fail> {
    let n = pull_request(cx, input, "pullRequestId")?;
    all_read(input)?;
    let now = cx.forge.clock.now();
    let marked = cx.forge.model().github.ready_for_review(n, now);
    cx.pulls.borrow_mut().clear();
    marked.map_err(Fail::Unprocessable)?;
    Ok(pull_payload(n))
}

fn add_comment(cx: &Cx<'_>, input: &Args) -> Result<Vec<(&'static str, Out)>, Fail> {
    let id = input.str("subjectId").unwrap_or_default();
    let (n, subject) = match node(cx, id) {
        Some(Obj::Pull(n)) => (n, Obj::Pull(n)),
        Some(Obj::Issue(n)) => (n, Obj::Issue(n)),
        _ => return Err(no_node(id)),
    };
    let body = json!({ "body": input.get("body") });
    all_read(input)?;
    let made = rest(cx, "POST", &format!("issues/{n}/comments"), &body)?;
    let comment = made["id"].as_u64().unwrap_or_default();
    let place = cx
        .forge
        .model()
        .github
        .items
        .get(&n)
        .map_or(0, |i| i.comments.len());
    let node = Out::Obj(Obj::Comment {
        number: n,
        id: comment,
    });
    Ok(vec![
        ("commentEdge", Out::Obj(Obj::Edge(place, Rc::new(node)))),
        ("subject", Out::Obj(subject)),
    ])
}

fn close_pull_request(cx: &Cx<'_>, input: &Args) -> Result<Vec<(&'static str, Out)>, Fail> {
    let n = pull_request(cx, input, "pullRequestId")?;
    all_read(input)?;
    rest(
        cx,
        "PATCH",
        &format!("pulls/{n}"),
        &json!({"state": "closed"}),
    )?;
    Ok(pull_payload(n))
}

/// `mergePullRequest`: `PUT pulls/{n}/merge`, with the headline and body as the commit's title
/// and message, and `expectedHeadOid` as its `sha`.
fn merge_pull_request(cx: &Cx<'_>, input: &Args) -> Result<Vec<(&'static str, Out)>, Fail> {
    let n = pull_request(cx, input, "pullRequestId")?;
    let mut body = json!({});
    for (graphql, rest) in [
        ("commitHeadline", "commit_title"),
        ("commitBody", "commit_message"),
        ("expectedHeadOid", "sha"),
    ] {
        if let Some(value) = input.str(graphql) {
            body[rest] = json!(value);
        }
    }
    // `MERGE` where it is not sent, as the schema's default.
    body["merge_method"] = json!(
        input
            .str("mergeMethod")
            .unwrap_or("MERGE")
            .to_ascii_lowercase()
    );
    // The author's email is the committer's identity on GitHub; the fake has the one.
    if input.has("authorEmail") {
        return Err(Fail::NotModelled("input {authorEmail}".to_owned()));
    }
    all_read(input)?;
    rest(cx, "PUT", &format!("pulls/{n}/merge"), &body)?;
    let mut payload = pull_payload(n);
    payload.push(("actor", Out::Obj(Obj::User)));
    Ok(payload)
}

/// `enqueuePullRequest`: the pull request joins its base's queue, only while its head is
/// `expectedHeadOid`.
fn enqueue_pull_request(cx: &Cx<'_>, input: &Args) -> Result<Vec<(&'static str, Out)>, Fail> {
    let n = pull_request(cx, input, "pullRequestId")?;
    let expected = input.str("expectedHeadOid").map(str::to_owned);
    // Jumping the queue is not modelled: it would put the entry first.
    if input.bool("jump") == Some(true) {
        let _ = input.get("jump");
        return Err(Fail::NotModelled("input {jump: true}".to_owned()));
    }
    let _ = input.get("jump");
    all_read(input)?;
    let made = cx.forge.queue_enqueue(n, expected.as_deref());
    cx.pulls.borrow_mut().clear();
    let view = made.map_err(Fail::Unprocessable)?;
    Ok(vec![(
        "mergeQueueEntry",
        Out::Obj(Obj::QueueEntry(Rc::new(view))),
    )])
}

/// `enablePullRequestAutoMerge`: refused in GitHub's words where the repo does not allow
/// auto-merge or no rule protects the pull request's base; anywhere else it is not modelled.
fn enable_auto_merge(cx: &Cx<'_>, input: &Args) -> Result<Out, Fail> {
    let n = pull_request(cx, input, "pullRequestId")?;
    let expected = input.str("expectedHeadOid").map(str::to_owned);
    for key in [
        "mergeMethod",
        "commitHeadline",
        "commitBody",
        "authorEmail",
        "clientMutationId",
    ] {
        let _ = input.get(key);
    }
    all_read(input)?;
    let (allowed, base, head) = {
        let model = cx.forge.model();
        let pull = model.github.items[&n]
            .pull
            .as_ref()
            .expect("a pull request id names a pull request");
        (
            model.github.auto_merge_allowed,
            pull.base.clone(),
            pull.head_sha.clone(),
        )
    };
    if expected.is_some_and(|sha| sha != head) {
        return Err(Fail::NotModelled(
            "auto-merge: an expectedHeadOid that is not the head".to_owned(),
        ));
    }
    if !allowed {
        return Err(Fail::Unprocessable(AUTO_MERGE_NOT_ALLOWED.to_owned()));
    }
    let protected =
        cx.forge.is_protected(&base) || cx.forge.model().github.queue_required.contains(&base);
    if !protected {
        return Err(Fail::Unprocessable(AUTO_MERGE_UNPROTECTED.to_owned()));
    }
    Err(Fail::NotModelled(AUTO_MERGE_UNMODELLED.to_owned()))
}

/// `dequeuePullRequest`: the pull request (its `id`) leaves its queue.
fn dequeue_pull_request(cx: &Cx<'_>, input: &Args) -> Result<Vec<(&'static str, Out)>, Fail> {
    let n = pull_request(cx, input, "id")?;
    all_read(input)?;
    let left = cx.forge.queue_dequeue(n);
    cx.pulls.borrow_mut().clear();
    let view = left.map_err(Fail::Unprocessable)?;
    Ok(vec![(
        "mergeQueueEntry",
        Out::Obj(Obj::QueueEntry(Rc::new(view))),
    )])
}
