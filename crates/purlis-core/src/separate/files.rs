// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **How one object file is given to a repo of its own**: copied beside the objects, made sure of,
//! and put in place in one step.
//!
//! **Every step works from held folders** ([`crate::held`]): the object folder is opened once, each
//! folder in it from there, and a file is listed, read, written, swapped and removed in the folder
//! that is held, with no link followed. Only files git itself names are taken ([`is_gits`]).
//!
//! Every copy is first in a folder of the object folder named as git names its own unfinished ones
//! (`tmp_objdir-…`). git reads no object there, and its own prune removes one left behind; so does
//! the next look ([`Objects::clear_staging`]). Nothing gets a name git reads but by a rename.

use std::io::{self, Read, Seek, Write};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::Path;

use rustix::fs::FileType;
use rustix::io::Errno;

use super::Why;
use crate::held::files::unheld;
use crate::held::{Entry, Store};

/// What a staging folder's name begins with.
const STAGING: &str = "tmp_objdir-purlis-";

/// How much is copied between two looks at whether to stop.
const CHUNK: usize = 1024 * 1024;

/// The most read of an `alternates` file.
const ALTERNATES: u64 = 64 * 1024;

/// **Why a repo was not separated now.** The repo is whole either way.
#[derive(Debug)]
pub(super) enum Stopped {
    /// Another look may manage it: why, in the Log's terms, and what exactly happened.
    Later(Why, String),
    Left(Why, u64),
}

impl Stopped {
    /// Something else works in the repo, or did meanwhile.
    pub(super) fn in_use(what: impl Into<String>) -> Self {
        Self::Later(Why::InUse, what.into())
    }

    /// This, where the whole repo needs `bytes`.
    pub(super) fn needing(self, bytes: u64) -> Self {
        match self {
            Self::Left(why, _) => Self::Left(why, bytes),
            later @ Self::Later(..) => later,
        }
    }
}

impl From<io::Error> for Stopped {
    fn from(why: io::Error) -> Self {
        match why.kind() {
            io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => Self::Left(Why::NoRoom, 0),
            _ => Self::Later(Why::CannotReadOrWrite, why.to_string()),
        }
    }
}

impl From<Errno> for Stopped {
    fn from(why: Errno) -> Self {
        io::Error::from(why).into()
    }
}

/// Which file is at a name: its device and its inode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Id(pub(super) u64, pub(super) u64);

impl Id {
    fn of(entry: &Entry) -> Self {
        Self(entry.dev, entry.ino)
    }
}

/// A file git keeps in an object folder.
#[derive(Debug, Clone)]
pub(super) struct ObjectFile {
    /// The folder it is in, below the object folder: `pack`, `info/commit-graphs`, `ab`.
    folder: String,
    name: String,
    pub(super) id: Id,
    /// How many names it has on its disk.
    pub(super) names: u64,
    pub(super) size: u64,
}

impl ObjectFile {
    /// Where it is below the object folder.
    pub(super) fn path(&self) -> String {
        format!("{}/{}", self.folder, self.name)
    }
}

/// Whether git gives a file in `folder` of its objects the name `name`: any name beside its packs
/// and its lists, and the rest of an object's id in a folder named by the first two digits.
fn is_gits(folder: &str, name: &str) -> bool {
    !is_fan_out(folder) || (matches!(name.len(), 38 | 62) && is_hex(name))
}

fn is_fan_out(folder: &str) -> bool {
    folder.len() == 2 && is_hex(folder)
}

fn is_hex(name: &str) -> bool {
    name.bytes()
        .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// **A repository's object folder, held.**
pub(super) struct Objects(Store);

impl Objects {
    /// The object folder in the held git folder `git`, and `None` where it has none.
    pub(super) fn of(git: &Store) -> io::Result<Option<Self>> {
        Ok(git.sub("objects", false).map_err(unheld)?.map(Self))
    }

    /// The object folder at `path`, opened as it is named.
    pub(super) fn at(path: &Path) -> io::Result<Self> {
        Store::project(path).map(Self).map_err(unheld)
    }

    /// The folder `below` this one, held: `None` where there is none, or a link to one.
    fn folder_below(&self, below: &str) -> io::Result<Option<Store>> {
        let mut held: Option<Store> = None;
        for name in below.split('/') {
            let from = held.as_ref().unwrap_or(&self.0);
            let is_folder = from
                .entry(name)
                .map_err(io::Error::other)?
                .is_some_and(|entry| entry.kind == FileType::Directory);
            if !is_folder {
                return Ok(None);
            }
            let Some(next) = from.sub(name, false).map_err(unheld)? else {
                return Ok(None);
            };
            held = Some(next);
        }
        Ok(held)
    }

    /// Every file git keeps here, by its own names for them.
    pub(super) fn files(&self) -> io::Result<Vec<ObjectFile>> {
        let fan_out = names(&self.0)?.into_iter().filter(|name| is_fan_out(name));
        let folders = [
            "pack",
            "pack/multi-pack-index.d",
            "info",
            "info/commit-graphs",
        ]
        .map(str::to_owned)
        .into_iter()
        .chain(fan_out);
        let mut found = Vec::new();
        for folder in folders {
            let Some(held) = self.folder_below(&folder)? else {
                continue;
            };
            for name in names(&held)? {
                if !is_gits(&folder, &name) {
                    continue;
                }
                if let Some(entry) = held.entry(&name).map_err(io::Error::other)?
                    && entry.kind == FileType::RegularFile
                {
                    found.push(ObjectFile {
                        folder: folder.clone(),
                        name,
                        id: Id::of(&entry),
                        names: entry.links,
                        size: entry.size,
                    });
                }
            }
        }
        Ok(found)
    }

    /// What its `alternates` file holds: nothing where there is none.
    pub(super) fn alternates(&self) -> io::Result<Vec<u8>> {
        let mut held = Vec::new();
        if let Some(info) = self.0.sub("info", false).map_err(unheld)?
            && let Some((file, entry)) = info.open_checked("alternates")?
        {
            if entry.kind != FileType::RegularFile {
                return Err(io::Error::other("its alternates is not a file"));
            }
            file.take(ALTERNATES).read_to_end(&mut held)?;
        }
        Ok(held)
    }

    /// Removes every staging folder an earlier look left here. Whoever calls holds the project's
    /// [`super::LOCK_FILE`], so none is in use.
    pub(super) fn clear_staging(&self) -> io::Result<()> {
        for name in names(&self.0)? {
            if name.starts_with(STAGING)
                && let Some(left) = self.folder_below(&name)?
            {
                clear(&self.0, &name, &left);
            }
        }
        Ok(())
    }

    /// A new staging folder here.
    pub(super) fn staging(&self) -> io::Result<Staging<'_>> {
        let name = format!("{STAGING}{}", crate::workspaces::scratch_tag());
        self.0.create_dir_new(&name)?;
        let held = self
            .0
            .sub(&name, false)
            .map_err(unheld)?
            .ok_or(io::ErrorKind::NotFound)?;
        Ok(Staging {
            objects: self,
            name,
            held,
        })
    }
}

/// The names in `held`. One that is no text is none of git's.
fn names(held: &Store) -> io::Result<Vec<String>> {
    held.names_within(usize::MAX)
        .ok_or_else(|| io::Error::other("a folder of its objects could not be read"))
}

/// Removes the staging folder `left`, which is `name` in `objects`, and the files in it.
fn clear(objects: &Store, name: &str, left: &Store) {
    for file in names(left).unwrap_or_default() {
        // A folder stays: no look makes one there.
        let _ = left.remove(&file);
    }
    if let Err(why) = objects.remove_dir(name) {
        tracing::info!("purlis: {name} is left in a repo's objects: {why}");
    }
}

/// **A staging folder**, gone when dropped. It holds one copy at a time.
pub(super) struct Staging<'a> {
    objects: &'a Objects,
    name: String,
    held: Store,
}

impl Drop for Staging<'_> {
    fn drop(&mut self) {
        clear(&self.objects.0, &self.name, &self.held);
    }
}

impl Staging<'_> {
    /// **Copies `file` here**, with its mode and its time, which git's prune goes by, and reads
    /// both again to see they are the same. `None` where that file is not at its name any more, as
    /// after git packed it away.
    pub(super) fn copy(
        &self,
        file: &ObjectFile,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Option<Copied<'_>>, Stopped> {
        let Some(folder) = self.objects.folder_below(&file.folder)? else {
            return Ok(None);
        };
        let Some((mut source, entry)) = folder.open_checked(&file.name)? else {
            return Ok(None);
        };
        if Id::of(&entry) != file.id {
            return Ok(None);
        }
        let meta = source.metadata()?;
        let mut copy = self.held.create_new(&file.name)?;
        let made = copy.metadata()?;
        let mut chunk = vec![0; CHUNK];
        loop {
            if stopped() {
                return Err(Stopped::in_use("purlis is stopping"));
            }
            let read = source.read(&mut chunk)?;
            if read == 0 {
                break;
            }
            copy.write_all(&chunk[..read])?;
        }
        copy.set_modified(meta.modified()?)?;
        copy.set_permissions(std::fs::Permissions::from_mode(meta.mode() & 0o777))?;
        copy.sync_all()?;
        drop(copy);
        let again = self.held.open_checked(&file.name)?;
        let Some((mut copy, _)) =
            again.filter(|(_, entry)| Id::of(entry) == Id(made.dev(), made.ino()))
        else {
            return Err(Stopped::in_use("its copy went meanwhile"));
        };
        source.rewind()?;
        if !same(&mut source, &mut copy, stopped)? {
            return Err(Stopped::in_use(format!(
                "the copy of {} is not the same",
                file.path()
            )));
        }
        Ok(Some(Copied {
            staging: &self.held,
            folder,
            file: file.clone(),
        }))
    }
}

/// **A file's copy, ready to take its place** in the folder the file was read from, still held.
pub(super) struct Copied<'a> {
    staging: &'a Store,
    folder: Store,
    file: ObjectFile,
}

impl Copied<'_> {
    /// **Swaps the file for its copy, in one step**, and removes the file's name here. A rename
    /// would bring back a pack that git removed meanwhile; an exchange of a file that went fails,
    /// and then nothing is done. Answers whether it was swapped.
    pub(super) fn swap(self) -> Result<bool, Stopped> {
        let name = &self.file.name;
        let exchange = || self.staging.exchange(name, &self.folder, name);
        match exchange() {
            Ok(()) => {}
            Err(Errno::NOENT) => {
                let _ = self.staging.remove(name);
                return Ok(false);
            }
            Err(why) => return Err(no_such_step(why)),
        }
        let was = self.staging.entry(name).map_err(io::Error::other)?;
        if was.is_none_or(|entry| Id::of(&entry) != self.file.id) {
            // Another file had come to that name: it goes back.
            exchange()?;
            return Err(Stopped::in_use("git moved its files meanwhile"));
        }
        self.folder.sync()?;
        self.staging.remove(name).map_err(io::Error::other)?;
        Ok(true)
    }
}

/// A rename the disk refused: for good where it has no such step.
fn no_such_step(why: Errno) -> Stopped {
    if [Errno::INVAL, Errno::NOSYS, Errno::NOTSUP, Errno::OPNOTSUPP].contains(&why) {
        Stopped::Left(Why::DiskCannotSwap, 0)
    } else {
        why.into()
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
            return Err(Stopped::in_use("purlis is stopping"));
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
