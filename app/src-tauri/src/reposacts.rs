// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The Repos view's new acts, each carried by a command of its own** (M2, R-300, design
//! §7.1's act table): See check, Wire again, Pull N commits, Push N commits and Merge when
//! checks pass, and the change a branch belongs to, which Land the change… lands.
//!
//! Each is the person's act from their window, served on no link
//! (`purlis_session_protocol::ui::WINDOW_ONLY`):
//!
//! - **Push N commits** ([`repo_folder_push`]) is `purlis worktree push` for the folder: its
//!   own branch to its remote, after purlis's scan of what it would publish. **It never
//!   commits**: what the folder holds uncommitted stays uncommitted.
//! - **Pull N commits** ([`repo_clone_pull`]) is `purlis worktree update` standing in the
//!   repo's clone: a fast-forward, or its own commits replayed, and refused over uncommitted
//!   changes.
//! - **Wire again** ([`repo_folder_wire_again`]) writes the project's layer into the folder,
//!   as a cut does.
//! - **See check** ([`repo_check_page`]) answers the request's checks page on its forge; the
//!   window opens it.
//! - **Merge when checks pass** ([`repo_branch_merge_when_checks_pass`]) asks the forge to
//!   merge the branch's open request once its checks pass, pinned to the head the forge has
//!   now, behind the one refusal every merge carrier meets for a change's branch
//!   ([`purlis_core::provenance::merge_alone_refused`], R-611).

use std::path::Path;

use purlis_core::repocmd::Say;

use crate::planes::{PlaneId, Planes};

/// [`repo_folder_push`], without a runtime.
pub(crate) fn push_in(root: &Path, ws: &str, repo: &str, piece: &str) -> Result<Vec<String>, String> {
    let _ = (root, ws, repo, piece);
    Err("not built".to_owned())
}

/// [`repo_clone_pull`], without a runtime.
pub(crate) fn pull_in(root: &Path, ws: &str, repo: &str) -> Result<Vec<String>, String> {
    let _ = (root, ws, repo);
    Err("not built".to_owned())
}

/// [`repo_folder_wire_again`], without a runtime.
pub(crate) fn wire_in(root: &Path, ws: &str, repo: &str, piece: &str) -> Result<String, String> {
    let _ = (root, ws, repo, piece);
    Err("not built".to_owned())
}

/// [`repo_check_page`], without a runtime.
pub(crate) fn check_page_in(root: &Path, ws: &str, repo: &str, request: u64) -> Result<String, String> {
    let _ = (root, ws, repo, request);
    Err("not built".to_owned())
}

/// [`repo_branch_merge_when_checks_pass`], without a runtime: the refusal for a change's
/// branch first, then `forge`, which asks the forge, only where nothing refused.
pub(crate) fn merge_when_checks_pass_in(
    root: &Path,
    ws: &str,
    repo: &str,
    branch: &str,
    forge: impl FnOnce() -> Result<String, String>,
) -> Result<String, String> {
    let _ = (root, ws, repo, branch);
    forge()
}

/// The lines a verb said, as the window is told them.
fn said_of(code: u8, said: Vec<Say>) -> Result<Vec<String>, String> {
    crate::workspaces::ran(code, said)
}

/// **Push N commits**: the folder's own branch pushed to its remote. Never a commit.
#[tauri::command]
#[specta::specta]
pub(crate) async fn repo_folder_push(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    workspace: String,
    repo: String,
    piece: String,
) -> Result<Vec<String>, String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    crate::answer("repo_folder_push", "pushing the branch", move || {
        push_in(&root, &workspace, &repo, &piece)
    })
    .await
}

/// **Pull N commits**: the repo's clone brought up to the remote branch it follows.
#[tauri::command]
#[specta::specta]
pub(crate) async fn repo_clone_pull(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    workspace: String,
    repo: String,
) -> Result<Vec<String>, String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    crate::answer("repo_clone_pull", "pulling the repo's commits", move || {
        pull_in(&root, &workspace, &repo)
    })
    .await
}

/// **Wire again**: the project's layer written into the folder again.
#[tauri::command]
#[specta::specta]
pub(crate) async fn repo_folder_wire_again(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    workspace: String,
    repo: String,
    piece: String,
) -> Result<String, String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    crate::answer("repo_folder_wire_again", "wiring the folder", move || {
        wire_in(&root, &workspace, &repo, &piece)
    })
    .await
}

/// **See check**: the page of request `request`'s checks on the repo's forge.
#[tauri::command]
#[specta::specta]
pub(crate) async fn repo_check_page(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    workspace: String,
    repo: String,
    request: u32,
) -> Result<String, String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    crate::answer("repo_check_page", "finding the check's page", move || {
        check_page_in(&root, &workspace, &repo, u64::from(request))
    })
    .await
}

/// **Merge when checks pass**: the forge asked to merge `branch`'s open request once its checks
/// pass, at the head it has now. Refused for a change's branch (R-611).
#[tauri::command]
#[specta::specta]
pub(crate) async fn repo_branch_merge_when_checks_pass(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    workspace: String,
    repo: String,
    branch: String,
) -> Result<String, String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    crate::answer(
        "repo_branch_merge_when_checks_pass",
        "asking the forge to merge when checks pass",
        move || {
            merge_when_checks_pass_in(&root, &workspace, &repo, &branch, || {
                Err("not built".to_owned())
            })
        },
    )
    .await
}

/// **The change `branch` belongs to**, which Land the change… lands: `None` where none names
/// it. Read from the change records alone, as the row's act and the refusal read it.
#[tauri::command]
#[specta::specta]
pub(crate) async fn repo_branch_change(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    workspace: String,
    repo: String,
    branch: String,
) -> Result<Option<String>, String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    crate::answer("repo_branch_change", "reading the branch's change", move || {
        Ok(purlis_core::provenance::change_of_branch(
            &root, &workspace, &repo, &branch,
        ))
    })
    .await
}

#[cfg(test)]
mod tests;
