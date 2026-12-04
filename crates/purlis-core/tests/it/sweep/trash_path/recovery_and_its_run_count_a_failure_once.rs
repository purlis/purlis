// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-119 with recovery first: a failed roll-forward is counted once a run** (A4.2, #8160): a
//! prune, like the sweeper's thread, recovers and then runs, and the run rolls forward the marks
//! that went through the trash. Recovery leaves those rows to it, so a removal stopped after
//! `moved` whose Removed line is still refused fails, and is counted, once: three such prunes set
//! it aside, never two.

use std::io;

use purlis_core::sweep::{Mode, StepKind, Trigger};

use super::recovery_follows_its_table_row_for_row::recover_before_a_run;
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
    recover_before_a_run(&f, &records, &bench);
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
