// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **One filesystem reached by two folders is one disk** (R-255, design §5.4): a walk up by
//! device stops at `/Users` for one folder and at `/private/tmp` for another on macOS, where
//! both are firmlinks into the one Data volume, and a bind mount does the same on Linux. Free
//! space is read per filesystem, so the two are one `Disk`, read once, its notice in each
//! workspace it holds.

use std::sync::Arc;

use purlis_core::forge::budget::VirtualClock;
use purlis_core::measure::Volumes;
use purlis_core::reposmodel::Pressure;

use super::{GB, both_lanes, then_idle, two_disks, worker_on};

#[test]
fn two_walk_roots_on_one_device_give_one_disk() {
    let mut disks = two_disks(40 * GB, 400 * GB, 0, 0);
    // beta's folders are reached by a second root of alpha's disk, not a disk of their own.
    disks.volumes = Arc::new(
        Volumes::new()
            .disk(&disks.alpha, 40 * GB, 400 * GB)
            .also(&disks.beta, &disks.alpha),
    );
    let clock = Arc::new(VirtualClock::new(1_764_000_000_000, 0));
    let worker = worker_on(&disks, &clock);

    then_idle(&clock, || worker.swept(&both_lanes(), &[]));

    let seen = worker.disks();
    assert_eq!(
        seen.disks
            .iter()
            .map(|disk| (disk.mount.clone(), disk.pressure.clone()))
            .collect::<Vec<_>>(),
        [(
            disks.alpha.display().to_string(),
            Pressure::On { threshold: 50e9 }
        )],
        "one filesystem, one disk, under its one name"
    );
    assert_eq!(
        disks.volumes.reads(),
        2,
        "read once after the sweep and once after the pass"
    );
    for ws in ["alpha", "beta"] {
        assert_eq!(
            seen.notices.get(ws).map(Vec::len),
            Some(1),
            "{ws}'s folders are on it: {:?}",
            seen.notices
        );
    }
}

#[cfg(target_os = "macos")]
#[test]
fn on_macos_the_checkout_and_the_temp_folder_are_one_data_volume() {
    // The real one: `/Users/…` and `/private/var/folders/…` are firmlinks into the Data volume,
    // where a walk up by device stops at `/Users` and at `/private`.
    use purlis_core::measure::volume;
    let here = volume::mount(std::path::Path::new(env!("CARGO_MANIFEST_DIR"))).expect("named");
    let temp = volume::mount(&std::env::temp_dir()).expect("named");
    assert_eq!(here, temp, "one filesystem, one name");
    assert_eq!(here.name, std::path::Path::new("/System/Volumes/Data"));
}
