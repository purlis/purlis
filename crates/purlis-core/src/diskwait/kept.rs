// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A waiting task as `reopen.json` keeps it**, in its `waiting_for_disk` list. Read back held to
//! the shapes purlis writes, as a chat there is: an entry that is not one is dropped, and never
//! names a folder, a clone or a branch purlis would not.

use serde::{Deserialize, Serialize};

use super::Waiting;
use crate::contain::{repo_name_ok, workspace_name_ok};
use crate::dispatchplace::Repo;
use crate::reopen::{a_ulid, chat_from_json, chat_to_json};
use crate::worktree::name::branch_name_ok;

#[derive(Serialize, Deserialize)]
struct OnDisk {
    /// As [`crate::reopen`] writes a chat.
    chat: serde_json::Value,
    id: String,
    brief: String,
    message: String,
    repo: RepoOnDisk,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    start: Option<String>,
    since: jiff::Timestamp,
}

#[derive(Serialize, Deserialize)]
struct RepoOnDisk {
    workspace: String,
    repo: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    piece: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    from_default: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    on: Option<String>,
}

/// `task`, as the record keeps it. The answer that passed it a start without the sandbox is left
/// out ([`Waiting::passed`]).
pub fn to_json(task: &Waiting) -> serde_json::Value {
    serde_json::to_value(OnDisk {
        chat: chat_to_json(&task.chat),
        id: task.id.clone(),
        brief: task.brief.clone(),
        message: task.message.clone(),
        repo: RepoOnDisk {
            workspace: task.repo.workspace.clone(),
            repo: task.repo.repo.clone(),
            piece: task.repo.piece.clone(),
            from_default: task.repo.from_default,
            on: task.repo.on.clone(),
        },
        start: task.start.clone(),
        since: task.since,
    })
    .unwrap_or(serde_json::Value::Null)
}

/// [`to_json`] read back; `None` where it is not a task purlis would have written.
pub fn from_json(value: serde_json::Value) -> Option<Waiting> {
    let read: OnDisk = serde_json::from_value(value).ok()?;
    let chat = chat_from_json(read.chat)?;
    // It has a number and a name, and a chat asked for it.
    let whole = chat.number.is_some_and(|number| number > 0)
        && chat.label.is_some()
        && chat.from.is_some()
        && chat.profile.is_some();
    let repo = read.repo;
    let names = workspace_name_ok(&repo.workspace)
        && repo_name_ok(&repo.repo)
        && repo.piece.as_deref().is_none_or(workspace_name_ok)
        && repo
            .on
            .as_deref()
            .is_none_or(|on| branch_name_ok(on).is_ok());
    if !whole || !names || crate::handoff::bad_message(&read.message).is_some() {
        return None;
    }
    Some(Waiting {
        chat,
        id: a_ulid(&read.id)?,
        brief: read.brief,
        message: read.message,
        repo: Repo {
            workspace: repo.workspace,
            repo: repo.repo,
            piece: repo.piece,
            from_default: repo.from_default,
            on: repo.on,
        },
        start: read
            .start
            .filter(|token| crate::dispatchstart::well_formed(token)),
        passed: None,
        since: read.since,
    })
}
