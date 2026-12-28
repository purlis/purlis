// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **On a computer that said yes, the first answered chat becomes one send, listed in the network
//! log and the sent list** (#10706, spec #10702, ADR 0083 as amended 2026-12-27).
//!
//! The report is the one a chat's `Stop` hook makes, the recipient and what carries to it are the
//! recording stand-in, and the bytes asserted are the ones it was handed. What the shared crate
//! decides is tested at its own interface (`crates/usage-data/tests/it`).

use crate::support;

use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use jiff::{SignedDuration, Timestamp};
use purlis_core::hookwire::{Conversation, Report};
use purlis_core::machine;
use purlis_core::netlog::{self, Feature, Party};
use purlis_core::reopen;
use purlis_core::state::Event;
use purlis_core::usagedata::recording::Recording;
use purlis_core::usagedata::{
    About, Build, Carried, Carrier, Channel, Device, Milestone, Os, Request, Sends, Terms,
    UsageData, answer, answered, follow, open, passed, send_due,
};
use support::forge_cli::{in_a_child, in_child};

const CONVERSATION: &str = "3f1c1a52-7c0e-4d53-9c56-0f1f7f4f7a10";

const TERMS: Terms = Terms {
    company: "Example Company",
    recipient: "a recording",
    notice: 1,
};

fn about() -> About {
    About {
        version: "0.5.2".parse().expect("a version"),
        channel: Channel::Dev,
        os: Os::Linux,
        os_version: Some(7),
        device: Device::Computer,
    }
}

fn data(root: &Path, recording: &Arc<Recording>) -> UsageData {
    let build = Build {
        recipient: recording.clone(),
        about: about(),
    };
    open(root, Some(build), false).expect("opened")
}

/// What a hook of chat 1's own harness says of `event`.
fn report(event: Event) -> Report {
    Report {
        chat: 1,
        event,
        conversation: Conversation::Named(CONVERSATION.into()),
        pid: None,
        agent: None,
        detail: Default::default(),
    }
}

#[test]
fn only_a_turn_the_chats_own_agent_ended_is_an_answer() {
    purlis_core::unsteered!();
    let its_own = Some(CONVERSATION);
    assert!(answered(&report(Event::Stop), its_own).is_some());

    for no_answer in [
        Event::SessionStart,
        Event::UserPromptSubmit,
        Event::Notification,
        Event::SubagentStop,
        // The turn ended in an error.
        Event::StopFailure,
        Event::SessionEnd,
    ] {
        assert_eq!(answered(&report(no_answer), its_own), None, "{no_answer:?}");
    }
    let helper = Report {
        agent: Some("a-helper".into()),
        ..report(Event::Stop)
    };
    assert_eq!(answered(&helper, its_own), None);
    // A harness run inside the chat, under a conversation of its own.
    assert_eq!(answered(&report(Event::Stop), Some("another")), None);
    assert_eq!(answered(&report(Event::Stop), None), None);
}

/// In a child, whose config home and network log are its own.
#[test]
fn a_send_of_usage_data_is_listed_in_a_child_of_its_own() {
    purlis_core::unsteered!();
    in_a_child(
        "an_answered_chat_becomes_one_send_of_usage_data::listed::",
        "bin",
    );
}

mod listed {
    use super::*;

    #[test]
    fn the_first_answered_chat_leaves_once_and_both_lists_say_so() {
        purlis_core::unsteered!();
        if !in_child() {
            return;
        }
        let root = machine::config_root().expect("a config home");
        let recording = Arc::new(Recording::new(TERMS));
        let data = data(&root, &recording);
        let start: Timestamp = "2026-12-27T09:00:00Z".parse().unwrap();
        answer(&data, &root, true, start).expect("kept");

        for _ in 0..2 {
            let fact = answered(&report(Event::Stop), Some(CONVERSATION)).expect("an answer");
            data.record(fact, start).expect("recorded");
        }
        for looks in 0..(6 * 24 * 3) {
            let now = start + SignedDuration::from_mins(10 * looks);
            send_due(&data, &*recording, now).expect("a look");
        }

        let received = recording.received();
        assert_eq!(received.len(), 1, "one send");
        assert!(
            received[0].body.contains("\"first_chat_answered\""),
            "{}",
            received[0].body
        );
        let sent = data.standing(start).expect("read").sent;
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].bytes, received[0].body, "the exact bytes");

        let logged: Vec<_> = netlog::entries(&root)
            .into_iter()
            .map(|one| (one.feature, one.to, one.host, one.method, one.status))
            .collect();
        assert_eq!(
            logged,
            [(
                Feature::UsageData,
                Party::ThirdParty,
                "usage-data.invalid".to_owned(),
                "POST".to_owned(),
                Some(200)
            )]
        );
    }
}

/// A plane whose app dealt `dealt` chats their numbers, remembered by the store under `root`.
fn a_project(root: &Path, dealt: Option<u32>) -> tempfile::TempDir {
    let plane = tempfile::tempdir().unwrap();
    std::fs::write(plane.path().join("charter.toml"), "").unwrap();
    if let Some(dealt) = dealt {
        let record = reopen::Record {
            dealt,
            ..Default::default()
        };
        reopen::write(plane.path(), &record).expect("a record");
    }
    machine::update(root, |store| store.remember(plane.path(), 1)).expect("remembered");
    plane
}

#[test]
fn a_machine_whose_projects_ever_had_a_chat_does_not_look_new() {
    purlis_core::unsteered!();
    let now = Timestamp::now();
    let new = tempfile::tempdir().unwrap();
    assert_eq!(passed(new.path(), now), []);
    let _never_quit_in = a_project(new.path(), None);
    let _no_chat_yet = a_project(new.path(), Some(0));
    assert_eq!(passed(new.path(), now), []);

    let used = tempfile::tempdir().unwrap();
    let _every_chat_closed = a_project(used.path(), Some(3));
    assert_eq!(passed(used.path(), now), [Milestone::FirstChatAnswered]);

    // A project that is gone cannot be asked.
    let moved = tempfile::tempdir().unwrap();
    drop(a_project(moved.path(), Some(0)));
    assert_eq!(passed(moved.path(), now), [Milestone::FirstChatAnswered]);

    // Nor can one it has forgotten, which a device more than a day old may have had.
    let forgetful = tempfile::tempdir().unwrap();
    machine::device_id(forgetful.path()).expect("a device");
    assert_eq!(passed(forgetful.path(), now), []);
    assert_eq!(
        passed(forgetful.path(), now + SignedDuration::from_hours(25)),
        [Milestone::FirstChatAnswered]
    );

    // And a yes there keeps the milestone back.
    let recording = Arc::new(Recording::new(TERMS));
    let data = data(used.path(), &recording);
    answer(&data, used.path(), true, now).expect("kept");
    let fact = answered(&report(Event::Stop), Some(CONVERSATION)).unwrap();
    assert!(!data.record(fact, now).unwrap());
}

/// A carrier that says it was reached, and answers only when it is let go of.
struct Stuck {
    reached: Sender<()>,
    let_go: Receiver<()>,
}

impl Carrier for Stuck {
    fn carry(&self, _: &Request) -> Carried {
        let _ = self.reached.send(());
        let _ = self.let_go.recv();
        Carried::NoAnswer
    }
}

#[test]
fn a_service_that_never_answers_holds_up_nothing_that_tells_a_fact() {
    purlis_core::unsteered!();
    let root = tempfile::tempdir().unwrap();
    let recording = Arc::new(Recording::new(TERMS));
    let fact = answered(&report(Event::Stop), Some(CONVERSATION)).unwrap();
    // Opened first, which makes the folder. Then something waits, drawn to leave at once.
    open(root.path(), None, false).unwrap();
    let soon = purlis_usage_data::UsageData::at(
        machine::dir(root.path()),
        purlis_usage_data::Host {
            build: Some(Build {
                recipient: recording.clone(),
                about: about(),
            }),
            do_not_track: false,
            random: Box::new(|| Ok(0)),
        },
    );
    let now = Timestamp::now();
    soon.say_yes(&[], now).unwrap();
    assert!(soon.record(fact, now).unwrap());

    let (reached, at_the_service) = channel();
    let (let_go, held) = channel::<()>();
    let carrier = Box::new(Stuck {
        reached,
        let_go: held,
    });
    let tell = follow(soon, carrier, Duration::from_millis(20));
    at_the_service
        .recv_timeout(Duration::from_secs(30))
        .expect("the send was made");

    let started = Instant::now();
    for _ in 0..1_000 {
        tell(fact);
    }
    // And letting go of it, as a quit does, waits for nothing.
    drop(tell);
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "told in {:?}",
        started.elapsed()
    );
    drop(let_go);
}

#[test]
fn a_build_with_no_recipient_takes_no_yes_and_keeps_nothing() {
    purlis_core::unsteered!();
    let root = tempfile::tempdir().unwrap();
    let data = open(root.path(), None, false).unwrap();
    let now = Timestamp::now();
    assert!(answer(&data, root.path(), true, now).is_err());
    let fact = answered(&report(Event::Stop), Some(CONVERSATION)).unwrap();
    assert!(!data.record(fact, now).unwrap());
    assert_eq!(data.standing(now).unwrap().sends, Sends::NoRecipient);
    let kept = std::fs::read_dir(machine::dir(root.path()))
        .unwrap()
        .count();
    assert_eq!(kept, 0, "a file was kept");
}
