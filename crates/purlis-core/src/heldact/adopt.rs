// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat's branch follows the CI-file push the person approved** (#8273, #8305, #8306, #8309).
//!
//! A held CI-file push is published through the forge's API as **one commit on its base with the
//! tip's tree** ([`super::HeldForge::push_tip`]): blobs, a tree and a commit, so its id is never
//! the tip's. The chat's clone has the tip and not that commit, so its next push would be refused
//! as no fast-forward, and only a force push from the person's terminal got out. After the
//! person's press, the app brings the chat's branch to the published commit, in two steps:
//!
//! 1. [`published_as_approved`], **in the quarantine**, which only purlis writes: the published
//!    commit is fetched from the forge, and it is taken only where **its tree is the tree of the
//!    tip the person approved**, and each of its parents is in that tip's history. Anything else
//!    is not adopted and nothing moves: a tree the person did not approve never reaches a chat's
//!    branch, and the chat is not recorded as the branch's owner at it.
//! 2. [`follow_published`], **in the chat's clone**: the published commit's object, read from the
//!    quarantine, is written there by `git hash-object`, which hashes it again (an id that comes
//!    out otherwise is refused), and the branch is moved to it **only from the approved tip**, by
//!    one `update-ref` that names the old value. Nothing is checked out: the tree is the same, so
//!    the branch folder's index and its working tree, uncommitted changes and all, stay as they
//!    were. A branch the chat moved since it asked is left where it is, and said.
//!
//! **A chat on a pool's runner has its branch in the runner's clone**, which the app does not
//! write (#10487): [`follow_published`] then finds no branch here to move, and the runner's own
//! next `purlis worktree push` or `update` follows the published commit by the same rule
//! (`pieceupdate::heldpush`).
//!
//! The commit object is the only thing the clone lacks: its tree is the tip's, and each parent is
//! in the tip's history, which the chat's clone has, since it pushed that tip.
//!
//! **Tier** (ADR 0069): nothing is stored here; the clone's branch is the chat's own.

use std::path::Path;

use super::{BaseObjects, Quarantine};
use crate::mergehold::{Base, HeadSha};
use crate::worktree::git;

/// What the press did to the chat's branch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Adopted {
    /// The branch is at the published commit now.
    Moved,
    /// The branch was there already.
    AlreadyThere,
}

/// **Why the chat's branch was not brought to the published commit.**
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum NotAdopted {
    /// The published commit is not the push the person approved, or purlis could not tell: it is
    /// not adopted, and the chat is not recorded as owning the branch at it.
    #[error(
        "purlis did not bring the chat's branch to the commit it published, because {0}. Nothing \
         in the chat's clone was changed."
    )]
    NotApproved(String),
    /// The published commit is the approved push, but the chat's clone could not be moved to it.
    #[error("purlis did not move the chat's branch to the commit it published, because {0}.")]
    NotMoved(String),
}

fn short(sha: &str) -> &str {
    sha.get(..12).unwrap_or(sha)
}

/// **Whether `published` is the push the person approved**, read in `store` (the push's
/// quarantine) once `from` has fetched it there from the forge: its tree must be `approved`'s and
/// every parent of it in `approved`'s history. Fails closed on anything git cannot answer.
pub fn published_as_approved(
    store: &Quarantine,
    from: &dyn BaseObjects,
    approved: &HeadSha,
    published: &HeadSha,
) -> Result<(), NotAdopted> {
    let not = NotAdopted::NotApproved;
    store.also_have(from, published).map_err(|why| {
        not(format!(
            "it could not read that commit from the forge ({why})"
        ))
    })?;
    let theirs = store.tree_of(published).map_err(not)?;
    let ours = store.tree_of(approved).map_err(not)?;
    if theirs != ours {
        return Err(not(format!(
            "its files ({}) are not the files of the tip the person approved ({})",
            short(&theirs),
            short(&ours)
        )));
    }
    let parents = store.parents_of(published).map_err(not)?;
    if parents.is_empty() {
        return Err(not("it has no parent".to_owned()));
    }
    for parent in &parents {
        match store.descends(parent, approved) {
            Ok(true) => {}
            Ok(false) => {
                return Err(not(format!(
                    "it is made on {}, which the approved tip does not contain",
                    short(parent.as_str())
                )));
            }
            Err(why) => return Err(not(why)),
        }
    }
    Ok(())
}

/// **Moves `branch` of the chat's `clone` from `approved` to `published`**, the commit object
/// read from `store`, where [`published_as_approved`] has said it may. Keeps the index and the
/// working tree.
pub fn follow_published(
    store: &Quarantine,
    clone: &Path,
    branch: &Base,
    approved: &HeadSha,
    published: &HeadSha,
) -> Result<Adopted, NotAdopted> {
    let not = NotAdopted::NotMoved;
    let name = format!("refs/heads/{}", branch.as_str());
    let at = in_clone(
        clone,
        &[
            "--no-replace-objects",
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("{name}^{{commit}}"),
        ],
    )
    .map_err(|_| {
        not(format!(
            "this machine's clone has no branch {}. A chat on a pool's runner has it there, and its \
             next `purlis worktree push` or `purlis worktree update` moves it",
            branch.as_str()
        ))
    })?;
    let at = at.trim().to_ascii_lowercase();
    if at == published.as_str() {
        return Ok(Adopted::AlreadyThere);
    }
    if at != approved.as_str() {
        return Err(not(format!(
            "{} has moved since the push was asked (it is at {}, the push was of {}), so purlis \
             left it as it is",
            branch.as_str(),
            short(&at),
            short(approved.as_str())
        )));
    }
    let object = store.commit_object(published).map_err(not)?;
    let written = git::run_with_input(
        clone,
        &[
            "--no-replace-objects",
            "hash-object",
            "-t",
            "commit",
            "-w",
            "--stdin",
        ],
        object,
        git::READ,
    )
    .map_err(|_| not("git could not be run in the chat's clone".to_owned()))?;
    let id = String::from_utf8_lossy(&written.out)
        .trim()
        .to_ascii_lowercase();
    if written.code != Some(0) || id != published.as_str() {
        return Err(not(format!(
            "git did not write commit {} into the chat's clone",
            short(published.as_str())
        )));
    }
    in_clone(
        clone,
        &[
            "update-ref",
            "-m",
            "purlis: follows the CI-file push the person approved",
            &name,
            published.as_str(),
            approved.as_str(),
        ],
    )
    .map_err(|_| not(format!("git did not move {}", branch.as_str())))?;
    Ok(Adopted::Moved)
}

/// git in the chat's clone, through the one runner that holds its hazards ([`git::run`]): its
/// output, or `Err` where it failed. What git said there is not passed on: the clone is the
/// chat's, and so is what its git can be made to say.
fn in_clone(clone: &Path, args: &[&str]) -> Result<String, ()> {
    match git::run(clone, args, git::READ) {
        Ok(ran) if ran.ok() => Ok(ran.out),
        _ => Err(()),
    }
}
