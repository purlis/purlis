// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The list a person says yes to** (F2.2, design §7.3; R-186, R-311 to R-314): what goes, what
//! stays and why, and how much disk comes back. The window draws it, hands the same list back,
//! and [`crate::sweep::sweeper::Sweeper::apply_the_list`] carries it out.
//!
//! - **A list is what was shown.** No id of a preview is kept: the act judges every folder again
//!   and compares with the list it was handed ([`ConfirmList::again`], [`ConfirmList::hides`]).
//! - **Anything not known stays**: a folder not read, one held, one purlis no longer finds. A
//!   branch whose fate is not known is listed as kept, and is then kept.
//! - **One size figure** (R-248, D22.3): a row's bytes are its folder's size in the model, as
//!   `du` counts it, which over-counts where a filesystem shares blocks between copies.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::{
    FolderRow, FolderState, Reason, ReasonKind, ReposModel, RowKind, Size, folder_name, gb_said,
    remove_stays, row_id,
};
use crate::counts::counted;
use crate::sweep::sweeper::Seen;
use crate::sweep::{BranchFate, Folder, Limits};

pub mod clearing;

/// **What a list is asked for** (R-311). `Remove` and `ClearBuildOutputs` are built; each other
/// is refused by name until its own ticket.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum ConfirmAction {
    /// Finished folders alone.
    #[default]
    Remove,
    PutAway,
    /// The build outputs of any folder, which stays.
    ClearBuildOutputs,
    MarkDone,
    CanGo,
}

impl ConfirmAction {
    /// The refusal of an action not built yet (phase 4 of #7990), in words no window draws; `None`
    /// for one that is.
    pub(crate) fn not_built(self) -> Option<String> {
        match self {
            Self::Remove | Self::ClearBuildOutputs => None,
            Self::PutAway | Self::MarkDone | Self::CanGo => {
                Some(format!("{} is not available yet", self.name()))
            }
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Remove => "Remove",
            Self::PutAway => "PutAway",
            Self::ClearBuildOutputs => "ClearBuildOutputs",
            Self::MarkDone => "MarkDone",
            Self::CanGo => "CanGo",
        }
    }
}

fn any_action<'de, D: serde::Deserializer<'de>>(from: D) -> Result<ConfirmAction, D::Error> {
    Ok(ConfirmAction::deserialize(from).unwrap_or_default())
}

/// **What goes, what stays, and what comes back** (R-312, design §7.3).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ConfirmList {
    /// What it is a list for: the act does this and nothing else.
    #[serde(deserialize_with = "any_action")]
    pub action: ConfirmAction,
    /// By workspace, in the model's order; in each, the largest first and unknown sizes last.
    pub goes: Vec<Going>,
    /// By workspace, in the order they were asked.
    pub stays: Vec<Staying>,
    /// What the measured rows of `goes` add up to.
    pub bytes: f64,
    /// How many rows of `goes` have no figure.
    pub unmeasured: u32,
}

/// **A row that goes.**
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Going {
    /// [`FolderRow::id`], unique in its workspace.
    pub id: String,
    /// Built as [`super::RowWords::name`].
    pub name: String,
    pub repo: String,
    pub workspace: String,
    /// `None` where it is not measured.
    pub bytes: Option<f64>,
    /// What becomes of its branch: `Deleted` only where that is known.
    pub branch: BranchFate,
    /// It changed since the list the person was shown.
    pub changed: bool,
}

/// **A row that stays**, and why.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Staying {
    pub id: String,
    pub name: String,
    pub repo: String,
    pub workspace: String,
    pub reason: Reason,
    /// It changed since the list the person was shown.
    pub changed: bool,
}

/// **A branch an earlier tidy left with no folder** (R-186, design §3.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeftBehind {
    pub ws: String,
    pub repo: String,
    pub branch: String,
}

impl LeftBehind {
    fn id(&self) -> Option<String> {
        row_id(RowKind::BranchOnly, &self.repo, Some(&self.branch), None)
    }

    /// Its row: no folder, so nothing comes back.
    fn going(&self) -> Option<Going> {
        Some(Going {
            id: self.id()?,
            name: folder_name(None, Some(&self.branch), None),
            repo: self.repo.clone(),
            workspace: self.ws.clone(),
            bytes: Some(0.0),
            branch: BranchFate::Deleted,
            changed: false,
        })
    }
}

/// One row, on the side it is on.
enum Listed {
    Goes(Going),
    Stays(Staying),
}

/// Why `row` stays out of Remove: its first reason in the model, else Stays' own words. `None`
/// where it goes. A restored folder stays: purlis was told to leave it (UI.4).
pub(crate) fn why_it_stays(row: &FolderRow) -> Option<Reason> {
    let short = remove_stays(row, false)?;
    Some(row.reasons.first().cloned().unwrap_or(Reason {
        kind: ReasonKind::Unread,
        in_window: format!("{short}."),
        next_step: None,
        act: None,
    }))
}

/// Why a row purlis has no folder for any more stays.
fn not_found() -> Reason {
    Reason {
        kind: ReasonKind::Gone,
        in_window: "purlis no longer finds this folder.".to_owned(),
        next_step: None,
        act: None,
    }
}

/// The branch folder `row` of `ws` is; `None` for a branch with no folder.
pub(crate) fn folder_of(ws: &str, row: &FolderRow) -> Option<Folder> {
    Some(Folder {
        ws: ws.to_owned(),
        repo: row.repo.clone(),
        piece: row.piece.clone()?,
    })
}

/// Every row of `model`, with its workspace.
fn rows(model: &ReposModel) -> impl Iterator<Item = (&str, &FolderRow)> {
    model.workspaces.iter().flat_map(|one| {
        one.repos
            .iter()
            .flat_map(|repo| &repo.folders)
            .map(|row| (one.workspace.as_str(), row))
    })
}

fn listed(ws: &str, row: &FolderRow, seen: &Seen) -> Listed {
    if let Some(reason) = why_it_stays(row) {
        return Listed::Stays(Staying {
            id: row.id.clone(),
            name: row.words.name.clone(),
            repo: row.repo.clone(),
            workspace: ws.to_owned(),
            reason,
            changed: false,
        });
    }
    let fate = folder_of(ws, row).and_then(|folder| seen.fates.get(&folder).copied());
    Listed::Goes(Going {
        id: row.id.clone(),
        name: row.words.name.clone(),
        repo: row.repo.clone(),
        workspace: ws.to_owned(),
        bytes: match row.size {
            Size::Known { total, .. } => Some(total),
            Size::NoFolder | Size::NotMeasured | Size::Failed => None,
        },
        branch: match fate {
            Some(BranchFate::Deleted) => BranchFate::Deleted,
            _ => BranchFate::Kept,
        },
        changed: false,
    })
}

impl ConfirmList {
    /// **The list for `action` over the rows `ids` of `ws`** (R-311); `uses` is what keeps build
    /// outputs now. An action not built yet (phase 4 of #7990) is refused by its name.
    pub fn preview(
        model: &ReposModel,
        seen: &Seen,
        ws: &str,
        action: ConfirmAction,
        ids: &[String],
        uses: &clearing::Uses<'_>,
    ) -> Result<Self, String> {
        if let Some(why) = action.not_built() {
            return Err(why);
        }
        let mut asked: Vec<(&str, &str)> = Vec::new();
        for id in ids {
            if !asked.contains(&(ws, id)) {
                asked.push((ws, id));
            }
        }
        // What an id purlis does not know was called is not known either: its key says it.
        let named = |id: &str| {
            let key = id.split_once(':').map_or(id, |(_, key)| key);
            let (repo, name) = key.split_once('/').unwrap_or(("", key));
            (folder_name(None, Some(name), None), repo.to_owned())
        };
        let asked = asked.into_iter().map(|(ws, id)| (ws, id, named(id)));
        Ok(if action == ConfirmAction::ClearBuildOutputs {
            Self::of(model, asked, (action, &[]), &|ws, row| {
                clearing::listed(ws, row, seen, uses)
            })
        } else {
            Self::removing(model, asked, seen)
        })
    }

    /// **The first proposal's list** (R-186, R-313): every finished folder of every workspace,
    /// those that stay with why, and the branches an earlier tidy left behind.
    pub fn first(model: &ReposModel, seen: &Seen) -> Self {
        let mut each: Vec<Listed> = rows(model)
            .filter(|(_, row)| matches!(row.state, FolderState::Finished(_)))
            .map(|(ws, row)| listed(ws, row, seen))
            .collect();
        each.extend(
            seen.left_behind
                .iter()
                .filter_map(LeftBehind::going)
                .map(Listed::Goes),
        );
        Self::in_order(ConfirmAction::Remove, model, each)
    }

    /// **This list's rows as they stand now** (R-191), each that changed since marked: one that
    /// changed sides, whose branch has another fate, or that stays for another reason.
    #[must_use]
    pub fn again(&self, model: &ReposModel, seen: &Seen) -> Self {
        let was = self
            .goes
            .iter()
            .map(|one| {
                (
                    &*one.workspace,
                    &*one.id,
                    (one.name.clone(), one.repo.clone()),
                )
            })
            .chain(self.stays.iter().map(|one| {
                (
                    &*one.workspace,
                    &*one.id,
                    (one.name.clone(), one.repo.clone()),
                )
            }));
        let mut now = Self::removing(model, was, seen);
        for one in &mut now.goes {
            one.changed = self
                .going(&one.workspace, &one.id)
                .is_none_or(|was| was.branch != one.branch);
        }
        for one in &mut now.stays {
            one.changed = !self.stays.iter().any(|was| {
                was.workspace == one.workspace
                    && was.id == one.id
                    && was.reason.kind == one.reason.kind
            });
        }
        now
    }

    /// **Whether carrying out `now` would take something this list did not show going**
    /// (R-191, R-314): a row it showed staying, or a branch it showed kept.
    pub fn hides(&self, now: &Self) -> bool {
        now.goes.iter().any(|one| {
            self.going(&one.workspace, &one.id).is_none_or(|was| {
                one.branch == BranchFate::Deleted && was.branch != BranchFate::Deleted
            })
        })
    }

    /// The row `id` of `ws`, where it goes.
    pub(crate) fn going(&self, ws: &str, id: &str) -> Option<&Going> {
        self.goes
            .iter()
            .find(|one| one.workspace == ws && one.id == id)
    }

    /// **What comes back, as the summary says it** (R-312): "at least 3 GB back · 2 not
    /// measured" where a row has no figure, so the figure is never more than is known.
    pub fn back_said(&self) -> String {
        let bytes = gb_said(self.bytes).replace(".0 GB", " GB");
        if self.unmeasured == 0 {
            return format!("{bytes} back");
        }
        let unmeasured = counted(self.unmeasured, "not measured", "not measured");
        format!("at least {bytes} back · {unmeasured}")
    }

    /// The list for Remove over the rows `asked`.
    fn removing<'a>(
        model: &ReposModel,
        asked: impl Iterator<Item = (&'a str, &'a str, (String, String))>,
        seen: &Seen,
    ) -> Self {
        let left = (ConfirmAction::Remove, &*seen.left_behind);
        Self::of(model, asked, left, &|ws, row| listed(ws, row, seen))
    }

    /// The rows `asked`, by workspace and id, each on the side `listed` puts it, with what to
    /// call it where `model` has no such row: that one stays, unless it is a branch `left_behind`.
    fn of<'a>(
        model: &ReposModel,
        asked: impl Iterator<Item = (&'a str, &'a str, (String, String))>,
        (action, left_behind): (ConfirmAction, &[LeftBehind]),
        listed: &dyn Fn(&str, &FolderRow) -> Listed,
    ) -> Self {
        let rows: HashMap<(&str, &str), &FolderRow> = rows(model)
            .map(|(ws, row)| ((ws, row.id.as_str()), row))
            .collect();
        let each = asked
            .map(|(ws, id, (name, repo))| {
                if let Some(row) = rows.get(&(ws, id)) {
                    return listed(ws, row);
                }
                let left = left_behind
                    .iter()
                    .find(|one| one.ws == ws && one.id().as_deref() == Some(id));
                match left.and_then(LeftBehind::going) {
                    Some(going) => Listed::Goes(going),
                    None => Listed::Stays(Staying {
                        id: id.to_owned(),
                        name,
                        repo,
                        workspace: ws.to_owned(),
                        reason: not_found(),
                        changed: false,
                    }),
                }
            })
            .collect();
        Self::in_order(action, model, each)
    }

    fn in_order(action: ConfirmAction, model: &ReposModel, each: Vec<Listed>) -> Self {
        let (mut goes, mut stays) = (Vec::new(), Vec::new());
        for one in each {
            match one {
                Listed::Goes(going) => goes.push(going),
                Listed::Stays(staying) => stays.push(staying),
            }
        }
        let place = |ws: &str| {
            model
                .workspaces
                .iter()
                .position(|one| one.workspace == ws)
                .unwrap_or(usize::MAX)
        };
        // Stable, so equal rows keep the model's order.
        goes.sort_by(|a: &Going, b: &Going| {
            let known = |one: &Going| one.bytes.unwrap_or(-1.0);
            place(&a.workspace)
                .cmp(&place(&b.workspace))
                .then(known(b).total_cmp(&known(a)))
        });
        stays.sort_by_key(|one: &Staying| place(&one.workspace));
        // From `0.0`: an empty float `sum` is `-0.0`.
        let bytes = goes
            .iter()
            .filter_map(|one| one.bytes)
            .fold(0.0, |all, one| all + one);
        let unmeasured = goes.iter().filter(|one| one.bytes.is_none()).count();
        Self {
            action,
            goes,
            stays,
            bytes,
            unmeasured: u32::try_from(unmeasured).unwrap_or(u32::MAX),
        }
    }
}

/// **How long a removed folder can be restored**, as the first list says it (R-186): the days
/// are [`Limits::keep_for`]'s.
pub fn restore_said(limits: &Limits) -> String {
    let days = limits.keep_for.as_secs() / (24 * 60 * 60);
    format!("You can restore one for {}.", counted(days, "day", "days"))
}

#[cfg(test)]
mod tests;
