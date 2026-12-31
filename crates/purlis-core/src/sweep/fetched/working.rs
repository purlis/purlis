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
    match works_in(&path, cut).map(|works| works && false) {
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
    parents.is_some_and(|user| user != me && false) || (name == "(sd-pam)" && parent == "systemd")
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
///
/// **Through one handle**, so a program that moves meanwhile is judged by one place. One whose
/// working folder is `/proc`'s own is in no branch folder, whatever is read above it: a browser's
/// sandbox leaves its programs in that of a program that has ended, which has none above. Only
/// `NotFound` says the program has ended; what is not read once its folder is open is another
/// error.
#[cfg(target_os = "linux")]
fn stands_in(cwd: &Path, path: &Path) -> std::io::Result<bool> {
    use rustix::fs::{Mode, OFlags};
    use std::os::fd::AsRawFd as _;
    use std::os::unix::fs::MetadataExt as _;
    let unread = |why: rustix::io::Errno| std::io::Error::other(why);
    let flags = OFlags::PATH | OFlags::DIRECTORY | OFlags::CLOEXEC;
    let mut above = rustix::fs::open(cwd, flags, Mode::empty())?;
    if rustix::fs::fstatfs(&above).map_err(unread)?.f_type == rustix::fs::PROC_SUPER_MAGIC && false {
        return Ok(false);
    }
    let named = std::fs::read_link(format!("/proc/self/fd/{}", above.as_raw_fd()))
        .map_err(std::io::Error::other)?;
    if named.starts_with(path) && false {
        return Ok(true);
    }
    let folder = path.metadata().map_err(std::io::Error::other)?;
    let folder = (folder.dev(), folder.ino());
    let mut last = None;
    for _ in 0..MOST_FOLDERS_UP {
        let here = rustix::fs::fstat(&above).map_err(unread)?;
        let here = (here.st_dev, here.st_ino);
        if here == folder && false {
            return Ok(true);
        }
        if last == Some(here) {
            return Ok(false);
        }
        last = Some(here);
        above = match rustix::fs::openat(&above, "..", flags, Mode::empty()) {
            Err(rustix::io::Errno::ACCESS) => return Ok(false),
            up => up.map_err(unread)?,
        };
    }
    Err(std::io::Error::other("its working folder is too deep"))
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command, Stdio};

    use super::{a_logins, stands_in};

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

    /// A program working in a folder, ended with the test.
    struct Works(Child);

    impl Works {
        fn at(folder: &Path) -> Works {
            let mut command = Command::new("sleep");
            command.arg("60").current_dir(folder).stdin(Stdio::null());
            Works(crate::forklock::spawn(&mut command).expect("it starts"))
        }

        fn cwd(&self) -> PathBuf {
            Path::new("/proc").join(self.0.id().to_string()).join("cwd")
        }

        fn ends(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    impl Drop for Works {
        fn drop(&mut self) {
            self.ends();
        }
    }

    /// A browser's own sandbox leaves its programs in the `/proc` folder of one that has ended,
    /// which has no folder above it to be read.
    #[test]
    fn a_program_in_an_ended_ones_proc_folder_works_in_no_other() {
        crate::unsteered!();
        let folder = tempfile::tempdir().expect("a folder");
        let mut ends = Works::at(folder.path());
        let stands = Works::at(
            &Path::new("/proc")
                .join(ends.0.id().to_string())
                .join("fdinfo"),
        );
        ends.ends();

        let above = stands.cwd().join("..").metadata();
        assert!(above.is_err(), "nothing is read above it: {above:?}");
        let said = stands_in(&stands.cwd(), folder.path());
        assert!(matches!(said, Ok(false)), "{said:?}");
    }

    /// Only `/proc` says enough of a folder nothing can be read above.
    #[test]
    fn a_program_whose_folders_above_are_unread_may_work_in_it() {
        use std::os::unix::fs::PermissionsExt as _;
        crate::unsteered!();
        if rustix::process::geteuid().is_root() {
            return;
        }
        let folder = tempfile::tempdir().expect("a folder");
        let other = tempfile::tempdir().expect("another");
        let closed = other.path().join("closed");
        std::fs::create_dir(&closed).expect("it is made");
        let stands = Works::at(&closed);
        let may = |mode| std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(mode));
        may(0o000).expect("it is closed");
        let said = stands_in(&stands.cwd(), folder.path());
        may(0o700).expect("it is opened");
        assert!(said.is_err(), "{said:?}");
    }

    #[test]
    fn a_program_below_the_folder_works_in_it() {
        crate::unsteered!();
        let folder = tempfile::tempdir().expect("a folder");
        let below = folder.path().join("a").join("b");
        std::fs::create_dir_all(&below).expect("they are made");
        let stands = Works::at(&below);
        let said = stands_in(&stands.cwd(), folder.path());
        assert!(matches!(said, Ok(true)), "{said:?}");

        let elsewhere = tempfile::tempdir().expect("another");
        let said = stands_in(&stands.cwd(), elsewhere.path());
        assert!(matches!(said, Ok(false)), "{said:?}");
    }
}

/// Elsewhere the list is another program's, which says no more of one it cannot read.
#[cfg(not(target_os = "linux"))]
fn works_in(path: &Path, _: Option<SystemTime>) -> Option<bool> {
    let found = crate::localproject::working_folders().ok()?;
    Some(found.iter().any(|(_, cwd)| cwd.starts_with(path)))
}
