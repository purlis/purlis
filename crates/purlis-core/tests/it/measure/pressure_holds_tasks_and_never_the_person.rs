// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **`pressure_holds_tasks_and_never_the_person`** (R-542, design §12), with the cases phase 2
//! holds (D3, #8163): 50 GB / 10% on two filesystems, the 5 GB hysteresis, the floor reading,
//! and no build output cleared by the reading itself: clearing is the sweeper's.
//! D5 (#8208) adds the task hold and the resume, by the disk's own numbers: 15 and 20 GB on 1 TB, 2
//! and 3 GB on 20 GB. Start anyway, the one start per reading and the person's New branch are the
//! app's (`handoff/tests/waits_for_disk.rs`). D4 adds the clearing above and at the floor.

use std::sync::Arc;

use purlis_core::diskwait;
use purlis_core::forge::budget::VirtualClock;
use purlis_core::reposmodel::Pressure;
use purlis_core::sweep::Limits;

use super::{GB, MINUTE, advance_to_its_due, both_lanes, then_idle, two_disks, worker_on};

#[test]
fn pressure_holds_tasks_and_never_the_person() {
    // alpha: 400 GB, so 50 GB; beta: 1 TB, so 100 GB.
    let disks = two_disks(60 * GB, 400 * GB, 120 * GB, 1_000 * GB);
    let clock = Arc::new(VirtualClock::new(1_764_000_000_000, 0));
    let worker = worker_on(&disks, &clock);
    then_idle(&clock, || worker.swept(&both_lanes(), &[]));
    let pressure = |worker: &purlis_core::measure::worker::Worker| -> Vec<Pressure> {
        worker
            .disks()
            .disks
            .into_iter()
            .map(|disk| disk.pressure)
            .collect()
    };
    assert_eq!(pressure(&worker), [Pressure::Off, Pressure::Off]);

    // Each step is one 60 s reading: (alpha's free, beta's free, what each disk reads).
    let on50 = Pressure::On { threshold: 50e9 };
    let on100 = Pressure::On { threshold: 100e9 };
    let steps = [
        (
            49,
            120,
            [on50.clone(), Pressure::Off],
            "50 GB on the small disk",
        ),
        (
            60,
            99,
            [Pressure::Off, on100.clone()],
            "10% on the large one; the small off past 55",
        ),
        (
            54,
            104,
            [Pressure::Off, on100.clone()],
            "on stays on until the threshold plus 5 GB",
        ),
        (52, 105, [Pressure::Off, Pressure::Off], "off at 105"),
        (
            14,
            105,
            [Pressure::Floor, Pressure::Off],
            "under 15 GB is the floor",
        ),
        (
            15,
            105,
            [on50.clone(), Pressure::Off],
            "at 15 GB it is pressure, not the floor",
        ),
        (54, 105, [on50, Pressure::Off], "and holds until 55"),
        (55, 105, [Pressure::Off, Pressure::Off], "off at 55"),
    ];
    for (alpha, beta, is, why) in steps {
        disks.volumes.set_free(&disks.alpha, alpha * GB);
        disks.volumes.set_free(&disks.beta, beta * GB);
        advance_to_its_due(&clock, MINUTE);
        assert_eq!(pressure(&worker), is, "{why}");
    }

    // At the floor, the reading by itself clears nothing: that is the sweeper's to do.
    disks.volumes.set_free(&disks.alpha, GB);
    advance_to_its_due(&clock, MINUTE);
    assert_eq!(pressure(&worker)[0], Pressure::Floor);
    for root in [&disks.alpha, &disks.beta] {
        assert!(
            root.join("api/lane/target/debug/app").exists(),
            "{} keeps its build output",
            root.display()
        );
    }

    // D5: (free, whether a new task waits, whether a waiting one starts), on each disk by itself.
    const TENTH: u64 = GB / 10;
    let on_1_tb = [
        (150 * TENTH - 1, true, false),
        (150 * TENTH, false, false),
        (200 * TENTH - 1, false, false),
        (200 * TENTH, false, true),
    ];
    let on_20_gb = [
        (20 * TENTH - 1, true, false),
        (20 * TENTH, false, false),
        (30 * TENTH - 1, false, false),
        (30 * TENTH, false, true),
    ];
    let limits = Limits::default();
    for (size, rows) in [(1_000 * GB, on_1_tb), (20 * GB, on_20_gb)] {
        for (free, holds, resumes) in rows {
            // The other disk has 400 GB free, and lets nothing through.
            let disks = two_disks(free, size, 400 * GB, 1_000 * GB);
            let clock = Arc::new(VirtualClock::new(1_764_000_000_000, 0));
            let worker = worker_on(&disks, &clock);
            let room = worker.room(&disks.alpha).expect("its disk");
            assert_eq!(
                (
                    diskwait::holds(Some(room), false, &limits),
                    diskwait::resumes(room, &limits)
                ),
                (holds, resumes),
                "{free} free of {size}"
            );
            // Above the floor, one still waits where others do.
            assert!(diskwait::holds(Some(room), true, &limits), "{free}");
            let other = worker.room(&disks.beta).expect("its disk");
            assert!(!diskwait::holds(Some(other), false, &limits));
        }
    }
}
