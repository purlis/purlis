// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-009**: low disk space takes `target/` and no other kind from an idle folder whose commits
//! are not on its base; every other clearing takes every kind but the harness's.

use purlis_core::measure::Kind;
use purlis_core::sweep::ClearedBecause;
use purlis_core::sweep::clearing::{NotCleared, takes};

use super::{Bench, under_pressure};

#[test]
fn pressure_on_an_unfinished_folder_clears_only_target() {
    purlis_core::unsteered!();
    let outputs = ["target", "node_modules", "__pycache__"];
    let bench = Bench::built(&outputs);
    let paths = outputs.map(|below| bench.at("one").join(below));

    let cleared = bench.clear(&under_pressure(), &paths, bench.later());

    assert_eq!(cleared.entries, [paths[0].clone()], "{cleared:?}");
    assert_eq!(
        cleared.refused,
        [
            (paths[1].clone(), NotCleared::NotThisKind),
            (paths[2].clone(), NotCleared::NotThisKind),
        ]
    );
    assert!(!paths[0].exists() && paths[1].exists() && paths[2].exists());

    let every = [
        Kind::Target,
        Kind::NodeModules,
        Kind::Dist,
        Kind::Harness,
        Kind::Other,
    ];
    let taken = |because, reached, low| every.map(|kind| takes(because, reached, low, kind));
    for (because, reached, low) in [
        (ClearedBecause::Pressure, false, true),
        // With room on the disk, merged or not (#10749).
        (ClearedBecause::ChatEnded, false, false),
        (ClearedBecause::ChatEnded, true, false),
    ] {
        assert_eq!(
            taken(because, reached, low),
            [true, false, false, false, false],
            "{because:?}"
        );
    }
    for (because, reached, low) in [
        (ClearedBecause::Pressure, true, true),
        (ClearedBecause::ChatEnded, false, true),
        (ClearedBecause::ReachedBase, true, false),
        (ClearedBecause::You, false, false),
    ] {
        assert_eq!(
            taken(because, reached, low),
            [true, true, true, false, true],
            "{because:?}"
        );
    }
}
