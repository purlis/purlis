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

/// The prompt `text`, as the record takes it.
fn asks(text: &str) -> Masked {
    Masked::of(Kind::Asked {
        text: text.to_owned(),
    })
}

impl Turns {
    /// [`Self::keep`] of `kind`, masked first, as whoever feeds the record does.
    fn keeps(&mut self, chat: u32, run: &str, at: u64, kind: Kind) {
        self.keep(chat, run, at, Masked::of(kind));
    }

    /// [`Self::heard_over_acp`], and what it answers masked and handed back.
    fn hears(&mut self, chat: u32, run: &str, at: u64, heard: &crate::acp::Heard) {
        if let Some(words) = self.heard_over_acp(chat, run, at, heard) {
            self.keep_heard(words.masked());
        }
    }

    /// [`Self::hears`], as though `known` were what the process remembers.
    fn hears_as(&mut self, chat: u32, run: &str, at: u64, event: &crate::acp::Event, known: Known) {
        if let Some(words) = self.heard_over_acp_as(chat, run, at, event, known) {
            self.keep_heard(words.masked());
        }
    }
}

/// Each entry's text, joined, oldest first.
fn texts(read: &Read) -> Vec<String> {
    read.entries
        .iter()
        .map(|entry| {
            let mut kind = entry.kind.clone();
            kind.texts_mut()
                .into_iter()
                .map(|text| text.as_str())
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect()
}

/// What `turns` reads of chat 7's run, as though no value were remembered since its entries
/// were cut, so a value another test remembers meanwhile withholds none of them.
fn read_as_cut(turns: &Turns) -> Read {
    let under = turns.rings[&7]
        .held
        .iter()
        .find_map(|held| held.cut_under)
        .unwrap_or_else(crate::secrets::seen::generation);
    turns.read_under(7, RUN, under).expect("the run's ring")
}

/// `event`, with nothing dropped before it.
fn whole(event: crate::acp::Event) -> crate::acp::Heard {
    after_dropped(0, event)
}

/// `event`, with `dropped` of the chat's events dropped before it.
fn after_dropped(dropped: u64, event: crate::acp::Event) -> crate::acp::Heard {
    crate::acp::Heard { event, dropped }
}

/// What chat 7's run holds, each entry's kind, oldest first.
fn kinds(turns: &Turns) -> Vec<Kind> {
    let read = turns.read(7, RUN).expect("the run's ring");
    read.entries.into_iter().map(|entry| entry.kind).collect()
}

/// A tool call, as level 3 reports one.
fn a_tool_call(title: &str) -> crate::acp::Event {
    crate::acp::Event::ToolCall {
        id: "t1".to_owned(),
        title: title.to_owned(),
        kind: crate::acp::ToolKind::Read,
        status: crate::acp::ToolStatus::Pending,
    }
}

/// [`a_tool_call`] as it is kept.
fn ran(title: &str) -> Kind {
    Kind::Ran {
        line: title.to_owned(),
        exit: None,
        failed: false,
    }
}

/// What is remembered now, as though `longest` were the longest value of it, so a longer one
/// another test remembers changes nothing.
fn knows(longest: Option<usize>) -> Known {
    Known {
        generation: crate::secrets::seen::generation(),
        longest,
    }
}

#[test]
fn a_secret_purlis_handed_out_is_masked_in_every_entry_it_is_kept_in() {
    // Built from parts so no line of this file holds the value whole.
    let value = format!("{}-{}", "handed out words", "71qz");
    crate::secrets::seen::remember(&value);
    let mut turns = Turns::default();
    turns.keeps(
        7,
        RUN,
        1,
        Kind::Sent {
            text: format!("try {value}"),
            by: SentBy::Phone,
            action: Some("act-3".to_owned()),
            state: Delivery::Waiting,
        },
    );
    turns.keeps(
        7,
        RUN,
        2,
        Kind::Asked {
            text: format!("sign in with {value}"),
        },
    );
    turns.keeps(
        7,
        RUN,
        3,
        Kind::Ran {
            line: format!("login --password {value}"),
            exit: Some(0),
            failed: false,
        },
    );
    turns.keeps(7, RUN, 4, answered(&format!("I used {value}.")));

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
    turns.keeps(7, RUN, 1, answered(&format!("the key is {value}")));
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
    turns.keeps(7, RUN, 1, answered("before"));
    turns.keeps(7, RUN, 2, answered("hidden \u{1b}[8m behind an escape"));
    turns.keeps(7, RUN, 3, answered("after"));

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
        turns.keeps(7, RUN, at, answered(&format!("message {at}")));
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
        turns.keeps(7, RUN, at, answered(&long));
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
    turns.keeps(7, RUN, 1, answered("one"));
    assert!(turns.read(7, RUN).expect("the run's ring").from_start);
}

#[test]
fn an_entry_longer_than_8_kib_is_cut_with_its_mark() {
    let mut turns = Turns::default();
    turns.keeps(7, RUN, 1, answered(&"é".repeat(ENTRY_MOST_BYTES)));

    let read = read_as_cut(&turns);
    let Kind::Answered { text } = &read.entries[0].kind else {
        panic!("{:?}", read.entries[0].kind);
    };
    assert!(text.len() <= ENTRY_MOST_BYTES, "{}", text.len());
    assert!(text.ends_with(CUT_MARK));
}

#[test]
fn a_new_run_of_the_chat_starts_a_new_ring_and_the_old_run_reads_nothing() {
    let mut turns = Turns::default();
    turns.keeps(7, RUN, 1, answered("first run"));
    turns.keeps(7, "run-b", 2, answered("second run"));

    assert_eq!(turns.read(7, RUN), None);
    let read = turns.read(7, "run-b").expect("the new run's ring");
    assert_eq!(texts(&read), ["second run"]);
}

#[test]
fn a_late_event_of_a_run_the_chat_moved_past_is_ignored() {
    let mut turns = Turns::default();
    turns.keeps(7, RUN, 1, answered("first run"));
    turns.keeps(7, "run-b", 2, answered("second run"));
    turns.keeps(7, RUN, 3, answered("late, of the first run"));
    turns.turn_began(7, RUN);
    turns.prompted(7, RUN, 4, asks("late prompt"));

    assert_eq!(turns.read(7, RUN), None);
    let read = turns.read(7, "run-b").expect("the new run's ring");
    assert_eq!(texts(&read), ["second run"]);
    assert_eq!(read.entries[0].turn, 0);
}

#[test]
fn a_chat_that_closes_takes_its_ring_with_it() {
    let mut ledger = Ledger::default();
    ledger.keep_turns(|turns| turns.keeps(7, RUN, 1, answered("said")));
    ledger.forget(7, None);
    assert!(ledger.read_turns(7, RUN, Page::Newest).is_none());
}

#[test]
fn what_is_heard_of_a_chat_after_it_closed_is_ignored() {
    use crate::acp::Event;
    let mut ledger = Ledger::default();
    ledger.keep_turns(|turns| turns.keeps(7, RUN, 1, answered("said")));
    ledger.forget(7, None);
    ledger.keep_turns(|turns| {
        turns.keeps(7, RUN, 2, answered("late"));
        turns.prompted(7, RUN, 3, asks("late prompt"));
        turns.hears(7, RUN, 4, &whole(Event::Said(Said::Turn(Turn::Began))));
        turns.hears(7, RUN, 5, &whole(Event::Text("late reply".to_owned())));
        turns.hears(7, RUN, 6, &whole(Event::Said(Said::Turn(Turn::Ended))));
    });

    assert!(ledger.read_turns(7, RUN, Page::Newest).is_none());
    assert!(ledger.turns.rings.is_empty());
}

#[test]
fn purlis_s_line_waits_until_a_turn_begins_and_a_phone_s_message_until_the_hook_reads_it() {
    let mut turns = Turns::default();
    for (by, number) in [(SentBy::Purlis, None), (SentBy::Phone, Some(1))] {
        turns.sent(
            7,
            RUN,
            1,
            Masked::sent("go on".to_owned(), by, None),
            number,
        );
    }
    let states = |turns: &Turns| -> Vec<Delivery> {
        kinds(turns)
            .into_iter()
            .map(|kind| match kind {
                Kind::Sent { state, .. } => state,
                other => panic!("{other:?}"),
            })
            .collect()
    };
    assert_eq!(states(&turns), [Delivery::Waiting, Delivery::Waiting]);
    turns.turn_began(7, RUN);
    assert_eq!(states(&turns), [Delivery::Delivered, Delivery::Waiting]);
    turns.phone_read(7, &[1]);
    assert_eq!(states(&turns), [Delivery::Delivered, Delivery::Delivered]);
}

#[test]
fn only_the_message_the_hook_read_is_delivered() {
    // The first was taken back from the hook, and the record has not let go of it yet.
    let mut turns = Turns::default();
    for (text, number) in [("first", 1), ("second", 2)] {
        let message = Masked::sent(text.to_owned(), SentBy::Phone, None);
        turns.sent(7, RUN, 1, message, Some(number));
    }
    turns.phone_read(7, &[2]);
    let sent: Vec<_> = kinds(&turns)
        .into_iter()
        .map(|kind| match kind {
            Kind::Sent { text, state, .. } => (text, state),
            other => panic!("a message sent, not {other:?}"),
        })
        .collect();
    assert_eq!(
        sent,
        [
            ("first".to_owned(), Delivery::Waiting),
            ("second".to_owned(), Delivery::Delivered),
        ]
    );
}

#[test]
fn an_ask_and_a_task_are_kept_with_how_they_ended() {
    let mut turns = Turns::default();
    turns.keeps(
        7,
        RUN,
        1,
        Kind::Ask {
            ask: "ask-1".to_owned(),
            title: "Open a browser".to_owned(),
            outcome: None,
        },
    );
    turns.keeps(
        7,
        RUN,
        2,
        Kind::Task {
            chat: 8,
            name: "deploy".to_owned(),
            ended: None,
        },
    );
    turns.ask_ended(7, "ask-1", &Masked::ask_ended("allowed"));
    let done = TaskEnded {
        outcome: "done".to_owned(),
        says: Some("Deployed.".to_owned()),
    };
    turns.task_ended(7, 8, &Masked::task_ended(done));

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
    turns.prompted(7, RUN, 1, asks("Fix the build"));
    turns.hears(7, RUN, 2, &whole(Event::Said(Said::Turn(Turn::Began))));
    turns.hears(
        7,
        RUN,
        3,
        &whole(Event::ToolCall {
            id: "t1".to_owned(),
            title: "Read Cargo.toml".to_owned(),
            kind: ToolKind::Read,
            status: ToolStatus::Pending,
        }),
    );
    turns.hears(
        7,
        RUN,
        4,
        &whole(Event::ToolCallStatus {
            id: "t1".to_owned(),
            status: ToolStatus::Completed,
        }),
    );
    turns.hears(7, RUN, 5, &whole(Event::Text("It builds ".to_owned())));
    turns.hears(7, RUN, 6, &whole(Event::Text("now.".to_owned())));
    turns.hears(7, RUN, 7, &whole(Event::Said(Said::Turn(Turn::Ended))));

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
        turns.hears_as(7, RUN, 1, &Event::Text("b".repeat(4096)), knows(None));
    }
    turns.hears_as(
        7,
        RUN,
        2,
        &Event::Said(Said::Turn(Turn::Ended)),
        knows(None),
    );

    let read = read_as_cut(&turns);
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
        "tracing",
        "log::",
        "println",
        "eprintln",
        "dbg!",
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
                action: Some("act-1".to_owned()),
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
        recorded.keep_turns(|turns| turns.keeps(chat, RUN, 1, kind));
    }
    recorded.keep_turns(|turns| {
        turns.turn_began(7, RUN);
        turns.ask_ended(7, "a", &Masked::ask_ended("allowed"));
    });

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

#[test]
fn at_level_3_a_value_at_the_cut_that_runs_past_what_was_gathered_is_masked_or_withheld() {
    use crate::acp::Event;
    // Built from parts so no line of this file holds the value whole. It starts two bytes
    // before the cut and runs on past where a reply was once gathered to.
    let value = format!(
        "{}-{}",
        "Zq straddling words at the cut", "runs on past 8196 b5"
    );
    crate::secrets::seen::remember(&value);
    let start = ENTRY_MOST_BYTES - CUT_MARK.len() - 2;
    let mut turns = Turns::default();
    turns.hears(7, RUN, 1, &whole(Event::Text("a".repeat(start))));
    turns.hears(7, RUN, 2, &whole(Event::Text(value.clone())));
    turns.hears(7, RUN, 3, &whole(Event::Text("b".repeat(4096))));
    turns.hears(7, RUN, 4, &whole(Event::Said(Said::Turn(Turn::Ended))));

    let read = turns.read(7, RUN).expect("the run's ring");
    match &read.entries[0].kind {
        Kind::Withheld => {}
        Kind::Answered { text } => {
            assert!(!text.contains("Zq"), "the value's head was kept");
            assert!(text.ends_with(CUT_MARK));
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn at_level_3_a_reply_that_ran_past_what_was_gathered_is_masked_whole_then_cut() {
    use crate::acp::Event;
    let value = format!(
        "{}-{}",
        "Yk gathered words past the cut", "and kept whole c9"
    );
    crate::secrets::seen::remember(&value);
    let start = ENTRY_MOST_BYTES - CUT_MARK.len() - 2;
    let mut turns = Turns::default();
    turns.hears_as(7, RUN, 1, &Event::Text("a".repeat(start)), knows(None));
    turns.hears_as(7, RUN, 2, &Event::Text(value.clone()), knows(None));
    for at in 3..40 {
        turns.hears_as(7, RUN, at, &Event::Text("b".repeat(4096)), knows(None));
    }
    turns.hears_as(
        7,
        RUN,
        40,
        &Event::Said(Said::Turn(Turn::Ended)),
        knows(None),
    );

    let read = read_as_cut(&turns);
    let Kind::Answered { text } = &read.entries[0].kind else {
        panic!("{:?}", read.entries[0].kind);
    };
    assert!(!text.contains("Yk"), "the value's head was kept");
    assert!(text.len() <= ENTRY_MOST_BYTES, "{}", text.len());
    assert!(text.ends_with(CUT_MARK));
}

#[test]
fn at_level_3_nothing_is_gathered_after_a_reply_ran_over_even_once_a_longer_value_is_remembered() {
    use crate::acp::Event;
    // A value that starts before the cut and is parted where the reply ran over, remembered only
    // after that, so the most a reply is gathered to grows mid-turn. Built from parts so no line
    // of this file holds it whole. The longest value remembered is given to each event, so what
    // other tests remember meanwhile changes nothing here.
    let value = format!(
        "{}{}",
        "Hq parted by the drop ",
        "and plain words after it ".repeat(640)
    );
    let start = ENTRY_MOST_BYTES - CUT_MARK.len() - 1000;
    let mut turns = Turns::default();
    turns.hears_as(
        7,
        RUN,
        1,
        &Event::Text(format!("{}{value}", "a".repeat(start))),
        knows(None),
    );
    assert!(
        turns.rings[&7].answer_ran_over,
        "the reply did not run over before the value was remembered"
    );
    let parted_at = turns.rings[&7].answer.len();
    assert!(parted_at < start + value.len(), "the value was not parted");
    crate::secrets::seen::remember(&value);
    let longest = Some(value.len());
    for at in 2..12 {
        turns.hears_as(7, RUN, at, &Event::Text("b".repeat(4096)), knows(longest));
    }
    let ended = Event::Said(Said::Turn(Turn::Ended));
    turns.hears_as(7, RUN, 12, &ended, knows(longest));

    let read = turns.read(7, RUN).expect("the run's ring");
    match &read.entries[0].kind {
        Kind::Withheld => {}
        Kind::Answered { text } => {
            assert!(!text.contains("Hq"), "the value's head was kept");
            assert!(
                !text.contains("plain words"),
                "a part of the value was kept"
            );
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn at_level_3_a_reply_that_ran_over_with_an_escape_past_the_cut_is_withheld() {
    use crate::acp::Event;
    // A credential's shape is found through its escapes, and spelled in escapes it can run on
    // further past the cut than the reach, so the reply's end could part it unseen.
    let mut turns = Turns::default();
    turns.hears(7, RUN, 1, &whole(Event::Text("a".repeat(ENTRY_MOST_BYTES))));
    for at in 2..40 {
        turns.hears(7, RUN, at, &whole(Event::Text("\\u0041".repeat(700))));
    }
    assert!(
        turns.rings[&7].answer_ran_over,
        "the reply did not run over"
    );
    turns.hears(7, RUN, 40, &whole(Event::Said(Said::Turn(Turn::Ended))));

    let read = read_as_cut(&turns);
    assert_eq!(read.entries[0].kind, Kind::Withheld);
}

#[test]
fn at_level_3_a_reply_that_ran_over_with_a_backslash_anywhere_is_withheld() {
    use crate::acp::Event;
    // A shape is read across a backslash, a line break and any blanks and line breaks after it,
    // so one backslash well before the cut can join a credential's head to a tail that comes
    // past what was gathered. Built from parts so no line of this file holds the shape whole.
    let head = format!("{}_{}", "ghp", "Wq7Rt2Lm");
    let before = ENTRY_MOST_BYTES - CUT_MARK.len() - SHAPE_REACH - 200;
    let text = format!(
        "{}{head}\\\n{}",
        "a".repeat(before),
        " ".repeat(GATHER_MOST)
    );
    let mut turns = Turns::default();
    turns.hears_as(7, RUN, 1, &Event::Text(text), knows(None));
    assert!(
        turns.rings[&7].answer_ran_over,
        "the reply did not run over"
    );
    let backslash = turns.rings[&7].answer.find('\\').expect("a backslash");
    assert!(
        backslash < ENTRY_MOST_BYTES - CUT_MARK.len() - SHAPE_REACH,
        "the backslash is not before the window once looked in"
    );
    let ended = Event::Said(Said::Turn(Turn::Ended));
    turns.hears_as(7, RUN, 2, &ended, knows(None));

    let read = read_as_cut(&turns);
    assert_eq!(read.entries[0].kind, Kind::Withheld);
}

#[test]
fn at_level_3_a_reply_that_ran_over_with_no_backslash_is_kept_and_cut() {
    use crate::acp::Event;
    let mut turns = Turns::default();
    for at in 1..20 {
        let piece = Event::Text("plain words ".repeat(400));
        turns.hears_as(7, RUN, at, &piece, knows(None));
    }
    assert!(
        turns.rings[&7].answer_ran_over,
        "the reply did not run over"
    );
    let ended = Event::Said(Said::Turn(Turn::Ended));
    turns.hears_as(7, RUN, 20, &ended, knows(None));

    let read = read_as_cut(&turns);
    let Kind::Answered { text } = &read.entries[0].kind else {
        panic!("{:?}", read.entries[0].kind);
    };
    assert!(text.starts_with("plain words "));
    assert!(text.len() <= ENTRY_MOST_BYTES, "{}", text.len());
    assert!(text.ends_with(CUT_MARK));
}

#[test]
fn at_level_3_a_reply_cut_inside_a_long_spelling_of_a_value_is_withheld() {
    use crate::acp::Event;
    // A value that starts before the cut, spelled in so many bytes that what is gathered ends
    // inside it. Its length is given as the longest remembered.
    let value = "spelled past the reach 6h1t";
    crate::secrets::seen::remember(value);
    let spellings: [fn(char) -> String; 2] = [
        |one| format!("&#{:0>900};", u32::from(one)),
        // Two encodings, one inside the other.
        |one| format!("%26%23{:0>900}%3B", u32::from(one)),
    ];
    for spell in spellings {
        let spelled: String = value.chars().map(spell).collect();
        let start = ENTRY_MOST_BYTES - CUT_MARK.len() - 1000;
        let text = format!("{}{spelled}", "a".repeat(start));
        let longest = Some(value.len());
        let mut turns = Turns::default();
        turns.hears_as(7, RUN, 1, &Event::Text(text.clone()), knows(longest));
        let ring = &turns.rings[&7];
        assert!(ring.answer_ran_over, "the reply did not run over");
        assert!(ring.answer.len() < text.len(), "the value was not parted");
        assert!(
            ring.answer.len() >= ENTRY_MOST_BYTES + reach(longest),
            "the reply is withheld for its length as written alone"
        );
        let ended = Event::Said(Said::Turn(Turn::Ended));
        turns.hears_as(7, RUN, 2, &ended, knows(longest));

        let read = read_as_cut(&turns);
        assert_eq!(read.entries[0].kind, Kind::Withheld);
    }
}

#[test]
fn at_level_3_a_reply_that_ran_over_with_links_in_it_is_kept_and_cut() {
    use crate::acp::Event;
    let mut turns = Turns::default();
    for at in 1..20 {
        let piece = "see https://example.com/a%20page?b=1&amp;c=2 for more ".repeat(80);
        turns.hears_as(7, RUN, at, &Event::Text(piece), knows(None));
    }
    assert!(
        turns.rings[&7].answer_ran_over,
        "the reply did not run over"
    );
    let ended = Event::Said(Said::Turn(Turn::Ended));
    turns.hears_as(7, RUN, 20, &ended, knows(None));

    let read = read_as_cut(&turns);
    let Kind::Answered { text } = &read.entries[0].kind else {
        panic!("{:?}", read.entries[0].kind);
    };
    assert!(text.starts_with("see https://example.com/a%20page"));
    assert!(text.ends_with(CUT_MARK));
}

#[test]
fn at_level_3_a_reply_parted_by_the_next_turn_beginning_is_withheld() {
    use crate::acp::Event;
    // A second prompt begins a turn before the first one's reply ended: the rest of that reply
    // would be gathered from its middle.
    let began = Event::Said(Said::Turn(Turn::Began));
    let ended = Event::Said(Said::Turn(Turn::Ended));
    let mut turns = Turns::default();
    turns.hears_as(7, RUN, 1, &began, knows(None));
    let head = Event::Text("the first reply's head ".to_owned());
    turns.hears_as(7, RUN, 2, &head, knows(None));
    turns.hears_as(7, RUN, 3, &began, knows(None));
    let tail = Event::Text("and the first reply's tail".to_owned());
    turns.hears_as(7, RUN, 4, &tail, knows(None));
    turns.hears_as(7, RUN, 5, &ended, knows(None));
    let next = Event::Text("The second reply.".to_owned());
    turns.hears_as(7, RUN, 6, &next, knows(None));
    turns.hears_as(7, RUN, 7, &ended, knows(None));

    let read = turns.read(7, RUN).expect("the run's ring");
    assert_eq!(
        read.entries
            .iter()
            .map(|entry| entry.kind.clone())
            .collect::<Vec<_>>(),
        vec![Kind::Withheld, answered("The second reply.")]
    );
}

#[test]
fn a_value_remembered_between_the_two_reads_is_newer_than_the_generation_read() {
    // The other way round, a new generation would vouch for a longest value read before it.
    let value = format!("{}-{}", "between two reads words", "k2v9");
    let known = Known::read_with(|| crate::secrets::seen::remember(&value));

    assert_ne!(known.generation, crate::secrets::seen::generation());
    assert!(known.longest.is_some_and(|longest| longest >= value.len()));
}

#[test]
fn at_level_3_a_reply_is_kept_under_the_generation_read_with_the_longest_value() {
    use crate::acp::Event;
    // A value that starts before the cut and runs on past what was gathered, remembered after
    // what is known was read and before the reply is masked. Built from parts so no line of this
    // file holds it whole.
    let value = format!(
        "{}{}",
        "Jm remembered as it ended ",
        "and more plain words after ".repeat(640)
    );
    let start = ENTRY_MOST_BYTES - CUT_MARK.len() - 1000;
    let stale = knows(None);
    let mut turns = Turns::default();
    let text = Event::Text(format!("{}{value}", "a".repeat(start)));
    turns.hears_as(7, RUN, 1, &text, stale);
    let ring = &turns.rings[&7];
    assert!(ring.answer_ran_over, "the reply did not run over");
    assert!(
        ring.answer.len() < start + value.len(),
        "the value was not parted"
    );
    assert!(
        ring.answer.len() >= ENTRY_MOST_BYTES + reach(stale.longest),
        "the reply is withheld for its length alone"
    );
    crate::secrets::seen::remember(&value);
    let ended = Event::Said(Said::Turn(Turn::Ended));
    turns.hears_as(7, RUN, 2, &ended, stale);

    let read = turns.read(7, RUN).expect("the run's ring");
    assert_eq!(read.entries.len(), 1);
    assert_eq!(read.entries[0].kind, Kind::Withheld);
}

#[test]
fn an_entry_whose_text_ran_over_counts_as_cut_though_its_masks_left_it_short() {
    let under = crate::secrets::seen::generation();
    let mut turns = Turns::default();
    let ring = turns.ring(7, RUN).expect("the run's ring");
    let once_masked = answered("short once masked");
    ring.keep(1, 0, Masked::under(once_masked, under, true));
    ring.keep(
        2,
        0,
        Masked::under(answered("short and whole"), under, false),
    );

    let read = |generation| {
        let read = turns.read_under(7, RUN, generation).expect("the ring");
        read.entries
            .into_iter()
            .map(|entry| entry.kind)
            .collect::<Vec<_>>()
    };
    let whole = answered("short and whole");
    assert_eq!(read(under), [answered("short once masked"), whole.clone()]);
    assert_eq!(read(under + 1), [Kind::Withheld, whole]);
}

#[test]
fn at_level_3_a_reply_with_an_event_missed_is_withheld_and_the_next_reads() {
    use crate::acp::Event;
    let began = Event::Said(Said::Turn(Turn::Began));
    let ended = Event::Said(Said::Turn(Turn::Ended));
    let mut turns = Turns::default();
    turns.hears_as(7, RUN, 1, &began, knows(None));
    let head = Event::Text("the reply's head ".to_owned());
    turns.hears_as(7, RUN, 2, &head, knows(None));
    turns.missed(7, RUN);
    let tail = Event::Text("and its tail".to_owned());
    turns.hears_as(7, RUN, 3, &tail, knows(None));
    turns.hears_as(7, RUN, 4, &ended, knows(None));
    turns.hears_as(7, RUN, 5, &began, knows(None));
    let next = Event::Text("The second reply.".to_owned());
    turns.hears_as(7, RUN, 6, &next, knows(None));
    turns.hears_as(7, RUN, 7, &ended, knows(None));

    let read = turns.read(7, RUN).expect("the run's ring");
    let kinds: Vec<Kind> = read.entries.into_iter().map(|entry| entry.kind).collect();
    assert_eq!(kinds, [Kind::Withheld, answered("The second reply.")]);
}

#[test]
fn at_level_3_a_reply_whose_first_piece_was_missed_is_withheld() {
    use crate::acp::Event;
    // Nothing of the reply was heard yet, and its turn's beginning may be what was missed.
    let mut turns = Turns::default();
    turns.missed(7, RUN);
    let began = Event::Said(Said::Turn(Turn::Began));
    turns.hears_as(7, RUN, 1, &began, knows(None));
    let tail = Event::Text("only the reply's tail".to_owned());
    turns.hears_as(7, RUN, 2, &tail, knows(None));
    let ended = Event::Said(Said::Turn(Turn::Ended));
    turns.hears_as(7, RUN, 3, &ended, knows(None));

    let read = turns.read(7, RUN).expect("the run's ring");
    let kinds: Vec<Kind> = read.entries.into_iter().map(|entry| entry.kind).collect();
    assert_eq!(kinds, [Kind::Withheld]);
}

#[test]
fn something_missed_of_a_chat_that_closed_or_a_run_it_moved_past_is_ignored() {
    let mut turns = Turns::default();
    turns.keeps(7, RUN, 1, answered("first run"));
    turns.keeps(7, "run-b", 2, answered("second run"));
    turns.missed(7, RUN);
    assert!(!turns.rings[&7].answer_parted);
    turns.forget(7);
    turns.missed(7, "run-b");
    assert!(turns.rings.is_empty());
}

#[test]
fn a_cut_entry_is_withheld_once_a_value_is_remembered_after_it_was_cut() {
    // What the cut took is gone, so the kept end could be the head of the value remembered
    // later, which a mask at read could no longer find whole.
    let head = "Wv later remembered head";
    let tail = "and its tail that runs on past the cut 3d";
    let start = ENTRY_MOST_BYTES - CUT_MARK.len() - head.len();
    let mut turns = Turns::default();
    turns.keeps(
        7,
        RUN,
        1,
        answered(&format!("{}{head}-{tail}", "a".repeat(start))),
    );
    turns.keeps(7, RUN, 2, answered("short and whole"));
    let kept = texts(&turns.read(7, RUN).expect("the run's ring"));
    assert!(
        kept[0].ends_with(&format!("{head}{CUT_MARK}")),
        "not cut at the head"
    );
    crate::secrets::seen::remember(&format!("{head}-{tail}"));

    let read = turns.read(7, RUN).expect("the run's ring");
    let kinds: Vec<Kind> = read.entries.into_iter().map(|entry| entry.kind).collect();
    assert_eq!(kinds, [Kind::Withheld, answered("short and whole")]);
}

#[test]
fn an_entry_cut_again_when_it_changes_carries_one_cut_mark() {
    let mut turns = Turns::default();
    turns.keeps(
        7,
        RUN,
        1,
        Kind::Ask {
            ask: "ask-1".to_owned(),
            title: "t".repeat(ENTRY_MOST_BYTES),
            outcome: None,
        },
    );
    turns.ask_ended(7, "ask-1", &Masked::ask_ended("allowed"));

    let read = read_as_cut(&turns);
    let Kind::Ask { title, outcome, .. } = &read.entries[0].kind else {
        panic!("{:?}", read.entries[0].kind);
    };
    assert_eq!(title.matches(CUT_MARK).count(), 1);
    assert!(title.ends_with(CUT_MARK));
    assert!(title.len() <= ENTRY_MOST_BYTES / 3, "{}", title.len());
    assert_eq!(outcome.as_deref(), Some("allowed"));
}

#[test]
fn a_command_is_kept_on_one_line() {
    let mut turns = Turns::default();
    turns.keeps(
        7,
        RUN,
        1,
        Kind::Ran {
            line: "cargo build \\\n  --release\r\nmake".to_owned(),
            exit: Some(0),
            failed: false,
        },
    );

    // It counts as cut, so it is read as what is remembered stood when it was kept.
    let read = read_as_cut(&turns);
    assert_eq!(texts(&read), ["cargo build \\   --release make"]);
}

#[test]
fn a_value_of_several_lines_remembered_after_a_command_was_put_on_one_line_shows_no_part_of_it() {
    let head = "Cj first line of a value";
    let value = format!("{head}\nand its second");
    let mut turns = Turns::default();
    let command = Kind::Ran {
        line: format!("deploy --as '{value}'"),
        exit: Some(0),
        failed: false,
    };
    turns.keeps(7, RUN, 1, command);
    let on_one_line = format!("deploy --as '{head} and its second'");
    assert_eq!(texts(&read_as_cut(&turns)), [on_one_line]);

    crate::secrets::seen::remember(&value);
    assert_eq!(kinds(&turns), [Kind::Withheld]);
}

#[test]
fn at_level_3_the_prompt_sent_before_its_turn_began_is_kept_in_that_turn() {
    use crate::acp::Event;
    let mut turns = Turns::default();
    turns.prompted(7, RUN, 1, asks("First"));
    turns.hears(7, RUN, 2, &whole(Event::Said(Said::Turn(Turn::Began))));
    turns.hears(7, RUN, 3, &whole(Event::Text("One.".to_owned())));
    turns.hears(7, RUN, 4, &whole(Event::Said(Said::Turn(Turn::Ended))));
    turns.prompted(7, RUN, 5, asks("Second"));
    turns.hears(7, RUN, 6, &whole(Event::Said(Said::Turn(Turn::Began))));

    let read = turns.read(7, RUN).expect("the run's ring");
    let turns: Vec<u32> = read.entries.iter().map(|entry| entry.turn).collect();
    assert_eq!(turns, [1, 1, 2]);
}

#[test]
fn no_debug_print_of_the_record_shows_its_words() {
    use crate::acp::Event;
    let words = "debug print words q4";
    let ended = || TaskEnded {
        outcome: words.to_owned(),
        says: Some(words.to_owned()),
    };
    let mut turns = Turns::default();
    for kind in [
        Kind::Sent {
            text: words.to_owned(),
            by: SentBy::Phone,
            action: Some("act-1".to_owned()),
            state: Delivery::Waiting,
        },
        Kind::Asked {
            text: words.to_owned(),
        },
        Kind::Ran {
            line: words.to_owned(),
            exit: Some(1),
            failed: true,
        },
        answered(words),
        Kind::Ask {
            ask: words.to_owned(),
            title: words.to_owned(),
            outcome: Some(words.to_owned()),
        },
        Kind::Task {
            chat: 8,
            name: words.to_owned(),
            ended: Some(ended()),
        },
    ] {
        turns.keeps(7, RUN, 1, kind);
    }
    turns.hears(7, RUN, 2, &whole(Event::Text(words.to_owned())));
    let read = turns.read(7, RUN).expect("the run's ring");
    assert_eq!(read.entries.len(), 6);
    let mut ledger = Ledger::default();
    ledger.keep_turns(|turns| turns.keeps(7, RUN, 1, answered(words)));

    for shown in [
        format!("{turns:?}"),
        format!("{read:?}"),
        format!("{ledger:?}"),
        format!("{:?}", ended()),
    ] {
        assert!(!shown.contains("debug print"), "{shown}");
    }
}

#[test]
fn the_ledger_reaches_the_turn_record_only_to_keep_read_and_forget_it() {
    // Display only (ADR 0076): nothing else in the ledger may read the record to decide by it.
    let source = include_str!("../dispatched.rs");
    let mut within: Option<&str> = None;
    let mut reached = Vec::new();
    for line in source.lines() {
        let line = line.trim_start();
        if line.starts_with("//") {
            continue;
        }
        if let Some((before, after)) = line.split_once("fn ")
            && [
                "",
                "pub ",
                "pub(crate) ",
                "pub(super) ",
                "const ",
                "pub const ",
            ]
            .contains(&before)
        {
            within = after.split(['(', '<']).next();
        }
        if line.contains(".turns") {
            reached.push(within.unwrap_or("outside any function"));
        }
    }
    assert_eq!(
        reached,
        ["keep_turns", "read_turns", "follow_turns", "forget"]
    );
    assert!(
        !source.contains("pub turns"),
        "the turn record is a field others reach"
    );
}

#[test]
fn at_level_3_an_event_dropped_mid_reply_leaves_that_reply_withheld_and_no_other() {
    use crate::acp::Event;
    // The older reply is whole: the event dropped after it says nothing against it.
    let began = || Event::Said(Said::Turn(Turn::Began));
    let ended = || Event::Said(Said::Turn(Turn::Ended));
    let text = |text: &str| Event::Text(text.to_owned());
    let mut turns = Turns::default();
    for (dropped, event) in [
        (0, began()),
        (0, text("The first reply.")),
        (0, ended()),
        (0, began()),
        (0, text("the second reply's head ")),
        (1, text("and its tail")),
        (1, ended()),
        (1, began()),
        (1, text("The third reply.")),
        (1, ended()),
    ] {
        turns.hears(7, RUN, 1, &after_dropped(dropped, event));
    }

    assert_eq!(
        kinds(&turns),
        [
            answered("The first reply."),
            Kind::Withheld,
            answered("The third reply."),
        ]
    );
}

#[test]
fn at_level_3_a_reply_whose_turns_end_was_dropped_is_withheld_as_the_chat_ends() {
    use crate::acp::Event;
    let mut turns = Turns::default();
    turns.hears(7, RUN, 1, &whole(Event::Said(Said::Turn(Turn::Began))));
    turns.hears(7, RUN, 2, &whole(Event::Text("a head".to_owned())));
    turns.hears(7, RUN, 3, &after_dropped(2, Event::Ended));
    assert_eq!(kinds(&turns), [Kind::Withheld]);
}

#[test]
fn at_level_3_nothing_of_a_reply_under_way_is_held_once_the_chat_ends() {
    use crate::acp::Event;
    let mut turns = Turns::default();
    turns.hears(7, RUN, 1, &whole(Event::Said(Said::Turn(Turn::Began))));
    turns.hears(7, RUN, 2, &whole(Event::Text("before a call".to_owned())));
    turns.hears(7, RUN, 3, &whole(a_tool_call("Read a file")));
    turns.hears(7, RUN, 4, &whole(Event::Text("half a rep".to_owned())));
    let held = |turns: &Turns| {
        let ring = &turns.rings[&7];
        [&ring.answer, &ring.answer_after, &ring.answer_tail].map(String::len)
    };
    assert!(held(&turns).iter().all(|bytes| *bytes > 0), "gathered");

    turns.hears(7, RUN, 5, &whole(Event::Ended));
    assert_eq!(held(&turns), [0, 0, 0]);
    assert_eq!(kinds(&turns), [ran("Read a file")]);
}

#[test]
fn at_level_3_the_final_message_is_the_last_text_of_the_turn() {
    use crate::acp::Event;
    let long = "Looking at it. ".repeat(2 * ENTRY_MOST_BYTES / 15);
    let mut turns = Turns::default();
    turns.hears(7, RUN, 1, &whole(Event::Said(Said::Turn(Turn::Began))));
    turns.hears(7, RUN, 2, &whole(Event::Text(long)));
    turns.hears(7, RUN, 3, &whole(a_tool_call("Read a file")));
    turns.hears(7, RUN, 4, &whole(Event::Text("It ".to_owned())));
    turns.hears(7, RUN, 5, &whole(Event::Text("builds.".to_owned())));
    // A tool call no text follows begins no message.
    turns.hears(7, RUN, 6, &whole(a_tool_call("Tidy up")));
    turns.hears(7, RUN, 7, &whole(Event::Said(Said::Turn(Turn::Ended))));
    let read = read_as_cut(&turns);
    assert_eq!(
        read.entries
            .into_iter()
            .map(|entry| entry.kind)
            .collect::<Vec<_>>(),
        [ran("Read a file"), ran("Tidy up"), answered("It builds.")]
    );
    // Text before it was let go of, so it is vouched for only against what was known then.
    let now = turns.rings[&7]
        .held
        .iter()
        .find_map(|held| held.cut_under)
        .expect("it counts as cut");
    let later = turns.read_under(7, RUN, now + 1).expect("the run's ring");
    assert_eq!(
        later.entries.last().map(|entry| &entry.kind),
        Some(&Kind::Withheld)
    );
}

#[test]
fn at_level_3_a_value_that_runs_into_the_final_message_from_the_text_before_is_withheld() {
    use crate::acp::Event;
    let value = format!("{}-{}", "parted by a tool call", "w2v9");
    crate::secrets::seen::remember(&value);
    let (head, tail) = value.split_at(12);
    let mut turns = Turns::default();
    turns.hears(7, RUN, 1, &whole(Event::Text(format!("It is {head}"))));
    turns.hears(7, RUN, 2, &whole(a_tool_call("Read a file")));
    turns.hears(7, RUN, 3, &whole(Event::Text(format!("{tail}, as asked."))));
    turns.hears(7, RUN, 4, &whole(Event::Said(Said::Turn(Turn::Ended))));
    assert_eq!(kinds(&turns), [ran("Read a file"), Kind::Withheld]);
}

#[test]
fn at_level_3_a_long_spelling_of_a_value_that_runs_into_the_final_message_is_withheld() {
    use crate::acp::Event;
    let value = "spelled before a tool call 8r3d";
    crate::secrets::seen::remember(value);
    let (head, tail) = value.split_at(12);
    let spelled: String = head
        .chars()
        .map(|one| format!("&#{:0>900};", u32::from(one)))
        .collect();
    let knows = knows(Some(value.len()));
    assert!(spelled.len() > reach(knows.longest), "it is within reach");
    let mut turns = Turns::default();
    turns.hears_as(7, RUN, 1, &Event::Text(format!("It is {spelled}")), knows);
    turns.hears_as(7, RUN, 2, &a_tool_call("Read a file"), knows);
    turns.hears_as(7, RUN, 3, &Event::Text(format!("{tail}, as asked.")), knows);
    let ended = Event::Said(Said::Turn(Turn::Ended));
    turns.hears_as(7, RUN, 4, &ended, knows);
    assert_eq!(kinds(&turns), [ran("Read a file"), Kind::Withheld]);
}

#[test]
fn the_text_before_a_message_is_cut_to_what_reaches_it() {
    let mut before = "a".repeat(GATHER_MOST);
    assert!(keep_what_reaches(&mut before, Some(20)));
    assert_eq!(before.len(), reach(Some(20)));
}

#[test]
fn the_text_before_a_message_is_cut_to_what_reaches_it_as_the_masks_read_it() {
    for one in ["a\u{200B}", "a\r\n", "a\u{3000}"] {
        let mut before = one.repeat(GATHER_MOST / one.len() / 2);
        let all = before.len();
        assert!(keep_what_reaches(&mut before, Some(20)));
        assert!(before.len() < all, "it was not cut: {one:?}");
        let read = before.replace("\r\n", "\n").replace('\u{200B}', "");
        assert!(read.chars().count() >= reach(Some(20)), "{one:?}");
    }
}

/// A made-up key's first and last line, built in halves so no scanner takes this file for a key,
/// and a line of its body.
fn a_keys_lines() -> [String; 3] {
    let edge = |which: &str| ["-----", which, " PRIVATE", " KEY-----"].concat();
    let line = "TWFkZSB1cCBrZXkgYm9keSBsaW5l\n";
    [edge("BEGIN"), edge("END"), line.to_owned()]
}

/// What is kept of a turn that says `before`, calls a tool, and ends on `message`.
fn kept_of(before: String, message: String) -> Vec<Kind> {
    use crate::acp::Event;
    let mut turns = Turns::default();
    turns.hears_as(7, RUN, 1, &Event::Text(before), knows(None));
    turns.hears_as(7, RUN, 2, &a_tool_call("Read a file"), knows(None));
    turns.hears_as(7, RUN, 3, &Event::Text(message), knows(None));
    let ended = Event::Said(Said::Turn(Turn::Ended));
    turns.hears_as(7, RUN, 4, &ended, knows(None));
    let read = read_as_cut(&turns);
    read.entries.into_iter().map(|entry| entry.kind).collect()
}

#[test]
fn at_level_3_a_message_that_goes_on_with_a_key_begun_far_before_it_is_withheld() {
    let [begin, _, line] = a_keys_lines();
    let before = format!("{begin}\n{}", line.repeat(2 * SHAPE_REACH / line.len()));
    assert!(before.len() - begin.len() > SHAPE_REACH, "it is in reach");
    assert_eq!(
        kept_of(before, line.repeat(3)),
        [ran("Read a file"), Kind::Withheld]
    );
}

#[test]
fn at_level_3_a_message_after_a_whole_key_or_one_that_ends_it_is_kept() {
    let [begin, end, line] = a_keys_lines();
    let open = format!("{begin}\n{}", line.repeat(2 * SHAPE_REACH / line.len()));
    assert_eq!(
        kept_of(format!("{open}{end}\n"), "It is done.".to_owned()),
        [ran("Read a file"), answered("It is done.")]
    );
    assert_eq!(
        kept_of(open, format!("{line}{end}\nIt is done.")),
        [ran("Read a file"), answered("***\n***\nIt is done.")]
    );
}

#[test]
fn the_text_before_a_message_does_not_reach_where_a_value_is_longer_than_is_gathered() {
    let mut before = "a short text".to_owned();
    assert!(keep_what_reaches(&mut before, Some(20)));
    assert!(!keep_what_reaches(&mut before, Some(GATHER_MOST)));
    assert!(!keep_what_reaches(&mut before, Some(usize::MAX)));
}

#[test]
fn the_text_before_a_message_that_was_cut_and_reads_shorter_than_the_reach_does_not_reach() {
    // 1024 bytes to a character, so all that is gathered reads as 64 of them.
    let one = format!("&#{:0>1021};", u32::from('A'));
    let mut cut = one.repeat(GATHER_MOST / one.len());
    assert_eq!(cut.len(), GATHER_MOST);
    assert!(!keep_what_reaches(&mut cut, None));
    // One that was not cut is all there is, however short.
    let mut whole = one.repeat(GATHER_MOST / one.len() - 1);
    let all = whole.clone();
    assert!(keep_what_reaches(&mut whole, None));
    assert!(whole == all, "it was cut");
}

#[test]
fn the_text_before_a_message_that_cannot_be_counted_is_kept_whole_and_does_not_reach_once_cut() {
    for backslash in ["\\", "%5C"] {
        let mut whole = format!("{backslash}{}", "a".repeat(8 * SHAPE_REACH));
        let all = whole.clone();
        assert!(keep_what_reaches(&mut whole, None));
        assert!(whole == all, "it was cut: {backslash}");
        let mut cut = format!("{backslash}{}", "a".repeat(GATHER_MOST - backslash.len()));
        assert_eq!(cut.len(), GATHER_MOST);
        assert!(!keep_what_reaches(&mut cut, None), "{backslash}");
    }
}

#[test]
fn a_text_a_hook_cut_is_withheld_where_a_value_could_run_past_its_end() {
    // Masked, so much of it goes that what is left ends where the hook cut it.
    let value = format!("{}-{}", "x".repeat(3000), "cut by the hook 5t");
    crate::secrets::seen::remember(&value);
    let text = format!(
        "{value} {value} {value} the rest, and then the head of {}",
        &value[..200]
    );
    let mut turns = Turns::default();
    turns.keep(7, RUN, 1, Masked::may_be_cut(answered(&text), true));
    turns.prompted(7, RUN, 2, Masked::may_be_cut(Kind::Asked { text }, true));
    turns.keep(7, RUN, 3, Masked::may_be_cut(answered("whole"), false));
    assert_eq!(
        kinds(&turns),
        [Kind::Withheld, Kind::Withheld, answered("whole")]
    );
}

#[test]
fn a_message_that_never_reached_the_chat_is_not_kept_as_sent() {
    let mut turns = Turns::default();
    let sent = |turns: &mut Turns, text: &str, number: u32| {
        let message = Masked::sent(text.to_owned(), SentBy::Phone, None);
        turns.sent(7, RUN, 1, message, Some(number)).expect("kept")
    };
    sent(&mut turns, "first", 1);
    turns.phone_read(7, &[1]);
    let second = sent(&mut turns, "second", 2);
    turns.not_sent(7, RUN, second);
    assert_eq!(texts(&turns.read(7, RUN).expect("ring")), ["first"]);

    sent(&mut turns, "third", 3);
    sent(&mut turns, "fourth", 4);
    turns.none_sent(7);
    assert_eq!(texts(&turns.read(7, RUN).expect("ring")), ["first"]);
    assert_eq!(turns.rings[&7].bytes, "first".len());
}

#[test]
fn a_message_taken_back_after_a_turn_began_does_not_read_as_delivered() {
    // Another turn began while it waited, and it was then taken back unread.
    let mut turns = Turns::default();
    let message = Masked::sent("go on".to_owned(), SentBy::Phone, None);
    let id = turns.sent(7, RUN, 1, message, Some(1)).expect("kept");
    turns.turn_began(7, RUN);
    let [Kind::Sent { state, .. }] = &kinds(&turns)[..] else {
        panic!("one message sent");
    };
    assert_eq!(*state, Delivery::Waiting, "no hook read it");

    turns.not_sent(7, RUN, id);
    assert_eq!(kinds(&turns), []);
    assert_eq!(turns.rings[&7].bytes, 0);
}

#[test]
fn a_phone_s_message_no_turn_read_goes_once_a_later_line_is_not_taken() {
    // A turn began and its hook never read the message, which the phone was told may still come.
    // The next line typed for it is not taken, and the ledger takes the message back.
    let mut ledger = Ledger::default();
    let number = ledger.from_a_phone(7, "go on".to_owned());
    ledger.keep_turns(|turns| {
        let message = Masked::sent("go on".to_owned(), SentBy::Phone, None);
        turns.sent(7, RUN, 1, message, Some(number));
    });
    ledger.line_typed(7);
    ledger.turn_began(7);
    ledger.keep_turns(|turns| turns.turn_began(7, RUN));
    assert!(ledger.talk.holds(7, number), "no hook read it");

    ledger.line_typed(7);
    assert!(ledger.line_not_taken(7), "a line was waited on");
    ledger.keep_turns(|turns| turns.none_sent(7));
    assert!(!ledger.talk.holds(7, number), "it was taken back");
    assert_eq!(kinds(&ledger.turns), []);
}

/// A report whose first line ends inside `value`: purlis's own, made from a last message longer
/// than a report may be, whose middle it cut out.
fn a_report_cut_inside(value: &str) -> String {
    let before = "a".repeat(crate::handoff::MOST_REPORT_BYTES / 4 - 30);
    let last = format!("{before}{value}{}", " or b".repeat(1000));
    crate::handback::last_message_summary(Some(&last))
}

/// What `words` keep of how a task ended.
fn said_at_its_end(words: &Masked) -> Option<&str> {
    match &words.kind {
        Kind::Task {
            ended: Some(ended), ..
        } => ended.says.as_deref(),
        other => panic!("how a task ended, not {other:?}"),
    }
}

#[test]
fn a_report_whose_middle_was_cut_out_where_its_first_line_ends_is_kept_without_that_line() {
    // Built from parts so no line of this file holds the value whole.
    let head = "Vt remembered early";
    let value = format!("{head}{}", " and its many words".repeat(4));
    let report = a_report_cut_inside(&value);
    assert!(
        report.contains(head) && !report.contains(&value),
        "the cut parts the value"
    );
    assert!(crate::handback::may_have_lost_its_middle(&report));
    // The report was made before the value was remembered, and is kept after.
    crate::secrets::seen::remember(&value);
    let words = Masked::task_reported("done".to_owned(), &report);
    assert_eq!(said_at_its_end(&words), None);
    // Whatever is remembered: the line ends inside something.
    let words = Masked::task_reported_as("done".to_owned(), &report, knows(None));
    assert_eq!(said_at_its_end(&words), None);
}

#[test]
fn a_report_s_first_line_is_kept_where_no_value_reaches_from_it_to_where_its_middle_was_cut() {
    let last = format!("Deployed.\n{}", "It is up. ".repeat(1000));
    let report = crate::handback::last_message_summary(Some(&last));
    assert!(crate::handback::may_have_lost_its_middle(&report));
    let says = |longest| {
        let words = Masked::task_reported_as("done".to_owned(), &report, knows(longest));
        said_at_its_end(&words).map(str::to_owned)
    };
    assert_eq!(says(None).as_deref(), Some("Deployed."));
    assert_eq!(says(Some(100)).as_deref(), Some("Deployed."));
    // One of several lines may start in the first and run past the cut.
    assert_eq!(says(Some(crate::handoff::MOST_REPORT_BYTES)), None);
}

#[test]
fn a_value_that_runs_past_a_report_s_first_line_shows_no_part_of_it_once_remembered() {
    let head = "Wm first line of a value";
    let value = format!("{head}\nand its second");
    let mut turns = Turns::default();
    turns.keeps(7, RUN, 1, a_task("deploy"));
    let report = format!("It is {value}.");
    turns.task_ended(7, 8, &Masked::task_reported("done".to_owned(), &report));
    assert!(texts(&read_as_cut(&turns))[0].contains(head), "it is shown");

    crate::secrets::seen::remember(&value);
    assert_eq!(kinds(&turns), [Kind::Withheld]);
}

#[test]
fn a_value_remembered_while_a_task_ran_does_not_withhold_the_first_line_of_its_report() {
    // The task's name was masked before the value was known, and was not cut: only the report's
    // line was, and it was masked with the value known.
    let mut turns = Turns::default();
    turns.keeps(7, RUN, 1, a_task("deploy"));
    crate::secrets::seen::remember(&["Xn", "known before the report"].concat());
    let words = Masked::task_reported("done".to_owned(), "Deployed.\nAll of it.");
    let under = words.under;
    turns.task_ended(7, 8, &words);
    let read = turns.read_under(7, RUN, under).expect("the run's ring");
    assert_eq!(texts(&read), ["deploy done Deployed."]);
}

/// Task 8, named `name`, still running.
fn a_task(name: &str) -> Kind {
    Kind::Task {
        chat: 8,
        name: name.to_owned(),
        ended: None,
    }
}

#[test]
fn a_withheld_ask_is_kept_once_however_often_it_is_said_to_wait() {
    let mut turns = Turns::default();
    let withheld = Masked::of(Kind::Withheld);
    for at in 1..=3 {
        turns.asked(7, RUN, at, "ask-1", withheld.clone());
    }
    turns.asked(7, RUN, 4, "ask-2", withheld);
    assert_eq!(
        kinds(&turns),
        [Kind::Withheld, Kind::Withheld],
        "one for each ask"
    );
}

#[test]
fn an_ask_withheld_as_it_changed_is_not_kept_again() {
    let mut turns = Turns::default();
    let ask = Masked::of(Kind::Ask {
        ask: "ask-1".to_owned(),
        title: "Run ls".to_owned(),
        outcome: None,
    });
    turns.asked(7, RUN, 1, "ask-1", ask.clone());
    turns.ask_ended(7, "ask-1", &Masked::of(Kind::Withheld));
    assert_eq!(kinds(&turns), [Kind::Withheld], "it is withheld now");
    turns.asked(7, RUN, 2, "ask-1", ask);
    assert_eq!(kinds(&turns), [Kind::Withheld]);
}

#[test]
fn a_value_remembered_after_an_entry_was_kept_is_not_parted_when_the_entry_changes() {
    // How the ask ended leaves its title less room, so the title is cut where it was whole.
    let head = "Rk remembered before the answer";
    let value = format!(
        "{head}-{}",
        "and the rest of it, longer than the mark a cut leaves 8w"
    );
    let room = ENTRY_MOST_BYTES / 3 - CUT_MARK.len() - head.len();
    let title = format!("{}{value}", "a".repeat(room));
    let mut turns = Turns::default();
    turns.keeps(
        7,
        RUN,
        1,
        Kind::Ask {
            ask: "ask-1".to_owned(),
            title: title.clone(),
            outcome: None,
        },
    );
    assert_eq!(turns.rings[&7].held[0].cut_under, None, "kept whole");
    crate::secrets::seen::remember(&value);
    turns.ask_ended(7, "ask-1", &Masked::ask_ended("allowed"));

    let Kind::Ask { title: cut, .. } = &turns.rings[&7].held[0].entry.kind else {
        panic!("an ask");
    };
    assert!(cut.len() < title.len(), "the answer cut the title");
    assert_eq!(kinds(&turns), [Kind::Withheld]);
}

#[test]
fn a_value_remembered_between_a_text_being_masked_and_kept_is_not_shown() {
    // The record is let go while a text is masked, so a value may be remembered in between.
    let head = "Zb remembered in between";
    let value = format!(
        "{head}-{}",
        "and the rest of it, longer than the mark a cut leaves 4n"
    );
    let room = ENTRY_MOST_BYTES - CUT_MARK.len() - head.len();
    let whole = Masked::of(answered(&format!("it is {value}")));
    let cut = Masked::of(answered(&format!("{}{value}", "a".repeat(room))));
    assert!(!whole.cut && cut.cut, "one whole, one cut");
    crate::secrets::seen::remember(&value);
    let mut turns = Turns::default();
    turns.keep(7, RUN, 1, whole);
    turns.keep(7, RUN, 2, cut);

    let masked = format!("it is {}", crate::secrets::forphone::MASK);
    assert_eq!(kinds(&turns), [answered(&masked), Kind::Withheld]);
}

#[test]
fn an_ask_is_kept_once_and_ends_when_it_no_longer_waits() {
    let mut turns = Turns::default();
    let ask = |ask: &str, title: &str, outcome: Option<&str>| Kind::Ask {
        ask: ask.to_owned(),
        title: title.to_owned(),
        outcome: outcome.map(str::to_owned),
    };
    turns.asked(7, RUN, 1, "ask-1", Masked::of(ask("ask-1", "Run ls", None)));
    turns.asked(7, RUN, 2, "ask-1", Masked::of(ask("ask-1", "Run ls", None)));
    turns.asked(
        7,
        RUN,
        3,
        "ask-2",
        Masked::of(ask("ask-2", "Run pwd", None)),
    );
    turns.asks_no_longer_wait(
        |chat, ask| chat == 7 && ask == "ask-2",
        &Masked::ask_ended("gone"),
    );
    assert_eq!(
        kinds(&turns),
        [
            ask("ask-1", "Run ls", Some("gone")),
            ask("ask-2", "Run pwd", None),
        ]
    );
    // What it was answered is known a moment later, and stands.
    turns.ask_ended(7, "ask-1", &Masked::ask_ended("Allow once"));
    assert_eq!(kinds(&turns)[0], ask("ask-1", "Run ls", Some("Allow once")));
}

#[test]
fn a_task_started_again_ends_under_its_new_number_and_a_close_says_nothing_over_its_report() {
    let mut turns = Turns::default();
    let task = |chat: u32| Kind::Task {
        chat,
        name: "deploy".to_owned(),
        ended: None,
    };
    turns.keeps(7, RUN, 1, task(8));
    turns.keeps(7, RUN, 2, task(9));
    turns.task_followed(8, 12);
    let done = TaskEnded {
        outcome: "done".to_owned(),
        says: None,
    };
    turns.task_ended(7, 12, &Masked::task_ended(done));
    let closed = Masked::task_ended(TaskEnded {
        outcome: "closed".to_owned(),
        says: None,
    });
    turns.task_closed(7, 12, &closed);
    turns.task_closed(7, 9, &closed);
    let outcomes: Vec<_> = kinds(&turns)
        .into_iter()
        .map(|kind| match kind {
            Kind::Task { chat, ended, .. } => (chat, ended.map(|ended| ended.outcome)),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(
        outcomes,
        [
            (12, Some("done".to_owned())),
            (9, Some("closed".to_owned()))
        ]
    );
}

/// The ids of the page `page` of chat 7's run, the one to read before for older ones, and whether
/// the ring holds its start.
fn page_of(turns: &Turns, page: Page) -> (Vec<u64>, Option<u64>, bool) {
    let read = turns.take(7, RUN, page).expect("the run's ring").masked();
    let ids = read.entries.iter().map(|entry| entry.id).collect();
    (ids, read.earlier, read.from_start)
}

/// A ring of `count` short answers, their ids from 1.
fn a_ring_of(count: u64) -> Turns {
    let mut turns = Turns::default();
    for at in 1..=count {
        turns.keeps(7, RUN, at, answered(&format!("message {at}")));
    }
    turns
}

#[test]
fn a_page_is_the_newest_50_entries_and_names_the_one_to_read_before() {
    let turns = a_ring_of(120);
    assert_eq!(
        page_of(&turns, Page::Newest),
        ((71..=120).collect(), Some(71), true)
    );
    assert_eq!(
        page_of(&turns, Page::Before(71)),
        ((21..=70).collect(), Some(21), true)
    );
    assert_eq!(
        page_of(&turns, Page::Before(21)),
        ((1..=20).collect(), None, true),
        "nothing older is held"
    );
}

#[test]
fn a_page_after_an_entry_starts_at_the_next_one_and_leaves_none_out() {
    let turns = a_ring_of(120);
    assert_eq!(
        page_of(&turns, Page::After(10)),
        ((11..=60).collect(), Some(11), true)
    );
    assert_eq!(
        page_of(&turns, Page::After(110)),
        ((111..=120).collect(), Some(111), true)
    );
    assert_eq!(page_of(&turns, Page::After(120)), (Vec::new(), None, true));
    assert_eq!(
        page_of(&turns, Page::After(u64::MAX)),
        (Vec::new(), None, true)
    );
    assert_eq!(page_of(&turns, Page::Before(0)), (Vec::new(), None, true));
}

#[test]
fn a_page_past_what_was_dropped_says_it_is_not_from_the_start() {
    let turns = a_ring_of(ENTRIES_KEPT as u64 + 10);
    assert_eq!(
        page_of(&turns, Page::Before(13)),
        (vec![11, 12], None, false)
    );
}

#[test]
fn a_page_holds_at_most_64_kib_of_text() {
    let mut turns = Turns::default();
    for at in 1..=20 {
        turns.keeps(7, RUN, at, answered(&"a".repeat(ENTRY_MOST_BYTES)));
    }
    let most = (PAGE_MOST_BYTES / ENTRY_MOST_BYTES) as u64;
    assert_eq!(
        page_of(&turns, Page::Newest),
        ((21 - most..=20).collect(), Some(21 - most), true)
    );
    assert_eq!(
        page_of(&turns, Page::After(2)),
        ((3..3 + most).collect(), Some(3), true)
    );
}

#[test]
fn a_value_remembered_after_a_page_was_taken_is_masked_in_it() {
    let value = format!("{}-{}", "taken page words", "h2v9");
    let mut turns = Turns::default();
    turns.keeps(7, RUN, 1, answered(&format!("the key is {value}")));
    let taken = turns.take(7, RUN, Page::Newest).expect("the run's ring");
    assert!(!format!("{taken:?}").contains(&value), "{taken:?}");
    crate::secrets::seen::remember(&value);

    assert_eq!(
        taken.masked().entries[0].kind,
        answered(&format!("the key is {}", crate::secrets::forphone::MASK))
    );
}

#[test]
fn an_entry_cut_before_a_value_was_remembered_while_its_page_was_masked_is_withheld() {
    let mut turns = Turns::default();
    turns.keeps(7, RUN, 1, answered(&"a".repeat(ENTRY_MOST_BYTES + 1)));
    let under = turns.rings[&7].held[0].cut_under.expect("it was cut");
    let taken = || turns.take(7, RUN, Page::Newest).expect("the run's ring");

    let same = taken().masked_under(|| under);
    let moved = taken().masked_under(|| under + 1);

    assert!(matches!(same.entries[0].kind, Kind::Answered { .. }));
    assert_eq!(moved.entries[0].kind, Kind::Withheld);
}

/// What a reader holds of chat 7's run, as a phone that follows it does: its entries by their ids,
/// and its cursor.
#[derive(Default)]
struct Reader {
    held: std::collections::BTreeMap<u64, Entry>,
    cursor: Option<Cursor>,
    /// The oldest entry of the page it last started from: it holds all from there on, and of those
    /// before it only what changed since.
    from: u64,
}

impl Reader {
    /// Reads on from its cursor, as though `generation` were what is remembered, and says whether it
    /// had to start again.
    fn reads(&mut self, turns: &mut Turns, generation: u64) -> bool {
        let mut taken = turns
            .take_followed_under(7, RUN, self.cursor.as_ref(), generation)
            .expect("the run's ring");
        // What the test's process really remembers may have moved, and `generation` not.
        taken.taken = taken.taken.unread();
        let until = Instant::now() + std::time::Duration::from_secs(60);
        let Batch::Whole(Followed { starts, read }) = taken.masked_under(|| generation, until)
        else {
            panic!("nothing was learned, and there was time");
        };
        if starts {
            self.held.clear();
            self.from = read.entries.first().map_or(0, |entry| entry.id);
        }
        for entry in read.entries {
            self.held.insert(entry.id, entry);
        }
        self.cursor = Some(read.cursor);
        starts
    }
}

/// The kind of what a phone's message `text` is kept as, sent by the action `action`.
fn from_a_phone(text: &str, action: &str) -> Masked {
    Masked::sent(text.to_owned(), SentBy::Phone, Some(action.to_owned()))
}

fn an_ask(ask: &str) -> Masked {
    Masked::of(Kind::Ask {
        ask: ask.to_owned(),
        title: "May it?".to_owned(),
        outcome: None,
    })
}

fn a_task_of(chat: u32) -> Kind {
    Kind::Task {
        chat,
        name: "A task".to_owned(),
        ended: None,
    }
}

fn a_task_that_ended(outcome: &str) -> Masked {
    Masked::task_ended(TaskEnded {
        outcome: outcome.to_owned(),
        says: None,
    })
}

#[test]
fn every_path_that_changes_an_entry_moves_the_count() {
    type Change = fn(&mut Turns);
    let changes: [(&str, Change); 14] = [
        ("an entry is kept", |turns| {
            turns.keeps(7, RUN, 1, answered("a"));
        }),
        ("a prompt", |turns| turns.prompted(7, RUN, 1, asks("go"))),
        ("a phone's message", |turns| {
            turns.sent(7, RUN, 1, from_a_phone("go on", "A1"), Some(4));
        }),
        ("the hook reads it", |turns| turns.phone_read(7, &[4])),
        ("purlis's own line", |turns| {
            let line = Masked::sent("a line".to_owned(), SentBy::Purlis, None);
            turns.sent(7, RUN, 1, line, None);
        }),
        ("a turn takes it", |turns| turns.turn_began(7, RUN)),
        ("an ask", |turns| {
            turns.asked(7, RUN, 1, "a1", an_ask("a1"));
        }),
        ("the ask ends", |turns| {
            turns.ask_ended(7, "a1", &Masked::ask_ended("Allow"));
        }),
        ("another ask", |turns| {
            turns.asked(7, RUN, 1, "a2", an_ask("a2"));
        }),
        ("it no longer waits", |turns| {
            turns.asks_no_longer_wait(|_, _| false, &Masked::ask_ended("no longer waiting"));
        }),
        ("a task", |turns| turns.keeps(7, RUN, 1, a_task_of(9))),
        ("the task is started again", |turns| {
            turns.task_followed(9, 10);
        }),
        ("the task ends", |turns| {
            turns.task_ended(7, 10, &a_task_that_ended("done"));
        }),
        ("a level-3 tool call", |turns| {
            turns.hears(7, RUN, 1, &whole(a_tool_call("Read a file")));
        }),
    ];
    let mut turns = Turns::default();
    turns.keeps(7, RUN, 1, answered("first"));
    let mut reader = Reader::default();
    reader.reads(&mut turns, 1);
    for (what, change) in changes {
        let before = turns.rings[&7].count;
        change(&mut turns);
        assert_eq!(turns.rings[&7].count, before + 1, "{what}");
        assert!(!reader.reads(&mut turns, 1), "{what} starts again");
        let whole = turns.read(7, RUN).expect("the run's ring");
        assert_eq!(
            reader.held.values().cloned().collect::<Vec<_>>(),
            whole.entries,
            "{what} is read by whoever follows"
        );
    }
}

#[test]
fn a_message_delivered_already_moves_nothing_when_another_turn_begins() {
    let mut turns = Turns::default();
    turns.sent(7, RUN, 1, from_a_phone("go on", "A1"), Some(4));
    turns.phone_read(7, &[4]);
    let count = turns.rings[&7].count;
    turns.phone_read(7, &[4]);
    turns.turn_began(7, RUN);
    assert_eq!(turns.rings[&7].count, count);
}

#[test]
fn a_reader_with_nothing_to_read_is_told_so_and_not_started_again() {
    let mut turns = Turns::default();
    turns.keeps(7, RUN, 1, answered("a"));
    let mut reader = Reader::default();
    assert!(reader.reads(&mut turns, 1), "it held nothing");
    let taken = turns
        .take_followed_under(7, RUN, reader.cursor.as_ref(), 1)
        .expect("the run's ring");
    assert!(!taken.starts);
    assert!(taken.taken.held.is_empty());
}

#[test]
fn a_cursor_older_than_a_dropped_change_starts_again() {
    let mut turns = Turns::default();
    turns.keeps(7, RUN, 1, answered("a"));
    let mut slow = Reader::default();
    slow.reads(&mut turns, 1);
    turns.keeps(7, RUN, 1, answered("b"));
    let mut quick = Reader::default();
    quick.reads(&mut turns, 1);
    // Drops both, `b` among them, which only the quick one has read.
    for _ in 0..ENTRIES_KEPT {
        turns.keeps(7, RUN, 1, answered("c"));
    }
    let dropped_at = turns.rings[&7].dropped_at;
    assert_eq!(dropped_at, 2);
    let ring = &turns.rings[&7];
    // More than a page moved after both: only whether what was dropped was read is asked here.
    assert!(slow.cursor.as_ref().is_some_and(|at| at.count < dropped_at));
    assert!(
        ring.moved_after(slow.cursor.as_ref().expect("read"))
            .is_none()
    );
    let after_the_drop = Cursor {
        count: ring.count - 1,
        ..ring.cursor()
    };
    assert_eq!(
        ring.moved_after(&after_the_drop).map(|one| one.len()),
        Some(1)
    );
}

#[test]
fn a_change_of_an_entry_that_was_dropped_with_it_starts_again() {
    let mut turns = Turns::default();
    turns.asked(7, RUN, 1, "a1", an_ask("a1"));
    for _ in 1..ENTRIES_KEPT {
        turns.keeps(7, RUN, 1, answered("b"));
    }
    let mut reader = Reader::default();
    reader.reads(&mut turns, 1);
    turns.ask_ended(7, "a1", &Masked::ask_ended("Allow"));
    turns.keeps(7, RUN, 1, answered("c"));
    assert!(
        reader.reads(&mut turns, 1),
        "how the ask ended was dropped before it was read"
    );
}

#[test]
fn an_entry_taken_back_starts_again() {
    let mut turns = Turns::default();
    turns.keeps(7, RUN, 1, answered("a"));
    let id = turns
        .sent(7, RUN, 1, from_a_phone("go on", "A1"), Some(4))
        .expect("kept");
    let mut reader = Reader::default();
    reader.reads(&mut turns, 1);
    turns.not_sent(7, RUN, id);
    assert!(reader.reads(&mut turns, 1));
    assert_eq!(reader.held.len(), 1);

    turns.sent(7, RUN, 1, from_a_phone("again", "A2"), Some(5));
    reader.reads(&mut turns, 1);
    turns.none_sent(7);
    assert!(reader.reads(&mut turns, 1));
    // One that takes back nothing leaves every reader where it is.
    turns.none_sent(7);
    assert!(!reader.reads(&mut turns, 1));
}

#[test]
fn more_than_a_page_of_changes_starts_again() {
    let mut turns = Turns::default();
    turns.keeps(7, RUN, 1, answered("a"));
    let mut reader = Reader::default();
    reader.reads(&mut turns, 1);
    for _ in 0..PAGE_MOST_ENTRIES {
        turns.keeps(7, RUN, 1, answered("b"));
    }
    assert!(!reader.reads(&mut turns, 1), "a page of them");
    for _ in 0..=PAGE_MOST_ENTRIES {
        turns.keeps(7, RUN, 1, answered("c"));
    }
    assert!(reader.reads(&mut turns, 1), "one more than a page");
    let long = "d".repeat(ENTRY_MOST_BYTES);
    for _ in 0..=PAGE_MOST_BYTES / ENTRY_MOST_BYTES {
        turns.keeps(7, RUN, 1, answered(&long));
    }
    assert!(reader.reads(&mut turns, 1), "more text than a page");
}

#[test]
fn a_value_learned_starts_again_and_a_cursor_of_another_ring_does_too() {
    let mut turns = Turns::default();
    turns.keeps(7, RUN, 1, answered("a"));
    let mut reader = Reader::default();
    reader.reads(&mut turns, 1);
    assert!(!reader.reads(&mut turns, 1));
    assert!(reader.reads(&mut turns, 2), "a value was learned");
    assert!(!reader.reads(&mut turns, 2), "once");

    // The window started again: another record of the same run, with as many changes.
    let mut anew = Turns::default();
    anew.keeps(7, RUN, 1, answered("a"));
    assert!(reader.reads(&mut anew, 2));
    // A count no ring reached names no place in it.
    let past = Cursor {
        count: 9,
        ..anew.rings[&7].cursor()
    };
    assert!(anew.rings[&7].moved_after(&past).is_none());
}

#[test]
fn a_value_learned_as_a_batch_is_masked_lets_go_of_the_batch() {
    let mut turns = Turns::default();
    turns.keeps(7, RUN, 1, answered("a"));
    let later = || Instant::now() + std::time::Duration::from_secs(60);
    let taken = |turns: &mut Turns| {
        turns
            .take_followed_under(7, RUN, None, 1)
            .expect("the run's ring")
    };
    assert_eq!(
        taken(&mut turns).masked_under(|| 2, later()),
        Batch::Learned
    );
    let past = Instant::now();
    assert_eq!(taken(&mut turns).masked_under(|| 1, past), Batch::TooSlow);
    assert!(matches!(
        taken(&mut turns).masked_under(|| 1, later()),
        Batch::Whole(_)
    ));
}

#[test]
fn whoever_follows_a_chat_is_woken_by_what_moves_it_and_by_nothing_else() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let woken = Arc::new(AtomicUsize::new(0));
    let wakes: Wakes = {
        let woken = Arc::clone(&woken);
        Arc::new(move || {
            woken.fetch_add(1, Ordering::SeqCst);
        })
    };
    let times = || woken.load(Ordering::SeqCst);
    let mut ledger = Ledger::default();
    ledger.keep_turns(|turns| turns.keeps(7, RUN, 1, answered("a")));
    ledger.keep_turns(|turns| turns.wake(7, &wakes));
    assert_eq!(times(), 0, "what is there is there already");
    ledger.keep_turns(|turns| turns.keeps(8, RUN, 1, answered("b")));
    ledger.keep_turns(|turns| turns.none_sent(7));
    assert_eq!(times(), 0, "nothing of it moved");
    ledger.keep_turns(|turns| turns.keeps(7, RUN, 1, answered("c")));
    assert_eq!(times(), 1);
    ledger.keep_turns(|turns| turns.keeps(7, "run-b", 1, answered("d")));
    assert_eq!(times(), 2, "another run");
    ledger.forget(7, None);
    assert_eq!(times(), 3, "it closed");
    drop(wakes);
    ledger.keep_turns(|turns| turns.keeps(8, RUN, 1, answered("e")));
    assert!(ledger.turns.followers.is_empty(), "nobody follows");
}

/// One thing that happens to a chat, for the property below.
#[derive(Debug, Clone)]
enum Happens {
    Answers(usize),
    Sends(u32),
    Reads(u32),
    TakesBack(u32),
    TakesAllBack,
    TurnBegins,
    Asks(u8),
    AskEnds(u8),
    Many(usize),
    LearnsAValue,
    /// The reader is there, and reads what it has not.
    Follows,
}

fn a_thing_that_happens() -> impl proptest::strategy::Strategy<Value = Happens> {
    use proptest::prelude::*;
    prop_oneof![
        3 => (1..64_usize).prop_map(Happens::Answers),
        1 => Just(Happens::Answers(ENTRY_MOST_BYTES + 1)),
        2 => (0..4_u32).prop_map(Happens::Sends),
        2 => (0..4_u32).prop_map(Happens::Reads),
        1 => (0..4_u32).prop_map(Happens::TakesBack),
        1 => Just(Happens::TakesAllBack),
        1 => Just(Happens::TurnBegins),
        2 => (0..4_u8).prop_map(Happens::Asks),
        2 => (0..4_u8).prop_map(Happens::AskEnds),
        1 => (1..ENTRIES_KEPT).prop_map(Happens::Many),
        1 => Just(Happens::LearnsAValue),
        5 => Just(Happens::Follows),
    ]
}

proptest::proptest! {
    #![proptest_config(proptest::prelude::ProptestConfig::with_cases(48))]

    /// Whatever happens to a chat, and however seldom its follower is there, what the follower holds
    /// of the entries the home still holds is what the home has: an entry changed, taken back or
    /// masked without a value learned since never stays as it was.
    #[test]
    fn what_moved_after_a_cursor_put_over_what_was_held_there_gives_the_same_conversation(
        things in proptest::collection::vec(a_thing_that_happens(), 1..40)
    ) {
        let mut turns = Turns::default();
        turns.keeps(7, RUN, 1, answered("first"));
        let mut reader = Reader::default();
        let mut generation = 1;
        let mut sent = HashMap::new();
        for thing in things.iter().chain([&Happens::Follows]) {
            match thing {
                Happens::Answers(bytes) => turns.keeps(7, RUN, 1, answered(&"a".repeat(*bytes))),
                Happens::Sends(number) => {
                    let message = from_a_phone("go on", "A1");
                    if let Some(id) = turns.sent(7, RUN, 1, message, Some(*number)) {
                        sent.insert(*number, id);
                    }
                }
                Happens::Reads(number) => turns.phone_read(7, &[*number]),
                Happens::TakesBack(number) => {
                    if let Some(id) = sent.remove(number) {
                        turns.not_sent(7, RUN, id);
                    }
                }
                Happens::TakesAllBack => turns.none_sent(7),
                Happens::TurnBegins => turns.turn_began(7, RUN),
                Happens::Asks(ask) => {
                    let ask = format!("ask {ask}");
                    turns.asked(7, RUN, 1, &ask, an_ask(&ask));
                }
                Happens::AskEnds(ask) => {
                    turns.ask_ended(7, &format!("ask {ask}"), &Masked::ask_ended("Allow"));
                }
                Happens::Many(count) => {
                    for _ in 0..*count {
                        turns.keeps(7, RUN, 1, answered("one of many"));
                    }
                }
                Happens::LearnsAValue => generation += 1,
                Happens::Follows => {
                    let starts = reader.reads(&mut turns, generation);
                    let home = turns
                        .take_at_most(7, RUN, Page::Newest, usize::MAX, usize::MAX)
                        .expect("the run's ring")
                        .unread()
                        .masked_under(|| generation);
                    let oldest = home.entries.first().map_or(0, |entry| entry.id);
                    let from = reader.from.max(oldest);
                    let held: Vec<&Entry> =
                        reader.held.values().filter(|one| one.id >= from).collect();
                    let has: Vec<&Entry> =
                        home.entries.iter().filter(|one| one.id >= from).collect();
                    proptest::prop_assert_eq!(&held, &has);
                    for one in &home.entries {
                        // One older than the page it started from changed since, and is held as it is.
                        if let Some(changed) = reader.held.get(&one.id) {
                            proptest::prop_assert_eq!(changed, one);
                        }
                    }
                    if starts {
                        proptest::prop_assert!(held.len() <= PAGE_MOST_ENTRIES);
                    }
                }
            }
        }
    }
}

/// How many texts `reads` hands to the masks, and what it answers.
fn counting_masks<T>(reads: impl FnOnce() -> T) -> (usize, T) {
    use crate::secrets::forphone::MASKED;
    MASKED.set(0);
    let read = reads();
    (MASKED.get(), read)
}

/// A text of one entry too long to be kept whole.
fn too_long() -> Kind {
    answered(&"a".repeat(ENTRY_MOST_BYTES + 1))
}

#[test]
fn a_page_read_again_with_no_new_value_asks_the_masks_nothing() {
    let mut turns = Turns::default();
    turns.keeps(7, RUN, 1, ran("cargo test"));
    turns.keeps(7, RUN, 2, answered("They pass."));
    turns.keeps(7, RUN, 3, too_long());
    let under = turns.rings[&7].held[2].cut_under.expect("it was cut");
    let read = || {
        let taken = turns.take(7, RUN, Page::Newest).expect("the run's ring");
        taken.masked_under(|| under)
    };

    let (first, shown) = counting_masks(read);
    assert_eq!(first, 3, "each text is masked as it is first read");
    let (again, shown_again) = counting_masks(read);

    assert_eq!(again, 0, "nothing moved, and the masks were asked again");
    assert_eq!(shown_again, shown);
    assert!(matches!(shown.entries[2].kind, Kind::Answered { .. }));
}

#[test]
fn a_value_remembered_between_two_reads_is_masked_in_the_second_and_a_cut_entry_is_withheld() {
    let value = format!("{}-{}", "between two pages words", "c5t8");
    let said = format!("the key is {value}");
    let mut turns = Turns::default();
    turns.keeps(7, RUN, 1, answered(&said));
    turns.keeps(7, RUN, 2, too_long());
    let under = turns.rings[&7].held[1].cut_under.expect("it was cut");
    let read = |generation| {
        let taken = turns.take(7, RUN, Page::Newest).expect("the run's ring");
        taken.masked_under(|| generation).entries
    };
    let first = read(under);
    assert_eq!(first[0].kind, answered(&said));
    assert!(matches!(first[1].kind, Kind::Answered { .. }));

    crate::secrets::seen::remember(&value);

    let second = read(under + 1);
    assert_eq!(second[0].kind, answered("the key is ***"));
    assert_eq!(second[1].kind, Kind::Withheld);
}

#[test]
fn a_value_remembered_while_a_page_is_masked_is_masked_in_what_is_sent() {
    let value = format!("{}-{}", "in the middle words", "w4n6");
    let mut turns = Turns::default();
    turns.keeps(7, RUN, 1, answered(&format!("the key is {value}")));
    turns.keeps(7, RUN, 2, too_long());
    turns.keeps(7, RUN, 3, too_long());
    let under = turns.rings[&7].held[1].cut_under.expect("it was cut");
    let taken = turns.take(7, RUN, Page::Newest).expect("the run's ring");

    // It is remembered at the second look at the generation, once the first entry was masked.
    let looks = std::cell::Cell::new(0);
    let read = taken.masked_under(|| {
        looks.set(looks.get() + 1);
        if looks.get() < 2 {
            return under;
        }
        crate::secrets::seen::remember(&value);
        // One no other test's value can reach.
        u64::MAX
    });

    assert!(looks.get() >= 2, "the value was never remembered");
    assert_eq!(read.entries[0].kind, answered("the key is ***"));
    assert_eq!(read.entries[1].kind, Kind::Withheld);
    assert_eq!(read.entries[2].kind, Kind::Withheld);
}

#[test]
fn a_page_masked_while_values_keep_coming_is_withheld() {
    let mut turns = Turns::default();
    turns.keeps(7, RUN, 1, answered("They pass."));
    let taken = turns.take(7, RUN, Page::Newest).expect("the run's ring");
    let looks = std::cell::Cell::new(0);

    let read = taken.masked_under(|| {
        looks.set(looks.get() + 1);
        looks.get()
    });

    assert_eq!(read.entries[0].kind, Kind::Withheld);
}

/// Chat 7's entries as they read where `generation` is what stands, by way of what is kept.
fn reads_at(turns: &Turns, generation: u64) -> Vec<Kind> {
    let taken = turns.take(7, RUN, Page::Newest).expect("the run's ring");
    let read = taken.masked_under(|| generation);
    read.entries.into_iter().map(|entry| entry.kind).collect()
}

#[test]
fn an_entry_with_a_value_masked_as_it_was_read_asks_the_masks_nothing_the_next_time() {
    let value = format!("{}-{}", "kept as it was read words", "p3d7");
    let mut turns = Turns::default();
    turns.keeps(7, RUN, 1, answered(&format!("the key is {value}")));
    crate::secrets::seen::remember(&value);

    let (first, shown) = counting_masks(|| reads_at(&turns, 1));
    let (again, shown_again) = counting_masks(|| reads_at(&turns, 1));

    assert_eq!((first, again), (1, 0));
    assert_eq!(shown, [answered("the key is ***")]);
    assert_eq!(shown_again, shown);
}

#[test]
fn a_longer_value_remembered_after_a_part_of_it_was_masked_is_hidden_whole() {
    let part = format!("{}-{}", "Yq a part of one", "b6m2");
    let whole = format!("{part} and the rest of it");
    let mut turns = Turns::default();
    turns.keeps(7, RUN, 1, answered(&format!("the key is {whole}")));
    crate::secrets::seen::remember(&part);
    assert_eq!(
        reads_at(&turns, 1),
        [answered("the key is *** and the rest of it")]
    );

    crate::secrets::seen::remember(&whole);

    assert_eq!(reads_at(&turns, 2), [answered("the key is ***")]);
}

#[test]
fn what_changes_of_an_entry_already_read_is_read_the_next_time() {
    let mut turns = Turns::default();
    let message = Masked::sent("go on".to_owned(), SentBy::Purlis, None);
    turns.sent(7, RUN, 1, message, None);
    let open = Masked::of(Kind::Ask {
        ask: "ask-1".to_owned(),
        title: "Run it?".to_owned(),
        outcome: None,
    });
    turns.asked(7, RUN, 2, "ask-1", open);
    reads_at(&turns, 1);

    turns.turn_began(7, RUN);
    turns.ask_ended(7, "ask-1", &Masked::ask_ended("allowed"));
    let (masked, read) = counting_masks(|| reads_at(&turns, 1));

    let Kind::Sent { state, .. } = &read[0] else {
        panic!("{:?}", read[0]);
    };
    assert_eq!(*state, Delivery::Delivered);
    let Kind::Ask { outcome, .. } = &read[1] else {
        panic!("{:?}", read[1]);
    };
    assert_eq!(outcome.as_deref(), Some("allowed"));
    assert_eq!(masked, 3, "only the ask's texts are other than they were");
}

#[test]
fn masked_text_is_kept_only_where_there_is_room_and_gives_its_room_back() {
    let room: &'static Room = Box::leak(Box::new(Room::of(20)));
    let taken = || room.taken.load(Ordering::Relaxed);
    let said = answered("the key is a long one");
    let hidden = answered("the key is ***");
    let (one, other) = (AsRead::default(), AsRead::default());

    one.keep(1, &said, &hidden, room);
    assert_eq!(one.under(1, &said), Some(hidden.clone()));
    assert_eq!(one.under(2, &said), None, "a value was remembered since");
    assert_eq!(taken(), 14);

    other.keep(1, &said, &hidden, room);
    assert_eq!(other.under(1, &said), None, "there is no room for it");
    other.keep(1, &said, &said, room);
    assert_eq!(other.under(1, &said), Some(said.clone()));
    assert_eq!(taken(), 14, "what hides nothing takes no room");

    // Kept again, it takes the place of what was kept of it.
    one.keep(2, &said, &hidden, room);
    assert_eq!(one.under(2, &said), Some(hidden.clone()));
    drop(one);
    assert_eq!(taken(), 0);

    // None longer than the text it stands for, so a chat's are bounded as its entries are.
    other.keep(3, &answered("abcd"), &hidden, room);
    assert_eq!(other.under(3, &answered("abcd")), None);
    assert_eq!(taken(), 0);
}

/// Chat 7's entries as a phone reads them, under the generation that stands, and how many texts
/// were handed to the masks for it.
fn reads_as_it_stands(turns: &Turns) -> (usize, Vec<Kind>) {
    counting_masks(|| {
        let taken = turns.take(7, RUN, Page::Newest).expect("the run's ring");
        let read = taken.masked();
        read.entries.into_iter().map(|entry| entry.kind).collect()
    })
}

/// A ring of one answer, `said`, read twice: masked at the first read and not at the second.
fn read_and_kept(said: &str) -> Turns {
    let mut turns = Turns::default();
    turns.keeps(7, RUN, 1, answered(said));
    assert_eq!(reads_as_it_stands(&turns), (1, vec![answered(said)]));
    assert_eq!(reads_as_it_stands(&turns), (0, vec![answered(said)]));
    turns
}

#[test]
fn a_value_a_chat_tells_between_two_reads_is_masked_in_the_second_and_once_it_closes() {
    if !crate::testrun::has_the_process_to_itself() {
        return;
    }
    let value = format!("{}-{}", "told between two reads", "k8r2");
    let turns = read_and_kept(&format!("the key is {value}"));
    let hidden = vec![answered("the key is ***")];

    let teller = crate::secrets::seen::Teller::default();
    assert_eq!(teller.tell(&value), Ok(()));
    assert_eq!(reads_as_it_stands(&turns), (1, hidden.clone()));
    assert_eq!(reads_as_it_stands(&turns), (0, hidden.clone()));

    // What a closed chat told is kept while there is room, and the entry is masked again.
    drop(teller);
    assert_eq!(reads_as_it_stands(&turns), (1, hidden));
}

#[test]
fn an_entry_already_read_is_withheld_once_a_value_could_not_be_remembered() {
    if !crate::testrun::has_the_process_to_itself() {
        return;
    }
    let turns = read_and_kept("They pass.");

    crate::secrets::seen::remember_with_no_key("a value no key could digest");

    assert_eq!(reads_as_it_stands(&turns).1, [Kind::Withheld]);
}

#[test]
fn an_entry_the_masks_withheld_is_masked_again_once_the_generation_moves() {
    if !crate::testrun::has_the_process_to_itself() {
        return;
    }
    // Hiding a value of two lines would move every line after it, so its entry is withheld.
    let value = format!("{}\n{}", "the first line of it", "the second line of it");
    let turns = read_and_kept(&format!("the key is {value}"));
    let teller = crate::secrets::seen::Teller::default();
    assert_eq!(teller.tell(&value), Ok(()));
    assert_eq!(reads_as_it_stands(&turns), (1, vec![Kind::Withheld]));
    assert_eq!(reads_as_it_stands(&turns), (0, vec![Kind::Withheld]));

    assert_eq!(teller.tell("a value that is in no entry"), Ok(()));

    assert_eq!(reads_as_it_stands(&turns), (1, vec![Kind::Withheld]));
}

#[test]
fn what_a_slower_read_keeps_under_an_older_generation_is_not_read_under_a_newer_one() {
    let value = format!("{}-{}", "two reads at once words", "g7v3");
    let said = format!("the key is {value}");
    let hidden = [answered("the key is ***")];
    let mut turns = Turns::default();
    turns.keeps(7, RUN, 1, answered(&said));
    let kept = |turns: &Turns| {
        let held = turns.rings[&7].held[0].as_read.held();
        held.as_ref().map(|(under, _)| *under)
    };
    let slower = turns.take(7, RUN, Page::Newest).expect("the run's ring");

    // The slower read masks the entry under 1. Before it keeps what that made, a value is
    // remembered and another read keeps its own under 2.
    let looks = std::cell::Cell::new(0);
    let read = slower.masked_under(|| {
        looks.set(looks.get() + 1);
        match looks.get() {
            1 => 1,
            2 => {
                crate::secrets::seen::remember(&value);
                assert_eq!(reads_at(&turns, 2), hidden);
                assert_eq!(kept(&turns), Some(2));
                1
            }
            3 => {
                assert_eq!(kept(&turns), Some(1), "the slower read kept its own last");
                // Another read under 2 while that is what is kept.
                assert_eq!(reads_at(&turns, 2), hidden);
                2
            }
            _ => 2,
        }
    });

    assert!(looks.get() > 3, "the slower read was not masked afresh");
    assert_eq!(read.entries[0].kind, hidden[0]);
    assert_eq!(reads_at(&turns, 2), hidden);
}

/// What a follower of chat 7 is sent from its start where `generation` is what stands, masked by
/// `until`.
fn follows_at(turns: &mut Turns, generation: u64, until: Instant) -> Batch {
    let taken = turns.take_followed_under(7, RUN, None, generation);
    taken
        .expect("the run's ring")
        .masked_under(|| generation, until)
}

/// The kinds of a batch that was masked in time.
fn sent_in(batch: Batch) -> Vec<Kind> {
    let Batch::Whole(Followed { read, .. }) = batch else {
        panic!("not a whole batch: {batch:?}");
    };
    read.entries.into_iter().map(|entry| entry.kind).collect()
}

#[test]
fn a_value_learned_between_two_batches_is_masked_in_the_second() {
    let value = format!("{}-{}", "between two batches words", "m2q9");
    let said = format!("the key is {value}");
    let mut turns = Turns::default();
    turns.keeps(7, RUN, 1, answered(&said));
    let later = Instant::now() + std::time::Duration::from_secs(60);

    let (first, sent) = counting_masks(|| follows_at(&mut turns, 1, later));
    assert_eq!((first, sent_in(sent)), (1, vec![answered(&said)]));
    let (again, sent) = counting_masks(|| follows_at(&mut turns, 1, later));
    assert_eq!((again, sent_in(sent)), (0, vec![answered(&said)]));

    crate::secrets::seen::remember(&value);

    let (since, sent) = counting_masks(|| follows_at(&mut turns, 2, later));
    assert_eq!(
        (since, sent_in(sent)),
        (1, vec![answered("the key is ***")])
    );
}

#[test]
fn an_entry_there_was_no_time_to_mask_is_masked_in_the_next_batch() {
    let mut turns = Turns::default();
    turns.keeps(7, RUN, 1, answered("They pass."));
    let past = Instant::now();
    assert_eq!(
        crate::secrets::forphone::masked_for_a_phone_by("They pass.", past),
        None,
        "there was time after all"
    );
    let (slow, batch) = counting_masks(|| follows_at(&mut turns, 1, past));
    assert_eq!((slow, batch), (1, Batch::TooSlow));

    let later = Instant::now() + std::time::Duration::from_secs(60);
    let (next, sent) = counting_masks(|| follows_at(&mut turns, 1, later));

    assert_eq!((next, sent_in(sent)), (1, vec![answered("They pass.")]));
}

/// Claude Code's own prompt as a background command ends, which nobody typed.
fn a_task_notification(summary: &str) -> String {
    format!(
        "<task-notification>\n<task-id>b1</task-id>\n<status>completed</status>\n\
         <summary>{summary}</summary>\n</task-notification>"
    )
}

#[test]
fn a_prompt_nobody_typed_is_not_what_was_asked() {
    let short = a_task_notification("Background command \"make\" completed");
    // A long one comes cut short of its closing line.
    let long = a_task_notification(&"x".repeat(crate::hookwire::Output::MOST_BYTES));
    let cut = long[..crate::hookwire::Output::MOST_BYTES].to_owned();
    let two = format!("{short}\n{short}");
    for nobodys in [format!("{short}\n"), two, cut] {
        assert!(Masked::asked(nobodys).is_none());
    }
}

#[test]
fn a_typed_prompt_that_speaks_of_a_notification_is_still_what_was_asked() {
    let pasted = a_task_notification("done");
    for typed in [
        "check the build".to_owned(),
        "<task-notification>".to_owned(),
        "what is <task-notification>?".to_owned(),
        format!("{pasted}\nwhat does this mean?"),
        format!("what does this mean?\n{pasted}"),
    ] {
        assert!(Masked::asked(typed.clone()).is_some(), "{typed}");
    }
}
