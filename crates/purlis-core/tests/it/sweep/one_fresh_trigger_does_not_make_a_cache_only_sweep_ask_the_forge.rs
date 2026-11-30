// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Cache only wins a merge** (R-087, R-537; D6.10, C51): a fresh trigger merged into a
//! cache-only sweep of every folder would make the whole joined scope ask the forge, which is
//! the per-branch polling the open sweep must not do. The merged run is cache only; two fresh
//! parts stay fresh.

use purlis_core::sweep::{Freshness, Limits, Schedule, Swept, Trigger};

use super::{at, every, folders};

#[test]
fn one_fresh_trigger_does_not_make_a_cache_only_sweep_ask_the_forge() {
    let mut schedule = Schedule::new(Limits::default(), vec!["alpha".to_owned()], at(0));
    schedule.told(Trigger::ProjectOpened, every(&["alpha"]), at(0));
    schedule.told(Trigger::You, folders(&[("alpha", "api", "one")]), at(10));
    let merged = schedule.due(at(10)).expect("one run is due");
    assert_eq!(merged.scope, every(&["alpha"]));
    assert_eq!(
        merged.forge,
        Freshness::CacheOnly,
        "the open sweep stays cache only"
    );
    schedule.ran(&Swept::default(), at(20));

    // The positive control: two fresh triggers merge fresh.
    schedule.told(Trigger::You, folders(&[("alpha", "api", "one")]), at(30));
    schedule.told(Trigger::You, folders(&[("alpha", "api", "two")]), at(40));
    let fresh = schedule.due(at(40)).expect("one run is due");
    assert_eq!(fresh.forge, Freshness::Fresh);
}
