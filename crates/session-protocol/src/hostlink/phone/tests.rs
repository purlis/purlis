// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _, DuplexStream, duplex};

use super::super::LinkKey;
use super::*;

const HOME: &str = "01JB2Z3V5K7M9P1R3T5W7Y9A1C";

fn a_home() -> (Identity, Pinned) {
    let key = LinkKey::generate().unwrap();
    let pinned = Pinned {
        device: HOME.into(),
        key: key.public(),
    };
    let ours = Identity {
        device: HOME.into(),
        key,
    };
    (ours, pinned)
}

type Both = (
    Result<Handshaken<version::Negotiated<DuplexStream>>, LinkRefused>,
    Result<Handshaken<version::Negotiated<DuplexStream>>, LinkRefused>,
);

/// What each end makes of a handshake: the home's, then the phone's.
async fn both(
    ours: &Identity,
    home: &Pinned,
    phone: &LinkKey,
    answers_with: Option<&PairingCode>,
    dials_with: Option<&PairingCode>,
) -> Both {
    let (near, far) = duplex(64 * 1024);
    // Each end drops its stream as it refuses, so the other is not left waiting.
    tokio::join!(
        answer(near, ours, answers_with),
        dial(far, phone, home, dials_with)
    )
}

#[tokio::test]
async fn a_phone_that_holds_the_homes_key_is_known_by_its_own_and_carries_bytes_once_admitted() {
    let (ours, home) = a_home();
    let phone = LinkKey::generate().unwrap();
    let (at_home, at_phone) = both(&ours, &home, &phone, None, None).await;
    let (mut at_home, mut at_phone) = (at_home.unwrap(), at_phone.unwrap());

    assert_eq!(at_home.key(), phone.public());
    assert_eq!(at_home.hash(), at_phone.hash());
    at_phone.say(b"a proof").await.unwrap();
    assert_eq!(at_home.heard().await.unwrap(), b"a proof");

    let (home_side, phone_side) = tokio::join!(
        at_home.admit(Liveness::default()),
        at_phone.admitted(Liveness::default())
    );
    let ((mut home_side, _heard), mut phone_side) = (home_side.unwrap(), phone_side.unwrap());
    phone_side.write_all(b"hello").await.unwrap();
    let mut heard = [0u8; 5];
    home_side.read_exact(&mut heard).await.unwrap();
    assert_eq!(&heard, b"hello");
}

#[tokio::test]
async fn a_dialer_without_the_homes_key_is_refused_at_its_first_message() {
    let (ours, _) = a_home();
    let (_, another) = a_home();
    let phone = LinkKey::generate().unwrap();

    let (at_home, at_phone) = both(&ours, &another, &phone, None, None).await;

    assert!(matches!(
        at_home.err(),
        Some(LinkRefused::HandshakeFailed(_))
    ));
    // Nothing came back: the home's key is never shown to one who does not hold it.
    assert!(matches!(at_phone.err(), Some(LinkRefused::WentAway)));
}

#[tokio::test]
async fn a_pairing_to_a_home_whose_key_is_not_in_the_code_fails_at_its_first_message() {
    let (ours, _) = a_home();
    let (_, another) = a_home();
    let phone = LinkKey::generate().unwrap();
    let code = PairingCode::generate().unwrap();

    let (at_home, at_phone) = both(&ours, &another, &phone, Some(&code), Some(&code)).await;

    assert!(matches!(
        at_home.err(),
        Some(LinkRefused::HandshakeFailed(_))
    ));
    assert!(matches!(at_phone.err(), Some(LinkRefused::WentAway)));
}

#[tokio::test]
async fn a_dialer_with_another_code_is_refused_at_its_first_message() {
    let (ours, home) = a_home();
    let phone = LinkKey::generate().unwrap();
    let (code, another) = (
        PairingCode::generate().unwrap(),
        PairingCode::generate().unwrap(),
    );

    let (at_home, at_phone) = both(&ours, &home, &phone, Some(&code), Some(&another)).await;

    assert!(matches!(
        at_home.err(),
        Some(LinkRefused::HandshakeFailed(_))
    ));
    assert!(matches!(at_phone.err(), Some(LinkRefused::WentAway)));
}

/// The two ends run one pattern with one secret, so what each says it is for is all that differs.
#[tokio::test]
async fn a_pairing_handshake_cannot_complete_as_a_phone_link_or_the_reverse() {
    let (ours, home) = a_home();
    let phone = LinkKey::generate().unwrap();
    let code = PairingCode::generate().unwrap();

    for code in [None, Some(&code)] {
        for answers in [Purpose::Phone, Purpose::Pairing] {
            for dials in [Purpose::Phone, Purpose::Pairing] {
                let (near, far) = duplex(64 * 1024);
                let (at_home, at_phone) = tokio::join!(
                    answer_for(answers, near, &ours, code),
                    dial_for(dials, far, &phone, &home, code)
                );
                let completes = answers == dials;
                assert_eq!(at_home.is_ok(), completes, "{answers:?}, {dials:?}");
                assert_eq!(at_phone.is_ok(), completes, "{answers:?}, {dials:?}");
            }
        }
    }
}

#[tokio::test]
async fn a_phone_that_expects_another_homes_id_does_not_link() {
    let (ours, mut home) = a_home();
    home.device = "another".into();
    let phone = LinkKey::generate().unwrap();

    let (at_home, at_phone) = both(&ours, &home, &phone, None, None).await;

    assert!(at_home.is_err());
    assert!(at_phone.is_err());
}

/// The number each end of a pairing with `code` makes, the home's first, where every key of both
/// ends is the same each time: the code is all that may differ.
fn numbers_with(ours: &Identity, phone: &LinkKey, code: &PairingCode) -> [String; 2] {
    let shared = code.key();
    let bound = prologue(Purpose::Pairing, &[VERSION], VERSION, HOME);
    let homes = ours.key.public();
    let mut home = snow::Builder::new(params(Purpose::Pairing))
        .local_private_key(ours.key.private().unwrap())
        .and_then(|one| one.prologue(&bound))
        .and_then(|one| one.psk(0, &shared))
        .map(|one| one.fixed_ephemeral_key_for_testing_only(&[7; 32]))
        .and_then(|one| one.build_responder())
        .unwrap();
    let mut dialer = snow::Builder::new(params(Purpose::Pairing))
        .local_private_key(phone.private().unwrap())
        .and_then(|one| one.remote_public_key(homes.as_bytes()))
        .and_then(|one| one.prologue(&bound))
        .and_then(|one| one.psk(0, &shared))
        .map(|one| one.fixed_ephemeral_key_for_testing_only(&[9; 32]))
        .and_then(|one| one.build_initiator())
        .unwrap();
    let (mut message, mut inside) = ([0u8; 256], [0u8; 256]);
    for phones_turn in [true, false, true] {
        let (from, to) = if phones_turn {
            (&mut dialer, &mut home)
        } else {
            (&mut home, &mut dialer)
        };
        let length = from.write_message(&[], &mut message).unwrap();
        to.read_message(&message[..length], &mut inside).unwrap();
    }
    [home, dialer].map(|end| number(end.get_handshake_hash()))
}

#[tokio::test]
async fn both_ends_derive_the_same_number_and_it_depends_on_the_pairing_code() {
    let (ours, home) = a_home();
    let phone = LinkKey::generate().unwrap();
    let code = PairingCode::generate().unwrap();
    let (at_home, at_phone) = both(&ours, &home, &phone, Some(&code), Some(&code)).await;
    let (at_home, at_phone) = (at_home.unwrap(), at_phone.unwrap());
    let made = number(at_home.hash());
    assert!(same_number(&made, &number(at_phone.hash())));
    assert_eq!(made.len(), 6);
    assert!(made.bytes().all(|one| one.is_ascii_digit()), "{made}");

    // With every key the same, one code makes one number, and others make others. Three codes,
    // since two may make one number in a million.
    let of = |byte| numbers_with(&ours, &phone, &PairingCode::from_bytes([byte; CODE_BYTES]));
    let [one, two, three] = [of(1), of(2), of(3)];
    assert_eq!(of(1), one);
    for [homes, phones] in [&one, &two, &three] {
        assert_eq!(homes, phones);
    }
    assert!(one != two || two != three);

    assert!(!same_number("12345", "123456"));
    assert!(!same_number("", "123456"));
}

#[tokio::test]
async fn a_message_before_admission_past_its_limit_ends_the_link() {
    let (ours, home) = a_home();
    let phone = LinkKey::generate().unwrap();
    let (at_home, at_phone) = both(&ours, &home, &phone, None, None).await;
    let (mut at_home, mut at_phone) = (at_home.unwrap(), at_phone.unwrap());

    at_phone.say(&vec![0; MOST_SAID_BYTES + 1]).await.unwrap();

    assert!(at_home.heard().await.is_err());
}

#[test]
fn a_pairing_code_is_never_printed() {
    let code = PairingCode::from_bytes([0xab; CODE_BYTES]);
    assert_eq!(format!("{code:?}"), "PairingCode(..)");
}

#[test]
fn a_subprotocol_names_one_purpose() {
    for purpose in [Purpose::Phone, Purpose::Pairing] {
        assert_eq!(
            Purpose::of_subprotocol(purpose.subprotocol()),
            Some(purpose)
        );
    }
    assert_eq!(Purpose::of_subprotocol("purlis-phone.2"), None);
}

#[tokio::test]
async fn the_home_hears_a_phone_that_sends_nothing_but_the_links_own_pings() {
    let (ours, home) = a_home();
    let phone = LinkKey::generate().unwrap();
    let (at_home, at_phone) = both(&ours, &home, &phone, None, None).await;
    let quick = Liveness {
        ping_every: std::time::Duration::from_millis(20),
        deadline: std::time::Duration::from_secs(10),
        renew_after: None,
    };

    let (home_side, phone_side) = tokio::join!(
        at_home.unwrap().admit(quick),
        at_phone.unwrap().admitted(quick)
    );
    let ((_inside, heard), _phone_side) = (home_side.unwrap(), phone_side.unwrap());
    let admitted = heard.last();
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;

    assert!(heard.last() > admitted);
}
