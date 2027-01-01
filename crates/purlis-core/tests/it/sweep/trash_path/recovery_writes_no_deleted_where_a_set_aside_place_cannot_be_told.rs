// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Recovery ends no set-aside mark whose place cannot be told** (R1.2, #8161; R-166, R-169,
//! R-629): with the root of the trash not there (a disk not mounted now), or a folder above the
//! entry renamed, nothing is written. `deleted` would let all that purlis keeps of the removal
//! expire while its folder still exists. An entry really removed by hand still ends it.

use purlis_core::sweep::{PlaceRoot, Records, Recovered, SetAsideWhy, StepKind};

use super::recovery_follows_its_table_row_for_row::{crashed, delete_asked, recover, set_aside};
use super::{kinds_of, mark_of};

#[test]
fn recovery_writes_no_deleted_where_a_set_aside_place_cannot_be_told() {
    purlis_core::unsteered!();
    for asked in [false, true] {
        for root in [true, false] {
            let (f, _, records, bench) = crashed(true);
            let mark = mark_of(&records, "done");
            let entry = format!("trash/{}/done", mark.id);
            Records::step(
                &records,
                &mark,
                set_aside(PlaceRoot::State, entry, SetAsideWhy::Unexpected),
            )
            .unwrap();
            if asked {
                Records::step(&records, &mark, delete_asked()).unwrap();
            }
            let before = kinds_of(&records, "done");
            let away = if root {
                bench.state.clone()
            } else {
                bench.state.join("trash").join(mark.id.to_string())
            };
            let mut elsewhere = away.clone().into_os_string();
            elsewhere.push(".away");
            std::fs::rename(&away, &elsewhere).unwrap();
            let did = recover(&f, &records, &bench);
            assert_eq!(
                kinds_of(&records, "done"),
                before,
                "delete_asked {asked}, the root away {root}"
            );
            assert_eq!(did, Recovered::default());
        }
    }
}

#[test]
fn recovery_ends_a_set_aside_mark_whose_entry_was_removed_from_the_trash() {
    purlis_core::unsteered!();
    let (f, _, records, bench) = crashed(true);
    let mark = mark_of(&records, "done");
    let entry = format!("trash/{}/done", mark.id);
    Records::step(
        &records,
        &mark,
        set_aside(PlaceRoot::State, entry, SetAsideWhy::Unexpected),
    )
    .unwrap();
    std::fs::remove_dir_all(bench.entry(mark.id, "done")).unwrap();
    let did = recover(&f, &records, &bench);
    assert_eq!(
        kinds_of(&records, "done").last(),
        Some(&StepKind::Deleted),
        "its folder is gone for certain"
    );
    assert_eq!(did.settled, [mark.id.to_string()]);
}

#[test]
fn broken_recovery_believes_recovery_writes_no_deleted_where_a_set_aside_place_cannot_be_told() {
    purlis_core::sweep::broken::now("recovery believes");
    recovery_writes_no_deleted_where_a_set_aside_place_cannot_be_told();
}

#[test]
fn broken_recovery_ends_none_recovery_ends_a_set_aside_mark_whose_entry_was_removed_from_the_trash()
{
    purlis_core::sweep::broken::now("recovery ends none");
    recovery_ends_a_set_aside_mark_whose_entry_was_removed_from_the_trash();
}
