// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;

const TWELVE: Shape = Shape { slots: 3, width: 4 };

fn chat(chat: u32) -> Owner {
    Owner { house: 1, chat }
}

fn said_to(told: &[Told], lease: u64) -> Vec<Said> {
    told.iter()
        .filter(|told| told.lease == lease)
        .map(|told| told.said.clone())
        .collect()
}

fn granted(told: &[Told]) -> Vec<u64> {
    told.iter()
        .filter(|told| matches!(told.said, Said::Granted { .. }))
        .map(|told| told.lease)
        .collect()
}

#[test]
fn a_machine_of_twelve_cores_has_three_slots_of_four() {
    assert_eq!(Shape::of(12), TWELVE);
    assert_eq!(Shape::of(10), Shape { slots: 2, width: 5 });
    assert_eq!(Shape::of(6), Shape { slots: 1, width: 6 });
    assert_eq!(Shape::of(4), Shape { slots: 1, width: 4 });
    assert_eq!(Shape::of(2), Shape { slots: 1, width: 2 });
    assert_eq!(Shape::of(6).narrow(), 2);
    assert_eq!(Shape::of(2).narrow(), 2);
    assert_eq!(Shape::of(1), Shape { slots: 1, width: 1 });
    assert_eq!(Shape::of(0), Shape { slots: 1, width: 1 });
    assert_eq!(Shape::of(1).narrow(), 1, "never wider than a slot");
}

#[test]
fn a_machine_whose_memory_holds_fewer_compilers_than_cores_builds_narrower() {
    const GIB: u64 = 1024 * 1024 * 1024;
    // The runner of #10429: 11 CPUs and 44 GB hold all eleven.
    assert_eq!(
        Shape::holding(11, Some(43 * GIB)),
        Shape { slots: 2, width: 5 }
    );
    // A cluster's runner: no CPU limit on a 64-core node, and 4 GiB.
    assert_eq!(
        Shape::holding(64, Some(4 * GIB)),
        Shape { slots: 1, width: 2 }
    );
    assert_eq!(
        Shape::holding(16, Some(16 * GIB)),
        Shape { slots: 2, width: 4 }
    );
    // Too little for one is still one.
    assert_eq!(Shape::holding(8, Some(GIB)), Shape { slots: 1, width: 1 });
    assert_eq!(Shape::holding(12, None), TWELVE, "unread, by its cores");
}

#[test]
fn a_chat_cannot_hold_two_slots_even_with_slots_free() {
    let mut pool = Pool::new(TWELVE);
    let now = Instant::now();
    let first = pool.ask(1, chat(7), Label::of("cargo build"), now);
    assert_eq!(said_to(&first, 1), vec![Said::Granted { granted: 4 }]);
    let second = pool.ask(2, chat(7), Label::of("cargo test"), now);
    assert_eq!(
        said_to(&second, 2),
        vec![Said::Place {
            place: 1,
            held: 1,
            slots: 3
        }],
        "its second build waits for its first, with two slots free"
    );
    assert_eq!(pool.counts().held, 1);
    // The same chat number in another project is another chat.
    let other = pool.ask(3, Owner { house: 2, chat: 7 }, Label::ABuild, now);
    assert_eq!(said_to(&other, 3), vec![Said::Granted { granted: 4 }]);
    // Its first ends: the second is its.
    let after = pool.gone(1, now);
    assert_eq!(granted(&after), vec![2]);
}

#[test]
fn the_chat_that_has_waited_longest_is_granted_first() {
    let mut pool = Pool::new(Shape { slots: 1, width: 4 });
    let start = Instant::now();
    pool.ask(1, chat(1), Label::ABuild, start);
    pool.ask(2, chat(2), Label::ABuild, start + Duration::from_secs(10));
    pool.ask(3, chat(3), Label::ABuild, start + Duration::from_secs(20));
    // Chat 2's command is cut off at its timeout and asks again on a new connection: within the
    // grace, it keeps its age, so it is still ahead of chat 3.
    let at = start + Duration::from_secs(60);
    pool.gone(2, at);
    let again = pool.ask(4, chat(2), Label::ABuild, at + Duration::from_secs(30));
    assert_eq!(
        said_to(&again, 4),
        vec![Said::Place {
            place: 1,
            held: 1,
            slots: 1
        }]
    );
    let freed = pool.gone(1, at + Duration::from_secs(40));
    assert_eq!(granted(&freed), vec![4], "chat 2 asked before chat 3");
    // Chat 3 moved up a place, and was told so.
    assert_eq!(
        said_to(&freed, 3),
        vec![Said::Place {
            place: 1,
            held: 1,
            slots: 1
        }]
    );
}

#[test]
fn a_chat_that_asks_again_after_the_grace_waits_from_its_new_ask() {
    let mut pool = Pool::new(Shape { slots: 1, width: 4 });
    let start = Instant::now();
    pool.ask(1, chat(1), Label::ABuild, start);
    pool.ask(2, chat(2), Label::ABuild, start);
    pool.ask(3, chat(3), Label::ABuild, start + Duration::from_secs(10));
    pool.gone(2, start + Duration::from_secs(20));
    let late = start + Duration::from_secs(20) + KEEPS_ITS_PLACE_FOR + Duration::from_secs(1);
    let again = pool.ask(4, chat(2), Label::ABuild, late);
    assert_eq!(
        said_to(&again, 4),
        vec![Said::Place {
            place: 2,
            held: 1,
            slots: 1
        }],
        "behind chat 3 now"
    );
}

#[test]
fn a_waiter_past_twenty_minutes_builds_two_wide_and_that_meets_its_chats_wait() {
    let mut pool = Pool::new(TWELVE);
    let start = Instant::now();
    for lease in 1..=3 {
        pool.ask(lease, chat(lease as u32), Label::ABuild, start);
    }
    pool.ask(4, chat(9), Label::ABuild, start + Duration::from_secs(1));
    assert_eq!(
        pool.next_due(),
        Some(start + Duration::from_secs(1) + SAYS_A_PLACE_AGAIN_EVERY),
        "its place is said again a minute after it was first said, long before its wait ends"
    );
    assert!(
        said_to(&pool.tick(start + WAITS_AT_MOST), 4)
            .iter()
            .all(|said| matches!(said, Said::Place { .. })),
        "not yet past its wait: only its place, said again"
    );
    let past = start + Duration::from_secs(1) + WAITS_AT_MOST;
    assert_eq!(
        said_to(&pool.tick(past), 4),
        vec![Said::Overflow { overflow: 2 }]
    );
    assert_eq!(
        pool.counts(),
        SlotCounts {
            slots: 3,
            held: 3,
            waiting: 0,
            overflow: 1
        }
    );
    // Its wait was met: its next build, asked within the grace, waits from then, not from its
    // first ask, and is not past its wait already.
    let next = pool.ask(5, chat(9), Label::ABuild, past + Duration::from_secs(5));
    assert_eq!(
        said_to(&next, 5),
        vec![Said::Place {
            place: 1,
            held: 3,
            slots: 3
        }]
    );
    assert_eq!(
        pool.next_due(),
        Some(past + Duration::from_secs(5) + SAYS_A_PLACE_AGAIN_EVERY)
    );
    // Its narrow build ends, so its one narrow seat is free for its next build.
    pool.gone(4, past + Duration::from_secs(10));
    let its_wait_ends = past + Duration::from_secs(5) + WAITS_AT_MOST;
    let narrowed = |told: Vec<Told>| {
        said_to(&told, 5)
            .iter()
            .any(|said| matches!(said, Said::Overflow { .. }))
    };
    assert!(!narrowed(pool.tick(its_wait_ends - Duration::from_secs(1))));
    assert!(
        narrowed(pool.tick(its_wait_ends)),
        "its wait ran from its new ask"
    );
}

/// A chat once past its wait that keeps asking within the grace is granted a free slot, not
/// sent narrow for ever.
#[test]
fn a_chat_once_past_its_wait_is_granted_a_free_slot() {
    let mut pool = Pool::new(Shape { slots: 1, width: 4 });
    let start = Instant::now();
    pool.ask(1, chat(1), Label::ABuild, start);
    pool.ask(2, chat(2), Label::ABuild, start);
    let past = start + WAITS_AT_MOST;
    assert_eq!(
        said_to(&pool.tick(past), 2),
        vec![Said::Overflow { overflow: 2 }]
    );
    // Both builds end: every slot is free.
    pool.gone(1, past + Duration::from_secs(30));
    pool.gone(2, past + Duration::from_secs(30));
    // Chat 2 asks again within the grace, and again after each build, for longer than its wait.
    let mut at = past + Duration::from_secs(60);
    for lease in 3..30 {
        let told = pool.ask(lease, chat(2), Label::ABuild, at);
        assert_eq!(
            said_to(&told, lease),
            vec![Said::Granted { granted: 4 }],
            "every slot is free"
        );
        at += Duration::from_secs(90);
        pool.gone(lease, at);
    }
}

#[test]
fn a_grant_and_an_overflow_falling_due_on_the_same_tick_grant_the_oldest() {
    let mut pool = Pool::new(Shape { slots: 1, width: 4 });
    let start = Instant::now();
    pool.ask(1, chat(1), Label::ABuild, start);
    pool.ask(2, chat(2), Label::ABuild, start);
    pool.ask(3, chat(3), Label::ABuild, start + Duration::from_secs(1));
    // The holder ends as both waits end.
    let due = start + Duration::from_secs(1) + WAITS_AT_MOST;
    let told = pool.gone(1, due);
    assert_eq!(said_to(&told, 2), vec![Said::Granted { granted: 4 }]);
    assert_eq!(said_to(&told, 3), vec![Said::Overflow { overflow: 2 }]);
}

#[test]
fn a_chat_holding_a_slot_is_skipped_for_a_younger_chat() {
    let mut pool = Pool::new(Shape { slots: 2, width: 4 });
    let start = Instant::now();
    pool.ask(1, chat(1), Label::ABuild, start);
    pool.ask(2, chat(2), Label::ABuild, start);
    // Chat 1's second build has waited longer than chat 3's first.
    pool.ask(3, chat(1), Label::ABuild, start + Duration::from_secs(1));
    pool.ask(4, chat(3), Label::ABuild, start + Duration::from_secs(2));
    let freed = pool.gone(2, start + Duration::from_secs(3));
    assert_eq!(granted(&freed), vec![4], "chat 1 holds a slot already");
}

/// **Narrow builds are bounded machine-wide**: at most a slot's count build past their wait at
/// once. One more past its wait keeps waiting, and builds narrow when one ends.
#[test]
fn past_their_wait_at_most_as_many_build_narrow_as_there_are_slots() {
    let mut pool = Pool::new(Shape { slots: 2, width: 4 });
    let start = Instant::now();
    pool.ask(1, chat(1), Label::ABuild, start);
    pool.ask(2, chat(2), Label::ABuild, start);
    for lease in 3..=6 {
        pool.ask(lease, chat(lease as u32), Label::ABuild, start);
    }
    let past = start + WAITS_AT_MOST;
    let told = pool.tick(past);
    let overflowed: Vec<u64> = told
        .iter()
        .filter(|told| matches!(told.said, Said::Overflow { .. }))
        .map(|told| told.lease)
        .collect();
    assert_eq!(overflowed, vec![3, 4]);
    assert_eq!(
        pool.counts(),
        SlotCounts {
            slots: 2,
            held: 2,
            waiting: 2,
            overflow: 2
        }
    );
    assert_eq!(
        pool.next_due(),
        Some(past + SAYS_A_PLACE_AGAIN_EVERY),
        "only their places, said again, are due: nothing but an end moves them now"
    );
    assert!(
        pool.tick(past + Duration::from_secs(60))
            .iter()
            .all(|told| matches!(told.said, Said::Place { .. }))
    );
    let after = pool.gone(3, past + Duration::from_secs(90));
    assert_eq!(said_to(&after, 5), vec![Said::Overflow { overflow: 2 }]);
    assert_eq!(
        said_to(&after, 6),
        vec![Said::Place {
            place: 1,
            held: 2,
            slots: 2
        }],
        "it moves up, and still waits"
    );
}

#[test]
fn a_chats_ninth_build_waits_rather_than_running_at_once() {
    let mut pool = Pool::new(Shape { slots: 1, width: 4 });
    let now = Instant::now();
    pool.ask(1, chat(1), Label::ABuild, now);
    for lease in 2..=10 {
        pool.ask(lease, chat(2), Label::ABuild, now);
    }
    assert!(pool.keeps(10));
    assert_eq!(pool.counts().waiting, 9);
}

#[test]
fn past_the_machines_bound_a_build_is_refused_and_not_kept() {
    let mut pool = Pool::new(Shape { slots: 1, width: 4 });
    let now = Instant::now();
    let mut lease = 1;
    'full: for chat_number in 1.. {
        for _ in 0..MOST_WAITING_FOR_A_CHAT {
            if pool.counts().waiting + pool.counts().overflow >= MOST_WAITING {
                break 'full;
            }
            pool.ask(lease, chat(chat_number), Label::ABuild, now);
            lease += 1;
        }
    }
    assert_eq!(pool.counts().held, 1);
    assert_eq!(pool.counts().waiting, MOST_WAITING);
    let refused = pool.ask(lease, chat(9999), Label::ABuild, now);
    assert_eq!(
        said_to(&refused, lease),
        vec![Said::Refused {
            refused: TOO_MANY_WAITING.to_owned(),
            width: 2
        }]
    );
    assert!(!pool.keeps(lease));
}

#[test]
fn a_chat_with_too_many_waiting_is_refused_two_wide_and_not_kept() {
    let mut pool = Pool::new(Shape { slots: 1, width: 4 });
    let now = Instant::now();
    pool.ask(1, chat(1), Label::ABuild, now);
    for lease in 2..2 + MOST_WAITING_FOR_A_CHAT as u64 {
        pool.ask(lease, chat(2), Label::ABuild, now);
    }
    let past = 2 + MOST_WAITING_FOR_A_CHAT as u64;
    let refused = pool.ask(past, chat(2), Label::ABuild, now);
    assert_eq!(
        said_to(&refused, past),
        vec![Said::Refused {
            refused: TOO_MANY_WAITING.to_owned(),
            width: 2
        }]
    );
    assert!(!pool.keeps(past));
}

#[test]
fn a_chat_that_ends_drops_every_lease_of_its() {
    let mut pool = Pool::new(Shape { slots: 1, width: 4 });
    let now = Instant::now();
    pool.ask(1, chat(1), Label::ABuild, now);
    pool.ask(2, chat(1), Label::ABuild, now);
    pool.ask(3, chat(2), Label::ABuild, now);
    let (mut dropped, told) = pool.chat_went(chat(1), now);
    dropped.sort();
    assert_eq!(dropped, vec![1, 2]);
    assert_eq!(granted(&told), vec![3]);
}

#[test]
fn a_label_is_one_of_a_closed_set() {
    assert_eq!(Label::of("cargo test").as_str(), "cargo test");
    assert_eq!(Label::of("rm -rf / # cargo test").as_str(), "a build");
}

/// **Fails open, never wide**: every answer, and every failure to answer, builds, and never
/// wider than a slot.
#[test]
fn whatever_the_host_answers_the_build_runs_and_never_wider_than_a_slot() {
    let run = |width, how| Next::Run { width, how };
    let cases: &[(&str, Next)] = &[
        ("{\"granted\":4}\n", run(4, How::Slotted)),
        ("{\"granted\":64}", run(4, How::Slotted)),
        ("{\"granted\":0}", run(1, How::Slotted)),
        ("{\"overflow\":2}", run(2, How::Overflow)),
        ("{\"overflow\":12}", run(2, How::Overflow)),
        (
            "{\"refused\":\"too many builds are waiting for a slot\",\"width\":2}",
            run(2, How::Unslotted),
        ),
        ("{\"refused\":\"x\",\"width\":99}", run(4, How::Unslotted)),
        // An older host's answer to a line it does not know.
        (
            "{\"answer\":\"no\",\"why\":\"the app does not read that line\"}",
            run(4, How::Unslotted),
        ),
        ("", run(4, How::Unslotted)),
        ("not json", run(4, How::Unslotted)),
        (
            "{\"place\":2,\"held\":3,\"slots\":3}",
            Next::Wait {
                place: 2,
                held: 3,
                slots: 3,
            },
        ),
    ];
    for (line, next) in cases {
        assert_eq!(Next::of(line, TWELVE), *next, "{line:?}");
    }
    assert_eq!(Next::without_a_host(TWELVE), run(4, How::Unslotted));
    for said in [
        Said::Granted { granted: 4 },
        Said::Overflow { overflow: 2 },
        Said::Place {
            place: 1,
            held: 3,
            slots: 3,
        },
    ] {
        let line = String::from_utf8(said.line()).expect("text");
        assert_ne!(Next::of(&line, TWELVE), Next::without_a_host(TWELVE));
    }
}

#[cfg(unix)]
mod over_connections {
    use super::*;
    use std::io::{BufRead as _, BufReader};
    use std::os::unix::net::UnixStream;
    use std::sync::{Arc, Mutex};

    /// A connection, its asker's end, with a deadline on its reads, set while it is open: macOS
    /// refuses to set one on a socket its peer has closed.
    fn pair() -> (UnixStream, UnixStream) {
        let (asker, host) = UnixStream::pair().expect("a pair");
        asker
            .set_read_timeout(Some(Duration::from_secs(5)))
            .expect("a deadline");
        (asker, host)
    }

    /// What `asker` is told next, within a few seconds.
    fn next_said(asker: &mut BufReader<UnixStream>) -> Said {
        let mut line = String::new();
        asker.read_line(&mut line).expect("an answer");
        serde_json::from_str(&line).unwrap_or_else(|_| panic!("a said line: {line:?}"))
    }

    fn ask(slots: &Slots, owner: Owner) -> BufReader<UnixStream> {
        let (asker, host) = pair();
        slots.take(owner, Label::of("cargo build"), host);
        BufReader::new(asker)
    }

    #[test]
    fn a_lease_is_freed_when_its_connection_drops() {
        let slots = Slots::new(Shape { slots: 1, width: 4 });
        let mut first = ask(&slots, chat(1));
        assert_eq!(next_said(&mut first), Said::Granted { granted: 4 });
        let mut second = ask(&slots, chat(2));
        assert_eq!(
            next_said(&mut second),
            Said::Place {
                place: 1,
                held: 1,
                slots: 1
            }
        );
        // The first asker is killed: the kernel closes its end, and nothing else tells the host.
        drop(first);
        assert_eq!(next_said(&mut second), Said::Granted { granted: 4 });
        assert_eq!(slots.counts().held, 1);
        drop(second);
        let until = Instant::now() + Duration::from_secs(5);
        while slots.counts().held != 0 && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(
            slots.counts(),
            SlotCounts {
                slots: 1,
                ..SlotCounts::default()
            }
        );
    }

    #[test]
    fn a_chat_cannot_hold_two_slots_over_two_connections() {
        let slots = Slots::new(TWELVE);
        let mut first = ask(&slots, chat(5));
        assert_eq!(next_said(&mut first), Said::Granted { granted: 4 });
        let mut second = ask(&slots, chat(5));
        assert_eq!(
            next_said(&mut second),
            Said::Place {
                place: 1,
                held: 1,
                slots: 3
            }
        );
        assert_eq!(slots.counts().held, 1);
    }

    #[test]
    fn a_waiter_is_told_to_build_two_wide_once_its_chat_has_waited_twenty_minutes() {
        let now = Arc::new(Mutex::new(Instant::now()));
        let clock = {
            let now = Arc::clone(&now);
            Arc::new(move || *now.lock().expect("the time"))
        };
        let slots = Slots::with_clock(Shape { slots: 1, width: 4 }, clock);
        let mut holder = ask(&slots, chat(1));
        assert_eq!(next_said(&mut holder), Said::Granted { granted: 4 });
        let mut waiter = ask(&slots, chat(2));
        assert!(matches!(next_said(&mut waiter), Said::Place { .. }));
        *now.lock().expect("the time") += WAITS_AT_MOST;
        slots.look_now();
        assert_eq!(next_said(&mut waiter), Said::Overflow { overflow: 2 });
        assert_eq!(slots.counts().overflow, 1);
    }

    #[test]
    fn a_lease_whose_asker_writes_after_its_line_is_dropped() {
        use std::io::Write as _;
        let slots = Slots::new(Shape { slots: 1, width: 4 });
        let mut held = ask(&slots, chat(1));
        assert_eq!(next_said(&mut held), Said::Granted { granted: 4 });
        held.get_mut().write_all(b"x").expect("a byte");
        let mut line = String::new();
        assert_eq!(held.read_line(&mut line).expect("an end"), 0, "{line:?}");
        let until = Instant::now() + Duration::from_secs(5);
        while slots.counts().held != 0 && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(slots.counts().held, 0);
    }

    #[test]
    fn a_chat_that_ends_has_its_connections_closed() {
        let slots = Slots::new(TWELVE);
        let mut held = ask(&slots, chat(3));
        assert_eq!(next_said(&mut held), Said::Granted { granted: 4 });
        slots.chat_went(chat(3));
        let mut line = String::new();
        assert_eq!(held.read_line(&mut line).expect("an end"), 0, "{line:?}");
        assert_eq!(slots.counts().held, 0);
    }

    /// **A channel that closes takes its project's name with it** (#9561): the pool keeps the
    /// names only of the channels it hears now, and a build of a closed one still in it is
    /// listed with no project.
    #[test]
    fn a_closed_channels_project_is_no_longer_named_in_the_list() {
        let slots = Slots::new(Shape { slots: 1, width: 4 });
        slots.house_is(1, "01J9PRJCT00000000000000000");
        let mut held = ask(&slots, chat(2));
        assert_eq!(next_said(&mut held), Said::Granted { granted: 4 });
        let named = |slots: &Slots| -> Vec<Option<String>> {
            slots
                .rows()
                .into_iter()
                .map(|(project, _)| project)
                .collect()
        };
        assert_eq!(
            named(&slots),
            vec![Some("01J9PRJCT00000000000000000".to_owned())]
        );
        slots.house_went(1);
        assert_eq!(named(&slots), vec![None]);
    }

    #[test]
    fn nothing_pooled_is_refused_a_slot_wide_and_closed() {
        let (asker, host) = pair();
        unpooled()(
            Ask {
                chat: 1,
                build_slot: "cargo build".into(),
            },
            host,
        );
        let mut asker = BufReader::new(asker);
        match next_said(&mut asker) {
            Said::Refused { refused, width } => {
                assert_eq!(refused, NOTHING_POOLS);
                assert_eq!(width, Shape::of_this_machine().width);
            }
            other => panic!("{other:?}"),
        }
    }
}

/// **One narrow seat per chat** (#9561, after #9567's review): a chat's past-wait builds share
/// its age, so without this one settle could hand one chat every narrow seat and leave another
/// chat, past its wait too, waiting. A chat already building narrow is skipped while it does.
#[test]
fn past_their_wait_each_chat_takes_one_narrow_seat_at_most() {
    let mut pool = Pool::new(Shape { slots: 2, width: 4 });
    let start = Instant::now();
    pool.ask(1, chat(1), Label::ABuild, start);
    pool.ask(2, chat(2), Label::ABuild, start);
    for lease in 3..=5 {
        pool.ask(lease, chat(3), Label::ABuild, start);
    }
    let later = start + Duration::from_secs(1);
    pool.ask(6, chat(4), Label::ABuild, later);
    let told = pool.tick(later + WAITS_AT_MOST);
    let overflowed: Vec<u64> = told
        .iter()
        .filter(|told| matches!(told.said, Said::Overflow { .. }))
        .map(|told| told.lease)
        .collect();
    assert_eq!(overflowed, vec![3, 6], "one seat each for chats 3 and 4");
    assert_eq!(pool.counts().overflow, 2);
    // Chat 3's narrow build ends. Going narrow met its wait, so its other builds wait from
    // then and none goes narrow now: the seat stays free.
    let after = pool.gone(3, later + WAITS_AT_MOST + Duration::from_secs(5));
    for lease in [4, 5] {
        assert!(
            said_to(&after, lease)
                .iter()
                .all(|said| !matches!(said, Said::Overflow { .. })),
            "{lease}"
        );
    }
    assert_eq!(pool.counts().overflow, 1);
}

/// **A waiter is told its place again each minute, while it waits** (#9561, #9579's re-review):
/// a healthy host can hold a build past 20 minutes when every narrow seat is taken, and the
/// shim gives up only on the host's silence, so the host repeats each place it said a minute
/// ago, even unchanged. A place said less than a minute ago is not said again, and the time it
/// is due is the pool's next look, with every narrow seat taken.
#[test]
fn a_waiter_is_told_its_place_again_each_minute_while_every_narrow_seat_is_taken() {
    let mut pool = Pool::new(Shape { slots: 1, width: 4 });
    let start = Instant::now();
    pool.ask(1, chat(1), Label::ABuild, start);
    pool.ask(2, chat(2), Label::ABuild, start);
    pool.ask(3, chat(3), Label::ABuild, start);
    let past = start + WAITS_AT_MOST;
    let told = pool.tick(past);
    assert_eq!(said_to(&told, 2), vec![Said::Overflow { overflow: 2 }]);
    let place = Said::Place {
        place: 1,
        held: 1,
        slots: 1,
    };
    assert_eq!(said_to(&told, 3), vec![place.clone()]);
    assert_eq!(pool.counts().overflow, 1, "the one narrow seat is taken");
    let minute = Duration::from_secs(60);
    assert_eq!(
        pool.next_due(),
        Some(past + minute),
        "the repeat is due with every narrow seat taken"
    );
    assert_eq!(said_to(&pool.tick(past + minute / 2), 3), vec![]);
    let mut now = past;
    for _ in 0..10 {
        now += minute;
        assert_eq!(said_to(&pool.tick(now), 3), vec![place.clone()], "{now:?}");
    }
    assert_eq!(
        said_to(&pool.tick(now + Duration::from_secs(59)), 3),
        vec![]
    );
}

/// **The window's list** (#9561, part 3): holders first, then builds past their wait, then
/// waiters in their places, each with how long it has held or waited. A waiter has waited from
/// its chat's first unmet request, as its place is reckoned.
#[test]
fn the_window_is_shown_who_holds_and_who_waits_with_their_places_and_how_long() {
    let mut pool = Pool::new(Shape { slots: 1, width: 4 });
    let start = Instant::now();
    pool.ask(1, chat(1), Label::of("cargo test"), start);
    pool.ask(
        2,
        chat(2),
        Label::of("cargo build"),
        start + Duration::from_secs(10),
    );
    pool.ask(3, chat(3), Label::ABuild, start + Duration::from_secs(20));
    let now = start + Duration::from_secs(90);
    let rows = pool.rows(now);
    assert_eq!(
        rows,
        vec![
            Row {
                lease: 1,
                owner: chat(1),
                label: Label::of("cargo test"),
                standing: Standing::Held,
                for_secs: 90,
            },
            Row {
                lease: 2,
                owner: chat(2),
                label: Label::of("cargo build"),
                standing: Standing::Waiting { place: 1 },
                for_secs: 80,
            },
            Row {
                lease: 3,
                owner: chat(3),
                label: Label::ABuild,
                standing: Standing::Waiting { place: 2 },
                for_secs: 70,
            },
        ]
    );
    // Chat 1's build ends: chat 2 holds from then, and chat 3 is first in line.
    pool.gone(1, now);
    let later = now + Duration::from_secs(5);
    let rows = pool.rows(later);
    assert_eq!(rows[0].owner, chat(2));
    assert_eq!(rows[0].standing, Standing::Held);
    assert_eq!(rows[0].for_secs, 5, "it holds from its grant");
    assert_eq!(rows[1].standing, Standing::Waiting { place: 1 });
    // Past its wait, chat 3 builds narrow, listed apart.
    let past = start + Duration::from_secs(20) + WAITS_AT_MOST;
    pool.tick(past);
    let rows = pool.rows(past + Duration::from_secs(1));
    assert_eq!(rows[1].owner, chat(3));
    assert_eq!(rows[1].standing, Standing::Narrow);
    assert_eq!(rows[1].for_secs, 1);
}

/// **A chat's place in line, as the window reads it from the host** (#9561): its best place
/// among its waiting builds, of all that wait; none where it only holds, or is another
/// project's chat of the same number.
#[test]
fn a_chats_place_is_its_best_waiting_place_of_all_that_wait() {
    use purlis_session_protocol::session::{BuildSlots, BuildStanding, SlottedBuild};
    let build =
        |project: &str, chat: u32, standing: BuildStanding, place: Option<u32>| SlottedBuild {
            id: 1,
            project: Some(project.to_owned()),
            chat: Some(chat),
            label: "cargo test".to_owned(),
            standing,
            place,
            for_secs: 60,
        };
    let slots = BuildSlots {
        slots: 1,
        width: 4,
        builds: vec![
            build("p", 1, BuildStanding::Held, None),
            build("q", 2, BuildStanding::Waiting, Some(1)),
            build("p", 2, BuildStanding::Waiting, Some(2)),
            build("p", 2, BuildStanding::Waiting, Some(3)),
        ],
    };
    assert_eq!(place_of(&slots, "p", 2), Some((2, 3)));
    assert_eq!(place_of(&slots, "q", 2), Some((1, 3)));
    assert_eq!(place_of(&slots, "p", 1), None, "it holds, it does not wait");
    assert_eq!(place_of(&slots, "r", 2), None);
}

/// **The polling thread sleeps while a chat building narrow has another build past its wait**
/// (#10468): one narrow seat per chat, so with a seat free that build's wait ends in nothing
/// the time brings. Due in the past, the thread spun, holding the pool's lock over and over.
#[test]
fn a_build_whose_chat_builds_narrow_already_is_never_due_in_the_past() {
    let mut pool = Pool::new(Shape { slots: 2, width: 4 });
    let start = Instant::now();
    pool.ask(1, chat(1), Label::ABuild, start);
    pool.ask(2, chat(2), Label::ABuild, start);
    pool.ask(3, chat(3), Label::ABuild, start);
    pool.ask(4, chat(3), Label::ABuild, start);
    let narrow = start + WAITS_AT_MOST;
    assert_eq!(
        said_to(&pool.tick(narrow), 3),
        vec![Said::Overflow { overflow: 2 }]
    );
    // Its other build waited from then, and is past its wait in turn, a narrow seat free.
    let now = narrow + WAITS_AT_MOST;
    pool.tick(now);
    assert_eq!((pool.counts().overflow, pool.counts().waiting), (1, 1));
    let due = pool.next_due().expect("the place is due to be said again");
    assert!(due > now, "due {:?} ago", now - due);
}
