// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A pool chat's push, made from this machine** (#10175): the runner's own push failed (the
//! forge out of its reach, a scan that ran out of time, a refusal), and its host handed the same
//! `purlis worktree push` on to this window. The window makes no branch folder for a chat on a
//! pool and runs no other git for it, but it keeps every branch of the runner's under
//! `refs/remotes/<pool>/<branch>` (#2046, #9796), so it pushes that.
//!
//! - **Only the branch purlis cut for the task**: the ask's workspace, repo and folder must be
//!   the ones the task's dispatch record names (`crate::dispatches::cut_for`), and the branch
//!   pushed is the record's, never one the chat named.
//! - **Only through the task's own forge route**, the one this window made for it at its start
//!   (`crate::forgeroute::git_route`), so its policy, push gate and held CI-file check decide,
//!   and the push has no more than the same chat would have had here (the ruling of 2026-12-21
//!   on #10175). A chat with no route is refused with the usual sentence. The route records the
//!   branch as the task's own, so its `gh pr create` on the runner is let through.
//! - **The usual scan and checks**, in the core (`purlis_core::pieceupdate::push_from_a_runner`).
//! - **Both chats are told**: the task in its answer, and the chat that dispatched it on its
//!   next turn (`purlis_core::handback::Answered::PushedFromHere`), with the branch and the
//!   commit.

use purlis_core::hookwire::{Answer, GitAsk, GitWork};

use crate::planes::Held;

/// The answer to `ask`, a push of chat `ask.chat` on pool `pool`.
pub(crate) fn answer(held: &Held, ask: &GitAsk, pool: &str) -> Answer {
    let GitWork::WorktreePush { repo, piece, .. } = &ask.work else {
        return crate::gitbroker::refused_on_a_runner(pool);
    };
    let Some(cut) = crate::dispatches::cut_for(held, ask.chat) else {
        return no(format!(
            "this chat runs on pool {pool}'s runner and its push there did not go, and purlis \
             pushes from this machine only a branch it cut for a dispatched task. This chat is \
             not one, so nothing was pushed. Ask the person to push it"
        ));
    };
    let tree = &cut.worktree;
    if cut.workspace.as_deref() != Some(ask.workspace.as_str())
        || tree.repo != *repo
        || tree.piece != *piece
    {
        return no(format!(
            "purlis pushes from this machine only the branch folder it cut for this task, \
             {} · {}, and this push named another, so nothing was pushed",
            tree.repo, tree.piece
        ));
    }
    let branch = tree.branch.clone().unwrap_or_else(|| tree.piece.clone());
    let isolation = match route(held, ask) {
        Ok(isolation) => isolation,
        Err(why) => return no(why),
    };
    let from = purlis_core::pieceupdate::FromARunner {
        root: held.root(),
        ws: &ask.workspace,
        repo,
        pool,
        branch: &branch,
    };
    let answered = purlis_core::gitbroker::push_from_a_runner(&from, &isolation);
    if let Some(sent) = &answered.pushed {
        tell_the_dispatcher(held, &cut, pool, &branch, sent);
    }
    tracing::info!(
        "purlis: chat {} on pool {pool} asked the app to push {repo} {branch} from here: {}",
        ask.chat,
        if answered.pushed.is_some() {
            "pushed"
        } else {
            "not pushed"
        }
    );
    answered.answer
}

/// The isolation the push runs under: the operator's, through chat `ask.chat`'s own forge route.
#[cfg(feature = "forge-wiring")]
fn route(held: &Held, ask: &GitAsk) -> Result<purlis_core::worktree::git::Isolated, String> {
    let session = crate::forgeroute::ChatSession::new(held.root(), ask.chat);
    match crate::gitbroker::route_for(&ask.work, crate::forgeroute::git_route(&session), &|| {
        crate::forgeaccounts::config_root()
            .ok()
            .map(|config_root| purlis_core::forgelock::no_route_in(held.root(), &config_root))
    })? {
        Some(route) => Ok(crate::gitbroker::isolation().through_route(route)),
        None => Err(purlis_core::gitbroker::NO_ROUTE.to_owned()),
    }
}

/// A build without the forge's wiring has no route for any chat: nothing is pushed for one.
#[cfg(not(feature = "forge-wiring"))]
fn route(_: &Held, _: &GitAsk) -> Result<purlis_core::worktree::git::Isolated, String> {
    Err(purlis_core::gitbroker::NO_ROUTE.to_owned())
}

/// The chat that dispatched the task is told, on its next turn, that its branch was pushed from
/// here, naming the branch and the commit. Nothing where that chat is not open.
fn tell_the_dispatcher(
    held: &Held,
    cut: &crate::dispatches::CutFor,
    pool: &str,
    branch: &str,
    sent: &str,
) {
    let Some(asker) = cut.asker else {
        return;
    };
    let task = cut.task.clone().unwrap_or_else(|| branch.to_owned());
    crate::handoff::tell_chat(
        held,
        asker,
        task,
        purlis_core::handback::Answered::PushedFromHere,
        &format!(
            "{} {branch} at {sent}, as this machine fetched it from {pool}'s runner",
            cut.worktree.repo
        ),
    );
}

fn no(why: String) -> Answer {
    Answer::No { why }
}
