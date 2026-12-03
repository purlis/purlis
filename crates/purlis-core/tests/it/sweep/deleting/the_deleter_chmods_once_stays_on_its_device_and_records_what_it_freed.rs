// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-145: delete**: a read-only folder inside the entry is deleted after one chmod; another
//! disk mounted below, as the `Mounts` seam reads it, is not entered and keeps the entry; on its
//! end `deleted` carries the child's own count, and one `freed_for` line the same bytes.

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};

use purlis_core::sweep::deleter::HeldWalk;
use purlis_core::sweep::mounts::Mounts;
use purlis_core::sweep::removed::Removed;
use purlis_core::sweep::{Ended, SetAsideWhy, Step, StepKind};

use super::Bench;

/// What is mounted, as a test says: one mount point below `under` at `at`.
struct MountedAt(String);

impl Mounts for MountedAt {
    fn below(&self, folder: &Path) -> std::io::Result<Option<PathBuf>> {
        Ok(Some(folder.join(&self.0)))
    }
}

#[test]
fn the_deleter_chmods_once_stays_on_its_device_and_records_what_it_freed() {
    purlis_core::unsteered!();

    // A read-only folder: one chmod, then gone; deleted and freed_for agree.
    let thousand = "7".repeat(1000);
    let bench = Bench::with(&["done"], &[("locked/file.bin", &thousand)], |done| {
        std::fs::set_permissions(done.join("locked"), std::fs::Permissions::from_mode(0o555))
            .unwrap();
    });
    let (_, mark) = bench.remove("done");
    let entry = bench.entry(mark, "done");
    let out = bench.child(mark);
    let Some(Ended::Deleted(bytes)) = out.ended else {
        panic!("{out:?}");
    };
    assert!(!entry.exists(), "{out:?}");
    assert!(bytes >= 1000, "{bytes}");
    let deleted: Vec<u64> = bench
        .steps(mark)
        .iter()
        .filter_map(|step| match step {
            Step::Deleted { bytes, .. } => Some(*bytes),
            _ => None,
        })
        .collect();
    assert_eq!(deleted, [bytes]);
    let read = Removed::at(&bench.state)
        .read(
            &bench.f.ws,
            jiff::Timestamp::now(),
            std::time::Duration::MAX,
        )
        .unwrap();
    let line = read
        .entries
        .iter()
        .find(|e| e.id == mark)
        .expect("its Removed line");
    assert_eq!(
        line.bytes_freed,
        Some(bytes),
        "one freed_for line, the child's count"
    );

    // Another disk mounted below: not entered, the entry set aside.
    let bench = Bench::new(&["done"]);
    let (_, mark) = bench.remove("done");
    let entry = bench.entry(mark, "done");
    let mounts = MountedAt("mnt".to_owned());
    let out = bench.child_with(mark, &HeldWalk::new().with_mounts(&mounts));
    assert_eq!(
        out.ended,
        Some(Ended::SetAside(SetAsideWhy::ChangedAfterRemoval)),
        "{out:?}"
    );
    assert!(entry.is_dir());
    assert!(!bench.kinds(mark).contains(&StepKind::Deleting));
}
