// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-119 with recovery first: a failed roll-forward is counted once a run** (A4.2, #8160): a
//! prune recovers, then runs, and both roll forward the marks they can take. A removal stopped
//! after `moved` whose Removed line is still refused fails in recovery; the run that follows at
//! the same time does not try it, or count it, again. Three such prunes set it aside, never two.

use std::io;

use purlis_core::sweep::{Mode, StepKind, Trigger};

use super::recovery_follows_its_table_row_for_row::recover;
use super::three_failed_roll_forwards_set_the_entry_aside::stopped_after_moved;
use super::{kinds_of, removed_through};

#[test]
fn recovery_and_its_run_count_a_failure_once() {
    purlis_core::unsteered!();
    let (f, records, bench) = stopped_after_moved(io::ErrorKind::PermissionDenied);
    let prune = Mode::Prune {
        dry_run: false,
        keep_branches: false,
        repo: None,
    };
    recover(&f, &records, &bench);
    removed_through(&f, "done", prune, Trigger::Prune, &records, &bench);
    let failed = |records| {
        kinds_of(records, "done")
            .iter()
            .filter(|kind| **kind == StepKind::ForwardFailed)
            .count()
    };
    assert_eq!(
        failed(&records),
        1,
        "once a run: {:?}",
        kinds_of(&records, "done")
    );
    assert!(!kinds_of(&records, "done").contains(&StepKind::SetAside));
}
