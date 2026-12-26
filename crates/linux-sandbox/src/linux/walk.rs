// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A path the chat named, found the way the kernel would find it for the chat**, one name at
//! a time, from descriptors the supervisor holds.
//!
//! Each name is opened beneath the folder before it without following a link, so no step can
//! be swapped for a link between being found and being used: a link is read and its target
//! walked, `..` goes to the parent of the folder actually reached, and the operation that
//! follows is made on the descriptors the walk ends with. What is judged is where the walk
//! really arrived, as the kernel names it, never the text the chat wrote.
//!
//! The chat's own view is kept where the supervisor's would differ: a relative path starts at
//! the chat's working folder or the folder its descriptor names, `/proc/self` and
//! `/proc/thread-self` are the chat's, and a link inside a process's folder there (its open
//! file, its working folder) is the kernel's to follow. A process folder in `/proc` is reached only for a
//! process inside the sandbox.

use std::collections::VecDeque;
use std::ffi::{OsStr, OsString};
use std::os::fd::{AsFd, AsRawFd, OwnedFd};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::PathBuf;

use nix::errno::Errno;
use nix::fcntl::{OFlag, openat, readlinkat};
use nix::sys::stat::{Mode, SFlag, fstat};
use rustix::process::{Resource, getrlimit};

use crate::profile::Kind;

/// The most links a walk follows, as the kernel's own limit.
const MOST_LINKS: usize = 40;

/// The most folders a scoped walk goes down through, each held open until it ends: far deeper than
/// any tree a program unpacks. Fewer where the supervisor has not the descriptors for it
/// ([`most_above`]).
const MOST_ABOVE: usize = 128;

/// The most folders one scoped walk may hold, where the supervisor may have `limit` descriptors open
/// and answers `servers` calls at once: every walk at once holds half of them at most, so a chat's
/// own deep tree never uses up those it is served with.
pub(super) fn most_above(limit: u64, servers: usize) -> usize {
    let half = usize::try_from(limit / 2).unwrap_or(usize::MAX);
    (half / servers).min(MOST_ABOVE)
}

/// The descriptors the supervisor needs for each of `servers` walks to go down [`MOST_ABOVE`].
pub(super) fn descriptors_for(servers: usize) -> u64 {
    u64::try_from(2 * servers * MOST_ABOVE).unwrap_or(u64::MAX)
}

/// Where a walk ended.
pub(super) enum Found {
    /// At something that exists: `fd` holds it (as a path, never opened for reading), and
    /// `entry` is its folder and name where it has one (not `/`, nor a `.` or `..` last).
    There {
        fd: OwnedFd,
        kind: Kind,
        entry: Option<(OwnedFd, OsString)>,
    },
    /// At a name that does not exist yet, in a folder that does.
    Missing { folder: OwnedFd, name: OsString },
}

/// What an `openat2` holds its walk to (its `resolve`, openat2(2)). Every other call's walk is
/// held to none of it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Resolve {
    /// Never above where it starts, nor to an absolute path (`RESOLVE_BENEATH`).
    pub beneath: bool,
    /// Where it starts is its `/` (`RESOLVE_IN_ROOT`).
    pub in_root: bool,
    /// Through no link (`RESOLVE_NO_SYMLINKS`).
    pub no_symlinks: bool,
    /// Through no link the kernel makes in `/proc` (`RESOLVE_NO_MAGICLINKS`).
    pub no_magic_links: bool,
    /// Never onto another mount (`RESOLVE_NO_XDEV`).
    pub no_xdev: bool,
}

impl Resolve {
    /// Whether the walk stays below where it starts.
    fn scoped(self) -> bool {
        self.beneath || self.in_root
    }
}

/// The chat process a walk is for, and what the supervisor knows of the system.
pub(super) struct Chat<'a> {
    /// The thread that made the call.
    pub tid: i32,
    /// Its process.
    pub tgid: i32,
    pub world: &'a World,
    /// What its walks are held to.
    pub resolve: Resolve,
}

/// What every walk shares: `/` as the supervisor holds it, and which processes are inside the
/// sandbox.
pub(super) struct World {
    pub root: OwnedFd,
    /// The supervisor's own process: every process inside the sandbox descends from it.
    pub supervisor: i32,
    /// The most folders a scoped walk holds ([`most_above`]).
    pub deepest: usize,
}

impl World {
    pub(super) fn new() -> Result<World, Errno> {
        let root = nix::fcntl::open("/", path_flags() | OFlag::O_DIRECTORY, Mode::empty())?;
        Ok(World {
            root,
            supervisor: nix::unistd::getpid().as_raw(),
            deepest: getrlimit(Resource::Nofile)
                .current
                .map_or(MOST_ABOVE, |limit| most_above(limit, super::SERVERS)),
        })
    }

    /// Whether `fd` is the top folder of a `/proc`, wherever it is mounted: inode 1 of a
    /// process file system.
    fn is_proc_root(&self, fd: impl AsFd) -> bool {
        in_proc(fd.as_fd()) && fstat(fd).is_ok_and(|st| st.st_ino == 1)
    }

    /// Whether a link in the folder `at` is one only the kernel follows, to what a process holds
    /// (`/proc/<pid>/cwd`, `/proc/<pid>/fd/<n>`). Only a process's folder has any: every other link
    /// in `/proc`, as `/proc/net` and `/proc/mounts` are, is followed by its text, to the chat's own
    /// and not to the supervisor's. One in a `/proc` mounted elsewhere is taken for the first.
    fn kernel_follows(&self, at: impl AsFd) -> bool {
        if !in_proc(at.as_fd()) || self.is_proc_root(at.as_fd()) {
            return false;
        }
        let Ok(here) = named(at) else {
            return true;
        };
        here.strip_prefix("/proc").map_or(true, |below| {
            let first = below.iter().next().unwrap_or_default();
            first.as_bytes().iter().all(u8::is_ascii_digit)
        })
    }

    /// Whether process `pid` is inside the sandbox: below the supervisor, and not it.
    pub(super) fn inside(&self, pid: i32) -> bool {
        let mut at = pid;
        for _ in 0..4096 {
            if at == self.supervisor {
                return at != pid;
            }
            if at <= 1 {
                return false;
            }
            match parent(at) {
                Some(up) => at = up,
                None => return false,
            }
        }
        false
    }
}

/// The parent of process `pid`, from its status.
pub(super) fn parent(pid: i32) -> Option<i32> {
    status_number(pid, "PPid:")
}

/// The number the status of `pid` gives for `field`.
fn status_number(pid: i32, field: &str) -> Option<i32> {
    number_in(&std::fs::read(format!("/proc/{pid}/status")).ok()?, field)
}

/// What `status` gives for `field`. Bytes, not text: it holds the program's name as the kernel cut
/// it, at 15 bytes and in the middle of a letter if that is where they end.
pub(super) fn field_in<'a>(status: &'a [u8], field: &str) -> Option<&'a str> {
    let line = status
        .split(|byte| *byte == b'\n')
        .find_map(|line| line.strip_prefix(field.as_bytes()))?;
    std::str::from_utf8(line).ok().map(str::trim)
}

/// The number `status` gives for `field`.
pub(super) fn number_in(status: &[u8], field: &str) -> Option<i32> {
    field_in(status, field)?.parse().ok()
}

/// The thread group (process) of thread `tid`.
pub(super) fn tgid(tid: i32) -> Option<i32> {
    status_number(tid, "Tgid:")
}

pub(super) fn path_flags() -> OFlag {
    OFlag::O_PATH | OFlag::O_CLOEXEC
}

/// What `fd` is.
pub(super) fn kind_of(fd: impl AsFd) -> Result<Kind, Errno> {
    Ok(kind(fstat(fd)?.st_mode))
}

pub(super) fn kind(mode: u32) -> Kind {
    match SFlag::from_bits_truncate(mode & SFlag::S_IFMT.bits()) {
        SFlag::S_IFDIR => Kind::Directory,
        SFlag::S_IFLNK => Kind::Symlink,
        SFlag::S_IFIFO => Kind::Fifo,
        SFlag::S_IFSOCK => Kind::Socket,
        SFlag::S_IFCHR => Kind::CharacterDevice,
        SFlag::S_IFBLK => Kind::BlockDevice,
        _ => Kind::Regular,
    }
}

/// The path the kernel names what `fd` holds by, as the supervisor sees it.
pub(super) fn named(fd: impl AsFd) -> Result<PathBuf, Errno> {
    let link = format!("/proc/self/fd/{}", fd.as_fd().as_raw_fd());
    std::fs::read_link(link).map_err(|why| Errno::from_raw(why.raw_os_error().unwrap_or(0)))
}

/// The mount `fd` is on, by the kernel's number for it.
fn mount_of(fd: impl AsFd) -> Result<u64, Errno> {
    let info = format!("/proc/self/fdinfo/{}", fd.as_fd().as_raw_fd());
    std::fs::read_to_string(info)
        .ok()
        .and_then(|info| {
            info.lines()
                .find_map(|line| line.strip_prefix("mnt_id:"))
                .and_then(|it| it.trim().parse().ok())
        })
        .ok_or(Errno::EXDEV)
}

/// `folder`'s path joined with `name`.
pub(super) fn named_in(folder: impl AsFd, name: &OsStr) -> Result<PathBuf, Errno> {
    Ok(named(folder)?.join(name))
}

impl Chat<'_> {
    /// Where a walk starts for a path relative to `dirfd` (`AT_FDCWD` for the working folder).
    pub(super) fn start(&self, dirfd: i32) -> Result<OwnedFd, Errno> {
        let link = if dirfd == libc::AT_FDCWD {
            format!("/proc/{}/cwd", self.tid)
        } else {
            if dirfd < 0 {
                return Err(Errno::EBADF);
            }
            format!("/proc/{}/fd/{dirfd}", self.tid)
        };
        nix::fcntl::open(link.as_str(), path_flags(), Mode::empty())
    }

    /// The thing descriptor `fd` of the chat holds, as a path.
    pub(super) fn descriptor(&self, fd: i32) -> Result<OwnedFd, Errno> {
        if fd < 0 {
            return Err(Errno::EBADF);
        }
        nix::fcntl::open(
            format!("/proc/{}/fd/{fd}", self.tid).as_str(),
            path_flags(),
            Mode::empty(),
        )
    }

    /// `path`, walked from `dirfd`; its last name followed when it is a link and `follow`; held
    /// to [`Self::resolve`].
    pub(super) fn walk(&self, dirfd: i32, path: &[u8], follow: bool) -> Result<Found, Errno> {
        if path.is_empty() {
            return Err(Errno::ENOENT);
        }
        let held = self.resolve;
        let mut at = if path.first() == Some(&b'/') && !held.in_root {
            if held.beneath {
                return Err(Errno::EXDEV);
            }
            nix::unistd::dup(&self.world.root)?
        } else {
            self.start(dirfd)?
        };
        let mount = held.no_xdev.then(|| mount_of(&at)).transpose()?;
        let same_mount = |fd: &OwnedFd| match mount {
            Some(mount) if mount_of(fd)? != mount => Err(Errno::EXDEV),
            _ => Ok(()),
        };
        // The folders a scoped walk came down through, from where it started. Its `..` goes back
        // to the last of them, never to the folder above as the disk has it then: a folder moved
        // out while it is walked takes the walk nowhere.
        let mut above: Vec<OwnedFd> = Vec::new();
        let must_be_folder = path.last() == Some(&b'/');
        let mut names: VecDeque<Vec<u8>> = split(path);
        let mut entry: Option<(OwnedFd, OsString)> = None;
        let mut links = 0;
        while let Some(name) = names.pop_front() {
            let last = names.is_empty();
            if name == b"." {
                entry = None;
                continue;
            }
            if name == b".." {
                if held.scoped() {
                    match above.pop() {
                        Some(up) => at = up,
                        None if held.beneath => return Err(Errno::EXDEV),
                        None => {}
                    }
                } else {
                    at = openat(&at, "..", path_flags() | OFlag::O_DIRECTORY, Mode::empty())?;
                    same_mount(&at)?;
                }
                entry = None;
                continue;
            }
            let mut name = OsString::from_vec(name);
            if self.world.is_proc_root(&at) {
                // Links, though the walk reads them as the chat's own process without one.
                if held.no_symlinks && (name == "self" || name == "thread-self") {
                    return Err(Errno::ELOOP);
                }
                name = self.proc_name(name, &mut names)?;
            } else if in_proc(&at) {
                self.inside_a_process_folder(&at, &name, &names)?;
            }
            let last = last && names.is_empty();
            let next = match openat(
                &at,
                name.as_os_str(),
                path_flags() | OFlag::O_NOFOLLOW,
                Mode::empty(),
            ) {
                Ok(next) => next,
                Err(Errno::ENOENT) if last => {
                    return Ok(Found::Missing { folder: at, name });
                }
                Err(why) => return Err(why),
            };
            same_mount(&next)?;
            let kind = kind_of(&next)?;
            if kind == Kind::Symlink && (!last || follow || must_be_folder) {
                if held.no_symlinks {
                    return Err(Errno::ELOOP);
                }
                if self.world.kernel_follows(&at) {
                    if held.no_magic_links {
                        return Err(Errno::ELOOP);
                    }
                    if held.scoped() {
                        return Err(Errno::EXDEV);
                    }
                    // A link the kernel makes (`/proc/<pid>/fd/<n>`, `cwd`, `exe`): only the
                    // kernel can follow it, and it leads to what the process holds.
                    let followed = openat(&at, name.as_os_str(), path_flags(), Mode::empty())?;
                    same_mount(&followed)?;
                    let kind = kind_of(&followed)?;
                    if last {
                        return Ok(Found::There {
                            fd: followed,
                            kind,
                            entry: None,
                        });
                    }
                    if kind != Kind::Directory {
                        return Err(Errno::ENOTDIR);
                    }
                    at = followed;
                    entry = None;
                    continue;
                }
                links += 1;
                if links > MOST_LINKS {
                    return Err(Errno::ELOOP);
                }
                let target = readlinkat(&at, name.as_os_str())?;
                let target = target.as_bytes();
                if target.first() == Some(&b'/') {
                    // Held to one mount, a link to `/…` is refused even where `/` is on it: Linux
                    // 7.0 answers so, and this may allow no more than the kernel does.
                    if held.beneath || (held.no_xdev && !held.in_root) {
                        return Err(Errno::EXDEV);
                    }
                    if held.in_root {
                        // Back to where it started, which is where it is with nothing above.
                        if let Some(start) = above.drain(..).next() {
                            at = start;
                        }
                    } else {
                        at = nix::unistd::dup(&self.world.root)?;
                    }
                }
                let mut ahead = split(target);
                ahead.extend(names.drain(..));
                names = ahead;
                entry = None;
                continue;
            }
            if last {
                if must_be_folder && kind != Kind::Directory {
                    return Err(Errno::ENOTDIR);
                }
                return Ok(Found::There {
                    fd: next,
                    kind,
                    entry: Some((at, name)),
                });
            }
            if kind != Kind::Directory {
                return Err(Errno::ENOTDIR);
            }
            let from = std::mem::replace(&mut at, next);
            if held.scoped() {
                if above.len() >= self.world.deepest {
                    return Err(Errno::ENAMETOOLONG);
                }
                above.push(from);
                entry = None;
            } else {
                entry = Some((from, name));
            }
        }
        let kind = kind_of(&at)?;
        Ok(Found::There {
            fd: at,
            kind,
            entry,
        })
        .map(|found| match found {
            // A walk that ends on `.` or `..` names no entry to make or remove.
            Found::There { fd, kind, .. } => Found::There {
                fd,
                kind,
                entry: None,
            },
            missing => missing,
        })
    }

    /// A walk inside `/proc` below its top, from a descriptor the chat already held there
    /// (`at`): the same rule as from the top, for the process folder `at` is in.
    fn inside_a_process_folder(
        &self,
        at: &OwnedFd,
        name: &OsStr,
        names: &VecDeque<Vec<u8>>,
    ) -> Result<(), Errno> {
        let here = named(at)?;
        let Ok(below) = here.strip_prefix("/proc") else {
            return Err(Errno::EACCES);
        };
        let mut parts = below.components();
        let Some(first) = parts.next() else {
            return Ok(());
        };
        let Ok(pid) = first.as_os_str().to_string_lossy().parse::<i32>() else {
            // Not a process's folder: `/proc/net`, `/proc/sys` and the rest.
            return Ok(());
        };
        if self.world.inside(pid) {
            return Ok(());
        }
        // From the process's own folder, its `stat` alone.
        let mut rest: VecDeque<Vec<u8>> = parts
            .map(|part| part.as_os_str().as_bytes().to_vec())
            .collect();
        rest.push_back(name.as_bytes().to_vec());
        rest.extend(names.iter().cloned());
        if public(&rest) {
            Ok(())
        } else {
            Err(Errno::EACCES)
        }
    }

    /// `name` in `/proc` as the chat means it: `self` and `thread-self` are its own, and a
    /// process folder is reached only for a process inside the sandbox.
    fn proc_name(&self, name: OsString, names: &mut VecDeque<Vec<u8>>) -> Result<OsString, Errno> {
        let bytes = name.as_bytes();
        if bytes == b"self" {
            return Ok(OsString::from(self.tgid.to_string()));
        }
        if bytes == b"thread-self" {
            names.push_front(self.tid.to_string().into_bytes());
            names.push_front(b"task".to_vec());
            return Ok(OsString::from(self.tgid.to_string()));
        }
        if let Ok(pid) = std::str::from_utf8(bytes).unwrap_or("").parse::<i32>()
            && !self.world.inside(pid)
            && !public(names)
        {
            return Err(Errno::EACCES);
        }
        Ok(name)
    }
}

/// What a process inside the sandbox reads of one outside it: its `stat` alone, which its
/// parents are climbed by.
fn public(rest: &VecDeque<Vec<u8>>) -> bool {
    matches!(
        rest.iter()
            .map(Vec::as_slice)
            .collect::<Vec<_>>()
            .as_slice(),
        [b"stat"]
    )
}

fn in_proc(fd: impl AsFd) -> bool {
    nix::sys::statfs::fstatfs(fd)
        .is_ok_and(|it| it.filesystem_type() == nix::sys::statfs::PROC_SUPER_MAGIC)
}

fn split(path: &[u8]) -> VecDeque<Vec<u8>> {
    path.split(|c| *c == b'/')
        .filter(|it| !it.is_empty())
        .map(<[u8]>::to_vec)
        .collect()
}

#[cfg(test)]
mod tests;
