// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What the Repos view says of a removal** (F3, #8165; design §3.6, §7.1): each line of Removed
//! as the model holds it, with why it was safe in window words.
//!
//! - **The sentence is from the line's `why`** (R-163), never from what triggered it: a trigger
//!   is in the record only.
//! - **The base is named from the line**, never typed here, and every name the line holds is said
//!   as one plain line (D28.14): a chat may have chosen it.
//! - **A line with an empty field says less, never a guess**: one written before #8165 names no
//!   forge and no branch its request merged into.

use super::lines::Line;
use super::words::{folder_name, gb_said};
use super::{Commit, RemovedEntry, RemovedRestore, RowKind, one_line, row_id};
use crate::counts::counted;
use crate::forge::Kind;
use crate::sweep::removed::Entry;
use crate::sweep::restore::RestoreStop;
use crate::sweep::{BranchFate, ClearedBecause, Folder, LastCommit, RemovedWhy};

/// What parts a line's clauses.
const PART: &str = " · ";

/// **Why `entry`'s removal was safe, in window words** (R-163, R-164): design §3.6's sentence;
/// then what became of the branch, where a folder was removed and the sentence does not say it;
/// then the size, once, where it is known.
pub fn why_said(entry: &Entry) -> String {
    let mut said = sentence(entry);
    if let Some(branch) = branch_said(entry) {
        said.push_str(PART);
        said.push_str(branch);
    }
    if let Some(bytes) = entry.bytes_freed {
        said.push_str(PART);
        said.push_str(&gb_said(as_bytes(bytes)));
    }
    said
}

/// **One moment's clearings as one line** (R-164): how many folders lost their build outputs and
/// what that freed, in bytes.
pub fn clearings_said(folders: usize, bytes: f64) -> String {
    let folders = u32::try_from(folders).unwrap_or(u32::MAX);
    format!(
        "Build outputs cleared in {}{PART}{}",
        counted(folders, "folder", "folders"),
        gb_said(bytes)
    )
}

/// **`entry` of `ws`'s Removed, as the view draws it** (R-289): every field from the records.
/// `place_empty` is whether nothing stands at the folder's place.
///
/// `restore` is what the line alone says: `None` for a clearing, what to do first for a
/// set-aside one, and else `Can`, until [`crate::sweep::restore::judge`] reads the clone.
pub fn heard(ws: &str, entry: &Entry, place_empty: bool) -> Line {
    let named = |name: &str| (!name.is_empty()).then(|| name.to_owned());
    let cleared = matches!(entry.why, RemovedWhy::BuildOutputsCleared { .. });
    let branch = named(&entry.branch_name);
    // The title of a line a chat removed is that chat's, not its folder's: `why_said` says it.
    let title = match entry.why {
        RemovedWhy::ByChat { .. } => None,
        _ => entry.title.clone(),
    };
    let kind = match branch {
        Some(_) => RowKind::Branch,
        None => RowKind::Detached,
    };
    let restore = match &entry.set_aside {
        _ if cleared => RemovedRestore::None,
        Some(note) => RestoreStop::first(&note.why).said(),
        None => RemovedRestore::Can,
    };
    // A clearing took no folder, so no row became it (R-086).
    let row = if cleared {
        None
    } else {
        row_id(kind, &entry.repo, branch.as_deref(), Some(&entry.piece))
    };
    Line {
        folder: Folder {
            ws: ws.to_owned(),
            repo: entry.repo.clone(),
            piece: entry.piece.clone(),
        },
        restored: entry.restored.clone(),
        checkout_bytes: as_bytes(entry.checkout_bytes),
        place_empty,
        entry: RemovedEntry {
            id: entry.id.to_string(),
            at: removed_at(entry),
            repo: entry.repo.clone(),
            branch_name: entry.branch_name.clone(),
            last_commit: commit(&entry.last_commit),
            name: folder_name(title.as_deref(), branch.as_deref(), Some(&entry.piece)),
            title,
            why_said: why_said(entry),
            freed: entry.bytes_freed.map(as_bytes),
            why: entry.why.clone(),
            branch: entry.branch,
            tip_moved: false,
            restore,
            set_aside: entry.set_aside.clone(),
            // A line's own acts are M3's and M4's, which say when one is under way.
            busy: None,
            row,
        },
    }
}

/// When `entry` was removed: its own time, or where that does not read, its mark's.
fn removed_at(entry: &Entry) -> jiff::Timestamp {
    entry.ts.parse().ok().unwrap_or_else(|| {
        i64::try_from(entry.id.timestamp_ms())
            .ok()
            .and_then(|ms| jiff::Timestamp::from_millisecond(ms).ok())
            .unwrap_or(jiff::Timestamp::UNIX_EPOCH)
    })
}

/// The line's commit, where it keeps it whole.
fn commit(kept: &LastCommit) -> Option<Commit> {
    Some(Commit {
        sha: (!kept.sha.is_empty()).then(|| kept.sha.clone())?,
        subject: kept.subject.clone(),
        at: kept.at.parse().ok()?,
    })
}

/// A count of bytes as the window reads one: a `number`.
#[allow(clippy::cast_precision_loss)]
pub(super) fn as_bytes(bytes: u64) -> f64 {
    bytes as f64
}

/// Design §3.6's sentence for the line's `why`.
fn sentence(entry: &Entry) -> String {
    let base = one_line(&entry.base).unwrap_or_else(|| "its base branch".to_owned());
    match &entry.why {
        RemovedWhy::PrMerged { number, forge } => {
            format!("{} #{number} merged", request_said(forge))
        }
        RemovedWhy::MergedElsewhere {
            number,
            into,
            forge,
        } => {
            let request = request_said(forge);
            match one_line(into) {
                Some(into) => format!("{request} #{number} merged into `{into}`"),
                None => format!("{request} #{number} merged into another branch"),
            }
        }
        RemovedWhy::OnBase => format!("Its commits are on {base}"),
        RemovedWhy::Carried => format!("Its changes are in {base}, by a squash merge"),
        RemovedWhy::InHistory => format!("Its changes are in {base}"),
        RemovedWhy::ClosedPushed { number, forge } => {
            format!(
                "{} #{number} closed, and its commits are pushed",
                request_said(forge)
            )
        }
        RemovedWhy::NothingLeft => "Nothing was left in it".to_owned(),
        RemovedWhy::NoBranch => "It was on no branch".to_owned(),
        RemovedWhy::YouRemoved => "You removed it".to_owned(),
        RemovedWhy::YouDeletedBranch => "You deleted the branch".to_owned(),
        RemovedWhy::YouDiscarded => "You discarded it".to_owned(),
        RemovedWhy::ByChat { chat } => match (entry.title.as_deref().and_then(one_line), chat) {
            (Some(title), _) => format!("Removed by “{title}”"),
            (None, 0) => "Removed by a chat".to_owned(),
            (None, chat) => format!("Removed by chat {chat}"),
        },
        RemovedWhy::FromTerminal => "Removed from a terminal".to_owned(),
        RemovedWhy::Fetched => "Its commits are on this computer".to_owned(),
        RemovedWhy::BuildOutputsCleared { because } => match because {
            ClearedBecause::Pressure => "Build outputs cleared · disk was low".to_owned(),
            ClearedBecause::ReachedBase => {
                format!("Build outputs cleared · its commits are on {base}")
            }
            ClearedBecause::ChatEnded => "Build outputs cleared · its chat ended".to_owned(),
            ClearedBecause::You => "You cleared its build outputs".to_owned(),
        },
    }
}

/// What the forge of kind `forge` calls a request.
fn request_said(forge: &str) -> &'static str {
    match Kind::parse(forge) {
        Some(Kind::GitLab) => "Merge request",
        Some(Kind::GitHub) | None => "Pull request",
    }
}

/// What became of the branch, where the sentence leaves it to say.
fn branch_said(entry: &Entry) -> Option<&'static str> {
    if matches!(
        entry.why,
        RemovedWhy::YouDeletedBranch
            | RemovedWhy::NoBranch
            | RemovedWhy::BuildOutputsCleared { .. }
    ) {
        return None;
    }
    match entry.branch {
        BranchFate::Kept => Some("branch kept on this machine"),
        BranchFate::Deleted => Some("branch deleted on this machine"),
        BranchFate::Gone => None,
    }
}

#[cfg(test)]
mod tests;
