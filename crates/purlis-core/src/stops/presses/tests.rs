// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;
use crate::active::Place;
use crate::reopen::Owed;

const ASKER: u32 = 3;
const TASK: u32 = 7;
const OTHER: u32 = 8;

fn from_3() -> HandedFrom {
    HandedFrom {
        chat: ASKER,
        id: Some("id-3".to_owned()),
        name: "chat 3".to_owned(),
        workspace: Place::PlaneRoot,
        report: Owed::Due,
        mode: Mode::Task,
        depth: 1,
        root: None,
        above: None,
        by_person: false,
        long: false,
        policy: None,
    }
}

fn pressed(chat: u32, id: &str, program: &str) -> Pressed {
    Pressed {
        chat,
        id: Some(id.to_owned()),
        program: program.to_owned(),
    }
}

fn press(id: &str, whose: Whose, chats: Vec<Pressed>) -> Press {
    Press {
        id: id.to_owned(),
        chats,
        way: Way::Report,
        whose,
        home: None,
    }
}

fn the_task() -> Pressed {
    pressed(TASK, "id-7", "run-1")
}

fn cancel_by(chat: u32, id: Option<&str>) -> Press {
    let whose = Whose::Asker {
        chat,
        id: id.map(str::to_owned),
    };
    press("cancel", whose, vec![the_task()])
}

/// Task 7 as the home holds it, in its run `program`.
fn held<'a>(from: &'a HandedFrom, program: Option<&'a str>) -> Open<'a> {
    Open {
        id: Some("id-7"),
        program,
        from: Some(from),
        stopping: false,
        here: false,
    }
}

/// `open`, which the home is stopping.
fn stopped_here(open: Open<'_>) -> Open<'_> {
    Open {
        stopping: true,
        here: true,
        ..open
    }
}

/// What a home that holds task 7 alone answers for it, asked `press` for the first time.
fn answers(press: &Press, open: &Open<'_>) -> Taken {
    let (answers, begins) =
        Presses::default().asked(press, |chat| (chat == TASK).then(|| open.clone()));
    assert_eq!(!begins.is_empty(), answers[0].1 == Taken::Here);
    answers[0].1
}

#[test]
fn a_press_asked_twice_begins_once() {
    let from = from_3();
    let mut presses = Presses::default();
    let open = |_| Some(held(&from, Some("run-1")));
    let one = press("one", Whose::Person, vec![the_task()]);
    let first = presses.asked(&one, open);
    assert_eq!(first, (vec![(TASK, Taken::Here)], vec![TASK]));
    let again = presses.asked(&one, open);
    assert_eq!(again, (vec![(TASK, Taken::Here)], vec![]));
    // The person's end now is another, and begins: it ends the chat there and then.
    let second = Press {
        way: Way::Now,
        ..press("two", Whose::Person, vec![the_task()])
    };
    let here = |_| Some(stopped_here(held(&from, Some("run-1"))));
    assert_eq!(presses.asked(&second, here).1, vec![TASK]);
}

#[test]
fn a_late_press_does_not_stop_a_chat_started_again_since() {
    let from = from_3();
    let mut presses = Presses::default();
    let one = press("one", Whose::Person, vec![the_task()]);
    let before = |_| Some(held(&from, Some("run-1")));
    assert_eq!(presses.asked(&one, before).1, vec![TASK]);
    presses.ended("run-1");
    let since = |_| Some(held(&from, Some("run-2")));
    let late = presses.asked(&one, since);
    assert_eq!(late, (vec![(TASK, Taken::Gone)], vec![]));
}

#[test]
fn a_run_the_home_knows_as_another_chat_is_left_to_the_window() {
    let from = from_3();
    let one = press("one", Whose::Person, vec![the_task()]);
    let another = Open {
        id: Some("id-of-another"),
        ..held(&from, Some("run-1"))
    };
    assert_eq!(answers(&one, &another), Taken::NotHere);
    // And a run that is not the one pressed is gone, whichever chat has the number.
    let run_2 = Open {
        program: Some("run-2"),
        ..another
    };
    assert_eq!(answers(&one, &run_2), Taken::Gone);
}

#[test]
fn a_press_made_before_its_chat_had_a_lasting_id_finds_the_same_run() {
    let from = from_3();
    let without = Pressed {
        id: None,
        ..the_task()
    };
    let one = press("one", Whose::Person, vec![without]);
    assert_eq!(answers(&one, &held(&from, Some("run-1"))), Taken::Here);
    assert_eq!(answers(&one, &held(&from, Some("run-2"))), Taken::Gone);
    // Nor had the home been told it yet.
    let not_told = Open {
        id: None,
        ..held(&from, Some("run-1"))
    };
    let two = press("two", Whose::Person, vec![the_task()]);
    assert_eq!(answers(&two, &not_told), Taken::Here);
}

#[test]
fn only_an_end_now_presses_more_on_a_chat_the_home_is_stopping() {
    let from = from_3();
    let stopping = |_| Some(stopped_here(held(&from, Some("run-1"))));
    let reached = Reached::Tokens {
        limit: 5_000,
        used: 6_000,
    };
    let limit = press("one", Whose::Limit { reached }, vec![the_task()]);
    let taken = vec![(TASK, Taken::Here)];
    let asked = Presses::default().asked(&limit, stopping);
    assert_eq!(asked, (taken.clone(), vec![]));
    // A window that has not heard of the stop asks for a report: it is asked for already.
    let person = press("two", Whose::Person, vec![the_task()]);
    let asked = Presses::default().asked(&person, stopping);
    assert_eq!(asked, (taken.clone(), vec![]));
    let now = Press {
        way: Way::Now,
        ..person
    };
    let asked = Presses::default().asked(&now, stopping);
    assert_eq!(asked, (taken, vec![TASK]));
}

#[test]
fn a_stop_of_a_chat_and_of_one_below_it_begins_both_where_only_the_first_is_being_stopped() {
    let from = from_3();
    // Chat 7 is being stopped, and chat 8 below it is not: 7 may have 8 to wait for.
    let open = |chat| {
        Some(if chat == TASK {
            stopped_here(held(&from, Some("run-1")))
        } else {
            chat_8(&from)
        })
    };
    let begins = Presses::default().asked(&both(Way::Report), open).1;
    assert_eq!(begins, vec![OTHER, TASK]);
}

/// Chat 8, which task 7 dispatched, and task 7 above it.
fn both(way: Way) -> Press {
    Press {
        way,
        ..press(
            "one",
            Whose::Person,
            vec![pressed(OTHER, "id-8", "run-8"), the_task()],
        )
    }
}

fn chat_8(from: &HandedFrom) -> Open<'_> {
    Open {
        id: Some("id-8"),
        ..held(from, Some("run-8"))
    }
}

#[test]
fn a_press_of_which_one_chat_is_the_window_s_is_all_the_window_s_and_stays_so() {
    let from = from_3();
    let mut presses = Presses::default();
    let one = both(Way::Report);
    // The home was not told of chat 8, as of a runner's.
    let told_of_7 = |chat| (chat == TASK).then(|| held(&from, Some("run-1")));
    let the_window_s = vec![(OTHER, Taken::NotHere), (TASK, Taken::NotHere)];
    let first = presses.asked(&one, told_of_7);
    assert_eq!(first, (the_window_s.clone(), vec![]));
    // Told of it since: its window has it already, so the home does not take it as well.
    let told_of_both = |chat| {
        Some(if chat == TASK {
            held(&from, Some("run-1"))
        } else {
            chat_8(&from)
        })
    };
    assert_eq!(presses.asked(&one, told_of_both), (the_window_s, vec![]));
}

#[test]
fn a_chat_the_home_is_stopping_stays_the_home_s_in_a_press_that_is_the_window_s() {
    let from = from_3();
    // The home was not told of task 7, and is stopping chat 8 below it.
    let stops_8 = |chat| {
        (chat == OTHER).then(|| Open {
            stopping: true,
            here: true,
            ..chat_8(&from)
        })
    };
    let answered = vec![(OTHER, Taken::Here), (TASK, Taken::NotHere)];
    // The person asked for a report of both: that is no second press on chat 8 alone.
    let report = Presses::default().asked(&both(Way::Report), stops_8);
    assert_eq!(report, (answered.clone(), vec![]));
    let now = Presses::default().asked(&both(Way::Now), stops_8);
    assert_eq!(now, (answered, vec![OTHER]));
}

#[test]
fn a_chat_whose_program_the_home_does_not_run_is_the_window_s() {
    let from = from_3();
    let one = press("one", Whose::Person, vec![the_task()]);
    assert_eq!(answers(&one, &held(&from, None)), Taken::NotHere);
}

#[test]
fn only_the_chat_that_asked_for_a_task_cancels_it() {
    let from = from_3();
    let open = held(&from, Some("run-1"));
    assert_eq!(answers(&cancel_by(ASKER, Some("id-3")), &open), Taken::Here);
    assert_eq!(answers(&cancel_by(4, Some("id-4")), &open), Taken::Refused);
    // The asker's number, dealt to another chat since.
    let dealt_again = cancel_by(ASKER, Some("id-of-another"));
    assert_eq!(answers(&dealt_again, &open), Taken::Refused);
    // By its number alone the home does not judge: the window does, as today.
    assert_eq!(answers(&cancel_by(ASKER, None), &open), Taken::NotHere);
}

#[test]
fn a_cancel_takes_one_task_and_no_chat_that_is_none() {
    let from = from_3();
    let open = held(&from, Some("run-1"));
    let two = Press {
        chats: vec![pressed(OTHER, "id-8", "run-8"), the_task()],
        ..cancel_by(ASKER, Some("id-3"))
    };
    let (answers_two, begins) =
        Presses::default().asked(&two, |chat| (chat == TASK).then(|| open.clone()));
    assert_eq!(answers_two[1], (TASK, Taken::Refused));
    assert!(begins.is_empty());
    let handed_off = HandedFrom {
        mode: Mode::Handoff,
        ..from_3()
    };
    let cancel = cancel_by(ASKER, Some("id-3"));
    assert_eq!(
        answers(&cancel, &held(&handed_off, Some("run-1"))),
        Taken::Refused
    );
    let the_person_s = Open { from: None, ..open };
    assert_eq!(answers(&cancel, &the_person_s), Taken::Refused);
}

#[test]
fn a_chat_being_stopped_is_not_cancelled_and_a_cancelled_one_is_stopped() {
    let from = from_3();
    let stopping = Open {
        stopping: true,
        ..held(&from, Some("run-1"))
    };
    let cancel = cancel_by(ASKER, Some("id-3"));
    assert_eq!(answers(&cancel, &stopping), Taken::Refused);
    let the_person = press("one", Whose::Person, vec![the_task()]);
    assert_eq!(answers(&the_person, &stopping), Taken::Here);
}

#[test]
fn a_press_another_home_was_told_is_not_begun_again() {
    let from = from_3();
    let open = |_| Some(held(&from, Some("run-1")));
    let told_another = Press {
        home: Some("the last home".to_owned()),
        ..press("one", Whose::Person, vec![the_task()])
    };
    let mut presses = Presses::default();
    let not_known = (vec![(TASK, Taken::NotKnown)], vec![]);
    assert_eq!(presses.asked(&told_another, open), not_known);

    // What the last home kept of it is gone on with.
    let mut presses = Presses::default();
    presses.take_over("run-1", vec!["one".to_owned()]);
    assert_eq!(presses.of("run-1"), vec!["one".to_owned()]);
    let goes_on = (vec![(TASK, Taken::Here)], vec![]);
    assert_eq!(presses.asked(&told_another, open), goes_on);

    // An end now types nothing, whatever the last home did.
    let now = Press {
        id: "two".to_owned(),
        way: Way::Now,
        ..told_another
    };
    let begun = (vec![(TASK, Taken::Here)], vec![TASK]);
    assert_eq!(presses.asked(&now, open), begun);
}

#[test]
fn a_press_told_to_this_home_that_it_never_read_is_begun() {
    let from = from_3();
    let mut presses = Presses::default();
    let again = Press {
        home: Some(presses.home().to_owned()),
        ..press("one", Whose::Person, vec![the_task()])
    };
    let begun = (vec![(TASK, Taken::Here)], vec![TASK]);
    let open = |_| Some(held(&from, Some("run-1")));
    assert_eq!(presses.asked(&again, open), begun);
}

#[test]
fn a_press_told_again_after_its_chat_ended_is_nobody_s() {
    let from = from_3();
    let one = press("one", Whose::Person, vec![the_task()]);
    let mut presses = Presses::default();
    presses.asked(&one, |_| Some(held(&from, Some("run-1"))));
    presses.ended("run-1");
    // The home runs no program for it now, as for a runner's chat, which would be the window's.
    let no_program = |_| Some(held(&from, None));
    let gone = (vec![(TASK, Taken::Gone)], vec![]);
    assert_eq!(presses.asked(&one, no_program), gone);
    assert_eq!(presses.asked(&one, |_| None), gone);
}
