// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The sweep's reading** (V1.2, design §3.1): [`super::run`] for `Mode::Propose` and
//! `Mode::Prune { dry_run: true }`. It reads every folder in its scope as prune reads them,
//! and removes nothing.
//!
//! - **Each repo is listed once** ([`finished::folders`]), and its list is handed to every
//!   judge of its folders (R-055, R-091).
//! - **Each folder is read inside its checked folder** ([`Broker`], the real one
//!   [`crate::gitbroker::in_a_checked_folder`]) with `asked.isolation`: its tip, its judgement
//!   and its links, so no git call of the run but a repo's listing runs outside it (R-071).
//! - **Folders are read several at once**, at most the limiter's width,
//!   min([`super::Limits::readers`], the machine's cores, the folders), and each folder's tip
//!   is read before its judge (#8048, R-056).

use std::path::{Path, PathBuf};

use crate::dispatchplace::{self, InFolder};
use crate::finished::{self, Commits, NotFinished};
use crate::piececlaim;
use crate::repocmd::Say;
use crate::worktree::{self, Located, git, standing};

use super::{Asked, Because, Folder, Heard, Kept, ListedFolder, Mode, PruneKept, Removal, Swept};

/// **Where a folder's git runs**: inside its checked clone and folder, with the run's
/// isolation. The real one is [`Checked`]; a test's records what it is asked.
pub(crate) trait Broker: Sync {
    /// Runs `read` with `folder`'s git pinned to it under `isolation`; `Err` with why where
    /// the folder could not be checked, and `read` did not run.
    fn in_folder(
        &self,
        plane: &Path,
        folder: &Folder,
        isolation: &git::Isolated,
        read: &mut dyn FnMut(),
    ) -> Result<(), String>;
}

/// The broker a chat's removal runs through: [`crate::gitbroker::in_a_checked_folder`].
pub(crate) struct Checked;

impl Broker for Checked {
    fn in_folder(
        &self,
        plane: &Path,
        folder: &Folder,
        isolation: &git::Isolated,
        read: &mut dyn FnMut(),
    ) -> Result<(), String> {
        crate::gitbroker::in_a_checked_folder(
            plane,
            &folder.ws,
            &folder.repo,
            &folder.piece,
            isolation,
            read,
        )
        .map_err(|why| match why {
            crate::gitbroker::NotRun::Repo(why) => why,
            crate::gitbroker::NotRun::Folder(why) => why.to_string(),
        })
    }
}

/// **`judge` of each of `items`, each after its `tip`**, on at most `width` threads at once:
/// min(`width`, the machine's cores, the items). In the items' order.
pub(crate) fn each_folder<T: Sync, R: Send>(
    items: &[T],
    width: usize,
    tip: impl Fn(&T) -> Option<String> + Sync,
    judge: impl Fn(&T, Option<String>) -> R + Sync,
) -> Vec<R> {
    finished::each_at_most(items, width, |item| {
        // Read before the judge, so a commit made after it keeps the branch (#8048).
        let at = tip(item);
        judge(item, at)
    })
}

/// One folder of a workspace's listing, and whether the run judges it.
struct Item {
    folder: Folder,
    /// Only git's record of it is left.
    gone: bool,
    /// Inside the run's scope: judged. Every folder that is there is read for its links.
    judged: bool,
}

/// What reading one folder found.
struct Read {
    /// How its commits stand where it may go but for links, else why it stays; `None` for a
    /// folder outside the scope.
    judged: Option<Result<Commits, PruneKept>>,
    /// Where its links point, read at its real path; `None` where they could not be read or
    /// it has no path to read ([`finished::linkable`] names those).
    links: Option<Vec<PathBuf>>,
}

/// A folder that may go, and how its commits stand.
struct Candidate {
    folder: Folder,
    commits: Commits,
    gone: bool,
}

/// **[`super::run`], through `broker`.**
pub(crate) fn run_through(
    plane: &Path,
    asked: &Asked<'_>,
    say: &mut dyn FnMut(Say),
    heard: &mut dyn FnMut(Heard),
    broker: &dyn Broker,
) -> Swept {
    let prune = match &asked.mode {
        Mode::Propose => None,
        Mode::Prune {
            dry_run: true,
            keep_branches,
            repo,
        } => Some((*keep_branches, repo.clone())),
        other => {
            // Nothing before phase 2's A1 asks it to remove: fail closed, removing nothing.
            tracing::warn!(
                mode = ?other,
                "sweep::run proposes in this mode: it removes nothing before A1"
            );
            None
        }
    };
    let because = match asked.records.newer_version() {
        Ok(true) => Because::NewerVersion,
        Ok(false) => Because::NotChosenYet,
        Err(why) => Because::StateUnwritable(why.to_string()),
    };
    let mut swept = Swept::default();
    for ws in asked.scope.workspaces() {
        let (proposed, kept) = read_workspace(plane, ws, asked, prune.as_ref(), say, heard, broker);
        let answers = proposed
            .iter()
            .map(|folder| (folder.clone(), Ok(Removal::Proposed(because.clone()))))
            .chain(
                kept.iter()
                    .map(|(folder, why)| (folder.clone(), Err(Kept::from(why.clone())))),
            )
            .collect();
        heard(Heard::Read {
            ws: ws.to_owned(),
            answers,
        });
        swept.proposed.extend(
            proposed
                .into_iter()
                .map(|folder| (folder, Removal::Proposed(because.clone()))),
        );
        swept.kept.extend(
            kept.into_iter()
                .map(|(folder, why)| (folder, Kept::from(why))),
        );
    }
    swept
}

/// Whether `folder` of `ws` is in the run's scope, as prune's `repo` narrows it.
fn in_scope(asked: &Asked<'_>, repo: Option<&String>, folder: &Folder) -> bool {
    let named = match &asked.scope {
        super::Scope::Every { .. } => true,
        super::Scope::Folders(folders) => folders.contains(folder),
    };
    named && repo.is_none_or(|repo| *repo == folder.repo)
}

/// The folders of `ws` the run proposes, in the order they could go, and those it keeps.
fn read_workspace(
    plane: &Path,
    ws: &str,
    asked: &Asked<'_>,
    prune: Option<&(bool, Option<String>)>,
    say: &mut dyn FnMut(Say),
    heard: &mut dyn FnMut(Heard),
    broker: &dyn Broker,
) -> (Vec<Folder>, Vec<(Folder, PruneKept)>) {
    let listed = match finished::folders(plane, ws) {
        Ok(listed) => listed,
        Err(why) => {
            say(Say::Fail(why.into()));
            return (Vec::new(), Vec::new());
        }
    };
    for (repo, why) in &listed.unread {
        say(Say::Fail(format!("{repo}: {why}").into()));
    }
    heard(Heard::Listed {
        ws: ws.to_owned(),
        repos: listed.repos.clone(),
        folders: listed
            .pieces
            .iter()
            .flat_map(|(repo, pieces)| {
                pieces.iter().map(move |piece| ListedFolder {
                    folder: Folder {
                        ws: ws.to_owned(),
                        repo: repo.clone(),
                        piece: piece.piece.clone(),
                    },
                    branch: piece.branch.clone(),
                    path: piece.path.clone(),
                    gone: piece.prunable.is_some(),
                })
            })
            .collect(),
    });
    let repo = prune.and_then(|(_, repo)| repo.as_ref());
    let as_folder = |at: &finished::Folder| Folder {
        ws: ws.to_owned(),
        repo: at.repo.clone(),
        piece: at.piece.clone(),
    };
    let items: Vec<Item> = listed
        .folders
        .iter()
        .map(|(at, gone)| {
            let folder = as_folder(at);
            Item {
                judged: in_scope(asked, repo, &folder),
                folder,
                gone: *gone,
            }
        })
        .collect();
    let mut kept: Vec<(Folder, PruneKept)> = Vec::new();
    // A folder the scope names that git does not list is kept: nothing can be read of it.
    if let super::Scope::Folders(named) = &asked.scope {
        let narrowed = |f: &&Folder| f.ws == ws && repo.is_none_or(|repo| *repo == f.repo);
        for folder in named.iter().filter(narrowed) {
            if !items.iter().any(|item| &item.folder == folder) {
                let why = match listed.of(&folder.repo) {
                    Err(why) => why,
                    Ok(_) => format!("git has no folder '{}' of {}", folder.piece, folder.repo),
                };
                kept.push((
                    folder.clone(),
                    PruneKept::NotFinished(NotFinished::Unread(why)),
                ));
            }
        }
    }
    // Links are read across the whole workspace: a folder of another repo may link in too.
    // `unread` starts with every repo git would not list and every folder with no real path.
    let (mut unread, paths) = finished::linkable(plane, ws, &listed);
    let path_of = |folder: &Folder| {
        let at = plain(folder);
        paths
            .iter()
            .find(|(there, _)| *there == at)
            .map(|(_, path)| path.as_path())
    };
    let ask = |repo: &str, branch: &str| asked.forge.ask(ws, repo, branch);
    let forge = finished::Forge::asking(&ask);
    let reads = each_folder(
        &items,
        asked.limits.readers,
        |item| {
            if !item.judged {
                return None;
            }
            let branch = branch_of(&listed, &item.folder)?;
            let mut tip = None;
            let _ = broker.in_folder(plane, &item.folder, asked.isolation, &mut || {
                tip = standing::tip(plane, ws, &item.folder.repo, &branch);
            });
            tip
        },
        // The tip is read first for #8048; nothing removes before A1, which deletes a branch
        // only at it.
        |item, _tip| {
            let mut read = Read {
                judged: None,
                links: None,
            };
            let ran = broker.in_folder(plane, &item.folder, asked.isolation, &mut || {
                read = read_one(
                    plane,
                    &listed,
                    item,
                    path_of(&item.folder),
                    asked,
                    prune.is_some(),
                    forge,
                );
            });
            // A folder the broker refuses is not read at all, its links neither: it may link
            // into any other, so the workspace's folders that are there are kept (fail closed).
            if let Err(why) = ran {
                read = Read {
                    judged: item
                        .judged
                        .then(|| Err(PruneKept::NotFinished(NotFinished::Unread(why.clone())))),
                    links: None,
                };
            }
            read
        },
    );

    let mut there: Vec<(finished::Folder, PathBuf, Option<Vec<PathBuf>>)> = Vec::new();
    let mut candidates: Vec<Candidate> = Vec::new();
    for (item, read) in items.iter().zip(reads) {
        if let Some(at) = path_of(&item.folder) {
            there.push((plain(&item.folder), at.to_owned(), read.links));
        }
        match read.judged {
            Some(Ok(commits)) => candidates.push(Candidate {
                folder: item.folder.clone(),
                commits,
                gone: item.gone,
            }),
            Some(Err(why)) => kept.push((item.folder.clone(), why)),
            None => {}
        }
    }
    // Where a folder could not be read, it may link into any other, so none that is still
    // there goes; one already gone has nothing to link into.
    let links = finished::linked(there, &mut unread).unwrap_or_else(|unread| {
        let why = PruneKept::NotFinished(NotFinished::Unread(finished::unread_links(&unread)));
        let (gone, stay): (Vec<Candidate>, Vec<Candidate>) =
            candidates.drain(..).partition(|one| one.gone);
        kept.extend(stay.into_iter().map(|one| (one.folder, why.clone())));
        candidates = gone;
        Vec::new()
    });
    let mut remaining: Vec<finished::Folder> = listed
        .folders
        .iter()
        .filter(|(_, gone)| !gone)
        .map(|(folder, _)| folder.clone())
        .collect();
    // A folder that links into another goes before it, as prune removes them.
    let mut proposed = Vec::new();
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
            crate::hookwire::alive::beat();
            if let Some((keep_branches, _)) = prune {
                say(Say::Info(
                    would_go(&plain(&one.folder), one.commits, *keep_branches).into(),
                ));
            }
            remaining.retain(|f| *f != plain(&one.folder));
            proposed.push(one.folder);
        }
    }
    for one in candidates {
        let by = finished::linking_into(&links, &plain(&one.folder));
        kept.push((
            one.folder,
            PruneKept::NotFinished(NotFinished::LinkedInto(by)),
        ));
    }
    (proposed, kept)
}

/// `folder` as `finished` names one: its repo and piece.
fn plain(folder: &Folder) -> finished::Folder {
    finished::Folder {
        repo: folder.repo.clone(),
        piece: folder.piece.clone(),
    }
}

/// The branch git lists `folder` on, from the listing.
fn branch_of(listed: &finished::Listed, folder: &Folder) -> Option<String> {
    listed
        .of(&folder.repo)
        .ok()?
        .iter()
        .find(|p| p.piece == folder.piece)?
        .branch
        .clone()
}

/// `folder`'s real path, where it can be read.
fn real_path(plane: &Path, folder: &Folder) -> Option<PathBuf> {
    worktree::path_for(plane, &folder.ws, &folder.repo, &folder.piece)
        .ok()
        .and_then(|path| std::fs::canonicalize(path).ok())
}

/// Reads one folder, inside its checked folder: its judgement where the run judges it, and
/// its links where it is there.
fn read_one(
    plane: &Path,
    listed: &finished::Listed,
    item: &Item,
    path: Option<&Path>,
    asked: &Asked<'_>,
    prune: bool,
    forge: finished::Forge<'_>,
) -> Read {
    let judged = item.judged.then(|| {
        if item.gone {
            gone_folder(plane, listed, &item.folder, prune, forge)
        } else {
            why_kept(plane, listed, &item.folder, asked, forge)
        }
    });
    let links = path.and_then(finished::link_targets);
    Read { judged, links }
}

/// How the branch of `folder`, whose folder is already gone, stands where git's record of it
/// may be cleared and the branch deleted with it, else why it stays. Only prune clears a gone
/// folder's record (C3): any other run keeps it.
fn gone_folder(
    plane: &Path,
    listed: &finished::Listed,
    folder: &Folder,
    prune: bool,
    forge: finished::Forge<'_>,
) -> Result<Commits, PruneKept> {
    let alone = || PruneKept::GoneRecordAlone(plain(folder));
    if !prune {
        return Err(alone());
    }
    if let Some(InFolder::Task(record)) =
        dispatchplace::held_in_folder(plane, &folder.ws, &folder.repo, &folder.piece)
        && record.running()
    {
        return Err(PruneKept::GoneTaskRunning(plain(folder)));
    }
    let Some(branch) = branch_of(listed, folder) else {
        return Err(alone());
    };
    match finished::branch_only(plane, &folder.ws, &folder.repo, &branch, forge) {
        Some(Ok(commits)) => Ok(commits),
        Some(Err(why)) => Err(PruneKept::GoneNotFinished(plain(folder), why)),
        None => Err(alone()),
    }
}

/// How `folder`'s commits stand where it may go but for links, else why it stays.
fn why_kept(
    plane: &Path,
    listed: &finished::Listed,
    folder: &Folder,
    asked: &Asked<'_>,
    forge: finished::Forge<'_>,
) -> Result<Commits, PruneKept> {
    if asked.asker.stands_in == Some(&plain(folder)) {
        return Err(PruneKept::StandsIn);
    }
    match dispatchplace::held_in_folder(plane, &folder.ws, &folder.repo, &folder.piece) {
        Some(InFolder::Task(record)) if record.running() => {
            return Err(PruneKept::TaskNotEnded(crate::shown::short(
                &record.task.unwrap_or(record.worker.chat.name),
            )));
        }
        Some(InFolder::Unread(id)) => return Err(PruneKept::UnreadDispatchRecord(id)),
        _ => {}
    }
    // Read again for each folder: a chat opened during the run keeps its folder.
    let open = (asked.open)();
    // Before anything else of the chats: nothing they say can be judged until they are known.
    if open.unknown {
        return Err(PruneKept::HeldOpen(
            "purlis does not know yet which chats are open".to_owned(),
        ));
    }
    if open.unnamed {
        return Err(PruneKept::HeldOpen(
            "a chat with no id is open, so which folders it holds cannot be told".to_owned(),
        ));
    }
    if let Some(at) = real_path(plane, folder)
        && open.stand_at.iter().any(|stands| stands.starts_with(&at))
    {
        return Err(PruneKept::HeldOpen("an open chat stands in it".to_owned()));
    }
    let at = Located {
        workspace: folder.ws.clone(),
        repo: folder.repo.clone(),
        piece: folder.piece.clone(),
    };
    if let Some(why) = piececlaim::held_open(
        plane,
        &at,
        asked.asker.who.chat.as_deref(),
        open.live.as_deref(),
    ) {
        return Err(PruneKept::HeldOpen(why));
    }
    finished::own(
        plane,
        &folder.ws,
        &folder.repo,
        &folder.piece,
        listed.of(&folder.repo).as_deref().map_err(String::as_str),
        forge,
    )
    .map_err(PruneKept::NotFinished)
}

/// What prune's dry run says of a folder that would go: "Would remove api · done, and delete
/// its branch".
fn would_go(folder: &finished::Folder, commits: Commits, keep_branches: bool) -> String {
    let named = folder.named();
    let branch = match (commits, keep_branches) {
        (_, true) | (Commits::NoBranch, _) => "",
        (Commits::InHistory, false) => ", keeping its branch (its base has changed it since)",
        (Commits::OnBase | Commits::Carried, false) => ", and delete its branch",
        (Commits::InMergedRequest(_) | Commits::InClosedRequestOnOrigin(_), false) => {
            return format!(
                "Would remove {named}, and delete its branch ({})",
                commits.why_its_branch_goes()
            );
        }
    };
    format!("Would remove {named}{branch}")
}

#[cfg(test)]
mod tests;
