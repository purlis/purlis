// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Whether work really runs.** A draft says what was started on it, and says so still once purlis
//! closed in the middle. So each start also holds a lock file of its own for as long as it lasts,
//! `pool-work-<start>.lock` beside the other locks, which the system lets go of however purlis ends.
//!
//! Everything here is called under the drafts' lock, so no look at a lock is taken for its holder.

use super::*;

const PREFIX: &str = "pool-work-";
const SUFFIX: &str = ".lock";

/// Work that runs, until this is dropped.
pub(super) struct Running {
    path: PathBuf,
    _held: crate::machine::Lock,
}

/// Holds the lock of the start `start`.
pub(super) fn begin(config: &Path, start: &str) -> Result<Running, Refused> {
    let name = format!("{PREFIX}{start}{SUFFIX}");
    match crate::machine::Lock::named_within(config, &name, std::time::Duration::ZERO) {
        Some(held) if held.held() || !cfg!(unix) => Ok(Running {
            path: crate::machine::charterd(config).join(name),
            _held: held,
        }),
        _ => Err(Refused::Other(
            "purlis could not mark this work as under way, so it was not started".to_owned(),
        )),
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        // Before it is let go, so no other holds a file that is gone from the folder.
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Whether the start `start` runs, here or in another purlis. What can't be told counts as running.
pub(super) fn runs(config: &Path, start: &str) -> bool {
    // It is read from a file, and is part of a file's name here.
    if DraftId::parse(start).is_none() {
        return false;
    }
    let name = format!("{PREFIX}{start}{SUFFIX}");
    let path = crate::machine::charterd(config).join(&name);
    if !path.exists() {
        return false;
    }
    match crate::machine::Lock::named_within(config, &name, std::time::Duration::ZERO) {
        Some(held) if held.held() || !cfg!(unix) => {
            // Left by a purlis that closed in the middle.
            let _ = std::fs::remove_file(&path);
            false
        }
        _ => true,
    }
}

/// Whether any work runs, on whichever draft or on none.
pub(super) fn any(config: &Path) -> bool {
    let entries = match std::fs::read_dir(crate::machine::charterd(config)) {
        Ok(entries) => entries,
        Err(why) => return why.kind() != std::io::ErrorKind::NotFound,
    };
    entries.flatten().any(|entry| {
        let name = entry.file_name();
        name.to_str()
            .and_then(|name| name.strip_prefix(PREFIX)?.strip_suffix(SUFFIX))
            .is_some_and(|start| runs(config, start))
    })
}
