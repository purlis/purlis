// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What PostHog would receive, byte for byte** (#10712). Each line of `posthog-bodies.jsonl` is the
//! request body of one line of `bodies.jsonl`, which holds every event there is. Nothing here
//! reaches PostHog.

use std::sync::Arc;

use jiff::Timestamp;
use purlis_usage_data::posthog::{PostHog, TERMS, URL};
use purlis_usage_data::{Carried, Carrier, Event, Recipient, Request, UsageData};
use serde_json::{Map, Value, json};

use crate::support::{ANSWERED, Rig, at, days};

/// Made up: no project has it.
const KEY: &str = "phc_MADE_UP_FOR_A_TEST";

const EVENTS: &str = include_str!("../fixtures/bodies.jsonl");
const RECORDED: &str = include_str!("../fixtures/posthog-bodies.jsonl");

const YES: &str = "2026-12-27T09:00:00Z";
const CHAT: &str = "2026-12-27T10:15:00Z";

fn posthog() -> PostHog {
    PostHog::with_key(KEY).expect("a project token")
}

/// The events of one line of `bodies.jsonl`.
fn events(line: &str) -> Vec<Event> {
    let body: Value = serde_json::from_str(line).unwrap();
    serde_json::from_value(body["events"].clone()).unwrap()
}

/// The one event of each request, as PostHog reads it, beside the event it was made from.
fn sent() -> Vec<(Map<String, Value>, Map<String, Value>)> {
    EVENTS
        .lines()
        .map(|line| {
            let body: Value = serde_json::from_str(&posthog().request(&events(line)).body).unwrap();
            let made_from: Value = serde_json::from_str(line).unwrap();
            let one = |list: &Value| list[0].as_object().unwrap().clone();
            (one(&body["batch"]), one(&made_from["events"]))
        })
        .collect()
}

#[test]
fn every_events_bytes_are_the_recorded_ones() {
    let bodies: Vec<String> = EVENTS
        .lines()
        .map(|line| posthog().request(&events(line)).body)
        .collect();
    assert_eq!(bodies, RECORDED.lines().collect::<Vec<_>>());
}

#[test]
fn a_batch_goes_to_the_eu_with_the_key_and_every_event_in_order() {
    let all: Vec<Event> = EVENTS.lines().flat_map(events).collect();
    let request = posthog().request(&all);

    assert_eq!(request.url, URL);
    assert_eq!(URL, "https://eu.i.posthog.com/batch/");
    assert_eq!(
        request.headers,
        [("content-type".to_owned(), "application/json".to_owned())]
    );
    let body: Value = serde_json::from_str(&request.body).unwrap();
    assert_eq!(body.as_object().unwrap().len(), 2, "the key and the batch");
    assert_eq!(body["api_key"], KEY);
    let batch: Vec<Value> = sent().into_iter().map(|(one, _)| one.into()).collect();
    assert_eq!(body["batch"], Value::from(batch));
}

#[test]
fn every_event_asks_for_no_person_profile_and_no_location_lookup() {
    for (one, _) in sent() {
        assert_eq!(one["properties"]["$process_person_profile"], json!(false));
        assert_eq!(one["properties"]["$geoip_disable"], json!(true));
    }
}

/// What is sent is the event as it is approved (`only_approved_fields_leave`), under PostHog's names,
/// and its two switches: nothing is added and nothing is lost.
#[test]
fn an_event_is_all_of_the_approved_one_and_nothing_more() {
    for (mut one, mut made_from) in sent() {
        let Some(Value::Object(mut properties)) = one.remove("properties") else {
            panic!("no properties");
        };
        properties.remove("$process_person_profile");
        properties.remove("$geoip_disable");

        assert_eq!(one.remove("event"), made_from.remove("event"));
        assert_eq!(one.remove("distinct_id"), made_from.remove("id"));
        assert_eq!(one.remove("uuid"), made_from.remove("event_id"));
        let midnight = format!("{}T00:00:00Z", made_from["day"].as_str().unwrap());
        assert_eq!(one.remove("timestamp"), Some(midnight.into()));
        assert!(one.is_empty(), "{one:?}");
        assert_eq!(properties, made_from);
    }
}

/// Keeps what it is handed, and answers the first request with nothing.
#[derive(Default)]
struct FirstUnanswered(std::cell::RefCell<Vec<Request>>);

impl Carrier for FirstUnanswered {
    fn carry(&self, request: &Request) -> Carried {
        self.0.borrow_mut().push(request.clone());
        match self.0.borrow().len() {
            1 => Carried::NoAnswer,
            _ => Carried::Answered(200),
        }
    }
}

#[test]
fn an_event_that_had_no_answer_is_sent_again_as_the_same_bytes() {
    let rig = Rig::new();
    let mut host = rig.host();
    host.build.as_mut().unwrap().recipient = Arc::new(posthog());
    let device = UsageData::at(rig.dir(), host);
    device.say_yes(&[], at(YES)).unwrap();
    assert!(device.record(ANSWERED, at(CHAT)).unwrap());

    let carrier = FirstUnanswered::default();
    let mut now: Timestamp = at(CHAT);
    while now < at(CHAT) + days(4) {
        device.send_due(&carrier, now).unwrap();
        now += purlis_usage_data::LOOK_EVERY;
    }

    let sent = carrier.0.into_inner();
    assert_eq!(sent.len(), 2, "sent, and sent once more on another day");
    assert_eq!(sent[0], sent[1]);
}

#[test]
fn only_a_key_that_can_send_and_not_read_makes_a_recipient() {
    for other in [
        "",
        "phc_",
        // A personal key and a project's secret one: each can read.
        "phx_MADE_UP_FOR_A_TEST",
        "phs_MADE_UP_FOR_A_TEST",
        " phc_MADE_UP_FOR_A_TEST",
        "phc_MADE_UP_FOR_A_TEST\n",
        "phc_MADE_UP\",\"more\":\"",
    ] {
        assert!(PostHog::with_key(other).is_none(), "{other:?}");
    }
}

#[test]
fn a_yes_is_to_the_company_and_the_service_the_question_names() {
    assert_eq!(posthog().terms(), TERMS);
    assert_eq!(TERMS.company, "EasyDMARC, Inc.");
    assert_eq!(TERMS.recipient, "PostHog in the EU");
}

/// The service can be replaced without a change to what records or counts a fact.
#[test]
fn nothing_else_in_this_crate_names_the_service() {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut read = 0;
    for entry in std::fs::read_dir(src).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap().to_owned();
        if name == "posthog.rs" {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap().to_lowercase();
        let text = text.replace("pub mod posthog;", "");
        assert!(!text.contains("posthog"), "{name} names it");
        read += 1;
    }
    assert!(read >= 5, "{read} files read");
}
