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
    // The person's second press is another, and begins: it ends the chat there and then.
    let second = press("two", Whose::Person, vec![the_task()]);
    assert_eq!(presses.asked(&second, open).1, vec![TASK]);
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
fn a_number_dealt_to_another_chat_is_not_the_one_pressed() {
    let from = from_3();
    let one = press("one", Whose::Person, vec![the_task()]);
    let another = Open {
        id: Some("id-of-another"),
        ..held(&from, Some("run-1"))
    };
    assert_eq!(answers(&one, &another), Taken::Gone);
}

#[test]
fn a_press_is_answered_for_each_chat_and_what_was_left_stays_left() {
    let from = from_3();
    let mut presses = Presses::default();
    let both = press(
        "one",
        Whose::Person,
        vec![pressed(OTHER, "id-8", "run-8"), the_task()],
    );
    // The home was not told of chat 8, as of a runner's.
    let told_of_7 = |chat| (chat == TASK).then(|| held(&from, Some("run-1")));
    let answered = vec![(OTHER, Taken::NotHere), (TASK, Taken::Here)];
    assert_eq!(
        presses.asked(&both, told_of_7),
        (answered.clone(), vec![TASK])
    );
    // Told of it since: its window has it already, so the home does not take it as well.
    let told_of_both = |chat| {
        Some(if chat == TASK {
            held(&from, Some("run-1"))
        } else {
            Open {
                id: Some("id-8"),
                ..held(&from, Some("run-8"))
            }
        })
    };
    assert_eq!(presses.asked(&both, told_of_both), (answered, vec![]));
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
