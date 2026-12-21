// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;
use crate::dispatched::Ledger;

const RUN: &str = "run-a";

fn answered(text: &str) -> Kind {
    Kind::Answered {
        text: text.to_owned(),
    }
}

fn texts(read: &Read) -> Vec<String> {
    read.entries
        .iter()
        .map(|entry| format!("{:?}", entry.kind))
        .collect()
}

#[test]
fn a_secret_purlis_handed_out_is_masked_in_every_entry_it_is_kept_in() {
    // Built from parts so no line of this file holds the value whole.
    let value = format!("{}-{}", "handed out words", "71qz");
    crate::secrets::seen::remember(&value);
    let mut turns = Turns::default();
    turns.keep(
        7,
        RUN,
        1,
        Kind::Sent {
            text: format!("try {value}"),
            by: SentBy::Phone,
            act: Some(3),
            state: Delivery::Waiting,
        },
    );
    turns.keep(
        7,
        RUN,
        2,
        Kind::Asked {
            text: format!("sign in with {value}"),
        },
    );
    turns.keep(
        7,
        RUN,
        3,
        Kind::Ran {
            line: format!("login --password {value}"),
            exit: Some(0),
            failed: false,
        },
    );
    turns.keep(7, RUN, 4, answered(&format!("I used {value}.")));

    let read = turns.read(7, RUN).expect("the run's ring");
    assert_eq!(read.entries.len(), 4);
    for shown in texts(&read) {
        assert!(!shown.contains(&value), "{shown}");
        assert!(shown.contains(crate::secrets::forphone::MASK), "{shown}");
    }
}

#[test]
fn a_secret_remembered_after_an_entry_was_kept_is_masked_when_it_is_read() {
    let value = format!("{}-{}", "read later words", "c4m8");
    let mut turns = Turns::default();
    turns.keep(7, RUN, 1, answered(&format!("the key is {value}")));
    crate::secrets::seen::remember(&value);

    let read = turns.read(7, RUN).expect("the run's ring");
    assert_eq!(
        read.entries[0].kind,
        answered(&format!("the key is {}", crate::secrets::forphone::MASK))
    );
}

#[test]
fn an_entry_the_masks_cannot_vouch_for_is_withheld_and_the_rest_still_reads() {
    let mut turns = Turns::default();
    turns.keep(7, RUN, 1, answered("before"));
    turns.keep(7, RUN, 2, answered("hidden \u{1b}[8m behind an escape"));
    turns.keep(7, RUN, 3, answered("after"));

    let read = turns.read(7, RUN).expect("the run's ring");
    let kinds: Vec<Kind> = read.entries.into_iter().map(|entry| entry.kind).collect();
    assert_eq!(
        kinds,
        [answered("before"), Kind::Withheld, answered("after")]
    );
}

#[test]
fn the_ring_drops_its_oldest_entries_past_200() {
    let mut turns = Turns::default();
    for at in 1..=(ENTRIES_KEPT as u64 + 1) {
        turns.keep(7, RUN, at, answered(&format!("message {at}")));
    }

    let read = turns.read(7, RUN).expect("the run's ring");
    assert_eq!(read.entries.len(), ENTRIES_KEPT);
    assert_eq!(read.entries[0].kind, answered("message 2"));
    assert_eq!(read.entries[0].id, 2);
    assert!(!read.from_start);
}

#[test]
fn the_ring_drops_its_oldest_entries_past_256_kib() {
    let mut turns = Turns::default();
    let long = "a".repeat(ENTRY_MOST_BYTES);
    for at in 1..=40 {
        turns.keep(7, RUN, at, answered(&long));
    }

    let read = turns.read(7, RUN).expect("the run's ring");
    let bytes: usize = read
        .entries
        .iter()
        .map(|entry| match &entry.kind {
            Kind::Answered { text } => text.len(),
            other => panic!("{other:?}"),
        })
        .sum();
    assert!(bytes <= BYTES_KEPT, "{bytes}");
    assert_eq!(read.entries.len(), BYTES_KEPT / ENTRY_MOST_BYTES);
    assert_eq!(read.entries.last().map(|entry| entry.at), Some(40));
    assert!(!read.from_start);
}

#[test]
fn a_ring_under_its_bounds_reads_from_its_start() {
    let mut turns = Turns::default();
    turns.keep(7, RUN, 1, answered("one"));
    assert!(turns.read(7, RUN).expect("the run's ring").from_start);
}

#[test]
fn an_entry_longer_than_8_kib_is_cut_with_its_mark() {
    let mut turns = Turns::default();
    turns.keep(7, RUN, 1, answered(&"é".repeat(ENTRY_MOST_BYTES)));

    let read = turns.read(7, RUN).expect("the run's ring");
    let Kind::Answered { text } = &read.entries[0].kind else {
        panic!("{:?}", read.entries[0].kind);
    };
    assert!(text.len() <= ENTRY_MOST_BYTES, "{}", text.len());
    assert!(text.ends_with(CUT_MARK));
}

#[test]
fn a_new_run_of_the_chat_starts_a_new_ring_and_the_old_run_reads_nothing() {
    let mut turns = Turns::default();
    turns.keep(7, RUN, 1, answered("first run"));
    turns.keep(7, "run-b", 2, answered("second run"));

    assert_eq!(turns.read(7, RUN), None);
    let read = turns.read(7, "run-b").expect("the new run's ring");
    assert_eq!(texts(&read), [format!("{:?}", answered("second run"))]);
}

#[test]
fn a_chat_that_closes_takes_its_ring_with_it() {
    let mut ledger = Ledger::default();
    ledger.turns.keep(7, RUN, 1, answered("said"));
    ledger.forget(7, None);
    assert_eq!(ledger.turns.read(7, RUN), None);
}

#[test]
fn a_message_sent_waits_until_the_next_turn_begins() {
    let mut turns = Turns::default();
    turns.keep(
        7,
        RUN,
        1,
        Kind::Sent {
            text: "go on".to_owned(),
            by: SentBy::Phone,
            act: Some(9),
            state: Delivery::Waiting,
        },
    );
    let state = |turns: &Turns| match &turns.read(7, RUN).expect("ring").entries[0].kind {
        Kind::Sent { state, .. } => *state,
        other => panic!("{other:?}"),
    };
    assert_eq!(state(&turns), Delivery::Waiting);
    turns.turn_began(7, RUN);
    assert_eq!(state(&turns), Delivery::Delivered);
}

#[test]
fn an_ask_and_a_task_are_kept_with_how_they_ended() {
    let mut turns = Turns::default();
    turns.keep(
        7,
        RUN,
        1,
        Kind::Ask {
            ask: "ask-1".to_owned(),
            title: "Open a browser".to_owned(),
            outcome: None,
        },
    );
    turns.keep(
        7,
        RUN,
        2,
        Kind::Task {
            chat: 8,
            name: "deploy".to_owned(),
            ended: None,
        },
    );
    turns.ask_ended(7, "ask-1", "allowed");
    turns.task_ended(
        7,
        8,
        TaskEnded {
            outcome: "done".to_owned(),
            says: Some("Deployed.".to_owned()),
        },
    );

    let read = turns.read(7, RUN).expect("the run's ring");
    assert_eq!(
        read.entries.into_iter().map(|e| e.kind).collect::<Vec<_>>(),
        [
            Kind::Ask {
                ask: "ask-1".to_owned(),
                title: "Open a browser".to_owned(),
                outcome: Some("allowed".to_owned()),
            },
            Kind::Task {
                chat: 8,
                name: "deploy".to_owned(),
                ended: Some(TaskEnded {
                    outcome: "done".to_owned(),
                    says: Some("Deployed.".to_owned()),
                }),
            },
        ]
    );
}

#[test]
fn at_level_3_a_turns_prompt_tool_call_titles_and_final_message_are_kept_and_nothing_else() {
    use crate::acp::{Event, ToolKind, ToolStatus};
    let mut turns = Turns::default();
    turns.prompted(7, RUN, 1, "Fix the build");
    turns.heard_over_acp(7, RUN, 2, &Event::Said(Said::Turn(Turn::Began)));
    turns.heard_over_acp(
        7,
        RUN,
        3,
        &Event::ToolCall {
            id: "t1".to_owned(),
            title: "Read Cargo.toml".to_owned(),
            kind: ToolKind::Read,
            status: ToolStatus::Pending,
        },
    );
    turns.heard_over_acp(
        7,
        RUN,
        4,
        &Event::ToolCallStatus {
            id: "t1".to_owned(),
            status: ToolStatus::Completed,
        },
    );
    turns.heard_over_acp(7, RUN, 5, &Event::Text("It builds ".to_owned()));
    turns.heard_over_acp(7, RUN, 6, &Event::Text("now.".to_owned()));
    turns.heard_over_acp(7, RUN, 7, &Event::Said(Said::Turn(Turn::Ended)));

    let read = turns.read(7, RUN).expect("the run's ring");
    assert_eq!(
        read.entries.into_iter().map(|e| e.kind).collect::<Vec<_>>(),
        [
            Kind::Asked {
                text: "Fix the build".to_owned()
            },
            Kind::Ran {
                line: "Read Cargo.toml".to_owned(),
                exit: None,
                failed: false,
            },
            answered("It builds now."),
        ]
    );
}

#[test]
fn at_level_3_a_long_reply_is_cut_with_its_mark() {
    use crate::acp::Event;
    let mut turns = Turns::default();
    for _ in 0..10 {
        turns.heard_over_acp(7, RUN, 1, &Event::Text("b".repeat(4096)));
    }
    turns.heard_over_acp(7, RUN, 2, &Event::Said(Said::Turn(Turn::Ended)));

    let read = turns.read(7, RUN).expect("the run's ring");
    let Kind::Answered { text } = &read.entries[0].kind else {
        panic!("{:?}", read.entries[0].kind);
    };
    assert!(text.len() <= ENTRY_MOST_BYTES, "{}", text.len());
    assert!(text.ends_with(CUT_MARK));
}

#[test]
fn nothing_of_the_turn_record_is_written_to_disk() {
    // The record lives in this module alone, and nothing in it reaches a file, a store or a
    // serializer: the window holds it in memory and it goes with the window (ADR 0138 §1).
    let source = include_str!("turns.rs");
    let code = source.split("#[cfg(test)]").next().unwrap_or(source);
    for reach in [
        "std::fs",
        "std::io",
        "File",
        "OpenOptions",
        "serde",
        "Serialize",
        "write",
        "persist",
        "sqlite",
        "rusqlite",
        "crate::state",
        "crate::plane",
        "Store",
        "keyring",
    ] {
        assert!(!code.contains(reach), "the turn record reaches `{reach}`");
    }
    // And no store of it is named in the plane's format, so none has a tier to name (ADR 0069).
    let plane_format = include_str!("../../../../docs/plane-format.md");
    assert!(!plane_format.to_lowercase().contains("turn record"));
}

#[test]
fn no_entry_moves_a_run_or_changes_what_the_ledger_answers() {
    // Two ledgers told the same things; one also keeps a turn record of every kind for the chat
    // and its task. Every answer the app decides by stays the same (ADR 0076).
    let tell = |ledger: &mut Ledger| {
        ledger.noted(8, "working", std::time::SystemTime::UNIX_EPOCH);
        ledger.said_last(7, "Waiting on you.".to_owned());
        ledger.asks_the_person(7, "Which branch?".to_owned());
        ledger.turn_began(7);
    };
    let mut plain = Ledger::default();
    tell(&mut plain);
    let mut recorded = Ledger::default();
    tell(&mut recorded);
    for (chat, kind) in [
        (
            7,
            Kind::Sent {
                text: "go on".to_owned(),
                by: SentBy::Phone,
                act: Some(1),
                state: Delivery::Waiting,
            },
        ),
        (
            7,
            Kind::Asked {
                text: "Ship it".to_owned(),
            },
        ),
        (
            8,
            Kind::Ran {
                line: "cargo test".to_owned(),
                exit: Some(1),
                failed: true,
            },
        ),
        (7, answered("Shipped.")),
        (8, answered("My report.")),
        (
            7,
            Kind::Ask {
                ask: "a".to_owned(),
                title: "Allow?".to_owned(),
                outcome: None,
            },
        ),
        (
            7,
            Kind::Task {
                chat: 8,
                name: "deploy".to_owned(),
                ended: None,
            },
        ),
        (7, Kind::Withheld),
    ] {
        recorded.turns.keep(chat, RUN, 1, kind);
    }
    recorded.turns.turn_began(7, RUN);
    recorded.turns.ask_ended(7, "a", "allowed");

    let answers = |ledger: &mut Ledger| {
        format!(
            "{:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?}",
            ledger.last_said(7).map(str::to_owned),
            ledger.said(7),
            ledger
                .said_before(7)
                .into_iter()
                .map(str::to_owned)
                .collect::<Vec<_>>(),
            ledger.asking(7).map(str::to_owned),
            ledger.waits_on(7),
            ledger.waits_on(8),
            ledger.keyed(7),
            ledger.heard(7, 8),
            ledger.turn_ended_owing(8, true, false),
        )
    };
    assert_eq!(answers(&mut recorded), answers(&mut plain));
}
