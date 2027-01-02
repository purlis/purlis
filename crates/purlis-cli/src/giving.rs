// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **`purlis worktree give` and the `worktree_give` tool, in the chat** (#10674): either hands the give
//! to the app that started the chat, over the chat's own hook socket, and says what the app answered.
//! The app alone says who gives, judges the give and records it.

use std::time::Duration;

use purlis_core::forge::branchgive::PUSH_SETTLE_WAIT;
use purlis_core::hookwire::{Answer, Ask, GiveAsk, NOTHING_ANSWERS};

/// How long the app may take: it reads the forge before and after it waits for the pushes on their way.
const GIVEN_WITHIN: Duration = PUSH_SETTLE_WAIT.saturating_add(Duration::from_secs(60));

/// `purlis worktree give <folder> --to <to>`.
pub fn give(folder: String, to: String) -> Result<String, String> {
    asked(GiveAsk {
        chat: 0,
        folder,
        to,
    })
}

/// The `worktree_give` tool.
pub fn by_tool(args: &serde_json::Map<String, serde_json::Value>) -> Result<String, String> {
    asked(purlis_core::chattools::worktree_give_args(args, 0)?)
}

/// `folder` as the app names one: whole where it is a folder here, so that `.` names one too. What is
/// none, such as `<repo>/<piece>`, is the app's to read.
fn whole(folder: String) -> String {
    match std::fs::canonicalize(&folder) {
        Ok(at) if at.is_dir() => at.to_str().map_or(folder, str::to_owned),
        _ => folder,
    }
}

/// The app's answer to `give`, for this chat's number.
fn asked(give: GiveAsk) -> Result<String, String> {
    let give = GiveAsk {
        folder: whole(give.folder),
        ..give
    };
    let answer = crate::brokered::asked(
        |chat| Ask::Give(Box::new(GiveAsk { chat, ..give })),
        GIVEN_WITHIN,
    );
    match answer {
        Ok(Ok(Answer::Said { lines, .. })) => Ok(crate::vouching::text_of(&lines)),
        Ok(Ok(Answer::No { why })) if why != NOTHING_ANSWERS => Err(why),
        Ok(Ok(_)) => Err(
            "Nothing was given: the app that started this chat doesn't give branches. The person \
             can update purlis."
                .to_owned(),
        ),
        Ok(Err(why)) if !crate::brokered::not_taken(&why) => Err(
            "The app didn't answer in time, so purlis can't say whether the branch was given. Give \
             it again: a branch already given is refused, and nothing changes."
                .to_owned(),
        ),
        Ok(Err(_)) | Err(_) => Err(
            "Nothing was given: only the app that started this chat gives a branch, and none \
             answered. A chat started from purlis's window can give one."
                .to_owned(),
        ),
    }
}
