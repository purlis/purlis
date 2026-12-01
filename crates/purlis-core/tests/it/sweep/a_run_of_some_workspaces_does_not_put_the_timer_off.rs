// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Only a run of every workspace puts the timer off** (R-079, design §3.3): a run that read
//! every folder of one workspace of two did not read the other, so the timer stays due.

use purlis_core::sweep::{Limits, Schedule, Swept, Trigger};

use super::{at, every};

const THIRTY_MINUTES_MS: u64 = 30 * 60 * 1_000;

#[test]
fn a_run_of_some_workspaces_does_not_put_the_timer_off() {
    let mut schedule = Schedule::new(
        Limits::default(),
        vec!["alpha".to_owned(), "beta".to_owned()],
        at(0),
    );
    schedule.told(Trigger::SettingChanged, every(&["beta"]), at(1_000));
    assert!(schedule.due(at(1_000)).is_some());
    schedule.ran(&Swept::default(), at(2_000));
    assert_eq!(
        schedule.next_due(at(2_000)),
        Some(at(THIRTY_MINUTES_MS)),
        "a run of beta alone leaves the timer where it was"
    );

    // The positive control: a run of both workspaces puts it off.
    schedule.told(Trigger::ProjectOpened, every(&["beta", "alpha"]), at(3_000));
    assert!(schedule.due(at(3_000)).is_some());
    schedule.ran(&Swept::default(), at(4_000));
    assert_eq!(
        schedule.next_due(at(4_000)),
        Some(at(4_000 + THIRTY_MINUTES_MS))
    );
}
