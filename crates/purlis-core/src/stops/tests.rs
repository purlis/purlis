// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;

/// A chat another chat started, waiting and asking nothing.
fn waiting() -> Facts {
    Facts {
        state: State::Waiting,
        asking: false,
        ask_open: false,
        turns: 2,
        shell: false,
        dispatched: true,
        task: false,
        types: true,
        measured: true,
        interrupts: true,
        cancelled: false,
    }
}

/// A task, on a harness purlis types into, with no key of the person's in its pane.
fn a_task(state: State) -> Facts {
    Facts {
        state,
        task: true,
        ..waiting()
    }
}

fn running() -> Facts {
    Facts {
        state: State::Running,
        ..waiting()
    }
}

/// A chat showing a permission prompt or a question.
fn showing_a_prompt() -> Facts {
    Facts {
        asking: true,
        ..waiting()
    }
}

/// A chat the person started themselves.
fn the_person_s_own() -> Facts {
    Facts {
        dispatched: false,
        ..waiting()
    }
}

/// 1 started 2 and 3; 2 started 4; 4 started 5. 6 is its own, and 7 was started by 6.
const LINEAGE: [(u32, Option<u32>); 7] = [
    (1, None),
    (2, Some(1)),
    (3, Some(1)),
    (4, Some(2)),
    (5, Some(4)),
    (6, None),
    (7, Some(6)),
];

fn started(chat: u32) -> Option<u32> {
    LINEAGE
        .iter()
        .find(|(one, _)| *one == chat)
        .and_then(|(_, by)| *by)
}

fn ended(acts: &[Act]) -> Vec<u32> {
    acts.iter()
        .filter_map(|act| match act {
            Act::End { session, .. } => Some(*session),
            _ => None,
        })
        .collect()
}

// ----- which chats a stop takes -----

#[test]
fn stop_this_chat_takes_that_chat_and_no_other() {
    assert_eq!(subtree(&LINEAGE, 2, false), [2]);
}

#[test]
fn stop_and_everything_below_takes_exactly_the_subtree_deepest_first() {
    assert_eq!(subtree(&LINEAGE, 2, true), [5, 4, 2]);
    assert_eq!(subtree(&LINEAGE, 1, true), [5, 4, 2, 3, 1]);
    assert_eq!(subtree(&LINEAGE, 5, true), [5], "nothing is below a leaf");
}

#[test]
fn nothing_outside_the_subtree_is_taken() {
    let taken = subtree(&LINEAGE, 2, true);
    for outside in [1, 3, 6, 7] {
        assert!(!taken.contains(&outside), "{outside} is not below 2");
    }
}

#[test]
fn a_lineage_that_loops_lists_each_chat_once() {
    let looped = [(1, Some(3)), (2, Some(1)), (3, Some(2))];
    assert_eq!(subtree(&looped, 1, true), [3, 2, 1]);
}

// ----- the last turn, and when its prompt is sent -----

#[test]
fn a_waiting_chat_another_chat_started_is_sent_its_last_turn_at_once() {
    assert_eq!(last_turn(&waiting()), LastTurn::Now);
}

#[test]
fn a_chat_mid_turn_is_sent_it_when_the_turn_ends() {
    assert_eq!(last_turn(&running()), LastTurn::AtTurnEnd);
}

#[test]
fn nothing_is_typed_into_a_chat_that_is_showing_a_prompt() {
    assert_eq!(last_turn(&showing_a_prompt()), LastTurn::None);
}

#[test]
fn a_chat_with_nothing_to_write_or_nobody_to_write_to_gets_no_last_turn() {
    assert_eq!(last_turn(&the_person_s_own()), LastTurn::None);
    for state in [State::Unknown, State::Done, State::Failed] {
        assert_eq!(
            last_turn(&Facts { state, ..waiting() }),
            LastTurn::None,
            "{state:?}"
        );
    }
    assert_eq!(
        last_turn(&Facts {
            shell: true,
            ..waiting()
        }),
        LastTurn::None
    );
}

#[test]
fn the_prompt_is_one_paste_then_enter_and_names_the_report_command() {
    let sent = sent_as(false);
    assert!(sent.starts_with("\x1b[200~The person stopped this chat."));
    assert!(sent.ends_with("\x1b[201~\r"));
    // The one report command (#1471), for a handed-off chat as for a task.
    assert!(PROMPT.contains("`purlis dispatch report --outcome blocked \"<summary>\"`"));
    assert!(!PROMPT.contains("handoff report"));
    // A task is told the command a task's report is taken by.
    let to_a_task = sent_as(true);
    assert!(to_a_task.starts_with("\x1b[200~The person stopped this task."));
    assert!(to_a_task.ends_with("\x1b[201~\r"));
    assert!(TASK_PROMPT.contains("`purlis dispatch report --outcome blocked \"<summary>\"`"));
    assert!(!TASK_PROMPT.contains("handoff report"));
}

#[test]
fn the_refusals_are_fixed_words_that_name_no_chat() {
    assert_eq!(
        STARTS_NOTHING,
        "this chat is being stopped; it cannot start a chat"
    );
    assert_eq!(
        NOT_STARTED_AGAIN,
        "This chat is being stopped, so it is not started again."
    );
}

// ----- one chat's stop -----

#[test]
fn a_chat_the_person_started_is_ended_at_once() {
    let mut stops = Stops::default();

    let acts = stops.press(&[6], Way::Report, started, |_| the_person_s_own());

    assert_eq!(
        acts,
        [Act::End {
            session: 6,
            wrote: false,
            tell: true,
        }]
    );
    assert!(!stops.any());
}

#[test]
fn a_chat_showing_a_prompt_is_ended_as_it_stands() {
    let mut stops = Stops::default();

    let acts = stops.press(&[2], Way::Report, started, |_| showing_a_prompt());

    assert_eq!(ended(&acts), [2]);
    assert!(
        !acts
            .iter()
            .any(|act| matches!(act, Act::Send { .. } | Act::Begun { send: true, .. })),
        "nothing is typed into it: {acts:?}"
    );
}

#[test]
fn a_waiting_chat_is_sent_the_prompt_and_ends_when_that_turn_does() {
    let mut stops = Stops::default();

    let acts = stops.press(&[2], Way::Report, started, |_| waiting());
    assert_eq!(
        acts,
        [Act::Begun {
            session: 2,
            number: 1,
            send: true
        }]
    );
    assert_eq!(stops.now(), [2]);

    // A nudge, or a late report of the turn before: the last turn has not begun.
    assert!(stops.moved(2, |_| waiting()).is_empty());
    // Its last turn is under way.
    assert!(
        stops
            .moved(2, |_| Facts {
                turns: 3,
                ..running()
            })
            .is_empty()
    );
    // And has ended.
    let acts = stops.moved(2, |_| Facts {
        turns: 3,
        ..waiting()
    });
    assert_eq!(
        acts,
        [Act::End {
            session: 2,
            wrote: false,
            tell: true,
        }]
    );
    assert!(!stops.any());
}

#[test]
fn a_chat_mid_turn_is_sent_the_prompt_when_its_turn_ends() {
    let mut stops = Stops::default();

    let acts = stops.press(&[2], Way::Report, started, |_| running());
    assert_eq!(
        acts,
        [Act::Begun {
            session: 2,
            number: 1,
            send: false
        }]
    );

    assert!(stops.moved(2, |_| running()).is_empty());
    assert_eq!(stops.moved(2, |_| waiting()), [Act::Send { session: 2 }]);
}

#[test]
fn a_queued_chat_that_shows_a_prompt_is_ended_and_never_typed_into() {
    let mut stops = Stops::default();
    stops.press(&[2], Way::Report, started, |_| running());

    let acts = stops.moved(2, |_| showing_a_prompt());

    assert_eq!(
        acts,
        [Act::End {
            session: 2,
            wrote: false,
            tell: true,
        }]
    );
}

#[test]
fn a_last_turn_that_takes_too_long_ends_the_chat_anyway() {
    let mut stops = Stops::default();
    stops.press(&[2], Way::Report, started, |_| running());

    assert_eq!(ended(&stops.timed_out(2, 1, |_| running())), [2]);
    assert!(stops.timed_out(2, 1, |_| running()).is_empty(), "once");
}

#[test]
fn the_clock_of_an_earlier_stop_does_not_end_a_later_one() {
    let mut stops = Stops::default();
    stops.press(&[2], Way::Report, started, |_| running());
    stops.forget(2, |_| running());
    stops.press(&[2], Way::Report, started, |_| running());

    assert!(stops.timed_out(2, 1, |_| running()).is_empty());
    assert_eq!(ended(&stops.timed_out(2, 2, |_| running())), [2]);
}

#[test]
fn pressing_stop_on_a_chat_already_stopping_ends_it_now() {
    let mut stops = Stops::default();
    stops.press(&[2], Way::Report, started, |_| running());

    let acts = stops.press(&[2], Way::Report, started, |_| running());

    assert_eq!(ended(&acts), [2]);
    assert!(!stops.any());
}

#[test]
fn a_stopping_chat_takes_one_report_in_its_last_turn_and_no_second() {
    let mut stops = Stops::default();
    assert!(!stops.take_last_report(2), "not being stopped");
    stops.press(&[2], Way::Report, started, |_| running());
    assert!(!stops.take_last_report(2), "its prompt has not been sent");
    stops.moved(2, |_| waiting());

    assert!(stops.take_last_report(2), "the one its stop asks for");
    assert!(!stops.take_last_report(2), "tested and taken in one call");

    let acts = stops.moved(2, |_| Facts {
        turns: 3,
        ..waiting()
    });
    assert_eq!(
        acts,
        [Act::End {
            session: 2,
            wrote: true,
            tell: true,
        }]
    );
}

#[test]
fn a_report_that_could_not_be_sent_is_given_back_for_one_more_try() {
    let mut stops = Stops::default();
    stops.press(&[2], Way::Report, started, |_| waiting());
    assert!(stops.take_last_report(2));

    stops.give_back_last_report(2);

    assert!(stops.take_last_report(2));
    assert!(!stops.take_last_report(2));
}

// ----- a chat being stopped starts nothing -----

#[test]
fn a_chat_being_stopped_and_every_chat_below_it_starts_no_chat() {
    let mut stops = Stops::default();
    assert!(!stops.holds(2, started), "nothing is being stopped");
    // 2 alone, mid-turn: 4 and 5 are below it and not in the stop.
    stops.press(&[2], Way::Report, started, |_| running());

    assert!(stops.holds(2, started), "the chat itself");
    assert!(stops.holds(4, started), "a chat it started");
    assert!(stops.holds(5, started), "and one that chat started");
    for outside in [1, 3, 6, 7] {
        assert!(!stops.holds(outside, started), "{outside} is not under 2");
    }
    // A chat that opens under it after the press is under it too.
    let late = |chat: u32| if chat == 9 { Some(4) } else { started(chat) };
    assert!(stops.holds(9, late));
}

#[test]
fn a_parent_waiting_for_its_children_starts_no_chat_either() {
    let mut stops = Stops::default();
    stops.press(&subtree(&LINEAGE, 2, true), Way::Report, started, |_| {
        waiting()
    });
    assert_eq!(stops.now(), [2, 4, 5], "2 and 4 are held while 5 writes");

    let late = |chat: u32| if chat == 9 { Some(2) } else { started(chat) };

    assert!(stops.holds(9, late), "a child the held parent would open");
}

#[test]
fn a_lineage_that_loops_is_walked_to_an_end() {
    let mut stops = Stops::default();
    stops.press(&[6], Way::Report, |_| None, |_| running());
    let looped = |chat: u32| Some(if chat == 1 { 2 } else { 1 });

    assert!(!stops.holds(1, looped));
}

// ----- a chat and everything below it -----

#[test]
fn the_subtree_stop_ends_exactly_the_subtree_deepest_first() {
    let mut stops = Stops::default();
    let order = subtree(&LINEAGE, 2, true);

    // Every one of them shows a prompt, so each is ended as it stands.
    let acts = stops.press(&order, Way::Report, started, |_| showing_a_prompt());

    assert_eq!(ended(&acts), [5, 4, 2]);
    assert!(!stops.any());
}

#[test]
fn a_chat_s_own_stop_waits_for_every_chat_below_it_to_end() {
    let mut stops = Stops::default();
    let order = subtree(&LINEAGE, 2, true);

    let acts = stops.press(&order, Way::Report, started, |_| waiting());
    assert_eq!(
        acts,
        [Act::Begun {
            session: 5,
            number: 1,
            send: true
        }],
        "only the deepest begins"
    );
    assert_eq!(stops.now(), [2, 4, 5]);

    // 5's last turn ends: it is ended, and 4's begins.
    let done = |_| Facts {
        turns: 3,
        ..waiting()
    };
    // 4 and 2 have had two turns; only 5 has had its third.
    let facts = |chat: u32| if chat == 5 { done(chat) } else { waiting() };
    let acts = stops.moved(5, facts);
    assert_eq!(
        acts,
        [
            Act::End {
                session: 5,
                wrote: false,
                tell: false,
            },
            Act::Begun {
                session: 4,
                number: 2,
                send: true
            }
        ]
    );
    // 2 does not move while 4 is still writing.
    assert!(stops.moved(2, |_| waiting()).is_empty());

    let facts = |chat: u32| if chat == 4 { done(chat) } else { waiting() };
    let acts = stops.moved(4, facts);
    assert_eq!(ended(&acts), [4]);
    assert!(matches!(
        acts[1],
        Act::Begun {
            session: 2,
            send: true,
            ..
        }
    ));
}

#[test]
fn the_chat_the_person_started_at_the_top_ends_last_and_at_once() {
    let mut stops = Stops::default();
    let order = subtree(&LINEAGE, 6, true);
    let facts = |chat: u32| {
        if chat == 6 {
            the_person_s_own()
        } else {
            showing_a_prompt()
        }
    };

    assert_eq!(
        ended(&stops.press(&order, Way::Report, started, facts)),
        [7, 6]
    );
}

#[test]
fn a_chat_is_not_told_of_a_stop_when_it_is_ending_in_the_same_one() {
    let mut stops = Stops::default();
    let order = subtree(&LINEAGE, 2, true);

    let acts = stops.press(&order, Way::Report, started, |_| showing_a_prompt());

    // 5's asker is 4 and 4's is 2: both are ending. 2's is 1, which is not.
    assert_eq!(
        acts,
        [
            Act::End {
                session: 5,
                wrote: false,
                tell: false,
            },
            Act::End {
                session: 4,
                wrote: false,
                tell: false,
            },
            Act::End {
                session: 2,
                wrote: false,
                tell: true,
            },
        ]
    );
}

#[test]
fn everything_below_pressed_on_a_chat_stopping_alone_gives_the_others_an_ordinary_stop() {
    let mut stops = Stops::default();
    // 2 was stopped alone while mid-turn: its prompt waits for the turn to end.
    stops.press(&[2], Way::Report, started, |_| running());

    let acts = stops.press(&subtree(&LINEAGE, 2, true), Way::Report, started, |_| {
        running()
    });

    assert!(ended(&acts).is_empty(), "nothing is ended early: {acts:?}");
    assert_eq!(
        acts,
        [Act::Begun {
            session: 5,
            number: 2,
            send: false
        }],
        "the deepest begins its own stop, last turn and all"
    );
    assert_eq!(stops.now(), [2, 4, 5]);
    // 2 now waits for the chats below it: its turn ending sends it nothing yet.
    assert!(stops.moved(2, |_| waiting()).is_empty());
    // And the clock of its first stop does not end it while it waits.
    assert!(stops.timed_out(2, 1, |_| running()).is_empty());
}

#[test]
fn a_chat_already_writing_its_last_turn_carries_on_when_the_rest_are_added() {
    let mut stops = Stops::default();
    stops.press(&[2], Way::Report, started, |_| waiting());

    let acts = stops.press(&subtree(&LINEAGE, 2, true), Way::Report, started, |_| {
        waiting()
    });

    assert!(ended(&acts).is_empty());
    assert_eq!(stops.now(), [2, 4, 5]);
    // 2's last turn ends: it ends, told to its asker, while the others write theirs.
    let facts = |chat: u32| {
        if chat == 2 {
            Facts {
                turns: 3,
                ..waiting()
            }
        } else {
            waiting()
        }
    };
    assert_eq!(ended(&stops.moved(2, facts)), [2]);
}

#[test]
fn a_second_press_on_the_subtree_ends_all_of_it_now_deepest_first() {
    let mut stops = Stops::default();
    let order = subtree(&LINEAGE, 2, true);
    stops.press(&order, Way::Report, started, |_| waiting());

    let acts = stops.press(&order, Way::Report, started, |_| waiting());

    assert_eq!(ended(&acts), [5, 4, 2]);
    assert!(!stops.any());
}

#[test]
fn a_chat_closed_by_its_tab_frees_the_chat_above_it() {
    let mut stops = Stops::default();
    stops.press(&subtree(&LINEAGE, 4, true), Way::Report, started, |_| {
        waiting()
    });

    let acts = stops.forget(5, |_| waiting());

    assert_eq!(
        acts,
        [Act::Begun {
            session: 4,
            number: 2,
            send: true
        }],
        "5 is not ended twice, and 4 begins"
    );
}

#[test]
fn a_program_that_ends_on_its_own_while_stopping_is_ended_as_a_stop_ends_it() {
    let mut stops = Stops::default();
    stops.press(&[2], Way::Report, started, |_| running());

    assert_eq!(ended(&stops.give_up(2, |_| running())), [2]);
    assert!(stops.give_up(2, |_| running()).is_empty(), "not stopping");
}

// ----- the person ends a task: Stop and get its report, or Close now (#1488) -----

#[test]
fn a_task_mid_turn_has_its_turn_ended_then_is_asked_and_ends_when_that_turn_does() {
    let mut stops = Stops::default();
    let acts = stops.press(&[2], Way::Report, started, |_| a_task(State::Running));
    // Begun, with nothing sent yet, and its turn ended as the person's Escape would.
    let number = stops.number(2).expect("stopping");
    assert_eq!(
        acts,
        [
            Act::Begun {
                session: 2,
                number,
                send: false
            },
            Act::Interrupt { session: 2, number },
        ]
    );
    // No harness reports an interrupted turn: the board still says running, and nothing
    // is sent until the turn has had its moment to stop.
    assert!(stops.moved(2, |_| a_task(State::Running)).is_empty());
    assert_eq!(
        stops.settled(2, number, |_| a_task(State::Running)),
        [Act::Send { session: 2 }]
    );
    // A second look after the line is sent sends no second line.
    assert!(
        stops
            .settled(2, number, |_| a_task(State::Running))
            .is_empty()
    );
    // The line began a turn (one more than it had had), and that turn has ended.
    let after = |_| Facts {
        turns: 3,
        ..a_task(State::Waiting)
    };
    assert!(stops.take_last_report(2));
    assert_eq!(
        stops.moved(2, after),
        [Act::End {
            session: 2,
            wrote: true,
            tell: true
        }]
    );
    assert!(!stops.any());
}

#[test]
fn a_task_whose_prompt_was_answered_in_the_window_is_asked_for_its_report() {
    // #1525: an answer in the window puts the task back to running, and the board keeps
    // `asking` until the turn ends. That is no prompt in front of the person, so Stop and
    // get its report interrupts the turn and asks, as the window's question said it would.
    let answered = |_| Facts {
        asking: true,
        ..a_task(State::Running)
    };
    let mut stops = Stops::default();
    let acts = stops.press(&[2], Way::Report, started, answered);
    let number = stops.number(2).expect("stopping, not ended as it stands");
    assert_eq!(
        acts,
        [
            Act::Begun {
                session: 2,
                number,
                send: false
            },
            Act::Interrupt { session: 2, number },
        ]
    );
    assert_eq!(
        stops.settled(2, number, answered),
        [Act::Send { session: 2 }],
        "asked for its report, not ended without one"
    );
}

#[test]
fn stop_all_tasks_and_a_stop_at_a_limit_read_the_same_prompt_rule() {
    // #1498 and #1512 press the one stop, with every task below a session (or below the
    // task past its time) deepest first. Each task is judged by its own facts: one with
    // an ask open in the window is ended as it stands and nothing is typed into it, and
    // one whose prompt was answered there is interrupted and asked for its report.
    let ask_open = Facts {
        ask_open: true,
        ..a_task(State::Running)
    };
    let answered = Facts {
        asking: true,
        ..a_task(State::Running)
    };
    let facts = |session| match session {
        2 => answered,
        3 => ask_open,
        _ => waiting(),
    };
    let mut stops = Stops::default();
    let acts = stops.press(&[3, 2], Way::Report, started, facts);
    assert!(
        !acts.iter().any(|act| matches!(
            act,
            Act::Interrupt { session: 3, .. } | Act::Send { session: 3 }
        )),
        "{acts:?}"
    );
    assert!(ended(&acts).contains(&3), "{acts:?}");
    let number = stops.number(2).expect("asked for its report");
    assert!(
        acts.contains(&Act::Interrupt { session: 2, number }),
        "{acts:?}"
    );
    assert_eq!(stops.settled(2, number, facts), [Act::Send { session: 2 }]);
}

#[test]
fn a_task_with_an_ask_open_in_the_window_is_never_interrupted_or_typed_into() {
    // #1525: a permission ask held for the window, with no Notification heard: the board
    // says running and not asking. Nothing is sent into it, by its own stop or by a stop of
    // the chat above it with what is below.
    let ask_open = Facts {
        ask_open: true,
        ..a_task(State::Running)
    };
    let typed_into = |acts: &[Act], task: u32| {
        acts.iter().any(|act| {
            matches!(act, Act::Interrupt { session, .. } | Act::Send { session } if *session == task)
        })
    };

    // Its own stop: ended as it stands.
    let mut stops = Stops::default();
    let acts = stops.press(&[2], Way::Report, started, |_| ask_open);
    assert_eq!(
        acts,
        [Act::End {
            session: 2,
            wrote: false,
            tell: true
        }]
    );

    // Its asker's stop with what is below it, deepest first: the task is ended as it
    // stands, and its asker goes on as it would.
    let mut stops = Stops::default();
    let facts = |session| if session == 2 { ask_open } else { waiting() };
    let acts = stops.press(&[2, 1], Way::Report, started, facts);
    assert!(!typed_into(&acts, 2), "{acts:?}");
    assert!(ended(&acts).contains(&2), "{acts:?}");

    // And one whose ask opens while its interrupted turn settles is not sent its line.
    let mut stops = Stops::default();
    stops.press(&[2], Way::Report, started, |_| a_task(State::Running));
    let number = stops.number(2).unwrap();
    let acts = stops.settled(2, number, |_| ask_open);
    assert_eq!(ended(&acts), [2]);
    assert!(!typed_into(&acts, 2), "{acts:?}");
}

#[test]
fn a_waiting_task_is_asked_at_once_and_one_purlis_may_not_type_into_is_ended_as_it_stands() {
    let mut stops = Stops::default();
    let acts = stops.press(&[2], Way::Report, started, |_| a_task(State::Waiting));
    assert!(
        matches!(acts[..], [Act::Begun { send: true, .. }]),
        "{acts:?}"
    );

    // Each place purlis types nothing: a prompt, the person's keys or a harness it does
    // not type into, and one it has heard nothing from.
    let prompt = Facts {
        asking: true,
        ..a_task(State::Waiting)
    };
    let not_typed_into = |state| Facts {
        types: false,
        ..a_task(state)
    };
    for facts in [
        prompt,
        not_typed_into(State::Waiting),
        not_typed_into(State::Running),
        a_task(State::Unknown),
    ] {
        let mut stops = Stops::default();
        let acts = stops.press(&[2], Way::Report, started, |_| facts);
        assert_eq!(
            acts,
            [Act::End {
                session: 2,
                wrote: false,
                tell: true
            }],
            "{facts:?}"
        );
        assert!(!stops.any(), "never left stopping: {facts:?}");
    }
}

#[test]
fn a_task_that_shows_a_prompt_or_is_typed_in_before_its_line_is_sent_is_never_typed_into() {
    for now in [
        Facts {
            asking: true,
            ..a_task(State::Waiting)
        },
        Facts {
            types: false,
            ..a_task(State::Running)
        },
        a_task(State::Done),
    ] {
        let mut stops = Stops::default();
        stops.press(&[2], Way::Report, started, |_| a_task(State::Running));
        let number = stops.number(2).unwrap();
        let acts = stops.settled(2, number, |_| now);
        assert_eq!(ended(&acts), [2], "{now:?}");
        assert!(
            !acts.iter().any(|act| matches!(act, Act::Send { .. })),
            "{now:?}"
        );
    }
    // And one that comes to show a prompt while its turn settles is ended as it moves.
    let mut stops = Stops::default();
    stops.press(&[2], Way::Report, started, |_| a_task(State::Running));
    let prompt = |_| Facts {
        asking: true,
        ..a_task(State::Waiting)
    };
    assert_eq!(ended(&stops.moved(2, prompt)), [2]);
}

#[test]
fn a_line_that_starts_no_turn_ends_the_stop_and_one_that_did_is_left_to_its_turn() {
    // The bounded wait: the line was swallowed, and no turn began on it.
    let mut stops = Stops::default();
    stops.press(&[2], Way::Report, started, |_| a_task(State::Waiting));
    let number = stops.number(2).unwrap();
    assert_eq!(
        stops.unheard(2, number, |_| a_task(State::Waiting)),
        [Act::End {
            session: 2,
            wrote: false,
            tell: true
        }]
    );
    assert!(!stops.any());

    // A turn did begin: this clock ends nothing, and the last turn's own clock still does.
    let mut stops = Stops::default();
    stops.press(&[2], Way::Report, started, |_| a_task(State::Waiting));
    let number = stops.number(2).unwrap();
    let began = |_| Facts {
        turns: 3,
        ..a_task(State::Running)
    };
    assert!(stops.unheard(2, number, began).is_empty());
    assert!(stops.has(2));
    assert_eq!(ended(&stops.timed_out(2, number, began)), [2]);

    // The clock of an earlier stop of the chat ends no later one.
    let mut stops = Stops::default();
    stops.press(&[2], Way::Report, started, |_| a_task(State::Running));
    let earlier = stops.number(2).unwrap();
    stops.give_up(2, |_| a_task(State::Running));
    // Its close lets go of it, and it is stopped again later.
    stops.forget(2, |_| a_task(State::Done));
    stops.press(&[2], Way::Report, started, |_| a_task(State::Running));
    assert!(
        stops
            .settled(2, earlier, |_| a_task(State::Running))
            .is_empty()
    );
    assert!(
        stops
            .unheard(2, earlier, |_| a_task(State::Running))
            .is_empty()
    );
    assert!(stops.has(2));
}

#[test]
fn a_report_a_task_sends_once_its_stop_is_recorded_is_the_stop_s_at_any_step() {
    // Sent before it was asked, in the turn that was being ended: the stop's report all
    // the same, and it is then sent no line.
    let mut stops = Stops::default();
    stops.press(&[2], Way::Report, started, |_| a_task(State::Running));
    let number = stops.number(2).unwrap();
    assert!(stops.take_last_report(2));
    assert!(!stops.take_last_report(2), "one report, and no second");
    // No line is sent after it: its stop ends when its turn does, or when the moment
    // its ended turn was given has passed.
    let acts = stops.moved(2, |_| a_task(State::Waiting));
    assert_eq!(
        acts,
        [Act::End {
            session: 2,
            wrote: true,
            tell: true
        }]
    );
    assert!(
        stops
            .settled(2, number, |_| a_task(State::Running))
            .is_empty(),
        "ended once"
    );

    // Sent while it waited for the tasks below it: ended when they have, and not asked.
    let mut stops = Stops::default();
    let order = subtree(&LINEAGE, 4, true);
    stops.press(&order, Way::Report, started, |_| a_task(State::Waiting));
    assert!(stops.take_last_report(4), "held, and a task");
    let after = |_| Facts {
        turns: 3,
        ..a_task(State::Waiting)
    };
    let acts = stops.moved(5, after);
    assert_eq!(ended(&acts), [5, 4]);
    assert!(
        !acts
            .iter()
            .any(|act| matches!(act, Act::Begun { session: 4, .. })),
        "{acts:?}"
    );

    // A chat handed its work is as it was: its one report is its last turn's.
    let mut stops = Stops::default();
    stops.press(&[2], Way::Report, started, |_| running());
    assert!(!stops.take_last_report(2));
}

#[test]
fn close_now_ends_a_task_at_once_whatever_it_is_doing_and_everything_below_deepest_first() {
    for facts in [
        a_task(State::Running),
        a_task(State::Waiting),
        a_task(State::Unknown),
        Facts {
            asking: true,
            ..a_task(State::Waiting)
        },
    ] {
        let mut stops = Stops::default();
        let acts = stops.press(&[2], Way::Now, started, |_| facts);
        assert_eq!(
            acts,
            [Act::End {
                session: 2,
                wrote: false,
                tell: true
            }],
            "no turn, no line, no wait: {facts:?}"
        );
        assert!(!stops.any());
    }
    // With what is below it: deepest first, and only the chat it was pressed on is told
    // of, since each chat that asked for the others is ending in the same stop.
    let mut stops = Stops::default();
    let acts = stops.press(&subtree(&LINEAGE, 2, true), Way::Now, started, |_| {
        a_task(State::Running)
    });
    assert_eq!(
        acts,
        [
            Act::End {
                session: 5,
                wrote: false,
                tell: false
            },
            Act::End {
                session: 4,
                wrote: false,
                tell: false
            },
            Act::End {
                session: 2,
                wrote: false,
                tell: true
            },
        ]
    );
    // On a task already being stopped, it ends it without waiting for its turn, and a
    // report it had sent is still the stop's.
    let mut stops = Stops::default();
    stops.press(&[2], Way::Report, started, |_| a_task(State::Waiting));
    assert!(stops.take_last_report(2));
    assert_eq!(
        stops.press(&[2], Way::Now, started, |_| a_task(State::Running)),
        [Act::End {
            session: 2,
            wrote: true,
            tell: true
        }]
    );
}

// ----- a chat is in its stop until its end is carried out (review M1) -----

#[test]
fn a_chat_whose_end_is_decided_is_still_stopping_until_its_close_lets_go_of_it() {
    let mut stops = Stops::default();
    let order = subtree(&LINEAGE, 2, true);
    let acts = stops.press(&order, Way::Now, started, |_| a_task(State::Running));
    assert_eq!(ended(&acts), [5, 4, 2]);

    // Decided, and not carried out: nothing is being decided any more, and every chat of
    // the stop is still stopping. None starts a chat, and nor does a chat below one.
    assert!(!stops.any());
    for chat in [2, 4, 5] {
        assert!(stops.stopping(chat), "{chat}");
        assert!(stops.holds(chat, started), "{chat}");
    }
    assert!(!stops.holds(3, started), "outside the stop");
    assert_eq!(stops.now(), [2, 4, 5]);
    assert!(!stops.idle());

    // A report one of them still gets in is its stop's, once.
    assert!(stops.take_last_report(4));
    assert!(!stops.take_last_report(4));
    stops.give_back_last_report(4);
    assert!(stops.take_last_report(4));

    // Each close lets go of its own chat and of no other.
    assert!(stops.forget(5, |_| a_task(State::Done)).is_empty());
    assert!(!stops.stopping(5));
    assert!(
        stops.stopping(4) && stops.holds(5, started),
        "5 is still below 4"
    );
    stops.forget(4, |_| a_task(State::Done));
    stops.forget(2, |_| a_task(State::Done));
    assert!(stops.idle());
    assert!(!stops.take_last_report(2));
}

#[test]
fn a_chat_that_is_ending_is_not_pressed_decided_or_ended_a_second_time() {
    let mut stops = Stops::default();
    stops.press(&[2], Way::Now, started, |_| a_task(State::Running));

    // A second press of either way, a clock, a move and a program's end find it ending.
    assert!(
        stops
            .press(&[2], Way::Now, started, |_| a_task(State::Running))
            .is_empty()
    );
    assert!(
        stops
            .press(&[2], Way::Report, started, |_| a_task(State::Running))
            .is_empty()
    );
    assert!(stops.moved(2, |_| a_task(State::Waiting)).is_empty());
    assert!(stops.give_up(2, |_| a_task(State::Done)).is_empty());
    assert!(!stops.has(2) && stops.stopping(2));
    // A chat a handoff opened that is ending takes no report as its last words.
    let mut stops = Stops::default();
    stops.press(&[2], Way::Now, started, |_| running());
    assert!(!stops.take_last_report(2));
}

#[test]
fn a_task_that_reports_while_its_ended_turn_settles_is_ended_when_that_moment_has_passed() {
    // Fold-in 1. No harness reports the end of an interrupted turn, so a task that
    // reported in that moment would wait for a turn end that never comes.
    let mut stops = Stops::default();
    stops.press(&[2], Way::Report, started, |_| a_task(State::Running));
    let number = stops.number(2).unwrap();
    assert!(stops.take_last_report(2));

    assert_eq!(
        stops.settled(2, number, |_| a_task(State::Running)),
        [Act::End {
            session: 2,
            wrote: true,
            tell: true
        }]
    );
    // And the clock of another stop of it ends nothing.
    let mut stops = Stops::default();
    stops.press(&[2], Way::Report, started, |_| a_task(State::Running));
    let number = stops.number(2).unwrap();
    stops.take_last_report(2);
    assert!(
        stops
            .settled(2, number + 1, |_| a_task(State::Running))
            .is_empty()
    );
}

// ----- only the person -----
//
// `press` is private to this file, so the compiler holds that `stop_chat` and `end_task`
// are its only callers. **That is the guard.** The test below only shows that no spelling
// on this list reads as an ask today; it would still pass were an ask added under another
// spelling, so it is no evidence by itself. What every ask on the socket does to a plane's stops is tested where the asks are
// answered (`handoff.rs`).

#[test]
fn no_line_on_the_hook_socket_reads_as_a_stop() {
    // A chat's asks are the wire's `Ask`, and no spelling of a stop reads as one: the wire
    // has no such ask to read it as. (Whatever asks it gains, none reaches `press`: the
    // test above holds that.)
    use crate::hookwire::Ask;
    for forged in [
        r#"{"stop":{"chat":2}}"#,
        r#"{"stop_chat":{"chat":2,"below":true}}"#,
        r#"{"stop":{"chat":2,"session":3,"below":true}}"#,
        r#"{"stop_chat":{"plane":"/plane","session":3,"below":false}}"#,
        r#""stop""#,
        r#""stop_chat""#,
        // Nor of the two ways the person ends a task (#1488).
        r#"{"end_task":{"chat":2,"way":"now","below":false}}"#,
        r#"{"end_task":{"session":2,"way":"report","below":true}}"#,
        r#"{"task":{"chat":3,"what":{"end":{"of":2,"way":"now"}}}}"#,
        r#"{"task":{"chat":3,"what":{"close_now":{"of":2}}}}"#,
        r#"{"task":{"chat":3,"what":{"stop":{"of":2}}}}"#,
    ] {
        assert!(
            serde_json::from_str::<Ask>(forged).is_err(),
            "{forged} read as an ask"
        );
    }
    // The one ask that names a chat alone still reads, so the check above is of the words.
    assert!(serde_json::from_str::<Ask>(r#"{"ticket":{"chat":2}}"#).is_ok());
}

// ----- a chat's cancel of its task, on this engine (#1459) -----

/// A task its asking chat cancelled, on a harness purlis types into, in `state`.
fn cancelled(state: State) -> Facts {
    Facts {
        cancelled: true,
        ..a_task(state)
    }
}

#[test]
fn a_task_mid_turn_on_a_harness_that_takes_no_single_escape_is_asked_when_its_turn_ends() {
    // #1981: opencode is typed a line, and ends a turn on a second Escape only. Its turn
    // is never ended for it: the stop's or the cancel's line waits for its end.
    let opencode = |facts: Facts| Facts {
        interrupts: false,
        ..facts
    };
    assert_eq!(
        last_turn(&opencode(a_task(State::Running))),
        LastTurn::AtTurnEnd
    );
    assert_eq!(
        last_turn(&opencode(cancelled(State::Running))),
        LastTurn::AtTurnEnd
    );
    assert_eq!(last_turn(&opencode(a_task(State::Waiting))), LastTurn::Now);
    assert_eq!(
        last_turn(&opencode(cancelled(State::Waiting))),
        LastTurn::Now
    );
}

#[test]
fn a_cancel_s_turn_is_a_task_s_but_for_a_prompt_and_where_purlis_types_nothing() {
    // As a task's stop: asked at once where it waits, its turn ended where it runs.
    assert_eq!(last_turn(&cancelled(State::Waiting)), LastTurn::Now);
    assert_eq!(last_turn(&cancelled(State::Running)), LastTurn::Interrupted);
    assert_eq!(last_turn(&cancelled(State::Done)), LastTurn::None);
    // D-1459-2: a prompt in front of the person is waited for, never ended as it stands.
    let prompt = Facts {
        asking: true,
        ..cancelled(State::Waiting)
    };
    assert_eq!(last_turn(&prompt), LastTurn::AtTurnEnd);
    assert_eq!(
        last_turn(&Facts {
            cancelled: false,
            ..prompt
        }),
        LastTurn::None,
        "the person's stop ends it as it stands"
    );
    // D-1459-3: where purlis types nothing, its turn's end is waited for, bounded.
    let unmeasured = |state| Facts {
        types: false,
        measured: false,
        ..cancelled(state)
    };
    assert_eq!(last_turn(&unmeasured(State::Running)), LastTurn::AtTurnEnd);
    assert_eq!(last_turn(&unmeasured(State::Unknown)), LastTurn::AtTurnEnd);
    assert_eq!(
        last_turn(&unmeasured(State::Waiting)),
        LastTurn::None,
        "its turn has ended: nothing to wait for"
    );
    // The person's keys in its pane: the same wait, on a harness purlis types into.
    let keyed = |state| Facts {
        types: false,
        ..cancelled(state)
    };
    assert_eq!(last_turn(&keyed(State::Waiting)), LastTurn::AtTurnEnd);
    assert_eq!(last_turn(&keyed(State::Running)), LastTurn::AtTurnEnd);
}

#[test]
fn a_cancelled_task_on_a_harness_purlis_types_nothing_into_ends_when_its_turn_does() {
    // D-1459-3: nothing is typed, and its turn's end, or its bound, ends it.
    let unmeasured = |state| Facts {
        types: false,
        measured: false,
        ..cancelled(state)
    };
    let mut stops = Stops::default();
    let acts = stops.press(&[2], Way::Report, started, |_| unmeasured(State::Running));
    assert_eq!(
        acts,
        [Act::Begun {
            session: 2,
            number: 1,
            send: false
        }]
    );
    assert_eq!(stops.moved(2, |_| unmeasured(State::Running)), Vec::new());

    let acts = stops.moved(2, |_| unmeasured(State::Waiting));

    assert_eq!(
        acts,
        [Act::End {
            session: 2,
            wrote: false,
            tell: true
        }]
    );
    // And one whose turn does not end is ended at its bound.
    let mut stops = Stops::default();
    stops.press(&[2], Way::Report, started, |_| unmeasured(State::Running));
    assert_eq!(
        stops.timed_out(2, 1, |_| unmeasured(State::Running)),
        [Act::End {
            session: 2,
            wrote: false,
            tell: true
        }]
    );
}

#[test]
fn a_cancel_s_bound_is_set_again_while_a_prompt_shows_and_moves_on_once_it_is_answered() {
    // D-1459-2.
    let prompt = Facts {
        asking: true,
        ..cancelled(State::Waiting)
    };
    let mut stops = Stops::default();
    stops.press(&[2], Way::Report, started, |_| prompt);
    assert_eq!(stops.moved(2, |_| prompt), Vec::new(), "nothing typed");

    assert_eq!(
        stops.timed_out(2, 1, |_| prompt),
        [Act::Clock {
            session: 2,
            number: 1
        }]
    );
    assert!(stops.has(2), "still in its cancel");

    // Answered and its turn goes on: ended as a cancel ends a turn.
    assert_eq!(
        stops.moved(2, |_| cancelled(State::Running)),
        [Act::Interrupt {
            session: 2,
            number: 1
        }]
    );
    assert_eq!(
        stops.settled(2, 1, |_| cancelled(State::Running)),
        [Act::Send { session: 2 }]
    );
}

#[test]
fn a_turn_the_person_s_answer_lets_go_on_has_a_whole_bound_and_is_not_ended_at_once() {
    // D-1459-2, review: answered moments before the clock runs out, the turn is not
    // ended under them. The clock is set once more after a prompt showed, and then bounds.
    let prompt = Facts {
        asking: true,
        ..cancelled(State::Waiting)
    };
    let mut stops = Stops::default();
    stops.press(&[2], Way::Report, started, |_| prompt);
    assert_eq!(
        stops.moved(2, |_| cancelled(State::Running)),
        [Act::Interrupt {
            session: 2,
            number: 1
        }],
        "answered: its turn is ended as a cancel ends one"
    );

    // The clock set before the answer runs out: set once more, nothing ended.
    let set_again = [Act::Clock {
        session: 2,
        number: 1,
    }];
    assert_eq!(
        stops.timed_out(2, 1, |_| cancelled(State::Running)),
        set_again
    );
    assert!(stops.has(2));
    // And the next one, with no prompt since, ends it.
    assert_eq!(
        stops.timed_out(2, 1, |_| cancelled(State::Running)),
        [Act::End {
            session: 2,
            wrote: false,
            tell: true
        }]
    );

    // A prompt that showed and was answered within one clock counts the same.
    let mut stops = Stops::default();
    stops.press(&[2], Way::Report, started, |_| cancelled(State::Running));
    assert_eq!(stops.moved(2, |_| prompt), Vec::new());
    assert_eq!(
        stops.timed_out(2, 1, |_| cancelled(State::Running)),
        set_again
    );
    // A cancel with no prompt is bounded as a stop is.
    let mut stops = Stops::default();
    stops.press(&[2], Way::Report, started, |_| cancelled(State::Running));
    assert_eq!(
        stops.timed_out(2, 1, |_| cancelled(State::Running)),
        [Act::End {
            session: 2,
            wrote: false,
            tell: true
        }]
    );
}

#[test]
fn an_interrupted_cancelled_task_that_comes_to_show_a_prompt_waits_for_its_answer() {
    // D-1459-2: where the person's stop ends it as it stands, a cancel waits.
    let mut stops = Stops::default();
    stops.press(&[2], Way::Report, started, |_| cancelled(State::Running));
    let prompt = Facts {
        asking: true,
        ..cancelled(State::Waiting)
    };

    assert_eq!(stops.settled(2, 1, |_| prompt), Vec::new());
    assert_eq!(stops.moved(2, |_| prompt), Vec::new());
    assert!(stops.has(2));

    // Its turn ends, the prompt behind it: it is asked.
    assert_eq!(
        stops.moved(2, |_| cancelled(State::Waiting)),
        [Act::Send { session: 2 }]
    );
}

#[test]
fn a_cancel_holds_the_cancelled_task_and_not_the_chats_it_started() {
    // D-1459-4: a cancel takes the task alone.
    let mut stops = Stops::default();
    stops.press(&[2], Way::Report, started, |_| cancelled(State::Running));
    let is_cancelled = |chat: u32| chat == 2;

    assert!(stops.holds_but(2, started, is_cancelled), "the task itself");
    assert!(
        !stops.holds_but(4, started, is_cancelled),
        "a chat it started"
    );
    assert!(!stops.holds_but(5, started, is_cancelled));
    // A stop of the chat above it still holds everything below.
    stops.press(&[1], Way::Report, started, |_| running());
    assert!(stops.holds_but(4, started, is_cancelled));
}

#[test]
fn the_person_s_stop_lets_go_of_a_cancel_and_begins_its_own() {
    // D-T59-j3: what `cancels_give_way` asks of the engine.
    let mut stops = Stops::default();
    stops.press(&[2], Way::Report, started, |_| cancelled(State::Running));

    assert!(stops.let_go_of_a_cancel(2));
    assert!(!stops.stopping(2));
    let acts = stops.press(&[2], Way::Report, started, |_| a_task(State::Running));

    assert_eq!(
        acts,
        [
            Act::Begun {
                session: 2,
                number: 2,
                send: false
            },
            Act::Interrupt {
                session: 2,
                number: 2
            }
        ],
        "a stop of its own, under a number of its own"
    );
    // The cancel's clocks name the old number, and end nothing.
    assert_eq!(
        stops.timed_out(2, 1, |_| a_task(State::Running)),
        Vec::new()
    );
}

/// A waiting Claude Code task that owes `report`, as a side knows it.
fn known(from: &crate::reopen::HandedFrom) -> Known<'_> {
    Known {
        state: State::Waiting,
        asking: false,
        ask_open: false,
        turns: 2,
        shell: false,
        harness: Some(crate::harness::Harness::ClaudeCode),
        from: Some(from),
        keyed: false,
        cancelling: false,
    }
}

fn dispatched_owing(report: crate::reopen::Owed) -> crate::reopen::HandedFrom {
    crate::reopen::HandedFrom {
        chat: 3,
        id: Some("id-3".to_owned()),
        name: "chat 3".to_owned(),
        workspace: crate::active::Place::PlaneRoot,
        report,
        mode: crate::dispatchdecision::Mode::Task,
        depth: 1,
        root: None,
        above: None,
        by_person: false,
        long: false,
        policy: None,
    }
}

#[test]
fn a_task_that_owes_its_report_is_typed_into_unless_the_person_has_typed() {
    let from = dispatched_owing(crate::reopen::Owed::Due);
    assert_eq!(Facts::of(known(&from)), a_task(State::Waiting));
    let keyed = Facts::of(Known {
        keyed: true,
        ..known(&from)
    });
    assert!(keyed.measured && !keyed.types);
    assert_eq!(last_turn(&keyed), LastTurn::None);
}

#[test]
fn a_task_that_reported_is_asked_again_only_by_a_cancel_while_it_runs() {
    let from = dispatched_owing(crate::reopen::Owed::Again);
    assert!(!Facts::of(known(&from)).dispatched);
    let cancelled = Known {
        cancelling: true,
        ..known(&from)
    };
    assert!(Facts::of(cancelled).dispatched);
    let ended = Known {
        state: State::Done,
        ..cancelled
    };
    assert!(!Facts::of(ended).dispatched);
}

#[test]
fn a_stop_taken_over_after_its_report_takes_no_second_one() {
    let mut stops = Stops::default();
    stops.take_over(7, None, true, true);
    assert_eq!(stops.how_far(7), Some(HowFar::Wrote));
    assert!(!stops.take_last_report(7));
    stops.take_over(7, None, true, false);
    assert_eq!(stops.how_far(7), Some(HowFar::Asked));
    assert!(stops.take_last_report(7));
}

/// What this window does of the stop of chat 4 and of 5 below it, which it left to the home.
fn left_to_the_home() -> Stops {
    let mut stops = Stops::default();
    stops.leaves_to_the_home(&[5, 4], started, |_| a_task(State::Waiting));
    stops
}

#[test]
fn a_chat_left_to_the_home_is_stopping_and_nothing_here_moves_it() {
    let mut stops = left_to_the_home();
    assert_eq!(stops.now(), vec![4, 5]);
    assert!(stops.holds(5, started));
    assert_eq!(stops.moved(5, |_| a_task(State::Waiting)), vec![]);
    assert_eq!(stops.give_up(5, |_| a_task(State::Done)), vec![]);
    let number = stops.number(5).expect("in its stop");
    assert_eq!(
        stops.timed_out(5, number, |_| a_task(State::Waiting)),
        vec![]
    );
    // Nor does a press that takes in another: the home ends it.
    assert_eq!(
        stops.press(&[5, 4], Way::Now, started, |_| a_task(State::Waiting)),
        vec![]
    );
    assert!(stops.is_at_home(5));
}

#[test]
fn a_chat_the_home_says_is_over_is_ended_here_and_frees_the_one_above_it() {
    let mut stops = Stops::default();
    stops.leaves_to_the_home(&[5], started, |_| a_task(State::Waiting));
    // 4 is this window's, and waits for the one below it that the home is stopping.
    assert_eq!(
        stops.press(&[5, 4], Way::Report, started, |_| a_task(State::Waiting)),
        vec![]
    );
    let acts = stops.over_at_home(5, |_| a_task(State::Waiting));
    assert_eq!(
        acts[0],
        Act::End {
            session: 5,
            wrote: false,
            tell: false
        }
    );
    assert!(matches!(acts[1], Act::Begun { session: 4, .. }));
    assert_eq!(stops.over_at_home(5, |_| waiting()), vec![]);
}

#[test]
fn what_the_home_leaves_begins_here_as_a_press_would_have_begun_it() {
    let facts = |_| a_task(State::Waiting);
    let mut left = left_to_the_home();
    let begun = left.takes_back(&[5, 4], Way::Report, started, facts);
    // Deepest first, and 4 once 5 has ended.
    assert!(
        matches!(
            begun[..],
            [Act::Begun {
                session: 5,
                send: true,
                ..
            }]
        ),
        "{begun:?}"
    );
    assert!(matches!(
        left.give_up(5, facts)[..],
        [Act::End { session: 5, .. }, Act::Begun { session: 4, .. }]
    ));

    let ended = left_to_the_home().takes_back(&[5, 4], Way::Now, started, facts);
    assert!(
        matches!(
            ended[..],
            [
                Act::End {
                    session: 5,
                    tell: false,
                    ..
                },
                Act::End {
                    session: 4,
                    tell: true,
                    ..
                }
            ]
        ),
        "{ended:?}"
    );
    // One that is not the home's is left as it is.
    assert_eq!(left.takes_back(&[4], Way::Now, started, facts), vec![]);
}

#[test]
fn a_chat_that_may_have_been_typed_its_line_is_typed_none_here() {
    let mut stops = left_to_the_home();
    let number = stops.goes_on_here(5).expect("it was the home's");
    assert_eq!(stops.number(5), Some(number));
    assert_eq!(stops.moved(5, |_| a_task(State::Running)), vec![]);
    let ended = stops.moved(5, |_| a_task(State::Waiting));
    assert!(
        matches!(ended[..], [Act::End { session: 5, .. }]),
        "{ended:?}"
    );
    assert_eq!(stops.goes_on_here(5), None);
}

#[test]
fn a_stop_begun_here_gives_way_to_the_home_that_is_stopping_the_chat_too() {
    let mut stops = Stops::default();
    assert!(!stops.gives_way_to_the_home(7), "it is not being stopped");
    let _ = stops.press(&[7], Way::Report, |_| None, |_| waiting());
    let number = stops.number(7).expect("its stop");

    assert!(stops.gives_way_to_the_home(7));

    assert!(stops.is_at_home(7));
    assert!(stops.stopping(7));
    // Neither its board nor the clock of the stop that began here ends it.
    assert_eq!(stops.moved(7, |_| waiting()), vec![]);
    assert_eq!(stops.timed_out(7, number, |_| waiting()), vec![]);
    assert_eq!(stops.over_at_home(7, |_| waiting()).len(), 1);
    // Its end is decided: that is the window's to carry out.
    assert!(!stops.gives_way_to_the_home(7));
}
