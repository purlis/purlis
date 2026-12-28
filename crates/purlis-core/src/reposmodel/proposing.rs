// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Why purlis only proposes, and what** (F2.2, R-190; design §3.8): [`Proposal`], and each
//! [`Because`]'s words in the window and in `purlis doctor`. A row's own reason is
//! [`super::reasons`]'s; these are the project's.

use std::collections::BTreeSet;

use super::reasons::proposed;
use super::{FolderRow, FolderState, Proposal, Size, WorkspaceRepos, one_line};
use crate::finished::{NotFinished, Unasked};
use crate::sweep::sweeper::Seen;
use crate::sweep::{Because, Kept, Removal, said};

impl Because {
    /// **Why purlis only proposes here, as the window says it** (R-190): the ten causes.
    pub fn in_window(&self) -> String {
        match self {
            Self::NoDataFolder => "purlis has no data folder on this machine, so it lists \
                                   finished folders and removes none by itself."
                .to_owned(),
            // Phase 3's B1 names the file and why, once its reader hands them.
            Self::SettingsUnreadable => "purlis could not read this project's settings.".to_owned(),
            Self::SettingUnsaved(why) => format!(
                "purlis could not save this setting: {}. It removes nothing by itself here until \
                 the setting is saved.",
                one_line(why).unwrap_or_default().trim_end_matches('.')
            ),
            Self::DiskFull => said::DISK_FULL.to_owned(),
            Self::NotChosenYet
            | Self::Listed
            | Self::TurnedOff { .. }
            | Self::AnotherWindowSweeps
            | Self::StateUnwritable(_)
            | Self::NewerVersion => proposed(self).in_window,
        }
    }

    /// **The same cause in `purlis doctor`** (R-190). `None` for what is only the person's own
    /// choice, or that they have not chosen yet: nothing is wrong, so doctor has no row.
    pub fn in_doctor(&self) -> Option<String> {
        match self {
            Self::NotChosenYet | Self::Listed | Self::TurnedOff { .. } => None,
            Self::NewerVersion => Some(
                "a store's `v` is newer than this purlis knows; every sweep proposes".to_owned(),
            ),
            Self::AnotherWindowSweeps
            | Self::NoDataFolder
            | Self::SettingsUnreadable
            | Self::SettingUnsaved(_)
            | Self::StateUnwritable(_)
            | Self::DiskFull => Some(self.in_window()),
        }
    }
}

impl Proposal {
    /// **What purlis proposes in this project, and why** (R-190), over the model's
    /// `workspaces`; `None` where it proposes nothing.
    pub fn of(workspaces: &[WorkspaceRepos], seen: &Seen) -> Option<Self> {
        let each: Vec<(&str, &FolderRow, &Because)> = workspaces
            .iter()
            .flat_map(|one| {
                one.repos
                    .iter()
                    .flat_map(|repo| &repo.folders)
                    .map(|row| (one.workspace.as_str(), row))
            })
            .filter_map(|(ws, row)| match &row.state {
                FolderState::Finished(Removal::Proposed(because)) => Some((ws, row, because)),
                _ => None,
            })
            .collect();
        if each.is_empty() && seen.left_behind.is_empty() {
            return None;
        }
        // A newer purlis's stores come first, then how this app stands to the sweeper, then what
        // the run said.
        let said = |because: &Because| each.iter().any(|(_, _, one)| *one == because);
        let standing = seen
            .standing
            .as_ref()
            .map(|standing| standing.because(said(&Because::NewerVersion)))
            .filter(|because| *because != Because::NotChosenYet);
        let because = standing
            .or_else(|| each.first().map(|(_, _, because)| (*because).clone()))
            .unwrap_or(Because::NotChosenYet);
        let in_workspaces: BTreeSet<&str> = each
            .iter()
            .map(|(ws, _, _)| *ws)
            .chain(seen.left_behind.iter().map(|one| one.ws.as_str()))
            .collect();
        let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        Some(Self {
            because,
            folders: count(each.len()),
            bytes: each
                .iter()
                .map(|(_, row, _)| match row.size {
                    Size::Known { total, .. } => Some(total),
                    Size::NoFolder => Some(0.0),
                    Size::NotMeasured | Size::Failed => None,
                })
                // From `0.0`: an empty float `sum` is `-0.0`.
                .try_fold(0.0, |all, one| Some(all + one?)),
            workspaces: count(in_workspaces.len()),
            branches_left_behind: count(seen.left_behind.len()),
            still_checking: count(
                seen.answers
                    .values()
                    .filter(|one| matches!(&one.answer, Err(Kept::Not(not)) if not_asked_yet(not)))
                    .count(),
            ),
        })
    }
}

/// Whether the forge has yet to say what became of its commits.
fn not_asked_yet(not: &NotFinished) -> bool {
    match not {
        NotFinished::AheadUnasked(Unasked::NotAskedYet(_)) => true,
        NotFinished::Several(each) => each.iter().any(not_asked_yet),
        _ => false,
    }
}
