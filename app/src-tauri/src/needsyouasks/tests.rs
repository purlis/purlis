// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;
use purlis_core::dispatchtalk::{PersonSaid, Talk, person_said};

const NOW: u64 = 1_800_000_000;
const PROJECT: &str = "/p/a";
const REQUEST: &str = r#"{"repo":"o/r","number":5}"#;

fn refused<'a>(chat: &'a str, why: Why) -> Refused<'a> {
    Refused {
        rules: vec!["guards-merge-hold"],
        action: "merge",
        resource: ("Branch", "o/r#5"),
        request: REQUEST,
        said: "merge request 5 of o/r",
        workspace: "ws",
        chat: Some(chat),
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
        PROJECT,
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
        PROJECT,
        NOW,
        Caps::shipped(),
    );
    raise_in(
        Some(&store),
        &refused("01B", Why::Unattended),
        PROJECT,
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
    raise_in(Some(&store), &two, PROJECT, NOW, Caps::shipped());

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
    let said = raise_in(
        None,
        &refused("01A", Why::Unattended),
        PROJECT,
        NOW,
        Caps::shipped(),
    );
    assert!(said.contains("could not be kept in needs-you"), "{said}");

    // Nor one no rule asks: there is nothing to key it by.
    let (_dir, store) = a_store();
    let none = Refused {
        rules: Vec::new(),
        ..refused("01A", Why::Unattended)
    };
    let said = raise_in(Some(&store), &none, PROJECT, NOW, Caps::shipped());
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
        PROJECT,
        NOW,
        Caps::shipped(),
    );
    let id = store.read(NOW, Caps::shipped()).expect("reads").items()[0]
        .key
        .id();
    store.deny(&id, NOW + 60).expect("written").expect("denied");

    let mut talk = Talk::default();
    tell_next_call_in(Some(&store), &mut talk, 3, Some("01A"));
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
    tell_next_call_in(Some(&store), &mut talk, 3, Some("01A"));
    assert!(talk.from_person(3).is_empty());
    tell_next_call_in(Some(&store), &mut talk, 4, Some("01B"));
    assert!(talk.from_person(4).is_empty());
}

/// Review of #7471, round 2: **a turn in project A leaves project B's items untouched**,
/// whatever A's caps: taking a chat's notes holds no cap at all.
#[test]
fn a_turn_in_one_project_leaves_another_projects_items_untouched() {
    let (_dir, store) = a_store();
    for one in ["b-one", "b-two"] {
        let rule = [one];
        let b = Refused {
            rules: rule.to_vec(),
            ..refused("01B", Why::Unattended)
        };
        raise_in(Some(&store), &b, "/p/b", NOW, Caps::shipped());
    }
    raise_in(
        Some(&store),
        &refused("01A", Why::Unattended),
        PROJECT,
        NOW,
        Caps::shipped(),
    );
    let record = store.read(NOW, Caps::none()).expect("reads");
    let a = record.items().iter().find(|one| one.project == PROJECT);
    let id = a.expect("A's item").key.id();
    store.deny(&id, NOW).expect("written").expect("denied");

    // A's turn: whatever A's caps are, it holds none.
    let mut talk = Talk::default();
    tell_next_call_in(Some(&store), &mut talk, 3, Some("01A"));
    assert_eq!(talk.from_person(3).len(), 1, "A is told");
    let record = store.read(NOW, Caps::none()).expect("reads");
    let of_b: Vec<_> = record
        .items()
        .iter()
        .filter(|one| one.project == "/p/b")
        .collect();
    assert_eq!(of_b.len(), 2, "{:?}", record.items());
}

/// Review of #7471, round 2: **a chat with no ULID is never named by its number**. Its ask is
/// refused as not kept, and no note kept for a chat named by that number reaches it.
#[test]
fn a_chat_with_no_ulid_keeps_nothing_and_is_told_nothing_by_its_number() {
    let (_dir, store) = a_store();
    let nameless = Refused {
        chat: None,
        ..refused("unused", Why::Unattended)
    };
    let said = raise_in(Some(&store), &nameless, PROJECT, NOW, Caps::shipped());
    assert!(said.contains("could not be kept in needs-you"), "{said}");
    assert!(
        store
            .read(NOW, Caps::none())
            .expect("reads")
            .items()
            .is_empty()
    );

    // A note kept for "3" (a number, as a chat was once named before it had a ULID) is for
    // whichever chat held 3 then: chat 3 now, with no ULID, is not told it.
    raise_in(
        Some(&store),
        &refused("3", Why::Unattended),
        PROJECT,
        NOW,
        Caps::shipped(),
    );
    let id = store.read(NOW, Caps::none()).expect("reads").items()[0]
        .key
        .id();
    store.deny(&id, NOW).expect("written").expect("denied");
    let mut talk = Talk::default();
    tell_next_call_in(Some(&store), &mut talk, 3, None);
    assert!(talk.from_person(3).is_empty());
    assert_eq!(
        store.read(NOW, Caps::none()).expect("reads").told().len(),
        1
    );
}
