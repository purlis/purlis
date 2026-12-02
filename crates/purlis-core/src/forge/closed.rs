// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A repo's closed list** (R-211, R-212; design §4.1, C21): one page of the requests that
//! closed lately, newest update first, which tells purlis of a merge without asking per branch.
//!
//! The request is built once, as a [`Call`], so the merge watch can send it through the
//! account's transport like any poll, with the ETag store making it conditional, and read the
//! reply with [`read`]: [`super::backend::Requests::recently_closed`] is the two together.
//!
//! - **GitHub**: `GET repos/{o}/{r}/pulls?state=closed&sort=updated&direction=desc&per_page=100`.
//!   A request is the repo's own when its head repository is the base's; a fork's is not, even in
//!   the same organisation, and a deleted fork has no head repository.
//! - **GitLab**: `GET projects/{p}/merge_requests?state=all&order_by=updated_at&sort=desc&per_page=100`,
//!   as `by_head` asks every state, kept here to merged and closed. A request is the project's
//!   own when its source project is its target, as `by_head` reads it. Given a time, the request
//!   adds `updated_after`; GitLab honouring it is unverified (D6.15), so the paging rule (C3.2)
//!   stays the fallback, and a GitLab that ignores it still lists every merge.
//!
//! **It fails closed.** A reply that failed, that is not a list, or that holds an entry without
//! its number, branch or time is an error, never an empty or shortened list: "nothing closed"
//! is an answer only the forge gives. A `304` is [`Polled::Unchanged`], read from the reply's
//! status alone, since the native transport hands back the stored body under it.

use serde_json::Value;

use super::backend::{malformed, read_reply};
use super::pr::{Asking, Closed, Polled};
use super::transport::{Call, Reply};
use super::{ForgeError, Kind, LIST_TIMEOUT, quote};

/// The closed-list request for the repo at `path`, its ETag kept without the page: a `304` is
/// read from its status alone, and a changed page can be megabytes (design §4.5). `since` adds
/// GitLab's `updated_after`; GitHub's list has no such filter, and the paging rule covers what
/// one would. A GitHub path that is not `owner/name` is an error, never a request for some
/// other route.
pub fn call(kind: Kind, path: &str, since: Option<jiff::Timestamp>) -> Result<Call, ForgeError> {
    match kind {
        Kind::GitHub => {
            let Some((owner, name)) = path
                .split_once('/')
                .filter(|(owner, name)| !owner.is_empty() && !name.is_empty())
            else {
                return Err(ForgeError::new(format!(
                    "{path:?} names no GitHub repo: it is not owner/name"
                )));
            };
            Ok(Call::get(
                format!(
                    "repos/{}/{}/pulls?state=closed&sort=updated&direction=desc&per_page=100",
                    quote(owner),
                    quote(name)
                ),
                LIST_TIMEOUT,
            )
            .tag_only())
        }
        Kind::GitLab => {
            let mut api = format!(
                "projects/{}/merge_requests?state=all&order_by=updated_at&sort=desc&per_page=100",
                quote(path)
            );
            // MUTANT (d): since ignored
            if let Some(since) = since.filter(|_| false) {
                api.push_str(&format!("&updated_after={}", quote(&since.to_string())));
            }
            Ok(Call::get(api, LIST_TIMEOUT).tag_only())
        }
    }
}

/// `call` as `asking` sends it: [`Asking::Whole`] with no `If-None-Match`.
pub fn asked(call: Call, asking: Asking) -> Call {
    match asking {
        Asking::IfChanged => call,
        Asking::Whole => call.unconditional(),
    }
}

/// What `kind`'s closed-list `reply` says: `Unchanged` for a `304`, else every closed request
/// of the page in its order. `doing` names the read in an error.
pub fn read(kind: Kind, reply: &Reply, doing: &str) -> Result<Polled<Vec<Closed>>, ForgeError> {
    if !reply.ok() {
        return Err(ForgeError::of(
            reply.failure(),
            format!("{doing} failed: {}", reply.said(kind)),
        ));
    }
    if reply.status == Some(304) {
        return Ok(Polled::Unchanged);
    }
    let page = read_reply(reply).map_err(|e| malformed(kind, reply, doing, &e))?;
    let Some(entries) = page.as_array() else {
        return Err(ForgeError::new(format!(
            "{doing}: the forge answered something other than a list"
        )));
    };
    let mut closed = Vec::with_capacity(entries.len());
    for entry in entries {
        let read = match kind {
            Kind::GitHub => github(entry, doing).map(Some),
            Kind::GitLab => gitlab(entry, doing),
        };
        closed.extend(read?);
    }
    Ok(Polled::Changed(closed))
}

/// An entry's field `what`, or the error that says the forge named none.
fn named<T>(found: Option<T>, entry: &Value, what: &str, doing: &str) -> Result<T, ForgeError> {
    found.ok_or_else(|| {
        let number = entry
            .get("number")
            .or_else(|| entry.get("iid"))
            .map_or_else(|| "?".to_string(), Value::to_string);
        ForgeError::new(format!(
            "{doing}: the forge named no {what} for request {number}"
        ))
    })
}

fn updated_at(entry: &Value, doing: &str) -> Result<jiff::Timestamp, ForgeError> {
    let at = named(entry["updated_at"].as_str(), entry, "update time", doing)?;
    at.parse().map_err(|e| {
        ForgeError::new(format!(
            "{doing}: the forge answered the update time {at:?}: {e}"
        ))
    })
}

/// A GitHub pull request of the page. Every one of `state=closed` is closed or merged.
fn github(entry: &Value, doing: &str) -> Result<Closed, ForgeError> {
    let number = named(entry["number"].as_u64(), entry, "number", doing)?;
    let head_ref = named(
        entry["head"]["ref"].as_str().filter(|r| !r.is_empty()),
        entry,
        "head branch",
        doing,
    )?;
    let base = named(
        entry["base"]["repo"]["full_name"].as_str(),
        entry,
        "base repository",
        doing,
    )?;
    // The branch is the repo's own only when its repository is the base's: a fork's is not, in
    // the same organisation or another, and a deleted fork's head repository is null.
    let own = entry["head"]["repo"]["full_name"]
        .as_str()
        .is_some_and(|head| head.eq_ignore_ascii_case(base));
    Ok(Closed {
        number,
        head_ref: head_ref.to_string(),
        own,
        updated_at: updated_at(entry, doing)?,
    })
}

/// A GitLab merge request of the page, or `None` for one still open or locked.
fn gitlab(entry: &Value, doing: &str) -> Result<Option<Closed>, ForgeError> {
    match named(entry["state"].as_str(), entry, "state", doing)? {
        "merged" | "closed" => {}
        "opened" | "locked" => return Ok(None),
        word => {
            return Err(ForgeError::new(format!(
                "{doing}: the forge answered the state {word:?}"
            )));
        }
    }
    let number = named(entry["iid"].as_u64(), entry, "number", doing)?;
    let head_ref = named(
        entry["source_branch"].as_str().filter(|r| !r.is_empty()),
        entry,
        "source branch",
        doing,
    )?;
    let target = named(
        entry["target_project_id"].as_u64(),
        entry,
        "target project",
        doing,
    )?;
    // A deleted fork's source project may be null or an id no longer there: either is not the
    // project's own.
    let own = entry["source_project_id"].as_u64() == Some(target);
    Ok(Some(Closed {
        number,
        head_ref: head_ref.to_string(),
        own,
        updated_at: updated_at(entry, doing)?,
    }))
}
