// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! With no desktop linked and room on the disk, a closed chat's build outputs go an hour after
//! they were last used, and nothing else of its folder does.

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
    assert!(!one.join("node_modules").exists());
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
        [("one".to_owned(), "chat_ended".to_owned(), kib(28) + kib(1))]
    );
    assert_eq!(
        bench.removed(),
        [RemovedWhy::BuildOutputsCleared {
            because: ClearedBecause::ChatEnded
        }]
    );
}
