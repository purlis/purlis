// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::super::finishes::{TurnNow, turn_now};
use super::super::{FILE, Log, read};
use super::*;

fn said(log: &mut Log, chat: &str, kind: &str) {
    log.append(Some(chat), Some("run"), None, kind, serde_json::json!({}))
        .unwrap();
}

#[test]
fn what_is_kept_across_reads_answers_as_the_whole_log_does() {
    let dir = tempfile::tempdir().unwrap();
    let mut log = Log::open(dir.path(), "device").unwrap();
    let mut turns = Turns::default();
    assert!(turns.now(dir.path()).unwrap().is_empty());
    for (chat, kind) in [
        ("a", PROMPT),
        ("a", TURN_ENDED),
        ("b", PROMPT),
        ("a", "hook.posttooluse"),
        ("a", PROMPT),
        ("a", TURN_ENDED),
        ("b", TURN_ENDED),
        ("b", PROMPT),
    ] {
        said(&mut log, chat, kind);
        let (kept, whole) = (turns.now(dir.path()).unwrap(), read(dir.path()).unwrap());
        for chat in ["a", "b"] {
            assert_eq!(turn_now(&kept, chat), turn_now(&whole, chat), "{chat}");
        }
    }
    let kept = turns.now(dir.path()).unwrap();
    assert!(matches!(turn_now(&kept, "a"), TurnNow::Ended(Some(_))));
    assert_eq!(turn_now(&kept, "b"), TurnNow::Running);
    assert_eq!(kept.len(), 3, "each chat's from its latest finish on");
}

#[test]
fn a_finish_the_log_no_longer_holds_is_still_known() {
    let dir = tempfile::tempdir().unwrap();
    let mut log = Log::open(dir.path(), "device").unwrap();
    said(&mut log, "a", PROMPT);
    said(&mut log, "a", TURN_ENDED);
    let mut turns = Turns::default();
    turns.now(dir.path()).unwrap();
    said(&mut log, "b", PROMPT);
    // As retention drops what is old.
    let live = dir.path().join(FILE);
    let text = std::fs::read_to_string(&live).unwrap();
    let last = text.lines().last().unwrap();
    std::fs::write(&live, format!("{last}\n")).unwrap();

    let kept = turns.now(dir.path()).unwrap();
    assert!(matches!(turn_now(&kept, "a"), TurnNow::Ended(Some(_))));
    assert_eq!(turn_now(&kept, "b"), TurnNow::Running);
}
