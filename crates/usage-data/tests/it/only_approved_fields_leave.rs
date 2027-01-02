// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The list is closed: every field that can leave is on ADR 0083's, and the bytes of every fact
//! are recorded.

use std::collections::BTreeSet;
use std::sync::Mutex;

use jiff::Timestamp;
use purlis_usage_data::{
    Agent, AgentReason, Blocked, CreateProjectReason, Fact, Feature, GetProjectReason, GitReason,
    Host, LocalProjectReason, Milestone, Screen, SignInReason, StartChatReason, Stuck, Thing,
    UsageData, Used, Version,
};
use serde_json::Value;

use crate::support::{Rig, at};

/// **Every field that may leave** (ADR 0083, amended 2026-12-27). Another is a change to that
/// record first.
const APPROVED: &[&str] = &[
    // Which event, and the fields of its own.
    "event",
    "milestone",
    "step",
    "reason",
    "claude_code",
    "codex",
    "opencode",
    "other_agent",
    "chats",
    "tasks",
    "browser",
    "skills",
    "change_review",
    "remote_runners",
    "phone",
    // Where the person got stuck, each only where they did.
    "setup_left_unfinished",
    "setup_pressed_again",
    "setup_refused",
    "start_chat_left_unfinished",
    "start_chat_pressed_again",
    "start_chat_refused",
    "dispatch_task_left_unfinished",
    "dispatch_task_pressed_again",
    "dispatch_task_refused",
    "pair_phone_left_unfinished",
    "pair_phone_pressed_again",
    "pair_phone_refused",
    "change_review_pressed_again",
    "change_review_refused",
    "settings_pressed_again",
    "settings_refused",
    // What every event says.
    "event_id",
    "day",
    "id",
    "format",
    "version",
    "channel",
    "os",
    "os_version",
    "device",
    // On the purlis team's own devices alone.
    "internal",
];

/// Those of them that say where the person got stuck. Change review and Settings have nothing to
/// leave unfinished, and no screen about a vault, the sandbox or a permission is here.
const STUCK: &[&str] = &[
    "setup_left_unfinished",
    "setup_pressed_again",
    "setup_refused",
    "start_chat_left_unfinished",
    "start_chat_pressed_again",
    "start_chat_refused",
    "dispatch_task_left_unfinished",
    "dispatch_task_pressed_again",
    "dispatch_task_refused",
    "pair_phone_left_unfinished",
    "pair_phone_pressed_again",
    "pair_phone_refused",
    "change_review_pressed_again",
    "change_review_refused",
    "settings_pressed_again",
    "settings_refused",
];

const RECORDED: &str = include_str!("../fixtures/bodies.jsonl");

const NOW: &str = "2026-12-27T10:15:00Z";

/// The body each fact makes, on a device of its own, and then two of a day's summary: one of a day
/// on which nothing but the person's own act was seen, and one with every range and agent and every
/// way of getting stuck. The last is the first fact again, on a device of the purlis team's own.
fn bodies() -> Vec<String> {
    let used = everything_used();
    let mut all = facts();
    all.extend([summary(&[]), summary(&used), one_fact(Fact::ALL[0], true)]);
    all
}

/// The same two summaries, of a phone's day.
fn phones_bodies() -> [String; 2] {
    [phones_summary(&[]), phones_summary(&everything_used())]
}

fn everything_used() -> Vec<Fact> {
    [
        (Feature::Chats, 1),
        (Feature::Tasks, 2),
        (Feature::Browser, 5),
        (Feature::Skills, 6),
        (Feature::ChangeReview, 1),
        (Feature::RemoteRunners, 3),
        (Feature::Phone, 40),
    ]
    .into_iter()
    .flat_map(|(feature, times)| {
        (0..times).map(move |n| Fact::Used(Used::Feature(feature, Thing(n))))
    })
    .chain(
        [
            Agent::ClaudeCode,
            Agent::Codex,
            Agent::Opencode,
            Agent::Other,
        ]
        .map(|agent| Fact::Used(Used::Agent(agent))),
    )
    .chain(every_way_of_getting_stuck())
    .collect()
}

/// Each screen's ways of getting stuck, on the first once, on the next twice and so on.
fn every_way_of_getting_stuck() -> impl Iterator<Item = Fact> {
    Screen::ALL
        .into_iter()
        .enumerate()
        .flat_map(|(at, screen)| {
            let mut ways = vec![Stuck::PressedAgain, Stuck::Refused];
            if !matches!(screen, Screen::ChangeReview | Screen::Settings) {
                ways.push(Stuck::LeftUnfinished);
            }
            ways.into_iter()
                .flat_map(move |way| std::iter::repeat_n(Fact::Stuck(screen, way), at + 1))
        })
}

/// The body of the summary of the day of [`NOW`], on which the person acted and `used` was used.
fn summary(used: &[Fact]) -> String {
    let rig = Rig::new();
    let host = rig.host();
    summary_on(&rig, host, used)
}

fn phones_summary(used: &[Fact]) -> String {
    let rig = Rig::new();
    let host = rig.phone();
    summary_on(&rig, host, used)
}

fn summary_on(rig: &Rig, host: Host, used: &[Fact]) -> String {
    let device = UsageData::at(rig.dir(), host);
    device.say_yes(&[], at(NOW)).unwrap();
    for fact in [Fact::PersonActed].iter().chain(used) {
        assert!(device.record(*fact, at(NOW)).unwrap());
    }
    let over: Timestamp = at("2026-12-28T00:00:00Z");
    device.send_due(&*rig.recording, over).unwrap();
    device.standing(over).unwrap().waiting.unwrap()
}

fn facts() -> Vec<String> {
    Fact::ALL
        .iter()
        .map(|fact| one_fact(*fact, false))
        .collect()
}

/// The body of `fact` alone, on a device that is marked as the purlis team's own where `internal`.
fn one_fact(fact: Fact, internal: bool) -> String {
    let rig = Rig::new();
    let mut host = rig.host();
    host.build.as_mut().unwrap().about.internal = internal;
    let device = UsageData::at(rig.dir(), host);
    device.say_yes(&[], at(NOW)).unwrap();
    assert!(device.record(fact, at(NOW)).unwrap());
    device.standing(at(NOW)).unwrap().waiting.unwrap()
}

/// Where each fact is in [`Fact::ALL`]. A new one does not compile here until it has a place, and
/// then has no recorded bytes until it is in the list too.
const fn place(fact: Fact) -> usize {
    match fact {
        Fact::Milestone { milestone } => match milestone {
            Milestone::FirstProjectOpened => 0,
            Milestone::FirstChatStarted => 1,
            Milestone::FirstChatAnswered => 2,
            Milestone::FirstTaskDispatched => 3,
            Milestone::PhonePaired => 4,
        },
        Fact::SetupBlocked(blocked) => match blocked {
            Blocked::SignIn(SignInReason::Expired) => 5,
            Blocked::SignIn(SignInReason::Declined) => 6,
            Blocked::SignIn(SignInReason::Other) => 7,
            Blocked::Git(GitReason::NotInstalled) => 8,
            Blocked::CreateProject(CreateProjectReason::NotSignedIn) => 9,
            Blocked::CreateProject(CreateProjectReason::NoAccess) => 10,
            Blocked::CreateProject(CreateProjectReason::Unreachable) => 11,
            Blocked::CreateProject(CreateProjectReason::NameTaken) => 12,
            Blocked::CreateProject(CreateProjectReason::FolderNotUsable) => 13,
            Blocked::CreateProject(CreateProjectReason::Other) => 14,
            Blocked::GetProject(GetProjectReason::NotFound) => 15,
            Blocked::GetProject(GetProjectReason::NoAccess) => 16,
            Blocked::GetProject(GetProjectReason::Unreachable) => 17,
            Blocked::GetProject(GetProjectReason::FolderNotUsable) => 18,
            Blocked::GetProject(GetProjectReason::Other) => 19,
            Blocked::LocalProject(LocalProjectReason::Other) => 20,
            Blocked::Agent(AgentReason::NotInstalled) => 21,
            Blocked::StartChat(StartChatReason::AgentNotInstalled) => 22,
            Blocked::StartChat(StartChatReason::AgentNotSignedIn) => 23,
            Blocked::StartChat(StartChatReason::Other) => LAST,
        },
        // Counted, and no event of their own.
        Fact::PersonActed | Fact::Used(_) | Fact::Stuck(..) => usize::MAX,
    }
}

/// The place of the last fact. Two facts given one place fail below.
const LAST: usize = 24;

#[test]
fn the_list_of_facts_holds_every_one() {
    assert_eq!(Fact::ALL.len(), LAST + 1);
    for (at, fact) in Fact::ALL.iter().enumerate() {
        assert_eq!(place(*fact), at);
    }
}

#[test]
fn every_facts_bytes_are_the_recorded_ones() {
    let made: Vec<String> = bodies().into_iter().chain(phones_bodies()).collect();
    assert_eq!(made, RECORDED.lines().collect::<Vec<_>>());
}

#[test]
fn every_field_that_can_leave_is_on_the_approved_list() {
    let mut seen = BTreeSet::new();
    for body in bodies().into_iter().chain(phones_bodies()) {
        let body: Value = serde_json::from_str(&body).unwrap();
        for event in body["events"].as_array().unwrap() {
            for (field, value) in event.as_object().unwrap() {
                assert!(
                    APPROVED.contains(&field.as_str()),
                    "{field} is not a field ADR 0083 lets leave"
                );
                assert!(!value.is_object() && !value.is_array(), "{field} is nested");
                seen.insert(field.clone());
            }
        }
    }
    let approved: BTreeSet<String> = APPROVED.iter().map(|&f| f.to_owned()).collect();
    assert_eq!(seen, approved, "the list names a field nothing says");
}

/// The event a device sends that draws `id` for its ID and `event` for the event, at `now`.
fn event(id: u128, event: u128, now: &str, version: &str) -> Value {
    let draws = Mutex::new(vec![0, event, id]);
    let rig = Rig::new();
    let mut host = rig.host();
    host.random = Box::new(move || Ok(draws.lock().unwrap().pop().expect("a draw")));
    host.build.as_mut().unwrap().about.version = version.parse().unwrap();
    let device = UsageData::at(rig.dir(), host);
    device.say_yes(&[], at(now)).unwrap();
    assert!(device.record(Fact::ALL[0], at(now)).unwrap());
    let body: Value =
        serde_json::from_str(&device.standing(at(now)).unwrap().waiting.unwrap()).unwrap();
    body["events"][0].clone()
}

#[test]
fn an_event_id_is_a_random_draw_of_its_own_and_comes_from_nothing_else() {
    let one = event(1, 2, NOW, "0.5.2");
    // Another device, day and version, and the same draw for the event.
    let elsewhere = event(9, 2, "2027-02-03T04:05:06Z", "0.6.0");
    assert_eq!(one["event_id"], elsewhere["event_id"]);
    assert_ne!(one["id"], elsewhere["id"]);
    // The same device, moment and version, and another draw.
    let again = event(1, 3, NOW, "0.5.2");
    assert_eq!(one["id"], again["id"]);
    assert_ne!(one["event_id"], again["event_id"]);
}

#[test]
fn each_event_holds_the_fields_of_its_own_and_no_others() {
    for body in bodies() {
        let body: Value = serde_json::from_str(&body).unwrap();
        let event = &body["events"][0];
        let own: Vec<&str> = APPROVED[1..APPROVED.len() - 10]
            .iter()
            .copied()
            .filter(|field| event.get(*field).is_some())
            .collect();
        match event["event"].as_str().unwrap() {
            "milestone" => assert_eq!(own, ["milestone"]),
            "setup_blocked" => assert_eq!(own, ["step", "reason"]),
            "daily_summary" => assert_eq!(
                own.iter()
                    .filter(|field| !STUCK.contains(field))
                    .copied()
                    .collect::<Vec<_>>(),
                [
                    "claude_code",
                    "codex",
                    "opencode",
                    "other_agent",
                    "chats",
                    "tasks",
                    "browser",
                    "skills",
                    "change_review",
                    "remote_runners",
                    "phone"
                ]
            ),
            other => panic!("{other} is not an event ADR 0083 lets leave"),
        }
    }
}

/// `0` would say that none was used, and a phone does not see whether any was.
#[test]
fn a_phone_names_no_feature_it_does_not_see() {
    for body in phones_bodies() {
        let body: Value = serde_json::from_str(&body).unwrap();
        let said = body["events"][0].as_object().unwrap();
        assert_eq!(said["device"], "phone");
        assert_eq!(said["os"], "ios");
        for seen in [
            "claude_code",
            "codex",
            "opencode",
            "other_agent",
            "chats",
            "change_review",
        ] {
            assert!(said.contains_key(seen), "{seen}");
        }
        for unseen in ["tasks", "browser", "skills", "remote_runners", "phone"] {
            assert!(!said.contains_key(unseen), "{unseen}");
        }
    }
}

#[test]
fn where_the_person_got_stuck_is_a_range_and_is_not_named_where_they_did_not() {
    let events: Vec<Value> = bodies()
        .iter()
        .map(|body| serde_json::from_str::<Value>(body).unwrap()["events"][0].clone())
        .collect();
    let [.., quiet, full, _] = events.as_slice() else {
        panic!("no summaries");
    };
    for field in STUCK {
        assert_eq!(quiet.get(field), None, "{field}");
        assert!(
            ["1", "2-5", "6+"].contains(&full[field].as_str().unwrap()),
            "{field}"
        );
    }
}

#[test]
fn only_a_device_of_the_teams_own_says_so() {
    let bodies = bodies();
    let (internal, others) = bodies.split_last().unwrap();
    assert!(internal.contains("\"internal\":true"), "{internal}");
    assert!(others.iter().all(|body| !body.contains("internal")));
}

#[test]
fn a_day_leaves_and_no_time_does() {
    for body in bodies() {
        assert!(body.contains("\"day\":\"2026-12-27\""), "{body}");
        assert!(!body.contains("10:15"), "{body}");
    }
}

#[test]
fn a_version_is_numbers_and_takes_no_other_text() {
    for version in ["0.5.2", "1.0.0", "0.5.2-dev.4711"] {
        assert_eq!(version.parse::<Version>().unwrap().to_string(), version);
    }
    for other in [
        "",
        "0.5",
        "0.5.2.1",
        "0.5.2-dev",
        "0.5.2-dev.",
        "0.5.2-/home/someone",
        "0.5.2-dev.1 someone",
        "v0.5.2",
        "0.5.x",
    ] {
        assert!(other.parse::<Version>().is_err(), "{other:?}");
    }
}
