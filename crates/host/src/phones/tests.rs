// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The phone records, and a paired phone served on an in-memory link (#9758, ADR 0136): what it
//! is shown, what it may do, and how its removal ends it. The link's own handshake is the route's
//! (#9759): here a phone is admitted as that handshake admits it, by its link key and its device
//! key's signature.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures::{SinkExt as _, StreamExt as _};
use p256::ecdsa::signature::Signer as _;
use p256::ecdsa::{Signature, SigningKey};
use purlis_client_protocol::{
    Act, Acted, AskShown as Seen, Cursor, Doing, Follow, FromClient, FromHome, MAGIC, Mark, Moved,
    Outcome, Snapshot, VERSION, signed,
};
use purlis_session_protocol::asks::{AskChoice, AskOutcome, AskShown};
use purlis_session_protocol::auth::{Credentials, Scope};
use purlis_session_protocol::hostlink::Heard;
use purlis_session_protocol::link;
use purlis_session_protocol::phones::{MOST_MESSAGE_BYTES, MessageToDeliver};
use purlis_session_protocol::session::{self, Client, Events, Pushed, Since, StartProgram, Told};
use purlis_session_protocol::version::{self, Negotiated, Speaks, Version};
use purlis_terminal::session::Spec;
use tokio::io::{DuplexStream, duplex};
use tokio::task::JoinHandle;
use tokio_util::codec::{Framed, LengthDelimitedCodec};

use super::serving::{Pace, SETTLES_FOR};
use super::*;
use crate::standin::StandIns;
use crate::{Compose, Ended, Hosting, PhoneEvent, Record, ToCompose};

mod approval_keys;
mod follows;
mod home_asks;
mod screens;

const HOME: &str = "01J9HME0000000000000000000";
const PROJECT: &str = "01J9PRJCT00000000000000000";
const PHONE: &str = "01JB2Z3V5K7M9P1R3T5W7Y9A2A";
const OTHER: &str = "01JB2Z3V5K7M9P1R3T5W7Y9A2B";
const RUN: &str = "01J9ZQ3V7K8M2N4P6R8T0V2X5A";
const CHAT: u32 = 3;
const HASH: [u8; 32] = [9; 32];
const PATIENCE: Duration = Duration::from_secs(10);

static HELD: std::sync::LazyLock<Credentials> =
    std::sync::LazyLock::new(|| Credentials::mint().unwrap());

/// A phone's own keys, as its secure hardware holds them.
struct Keys {
    device: &'static str,
    link: [u8; 32],
    device_key: SigningKey,
    signing_key: SigningKey,
}

impl Keys {
    fn of(device: &'static str, seed: u8) -> Self {
        let key = |add| SigningKey::from_slice(&[seed + add; 32]).unwrap();
        Self {
            device,
            link: [seed; 32],
            device_key: key(1),
            signing_key: key(2),
        }
    }

    fn record(&self) -> PhoneRecord {
        let public = |key: &SigningKey| hex(key.verifying_key().to_sec1_point(true).as_bytes());
        PhoneRecord {
            device: self.device.into(),
            name: "Sam's iPhone".into(),
            link_key: hex(&self.link),
            device_key: public(&self.device_key),
            // Paired before there were approval keys, and far from its last day.
            approves: HeldKey::OldKey {
                key: public(&self.signing_key),
                until: u64::MAX,
            },
            waiting: None,
            gave: Gave::default(),
            paired_at: 5,
            last_seen: None,
        }
    }

    /// Its device key's signature over a handshake's hash.
    fn proof(&self, hash: &[u8]) -> Vec<u8> {
        let signature: Signature = self.device_key.sign(&signed::link_bytes(hash));
        signature.to_der().as_bytes().to_vec()
    }

    /// `act`, signed as the person unlocks the phone for it.
    fn unlocked(&self, mut act: Act) -> Act {
        let signature: Signature = self.signing_key.sign(&signed::bytes(HOME, &act));
        act.signature = Some(hex(signature.to_der().as_bytes()));
        act
    }
}

fn proved<'a>(keys: &'a Keys, signature: &'a [u8]) -> Proved<'a> {
    Proved {
        link_key: &keys.link,
        hash: &HASH,
        signature,
    }
}

fn phone() -> Keys {
    Keys::of(PHONE, 10)
}

/// What the host wrote in the event log of its phones, each as one line.
#[derive(Clone, Default)]
pub(super) struct Log(Arc<Mutex<Vec<String>>>);

impl Log {
    pub(super) fn said(&self) -> Vec<String> {
        self.0.lock().unwrap().clone()
    }
}

impl Record for Log {
    fn record(&self, _entry: serde_json::Value) -> Result<(), String> {
        Ok(())
    }

    fn ended(&self, _ended: &Ended<'_>) {}

    fn phone(&self, event: &PhoneEvent<'_>) -> Result<(), String> {
        self.0.lock().unwrap().push(match event {
            PhoneEvent::Paired { device } => format!("paired {device}"),
            PhoneEvent::Removed { device, by } => format!("removed {device} by {}", by.word()),
            PhoneEvent::Linked { device } => format!("linked {device}"),
            PhoneEvent::Watched { device, chat, run } => {
                format!("{device} watched {chat} in {run}")
            }
            PhoneEvent::Followed { device, chat, run } => {
                format!("{device} followed {chat} in {run}")
            }
            PhoneEvent::Did {
                device,
                act,
                on,
                unnamed,
                choice,
                outcome,
                ..
            } => format!(
                "{device} {act} {} {} {:?}",
                choice.map_or("-", crate::Choice::word),
                on.unwrap_or(if *unnamed { "unnamed" } else { "-" }),
                outcome.class()
            ),
            PhoneEvent::Refused {
                device,
                why,
                unwritten,
            } => format!("{device} refused {} after {unwritten}", why.word()),
            PhoneEvent::KeySettled { device, used } => format!("{device} key used {used}"),
            PhoneEvent::KeyPastItsDay { device } => format!("{device} key past its day"),
            PhoneEvent::KeyWaitOver { device } => format!("{device} key wait over"),
            PhoneEvent::NotPaired { why, tried } => {
                format!("not paired {} of {tried}", why.word())
            }
        });
        Ok(())
    }
}

struct Echoes;

impl Compose for Echoes {
    fn compose(&self, starting: &ToCompose<'_>) -> Result<Spec, String> {
        Ok(Spec::new("/bin/echo", starting.size))
    }
}

/// Hears a project's hooks by a channel that says each chat has begun as many turns as it holds.
struct CountsTurns(Arc<AtomicU64>);

impl crate::Hear for CountsTurns {
    fn open(
        &self,
        _project: &str,
        _path: &std::path::Path,
        _hand_on: crate::HandOn,
    ) -> Result<Option<Arc<dyn crate::Channel>>, String> {
        Ok(Some(Arc::new(TurnsOf(Arc::clone(&self.0)))))
    }
}

struct TurnsOf(Arc<AtomicU64>);

impl crate::Channel for TurnsOf {
    fn report_to(&self, number: u32) -> Result<session::Reporting, String> {
        Ok(session::Reporting {
            socket: "/the/project/hooks.sock".into(),
            token: format!("token-{number}"),
        })
    }

    fn bind(&self, _number: u32, _pid: u32) {}

    fn ended(&self, _number: u32, _pid: u32) {}

    fn forget(&self, _number: u32) {}

    fn replied(&self, _id: u64, _reply: serde_json::Value) {}

    fn turns_begun(&self, _number: u32) -> Option<u64> {
        Some(self.0.load(Ordering::SeqCst))
    }
}

/// A host with its phones, one of them paired, and a window that gave it the asks of a project.
struct Home {
    folder: tempfile::TempDir,
    host: Hosting,
    log: Log,
    window: Arc<Client>,
    told: Events,
}

fn choice(id: &str, allows: bool, in_the_window: bool) -> AskChoice {
    AskChoice {
        id: id.into(),
        label: id.into(),
        allows,
        in_the_window,
    }
}

fn an_ask(ask: &str) -> AskShown {
    AskShown {
        ask: ask.into(),
        chat: CHAT,
        chain: Vec::new(),
        says: "Run a command: ls".into(),
        choices: vec![
            choice("allow", true, false),
            choice("always", true, true),
            choice("deny", false, false),
        ],
        risk: None,
        since: None,
        expires: None,
        timed_out: None,
        elicits_a_secret: false,
    }
}

async fn linked_to(host: &Hosting, scope: Scope) -> (Client, Events) {
    linked_speaking_to(host, scope, session::speaks()).await
}

/// [`linked_to`], by a window that speaks `speaks`.
async fn linked_speaking_to(host: &Hosting, scope: Scope, speaks: Speaks) -> (Client, Events) {
    let (ours, theirs) = duplex(1 << 16);
    let (linked, served) = tokio::join!(
        link::connect(ours, speaks, scope, HELD.of(scope)),
        link::serve_any(theirs, session::speaks(), &HELD),
    );
    tokio::spawn(session::serve(served.unwrap(), host.clone(), None));
    let (client, _views, events) = Client::new(linked.unwrap());
    client.subscribe(Since::new()).await.unwrap();
    (client, events)
}

impl Home {
    async fn with(asks: Vec<AskShown>) -> Home {
        let folder = tempfile::tempdir().unwrap();
        let host = Hosting::running_with_its_switch_in(folder.path(), Echoes, StandIns::default());
        Self::of(folder, host, asks).await
    }

    /// A home whose held project's channel says its chats have each begun `turns` turns.
    async fn hearing(asks: Vec<AskShown>, turns: Arc<AtomicU64>) -> Home {
        let folder = tempfile::tempdir().unwrap();
        let host = Hosting::kept(
            folder.path(),
            Echoes,
            StandIns::default(),
            CountsTurns(turns),
            crate::ConfinesNothing,
        );
        Self::of(folder, host, asks).await
    }

    async fn of(folder: tempfile::TempDir, host: Hosting, asks: Vec<AskShown>) -> Home {
        Self::with_a_window_of(folder, host, asks, session::speaks()).await
    }

    /// [`Self::of`], its window speaking `speaks`.
    async fn with_a_window_of(
        folder: tempfile::TempDir,
        host: Hosting,
        asks: Vec<AskShown>,
        speaks: Speaks,
    ) -> Home {
        let log = Log::default();
        let host = host
            .recording_with(log.clone())
            .keeping_phones_in(folder.path(), HOME);
        host.phones().unwrap().add(phone().record()).unwrap();
        let (window, told) = linked_speaking_to(&host, Scope::LocalUi, speaks).await;
        window
            .hold_project(PROJECT, folder.path().to_str().unwrap())
            .await
            .unwrap();
        window.hold_asks(PROJECT, asks).await.unwrap();
        Home {
            folder,
            host,
            log,
            window: Arc::new(window),
            told,
        }
    }

    fn admitted(&self, keys: &Keys) -> Option<Linked> {
        self.host
            .phones()
            .unwrap()
            .admit(&proved(keys, &keys.proof(&HASH)), 7)
    }

    async fn linked(&self) -> OnThePhone {
        self.linked_at(Pace::default()).await
    }

    /// A phone linked under `pace`, whose link hears nothing more of it than what it sends
    /// unless it answers pings ([`OnThePhone::pings`]).
    async fn linked_at(&self, pace: Pace) -> OnThePhone {
        self.linked_speaking(pace, VERSION.1).await
    }

    /// A phone linked under `pace` that speaks client protocol 1.`minor`.
    async fn linked_speaking(&self, pace: Pace, minor: u16) -> OnThePhone {
        self.linked_over(pace, minor, 1 << 20).await
    }

    /// [`Self::linked_speaking`], over a link that holds `room` bytes its phone has not read.
    async fn linked_over(&self, pace: Pace, minor: u16, room: usize) -> OnThePhone {
        let linked = self.admitted(&phone()).expect("a paired phone is admitted");
        let (ours, theirs) = duplex(room);
        let (hear, heard) = Heard::starting();
        let served = tokio::spawn(serving::serve(
            self.host.clone(),
            linked,
            theirs,
            heard,
            pace,
        ));
        let speaks = Speaks::new([Version {
            major: VERSION.0,
            minor,
        }]);
        let (_, io) = version::offer_to(ours, &speaks, MAGIC).await.unwrap();
        OnThePhone {
            io: Framed::new(io, LengthDelimitedCodec::new()),
            served,
            acts: 0,
            hear: Some(hear),
        }
    }

    /// Waits for the answer the host hands the window, and says it was carried out.
    async fn carries(&mut self) -> purlis_session_protocol::asks::AnswerToCarry {
        loop {
            let told = tokio::time::timeout(PATIENCE, self.told.recv()).await;
            if let Ok(Some(Told::Pushed(Pushed::CarryAnswer(carry)))) = told {
                self.window
                    .answer_carried(carry.question, AskOutcome::Done {})
                    .await
                    .unwrap();
                return carry;
            }
            assert!(matches!(told, Ok(Some(_))), "no answer was handed over");
        }
    }
}

/// The phone's end of its link.
struct OnThePhone {
    io: Framed<Negotiated<DuplexStream>, LengthDelimitedCodec>,
    served: JoinHandle<Result<(), version::Refused>>,
    acts: u64,
    /// What says its link heard it, until it answers pings.
    hear: Option<tokio::sync::watch::Sender<tokio::time::Instant>>,
}

impl OnThePhone {
    /// It answers its link's pings from now on, as the phone does while its app runs.
    fn pings(&mut self) {
        let Some(hear) = self.hear.take() else {
            return;
        };
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_millis(20)).await;
                if hear.send(tokio::time::Instant::now()).is_err() {
                    return;
                }
            }
        });
    }

    async fn says(&mut self, frame: &FromClient) {
        let said = serde_json::to_vec(frame).unwrap();
        self.io.send(bytes::Bytes::from(said)).await.unwrap();
    }

    /// The next frame from the home, or none where the link ended.
    async fn hears(&mut self) -> Option<FromHome> {
        let frame = tokio::time::timeout(PATIENCE, self.io.next())
            .await
            .expect("the home said nothing, and did not end the link")?
            .ok()?;
        Some(serde_json::from_slice(&frame).unwrap())
    }

    async fn reads(&mut self) -> Snapshot {
        self.says(&FromClient::Follow(Follow::default())).await;
        match self.hears().await {
            Some(FromHome::Snapshot(snapshot)) => *snapshot,
            other => panic!("not a snapshot: {other:?}"),
        }
    }

    /// Asks for `act`, without waiting for what it comes to.
    async fn asks_for(&mut self, act: serde_json::Value) -> u64 {
        self.acts += 1;
        self.says(&FromClient::Act { id: self.acts, act }).await;
        self.acts
    }

    async fn outcome(&mut self, of: u64) -> Outcome {
        loop {
            match self.hears().await {
                Some(FromHome::Acted { id, acted }) if id == of => {
                    let Acted { class, outcome } = *acted;
                    assert_eq!(class, outcome.class());
                    return outcome;
                }
                Some(_) => {}
                None => panic!("the link ended before the outcome"),
            }
        }
    }

    /// The next outcome from the home, whichever act it is of.
    async fn next_outcome(&mut self) -> Outcome {
        loop {
            match self.hears().await {
                Some(FromHome::Acted { acted, .. }) => return acted.outcome,
                Some(_) => {}
                None => panic!("the link ended before the outcome"),
            }
        }
    }

    async fn does(&mut self, act: Act) -> Outcome {
        let id = self.asks_for(serde_json::to_value(act).unwrap()).await;
        self.outcome(id).await
    }

    /// Waits for the home to end the link.
    async fn ends(mut self) {
        while self.hears().await.is_some() {}
        self.served.await.unwrap().unwrap();
    }
}

/// `doing`, as the phone `device` does it on what `snapshot` showed.
fn act(snapshot: &Snapshot, doing: Doing) -> Act {
    Act {
        action: ulid::Ulid::generate().to_string(),
        store: snapshot.store.clone(),
        device: PHONE.into(),
        seen_at: snapshot.now,
        doing,
        signature: None,
    }
}

fn answer(to: &Seen, answer: &str) -> Doing {
    Doing::Answer {
        project: to.project.clone(),
        chat: to.chat,
        ask: to.ask.clone(),
        digest: to.digest.clone(),
        answer: answer.into(),
    }
}

/// Waits until an Allow of what was just shown is taken.
async fn settled() {
    tokio::time::sleep(SETTLES_FOR + Duration::from_millis(100)).await;
}

fn is_refused(outcome: &Outcome) -> bool {
    matches!(
        outcome,
        Outcome::Refused { .. } | Outcome::NoApprovalKey { .. }
    )
}

#[test]
fn a_phones_record_is_read_by_the_next_host() {
    let folder = tempfile::tempdir().unwrap();
    let phones = Phones::kept_in(folder.path(), HOME, 7);
    phones.add(phone().record()).unwrap();

    let next = Phones::kept_in(folder.path(), HOME, 7).now().unwrap();

    assert_eq!(next.phones.len(), 1);
    assert_eq!(next.phones[0].device, PHONE);
    assert!(!next.phones[0].linked);
    assert_eq!(names_kept_in(folder.path()), ["Sam's iPhone"]);
}

#[test]
fn records_that_cannot_be_read_admit_nobody_and_are_never_written_over() {
    for said in [
        "{\"version\":1,\"phones\":[{",
        "{\"version\":2,\"phones\":[{",
        "{\"version\":3,\"phones\":[]}",
    ] {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(PHONES);
        purlis_same_user::PrivateDirectory::open(folder.path())
            .unwrap()
            .replace_file(PHONES, said.as_bytes())
            .unwrap();
        let phones = Arc::new(Phones::kept_in(folder.path(), HOME, 7));
        let keys = phone();

        assert!(phones.now().is_err());
        assert!(phones.add(keys.record()).is_err());
        assert!(phones.remove(PHONE).is_err());
        assert!(
            phones
                .admit(&proved(&keys, &keys.proof(&HASH)), 7)
                .is_none()
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), said);
    }
}

#[test]
fn a_key_already_paired_is_refused() {
    let phones = Phones::in_memory(HOME);
    phones.add(phone().record()).unwrap();
    let another = Keys::of(OTHER, 40);

    for of in 0..3 {
        let mut record = another.record();
        match of {
            0 => record.link_key = phone().record().link_key,
            1 => record.device_key = phone().record().device_key,
            _ => record.approves = phone().record().approves,
        }
        assert!(phones.add(record).is_err(), "key {of}");
    }
    phones.add(another.record()).unwrap();
}

#[test]
fn a_link_key_without_its_device_keys_signature_is_refused() {
    let phones = Arc::new(Phones::in_memory(HOME));
    let keys = phone();
    phones.add(keys.record()).unwrap();
    let signing: Signature = keys.signing_key.sign(&signed::link_bytes(&HASH));
    let proof = keys.proof(&HASH);

    for not_its in [
        Vec::new(),
        Keys::of(PHONE, 40).proof(&HASH),
        // Of another handshake, and by the key that signs actions.
        keys.proof(&[8; 32]),
        signing.to_der().as_bytes().to_vec(),
    ] {
        assert!(phones.admit(&proved(&keys, &not_its), 7).is_none());
    }
    let an_unpaired_key = Proved {
        link_key: &[1; 32],
        ..proved(&keys, &proof)
    };
    assert!(phones.admit(&an_unpaired_key, 7).is_none());
    assert!(phones.admit(&proved(&keys, &proof), 7).is_some());
}

#[test]
fn a_removed_phones_proof_admits_nothing_and_its_signing_key_is_gone() {
    let phones = Arc::new(Phones::in_memory(HOME));
    let keys = phone();
    phones.add(keys.record()).unwrap();
    let proof = keys.proof(&HASH);

    assert!(phones.remove(PHONE).unwrap());

    assert!(phones.admit(&proved(&keys, &proof), 7).is_none());
    assert!(matches!(
        phones.signing_key(PHONE, 7),
        Err(NotHeld::NotPaired)
    ));
    assert!(phones.while_paired(PHONE, || ()).is_none());
}

#[tokio::test]
async fn a_phone_reads_a_snapshot_then_each_change_and_continues_from_its_cursor() {
    let home = Home::with(vec![an_ask("A")]).await;
    let mut phone = home.linked().await;
    let snapshot = phone.reads().await;
    assert_eq!((snapshot.home.as_str(), snapshot.asks.len()), (HOME, 1));

    home.window
        .hold_asks(PROJECT, vec![an_ask("B")])
        .await
        .unwrap();
    let (mut gone, mut came) = (false, false);
    while !(gone && came) {
        match phone.hears().await {
            Some(FromHome::Change(change)) => match change.moved {
                Moved::AskGone { ask, by: None, .. } if ask == "A" => gone = true,
                Moved::Ask(ask) if ask.ask == "B" => came = true,
                _ => {}
            },
            other => panic!("not a change: {other:?}"),
        }
    }

    let mut again = home.linked().await;
    again
        .says(&FromClient::Follow(Follow {
            since: Some(Cursor {
                home: HOME.into(),
                epoch: snapshot.epoch.clone(),
                revision: snapshot.revision,
            }),
        }))
        .await;
    assert!(matches!(again.hears().await, Some(FromHome::Change(_))));

    again
        .says(&FromClient::Follow(Follow {
            since: Some(Cursor {
                home: HOME.into(),
                epoch: "another life".into(),
                revision: snapshot.revision,
            }),
        }))
        .await;
    loop {
        match again.hears().await {
            Some(FromHome::Snapshot(_)) => break,
            Some(_) => {}
            None => panic!("the link ended"),
        }
    }
}

#[tokio::test]
async fn a_phone_is_never_offered_or_granted_an_always_choice() {
    let home = Home::with(vec![an_ask("A")]).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;
    let ask = &snapshot.asks[0];
    let offered: Vec<&str> = ask.choices.iter().map(|one| one.id.as_str()).collect();
    assert_eq!(offered, ["allow", "deny"]);
    assert!(ask.answer_on_your_computer);
    settled().await;

    let outcome = on
        .does(phone().unlocked(act(&snapshot, answer(ask, "always"))))
        .await;

    assert!(is_refused(&outcome), "{outcome:?}");
}

#[tokio::test]
async fn an_allow_signed_by_the_phone_lands_once_and_names_its_phone() {
    let mut home = Home::with(vec![an_ask("A")]).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;
    settled().await;
    let allow = phone().unlocked(act(&snapshot, answer(&snapshot.asks[0], "allow")));

    let id = on.asks_for(serde_json::to_value(&allow).unwrap()).await;
    let carried = home.carries().await;
    assert_eq!(on.outcome(id).await, Outcome::Done {});
    assert_eq!(carried.by, format!("phone:{PHONE}"));
    // Sent again, it is told what the first came to, and nothing is done.
    assert_eq!(on.does(allow).await, Outcome::Done {});

    assert_eq!(
        home.log.said(),
        [
            format!("linked {PHONE}"),
            format!("{PHONE} answer allow A Done")
        ],
        "each action is recorded once, with its phone"
    );
}

#[tokio::test]
async fn an_allow_reply_start_or_send_without_a_valid_signature_is_refused() {
    let home = Home::with(vec![an_ask("A")]).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;
    settled().await;
    let ask = &snapshot.asks[0];
    let word = || "w".to_owned();
    let needs = [
        answer(ask, "allow"),
        Doing::Reply {
            project: word(),
            chat: CHAT,
            ask: word(),
            digest: word(),
            words: word(),
        },
        Doing::Send {
            chat: word(),
            run: word(),
            last_turn: word(),
            words: word(),
        },
        Doing::Start {
            project: word(),
            workspace: word(),
            persona: word(),
        },
        Doing::RemoveThisPhone {},
    ];
    for doing in needs {
        let outcome = on.does(act(&snapshot, doing.clone())).await;
        let Outcome::Refused { why } = &outcome else {
            panic!("{}: {outcome:?}", doing.kind());
        };
        assert!(why.contains("unlock"), "{}: {why}", doing.kind());

        // Signed by another key, and signed for another time.
        let by_another = Keys::of(PHONE, 40).unlocked(act(&snapshot, doing.clone()));
        let mut later = phone().unlocked(act(&snapshot, doing));
        later.seen_at -= 1;
        for act in [by_another, later] {
            let outcome = on.does(act).await;
            let Outcome::Refused { why } = &outcome else {
                panic!("{outcome:?}");
            };
            assert!(why.contains("signature"), "{why}");
        }
    }
    assert_eq!(home.host.phones().unwrap().now().unwrap().phones.len(), 1);
}

#[tokio::test]
async fn a_deny_lands_without_a_signature_and_at_once() {
    let mut home = Home::with(vec![an_ask("A")]).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;

    let deny = act(&snapshot, answer(&snapshot.asks[0], "deny"));
    let id = on.asks_for(serde_json::to_value(deny).unwrap()).await;

    assert_eq!(home.carries().await.answer, "deny");
    assert_eq!(on.outcome(id).await, Outcome::Done {});
}

#[tokio::test]
async fn an_allow_of_an_ask_only_just_shown_is_refused() {
    let home = Home::with(vec![an_ask("A")]).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;

    let outcome = on
        .does(phone().unlocked(act(&snapshot, answer(&snapshot.asks[0], "allow"))))
        .await;

    assert!(is_refused(&outcome), "{outcome:?}");
}

#[tokio::test]
async fn a_phone_allow_on_a_secret_ask_is_refused_and_its_deny_lands() {
    let secret = AskShown {
        elicits_a_secret: true,
        ..an_ask("A")
    };
    let mut home = Home::with(vec![secret]).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;
    let ask = &snapshot.asks[0];
    let offered: Vec<&str> = ask.choices.iter().map(|one| one.id.as_str()).collect();
    assert_eq!(offered, ["deny"]);
    settled().await;

    let allowed = on
        .does(phone().unlocked(act(&snapshot, answer(ask, "allow"))))
        .await;
    assert!(is_refused(&allowed), "{allowed:?}");

    let deny = act(&snapshot, answer(ask, "deny"));
    let id = on.asks_for(serde_json::to_value(deny).unwrap()).await;
    home.carries().await;
    assert_eq!(on.outcome(id).await, Outcome::Done {});
}

#[tokio::test]
async fn a_frame_naming_another_device_id_is_refused() {
    let home = Home::with(vec![an_ask("A")]).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;
    let mut deny = act(&snapshot, answer(&snapshot.asks[0], "deny"));
    deny.device = OTHER.into();

    let outcome = on.does(deny).await;

    assert!(is_refused(&outcome), "{outcome:?}");
}

/// Whatever it is refused for, with its phone and why, and nothing that it said.
#[tokio::test]
async fn an_action_refused_for_any_reason_is_recorded_with_the_phone_whose_link_it_came_on() {
    let home = Home::with(vec![an_ask("A")]).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;
    let deny = || act(&snapshot, answer(&snapshot.asks[0], "deny"));
    let mut no_id = deny();
    no_id.action = "words of the phone".into();
    let mut another_phone = deny();
    another_phone.device = OTHER.into();
    let mut another_store = deny();
    another_store.store = "words of the phone".into();
    let mut signature = deny();
    signature.signature = Some("00".into());
    let mut no_choice = deny();
    if let Doing::Answer { answer, .. } = &mut no_choice.doing {
        *answer = "words of the phone".into();
    }
    let locked = act(&snapshot, Doing::RemoveThisPhone {});

    let id = on.asks_for(serde_json::json!("words of the phone")).await;
    assert!(is_refused(&on.outcome(id).await));
    for act in [
        no_id,
        another_phone,
        another_store,
        signature,
        no_choice,
        locked,
    ] {
        assert_ne!(on.does(act).await, Outcome::Done {});
    }

    let said = home.log.said();
    assert_eq!(
        said[1..],
        [
            format!("{PHONE} refused unreadable after 0"),
            format!("{PHONE} refused no_id after 0"),
            format!("{PHONE} refused another_phone after 0"),
            format!("{PHONE} refused another_store after 0"),
            format!("{PHONE} refused signature after 0"),
            format!("{PHONE} answer - - NothingDone"),
            format!("{PHONE} remove_this_phone - - NothingDone"),
        ]
    );
}

#[tokio::test]
async fn one_phones_refusals_past_the_most_a_minute_are_counted_and_not_written() {
    let home = Home::with(vec![an_ask("A")]).await;
    // On two links: the count is its phone's.
    let (mut one, mut two) = (home.linked().await, home.linked().await);
    for _ in 0..MOST_REFUSALS {
        for on in [&mut one, &mut two] {
            let id = on.asks_for(serde_json::json!("none")).await;
            assert!(is_refused(&on.outcome(id).await));
        }
    }
    let refused = home
        .log
        .said()
        .iter()
        .filter(|one| one.contains("refused"))
        .count();
    assert_eq!(refused, MOST_REFUSALS as usize);
}

#[tokio::test(start_paused = true)]
async fn the_first_refusal_written_after_some_that_were_not_says_how_many() {
    let phones = Phones::in_memory(HOME);
    for _ in 0..MOST_REFUSALS {
        assert_eq!(phones.writes_a_refusal(PHONE), Some(0));
    }
    assert_eq!(phones.writes_a_refusal(PHONE), None);
    assert_eq!(phones.writes_a_refusal(PHONE), None);
    assert_eq!(phones.writes_a_refusal(OTHER), Some(0));
    tokio::time::advance(REFUSALS_EVERY).await;
    assert_eq!(phones.writes_a_refusal(PHONE), Some(2));
    assert_eq!(phones.writes_a_refusal(PHONE), Some(0));
}

#[tokio::test]
async fn an_action_of_an_unknown_kind_or_field_is_refused_and_the_link_goes_on() {
    let home = Home::with(vec![an_ask("A")]).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;
    let mut beside =
        serde_json::to_value(act(&snapshot, answer(&snapshot.asks[0], "deny"))).unwrap();
    beside["for_ever"] = true.into();
    let mut a_kind = serde_json::to_value(act(&snapshot, Doing::RemoveThisPhone {})).unwrap();
    a_kind["doing"] = serde_json::json!({"write_terminal": {"chat": "C"}});

    for said in [beside, a_kind] {
        let id = on.asks_for(said).await;
        assert!(is_refused(&on.outcome(id).await));
    }
}

#[tokio::test]
async fn a_phone_start_under_the_kill_switch_is_refused_as_not_done_from_a_phone() {
    let home = Home::with(Vec::new()).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;
    home.window.stop_all().await.unwrap();

    let starts = [
        Doing::StartAgain {
            chat: "C".into(),
            run: "R".into(),
        },
        a_start(),
    ];
    for start in starts {
        let outcome = on.does(phone().unlocked(act(&snapshot, start))).await;

        let Outcome::Refused { why } = outcome else {
            panic!("{outcome:?}");
        };
        // Never "stopped": that would say a start works once every chat starts again.
        assert!(why.contains("from a phone"), "{why}");
        assert!(!why.contains("stopped"), "{why}");
    }
    assert!(on.reads().await.chats.is_empty(), "nothing was started");
}

fn a_start() -> Doing {
    Doing::Start {
        project: PROJECT.into(),
        workspace: "app".into(),
        persona: "steward".into(),
    }
}

#[tokio::test]
async fn a_phone_start_is_refused_as_not_done_from_a_phone_and_starts_nothing() {
    let home = Home::with(Vec::new()).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;

    let outcome = on.does(phone().unlocked(act(&snapshot, a_start()))).await;

    assert!(is_refused(&outcome), "{outcome:?}");
    assert!(on.reads().await.chats.is_empty(), "nothing was started");
}

#[tokio::test]
async fn a_stop_ends_the_run_the_phone_saw_and_never_a_later_one() {
    let home = Home::with(Vec::new()).await;
    let start = StartProgram {
        run: Some(RUN.into()),
        ..StartProgram::of(PROJECT, session::ProgramKind::Harness)
    };
    let program = home.window.start_program(start).await.unwrap();
    let mut on = home.linked().await;
    let snapshot = on.reads().await;
    let chat = snapshot.chats[0].chat.clone();
    assert_eq!(snapshot.chats[0].run.as_deref(), Some(RUN), "{program:?}");
    let stop = |run: &str| Doing::Stop {
        chat: chat.clone(),
        run: run.into(),
    };

    let late = on.does(act(&snapshot, stop("another run"))).await;
    assert_eq!(late, Outcome::Gone {});

    assert_eq!(on.does(act(&snapshot, stop(RUN))).await, Outcome::Done {});
}

/// A chat of the project's, numbered as the asks are, in the run [`RUN`].
async fn a_chat_runs(home: &Home) {
    let start = StartProgram {
        run: Some(RUN.into()),
        number: Some(CHAT),
        ..StartProgram::of(PROJECT, session::ProgramKind::Harness)
    };
    home.window.start_program(start).await.unwrap();
}

/// The phone's message `words` to the chat `snapshot` shows, at the last turn it shows.
fn a_message(snapshot: &Snapshot, words: &str) -> Doing {
    let chat = &snapshot.chats[0];
    Doing::Send {
        chat: chat.chat.clone(),
        run: chat.run.clone().expect("the chat runs"),
        last_turn: chat.turn.clone().expect("the home counts its turns"),
        words: words.into(),
    }
}

impl Home {
    /// Waits for the message the host hands the window, and says it was kept.
    async fn delivers(&mut self) -> MessageToDeliver {
        loop {
            let told = tokio::time::timeout(PATIENCE, self.told.recv()).await;
            if let Ok(Some(Told::Pushed(Pushed::DeliverMessage(message)))) = told {
                self.window
                    .message_delivered(message.question, AskOutcome::Done {})
                    .await
                    .unwrap();
                return message;
            }
            assert!(matches!(told, Ok(Some(_))), "no message was handed over");
        }
    }

    /// Whether the window was handed any message within a moment.
    async fn was_handed_a_message(&mut self) -> bool {
        loop {
            match tokio::time::timeout(Duration::from_millis(300), self.told.recv()).await {
                Ok(Some(Told::Pushed(Pushed::DeliverMessage(_)))) => return true,
                Ok(Some(_)) => {}
                Ok(None) | Err(_) => return false,
            }
        }
    }
}

#[tokio::test]
async fn a_message_is_handed_to_the_window_as_the_phones_once() {
    let mut home = Home::hearing(Vec::new(), Arc::new(AtomicU64::new(2))).await;
    a_chat_runs(&home).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;
    let sent = phone().unlocked(act(
        &snapshot,
        a_message(&snapshot, "Carry on.\nThen stop."),
    ));

    let id = on.asks_for(serde_json::to_value(&sent).unwrap()).await;
    let message = home.delivers().await;

    assert_eq!(on.outcome(id).await, Outcome::Done {});
    assert_eq!(message.project, PROJECT);
    assert_eq!(message.chat, CHAT);
    assert_eq!(message.program, snapshot.chats[0].chat);
    assert_eq!(message.run, RUN);
    assert_eq!(message.by, format!("phone:{PHONE}"));
    assert_eq!(message.words, "Carry on.\nThen stop.");

    // The same action again comes to what it came to, and hands nothing more over.
    assert_eq!(on.does(sent).await, Outcome::Done {});
    assert!(!home.was_handed_a_message().await);
    // Recorded once, with the phone and the chat, and never with the words.
    let chat = &snapshot.chats[0].chat;
    assert_eq!(
        home.log.said(),
        [
            format!("linked {PHONE}"),
            format!("{PHONE} send - {chat} Done")
        ]
    );
}

/// Only a window hands a phone's words to a chat, so nothing a phone sends reaches one that a home
/// settles for, and no Smart close of a window that comes back finds words typed behind it (#2226).
#[tokio::test]
async fn a_message_to_a_chat_whose_project_no_window_holds_is_refused() {
    let mut home = Home::hearing(Vec::new(), Arc::new(AtomicU64::new(2))).await;
    a_chat_runs(&home).await;
    // A client that is no window takes the place of the one there was, which goes.
    let (other, told) = linked_to(&home.host, Scope::Terminal).await;
    home.window = Arc::new(other);
    home.told = told;
    tokio::time::sleep(Duration::from_millis(400)).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;

    let outcome = on
        .does(phone().unlocked(act(&snapshot, a_message(&snapshot, "Carry on."))))
        .await;

    let Outcome::Refused { why } = outcome else {
        panic!("{outcome:?}");
    };
    assert!(why.contains("no purlis window"), "{why}");
}

#[tokio::test]
async fn a_message_written_before_the_chats_last_turn_is_changed_and_not_handed_over() {
    let turns = Arc::new(AtomicU64::new(2));
    let mut home = Home::hearing(Vec::new(), Arc::clone(&turns)).await;
    a_chat_runs(&home).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;
    turns.store(3, Ordering::SeqCst);

    let outcome = on
        .does(phone().unlocked(act(&snapshot, a_message(&snapshot, "Carry on."))))
        .await;

    assert_eq!(outcome, Outcome::Changed { ask: None });
    assert!(!home.was_handed_a_message().await);
}

#[tokio::test]
async fn a_message_to_a_chat_that_waits_on_an_ask_is_refused_and_answers_nothing() {
    let mut home = Home::hearing(vec![an_ask("A")], Arc::new(AtomicU64::new(1))).await;
    a_chat_runs(&home).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;

    let outcome = on
        .does(phone().unlocked(act(&snapshot, a_message(&snapshot, "yes"))))
        .await;

    let Outcome::Refused { why } = outcome else {
        panic!("{outcome:?}");
    };
    assert!(why.contains("question"), "{why}");
    assert!(!home.was_handed_a_message().await);
}

#[tokio::test]
async fn a_message_that_is_empty_too_long_or_holds_a_control_character_is_refused() {
    let mut home = Home::hearing(Vec::new(), Arc::new(AtomicU64::new(0))).await;
    a_chat_runs(&home).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;
    let too_long = "a".repeat(MOST_MESSAGE_BYTES + 1);

    let refused = [
        " \n",
        too_long.as_str(),
        "ok\u{1b}[2J",
        "ok\r",
        // Words shown in another order than the chat reads them, and a break no line's end is.
        "ok \u{202E}dne\u{202C}",
        "ok \u{2067}x\u{2069}",
        "ok\u{2028}then",
        "ok\u{2029}then",
    ];
    for words in refused {
        let outcome = on
            .does(phone().unlocked(act(&snapshot, a_message(&snapshot, words))))
            .await;

        assert!(is_refused(&outcome), "{words:?}: {outcome:?}");
    }
    assert!(!home.was_handed_a_message().await);
}

fn a_mark(snapshot: &Snapshot, digest: &str, mark: Mark) -> Doing {
    Doing::Mark {
        project: snapshot.asks[0].project.clone(),
        item: snapshot.asks[0].ask.clone(),
        digest: digest.into(),
        mark,
    }
}

impl Home {
    /// Waits for the mark the host hands the window, and says it ended in `outcome`.
    async fn keeps_a_mark(
        &mut self,
        outcome: AskOutcome,
    ) -> purlis_session_protocol::phones::MarkForAPhone {
        loop {
            let told = tokio::time::timeout(PATIENCE, self.told.recv()).await;
            if let Ok(Some(Told::Pushed(Pushed::MarkForAPhone(mark)))) = told {
                self.window
                    .phone_marked(mark.question, outcome)
                    .await
                    .unwrap();
                return mark;
            }
            assert!(matches!(told, Ok(Some(_))), "no mark was handed over");
        }
    }

    /// Whether the window was handed any mark within a moment.
    async fn was_handed_a_mark(&mut self) -> bool {
        loop {
            match tokio::time::timeout(Duration::from_millis(300), self.told.recv()).await {
                Ok(Some(Told::Pushed(Pushed::MarkForAPhone(_)))) => return true,
                Ok(Some(_)) => {}
                Ok(None) | Err(_) => return false,
            }
        }
    }
}

#[tokio::test]
async fn a_phones_snooze_of_an_ask_is_kept_by_the_window_that_gave_it_without_a_signature() {
    let mut home = Home::with(vec![an_ask("A")]).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;
    let digest = snapshot.asks[0].digest.clone();
    let until = snapshot.now + 3_600;
    let mark = a_mark(&snapshot, &digest, Mark::Snoozed { until });

    let id = on
        .asks_for(serde_json::to_value(act(&snapshot, mark)).unwrap())
        .await;
    let kept = home.keeps_a_mark(AskOutcome::Done {}).await;

    assert_eq!(on.outcome(id).await, Outcome::Done {});
    assert_eq!(
        (kept.project.as_str(), kept.chat, kept.ask.as_str()),
        (PROJECT, CHAT, "A")
    );
    assert_eq!(
        kept.mark,
        purlis_session_protocol::phones::PhoneMark::Snoozed { until }
    );
    assert_eq!(kept.by, format!("phone:{PHONE}"));
}

#[tokio::test]
async fn a_phones_seen_mark_is_kept_by_the_window() {
    let mut home = Home::with(vec![an_ask("A")]).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;
    let digest = snapshot.asks[0].digest.clone();

    let id = on
        .asks_for(
            serde_json::to_value(act(&snapshot, a_mark(&snapshot, &digest, Mark::Seen {})))
                .unwrap(),
        )
        .await;
    let kept = home.keeps_a_mark(AskOutcome::Done {}).await;

    assert_eq!(on.outcome(id).await, Outcome::Done {});
    assert_eq!(
        kept.mark,
        purlis_session_protocol::phones::PhoneMark::Seen {}
    );
}

#[tokio::test]
async fn a_mark_of_an_ask_that_shows_something_else_now_is_told_changed_and_not_handed_over() {
    let mut home = Home::with(vec![an_ask("A")]).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;

    let outcome = on
        .does(act(
            &snapshot,
            a_mark(&snapshot, "not-what-was-shown", Mark::Seen {}),
        ))
        .await;

    assert!(matches!(outcome, Outcome::Changed { .. }), "{outcome:?}");
    assert!(!home.was_handed_a_mark().await);
}

#[tokio::test]
async fn what_the_window_could_not_keep_is_what_the_phone_is_told() {
    let mut home = Home::with(vec![an_ask("A")]).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;
    let digest = snapshot.asks[0].digest.clone();

    let id = on
        .asks_for(
            serde_json::to_value(act(&snapshot, a_mark(&snapshot, &digest, Mark::Seen {})))
                .unwrap(),
        )
        .await;
    home.keeps_a_mark(AskOutcome::Refused {
        why: "the record could not be written".into(),
    })
    .await;

    assert!(is_refused(&on.outcome(id).await));
}

#[tokio::test]
async fn the_asks_the_window_says_snoozed_and_seen_are_in_every_phones_marks_while_held() {
    use purlis_session_protocol::phones::{AskSeen, AskSnoozed, PhoneSummary};
    let home = Home::with(vec![an_ask("A")]).await;
    home.window
        .phone_summary(
            PROJECT,
            PhoneSummary {
                snoozed: vec![
                    AskSnoozed {
                        chat: CHAT,
                        ask: "A".into(),
                        until: Some(1_797_503_600),
                    },
                    // Answered, or never given the host: no phone is told of it.
                    AskSnoozed {
                        chat: CHAT,
                        ask: "gone".into(),
                        until: None,
                    },
                ],
                seen: vec![AskSeen {
                    chat: CHAT,
                    ask: "A".into(),
                }],
                ..Default::default()
            },
        )
        .await
        .unwrap();
    let mut on = home.linked().await;

    let marks = on.reads().await.marks;

    assert_eq!(
        marks.snoozed,
        [purlis_client_protocol::Snoozed {
            project: PROJECT.into(),
            ask: "A".into(),
            until: Some(1_797_503_600),
        }]
    );
    assert_eq!(
        marks.seen,
        [purlis_client_protocol::AskNamed {
            project: PROJECT.into(),
            ask: "A".into(),
        }]
    );
}

#[tokio::test]
async fn removing_a_phone_ends_its_open_links_and_refuses_its_action_in_flight() {
    let mut home = Home::with(vec![an_ask("A")]).await;
    let mut on = home.linked().await;
    let quiet = home.linked().await;
    let snapshot = on.reads().await;

    home.window.remove_phone(PHONE).await.unwrap();

    tokio::time::timeout(PATIENCE, on.ends()).await.unwrap();
    tokio::time::timeout(PATIENCE, quiet.ends()).await.unwrap();
    assert!(home.admitted(&phone()).is_none());
    // Its action, begun before and carried out after.
    let deny = act(&snapshot, answer(&snapshot.asks[0], "deny"));
    let (kept, _) = tokio::sync::oneshot::channel();
    let outcome = home
        .host
        .act_of_a_phone(PHONE, serde_json::to_value(deny).unwrap(), |_| false, kept)
        .await;
    assert!(is_refused(&outcome), "{outcome:?}");
    assert!(home.window.phones().await.unwrap().phones.is_empty());
    assert!(names_kept_in(home.folder.path()).is_empty());
    assert!(
        home.log
            .said()
            .contains(&format!("removed {PHONE} by window"))
    );
    let mut changed = false;
    while let Ok(Some(told)) =
        tokio::time::timeout(Duration::from_millis(200), home.told.recv()).await
    {
        assert!(!matches!(told, Told::Pushed(Pushed::CarryAnswer(_))));
        changed |= matches!(told, Told::Pushed(Pushed::PhonesChanged {}));
    }
    assert!(changed, "the window is told its phones changed");
}

#[tokio::test]
async fn a_phone_may_remove_itself_signed_and_not_another_phone() {
    let home = Home::with(Vec::new()).await;
    let other = Keys::of(OTHER, 40);
    home.host.phones().unwrap().add(other.record()).unwrap();
    let mut on = home.linked().await;
    let snapshot = on.reads().await;

    // It names the other phone, signed by its own key.
    let mut of_the_other = act(&snapshot, Doing::RemoveThisPhone {});
    of_the_other.device = OTHER.into();
    let outcome = on.does(phone().unlocked(of_the_other)).await;
    assert!(is_refused(&outcome), "{outcome:?}");

    let itself = phone().unlocked(act(&snapshot, Doing::RemoveThisPhone {}));
    on.asks_for(serde_json::to_value(itself).unwrap()).await;
    tokio::time::timeout(PATIENCE, on.ends()).await.unwrap();

    let said = home.log.said();
    assert!(said.contains(&format!("{PHONE} refused another_phone after 0")));
    assert!(said.contains(&format!("removed {PHONE} by phone")));
    let left = home.window.phones().await.unwrap().phones;
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].device, OTHER);
}

#[tokio::test]
async fn a_phone_that_removes_itself_hears_it_was_done_before_its_link_ends() {
    let home = Home::with(Vec::new()).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;

    let itself = phone().unlocked(act(&snapshot, Doing::RemoveThisPhone {}));
    let id = on.asks_for(serde_json::to_value(itself).unwrap()).await;

    let outcome = on.outcome(id).await;
    assert!(matches!(outcome, Outcome::Done { .. }), "{outcome:?}");
    tokio::time::timeout(PATIENCE, on.ends()).await.unwrap();
    assert!(home.admitted(&phone()).is_none());
}

#[tokio::test]
async fn a_phone_link_that_opens_with_the_session_protocols_magic_is_ended() {
    let home = Home::with(Vec::new()).await;
    let linked = home.admitted(&phone()).unwrap();
    let (ours, theirs) = duplex(1 << 16);
    let (_, heard) = Heard::starting();
    let served = tokio::spawn(serving::serve(
        home.host.clone(),
        linked,
        theirs,
        heard,
        Pace::default(),
    ));

    let offered = version::offer(ours, &session::speaks()).await;

    assert!(offered.is_err());
    assert!(matches!(
        served.await.unwrap(),
        Err(version::Refused::NotThisProtocol)
    ));
}

#[tokio::test]
async fn a_terminal_removes_a_phone_and_a_host_given_no_phones_pairs_none() {
    let home = Home::with(Vec::new()).await;
    let (terminal, _told) = linked_to(&home.host, Scope::Terminal).await;
    assert_eq!(terminal.phones().await.unwrap().phones.len(), 1);
    terminal.remove_phone(PHONE).await.unwrap();
    terminal.remove_phone(PHONE).await.unwrap();
    assert_eq!(home.log.said(), [format!("removed {PHONE} by terminal")]);
    assert!(terminal.phones().await.unwrap().phones.is_empty());

    let folder = tempfile::tempdir().unwrap();
    let none = Hosting::running_with_its_switch_in(folder.path(), Echoes, StandIns::default());
    let (window, _told) = linked_to(&none, Scope::LocalUi).await;
    let refusal = window.phones().await.unwrap_err();
    assert_eq!(refusal.refusal().unwrap().code, session::NOT_ALLOWED);
}

#[tokio::test]
async fn a_message_to_a_chat_whose_turns_the_home_never_heard_is_refused() {
    let mut home = Home::with(Vec::new()).await;
    a_chat_runs(&home).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;
    let chat = &snapshot.chats[0];
    assert_eq!(chat.turn, None, "no turn is shown where none is counted");
    let sent = Doing::Send {
        chat: chat.chat.clone(),
        run: chat.run.clone().expect("the chat runs"),
        last_turn: format!("{}.0", snapshot.epoch),
        words: "Carry on.".into(),
    };

    let outcome = on.does(phone().unlocked(act(&snapshot, sent))).await;

    let Outcome::Refused { why } = outcome else {
        panic!("{outcome:?}");
    };
    assert!(why.contains("hears no turns"), "{why}");
    assert!(!home.was_handed_a_message().await);
}

#[tokio::test]
async fn a_message_the_window_could_not_hand_the_chat_comes_to_what_the_window_said() {
    let mut home = Home::hearing(Vec::new(), Arc::new(AtomicU64::new(1))).await;
    a_chat_runs(&home).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;
    let sent = phone().unlocked(act(&snapshot, a_message(&snapshot, "Carry on.")));

    let id = on.asks_for(serde_json::to_value(&sent).unwrap()).await;
    let message = loop {
        let told = tokio::time::timeout(PATIENCE, home.told.recv()).await;
        if let Ok(Some(Told::Pushed(Pushed::DeliverMessage(message)))) = told {
            break message;
        }
        assert!(matches!(told, Ok(Some(_))), "no message was handed over");
    };
    let at_work = AskOutcome::Refused {
        why: "this chat is at work, so nothing was sent".into(),
    };
    home.window
        .message_delivered(message.question, at_work)
        .await
        .unwrap();

    let Outcome::Refused { why } = on.outcome(id).await else {
        panic!("the window's refusal is the phone's");
    };
    assert!(why.contains("at work"), "{why}");
}

// What a phone's screens show, and a phone's read of a chat (#9913).

impl Home {
    /// Waits for the read the host hands the window, and answers it with `answer`.
    async fn reads_for_a_phone(
        &mut self,
        answer: purlis_session_protocol::phones::PhoneRead,
    ) -> purlis_session_protocol::phones::ReadForAPhone {
        loop {
            let told = tokio::time::timeout(PATIENCE, self.told.recv()).await;
            if let Ok(Some(Told::Pushed(Pushed::ReadForAPhone(read)))) = told {
                self.window.phone_read(read.question, answer).await.unwrap();
                return read;
            }
            assert!(matches!(told, Ok(Some(_))), "no read was handed over");
        }
    }

    /// Waits for the read the host hands the window, and leaves it unanswered.
    async fn handed_a_read(&mut self) -> purlis_session_protocol::phones::ReadForAPhone {
        loop {
            let told = tokio::time::timeout(PATIENCE, self.told.recv()).await;
            if let Ok(Some(Told::Pushed(Pushed::ReadForAPhone(read)))) = told {
                return read;
            }
            assert!(matches!(told, Ok(Some(_))), "no read was handed over");
        }
    }

    /// Whether the window was handed any read within a moment.
    async fn was_handed_a_read(&mut self) -> bool {
        loop {
            match tokio::time::timeout(Duration::from_millis(300), self.told.recv()).await {
                Ok(Some(Told::Pushed(Pushed::ReadForAPhone(_)))) => return true,
                Ok(Some(_)) => {}
                Ok(None) | Err(_) => return false,
            }
        }
    }
}

impl OnThePhone {
    /// Asks to read `what` of the chat `snapshot` shows, in the run `run`.
    async fn asks_to_read(
        &mut self,
        snapshot: &Snapshot,
        run: &str,
        what: purlis_client_protocol::Reads,
    ) -> u64 {
        self.asks_to_read_page(snapshot, run, what, None).await
    }

    /// [`Self::asks_to_read`], of the page `page`.
    async fn asks_to_read_page(
        &mut self,
        snapshot: &Snapshot,
        run: &str,
        what: purlis_client_protocol::Reads,
        page: Option<purlis_client_protocol::PageOf>,
    ) -> u64 {
        self.acts += 1;
        let read = purlis_client_protocol::ReadOf {
            chat: snapshot.chats[0].chat.clone(),
            run: run.into(),
            what,
            page,
        };
        self.says(&FromClient::Read {
            id: self.acts,
            read,
        })
        .await;
        self.acts
    }

    async fn reading(&mut self, of: u64) -> purlis_client_protocol::Reading {
        loop {
            match self.hears().await {
                Some(FromHome::ReadAnswer { id, read }) if id == of => return *read,
                Some(_) => {}
                None => panic!("the link ended before the read's answer"),
            }
        }
    }
}

#[tokio::test]
async fn a_read_is_handed_to_the_window_and_what_it_masked_reaches_the_phone() {
    use purlis_client_protocol::{ReadShown, Reading, Reads};
    use purlis_session_protocol::phones::{PhoneRead, PhoneReads};
    let mut home = Home::with(Vec::new()).await;
    a_chat_runs(&home).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;

    let id = on.asks_to_read(&snapshot, RUN, Reads::Report).await;
    let handed = home
        .reads_for_a_phone(PhoneRead::Report {
            text: Some("All tests pass. The token is ***.".into()),
        })
        .await;

    assert_eq!(
        on.reading(id).await,
        Reading::Shown(ReadShown::Report {
            text: Some("All tests pass. The token is ***.".into())
        })
    );
    assert_eq!(handed.project, PROJECT);
    assert_eq!(handed.chat, CHAT);
    assert_eq!(handed.program, snapshot.chats[0].chat);
    assert_eq!(handed.run, RUN);
    assert_eq!(handed.by, format!("phone:{PHONE}"));
    assert_eq!(handed.what, PhoneReads::Report);
    // A read is not an action: nothing of it is recorded.
    assert_eq!(home.log.said(), [format!("linked {PHONE}")]);
}

/// A window's page of `count` answers.
fn a_page_of(count: u64) -> purlis_session_protocol::phones::PhoneRead {
    use purlis_session_protocol::phones::{PhoneEntry, PhoneEntryKind, PhoneRead};
    PhoneRead::Conversation {
        entries: (1..=count)
            .map(|id| PhoneEntry {
                id,
                at: 1_797_500_000 + id,
                turn: Some(1),
                kind: PhoneEntryKind::Answered {
                    text: "The token is ***.".into(),
                },
                at_ms: Some((1_797_500_000 + id) * 1000),
            })
            .collect(),
        earlier: Some(1),
        from_start: true,
        cursor: Some(purlis_session_protocol::phones::PhoneChatCursor {
            epoch: "01J9ZQ4B000000000000000001".into(),
            count: count + 4,
        }),
    }
}

#[tokio::test]
async fn a_page_of_a_conversation_is_asked_of_the_window_and_reaches_the_phone_as_it_masked_it() {
    use purlis_client_protocol::{EntryKind, EntryShown, PageOf, ReadShown, Reading, Reads};
    use purlis_session_protocol::phones::{PhonePage, PhoneReads};
    let mut home = Home::with(Vec::new()).await;
    a_chat_runs(&home).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;

    let page = Some(PageOf::Before(51));
    let id = on
        .asks_to_read_page(&snapshot, RUN, Reads::Conversation, page)
        .await;
    let handed = home.reads_for_a_phone(a_page_of(1)).await;

    assert_eq!(
        on.reading(id).await,
        Reading::Shown(ReadShown::Conversation {
            entries: vec![EntryShown {
                id: 1,
                at: 1_797_500_001,
                turn: Some(1),
                kind: EntryKind::Answered {
                    text: "The token is ***.".into()
                },
                at_ms: Some(1_797_500_001_000),
            }],
            earlier: Some(1),
            from_start: true,
            cursor: Some(purlis_client_protocol::ChatCursor {
                epoch: "01J9ZQ4B000000000000000001".into(),
                count: 5,
            }),
        })
    );
    assert_eq!(handed.what, PhoneReads::Conversation);
    assert_eq!(handed.page, Some(PhonePage::Before(51)));
    assert_eq!(handed.run, RUN);
}

#[tokio::test]
async fn a_page_of_more_entries_than_a_page_holds_is_too_large() {
    use purlis_client_protocol::{Reading, Reads};
    let mut home = Home::with(Vec::new()).await;
    a_chat_runs(&home).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;

    let id = on.asks_to_read(&snapshot, RUN, Reads::Conversation).await;
    home.reads_for_a_phone(a_page_of(51)).await;

    assert_eq!(on.reading(id).await, Reading::TooLarge {});
}

#[tokio::test]
async fn a_phone_of_1_4_that_asks_for_a_conversation_is_refused_and_no_window_is_asked() {
    use purlis_client_protocol::{Reading, Reads};
    let mut home = Home::with(Vec::new()).await;
    a_chat_runs(&home).await;
    let mut on = home.linked_speaking(Pace::default(), 4).await;
    let snapshot = on.reads().await;

    let id = on.asks_to_read(&snapshot, RUN, Reads::Conversation).await;

    let Reading::Refused { why } = on.reading(id).await else {
        panic!("a phone before 1.5 has no conversation");
    };
    assert!(why.contains("1.5"), "{why}");
    assert!(!home.was_handed_a_read().await);
}

#[tokio::test]
async fn a_window_before_1_123_is_never_asked_for_a_conversation_and_the_phone_opens_it_there() {
    use purlis_client_protocol::{Reading, Reads};
    use purlis_session_protocol::phones::PhoneRead;
    let folder = tempfile::tempdir().unwrap();
    let host = Hosting::running_with_its_switch_in(folder.path(), Echoes, StandIns::default());
    let at_1_122 = Speaks::new([Version {
        major: 1,
        minor: 122,
    }]);
    let mut home = Home::with_a_window_of(folder, host, Vec::new(), at_1_122).await;
    a_chat_runs(&home).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;

    let id = on.asks_to_read(&snapshot, RUN, Reads::Conversation).await;

    assert_eq!(
        on.reading(id).await,
        Reading::OpenOnYourComputer {
            from_before: false,
            waits: false
        }
    );
    assert!(!home.was_handed_a_read().await);
    // What it does know, it is still asked.
    let id = on.asks_to_read(&snapshot, RUN, Reads::Report).await;
    home.reads_for_a_phone(PhoneRead::Report { text: None })
        .await;
    assert!(matches!(on.reading(id).await, Reading::Shown(_)));
}

#[tokio::test]
async fn a_page_of_anything_but_a_conversation_is_refused() {
    use purlis_client_protocol::{PageOf, Reading, Reads};
    let mut home = Home::with(Vec::new()).await;
    a_chat_runs(&home).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;

    let page = Some(PageOf::After(1));
    let id = on
        .asks_to_read_page(&snapshot, RUN, Reads::Report, page)
        .await;

    assert!(matches!(on.reading(id).await, Reading::Refused { .. }));
    assert!(!home.was_handed_a_read().await);
}

#[tokio::test]
async fn a_read_the_window_could_not_mask_reaches_the_phone_as_nothing_to_open_on_the_computer() {
    use purlis_client_protocol::{Reading, Reads};
    use purlis_session_protocol::phones::PhoneRead;
    let mut home = Home::with(Vec::new()).await;
    a_chat_runs(&home).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;

    // And whether that is because the chat is from before is handed on as the window says it.
    for (from_before, waits) in [(false, false), (true, false), (false, true)] {
        let id = on.asks_to_read(&snapshot, RUN, Reads::Changes).await;
        home.reads_for_a_phone(PhoneRead::OpenOnYourComputer { from_before, waits })
            .await;

        assert_eq!(
            on.reading(id).await,
            Reading::OpenOnYourComputer { from_before, waits }
        );
    }
}

#[tokio::test]
async fn an_answer_of_another_kind_than_the_phone_asked_for_shows_nothing() {
    use purlis_client_protocol::{Reading, Reads};
    use purlis_session_protocol::phones::PhoneRead;
    let mut home = Home::with(Vec::new()).await;
    a_chat_runs(&home).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;

    let id = on.asks_to_read(&snapshot, RUN, Reads::Report).await;
    home.reads_for_a_phone(PhoneRead::Changes {
        base: "main".into(),
        files: Vec::new(),
    })
    .await;

    assert_eq!(
        on.reading(id).await,
        Reading::OpenOnYourComputer {
            from_before: false,
            waits: false
        }
    );
}

#[tokio::test]
async fn a_read_too_large_to_send_reaches_the_phone_as_too_large() {
    use purlis_client_protocol::{Reading, Reads};
    use purlis_session_protocol::phones::PhoneRead;
    let mut home = Home::with(Vec::new()).await;
    a_chat_runs(&home).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;

    let id = on.asks_to_read(&snapshot, RUN, Reads::Changes).await;
    home.reads_for_a_phone(PhoneRead::TooLarge {}).await;

    assert_eq!(on.reading(id).await, Reading::TooLarge {});
}

#[tokio::test]
async fn a_phone_has_at_most_two_reads_at_work_and_one_answered_makes_room() {
    use purlis_client_protocol::{Reading, Reads};
    use purlis_session_protocol::phones::PhoneRead;
    let mut home = Home::with(Vec::new()).await;
    a_chat_runs(&home).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;

    let first = on.asks_to_read(&snapshot, RUN, Reads::Report).await;
    let handed = home.handed_a_read().await;
    on.asks_to_read(&snapshot, RUN, Reads::Changes).await;
    home.handed_a_read().await;
    let third = on.asks_to_read(&snapshot, RUN, Reads::Report).await;

    match on.reading(third).await {
        Reading::Refused { why } => assert!(why.contains("two things"), "{why}"),
        other => panic!("a third read at once was not refused: {other:?}"),
    }
    assert!(
        !home.was_handed_a_read().await,
        "the window was handed a third"
    );

    home.window
        .phone_read(handed.question, PhoneRead::Gone {})
        .await
        .unwrap();
    assert_eq!(on.reading(first).await, Reading::Gone {});
    on.asks_to_read(&snapshot, RUN, Reads::Report).await;
    home.handed_a_read().await;
}

#[tokio::test]
async fn a_read_of_another_run_than_the_chats_is_gone_and_no_window_is_asked() {
    use purlis_client_protocol::{Reading, Reads};
    let mut home = Home::with(Vec::new()).await;
    a_chat_runs(&home).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;

    let id = on
        .asks_to_read(&snapshot, "another run", Reads::Report)
        .await;

    assert_eq!(on.reading(id).await, Reading::Gone {});
    assert!(!home.was_handed_a_read().await);
}

#[tokio::test]
async fn the_snapshot_names_each_chat_and_carries_finished_work_and_the_marks_the_window_said() {
    use purlis_session_protocol::phones::{ChatFinished, ChatNamed, PhoneSummary, QuietUntil};
    let home = Home::with(Vec::new()).await;
    a_chat_runs(&home).await;
    home.window
        .phone_summary(
            PROJECT,
            PhoneSummary {
                name: Some("purlis".into()),
                chats: vec![ChatNamed {
                    chat: CHAT,
                    name: "Fix the flaky test".into(),
                }],
                finished: vec![ChatFinished {
                    chat: CHAT,
                    says: Some("All tests pass.".into()),
                    at: 1_797_500_008,
                }],
                quiet: Some(QuietUntil {
                    until: Some(1_797_503_600),
                }),
                away_since: Some(1_797_500_000),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    let mut on = home.linked().await;

    let snapshot = on.reads().await;

    let chat = &snapshot.chats[0];
    assert_eq!(chat.name.as_deref(), Some("Fix the flaky test"));
    assert_eq!(chat.project_name.as_deref(), Some("purlis"));
    assert_eq!(
        snapshot.finished,
        [purlis_client_protocol::FinishedShown {
            chat: chat.chat.clone(),
            says: Some("All tests pass.".into()),
            at: 1_797_500_008,
        }]
    );
    assert_eq!(
        snapshot.marks,
        purlis_client_protocol::Marks {
            quiet: Some(purlis_client_protocol::Quiet {
                until: Some(1_797_503_600)
            }),
            away: Some(purlis_client_protocol::Away {
                since: 1_797_500_000
            }),
            ..Default::default()
        }
    );
}

#[tokio::test]
async fn a_summary_of_a_project_the_window_does_not_hold_is_refused() {
    let home = Home::with(Vec::new()).await;

    let refused = home
        .window
        .phone_summary(
            "01J9OTHER0000000000000000",
            purlis_session_protocol::phones::PhoneSummary::default(),
        )
        .await;

    assert!(refused.is_err());
}

impl Home {
    /// Waits until the host's word on whether the person is at a phone is `at`.
    async fn comes_to_be_at_a_phone(&self, at: bool) {
        let given_up = tokio::time::Instant::now() + PATIENCE;
        while self.host.at_a_phone() != at {
            assert!(
                tokio::time::Instant::now() < given_up,
                "the host stayed at {}",
                !at
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// The next word the window is told of whether the person is at a phone.
    async fn told_at_a_phone(&mut self) -> bool {
        loop {
            let told = tokio::time::timeout(PATIENCE, self.told.recv()).await;
            if let Ok(Some(Told::Pushed(Pushed::AtAPhone { at }))) = told {
                return at;
            }
            assert!(matches!(told, Ok(Some(_))), "the window was not told");
        }
    }
}

#[tokio::test]
async fn no_phone_has_the_person_while_none_follows() {
    let home = Home::with(Vec::new()).await;

    assert!(!home.host.at_a_phone());
}

#[tokio::test]
async fn a_phone_that_follows_has_the_person_and_the_window_is_told() {
    let mut home = Home::with(Vec::new()).await;
    let mut on = home.linked().await;

    on.reads().await;

    assert!(home.host.at_a_phone());
    assert!(home.told_at_a_phone().await);
}

#[tokio::test]
async fn the_person_is_at_no_phone_once_the_phone_that_followed_ends_its_link() {
    let mut home = Home::with(Vec::new()).await;
    let mut on = home.linked().await;
    on.reads().await;
    assert!(home.told_at_a_phone().await);

    drop(on);

    assert!(!home.told_at_a_phone().await);
    assert!(!home.host.at_a_phone());
}

#[tokio::test]
async fn a_phone_linked_without_following_does_not_have_the_person() {
    let home = Home::with(Vec::new()).await;

    let _on = home.linked().await;

    // The link is served, and has not followed.
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(!home.host.at_a_phone());
}

#[tokio::test]
async fn a_removed_phone_no_longer_has_the_person() {
    let home = Home::with(Vec::new()).await;
    let mut on = home.linked().await;
    on.reads().await;

    home.window.remove_phone(PHONE).await.unwrap();

    home.comes_to_be_at_a_phone(false).await;
}

#[tokio::test]
async fn a_window_that_subscribes_while_a_phone_has_the_person_is_told_at_once() {
    let home = Home::with(Vec::new()).await;
    let mut on = home.linked().await;
    on.reads().await;
    home.comes_to_be_at_a_phone(true).await;

    let (_window, mut told) = linked_to(&home.host, Scope::LocalUi).await;

    loop {
        let heard = tokio::time::timeout(PATIENCE, told.recv()).await;
        if let Ok(Some(Told::Pushed(Pushed::AtAPhone { at }))) = heard {
            assert!(at);
            break;
        }
        assert!(matches!(heard, Ok(Some(_))), "the window was not told");
    }
}

#[tokio::test]
async fn a_phones_snooze_until_a_time_gone_by_is_refused_and_not_handed_over() {
    let mut home = Home::with(vec![an_ask("A")]).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;
    let digest = snapshot.asks[0].digest.clone();
    let until = snapshot.now - 1;

    let id = on
        .asks_for(
            serde_json::to_value(act(
                &snapshot,
                a_mark(&snapshot, &digest, Mark::Snoozed { until }),
            ))
            .unwrap(),
        )
        .await;

    assert!(!home.was_handed_a_mark().await);
    assert!(is_refused(&on.outcome(id).await));
}

#[tokio::test]
async fn a_phones_snooze_until_far_ahead_is_kept_for_the_longest_a_snooze_holds() {
    let mut home = Home::with(vec![an_ask("A")]).await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;
    let digest = snapshot.asks[0].digest.clone();
    let until = u64::MAX;

    let id = on
        .asks_for(
            serde_json::to_value(act(
                &snapshot,
                a_mark(&snapshot, &digest, Mark::Snoozed { until }),
            ))
            .unwrap(),
        )
        .await;
    let kept = home.keeps_a_mark(AskOutcome::Done {}).await;

    assert_eq!(on.outcome(id).await, Outcome::Done {});
    let purlis_session_protocol::phones::PhoneMark::Snoozed { until } = kept.mark else {
        panic!("not a snooze: {:?}", kept.mark);
    };
    assert!(until >= snapshot.now + LONGEST_SNOOZE_SECS, "{until}");
    assert!(
        until <= home.host.phones_clock() + LONGEST_SNOOZE_SECS,
        "{until}"
    );
}

/// A pace quick enough for a test: heard within a second, said again often.
fn quick() -> Pace {
    Pace {
        attends_every: Duration::from_millis(50),
        heard_within: Duration::from_secs(1),
        write_within: Duration::from_secs(1),
    }
}

#[tokio::test]
async fn a_phone_that_follows_and_is_heard_no_more_stops_having_the_person_and_the_window_is_told()
{
    let mut home = Home::with(Vec::new()).await;
    let mut on = home.linked_at(quick()).await;
    on.reads().await;
    assert!(home.told_at_a_phone().await);

    // Its link is up, and nothing comes over it: the phone's app is suspended, or its network
    // went.

    assert!(!home.told_at_a_phone().await);
    assert!(!home.host.at_a_phone());
    drop(on);
}

#[tokio::test]
async fn a_phone_that_follows_and_whose_link_still_hears_it_keeps_the_person() {
    let home = Home::with(Vec::new()).await;
    let mut on = home.linked_at(quick()).await;
    on.reads().await;
    on.pings();

    tokio::time::sleep(quick().heard_within * 3).await;

    assert!(home.host.at_a_phone());
    drop(on);
}

#[tokio::test]
async fn a_phone_that_takes_in_nothing_is_let_go_once_a_write_to_it_stalls() {
    let home = Home::with(vec![an_ask("A"), an_ask("B"), an_ask("C")]).await;
    let linked = home.admitted(&phone()).unwrap();
    // Room for the hello, and for little of a snapshot.
    let (ours, theirs) = duplex(256);
    let (_hear, heard) = Heard::starting();
    let served = tokio::spawn(serving::serve(
        home.host.clone(),
        linked,
        theirs,
        heard,
        quick(),
    ));
    let speaks = Speaks::new([Version {
        major: VERSION.0,
        minor: VERSION.1,
    }]);
    let (_, io) = version::offer_to(ours, &speaks, MAGIC).await.unwrap();
    let mut io = Framed::new(io, LengthDelimitedCodec::new());

    // It follows, and never reads what it is sent.
    let follow = serde_json::to_vec(&FromClient::Follow(Follow::default())).unwrap();
    io.send(bytes::Bytes::from(follow)).await.unwrap();

    let ended = tokio::time::timeout(PATIENCE, served).await;
    assert!(matches!(ended, Ok(Ok(Err(_)))), "{ended:?}");
    home.comes_to_be_at_a_phone(false).await;
    drop(io);
}

#[tokio::test(start_paused = true)]
async fn a_phones_word_left_unrenewed_lapses_on_a_timer_of_the_hosts_and_the_windows_hear_it() {
    let folder = tempfile::tempdir().unwrap();
    let host = Hosting::running_with_its_switch_in(folder.path(), Echoes, StandIns::default());
    host.phone_linked(PHONE);
    host.phone_attends(PHONE, 1);
    assert!(host.windows_told_at_a_phone());

    // Nothing renews it: its link's task is held up, or went without a word.
    host.phones_clock_moves_on(clients::DEVICE_ATTENDS_FOR_SECS + 1);
    tokio::time::sleep(Duration::from_secs(clients::DEVICE_ATTENDS_FOR_SECS + 2)).await;

    assert!(!host.windows_told_at_a_phone());
}

/// A task chat `CHAT` started, running in a run of its own.
async fn a_task_runs(home: &Home) {
    let start = StartProgram {
        run: Some("01J9ZQ3V7K8M2N4P6R8T0V2X5B".into()),
        number: Some(CHAT + 1),
        ..StartProgram::of(PROJECT, session::ProgramKind::Harness)
    };
    home.window.start_program(start).await.unwrap();
}

/// What the window says a phone's Chats tab shows of chat `CHAT` and of the task it started.
fn the_chats_tab() -> purlis_session_protocol::phones::PhoneSummary {
    use purlis_session_protocol::phones::{ChangedCount, ChatAbout, PhoneSummary};
    PhoneSummary {
        name: Some("purlis".into()),
        about: vec![
            ChatAbout {
                chat: CHAT,
                workspace: Some("smart-ide".into()),
                workspace_name: Some("smart-ide".into()),
                persona: Some("steward".into()),
                harness: Some("Claude Code".into()),
                ..ChatAbout::default()
            },
            ChatAbout {
                chat: CHAT + 1,
                parent: Some(CHAT),
                task: true,
                chat_state: Some("working".into()),
                last: Some(1_797_500_014),
                line: Some("Running the tests again.".into()),
                branch: Some("fix-the-flaky-test".into()),
                changed: Some(ChangedCount {
                    files: 2,
                    added: 14,
                    removed: 3,
                }),
                ..ChatAbout::default()
            },
        ],
        ..Default::default()
    }
}

#[tokio::test]
async fn a_phone_is_shown_what_the_window_says_the_chats_tab_shows_each_chat_named_by_its_id() {
    let home = Home::with(vec![an_ask("A")]).await;
    a_chat_runs(&home).await;
    a_task_runs(&home).await;
    home.window
        .phone_summary(PROJECT, the_chats_tab())
        .await
        .unwrap();
    let mut on = home.linked().await;

    let snapshot = on.reads().await;

    let of = |number: u32| {
        snapshot
            .chats
            .iter()
            .find(|chat| chat.number == Some(number))
            .unwrap_or_else(|| panic!("chat {number} is listed"))
    };
    let (starter, task) = (of(CHAT), of(CHAT + 1));
    assert_eq!(starter.kind.as_deref(), Some("chat"));
    assert_eq!(starter.workspace.as_deref(), Some("smart-ide"));
    assert_eq!(starter.workspace_name.as_deref(), Some("smart-ide"));
    assert_eq!(starter.persona.as_deref(), Some("steward"));
    assert_eq!(starter.harness.as_deref(), Some("Claude Code"));
    assert_eq!(starter.parent, None);
    assert_eq!(task.kind.as_deref(), Some("task"));
    assert_eq!(task.parent.as_deref(), Some(starter.chat.as_str()));
    assert_eq!(task.chat_state.as_deref(), Some("working"));
    assert_eq!(task.last, Some(1_797_500_014));
    assert_eq!(task.line.as_deref(), Some("Running the tests again."));
    assert_eq!(task.branch.as_deref(), Some("fix-the-flaky-test"));
    assert_eq!(
        task.changed,
        Some(purlis_client_protocol::ChangedShown {
            files: 2,
            added: 14,
            removed: 3,
        })
    );
    assert_eq!(
        snapshot.asks[0].ask_chat.as_deref(),
        Some(starter.chat.as_str())
    );
    assert_eq!(
        snapshot.projects,
        [purlis_client_protocol::ProjectShown {
            project: PROJECT.into(),
            name: Some("purlis".into()),
            starts: true,
        }]
    );
}

/// The phone's start of a chat in the project the window shows, on `words`.
fn a_chat_started_on(words: &str) -> Doing {
    Doing::StartChat {
        project: PROJECT.into(),
        words: words.into(),
    }
}

/// The number the window starts a phone's chat under.
const STARTED: u32 = CHAT + 5;

impl Home {
    /// Waits for the start the host hands the window, and starts its chat as the window does:
    /// the program first, then the word that it runs.
    async fn starts_a_chat(&mut self) -> purlis_session_protocol::phones::StartForAPhone {
        let start = self.is_handed_a_start().await;
        self.starts_the_chat_of(&start).await;
        start
    }

    async fn starts_the_chat_of(&self, start: &purlis_session_protocol::phones::StartForAPhone) {
        self.window
            .start_program(StartProgram {
                run: Some(RUN.into()),
                number: Some(STARTED),
                ..StartProgram::of(PROJECT, session::ProgramKind::Harness)
            })
            .await
            .unwrap();
        self.window
            .phone_started(
                start.question,
                &start.action,
                AskOutcome::Done {},
                Some(STARTED),
            )
            .await
            .unwrap();
    }

    async fn is_handed_a_start(&mut self) -> purlis_session_protocol::phones::StartForAPhone {
        loop {
            let told = tokio::time::timeout(PATIENCE, self.told.recv()).await;
            if let Ok(Some(Told::Pushed(Pushed::StartForAPhone(start)))) = told {
                return start;
            }
            assert!(matches!(told, Ok(Some(_))), "no start was handed over");
        }
    }

    /// Whether the window was handed any start within a moment.
    async fn was_handed_a_start(&mut self) -> bool {
        loop {
            match tokio::time::timeout(Duration::from_millis(300), self.told.recv()).await {
                Ok(Some(Told::Pushed(Pushed::StartForAPhone(_)))) => return true,
                Ok(Some(_)) => {}
                Ok(None) | Err(_) => return false,
            }
        }
    }

    /// A home whose window shows its project to phones.
    async fn showing_its_project() -> Home {
        let home = Self::with(Vec::new()).await;
        home.window
            .phone_summary(PROJECT, the_chats_tab())
            .await
            .unwrap();
        home
    }
}

#[tokio::test]
async fn a_chat_a_phone_starts_is_started_once_by_the_window_and_carries_the_actions_id() {
    let mut home = Home::showing_its_project().await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;
    let sent = phone().unlocked(act(&snapshot, a_chat_started_on("Fix the footer.")));

    let id = on.asks_for(serde_json::to_value(&sent).unwrap()).await;
    let start = home.starts_a_chat().await;

    assert_eq!(on.outcome(id).await, Outcome::Done {});
    assert_eq!(start.project, PROJECT);
    assert_eq!(start.words, "Fix the footer.");
    assert_eq!(start.by, format!("phone:{PHONE}"));
    assert_eq!(start.action, sent.action);
    let mut again = home.linked().await;
    let chats = again.reads().await.chats;
    assert_eq!(chats.len(), 1);
    assert_eq!(chats[0].number, Some(STARTED));
    assert_eq!(chats[0].action.as_deref(), Some(sent.action.as_str()));

    // The same action again comes to what it came to, and starts nothing more.
    assert_eq!(on.does(sent).await, Outcome::Done {});
    assert!(!home.was_handed_a_start().await);
    // Recorded once, with the phone and the chat, and never with the words.
    let said = home.log.said();
    let starts: Vec<_> = said
        .iter()
        .filter(|line| line.contains("start_chat"))
        .collect();
    assert_eq!(
        starts,
        [&format!("{PHONE} start_chat - {} Done", chats[0].chat)]
    );
}

#[tokio::test]
async fn a_chat_is_not_started_from_a_phone_without_its_unlock_or_in_a_project_no_window_shows() {
    let mut home = Home::showing_its_project().await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;

    let locked = on.does(act(&snapshot, a_chat_started_on("Go."))).await;
    let elsewhere = Doing::StartChat {
        project: "01J9PRJCT00000000000000009".into(),
        words: "Go.".into(),
    };
    let elsewhere = on.does(phone().unlocked(act(&snapshot, elsewhere))).await;
    let empty = on
        .does(phone().unlocked(act(&snapshot, a_chat_started_on(" \n"))))
        .await;

    assert!(is_refused(&locked), "{locked:?}");
    assert_eq!(elsewhere, Outcome::Gone {});
    assert!(is_refused(&empty), "{empty:?}");
    assert!(!home.was_handed_a_start().await);
}

#[tokio::test]
async fn no_chat_is_started_from_a_phone_while_every_chat_is_stopped() {
    let mut home = Home::showing_its_project().await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;
    assert!(snapshot.projects[0].starts);
    home.window.stop_all().await.unwrap();

    let outcome = on
        .does(phone().unlocked(act(&snapshot, a_chat_started_on("Go."))))
        .await;

    let Outcome::Refused { why } = outcome else {
        panic!("{outcome:?}");
    };
    assert!(why.contains("stopped"), "{why}");
    assert!(!home.was_handed_a_start().await);
    assert!(!home.linked().await.reads().await.projects[0].starts);
}

#[tokio::test]
async fn why_the_window_did_not_start_a_chat_is_what_the_phone_is_told() {
    let mut home = Home::showing_its_project().await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;
    let sent = phone().unlocked(act(&snapshot, a_chat_started_on("Go.")));

    let id = on.asks_for(serde_json::to_value(&sent).unwrap()).await;
    let start = home.is_handed_a_start().await;
    let why = "its harness profile is not approved";
    let refused = AskOutcome::Refused { why: why.into() };
    home.window
        .phone_started(start.question, &start.action, refused, None)
        .await
        .unwrap();

    assert_eq!(on.outcome(id).await, Outcome::Refused { why: why.into() });
}

#[tokio::test]
async fn a_chat_that_starts_after_its_phone_was_told_its_end_is_not_known_is_recorded_as_its_own() {
    let folder = tempfile::tempdir().unwrap();
    let host = Hosting::running_with_its_switch_in(folder.path(), Echoes, StandIns::default())
        .waiting_for_a_phones_start(Duration::from_millis(50));
    let mut home = Home::of(folder, host, Vec::new()).await;
    home.window
        .phone_summary(PROJECT, the_chats_tab())
        .await
        .unwrap();
    let mut on = home.linked().await;
    let snapshot = on.reads().await;
    let sent = phone().unlocked(act(&snapshot, a_chat_started_on("Fix the footer.")));

    assert_eq!(on.does(sent.clone()).await, Outcome::NotKnown {});
    let start = home.is_handed_a_start().await;
    home.starts_the_chat_of(&start).await;

    let chats = home.linked().await.reads().await.chats;
    assert_eq!(chats[0].action.as_deref(), Some(sent.action.as_str()));
    let started = format!("{PHONE} start_chat - {} Done", chats[0].chat);
    let said = home.log.said();
    assert!(said.contains(&started), "{said:?}");
    assert!(!said.iter().any(|line| line.contains("footer")), "{said:?}");
}

/// A home whose window shows its project to phones, and which waits a moment alone for a start.
async fn a_home_that_soon_stops_waiting() -> Home {
    let folder = tempfile::tempdir().unwrap();
    let host = Hosting::running_with_its_switch_in(folder.path(), Echoes, StandIns::default())
        .waiting_for_a_phones_start(Duration::from_millis(50));
    let home = Home::of(folder, host, Vec::new()).await;
    home.window
        .phone_summary(PROJECT, the_chats_tab())
        .await
        .unwrap();
    home
}

/// Why the start the phone asks for on `on` was refused.
async fn is_not_started(on: &mut OnThePhone, snapshot: &Snapshot) -> String {
    let sent = phone().unlocked(act(snapshot, a_chat_started_on("One more.")));
    match on.does(sent).await {
        Outcome::Refused { why } => why,
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn a_phones_sixth_start_in_a_minute_is_refused_and_handed_to_no_window() {
    let mut home = Home::showing_its_project().await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;
    for _ in 0..5 {
        let sent = phone().unlocked(act(&snapshot, a_chat_started_on("Go.")));
        let id = on.asks_for(serde_json::to_value(&sent).unwrap()).await;
        let start = home.is_handed_a_start().await;
        home.window
            .phone_started(start.question, &start.action, AskOutcome::Gone {}, None)
            .await
            .unwrap();
        assert_eq!(on.outcome(id).await, Outcome::Gone {});
    }

    let why = is_not_started(&mut on, &snapshot).await;

    assert!(why.contains("in the last minute"), "{why}");
    assert!(!home.was_handed_a_start().await);
}

#[tokio::test]
async fn a_phones_third_start_waits_for_one_of_two_under_way_also_once_neither_is_waited_for() {
    let mut home = a_home_that_soon_stops_waiting().await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;
    let mut starts = Vec::new();
    for _ in 0..2 {
        let sent = phone().unlocked(act(&snapshot, a_chat_started_on("Go.")));
        assert_eq!(on.does(sent).await, Outcome::NotKnown {});
        starts.push(home.is_handed_a_start().await);
    }

    let why = is_not_started(&mut on, &snapshot).await;
    assert!(why.contains("still starting"), "{why}");
    assert!(!home.was_handed_a_start().await);

    // The window says the end of one: there is room for another.
    home.starts_the_chat_of(&starts[0]).await;
    let sent = phone().unlocked(act(&snapshot, a_chat_started_on("Go.")));
    assert_eq!(on.does(sent).await, Outcome::NotKnown {});
    home.is_handed_a_start().await;
}

#[tokio::test]
async fn a_start_refused_after_its_phone_was_told_its_end_is_not_known_is_recorded_without_why() {
    let mut home = a_home_that_soon_stops_waiting().await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;
    let sent = phone().unlocked(act(&snapshot, a_chat_started_on("Fix the footer.")));
    assert_eq!(on.does(sent).await, Outcome::NotKnown {});
    let start = home.is_handed_a_start().await;

    let why = "its profile is not approved".to_owned();
    home.window
        .phone_started(
            start.question,
            &start.action,
            AskOutcome::Refused { why },
            None,
        )
        .await
        .unwrap();

    let said = home.log.said();
    let refused = format!("{PHONE} start_chat - - NothingDone");
    assert!(said.contains(&refused), "{said:?}");
    let told = |word: &str| said.iter().any(|line| line.contains(word));
    assert!(!told("footer") && !told("approved"), "{said:?}");
}

impl Home {
    /// The window's link ends, and the host hears it.
    async fn the_windows_link_ends(&mut self) {
        self.window.end_link();
        while tokio::time::timeout(PATIENCE, self.told.recv())
            .await
            .expect("the link ends")
            .is_some()
        {}
    }

    /// The window links again and holds its project there, as it does after its link ended.
    async fn the_window_links_again(&mut self) {
        let (window, told) = linked_to(&self.host, Scope::LocalUi).await;
        window
            .hold_project(PROJECT, self.folder.path().to_str().unwrap())
            .await
            .unwrap();
        window.hold_asks(PROJECT, Vec::new()).await.unwrap();
        window
            .phone_summary(PROJECT, the_chats_tab())
            .await
            .unwrap();
        (self.window, self.told) = (Arc::new(window), told);
    }
}

#[tokio::test]
async fn a_start_whose_windows_link_ended_is_recorded_and_opens_once_the_window_links_again() {
    let mut home = Home::showing_its_project().await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;
    let mut starts = Vec::new();
    for _ in 0..2 {
        let sent = phone().unlocked(act(&snapshot, a_chat_started_on("Fix the footer.")));
        on.asks_for(serde_json::to_value(&sent).unwrap()).await;
        starts.push(home.is_handed_a_start().await);
    }

    home.the_windows_link_ends().await;
    // Both are told at once, in either order.
    for _ in &starts {
        assert_eq!(on.next_outcome().await, Outcome::NotKnown {});
    }
    home.the_window_links_again().await;

    // The window is still starting both.
    let why = is_not_started(&mut on, &snapshot).await;
    assert!(why.contains("still starting"), "{why}");
    let start = &starts[0];
    home.starts_the_chat_of(start).await;

    let chats = home.linked().await.reads().await.chats;
    assert_eq!(chats[0].action.as_deref(), Some(start.action.as_str()));
    let started = format!("{PHONE} start_chat - {} Done", chats[0].chat);
    let said = home.log.said();
    assert!(said.contains(&started), "{said:?}");
    // And there is room for another.
    let sent = phone().unlocked(act(&snapshot, a_chat_started_on("Go.")));
    on.asks_for(serde_json::to_value(&sent).unwrap()).await;
    home.is_handed_a_start().await;
}

#[tokio::test]
async fn a_chat_that_ended_before_its_window_said_it_started_is_recorded_by_its_id() {
    let mut home = Home::showing_its_project().await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;
    let sent = phone().unlocked(act(&snapshot, a_chat_started_on("Go.")));
    let id = on.asks_for(serde_json::to_value(&sent).unwrap()).await;
    let start = home.is_handed_a_start().await;
    let program = home
        .window
        .start_program(StartProgram {
            run: Some(RUN.into()),
            number: Some(STARTED),
            ..StartProgram::of(PROJECT, session::ProgramKind::Harness)
        })
        .await
        .unwrap();
    home.window.close(&program).await.unwrap();

    home.window
        .phone_started(
            start.question,
            &start.action,
            AskOutcome::Done {},
            Some(STARTED),
        )
        .await
        .unwrap();

    assert_eq!(on.outcome(id).await, Outcome::Done {});
    let said = home.log.said();
    let started = format!("{PHONE} start_chat - {program} Done");
    assert!(said.contains(&started), "{said:?}");
}

#[tokio::test]
async fn a_chat_this_host_cannot_name_is_recorded_as_started_and_unnamed() {
    let mut home = Home::showing_its_project().await;
    let mut on = home.linked().await;
    let snapshot = on.reads().await;
    // A chat on a pool's runner is none of this host's programs; nor may it have a number.
    for number in [Some(STARTED), None] {
        let sent = phone().unlocked(act(&snapshot, a_chat_started_on("Go.")));
        let id = on.asks_for(serde_json::to_value(&sent).unwrap()).await;
        let start = home.is_handed_a_start().await;
        home.window
            .phone_started(start.question, &start.action, AskOutcome::Done {}, number)
            .await
            .unwrap();
        assert_eq!(on.outcome(id).await, Outcome::Done {});
    }

    let said = home.log.said();
    let unnamed = format!("{PHONE} start_chat - unnamed Done");
    let times = said.iter().filter(|line| **line == unnamed).count();
    assert_eq!(times, 2, "{said:?}");
}

#[tokio::test]
async fn a_window_before_1_126_is_never_asked_to_start_a_chat_and_its_project_takes_none() {
    let folder = tempfile::tempdir().unwrap();
    let host = Hosting::running_with_its_switch_in(folder.path(), Echoes, StandIns::default());
    let at_1_124 = Speaks::new([Version {
        major: 1,
        minor: 124,
    }]);
    let mut home = Home::with_a_window_of(folder, host, Vec::new(), at_1_124).await;
    home.window
        .phone_summary(PROJECT, the_chats_tab())
        .await
        .unwrap();
    let mut on = home.linked().await;
    let snapshot = on.reads().await;

    assert!(!snapshot.projects[0].starts);
    let outcome = on
        .does(phone().unlocked(act(&snapshot, a_chat_started_on("Go."))))
        .await;
    assert!(is_refused(&outcome), "{outcome:?}");
    assert!(!home.was_handed_a_start().await);
}

#[tokio::test]
async fn a_chat_whose_window_says_nothing_of_it_is_shown_as_before() {
    let home = Home::with(vec![an_ask("A")]).await;
    a_chat_runs(&home).await;
    let mut on = home.linked().await;

    let snapshot = on.reads().await;

    let chat = &snapshot.chats[0];
    assert_eq!(
        (
            chat.kind.as_deref(),
            chat.workspace.as_deref(),
            chat.persona.as_deref()
        ),
        (None, None, None),
        "nothing is made up where the window said nothing"
    );
    assert_eq!(
        snapshot.asks[0].ask_chat.as_deref(),
        Some(chat.chat.as_str())
    );
    assert!(snapshot.projects.is_empty());
}

#[tokio::test]
async fn a_phone_of_1_3_is_sent_none_of_what_1_4_added() {
    let home = Home::with(vec![an_ask("A")]).await;
    a_chat_runs(&home).await;
    a_task_runs(&home).await;
    home.window
        .phone_summary(PROJECT, the_chats_tab())
        .await
        .unwrap();
    let mut on = home.linked_speaking(Pace::default(), 3).await;

    let snapshot = on.reads().await;

    assert_eq!(snapshot.chats.len(), 2, "both chats are listed");
    for chat in &snapshot.chats {
        assert_eq!(
            chat,
            &chat.clone().known_at(3),
            "1.3 has none of {chat:?}'s 1.4 fields"
        );
        assert!(chat.run.is_some(), "what 1.3 had is kept");
    }
    assert_eq!(snapshot.asks[0].ask_chat, None);
    assert!(snapshot.projects.is_empty());
    assert_eq!(snapshot.home_name, None);
}

#[tokio::test]
async fn a_project_a_window_names_reaches_a_following_phone_of_1_4_and_never_one_of_1_3() {
    let home = Home::with(Vec::new()).await;
    let mut now = home.linked().await;
    let mut then = home.linked_speaking(Pace::default(), 3).await;
    assert!(now.reads().await.projects.is_empty());
    then.reads().await;

    home.window
        .phone_summary(PROJECT, the_chats_tab())
        .await
        .unwrap();

    let projects = loop {
        match now.hears().await {
            Some(FromHome::Change(change)) => {
                if let Moved::Projects(projects) = change.moved {
                    break projects;
                }
            }
            other => panic!("not a change: {other:?}"),
        }
    };
    assert_eq!(
        projects,
        [purlis_client_protocol::ProjectShown {
            project: PROJECT.into(),
            name: Some("purlis".into()),
            starts: true,
        }]
    );
    // The older phone's next frame is the next change it knows, and never the projects.
    home.window
        .hold_asks(PROJECT, vec![an_ask("B")])
        .await
        .unwrap();
    match then.hears().await {
        Some(FromHome::Change(change)) => {
            assert!(matches!(change.moved, Moved::Ask(_)), "{change:?}");
        }
        other => panic!("not a change: {other:?}"),
    }
}

#[tokio::test]
async fn a_phone_of_1_3_is_not_sent_a_chat_again_where_only_a_1_4_field_of_it_moved() {
    let home = Home::with(vec![an_ask("A")]).await;
    a_chat_runs(&home).await;
    a_task_runs(&home).await;
    home.window
        .phone_summary(PROJECT, the_chats_tab())
        .await
        .unwrap();
    let mut now = home.linked().await;
    let mut then = home.linked_speaking(Pace::default(), 3).await;
    now.reads().await;
    then.reads().await;

    let mut idle = the_chats_tab();
    idle.about[1].chat_state = Some("idle".into());
    home.window.phone_summary(PROJECT, idle).await.unwrap();

    match now.hears().await {
        Some(FromHome::Change(change)) => {
            let Moved::Chat(chat) = change.moved else {
                panic!("not a chat: {change:?}");
            };
            assert_eq!(chat.chat_state.as_deref(), Some("idle"));
        }
        other => panic!("not a change: {other:?}"),
    }
    // The older phone's next frame is the next change it can tell from what it holds.
    home.window
        .hold_asks(PROJECT, vec![an_ask("A"), an_ask("B")])
        .await
        .unwrap();
    match then.hears().await {
        Some(FromHome::Change(change)) => {
            assert!(matches!(change.moved, Moved::Ask(_)), "{change:?}");
        }
        other => panic!("not a change: {other:?}"),
    }
}

#[tokio::test]
async fn a_chat_state_that_is_not_one_of_the_eight_is_never_passed_on() {
    let home = Home::with(vec![an_ask("A")]).await;
    a_chat_runs(&home).await;
    a_task_runs(&home).await;
    let mut said = the_chats_tab();
    said.about[1].chat_state = Some("Pay now at example.com".into());
    home.window.phone_summary(PROJECT, said).await.unwrap();
    let mut on = home.linked().await;

    let snapshot = on.reads().await;

    assert!(
        snapshot.chats.iter().all(|chat| chat.chat_state.is_none()),
        "{:?}",
        snapshot.chats
    );
}

#[tokio::test]
async fn every_string_a_window_says_of_a_chat_is_clipped_before_a_phone_is_sent_it() {
    use purlis_session_protocol::phones::{MOST_ABOUT_LINE_BYTES, MOST_ABOUT_NAME_BYTES};
    let home = Home::with(vec![an_ask("A")]).await;
    a_chat_runs(&home).await;
    a_task_runs(&home).await;
    let long = "é".repeat(10_000);
    let mut said = the_chats_tab();
    said.name = Some(long.clone());
    said.chats = [CHAT, CHAT + 1]
        .map(|chat| purlis_session_protocol::phones::ChatNamed {
            chat,
            name: long.clone(),
        })
        .into();
    for about in &mut said.about {
        about.workspace = Some(long.clone());
        about.workspace_name = Some(long.clone());
        about.persona = Some(long.clone());
        about.harness = Some(long.clone());
        about.branch = Some(long.clone());
        about.line = Some(long.clone());
    }
    home.window.phone_summary(PROJECT, said).await.unwrap();
    let mut on = home.linked().await;

    let snapshot = on.reads().await;

    assert_eq!(snapshot.chats.len(), 2);
    for chat in &snapshot.chats {
        for name in [
            &chat.name,
            &chat.project_name,
            &chat.workspace_name,
            &chat.persona,
            &chat.harness,
            &chat.branch,
        ] {
            let name = name.as_deref().expect("a name clipped, not dropped");
            assert!(name.len() <= MOST_ABOUT_NAME_BYTES, "{} bytes", name.len());
        }
        let line = chat.line.as_deref().expect("a line clipped, not dropped");
        assert!(line.len() <= MOST_ABOUT_LINE_BYTES, "{} bytes", line.len());
        assert_eq!(
            chat.workspace, None,
            "a filed name too long to be one is not sent, as a clipped one would name another"
        );
    }
    let project = snapshot.projects[0]
        .name
        .as_deref()
        .expect("a name clipped");
    assert!(
        project.len() <= MOST_ABOUT_NAME_BYTES,
        "{} bytes",
        project.len()
    );
}

#[tokio::test(start_paused = true)]
async fn an_old_link_of_a_phone_that_ends_leaves_the_person_at_the_phone_by_its_newer_link() {
    let folder = tempfile::tempdir().unwrap();
    let host = Hosting::running_with_its_switch_in(folder.path(), Echoes, StandIns::default());
    host.phone_linked(PHONE);
    host.phone_attends(PHONE, 1);
    host.phone_attends(PHONE, 2);

    host.phone_unlinked(PHONE, 1);

    assert!(host.at_a_phone());
    assert!(host.windows_told_at_a_phone());
}

#[tokio::test(start_paused = true)]
async fn an_old_link_of_a_phone_heard_no_more_leaves_the_person_at_the_phone_by_its_newer_link() {
    let folder = tempfile::tempdir().unwrap();
    let host = Hosting::running_with_its_switch_in(folder.path(), Echoes, StandIns::default());
    host.phone_linked(PHONE);
    host.phone_attends(PHONE, 1);
    host.phone_attends(PHONE, 2);

    host.phone_unheard(PHONE, 1);

    assert!(host.at_a_phone());
    assert!(host.windows_told_at_a_phone());
}

#[tokio::test(start_paused = true)]
async fn the_person_leaves_a_phone_once_the_last_of_its_links_stops_having_them() {
    let folder = tempfile::tempdir().unwrap();
    let host = Hosting::running_with_its_switch_in(folder.path(), Echoes, StandIns::default());
    host.phone_linked(PHONE);
    host.phone_attends(PHONE, 1);
    host.phone_attends(PHONE, 2);

    host.phone_unlinked(PHONE, 1);
    host.phone_unheard(PHONE, 2);

    assert!(!host.at_a_phone());
    assert!(!host.windows_told_at_a_phone());
}

#[tokio::test(start_paused = true)]
async fn a_window_too_full_to_hear_the_person_left_the_phone_is_told_again_on_a_timer() {
    let folder = tempfile::tempdir().unwrap();
    let host = Hosting::running_with_its_switch_in(folder.path(), Echoes, StandIns::default());
    let (told, mut queued) = tokio::sync::mpsc::channel(1);
    host.a_window_told_at_a_phone_on(told.clone());
    host.phone_linked(PHONE);
    host.phone_attends(PHONE, 1);
    assert!(matches!(
        queued.try_recv(),
        Ok(Pushed::AtAPhone { at: true })
    ));
    told.try_send(Pushed::PhonesChanged {}).unwrap();

    // Its queue is full as the phone goes, and nothing else moves after.
    host.phone_unlinked(PHONE, 1);
    assert!(host.windows_told_at_a_phone());
    let _ = queued.try_recv();
    tokio::time::sleep(Duration::from_secs(5)).await;

    let mut told_left = false;
    while let Ok(pushed) = queued.try_recv() {
        told_left |= matches!(pushed, Pushed::AtAPhone { at: false });
    }
    assert!(told_left, "the window was not told again");
    assert!(!host.windows_told_at_a_phone());
}

/// Homes of the one project whose folder it names.
struct HomeOfItsProject(String);

impl crate::Homes for HomeOfItsProject {
    fn is_the_home(&self) -> Result<bool, String> {
        Ok(true)
    }
    fn is_a_runners(&self) -> Result<bool, String> {
        Ok(false)
    }
    fn still_there(&self, _: &session::AtHome) -> Result<(), String> {
        Ok(())
    }
    fn kept(&self) -> Result<Vec<session::AtHome>, String> {
        Ok(vec![session::AtHome {
            project: PROJECT.into(),
            path: self.0.clone(),
            stands: session::HomeStands::Open,
        }])
    }
    fn open(&self, _: &std::path::Path, _: Option<&str>) -> Result<session::AtHome, String> {
        Err("nothing is opened here".into())
    }
    fn dealt(&self, _: &std::path::Path) -> Result<u32, String> {
        Ok(0)
    }
    fn deals(&self, _: &std::path::Path, _: u32, _: Option<&str>) -> Result<(), String> {
        Ok(())
    }
    fn starts(&self, _: &std::path::Path, _: &crate::ChatAtHome) -> Result<(), String> {
        Ok(())
    }
    fn began(
        &self,
        _: &std::path::Path,
        _: &str,
        _: Option<&str>,
        _: Option<u32>,
    ) -> Result<(), String> {
        Ok(())
    }
    fn is_over(&self, _: &std::path::Path, _: &str, _: Option<&str>) -> Result<(), String> {
        Ok(())
    }
    fn leave(&self, path: &std::path::Path) -> crate::Left {
        crate::Left {
            root: path.to_owned(),
            was: Ok(false),
        }
    }
}

/// #10618: a project's home starts chats with no window, and none for a phone, whose start a window
/// takes as before.
#[tokio::test]
async fn a_projects_home_with_no_window_starts_no_chat_for_a_phone() {
    let mut home = Home::showing_its_project().await;
    let path = home.folder.path().display().to_string();
    home.host
        .clone()
        .being_home_with(HomeOfItsProject(path))
        .open_its_projects();
    let mut on = home.linked().await;
    let snapshot = on.reads().await;
    home.the_windows_link_ends().await;

    let sent = phone().unlocked(act(&snapshot, a_chat_started_on("Go.")));
    let came_to = on.does(sent).await;

    assert!(
        matches!(came_to, Outcome::Gone {} | Outcome::Refused { .. }),
        "{came_to:?}"
    );
    assert!(home.linked().await.reads().await.chats.is_empty());
    let itself = crate::NamedChat {
        project: PROJECT.into(),
        ..crate::NamedChat::default()
    };
    home.host
        .start_as_home(itself, None)
        .await
        .expect("the premise: it is the home and starts one itself");
}
