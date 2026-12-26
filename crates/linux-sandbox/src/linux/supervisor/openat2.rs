// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **`openat2`, judged and made by the supervisor like any other open** (#10408).
//!
//! Its flags are in the chat's memory, where a filter cannot read them. So the call is never let
//! go on in the kernel: the chat could turn a path-only open into one that reads after it was
//! looked at, and its own Landlock layer lets it read (`layers::chat`). It is read once, held to
//! what `openat2` itself refuses, and then opened as an `openat` is, by the same rules, its walk
//! held to what it asked of one ([`Resolve`]).
//!
//! **A path-only open** (`O_PATH`), which GNU tar makes of each folder it unpacks into, is
//! answered with the folder or the file open for reading, judged as a read: the kernel hands no
//! path-only descriptor over. One of anything else (a link itself, a socket, a device), or of what
//! its mode lets nobody read, is answered as a kernel without the call.

use nix::errno::Errno;
use nix::fcntl::OFlag;
use nix::sys::stat::Mode;
use std::os::fd::AsRawFd;

use super::super::walk::{Chat, Found, Resolve, named};
use super::{Answer, Supervisor, read_bytes, read_path};
use crate::profile::{FileOp, Kind};

/// The size of `struct open_how` as Linux 5.6 made it: three 64-bit numbers.
const SIZE: usize = 24;

/// The most the kernel reads of one, a page.
const MOST: usize = 4096;

/// `O_LARGEFILE` by the kernel's own number, which `libc` gives as zero where it means nothing.
#[cfg(target_arch = "x86_64")]
const LARGE_FILE: i32 = 0o100_000;
#[cfg(not(target_arch = "x86_64"))]
const LARGE_FILE: i32 = 0o400_000;

/// The flag of `O_TMPFILE` that is not `O_DIRECTORY`.
const TMPFILE_ALONE: i32 = libc::O_TMPFILE & !libc::O_DIRECTORY;

/// Every flag an open may have (the kernel's `VALID_OPEN_FLAGS`).
const FLAGS: i32 = libc::O_ACCMODE
    | libc::O_CREAT
    | libc::O_EXCL
    | libc::O_NOCTTY
    | libc::O_TRUNC
    | libc::O_APPEND
    | libc::O_NONBLOCK
    | libc::O_SYNC
    | libc::O_DSYNC
    | libc::O_ASYNC
    | libc::O_DIRECT
    | LARGE_FILE
    | libc::O_DIRECTORY
    | libc::O_NOFOLLOW
    | libc::O_NOATIME
    | libc::O_CLOEXEC
    | libc::O_PATH
    | TMPFILE_ALONE;

/// Every flag a path-only open may have.
const PATH_FLAGS: i32 = libc::O_PATH | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC;

/// What a call asks for, read from its `struct open_how`.
#[derive(Debug, PartialEq, Eq)]
struct How {
    flags: i32,
    mode: u32,
    resolve: Resolve,
}

impl How {
    /// `bytes`, read, or the error the kernel answers it with.
    fn read(bytes: &[u8]) -> Result<How, Errno> {
        let field = |at: usize| -> Result<u64, Errno> {
            let field = bytes.get(at..at + 8).and_then(|it| it.try_into().ok());
            field.map(u64::from_ne_bytes).ok_or(Errno::EINVAL)
        };
        let (flags, mode, resolve) = (field(0)?, field(8)?, field(16)?);
        // Something a later kernel would read: one that does not know it says so.
        if bytes[SIZE..].iter().any(|byte| *byte != 0) {
            return Err(Errno::E2BIG);
        }
        let flags = i32::try_from(flags).map_err(|_| Errno::EINVAL)?;
        if flags & !FLAGS != 0 {
            return Err(Errno::EINVAL);
        }
        let known = libc::RESOLVE_NO_XDEV
            | libc::RESOLVE_NO_MAGICLINKS
            | libc::RESOLVE_NO_SYMLINKS
            | libc::RESOLVE_BENEATH
            | libc::RESOLVE_IN_ROOT
            | libc::RESOLVE_CACHED;
        if resolve & !known != 0 {
            return Err(Errno::EINVAL);
        }
        let asks = |flag: u64| resolve & flag != 0;
        let resolve = Resolve {
            beneath: asks(libc::RESOLVE_BENEATH),
            in_root: asks(libc::RESOLVE_IN_ROOT),
            no_symlinks: asks(libc::RESOLVE_NO_SYMLINKS),
            no_magic_links: asks(libc::RESOLVE_NO_MAGICLINKS),
            no_xdev: asks(libc::RESOLVE_NO_XDEV),
        };
        if resolve.beneath && resolve.in_root {
            return Err(Errno::EINVAL);
        }
        // A mode is for what is made, and nothing else.
        let makes = flags & (libc::O_CREAT | TMPFILE_ALONE) != 0;
        if mode & !(if makes { 0o7777 } else { 0 }) != 0 {
            return Err(Errno::EINVAL);
        }
        if flags & TMPFILE_ALONE != 0 && flags & libc::O_DIRECTORY == 0 {
            return Err(Errno::EINVAL);
        }
        // No folder is made by an open.
        if flags & libc::O_CREAT != 0 && flags & libc::O_DIRECTORY != 0 {
            return Err(Errno::EINVAL);
        }
        if flags & libc::O_PATH != 0 && flags & !PATH_FLAGS != 0 {
            return Err(Errno::EINVAL);
        }
        // Only from what the kernel has at hand, which nothing here can tell: the answer is the
        // one a program takes by asking again without it.
        if asks(libc::RESOLVE_CACHED) {
            return Err(Errno::EAGAIN);
        }
        Ok(How {
            flags,
            mode: u32::try_from(mode).map_err(|_| Errno::EINVAL)?,
            resolve,
        })
    }
}

impl Supervisor {
    /// `openat2`, from its arguments `a`.
    pub(super) fn openat2(&self, chat: &Chat<'_>, id: u64, a: &[u64; 6]) -> Result<Answer, Errno> {
        let size = usize::try_from(a[3]).map_err(|_| Errno::E2BIG)?;
        if size < SIZE {
            return Err(Errno::EINVAL);
        }
        if size > MOST {
            return Err(Errno::E2BIG);
        }
        let how = How::read(&read_bytes(chat.tid, a[2], size)?)?;
        let path = read_path(chat.tid, a[1])?;
        let chat = Chat {
            resolve: how.resolve,
            ..*chat
        };
        let dirfd = a[0] as i32;
        if how.flags & libc::O_PATH == 0 {
            return self.open(&chat, id, dirfd, &path, how.flags, how.mode);
        }
        self.open_path_only(&chat, id, dirfd, &path, OFlag::from_bits_retain(how.flags))
    }

    /// A path-only open of `path`: what it names, open for reading (the module's text).
    fn open_path_only(
        &self,
        chat: &Chat<'_>,
        id: u64,
        dirfd: i32,
        path: &[u8],
        flags: OFlag,
    ) -> Result<Answer, Errno> {
        if !self.alive(id) {
            return Ok(Answer::Gone);
        }
        let follow = !flags.contains(OFlag::O_NOFOLLOW);
        let Found::There { fd, kind, .. } = chat.walk(dirfd, path, follow)? else {
            return Err(Errno::ENOENT);
        };
        match kind {
            Kind::Directory => {}
            _ if flags.contains(OFlag::O_DIRECTORY) => return Err(Errno::ENOTDIR),
            Kind::Regular => {}
            _ => return Err(Errno::ENOSYS),
        }
        self.judge(chat, &[(FileOp::ReadData, &named(&fd)?, kind)])?;
        let opened = nix::fcntl::open(
            format!("/proc/self/fd/{}", fd.as_raw_fd()).as_str(),
            OFlag::O_RDONLY | OFlag::O_CLOEXEC,
            Mode::empty(),
        )
        // Not to be read by its mode, which a path-only open never asks: the kernel would open it, so
        // it is answered as a kernel without the call, and a program goes on to `openat`.
        .map_err(|why| match why {
            Errno::EACCES => Errno::ENOSYS,
            why => why,
        })?;
        Ok(Answer::Opened {
            fd: opened,
            cloexec: flags.contains(OFlag::O_CLOEXEC),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn how(flags: i32, mode: u64, resolve: u64) -> Vec<u8> {
        let flags = u64::try_from(flags).expect("flags");
        [flags, mode, resolve]
            .iter()
            .flat_map(|field| field.to_ne_bytes())
            .collect()
    }

    /// The call GNU tar 1.35 makes of each folder it unpacks into (Ubuntu 26.04, #10408).
    #[test]
    fn what_tar_asks_for_is_read() {
        let read = How::read(&how(0o12_600_000, 0, 0x8)).expect("read");
        assert_eq!(
            read,
            How {
                flags: libc::O_PATH | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
                mode: 0,
                resolve: Resolve {
                    beneath: true,
                    ..Resolve::default()
                },
            }
        );
    }

    /// As openat2(2) lists them.
    #[test]
    fn what_the_kernel_refuses_is_refused_with_its_error() {
        for (bytes, why, what) in [
            (how(0x4000_0000, 0, 0), Errno::EINVAL, "an unknown flag"),
            (how(0, 0, 0x4000), Errno::EINVAL, "an unknown resolve flag"),
            (how(0, 0, 0x8 | 0x10), Errno::EINVAL, "beneath and in-root"),
            (how(0, 0o644, 0), Errno::EINVAL, "a mode with nothing made"),
            (
                how(libc::O_CREAT, 0o10_0644, 0),
                Errno::EINVAL,
                "a mode past 07777",
            ),
            (
                how(libc::O_PATH | libc::O_RDWR, 0, 0),
                Errno::EINVAL,
                "a path-only open that writes",
            ),
            (how(TMPFILE_ALONE, 0, 0), Errno::EINVAL, "half O_TMPFILE"),
            (
                how(libc::O_CREAT | libc::O_DIRECTORY, 0o755, 0),
                Errno::EINVAL,
                "a folder made by an open",
            ),
            (how(0, 0, 0x20), Errno::EAGAIN, "only from the cache"),
            (
                [how(0, 0, 0), vec![0, 1]].concat(),
                Errno::E2BIG,
                "a field this kernel does not know",
            ),
            (vec![0; 23], Errno::EINVAL, "too short"),
        ] {
            assert_eq!(How::read(&bytes), Err(why), "{what}");
        }
        assert!(How::read(&[how(0, 0, 0), vec![0; 8]].concat()).is_ok());
        assert!(How::read(&how(libc::O_CREAT | libc::O_WRONLY, 0o644, 0)).is_ok());
    }
}
