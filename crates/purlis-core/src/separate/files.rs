// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **How one object file is given to a repo of its own**: copied beside the objects, made sure of,
//! and put in place in one step.
//!
//! Every copy is first in a folder of the object folder named as git names its own unfinished ones
//! (`tmp_objdir-…`). git reads no object there, and its own prune removes one left behind; so does
//! the next look ([`clear_staging`]). Nothing is written at a path git reads but by a rename.

use std::io::{self, Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use rustix::fs::{CWD, RenameFlags, renameat_with};
use rustix::io::Errno;

use super::Why;
use crate::worktree::git;

/// What a staging folder's name begins with.
const STAGING: &str = "tmp_objdir-purlis-";

/// How much is copied between two looks at whether to stop.
const CHUNK: usize = 1024 * 1024;

/// How long git may take to check one pack: it reads all of it.
const CHECK_AT_MOST: Duration = Duration::from_secs(30 * 60);

/// **Why a repo was not separated now.** The repo is whole either way.
#[derive(Debug)]
pub(super) enum Stopped {
    /// Another look may manage it.
    Later(String),
    Left(Why, u64),
}

impl From<io::Error> for Stopped {
    fn from(why: io::Error) -> Self {
        match why.kind() {
            io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => Self::Left(Why::NoRoom, 0),
            _ => Self::Later(why.to_string()),
        }
    }
}

/// Which file is at a path: its device and its inode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Id(u64, u64);

impl Id {
    pub(super) fn of(meta: &std::fs::Metadata) -> Self {
        Self(meta.dev(), meta.ino())
    }
}

/// Whether `path` is a folder itself, and no link to one.
pub(super) fn is_folder(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir())
}

pub(super) fn size(path: &Path) -> io::Result<u64> {
    std::fs::symlink_metadata(path).map(|meta| meta.len())
}

pub(super) fn sync_folder(folder: &Path) -> io::Result<()> {
    std::fs::File::open(folder)?.sync_all()
}

/// Every file below `folder`, following no link. A folder that went meanwhile holds none.
pub(super) fn below(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    let mut folders = vec![folder.to_path_buf()];
    while let Some(folder) = folders.pop() {
        let entries = match std::fs::read_dir(&folder) {
            Ok(entries) => entries,
            Err(why) if why.kind() == io::ErrorKind::NotFound => continue,
            Err(why) => return Err(why),
        };
        for entry in entries {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                folders.push(entry.path());
            } else {
                found.push(entry.path());
            }
        }
    }
    Ok(found)
}

/// What a file of an object folder holds, by its path there.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Holds {
    /// Objects, or what a commit-graph split over two repositories needs.
    Objects,
    /// Nothing that is missed: an index of others, or a file git makes anew.
    Nothing,
    /// A pack that says others lack objects ([partial clones]).
    ///
    /// [partial clones]: https://git-scm.com/docs/partial-clone
    SomeOnly,
    /// A name this code does not know.
    Unknown,
}

/// What the file at `rel` in an object folder holds.
pub(super) fn holds_objects(rel: &Path) -> Holds {
    let Some(rel) = rel.to_str() else {
        return Holds::Unknown;
    };
    let hex = |text: &str, long: usize| {
        text.len() == long && text.bytes().all(|byte| byte.is_ascii_hexdigit())
    };
    let parts: Vec<&str> = rel.split('/').collect();
    match parts[..] {
        ["pack", name] => match name.rsplit_once('.') {
            _ if name.starts_with("tmp_") || name.starts_with(".tmp-") => Holds::Nothing,
            Some((_, "pack" | "idx" | "rev")) if name.starts_with("pack-") => Holds::Objects,
            Some((_, "promisor")) => Holds::SomeOnly,
            _ => Holds::Nothing,
        },
        ["info", "commit-graphs", name] if name.ends_with(".graph") => Holds::Objects,
        ["info", ..] => Holds::Nothing,
        [fan, rest] if hex(fan, 2) && hex(rest, 38) => Holds::Objects,
        [fan, rest] if hex(fan, 2) && hex(rest, 62) => Holds::Unknown,
        _ => Holds::Nothing,
    }
}

/// `files`, each pack's index after the pack: git knows a pack by its index.
pub(super) fn indexes_last<'a>(files: impl Iterator<Item = &'a PathBuf>) -> Vec<&'a PathBuf> {
    let (mut first, indexes): (Vec<_>, Vec<_>) =
        files.partition(|rel| rel.extension().is_none_or(|kind| kind != "idx"));
    first.extend(indexes);
    first
}

/// Removes every staging folder an earlier look left in `objects`. Whoever calls holds the
/// project's [`super::LOCK_FILE`], so none is in use.
pub(super) fn clear_staging(objects: &Path) -> io::Result<()> {
    for entry in std::fs::read_dir(objects)? {
        let entry = entry?;
        if entry.file_name().to_string_lossy().starts_with(STAGING) && is_folder(&entry.path()) {
            std::fs::remove_dir_all(entry.path())?;
        }
    }
    Ok(())
}

/// **A staging folder**, gone when dropped.
pub(super) struct Staging(tempfile::TempDir);

impl Staging {
    pub(super) fn new(objects: &Path) -> io::Result<Self> {
        tempfile::Builder::new()
            .prefix(STAGING)
            .tempdir_in(objects)
            .map(Self)
    }

    fn at(&self, rel: &Path) -> PathBuf {
        self.0.path().join(rel)
    }

    /// **Copies `from` to `rel` here**, with its mode and its time, which git's prune goes by,
    /// and reads both again to see they are the same.
    pub(super) fn copy(
        &self,
        from: &Path,
        rel: &Path,
        stopped: &dyn Fn() -> bool,
    ) -> Result<(), Stopped> {
        let to = self.at(rel);
        if let Some(folder) = to.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let open = || {
            crate::sandbox::arrived::open_regular(from)
                .ok_or_else(|| Stopped::Later(format!("{} went meanwhile", from.display())))
        };
        let mut source = open()?;
        let meta = source.metadata()?;
        let mut copy = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&to)?;
        let mut chunk = vec![0; CHUNK];
        loop {
            if stopped() {
                return Err(Stopped::Later("purlis is stopping".into()));
            }
            let read = source.read(&mut chunk)?;
            if read == 0 {
                break;
            }
            copy.write_all(&chunk[..read])?;
        }
        copy.set_modified(meta.modified()?)?;
        copy.set_permissions(meta.permissions())?;
        copy.sync_all()?;
        drop(copy);
        if same(&mut open()?, &mut std::fs::File::open(&to)?, stopped)? {
            Ok(())
        } else {
            Err(Stopped::Later(format!(
                "the copy of {} is not the same",
                from.display()
            )))
        }
    }

    /// **Checks every object here by its own hash**: git checks each pack whole, gitoxide each
    /// loose object.
    pub(super) fn check(&self, repo: &Path, stopped: &dyn Fn() -> bool) -> Result<(), Stopped> {
        let broken = || Stopped::Left(Why::FolderBroken, 0);
        for file in below(&self.at(Path::new("pack")))? {
            if stopped() {
                return Err(Stopped::Later("purlis is stopping".into()));
            }
            let Some(kind) = file.extension() else {
                continue;
            };
            // A pack and its index are one thing, and half of one holds nothing.
            let other = match kind.to_str() {
                Some("idx") => "pack",
                Some("pack") => "idx",
                _ => continue,
            };
            if !file.with_extension(other).is_file() {
                return Err(broken());
            }
            if kind == "idx" {
                let index = file.display().to_string();
                let said = git::run(repo, &["verify-pack", "--", &index], CHECK_AT_MOST)
                    .map_err(|why| Stopped::Later(why.to_string()))?;
                match said.code {
                    Some(0) => {}
                    Some(_) => return Err(broken()),
                    None => return Err(Stopped::Later("git's check did not end".into())),
                }
            }
        }
        gix::odb::loose::Store::at(self.0.path(), gix::hash::Kind::Sha1)
            .verify_integrity(&mut gix::progress::Discard, &AtomicBool::new(false))
            .map(drop)
            .map_err(|_| broken())
    }

    /// Puts `rel` into `objects`, unless a file of that name is there: a name says what is in it.
    pub(super) fn place(&self, rel: &Path, objects: &Path) -> Result<(), Stopped> {
        let to = objects.join(rel);
        let Some(folder) = to.parent() else {
            return Ok(());
        };
        std::fs::create_dir_all(folder)?;
        match renameat_with(CWD, self.at(rel), CWD, &to, RenameFlags::NOREPLACE) {
            Ok(()) => Ok(sync_folder(folder)?),
            Err(Errno::EXIST) => Ok(()),
            Err(why) => Err(no_such_step(why)),
        }
    }

    /// **Swaps the file at `to`, which is `was`, for its copy here, in one step.** A rename would
    /// bring back a pack that git removed meanwhile; an exchange of a file that went fails, and
    /// then nothing is done.
    pub(super) fn swap(&self, rel: &Path, to: &Path, was: Id) -> Result<(), Stopped> {
        let copy = self.at(rel);
        let exchange = || renameat_with(CWD, &copy, CWD, to, RenameFlags::EXCHANGE);
        match exchange() {
            Ok(()) => {}
            Err(Errno::NOENT) => return Ok(()),
            Err(why) => return Err(no_such_step(why)),
        }
        if Id::of(&std::fs::symlink_metadata(&copy)?) != was {
            // Another file had come to that name: it goes back.
            exchange().map_err(io::Error::from)?;
            return Err(Stopped::Later("git moved its files meanwhile".into()));
        }
        if let Some(folder) = to.parent() {
            sync_folder(folder)?;
        }
        std::fs::remove_file(&copy)?;
        Ok(())
    }
}

/// A rename the disk refused: for good where it has no such step.
fn no_such_step(why: Errno) -> Stopped {
    if [Errno::INVAL, Errno::NOSYS, Errno::NOTSUP, Errno::OPNOTSUPP].contains(&why) {
        Stopped::Left(Why::DiskCannotSwap, 0)
    } else {
        io::Error::from(why).into()
    }
}

/// Whether two files read the same to their end.
fn same(
    one: &mut std::fs::File,
    other: &mut std::fs::File,
    stopped: &dyn Fn() -> bool,
) -> Result<bool, Stopped> {
    let (mut ours, mut theirs) = (Vec::with_capacity(CHUNK), Vec::with_capacity(CHUNK));
    loop {
        if stopped() {
            return Err(Stopped::Later("purlis is stopping".into()));
        }
        ours.clear();
        theirs.clear();
        Read::take(&mut *one, CHUNK as u64).read_to_end(&mut ours)?;
        Read::take(&mut *other, CHUNK as u64).read_to_end(&mut theirs)?;
        if ours != theirs {
            return Ok(false);
        }
        if ours.is_empty() {
            return Ok(true);
        }
    }
}
