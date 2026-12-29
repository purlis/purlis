// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-637**: a rename that fails refuses its own output with its `FailWhy`, and the other
//! outputs of the folder still go.

use purlis_core::sweep::clearing::NotCleared;
use purlis_core::sweep::{Ended, FailWhy, StepKind};

use super::{Ask, Bench, EACCES, Scripted};

#[test]
fn a_failed_clearing_rename_is_refused_with_its_fail_why_and_the_rest_go() {
    purlis_core::unsteered!();
    let outputs = ["target", "node_modules", "app/target"];
    let mut bench = Bench::built(&outputs);
    bench.rename = Scripted::answering(&[0, EACCES]);
    let paths = outputs.map(|below| bench.at("one").join(below));
    let sizes = bench.sizes(
        "one",
        &[("target", 1000), ("node_modules", 500), ("app/target", 20)],
    );
    let now = bench.later();

    let cleared = bench.clear(
        &Ask {
            sizes: Some(&sizes),
            ..Ask::default()
        },
        &paths,
        now,
    );

    assert_eq!(cleared.entries, [paths[0].clone(), paths[2].clone()]);
    assert_eq!(cleared.bytes, 1020, "never the one that stays");
    let [(path, NotCleared::Failed(why))] = cleared.refused.as_slice() else {
        panic!("{cleared:?}")
    };
    assert_eq!(path, &paths[1]);
    assert!(matches!(why, FailWhy::NoPermission(_)), "{why:?}");
    assert_eq!(cleared.refused[0].1.to_string(), why.short());
    assert!(paths[1].join("made.txt").is_file());
    assert_eq!(bench.removed(now)[0].bytes_freed, Some(1020));

    // Two outputs of one name share the mark's folder, and the child deletes both.
    let handed = bench.handed();
    let out = bench.child(handed[0], now);
    assert_eq!(out.ended, Some(Ended::Deleted(8)), "{out:?}");
    assert_eq!(bench.kinds().last(), Some(&StepKind::Deleted));
    assert!(paths[1].join("made.txt").is_file());
}
