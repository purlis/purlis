// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **When a found update is told as a system notification** (#10935): each version once on this
//! machine, across restarts too, and never while the person is Quiet or already at purlis. The
//! title bar's offer is not decided here: every check sends it (`super::look`).

/// Tells of `version`, found by a check, with `show`, unless it was told of before or is held back
/// now (`crate::asknotify::holds_back`). One held back is not marked, so a later check tells it.
pub fn announce<R: tauri::Runtime>(app: &tauri::AppHandle<R>, version: &str, show: impl FnOnce()) {
    if !crate::asknotify::holds_back(app) && claim(version) {
        show();
    }
}

/// Marks `version` as told in the machine store, and says whether it was not yet. Only the last
/// version is kept. Marked before it is shown, and `false` where it cannot be: a notification
/// missed is still offered in the title bar, and one that cannot be marked would come back at
/// every check.
fn claim(version: &str) -> bool {
    let Some(root) = purlis_core::machine::config_root() else {
        return false;
    };
    let mut claimed = false;
    let marked = purlis_core::machine::update(&root, |store| {
        if store.update_told.as_deref() != Some(version) {
            store.update_told = Some(version.to_owned());
            claimed = true;
        }
    });
    marked.is_ok() && claimed
}

#[cfg(test)]
mod tests;
