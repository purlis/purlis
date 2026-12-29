// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! On a low disk the folders of chats this host knows nothing about lose their `target/`, the
//! longest unused first, until free space is one step past the threshold, on a disk of 20 GB
//! (low under 5, a step of 1) as on one of 400. At the floor an ended chat's do not wait.

use purlis_core::sweep::Limits;

use super::{Bench, REPO, WS, has_its_target};
use crate::support::git;

#[test]
fn a_low_disk_clears_the_longest_unused_first_and_stops_one_step_past_the_threshold() {
    purlis_core::unsteered!();
    // What is free, the disk, and what each of four folders holds, in GB.
    for (free, size, each) in [(4, 20, 1), (44, 400, 6)] {
        let bench = Bench::new(free, size);
        let folders = ["first", "second", "third", "fourth"].map(|piece| bench.built(piece, each));
        bench.output(&folders[0].join("node_modules"), each);

        let next = bench.look(100_000);

        assert_eq!(next, Limits::default().measure_at_most_every);
        assert_eq!(
            folders.each_ref().map(|at| has_its_target(at)),
            [false, false, true, true],
            "of {size} GB"
        );
        assert!(
            folders[0].join("node_modules").exists(),
            "low disk space takes only target/ of work that is not on its base"
        );
        let logged: Vec<(String, String)> = bench
            .logged()
            .into_iter()
            .map(|(piece, why, _)| (piece, why))
            .collect();
        assert_eq!(
            logged,
            ["first", "second"].map(|piece| (piece.to_owned(), "pressure".to_owned())),
            "of {size} GB"
        );
    }
}

#[test]
fn a_low_disk_takes_work_that_reached_its_base_first_and_work_just_begun_does_not_count() {
    purlis_core::unsteered!();
    let bench = Bench::new(4, 20);
    let begun = bench.built("begun", 2);
    std::fs::write(begun.join("notes.md"), "not committed\n").unwrap();
    let merged = bench.built("merged", 1);
    bench.output(&merged.join("node_modules"), 1);
    std::fs::write(merged.join("done.md"), "done\n").unwrap();
    git(&merged, &["add", "done.md"]);
    git(&merged, &["commit", "-q", "-m", "it is done"]);
    let clone = bench.plane.join("workspaces").join(WS).join(REPO);
    git(&clone, &["merge", "-q", "--ff-only", "merged"]);

    bench.look(120);

    assert!(!merged.join("target").exists());
    assert!(!merged.join("node_modules").exists());
    assert!(has_its_target(&begun), "the disk had room again");
}

#[test]
fn a_low_disk_takes_an_ended_chats_outputs_before_an_older_idle_ones() {
    purlis_core::unsteered!();
    let bench = Bench::new(4, 20);
    let idle = bench.built("idle", 2);
    let ended = bench.built("ended", 2);
    bench.knows("a", &ended, true);
    bench.look(120);
    assert!(!ended.join("target").exists());
    assert!(has_its_target(&idle), "the disk had room again");
}

#[test]
fn at_the_floor_an_ended_chats_outputs_do_not_wait_the_hour() {
    purlis_core::unsteered!();
    // 20 GB: the floor is 2.
    for (free, goes) in [(3, false), (1, true)] {
        let bench = Bench::new(free, 20);
        let ended = bench.built("ended", 6);
        let idle = bench.built("idle", 6);
        bench.knows("a", &ended, true);
        bench.look(5);
        assert_eq!(!has_its_target(&ended), goes, "{free} GB free");
        assert!(has_its_target(&idle), "nobody said its chat ended");
    }
}
