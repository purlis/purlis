// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **On a runner caches go last too** (D-DISK-2, D-DISK-12, #10751), by the same function: a look
//! that cleared the build outputs clears an idle project's caches where the disk is still low, and
//! the runner's event log says so.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use purlis_core::eventlog;
use purlis_core::forge::budget::Time as _;
use purlis_core::sweep::CACHES_CLEARED_KIND;
use purlis_core::sweep::caches::home_in;
use purlis_host::{ChatsHere, Clears as _, KnownChat, OpenHere};

use super::{Bench, CHAT, GB, PROJECT, a_project};

const MINUTE: u64 = 60_000;
const DAY: u64 = 24 * 60 * MINUTE;

/// The project's caches, `gb` large, last used by a chat that started `days` before the first
/// look, which is had here: two hours after they were written.
fn idle(bench: &Bench, gb: u64, days: u64) -> PathBuf {
    let home = caches_of(bench, &bench.plane, gb);
    let first = bench.used() + 120 * MINUTE;
    started(&home, first - days * DAY);
    bench.look_at(first);
    home
}

/// Caches of the project copy at `plane`, `gb` large.
fn caches_of(bench: &Bench, plane: &Path, gb: u64) -> PathBuf {
    let home = home_in(&bench.root.join("data"), plane);
    std::fs::create_dir_all(home.join("npm")).unwrap();
    std::fs::write(home.join(".purlis-project"), plane.display().to_string()).unwrap();
    bench
        .disk
        .outputs
        .lock()
        .unwrap()
        .push((home.clone(), gb * GB));
    home
}

/// A chat last started with the caches `home` at `at`, in milliseconds since the epoch.
fn started(home: &Path, at: u64) {
    std::fs::File::options()
        .write(true)
        .open(home.join(".purlis-project"))
        .unwrap()
        .set_modified(std::time::UNIX_EPOCH + Duration::from_millis(at))
        .unwrap();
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

    let leaving = bench.open_in(&bench.plane);
    bench.host.leaving.borrow_mut().push(leaving);
    later(&bench, 1);
    assert!(home.exists(), "a chat closed there has not gone yet");
    bench.host.leaving.borrow_mut().clear();

    bench.knows(CHAT, &bench.plane, false);
    later(&bench, 1);
    assert!(home.exists(), "a chat is not known to have ended");
    bench.host.known.borrow_mut().clear();

    bench.knows(CHAT, &bench.plane, true);
    later(&bench, 1);
    assert!(!home.exists(), "it ended");
}

/// 5 GB free is not low, and too little for a send of 7: room is made for it of build outputs alone,
/// for what waits is told soon whether there is room (D-DISK-8).
#[test]
fn a_send_or_a_start_that_waits_for_room_clears_no_caches() {
    purlis_core::unsteered!();
    let bench = Bench::new(5, 20);
    let home = idle(&bench, 2, 39);
    later(&bench, 31);
    assert!(home.exists(), "the disk is not low");

    bench
        .runner
        .make_room(&bench.host, 7 * GB, Duration::from_secs(20));

    assert!(home.exists());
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

/// A host nobody is open in, which counts how often a project of it is held, and stops the second
/// hold as it is let go: the first is let go before the caches are looked at, the second after the
/// rename, before anything is deleted.
struct Nobody {
    projects: PathBuf,
    holds: Arc<AtomicUsize>,
    second: Mutex<Option<BeforeTheDelete>>,
}

struct BeforeTheDelete {
    is_here: Sender<()>,
    goes_on: Receiver<()>,
}

impl Drop for BeforeTheDelete {
    fn drop(&mut self) {
        let _ = self.is_here.send(());
        let _ = self.goes_on.recv();
    }
}

impl ChatsHere for Nobody {
    fn projects(&self) -> Option<PathBuf> {
        Some(self.projects.clone())
    }

    fn known(&self) -> Vec<KnownChat> {
        Vec::new()
    }

    fn open(&self, _: &Path) -> Vec<OpenHere> {
        Vec::new()
    }

    fn hold(&self, _: &Path) -> Option<Box<dyn Send>> {
        if self.holds.fetch_add(1, Ordering::SeqCst) != 1 {
            return Some(Box::new(()));
        }
        Some(match self.second.lock().unwrap().take() {
            Some(second) => Box::new(second),
            None => Box::new(()),
        })
    }
}

/// Two idle projects on a disk under its floor. While a look deletes the first one's caches, a
/// start that asks for room has its answer, and a second look judges neither.
///
/// The delete goes on only once both have answered, so where one waits for it this test never ends:
/// nextest stops it, and that is its failure. No clock is read (R-606).
#[test]
fn an_ask_for_room_waits_for_no_caches_to_be_deleted_and_a_second_look_judges_none() {
    purlis_core::unsteered!();
    let bench = Bench::new(1, 20);
    let projects = bench.root.join("data").join("projects");
    let other = a_project(&projects.join("01J9PRJCT00000000000000001"));
    let second = caches_of(&bench, &other, 1);
    let first = idle(&bench, 1, 39);
    started(&second, bench.clock.wall() - 35 * DAY);
    bench.clock.advance(31 * MINUTE);
    let nobody = |stops| Nobody {
        projects: projects.clone(),
        holds: Arc::default(),
        second: Mutex::new(stops),
    };
    let (is_here, here) = channel();
    let (go_on, goes_on) = channel();
    let looks = nobody(Some(BeforeTheDelete { is_here, goes_on }));
    let asks = nobody(None);

    std::thread::scope(|scope| {
        // Dropped with this closure, so a failure here lets the look go on.
        let go_on = go_on;
        let runner = &bench.runner;
        scope.spawn(move || runner.look(&looks));
        here.recv().expect("the look comes to delete");
        assert!(!first.exists(), "it is set aside");

        runner.make_room(&asks, 0, Duration::from_secs(20));
        runner.look(&asks);

        assert!(second.exists());
        let _ = go_on.send(());
    });

    assert_eq!(asks.holds.load(Ordering::SeqCst), 0, "one look judges");
    assert!(!second.exists(), "the first look goes on to it");
}
