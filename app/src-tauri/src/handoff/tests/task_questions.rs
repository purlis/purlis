// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A task's question on its route (ADR 0107): chats asking, answering and passing on over the
//! app's own channel, and the person answering from the window.

use super::*;

use crate::asking::{AnswerPath, AskSource, ReachedWhy, every_ask};
use purlis_core::dispatchtalk::Kind;
use std::time::SystemTime;

fn a_steward_and_a_working_task() -> (Plane, Pretend, Planes, PlaneId, Arc<Held>, u32, u32) {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, steward) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    let task = a_task_of(&held, &id, steward, "check prod");
    works(&held, task);
    (plane, host, planes, id, held, steward, task)
}

/// What is waiting on the person of `task`'s question.
fn asks_of(held: &Held, task: u32) -> Vec<crate::asking::Shown> {
    every_ask(held)
        .asks
        .into_iter()
        .filter(|ask| ask.session == task && ask.source == AskSource::TaskQuestion)
        .collect()
}

/// Words of a chat that may repeat a value that is not masked, given to another chat by purlis, may
/// hold it too: neither is read on a phone from then on. Those of any other chat change nothing.
#[test]
fn a_chat_given_words_of_one_that_may_repeat_what_is_not_masked_may_repeat_it_too() {
    // What is given, and whether the task gives it to the chat that asked for it.
    type Given = (&'static str, bool, fn(String, u32) -> What);
    let text = || "It is done.".to_owned();
    let ways: [Given; 4] = [
        ("a note", true, |text, _| What::Note {
            text,
            ack: None,
            waiting: None,
        }),
        ("a question", true, |text, _| What::Question { text }),
        ("a follow-up", false, |text, to| What::Tell { to, text }),
        ("its output", true, |_, of| What::Output { of }),
    ];
    for (how, by_the_task, what) in ways {
        for may_repeat in [false, true] {
            let (_plane, _host, _planes, id, held, steward, task) = a_steward_and_a_working_task();
            let (from, to) = if by_the_task {
                (task, steward)
            } else {
                (steward, task)
            };
            if may_repeat {
                held.chats().handed_one_not_masked(from, None);
            }
            assert!(!held.chats().may_repeat_one_not_masked(to), "{how}");

            // The chat that asked reads the output itself.
            let asks_it = if how == "its output" { steward } else { from };
            asks(&held, &id, asks_it, what(text(), task));

            let kept = held.chats().may_repeat_one_not_masked(to);
            assert_eq!(kept, may_repeat, "{how}");
        }
    }
}

#[test]
fn a_question_refused_gives_the_chat_that_asked_nothing() {
    let (_plane, _host, _planes, id, held, steward, task) = a_steward_and_a_working_task();
    let asks_it = || {
        let text = "Which one?".to_owned();
        asks(&held, &id, task, What::Question { text })
    };
    asks_it();
    held.chats().handed_one_not_masked(task, None);

    // One is open already.
    let said = asks_it();

    assert!(matches!(said, Answer::No { .. }), "{said:?}");
    assert!(!held.chats().may_repeat_one_not_masked(steward));
}

#[test]
fn a_chat_refused_a_tasks_output_was_given_nothing_of_it() {
    let (_plane, _host, _planes, id, held, steward, task) = a_steward_and_a_working_task();
    held.chats().handed_one_not_masked(steward, None);

    // It dispatched no such task.
    let said = asks(&held, &id, task, What::Output { of: steward });

    assert!(matches!(said, Answer::No { .. }), "{said:?}");
    assert!(!held.chats().may_repeat_one_not_masked(task));
}

#[test]
fn an_answer_from_a_chat_that_may_repeat_what_is_not_masked_may_hold_it_too() {
    let (_plane, _host, _planes, id, held, steward, task) = a_steward_and_a_working_task();
    let text = "Which one?".to_owned();
    asks(&held, &id, task, What::Question { text });
    held.chats().handed_one_not_masked(steward, None);

    let text = "The blue one.".to_owned();
    asks(&held, &id, steward, What::Answer { to: task, text });

    assert!(held.chats().may_repeat_one_not_masked(task));
}

#[test]
fn a_question_with_its_asking_chat_is_not_one_of_the_person_s_asks() {
    let (_plane, _host, _planes, id, held, _steward, task) = a_steward_and_a_working_task();
    asks(
        &held,
        &id,
        task,
        What::Question {
            text: "Which one?".to_owned(),
        },
    );

    assert!(asks_of(&held, task).is_empty());
}

#[test]
fn a_passed_on_question_is_one_ask_in_the_task_s_own_words_with_the_chat_s_note_apart() {
    let (_plane, _host, _planes, id, held, steward, task) = a_steward_and_a_working_task();
    asks(
        &held,
        &id,
        task,
        What::Question {
            text: "Which one?".to_owned(),
        },
    );

    let said = asks(
        &held,
        &id,
        steward,
        What::PassOn {
            to: task,
            note: Some("It's your call.".to_owned()),
        },
    );

    assert!(matches!(said, Answer::Task(_)), "{said:?}");
    let listed = asks_of(&held, task);
    assert_eq!(listed.len(), 1, "{listed:?}");
    assert_eq!(listed[0].says, "Which one?");
    assert!(matches!(
        &listed[0].answer,
        AnswerPath::TaskQuestion {
            why: ReachedWhy::PassedOn,
            note: Some(note),
            ..
        } if note == "It's your call."
    ));
}

/// #8368: a pass-on the app carried out after its asker stopped waiting is asked again, and is
/// answered as done, never as a refusal. The question is one ask still.
#[test]
fn a_question_passed_on_twice_is_answered_as_passed_on_both_times() {
    let (_plane, _host, _planes, id, held, steward, task) = a_steward_and_a_working_task();
    asks(
        &held,
        &id,
        task,
        What::Question {
            text: "Which one?".to_owned(),
        },
    );
    let pass = || {
        asks(
            &held,
            &id,
            steward,
            What::PassOn {
                to: task,
                note: None,
            },
        )
    };

    let first = pass();
    let again = pass();

    assert!(matches!(first, Answer::Task(_)), "{first:?}");
    assert_eq!(again, first);
    assert_eq!(asks_of(&held, task).len(), 1);
}

/// #9770: a second pass-on with a note of its own is no retry. It is refused, since the person
/// is sent nothing more, and the note they have is the first one.
#[test]
fn a_question_passed_on_again_with_another_note_is_refused_and_keeps_the_first_note() {
    let (_plane, _host, _planes, id, held, steward, task) = a_steward_and_a_working_task();
    asks(
        &held,
        &id,
        task,
        What::Question {
            text: "Which one?".to_owned(),
        },
    );
    let pass = |note: Option<&str>| {
        asks(
            &held,
            &id,
            steward,
            What::PassOn {
                to: task,
                note: note.map(str::to_owned),
            },
        )
    };

    let first = pass(Some("It's your call."));
    let retried = pass(Some("It's your call."));
    let with_no_note = pass(None);
    let with_another = pass(Some("The blue one is cheaper."));

    assert!(matches!(first, Answer::Task(_)), "{first:?}");
    assert_eq!(retried, first, "the same ask made again");
    assert_eq!(with_no_note, first, "nothing is lost");
    let Answer::No { why } = with_another else {
        panic!("the new note was dropped unsaid: {with_another:?}");
    };
    assert!(why.contains("has already passed on the question"), "{why}");
    assert!(why.contains("Nothing more was sent"), "{why}");
    let listed = asks_of(&held, task);
    assert_eq!(listed.len(), 1, "{listed:?}");
    assert!(matches!(
        &listed[0].answer,
        AnswerPath::TaskQuestion { note: Some(note), .. } if note == "It's your call."
    ));
}

#[test]
fn only_a_task_s_asking_chat_may_pass_its_question_on() {
    let (plane, _host, _planes, id, held, _steward, task) = a_steward_and_a_working_task();
    let alpha = plane.root.join("workspaces").join("alpha");
    let another = a_chat_as(&held, &plane.root, Some("steward"), &alpha);
    asks(
        &held,
        &id,
        task,
        What::Question {
            text: "Which one?".to_owned(),
        },
    );

    for sender in [another, task] {
        let said = asks(
            &held,
            &id,
            sender,
            What::PassOn {
                to: task,
                note: None,
            },
        );
        assert!(matches!(said, Answer::No { .. }), "{said:?}");
    }
    assert!(asks_of(&held, task).is_empty());
}

#[test]
fn the_person_s_answer_to_a_passed_on_question_clears_it_and_reaches_the_task_as_theirs() {
    let (_plane, _host, _planes, id, held, steward, task) = a_steward_and_a_working_task();
    asks(
        &held,
        &id,
        task,
        What::Question {
            text: "Which one?".to_owned(),
        },
    );
    asks(
        &held,
        &id,
        steward,
        What::PassOn {
            to: task,
            note: None,
        },
    );
    let shown = crate::dispatched::question_of(&held, task).expect("open");

    crate::dispatched::person_answers(&held, task, shown.number, &shown.question, "The blue one")
        .expect("taken");

    assert!(asks_of(&held, task).is_empty());
    assert!(
        held.tasks()
            .ledger()
            .talk
            .answered(task)
            .is_some_and(|given| given.by_person)
    );
}

/// What the app answers chat `chat`'s harness asking to route `text`.
fn routed(held: &Held, id: &PlaneId, chat: u32, text: &str) -> Answer {
    asks(
        held,
        id,
        chat,
        What::Route {
            text: text.to_owned(),
        },
    )
}

#[test]
fn a_task_s_own_question_goes_to_its_asking_chat_by_the_app_s_record() {
    let (_plane, _host, _planes, id, held, _steward, task) = a_steward_and_a_working_task();

    let said = routed(&held, &id, task, "Which one?");

    assert!(
        matches!(&said, Answer::Task(answered)
            if matches!(**answered, Answered::Sent { kind: Kind::Question, .. })),
        "{said:?}"
    );
    assert_eq!(held.tasks().ledger().talk.asks(task), Some("Which one?"));
}

#[test]
fn a_task_paused_on_a_question_is_told_so_and_its_second_goes_nowhere() {
    let (_plane, _host, _planes, id, held, _steward, task) = a_steward_and_a_working_task();
    routed(&held, &id, task, "Which one?");

    let said = routed(&held, &id, task, "And when?");

    assert!(
        matches!(&said, Answer::Task(answered)
            if matches!(**answered, Answered::AlreadyAsking { .. })),
        "{said:?}"
    );
    assert_eq!(held.tasks().ledger().talk.asks(task), Some("Which one?"));
}

#[test]
fn a_chat_with_no_asking_chat_asks_the_person_as_it_always_did() {
    let (_plane, _host, _planes, id, held, steward, _task) = a_steward_and_a_working_task();

    let said = routed(&held, &id, steward, "Which one?");

    assert!(
        matches!(&said, Answer::Task(answered) if matches!(**answered, Answered::ToThePerson)),
        "{said:?}"
    );
    assert_eq!(held.tasks().ledger().talk.asks(steward), None);
}

#[test]
fn a_redirect_the_app_refuses_leaves_the_question_to_the_person() {
    let (_plane, _host, _planes, id, held, _steward, task) = a_steward_and_a_working_task();

    let said = routed(&held, &id, task, &"a".repeat(5_000));

    assert!(matches!(said, Answer::No { .. }), "{said:?}");
    assert_eq!(held.tasks().ledger().talk.asks(task), None);
}

#[test]
fn a_question_whose_asking_chat_has_closed_reaches_the_person_with_that_reason() {
    let (_plane, _host, _planes, id, held, steward, task) = a_steward_and_a_working_task();
    routed(&held, &id, task, "Which one?");

    // The close itself moves it: nothing waits for the clock.
    held.close_chat(steward).expect("closed");

    let listed = asks_of(&held, task);
    assert_eq!(listed.len(), 1, "{listed:?}");
    assert!(
        matches!(
            &listed[0].answer,
            AnswerPath::TaskQuestion {
                why: ReachedWhy::AskerGone,
                from,
                ..
            } if !from.is_empty()
        ),
        "the row names the chat that closed"
    );
}

#[test]
fn a_quit_is_no_asking_chat_going_and_a_question_keeps_its_route() {
    let (_plane, _host, _planes, id, held, _steward, task) = a_steward_and_a_working_task();
    routed(&held, &id, task, "Which one?");

    held.chats().end_all();
    crate::dispatched::look_at_questions(&held);

    assert_eq!(
        held.tasks().ledger().talk.standing(task),
        Some(&purlis_core::dispatchtalk::Standing::WithAskingChat)
    );
}

#[test]
fn a_handoff_asks_the_person_as_it_always_did() {
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, steward) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    let (said, _) = a_handoff(&held, &id, steward, None, None, INTO_ALPHA);
    let Answer::Opened { chat, .. } = said else {
        panic!("a handoff opens a chat")
    };

    let said = routed(&held, &id, chat, "Which one?");

    assert!(
        matches!(&said, Answer::Task(answered) if matches!(**answered, Answered::ToThePerson)),
        "{said:?}"
    );
}

#[test]
fn a_task_the_person_started_from_a_tab_asks_the_person_as_it_always_did() {
    if super::ran_on_a_sandbox_only_stand_in() {
        return;
    }
    let plane = a_plane_with_personas();
    let host = Pretend::default();
    let (planes, id, steward) = a_steward_chat(&host, &plane);
    let held = planes.held(&id).expect("held");
    let theirs = ask_from_the_tab(&held, &id, steward, "devops", "check prod")
        .expect("the person's ask starts")
        .session;

    let said = routed(&held, &id, theirs, "Which one?");

    assert!(
        matches!(&said, Answer::Task(answered) if matches!(**answered, Answered::ToThePerson)),
        "{said:?}"
    );
}

#[test]
fn a_question_a_turn_was_handed_waits_its_time_and_then_reaches_the_person() {
    let (_plane, _host, _planes, id, held, _steward, task) = a_steward_and_a_working_task();
    routed(&held, &id, task, "Which one?");
    crate::dispatched::look_at_questions(&held);
    assert!(asks_of(&held, task).is_empty(), "no turn has seen it");

    let long_ago = purlis_core::dispatchtalk::A_QUESTION_WAITS_SECS + 1;
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .expect("the clock")
        .as_secs();
    held.tasks().ledger().talk.show(task);
    let gone = std::collections::HashSet::new();
    let moved = held
        .tasks()
        .ledger()
        .talk
        .look(now + long_ago, &gone, &gone);

    assert_eq!(moved.len(), 1, "{moved:?}");
    assert_eq!(asks_of(&held, task).len(), 1);
}
