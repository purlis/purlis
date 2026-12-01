// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The sweep's removing** (A1, design §3.1): [`super::run`] in `Mode::Prune`, `Mode::You`
//! and `Mode::Auto`, folded from `purlis worktree prune`'s removal loop.
//!
//! - **One folder at a time, in link order** (R-056): a folder that links into another goes
//!   before it, and only a folder that went lets go of what it linked into.
//! - **Each removal is held to its claim** ([`piececlaim::removing`]) and runs inside its
//!   checked folder, with the run's isolation.
//! - **Its branch goes only by D9.1's mapping** ([`super::its_branch`]), at the tip read
//!   before its judge, through the one delete function ([`standing::drop_carried`]).
//! - **A removal begins only once its mark's lock is taken and its `marked` recorded**
//!   ([`Records::lock_mark`], [`Records::step`], A2.1): one that cannot be recorded removes
//!   nothing. A full disk fails it as `DiskFull`; any other write that fails refuses it with
//!   `StateUnwritable` (B-11), never falling to the unrecorded path.
//! - **A run that records nothing** ([`Records::unrecorded`], R-061, R-135) takes today's
//!   path: no mark, every branch kept, and the terminal told it cannot be restored.
//!
//! A mark's id is minted at the run's time. Its [`RemovedLine`] is built from its `marked`
//! alone ([`super::Marked::removed_line`]) and returned in [`Settled`]: writing it, and the
//! trash, are A2.2's and A3b's.

use std::io;
use std::path::Path;

use crate::dispatchplace::{self, InFolder};
use crate::finished;
use crate::piececlaim;
use crate::repocmd::Say;
use crate::worktree::{self, Located, standing};

use super::reading::{Broker, Candidate, Reading, plain};
use super::{
    Asked, Because, BranchFate, BranchKept, FailWhy, Failure, Folder, ItsBranch, LastCommit, Mark,
    Marked, Mode, PruneKept, Removal, RemovedLine, RemovedWhy, Step, StepKind, Unrecorded, Writer,
};

/// **What removing a workspace's finished folders came to.**
pub(super) struct Settled {
    pub(super) removed: Vec<RemovedLine>,
    /// Each folder whose removal was refused before anything moved, and why (B-11).
    pub(super) proposed: Vec<(Folder, Removal)>,
    pub(super) failed: Vec<(Folder, Failure)>,
    /// What the reading kept, and each folder that stayed only because a folder that did not
    /// go links into it.
    pub(super) kept: Vec<(Folder, PruneKept)>,
}

/// **Removes each folder of `reading` that may go**, one at a time, in link order.
pub(super) fn settle(
    plane: &Path,
    asked: &Asked<'_>,
    now: jiff::Timestamp,
    reading: Reading,
    say: &mut dyn FnMut(Say),
    broker: &dyn Broker,
) -> Settled {
    let Reading {
        mut candidates,
        links,
        mut remaining,
        kept,
        ..
    } = reading;
    let mut settled = Settled {
        removed: Vec::new(),
        proposed: Vec::new(),
        failed: Vec::new(),
        kept,
    };
    loop {
        let ready: Vec<usize> = candidates
            .iter()
            .enumerate()
            .filter(|(_, c)| {
                let into = plain(&c.folder);
                !links
                    .iter()
                    .any(|link| link.into == into && remaining.contains(&link.from))
            })
            .map(|(at, _)| at)
            .collect();
        if ready.is_empty() {
            break;
        }
        for at in ready.into_iter().rev() {
            let one = candidates.remove(at);
            let went = remove_one(plane, asked, now, &one, say, broker);
            crate::hookwire::alive::beat();
            match went {
                Went::Removed(line) => {
                    // Only a folder that went lets go of what it linked into.
                    remaining.retain(|f| *f != plain(&one.folder));
                    settled.removed.push(*line);
                }
                Went::Failed(failure) => settled.failed.push((one.folder, failure)),
                Went::Refused(because) => settled
                    .proposed
                    .push((one.folder, Removal::Proposed(because))),
            }
        }
    }
    for one in candidates {
        let by = finished::linking_into(&links, &plain(&one.folder));
        settled.kept.push((
            one.folder,
            PruneKept::NotFinished(finished::NotFinished::LinkedInto(by)),
        ));
    }
    settled
}

/// The failure an I/O error of the records is.
fn failed_on(why: &io::Error) -> FailWhy {
    match why.kind() {
        io::ErrorKind::PermissionDenied => FailWhy::NoPermission(why.to_string()),
        io::ErrorKind::StorageFull => FailWhy::DiskFull,
        _ => FailWhy::Git(why.to_string()),
    }
}

/// What became of one folder's removal.
enum Went {
    Removed(Box<RemovedLine>),
    Failed(Failure),
    /// Refused before anything moved: its records could not be written (B-11).
    Refused(Because),
}

/// The removal of `failed` refused or failed by why its records could not be written: a full
/// disk fails it as `DiskFull` (R-134); anything else refuses it, `StateUnwritable` (B-11).
fn not_recorded(why: &io::Error, named: &str, tip: &str, say: &mut dyn FnMut(Say)) -> Went {
    if why.kind() == io::ErrorKind::StorageFull {
        say(Say::Fail(
            format!("{named}: its removal could not be recorded ({why})").into(),
        ));
        return Went::Failed(Failure {
            step: StepKind::Marked,
            why: FailWhy::DiskFull,
            tip: tip.to_owned(),
        });
    }
    let why = why.to_string();
    say(Say::Fail(
        format!("{named}: {}", super::said::state_unwritable(&why)).into(),
    ));
    Went::Refused(Because::StateUnwritable(why))
}

/// Who a mark names as removing its folder.
fn by(mode: &Mode) -> &'static str {
    match mode {
        Mode::Auto => "sweep",
        Mode::You { .. } => "you",
        Mode::Prune { .. } => "prune",
        Mode::Propose => "propose",
    }
}

/// **Removes `one`**, held to its claim, inside its checked folder, and its branch where the
/// mapping deletes it; its Removed line, or why it failed or was refused. What it does is said
/// as prune says it.
fn remove_one(
    plane: &Path,
    asked: &Asked<'_>,
    now: jiff::Timestamp,
    one: &Candidate,
    say: &mut dyn FnMut(Say),
    broker: &dyn Broker,
) -> Went {
    let folder = &one.folder;
    let named = plain(folder).named();
    let tip = one.tip.clone().unwrap_or_default();
    let failure = |step: StepKind, why: FailWhy| Failure {
        step,
        why,
        tip: tip.clone(),
    };
    let mark = match super::mark_id_at(now) {
        Ok(id) => Mark {
            id,
            folder: folder.clone(),
        },
        Err(why) => {
            say(Say::Fail(format!("{named}: {why}").into()));
            return Went::Failed(failure(StepKind::Marked, failed_on(&why)));
        }
    };
    let unrecorded = asked.records.unrecorded();
    let marked = marked_of(plane, asked, now, one, unrecorded.is_some());
    // The mark's lock, then `marked`: recorded first, or not removed at all (fail closed).
    // Held to the end of the removal: dropping it lets go of the mark.
    let mut held = None;
    if unrecorded.is_none() {
        match asked.records.lock_mark(&mark) {
            Ok(Some(lock)) => held = Some(lock),
            Ok(None) => {
                say(Say::Fail(
                    format!("{named}: another process holds its new mark's lock").into(),
                ));
                return Went::Failed(failure(StepKind::Marked, FailWhy::InUse));
            }
            Err(why) => return not_recorded(&why, &named, &tip, say),
        }
        if let Err(why) = asked
            .records
            .step(&mark, Step::Marked(Box::new(marked.clone())))
        {
            return not_recorded(&why, &named, &tip, say);
        }
    }
    let at = Located {
        workspace: folder.ws.clone(),
        repo: folder.repo.clone(),
        piece: folder.piece.clone(),
    };
    let mut lines: Vec<Say> = Vec::new();
    let mut outcome: Option<Result<BranchFate, String>> = None;
    let ran = piececlaim::removing(
        plane,
        &at,
        asked.asker.who,
        asked.asker.judged(),
        now,
        || {
            let checked = broker.in_folder(plane, folder, asked.isolation, &mut || {
                outcome = Some(remove_here(
                    plane, asked, one, &mark, unrecorded, &mut lines,
                ));
            });
            match (checked, &outcome) {
                (Ok(()), Some(Ok(_))) => 0,
                (Err(why), _) => {
                    outcome = Some(Err(why));
                    1
                }
                _ => 1,
            }
        },
    );
    let outcome = match (ran, outcome) {
        (Err(why), _) | (Ok(_), Some(Err(why))) => Err(why),
        (Ok(_), Some(Ok(done))) => Ok(done),
        (Ok(_), None) => Err("it was not removed".to_owned()),
    };
    for line in lines {
        say(line);
    }
    let ts = now.to_string();
    let went = match outcome {
        Err(why) => {
            say(Say::Fail(format!("{named}: {why}").into()));
            if unrecorded.is_none()
                && let Err(why) = asked.records.step(
                    &mark,
                    Step::Released {
                        ts,
                        why: why.clone(),
                    },
                )
            {
                tracing::warn!("purlis: the end of a removal that failed was not recorded: {why}");
            }
            Went::Failed(failure(StepKind::Removed, FailWhy::Git(why)))
        }
        Ok(fate) => {
            if unrecorded.is_none()
                && let Err(why) = asked.records.step(&mark, Step::Removed { ts })
            {
                tracing::warn!("purlis: a removal was not recorded as done: {why}");
            }
            Went::Removed(Box::new(marked.removed_line(mark.id, fate)))
        }
    };
    // The mark is let go of only once its last line is written.
    drop(held);
    went
}

/// **`one`'s `marked` line** (R-103), read before anything moves: its branch and the base
/// recorded for it, the tip it is judged at, why it goes and what its branch's fate is to be.
fn marked_of(
    plane: &Path,
    asked: &Asked<'_>,
    now: jiff::Timestamp,
    one: &Candidate,
    unrecorded: bool,
) -> Marked {
    let folder = &one.folder;
    let branch = one.branch.clone().unwrap_or_default();
    let base = if branch.is_empty() {
        String::new()
    } else {
        worktree::clone_dir(plane, &folder.ws, &folder.repo)
            .ok()
            .and_then(|clone| worktree::recorded_base(&clone, &branch))
            .unwrap_or_default()
    };
    let fate = match (unrecorded, super::its_branch(one.commits, asked.branches)) {
        (false, ItsBranch::Deleted(_)) => BranchFate::Deleted,
        _ => BranchFate::Kept,
    };
    let tip = one.tip.clone().unwrap_or_default();
    Marked {
        ts: now.to_string(),
        ws: folder.ws.clone(),
        repo: folder.repo.clone(),
        piece: folder.piece.clone(),
        branch,
        judged_tip: tip.clone(),
        base,
        fate,
        last_commit: LastCommit {
            sha: tip,
            subject: String::new(),
            at: String::new(),
        },
        checkout_bytes: 0,
        why: why_of(one.commits),
        trigger: asked.trigger,
        title: None,
        by: by(&asked.mode).to_owned(),
        writer: Writer {
            pid: std::process::id(),
        },
    }
}

/// Why a folder whose commits stand as `commits` was removed, as its line says it. The
/// request's forge and the base it merged into are A2.2's to fill.
fn why_of(commits: finished::Commits) -> RemovedWhy {
    use finished::Commits;
    match commits {
        Commits::OnBase => RemovedWhy::OnBase,
        Commits::Carried => RemovedWhy::Carried,
        Commits::InHistory => RemovedWhy::InHistory,
        Commits::NoBranch => RemovedWhy::NoBranch,
        Commits::InMergedRequest(number) => RemovedWhy::PrMerged {
            number,
            forge: String::new(),
        },
        Commits::InRequestMergedElsewhere(number) => RemovedWhy::MergedElsewhere {
            number,
            into: String::new(),
        },
        Commits::InClosedRequestOnOrigin(number) => RemovedWhy::ClosedPushed { number },
    }
}

/// **Removes `one` where its git runs now**, its branch kept through the removal, then its
/// branch by the mapping; its branch, or why the folder stayed.
fn remove_here(
    plane: &Path,
    asked: &Asked<'_>,
    one: &Candidate,
    mark: &Mark,
    unrecorded: Option<Unrecorded>,
    lines: &mut Vec<Say>,
) -> Result<BranchFate, String> {
    use finished::Commits;
    let folder = &one.folder;
    let (ws, repo, piece) = (&folder.ws, &folder.repo, &folder.piece);
    let named = plain(folder).named();
    // The branch stays through the removal: it goes after, by the one delete function.
    let removed = match one.commits {
        Commits::OnBase | Commits::NoBranch if !one.gone => {
            worktree::remove(plane, ws, repo, piece, false, false)
        }
        _ => worktree::remove_keeping_branch(plane, ws, repo, piece),
    }
    .map_err(|why| why.to_string())?;
    // Today's path (R-061, R-135): the branch is kept, and the terminal is told there is no
    // Restore.
    if let Some(unrecorded) = unrecorded {
        lines.push(Say::Done(
            unrecorded.said(&named, removed.branch.as_deref()).into(),
        ));
        return Ok(BranchFate::Kept);
    }
    lines.push(Say::Done(format!("Removed {named}").into()));
    let Some(branch) = removed.branch else {
        return Ok(BranchFate::Kept);
    };
    let fate = match super::its_branch(one.commits, asked.branches) {
        ItsBranch::Deleted(_) => {
            let dropped = match one.tip.as_deref() {
                Some(tip) => standing::drop_carried(plane, ws, repo, &branch, tip, mark.id),
                None => standing::Dropped::Kept("its tip could not be read".to_owned()),
            };
            match dropped {
                standing::Dropped::Deleted => {
                    lines.push(Say::Done(format!("Deleted branch {branch}").into()));
                    BranchFate::Deleted
                }
                standing::Dropped::Gone => {
                    lines.push(Say::Info(
                        format!("Branch {branch} was already deleted").into(),
                    ));
                    BranchFate::Gone
                }
                standing::Dropped::Kept(why) => {
                    lines.push(Say::Warn(format!("Kept branch {branch}: {why}").into()));
                    BranchFate::Kept
                }
                standing::Dropped::Pending => {
                    lines.push(Say::Warn(
                        format!("Kept branch {branch} for now: git's lock on it is held").into(),
                    ));
                    BranchFate::Kept
                }
            }
        }
        ItsBranch::Kept(BranchKept::InHistory) => {
            lines.push(Say::Warn(
                format!(
                    "Kept branch {branch}: {}. See what only it holds with `git log {branch} \
                     --not --remotes`.",
                    BranchKept::InHistory.why()
                )
                .into(),
            ));
            BranchFate::Kept
        }
        ItsBranch::Kept(
            kept @ (BranchKept::ClosedUnmerged(_) | BranchKept::MergedElsewhere(_)),
        ) => {
            lines.push(Say::Info(
                format!("Kept branch {branch}: {}", kept.why()).into(),
            ));
            BranchFate::Kept
        }
        ItsBranch::Kept(BranchKept::Asked) | ItsBranch::None => BranchFate::Kept,
    };
    Ok(fate)
}

/// **prune's branches whose folder is gone, in `repos` of `ws`** (#5439, C3): each local
/// branch with a base recorded for it that no folder is on. One whose commits reached its base
/// (D9.1) is deleted at the tip read before its judge, through the one delete function; every
/// other stays, saying why. A branch a task that has not ended names stays too. In a chat's
/// prune each is deleted in its checked clone, as a folder is removed. A dry run says what
/// would go.
pub(super) fn gone_branches(
    plane: &Path,
    ws: &str,
    repos: &[String],
    asked: &Asked<'_>,
    now: jiff::Timestamp,
    dry_run: bool,
    say: &mut dyn FnMut(Say),
) {
    use crate::hookwire::alive;
    let (mut went, mut stayed) = (0, 0);
    let ask = |repo: &str, branch: &str| asked.forge.ask(ws, repo, branch);
    let forge = finished::Forge::asking(&ask);
    for repo in repos {
        let found = match finished::branches_without_a_folder(plane, ws, repo) {
            Ok(found) => found,
            Err(why) => {
                say(Say::Fail(format!("{repo}: {why}").into()));
                continue;
            }
        };
        let judged = finished::each_at_most(&found, asked.limits.readers, |branch| {
            // Read before the judge, so a commit made after it keeps the branch (#8048).
            let tip = standing::tip(plane, ws, repo, branch);
            if let Some(InFolder::Task(record)) =
                dispatchplace::held_in_folder(plane, ws, repo, branch)
                && record.running()
            {
                return Some((
                    tip,
                    Err(format!(
                        "its task '{}' has not ended",
                        crate::shown::short(&record.task.unwrap_or(record.worker.chat.name))
                    )),
                ));
            }
            finished::branch_only(plane, ws, repo, branch, forge)
                .map(|judged| (tip, judged.map_err(|why| why.why())))
        });
        for (branch, judged) in found.iter().zip(judged) {
            let Some((tip, judged)) = judged else {
                continue;
            };
            // D9.1: a branch goes only where its commits reached its base.
            let goes = judged.and_then(|commits| {
                match super::its_branch(commits, super::BranchPolicy::DeleteReached) {
                    ItsBranch::Deleted(why) => Ok(why),
                    ItsBranch::Kept(kept) => Err(kept.why()),
                    ItsBranch::None => Err("it is on no branch".to_owned()),
                }
            });
            let why = match goes {
                Err(why) => {
                    stayed += 1;
                    say(Say::Info(
                        format!("Kept branch {branch} of {repo}: {why}").into(),
                    ));
                    continue;
                }
                Ok(why) => why,
            };
            if dry_run {
                went += 1;
                say(Say::Info(
                    format!("Would delete branch {branch} of {repo}, whose folder is gone ({why})")
                        .into(),
                ));
                continue;
            }
            let drop = || match (tip.as_deref(), super::mark_id_at(now)) {
                (Some(tip), Ok(id)) => standing::drop_carried(plane, ws, repo, branch, tip, id),
                (None, _) => standing::Dropped::Kept("its tip could not be read".to_owned()),
                (_, Err(why)) => standing::Dropped::Kept(why.to_string()),
            };
            let dropped = if asked.asker.brokered {
                crate::gitbroker::in_a_checked_clone(plane, ws, repo, asked.isolation, drop)
            } else {
                Ok(drop())
            };
            alive::beat();
            match dropped {
                Ok(standing::Dropped::Deleted) => {
                    went += 1;
                    say(Say::Done(
                        format!("Deleted branch {branch} of {repo}, whose folder was gone ({why})")
                            .into(),
                    ));
                }
                Ok(standing::Dropped::Gone) => say(Say::Info(
                    format!("Branch {branch} of {repo} was already deleted").into(),
                )),
                Ok(standing::Dropped::Kept(why)) => say(Say::Fail(
                    format!("Kept branch {branch} of {repo}: {why}").into(),
                )),
                Ok(standing::Dropped::Pending) => say(Say::Fail(
                    format!("Kept branch {branch} of {repo} for now: git's lock on it is held")
                        .into(),
                )),
                Err(not_run) => say(Say::Fail(
                    format!("Kept branch {branch} of {repo}: {not_run}").into(),
                )),
            }
        }
    }
    if went + stayed > 0 {
        let deleted = crate::counts::counted(
            went,
            "branch whose folder is gone",
            "branches whose folders are gone",
        );
        say(Say::Info(
            if dry_run {
                format!("Would delete {deleted}, and keep {stayed}.")
            } else {
                format!("Deleted {deleted}, kept {stayed}.")
            }
            .into(),
        ));
    }
}
