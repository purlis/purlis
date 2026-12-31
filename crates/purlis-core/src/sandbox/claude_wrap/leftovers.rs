// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What a chat that ended left of a renewal in a wrapped Claude Code's config folder** (#10438):
//! a lock that keeps every later chat on the profile from renewing, and a renewed sign-in that
//! never took the old one's place.
//!
//! What is taken out is first moved, in one step, to a name of purlis's own that no wrapped chat
//! may write ([`ASIDE`]), and removed there. So the lock's place is free even where what was in it
//! cannot be removed, and no running chat changes it while it goes. One that stays is tried again
//! as the next chat starts.

use std::fs::Metadata;
use std::io;
use std::path::Path;
use std::time::{Duration, SystemTime};

/// How a name purlis moves a leftover to begins.
const ASIDE: &str = ".purlis-set-aside-";

/// How far ahead of this clock a lock's time may be, for a clock set back a little.
const LOCK_AHEAD: Duration = Duration::from_secs(60);

/// How long a passing file of a renewal is let be as a chat starts: another chat may be renewing,
/// and has one for a moment.
const PASSING: Duration = Duration::from_secs(600);

/// How the names Claude Code gives what a renewal makes in passing begin: the renewed sign-in, the
/// file that says whose the lock is, and a lock it could not clear.
const PASSING_NAMES: [&str; 3] = [
    ".credentials.json.tmp.",
    ".oauth_refresh.lock.owner.tmp.",
    ".oauth_refresh.lock.set-aside-",
];

/// **Takes out of the config folder `home` a renewal's lock that no renewal made** (#10438), which
/// would keep every chat on the profile from renewing its sign-in for as long as it is there. A
/// chat may make the locks, so it may leave one that Claude Code can neither take nor clear: a
/// file, a folder with something in it, or one of a time yet to come. A lock as Claude Code makes
/// it, an empty folder of now or before, is left alone: a chat may be renewing under it, and Claude
/// Code clears an old one itself.
pub fn no_planted_locks(home: &Path) {
    for name in [".oauth_refresh.lock", ".storage-write.lock"] {
        let lock = home.join(name);
        let Ok(found) = std::fs::symlink_metadata(&lock) else {
            continue;
        };
        let to_come = found.modified().is_ok_and(|made| {
            made.duration_since(SystemTime::now())
                .is_ok_and(|ahead| ahead > LOCK_AHEAD)
        });
        if !found.is_dir() || to_come || holds_something(&lock) {
            taken_out(home, name, &found);
        }
    }
    // The file that says whose the lock is, which a folder of its name would keep from its place.
    let owner = ".oauth_refresh.lock.owner";
    if let Ok(found) = std::fs::symlink_metadata(home.join(owner))
        && !found.is_file()
    {
        taken_out(home, owner, &found);
    }
}

/// Whether the folder `lock` holds something, or keeps purlis from seeing whether it does, as no
/// renewal's own does. One let go of since it was found holds nothing.
pub(super) fn holds_something(lock: &Path) -> bool {
    match std::fs::read_dir(lock) {
        Ok(mut held) => held.next().is_some(),
        Err(why) => why.kind() != io::ErrorKind::NotFound,
    }
}

/// **Takes out what renewals of ended chats left in passing in `home`**, as a chat starts: a
/// renewed sign-in that never took its place is a sign-in too. One a renewal may have made just now
/// is left.
pub fn no_leftovers(home: &Path) {
    leftovers_of(home, Some(PASSING));
}

/// **[`no_leftovers`], whatever its age**: the profile was signed out, so none is to stay.
pub fn no_sign_in_left_over(home: &Path) {
    leftovers_of(home, None);
}

fn leftovers_of(home: &Path, let_be: Option<Duration>) {
    let Ok(held) = std::fs::read_dir(home) else {
        return;
    };
    for entry in held.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        if name.starts_with(ASIDE) {
            said_where_it_stays(&home.join(name));
            continue;
        }
        if !PASSING_NAMES.iter().any(|begins| name.starts_with(begins)) {
            continue;
        }
        let Ok(found) = std::fs::symlink_metadata(home.join(name)) else {
            continue;
        };
        // One of a time yet to come is no renewal's of just now.
        let of_just_now = let_be.is_some_and(|let_be| {
            found
                .modified()
                .is_ok_and(|made| match SystemTime::now().duration_since(made) {
                    Ok(ago) => ago < let_be,
                    Err(ahead) => ahead.duration() <= LOCK_AHEAD,
                })
        });
        if !of_just_now {
            taken_out(home, name, &found);
        }
    }
}

/// Takes `name`, found as `found`, out of `home`, with what is below it, following no link. What
/// took its place since is left there: a chat may be renewing under it.
pub(super) fn taken_out(home: &Path, name: &str, found: &Metadata) {
    let place = home.join(name);
    let aside = home.join(format!("{ASIDE}{}", ulid::Ulid::generate()));
    if !is_still(&place, found) {
        return;
    }
    if let Err(why) = std::fs::rename(&place, &aside) {
        if why.kind() != io::ErrorKind::NotFound {
            tracing::warn!(
                "purlis: {} stays, and may keep Claude Code from renewing its sign-in: {why}",
                place.display()
            );
        }
        return;
    }
    if !is_still(&aside, found) {
        // Taken in the moment between the look and the move: it goes back to whoever made it.
        let _ = std::fs::rename(&aside, &place);
        return;
    }
    said_where_it_stays(&aside);
}

/// Whether `path` is what was found as `found`. The time is compared too, since a file system may
/// give a new folder the number of one just removed.
fn is_still(path: &Path, found: &Metadata) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|now| {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if (now.dev(), now.ino()) != (found.dev(), found.ino()) {
                return false;
            }
        }
        now.file_type() == found.file_type() && now.modified().ok() == found.modified().ok()
    })
}

/// Removes `aside`, and says so where it cannot.
fn said_where_it_stays(aside: &Path) {
    if let Err(why) = removed(aside)
        && why.kind() != io::ErrorKind::NotFound
    {
        tracing::warn!(
            "purlis: {} could not be removed. No chat is kept from anything by it: {why}",
            aside.display()
        );
    }
}

/// Removes `path` with what is below it, whatever modes its folders were given.
fn removed(path: &Path) -> io::Result<()> {
    if !std::fs::symlink_metadata(path)?.is_dir() {
        return std::fs::remove_file(path);
    }
    let mut folders = vec![path.to_path_buf()];
    while let Some(folder) = folders.pop() {
        opened_to_its_owner(&folder)?;
        for entry in std::fs::read_dir(&folder)? {
            let entry = entry?;
            // Not through a link: this is the entry's own kind.
            if entry.file_type()?.is_dir() {
                folders.push(entry.path());
            }
        }
    }
    std::fs::remove_dir_all(path)
}

/// Gives `folder`'s owner all of it back, through a handle on the folder itself and never a link.
#[cfg(unix)]
fn opened_to_its_owner(folder: &Path) -> io::Result<()> {
    use rustix::fs::{Mode, OFlags};
    let flags = OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    match rustix::fs::open(folder, flags | OFlags::RDONLY, Mode::empty()) {
        Ok(held) => Ok(rustix::fs::fchmod(&held, Mode::RWXU)?),
        // One its owner may not read opens as a place alone, whose mode is set by its number.
        #[cfg(target_os = "linux")]
        Err(rustix::io::Errno::ACCESS) => {
            use std::os::fd::AsRawFd as _;
            let held = rustix::fs::open(folder, flags | OFlags::PATH, Mode::empty())?;
            let by_number = format!("/proc/self/fd/{}", held.as_raw_fd());
            Ok(rustix::fs::chmod(by_number, Mode::RWXU)?)
        }
        Err(why) => Err(why.into()),
    }
}

#[cfg(not(unix))]
fn opened_to_its_owner(_folder: &Path) -> io::Result<()> {
    Ok(())
}
