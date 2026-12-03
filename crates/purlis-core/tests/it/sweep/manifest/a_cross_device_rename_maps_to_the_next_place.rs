// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-112: a cross-device rename maps to the next place** (design §3.4, D22.1): `EXDEV` is
//! matched as [`std::io::ErrorKind::CrossesDevices`], and a real rename between two
//! filesystems, handed back by the move's rename seam, sends the entry to the next trash place.
//! Linux runs it in CI (its temp folder and `/dev/shm`); macOS on the lane's Mac with plain
//! `cargo test`, where two writable filesystems are found; Windows is G1's.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use purlis_core::sweep::PlaceRoot;
use purlis_core::sweep::trash::{self, Landed, Rename};
use purlis_same_user::{HeldDirectory, PrivateDirectory};

use super::super::trash::{WS, laid};

/// The device a folder is on.
fn device(dir: &Path) -> Option<u64> {
    use std::os::unix::fs::MetadataExt as _;
    std::fs::metadata(dir).ok().map(|m| m.dev())
}

/// A writable folder on another filesystem than `here`, made for this test, where one is found.
fn another_filesystem(here: &Path) -> Option<tempfile::TempDir> {
    let ours = device(here)?;
    let mut candidates: Vec<PathBuf> = vec!["/dev/shm".into(), "/run/user".into()];
    if let Some(runtime) = std::env::var_os("XDG_RUNTIME_DIR") {
        candidates.push(runtime.into());
    }
    candidates.extend(["/tmp".into(), "/private/tmp".into(), "/var/tmp".into()]);
    if let Ok(volumes) = std::fs::read_dir("/Volumes") {
        candidates.extend(volumes.flatten().map(|v| v.path()));
    }
    candidates
        .into_iter()
        .filter(|dir| device(dir).is_some_and(|dev| dev != ours))
        .find_map(|dir| tempfile::tempdir_in(dir).ok())
}

/// **The move's rename, whose first try is a real rename to another filesystem**: its error is
/// the system's own, handed back untouched; every later try renames on the disk.
struct AcrossOnce {
    from: PathBuf,
    to: PathBuf,
    seen: Mutex<Vec<io::Error>>,
}

impl Rename for AcrossOnce {
    fn rename(
        &self,
        held: &HeldDirectory,
        name: &str,
        into: &PrivateDirectory,
        to: &str,
    ) -> io::Result<()> {
        let mut seen = self.seen.lock().unwrap();
        if seen.is_empty() {
            let why = std::fs::rename(&self.from, &self.to).expect_err("a cross-device rename");
            seen.push(io::Error::from(why.kind()));
            return Err(why);
        }
        trash::OnDisk.rename(held, name, into, to)
    }
}

#[test]
fn a_cross_device_rename_maps_to_the_next_place() {
    purlis_core::unsteered!();
    // The raw error itself, on every OS this runs on.
    let exdev = io::Error::from_raw_os_error(libc::EXDEV);
    assert_eq!(exdev.kind(), io::ErrorKind::CrossesDevices);
    assert!(trash::is_another_disk(&exdev));
    assert!(!trash::is_another_disk(&io::Error::from_raw_os_error(
        libc::EACCES
    )));

    let l = laid();
    let Some(other) = another_filesystem(&l.state) else {
        assert!(
            std::env::var_os("CI").is_none() || !cfg!(target_os = "linux"),
            "no second filesystem on a Linux CI runner"
        );
        use std::io::Write as _;
        let _ = writeln!(
            io::stderr(),
            "skipped the real rename: no second writable filesystem is mounted here"
        );
        return;
    };
    let from = l.state.join("crossing");
    std::fs::write(&from, "across\n").unwrap();
    let rename = AcrossOnce {
        from,
        to: other.path().join("crossing"),
        seen: Mutex::default(),
    };
    let entry = l.folder("api", "fix-x");
    let id = ulid::Ulid::from_parts(1_764_000_000_000, 12);
    let landed = trash::move_in(&l.places(), WS, &entry, id, &rename).unwrap();
    let seen = rename.seen.lock().unwrap();
    assert_eq!(
        seen.iter().map(io::Error::kind).collect::<Vec<_>>(),
        [io::ErrorKind::CrossesDevices],
        "the real error"
    );
    match landed {
        Landed::Trash { place, .. } => assert_eq!(place.at, PlaceRoot::Project, "{place:?}"),
        other => panic!("not the next place: {other:?}"),
    }
    assert!(!entry.exists());
}
