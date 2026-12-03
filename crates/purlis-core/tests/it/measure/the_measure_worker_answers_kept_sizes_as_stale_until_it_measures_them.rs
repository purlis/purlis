// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The worker answers a relaunch's kept sizes as stale until it measures them** (R-579,
//! design §5.3): started over a sizes file, it answers each kept folder `Known { stale: true }`
//! before any `du`, and `stale: false` once its launch pass has walked it; the file then holds
//! the new figures.

use std::sync::Arc;

use purlis_core::forge::budget::VirtualClock;
use purlis_core::forklock::counting::Carried;
use purlis_core::measure::sizes::{FolderSizes, Sizes};
use purlis_core::measure::worker::Shown;
use purlis_core::reposmodel::Size;

use super::{Recorded, folder, project, readings, then_idle, worker};

#[cfg(unix)]
#[test]
fn the_measure_worker_answers_kept_sizes_as_stale_until_it_measures_them() {
    let p = project(&["lane"]);
    let data = tempfile::tempdir().unwrap();
    let mut kept = Sizes::load(data.path(), &p.plane);
    kept.set(
        folder("lane"),
        FolderSizes {
            total: Some(8 * 1024),
            build_outputs: Some(4 * 1024),
            measured_at: 1_763_000_000_000,
            dirty: false,
        },
    );
    kept.save().unwrap();
    let clock = Arc::new(VirtualClock::new(1_764_000_000_000, 0));
    let measure = Arc::new(Recorded::default());
    let worker = worker(
        &p.plane,
        &clock,
        &measure,
        &Shown::new(),
        Carried::default(),
        Some(data.path()),
    );

    assert!(
        matches!(
            worker.sizes().get(&folder("lane")),
            Some(Size::Known { total, stale: true, .. }) if *total == 8.0 * 1024.0
        ),
        "{:?}",
        worker.sizes()
    );
    assert_eq!(measure.walked().len(), 0, "before any du");

    then_idle(&clock, || worker.swept(&readings(&["lane"]), &[]));

    assert!(
        matches!(
            worker.sizes().get(&folder("lane")),
            Some(Size::Known { total, build_outputs, stale: false, .. })
                if *total == 4.0 * 1024.0 && *build_outputs == 4.0 * 1024.0
        ),
        "the fake's 4 KiB for each path: {:?}",
        worker.sizes()
    );
    assert_eq!(worker.generation(), 1);
    let file = Sizes::load(data.path(), &p.plane);
    assert_eq!(
        file.get(&folder("lane")).and_then(|f| f.total),
        Some(4 * 1024)
    );
}
