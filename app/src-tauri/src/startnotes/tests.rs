// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use purlis_session_protocol::steps::{self, Moved, Name, Now, StartId};

use super::{
    AT_LEAST_BETWEEN, MOST_NOTES, Notes, SENDS_SAID_EVERY, Watch, ended, stage_said, stopped_said,
    took_said,
};

const MIB: u64 = 1 << 20;

fn step(name: &'static str) -> Option<Now> {
    Some(Now {
        name,
        moved: None,
        took: Duration::from_secs(1),
        this_try: None,
        left: None,
    })
}

fn sending(moved: u64, of: u64, took: u64, left: Option<u64>) -> Option<Now> {
    Some(Now {
        name: "code_send",
        moved: Some((moved * MIB, of * MIB)),
        took: Duration::from_secs(took),
        this_try: Some((moved * MIB, Duration::from_secs(took))),
        left: left.map(Duration::from_secs),
    })
}

#[test]
fn each_step_a_start_reaches_is_told_once_and_nothing_between_steps() {
    let mut notes = Notes::new(Some("lab".to_owned()));
    let at = Instant::now();
    assert_eq!(notes.heard(at, None), None, "nothing before its first step");
    assert_eq!(
        notes.heard(at, step("hold_project")).as_deref(),
        Some("holding the project on pool lab")
    );
    assert_eq!(
        notes.heard(at + Duration::from_secs(40), step("hold_project")),
        None
    );
    assert_eq!(notes.heard(at + Duration::from_secs(41), None), None);
    assert_eq!(
        notes
            .heard(at + Duration::from_secs(42), step("start_program_call"))
            .as_deref(),
        Some("starting the chat's program on pool lab")
    );
}

#[test]
fn steps_that_follow_each_other_fast_are_told_no_closer_than_the_least_gap() {
    // A link's checks follow each other in milliseconds: the chat is not sent one note each.
    let mut notes = Notes::new(Some("lab".to_owned()));
    let at = Instant::now();
    assert!(notes.heard(at, step("link_check")).is_some());
    assert_eq!(
        notes.heard(at + Duration::from_secs(1), step("link_prepare")),
        None
    );
    assert_eq!(
        notes
            .heard(at + AT_LEAST_BETWEEN, step("link_handshake"))
            .as_deref(),
        Some("greeting the runner on pool lab")
    );
}

#[test]
fn a_send_is_told_at_most_every_half_minute_with_what_has_gone_its_rate_and_its_time_left() {
    let mut notes = Notes::new(Some("lab".to_owned()));
    let at = Instant::now();
    assert_eq!(
        notes.heard(at, sending(0, 800, 0, Some(600))).as_deref(),
        Some(
            "sending the code to pool lab: 0 of 800 MiB; it gives up in 10 min if not done (the pool's Longest code send)"
        )
    );
    assert_eq!(
        notes.heard(
            at + Duration::from_secs(29),
            sending(40, 800, 29, Some(571))
        ),
        None
    );
    assert_eq!(
        notes
            .heard(at + SENDS_SAID_EVERY, sending(60, 800, 30, Some(570)))
            .as_deref(),
        Some(
            "sending the code to pool lab: 60 of 800 MiB, at 2.0 MiB/s, about 6 min 10 s to go; \
             it gives up in 9 min 30 s if not done (the pool's Longest code send)"
        )
    );
}

#[test]
fn a_send_too_slow_to_end_in_its_time_says_so_as_it_goes() {
    // The incident of #9928: the chat heard nothing for ten minutes, then out_of_time.
    let mut notes = Notes::new(Some("lab".to_owned()));
    let said = notes
        .heard(Instant::now(), sending(100, 800, 200, Some(400)))
        .unwrap();
    assert!(
        said.ends_with(
            "at 512 KiB/s, about 23 min 20 s to go; at this rate it will not end before it gives \
             up in 6 min 40 s (the pool's Longest code send)"
        ),
        "{said}"
    );
}

#[test]
fn a_start_sends_at_most_its_bound_of_notes() {
    let mut notes = Notes::new(None);
    let mut at = Instant::now();
    let mut told = 0;
    for _ in 0..(MOST_NOTES * 3) {
        at += SENDS_SAID_EVERY;
        told += usize::from(notes.heard(at, sending(1, 800, 60, None)).is_some());
    }
    assert_eq!(told, usize::try_from(MOST_NOTES).unwrap());
}

#[test]
fn every_step_of_the_contract_has_words_for_the_chat_with_the_pool_or_without() {
    for name in Name::ALL {
        for pool in [Some("lab"), None] {
            let said = stage_said(name.as_str(), pool);
            assert!(!said.contains('_') && !said.contains('{'), "{said}");
        }
    }
    assert_eq!(
        stage_said("code_send", None),
        "sending the code to the pool's runner"
    );
    assert_eq!(
        stage_said("a_step_from_a_newer_purlis", Some("lab")),
        "a_step_from_a_newer_purlis"
    );
}

/// #10411: a start that waits on another chat's send says so, with how far that send has got.
#[test]
fn a_start_waiting_on_another_chats_send_says_how_far_it_has_got() {
    let now = Now {
        name: "code_wait",
        ..sending(300, 1086, 150, Some(1_050)).expect("a send")
    };
    assert_eq!(
        Notes::new(Some("lab".to_owned())).heard(Instant::now(), Some(now)),
        Some(
            "waiting for another chat to send the code to pool lab: 300 of 1086 MiB, at 2.0 \
             MiB/s, about 6 min 33 s to go; it gives up in 17 min 30 s if not done (the pool's \
             Longest code send)"
                .to_owned()
        )
    );
}

#[test]
fn a_length_of_time_is_said_in_seconds_minutes_and_hours() {
    assert_eq!(took_said(Duration::from_secs(45)), "45 s");
    assert_eq!(took_said(Duration::from_secs(60)), "1 min");
    assert_eq!(took_said(Duration::from_secs(574)), "9 min 34 s");
    assert_eq!(took_said(Duration::from_secs(3_900)), "1 h 5 min");
}

#[test]
fn a_start_that_stopped_says_where_it_stopped_why_and_the_change_that_lets_it_start() {
    use purlis_core::poollimits::{LimitId, Refused};
    let hit = LimitId::CodeSendTime.limit().waited(10, None);
    let refused = Refused {
        pool: "lab".to_owned(),
        hits: vec![hit],
    };
    let said = stopped_said(
        Some("sending the code to pool lab: 412 of 800 MiB"),
        "it took longer than this pool's limit of 10 minutes (Longest code send): raise it to 20 minutes",
        Some(&refused),
    );
    assert_eq!(
        said,
        "it stopped while sending the code to pool lab: 412 of 800 MiB. Why: it took longer than \
         this pool's limit of 10 minutes (Longest code send): raise it to 20 minutes. To change: the \
         person raises Longest code send to 20 minutes on pool lab's page in the window (Pools), \
         then dispatch it again."
    );
    // With no stage seen and no limit hit: why alone, as before.
    assert_eq!(
        stopped_said(None, "the runner refused it", None),
        "the runner refused it"
    );
}

#[test]
fn a_size_over_the_pools_limit_names_largest_code_sent_to_a_runner() {
    use purlis_core::poollimits::{LimitId, Refused};
    let hit = LimitId::CodeSize.limit().hit(1024, 1300, None);
    let refused = Refused {
        pool: "lab".to_owned(),
        hits: vec![hit],
    };
    let said = stopped_said(
        Some("sending the code to pool lab"),
        "it needs 1300 MiB",
        Some(&refused),
    );
    assert!(
        said.contains(
            "To change: the person raises Largest code sent to a runner to 1632 MiB on pool \
             lab's page in the window (Pools), then dispatch it again."
        ),
        "{said}"
    );
}

/// A watch on a real Start: what it hears is told, and nothing after the start's last word.
#[test]
fn a_watch_tells_each_step_and_nothing_once_the_start_has_its_last_word() {
    let id = StartId::mint();
    let _start = steps::starting(id.clone());
    let told: Arc<Mutex<Vec<String>>> = Arc::default();
    let into = Arc::clone(&told);
    let watch = Watch::begin_every(
        id.clone(),
        (7, "check the queue".to_owned()),
        Some("lab".to_owned()),
        Duration::from_millis(20),
        move |note| into.lock().unwrap().push(note.to_owned()),
    );
    let sending = steps::begin(Name::CodeSend);
    let moved = Moved::default();
    sending.moving(&moved, 4 * MIB);
    let until = Instant::now() + Duration::from_secs(5);
    while told.lock().unwrap().is_empty() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
    let first = told.lock().unwrap().first().cloned().unwrap_or_default();
    assert!(first.starts_with("sending the code to pool lab"), "{first}");
    // Its last word is told: no stage comes after it, however long the watch runs on.
    ended(Some(&id), 7, "check the queue");
    sending.done();
    let next = steps::begin(Name::StartProgramCall);
    let before = told.lock().unwrap().len();
    std::thread::sleep(Duration::from_millis(200));
    next.done();
    drop(watch);
    assert_eq!(told.lock().unwrap().len(), before);
    assert!(
        told.lock()
            .unwrap()
            .iter()
            .all(|note| !note.contains("program")),
        "{:?}",
        told.lock().unwrap()
    );
}

/// **Two starts of one chat's tasks of one name are told apart** (#9928): each is its own
/// Start, so the last word of one ends that one's watch alone, and its watch going
/// takes its own entry.
#[test]
fn two_starts_of_the_same_name_from_one_chat_are_each_their_own() {
    let first = StartId::mint();
    let second = StartId::mint();
    let key = (8, "check the queue".to_owned());
    let quiet = |_: &str| {};
    let one = Watch::begin_every(
        first.clone(),
        key.clone(),
        None,
        Duration::from_secs(60),
        quiet,
    );
    let two = Watch::begin_every(second, key, None, Duration::from_secs(60), quiet);

    ended(Some(&first), 8, "check the queue");
    // The first's watch going takes its own entry, never the second's.
    assert!(one.finished());
    assert!(!two.finished(), "the second start has had no last word");
}

/// **A send too small to measure is said as its stage alone** (#9928), as the card shows it: no
/// "0 of 1 MiB" a moment before it is done.
#[test]
fn a_send_under_two_mib_is_said_as_its_stage_alone() {
    let mut notes = Notes::new(Some("lab".to_owned()));
    let said = notes.heard(Instant::now(), sending(0, 1, 2, Some(570)));
    assert_eq!(said.as_deref(), Some("sending the code to pool lab"));
}
