// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-052**: the person's clearing of a folder with `target/`, `node_modules/`, a `target` link
//! and `.claude/.cc-writes` names the two outputs with their sizes as last measured, and refuses
//! the link and the harness's folder; its mark holds one line a write, in order (R-150).

use purlis_core::sweep::clearing::NotCleared;
use purlis_core::sweep::{Ended, Step, StepKind};

use super::{Ask, Bench};

#[test]
fn clear_returns_what_it_cleared_and_what_it_refused() {
    purlis_core::unsteered!();
    let bench = Bench::built(&["target", "node_modules", ".claude/.cc-writes"]);
    let one = bench.at("one");
    std::os::unix::fs::symlink(one.join("target"), one.join("app/target")).unwrap();
    let paths = [
        one.join("target"),
        one.join("app/target"),
        one.join("node_modules"),
        one.join(".claude/.cc-writes"),
        // Named twice, it goes once.
        one.join("target"),
    ];
    let sizes = bench.sizes("one", &[("target", 1000), ("node_modules", 500)]);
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
    assert_eq!(cleared.bytes, 1500);
    assert_eq!(
        cleared.refused,
        [
            (paths[1].clone(), NotCleared::Link),
            (paths[3].clone(), NotCleared::Harness),
        ]
    );
    assert!(!paths[0].exists() && !paths[2].exists() && paths[3].exists());
    assert_eq!(*bench.heard.borrow(), [("one".to_owned(), 1500)]);
    assert_eq!(
        bench.kinds(),
        [
            StepKind::Clearing,
            StepKind::ClearingEntry,
            StepKind::ClearingEntry,
            StepKind::Cleared,
        ]
    );
    let (mark, steps) = bench.marks().remove(0);
    let named: Vec<_> = steps
        .iter()
        .filter_map(|step| match step {
            Step::ClearingEntry {
                path,
                bytes,
                in_place,
                ..
            } => Some((path.as_str(), *bytes, *in_place)),
            _ => None,
        })
        .collect();
    assert_eq!(
        named,
        [
            ("target", Some(1000), false),
            ("node_modules", Some(500), false),
        ]
    );
    assert_eq!(bench.handed(), [mark.id]);
    let out = bench.child(mark.id, now);
    assert_eq!(out.ended, Some(Ended::Deleted(8)), "{out:?}");
    assert_eq!(bench.kinds().last(), Some(&StepKind::Deleted));
    assert!(!bench.state.join("trash").join(mark.id.to_string()).exists());
}
