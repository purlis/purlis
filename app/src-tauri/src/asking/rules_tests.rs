// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Ask less** on the ✋'s list (ADR 0121 decision 7, #6010): which asks a cool-off holds apart.

use super::*;
use crate::sandboxing::GrantWhat;
use crate::taskblocks::HeldBlock;
use purlis_core::askrules::{Answered, CoolOff, Record};

const NOW: u64 = 1_800_000_000;
const PROJECT: &str = "project-key";

fn host_ask(session: u32) -> Shown {
    let block = HeldBlock {
        operation: "connect".to_owned(),
        kind: "host".to_owned(),
        what: GrantWhat::Host,
        target: "api.example.com".to_owned(),
    };
    sandbox_block(
        session,
        &block,
        &purlis_core::sandbox::policy::Locks::none(),
        &purlis_core::sandbox::services::Declared::default(),
    )
    .expect("a host's ask")
}

fn listing(asks: Vec<Shown>) -> Asking {
    Asking {
        plane: PlaneId::for_tests(std::path::Path::new("/p")),
        asks,
        with_asking_chat: Vec::new(),
        snoozed: Vec::new(),
        snoozed_until: None,
        cooling: Vec::new(),
        cooling_until: None,
        on_finish_rows: Vec::new(),
    }
}

fn answered(ask: &Shown, session: u32, option: &str, allows: bool, at: u64) -> Answered {
    Answered {
        project: PROJECT.to_owned(),
        session,
        request: request_of(ask).expect("named"),
        option: option.to_owned(),
        allows,
        at,
        raised: None,
    }
}

#[test]
fn a_hosts_ask_is_named_by_its_source_and_host() {
    assert_eq!(
        request_of(&host_ask(1)).as_deref(),
        Some(r#"["sandbox-host","api.example.com"]"#)
    );
    assert_eq!(request_of(&host_ask(1)), request_of(&host_ask(2)));
}

#[test]
fn no_ask_is_offered_a_rule_however_often_its_allow_was_given() {
    // M75 slice 19, Q314.15: the rule offer after two Allows is gone. An ask is still named by
    // its request, so its answer is noted against it, and carries nothing more.
    let ask = host_ask(3);
    let record = Record {
        answered: vec![
            answered(&ask, 1, "chat", true, NOW - 600),
            answered(&ask, 2, "chat", true, NOW - 60),
        ],
        ..Record::default()
    };
    let listed = with_rules(
        listing(vec![ask.clone()]),
        &record,
        PROJECT,
        NOW,
        CoolOff::shipped,
    );
    assert_eq!(
        listed.asks[0].rule,
        Some(RuleShown {
            request: request_of(&ask).expect("named"),
        })
    );
}

#[test]
fn a_question_is_never_named() {
    let ask = question(1, None, Vec::new());
    assert_eq!(request_of(&ask), None);
    let listed = with_rules(
        listing(vec![ask]),
        &Record::default(),
        PROJECT,
        NOW,
        CoolOff::shipped,
    );
    assert_eq!(listed.asks[0].rule, None);
}

#[test]
fn a_second_dont_allow_holds_that_chats_ask_apart_until_the_cool_off_ends() {
    let held = host_ask(1);
    let other = host_ask(2);
    let record = Record {
        answered: vec![
            answered(&held, 1, "keep", false, NOW - 600),
            answered(&held, 1, "keep", false, NOW - 60),
        ],
        ..Record::default()
    };
    let listed = with_rules(
        listing(vec![held, other]),
        &record,
        PROJECT,
        NOW,
        CoolOff::shipped,
    );
    assert_eq!(
        listed
            .asks
            .iter()
            .map(|one| one.session)
            .collect::<Vec<_>>(),
        [2],
        "another chat's same ask is counted"
    );
    assert_eq!(
        listed
            .cooling
            .iter()
            .map(|one| one.session)
            .collect::<Vec<_>>(),
        [1]
    );
    let until = u32::try_from(NOW - 60 + purlis_core::askrules::CoolOff::shipped().for_secs)
        .expect("a time");
    assert_eq!(listed.cooling_until, Some(until));
}

#[test]
fn a_budget_or_loop_pause_is_never_named_nor_cooled_off() {
    use crate::pausing::{Paused, Why};
    let budget = Paused {
        why: Why::Budget(purlis_core::dispatchlimits::Reached::Time {
            limit: 30,
            worked: 30,
        }),
        since: 1_000,
        held: vec![1],
        raised: false,
    };
    let looping = Paused {
        why: Why::Looping(purlis_core::looping::Why::Failing { times: 6 }),
        since: 1_000,
        held: vec![2],
        raised: false,
    };
    let asks = vec![
        pauses::paused(1, &budget, Vec::new(), None),
        pauses::paused(2, &looping, Vec::new(), None),
    ];
    for ask in &asks {
        assert_eq!(request_of(ask), None, "{:?}", ask.source);
    }
    // Stop twice, and Continue twice, as a host's answers would be counted.
    let said = |session: u32, option: &str, allows: bool, at: u64| Answered {
        project: PROJECT.to_owned(),
        session,
        request: format!(r#"["budget","paused:{session}"]"#),
        option: option.to_owned(),
        allows,
        at,
        raised: None,
    };
    let record = Record {
        answered: vec![
            said(1, pauses::STOP, false, NOW - 600),
            said(1, pauses::STOP, false, NOW - 120),
            said(2, pauses::FINE, true, NOW - 600),
            said(2, pauses::FINE, true, NOW - 120),
        ],
        ..Record::default()
    };
    let listed = with_rules(listing(asks), &record, PROJECT, NOW, CoolOff::shipped);
    assert_eq!(
        listed
            .asks
            .iter()
            .map(|one| one.session)
            .collect::<Vec<_>>(),
        [1, 2],
        "both still counted on the ✋"
    );
    assert!(listed.cooling.is_empty());
    assert_eq!(listed.cooling_until, None);
    assert!(listed.asks.iter().all(|one| one.rule.is_none()));
    assert!(
        listed
            .asks
            .iter()
            .flat_map(|one| &one.options)
            .all(|one| one.scope.is_none())
    );
}

/// Chat `session`'s ask to run `curl` with `TOKEN` from vault `team`, as persona `devops`: a
/// reviewed program, so it offers Allow for this chat and Always allow (ADR 0112).
fn run_ask(session: u32) -> Shown {
    use purlis_core::secrets::ask::run::{Bound, Hosts, Offer, OpenRun};
    let open = OpenRun {
        ahead: false,
        fills: Vec::new(),
        offer: Offer::Program,
        id: session,
        persona: "devops".to_owned(),
        bound: Bound {
            chat: session,
            name: "curl".to_owned(),
            program: "/usr/bin/curl".into(),
            vault: "team".to_owned(),
            env: vec!["A=TOKEN".to_owned()],
            file: Vec::new(),
            cwd: "/work".into(),
            args: vec!["https://api.example.test".to_owned()],
        },
        hosts: Hosts::Listed(vec!["api.example.test".to_owned()]),
        caution: None,
        not_its_vault: false,
        command: "curl https://api.example.test".to_owned(),
        since: 0,
    };
    run_grant(
        &open,
        &purlis_core::sandbox::policy::Locks::none(),
        false,
        &|_| false,
    )
}

#[test]
fn a_runs_always_allow_is_a_rule_for_this_project() {
    let ask = run_ask(1);
    let scopes: Vec<(&str, Option<RuleScope>)> = ask
        .options
        .iter()
        .map(|one| (one.id.as_str(), one.scope))
        .collect();
    assert_eq!(
        scopes,
        [
            (RUN_ALLOW_ONCE, None),
            (RUN_ALLOW_CHAT, Some(RuleScope::Chat)),
            (RUN_ALLOW_ALWAYS, Some(RuleScope::Project)),
            (KEEP, None),
        ]
    );
}
