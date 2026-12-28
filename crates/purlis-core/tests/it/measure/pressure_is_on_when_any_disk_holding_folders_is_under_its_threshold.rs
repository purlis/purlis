// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Pressure is read on each filesystem that holds branch folders** (R-255, D3.6, D9.5, C31,
//! design §5.4): never on one volume. `alpha`'s folders are on a 400 GB disk and `beta`'s on a
//! 1 TB one; one under its threshold turns pressure on for it alone, and its notice is in the
//! workspace whose folders it holds. 10% of 1 TB is 100 GB, so 99 GB free there is pressure,
//! though it is far above 50 GB.

use std::sync::Arc;

use purlis_core::forge::budget::VirtualClock;
use purlis_core::reposmodel::{DiskNotice, Pressure};

use super::{GB, MINUTE, advance_to_its_due, both_lanes, then_idle, two_disks, worker_on};

#[test]
fn pressure_is_on_when_any_disk_holding_folders_is_under_its_threshold() {
    let disks = two_disks(49 * GB, 400 * GB, 120 * GB, 1_000 * GB);
    let clock = Arc::new(VirtualClock::new(1_764_000_000_000, 0));
    let worker = worker_on(&disks, &clock);
    assert!(
        worker.disks().disks.is_empty(),
        "no disk is known before the sweep names a folder on it"
    );

    then_idle(&clock, || worker.swept(&both_lanes(), &[]));
    let seen = worker.disks();
    let by_mount: Vec<(String, Pressure)> = seen
        .disks
        .iter()
        .map(|disk| (disk.mount.clone(), disk.pressure.clone()))
        .collect();
    assert_eq!(
        by_mount,
        [
            (
                disks.alpha.display().to_string(),
                Pressure::On { threshold: 50e9 }
            ),
            (disks.beta.display().to_string(), Pressure::Off),
        ],
        "one disk per filesystem, each by its own threshold"
    );
    assert_eq!(
        seen.notices.get("alpha").cloned().unwrap_or_default(),
        [DiskNotice {
            mount: disks.alpha.display().to_string()
        }],
        "alpha's disk is low: its notice is alpha's"
    );
    assert!(
        seen.notices.get("beta").is_none_or(Vec::is_empty),
        "beta's disk is not: {:?}",
        seen.notices
    );

    disks.volumes.set_free(&disks.beta, 99 * GB);
    advance_to_its_due(&clock, MINUTE);
    let beta = worker
        .disks()
        .disks
        .into_iter()
        .find(|disk| disk.mount == disks.beta.display().to_string())
        .expect("beta's disk");
    assert_eq!(
        beta.pressure,
        Pressure::On { threshold: 100e9 },
        "10% of a 1 TB disk is 100 GB"
    );
    assert_eq!(
        worker
            .disks()
            .notices
            .get("beta")
            .cloned()
            .unwrap_or_default(),
        [DiskNotice {
            mount: disks.beta.display().to_string()
        }]
    );
}

#[test]
fn a_small_disk_is_held_to_its_own_limits_and_says_its_own_step() {
    // D-DISK-7: 40 GB is low under 10, and its step is 2. 12 GB free there is room enough.
    let disks = two_disks(12 * GB, 40 * GB, 120 * GB, 1_000 * GB);
    let clock = Arc::new(VirtualClock::new(1_764_000_000_000, 0));
    let worker = worker_on(&disks, &clock);
    then_idle(&clock, || worker.swept(&both_lanes(), &[]));
    let alpha = || {
        worker
            .disks()
            .disks
            .into_iter()
            .find(|disk| disk.mount == disks.alpha.display().to_string())
            .expect("alpha's disk")
    };
    assert_eq!(alpha().pressure, Pressure::Off, "12 GB of 40 GB is not low");
    assert_eq!(alpha().hysteresis, 2e9, "the step the window reads");

    disks.volumes.set_free(&disks.alpha, 9 * GB);
    advance_to_its_due(&clock, MINUTE);
    assert_eq!(alpha().pressure, Pressure::On { threshold: 10e9 });
}

#[test]
fn an_unreadable_disk_never_reads_as_plenty_of_space() {
    // Fails closed: a disk whose free space cannot be read keeps its last reading and its
    // pressure, and one never read is not shown at all, never as a disk with room.
    let disks = two_disks(30 * GB, 400 * GB, 120 * GB, 1_000 * GB);
    disks.volumes.unreadable(&disks.beta, true);
    let clock = Arc::new(VirtualClock::new(1_764_000_000_000, 0));
    let worker = worker_on(&disks, &clock);
    then_idle(&clock, || worker.swept(&both_lanes(), &[]));
    let seen = worker.disks();
    assert_eq!(seen.disks.len(), 1, "beta's disk was never read: {seen:?}");
    let read_at = seen.disks[0].read_at;

    disks.volumes.unreadable(&disks.alpha, true);
    disks.volumes.set_free(&disks.alpha, 300 * GB);
    advance_to_its_due(&clock, MINUTE);
    let alpha = worker.disks().disks.remove(0);
    assert_eq!(
        alpha.pressure,
        Pressure::On { threshold: 50e9 },
        "still low"
    );
    assert_eq!(alpha.free_bytes, 30e9, "its last reading");
    assert_eq!(alpha.read_at, read_at, "read when it was last read");
    assert_eq!(
        worker.disks().notices.get("alpha").map(Vec::len),
        Some(1),
        "its notice stays"
    );
}

#[test]
fn a_disk_that_answers_no_size_reads_as_unread_not_as_the_floor() {
    // A statfs of size 0 (a pseudo-filesystem, a mount gone stale) is no reading: the disk is
    // not shown at the floor, which would hold every task for a figure that means nothing.
    let disks = two_disks(0, 0, 120 * GB, 1_000 * GB);
    let clock = Arc::new(VirtualClock::new(1_764_000_000_000, 0));
    let worker = worker_on(&disks, &clock);
    then_idle(&clock, || worker.swept(&both_lanes(), &[]));
    let seen = worker.disks();
    assert_eq!(
        seen.disks
            .iter()
            .map(|disk| (disk.mount.clone(), disk.pressure.clone()))
            .collect::<Vec<_>>(),
        [(disks.beta.display().to_string(), Pressure::Off)],
        "alpha's answer is no reading"
    );
    assert!(seen.notices.is_empty(), "{:?}", seen.notices);
}
