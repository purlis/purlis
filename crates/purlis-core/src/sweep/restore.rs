// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Restore folder** (R2.1, map #7990, design §3.7 steps 1-5): a removed folder re-cut from
//! git, from the branch that was kept or from its hidden ref, never from the trash and never
//! from the forge.
//!
//! - **The line is untrusted** (R-172, D10.3). A Removed line may hold anything a chat could
//!   have written, so [`check_line`] reads every field again before any git runs: the id a
//!   ULID, the names by the rules a cut keeps, the folder's place inside its workspace, the
//!   commit a whole id. The hidden ref is [`super::removed::hidden_ref`] of the id, never a
//!   field of the line, and `--` comes before every name handed to git.
//! - **Its git runs as a cut's**: inside [`crate::gitbroker::in_a_checked_folder`], with the
//!   isolation of the command's thread ([`crate::worktree::git::isolation`]), so a clone whose
//!   own configuration names a program is refused and that program never runs (B-9, B-14).
//! - **Its own record** (R-173): `<state>/removing/<mark>.restore.jsonl` and its own lock,
//!   never the mark's, so a deletion in flight and a Restore never wait on each other.
//!   `restoring` (with `makes_branch`) is written once step 3's checks pass; then `restored`, or
//!   `stopped` with why. [`recover`] settles one cut short and never removes anything but the
//!   branch Restore made.
//! - **Unix only**, as the intent record and Removed are (D27.2).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::removed::{Entry, Removed};
use super::sweeper::Standing;
use super::{BranchFate, Folder, Limits};

/// What the restored row says where its branch moved on since the removal (R-175, UI.8).
pub const TIP_MOVED: &str = "The branch has new commits since this folder was removed.";

/// **What a Restore is run with** (design §3.7): the project, how this app stands to its
/// sweeper, the disk's free space, the time, and the limits Removed is read within. It holds no
/// forge: Restore never fetches (R-176).
pub struct Restoring<'a> {
    pub plane: &'a Path,
    /// This app's standing to `sweeper.lock`: only the app that sweeps restores (R-545).
    pub standing: &'a Standing,
    /// The free space a folder's `checkout_bytes` are held against before anything is cut.
    pub volume: &'a dyn crate::measure::Volume,
    pub now: jiff::Timestamp,
    pub limits: &'a Limits,
}

/// **A Restore that worked** (R-171): the restored row's id, and whether its branch has commits
/// the line did not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Restored {
    pub row_id: String,
    pub tip_moved: bool,
}

impl Restored {
    /// The restored row's second line, where it has one ([`TIP_MOVED`]).
    pub fn line(&self) -> Option<&'static str> {
        self.tip_moved.then_some(TIP_MOVED)
    }
}

/// **Why a Restore did not run, or stopped** (R-174, design §3.7 step 3, UI.8): each with the
/// sentence the window shows, spelled without contractions. Every stop before `restoring` cuts
/// nothing and writes nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RestoreStop {
    /// The removal's mark has no `removed` yet, or the folder's place is under an open mark.
    StillRemoving,
    /// The mark is set aside as `CouldNotFinish`.
    FinishRemovingFirst,
    /// The mark is set aside for any other reason.
    DeleteFirst,
    /// Something is at the folder's place now.
    FolderThere { name: String },
    /// The branch is checked out in another folder.
    OpenElsewhere { branch: String, path: String },
    /// A branch of the name is there now, at another commit.
    BranchTaken { name: String },
    /// Neither the branch nor the hidden ref keeps the commit; `sha` is the whole id to copy.
    CommitsGone { sha: String },
    /// The disk has less free than the line's `checkout_bytes`.
    DiskFull { free: u64, needs: u64 },
    /// git did not check the folder out: its words.
    CouldNotCheckOut { git: String },
    /// The line, or what the command was handed, failed a check: why.
    Untrusted { why: String },
    /// The hidden ref keeps another commit than the line names.
    NotTheCommitKept,
    /// Another purlis window holds `sweeper.lock` (R-545).
    AnotherWindow,
    /// Removed holds no line of this removal.
    NoSuchRemoval,
    /// Another Restore of the same removal is running.
    AlreadyRestoring,
    /// The repository is one purlis does not run git in: the broker's words.
    Refused { why: String },
    /// A record could not be read or written: why.
    Unreadable { why: String },
}

impl RestoreStop {
    /// **What the window says** (R-174): the design's sentences word for word where it has
    /// one, and this ticket's own for the rest.
    pub fn in_window(&self) -> String {
        String::new()
    }
}

/// **A Removed line, read again as untrusted** (R-172): what [`check_line`] let through.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub id: ulid::Ulid,
    pub ws: String,
    pub repo: String,
    pub piece: String,
    /// `None` for a folder that was on no branch.
    pub branch: Option<String>,
    pub base: Option<String>,
    /// The whole commit id the folder was at.
    pub sha: String,
    pub checkout_bytes: u64,
    pub fate: BranchFate,
    /// The folder's place, checked to be inside its workspace.
    pub path: PathBuf,
}

impl Line {
    /// The folder it names.
    pub fn folder(&self) -> Folder {
        Folder {
            ws: self.ws.clone(),
            repo: self.repo.clone(),
            piece: self.piece.clone(),
        }
    }
}

/// **Every field of `entry`, checked before any git runs** (R-172, design §3.7 step 1).
pub fn check_line(plane: &Path, ws: &str, entry: &Entry) -> Result<Line, RestoreStop> {
    let _ = (plane, ws, entry);
    Err(RestoreStop::Untrusted {
        why: "not built".to_owned(),
    })
}

/// **Restore folder** (R-171): re-cuts removal `removed_id` of workspace `ws` from its kept
/// branch or its hidden ref.
pub fn folder_restore(
    with: &Restoring<'_>,
    ws: &str,
    removed_id: &str,
) -> Result<Restored, RestoreStop> {
    folder_restore_cut(with, ws, removed_id, &|_| false)
}

/// The points after which a Restore may be cut short: the crash seam (R-173).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Point {
    /// `restoring` is written.
    Restoring,
    /// The branch is made, where Restore makes one.
    BranchMade,
    /// The folder is checked out.
    Readded,
    /// Steps 6-8 are done.
    Finished,
}

/// [`folder_restore`], with `cut` asked after each [`Point`]: `true` ends the Restore there, as a
/// process that died would, writing nothing more.
pub(crate) fn folder_restore_cut(
    with: &Restoring<'_>,
    ws: &str,
    removed_id: &str,
    cut: &dyn Fn(Point) -> bool,
) -> Result<Restored, RestoreStop> {
    let _ = (with, ws, removed_id, cut);
    Err(RestoreStop::Unreadable {
        why: "not built".to_owned(),
    })
}

/// **Steps 6-8 of a Restore** (design §3.7): the base, upstream and layer, the claims, the
/// restored folder's grace. R2.2 fills them in; the live path and [`recover`] both call this.
pub fn finish(plane: &Path, line: &Line) -> Result<(), String> {
    let _ = (plane, line);
    Ok(())
}

/// What [`recover`] did with a restore record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Settled {
    /// No Restore of it was cut short.
    Nothing,
    /// The folder was at its place: finished, `restored`.
    Restored,
    /// It was not: `stopped`, and only Restore's own branch deleted.
    Stopped,
    /// Another Restore of it is running.
    Busy,
}

/// **Settles a Restore of removal `id` cut short** (R-173, design §3.5's restore rows).
pub fn recover(with: &Restoring<'_>, ws: &str, id: ulid::Ulid) -> Result<Settled, RestoreStop> {
    let _ = (with, ws, id);
    Ok(Settled::Nothing)
}

/// One line of a restore record: `{"v":1,"mark":<id>,"step":<kind>, …}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordLine {
    pub v: u64,
    pub mark: ulid::Ulid,
    #[serde(flatten)]
    pub step: RestoreStep,
}

/// What a restore record's line says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "step", rename_all = "snake_case")]
pub enum RestoreStep {
    /// Step 3's checks passed: whether Restore makes the branch.
    Restoring {
        ts: String,
        makes_branch: bool,
    },
    Restored {
        ts: String,
    },
    Stopped {
        ts: String,
        why: String,
    },
}

#[cfg(test)]
mod tests;
