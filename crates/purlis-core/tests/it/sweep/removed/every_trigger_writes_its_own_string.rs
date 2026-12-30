// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Every `Trigger` writes its own string** (R-159), into the file and nowhere else: the
//! reader's entry has no trigger (`the_model_carries_no_trigger` holds the types to it).

use purlis_core::sweep::Trigger;

use super::{WS, line_at, month_file, store};

/// The one string of each trigger, matched exhaustively, so a new trigger fails to compile here.
fn spelled(trigger: Trigger) -> &'static str {
    match trigger {
        Trigger::PrMergeSeen(_) => "pr_merge_seen",
        Trigger::ChatClosed => "chat_closed",
        Trigger::ProjectOpened => "project_opened",
        Trigger::Timer => "timer",
        Trigger::You => "you",
        Trigger::Prune => "prune",
        Trigger::FirstSweep => "first_sweep",
        Trigger::SettingChanged => "setting_changed",
        Trigger::DiskWait => "disk_wait",
    }
}

#[test]
fn every_trigger_writes_its_own_string() {
    purlis_core::unsteered!();
    let every = [
        Trigger::PrMergeSeen(8015),
        Trigger::ChatClosed,
        Trigger::ProjectOpened,
        Trigger::Timer,
        Trigger::You,
        Trigger::Prune,
        Trigger::FirstSweep,
        Trigger::SettingChanged,
        Trigger::DiskWait,
    ];
    let (_dir, removed) = store();
    for (n, trigger) in every.into_iter().enumerate() {
        let mut line = line_at("2026-11-29T09:12:03Z", n as u128);
        line.trigger = trigger;
        removed.append(WS, &line).unwrap();
    }
    let written: Vec<serde_json::Value> = std::fs::read_to_string(month_file(&removed, "2026-11"))
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let words: Vec<&str> = written
        .iter()
        .map(|l| l["trigger"].as_str().unwrap())
        .collect();
    assert_eq!(words, every.map(spelled));
    let mut distinct = words.clone();
    distinct.sort_unstable();
    distinct.dedup();
    assert_eq!(distinct.len(), every.len(), "each its own string");
}
