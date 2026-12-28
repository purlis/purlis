// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! #10619: a window draws the permission asks its project's home holds, and decides none.

use super::homes::{AskOfTheHome, HomesAsks};
use super::*;
use crate::hookwire::permission::PermissionAsked;

fn asked(chat: u32, command: &str) -> PermissionAsked {
    serde_json::from_value(serde_json::json!({
        "chat": chat,
        "permission_request": Source::ClaudeCode,
        "payload": {
            "hook_event_name": "PermissionRequest",
            "tool_name": "Bash",
            "tool_input": {"command": command},
        },
    }))
    .expect("a hook's line")
}

fn of_the_home(chat: u32, command: &str, raised_ago_ms: u64) -> AskOfTheHome {
    AskOfTheHome {
        id: AskId::new(),
        asked: asked(chat, command),
        raised_ago_ms,
        ended_ago_ms: None,
    }
}

#[test]
fn a_window_draws_an_ask_of_the_home_as_the_home_raised_it() {
    let now = Instant::now() + Duration::from_secs(3600);
    let home = HookAsks::new(Arc::new(Asks::new()));
    let line = asked(3, "npm test");
    let raised = home
        .raise("3", line.permission_request, &line.payload, now)
        .expect("raised")
        .raised;

    let drawn = HomesAsks::default();
    drawn.holds(
        AskOfTheHome {
            id: raised.id.clone(),
            asked: line,
            raised_ago_ms: 5_000,
            ended_ago_ms: None,
        },
        now,
    );

    let at = now - Duration::from_secs(5);
    assert_eq!(drawn.pending_since(), vec![(raised, at)]);
    assert!(drawn.lapsed().is_empty());
}

#[test]
fn what_the_home_says_it_holds_takes_the_place_of_all_it_said_before() {
    let now = Instant::now() + Duration::from_secs(3600);
    let drawn = HomesAsks::default();
    drawn.holds(of_the_home(3, "npm test", 0), now);
    let (older, newer) = (of_the_home(4, "ls", 9_000), of_the_home(3, "pwd", 1_000));

    drawn.are(vec![newer.clone(), older.clone()], now);

    let ids: Vec<AskId> = drawn
        .pending_since()
        .into_iter()
        .map(|(raised, _)| raised.id)
        .collect();
    assert_eq!(ids, [older.id, newer.id], "the longest waiting first");
}

#[test]
fn an_ask_that_timed_out_in_the_home_is_drawn_as_one_that_still_takes_an_answer() {
    let now = Instant::now() + Duration::from_secs(3600);
    let drawn = HomesAsks::default();
    let ask = of_the_home(3, "npm test", 60_000);
    drawn.holds(ask.clone(), now);

    drawn.holds(
        AskOfTheHome {
            ended_ago_ms: Some(2_000),
            ..ask.clone()
        },
        now,
    );

    assert!(drawn.pending_since().is_empty());
    let lapsed = drawn.lapsed();
    assert_eq!(lapsed.len(), 1);
    assert_eq!(lapsed[0].raised.id, ask.id);
    assert_eq!(lapsed[0].ended, now - Duration::from_secs(2));
}

#[test]
fn an_ask_goes_as_the_home_says_it_is_over_and_never_by_the_windows_own_clock() {
    let raised = Instant::now();
    let drawn = HomesAsks::default();
    let ask = of_the_home(3, "npm test", 0);
    drawn.holds(ask.clone(), raised);
    // Far past its deadline: only the home says whether it timed out.
    drawn.holds(
        of_the_home(4, "ls", 0),
        raised + HOOK_TIMEOUT + HOOK_TIMEOUT,
    );
    assert_eq!(drawn.pending_since().len(), 2);

    assert!(drawn.over(&ask.id));
    assert!(!drawn.over(&ask.id), "it is drawn no more");
    assert_eq!(drawn.pending_since().len(), 1);
}

#[test]
fn nothing_of_a_home_that_is_not_reached_is_drawn() {
    let drawn = HomesAsks::default();
    assert!(!drawn.are_not_known());
    drawn.holds(of_the_home(3, "npm test", 0), Instant::now());

    assert!(drawn.are_not_known());
    assert!(drawn.pending_since().is_empty());
}

/// V28c: an allow that lasts from now on is offered nowhere, by the home or a window's view.
#[test]
fn a_window_offers_no_answer_the_home_hides() {
    let now = Instant::now();
    let mut line = asked(3, "npm test");
    line.permission_request = Source::Opencode;
    line.payload = serde_json::json!({
        "id": "per_1", "sessionID": "ses_1", "permission": "webfetch",
        "patterns": ["https://example.com"], "always": ["https://example.com"],
        "metadata": {}
    });
    let home = HookAsks::new(Arc::new(Asks::new()));
    let raised = home
        .raise("3", Source::Opencode, &line.payload, now)
        .expect("raised")
        .raised;

    let drawn = HomesAsks::default();
    drawn.holds(
        AskOfTheHome {
            id: raised.id.clone(),
            asked: line,
            raised_ago_ms: 0,
            ended_ago_ms: None,
        },
        now,
    );

    assert_eq!(drawn.pending_since()[0].0.ask.options, raised.ask.options);
}
