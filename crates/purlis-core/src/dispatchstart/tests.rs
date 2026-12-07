// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

fn asked<'a>(chat: u32, name: &'a str, brief: &'a str) -> Asked<'a> {
    Asked {
        chat,
        to: None,
        name,
        brief,
        profile: None,
        place: None,
        long: false,
        runs_on: None,
    }
}

#[test]
fn the_same_dispatch_from_the_same_chat_carries_the_same_token_and_any_other_another() {
    let one = token(&asked(3, "review", "the brief"));
    assert!(well_formed(&one), "{one}");
    assert_eq!(one, token(&asked(3, "review", "the brief")));
    assert_ne!(one, token(&asked(4, "review", "the brief")), "another chat");
    assert_ne!(
        one,
        token(&asked(3, "review", "another brief")),
        "another brief"
    );
    // Parts never run together into one: "ab" + "c" is not "a" + "bc".
    assert_ne!(token(&asked(3, "ab", "c")), token(&asked(3, "a", "bc")));
    let mut placed = asked(3, "review", "the brief");
    placed.place = Some("worktree");
    assert_ne!(one, token(&placed), "another place");
    assert!(!well_formed("not-a-token"));
}

/// #8264, #7593: an ask of a token another ask is still starting waits for it, and is answered
/// what it was; one asked after is answered the same: the task starts once.
#[test]
fn a_token_asked_again_while_it_starts_and_after_is_answered_what_the_first_start_was() {
    let starts: Arc<Starts<u32>> = Arc::default();
    let started = Arc::new(AtomicU32::new(0));
    let Begun::Fresh(first) = starts.begin(3, "t", Duration::ZERO) else {
        panic!("nothing was kept for it yet");
    };
    let again = {
        let (starts, started) = (Arc::clone(&starts), Arc::clone(&started));
        std::thread::spawn(
            move || match starts.begin(3, "t", Duration::from_secs(30)) {
                Begun::Known(chat) => chat,
                Begun::Fresh(_) => {
                    started.fetch_add(1, Ordering::SeqCst);
                    0
                }
                Begun::StillStarting => u32::MAX,
            },
        )
    };
    std::thread::sleep(Duration::from_millis(50));
    started.fetch_add(1, Ordering::SeqCst);
    first.answered(9, KEPT_FOR);

    assert_eq!(again.join().unwrap(), 9, "the waiting ask hears chat 9");
    assert!(matches!(
        starts.begin(3, "t", Duration::ZERO),
        Begun::Known(9)
    ));
    assert_eq!(started.load(Ordering::SeqCst), 1, "started once");
    // Another chat's same token is its own.
    assert!(matches!(
        starts.begin(4, "t", Duration::ZERO),
        Begun::Fresh(_)
    ));
}

#[test]
fn a_refusal_is_not_kept_and_a_start_dropped_on_the_way_is_let_go() {
    let starts: Starts<u32> = Starts::default();
    let Begun::Fresh(refused) = starts.begin(3, "t", Duration::ZERO) else {
        panic!("fresh");
    };
    refused.answered(0, Duration::ZERO);
    let Begun::Fresh(dropped) = starts.begin(3, "t", Duration::ZERO) else {
        panic!("a refusal is asked again");
    };
    drop(dropped);
    assert!(matches!(
        starts.begin(3, "t", Duration::ZERO),
        Begun::Fresh(_)
    ));
}

#[test]
fn a_start_still_under_way_past_the_patience_is_said_to_be() {
    let starts: Starts<u32> = Starts::default();
    let Begun::Fresh(_under_way) = starts.begin(3, "t", Duration::ZERO) else {
        panic!("fresh");
    };
    assert!(matches!(
        starts.begin(3, "t", Duration::from_millis(20)),
        Begun::StillStarting
    ));
}

#[test]
fn at_most_so_many_answers_are_kept_and_the_oldest_goes_first() {
    let starts: Starts<u32> = Starts::default();
    for n in 0..=MOST_KEPT {
        let Begun::Fresh(start) = starts.begin(3, &n.to_string(), Duration::ZERO) else {
            panic!("fresh");
        };
        start.answered(1, KEPT_FOR);
    }
    assert!(matches!(
        starts.begin(3, "0", Duration::ZERO),
        Begun::Fresh(_)
    ));
    assert!(matches!(
        starts.begin(3, &MOST_KEPT.to_string(), Duration::ZERO),
        Begun::Known(1)
    ));
}

/// #8339 round 2: an ask waiting on a start whose answer is not kept long (a hold, a wait on
/// memory, a refusal) is handed that answer, and starts nothing of its own: a hold it started
/// again would be queued twice.
#[test]
fn an_ask_waiting_on_a_start_hears_its_answer_even_one_not_kept_and_starts_nothing() {
    let starts: Arc<Starts<u32>> = Arc::default();
    let Begun::Fresh(first) = starts.begin(3, "t", Duration::ZERO) else {
        panic!("nothing was kept for it yet");
    };
    let again = {
        let starts = Arc::clone(&starts);
        std::thread::spawn(
            move || match starts.begin(3, "t", Duration::from_secs(30)) {
                Begun::Known(answer) => answer,
                Begun::Fresh(_) => 0,
                Begun::StillStarting => u32::MAX,
            },
        )
    };
    std::thread::sleep(Duration::from_millis(50));
    first.answered(7, Duration::ZERO);

    assert_eq!(again.join().unwrap(), 7, "the waiting ask hears the hold");
}

/// #8339 round 2: a hold or a wait on memory is answered again for [`ANSWERED_AGAIN_FOR`], so
/// an ask just after it is not queued a second time, and decided again after.
#[test]
fn an_answer_kept_briefly_is_answered_again_within_it_and_decided_again_after() {
    let starts: Starts<u32> = Starts::default();
    let Begun::Fresh(held) = starts.begin(3, "t", Duration::ZERO) else {
        panic!("fresh");
    };
    held.answered(5, Duration::from_millis(40));
    assert!(matches!(
        starts.begin(3, "t", Duration::ZERO),
        Begun::Known(5)
    ));
    std::thread::sleep(Duration::from_millis(60));
    assert!(matches!(
        starts.begin(3, "t", Duration::ZERO),
        Begun::Fresh(_)
    ));
    assert!(ANSWERED_AGAIN_FOR >= Duration::from_secs(60));
}

/// #8412: a held start that later started its task is recorded as that start, kept as long
/// as any start is, and forgetting the held start never lets it go (#8564 round 2): a run of
/// the same dispatch would start it again. One decided without starting is forgotten, so the
/// token is decided afresh. A start of the token under way is never written over nor let go
/// by either.
#[test]
fn a_held_start_recorded_is_answered_again_and_one_forgotten_is_decided_afresh() {
    let started = |answer: &&str| answer.starts_with("started");
    let starts: Starts<&str> = Starts::default();
    let Begun::Fresh(held) = starts.begin(3, "t", Duration::ZERO) else {
        panic!("nothing was kept for it yet");
    };
    held.answered("held", Duration::from_secs(60));

    starts.record(3, "t", "started chat 9", KEPT_FOR);
    starts.forget(3, "t", started);
    assert!(
        matches!(
            starts.begin(3, "t", Duration::ZERO),
            Begun::Known("started chat 9")
        ),
        "a start is kept however the held one ends"
    );

    starts.record(3, "t", "kept blocked", KEPT_FOR);
    starts.forget(3, "t", started);
    let Begun::Fresh(again) = starts.begin(3, "t", Duration::ZERO) else {
        panic!("decided afresh once forgotten");
    };
    // Under way: neither records nor forgetting touches it.
    starts.record(3, "t", "started chat 10", KEPT_FOR);
    starts.forget(3, "t", started);
    assert!(matches!(
        starts.begin(3, "t", Duration::ZERO),
        Begun::StillStarting
    ));
    again.answered("its own answer", KEPT_FOR);
    assert!(matches!(
        starts.begin(3, "t", Duration::ZERO),
        Begun::Known("its own answer")
    ));
    // Another chat's token is its own.
    starts.forget(4, "t", started);
    assert!(matches!(
        starts.begin(3, "t", Duration::ZERO),
        Begun::Known(_)
    ));
}
