// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A branch folder of a project moved** (V2.5, D28.15): a cut made one, or a chat took its
//! claim on one. Whoever holds the project is told which folder, so it can read that folder
//! again: the app hands the project's sweeper a refresh of it, and the Repos view's model
//! follows (R-301, R-046).
//!
//! In-process only. A `purlis` run in another process tells no one here; the app's own cuts and
//! the claims its broker takes are what reach it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use crate::sweep::Folder;

/// Who is told a folder of a project moved.
pub type Told = Arc<dyn Fn(&Folder) + Send + Sync>;

static TOLD: LazyLock<Mutex<HashMap<PathBuf, Told>>> = LazyLock::new(Mutex::default);

/// Names who is told that a folder of the project at `root` moved, or (`None`) that nobody is.
pub fn tell_when_a_folder_moves(root: &Path, told: Option<Told>) {
    let mut held = TOLD.lock().unwrap_or_else(PoisonError::into_inner);
    match told {
        Some(told) => held.insert(root.to_path_buf(), told),
        None => held.remove(root),
    };
}

/// `folder` of the project at `root` moved: whoever is told is, outside the registry's lock.
pub fn moved(root: &Path, folder: &Folder) {
    let told = TOLD
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(root)
        .cloned();
    if let Some(told) = told {
        told(folder);
    }
}
