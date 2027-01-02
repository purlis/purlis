// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A paired phone's client, run against the home's own end of a phone's link
//! (`purlis-session-protocol`'s `hostlink::phone::answer` and its admitted channel) and its own
//! version hello for the client protocol. The home's serving is played here, frame by frame, as
//! `purlis-host`'s `phones::serving` writes it, so the bytes on the link are the real ones'.

use std::time::{Duration, Instant};

use p256::ecdsa::{SigningKey, VerifyingKey};
use purlis_client_protocol::{
    Act, Acted, AskShown, Change, ChatShown, ChoiceShown, FinishedShown, FromClient, FromHome,
    Marks, Moved, Outcome, ProjectShown, Snapshot,
};
use purlis_session_protocol::hostlink::Liveness;
use purlis_session_protocol::version::{self, Speaks, Version};
use tokio::io::{AsyncRead, AsyncWrite, DuplexStream};

use super::*;
use crate::client::{Client, ClientEvent, ClientStep, LinkEnded, NotMade};
use crate::usage_data::Did;

const DEVICE: &str = "01JPHONE";
const STORE: &str = "01JSTORE";
const EPOCH: &str = "01JEPOCH";

fn device_key() -> SigningKey {
    SigningKey::from_slice(&[1; 32]).unwrap()
}

fn signing_key() -> SigningKey {
    SigningKey::from_slice(&[2; 32]).unwrap()
}

fn client(identity: &Identity) -> Arc<Client> {
    Client::new(
        HOME.into(),
        identity.key.public().as_bytes().to_vec(),
        "192.168.8.23".into(),
        47_810,
        Some(DEVICE.into()),
    )
    .unwrap()
}

fn ask(digest: &str) -> AskShown {
    AskShown {
        project: "p1".into(),
        ask: "a1".into(),
        chat: 3,
        digest: digest.into(),
        chain: vec!["Fix the build".into()],
        says: "Run cargo test in the repo".into(),
        choices: vec![
            ChoiceShown {
                id: "allow".into(),
                label: "Allow once".into(),
                allows: true,
            },
            ChoiceShown {
                id: "deny".into(),
                label: "Deny".into(),
                allows: false,
            },
        ],
        answer_on_your_computer: false,
        risk: None,
        since: Some(100),
        expires: None,
        timed_out: None,
        ask_chat: Some("c1".into()),
    }
}

fn chat() -> ChatShown {
    ChatShown {
        chat: "c1".into(),
        project: "p1".into(),
        number: Some(3),
        run: Some("r1".into()),
        state: "running".into(),
        turn: Some("t1".into()),
        name: None,
        project_name: None,
        ..ChatShown::default()
    }
}

fn snapshot(revision: u64) -> Snapshot {
    Snapshot {
        home: HOME.into(),
        store: STORE.into(),
        epoch: EPOCH.into(),
        revision,
        now: 1_000,
        chats: vec![chat()],
        asks: vec![ask("d1")],
        finished: Vec::new(),
        marks: Marks::default(),
        projects: Vec::new(),
        home_name: None,
        approves: None,
    }
}

/// The route's answer to the phone's request, naming the subprotocol it asked for.
fn upgraded_as_asked(request: &[u8]) -> Vec<u8> {
    let text = String::from_utf8(request.to_vec()).unwrap();
    let asked = text
        .lines()
        .find_map(|line| line.strip_prefix("Sec-WebSocket-Protocol: "))
        .unwrap()
        .to_owned();
    assert_eq!(asked, "purlis-phone.1", "a paired phone asks for its own link");
    let answer = String::from_utf8(upgraded(request)).unwrap();
    answer.replace("purlis-pair.1", &asked).into_bytes()
}

/// **The home's end, as far as letting the phone in**: the handshake, the device key's proof,
/// and the client protocol's hello. The stream inside, or none where the proof did not hold.
async fn let_in(
    home_end: DuplexStream,
    identity: &Identity,
) -> Option<impl AsyncRead + AsyncWrite + Unpin + use<>> {
    let_in_speaking(home_end, identity, 1).await
}

/// [`let_in`], by a home that speaks the client protocol up to `1.minor`.
async fn let_in_speaking(
    home_end: DuplexStream,
    identity: &Identity,
    minor: u16,
) -> Option<impl AsyncRead + AsyncWrite + Unpin + use<>> {
    let mut link = home_link::answer(home_end, identity, None).await.ok()?;
    let proof = link.heard().await.ok()?;
    let device = PhoneKey::read(
        VerifyingKey::from(&device_key())
            .to_sec1_point(true)
            .as_bytes(),
    )?;
    if !device.signed(&signed::link_bytes(link.hash()), &proof) {
        link.refuse("not proved").await;
        return None;
    }
    let (inside, _heard) = link.admit(Liveness::default()).await.ok()?;
    let speaks = Speaks::new([Version { major: 1, minor }]);
    let (_, io) = version::answer_to(inside, &speaks, purlis_client_protocol::MAGIC)
        .await
        .ok()?;
    Some(io)
}

async fn read_frame(io: &mut (impl AsyncRead + Unpin)) -> FromClient {
    let length = io.read_u32().await.unwrap();
    let mut frame = vec![0u8; usize::try_from(length).unwrap()];
    io.read_exact(&mut frame).await.unwrap();
    serde_json::from_slice(&frame).unwrap()
}

async fn write_frame(io: &mut (impl AsyncWrite + Unpin), said: &FromHome) {
    let body = serde_json::to_vec(said).unwrap();
    io.write_u32(u32::try_from(body.len()).unwrap())
        .await
        .unwrap();
    io.write_all(&body).await.unwrap();
}

/// **Plays the phone's connection**: hands the client what the home sent, and the home what the
/// client sends, signing with the device key when asked, until `enough` holds of what was seen
/// or the home closes. What was seen, in order.
async fn carry(
    client: &Client,
    home: &mut DuplexStream,
    mut step: ClientStep,
    enough: impl Fn(&[ClientEvent]) -> bool,
) -> Vec<ClientEvent> {
    let mut seen = Vec::new();
    loop {
        for (_, payload) in from_phone(&step.send) {
            let _ = home.write_all(&payload).await;
        }
        let mut next = None;
        for event in std::mem::take(&mut step.events) {
            if let ClientEvent::Sign { bytes } = &event {
                next = Some(client.prove(signed_by(&device_key(), bytes)));
            }
            seen.push(event);
        }
        if let Some(proved) = next {
            step = proved;
            continue;
        }
        if enough(&seen) {
            return seen;
        }
        let mut read = vec![0u8; 70_000];
        let length = tokio::time::timeout(Duration::from_secs(10), home.read(&mut read))
            .await
            .expect("the home said something")
            .unwrap();
        if length == 0 {
            seen.push(ClientEvent::Ended {
                why: client.closed(),
            });
            return seen;
        }
        step = client.heard(from_home(OpCode::Data(Data::Binary), true, &read[..length]));
    }
}

/// A new connection of `client`'s, upgraded.
fn connected(client: &Client) -> ClientStep {
    let request = client.connect(vec![5; 32]).unwrap();
    client.heard(upgraded_as_asked(&request))
}

fn linked(seen: &[ClientEvent]) -> bool {
    seen.iter().any(|event| matches!(event, ClientEvent::Linked))
}

fn last_shown(seen: &[ClientEvent]) -> Option<Snapshot> {
    seen.iter().rev().find_map(|event| match event {
        ClientEvent::Shown { snapshot } => Some(serde_json::from_str(snapshot).unwrap()),
        _ => None,
    })
}

fn acted_of(seen: &[ClientEvent]) -> Option<(String, Acted)> {
    seen.iter().find_map(|event| match event {
        ClientEvent::Acted { action, acted } => {
            Some((action.clone(), serde_json::from_str(acted).unwrap()))
        }
        _ => None,
    })
}

fn deny() -> String {
    serde_json::json!({ "answer": {
        "project": "p1", "chat": 3, "ask": "a1", "digest": "d1", "answer": "deny"
    }})
    .to_string()
}

fn allow() -> String {
    serde_json::json!({ "answer": {
        "project": "p1", "chat": 3, "ask": "a1", "digest": "d1", "answer": "allow"
    }})
    .to_string()
}

#[tokio::test]
async fn a_paired_phone_links_to_the_homes_own_end_and_follows_what_it_shows() {
    let identity = Arc::new(home_identity());
    let client = client(&identity);
    let (mut phone_end, home_end) = tokio::io::duplex(1 << 17);
    let home_identity = identity.clone();
    let home = tokio::spawn(async move {
        let mut io = let_in(home_end, &home_identity).await.expect("proved");
        let FromClient::Follow(follow) = read_frame(&mut io).await else {
            panic!("the phone follows first");
        };
        assert_eq!(follow.since, None, "a phone that has read nothing asks for a snapshot");
        write_frame(&mut io, &FromHome::Snapshot(Box::new(snapshot(7)))).await;
        let mut changed = ask("d2");
        changed.says = "Run cargo build".into();
        let change = Change {
            epoch: EPOCH.into(),
            revision: 8,
            now: 1_010,
            moved: Moved::Ask(Box::new(changed)),
        };
        write_frame(&mut io, &FromHome::Change(Box::new(change))).await;
        io
    });
    let seen = carry(&client, &mut phone_end, connected(&client), |seen| {
        last_shown(seen).is_some_and(|shown| shown.revision == 8)
    })
    .await;
    assert!(linked(&seen), "{seen:?}");
    assert!(client.reached());
    let shown = last_shown(&seen).unwrap();
    assert_eq!(shown.asks.len(), 1, "a change sets the ask it names");
    assert_eq!(shown.asks[0].says, "Run cargo build");
    assert_eq!(shown.now, 1_010, "the home's time moves with each change");
    drop(home.await.unwrap());
}

#[tokio::test]
async fn finished_work_stays_newest_first_whatever_order_its_changes_come_in() {
    let identity = Arc::new(home_identity());
    let client = client(&identity);
    let (mut phone_end, home_end) = tokio::io::duplex(1 << 17);
    let home_identity = identity.clone();
    let home = tokio::spawn(async move {
        let mut io = let_in(home_end, &home_identity).await.expect("proved");
        let FromClient::Follow(_) = read_frame(&mut io).await else {
            panic!("the phone follows first");
        };
        let mut first = snapshot(7);
        first.finished = vec![finished("c1", 900)];
        write_frame(&mut io, &FromHome::Snapshot(Box::new(first))).await;
        let change = Change {
            epoch: EPOCH.into(),
            revision: 8,
            now: 1_010,
            moved: Moved::Finished(Box::new(finished("c2", 800))),
        };
        write_frame(&mut io, &FromHome::Change(Box::new(change))).await;
        io
    });
    let seen = carry(&client, &mut phone_end, connected(&client), |seen| {
        last_shown(seen).is_some_and(|shown| shown.revision == 8)
    })
    .await;
    let shown = last_shown(&seen).unwrap();
    let order: Vec<&str> = shown.finished.iter().map(|one| one.chat.as_str()).collect();
    assert_eq!(order, ["c1", "c2"], "finished work is newest first");
    drop(home.await.unwrap());
}

#[tokio::test]
async fn the_page_is_handed_what_the_chats_tab_needs_and_the_projects_a_change_brings() {
    let identity = Arc::new(home_identity());
    let client = client(&identity);
    let (mut phone_end, home_end) = tokio::io::duplex(1 << 17);
    let home_identity = identity.clone();
    let home = tokio::spawn(async move {
        let mut io = let_in(home_end, &home_identity).await.expect("proved");
        let FromClient::Follow(_) = read_frame(&mut io).await else {
            panic!("the phone follows first");
        };
        let mut first = snapshot(7);
        first.home_name = Some("Studio Mac".into());
        first.chats[0].chat_state = Some("needs".into());
        first.chats[0].workspace = Some("smart-ide".into());
        write_frame(&mut io, &FromHome::Snapshot(Box::new(first))).await;
        let change = Change {
            epoch: EPOCH.into(),
            revision: 8,
            now: 1_010,
            moved: Moved::Projects(vec![ProjectShown {
                project: "p2".into(),
                name: Some("site".into()),
                starts: false,
            }]),
        };
        write_frame(&mut io, &FromHome::Change(Box::new(change))).await;
        io
    });
    let seen = carry(&client, &mut phone_end, connected(&client), |seen| {
        last_shown(seen).is_some_and(|shown| shown.revision == 8)
    })
    .await;
    let shown = last_shown(&seen).unwrap();
    assert_eq!(shown.home_name.as_deref(), Some("Studio Mac"));
    assert_eq!(client.home_name().as_deref(), Some("Studio Mac"));
    assert_eq!(shown.chats[0].chat_state.as_deref(), Some("needs"));
    assert_eq!(shown.chats[0].workspace.as_deref(), Some("smart-ide"));
    assert_eq!(shown.asks[0].ask_chat.as_deref(), Some("c1"));
    let projects: Vec<&str> = shown
        .projects
        .iter()
        .map(|one| one.project.as_str())
        .collect();
    assert_eq!(projects, ["p2"], "a change of the projects replaces them");
    drop(home.await.unwrap());
}

fn finished(chat: &str, at: u64) -> FinishedShown {
    FinishedShown {
        chat: chat.into(),
        says: None,
        at,
    }
}

#[tokio::test]
async fn a_new_link_follows_from_the_cursor_the_phone_read_to() {
    let identity = Arc::new(home_identity());
    let client = client(&identity);
    for round in 0..2 {
        let (mut phone_end, home_end) = tokio::io::duplex(1 << 17);
        let home_identity = identity.clone();
        let home = tokio::spawn(async move {
            let mut io = let_in(home_end, &home_identity).await.expect("proved");
            let FromClient::Follow(follow) = read_frame(&mut io).await else {
                panic!("the phone follows first");
            };
            write_frame(&mut io, &FromHome::Snapshot(Box::new(snapshot(7)))).await;
            follow.since
        });
        carry(&client, &mut phone_end, connected(&client), linked).await;
        let since = home.await.unwrap();
        if round == 1 {
            let since = since.expect("the second link names a cursor");
            assert_eq!((since.home.as_str(), since.epoch.as_str()), (HOME, EPOCH));
            assert_eq!(since.revision, 7);
        }
    }
}

#[tokio::test]
async fn a_deny_goes_once_unsigned_and_its_outcome_comes_back_under_its_id() {
    let identity = Arc::new(home_identity());
    let client = client(&identity);
    let (mut phone_end, home_end) = tokio::io::duplex(1 << 17);
    let home_identity = identity.clone();
    let home = tokio::spawn(async move {
        let mut io = let_in(home_end, &home_identity).await.expect("proved");
        let _ = read_frame(&mut io).await;
        write_frame(&mut io, &FromHome::Snapshot(Box::new(snapshot(7)))).await;
        let FromClient::Act { id, act } = read_frame(&mut io).await else {
            panic!("an action");
        };
        let act = purlis_client_protocol::read_act(act).unwrap();
        let acted = Acted::from(Outcome::Done {});
        write_frame(&mut io, &FromHome::Acted { id, acted: Box::new(acted) }).await;
        act
    });
    carry(&client, &mut phone_end, connected(&client), linked).await;
    let prepared = client.make(&deny()).unwrap();
    assert!(!prepared.needs_unlock, "a Deny takes power away");
    let step = client.send(prepared.action.clone(), None).unwrap();
    let seen = carry(&client, &mut phone_end, step, |seen| acted_of(seen).is_some()).await;
    let act: Act = home.await.unwrap();
    assert_eq!(act.action, prepared.action);
    assert_eq!((act.store.as_str(), act.device.as_str()), (STORE, DEVICE));
    assert_eq!(act.seen_at, 1_000, "the home's time of the last thing shown");
    assert_eq!(act.signature, None);
    let (action, acted) = acted_of(&seen).unwrap();
    assert_eq!(action, prepared.action);
    assert_eq!(acted.outcome, Outcome::Done {});
    assert_eq!(
        client.answers(),
        "[]",
        "a Deny answered on the link it was made on is not listed as sent later"
    );
}

#[tokio::test]
async fn an_allow_is_signed_over_the_whole_action_and_asked_for_in_the_homes_words() {
    let identity = Arc::new(home_identity());
    let client = client(&identity);
    let (mut phone_end, home_end) = tokio::io::duplex(1 << 17);
    let home_identity = identity.clone();
    let home = tokio::spawn(async move {
        let mut io = let_in(home_end, &home_identity).await.expect("proved");
        let _ = read_frame(&mut io).await;
        write_frame(&mut io, &FromHome::Snapshot(Box::new(snapshot(7)))).await;
        let FromClient::Act { act, .. } = read_frame(&mut io).await else {
            panic!("an action");
        };
        purlis_client_protocol::read_act(act).unwrap()
    });
    carry(&client, &mut phone_end, connected(&client), linked).await;
    let prepared = client.make(&allow()).unwrap();
    assert!(prepared.needs_unlock, "an Allow needs the phone's unlock");
    assert_eq!(prepared.reason, "Allow once: Run cargo test in the repo");
    assert_eq!(
        client.send(prepared.action.clone(), None),
        Err(NotMade::Unsigned),
        "an Allow never goes unsigned"
    );
    let prepared = client.make(&allow()).unwrap();
    let signature_again = signed_by(&signing_key(), &prepared.signs);
    let step = client.send(prepared.action.clone(), Some(signature_again)).unwrap();
    carry(&client, &mut phone_end, step, |_| true).await;
    let act = home.await.unwrap();
    let key = PhoneKey::read(
        VerifyingKey::from(&signing_key())
            .to_sec1_point(true)
            .as_bytes(),
    )
    .unwrap();
    let held = act.signature.as_deref().map(unhex).unwrap();
    assert!(key.signed(&signed::bytes(HOME, &act), &held), "the home's check holds");
}

#[tokio::test]
async fn an_answer_to_an_ask_as_it_no_longer_stands_is_not_made() {
    let identity = Arc::new(home_identity());
    let client = client(&identity);
    let (mut phone_end, home_end) = tokio::io::duplex(1 << 17);
    let home_identity = identity.clone();
    let _home = tokio::spawn(async move {
        let mut io = let_in(home_end, &home_identity).await.expect("proved");
        let _ = read_frame(&mut io).await;
        write_frame(&mut io, &FromHome::Snapshot(Box::new(snapshot(7)))).await;
        io
    });
    carry(&client, &mut phone_end, connected(&client), linked).await;
    let stale = deny().replace("\"d1\"", "\"d0\"");
    assert_eq!(client.make(&stale), Err(NotMade::Changed));
    let elsewhere = deny().replace("\"a1\"", "\"a9\"");
    assert_eq!(client.make(&elsewhere), Err(NotMade::Gone));
    let late_send = serde_json::json!({ "send": {
        "chat": "c1", "run": "r1", "last_turn": "t0", "words": "and the tests"
    }})
    .to_string();
    assert_eq!(client.make(&late_send), Err(NotMade::Changed), "a turn came since");
    let stop = serde_json::json!({ "stop": { "chat": "c1", "run": "r0" } }).to_string();
    assert_eq!(client.make(&stop), Err(NotMade::Gone), "a stop never ends a later run");
}

#[tokio::test]
async fn a_chat_is_started_only_in_a_project_the_home_says_takes_one_and_on_some_words() {
    let identity = Arc::new(home_identity());
    let client = client(&identity);
    let (mut phone_end, home_end) = tokio::io::duplex(1 << 17);
    let home_identity = identity.clone();
    let _home = tokio::spawn(async move {
        let mut io = let_in(home_end, &home_identity).await.expect("proved");
        let _ = read_frame(&mut io).await;
        let shown = |project: &str, name: &str, starts: bool| ProjectShown {
            project: project.into(),
            name: Some(name.into()),
            starts,
        };
        let mut first = snapshot(7);
        first.projects = vec![shown("p1", "shop", true), shown("p2", "site", false)];
        write_frame(&mut io, &FromHome::Snapshot(Box::new(first))).await;
        io
    });
    carry(&client, &mut phone_end, connected(&client), linked).await;
    let start = |project: &str, words: &str| {
        serde_json::json!({ "start_chat": { "project": project, "words": words } }).to_string()
    };

    let prepared = client.make(&start("p1", "Fix the footer.")).unwrap();

    assert!(prepared.needs_unlock, "a start needs the phone's unlock");
    assert_eq!(prepared.reason, "Start a chat in shop: Fix the footer.");
    assert_eq!(client.send(prepared.action, None), Err(NotMade::Unsigned));
    let refused = |project, words| client.make(&start(project, words));
    assert_eq!(refused("p2", "Go."), Err(NotMade::NotOffered));
    assert_eq!(refused("p1", " \n"), Err(NotMade::NotOffered));
    assert_eq!(refused("p9", "Go."), Err(NotMade::Gone));
}

/// What the person is said to have done, in order.
fn did_of(seen: &[ClientEvent]) -> Vec<Did> {
    seen.iter()
        .filter_map(|event| match event {
            ClientEvent::Did { did } => Some(did.clone()),
            _ => None,
        })
        .collect()
}

/// A home that gives the one action it is sent `outcome`, and then shows the chat it started, if
/// `starts` one.
fn home_that_says(
    identity: &Arc<Identity>,
    home_end: DuplexStream,
    outcome: Outcome,
    starts: bool,
) {
    let identity = identity.clone();
    tokio::spawn(async move {
        let mut io = let_in(home_end, &identity).await.expect("proved");
        let _ = read_frame(&mut io).await;
        let mut first = snapshot(7);
        first.chats[0].harness = Some("Codex".into());
        first.projects = vec![ProjectShown {
            project: "p1".into(),
            name: Some("shop".into()),
            starts: true,
        }];
        write_frame(&mut io, &FromHome::Snapshot(Box::new(first))).await;
        let FromClient::Act { id, act } = read_frame(&mut io).await else {
            panic!("an action");
        };
        let act = purlis_client_protocol::read_act(act).unwrap();
        let acted = Box::new(Acted::from(outcome));
        write_frame(&mut io, &FromHome::Acted { id, acted }).await;
        if starts {
            let started = ChatShown {
                chat: "c2".into(),
                harness: Some("Claude Code".into()),
                action: Some(act.action),
                ..chat()
            };
            let change = Change {
                epoch: EPOCH.into(),
                revision: 8,
                now: 1_001,
                moved: Moved::Chat(Box::new(started)),
            };
            write_frame(&mut io, &FromHome::Change(Box::new(change))).await;
        }
        // Held open until the phone has read it all.
        let _ = io.read_u8().await;
    });
}

/// What the phone is said to have done by `doing`, which the home gives `outcome`.
async fn did_by(doing: &str, outcome: Outcome, starts: bool) -> Vec<Did> {
    let identity = Arc::new(home_identity());
    let client = client(&identity);
    let (mut phone_end, home_end) = tokio::io::duplex(1 << 17);
    home_that_says(&identity, home_end, outcome, starts);
    carry(&client, &mut phone_end, connected(&client), linked).await;
    let prepared = client.make(doing).unwrap();
    let signature = prepared
        .needs_unlock
        .then(|| signed_by(&signing_key(), &prepared.signs));
    let step = client.send(prepared.action, signature).unwrap();
    let seen = carry(&client, &mut phone_end, step, |seen| {
        acted_of(seen).is_some() && (!starts || last_shown(seen).is_some())
    })
    .await;
    did_of(&seen)
}

#[tokio::test]
async fn a_message_the_home_took_used_its_chat_and_one_it_refused_did_nothing() {
    let send = serde_json::json!({ "send": {
        "chat": "c1", "run": "r1", "last_turn": "t1", "words": "Go on."
    }})
    .to_string();
    let used = Did::UsedAChat {
        chat: "c1".into(),
        agent: Some("Codex".into()),
        is_a_task: false,
    };
    assert_eq!(did_by(&send, Outcome::Done {}, false).await, [used]);
    assert_eq!(did_by(&send, Outcome::Gone {}, false).await, []);
}

#[tokio::test]
async fn a_chat_the_person_started_is_used_once_the_home_shows_which_it_is() {
    let start = serde_json::json!({ "start_chat": { "project": "p1", "words": "Go." } });
    let used = Did::UsedAChat {
        chat: "c2".into(),
        agent: Some("Claude Code".into()),
        is_a_task: false,
    };
    assert_eq!(
        did_by(&start.to_string(), Outcome::Done {}, true).await,
        [Did::Acted, used]
    );
}

#[tokio::test]
async fn a_deny_is_the_persons_act_and_uses_no_chat() {
    assert_eq!(did_by(&deny(), Outcome::Done {}, false).await, [Did::Acted]);
}

#[tokio::test]
async fn an_action_with_no_outcome_goes_again_under_its_id_once_the_next_link_has_settled() {
    let identity = Arc::new(home_identity());
    let client = client(&identity);
    // The first link takes the action and ends before it answers.
    let (mut phone_end, home_end) = tokio::io::duplex(1 << 17);
    let home_identity = identity.clone();
    let first = tokio::spawn(async move {
        let mut io = let_in(home_end, &home_identity).await.expect("proved");
        let _ = read_frame(&mut io).await;
        write_frame(&mut io, &FromHome::Snapshot(Box::new(snapshot(7)))).await;
        let FromClient::Act { act, .. } = read_frame(&mut io).await else {
            panic!("an action");
        };
        purlis_client_protocol::read_act(act).unwrap().action
    });
    carry(&client, &mut phone_end, connected(&client), linked).await;
    let prepared = client.make(&deny()).unwrap();
    let step = client.send(prepared.action.clone(), None).unwrap();
    carry(&client, &mut phone_end, step, |_| true).await;
    let sent_first = first.await.unwrap();
    drop(phone_end);
    assert_eq!(client.closed(), LinkEnded::WentAway);

    // The next link is shown what the action names, and only then is it sent again.
    let (mut phone_end, home_end) = tokio::io::duplex(1 << 17);
    let home_identity = identity.clone();
    let second = tokio::spawn(async move {
        let mut io = let_in(home_end, &home_identity).await.expect("proved");
        let _ = read_frame(&mut io).await;
        write_frame(&mut io, &FromHome::Snapshot(Box::new(snapshot(7)))).await;
        let FromClient::Act { act, .. } = read_frame(&mut io).await else {
            panic!("an action");
        };
        purlis_client_protocol::read_act(act).unwrap().action
    });
    let linked_at = Instant::now();
    carry(&client, &mut phone_end, connected(&client), linked).await;
    let early = client.tick_at(linked_at);
    assert!(early.send.is_empty(), "nothing goes before the home's settle time");
    let settled = client.tick_at(Instant::now() + Duration::from_secs(3));
    carry(&client, &mut phone_end, settled, |_| true).await;
    let sent_again = second.await.unwrap();
    assert_eq!(sent_again, sent_first, "the same id, so the home does it at most once");
    assert_eq!(sent_again, prepared.action);
}

#[tokio::test]
async fn an_allow_with_no_outcome_after_five_minutes_is_dropped_as_too_old() {
    let identity = Arc::new(home_identity());
    let client = client(&identity);
    let (mut phone_end, home_end) = tokio::io::duplex(1 << 17);
    let home_identity = identity.clone();
    let _home = tokio::spawn(async move {
        let mut io = let_in(home_end, &home_identity).await.expect("proved");
        let _ = read_frame(&mut io).await;
        write_frame(&mut io, &FromHome::Snapshot(Box::new(snapshot(7)))).await;
        let _ = read_frame(&mut io).await;
        io
    });
    carry(&client, &mut phone_end, connected(&client), linked).await;
    let prepared = client.make(&allow()).unwrap();
    let signature = signed_by(&signing_key(), &prepared.signs);
    let step = client.send(prepared.action.clone(), Some(signature)).unwrap();
    carry(&client, &mut phone_end, step, |_| true).await;
    client.age_pending(Duration::from_secs(5 * 60));
    let seen = client.tick().events;
    let (action, acted) = acted_of(&seen).expect("dropped");
    assert_eq!(action, prepared.action);
    assert_eq!(acted.outcome, Outcome::TooOld {});
}

/// What the last `Kept` event of `seen` said: what Swift writes, and what the page reads.
fn kept_of(seen: &[ClientEvent]) -> Option<(String, serde_json::Value)> {
    seen.iter().rev().find_map(|event| match event {
        ClientEvent::Kept { kept, answers } => {
            Some((kept.clone(), serde_json::from_str(answers).unwrap()))
        }
        _ => None,
    })
}

/// **A home that shows its snapshot, then answers the first action with `outcome`**: the action.
async fn answering(
    home_end: DuplexStream,
    identity: Arc<Identity>,
    outcome: Outcome,
) -> Act {
    let mut io = let_in(home_end, &identity).await.expect("proved");
    let _ = read_frame(&mut io).await;
    write_frame(&mut io, &FromHome::Snapshot(Box::new(snapshot(7)))).await;
    let FromClient::Act { id, act } = read_frame(&mut io).await else {
        panic!("an action");
    };
    let act = purlis_client_protocol::read_act(act).unwrap();
    let acted = Acted::from(outcome);
    write_frame(&mut io, &FromHome::Acted { id, acted: Box::new(acted) }).await;
    act
}

/// A client that read the home's snapshot on a link that has since gone.
async fn read_then_cut_off(identity: &Arc<Identity>) -> Arc<Client> {
    let client = client(identity);
    let (mut phone_end, home_end) = tokio::io::duplex(1 << 17);
    let home_identity = identity.clone();
    let home = tokio::spawn(async move {
        let mut io = let_in(home_end, &home_identity).await.expect("proved");
        let _ = read_frame(&mut io).await;
        write_frame(&mut io, &FromHome::Snapshot(Box::new(snapshot(7)))).await;
        io
    });
    carry(&client, &mut phone_end, connected(&client), linked).await;
    drop(home.await.unwrap());
    drop(phone_end);
    assert_eq!(client.closed(), LinkEnded::WentAway);
    client
}

/// Sends a Deny made with no link: what Swift is told to keep.
fn deny_with_no_link(client: &Client) -> (String, String) {
    let prepared = client.make(&deny()).expect("a Deny is made with no link");
    let step = client.send(prepared.action.clone(), None).unwrap();
    assert!(step.send.is_empty(), "nothing is sent with no link");
    let (kept, _) = kept_of(&step.events).expect("a Deny made is kept");
    (prepared.action, kept)
}

#[tokio::test]
async fn a_deny_with_no_outcome_is_kept_for_a_day_then_dropped_as_too_old() {
    let identity = Arc::new(home_identity());
    let client = read_then_cut_off(&identity).await;
    let (action, _) = deny_with_no_link(&client);
    client.age_pending(Duration::from_secs(5 * 60));
    client.age_kept(24 * 60 * 60 - 60);
    assert!(
        acted_of(&client.tick().events).is_none(),
        "a Deny is dropped before its day"
    );
    client.age_kept(120);
    let seen = client.tick().events;
    let (dropped, acted) = acted_of(&seen).expect("a Deny waited for ever");
    assert_eq!(dropped, action);
    assert_eq!(acted.outcome, Outcome::TooOld {});
    let (_, answers) = kept_of(&seen).expect("what it came to is kept for the page");
    assert_eq!(answers[0]["action"], action.as_str());
    assert!(answers[0]["acted"]["outcome"]["too_old"].is_object());
}

#[tokio::test]
async fn an_allow_is_not_made_while_the_computer_is_not_reached() {
    let identity = Arc::new(home_identity());
    let client = read_then_cut_off(&identity).await;
    assert_eq!(client.make(&allow()), Err(NotMade::NotReached));
    let stop = serde_json::json!({ "stop": { "chat": "c1", "run": "r1" } }).to_string();
    assert_eq!(client.make(&stop), Err(NotMade::NotReached));
}

/// The page's mark of the ask `ask` as it was shown as `digest`.
fn a_mark(ask: &str, digest: &str, mark: &serde_json::Value) -> String {
    serde_json::json!({ "mark": {
        "project": "p1", "item": ask, "digest": digest, "mark": mark
    }})
    .to_string()
}

#[tokio::test]
async fn an_ask_shown_is_marked_seen_or_snoozed_with_no_unlock() {
    for mark in [
        serde_json::json!({ "seen": {} }),
        serde_json::json!({ "snoozed": { "until": 4_600 } }),
    ] {
        let identity = Arc::new(home_identity());
        let client = client(&identity);
        let (mut phone_end, home_end) = tokio::io::duplex(1 << 17);
        let home = tokio::spawn(answering(home_end, identity.clone(), Outcome::Done {}));
        carry(&client, &mut phone_end, connected(&client), linked).await;
        let doing = a_mark("a1", "d1", &mark);
        let prepared = client.make(&doing).expect("a mark is made");
        assert!(!prepared.needs_unlock, "a mark answers nothing");
        let step = client.send(prepared.action.clone(), None).unwrap();
        assert!(kept_of(&step.events).is_none(), "a mark is not kept for the day");
        let seen = carry(&client, &mut phone_end, step, |seen| acted_of(seen).is_some()).await;
        assert_eq!(acted_of(&seen).unwrap().1.outcome, Outcome::Done {});
        let act = home.await.unwrap();
        let sent = serde_json::to_value(&act.doing).unwrap();
        assert_eq!(sent, serde_json::from_str::<serde_json::Value>(&doing).unwrap());
    }
}

#[tokio::test]
async fn a_mark_is_made_only_of_an_ask_as_it_is_shown_while_the_computer_is_reached() {
    let identity = Arc::new(home_identity());
    let client = client(&identity);
    let (mut phone_end, home_end) = tokio::io::duplex(1 << 17);
    let _home = tokio::spawn(answering(home_end, identity.clone(), Outcome::Done {}));
    carry(&client, &mut phone_end, connected(&client), linked).await;
    let seen = serde_json::json!({ "seen": {} });
    assert_eq!(client.make(&a_mark("a1", "d0", &seen)), Err(NotMade::Changed));
    assert_eq!(client.make(&a_mark("a9", "d1", &seen)), Err(NotMade::Gone));
    let cut_off = read_then_cut_off(&identity).await;
    assert_eq!(cut_off.make(&a_mark("a1", "d1", &seen)), Err(NotMade::NotReached));
}

#[tokio::test]
async fn an_allow_is_never_kept_past_a_close_of_the_app() {
    let identity = Arc::new(home_identity());
    let client = client(&identity);
    let (mut phone_end, home_end) = tokio::io::duplex(1 << 17);
    let home_identity = identity.clone();
    let _home = tokio::spawn(async move {
        let mut io = let_in(home_end, &home_identity).await.expect("proved");
        let _ = read_frame(&mut io).await;
        write_frame(&mut io, &FromHome::Snapshot(Box::new(snapshot(7)))).await;
        let _ = read_frame(&mut io).await;
        io
    });
    carry(&client, &mut phone_end, connected(&client), linked).await;
    let prepared = client.make(&allow()).unwrap();
    let signature = signed_by(&signing_key(), &prepared.signs);
    let step = client.send(prepared.action.clone(), Some(signature)).unwrap();
    assert!(kept_of(&step.events).is_none(), "an Allow is not written to be kept");
    assert_eq!(client.answers(), "[]");
}

#[tokio::test]
async fn a_deny_made_with_no_signal_goes_on_the_next_link_and_applies_under_its_id() {
    let identity = Arc::new(home_identity());
    let client = read_then_cut_off(&identity).await;
    let (action, _) = deny_with_no_link(&client);
    let waiting: serde_json::Value = serde_json::from_str(&client.answers()).unwrap();
    assert_eq!(waiting[0]["label"], "Deny");
    assert_eq!(waiting[0]["digest"], "d1", "bound to the ask as it was shown");
    assert!(waiting[0].get("acted").is_none(), "waiting");

    let (mut phone_end, home_end) = tokio::io::duplex(1 << 17);
    let home = tokio::spawn(answering(home_end, identity.clone(), Outcome::Done {}));
    carry(&client, &mut phone_end, connected(&client), linked).await;
    let settled = client.tick_at(Instant::now() + Duration::from_secs(3));
    let seen = carry(&client, &mut phone_end, settled, |seen| acted_of(seen).is_some()).await;
    let act = home.await.unwrap();
    assert_eq!(act.action, action, "sent under the id it was made with");
    assert_eq!(act.seen_at, 1_000, "the home's time of what the phone had read");
    let (_, answers) = kept_of(&seen).expect("what it came to is written");
    assert!(answers[0]["acted"]["outcome"]["done"].is_object());
}

#[tokio::test]
async fn an_ask_already_answered_says_so_and_the_phone_keeps_that_for_the_page() {
    let identity = Arc::new(home_identity());
    let client = read_then_cut_off(&identity).await;
    let (action, _) = deny_with_no_link(&client);
    let (mut phone_end, home_end) = tokio::io::duplex(1 << 17);
    let elsewhere = Outcome::AnsweredElsewhere {
        by: "local-ui".into(),
    };
    let _home = tokio::spawn(answering(home_end, identity.clone(), elsewhere.clone()));
    carry(&client, &mut phone_end, connected(&client), linked).await;
    let settled = client.tick_at(Instant::now() + Duration::from_secs(3));
    let seen = carry(&client, &mut phone_end, settled, |seen| acted_of(seen).is_some()).await;
    assert_eq!(acted_of(&seen), Some((action, Acted::from(elsewhere))));
    let (kept, answers) = kept_of(&seen).unwrap();
    assert_eq!(answers[0]["acted"]["outcome"]["answered_elsewhere"]["by"], "local-ui");

    // Opened again, the app still says what became of it.
    let reopened = self::client(&identity);
    reopened.restore(kept);
    let answers: serde_json::Value = serde_json::from_str(&reopened.answers()).unwrap();
    assert_eq!(answers[0]["acted"]["outcome"]["answered_elsewhere"]["by"], "local-ui");
}

#[tokio::test]
async fn an_ask_that_changed_is_kept_as_changed_without_the_ask_as_it_is_now() {
    let identity = Arc::new(home_identity());
    let client = read_then_cut_off(&identity).await;
    let (action, _) = deny_with_no_link(&client);
    let (mut phone_end, home_end) = tokio::io::duplex(1 << 17);
    let changed = Outcome::Changed {
        ask: Some(Box::new(ask("d2"))),
    };
    let _home = tokio::spawn(answering(home_end, identity.clone(), changed.clone()));
    carry(&client, &mut phone_end, connected(&client), linked).await;
    let settled = client.tick_at(Instant::now() + Duration::from_secs(3));
    let seen = carry(&client, &mut phone_end, settled, |seen| acted_of(seen).is_some()).await;
    assert_eq!(acted_of(&seen), Some((action, Acted::from(changed))));
    let (kept, answers) = kept_of(&seen).unwrap();
    let outcome = &answers[0]["acted"]["outcome"];
    assert!(outcome["changed"].is_object(), "{outcome}");
    assert!(outcome["changed"].get("ask").is_none(), "the snapshot shows it now");
    let written: serde_json::Value = serde_json::from_str(&kept).unwrap();
    let outcome = &written["answers"][0]["acted"]["outcome"];
    assert!(outcome["changed"].get("ask").is_none(), "nor is it written: {outcome}");
}

#[tokio::test]
async fn a_deny_kept_when_the_app_closed_comes_back_and_goes_once_under_its_id() {
    let identity = Arc::new(home_identity());
    let before = read_then_cut_off(&identity).await;
    let (action, kept) = deny_with_no_link(&before);
    drop(before);

    let client = client(&identity);
    client.restore(kept.clone());
    client.restore(kept);
    let answers: serde_json::Value = serde_json::from_str(&client.answers()).unwrap();
    assert_eq!(answers.as_array().map(Vec::len), Some(1), "taken back once");
    let (mut phone_end, home_end) = tokio::io::duplex(1 << 17);
    let home = tokio::spawn(answering(home_end, identity.clone(), Outcome::Done {}));
    carry(&client, &mut phone_end, connected(&client), linked).await;
    let settled = client.tick_at(Instant::now() + Duration::from_secs(3));
    carry(&client, &mut phone_end, settled, |seen| acted_of(seen).is_some()).await;
    let act = home.await.unwrap();
    assert_eq!(act.action, action, "the same id, so the home does it at most once");
    assert_eq!(act.store, STORE, "and names the store, so a moved home does nothing");
}

#[tokio::test]
async fn what_was_kept_for_another_home_or_allows_something_does_not_come_back() {
    let identity = Arc::new(home_identity());
    let before = read_then_cut_off(&identity).await;
    let (_, kept) = deny_with_no_link(&before);
    let mut written: serde_json::Value = serde_json::from_str(&kept).unwrap();

    let mut another = written.clone();
    another["home"] = "01JANOTHERHOME".into();
    let client = client(&identity);
    client.restore(another.to_string());
    assert_eq!(client.answers(), "[]", "another home's answers stay out");

    written["answers"][0]["act"]["signature"] = "3044".into();
    client.restore(written.to_string());
    assert_eq!(client.answers(), "[]", "an answer with a signature allows: never kept");

    client.restore("not what was written".into());
    assert_eq!(client.answers(), "[]");
}

#[tokio::test]
async fn an_ask_with_an_answer_waiting_takes_no_second_one() {
    let identity = Arc::new(home_identity());
    let client = read_then_cut_off(&identity).await;
    deny_with_no_link(&client);
    assert_eq!(client.make(&deny()), Err(NotMade::Waiting));
}

#[tokio::test]
async fn a_home_that_no_longer_knows_the_phone_empties_what_is_kept() {
    let identity = Arc::new(home_identity());
    let client = read_then_cut_off(&identity).await;
    let (action, _) = deny_with_no_link(&client);
    let (mut phone_end, home_end) = tokio::io::duplex(1 << 17);
    let home_identity = identity.clone();
    tokio::spawn(async move {
        let link = home_link::answer(home_end, &home_identity, None)
            .await
            .unwrap();
        link.refuse("this phone is no longer paired with this computer")
            .await;
    });
    let seen = carry(&client, &mut phone_end, connected(&client), |seen| {
        seen.iter().any(|event| matches!(event, ClientEvent::Ended { .. }))
    })
    .await;
    let (refused, acted) = acted_of(&seen).expect("the page is told");
    assert_eq!(refused, action);
    assert_eq!(acted.class, purlis_client_protocol::Class::NothingDone);
    let (kept, answers) = kept_of(&seen).expect("Swift is told to keep nothing");
    assert_eq!(answers, serde_json::json!([]));
    let written: serde_json::Value = serde_json::from_str(&kept).unwrap();
    assert_eq!(written["answers"], serde_json::json!([]));
}

#[tokio::test]
async fn a_phone_the_home_removed_is_told_it_is_no_longer_paired() {
    let identity = Arc::new(home_identity());
    let client = client(&identity);
    let (mut phone_end, home_end) = tokio::io::duplex(1 << 17);
    let home_identity = identity.clone();
    tokio::spawn(async move {
        let link = home_link::answer(home_end, &home_identity, None)
            .await
            .unwrap();
        link.refuse("this phone is no longer paired with this computer")
            .await;
    });
    let seen = carry(&client, &mut phone_end, connected(&client), |seen| {
        seen.iter().any(|event| matches!(event, ClientEvent::Ended { .. }))
    })
    .await;
    assert_eq!(
        seen.last(),
        Some(&ClientEvent::Ended {
            why: LinkEnded::NoLongerPaired
        })
    );
}

#[tokio::test]
async fn a_home_that_does_not_hold_the_key_the_phone_pinned_is_not_this_computer() {
    let identity = Arc::new(home_identity());
    let another = Arc::new(home_identity());
    let client = client(&another);
    let (mut phone_end, home_end) = tokio::io::duplex(1 << 17);
    tokio::spawn(async move {
        assert!(home_link::answer(home_end, &identity, None).await.is_err());
    });
    let seen = carry(&client, &mut phone_end, connected(&client), |_| false).await;
    assert_eq!(
        seen.last(),
        Some(&ClientEvent::Ended {
            why: LinkEnded::NotThisComputer
        })
    );
}

#[tokio::test]
async fn a_link_that_hears_nothing_for_thirty_seconds_ends_as_silent() {
    let identity = Arc::new(home_identity());
    let client = client(&identity);
    let (mut phone_end, home_end) = tokio::io::duplex(1 << 17);
    let home_identity = identity.clone();
    let _home = tokio::spawn(async move {
        let mut io = let_in(home_end, &home_identity).await.expect("proved");
        let _ = read_frame(&mut io).await;
        write_frame(&mut io, &FromHome::Snapshot(Box::new(snapshot(7)))).await;
        io
    });
    carry(&client, &mut phone_end, connected(&client), linked).await;
    let quiet = client.tick_at(Instant::now() + Duration::from_secs(20));
    assert!(quiet.events.is_empty(), "{quiet:?}");
    let silent = client.tick_at(Instant::now() + Duration::from_secs(31));
    assert_eq!(
        silent.events,
        vec![ClientEvent::Ended {
            why: LinkEnded::Silent
        }]
    );
    assert!(!client.reached());
    assert!(client.shown().is_some(), "the last view stays, to show with its time");
}

#[test]
fn an_action_id_is_a_ulid() {
    let id = crate::client::ulid().unwrap();
    assert_eq!(id.len(), 26);
    assert!(id.chars().all(|one| "0123456789ABCDEFGHJKMNPQRSTVWXYZ".contains(one)));
    assert_ne!(id, crate::client::ulid().unwrap());
}

#[path = "client_read_tests.rs"]
mod reads;

#[path = "approval_tests.rs"]
mod approvals;
