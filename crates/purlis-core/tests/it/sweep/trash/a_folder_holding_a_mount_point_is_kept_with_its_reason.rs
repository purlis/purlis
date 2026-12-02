// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-140: a folder holding a mount point is kept with its reason.** Through the `Mounts` seam:
//! a mount below the folder, or at the folder itself, keeps it, and says so in the window's
//! words, since a delete in place would empty the disk mounted there; a mount beside it does not. Linux's mounts are read from `/proc/self/mountinfo`, here a
//! fixture's; elsewhere a walk of the folder by held descriptors compares each folder's device
//! with the folder's own, here with a device faked at one folder, and on macOS for real at
//! `/System/Volumes`, where each folder is a volume of its own. A mount table that cannot be read
//! keeps the folder too. The refusal at step 9 over this check is A3b.1's.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};

use purlis_core::sweep::mounts::{self, DeviceWalk, Devices, Kept, MountInfo, Mounts};
use purlis_same_user::HeldDirectory;

/// A mount table that is a list.
struct Listed(Vec<PathBuf>);

impl Mounts for Listed {
    fn below(&self, folder: &Path) -> io::Result<Option<PathBuf>> {
        Ok(self.0.iter().find(|at| at.starts_with(folder)).cloned())
    }
}

/// A mount table that cannot be read.
struct Unread;

impl Mounts for Unread {
    fn below(&self, _: &Path) -> io::Result<Option<PathBuf>> {
        Err(io::Error::other("the table could not be read"))
    }
}

/// The devices of the disk, but one folder's faked.
struct Faked(HashMap<PathBuf, u64>);

impl Devices for Faked {
    fn device(&self, dir: &HeldDirectory) -> io::Result<u64> {
        match self.0.get(dir.path()) {
            Some(dev) => Ok(*dev),
            None => dir.identity().map(|(dev, _)| dev),
        }
    }
}

/// A `mountinfo` as Linux writes it, with a mount below `/nonexistent-home/op/plane/w/.worktrees/api/fix-a`,
/// one beside it whose name begins as its does, one at `fix-c` itself, a space spelled as the
/// kernel spells it, and a name below `fix-d` that is not UTF-8, which the kernel leaves as it is.
const MOUNTINFO: &[u8] = b"\
22 1 8:1 / / rw,relatime shared:1 - ext4 /dev/sda1 rw
36 22 0:30 / /proc rw,nosuid,nodev,noexec,relatime shared:12 - proc proc rw
41 22 8:2 / /nonexistent-home/op/plane/w/.worktrees/api/fix-a2 rw,relatime shared:20 - ext4 /dev/sda2 rw
42 22 8:3 / /nonexistent-home/op/plane/w/.worktrees/api/fix-a/build\\040out rw,relatime shared:21 - ext4 /dev/sda3 rw
43 22 8:5 / /nonexistent-home/op/plane/w/.worktrees/api/fix-c rw,relatime shared:22 - ext4 /dev/sda5 rw
44 22 8:6 / /nonexistent-home/op/plane/w/.worktrees/api/fix-d/caf\xe9 rw,relatime shared:23 - ext4 /dev/sda6 rw
";

#[test]
fn a_folder_holding_a_mount_point_is_kept_with_its_reason() {
    purlis_core::unsteered!();
    let folder = Path::new("/nonexistent-home/op/plane/w/.worktrees/api/fix-a");

    // The fake: a mount below keeps the folder, with the window's words.
    let below = Listed(vec![folder.join("node_modules")]);
    let kept = mounts::kept(&below, folder).expect("kept");
    assert_eq!(
        kept,
        Kept::Mounted {
            at: folder.join("node_modules")
        }
    );
    assert_eq!(
        kept.in_window(),
        "Another disk is mounted inside it, so purlis leaves it."
    );
    // At the folder itself: kept, as for one below.
    let at_itself = Listed(vec![folder.to_path_buf()]);
    assert_eq!(
        mounts::kept(&at_itself, folder),
        Some(Kept::Mounted {
            at: folder.to_path_buf()
        })
    );
    // Beside it: not kept for a mount.
    let beside = Listed(vec![PathBuf::from(
        "/nonexistent-home/op/plane/w/.worktrees/api/fix-a2",
    )]);
    assert_eq!(mounts::kept(&beside, folder), None);
    // A table that cannot be read keeps it: nothing is known of what is below.
    assert!(matches!(
        mounts::kept(&Unread, folder),
        Some(Kept::Unknown { .. })
    ));

    // Linux's table, read from a fixture: the space is the kernel's `\040`.
    let table = MountInfo::parse(MOUNTINFO);
    let fix_c = Path::new("/nonexistent-home/op/plane/w/.worktrees/api/fix-c");
    assert_eq!(
        mounts::kept(&table, fix_c),
        Some(Kept::Mounted {
            at: fix_c.to_path_buf()
        }),
        "a mount at the folder itself keeps it"
    );
    // A name that is not UTF-8 is the kernel's bytes, never a lossy spelling of them.
    let fix_d = Path::new("/nonexistent-home/op/plane/w/.worktrees/api/fix-d");
    let raw = {
        use std::os::unix::ffi::OsStrExt as _;
        fix_d.join(std::ffi::OsStr::from_bytes(b"caf\xe9"))
    };
    assert_eq!(mounts::kept(&table, fix_d), Some(Kept::Mounted { at: raw }));
    assert_eq!(
        mounts::kept(&table, folder),
        Some(Kept::Mounted {
            at: folder.join("build out")
        })
    );
    assert_eq!(
        mounts::kept(
            &table,
            Path::new("/nonexistent-home/op/plane/w/.worktrees/api/fix-b")
        ),
        None
    );

    // The walk, with one folder's device faked as another disk's.
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let walked = root.join("fix-a");
    std::fs::create_dir_all(walked.join("src/deep/mnt")).unwrap();
    std::fs::create_dir_all(walked.join("target")).unwrap();
    std::fs::write(walked.join("src/main.rs"), "").unwrap();
    // A link to another disk's folder is never followed, so never a crossing.
    std::os::unix::fs::symlink("/", walked.join("src/to-root")).unwrap();
    let plain = DeviceWalk::on_disk();
    assert_eq!(mounts::kept(&plain, &walked), None);
    let own = std::fs::metadata(&walked).map(|meta| {
        use std::os::unix::fs::MetadataExt as _;
        meta.dev()
    });
    let crossing = DeviceWalk::with(Faked(HashMap::from([(
        walked.join("src/deep/mnt"),
        *own.as_ref().unwrap() + 1,
    )])));
    assert_eq!(
        mounts::kept(&crossing, &walked),
        Some(Kept::Mounted {
            at: walked.join("src/deep/mnt")
        })
    );
    // …and the folder itself on another device than its parent's: a mount at the folder.
    let at_the_folder = DeviceWalk::with(Faked(HashMap::from([(
        walked.clone(),
        *own.as_ref().unwrap() + 1,
    )])));
    assert_eq!(
        mounts::kept(&at_the_folder, &walked),
        Some(Kept::Mounted { at: walked.clone() })
    );
    // A walk that cannot open the folder keeps it.
    assert!(matches!(
        mounts::kept(&plain, &root.join("not-there")),
        Some(Kept::Unknown { .. })
    ));

    // A real crossing: each folder of `/System/Volumes` is a volume of its own on macOS.
    #[cfg(target_os = "macos")]
    {
        let volumes = Path::new("/System/Volumes");
        assert!(
            matches!(mounts::kept(&plain, volumes), Some(Kept::Mounted { .. })),
            "{:?}",
            mounts::kept(&plain, volumes)
        );
    }
}
