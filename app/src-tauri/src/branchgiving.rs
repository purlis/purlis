// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What the app does around a give of a branch** (#10674): who is told of one, what ends the line
//! of one purlis stopped in the middle of, and what frees the branch for the task it is to go to. The
//! give itself is [`crate::forgeroute`]'s, which has the giver's route.
//!
//! **A give's line in its giver's enforcement log has exactly one ending**: `given` where the record
//! of pushes has the give, `not given` otherwise. It is written once the person's Update is kept, so
//! one that is not kept leaves the line for the next launch ([`complete_at_launch`]).

use std::cell::RefCell;
use std::path::Path;
use std::sync::{Arc, PoisonError};

use purlis_core::askoutcome::{About, Answer, Outcome};
use purlis_core::dispatchplace::Repo;
use purlis_core::enforcement::{self, Logged, LoggedGive};
use purlis_core::forge::branchfree::{self, Freed};
use purlis_core::forge::branchgive::Said;
use purlis_core::forge::createdbranches;
use purlis_core::worktree::git::Isolated;

use crate::carriedmerges::name_of;
use crate::planes::Held;

/// **The person and the chat it went to are told of the give `give`**, which chat `giver` made:
/// whether the person's Update is kept. Answers what the giver is told too.
pub(crate) fn tell(held: &Held, giver: &str, give: &LoggedGive<'_>) -> (bool, String) {
    let (by, owner, receiver) = (
        name_of(held, giver),
        name_of(held, give.from),
        name_of(held, give.to),
    );
    let said = Said {
        giver: by.as_deref(),
        owner: owner.as_deref(),
        receiver: receiver.as_deref(),
        repo: give
            .repo
            .split_once('/')
            .map_or(give.repo, |(_, path)| path),
        branch: give.branch,
        tip: give.tip,
    };
    let session = held.chats().session_of_id(giver);
    let kept = held.tell_question_update(said.update(session, crate::sandboxing::now_secs()));
    if let Some(receiver) = held.chats().session_of_id(give.to) {
        held.chats().tell_outcome(
            receiver,
            Outcome {
                about: About::GivenBranch {
                    branch: give.branch.to_owned(),
                    by: by.clone(),
                },
                answer: Answer::Given {
                    at: give.tip.to_owned(),
                },
            },
        );
    }
    (kept, said.to_the_giver())
}

/// Writes how `give`, chat `giver`'s, ended.
pub(crate) fn end(root: &Path, giver: &str, give: &LoggedGive<'_>, given: bool) {
    if let Err(why) = enforcement::write_give_ending(root, giver, give, given) {
        tracing::warn!("purlis: how a give ended was not written ({why:?})");
    }
}

/// The give `line` says a chat was to make. `None` for a line of anything else.
fn give_of(line: &Logged) -> Option<LoggedGive<'_>> {
    Some(LoggedGive {
        repo: line.host.as_deref()?,
        repo_id: line.repo_id?,
        branch: line.branch.as_deref()?,
        tip: line.head.as_deref()?,
        from: line.given_from.as_deref()?,
        to: line.given_to.as_deref()?,
    })
}

/// **Every give the last run of purlis left without its ending is ended**, by what the record of
/// pushes says now, and whoever a give that was made had not been told is told. No forge is asked. A
/// record that could not be read for now leaves the line for the next launch.
pub(crate) fn complete_at_launch(held: &Arc<Held>) {
    let Some((opened, config_root)) = held
        .merge_holds()
        .opened_at
        .zip(held.merge_holds().records_in())
    else {
        return;
    };
    let _one = held
        .merge_holds()
        .ending
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let mut lines = crate::policypress::logged_at(held.root()).0;
    lines.retain(|line| line.ending.is_none() && was_before(&line.at, opened));
    for line in lines.iter().rev() {
        let Some(give) = give_of(line) else {
            continue;
        };
        let Some(given) = was_given(&config_root, &line.chat, &give) else {
            continue;
        };
        if given && !tell(held, &line.chat, &give).0 {
            tracing::warn!("purlis: that a branch was given was not kept in the Inbox");
            continue;
        }
        end(held.root(), &line.chat, &give, given);
    }
}

/// Whether a line written at `at` is an earlier run's, and not one this run, which opened the project
/// in second `opened`, may be writing the ending of now. One of that very second may be either, so it
/// is left for the next launch.
fn was_before(at: &str, opened: u64) -> bool {
    crate::carriedmerges::secs_of(at).is_some_and(|at| at < opened)
}

/// Whether the record of pushes has `give`, chat `giver`'s. A damaged one makes no owner, so it was
/// not. `None` where the record could not be read for now.
fn was_given(config_root: &Path, giver: &str, give: &LoggedGive<'_>) -> Option<bool> {
    let host = give.repo.split_once('/')?.0;
    match createdbranches::owner_line_read(config_root, host, give.repo_id, give.branch) {
        Ok(owner) => Some(owner.is_some_and(|owner| {
            owner.was_given_it()
                && owner.chat == give.to
                && owner
                    .given()
                    .is_some_and(|given| given.by == giver && given.from == give.from)
        })),
        Err(why) if why.kind() == std::io::ErrorKind::InvalidData => Some(false),
        Err(why) => {
            tracing::warn!("purlis: whether a branch was given could not be read: {why}");
            None
        }
    }
}

/// **What may take an ended task's folder off the branch a dispatch named** ([`branchfree::freed`]):
/// for chat `asker`'s dispatch into `repo`. What it freed is left in `freed`.
pub(crate) fn frees<'a>(
    held: &'a Held,
    asker: Option<&'a str>,
    repo: &'a Repo,
    isolation: &'a Isolated,
    freed: &'a RefCell<Option<Freed>>,
) -> impl Fn(&Path, &str) -> Result<(), String> + 'a {
    move |tree, forge_at| {
        let branch = repo.on.as_deref().ok_or_else(String::new)?;
        let config_root = held.merge_holds().records_in().ok_or_else(String::new)?;
        let open = held.chats().recorded_chats();
        let moving = held.merge_holds().moving();
        let wanted = branchfree::Wanted {
            root: held.root(),
            config_root: &config_root,
            asker,
            repo,
            open: Some(&open),
            no_push: &|host, port, path, oid| {
                let held_off = moving.given(host, port, path, oid)?;
                (!moving.moves(host, port, path, oid)).then(|| Box::new(held_off) as Box<_>)
            },
            isolation,
        };
        *freed.borrow_mut() = Some(branchfree::freed(&wanted, tree, branch, forge_at)?);
        Ok(())
    }
}

/// The person is told that `freed`, the folder that had `branch` of `repo`, was taken off it for a
/// dispatch of chat `asker`, which got its folder where `cut`.
pub(crate) fn tell_freed(held: &Held, asker: u32, on: (&str, &str), cut: bool, freed: &Freed) {
    let name = held.chats().shown_name(asker);
    let now = crate::sandboxing::now_secs();
    if !held.tell_question_update(freed.update(on, cut, name.as_deref(), Some(asker), now)) {
        tracing::warn!("purlis: that a folder was taken off its branch was not kept in the Inbox");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_of_the_second_the_project_opened_in_is_left_for_the_next_launch() {
        let opened = crate::carriedmerges::secs_of("2027-01-02T10:00:05Z").expect("a time");
        assert!(was_before("2027-01-02T10:00:04.9Z", opened));
        assert!(!was_before("2027-01-02T10:00:05.1Z", opened));
        assert!(!was_before("2027-01-02T10:00:06Z", opened));
        assert!(!was_before("not a time", opened));
    }
}
