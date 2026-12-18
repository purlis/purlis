// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Each row of the table of a send's failures** (#9347), against a link that is scripted.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;

use super::*;

struct Scripted {
    began: Instant,
    passed: Cell<Duration>,
    /// How long each wait for the link takes.
    link_takes: Duration,
    stopped: bool,
    /// What `held` answers, in turn; the last one stays.
    held: RefCell<VecDeque<Result<Vec<CodeRef>, String>>>,
    waited: Cell<u32>,
    asked: Cell<u32>,
}

impl Default for Scripted {
    fn default() -> Self {
        Scripted {
            began: Instant::now(),
            passed: Cell::default(),
            link_takes: Duration::from_secs(1),
            stopped: false,
            held: RefCell::new(VecDeque::from([Ok(Vec::new())])),
            waited: Cell::default(),
            asked: Cell::default(),
        }
    }
}

impl Over for Scripted {
    fn now(&self) -> Instant {
        self.began + self.passed.get()
    }

    fn link_back(&self, until: Instant) -> Back {
        self.waited.set(self.waited.get() + 1);
        self.passed.set(self.passed.get() + self.link_takes);
        if self.now() >= until {
            Back::No
        } else {
            Back::Up
        }
    }

    fn runner_stopped(&self) -> bool {
        self.stopped
    }

    fn held(&self) -> Result<Vec<CodeRef>, String> {
        self.asked.set(self.asked.get() + 1);
        let mut held = self.held.borrow_mut();
        if held.len() > 1 {
            held.pop_front().expect("one more")
        } else {
            held.front().expect("the last").clone()
        }
    }

    fn pause(&self) {
        self.passed.set(self.passed.get() + LOOKS_AGAIN_EVERY);
    }
}

fn refused(code: &str) -> NotSent {
    NotSent {
        refused: true,
        code: code.to_owned(),
        ..NotSent::from(format!("refused {code}"))
    }
}

fn stalled() -> NotSent {
    NotSent {
        cause: Some(Cause::Stalled),
        ..NotSent::from("stalled".to_owned())
    }
}

fn reached() -> NotSent {
    NotSent {
        went: true,
        ..refused(session::NOT_ANSWERED)
    }
}

fn sent() -> Vec<CodeRef> {
    vec![CodeRef {
        name: "refs/heads/fix".into(),
        oid: "953ec40d20f02dbd1883899814e3e72e185f24b7".into(),
    }]
}

/// Sends that fail in turn with `failures` and then land, at most `most` tries within a
/// minute: how many sends were made, and how the send ended.
fn run(over: &Scripted, most: u32, failures: Vec<NotSent>) -> (u32, Result<(), NotSent>) {
    let mut failures = VecDeque::from(failures);
    let mut sends = 0;
    let mut budget = Budget::new(most, over.now(), Duration::from_secs(60));
    let ended = tries(
        over,
        &mut budget,
        Some(&sent()),
        Duration::from_secs(20),
        |_| (),
        |_| {
            sends += 1;
            failures.pop_front().map_or(Ok(()), Err)
        },
    );
    (sends, ended)
}

/// R-037.
#[test]
fn a_try_waits_for_link_back_and_the_wait_is_not_a_try() {
    let over = Scripted::default();

    let (sends, ended) = run(&over, 2, vec![refused(session::NOT_ANSWERED)]);

    assert_eq!((sends, ended.is_ok()), (2, true));
    assert_eq!(over.waited.get(), 1);
}

/// R-040: `not_answered` counts a try.
#[test]
fn a_not_answered_send_is_tried_again_at_most_code_tries_times() {
    let over = Scripted::default();
    let (sends, ended) = run(&over, 3, vec![refused(session::NOT_ANSWERED); 5]);
    assert_eq!((sends, ended.is_ok()), (3, false));
}

/// R-040: `not_linked` does not.
#[test]
fn a_not_linked_send_is_not_a_try() {
    let over = Scripted::default();
    let (sends, ended) = run(&over, 1, vec![refused(session::NOT_LINKED); 4]);
    assert_eq!((sends, ended.is_ok()), (5, true));
}

/// R-040: a stall, and `came_short`.
#[test]
fn a_stall_and_a_send_that_came_short_each_count_a_try() {
    for failure in [stalled(), refused(session::CAME_SHORT)] {
        let over = Scripted::default();
        let (sends, ended) = run(&over, 2, vec![failure; 3]);
        assert_eq!((sends, ended.is_ok()), (2, false));
    }
}

/// R-040: what ends a send at once.
#[test]
fn a_stopped_link_no_room_too_large_out_of_time_and_a_cancel_end_the_send() {
    let cancelled = NotSent {
        cancelled: true,
        ..NotSent::from("Cancelled.".to_owned())
    };
    for failure in [
        refused(session::LINK_STOPPED),
        refused(session::KEY_CHANGED),
        refused(session::NO_ROOM),
        refused(session::TOO_LARGE),
        refused(session::OUT_OF_TIME),
        refused(session::NOT_STARTED),
        cancelled,
    ] {
        let over = Scripted::default();
        let (sends, ended) = run(&over, 3, vec![failure.clone()]);
        assert_eq!((sends, ended), (1, Err(failure)));
    }
}

/// R-040: the connector is asked before any wait.
#[test]
fn a_runner_that_stopped_ends_the_send_with_no_wait() {
    let over = Scripted {
        stopped: true,
        ..Scripted::default()
    };
    let (sends, ended) = run(&over, 3, vec![refused(session::NOT_ANSWERED)]);
    assert_eq!((sends, ended.is_ok(), over.waited.get()), (1, false, 0));
}

/// R-038.
#[test]
fn a_failed_heads_held_during_a_retry_never_sends_whole() {
    let over = Scripted {
        held: RefCell::new(VecDeque::from([Err("no answer".to_owned())])),
        ..Scripted::default()
    };

    let (sends, ended) = run(&over, 3, vec![refused(session::NOT_ANSWERED)]);

    // One send, and the two tries left went on a runner that did not answer.
    assert_eq!((sends, ended.is_ok()), (1, false));
    assert_eq!(over.asked.get(), 2);
}

/// R-039.
#[test]
fn a_reached_send_asks_heads_held_and_never_sends_again_at_once() {
    let over = Scripted {
        held: RefCell::new(VecDeque::from([Ok(Vec::new()), Ok(sent())])),
        ..Scripted::default()
    };

    let (sends, ended) = run(&over, 3, vec![reached()]);

    assert_eq!((sends, ended.is_ok(), over.asked.get()), (1, true, 2));
}

/// R-039: and gives up at `answerWait`, as one the runner may have taken.
#[test]
fn a_reached_send_the_runner_never_names_ends_as_one_it_may_have_taken() {
    let over = Scripted::default();

    let (sends, ended) = run(&over, 3, vec![reached()]);

    assert_eq!(sends, 1);
    assert!(ended.unwrap_err().reached);
    assert!(over.passed.get() >= Duration::from_secs(20));
}

/// R-045: a conversation names nothing the runner holds.
#[test]
fn a_reached_conversation_send_is_never_sent_again() {
    let over = Scripted::default();
    let mut sends = 0;
    let mut budget = Budget::new(3, over.now(), Duration::from_secs(60));

    let ended: Result<(), NotSent> = tries(
        &over,
        &mut budget,
        None,
        Duration::from_secs(20),
        |_| (),
        |_| {
            sends += 1;
            Err(reached())
        },
    );

    assert_eq!((sends, over.asked.get()), (1, 0));
    assert!(ended.unwrap_err().reached);
}

/// R-041: `missing_base` ends the loop, so the send made whole is made outside `codeTries`.
#[test]
fn a_missing_base_is_not_a_try_and_the_whole_send_still_goes_at_code_tries_one() {
    let over = Scripted::default();
    let mut budget = Budget::new(1, over.now(), Duration::from_secs(60));
    let mut sends = 0;
    let mut once = |fails: bool| {
        tries(
            &over,
            &mut budget,
            Some(&sent()),
            Duration::from_secs(20),
            |_| (),
            |_| {
                sends += 1;
                if fails {
                    Err(refused(session::MISSING_BASE))
                } else {
                    Ok(())
                }
            },
        )
    };

    assert!(once(true).is_err());
    assert!(once(false).is_ok());
    assert_eq!(sends, 2);
}

/// R-043.
#[test]
fn code_send_time_bounds_every_try_together() {
    let over = Scripted {
        link_takes: Duration::from_secs(25),
        ..Scripted::default()
    };
    let mut lefts = Vec::new();
    let mut budget = Budget::new(10, over.now(), Duration::from_secs(60));

    let ended: Result<(), NotSent> = tries(
        &over,
        &mut budget,
        Some(&sent()),
        Duration::from_secs(20),
        |_| (),
        |left| {
            lefts.push(left.as_secs());
            Err(stalled())
        },
    );

    assert!(ended.is_err());
    assert_eq!(lefts, [60, 35, 10]);
}

/// R-070.
#[test]
fn wrong_offset_asks_again_and_is_not_a_try() {
    let over = Scripted::default();
    let (sends, ended) = run(&over, 1, vec![refused(session::WRONG_OFFSET); 2]);
    assert_eq!((sends, ended.is_ok()), (3, true));
}
