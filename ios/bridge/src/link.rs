// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The phone's end of the link it is paired over** (#9911; ADR 0136 §3 and §4): the phone's own
//! copy of `purlis-session-protocol`'s `hostlink::phone::dial`, for a pairing, with no socket. It
//! is fed the bytes the home sent, and says what to send back and what it heard. Its tests run it
//! against the home's own end (`tests.rs`), so the two copies cannot drift apart unseen.
//!
//! **On the wire** it is what the home reads: the version hello and its answer, each the link's
//! magic and one frame of JSON; then Noise `XKpsk0` with the pairing code as its pre-shared key;
//! then sealed frames, each a big-endian `u16` length and the sealed bytes, whose first byte,
//! unsealed, is the frame's kind.

use purlis_client_protocol::pairing::{HomeSays, Introduction, Scanned};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

/// What every message of the hello opens with: the phone link's, apart from the runner link's.
pub(crate) const MAGIC: &[u8; 8] = b"\x89PPL\r\n\x1a\n";

/// The phone link's version, which this app offers. A home of an earlier minor agrees to its own.
pub(crate) const VERSION: Version = Version { major: 1, minor: 1 };

/// The first version whose home reads the kind of a phone's key (ADR 0136 as amended 2026-12-26).
const KINDS_OF_KEY: Version = Version { major: 1, minor: 1 };

/// The longest hello answer read.
pub(crate) const MOST_HELLO_BYTES: usize = 4096;

/// The most one message of the handshake is: two keys, their tags and an empty payload.
pub(crate) const MOST_HANDSHAKE_BYTES: usize = 256;

/// The most a Noise message may be.
pub(crate) const MOST_NOISE_BYTES: usize = 65_535;

/// The most a frame of what the home says before admission is.
const MOST_SAID_BYTES: usize = 4096;

/// The kinds of sealed frame a pairing link carries.
pub(crate) const REFUSED: u8 = 4;
pub(crate) const SAID: u8 = 16;

const PARAMS: &str = "Noise_XKpsk0_25519_ChaChaPoly_BLAKE2s";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Version {
    pub(crate) major: u16,
    pub(crate) minor: u16,
}

impl Version {
    /// Whether a home may agree to it where [`VERSION`] was offered: its major, and no later minor.
    pub(crate) fn may_answer(self) -> bool {
        self.major == VERSION.major && self.minor <= VERSION.minor
    }
}

#[derive(Serialize)]
pub(crate) struct Hello {
    pub(crate) versions: Vec<Version>,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Answer {
    Accept(Version),
    Refuse {
        #[allow(dead_code)]
        speaks: Vec<u16>,
    },
}

/// What the home said, once it could be read.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Heard {
    /// The handshake completed: the phone's keys sign its `hash` (`signed::pairing_*_bytes`), and
    /// the phone introduces itself ([`Link::introduce`]). `knows_kinds` says whether the home reads
    /// the kind of a phone's key.
    Handshaken { hash: Vec<u8>, knows_kinds: bool },
    /// The home waits for the person to type `number` on the computer: shown only now.
    Waiting { number: String },
    /// Paired, as the device `device`.
    Paired {
        device: String,
        service: Option<String>,
        host: Option<String>,
    },
    /// Not paired, and the home's words for why.
    NotPaired { why: String },
}

/// Why the link ended where the home said nothing of it.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Broke {
    /// The other end does not speak this link, or broke its rules.
    NotUnderstood,
}

enum Stage {
    Hello,
    Handshake(Box<snow::HandshakeState>),
    /// Handshaken, and the phone is still to introduce itself.
    Introducing(Box<snow::TransportState>, Vec<u8>),
    /// Introduced: what the home says comes next.
    Listening(Box<snow::TransportState>, Vec<u8>),
    Ended,
}

/// **The phone's end of one pairing link.** The pairing code and the link key are wiped when it
/// is dropped.
pub(crate) struct Link {
    stage: Stage,
    read: Vec<u8>,
    home: String,
    home_key: [u8; 32],
    shared: Zeroizing<[u8; 32]>,
    private: Zeroizing<[u8; 32]>,
    knows_kinds: bool,
}

impl Link {
    /// A pairing with the home `scanned` names, as the holder of the link key `private`.
    pub(crate) fn new(scanned: &Scanned, private: Zeroizing<[u8; 32]>) -> Self {
        Self {
            stage: Stage::Hello,
            read: Vec::new(),
            home: scanned.home.clone(),
            home_key: scanned.key,
            shared: shared_key(&scanned.code),
            private,
            knows_kinds: false,
        }
    }

    /// The hello: the first bytes the phone sends.
    pub(crate) fn opening() -> Vec<u8> {
        let hello = Hello {
            versions: vec![VERSION],
        };
        let body = serde_json::to_vec(&hello).unwrap_or_default();
        let mut said = MAGIC.to_vec();
        said.extend_from_slice(&framed(&body));
        said
    }

    /// Whether the handshake has not completed yet.
    pub(crate) fn handshaking(&self) -> bool {
        matches!(self.stage, Stage::Hello | Stage::Handshake(_))
    }

    /// Takes in `bytes` the home sent: what to send back, and what was heard, in order.
    pub(crate) fn heard(&mut self, bytes: &[u8]) -> Result<(Vec<u8>, Vec<Heard>), Broke> {
        self.read.extend_from_slice(bytes);
        let mut send = Vec::new();
        let mut heard = Vec::new();
        let moved = self.went_on(&mut send, &mut heard);
        if moved.is_err() {
            self.stage = Stage::Ended;
        }
        moved.map(|()| (send, heard))
    }

    /// The phone's introduction, sealed, to send once the handshake completed.
    pub(crate) fn introduce(&mut self, said: &Introduction) -> Result<Vec<u8>, Broke> {
        let Stage::Introducing(mut transport, hash) =
            std::mem::replace(&mut self.stage, Stage::Ended)
        else {
            return Err(Broke::NotUnderstood);
        };
        let words = serde_json::to_vec(said).map_err(|_| Broke::NotUnderstood)?;
        let mut plain = Vec::with_capacity(1 + words.len());
        plain.push(SAID);
        plain.extend_from_slice(&words);
        let sealed = seal(&mut transport, &plain)?;
        self.stage = Stage::Listening(transport, hash);
        Ok(framed(&sealed))
    }

    fn went_on(&mut self, send: &mut Vec<u8>, heard: &mut Vec<Heard>) -> Result<(), Broke> {
        loop {
            match std::mem::replace(&mut self.stage, Stage::Ended) {
                Stage::Hello => {
                    let Some(answer) = self.answer()? else {
                        self.stage = Stage::Hello;
                        return Ok(());
                    };
                    self.knows_kinds = answer.minor >= KINDS_OF_KEY.minor;
                    let mut state = self.initiator(answer)?;
                    send.extend_from_slice(&framed(&written(&mut state)?));
                    self.stage = Stage::Handshake(Box::new(state));
                }
                Stage::Handshake(mut state) => {
                    let Some(message) = self.frame()? else {
                        self.stage = Stage::Handshake(state);
                        return Ok(());
                    };
                    if message.len() > MOST_HANDSHAKE_BYTES {
                        return Err(Broke::NotUnderstood);
                    }
                    let mut payload = [0u8; MOST_HANDSHAKE_BYTES];
                    state
                        .read_message(&message, &mut payload)
                        .map_err(|_| Broke::NotUnderstood)?;
                    send.extend_from_slice(&framed(&written(&mut state)?));
                    let hash = state.get_handshake_hash().to_vec();
                    let transport = state
                        .into_transport_mode()
                        .map_err(|_| Broke::NotUnderstood)?;
                    heard.push(Heard::Handshaken {
                        hash: hash.clone(),
                        knows_kinds: self.knows_kinds,
                    });
                    self.stage = Stage::Introducing(Box::new(transport), hash);
                }
                Stage::Introducing(mut transport, hash) => {
                    // The home says nothing before the phone has introduced itself, but a refusal.
                    let Some(plain) = self.opened(&mut transport)? else {
                        self.stage = Stage::Introducing(transport, hash);
                        return Ok(());
                    };
                    heard.push(refusal(&plain)?);
                    return Ok(());
                }
                Stage::Listening(mut transport, hash) => {
                    let Some(plain) = self.opened(&mut transport)? else {
                        self.stage = Stage::Listening(transport, hash);
                        return Ok(());
                    };
                    let said = match plain.split_first() {
                        Some((&SAID, words)) if words.len() <= MOST_SAID_BYTES => {
                            serde_json::from_slice::<HomeSays>(words)
                                .map_err(|_| Broke::NotUnderstood)?
                        }
                        _ => {
                            heard.push(refusal(&plain)?);
                            return Ok(());
                        }
                    };
                    match said {
                        HomeSays::Waiting {} => {
                            heard.push(Heard::Waiting {
                                number: number(&hash),
                            });
                            self.stage = Stage::Listening(transport, hash);
                        }
                        HomeSays::Paired {
                            device,
                            service,
                            host,
                        } => {
                            heard.push(Heard::Paired {
                                device,
                                service,
                                host,
                            });
                            return Ok(());
                        }
                        HomeSays::NotPaired { why } => {
                            heard.push(Heard::NotPaired { why });
                            return Ok(());
                        }
                    }
                }
                // Whatever comes after the end is not read.
                Stage::Ended => return Ok(()),
            }
        }
    }

    /// The home's answer to the hello, once it has all come.
    fn answer(&mut self) -> Result<Option<Version>, Broke> {
        let Some(head) = self.read.get(..MAGIC.len() + 2) else {
            return Ok(None);
        };
        if &head[..MAGIC.len()] != MAGIC {
            return Err(Broke::NotUnderstood);
        }
        let length = usize::from(u16::from_be_bytes([head[8], head[9]]));
        if length > MOST_HELLO_BYTES {
            return Err(Broke::NotUnderstood);
        }
        let Some(body) = self.read.get(MAGIC.len() + 2..MAGIC.len() + 2 + length) else {
            return Ok(None);
        };
        let answer: Answer = serde_json::from_slice(body).map_err(|_| Broke::NotUnderstood)?;
        self.read.drain(..MAGIC.len() + 2 + length);
        match answer {
            Answer::Accept(agreed) if agreed.may_answer() => Ok(Some(agreed)),
            _ => Err(Broke::NotUnderstood),
        }
    }

    fn initiator(&self, agreed: Version) -> Result<snow::HandshakeState, Broke> {
        let bound = prologue(agreed, &self.home);
        let params: snow::params::NoiseParams = PARAMS.parse().map_err(|_| Broke::NotUnderstood)?;
        snow::Builder::new(params)
            .local_private_key(&self.private[..])
            .and_then(|built| built.remote_public_key(&self.home_key[..]))
            .and_then(|built| built.prologue(&bound))
            .and_then(|built| built.psk(0, &self.shared))
            .and_then(snow::Builder::build_initiator)
            .map_err(|_| Broke::NotUnderstood)
    }

    /// The next whole frame read, taken out of what was read.
    fn frame(&mut self) -> Result<Option<Vec<u8>>, Broke> {
        let Some(head) = self.read.get(..2) else {
            return Ok(None);
        };
        let length = usize::from(u16::from_be_bytes([head[0], head[1]]));
        if self.read.len() < 2 + length {
            return Ok(None);
        }
        let frame = self.read[2..2 + length].to_vec();
        self.read.drain(..2 + length);
        Ok(Some(frame))
    }

    /// The next whole frame read, unsealed.
    fn opened(&mut self, transport: &mut snow::TransportState) -> Result<Option<Vec<u8>>, Broke> {
        let Some(sealed) = self.frame()? else {
            return Ok(None);
        };
        let mut plain = vec![0u8; MOST_NOISE_BYTES];
        let length = transport
            .read_message(&sealed, &mut plain)
            .map_err(|_| Broke::NotUnderstood)?;
        plain.truncate(length);
        Ok(Some(plain))
    }
}

/// A frame of the home's refusal, as what was heard.
fn refusal(plain: &[u8]) -> Result<Heard, Broke> {
    match plain.split_first() {
        Some((&REFUSED, why)) => Ok(Heard::NotPaired {
            why: String::from_utf8_lossy(why).into_owned(),
        }),
        _ => Err(Broke::NotUnderstood),
    }
}

pub(crate) fn written(state: &mut snow::HandshakeState) -> Result<Vec<u8>, Broke> {
    let mut message = vec![0u8; MOST_HANDSHAKE_BYTES];
    let length = state
        .write_message(&[], &mut message)
        .map_err(|_| Broke::NotUnderstood)?;
    message.truncate(length);
    Ok(message)
}

pub(crate) fn seal(transport: &mut snow::TransportState, plain: &[u8]) -> Result<Vec<u8>, Broke> {
    let mut sealed = vec![0u8; MOST_NOISE_BYTES];
    let length = transport
        .write_message(plain, &mut sealed)
        .map_err(|_| Broke::NotUnderstood)?;
    sealed.truncate(length);
    Ok(sealed)
}

/// `bytes` with their length before them, as a big-endian `u16`.
pub(crate) fn framed(bytes: &[u8]) -> Vec<u8> {
    let length = u16::try_from(bytes.len()).unwrap_or(u16::MAX);
    let mut said = Vec::with_capacity(2 + bytes.len());
    said.extend_from_slice(&length.to_be_bytes());
    said.extend_from_slice(bytes);
    said
}

/// What the handshake binds besides the keys, as the home binds it.
fn prologue(agreed: Version, home: &str) -> Vec<u8> {
    format!(
        "purlis phone link; for pairing; offered {}.{}; agreed {}.{}; to {home}",
        VERSION.major, VERSION.minor, agreed.major, agreed.minor
    )
    .into_bytes()
}

/// The handshake's pre-shared key, made of the pairing `code`.
fn shared_key(code: &[u8; 16]) -> Zeroizing<[u8; 32]> {
    let mut made = Sha256::new();
    made.update(b"purlis phone pairing code, version 1\0");
    made.update(code);
    Zeroizing::new(made.finalize().into())
}

/// How many different numbers [`number`] makes.
const NUMBERS: u32 = 1_000_000;

/// **The six digits both ends make of the handshake's `hash`**, each as likely as another.
pub(crate) fn number(hash: &[u8]) -> String {
    let fair = u32::MAX - u32::MAX % NUMBERS;
    let mut counter = 0u32;
    loop {
        let mut made = Sha256::new();
        made.update(b"purlis phone pairing number, version 1\0");
        made.update(counter.to_be_bytes());
        made.update(hash);
        let digest = made.finalize();
        let drawn = u32::from_be_bytes([digest[0], digest[1], digest[2], digest[3]]);
        if drawn < fair {
            return format!("{:06}", drawn % NUMBERS);
        }
        counter = counter.wrapping_add(1);
    }
}
