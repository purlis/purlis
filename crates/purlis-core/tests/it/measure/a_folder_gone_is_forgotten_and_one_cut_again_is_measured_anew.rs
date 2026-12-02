// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A folder gone is forgotten, and one cut again under its name is measured anew** (R-252,
//! review of D2): a sweep of the whole workspace that no longer reads a folder drops its size;
//! one marked and found gone when its turn comes is dropped too; and a folder cut again under
//! the same name, read by the next sweep, is marked and measured, never shown with the old
//! figure.

use std::sync::Arc;

use purlis_core::forge::budget::VirtualClock;
use purlis_core::forklock::counting::Carried;
use purlis_core::measure::worker::{Cause, Shown};

use super::{Recorded, SECOND, advance_to_its_due, folder, project, readings, then_idle, worker};

#[test]
fn a_folder_gone_is_forgotten_and_one_cut_again_is_measured_anew() {
    let p = project(&["lane", "other"]);
    let clock = Arc::new(VirtualClock::new(1_764_000_000_000, 0));
    let measure = Arc::new(Recorded::default());
    let worker = worker(
        &p.plane,
        &clock,
        &measure,
        &Shown::new(),
        Carried::default(),
        None,
    );
    let whole = ["alpha".to_owned()];
    then_idle(&clock, || worker.set_view_open(true));
    then_idle(&clock, || {
        worker.swept(&readings(&["lane", "other"]), &whole)
    });
    assert!(worker.sizes().contains_key(&folder("lane")));

    // Removed by hand: the next whole sweep does not read it, and its size goes.
    let lane = purlis_core::worktree::path_for(&p.plane, "alpha", "api", "lane").unwrap();
    std::fs::remove_dir_all(&lane).unwrap();
    then_idle(&clock, || worker.swept(&readings(&["other"]), &whole));
    assert!(
        !worker.sizes().contains_key(&folder("lane")),
        "{:?}",
        worker.sizes()
    );

    // Cut again under its name: the next sweep reads it, and it is measured anew.
    std::fs::create_dir_all(lane.join("target")).unwrap();
    std::fs::write(lane.join("Cargo.toml"), "[package]\n").unwrap();
    then_idle(&clock, || {
        worker.swept(&readings(&["lane", "other"]), &whole)
    });
    let walks = measure.walks_of(&p.plane, "lane");
    clock.advance(29 * SECOND);
    advance_to_its_due(&clock, SECOND);
    assert_eq!(
        measure.walks_of(&p.plane, "lane"),
        walks + 1,
        "measured anew"
    );

    // Marked, and gone by its turn: dropped, not walked.
    std::fs::remove_dir_all(&lane).unwrap();
    then_idle(&clock, || worker.dirtied(folder("lane"), Cause::Removed));
    clock.advance(29 * SECOND);
    advance_to_its_due(&clock, SECOND);
    assert_eq!(
        measure.walks_of(&p.plane, "lane"),
        walks + 1,
        "a gone folder is not walked"
    );
    assert!(!worker.sizes().contains_key(&folder("lane")));
    assert!(worker.sizes().contains_key(&folder("other")));
}
