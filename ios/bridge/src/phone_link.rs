// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A paired phone's own link to its home** (#9912; ADR 0136 §3): the phone's copy of
//! `purlis-session-protocol`'s `hostlink::phone::dial` with no code, and of the link's frames
//! after it (`hostlink::channel`), with no socket. It is fed the bytes the home sent, inside the
//! route's WebSocket, and says what to send back and what it heard. Its tests run it against the
//! home's own end (`tests.rs`), so the two copies cannot drift apart unseen.
//!
//! **On the wire**, inside the WebSocket's binary messages: the version hello and its answer;
//! Noise `XK`, the home's key the one the phone pinned at pairing; then sealed frames, each a
//! big-endian `u16` length and the sealed bytes, whose first byte, unsealed, is the frame's kind.
//! The phone's first sealed frame is its device key's signature over the handshake's hash. The
//! home answers it with its word, admitted or refused, and from then on the frames carry the
//! client protocol's bytes, and pings and their answers.

use zeroize::Zeroizing;

use crate::link::{
    self, Answer, Broke, MAGIC, MOST_HANDSHAKE_BYTES, MOST_HELLO_BYTES, MOST_NOISE_BYTES,
    REFUSED, SAID, VERSION, Version, framed, seal, written,
};

/// The kinds of sealed frame after the handshake (`hostlink::channel`).
const DATA: u8 = 0;
const PING: u8 = 1;
const PONG: u8 = 2;
const ADMITTED: u8 = 3;

/// The most bytes of the client protocol one frame carries, as the home sends them.
const MOST_DATA_BYTES: usize = 16 * 1024;

const PARAMS: &str = "Noise_XK_25519_ChaChaPoly_BLAKE2s";

/// What the home said on the link, once it could be read.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Heard {
    /// The handshake completed: the phone's device key signs `bytes`
    /// (`signed::link_bytes`), and the phone sends it with [`PhoneLink::prove`].
    Sign { bytes: Vec<u8> },
    /// The home let the link in: the client protocol may begin.
    Admitted,
    /// Bytes of the client protocol.
    Inside(Vec<u8>),
    /// The home refused the link, and its words for why.
    Refused(String),
}

enum Stage {
    Hello,
    /// The phone's first message is sent: a close now is the home not holding the key the phone
    /// pinned, or not taking it.
    Handshake(Box<snow::HandshakeState>),
    /// Handshaken: the phone is still to prove its device key.
    Proving(Box<snow::TransportState>),
    /// Proved: the home's word comes next.
    Word(Box<snow::TransportState>),
    /// Let in.
    Carrying(Box<snow::TransportState>),
    Ended,
}

/// **The phone's end of one link to its home.** The link key is wiped when it is dropped.
pub(crate) struct PhoneLink {
    stage: Stage,
    read: Vec<u8>,
    home: String,
    home_key: [u8; 32],
    private: Zeroizing<[u8; 32]>,
}

impl PhoneLink {
    /// A link to the home `home`, whose public link key is `home_key`, as the holder of the link
    /// key `private`.
    pub(crate) fn new(home: &str, home_key: [u8; 32], private: Zeroizing<[u8; 32]>) -> Self {
        Self {
            stage: Stage::Hello,
            read: Vec::new(),
            home: home.to_owned(),
            home_key,
            private,
        }
    }

    /// The hello: the first bytes the phone sends.
    pub(crate) fn opening() -> Vec<u8> {
        link::Link::opening()
    }

    /// Whether the phone's first message is sent and the home has not answered it: a close then
    /// says the home does not take the key the phone pinned.
    pub(crate) fn at_the_first_message(&self) -> bool {
        matches!(self.stage, Stage::Handshake(_))
    }

    /// Whether the home let the link in.
    pub(crate) fn admitted(&self) -> bool {
        matches!(self.stage, Stage::Carrying(_))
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

    /// The device key's `signature` (DER) over the handshake, sealed, to send.
    pub(crate) fn prove(&mut self, signature: &[u8]) -> Result<Vec<u8>, Broke> {
        let Stage::Proving(mut transport) = std::mem::replace(&mut self.stage, Stage::Ended) else {
            return Err(Broke::NotUnderstood);
        };
        let mut plain = Vec::with_capacity(1 + signature.len());
        plain.push(SAID);
        plain.extend_from_slice(signature);
        let sealed = seal(&mut transport, &plain)?;
        self.stage = Stage::Word(transport);
        Ok(framed(&sealed))
    }

    /// `bytes` of the client protocol, sealed in as many frames as they need, to send.
    pub(crate) fn inside(&mut self, bytes: &[u8]) -> Result<Vec<u8>, Broke> {
        let Stage::Carrying(transport) = &mut self.stage else {
            return Err(Broke::NotUnderstood);
        };
        let mut send = Vec::new();
        for chunk in bytes.chunks(MOST_DATA_BYTES) {
            send.extend_from_slice(&frame_of(transport, DATA, chunk)?);
        }
        Ok(send)
    }

    fn went_on(&mut self, send: &mut Vec<u8>, heard: &mut Vec<Heard>) -> Result<(), Broke> {
        loop {
            match std::mem::replace(&mut self.stage, Stage::Ended) {
                Stage::Hello => {
                    let Some(agreed) = self.answer()? else {
                        self.stage = Stage::Hello;
                        return Ok(());
                    };
                    let mut state = self.initiator(agreed)?;
                    send.extend_from_slice(&framed(&written(&mut state)?));
                    self.stage = Stage::Handshake(Box::new(state));
                }
                Stage::Handshake(mut state) => {
                    let Some(message) = self.frame() else {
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
                    heard.push(Heard::Sign {
                        bytes: purlis_client_protocol::signed::link_bytes(&hash),
                    });
                    self.stage = Stage::Proving(Box::new(transport));
                }
                // The home refuses a key it holds no record of before the proof is read.
                Stage::Proving(mut transport) => {
                    let Some(plain) = self.opened(&mut transport)? else {
                        self.stage = Stage::Proving(transport);
                        return Ok(());
                    };
                    heard.push(refusal(&plain)?);
                    return Ok(());
                }
                Stage::Word(mut transport) => {
                    let Some(plain) = self.opened(&mut transport)? else {
                        self.stage = Stage::Word(transport);
                        return Ok(());
                    };
                    match plain.split_first() {
                        Some((&ADMITTED, [])) => {
                            heard.push(Heard::Admitted);
                            self.stage = Stage::Carrying(transport);
                        }
                        _ => {
                            heard.push(refusal(&plain)?);
                            return Ok(());
                        }
                    }
                }
                Stage::Carrying(mut transport) => {
                    let Some(plain) = self.opened(&mut transport)? else {
                        self.stage = Stage::Carrying(transport);
                        return Ok(());
                    };
                    match plain.split_first() {
                        Some((&DATA, bytes)) => heard.push(Heard::Inside(bytes.to_vec())),
                        Some((&PING, [])) => {
                            send.extend_from_slice(&frame_of(&mut transport, PONG, &[])?);
                        }
                        Some((&PONG, [])) => {}
                        // A kind this link does not know ends it: it fails closed.
                        _ => return Err(Broke::NotUnderstood),
                    }
                    self.stage = Stage::Carrying(transport);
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
            Answer::Accept(agreed) if agreed == VERSION => Ok(Some(agreed)),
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
            .and_then(snow::Builder::build_initiator)
            .map_err(|_| Broke::NotUnderstood)
    }

    /// The next whole frame read, taken out of what was read.
    fn frame(&mut self) -> Option<Vec<u8>> {
        let head = self.read.get(..2)?;
        let length = usize::from(u16::from_be_bytes([head[0], head[1]]));
        if self.read.len() < 2 + length {
            return None;
        }
        let frame = self.read[2..2 + length].to_vec();
        self.read.drain(..2 + length);
        Some(frame)
    }

    /// The next whole frame read, unsealed.
    fn opened(&mut self, transport: &mut snow::TransportState) -> Result<Option<Vec<u8>>, Broke> {
        let Some(sealed) = self.frame() else {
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

/// One frame of `kind` and `bytes`, sealed and framed.
fn frame_of(transport: &mut snow::TransportState, kind: u8, bytes: &[u8]) -> Result<Vec<u8>, Broke> {
    let mut plain = Vec::with_capacity(1 + bytes.len());
    plain.push(kind);
    plain.extend_from_slice(bytes);
    Ok(framed(&seal(transport, &plain)?))
}

/// A frame of the home's refusal, as what was heard.
fn refusal(plain: &[u8]) -> Result<Heard, Broke> {
    match plain.split_first() {
        Some((&REFUSED, why)) => Ok(Heard::Refused(String::from_utf8_lossy(why).into_owned())),
        _ => Err(Broke::NotUnderstood),
    }
}

/// What the handshake binds besides the keys, as the home binds it for a phone's link.
fn prologue(agreed: Version, home: &str) -> Vec<u8> {
    format!(
        "purlis phone link; for phone; offered {}.{}; agreed {}.{}; to {home}",
        VERSION.major, VERSION.minor, agreed.major, agreed.minor
    )
    .into_bytes()
}
