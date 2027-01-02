// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **One branch's update of a chat's push, read before it is sent** (ADR 0128 D8.3): the one check
//! that the window's push gate and a native SSH host's own (#10267) both make, so that what a push
//! is held to does not depend on which machine it goes out from.
//!
//! [`read_update`] says what the push is ([`Reading`]); what is then done with it (an ask in the
//! window, a request carried over the link) is its caller's. It fails closed: whatever cannot be
//! read is refused, with nothing sent.

use std::path::Path;

use super::{
    BaseObjects, HeldForge, PushCheck, Quarantine, behind_default_said, cannot_check_said,
    check_push_vouched,
};
use crate::diffscan::{self, Scan};
use crate::mergehold::{Base, HeadSha, Repo};

/// One branch's update, as the push names it.
pub struct PushedUpdate<'a> {
    pub branch: &'a Base,
    pub tip: &'a HeadSha,
    /// The tip the push says the branch starts from (all zeros where it makes the branch).
    pub old: &'a str,
    /// The chat holds the branch by the person's Allow, so the push must be a fast-forward of the
    /// branch's tip on the forge (floor item 6 of ADR 0125's 2026-11-27 amendment; #7841).
    pub fast_forward_only: bool,
    pub pack: &'a [u8],
}

impl PushedUpdate<'_> {
    /// Whether the push makes the branch.
    pub fn created(&self) -> bool {
        self.old.bytes().all(|b| b == b'0')
    }
}

/// **An update that was read whole**: the quarantine that holds its objects, and what the forge
/// had as it was read.
pub struct ReadUpdate {
    pub quarantine: Quarantine,
    /// The branch's tip on the forge, or the default branch's where the push makes the branch.
    pub base: HeadSha,
    /// The default branch, as the forge named it with its tip.
    pub default_branch: Base,
    /// The default branch's tip.
    pub default_tip: HeadSha,
}

/// What an update is.
pub enum Reading {
    /// It changes no CI file.
    Clean(Box<ReadUpdate>),
    /// It changes CI files, which only the person lets by.
    ChangesCi(Box<ReadUpdate>),
    /// It is not sent, and the sentence the chat is told.
    Refuse(String),
}

/// **One branch's update, read against what the forge has now** (ADR 0128 D8.3). The branch's
/// base is its tip on the forge, and the push must start from it. The CI files it changes are
/// those that differ from **the default branch's tip now**, for a branch the push makes as for one
/// that is there; for one that is there, less what the branch had on the forge already, so a file
/// the push leaves as it was is no change of its own. The quarantine is made under `parent`, a
/// folder no chat reads or writes, and its base comes `from` the forge.
pub fn read_update(
    parent: &Path,
    forge: &dyn HeldForge,
    from: &dyn BaseObjects,
    repo: &Repo,
    update: &PushedUpdate<'_>,
) -> Reading {
    read(parent, forge, from, repo, update).unwrap_or_else(Reading::Refuse)
}

fn not_sent(why: &str) -> String {
    format!("purlis did not send this push: {why}")
}

fn read(
    parent: &Path,
    forge: &dyn HeldForge,
    from: &dyn BaseObjects,
    repo: &Repo,
    update: &PushedUpdate<'_>,
) -> Result<Reading, String> {
    let PushedUpdate {
        branch,
        tip,
        old,
        fast_forward_only,
        pack,
    } = *update;
    let created = update.created();
    // The base is the branch's tip on the forge, and the push must start from it: a push
    // that names another old tip is not the push whose diff is read here. A new branch's
    // base is the default branch's.
    let there = forge
        .branch_tip(repo, branch)
        .map_err(|why| not_sent(&format!("it could not read the branch ({why}).")))?;
    let branch_tip = match (created, there) {
        (false, Some(base)) if base.as_str().eq_ignore_ascii_case(old) => Some(base),
        (false, _) => {
            return Err(not_sent(
                "its branch is not at the commit the push starts from.",
            ));
        }
        (true, Some(_)) => return Err(not_sent("it makes a branch that is there already.")),
        (true, None) => None,
    };
    // The default branch's name, as the forge said it with its tip: what a push that only
    // lacks its newer CI files is told to merge (#8377). Its tip now is what a new branch's base
    // is, and what a branch that is there is read against, which a push over it (a rebase) holds
    // only by reference: its commits are read in too.
    let (default_name, default_tip) = forge
        .default_branch(repo)
        .map_err(|why| not_sent(&format!("it could not read the default branch ({why}).")))?;
    let base = branch_tip.unwrap_or_else(|| default_tip.clone());
    // An unreadable `ci_config_path` is a refusal, never a push let through.
    let config = forge.ci_config_path(repo).map_err(|why| {
        not_sent(&format!(
            "it could not read where the CI files are ({why})."
        ))
    })?;
    let quarantine = Quarantine::open(parent, &base, from)
        .map_err(|why| not_sent(&format!("it could not read the base ({why}).")))?;
    if !created {
        quarantine.also_have(from, &default_tip).map_err(|why| {
            not_sent(&format!(
                "it could not read the default branch's commits ({why})."
            ))
        })?;
    }
    // A thin pack may be built on any branch the forge advertises (an integration branch a
    // task branch is cut from), and a push may send no new objects at all (an empty pack) when
    // its tip is already in the repo: either way the advertised tips are fetched, and only if
    // the pack needs them. A tip that is in none of them is refused, whatever the forge
    // resolves by id (a fork's commit, a dangling one).
    quarantine
        .take_in_known(pack, tip, &base, from)
        .map_err(|why| not_sent(&format!("git did not take its objects in ({why}).")))?;
    // **No force push onto a branch that was someone else's** (floor item 6 of ADR 0125's
    // 2026-11-27 amendment; #7841): a branch the chat holds by the person's Allow, or by a give
    // (#10672), moves only forward. The new tip must descend from the branch's tip on the
    // forge, read as the person just now, by git over the forge's objects and the push's own.
    // Refused with no ask: no level or press reaches the floor.
    if fast_forward_only && !created {
        match quarantine.descends(&base, tip) {
            Ok(true) => {}
            Ok(false) => {
                return Err(not_sent(&format!(
                    "{} was not this chat's from the start, so it may only add to the \
                     branch's history, and this push replaces it. Fetch the branch, put your \
                     commits on top of it, and push again.",
                    branch.as_str()
                )));
            }
            Err(why) => {
                return Err(not_sent(&format!(
                    "it could not tell whether it only adds to {} ({why}).",
                    branch.as_str()
                )));
            }
        }
    }
    // A CI file the push holds as a protected branch it merged has it on the forge now (an
    // integration branch a merge of the default branch was made into) is no change of its own
    // (#8588), where one such branch holds them all (#8715). The forge's protected branches
    // are read only for a push that would otherwise be held or refused.
    let checked = check_push_vouched(
        forge.kind(),
        config.as_deref(),
        &quarantine,
        &default_tip,
        (!created).then_some(&base),
        tip,
        || forge.protected_tips(repo),
    );
    let whole = Box::new(ReadUpdate {
        quarantine,
        base,
        default_branch: default_name.clone(),
        default_tip,
    });
    match checked {
        PushCheck::NoCiFiles => Ok(Reading::Clean(whole)),
        PushCheck::Hold(_) => Ok(Reading::ChangesCi(whole)),
        PushCheck::Refuse(why) => Err(not_sent(&why)),
        // Only the default branch moved since this branch merged it: nothing of the branch's
        // own is judged, so nobody is asked and no second sign-in is named (#8377). Not sent
        // either: the merge the sentence names clears it.
        PushCheck::BehindDefault(files) => Err(behind_default_said(default_name.as_str(), &files)),
        PushCheck::CannotCheck(why) => Err(cannot_check_said(&why)),
    }
}

impl ReadUpdate {
    /// **Scans what the update would publish** for secrets and personal data (#10267): each commit
    /// the forge does not have, as the chat's own `pre-push` hook does ([`diffscan::pushed_told`]),
    /// but over the objects of this quarantine, which no chat writes, so it holds for a push made
    /// with the chat's hooks off too. What the forge has is what it advertises now, read `from` it.
    /// `Err` is a push that could not be read, which the caller refuses.
    pub fn scanned(
        &self,
        from: &dyn BaseObjects,
        update: &PushedUpdate<'_>,
    ) -> Result<Scan, String> {
        let name = format!("refs/heads/{}", update.branch.as_str());
        // The old tip as the push said it, which the reading held to the forge's own.
        let line = format!("{name} {} {name} {}\n", update.tip.as_str(), update.old);
        let mut known = vec![
            self.base.as_str().to_owned(),
            self.default_tip.as_str().to_owned(),
        ];
        known.extend(self.quarantine.advertised_by(from));
        diffscan::pushed_knowing(self.quarantine.path(), &line, &known)
    }
}
