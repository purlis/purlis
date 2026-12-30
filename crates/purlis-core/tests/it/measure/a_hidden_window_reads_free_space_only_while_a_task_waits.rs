// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Free space is read while every window is hidden only while a task waits for disk** (R-267,
//! D5, #8208; ADR 0086, amended 2026-12-29): one read per 60 s of the disk it waits for, and none
//! with no task waiting. Neither starts a process. Each good reading is told once, which is what a
//! waiting task resumes on; a reading that fails is told to no one.

use std::path::Path;
use std::sync::{Arc, Mutex};

use purlis_core::diskwait::Room;
use purlis_core::forge::budget::VirtualClock;
use purlis_core::forklock::counting;
use purlis_core::measure::Volumes;
use purlis_core::measure::worker::{Built, Shown, Worker};
use purlis_core::reposmodel::WaitingTask;
use purlis_core::sweep::Limits;

use super::{GB, MINUTE, Recorded, advance_to_its_due, project, readings, then_idle};

/// What a worker told of the disks waited for.
type Told = Arc<Mutex<Vec<Room>>>;

fn task(number: u64) -> WaitingTask {
    WaitingTask {
        number,
        title: format!("task {number}"),
    }
}

/// A worker over `plane`, every window hidden, counting in the scope it is started in.
fn hidden(plane: &Path, clock: &Arc<VirtualClock>, volumes: &Arc<Volumes>) -> (Worker, Told) {
    let told = Told::default();
    let shown = Shown::new();
    shown.set_every_hidden(true);
    let begun = clock.waits_begun();
    let worker = Worker::start_counted(
        Built {
            plane: plane.to_owned(),
            data: None,
            time: Arc::clone(clock) as _,
            measure: Arc::new(Recorded::default()) as _,
            volume: Arc::clone(volumes) as _,
            shown,
            limits: Limits::default(),
            changed: None,
            room: Some({
                let told = Arc::clone(&told);
                Arc::new(move |room| told.lock().unwrap().push(room))
            }),
            timer_fallback: false,
        },
        counting::carried(),
    )
    .expect("the worker starts");
    clock.until_waiting(begun + 1);
    (worker, told)
}

#[test]
fn a_hidden_window_reads_free_space_only_while_a_task_waits() {
    let p = project(&["lane"]);
    let other = tempfile::tempdir().unwrap();
    let volumes = Arc::new(Volumes::new().disk(&p.plane, 12 * GB, 1_000 * GB).disk(
        other.path(),
        400 * GB,
        1_000 * GB,
    ));
    let clock = Arc::new(VirtualClock::new(1_764_000_000_000, 0));
    let ((), tally) = counting::counted(|| {
        let (worker, told) = hidden(&p.plane, &clock, &volumes);
        // The sweep's own reading, hidden or not: the disk now holds a folder.
        then_idle(&clock, || worker.swept(&readings(&["lane"]), &[]));
        let before = volumes.reads();

        // No task waits: an hour passes and nothing is read.
        clock.advance(60 * MINUTE);
        assert_eq!(volumes.reads(), before, "no task waits, so nothing is read");
        assert!(told.lock().unwrap().is_empty());

        // One waits: its disk is read as it begins to, then once every 60 s.
        then_idle(&clock, || {
            worker.tasks_wait(vec![(p.plane.clone(), task(7))]);
        });
        assert_eq!(volumes.reads(), before + 1, "as it begins to wait");
        for minute in 1..=5 {
            advance_to_its_due(&clock, MINUTE);
            assert_eq!(
                volumes.reads(),
                before + 1 + minute,
                "one read of the one disk waited for, at minute {minute}"
            );
        }
        let read = told.lock().unwrap().clone();
        assert_eq!(read.len(), 6, "each reading is told once");
        assert!(read.iter().all(|room| room.free == 12 * GB));

        // One it could not read is told to no one, and the next is.
        volumes.unreadable(&p.plane, true);
        advance_to_its_due(&clock, MINUTE);
        assert_eq!(
            told.lock().unwrap().len(),
            6,
            "a failed reading resumes nothing"
        );
        volumes.unreadable(&p.plane, false);
        advance_to_its_due(&clock, MINUTE);
        assert_eq!(told.lock().unwrap().len(), 7);

        // None waits any more: nothing is read again.
        then_idle(&clock, || worker.tasks_wait(Vec::new()));
        let after = volumes.reads();
        clock.advance(60 * MINUTE);
        assert_eq!(
            volumes.reads(),
            after,
            "the last wait took its read with it"
        );
    });
    assert_eq!(tally.started, 0, "no process: {:?}", tally.programs);
}

#[test]
fn a_sweeps_own_reading_starts_no_waiting_task() {
    // A task's cut brings a sweep of its folder: the reading after it is no reading for the next.
    let p = project(&["lane"]);
    let volumes = Arc::new(Volumes::new().disk(&p.plane, 21 * GB, 1_000 * GB));
    let clock = Arc::new(VirtualClock::new(1_764_000_000_000, 0));
    let (worker, told) = hidden(&p.plane, &clock, &volumes);
    then_idle(&clock, || {
        worker.tasks_wait(vec![(p.plane.clone(), task(7)), (p.plane.clone(), task(8))]);
    });
    assert_eq!(told.lock().unwrap().len(), 1, "as the first began to wait");
    then_idle(&clock, || worker.swept(&readings(&["lane"]), &[]));
    assert_eq!(volumes.reads(), 2, "the sweep's reading was taken");
    assert_eq!(told.lock().unwrap().len(), 1, "and told to no task");
    advance_to_its_due(&clock, MINUTE);
    assert_eq!(told.lock().unwrap().len(), 2, "the next is at the minute");
}

#[test]
fn a_waiting_task_is_in_the_model_on_the_disk_it_waits_for() {
    // The disk holds no folder yet: it is shown, since a task waits for it.
    let p = project(&[]);
    let volumes = Arc::new(Volumes::new().disk(&p.plane, 12 * GB, 1_000 * GB));
    let clock = Arc::new(VirtualClock::new(1_764_000_000_000, 0));
    let (worker, _) = hidden(&p.plane, &clock, &volumes);
    then_idle(&clock, || {
        worker.tasks_wait(vec![(p.plane.clone(), task(7)), (p.plane.clone(), task(9))]);
    });
    let disks = worker.disks().disks;
    assert_eq!(disks.len(), 1);
    assert_eq!(disks[0].waiting_for_disk, [task(7), task(9)]);

    then_idle(&clock, || worker.tasks_wait(Vec::new()));
    assert!(worker.disks().disks.is_empty(), "nothing holds it any more");
}

#[test]
fn a_trash_deletion_is_told_to_the_tasks_that_wait_for_its_disk() {
    let p = project(&[]);
    let volumes = Arc::new(Volumes::new().disk(&p.plane, 12 * GB, 1_000 * GB));
    let clock = Arc::new(VirtualClock::new(1_764_000_000_000, 0));
    let (worker, told) = hidden(&p.plane, &clock, &volumes);
    then_idle(&clock, || {
        worker.tasks_wait(vec![(p.plane.clone(), task(7))]);
    });
    volumes.set_free(&p.plane, 21 * GB);
    then_idle(&clock, || worker.trash_emptied());
    let free: Vec<u64> = told.lock().unwrap().iter().map(|room| room.free).collect();
    assert_eq!(free, [12 * GB, 21 * GB], "read once, as the deletion ended");

    // None waits: a deletion reads nothing.
    then_idle(&clock, || worker.tasks_wait(Vec::new()));
    let reads = volumes.reads();
    then_idle(&clock, || worker.trash_emptied());
    assert_eq!(volumes.reads(), reads);
}
