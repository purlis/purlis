// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A folder back, as the person asked** (R2.2, #8153; R-315, design §3.7, §7.3): **Restore
//! folder** of a removal, and **New folder** of a branch whose folder is gone. Each is handed to
//! the project's sweeper, which carries it out on its own thread, and is answered at once. Both
//! are the person's alone (`personcommands`), served on no link
//! (`purlis_session_protocol::ui::WINDOW_ONLY`), and the only commands in this file, so the core
//! entries they call are named in a file of the person's commands alone.
//!
//! What each came to is in the log until the Repos view's event carries it (M3); the folder
//! itself reaches the view as any folder does, when the sweeper has read it.

use crate::foldersapply::Accepted;
use crate::planes::{PlaneId, Planes};

/// What [`folder_restore`]'s door says it is doing.
pub(crate) const RESTORING: &str = "handing over the folder to restore";

/// What [`folder_recut`]'s door says it is doing.
pub(crate) const CUTTING: &str = "handing over the branch to make a folder for";

/// What the window is told where nothing can bring a folder back.
const NO_SWEEPER: &str = "purlis does not read this project's folders now, so it brought none \
                          back. Open the project again.";

/// **Restores the folder of removal `removed_id`** of workspace `ws` (R-171): answered at once.
/// Refused here where either names nothing purlis could have removed.
#[tauri::command]
#[specta::specta]
pub async fn folder_restore(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    ws: String,
    removed_id: String,
) -> Result<Accepted, String> {
    let hand = handed(&planes, &plane, Ask::Restore { ws, removed_id }, logged)?;
    crate::answer("folder_restore", RESTORING, hand).await
}

/// **Makes a folder for `branch`** of `repo` in workspace `ws`, which has none (R-315): answered at
/// once. Refused here where a name is not one purlis accepts, or its folder would be outside the
/// workspace.
#[tauri::command]
#[specta::specta]
pub async fn folder_recut(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    ws: String,
    repo: String,
    branch: String,
) -> Result<Accepted, String> {
    let hand = handed(&planes, &plane, Ask::Recut { ws, repo, branch }, logged)?;
    crate::answer("folder_recut", CUTTING, hand).await
}

/// What the person asked for.
#[derive(Debug)]
pub(crate) enum Ask {
    Restore {
        ws: String,
        removed_id: String,
    },
    Recut {
        ws: String,
        repo: String,
        branch: String,
    },
}

/// What an ask came to: the window's sentences, or the one that says why not.
pub(crate) type CameTo = Result<Vec<String>, String>;

/// Keeps what act `id` came to in the log.
fn logged(id: &str, came_to: CameTo) {
    match came_to {
        Ok(said) => tracing::info!("purlis: {id}: {}", said.join(" ")),
        Err(why) => tracing::warn!("purlis: {id}: {why}"),
    }
}

/// What both commands do off the window's thread: the arguments are checked, the ask is handed
/// over, and the act's id is the answer; `tell` is told what it came to. It starts no process.
pub(crate) fn handed(
    planes: &Planes,
    plane: &PlaneId,
    ask: Ask,
    tell: impl FnOnce(&str, CameTo) + Send + 'static,
) -> Result<impl FnOnce() -> Result<Accepted, String> + Send + 'static, String> {
    let held = planes.held(plane)?;
    Ok(move || hand(&held, ask, tell))
}

#[cfg(unix)]
fn hand(
    held: &crate::planes::Held,
    ask: Ask,
    tell: impl FnOnce(&str, CameTo) + Send + 'static,
) -> Result<Accepted, String> {
    use std::sync::atomic::{AtomicU64, Ordering};

    use purlis_core::sweep::restore::{new_folder_said, recut_arguments, restore_arguments};

    // Unique in this process, which is as far as an act's result goes.
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let id = format!("folder-back-{}", NEXT.fetch_add(1, Ordering::Relaxed));
    let act = id.clone();
    let taken = match ask {
        Ask::Restore { ws, removed_id } => {
            restore_arguments(&ws, &removed_id).map_err(|stop| stop.in_window())?;
            held.with_sweeper(|sweeper| {
                sweeper.folder_restore(
                    &ws,
                    &removed_id,
                    Box::new(move |came_to| {
                        let said = came_to.map(|back| back.said());
                        tell(&act, said.map_err(|stop| stop.in_window()));
                    }),
                )
            })
        }
        Ask::Recut { ws, repo, branch } => {
            recut_arguments(held.root(), &ws, &repo, &branch)
                .map_err(|stop| new_folder_said(&stop))?;
            held.with_sweeper(|sweeper| {
                sweeper.folder_recut(
                    &ws,
                    &repo,
                    &branch,
                    Box::new(move |came_to| {
                        let said = came_to.map(|made| made.lines());
                        tell(
                            &act,
                            said.map(|lines| lines.into_iter().map(str::to_owned).collect())
                                .map_err(|stop| new_folder_said(&stop)),
                        );
                    }),
                )
            })
        }
    };
    taken
        .map(|_| Accepted { id })
        .ok_or_else(|| NO_SWEEPER.to_owned())
}

/// purlis keeps no record of a removal here yet, so it brings nothing back (D27.2).
#[cfg(not(unix))]
fn hand(
    _: &crate::planes::Held,
    _: Ask,
    _: impl FnOnce(&str, CameTo) + Send + 'static,
) -> Result<Accepted, String> {
    Err(NO_SWEEPER.to_owned())
}

#[cfg(all(test, unix))]
mod tests;
