// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The open sweep asks the forge nothing** (R-537, R-087; design §12, C51): 168 ahead
//! folders in two repos, the smart-ide case. The schedule's `Pending` for the project opening
//! is run with the forges it chooses, and the fake forge counts zero `by_head` reads: before
//! the first list read lands, every ahead folder would miss, and 168 reads at open is the
//! per-branch polling D6.10 rejected.

use std::sync::atomic::{AtomicUsize, Ordering};

use purlis_core::finished::{Forges, Request, RequestCache};
use purlis_core::sweep::{Limits, Schedule, Trigger};

use super::super::support;
use super::{ahead, another_clone, at, every, swept_by};

const FOLDERS: usize = 168;

#[test]
fn the_open_sweep_asks_the_forge_nothing() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    another_clone(&f, "alpha", "site");
    for n in 0..FOLDERS {
        let repo = if n % 2 == 0 { "api" } else { "site" };
        ahead(&f.plane, "alpha", repo, &format!("ahead-{n}"));
    }
    let by_head = AtomicUsize::new(0);
    let forge = |_: &str, _: &str, _: &str| {
        by_head.fetch_add(1, Ordering::SeqCst);
        Request::None
    };

    let mut schedule = Schedule::new(Limits::default(), vec!["alpha".to_owned()], at(0));
    schedule.told(Trigger::ProjectOpened, every(&["alpha"]), at(0));
    let open = schedule.due(at(0)).expect("the open sweep is due at once");
    let cache = RequestCache::empty();
    let swept = swept_by(
        &f.plane,
        open.scope.clone(),
        open.forges(Forges::asking(&forge), &cache),
    );

    assert_eq!(
        swept.kept.len(),
        FOLDERS,
        "the positive control: every ahead folder was read"
    );
    assert_eq!(
        by_head.load(Ordering::SeqCst),
        0,
        "the open sweep sends no by_head"
    );
}
