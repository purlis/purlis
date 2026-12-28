// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;

fn chat(chat: u32) -> ChatFacts {
    ChatFacts {
        chat,
        name: format!("chat {chat}"),
        ..ChatFacts::default()
    }
}

#[test]
fn a_home_that_takes_the_project_is_told_every_chat_and_then_only_what_changed() {
    let mut said = Said::default();
    let project = ProjectFacts::default();
    let first = said
        .unsaid(1, &[chat(1), chat(2)], &project, false)
        .expect("everything");
    assert!(first.whole);
    assert_eq!(first.chats, [chat(1), chat(2)]);
    assert_eq!(first.project, Some(ProjectFacts::default()));
    said.told(1, vec![chat(1), chat(2)], project.clone());
    assert_eq!(said.unsaid(1, &[chat(1), chat(2)], &project, false), None);

    let stuck = ChatFacts {
        stuck: true,
        ..chat(2)
    };
    let next = said
        .unsaid(1, std::slice::from_ref(&stuck), &project, false)
        .expect("a change");
    let expected = Telling {
        chats: vec![stuck],
        gone: vec![1],
        ..Telling::default()
    };
    assert_eq!(next, expected);
    // A home that holds the project anew knows nothing of it.
    assert!(
        said.unsaid(2, &[chat(1)], &project, false)
            .expect("all")
            .whole
    );
}

#[test]
fn a_telling_that_failed_is_made_again_a_few_times_and_then_only_on_a_change() {
    let waits: Vec<Option<u64>> = (0..=6)
        .map(|failed| told_again_after(failed).map(|wait| wait.as_secs()))
        .collect();
    assert_eq!(
        waits,
        [None, Some(1), Some(2), Some(4), Some(8), Some(16), None]
    );
}

#[test]
fn a_press_of_accept_is_told_even_where_no_chat_changed() {
    let mut said = Said::default();
    let project = ProjectFacts::default();
    said.told(1, Vec::new(), project.clone());
    assert_eq!(
        said.unsaid(1, &[], &project, true),
        Some(Telling {
            accepted: true,
            ..Telling::default()
        })
    );
}
