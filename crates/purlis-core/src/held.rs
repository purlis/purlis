// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A workspace's store, held open by descriptor (V74): the one way charter reaches a
//! workspace's todos, memory, session records and changes, for the MCP tools a chat calls
//! ([`crate::chattools`]) and for the operator's own `charter` commands and the app alike
//! ([`crate::memstore`], [`crate::sessionrecord`], [`crate::change::store`]).
//!
//! **Every read and write goes through descriptors, and nothing is looked up by path once the
//! store is open.** The project's root is opened, then `workspaces`, the workspace and the store
//! one component at a time with `O_NOFOLLOW | O_DIRECTORY`, and every file in the store is
//! opened, created, renamed and unlinked relative to that descriptor, with `O_NOFOLLOW`. A chat
//! that swaps its store for a link while a tool or a command runs (a rename-swap loop in its own
//! workspace) either makes the open fail, and the call is refused, or loses the race to a store
//! charter already holds, which stays inside the workspace whatever its name is by then. A
//! check followed by a write by path cannot promise that (measured: 34 of 1,500 writes landed
//! in a persona's memory).
//!
//! The same flock on the store's directory as [`crate::rewrite::Lock`] is taken on the held
//! descriptor ([`Store::lock`]), so a tool and a `charter` command writing the same store take
//! turns.
//!
//! **No link inside either.** Each file is opened with `O_NOFOLLOW` and checked again on its
//! descriptor: a symbolic link, or a file with more than one name (a hard link can name a file
//! outside), is never read or written through. The MCP tools go further and refuse a store
//! holding any such entry, or a tree deeper than charter writes, whole and before anything is
//! read ([`Store::open`]); the operator's commands skip such an entry, as they always skipped
//! one that left the project, so a link a chat planted cannot stop the operator recording a
//! todo.

use std::io::{Read, Write};
use std::os::fd::{AsFd, OwnedFd};

use rustix::fs::{AtFlags, FileType, FlockOperation, Mode, OFlags};

use crate::active::Place;

pub(crate) mod files;
#[cfg(all(test, any(target_os = "linux", target_os = "macos")))]
pub(crate) mod racer;

/// How long [`Store::lock`] waits for another holder of a store's lock before it refuses.
const LOCK_WAIT: std::time::Duration = std::time::Duration::from_secs(5);

/// How deep the store's tree may go before the MCP tools refuse it. charter writes a level or
/// two.
const DEEPEST: usize = 8;

/// The mode a new file is created with, before the umask: what `std::fs::File::create` uses.
pub(crate) fn new_file() -> Mode {
    Mode::RUSR | Mode::WUSR | Mode::RGRP | Mode::WGRP | Mode::ROTH | Mode::WOTH
}

/// The mode a new store directory is created with, before the umask.
fn new_dir() -> Mode {
    Mode::RWXU | Mode::RWXG | Mode::RWXO
}

/// Who a sentence about a store is for: the chat whose tool it is, or the operator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Who {
    /// An MCP tool's answer: `the chat's memory`.
    Chat,
    /// A `charter` command's or the app's: `workspaces/alpha/memory`, never the absolute path.
    Operator,
}

/// What [`Store::hold`] makes when it is not there yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Make {
    /// Nothing: a store, or a workspace, that is not there is `Ok(None)`.
    Nothing,
    /// The store, in a workspace that must already be there.
    Store,
    /// The workspace's directories too, as `create_dir_all` made them for a store by path.
    All,
}

/// One store of a place, held open.
pub(crate) struct Store {
    fd: OwnedFd,
    /// Where the store is below its place, for a sentence: `memory`, `memory/archive`.
    below: String,
    /// The store as the sentence names it: `the chat's memory`, `workspaces/alpha/memory`.
    said: String,
    /// What a link in it reaches outside of, as a sentence names it: `its workspace`, or
    /// `the persona store` for a persona's memory held from the project's root.
    within: String,
    /// Which lock this store holds of its own for as long as it is held ([`Store::open`],
    /// [`Store::open_to_read`]).
    kept: Kept,
}

/// The lock a [`Store`] holds of its own for as long as it is held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kept {
    /// None: a [`Store::lock`] of it takes one.
    Not,
    /// Shared, to read ([`Store::open_to_read`]): a [`Store::lock`] of it is refused, as it
    /// would wait on its own shared hold.
    Shared,
    /// Exclusive ([`Store::open`]): a [`Store::lock`] of it takes nothing more.
    Whole,
}

/// The sentence for a store reached through a link, or holding one at `inside`. Never the
/// absolute path. The persona store held from the project's root, as a persona's memory is
/// written (#1333), also says why (D-T55-1): it is written only through real folders.
fn reaches_outside(said: &str, within: &str, below: &str, inside: Option<&str>) -> String {
    let where_links_land = if said == "personas" && within == "the project" {
        "; purlis writes a persona's memory only through real folders, never through a link"
    } else {
        ""
    };
    match inside {
        Some(entry) => format!(
            "{said} reaches outside {within} through a link ({below}/{entry}){where_links_land}, \
             so nothing was done"
        ),
        None => format!(
            "{said} reaches outside {within} through a link{where_links_land}, so nothing was done"
        ),
    }
}

/// One entry of a held store, as `lstat` sees it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Entry {
    pub(crate) kind: FileType,
    /// How many names the file has: more than one is read as a link.
    pub(crate) links: u64,
    pub(crate) size: u64,
    /// The permission bits.
    pub(crate) mode: Mode,
    /// The device and inode: two entries with both the same are two names of one file.
    pub(crate) dev: u64,
    pub(crate) ino: u64,
}

impl Entry {
    /// The entry `stat` describes.
    // `st_nlink` is a u16 on macOS and a u64 on Linux, so the widening is a no-op on one of them;
    // `st_dev` is an i32 on macOS and a u64 on Linux, so its cast is.
    #[allow(clippy::useless_conversion, clippy::unnecessary_cast)]
    fn of(stat: &rustix::fs::Stat) -> Self {
        Self {
            kind: FileType::from_raw_mode(stat.st_mode),
            links: u64::from(stat.st_nlink),
            size: stat.st_size as u64,
            mode: Mode::from_raw_mode(stat.st_mode as rustix::fs::RawMode) & Mode::all(),
            // As std's `MetadataExt::dev` widens it, so the two compare equal.
            dev: stat.st_dev as u64,
            ino: stat.st_ino as u64,
        }
    }

    /// A regular file with one name: the only kind of entry charter reads or writes through.
    pub(crate) fn plain(&self) -> bool {
        self.kind == FileType::RegularFile && self.links <= 1
    }

    /// A symbolic link, or a file with another name somewhere: a way out of the store.
    pub(crate) fn link(&self) -> bool {
        self.kind == FileType::Symlink || (self.kind == FileType::RegularFile && self.links > 1)
    }
}

/// The store's lock, let go when it is dropped: held on an open file of the store's directory
/// of its own ([`Store::lock`]), `None` where the filesystem can't lock.
pub(crate) struct Locked<'a>(Option<OwnedFd>, std::marker::PhantomData<&'a Store>);

impl Drop for Locked<'_> {
    fn drop(&mut self) {
        if let Some(held) = self.0.take() {
            let _ = rustix::fs::flock(&held, FlockOperation::Unlock);
        }
    }
}

/// A store kept locked ([`Store::locked`]), let go when it is dropped.
pub(crate) struct LockedStore {
    _store: Store,
    held: Option<OwnedFd>,
}

impl Drop for LockedStore {
    fn drop(&mut self) {
        if let Some(held) = self.held.take() {
            let _ = rustix::fs::flock(&held, FlockOperation::Unlock);
        }
    }
}

/// Why a store could not be held: the sentence, and the filesystem's error number when it was
/// one the store could not be looked at for (a permission), rather than a link on the way.
#[derive(Debug)]
pub(crate) struct Unheld {
    pub(crate) why: String,
    /// `None` for a link on the way, or anything else that is a refusal rather than a look
    /// the filesystem refused.
    pub(crate) errno: Option<i32>,
}

impl From<String> for Unheld {
    fn from(why: String) -> Self {
        Self { why, errno: None }
    }
}

impl From<Unheld> for String {
    fn from(unheld: Unheld) -> Self {
        unheld.why
    }
}

impl std::fmt::Display for Unheld {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.why)
    }
}

impl std::error::Error for Unheld {}

/// Why a write through a held store did not happen, for a caller that names the file by its
/// path and keeps the words a by-path write gave ([`crate::rewrite`]).
#[derive(Debug)]
pub(crate) enum Failed {
    /// A link, a file with another name, or something that is not a file: the sentence.
    Refused(String),
    /// A file somebody made read-only, which a whole-file write never replaces.
    ReadOnly,
    /// The filesystem's own refusal, with its error number.
    Io(std::io::Error),
}

/// A directory on the way that could not be opened: a link (`ELOOP`, or `ENOTDIR` for a link
/// to a file) is a refusal; anything else is a look the filesystem refused, with its number.
fn unopened(e: rustix::io::Errno, link: impl FnOnce() -> String, other: String) -> Unheld {
    if e == rustix::io::Errno::LOOP || e == rustix::io::Errno::NOTDIR {
        Unheld::from(link())
    } else {
        Unheld {
            why: other,
            errno: Some(e.raw_os_error()),
        }
    }
}

impl Store {
    /// The MCP tools' hold: `store` of `place` in the project at `root`, made when it is not
    /// there yet and `make` is true, locked for as long as it is held, and refused whole when
    /// it holds anything but plain files and directories. `Ok(None)` for a store that is not
    /// there and is not to be made. A workspace that is not there is refused, never made.
    pub(crate) fn open(
        root: &std::path::Path,
        place: &Place,
        store: &str,
        make: bool,
    ) -> Result<Option<Self>, String> {
        Self::open_as(root, place, store, make, FlockOperation::LockExclusive)
    }

    /// [`Store::open`] for a tool that only reads, never makes the store, and holds its lock
    /// shared (#9518): another reader there, another chat's among them, never waits for it, nor
    /// it for that one.
    pub(crate) fn open_to_read(
        root: &std::path::Path,
        place: &Place,
        store: &str,
    ) -> Result<Option<Self>, String> {
        Self::open_as(root, place, store, false, FlockOperation::LockShared)
    }

    fn open_as(
        root: &std::path::Path,
        place: &Place,
        store: &str,
        make: bool,
        lock: FlockOperation,
    ) -> Result<Option<Self>, String> {
        let wanted = if make { Make::Store } else { Make::Nothing };
        let Some(held) = Self::hold(root, place, store, wanted, Who::Chat)? else {
            if let Place::Workspace(ws) = place
                && !Self::workspace_there(root, ws)?
            {
                return Err(format!("no workspace '{ws}'"));
            }
            return Ok(None);
        };
        // Best effort, as `rewrite::Lock` is: released when the descriptor closes.
        let mut held = held;
        held.kept = match (rustix::fs::flock(&held.fd, lock), lock) {
            (Err(_), _) => Kept::Not,
            (Ok(()), FlockOperation::LockShared) => Kept::Shared,
            (Ok(()), _) => Kept::Whole,
        };
        held.refuse_anything_odd()?;
        Ok(Some(held))
    }

    /// `store` of `place` in the project at `root`, opened one component at a time without
    /// following a link, and made as `make` says. Not locked ([`Store::lock`]), and what it
    /// holds is checked entry by entry as it is used.
    pub(crate) fn hold(
        root: &std::path::Path,
        place: &Place,
        store: &str,
        make: Make,
        who: Who,
    ) -> Result<Option<Self>, Unheld> {
        let said = match (who, place) {
            (Who::Chat, _) => format!("the chat's {store}"),
            (Who::Operator, Place::Workspace(ws)) => format!("workspaces/{ws}/{store}"),
            (Who::Operator, Place::PlaneRoot) => store.to_owned(),
        };
        let within = match place {
            Place::Workspace(_) => "its workspace",
            Place::PlaneRoot => "the project",
        }
        .to_owned();
        let Some(fd) = walk(root, place, make, who)? else {
            return Ok(None);
        };
        let below = Self {
            fd,
            below: String::new(),
            said: said.clone(),
            within,
            kept: Kept::Not,
        };
        let Some(mut held) = below.sub(store, make != Make::Nothing)? else {
            return Ok(None);
        };
        held.below = store.to_owned();
        held.said = said;
        Ok(Some(held))
    }

    /// Workspace `ws`'s own folder, held as [`Store::hold`] holds a store in it: opened from the
    /// project's root one directory at a time without following a link, for the files that
    /// live directly in it (`workspace.md`, `workspace.json`) and the logs in the folders below
    /// it (`pieces/`, `work/`, #1082). `Make::All` makes `workspaces/` and the workspace when
    /// they are not there; `Make::Store` wants the workspace there already; `Make::Nothing`
    /// answers `Ok(None)` for one that is not. Named in a sentence as `workspaces/<ws>`.
    pub(crate) fn workspace(
        root: &std::path::Path,
        ws: &str,
        make: Make,
        who: Who,
    ) -> Result<Option<Self>, Unheld> {
        let place = Place::Workspace(ws.to_owned());
        let Some(fd) = walk(root, &place, make, who)? else {
            return Ok(None);
        };
        let said = match who {
            Who::Chat => "the chat's workspace".to_owned(),
            Who::Operator => format!("workspaces/{ws}"),
        };
        Ok(Some(Self {
            fd,
            below: format!("workspaces/{ws}"),
            said,
            within: "its workspace".to_owned(),
            kept: Kept::Not,
        }))
    }

    /// The project's root folder itself, opened as it is named (the environment or the
    /// operator named it, not anything a chat can plant), for making `workspaces/` in it.
    pub(crate) fn project(root: &std::path::Path) -> Result<Self, Unheld> {
        let fd = walk(root, &Place::PlaneRoot, Make::Nothing, Who::Operator)?
            .ok_or_else(|| Unheld::from("the project cannot be opened".to_owned()))?;
        Ok(Self {
            fd,
            below: String::new(),
            said: "the project".to_owned(),
            within: "the project".to_owned(),
            kept: Kept::Not,
        })
    }

    /// Make the directory `name` directly in this store when nothing is there, never through a
    /// link: the filesystem's refusal as it gave it.
    pub(crate) fn make_dir(&self, name: &str) -> Result<(), rustix::io::Errno> {
        match rustix::fs::mkdirat(&self.fd, name, new_dir()) {
            Ok(()) | Err(rustix::io::Errno::EXIST) => Ok(()),
            Err(e) => Err(e),
        }
    }

    /// Whether workspace `ws` is there, looked at without following a link.
    fn workspace_there(root: &std::path::Path, ws: &str) -> Result<bool, String> {
        let dir = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC;
        let fd = rustix::fs::open(root, dir, Mode::empty())
            .map_err(|e| format!("the project cannot be opened: {e}"))?;
        let path = format!("workspaces/{ws}");
        Ok(rustix::fs::statat(&fd, path.as_str(), AtFlags::SYMLINK_NOFOLLOW).is_ok())
    }

    /// The directory `name` directly in this store, held the same way: made when it is not
    /// there and `make` is true, `Ok(None)` when it is not there and is not to be.
    pub(crate) fn sub(&self, name: &str, make: bool) -> Result<Option<Self>, Unheld> {
        let step = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC | OFlags::NOFOLLOW;
        let below = if self.below.is_empty() {
            name.to_owned()
        } else {
            format!("{}/{name}", self.below)
        };
        let outside = || {
            if self.below.is_empty() {
                reaches_outside(&self.said, &self.within, name, None)
            } else {
                reaches_outside(&self.said, &self.within, &self.below, Some(name))
            }
        };
        let fd = match rustix::fs::openat(&self.fd, name, step, Mode::empty()) {
            Ok(fd) => fd,
            Err(rustix::io::Errno::NOENT) if make => {
                match rustix::fs::mkdirat(&self.fd, name, new_dir()) {
                    Ok(()) | Err(rustix::io::Errno::EXIST) => {}
                    Err(e) => {
                        let said = if self.below.is_empty() {
                            self.said.clone()
                        } else {
                            format!("{}/{name}", self.said)
                        };
                        return Err(format!("{said} cannot be made: {e}").into());
                    }
                }
                rustix::fs::openat(&self.fd, name, step, Mode::empty())
                    .map_err(|e| unopened(e, outside, self.failed(e)))?
            }
            Err(rustix::io::Errno::NOENT) => return Ok(None),
            Err(e) => return Err(unopened(e, outside, self.failed(e))),
        };
        Ok(Some(Self {
            fd,
            below,
            said: self.said.clone(),
            within: self.within.clone(),
            kept: Kept::Not,
        }))
    }

    /// Take the store's lock, as [`crate::rewrite::Lock::on`] takes it on its directory, until
    /// what this returns is dropped.
    ///
    /// **Waited for a bounded time, never for ever.** The lock is an flock on the store's own
    /// directory, which a chat can take too, and keep: waited for without a bound, that wedged
    /// the operator's command or the window on the chat's store. Waited for in turn behind
    /// whoever waited first ([`crate::rewrite::in_turn`]) for [`LOCK_WAIT`], then refused in a
    /// sentence. A filesystem that cannot lock at all is written without one, as
    /// `rewrite::Lock` writes.
    pub(crate) fn lock(&self) -> Result<Locked<'_>, String> {
        self.lock_within(LOCK_WAIT)
    }

    /// [`Self::lock`], waiting `most`. **On an open file of the store's directory of its own**,
    /// never on the store's own descriptor: a wait that gave up leaves its thread queued on the
    /// file it waited on ([`crate::rewrite::in_turn`]), and one this store asked again on would
    /// be the very file that thread is then granted, and lets go of, under its new holder.
    fn lock_within(&self, most: std::time::Duration) -> Result<Locked<'_>, String> {
        use crate::rewrite::Waited;
        // Held whole already, by this holder ([`Store::open`]): taken again on another open file
        // it would wait on itself (#5572), and let go it would end the hold early.
        match self.kept {
            Kept::Whole => return Ok(Locked(None, std::marker::PhantomData)),
            // Held shared, to read: an exclusive lock would wait on that very hold.
            Kept::Shared => {
                return Err(format!(
                    "{} is held only to read, so it can't be locked to write; nothing was done",
                    self.said
                ));
            }
            Kept::Not => {}
        }
        let dir = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC;
        let Ok(own) = rustix::fs::openat(&self.fd, ".", dir, Mode::empty()) else {
            return Ok(Locked(None, std::marker::PhantomData));
        };
        match crate::rewrite::in_turn(own.as_fd(), most) {
            Waited::Taken => Ok(Locked(Some(own), std::marker::PhantomData)),
            Waited::Unlockable => Ok(Locked(None, std::marker::PhantomData)),
            Waited::Busy => Err(format!(
                "{} is busy: another process has held its lock for over {} seconds, so nothing \
                 was done. Try again once it lets go",
                self.said,
                most.as_secs()
            )),
        }
    }

    /// This store with its lock taken ([`Store::lock`]) and kept until what this returns is
    /// dropped, which unlocks before the descriptor closes: a program forked meanwhile has a
    /// copy of it until its exec, and a close alone would leave the lock held by that copy
    /// (#1316).
    pub(crate) fn locked(self) -> Result<LockedStore, String> {
        let held = self.lock()?.0.take();
        Ok(LockedStore { _store: self, held })
    }

    /// Refuse the store whole when it holds a link, a file with more than one name, anything
    /// that is neither a file nor a directory, or a tree deeper than charter writes.
    pub(crate) fn refuse_anything_odd(&self) -> Result<(), String> {
        match odd_inside(self.fd.as_fd(), "", 0) {
            None => Ok(()),
            Some(Odd::Link(entry)) => Err(reaches_outside(
                &self.said,
                &self.within,
                &self.below,
                Some(&entry),
            )),
            Some(Odd::NotAFile(entry)) => Err(format!(
                "{} holds {}/{entry}, which is neither a file nor a directory, so nothing was \
                 done",
                self.said, self.below
            )),
        }
    }

    /// What is at `name` in the store, as `lstat` sees it: `None` when nothing is.
    pub(crate) fn entry(&self, name: &str) -> Result<Option<Entry>, String> {
        match rustix::fs::statat(&self.fd, name, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(stat) => Ok(Some(Entry::of(&stat))),
            Err(rustix::io::Errno::NOENT) => Ok(None),
            Err(e) => Err(self.failed(e)),
        }
    }

    /// `name` in the store opened to read, never through a link, with what its own descriptor
    /// says it is: `Ok(None)` when nothing has that name, and the filesystem's refusal as it
    /// gave it (a link is `LOOP`). For a reader that must use the very file it looked at, not
    /// whatever has the name a moment later (a save staging a file, `planegit::ondisk`).
    pub(crate) fn open_checked(
        &self,
        name: &str,
    ) -> rustix::io::Result<Option<(std::fs::File, Entry)>> {
        let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
        let fd = match rustix::fs::openat(&self.fd, name, flags, Mode::empty()) {
            Ok(fd) => fd,
            Err(rustix::io::Errno::NOENT) => return Ok(None),
            Err(e) => return Err(e),
        };
        let entry = Entry::of(&rustix::fs::fstat(&fd)?);
        Ok(Some((std::fs::File::from(fd), entry)))
    }

    /// Where the symbolic link `name` in the store points, read through the store's own
    /// descriptor: the link's bytes, never the file they name. The filesystem's refusal as it
    /// gave it where `name` is not a link (`INVAL`) or not there (`NOENT`).
    pub(crate) fn read_link(&self, name: &str) -> rustix::io::Result<Vec<u8>> {
        Ok(rustix::fs::readlinkat(&self.fd, name, Vec::new())?.into_bytes())
    }

    /// The name of every entry directly in the store, whatever it is, sorted.
    pub(crate) fn names(&self) -> Result<Vec<String>, String> {
        let mut names: Vec<String> = entries(self.fd.as_fd())
            .map_err(|e| self.failed(e))?
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        names.sort();
        Ok(names)
    }

    /// The name of every entry directly in the store, sorted, when there are no more than
    /// `most` of them: `None` for a bigger store, or one that cannot be read. The listing stops
    /// at the first name past `most`, and nothing is looked at per entry. A name that is not
    /// UTF-8 is left out.
    pub(crate) fn names_within(&self, most: usize) -> Option<Vec<String>> {
        let mut dir = rustix::fs::Dir::read_from(self.fd.as_fd()).ok()?;
        let mut names = Vec::new();
        while let Some(entry) = dir.read() {
            let entry = entry.ok()?;
            let Ok(name) = entry.file_name().to_str() else {
                continue;
            };
            if name == "." || name == ".." {
                continue;
            }
            if names.len() == most {
                return None;
            }
            names.push(name.to_owned());
        }
        names.sort();
        Some(names)
    }

    /// The names of the plain files directly in the store (a regular file with one name),
    /// sorted.
    /// [`Store::files`], each with its [`Entry`] from the same `lstat`.
    pub(crate) fn file_entries(&self) -> Result<Vec<(String, Entry)>, String> {
        let mut files: Vec<(String, Entry)> = listed(self.fd.as_fd())
            .map_err(|e| self.failed(e))?
            .into_iter()
            .filter(|(_, entry)| kind_of(entry) == FileType::RegularFile)
            .collect();
        files.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(files)
    }

    pub(crate) fn files(&self) -> Result<Vec<String>, String> {
        let mut names = Vec::new();
        for (name, kind) in entries(self.fd.as_fd()).map_err(|e| self.failed(e))? {
            if kind == FileType::RegularFile {
                names.push(name);
            }
        }
        names.sort();
        Ok(names)
    }

    /// `name`'s text, read through the store: `None` when it is not there or is not UTF-8, and
    /// every line ending made `\n` ([`crate::memstore::read_text`]). A file that is not a
    /// plain file with one name, or past [`crate::memstore::MAX_BYTES`], is refused.
    pub(crate) fn read(&self, name: &str) -> Result<Option<String>, String> {
        Ok(self.bytes(name)?.and_then(crate::memstore::text_of))
    }

    /// `name`'s text exactly as it is on disk, as [`Store::read`] reads it otherwise; text that
    /// is not UTF-8 is refused.
    pub(crate) fn read_raw(&self, name: &str) -> Result<Option<String>, String> {
        self.bytes(name)?
            .map(|bytes| {
                String::from_utf8(bytes)
                    .map_err(|_| format!("{}/{name} is not UTF-8 text", self.below))
            })
            .transpose()
    }

    /// `name`'s text exactly as it is on disk, whatever its size: a log that only grows
    /// (`pieces/`, `work/`, `changes/log/`), which a by-path read read whole. Otherwise as
    /// [`Store::read_raw`].
    pub(crate) fn read_log(&self, name: &str) -> Result<Option<String>, String> {
        self.bytes_within(name, None)?
            .map(|bytes| {
                String::from_utf8(bytes)
                    .map_err(|_| format!("{}/{name} is not UTF-8 text", self.below))
            })
            .transpose()
    }

    fn bytes(&self, name: &str) -> Result<Option<Vec<u8>>, String> {
        self.bytes_within(name, Some(crate::memstore::MAX_BYTES))
    }

    /// `name`'s bytes, refused past `bound` when there is one.
    fn bytes_within(&self, name: &str, bound: Option<u64>) -> Result<Option<Vec<u8>>, String> {
        let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
        let fd = match rustix::fs::openat(&self.fd, name, flags, Mode::empty()) {
            Ok(fd) => fd,
            Err(rustix::io::Errno::NOENT) => return Ok(None),
            Err(rustix::io::Errno::LOOP) => return Err(self.outside(name)),
            Err(e) => return Err(self.failed(e)),
        };
        self.one_plain_file(&fd, name)?;
        let mut bytes = Vec::new();
        let mut file = std::fs::File::from(fd);
        match bound {
            Some(bound) => (&mut file).take(bound + 1).read_to_end(&mut bytes),
            None => file.read_to_end(&mut bytes),
        }
        .map_err(|e| self.failed(e))?;
        if bound.is_some_and(|bound| bytes.len() as u64 > bound) {
            return Err(format!("{}/{name} is too big to read", self.below));
        }
        Ok(Some(bytes))
    }

    /// Write `bytes` as `name`, which must not be there yet. `false` when it is.
    pub(crate) fn create(&self, name: &str, bytes: &[u8]) -> Result<bool, String> {
        self.create_at(name, bytes, new_file())
            .map_err(|failed| self.said_of(name, failed))
    }

    /// [`Store::create`], made with `mode` (before the umask), answering what went wrong as a
    /// [`Failed`] so a caller that writes by a path's name can keep the words it always used.
    pub(crate) fn create_at(&self, name: &str, bytes: &[u8], mode: Mode) -> Result<bool, Failed> {
        let flags =
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        let fd = match rustix::fs::openat(&self.fd, name, flags, mode) {
            Ok(fd) => fd,
            Err(rustix::io::Errno::EXIST) => return Ok(false),
            Err(e) => return Err(Failed::Io(e.into())),
        };
        let written = std::fs::File::from(fd).write_all(bytes);
        if let Err(e) = written {
            let _ = rustix::fs::unlinkat(&self.fd, name, AtFlags::empty());
            return Err(Failed::Io(e));
        }
        Ok(true)
    }

    /// A new, empty file `name`, opened to write, never through a link and never over
    /// anything already there (`EXIST`): for a writer that streams into it, as an import does.
    pub(crate) fn create_new(&self, name: &str) -> rustix::io::Result<std::fs::File> {
        let flags =
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        rustix::fs::openat(&self.fd, name, flags, new_file()).map(std::fs::File::from)
    }

    /// A new, empty directory `name`, never over anything already there (`EXIST`).
    pub(crate) fn create_dir_new(&self, name: &str) -> rustix::io::Result<()> {
        rustix::fs::mkdirat(&self.fd, name, new_dir())
    }

    /// The directory this store holds, as its own descriptor sees it: which one it is, by its
    /// device and inode, whatever name it has by now.
    pub(crate) fn itself(&self) -> rustix::io::Result<Entry> {
        Ok(Entry::of(&rustix::fs::fstat(&self.fd)?))
    }

    /// Add `bytes` to the end of `name`, making it with `first` in front when it is not there.
    pub(crate) fn append(&self, name: &str, first: &str, bytes: &[u8]) -> Result<(), String> {
        self.append_at(name, first, bytes, new_file())
            .map_err(|failed| self.said_of(name, failed))
    }

    /// [`Store::append`], a new file made with `mode` (before the umask), answering what went
    /// wrong as a [`Failed`].
    pub(crate) fn append_at(
        &self,
        name: &str,
        first: &str,
        bytes: &[u8],
        mode: Mode,
    ) -> Result<(), Failed> {
        let mut whole = first.as_bytes().to_vec();
        whole.extend_from_slice(bytes);
        if self.create_at(name, &whole, mode)? {
            return Ok(());
        }
        if let Some(entry) = self.entry(name).map_err(Failed::Refused)?
            && !entry.plain()
        {
            return Err(Failed::Refused(self.not_plain(name, entry.kind)));
        }
        // Non-blocking: a FIFO planted at the name must never hold the call, and the store's
        // lock with it, waiting for a reader.
        let flags =
            OFlags::WRONLY | OFlags::APPEND | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
        let fd = rustix::fs::openat(&self.fd, name, flags, Mode::empty()).map_err(|e| {
            if e == rustix::io::Errno::LOOP {
                Failed::Refused(self.outside(name))
            } else {
                Failed::Io(e.into())
            }
        })?;
        self.one_plain_file(&fd, name).map_err(Failed::Refused)?;
        std::fs::File::from(fd).write_all(bytes).map_err(Failed::Io)
    }

    /// Replace `name` whole with `bytes`, or make it: written beside it, flushed, then renamed
    /// over it, both within the held store, as [`crate::rewrite::replace`] writes by path. The
    /// file keeps its mode; a link or a file with another name at `name` is refused, never
    /// replaced, and so is a file somebody made read-only (`rewrite::Mode::Kept`).
    pub(crate) fn replace(&self, name: &str, bytes: &[u8]) -> Result<(), String> {
        self.replace_at(name, bytes)
            .map_err(|failed| self.said_of(name, failed))
    }

    /// [`Store::replace`], answering what went wrong as a [`Failed`].
    pub(crate) fn replace_at(&self, name: &str, bytes: &[u8]) -> Result<(), Failed> {
        // The mode the file has, kept; a new file's is the umask's answer, as a by-path
        // `rewrite::replace` leaves it.
        let kept = match self.entry(name).map_err(Failed::Refused)? {
            Some(entry) if !entry.plain() => {
                return Err(Failed::Refused(self.not_plain(name, entry.kind)));
            }
            Some(entry) if entry.mode & (Mode::WUSR | Mode::WGRP | Mode::WOTH) == Mode::empty() => {
                return Err(Failed::ReadOnly);
            }
            Some(entry) => Some(entry.mode),
            None => None,
        };
        let mode = kept.unwrap_or_else(new_file);
        let tmp = format!(
            "{}{name}.{}.{}.tmp",
            crate::rewrite::TEMP_PREFIX,
            std::process::id(),
            crate::workspaces::scratch_tag()
        );
        let flags =
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        let fd = rustix::fs::openat(&self.fd, tmp.as_str(), flags, mode)
            .map_err(|e| Failed::Io(e.into()))?;
        // The mode asked for is masked by the umask; a kept mode is the file's own.
        if let Some(mode) = kept {
            let _ = rustix::fs::fchmod(&fd, mode);
        }
        let mut file = std::fs::File::from(fd);
        let written = file.write_all(bytes).and_then(|()| file.sync_all());
        drop(file);
        if let Err(e) = written {
            let _ = rustix::fs::unlinkat(&self.fd, tmp.as_str(), AtFlags::empty());
            return Err(Failed::Io(e));
        }
        #[cfg(test)]
        if let Err(e) =
            crate::rewrite::hook::before_rename(std::path::Path::new(name), tmp.as_ref())
        {
            let _ = rustix::fs::unlinkat(&self.fd, tmp.as_str(), AtFlags::empty());
            return Err(Failed::Io(e));
        }
        rustix::fs::renameat(&self.fd, tmp.as_str(), &self.fd, name).map_err(|e| {
            let _ = rustix::fs::unlinkat(&self.fd, tmp.as_str(), AtFlags::empty());
            Failed::Io(e.into())
        })?;
        let _ = rustix::fs::fsync(&self.fd);
        Ok(())
    }

    /// Write `bytes` as `name` whole, made beside it and renamed into place, when nothing is
    /// at `name`. `false`, writing nothing, when something is.
    ///
    /// **Only exclusive under the store's lock** ([`Store::lock`]): it looks, then renames, so
    /// two writers that do not take turns can both find the name free and the second replaces
    /// the first. Every caller holds the lock across the call. Nothing it does follows a link
    /// either way: one planted after the look is refused by [`Store::replace`], or replaced.
    pub(crate) fn create_whole(&self, name: &str, bytes: &[u8]) -> Result<bool, String> {
        if self.entry(name)?.is_some() {
            return Ok(false);
        }
        self.replace(name, bytes)?;
        Ok(true)
    }

    /// Unlink `name` from the store.
    pub(crate) fn remove(&self, name: &str) -> Result<(), String> {
        rustix::fs::unlinkat(&self.fd, name, AtFlags::empty()).map_err(|e| self.failed(e))
    }

    /// This store, named in a sentence as `said`, and a link in it as reaching outside
    /// `within` — for a store held from the project's root that is not the project's own,
    /// such as a persona's memory (KN-3).
    pub(crate) fn named(mut self, said: String, within: String) -> Self {
        self.said = said;
        self.within = within;
        self
    }

    /// Move `name` from this store to `to` in `into`, never over anything: `Ok(false)`, moving
    /// nothing, when something is at `to` already.
    ///
    /// The kernel's no-replace rename where there is one (`renameat2(RENAME_NOREPLACE)` on
    /// Linux, `renameatx_np(RENAME_EXCL)` on macOS), so a file a writer that does not take the
    /// store's lock planted at `to` after the caller looked is refused rather than replaced. A
    /// filesystem that does not have it is renamed onto plainly, after a look (`renameat`):
    /// only exclusive under the store's lock, which every caller holds. A writer with no lock
    /// to take, such as the person's own workspace files, uses [`Store::rename_only_into_new`].
    pub(crate) fn rename_into_new(
        &self,
        name: &str,
        into: &Store,
        to: &str,
    ) -> Result<bool, String> {
        if let Some(moved) = self.renamed_into_new(name, into, to)? {
            return Ok(moved);
        }
        if into.entry(to)?.is_some() {
            return Ok(false);
        }
        self.rename_into(name, into, to)?;
        Ok(true)
    }

    /// As [`Store::rename_into_new`], and refused, moving nothing, on a filesystem with no
    /// no-replace rename (NFS, some FUSE and SMB mounts): a look and a rename could replace
    /// what another writer put at `to` between the two.
    pub(crate) fn rename_only_into_new(
        &self,
        name: &str,
        into: &Store,
        to: &str,
    ) -> Result<bool, String> {
        self.renamed_into_new(name, into, to)?.ok_or_else(|| {
            self.failed(
                "its disk cannot rename without the chance of replacing a file, so nothing \
                 was renamed",
            )
        })
    }

    /// The kernel's no-replace rename of `name` to `to` in `into`: whether it moved, or `None`
    /// when the filesystem (or the system) has none.
    fn renamed_into_new(&self, name: &str, into: &Store, to: &str) -> Result<Option<bool>, String> {
        #[cfg(any(
            target_os = "linux",
            target_os = "android",
            target_os = "macos",
            target_os = "ios"
        ))]
        match no_replace_rename(&self.fd, name, &into.fd, to) {
            Ok(()) => Ok(Some(true)),
            Err(rustix::io::Errno::EXIST) => Ok(Some(false)),
            Err(
                rustix::io::Errno::INVAL | rustix::io::Errno::NOSYS | rustix::io::Errno::NOTSUP,
            ) => Ok(None),
            Err(e) => Err(self.failed(e)),
        }
        #[cfg(not(any(
            target_os = "linux",
            target_os = "android",
            target_os = "macos",
            target_os = "ios"
        )))]
        {
            let _ = (name, into, to);
            Ok(None)
        }
    }

    /// Move `name` from this store to `to` in `into`, another store held the same way.
    pub(crate) fn rename_into(&self, name: &str, into: &Store, to: &str) -> Result<(), String> {
        rustix::fs::renameat(&self.fd, name, &into.fd, to).map_err(|e| self.failed(e))
    }

    /// Swap `name` in this store and `to` in `into`, in one step: each is at the other's name
    /// then. The filesystem's refusal as it gave it, and nothing moved, where one is not there
    /// (`NOENT`) or the filesystem has no such rename.
    pub(crate) fn exchange(&self, name: &str, into: &Store, to: &str) -> rustix::io::Result<()> {
        let swap = rustix::fs::RenameFlags::EXCHANGE;
        rustix::fs::renameat_with(&self.fd, name, &into.fd, to, swap)
    }

    /// Remove the empty directory `name` directly in this store, never through a link.
    pub(crate) fn remove_dir(&self, name: &str) -> rustix::io::Result<()> {
        rustix::fs::unlinkat(&self.fd, name, AtFlags::REMOVEDIR)
    }

    /// Flush this store's directory itself: which names are in it.
    pub(crate) fn sync(&self) -> std::io::Result<()> {
        std::fs::File::from(self.fd.try_clone()?).sync_all()
    }

    /// Whether `fd` is a plain file with one name.
    fn one_plain_file(&self, fd: &OwnedFd, name: &str) -> Result<(), String> {
        let stat = rustix::fs::fstat(fd).map_err(|e| self.failed(e))?;
        let kind = FileType::from_raw_mode(stat.st_mode);
        if kind != FileType::RegularFile || stat.st_nlink > 1 {
            return Err(self.not_plain(name, kind));
        }
        Ok(())
    }

    /// The sentence for `name` in this store being a link.
    pub(crate) fn outside(&self, name: &str) -> String {
        reaches_outside(&self.said, &self.within, &self.below, Some(name))
    }

    /// The sentence for `name`, of `kind`, not being a plain file: a link (or a file with
    /// another name) reaches outside; anything else is said for what it is.
    pub(crate) fn not_plain(&self, name: &str, kind: FileType) -> String {
        match kind {
            FileType::Symlink | FileType::RegularFile => self.outside(name),
            FileType::Directory => format!(
                "{} holds {}/{name}, which is a directory, so nothing was done",
                self.said, self.below
            ),
            _ => format!(
                "{} holds {}/{name}, which is neither a file nor a directory, so nothing was done",
                self.said, self.below
            ),
        }
    }

    /// A [`Failed`] as this store's sentence: what [`Store::replace`], [`Store::create`] and
    /// [`Store::append`] have always answered.
    fn said_of(&self, name: &str, failed: Failed) -> String {
        match failed {
            Failed::Refused(why) => why,
            Failed::ReadOnly => format!("{}/{name} is read-only", self.below),
            Failed::Io(e) => self.failed(e),
        }
    }

    fn failed(&self, e: impl std::fmt::Display) -> String {
        format!("{} could not be used: {e}", self.said)
    }
}

#[cfg(test)]
thread_local! {
    /// Whether a test has this thread's no-replace rename answer as a filesystem without one.
    static NO_NOREPLACE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Run `f` with this thread's no-replace renames answered as by a filesystem that has none
/// (`ENOTSUP`, as NFS and some FUSE and SMB mounts answer): a test's fault.
#[cfg(test)]
pub(crate) fn without_no_replace_rename<T>(f: impl FnOnce() -> T) -> T {
    NO_NOREPLACE.with(|on| on.set(true));
    let done = f();
    NO_NOREPLACE.with(|on| on.set(false));
    done
}

/// `renameat2(RENAME_NOREPLACE)` on Linux, `renameatx_np(RENAME_EXCL)` on macOS.
#[cfg(any(
    target_os = "linux",
    target_os = "android",
    target_os = "macos",
    target_os = "ios"
))]
fn no_replace_rename(
    from: &OwnedFd,
    name: &str,
    into: &OwnedFd,
    to: &str,
) -> rustix::io::Result<()> {
    #[cfg(test)]
    if NO_NOREPLACE.with(std::cell::Cell::get) {
        return Err(rustix::io::Errno::NOTSUP);
    }
    rustix::fs::renameat_with(from, name, into, to, rustix::fs::RenameFlags::NOREPLACE)
}

/// The directory `place` names in the project at `root`: the root itself, opened as it is
/// named, or `workspaces/<ws>` opened from it one component at a time without following a
/// link, and made on the way as `make` says ([`Make::All`]). `Ok(None)` for a workspace that is
/// not there and is not to be made.
fn walk(
    root: &std::path::Path,
    place: &Place,
    make: Make,
    who: Who,
) -> Result<Option<OwnedFd>, Unheld> {
    let dir = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC;
    let step = dir | OFlags::NOFOLLOW;
    // The root is the project, named by the environment or the operator, not by anything a
    // chat can plant: it is opened as it is named.
    let mut fd = rustix::fs::open(root, dir, Mode::empty())
        .map_err(|e| format!("the project cannot be opened: {e}"))?;
    if let Place::Workspace(ws) = place {
        // A tool takes only a name charter would give a workspace. The operator's commands
        // read whatever a chat made under `workspaces/` (`doctor`, #353), but still only one
        // plain name, never a path.
        let one_name = !ws.is_empty() && !ws.contains('/') && ws != "." && ws != "..";
        if !one_name || (who == Who::Chat && !crate::contain::workspace_name_ok(ws)) {
            return Err(format!("'{ws}' is not a workspace's name").into());
        }
        for (component, named) in [("workspaces", "the workspaces"), (ws.as_str(), ws)] {
            let opened = match rustix::fs::openat(&fd, component, step, Mode::empty()) {
                Err(rustix::io::Errno::NOENT) if make == Make::All => {
                    match rustix::fs::mkdirat(&fd, component, new_dir()) {
                        Ok(()) | Err(rustix::io::Errno::EXIST) => {}
                        Err(e) => return Err(format!("{named} cannot be made: {e}").into()),
                    }
                    rustix::fs::openat(&fd, component, step, Mode::empty())
                }
                opened => opened,
            };
            fd = match opened {
                Ok(fd) => fd,
                Err(rustix::io::Errno::NOENT) if make == Make::Nothing => return Ok(None),
                Err(rustix::io::Errno::NOENT) => {
                    return Err(format!("no workspace '{ws}'").into());
                }
                Err(e) => {
                    let why = format!("{named} cannot be opened without following a link ({e})");
                    return Err(unopened(e, || why.clone(), why.clone()));
                }
            };
        }
    }
    Ok(Some(fd))
}

/// The entries of the directory `fd` holds, `.` and `..` left out, each with its own type as
/// `lstat` gives it, and a regular file with more than one name read as a link.
fn entries(fd: rustix::fd::BorrowedFd<'_>) -> rustix::io::Result<Vec<(String, FileType)>> {
    Ok(listed(fd)?
        .into_iter()
        .map(|(name, entry)| (name, kind_of(&entry)))
        .collect())
}

/// Every entry directly in the directory `fd` holds, each with what its one `lstat` said: the
/// listing [`entries`] and [`Store::file_entries`] both read, so a reader that needs a file's
/// size or link count does not ask the filesystem a second time (#5486).
fn listed(fd: rustix::fd::BorrowedFd<'_>) -> rustix::io::Result<Vec<(String, Entry)>> {
    let mut names = Vec::new();
    let mut dir = rustix::fs::Dir::read_from(fd)?;
    while let Some(entry) = dir.read() {
        let entry = entry?;
        let Ok(name) = entry.file_name().to_str() else {
            // A name charter could not have written, and cannot say: refused as unreadable.
            return Err(rustix::io::Errno::ILSEQ);
        };
        if name == "." || name == ".." {
            continue;
        }
        names.push(name.to_owned());
    }
    stats(fd, names)
}

/// An entry's type as a reader takes it: a regular file with another name is a link.
fn kind_of(entry: &Entry) -> FileType {
    if entry.kind == FileType::RegularFile && entry.links > 1 {
        FileType::Symlink
    } else {
        entry.kind
    }
}

/// Each of `names` in the directory `fd` holds with its `lstat`. A name that is no longer
/// there is left out: the listing named it, and an edit's rename took it away before it was
/// looked at, which is not a store that cannot be read.
fn stats(
    fd: rustix::fd::BorrowedFd<'_>,
    names: impl IntoIterator<Item = String>,
) -> rustix::io::Result<Vec<(String, Entry)>> {
    let mut out = Vec::new();
    for name in names {
        let stat = match rustix::fs::statat(fd, name.as_str(), AtFlags::SYMLINK_NOFOLLOW) {
            Ok(stat) => stat,
            Err(rustix::io::Errno::NOENT) => continue,
            Err(e) => return Err(e),
        };
        out.push((name, Entry::of(&stat)));
    }
    Ok(out)
}

/// What a store may not hold, for the MCP tools.
enum Odd {
    /// A symbolic link, a file with more than one name, an entry that cannot be looked at, or
    /// a tree deeper than [`DEEPEST`]: each a way out of the workspace.
    Link(String),
    /// A FIFO, a socket or a device, which charter never writes and a read or an append could
    /// wait on for ever.
    NotAFile(String),
}

/// The first entry under the directory `fd` holds that the store may not hold, as a path
/// below the store.
fn odd_inside(fd: rustix::fd::BorrowedFd<'_>, below: &str, depth: usize) -> Option<Odd> {
    let here = |name: &str| {
        if below.is_empty() {
            name.to_owned()
        } else {
            format!("{below}/{name}")
        }
    };
    let Ok(found) = entries(fd) else {
        return Some(Odd::Link(if below.is_empty() {
            ".".to_owned()
        } else {
            below.to_owned()
        }));
    };
    for (name, kind) in found {
        match kind {
            FileType::RegularFile => {}
            FileType::Symlink => return Some(Odd::Link(here(&name))),
            FileType::Directory => {
                if depth >= DEEPEST {
                    return Some(Odd::Link(here(&name)));
                }
                let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
                let Ok(child) = rustix::fs::openat(fd, name.as_str(), flags, Mode::empty()) else {
                    return Some(Odd::Link(here(&name)));
                };
                if let Some(odd) = odd_inside(child.as_fd(), &here(&name), depth + 1) {
                    return Some(odd);
                }
            }
            _ => return Some(Odd::NotAFile(here(&name))),
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #1316: a store kept locked ([`Store::locked`]) lets go when it is dropped, though a
    /// program started meanwhile keeps a copy of its descriptor — here as its stdin, for as
    /// long as it sleeps — so the next writer is not kept waiting and refused.
    #[test]
    fn a_store_kept_locked_lets_go_when_dropped_though_a_child_keeps_a_copy_of_it() {
        let root = tempfile::tempdir().unwrap();
        let place = Place::Workspace("alpha".to_owned());
        let hold = || {
            Store::hold(root.path(), &place, "memory", Make::All, Who::Operator)
                .unwrap()
                .expect("the store")
        };
        let store = hold();
        let copy = rustix::io::fcntl_dupfd_cloexec(&store.fd, 0).unwrap();
        let locked = store.locked().expect("locked");
        let mut child = crate::forklock::spawn(
            std::process::Command::new("sleep")
                .arg("30")
                .stdin(std::process::Stdio::from(copy)),
        )
        .unwrap();

        drop(locked);
        let again = hold();
        let next = again.lock().map(drop);
        let _ = child.kill();
        let _ = child.wait();

        assert!(next.is_ok(), "the lock outlived its store: {next:?}");
    }

    /// **A store's lock is held on an open file of its own** (#5559), not on the store's
    /// descriptor: a wait it gave up leaves a thread queued on the file it waited on, which
    /// must never be the one a later lock of the same store is taken on.
    #[test]
    fn a_stores_lock_is_held_on_a_file_of_its_own_not_the_stores() {
        let root = tempfile::tempdir().unwrap();
        let place = Place::Workspace("alpha".to_owned());
        let store = Store::hold(root.path(), &place, "memory", Make::All, Who::Operator)
            .unwrap()
            .expect("the store");
        let held = store.lock().expect("locked");

        let asked_on_the_store =
            rustix::fs::flock(&store.fd, FlockOperation::NonBlockingLockExclusive);
        assert!(
            asked_on_the_store.is_err(),
            "the store's own file holds the lock"
        );
        drop(held);
        assert!(rustix::fs::flock(&store.fd, FlockOperation::NonBlockingLockExclusive).is_ok());
    }

    /// **A store held whole is locked again at once, and stays held** (#5572): the chat tools
    /// hold a store locked for as long as they use it ([`Store::open`]), and a write within
    /// takes its lock again ([`Store::lock`]). On an open file of its own, that waited on its
    /// own holder and was refused as busy after 5 s.
    #[test]
    fn a_store_held_whole_is_locked_again_at_once_and_stays_held() {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("workspaces/alpha")).unwrap();
        let place = Place::Workspace("alpha".to_owned());
        let store = Store::open(root.path(), &place, "todos", true)
            .unwrap()
            .expect("the store");

        let again = store.lock_within(std::time::Duration::from_millis(100));
        assert!(again.is_ok(), "{:?}", again.err());
        drop(again);
        let other = std::fs::File::open(root.path().join("workspaces/alpha/todos")).unwrap();
        assert!(
            rustix::fs::flock(&other, FlockOperation::NonBlockingLockExclusive).is_err(),
            "the hold ended with the lock taken within it"
        );
    }

    /// **A store held only to read is never taken as held whole** (#9518): its shared hold
    /// lets another reader in, so a [`Store::lock`] of it is refused at once, never answered as
    /// if it held the store exclusively.
    #[test]
    fn a_store_held_to_read_is_refused_a_lock_to_write() {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("workspaces/alpha/todos")).unwrap();
        let place = Place::Workspace("alpha".to_owned());
        let store = Store::open_to_read(root.path(), &place, "todos")
            .unwrap()
            .expect("the store");
        let other = std::fs::File::open(root.path().join("workspaces/alpha/todos")).unwrap();
        assert!(
            rustix::fs::flock(&other, FlockOperation::NonBlockingLockShared).is_ok(),
            "another reader is let in"
        );

        let refused = store
            .lock_within(std::time::Duration::from_millis(100))
            .map(drop);
        assert!(
            refused
                .as_ref()
                .is_err_and(|e| e.contains("held only to read")),
            "{refused:?}"
        );
    }

    /// An entry the listing named and that went before it was looked at (an edit's temporary
    /// file renamed over its memory, between the read of the directory and its `lstat`) is not
    /// in the store, and does not make the whole store unreadable.
    #[test]
    fn an_entry_that_went_between_the_listing_and_its_look_is_left_out() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("there.md"), "here\n").unwrap();
        let fd = rustix::fs::open(
            root.path(),
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .unwrap();

        let found = stats(fd.as_fd(), ["gone.md".to_owned(), "there.md".to_owned()]);

        assert_eq!(
            found
                .unwrap()
                .iter()
                .map(|(name, entry)| (name.as_str(), kind_of(entry)))
                .collect::<Vec<_>>(),
            vec![("there.md", FileType::RegularFile)]
        );
    }
}
