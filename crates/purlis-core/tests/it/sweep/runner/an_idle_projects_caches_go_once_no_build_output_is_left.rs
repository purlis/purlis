// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **On a runner caches go last too** (D-DISK-2, D-DISK-12, #10751), by the same function: a look
//! that cleared the build outputs clears an idle project's caches where the disk is still low, and
//! the runner's event log says so.

use std::path::PathBuf;
use std::time::Duration;

use purlis_core::eventlog;
use purlis_core::forge::budget::Time as _;
use purlis_core::sweep::CACHES_CLEARED_KIND;
use purlis_core::sweep::caches::home_in;

use super::{Bench, CHAT, GB, PROJECT};

const MINUTE: u64 = 60_000;
const DAY: u64 = 24 * 60 * MINUTE;

/// The project's caches, `gb` large, last used by a chat that started `days` before the first
/// look, which is had here: two hours after they were written.
fn idle(bench: &Bench, gb: u64, days: u64) -> PathBuf {
    let home = home_in(&bench.root.join("data"), &bench.plane);
    std::fs::create_dir_all(home.join("npm")).unwrap();
    let note = home.join(".purlis-project");
    std::fs::write(&note, bench.plane.display().to_string()).unwrap();
    bench
        .disk
        .outputs
        .lock()
        .unwrap()
        .push((home.clone(), gb * GB));
    let first = bench.used() + 120 * MINUTE;
    let started = std::time::UNIX_EPOCH + Duration::from_millis(first - days * DAY);
    std::fs::File::options()
        .write(true)
        .open(note)
        .unwrap()
        .set_modified(started)
        .unwrap();
    bench.look_at(first);
    home
}

/// The next look, `minutes` later by both clocks.
fn later(bench: &Bench, minutes: u64) {
    bench.clock.advance(minutes * MINUTE);
    bench.look_at(bench.clock.wall());
}

/// 20 GB: low is under 5.
#[test]
fn a_runner_clears_an_idle_projects_caches_once_its_clock_was_steady_for_half_an_hour() {
    purlis_core::unsteered!();
    for (days, goes) in [(31, true), (29, false)] {
        let bench = Bench::new(3, 20);
        let home = idle(&bench, 2, days);
        assert!(home.exists(), "a host that just began knows no age");

        later(&bench, 31);

        assert_eq!(!home.exists(), goes, "{days} days");
        assert!(bench.plane.is_dir());
        let device = purlis_core::machine::device_id(&bench.root.join("config")).unwrap();
        let events = bench.root.join("data").join("events").join(device);
        let said: Vec<_> = eventlog::read(&events)
            .unwrap_or_default()
            .into_iter()
            .filter(|event| event.kind == CACHES_CLEARED_KIND)
            .map(|event| event.body)
            .collect();
        assert_eq!(said.len(), usize::from(goes), "{days} days: {said:?}");
        for body in said {
            assert_eq!(body["project"], PROJECT);
            assert_eq!(body["why"], "pressure");
        }
    }
}

#[test]
fn a_runner_keeps_caches_where_the_build_outputs_were_enough() {
    purlis_core::unsteered!();
    let bench = Bench::new(3, 20);
    let folder = bench.built("one", 3);
    let home = idle(&bench, 2, 31);

    later(&bench, 31);

    assert!(!super::has_its_target(&folder));
    assert!(home.exists());
}

#[test]
fn a_runner_keeps_the_caches_of_a_project_a_chat_is_or_may_be_open_in() {
    purlis_core::unsteered!();
    let bench = Bench::new(1, 20);
    let home = idle(&bench, 2, 39);

    bench.host.starting.set(true);
    later(&bench, 31);
    assert!(home.exists(), "a chat is starting");
    bench.host.starting.set(false);

    let open = bench.open_in(&bench.plane);
    bench.host.open.borrow_mut().push(open);
    later(&bench, 1);
    assert!(home.exists(), "a chat is open");
    bench.host.open.borrow_mut().clear();

    bench.knows(CHAT, &bench.plane, false);
    later(&bench, 1);
    assert!(home.exists(), "a chat is not known to have ended");
    bench.host.known.borrow_mut().clear();

    bench.knows(CHAT, &bench.plane, true);
    later(&bench, 1);
    assert!(!home.exists(), "it ended");
}

/// A clock set a month on would make every project idle.
#[test]
fn a_runner_whose_clock_jumped_keeps_the_caches() {
    purlis_core::unsteered!();
    let bench = Bench::new(1, 20);
    let home = idle(&bench, 2, 5);
    later(&bench, 31);

    bench.look_at(bench.clock.wall() + 30 * DAY);

    assert!(home.exists());
}
