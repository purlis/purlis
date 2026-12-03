// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **`a_mark_is_settled_only_by_whoever_takes_its_lock`** (R-515, C49): a mark whose lock is
//! free is settled; one whose lock is held is not, whether its writer's pid is dead or alive,
//! since no pid is read. (A rebuild beside a step 4 in a second process is
//! `a_rebuild_leaves_the_marker_of_a_mark_locked_elsewhere`.)

use purlis_core::sweep::Records;
use purlis_core::sweep::intent::recover;

use super::{TS, mark, marked, marker, state};

/// A pid no process has: above the highest a system deals.
const DEAD: u32 = 4_194_305;

#[test]
fn a_mark_is_settled_only_by_whoever_takes_its_lock() {
    purlis_core::unsteered!();
    let (s, _) = state();
    let free = mark("fix-free", 1);
    let held_dead = mark("fix-dead", 2);
    let held_alive = mark("fix-alive", 3);
    s.records.step(&free, marked(&free, DEAD)).unwrap();
    s.records
        .step(&held_dead, marked(&held_dead, DEAD))
        .unwrap();
    s.records
        .step(&held_alive, marked(&held_alive, std::process::id()))
        .unwrap();
    // Held through a lock of their own, as another process would hold them.
    let one = s.records.lock_mark(&held_dead).unwrap().expect("free");
    let two = s.records.lock_mark(&held_alive).unwrap().expect("free");
    assert!(
        s.records.lock_mark(&held_dead).unwrap().is_none(),
        "a second taker is refused"
    );

    let recovered = recover(&s.records, TS).unwrap();
    assert_eq!(recovered.settled, [free.id.to_string()]);
    assert!(!marker(&s.state, &free.folder).exists());
    assert!(
        marker(&s.state, &held_dead.folder).exists(),
        "its pid is dead"
    );
    assert!(
        marker(&s.state, &held_alive.folder).exists(),
        "its pid is alive"
    );

    drop((one, two));
    let mut settled = recover(&s.records, TS).unwrap().settled;
    settled.sort();
    let mut expected = vec![held_dead.id.to_string(), held_alive.id.to_string()];
    expected.sort();
    assert_eq!(settled, expected, "let go: settled");
}
