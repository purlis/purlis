// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The WebSocket the pairing link travels in**, the phone's end, with no socket (#9911; ADR 0136
//! §3 and its amendment of 2026-12-17): the request to upgrade, the home's answer to it, and whole
//! binary messages, masked as a phone's are. A ping is answered and a close ends it. Anything else
//! ends the connection, as the home's end (`purlis-host`'s `phones::websocket`) does.
//!
//! **A refused upgrade says why** by its status, which the phone tells the person: the code was
//! used, it ran out, or the computer has made none.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use sha1::{Digest as _, Sha1};
use tungstenite::protocol::frame::FrameHeader;
use tungstenite::protocol::frame::coding::{Control, Data, OpCode};

/// The one path the route answers.
const PATH: &str = "/purlis";

/// The subprotocol that asks for a pairing.
pub(crate) const PAIRING: &str = "purlis-pair.1";

/// The subprotocol that asks for a paired phone's own link (#9912).
pub(crate) const PHONE: &str = "purlis-phone.1";

/// The most bytes of the home's answer read.
const MOST_ANSWER_BYTES: usize = 4096;

/// The most bytes one message carries: a sealed frame and its length.
const MOST_MESSAGE_BYTES: usize = 65_535 + 2;

/// The most bytes a ping carries, as RFC 6455 has it.
const MOST_PING_BYTES: usize = 125;

/// The most headers an answer may have.
const MOST_HEADERS: usize = 32;

/// What RFC 6455 has a server put after the key it was given.
const ACCEPTS: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";

/// Why the home did not upgrade the request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NotUpgraded {
    /// The code was used already.
    CodeUsed,
    /// The code ran out, or was taken back.
    CodeExpired,
    /// The computer has made no code.
    NoCode,
    /// The answer is no answer of the route's.
    NotUnderstood,
}

/// **The request to upgrade**, and what proves the answer is to it.
pub(crate) struct Upgrade {
    key: String,
    read: Vec<u8>,
    /// The subprotocol asked for, which the answer must name.
    asked: &'static str,
}

impl Upgrade {
    /// A request to the route at `host` (an address and port) for the subprotocol `asked`
    /// ([`PAIRING`] or [`PHONE`]), and its bytes.
    pub(crate) fn asked(host: &str, asked: &'static str) -> Result<(Self, Vec<u8>), NotUpgraded> {
        let mut key = [0u8; 16];
        getrandom::fill(&mut key).map_err(|_| NotUpgraded::NotUnderstood)?;
        let key = STANDARD.encode(key);
        let said = format!(
            "GET {PATH} HTTP/1.1\r\nHost: {host}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
             Sec-WebSocket-Version: 13\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Protocol: \
             {asked}\r\n\r\n"
        );
        Ok((
            Self {
                key,
                read: Vec::new(),
                asked,
            },
            said.into_bytes(),
        ))
    }

    /// Takes in `bytes` of the answer: none while it has not all come, or what came after it once
    /// the request was upgraded.
    pub(crate) fn heard(&mut self, bytes: &[u8]) -> Option<Result<Vec<u8>, NotUpgraded>> {
        self.read.extend_from_slice(bytes);
        let Some(at) = self.read.windows(4).position(|four| four == b"\r\n\r\n") else {
            return (self.read.len() > MOST_ANSWER_BYTES)
                .then_some(Err(NotUpgraded::NotUnderstood));
        };
        let after = self.read.split_off(at + 4);
        Some(self.answered().map(|()| after))
    }

    fn answered(&self) -> Result<(), NotUpgraded> {
        let mut headers = [httparse::EMPTY_HEADER; MOST_HEADERS];
        let mut response = httparse::Response::new(&mut headers);
        let whole = response
            .parse(&self.read)
            .map_err(|_| NotUpgraded::NotUnderstood)?
            .is_complete();
        match response.code {
            Some(101) if whole => {}
            Some(409) => return Err(NotUpgraded::CodeUsed),
            Some(410) => return Err(NotUpgraded::CodeExpired),
            Some(403) => return Err(NotUpgraded::NoCode),
            _ => return Err(NotUpgraded::NotUnderstood),
        }
        let one = |name: &str| {
            response
                .headers
                .iter()
                .find(|header| header.name.eq_ignore_ascii_case(name))
                .map(|header| header.value)
        };
        let proved = one("sec-websocket-accept") == Some(accept(&self.key).as_bytes());
        let pairs = one("sec-websocket-protocol") == Some(self.asked.as_bytes());
        // The home agrees to no extension, so an answer naming one is not the home's.
        let plain = one("sec-websocket-extensions").is_none();
        if proved && pairs && plain {
            Ok(())
        } else {
            Err(NotUpgraded::NotUnderstood)
        }
    }
}

fn accept(key: &str) -> String {
    let mut made = Sha1::new();
    made.update(key.as_bytes());
    made.update(ACCEPTS.as_bytes());
    STANDARD.encode(made.finalize())
}

/// What the messages read so far carried.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Read {
    /// The bytes inside the binary messages, joined.
    pub inside: Vec<u8>,
    /// Answers to pings, to send.
    pub answers: Vec<u8>,
    /// The home closed the WebSocket.
    pub closed: bool,
}

/// **The messages of an upgraded WebSocket**, the phone's end.
#[derive(Default)]
pub(crate) struct Messages {
    raw: Vec<u8>,
    closed: bool,
}

/// The WebSocket broke a rule, and ends.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Broken;

impl Messages {
    /// `payload` as one whole binary message, masked.
    pub(crate) fn message(payload: &[u8]) -> Result<Vec<u8>, Broken> {
        if payload.len() > MOST_MESSAGE_BYTES {
            return Err(Broken);
        }
        sent(OpCode::Data(Data::Binary), payload)
    }

    /// Takes in `bytes` the home sent.
    pub(crate) fn heard(&mut self, bytes: &[u8]) -> Result<Read, Broken> {
        let mut read = Read::default();
        if self.closed {
            read.closed = true;
            return Ok(read);
        }
        self.raw.extend_from_slice(bytes);
        while self.taken(&mut read)? {}
        read.closed = self.closed;
        Ok(read)
    }

    /// Takes the next whole message out of what was read: whether there was one.
    fn taken(&mut self, read: &mut Read) -> Result<bool, Broken> {
        if self.closed {
            return Ok(false);
        }
        let mut at = std::io::Cursor::new(&self.raw[..]);
        let Some((header, length)) = FrameHeader::parse(&mut at).map_err(|_| Broken)? else {
            return Ok(false);
        };
        let begins = usize::try_from(at.position()).map_err(|_| Broken)?;
        // An extension, or a message masked as a phone's: not the home's.
        if header.rsv1 || header.rsv2 || header.rsv3 || header.mask.is_some() {
            return Err(Broken);
        }
        let (control, most) = match header.opcode {
            OpCode::Data(Data::Binary) if header.is_final => (None, MOST_MESSAGE_BYTES),
            OpCode::Control(Control::Close) => {
                self.closed = true;
                return Ok(false);
            }
            OpCode::Control(control @ (Control::Ping | Control::Pong)) if header.is_final => {
                (Some(control), MOST_PING_BYTES)
            }
            _ => return Err(Broken),
        };
        let length = usize::try_from(length).map_err(|_| Broken)?;
        if length > most {
            return Err(Broken);
        }
        if self.raw.len() - begins < length {
            return Ok(false);
        }
        let payload: Vec<u8> = self.raw.drain(..begins + length).skip(begins).collect();
        match control {
            None => read.inside.extend_from_slice(&payload),
            Some(Control::Ping) => read
                .answers
                .extend_from_slice(&sent(OpCode::Control(Control::Pong), &payload)?),
            // An answer to nothing this end asked.
            Some(_) => {}
        }
        Ok(true)
    }
}

/// One whole message of `opcode`, masked as a phone's are.
fn sent(opcode: OpCode, payload: &[u8]) -> Result<Vec<u8>, Broken> {
    let mut mask = [0u8; 4];
    getrandom::fill(&mut mask).map_err(|_| Broken)?;
    let header = FrameHeader {
        is_final: true,
        rsv1: false,
        rsv2: false,
        rsv3: false,
        opcode,
        mask: Some(mask),
    };
    let mut said = Vec::with_capacity(14 + payload.len());
    header
        .format(payload.len() as u64, &mut said)
        .map_err(|_| Broken)?;
    said.extend(
        payload
            .iter()
            .zip(mask.iter().cycle())
            .map(|(byte, mask)| byte ^ mask),
    );
    Ok(said)
}
