// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A launch's chats are registered at once and started behind the window (`restoring.rs`):
//! what [`Chats::begin_put_back`] and [`Chats::finish_put_back`] promise, on a host that runs
//! nothing and can be made slow.
//!
//! The first test is the measurement the change was made against: how long the window waits
//! for a record of 1, 10 and 40 chats, where each start takes [`A_START`].

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use purlis_core::engine::Size;
use purlis_core::reopen::{Chat, Record};

use super::Chats;
use crate::host::SessionHost;
use crate::host::pretend::Pretend;
use crate::restoring::Gate;

const SIZE: Size = Size {
    columns: 80,
    rows: 24,
};

/// What one start costs on the pretend host: far less than a harness, its sandbox and its
/// proxy coming up, and enough to be told from nothing.
const A_START: Duration = Duration::from_millis(40);

/// The most registering a record may take, however many chats it holds: half of what forty
/// starts in turn take, and thousands of times what registering them does. A tenth of it
/// (160 ms) was missed by a runner busy enough to take 358 ms to register one chat (#7561);
/// a window that waited on forty starts still takes 1.6 s, twice this.
const STARTS_NOTHING_WITHIN: Duration = Duration::from_millis(800);

/// How long a test waits for what a thread behind it is doing, before it calls it stuck.
const SOON: Duration = Duration::from_secs(20);

/// Chats on `host`, in a project of their own, starting at most `most` at once.
fn chats_on(host: &Pretend, most: usize) -> (Chats, tempfile::TempDir) {
    let project = tempfile::tempdir().expect("a project");
    let chats = Chats::on_host(
        Box::new(|_| {}),
        Box::new(host.clone()),
        project.path().to_path_buf(),
    );
    let chats = Chats {
        // A gate of its own: a start one test hangs holds no other test's place.
        gate: Arc::new(Gate::letting(most, Duration::from_secs(600))),
        ..chats
    };
    (chats, project)
}

/// A record of `count` shells, numbered from 1 in order, the one numbered `front` in front.
fn a_record_of(count: u32, front: u32) -> Record {
    Record {
        chats: (1..=count)
            .map(|number| Chat {
                program: "/bin/sh".to_owned(),
                name: format!("chat {number}"),
                number: Some(number),
                active: number == front,
                ..Default::default()
            })
            .collect(),
        dealt: count,
        ..Record::default()
    }
}

fn names(chats: &[Chat]) -> Vec<String> {
    chats.iter().map(|chat| chat.name.clone()).collect()
}

fn until(what: &str, done: impl Fn() -> bool) {
    let began = Instant::now();
    while !done() {
        assert!(began.elapsed() < SOON, "still waiting: {what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// **The measurement.** The window can be used once a record is registered, and how long
/// that takes does not grow with the chats the record holds: forty chats whose starts take
/// forty milliseconds each used to be 1.6 s of the window waiting, and are none of it now.
#[test]
fn the_window_waits_no_longer_for_forty_chats_than_for_one() {
    for count in [1, 10, 40] {
        let host = Pretend::default();
        host.takes(A_START);
        let (chats, _project) = chats_on(&host, 4);

        let began = Instant::now();
        chats.begin_put_back(&a_record_of(count, 1), &|_| None, &|_| false);
        let usable = began.elapsed();

        assert!(
            host.asked().is_empty(),
            "registering a record started a chat"
        );
        assert_eq!(chats.drawn_now().len(), count as usize, "a tab each");
        // Forty starts in turn are 1.6 s. Registering them is well under a millisecond; the
        // line is far from both, so a busy machine does not move the answer. (Only the forty
        // are told from waiting by it: one start in turn is 40 ms, under the line.)
        assert!(
            usable < STARTS_NOTHING_WITHIN,
            "registering {count} chats took {usable:?}: the window waited on them"
        );

        let opened = chats.finish_put_back(SIZE);
        let all = began.elapsed();
        assert_eq!(opened.len(), count as usize);
        println!("restore N={count}: usable after {usable:?}, every chat started after {all:?}");
    }
}

#[test]
fn every_chat_has_its_tab_in_its_place_before_any_has_started() {
    let host = Pretend::default();
    let (chats, _project) = chats_on(&host, 2);

    chats.begin_put_back(&a_record_of(5, 3), &|_| None, &|_| false);

    let drawn = chats.drawn_now();
    assert_eq!(
        drawn.iter().map(|(one, _)| one.session).collect::<Vec<_>>(),
        [1, 2, 3, 4, 5],
        "each under the number it will start as, in the record's order"
    );
    assert!(drawn.iter().all(|(_, restoring)| *restoring));
    assert_eq!(
        drawn
            .iter()
            .filter(|(one, _)| one.in_front)
            .map(|(one, _)| one.session)
            .collect::<Vec<_>>(),
        [3],
        "the chat that was in front is the one in front"
    );
    assert!(chats.open_now().is_empty(), "none is open yet");

    chats.finish_put_back(SIZE);

    let drawn = chats.drawn_now();
    assert_eq!(
        drawn.iter().map(|(one, _)| one.session).collect::<Vec<_>>(),
        [1, 2, 3, 4, 5],
        "and each is the chat, in the same place"
    );
    assert!(drawn.iter().all(|(_, restoring)| !*restoring));
}

#[test]
fn the_chat_in_front_starts_first_and_the_rest_in_the_records_order() {
    let host = Pretend::default();
    let (chats, _project) = chats_on(&host, 1);

    chats.begin_put_back(&a_record_of(5, 4), &|_| None, &|_| false);
    chats.finish_put_back(SIZE);

    // The order each was taken in: which reaches the host first is not that order, since a
    // start waits for the host's answer with no place held.
    assert_eq!(*super::lock(&chats.taken), [4, 1, 2, 3, 5]);
    assert_eq!(host.asked().len(), 5);
}

/// The gate holds back what a start does before its line is composed, and not the wait for the
/// host's answer (felt speed round 2, H4): more of one project's starts wait on the host at once
/// than the two places it takes (`restoring::Gate::enter`). How many places there are at most is
/// `restoring::tests::no_more_start_at_once_than_the_gate_lets`.
#[test]
fn more_starts_wait_on_the_host_at_once_than_the_gate_has_places() {
    let host = Pretend::default();
    for number in 1..=12 {
        host.hangs_number(number);
    }
    let (chats, _project) = chats_on(&host, 3);
    chats.begin_put_back(&a_record_of(12, 1), &|_| None, &|_| false);

    std::thread::scope(|scope| {
        let starting = scope.spawn(|| chats.finish_put_back(SIZE));
        let side_by_side = within_soon(|| host.most_at_once() >= 3);
        for number in 1..=12 {
            host.lets_go(number);
        }
        assert_eq!(starting.join().expect("it finishes").len(), 12);
        assert!(
            side_by_side,
            "no more than two starts waited on the host at once"
        );
    });
}

#[test]
fn a_start_that_hangs_holds_up_no_other_chat() {
    let host = Pretend::default();
    host.hangs_number(2);
    // The fewest places a gate has (`restoring::at_once`).
    let (chats, _project) = chats_on(&host, 3);
    chats.begin_put_back(&a_record_of(8, 2), &|_| None, &|_| false);

    std::thread::scope(|scope| {
        let starting = scope.spawn(|| chats.finish_put_back(SIZE));

        until("every chat but the one that hangs", || {
            chats.open_now().len() == 7
        });
        let restoring: Vec<u32> = chats
            .drawn_now()
            .into_iter()
            .filter(|(_, restoring)| *restoring)
            .map(|(one, _)| one.session)
            .collect();
        assert_eq!(
            restoring,
            [2],
            "only the chat that hangs is still restoring"
        );

        host.lets_go(2);
        assert_eq!(starting.join().expect("it finishes").len(), 8);
    });
}

#[test]
fn a_chat_that_does_not_start_is_listed_so_in_its_place_and_the_rest_come_back() {
    let host = Pretend::default();
    host.takes(Duration::from_millis(3));
    // The later one is found out first: the earlier one's start is slower to be refused.
    host.refuses_number(2, "its program is gone");
    host.refuses_number(5, "its folder moved");
    let (chats, _project) = chats_on(&host, 3);

    chats.begin_put_back(&a_record_of(6, 5), &|_| None, &|_| false);
    let opened = chats.finish_put_back(SIZE);

    assert_eq!(
        opened.iter().map(|one| one.session).collect::<Vec<_>>(),
        [1, 3, 4, 6]
    );
    let would_not = chats.would_not_start();
    assert_eq!(
        would_not
            .iter()
            .map(|one| (one.name.as_str(), one.why.as_str()))
            .collect::<Vec<_>>(),
        [
            ("chat 2", "its program is gone"),
            ("chat 5", "its folder moved")
        ],
        "each with its reason, in the record's order"
    );
    // Still recorded, first, as every chat that did not start is.
    assert_eq!(
        names(&chats.record().chats),
        ["chat 2", "chat 5", "chat 1", "chat 3", "chat 4", "chat 6"]
    );
    assert!(chats.drawn_now().iter().all(|(_, restoring)| !*restoring));
}

#[test]
fn a_record_written_while_chats_come_back_holds_every_one_once_in_its_place() {
    let host = Pretend::default();
    host.hangs_number(1);
    host.hangs_number(4);
    let written: Arc<Mutex<Vec<Record>>> = Arc::default();
    let (chats, _project) = chats_on(&host, 4);
    let chats = Chats {
        record_it: {
            let written = Arc::clone(&written);
            Box::new(move |record| written.lock().unwrap().push(record.clone()))
        },
        ..chats
    };
    let all = ["chat 1", "chat 2", "chat 3", "chat 4", "chat 5"];
    chats.begin_put_back(&a_record_of(5, 4), &|_| None, &|_| false);
    assert_eq!(names(&chats.record().chats), all, "before any has started");

    std::thread::scope(|scope| {
        let starting = scope.spawn(|| chats.finish_put_back(SIZE));
        until("the three that do not hang", || chats.open_now().len() == 3);
        assert!(
            written.lock().unwrap().is_empty(),
            "a start of the launch wrote the record: it is written once, at the end"
        );

        // Anything else that changes meanwhile is written, with the two still to start.
        chats.bring_to_front(Some(3));
        let record = written.lock().unwrap().last().cloned().expect("it wrote");
        assert_eq!(names(&record.chats), all);
        let front: Vec<&str> = record
            .chats
            .iter()
            .filter(|chat| chat.active)
            .map(|chat| chat.name.as_str())
            .collect();
        // What is in front is the layout's to say (#4751), and the upgrade gave this record one
        // (#4758): chat 4's tab, the one in front at quit. Chat 3 has no tab, so bringing it
        // forward does not move the front, though it is a change, and it wrote the record.
        assert_eq!(front, ["chat 4"]);
        // The ones that started have a run of this launch; the two that have not are as
        // they were recorded, with no program.
        assert!(record.chats[1].identity.run.is_some());
        assert!(record.chats[0].identity.run.is_none() && record.chats[0].pid.is_none());

        host.lets_go(1);
        host.lets_go(4);
        starting.join().expect("it finishes");
    });

    let last = written.lock().unwrap().last().cloned().expect("it wrote");
    assert_eq!(names(&last.chats), all);
    assert!(last.chats.iter().all(|chat| chat.identity.run.is_some()));
}

/// A chat found not to start is listed so before it leaves the ones still to start, so a
/// record built between the two reads it in both. It is written once: twice, the next launch
/// would take the second for another chat, mint it an id and start both.
#[test]
fn a_record_built_as_a_chat_is_found_not_to_start_holds_it_once() {
    let host = Pretend::default();
    let (chats, _project) = chats_on(&host, 2);
    chats.begin_put_back(&a_record_of(3, 1), &|_| None, &|_| false);
    // As `start_what_is_coming` leaves it between its two steps: listed as one that did not
    // start, and still among the ones to start.
    let second = super::lock(&chats.coming)[1].clone();
    chats.did_not_come(super::Waiting {
        approval: None,
        chat: second.chat,
        why: "its program is gone".to_owned(),
        told: None,
    });

    let record = chats.record();

    assert_eq!(names(&record.chats), ["chat 2", "chat 1", "chat 3"]);
    let mut ids: Vec<_> = record
        .chats
        .iter()
        .filter_map(|chat| chat.identity.id.clone())
        .collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), 3, "each chat under an id of its own");
}

#[test]
fn a_quit_while_chats_come_back_keeps_the_ones_not_started_and_starts_no_more() {
    let host = Pretend::default();
    let (chats, project) = chats_on(&host, 1);
    chats.begin_put_back(&a_record_of(4, 1), &|_| None, &|_| false);
    // The gate's one place is taken, so every start of the launch waits at it. A start under
    // way as the quit begins is `a_start_that_returns_into_a_quit_keeps_its_chat_in_every_record_after`.
    let held = chats
        .gate
        .enter(project.path(), &|| crate::restoring::Rank {
            heavy: false,
            behind: false,
            hidden: false,
        });

    std::thread::scope(|scope| {
        let starting = scope.spawn(|| chats.finish_put_back(SIZE));

        let mut last = None;
        chats.write_last(|record| last = Some(record.clone()));
        assert_eq!(
            names(&last.expect("the quit wrote").chats),
            ["chat 1", "chat 2", "chat 3", "chat 4"],
            "every chat is kept for the next launch"
        );
        chats.end_all();

        drop(held);
        starting.join().expect("it finishes");
    });

    assert!(
        host.asked().is_empty(),
        "no chat started after the quit began"
    );
}

/// #3114: a start that returns once the quit has begun is ended, and its chat is still one to
/// start in any record written after, in front as it was. Taken out of the ones still to start
/// and then ended, it was in no list a record reads: a quit's record built a moment later lost it
/// for good (`planes::restoring_tests::a_quit_while_chats_come_back_leaves_every_chat_in_the_record`
/// failed so once on CI, without chat 5).
#[test]
fn a_start_that_returns_into_a_quit_keeps_its_chat_in_every_record_after() {
    let host = Pretend::default();
    host.hangs_number(1);
    host.hangs_number(2);
    let (chats, _project) = chats_on(&host, 1);
    chats.begin_put_back(&a_record_of(2, 1), &|_| None, &|_| false);

    std::thread::scope(|scope| {
        let starting = scope.spawn(|| chats.finish_put_back(SIZE));
        // Both, since a start waits on the host with no place held.
        until("both starts are under way", || host.most_at_once() == 2);
        // The quit begins: it writes its record, and nothing is written after it.
        chats.write_last(|_| {});
        host.lets_go(1);
        host.lets_go(2);
        starting.join().expect("it finishes");
    });

    assert!(
        host.running().is_empty(),
        "the starts that returned into the quit were ended"
    );
    let record = chats.record();
    assert_eq!(
        names(&record.chats),
        ["chat 1", "chat 2"],
        "a chat whose start returned into the quit is still kept for the next launch"
    );
    assert!(record.chats[0].active, "and it is still the one in front");
}

/// The one test that listens for what the window is told, so no other hears another's.
#[test]
fn the_window_is_told_as_each_chat_starts_or_does_not() {
    let host = Pretend::default();
    host.refuses_number(2, "its program is gone");
    let (chats, project) = chats_on(&host, 1);
    let told: Arc<Mutex<Vec<crate::restoring::Moved>>> = Arc::default();
    crate::restoring::telling({
        let (told, root) = (Arc::clone(&told), project.path().to_path_buf());
        Arc::new(move |moved| {
            if moved.root == root {
                told.lock().unwrap().push(moved);
            }
        })
    });

    chats.begin_put_back(&a_record_of(3, 3), &|_| None, &|_| false);
    chats.finish_put_back(SIZE);

    // In the order each settled, which two starts waiting on the host at once may swap.
    let told = told.lock().unwrap().clone();
    let mut each: Vec<(u32, Option<u32>)> = told
        .iter()
        .map(|moved| (moved.number, moved.session))
        .collect();
    each.sort_unstable();
    assert_eq!(each, [(1, Some(1)), (2, None), (3, Some(3))]);
    // Each counted as it settled: how many were left is said once each.
    let mut left: Vec<usize> = told.iter().map(|moved| moved.left).collect();
    left.sort_unstable();
    assert_eq!(left, [0, 1, 2]);
}

#[test]
fn a_chat_recorded_with_no_number_or_anothers_is_drawn_under_one_of_its_own() {
    let host = Pretend::default();
    let (chats, _project) = chats_on(&host, 2);
    let mut record = a_record_of(3, 1);
    record.chats[1].number = None;
    record.chats[2].number = Some(1);

    chats.begin_put_back(&record, &|_| None, &|_| false);
    let drawn: Vec<u32> = chats
        .drawn_now()
        .into_iter()
        .map(|(one, _)| one.session)
        .collect();
    assert_eq!(drawn, [1, 4, 5], "past every number the record holds");

    let opened = chats.finish_put_back(SIZE);
    assert_eq!(
        opened.iter().map(|one| one.session).collect::<Vec<_>>(),
        drawn,
        "and each starts as the number its tab was drawn under"
    );
}

/// Whether `done` holds within [`SOON`]: for a test that must let a hung start go before it
/// says what it found, or its thread is never joined.
fn within_soon(done: impl Fn() -> bool) -> bool {
    let began = Instant::now();
    while !done() {
        if began.elapsed() >= SOON {
            return false;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    true
}

/// Felt speed round 2, H4: a start kept its place at the gate while it waited for the session
/// host, so a launch's later chats queued behind programs that were only coming up (a shell that
/// needed 0.2 s waited 11 s). Once its line is composed it hands its place back.
#[test]
fn a_start_waiting_on_the_host_holds_no_place_at_the_gate() {
    let host = Pretend::default();
    host.hangs_number(1);
    host.hangs_number(2);
    // The fewest places a gate has: one project takes two of them.
    let (chats, _project) = chats_on(&host, 3);
    chats.begin_put_back(&a_record_of(4, 1), &|_| None, &|_| false);

    std::thread::scope(|scope| {
        let starting = scope.spawn(|| chats.finish_put_back(SIZE));
        let others_came = within_soon(|| chats.open_now().len() == 2);
        host.lets_go(1);
        host.lets_go(2);
        assert_eq!(starting.join().expect("it finishes").len(), 4);
        assert!(
            others_came,
            "the chats behind two starts waiting on the host did not start meanwhile"
        );
    });
}

/// Felt speed round 2, H4: a shell starts in a fraction of a second and a harness's start takes
/// seconds, so a launch's shells are taken before its harnesses, the one in front among them.
#[test]
fn a_launch_takes_its_shells_before_its_harnesses() {
    let host = Pretend::default();
    let (chats, _project) = chats_on(&host, 1);
    let mut record = a_record_of(4, 1);
    for number in [1, 2] {
        record.chats[number - 1].profile = Some("a-profile-no-test-has".to_owned());
    }

    chats.begin_put_back(&record, &|_| None, &|_| false);
    chats.finish_put_back(SIZE);

    assert_eq!(*super::lock(&chats.taken), [3, 4, 1, 2]);
}

/// Longer than an opening the slow log keeps ([`purlis_core::opening::SLOW_MS`]).
const A_SLOW_START: Duration = Duration::from_millis(1_100);

/// Chats on `host` whose openings go to the slow log at `log`.
fn chats_logging_to(host: &Pretend, log: &std::path::Path) -> (Chats, tempfile::TempDir) {
    let (chats, project) = chats_on(host, 4);
    let chats = Chats {
        slow_log: Some(log.to_path_buf()),
        ..chats
    };
    (chats, project)
}

/// The openings the slow log at `log` holds, oldest first.
fn openings_in(log: &std::path::Path) -> Vec<purlis_core::slowlog::Slow> {
    std::fs::read_to_string(log)
        .unwrap_or_default()
        .lines()
        .map(|line| serde_json::from_str(line).expect("a line of the slow log"))
        .collect()
}

/// **A slow put-back leaves a trace** (#8408): a relaunch that took minutes wrote nothing to
/// the slow log, and its app log filed the forge route's time under the sandbox's proxy.
#[cfg(feature = "forge-wiring")]
#[test]
fn a_slow_put_back_writes_an_opening_with_its_route_apart_from_its_proxy() {
    let host = Pretend::default();
    host.takes(A_SLOW_START);
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join(purlis_core::slowlog::FILE);
    let (chats, _project) = chats_logging_to(&host, &log);

    chats.begin_put_back(&a_record_of(1, 1), &|_| None, &|_| false);
    // One chat is started on this thread, so its start line is this thread's.
    assert_eq!(chats.finish_put_back(SIZE).len(), 1, "it started");

    let openings = openings_in(&log);
    let [
        purlis_core::slowlog::Slow::Opening {
            ms, phases, start, ..
        },
    ] = openings.as_slice()
    else {
        panic!("one opening, and nothing else: {openings:?}");
    };
    assert_eq!(*start, purlis_core::slowlog::Start::PutBack);
    assert!(*ms >= purlis_core::opening::SLOW_MS, "{ms} ms");
    assert!(
        phases.iter().any(|phase| phase.name == "route"),
        "{phases:?}"
    );
    let line = crate::starttiming::said().expect("a start line");
    assert!(line.starts_with("purlis: start of chat 1:"), "{line}");
    let route = line.find("route +").unwrap_or_else(|| panic!("{line}"));
    let proxy = line.find("proxy +").unwrap_or_else(|| panic!("{line}"));
    assert!(
        route < proxy,
        "the route is started before the proxy: {line}"
    );
}

/// **Retry now's start leaves the same trace** (#8408), named as Retry's.
#[test]
fn a_slow_retry_writes_an_opening_named_as_a_retry() {
    let host = Pretend::default();
    host.refuses_number(1, "no pseudo-terminal");
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join(purlis_core::slowlog::FILE);
    let (chats, _project) = chats_logging_to(&host, &log);
    chats.begin_put_back(&a_record_of(1, 1), &|_| None, &|_| false);
    assert!(chats.finish_put_back(SIZE).is_empty(), "it did not start");
    let waiting = chats.would_not_start();

    host.stops_refusing(1);
    host.takes(A_SLOW_START);
    chats.retry(&waiting[0].id, SIZE).expect("it starts now");

    let starts: Vec<_> = openings_in(&log)
        .into_iter()
        .map(|opening| match opening {
            purlis_core::slowlog::Slow::Opening { start, .. } => start,
            other => panic!("not an opening: {other:?}"),
        })
        .collect();
    assert_eq!(starts, [purlis_core::slowlog::Start::Retry]);
}

/// **A chat that comes back ended with its runner is put back open and never started** (#8471):
/// its tab is drawn under its number, its session host is told it has no program, so End and
/// close ask nothing there, and the launch starts every other chat.
#[test]
fn a_chat_ended_with_its_runner_is_put_back_open_and_never_started() {
    let host = Pretend::default();
    let (chats, _project) = chats_on(&host, 2);

    let mut record = a_record_of(3, 1);
    // It has a conversation, which went with its runner.
    record.chats[1].resume = Some(purlis_core::harness::SessionId::new("conv-2").unwrap());
    let ended = chats.begin_put_back(&record, &|_| None, &|chat| chat.number == Some(2));
    let opened = chats.finish_put_back(SIZE);

    assert_eq!(names(&ended), ["chat 2"], "answered, to be said ended");
    assert_eq!(
        opened.iter().map(|one| one.session).collect::<Vec<_>>(),
        [1, 3],
        "the others start"
    );
    assert_eq!(host.asked().len(), 2, "nothing started for it");
    assert!(
        chats.open_now().iter().any(|one| one.session == 2),
        "it is open"
    );
    assert!(
        chats
            .record()
            .chats
            .iter()
            .any(|chat| chat.number == Some(2) && chat.ended_with_its_runner),
        "the record a quit writes keeps it, marked ended with its runner for every launch after"
    );
    chats
        .ask_restart(2)
        .expect("the person asks for its restart");
    let refused = chats.restart(2, SIZE).expect_err("nothing resumes it");
    assert!(refused.contains("no longer keeps"), "{refused}");
    assert_eq!(host.asked().len(), 2, "still nothing started for it");
    assert_eq!(chats.close(2), Ok(()), "its close asks nothing of the host");
    assert!(!chats.open_now().iter().any(|one| one.session == 2));
}

/// Chats `1` and `3` started, and chat `2` put back ended with its runner (#8471).
fn one_put_back_ended_with_its_runner(host: &Pretend) -> Chats {
    let (chats, _project) = chats_on(host, 2);
    let mut record = a_record_of(3, 1);
    record.chats[1].resume = Some(purlis_core::harness::SessionId::new("conv-2").unwrap());
    chats.begin_put_back(&record, &|_| None, &|chat| chat.number == Some(2));
    chats.finish_put_back(SIZE);
    chats
}

/// **A chat put back ended with its runner is not started again without the sandbox** (#8471):
/// a sandbox block's Notice would start it on a conversation that went with that runner.
#[test]
fn a_chat_ended_with_its_runner_is_not_started_again_without_the_sandbox() {
    let host = Pretend::default();
    let chats = one_put_back_ended_with_its_runner(&host);

    let refused = chats
        .restart_without_sandbox(2, None, SIZE)
        .expect_err("nothing resumes it");

    assert!(refused.contains("no longer keeps"), "{refused}");
    assert_eq!(host.asked().len(), 2, "nothing started for it");
}

/// **A chat put back ended with its runner is not started again by a move** (#8471).
#[test]
fn a_chat_ended_with_its_runner_is_not_started_again_by_a_move() {
    let host = Pretend::default();
    let chats = one_put_back_ended_with_its_runner(&host);

    let refused = chats
        .start_again_held(2, SIZE)
        .expect_err("nothing resumes it");

    assert!(refused.contains("no longer keeps"), "{refused}");
    assert_eq!(host.asked().len(), 2, "nothing started for it");
}

/// Chats `1` to `3` started, chat `2` on a conversation of its own.
fn three_started(host: &Pretend) -> (Chats, tempfile::TempDir) {
    let (chats, project) = chats_on(host, 3);
    let mut record = a_record_of(3, 1);
    record.chats[1].resume = Some(purlis_core::harness::SessionId::new("conv-2").unwrap());
    chats.begin_put_back(&record, &|_| None, &|_| false);
    chats.finish_put_back(SIZE);
    (chats, project)
}

/// **A chat that ended with a gone runner while open is never started on its conversation
/// again** (#8486), as one a launch put back so is not (#8471): the window is told, to offer no
/// Restart chat, and the core refuses one asked all the same.
#[test]
fn a_chat_that_ended_with_a_gone_runner_while_open_is_refused_a_restart() {
    let host = Pretend::default();
    let (chats, _project) = three_started(&host);
    let started = host.asked().len();

    host.program_ends_with_its_runner(2);

    assert_eq!(
        chats.unresumable(2),
        Some(crate::chats::Unresumable::RunnerGone)
    );
    chats.ask_restart(2).expect("asked all the same");
    let refused = chats.restart(2, SIZE).expect_err("nothing resumes it");
    assert!(refused.contains("no longer keeps"), "{refused}");
    assert_eq!(host.asked().len(), started, "nothing started for it");
}

/// **A chat that ended with its pool forgotten is not started on its conversation either**
/// (#8486): purlis no longer reaches the runner that conversation is on.
#[test]
fn a_chat_that_ended_with_its_pool_forgotten_is_refused_a_restart() {
    let host = Pretend::default();
    let (chats, _project) = three_started(&host);
    let started = host.asked().len();

    host.program_ends_with_its_pool_forgotten(2);

    assert_eq!(
        chats.unresumable(2),
        Some(crate::chats::Unresumable::PoolForgotten)
    );
    chats.ask_restart(2).expect("asked all the same");
    let refused = chats.restart(2, SIZE).expect_err("nothing resumes it");
    assert!(refused.contains("pool was forgotten"), "{refused}");
    assert_eq!(host.asked().len(), started, "nothing started for it");
}

/// **A chat put back ended with its runner is said so to the window** (#8486): it has no
/// program, so its pane has no screen to watch.
#[test]
fn a_chat_put_back_ended_with_its_runner_is_said_to_have_no_screen() {
    let host = Pretend::default();
    let chats = one_put_back_ended_with_its_runner(&host);

    assert_eq!(
        chats.unresumable(2),
        Some(crate::chats::Unresumable::RunnerGoneBeforeThisLaunch)
    );
    assert_eq!(chats.unresumable(1), None, "a chat started at the launch");
}

/// **A chat lost with its host alone keeps its Restart chat** (#8486's guard): its conversation
/// is still where it was, and its restart is not refused for a runner.
#[test]
fn a_chat_lost_with_its_host_alone_is_not_said_unresumable() {
    let host = Pretend::default();
    let (chats, _project) = three_started(&host);

    host.program_ends_with_its_host(2);

    assert_eq!(chats.unresumable(2), None);
    chats.ask_restart(2).expect("asked");
    // This board heard of no conversation, which is a refusal of its own: not the runner's.
    let restarted = chats.restart(2, SIZE);
    assert!(
        !matches!(&restarted, Err(why) if why.contains("runner") || why.contains("pool")),
        "{restarted:?}"
    );
}

/// **A chat whose runner was left behind while open is never started on its conversation
/// again** (#8509, #8473): its conversation is in that runner's home on another engine, which
/// purlis never links to again. The window is told, to offer no Restart chat, and the core
/// refuses one asked all the same, in words of its own.
#[test]
fn a_chat_left_behind_while_open_is_refused_a_restart() {
    let host = Pretend::default();
    let (chats, _project) = three_started(&host);
    let started = host.asked().len();

    host.program_ends_left_behind(2, "purlis-runner-builds-home");

    assert_eq!(
        chats.unresumable(2),
        Some(crate::chats::Unresumable::RunnerLeftBehind)
    );
    chats.ask_restart(2).expect("asked all the same");
    let refused = chats.restart(2, SIZE).expect_err("nothing resumes it");
    assert!(refused.contains("left behind"), "{refused}");
    assert!(
        !refused.contains("no longer keeps"),
        "not said gone: {refused}"
    );
    assert_eq!(host.asked().len(), started, "nothing started for it");
}

/// **A chat left behind while open is judged by the container it was left in** (#8581): once
/// `purlis pool left-behind --remove` removed that runner, or a new runner of the same name holds a
/// home of the same name in another container, its conversation is gone, and it stands as a chat
/// whose runner went; the container its host named is what its lost chat is judged by too.
#[test]
fn a_chat_left_behind_while_open_stands_gone_once_its_container_no_longer_holds_its_home() {
    const LEFT_IN: &str = "b";
    let config = tempfile::tempdir().unwrap();
    let home = runners_left_behind(config.path(), &[LEFT_IN]);
    let host = Pretend::default();
    let (mut chats, _project) = three_started(&host);
    chats.keeping_pools_in(Some(config.path().to_path_buf()));

    host.program_ends_left_behind_in(2, &home, &LEFT_IN.repeat(64));

    assert_eq!(
        chats.left_behind_container(2),
        Some(LEFT_IN.repeat(64)),
        "what its lost chat is judged by"
    );
    assert_eq!(
        chats.unresumable(2),
        Some(crate::chats::Unresumable::RunnerLeftBehind),
        "its container still holds its home"
    );

    runners_left_behind(config.path(), &["c"]);
    assert_eq!(
        chats.unresumable(2),
        Some(crate::chats::Unresumable::RunnerGone),
        "a new runner of the same name holds a home of the same name"
    );

    runners_left_behind(config.path(), &[]);
    assert_eq!(
        chats.unresumable(2),
        Some(crate::chats::Unresumable::RunnerGone),
        "its runner was removed"
    );
}

/// The runners left behind under `config`, one named `first-old` for each container's letter in
/// `containers`, as `runners-left.json` records them (#6270). Answers the home volume of that
/// name, where there is one.
fn runners_left_behind(config: &std::path::Path, containers: &[&str]) -> String {
    use std::os::unix::fs::PermissionsExt as _;
    const IMAGE: &str = "ghcr.io/purlis/purlis-runner@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    let dir = purlis_core::machine::dir(config);
    std::fs::create_dir_all(&dir).unwrap();
    let runner = |container: &&str| {
        serde_json::json!({
            "name": "first-old",
            "pool": "first",
            "container": container.repeat(64),
            "image": IMAGE,
            "user": "10001:10001",
            "home": "/home/purlis",
            "engine": "ABCD:EFGH",
            "since": 1,
        })
    };
    let path = dir.join(purlis_core::runners::left::FILE);
    std::fs::write(
        &path,
        serde_json::json!({
            "version": 1,
            "runners": containers.iter().map(runner).collect::<Vec<_>>(),
        })
        .to_string(),
    )
    .unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    purlis_core::runners::left::read(config)
        .unwrap()
        .first()
        .map(purlis_core::runners::left::Left::volume)
        .unwrap_or_default()
}

/// **A chat a launch put back with its runner left behind is said so to the window** (#8509): it
/// has no program, so no screen, and its restart is refused as left behind, not gone.
#[test]
fn a_chat_put_back_left_behind_is_said_so_and_refused_a_restart() {
    let host = Pretend::default();
    let (chats, _project) = chats_on(&host, 2);
    let mut record = a_record_of(3, 1);
    record.chats[1].resume = Some(purlis_core::harness::SessionId::new("conv-2").unwrap());
    record.chats[1].left_behind_in = Some("purlis-runner-builds-home".to_owned());
    chats.begin_put_back(&record, &|_| None, &|chat| chat.number == Some(2));
    chats.finish_put_back(SIZE);

    assert_eq!(
        chats.unresumable(2),
        Some(crate::chats::Unresumable::RunnerLeftBehindBeforeThisLaunch)
    );
    chats.ask_restart(2).expect("asked all the same");
    let refused = chats.restart(2, SIZE).expect_err("nothing resumes it");
    assert!(refused.contains("left behind"), "{refused}");
    assert_eq!(host.asked().len(), 2, "nothing started for it");
}

/// **A home on a chat's record says nothing without the ended mark beside it** (#8509, review): a
/// chat the launch started is no chat left behind, whatever its record still names.
#[test]
fn a_home_without_the_ended_mark_is_no_chat_left_behind() {
    let host = Pretend::default();
    let (chats, _project) = chats_on(&host, 2);
    let mut record = a_record_of(3, 1);
    record.chats[1].resume = Some(purlis_core::harness::SessionId::new("conv-2").unwrap());
    record.chats[1].left_behind_in = Some("purlis-runner-builds-home".to_owned());
    // Nothing says chat 2 ended with its runner: it is started, as every other chat is.
    chats.begin_put_back(&record, &|_| None, &|_| false);
    chats.finish_put_back(SIZE);

    assert_eq!(chats.unresumable(2), None);
}

/// The id chat `number` of [`a_record_with_one_of_each`] is known by.
fn id_of(number: u32) -> String {
    format!("01J9CHAT{number:018}")
}

/// A record of four shells, each with an id and a folder of its own: `1` marked hibernated, `2`
/// to come back ended with its runner, `3` to start, and `4` refused by the host.
fn a_record_with_one_of_each(host: &Pretend) -> Record {
    let mut record = a_record_of(4, 3);
    for chat in &mut record.chats {
        let number = chat.number.expect("numbered");
        chat.identity.id = Some(id_of(number));
        chat.cwd = Some(std::path::PathBuf::from(format!("/folders/{number}")));
    }
    record.chats[0].hibernated = Some(purlis_core::reopen::Hibernation {
        by: purlis_core::reopen::HibernatedBy::Operator,
        at: 1_764_000_000,
    });
    host.refuses_number(4, "its program is gone");
    record
}

/// A chat without a program: its number, its id and the folder it stands in.
type Listed = (Option<u32>, Option<String>, String);

/// The numbers and ids of the chats without a program, with the folders they stand in.
fn without_a_program(chats: &Chats) -> Option<Vec<Listed>> {
    chats.without_a_program().map(|none| {
        none.into_iter()
            .map(|one| {
                let cwd = one
                    .cwd
                    .map(|at| at.display().to_string())
                    .unwrap_or_default();
                (one.number, one.id, cwd)
            })
            .collect()
    })
}

fn listed(numbers: &[u32]) -> Option<Vec<Listed>> {
    Some(
        numbers
            .iter()
            .map(|&number| {
                (
                    Some(number),
                    Some(id_of(number)),
                    format!("/folders/{number}"),
                )
            })
            .collect(),
    )
}

/// **The chats the window holds that no program runs for** (#8926): which sleep is not known
/// before a launch registers its record. Once it has, each one put back hibernated or ended with
/// its runner, and each still coming, is listed by its id and number with its folder; once the
/// rest have been tried, the hibernated, the ended and the one that would not start are, and the
/// one that started is not.
#[test]
fn the_chats_without_a_program_are_the_asleep_the_ended_the_coming_and_the_refused() {
    let host = Pretend::default();
    let (chats, _project) = chats_on(&host, 2);
    let record = a_record_with_one_of_each(&host);

    assert_eq!(
        without_a_program(&chats),
        None,
        "before the put back begins"
    );

    let ended = chats.begin_put_back(&record, &|_| None, &|chat| chat.number == Some(2));
    assert_eq!(names(&ended), ["chat 2"]);
    assert_eq!(
        without_a_program(&chats),
        listed(&[1, 2, 3, 4]),
        "asleep, ended with its runner, and two still coming"
    );

    let opened = chats.finish_put_back(SIZE);
    assert_eq!(
        opened.iter().map(|one| one.session).collect::<Vec<_>>(),
        [3]
    );
    assert_eq!(
        without_a_program(&chats),
        listed(&[1, 2, 4]),
        "the one that started has a program; the one refused is waiting to start"
    );
}

/// **A refused record leaves the chats without a program not known** (#8926's review): what its
/// put back registered is not what the chats are, so from its start, and after, none is listed,
/// and the sweeper keeps every claim of a chat not open by its id. A record read again tells it
/// again.
#[test]
fn a_refused_record_leaves_the_chats_without_a_program_not_known() {
    let host = Pretend::default();
    let (chats, _project) = chats_on(&host, 2);

    chats.put_back_unread(true);
    chats.begin_put_back(&Record::default(), &|_| None, &|_| false);
    assert_eq!(without_a_program(&chats), None, "while it is put back");
    chats.finish_put_back(SIZE);
    assert_eq!(without_a_program(&chats), None, "once it is over");

    chats.put_back_unread(false);
    let record = a_record_with_one_of_each(&host);
    chats.begin_put_back(&record, &|_| None, &|_| false);
    chats.finish_put_back(SIZE);
    assert_eq!(
        without_a_program(&chats).map(|none| none.len()),
        Some(2),
        "read on a Retry: the hibernated chat and the refused one"
    );
}
