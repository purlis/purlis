// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A home whose runner is stopped is cleared by one look of the runner's own clearing (#10754),
//! which deletes what went before it ends, and says what another look could still clear.

use std::time::Duration;

use super::{Bench, CHAT, GB, has_its_target};

/// As `du` counts them: whole KiB.
fn kib(gb: u64) -> u64 {
    gb * GB / 1024 * 1024
}

fn deleting_here(mut bench: Bench) -> Bench {
    bench.runner = bench.runner.deleting_here();
    bench
}

#[test]
fn an_ended_chats_outputs_are_gone_as_the_look_ends() {
    purlis_core::unsteered!();
    let bench = deleting_here(Bench::new(300, 400));
    let one = bench.built("one", 28);
    std::fs::write(one.join("notes.md"), "untracked").unwrap();
    bench.knows(CHAT, &one, true);

    let looked = bench.look_once(61, &bench.chats_kept());

    assert!(!one.join("target").exists());
    assert_eq!(
        std::fs::read_to_string(one.join("notes.md")).unwrap(),
        "untracked"
    );
    assert_eq!(looked.cleared, kib(28));
    assert!(!looked.more, "nothing is left for a low disk");
    assert_eq!(looked.again, None);
    assert!(!looked.undeleted);
    let left = walk(&bench.root)
        .into_iter()
        .filter(|path| path.ends_with("made.txt"))
        .collect::<Vec<_>>();
    assert!(left.is_empty(), "its space has not come: {left:?}");
    assert_eq!(bench.logged().len(), 1, "it is in the runner's event log");
}

#[test]
fn an_ended_chats_outputs_used_too_lately_say_when_they_may_go() {
    purlis_core::unsteered!();
    let bench = deleting_here(Bench::new(300, 400));
    let one = bench.built("one", 28);
    bench.knows(CHAT, &one, true);
    let used = i64::try_from(bench.used()).unwrap();

    let looked = bench.look_once(10, &bench.chats_kept());

    assert!(has_its_target(&one));
    assert_eq!(looked.cleared, 0);
    let again = looked.again.expect("when they may go").as_millisecond();
    let hour = i64::try_from(Duration::from_secs(3600).as_millis()).unwrap();
    assert!((again - used - hour).abs() < 1_000, "{again} {used}");
}

/// A chat that did not end keeps its outputs while there is room, and they are what a low disk
/// would clear.
#[test]
fn outputs_only_a_low_disk_clears_are_said_to_be_left() {
    purlis_core::unsteered!();
    let bench = deleting_here(Bench::new(300, 400));
    let one = bench.built("one", 28);
    bench.knows(CHAT, &one, false);
    let looked = bench.look_once(120, &bench.chats_kept());
    assert!(has_its_target(&one));
    assert!(looked.more);
    assert_eq!((looked.cleared, looked.again), (0, None));

    // Low, with more than enough to clear: the longest unused goes and the rest is left for later.
    let bench = deleting_here(Bench::new(10, 400));
    let first = bench.built("first", 200);
    let second = bench.built("second", 28);
    let looked = bench.look_once(120, "");
    assert!(!first.join("target").exists());
    assert!(has_its_target(&second));
    assert!(looked.more);

    // Low, and all of it went.
    let bench = deleting_here(Bench::new(10, 400));
    let one = bench.built("one", 1);
    let looked = bench.look_once(120, "");
    assert!(!one.join("target").exists());
    assert!(!looked.more);
}

fn walk(at: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(at).unwrap().flatten() {
        if entry.file_type().unwrap().is_dir() {
            found.extend(walk(&entry.path()));
        } else {
            found.push(entry.path());
        }
    }
    found
}
