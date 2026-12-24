// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! One send of a repository at a time (#10411), on threads as the starts are, with no link.

use std::sync::Arc;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use purlis_core::poollimits::{LimitId, Refused};
use purlis_session_protocol::steps::{self, Cause, Moved, Now, StartId};

use super::{Order, OutOfTime, Turn, Waited};
use crate::hostedsessions::NotSent;

const MIB: u64 = 1 << 20;

fn held(order: &Arc<Order>) -> Turn {
    match order.turn(|| None) {
        Waited::Turn(turn) => turn,
        _ => panic!("the turn was free"),
    }
}

/// What a wait on another thread ended with, its turn let go of at once.
#[derive(Debug, PartialEq, Eq)]
enum Ended {
    Turn,
    OutOfTime(OutOfTime),
    Stopped(NotSent),
}

/// A start that waits for `order`'s turn on a thread of its own, once it waits.
fn waits(
    order: &Arc<Order>,
    stops: impl Fn() -> Option<NotSent> + Send + 'static,
) -> (StartId, mpsc::Receiver<Ended>) {
    let (order, start) = (Arc::clone(order), StartId::mint());
    let (ended, ends) = mpsc::channel();
    let of = start.clone();
    std::thread::spawn(move || {
        let _start = steps::starting(of);
        let how = match order.turn(stops) {
            Waited::Turn(_) => Ended::Turn,
            Waited::OutOfTime(out) => Ended::OutOfTime(out),
            Waited::Stopped(why) => Ended::Stopped(why),
        };
        let _ = ended.send(how);
    });
    until(&start, |now| now.name == "code_wait");
    (start, ends)
}

/// Where `start` has got to, once that `is` so.
fn until(start: &StartId, is: impl Fn(&Now) -> bool) -> Now {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let now = steps::now_for(start);
        if let Some(now) = now.filter(&is) {
            return now;
        }
        assert!(Instant::now() < deadline, "it stands at {now:?}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn ended(ends: &mpsc::Receiver<Ended>) -> Ended {
    ends.recv_timeout(Duration::from_secs(10))
        .expect("it ended")
}

fn out_of_time() -> OutOfTime {
    OutOfTime {
        why: "it ran out of its time".to_owned(),
        hit: Some(Refused {
            pool: "lab".to_owned(),
            hits: vec![LimitId::CodeSendTime.limit().waited(20, None)],
        }),
    }
}

#[test]
fn a_send_waits_for_the_one_that_goes_and_has_its_turn_after() {
    let order = Arc::default();
    let turn = held(&order);
    let (_, one) = waits(&order, || None);
    let (_, two) = waits(&order, || None);
    assert!(one.recv_timeout(Duration::from_millis(500)).is_err());

    drop(turn);

    assert_eq!((ended(&one), ended(&two)), (Ended::Turn, Ended::Turn));
}

/// The second criterion of #10411: a waiting start says how far the other's send has got, each
/// try of it, and when that send gives up.
#[test]
fn a_waiting_start_says_how_far_the_send_it_waits_on_has_got() {
    let order = Arc::default();
    let turn = held(&order);
    let (start, ends) = waits(&order, || None);
    assert_eq!(until(&start, |_| true).moved, None, "nothing goes yet");

    let moved = Moved::default();
    let within = Duration::from_secs(1200);
    turn.shown().goes(&moved, 1086 * MIB, within);
    moved.add(300 * MIB);
    let now = until(&start, |now| now.moved == Some((300 * MIB, 1086 * MIB)));
    assert_eq!(now.name, "code_wait");
    let left = now.left.expect("the send's own time left");
    assert!(left <= within && left > within - Duration::from_secs(60));

    let again = Moved::default();
    turn.shown().goes(&again, 1086 * MIB, within);
    again.add(MIB);
    until(&start, |now| now.moved == Some((MIB, 1086 * MIB)));

    drop(turn);
    assert_eq!(ended(&ends), Ended::Turn);
}

/// The third criterion of #10411: the limit is the shared send's, so its running out is said to
/// each start that waited, with the limit to raise; a start that comes after sends its own.
#[test]
fn a_whole_send_out_of_its_time_ends_the_starts_that_waited_on_it() {
    let order = Arc::default();
    let turn = held(&order);
    let (_, one) = waits(&order, || None);
    let (_, two) = waits(&order, || None);

    turn.ran_out(out_of_time());
    drop(turn);

    assert_eq!(ended(&one), Ended::OutOfTime(out_of_time()));
    assert_eq!(ended(&two), Ended::OutOfTime(out_of_time()));
    drop(held(&order));
}

#[test]
fn a_send_that_ended_otherwise_hands_the_next_its_turn() {
    let order = Arc::default();
    let turn = held(&order);
    turn.ran_out(out_of_time());
    drop(turn);

    let turn = held(&order);
    let (_, ends) = waits(&order, || None);
    drop(turn);

    assert_eq!(
        ended(&ends),
        Ended::Turn,
        "it waited on no send that ran out"
    );
}

#[test]
fn a_wait_ends_at_its_own_cancel_or_its_own_links_end_and_the_send_goes_on() {
    for why in [
        NotSent {
            cancelled: true,
            ..NotSent::from("cancelled".to_owned())
        },
        NotSent {
            cause: Some(Cause::Ended),
            ..NotSent::from("the link ended".to_owned())
        },
    ] {
        let order = Arc::default();
        let turn = held(&order);
        let (stop, stopped) = mpsc::channel::<()>();
        let stopped = std::sync::Mutex::new(stopped);
        let says = why.clone();
        let (_, ends) = waits(&order, move || {
            stopped
                .lock()
                .unwrap()
                .try_recv()
                .is_ok()
                .then(|| says.clone())
        });

        stop.send(()).unwrap();

        assert_eq!(ended(&ends), Ended::Stopped(why));
        assert!(order.now().held.is_some(), "the send kept its turn");
        drop(turn);
    }
}
