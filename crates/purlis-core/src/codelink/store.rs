// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The runner's code store** (#9354, ADR 0078 as amended 2026-12-15): one folder in purlis's
//! data home, [`DIR`], that holds what a runner's host keeps of code on its way into a project
//! and is no chat's. Two stores go in it, each written by its host alone:
//!
//! - [`PARTIALS`]: what a send the link ended under brought, kept by its send id so the window
//!   sends only the rest (ADR 0078's resume, D10 of the code-to-runners effort);
//! - [`QUARANTINE`]: one bare repository per forge repository, which a forge fetch writes
//!   before anything of it reaches a project's clone (D6).
//!
//! **No chat reaches it**, reading or writing, under every spelling of the data home, held from
//! before the folder is first made ([`crate::sandbox`]'s data-home stores): a chat that wrote a
//! partial would choose the bytes a project's clone is built from, and one that wrote the
//! quarantine would plant an object or a setting a fetch then runs with. File modes are no guard:
//! the host and its chats are one user (ADR 0078, as amended 2026-10-17). **A fresh runner's
//! proof leaves it out** ([`super::held::PURLIS_KEEPS`]): nothing in it is a task's work, and the
//! window can rebuild every byte of it, so a runner that kept a partial still goes.

use std::path::{Path, PathBuf};

/// The folder under purlis's data home.
pub const DIR: &str = "code-store";

/// The folder in [`DIR`] of what an ended send brought, by its send id.
pub const PARTIALS: &str = "partials";

/// The folder in [`DIR`] of the forge's bare repositories.
pub const QUARANTINE: &str = "quarantine";

/// **The mark of a folder of the store its host made itself** (ADR 0078 as amended 2026-12-15):
/// written in it as it is made, through no link. A folder there without it, a link, or a file in
/// a folder's place, was made by something else, and is cleared before a byte is read or
/// written there.
pub const MADE: &str = ".made-by-its-host";

/// One maker at a time, so two writers of this process never clear each other's new folder.
static MAKING: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// **`store` (one of [`PARTIALS`] and [`QUARANTINE`]) in the code store at `root`, made by its
/// host** (the first writer's rule of ADR 0078 as amended 2026-12-15): `root` and `store` in it
/// are each made with `create_dir`, which follows no link, and marked [`MADE`]; one already there
/// is used only where it is a folder, no link, holding the mark, and is otherwise removed whole
/// and made again. `root`'s own folder, purlis's data home, is made where it is not there.
pub fn made(root: &Path, store: &str) -> std::io::Result<PathBuf> {
    let _making = MAKING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(data) = root.parent() {
        std::fs::create_dir_all(data)?;
    }
    own_folder(root)?;
    let at = root.join(store);
    own_folder(&at)?;
    Ok(at)
}

/// `folder`, made by this host where it is not one it made.
fn own_folder(folder: &Path) -> std::io::Result<()> {
    match std::fs::symlink_metadata(folder) {
        Ok(found) if found.is_dir() && is_marked(folder) => return Ok(()),
        Ok(found) if found.is_dir() => std::fs::remove_dir_all(folder)?,
        Ok(_) => std::fs::remove_file(folder)?,
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => {}
        Err(why) => return Err(why),
    }
    std::fs::create_dir(folder)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700))?;
    }
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(folder.join(MADE))?;
    Ok(())
}

/// Whether `folder` holds the mark as a file of its own, no link.
fn is_marked(folder: &Path) -> bool {
    std::fs::symlink_metadata(folder.join(MADE)).is_ok_and(|mark| mark.is_file())
}

/// **Where the runner's code store is on `machine`**: [`DIR`] in purlis's data home.
pub fn root(machine: &crate::sandbox::Machine) -> Option<PathBuf> {
    crate::sandbox::Homes::charter_data(machine).map(|data| data.join(DIR))
}
