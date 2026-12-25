// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! One send of a repository at a time (#10411), on threads as the starts are, with no link.

use std::sync::Arc;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use purlis_core::poollimits::{LimitId, Refused};
use purlis_session_protocol::steps::{self, Cause, Moved, Now, StartId};

use super::{HeldSlot, OutOfTime, Sends, Slot, Waited};
use crate::hostedsessions::NotSent;

const MIB: u64 = 1 << 20;

fn held(slot: &Arc<Slot>) -> HeldSlot {
    match slot.take(Sends::WithoutKeeping, || None) {
        Waited::Held(ours) => ours,
        _ => panic!("the slot was free"),
    }
}

/// What a wait on another thread ended with, its slot let go of at once.
#[derive(Debug, PartialEq, Eq)]
enum Ended {
    Held,
    OutOfTime(OutOfTime),
    Stopped(NotSent),
}

/// A start that sends a branch and waits for `slot` on a thread of its own, once it waits.
fn waits(
    slot: &Arc<Slot>,
    stops: impl Fn() -> Option<NotSent> + Send + 'static,
) -> (StartId, mpsc::Receiver<Ended>) {
    waits_to_send(Sends::WithoutKeeping, slot, stops)
}

/// [`waits`], of a start that `sends`.
fn waits_to_send(
    sends: Sends,
    slot: &Arc<Slot>,
    stops: impl Fn() -> Option<NotSent> + Send + 'static,
) -> (StartId, mpsc::Receiver<Ended>) {
    let (slot, start) = (Arc::clone(slot), StartId::mint());
    let (ended, ends) = mpsc::channel();
    let of = start.clone();
    std::thread::spawn(move || {
        let _start = steps::starting(of);
        let how = match slot.take(sends, stops) {
            Waited::Held(_) => Ended::Held,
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
        kept: false,
    }
}

/// #10463: where the send that ran out left its bundle kept, a start of the same work has the slot
/// to go on from it, and one that sends another ends, whichever of them looks first.
#[test]
fn a_kept_bundles_slot_goes_to_a_start_of_the_same_work_and_ends_the_others() {
    let slot = Arc::default();
    let ours = held(&slot);
    let (_, branch) = waits_to_send(Sends::WithoutKeeping, &slot, || None);
    let (_, same) = waits_to_send(Sends::WithCheckout, &slot, || None);
    let kept = OutOfTime {
        kept: true,
        ..out_of_time()
    };

    ours.ran_out(kept.clone());
    drop(ours);

    assert_eq!(ended(&branch), Ended::OutOfTime(kept));
    assert_eq!(ended(&same), Ended::Held);
}

#[test]
fn a_send_waits_for_the_one_that_goes_and_has_the_slot_after() {
    let slot = Arc::default();
    let ours = held(&slot);
    let (_, one) = waits(&slot, || None);
    let (_, two) = waits(&slot, || None);
    assert!(one.recv_timeout(Duration::from_millis(500)).is_err());

    drop(ours);

    assert_eq!((ended(&one), ended(&two)), (Ended::Held, Ended::Held));
}

/// The second criterion of #10411: a waiting start says how far the other's send has got, each
/// try of it, and when that send gives up.
#[test]
fn a_waiting_start_says_how_far_the_send_it_waits_on_has_got() {
    let slot = Arc::default();
    let ours = held(&slot);
    let (start, ends) = waits(&slot, || None);
    assert_eq!(until(&start, |_| true).moved, None, "nothing goes yet");

    let moved = Moved::default();
    let within = Duration::from_secs(1200);
    ours.progress().goes(&moved, 1086 * MIB, within);
    moved.add(300 * MIB);
    let now = until(&start, |now| now.moved == Some((300 * MIB, 1086 * MIB)));
    assert_eq!(now.name, "code_wait");
    let left = now.left.expect("the send's own time left");
    assert!(left <= within && left > within - Duration::from_secs(60));

    let again = Moved::default();
    ours.progress().goes(&again, 1086 * MIB, within);
    again.add(MIB);
    until(&start, |now| now.moved == Some((MIB, 1086 * MIB)));

    drop(ours);
    assert_eq!(ended(&ends), Ended::Held);
}

/// The third criterion of #10411: the limit is the shared send's, so its running out is said to
/// each start that waited, with the limit to raise; a start that comes after sends its own.
#[test]
fn a_whole_send_out_of_its_time_ends_the_starts_that_waited_on_it() {
    let slot = Arc::default();
    let ours = held(&slot);
    let (_, one) = waits(&slot, || None);
    let (_, two) = waits(&slot, || None);

    ours.ran_out(out_of_time());
    drop(ours);

    assert_eq!(ended(&one), Ended::OutOfTime(out_of_time()));
    assert_eq!(ended(&two), Ended::OutOfTime(out_of_time()));
    drop(held(&slot));
}

#[test]
fn a_start_is_not_ended_by_a_send_that_ran_out_before_it_waited() {
    let slot = Arc::default();
    let ours = held(&slot);
    ours.ran_out(out_of_time());
    drop(ours);

    let ours = held(&slot);
    let (_, ends) = waits(&slot, || None);
    drop(ours);

    assert_eq!(
        ended(&ends),
        Ended::Held,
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
        let slot = Arc::default();
        let ours = held(&slot);
        let (stop, stopped) = mpsc::channel::<()>();
        let stopped = std::sync::Mutex::new(stopped);
        let says = why.clone();
        let (_, ends) = waits(&slot, move || {
            stopped
                .lock()
                .unwrap()
                .try_recv()
                .is_ok()
                .then(|| says.clone())
        });

        stop.send(()).unwrap();

        assert_eq!(ended(&ends), Ended::Stopped(why));
        assert!(slot.now().held.is_some(), "the send kept its slot");
        drop(ours);
    }
}
