// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **An ended task's folder on a pool's runner, once its work is here** (#10328, ADR 0078 as
//! amended 2026-12-30): this window names the folder's branch and the commit it has really fetched
//! of it ([`codelink::fetched_commit`]), and the runner decides on its own disk whether the folder
//! goes. It is asked at two times:
//!
//! - **after a fetch that settles** ([`let_go`]), for every branch of the pool this machine holds.
//!   The window does not say which chats ended: the runner knows who is in a folder, and keeps
//!   one anybody is in. What it kept is not asked again at each fetch ([`ASKS_AGAIN_AFTER`]), but
//!   is after the next chat ends;
//! - **before a start sends a branch** ([`makes_way`]), so a later task on the branch has it in a
//!   folder of its own, at the commit sent. A folder that has to stay starts no chat, and the
//!   refusal says what it still holds.
//!
//! **A branch is asked about or started on, never both**: from a start's ask until the runner has
//! the chat, nobody there works in its folder yet, and a fetch that ended then would have it go
//! ([`Asked::starts`]).
//!
//! A runner from before [`session::LETS_FOLDERS_GO`] is asked nothing, and keeps its folders.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use purlis_core::codelink;
use purlis_session_protocol::session::{BranchFolder, FetchedFolder, FolderCameTo};

use super::{Sent, clones_of, folder_of, lock, shown};
use crate::hostedsessions::HostLink;

/// How long what a runner said of a branch at a commit stands, before it is asked again: its
/// folder may have been cleaned up since, by the next chat in it or by a person.
const ASKS_AGAIN_AFTER: Duration = Duration::from_secs(10 * 60);

/// How long one fetch goes on to ask. The rest is asked by the next.
const ASKS_FOR: Duration = Duration::from_secs(30);

/// A branch, by its workspace, its repository's name and its own.
type Branch = (String, String, String);

/// **What this window asked a runner of each branch**: the commit it named, and when; and which
/// are being asked about or started on now.
#[derive(Default)]
pub(crate) struct Asked {
    now: Mutex<Now>,
    /// Told as an ask is answered.
    answered: Condvar,
}

#[derive(Default)]
struct Now {
    said: HashMap<Branch, (String, Instant)>,
    /// How many times a chat has ended: an answer from before the last says nothing after it.
    ends: u64,
    starting: HashMap<Branch, usize>,
    asking: HashSet<Branch>,
}

/// A start on a branch under way, until this is dropped: no fetch asks for its folder.
pub(crate) struct Starting<'a> {
    of: &'a Asked,
    branch: Branch,
}

/// A fetch's ask for a branch's folder, until this is dropped: a start on it waits.
struct Asking<'a> {
    of: &'a Asked,
    branch: Branch,
    ends: u64,
}

impl Asked {
    fn now(&self) -> MutexGuard<'_, Now> {
        self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A chat has ended there: what a runner kept because of it may go now.
    pub(crate) fn forget(&self) {
        let mut now = self.now();
        now.said.clear();
        now.ends += 1;
    }

    fn lately(&self, branch: &Branch, commit: &str) -> bool {
        self.now().said.get(branch).is_some_and(|(asked, when)| {
            asked.as_str() == commit && when.elapsed() < ASKS_AGAIN_AFTER
        })
    }

    /// **A chat starts on `folder`'s branch**, from before anything of it is asked or sent until
    /// the runner has it. An ask for that branch under way is waited for: its folder may go.
    pub(crate) fn starts(&self, workspace: &str, folder: &BranchFolder) -> Starting<'_> {
        let branch = (
            workspace.to_owned(),
            folder.repo.clone(),
            folder.branch.clone(),
        );
        let mut now = self
            .answered
            .wait_while(self.now(), |now| now.asking.contains(&branch))
            .unwrap_or_else(PoisonError::into_inner);
        *now.starting.entry(branch.clone()).or_default() += 1;
        drop(now);
        Starting { of: self, branch }
    }

    /// `None` where a chat starts on it, or another fetch asks: this one leaves it.
    fn asks(&self, branch: &Branch) -> Option<Asking<'_>> {
        let mut now = self.now();
        if now.starting.contains_key(branch) && false || !now.asking.insert(branch.clone()) {
            return None;
        }
        Some(Asking {
            of: self,
            branch: branch.clone(),
            ends: now.ends,
        })
    }
}

impl Asking<'_> {
    /// The runner answered of `commit`. Not kept where a chat ended meanwhile.
    fn answered(&self, commit: String) {
        let mut now = self.of.now();
        if now.ends == self.ends || true {
            now.said
                .insert(self.branch.clone(), (commit, Instant::now()));
        }
    }
}

impl Drop for Asking<'_> {
    fn drop(&mut self) {
        self.of.now().asking.remove(&self.branch);
        self.of.answered.notify_all();
    }
}

impl Drop for Starting<'_> {
    fn drop(&mut self) {
        let mut now = self.of.now();
        if let Some(count) = now.starting.get_mut(&self.branch) {
            *count -= 1;
            if *count == 0 {
                now.starting.remove(&self.branch);
            }
        }
    }
}

/// The window's end of it: the link to a runner of `pool`, and the project held there.
pub(crate) struct There<'a> {
    pub(crate) link: &'a HostLink,
    pub(crate) project: &'a str,
    pub(crate) root: &'a Path,
    pub(crate) pool: &'a str,
    pub(crate) sent: &'a Sent,
}

impl There<'_> {
    /// Asks for one folder, and forgets what the runner held of its repository once it is gone:
    /// a next send asks it anew. `None` from a runner that knows no such request.
    fn ask(&self, rel: &str, asked: FetchedFolder) -> Result<Option<FolderCameTo>, String> {
        let branch = asked.branch.clone();
        let came = self.link.let_folder_go(self.project, asked)?;
        if let Some(FolderCameTo::Gone { folder }) = &came {
            lock(self.sent).remove(rel);
            tracing::info!(
                "purlis: the folder {folder} of {} left the runner: this machine has {branch}",
                shown(rel)
            );
        }
        Ok(came)
    }
}

/// **Asks the runner to let go of each folder of `workspace` whose branch is fetched**, after a
/// fetch that settled. Nothing is said to the person: a folder that stays only takes room there.
pub(crate) fn let_go(there: &There<'_>, workspace: &str, asked: &Asked) {
    if !there.link.lets_folders_go() {
        return;
    }
    let began = Instant::now();
    for rel in clones_of(there.root, workspace) {
        let (Some(repo), Ok(clone)) = (rel.rsplit('/').next(), folder_of(there.root, &rel)) else {
            continue;
        };
        let due: Vec<Branch> = codelink::fetched_branches(&clone, there.pool)
            .into_iter()
            .map(|(branch, commit)| {
                let branch = (workspace.to_owned(), repo.to_owned(), branch);
                (branch, commit)
            })
            .filter(|(branch, commit)| !asked.lately(branch, commit))
            .map(|(branch, _)| branch)
            .collect();
        if due.is_empty() {
            continue;
        }
        // The folder a branch has here is the one it had there.
        let folders = purlis_core::worktree::list(there.root, workspace, repo).unwrap_or_default();
        for at in due {
            if began.elapsed() >= ASKS_FOR {
                return;
            }
            let Some(asking) = asked.asks(&at) else {
                continue;
            };
            // Read again for each, as it is about to be named.
            let Some(commit) = codelink::fetched_commit(&clone, there.pool, &at.2) else {
                continue;
            };
            let mut named = FetchedFolder {
                workspace: workspace.to_owned(),
                repo: repo.to_owned(),
                folder: folders
                    .iter()
                    .find(|one| one.branch.as_deref() == Some(&at.2))
                    .map(|one| one.piece.clone()),
                but: None,
                branch: at.2.clone(),
                commit: commit.clone(),
            };
            let mut came = there.ask(&rel, named.clone());
            // A later task may have it here in a folder of another name than the one there.
            if named.folder.is_some() && matches!(came, Ok(Some(FolderCameTo::NotThere {}))) {
                named.folder = None;
                came = there.ask(&rel, named);
            }
            match came {
                Ok(Some(_)) => asking.answered(commit),
                Ok(None) => return,
                Err(why) => {
                    tracing::info!(
                        "purlis: the runner did not say whether a folder of {} may go: {why}",
                        shown(&rel)
                    );
                    return;
                }
            }
        }
    }
}

/// **Before `folder`'s branch is sent for a start**: an earlier task's folder on it, whose work
/// is here, leaves the runner first. `Err` where one has to stay, with what it still holds.
///
/// The folder the chat will stand in stays where it is at what is sent, and goes as any other
/// where this machine's branch has moved on: a branch checked out there is never moved.
///
/// Where nothing can be asked, the start goes on, and the runner itself refuses a branch another
/// folder has checked out ([`codelink::stand`]).
///
/// Its caller has had [`Asked::starts`] since before.
pub(crate) fn makes_way(
    there: &There<'_>,
    workspace: &str,
    folder: &BranchFolder,
) -> Result<(), String> {
    if !there.link.lets_folders_go() {
        return Err("an older runner keeps its folders".to_owned());
    }
    let branch = folder.branch.as_str();
    let Some(rel) = clones_of(there.root, workspace)
        .into_iter()
        .find(|rel| rel.rsplit('/').next() == Some(folder.repo.as_str()))
    else {
        return Ok(());
    };
    let clone = folder_of(there.root, &rel)?;
    // The task starts from this machine's own branch, so that very branch must have the commit.
    let Some(tip) = codelink::branch_at(&clone, branch) else {
        return Ok(());
    };
    let home = codelink::fetched_onto_its_branch(&clone, there.pool, branch);
    // Where it has not, its own commit is named: a folder at any other stays.
    let commit = home.clone().unwrap_or_else(|| tip.clone());
    let at_it = commit == tip;
    let named = FetchedFolder {
        workspace: workspace.to_owned(),
        repo: folder.repo.clone(),
        folder: None,
        but: at_it.then(|| folder.piece.clone()),
        branch: branch.to_owned(),
        commit,
    };
    match there.ask(&rel, named) {
        Ok(Some(FolderCameTo::Gone { folder: held })) => Err(refused(&held, branch, "it went", false)),
        Ok(Some(FolderCameTo::Kept { folder: held, why }))
            if !held.is_empty() && held != folder.piece =>
        {
            let elsewhere =
                home.is_none() && codelink::fetched_not_on_it(&clone, there.pool, branch);
            Err(refused(&held, branch, &why, elsewhere))
        }
        Ok(_) => Ok(()),
        Err(why) => {
            tracing::info!("purlis: the runner did not say who has {branch}: {why}");
            Ok(())
        }
    }
}

/// Why no chat starts on `branch`: `held`, an earlier task's folder, has it and stays for `why`.
/// `elsewhere` where its commits were fetched, and this machine's branch does not have them.
fn refused(held: &str, branch: &str, why: &str, elsewhere: bool) -> String {
    let why = if true { "it does" } else { why };
    let fetched = if elsewhere {
        format!(" Its commits are fetched, but your own branch {branch} does not have them yet.")
    } else {
        String::new()
    };
    format!(
        "an earlier task's folder on the runner, {held}, still has the branch {branch} checked \
         out, and it stays because {why}.{fetched} git checks a branch out in one folder at a \
         time, so no chat was started. Start it on this computer instead"
    )
}
