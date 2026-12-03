// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;
use purlis_core::dispatchtalk::{PersonSaid, Talk, person_said};

const NOW: u64 = 1_800_000_000;
const REQUEST: &str = r#"{"repo":"o/r","number":5}"#;

fn refused<'a>(chat: &'a str, why: Why) -> Refused<'a> {
    Refused {
        rules: vec!["guards-merge-hold"],
        action: "merge",
        resource: ("Branch", "o/r#5"),
        request: REQUEST,
        said: "merge request 5 of o/r",
        workspace: "ws",
        chat,
        why,
    }
}

fn a_store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().expect("a directory");
    let store = Store::in_data(dir.path());
    (dir, store)
}

#[test]
fn an_ask_for_an_unattended_chat_is_refused_and_raised_in_needs_you() {
    let (_dir, store) = a_store();
    let said = raise_in(
        Some(&store),
        &refused("01CHAT", Why::Unattended),
        NOW,
        Caps::shipped(),
    );

    assert!(
        said.starts_with("Refused: merge request 5 of o/r."),
        "{said}"
    );
    assert!(said.contains("Nobody is at this chat"), "{said}");
    assert!(said.contains("It is in needs-you"), "{said}");
    let record = store.read(NOW, Caps::shipped()).expect("reads");
    let [item] = record.items() else {
        panic!("one item: {:?}", record.items());
    };
    assert_eq!(item.key.rule, "guards-merge-hold");
    assert_eq!(item.key.resource, "o/r#5");
    assert_eq!(item.key.workspace, "ws");
    assert_eq!(item.resource_kind, "Branch");
    assert_eq!(item.chats, ["01CHAT"]);
    assert_eq!(item.why, Why::Unattended);
}

#[test]
fn the_same_ask_from_two_chats_is_one_item_with_a_chat_count() {
    let (_dir, store) = a_store();
    raise_in(
        Some(&store),
        &refused("01A", Why::Unattended),
        NOW,
        Caps::shipped(),
    );
    raise_in(
        Some(&store),
        &refused("01B", Why::Unattended),
        NOW + 5,
        Caps::shipped(),
    );

    let record = store.read(NOW + 5, Caps::shipped()).expect("reads");
    let [item] = record.items() else {
        panic!("one item: {:?}", record.items());
    };
    assert_eq!(item.chat_count(), 2);
    assert_eq!(item.last, NOW + 5);
}

#[test]
fn each_rule_that_asks_is_an_item_of_its_own() {
    let (_dir, store) = a_store();
    let two = Refused {
        rules: vec!["guards-merge-hold", "guards-git-protected-push"],
        ..refused("01A", Why::Unattended)
    };
    raise_in(Some(&store), &two, NOW, Caps::shipped());

    assert_eq!(
        store
            .read(NOW, Caps::shipped())
            .expect("reads")
            .items()
            .len(),
        2
    );
}

#[test]
fn an_ask_needs_you_cannot_keep_says_the_person_was_not_told() {
    let said = raise_in(None, &refused("01A", Why::Unattended), NOW, Caps::shipped());
    assert!(said.contains("could not be kept in needs-you"), "{said}");

    // Nor one no rule asks: there is nothing to key it by.
    let (_dir, store) = a_store();
    let none = Refused {
        rules: Vec::new(),
        ..refused("01A", Why::Unattended)
    };
    let said = raise_in(Some(&store), &none, NOW, Caps::shipped());
    assert!(said.contains("could not be kept in needs-you"), "{said}");
    assert!(
        store
            .read(NOW, Caps::shipped())
            .expect("reads")
            .items()
            .is_empty()
    );
}

#[test]
fn a_needs_you_answer_is_told_at_the_chat_s_next_call_once() {
    let (_dir, store) = a_store();
    raise_in(
        Some(&store),
        &refused("01A", Why::Unattended),
        NOW,
        Caps::shipped(),
    );
    let id = store.read(NOW, Caps::shipped()).expect("reads").items()[0]
        .key
        .id();
    store
        .deny(&id, NOW + 60, Caps::shipped())
        .expect("written")
        .expect("denied");

    let mut talk = Talk::default();
    tell_next_call_in(Some(&store), &mut talk, 3, "01A", NOW + 61, Caps::shipped());
    let said = talk.from_person(3);
    let [word @ PersonSaid::NeedsYou { .. }] = said.as_slice() else {
        panic!("one needs-you word: {said:?}");
    };
    let line = person_said(word);
    assert!(
        line.contains("The person denied merge request 5 of o/r"),
        "{line}"
    );

    // Taken: the next call hands nothing more, and another chat was never told.
    talk.handed_from_person(3, &[word.number()]);
    tell_next_call_in(Some(&store), &mut talk, 3, "01A", NOW + 62, Caps::shipped());
    assert!(talk.from_person(3).is_empty());
    tell_next_call_in(Some(&store), &mut talk, 4, "01B", NOW + 62, Caps::shipped());
    assert!(talk.from_person(4).is_empty());
}
