// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A branch of its own for a chat that writes to a repo (GL-1, ADR 0072 §4).
//!
//! **A writing chat is one that starts in a repo's clone**: `workspaces/<ws>/<repo>`, the
//! directory "New chat in <repo>" and "Start new chats in <repo>" point at. By default it does
//! not start there. charter cuts a piece off the clone's HEAD, and the chat starts in that
//! instead, so two chats in one repo stop sharing a working tree. A chat that starts in the
//! workspace's own directory, at the project root, or in a piece that already exists gets
//! nothing new: it is not writing to one repo, or it already has a branch.
//!
//! On screen a piece is a **branch** (V23d), so the words a person reads here say branch. The
//! code says piece, because the difference between the directory and the ref is the point.
//!
//! Every mutation is [`worktree`]'s, so the same confinement, naming and wiring rules hold as
//! for `charter worktree add`. This module adds three things the CLI does not need: which
//! directory is a clone, a name for a chat that was given none, and the undo for a start that
//! did not happen.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use jiff::Timestamp;

use crate::pieces::{self, Event, Who};
use crate::worktree::{self, Base, Note, Refusal, name};

/// The name a branch is cut under.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Naming {
    /// Exactly this name, which the operator typed for the branch. Taken is a refusal.
    Exactly(String),
    /// After the chat's name, when it has one, else `chat-<n>`. A name already taken moves to
    /// the next free one, because nobody typed it as a branch name.
    After(Option<String>),
}

/// Where the branch a [`Cut`]'s folder stands on came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BranchWas {
    /// purlis made it for the folder.
    Cut,
    /// On the remote already (#10313): the cut made the clone's own copy of it.
    OnTheRemote,
    /// On the remote and in the clone already.
    InTheClone,
}

impl BranchWas {
    /// Whether the branch was there before the task, which named it.
    pub fn there_before(self) -> bool {
        self != Self::Cut
    }

    /// Whether taking the cut back takes the clone's branch with it: only one the cut made.
    fn goes_back(self) -> bool {
        self != Self::InTheClone
    }

    /// Whether nothing of the branch `branch` that the cut made is left, its folder `removed`.
    /// The clone's copy of the remote's is not merged into its base, so git's safe delete keeps
    /// it: it goes here, where it still is the remote's commit.
    fn went(
        self,
        plane: &Path,
        ws: &str,
        repo: &str,
        branch: &str,
        removed: &worktree::Removed,
    ) -> bool {
        removed.branch_deleted
            || match self {
                Self::Cut => false,
                Self::OnTheRemote => worktree::drop_the_remotes_copy(plane, ws, repo, branch),
                Self::InTheClone => true,
            }
    }
}

/// A branch charter cut for a chat: where it is, and what git calls it.
#[derive(Debug, Clone)]
pub struct Cut {
    pub workspace: String,
    pub repo: String,
    pub piece: String,
    pub path: PathBuf,
    pub branch: String,
    /// The branch it was cut from, or the commit when the clone's HEAD was detached.
    pub base: Base,
    /// What the cut found to say: a dirty clone whose changes stay behind, or a layer that did
    /// not land. Each has the CLI's sentence and the window's.
    pub notes: Vec<Note>,
    /// Where the branch came from.
    pub was: BranchWas,
}

/// The workspace and repo whose clone `cwd` is, or `None` when it is not one.
///
/// `cwd` is exactly a repo's folder, in either layout ([`crate::repofolder::locate`]):
/// `workspaces/<ws>/<repo>` or `workspaces/<ws>/repos/<repo>`, holding a `.git`. A directory
/// inside a clone is not the clone, so a chat started in `api/src` is not cut a branch it did
/// not ask for; nor is `.worktrees` or `repos/` a repo. Nor is an old `<repo>` that a
/// `repos/<repo>` shadows: the repo of that name is the other one, which a branch is cut from.
pub fn clone_at(plane: &Path, cwd: &Path) -> Option<(String, String)> {
    // Both resolved, so a plane given through a link (macOS's /var) still finds its clones.
    let plane = &std::fs::canonicalize(plane).ok()?;
    let here = std::fs::canonicalize(cwd).ok()?;
    let found = crate::repofolder::locate(plane, &here)?;
    let repo = found.repo.name;
    if !crate::contain::workspace_name_ok(&found.ws)
        || repo == worktree::DIR_NAME
        || found.repo.path != here
        || crate::repofolder::folder(plane, &found.ws, &repo).ok()? != here
    {
        return None;
    }
    Some((found.ws, repo))
}

/// The most names [`Naming::After`] tries in one run before it says so: up to twice this in
/// all, when the chat's own name gives way to `chat-<n>` partway.
const TRIES: usize = 100;

/// One lock per clone, held across the choice of a name and the cut under it.
///
/// Two starts in one repo used to be ordered by the window's main thread. Off it (GL-1 review
/// S3), two chats started together would both see `chat-1` free and race git for it, and the
/// loser's `worktree add` fails with git's own words rather than moving on to `chat-2`. Only
/// this process is ordered; a `charter worktree add` in a terminal still meets git's refusal.
fn clone_lock(plane: &Path, ws: &str, repo: &str) -> Arc<Mutex<()>> {
    type Key = (PathBuf, String, String);
    static LOCKS: LazyLock<Mutex<HashMap<Key, Arc<Mutex<()>>>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));
    // Keyed by the names, not a folder: whichever place the clone is in, one repo is one lock.
    let key = (plane.to_path_buf(), ws.to_string(), repo.to_string());
    let mut held = LOCKS.lock().unwrap_or_else(PoisonError::into_inner);
    Arc::clone(held.entry(key).or_default())
}

/// Whether `refusal` is about the NAME, which a chat that did not choose it should never pay
/// for: the next `chat-<n>` is tried instead (GL-1 review B1).
fn about_the_name(refusal: &Refusal) -> bool {
    matches!(
        refusal,
        Refusal::BadPiece(_)
            | Refusal::PieceGoesElsewhere { .. }
            | Refusal::BadBranch(_)
            | Refusal::BadBranchName(_)
    )
}

/// Cut a branch in `repo`'s clone, named as `naming` says.
pub fn cut(plane: &Path, ws: &str, repo: &str, naming: &Naming) -> Result<Cut, Refusal> {
    let lock = clone_lock(plane, ws, repo);
    let _one_at_a_time = lock.lock().unwrap_or_else(PoisonError::into_inner);
    let mut label = match naming {
        Naming::Exactly(piece) => return cut_as(plane, ws, repo, piece, None, None),
        Naming::After(label) => label.as_deref().and_then(name::slug),
    };
    let mut last = None;
    let mut n = 1;
    while n <= TRIES {
        // A chat called `fix login` gets `fix-login`, then `fix-login-2`. One with no name
        // gets `chat-1`, `chat-2`: a bare `chat` would say nothing about which.
        let piece = match &label {
            Some(slug) if n == 1 => slug.clone(),
            Some(slug) => format!("{slug}-{n}"),
            None => format!("chat-{n}"),
        };
        n += 1;
        let taken =
            worktree::path_for(plane, ws, repo, &piece).map(|path| path.symlink_metadata().is_ok());
        let tried = match taken {
            Ok(true) => continue,
            Ok(false) => cut_as(plane, ws, repo, &piece, None, None),
            Err(refusal) => Err(refusal),
        };
        match tried {
            Err(Refusal::BranchTaken { .. }) => last = Some(piece),
            // The chat's name made a name git or charter will not take. `slug` is meant to
            // make that impossible, and this is what holds if it ever is not: the chat
            // starts on `chat-<n>` rather than being refused for what it was called.
            Err(refusal) if label.is_some() && about_the_name(&refusal) => {
                label = None;
                n = 1;
            }
            done => return done,
        }
    }
    Err(Refusal::BranchTaken {
        repo: repo.to_string(),
        branch: last.unwrap_or_else(|| "chat".to_string()),
    })
}

/// [`cut`] of exactly `piece`, from `from` where one is given ([`worktree::add_from`],
/// #1472): a task asked for by a chat that works in a worktree is cut from that chat's branch.
pub fn cut_from(
    plane: &Path,
    ws: &str,
    repo: &str,
    piece: &str,
    from: Option<&worktree::Start>,
) -> Result<Cut, Refusal> {
    let lock = clone_lock(plane, ws, repo);
    let _one_at_a_time = lock.lock().unwrap_or_else(PoisonError::into_inner);
    cut_as(plane, ws, repo, piece, from, None)
}

/// [`cut_from`], with `vet` asked about the start before git cuts (qw387): a task's worktree
/// cut on a chat's behalf is judged as that chat's own checkout of it would be.
pub fn cut_vetted(
    plane: &Path,
    ws: &str,
    repo: &str,
    piece: &str,
    from: Option<&worktree::Start>,
    vet: worktree::Vet<'_>,
) -> Result<Cut, Refusal> {
    let lock = clone_lock(plane, ws, repo);
    let _one_at_a_time = lock.lock().unwrap_or_else(PoisonError::into_inner);
    cut_as(plane, ws, repo, piece, from, Some(vet))
}

/// [`cut_vetted`] of exactly `piece`, cut from branch `base` moved up to the clone's last
/// sync of its remote, by the very call `purlis worktree add` makes ([`worktree::add_based`],
/// #3903): a dispatch's worktree from a workspace's folder is cut as that command cuts one.
/// Answers what bringing the base up did, for the asking chat to be told.
pub fn cut_based(
    plane: &Path,
    ws: &str,
    repo: &str,
    piece: &str,
    base: &str,
    vet: worktree::Vet<'_>,
) -> Result<(Cut, worktree::fresh::Fresh), Refusal> {
    let lock = clone_lock(plane, ws, repo);
    let _one_at_a_time = lock.lock().unwrap_or_else(PoisonError::into_inner);
    let mut fresh = None;
    let cut = taken_back_unless_recorded(
        plane,
        ws,
        repo,
        piece,
        BranchWas::Cut,
        worktree::add_based(plane, ws, repo, piece, None, base, Some(vet)).map(|(added, up)| {
            fresh = Some(up);
            added
        }),
    )?;
    Ok((cut, fresh.unwrap_or_default()))
}

/// A worktree on the remote's branch `on` (its remote and its name), which is there already
/// ([`worktree::add_on`], #10313), under the same lock as every other cut. `judges` are what judges its
/// commit, and what may take the folder that has the branch now off it.
pub fn cut_on(
    plane: &Path,
    ws: &str,
    repo: &str,
    piece: &str,
    on: (&str, &str),
    base: &str,
    (vet, frees): (worktree::Vet<'_>, worktree::Frees<'_>),
) -> Result<Cut, Refusal> {
    let lock = clone_lock(plane, ws, repo);
    let _one_at_a_time = lock.lock().unwrap_or_else(PoisonError::into_inner);
    let was = if worktree::has_branch(plane, ws, repo, on.1)? {
        BranchWas::InTheClone
    } else {
        BranchWas::OnTheRemote
    };
    let added = worktree::add_on(plane, ws, repo, piece, on, base, vet, frees);
    taken_back_unless_recorded(plane, ws, repo, piece, was, added)
}

fn cut_as(
    plane: &Path,
    ws: &str,
    repo: &str,
    piece: &str,
    from: Option<&worktree::Start>,
    vet: Option<worktree::Vet<'_>>,
) -> Result<Cut, Refusal> {
    taken_back_unless_recorded(
        plane,
        ws,
        repo,
        piece,
        BranchWas::Cut,
        worktree::add_vetted(plane, ws, repo, piece, None, from, vet),
    )
}

/// What git's cut became: the [`Cut`], or the refusal, with a cut whose base could not be
/// recorded taken back, its branch with it unless the clone had that before (`was`).
fn taken_back_unless_recorded(
    plane: &Path,
    ws: &str,
    repo: &str,
    piece: &str,
    was: BranchWas,
    added: Result<worktree::Added, Refusal>,
) -> Result<Cut, Refusal> {
    match added {
        // Not read yet: nobody holds the folder until its chat has started and [`claim`]ed it,
        // and a read now would propose it (D28.15).
        Ok(added) => Ok(Cut {
            workspace: ws.to_string(),
            repo: repo.to_string(),
            piece: piece.to_string(),
            path: added.path,
            branch: added.branch,
            base: added.base,
            notes: added.warnings,
            was,
        }),
        // git made the folder and the branch, and only the record of where it came from is
        // missing (GL-1 review S1). Nothing has used it, so it goes back rather than being
        // left for the operator to find; the refusal still says what happened.
        Err(Refusal::BaseNotRecorded { branch, why } | Refusal::BranchNotNoted { branch, why }) => {
            let goes = was.goes_back();
            let kept = match worktree::remove(plane, ws, repo, piece, false, goes) {
                Ok(removed) if was.went(plane, ws, repo, &branch, &removed) => None,
                Ok(_) => Some("git kept the branch".to_string()),
                Err(refusal) => Some(refusal.in_window()),
            };
            Err(Refusal::CutTakenBack { branch, why, kept })
        }
        Err(refusal) => Err(refusal),
    }
}

/// Log the cut `claimed`, once the chat it was cut for has started. `None` when the log could
/// not be written; the branch is there either way.
///
/// A claim the log refused still leaves a mark on the branch ([`pieces::mark_claimed`]), so a
/// chat that did start is never listed as one that never did (#835). The answer stays `None`:
/// the log, which says how long the branch has been quiet, has nothing.
pub fn claim(plane: &Path, cut: &Cut, who: &Who, now: Timestamp) -> Option<PathBuf> {
    let logged = pieces::record(
        plane,
        &cut.workspace,
        Event::Claimed,
        &cut.repo,
        &cut.piece,
        None,
        who,
        now,
    );
    if logged.is_none() {
        pieces::mark_claimed(plane, &cut.workspace, &cut.repo, &cut.branch, now);
    }
    // Its chat holds it now: whoever holds the project reads it (R-046, D28.15). Every cut a
    // chat starts on is claimed here once it has started (a task's by `handoff`, once its
    // record is written; the window's by `worktrees`), so this is where a cut is first read.
    crate::foldermoved::moved(
        plane,
        &crate::sweep::Folder {
            ws: cut.workspace.clone(),
            repo: cut.repo.clone(),
            piece: cut.piece.clone(),
        },
    );
    logged
}

/// What taking a cut back did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Undone {
    /// The folder and the branch are both gone; a branch that was there before the cut stays.
    Gone,
    /// The folder is gone and git kept the branch: something landed on it after all.
    BranchKept,
}

/// Take back a cut whose chat did not start: its folder and its branch, which nothing has
/// written to yet. git's own safe removal, never a forced one: if anything did land on it in
/// the meantime, the refusal says what, and a branch git will not delete is reported as kept.
///
/// **Deleting the branch is not the row action ADR 0072 §4 rules out.** That rule is about a
/// branch the operator has had and may have pushed; this is one charter cut a moment ago for a
/// chat that never started, with nothing on it, so taking it back leaves the repo as it was.
///
/// **What an earlier removal left half gone is finished** (#10245), and a folder git could not
/// read in time is asked about once more: a busy disk is no reason to leave it behind.
pub fn undo(plane: &Path, cut: &Cut) -> Result<Undone, Refusal> {
    let (ws, repo, piece) = (&cut.workspace, &cut.repo, &cut.piece);
    let remove = || worktree::remove(plane, ws, repo, piece, false, cut.was.goes_back());
    let removed = match remove() {
        Err(Refusal::DirtUnknown { .. }) => remove(),
        first => first,
    };
    let removed = match removed {
        Err(Refusal::Uncommitted { .. })
            if worktree::set_aside_deleted(plane, ws, repo, piece)? =>
        {
            remove()
        }
        other => other,
    }?;
    Ok(if cut.was.went(plane, ws, repo, &cut.branch, &removed) {
        Undone::Gone
    } else {
        Undone::BranchKept
    })
}

/// A cut that is taken back unless it is kept: by [`Held::keep`] once its chat has started, by
/// [`Held::take_back`] when the start is refused or fails, and by `Drop` when neither happens.
///
/// **`Drop` is not crash safety.** It runs on an early return and on an unwinding panic, which
/// is what a debug build and the tests do. A shipped build aborts on a panic (`crate::panicend`), so a panic
/// there, like a crash or a kill, ends the process with no `Drop` at all, and the folder and
/// the branch stay. Nothing sweeps them up afterwards on purpose: deleting branches charter
/// did not see used risks the operator's work (D-GL1a). Instead the window shows such a
/// branch as unclaimed, with its age, on its row ([`crate::pieces::unclaimed`], #835).
#[derive(Debug)]
pub struct Held<'a> {
    plane: &'a Path,
    cut: Option<Cut>,
}

impl<'a> Held<'a> {
    pub fn new(plane: &'a Path, cut: Cut) -> Self {
        Self {
            plane,
            cut: Some(cut),
        }
    }

    pub fn cut(&self) -> &Cut {
        self.cut
            .as_ref()
            .expect("a held cut is held until it is kept or taken back")
    }

    /// The chat started: the branch is its.
    pub fn keep(mut self) -> Cut {
        self.cut.take().expect("a held cut is kept once")
    }

    /// The start was refused: take the branch back, and say what that did.
    pub fn take_back(mut self) -> (Cut, Result<Undone, Refusal>) {
        let cut = self.cut.take().expect("a held cut is taken back once");
        let undone = undo(self.plane, &cut);
        (cut, undone)
    }
}

impl Drop for Held<'_> {
    fn drop(&mut self) {
        if let Some(cut) = self.cut.take() {
            let _ = undo(self.plane, &cut);
        }
    }
}
