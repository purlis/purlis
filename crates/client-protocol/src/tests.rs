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
    ]
}

/// Every frame 1.0 promised reads back as it was recorded, and each kind of frame, action,
/// change and outcome is recorded.
#[test]
fn the_client_protocol_keeps_every_frame_it_promised() {
    let mut said = String::new();
    for line in RECORDED.lines() {
        let value: serde_json::Value = serde_json::from_str(line).expect("JSON");
        let from_client = ["follow", "act", "read"]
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
        let needs = !matches!(doing, Doing::Stop { .. } | Doing::Mark { .. });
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
