// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A follow-up to a task on a pool's runner arrives with its text** (#9718). The app leaves
//! it on its own machine; the task's hook, on the runner, asks for it over the link as its turn
//! begins. And its sender is told where purlis cannot say the text will arrive.
//!
//! The seam is [`task_questions_on_runners`]'s: the app's answer to each line as the pool's link
//! hands it on. The hook's side of it is `purlis-cli`'s `dispatch_from_inside_the_app`.

use super::task_questions_on_runners::{POOL, a_task_of_a_chat_here_on_a_runner, over_the_link};
use super::*;

/// What the hook of chat `chat`, on the pool's runner, is handed as its turn begins.
fn handed_on_the_runner(held: &Held, id: &PlaneId, chat: u32) -> Vec<(String, Message)> {
    match over_the_link(held, id, chat, What::Messages) {
        Answer::Task(answered) => match *answered {
            Answered::Messages { waiting } => waiting,
            other => panic!("its messages, not {other:?}"),
        },
        other => panic!("its messages, not {other:?}"),
    }
}

/// Why purlis could not say the text of the follow-up `said` answers will be handed over.
fn not_handed(said: Answer) -> Option<String> {
    let Answer::Task(answered) = said else {
        panic!("sent, not {said:?}")
    };
    let Answered::Sent { not_handed, .. } = *answered else {
        panic!("sent, not {answered:?}")
    };
    not_handed
}

#[test]
fn a_task_on_a_runner_is_handed_a_follow_up_s_full_text_once() {
    let (_plane, _host, _planes, id, held, steward, task) = a_task_of_a_chat_here_on_a_runner();
    // The turn its brief began asked, and nothing waited.
    assert!(handed_on_the_runner(&held, &id, task).is_empty());
    let text = "Also count the retries.\nThen the timeouts, by queue.";

    assert_eq!(
        asks(&held, &id, steward, tell(task, text)),
        told("check prod", 1)
    );

    let handed = handed_on_the_runner(&held, &id, task);
    assert_eq!(handed.len(), 1, "{handed:?}");
    assert_eq!(handed[0].1.text, text);
    assert_eq!(handed[0].1.instruction, Some(1));
    // Reading is not having: it is handed again until the turn says it has it.
    assert_eq!(handed_on_the_runner(&held, &id, task), handed);
    over_the_link(
        &held,
        &id,
        task,
        What::TookMessages {
            names: vec![handed[0].0.clone()],
        },
    );
    assert!(handed_on_the_runner(&held, &id, task).is_empty());
}

#[test]
fn a_chat_is_handed_only_its_own_messages() {
    let (_plane, _host, _planes, id, held, steward, task) = a_task_of_a_chat_here_on_a_runner();
    let other = a_task_of(&held, &id, steward, "check staging");

    asks(&held, &id, steward, tell(task, "Also count the retries."));

    assert!(handed_on_the_runner(&held, &id, other).is_empty());
    assert_eq!(handed_on_the_runner(&held, &id, task).len(), 1);
}

#[test]
fn a_follow_up_to_a_runner_that_never_asked_for_messages_is_not_said_to_be_sent() {
    let (_plane, _host, _planes, id, held, steward, task) = a_task_of_a_chat_here_on_a_runner();

    let why = not_handed(asks(
        &held,
        &id,
        steward,
        tell(task, "Also count the retries."),
    ))
    .expect("said");

    assert!(
        why.contains(POOL) && why.contains("never its text"),
        "{why}"
    );
    // Its sender's list says the same.
    let listed = || {
        let steward = crate::dispatched::key(&held, steward);
        let records = held.tasks().ledger().talk.records(&steward);
        dispatchtalk::records_text(&records).expect("listed")
    };
    let before = listed();
    assert!(before.contains("not known to be handed over"), "{before}");
    // Kept all the same, for a runner that asks after all; from then on it is sent.
    let handed = handed_on_the_runner(&held, &id, task);
    assert_eq!(handed.len(), 1);
    has_them(&held, &id, task, &handed);
    // Its turn has the text now, and the list says so.
    let after = listed();
    assert!(!after.contains("not known to be handed over"), "{after}");
    assert_eq!(
        not_handed(asks(&held, &id, steward, tell(task, "Then stop."))),
        None
    );
}

/// The runner's hook has printed `handed` for chat `chat`'s turn, and says so.
fn has_them(held: &Held, id: &PlaneId, chat: u32, handed: &[(String, Message)]) {
    let names = handed.iter().map(|(name, _)| name.clone()).collect();
    over_the_link(held, id, chat, What::TookMessages { names });
}

/// Chat `task`'s own turn begins, or ends, as the hook channel has it.
fn turn(held: &Held, task: u32, event: Event) {
    the_board_hears(held, task, event);
    crate::dispatched::heard(
        held,
        &purlis_core::hookwire::Report {
            chat: task,
            event,
            conversation: purlis_core::hookwire::Conversation::Unknown,
            pid: Some(4000 + task),
            agent: None,
            detail: purlis_core::state::Detail::default(),
        },
    );
    crate::dispatched::woke_later::settled();
}

/// Whether purlis typed chat `task` a line that says a message came.
fn told_of_a_message(host: &Pretend, task: u32) -> bool {
    host.typed(task)
        .iter()
        .any(|line| String::from_utf8_lossy(line).contains("has sent it a message"))
}

/// The app answered the hook too late, so the turn ran without the text: as it ends the task is
/// told of the message again, which starts a turn that asks once more.
#[test]
fn a_turn_that_ends_without_its_follow_up_s_text_is_told_of_it_again() {
    let (_plane, host, _planes, id, held, steward, task) = a_task_of_a_chat_here_on_a_runner();
    handed_on_the_runner(&held, &id, task);
    asks(&held, &id, steward, tell(task, "Also count the retries."));
    // The turn that was to be handed it, which clears what had landed.
    turn(&held, task, Event::UserPromptSubmit);
    assert!(!told_of_a_message(&host, task));

    turn(&held, task, Event::Stop);

    assert!(told_of_a_message(&host, task));
}

#[test]
fn a_turn_that_has_its_follow_up_s_text_is_not_told_of_it_again() {
    let (_plane, host, _planes, id, held, steward, task) = a_task_of_a_chat_here_on_a_runner();
    handed_on_the_runner(&held, &id, task);
    asks(&held, &id, steward, tell(task, "Also count the retries."));
    turn(&held, task, Event::UserPromptSubmit);
    let handed = handed_on_the_runner(&held, &id, task);
    has_them(&held, &id, task, &handed);

    turn(&held, task, Event::Stop);

    assert!(!told_of_a_message(&host, task));
}

/// Task `task` asks its asking chat a question, over the link.
fn asks_a_question(held: &Held, id: &PlaneId, task: u32) {
    over_the_link(
        held,
        id,
        task,
        What::Question {
            text: "Which one?".to_owned(),
        },
    );
}

/// What chat `steward` answers task `task`'s question with, on this machine.
fn the_blue_one(held: &Held, id: &PlaneId, steward: u32, task: u32) -> Answer {
    asks(
        held,
        id,
        steward,
        What::Answer {
            to: task,
            text: "The blue one".to_owned(),
        },
    )
}

/// An answer that comes once the task's `purlis dispatch ask` has stopped waiting is in no
/// reply of the app's: the task's next turn asks for it, as for a follow-up.
#[test]
fn an_answer_that_comes_after_its_question_stopped_waiting_arrives_with_its_text() {
    let (_plane, _host, _planes, id, held, steward, task) = a_task_of_a_chat_here_on_a_runner();
    handed_on_the_runner(&held, &id, task);
    asks_a_question(&held, &id, task);
    // Its command waits its time out, and goes.
    over_the_link(&held, &id, task, What::AwaitAnswer { within_secs: 1 });

    assert_eq!(not_handed(the_blue_one(&held, &id, steward, task)), None);

    let handed = handed_on_the_runner(&held, &id, task);
    assert_eq!(handed.len(), 1, "{handed:?}");
    assert_eq!(handed[0].1.kind, Kind::Answer);
    assert_eq!(handed[0].1.text, "The blue one");
    has_them(&held, &id, task, &handed);
    assert!(handed_on_the_runner(&held, &id, task).is_empty());
}

/// An older runner loses the late answer to its first question. The one its second question's
/// command waits for does not make the first a message it had.
#[test]
fn an_answer_that_was_lost_is_still_listed_so_once_a_later_one_arrives() {
    let (_plane, _host, _planes, id, held, steward, task) = a_task_of_a_chat_here_on_a_runner();
    asks_a_question(&held, &id, task);
    the_blue_one(&held, &id, steward, task);
    turn(&held, task, Event::UserPromptSubmit);
    asks_a_question(&held, &id, task);
    let waiting = waits_for_its_answer(&held, &id, task);
    the_blue_one(&held, &id, steward, task);
    waiting.join().expect("answered");
    over_the_link(&held, &id, task, What::GotAnswer);

    assert_eq!(unsure_answers(&held, steward), [true, false]);
}

#[test]
fn a_late_answer_to_a_runner_that_never_asked_for_messages_is_not_said_to_be_sent() {
    let (_plane, _host, _planes, id, held, steward, task) = a_task_of_a_chat_here_on_a_runner();
    asks_a_question(&held, &id, task);

    let why = not_handed(the_blue_one(&held, &id, steward, task)).expect("said");

    assert!(
        why.contains(POOL) && why.contains("never its text"),
        "{why}"
    );
}

/// Task `task`'s command waits for the answer to its question, parked by the time this returns.
fn waits_for_its_answer(held: &Held, id: &PlaneId, task: u32) -> std::thread::JoinHandle<Answer> {
    let (waiting_held, waiting_id) = (kept(held), id.clone());
    let waiting = std::thread::spawn(move || {
        over_the_link(
            &waiting_held,
            &waiting_id,
            task,
            What::AwaitAnswer { within_secs: 100 },
        )
    });
    let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while held.tasks().parked_now(task) == 0 {
        assert!(std::time::Instant::now() < until, "it never waited");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    waiting
}

/// The command that waits is given the text in the app's reply, on a runner of any age.
#[test]
fn an_answer_its_task_s_command_still_waits_for_is_said_to_be_sent() {
    let (_plane, _host, _planes, id, held, steward, task) = a_task_of_a_chat_here_on_a_runner();
    asks_a_question(&held, &id, task);
    let waiting = waits_for_its_answer(&held, &id, task);

    assert_eq!(not_handed(the_blue_one(&held, &id, steward, task)), None);

    let Answer::Task(replied) = waiting.join().expect("waited") else {
        panic!("an answer")
    };
    assert!(
        matches!(&*replied, Answered::Replied { what: Reply::Answered { text, .. } }
            if text == "The blue one"),
        "{replied:?}"
    );
}

/// The link took the waiting command's line with it: the app's reply reaches nobody.
#[test]
fn an_answer_while_the_runner_s_link_is_down_is_not_said_to_be_sent_though_a_command_waited() {
    let (_plane, host, _planes, id, held, steward, task) = a_task_of_a_chat_here_on_a_runner();
    asks_a_question(&held, &id, task);
    let waiting = waits_for_its_answer(&held, &id, task);
    host.link_down(&[task]);

    let why = not_handed(the_blue_one(&held, &id, steward, task)).expect("said");

    assert!(why.contains(POOL) && why.contains("is down"), "{why}");
    waiting.join().expect("ended");
}

#[test]
fn a_wait_for_an_answer_ends_as_its_runner_s_link_is_lost() {
    let (_plane, host, _planes, id, held, steward, task) = a_task_of_a_chat_here_on_a_runner();
    asks_a_question(&held, &id, task);
    let waiting = waits_for_its_answer(&held, &id, task);
    let began = std::time::Instant::now();
    host.link_down(&[task]);

    let said = waiting.join().expect("ended");
    let Answer::Task(replied) = said else {
        panic!("not yet, not {said:?}")
    };
    assert!(
        matches!(
            &*replied,
            Answered::Replied {
                what: Reply::NotYet { .. }
            }
        ),
        "{replied:?}"
    );
    assert!(
        began.elapsed() < std::time::Duration::from_secs(60),
        "it waited its time out"
    );
    // The link is back, and the command that waited is not: nothing is sure of this answer.
    host.link_back(&[task]);
    assert!(not_handed(the_blue_one(&held, &id, steward, task)).is_some());
}

/// The wait is there before the queue is delivered, so the answer in it is one it waits for.
#[test]
fn an_answer_queued_for_a_waiting_command_on_a_runner_is_listed_as_delivered() {
    let (_plane, _host, _planes, id, held, steward, task) = a_task_of_a_chat_here_on_a_runner();
    asks_a_question(&held, &id, task);
    let Some(_) = queued_by(
        &held,
        steward,
        purlis_core::dispatchqueue::Queued::Answer {
            to: task,
            text: "The blue one".to_owned(),
        },
    ) else {
        return;
    };

    let said = over_the_link(&held, &id, task, What::AwaitAnswer { within_secs: 2 });

    assert!(
        matches!(&said, Answer::Task(answered) if matches!(
            &**answered,
            Answered::Replied { what: Reply::Answered { text, .. } } if text == "The blue one"
        )),
        "{said:?}"
    );
    assert_eq!(unsure_answers(&held, steward), [false]);
}

/// Of each answer chat `steward` sent, whether its list says it may not be handed over.
fn unsure_answers(held: &Held, steward: u32) -> Vec<bool> {
    let steward = crate::dispatched::key(held, steward);
    held.tasks()
        .ledger()
        .talk
        .records(&steward)
        .iter()
        .filter(|record| record.kind == Kind::Answer)
        .map(|record| record.to[0].not_handed.is_some())
        .collect()
}

/// An answer given before the task's command began to wait is unsure, until the command has it.
#[test]
fn an_answer_a_command_took_is_no_longer_listed_as_one_that_may_not_be_handed_over() {
    let (_plane, _host, _planes, id, held, steward, task) = a_task_of_a_chat_here_on_a_runner();
    asks_a_question(&held, &id, task);
    the_blue_one(&held, &id, steward, task);
    assert_eq!(unsure_answers(&held, steward), [true]);

    over_the_link(&held, &id, task, What::AwaitAnswer { within_secs: 2 });
    over_the_link(&held, &id, task, What::GotAnswer);

    assert_eq!(unsure_answers(&held, steward), [false]);
}

/// A task that owes its report is asked for it once its work is over, and a message it has not
/// had is work still to come.
#[test]
fn a_task_that_misses_a_follow_up_twice_is_told_twice_and_no_report_is_made_for_it() {
    let (_plane, host, _planes, id, held, steward, task) = a_task_of_a_chat_here_on_a_runner();
    handed_on_the_runner(&held, &id, task);
    asks(&held, &id, steward, tell(task, "Also count the retries."));

    for _ in 0..2 {
        turn(&held, task, Event::UserPromptSubmit);
        turn(&held, task, Event::Stop);
    }

    let told = host
        .typed(task)
        .iter()
        .filter(|line| String::from_utf8_lossy(line).contains("has sent it a message"))
        .count();
    assert_eq!(told, 2);
    assert!(
        held.tasks().ledger().report(task).is_none(),
        "no report was made"
    );
}

#[test]
fn a_follow_up_to_every_task_says_which_may_not_be_handed_its_text() {
    let (_plane, _host, _planes, id, held, steward, task) = a_task_of_a_chat_here_on_a_runner();
    let here = a_task_of(&held, &id, steward, "check staging");
    works(&held, here);

    let said = asks(
        &held,
        &id,
        steward,
        What::TellAll {
            text: "Wrap up.".to_owned(),
        },
    );

    let Answer::Task(answered) = said else {
        panic!("sent, not {said:?}")
    };
    let Answered::SentAll { to, .. } = *answered else {
        panic!("sent, not {answered:?}")
    };
    let unsure: Vec<(u32, bool)> = to
        .iter()
        .map(|to| (to.chat, to.not_handed.is_some()))
        .collect();
    assert_eq!(unsure, [(task, true), (here, false)]);
}

#[test]
fn a_follow_up_while_the_runner_s_link_is_down_says_so() {
    let (_plane, host, _planes, id, held, steward, task) = a_task_of_a_chat_here_on_a_runner();
    handed_on_the_runner(&held, &id, task);
    host.link_down(&[task]);

    let why = not_handed(asks(
        &held,
        &id,
        steward,
        tell(task, "Also count the retries."),
    ))
    .expect("said");
    assert!(why.contains(POOL) && why.contains("is down"), "{why}");

    host.link_back(&[task]);
    assert_eq!(
        not_handed(asks(&held, &id, steward, tell(task, "Then stop."))),
        None
    );
    assert_eq!(
        handed_on_the_runner(&held, &id, task).len(),
        2,
        "both are kept"
    );
}

/// **A follow-up is not listed as delivered while its task's runner can't be reached** (#10915),
/// though the link was up as it was sent; one the task has is.
#[test]
fn a_follow_up_sent_before_the_link_went_is_not_listed_as_delivered_while_it_is_down() {
    let (_plane, host, _planes, id, held, steward, task) = a_task_of_a_chat_here_on_a_runner();
    handed_on_the_runner(&held, &id, task);
    assert_eq!(
        not_handed(asks(&held, &id, steward, tell(task, "Then stop."))),
        None
    );
    let listed = || {
        let records = crate::dispatched::records(&held, steward);
        dispatchtalk::records_text(&records).expect("listed")
    };
    assert!(listed().contains("delivered"), "{}", listed());

    host.link_down(&[task]);
    let down = listed();
    assert!(
        !down.contains("delivered") && down.contains(POOL) && down.contains("is down"),
        "{down}"
    );

    host.link_back(&[task]);
    assert!(listed().contains("delivered"), "{}", listed());
    let handed = handed_on_the_runner(&held, &id, task);
    has_them(&held, &id, task, &handed);
    host.link_down(&[task]);
    assert!(listed().contains("delivered"), "it has it: {}", listed());
}

/// The window no longer reaches the runner a task runs on, with no word that its link is down.
#[test]
fn a_follow_up_to_a_task_whose_runner_is_out_of_reach_says_so() {
    let (_plane, host, _planes, id, held, steward, task) = a_task_of_a_chat_here_on_a_runner();
    handed_on_the_runner(&held, &id, task);
    host.goes_out_of_reach(task);

    let why = not_handed(asks(&held, &id, steward, tell(task, "Then stop."))).expect("said");

    assert!(why.contains(POOL) && why.contains("is down"), "{why}");
}
