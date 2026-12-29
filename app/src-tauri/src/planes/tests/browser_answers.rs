// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The person's answer to a chat's browser Ask reaches the chat that asked** (#10092): a chat
//! waiting for the person is typed purlis's one line, and its next turn's hook hands it the
//! answer, so it carries on by itself. A chat at work is typed it as its turn ends. A Keep off
//! is told as a refusal and stays one.
//!
//! Driven as the app drives it: the chat's first browser tool reaches
//! [`crate::chatbrowsers::answered`] as its hook line would, and the person's press is what the
//! window's commands run ([`crate::chatbrowsers::allowed`], [`crate::chatbrowsers::kept_off`]).

use super::*;

use purlis_core::hookwire::{Answer, BrowseAsk, Browsing};
use purlis_session_protocol::browsing::Act;

/// purlis's line for an answer to an Ask of the chat's: its own words, and nothing the chat or
/// the person wrote.
const ANSWERED: &str = "purlis: the person has answered an Ask of this chat's. It is attached \
    to this turn as context, quoted as data.";

/// Chat `chat`'s first browser tool, as its hook line reaches the app: the browser Ask is
/// raised, and the call is refused at once in words that say the chat will be told.
fn the_chat_asks_for_a_browser(held: &Held, chat: u32) -> Answer {
    crate::chatbrowsers::answered(
        held,
        &BrowseAsk {
            chat,
            browser: None,
            call_id: "c-1".into(),
            waited: false,
            asked: Browsing::Act(Act::Open {
                address: "https://example.com/".into(),
            }),
        },
        0,
    )
}

fn refusal(answer: Answer) -> String {
    match answer {
        Answer::No { why } => why,
        other => panic!("a refusal, not {other:?}"),
    }
}

/// A chat that has had its turns and waits for the person, with its browser Ask raised.
fn a_waiting_chat_that_asked(dir: &Path) -> (Planes, Arc<Held>, u32, PathBuf) {
    let root = a_plane(&dir.join("plane"));
    let (planes, _told) = planes_telling_smart_closes();
    let held = planes.held(&planes.open(&root)).expect("it is held");
    let (chat, typed) = a_claude_stand_in(&held, dir, "asker", None);
    has_had_two_turns(&held, chat);
    let why = refusal(the_chat_asks_for_a_browser(&held, chat));
    assert!(
        why.contains("told"),
        "the call says the chat will be told: {why}"
    );
    assert_eq!(held.browsers().waiting().len(), 1, "the Ask waits");
    (planes, held, chat, typed)
}

#[test]
fn a_waiting_chat_is_typed_one_line_when_the_person_allows_its_browser_10092() {
    let dir = tempfile::tempdir().expect("a directory");
    let (_planes, held, chat, typed) = a_waiting_chat_that_asked(dir.path());
    std::thread::sleep(std::time::Duration::from_millis(200));
    assert_eq!(
        typed_into(&typed),
        "",
        "nothing is typed while the person decides"
    );

    crate::chatbrowsers::allowed(&held, chat, false).expect("allowed for this chat");

    let line = typed_as(ANSWERED);
    assert!(
        becomes(|| typed_into(&typed) == line),
        "the chat was not told: {:?}",
        typed_into(&typed)
    );
    // The answer is the chat's next turn's, and the line names none of it.
    let said = held.tasks().ledger().talk.from_person(chat);
    assert_eq!(said.len(), 1, "{said:?}");
    let told = purlis_core::dispatchtalk::person_said(&said[0]);
    assert!(told.contains("for this chat"), "{told}");
    held.close_chat(chat).unwrap();
}

#[test]
fn a_waiting_chat_is_typed_one_line_when_the_person_keeps_its_browser_off_and_it_stays_off_10092() {
    let dir = tempfile::tempdir().expect("a directory");
    let (_planes, held, chat, typed) = a_waiting_chat_that_asked(dir.path());

    crate::chatbrowsers::kept_off(&held, chat, Some("not today")).expect("kept off");

    let line = typed_as(ANSWERED);
    assert!(
        becomes(|| typed_into(&typed) == line),
        "the chat was not told: {:?}",
        typed_into(&typed)
    );
    let said = held.tasks().ledger().talk.from_person(chat);
    let told = purlis_core::dispatchtalk::person_said(&said[0]);
    assert!(
        told.contains("don't retry"),
        "a deny is told as one: {told}"
    );
    // A deny stays a deny: the chat's next call is refused, and asks nothing more.
    let why = refusal(the_chat_asks_for_a_browser(&held, chat));
    assert!(why.contains("don't retry"), "{why}");
    assert!(held.browsers().waiting().is_empty(), "asked again");
    held.close_chat(chat).unwrap();
}

#[test]
fn an_answer_to_a_chat_at_work_is_typed_about_as_its_turn_ends_10092() {
    use purlis_core::state::Event::{Stop, UserPromptSubmit};
    let dir = tempfile::tempdir().expect("a directory");
    let (_planes, held, chat, typed) = a_waiting_chat_that_asked(dir.path());
    reported(&held, chat, &[UserPromptSubmit]);

    crate::chatbrowsers::allowed(&held, chat, true).expect("allowed for this chat");
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(typed_into(&typed), "", "typed into a running turn");

    reported(&held, chat, &[Stop]);

    let line = typed_as(ANSWERED);
    assert!(
        becomes(|| typed_into(&typed) == line),
        "not typed at the turn's end: {:?}",
        typed_into(&typed)
    );
    held.close_chat(chat).unwrap();
}
