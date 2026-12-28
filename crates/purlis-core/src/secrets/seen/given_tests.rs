// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! #10619: what a window's masks know is looked for in its home too. Each test plays the window with
//! a key of its own, as another process has, so nothing it knows is found here until it is given.

use super::super::{digest, found_for_a_phone, found_in, generation, holds, pieces_in};
use super::*;

/// A window that read `read` from its vaults, and whose chats told it `told`.
pub(crate) fn window(key: &str, read: &[&str], told: &[&str]) -> Masks {
    let raw = Arc::new(Zeroizing::new(key.as_bytes().to_vec()));
    let keyed = Hmac::<Sha256>::new_from_slice(&raw).expect("a key");
    let mut seen = Seen::default();
    for value in read {
        seen.remember(Some(&keyed), value);
    }
    for (chat, value) in (0..).zip(told) {
        let telling = super::super::Telling::of(&keyed, value);
        let next = seen.told.taking(chat, telling).expect("room");
        seen.told = Arc::new(next.expect("new"));
    }
    Masks::of([(&seen, raw)]).expect("it remembers all it read")
}

/// So many values, and so little alike, that a list of them has several parts.
fn many(mark: &str) -> Vec<String> {
    let mixed = |at: u64, by: u64| (at + 1).wrapping_mul(by).rotate_left(29).wrapping_mul(by);
    (0..600)
        .map(|at| {
            let one = mixed(at, 0x9e37_79b9_7f4a_7c15);
            let two = mixed(at, 0xbf58_476d_1ce4_e5b9);
            format!("{mark}-{one:016x}{two:016x}")
        })
        .collect()
}

fn give(given: &Given, link: u64, list: &List) -> Vec<Taken> {
    let taken = list.parts.iter().map(|part| given.take(link, part));
    taken.collect::<Result<_, _>>().expect("each part is taken")
}

#[test]
fn a_value_the_window_knows_is_found_here_once_given_and_no_more_once_let_go_of() {
    let read = "given-read-by-the-window-Ax1";
    let told = "given-told-by-its-chat-Ax2 in words";
    let list = window("window-ax", &[read], &[told]).as_a_list(None);
    let text = format!("run {read} with {told} now");
    assert!(!holds(&text));
    let before = generation();
    let given = Given::default();

    assert_eq!(give(&given, 1, &list), [Taken::Whole]);

    let whole = 4..4 + read.len();
    assert_eq!(found_in(&text), std::slice::from_ref(&whole));
    assert!(holds(&text));
    assert!(!pieces_in(&read[..10]).is_empty(), "a part of it too");
    let for_a_phone = found_for_a_phone(&text);
    assert_eq!(for_a_phone.len(), 2, "what a chat told is a phone's alone");
    assert_ne!(generation(), before);

    drop(given);
    assert!(!holds(&text));
    assert!(found_for_a_phone(&text).is_empty());
}

#[test]
fn a_list_in_parts_counts_only_once_its_last_part_is_here() {
    let values = many("given-in-parts-Bx3");
    let read: Vec<&str> = values.iter().map(String::as_str).collect();
    let list = window("window-bx", &read, &[]).as_a_list(None);
    assert!(list.parts.len() > 1, "{} part", list.parts.len());
    let given = Given::default();
    let (last, first) = list.parts.split_last().expect("parts");

    for part in first {
        assert_eq!(given.take(1, part), Ok(Taken::MoreToCome));
    }
    assert!(!values.iter().any(|value| holds(value)));

    assert_eq!(given.take(1, last), Ok(Taken::Whole));
    assert!(values.iter().all(|value| holds(value)));
}

#[test]
fn a_list_whose_link_ended_or_that_lacks_a_part_is_thrown_away() {
    let values = many("given-unfinished-Cx4");
    let read: Vec<&str> = values.iter().map(String::as_str).collect();
    let list = window("window-cx", &read, &[]).as_a_list(None);
    let (last, first) = list.parts.split_last().expect("parts");
    let given = Given::default();
    let begin = |link| {
        for part in first {
            assert_eq!(given.take(link, part), Ok(Taken::MoreToCome));
        }
    };

    begin(1);
    given.link_ended(1);
    assert_eq!(given.take(1, last), Err(NotTaken::OutOfTurn));

    begin(2);
    assert_eq!(
        given.take(3, last),
        Err(NotTaken::OutOfTurn),
        "another link's part never finishes it"
    );

    begin(4);
    given.link_ended(2);
    assert!(!values.iter().any(|value| holds(value)));
    assert_eq!(given.take(4, last), Ok(Taken::Whole));
}

#[test]
fn a_list_adds_only_to_the_one_it_was_made_from() {
    let (one, two) = ("given-first-Dx5-value", "given-second-Dx6-value");
    let first = window("window-dx", &[one], &[]);
    let both = window("window-dx", &[one, two], &[]);
    let given = Given::default();
    let list = first.as_a_list(None);
    give(&given, 1, &list);

    let more = both.without(&first);
    assert!(!more.is_empty());
    assert!(both.without(&both).is_empty());
    let astray = more.as_a_list(Some("another list".to_owned()));
    assert_eq!(given.take(1, &astray.parts[0]), Err(NotTaken::NotOnto));
    assert!(!holds(two));

    give(&given, 1, &more.as_a_list(Some(list.name)));
    assert!(holds(one) && holds(two));

    // A window that comes says all it knows, in place of what the last one said.
    give(&given, 2, &window("window-dy", &[two], &[]).as_a_list(None));
    assert!(!holds(one) && holds(two));
}

#[test]
fn an_empty_list_is_a_list() {
    let given = Given::default();
    let nothing = Masks::default().as_a_list(None);
    assert_eq!(give(&given, 1, &nothing), [Taken::Whole]);
}

#[test]
fn nothing_given_is_printed_and_no_error_quotes_it() {
    let key = "window-ex-its-key";
    let value = "given-and-never-printed-Ex7";
    let masks = window(key, &[value], &[]);
    let list = masks.as_a_list(None);
    let given = Given::default();
    give(&given, 1, &list);

    let printed = format!("{masks:?} {list:?} {given:?}");
    let sent = serde_json::to_string(&list.parts[0]).expect("sent");
    let hidden = [BASE64.encode(key), list.parts[0].records.clone()];
    for hidden in &hidden {
        assert!(!hidden.is_empty() && sent.contains(hidden.as_str()));
        assert!(!printed.contains(hidden.as_str()), "{printed}");
    }
    let keyed = Hmac::<Sha256>::new_from_slice(key.as_bytes()).expect("a key");
    let raw = format!("{:?}", digest(&keyed, value.as_bytes()));
    assert!(!printed.contains(raw.trim_matches(['[', ']'])));

    let mut bad = list.parts[0].clone();
    bad.records.push('!');
    let why = given.take(1, &bad).expect_err("it cannot be read");
    assert_eq!(why, NotTaken::NotRead);
    assert!(!format!("{why} {why:?}").contains(hidden[1].as_str()));
}

#[test]
fn a_process_that_could_not_remember_a_value_says_nothing_of_what_it_knows() {
    let key = || Arc::new(Zeroizing::new(vec![1; 32]));
    let mut seen = Seen::default();
    assert!(Masks::of([(&seen, key())]).is_some_and(|masks| masks.is_empty()));
    seen.remember(None, "a value no key could digest");
    assert!(Masks::of([(&seen, key())]).is_none());
}

#[test]
fn what_this_process_remembers_is_what_it_gives() {
    let value = "remembered-here-and-given-Fx8";
    super::super::remember(value);
    let masks = Masks::now().expect("it could remember it");
    assert!(!masks.is_empty());
    assert!(masks.without(&masks).is_empty());
    // Under this process's own key, so another's of the same value has more to give.
    assert!(
        !window("window-fx", &[value], &[])
            .without(&masks)
            .is_empty()
    );
}
