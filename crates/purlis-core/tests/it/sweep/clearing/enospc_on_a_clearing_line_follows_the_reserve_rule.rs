// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-637, R-134**: a full disk on a `clearing_entry` line spends the reserve, the line is
//! written, and the mark ends `cleared`; no new clearing starts until the reserve is made again,
//! and one starts once it can be. A disk full past the reserve stops the clearing there, its
//! mark `cleared` over what had already moved by the next recovery.

use std::sync::Arc;

use purlis_core::sweep::clearing::NotCleared;
use purlis_core::sweep::intent::StateRecords;
use purlis_core::sweep::{FailWhy, FullVolume, StepKind};

use super::{Ask, Bench};

const RESERVE: u64 = 4096;

/// The length of the file of the one mark there is.
fn mark_bytes(bench: &Bench) -> u64 {
    let (mark, _) = bench.marks().remove(0);
    std::fs::metadata(bench.records.file_of(mark.id))
        .unwrap()
        .len()
}

/// A bench with two outputs in `one` and one in `two`, its records on a fake disk whose reserve
/// is made.
fn on_a_volume() -> (Bench, Arc<FullVolume>, StateRecords) {
    let bench = Bench::new(&["one", "two"]);
    bench.build("one", "target");
    bench.build("one", "node_modules");
    bench.build("two", "target");
    let volume = Arc::new(FullVolume::new());
    let records = StateRecords::on(&bench.state, volume.clone(), RESERVE)
        .with_project(&bench.project_state)
        .with_plane(&bench.plane);
    records.ready().unwrap();
    (bench, volume, records)
}

#[test]
fn enospc_on_a_clearing_line_follows_the_reserve_rule() {
    purlis_core::unsteered!();
    // How long the first line is: room for it, and for no more.
    let (probe, _, records) = on_a_volume();
    let one = probe.at("one");
    let first = {
        let cleared = probe.clear_in(
            &records,
            "one",
            &Ask::default(),
            &[one.join("target")],
            probe.later(),
        );
        assert_eq!(cleared.entries.len(), 1, "{cleared:?}");
        let (mark, _) = probe.marks().remove(0);
        let text = std::fs::read_to_string(probe.records.file_of(mark.id)).unwrap();
        u64::try_from(text.lines().next().unwrap().len()).unwrap() + 1
    };

    let (bench, volume, records) = on_a_volume();
    let paths = ["target", "node_modules"].map(|below| bench.at("one").join(below));
    let theirs = bench.at("two").join("target");
    let now = bench.since_changed(&theirs, 120).max(bench.later());
    volume.set_free(Some(first));
    let cleared = bench.clear_in(&records, "one", &Ask::default(), &paths, now);
    assert_eq!(cleared.entries, paths, "{cleared:?}");
    assert!(!records.has_reserve().unwrap(), "spent");
    assert_eq!(bench.kinds().last(), Some(&StepKind::Cleared));

    // No room for the reserve: the next clearing marks nothing and moves nothing.
    volume.set_free(Some(RESERVE - 1));
    let refused = bench.clear_in(
        &records,
        "two",
        &Ask::default(),
        std::slice::from_ref(&theirs),
        now,
    );
    assert_eq!(
        refused.refused,
        [(theirs.clone(), NotCleared::Failed(FailWhy::DiskFull))]
    );
    assert!(theirs.join("made.txt").is_file());
    assert_eq!(bench.marks().len(), 1);

    volume.set_free(None);
    let cleared = bench.clear_in(
        &records,
        "two",
        &Ask::default(),
        std::slice::from_ref(&theirs),
        now,
    );
    assert_eq!(cleared.entries, [theirs], "{cleared:?}");
    assert!(records.has_reserve().unwrap(), "made again");
}

#[test]
fn a_disk_full_past_the_reserve_stops_a_clearing_where_recovery_ends_it() {
    purlis_core::unsteered!();
    let (probe, _, records) = on_a_volume();
    let target = probe.at("one").join("target");
    probe.clear_in(
        &records,
        "one",
        &Ask::default(),
        std::slice::from_ref(&target),
        probe.later(),
    );
    let whole = mark_bytes(&probe);

    let (bench, volume, records) = on_a_volume();
    let paths = ["target", "node_modules"].map(|below| bench.at("one").join(below));
    let now = bench.later();
    // Room for the first output's lines, never for the second's, and no reserve comes back.
    volume.removes_fail(true);
    volume.set_free(Some(whole - 1));
    let cleared = bench.clear_in(&records, "one", &Ask::default(), &paths, now);
    assert_eq!(cleared.entries, [paths[0].clone()], "{cleared:?}");
    assert_eq!(
        cleared.refused,
        [(paths[1].clone(), NotCleared::Failed(FailWhy::DiskFull))]
    );
    assert!(paths[1].join("made.txt").is_file());

    volume.removes_fail(false);
    volume.set_free(None);
    bench.recover(&records, now);
    assert_eq!(bench.kinds().last(), Some(&StepKind::Cleared));
    assert_eq!(bench.removed(now).len(), 1);
    assert!(paths[1].join("made.txt").is_file());
}
