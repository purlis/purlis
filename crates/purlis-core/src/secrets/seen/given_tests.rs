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
}

/// Another window process has another key, and does not know all the last one did, while a chat may
/// still repeat it.
#[test]
fn what_the_last_window_knew_is_looked_for_still_once_another_gives_its_own() {
    let (one, two) = (
        "given-by-the-last-Gx9-value",
        "given-by-the-next-Gx10-value",
    );
    let given = Given::default();
    give(&given, 1, &window("window-gx", &[one], &[]).as_a_list(None));

    let next = window("window-gy", &[two], &[]).as_a_list(None);
    assert_eq!(give(&given, 2, &next), [Taken::Whole]);

    assert!(holds(one) && holds(two));
}

#[test]
fn a_window_there_is_no_room_for_beside_the_last_says_that_less_is_looked_for() {
    let value = |at: usize| format!("given-by-window-{at}-Hx11-value");
    let of = |at: usize| window(&format!("window-hx-{at}"), &[&value(at)], &[]);
    let given = Given::of_at_most(3 * of(0).digests());
    let gives = |at: usize| give(&given, 1, &of(at).as_a_list(None));
    for at in 0..3 {
        assert_eq!(gives(at), [Taken::Whole], "window {at}");
    }
    assert!((0..3).all(|at| holds(&value(at))));

    assert_eq!(gives(3), [Taken::WholeWithLess]);
    assert!(holds(&value(3)), "its own are");
}

/// #10619: each window process has a key of its own, and a home outlives many. What one learned before it
/// was given its home's key is under its own alone.
#[test]
fn a_window_digests_what_it_learns_under_its_homes_key_once_it_has_it() {
    if !crate::testrun::has_the_process_to_itself() {
        return;
    }
    let (first, read) = ("learned-before-the-key-Nx1", "learned-after-the-key-Nx2");
    let told = "told-after-the-key-Nx3 in words";
    super::super::remember(first);
    let before = Masks::now().expect("it remembers all it read");
    let key = window("a-home-nx", &[], &[]);

    assert!(learns_under(&key));

    assert!(
        before.is_all_in(&Masks::now().expect("it does")),
        "still given"
    );
    super::super::remember(read);
    let teller = super::super::Teller::default();
    teller.tell(told).expect("it is kept");
    let now = Masks::now().expect("it does");
    let its = window("a-home-nx", &[read], &[told]);
    assert!(its.is_all_in(&now));
    let more = now.without(&before);
    assert!(more.is_all_in(&its), "nothing more is under its own key");
    // The next home's key takes the place of none.
    let next = window("a-home-nx-that-came-next", &[], &[]);
    assert!(!learns_under(&next));
    assert!(its.is_all_in(&Masks::now().expect("it does")));
    assert!(holds(first) && holds(read) && !found_for_a_phone(told).is_empty());
}

/// #10619: a home alone knew it, as its chat read it with no window there.
#[test]
fn what_a_window_takes_from_a_home_is_looked_for_here_and_given_to_the_home_that_comes_next() {
    if !crate::testrun::has_the_process_to_itself() {
        return;
    }
    let told = "given-by-a-home-alone-Kx1 in words";
    let masks = window("a-home-kx", &[], &[told]);
    assert!(found_for_a_phone(told).is_empty());
    let before = generation();

    // No file is open here, so the next start does not know it.
    assert_eq!(take_from_a_home(&masks), FromAHome::KeptForNow);

    assert!(!found_for_a_phone(told).is_empty());
    assert!(!holds(told), "what a chat told is a phone's alone");
    assert_ne!(generation(), before);
    let next = Masks::now().expect("it remembers all it read");
    assert!(masks.is_all_in(&next));
    let given = next.as_a_list(None);
    assert_eq!(give(&Given::default(), 1, &given), [Taken::Whole]);
    // Taken again, as where the home was not told that it was.
    let after = generation();
    assert_eq!(take_from_a_home(&masks), FromAHome::KeptForNow);
    assert_eq!(generation(), after);
}

#[test]
fn a_window_takes_from_a_home_only_what_a_chat_told_and_only_of_so_many_homes() {
    if !crate::testrun::has_the_process_to_itself() {
        return;
    }
    let read = window("a-home-lx", &["read-by-a-home-Lx1-value"], &[]);
    assert_eq!(take_from_a_home(&read), FromAHome::Refused);
    assert!(!holds("read-by-a-home-Lx1-value"));

    let told = |at: usize| format!("told-to-home-{at}-Lx2-value");
    let of = |at: usize| window(&format!("a-home-lx-{at}"), &[], &[&told(at)]);
    for at in 0..KEYS_TAKEN_AT_MOST {
        let kept = take_from_a_home(&of(at));
        assert_eq!(kept, FromAHome::KeptForNow, "home {at}");
    }
    assert_eq!(
        take_from_a_home(&of(KEYS_TAKEN_AT_MOST)),
        FromAHome::Refused
    );
    assert!((0..KEYS_TAKEN_AT_MOST).all(|at| !found_for_a_phone(&told(at)).is_empty()));
    assert!(found_for_a_phone(&told(KEYS_TAKEN_AT_MOST)).is_empty());
}

#[test]
fn the_parts_of_a_list_are_the_masks_they_were_made_of_and_with_one_missing_none() {
    let values = many("given-and-read-whole-Mx1");
    let read: Vec<&str> = values.iter().map(String::as_str).collect();
    let masks = window("window-mx", &read, &[]);
    let parts = masks.as_a_list(None).parts;
    assert!(parts.len() > 1);

    let whole = Part::whole(&parts).expect("they are all here");

    assert!(whole.is_all_in(&masks) && masks.is_all_in(&whole));
    assert!(Part::whole(&parts[1..]).is_none());
    assert!(Part::whole(&parts[..1]).is_none());
    assert!(Part::whole(&[]).is_none());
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
