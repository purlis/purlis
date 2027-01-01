// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;

#[test]
fn the_main_version_is_the_number_a_version_starts_with() {
    assert_eq!(main_number("26.1.2</string>"), Some(26));
    assert_eq!(main_number("26</string>"), Some(26));
    assert_eq!(main_number("7.0.0-43-generic\n"), Some(7));
    assert_eq!(main_number("rolling"), None);
}

#[test]
fn a_build_made_by_hand_says_nothing_of_itself_and_has_no_recipient() {
    // A test's build is one: its profile is no release workflow's.
    assert_eq!(about(), None);
    assert!(this_build().is_none());
}

#[test]
fn a_thing_used_is_told_from_another_and_its_id_is_not_in_what_is_told() {
    let told = used(Feature::Browser, "chat-7");
    assert_eq!(told, used(Feature::Browser, "chat-7"));
    assert_ne!(told, used(Feature::Browser, "chat-8"));
    assert!(!format!("{told:?}").contains("chat-7"));
}

#[test]
fn an_agent_purlis_does_not_ship_is_other() {
    assert_eq!(agent(None), Agent::Other);
    let shipped = Harness::ALL.map(|harness| agent(Some(harness)));
    assert_eq!(shipped, [Agent::ClaudeCode, Agent::Codex, Agent::Opencode]);
}
