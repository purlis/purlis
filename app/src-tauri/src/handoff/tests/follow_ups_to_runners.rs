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
    let records = held
        .tasks()
        .ledger()
        .talk
        .records(&crate::dispatched::key(&held, steward));
    let listed = dispatchtalk::records_text(&records).expect("listed");
    assert!(listed.contains("not known to be handed over"), "{listed}");
    // Kept all the same, for a runner that asks after all; from then on it is sent.
    assert_eq!(handed_on_the_runner(&held, &id, task).len(), 1);
    assert_eq!(
        not_handed(asks(&held, &id, steward, tell(task, "Then stop."))),
        None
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
