// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-120: a set-aside entry is left alone** (design §3.4, *Set aside*): a removal through the
//! trash stopped after `moved`, then set aside for each why in turn. Two later automatic runs,
//! each of which would have rolled it forward, write nothing for it and leave its entry where it
//! is: only the person's act touches it again.

use std::io;

use purlis_core::sweep::{
    FailWhy, Memory, Place, PlaceRoot, Records, SetAsideWhy, Step, StepKind, Trigger,
};

use super::kinds_of;
use super::mark_of;
use super::three_failed_roll_forwards_set_the_entry_aside::{run, stopped_after_moved};

#[test]
fn a_set_aside_entry_is_left_alone() {
    purlis_core::unsteered!();
    let whys = [
        SetAsideWhy::ChangedAfterRemoval,
        SetAsideWhy::CouldNotPutBack(FailWhy::NoPermission("denied".to_owned())),
        SetAsideWhy::CouldNotDelete(FailWhy::InUse),
        SetAsideWhy::CouldNotFinish(FailWhy::NameTaken),
        SetAsideWhy::Unreadable,
        SetAsideWhy::Unexpected,
    ];
    for why in whys {
        let (f, records, bench) = stopped_after_moved(io::ErrorKind::PermissionDenied);
        let mark = mark_of(&records, "done");
        Records::step(
            &records as &Memory,
            &mark,
            Step::SetAside {
                ts: "2025-11-24T16:00:00Z".to_owned(),
                at: Place {
                    at: PlaceRoot::State,
                    path: format!("trash/{}/done", mark.id),
                },
                why: why.clone(),
            },
        )
        .unwrap();
        // Whatever stopped it is gone: a roll-forward would now finish.
        records.removed_fails(None);
        let before = kinds_of(&records, "done");
        assert_eq!(before.last(), Some(&StepKind::SetAside));

        run(&f, &records, &bench, Trigger::Timer);
        run(&f, &records, &bench, Trigger::ProjectOpened);

        assert_eq!(
            kinds_of(&records, "done"),
            before,
            "{why:?}: nothing written"
        );
        assert!(
            bench.entry(mark.id, "done").join("README.md").is_file(),
            "{why:?}: the entry stands"
        );
        assert_eq!(bench.deleter.calls(), 0, "{why:?}: nothing deleted");
    }
}
