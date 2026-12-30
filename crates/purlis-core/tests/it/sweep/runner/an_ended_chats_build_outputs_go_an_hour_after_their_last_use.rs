// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! With no desktop linked and room on the disk, a closed chat's `target/` goes an hour after it was
//! last used, and nothing else of its folder does. Until #10749 its `node_modules/` went too: now
//! that takes a low disk.

use purlis_core::sweep::{ClearedBecause, Limits, RemovedWhy};

use super::{Bench, CHAT, GB, has_its_target};
use crate::support::git;

#[test]
fn an_ended_chats_build_outputs_go_an_hour_after_their_last_use() {
    purlis_core::unsteered!();
    let bench = Bench::new(300, 400);
    let one = bench.built("one", 28);
    bench.output(&one.join("node_modules"), 1);
    // Work nobody committed: a changed file, an untracked one, and what a task ignored.
    std::fs::write(one.join("Cargo.toml"), "[workspace]\n# changed\n").unwrap();
    std::fs::write(one.join("notes.md"), "untracked").unwrap();
    std::fs::create_dir(one.join("results")).unwrap();
    std::fs::write(one.join("results/run.txt"), "a task's").unwrap();
    git(&one, &["add", "Cargo.toml"]);
    let head = git(&one, &["rev-parse", "--abbrev-ref", "HEAD"]).stdout;
    let status = git(&one, &["status", "--porcelain"]).stdout;
    bench.knows(CHAT, &one, true);

    assert_eq!(bench.look(59), Limits::default().free_space_every);
    assert!(has_its_target(&one), "it went before the hour");
    assert!(bench.logged().is_empty());

    bench.look(61);

    assert!(!one.join("target").exists());
    assert!(one.join("node_modules/made.txt").is_file(), "with room");
    let read = |path: &str| std::fs::read_to_string(one.join(path)).unwrap();
    assert_eq!(read("Cargo.toml"), "[workspace]\n# changed\n");
    assert_eq!(read("notes.md"), "untracked");
    assert_eq!(read("results/run.txt"), "a task's");
    assert_eq!(
        git(&one, &["rev-parse", "--abbrev-ref", "HEAD"]).stdout,
        head
    );
    assert_eq!(git(&one, &["status", "--porcelain"]).stdout, status);
    // As `du` counts them: whole KiB.
    let kib = |gb: u64| gb * GB / 1024 * 1024;
    assert_eq!(
        bench.logged(),
        [("one".to_owned(), "chat_ended".to_owned(), kib(28))]
    );
    assert_eq!(
        bench.removed(),
        [RemovedWhy::BuildOutputsCleared {
            because: ClearedBecause::ChatEnded
        }]
    );
}

#[test]
fn a_low_disk_takes_every_build_output_of_an_ended_chat_until_it_has_room() {
    purlis_core::unsteered!();
    // 20 GB is low under 5 and has room again at 6.
    let bench = Bench::new(4, 20);
    let folders = ["first", "second"].map(|piece| {
        let at = bench.built(piece, 1);
        bench.output(&at.join("node_modules"), 1);
        bench.knows(piece, &at, true);
        at
    });

    bench.look(120);

    assert!(folders.iter().all(|at| !at.join("target").exists()));
    assert!(!folders[0].join("node_modules").exists(), "while it is low");
    assert!(
        folders[1].join("node_modules").exists(),
        "it had room by then"
    );
}
