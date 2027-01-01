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

use super::one_line;
use super::words::gb_said;
use crate::counts::counted;
use crate::forge::Kind;
use crate::sweep::removed::Entry;
use crate::sweep::{BranchFate, ClearedBecause, RemovedWhy};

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
        RemovedWhy::MergedElsewhere { number, into } => match one_line(into) {
            Some(into) => format!("Pull request #{number} merged into `{into}`"),
            None => format!("Pull request #{number} merged into another branch"),
        },
        RemovedWhy::OnBase => format!("Its commits are on {base}"),
        RemovedWhy::Carried => format!("Its changes are in {base}, by a squash merge"),
        RemovedWhy::InHistory => format!("Its changes are in {base}"),
        RemovedWhy::ClosedPushed { number } => {
            format!("Pull request #{number} closed, and its commits are pushed")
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
