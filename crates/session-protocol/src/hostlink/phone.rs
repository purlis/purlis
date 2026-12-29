// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A phone's link to its home, and the link it is paired over** (#9759, #9760; ADR 0136 §3 and
//! §4). It is the link between two hosts ([`super`]) with three things its own: a version and a
//! magic, so neither can move or be taken for the other; the pattern `XK`, as the phone holds the
//! home's key before it dials; and a message the phone sends as its first sealed frame, before
//! the home says whether it is let in.
//!
//! **Each is for one [`Purpose`]**, which the prologue binds: a handshake made to pair never
//! completes as a phone's link, nor the reverse. Pairing is `XKpsk0`, whose pre-shared key is made
//! of the pairing code, so a dialer without the code fails at its first message.
//!
//! **What completes is not yet let in.** [`answer`] hands back a [`Handshaken`], which says which
//! key the other end proved and the hash of the handshake, and carries nothing until its caller
//! admits it. Who a key belongs to is the host's to say (`purlis_host::phones`).
//!
//! This module names no way the bytes travel: the WebSocket is the route's.

use bytes::Bytes;
use futures::{SinkExt, StreamExt};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncRead, AsyncWrite, DuplexStream};

use super::handshake::{Open, Seal, noise};
use super::{Heard, Identity, LinkRefused, Liveness, Pinned, PublicKey, Zeroizing, channel};
use crate::version::{self, Speaks, Version};

/// The version of a phone's link, apart from the runner link's ([`super::VERSION`]).
///
/// 1.1 has a home read, as a phone pairs, what kind of key it brings to approve with and which phone
/// it was (ADR 0136 as amended 2026-12-26). The handshake is 1.0's.
pub const VERSION: Version = Version { major: 1, minor: 1 };

/// What every message of its hello opens with.
pub const MAGIC: &[u8; 8] = b"\x89PPL\r\n\x1a\n";

/// The most bytes one message before admission is: a proof, or what a pairing says.
pub const MOST_SAID_BYTES: usize = 4096;

/// How many bytes a pairing code is: 128 random bits.
pub const CODE_BYTES: usize = 16;

/// A frame of what either end says before the home admits the link. It is no kind the link
/// between hosts knows ([`super::channel`]).
const SAID: u8 = 16;

/// What a link is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    /// A paired phone's link, which carries the client protocol.
    Phone,
    /// The one link a phone is paired over.
    Pairing,
}

impl Purpose {
    /// The WebSocket subprotocol that asks for it.
    pub const fn subprotocol(self) -> &'static str {
        match self {
            Self::Phone => "purlis-phone.1",
            Self::Pairing => "purlis-pair.1",
        }
    }

    /// The purpose the subprotocol `asked` names.
    pub fn of_subprotocol(asked: &str) -> Option<Self> {
        [Self::Phone, Self::Pairing]
            .into_iter()
            .find(|one| one.subprotocol() == asked)
    }

    const fn word(self) -> &'static str {
        match self {
            Self::Phone => "phone",
            Self::Pairing => "pairing",
        }
    }
}

/// **A pairing code**: 128 random bits, wiped when dropped and never printed.
#[derive(Clone, PartialEq, Eq)]
pub struct PairingCode(Zeroizing<[u8; CODE_BYTES]>);

impl PairingCode {
    /// A new one, from the system's generator.
    pub fn generate() -> Result<Self, String> {
        let mut code = Zeroizing::new([0u8; CODE_BYTES]);
        getrandom::fill(code.as_mut_slice()).map_err(|why| why.to_string())?;
        Ok(Self(code))
    }

    /// The one whose bytes a QR code held.
    pub fn from_bytes(code: [u8; CODE_BYTES]) -> Self {
        Self(Zeroizing::new(code))
    }

    /// Its bytes, for the QR code alone.
    pub fn bytes(&self) -> &[u8; CODE_BYTES] {
        &self.0
    }

    /// The handshake's pre-shared key.
    fn key(&self) -> Zeroizing<[u8; 32]> {
        let mut made = Sha256::new();
        made.update(b"purlis phone pairing code, version 1\0");
        made.update(self.0.as_slice());
        Zeroizing::new(made.finalize().into())
    }
}

/// Says that it is a pairing code, never which.
impl std::fmt::Debug for PairingCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PairingCode(..)")
    }
}

/// How many different numbers [`number`] makes.
const NUMBERS: u32 = 1_000_000;

/// **The six digits both ends of a pairing handshake make of its `hash`**, which the phone shows
/// and the person types on the home. Every number is as likely as another.
pub fn number(hash: &[u8]) -> String {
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

/// Whether `typed` is the number `made`, compared in constant time.
pub fn same_number(typed: &str, made: &str) -> bool {
    use subtle::ConstantTimeEq as _;
    typed.as_bytes().ct_eq(made.as_bytes()).into()
}

/// What the handshake binds besides the keys.
fn prologue(purpose: Purpose, offered: &[Version], agreed: Version, home: &str) -> Vec<u8> {
    let offered: Vec<String> = offered
        .iter()
        .map(|version| format!("{}.{}", version.major, version.minor))
        .collect();
    format!(
        "purlis phone link; for {}; offered {}; agreed {}.{}; to {home}",
        purpose.word(),
        offered.join(","),
        agreed.major,
        agreed.minor
    )
    .into_bytes()
}

fn params(purpose: Purpose) -> snow::params::NoiseParams {
    match purpose {
        Purpose::Phone => "Noise_XK_25519_ChaChaPoly_BLAKE2s",
        Purpose::Pairing => "Noise_XKpsk0_25519_ChaChaPoly_BLAKE2s",
    }
    .parse()
    .expect("a protocol name snow knows")
}

fn failed(why: impl ToString) -> LinkRefused {
    LinkRefused::HandshakeFailed(why.to_string())
}

/// **A link whose handshake completed, and that is not let in.** Dropping it closes it.
pub struct Handshaken<S> {
    messages: channel::Messages<S>,
    seal: Box<dyn Seal>,
    open: Box<dyn Open>,
    key: PublicKey,
    hash: Vec<u8>,
}

impl<S: AsyncRead + AsyncWrite + Unpin + Send + 'static> Handshaken<S> {
    /// The key the other end proved it holds.
    pub fn key(&self) -> PublicKey {
        self.key
    }

    /// The handshake's hash, the same at both ends and at no other handshake.
    pub fn hash(&self) -> &[u8] {
        &self.hash
    }

    /// Says `what` to the other end, before the link is let in.
    pub async fn say(&mut self, what: &[u8]) -> Result<(), LinkRefused> {
        let mut plain = Vec::with_capacity(1 + what.len());
        plain.push(SAID);
        plain.extend_from_slice(what);
        let sealed = self.seal.seal(&plain).map_err(failed)?;
        self.messages.send(Bytes::from(sealed)).await?;
        Ok(())
    }

    /// What the other end says next, before the link is let in.
    pub async fn heard(&mut self) -> Result<Vec<u8>, LinkRefused> {
        let frame = self.messages.next().await.ok_or(LinkRefused::WentAway)??;
        let plain = self.open.open(&frame).map_err(failed)?;
        match plain.split_first() {
            Some((&SAID, said)) if said.len() <= MOST_SAID_BYTES => Ok(said.to_vec()),
            _ => Err(failed("a frame this link does not know")),
        }
    }

    /// The home lets it in: the stream inside is the client protocol's, and when the link last
    /// heard the phone, which answers its pings while it runs (#9757).
    pub async fn admit(self, liveness: Liveness) -> Result<(DuplexStream, Heard), LinkRefused> {
        let (stream, ends) = channel::admit(self.messages, self.seal, self.open, liveness).await?;
        Ok((stream, ends.heard))
    }

    /// The home refuses it, saying why, and closes it.
    pub async fn refuse(self, why: &str) {
        channel::refuse(self.messages, self.seal, why).await;
    }

    /// The phone hears whether the home lets it in, and goes on with the stream inside.
    pub async fn admitted(mut self, liveness: Liveness) -> Result<DuplexStream, LinkRefused> {
        channel::word(&mut self.messages, self.open.as_mut()).await?;
        let (stream, _ends) = channel::run(self.messages, self.seal, self.open, liveness);
        Ok(stream)
    }
}

/// **The home's end**: the hello and the handshake, as `ours`, for a phone's link or, with a
/// `code`, for a pairing. A dialer that does not hold the home's key, or the code, is refused at
/// its first message, with nothing sent back.
///
/// It has no deadline of its own: the caller holds one over it and the proof that follows.
pub async fn answer<S: AsyncRead + AsyncWrite + Unpin + Send + 'static>(
    io: S,
    ours: &Identity,
    code: Option<&PairingCode>,
) -> Result<Handshaken<version::Negotiated<S>>, LinkRefused> {
    answer_for(purpose_of(code), io, ours, code).await
}

/// [`answer`], its prologue binding `purpose`.
async fn answer_for<S: AsyncRead + AsyncWrite + Unpin + Send + 'static>(
    purpose: Purpose,
    io: S,
    ours: &Identity,
    code: Option<&PairingCode>,
) -> Result<Handshaken<version::Negotiated<S>>, LinkRefused> {
    let (agreed, io) = version::answer_opening_with(io, &Speaks::new([VERSION]), MAGIC)
        .await
        .map_err(LinkRefused::from_hello)?;
    let mut messages = channel::framed(io);
    let private = ours
        .key
        .private()
        .ok_or_else(|| failed("this host's link key has no private half"))?;
    let bound = prologue(purpose, &agreed.offered, agreed.version, &ours.device);
    let shared = code.map(PairingCode::key);
    let mut builder = snow::Builder::new(params(purpose_of(code)))
        .local_private_key(private)
        .map_err(failed)?
        .prologue(&bound)
        .map_err(failed)?;
    if let Some(shared) = &shared {
        builder = builder.psk(0, shared).map_err(failed)?;
    }
    let mut state = builder.build_responder().map_err(failed)?;
    read(&mut messages, &mut state).await?;
    write(&mut messages, &mut state).await?;
    read(&mut messages, &mut state).await?;
    let key: [u8; 32] = state
        .get_remote_static()
        .and_then(|key| key.try_into().ok())
        .ok_or_else(|| failed("no key was offered"))?;
    handshaken(messages, state, PublicKey::from_bytes(key))
}

/// **The phone's end**: the hello and the handshake with `home`, as the holder of `ours`, for a
/// phone's link or, with a `code`, for a pairing.
pub async fn dial<S: AsyncRead + AsyncWrite + Unpin + Send + 'static>(
    io: S,
    ours: &super::LinkKey,
    home: &Pinned,
    code: Option<&PairingCode>,
) -> Result<Handshaken<version::Negotiated<S>>, LinkRefused> {
    dial_for(purpose_of(code), io, ours, home, code).await
}

/// [`dial`], its prologue binding `purpose`.
async fn dial_for<S: AsyncRead + AsyncWrite + Unpin + Send + 'static>(
    purpose: Purpose,
    io: S,
    ours: &super::LinkKey,
    home: &Pinned,
    code: Option<&PairingCode>,
) -> Result<Handshaken<version::Negotiated<S>>, LinkRefused> {
    let (agreed, io) = version::offer_opening_with(io, &Speaks::new([VERSION]), MAGIC)
        .await
        .map_err(LinkRefused::from_hello)?;
    let mut messages = channel::framed(io);
    let private = ours
        .private()
        .ok_or_else(|| failed("this phone's link key has no private half"))?;
    let bound = prologue(purpose, &agreed.offered, agreed.version, &home.device);
    let shared = code.map(PairingCode::key);
    let mut builder = snow::Builder::new(params(purpose_of(code)))
        .local_private_key(private)
        .map_err(failed)?
        .remote_public_key(home.key.as_bytes())
        .map_err(failed)?
        .prologue(&bound)
        .map_err(failed)?;
    if let Some(shared) = &shared {
        builder = builder.psk(0, shared).map_err(failed)?;
    }
    let mut state = builder.build_initiator().map_err(failed)?;
    write(&mut messages, &mut state).await?;
    read(&mut messages, &mut state).await?;
    write(&mut messages, &mut state).await?;
    handshaken(messages, state, home.key)
}

fn purpose_of(code: Option<&PairingCode>) -> Purpose {
    match code {
        Some(_) => Purpose::Pairing,
        None => Purpose::Phone,
    }
}

fn handshaken<S>(
    messages: channel::Messages<S>,
    state: snow::HandshakeState,
    key: PublicKey,
) -> Result<Handshaken<S>, LinkRefused> {
    let hash = state.get_handshake_hash().to_vec();
    let (seal, open) = noise::transport(state).map_err(LinkRefused::HandshakeFailed)?;
    Ok(Handshaken {
        messages,
        seal,
        open,
        key,
        hash,
    })
}

/// The most one message of the handshake is: two keys, their tags and an empty payload.
const MOST_HANDSHAKE_BYTES: usize = 256;

async fn read<S: AsyncRead + AsyncWrite + Unpin>(
    messages: &mut channel::Messages<S>,
    state: &mut snow::HandshakeState,
) -> Result<(), LinkRefused> {
    let message = messages.next().await.ok_or(LinkRefused::WentAway)??;
    if message.len() > MOST_HANDSHAKE_BYTES {
        return Err(failed("a message too long for a handshake"));
    }
    let mut payload = [0u8; MOST_HANDSHAKE_BYTES];
    state
        .read_message(&message, &mut payload)
        .map_err(failed)
        .map(|_| ())
}

async fn write<S: AsyncRead + AsyncWrite + Unpin>(
    messages: &mut channel::Messages<S>,
    state: &mut snow::HandshakeState,
) -> Result<(), LinkRefused> {
    let mut message = vec![0u8; MOST_HANDSHAKE_BYTES];
    let written = state.write_message(&[], &mut message).map_err(failed)?;
    message.truncate(written);
    messages.send(Bytes::from(message)).await?;
    Ok(())
}

#[cfg(test)]
mod tests;
