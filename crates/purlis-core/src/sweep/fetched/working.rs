// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Whether a program works in a folder** (#10328): one its ended chat left behind, a server or a
//! watcher, may still write there, and no list of a host's names it. Read from the system's own
//! list of processes: one of this user's whose working folder is in it.
//!
//! **One whose working folder cannot be read counts**, where it could be a chat's of this folder:
//! this user's, and not begun before the folder was cut. What cannot be told of it counts too.

use std::path::Path;
use std::time::SystemTime;

use crate::finished::NotFinished;

use super::said;

/// `Err` where a program works in the folder at `path`, cut at `cut`, or may.
pub(super) fn nobody_works_in(path: &Path, cut: Option<SystemTime>) -> Result<(), NotFinished> {
    let unread = || said("purlis could not tell whether a program still runs in it");
    let path = path.canonicalize().map_err(|_| unread())?;
    match works_in(&path, cut) {
        Some(false) => Ok(()),
        Some(true) => Err(said("a program still runs in it")),
        None => Err(unread()),
    }
}

/// How far a process's start may be read from when it was: the boot's time is whole seconds.
#[cfg(target_os = "linux")]
const SLACK: std::time::Duration = std::time::Duration::from_secs(2);

/// How many folders up a working folder is looked for in this one.
#[cfg(target_os = "linux")]
const MOST_FOLDERS_UP: usize = 64;

/// Whether a program works in `path`: `None` where one may.
#[cfg(target_os = "linux")]
fn works_in(path: &Path, cut: Option<SystemTime>) -> Option<bool> {
    let me = std::process::id();
    // A list that does not show this process shows nothing to go by.
    std::fs::read_link(format!("/proc/{me}/cwd")).ok()?;
    let mut doubted = false;
    for entry in std::fs::read_dir("/proc").ok()? {
        let entry = entry.ok()?;
        let Some(pid) = entry
            .file_name()
            .to_str()
            .and_then(|name| name.parse::<u32>().ok())
            .filter(|pid| *pid != me)
        else {
            continue;
        };
        if !this_users(&entry.path()) {
            continue;
        }
        match stands_in(&entry.path().join("cwd"), path) {
            Ok(true) => return Some(true),
            Ok(false) => {}
            // It has ended, or is only waiting to be collected.
            Err(why) if why.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => {
                let before = cut
                    .zip(purlis_same_user::Parents::started_at(pid))
                    .is_some_and(|(cut, began)| {
                        began.checked_add(SLACK).is_some_and(|began| began < cut)
                    });
                doubted |= !before && entry.path().exists();
            }
        }
    }
    (!doubted).then_some(false)
}

/// Whether the process `at` lists is this user's, by its status and not by who owns its entry,
/// which is the system for one that hides itself. One that does not say is.
#[cfg(target_os = "linux")]
fn this_users(at: &Path) -> bool {
    let Ok(status) = std::fs::read_to_string(at.join("status")) else {
        return at.exists();
    };
    let user = status
        .lines()
        .find_map(|line| line.strip_prefix("Uid:"))
        .and_then(|users| users.split_whitespace().next())
        .and_then(|user| user.parse::<u32>().ok());
    user.is_none_or(|user| user == rustix::process::getuid().as_raw())
}

/// Whether the working folder `cwd` links to is `path` or in it. By its name, and by the folders
/// above it too: a program in a namespace of its own may know the folder by another name.
#[cfg(target_os = "linux")]
fn stands_in(cwd: &Path, path: &Path) -> std::io::Result<bool> {
    use std::os::unix::fs::MetadataExt as _;
    let same = |meta: &std::fs::Metadata| (meta.dev(), meta.ino());
    if std::fs::read_link(cwd)?.starts_with(path) {
        return Ok(true);
    }
    let folder = same(&path.metadata()?);
    let mut above = cwd.to_path_buf();
    let mut last = None;
    for _ in 0..MOST_FOLDERS_UP {
        let here = same(&above.metadata()?);
        if here == folder {
            return Ok(true);
        }
        if last == Some(here) {
            return Ok(false);
        }
        last = Some(here);
        above.push("..");
    }
    Err(std::io::Error::other("its working folder is too deep"))
}

/// Elsewhere the list is another program's, which says no more of one it cannot read.
#[cfg(not(target_os = "linux"))]
fn works_in(path: &Path, _: Option<SystemTime>) -> Option<bool> {
    let found = crate::localproject::working_folders().ok()?;
    Some(found.iter().any(|(_, cwd)| cwd.starts_with(path)))
}
