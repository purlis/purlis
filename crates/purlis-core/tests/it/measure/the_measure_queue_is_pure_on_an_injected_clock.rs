// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **`dirtied`, `due` and `next_due` answer from the clock they are given alone** (R-251,
//! design §5.3): no thread, no wait. Two queues told the same marks at the same moments answer
//! the same, and a queue asked at a moment answers as that moment says, whatever the clock it was
//! read from does next.

use purlis_core::forge::budget::VirtualClock;
use purlis_core::measure::queue::Queue;
use purlis_core::sweep::Limits;

use super::{SECOND, at, folder};

#[test]
fn the_measure_queue_is_pure_on_an_injected_clock() {
    let clock = VirtualClock::new(1_764_000_000_000, 0);
    let mut queue = Queue::new(Limits::default());
    queue.launched([], at(&clock));
    let start = at(&clock);
    queue.dirtied(folder("lane"), start);
    clock.advance(10 * SECOND);
    let marked_again = at(&clock);
    queue.dirtied(folder("lane"), marked_again);

    // Quiet is counted from the last mark: 30 s after it, not after the first.
    clock.advance(29 * SECOND);
    let not_yet = at(&clock);
    assert_eq!(queue.due(not_yet), Vec::new(), "29 s after the last mark");
    clock.advance(SECOND);
    let quiet = at(&clock);
    assert_eq!(
        queue.next_due(not_yet),
        Some(quiet),
        "due 30 s after the last mark"
    );

    // The same marks at the same moments, in another queue: the same answers.
    let mut twin = Queue::new(Limits::default());
    twin.launched([], start);
    twin.dirtied(folder("lane"), start);
    twin.dirtied(folder("lane"), marked_again);
    assert_eq!(twin.next_due(not_yet), queue.next_due(not_yet));

    // Moving the clock it was read from changes nothing it answers for a moment already read.
    clock.advance(60 * SECOND);
    assert_eq!(queue.next_due(not_yet), Some(quiet));
    assert_eq!(queue.due(quiet), vec![folder("lane")]);
    assert_eq!(twin.due(quiet), vec![folder("lane")]);
}
