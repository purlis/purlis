// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The sizes file** (R-250, D5.15, D5.6, C27): each branch folder's last figures, in memory
//! and at `<data>/folder-sizes/<project key>/sizes.json`, read at start so the view has figures
//! before any `du`.
//!
//! - **Machine tier, device-bound, rebuildable** (`docs/plane-format.md`): losing it costs one
//!   measure of each folder.
//! - **The project's key digests its canonical path** ([`crate::sandbox::Homes::project_key`]),
//!   so a moved project starts with none.
//! - **Never keyed by mtime**: a deeper file's growth leaves a folder's mtime as it was. A folder
//!   is measured again when it is marked dirty ([`Sizes::mark_dirty`]), and the file has no mtime.
//! - **The user's alone**: the folder `0700` and the file `0600`, written through
//!   `purlis-same-user`'s checked directory and read only when it is this user's and nobody
//!   else's, and at most 4 MiB. A file that cannot be read so is read as none, and the log says
//!   so: it is rebuilt.
//! - **Bounded**: [`Sizes::keep_existing`] drops the entry of every folder no longer there.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::sweep::Folder;

/// The folder under `<data>`.
pub const DIR: &str = "folder-sizes";

/// The file in a project's folder.
pub const FILE: &str = "sizes.json";

/// The file's version.
const V: u32 = 1;

/// **One folder's kept figures**, in bytes. `None` is a size not measured yet, never 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FolderSizes {
    /// The whole folder.
    pub total: Option<u64>,
    /// Its build outputs purlis may clear ([`super::Measured::can_go_kb`]): what "can go" and
    /// the model's `Size::Known` read, so `.claude/.cc-writes` is never in it.
    pub build_outputs: Option<u64>,
    /// When it was measured, in ms since the epoch on the injected clock.
    pub measured_at: u64,
    /// Whether something moved in it since, so it is due to be measured again.
    pub dirty: bool,
}

/// One line of the file: a folder and its figures.
#[derive(Debug, Serialize, Deserialize)]
struct Entry {
    #[serde(flatten)]
    folder: Folder,
    #[serde(flatten)]
    sizes: FolderSizes,
    /// Each build output's own bytes, by its path in the folder: absent in a file written before
    /// a clearing read them (#8206), and measured again with the folder.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    outputs: BTreeMap<String, u64>,
}

/// The file as it is stored.
#[derive(Debug, Serialize, Deserialize)]
struct Stored {
    v: u32,
    folders: Vec<Entry>,
}

/// **A project's kept sizes**, by folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sizes {
    dir: PathBuf,
    folders: BTreeMap<Folder, FolderSizes>,
    /// Each measured build output's bytes, by its folder and its path in it.
    outputs: BTreeMap<Folder, BTreeMap<String, u64>>,
}

impl Sizes {
    /// Where the project at `root` keeps its sizes under the data home `data`.
    pub fn dir(data: &Path, root: &Path) -> PathBuf {
        data.join(DIR)
            .join(crate::sandbox::Homes::project_key(root))
    }

    /// **The kept sizes of the project at `root`**: none where there is no file, or one that is
    /// not this user's alone or does not read, since they are rebuilt by measuring.
    pub fn load(data: &Path, root: &Path) -> Sizes {
        let dir = Self::dir(data, root);
        let mut sizes = Sizes {
            dir,
            ..Sizes::none()
        };
        for entry in read(&sizes.dir.join(FILE))
            .map(|file| file.folders)
            .unwrap_or_default()
        {
            sizes.set_outputs(&entry.folder, entry.outputs);
            sizes.set(entry.folder, entry.sizes);
        }
        sizes
    }

    /// **Sizes kept in memory alone**, for a worker that keeps no file: [`Sizes::save`] is
    /// never asked of it.
    pub fn none() -> Sizes {
        Sizes {
            dir: PathBuf::new(),
            folders: BTreeMap::new(),
            outputs: BTreeMap::new(),
        }
    }

    /// **What the build output at `path` in `folder` held when it was last measured**, in bytes:
    /// what a clearing says it freed (#8206, C56). `None` where it was not measured.
    pub fn output(&self, folder: &Folder, path: &str) -> Option<u64> {
        self.outputs.get(folder)?.get(path).copied()
    }

    /// Keeps `outputs`, each measured build output's bytes by its path in `folder`, as its own.
    pub fn set_outputs(&mut self, folder: &Folder, outputs: BTreeMap<String, u64>) {
        if outputs.is_empty() {
            self.outputs.remove(folder);
        } else {
            self.outputs.insert(folder.clone(), outputs);
        }
    }

    /// `folder`'s figures, where it has been measured.
    pub fn get(&self, folder: &Folder) -> Option<&FolderSizes> {
        self.folders.get(folder)
    }

    /// Keeps `sizes` as `folder`'s.
    pub fn set(&mut self, folder: Folder, sizes: FolderSizes) {
        self.folders.insert(folder, sizes);
    }

    /// Forgets `folder`'s figures: it is gone.
    pub fn forget(&mut self, folder: &Folder) {
        self.folders.remove(folder);
        self.outputs.remove(folder);
    }

    /// Marks `folder` as due to be measured again, keeping its figures until it is.
    pub fn mark_dirty(&mut self, folder: &Folder) {
        if let Some(sizes) = self.folders.get_mut(folder) {
            sizes.dirty = true;
        }
    }

    /// Every folder's figures, in the folders' order.
    pub fn folders(&self) -> impl Iterator<Item = (&Folder, &FolderSizes)> {
        self.folders.iter()
    }

    /// **The retention rule**: drops each folder whose branch folder in `plane` is no longer
    /// there, or that names no folder purlis could hold. One that could not be looked at (a
    /// folder that cannot be read) is kept: only "not there" drops an entry.
    pub fn keep_existing(&mut self, plane: &Path) {
        self.folders.retain(|folder, _| {
            let Ok(path) =
                crate::worktree::path_for(plane, &folder.ws, &folder.repo, &folder.piece)
            else {
                return false;
            };
            !matches!(path.symlink_metadata(), Err(why) if why.kind() == io::ErrorKind::NotFound)
        });
        self.outputs
            .retain(|folder, _| self.folders.contains_key(folder));
    }

    /// Writes the figures to the file, replacing it whole.
    pub fn save(&self) -> io::Result<()> {
        let file = Stored {
            v: V,
            folders: self
                .folders
                .iter()
                .map(|(folder, sizes)| Entry {
                    folder: folder.clone(),
                    sizes: *sizes,
                    outputs: self.outputs.get(folder).cloned().unwrap_or_default(),
                })
                .collect(),
        };
        let bytes = serde_json::to_vec(&file).map_err(io::Error::other)?;
        // Never one it would refuse to read back (D28.13): it is rebuilt by measuring instead.
        if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > AT_MOST {
            return Err(io::Error::other(format!(
                "the folder sizes are {} bytes, past the {AT_MOST} a start reads",
                bytes.len()
            )));
        }
        write(&self.dir, &bytes)
    }
}

/// The most the file is read to: one folder's entry is about 160 bytes, so some 25,000 folders.
/// `read_private_file`'s 64 KiB is a credential's, which a project of 400 folders passes.
const AT_MOST: u64 = 4 * 1024 * 1024;

/// The kept file, or none, said in the log where one was there and could not be read, since
/// every figure in it is then measured again.
#[cfg(unix)]
fn read(path: &Path) -> Option<Stored> {
    let text = match purlis_same_user::read_private_file_at_most(path, AT_MOST) {
        Ok(text) => text,
        Err(why) if why.kind() == io::ErrorKind::NotFound => return None,
        Err(why) => {
            tracing::warn!(path = %path.display(), %why, "the kept folder sizes were not read: every folder is measured again");
            return None;
        }
    };
    match serde_json::from_str::<Stored>(&text) {
        Ok(file) if file.v == V => Some(file),
        Ok(file) => {
            tracing::warn!(path = %path.display(), v = file.v, "the kept folder sizes are of another version: every folder is measured again");
            None
        }
        Err(why) => {
            tracing::warn!(path = %path.display(), %why, "the kept folder sizes do not read: every folder is measured again");
            None
        }
    }
}

#[cfg(unix)]
fn write(dir: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(data) = dir.parent() {
        purlis_same_user::private_directory(data)?;
    }
    purlis_same_user::PrivateDirectory::open(dir)?.replace_file(FILE, bytes)
}

/// Not kept on Windows before G1: every start measures again.
#[cfg(not(unix))]
fn read(_: &Path) -> Option<Stored> {
    None
}

#[cfg(not(unix))]
fn write(_: &Path, _: &[u8]) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "the sizes file is not kept on Windows yet",
    ))
}
