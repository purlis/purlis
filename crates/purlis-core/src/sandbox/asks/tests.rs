// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The live ask (#1666): a connection to a host nothing lists is held while the person is asked,
//! and the person's answer, from the window alone, lets it on or refuses it.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::{Answer, Asks, Heard};
use crate::sandbox::hosts::Host;
use crate::sandbox::reach::By;

/// A board that holds for `hold` and groups for `group`, and what it told.
fn board(hold: Duration, group: Duration) -> (Arc<Asks>, Arc<Mutex<Vec<Heard>>>) {
    let heard: Arc<Mutex<Vec<Heard>>> = Arc::default();
    let told = Arc::clone(&heard);
    let asks = Asks::timed(
        Arc::new(move |one: Heard| told.lock().unwrap().push(one)),
        hold,
        group,
    );
    (Arc::new(asks), heard)
}

fn host(typed: &str) -> Host {
    Host::parse(typed).unwrap()
}

/// Holds `host` on `port` on a thread of its own, deciding by the board's live hosts on `[443]`.
fn held(asks: &Arc<Asks>, host: &'static str, port: u16) -> std::thread::JoinHandle<Answer> {
    let asks = Arc::clone(asks);
    std::thread::spawn(move || asks.hold(host, port, &[443]))
}

/// Waits until the board says it holds `n` connections.
fn until_holding(asks: &Asks, n: usize) {
    for _ in 0..500 {
        if asks.holding() == n {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the board never held {n}");
}

#[test]
fn a_held_connection_goes_on_once_its_host_is_allowed() {
    let (asks, heard) = board(Duration::from_secs(30), Duration::from_millis(50));
    let waiting = held(&asks, "api.example.com", 443);
    until_holding(&asks, 1);
    std::thread::sleep(Duration::from_millis(120));
    assert_eq!(
        *heard.lock().unwrap(),
        vec![Heard::Asked(vec!["api.example.com:443".to_owned()])],
        "the person is asked while the connection waits"
    );
    let retry = asks.allow(&host("api.example.com"), By::You);
    assert!(
        retry.is_empty(),
        "nothing gave up, so nothing is told to retry"
    );
    assert_eq!(waiting.join().unwrap(), Answer::Allowed(By::You));
    assert_eq!(asks.holding(), 0);
}

#[test]
fn a_held_connection_nobody_answers_gives_up_and_a_later_allow_says_retry() {
    let (asks, heard) = board(Duration::from_millis(150), Duration::from_millis(20));
    let answer = held(&asks, "api.example.com", 443).join().unwrap();
    assert_eq!(answer, Answer::TimedOut);
    assert!(
        heard
            .lock()
            .unwrap()
            .contains(&Heard::TimedOut("api.example.com:443".to_owned())),
        "the timeout is told, so it is recorded: {:?}",
        heard.lock().unwrap()
    );
    let retry = asks.allow(&host("api.example.com"), By::Chat);
    assert_eq!(retry, vec!["api.example.com:443".to_owned()]);
    // Told once: a second Allow of it has nothing left to retry.
    assert!(asks.allow(&host("api.example.com"), By::Chat).is_empty());
    // And the next connection to it goes straight on.
    assert_eq!(
        asks.hold("api.example.com", 443, &[443]),
        Answer::Allowed(By::Chat)
    );
}

#[test]
fn new_hosts_within_the_group_window_are_one_ask_each_named_whole() {
    let (asks, heard) = board(Duration::from_secs(30), Duration::from_millis(300));
    let one = held(&asks, "api.example.com", 443);
    until_holding(&asks, 1);
    let two = held(&asks, "cdn.example.net", 443);
    let three = held(&asks, "api.example.com", 443);
    until_holding(&asks, 3);
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(
        *heard.lock().unwrap(),
        vec![Heard::Asked(vec![
            "api.example.com:443".to_owned(),
            "cdn.example.net:443".to_owned(),
        ])],
        "one ask, each host once and whole"
    );
    // A host after the window is a new ask.
    let four = held(&asks, "late.example.org", 443);
    until_holding(&asks, 4);
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(
        heard.lock().unwrap().last(),
        Some(&Heard::Asked(vec!["late.example.org:443".to_owned()]))
    );
    asks.keep_blocked(&host("api.example.com"));
    asks.keep_blocked(&host("cdn.example.net"));
    asks.keep_blocked(&host("late.example.org"));
    for waiting in [one, two, three, four] {
        assert_eq!(waiting.join().unwrap(), Answer::Refused);
    }
}

#[test]
fn keep_blocked_refuses_what_is_held_and_what_comes_after() {
    let (asks, _) = board(Duration::from_secs(30), Duration::from_millis(10));
    let waiting = held(&asks, "api.example.com", 443);
    until_holding(&asks, 1);
    asks.keep_blocked(&host("api.example.com"));
    assert_eq!(waiting.join().unwrap(), Answer::Refused);
    assert_eq!(asks.hold("api.example.com", 443, &[443]), Answer::Refused);
    // Another host is still asked about.
    let other = held(&asks, "other.example.com", 443);
    until_holding(&asks, 1);
    asks.allow(&host("other.example.com"), By::You);
    assert_eq!(other.join().unwrap(), Answer::Allowed(By::You));
}

#[test]
fn an_allow_after_keep_blocked_lets_it_through() {
    let (asks, _) = board(Duration::from_secs(30), Duration::from_millis(10));
    asks.keep_blocked(&host("api.example.com"));
    asks.allow(&host("api.example.com"), By::You);
    assert_eq!(
        asks.hold("api.example.com", 443, &[443]),
        Answer::Allowed(By::You)
    );
}

/// The later answer wins: Keep blocked after an Allow of the same host ends the Allow for the
/// chat's connections and for what a run for it is held to, at every scope.
#[test]
fn keep_blocked_after_an_allow_of_the_host_ends_the_allow() {
    let (asks, _) = board(Duration::from_millis(100), Duration::from_millis(10));
    asks.allow(&host("api.example.com"), By::Chat);
    asks.allow(&host("api.example.com"), By::You);

    asks.keep_blocked(&host("api.example.com"));

    assert_eq!(asks.hold("api.example.com", 443, &[443]), Answer::Refused);
    assert_eq!(asks.allows("api.example.com", 443, &[443]), None);
    assert!(asks.allowed_live().is_empty(), "{:?}", asks.allowed_live());
}

/// Keep blocked of one host ends a broader Allow that covers it too, and an Allow of a host it
/// does not touch stays.
#[test]
fn keep_blocked_ends_an_allow_that_covers_it_and_leaves_others() {
    let (asks, _) = board(Duration::from_millis(100), Duration::from_millis(10));
    asks.allow(&host("*.example.com"), By::Chat);
    asks.allow(&host("other.example.org"), By::Chat);

    asks.keep_blocked(&host("api.example.com"));

    assert_eq!(asks.hold("api.example.com", 443, &[443]), Answer::Refused);
    assert_eq!(
        asks.allowed_live(),
        [("other.example.org".to_owned(), By::Chat)]
    );
}

/// And an Allow after Keep blocked wins again, for connections and runs alike.
#[test]
fn an_allow_after_keep_blocked_is_allowed_live_again() {
    let (asks, _) = board(Duration::from_millis(100), Duration::from_millis(10));
    asks.allow(&host("api.example.com"), By::Chat);
    asks.keep_blocked(&host("api.example.com"));

    asks.allow(&host("api.example.com"), By::Chat);

    assert_eq!(
        asks.hold("api.example.com", 443, &[443]),
        Answer::Allowed(By::Chat)
    );
    assert_eq!(
        asks.allowed_live(),
        [("api.example.com".to_owned(), By::Chat)]
    );
}

#[test]
fn an_allow_held_to_a_port_lets_only_that_port_on() {
    let (asks, _) = board(Duration::from_millis(100), Duration::from_millis(10));
    asks.allow(&host("db.example.com:5432"), By::You);
    assert_eq!(
        asks.hold("db.example.com", 5432, &[443]),
        Answer::Allowed(By::You)
    );
    assert_eq!(asks.hold("db.example.com", 443, &[443]), Answer::TimedOut);
}

#[test]
fn a_removed_allow_reaches_nothing_again() {
    let (asks, _) = board(Duration::from_millis(100), Duration::from_millis(10));
    asks.allow(&host("api.example.com"), By::You);
    asks.forget(&host("api.example.com"), By::You);
    assert_eq!(asks.hold("api.example.com", 443, &[443]), Answer::TimedOut);
}

#[test]
fn removing_an_allow_at_one_scope_leaves_the_same_host_at_another() {
    let (asks, _) = board(Duration::from_millis(100), Duration::from_millis(10));
    asks.allow(&host("api.example.com"), By::Chat);
    asks.allow(&host("api.example.com"), By::You);
    asks.forget(&host("api.example.com"), By::You);
    assert_eq!(
        asks.hold("api.example.com", 443, &[443]),
        Answer::Allowed(By::Chat)
    );
}

#[test]
fn past_the_most_it_holds_a_connection_is_refused_at_once_not_held() {
    let (asks, heard) = board(Duration::from_secs(30), Duration::from_millis(10));
    let names: Vec<&'static str> = (0..super::MOST_HELD)
        .map(|n| &*Box::leak(format!("h{n}.example.com").into_boxed_str()))
        .collect();
    let waiting: Vec<_> = names.iter().map(|name| held(&asks, name, 443)).collect();
    until_holding(&asks, super::MOST_HELD);
    assert_eq!(asks.hold("one-more.example.com", 443, &[443]), Answer::Busy);
    for name in &names {
        asks.keep_blocked(&host(name));
    }
    for one in waiting {
        assert_eq!(one.join().unwrap(), Answer::Refused);
    }
    let told = heard.lock().unwrap();
    assert!(
        told.iter().all(|one| match one {
            Heard::Asked(hosts) => !hosts.iter().any(|h| h.starts_with("one-more")),
            Heard::TimedOut(_) | Heard::UsedNext(_) | Heard::DroppedNext(_) => true,
        }),
        "a connection refused for want of room is not asked about: {told:?}"
    );
}

#[test]
fn with_nobody_to_ask_a_connection_is_refused_at_once_not_held_its_minute() {
    let (asks, heard) = board(Duration::from_secs(30), Duration::from_millis(10));
    let listening = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let can = Arc::clone(&listening);
    let asks = Arc::try_unwrap(asks)
        .unwrap()
        .asking_while(Arc::new(move || {
            can.load(std::sync::atomic::Ordering::SeqCst)
        }));
    let started = std::time::Instant::now();
    assert_eq!(
        asks.hold("api.example.com", 443, &[443]),
        Answer::NobodyToAsk
    );
    assert!(started.elapsed() < Duration::from_millis(200), "not held");
    assert_eq!(asks.holding(), 0);
    assert!(heard.lock().unwrap().is_empty(), "nobody was asked");
    assert!(
        !asks.asks_about(&host("api.example.com")),
        "no ask is left waiting"
    );
    // Once a Notice can be raised, the next connection to it is asked about as any other.
    listening.store(true, std::sync::atomic::Ordering::SeqCst);
    let asks = Arc::new(asks);
    let waiting = held(&asks, "api.example.com", 443);
    until_holding(&asks, 1);
    asks.allow(&host("api.example.com"), By::You);
    assert_eq!(waiting.join().unwrap(), Answer::Allowed(By::You));
}

#[test]
fn with_nobody_to_ask_a_host_allowed_live_or_kept_blocked_is_still_answered_so() {
    let (asks, _) = board(Duration::from_secs(30), Duration::from_millis(10));
    let asks = Arc::try_unwrap(asks)
        .unwrap()
        .asking_while(Arc::new(|| false));
    asks.allow(&host("api.example.com"), By::Chat);
    asks.keep_blocked(&host("bad.example.com"));
    assert_eq!(
        asks.hold("api.example.com", 443, &[443]),
        Answer::Allowed(By::Chat)
    );
    assert_eq!(asks.hold("bad.example.com", 443, &[443]), Answer::Refused);
}

#[test]
fn a_held_ask_names_a_host_as_the_proxy_heard_it_never_a_wildcard() {
    let (asks, heard) = board(Duration::from_millis(80), Duration::from_millis(10));
    assert_eq!(asks.hold("API.Example.COM.", 443, &[443]), Answer::TimedOut);
    assert_eq!(
        heard.lock().unwrap().first(),
        Some(&Heard::Asked(vec!["api.example.com:443".to_owned()]))
    );
}

#[test]
fn a_host_allowed_already_since_the_chat_started_goes_on_at_once_and_is_never_asked() {
    let (asks, heard) = board(Duration::from_secs(30), Duration::from_millis(500));
    let asks = Arc::try_unwrap(asks)
        .unwrap()
        .knowing(Arc::new(|host: &Host| {
            Host::parse("*.blob.core.windows.net")
                .unwrap()
                .covers(host)
                .then_some(By::You)
        }));
    let started = std::time::Instant::now();
    assert_eq!(
        asks.hold("results.blob.core.windows.net", 443, &[443]),
        Answer::Allowed(By::You)
    );
    assert!(started.elapsed() < Duration::from_millis(200), "not held");
    assert!(heard.lock().unwrap().is_empty(), "never asked");
}

/// A board whose chat finds `*.blob.core.windows.net` allowed already, as the hosts lists say.
fn knowing_blob() -> Asks {
    let (asks, _) = board(Duration::from_millis(100), Duration::from_millis(10));
    Arc::try_unwrap(asks)
        .unwrap()
        .knowing(Arc::new(|host: &Host| {
            Host::parse("*.blob.core.windows.net")
                .unwrap()
                .covers(host)
                .then_some(By::You)
        }))
}

/// Keep blocked holds for this chat even for a host it finds allowed already: the later answer
/// wins, and the host is not allowed live for it.
#[test]
fn keep_blocked_holds_even_for_a_host_allowed_already() {
    let asks = knowing_blob();

    asks.keep_blocked(&host("results.blob.core.windows.net"));

    assert_eq!(
        asks.hold("results.blob.core.windows.net", 443, &[443]),
        Answer::Refused
    );
    assert!(asks.allowed_live().is_empty(), "{:?}", asks.allowed_live());
    // Another host it allows already still goes on at once.
    assert_eq!(
        asks.hold("other.blob.core.windows.net", 443, &[443]),
        Answer::Allowed(By::You)
    );
}

/// And a later Allow wins over that Keep blocked again.
#[test]
fn an_allow_after_keep_blocked_of_a_host_allowed_already_lets_it_on() {
    let asks = knowing_blob();
    asks.keep_blocked(&host("results.blob.core.windows.net"));

    asks.allow(&host("results.blob.core.windows.net"), By::Chat);

    assert_eq!(
        asks.hold("results.blob.core.windows.net", 443, &[443]),
        Answer::Allowed(By::Chat)
    );
}

#[test]
fn after_a_timeout_or_keep_blocked_the_host_is_no_longer_said_to_be_waiting() {
    let (asks, heard) = board(Duration::from_millis(100), Duration::from_millis(10));
    assert_eq!(asks.hold("api.example.com", 443, &[443]), Answer::TimedOut);
    assert!(!asks.asks_about(&host("api.example.com")));
    // A later connection is asked about again, not held a minute in silence.
    assert_eq!(asks.hold("api.example.com", 443, &[443]), Answer::TimedOut);
    let asked = heard
        .lock()
        .unwrap()
        .iter()
        .filter(|one| matches!(one, Heard::Asked(_)))
        .count();
    assert_eq!(asked, 2);
    let (asks, _) = board(Duration::from_secs(30), Duration::from_millis(10));
    let waiting = held(&asks, "api.example.com", 443);
    until_holding(&asks, 1);
    assert!(asks.asks_about(&host("api.example.com")));
    asks.keep_blocked(&host("api.example.com"));
    assert_eq!(waiting.join().unwrap(), Answer::Refused);
    assert!(!asks.asks_about(&host("api.example.com")));
}

#[test]
fn a_host_allowed_live_reaches_a_run_started_after_and_a_removed_one_does_not() {
    use crate::sandbox::reach::{Decision, Reach};
    use crate::sandbox::tunnel::{Client, Route, route};
    let (asks, _) = board(Duration::from_millis(100), Duration::from_millis(10));
    let dsn = "postgres://app@db.example.com:6543/app";
    asks.allow(&host("db.example.com:6543"), By::Chat);
    let live = asks.allowed_live();
    assert_eq!(live, vec![("db.example.com:6543".to_owned(), By::Chat)]);
    // Decided at the scope the person chose, as the chat's own proxy decides it (#1708).
    match route(dsn, &Client::default(), &Reach::of(live), Some(&[])) {
        Route::Through(_, decision) => assert_eq!(decision, Decision::Allowed(By::Chat)),
        other => panic!("not tunnelled: {other:?}"),
    }
    asks.forget(&host("db.example.com:6543"), By::Chat);
    assert!(asks.allowed_live().is_empty());
    assert!(matches!(
        route(
            dsn,
            &Client::default(),
            &Reach::of(asks.allowed_live()),
            Some(&[])
        ),
        Route::Refused(_)
    ));
}

/// #2510: a service of this machine left out of a chat's plan, once allowed, lets a connection
/// held on it on, by any of its loopback spellings, and only on its port; it is never told as a
/// host allowed live, since it is no grant. Kept blocked, it is refused; forgotten, asked again.
#[test]
fn a_service_left_out_once_allowed_lets_only_its_port_on_and_is_no_grant() {
    let (asks, _) = board(Duration::from_secs(30), Duration::from_millis(10));
    let waiting = held(&asks, "127.0.0.1", 5432);
    until_holding(&asks, 1);

    assert!(asks.allow_left_out(5432).is_empty(), "nothing gave up");

    assert_eq!(waiting.join().unwrap(), Answer::Allowed(By::Chat));
    assert_eq!(
        asks.hold("localhost", 5432, &[443]),
        Answer::Allowed(By::Chat)
    );
    assert!(asks.allowed_live().is_empty(), "no grant");

    asks.keep_left_out_blocked(5432);
    assert_eq!(asks.hold("127.0.0.1", 5432, &[443]), Answer::Refused);

    asks.allow_left_out(5432);
    asks.forget_left_out(5432);
    let (short, _) = board(Duration::from_millis(50), Duration::from_millis(10));
    short.allow_left_out(5433);
    short.forget_left_out(5433);
    assert_eq!(
        short.hold("127.0.0.1", 5433, &[443]),
        Answer::TimedOut,
        "asked again"
    );
}

// #6007, ADR 0121 decision 13: while the person is Quiet, a held connection is held open past
// its minute, and times out as Quiet ends.

#[test]
fn while_held_open_a_connection_waits_past_its_hold_and_an_allow_still_carries_it() {
    let (asks, _) = board(Duration::from_millis(100), Duration::from_millis(10));
    asks.hold_open(true);
    let waiting = held(&asks, "api.example.com", 443);
    until_holding(&asks, 1);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(asks.holding(), 1, "still held, three holds later");

    asks.allow(&host("api.example.com"), By::Chat);

    assert_eq!(waiting.join().unwrap(), Answer::Allowed(By::Chat));
}

#[test]
fn as_holding_open_ends_a_connection_past_its_hold_times_out_at_once_and_is_told() {
    let (asks, heard) = board(Duration::from_millis(100), Duration::from_millis(10));
    asks.hold_open(true);
    let waiting = held(&asks, "api.example.com", 443);
    until_holding(&asks, 1);
    std::thread::sleep(Duration::from_millis(250));

    asks.hold_open(false);

    assert_eq!(waiting.join().unwrap(), Answer::TimedOut);
    assert!(
        heard
            .lock()
            .unwrap()
            .contains(&Heard::TimedOut("api.example.com:443".to_owned()))
    );
}

#[test]
fn a_connection_held_open_still_gives_up_at_the_most_it_is_held_open() {
    let (asks, _) = board(Duration::from_millis(50), Duration::from_millis(10));
    let asks = Arc::new(
        Arc::try_unwrap(asks)
            .unwrap()
            .held_open_at_most(Duration::from_millis(200)),
    );
    asks.hold_open(true);
    let began = std::time::Instant::now();

    assert_eq!(
        held(&asks, "api.example.com", 443).join().unwrap(),
        Answer::TimedOut
    );
    assert!(began.elapsed() >= Duration::from_millis(200));
}

/// R-290 (Q240): the chat moved on from a held connection, so the board gives it up now: it is
/// refused as a timeout is, told as one, so the one path that writes a timeout's block writes
/// it. A retry to the same host after that is a new ask the person sees, never a hold nobody
/// sees.
#[test]
fn a_held_connection_given_up_times_out_now_and_a_retry_is_asked_again() {
    let (asks, heard) = board(Duration::from_secs(30), Duration::from_millis(20));
    let waiting = held(&asks, "api.example.com", 443);
    until_holding(&asks, 1);
    std::thread::sleep(Duration::from_millis(80));
    assert!(!asks.give_up("other.example.com:443"), "nothing held there");
    assert!(asks.give_up("api.example.com:443"), "one held there");
    assert_eq!(waiting.join().unwrap(), Answer::TimedOut);
    assert_eq!(
        *heard.lock().unwrap(),
        vec![
            Heard::Asked(vec!["api.example.com:443".to_owned()]),
            Heard::TimedOut("api.example.com:443".to_owned()),
        ]
    );
    let retry = held(&asks, "api.example.com", 443);
    until_holding(&asks, 1);
    std::thread::sleep(Duration::from_millis(80));
    assert_eq!(
        heard.lock().unwrap().last(),
        Some(&Heard::Asked(vec!["api.example.com:443".to_owned()])),
        "the retry is asked about again"
    );
    asks.keep_blocked(&host("api.example.com"));
    assert_eq!(retry.join().unwrap(), Answer::Refused);
}

/// R-290 (Q240): an Allow that reaches a held connection before the board gives it up carries
/// it, and nothing is told timed out, so no block is written for a connection that went on.
#[test]
fn an_allow_before_the_give_up_carries_the_connection_and_tells_no_timeout() {
    let (asks, heard) = board(Duration::from_secs(30), Duration::from_millis(20));
    let waiting = held(&asks, "api.example.com", 443);
    until_holding(&asks, 1);
    asks.allow(&host("api.example.com"), By::Chat);
    asks.give_up("api.example.com:443");
    assert_eq!(waiting.join().unwrap(), Answer::Allowed(By::Chat));
    assert!(
        !heard
            .lock()
            .unwrap()
            .iter()
            .any(|one| matches!(one, Heard::TimedOut(_))),
        "no timeout told: {:?}",
        heard.lock().unwrap()
    );
}

/// **Allow next time, from a block** (T1-34, R-291, Q188): once the chat stopped waiting on a
/// held connection, its block's Allow next time makes a grant with no ask open. "Once" is used
/// up by the chat's next attempt at that target, which goes on with no new ask, and is listed
/// until then; a wider label's grant stays until it is removed.
#[test]
fn a_grant_from_a_block_with_no_open_ask_lets_the_next_attempt_through_once() {
    let (asks, heard) = board(Duration::from_millis(150), Duration::from_millis(20));
    // The block: a held connection nobody answered, so no ask is open on it now.
    assert_eq!(
        held(&asks, "api.example.com", 443).join().unwrap(),
        Answer::TimedOut
    );
    assert!(!asks.asks_about(&host("api.example.com")), "no ask is open");
    heard.lock().unwrap().clear();

    // Allow next time · once, by the block's target.
    asks.allow_next(&host("api.example.com:443"));
    assert_eq!(
        asks.next_attempts(),
        vec!["api.example.com:443".to_owned()],
        "listed until it is used"
    );
    assert_eq!(asks.holding(), 0, "nothing is held for it");

    // The chat's next attempt goes on at once, with no new ask, as the person's grant (Q278:
    // never one the chat holds), and the grant is gone, told as used up so it is audited.
    assert_eq!(
        asks.hold("api.example.com", 443, &[443]),
        Answer::Allowed(By::You)
    );
    assert_eq!(
        *heard.lock().unwrap(),
        vec![Heard::UsedNext("api.example.com:443".to_owned())],
        "nothing was asked"
    );
    assert!(asks.next_attempts().is_empty(), "used, it is gone");
    assert!(
        asks.allowed_live().is_empty(),
        "once is never a live Allow that stays"
    );
    // So the attempt after it is held and asked about again.
    assert_eq!(
        held(&asks, "api.example.com", 443).join().unwrap(),
        Answer::TimedOut
    );

    // Another host's attempt never uses it.
    asks.allow_next(&host("api.example.com:443"));
    assert_eq!(
        held(&asks, "other.example.com", 443).join().unwrap(),
        Answer::TimedOut
    );
    assert_eq!(asks.next_attempts().len(), 1, "still waiting for its own");
    // Removed before it is used, it lets nothing on.
    asks.forget_next(&host("api.example.com:443"));
    assert!(asks.next_attempts().is_empty());
    assert_eq!(
        held(&asks, "api.example.com", 443).join().unwrap(),
        Answer::TimedOut
    );

    // A wider label's grant stays until it is removed: every attempt goes on.
    asks.allow(&host("api.example.com"), By::You);
    for _ in 0..3 {
        assert_eq!(
            asks.hold("api.example.com", 443, &[443]),
            Answer::Allowed(By::You)
        );
    }
    asks.forget(&host("api.example.com"), By::You);
    assert_eq!(
        held(&asks, "api.example.com", 443).join().unwrap(),
        Answer::TimedOut
    );
}

/// The later answer wins (T1-34): Keep blocked after Allow next time ends it.
#[test]
fn keep_blocked_after_allow_next_time_ends_it() {
    let (asks, _) = board(Duration::from_millis(100), Duration::from_millis(20));
    asks.allow_next(&host("api.example.com:443"));
    asks.keep_blocked(&host("api.example.com"));
    assert!(asks.next_attempts().is_empty());
    assert_eq!(asks.hold("api.example.com", 443, &[443]), Answer::Refused);
}

/// **An attempt already held when Allow next time · once lands takes it** (Q278): the chat's
/// connection waiting on its ask goes on at once, as the person's grant, the once is used up,
/// and its use is told, so it is audited.
///
/// Mutation it kills: the waiting once left unread by the hold's wait loop (the held
/// connection waits out its hold and times out, the once left waiting).
#[test]
fn an_attempt_already_held_when_allow_next_time_lands_takes_it() {
    let (asks, heard) = board(Duration::from_secs(30), Duration::from_millis(20));
    let waiting = held(&asks, "api.example.com", 443);
    until_holding(&asks, 1);
    asks.allow_next(&host("api.example.com:443"));
    assert_eq!(waiting.join().unwrap(), Answer::Allowed(By::You));
    assert!(asks.next_attempts().is_empty(), "used up");
    assert!(
        heard
            .lock()
            .unwrap()
            .contains(&Heard::UsedNext("api.example.com:443".to_owned())),
        "{:?}",
        heard.lock().unwrap()
    );
    assert!(
        !heard
            .lock()
            .unwrap()
            .iter()
            .any(|one| matches!(one, Heard::TimedOut(_))),
        "no timeout"
    );
}

/// **A waiting once that ends without its attempt is told** (Q278), so it is audited: put out
/// by the newest past the most a board keeps, and ended by a Keep blocked that covers it (the
/// later answer wins). The ones kept stay listed.
///
/// Mutations it kills: the eviction's tell deleted, and the Keep blocked's tell deleted.
#[test]
fn a_waiting_once_put_out_or_ended_by_keep_blocked_is_told() {
    let (asks, heard) = board(Duration::from_millis(100), Duration::from_millis(20));
    for n in 0..=super::MOST_KEPT {
        asks.allow_next(&host(&format!("h{n}.example.com:443")));
    }
    assert_eq!(asks.next_attempts().len(), super::MOST_KEPT);
    assert_eq!(
        *heard.lock().unwrap(),
        vec![Heard::DroppedNext("h0.example.com:443".to_owned())],
        "the oldest is put out, and told"
    );
    heard.lock().unwrap().clear();
    asks.keep_blocked(&host("h1.example.com"));
    assert_eq!(
        *heard.lock().unwrap(),
        vec![Heard::DroppedNext("h1.example.com:443".to_owned())]
    );
    assert!(
        !asks
            .next_attempts()
            .contains(&"h1.example.com:443".to_owned())
    );
}

/// **The `asks` family** (Q308, instruction 50): enforced, a host nothing lists is held while the
/// person is asked; off or logged, it is answered Allow for this chat at once, nobody asked, and
/// the board tells who keeps the log. The person's Keep blocked holds in every mode.
#[test]
fn a_host_ask_is_answered_allow_where_the_policy_does_not_enforce_asks() {
    // Enforced: no answering, so the board holds it and asks, giving up after its hold.
    let (enforced, heard) = board(Duration::from_millis(50), Duration::from_millis(1));
    assert_ne!(
        enforced.hold("api.example.com", 443, &[443]),
        Answer::Allowed(By::Chat)
    );
    assert!(
        heard
            .lock()
            .unwrap()
            .iter()
            .any(|one| matches!(one, Heard::Asked(_)))
    );
    // Off or logged: Allow at once, nobody asked, and the answer told.
    let (plain, heard) = board(Duration::from_secs(60), Duration::from_millis(1));
    let told: Arc<Mutex<Vec<(String, u16)>>> = Arc::default();
    let keep = Arc::clone(&told);
    let answering =
        Arc::try_unwrap(plain)
            .unwrap()
            .answering(Arc::new(move |host: &str, port: u16| {
                keep.lock().unwrap().push((host.to_owned(), port));
            }));
    assert_eq!(
        answering.hold("api.example.com", 443, &[443]),
        Answer::Allowed(By::Chat)
    );
    assert!(heard.lock().unwrap().is_empty(), "nobody was asked");
    assert_eq!(*told.lock().unwrap(), [("api.example.com".to_owned(), 443)]);
    // The person's Keep blocked holds whatever the policy says.
    answering.keep_blocked(&host("cdn.example.net"));
    assert_eq!(
        answering.hold("cdn.example.net", 443, &[443]),
        Answer::Refused
    );
}

/// #10269: a chat taken back from the last host is refused what the person kept blocked there,
/// though the project's files or an Allow of a part of it would let it on.
#[test]
fn a_board_that_takes_anothers_place_keeps_blocked_what_that_one_did() {
    let (last, _) = board(Duration::from_millis(50), Duration::from_millis(10));
    last.keep_blocked(&host("*.example.com"));
    last.keep_blocked(&host("evil.test:8443"));
    last.keep_left_out_blocked(5432);

    let (next, heard) = board(Duration::from_millis(50), Duration::from_millis(10));
    next.keep_blocked_as_before(&last.blocked()).unwrap();

    assert_eq!(next.blocked(), last.blocked());
    for (name, port) in [
        ("api.example.com", 443),
        ("evil.test", 8443),
        ("127.0.0.1", 5432),
        ("localhost", 5432),
    ] {
        assert_eq!(next.hold(name, port, &[443]), Answer::Refused, "{name}");
    }
    assert!(heard.lock().unwrap().is_empty(), "nobody is asked again");
    assert!(next.keep_blocked_as_before(&["not a host".into()]).is_err());
}
