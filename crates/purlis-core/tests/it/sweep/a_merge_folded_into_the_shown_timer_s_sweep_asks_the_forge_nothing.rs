// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A folder's fresh trigger does not widen a fresh sweep of every folder** (C3.1, review of
//! #8868; D6.10, C51): a `PrMergeSeen` for two folders told while a run is out, with the shown
//! timer due when it ends, would otherwise run fresh over every folder and ask `by_head` of every
//! ahead branch whose answer the cache lacks. Joined, they run cache only. The merge's folders
//! stay due until a fresh run answers them (`mergeseen.rs`), so they are handed on again.

use purlis_core::sweep::{Freshness, Limits, Schedule, Scope, Swept, Trigger};

use super::{at, every, folders};

#[test]
fn a_merge_folded_into_the_shown_timer_s_sweep_asks_the_forge_nothing() {
    let limits = Limits::default();
    let timer = u64::try_from(limits.timer.as_millis()).unwrap();
    let mut schedule = Schedule::new(limits, vec!["alpha".to_owned()], at(0));
    schedule.shown(true);
    // A run is out when the merge is told, and the timer comes due before it ends.
    schedule.told(Trigger::You, folders(&[("alpha", "api", "x")]), at(1));
    let out = schedule.due(at(1)).expect("a run is out");
    assert_eq!(out.forge, Freshness::Fresh);
    schedule.told(
        Trigger::PrMergeSeen(7),
        folders(&[("alpha", "api", "lane-0"), ("alpha", "api", "lane-1")]),
        at(2),
    );
    schedule.ran(&Swept::default(), at(timer + 1));
    let joined = schedule.due(at(timer + 1)).expect("one run follows");
    assert!(matches!(joined.scope, Scope::Every { .. }), "{joined:?}");
    assert_eq!(
        joined.forge,
        Freshness::CacheOnly,
        "a merge's two folders do not make every folder ask the forge"
    );
    schedule.ran(&Swept::default(), at(timer + 2));

    // The positive control: the shown timer's sweep alone is fresh, and two fresh sweeps of
    // every folder stay fresh.
    schedule.told(Trigger::You, every(&["alpha"]), at(timer + 3));
    let alone = schedule.due(at(2 * timer + 4)).expect("one run is due");
    assert_eq!(alone.forge, Freshness::Fresh, "{alone:?}");
}
