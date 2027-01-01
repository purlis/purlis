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

use rustix::fs::{CWD, RenameFlags, renameat_with};
use rustix::io::Errno;

use super::Why;

/// What a staging folder's name begins with.
const STAGING: &str = "tmp_objdir-purlis-";

/// How much is copied between two looks at whether to stop.
const CHUNK: usize = 1024 * 1024;

/// **Why a repo was not separated now.** The repo is whole either way.
#[derive(Debug)]
pub(super) enum Stopped {
    /// Another look may manage it.
    Later(String),
    Left(Why, u64),
}

impl Stopped {
    /// This, where the whole repo needs `bytes`.
    pub(super) fn needing(self, bytes: u64) -> Self {
        match self {
            Self::Left(why, _) => Self::Left(why, bytes),
            later @ Self::Later(_) => later,
        }
    }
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

    /// **Swaps the file at `to`, which is `was`, for its copy here, in one step.** A rename would
    /// bring back a pack that git removed meanwhile; an exchange of a file that went fails, and
    /// then nothing is done. Answers whether it was swapped.
    pub(super) fn swap(&self, rel: &Path, to: &Path, was: Id) -> Result<bool, Stopped> {
        let copy = self.at(rel);
        let exchange = || renameat_with(CWD, &copy, CWD, to, RenameFlags::EXCHANGE);
        match exchange() {
            Ok(()) => {}
            Err(Errno::NOENT) => return Ok(false),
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
        Ok(true)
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
