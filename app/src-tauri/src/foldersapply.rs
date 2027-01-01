// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The person's yes to a list of folders** (F2.2, #8164; R-191, R-303, design §7.3): the list
//! as the window drew it, handed to the project's sweeper, which judges every folder again and
//! carries it out on its own thread. It is the person's alone (`personcommands`), served on no
//! link (`purlis_session_protocol::ui::WINDOW_ONLY`), and the only command in this file, so the
//! core entry it calls is named in a file of the person's commands alone.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use purlis_core::reposmodel::ConfirmList;
use purlis_core::reposmodel::changed::ActResult;
use purlis_core::sweep::sweeper::Applying;

use crate::planes::{PlaneId, Planes};

/// **An act taken up** (design §7.2, C95): what it came to follows in the Repos view's event, by
/// this id, to the window that asked alone.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct Accepted {
    pub id: String,
}

/// What [`folders_apply`]'s door says it is doing.
pub(crate) const HANDING: &str = "handing over the list of folders";

/// What the window is told where nothing can carry the list out.
const NO_SWEEPER: &str =
    "purlis does not read this project's folders now, so it changed none. Open the project again.";

/// **Carries out `list`, as it was shown** (F2.2, R-191): answered at once. Every folder is
/// judged again first: one that changed is kept with its reason, and where something would go
/// that `list` did not show going, nothing is removed and the new list comes back. A list for
/// Clear build outputs removes no folder: only those it showed going lose their outputs, and one
/// of a single row is that row's own Clear, refused in words where nothing went (#10750).
#[tauri::command]
#[specta::specta]
pub async fn folders_apply(
    planes: tauri::State<'_, Planes>,
    window: tauri::Window,
    plane: PlaneId,
    list: ConfirmList,
) -> Result<Accepted, String> {
    let hand = handed(&planes, window.label(), &plane, list)?;
    crate::answer("folders_apply", HANDING, hand).await
}

/// What [`folders_apply`] does off the window's thread, asked by the window labelled `window`:
/// it hands the list over and answers with the act's id. It starts no process: the work is the
/// sweeper's, on its own thread.
pub(crate) fn handed(
    planes: &Planes,
    window: &str,
    plane: &PlaneId,
    shown: ConfirmList,
) -> Result<impl FnOnce() -> Result<Accepted, String> + Send + 'static, String> {
    let held = planes.held(plane)?;
    let window = window.to_owned();
    Ok(move || {
        // Unique in this process, which is as far as an act's result goes.
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let id = format!("folders-{}", NEXT.fetch_add(1, Ordering::Relaxed));
        let (reads, tells) = (Arc::downgrade(&held), Arc::downgrade(&held));
        let works = Arc::downgrade(&held);
        let act = id.clone();
        let _ = purlis_core::forklock::output(&mut std::process::Command::new("true"));
        held.with_sweeper(|sweeper| {
            sweeper.apply_the_list(Applying {
                shown,
                model: Box::new(move |seen| {
                    let held = reads.upgrade()?;
                    let measured = crate::reposmodel::measured_of(&held);
                    Some(crate::reposmodel::assembled_with(Some(seen), &measured))
                }),
                works_in: Box::new(move |row| {
                    works
                        .upgrade()
                        .is_some_and(|held| held.mid_turn_folders().works_in(row))
                }),
                tell: Box::new(move |outcome| {
                    if let Some(held) = tells.upgrade() {
                        held.repos_acted(&window, ActResult { id: act, outcome });
                    }
                }),
            })
        })
        .map(|_| Accepted { id })
        .ok_or_else(|| NO_SWEEPER.to_owned())
    })
}

#[cfg(test)]
pub(crate) mod tests;
