// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The session host is waited for at most `Limits.host_answer_within`** (H1.1, R-630, D24.12):
//! [`AskTheHost`] asks the host who is open and waits on the shared clock, never on real time,
//! for its answer. A host that does not answer in time, one whose link is lost and one too old to
//! know the call each read `unknown`, with their [`HostUnknown`] cause, and every folder is kept.

use std::sync::mpsc;
use std::sync::{Arc, Mutex};

use purlis_core::dispatchplace::{HostUnknown, OpenChats};
use purlis_core::forge::budget::VirtualClock;
use purlis_core::piececlaim::Live;
use purlis_core::sweep::Limits;
use purlis_core::sweep::sweeper::{AskTheHost, Said};

fn a_clock() -> Arc<VirtualClock> {
    Arc::new(VirtualClock::new(1_764_000_000_000, 0))
}

fn bound() -> u64 {
    u64::try_from(Limits::default().host_answer_within.as_millis()).unwrap()
}

fn asking(clock: &Arc<VirtualClock>) -> Arc<AskTheHost> {
    Arc::new(AskTheHost::new(
        Arc::clone(clock) as _,
        Limits::default().host_answer_within,
    ))
}

/// One chat, `01CHAT`, chat 3, standing in `/p/f`.
fn one_chat() -> OpenChats {
    OpenChats {
        live: Some(vec![Live {
            id: "01CHAT".to_owned(),
            chat: Some(3),
            back: true,
            title: None,
        }]),
        stand_at: vec!["/p/f".into()],
        ..OpenChats::nobody()
    }
}

#[test]
fn the_host_s_answer_is_who_is_open() {
    let ask = asking(&a_clock());
    let open = ask.open_chats(|said: Said| said(Ok(one_chat())));
    assert_eq!(open, one_chat());
    assert!(!open.unknown);
    assert_eq!(open.unknown_why, None);
}

#[test]
fn a_lost_link_and_an_older_host_read_unknown_with_their_cause() {
    for cause in [HostUnknown::LinkLost, HostUnknown::HostTooOld] {
        let ask = asking(&a_clock());
        let open = ask.open_chats(|said: Said| said(Err(cause)));
        assert!(open.unknown, "{cause:?}");
        assert_eq!(open.unknown_why, Some(cause));
    }
}

#[test]
fn a_host_that_does_not_answer_reads_unknown_once_its_bound_has_passed_and_not_before() {
    let clock = a_clock();
    let ask = asking(&clock);
    let kept: Arc<Mutex<Option<Said>>> = Arc::default();
    let (asked, was_asked) = mpsc::channel();
    let (read, came) = mpsc::channel();
    let reading = std::thread::spawn({
        let (ask, kept) = (Arc::clone(&ask), Arc::clone(&kept));
        move || {
            let open = ask.open_chats(|said: Said| {
                *kept.lock().unwrap() = Some(said);
                asked.send(()).unwrap();
            });
            read.send(open).unwrap();
        }
    });
    was_asked.recv().unwrap();
    clock.until_waiting(1);
    clock.advance(bound() - 1);
    assert!(came.try_recv().is_err(), "it waits out its whole bound");

    clock.advance(1);
    reading.join().unwrap();
    let open = came.recv().unwrap();
    assert!(open.unknown);
    assert_eq!(open.unknown_why, Some(HostUnknown::NotAnswered));
    assert_eq!(clock.waiting_for(), Vec::<u64>::new(), "nothing waits on");
}

#[test]
fn while_a_call_is_unanswered_past_its_bound_the_next_read_is_unknown_at_once_and_asks_nothing() {
    let clock = a_clock();
    let ask = asking(&clock);
    let kept: Arc<Mutex<Option<Said>>> = Arc::default();
    let reading = std::thread::spawn({
        let (ask, kept) = (Arc::clone(&ask), Arc::clone(&kept));
        move || ask.open_chats(|said: Said| *kept.lock().unwrap() = Some(said))
    });
    clock.until_waiting(1);
    clock.advance(bound());
    assert_eq!(
        reading.join().unwrap().unknown_why,
        Some(HostUnknown::NotAnswered)
    );

    let open = ask.open_chats(|_: Said| panic!("a second call while the first hangs"));
    assert_eq!(open.unknown_why, Some(HostUnknown::NotAnswered));
    assert_eq!(clock.waits_begun(), 1, "it did not wait again");

    // The host answers the call at last: that late answer is not taken, and the next read asks.
    (kept.lock().unwrap().take().expect("the call is held"))(Ok(OpenChats::nobody()));
    let open = ask.open_chats(|said: Said| said(Ok(one_chat())));
    assert_eq!(open, one_chat());
}

#[test]
fn reads_while_a_call_is_under_way_share_its_answer() {
    let clock = a_clock();
    let ask = asking(&clock);
    let kept: Arc<Mutex<Option<Said>>> = Arc::default();
    let first = std::thread::spawn({
        let (ask, kept) = (Arc::clone(&ask), Arc::clone(&kept));
        move || ask.open_chats(|said: Said| *kept.lock().unwrap() = Some(said))
    });
    clock.until_waiting(1);
    let second = std::thread::spawn({
        let ask = Arc::clone(&ask);
        move || ask.open_chats(|_: Said| panic!("one call at a time"))
    });
    clock.until_waiting(2);

    (kept.lock().unwrap().take().expect("the call is held"))(Ok(one_chat()));
    assert_eq!(first.join().unwrap(), one_chat());
    assert_eq!(second.join().unwrap(), one_chat());
}

#[test]
fn a_call_still_unanswered_a_whole_bound_past_its_own_is_given_up_and_the_host_asked_again() {
    let clock = a_clock();
    let ask = asking(&clock);
    let reading = std::thread::spawn({
        let ask = Arc::clone(&ask);
        // The host keeps this call for ever.
        move || ask.open_chats(std::mem::forget)
    });
    clock.until_waiting(1);
    clock.advance(bound());
    assert_eq!(
        reading.join().unwrap().unknown_why,
        Some(HostUnknown::NotAnswered)
    );

    clock.advance(bound() - 1);
    let open = ask.open_chats(|_: Said| panic!("asked again before a whole bound has passed"));
    assert_eq!(open.unknown_why, Some(HostUnknown::NotAnswered));

    clock.advance(1);
    let open = ask.open_chats(|said: Said| said(Ok(one_chat())));
    assert_eq!(
        open,
        one_chat(),
        "the host is asked again, and its answer taken"
    );
}

/// #9168: readers on other threads may join a call sent before their own read, but a removal
/// reads from one thread, each read after the last returned, so it never does: a chat woken
/// after one read is in the next read's own call, and the folder it stands in is kept.
#[test]
fn a_read_made_after_a_read_returned_asks_the_host_again_and_sees_a_chat_woken_between() {
    let ask = asking(&a_clock());
    let before = ask.open_chats(|said: Said| said(Ok(OpenChats::nobody())));
    assert!(before.stand_at.is_empty());
    // A chat wakes between the two reads.
    let after = ask.open_chats(|said: Said| said(Ok(one_chat())));
    assert_eq!(after, one_chat(), "the second read sent a call of its own");
    assert_eq!(after.stand_at, vec![std::path::PathBuf::from("/p/f")]);
}
