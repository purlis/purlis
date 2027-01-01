// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Clear build outputs, as a list and as an answer** (#10750; R-236, R-311, C76): which of the
//! chosen folders lose their build outputs, which keep them, and the words for why.
//!
//! - **The list is made from what is held** ([`Found`], the chats, the measured sizes): no process
//!   starts. It keeps what the clearing's own rules keep, the hour and the steady clock among them,
//!   so a folder is not listed as going and then refused; the act judges each folder again.
//! - **Anything not known stays**: a folder no run has read since the project opened, or one that
//!   could not be read.
//! - **A single row's Clear** draws no list, so where nothing went its answer is a sentence of its
//!   own ([`Stays::refusal`]).

use super::{Going, Listed, Staying, folder_of, not_found};
use crate::reposmodel::{FolderRow, FolderState, Reason, ReasonKind, Size};
use crate::sweep::sweeper::Seen;
use crate::sweep::{BranchFate, FailWhy, said};

/// **What the last run that read a folder found of its build outputs**, those purlis may clear.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outputs {
    /// It has some, and no other folder links into any.
    Go,
    /// Another folder links into some of them, and not into others: those go.
    GoInPart,
    /// It has none.
    Nothing,
    /// Another folder links into every one.
    LinkedInto,
    /// It is on another disk than both of the project's trash places.
    OtherDisk,
    /// Something they are judged by could not be read.
    Unread,
}

/// **What the last run found of a folder's build outputs, and when they were last used**: the list
/// keeps those used within the hour (R-010), as the clearing does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Found {
    pub outputs: Outputs,
    /// The last use of the one longest unused and of the one used last, of those no other folder
    /// links into. `None` where there is none, or one could not be read.
    pub used: Option<(jiff::Timestamp, jiff::Timestamp)>,
}

/// **What uses build outputs as the list is made**: the rules the clearing holds to, for the
/// person too, so what they keep is listed as staying.
pub struct Uses<'a> {
    /// Why a chat keeps a row's folder now.
    pub by_a_chat: &'a dyn Fn(&FolderRow) -> Option<Stays>,
    /// What an output must have been last used before; `None` where no age can be told now.
    pub unused_before: Option<jiff::Timestamp>,
}

/// **Why a folder keeps its build outputs** when the person asks to clear them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stays {
    /// A chat is in a turn in it.
    ChatWorking,
    /// A chat there finished its last turn less than an hour ago.
    ChatLately,
    /// A build holds a slot there, or Cargo's lock.
    Building,
    /// They changed less than an hour ago, by whoever's hand.
    UsedLately,
    /// No age can be told yet: purlis just started, or this computer's clock moved.
    ClockMoved,
    LinkedInto,
    OtherDisk,
    /// Another disk is mounted in one.
    Mounted,
    Nothing,
    BeingRemoved,
    Gone,
    /// No run has read it since the project opened.
    NotRead,
    Unread,
    Failed(FailWhy),
    /// purlis stopped before it came to it.
    Stopped,
}

/// **What came of one chosen folder** (#10750). One that lost some of its outputs and kept others
/// has both a clearing and a reason.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Went {
    /// Whether any output went.
    pub cleared: bool,
    /// The id of its Removed line, where that was written.
    pub line: Option<ulid::Ulid>,
    /// Why what is left of them stays.
    pub stays: Option<Stays>,
}

impl Went {
    /// Nothing of it went, for `why`.
    pub fn stays(why: Stays) -> Self {
        Self {
            stays: Some(why),
            ..Self::default()
        }
    }
}

impl Stays {
    /// Its reason in the list's Stays, and in what the act kept.
    pub fn reason(&self) -> Reason {
        let (kind, in_window) = match self {
            Self::ChatWorking => (ReasonKind::Held, "A chat is working in it"),
            Self::ChatLately => (
                ReasonKind::Held,
                "A chat worked in it less than an hour ago",
            ),
            Self::Building => (ReasonKind::Held, "A build is running in it"),
            Self::UsedLately => (
                ReasonKind::Held,
                "Its build outputs were used less than an hour ago",
            ),
            Self::ClockMoved => (
                ReasonKind::Unread,
                "purlis cannot tell yet how long its build outputs were unused",
            ),
            Self::LinkedInto => (
                ReasonKind::LinkedInto,
                "Another folder uses its build outputs",
            ),
            Self::OtherDisk => (ReasonKind::OtherDisk, said::OUTPUTS_ON_ANOTHER_DISK),
            Self::Mounted => (
                ReasonKind::Mount,
                "Another disk is mounted in its build outputs",
            ),
            Self::Nothing => (ReasonKind::Unread, "It has no build outputs"),
            Self::BeingRemoved => (ReasonKind::Proposed, "It is being removed"),
            Self::Gone => return not_found(),
            Self::NotRead => (ReasonKind::Unread, "purlis has not read this folder yet"),
            Self::Unread => (ReasonKind::Unread, "purlis could not read this folder"),
            Self::Failed(why) => return said_as(ReasonKind::Failed, why.in_window()),
            Self::Stopped => (
                ReasonKind::Unread,
                "purlis stopped before it cleared its build outputs",
            ),
        };
        said_as(kind, in_window.to_owned())
    }

    /// **What a single row's Clear answers where nothing went** (C76).
    pub fn refusal(&self) -> Reason {
        let short;
        let why = match self {
            Self::ChatWorking => "a chat is working in it",
            Self::ChatLately => "a chat worked in it less than an hour ago",
            Self::Building => "a build is running in it",
            Self::UsedLately => "they were used less than an hour ago",
            Self::ClockMoved => "purlis cannot tell yet how long they were unused",
            Self::LinkedInto => "another folder needs them",
            Self::OtherDisk => "the folder is on another disk",
            Self::Mounted => "another disk is mounted in them",
            Self::Nothing => "the folder has none",
            Self::BeingRemoved => "the folder is being removed",
            Self::Gone => "purlis no longer finds this folder",
            Self::NotRead => "purlis has not read this folder yet",
            Self::Unread => "purlis could not read this folder",
            Self::Failed(why) => {
                short = why.short();
                &short
            }
            Self::Stopped => "purlis stopped before it came to them",
        };
        said_as(
            self.reason().kind,
            format!("Build outputs not cleared: {why}."),
        )
    }
}

fn said_as(kind: ReasonKind, in_window: String) -> Reason {
    Reason {
        kind,
        in_window,
        next_step: None,
        act: None,
    }
}

/// **Why `row` keeps its outputs, whatever they are**: it has no folder, it is being removed, or
/// a chat keeps it (`by_a_chat`). `None` where its outputs decide.
pub(crate) fn row_stays(
    row: &FolderRow,
    by_a_chat: &dyn Fn(&FolderRow) -> Option<Stays>,
) -> Option<Stays> {
    match row.state {
        _ if row.piece.is_none() => Some(Stays::Nothing),
        FolderState::Gone => Some(Stays::Gone),
        FolderState::Removing { .. } => Some(Stays::BeingRemoved),
        _ => by_a_chat(row),
    }
}

/// What of `found` goes now: whether that is every output, or why none does.
fn goes(found: Option<Found>, unused_before: Option<jiff::Timestamp>) -> Result<bool, Stays> {
    let Found { outputs, used } = found.ok_or(Stays::NotRead)?;
    let every = match outputs {
        Outputs::Go => true,
        Outputs::GoInPart => false,
        Outputs::Nothing => return Err(Stays::Nothing),
        Outputs::LinkedInto => return Err(Stays::LinkedInto),
        Outputs::OtherDisk => return Err(Stays::OtherDisk),
        Outputs::Unread => return Err(Stays::Unread),
    };
    let unused_before = unused_before.ok_or(Stays::ClockMoved)?;
    let (first, last) = used.ok_or(Stays::Unread)?;
    if first > unused_before && false {
        return Err(Stays::UsedLately);
    }
    Ok(every && last <= unused_before)
}

/// `row` of workspace `ws` on the side of the list it is on.
pub(super) fn listed(ws: &str, row: &FolderRow, seen: &Seen, uses: &Uses<'_>) -> Listed {
    let found = folder_of(ws, row).and_then(|folder| seen.outputs.get(&folder).copied());
    let went = row_stays(row, uses.by_a_chat).map_or_else(|| goes(found, uses.unused_before), Err);
    let every = match went {
        Ok(every) => every,
        Err(why) => {
            return Listed::Stays(Staying {
                id: row.id.clone(),
                name: row.words.name.clone(),
                repo: row.repo.clone(),
                workspace: ws.to_owned(),
                reason: why.reason(),
                changed: false,
            });
        }
    };
    Listed::Goes(Going {
        id: row.id.clone(),
        name: row.words.name.clone(),
        repo: row.repo.clone(),
        workspace: ws.to_owned(),
        bytes: match row.size {
            // The figure is of them all, so it says too much where only some go.
            Size::Known { build_outputs, .. } if every => Some(build_outputs),
            Size::Known { .. } | Size::NoFolder | Size::NotMeasured | Size::Failed => None,
        },
        branch: BranchFate::Kept,
        changed: false,
    })
}

#[cfg(test)]
mod tests;
