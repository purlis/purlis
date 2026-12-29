// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A setup step that is blocked is told once per device, with the first reason it had, and only
//! while the person is still setting up: until this device's first chat is answered (#10710).

use purlis_usage_data::{
    Blocked, FILE, Fact, GetProjectReason, GitReason, Milestone, StartChatReason, UsageData,
};
use serde_json::{Value, json};

use crate::support::{ANSWERED, Rig, at, days};

const DAY_ONE: &str = "2026-12-27T09:00:00Z";

const UNREACHABLE: Fact = Fact::SetupBlocked(Blocked::GetProject(GetProjectReason::Unreachable));
const NOT_FOUND: Fact = Fact::SetupBlocked(Blocked::GetProject(GetProjectReason::NotFound));
const NO_GIT: Fact = Fact::SetupBlocked(Blocked::Git(GitReason::NotInstalled));

/// The step and the reason of each event that waits.
fn waiting(device: &UsageData) -> Vec<(String, String)> {
    let Some(body) = device.standing(at(DAY_ONE)).unwrap().waiting else {
        return Vec::new();
    };
    let body: Value = serde_json::from_str(&body).unwrap();
    let said = |event: &Value, field: &str| event[field].as_str().unwrap().to_owned();
    body["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|event| (said(event, "step"), said(event, "reason")))
        .collect()
}

#[test]
fn a_step_is_told_once_with_the_first_reason_it_had() {
    let rig = Rig::new();
    let device = rig.device();
    device.say_yes(&[], at(DAY_ONE)).unwrap();
    assert!(device.record(UNREACHABLE, at(DAY_ONE)).unwrap());
    assert!(!device.record(UNREACHABLE, at(DAY_ONE)).unwrap());
    assert!(!device.record(NOT_FOUND, at(DAY_ONE)).unwrap(), "again");
    assert_eq!(
        waiting(&device),
        [("get_project".to_owned(), "unreachable".to_owned())]
    );
    // Nor once it has left, nor after a no and another yes.
    assert_eq!(rig.run(&device, at(DAY_ONE), days(2)), 1);
    let later = at(DAY_ONE) + days(2);
    assert!(!device.record(NOT_FOUND, later).unwrap());
    device.say_no(later).unwrap();
    device.say_yes(&[], later).unwrap();
    assert!(!device.record(NOT_FOUND, later).unwrap());
}

#[test]
fn each_step_is_told_for_itself() {
    let rig = Rig::new();
    let device = rig.device();
    device.say_yes(&[], at(DAY_ONE)).unwrap();
    assert!(device.record(NO_GIT, at(DAY_ONE)).unwrap());
    assert!(device.record(NOT_FOUND, at(DAY_ONE)).unwrap());
    assert_eq!(
        waiting(&device),
        [
            ("git".to_owned(), "not_installed".to_owned()),
            ("get_project".to_owned(), "not_found".to_owned())
        ]
    );
}

#[test]
fn no_step_is_told_as_blocked_once_the_first_chat_was_answered() {
    let rig = Rig::new();
    let device = rig.device();
    device.say_yes(&[], at(DAY_ONE)).unwrap();
    // A chat that was only started is no working chat yet.
    let started = Fact::milestone(Milestone::FirstChatStarted);
    assert!(device.record(started, at(DAY_ONE)).unwrap());
    assert!(device.record(NO_GIT, at(DAY_ONE)).unwrap());
    assert!(device.record(ANSWERED, at(DAY_ONE)).unwrap());
    assert!(!device.record(NOT_FOUND, at(DAY_ONE)).unwrap());
}

#[test]
fn someone_who_used_purlis_before_the_yes_is_not_told_as_blocked() {
    let rig = Rig::new();
    let device = rig.device();
    device
        .say_yes(&[Milestone::FirstChatAnswered], at(DAY_ONE))
        .unwrap();
    let before = rig.on_disk();
    for fact in Fact::ALL {
        if let Fact::SetupBlocked(_) = fact {
            assert!(!device.record(*fact, at(DAY_ONE)).unwrap(), "{fact:?}");
        }
    }
    assert_eq!(rig.on_disk(), before, "nor is it noted");
    assert_eq!(rig.run(&device, at(DAY_ONE), days(3)), 0);
}

/// The words other builds read in the file: one that changed would be told a second time.
#[test]
fn what_was_told_is_kept_by_these_words() {
    let rig = Rig::new();
    let device = rig.device();
    device.say_yes(&[], at(DAY_ONE)).unwrap();
    let other = Fact::SetupBlocked(Blocked::StartChat(StartChatReason::Other));
    assert!(device.record(other, at(DAY_ONE)).unwrap());
    // The answer last: it ends what is told of setting up.
    for fact in Fact::ALL.iter().filter(|fact| **fact != ANSWERED) {
        device.record(*fact, at(DAY_ONE)).unwrap();
    }
    device.record(ANSWERED, at(DAY_ONE)).unwrap();
    assert_eq!(
        rig.json(FILE)["once"],
        json!([
            "first_chat_answered",
            "first_chat_started",
            "first_project_opened",
            "first_task_dispatched",
            "phone_paired",
            "setup_blocked_agent",
            "setup_blocked_create_project",
            "setup_blocked_get_project",
            "setup_blocked_git",
            "setup_blocked_local_project",
            "setup_blocked_sign_in",
            "setup_blocked_start_chat",
        ])
    );
}
