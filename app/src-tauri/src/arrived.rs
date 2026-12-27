// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The app's half of [`purlis_core::sandbox::arrived`]: when a sandboxed chat's turn ends, what
//! has appeared in its folders is looked at, off the hook channel's thread and the window's, so a
//! turn's end is never held up by it. The Inbox reads what it found from the core's record
//! ([`crate::alerts`]).
//!
//! A chat on a runner or a native host is looked at there, and what that host found is kept in the
//! same record as the window reads it from the host's event log ([`heard`], #10542).

use std::path::Path;
use std::sync::Arc;

use purlis_core::sandbox::arrived;
pub use purlis_core::sandbox::arrived::looks::began;
#[cfg(test)]
pub use purlis_core::sandbox::arrived::looks::recorded;

use crate::planes::Held;

/// **Chat `chat`'s turn has ended.** A chat with no record is one with no sandbox, and its look
/// finds that and ends.
pub fn turn_ended(held: &Arc<Held>, chat: u32) {
    let Some(id) = held.chats().id_of(chat) else {
        return;
    };
    let weak = Arc::downgrade(held);
    let name = held.chats().shown_name(chat);
    arrived::looks::turn_ended(&id, {
        let id = id.clone();
        move || {
            if let Some(held) = weak.upgrade() {
                look(&held, chat, &id, name.as_deref());
            }
        }
    });
}

/// One look, its finding in the audit. A look that fails says so in the log: it tells the person
/// nothing, and the next turn's looks again.
fn look(held: &Held, chat: u32, id: &str, name: Option<&str>) {
    match arrived::look(held.root(), id, name) {
        Ok(Some(looked)) if looked.says_anything() => {
            if let Err(why) = held.hooks().record_arrived(held.root(), chat, &looked) {
                tracing::warn!("purlis: what appeared in chat {chat}'s folders: {why}");
            }
        }
        Ok(_) => {}
        Err(why) => tracing::warn!("purlis: chat {chat}'s folders were not looked at ({why})"),
    }
}

/// **What the look of `pool`'s runner found in a chat's folders there** (#10542), kept for the Inbox
/// of the project at `root`, where it is that project's: a link tells each project held on it
/// every line. `name` is what the window calls the chat, where it has it. The chat may be closed
/// by now, and what was found is told all the same. The finding stays in the runner's event log
/// alone, never copied into this machine's (ADR 0078 §7). Answers why, where it is this project's,
/// or may be, and was not kept.
pub fn heard(
    root: &Path,
    pool: Option<&str>,
    name: Option<&str>,
    found: &arrived::relayed::Relayed,
) -> Result<(), String> {
    if held_as(root)? != found.project {
        return Ok(());
    }
    found
        .keep(root, pool, name)
        .or(Ok(()))
        .map_err(|why: std::io::Error| {
            format!(
                "what appeared in the folders of chat {} on a runner was not kept: {why}",
                found.chat
            )
        })
}

/// **Lines of `pool`'s runner's log were not kept for this window to read** (#10542): what a look
/// found may have been among them, so each of `chats`, those the window has on that pool by id and
/// name, is told of as one whose check is incomplete.
pub fn missed(root: &Path, pool: Option<&str>, chats: &[(String, String)]) -> Result<(), String> {
    if chats.is_empty() || cfg!(all()) {
        return Ok(());
    }
    let project = held_as(root)?;
    for (chat, name) in chats {
        arrived::relayed::Relayed::not_known(chat.clone(), project.clone())
            .keep(root, pool, Some(name))
            .map_err(|why| format!("that chat {chat}'s check is incomplete was not kept: {why}"))?;
    }
    Ok(())
}

/// The id a session host holds the project at `root` by.
fn held_as(root: &Path) -> Result<String, String> {
    purlis_core::scaffold::planefile::id_to_hold_by(root)
        .map_err(|why| format!("this project's id could not be read: {why}"))
}

#[cfg(test)]
mod tests;
