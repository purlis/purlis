// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **While every window is hidden, nothing is measured** (R-254, D10.6): the worker, handed a
//! T6 scope, starts no `du` and makes no `Measure` call across a hidden span, though it was
//! handed the launch pass and a mark; once one window is shown it measures, and the third
//! reading counts its `du`, so the zero can go red. The `Measure` fake tells the spans apart as
//! a cross-check.

use std::sync::Arc;

use purlis_core::forge::budget::VirtualClock;
use purlis_core::forklock::counting::{self, Tally};
use purlis_core::measure::worker::{Cause, Shown};

use super::{MINUTE, Recorded, folder, project, readings, then_idle, worker};

/// The `du` walks among a tally's starts.
fn du_starts(tally: &Tally) -> usize {
    tally
        .programs
        .iter()
        .filter(|argv| argv.contains("du -kxP"))
        .count()
}

#[cfg(unix)]
#[test]
fn while_every_window_is_hidden_nothing_is_measured() {
    let p = project(&["lane", "other"]);
    let clock = Arc::new(VirtualClock::new(1_764_000_000_000, 0));
    let measure = Arc::new(Recorded::real());
    let shown = Shown::new();
    shown.set_every_hidden(true);
    counting::counted(|| {
        let scope = counting::carried();
        let worker = worker(&p.plane, &clock, &measure, &shown, scope.clone(), None);
        let first = scope.snapshot();
        then_idle(&clock, || worker.swept(&readings(&["lane", "other"]), &[]));
        then_idle(&clock, || {
            worker.dirtied(folder("lane"), Cause::ToolCallEnded)
        });
        clock.advance(15 * MINUTE);
        let second = scope.snapshot();
        let hidden = second.since(&first);
        assert_eq!(
            du_starts(&hidden),
            0,
            "no du while hidden: {:?}",
            hidden.programs
        );
        assert_eq!(hidden.started, 0);
        assert_eq!(measure.walked().len(), 0, "no Measure call while hidden");

        then_idle(&clock, || shown.set_every_hidden(false));
        let third = scope.snapshot();
        let shown_span = third.since(&second);
        assert!(
            du_starts(&shown_span) >= 2,
            "the launch pass's du, once a window is shown: {:?}",
            shown_span.programs
        );
        assert_eq!(measure.walked().len(), 2, "both folders, once each");
    });
}
