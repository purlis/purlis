// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What a removal's record says of it, filled from what is known** (#8165, R-163): who asked,
//! what the forge calls the request, the branch it merged into, and the folder's last commit.
//!
//! - **Who asked is never a default.** The person is named only for their own act in the window,
//!   a chat only where the asker is one, and a terminal only where a terminal asked. Anything
//!   else says why its commits were safe.
//! - **What is not known is left empty**, and the line then says less (`reposmodel::removed`).
//! - **Read before the claims lock**, never under it (R-113): a forge is named by the clone's
//!   `origin`, and a commit is read from git's own files.

use std::path::Path;

use super::{Asked, LastCommit, Mode, RemovedWhy};
use crate::finished::Commits;
use crate::finished::merged::Request;
use crate::piececlaim::Live;
use crate::pieces::Who;
use crate::worktree;

/// **Why a removal `who` asked for outside the window happened, and the asking chat's title**:
/// by that chat, or from a terminal where no chat speaks. A chat whose number is not known is
/// chat 0, which the line says as "a chat".
pub(crate) fn asked_by(who: &Who, live: Option<&[Live]>) -> (RemovedWhy, Option<String>) {
    if who.chat.is_none() && who.session.is_none() {
        return (RemovedWhy::FromTerminal, None);
    }
    let open = live
        .unwrap_or_default()
        .iter()
        .find(|one| who.chat.as_ref() == Some(&one.id));
    let chat = who
        .session
        .as_deref()
        .and_then(|number| number.parse().ok())
        .or_else(|| open.and_then(|one| one.chat))
        .unwrap_or(0);
    let title = open.and_then(|one| one.title.clone());
    (RemovedWhy::ByChat { chat }, title)
}

/// **Why the run `asked` removes a folder on `branch` whose commits stand as `commits`**, and
/// the asking chat's title where a chat asked.
pub(super) fn why(
    plane: &Path,
    asked: &Asked<'_>,
    (folder, branch): (&super::Folder, &str),
    commits: Commits,
) -> (RemovedWhy, Option<String>) {
    let who = asked.asker.who;
    match &asked.mode {
        Mode::You { .. } if who.chat.is_none() && who.session.is_none() => {
            (RemovedWhy::YouRemoved, None)
        }
        Mode::You { .. } | Mode::Prune { .. } => asked_by(who, asked.asker.live),
        Mode::Auto | Mode::Propose | Mode::Fetched { .. } => {
            let forge = || {
                worktree::clone_dir(plane, &folder.ws, &folder.repo)
                    .ok()
                    .and_then(|clone| crate::gitpolicy::forge_for(&clone, plane))
                    .map(|forge| forge.kind.word().to_owned())
                    .unwrap_or_default()
            };
            // The same request the folder was judged by, or none is named.
            let into = |number| match asked.forge.ask(&folder.ws, &folder.repo, branch) {
                Request::Merged {
                    number: same,
                    base: Some(into),
                    ..
                } if same == number => into,
                _ => String::new(),
            };
            (of_commits(commits, forge, into), None)
        }
    }
}

/// Why `commits` were safe, with the request's `forge`, and the branch the request of a number
/// merged `into`: each asked only where the line says it.
fn of_commits(
    commits: Commits,
    forge: impl FnOnce() -> String,
    into: impl FnOnce(u64) -> String,
) -> RemovedWhy {
    match commits {
        Commits::OnBase => RemovedWhy::OnBase,
        Commits::Carried => RemovedWhy::Carried,
        Commits::InHistory => RemovedWhy::InHistory,
        Commits::NoBranch => RemovedWhy::NoBranch,
        Commits::InMergedRequest(number) => RemovedWhy::PrMerged {
            number,
            forge: forge(),
        },
        Commits::InRequestMergedElsewhere(number) => RemovedWhy::MergedElsewhere {
            number,
            into: into(number),
            forge: forge(),
        },
        Commits::InClosedRequestOnOrigin(number) => RemovedWhy::ClosedPushed {
            number,
            forge: forge(),
        },
        Commits::Fetched => RemovedWhy::Fetched,
    }
}

/// **The commit `tip` of `clone`**, its subject and time read from git's files to the limits a
/// row's commit is read to; the id alone where it cannot be read.
pub(crate) fn last_commit(clone: Option<&Path>, tip: &str, limits: &super::Limits) -> LastCommit {
    let read = clone.and_then(|clone| {
        crate::glrefresh::Commits::of(clone, limits.last_commit_bytes)
            .chain_at_most(limits.last_commit_chain)
            .commit(tip)
    });
    LastCommit {
        sha: tip.to_owned(),
        subject: read.as_ref().map(|c| c.subject.clone()).unwrap_or_default(),
        at: read.map(|c| c.at.to_string()).unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests;
