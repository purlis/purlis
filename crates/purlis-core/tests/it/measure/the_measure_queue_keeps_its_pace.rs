// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The measure queue keeps its pace** (R-245, design §5.2, C69): nothing before the launch
//! pass, which follows the open sweep; 2 measures out at once; a folder measured again at most
//! once per 10 min while the view is closed and pressure is off, as often as it is marked while
//! the view is open, and at most once per 2 min while pressure is on. Exact counts of `due` per
//! span of T1's `VirtualClock`.
//!
//! The counts are worked by hand from the rules: marks at 0, 31, 62… s for an hour, each due
//! 30 s after it, after the launch's own measure at 0. Closed (10 min): 619, 1,239, 1,859,
//! 2,479, 3,099 and, after the last mark at 3,596, 3,699: 6. Open: one per mark, 117. Pressure
//! (2 min): the first quiet moment 120 s after each measure, 30 in the hour and its drain.

use purlis_core::forge::budget::{Time, VirtualClock};
use purlis_core::measure::queue::Queue;
use purlis_core::sweep::{Folder, Limits};

use super::{MINUTE, SECOND, at, folder};

/// Marks `lane` once a second for `span` ms, measuring whatever is due as it goes, and answers
/// how many times it was handed out.
fn measures_while_marked(queue: &mut Queue, clock: &VirtualClock, span: u64) -> usize {
    let mut measures = 0;
    let end = clock.monotonic() + span;
    while clock.monotonic() < end {
        queue.dirtied(folder("lane"), at(clock));
        for one in queue.due(at(clock)) {
            measures += 1;
            queue.measured(&one, at(clock));
        }
        clock.advance(SECOND);
    }
    // And once the marks stop, until nothing more is due.
    for _ in 0..(span / SECOND + 15 * 60) {
        for one in queue.due(at(clock)) {
            measures += 1;
            queue.measured(&one, at(clock));
        }
        clock.advance(SECOND);
    }
    measures
}

/// Marks `lane` every 31 s, so each mark is quiet enough to be due, for `span` ms: how many
/// measures ran.
fn measures_of_quiet_marks(queue: &mut Queue, clock: &VirtualClock, span: u64) -> usize {
    let mut measures = 0;
    let end = clock.monotonic() + span;
    let mut next_mark = clock.monotonic();
    while clock.monotonic() < end {
        if clock.monotonic() >= next_mark {
            queue.dirtied(folder("lane"), at(clock));
            next_mark += 31 * SECOND;
        }
        for one in queue.due(at(clock)) {
            measures += 1;
            queue.measured(&one, at(clock));
        }
        clock.advance(SECOND);
    }
    // And for 15 min once the marks stop.
    for _ in 0..15 * 60 {
        for one in queue.due(at(clock)) {
            measures += 1;
            queue.measured(&one, at(clock));
        }
        clock.advance(SECOND);
    }
    measures
}

fn launched_queue(clock: &VirtualClock) -> Queue {
    let mut queue = Queue::new(Limits::default());
    queue.launched([folder("lane")], at(clock));
    let first = queue.due(at(clock));
    assert_eq!(
        first,
        vec![folder("lane")],
        "the launch pass measures it at once"
    );
    queue.measured(&folder("lane"), at(clock));
    queue
}

#[test]
fn the_measure_queue_keeps_its_pace() {
    let limits = Limits::default();
    assert_eq!(limits.measure_at_once, 2);
    assert_eq!(limits.measure_closed_every.as_secs(), 10 * 60);
    assert_eq!(limits.measure_at_most_every.as_secs(), 2 * 60);
    assert_eq!(limits.measure_quiet.as_secs(), 30);

    // Nothing is due before the launch pass, however long a mark has been quiet.
    let clock = VirtualClock::new(1_764_000_000_000, 0);
    let mut queue = Queue::new(limits.clone());
    queue.dirtied(folder("early"), at(&clock));
    clock.advance(5 * MINUTE);
    assert_eq!(
        queue.due(at(&clock)),
        Vec::<Folder>::new(),
        "before the launch pass"
    );
    assert_eq!(queue.next_due(at(&clock)), None);
    // The launch pass, after the open sweep: every folder it names at once, 2 at a time.
    let five: Vec<Folder> = ["a", "b", "c", "d", "e"].map(folder).to_vec();
    queue.launched(five.clone(), at(&clock));
    let first = queue.due(at(&clock));
    assert_eq!(first, vec![folder("a"), folder("b")], "2 at a time");
    assert_eq!(
        queue.due(at(&clock)),
        Vec::<Folder>::new(),
        "both places are out"
    );
    queue.measured(&folder("a"), at(&clock));
    assert_eq!(queue.due(at(&clock)), vec![folder("c")], "one place freed");
    for one in ["b", "c"] {
        queue.measured(&folder(one), at(&clock));
    }
    assert_eq!(queue.due(at(&clock)), vec![folder("d"), folder("e")]);
    for one in ["d", "e"] {
        queue.measured(&folder(one), at(&clock));
    }
    assert_eq!(
        queue.due(at(&clock)),
        vec![folder("early")],
        "a mark made before the launch is due once it has started"
    );

    // View closed, pressure off: marked every 31 s for an hour, measured once per 10 min.
    let clock = VirtualClock::new(1_764_000_000_000, 0);
    let mut queue = launched_queue(&clock);
    assert_eq!(measures_of_quiet_marks(&mut queue, &clock, 60 * MINUTE), 6);

    // View open: every quiet mark is measured, an hour of marks 31 s apart.
    let clock = VirtualClock::new(1_764_000_000_000, 0);
    let mut queue = launched_queue(&clock);
    queue.set_view_open(true);
    assert_eq!(
        measures_of_quiet_marks(&mut queue, &clock, 60 * MINUTE),
        117,
        "3,600 s of marks 31 s apart is 117 marks"
    );

    // Pressure on, the view closed or open: at most once per 2 min.
    for open in [false, true] {
        let clock = VirtualClock::new(1_764_000_000_000, 0);
        let mut queue = launched_queue(&clock);
        queue.set_view_open(open);
        queue.set_pressure(true);
        assert_eq!(
            measures_of_quiet_marks(&mut queue, &clock, 60 * MINUTE),
            30,
            "pressure on, view open {open}"
        );
    }

    // A folder marked every second for 5 min is measured once, 30 s after the marks stop.
    let clock = VirtualClock::new(1_764_000_000_000, 0);
    let mut queue = launched_queue(&clock);
    queue.set_view_open(true);
    assert_eq!(measures_while_marked(&mut queue, &clock, 5 * MINUTE), 1);
}
