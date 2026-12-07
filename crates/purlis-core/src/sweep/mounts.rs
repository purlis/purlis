// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A folder that holds a mount point is kept** (A3a, #8146, design §3.5, R-140): another disk
//! mounted anywhere below a branch folder would be taken with it, and one mounted at the folder
//! itself would be emptied by a delete in place, so purlis leaves the folder and its row says
//! why ([`Kept::in_window`]). Mounts are read through the [`Mounts`] seam:
//!
//! - on Linux, from `/proc/self/mountinfo` ([`MountInfo`]);
//! - elsewhere, by a walk of the folder ([`DeviceWalk`]) that compares the folder's device with
//!   its parent's, then each folder's below with the folder's own, opening every folder through its parent's held descriptor, `O_NOFOLLOW`, so
//!   a link is never followed and another disk is never walked into. A3b.1's manifest walk takes
//!   this comparison over.
//!
//! **It fails closed**: a mount table that cannot be read, or a folder the walk cannot open,
//! keeps the folder ([`Kept::Unknown`]). The refusal at step 9 over this check is A3b.1's.

use std::io;
use std::path::{Path, PathBuf};

#[cfg(unix)]
use purlis_same_user::HeldDirectory;

/// **Whether another disk is mounted at a folder or below it.**
pub trait Mounts {
    /// The first mount point found at `folder` or below it, `None` for none. `folder` is the
    /// path the kernel names it by. A mount at `folder` itself counts: a delete in place there
    /// would empty the disk mounted on it.
    fn below(&self, folder: &Path) -> io::Result<Option<PathBuf>>;
}

/// **Why a folder is kept for what is mounted in it.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kept {
    /// Another disk is mounted at `at`, the folder itself or below it.
    Mounted { at: PathBuf },
    /// What is mounted below the folder could not be told.
    Unknown { why: String },
}

impl Kept {
    /// The reason in the window's words (design §7.1, *Reasons in window words*).
    pub fn in_window(&self) -> String {
        match self {
            Self::Mounted { .. } => {
                "Another disk is mounted inside it, so purlis leaves it.".into()
            }
            // The design's `Unread` row (§7.1), whose words F2.1 owns.
            Self::Unknown { why } => {
                format!(
                    "purlis could not read this folder: {}.",
                    why.trim_end_matches('.')
                )
            }
        }
    }
}

/// **The check**: why `folder` is kept for a mount at it or below it, `None` where nothing is mounted
/// there. A table or walk that cannot answer keeps it.
pub fn kept(mounts: &dyn Mounts, folder: &Path) -> Option<Kept> {
    match mounts.below(folder) {
        Ok(None) => None,
        Ok(Some(at)) => Some(Kept::Mounted { at }),
        Err(why) => Some(Kept::Unknown {
            why: why.to_string(),
        }),
    }
}

/// The mounts of this machine, as this system reads them: [`MountInfo`] on Linux, a
/// [`DeviceWalk`] elsewhere.
#[cfg(unix)]
pub fn on_this_machine() -> Box<dyn Mounts> {
    #[cfg(target_os = "linux")]
    {
        Box::new(MountInfo::of_this_process())
    }
    #[cfg(not(target_os = "linux"))]
    {
        Box::new(DeviceWalk::on_disk())
    }
}

#[cfg(unix)]
/// **Linux's mount table**, `/proc/self/mountinfo`: each line's fifth field is a mount point,
/// with a space, a tab, a newline and a backslash written as the kernel's octal escapes.
#[derive(Debug)]
pub struct MountInfo {
    points: io::Result<Vec<PathBuf>>,
}

#[cfg(unix)]
/// `/proc/self/mountinfo`.
pub const MOUNTINFO: &str = "/proc/self/mountinfo";

#[cfg(unix)]
impl MountInfo {
    /// The mount points `text` lists, each as the kernel's own bytes: a name that is not UTF-8
    /// is kept as it is, never spelled lossily. A line that is not a mount line is passed by.
    pub fn parse(text: &[u8]) -> Self {
        let points = text
            .split(|byte| *byte == b'\n')
            .filter_map(|line| line.split(|byte| *byte == b' ').nth(4))
            .filter(|point| point.starts_with(b"/"))
            .map(unescaped)
            .collect();
        Self { points: Ok(points) }
    }

    /// This process's mount table, read now; one that cannot be read answers its error at
    /// every ask.
    pub fn of_this_process() -> Self {
        match std::fs::read(MOUNTINFO) {
            Ok(text) => Self::parse(&text),
            Err(why) => Self {
                points: Err(io::Error::new(
                    why.kind(),
                    format!("{MOUNTINFO} could not be read: {why}"),
                )),
            },
        }
    }
}

#[cfg(unix)]
impl Mounts for MountInfo {
    fn below(&self, folder: &Path) -> io::Result<Option<PathBuf>> {
        let points = self
            .points
            .as_ref()
            .map_err(|why| io::Error::new(why.kind(), why.to_string()))?;
        Ok(points
            .iter()
            .find(|point| point.starts_with(folder))
            .cloned())
    }
}

#[cfg(unix)]
/// A mount point as the kernel escapes it (`\040` for a space, `\011` a tab, `\012` a newline,
/// `\134` a backslash), read back.
fn unescaped(bytes: &[u8]) -> PathBuf {
    use std::os::unix::ffi::OsStringExt as _;
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'\\'
            && let Some(code) = bytes
                .get(at + 1..at + 4)
                .and_then(|digits| std::str::from_utf8(digits).ok())
                .and_then(|digits| u8::from_str_radix(digits, 8).ok())
        {
            out.push(code);
            at += 4;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    PathBuf::from(std::ffi::OsString::from_vec(out))
}

#[cfg(unix)]
/// **Which device a held folder is on**, a seam a test fakes to put one folder on another disk.
pub trait Devices {
    fn device(&self, dir: &HeldDirectory) -> io::Result<u64>;
}

#[cfg(unix)]
/// The device the disk says, from the held descriptor (`fstat`).
#[derive(Debug, Clone, Copy, Default)]
pub struct DiskDevices;

#[cfg(unix)]
impl Devices for DiskDevices {
    fn device(&self, dir: &HeldDirectory) -> io::Result<u64> {
        dir.identity().map(|(dev, _)| dev)
    }
}

#[cfg(unix)]
/// **Mounts found by walking the folder** (see the module): the folder itself, where it is on
/// another device than its parent, or else the first folder below it on another device than its
/// own. Nothing but folders is opened, each `O_NOFOLLOW` through its parent's
/// held descriptor; a link is passed by, and another disk's folder is never walked into.
#[derive(Debug, Clone, Default)]
pub struct DeviceWalk<D = DiskDevices> {
    devices: D,
}

#[cfg(unix)]
impl DeviceWalk<DiskDevices> {
    /// The walk, with the devices the disk says.
    pub fn on_disk() -> Self {
        Self {
            devices: DiskDevices,
        }
    }
}

#[cfg(unix)]
impl<D: Devices> DeviceWalk<D> {
    /// The walk, with the devices `devices` says.
    pub fn with(devices: D) -> Self {
        Self { devices }
    }
}

#[cfg(unix)]
impl<D: Devices> Mounts for DeviceWalk<D> {
    fn below(&self, folder: &Path) -> io::Result<Option<PathBuf>> {
        // The folder as its parent holds it: on another device than the parent's, it is a mount
        // point itself. A folder with no parent is a root, which is one.
        let (Some(parent), Some(name)) = (folder.parent(), folder.file_name()) else {
            return Ok(Some(folder.to_path_buf()));
        };
        let name = name.to_str().ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidData, "the folder's name is not UTF-8")
        })?;
        let above = HeldDirectory::open_below(parent, Path::new(""))?;
        let top = above.open_dir(name)?;
        let own = self.devices.device(&top)?;
        if own != self.devices.device(&above)? {
            return Ok(Some(top.path().to_path_buf()));
        }
        let mut waiting = vec![top];
        while let Some(dir) = waiting.pop() {
            for name in dir.names()? {
                let below = match dir.open_dir(&name) {
                    Ok(below) => below,
                    // A file, a link or anything else that is no folder: nothing is below it.
                    Err(why) if not_a_folder(&why) => continue,
                    Err(why) => return Err(why),
                };
                if self.devices.device(&below)? != own {
                    return Ok(Some(below.path().to_path_buf()));
                }
                waiting.push(below);
            }
        }
        Ok(None)
    }
}

#[cfg(unix)]
/// Whether an open of a folder failed because what is there is no folder: `ENOTDIR`, or `ELOOP`
/// for a link, which is never followed.
fn not_a_folder(why: &io::Error) -> bool {
    matches!(why.raw_os_error(), Some(libc::ENOTDIR | libc::ELOOP))
}
