// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A chat's asks, held by the session host (#9756, ADR 0135 as it applies to asks), over the
//! session protocol on in-memory links: the window gives them, another client reads and answers
//! one, the window carries the answer out, and a second answer is told who was first.
//!
//! No chat runs in these hosts: as for a runner's chat, whose ask this machine's host holds
//! though its program runs elsewhere, an ask is the window's word and no program's.

#![cfg(unix)]

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use purlis_host::standin::StandIns;
use purlis_host::{Compose, Hosting, ToCompose};
use purlis_session_protocol::asks::{
    AnswerOnce, AnswerToCarry, AskAnswered, AskChoice, AskCursor, AskMoved, AskOutcome, AskShown,
    AsksSnapshot, OutcomeClass,
};
use purlis_session_protocol::auth::{Credentials, Scope};
use purlis_session_protocol::link;
use purlis_session_protocol::session::{self, Client, Events, Pushed, Since, Told};
use purlis_terminal::session::Spec;
use tokio::io::duplex;

const PROJECT: &str = "01J9PRJCT00000000000000000";
const PATIENCE: Duration = Duration::from_secs(5);
const CHAT: u32 = 3;

static HELD: std::sync::LazyLock<Credentials> =
    std::sync::LazyLock::new(|| Credentials::mint().unwrap());

async fn linked(host: &Hosting, scope: Scope) -> (Arc<Client>, Events) {
    let (ours, theirs) = duplex(1 << 16);
    let (linked, served) = tokio::join!(
        link::connect(ours, session::speaks(), scope, HELD.of(scope)),
        link::serve_any(theirs, session::speaks(), &HELD),
    );
    tokio::spawn(session::serve(served.unwrap(), host.clone(), None));
    let (client, _views, events) = Client::new(linked.unwrap());
    client.subscribe(Since::new()).await.unwrap();
    (Arc::new(client), events)
}

struct Echoes;

impl Compose for Echoes {
    fn compose(&self, starting: &ToCompose<'_>) -> Result<Spec, String> {
        Ok(Spec::new("/bin/echo", starting.size))
    }
}

fn host_in(folder: &Path) -> Hosting {
    Hosting::running_with_its_switch_in(folder, Echoes, StandIns::default())
}

fn an_ask(ask: &str) -> AskShown {
    let choice = |id: &str, allows| AskChoice {
        id: id.into(),
        label: id.into(),
        allows,
        in_the_window: false,
    };
    AskShown {
        ask: ask.into(),
        chat: CHAT,
        chain: Vec::new(),
        says: "Run a command: ls".into(),
        choices: vec![choice("allow", true), choice("deny", false)],
        risk: None,
        since: None,
        expires: None,
        timed_out: None,
        elicits_a_secret: false,
    }
}

/// A window that holds the project and gave the host ask `A`.
async fn a_window(host: &Hosting, at: &Path) -> (Arc<Client>, Events) {
    let (window, events) = linked(host, Scope::LocalUi).await;
    window
        .hold_project(PROJECT, at.to_str().unwrap())
        .await
        .unwrap();
    let held = window.hold_asks(PROJECT, vec![an_ask("A")]).await.unwrap();
    assert_eq!(held.asks.len(), 1);
    (window, events)
}

async fn next_of<T>(events: &mut Events, pick: impl Fn(Pushed) -> Option<T>) -> T {
    loop {
        match tokio::time::timeout(PATIENCE, events.recv()).await {
            Ok(Some(Told::Pushed(pushed))) => {
                if let Some(picked) = pick(pushed) {
                    return picked;
                }
            }
            Ok(Some(_)) => {}
            other => panic!("nothing of an ask came: {other:?}"),
        }
    }
}

async fn read(client: &Client, events: &mut Events) -> AsksSnapshot {
    client.follow_asks(None).await.unwrap();
    next_of(events, |pushed| match pushed {
        Pushed::Asks(snapshot) => Some(snapshot),
        _ => None,
    })
    .await
}

async fn to_carry(events: &mut Events) -> AnswerToCarry {
    next_of(events, |pushed| match pushed {
        Pushed::CarryAnswer(answer) => Some(answer),
        _ => None,
    })
    .await
}

fn once(snapshot: &AsksSnapshot, action: &str) -> AnswerOnce {
    AnswerOnce {
        action: action.into(),
        store: snapshot.store.clone(),
        project: PROJECT.into(),
        digest: snapshot.asks[0].digest.clone(),
        seen_at: snapshot.now,
    }
}

const FIRST: &str = "01JB2Z3V5K7M9P1R3T5W7Y9A1C";
const SECOND: &str = "01JB2Z3V5K7M9P1R3T5W7Y9A1D";

/// `client` answers `allow`, and the window carries it out.
async fn answered(
    client: &Arc<Client>,
    window: &Client,
    told: &mut Events,
    once: AnswerOnce,
) -> AskAnswered {
    let answering = {
        let client = Arc::clone(client);
        tokio::spawn(async move { client.answer_once(CHAT, "A", "allow", once).await })
    };
    let carry = to_carry(told).await;
    assert_eq!(
        (carry.chat, carry.ask.as_str(), carry.answer.as_str()),
        (CHAT, "A", "allow")
    );
    window
        .answer_carried(carry.question, AskOutcome::Done {})
        .await
        .unwrap();
    answering.await.unwrap().unwrap()
}

#[tokio::test]
async fn another_client_reads_an_ask_answers_it_and_sees_it_close_naming_who_answered() {
    let (folder, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let host = host_in(folder.path());
    let (window, mut told) = a_window(&host, project.path()).await;
    let (shell, mut heard) = linked(&host, Scope::Approval).await;
    let snapshot = read(&shell, &mut heard).await;
    assert_eq!(snapshot.asks[0].shown.says, "Run a command: ls");

    let answer = answered(&shell, &window, &mut told, once(&snapshot, FIRST)).await;

    assert_eq!(answer.class, OutcomeClass::Done);
    let closed = next_of(&mut heard, |pushed| match pushed {
        Pushed::AskChanged(change) => Some(change),
        _ => None,
    })
    .await;
    assert_eq!(closed.revision, snapshot.revision + 1);
    assert_eq!(
        closed.moved,
        AskMoved::Closed {
            project: PROJECT.into(),
            ask: "A".into(),
            by: Some("approval".into()),
        }
    );
}

#[tokio::test]
async fn the_window_answers_through_the_host_and_a_second_answer_is_told_it_was_first() {
    let (folder, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let host = host_in(folder.path());
    let (window, mut told) = a_window(&host, project.path()).await;
    let (shell, mut heard) = linked(&host, Scope::Approval).await;
    let snapshot = read(&shell, &mut heard).await;
    answered(&window, &window, &mut told, once(&snapshot, FIRST)).await;

    let second = shell
        .answer_once(CHAT, "A", "deny", once(&snapshot, SECOND))
        .await
        .unwrap();

    assert_eq!(second.class, OutcomeClass::NothingDone);
    assert_eq!(
        second.outcome,
        AskOutcome::AnsweredElsewhere {
            by: "local-ui".into()
        }
    );
}

#[tokio::test]
async fn the_same_answer_again_lands_once_also_for_a_host_started_again() {
    let (folder, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let host = host_in(folder.path());
    let (window, mut told) = a_window(&host, project.path()).await;
    let (shell, mut heard) = linked(&host, Scope::Approval).await;
    let snapshot = read(&shell, &mut heard).await;
    let once = once(&snapshot, FIRST);
    let first = answered(&shell, &window, &mut told, once.clone()).await;

    let again = shell
        .answer_once(CHAT, "A", "allow", once.clone())
        .await
        .unwrap();
    assert_eq!(again, first);

    let next = host_in(folder.path());
    let (shell, _heard) = linked(&next, Scope::Approval).await;
    let later = shell
        .answer_once(CHAT, "A", "allow", once.clone())
        .await
        .unwrap();
    assert_eq!(later, first);
    let reused = shell.answer_once(CHAT, "A", "deny", once).await.unwrap();
    assert!(
        matches!(reused.outcome, AskOutcome::Refused { .. }),
        "its id is not used for another answer: {reused:?}"
    );
}

#[tokio::test]
async fn an_answer_for_another_store_is_not_known_and_reaches_no_window() {
    let (folder, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let host = host_in(folder.path());
    let (_window, mut told) = a_window(&host, project.path()).await;
    let (shell, mut heard) = linked(&host, Scope::Approval).await;
    let snapshot = read(&shell, &mut heard).await;

    let answer = shell
        .answer_once(
            CHAT,
            "A",
            "allow",
            AnswerOnce {
                store: SECOND.into(),
                ..once(&snapshot, FIRST)
            },
        )
        .await
        .unwrap();

    assert_eq!(answer.class, OutcomeClass::NotKnown);
    assert!(
        tokio::time::timeout(Duration::from_millis(200), to_carry(&mut told))
            .await
            .is_err()
    );
}

#[tokio::test]
async fn a_window_that_goes_while_it_carries_an_answer_leaves_it_not_known() {
    let (folder, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let host = host_in(folder.path());
    let (window, mut told) = a_window(&host, project.path()).await;
    let (shell, mut heard) = linked(&host, Scope::Approval).await;
    let snapshot = read(&shell, &mut heard).await;
    let answering = {
        let (shell, once) = (Arc::clone(&shell), once(&snapshot, FIRST));
        tokio::spawn(async move { shell.answer_once(CHAT, "A", "allow", once).await })
    };
    to_carry(&mut told).await;

    drop((window, told));

    let answer = tokio::time::timeout(PATIENCE, answering).await.unwrap();
    assert_eq!(answer.unwrap().unwrap().class, OutcomeClass::NotKnown);
    let gone = read(&shell, &mut heard).await;
    assert!(gone.asks.is_empty(), "its asks went with it");
}

#[tokio::test]
async fn a_client_that_comes_back_is_sent_what_changed_since_its_cursor() {
    let (folder, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let host = host_in(folder.path());
    let (window, _told) = a_window(&host, project.path()).await;
    let (shell, mut heard) = linked(&host, Scope::Approval).await;
    let snapshot = read(&shell, &mut heard).await;
    drop((shell, heard));
    window
        .hold_asks(PROJECT, vec![an_ask("A"), an_ask("B")])
        .await
        .unwrap();

    let (shell, mut heard) = linked(&host, Scope::Approval).await;
    shell
        .follow_asks(Some(AskCursor {
            epoch: snapshot.epoch,
            revision: snapshot.revision,
        }))
        .await
        .unwrap();

    let change = next_of(&mut heard, |pushed| match pushed {
        Pushed::AskChanged(change) => Some(change),
        Pushed::Asks(_) => panic!("it was sent everything again"),
        _ => None,
    })
    .await;
    assert!(matches!(change.moved, AskMoved::Set(ask) if ask.shown.ask == "B"));
}

#[tokio::test]
async fn an_answer_that_names_nothing_it_was_given_on_is_refused_as_before() {
    let (folder, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let host = host_in(folder.path());
    let (_window, _told) = a_window(&host, project.path()).await;
    let (shell, _heard) = linked(&host, Scope::Approval).await;

    let refused = shell.answer("3", "A", "allow").await.unwrap_err();

    assert_eq!(
        refused.refusal().expect("a refusal").code,
        session::NO_SUCH_CHAT
    );
}

#[tokio::test]
async fn asks_of_a_project_the_window_does_not_hold_are_refused() {
    let folder = tempfile::tempdir().unwrap();
    let host = host_in(folder.path());
    let (window, _told) = linked(&host, Scope::LocalUi).await;

    let refused = window
        .hold_asks(PROJECT, vec![an_ask("A")])
        .await
        .unwrap_err();

    assert_eq!(
        refused.refusal().expect("a refusal").code,
        session::NO_SUCH_PROJECT
    );
}

#[tokio::test]
async fn a_refused_answer_sent_again_is_told_the_same_also_where_it_would_be_taken_now() {
    let (folder, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let host = host_in(folder.path());
    let (window, mut told) = a_window(&host, project.path()).await;
    let (shell, mut heard) = linked(&host, Scope::Approval).await;
    let snapshot = read(&shell, &mut heard).await;
    let for_b = AnswerOnce {
        digest: snapshot.asks[0].digest.clone(),
        ..once(&snapshot, FIRST)
    };
    let gone = shell
        .answer_once(CHAT, "B", "deny", for_b.clone())
        .await
        .unwrap();
    assert_eq!(gone.outcome, AskOutcome::Gone {});

    let held = window
        .hold_asks(PROJECT, vec![an_ask("A"), an_ask("B")])
        .await
        .unwrap();
    assert!(held.asks.iter().any(|one| one.ask == "B"));
    let again = shell.answer_once(CHAT, "B", "deny", for_b).await.unwrap();

    assert_eq!(again, gone);
    assert!(
        tokio::time::timeout(Duration::from_millis(200), to_carry(&mut told))
            .await
            .is_err(),
        "nothing is carried out for it"
    );
}

#[tokio::test]
async fn the_same_answer_twice_at_once_is_carried_out_once_and_both_are_told_so() {
    let (folder, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let host = host_in(folder.path());
    let (window, mut told) = a_window(&host, project.path()).await;
    let (shell, mut heard) = linked(&host, Scope::Approval).await;
    let (other, _others) = linked(&host, Scope::Approval).await;
    let once = once(&read(&shell, &mut heard).await, FIRST);
    let answering = [shell, other].map(|client| {
        let once = once.clone();
        tokio::spawn(async move { client.answer_once(CHAT, "A", "allow", once).await })
    });

    let carry = to_carry(&mut told).await;
    assert!(
        tokio::time::timeout(Duration::from_millis(200), to_carry(&mut told))
            .await
            .is_err(),
        "it is handed over once"
    );
    window
        .answer_carried(carry.question, AskOutcome::Done {})
        .await
        .unwrap();

    for one in answering {
        assert_eq!(one.await.unwrap().unwrap().outcome, AskOutcome::Done {});
    }
}

#[tokio::test]
async fn an_answer_told_another_was_first_may_be_sent_again_where_that_one_failed() {
    let (folder, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let host = host_in(folder.path());
    let (window, mut told) = a_window(&host, project.path()).await;
    let (shell, mut heard) = linked(&host, Scope::Approval).await;
    let snapshot = read(&shell, &mut heard).await;
    let first = {
        let (window, once) = (Arc::clone(&window), once(&snapshot, FIRST));
        tokio::spawn(async move { window.answer_once(CHAT, "A", "allow", once).await })
    };
    let carry = to_carry(&mut told).await;
    let second = once(&snapshot, SECOND);
    let meanwhile = shell
        .answer_once(CHAT, "A", "allow", second.clone())
        .await
        .unwrap();
    assert!(matches!(
        meanwhile.outcome,
        AskOutcome::AnsweredElsewhere { .. }
    ));
    let failed = AskOutcome::Refused { why: "no".into() };
    window
        .answer_carried(carry.question, failed.clone())
        .await
        .unwrap();
    assert_eq!(first.await.unwrap().unwrap().outcome, failed);

    let again = answered(&shell, &window, &mut told, second).await;

    assert_eq!(again.outcome, AskOutcome::Done {});
}
