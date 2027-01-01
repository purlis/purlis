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
use std::sync::Arc;

use crate::dispatchplace::{self, InFolder};
use crate::finished::{self, Commits, NotFinished};
use crate::repocmd::Say;
use crate::worktree::{self, Located, git, standing};

use super::{
    Asked, Because, BranchFate, Folder, Heard, Kept, ListedFolder, Mode, PruneKept, ReachedBase,
    Removal, Swept,
};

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

/// **How one folder was judged.**
enum Judged {
    /// It may go but for links, and its commits stand so.
    Goes(Commits),
    /// It is finished but for links, and an open chat holds it: never a candidate (D28.6,
    /// C93). `by` names the chat, `why` says it as prune says it.
    Held { by: String, why: String },
    /// It stays, and why.
    Stays(PruneKept),
}

/// What reading one folder found.
struct Read {
    /// How it was judged; `None` for a folder outside the scope.
    judged: Option<Judged>,
    /// Its branch's commit, read before the judge.
    tip: Option<String>,
    /// Where its links point, read at its real path; `None` where they could not be read or
    /// it has no path to read ([`finished::linkable`] names those).
    links: Option<Vec<PathBuf>>,
    /// Its `git status --ignored` reading, for the measure (design §5.1); `None` where it was
    /// not read or git would not say.
    ignored: Option<Vec<String>>,
    /// Whether its commits reached its base, for a clearing of its build outputs ([`Beside`]).
    reached_base: Option<ReachedBase>,
}

/// **What judging a folder read beside its answer.**
#[derive(Default)]
struct Beside {
    /// Its `git status --ignored` reading where its files were read (`Some`, itself `None` where
    /// git would not say); `None` where it was kept before.
    ignored: Option<Option<Vec<String>>>,
    /// **Whether its commits reached its base** (R-234), for a clearing of its build outputs.
    /// `None` where that, or who holds it, could not be read, and where git's own lock keeps it
    /// from every cleanup: nothing of it is cleared then.
    reached_base: Option<ReachedBase>,
}

/// Whether commits that stand so reached their own base (R-234); `None` where they were not read.
fn reached_base(commits: &Result<Commits, NotFinished>) -> Option<ReachedBase> {
    match commits {
        Ok(Commits::OnBase) => Some(ReachedBase::IfCommitted),
        Ok(Commits::Carried | Commits::InMergedRequest(_)) => Some(ReachedBase::Yes),
        Ok(
            Commits::InHistory
            | Commits::NoBranch
            | Commits::InRequestMergedElsewhere(_)
            | Commits::InClosedRequestOnOrigin(_)
            | Commits::Fetched,
        ) => Some(ReachedBase::No),
        Err(NotFinished::Unread(_)) => None,
        Err(_) => Some(ReachedBase::No),
    }
}

/// A folder that may go, and how its commits stand.
pub(super) struct Candidate {
    pub(super) folder: Folder,
    pub(super) commits: Commits,
    /// Only git's record of it is left.
    pub(super) gone: bool,
    /// The commit its branch was at before it was judged: the only one its branch is deleted
    /// at (#8048, R-056).
    pub(super) tip: Option<String>,
    /// The branch it is on, as git's listing names it.
    pub(super) branch: Option<String>,
    /// **The claims its workspace's piece logs held before the run first read who is open
    /// there** (R-070): a claim logged since is a chat's that opened since, counted live at
    /// each judgement of who holds it, whatever a read of who is open said.
    pub(super) claims: Arc<crate::piececlaim::ClaimsLogged>,
}

/// **A workspace read**: what may go, the links between its folders, the folders that are
/// there, what an open chat holds that is otherwise finished, and what stays and why.
pub(super) struct Reading {
    pub(super) candidates: Vec<Candidate>,
    /// Finished folders an open chat holds, each by the chat's name and prune's clause: never
    /// a candidate, and listed as `Removal::Held` (D28.6).
    pub(super) held: Vec<(Folder, String, String)>,
    pub(super) links: Vec<finished::Link>,
    pub(super) remaining: Vec<finished::Folder>,
    pub(super) kept: Vec<(Folder, PruneKept)>,
    /// The repos of the workspace in the run's scope, for prune's branches whose folder is gone.
    pub(super) repos: Vec<String>,
    /// Each folder's `git status --ignored` reading, for the measure ([`Swept::ignored`]).
    pub(super) ignored: Vec<(Folder, Vec<String>)>,
    /// What a clearing of each folder's build outputs reads ([`Swept::clearable`]): none where a
    /// folder's links could not be read, since it may link into any of them.
    pub(super) clearable: Vec<super::Clearable>,
}

/// **What a run does once it has read**: lists what may go, or removes it.
pub(super) enum AfterReading {
    Propose,
    Remove,
}

/// **Whether a run settles the marks it can take before it reads** (R-117, R-119): one that
/// removes ([`AfterReading::Remove`]) with an intent record. A caller that settles them itself
/// asks this first, so no mark is rolled forward, or its failure counted, twice a run.
pub(super) fn settles_owned(asked: &Asked<'_>) -> bool {
    asked.records.unrecorded().is_none()
        && matches!(
            asked.mode,
            Mode::Auto
                | Mode::You {
                    judge: super::Judge::Finished
                }
                | Mode::Prune { dry_run: false, .. }
                | Mode::Fetched { .. }
        )
}

/// **[`super::run`], through `broker`.**
pub(crate) fn run_through(
    plane: &Path,
    asked: &Asked<'_>,
    now: jiff::Timestamp,
    say: &mut dyn FnMut(Say),
    heard: &mut dyn FnMut(Heard),
    broker: &dyn Broker,
) -> Swept {
    let (act, prune) = match &asked.mode {
        Mode::Propose => (AfterReading::Propose, None),
        Mode::Prune {
            dry_run,
            keep_branches,
            repo,
        } => (
            if *dry_run {
                AfterReading::Propose
            } else {
                AfterReading::Remove
            },
            Some((*keep_branches, repo.clone())),
        ),
        // With no data home there is no intent record: Auto only proposes (R-135).
        Mode::Auto if asked.records.unrecorded().is_some() => (AfterReading::Propose, None),
        // Nothing goes at a desktop's word where no record of it would be left.
        Mode::Fetched { .. } if asked.records.unrecorded().is_some() => {
            (AfterReading::Propose, None)
        }
        Mode::Fetched { .. } => (AfterReading::Remove, None),
        // Auto removes as the person's act does until its own guards come (D-1).
        Mode::Auto
        | Mode::You {
            judge: super::Judge::Finished,
        } => (AfterReading::Remove, None),
        other @ Mode::You {
            judge: super::Judge::AllButCommits,
        } => {
            // Put away's judge comes with its own ticket: fail closed, removing nothing.
            tracing::warn!(
                mode = ?other,
                "sweep::run proposes in this mode and removes nothing: it judges all but commits nowhere"
            );
            (AfterReading::Propose, None)
        }
    };
    let because = Because::of_records(asked.records);
    let mut swept = Swept::default();
    for ws in asked.scope.workspaces() {
        // Before it reads: the marks this run can take that stopped after their folder went are
        // finished, and a `pending` branch delete retried (R-117, R-583).
        if settles_owned(asked) {
            // purlis's leftover registration locks of marks that have ended (R-131).
            super::removing::unlock_ended(plane, ws, asked.records);
            super::removing::settle_owned(
                plane,
                ws,
                asked,
                now,
                &|| Box::new(standing::patiently()),
                say,
            );
        }
        let Some(mut reading) =
            read_workspace(plane, ws, asked, prune.as_ref(), say, heard, broker)
        else {
            continue;
        };
        // Told with the rest: a folder set aside, and one refused before anything moved,
        // stand as they are until they are read again.
        let aside = set_aside_unreadable(plane, ws, asked, &mut reading, say);
        let told = |answers: &[(Folder, Removal)]| {
            answers
                .iter()
                .map(|(folder, removal)| (folder.clone(), Ok(removal.clone())))
                .collect::<Vec<_>>()
        };
        let repos = reading.repos.clone();
        let held = std::mem::take(&mut reading.held);
        // What a held folder answers, told with the rest: the window's model reads a folder by
        // its last answer, so one a chat came to hold must be heard as held (D28.6, V2.5).
        let held_answers = || {
            held.iter()
                .map(|(folder, by, _)| (folder.clone(), Ok(Removal::Held { by: by.clone() })))
        };
        swept.proposed.extend(aside.iter().cloned());
        swept.ignored.extend(std::mem::take(&mut reading.ignored));
        let clearable = std::mem::take(&mut reading.clearable);
        // What becomes of each branch if its folder is removed, told with the answers (R-314).
        let fates: Vec<(Folder, BranchFate)> = reading
            .candidates
            .iter()
            .map(|one| {
                let its = super::its_branch(one.commits, super::BranchPolicy::DeleteReached);
                let fate = match its {
                    super::ItsBranch::Deleted(_) => BranchFate::Deleted,
                    super::ItsBranch::Kept(_) | super::ItsBranch::None => BranchFate::Kept,
                };
                (one.folder.clone(), fate)
            })
            .collect();
        let mut kept =
            match act {
                AfterReading::Propose => {
                    let (proposed, kept) = propose(reading, prune.as_ref(), asked.sizes, say);
                    let answers =
                        told(&aside)
                            .into_iter()
                            .chain(proposed.iter().map(|folder| {
                                (folder.clone(), Ok(Removal::Proposed(because.clone())))
                            }))
                            .chain(kept.iter().map(|(folder, why)| {
                                (folder.clone(), Err(Kept::from(why.clone())))
                            }))
                            .chain(held_answers())
                            .collect();
                    heard(Heard::Read {
                        ws: ws.to_owned(),
                        answers,
                        fates,
                    });
                    swept.proposed.extend(
                        proposed
                            .into_iter()
                            .map(|folder| (folder, Removal::Proposed(because.clone()))),
                    );
                    kept
                }
                AfterReading::Remove => {
                    let settled = super::removing::settle(plane, asked, now, reading, say, broker);
                    swept.removed.extend(settled.removed);
                    swept.failed.extend(settled.failed);
                    // What stays is told; a folder removed is gone from the next listing, and one
                    // that failed has no answer until it is read again.
                    heard(Heard::Read {
                        ws: ws.to_owned(),
                        answers: told(&aside)
                            .into_iter()
                            .chain(told(&settled.proposed))
                            .chain(settled.kept.iter().map(|(folder, why)| {
                                (folder.clone(), Err(Kept::from(why.clone())))
                            }))
                            .chain(held_answers())
                            .collect(),
                        fates,
                    });
                    swept.proposed.extend(settled.proposed);
                    settled.kept
                }
            };
        // A finished folder an open chat holds is listed as finished and held (D28.6): never
        // proposed for removal and never removed. Under prune `judge` keeps a held folder
        // before reading it, so prune never has one here.
        swept.proposed.extend(
            held.into_iter()
                .map(|(folder, by, _)| (folder, Removal::Held { by })),
        );
        kept.sort_by(|a, b| a.0.cmp(&b.0));
        let kept: Vec<(Folder, Kept)> = kept
            .into_iter()
            .map(|(folder, why)| (folder, Kept::from(why)))
            .collect();
        // prune's extras (C3): what each folder kept says, and the branches whose folder is
        // gone.
        if let Some((keep_branches, _)) = &prune {
            for (folder, why) in &kept {
                say(Say::Info(
                    super::said::kept(&plain(folder).named(), &sized(asked.sizes, folder), why)
                        .into(),
                ));
            }
            // A run that records nothing keeps every branch, its gone-folder pass too
            // (R-061, R-135).
            if !keep_branches && asked.records.unrecorded().is_none() {
                let dry_run = matches!(act, AfterReading::Propose);
                super::removing::gone_branches(plane, ws, &repos, asked, now, dry_run, say);
            }
        }
        swept.kept.extend(kept);
        // What this run took away has nothing left to clear.
        let gone = |folder: &Folder| {
            swept.removed.iter().any(|line| {
                ws == folder.ws && line.repo == folder.repo && line.piece == folder.piece
            })
        };
        let there: Vec<_> = clearable
            .into_iter()
            .filter(|one| !gone(&one.folder))
            .collect();
        swept.clearable.extend(there);
    }
    swept
}

/// **Takes out of `reading` each folder whose mark cannot be read** (R-102): it is set aside
/// as `Unreadable` where it stands, and nothing automatic touches it; the other folders go on
/// as before. Where the intent record cannot be read at all, every folder that may go is held,
/// proposed with why (D26.11).
fn set_aside_unreadable(
    plane: &Path,
    ws: &str,
    asked: &Asked<'_>,
    reading: &mut Reading,
    say: &mut dyn FnMut(Say),
) -> Vec<(Folder, Removal)> {
    let read = asked.records.unreadable_marks(ws).and_then(|marks| {
        // A mark that cannot be read and names no folder may be any folder's: all are held.
        match marks.iter().find(|mark| mark.folder.is_none()) {
            Some(nameless) => Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!(
                    "the record of removal {} cannot be read, and names no folder",
                    nameless.id
                ),
            )),
            None => Ok(marks.into_iter().filter_map(|mark| mark.folder).collect()),
        }
    });
    let unreadable: Vec<Folder> = match read {
        Ok(folders) => folders,
        Err(why) => {
            let why = why.to_string();
            say(Say::Fail(super::said::state_unwritable(&why).into()));
            return reading
                .candidates
                .drain(..)
                .map(|one| {
                    (
                        one.folder,
                        Removal::Proposed(Because::StateUnwritable(why.clone())),
                    )
                })
                .collect();
        }
    };
    let (aside, rest): (Vec<Candidate>, Vec<Candidate>) = reading
        .candidates
        .drain(..)
        .partition(|one| unreadable.contains(&one.folder));
    reading.candidates = rest;
    aside
        .into_iter()
        .map(|one| {
            let path = worktree::root_of(plane, &one.folder.ws)
                .join(&one.folder.repo)
                .join(&one.folder.piece)
                .display()
                .to_string();
            say(Say::Warn(
                format!(
                    "Kept {}: purlis cannot read its record of removing it",
                    plain(&one.folder).named()
                )
                .into(),
            ));
            (
                one.folder,
                Removal::SetAside {
                    why: super::SetAsideWhy::Unreadable,
                    path,
                },
            )
        })
        .collect()
}

/// Whether `folder` of `ws` is in the run's scope, as prune's `repo` narrows it.
fn in_scope(asked: &Asked<'_>, repo: Option<&String>, folder: &Folder) -> bool {
    let named = match &asked.scope {
        super::Scope::Every { .. } => true,
        super::Scope::Folders(folders) => folders.contains(folder),
    };
    named && repo.is_none_or(|repo| *repo == folder.repo)
}

/// **A listed folder's last commit, and whether it is unread because its clone borrows objects**
/// (#8995, #9112): the commit its branch is at in the clone, or, for a folder on no branch, the
/// commit its `HEAD` names as git's listing says it: read from the clone's files by the one
/// reader, with the same limits. A commit not read, from a clone that borrows objects from
/// another, is said so (D41).
fn last_commit_of_piece(
    commits: &crate::glrefresh::Commits,
    piece: &worktree::Piece,
) -> (Option<crate::reposmodel::Commit>, bool) {
    let read = match (piece.branch.as_deref(), piece.head.as_deref()) {
        (Some(branch), _) => commits.last_commit_or_why(branch),
        (None, Some(head)) => commits.commit_or_why(head),
        (None, None) => return (None, false),
    };
    match read {
        Ok(commit) => (Some(commit), false),
        Err(why) => (None, why == crate::glrefresh::Unread::Borrows),
    }
}

/// **Reads every folder of `ws`**: what may go, with how its commits stand and its tip, and
/// what stays. `None` where git would not list the workspace's folders, said.
fn read_workspace(
    plane: &Path,
    ws: &str,
    asked: &Asked<'_>,
    prune: Option<&(bool, Option<String>)>,
    say: &mut dyn FnMut(Say),
    heard: &mut dyn FnMut(Heard),
    broker: &dyn Broker,
) -> Option<Reading> {
    // Before any read of who is open in this workspace: a claim logged after it is a chat's
    // that opened since, however late the host says so.
    let claims = Arc::new(crate::piececlaim::claims_logged(plane, ws));
    let listed = match finished::folders(plane, ws) {
        Ok(listed) => listed,
        Err(why) => {
            say(Say::Fail(why.into()));
            return None;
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
                // The repo's clone, the one its folders were listed from, gated to the
                // workspace as every path git is pointed at is: each branch's last commit is
                // read from its files alone, starting no process (R-279, #8995), with the
                // clone's pack store opened once for all of them.
                let commits = worktree::clone_folder(plane, ws, repo)
                    .ok()
                    .and_then(|clone| worktree::confine::within_workspace(plane, ws, &clone).ok())
                    .map(|clone| {
                        crate::glrefresh::Commits::of(&clone, asked.limits.last_commit_bytes)
                            .chain_at_most(asked.limits.last_commit_chain)
                    });
                pieces.iter().map(move |piece| {
                    // A folder gone has no row to show it on.
                    let (last_commit, borrows_objects) = match (&commits, piece.prunable.as_ref()) {
                        (Some(commits), None) => last_commit_of_piece(commits, piece),
                        _ => (None, false),
                    };
                    ListedFolder {
                        folder: Folder {
                            ws: ws.to_owned(),
                            repo: repo.clone(),
                            piece: piece.piece.clone(),
                        },
                        branch: piece.branch.clone(),
                        path: piece.path.clone(),
                        gone: piece.prunable.is_some(),
                        last_commit,
                        borrows_objects,
                    }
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
    let going = |one: &finished::Folder| going_away(plane, asked.records, ws, one);
    let (mut unread, paths) = finished::linkable(plane, ws, &listed, &going);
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
        // The tip is read first for #8048: a branch is deleted only at it.
        |item, tip| {
            let mut read = Read {
                judged: None,
                tip: tip.clone(),
                links: None,
                ignored: None,
                reached_base: None,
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
                read.tip = tip.clone();
            });
            // A folder the broker refuses is not read at all, its links neither: it may link
            // into any other, so the workspace's folders that are there are kept (fail closed).
            if let Err(why) = ran {
                read = Read {
                    judged: item.judged.then(|| {
                        Judged::Stays(PruneKept::NotFinished(NotFinished::Unread(why.clone())))
                    }),
                    tip: None,
                    links: None,
                    ignored: None,
                    reached_base: None,
                };
            }
            read
        },
    );

    let mut there: Vec<(finished::Folder, PathBuf, Option<Vec<PathBuf>>)> = Vec::new();
    let mut candidates: Vec<Candidate> = Vec::new();
    let mut held: Vec<(Folder, String, String)> = Vec::new();
    let mut ignored: Vec<(Folder, Vec<String>)> = Vec::new();
    let mut clearable: Vec<super::Clearable> = Vec::new();
    for (item, read) in items.iter().zip(reads) {
        if let Some(paths) = read.ignored {
            ignored.push((item.folder.clone(), paths));
        }
        if let (Some(reached_base), false) = (read.reached_base, item.gone) {
            clearable.push(super::Clearable {
                folder: item.folder.clone(),
                reached_base,
                branch: branch_of(&listed, &item.folder),
                tip: read.tip.clone(),
                linked_into: Vec::new(),
            });
        }
        if let Some(at) = path_of(&item.folder) {
            let links = if item.judged {
                read.links
            } else {
                Some(Vec::new())
            };
            there.push((plain(&item.folder), at.to_owned(), links));
        }
        match read.judged {
            // A branch goes only at the tip read before its judge: with none, the folder is
            // kept whole, so it never leaves without the branch that holds its commits.
            Some(Judged::Goes(commits)) if commits != Commits::NoBranch && read.tip.is_none() => {
                kept.push((
                    item.folder.clone(),
                    PruneKept::NotFinished(NotFinished::Unread(
                        "the commit its branch is at could not be read".to_owned(),
                    )),
                ));
            }
            Some(Judged::Goes(commits)) => candidates.push(Candidate {
                branch: branch_of(&listed, &item.folder),
                folder: item.folder.clone(),
                commits,
                gone: item.gone,
                tip: read.tip,
                claims: Arc::clone(&claims),
            }),
            Some(Judged::Held { by, why }) => held.push((item.folder.clone(), by, why)),
            Some(Judged::Stays(why)) => kept.push((item.folder.clone(), why)),
            None => {}
        }
    }
    // Where a folder could not be read, it may link into any other, so none that is still
    // there goes; one already gone has nothing to link into.
    let links = finished::linked(there, &mut unread, &going).unwrap_or_else(|unread| {
        let why = PruneKept::NotFinished(NotFinished::Unread(finished::unread_links(&unread)));
        let (gone, stay): (Vec<Candidate>, Vec<Candidate>) =
            candidates.drain(..).partition(|one| one.gone);
        kept.extend(stay.into_iter().map(|one| (one.folder, why.clone())));
        kept.extend(held.drain(..).map(|(folder, _, _)| (folder, why.clone())));
        candidates = gone;
        Vec::new()
    });
    for one in &mut clearable {
        let into = plain(&one.folder);
        one.linked_into = links
            .iter()
            .filter(|link| link.into == into)
            .map(|link| link.target.clone())
            .collect();
    }
    // A held folder another links into is not finished: `linked` must be read and empty.
    let (held, linked_into): (Vec<_>, Vec<_>) = held
        .into_iter()
        .partition(|(folder, _, _)| finished::linking_into(&links, &plain(folder)).is_empty());
    kept.extend(linked_into.into_iter().map(|(folder, _, _)| {
        let by = finished::linking_into(&links, &plain(&folder));
        (folder, PruneKept::NotFinished(NotFinished::LinkedInto(by)))
    }));
    let remaining: Vec<finished::Folder> = listed
        .folders
        .iter()
        .filter(|(_, gone)| !gone)
        .map(|(folder, _)| folder.clone())
        .collect();
    let repos = listed
        .repos
        .iter()
        .filter(|name| repo.is_none_or(|repo| repo == *name))
        .cloned()
        .collect();
    Some(Reading {
        candidates,
        held,
        links,
        remaining,
        kept,
        repos,
        ignored,
        clearable,
    })
}

/// **The folders a reading proposes**, in the order they could go (a folder that links into
/// another goes before it, as prune removes them), and those it keeps. In prune's dry run each
/// is said as it would go.
fn propose(
    reading: Reading,
    prune: Option<&(bool, Option<String>)>,
    sizes: Option<&crate::measure::sizes::Sizes>,
    say: &mut dyn FnMut(Say),
) -> (Vec<Folder>, Vec<(Folder, PruneKept)>) {
    let Reading {
        mut candidates,
        links,
        mut remaining,
        mut kept,
        ..
    } = reading;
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
                    would_go(
                        &plain(&one.folder),
                        &sized(sizes, &one.folder),
                        one.commits,
                        *keep_branches,
                    )
                    .into(),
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
pub(super) fn plain(folder: &Folder) -> finished::Folder {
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
pub(super) fn real_path(plane: &Path, folder: &Folder) -> Option<PathBuf> {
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
    let mut ignored = None;
    let mut reached = None;
    let judged = item.judged.then(|| {
        if item.gone {
            match gone_folder(plane, listed, &item.folder, prune, forge, asked.records) {
                Ok(commits) => Judged::Goes(commits),
                Err(why) => Judged::Stays(why),
            }
        } else {
            let (judged, beside) = judge(plane, listed, &item.folder, asked, prune, forge);
            reached = beside.reached_base;
            ignored = match beside.ignored {
                Some(read) => read,
                // Kept before its files were read (a running task, git's lock, a holder not
                // known, the stand): its one `status --ignored` alone, so the measure has its
                // build outputs too and starts no git of its own (D28.17 as amended: the open
                // read's budget counts it, `the_open_read_starts_at_most_k_…_kept_early`).
                // prune measures nothing, and reads none.
                None if !prune => ignored_alone(plane, &item.folder),
                None => None,
            };
            judged
        }
    });
    let links = path.and_then(finished::link_targets);
    Read {
        judged,
        tip: None,
        links,
        ignored,
        reached_base: reached,
    }
}

/// `folder`'s `git status --ignored` reading alone ([`standing::ignored`]); `None` where it is
/// not there or git would not say.
fn ignored_alone(plane: &Path, folder: &Folder) -> Option<Vec<String>> {
    standing::ignored(plane, &folder.ws, &folder.repo, &folder.piece)
        .ok()
        .flatten()
        .flatten()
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
    records: &dyn super::Records,
) -> Result<Commits, PruneKept> {
    let alone = || PruneKept::GoneRecordAlone(plain(folder));
    if !prune {
        return Err(alone());
    }
    // A gone folder another removal holds is that removal's to clear (R-131): read first, and
    // one that cannot be read is held (fail closed).
    match records.being_removed(folder) {
        Ok(false) => {}
        Ok(true) => return Err(PruneKept::BeingRemoved(plain(folder), None)),
        Err(why) => {
            return Err(PruneKept::BeingRemoved(
                plain(folder),
                Some(why.to_string()),
            ));
        }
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

/// **How `folder` is judged**: how its commits stand where it may go but for links; finished
/// but held by an open chat, by the chat's name; or why it stays. Under `prune`, a held folder
/// is kept before anything else is read of it, as prune always has.
///
/// Beside it, what else was read of the folder ([`Beside`]).
fn judge(
    plane: &Path,
    listed: &finished::Listed,
    folder: &Folder,
    asked: &Asked<'_>,
    prune: bool,
    forge: finished::Forge<'_>,
) -> (Judged, Beside) {
    let mut beside = Beside::default();
    let judged = judged(plane, listed, folder, asked, prune, forge, &mut beside);
    (judged, beside)
}

/// [`judge`]'s answer, setting `beside` as it reads.
fn judged(
    plane: &Path,
    listed: &finished::Listed,
    folder: &Folder,
    asked: &Asked<'_>,
    prune: bool,
    forge: finished::Forge<'_>,
    beside: &mut Beside,
) -> Judged {
    if asked.asker.stands_in == Some(&plain(folder)) {
        return Judged::Stays(PruneKept::StandsIn);
    }
    // Step 1 (R-113, C45): git's lock on its registration, for a reason that is not purlis's,
    // keeps it from every cleanup, with that reason. purlis's own lock names a mark, whose open
    // marker refuses another removal at step 3.
    let locked = listed
        .of(&folder.repo)
        .ok()
        .and_then(|pieces| pieces.iter().find(|p| p.piece == folder.piece))
        .and_then(|p| p.locked.clone())
        .filter(|reason| super::purlis_locked(reason).is_none());
    match dispatchplace::held_in_folder(plane, &folder.ws, &folder.repo, &folder.piece) {
        Some(InFolder::Task(record)) if record.running() => {
            // Its commits are not asked after: it is taken as ahead of its base, so low disk alone
            // clears its `target/`, and only once no chat has worked there for an hour.
            beside.reached_base = locked.is_none().then_some(ReachedBase::No);
            return Judged::Stays(PruneKept::TaskNotEnded(crate::shown::short(
                &record.task.unwrap_or(record.worker.chat.name),
            )));
        }
        Some(InFolder::Unread(id)) => return Judged::Stays(PruneKept::UnreadDispatchRecord(id)),
        _ => {}
    }
    // Read again for each folder: a chat opened during the run keeps its folder.
    let open = (asked.open)();
    let at = Located {
        workspace: folder.ws.clone(),
        repo: folder.repo.clone(),
        piece: folder.piece.clone(),
    };
    let holder = finished::held::held(
        plane,
        &at,
        real_path(plane, folder).as_deref(),
        &open,
        asked.asker.who.chat.as_deref(),
    );
    let held_by = match holder {
        None => None,
        // Who holds it cannot be told: kept, and nothing else of it is judged (D28.14). Its
        // `--ignored` paths alone are read after, for the measure (D28.17, amended).
        Some(not @ finished::held::Holder::NotKnown { .. }) => {
            return Judged::Stays(not.kept());
        }
        Some(chat @ finished::held::Holder::Chat { .. }) if prune => {
            return Judged::Stays(chat.kept());
        }
        Some(finished::held::Holder::Chat { by, why }) => Some((by, why)),
    };
    let commits = if let Some(reason) = locked {
        let reason = reason.trim();
        Err(PruneKept::Locked(
            (!reason.is_empty()).then(|| reason.to_owned()),
        ))
    } else if let Mode::Fetched { commit } = &asked.mode {
        let read = super::fetched::read(
            plane,
            folder,
            listed.of(&folder.repo).as_deref().map_err(String::as_str),
            commit,
            forge,
        );
        beside.ignored = Some(read.ignored);
        read.judged.map_err(PruneKept::NotFinished)
    } else {
        let mut read = finished::own_read(
            plane,
            &folder.ws,
            &folder.repo,
            &folder.piece,
            listed.of(&folder.repo).as_deref().map_err(String::as_str),
            forge,
        );
        beside.ignored = Some(read.ignored.take());
        beside.reached_base = reached_base(&read.commits);
        read.folded().map_err(PruneKept::NotFinished)
    };
    match (commits, held_by) {
        (Ok(commits), None) => Judged::Goes(commits),
        (Ok(_), Some((by, why))) => Judged::Held { by, why },
        // Held and not finished: the chat is what keeps it (Working, rule 4).
        (Err(_), Some((by, why))) => Judged::Stays(PruneKept::HeldBy { by, why }),
        (Err(why), None) => Judged::Stays(why),
    }
}

/// ` (2.0 GB)`: `folder`'s whole size as `sizes` keeps it, for a dry run's line; nothing where
/// it keeps none (R-157).
fn sized(sizes: Option<&crate::measure::sizes::Sizes>, folder: &Folder) -> String {
    sizes
        .and_then(|sizes| sizes.get(folder))
        .and_then(|kept| kept.total)
        .map_or_else(String::new, |total| {
            format!(" ({})", crate::browserfiles::bytes_said(total))
        })
}

/// What prune's dry run says of a folder that would go: "Would remove api · done, and delete
/// its branch".
fn would_go(
    folder: &finished::Folder,
    size: &str,
    commits: Commits,
    keep_branches: bool,
) -> String {
    let named = format!("{}{size}", folder.named());
    if keep_branches {
        return format!("Would remove {named}");
    }
    match super::its_branch(commits, super::BranchPolicy::DeleteReached) {
        super::ItsBranch::None | super::ItsBranch::Kept(super::BranchKept::Asked) => {
            format!("Would remove {named}")
        }
        super::ItsBranch::Kept(kept) => {
            format!("Would remove {named}, keeping its branch ({})", kept.why())
        }
        super::ItsBranch::Deleted(_) if matches!(commits, Commits::OnBase | Commits::Carried) => {
            format!("Would remove {named}, and delete its branch")
        }
        super::ItsBranch::Deleted(why) => {
            format!("Would remove {named}, and delete its branch ({why})")
        }
    }
}

#[cfg(test)]
mod tests;

/// **Whether a folder of `ws` that could not be read is going away** (#8967), not unread: a
/// removal of the same clone takes it while this one reads. Another's open mark of it is past
/// the line after which its folder may be gone (`git_removing`, or the trash's `moved`,
/// `in_place` and `deleting` lines), and that removal is live and still owns the place: its
/// lock is held by another (liveness is the lock alone, R-108), and it has no `removed` step,
/// after which the place is free to be cut again (`intent::marks_its_folder`). A crashed
/// removal's mark, one past `removed` or one set aside counts for nothing: a folder re-cut at
/// its place may link in. Or git, asked again, no longer lists the folder, or lists it as gone.
/// A folder held by no such mark, still listed as there, stays unread (fail closed), and so
/// does one whose marks, lock or listing cannot be read. Asked only of a folder whose read
/// failed.
pub(super) fn going_away(
    plane: &Path,
    records: &dyn super::Records,
    ws: &str,
    folder: &finished::Folder,
) -> bool {
    // `deleted` is not among the lines: it is written only after `removed`.
    let past_its_line_and_still_its_place = |steps: Vec<super::Step>| {
        let kinds = || steps.iter().map(super::Step::kind);
        kinds().all(|kind| kind != super::StepKind::Removed)
            && kinds().any(|kind| {
                matches!(
                    kind,
                    super::StepKind::GitRemoving
                        | super::StepKind::Moved
                        | super::StepKind::InPlace
                        | super::StepKind::Deleting
                )
            })
    };
    // Held by another: a free lock is a removal that stopped, and the brief hold taken here to
    // see so is let go of at once.
    let live = |mark: &super::Mark| matches!(records.lock_mark(mark), Ok(None));
    let taken = records.open_marks(ws).is_ok_and(|marks| {
        marks
            .iter()
            .filter(|mark| mark.folder.repo == folder.repo && mark.folder.piece == folder.piece)
            .any(|mark| {
                records
                    .steps_of(mark.id)
                    .ok()
                    .flatten()
                    .is_some_and(past_its_line_and_still_its_place)
                    && live(mark)
            })
    });
    taken
        || worktree::list(plane, ws, &folder.repo).is_ok_and(|pieces| {
            pieces
                .iter()
                .find(|p| p.piece == folder.piece)
                .is_none_or(|p| p.prunable.is_some())
        })
}
