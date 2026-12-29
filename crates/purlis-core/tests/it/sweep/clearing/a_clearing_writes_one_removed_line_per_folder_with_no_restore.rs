// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-241**: three folders cleared under one pressure write three Removed lines, each with the
//! clearing's sentence and size and no Restore, and the disk's `cleared` is their sum until its
//! pressure turns off. Neither `purlis doctor` nor Restore reads one as a removed folder.

use purlis_core::measure::Mount;
use purlis_core::measure::disks::Disks;
use purlis_core::sweep::restore::{RestoreStop, check_line};
use purlis_core::sweep::{BranchFate, ClearedBecause, Limits, RemovedWhy, said};

use super::{Ask, Bench, under_pressure};

const GB: u64 = 1_000_000_000;

#[test]
fn a_clearing_writes_one_removed_line_per_folder_with_no_restore() {
    purlis_core::unsteered!();
    let pieces = ["one", "two", "three"];
    let bench = Bench::new(&pieces);
    let mut disks = Disks::new(Limits::default());
    let mut sizes = purlis_core::measure::sizes::Sizes::none();
    for (piece, gb) in pieces.iter().zip([28, 3, 1]) {
        bench.build(piece, "target");
        sizes.set_outputs(
            &bench.folder(piece),
            [("target".to_owned(), gb * GB)].into(),
        );
        let mount = Mount {
            device: 1,
            name: "/".into(),
        };
        disks.place([(bench.folder(piece), mount)]);
    }
    let now = bench.since_changed(&bench.at("three").join("target"), 120);
    let at = now;
    disks.heard(1, Ok((20 * GB, 400 * GB)), at);

    for piece in pieces {
        let cleared = bench.clear_in(
            &bench.records,
            piece,
            &Ask {
                sizes: Some(&sizes),
                ..under_pressure()
            },
            &[bench.at(piece).join("target")],
            now,
        );
        assert_eq!(cleared.entries.len(), 1, "{cleared:?}");
    }
    for (piece, bytes) in bench.heard.borrow().iter() {
        assert!(disks.cleared(&bench.folder(piece), *bytes, at));
    }

    let mut lines = bench.removed(now);
    lines.sort_by_key(|line| std::cmp::Reverse(line.bytes_freed));
    let said_of = |line: &purlis_core::sweep::removed::Entry| match line.why {
        RemovedWhy::BuildOutputsCleared { because } => {
            said::build_outputs_cleared(because, &line.base, line.bytes_freed)
        }
        ref other => panic!("{other:?}"),
    };
    assert_eq!(
        lines.iter().map(said_of).collect::<Vec<_>>(),
        [
            "Build outputs cleared · disk was low · 28 GB",
            "Build outputs cleared · disk was low · 3.0 GB",
            "Build outputs cleared · disk was low · 1.0 GB",
        ]
    );
    for line in &lines {
        assert_eq!(line.branch, BranchFate::Kept);
        assert_eq!(
            check_line(&bench.plane, &bench.f.ws, line),
            Err(RestoreStop::NoSuchRemoval)
        );
        assert!(bench.at(&line.piece).join("Cargo.toml").is_file());
    }

    let sum = disks.seen().disks[0].cleared.expect("the disk's sum");
    assert_eq!((sum.folders, sum.bytes, sum.at), (3, 32e9, at));
    // Another run's clearing begins its own sum, and a roomy disk has none.
    let later = super::before(now, -60);
    assert!(disks.cleared(&bench.folder("one"), 2 * GB, later));
    let sum = disks.seen().disks[0].cleared.expect("the disk's sum");
    assert_eq!((sum.folders, sum.bytes), (1, 2e9));
    disks.heard(1, Ok((200 * GB, 400 * GB)), later);
    assert_eq!(disks.seen().disks[0].cleared, None);
    assert!(!disks.cleared(&bench.folder("one"), GB, later));

    // The other two sentences, and one whose size was never measured.
    for (because, bytes, expected) in [
        (
            ClearedBecause::ReachedBase,
            Some(28 * GB),
            "Build outputs cleared · its commits are on main · 28 GB",
        ),
        (
            ClearedBecause::You,
            Some(28 * GB),
            "You cleared its build outputs · 28 GB",
        ),
        (ClearedBecause::You, None, "You cleared its build outputs"),
    ] {
        assert_eq!(
            said::build_outputs_cleared(because, "main", bytes),
            expected
        );
    }
}
