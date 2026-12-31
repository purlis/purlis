// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **An idle project's caches go when the disk stays low** (D-DISK-12, #10751, `docs/disk.md`):
//! the one function, for a person's computer and for a runner, called once the build outputs that
//! may go have gone. Caches are what makes a cleared folder cheap to build again, so they go last.
//!
//! - **Which**: the cache home of a project ([`crate::sandbox::caches`]) no chat was started in for
//!   [`IDLE_FOR`], with none open. The longest idle goes first.
//! - **Until when**: until the disk has room again, as build outputs do ([`Room::is_short`]). The
//!   disk is read again before each.
//! - **When a chat last started** is the time of the note each start that uses the caches writes
//!   again ([`HOME_NOTE`]), or a later start of a chat that closed ([`crate::chatrecords`]).
//! - **Every doubt keeps them**: a note, a time, a record or a home that cannot be read, a project
//!   that is not there, who is open not being known, a home a start or another clearing holds, one
//!   written to in the last hour, and one whose package cache cargo holds.
//! - **Whole or not at all**: a home is renamed aside in one step and only then deleted, so no chat
//!   ever finds half of one. What a crash leaves aside, the next clearing or
//!   [`crate::leftovers::sweep_homes`] deletes. A start and the rename never overlap, for each takes
//!   the lock beside the home, which is let go before anything is deleted: a start that comes after
//!   makes a new home, as a first one does.
//! - **Nothing is followed through a link**, and only a home purlis named is ever taken.

use std::fs::TryLockError;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use jiff::Timestamp;
use purlis_same_user::{EntryKind, HeldDirectory};

use super::Limits;
use super::order::Room;
use crate::filelock;
use crate::leftovers::{self, HOME_NOTE};
use crate::reposmodel::Pressure;

/// How long no chat of a project started before its caches may go.
pub const IDLE_FOR: Duration = leftovers::HOME_IDLE;

/// How far below a home its last write is looked for: as deep as sccache keeps an entry, which is
/// `sccache/<level>/<persona>/<a>/<b>/<c>/<entry>`. A write that adds one changes no folder above it.
const WRITES_WITHIN: usize = 7;

/// How far below a home its folders are deleted one at a time, so a stop is heard between them.
const STOPS_WITHIN: usize = 3;

/// Holds a project closed to new chats while it is kept.
pub type Closed = Box<dyn Send>;

/// **What a clearing of caches is given.**
pub struct Clears<'a> {
    /// purlis's data home, which holds every project's cache home.
    pub data: &'a Path,
    pub now: Timestamp,
    pub limits: &'a Limits,
    /// **Whether nobody is open in a project.** Asked twice of each: before its caches are looked
    /// through, an answer let go at once, and just before they go, when what it answers is kept
    /// until they were renamed aside. `Err` where a chat is open there, or that is not known.
    pub nobody: &'a dyn Fn(&Path) -> Result<Closed, String>,
    /// Whether whoever clears is being stopped: nothing more goes.
    pub stopped: &'a dyn Fn() -> bool,
    /// Told of each project whose caches went.
    pub heard: &'a dyn Fn(&Went),
}

/// **A project whose caches went.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Went {
    pub project: PathBuf,
    /// When a chat of it last started.
    pub last_started: Timestamp,
    /// The bytes deleted. What could not be deleted yet is not in them.
    pub bytes: u64,
}

impl Went {
    /// Its line in the event log ([`super::CACHES_CLEARED_KIND`]).
    pub fn body(&self) -> serde_json::Value {
        serde_json::json!({
            "project": self.project.file_name().and_then(|name| name.to_str()),
            "why": super::ClearedBecause::Pressure,
            "last_started": self.last_started.to_string(),
            "bytes": self.bytes,
        })
    }
}

/// The folder every project's cache home is in, in the data home `data`.
pub fn homes_in(data: &Path) -> PathBuf {
    data.join("cache-homes")
}

/// The cache home of the project at `project` in the data home `data`.
pub fn home_in(data: &Path, project: &Path) -> PathBuf {
    homes_in(data).join(crate::sandbox::Homes::project_key(project))
}

/// A project whose caches may go.
struct Idle {
    home: PathBuf,
    project: PathBuf,
    last_started: Timestamp,
}

/// **Clears the caches of idle projects until the disk has room** (see the module), and answers
/// those that went. `pressure` is that of the disk that holds them, and `room` reads it, with what
/// was cleared there and is not deleted yet.
pub fn clear(
    with: &Clears<'_>,
    pressure: &Pressure,
    room: &mut dyn FnMut() -> io::Result<Room>,
) -> Vec<Went> {
    let mut went = Vec::new();
    if !pressure.is_on() || !super::may_clear(pressure, super::ClearedBecause::Pressure) {
        return went;
    }
    let mut short = || match room() {
        Ok(room) => room.size > 0 && room.is_short(with.limits),
        Err(why) => {
            tracing::warn!("purlis: no caches go: the disk they are on was not read: {why}");
            false
        }
    };
    if !short() {
        return went;
    }
    // What an earlier clearing left aside frees space, and costs nobody anything.
    leftovers::finish_removals(&homes_in(with.data), with.stopped);
    for one in idle(with) {
        if (with.stopped)() || !short() {
            break;
        }
        match take(with, &one) {
            Ok(bytes) => {
                let one = Went {
                    project: one.project,
                    last_started: one.last_started,
                    bytes,
                };
                tracing::info!(
                    project = %one.project.display(),
                    bytes,
                    "purlis: the caches of an idle project were cleared"
                );
                (with.heard)(&one);
                went.push(one);
            }
            Err(why) => tracing::info!(
                project = %one.project.display(),
                "purlis: an idle project's caches are kept: {why}"
            ),
        }
    }
    went
}

/// The projects no chat was started in for [`IDLE_FOR`], the longest idle first.
fn idle(with: &Clears<'_>) -> Vec<Idle> {
    let homes = homes_in(with.data);
    if !leftovers::is_plain_dir(with.data) || !leftovers::is_plain_dir(&homes) {
        return Vec::new();
    }
    let mut idle: Vec<Idle> = std::fs::read_dir(&homes)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let (home, project) = leftovers::home_of_a_project(&entry)?;
            match last_started(&home, &project) {
                Ok(last_started) => is_idle(last_started, with.now).then_some(Idle {
                    home,
                    project,
                    last_started,
                }),
                Err(why) => {
                    tracing::info!(
                        project = %project.display(),
                        "purlis: its caches are kept: when a chat last started is not known: {why}"
                    );
                    None
                }
            }
        })
        .collect();
    idle.sort_by(|a, b| {
        a.last_started
            .cmp(&b.last_started)
            .then(a.project.cmp(&b.project))
    });
    idle
}

fn is_idle(last_started: Timestamp, now: Timestamp) -> bool {
    last_started > now
        || u128::try_from(
            now.as_nanosecond()
                .saturating_sub(last_started.as_nanosecond()),
        )
        .is_ok_and(|idle| idle >= IDLE_FOR.as_nanos())
}

/// **When a chat of `project`, whose caches are `home`, last started** (see the module).
fn last_started(home: &Path, project: &Path) -> io::Result<Timestamp> {
    if !leftovers::is_plain_dir(project) {
        return Err(io::Error::other("the project is not there"));
    }
    let noted = std::fs::symlink_metadata(home.join(HOME_NOTE))?.modified()?;
    let noted = Timestamp::try_from(noted).map_err(io::Error::other)?;
    let closed = crate::chatrecords::last_started_or_refusal(project)?;
    Ok(closed.map_or(noted, |closed| closed.max(noted)))
}

/// **One idle project's caches, taken**: judged again with no start under way, renamed aside, and
/// deleted. The bytes deleted, or why they stay.
fn take(with: &Clears<'_>, one: &Idle) -> Result<u64, String> {
    let aside = {
        // The look through the home takes a while, and a start may wait for what `nobody` answers,
        // so that is let go first: it only saves the look where a chat is open.
        drop((with.nobody)(&one.project)?);
        let _cargo = unused(&one.home, with)?;
        // From here a start waits, and only for a last look and the rename. A chat that started
        // meanwhile is open, or has written its note.
        let _closed = (with.nobody)(&one.project)?;
        let _no_start = filelock::beside(&one.home, Duration::ZERO, "this project's caches")
            .map_err(|why| why.to_string())?;
        let last = last_started(&one.home, &one.project).map_err(|why| why.to_string())?;
        if !is_idle(last, with.now) {
            return Err("a chat started meanwhile".to_owned());
        }
        leftovers::set_aside(&one.home).map_err(|why| why.to_string())?
    };
    // Gone for every chat from here on. What cannot be deleted now is tried again at the next look.
    Ok(
        deleted(&aside, with.stopped).unwrap_or_else(|(bytes, why)| {
            tracing::warn!("purlis: an idle project's caches are not all deleted yet: {why}");
            bytes
        }),
    )
}

/// **Whether nothing uses the caches in `home` now**: nothing in them was written in the last hour,
/// and cargo does not hold its package cache, whose lock is then kept until they went.
fn unused(home: &Path, with: &Clears<'_>) -> Result<Option<std::fs::File>, String> {
    let unread = |why: io::Error| format!("they could not be read: {why}");
    let since = super::clearing::before(with.now, with.limits.unused_after);
    let top = HeldDirectory::open_below(home, Path::new("")).map_err(unread)?;
    if written_since(&top, WRITES_WITHIN, since, with.stopped).map_err(unread)? {
        return Err("they were used in the last hour".to_owned());
    }
    let lock = top
        .open_dir("cargo")
        .and_then(|cargo| cargo.open_file(".package-cache"));
    match lock {
        Ok(file) => match file.try_lock() {
            Ok(()) => Ok(Some(file)),
            Err(TryLockError::WouldBlock) => Err("cargo is using them".to_owned()),
            Err(TryLockError::Error(why)) => Err(unread(why)),
        },
        Err(why) if why.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(why) => Err(unread(why)),
    }
}

/// **Whether anything in `dir`, or in the folders at most `within` below it, was written after
/// `since`**, in nanoseconds. It stops at the first that was, each folder's own entries first, so
/// only caches nothing used are read whole, once, before they go. An error once it is `stopped`,
/// asked before each folder: what was not looked through is not known to be unused.
fn written_since(
    dir: &HeldDirectory,
    within: usize,
    since: i128,
    stopped: &dyn Fn() -> bool,
) -> io::Result<bool> {
    if stopped() {
        return Err(io::Error::from(io::ErrorKind::Interrupted));
    }
    let mut folders = Vec::new();
    for name in dir.names()? {
        let read = dir.stat(&name)?;
        if read.mtime_ns > since {
            return Ok(true);
        }
        if read.kind == EntryKind::Folder && within > 1 {
            folders.push(name);
        }
    }
    for name in folders {
        if written_since(&dir.open_dir(&name)?, within - 1, since, stopped)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// **What was set aside at `aside`, deleted**: by held folders, never through a link or into
/// another disk, a folder a tool left read only (Go's module cache) made writable first, and what
/// has a name that is not UTF-8 given one that is ([`named_plainly`]). The bytes deleted; where it
/// stopped, those until then, and why.
pub(crate) fn deleted(aside: &Path, stopped: &dyn Fn() -> bool) -> Result<u64, (u64, io::Error)> {
    let mut bytes = 0;
    let gone = (|| {
        let (Some(above), Some(name)) = (aside.parent(), aside.file_name()) else {
            return Err(io::Error::other("it has no folder"));
        };
        let above = HeldDirectory::open_below(above, Path::new(""))?;
        let name = name
            .to_str()
            .ok_or_else(|| io::Error::other("it is not a name purlis gave"))?;
        let dev = above.stat(name)?.dev;
        let mut go = || delete(&above, name, dev, STOPS_WITHIN, stopped, &mut bytes);
        match go() {
            // Left as it is it would stay for good, and no later home of the project could be set
            // aside beside it.
            Err(why) if why.kind() == io::ErrorKind::InvalidData => {
                let depth = Limits::default().manifest_depth;
                named_plainly(&above.open_dir(name)?, dev, depth, stopped)?;
                go()
            }
            went => went,
        }
    })();
    gone.map(|()| bytes).map_err(|why| (bytes, why))
}

/// **Every name in `dir` and below it that is not UTF-8, which Linux allows and the deleter does not
/// spell, replaced by one that is**, at most `within` folders deep on the disk `dev`: only of what
/// is being deleted. A link is renamed as itself.
fn named_plainly(
    dir: &HeldDirectory,
    dev: u64,
    within: usize,
    stopped: &dyn Fn() -> bool,
) -> io::Result<()> {
    if stopped() {
        return Err(io::Error::from(io::ErrorKind::Interrupted));
    }
    let names = match dir.names() {
        Err(why) if why.kind() == io::ErrorKind::InvalidData => {
            dir.make_writable()?;
            dir.rename_to_utf8()?;
            dir.names()?
        }
        names => names?,
    };
    for name in names {
        let read = dir.stat(&name)?;
        if read.kind == EntryKind::Folder && read.dev == dev && within > 0 {
            named_plainly(&dir.open_dir(&name)?, dev, within - 1, stopped)?;
        }
    }
    Ok(())
}

/// The folder `name` in `above`, on the disk `dev`, deleted, its folders `within` below first.
fn delete(
    above: &HeldDirectory,
    name: &str,
    dev: u64,
    within: usize,
    stopped: &dyn Fn() -> bool,
    bytes: &mut u64,
) -> io::Result<()> {
    if within > 0 {
        let dir = above.open_dir(name)?;
        for below in dir.names()? {
            if dir.stat(&below)?.kind == EntryKind::Folder {
                delete(&dir, &below, dev, within - 1, stopped, bytes)?;
            }
        }
    }
    if stopped() {
        return Err(io::Error::from(io::ErrorKind::Interrupted));
    }
    let ino = above.stat(name)?.ino;
    let depth = Limits::default().manifest_depth;
    *bytes += super::deleter::output_away(above, name, (dev, ino), depth)?;
    Ok(())
}

/// **Whether nobody has the project at `project` open on this computer**, as a sweeper asks it of a
/// project that is not its own: no app holds it, its record of what was open names no chat, and no
/// session host kept in `config` runs a program in it. A chat left open as the app quit counts as
/// open: it comes back with its project. `Err` says who may be, or what could not be read.
pub fn nobody_has_open(data: &Path, config: Option<&Path>, project: &Path) -> Result<(), String> {
    let not_known = |why: &dyn std::fmt::Display| format!("who is open is not known: {why}");
    let lock = crate::appstate::in_data(data, project).join(super::sweeper::LOCK_FILE);
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    match crate::contain::nofollow(&mut options).open(&lock) {
        // Let go of at once: this only asks whether an app holds it.
        Ok(file) => match file.try_lock_shared() {
            Ok(()) => drop(filelock::Held::locked(file)),
            Err(TryLockError::WouldBlock) => return Err("the project is open in purlis".to_owned()),
            Err(TryLockError::Error(why)) => return Err(not_known(&why)),
        },
        Err(why) if why.kind() == io::ErrorKind::NotFound => {}
        Err(why) => return Err(not_known(&why)),
    }
    match crate::reopen::read_strictly(project) {
        Ok(None) => {}
        Ok(Some(record)) if record.chats.is_empty() => {}
        Ok(Some(_)) => return Err("chats of the project are open".to_owned()),
        Err(why) => return Err(not_known(&why)),
    }
    let config = config.ok_or_else(|| not_known(&"this account has no config folder"))?;
    if crate::homeprojects::Homes::runs_in(config, project)? {
        return Err("a chat of the project runs".to_owned());
    }
    Ok(())
}

/// **Whether `open` says that nobody at all is open** in the project it was read of.
pub fn nobody_is_open(open: &super::clearing::OpenNow) -> Result<(), String> {
    let chats = &open.open;
    let Some(live) = chats.live.as_ref().filter(|_| !chats.unknown) else {
        return Err("who is open is not known".to_owned());
    };
    if !live.is_empty() || chats.unnamed || !chats.stand_at.is_empty() || !open.chats.is_empty() {
        return Err("chats of the project are open".to_owned());
    }
    Ok(())
}
