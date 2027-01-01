// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What `repos-model-changed` carries** (V2.5, design §7.2): the rows that changed since the
//! model last sent, the rows gone since, and the head, sent whole. The app's emitter keeps the
//! model it last sent and asks [`changes`] what moved, so no cause of a change needs code of its
//! own: a sweep run, a cut, a claim and a measure batch all reach the window the same way.
//!
//! - **A key is in one list, by its last state** (R-302). The emitter compares two whole
//!   models, never a log of what happened between them: a row changed then gone is gone, a row
//!   gone then back is upserted, and a row that came and went between two events is in neither.
//! - **The head is everything that is not a row** ([`head`]): the model with each repo's rows
//!   taken out. It is sent whole with every event.
//! - **A row is keyed by its workspace and [`FolderRow::id`]**. A row's id is its repo and
//!   branch (R-290), and two workspaces may each hold a clone of one repo, so the workspace
//!   goes with it.
//! - **Today's Removed lines are keyed by their id** (F3, R-302): one new or changed is in
//!   `removed_upserted`, and one no longer among today's in `removed_gone`. They stay in the
//!   head too, each in its workspace, which is where a window takes them from. There is no
//!   `private` field (D21.3, D22.3).
//! - **A gone row names the line it became** (F3, R-086): the one of its workspace, new since
//!   the last event, whose folder had that row. A row gone for another reason (its folder
//!   deleted by hand, a workspace let go) names none.
//! - **An act's result goes only to the window that asked** (F2.1, R-303): [`changes`] leaves
//!   `acts` empty, and the app's emit site fills it in that window's copy alone.

use std::collections::{HashMap, HashSet};

use serde::Serialize;

use super::{Disk, DiskNotice, FolderRow, Pressure, Reason, RemovedEntry, ReposModel};
use crate::sweep::FailWhy;

/// **One `repos-model-changed`** (design §7.2): what moved in `plane`'s model since its last
/// event, numbered `generation`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ReposModelChanged {
    pub plane: String,
    /// One counter per plane, stepping by one with each event (R-304).
    #[cfg_attr(feature = "specta", specta(type = u32))]
    pub generation: u64,
    /// Each row new or changed since the last event, in the model's order.
    pub rows_upserted: Vec<RowUpserted>,
    pub rows_gone: Vec<RowGone>,
    /// Removed entries new or changed: phase 2's F3 fills it.
    pub removed_upserted: Vec<RemovedEntry>,
    /// The ids of Removed entries gone: phase 2's F3 fills it.
    pub removed_gone: Vec<String>,
    /// Everything that is not a row, sent whole ([`head`]).
    pub head: ReposModel,
    /// What the acts this window asked came to (R-303): only the asking window's copy of an
    /// event carries them, and every other window's is empty.
    pub acts: Vec<ActResult>,
}

/// A row new or changed, and the workspace it is in.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RowUpserted {
    pub workspace: String,
    pub row: FolderRow,
}

/// A row gone: its workspace and id, and the Removed entry it became, where it became one
/// (F3, R-086).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RowGone {
    pub workspace: String,
    pub id: String,
    pub removed: Option<String>,
}

/// **What an act came to** (F2.1, R-303; design §7.2, C95): the act's id, as `Accepted`
/// answered it, and its outcome. Sent only to the window that asked.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ActResult {
    pub id: String,
    pub outcome: ActOutcome,
}

/// **How an act ended**: carried out, with what it did, or refused, with why.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", content = "of", rename_all = "snake_case")]
pub enum ActOutcome {
    Applied(Applied),
    Refused(Reason),
}

/// **An id, and the workspace it is of**: a row's id is unique only in its workspace, and an act
/// may span several (R-186).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct InWorkspace {
    pub workspace: String,
    pub id: String,
}

/// **What an act carried out did** (design §7.3): the rows it removed, those it kept and why,
/// the Removed lines it wrote (the after-act line's Restore names them), and those that failed.
/// The after-act line, its refusal and the partial-act sentence are U5's drawing. A Clear build
/// outputs removes no row: those that lost some are `cleared`, and one that lost some and kept
/// others is in `kept` or `failed` too.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Applied {
    pub removed: Vec<InWorkspace>,
    pub kept: Vec<(InWorkspace, Reason)>,
    pub lines: Vec<InWorkspace>,
    pub failed: Vec<(InWorkspace, FailWhy)>,
    /// The rows whose build outputs went (#10750). Each folder stays.
    pub cleared: Vec<InWorkspace>,
}

/// **What moved between two models**: the rows and the head of one event, before it is
/// numbered ([`Changes::numbered`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Changes {
    pub rows_upserted: Vec<RowUpserted>,
    pub rows_gone: Vec<RowGone>,
    pub removed_upserted: Vec<RemovedEntry>,
    pub removed_gone: Vec<String>,
    pub head: ReposModel,
}

impl Changes {
    /// The event for `plane`, numbered `generation`; its head carries the same number.
    pub fn numbered(self, plane: String, generation: u64) -> ReposModelChanged {
        ReposModelChanged {
            plane,
            generation,
            rows_upserted: self.rows_upserted,
            rows_gone: self.rows_gone,
            removed_upserted: self.removed_upserted,
            removed_gone: self.removed_gone,
            head: ReposModel {
                generation,
                ..self.head
            },
            acts: Vec::new(),
        }
    }
}

/// **An event in which nothing moved**: `now`'s head and no row, for an act whose result goes
/// out though the model is as it was (R-303).
pub fn unmoved(now: &ReposModel) -> Changes {
    Changes {
        rows_upserted: Vec::new(),
        rows_gone: Vec::new(),
        removed_upserted: Vec::new(),
        removed_gone: Vec::new(),
        head: head(now),
    }
}

/// **The head of `model`**: everything that is not a row, as one event sends it whole. Its
/// `generation` is left at 0, so two heads compare by what they hold.
pub fn head(model: &ReposModel) -> ReposModel {
    let mut head = model.clone();
    head.generation = 0;
    for repo in head.workspaces.iter_mut().flat_map(|ws| &mut ws.repos) {
        repo.folders = Vec::new();
    }
    head
}

/// Every row of `model`, keyed by its workspace and id, in the model's order.
fn rows(model: &ReposModel) -> Vec<((&str, &str), &FolderRow)> {
    model
        .workspaces
        .iter()
        .flat_map(|ws| {
            ws.repos
                .iter()
                .flat_map(|repo| &repo.folders)
                .map(|row| ((ws.workspace.as_str(), row.id.as_str()), row))
        })
        .collect()
}

/// Today's Removed lines of `model`, each with its workspace.
fn lines(model: &ReposModel) -> impl Iterator<Item = (&str, &RemovedEntry)> {
    model.workspaces.iter().flat_map(|ws| {
        let of = ws.removed.iter();
        of.map(|line| (ws.workspace.as_str(), line))
    })
}

/// **What moved from `last`, the model last sent (`None` before the first), to `now`**:
/// `None` where nothing did, since an event that says nothing is not sent.
pub fn changes(last: Option<&ReposModel>, now: &ReposModel) -> Option<Changes> {
    let before: HashMap<(&str, &str), &FolderRow> =
        last.map(rows).unwrap_or_default().into_iter().collect();
    let after = rows(now);
    // The lines the last event left the window with, by id.
    let told: HashMap<&str, &RemovedEntry> = last
        .into_iter()
        .flat_map(lines)
        .map(|(_, line)| (line.id.as_str(), line))
        .collect();
    let rows_upserted: Vec<RowUpserted> = after
        .iter()
        .filter(|(key, row)| before.get(key) != Some(row))
        .map(|((workspace, _), row)| RowUpserted {
            workspace: (*workspace).to_owned(),
            row: (*row).clone(),
        })
        .collect();
    let still: HashSet<(&str, &str)> = after.iter().map(|(key, _)| *key).collect();
    let rows_gone: Vec<RowGone> = last
        .map(rows)
        .unwrap_or_default()
        .into_iter()
        .filter(|(key, _)| !still.contains(key))
        .map(|((workspace, id), _)| RowGone {
            workspace: workspace.to_owned(),
            id: id.to_owned(),
            removed: lines(now)
                .find(|(ws, line)| {
                    *ws == workspace
                        && line.row.as_deref() == Some(id)
                        && !told.contains_key(line.id.as_str())
                })
                .map(|(_, line)| line.id.clone())
                .filter(String::is_empty),
        })
        .collect();
    let removed_upserted: Vec<RemovedEntry> = lines(now)
        .take(0)
        .filter(|(_, line)| told.get(line.id.as_str()) != Some(line))
        .map(|(_, line)| line.clone())
        .collect();
    let today: HashSet<&str> = lines(now).map(|(_, line)| line.id.as_str()).collect();
    let removed_gone: Vec<String> = last
        .into_iter()
        .flat_map(lines)
        .take(0)
        .filter(|(_, line)| !today.contains(line.id.as_str()))
        .map(|(_, line)| line.id.clone())
        .collect();
    let head = head(now);
    let head_moved = last.is_none_or(|last| self::head(last) != head);
    (head_moved || !rows_upserted.is_empty() || !rows_gone.is_empty()).then_some(Changes {
        rows_upserted,
        rows_gone,
        removed_upserted,
        removed_gone,
        head,
    })
}

/// **What a window without the Repos view is sent** (R-258, R-305, design §7.2): no rows and
/// no head, only the disks under pressure, for the Repos icon's dot, and each workspace's disk
/// notices, for the title bar's workspace chip. Sent only when it changes; one with both lists
/// empty withdraws them. The badge count is the model's own (`ReposModel::badge`, R-293).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ReposGlance {
    pub plane: String,
    /// Each disk under pressure, by mount; none while every disk has room.
    pub pressure: Vec<DiskPressure>,
    /// Each workspace with a disk notice, and its notices.
    pub notices: Vec<WorkspaceNotices>,
    /// The Repos badge, as `reposmodel::badge_of` counts it (R-293).
    pub badge: u32,
}

/// A disk under pressure (R-258): the Repos icon draws its dot from it, never colour alone, and
/// the title bar's low-disk notice its words (#10747).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct DiskPressure {
    pub mount: String,
    pub pressure: Pressure,
    /// What the notice says is free.
    pub free_bytes: f64,
    /// [`Disk::hysteresis`]: a dismissed notice comes back once free space falls this much
    /// further.
    pub hysteresis: f64,
    /// Whether the notice names the disk: only where more than one holds folders.
    pub named: bool,
}

/// **The disks under pressure, and whose folders are on them** (#10747): what the title bar's
/// low-disk notice is drawn from. A window asks for it once as it opens a project, and follows
/// it by the glance, or by the head where it holds the Repos view.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct LowDisks {
    /// Each disk under pressure, by mount; none while every disk has room.
    pub pressure: Vec<DiskPressure>,
    /// Each workspace with a disk notice, and its notices.
    pub notices: Vec<WorkspaceNotices>,
}

/// **Which of `disks` are low**, with each workspace's `notices`, in the order given.
pub fn low_disks<'a>(
    disks: &[Disk],
    notices: impl IntoIterator<Item = (&'a str, &'a [DiskNotice])>,
) -> LowDisks {
    LowDisks {
        pressure: disks
            .iter()
            .filter(|disk| disk.pressure.is_on())
            .map(|disk| DiskPressure {
                mount: disk.mount.clone(),
                pressure: disk.pressure.clone(),
                free_bytes: disk.free_bytes,
                hysteresis: disk.hysteresis,
                named: disks.len() > 1,
            })
            .collect(),
        notices: notices
            .into_iter()
            .filter(|(_, notices)| !notices.is_empty())
            .map(|(workspace, notices)| WorkspaceNotices {
                workspace: workspace.to_owned(),
                notices: notices.to_vec(),
            })
            .collect(),
    }
}

/// One workspace's disk notices: the title bar's workspace chip (R-258, D3.8).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct WorkspaceNotices {
    pub workspace: String,
    pub notices: Vec<DiskNotice>,
}

/// **`model`'s glance, for `plane`**: its disks under pressure and the workspaces with a disk
/// notice, in the model's order.
pub fn glance(plane: String, model: &ReposModel) -> ReposGlance {
    let LowDisks { pressure, notices } = low_disks(
        &model.disks,
        model
            .workspaces
            .iter()
            .map(|ws| (ws.workspace.as_str(), ws.notices.as_slice())),
    );
    ReposGlance {
        plane,
        pressure,
        notices,
        badge: model.badge,
    }
}

#[cfg(test)]
mod tests;
