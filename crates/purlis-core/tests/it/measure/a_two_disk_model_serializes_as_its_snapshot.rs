// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Every `Disk` field is filled from the readings** (R-283's later part, D3, H-12): two
//! `Volume` fakes, one under pressure. `read_at` is the clock's wall time at the reading,
//! `hysteresis` is `Limits.hysteresis` in bytes, so the window reads the dismissed notice's step
//! from the model and never holds the number, and `waiting_for_disk` is empty until phase 4's
//! D5. The mounts are the test's temporary folders, so they are named in the snapshot by role.
//!
//! `REPOSMODEL_SNAPSHOT_BLESS=1` writes the snapshot again, and its diff is read before it is
//! committed.

use std::sync::Arc;

use purlis_core::forge::budget::VirtualClock;
use purlis_core::reposmodel::{MergeWatchState, ReposModel};
use purlis_core::sweep::Limits;

use super::{GB, both_lanes, then_idle, two_disks, worker_on};

const SNAPSHOT: &str = "tests/it/measure/snapshots/a_two_disk_model.json";

#[test]
fn a_two_disk_model_serializes_as_its_snapshot() {
    let disks = two_disks(41 * GB, 500 * GB, 300 * GB, 2_000 * GB);
    let clock = Arc::new(VirtualClock::new(1_764_000_000_000, 0));
    let worker = worker_on(&disks, &clock);
    then_idle(&clock, || worker.swept(&both_lanes(), &[]));
    let mut seen = worker.disks();
    for disk in &mut seen.disks {
        assert_eq!(
            disk.hysteresis,
            5e9,
            "Limits.hysteresis in bytes: {:?}",
            Limits::default().hysteresis
        );
        assert!(disk.waiting_for_disk.is_empty());
        disk.mount = if disk.mount == disks.alpha.display().to_string() {
            "<alpha's disk>".to_owned()
        } else {
            "<beta's disk>".to_owned()
        };
    }
    let model = ReposModel {
        workspaces: Vec::new(),
        disks: seen.disks,
        proposal: None,
        merge_watch: MergeWatchState::NotYet,
        generation: 0,
        view_is_mounted: false,
        set_aside_notices: Vec::new(),
        badge: 0,
    };

    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(SNAPSHOT);
    let mut now = serde_json::to_string_pretty(&model).expect("the model serializes");
    now.push('\n');
    if purlis_core::bless::var("REPOSMODEL_SNAPSHOT_BLESS").is_some() {
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("the folder is made");
        std::fs::write(&path, &now).expect("the snapshot is written");
        return;
    }
    let was = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        was == now,
        "{} differs from what the model serializes as:\n{now}",
        path.display()
    );
}
