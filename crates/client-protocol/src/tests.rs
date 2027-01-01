// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use p256::ecdsa::signature::Signer as _;
use p256::ecdsa::{Signature, SigningKey};
use serde_json::json;

use super::*;
use crate::signed::PhoneKey;

const RECORDED: &str = include_str!("../tests/fixtures/client-protocol.jsonl");
const HOME: &str = "01J9HME0000000000000000000";

fn key(seed: u8) -> SigningKey {
    SigningKey::from_slice(&[seed; 32]).expect("a key")
}

fn public(key: &SigningKey) -> PhoneKey {
    PhoneKey::read(key.verifying_key().to_sec1_point(false).as_bytes()).expect("a point")
}

fn act(doing: Doing) -> Act {
    Act {
        action: "01JB2Z3V5K7M9P1R3T5W7Y9A1F".into(),
        store: "01JB2Z3V5K7M9P1R3T5W7Y9A1D".into(),
        device: "01JB2Z3V5K7M9P1R3T5W7Y9A2A".into(),
        seen_at: 1_797_500_001,
        doing,
        signature: None,
    }
}

fn an_answer() -> Doing {
    Doing::Answer {
        project: "01J9PRJCT00000000000000000".into(),
        chat: 3,
        ask: "A".into(),
        digest: "D".into(),
        answer: "allow".into(),
    }
}

fn every_doing() -> Vec<Doing> {
    let word = || "w".to_owned();
    vec![
        an_answer(),
        Doing::Reply {
            project: word(),
            chat: 3,
            ask: word(),
            digest: word(),
            words: word(),
        },
        Doing::Send {
            chat: word(),
            run: word(),
            last_turn: word(),
            words: word(),
        },
        Doing::Stop {
            chat: word(),
            run: word(),
        },
        Doing::StartAgain {
            chat: word(),
            run: word(),
        },
        Doing::Start {
            project: word(),
            workspace: word(),
            persona: word(),
        },
        Doing::StartChat {
            project: word(),
            words: word(),
        },
        Doing::Mark {
            project: word(),
            item: word(),
            digest: word(),
            mark: Mark::Seen {},
        },
        Doing::Mark {
            project: word(),
            item: word(),
            digest: word(),
            mark: Mark::Snoozed { until: 9 },
        },
        Doing::RemoveThisPhone {},
        Doing::UseApprovalKey {
            key: word(),
            unlock: Unlock::Face,
            proof: word(),
        },
        Doing::UseApprovalKey {
            key: word(),
            unlock: Unlock::Touch,
            proof: word(),
        },
        Doing::ApprovalKeyGone { key: word() },
    ]
}

/// Every frame 1.0 promised reads back as it was recorded, and each kind of frame, action,
/// change and outcome is recorded.
#[test]
fn the_client_protocol_keeps_every_frame_it_promised() {
    let mut said = String::new();
    for line in RECORDED.lines() {
        let value: serde_json::Value = serde_json::from_str(line).expect("JSON");
        let from_client = [
            "follow",
            "act",
            "read",
            "watch",
            "unwatch",
            "follow_chat",
            "unfollow_chat",
        ]
        .iter()
        .any(|word| value.get(word).is_some());
        let back = if from_client {
            let frame: FromClient = serde_json::from_value(value.clone()).expect(line);
            if let FromClient::Act { act, .. } = &frame {
                let read = read_act(act.clone()).expect(line);
                assert_eq!(&serde_json::to_value(read).unwrap(), act, "{line}");
            }
            serde_json::to_value(frame).unwrap()
        } else {
            let frame: FromHome = serde_json::from_value(value.clone()).expect(line);
            serde_json::to_value(frame).unwrap()
        };
        assert_eq!(back, value, "{line}");
        said.push_str(line);
    }
    for doing in every_doing() {
        assert!(
            said.contains(&format!("\"doing\":{{\"{}\"", doing.kind())),
            "no recorded {}",
            doing.kind()
        );
    }
    for word in [
        "snapshot",
        "chat",
        "chat_gone",
        "ask",
        "ask_gone",
        "nothing",
        "done",
        "kept_for_the_retry",
        "answered_elsewhere",
        "changed",
        "gone",
        "too_old",
        "refused",
        "not_known",
        "finished",
        "finished_gone",
        "marks",
        "read",
        "read_answer",
        "shown",
        "report",
        "changes",
        "open_on_your_computer",
        "too_large",
        "projects",
        "conversation",
        "sent",
        "asked",
        "ran",
        "answered",
        "task",
        "withheld",
        "before",
        "after",
        "watch",
        "unwatch",
        "screen",
        "history",
        "approves",
        "no_approval_key",
        "old_key",
        "approval_key",
    ] {
        assert!(
            said.contains(&format!("{{\"{word}\":")),
            "no recorded {word}"
        );
    }
}

#[test]
fn the_client_protocols_phone_grants_refuse_an_unknown_kind_or_field() {
    let good = serde_json::to_value(act(an_answer())).unwrap();
    read_act(good.clone()).expect("one it knows every field of is read");

    let mut beside = good.clone();
    beside["only_if"] = "quiet".into();
    let mut within = good.clone();
    within["doing"]["answer"]["for_ever"] = true.into();
    let mut a_kind = good;
    a_kind["doing"] = json!({"write_terminal": {"chat": "C", "bytes": "bHM="}});

    for said in [beside, within, a_kind] {
        assert!(read_act(said.clone()).is_err(), "{said}");
    }
}

#[test]
fn only_what_gives_power_needs_the_unlock() {
    for doing in every_doing() {
        let needs = !matches!(
            doing,
            Doing::Stop { .. } | Doing::Mark { .. } | Doing::ApprovalKeyGone { .. }
        );
        assert_eq!(doing.needs_the_unlock(true), needs, "{}", doing.kind());
    }
    assert!(!an_answer().needs_the_unlock(false), "a deny needs none");
}

#[test]
fn a_changed_field_or_time_under_an_old_signature_is_refused() {
    let mine = key(7);
    let signature: Signature = mine.sign(&signed::bytes(HOME, &act(an_answer())));
    let der = signature.to_der();
    let public = public(&mine);
    assert!(public.signed(&signed::bytes(HOME, &act(an_answer())), der.as_bytes()));

    let changed = |change: &dyn Fn(&mut Act)| {
        let mut act = act(an_answer());
        change(&mut act);
        signed::bytes(HOME, &act)
    };
    for bytes in [
        changed(&|act| act.seen_at += 1),
        changed(&|act| act.action = "01JB2Z3V5K7M9P1R3T5W7Y9A1G".into()),
        changed(&|act| act.device = "01JB2Z3V5K7M9P1R3T5W7Y9A2B".into()),
        changed(&|act| {
            if let Doing::Answer { digest, .. } = &mut act.doing {
                *digest = "E".into();
            }
        }),
        changed(&|act| {
            if let Doing::Answer { answer, .. } = &mut act.doing {
                *answer = "deny".into();
            }
        }),
    ] {
        assert!(!public.signed(&bytes, der.as_bytes()));
    }
}

#[test]
fn a_signature_for_another_home_or_store_is_refused() {
    let mine = key(7);
    let signature: Signature = mine.sign(&signed::bytes(HOME, &act(an_answer())));
    let der = signature.to_der();
    let mut another_store = act(an_answer());
    another_store.store = "01JB2Z3V5K7M9P1R3T5W7Y9A1Z".into();

    for bytes in [
        signed::bytes("01J9HME0000000000000000001", &act(an_answer())),
        signed::bytes(HOME, &another_store),
    ] {
        assert!(!public(&mine).signed(&bytes, der.as_bytes()));
    }
    assert!(!public(&key(8)).signed(&signed::bytes(HOME, &act(an_answer())), der.as_bytes()));
}

#[test]
fn no_two_actions_give_the_same_bytes_to_sign() {
    let mut all: Vec<Vec<u8>> = every_doing()
        .into_iter()
        .map(|doing| signed::bytes(HOME, &act(doing)))
        .collect();
    // Words that move from one field to the next.
    for (chat, run) in [("ab", "c"), ("a", "bc")] {
        all.push(signed::bytes(
            HOME,
            &act(Doing::Stop {
                chat: chat.into(),
                run: run.into(),
            }),
        ));
    }
    let hash = [1u8; 32];
    all.extend([
        signed::link_bytes(&hash),
        signed::pairing_device_bytes(&hash),
        signed::pairing_signing_bytes(&hash),
        signed::replaces_bytes(&hash, "w"),
        signed::approval_key_bytes(HOME, "w", "w", &public(&key(7))),
        signed::approval_key_bytes(HOME, "w", "w", &public(&key(8))),
        signed::approval_key_bytes(HOME, "w", "x", &public(&key(7))),
    ]);
    let count = all.len();
    all.sort();
    all.dedup();
    assert_eq!(all.len(), count);
}

#[test]
fn a_key_is_written_one_way_however_it_came() {
    let mine = key(7);
    let whole = mine.verifying_key().to_sec1_point(false);
    let short = mine.verifying_key().to_sec1_point(true);

    assert_eq!(
        PhoneKey::read(whole.as_bytes()).unwrap().written(),
        PhoneKey::read(short.as_bytes()).unwrap().written()
    );
    assert!(PhoneKey::read(&[4; 65]).is_none(), "not a point");
}

#[test]
fn a_client_before_1_3_is_sent_no_seen_or_snoozed_marks() {
    let ask = || AskNamed {
        project: "01J9PRJCT00000000000000000".into(),
        ask: "01J9ASK0000000000000000001".into(),
    };
    let marks = Marks {
        away: Some(Away { since: 5 }),
        snoozed: vec![Snoozed {
            project: ask().project,
            ask: ask().ask,
            until: None,
        }],
        seen: vec![ask()],
        ..Marks::default()
    };

    let at_1_2 = marks.clone().known_at(2);
    let at_1_3 = marks.clone().known_at(3);

    assert_eq!(
        at_1_2,
        Marks {
            away: Some(Away { since: 5 }),
            ..Marks::default()
        }
    );
    assert_eq!(at_1_3, marks);
}

/// The recorded 1.4 frame of `kind` (`snapshot` or a change's `moved` word), read.
fn recorded_1_4(kind: &str) -> FromHome {
    RECORDED
        .lines()
        .map(|line| serde_json::from_str::<serde_json::Value>(line).expect("JSON"))
        .filter(|value| match kind {
            "snapshot" => value["snapshot"]["home_name"].is_string(),
            moved => {
                value["change"]["revision"].as_u64() > Some(15)
                    && value["change"]["moved"].get(moved).is_some()
            }
        })
        .map(|value| serde_json::from_value(value).expect("a frame"))
        .next()
        .unwrap_or_else(|| panic!("no recorded 1.4 {kind}"))
}

fn snapshot_of(frame: FromHome) -> Snapshot {
    let FromHome::Snapshot(snapshot) = frame else {
        panic!("not a snapshot: {frame:?}");
    };
    *snapshot
}

/// Each field 1.4 added is recorded, so one added later without a recording fails here.
#[test]
fn every_field_1_4_added_is_recorded() {
    let snapshot = snapshot_of(recorded_1_4("snapshot"));
    assert!(snapshot.home_name.is_some(), "no recorded home_name");
    assert!(!snapshot.projects.is_empty(), "no recorded project");
    assert!(
        snapshot.asks.iter().any(|ask| ask.ask_chat.is_some()),
        "no recorded ask_chat"
    );
    let task = snapshot
        .chats
        .iter()
        .find(|chat| chat.parent.is_some())
        .expect("a recorded task");
    let ChatShown {
        workspace,
        workspace_name,
        parent,
        kind,
        chat_state,
        last,
        line,
        persona,
        harness,
        branch,
        changed,
        ..
    } = task;
    for (field, recorded) in [
        ("workspace", workspace.is_some()),
        ("workspace_name", workspace_name.is_some()),
        ("parent", parent.is_some()),
        ("kind", kind.is_some()),
        ("chat_state", chat_state.is_some()),
        ("last", last.is_some()),
        ("line", line.is_some()),
        ("persona", persona.is_some()),
        ("harness", harness.is_some()),
        ("branch", branch.is_some()),
        ("changed", changed.is_some()),
    ] {
        assert!(recorded, "no recorded {field}");
    }
    assert_eq!(
        task.parent.as_deref(),
        Some(snapshot.chats[0].chat.as_str())
    );
}

/// A frame of 1.3 has none of 1.4's fields, and still reads.
#[test]
fn a_frame_of_1_3_reads_with_none_of_what_1_4_added() {
    let line = RECORDED
        .lines()
        .find(|line| line.starts_with("{\"snapshot\""))
        .expect("the first recorded snapshot");
    let snapshot = snapshot_of(serde_json::from_str(line).expect(line));
    assert_eq!(snapshot.home_name, None);
    assert!(snapshot.projects.is_empty());
    assert_eq!(snapshot.chats[0].clone().known_at(3), snapshot.chats[0]);
    assert_eq!(snapshot.asks[0].ask_chat, None);
}

/// A phone of 1.3 is sent a 1.4 home's frames as 1.3 has them: none of what 1.4 added, and no
/// change of the projects, so it is sent nothing it has no rule to show.
#[test]
fn a_client_before_1_4_is_sent_nothing_1_4_added() {
    let words = |frame: &FromHome| serde_json::to_string(frame).unwrap();
    let added = [
        "\"workspace\"",
        "\"workspace_name\"",
        "\"parent\"",
        "\"kind\"",
        "\"chat_state\"",
        "\"last\"",
        "\"line\"",
        "\"persona\"",
        "\"harness\"",
        "\"branch\"",
        "\"changed\"",
        "\"ask_chat\"",
        "\"projects\"",
        "\"home_name\"",
    ];
    for kind in ["snapshot", "chat", "ask"] {
        let frame = recorded_1_4(kind);
        let at_1_4 = frame.clone().known_at(4).expect("a 1.4 phone knows it");
        assert_eq!(at_1_4, frame, "a 1.4 phone is sent it whole");
        let at_1_3 = words(&frame.known_at(3).expect("a 1.3 phone knows it"));
        for field in added {
            assert!(
                !at_1_3.contains(field),
                "{kind} sent {field} to 1.3: {at_1_3}"
            );
        }
    }
    let projects = recorded_1_4("projects");
    assert_eq!(projects.clone().known_at(3), None, "1.3 knows no projects");
    assert_eq!(projects.clone().known_at(4), Some(projects));
}

/// What 1.3 had is kept whole for a phone of 1.3: only what 1.4 added goes.
#[test]
fn a_client_before_1_4_keeps_all_1_3_had() {
    let snapshot = snapshot_of(recorded_1_4("snapshot"));
    let frame = FromHome::Snapshot(Box::new(snapshot.clone()));
    let at_1_3 = snapshot_of(frame.known_at(3).expect("a 1.3 phone knows it"));
    let task = &snapshot.chats[1];
    let shown = &at_1_3.chats[1];
    assert_eq!(
        (
            &shown.chat,
            &shown.run,
            &shown.name,
            &shown.project_name,
            &shown.turn
        ),
        (
            &task.chat,
            &task.run,
            &task.name,
            &task.project_name,
            &task.turn
        )
    );
    assert_eq!(at_1_3.asks[0].says, snapshot.asks[0].says);
    assert_eq!(at_1_3.revision, snapshot.revision);
}

/// An ask a changed outcome carries is cut to what the phone's version has.
#[test]
fn an_ask_in_an_outcome_is_sent_as_the_phones_version_has_it() {
    let snapshot = snapshot_of(recorded_1_4("snapshot"));
    let acted = |ask: AskShown| FromHome::Acted {
        id: 4,
        acted: Box::new(Acted::from(Outcome::Changed {
            ask: Some(Box::new(ask)),
        })),
    };
    let ask = snapshot.asks[0].clone();
    let at_1_3 = acted(ask.clone()).known_at(3);
    let without = AskShown {
        ask_chat: None,
        ..ask.clone()
    };
    assert_eq!(at_1_3, Some(acted(without)));
    assert_eq!(acted(ask.clone()).known_at(4), Some(acted(ask)));
}

/// The recorded page of a conversation, as JSON.
fn a_recorded_page() -> serde_json::Value {
    RECORDED
        .lines()
        .map(|line| serde_json::from_str::<serde_json::Value>(line).expect("JSON"))
        .find(|value| value["read_answer"]["read"]["shown"]["conversation"]["earlier"].is_u64())
        .expect("a recorded page")
}

/// A client leaves out an entry of a kind, or with a word, that a later home made up, and reads
/// the rest.
#[test]
fn an_entry_of_a_kind_a_client_does_not_know_is_left_out_and_the_rest_still_reads() {
    let known: FromHome = serde_json::from_value(a_recorded_page()).expect("a page");
    let mut later = a_recorded_page();
    let entries = later["read_answer"]["read"]["shown"]["conversation"]["entries"]
        .as_array_mut()
        .expect("entries");
    entries.insert(
        1,
        json!({"id": 5, "at": 6, "kind": {"thought": {"text": "Hm."}}}),
    );
    entries.push(
        json!({"id": 99, "at": 6, "kind": {"sent": {"text": "Hi", "by": "phone",
        "state": "read_aloud"}}}),
    );
    entries[0]["read_aloud"] = true.into();

    let read: FromHome = serde_json::from_value(later).expect("the page still reads");

    assert_eq!(read, known);
}

/// That a chat is from before is one more field: a home of 1.10 says nothing of it, and an answer that
/// says nothing of it is written as one was before 1.11.
#[test]
fn what_is_on_the_computer_for_another_reason_is_written_as_it_was() {
    let bare = json!({"open_on_your_computer": {}});
    let read = Reading::OpenOnYourComputer {
        from_before: false,
        waits: false,
    };
    let screen = ScreenShown::OpenOnYourComputer {
        from_before: false,
        waits: false,
    };

    assert_eq!(serde_json::to_value(&read).unwrap(), bare);
    assert_eq!(serde_json::to_value(&screen).unwrap(), bare);
    assert_eq!(
        serde_json::from_value::<Reading>(bare.clone()).unwrap(),
        read
    );
    assert_eq!(serde_json::from_value::<ScreenShown>(bare).unwrap(), screen);
}

/// #10619: that it may be shown soon is one more field too, which an older client reads past.
#[test]
fn what_is_not_sent_says_that_it_waits_only_where_it_does() {
    let read = |waits| Reading::OpenOnYourComputer {
        from_before: false,
        waits,
    };
    let screen = |waits| ScreenShown::OpenOnYourComputer {
        from_before: false,
        waits,
    };
    for (waits, says) in [(false, json!({})), (true, json!({"waits": true}))] {
        let expected = json!({"open_on_your_computer": says});
        let batch = Followed::OpenOnYourComputer { waits };
        assert_eq!(serde_json::to_value(read(waits)).unwrap(), expected);
        assert_eq!(serde_json::to_value(screen(waits)).unwrap(), expected);
        assert_eq!(serde_json::to_value(&batch).unwrap(), expected);
        assert_eq!(serde_json::from_value::<Followed>(expected).unwrap(), batch);
    }
}

/// A page is sent to a client of 1.5 whole, and nothing of it to one before.
#[test]
fn a_client_before_1_5_is_sent_nothing_of_a_conversation() {
    let page: FromHome = serde_json::from_value(a_recorded_page()).expect("a page");

    let at_1_4 = page.clone().known_at(4);

    assert_eq!(
        at_1_4,
        Some(FromHome::ReadAnswer {
            id: 13,
            read: Box::new(Reading::OpenOnYourComputer {
                from_before: false,
                waits: false
            }),
        })
    );
    assert_eq!(page.clone().known_at(5), Some(page));
}

/// A read before 1.5 names no page, and is written as it was.
#[test]
fn a_read_of_1_4_is_written_as_it_was() {
    let read = ReadOf {
        chat: "C".into(),
        run: "R".into(),
        what: Reads::Report,
        page: None,
    };
    assert_eq!(
        serde_json::to_value(read).unwrap(),
        json!({"chat": "C", "run": "R", "what": "report"})
    );
}

/// A screen and its history are sent to a client of 1.6 whole, and nothing of them to one before.
#[test]
fn a_client_before_1_6_is_sent_nothing_of_a_screen() {
    let recorded = |has: &str| -> FromHome {
        let line = RECORDED
            .lines()
            .find(|line| line.contains(has))
            .unwrap_or_else(|| panic!("no recorded {has}"));
        serde_json::from_str(line).expect(line)
    };
    let screen = recorded("{\"screen\":{\"id\"");
    let history = recorded("{\"shown\":{\"history\"");

    assert_eq!(screen.clone().known_at(5), None);
    assert_eq!(
        history.clone().known_at(5),
        Some(FromHome::ReadAnswer {
            id: 17,
            read: Box::new(Reading::OpenOnYourComputer {
                from_before: false,
                waits: false
            }),
        })
    );
    assert_eq!(screen.clone().known_at(6), Some(screen));
    assert_eq!(history.clone().known_at(6), Some(history));
}

/// The project that takes a start and the chat an action started are sent to a client of 1.7 whole,
/// and to one before without what says so.
#[test]
fn a_client_before_1_7_is_sent_nothing_of_a_start() {
    let recorded = |has: &str| -> FromHome {
        let line = RECORDED
            .lines()
            .find(|line| line.starts_with("{\"change\"") && line.contains(has))
            .unwrap_or_else(|| panic!("no recorded {has}"));
        serde_json::from_str(line).expect(line)
    };
    for (field, kept) in [("\"starts\"", "\"purlis\""), ("\"action\"", "\"running\"")] {
        let frame = recorded(field);
        assert_eq!(frame.clone().known_at(7), Some(frame.clone()));
        let at_1_6 = frame.known_at(6).expect("a 1.6 phone knows its kind");
        let at_1_6 = serde_json::to_string(&at_1_6).unwrap();
        assert!(!at_1_6.contains(field), "{at_1_6}");
        assert!(at_1_6.contains(kept), "{at_1_6}");
    }
}

/// A client before 1.8 is sent no batch of a conversation, no word that an action is kept and none
/// that conversations are to be forgotten, and a page of one as 1.5 had it.
#[test]
fn a_client_before_1_8_is_sent_nothing_of_a_follow() {
    let recorded = |has: &str| -> Vec<FromHome> {
        let frames: Vec<FromHome> = RECORDED
            .lines()
            .filter(|line| line.contains(has))
            .map(|line| serde_json::from_str(line).expect(line))
            .collect();
        assert!(!frames.is_empty(), "no recorded {has}");
        frames
    };
    let new = [
        "{\"conversation\":{\"id\"",
        "{\"taken\"",
        "forget_conversations",
    ];
    for frame in new.iter().flat_map(|has| recorded(has)) {
        assert_eq!(frame.clone().known_at(7), None, "{frame:?}");
        assert_eq!(frame.clone().known_at(8), Some(frame));
    }
    for page in recorded("\"from_start\":true,\"cursor\"") {
        assert_eq!(page.clone().known_at(8), Some(page.clone()));
        let at_1_7 = serde_json::to_string(&page.known_at(7).expect("a page")).unwrap();
        assert!(at_1_7.contains("The test passes now."), "{at_1_7}");
        for added in ["\"cursor\"", "\"at_ms\""] {
            assert!(!at_1_7.contains(added), "{at_1_7}");
        }
    }
    let sent = EntryShown {
        id: 4,
        at: 1,
        turn: None,
        kind: EntryKind::Sent {
            text: "Go on.".into(),
            by: SentBy::Phone,
            act: None,
            state: Delivery::Waiting,
            action: Some("01J9ZQ5C000000000000000003".into()),
        },
        at_ms: Some(1000),
    };
    assert_eq!(sent.clone().known_at(8), sent);
    let at_1_7 = serde_json::to_value(sent.known_at(7)).unwrap();
    assert_eq!(
        at_1_7,
        json!({"id": 4, "at": 1, "kind": {"sent": {
            "text": "Go on.", "by": "phone", "state": "waiting"
        }}})
    );
}

/// A client before 1.10 is sent nothing of approval keys, and is refused in the words it knows.
#[test]
fn a_client_before_1_10_is_sent_nothing_of_approval_keys() {
    let recorded = |has: &str| -> FromHome {
        let line = RECORDED
            .lines()
            .find(|line| line.contains(has))
            .unwrap_or_else(|| panic!("no recorded {has}"));
        serde_json::from_str(line).expect(line)
    };
    let change = recorded("\"moved\":{\"approves\"");
    assert_eq!(change.clone().known_at(9), None);
    assert_eq!(change.clone().known_at(10), Some(change));

    let snapshot = recorded("\"asks\":[],\"approves\":{\"with\":{\"old_key\"");
    assert_eq!(snapshot.clone().known_at(10), Some(snapshot.clone()));
    let at_1_9 = serde_json::to_string(&snapshot.known_at(9).expect("a snapshot")).unwrap();
    assert!(!at_1_9.contains("approves"), "{at_1_9}");

    let refused = recorded("\"no_approval_key\"");
    assert_eq!(refused.clone().known_at(10), Some(refused.clone()));
    let Some(FromHome::Acted { acted, .. }) = refused.known_at(9) else {
        panic!("an outcome is sent to every version");
    };
    assert_eq!(acted.class, Class::NothingDone);
    let Outcome::Refused { why } = acted.outcome else {
        panic!("not a refusal: {acted:?}");
    };
    assert!(why.contains("pair it again"), "{why}");
}

#[test]
fn an_introduction_from_an_app_before_approval_keys_still_reads_and_names_none() {
    let said = json!({
        "device_key": "aa", "device_signature": "bb",
        "signing_key": "cc", "signing_signature": "dd",
        "name": "Sam's iPhone", "app": "0.5.2",
    });

    let read: pairing::Introduction = serde_json::from_value(said.clone()).unwrap();

    assert_eq!(read.approves, None);
    assert_eq!(read.replaces, None);
    assert_eq!(serde_json::to_value(read).unwrap(), said);
}

/// A batch that reaches a log says how many entries it has, and never their words.
#[test]
fn a_batch_of_a_conversation_says_nothing_of_its_words_in_a_log() {
    let mut said = 0;
    for line in RECORDED.lines() {
        let Ok(FromHome::Conversation { id, at_ms, shown }) = serde_json::from_str(line) else {
            continue;
        };
        if !line.contains("flaky") {
            continue;
        }
        said += 1;
        let logged = format!("{:?}", FromHome::Conversation { id, at_ms, shown });
        assert!(!logged.contains("flaky"), "{logged}");
        assert!(logged.contains("entries: "), "{logged}");
    }
    assert!(said > 1, "the recorded batches were read");
}

/// **A client has no way to type into a terminal** (ADR 0139 §2, step one). Every frame it can
/// send and every action it can ask for is named here, with whether its words reach a terminal: a
/// kind added does not compile until it is, and one that types is the decision of another ADR.
#[test]
fn no_frame_and_no_action_a_client_can_send_types_into_a_terminal() {
    fn types(doing: &Doing) -> bool {
        match doing {
            // Words the home hands the chat as a message, never keys on its terminal.
            Doing::Reply { .. } | Doing::Send { .. } | Doing::StartChat { .. } => false,
            Doing::Answer { .. }
            | Doing::Stop { .. }
            | Doing::StartAgain { .. }
            | Doing::Start { .. }
            | Doing::Mark { .. }
            | Doing::RemoveThisPhone {}
            | Doing::UseApprovalKey { .. }
            | Doing::ApprovalKeyGone { .. } => false,
        }
    }
    fn carries(frame: &FromClient) -> &'static [&'static str] {
        match frame {
            FromClient::Follow(_) => &["since"],
            // Its action is one of those above, or is refused.
            FromClient::Act { .. } => &["act", "id"],
            FromClient::Read { .. } => &["id", "read"],
            FromClient::Watch { .. } => &["chat", "id", "run"],
            FromClient::Unwatch { .. } | FromClient::UnfollowChat { .. } => &["id"],
            // It names what is read, and where the client was: no words, and nothing to press.
            FromClient::FollowChat { .. } => &["chat", "id", "run", "since"],
        }
    }
    assert!(!every_doing().iter().any(types));
    let mut read = 0;
    for line in RECORDED.lines() {
        let Ok(frame) = serde_json::from_str::<FromClient>(line) else {
            continue;
        };
        read += 1;
        let written = serde_json::to_value(&frame).unwrap();
        let body = written.as_object().unwrap().values().next().unwrap();
        let mut fields: Vec<&str> = body
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        fields.sort_unstable();
        assert!(
            fields.iter().all(|field| carries(&frame).contains(field)),
            "{line} carries more than it is known to"
        );
    }
    assert!(read > 10, "the recorded frames of a client were read");
    for typed in ["input", "type", "keys", "write", "resize"] {
        let frame = json!({typed: {"id": 1, "chat": "C", "run": "R", "keys": "ls\n"}});
        assert!(serde_json::from_value::<FromClient>(frame.clone()).is_err());
        assert!(read_act(json!({"doing": frame})).is_err());
    }
}

/// ADR 0139 §1: who sent a message is a detail of it, so a word for someone new never costs a
/// client the message.
#[test]
fn a_message_from_someone_this_version_does_not_know_is_still_read() {
    let said = serde_json::json!({ "sent": {
        "text": "ship it", "by": "a_later_client", "state": "delivered"
    }});
    assert_eq!(
        serde_json::from_value::<EntryKind>(said).unwrap(),
        EntryKind::Sent {
            text: "ship it".into(),
            by: SentBy::Other,
            act: None,
            state: Delivery::Delivered,
            action: None,
        }
    );
}

/// A frame that reaches a log says a screen's size, and never its words.
#[test]
fn a_screen_says_nothing_of_its_words_in_a_log() {
    let screen = ScreenShown::Shown {
        rows: vec!["plain words".into(); 3],
        columns: 80,
        cursor: None,
        learned: 0,
    };
    let frame = FromHome::Screen {
        id: 1,
        n: 1,
        at: 1,
        screen: Box::new(screen),
    };
    assert!(serde_json::to_string(&frame).unwrap().contains("words"));
    let said = format!("{frame:?}");
    assert!(!said.contains("words"), "{said}");
    assert!(said.contains("rows: 3"), "{said}");
}

#[test]
fn a_page_of_history_says_nothing_of_its_words_in_a_log() {
    let frame = FromHome::ReadAnswer {
        id: 1,
        read: Box::new(Reading::Shown(ReadShown::History {
            rows: vec!["plain words".into(); 3],
            earlier: Some(50),
        })),
    };
    assert!(serde_json::to_string(&frame).unwrap().contains("words"));
    let said = format!("{frame:?}");
    assert!(!said.contains("words"), "{said}");
    assert!(said.contains("rows: 3"), "{said}");
    assert!(said.contains("earlier: Some(50)"), "{said}");
}

/// A number passed over is said to be, so nobody looks for what it brought.
#[test]
fn every_minor_version_is_told_of_where_the_version_is() {
    let source = include_str!("lib.rs");
    let (doc, _) = source.split_once("pub const VERSION:").unwrap();
    let words: Vec<&str> = doc[doc.rfind("\n\n").unwrap()..]
        .split_whitespace()
        .collect();
    let mut last = None;
    for minor in 0..=VERSION.1 {
        let name = format!("{}.{minor}", VERSION.0);
        let at = words.iter().position(|word| *word == name);
        assert!(at.is_some(), "{name} is not told of");
        assert!(at > last, "{name} is told of out of its order");
        last = at;
    }
}
