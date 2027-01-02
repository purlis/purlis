// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The phone's own Usage data (#10713, #10714): with a key no service ever made, and a carrier that
//! reaches nothing.

use std::sync::atomic::{AtomicU32, Ordering};

use serde_json::{Value, json};

use super::*;

const MADE_UP: &str = "phc_MADE_UP_FOR_A_TEST";

/// A folder of a test's own, gone with it.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static MADE: AtomicU32 = AtomicU32::new(0);
        let made = MADE.fetch_add(1, Ordering::SeqCst);
        let name = format!("purlis-phone-usage-data-{}-{made}", std::process::id());
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }

    /// The app, opened on what this folder holds, in a build that can send.
    fn opened(&self) -> PhoneUsageData {
        let build = made_with(Some(MADE_UP), true, "0.5.2", Some(26));
        assert!(build.is_some());
        PhoneUsageData::with(self.0.clone(), build)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A carrier that keeps what it was handed and answers `answer`.
struct Kept {
    answer: Option<u16>,
    carried: Mutex<Vec<UsageRequest>>,
}

impl Kept {
    fn answering(answer: Option<u16>) -> Arc<Self> {
        Arc::new(Self {
            answer,
            carried: Mutex::default(),
        })
    }

    fn carried(&self) -> Vec<UsageRequest> {
        self.carried.lock().unwrap().clone()
    }
}

impl UsageCarrier for Kept {
    fn carry(&self, request: UsageRequest) -> Option<u16> {
        self.carried.lock().unwrap().push(request);
        self.answer
    }
}

fn at(said: &str) -> Timestamp {
    said.parse().unwrap()
}

fn standing(data: &PhoneUsageData, now: &str) -> Value {
    serde_json::from_str(&data.standing_at(at(now)).unwrap()).unwrap()
}

fn answered(data: &PhoneUsageData, yes: bool, now: &str) -> Value {
    serde_json::from_str(&data.answer_at(yes, at(now)).unwrap()).unwrap()
}

fn sends(data: &PhoneUsageData, carrier: &Arc<Kept>, now: &str) -> Option<Outcome> {
    data.send_due_at(&BySwift(carrier.clone()), at(now))
        .unwrap()
}

fn a_chat() -> Did {
    Did::UsedAChat {
        chat: "c1".into(),
        agent: Some("Claude Code".into()),
        is_a_task: false,
    }
}

const FIRST_DAY: &str = "2027-01-04T10:00:00Z";
const DAYS_LATER: &str = "2027-01-06T12:00:00Z";

/// Says yes and uses a chat on [`FIRST_DAY`], and opens the app on the next: that day is over, and
/// its summary waits for a time drawn within a day of then.
fn used_for_a_day(data: &PhoneUsageData) {
    answered(data, true, FIRST_DAY);
    data.told_at(a_chat(), at("2027-01-04T10:05:00Z"));
    let carrier = Kept::answering(Some(200));
    assert_eq!(sends(data, &carrier, "2027-01-05T09:00:00Z"), None);
}

#[test]
fn it_asks_once_and_a_no_is_kept_when_the_app_opens_again() {
    let folder = Folder::new();
    let data = folder.opened();
    assert_eq!(standing(&data, FIRST_DAY)["question"]["asks"], true);

    let deleted = answered(&data, false, FIRST_DAY);

    assert_eq!(deleted, json!({ "ids": [], "sent_list_left": null }));
    let after = standing(&folder.opened(), DAYS_LATER);
    assert_eq!(after["sends"], "said_no");
    assert_eq!(after["question"]["asks"], false);
    assert_eq!(after["id"], Value::Null);
}

#[test]
fn nothing_is_kept_or_sent_before_a_yes_or_after_a_no() {
    let folder = Folder::new();
    let data = folder.opened();
    let carrier = Kept::answering(Some(200));
    data.told_at(a_chat(), at(FIRST_DAY));
    assert_eq!(sends(&data, &carrier, DAYS_LATER), None);
    assert_eq!(standing(&data, DAYS_LATER)["waiting"], Value::Null);

    answered(&data, false, DAYS_LATER);
    data.told_at(a_chat(), at(DAYS_LATER));

    assert_eq!(sends(&data, &carrier, "2027-01-09T12:00:00Z"), None);
    assert_eq!(standing(&data, DAYS_LATER)["waiting"], Value::Null);
    assert!(carrier.carried().is_empty());
}

#[test]
fn a_send_leaves_as_the_bytes_shown_and_says_it_comes_from_a_phone() {
    let folder = Folder::new();
    used_for_a_day(&folder.opened());
    let carrier = Kept::answering(Some(200));
    // The day after, the app is opened: what came due while it was closed is sent at once.
    let data = folder.opened();
    let waiting = standing(&data, "2027-01-06T11:59:30Z")["waiting"].clone();

    assert_eq!(sends(&data, &carrier, DAYS_LATER), Some(Outcome::Taken));

    let carried = carrier.carried();
    let [request] = &carried[..] else {
        panic!("one request");
    };
    assert_eq!(request.url, "https://eu.i.posthog.com/batch/");
    assert_eq!(Some(request.body.as_str()), waiting.as_str());
    let body: Value = serde_json::from_str(&request.body).unwrap();
    let [event] = &body["batch"].as_array().unwrap()[..] else {
        panic!("one day's summary, and no first time of anything");
    };
    assert_eq!(event["event"], "daily_summary");
    let said = &event["properties"];
    assert_eq!(said["device"], "phone");
    assert_eq!(said["os"], "ios");
    assert_eq!(said["claude_code"], true);
    assert_eq!(said["chats"], "1");
    for unseen in ["tasks", "browser", "skills", "remote_runners", "phone"] {
        assert_eq!(said.get(unseen), None, "a phone does not see {unseen}");
    }
    let sent = &standing(&data, DAYS_LATER)["sent"][0];
    assert_eq!(sent["bytes"], request.body);
    assert_eq!(sent["outcome"], "taken");
    assert_eq!(sent["at"], DAYS_LATER);
    assert_eq!(sends(&data, &carrier, "2027-01-06T12:10:00Z"), None);
}

#[test]
fn a_send_with_no_answer_is_listed_as_one() {
    let folder = Folder::new();
    used_for_a_day(&folder.opened());
    let data = folder.opened();
    let carrier = Kept::answering(None);
    assert_eq!(sends(&data, &carrier, DAYS_LATER), Some(Outcome::NoAnswer));
    assert_eq!(
        standing(&data, DAYS_LATER)["sent"][0]["outcome"],
        "no_answer"
    );
}

#[test]
fn turning_it_off_deletes_everything_and_tells_the_ids_once() {
    let folder = Folder::new();
    used_for_a_day(&folder.opened());
    let data = folder.opened();
    let carrier = Kept::answering(Some(200));
    assert_eq!(sends(&data, &carrier, DAYS_LATER), Some(Outcome::Taken));
    data.told_at(a_chat(), at("2027-01-06T13:00:00Z"));
    let id = standing(&data, DAYS_LATER)["id"].clone();
    assert!(id.is_string());

    let deleted = answered(&data, false, "2027-01-08T12:00:00Z");

    assert_eq!(deleted, json!({ "ids": [id], "sent_list_left": null }));
    let after = standing(&data, "2027-01-08T12:00:00Z");
    assert_eq!(after["id"], Value::Null);
    assert_eq!(after["waiting"], Value::Null);
    assert_eq!(after["sent"], json!([]));
    let again = answered(&data, false, "2027-01-08T12:01:00Z");
    assert_eq!(again["ids"], json!([]), "they are kept nowhere");
}

#[test]
fn two_devices_answer_for_themselves_and_share_no_id() {
    let (one, other) = (Folder::new(), Folder::new());
    answered(&one.opened(), true, FIRST_DAY);
    assert_eq!(
        standing(&other.opened(), FIRST_DAY)["sends"],
        "not_answered"
    );
    answered(&other.opened(), true, FIRST_DAY);
    let id = |folder: &Folder| standing(&folder.opened(), FIRST_DAY)["id"].clone();
    assert!(id(&one).is_string());
    assert_ne!(id(&one), id(&other));
}

#[test]
fn the_sample_holds_only_what_a_phone_says_and_no_id_of_this_phones() {
    let folder = Folder::new();
    let data = folder.opened();
    let question = standing(&data, FIRST_DAY)["question"].clone();
    assert_eq!(question["terms"]["company"], "EasyDMARC, Inc.");
    let sample: Value = serde_json::from_str(question["sample"].as_str().unwrap()).unwrap();
    let events = sample["batch"].as_array().unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0]["event"], "daily_summary");
    assert_eq!(events[0]["properties"]["device"], "phone");
    answered(&data, true, FIRST_DAY);
    assert_ne!(events[0]["distinct_id"], standing(&data, FIRST_DAY)["id"]);
}

#[test]
fn a_build_with_no_key_or_that_is_no_release_does_not_ask_keeps_no_yes_and_cannot_send() {
    for build in [
        made_with(None, true, "0.5.2", Some(26)),
        made_with(Some(""), true, "0.5.2", Some(26)),
        made_with(Some(MADE_UP), false, "0.5.2", Some(26)),
    ] {
        let folder = Folder::new();
        let data = PhoneUsageData::with(folder.0.clone(), build);
        assert_eq!(standing(&data, FIRST_DAY)["question"], Value::Null);
        assert_eq!(standing(&data, FIRST_DAY)["sends"], "no_recipient");
        assert!(data.answer_at(true, at(FIRST_DAY)).is_err());
        data.told_at(a_chat(), at(FIRST_DAY));
        let carrier = Kept::answering(Some(200));
        assert_eq!(sends(&data, &carrier, DAYS_LATER), None);
        assert!(carrier.carried().is_empty());
    }
}

#[test]
fn a_library_built_for_a_test_has_nobody_to_send_to() {
    let folder = Folder::new();
    let path = folder.0.to_str().unwrap().to_owned();
    let data = PhoneUsageData::new(path, "0.5.2".into(), Some(26), true);
    assert_eq!(standing(&data, FIRST_DAY)["question"], Value::Null);
    assert!(data.answer(true).is_err());
}

#[test]
fn a_task_is_no_chat_and_an_agent_purlis_does_not_ship_is_not_named() {
    let given = Did::UsedAChat {
        chat: "c1".into(),
        agent: Some("My own agent".into()),
        is_a_task: true,
    };
    assert_eq!(
        facts(&given),
        [Fact::PersonActed, Fact::Used(Used::Agent(Agent::Other))]
    );
}

#[test]
fn a_way_of_getting_stuck_that_is_on_no_list_is_dropped() {
    assert_eq!(
        stuck_on("start_chat", "left_unfinished"),
        Some(Fact::Stuck(Screen::StartChat, Stuck::LeftUnfinished))
    );
    assert_eq!(stuck_on("my_screen", "left_unfinished"), None);
    assert_eq!(stuck_on("start_chat", "typed a secret"), None);
}
