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
    let (mut home_side, mut phone_side) = (home_side.unwrap(), phone_side.unwrap());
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

#[tokio::test]
async fn a_pairing_handshake_cannot_complete_as_a_phone_link_or_the_reverse() {
    let (ours, home) = a_home();
    let phone = LinkKey::generate().unwrap();
    let code = PairingCode::generate().unwrap();

    for (answers_with, dials_with) in [(Some(&code), None), (None, Some(&code))] {
        let (at_home, at_phone) = both(&ours, &home, &phone, answers_with, dials_with).await;
        assert!(at_home.is_err());
        assert!(at_phone.is_err());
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

#[tokio::test]
async fn both_ends_derive_the_same_number_and_it_depends_on_the_pairing_code() {
    let (ours, home) = a_home();
    let phone = LinkKey::generate().unwrap();
    let mut numbers = std::collections::HashSet::new();
    for _ in 0..4 {
        let code = PairingCode::generate().unwrap();
        let (at_home, at_phone) = both(&ours, &home, &phone, Some(&code), Some(&code)).await;
        let (at_home, at_phone) = (at_home.unwrap(), at_phone.unwrap());
        let made = number(at_home.hash());
        assert_eq!(made, number(at_phone.hash()));
        assert!(same_number(&made, &number(at_phone.hash())));
        assert_eq!(made.len(), 6);
        assert!(made.bytes().all(|one| one.is_ascii_digit()), "{made}");
        numbers.insert(made);
    }
    assert!(numbers.len() > 1);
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
