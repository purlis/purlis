// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **`Pressure::next` is a pure function** (R-256, D3.6, D3.9, design §5.4, C31): on below the
//! threshold, off only at the threshold plus 5 GB so the notice does not flap, and `Floor`
//! under 15 GB. The table is worked by hand from the design's numbers, on a 400 GB disk whose
//! 10% (40 GB) is under 50 GB, so its threshold is 50 GB; and on a 20 GB one, whose limits are
//! smaller (D-DISK-7).

use purlis_core::reposmodel::Pressure;
use purlis_core::sweep::Limits;

const GB: u64 = 1_000_000_000;

#[test]
fn pressure_turns_on_below_the_threshold_and_off_five_gb_above_it() {
    let limits = Limits::default();
    let size = 400 * GB;
    let on = Pressure::On { threshold: 50e9 };
    let off = Pressure::Off;
    // (free in GB, was, what it is now)
    let table = [
        (49, &off, &on),
        (49, &on, &on),
        (50, &off, &off),
        (50, &on, &on),
        (54, &off, &off),
        (54, &on, &on),
        (55, &off, &off),
        (55, &on, &off),
        (14, &off, &Pressure::Floor),
        (14, &on, &Pressure::Floor),
        (15, &off, &on),
        (15, &Pressure::Floor, &on),
        (54, &Pressure::Floor, &on),
        (55, &Pressure::Floor, &off),
    ];
    let wrong: Vec<String> = table
        .iter()
        .filter_map(|(free, was, is)| {
            let now = Pressure::next(free * GB, size, was, &limits);
            (now != **is).then(|| format!("{free} GB free, was {was:?}: {now:?}, not {is:?}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// **On a small disk, by its own limits** (D-DISK-7, #8347): 20 GB is low under 5, at its floor
/// under 2, and lets go at 6.
#[test]
fn on_a_twenty_gb_disk_pressure_turns_on_and_off_by_that_disk_s_limits() {
    let limits = Limits::default();
    let on = Pressure::On { threshold: 5e9 };
    let table = [
        (19, &Pressure::Off, &Pressure::Off),
        (5, &Pressure::Off, &Pressure::Off),
        (4, &Pressure::Off, &on),
        (2, &Pressure::Off, &on),
        (1, &on, &Pressure::Floor),
        (3, &Pressure::Floor, &on),
        (5, &on, &on),
        (6, &on, &Pressure::Off),
    ];
    for (free, was, is) in table {
        assert_eq!(
            &Pressure::next(free * GB, 20 * GB, was, &limits),
            is,
            "{free} GB free, was {was:?}"
        );
    }
}

#[test]
fn on_a_one_tb_disk_the_threshold_is_a_tenth_of_it() {
    assert_eq!(
        Pressure::next(99 * GB, 1_000 * GB, &Pressure::Off, &Limits::default()),
        Pressure::On { threshold: 100e9 }
    );
}
