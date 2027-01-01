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
fn a_telling_that_failed_is_made_again_ever_later_and_a_minute_after_at_most() {
    let waits: Vec<Option<u64>> = (0..=8)
        .map(|failed| told_again_after(failed).map(|wait| wait.as_secs()))
        .collect();
    let after = [1, 2, 4, 8, 16, 32, 60, 60].map(Some);
    assert_eq!(waits[0], None);
    assert_eq!(waits[1..], after);
    assert_eq!(told_again_after(u32::MAX), Some(AGAIN_WITHIN));
}

#[test]
fn a_stop_that_cannot_be_told_is_tried_again_after_a_growing_time_a_minute_at_most() {
    let seconds = |wait: Option<Duration>| wait.map(|wait| wait.as_secs());
    let asks = Some(Duration::from_secs(2));
    let waits: Vec<Option<u64>> = (0..=9)
        .map(|failed| seconds(told_next_in(failed, None, asks, None)))
        .collect();
    assert_eq!(
        waits,
        [2, 1, 2, 4, 8, 16, 32, 60, 60, 60].map(Some).to_vec()
    );
    // With no stop to ask of, as long.
    assert_eq!(told_next_in(0, None, None, None), None);
    assert_eq!(seconds(told_next_in(5, None, None, None)), Some(16));
    assert_eq!(seconds(told_next_in(6, None, None, None)), Some(32));
    let again = Some(SAID_AGAIN_EVERY);
    assert_eq!(told_next_in(0, again, None, None), again);
    assert_eq!(seconds(told_next_in(6, again, None, None)), Some(32));
}

#[test]
fn a_new_press_or_a_new_home_is_tried_again_soon_however_long_the_last_tellings_failed() {
    let told = HomeTold::default();
    let failed = || {
        (0..8).for_each(|_| told.went(false));
        assert_eq!(told.state().failed, 8);
    };
    failed();
    told.pressed();
    assert_eq!(told.state().failed, 0);
    failed();
    told.tell_through(
        Arc::new(|_, _| Err("it is starting".to_owned())),
        has_no_list(),
    );
    assert_eq!(told.state().failed, 0);
    // A change of the chats alone is told as before, and what fails after is still counted.
    failed();
    told.changed();
    assert_eq!(told.state().failed, 8);
    told.went(true);
    assert_eq!(told.state().failed, 0);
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

/// A project the window holds, with one chat a person started, attended.
#[cfg(unix)]
fn a_held_chat() -> (
    tempfile::TempDir,
    crate::planes::Planes,
    Arc<crate::planes::Held>,
    u32,
) {
    let (dir, planes, held) = crate::planes::fixtures::a_project();
    let chat = purlis_core::reopen::Chat {
        program: "/bin/sh".to_owned(),
        args: vec!["-c".to_owned(), "sleep 5".to_owned()],
        name: "sh".to_owned(),
        ..Default::default()
    };
    let size = purlis_core::engine::Size {
        columns: 80,
        rows: 24,
    };
    let session = held.chats().start(&chat, size).expect("it runs");
    let fact = held.chats().attendance_of(session).expect("its fact");
    assert!(!fact.unattended(), "a person started it");
    (dir, planes, held, session)
}

/// A home asked for a list it does not have.
#[cfg(unix)]
fn has_no_list() -> AsksFor {
    Arc::new(|_, _| Err("it has no such list".to_owned()))
}

/// Tells `held`'s home, which answers that the chats in `unattended` are.
#[cfg(unix)]
fn told_that(held: &Held, unattended: Vec<(u32, Option<String>)>) {
    let home = HomeTold::default();
    let tell: Teller = Arc::new(move |_, _| {
        Ok(HomeHolds {
            unattended: unattended.clone(),
            ..HomeHolds::default()
        })
    });
    home.tell_through(tell, has_no_list());
    let told = home.tell(held, &mut Said::default(), &mut Unknown::default());
    assert!(told, "the home was told");
}

/// What the home was sent, in order: a part of the masks, or of a telling whether it had facts, the
/// `masks_know` of its one chat, and whether it had a word.
#[cfg(unix)]
#[derive(Debug, Clone, PartialEq, Eq)]
enum Sent {
    Part,
    Told { knows: Option<bool>, word: bool },
}

/// A home that takes masks and began at `since`, and what it was sent. It names `untaken`.
#[cfg(unix)]
fn a_home_that_takes_masks(
    since: u64,
    untaken: Vec<(u32, Option<String>)>,
) -> (HomeTold, Arc<Mutex<Vec<Sent>>>) {
    let sent: Arc<Mutex<Vec<Sent>>> = Arc::default();
    let home = HomeTold::default();
    let tell: Teller = Arc::new({
        let sent = Arc::clone(&sent);
        move |telling, part| {
            sent.lock().unwrap().push(match part {
                Some(_) => Sent::Part,
                None => Sent::Told {
                    knows: telling.chats.first().map(|one| one.masks_know),
                    word: telling.word.is_some(),
                },
            });
            Ok(HomeHolds {
                lines_ended: Some(0),
                since: Some(since),
                untaken: untaken.clone(),
                ..HomeHolds::default()
            })
        }
    });
    home.tell_through(tell, has_no_list());
    (home, sent)
}

/// A home that took `named`'s value with no window there, and what it was last told of the one chat: it
/// offers the list of it, whose every part it gives where `gives`, until it is told that it was taken.
#[cfg(unix)]
fn a_home_that_offers(
    named: Named,
    gives: Arc<std::sync::atomic::AtomicBool>,
) -> (HomeTold, Arc<Mutex<Option<bool>>>) {
    use purlis_core::decider::alone::Offer;
    let list = Masks::default().as_a_list(None);
    let last: Arc<Mutex<Option<bool>>> = Arc::default();
    let home = HomeTold::default();
    let tell: Teller = Arc::new({
        let (last, name) = (Arc::clone(&last), list.name.clone());
        let taken = std::sync::atomic::AtomicBool::new(false);
        move |telling, _| {
            use std::sync::atomic::Ordering::SeqCst;
            if let Some(one) = telling.chats.first() {
                *last.lock().unwrap() = Some(one.masks_know);
            }
            if let Some(took) = &telling.took {
                assert_eq!((&took.list, took.refused), (&name, false));
                taken.store(true, SeqCst);
            }
            let to_come: Vec<Named> = (!taken.load(SeqCst))
                .then(|| named.clone())
                .into_iter()
                .collect();
            let offer = (!to_come.is_empty() && telling.word.is_some()).then(|| Offer {
                list: name.clone(),
                parts: 1,
                chats: to_come.clone(),
            });
            Ok(HomeHolds {
                lines_ended: Some(0),
                since: Some(0),
                untaken: to_come.clone(),
                to_come,
                offer,
                ..HomeHolds::default()
            })
        }
    });
    let asks_for: AsksFor = Arc::new(move |name, at| {
        if name == alone::THE_KEY {
            return Err("it is a home that gives none".to_owned());
        }
        assert_eq!(name, list.name);
        if !gives.load(std::sync::atomic::Ordering::SeqCst) {
            return Err("its link ended".to_owned());
        }
        Ok(list.parts[at].clone())
    });
    home.tell_through(tell, asks_for);
    (home, last)
}

/// #10619: a chat that read a value with no window there.
#[cfg(unix)]
#[test]
fn a_chat_is_kept_from_a_phone_until_this_window_took_what_the_home_knows_alone_and_no_longer() {
    if !purlis_core::testrun::has_the_process_to_itself() {
        return;
    }
    use std::sync::atomic::{AtomicBool, Ordering};
    let (_dir, _planes, held, session) = a_held_chat();
    let id = held.chats().id_of(session).expect("it has an id");
    let gives = Arc::new(AtomicBool::new(false));
    let (home, last) = a_home_that_offers((session, Some(id.clone())), Arc::clone(&gives));
    let (mut said, mut unknown) = (Said::default(), Unknown::default());

    assert!(home.tell(&held, &mut said, &mut unknown));

    assert_eq!(*last.lock().unwrap(), Some(false));
    assert!(held.chats().may_repeat_one_not_masked(session));

    gives.store(true, Ordering::SeqCst);
    // As the thread that tells it does, every few seconds: past the first wait for one it was not given.
    std::thread::sleep(Duration::from_millis(1100));
    for _ in 0..2 {
        assert!(home.tell(&held, &mut said, &mut unknown));
    }

    assert_eq!(*last.lock().unwrap(), Some(true));
    assert!(!held.chats().may_repeat_one_not_masked(session));
    assert!(!seen::is_marked(&id), "nothing of it outlives a restart");
    held.chats().end_all();
}

/// #10619: what the last home had still to give is known to nobody.
#[cfg(unix)]
#[test]
fn a_chat_whose_home_went_before_this_window_took_what_it_read_is_kept_from_a_phone_for_good() {
    let (_dir, _planes, held, session) = a_held_chat();
    let id = held.chats().id_of(session).expect("it has an id");
    let (home, _) = a_home_that_offers((session, Some(id.clone())), Arc::default());
    let mut unknown = Unknown::default();
    assert!(home.tell(&held, &mut Said::default(), &mut unknown));
    assert!(!seen::is_marked(&id));

    let (next, sent) = a_home_that_takes_masks(1, Vec::new());
    assert!(next.tell(&held, &mut Said::default(), &mut unknown));

    assert!(seen::is_marked(&id));
    assert!(held.chats().may_repeat_one_not_masked(session));
    let is_known = |one: &Sent| matches!(one, Sent::Told { knows, .. } if *knows == Some(true));
    assert!(!sent.lock().unwrap().iter().any(is_known));
    held.chats().end_all();
}

#[cfg(unix)]
#[test]
fn every_chat_is_kept_from_a_phone_until_the_home_was_heard() {
    if !purlis_core::testrun::has_the_process_to_itself() {
        return;
    }
    let (_dir, _planes, held, session) = a_held_chat();
    held.chats().awaits_its_home();
    assert!(held.chats().may_repeat_one_not_masked(session));

    let (home, _) = a_home_that_takes_masks(0, Vec::new());
    assert!(home.tell(&held, &mut Said::default(), &mut Unknown::default()));
    assert!(!held.chats().may_repeat_one_not_masked(session));

    // Nor where the host is none that answers.
    held.chats().awaits_its_home();
    home.is_none();
    assert!(home.tell(&held, &mut Said::default(), &mut Unknown::default()));
    assert!(!held.chats().may_repeat_one_not_masked(session));
    held.chats().end_all();
}

/// #10619: a report that was kept is judged by its chat too, once it is known what that one may repeat.
#[cfg(unix)]
#[test]
fn a_kept_report_handed_over_before_the_home_was_heard_keeps_a_chat_from_a_phone_only_where_its_is()
{
    use purlis_core::handback::Whose;
    if !purlis_core::testrun::has_the_process_to_itself() {
        return;
    }
    let (_dir, _planes, held, session) = a_held_chat();
    let chats = held.chats();
    let id = chats.id_of(session).expect("it has an id");
    let reader = (session + 1, "01J9CHAT000000000000000001");
    let read = |whose: &Whose| {
        chats.awaits_its_home();
        chats.is_handed_a_kept_report(whose, reader.0, Some(reader.1));
    };
    let of = Whose::Chat(id.clone());
    let to_come = BTreeSet::from([(session, Some(id.clone()))]);

    for whose in [&of, &Whose::NotKnown] {
        read(whose);
        chats.home_is_heard(to_come.clone());
        assert!(chats.may_repeat_one_not_masked(reader.0), "{whose:?}");
        chats.home_is_heard(BTreeSet::new());
        assert!(!chats.may_repeat_one_not_masked(reader.0), "{whose:?}");
        assert!(!seen::is_marked(reader.1), "{whose:?}");
    }

    read(&of);
    chats.handed_one_not_masked(session, Some(&id));
    chats.home_is_heard(BTreeSet::new());
    assert!(seen::is_marked(reader.1));
    chats.end_all();
}

/// #10619: a home that does not answer leaves no chat waiting for good.
#[cfg(unix)]
#[test]
fn words_that_waited_too_long_for_the_home_keep_their_reader_from_a_phone_for_good() {
    if !purlis_core::testrun::has_the_process_to_itself() {
        return;
    }
    let (_dir, _planes, held, session) = a_held_chat();
    let chats = held.chats();
    let (reader, id) = (session + 1, "01J9CHAT000000000000000001");
    chats.awaits_its_home();
    chats.hands_words_to(session, reader, Some(id));
    chats.ends_waits_of(crate::chats::JUDGED_WITHIN);
    assert!(!seen::is_marked(id), "it waits on");

    chats.ends_waits_of(std::time::Duration::ZERO);

    assert!(seen::is_marked(id));
    chats.end_all();
}

/// #10619: a home that answers after the wait ended, that the chat the words are of may repeat nothing,
/// takes no mark away.
#[cfg(unix)]
#[test]
fn a_home_that_answers_after_the_wait_ended_leaves_the_reader_marked() {
    if !purlis_core::testrun::has_the_process_to_itself() {
        return;
    }
    let (_dir, _planes, held, session) = a_held_chat();
    let chats = held.chats();
    let (reader, id) = (session + 1, "01J9CHAT000000000000000001");
    chats.awaits_its_home();
    chats.hands_words_to(session, reader, Some(id));
    chats.ends_waits_of(Duration::ZERO);

    chats.home_is_heard(BTreeSet::new());

    assert!(seen::is_marked(id));
    assert!(chats.may_repeat_one_not_masked(reader));
    assert!(
        !chats.may_repeat_one_not_masked(session),
        "it is a chat as any other"
    );
    chats.end_all();
}

/// #10619: the wait ends by itself, with a home that has gone and nothing that changes.
#[test]
fn a_wait_for_the_home_ends_though_nothing_changes() {
    let (short, long) = (Duration::from_secs(3), Duration::from_secs(600));

    assert_eq!(told_next_in(0, None, None, Some(long)), Some(long));
    assert_eq!(told_next_in(0, Some(long), None, Some(short)), Some(short));
    assert_eq!(
        told_next_in(1, None, None, Some(long)),
        Some(Duration::from_secs(1))
    );
    assert_eq!(told_next_in(0, None, None, None), None);
}

/// #10619: a chat given its brief has its id only as it starts.
#[cfg(unix)]
#[test]
fn a_chat_that_waits_by_its_number_waits_by_the_id_it_gets_too() {
    if !purlis_core::testrun::has_the_process_to_itself() {
        return;
    }
    let (_dir, _planes, held, session) = a_held_chat();
    let chats = held.chats();
    let (reader, id) = (session + 1, "01J9CHAT000000000000000001");
    assert_eq!(chats.waits_end_in(Duration::from_secs(600)), None);
    chats.awaits_its_home();
    chats.hands_words_to(session, reader, None);
    let left = chats.waits_end_in(Duration::from_secs(600));
    assert!(left.is_some_and(|left| left > Duration::from_secs(500)));

    chats.is_known_by(reader, id);
    assert!(!seen::is_marked(id), "it waits on");
    chats.ends_waits_of(Duration::ZERO);

    assert!(seen::is_marked(id));
    assert_eq!(chats.waits_end_in(Duration::from_secs(600)), None);
    chats.end_all();
}

/// #10619: an answer read before the host named the chat says nothing of it.
#[cfg(unix)]
#[test]
fn a_chat_its_host_names_is_kept_from_a_phone_until_the_home_was_asked_since() {
    if !purlis_core::testrun::has_the_process_to_itself() {
        return;
    }
    let (_dir, _planes, held, session) = a_held_chat();
    let chats = held.chats();
    chats.home_is_heard(BTreeSet::new());

    chats.asks_its_home();
    chats.is_named_by_its_host(session);
    assert!(chats.may_repeat_one_not_masked(session));
    chats.home_is_heard(BTreeSet::new());
    assert!(chats.may_repeat_one_not_masked(session), "asked before it");

    chats.asks_its_home();
    chats.home_is_heard(BTreeSet::new());
    // Its value was only answered late, or was taken since: an ordinary chat again.
    assert!(!chats.may_repeat_one_not_masked(session));
    let id = chats.id_of(session).expect("it has an id");
    assert!(!seen::is_marked(&id));
    chats.end_all();
}

/// #10619: an ask given whole is given again as its chat is marked, and only then.
#[cfg(unix)]
#[test]
fn each_change_of_what_a_phone_may_read_is_told_once() {
    if !purlis_core::testrun::has_the_process_to_itself() {
        return;
    }
    let (_dir, _planes, held, session) = a_held_chat();
    // One of its own: the project's own open has set what it tells.
    let chats = crate::chats::Chats::default();
    let told = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    chats.tells_what_is_read_to(Box::new({
        let told = Arc::clone(&told);
        move || {
            told.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
    }));
    let times = || told.swap(0, std::sync::atomic::Ordering::SeqCst);
    let one = (session, Some("01J9CHAT000000000000000009".to_owned()));

    chats.home_is_heard(BTreeSet::from([one.clone()]));
    assert_eq!(times(), 1);
    chats.home_is_heard(BTreeSet::from([one.clone()]));
    assert_eq!(times(), 0, "the same again");
    chats.home_is_heard(BTreeSet::new());
    assert_eq!(times(), 1);

    chats.is_named_by_its_host(session);
    chats.is_named_by_its_host(session);
    assert_eq!(times(), 1);

    chats.handed_one_not_masked(one.0, one.1.as_deref());
    assert_eq!(times(), 1);
    chats.handed_one_not_masked(one.0, one.1.as_deref());
    assert_eq!(times(), 0, "marked already");
    held.chats().end_all();
}

/// #10619: they are judged once it is known what the chat they are of may repeat.
#[cfg(unix)]
#[test]
fn words_given_before_the_home_was_heard_keep_a_chat_from_a_phone_only_where_theirs_is() {
    if !purlis_core::testrun::has_the_process_to_itself() {
        return;
    }
    let (_dir, _planes, held, session) = a_held_chat();
    let chats = held.chats();
    let id = chats.id_of(session).expect("it has an id");
    let of = |number: u32| {
        (
            session + number,
            format!("01J9CHAT00000000000000000{number}"),
        )
    };
    let (first, second) = (of(1), of(2));
    let to_come = BTreeSet::from([(session, Some(id.clone()))]);

    // The first is given words of the chat, and the second of the first's.
    chats.awaits_its_home();
    chats.hands_words_to(session, first.0, Some(&first.1));
    chats.hands_words_to(first.0, second.0, Some(&second.1));
    chats.home_is_heard(to_come);
    for one in [session, first.0, second.0] {
        assert!(chats.may_repeat_one_not_masked(one), "chat {one}");
    }
    chats.home_is_heard(BTreeSet::new());
    for one in [session, first.0, second.0] {
        assert!(!chats.may_repeat_one_not_masked(one), "chat {one}");
    }
    assert!(!seen::is_marked(&first.1) && !seen::is_marked(&second.1));

    chats.awaits_its_home();
    chats.hands_words_to(session, first.0, Some(&first.1));
    chats.hands_words_to(first.0, second.0, Some(&second.1));
    chats.handed_one_not_masked(session, Some(&id));
    chats.home_is_heard(BTreeSet::new());
    assert!(seen::is_marked(&first.1) && seen::is_marked(&second.1));
    chats.end_all();
}

/// #10619: a host ended before a window took what it knew alone, and does not know which chat read it.
#[cfg(unix)]
#[test]
fn where_the_home_says_that_one_is_gone_every_chat_there_is_is_kept_from_a_phone() {
    if !purlis_core::testrun::has_the_process_to_itself() {
        return;
    }
    let (_dir, _planes, held, session) = a_held_chat();
    let id = held.chats().id_of(session).expect("it has an id");
    let holds = HomeHolds {
        lines_ended: Some(0),
        since: Some(7),
        one_is_gone: true,
        ..HomeHolds::default()
    };
    let mut unknown = Unknown::default();

    hears(&held, 1, &holds, &mut unknown);

    assert!(seen::is_marked(&id));
    assert!(held.chats().may_repeat_one_not_masked(session));
    // Said once of each home: a chat that begins after is not one of them.
    let after = "01J9CHAT000000000000000AFT";
    seen::began_here(after);
    hears(&held, 1, &holds, &mut unknown);
    assert!(!seen::is_marked(after));
    // Once more of the same home, each chat there by now is one of them.
    let holds = HomeHolds {
        not_known: Some(NotKnown { gone: 2, lost: 0 }),
        ..holds
    };
    hears(&held, 1, &holds, &mut unknown);
    assert!(seen::is_marked(after));
    held.chats().end_all();
}

/// A home as [`HomeTold::follows`] has it, with no thread that tells it.
#[cfg(unix)]
fn a_followed_home(held: &Arc<Held>) -> HomeTold {
    let home = HomeTold::default();
    home.state().held = Arc::downgrade(held);
    home
}

/// `home` is, from now on, one that began at `since` and names each chat of `to_come` as one that read a
/// value this window has still to take.
#[cfg(unix)]
fn comes_a_home(home: &HomeTold, since: u64, to_come: &[Named]) {
    let to_come = to_come.to_vec();
    let tell: Teller = Arc::new(move |_, _| {
        Ok(HomeHolds {
            lines_ended: Some(0),
            since: Some(since),
            untaken: to_come.clone(),
            to_come: to_come.clone(),
            ..HomeHolds::default()
        })
    });
    home.is_awaited();
    home.tell_through(tell, has_no_list());
}

/// #10619: a host names a chat, and its link ends before it was asked. The next home may be another, which
/// knows nothing of it, or the same one, which knows of it still, or not, as another window took it.
#[cfg(unix)]
#[test]
fn a_chat_named_over_a_link_that_ended_is_marked_unless_the_same_home_names_it_still() {
    if !purlis_core::testrun::has_the_process_to_itself() {
        return;
    }
    for (since, names_it, is_marked) in [(5, false, true), (4, true, false), (4, false, true)] {
        let (_dir, _planes, held, session) = a_held_chat();
        let its = (session, held.chats().id_of(session));
        let id = its.1.clone().expect("it has an id");
        let home = a_followed_home(&held);
        let mut unknown = Unknown::default();
        comes_a_home(&home, 4, &[]);
        assert!(home.tell(&held, &mut Said::default(), &mut unknown));
        assert!(!held.chats().may_repeat_one_not_masked(session));

        held.chats().is_named_by_its_host(session);
        home.is_gone(home.number());
        let named = names_it.then_some(its);
        comes_a_home(&home, since, named.as_slice());
        assert!(home.tell(&held, &mut Said::default(), &mut unknown));

        assert!(held.chats().may_repeat_one_not_masked(session));
        assert_eq!(seen::is_marked(&id), is_marked, "{since} {names_it}");
        held.chats().end_all();
    }
}

/// #10619: nor does a host that answers nothing itself.
#[cfg(unix)]
#[test]
fn a_chat_named_over_a_link_that_ended_is_marked_where_no_home_comes_after() {
    if !purlis_core::testrun::has_the_process_to_itself() {
        return;
    }
    let (_dir, _planes, held, session) = a_held_chat();
    let home = a_followed_home(&held);
    let mut unknown = Unknown::default();
    comes_a_home(&home, 4, &[]);
    assert!(home.tell(&held, &mut Said::default(), &mut unknown));
    held.chats().is_named_by_its_host(session);

    home.is_gone(home.number());
    home.is_awaited();
    home.is_none();
    assert!(home.tell(&held, &mut Said::default(), &mut unknown));

    assert!(held.chats().may_repeat_one_not_masked(session));
    assert!(seen::is_marked(
        &held.chats().id_of(session).expect("an id")
    ));
    held.chats().end_all();
}

/// #10619: its link drops at any moment, also as what it answered is taken in.
#[cfg(unix)]
#[test]
fn a_link_that_drops_as_its_home_is_heard_leaves_every_chat_waiting_for_the_next() {
    if !purlis_core::testrun::has_the_process_to_itself() {
        return;
    }
    let (_dir, _planes, held, session) = a_held_chat();
    let home = a_followed_home(&held);
    let (mut said, mut unknown) = (Said::default(), Unknown::default());
    for round in 0..500 {
        comes_a_home(&home, 4, &[]);
        let begins = std::sync::Barrier::new(2);
        let is_heard = std::sync::atomic::AtomicBool::new(false);
        std::thread::scope(|threads| {
            threads.spawn(|| {
                begins.wait();
                home.is_gone(home.number());
                // Said and never taken back, whatever the other thread is at.
                loop {
                    let is_over = is_heard.load(std::sync::atomic::Ordering::SeqCst);
                    let is_kept = held.chats().may_repeat_one_not_masked(session);
                    assert!(is_kept, "round {round}");
                    if is_over {
                        break;
                    }
                }
            });
            begins.wait();
            home.tell(&held, &mut said, &mut unknown);
            is_heard.store(true, std::sync::atomic::Ordering::SeqCst);
        });
    }
    held.chats().end_all();
}

/// #10619: a home that answers late is heard as it does, however often it did not.
#[cfg(unix)]
#[test]
fn a_home_that_did_not_answer_is_asked_again_by_itself_until_it_does() {
    if !purlis_core::testrun::has_the_process_to_itself() {
        return;
    }
    let (_dir, _planes, held, session) = a_held_chat();
    let home = Arc::new(HomeTold::default());
    let answers = Arc::new(std::sync::atomic::AtomicBool::new(false));
    home.follows(Arc::downgrade(&held));
    home.is_awaited();
    let since = home.waits().expect("it waits").since;
    // Waited for anew, which is one wait.
    home.is_awaited();
    assert_eq!(home.waits().map(|waits| waits.since), Some(since));
    let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let tell: Teller = Arc::new({
        let (answers, asked) = (Arc::clone(&answers), Arc::clone(&asked));
        move |_, _| {
            asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            if answers.load(std::sync::atomic::Ordering::SeqCst) {
                Ok(HomeHolds::default())
            } else {
                Err("it did not answer".to_owned())
            }
        }
    });
    home.tell_through(tell, has_no_list());
    let until = |is_so: &dyn Fn() -> bool| {
        let begun = Instant::now();
        while !is_so() {
            assert!(begun.elapsed() < Duration::from_secs(30));
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    until(&|| asked.load(std::sync::atomic::Ordering::SeqCst) >= 2);
    assert!(held.chats().may_repeat_one_not_masked(session));
    // What the window says of it.
    let why = home.waits().and_then(|waits| waits.why);
    assert_eq!(why.as_deref(), Some("it did not answer"));

    // Nothing but the next try finds that it answers now.
    answers.store(true, std::sync::atomic::Ordering::SeqCst);
    until(&|| !held.chats().may_repeat_one_not_masked(session));

    assert_eq!(home.waits(), None);
    held.chats().end_all();
}

/// #10619: a link that drops again and again begins no wait anew of a chat that waits already.
#[cfg(unix)]
#[test]
fn a_chat_that_waits_for_the_home_waits_no_longer_for_a_link_that_drops_again() {
    if !purlis_core::testrun::has_the_process_to_itself() {
        return;
    }
    let (_dir, _planes, held, session) = a_held_chat();
    let chats = held.chats();
    let home = a_followed_home(&held);
    let (reader, id) = (session + 1, "01J9CHAT000000000000000001");
    let longest = Duration::from_secs(600);
    home.is_awaited();
    chats.hands_words_to(session, reader, Some(id));
    let first = chats.waits_end_in(longest).expect("it waits");

    for _ in 0..3 {
        std::thread::sleep(Duration::from_millis(100));
        home.is_gone(home.number());
        chats.hands_words_to(session, reader, Some(id));
    }

    let left = chats.waits_end_in(longest).expect("it waits");
    assert!(left + Duration::from_millis(300) <= first, "{left:?}");
    // And each of its words is over as the first is.
    chats.ends_waits_of(Duration::from_millis(300));
    assert_eq!(chats.waits_end_in(longest), None);
    assert!(seen::is_marked(id));
    chats.end_all();
}

/// #10619: a value no window can be given. The home keeps a mark for it on the disk until this is said.
#[cfg(unix)]
#[test]
fn a_chat_the_home_asks_to_have_marked_is_marked_on_the_disk_before_the_home_is_told_so() {
    if !purlis_core::testrun::has_the_process_to_itself() {
        return;
    }
    let dir = tempfile::tempdir().expect("a folder");
    seen::starts_again_for_tests(Some(dir.path().to_path_buf()));
    let (_dir, _planes, held, session) = a_held_chat();
    let id = held.chats().id_of(session).expect("it has an id");
    let its = (session, Some(id.clone()));
    let told = Arc::new(Mutex::new(Vec::new()));
    let home = HomeTold::default();
    home.tell_through(
        Arc::new({
            let (told, its, folder) = (Arc::clone(&told), its.clone(), dir.path().to_path_buf());
            move |telling: Telling, _| {
                if !telling.marked.is_empty() {
                    let file = std::fs::read_to_string(folder.join("marked-chats")).unwrap();
                    assert!(file.contains(its.1.as_deref().unwrap()), "{file}");
                    told.lock().unwrap().push(telling.marked);
                }
                let to_mark = if told.lock().unwrap().is_empty() {
                    vec![its.clone()]
                } else {
                    Vec::new()
                };
                Ok(HomeHolds {
                    lines_ended: Some(0),
                    since: Some(0),
                    untaken: vec![its.clone()],
                    to_mark,
                    ..HomeHolds::default()
                })
            }
        }),
        has_no_list(),
    );
    let (mut said, mut unknown) = (Said::default(), Unknown::default());

    for _ in 0..3 {
        assert!(home.tell(&held, &mut said, &mut unknown));
    }

    assert_eq!(*told.lock().unwrap(), [vec![its]], "once");
    assert!(seen::is_marked(&id));
    held.chats().end_all();
}

/// #10619: the window asks for a list again as it says its word again, every few seconds, for as long as
/// it is there.
#[cfg(unix)]
#[test]
fn a_list_that_could_not_be_taken_is_asked_for_ever_less_often() {
    if !purlis_core::testrun::has_the_process_to_itself() {
        return;
    }
    let (_dir, _planes, held, session) = a_held_chat();
    let id = held.chats().id_of(session);
    let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let times = || asked.load(std::sync::atomic::Ordering::SeqCst);
    let (home, _) = a_home_that_offers((session, id), Arc::default());
    let asks_for: AsksFor = Arc::new({
        let asked = Arc::clone(&asked);
        move |name, _| {
            if name != alone::THE_KEY {
                asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
            Err("it is not all there".to_owned())
        }
    });
    let tell = home.state().home.clone().expect("there is one").tell;
    home.tell_through(tell, asks_for);
    let (mut said, mut unknown) = (Said::default(), Unknown::default());

    for _ in 0..5 {
        assert!(home.tell(&held, &mut said, &mut unknown));
    }
    assert_eq!(times(), 1);
    assert!(held.chats().may_repeat_one_not_masked(session));
    std::thread::sleep(Duration::from_millis(1100));
    for _ in 0..5 {
        assert!(home.tell(&held, &mut said, &mut unknown));
    }

    assert_eq!(times(), 2, "and not again within two seconds");
    // A window that takes none, as one whose host is too old to give any, reads the chat on no phone.
    assert!(held.chats().may_repeat_one_not_masked(session));
    held.chats().end_all();
}

/// #10619: this window took the list, and the home may not have heard so. The same home offers it again;
/// what another would have named of the chat is not known.
#[cfg(unix)]
#[test]
fn a_chat_whose_list_was_taken_as_the_link_ended_is_marked_for_good_only_by_another_home() {
    if !purlis_core::testrun::has_the_process_to_itself() {
        return;
    }
    for (since, is_another) in [(0, false), (9, true)] {
        let (_dir, _planes, held, session) = a_held_chat();
        let id = held.chats().id_of(session).expect("it has an id");
        let its = (session, Some(id.clone()));
        let home = a_followed_home(&held);
        let gives = Arc::new(std::sync::atomic::AtomicBool::new(true));
        let (offers, _) = a_home_that_offers((session, Some(id.clone())), gives);
        let offers = offers.state().home.clone().expect("there is one");
        let its_link_ended = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let tell: Teller = Arc::new({
            let ended = Arc::clone(&its_link_ended);
            move |telling: Telling, part| {
                if telling.took.is_some() {
                    ended.store(true, std::sync::atomic::Ordering::SeqCst);
                    return Err("its link ended".to_owned());
                }
                (*offers.tell)(telling, part)
            }
        });
        home.is_awaited();
        home.tell_through(tell, offers.asks_for);
        let mut unknown = Unknown::default();
        assert!(!home.tell(&held, &mut Said::default(), &mut unknown));
        assert!(its_link_ended.load(std::sync::atomic::Ordering::SeqCst));
        assert!(held.chats().may_repeat_one_not_masked(session));

        home.is_gone(home.number());
        let still_named = (!is_another).then_some(its);
        comes_a_home(&home, since, still_named.as_slice());
        assert!(home.tell(&held, &mut Said::default(), &mut unknown));

        assert_eq!(seen::is_marked(&id), is_another);
        assert!(held.chats().may_repeat_one_not_masked(session));
        held.chats().end_all();
    }
}

/// A home of this machine as the session host holds it, and the project it is of.
#[cfg(unix)]
fn a_real_home() -> (tempfile::TempDir, Arc<dyn purlis_host::Decider>) {
    use purlis_host::Decide as _;
    let project = tempfile::tempdir().expect("a folder");
    let home = purlis_core::decider::Decides::as_the_app(|| {}).open("project", project.path());
    (project, home.expect("a home"))
}

/// `told` tells `home`, and asks it, over link `link` from now on, as [`HomeTold::tell_through`] has it do
/// over a link to its host.
#[cfg(unix)]
fn is_linked(told: &HomeTold, home: &Arc<dyn purlis_host::Decider>, link: u64) {
    home.held_by(link);
    let tell: Teller = Arc::new({
        let home = Arc::clone(home);
        move |telling, part| {
            if let Some(part) = part {
                home.takes_masks(link, &serde_json::to_string(part).expect("it is sent"))?;
            }
            let telling = serde_json::to_value(telling).expect("it is sent");
            let holds = home.told(link, telling)?;
            Ok(serde_json::from_value(holds).expect("it is read"))
        }
    });
    let asks_for: AsksFor = Arc::new({
        let home = Arc::clone(home);
        move |list, at| {
            let part = home.gives_masks(link, list, at)?;
            Ok(serde_json::from_str(&part).expect("it is read"))
        }
    });
    told.is_awaited();
    told.tell_through(tell, asks_for);
}

/// The link `link` of `told` to `home` ends.
#[cfg(unix)]
fn its_link_ends(told: &HomeTold, home: &Arc<dyn purlis_host::Decider>, link: u64) {
    told.is_gone(told.number());
    home.let_go_by(link);
}

/// Tells its home until it has nothing more to say.
#[cfg(unix)]
fn tells_all(told: &HomeTold, held: &Held, unknown: &mut Unknown) {
    let mut said = Said::default();
    for _ in 0..4 {
        assert!(told.tell(held, &mut said, unknown));
    }
}

/// Another window on `link` tells `home` that it has chat `one`, and `more`: a home takes a change from none
/// but the window that told it every chat last.
#[cfg(unix)]
fn another_window_tells(
    home: &Arc<dyn purlis_host::Decider>,
    link: u64,
    one: &(u32, String),
    more: Telling,
) -> HomeHolds {
    let telling = Telling {
        whole: true,
        chats: vec![ChatFacts {
            id: Some(one.1.clone()),
            ..chat(one.0)
        }],
        ..more
    };
    let telling = serde_json::to_value(telling).expect("it is sent");
    let holds = home.told(link, telling).expect("it is there");
    serde_json::from_value(holds).expect("it is read")
}

/// Another window on `link` holds the project too, with chat `one`, and gives `home` its masks: none.
#[cfg(unix)]
fn another_window_comes(home: &Arc<dyn purlis_host::Decider>, link: u64, one: &(u32, String)) {
    home.held_by(link);
    another_window_tells(home, link, one, Telling::default());
    let none = Masks::default().as_a_list(None);
    let its = serde_json::to_string(&none.parts[0]).expect("it is sent");
    home.takes_masks(link, &its).expect("it takes it");
}

/// #10619: the file of what this app remembers has room for fewer digests than a list may have.
#[cfg(unix)]
#[test]
fn a_chat_whose_list_was_taken_is_marked_at_the_next_start_however_long_the_list_is() {
    if !purlis_core::testrun::has_the_process_to_itself() {
        return;
    }
    let dir = tempfile::tempdir().expect("a folder");
    let stops_and_starts = || seen::starts_again_for_tests(Some(dir.path().to_path_buf()));
    stops_and_starts();
    let (_dir, _planes, held, session) = a_held_chat();
    let id = held.chats().id_of(session).expect("it has an id");
    let (_project, home) = a_real_home();
    let told = a_followed_home(&held);
    let mut unknown = Unknown::default();
    is_linked(&told, &home, 1);
    tells_all(&told, &held, &mut unknown);
    its_link_ends(&told, &home, 1);
    let long = |at: usize| {
        let parts: Vec<String> = (0..3000).map(|part| format!("{at:02}-{part:05}")).collect();
        parts.join("/")
    };
    for at in 0..6 {
        home.no_window_took_the_value(session, &long(at));
    }

    is_linked(&told, &home, 2);
    tells_all(&told, &held, &mut unknown);
    tells_all(&told, &held, &mut unknown);

    assert!((0..6).all(|at| !seen::found_for_a_phone(&long(at)).is_empty()));
    assert!(!held.chats().may_repeat_one_not_masked(session));
    stops_and_starts();
    assert!(seen::is_marked(&id));
    held.chats().end_all();
}

/// #10619: two windows of one home. One made all there is of what the chat read, and the home ends before the
/// other tells it anything again.
#[cfg(unix)]
#[test]
fn a_chat_that_also_read_a_value_no_window_is_given_is_marked_by_each_window_as_it_is_named() {
    if !purlis_core::testrun::has_the_process_to_itself() {
        return;
    }
    let (_dir, _planes, held, session) = a_held_chat();
    let id = held.chats().id_of(session).expect("it has an id");
    let (_project, home) = a_real_home();
    let (one, other) = (7, 2);
    let told = a_followed_home(&held);
    let mut unknown = Unknown::default();
    is_linked(&told, &home, 1);
    tells_all(&told, &held, &mut unknown);
    its_link_ends(&told, &home, 1);
    home.no_window_took_the_value(session, "read-and-in-a-list-Rr1");
    home.no_window_took_the_value(session, "");
    let its = (session, id.clone());
    another_window_comes(&home, one, &its);
    let marked = Telling {
        marked: vec![(session, Some(id.clone()))],
        ..Telling::default()
    };
    another_window_tells(&home, one, &its, marked);

    is_linked(&told, &home, other);
    assert!(told.tell(&held, &mut Said::default(), &mut unknown));
    drop(home);

    assert!(seen::is_marked(&id));
    assert!(held.chats().may_repeat_one_not_masked(session));
    held.chats().end_all();
}

/// #10619: a list is of every chat that read some of it, and nobody may know the id of one.
#[cfg(unix)]
#[test]
fn a_list_one_of_whose_chats_has_no_id_is_taken_for_the_others() {
    if !purlis_core::testrun::has_the_process_to_itself() {
        return;
    }
    let (_dir, _planes, held, session) = a_held_chat();
    let id = held.chats().id_of(session).expect("it has an id");
    let (_project, home) = a_real_home();
    let told = a_followed_home(&held);
    let mut unknown = Unknown::default();
    is_linked(&told, &home, 1);
    tells_all(&told, &held, &mut unknown);
    its_link_ends(&told, &home, 1);
    let nobody_knows = session + 90;
    home.no_window_took_the_value(nobody_knows, "read-by-one-with-no-id-Rr2");
    home.no_window_took_the_value(session, "read-by-one-with-an-id-Rr3");

    is_linked(&told, &home, 2);
    tells_all(&told, &held, &mut unknown);

    assert!(!held.chats().may_repeat_one_not_masked(session));
    assert!(!seen::is_marked(&id));
    assert!(held.chats().may_repeat_one_not_masked(nobody_knows));
    // And the next list is not kept waiting.
    home.no_window_took_the_value(session, "read-after-the-first-list-Rr4");
    tells_all(&told, &held, &mut unknown);
    assert!(!seen::found_for_a_phone("read-after-the-first-list-Rr4").is_empty());
    assert!(!held.chats().may_repeat_one_not_masked(session));
    held.chats().end_all();
}

/// #10619: only the home that went could have named what the chat read since.
#[cfg(unix)]
#[test]
fn a_chat_whose_list_was_taken_is_marked_for_good_as_another_home_comes_and_so_is_its_reader() {
    if !purlis_core::testrun::has_the_process_to_itself() {
        return;
    }
    let (_dir, _planes, held, session) = a_held_chat();
    let id = held.chats().id_of(session).expect("it has an id");
    let reader = (session + 1, "01J9CHAT000000000000000001");
    let (_project, home) = a_real_home();
    let told = a_followed_home(&held);
    let mut unknown = Unknown::default();
    is_linked(&told, &home, 1);
    tells_all(&told, &held, &mut unknown);
    its_link_ends(&told, &home, 1);
    home.no_window_took_the_value(session, "read-in-the-last-homes-time-Rr5");
    for link in [2, 3] {
        is_linked(&told, &home, link);
        tells_all(&told, &held, &mut unknown);
        let is_kept = held.chats().may_repeat_one_not_masked(session);
        assert!(!is_kept, "over link {link}");
        held.chats()
            .hands_words_to(session, reader.0, Some(reader.1));
        its_link_ends(&told, &home, link);
    }
    assert!(!seen::is_marked(&id) && !seen::is_marked(reader.1));
    drop(home);
    // The next begins at another time.
    std::thread::sleep(Duration::from_millis(5));

    let (_project, next) = a_real_home();
    is_linked(&told, &next, 4);
    tells_all(&told, &held, &mut unknown);

    assert!(seen::is_marked(&id) && seen::is_marked(reader.1));
    assert!(held.chats().may_repeat_one_not_masked(session));
    held.chats().end_all();
}

/// #10619: two windows of one home. While this one has no link to it, the other takes what the chat reads.
#[cfg(unix)]
#[test]
fn a_chat_whose_list_was_taken_is_read_by_no_phone_while_its_home_has_no_link_to_this_window() {
    if !purlis_core::testrun::has_the_process_to_itself() {
        return;
    }
    let (_dir, _planes, held, session) = a_held_chat();
    let id = held.chats().id_of(session).expect("it has an id");
    let is_kept = || held.chats().may_repeat_one_not_masked(session);
    let (_project, home) = a_real_home();
    let told = a_followed_home(&held);
    let mut unknown = Unknown::default();
    is_linked(&told, &home, 1);
    tells_all(&told, &held, &mut unknown);
    its_link_ends(&told, &home, 1);
    home.no_window_took_the_value(session, "read-and-taken-here-Rr6");
    is_linked(&told, &home, 2);
    tells_all(&told, &held, &mut unknown);
    assert!(!is_kept());

    its_link_ends(&told, &home, 2);
    let (other, its) = (7, (session, id.clone()));
    another_window_comes(&home, other, &its);
    home.no_window_took_the_value(session, "read-and-taken-by-another-Rr7");
    let mut took = None;
    for _ in 0..4 {
        let takes = Telling {
            took: took.take(),
            ..Telling::default()
        };
        let holds = another_window_tells(&home, other, &its, takes);
        took = holds.offer.map(|offer| Took {
            list: offer.list,
            refused: false,
        });
    }
    assert!(took.is_none(), "the other window has all there is");

    assert!(is_kept(), "it has no link");
    assert!(!seen::is_marked(&id));
    drop(home);
    // The next begins at another time.
    std::thread::sleep(Duration::from_millis(5));
    let (_project, next) = a_real_home();
    assert!(is_kept(), "no home was heard since");
    is_linked(&told, &next, 3);
    tells_all(&told, &held, &mut unknown);

    assert!(is_kept() && seen::is_marked(&id));
    held.chats().end_all();
}

/// #10619: words are judged before they are given, and the home may be another by then.
#[cfg(unix)]
#[test]
fn words_judged_under_one_home_and_given_under_the_next_mark_their_reader_for_good() {
    if !purlis_core::testrun::has_the_process_to_itself() {
        return;
    }
    let (_dir, _planes, held, session) = a_held_chat();
    let chats = held.chats();
    let [at_once, readied, before] = [1, 2, 3].map(|at| {
        let id = format!("01J9CHAT0000000000000000{at:02}");
        (session + at, id)
    });
    let (_project, home) = a_real_home();
    let told = a_followed_home(&held);
    let mut unknown = Unknown::default();
    is_linked(&told, &home, 1);
    tells_all(&told, &held, &mut unknown);
    its_link_ends(&told, &home, 1);
    home.no_window_took_the_value(session, "read-in-the-last-homes-time-Rr8");
    is_linked(&told, &home, 2);
    tells_all(&told, &held, &mut unknown);
    let words = |to: &(u32, String)| chats.words_of(session, to.0, Some(&to.1));
    let (first, second) = (words(&at_once), words(&readied));
    chats.is_handed_words(&words(&before));
    let given_later = chats.readies(&second);
    let marked = || [&at_once, &readied, &before].map(|one| seen::is_marked(&one.1));
    assert_eq!(marked(), [false; 3]);

    its_link_ends(&told, &home, 2);
    drop(home);
    // The next begins at another time.
    std::thread::sleep(Duration::from_millis(5));
    let (_project, next) = a_real_home();
    is_linked(&told, &next, 3);
    tells_all(&told, &held, &mut unknown);
    assert_eq!(marked(), [false, false, true]);

    chats.is_handed_words(&first);
    given_later.are_given();
    drop(given_later);

    assert_eq!(marked(), [true; 3]);
    chats.end_all();
}

/// #10619: a project is closed and opened again in one run of the app, at the same home or at another.
#[cfg(unix)]
#[test]
fn a_chat_whose_list_was_taken_is_marked_for_good_as_its_project_is_closed_and_so_is_each_reader() {
    use purlis_core::handback::Whose;
    if !purlis_core::testrun::has_the_process_to_itself() {
        return;
    }
    for (round, is_another) in [false, true].into_iter().enumerate() {
        let (_dir, planes, held, session) = a_held_chat();
        let id = held.chats().id_of(session).expect("it has an id");
        let [before, waits, late, after] = [1, 2, 3, 4].map(|at| {
            (
                session + at,
                format!("01J9CHAT000000000000000{round}{at:02}"),
            )
        });
        let (_project, home) = a_real_home();
        let told = a_followed_home(&held);
        let mut unknown = Unknown::default();
        is_linked(&told, &home, 1);
        tells_all(&told, &held, &mut unknown);
        its_link_ends(&told, &home, 1);
        home.no_window_took_the_value(session, "read-before-its-project-is-closed-Rr9");
        is_linked(&told, &home, 2);
        tells_all(&told, &held, &mut unknown);
        let words = |to: &(u32, String)| held.chats().words_of(session, to.0, Some(&to.1));
        held.chats().is_handed_words(&words(&before));
        let given_late = words(&late);
        its_link_ends(&told, &home, 2);
        held.chats().is_handed_words(&words(&waits));
        let marked = || [&id, &before.1, &waits.1].map(|one| seen::is_marked(one));
        assert_eq!(marked(), [false; 3], "another home: {is_another}");

        let root = held.root().to_path_buf();
        planes.close(&PlaneId::for_tests(&root)).expect("it closes");

        assert_eq!(marked(), [true; 3], "another home: {is_another}");
        held.chats().is_handed_words(&given_late);
        assert!(seen::is_marked(&late.1));
        let held = planes.held(&planes.open(&root)).expect("held");
        let next = is_another.then(a_real_home);
        let home = next.as_ref().map_or(&home, |(_, next)| next);
        let told = a_followed_home(&held);
        is_linked(&told, home, 3);
        tells_all(&told, &held, &mut Unknown::default());
        let of = Whose::Chat(id.clone());
        held.chats()
            .is_handed_a_kept_report(&of, after.0, Some(&after.1));
        assert!(seen::is_marked(&after.1), "another home: {is_another}");
        held.chats().end_all();
    }
}

/// #10619: so is one its host named and that no home was heard of, whose project is closed first.
#[cfg(unix)]
#[test]
fn a_chat_still_to_be_heard_of_as_its_project_is_closed_is_marked_for_good() {
    if !purlis_core::testrun::has_the_process_to_itself() {
        return;
    }
    let (_dir, _planes, held, session) = a_held_chat();
    let chats = held.chats();
    let id = chats.id_of(session).expect("it has an id");
    chats.home_is_heard(BTreeSet::new());
    chats.is_named_by_its_host(session);
    assert!(!seen::is_marked(&id));

    chats.leaves_none_in_doubt();

    assert!(seen::is_marked(&id));
    // And one that is named only then.
    let later = (session + 1, Some("01J9CHAT000000000000000005".to_owned()));
    chats.home_is_heard(BTreeSet::from([later.clone()]));
    assert!(seen::is_marked(&later.1.expect("it has one")));
    chats.end_all();
}

/// #10619: two windows of one home. The other took the first value and is gone with that home, and this one's
/// next home names the chat for a second.
#[cfg(unix)]
#[test]
fn a_chat_named_again_before_the_next_home_is_heard_is_still_one_the_last_home_had_named() {
    if !purlis_core::testrun::has_the_process_to_itself() {
        return;
    }
    let (_dir, _planes, held, session) = a_held_chat();
    let id = held.chats().id_of(session).expect("it has an id");
    let (_project, home) = a_real_home();
    let told = a_followed_home(&held);
    let mut unknown = Unknown::default();
    is_linked(&told, &home, 1);
    tells_all(&told, &held, &mut unknown);
    held.chats().is_named_by_its_host(session);
    its_link_ends(&told, &home, 1);
    drop(home);
    // The next begins at another time.
    std::thread::sleep(Duration::from_millis(5));

    let (_project, next) = a_real_home();
    is_linked(&told, &next, 2);
    // Its host says so before the home there has answered anything.
    held.chats().is_named_by_its_host(session);
    tells_all(&told, &held, &mut unknown);

    assert!(seen::is_marked(&id));
    assert!(held.chats().may_repeat_one_not_masked(session));
    held.chats().end_all();
}

/// #10619: a chat is given words as those they are of are being marked.
#[cfg(unix)]
#[test]
fn a_chat_given_words_as_another_home_comes_is_marked_for_good_with_the_rest() {
    if !purlis_core::testrun::has_the_process_to_itself() {
        return;
    }
    let (_dir, _planes, held, session) = a_held_chat();
    let chats = held.chats();
    let id = chats.id_of(session).expect("it has an id");
    let reader = "01J9CHAT000000000000000006";
    chats.home_is_heard(BTreeSet::new());
    chats.mark_from_the_next_start(&[(session, Some(id.clone()))]);
    chats.as_they_are_marked(move |chats| {
        assert!(!seen::is_marked(&id));
        chats.hands_words_to(session, session + 1, Some(reader));
        assert!(!seen::is_marked(reader));
    });

    assert!(chats.marks_those_of_the_next_start());

    assert!(seen::is_marked(reader));
    assert_eq!(chats.marked_next(), 0);
    chats.end_all();
}

/// #10619: the list is in memory by then, and nothing of its chats is on the disk.
#[cfg(unix)]
#[test]
fn an_app_that_stops_between_taking_a_list_and_marking_its_chats_is_named_them_again() {
    if !purlis_core::testrun::has_the_process_to_itself() {
        return;
    }
    let dir = tempfile::tempdir().expect("a folder");
    let stops_and_starts = || seen::starts_again_for_tests(Some(dir.path().to_path_buf()));
    stops_and_starts();
    let (_dir, _planes, held, session) = a_held_chat();
    let id = held.chats().id_of(session).expect("it has an id");
    let is_kept = || held.chats().may_repeat_one_not_masked(session);
    let its = (session, id.clone());
    let (_project, home) = a_real_home();
    let stopped = 7;
    another_window_comes(&home, stopped, &its);
    home.no_window_took_the_value(session, "read-and-taken-as-the-app-stops-Rs1");
    let holds = another_window_tells(&home, stopped, &its, Telling::default());
    let offer = holds.offer.expect("there is one");
    let asks_for = |list: &str, at: usize| {
        let part = home.gives_masks(stopped, list, at)?;
        serde_json::from_str(&part).map_err(|why| why.to_string())
    };
    let took = alone::takes(&offer, &asks_for, &alone::here).expect("it has all of it");
    assert!(!took.refused);
    stops_and_starts();
    home.let_go_by(stopped);
    assert!(!seen::is_marked(&id));

    let told = a_followed_home(&held);
    let mut unknown = Unknown::default();
    is_linked(&told, &home, 1);
    assert!(is_kept(), "its home was not heard");
    tells_all(&told, &held, &mut unknown);

    assert!(!is_kept(), "it took the list itself");
    stops_and_starts();
    assert!(seen::is_marked(&id));
    held.chats().end_all();
}

/// #10619: a chat is given its id at any moment, also as the words it was given are judged.
#[cfg(unix)]
#[test]
fn a_reader_that_gets_its_id_as_its_words_are_judged_is_marked_at_the_next_start() {
    if !purlis_core::testrun::has_the_process_to_itself() {
        return;
    }
    let dir = tempfile::tempdir().expect("a folder");
    let stops_and_starts = || seen::starts_again_for_tests(Some(dir.path().to_path_buf()));
    stops_and_starts();
    let (_dir, _planes, held, session) = a_held_chat();
    let chats = held.chats();
    let its = chats.id_of(session).expect("it has an id");
    let reader = |round: u32| {
        (
            session + 10 + round,
            format!("01J9CHAT0000000000000{round:05}"),
        )
    };
    for round in 0..100 {
        let (number, id) = reader(round);
        chats.awaits_its_home();
        chats.hands_words_to(session, number, None);
        chats.mark_from_the_next_start(&[(session, Some(its.clone()))]);
        let begins = std::sync::Barrier::new(2);
        std::thread::scope(|threads| {
            threads.spawn(|| {
                begins.wait();
                chats.is_known_by(number, &id);
            });
            begins.wait();
            chats.home_is_heard(BTreeSet::new());
        });
    }

    assert!((0..100).all(|round| !seen::is_marked(&reader(round).1)));
    stops_and_starts();
    for round in 0..100 {
        assert!(seen::is_marked(&reader(round).1), "round {round}");
    }
    chats.end_all();
}

/// #10619: only this process masks the value, so what holds until it ends holds no longer.
#[cfg(unix)]
#[test]
fn a_chat_marked_from_the_next_start_on_has_each_its_words_reach_marked_then_too() {
    if !purlis_core::testrun::has_the_process_to_itself() {
        return;
    }
    let dir = tempfile::tempdir().expect("a folder");
    let stops_and_starts = || seen::starts_again_for_tests(Some(dir.path().to_path_buf()));
    stops_and_starts();
    let (_dir, _planes, held, session) = a_held_chat();
    let chats = held.chats();
    let its = chats.id_of(session).expect("it has an id");
    let reader = |at: u32| (session + at, format!("01J9CHAT00000000000000000{at}"));
    let every: Vec<(u32, String)> = (1..=5).map(reader).collect();
    let [first, second, third, fourth, fifth] = every.as_slice() else {
        panic!("there are five");
    };

    // Two were given words while the home was waited for: of the chat, and of the first of them.
    chats.awaits_its_home();
    chats.hands_words_to(session, first.0, Some(&first.1));
    chats.hands_words_to(first.0, second.0, Some(&second.1));
    chats.mark_from_the_next_start(&[(session, Some(its.clone()))]);
    chats.home_is_heard(BTreeSet::new());
    // One is given a kept report of it, one words that were readied, and one has no id yet.
    let whose = purlis_core::handback::Whose::Chat(its.clone());
    assert!(!chats.is_handed_a_kept_report(&whose, third.0, Some(&third.1)));
    let words = chats.words_of(session, fourth.0, Some(&fourth.1));
    let readied = chats.readies(&words);
    readied.are_given();
    drop(readied);
    chats.hands_words_to(session, fifth.0, None);
    chats.is_known_by(fifth.0, &fifth.1);

    let ids = || std::iter::once(&its).chain(every.iter().map(|(_, id)| id));
    for id in ids() {
        assert!(!seen::is_marked(id), "{id}");
    }
    assert!(!chats.may_repeat_one_not_masked(session));
    stops_and_starts();
    for id in ids() {
        assert!(seen::is_marked(id), "{id}");
    }
    assert!(!seen::is_marked(&reader(6).1), "it was given none");
    chats.end_all();
}

/// #10619: until then what this window learns takes room of its own in the home.
#[cfg(unix)]
#[test]
fn a_home_that_did_not_give_its_key_is_asked_for_it_again_until_it_does() {
    if !purlis_core::testrun::has_the_process_to_itself() {
        return;
    }
    let (_dir, _planes, held, _session) = a_held_chat();
    let (home, _) = a_home_that_takes_masks(0, Vec::new());
    let tell = home.state().home.clone().expect("there is one").tell;
    let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let times = || asked.load(std::sync::atomic::Ordering::SeqCst);
    let asks_for: AsksFor = Arc::new({
        let asked = Arc::clone(&asked);
        move |name, at| {
            assert_eq!((name, at), (alone::THE_KEY, 0));
            if asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0 {
                return Err("it did not answer".to_owned());
            }
            let part = serde_json::json!({
                "list": "its key", "at": 0, "of": 1,
                "keys": ["QSBrZXkgb2YgYSBob21lJ3Mgb3duLCBpbiBhIHRlc3Q="], "records": "",
            });
            Ok(serde_json::from_value(part).expect("it is a part"))
        }
    });
    home.tell_through(tell, asks_for);
    let (mut said, mut unknown) = (Said::default(), Unknown::default());
    let mut told = || {
        for _ in 0..3 {
            assert!(home.tell(&held, &mut said, &mut unknown));
        }
    };

    told();
    assert_eq!(times(), 1);
    std::thread::sleep(Duration::from_millis(1100));
    told();
    assert_eq!(times(), 2);
    std::thread::sleep(Duration::from_millis(2100));
    told();
    assert_eq!(times(), 2, "it has it");
    held.chats().end_all();
}

/// #10619: a home outlives many windows, and each gives it what it learns under the home's own key.
#[cfg(unix)]
#[test]
fn what_this_window_learns_is_given_under_the_key_its_home_gave_it() {
    if !purlis_core::testrun::has_the_process_to_itself() {
        return;
    }
    const KEY: &str = "QSBrZXkgb2YgYSBob21lJ3Mgb3duLCBpbiBhIHRlc3Q=";
    let (_dir, _planes, held, _session) = a_held_chat();
    let parts = Arc::new(Mutex::new(Vec::new()));
    let home = HomeTold::default();
    let tell: Teller = Arc::new({
        let parts = Arc::clone(&parts);
        move |_, part| {
            if let Some(part) = part {
                let sent = serde_json::to_value(part).expect("it is sent");
                parts.lock().unwrap().push(sent["keys"].clone());
            }
            Ok(HomeHolds {
                lines_ended: Some(0),
                since: Some(0),
                ..HomeHolds::default()
            })
        }
    });
    let asks_for: AsksFor = Arc::new(|name, at| {
        assert_eq!((name, at), (alone::THE_KEY, 0));
        let part = serde_json::json!({
            "list": "its key", "at": 0, "of": 1, "keys": [KEY], "records": "",
        });
        Ok(serde_json::from_value(part).expect("it is a part"))
    });
    home.tell_through(tell, asks_for);
    let (mut said, mut unknown) = (Said::default(), Unknown::default());
    assert!(home.tell(&held, &mut said, &mut unknown));
    parts.lock().unwrap().clear();

    seen::remember("learned-with-a-home-there-Pp1");
    assert!(home.tell(&held, &mut said, &mut unknown));

    assert_eq!(*parts.lock().unwrap(), [serde_json::json!([KEY])]);
    held.chats().end_all();
}

/// #10619: words are readied under no lock that others wait for, and may then be given to none.
#[cfg(unix)]
#[test]
fn a_chat_whose_words_were_readied_is_marked_only_where_they_were_given() {
    if !purlis_core::testrun::has_the_process_to_itself() {
        return;
    }
    let dir = tempfile::tempdir().expect("a folder");
    let stops_and_starts = || seen::starts_again_for_tests(Some(dir.path().to_path_buf()));
    stops_and_starts();
    let (_dir, _planes, held, session) = a_held_chat();
    let chats = held.chats();
    chats.handed_one_not_masked(session, None);
    let reader = |at: u32| (session + at, format!("01J9CHAT00000000000000000{at}"));

    // Refused: it is as it was, and is so after a restart.
    let (number, id) = reader(1);
    let words = chats.words_of(session, number, Some(&id));
    drop(chats.readies(&words));
    assert!(!seen::is_marked(&id));
    stops_and_starts();
    assert!(!seen::is_marked(&id));

    let (number, id) = reader(2);
    let words = chats.words_of(session, number, Some(&id));
    let readied = chats.readies(&words);
    readied.are_given();
    assert!(seen::is_marked(&id));
    drop(readied);
    stops_and_starts();
    assert!(seen::is_marked(&id));

    // The app is stopped as they are given.
    let (number, id) = reader(3);
    let words = chats.words_of(session, number, Some(&id));
    let readied = chats.readies(&words);
    readied.are_given();
    stops_and_starts();
    assert!(seen::is_marked(&id));
    drop(readied);
    chats.end_all();
}

/// A chat with the id `id` told a value and is closed.
#[cfg(unix)]
fn a_closed_chat_told(id: &str) {
    let told = seen::Teller::default().tell_read_by(&format!("told-by-{id}"), Some(id));
    assert_eq!(told, Ok(()));
}

/// Closed chats tell so much that what any other closed one told is let go of.
#[cfg(unix)]
fn what_was_told_is_let_go_of() {
    for at in 0..seen::TOLD_AT_MOST / seen::A_CHAT_TELLS_AT_MOST {
        // One byte over and over, so there is no part of it to look for.
        let much = "z".repeat(seen::A_CHAT_TELLS_AT_MOST - at);
        assert_eq!(seen::Teller::default().tell(&much), Ok(()));
    }
}

/// Another chat of `held`, by its number and its id.
#[cfg(unix)]
fn another_chat_of(held: &Held) -> (u32, String) {
    let chat = purlis_core::reopen::Chat {
        program: "/bin/sh".to_owned(),
        args: vec!["-c".to_owned(), "sleep 5".to_owned()],
        name: "sh".to_owned(),
        ..Default::default()
    };
    let size = purlis_core::engine::Size {
        columns: 80,
        rows: 24,
    };
    let session = held.chats().start(&chat, size).expect("it runs");
    let id = held.chats().id_of(session).expect("it has an id");
    (session, id)
}

/// #10619: a chat that is open is marked only after those that are closed.
#[cfg(unix)]
#[test]
fn what_a_closed_chat_told_is_let_go_of_before_what_an_open_one_has_the_words_of() {
    if !purlis_core::testrun::has_the_process_to_itself() {
        return;
    }
    let (_dir, _planes, held, session) = a_held_chat();
    let open = held.chats().id_of(session).expect("it has an id");
    let (other, closed) = another_chat_of(&held);
    a_closed_chat_told(&open);
    a_closed_chat_told(&closed);
    let _ = held.chats().close(other);

    // There is room for one of the two.
    for less in [0, 1, 2, 40] {
        let much = "z".repeat(seen::A_CHAT_TELLS_AT_MOST - less);
        assert_eq!(seen::Teller::default().tell(&much), Ok(()));
    }

    assert!(seen::is_marked(&closed));
    assert!(!seen::is_marked(&open), "though it is of the older one");
    held.chats().end_all();
}

/// #10619: a chat may have its id only once its words are readied, and an app that stops as they are given
/// has them on the disk all the same.
#[cfg(unix)]
#[test]
fn words_readied_for_a_chat_that_has_its_id_only_since_are_on_the_disk_as_they_are_given() {
    if !purlis_core::testrun::has_the_process_to_itself() {
        return;
    }
    let dir = tempfile::tempdir().expect("a folder");
    let stops_and_starts = || seen::starts_again_for_tests(Some(dir.path().to_path_buf()));
    stops_and_starts();
    let (_dir, _planes, held, session) = a_held_chat();
    let chats = held.chats();
    let teller = chats.id_of(session).expect("it has an id");
    a_closed_chat_told(&teller);
    let gives_and_stops = |number: u32| {
        let id = purlis_core::reopen::mint();
        let words = chats.words_of(session, number, None);
        let readied = chats.readies(&words);
        chats.is_known_by(number, &id);
        readied.are_given();
        stops_and_starts();
        drop(readied);
        id
    };

    let reached = gives_and_stops(907);
    assert!(!seen::is_marked(&reached), "it is still masked");
    assert!(!seen::would_give_words(
        std::slice::from_ref(&teller),
        true,
        &reached
    ));

    chats.handed_one_not_masked(session, None);
    assert!(seen::is_marked(&gives_and_stops(908)));
    chats.end_all();
}

/// #10619: so is a chat given words of one that told a value, which marks it once that is let go of.
#[cfg(unix)]
#[test]
fn words_of_a_chat_that_told_a_value_leave_nothing_where_they_were_readied_and_refused() {
    if !purlis_core::testrun::has_the_process_to_itself() {
        return;
    }
    let dir = tempfile::tempdir().expect("a folder");
    let stops_and_starts = || seen::starts_again_for_tests(Some(dir.path().to_path_buf()));
    stops_and_starts();
    let (_dir, _planes, held, session) = a_held_chat();
    let chats = held.chats();
    a_closed_chat_told(&chats.id_of(session).expect("it has an id"));
    let reader = |at: u32| (session + at, format!("01J9CHAT00000000000000001{at}"));
    let words_to = |at: u32| {
        let (number, id) = reader(at);
        chats.words_of(session, number, Some(&id))
    };
    let is_marked = |at: u32| seen::is_marked(&reader(at).1);

    let refused = words_to(1);
    drop(chats.readies(&refused));
    let given = words_to(2);
    let readied = chats.readies(&given);
    readied.are_given();
    drop(readied);
    assert!(!is_marked(1) && !is_marked(2), "it is still masked");

    // The app is stopped before they are given, and as they are.
    let stopped = words_to(3);
    let readied = chats.readies(&stopped);
    stops_and_starts();
    assert!(is_marked(3));
    drop(readied);
    let stopped = words_to(4);
    let readied = chats.readies(&stopped);
    readied.are_given();
    stops_and_starts();
    assert!(is_marked(4));
    drop(readied);
    assert!(!is_marked(1) && !is_marked(2), "it is still masked");

    what_was_told_is_let_go_of();

    // The disk had it: the app has started again since.
    assert!(is_marked(2));
    assert!(!is_marked(1), "it was given none");
    chats.end_all();
}

/// #10619: words wait by a chat's number until it has an id, also as its project is closed.
#[cfg(unix)]
#[test]
fn words_given_by_a_number_are_kept_as_it_has_an_id_and_leave_no_doubt_where_it_never_starts() {
    if !purlis_core::testrun::has_the_process_to_itself() {
        return;
    }
    let dir = tempfile::tempdir().expect("a folder");
    seen::starts_again_for_tests(Some(dir.path().to_path_buf()));
    seen::keep_in_for_tests(dir.path());
    let (_dir, _planes, held, session) = a_held_chat();
    let chats = held.chats();
    a_closed_chat_told(&chats.id_of(session).expect("it has an id"));
    let [before, after, late] = std::array::from_fn(|_| purlis_core::reopen::mint());

    // One that never starts.
    chats.hands_words_to(session, 901, None);
    chats.hands_words_to(session, 902, None);
    chats.is_known_by(902, &before);
    // One that has its id by now, and is not open yet.
    chats.is_known_by(903, &after);
    chats.hands_words_to(session, 903, None);
    // One whose start goes on as its project closes.
    chats.hands_words_to(session, 904, None);
    chats.leaves_none_in_doubt();
    chats.is_known_by(904, &late);
    let since = seen::unknown_before();
    std::thread::sleep(Duration::from_millis(5));

    what_was_told_is_let_go_of();

    for id in [&before, &after, &late] {
        assert!(seen::is_marked(id));
    }
    assert_eq!(seen::unknown_before(), since, "it is known whom it reached");
    chats.end_all();
}

/// #10619: what an old hold hears late says nothing of a number that is another chat's by then.
#[cfg(unix)]
#[test]
fn a_project_heard_of_after_it_is_open_again_takes_no_number_from_the_chats_marked_since() {
    if !purlis_core::testrun::has_the_process_to_itself() {
        return;
    }
    let (_dir, planes, was, session) = a_held_chat();
    let root = was.root().to_path_buf();
    planes.close(&PlaneId::for_tests(&root)).expect("it closes");
    let held = planes.held(&planes.open(&root)).expect("held");
    held.chats().handed_one_not_masked(session, None);

    was.chats().home_is_heard(BTreeSet::new());

    let id = purlis_core::reopen::mint();
    held.chats().is_known_by(session, &id);
    assert!(seen::is_marked(&id));

    // Nor does it put one there.
    let (next, its) = (session + 1, purlis_core::reopen::mint());
    was.chats().handed_one_not_masked(next, None);
    held.chats().is_known_by(next, &its);
    assert!(!seen::is_marked(&its));
    assert!(seen::any_is_marked(), "one there is that nothing names");
    held.chats().end_all();
}

/// Chat `session`'s harness, or one in its shell, says that it is in conversation `said`, as the board has the
/// chat in `now`.
#[cfg(unix)]
fn says_it_is_in(held: &Held, session: u32, said: &str, now: &str) {
    use purlis_core::hookwire::{Conversation, Report};
    let report = Report {
        chat: session,
        event: purlis_core::state::Event::SessionStart,
        conversation: Conversation::Named(said.to_owned()),
        pid: None,
        agent: None,
        detail: purlis_core::state::Detail::default(),
    };
    held.chats().heard_conversation(&report, Some(now));
}

/// #10619: a chat whose harness moves to another chat's conversation shows what that one said. A branch it cut,
/// one purlis does not know and one of a harness in its shell change nothing, whatever is marked.
#[cfg(unix)]
#[test]
fn a_chat_moved_to_the_conversation_of_another_is_given_its_words_and_by_any_other_move_none() {
    if !purlis_core::testrun::has_the_process_to_itself() {
        return;
    }
    let (_dir, _planes, held, session) = a_held_chat();
    let chats = held.chats();
    let id = chats.id_of(session).expect("it has an id");
    let teller = purlis_core::reopen::mint();
    a_closed_chat_told(&teller);
    let time = "2026-12-20T09:00:00Z".to_owned();
    let closed = purlis_core::chatrecords::ChatRecord {
        number: 900,
        id: teller.clone(),
        title: "steward 900".to_owned(),
        started: time.clone(),
        ended: time,
        started_by: purlis_core::chatrecords::StartedBy::Person,
        place: "alpha".to_owned(),
        earlier: Vec::new(),
        chat: Some(purlis_core::reopen::Chat {
            program: "claude".to_owned(),
            name: "steward 900".to_owned(),
            number: Some(900),
            resume: Some(purlis_core::harness::SessionId::new("of-the-teller").expect("an id")),
            identity: purlis_core::reopen::Identity {
                id: Some(teller.clone()),
                ..Default::default()
            },
            ..Default::default()
        }),
    };
    purlis_core::chatrecords::keep(held.root(), &closed).expect("kept");
    chats.handed_one_not_masked(999, None);
    let is_reached = || !seen::would_give_words(std::slice::from_ref(&teller), true, &id);

    for now in ["its-first", "a-branch", "its-first", "not-known"] {
        says_it_is_in(&held, session, now, now);
    }
    says_it_is_in(&held, session, "of-the-teller", "not-known");
    assert!(!is_reached() && !seen::is_marked(&id));

    says_it_is_in(&held, session, "of-the-teller", "of-the-teller");

    assert!(is_reached());
    assert!(!seen::is_marked(&id), "it is still masked");
    chats.end_all();
}

/// #10619: each time a chat comes to another's conversation it has what that one said until then, and that one
/// has its words as it leaves, or closes.
#[cfg(unix)]
#[test]
fn a_chat_that_comes_back_to_anothers_conversation_is_given_what_was_said_there_since() {
    if !purlis_core::testrun::has_the_process_to_itself() {
        return;
    }
    let (_dir, _planes, held, session) = a_held_chat();
    let owner = held.chats().id_of(session).expect("it has an id");
    let (other, comes) = another_chat_of(&held);
    let is_given =
        |from: &String, to: &str| !seen::would_give_words(std::slice::from_ref(from), true, to);
    says_it_is_in(&held, session, "of-the-owner", "of-the-owner");
    for now in ["its-own", "of-the-owner", "its-own"] {
        says_it_is_in(&held, other, now, now);
    }

    a_closed_chat_told(&owner);
    assert!(!is_given(&owner, &comes));
    says_it_is_in(&held, other, "of-the-owner", "of-the-owner");
    assert!(is_given(&owner, &comes));

    a_closed_chat_told(&comes);
    assert!(!is_given(&comes, &owner));
    says_it_is_in(&held, other, "its-own", "its-own");
    assert!(is_given(&comes, &owner));

    says_it_is_in(&held, other, "of-the-owner", "of-the-owner");
    let told = seen::Teller::default().tell_read_by("told-before-it-closed-Wq6", Some(&comes));
    assert_eq!(told, Ok(()));
    assert!(!is_given(&comes, &owner));
    let _ = held.chats().close(other);
    assert!(is_given(&comes, &owner));
    held.chats().end_all();
}

/// #10619: a chat resumed under an id of its own shows what the one it goes on from said.
#[cfg(unix)]
#[test]
fn a_chat_resumed_from_another_counts_as_given_its_words_and_from_no_known_one_any_chats() {
    if !purlis_core::testrun::has_the_process_to_itself() {
        return;
    }
    let (_dir, _planes, held, session) = a_held_chat();
    let chats = held.chats();
    let from = chats.id_of(session).expect("it has an id");
    let other = purlis_core::reopen::mint();
    a_closed_chat_told(&from);
    a_closed_chat_told(&other);
    let resumes = |from: &str| {
        let chat = purlis_core::reopen::Chat {
            program: "/bin/sh".to_owned(),
            args: vec!["-c".to_owned(), "sleep 5".to_owned()],
            name: "sh".to_owned(),
            identity: purlis_core::reopen::Identity {
                resumed_from: Some(from.to_owned()),
                ..Default::default()
            },
            ..Default::default()
        };
        let size = purlis_core::engine::Size {
            columns: 80,
            rows: 24,
        };
        let session = chats.start(&chat, size).expect("it runs");
        chats.id_of(session).expect("it has an id")
    };
    let is_reached_by =
        |one: &String, id: &str| !seen::would_give_words(std::slice::from_ref(one), true, id);

    let known = resumes(&from);
    let not_known = resumes(&"0".repeat(26));

    assert!(is_reached_by(&from, &known) && !is_reached_by(&other, &known));
    assert!(is_reached_by(&from, &not_known) && is_reached_by(&other, &not_known));
    chats.end_all();
}

/// What a home that began at `since` was last told of the one chat of `held`.
#[cfg(unix)]
fn last_told_of(held: &Held, since: u64, untaken: Vec<(u32, Option<String>)>) -> Option<bool> {
    let (home, sent) = a_home_that_takes_masks(since, untaken);
    assert!(home.tell(held, &mut Said::default(), &mut Unknown::default()));
    let sent = sent.lock().unwrap();
    sent.iter().rev().find_map(|one| match one {
        Sent::Told { knows, .. } => *knows,
        Sent::Part => None,
    })
}

/// #10619: no chat is said to be known before the home said it takes masks, nor before those it
/// relies on are there; and where nothing changed the word alone is said.
#[cfg(unix)]
#[test]
fn a_home_is_told_a_chat_is_known_only_after_its_masks_and_with_the_word() {
    let (_dir, _planes, held, _session) = a_held_chat();
    let (home, sent) = a_home_that_takes_masks(0, Vec::new());
    let (mut said, mut unknown) = (Said::default(), Unknown::default());

    assert!(home.tell(&held, &mut said, &mut unknown));

    {
        let sent = sent.lock().unwrap();
        let first = Sent::Told {
            knows: Some(false),
            word: false,
        };
        assert_eq!(sent.first(), Some(&first));
        let known = Sent::Told {
            knows: Some(true),
            word: true,
        };
        assert_eq!(sent.last(), Some(&known));
        assert!(
            sent[1..sent.len() - 1].iter().all(|one| *one == Sent::Part),
            "{sent:?}"
        );
    }
    sent.lock().unwrap().clear();
    assert!(home.tell(&held, &mut said, &mut unknown));
    let word_alone = Sent::Told {
        knows: None,
        word: true,
    };
    let sent = sent.lock().unwrap();
    assert_eq!(sent.last(), Some(&word_alone));
    assert!(sent.iter().all(|one| *one
        != Sent::Told {
            knows: Some(true),
            word: true
        }));
    held.chats().end_all();
}

#[cfg(unix)]
#[test]
fn a_chat_from_before_its_home_began_or_that_the_home_names_is_never_said_to_be_known() {
    let (_dir, _planes, held, session) = a_held_chat();
    let id = held.chats().id_of(session);
    let its = id.as_deref().and_then(purlis_core::eventlog::written_at_ms);
    let began = its.expect("its id says when it began");

    assert_eq!(last_told_of(&held, began - 1, Vec::new()), Some(true));
    assert_eq!(last_told_of(&held, began, Vec::new()), Some(false));

    let named = vec![(session, id)];
    assert_eq!(last_told_of(&held, began - 1, named), Some(false));
    // What this window does not mask, no phone reads.
    assert!(held.chats().may_repeat_one_not_masked(session));
    let by_number = vec![(session, None)];
    assert_eq!(last_told_of(&held, began - 1, by_number), Some(false));
    // What one home named stays so for the next one, and for the chat that goes on from it.
    let mut unknown = Unknown {
        for_good: BTreeSet::from([(session + 1, Some("01J9CHAT000000000000000000".to_owned()))]),
        ..Unknown::default()
    };
    held.chats()
        .resumed_from_for_tests(session, "01J9CHAT000000000000000000");
    let (home, sent) = a_home_that_takes_masks(0, Vec::new());
    assert!(home.tell(&held, &mut Said::default(), &mut unknown));
    let known = |one: &Sent| {
        matches!(
            one,
            Sent::Told {
                knows: Some(true),
                ..
            }
        )
    };
    assert!(!sent.lock().unwrap().iter().any(known));
    held.chats().end_all();
}

/// #10585: the person's word lets phones be shown a chat, and says nothing of what the masks know.
#[cfg(unix)]
#[test]
fn a_chat_the_person_lets_phones_be_shown_is_not_said_to_be_known_for_that() {
    let (_dir, _planes, held, session) = a_held_chat();
    let id = held.chats().id_of(session).expect("it has an id");
    let began = purlis_core::eventlog::written_at_ms(&id).expect("its id says when it began");
    assert_eq!(last_told_of(&held, began, Vec::new()), Some(false));

    assert!(held.chats().show_on_phones_whole(session, &id));

    assert_eq!(held.chats().shown_whole_by(session), Some(id));
    assert_eq!(last_told_of(&held, began, Vec::new()), Some(false));
    held.chats().end_all();
}

#[cfg(unix)]
#[test]
fn a_window_that_refused_a_value_never_says_its_home_has_them_all() {
    let (_dir, _planes, held, session) = a_held_chat();
    let (home, sent) = a_home_that_takes_masks(0, Vec::new());
    let (mut said, mut unknown) = (Said::default(), Unknown::default());
    assert!(home.tell(&held, &mut said, &mut unknown));
    assert!(sent.lock().unwrap().iter().any(says_a_word));
    sent.lock().unwrap().clear();

    let mut says_so_after = |chat: u32, value: &str, kept_at_home: Option<u64>| {
        let read = purlis_core::hookwire::VaultValueReadAsk {
            chat,
            value: value.to_owned(),
            kept_at_home,
        };
        let answer = crate::vaults::value_read_in_chat(&held, &read);
        assert!(matches!(answer, Answer::No { .. }), "{answer:?}");
        assert!(home.tell(&held, &mut said, &mut unknown));
        let sent = std::mem::take(&mut *sent.lock().unwrap());
        sent.iter().any(says_a_word)
    };

    // One its home masks is known there, also where its chat has just closed.
    let closed = session + 1;
    assert!(says_so_after(
        closed,
        "read-as-its-chat-closed-Yk4",
        Some(0)
    ));
    assert!(!says_so_after(session, "", None));
    held.chats().end_all();
}

/// #10619: a value this window refused and one home alone keeps is known to nobody once that home has
/// gone, and a chat that began after may have been handed it.
#[cfg(unix)]
#[test]
fn a_value_only_a_home_that_has_gone_kept_is_one_nobody_knows() {
    let refuses = |held: &Held, home: u64| {
        let read = purlis_core::hookwire::VaultValueReadAsk {
            chat: 999,
            value: "kept-by-one-home-alone-Zt5".to_owned(),
            kept_at_home: Some(home),
        };
        let answer = crate::vaults::value_read_in_chat(held, &read);
        assert!(matches!(answer, Answer::No { .. }), "{answer:?}");
    };
    // What a home that began at `since` is sent as this window comes to it, by a link of its own.
    let comes_to = |held: &Held, since: u64| {
        let (home, sent) = a_home_that_takes_masks(since, Vec::new());
        assert!(home.tell(held, &mut Said::default(), &mut Unknown::default()));
        let sent = sent.lock().unwrap().clone();
        assert!(!sent.is_empty(), "it is told of the chats");
        sent
    };
    let is_of_the_masks = |one: &Sent| *one == Sent::Part || says_a_word(one);

    let (_dir, _planes, held, _session) = a_held_chat();
    assert!(comes_to(&held, 4).iter().any(says_a_word));
    refuses(&held, 4);
    assert!(held.values_told().kept_all());
    assert!(comes_to(&held, 4).iter().any(says_a_word), "the same home");

    let sent = comes_to(&held, 5);

    assert!(!held.values_told().kept_all());
    assert!(!sent.iter().any(is_of_the_masks), "{sent:?}");
    assert!(!comes_to(&held, 4).iter().any(is_of_the_masks), "for good");
    held.chats().end_all();

    // A line of the home that has gone is heard only once the next is there.
    let (_dir, _planes, held, _session) = a_held_chat();
    assert!(comes_to(&held, 5).iter().any(says_a_word));
    refuses(&held, 4);
    assert!(!held.values_told().kept_all());
    held.chats().end_all();
}

/// #10619: what this window does not know, it does not know either once the project is opened again.
#[cfg(unix)]
#[test]
fn a_value_refused_is_one_nobody_knows_still_once_its_project_is_opened_again() {
    let refuses = |held: &Held, kept_at_home: Option<u64>| {
        let read = purlis_core::hookwire::VaultValueReadAsk {
            chat: 999,
            value: "read-before-it-is-opened-again-Wn6".to_owned(),
            kept_at_home,
        };
        let answer = crate::vaults::value_read_in_chat(held, &read);
        assert!(matches!(answer, Answer::No { .. }), "{answer:?}");
    };
    // Whether a home that began at `since` is given the masks and the word, as this window comes to it.
    let is_given_all_by = |held: &Held, since: u64| {
        let (home, sent) = a_home_that_takes_masks(since, Vec::new());
        assert!(home.tell(held, &mut Said::default(), &mut Unknown::default()));
        let sent = sent.lock().unwrap().clone();
        assert!(!sent.is_empty(), "it is told of the chats");
        let gives = |one: &Sent| *one == Sent::Part || says_a_word(one);
        let is_any = sent.iter().any(gives);
        assert!(is_any || sent.iter().all(|one| !knows_all(one)), "{sent:?}");
        is_any
    };
    // A project of the same window beside it.
    let beside = tempfile::tempdir().unwrap();
    std::fs::write(beside.path().join(purlis_core::plane::MANIFEST), "").unwrap();

    for (kept_at_home, by_the_same, by_another) in [(None, false, false), (Some(4), true, false)] {
        let (_dir, planes, held, _session) = a_held_chat();
        let other = planes.held(&planes.open(beside.path())).expect("held");
        let root = held.root().to_path_buf();
        let again = || {
            planes.close(&PlaneId::for_tests(&root)).expect("it closes");
            planes.held(&planes.open(&root)).expect("held")
        };
        assert!(is_given_all_by(&held, 4));
        let held = again();
        assert!(is_given_all_by(&held, 4), "nothing was refused");

        refuses(&held, kept_at_home);
        let held = again();

        assert_eq!(is_given_all_by(&held, 4), by_the_same, "{kept_at_home:?}");
        assert_eq!(is_given_all_by(&held, 5), by_another, "{kept_at_home:?}");
        assert!(is_given_all_by(&other, 4), "{kept_at_home:?}: beside it");
        held.chats().end_all();
        planes
            .close(&PlaneId::for_tests(beside.path()))
            .expect("it closes");
    }
}

/// #10619: a chat is marked by its number alone until its id is known, which may be after its project was
/// opened again.
#[cfg(unix)]
#[test]
fn a_chat_marked_by_its_number_alone_is_marked_still_once_its_project_is_opened_again() {
    let (_dir, planes, held, session) = a_held_chat();
    let id = held.chats().id_of(session).expect("it has an id");
    held.chats().handed_one_not_masked(999, None);
    held.chats().handed_one_not_masked(session, None);
    let root = held.root().to_path_buf();

    planes.close(&PlaneId::for_tests(&root)).expect("it closes");
    let held = planes.held(&planes.open(&root)).expect("held");

    assert!(seen::is_marked(&id));
    assert!(held.chats().may_repeat_one_not_masked(999));
    let [its_own, another] = std::array::from_fn(|_| purlis_core::reopen::mint());
    held.chats().is_known_by(999, &its_own);
    assert!(seen::is_marked(&its_own));
    // The number of the one with an id may be given to another.
    held.chats().is_known_by(session, &another);
    assert!(!seen::is_marked(&another));
    held.chats().end_all();
}

/// #10619: a home that takes masks is told the word again well within the time it relies on it.
#[cfg(unix)]
#[test]
fn a_window_with_nothing_to_tell_says_its_word_again_every_three_seconds() {
    let (_dir, _planes, held, _session) = a_held_chat();
    let (home, sent) = a_home_that_takes_masks(0, Vec::new());
    let home = Arc::new(home);
    let start = std::time::Instant::now();
    let said_by_now = |many: usize| loop {
        let words = sent
            .lock()
            .unwrap()
            .iter()
            .filter(|one| says_a_word(one))
            .count();
        if words >= many {
            return words;
        }
        assert!(start.elapsed() < Duration::from_secs(20), "{words} words");
        std::thread::sleep(Duration::from_millis(20));
    };
    home.follows(Arc::downgrade(&held));
    let first = said_by_now(1);
    let since = std::time::Instant::now();

    said_by_now(first + 2);

    let took = since.elapsed();
    let relied_on = purlis_core::decider::word::A_WORD_STANDS_FOR;
    assert!(took < relied_on, "two more in {took:?}");
    held.chats().end_all();
}

#[cfg(unix)]
fn knows_all(one: &Sent) -> bool {
    matches!(
        one,
        Sent::Told {
            knows: Some(true),
            ..
        }
    )
}

#[cfg(unix)]
fn says_a_word(one: &Sent) -> bool {
    matches!(one, Sent::Told { word: true, .. })
}

#[cfg(unix)]
#[test]
fn a_chat_the_home_says_is_unattended_is_lowered_here_and_on_its_record() {
    let (_dir, _planes, held, session) = a_held_chat();
    told_that(&held, vec![(session, held.chats().id_of(session))]);
    let fact = held.chats().attendance_of(session).expect("its fact");
    assert!(fact.unattended());
    let record = held.chats().record();
    assert!(
        record.chats.iter().all(|chat| chat.unattended),
        "{record:?}"
    );
    held.chats().end_all();
}

#[cfg(unix)]
#[test]
fn another_chat_of_the_number_the_home_named_is_not_lowered() {
    let (_dir, _planes, held, session) = a_held_chat();
    told_that(&held, vec![(session, Some("another chat".to_owned()))]);
    let fact = held.chats().attendance_of(session).expect("its fact");
    assert!(!fact.unattended());
    held.chats().end_all();
}

/// The host this app starts, not one a test composes, is what is asked here: without its decider
/// it answers `null` to a window that tells it of its chats.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn the_desktops_own_host_is_given_the_decider() {
    use purlis_session_protocol::auth::{Credentials, Scope};
    use purlis_session_protocol::link;
    use purlis_session_protocol::session::{self, Answer, Client, Command};

    let folder = tempfile::tempdir().expect("the host's folder");
    let project = tempfile::tempdir().expect("a project");
    std::fs::create_dir(folder.path().join("host")).expect("its own folder");
    let place = purlis_host::Place::at(folder.path().join("host.sock"), folder.path().join("host"));
    let log = purlis_core::hookchannel::EventLog::opening(|| {
        Err(std::io::Error::other("a test keeps no event log"))
    });
    let hosting = crate::hosting_in(&place, log, None);

    let held = Credentials::mint().expect("credentials");
    let (a, b) = tokio::io::duplex(1 << 20);
    let (client, served) = tokio::join!(
        link::connect(
            a,
            session::speaks(),
            Scope::LocalUi,
            held.of(Scope::LocalUi)
        ),
        link::serve_any(b, session::speaks(), &held)
    );
    tokio::spawn(session::serve(served.expect("served"), hosting, None));
    let window = Client::new(client.expect("linked")).0;
    let id = "01J9PRJCT00000000000000000";
    window
        .hold_project(id, project.path().to_str().expect("a path"))
        .await
        .expect("held");
    let answered = window
        .call(Command::TellHome {
            project: id.to_owned(),
            facts: serde_json::to_value(Telling {
                whole: true,
                ..Telling::default()
            })
            .expect("a telling"),
            masks: None,
        })
        .await
        .expect("told");
    let Answer::HomeHolds(holds) = answered else {
        panic!("not what the home holds: {answered:?}");
    };
    let holds: HomeHolds = serde_json::from_value(holds).expect("this host decides");
    // It is purlis's app, so it takes what this window masks (#10619).
    assert!(holds.since.is_some());
    // It can carry a stop out (#2226), and has none under way.
    let stops = holds.stops.as_ref().expect("it carries stops out");
    assert!(!stops.home.is_empty());
    let stops = purlis_core::decider::StopsHere {
        home: stops.home.clone(),
        ..Default::default()
    };
    let expected = HomeHolds {
        lines_ended: Some(0),
        since: holds.since,
        stops: Some(stops),
        ..HomeHolds::default()
    };
    assert_eq!(holds, expected);
}

/// A report that was kept is judged by what the home says of its chat, so not before the home it is
/// held at now has answered, though the one before it answers late; nor where there was none to answer
/// before it.
#[cfg(unix)]
#[test]
fn a_kept_report_is_one_of_a_chat_not_known_until_the_home_it_is_held_at_has_answered() {
    let (_dir, _planes, held, session) = a_held_chat();
    let id = held.chats().id_of(session).expect("it has an id");
    let whose = purlis_core::handback::Whose::Chat(id);
    let reader = std::cell::Cell::new(900);
    // Whether a new chat that is handed that one's report waits to be judged by it.
    let waits = || {
        reader.set(reader.get() + 1);
        held.chats()
            .is_handed_a_kept_report(&whose, reader.get(), None)
    };
    let home = Arc::new(HomeTold::default());
    home.state().held = Arc::downgrade(&held);
    assert!(!waits(), "no home was asked for");

    home.is_awaited();
    assert!(waits());
    // The one it was held at before answers late: not the one waited for.
    let answers = || -> Teller { Arc::new(|_, _| Ok(HomeHolds::default())) };
    let (mut said, mut unknown) = (Said::default(), Unknown::default());
    home.tell_through(answers(), has_no_list());
    home.is_awaited();
    assert!(home.tell(&held, &mut said, &mut unknown));
    assert!(waits(), "another is waited for");
    home.tell_through(answers(), has_no_list());
    assert!(home.tell(&held, &mut said, &mut unknown));
    assert!(!waits());

    home.is_awaited();
    assert!(waits());
    home.is_none();
    assert!(home.tell(&held, &mut said, &mut unknown));
    assert!(!waits());
    // What was said of the host before says nothing of the next.
    home.is_awaited();
    assert!(home.tell(&held, &mut said, &mut unknown));
    assert!(waits());
    held.chats().end_all();
}

/// Those that had a report from the home are judged while it is still waited for, so what they left for
/// others is one of a chat not known until each of them is marked. A home from before judges none.
#[cfg(unix)]
#[test]
fn the_wait_for_a_home_ends_only_once_the_chats_that_had_its_reports_are_judged() {
    let (_dir, _planes, held, session) = a_held_chat();
    let whose = purlis_core::handback::Whose::Chat(held.chats().id_of(session).expect("an id"));
    let reader = std::cell::Cell::new(900);
    let is_marked = || {
        reader.set(reader.get() + 1);
        held.chats()
            .is_handed_a_kept_report(&whose, reader.get(), None)
    };
    let home = HomeTold::default();
    home.state().held = Arc::downgrade(&held);
    home.is_awaited();

    let hears = |of: u64, gives: &dyn Fn(&Held)| {
        home.is_heard(&held, BTreeSet::new(), |state| of >= state.awaited, gives);
    };
    hears(0, &|_| panic!("not the one waited for"));
    assert!(is_marked());

    let was_judged = std::cell::Cell::new(false);
    hears(1, &|_| {
        assert!(is_marked(), "waited for still");
        was_judged.set(true);
    });
    assert!(was_judged.get());
    assert!(!is_marked());

    // Another is waited for as they are judged: the wait for that one goes on.
    hears(1, &|_| {
        home.state().next = 1;
        home.is_awaited();
    });
    assert!(is_marked());
    held.chats().end_all();
}

/// The link to the home drops: what it knows is waited for at once, and by no home that told since.
#[cfg(unix)]
#[test]
fn the_next_home_is_waited_for_from_the_moment_the_link_to_the_last_one_ends() {
    let (_dir, _planes, held, session) = a_held_chat();
    let home = HomeTold::default();
    home.state().held = Arc::downgrade(&held);
    let heard =
        |of: u64| home.is_heard(&held, BTreeSet::new(), |state| of >= state.awaited, |_| {});
    let is_read = || !held.chats().may_repeat_one_not_masked(session);
    home.is_awaited();
    home.state().next = 1;
    heard(1);
    assert!(is_read());

    home.is_gone(0);
    assert!(is_read(), "another holds the project by now");
    home.is_gone(home.number());
    assert!(!is_read());
    heard(1);
    assert!(!is_read(), "a late answer of the one that is gone");
    home.state().next = 2;
    heard(2);
    assert!(is_read());
    held.chats().end_all();
}

/// What the home settled is the window's once it was taken over here, and the home is told so by
/// its id: never of a chat that has the number alone.
#[cfg(unix)]
#[test]
fn the_home_is_told_which_of_what_it_settled_this_window_took_over() {
    let (_dir, _planes, held, session) = a_held_chat();
    let its = held.chats().id_of(session);
    let another = Some("another chat".to_owned());
    let wrote = |settlement: &str, id: &Option<String>| WroteRecord {
        settlement: settlement.to_owned(),
        chat: session,
        id: id.clone(),
        path: "workspaces/none/record.md".to_owned(),
        smart_closing: false,
    };
    let settled = |settlement: &str, id: &Option<String>| Settled {
        chat: session,
        id: id.clone(),
        settlement: settlement.to_owned(),
        owes: purlis_core::reopen::Owed::Sent,
    };
    let holds = HomeHolds {
        wrote: vec![wrote("wrote-its", &its), wrote("wrote-another", &another)],
        settled: vec![settled("its", &its), settled("another", &another)],
        ..HomeHolds::default()
    };
    let tellings = Arc::new(Mutex::new(Vec::<Telling>::new()));
    let home = HomeTold::default();
    home.tell_through(
        Arc::new({
            let tellings = Arc::clone(&tellings);
            move |telling, _| {
                let mut tellings = tellings.lock().unwrap();
                tellings.push(telling);
                // The second is lost: the window says it again.
                match tellings.len() {
                    1 => Ok(holds.clone()),
                    2 => Err("its link ended".to_owned()),
                    _ => Ok(HomeHolds::default()),
                }
            }
        }),
        has_no_list(),
    );
    let (mut said, mut unknown) = (Said::default(), Unknown::default());
    assert!(home.tell(&held, &mut said, &mut unknown));
    assert!(!home.tell(&held, &mut said, &mut unknown));
    assert!(home.tell(&held, &mut said, &mut unknown));
    home.tell(&held, &mut said, &mut unknown);

    let tellings = tellings.lock().unwrap();
    assert!(tellings[0].knows.is_empty());
    assert_eq!(tellings[1].knows, ["its", "wrote-its"]);
    assert_eq!(tellings[2].knows, ["its", "wrote-its"]);
    assert!(tellings.iter().skip(3).all(|one| one.knows.is_empty()));
    held.chats().end_all();
}

#[cfg(unix)]
#[test]
fn a_window_told_that_a_record_is_being_written_tells_every_chat_again() {
    let (_dir, _planes, held, _session) = a_held_chat();
    let whole = Arc::new(Mutex::new(Vec::new()));
    let home = HomeTold::default();
    home.tell_through(
        Arc::new({
            let whole = Arc::clone(&whole);
            move |telling: Telling, _| {
                let mut whole = whole.lock().unwrap();
                whole.push(telling.whole);
                Ok(HomeHolds {
                    writing: whole.len() == 1,
                    ..HomeHolds::default()
                })
            }
        }),
        has_no_list(),
    );
    let (mut said, mut unknown) = (Said::default(), Unknown::default());

    assert!(
        !home.tell(&held, &mut said, &mut unknown),
        "it is told again in a moment"
    );
    assert!(home.tell(&held, &mut said, &mut unknown));

    assert_eq!(*whole.lock().unwrap(), [true, true]);
    held.chats().end_all();
}

/// A home that writes a record is told every chat again, and keeps what it was given to mask.
#[cfg(unix)]
#[test]
fn a_home_that_writes_a_record_keeps_the_masks_it_was_given() {
    let (_dir, _planes, held, _session) = a_held_chat();
    let sent = Arc::new(Mutex::new(Vec::new()));
    let home = HomeTold::default();
    home.tell_through(
        Arc::new({
            let sent = Arc::clone(&sent);
            let words = std::sync::atomic::AtomicUsize::new(0);
            move |telling: Telling, part| {
                let word = telling.word.is_some();
                let told = (part.is_some(), telling.whole, word);
                sent.lock().unwrap().push(told);
                // As it is told the first word alone.
                let writing = word && words.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0;
                Ok(HomeHolds {
                    lines_ended: Some(0),
                    since: Some(0),
                    writing,
                    ..HomeHolds::default()
                })
            }
        }),
        has_no_list(),
    );
    let (mut said, mut unknown) = (Said::default(), Unknown::default());
    assert!(!home.tell(&held, &mut said, &mut unknown));
    assert!(sent.lock().unwrap().iter().any(|(part, _, _)| *part));
    sent.lock().unwrap().clear();

    assert!(home.tell(&held, &mut said, &mut unknown));

    // No part of the masks again: every chat and the word, in one telling.
    assert_eq!(*sent.lock().unwrap(), [(false, true, true)]);
    held.chats().end_all();
}
