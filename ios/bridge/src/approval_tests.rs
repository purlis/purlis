// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The phone's approval keys (ADR 0136 as amended 2026-12-26): what it brings as it pairs, the
//! change of an old key for a new one against the home's own end, and what the phone says of it.

use purlis_client_protocol::pairing::{BringsKey, Replaces};
use purlis_client_protocol::signed::key_name;
use purlis_client_protocol::{Approves, ApprovesWith, Doing, Unlock};
use sha2::Sha256;

use super::*;
use crate::approval::{
    self, BiometryStands, Going, HeldKeys, KeysNow, Phone, ReadsOnly, Step, WhichKey,
};

/// The last day of the old key.
const LAST_DAY: u64 = 90_000;

fn next_key() -> SigningKey {
    SigningKey::from_slice(&[4; 32]).unwrap()
}

fn name(key: &SigningKey) -> String {
    key_name(&PhoneKey::read(&public(key)).unwrap())
}

fn both() -> HeldKeys {
    HeldKeys {
        signing: Some(public(&signing_key())),
        next: Some(public(&next_key())),
    }
}

fn only_the_first() -> HeldKeys {
    HeldKeys {
        next: None,
        ..both()
    }
}

fn old_key(waiting: Option<String>) -> Approves {
    Approves {
        with: ApprovesWith::OldKey { until: LAST_DAY },
        waiting,
    }
}

fn by_key(key: &SigningKey) -> Approves {
    Approves {
        with: ApprovesWith::ApprovalKey { key: name(key) },
        waiting: None,
    }
}

fn nothing(waiting: Option<String>) -> Approves {
    Approves {
        with: ApprovesWith::Nothing {},
        waiting,
    }
}

fn holding(approves: Approves) -> Snapshot {
    Snapshot {
        approves: Some(approves),
        ..snapshot(7)
    }
}

const REACHED: Going = Going {
    reached: true,
    told: true,
    giving: false,
    acting: false,
};

const FACE: Phone = Phone {
    biometry: Biometry::Face,
    stands: BiometryStands::Ready,
    gone: false,
    outlasts: false,
};

// ---- Pairing ----

/// Pairs `pairing` with the home's own end, which reads the introduction and refuses: what it read,
/// with the handshake's hash.
async fn introduced(
    pairing: &Pairing,
    identity: Identity,
    approves: bool,
) -> (Vec<u8>, Introduction) {
    let (phone_end, home_end) = tokio::io::duplex(1 << 17);
    let home = tokio::spawn(async move {
        let code = PairingCode::from_bytes(CODE);
        let mut link = home_link::answer(home_end, &identity, Some(&code))
            .await
            .unwrap();
        let said = serde_json::from_slice(&link.heard().await.unwrap()).unwrap();
        let refused = HomeSays::NotPaired { why: "read".into() };
        link.say(&serde_json::to_vec(&refused).unwrap())
            .await
            .unwrap();
        (link.hash().to_vec(), said)
    });
    phone_bringing(pairing, phone_end, approves).await;
    home.await.unwrap()
}

#[tokio::test]
async fn an_introduction_names_the_kind_of_key_and_the_unlock_it_takes() {
    let identity = home_identity();
    let pairing = pairing(&identity);
    let (hash, said) = introduced(&pairing, identity, true).await;
    assert!(introduction_holds(&hash, &said), "{said:?}");
    let unlock = Unlock::Touch;
    assert_eq!(said.approves, Some(BringsKey::ApprovalKey { unlock }));
    assert_eq!(said.replaces, None);
}

#[tokio::test]
async fn a_phone_with_no_face_id_or_touch_id_says_that_it_brings_no_approval_key() {
    let identity = home_identity();
    let pairing = pairing(&identity);
    let (_, said) = introduced(&pairing, identity, false).await;
    assert_eq!(said.approves, Some(BringsKey::Nothing {}));
    assert_eq!((said.signing_key.as_str(), said.signing_signature.as_str()), ("", ""));
}

#[tokio::test]
async fn a_phone_that_pairs_again_names_the_device_it_was_signed_by_the_key_it_had() {
    let identity = home_identity();
    let pairing = Pairing::new(scanned(&identity), vec![5; 32], Some(DEVICE.into())).unwrap();
    let (hash, said) = introduced(&pairing, identity, true).await;
    let Some(Replaces { device, signature }) = said.replaces else {
        panic!("it names the device it was");
    };
    assert_eq!(device, DEVICE);
    let old = SigningKey::from_slice(&[3; 32]).unwrap();
    let old = PhoneKey::read(&public(&old)).unwrap();
    assert!(old.signed(&signed::replaces_bytes(&hash, DEVICE), &unhex(&signature)));
}

async fn read_link_frame(home: &mut DuplexStream) -> Vec<u8> {
    let length = home.read_u16().await.unwrap();
    let mut frame = vec![0u8; usize::from(length)];
    home.read_exact(&mut frame).await.unwrap();
    frame
}

/// The private half of the older home's link key.
const OLDER_HOME: [u8; 32] = [9; 32];

/// **A home whose phone link is 1.0**, from before the kinds of key: what it reads of the phone's
/// introduction, or none where the phone sent none.
async fn an_older_home(mut home: DuplexStream) -> Option<Introduction> {
    let mut magic = [0u8; 8];
    home.read_exact(&mut magic).await.unwrap();
    let hello: serde_json::Value =
        serde_json::from_slice(&read_link_frame(&mut home).await).unwrap();
    assert_eq!(hello["versions"], serde_json::json!([{ "major": 1, "minor": 1 }]));
    let answer = br#"{"accept":{"major":1,"minor":0}}"#;
    home.write_all(&magic).await.unwrap();
    home.write_u16(u16::try_from(answer.len()).unwrap())
        .await
        .unwrap();
    home.write_all(answer).await.unwrap();

    let mut shared = Sha256::new();
    shared.update(b"purlis phone pairing code, version 1\0");
    shared.update(CODE);
    let shared: [u8; 32] = shared.finalize().into();
    let bound = format!("purlis phone link; for pairing; offered 1.1; agreed 1.0; to {HOME}");
    let mut state = snow::Builder::new("Noise_XKpsk0_25519_ChaChaPoly_BLAKE2s".parse().unwrap())
        .local_private_key(&OLDER_HOME)
        .and_then(|built| built.prologue(bound.as_bytes()))
        .and_then(|built| built.psk(0, &shared))
        .and_then(snow::Builder::build_responder)
        .unwrap();
    let mut plain = vec![0u8; 65_535];
    let first = read_link_frame(&mut home).await;
    state.read_message(&first, &mut plain).unwrap();
    let mut second = vec![0u8; 256];
    let length = state.write_message(&[], &mut second).unwrap();
    home.write_u16(u16::try_from(length).unwrap()).await.unwrap();
    home.write_all(&second[..length]).await.unwrap();
    let third = read_link_frame(&mut home).await;
    state.read_message(&third, &mut plain).unwrap();
    let mut link = state.into_transport_mode().unwrap();
    let length = home.read_u16().await.ok()?;
    let mut sealed = vec![0u8; usize::from(length)];
    home.read_exact(&mut sealed).await.unwrap();
    let length = link.read_message(&sealed, &mut plain).unwrap();
    Some(serde_json::from_slice(&plain[1..length]).unwrap())
}

#[tokio::test]
async fn an_older_home_is_told_nothing_of_kinds_and_takes_no_phone_that_only_reads() {
    for approves in [true, false] {
        let identity = Identity {
            device: HOME.into(),
            key: LinkKey::from_private(zeroize::Zeroizing::new(OLDER_HOME)).unwrap(),
        };
        let pairing = Pairing::new(scanned(&identity), vec![5; 32], Some(DEVICE.into())).unwrap();
        let (phone_end, home_end) = tokio::io::duplex(1 << 17);
        let home = tokio::spawn(an_older_home(home_end));
        let phone = phone_bringing(&pairing, phone_end, approves);
        let seen = tokio::time::timeout(Duration::from_secs(5), phone).await;
        let said = home.await.unwrap();
        if approves {
            let said = said.expect("a phone with a key introduces itself");
            assert!(!said.signing_key.is_empty());
            assert_eq!((said.approves, said.replaces), (None, None));
        } else {
            // `phone_bringing` checked that the refusal says to update the computer.
            assert!(said.is_none(), "{said:?}");
            assert!(matches!(
                seen.unwrap().last(),
                Some(PairingEvent::Sign { knows_kinds: false, .. })
            ));
        }
    }
}

// ---- The change of an old key for a new one ----

/// Gives the home the new key, as Swift does with one unlock over both keys: the action, and what
/// to send.
fn given(client: &Client) -> (String, ClientStep) {
    let new = client
        .give_key(public(&next_key()), Biometry::Face)
        .expect("the home takes a new key");
    let made = client.prove_key(new.action.clone(), signed_by(&next_key(), &new.signs));
    let prepared = made.prepared.expect("the action is made");
    assert!(prepared.needs_unlock);
    assert_eq!(prepared.action, new.action);
    let step = client.act(
        new.action.clone(),
        Some(signed_by(&signing_key(), &prepared.signs)),
    );
    (new.action, step)
}

/// Reads the phone's next action and checks both keys signed it, as the home does.
async fn read_the_step(io: &mut (impl AsyncRead + Unpin)) -> (u64, Act) {
    let FromClient::Act { id, act } = read_frame(io).await else {
        panic!("the phone gives its key");
    };
    let act: Act = serde_json::from_value(act).unwrap();
    let Doing::UseApprovalKey { key, unlock, proof } = &act.doing else {
        panic!("{act:?}");
    };
    assert_eq!(*unlock, Unlock::Face);
    let new = PhoneKey::read(&unhex(key)).unwrap();
    let proves = signed::approval_key_bytes(HOME, DEVICE, &act.action, &new);
    assert!(new.signed(&proves, &unhex(proof)), "the new key signed itself");
    let old = PhoneKey::read(&public(&signing_key())).unwrap();
    let signature = unhex(act.signature.as_deref().unwrap());
    assert!(old.signed(&signed::bytes(HOME, &act), &signature), "the old key signed it all");
    (id, act)
}

/// The home's end of one link: lets the phone in and shows it `approves`.
async fn showing(
    home_end: DuplexStream,
    identity: &Identity,
    approves: Approves,
) -> impl AsyncRead + AsyncWrite + Unpin + use<> {
    let mut io = let_in_speaking(home_end, identity, 10)
        .await
        .expect("proved");
    let FromClient::Follow(_) = read_frame(&mut io).await else {
        panic!("the phone follows first");
    };
    write_frame(&mut io, &FromHome::Snapshot(Box::new(holding(approves)))).await;
    io
}

fn change(approves: Approves) -> FromHome {
    FromHome::Change(Box::new(Change {
        epoch: EPOCH.into(),
        revision: 7,
        now: 1_010,
        moved: Moved::Approves(approves),
    }))
}

fn shows(seen: &[ClientEvent], approves: &Approves) -> bool {
    last_shown(seen).is_some_and(|shown| shown.approves.as_ref() == Some(approves))
}

#[tokio::test]
async fn the_phone_goes_over_to_its_new_key_when_the_home_does() {
    let identity = Arc::new(home_identity());
    let client = client(&identity);
    let (mut phone_end, home_end) = tokio::io::duplex(1 << 17);
    let home_identity = identity.clone();
    let (press, pressed) = tokio::sync::oneshot::channel::<()>();
    let home = tokio::spawn(async move {
        let mut io = showing(home_end, &home_identity, old_key(None)).await;
        let (id, _) = read_the_step(&mut io).await;
        let acted = Box::new(Outcome::Done {}.into());
        write_frame(&mut io, &FromHome::Acted { id, acted }).await;
        pressed.await.unwrap();
        write_frame(&mut io, &change(by_key(&next_key()))).await;
        io
    });
    carry(&client, &mut phone_end, connected(&client), linked).await;
    let still = KeysNow {
        signs: Some(WhichKey::Signing),
        forget_signing: false,
        forget_next: false,
    };
    assert_eq!(client.keys(only_the_first()), still);

    let (action, step) = given(&client);
    assert_eq!(client.keys(both()), still, "given, and not answered yet");
    // The answer alone says that the key waits: nothing deletes it before the change comes.
    let seen = carry(&client, &mut phone_end, step, |seen| acted_of(seen).is_some()).await;
    assert_eq!(acted_of(&seen).unwrap().0, action);
    assert_eq!(client.keys(both()), still, "a waiting key signs nothing");
    assert!(shows(&seen, &old_key(Some(name(&next_key())))), "{seen:?}");

    press.send(()).unwrap();
    let in_use = by_key(&next_key());
    carry(&client, &mut phone_end, ClientStep::default(), |seen| {
        shows(seen, &in_use)
    })
    .await;
    assert_eq!(
        client.keys(both()),
        KeysNow {
            signs: Some(WhichKey::Next),
            forget_signing: true,
            forget_next: false,
        }
    );
    drop(home.await.unwrap());
}

#[tokio::test]
async fn a_lost_answer_to_the_step_ends_with_the_same_key_on_each_side() {
    let identity = Arc::new(home_identity());
    let client = client(&identity);
    let (mut phone_end, home_end) = tokio::io::duplex(1 << 17);
    let first_identity = identity.clone();
    // The first home holds the key, and goes before it answers.
    let first = tokio::spawn(async move {
        let mut io = showing(home_end, &first_identity, old_key(None)).await;
        read_the_step(&mut io).await.1
    });
    carry(&client, &mut phone_end, connected(&client), linked).await;
    let (action, step) = given(&client);
    carry(&client, &mut phone_end, step, |_| false).await;
    let sent = first.await.unwrap();
    assert!(!client.keys(both()).forget_next, "nothing says what came of it");

    let (mut phone_end, home_end) = tokio::io::duplex(1 << 17);
    let waiting = old_key(Some(name(&next_key())));
    let second_identity = identity.clone();
    let shown = waiting.clone();
    let second = tokio::spawn(async move {
        let mut io = showing(home_end, &second_identity, shown).await;
        let (id, act) = read_the_step(&mut io).await;
        let acted = Box::new(Outcome::Done {}.into());
        write_frame(&mut io, &FromHome::Acted { id, acted }).await;
        (act, io)
    });
    carry(&client, &mut phone_end, connected(&client), linked).await;
    let again = client.tick_at(Instant::now() + Duration::from_secs(3));
    let seen = carry(&client, &mut phone_end, again, |seen| acted_of(seen).is_some()).await;
    assert_eq!(acted_of(&seen).unwrap().0, action);
    let (resent, _io) = second.await.unwrap();
    assert_eq!(resent, sent, "the same action, under its id");
    let keys = client.keys(both());
    assert_eq!(keys.signs, Some(WhichKey::Signing));
    assert!(!keys.forget_next && !keys.forget_signing, "{keys:?}");
}

/// The answer to the step is lost and the action given up, then the phone links again and goes on
/// from what it had: the home's other news comes first, in a read of its own.
#[tokio::test]
async fn a_new_key_is_kept_until_the_link_open_now_says_what_the_home_holds() {
    for (waiting, is_forgotten) in [(Some(name(&next_key())), false), (None, true)] {
        let identity = Arc::new(home_identity());
        let client = client(&identity);
        let (mut phone_end, home_end) = tokio::io::duplex(1 << 17);
        let first_identity = identity.clone();
        let first = tokio::spawn(async move {
            let mut io = showing(home_end, &first_identity, old_key(None)).await;
            read_the_step(&mut io).await;
        });
        carry(&client, &mut phone_end, connected(&client), linked).await;
        let (_, step) = given(&client);
        carry(&client, &mut phone_end, step, |_| false).await;
        first.await.unwrap();
        client.age_pending(Duration::from_secs(6 * 60));
        assert!(acted_of(&client.tick().events).is_some(), "the action is given up");

        let (mut phone_end, home_end) = tokio::io::duplex(1 << 17);
        let (go_on, goes_on) = tokio::sync::oneshot::channel::<()>();
        let second_identity = identity.clone();
        let holds = old_key(waiting.clone());
        let second = tokio::spawn(async move {
            let mut io = let_in_speaking(home_end, &second_identity, 10)
                .await
                .expect("proved");
            let FromClient::Follow(follow) = read_frame(&mut io).await else {
                panic!("the phone follows first");
            };
            assert!(follow.since.is_some(), "it goes on from what it had");
            let news = FromHome::Change(Box::new(Change {
                epoch: EPOCH.into(),
                revision: 8,
                now: 1_010,
                moved: Moved::Chat(Box::new(chat())),
            }));
            write_frame(&mut io, &news).await;
            goes_on.await.unwrap();
            write_frame(&mut io, &change(holds)).await;
            io
        });
        carry(&client, &mut phone_end, connected(&client), linked).await;
        assert!(client.reached());
        let keys = client.keys(both());
        assert!(!keys.forget_next, "only other news has come: {keys:?}");
        assert!(!keys.forget_signing, "{keys:?}");

        go_on.send(()).unwrap();
        let holds = old_key(waiting);
        carry(&client, &mut phone_end, ClientStep::default(), |seen| {
            shows(seen, &holds)
        })
        .await;
        assert_eq!(client.keys(both()).forget_next, is_forgotten, "{holds:?}");
        drop(second.await.unwrap());
    }
}

#[tokio::test]
async fn a_key_the_phone_lost_is_reported_once_and_with_no_signature() {
    let identity = Arc::new(home_identity());
    let client = client(&identity);
    let (mut phone_end, home_end) = tokio::io::duplex(1 << 17);
    let home_identity = identity.clone();
    let home = tokio::spawn(async move {
        let mut io = showing(home_end, &home_identity, by_key(&signing_key())).await;
        let FromClient::Act { id, act } = read_frame(&mut io).await else {
            panic!("the phone reports its key");
        };
        let act: Act = serde_json::from_value(act).unwrap();
        write_frame(&mut io, &change(nothing(None))).await;
        let acted = Box::new(Outcome::Done {}.into());
        write_frame(&mut io, &FromHome::Acted { id, acted }).await;
        (act, io)
    });
    carry(&client, &mut phone_end, connected(&client), linked).await;
    let nothing_said = client.key_gone(public(&next_key()));
    assert!(nothing_said.send.is_empty(), "the home holds no such key");
    let step = client.key_gone(public(&signing_key()));
    assert!(client.key_gone(public(&signing_key())).send.is_empty(), "once");
    carry(&client, &mut phone_end, step, |seen| acted_of(seen).is_some()).await;
    let (act, _io) = home.await.unwrap();
    let key = name(&signing_key());
    assert_eq!(act.doing, Doing::ApprovalKeyGone { key });
    assert_eq!(act.signature, None);
    assert!(client.key_gone(public(&signing_key())).send.is_empty());
}

#[tokio::test]
async fn a_phone_that_only_reads_still_denies_and_makes_nothing_that_needs_a_key() {
    let identity = Arc::new(home_identity());
    let client = client(&identity);
    let (mut phone_end, home_end) = tokio::io::duplex(1 << 17);
    let home_identity = identity.clone();
    let home = tokio::spawn(async move {
        showing(home_end, &home_identity, nothing(None)).await
    });
    carry(&client, &mut phone_end, connected(&client), linked).await;
    assert_eq!(client.prepare(allow()).refused.as_deref(), Some("reads_only"));
    let removal = r#"{"remove_this_phone":{}}"#;
    assert_eq!(client.prepare(removal.into()).refused.as_deref(), Some("reads_only"));
    assert!(client.prepare(deny()).prepared.is_some());
    assert_eq!(client.give_key(public(&next_key()), Biometry::Face), None);
    drop(home.await.unwrap());
}

#[tokio::test]
async fn a_new_key_is_given_only_where_the_home_holds_an_old_one_and_nothing_else_waits() {
    for (approves, acts, is_given) in [
        (old_key(None), false, true),
        (old_key(None), true, false),
        (by_key(&signing_key()), false, false),
    ] {
        let identity = Arc::new(home_identity());
        let client = client(&identity);
        let (mut phone_end, home_end) = tokio::io::duplex(1 << 17);
        let home_identity = identity.clone();
        let home =
            tokio::spawn(async move { showing(home_end, &home_identity, approves).await });
        carry(&client, &mut phone_end, connected(&client), linked).await;
        if acts {
            let action = client.prepare(deny()).prepared.unwrap().action;
            client.act(action, None);
        }
        let given = client.give_key(public(&next_key()), Biometry::Face);
        assert_eq!(given.is_some(), is_given, "acts: {acts}");
        drop(home.await.unwrap());
    }
}

// ---- What is done with the keys, and said ----

#[test]
fn an_older_home_is_signed_for_with_the_key_it_paired_with_and_none_is_deleted() {
    let keys = approval::keys_now(None, &both(), REACHED);
    assert_eq!(keys.signs, Some(WhichKey::Signing));
    assert!(!keys.forget_signing && !keys.forget_next);
}

#[test]
fn a_new_key_the_home_dropped_is_deleted_and_the_old_one_goes_on() {
    let keys = approval::keys_now(Some(&old_key(None)), &both(), REACHED);
    assert_eq!(keys.signs, Some(WhichKey::Signing));
    assert!(keys.forget_next && !keys.forget_signing);
}

#[test]
fn an_old_key_past_its_day_is_deleted_while_the_new_one_waits_on() {
    let waits = nothing(Some(name(&next_key())));
    let keys = approval::keys_now(Some(&waits), &both(), REACHED);
    assert_eq!(keys.signs, None);
    assert!(keys.forget_signing && !keys.forget_next);
}

#[test]
fn no_key_is_deleted_on_what_a_link_that_is_over_said() {
    let away = Going {
        reached: false,
        told: false,
        ..REACHED
    };
    for approves in [old_key(None), nothing(None), by_key(&next_key())] {
        let keys = approval::keys_now(Some(&approves), &both(), away);
        assert!(!keys.forget_signing && !keys.forget_next, "{approves:?}");
    }
}

#[test]
fn each_reason_to_read_only_is_told_apart() {
    let said = |approves: &Approves, held: &HeldKeys, stands, gone| {
        let phone = Phone {
            stands,
            gone,
            ..FACE
        };
        approval::shown(Some(approves), held, phone, REACHED).reads_only
    };
    let ours = by_key(&signing_key());
    let held = only_the_first();
    for (stands, reason) in [
        (BiometryStands::Ready, None),
        (BiometryStands::Locked, Some(ReadsOnly::Locked)),
        (BiometryStands::NotSetUp, Some(ReadsOnly::NotSetUp)),
        (BiometryStands::OffForPurlis, Some(ReadsOnly::OffForPurlis)),
        (BiometryStands::NoneHere, Some(ReadsOnly::NoneHere)),
        (BiometryStands::Unavailable, Some(ReadsOnly::Unavailable)),
    ] {
        assert_eq!(said(&ours, &held, stands, false), reason, "{stands:?}");
        // The old key too: the phone asks for Face ID or Touch ID to sign with it.
        assert_eq!(said(&old_key(None), &held, stands, false), reason, "{stands:?}");
    }
    let ready = BiometryStands::Ready;
    assert_eq!(said(&ours, &held, ready, true), Some(ReadsOnly::KeyGone));
    // Locked would come back by itself, and a key that is gone does not.
    let locked = BiometryStands::Locked;
    assert_eq!(said(&ours, &held, locked, true), Some(ReadsOnly::KeyGone));
    assert_eq!(said(&nothing(None), &held, ready, false), Some(ReadsOnly::NoKey));
    let waits = nothing(Some(name(&next_key())));
    assert_eq!(said(&waits, &both(), ready, false), Some(ReadsOnly::Waiting));
}

#[test]
fn a_phone_with_no_face_id_set_up_pairs_again_only_where_no_key_of_its_is_left() {
    let pairs_again = |approves: Option<&Approves>, held: &HeldKeys, stands, gone, outlasts| {
        let phone = Phone {
            stands,
            gone,
            outlasts,
            ..FACE
        };
        approval::shown(approves, held, phone, REACHED).pairs_again
    };
    let (held, none) = (only_the_first(), HeldKeys::default());
    let (old, ours) = (old_key(None), by_key(&signing_key()));
    let over = nothing(None);
    let unset = BiometryStands::NotSetUp;
    // A key from before approval keys signs again once Face ID is set up.
    assert!(!pairs_again(Some(&old), &held, unset, false, true));
    assert!(!pairs_again(None, &held, unset, false, true), "an older home");
    // One made under a face went with it, whatever the home calls it.
    assert!(pairs_again(Some(&ours), &held, unset, false, false));
    assert!(pairs_again(Some(&old), &held, unset, false, false));
    // The home takes no key of the phone's, or the phone has none.
    assert!(pairs_again(Some(&over), &held, unset, false, true));
    assert!(pairs_again(Some(&over), &none, unset, false, false));
    assert!(pairs_again(Some(&ours), &none, unset, true, false));
    for stands in [BiometryStands::Ready, BiometryStands::Locked, BiometryStands::OffForPurlis] {
        assert!(!pairs_again(Some(&ours), &held, stands, false, false), "{stands:?}");
    }
}

#[test]
fn the_step_is_offered_only_where_it_can_be_taken() {
    let step = |approves: &Approves, held: &HeldKeys, phone, going| {
        approval::shown(Some(approves), held, phone, going).step
    };
    let held = only_the_first();
    let old = old_key(None);
    assert_eq!(step(&old, &held, FACE, REACHED), Some(Step::Offered));
    let locked = Phone {
        stands: BiometryStands::Locked,
        ..FACE
    };
    assert_eq!(step(&old, &held, locked, REACHED), None);
    for going in [
        Going {
            reached: false,
            ..REACHED
        },
        Going {
            acting: true,
            ..REACHED
        },
    ] {
        assert_eq!(step(&old, &held, FACE, going), None, "{going:?}");
    }
    assert_eq!(step(&by_key(&signing_key()), &held, FACE, REACHED), None);
    let waits = old_key(Some(name(&next_key())));
    assert_eq!(step(&waits, &both(), FACE, REACHED), Some(Step::Waiting));
    // One this phone does not hold can't come into use here: the step is taken again.
    assert_eq!(step(&waits, &held, FACE, REACHED), Some(Step::Offered));
    let shown = approval::shown(Some(&waits), &both(), FACE, REACHED);
    assert_eq!((shown.reads_only, shown.until), (None, Some(LAST_DAY)));
}
