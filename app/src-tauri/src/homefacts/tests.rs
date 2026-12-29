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
    home.tell_through(Arc::new(move |_| {
        Ok(HomeHolds {
            unattended: unattended.clone(),
            ..HomeHolds::default()
        })
    }));
    assert!(home.tell(held, &mut Said::default()), "the home was told");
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
        })
        .await
        .expect("told");
    let Answer::HomeHolds(holds) = answered else {
        panic!("not what the home holds: {answered:?}");
    };
    let holds: HomeHolds = serde_json::from_value(holds).expect("this host decides");
    assert_eq!(holds, HomeHolds::default());
}

/// What the home settled is the window's once it was taken over here, and the home is told so by
/// its id: never of a chat that has the number alone.
#[cfg(unix)]
#[test]
fn the_home_is_told_which_of_what_it_settled_this_window_took_over() {
    use purlis_core::decider::{Settled, WroteRecord};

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
        move |telling| {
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
    let mut said = Said::default();
    assert!(home.tell(&held, &mut said));
    assert!(!home.tell(&held, &mut said));
    assert!(home.tell(&held, &mut said));
    home.tell(&held, &mut said);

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
        move |telling: Telling| {
            let mut whole = whole.lock().unwrap();
            whole.push(telling.whole);
            Ok(HomeHolds {
                writing: whole.len() == 1,
                ..HomeHolds::default()
            })
        }
    }));
    let mut said = Said::default();

    assert!(!home.tell(&held, &mut said), "it is told again in a moment");
    assert!(home.tell(&held, &mut said));

    assert_eq!(*whole.lock().unwrap(), [true, true]);
    held.chats().end_all();
}
