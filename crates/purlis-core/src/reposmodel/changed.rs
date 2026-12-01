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
//! - **Phase 1 fills no Removed list and no act** (R-302's later part, F3 and F2):
//!   `removed_upserted`, `removed_gone` and `acts` are empty, and a gone row's `removed` is
//!   `None`. There is no `private` field (D21.3, D22.3).

use serde::Serialize;

use super::{FolderRow, RemovedEntry, ReposModel};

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
    /// What an act the asking window made came to: phase 2's F2 fills it.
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
/// (phase 2's F3; `None` in phase 1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RowGone {
    pub workspace: String,
    pub id: String,
    pub removed: Option<String>,
}

/// **What an act came to** (design §7.2, review3 G1): none until phase 2's F2 makes the acts,
/// so no value of it exists yet and `acts` is always empty.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum ActResult {}

/// **What moved between two models**: the rows and the head of one event, before it is
/// numbered ([`Changes::numbered`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Changes {
    pub rows_upserted: Vec<RowUpserted>,
    pub rows_gone: Vec<RowGone>,
    pub head: ReposModel,
}

impl Changes {
    /// The event for `plane`, numbered `generation`; its head carries the same number.
    pub fn numbered(self, plane: String, generation: u64) -> ReposModelChanged {
        let _ = (plane, generation);
        todo!()
    }
}

/// **The head of `model`**: everything that is not a row, as one event sends it whole. Its
/// `generation` is left at 0, so two heads compare by what they hold.
pub fn head(model: &ReposModel) -> ReposModel {
    model.clone()
}

/// **What moved from `last`, the model last sent (`None` before the first), to `now`**:
/// `None` where nothing did, since an event that says nothing is not sent.
pub fn changes(last: Option<&ReposModel>, now: &ReposModel) -> Option<Changes> {
    let _ = (last, now);
    None
}

#[cfg(test)]
mod tests;
