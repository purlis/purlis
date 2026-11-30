// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Agent identity, for the window** (#4485, spec #4469): the view tab's two commands, which list
//! an identity set up before One login (ADR 0128) and remove it. Nothing sets one up any more
//! (#8244, #8313): the core refuses its setup, and the window has no command to ask it.
//!
//! **Nothing secret crosses to the window.** It names an App's public client id and hears back the
//! lines that use it.
//!
//! Every command is the window's alone (`WINDOW_ONLY`): no link and no chat runs any of them.

use purlis_core::forge::agentidentity as core;
use purlis_core::secrets::{Ctx, Env};
use serde::Serialize;

use crate::planes::{PlaneId, Planes};

/// One App's row (Q6): which App, and for whom. A forge host has one, or one per owner where a
/// project's repos are under several.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct IdentityRow {
    pub host: String,
    /// The App's public client id.
    pub app: String,
    pub personas: Vec<String>,
    /// A line this flow didn't write: shown, never read with, and removed in the project file.
    pub by_hand: bool,
}

/// An App whose key is kept and whose lines were never written: made, and its setup never finished.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct IdentityPending {
    pub app: String,
}

/// What the tab draws.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct IdentitiesShown {
    pub rows: Vec<IdentityRow>,
    pub pending: Vec<IdentityPending>,
}

/// What a removal left, for the row to say.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct IdentityRemoved {
    /// The App's page on GitHub, where what remains is deleted.
    pub settings_page: Option<String>,
}

fn ctx_of(planes: &Planes, plane: &PlaneId) -> Result<Ctx, String> {
    Ok(Ctx::new(planes.held(plane)?.root(), Env::from_process()))
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| format!("Agent identity did not finish: {e}"))?
}

/// **A row as Agent identity shows it since One login** (#8244): the line's App, who uses it and
/// whether this flow wrote it, and nothing asked of GitHub. It takes no vault, so no App's key is
/// read to make a token: what the App acts as and on how many repos is GitHub's to show.
fn row_of(held: core::Held) -> IdentityRow {
    IdentityRow {
        host: core::HOST.to_owned(),
        by_hand: !held.ours(),
        personas: held.personas,
        app: held.app,
    }
}

/// An App made and never finished, by its client id alone: nothing is asked of GitHub (#8244).
fn pending_of(app: String) -> IdentityPending {
    IdentityPending { app }
}

/// **What the Agent identity tab draws**, read fresh: the project file's lines and the names of the
/// keys an unfinished App left. Since One login it only inspects and removes (#8244): no App's key
/// is used to get a token, and GitHub is not asked.
#[tauri::command]
#[specta::specta]
pub async fn agent_identities(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
) -> Result<IdentitiesShown, String> {
    let ctx = ctx_of(&planes, &plane)?;
    let root = planes.held(&plane)?.root().to_path_buf();
    blocking(move || {
        let held = core::held(&root)?;
        let rows = held.into_iter().map(row_of).collect();
        let pending = core::pending(&ctx, &root)?
            .into_iter()
            .map(pending_of)
            .collect();
        Ok(IdentitiesShown { rows, pending })
    })
    .await
}

/// **Removes an identity at once** (Q13): key, tool lines and live tokens, of what this flow
/// made. What remains on GitHub's side is the App itself, and the answer names its page.
///
/// That page is the one thing it asks GitHub (ADR 0128, amended 2026-11-30): [`core::stand`] signs
/// the App's JWT with its kept key and reads who the App is and where it is installed. It mints
/// no installation token, so nothing here can act on a repo.
#[tauri::command]
#[specta::specta]
pub async fn agent_identity_remove(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    app: String,
) -> Result<IdentityRemoved, String> {
    let ctx = ctx_of(&planes, &plane)?;
    let root = planes.held(&plane)?.root().to_path_buf();
    blocking(move || {
        // Asked first: once the key is gone, GitHub can't be asked as the App.
        let settings_page = core::stand(&ctx, &app)
            .ok()
            .map(|stand| stand.settings_page());
        core::remove(&ctx, &root, &app)?;
        Ok(IdentityRemoved { settings_page })
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_inspecting_and_removing_an_identity_is_registered() {
        let (value_free, vault_values): (&[&str], &[&str]) = app_commands!(command_names);
        let registered: Vec<&str> = value_free
            .iter()
            .chain(vault_values)
            .copied()
            .filter(|name| name.starts_with("agent_identit"))
            .collect();
        assert_eq!(
            registered,
            ["agent_identities", "agent_identity_remove"],
            "nothing sets up an identity since One login (#8244, #8313)"
        );
    }

    #[test]
    fn inspecting_shows_the_line_and_asks_github_nothing() {
        let row = row_of(core::Held {
            app: "Iv23li".into(),
            vault: core::VAULT.into(),
            key: core::key_of("Iv23li"),
            personas: vec!["steward".into()],
        });
        assert_eq!(
            row,
            IdentityRow {
                host: core::HOST.into(),
                app: "Iv23li".into(),
                personas: vec!["steward".into()],
                by_hand: false,
            }
        );
        assert_eq!(pending_of("Iv23other".into()).app, "Iv23other");
    }
}
