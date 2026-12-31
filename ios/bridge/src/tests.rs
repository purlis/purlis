// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The phone's end of a pairing, run against the home's own end
//! (`purlis-session-protocol`'s `hostlink::phone::answer`), with the route's WebSocket between
//! them played here: what the home's link reads and says is the real one's.

use std::sync::Arc;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use p256::ecdsa::{Signature, SigningKey, signature::Signer as _};
use purlis_client_protocol::pairing::{HomeSays, Introduction, Scanned};
use purlis_client_protocol::signed::{self, PhoneKey};
use purlis_session_protocol::hostlink::phone::{self as home_link, PairingCode};
use purlis_session_protocol::hostlink::{Identity, LinkKey};
use sha1::{Digest as _, Sha1};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _, DuplexStream};
use tungstenite::protocol::frame::FrameHeader;
use tungstenite::protocol::frame::coding::{Control, Data, OpCode};

use super::*;
use crate::approval::Biometry;
use crate::pairing::{BroughtKey, Pairing, PairingEnded, PairingEvent};
use crate::websocket::Messages;

const HOME: &str = "01J9HME0000000000000000000";
const CODE: [u8; 16] = [7; 16];

fn home_identity() -> Identity {
    Identity {
        device: HOME.into(),
        key: LinkKey::generate().unwrap(),
    }
}

fn scanned(identity: &Identity) -> String {
    Scanned {
        code: CODE,
        home: HOME.into(),
        key: *identity.key.public().as_bytes(),
        address: [192, 168, 8, 23].into(),
        port: 47_810,
    }
    .text()
}

fn pairing(identity: &Identity) -> Arc<Pairing> {
    Pairing::new(scanned(identity), vec![5; 32], None).unwrap()
}

/// The route's answer to the phone's request: upgraded, with the proof RFC 6455 asks for.
fn upgraded(request: &[u8]) -> Vec<u8> {
    let request = String::from_utf8(request.to_vec()).unwrap();
    let key = request
        .lines()
        .find_map(|line| line.strip_prefix("Sec-WebSocket-Key: "))
        .unwrap();
    let mut made = Sha1::new();
    made.update(key.as_bytes());
    made.update(b"258EAFA5-E914-47DA-95CA-C5AB0DC85B11");
    format!(
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
         Sec-WebSocket-Accept: {}\r\nSec-WebSocket-Protocol: purlis-pair.1\r\n\r\n",
        STANDARD.encode(made.finalize())
    )
    .into_bytes()
}

/// A message the home sends: not masked.
fn from_home(opcode: OpCode, is_final: bool, payload: &[u8]) -> Vec<u8> {
    let header = FrameHeader {
        is_final,
        rsv1: false,
        rsv2: false,
        rsv3: false,
        opcode,
        mask: None,
    };
    let mut said = Vec::new();
    header.format(payload.len() as u64, &mut said).unwrap();
    said.extend_from_slice(payload);
    said
}

/// What the phone's messages carry, each checked to be whole, binary or a pong, and masked.
fn from_phone(mut bytes: &[u8]) -> Vec<(OpCode, Vec<u8>)> {
    let mut messages = Vec::new();
    while !bytes.is_empty() {
        let mut at = std::io::Cursor::new(bytes);
        let (header, length) = FrameHeader::parse(&mut at).unwrap().unwrap();
        assert!(header.is_final, "a phone's message is whole");
        let mask = header.mask.expect("a phone masks what it sends");
        let begins = usize::try_from(at.position()).unwrap();
        let length = usize::try_from(length).unwrap();
        let payload = bytes[begins..begins + length]
            .iter()
            .zip(mask.iter().cycle())
            .map(|(byte, mask)| byte ^ mask)
            .collect();
        messages.push((header.opcode, payload));
        bytes = &bytes[begins + length..];
    }
    messages
}

fn signed_by(key: &SigningKey, bytes: &[u8]) -> Vec<u8> {
    let made: Signature = key.sign(bytes);
    made.to_der().as_bytes().to_vec()
}

fn public(key: &SigningKey) -> Vec<u8> {
    key.verifying_key().to_sec1_point(false).as_bytes().to_vec()
}

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap())
        .collect()
}

/// **Plays the phone**: its pairing, its two keys, and the route's WebSocket around the home's
/// end at `home`. What the pairing came to, in order.
async fn phone(pairing: &Pairing, home: DuplexStream) -> Vec<PairingEvent> {
    phone_bringing(pairing, home, true).await
}

/// [`phone`], which brings an approval key where `approves`, and none where it is reading only. A
/// phone that pairs again signs with the device key it had, `[3; 32]`.
async fn phone_bringing(
    pairing: &Pairing,
    mut home: DuplexStream,
    approves: bool,
) -> Vec<PairingEvent> {
    let old_device = SigningKey::from_slice(&[3; 32]).unwrap();
    let device = SigningKey::from_slice(&[1; 32]).unwrap();
    let signing = SigningKey::from_slice(&[2; 32]).unwrap();
    let mut seen = Vec::new();
    let mut step = pairing.heard(upgraded(&pairing.opening()));
    loop {
        for (opcode, payload) in from_phone(&step.send) {
            assert_eq!(opcode, OpCode::Data(Data::Binary));
            // A home that ended reads nothing more, and the phone reads its end below.
            let _ = home.write_all(&payload).await;
        }
        let mut send = Vec::new();
        for event in std::mem::take(&mut step.events) {
            seen.push(event.clone());
            match event {
                PairingEvent::Sign {
                    device_bytes,
                    signing_bytes,
                    replaces_bytes,
                    ..
                } => {
                    let introduced = pairing.introduce(
                        public(&device),
                        signed_by(&device, &device_bytes),
                        approves.then(|| BroughtKey {
                            key: public(&signing),
                            signature: signed_by(&signing, &signing_bytes),
                            biometry: Biometry::Touch,
                        }),
                        replaces_bytes.map(|bytes| signed_by(&old_device, &bytes)),
                        "Sam's iPhone".into(),
                        "0.1.0".into(),
                    );
                    match introduced {
                        Ok(introduction) => send = introduction,
                        Err(why) => {
                            assert_eq!(why, BridgeError::HomeNeedsUpdate);
                            return seen;
                        }
                    }
                }
                PairingEvent::Number { .. } => {}
                PairingEvent::Paired { .. } | PairingEvent::Ended { .. } => return seen,
            }
        }
        if !send.is_empty() {
            step.send = send;
            continue;
        }
        let mut read = vec![0u8; 70_000];
        let length = home.read(&mut read).await.unwrap();
        if length == 0 {
            seen.push(PairingEvent::Ended {
                why: pairing.closed(),
            });
            return seen;
        }
        step = pairing.heard(from_home(OpCode::Data(Data::Binary), true, &read[..length]));
    }
}

/// Checks the phone's introduction as the home does: each key signed this handshake.
fn introduction_holds(link_hash: &[u8], said: &Introduction) -> bool {
    let held = |key: &str, signature: &str, bytes: &[u8]| {
        PhoneKey::read(&unhex(key)).is_some_and(|key| key.signed(bytes, &unhex(signature)))
    };
    held(
        &said.device_key,
        &said.device_signature,
        &signed::pairing_device_bytes(link_hash),
    ) && held(
        &said.signing_key,
        &said.signing_signature,
        &signed::pairing_signing_bytes(link_hash),
    )
}

#[tokio::test]
async fn a_phone_pairs_with_the_homes_own_end_and_shows_the_number_the_home_made() {
    let identity = home_identity();
    let pairing = pairing(&identity);
    let (phone_end, home_end) = tokio::io::duplex(1 << 17);
    let home = tokio::spawn(async move {
        let code = PairingCode::from_bytes(CODE);
        let mut link = home_link::answer(home_end, &identity, Some(&code))
            .await
            .unwrap();
        let said: Introduction = serde_json::from_slice(&link.heard().await.unwrap()).unwrap();
        assert!(introduction_holds(link.hash(), &said), "{said:?}");
        assert_eq!(said.name, "Sam's iPhone");
        let number = home_link::number(link.hash());
        let waiting = serde_json::to_vec(&HomeSays::Waiting {}).unwrap();
        link.say(&waiting).await.unwrap();
        let paired = HomeSays::Paired {
            device: "01JPHONE".into(),
            service: Some("purlis-x".into()),
            host: None,
        };
        link.say(&serde_json::to_vec(&paired).unwrap())
            .await
            .unwrap();
        number
    });
    let seen = phone(&pairing, phone_end).await;
    let number = home.await.unwrap();
    assert!(matches!(seen[0], PairingEvent::Sign { .. }), "{seen:?}");
    assert_eq!(seen[1], PairingEvent::Number { number });
    assert_eq!(
        seen[2],
        PairingEvent::Paired {
            device: "01JPHONE".into(),
            service: Some("purlis-x".into()),
            host: None,
        }
    );
}

#[tokio::test]
async fn the_phone_shows_no_number_before_the_home_waits_for_it() {
    let identity = home_identity();
    let pairing = pairing(&identity);
    let (phone_end, home_end) = tokio::io::duplex(1 << 17);
    tokio::spawn(async move {
        let code = PairingCode::from_bytes(CODE);
        let mut link = home_link::answer(home_end, &identity, Some(&code))
            .await
            .unwrap();
        let _ = link.heard().await.unwrap();
        let refused = HomeSays::NotPaired {
            why: "This phone's key is in use already".into(),
        };
        link.say(&serde_json::to_vec(&refused).unwrap())
            .await
            .unwrap();
    });
    let seen = phone(&pairing, phone_end).await;
    assert!(
        !seen
            .iter()
            .any(|event| matches!(event, PairingEvent::Number { .. })),
        "{seen:?}"
    );
    assert_eq!(
        seen.last(),
        Some(&PairingEvent::Ended {
            why: PairingEnded::Refused {
                said: "This phone's key is in use already".into()
            }
        })
    );
}

#[tokio::test]
async fn a_home_that_holds_another_code_ends_the_pairing_before_the_handshake_completes() {
    let identity = home_identity();
    let pairing = pairing(&identity);
    let (phone_end, home_end) = tokio::io::duplex(1 << 17);
    let home = tokio::spawn(async move {
        let other = PairingCode::from_bytes([8; 16]);
        home_link::answer(home_end, &identity, Some(&other))
            .await
            .is_err()
    });
    let seen = phone(&pairing, phone_end).await;
    assert!(
        home.await.unwrap(),
        "the home took a handshake made with another code"
    );
    assert_eq!(
        seen,
        [PairingEvent::Ended {
            why: PairingEnded::NotAccepted
        }]
    );
}

#[tokio::test]
async fn a_code_another_phone_spent_first_is_told_as_used() {
    let identity = home_identity();
    let pairing = pairing(&identity);
    let (phone_end, home_end) = tokio::io::duplex(1 << 17);
    tokio::spawn(async move {
        let code = PairingCode::from_bytes(CODE);
        let link = home_link::answer(home_end, &identity, Some(&code))
            .await
            .unwrap();
        link.refuse("This code has already been used").await;
    });
    let seen = phone(&pairing, phone_end).await;
    assert_eq!(
        seen.last(),
        Some(&PairingEvent::Ended {
            why: PairingEnded::CodeUsed
        })
    );
}

#[test]
fn an_upgrade_refused_for_a_used_an_expired_or_no_code_says_which() {
    let identity = home_identity();
    for (status, why) in [
        ("409 Conflict", PairingEnded::CodeUsed),
        ("410 Gone", PairingEnded::CodeExpired),
        ("403 Forbidden", PairingEnded::NoCode),
        ("400 Bad Request", PairingEnded::NotUnderstood),
    ] {
        let answer = format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        let step = pairing(&identity).heard(answer.into_bytes());
        assert!(step.send.is_empty(), "{status}");
        assert_eq!(step.events, [PairingEvent::Ended { why }], "{status}");
    }
}

#[test]
fn the_request_asks_the_routes_one_path_for_a_pairing_and_nothing_else() {
    let identity = home_identity();
    let request = String::from_utf8(pairing(&identity).opening()).unwrap();
    assert!(request.starts_with("GET /purlis HTTP/1.1\r\n"), "{request}");
    assert!(
        request.contains("\r\nHost: 192.168.8.23:47810\r\n"),
        "{request}"
    );
    assert!(
        request.contains("\r\nSec-WebSocket-Protocol: purlis-pair.1\r\n"),
        "{request}"
    );
    assert!(request.ends_with("\r\n\r\n"), "{request}");
    for left_out in ["Origin", "Sec-WebSocket-Extensions", "Content-Length"] {
        assert!(!request.contains(left_out), "{request}");
    }
}

#[test]
fn an_answer_that_is_not_to_this_request_is_not_taken() {
    let identity = home_identity();
    let first = pairing(&identity);
    let other = pairing(&identity);
    let step = first.heard(upgraded(&other.opening()));
    assert_eq!(
        step.events,
        [PairingEvent::Ended {
            why: PairingEnded::NotUnderstood
        }]
    );
    let with_an_extension = String::from_utf8(upgraded(&first.opening()))
        .unwrap()
        .replace(
            "\r\n\r\n",
            "\r\nSec-WebSocket-Extensions: permessage-deflate\r\n\r\n",
        );
    let step = pairing(&identity).heard(with_an_extension.into_bytes());
    assert!(matches!(step.events[..], [PairingEvent::Ended { .. }]));
}

#[test]
fn a_ping_is_answered_with_a_masked_pong_and_a_message_in_pieces_is_joined() {
    let mut messages = Messages::default();
    let ping = from_home(OpCode::Control(Control::Ping), true, b"hi");
    let read = messages.heard(&ping).unwrap();
    assert_eq!(
        from_phone(&read.answers),
        [(OpCode::Control(Control::Pong), b"hi".to_vec())]
    );
    let message = from_home(OpCode::Data(Data::Binary), true, b"sealed bytes");
    let (first, second) = message.split_at(5);
    assert!(messages.heard(first).unwrap().inside.is_empty());
    assert_eq!(messages.heard(second).unwrap().inside, b"sealed bytes");
}

#[test]
fn a_text_fragmented_or_masked_message_from_the_home_ends_the_connection() {
    let text = from_home(OpCode::Data(Data::Text), true, b"words");
    let piece = from_home(OpCode::Data(Data::Binary), false, b"half");
    let masked = Messages::message(b"as a phone's").unwrap();
    for wrong in [text, piece, masked] {
        assert!(Messages::default().heard(&wrong).is_err());
    }
}

#[test]
fn a_close_before_the_handshake_completes_says_the_code_was_not_accepted() {
    let identity = home_identity();
    let pairing = pairing(&identity);
    let step = pairing.heard(upgraded(&pairing.opening()));
    assert!(!step.send.is_empty(), "the hello goes once upgraded");
    let step = pairing.heard(from_home(OpCode::Control(Control::Close), true, &[]));
    assert_eq!(
        step.events,
        [PairingEvent::Ended {
            why: PairingEnded::NotAccepted
        }]
    );
}

#[test]
fn both_ends_make_the_same_number_of_a_handshake() {
    for hash in [[0u8; 32], [9; 32], [255; 32]] {
        assert_eq!(link::number(&hash), home_link::number(&hash));
    }
}

#[test]
fn a_text_that_is_no_pairing_code_makes_no_pairing() {
    assert!(matches!(
        Pairing::new("https://example.com/".into(), vec![5; 32], None),
        Err(BridgeError::NotAPairingCode)
    ));
    assert!(!is_pairing_code("https://example.com/".into()));
    let identity = home_identity();
    assert!(is_pairing_code(scanned(&identity)));
    assert!(matches!(
        Pairing::new(scanned(&identity), vec![5; 31], None),
        Err(BridgeError::NotALinkKey)
    ));
}

#[test]
fn only_a_code_for_an_address_on_a_private_network_makes_a_pairing() {
    let identity = home_identity();
    let at = |address: &str| scanned(&identity).replace("192.168.8.23", address);
    for private in [
        "10.1.2.3",
        "172.16.0.1",
        "192.168.1.2",
        "100.100.1.1",
        "169.254.1.1",
        "fd00::1",
        "fe80::1",
        "::ffff:192.168.1.2",
    ] {
        assert!(
            pairing_code_is_on_a_private_network(at(private)),
            "{private}"
        );
        assert!(Pairing::new(at(private), vec![5; 32], None).is_ok(), "{private}");
    }
    for public in [
        "8.8.8.8",
        "127.0.0.1",
        "100.128.0.1",
        "172.32.0.1",
        "2001:db8::1",
        "::1",
    ] {
        assert!(
            !pairing_code_is_on_a_private_network(at(public)),
            "{public}"
        );
        assert!(
            matches!(
                Pairing::new(at(public), vec![5; 32], None),
                Err(BridgeError::NotOnAPrivateNetwork)
            ),
            "{public}"
        );
    }
}

#[tokio::test]
async fn the_homes_words_for_why_are_shown_as_one_short_line_without_hidden_characters() {
    let identity = home_identity();
    let pairing = pairing(&identity);
    let (phone_end, home_end) = tokio::io::duplex(1 << 17);
    tokio::spawn(async move {
        let code = PairingCode::from_bytes(CODE);
        let mut link = home_link::answer(home_end, &identity, Some(&code))
            .await
            .unwrap();
        let _ = link.heard().await.unwrap();
        let why = format!("Not\u{202E} paired\n{}", "x".repeat(1000));
        let refused = HomeSays::NotPaired { why };
        link.say(&serde_json::to_vec(&refused).unwrap())
            .await
            .unwrap();
    });
    let seen = phone(&pairing, phone_end).await;
    let Some(PairingEvent::Ended {
        why: PairingEnded::Refused { said },
    }) = seen.last()
    else {
        panic!("{seen:?}");
    };
    assert!(said.starts_with("Not paired xxx"), "{said}");
    assert!(
        said.chars().count() <= 200,
        "{} characters",
        said.chars().count()
    );
}

#[test]
fn a_text_that_is_no_snapshot_is_refused() {
    assert_eq!(
        read_snapshot("{}".into()),
        Err(BridgeError::NotTheProtocols)
    );
}

#[path = "client_tests.rs"]
mod client;
