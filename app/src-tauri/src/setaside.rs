// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A set-aside folder, shown to the person** (A4.3, #8160; R-124, design §7.3, UI.8):
//! **Reveal in {Finder}** on a set-aside entry, over the window's existing reveal. It is the
//! person's alone (`personcommands`), served on no link (`purlis_session_protocol::ui::
//! WINDOW_ONLY`), and the only command in this file, so the core entry it calls is named in a
//! file of the person's commands alone.

use crate::planes::{PlaneId, Planes};

// **Reveal in {Finder} of set-aside mark `mark` of workspace `ws`** (R-124). The window names a
// mark, never a path: the mark must be a ULID and a standing set-aside mark of `ws`, and the
// place comes from it. The core opens that place by the held walk (#9115's Reveal rule), checks
// that the path it hands over is the held folder, and the opener plugin's reveal gets only that
// path; the path a notice shows is never what is acted on. Placed on a blocking thread, never
// the one that draws (#1007). Not a doc comment, because the generated bindings carry those.
#[tauri::command]
#[specta::specta]
pub async fn folder_reveal(
    app: tauri::AppHandle,
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    ws: String,
    mark: String,
) -> Result<(), String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    crate::answer(
        "folder_reveal",
        "showing the folder purlis set aside",
        move || {
            revealed(&root, &ws, &mark, |path| {
                use tauri_plugin_opener::OpenerExt as _;
                app.opener()
                    .reveal_item_in_dir(path)
                    .map_err(|e| format!("The system did not show the folder: {e}"))
            })
        },
    )
    .await
}

/// [`folder_reveal`] of the project at `root`, with `reveal` in place of the file manager: the
/// mark's place opened by the core's held walk, and `reveal` handed what that walk reached.
/// Windows records no removal yet (D27.2), so there is none to show there.
pub(crate) fn revealed(
    root: &std::path::Path,
    ws: &str,
    mark: &str,
    reveal: impl FnOnce(&std::path::Path) -> Result<(), String>,
) -> Result<(), String> {
    #[cfg(unix)]
    {
        let state = purlis_core::appstate::dir(root)
            .ok_or_else(|| "purlis has no data folder on this machine.".to_owned())?;
        purlis_core::sweep::intent::StateRecords::reading(&state, root)
            .reveal_set_aside(ws, mark, reveal)?
    }
    #[cfg(not(unix))]
    {
        let _ = (root, reveal);
        Err(format!("purlis has no folder set aside as {mark} in {ws}."))
    }
}

#[cfg(all(test, unix))]
mod tests;
