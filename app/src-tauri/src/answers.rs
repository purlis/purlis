// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The sealed answers, for the window** (M75 slice 07a, #7015, part 2; spec §8.10): the state
//! the open project's answers are in, the nevers imported from the old files, and the device id
//! the person confirms. The window draws them; slice 07b refuses on the state.
//!
//! - [`settle_at_open`] registers the project and **imports the person's old nevers once**
//!   (Q320) as it opens, before any chat of it starts or is put back (R-M2).
//! - [`answers_shown`] does the same again (it changes nothing the second time) and reads where
//!   the answers stand. It is the window's alone.
//! - [`confirm_device_id`] is **the person's press**: the one place this app makes an
//!   [`answers::Press`]. It names the id the window showed, so an id that changed since is never
//!   confirmed unseen. It is the window's alone, never a link's: a chat's request is not the
//!   person's press.
//! - [`forget_lost_owner_records`] is the person's press of "Forget the lost owner records"
//!   (#7748): the Notice's way out of an owner record that is missing or was changed, and the
//!   window's alone for the same reason.
//! - [`record_root_git`] is the person's press of "Record this repository" (#8761): the Notice's way out
//!   where the project's committed policy reads strict because the `.git` at its folder is not the
//!   one purlis recorded. The window's alone for the same reason.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use purlis_core::secrets::answers::{self, Device, Import, State};

use crate::planes::PlaneId;

/// The device id, as Settings shows it: a display label only, with no rename.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct DeviceShown {
    /// `confirmed`, `unconfirmed` (sealed, waiting for the person) or `unset` (no keyring, a
    /// registry that does not read, or no project opened yet).
    pub state: String,
    /// The id, where one is sealed.
    pub id: Option<String>,
}

/// Where the open project's sealed answers stand.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct AnswersShown {
    /// `fresh`, `holds`, `no-keyring`, `unverifiable` or `deny`.
    pub state: String,
    /// Why the answers are in the deny state, one sentence each; empty otherwise.
    pub deny: Vec<String>,
    /// The nevers an import just sealed from the old files, each as `asking -> target`: told
    /// once, by the first read after the import.
    pub imported: Vec<String>,
    /// The files an earlier build kept that purlis no longer reads, so are safe to delete.
    pub old_files: Vec<String>,
    /// What the import could not do, said for the person; none when it went through or had
    /// nothing to do.
    pub import_failed: Option<String>,
    /// What purlis ignored or cannot do, one sentence each.
    pub notices: Vec<String>,
    /// Whether the store lists an owner record that is missing or fails its seal (Q339.8, #7748):
    /// it reads as no one's, and no new owner record is made while it is listed.
    pub owner_records_lost: bool,
    /// Whether the `.git` at the project's folder is not the one purlis recorded, or none is
    /// recorded (#8761): the project's committed policy reads strict until the person records it.
    pub root_git_unrecorded: bool,
    /// The device id.
    pub device: DeviceShown,
}

fn state_word(state: &State) -> &'static str {
    match state {
        State::Fresh => "fresh",
        State::Holds => "holds",
        State::NoKeyring => "no-keyring",
        State::Unverifiable => "unverifiable",
        State::Deny(_) => "deny",
    }
}

fn device_shown() -> DeviceShown {
    match answers::device() {
        Device::Confirmed(id) => DeviceShown {
            state: "confirmed".to_owned(),
            id: Some(id),
        },
        Device::Unconfirmed(id) => DeviceShown {
            state: "unconfirmed".to_owned(),
            id: Some(id),
        },
        Device::None => DeviceShown {
            state: "unset".to_owned(),
            id: None,
        },
    }
}

/// The nevers an import sealed that the window has not shown yet, by project: an import made as
/// the project opened is told by the window's first read after it, once.
static UNTOLD: std::sync::Mutex<BTreeMap<PathBuf, Vec<String>>> =
    std::sync::Mutex::new(BTreeMap::new());

fn untold() -> std::sync::MutexGuard<'static, BTreeMap<PathBuf, Vec<String>>> {
    UNTOLD
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// **Registers the project at `root` and imports its old nevers, once** (Q320), answering what
/// the import could not do. Run as the project opens, before it is held, so no chat starts or is
/// put back before it (R-M2: until then its answers are in the deny state), and again by the
/// window's read, where it changes nothing ([`answers::import_nevers`] is idempotent).
pub(crate) fn settle_at_open(root: &Path) {
    let _ = settle(root);
}

fn settle(root: &Path) -> Option<String> {
    // First open: registered before anything is sealed, so a process inside is never plane-less.
    let _ = answers::register(root);
    match answers::import_nevers(root) {
        Ok(Import::Imported(done)) => {
            untold()
                .entry(root.to_path_buf())
                .or_default()
                .extend(done.nevers);
            None
        }
        Ok(Import::Nothing | Import::Already | Import::NotKept) => None,
        Err(why) => Some(why.to_string()),
    }
}

/// Everything [`answers_shown`] reads, for the project at `root`, after registering it and
/// importing its old nevers.
fn read(root: &Path) -> AnswersShown {
    let import_failed = settle(root);
    let standing = answers::standing(root);
    let imported = untold().remove(root).unwrap_or_default();
    let old_files = answers::old_files(root)
        .into_iter()
        .filter(|file| answers::NO_LONGER_READ.contains(&file.as_str()))
        .collect();
    AnswersShown {
        state: state_word(&standing.state).to_owned(),
        deny: standing.causes().iter().map(answers::Deny::said).collect(),
        imported,
        old_files,
        import_failed,
        notices: standing.notices.clone(),
        owner_records_lost: standing.owner_records_lost(),
        root_git_unrecorded: answers::root_git_as_recorded(root).is_err(),
        device: device_shown(),
    }
}

/// **Where the open project's sealed answers stand**, registering it and importing its old
/// nevers on the way (once). The window's alone.
#[tauri::command]
#[specta::specta]
pub(crate) async fn answers_shown(
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: PlaneId,
) -> Result<AnswersShown, String> {
    planes.held(&plane)?;
    let root = plane.root().to_path_buf();
    crate::answer("answers_shown", "reading the sealed answers", move || {
        Ok(read(&root))
    })
    .await
}

/// **The person confirms the device id the window showed.** Made here and nowhere else: the
/// press is the person's in their window, never a chat's, so this command is the window's alone
/// (`session_protocol::ui::WINDOW_ONLY`). Refused where the id is not the one shown.
#[tauri::command]
#[specta::specta]
#[allow(
    clippy::disallowed_methods,
    reason = "the window's command layer is the one place that makes the person's press"
)]
pub(crate) async fn confirm_device_id(
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: PlaneId,
    id: String,
) -> Result<DeviceShown, String> {
    planes.held(&plane)?;
    crate::answer("confirm_device_id", "confirming the device id", move || {
        answers::confirm_device(&answers::Press::of_the_persons_press(), &id)?;
        Ok(device_shown())
    })
    .await
}

/// **The person forgets the lost owner records** of the open project (#7748): what they named is
/// no chat's from now on, and the next chat to claim it owns it. The Notice's way out of a record
/// that is missing or was changed, which otherwise keeps purlis from recording any new owner. The
/// press is the person's in their window, so this command is the window's alone
/// (`session_protocol::ui::WINDOW_ONLY`). Answers where the sealed answers stand now.
#[tauri::command]
#[specta::specta]
#[allow(
    clippy::disallowed_methods,
    reason = "the window's command layer is the one place that makes the person's press"
)]
pub(crate) async fn forget_lost_owner_records(
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: PlaneId,
) -> Result<AnswersShown, String> {
    planes.held(&plane)?;
    let root = plane.root().to_path_buf();
    let press = answers::Press::of_the_persons_press();
    crate::answer(
        "forget_lost_owner_records",
        "forgetting the lost owner records",
        move || {
            purlis_core::policy::owner::forget_lost_records(&press, &root).map_err(|why| {
                format!("purlis could not forget the lost owner records, so nothing changed: {why}")
            })?;
            Ok(read(&root))
        },
    )
    .await
}

/// **The person records the `.git` standing at the open project's folder** (#8761): the Notice's
/// way out where the project's committed policy reads strict because that `.git` is not the one
/// purlis recorded (their own `git init` after the project was registered, say). The press is the
/// person's in their window, so this command is the window's alone
/// (`session_protocol::ui::WINDOW_ONLY`). Answers where the sealed answers stand now.
#[tauri::command]
#[specta::specta]
#[allow(
    clippy::disallowed_methods,
    reason = "the window's command layer is the one place that makes the person's press"
)]
pub(crate) async fn record_root_git(
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: PlaneId,
) -> Result<AnswersShown, String> {
    planes.held(&plane)?;
    let root = plane.root().to_path_buf();
    let press = answers::Press::of_the_persons_press();
    crate::answer(
        "record_root_git",
        "recording the project's .git",
        move || {
            answers::record_root_git(&press, &root).map_err(|why| {
                format!("purlis could not record the project's .git, so nothing changed: {why}")
            })?;
            Ok(read(&root))
        },
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_device_is_said_in_one_of_three_words() {
        // Outside the app there is no registry to read: unset, never a guess.
        let shown = device_shown();
        assert!(["confirmed", "unconfirmed", "unset"].contains(&shown.state.as_str()));
        assert_eq!(shown.id.is_some(), shown.state != "unset");
    }

    #[test]
    fn the_presses_on_the_sealed_answers_are_the_windows_alone() {
        // Each is the person's press in their window: a link or a chat that reached one would
        // confirm a device id or free a lost owner's branch for a first claim unseen.
        for command in [
            "confirm_device_id",
            "forget_lost_owner_records",
            "record_root_git",
        ] {
            assert!(
                purlis_session_protocol::ui::WINDOW_ONLY.contains(&command),
                "{command}"
            );
        }
    }

    #[test]
    fn every_state_has_its_own_word() {
        let words = [
            state_word(&State::Fresh),
            state_word(&State::Holds),
            state_word(&State::NoKeyring),
            state_word(&State::Unverifiable),
            state_word(&State::Deny(Vec::new())),
        ];
        let mut unique = words.to_vec();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), words.len());
    }
}
