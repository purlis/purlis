// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Step 9's judge reads a two-digest manifest, and nothing uncommitted, ignored or of the
//! folder's own state is ever removed** (A3b.1, #8157, design §3.4): the manifest walk (R-100,
//! R-109), where its tree is kept (R-110), a cross-device rename (R-112), the places a mark
//! names (R-104), steps 7 to 9 and their judge (R-114, R-115, R-510), and no forced removal
//! (R-577). Real git, on a plane with one clone. Every test here is named for the sweep, so the
//! no-sleep lint reads it (R-606): what arrives in a folder arrives at a fixed step, and a git
//! lock's age is read against the run's own time.

use std::path::{Path, PathBuf};

use purlis_core::sweep::{self, Folder, Memory, StepKind};

use super::super::support::{self, Fixture};

mod a_change_found_at_steps_seven_to_nine_releases_the_mark;
mod a_cross_device_rename_maps_to_the_next_place;
mod a_git_lock_keeps_the_folder_by_its_age;
mod a_mark_s_entry_resolves_after_the_data_home_moves;
mod comparing_a_folder_with_its_manifest_starts_no_git;
mod every_mark_keeps_its_manifest_in_the_state_trash;
mod no_removal_path_is_forced;
mod nothing_uncommitted_ignored_or_own_state_is_removed;
mod the_manifest_sees_a_touched_file_and_not_git_status;

/// A plane whose clone ignores `.secret`, `__pycache__/` and `target/`, as a repo's own
/// `.gitignore` would, with folder `name` cut from it: finished, on its base.
pub fn plane_and_folder(name: &str) -> (Fixture, PathBuf) {
    let f = support::plane_with_clone("api");
    std::fs::write(
        f.clone.join(".gitignore"),
        ".secret\n__pycache__/\ntarget/\n",
    )
    .unwrap();
    support::git(&f.clone, &["add", ".gitignore"]);
    support::git(&f.clone, &["commit", "-q", "-m", "ignore"]);
    let folder = super::cut(&f.plane, &f.ws, &f.repo, name);
    (f, folder)
}

/// `f`'s folder `piece`, as the sweep names it.
pub fn folder(f: &Fixture, piece: &str) -> Folder {
    Folder {
        ws: f.ws.clone(),
        repo: f.repo.clone(),
        piece: piece.to_owned(),
    }
}

/// The git record of `f`'s folder `piece`: `<clone>/.git/worktrees/<piece>`.
pub fn record_of(f: &Fixture, piece: &str) -> PathBuf {
    f.clone.join(".git").join("worktrees").join(piece)
}

/// The kinds of the steps `records` holds of the marks of `piece`, in order.
pub fn kinds_of(records: &Memory, piece: &str) -> Vec<StepKind> {
    records
        .steps()
        .iter()
        .filter(|(mark, _)| mark.folder.piece == piece)
        .map(|(_, step)| step.kind())
        .collect()
}

/// Whether git's registration of `f`'s folder `piece` is locked for a reason of purlis's own.
pub fn locked_by_purlis(f: &Fixture, piece: &str) -> bool {
    purlis_core::worktree::list(&f.plane, &f.ws, &f.repo)
        .unwrap()
        .into_iter()
        .find(|p| p.piece == piece)
        .and_then(|p| p.locked)
        .is_some_and(|reason| sweep::purlis_locked(&reason).is_some())
}

/// Every path below `root`, links not followed, relative to it.
pub fn every_path(root: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut waiting = vec![root.to_path_buf()];
    while let Some(dir) = waiting.pop() {
        let Ok(names) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in names.flatten() {
            let path = entry.path();
            found.push(path.strip_prefix(root).unwrap().display().to_string());
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                waiting.push(path);
            }
        }
    }
    found.sort();
    found
}
