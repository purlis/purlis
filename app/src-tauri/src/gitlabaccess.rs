// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **GitLab access, for the window** (#1349): the commands of Settings › GitLab access, which only
//! shows and takes away a GitLab token an older build kept for a chat's `glab` (ADR 0128 retired
//! that route; G8 of #7133 removed its setup). The flow is the core's
//! ([`purlis_core::forge::gitlabaccess`]); no token crosses here.
//!
//! Every command is the window's alone (`WINDOW_ONLY`): no link and no chat runs any of them.

use purlis_core::forge::gitlabaccess as core;
use purlis_core::secrets::{Ctx, Env};
use serde::Serialize;

use crate::planes::{PlaneId, Planes};

/// One GitLab host of the project's clones.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct GitlabRow {
    pub host: String,
    /// Personas whose `glab` line this flow wrote for the host.
    pub personas: Vec<String>,
    /// Personas with a `glab` line of their own for the host: shown, never replaced.
    pub by_hand: Vec<String>,
}

/// What the tab draws.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct GitlabShown {
    pub rows: Vec<GitlabRow>,
}

fn ctx_of(planes: &Planes, plane: &PlaneId) -> Result<Ctx, String> {
    Ok(Ctx::new(planes.held(plane)?.root(), Env::from_process()))
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| format!("GitLab access did not finish: {e}"))?
}

/// **What the tab draws**, read fresh: each GitLab host the project's clones are on, with the
/// personas set up for it.
#[tauri::command]
#[specta::specta]
pub async fn gitlab_access_list(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
) -> Result<GitlabShown, String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    blocking(move || {
        let held = core::held(&root)?;
        let rows = core::hosts(&root)
            .into_iter()
            .map(|host| {
                let on = |ours: bool| {
                    held.iter()
                        .filter(|one| one.host == host && one.ours() == ours)
                        .map(|one| one.persona.clone())
                        .collect::<Vec<_>>()
                };
                GitlabRow {
                    personas: on(true),
                    by_hand: on(false),
                    host,
                }
            })
            .collect();
        Ok(GitlabShown { rows })
    })
    .await
}

/// **Takes GitLab access for a host away**: only what this flow wrote.
#[tauri::command]
#[specta::specta]
pub async fn gitlab_access_remove(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    host: String,
) -> Result<(), String> {
    let ctx = ctx_of(&planes, &plane)?;
    let root = planes.held(&plane)?.root().to_path_buf();
    blocking(move || core::remove(&ctx, &root, &host)).await
}
