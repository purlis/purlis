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
fn a_stop_that_cannot_be_told_is_tried_again_after_a_growing_time_a_minute_at_most() {
    let seconds = |wait: Option<Duration>| wait.map(|wait| wait.as_secs());
    let asks = Some(Duration::from_secs(2));
    let waits: Vec<Option<u64>> = (0..=9)
        .map(|failed| seconds(told_next_in(failed, None, asks)))
        .collect();
    assert_eq!(
        waits,
        [2, 1, 2, 4, 8, 16, 32, 60, 60, 60].map(Some).to_vec()
    );
    // With no stop to ask of, as before.
    assert_eq!(told_next_in(0, None, None), None);
    assert_eq!(seconds(told_next_in(5, None, None)), Some(16));
    assert_eq!(told_next_in(6, None, None), None);
    let again = Some(SAID_AGAIN_EVERY);
    assert_eq!(told_next_in(0, again, None), again);
    assert_eq!(told_next_in(6, again, None), again);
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
    told.tell_through(Arc::new(|_, _| Err("it is starting".to_owned())));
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

/// Tells `held`'s home, which answers that the chats in `unattended` are.
#[cfg(unix)]
fn told_that(held: &Held, unattended: Vec<(u32, Option<String>)>) {
    let home = HomeTold::default();
    home.tell_through(Arc::new(move |_, _| {
        Ok(HomeHolds {
            unattended: unattended.clone(),
            ..HomeHolds::default()
        })
    }));
    let told = home.tell(held, &mut Said::default(), &mut Unknown::new());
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
    home.tell_through(Arc::new({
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
    }));
    (home, sent)
}

/// What a home that began at `since` was last told of the one chat of `held`.
#[cfg(unix)]
fn last_told_of(held: &Held, since: u64, untaken: Vec<(u32, Option<String>)>) -> Option<bool> {
    let (home, sent) = a_home_that_takes_masks(since, untaken);
    assert!(home.tell(held, &mut Said::default(), &mut Unknown::new()));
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
    let (mut said, mut unknown) = (Said::default(), Unknown::new());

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
    let mut unknown = Unknown::from([(session + 1, Some("01J9CHAT000000000000000000".to_owned()))]);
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
    let (mut said, mut unknown) = (Said::default(), Unknown::new());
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
        assert!(home.tell(held, &mut Said::default(), &mut Unknown::new()));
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
/// held at now has answered; and at once where there is no home to answer.
#[cfg(unix)]
#[test]
fn a_kept_report_is_one_of_a_chat_not_known_until_the_home_it_is_held_at_has_answered() {
    let (_dir, _planes, held, session) = a_held_chat();
    let id = held.chats().id_of(session).expect("it has an id");
    let whose = purlis_core::handback::Whose::Chat(id);
    let reader = std::cell::Cell::new(900);
    // Whether a new chat that is handed that one's report counts as one that may repeat a value.
    let is_marked = || {
        reader.set(reader.get() + 1);
        held.chats()
            .is_handed_a_kept_report(&whose, reader.get(), None)
    };
    let home = Arc::new(HomeTold::default());
    home.state().held = Arc::downgrade(&held);
    assert!(!is_marked(), "no home was asked for");

    home.is_awaited();
    assert!(is_marked());
    // The one it was held at before answers late: not the one waited for.
    let answers = || -> Teller { Arc::new(|_, _| Ok(HomeHolds::default())) };
    let (mut said, mut unknown) = (Said::default(), Unknown::new());
    home.tell_through(answers());
    home.is_awaited();
    assert!(home.tell(&held, &mut said, &mut unknown));
    assert!(is_marked(), "another is waited for");
    home.tell_through(answers());
    assert!(home.tell(&held, &mut said, &mut unknown));
    // Judged by what is known of its chat again: an ordinary one, though others are marked.
    assert!(!is_marked());

    home.is_awaited();
    assert!(is_marked());
    home.is_none();
    assert!(!is_marked());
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

    home.ends_the_wait(&held, 0, |_| panic!("not the one waited for"));
    assert!(is_marked());

    let was_judged = std::cell::Cell::new(false);
    home.ends_the_wait(&held, 1, |_| {
        assert!(is_marked(), "waited for still");
        was_judged.set(true);
    });
    assert!(was_judged.get());
    assert!(!is_marked());

    // Another is waited for as they are judged: the wait for that one goes on.
    home.ends_the_wait(&held, 1, |_| {
        home.state().next = 1;
        home.is_awaited();
    });
    assert!(is_marked());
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
    home.tell_through(Arc::new({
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
    }));
    let (mut said, mut unknown) = (Said::default(), Unknown::new());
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
    home.tell_through(Arc::new({
        let whole = Arc::clone(&whole);
        move |telling: Telling, _| {
            let mut whole = whole.lock().unwrap();
            whole.push(telling.whole);
            Ok(HomeHolds {
                writing: whole.len() == 1,
                ..HomeHolds::default()
            })
        }
    }));
    let (mut said, mut unknown) = (Said::default(), Unknown::new());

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
    home.tell_through(Arc::new({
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
    }));
    let (mut said, mut unknown) = (Said::default(), Unknown::new());
    assert!(!home.tell(&held, &mut said, &mut unknown));
    assert!(sent.lock().unwrap().iter().any(|(part, _, _)| *part));
    sent.lock().unwrap().clear();

    assert!(home.tell(&held, &mut said, &mut unknown));

    // No part of the masks again: every chat and the word, in one telling.
    assert_eq!(*sent.lock().unwrap(), [(false, true, true)]);
    held.chats().end_all();
}
