// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Is the other end of a socket, or a directory or file on disk, this user's alone?
//!
//! Every local trust boundary charter draws between one user and the rest of the machine rests
//! on the checks here, and only here, so they cannot drift apart (FD-6, ADR 0068 §5):
//!
//! - [`admit_peer`]: a connection on a unix socket is read only when its peer runs as the
//!   socket's owner. `charterd.sock` (`purlis_session_protocol::local`) and each plane's hook
//!   socket (`purlis_core::hookwire`) both call it.
//! - [`private_directory`]: a directory made, or found, `0700` and owned by this user, never a
//!   link, for a socket or for credentials to sit in.
//! - [`read_private_file`]: a file read only when it is a regular file of this user's that
//!   nobody else may read or write, never a link.
//! - [`admit_host`]: the other way round, for a client whose reply carries authority (HP-6's
//!   permission hook): the process listening must be this user's, this process's ancestor,
//!   and hold the socket at the path now.
//! - [`socket_holder`]: the process listening at a socket's path now, this user's and holding
//!   it, which is how the app holding a project's hook socket is found (#1542).
//! - [`inside_a_chat`]: whether a process runs inside a chat (its program, its session, or
//!   below it), for `charterd`'s refusal of a person's scope to a chat's processes (FD-27).
//! - [`volume::uuid_of`]: the UUID of the volume a folder is on, which a clone's key names in
//!   place of `st_dev`, which a reboot deals out again (#8359).
//!
//! **An unmapped uid is nobody's.** Inside a user namespace, a uid the namespace does not map
//! reads as the overflow uid (`/proc/sys/kernel/overflowuid` on Linux, 65534 by default),
//! whoever it really is; `(uid_t)-1` is no uid at all. Two unmapped processes would compare
//! equal without being the same user, so a peer or an owner that is either is refused, never
//! matched ([`Uid::is_unmapped`]).
//!
//! **On Windows** (#8278) a user is a SID, and `0700` and `0600` are a protected DACL that
//! grants this user alone: [`Uid`], [`admit_peer`], [`PrivateDirectory`], [`read_private_file`]
//! and [`Parents`] keep the same guarantees there, through the one audited module of Win32 calls
//! (`win_ffi`, D27.4; ADR 0031 as amended 2026-11-30). Who is at the other end of a socket or a
//! pipe ([`peer_of`], [`peer_process_of`], [`admit_host`], [`socket_holder`] and the `lsof` and
//! `/proc` readings), and the account's home and name, are unix's alone for now: a named pipe's
//! client pid is no identity, so its Windows form comes with the host's port (T5.2b).

#[cfg(unix)]
use std::fs::File;
use std::io;
#[cfg(unix)]
use std::io::Read;
#[cfg(unix)]
use std::os::fd::AsFd;
#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::Path;

mod ancestry;
#[cfg(unix)]
mod held;
pub mod volume;
pub use ancestry::{
    MOST_GENERATIONS, NotOurHost, Parents, boot_time_in, inside_a_chat, judge, session_of,
    stat_parent, time_of_day, walk,
};
#[cfg(unix)]
pub use ancestry::{
    admit_host, executables_of, holds_a_socket_at, listening_at, lsof_by_process, lsof_command,
    lsof_executables_command, lsof_listed, lsof_names, socket_holder, sockets_held_by, undeleted,
};

#[cfg(unix)]
pub use held::{Entry, EntryKind, HeldDirectory, Stat};
#[cfg(windows)]
mod win_ffi;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{PrivateDirectory, Uid, change_time};

/// A user id.
#[cfg(unix)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Uid(u32);

#[cfg(unix)]
impl Uid {
    /// The default overflow uid: what a uid outside a user namespace's map reads as unless the
    /// host set another (Linux's default `/proc/sys/kernel/overflowuid`, and `nobody` on most
    /// systems). It stays unmapped on a host that set another, as [`Uid::overflow`] says.
    pub const OVERFLOW: Uid = Uid(65534);

    /// This host's overflow uid: on Linux, `/proc/sys/kernel/overflowuid`, read once; elsewhere,
    /// or when that cannot be read, [`Uid::OVERFLOW`].
    pub fn overflow() -> Uid {
        static OVERFLOW_UID: std::sync::OnceLock<Uid> = std::sync::OnceLock::new();
        *OVERFLOW_UID.get_or_init(|| {
            #[cfg(any(target_os = "linux", target_os = "android"))]
            let text = std::fs::read_to_string("/proc/sys/kernel/overflowuid").ok();
            #[cfg(not(any(target_os = "linux", target_os = "android")))]
            let text: Option<String> = None;
            overflow_from(text.as_deref())
        })
    }

    /// This process's effective uid.
    pub fn effective() -> Uid {
        Uid(nix::unistd::geteuid().as_raw())
    }

    /// The uid with this number.
    pub fn from_raw(raw: u32) -> Uid {
        Uid(raw)
    }

    /// The uid's number.
    pub fn as_raw(self) -> u32 {
        self.0
    }

    /// Whether this uid names nobody in particular: this host's overflow uid, the default one,
    /// or `(uid_t)-1`.
    pub fn is_unmapped(self) -> bool {
        self.is_unmapped_on(Uid::overflow())
    }

    /// [`Uid::is_unmapped`] on a host whose overflow uid is `overflow`.
    fn is_unmapped_on(self, overflow: Uid) -> bool {
        self == overflow || self == Uid::OVERFLOW || self.0 == u32::MAX
    }
}

/// The overflow uid `/proc/sys/kernel/overflowuid` holds, from its text, or [`Uid::OVERFLOW`]
/// when there is no text or it is not a uid.
#[cfg(unix)]
fn overflow_from(text: Option<&str>) -> Uid {
    text.and_then(|t| t.trim().parse::<u32>().ok())
        .map_or(Uid::OVERFLOW, Uid)
}

#[cfg(unix)]
impl std::fmt::Display for Uid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

/// This account's home directory, as the user database records it (`getpwuid`), never as an
/// environment says: a process can be started with any `$HOME`, and a caller that must find
/// this user's own files whatever its environment was given asks here. `None` where the
/// database has no entry for this uid, or no home in it.
#[cfg(unix)]
pub fn account_home() -> Option<std::path::PathBuf> {
    nix::unistd::User::from_uid(nix::unistd::getuid())
        .ok()
        .flatten()
        .map(|user| user.dir)
        .filter(|dir| dir.is_absolute())
}

/// This account's login name, as the user database records it (`getpwuid`), never as `$USER`
/// says. `None` where the database has no entry for this uid.
#[cfg(unix)]
pub fn account_name() -> Option<String> {
    nix::unistd::User::from_uid(nix::unistd::getuid())
        .ok()
        .flatten()
        .map(|user| user.name)
        .filter(|name| !name.is_empty())
}

/// The uid of the process at the other end of the unix socket `socket`.
#[cfg(unix)]
pub fn peer_of(socket: &impl AsFd) -> io::Result<Uid> {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    let uid = nix::sys::socket::getsockopt(socket, nix::sys::socket::sockopt::PeerCredentials)
        .map(|credentials| credentials.uid());
    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    let uid = nix::unistd::getpeereid(socket).map(|(uid, _)| uid.as_raw());
    uid.map(Uid).map_err(io::Error::from)
}

/// The process at the other end of the unix socket `socket`: its uid, and its pid as the kernel
/// recorded it for the socket (`SO_PEERCRED` on Linux; `LOCAL_PEERCRED` and `LOCAL_PEERPID` on
/// macOS). For a connection a client made, that is the process that is listening.
#[cfg(unix)]
pub fn peer_process_of(socket: &impl AsFd) -> io::Result<(Uid, u32)> {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    let peer = nix::sys::socket::getsockopt(socket, nix::sys::socket::sockopt::PeerCredentials)
        .map(|credentials| (credentials.uid(), credentials.pid()));
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    let peer = nix::sys::socket::getsockopt(socket, nix::sys::socket::sockopt::LocalPeerCred)
        .and_then(|credentials| {
            nix::sys::socket::getsockopt(socket, nix::sys::socket::sockopt::LocalPeerPid)
                .map(|pid| (credentials.uid(), pid))
        });
    #[cfg(not(any(
        target_os = "linux",
        target_os = "android",
        target_os = "macos",
        target_os = "ios"
    )))]
    let peer: nix::Result<(u32, i32)> = Err(nix::errno::Errno::ENOTSUP);
    let (uid, pid) = peer.map_err(io::Error::from)?;
    let pid = u32::try_from(pid)
        .ok()
        .filter(|pid| *pid > 0)
        .ok_or_else(|| io::Error::other("the socket named no peer process"))?;
    Ok((Uid(uid), pid))
}

/// Why a connection was closed unread.
#[derive(Debug, thiserror::Error)]
pub enum NotThisUser {
    /// The peer runs as another uid.
    #[error("its peer runs as uid {peer}, and this socket serves uid {owner} only")]
    OtherUid { peer: Uid, owner: Uid },
    /// The peer, or this end, is an unmapped uid, which is nobody in particular.
    #[error("uid {uid} is unmapped, so it names nobody in particular")]
    Unmapped { uid: Uid },
    /// The socket would not say who the peer is.
    #[error("its peer could not be identified: {0}")]
    Unidentified(io::Error),
}

/// `Ok` when the peer `identified` as is `owner`, and otherwise why not. A peer that could not
/// be identified is refused, and so is an unmapped uid on either end.
#[cfg_attr(
    windows,
    allow(
        clippy::result_large_err,
        reason = "a Windows Uid is a whole SID held inline, so it stays Copy as the unix uid is"
    )
)]
pub fn admit_peer(identified: io::Result<Uid>, owner: Uid) -> Result<(), NotThisUser> {
    #[cfg(unix)]
    {
        admit_peer_on(identified, owner, Uid::overflow())
    }
    #[cfg(windows)]
    {
        admit(identified, owner, Uid::is_unmapped)
    }
}

/// [`admit_peer`] on a host whose overflow uid is `overflow`.
#[cfg(unix)]
fn admit_peer_on(
    identified: io::Result<Uid>,
    owner: Uid,
    overflow: Uid,
) -> Result<(), NotThisUser> {
    admit(identified, owner, |uid| uid.is_unmapped_on(overflow))
}

/// The one decision [`admit_peer`] makes on every platform, given what is unmapped there.
#[cfg_attr(
    windows,
    allow(
        clippy::result_large_err,
        reason = "a Windows Uid is a whole SID held inline, so it stays Copy as the unix uid is"
    )
)]
fn admit(
    identified: io::Result<Uid>,
    owner: Uid,
    unmapped: impl Fn(Uid) -> bool,
) -> Result<(), NotThisUser> {
    let peer = identified.map_err(NotThisUser::Unidentified)?;
    if unmapped(owner) {
        return Err(NotThisUser::Unmapped { uid: owner });
    }
    if unmapped(peer) {
        return Err(NotThisUser::Unmapped { uid: peer });
    }
    if peer != owner {
        return Err(NotThisUser::OtherUid { peer, owner });
    }
    Ok(())
}

/// Makes `dir` this user's alone: created `0700`, or, when it is already there, refused unless
/// it is a directory (never a link to one) that this user owns, and then set to `0700`.
///
/// **The check and the `chmod` are made on one open descriptor**, opened with `O_NOFOLLOW`, so
/// the last component cannot be swapped for a link between them. The components above it are
/// walked by path: whoever can write to `dir`'s parent can replace `dir` itself, so the parent
/// must already be this user's (a runtime directory, the machine store, or a directory the
/// caller has made private), or what is written into it must go through the checked
/// descriptor ([`PrivateDirectory`]). Its parents are created when missing.
///
/// On Windows, `0700` is a protected DACL that grants this user alone, and the check is made on
/// one handle opened with `FILE_FLAG_OPEN_REPARSE_POINT` ([`PrivateDirectory`]).
pub fn private_directory(dir: &Path) -> io::Result<()> {
    PrivateDirectory::open(dir).map(drop)
}

/// A directory made this user's alone ([`private_directory`]'s checks), held open by the one
/// descriptor those checks were made on.
///
/// **What is written through it lands in the directory that was checked** (#992). A file is
/// made and renamed relative to the descriptor (`openat`, `renameat`), never by path, so a
/// directory put in its place after the check, by whoever can write to its parent, is never
/// written to.
#[cfg(unix)]
#[derive(Debug)]
pub struct PrivateDirectory {
    opened: File,
    path: std::path::PathBuf,
}

#[cfg(unix)]
impl PrivateDirectory {
    /// `dir`, made this user's alone as [`private_directory`] makes it, and held open.
    pub fn open(dir: &Path) -> io::Result<PrivateDirectory> {
        Self::open_of(dir, Uid::effective())
    }

    /// `dir` where it is there, held open to read what is in it: a directory (never a link to
    /// one) that this user owns and nobody else may reach. Nothing is made and nothing is changed, so a process that may
    /// only read (a chat's sandbox) opens it too; a directory not there is
    /// [`io::ErrorKind::NotFound`]. What is written through it is refused by the system where
    /// the caller may not write.
    pub fn open_existing(dir: &Path) -> io::Result<PrivateDirectory> {
        let opened = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(nix::libc::O_NOFOLLOW | nix::libc::O_DIRECTORY | nix::libc::O_CLOEXEC)
            .open(dir)
            .map_err(|err| {
                if err.kind() == io::ErrorKind::NotFound {
                    err
                } else {
                    refused_open(dir, "a directory", err)
                }
            })?;
        let found = opened.metadata()?;
        if !found.is_dir() {
            return Err(not_private(dir, "is not a directory"));
        }
        owned_by(dir, &found, Uid::effective())?;
        if found.mode() & 0o077 != 0 {
            return Err(not_private(
                dir,
                &format!("may be reached by others (mode {:o})", found.mode() & 0o777),
            ));
        }
        Ok(PrivateDirectory {
            opened,
            path: dir.to_path_buf(),
        })
    }

    /// The folder `name` in this directory, held: opened through this directory's held
    /// descriptor and never through a link, so a folder put in its place by path is never the one
    /// opened. With `make`, it is made where it is not there and set `0700`; without, nothing is
    /// made or changed, a folder not there is [`io::ErrorKind::NotFound`], and one others may
    /// reach is refused. Either way it must be a directory this user owns.
    pub fn open_dir(&self, name: &str, make: bool) -> io::Result<PrivateDirectory> {
        private_at(&self.opened, &self.path, name, make)
    }

    fn open_of(dir: &Path, owner: Uid) -> io::Result<PrivateDirectory> {
        if let Some(above) = dir.parent() {
            std::fs::create_dir_all(above)?;
        }
        match std::fs::DirBuilder::new().mode(0o700).create(dir) {
            Ok(()) => {}
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {}
            Err(err) => return Err(err),
        }
        let opened = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(nix::libc::O_NOFOLLOW | nix::libc::O_DIRECTORY | nix::libc::O_CLOEXEC)
            .open(dir)
            .map_err(|err| refused_open(dir, "a directory", err))?;
        let found = opened.metadata()?;
        if !found.is_dir() {
            return Err(not_private(dir, "is not a directory"));
        }
        owned_by(dir, &found, owner)?;
        opened.set_permissions(std::fs::Permissions::from_mode(0o700))?;
        Ok(PrivateDirectory {
            opened,
            path: dir.to_path_buf(),
        })
    }

    /// Puts `bytes` in this directory as the file `name`, `0600`, replacing whole any file of
    /// that name by a rename, so a reader never sees half of one. The file is written under a
    /// name of its own made exclusively (`O_EXCL`, `O_NOFOLLOW`), synced, renamed over `name`,
    /// and the directory synced, all through the held descriptor. `name` is one plain name:
    /// a path, `.` and `..` are refused.
    pub fn replace_file(&self, name: &str, bytes: &[u8]) -> io::Result<()> {
        use nix::fcntl::{OFlag, openat, renameat};
        use nix::sys::stat::Mode;
        use std::io::Write;

        plain_name(name)?;
        let flags =
            OFlag::O_WRONLY | OFlag::O_CREAT | OFlag::O_EXCL | OFlag::O_NOFOLLOW | OFlag::O_CLOEXEC;
        let mode = Mode::from_bits_truncate(0o600);
        let mut tries = 0u32;
        let (temporary, file) = loop {
            let temporary = format!(".{name}.{}.{tries}.part", std::process::id());
            match openat(&self.opened, temporary.as_str(), flags, mode) {
                Ok(made) => break (temporary, File::from(made)),
                Err(nix::errno::Errno::EEXIST) if tries < 64 => tries += 1,
                Err(err) => return Err(err.into()),
            }
        };
        let written = (&file)
            .write_all(bytes)
            .and_then(|()| file.set_permissions(std::fs::Permissions::from_mode(0o600)))
            .and_then(|()| file.sync_all())
            .and_then(|()| {
                renameat(&self.opened, temporary.as_str(), &self.opened, name)
                    .map_err(io::Error::from)
            });
        if let Err(err) = written {
            let _ = nix::unistd::unlinkat(
                &self.opened,
                temporary.as_str(),
                nix::unistd::UnlinkatFlags::NoRemoveDir,
            );
            return Err(err);
        }
        nix::unistd::fsync(&self.opened).map_err(io::Error::from)
    }

    /// Makes `bytes` the file `name` in this directory, `0600`, only when no file of that name
    /// is there (`O_EXCL`, `O_NOFOLLOW`, relative to the held descriptor): of two writers at
    /// once, one makes it and the other is told [`io::ErrorKind::AlreadyExists`]. Synced, and
    /// the directory with it. `name` is one plain name, as for [`PrivateDirectory::replace_file`].
    pub fn create_file(&self, name: &str, bytes: &[u8]) -> io::Result<()> {
        use nix::fcntl::{OFlag, openat};
        use nix::sys::stat::Mode;
        use std::io::Write;

        plain_name(name)?;
        let flags =
            OFlag::O_WRONLY | OFlag::O_CREAT | OFlag::O_EXCL | OFlag::O_NOFOLLOW | OFlag::O_CLOEXEC;
        let file = File::from(
            openat(&self.opened, name, flags, Mode::from_bits_truncate(0o600))
                .map_err(io::Error::from)?,
        );
        (&file)
            .write_all(bytes)
            .and_then(|()| file.set_permissions(std::fs::Permissions::from_mode(0o600)))
            .and_then(|()| file.sync_all())?;
        nix::unistd::fsync(&self.opened).map_err(io::Error::from)
    }

    /// The file `name` in this directory, opened to read and to append to, made where it is not
    /// there, and `0600` and this user's either way (one another user owns is refused): relative to the held descriptor and following no link (`O_NOFOLLOW`), so a
    /// link put in its place is refused, never written through. Anything but a regular file is
    /// refused. `name` is one plain name, as for [`PrivateDirectory::replace_file`].
    pub fn append_file(&self, name: &str) -> io::Result<File> {
        use nix::fcntl::OFlag;
        let file = self.opened_file(
            name,
            OFlag::O_RDWR | OFlag::O_APPEND | OFlag::O_CREAT | OFlag::O_NOFOLLOW | OFlag::O_CLOEXEC,
        )?;
        // A file that was there already is held to this user's alone too.
        file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
        Ok(file)
    }

    /// The file `name` in this directory, opened to read: relative to the held descriptor and
    /// following no link. Anything but a regular file this user owns is refused; a file not there is
    /// [`io::ErrorKind::NotFound`].
    pub fn open_file(&self, name: &str) -> io::Result<File> {
        use nix::fcntl::OFlag;
        self.opened_file(
            name,
            OFlag::O_RDONLY | OFlag::O_NOFOLLOW | OFlag::O_CLOEXEC | OFlag::O_NONBLOCK,
        )
    }

    /// Removes the file `name` from this directory, relative to the held descriptor: a link of
    /// that name is removed itself, never what it points at.
    pub fn remove_file(&self, name: &str) -> io::Result<()> {
        plain_name(name)?;
        nix::unistd::unlinkat(&self.opened, name, nix::unistd::UnlinkatFlags::NoRemoveDir)
            .map_err(io::Error::from)
    }

    fn opened_file(&self, name: &str, flags: nix::fcntl::OFlag) -> io::Result<File> {
        use nix::sys::stat::Mode;
        plain_name(name)?;
        let file = File::from(
            nix::fcntl::openat(&self.opened, name, flags, Mode::from_bits_truncate(0o600))
                .map_err(|err| refused_open(&self.path.join(name), "a file", err.into()))?,
        );
        let found = file.metadata()?;
        if !found.is_file() {
            return Err(not_private(&self.path.join(name), "is not a regular file"));
        }
        owned_by(&self.path.join(name), &found, Uid::effective())?;
        Ok(file)
    }

    /// The names in this directory, `.` and `..` aside, listed through the held descriptor, so
    /// a directory put in its place by path is never the one listed. What each name is, is the
    /// caller's to check as it opens it ([`PrivateDirectory::open_file`],
    /// [`PrivateDirectory::open_dir`]), which follow no link. A name that is not UTF-8 is
    /// passed by.
    pub fn names(&self) -> io::Result<Vec<String>> {
        use nix::fcntl::OFlag;
        use nix::sys::stat::Mode;
        let mut dir = nix::dir::Dir::openat(
            &self.opened,
            ".",
            OFlag::O_RDONLY | OFlag::O_DIRECTORY | OFlag::O_NOFOLLOW | OFlag::O_CLOEXEC,
            Mode::empty(),
        )
        .map_err(io::Error::from)?;
        let mut names = Vec::new();
        for entry in dir.iter() {
            let entry = entry.map_err(io::Error::from)?;
            if let Ok(name) = entry.file_name().to_str()
                && name != "."
                && name != ".."
            {
                names.push(name.to_owned());
            }
        }
        names.sort();
        Ok(names)
    }

    /// Syncs the directory itself (`fsync` of the held descriptor), so a file made in it
    /// survives a crash by its name.
    pub fn sync(&self) -> io::Result<()> {
        nix::unistd::fsync(&self.opened).map_err(io::Error::from)
    }

    /// The path the directory was opened by, for what is said of it.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// [`PrivateDirectory::open_dir`], below the directory held by `parent`, opened by `parent_path`.
#[cfg(unix)]
fn private_at(
    parent: &File,
    parent_path: &Path,
    name: &str,
    make: bool,
) -> io::Result<PrivateDirectory> {
    use nix::fcntl::OFlag;
    use nix::sys::stat::Mode;
    plain_name(name)?;
    let path = parent_path.join(name);
    // Whether this call made the folder: only a folder it made is set `0700`; one already there
    // is judged as it is, never tightened into looking like purlis's own.
    let mut made = false;
    if make {
        match nix::sys::stat::mkdirat(parent, name, Mode::from_bits_truncate(0o700)) {
            Ok(()) => made = true,
            Err(nix::errno::Errno::EEXIST) => {}
            Err(err) => return Err(err.into()),
        }
    }
    let opened = File::from(
        nix::fcntl::openat(
            parent,
            name,
            OFlag::O_RDONLY | OFlag::O_DIRECTORY | OFlag::O_NOFOLLOW | OFlag::O_CLOEXEC,
            Mode::empty(),
        )
        .map_err(|err| {
            let err = io::Error::from(err);
            if err.kind() == io::ErrorKind::NotFound {
                err
            } else {
                refused_open(&path, "a directory", err)
            }
        })?,
    );
    let found = opened.metadata()?;
    if !found.is_dir() {
        return Err(not_private(&path, "is not a directory"));
    }
    owned_by(&path, &found, Uid::effective())?;
    if made {
        opened.set_permissions(std::fs::Permissions::from_mode(0o700))?;
    } else if found.mode() & 0o077 != 0 {
        return Err(not_private(
            &path,
            &format!("may be reached by others (mode {:o})", found.mode() & 0o777),
        ));
    }
    Ok(PrivateDirectory { opened, path })
}

/// The most [`read_private_file`] reads. What it is for is a credential, a few dozen bytes; a
/// file past this is not one, and is refused rather than read into memory.
pub const A_PRIVATE_FILE_IS_AT_MOST: u64 = 64 * 1024;

/// The whole of `path`, read only when it is a regular file, not a link, owned by this user,
/// that nobody else may read or write, and no longer than [`A_PRIVATE_FILE_IS_AT_MOST`].
///
/// On Windows: owned by this user's SID, with a DACL that lets nobody else in, never a reparse
/// point.
pub fn read_private_file(path: &Path) -> io::Result<String> {
    read_private_file_at_most(path, A_PRIVATE_FILE_IS_AT_MOST)
}

/// [`read_private_file`], with its checks, for a file that may be longer than a credential: no
/// longer than `limit` bytes.
pub fn read_private_file_at_most(path: &Path, limit: u64) -> io::Result<String> {
    #[cfg(unix)]
    {
        read_private_file_of(path, Uid::effective(), limit)
    }
    #[cfg(windows)]
    {
        windows::read_private_file_of(path, Uid::effective(), limit)
    }
}

#[cfg(unix)]
fn read_private_file_of(path: &Path, owner: Uid, limit: u64) -> io::Result<String> {
    let mut opened = File::options()
        .read(true)
        .custom_flags(nix::libc::O_NOFOLLOW | nix::libc::O_CLOEXEC | nix::libc::O_NONBLOCK)
        .open(path)
        .map_err(|err| refused_open(path, "a file", err))?;
    let found = opened.metadata()?;
    if !found.is_file() {
        return Err(not_private(path, "is not a regular file"));
    }
    owned_by(path, &found, owner)?;
    if found.mode() & 0o077 != 0 {
        return Err(not_private(
            path,
            &format!(
                "may be read or written by others (mode {:o})",
                found.mode() & 0o777
            ),
        ));
    }
    let mut text = String::new();
    (&mut opened)
        .take(limit.saturating_add(1))
        .read_to_string(&mut text)?;
    if text.len() as u64 > limit {
        return Err(not_private(path, &format!("is longer than {limit} bytes")));
    }
    Ok(text)
}

#[cfg(unix)]
fn owned_by(path: &Path, found: &std::fs::Metadata, owner: Uid) -> io::Result<()> {
    let by = Uid(found.uid());
    if owner.is_unmapped() || by.is_unmapped() {
        return Err(not_private(path, "is owned by an unmapped uid"));
    }
    if by != owner {
        return Err(not_private(
            path,
            &format!("is owned by uid {by}, not by uid {owner}"),
        ));
    }
    Ok(())
}

/// Refuses `name` unless it is one plain file name: not empty, not `.` or `..`, no `/` or NUL.
#[cfg(unix)]
fn plain_name(name: &str) -> io::Result<()> {
    if name.is_empty() || name == "." || name == ".." || name.contains(['/', '\0']) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{name:?} is not one plain file name"),
        ));
    }
    Ok(())
}

/// `O_NOFOLLOW` on a link fails with `ELOOP` on Linux and macOS, which reads better as what it
/// means.
#[cfg(unix)]
fn refused_open(path: &Path, what: &str, err: io::Error) -> io::Error {
    if err.raw_os_error() == Some(nix::libc::ELOOP) {
        not_private(path, &format!("is a link, not {what}"))
    } else {
        err
    }
}

fn not_private(path: &Path, why: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        format!("{} {why}", path.display()),
    )
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn ours() -> Uid {
        Uid::effective()
    }

    fn other() -> Uid {
        Uid(ours().0.wrapping_add(1))
    }

    #[test]
    fn a_file_made_once_is_never_made_again_or_replaced() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let held = PrivateDirectory::open(&dir.path().join("held")).unwrap();
        held.create_file("once", b"first").unwrap();
        let again = held.create_file("once", b"second").unwrap_err();
        assert_eq!(again.kind(), io::ErrorKind::AlreadyExists);
        let path = dir.path().join("held").join("once");
        assert_eq!(std::fs::read(&path).unwrap(), b"first");
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert!(held.create_file("../out", b"x").is_err());
    }

    #[test]
    fn this_account_s_home_is_the_user_database_s_and_absolute() {
        let home = account_home().expect("this account has a home");
        assert!(home.is_absolute(), "{}", home.display());
    }

    fn run(command: &mut std::process::Command) -> io::Result<std::process::Output> {
        command.output()
    }

    #[test]
    fn this_process_s_ancestors_start_with_its_parent() {
        let chain = Parents::chain(std::process::id());
        assert_eq!(chain.first(), Some(&std::os::unix::process::parent_id()));
        assert!(!chain.contains(&std::process::id()));
    }

    #[test]
    fn a_socket_this_process_listens_on_is_never_its_own_host() {
        // A hook only connects; the self shortcut a pid could be recycled into is gone.
        let dir = tempfile::tempdir().expect("a directory");
        let path = dir.path().join("s.sock");
        let _listener = std::os::unix::net::UnixListener::bind(&path).expect("bound");
        let client = std::os::unix::net::UnixStream::connect(&path).expect("connects");
        let (uid, pid) = peer_process_of(&client).expect("identified");
        assert_eq!((uid, pid), (Uid::effective(), std::process::id()));
        assert!(matches!(
            admit_host(&client, &path, run),
            Err(NotOurHost::NotAnAncestor { .. })
        ));
    }

    /// Where [`a_child_that_listens`] binds, when this test binary is run as that child.
    const LISTEN_AT: &str = "CHARTER_SAME_USER_TEST_LISTEN_AT";

    /// Not a test: this binary, run again as a child of the test that wants a listener which
    /// is no ancestor of its own, binds at [`LISTEN_AT`], says so, and waits to be killed.
    #[test]
    #[ignore = "a helper the tests below start as a child"]
    fn a_child_that_listens() {
        let Some(path) = std::env::var_os(LISTEN_AT) else {
            return;
        };
        let _listener = std::os::unix::net::UnixListener::bind(path).expect("bound");
        println!("up");
        std::thread::sleep(std::time::Duration::from_secs(30));
    }

    #[test]
    fn a_socket_a_child_listens_on_is_no_host() {
        // A process started below this one, the shape of anything a chat runs, binds the path.
        let dir = tempfile::tempdir().expect("a directory");
        let path = dir.path().join("s.sock");
        let mut child = std::process::Command::new(std::env::current_exe().expect("this test"))
            .args([
                "--exact",
                "tests::a_child_that_listens",
                "--ignored",
                "--nocapture",
            ])
            .env(LISTEN_AT, &path)
            .stdout(std::process::Stdio::piped())
            .spawn()
            .expect("the child starts");
        let mut said = std::io::BufReader::new(child.stdout.take().expect("piped"));
        let mut line = String::new();
        while !line.contains("up") {
            line.clear();
            if std::io::BufRead::read_line(&mut said, &mut line).expect("it speaks") == 0 {
                break;
            }
        }
        let client = std::os::unix::net::UnixStream::connect(&path).expect("connects");

        let refused = admit_host(&client, &path, run);

        let _ = child.kill();
        let _ = child.wait();
        assert!(
            matches!(refused, Err(NotOurHost::NotAnAncestor { .. })),
            "{refused:?}"
        );
    }

    #[test]
    fn a_peer_of_the_owners_uid_is_admitted() {
        assert!(admit_peer(Ok(ours()), ours()).is_ok());
    }

    #[test]
    fn a_peer_of_another_uid_is_refused() {
        assert!(matches!(
            admit_peer(Ok(other()), ours()),
            Err(NotThisUser::OtherUid { .. })
        ));
    }

    #[test]
    fn a_peer_the_socket_cannot_identify_is_refused() {
        assert!(matches!(
            admit_peer(Err(io::Error::other("no")), ours()),
            Err(NotThisUser::Unidentified(_))
        ));
    }

    #[test]
    fn an_unmapped_uid_is_refused_even_when_both_ends_are_it() {
        for unmapped in [Uid::OVERFLOW, Uid(u32::MAX)] {
            assert!(matches!(
                admit_peer(Ok(unmapped), unmapped),
                Err(NotThisUser::Unmapped { .. })
            ));
            assert!(matches!(
                admit_peer(Ok(unmapped), ours()),
                Err(NotThisUser::Unmapped { .. })
            ));
        }
    }

    #[test]
    fn a_host_whose_overflow_uid_is_not_65534_refuses_a_peer_of_that_uid() {
        let overflow = Uid(4_000_000_000);
        for (peer, owner) in [(overflow, overflow), (overflow, ours()), (ours(), overflow)] {
            assert!(
                matches!(
                    admit_peer_on(Ok(peer), owner, overflow),
                    Err(NotThisUser::Unmapped { uid }) if uid == overflow
                ),
                "peer {peer}, owner {owner}"
            );
        }
        // The default and `(uid_t)-1` stay refused on that host too.
        for unmapped in [Uid::OVERFLOW, Uid(u32::MAX)] {
            assert!(matches!(
                admit_peer_on(Ok(unmapped), unmapped, overflow),
                Err(NotThisUser::Unmapped { .. })
            ));
        }
        assert!(admit_peer_on(Ok(ours()), ours(), overflow).is_ok());
    }

    #[test]
    fn the_overflow_uid_is_the_systems_and_65534_when_it_cannot_be_read() {
        assert_eq!(overflow_from(Some("4000000000\n")), Uid(4_000_000_000));
        assert_eq!(overflow_from(Some(" 65533 ")), Uid(65533));
        for unreadable in [None, Some(""), Some("nobody\n"), Some("-1\n")] {
            assert_eq!(overflow_from(unreadable), Uid::OVERFLOW, "{unreadable:?}");
        }
    }

    #[test]
    fn this_hosts_overflow_uid_is_unmapped() {
        assert!(Uid::overflow().is_unmapped());
        assert!(Uid::OVERFLOW.is_unmapped());
    }

    #[test]
    fn the_peer_of_a_real_socket_is_this_process() {
        let (a, _b) = std::os::unix::net::UnixStream::pair().unwrap();
        assert_eq!(peer_of(&a).unwrap(), ours());
    }

    fn mode(path: &Path) -> u32 {
        std::fs::symlink_metadata(path).unwrap().mode() & 0o777
    }

    #[test]
    fn a_private_directory_is_made_0700_and_one_left_open_is_closed_again() {
        let home = tempfile::tempdir().unwrap();
        let made = home.path().join("deep").join("made");
        private_directory(&made).unwrap();
        assert_eq!(mode(&made), 0o700);

        let open = home.path().join("open");
        std::fs::DirBuilder::new()
            .mode(0o755)
            .create(&open)
            .unwrap();
        std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o755)).unwrap();
        private_directory(&open).unwrap();
        assert_eq!(mode(&open), 0o700);
    }

    #[test]
    fn a_link_standing_in_for_a_private_directory_is_refused_and_its_target_untouched() {
        let home = tempfile::tempdir().unwrap();
        let target = home.path().join("target");
        std::fs::DirBuilder::new()
            .mode(0o755)
            .create(&target)
            .unwrap();
        std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755)).unwrap();
        let link = home.path().join("link");
        std::os::unix::fs::symlink(&target, &link).unwrap();

        assert!(private_directory(&link).is_err());
        assert_eq!(mode(&target), 0o755);
    }

    #[test]
    fn a_directory_another_uid_owns_is_refused_explicitly_before_any_chmod() {
        let home = tempfile::tempdir().unwrap();
        let dir = home.path().join("theirs");
        std::fs::DirBuilder::new().mode(0o755).create(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();

        let refused = PrivateDirectory::open_of(&dir, other()).unwrap_err();

        assert!(refused.to_string().contains("owned by uid"), "{refused}");
        assert_eq!(mode(&dir), 0o755, "it was changed before it was refused");
    }

    /// #992: a file is written into the directory that was checked, not into one put in its
    /// place afterwards by whoever can write to its parent.
    #[test]
    fn a_file_written_through_a_held_directory_lands_in_it_after_the_path_is_replaced() {
        let home = tempfile::tempdir().unwrap();
        let dir = home.path().join("credentials");
        let held = PrivateDirectory::open(&dir).unwrap();
        // The checked directory moved aside and another put at its path.
        let moved = home.path().join("moved");
        std::fs::rename(&dir, &moved).unwrap();
        std::fs::DirBuilder::new().mode(0o755).create(&dir).unwrap();

        held.replace_file("operator", b"held").unwrap();

        assert_eq!(std::fs::read(moved.join("operator")).unwrap(), b"held");
        assert_eq!(mode(&moved.join("operator")), 0o600);
        assert_eq!(
            std::fs::read_dir(&dir).unwrap().count(),
            0,
            "the directory put in its place was written to"
        );
    }

    #[test]
    fn a_file_replaced_through_a_held_directory_is_replaced_whole_and_leaves_nothing_beside_it() {
        let home = tempfile::tempdir().unwrap();
        let dir = home.path().join("credentials");
        let held = PrivateDirectory::open(&dir).unwrap();
        std::fs::write(dir.join("operator"), "old").unwrap();
        std::fs::set_permissions(dir.join("operator"), std::fs::Permissions::from_mode(0o644))
            .unwrap();

        held.replace_file("operator", b"new").unwrap();

        assert_eq!(std::fs::read(dir.join("operator")).unwrap(), b"new");
        assert_eq!(mode(&dir.join("operator")), 0o600);
        let names: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(names, ["operator"]);
        assert_eq!(held.path(), dir);
    }

    #[test]
    fn a_held_directory_writes_one_plain_name_only() {
        let home = tempfile::tempdir().unwrap();
        let held = PrivateDirectory::open(&home.path().join("credentials")).unwrap();
        for name in ["", ".", "..", "../out", "a/b", "nul\0"] {
            assert!(held.replace_file(name, b"x").is_err(), "{name:?}");
        }
        assert!(!home.path().join("out").exists());
    }

    #[test]
    fn a_file_in_its_place_is_refused_as_a_private_directory() {
        let home = tempfile::tempdir().unwrap();
        let file = home.path().join("file");
        std::fs::write(&file, "").unwrap();
        assert!(private_directory(&file).is_err());
    }

    fn private_file(dir: &Path, text: &str) -> std::path::PathBuf {
        let path = dir.join("secret");
        std::fs::write(&path, text).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        path
    }

    #[test]
    fn a_private_file_of_this_user_is_read() {
        let home = tempfile::tempdir().unwrap();
        let path = private_file(home.path(), "abc");
        assert_eq!(read_private_file(&path).unwrap(), "abc");
    }

    #[test]
    fn a_private_file_longer_than_the_cap_is_refused_and_one_at_the_cap_is_read() {
        let home = tempfile::tempdir().unwrap();
        let cap = usize::try_from(A_PRIVATE_FILE_IS_AT_MOST).unwrap();
        let path = private_file(home.path(), &"a".repeat(cap));
        assert_eq!(read_private_file(&path).unwrap().len(), cap);

        let path = private_file(home.path(), &"a".repeat(cap + 1));
        let refused = read_private_file(&path).unwrap_err();
        assert!(refused.to_string().contains("longer than"), "{refused}");
    }

    #[test]
    fn a_file_others_may_read_or_write_is_refused() {
        let home = tempfile::tempdir().unwrap();
        let path = private_file(home.path(), "abc");
        for open in [0o640, 0o604, 0o620, 0o602] {
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(open)).unwrap();
            assert!(read_private_file(&path).is_err(), "{open:o} was read");
        }
    }

    #[test]
    fn a_link_to_a_private_file_is_refused() {
        let home = tempfile::tempdir().unwrap();
        let path = private_file(home.path(), "abc");
        let link = home.path().join("link");
        std::os::unix::fs::symlink(&path, &link).unwrap();
        assert!(read_private_file(&link).is_err());
    }

    #[test]
    fn a_file_another_uid_owns_is_refused() {
        let home = tempfile::tempdir().unwrap();
        let path = private_file(home.path(), "abc");
        assert!(read_private_file_of(&path, other(), A_PRIVATE_FILE_IS_AT_MOST).is_err());
        assert!(read_private_file_of(&path, Uid::OVERFLOW, A_PRIVATE_FILE_IS_AT_MOST).is_err());
    }

    #[test]
    fn a_directory_or_a_missing_path_is_not_a_private_file() {
        let home = tempfile::tempdir().unwrap();
        assert!(read_private_file(home.path()).is_err());
        assert!(read_private_file(&home.path().join("missing")).is_err());
    }
}
