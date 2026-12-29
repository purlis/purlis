// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Start anyway** (D5, #8208, design §5.5): the person starts one task that waits for disk, below
//! its disk's floor. It is the person's alone (`personcommands`), served on no link
//! (`purlis_session_protocol::ui::WINDOW_ONLY`), and the only command in this file, so the entry it
//! calls is named in a file of the person's commands alone.

use crate::foldersapply::Accepted;
use crate::planes::{PlaneId, Planes};

/// What [`task_start_anyway`]'s door says it is doing.
pub(crate) const STARTING: &str = "starting the task now";

/// **Starts task `number`, which waits for disk, now** (R-265): it alone, whatever its disk has free.
/// Refused where it does not wait. Its cut and its start follow, and the chats' list says how it
/// went, as it does of every task.
#[tauri::command]
#[specta::specta]
pub async fn task_start_anyway(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    number: u32,
) -> Result<Accepted, String> {
    let start = started(&planes, &plane, number)?;
    crate::answer("task_start_anyway", STARTING, start).await
}

/// What [`task_start_anyway`] does off the window's thread. It starts no process.
pub(crate) fn started(
    planes: &Planes,
    plane: &PlaneId,
    number: u32,
) -> Result<impl FnOnce() -> Result<Accepted, String> + Send + 'static, String> {
    let held = planes.held(plane)?;
    Ok(move || {
        crate::diskwait::start_anyway(&held, number)?;
        Ok(Accepted {
            id: format!("task-{number}"),
        })
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::{Accepted, STARTING, started};
    use crate::planes::{PlaneId, Planes};

    /// `task_start_anyway` of task `number`, as the window asks it.
    pub(crate) async fn start(
        planes: &Planes,
        plane: &PlaneId,
        number: u32,
    ) -> Result<Accepted, String> {
        let start = started(planes, plane, number)?;
        crate::answer("task_start_anyway", STARTING, start).await
    }
}
