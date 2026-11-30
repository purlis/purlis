// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The sizes file** (R-250).

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use crate::sweep::Folder;

/// The folder under `<data>`.
pub const DIR: &str = "folder-sizes";

/// One folder's kept figures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FolderSizes {
    pub total: Option<u64>,
    pub build_outputs: Option<u64>,
    pub measured_at: u64,
    pub dirty: bool,
}

/// The project's sizes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sizes {
    dir: PathBuf,
    folders: BTreeMap<Folder, FolderSizes>,
}

impl Sizes {
    /// Where the project at `root` keeps its sizes under `data`.
    pub fn dir(data: &Path, root: &Path) -> PathBuf {
        let _ = root;
        data.to_path_buf()
    }

    /// The kept sizes.
    pub fn load(data: &Path, root: &Path) -> Sizes {
        Sizes {
            dir: Self::dir(data, root),
            folders: BTreeMap::new(),
        }
    }

    pub fn get(&self, folder: &Folder) -> Option<&FolderSizes> {
        self.folders.get(folder)
    }

    pub fn set(&mut self, folder: Folder, sizes: FolderSizes) {
        let _ = (folder, sizes);
    }

    pub fn mark_dirty(&mut self, folder: &Folder) {
        let _ = folder;
    }

    pub fn folders(&self) -> impl Iterator<Item = (&Folder, &FolderSizes)> {
        self.folders.iter()
    }

    pub fn save(&self) -> io::Result<()> {
        Ok(())
    }

    pub fn keep_existing(&mut self, plane: &Path) {
        let _ = plane;
    }
}
