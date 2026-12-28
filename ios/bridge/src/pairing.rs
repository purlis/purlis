// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **One pairing, as Swift drives it** (#9911, ADR 0136 §4). Swift holds the connection, with
//! Apple's Network framework, and the keys, in the Keychain and the Secure Enclave; this holds
//! everything said on the connection. Swift sends what it is given and hands in what it reads. In
//! return it hears when to sign, the number to show, and whether the phone is paired.
//!
//! **The pairing code never leaves Rust**: it is read from the scanned text here, used as the
//! handshake's pre-shared key, and wiped when the pairing is dropped.

use std::net::IpAddr;
use std::sync::{Arc, Mutex, PoisonError};

use purlis_client_protocol::pairing::{BringsKey, Introduction, Replaces, Scanned};
use purlis_client_protocol::signed;
use zeroize::Zeroizing;

use crate::BridgeError;
use crate::approval::Biometry;
use crate::link::{Heard, Link};
use crate::websocket::{self, Messages, NotUpgraded, Upgrade};

/// The words the home refuses a code with that another phone spent first.
const CODE_USED: &str = "This code has already been used";

/// **What the scanned code says of the home**, which the phone pins: everything but the code.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ScannedHome {
    /// The home's device id.
    pub home: String,
    /// The home's public link key.
    pub key: Vec<u8>,
    /// The address the route listens on.
    pub address: String,
    pub port: u16,
}

/// What to send, and what happened, after the bytes Swift handed in.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PairingStep {
    pub send: Vec<u8>,
    pub events: Vec<PairingEvent>,
}

/// What a pairing came to, in the order it happened.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum PairingEvent {
    /// The handshake completed. The device key signs `device_bytes`, with no unlock, and the
    /// approval key, where the phone made one, `signing_bytes`, after its Face ID or Touch ID.
    /// Where the phone pairs again, the device key it had signs `replaces_bytes`; there are none
    /// where the home would not read them. Then Swift calls `introduce`. A home that does not know
    /// the kinds of key (`knows_kinds`) takes no phone that brings no approval key.
    Sign {
        device_bytes: Vec<u8>,
        signing_bytes: Vec<u8>,
        replaces_bytes: Option<Vec<u8>>,
        knows_kinds: bool,
    },
    /// The computer waits for the person to type `number` there. It is shown only now.
    Number { number: String },
    /// Paired, as the device `device`. `service` and `host` are the Bonjour names to find the
    /// home by.
    Paired {
        device: String,
        service: Option<String>,
        host: Option<String>,
    },
    /// Not paired, and why. Nothing more is said on the connection.
    Ended { why: PairingEnded },
}

/// **The approval key a phone brings as it pairs** (ADR 0136 as amended 2026-12-26): its public
/// half (SEC1), its signature (DER) and which unlock it takes.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct BroughtKey {
    pub key: Vec<u8>,
    pub signature: Vec<u8>,
    pub biometry: Biometry,
}

/// Why a pairing ended with no phone paired.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum PairingEnded {
    /// The code was used already.
    CodeUsed,
    /// The code ran out, or was taken back.
    CodeExpired,
    /// The computer is not waiting for a phone.
    NoCode,
    /// The computer ended the connection before the handshake completed: the code is not this
    /// computer's, or it no longer takes it.
    NotAccepted,
    /// The computer said why, in `said`.
    Refused { said: String },
    /// The other end does not speak this app's pairing.
    NotUnderstood,
    /// The connection ended part way.
    WentAway,
}

enum Stage {
    Upgrading(Upgrade),
    Open(Messages),
    Ended,
}

struct Going {
    stage: Stage,
    link: Link,
    /// The device id the phone had on this home, where it pairs again.
    replaces: Option<String>,
    knows_kinds: bool,
}

/// **One pairing with the home a scanned code names.**
#[derive(uniffi::Object)]
pub struct Pairing {
    home: ScannedHome,
    request: Vec<u8>,
    going: Mutex<Going>,
}

#[uniffi::export]
impl Pairing {
    /// A pairing with the home the text `scanned` names, as the holder of the X25519 link key
    /// whose private half is `link_key`. `replaces` is the device id the phone has on that home
    /// already, where it pairs again.
    #[uniffi::constructor]
    pub fn new(
        scanned: String,
        link_key: Vec<u8>,
        replaces: Option<String>,
    ) -> Result<Arc<Self>, BridgeError> {
        let read = Scanned::read(&scanned).ok_or(BridgeError::NotAPairingCode)?;
        if !on_a_private_network(read.address) {
            return Err(BridgeError::NotOnAPrivateNetwork);
        }
        let private: [u8; 32] = link_key
            .as_slice()
            .try_into()
            .map_err(|_| BridgeError::NotALinkKey)?;
        let at = std::net::SocketAddr::new(read.address, read.port).to_string();
        let (upgrade, request) = Upgrade::asked(&at, websocket::PAIRING).map_err(|_| BridgeError::NoRandomness)?;
        Ok(Arc::new(Self {
            home: ScannedHome {
                home: read.home.clone(),
                key: read.key.to_vec(),
                address: read.address.to_string(),
                port: read.port,
            },
            request,
            going: Mutex::new(Going {
                stage: Stage::Upgrading(upgrade),
                link: Link::new(&read, Zeroizing::new(private)),
                replaces,
                knows_kinds: false,
            }),
        }))
    }

    /// What the code says of the home, to pin.
    pub fn home(&self) -> ScannedHome {
        self.home.clone()
    }

    /// The first bytes to send once connected.
    pub fn opening(&self) -> Vec<u8> {
        self.request.clone()
    }

    /// Takes in `bytes` read from the connection.
    pub fn heard(&self, bytes: Vec<u8>) -> PairingStep {
        let mut going = self.going.lock().unwrap_or_else(PoisonError::into_inner);
        let mut step = PairingStep {
            send: Vec::new(),
            events: Vec::new(),
        };
        if let Err(why) = going.went_on(&bytes, &mut step) {
            going.stage = Stage::Ended;
            step.events.push(PairingEvent::Ended { why });
        }
        step
    }

    /// The phone's introduction, to send once it has signed: the device key its Secure Enclave
    /// made for this home (SEC1) with its signature (DER), the approval key with its own, or none
    /// where the phone has no Face ID or Touch ID set up and is reading only, the old device key's
    /// signature where the phone pairs again, its name and the app's version.
    pub fn introduce(
        &self,
        device_key: Vec<u8>,
        device_signature: Vec<u8>,
        approval: Option<BroughtKey>,
        replaces_signature: Option<Vec<u8>>,
        name: String,
        app: String,
    ) -> Result<Vec<u8>, BridgeError> {
        let mut going = self.going.lock().unwrap_or_else(PoisonError::into_inner);
        if !matches!(going.stage, Stage::Open(_)) {
            return Err(BridgeError::NotNow);
        }
        if approval.is_none() && !going.knows_kinds {
            return Err(BridgeError::HomeNeedsUpdate);
        }
        let brings = match &approval {
            Some(brought) => BringsKey::ApprovalKey {
                unlock: brought.biometry.unlock(),
            },
            None => BringsKey::Nothing {},
        };
        let (signing_key, signing_signature) = approval
            .map(|brought| (hex(&brought.key), hex(&brought.signature)))
            .unwrap_or_default();
        let replaces = going
            .replaces
            .clone()
            .zip(replaces_signature)
            .map(|(device, signature)| Replaces {
                device,
                signature: hex(&signature),
            });
        let said = Introduction {
            device_key: hex(&device_key),
            device_signature: hex(&device_signature),
            signing_key,
            signing_signature,
            name,
            app,
            // An older home reads neither, and takes an approval key as the signing key it knows.
            approves: going.knows_kinds.then_some(brings),
            replaces: replaces.filter(|_| going.knows_kinds),
        };
        let sealed = going
            .link
            .introduce(&said)
            .map_err(|_| BridgeError::NotNow)?;
        Messages::message(&sealed).map_err(|_| BridgeError::NotNow)
    }

    /// Why the pairing ended, where the connection closed before it had.
    pub fn closed(&self) -> PairingEnded {
        let mut going = self.going.lock().unwrap_or_else(PoisonError::into_inner);
        let handshaking = going.link.handshaking();
        going.stage = Stage::Ended;
        if handshaking {
            PairingEnded::NotAccepted
        } else {
            PairingEnded::WentAway
        }
    }
}

impl Going {
    fn went_on(&mut self, bytes: &[u8], step: &mut PairingStep) -> Result<(), PairingEnded> {
        let inside = match &mut self.stage {
            Stage::Ended => return Ok(()),
            Stage::Upgrading(upgrade) => {
                let Some(answered) = upgrade.heard(bytes) else {
                    return Ok(());
                };
                let after = answered.map_err(|not| match not {
                    NotUpgraded::CodeUsed => PairingEnded::CodeUsed,
                    NotUpgraded::CodeExpired => PairingEnded::CodeExpired,
                    NotUpgraded::NoCode => PairingEnded::NoCode,
                    NotUpgraded::NotUnderstood => PairingEnded::NotUnderstood,
                })?;
                let hello =
                    Messages::message(&Link::opening()).map_err(|_| PairingEnded::NotUnderstood)?;
                step.send.extend_from_slice(&hello);
                self.stage = Stage::Open(Messages::default());
                return self.went_on(&after, step);
            }
            Stage::Open(messages) => {
                let read = messages
                    .heard(bytes)
                    .map_err(|_| PairingEnded::NotUnderstood)?;
                step.send.extend_from_slice(&read.answers);
                if read.closed && read.inside.is_empty() {
                    return Err(if self.link.handshaking() {
                        PairingEnded::NotAccepted
                    } else {
                        PairingEnded::WentAway
                    });
                }
                read.inside
            }
        };
        let (send, heard) = self
            .link
            .heard(&inside)
            .map_err(|_| PairingEnded::NotUnderstood)?;
        if !send.is_empty() {
            let message = Messages::message(&send).map_err(|_| PairingEnded::NotUnderstood)?;
            step.send.extend_from_slice(&message);
        }
        for one in heard {
            let event = match one {
                Heard::Handshaken { hash, knows_kinds } => {
                    self.knows_kinds = knows_kinds;
                    PairingEvent::Sign {
                        device_bytes: signed::pairing_device_bytes(&hash),
                        signing_bytes: signed::pairing_signing_bytes(&hash),
                        replaces_bytes: self
                            .replaces
                            .as_ref()
                            .filter(|_| knows_kinds)
                            .map(|device| signed::replaces_bytes(&hash, device)),
                        knows_kinds,
                    }
                }
                Heard::Waiting { number } => PairingEvent::Number { number },
                Heard::Paired {
                    device,
                    service,
                    host,
                } => {
                    self.stage = Stage::Ended;
                    PairingEvent::Paired {
                        device,
                        service,
                        host,
                    }
                }
                Heard::NotPaired { why } => {
                    self.stage = Stage::Ended;
                    let why = shown(&why);
                    let why = if why == CODE_USED {
                        PairingEnded::CodeUsed
                    } else {
                        PairingEnded::Refused { said: why }
                    };
                    PairingEvent::Ended { why }
                }
            };
            step.events.push(event);
        }
        Ok(())
    }
}

/// The most characters of the home's words for why it did not pair that the phone shows.
const MOST_SAID_CHARS: usize = 200;

/// The home's words `said` as the phone shows them: one line of at most [`MOST_SAID_CHARS`], with
/// no control or direction characters.
pub(crate) fn shown(said: &str) -> String {
    let hidden = |one: char| {
        one.is_control()
            || matches!(one, '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
    };
    said.chars()
        .map(|one| if one.is_whitespace() { ' ' } else { one })
        .filter(|one| !hidden(*one))
        .take(MOST_SAID_CHARS)
        .collect::<String>()
        .trim()
        .to_owned()
}

/// **Whether `address` is on a private network** (ADR 0136 §1 and §5): a home or office range, a
/// range a private network such as a VPN deals out, or a link's own. A route is never anywhere
/// else, so a code naming any other address is no route's.
pub fn on_a_private_network(address: IpAddr) -> bool {
    match address.to_canonical() {
        IpAddr::V4(four) => {
            let [first, second, ..] = four.octets();
            four.is_private() || four.is_link_local() || (first == 100 && second & 0xC0 == 64)
        }
        IpAddr::V6(six) => {
            let first = six.segments()[0];
            first & 0xFE00 == 0xFC00 || first & 0xFFC0 == 0xFE80
        }
    }
}

/// `bytes` in lowercase hex, as the home reads a key or a signature.
pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
