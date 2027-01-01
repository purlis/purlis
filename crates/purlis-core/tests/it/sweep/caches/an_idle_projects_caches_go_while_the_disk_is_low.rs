// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **#10751's second and third boxes**: with the disk low, a project no chat was started in for 31
//! days loses its caches, and one started in 29 days ago, or with a chat open, keeps them; with the
//! disk not low nothing goes. The longest idle goes first, until one step past the threshold.

use super::Bench;

#[test]
fn with_the_disk_low_a_project_idle_for_31_days_loses_its_caches_and_one_for_29_keeps_them() {
    purlis_core::unsteered!();
    // Low, and under the floor.
    for free in [3, 1] {
        let bench = Bench::new(free);
        let idle = bench.idle("idle", 31);
        let used = bench.idle("used", 29);

        assert_eq!(bench.look(), std::slice::from_ref(&idle), "{free} GB free");

        assert!(!bench.has_its_caches(&idle));
        assert!(bench.has_its_caches(&used));
        assert!(idle.is_dir(), "only its caches went");
    }
}

#[test]
fn a_project_with_a_chat_open_keeps_its_caches_however_long_ago_it_started() {
    purlis_core::unsteered!();
    let bench = Bench::new(1);
    let open = bench.idle("open", 39);
    bench.open.borrow_mut().push(open.clone());

    assert!(bench.look().is_empty());
    assert!(bench.has_its_caches(&open));

    bench.open.borrow_mut().clear();
    assert_eq!(bench.look(), [open], "once it closed");
}

#[test]
fn with_the_disk_not_low_no_caches_go() {
    purlis_core::unsteered!();
    let bench = Bench::new(5);
    let idle = bench.idle("idle", 39);

    assert!(bench.look().is_empty());
    assert!(bench.has_its_caches(&idle));
}

/// Low under 5 GB, with room again at 6: each home gives 2 back.
#[test]
fn the_longest_idle_goes_first_and_it_stops_as_build_outputs_do() {
    purlis_core::unsteered!();
    for (free, goes) in [(4, 1), (3, 2), (1, 3)] {
        let bench = Bench::new(free);
        let third = bench.idle("a", 32);
        let first = bench.idle("b", 38);
        let second = bench.idle("c", 35);
        let fourth = bench.idle("d", 31);

        let went = bench.look();

        assert_eq!(went, [first, second, third][..goes], "{free} GB free");
        assert!(bench.has_its_caches(&fourth));
    }
}

/// What goes for the build outputs a pass already cleared is on its way: no caches go for it.
#[test]
fn what_is_cleared_and_not_deleted_yet_counts_as_free() {
    use purlis_core::reposmodel::Pressure;
    use purlis_core::sweep::Limits;
    use purlis_core::sweep::caches::{Clears, clear};
    use purlis_core::sweep::order::Room;

    purlis_core::unsteered!();
    let bench = Bench::new(3);
    let idle = bench.idle("idle", 39);
    let mut room = || {
        Ok(Room {
            coming: 3 * super::GB,
            ..bench.room()
        })
    };

    let went = clear(
        &Clears {
            data: &bench.data,
            now: bench.now(),
            limits: &Limits::default(),
            nobody: &|_| Ok(Box::new(())),
            stopped: &|| false,
            heard: &|_| {},
        },
        &Pressure::On { threshold: 5e9 },
        &mut room,
    );

    assert!(went.is_empty());
    assert!(bench.has_its_caches(&idle));
}
