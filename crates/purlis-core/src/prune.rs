// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **`purlis worktree prune`** (ADR 0110, #5168): every finished folder of a workspace
//! removed, task folders and plain ones, in every repo or one.
//!
//! A folder is taken only where it is finished ([`crate::finished`]): its task, if any, has
//! ended; no open chat that has declared neither `done` nor `abandoned` holds it; nothing in it
//! would be lost; and no folder that stays links into it. A folder that links into another
//! goes before it, so a lane that shares another's install and that other lane both go. Each
//! removed folder's local branch is deleted, with `git branch -d`, or `-D` where it is carried,
//! unless the branches are to be kept. A dry run says what would go and why each other folder
//! stays, and removes nothing.
//!
//! Folders are read several at once, and the work says it is alive after each folder read, each
//! folder's links read and each removal (#5439): a chat's wait on the app bounds a silence, never the whole prune.

use std::path::Path;

use jiff::Timestamp;

use crate::counts::counted;
use crate::dispatchplace::{self, InFolder};
use crate::finished::{self, Commits, Folder};
use crate::hookwire::alive;
use crate::piececlaim;
use crate::repocmd::Say;
use crate::sweep::{Kept, PruneKept};
use crate::worktree::{self, Located, standing};

/// What a prune was asked.
#[derive(Debug, Clone, Copy)]
pub struct Asked<'a> {
    pub ws: &'a str,
    /// Only this repo's folders; every repo's where `None`. Links are read across them all.
    pub repo: Option<&'a str>,
    pub dry_run: bool,
    pub keep_branches: bool,
    /// The forge a branch neither on its base nor carried is asked of: its tip may be inside a
    /// merged request's head (#5439).
    pub forge: finished::Forge<'a>,
}

/// Who asks, as an open chat's hold on a folder is judged: the sweep's, which prune shares.
pub use crate::sweep::Asker;

/// A folder that may go, and how its commits stand.
struct Candidate {
    folder: Folder,
    commits: Commits,
    /// Its folder is already gone, and only git's record of it is left.
    gone: bool,
    /// The commit its branch was at before it was judged: the one its branch is deleted at.
    tip: Option<String>,
}

/// **Prunes `asked.ws`**, saying what went and what stayed. `0` where every finished folder
/// went (or would, in a dry run), `1` where a removal failed or the workspace could not be read.
pub fn prune(
    asked: &Asked<'_>,
    asker: &Asker<'_>,
    plane: &Path,
    now: Timestamp,
    say: &mut dyn FnMut(Say),
) -> u8 {
    if asked.dry_run {
        return dry_run(asked, asker, plane, now, say);
    }
    let ws = asked.ws;
    say(Say::Info(format!("workspace: {ws}").into()));
    let listed = match finished::folders(plane, ws) {
        Ok(listed) => listed,
        Err(why) => {
            say(Say::Fail(why.into()));
            return 1;
        }
    };
    if let Some(repo) = asked.repo
        && !listed.repos.iter().any(|name| name == repo)
    {
        say(Say::Fail(
            format!("'{repo}' is not a repo of workspace '{ws}'. Nothing was removed.").into(),
        ));
        return 1;
    }
    let mut code = 0;
    for (repo, why) in &listed.unread {
        say(Say::Fail(format!("{repo}: {why}").into()));
        code = 1;
    }
    let mut kept: Vec<(Folder, PruneKept)> = Vec::new();
    let mut candidates: Vec<Candidate> = Vec::new();
    let in_scope: Vec<&(Folder, bool)> = listed
        .folders
        .iter()
        .filter(|(folder, _)| asked.repo.is_none_or(|repo| repo == folder.repo))
        .collect();
    let judged = finished::each_at_once(&in_scope, |(folder, gone)| {
        // Read before the judge, so a commit made after it keeps the branch (#8048).
        let tip = standing::tip_of_piece(plane, ws, &folder.repo, &folder.piece);
        let judged = if *gone {
            gone_folder(plane, ws, folder, asked.forge)
        } else if asker.stands_in == Some(folder) {
            Err(PruneKept::StandsIn)
        } else {
            why_kept(plane, ws, folder, asker, asked.forge)
        };
        (tip, judged)
    });
    for ((folder, gone), (tip, judged)) in in_scope.into_iter().zip(judged) {
        match judged {
            Ok(commits) => candidates.push(Candidate {
                folder: folder.clone(),
                commits,
                gone: *gone,
                tip,
            }),
            Err(why) => kept.push((folder.clone(), why)),
        }
    }
    // Links are read across the whole workspace: a folder of another repo may link in too.
    // Where a folder could not be read, it may link into any other, so none that is still
    // there goes; one already gone has nothing to link into.
    let links = finished::links(plane, ws).unwrap_or_else(|unread| {
        let why = PruneKept::NotFinished(finished::NotFinished::Unread(finished::unread_links(
            &unread,
        )));
        let (gone, there): (Vec<Candidate>, Vec<Candidate>) =
            candidates.drain(..).partition(|one| one.gone);
        kept.extend(there.into_iter().map(|one| (one.folder, why.clone())));
        candidates = gone;
        Vec::new()
    });
    let mut remaining: Vec<Folder> = listed
        .folders
        .iter()
        .filter(|(_, gone)| !gone)
        .map(|(folder, _)| folder.clone())
        .collect();
    let mut removed = 0;
    loop {
        let ready: Vec<usize> = candidates
            .iter()
            .enumerate()
            .filter(|(_, c)| {
                !links
                    .iter()
                    .any(|link| link.into == c.folder && remaining.contains(&link.from))
            })
            .map(|(at, _)| at)
            .collect();
        if ready.is_empty() {
            break;
        }
        for at in ready.into_iter().rev() {
            let one = candidates.remove(at);
            let went = remove_one(plane, ws, &one, asked, asker, now, say);
            alive::beat();
            if went {
                // Only a folder that went lets go of what it linked into.
                remaining.retain(|f| f != &one.folder);
                removed += 1;
            } else {
                code = 1;
            }
        }
    }
    for one in candidates {
        let by = finished::linking_into(&links, &one.folder);
        kept.push((
            one.folder,
            PruneKept::NotFinished(finished::NotFinished::LinkedInto(by)),
        ));
    }
    kept.sort_by(|a, b| a.0.cmp(&b.0));
    for (folder, why) in &kept {
        let why = Kept::from(why.clone()).why();
        say(Say::Info(format!("Kept {}: {why}", folder.named()).into()));
    }
    if !asked.keep_branches {
        let repos: Vec<&String> = listed
            .repos
            .iter()
            .filter(|repo| asked.repo.is_none_or(|asked| asked == repo.as_str()))
            .collect();
        if branches(plane, ws, &repos, asked, asker, say) != 0 {
            code = 1;
        }
    }
    say(Say::Info(
        format!(
            "Removed {}, kept {}.",
            counted(removed, "finished folder", "finished folders"),
            kept.len()
        )
        .into(),
    ));
    code
}

/// **A dry run** (R-565, D7.3): a front end over [`crate::sweep::run`] in `Mode::Prune {
/// dry_run: true, .. }`, which says what would go; then each folder kept and why, from its
/// `Swept`, and the branches whose folder is gone that would be deleted, as before. `1` where
/// anything could not be read.
fn dry_run(
    asked: &Asked<'_>,
    asker: &Asker<'_>,
    plane: &Path,
    now: Timestamp,
    say: &mut dyn FnMut(Say),
) -> u8 {
    let ws = asked.ws;
    say(Say::Info(format!("workspace: {ws}").into()));
    let repos = match crate::repos::clones(plane, ws) {
        Ok(clones) => clones
            .repos
            .into_iter()
            .map(|repo| repo.name)
            .collect::<Vec<_>>(),
        Err(why) => {
            say(Say::Fail(why.to_string().into()));
            return 1;
        }
    };
    if let Some(repo) = asked.repo
        && !repos.iter().any(|name| name == repo)
    {
        say(Say::Fail(
            format!("'{repo}' is not a repo of workspace '{ws}'. Nothing was removed.").into(),
        ));
        return 1;
    }
    let failed = std::cell::Cell::new(false);
    let mut said = |line: Say| {
        failed.set(failed.get() || matches!(line, Say::Fail(_)));
        say(line);
    };
    let live = asker.live.map(<[piececlaim::Live]>::to_vec);
    let open = move || crate::dispatchplace::OpenChats {
        live: live.clone(),
        stand_at: Vec::new(),
        unnamed: false,
    };
    let ask = |_: &str, repo: &str, branch: &str| asked.forge.ask(repo, branch);
    let isolation = worktree::git::isolation().unwrap_or_default();
    let limits = crate::sweep::Limits::default();
    let records = crate::sweep::Counting::default();
    let swept = crate::sweep::run(
        plane,
        &crate::sweep::Asked {
            scope: crate::sweep::Scope::Every {
                ws: vec![ws.to_owned()],
            },
            mode: crate::sweep::Mode::Prune {
                dry_run: true,
                keep_branches: asked.keep_branches,
                repo: asked.repo.map(str::to_owned),
            },
            branches: if asked.keep_branches {
                crate::sweep::BranchPolicy::KeepAll
            } else {
                crate::sweep::BranchPolicy::DeleteReached
            },
            open: &open,
            asker: *asker,
            who: asker.who,
            isolation: &isolation,
            forge: finished::Forges::asking(&ask),
            records: &records,
            limits: &limits,
            trigger: crate::sweep::Trigger::Prune,
        },
        now,
        &mut said,
    );
    let mut kept = swept.kept;
    kept.sort_by(|a, b| a.0.cmp(&b.0));
    for (folder, why) in &kept {
        let named = Folder {
            repo: folder.repo.clone(),
            piece: folder.piece.clone(),
        }
        .named();
        said(Say::Info(format!("Kept {named}: {}", why.why()).into()));
    }
    let mut code = 0;
    if !asked.keep_branches {
        let repos: Vec<&String> = repos
            .iter()
            .filter(|repo| asked.repo.is_none_or(|asked| asked == repo.as_str()))
            .collect();
        if branches(plane, ws, &repos, asked, asker, &mut said) != 0 {
            code = 1;
        }
    }
    said(Say::Info(
        format!(
            "Would remove {} and keep {}. Nothing was removed.",
            counted(swept.proposed.len(), "finished folder", "finished folders"),
            kept.len()
        )
        .into(),
    ));
    code.max(u8::from(failed.get()))
}

/// **The branches purlis cut whose folder is gone, in `repos`** (#5439): each one deleting
/// loses nothing from goes (on its base, carried, or inside a merged request's head), with
/// `git branch -D`, which takes its `branch.<name>` section of the clone's config with it;
/// every other stays, saying why. A branch a task that has not ended names stays too. In a
/// chat's prune the app deletes each in its checked clone, as it removes a folder. `0` where
/// every branch that may go went, or would in a dry run.
fn branches(
    plane: &Path,
    ws: &str,
    repos: &[&String],
    asked: &Asked<'_>,
    asker: &Asker<'_>,
    say: &mut dyn FnMut(Say),
) -> u8 {
    let mut code = 0;
    let (mut went, mut stayed) = (0, 0);
    for repo in repos {
        let found = match finished::branches_without_a_folder(plane, ws, repo) {
            Ok(found) => found,
            Err(why) => {
                say(Say::Fail(format!("{repo}: {why}").into()));
                code = 1;
                continue;
            }
        };
        let judged = finished::each_at_once(&found, |branch| {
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
            finished::branch_only(plane, ws, repo, branch, asked.forge)
                .map(|judged| (tip, judged.map_err(|why| why.why())))
        });
        for (branch, judged) in found.iter().zip(judged) {
            let Some((tip, judged)) = judged else {
                continue;
            };
            // D9.1: a branch goes only where its commits reached its base.
            let goes = judged.and_then(|commits| {
                match crate::sweep::its_branch(commits, crate::sweep::BranchPolicy::DeleteReached) {
                    crate::sweep::ItsBranch::Deleted(why) => Ok(why),
                    crate::sweep::ItsBranch::Kept(kept) => Err(kept.why()),
                    crate::sweep::ItsBranch::None => Err("it is on no branch".to_owned()),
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
            if asked.dry_run {
                went += 1;
                say(Say::Info(
                    format!("Would delete branch {branch} of {repo}, whose folder is gone ({why})")
                        .into(),
                ));
                continue;
            }
            let drop = || {
                tip.as_deref().is_some_and(|tip| {
                    standing::removal_id().is_some_and(|id| {
                        standing::drop_carried(plane, ws, repo, branch, tip, id)
                            == standing::Dropped::Deleted
                    })
                })
            };
            let dropped = if asker.brokered {
                let held = worktree::git::isolation().unwrap_or_default();
                crate::gitbroker::in_a_checked_clone(plane, ws, repo, &held, drop)
            } else {
                Ok(drop())
            };
            alive::beat();
            match dropped {
                Ok(true) => {
                    went += 1;
                    say(Say::Done(
                        format!("Deleted branch {branch} of {repo}, whose folder was gone ({why})")
                            .into(),
                    ));
                }
                Ok(false) => {
                    code = 1;
                    say(Say::Fail(
                        format!("Kept branch {branch} of {repo}: git would not delete it").into(),
                    ));
                }
                Err(not_run) => {
                    code = 1;
                    say(Say::Fail(
                        format!("Kept branch {branch} of {repo}: {not_run}").into(),
                    ));
                }
            }
        }
    }
    if went + stayed > 0 {
        let deleted = counted(
            went,
            "branch whose folder is gone",
            "branches whose folders are gone",
        );
        say(Say::Info(
            if asked.dry_run {
                format!("Would delete {deleted}, and keep {stayed}.")
            } else {
                format!("Deleted {deleted}, kept {stayed}.")
            }
            .into(),
        ));
    }
    code
}

/// How the branch of `folder`, whose folder is already gone, stands where git's record of it
/// may be cleared and the branch deleted with it (#5439), else why it stays: its task has not
/// ended, or its branch holds what would be lost.
fn gone_folder(
    plane: &Path,
    ws: &str,
    folder: &Folder,
    forge: finished::Forge<'_>,
) -> Result<Commits, PruneKept> {
    if let Some(InFolder::Task(record)) =
        dispatchplace::held_in_folder(plane, ws, &folder.repo, &folder.piece)
        && record.running()
    {
        return Err(PruneKept::GoneTaskRunning(folder.clone()));
    }
    let alone = || PruneKept::GoneRecordAlone(folder.clone());
    let Some(branch) = worktree::list(plane, ws, &folder.repo)
        .ok()
        .and_then(|found| found.into_iter().find(|p| p.piece == folder.piece))
        .and_then(|found| found.branch)
    else {
        return Err(alone());
    };
    match finished::branch_only(plane, ws, &folder.repo, &branch, forge) {
        Some(Ok(commits)) => Ok(commits),
        Some(Err(why)) => Err(PruneKept::GoneNotFinished(folder.clone(), why)),
        None => Err(alone()),
    }
}

/// How `folder`'s commits stand where it may go but for links, else why it stays.
fn why_kept(
    plane: &Path,
    ws: &str,
    folder: &Folder,
    asker: &Asker<'_>,
    forge: finished::Forge<'_>,
) -> Result<Commits, PruneKept> {
    match dispatchplace::held_in_folder(plane, ws, &folder.repo, &folder.piece) {
        Some(InFolder::Task(record)) if record.running() => {
            return Err(PruneKept::TaskNotEnded(crate::shown::short(
                &record.task.unwrap_or(record.worker.chat.name),
            )));
        }
        Some(InFolder::Unread(id)) => {
            return Err(PruneKept::UnreadDispatchRecord(id));
        }
        _ => {}
    }
    let at = Located {
        workspace: ws.to_owned(),
        repo: folder.repo.clone(),
        piece: folder.piece.clone(),
    };
    if let Some(why) = piececlaim::held_open(plane, &at, asker.who.chat.as_deref(), asker.live) {
        return Err(PruneKept::HeldOpen(why));
    }
    let listed = worktree::list(plane, ws, &folder.repo).map_err(|why| why.to_string());
    finished::own(
        plane,
        ws,
        &folder.repo,
        &folder.piece,
        listed.as_deref().map_err(String::as_str),
        forge,
    )
    .map_err(PruneKept::NotFinished)
}

/// Removes `one`, held to its claim, and deletes its branch where asked; whether it went.
fn remove_one(
    plane: &Path,
    ws: &str,
    one: &Candidate,
    asked: &Asked<'_>,
    asker: &Asker<'_>,
    now: Timestamp,
    say: &mut dyn FnMut(Say),
) -> bool {
    let (repo, piece) = (one.folder.repo.as_str(), one.folder.piece.as_str());
    let at = Located {
        workspace: ws.to_owned(),
        repo: repo.to_owned(),
        piece: piece.to_owned(),
    };
    let judged = asker.judged();
    let delete = !asked.keep_branches;
    let named = one.folder.named();
    let run = || -> (u8, Vec<Say>) {
        // The branch stays through the removal: it goes after, by the one delete function.
        let removed = match one.commits {
            Commits::OnBase | Commits::NoBranch if !one.gone => {
                worktree::remove(plane, ws, repo, piece, false, false)
            }
            _ => worktree::remove_keeping_branch(plane, ws, repo, piece),
        };
        let removed = match removed {
            Err(why) => return (1, vec![Say::Fail(format!("{named}: {why}").into())]),
            Ok(removed) => removed,
        };
        let mut lines = vec![Say::Done(format!("Removed {named}").into())];
        if let Some(branch) = removed.branch.as_deref() {
            let policy = if delete {
                crate::sweep::BranchPolicy::DeleteReached
            } else {
                crate::sweep::BranchPolicy::KeepAll
            };
            let not_deleted = Say::Warn(
                format!(
                    "Kept branch {branch}: git would not delete it. See what only it holds \
                     with `git log {branch} --not --remotes`."
                )
                .into(),
            );
            match crate::sweep::its_branch(one.commits, policy) {
                crate::sweep::ItsBranch::Deleted(_) => {
                    let gone = one.tip.as_deref().is_some_and(|tip| {
                        standing::removal_id().is_some_and(|id| {
                            standing::drop_carried(plane, ws, repo, branch, tip, id)
                                == standing::Dropped::Deleted
                        })
                    });
                    lines.push(if gone {
                        Say::Done(format!("Deleted branch {branch}").into())
                    } else {
                        not_deleted
                    });
                }
                crate::sweep::ItsBranch::Kept(crate::sweep::BranchKept::InHistory) => {
                    lines.push(not_deleted);
                }
                crate::sweep::ItsBranch::Kept(
                    kept @ (crate::sweep::BranchKept::ClosedUnmerged(_)
                    | crate::sweep::BranchKept::MergedElsewhere(_)),
                ) => {
                    lines.push(Say::Info(
                        format!("Kept branch {branch}: {}", kept.why()).into(),
                    ));
                }
                crate::sweep::ItsBranch::Kept(crate::sweep::BranchKept::Asked)
                | crate::sweep::ItsBranch::None => {}
            }
        }
        (0, lines)
    };
    let mut lines: Vec<Say> = Vec::new();
    let ran = piececlaim::removing(plane, &at, asker.who, judged, now, || {
        let (code, said) = if asker.brokered {
            let held = worktree::git::isolation().unwrap_or_default();
            crate::gitbroker::in_a_checked_folder(plane, ws, repo, piece, &held, run)
                .unwrap_or_else(|why| {
                    let why = match why {
                        crate::gitbroker::NotRun::Repo(why) => why,
                        crate::gitbroker::NotRun::Folder(why) => why.to_string(),
                    };
                    (1, vec![Say::Fail(format!("{named}: {why}").into())])
                })
        } else {
            run()
        };
        lines.extend(said);
        code
    });
    let ok = match ran {
        Ok(code) => code == 0,
        Err(why) => {
            lines.push(Say::Fail(format!("{named}: {why}").into()));
            false
        }
    };
    for line in lines {
        say(line);
    }
    ok
}

#[cfg(test)]
mod tests;
