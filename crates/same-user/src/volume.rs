// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The volume a folder is on, by a name that survives a reboot** (#8359).
//!
//! A clone's key named its folder by `st_dev` and inode. macOS deals `st_dev` out as volumes
//! mount, so after a reboot or a remount the same folder has another one, and every record kept
//! under its key was lost: trusted clones read as untrusted. The volume's own UUID does not
//! change across mounts.
//!
//! - **macOS**: `getattrlist(ATTR_VOL_UUID)`, which answers for any path on the volume, through
//!   firmlinks too. It is the workspace's sixth audited `unsafe` block, the operator's ruling of
//!   2026-11-30 (#8359), and the only call of `getattrlist` here ([`apple::read`]).
//! - **Linux**: the filesystem UUID that udev names in `/dev/disk/by-uuid`, the entry whose block
//!   device is the folder's `st_dev`. No `unsafe`.
//! - **Anywhere else, or where none can be read** (a tmpfs, an overlay, a btrfs subvolume, a
//!   system with no udev, a refused call): `None`, never a guess, and the key then holds the
//!   folder's `st_dev` as it did before #8359.
//!
//! **Asked afresh at every call, never kept by `st_dev`**: two volumes can share one device
//! number (on macOS the system volume and the data volume firmlinked into it, `/` and `/Users`,
//! both report the same `st_dev`), and a disk mounted in place of another can be dealt the number
//! the gone one had, so a UUID kept by `st_dev` could name another volume. The call is one cheap
//! system call on macOS, and one read of udev's folder on Linux.

use std::path::Path;

/// The volume UUID of the volume `path` is on, lower-case and hyphenated, or `None` where this
/// system gives none for it (module docs). `path` itself is never followed if it is a link, and
/// `dev` is its `st_dev` as the caller read it (`symlink_metadata`), which Linux looks up.
pub fn uuid_of(path: &Path, dev: u64) -> Option<String> {
    read_uuid(path, dev)
}

#[cfg(target_os = "macos")]
fn read_uuid(path: &Path, _dev: u64) -> Option<String> {
    apple::read(path).map(|bytes| hyphenated(&bytes))
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn read_uuid(_path: &Path, dev: u64) -> Option<String> {
    linux::by_uuid(Path::new("/dev/disk/by-uuid"), dev)
}

#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "android")))]
fn read_uuid(_path: &Path, _dev: u64) -> Option<String> {
    None
}

/// `bytes` as a UUID is written: lower-case hex, hyphenated 8-4-4-4-12. Only macOS reads a UUID
/// as raw bytes; Linux reads it already written, from `/dev/disk/by-uuid`.
#[cfg(any(target_os = "macos", all(test, unix)))]
pub(crate) fn hyphenated(bytes: &[u8; 16]) -> String {
    let mut out = String::with_capacity(36);
    for (i, byte) in bytes.iter().enumerate() {
        if matches!(i, 4 | 6 | 8 | 10) {
            out.push('-');
        }
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

#[cfg(any(target_os = "linux", target_os = "android", all(test, unix)))]
pub(crate) mod linux {
    use std::os::unix::fs::{FileTypeExt, MetadataExt};
    use std::path::Path;

    /// The name of the entry in `dir` (udev's `/dev/disk/by-uuid`) whose block device is `dev`,
    /// lower-cased: the filesystem's UUID. `None` where the folder is missing or no entry is
    /// that device, and where two are (a cloned disk), since then neither names it alone.
    pub(crate) fn by_uuid(dir: &Path, dev: u64) -> Option<String> {
        let mut found = None;
        for entry in std::fs::read_dir(dir).ok()?.flatten() {
            let Ok(target) = std::fs::metadata(entry.path()) else {
                continue;
            };
            if !target.file_type().is_block_device() || target.rdev() != dev {
                continue;
            }
            let name = entry.file_name().to_str()?.to_ascii_lowercase();
            if found.replace(name).is_some() {
                return None;
            }
        }
        found
    }
}

#[cfg(target_os = "macos")]
mod apple {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;

    use nix::libc;

    /// What `getattrlist` writes for `ATTR_VOL_UUID` alone: a `u32` of the length written, then
    /// the 16 bytes of the `uuid_t` (getattrlist(2): attributes packed in order, no
    /// `ATTR_CMN_RETURNED_ATTRS` asked).
    const WRITTEN: usize = 4 + 16;

    /// The 16 bytes of the UUID of the volume `path` is on, or `None` where the call fails or
    /// writes anything but exactly [`WRITTEN`] bytes.
    pub(super) fn read(path: &Path) -> Option<[u8; 16]> {
        let path = CString::new(path.as_os_str().as_bytes()).ok()?;
        let bytes = call(&path)?;
        let length = u32::from_ne_bytes(bytes.get(..4)?.try_into().ok()?);
        if usize::try_from(length).ok()? != WRITTEN {
            return None;
        }
        let uuid: [u8; 16] = bytes.get(4..WRITTEN)?.try_into().ok()?;
        // An all-zero UUID is a volume that has none (some network and FAT volumes): no name.
        (uuid != [0; 16]).then_some(uuid)
    }

    /// **The sixth of this workspace's audited `unsafe` blocks**, allowed by the operator on
    /// 2026-11-30 (#8359), and the safe wrapper around it: the one `getattrlist` call, asking
    /// `ATTR_VOL_UUID` of `path`, its answer handed back as plain bytes.
    #[allow(
        unsafe_code,
        reason = "the sixth audited block the operator allowed (#8359, 2026-11-30); see the SAFETY comment"
    )]
    fn call(path: &CString) -> Option<[u8; WRITTEN]> {
        let mut asked = libc::attrlist {
            bitmapcount: libc::ATTR_BIT_MAP_COUNT,
            reserved: 0,
            commonattr: 0,
            volattr: libc::ATTR_VOL_INFO | libc::ATTR_VOL_UUID,
            dirattr: 0,
            fileattr: 0,
            forkattr: 0,
        };
        let mut bytes = [0u8; WRITTEN];
        // SAFETY: `getattrlist` is one system call that reads `path` and `attrList` and writes
        // at most `attrBufSize` bytes to `attrBuf`, and touches nothing else of this process.
        // - `path` is a `CString`: a live, NUL-terminated string the call only reads, which
        //   outlives the call.
        // - `attrList` is `asked`, a live, exclusively borrowed `libc::attrlist` on this stack
        //   frame, so it has the struct's own size and alignment, and every field is set:
        //   `bitmapcount` is `ATTR_BIT_MAP_COUNT` and only `ATTR_VOL_INFO | ATTR_VOL_UUID` is
        //   asked, whose answer is a `u32` length and a 16-byte `uuid_t` ([`WRITTEN`]).
        // - `attrBuf` is `bytes`, a live, exclusively borrowed, zero-initialised array of
        //   `WRITTEN` bytes, and `attrBufSize` is that same length: the kernel cannot write past
        //   it, and a reply that would not fit is cut to it (the length it reports then says
        //   so, and [`read`] refuses it). A byte array has alignment 1 and no invalid values, so
        //   whatever is or is not written it stays a valid array; the `u32` and the UUID are
        //   read back with safe, bounds-checked slicing and `from_ne_bytes`, never a cast.
        // - `options` is `FSOPT_NOFOLLOW`: a link at `path` is not followed, so the volume read
        //   is the one the folder itself is on, whose inode the key holds beside it.
        // A path that is gone, or that this user may not reach, is an error return (-1), never
        // undefined behaviour, and anything but 0 is refused below.
        let got = unsafe {
            libc::getattrlist(
                path.as_ptr(),
                (&raw mut asked).cast(),
                bytes.as_mut_ptr().cast(),
                WRITTEN,
                libc::FSOPT_NOFOLLOW,
            )
        };
        (got == 0).then_some(bytes)
    }
}

// The tests read st_dev, inodes and block devices, which only Unix has.
#[cfg(all(test, unix))]
mod tests;
