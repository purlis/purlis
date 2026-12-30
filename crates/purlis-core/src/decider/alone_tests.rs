// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A home that learns a value with no window there, and the window that comes next, with no link between
//! them but the calls a link would carry. The window's half is told what it is given, so nothing the
//! home knows is found in this process but through it.

use std::path::Path;
use std::sync::Arc;

use purlis_host::Decider as _;

use super::super::word::{Lines, Said};
use super::super::{ChatFacts, Home, HomeHolds, Telling};
use super::*;
use crate::secrets::seen;
use crate::secrets::seen::given::{Given, window};

const WINDOW: u64 = 1;
const CHAT: u32 = 3;

/// A process whose homes keep their mark in `dir`.
fn a_process(dir: &Path) -> Arc<Lines> {
    let lines = Arc::<Lines>::default();
    lines.mark.is_kept_in(Some(dir.to_path_buf()));
    lines
}

fn is_marked(dir: &Path) -> bool {
    dir.join(FILE).exists()
}

/// The window on `link` takes the project of `home`, and gives it all it masks.
fn comes(home: &Home, link: u64) -> HomeHolds {
    home.held_by(link);
    let chat = ChatFacts {
        chat: CHAT,
        masks_know: true,
        ..ChatFacts::default()
    };
    let every = Telling {
        whole: true,
        chats: vec![chat],
        ..Telling::default()
    };
    let holds = home.keep(link, every).expect("it is there");
    assert_eq!(holds.offer, None, "it gave none of its own");
    let list = Masks::default().as_a_list(None);
    home.takes_masks(link, &list.parts[0]).expect("it takes it");
    let word = Telling {
        word: Some(Said {
            list: list.name,
            ended: holds.lines_ended.expect("it takes masks"),
            last: false,
        }),
        ..Telling::default()
    };
    home.keep(link, word).expect("it is taken")
}

fn says(home: &Home, link: u64, took: Took) -> HomeHolds {
    let telling = Telling {
        took: Some(took),
        ..Telling::default()
    };
    home.keep(link, telling).expect("it is taken")
}

/// What `home` answers the window on `link`, which tells it every chat, as a window does that is not the
/// one that told last.
fn asks(home: &Home, link: u64, telling: Telling) -> HomeHolds {
    let every = Telling {
        whole: true,
        chats: vec![ChatFacts {
            chat: CHAT,
            ..ChatFacts::default()
        }],
        ..telling
    };
    home.keep(link, every).expect("it is there")
}

/// The window on `link` says that it marked `chats` for good.
fn marks(home: &Home, link: u64, chats: &[Chat]) -> HomeHolds {
    let telling = Telling {
        marked: chats.to_vec(),
        ..Telling::default()
    };
    asks(home, link, telling)
}

/// The window on `link` takes what `home` offered as `offer`, into `given`.
fn takes_into(home: &Home, link: u64, offer: &Offer, given: &Given) -> Option<Took> {
    let asks_for = |list: &str, at: usize| home.gives_masks(link, list, at);
    takes(offer, &asks_for, &|masks| {
        for part in &masks.as_a_list(None).parts {
            given.take(link, part).expect("it is taken");
        }
        FromAHome::Kept
    })
}

/// Whether `home` relies on its masks for [`CHAT`].
fn relies(home: &Home) -> bool {
    let facts = home.chat(CHAT).expect("the home has it");
    let facts: ChatFacts = serde_json::from_value(facts).unwrap();
    facts.masks_know
}

fn is_found(value: &str) -> bool {
    !seen::found_for_a_phone(&format!("run {value} now")).is_empty()
}

#[test]
fn what_a_chat_told_with_no_window_there_is_taken_by_the_next_one() {
    let (root, dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let home = Home::of_the_app(root.path(), a_process(dir.path()));
    let values = ["alone-Aa1", "alone-and-longer-than-a-part-is-Aa2"];
    for value in values {
        home.no_window_took_the_value(CHAT, value);
    }
    assert!(is_marked(dir.path()));

    let holds = comes(&home, WINDOW);

    assert_eq!(holds.untaken, [(CHAT, None)]);
    assert_eq!(holds.to_come, holds.untaken);
    let (offer, given) = (holds.offer.expect("there is one"), Given::default());
    assert!(!values.iter().any(|value| is_found(value)));
    let took = takes_into(&home, WINDOW, &offer, &given).expect("it has it all");
    assert!(values.iter().all(|value| is_found(value)));
    assert!(is_marked(dir.path()), "until the window says so");

    let holds = says(&home, WINDOW, took);

    assert_eq!((holds.untaken, holds.offer), (Vec::new(), None));
    assert!(!is_marked(dir.path()));
}

#[test]
fn a_list_no_window_took_is_offered_to_the_next_and_what_is_learned_meanwhile_after_it() {
    let (root, dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let home = Home::of_the_app(root.path(), a_process(dir.path()));
    home.no_window_took_the_value(CHAT, "alone-the-first-Bb1");
    let first = comes(&home, WINDOW).offer.expect("there is one");
    home.let_go_by(WINDOW);
    home.no_window_took_the_value(CHAT, "alone-the-second-Bb2");

    let offer = comes(&home, WINDOW + 1).offer.expect("there is one");
    assert_eq!((&offer.list, offer.parts), (&first.list, first.parts));
    assert_eq!((first.settles().count(), offer.settles().count()), (1, 0));
    let given = Given::default();
    let took = takes_into(&home, WINDOW + 1, &offer, &given).expect("it has it all");
    let holds = says(&home, WINDOW + 1, took);

    assert_eq!(holds.to_come, [(CHAT, None)], "it read the second too");
    assert!(is_marked(dir.path()));
    let next = holds.offer.expect("there is another");
    assert_ne!(next, first);
    let given = Given::default();
    let took = takes_into(&home, WINDOW + 1, &next, &given).expect("it has it all");
    assert!(is_found("alone-the-second-Bb2"));
    assert_eq!(says(&home, WINDOW + 1, took).untaken, []);
    assert!(!is_marked(dir.path()));
}

/// Two windows of this app hold the project: what one of them took, the other does not know.
#[test]
fn a_chat_is_named_to_each_window_until_that_one_took_the_list_itself() {
    let (root, dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let home = Home::of_the_app(root.path(), a_process(dir.path()));
    home.no_window_took_the_value(CHAT, "alone-and-two-windows-Kk1");
    let (one, other) = (WINDOW, WINDOW + 1);
    let offer = comes(&home, one).offer.expect("there is one");
    assert_eq!(comes(&home, other).offer.as_ref(), Some(&offer));

    let took = takes_into(&home, one, &offer, &Given::default()).expect("it has it all");
    let telling = Telling {
        took: Some(took.clone()),
        ..Telling::default()
    };
    let holds = asks(&home, one, telling.clone());

    assert_eq!((holds.untaken, holds.offer), (Vec::new(), None));
    assert!(!is_marked(dir.path()), "a window of this app knows it");
    let holds = asks(&home, other, Telling::default());
    assert_eq!(holds.to_come, [(CHAT, None)]);
    assert_eq!(holds.offer.as_ref(), Some(&offer));
    assert_eq!(
        takes_into(&home, other, &offer, &Given::default()),
        Some(took)
    );
    let holds = asks(&home, other, telling);
    assert_eq!((holds.untaken, holds.offer), (Vec::new(), None));
}

/// A window from before knows of no list, and is there as long as the person leaves it open.
#[test]
fn a_window_that_takes_no_list_keeps_none_from_the_other() {
    let (root, dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let home = Home::of_the_app(root.path(), a_process(dir.path()));
    home.held_by(WINDOW + 1);
    let mut lists = BTreeSet::new();
    for value in ["alone-the-first-Ll1", "alone-the-second-Ll2"] {
        home.no_window_took_the_value(CHAT, value);
        let offer = if lists.is_empty() {
            comes(&home, WINDOW).offer
        } else {
            asks(&home, WINDOW, Telling::default()).offer
        };
        let offer = offer.expect("there is one");
        assert!(is_marked(dir.path()));
        let given = Given::default();
        let took = takes_into(&home, WINDOW, &offer, &given).expect("it has it all");
        assert!(is_found(value));
        assert_eq!(says(&home, WINDOW, took).untaken, []);
        assert!(!is_marked(dir.path()));
        lists.insert(offer.list);
    }
    assert_eq!(lists.len(), 2);

    let holds = asks(&home, WINDOW + 1, Telling::default());
    assert_eq!(holds.to_come, [(CHAT, None)], "it took neither");
    // Nor once the other took both and is gone: they are there for whichever comes.
    home.let_go_by(WINDOW);
    let holds = asks(&home, WINDOW + 1, Telling::default());
    assert_eq!(holds.to_come, [(CHAT, None)]);
    home.let_go_by(WINDOW + 1);
    comes(&home, WINDOW + 2);
    for list in &lists {
        assert!(home.gives_masks(WINDOW + 2, list, 0).is_ok());
    }
}

/// The window on `link` takes each list `home` offers it, from what `holds` offered first on: what the home
/// answered last.
fn takes_every(home: &Home, link: u64, mut holds: HomeHolds, given: &Given) -> HomeHolds {
    while let Some(offer) = &holds.offer {
        let took = takes_into(home, link, offer, given).expect("it has it all");
        holds = says(home, link, took);
    }
    holds
}

/// Both links ended, and the home heard of one again before the other.
#[test]
fn a_list_one_window_took_while_another_was_away_is_offered_to_that_one_as_it_comes_back() {
    let (root, dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let home = Home::of_the_app(root.path(), a_process(dir.path()));
    let (one, other) = (WINDOW, WINDOW + 1);
    comes(&home, one);
    comes(&home, other);
    home.let_go_by(one);
    home.let_go_by(other);
    home.no_window_took_the_value(CHAT, "alone-as-both-were-away-Oo1");
    let (one, other) = (other + 1, other + 2);
    let holds = takes_every(&home, one, comes(&home, one), &Given::default());
    assert_eq!(holds.untaken, []);
    assert!(!is_marked(dir.path()));

    let holds = comes(&home, other);

    assert_eq!(holds.to_come, [(CHAT, None)]);
    assert_eq!(holds.untaken, holds.to_come);
    let holds = takes_every(&home, other, holds, &Given::default());
    assert_eq!(holds.untaken, []);
}

/// The next one has nothing of what the last one took.
#[test]
fn a_window_that_starts_after_the_one_that_took_a_list_quit_is_offered_it_too() {
    let (root, dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let home = Home::of_the_app(root.path(), a_process(dir.path()));
    let value = "alone-and-taken-by-one-that-quit-Oo2";
    home.no_window_took_the_value(CHAT, value);
    let first = Given::default();
    takes_every(&home, WINDOW, comes(&home, WINDOW), &first);
    assert!(is_found(value));
    home.let_go_by(WINDOW);
    drop(first);
    assert!(!is_found(value));

    let holds = comes(&home, WINDOW + 1);

    assert_eq!(holds.to_come, [(CHAT, None)]);
    let next = Given::default();
    let holds = takes_every(&home, WINDOW + 1, holds, &next);
    assert!(is_found(value));
    assert_eq!(holds.untaken, []);
}

/// Text no other part of which is like it, of as many digests as a value may have about.
fn a_long_value(at: usize) -> String {
    let parts: Vec<String> = (0..3000).map(|part| format!("{at:02}-{part:05}")).collect();
    parts.join("/")
}

#[test]
fn the_oldest_list_makes_room_and_its_chats_are_named_for_good_to_each_window_that_comes() {
    let (root, dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let home = Home::of_the_app(root.path(), a_process(dir.path()));
    let (first, second) = (CHAT, CHAT + 1);
    home.no_window_took_the_value(first, "alone-and-the-oldest-Oo3");
    let holds = takes_every(&home, WINDOW, comes(&home, WINDOW), &Given::default());
    assert_eq!(holds.untaken, []);
    home.let_go_by(WINDOW);
    let mut link = WINDOW;
    let mut digests = 0;
    while digests <= DIGESTS_AT_MOST {
        link += 1;
        let holds = comes(&home, link);
        let named: Vec<u32> = holds.to_come.iter().map(|(chat, _)| *chat).collect();
        assert!(named.contains(&first), "{digests} in all");
        home.let_go_by(link);
        let value = a_long_value(usize::try_from(link).unwrap());
        digests += Masks::of_a_told(&value, None)
            .expect("it is made")
            .digests();
        home.no_window_took_the_value(second, &value);
    }

    let holds = comes(&home, link + 1);

    assert_eq!(holds.untaken, [(first, None), (second, None)]);
    assert_eq!(holds.to_come, [(second, None)]);
    assert!(holds.offer.is_some());
    // And stays named, also where all there is was taken.
    let holds = takes_every(&home, link + 1, holds, &Given::default());
    assert_eq!(holds.to_come, []);
    assert!(holds.untaken.contains(&(first, None)));
    home.let_go_by(link + 1);
    assert!(comes(&home, link + 2).untaken.contains(&(first, None)));
}

#[test]
fn an_offer_says_which_chats_read_nothing_else_the_window_does_not_know() {
    let (root, dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let home = Home::of_the_app(root.path(), a_process(dir.path()));
    let (one, other) = ((CHAT, None), (CHAT + 1, None));
    home.no_window_took_the_value(CHAT, "alone-read-by-one-Oo4");
    home.no_window_took_the_value(CHAT + 1, "alone-read-by-the-other-Oo5");
    comes(&home, WINDOW);
    home.no_window_took_the_value(CHAT, "alone-read-by-one-again-Oo6");

    let holds = asks(&home, WINDOW, Telling::default());

    let offer = holds.offer.expect("there is one");
    assert_eq!(offer.chats, [one.clone(), other.clone()]);
    assert_eq!(offer.settles().collect::<Vec<_>>(), [&other]);
    let took = takes_into(&home, WINDOW, &offer, &Given::default()).expect("it has it all");
    let offer = says(&home, WINDOW, took).offer.expect("there is another");
    assert_eq!(offer.settles().collect::<Vec<_>>(), [&one]);
}

/// It is this window's own to act on.
#[test]
fn a_home_is_not_told_that_a_window_keeps_a_list_for_now_alone() {
    let (root, dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let home = Home::of_the_app(root.path(), a_process(dir.path()));
    home.no_window_took_the_value(CHAT, "alone-and-kept-for-now-Oo7");
    let offer = comes(&home, WINDOW).offer.expect("there is one");
    let asks_for = |list: &str, at: usize| home.gives_masks(WINDOW, list, at);

    let took = takes(&offer, &asks_for, &|_| FromAHome::KeptForNow).expect("it said so");

    assert!(took.for_now && !took.refused);
    let sent = serde_json::to_value(&took).unwrap();
    assert_eq!(sent, serde_json::json!({ "list": offer.list }));
}

#[test]
fn a_key_that_was_not_given_is_one_to_ask_for_again() {
    assert!(!takes_the_key(&|_, _| Err("it did not answer".to_owned())));
}

#[test]
fn a_window_that_refuses_a_list_marks_its_chats_and_the_mark_on_the_disk_goes() {
    let (root, dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let home = Home::of_the_app(root.path(), a_process(dir.path()));
    home.no_window_took_the_value(CHAT, "alone-and-refused-Cc1");
    let offer = comes(&home, WINDOW).offer.expect("there is one");
    let asks_for = |list: &str, at: usize| home.gives_masks(WINDOW, list, at);

    let took = takes(&offer, &asks_for, &|_| FromAHome::Refused).expect("it said so");

    assert!(took.refused);
    let holds = says(&home, WINDOW, took);
    assert_eq!(holds.untaken, [(CHAT, None)]);
    assert_eq!((holds.to_come, holds.offer), (Vec::new(), None));
    assert!(is_marked(dir.path()));
    assert_eq!(holds.to_mark, [(CHAT, None)]);

    let holds = marks(&home, WINDOW, &holds.to_mark);

    assert!(!is_marked(dir.path()));
    assert_eq!(holds.to_mark, []);
    assert_eq!(holds.untaken, [(CHAT, None)], "named to each that comes");
}

/// A home offers so many digests at most, in so many parts.
#[test]
fn a_list_said_to_have_more_parts_than_a_home_has_is_refused_with_none_asked_for() {
    let list = Masks::default().as_a_list(None);
    let asked = std::cell::Cell::new(0);
    let asks_for = |_: &str, _: usize| {
        asked.set(asked.get() + 1);
        Ok(list.parts[0].clone())
    };
    let offer = Offer {
        list: list.name.clone(),
        parts: 1000,
        chats: Vec::new(),
        not_yet: Vec::new(),
    };

    let took = takes(&offer, &asks_for, &|_| panic!("it is no list"));

    assert!(took.is_some_and(|took| took.refused));
    assert_eq!(asked.get(), 0);
}

#[test]
fn a_list_not_all_there_or_not_kept_yet_is_taken_again_later() {
    let (root, dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let home = Home::of_the_app(root.path(), a_process(dir.path()));
    home.no_window_took_the_value(CHAT, "alone-and-taken-later-Dd1");
    let offer = comes(&home, WINDOW).offer.expect("there is one");
    let asks_for = |list: &str, at: usize| home.gives_masks(WINDOW, list, at);
    let lost = |_: &str, _: usize| Err("its link ended".to_owned());

    assert_eq!(takes(&offer, &lost, &|_| panic!("it has none")), None);
    assert_eq!(takes(&offer, &asks_for, &|_| FromAHome::NotWritten), None);

    let again = home.keep(WINDOW, Telling::default()).expect("it is there");
    assert_eq!(again.offer, Some(offer));
    assert!(is_marked(dir.path()));
}

#[test]
fn a_link_that_gave_the_home_no_masks_or_has_let_go_is_given_none() {
    let (root, dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let home = Home::of_the_app(root.path(), a_process(dir.path()));
    home.no_window_took_the_value(CHAT, "alone-and-asked-for-by-another-Ee1");
    let offer = comes(&home, WINDOW).offer.expect("there is one");
    assert!(home.gives_masks(WINDOW, &offer.list, 0).is_ok());
    assert!(home.gives_masks(WINDOW, &offer.list, offer.parts).is_err());
    assert!(home.gives_masks(WINDOW, "another list", 0).is_err());

    home.held_by(WINDOW + 1);
    assert!(home.gives_masks(WINDOW + 1, &offer.list, 0).is_err());
    home.let_go_by(WINDOW);
    assert!(home.gives_masks(WINDOW, &offer.list, 0).is_err());
}

#[test]
fn a_host_that_ended_first_leaves_the_next_to_rely_on_nothing_whoever_comes() {
    let (root, dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let home = Home::of_the_app(root.path(), a_process(dir.path()));
    let holds = comes(&home, WINDOW);
    assert!(relies(&home) && !holds.one_is_gone);
    home.no_window_took_the_value(CHAT, "alone-as-the-host-ended-Ff1");
    drop(home);

    let next = a_process(dir.path());
    let home = Home::of_the_app(root.path(), Arc::clone(&next));

    assert!(comes(&home, WINDOW).one_is_gone);
    assert!(!relies(&home));
    // Nor is the mark done with as another value is taken.
    home.no_window_took_the_value(CHAT, "alone-in-the-next-host-Ff2");
    let offer = home.keep(WINDOW, Telling::default()).unwrap().offer;
    let took = takes_into(&home, WINDOW, &offer.unwrap(), &Given::default());
    says(&home, WINDOW, took.expect("it has it all"));
    assert!(is_marked(dir.path()));
    let other = tempfile::tempdir().unwrap();
    let others = Home::of_the_app(other.path(), next);
    comes(&others, WINDOW);
    assert!(!relies(&others), "nor in another project");
}

/// The next chat may have that number, and is not the one that read it.
#[test]
fn a_chat_known_by_its_number_alone_that_closes_is_marked_by_no_window_and_the_mark_stays() {
    let (root, dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let home = Home::of_the_app(root.path(), a_process(dir.path()));
    home.no_window_took_the_value(CHAT, "");
    assert_eq!(comes(&home, WINDOW).to_mark, [(CHAT, None)]);

    home.closed(CHAT);

    let holds = marks(&home, WINDOW, &[(CHAT, None)]);
    assert_eq!((holds.to_mark, holds.untaken), (Vec::new(), Vec::new()));
    assert!(is_marked(dir.path()));
}

/// Its values went with it, though its process goes on.
#[test]
fn a_home_let_go_of_with_a_value_no_window_took_leaves_the_next_to_rely_on_nothing() {
    let (root, dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let lines = a_process(dir.path());
    let home = Home::of_the_app(root.path(), Arc::clone(&lines));
    home.no_window_took_the_value(CHAT, "alone-as-the-project-closed-Gg1");
    drop(home);

    let home = Home::of_the_app(root.path(), lines);

    assert!(comes(&home, WINDOW).one_is_gone);
    assert!(!relies(&home));
}

#[test]
fn a_home_that_cannot_make_the_mark_relies_on_nothing() {
    let (root, dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let no_folder = dir.path().join("a-file");
    std::fs::write(&no_folder, "").unwrap();
    let lines = Arc::<Lines>::default();
    lines.mark.is_kept_in(Some(no_folder.join("in-it")));
    let nowhere = Arc::<Lines>::default();
    nowhere.mark.is_kept_in(None);
    for lines in [lines, nowhere] {
        let home = Home::of_the_app(root.path(), lines);
        home.no_window_took_the_value(CHAT, "alone-with-no-mark-Hh1");
        comes(&home, WINDOW);
        assert!(!relies(&home));
    }
}

/// The disk may take its time over the mark of one chat's value, while the window asks of every other.
#[test]
fn a_window_is_answered_while_the_mark_is_on_its_way_to_the_disk() {
    let (root, dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let home = Arc::new(Home::of_the_app(root.path(), a_process(dir.path())));
    comes(&home, WINDOW);
    let (makes, making) = std::sync::mpsc::channel();
    let (goes_on, may_go_on) = std::sync::mpsc::channel::<()>();
    let reading = std::thread::spawn({
        let home = Arc::clone(&home);
        move || {
            seen::AS_A_MARK_IS_MADE.set(Some(Box::new(move || {
                makes.send(()).ok();
                may_go_on.recv().ok();
            })));
            home.no_window_took_the_value(CHAT, "alone-on-a-slow-disk-Mm1");
        }
    });
    making.recv().expect("it makes the mark");

    let (answers, answered) = std::sync::mpsc::channel();
    std::thread::spawn({
        let home = Arc::clone(&home);
        move || {
            home.keep(WINDOW, Telling::default()).expect("it is there");
            answers.send(relies(&home)).ok();
        }
    });

    let answered = answered.recv_timeout(std::time::Duration::from_secs(10));
    goes_on.send(()).unwrap();
    reading.join().unwrap();
    assert!(answered.is_ok());
}

/// A home outlives many windows, each a process with a key of its own.
#[test]
fn a_home_relies_on_its_masks_however_many_windows_came_and_went() {
    let (root, dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let home = Home::of_the_app(root.path(), a_process(dir.path()));
    let value = |at: u64| format!("read-by-window-{at}-Nn1");
    for at in 0..30 {
        home.held_by(at);
        let holds = asks(&home, at, Telling::default());
        let its = window(&format!("window-nn-{at}"), &[&value(at)], &[]).as_a_list(None);
        home.takes_masks(at, &its.parts[0]).expect("it takes it");
        let telling = Telling {
            chats: vec![ChatFacts {
                chat: CHAT,
                masks_know: true,
                ..ChatFacts::default()
            }],
            word: Some(Said {
                list: its.name,
                ended: holds.lines_ended.expect("it takes masks"),
                last: false,
            }),
            ..Telling::default()
        };
        home.keep(at, telling).expect("it is taken");
        assert!(relies(&home), "window {at}");
        home.let_go_by(at);
    }
    assert!((0..30).all(|at| is_found(&value(at))));
}

/// It digests what it learns under that key, so the next one's masks are made under it too.
#[test]
fn a_home_gives_its_own_key_to_a_window_that_gave_its_masks_and_to_no_other() {
    let (root, dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let home = Home::of_the_app(root.path(), a_process(dir.path()));
    home.held_by(WINDOW);
    assert!(home.gives_masks(WINDOW, THE_KEY, 0).is_err());
    comes(&home, WINDOW);

    let part = home.gives_masks(WINDOW, THE_KEY, 0).expect("it is given");

    assert_eq!(part.digests(), 0);
    let sent = serde_json::to_value(&part).unwrap();
    let key = sent["keys"][0].as_str().expect("it has one");
    assert!(!format!("{part:?}").contains(key));
    assert!(home.gives_masks(WINDOW, THE_KEY, 1).is_err());
    home.held_by(WINDOW + 1);
    assert!(home.gives_masks(WINDOW + 1, THE_KEY, 0).is_err());
    home.let_go_by(WINDOW);
    assert!(home.gives_masks(WINDOW, THE_KEY, 0).is_err());
}

#[test]
fn what_a_window_says_it_marked_counts_from_one_that_gave_its_masks_and_of_its_chats_alone() {
    let (root, dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let home = Home::of_the_app(root.path(), a_process(dir.path()));
    home.no_window_took_the_value(CHAT, "");
    comes(&home, WINDOW);
    home.held_by(WINDOW + 1);

    let holds = marks(&home, WINDOW + 1, &[(CHAT, None)]);
    assert_eq!(holds.to_mark, [], "it is not asked to");
    assert!(is_marked(dir.path()));
    marks(
        &home,
        WINDOW,
        &[(CHAT + 1, None), (CHAT, Some("another".to_owned()))],
    );
    assert!(is_marked(dir.path()));

    marks(&home, WINDOW, &[(CHAT, None)]);
    assert!(!is_marked(dir.path()));
    // And reads another, which the next is asked to mark it for again.
    home.no_window_took_the_value(CHAT, "");
    assert!(is_marked(dir.path()));
    assert_eq!(
        asks(&home, WINDOW, Telling::default()).to_mark,
        [(CHAT, None)]
    );
}

#[test]
fn a_value_that_may_not_be_told_has_its_chat_marked_by_a_window_and_its_mark_goes() {
    let (root, dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let home = Home::of_the_app(root.path(), a_process(dir.path()));

    home.no_window_took_the_value(CHAT, "");

    let holds = comes(&home, WINDOW);
    assert_eq!(holds.untaken, [(CHAT, None)]);
    assert_eq!((holds.to_come, holds.offer), (Vec::new(), None));
    assert!(is_marked(dir.path()));
    marks(&home, WINDOW, &holds.to_mark);
    assert!(!is_marked(dir.path()));
    drop(home);

    // So the next host has every other chat as it was, in this project and in each other.
    let home = Home::of_the_app(root.path(), a_process(dir.path()));
    assert!(!comes(&home, WINDOW).one_is_gone);
    assert!(relies(&home));
}

#[test]
fn more_than_a_home_keeps_for_a_window_is_given_to_none() {
    let mut alone = Alone::default();
    let read = window("a-home-alone", &["alone-and-past-the-most-Ii1"], &[]);
    alone.learns((1, None), Some(read));
    // One more than there is room for, whatever makes room.
    let many: Vec<String> = (0..=DIGESTS_AT_MOST)
        .map(|at| format!("v{at:07}"))
        .collect();
    let many: Vec<&str> = many.iter().map(String::as_str).collect();
    alone.learns((2, None), Some(window("a-home-alone", &many, &[])));

    assert_eq!(alone.to_come(WINDOW), BTreeSet::from([(1, None)]));
    assert_eq!(*alone.never(), BTreeSet::from([(2, None)]));
    assert_eq!(alone.marks(), 2);
}

#[test]
fn nothing_of_what_a_home_knows_alone_is_printed() {
    let read = window("a-home-alone", &["alone-and-never-printed-Jj1"], &[]);
    let mut alone = Alone::default();
    alone.learns((CHAT, None), Some(read));
    let offer = alone.offers(WINDOW).expect("there is one");
    let part = alone.part(&offer.list, 0).expect("it has one");
    let sent = serde_json::to_value(&part).unwrap();
    let telling = HomeHolds {
        offer: Some(offer),
        ..HomeHolds::default()
    };
    let printed = format!("{telling:?} {part:?}");
    for secret in [&sent["keys"][0], &sent["records"]] {
        let secret = secret.as_str().expect("it is text");
        assert!(!printed.contains(secret));
        assert!(!serde_json::to_string(&telling).unwrap().contains(secret));
    }
}
