// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A disk under pressure sets the measure pace** (D3, design §5.2, C69): with the view closed
//! a folder is measured again at most once per 10 min, and while any disk holding folders is
//! under pressure at most once per 2 min. The worker reads the pressure from its own reading
//! of the disks; nothing outside it sets it.

use std::sync::Arc;

use purlis_core::forge::budget::VirtualClock;
use purlis_core::forklock::counting::Carried;
use purlis_core::measure::Volumes;
use purlis_core::measure::worker::{Cause, Shown};

use super::{
    GB, MINUTE, Recorded, advance_to_its_due, folder, project, readings, then_idle, worker_with,
};

#[test]
fn a_disk_under_pressure_sets_the_measure_pace() {
    // (free on a 400 GB disk, walks of `lane` 2 min after it was marked, why)
    for (free, walks, why) in [
        (49 * GB, 2, "under pressure: measured again at 2 min"),
        (
            120 * GB,
            1,
            "with room and the view closed: not before 10 min",
        ),
    ] {
        let p = project(&["lane"]);
        let volumes = Arc::new(Volumes::new().disk(&p.plane, free, 400 * GB));
        let clock = Arc::new(VirtualClock::new(1_764_000_000_000, 0));
        let measure = Arc::new(Recorded::default());
        let worker = worker_with(
            &p.plane,
            &clock,
            &measure,
            volumes as _,
            &Shown::new(),
            Carried::default(),
            None,
            false,
        );
        then_idle(&clock, || worker.swept(&readings(&["lane"]), &[]));
        assert_eq!(measure.walks_of(&p.plane, "lane"), 1, "the launch pass");
        then_idle(&clock, || {
            worker.dirtied(folder("lane"), Cause::ToolCallEnded)
        });

        advance_to_its_due(&clock, 2 * MINUTE);

        assert_eq!(measure.walks_of(&p.plane, "lane"), walks, "{why}");
    }
}
