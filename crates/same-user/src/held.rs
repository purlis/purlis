// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A directory held by its descriptor, reached without a link** (A3a, #8146): a folder that is
//! not this user's alone to keep (a branch folder's parent, a project's state folder), opened one
//! part at a time from a folder already judged, each part `O_NOFOLLOW`, so a link put anywhere on
//! the way is refused by the kernel at the open and never followed. What is done in it after,
//! a listing, a rename out of it, opening a folder below it, is done through the descriptor, so a
//! folder put in its place by path is never the one acted on.
//!
//! Nothing here judges who owns the folder or who else may reach it: [`PrivateDirectory`] is for
//! that, and [`HeldDirectory::private_dir`] opens one below a held folder.

use std::fs::File;
use std::io;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Component, Path, PathBuf};

use nix::fcntl::OFlag;
use nix::sys::stat::Mode;

use super::{PrivateDirectory, plain_name, private_at, refused_open};

/// The flags every folder here is opened with: a directory, never through a link.
fn dir_flags() -> OFlag {
    OFlag::O_RDONLY | OFlag::O_DIRECTORY | OFlag::O_NOFOLLOW | OFlag::O_CLOEXEC
}

/// A directory held open by the one descriptor it was reached by (see the module).
#[derive(Debug)]
pub struct HeldDirectory {
    opened: File,
    path: PathBuf,
}

impl HeldDirectory {
    /// `anchor`, then each part of `below` in turn, every one opened `O_NOFOLLOW` through the
    /// descriptor of the one above it. `below` is relative and holds plain names only: `..`, `.`
    /// and a root are refused, as is a link anywhere, `anchor` itself included.
    pub fn open_below(anchor: &Path, below: &Path) -> io::Result<HeldDirectory> {
        let opened = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(nix::libc::O_NOFOLLOW | nix::libc::O_DIRECTORY | nix::libc::O_CLOEXEC)
            .open(anchor)
            .map_err(|err| refused_open(anchor, "a directory", err))?;
        let mut held = HeldDirectory {
            opened,
            path: anchor.to_path_buf(),
        };
        for part in below.components() {
            let Component::Normal(name) = part else {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    format!(
                        "{} is not a plain path below {}",
                        below.display(),
                        anchor.display()
                    ),
                ));
            };
            let name = name.to_str().ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("{} is not a name purlis spells", below.display()),
                )
            })?;
            held = held.open_dir(name)?;
        }
        Ok(held)
    }

    /// The folder `name` in this one, opened `O_NOFOLLOW` through this one's descriptor: a link
    /// there is refused, and so is anything not a directory, each with the system's own error
    /// (`ELOOP`, `ENOTDIR`), so a walk tells them from a folder it may not open.
    pub fn open_dir(&self, name: &str) -> io::Result<HeldDirectory> {
        plain_name(name)?;
        let path = self.path.join(name);
        let opened = nix::fcntl::openat(&self.opened, name, dir_flags(), Mode::empty())
            .map_err(io::Error::from)?;
        Ok(HeldDirectory {
            opened: File::from(opened),
            path,
        })
    }

    /// The folder `name` in this one as a [`PrivateDirectory`], with its checks, made where
    /// `make` and it is not there.
    pub fn private_dir(&self, name: &str, make: bool) -> io::Result<PrivateDirectory> {
        private_at(&self.opened, &self.path, name, make)
    }

    /// The device and inode of the folder held.
    pub fn identity(&self) -> io::Result<(u64, u64)> {
        let found = self.opened.metadata()?;
        Ok((found.dev(), found.ino()))
    }

    /// The names in this folder, `.` and `..` aside, listed through the held descriptor, sorted.
    /// A name that is not UTF-8 is an error, never passed by: a walk that skipped it would answer
    /// for less than the folder holds.
    pub fn names(&self) -> io::Result<Vec<String>> {
        names_of(&self.opened)
    }

    /// The path the folder was reached by, for what is said of it.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// **What `name` in this folder is, in full** (A3b.1's manifest walk): read through the
    /// held descriptor and never through a link (`AT_SYMLINK_NOFOLLOW`), so a link is recorded
    /// as itself. Its device, inode, kind, size, and change and modification times in
    /// nanoseconds.
    pub fn stat(&self, name: &str) -> io::Result<Stat> {
        plain_name(name)?;
        let found =
            nix::sys::stat::fstatat(&self.opened, name, nix::fcntl::AtFlags::AT_SYMLINK_NOFOLLOW)
                .map_err(io::Error::from)?;
        let kind = match nix::sys::stat::SFlag::from_bits_truncate(found.st_mode)
            & nix::sys::stat::SFlag::S_IFMT
        {
            nix::sys::stat::SFlag::S_IFDIR => EntryKind::Folder,
            nix::sys::stat::SFlag::S_IFREG => EntryKind::File,
            nix::sys::stat::SFlag::S_IFLNK => EntryKind::Link,
            _ => EntryKind::Other,
        };
        let ns = |secs: i64, nsec: i64| i128::from(secs) * 1_000_000_000 + i128::from(nsec);
        // As `MetadataExt` reads them: `st_dev` is `i32` on macOS and `u64` on Linux, and the
        // time fields' types differ by platform too.
        #[allow(clippy::unnecessary_cast, clippy::useless_conversion)]
        Ok(Stat {
            dev: found.st_dev as u64,
            ino: found.st_ino as u64,
            kind,
            size: found.st_size as u64,
            ctime_ns: ns(found.st_ctime as i64, found.st_ctime_nsec as i64),
            mtime_ns: ns(found.st_mtime as i64, found.st_mtime_nsec as i64),
            links: found.st_nlink as u64,
        })
    }

    /// **The file `name` in this folder, opened to read** through the held descriptor and never
    /// through a link: what tries the lock another program keeps there (a build's own). It never
    /// waits on what is there, and a link, or anything that is no regular file, is refused.
    pub fn open_file(&self, name: &str) -> io::Result<File> {
        plain_name(name)?;
        let flags = OFlag::O_RDONLY | OFlag::O_NOFOLLOW | OFlag::O_CLOEXEC | OFlag::O_NONBLOCK;
        let file = File::from(
            nix::fcntl::openat(&self.opened, name, flags, Mode::empty())
                .map_err(io::Error::from)?,
        );
        if !file.metadata()?.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{} is not a regular file", self.path.join(name).display()),
            ));
        }
        Ok(file)
    }

    /// **Unlinks `name` from this folder**, through the held descriptor: a link goes as itself,
    /// never what it points at, and a folder of that name is refused with the system's own
    /// error, never emptied.
    pub fn remove_file(&self, name: &str) -> io::Result<()> {
        plain_name(name)?;
        nix::unistd::unlinkat(&self.opened, name, nix::unistd::UnlinkatFlags::NoRemoveDir)
            .map_err(io::Error::from)
    }

    /// **Removes the empty folder `name` from this folder**, through the held descriptor: one
    /// with anything in it is the system's `ENOTEMPTY`, and a link of that name is refused.
    pub fn remove_dir(&self, name: &str) -> io::Result<()> {
        plain_name(name)?;
        nix::unistd::unlinkat(&self.opened, name, nix::unistd::UnlinkatFlags::RemoveDir)
            .map_err(io::Error::from)
    }

    /// **Makes the folder held writable by its owner** (`fchmod` on the held descriptor, its
    /// other bits kept): what a delete does once where an unlink in it answered `EACCES`. The
    /// mode it had, so a delete that stops can put it back ([`HeldDirectory::set_mode`]).
    pub fn make_writable(&self) -> io::Result<u32> {
        let was = self.opened.metadata()?.mode() & 0o7777;
        let mode = Mode::from_bits_truncate(was as nix::sys::stat::mode_t | Mode::S_IRWXU.bits());
        nix::sys::stat::fchmod(&self.opened, mode).map_err(io::Error::from)?;
        Ok(was)
    }

    /// **Sets the folder held to `mode`** (its permission bits, `fchmod` on the held
    /// descriptor): a mode [`HeldDirectory::make_writable`] answered, put back.
    pub fn set_mode(&self, mode: u32) -> io::Result<()> {
        nix::sys::stat::fchmod(
            &self.opened,
            Mode::from_bits_truncate((mode & 0o7777) as nix::sys::stat::mode_t),
        )
        .map_err(io::Error::from)
    }

    /// **Gives everything in this folder whose name is not UTF-8 a name that is**
    /// (`not-utf-8-<n>`, the first that is free), by a `renameat` within the held descriptor: a
    /// link is renamed as itself. For a folder that is being deleted, whose entries [`Self::names`]
    /// could not list otherwise.
    pub fn rename_to_utf8(&self) -> io::Result<()> {
        let mut listed = nix::dir::Dir::openat(&self.opened, ".", dir_flags(), Mode::empty())
            .map_err(io::Error::from)?;
        let mut odd = Vec::new();
        for entry in listed.iter() {
            let entry = entry.map_err(io::Error::from)?;
            if entry.file_name().to_str().is_err() {
                odd.push(entry.file_name().to_owned());
            }
        }
        let mut next = 0u64;
        for name in odd {
            let free = loop {
                let free = format!("not-utf-8-{next}");
                next += 1;
                match self.stat(&free) {
                    Err(why) if why.kind() == io::ErrorKind::NotFound => break free,
                    taken => {
                        taken?;
                    }
                }
            };
            nix::fcntl::renameat(&self.opened, name.as_c_str(), &self.opened, free.as_str())
                .map_err(io::Error::from)?;
        }
        Ok(())
    }

    pub(crate) fn fd(&self) -> &File {
        &self.opened
    }
}

impl PrivateDirectory {
    /// **Moves `name` out of `from` into this directory as `to`**, by one `renameat` between the
    /// two held descriptors: what moves is what is at `name` in the folder `from` holds, a link
    /// moved as itself and never followed. The system's own error comes back untouched, so a
    /// caller tells `EXDEV`, a move to another disk, by [`io::Error::raw_os_error`].
    pub fn rename_from(&self, from: &HeldDirectory, name: &str, to: &str) -> io::Result<()> {
        plain_name(name)?;
        plain_name(to)?;
        nix::fcntl::renameat(from.fd(), name, &self.opened, to).map_err(io::Error::from)
    }

    /// Whether this directory holds nothing, `.` and `..` aside, whatever its names are spelled in:
    /// listed through the held descriptor.
    pub fn is_empty(&self) -> io::Result<bool> {
        let mut listed = nix::dir::Dir::openat(&self.opened, ".", dir_flags(), Mode::empty())
            .map_err(io::Error::from)?;
        for entry in listed.iter() {
            let entry = entry.map_err(io::Error::from)?;
            let name = entry.file_name().to_bytes();
            if name != b"." && name != b".." {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// **Moves `name` out of this directory back into `to` as `to_name`**, by one rename between
    /// the two held descriptors that never replaces what stands at `to_name` (`RENAME_NOREPLACE`;
    /// `RENAME_EXCL` on macOS): what undoes [`PrivateDirectory::rename_from`]. Something there,
    /// even an empty folder made after any look at the name, answers `AlreadyExists` and nothing
    /// moves. A system without such a rename answers `Unsupported`, and nothing moves.
    pub fn rename_back(&self, name: &str, to: &HeldDirectory, to_name: &str) -> io::Result<()> {
        plain_name(name)?;
        plain_name(to_name)?;
        #[cfg(any(target_vendor = "apple", target_os = "linux", target_os = "android"))]
        {
            rustix::fs::renameat_with(
                &self.opened,
                name,
                to.fd(),
                to_name,
                rustix::fs::RenameFlags::NOREPLACE,
            )
            .map_err(io::Error::from)
        }
        #[cfg(not(any(target_vendor = "apple", target_os = "linux", target_os = "android")))]
        {
            let _ = to;
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "this system has no rename that never replaces",
            ))
        }
    }

    /// **What `name` in this directory is**, read through the held descriptor and never through
    /// a link (`AT_SYMLINK_NOFOLLOW`): a link is a link here, never what it points at.
    pub fn entry(&self, name: &str) -> io::Result<Entry> {
        plain_name(name)?;
        let found =
            nix::sys::stat::fstatat(&self.opened, name, nix::fcntl::AtFlags::AT_SYMLINK_NOFOLLOW)
                .map_err(io::Error::from)?;
        let kind = match nix::sys::stat::SFlag::from_bits_truncate(found.st_mode)
            & nix::sys::stat::SFlag::S_IFMT
        {
            nix::sys::stat::SFlag::S_IFDIR => EntryKind::Folder,
            nix::sys::stat::SFlag::S_IFREG => EntryKind::File,
            nix::sys::stat::SFlag::S_IFLNK => EntryKind::Link,
            _ => EntryKind::Other,
        };
        // As `MetadataExt::dev` and `ino` read them, so an entry compares with an identity read
        // from a descriptor: `st_dev` is `i32` on macOS and `u64` on Linux.
        #[allow(clippy::unnecessary_cast)]
        Ok(Entry {
            dev: found.st_dev as u64,
            ino: found.st_ino as u64,
            kind,
        })
    }

    /// Removes the empty folder `name` from this directory, relative to the held descriptor:
    /// one with anything in it is the system's `ENOTEMPTY`, and a link of that name is refused.
    pub fn remove_dir(&self, name: &str) -> io::Result<()> {
        plain_name(name)?;
        nix::unistd::unlinkat(&self.opened, name, nix::unistd::UnlinkatFlags::RemoveDir)
            .map_err(io::Error::from)
    }
}

/// **What a name in a held directory is** ([`PrivateDirectory::entry`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    /// Its device.
    pub dev: u64,
    /// Its inode.
    pub ino: u64,
    /// What sort of thing it is, itself and not through a link.
    pub kind: EntryKind,
}

/// **What a name in a held folder is, in full** ([`HeldDirectory::stat`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stat {
    pub dev: u64,
    pub ino: u64,
    pub kind: EntryKind,
    pub size: u64,
    /// Its change time, in nanoseconds since the epoch.
    pub ctime_ns: i128,
    /// Its modification time, in nanoseconds since the epoch.
    pub mtime_ns: i128,
    /// How many names it has (`st_nlink`): a file with more than one has its change time moved
    /// by an unlink of another (A4.1's remainder rule).
    pub links: u64,
}

/// The sort of thing an [`Entry`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    Folder,
    File,
    Link,
    Other,
}

/// The names in the folder `dir` holds, through its descriptor.
pub(crate) fn names_of(dir: &File) -> io::Result<Vec<String>> {
    let mut listed =
        nix::dir::Dir::openat(dir, ".", dir_flags(), Mode::empty()).map_err(io::Error::from)?;
    let mut names = Vec::new();
    for entry in listed.iter() {
        let entry = entry.map_err(io::Error::from)?;
        let Ok(name) = entry.file_name().to_str() else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "a name in the folder is not UTF-8",
            ));
        };
        if name != "." && name != ".." {
            names.push(name.to_owned());
        }
    }
    names.sort();
    Ok(names)
}

impl PrivateDirectory {
    /// **This directory as a [`HeldDirectory`]**, on a copy of the very descriptor its checks
    /// were made on: a walk that goes on below it descends through the folder that was judged,
    /// never one opened again by path.
    pub fn held(&self) -> io::Result<HeldDirectory> {
        Ok(HeldDirectory {
            opened: self.opened.try_clone()?,
            path: self.path.clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_anywhere_below_the_anchor_is_refused_at_the_open() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        std::fs::create_dir_all(root.join("a/b")).unwrap();
        std::fs::create_dir_all(root.join("elsewhere/b")).unwrap();
        std::os::unix::fs::symlink(root.join("elsewhere"), root.join("l")).unwrap();
        assert!(HeldDirectory::open_below(&root, Path::new("a/b")).is_ok());
        assert!(HeldDirectory::open_below(&root, Path::new("l/b")).is_err());
        assert!(HeldDirectory::open_below(&root, Path::new("a/../a")).is_err());
        assert!(HeldDirectory::open_below(&root.join("l"), Path::new("b")).is_err());
    }

    #[test]
    fn a_rename_back_never_replaces_what_stands_at_its_name() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let from = crate::PrivateDirectory::open(&root.join("trash/held")).unwrap();
        std::fs::create_dir_all(root.join("trash/held/piece")).unwrap();
        std::fs::write(root.join("trash/held/piece/notes.md"), "work\n").unwrap();
        // An empty folder made at the name after any look at it: a plain `renameat` replaces it.
        std::fs::create_dir_all(root.join("ws/piece")).unwrap();
        let into = HeldDirectory::open_below(&root, Path::new("ws")).unwrap();

        let refused = from.rename_back("piece", &into, "piece");

        assert_eq!(
            refused.as_ref().map_err(io::Error::kind),
            Err(io::ErrorKind::AlreadyExists),
            "{refused:?}"
        );
        assert!(
            root.join("trash/held/piece/notes.md").is_file(),
            "not moved"
        );
        assert!(root.join("ws/piece").is_dir(), "what stood there stands");
    }
}
