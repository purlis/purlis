// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Each event dirties its folder, and it is measured again 30 s after the last** (R-252,
//! design §5.3, C27): a cut, a chat ended, a tool call ended in it, a build output cleared, a
//! removal and a watch's move each mark the folder, and the worker's `Measure` walks it once 30 s
//! after the last mark, none before. The view is open, so the pace's 10 min limit is off and
//! only the quiet is read.

use std::sync::Arc;

use purlis_core::forge::budget::VirtualClock;
use purlis_core::forklock::counting::Carried;
use purlis_core::measure::worker::{Cause, Shown};

use super::{
    Recorded, SECOND, advance_to_its_due, folder, project, readings, then_idle, worker,
};

#[test]
fn each_event_dirties_its_folder_and_it_is_remeasured_after_thirty_quiet_seconds() {
    let p = project(&["lane", "other"]);
    let clock = Arc::new(VirtualClock::new(1_764_000_000_000, 0));
    let measure = Arc::new(Recorded::default());
    let shown = Shown::new();
    let worker = worker(&p.plane, &clock, &measure, &shown, Carried::default(), None);
    then_idle(&clock, || worker.set_view_open(true));
    then_idle(&clock, || worker.swept(&readings(&["lane", "other"])));
    assert_eq!(measure.walks_of(&p.plane, "lane"), 1, "the launch pass");
    assert_eq!(measure.walks_of(&p.plane, "other"), 1, "the launch pass");

    for cause in [
        Cause::Cut,
        Cause::ChatEnded,
        Cause::ToolCallEnded,
        Cause::BuildOutputCleared,
        Cause::Removed,
        Cause::WatchMoved,
    ] {
        let before = measure.walks_of(&p.plane, "lane");
        then_idle(&clock, || worker.dirtied(folder("lane"), cause));
        clock.advance(10 * SECOND);
        // A second mark 10 s later: the quiet is counted from it.
        then_idle(&clock, || worker.dirtied(folder("lane"), cause));
        clock.advance(29 * SECOND);
        assert_eq!(
            measure.walks_of(&p.plane, "lane"),
            before,
            "{cause:?}: nothing before 30 s of quiet"
        );
        advance_to_its_due(&clock, SECOND);
        assert_eq!(
            measure.walks_of(&p.plane, "lane"),
            before + 1,
            "{cause:?}: one walk, 30 s after the last mark"
        );
    }
    assert_eq!(
        measure.walks_of(&p.plane, "other"),
        1,
        "a folder nothing marked is not walked again"
    );
}
