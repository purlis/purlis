// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A waiting task as `reopen.json` keeps it**, in its `waiting_for_disk` list. Read back held to
//! the shapes purlis writes, as a chat there is: an entry that is not one is dropped, and never
//! names a folder, a clone or a branch purlis would not.

use serde::{Deserialize, Serialize};

use super::{LetBy, Waiting};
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
    /// What its first message has before the brief, which it ends with: the brief is written once.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stamp: Option<String>,
    /// Its first message whole, where it does not end with the brief.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    message: Option<String>,
    repo: RepoOnDisk,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    start: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    asking_as: Option<String>,
    let_by: LetBy,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pool: Option<String>,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    branch: Option<String>,
}

/// `task`, as the record keeps it. The answer that passed it a start without the sandbox is left
/// out ([`Waiting::passed`]).
pub fn to_json(task: &Waiting) -> serde_json::Value {
    let stamp = task.message.strip_suffix(&task.brief).filter(|_| {
        !super::broken("a_waiting_task_s_brief_is_written_once_and_its_message_comes_back_whole")
    });
    serde_json::to_value(OnDisk {
        chat: chat_to_json(&task.chat),
        id: task.id.clone(),
        brief: task.brief.clone(),
        stamp: stamp.map(str::to_owned),
        message: stamp.is_none().then(|| task.message.clone()),
        repo: RepoOnDisk {
            workspace: task.repo.workspace.clone(),
            repo: task.repo.repo.clone(),
            piece: task.repo.piece.clone(),
            from_default: task.repo.from_default,
            on: task.repo.on.clone(),
            branch: task.repo.branch.clone(),
        },
        start: task.start.clone(),
        asking_as: task.asking_as.clone(),
        let_by: task.let_by,
        pool: task.pool.clone(),
        since: task.since,
    })
    .unwrap_or(serde_json::Value::Null)
}

/// How many bytes `task` takes of the record's text, which is written with an entry's lines
/// indented by its place in the list.
pub(super) fn bytes(task: &Waiting) -> usize {
    /// Four spaces before each line.
    const INDENT: usize = 4;
    /// The comma and the line break after the entry.
    const AFTER: usize = 2;
    let text = serde_json::to_string_pretty(&to_json(task)).unwrap_or_default();
    text.len() + text.lines().count() * INDENT + AFTER
}

/// [`to_json`] read back; `None` where it is not a task purlis would have written.
pub fn from_json(value: serde_json::Value) -> Option<Waiting> {
    let read: OnDisk = serde_json::from_value(value).ok()?;
    let chat = chat_from_json(read.chat)?;
    let message = match read.message {
        Some(message) => message,
        None => read.stamp? + &read.brief,
    };
    // It has a number and a name, and a chat asked for it.
    let whole = chat.number.is_some_and(|number| number > 0)
        && chat.label.is_some()
        && chat.from.is_some()
        && chat.profile.is_some();
    let repo = read.repo;
    let names = workspace_name_ok(&repo.workspace)
        && repo_name_ok(&repo.repo)
        && repo.piece.as_deref().is_none_or(workspace_name_ok)
        && [&repo.on, &repo.branch]
            .into_iter()
            .flatten()
            .all(|branch| branch_name_ok(branch).is_ok());
    if !whole || !names || crate::handoff::bad_message(&message).is_some() {
        return None;
    }
    Some(Waiting {
        chat,
        id: a_ulid(&read.id)?,
        brief: read.brief,
        message,
        repo: Repo {
            workspace: repo.workspace,
            repo: repo.repo,
            piece: repo.piece,
            from_default: repo.from_default,
            on: repo.on,
            branch: repo.branch,
        },
        start: read
            .start
            .filter(|token| crate::dispatchstart::well_formed(token)),
        passed: None,
        asking_as: read.asking_as,
        let_by: read.let_by,
        pool: read.pool,
        since: read.since,
    })
}
