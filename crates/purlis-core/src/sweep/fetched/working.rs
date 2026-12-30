// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Whether a program works in a folder** (#10328): one its ended chat left behind, a server or a
//! watcher, may still write there, and no list of a host's names it. Read from the system's own
//! list of processes: one of this user's whose working folder is in it.
//!
//! **One whose working folder cannot be read counts**, where it could be a chat's of this folder:
//! this user's, and not begun before the folder was cut. What cannot be told of it counts too.
//! Two that every login over SSH has are no chat's, and hide theirs: the server's own process for
//! it, which another user's started, and the one systemd keeps beside a user's services.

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
                doubted |= !before && !of_a_login(&entry.path()) && entry.path().exists();
            }
        }
    }
    (!doubted).then_some(false)
}

/// Whether the process `at` lists is one a login made, and no chat could have: its parent is
/// another user's, and not the first process, which takes in whoever lost theirs; or it is
/// systemd's own `(sd-pam)`. Anything not read is `false`.
#[cfg(target_os = "linux")]
fn of_a_login(at: &Path) -> bool {
    let Some(parent) = std::fs::read_to_string(at.join("stat"))
        .ok()
        .and_then(|stat| purlis_same_user::stat_parent(&stat))
        .filter(|parent| *parent > 1)
        .map(|parent| Path::new("/proc").join(parent.to_string()))
    else {
        return false;
    };
    let name = |at: &Path| std::fs::read_to_string(at.join("comm")).unwrap_or_default();
    a_logins(
        name(at).trim_end(),
        (user_of(&parent), name(&parent).trim_end()),
        rustix::process::getuid().as_raw(),
    )
}

/// [`of_a_login`], from the name of the process and its parent's user and name, for the user `me`.
#[cfg(target_os = "linux")]
fn a_logins(name: &str, (parents, parent): (Option<u32>, &str), me: u32) -> bool {
    parents.is_some_and(|user| user != me) || (name == "(sd-pam)" && parent == "systemd")
}

/// The user the process `at` lists runs as, by its status.
#[cfg(target_os = "linux")]
fn user_of(at: &Path) -> Option<u32> {
    std::fs::read_to_string(at.join("status"))
        .ok()?
        .lines()
        .find_map(|line| line.strip_prefix("Uid:"))
        .and_then(|users| users.split_whitespace().next())
        .and_then(|user| user.parse().ok())
}

/// Whether the process `at` lists is this user's, by its status and not by who owns its entry,
/// which is the system for one that hides itself. One that does not say is.
#[cfg(target_os = "linux")]
fn this_users(at: &Path) -> bool {
    match user_of(at) {
        Some(user) => user == rustix::process::getuid().as_raw(),
        None => at.exists(),
    }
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

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::a_logins;

    /// Every login over SSH has one that hides its working folder, and would keep each folder.
    #[test]
    fn a_logins_own_process_is_no_chats() {
        crate::unsteered!();
        assert!(a_logins("sshd", (Some(0), "sshd"), 1000));
        assert!(a_logins("(sd-pam)", (Some(1000), "systemd"), 1000));

        assert!(!a_logins("ssh-agent", (Some(1000), "bash"), 1000));
        assert!(!a_logins("(sd-pam)", (Some(1000), "bash"), 1000));
        assert!(!a_logins("server", (None, ""), 1000), "its parent hides");
    }
}

/// Elsewhere the list is another program's, which says no more of one it cannot read.
#[cfg(not(target_os = "linux"))]
fn works_in(path: &Path, _: Option<SystemTime>) -> Option<bool> {
    let found = crate::localproject::working_folders().ok()?;
    Some(found.iter().any(|(_, cwd)| cwd.starts_with(path)))
}
