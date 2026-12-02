// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Each removal has a trash place on its folder's own disk, and a folder holding a mount point
//! is kept** (A3a, #8146, design §3.5): the places tried in order by the rename's own error, the
//! trash folders purlis makes and checks before each use, and the `Mounts` check. Every test here
//! is named for the sweep, so the no-sleep lint reads it (R-606).

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use purlis_core::sweep::trash::{self, Places, Rename};
use purlis_same_user::{HeldDirectory, PrivateDirectory};

mod a_folder_holding_a_mount_point_is_kept_with_its_reason;
mod a_folder_swapped_before_its_move_is_put_back_and_refused;
mod a_trash_folder_is_used_only_when_it_is_plain_and_purlis_s;
mod each_exdev_moves_the_entry_to_the_next_trash_place;
mod no_trash_entry_is_made_under_worktrees;

/// The workspace every test here removes folders of.
pub const WS: &str = "smart-ide";

/// `EXDEV`, "cross-device link": 18 on Linux and on macOS alike.
pub const EXDEV: i32 = 18;

/// A plane with one branch folder, a project state folder, and an app state beside it.
pub struct Laid {
    _dir: tempfile::TempDir,
    pub plane: PathBuf,
    pub state: PathBuf,
    pub project_state: PathBuf,
}

impl Laid {
    /// The places a move of this plane's folders tries.
    pub fn places(&self) -> Places<'_> {
        Places {
            plane: &self.plane,
            state: &self.state,
            project_state: &self.project_state,
        }
    }

    /// The branch folder `piece` of `repo`, made with one file in it.
    pub fn folder(&self, repo: &str, piece: &str) -> PathBuf {
        let folder = self
            .plane
            .join("workspaces")
            .join(WS)
            .join(".worktrees")
            .join(repo)
            .join(piece);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("notes.md"), format!("{piece}\n")).unwrap();
        folder
    }
}

/// A plane laid out as purlis lays one out, its paths as the kernel names them.
pub fn laid() -> Laid {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().canonicalize().unwrap();
    let plane = base.join("plane");
    std::fs::create_dir_all(plane.join("workspaces").join(WS)).unwrap();
    let project_state = plane.join(".purlis");
    std::fs::create_dir_all(&project_state).unwrap();
    let state = base.join("data/app-state/key");
    PrivateDirectory::open(&state).unwrap();
    Laid {
        _dir: dir,
        plane,
        state,
        project_state,
    }
}

/// **A rename that answers `EXDEV` its first `exdev` times**, then renames on the disk; every
/// place it was asked to rename into is kept.
#[derive(Debug, Default)]
pub struct Exdev {
    left: Mutex<usize>,
    asked: Mutex<Vec<PathBuf>>,
}

impl Exdev {
    pub fn times(exdev: usize) -> Self {
        Self {
            left: Mutex::new(exdev),
            asked: Mutex::default(),
        }
    }

    /// Each place a rename was asked into, as `<trash>/<mark>/<piece>`.
    pub fn asked(&self) -> Vec<PathBuf> {
        self.asked.lock().unwrap().clone()
    }
}

impl Rename for Exdev {
    fn rename(
        &self,
        from: &HeldDirectory,
        name: &str,
        into: &PrivateDirectory,
        to: &str,
    ) -> io::Result<()> {
        self.asked.lock().unwrap().push(into.path().join(to));
        {
            let mut left = self.left.lock().unwrap();
            if *left > 0 {
                *left -= 1;
                return Err(io::Error::from_raw_os_error(EXDEV));
            }
        }
        trash::OnDisk.rename(from, name, into, to)
    }
}

/// The names in `dir`, sorted; none where it is not there.
pub fn names(dir: &Path) -> Vec<String> {
    let Ok(read) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = read
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// The names of `<trash>`'s mark folders: the trash's names without the index mark.
pub fn marks_in(trash: &Path) -> Vec<String> {
    names(trash)
        .into_iter()
        .filter(|name| name != trash::NEVER_INDEX)
        .collect()
}

/// A mark's id.
pub fn mark(n: u64) -> ulid::Ulid {
    ulid::Ulid::from_parts(1_764_000_000_000 + n, u128::from(n))
}
