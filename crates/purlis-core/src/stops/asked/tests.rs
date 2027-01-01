// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;

const TASK: u32 = 7;
const PARENT: u32 = 3;
const HOME: &str = "home-1";
const NEXT_HOME: &str = "home-2";

fn named(chat: u32) -> Pressed {
    Pressed {
        chat,
        id: Some(format!("id-{chat}")),
        program: format!("run-{chat}"),
    }
}

fn press(id: &str, way: Way, chats: &[u32]) -> Press {
    Press {
        id: id.to_owned(),
        chats: chats.iter().copied().map(named).collect(),
        way,
        whose: Whose::Person,
        home: None,
    }
}

fn under_way(chat: u32) -> StopUnderWay {
    StopUnderWay {
        chat,
        program: format!("run-{chat}"),
        limit: None,
    }
}

fn says(home: &str, answers: &[(&str, &[(u32, Taken)])], stopping: &[u32]) -> StopsHere {
    StopsHere {
        home: home.to_owned(),
        answers: answers
            .iter()
            .map(|(id, chats)| ((*id).to_owned(), chats.to_vec()))
            .collect(),
        under_way: stopping.iter().copied().map(under_way).collect(),
    }
}

/// A window that asked for task 7 and its parent, told the home, and heard that both are its.
fn taken(at: Instant) -> Asked {
    let mut asked = Asked::default();
    asked.asks(press("one", Way::Report, &[TASK, PARENT]), at);
    let told = asked.tells(Some(HOME), at);
    let here = says(
        HOME,
        &[("one", &[(TASK, Taken::Here), (PARENT, Taken::Here)])],
        &[TASK, PARENT],
    );
    let next = asked.answered(&told, Some(&here), at);
    assert_eq!(
        next,
        vec![Next::Taken { chat: TASK }, Next::Taken { chat: PARENT }]
    );
    asked
}

fn after(at: Instant, seconds: u64) -> Instant {
    at + Duration::from_secs(seconds)
}

#[test]
fn a_press_is_told_at_once_and_again_by_the_same_id_until_it_is_answered() {
    let at = Instant::now();
    let mut asked = Asked::default();
    assert_eq!(asked.asks_in(at), None);
    asked.asks(press("one", Way::Report, &[TASK]), at);
    assert_eq!(asked.asks_in(at), Some(Duration::ZERO));

    assert_eq!(
        asked.tells(Some(HOME), at),
        vec![press("one", Way::Report, &[TASK])]
    );
    assert_eq!(asked.tells(Some(HOME), after(at, 1)), vec![]);
    assert_eq!(asked.asks_in(after(at, 1)), Some(Duration::from_secs(1)));

    // It names the home it was first told, whichever is there by now.
    let again = Press {
        home: Some(HOME.to_owned()),
        ..press("one", Way::Report, &[TASK])
    };
    assert_eq!(asked.tells(Some(NEXT_HOME), after(at, 2)), vec![again]);
    assert!(asked.holds(TASK));
}

#[test]
fn a_stop_the_home_took_is_over_once_the_home_stops_that_run_no_more() {
    let at = Instant::now();
    let mut asked = taken(at);
    assert_eq!(asked.asks_in(at), Some(LOOKED_AT_EVERY));

    let one_ended = says(HOME, &[], &[PARENT]);
    assert_eq!(
        asked.answered(&[], Some(&one_ended), at),
        vec![Next::Over { chat: TASK }]
    );
    assert!(!asked.holds(TASK));
    assert_eq!(
        asked.answered(&[], Some(&says(HOME, &[], &[])), at),
        vec![Next::Over { chat: PARENT }]
    );
    assert!(asked.is_empty());
}

#[test]
fn what_the_home_leaves_is_the_window_s_together_and_what_is_gone_is_over() {
    let at = Instant::now();
    let mut asked = Asked::default();
    asked.asks(press("one", Way::Report, &[8, TASK, PARENT]), at);
    let told = asked.tells(Some(HOME), at);
    let said = says(
        HOME,
        &[(
            "one",
            &[
                (8, Taken::Gone),
                (TASK, Taken::NotHere),
                (PARENT, Taken::NotHere),
            ],
        )],
        &[],
    );
    let next = asked.answered(&told, Some(&said), at);
    assert_eq!(
        next,
        vec![
            Next::Over { chat: 8 },
            Next::ToTheWindow {
                chats: vec![TASK, PARENT],
                way: Way::Report,
            },
        ]
    );
    assert!(asked.is_empty());
    // An answer that comes twice leaves nothing to do twice.
    assert_eq!(asked.answered(&told, Some(&said), at), vec![]);
}

#[test]
fn a_home_that_carries_out_no_stop_leaves_each_to_the_window() {
    let at = Instant::now();
    let mut asked = Asked::default();
    asked.asks(press("one", Way::Report, &[TASK, PARENT]), at);
    let told = asked.tells(None, at);
    let next = asked.answered(&told, None, at);
    let both = Next::ToTheWindow {
        chats: vec![TASK, PARENT],
        way: Way::Report,
    };
    assert_eq!(next, vec![both]);
    assert!(asked.is_empty());
}

#[test]
fn the_window_types_nothing_into_a_chat_another_home_may_have_typed_into() {
    let at = Instant::now();
    // The home of now carries out no stop, and the last one took it.
    let mut asked = taken(at);
    let left = LAST_TURN - Duration::from_secs(20);
    assert_eq!(
        asked.answered(&[], None, after(at, 20)),
        vec![
            Next::GoesOn { chat: PARENT, left },
            Next::GoesOn { chat: TASK, left },
        ]
    );
    assert!(asked.is_empty());

    // One pressed since is told first: nobody typed into it.
    let mut asked = taken(at);
    asked.asks(press("two", Way::Report, &[8]), at);
    assert_eq!(asked.answered(&[], None, at).len(), 2);
    assert!(asked.holds(8));

    // Or it carries stops out, and cannot say.
    let mut asked = Asked::default();
    asked.asks(press("one", Way::Report, &[TASK]), at);
    let _ = asked.tells(Some(HOME), at);
    let told = asked.tells(Some(NEXT_HOME), after(at, 20));
    let said = says(NEXT_HOME, &[("one", &[(TASK, Taken::NotKnown)])], &[]);
    assert_eq!(
        asked.answered(&told, Some(&said), after(at, 20)),
        vec![Next::GoesOn { chat: TASK, left }]
    );
}

#[test]
fn a_home_started_again_is_asked_of_a_stop_it_says_nothing_of() {
    let at = Instant::now();
    let mut asked = taken(at);
    // The next home goes on with one, and says nothing of the other: that is not its end.
    let said = says(NEXT_HOME, &[], &[PARENT]);
    assert_eq!(asked.answered(&[], Some(&said), at), vec![]);
    assert!(asked.holds(TASK));

    let told = asked.tells(Some(NEXT_HOME), at);
    let again = Press {
        home: Some(HOME.to_owned()),
        ..press("one", Way::Report, &[TASK])
    };
    assert_eq!(told, vec![again]);
    let said = says(NEXT_HOME, &[("one", &[(TASK, Taken::NotKnown)])], &[PARENT]);
    assert_eq!(
        asked.answered(&told, Some(&said), at),
        vec![Next::GoesOn {
            chat: TASK,
            left: LAST_TURN
        }]
    );
    // The one it went on with is over when it says so.
    assert_eq!(
        asked.answered(&[], Some(&says(NEXT_HOME, &[], &[])), at),
        vec![Next::Over { chat: PARENT }]
    );
}

#[test]
fn the_last_press_of_a_chat_is_what_holds_for_it() {
    let at = Instant::now();
    let mut asked = Asked::default();
    asked.asks(press("one", Way::Report, &[TASK]), at);
    let _ = asked.tells(Some(HOME), at);
    asked.asks(press("two", Way::Now, &[TASK]), after(at, 3));
    let told = asked.tells(Some(NEXT_HOME), after(at, 3));
    assert_eq!(told.len(), 2);
    // A home started since cannot say what became of the first, and ends it now by the second.
    let said = says(
        NEXT_HOME,
        &[
            ("one", &[(TASK, Taken::NotKnown)]),
            ("two", &[(TASK, Taken::Here)]),
        ],
        &[TASK],
    );
    assert_eq!(
        asked.answered(&told, Some(&said), after(at, 3)),
        vec![Next::Taken { chat: TASK }]
    );
    assert!(asked.holds(TASK));
    // One with no home to end it is ended by the window, once.
    let mut asked = Asked::default();
    asked.asks(press("one", Way::Report, &[TASK]), at);
    asked.asks(press("two", Way::Now, &[TASK]), at);
    let told = asked.tells(None, at);
    assert_eq!(
        asked.answered(&told, None, at),
        vec![Next::ToTheWindow {
            chats: vec![TASK],
            way: Way::Now
        }]
    );
}

#[test]
fn the_person_is_told_once_of_a_press_that_goes_unanswered() {
    let at = Instant::now();
    let mut asked = Asked::default();
    asked.asks(press("one", Way::Report, &[TASK]), at);
    let _ = asked.tells(Some(HOME), at);
    assert_eq!(asked.looks(after(at, 9), Home::Answers), vec![]);
    assert_eq!(
        asked.looks(after(at, 10), Home::Answers),
        vec![Next::Unanswered { chat: TASK }]
    );
    assert_eq!(asked.looks(after(at, 11), Home::Answers), vec![]);
    // It is still the home's, which may have it: only an answer, or its end, changes that.
    assert!(asked.holds(TASK));
    assert_eq!(taken(at).looks(after(at, 60), Home::Answers), vec![]);
}

#[test]
fn a_stop_whose_home_took_it_and_went_is_said_to_go_unanswered_where_none_comes_after() {
    let at = Instant::now();
    let mut asked = taken(at);
    assert_eq!(asked.looks(after(at, 60), Home::Answers), vec![]);
    assert_eq!(asked.looks(after(at, 61), Home::Gone), vec![]);
    assert_eq!(asked.looks(after(at, 70), Home::Gone), vec![]);
    assert!(!asked.said_unanswered(TASK));
    let next = asked.looks(after(at, 71), Home::Gone);
    assert_eq!(next.len(), 2);
    assert!(next.contains(&Next::Unanswered { chat: TASK }));
    assert!(next.contains(&Next::Unanswered { chat: PARENT }));
    assert!(asked.said_unanswered(TASK));
    assert_eq!(asked.looks(after(at, 72), Home::Gone), vec![]);
    // That home may have typed its line all the same, so it is not this window's yet.
    assert!(asked.holds(TASK));
}

#[test]
fn a_home_that_comes_and_never_answers_is_as_none() {
    let at = Instant::now();
    let mut asked = taken(at);
    assert_eq!(asked.looks(at, Home::Gone), vec![]);
    assert_eq!(asked.looks(after(at, 5), Home::NotHeard), vec![]);
    assert_eq!(asked.looks(after(at, 10), Home::NotHeard).len(), 2);
}

#[test]
fn a_stop_whose_home_went_goes_on_with_nothing_said_where_another_comes_in_time() {
    let at = Instant::now();
    let mut asked = taken(at);
    assert_eq!(asked.looks(at, Home::Gone), vec![]);
    let said = says(NEXT_HOME, &[], &[TASK, PARENT]);
    assert_eq!(asked.answered(&[], Some(&said), after(at, 9)), vec![]);
    assert_eq!(asked.looks(after(at, 9), Home::Answers), vec![]);
    // It goes too: its own time begins then.
    assert_eq!(asked.looks(after(at, 15), Home::Gone), vec![]);
    assert_eq!(asked.looks(after(at, 24), Home::Gone), vec![]);
    assert_eq!(asked.looks(after(at, 25), Home::Gone).len(), 2);
}

#[test]
fn a_home_that_comes_late_has_its_stops_drawn_again() {
    let at = Instant::now();
    let mut asked = taken(at);
    let _ = asked.looks(at, Home::Gone);
    assert_eq!(asked.looks(after(at, 10), Home::Gone).len(), 2);
    // It goes on with one, and is asked of the other.
    let said = says(NEXT_HOME, &[], &[PARENT]);
    assert_eq!(
        asked.answered(&[], Some(&said), after(at, 20)),
        vec![Next::Taken { chat: PARENT }]
    );
    assert!(!asked.said_unanswered(PARENT));
    assert!(asked.said_unanswered(TASK));
    let told = asked.tells(Some(NEXT_HOME), after(at, 20));
    let said = says(
        NEXT_HOME,
        &[("one", &[(TASK, Taken::Here)])],
        &[PARENT, TASK],
    );
    assert_eq!(
        asked.answered(&told, Some(&said), after(at, 20)),
        vec![Next::Taken { chat: TASK }]
    );
    assert!(!asked.said_unanswered(TASK));
}

#[test]
fn an_end_pressed_after_that_ends_the_run_once_its_program_has() {
    let at = Instant::now();
    let mut asked = taken(at);
    let _ = asked.looks(at, Home::Gone);
    assert_eq!(asked.looks(after(at, 10), Home::Gone).len(), 2);
    asked.asks(press("two", Way::Now, &[TASK]), after(at, 11));
    assert!(asked.said_unanswered(TASK));
    assert_eq!(asked.looks(after(at, 12), Home::Gone), vec![]);
    asked.ended(TASK, after(at, 12));
    assert_eq!(
        asked.looks(after(at, 14), Home::Gone),
        vec![Next::ToTheWindow {
            chats: vec![TASK],
            way: Way::Now
        }]
    );
}

#[test]
fn a_chat_whose_program_ended_is_the_window_s_once_the_home_says_nothing_of_it() {
    let at = Instant::now();
    let mut asked = taken(at);
    asked.ended(PARENT, at);
    asked.ended(TASK, at);
    assert_eq!(asked.looks(after(at, 1), Home::Answers), vec![]);
    // Deepest first, as they were pressed.
    assert_eq!(
        asked.looks(after(at, 2), Home::Answers),
        vec![Next::ToTheWindow {
            chats: vec![TASK, PARENT],
            way: Way::Now
        }]
    );
    assert!(asked.is_empty());
}

#[test]
fn a_stop_this_window_did_not_press_is_found_once() {
    let at = Instant::now();
    let mut asked = Asked::default();
    let said = says(HOME, &[], &[TASK]);
    assert_eq!(
        asked.answered(&[], Some(&said), at),
        vec![Next::Found(under_way(TASK))]
    );
    asked.found(named(TASK), None, HOME.to_owned(), at);
    assert_eq!(asked.answered(&[], Some(&said), at), vec![]);
    assert_eq!(
        asked.answered(&[], Some(&says(HOME, &[], &[])), at),
        vec![Next::Over { chat: TASK }]
    );
}

#[test]
fn a_chat_closed_meanwhile_is_asked_of_no_more() {
    let at = Instant::now();
    let mut asked = Asked::default();
    asked.asks(press("one", Way::Report, &[TASK, PARENT]), at);
    asked.leaves(TASK);
    assert_eq!(
        asked.tells(Some(HOME), at),
        vec![press("one", Way::Report, &[PARENT])]
    );
    asked.leaves(PARENT);
    assert_eq!(asked.tells(Some(HOME), after(at, 5)), vec![]);
    assert!(asked.is_empty());
}

#[test]
fn a_press_the_home_refuses_is_nobody_s_and_the_stop_it_goes_on_with_is_found() {
    let at = Instant::now();
    let mut asked = Asked::default();
    asked.asks(press("one", Way::Report, &[TASK]), at);
    let told = asked.tells(Some(HOME), at);

    let refused = says(HOME, &[("one", &[(TASK, Taken::Refused)])], &[TASK]);

    assert_eq!(
        asked.answered(&told, Some(&refused), at),
        [Next::Refused { chat: TASK }, Next::Found(under_way(TASK)),]
    );
    assert!(!asked.holds(TASK), "it is asked of no more");
}

#[test]
fn an_end_waits_for_its_press_until_that_is_answered_and_not_after_one_that_was_not() {
    let at = Instant::now();
    let mut asked = Asked::default();
    asked.asks(press("one", Way::Now, &[TASK]), at);
    let told = asked.tells(Some(HOME), at);
    assert!(asked.waits_for("one"));
    assert!(!asked.said_unanswered(TASK));

    asked.looks(after(at, 10), Home::Answers);
    assert!(asked.said_unanswered(TASK));
    assert!(!asked.said_unanswered(PARENT));

    let here = says(HOME, &[("one", &[(TASK, Taken::Here)])], &[TASK]);
    asked.answered(&told, Some(&here), after(at, 11));
    assert!(!asked.waits_for("one"));
    assert!(!asked.said_unanswered(TASK));
}

/// A window that asked for a report, told the home, and then ends the task now before it answers.
fn ended_now_before_the_first_answer(at: Instant) -> (Asked, Vec<Press>) {
    let mut asked = Asked::default();
    asked.asks(press("one", Way::Report, &[TASK]), at);
    let told = asked.tells(Some(HOME), at);
    asked.asks(press("two", Way::Now, &[TASK]), at);
    (asked, told)
}

#[test]
fn an_end_now_stands_though_the_press_before_it_is_answered_first() {
    let at = Instant::now();
    let the_window_ends_it = vec![Next::ToTheWindow {
        chats: vec![TASK],
        way: Way::Now,
    }];
    for first in [Taken::NotHere, Taken::NotKnown, Taken::Refused] {
        let (mut asked, told) = ended_now_before_the_first_answer(at);
        let said = says(HOME, &[("one", &[(TASK, first)])], &[]);
        assert_eq!(asked.answered(&told, Some(&said), at), vec![], "{first:?}");
        assert!(asked.waits_for("two"), "{first:?}");
        assert!(!asked.waits_for("one"), "{first:?}");

        // Nobody but the window can end it, or nobody knows: an end now types nothing.
        for last in [Taken::NotHere, Taken::NotKnown] {
            let (mut asked, told) = ended_now_before_the_first_answer(at);
            let _ = asked.answered(&told, Some(&said), at);
            let told = asked.tells(Some(HOME), at);
            let said = says(HOME, &[("two", &[(TASK, last)])], &[]);
            assert_eq!(
                asked.answered(&told, Some(&said), at),
                the_window_ends_it,
                "{first:?}, {last:?}"
            );
        }
    }
    // A run that is gone is over, whatever was pressed since.
    let (mut asked, told) = ended_now_before_the_first_answer(at);
    let gone = says(HOME, &[("one", &[(TASK, Taken::Gone)])], &[]);
    assert_eq!(
        asked.answered(&told, Some(&gone), at),
        vec![Next::Over { chat: TASK }]
    );
}

#[test]
fn an_end_now_stands_where_the_home_turns_out_to_carry_out_no_stop() {
    let at = Instant::now();
    let the_window_ends_it = vec![Next::ToTheWindow {
        chats: vec![TASK],
        way: Way::Now,
    }];
    // Not told of it yet: it is told next.
    let (mut asked, told) = ended_now_before_the_first_answer(at);
    assert_eq!(asked.answered(&told, None, at), vec![]);
    let told = asked.tells(None, at);
    assert_eq!(asked.answered(&told, None, at), the_window_ends_it);

    // Told of it by a telling that was lost.
    let (mut asked, _) = ended_now_before_the_first_answer(at);
    let _ = asked.tells(Some(HOME), at);
    assert_eq!(asked.answered(&[], None, at), the_window_ends_it);
}

#[test]
fn a_press_no_home_was_ever_heard_to_answer_is_the_window_s_after_ten_seconds() {
    let at = Instant::now();
    let mut asked = Asked::default();
    asked.asks(press("one", Way::Report, &[TASK, PARENT]), at);
    let _ = asked.tells(None, at);
    assert_eq!(asked.looks(after(at, 9), Home::NotHeard), vec![]);

    // The home was told, and may have typed its line: the window types none.
    let left = LAST_TURN - Duration::from_secs(10);
    assert_eq!(
        asked.looks(after(at, 10), Home::NotHeard),
        vec![
            Next::GoesOn { chat: TASK, left },
            Next::GoesOn { chat: PARENT, left },
        ]
    );
    assert!(asked.is_empty());

    // An end now types nothing, whoever was told, and one no home was told is typed by nobody else.
    for (way, told) in [(Way::Now, true), (Way::Report, false)] {
        asked.asks(press("now", way, &[TASK, PARENT]), at);
        if told {
            let _ = asked.tells(None, at);
        }
        assert_eq!(
            asked.looks(after(at, 10), Home::NotHeard),
            vec![Next::ToTheWindow {
                chats: vec![TASK, PARENT],
                way,
            }]
        );
        assert!(asked.is_empty());
    }

    // Of a home that was heard, the person is told.
    asked.asks(press("two", Way::Report, &[TASK]), at);
    assert_eq!(
        asked.looks(after(at, 10), Home::Answers),
        vec![Next::Unanswered { chat: TASK }]
    );
    assert!(asked.said_unanswered(TASK));
}
