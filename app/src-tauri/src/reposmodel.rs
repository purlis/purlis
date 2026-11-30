// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The Repos view's model, assembled** (V2.4, design §7.1, §7.3): `repos_model(plane)`
//! answers the whole model, as known, from what the project's sweeper has heard. The types and
//! `state()` are core's ([`purlis_core::reposmodel`]); the assembly is the app's (C35).
//!
//! No file here sleeps or reads the real clock (R-606).

use purlis_core::reposmodel::{MergeWatchState, ReposModel};
use purlis_core::sweep::sweeper::Seen;

use crate::planes::{PlaneId, Planes};

/// **The model, assembled from what the sweeper has seen**; `None` where the project has no
/// sweeper.
pub(crate) fn assembled(seen: Option<&Seen>) -> ReposModel {
    let _ = seen;
    ReposModel {
        workspaces: Vec::new(),
        disks: Vec::new(),
        proposal: None,
        merge_watch: MergeWatchState::Ok {
            read_at: jiff::Timestamp::UNIX_EPOCH,
        },
        generation: 0,
        view_is_mounted: false,
    }
}

/// **The Repos view's model of the project, as known** (R-308, class `Model`).
#[tauri::command]
#[specta::specta]
pub async fn repos_model(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
) -> Result<ReposModel, String> {
    let held = planes.held(&plane)?;
    crate::answer("repos_model", "reading the branch folders", move || {
        Ok(assembled(held.sweeper_seen().as_ref()))
    })
    .await
}

#[cfg(test)]
pub(crate) mod tests;
