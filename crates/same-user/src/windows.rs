// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Windows: this user's alone, by SID and DACL** (#8278; ADR 0031 as amended 2026-11-30).
//!
//! The unix half's guarantees, in Windows' terms:
//!
//! - **A user is a SID** ([`Uid`]): this process's token's user, compared byte for byte. A SID
//!   that names nobody in particular (the null SID, Everyone, the creator placeholders,
//!   Anonymous) is unmapped, and is refused on either end, as an unmapped uid is.
//! - **`0700` and `0600` are a protected DACL that grants this user alone**, and this user as
//!   the owner. [`PrivateDirectory::open`] sets both on a directory it made or found of this
//!   user's, and every file it writes is made with both. [`read_private_file`] reads only a file
//!   that this user owns and whose DACL lets nobody else in; a null DACL grants everyone, and an
//!   entry this check cannot read is refused rather than guessed at.
//! - **`O_NOFOLLOW` is `FILE_FLAG_OPEN_REPARSE_POINT` and a question of the handle** (ADR 0031):
//!   the open takes the reparse point itself, never what it points to, and anything carrying
//!   `FILE_ATTRIBUTE_REPARSE_POINT` (a symlink, a junction, a cloud placeholder) is refused.
//! - **The descriptor the checks were made on is held** ([`PrivateDirectory`]): opened without
//!   `FILE_SHARE_DELETE`, so while it is held the directory cannot be renamed, moved aside or
//!   deleted, and its path keeps naming the directory that was checked. That is Windows' form of
//!   `openat` (#992): what is written by name under it lands in it.
//!
//! Left out on purpose: the directory is not synced after a write, as Windows has no `fsync` of
//! a directory and NTFS journals the rename; the account's home and name are unix's alone.
//! **Nor does it say who is at the other end of a named pipe** (#8279, T5.2b). The client's pid
//! (`GetNamedPipeClientProcessId`) is a number, not the connection: it can be another
//! process's by the time it is read, a remote client's is another machine's, and on the client
//! end it is the caller's own. The unix half's `peer_of` is the kernel's word for the
//! connection, so its Windows form is built in #8279 on the host's port and the calls that read
//! the connection's own token, rather than ship a weaker check under the same name.

use std::fs::File;
use std::io::{self, Read, Write};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::AsHandle;
use std::path::{Path, PathBuf};

use crate::win_ffi::{self, MOST_SID};
use crate::{A_PRIVATE_FILE_IS_AT_MOST, not_private};

/// `FILE_ATTRIBUTE_REPARSE_POINT`: a symlink, junction, mount point or placeholder.
const REPARSE_POINT: u32 = 0x0400;
/// `FILE_FLAG_OPEN_REPARSE_POINT`: open the reparse point itself, never what it points to.
const OPEN_REPARSE_POINT: u32 = 0x0020_0000;
/// `FILE_FLAG_BACKUP_SEMANTICS`, without which a directory cannot be opened at all.
const BACKUP_SEMANTICS: u32 = 0x0200_0000;
/// `FILE_SHARE_READ | FILE_SHARE_WRITE`, and never `FILE_SHARE_DELETE`: while the handle is
/// open, nobody can rename or delete what it holds.
const SHARE_NO_DELETE: u32 = 0x1 | 0x2;
/// `READ_CONTROL | WRITE_DAC | WRITE_OWNER | FILE_READ_ATTRIBUTES`, what reading and setting a
/// directory's owner, DACL and attributes takes, and `FILE_LIST_DIRECTORY`. **The last is what
/// makes what a handle shares count**: Windows checks and records sharing only for a handle
/// that has some access to the data, so a handle with none would neither keep a rename out
/// (sharing no delete) nor be kept out by one already there (sharing nothing).
const DIRECTORY_ACCESS: u32 = 0x0002_0000 | 0x0004_0000 | 0x0008_0000 | 0x0080 | 0x0001;
/// `FILE_GENERIC_WRITE | READ_CONTROL | WRITE_DAC | WRITE_OWNER`, for a file this crate makes.
const NEW_FILE_ACCESS: u32 = 0x0012_0116 | 0x0002_0000 | 0x0004_0000 | 0x0008_0000;
/// `ERROR_SHARING_VIOLATION`: another handle holds what an open asked to share with nobody.
const SHARING_VIOLATION: i32 = 32;
/// `FILE_READ_ATTRIBUTES`: enough to read when a file changed.
const FILE_READ_ATTRIBUTES: u32 = 0x0080;
/// `FILE_ALL_ACCESS`: what this user is granted on what is theirs alone.
const ALL_ACCESS: u32 = 0x001F_01FF;
/// `ACCESS_ALLOWED_ACE_TYPE` and `ACCESS_DENIED_ACE_TYPE`.
const ALLOWED: u8 = 0;
const DENIED: u8 = 1;
/// `OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE`, and `INHERIT_ONLY_ACE`.
const INHERITED_BY_ALL_BELOW: u8 = 0x1 | 0x2;
const INHERIT_ONLY: u8 = 0x8;
/// `ACL_REVISION`.
const ACL_REVISION: u8 = 2;

/// A user: the SID a process's token runs as, or a file's owner. `Copy`, as the unix uid is: the
/// bytes are held inline, and every byte past the SID's own length is zero, so two equal SIDs are
/// equal values.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Uid {
    length: u8,
    bytes: [u8; MOST_SID],
}

impl Uid {
    /// The null SID, `S-1-0-0`: no one. What [`Uid::effective`] is, should this process's token
    /// not say who it is, so that every check against it refuses.
    const NOBODY: Uid = Uid {
        length: 12,
        bytes: {
            let mut bytes = [0u8; MOST_SID];
            bytes[0] = 1;
            bytes[1] = 1;
            bytes
        },
    };

    /// The user this process runs as: its token's user, read once. Where the token cannot be
    /// read, the null SID, which is unmapped, so every check made against it refuses.
    pub fn effective() -> Uid {
        static EFFECTIVE: std::sync::OnceLock<Uid> = std::sync::OnceLock::new();
        *EFFECTIVE.get_or_init(|| {
            win_ffi::this_process_user()
                .ok()
                .and_then(|sid| Uid::from_sid(&sid))
                .unwrap_or(Uid::NOBODY)
        })
    }

    /// The user whose SID is `sid`, exactly one SID's bytes; `None` for anything else.
    pub fn from_sid(sid: &[u8]) -> Option<Uid> {
        let length = win_ffi::sid_length(sid).filter(|length| *length == sid.len())?;
        let mut bytes = [0u8; MOST_SID];
        bytes[..length].copy_from_slice(sid);
        Some(Uid {
            length: u8::try_from(length).ok()?,
            bytes,
        })
    }

    /// The user a SID's string names (`S-1-5-21-…`); `None` for anything that is not one.
    pub fn parse(text: &str) -> Option<Uid> {
        let mut parts = text.strip_prefix("S-")?.split('-');
        let revision: u8 = parts.next()?.parse().ok()?;
        let authority: u64 = match parts.next()? {
            hex if hex.starts_with("0x") || hex.starts_with("0X") => {
                u64::from_str_radix(&hex[2..], 16).ok()?
            }
            decimal => decimal.parse().ok()?,
        };
        if authority >= 1 << 48 {
            return None;
        }
        let subs: Vec<u32> = parts.map(|part| part.parse().ok()).collect::<Option<_>>()?;
        if subs.len() > 15 {
            return None;
        }
        let mut sid = vec![revision, u8::try_from(subs.len()).ok()?];
        sid.extend_from_slice(&authority.to_be_bytes()[2..]);
        for sub in subs {
            sid.extend_from_slice(&sub.to_le_bytes());
        }
        Uid::from_sid(&sid)
    }

    /// The SID's bytes.
    pub fn as_sid(&self) -> &[u8] {
        &self.bytes[..usize::from(self.length)]
    }

    /// The SID's identifier authority, and its sub-authorities.
    fn parts(&self) -> (u64, impl Iterator<Item = u32> + '_) {
        let sid = self.as_sid();
        let mut authority = [0u8; 8];
        authority[2..].copy_from_slice(&sid[2..8]);
        let subs = sid[8..]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|sub| u32::from_le_bytes(*sub));
        (u64::from_be_bytes(authority), subs)
    }

    /// Whether this SID names nobody in particular: the null SID (`S-1-0-*`), Everyone
    /// (`S-1-1-*`), the creator placeholders (`S-1-3-*`) and Anonymous (`S-1-5-7`). A token's
    /// user is never one, and a file owned by one is no one's.
    pub fn is_unmapped(self) -> bool {
        let (authority, mut subs) = self.parts();
        match authority {
            0 | 1 | 3 => true,
            5 => subs.next() == Some(7) && subs.next().is_none(),
            _ => false,
        }
    }
}

impl std::fmt::Display for Uid {
    /// The SID's string, `S-1-5-21-…`, as Windows writes one.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (authority, subs) = self.parts();
        write!(f, "S-{}-", self.bytes[0])?;
        if authority < 1 << 32 {
            write!(f, "{authority}")?;
        } else {
            write!(f, "0x{authority:012X}")?;
        }
        for sub in subs {
            write!(f, "-{sub}")?;
        }
        Ok(())
    }
}

impl std::fmt::Debug for Uid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Uid({self})")
    }
}

/// The user process `pid` runs as.
pub(crate) fn user_of(pid: u32) -> io::Result<Uid> {
    Uid::from_sid(&win_ffi::process_user(pid)?)
        .ok_or_else(|| io::Error::other(format!("process {pid}'s user is not one SID")))
}

/// The parent process `pid` names, where it is still that parent: one that was created before
/// `pid` was. Windows records a parent's pid and never clears it, so the number can belong to a
/// process started since the parent ended; one created after `pid` is not its parent, and a
/// creation time that cannot be read is a doubt, `None`.
pub(crate) fn parent_of(pid: u32) -> Option<u32> {
    let parent = win_ffi::processes()
        .ok()?
        .into_iter()
        .find(|(listed, _)| *listed == pid)
        .map(|(_, parent)| parent)?;
    let (child, older) = (
        win_ffi::process_created(pid).ok()?,
        win_ffi::process_created(parent).ok()?,
    );
    still_its_parent(child, older).then_some(parent)
}

/// Whether a process created at `parent` (in `FILETIME` ticks) can be the parent of one created
/// at `child`: it was created no later.
pub(crate) fn still_its_parent(child: u64, parent: u64) -> bool {
    parent <= child
}

/// When `pid` was created, in `FILETIME` ticks (100 ns since 1601).
pub(crate) fn created(pid: u32) -> Option<u64> {
    win_ffi::process_created(pid).ok()
}

/// The time of day `ticks`, a `FILETIME`, is; `None` for one before 1970.
pub(crate) fn time_of_filetime(ticks: u64) -> Option<std::time::SystemTime> {
    /// 1601 to 1970, in 100 ns ticks.
    const TO_1970: u64 = 116_444_736_000_000_000;
    let since = ticks.checked_sub(TO_1970)?;
    std::time::UNIX_EPOCH.checked_add(std::time::Duration::from_nanos(since.checked_mul(100)?))
}

/// When what `path` names last changed, its data or its metadata (renamed, its access list or
/// attributes set), as NTFS keeps it: `ChangeTime`, in `FILETIME` ticks. It moves on any change
/// to the data or the metadata, and ordinary tools and `SetFileTime` leave it alone, so a tool
/// that sets the write time back does not hide a change from it. It is not proof against this
/// user: a program holding `FILE_WRITE_ATTRIBUTES` can set it to anything through
/// `SetFileInformationByHandle`. It finds a change that was not meant, not one made to hide.
/// Read through one handle, following a link as `std::fs::metadata` does; a directory too. For
/// G1's manifest identity (D27.1, #8346).
pub fn change_time(path: &Path) -> io::Result<u64> {
    let opened = std::fs::OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .share_mode(0x1 | 0x2 | 0x4)
        .custom_flags(BACKUP_SEMANTICS)
        .open(path)?;
    win_ffi::change_time(opened.as_handle())
}

/// The access list that grants `owner` everything and nobody else anything, as words (an ACL
/// must be aligned to four bytes): one allowed entry, passed down to every file and directory
/// below when `inherited` (a directory's).
pub(crate) fn private_acl(owner: Uid, inherited: bool) -> Vec<u32> {
    let sid = owner.as_sid();
    let entry = 8 + sid.len();
    let size = 8 + entry;
    let mut bytes = Vec::with_capacity(size);
    // The header: revision, a pad byte, the whole size, one entry, two pad bytes.
    bytes.extend_from_slice(&[ACL_REVISION, 0]);
    bytes.extend_from_slice(&(size as u16).to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&[0, 0]);
    // The entry: allowed, inherited or not, its size, the access, the SID.
    let flags = if inherited { INHERITED_BY_ALL_BELOW } else { 0 };
    bytes.extend_from_slice(&[ALLOWED, flags]);
    bytes.extend_from_slice(&(entry as u16).to_le_bytes());
    bytes.extend_from_slice(&ALL_ACCESS.to_le_bytes());
    bytes.extend_from_slice(sid);
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|word| u32::from_ne_bytes(*word))
        .collect()
}

/// `Ok` when the access list `dacl` lets nobody but `owner` in, and otherwise what it grants
/// whom, as a reason. A null DACL grants everyone everything. An entry that denies takes access
/// away, and one that is only passed down does not apply here: both are passed over. An allowed
/// entry for anyone else is refused, and so is every other kind of entry, which this check does
/// not read: what it cannot read, it does not vouch for.
pub(crate) fn grants_only(dacl: Option<&[u8]>, owner: Uid) -> Result<(), String> {
    let Some(dacl) = dacl else {
        return Err("has no access list, so everyone may read and write it".to_owned());
    };
    let unreadable = || "has an access list this check cannot read".to_owned();
    let header = dacl.get(..8).ok_or_else(unreadable)?;
    let size = usize::from(u16::from_le_bytes([header[2], header[3]]));
    let count = u16::from_le_bytes([header[4], header[5]]);
    let list = dacl.get(..size).ok_or_else(unreadable)?;
    let mut at = 8;
    for _ in 0..count {
        let head = list.get(at..at + 4).ok_or_else(unreadable)?;
        let (kind, flags) = (head[0], head[1]);
        let length = usize::from(u16::from_le_bytes([head[2], head[3]]));
        let entry = list
            .get(at..at + length)
            .filter(|entry| entry.len() >= 4)
            .ok_or_else(unreadable)?;
        at += length;
        if flags & INHERIT_ONLY != 0 || kind == DENIED {
            continue;
        }
        if kind != ALLOWED {
            return Err(format!(
                "has an access entry of a kind this check does not read ({kind})"
            ));
        }
        let mask = entry.get(4..8).ok_or_else(unreadable)?;
        if u32::from_le_bytes([mask[0], mask[1], mask[2], mask[3]]) == 0 {
            continue;
        }
        let sid = entry.get(8..).ok_or_else(unreadable)?;
        let named = win_ffi::sid_length(sid)
            .and_then(|length| Uid::from_sid(&sid[..length]))
            .ok_or_else(unreadable)?;
        if named != owner {
            return Err(format!("may be opened by {named}, not by {owner} alone"));
        }
    }
    Ok(())
}

/// `Ok` when what `security` describes is owned by `owner`, and never when either is unmapped.
fn owned_by(path: &Path, by: Option<Uid>, owner: Uid) -> io::Result<()> {
    let Some(by) = by else {
        return Err(not_private(path, "is owned by no one SID"));
    };
    if owner.is_unmapped() || by.is_unmapped() {
        return Err(not_private(path, "is owned by an unmapped SID"));
    }
    if by != owner {
        return Err(not_private(
            path,
            &format!("is owned by {by}, not by {owner}"),
        ));
    }
    Ok(())
}

/// `Err` when `found` is a reparse point: a link, a junction, a placeholder.
fn not_a_link(path: &Path, found: &std::fs::Metadata, what: &str) -> io::Result<()> {
    if found.file_attributes() & REPARSE_POINT != 0 {
        return Err(not_private(path, &format!("is a link, not {what}")));
    }
    Ok(())
}

/// `name` when it is one plain file name Windows keeps as it is written, and an error otherwise:
/// no separator, drive or stream (`:`), wildcard, control character, trailing dot or space
/// (which Windows drops, so `a.` is `a`), and no device name (`CON`, `NUL`, `COM1`, … with any
/// extension), which Windows opens as the device wherever it is.
pub(crate) fn plain_name(name: &str) -> io::Result<&str> {
    let refused = || {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{name:?} is not one plain file name"),
        )
    };
    if name.is_empty() || name == "." || name == ".." || name.ends_with(['.', ' ']) {
        return Err(refused());
    }
    if name.chars().any(|c| {
        c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
    }) {
        return Err(refused());
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or(name)
        .trim_end()
        .to_ascii_uppercase();
    let device = matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || ["COM", "LPT"].iter().any(|port| {
        stem.strip_prefix(port).is_some_and(|n| {
            matches!(
                n,
                "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    });
    if device {
        return Err(refused());
    }
    Ok(name)
}

/// A directory made this user's alone, held open by the one handle its checks were made on,
/// which shares no delete: while it is held, the directory cannot be renamed or removed, so what
/// is written into it by name lands in the directory that was checked (#992).
#[derive(Debug)]
pub struct PrivateDirectory {
    /// The handle the checks were made on. Never read: holding it, sharing no delete, is what
    /// keeps the directory where it was checked.
    _held: File,
    path: PathBuf,
    owner: Uid,
}

impl PrivateDirectory {
    /// `dir`, made this user's alone and held open: created when missing (its parents too), or,
    /// when it is there, refused unless it is a directory (never a link to one) that this user
    /// owns. Then its DACL is made one that grants this user alone, protected from its parent's,
    /// and passed down to everything made in it.
    ///
    /// A directory this call made itself may be owned by its token's default owner (an elevated
    /// administrator's can be `BUILTIN\Administrators`); it is made this user's. One that was
    /// already there and is owned by anyone else is refused before anything is changed.
    pub fn open(dir: &Path) -> io::Result<PrivateDirectory> {
        Self::open_of(dir, Uid::effective())
    }

    pub(crate) fn open_of(dir: &Path, owner: Uid) -> io::Result<PrivateDirectory> {
        if let Some(above) = dir.parent() {
            std::fs::create_dir_all(above)?;
        }
        let made = match std::fs::create_dir(dir) {
            Ok(()) => true,
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => false,
            Err(err) => return Err(err),
        };
        if made {
            // A directory just made has its parent's access list until it is set: anyone that
            // list lets in could open it in that moment and keep the handle, and access is
            // checked only at an open. So it is first opened sharing nothing, which fails while
            // any other handle that reads, writes or deletes it is open, and set private
            // through that; then the checks below are made again on the handle that is held.
            let alone = std::fs::OpenOptions::new()
                .access_mode(DIRECTORY_ACCESS)
                .share_mode(0)
                .custom_flags(BACKUP_SEMANTICS | OPEN_REPARSE_POINT)
                .open(dir)
                .map_err(|err| {
                    if err.raw_os_error() == Some(SHARING_VIOLATION) {
                        not_private(dir, "was opened by another while it was being made")
                    } else {
                        err
                    }
                })?;
            Self::check_and_close(dir, &alone, owner, made)?;
        }
        let opened = std::fs::OpenOptions::new()
            .access_mode(DIRECTORY_ACCESS)
            .share_mode(SHARE_NO_DELETE)
            .custom_flags(BACKUP_SEMANTICS | OPEN_REPARSE_POINT)
            .open(dir)?;
        // Made or not, what is held is checked as a directory found there: by now one this call
        // made is this user's.
        Self::check_and_close(dir, &opened, owner, false)?;
        Ok(PrivateDirectory {
            _held: opened,
            path: dir.to_path_buf(),
            owner,
        })
    }

    /// The checks, on `opened`: a directory, not a link, owned by `owner` (or, when this call
    /// `made` it, by its token's default owner, [`may_take`]); then its owner and its DACL set to
    /// `owner`'s alone, passed down to everything below.
    fn check_and_close(dir: &Path, opened: &File, owner: Uid, made: bool) -> io::Result<()> {
        let found = opened.metadata()?;
        not_a_link(dir, &found, "a directory")?;
        if !found.is_dir() {
            return Err(not_private(dir, "is not a directory"));
        }
        let security = win_ffi::security_of(opened.as_handle())?;
        let by = Uid::from_sid(&security.owner);
        let default_owner = win_ffi::this_process_default_owner()
            .ok()
            .and_then(|sid| Uid::from_sid(&sid));
        if !may_take(made, owner, Uid::effective(), by, default_owner) {
            owned_by(dir, by, owner)?;
        }
        win_ffi::set_private(
            opened.as_handle(),
            owner.as_sid(),
            &private_acl(owner, true),
        )
    }

    /// Puts `bytes` in this directory as the file `name`, replacing whole any file of that name
    /// by a rename, so a reader never sees half of one. The file is made under a name of its
    /// own, exclusively (never through a link), owned by this user with a DACL that grants this
    /// user alone, written, synced, and renamed over `name`. `name` is one plain name
    /// ([`plain_name`]).
    pub fn replace_file(&self, name: &str, bytes: &[u8]) -> io::Result<()> {
        let name = plain_name(name)?;
        let mut tries = 0u32;
        let (temporary, file) = loop {
            let temporary = self
                .path
                .join(format!(".{name}.{}.{tries}.part", std::process::id()));
            match self.made_alone(&temporary) {
                Ok(made) => break (temporary, made),
                Err(err) if err.kind() == io::ErrorKind::AlreadyExists && tries < 64 => tries += 1,
                Err(err) => return Err(err),
            }
        };
        let written = (&file).write_all(bytes).and_then(|()| file.sync_all());
        drop(file);
        if let Err(err) = written.and_then(|()| std::fs::rename(&temporary, self.path.join(name))) {
            let _ = std::fs::remove_file(&temporary);
            return Err(err);
        }
        Ok(())
    }

    /// Makes `bytes` the file `name` in this directory only when no file of that name is there:
    /// of two writers at once, one makes it and the other is told
    /// [`io::ErrorKind::AlreadyExists`]. Owned by this user, granted to this user alone, synced.
    pub fn create_file(&self, name: &str, bytes: &[u8]) -> io::Result<()> {
        let name = plain_name(name)?;
        let file = self.made_alone(&self.path.join(name))?;
        (&file).write_all(bytes).and_then(|()| file.sync_all())
    }

    /// A new file at `path`, made only when nothing is there (`CREATE_NEW`, which never follows a
    /// link), then made this directory's owner's alone before anything is written to it.
    fn made_alone(&self, path: &Path) -> io::Result<File> {
        let file = std::fs::OpenOptions::new()
            .write(true)
            .access_mode(NEW_FILE_ACCESS)
            .create_new(true)
            .custom_flags(OPEN_REPARSE_POINT)
            .open(path)?;
        if let Err(err) = win_ffi::set_private(
            file.as_handle(),
            self.owner.as_sid(),
            &private_acl(self.owner, false),
        ) {
            drop(file);
            let _ = std::fs::remove_file(path);
            return Err(err);
        }
        Ok(file)
    }

    /// The path the directory was opened by, for what is said of it.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// Whether a directory owned `by` may be made `owner`'s without the owner check: only one this
/// call `made` itself, for this process's own user, owned by the owner its token gives what it
/// creates (`default_owner`, which an elevated administrator's can make `BUILTIN\Administrators`).
/// One that was there already is never taken, whoever owns it.
pub(crate) fn may_take(
    made: bool,
    owner: Uid,
    effective: Uid,
    by: Option<Uid>,
    default_owner: Option<Uid>,
) -> bool {
    made && owner == effective && by.is_some() && by == default_owner
}

/// The whole of `path`, read only when it is a regular file, not a link, owned by `owner`, whose
/// DACL lets nobody else in ([`grants_only`]), and no longer than [`A_PRIVATE_FILE_IS_AT_MOST`].
pub(crate) fn read_private_file_of(path: &Path, owner: Uid) -> io::Result<String> {
    let mut opened = File::options()
        .read(true)
        .custom_flags(OPEN_REPARSE_POINT)
        .open(path)?;
    let found = opened.metadata()?;
    not_a_link(path, &found, "a file")?;
    if !found.is_file() {
        return Err(not_private(path, "is not a regular file"));
    }
    let security = win_ffi::security_of(opened.as_handle())?;
    owned_by(path, Uid::from_sid(&security.owner), owner)?;
    grants_only(security.dacl.as_deref(), owner).map_err(|why| not_private(path, &why))?;
    let mut text = String::new();
    (&mut opened)
        .take(A_PRIVATE_FILE_IS_AT_MOST + 1)
        .read_to_string(&mut text)?;
    if text.len() as u64 > A_PRIVATE_FILE_IS_AT_MOST {
        return Err(not_private(
            path,
            &format!("is longer than {A_PRIVATE_FILE_IS_AT_MOST} bytes"),
        ));
    }
    Ok(text)
}

#[cfg(test)]
mod tests;
