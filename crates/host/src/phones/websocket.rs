// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The WebSocket a phone's link travels in, held to the least it needs** (#9759, ADR 0136 §3):
//! one path, one subprotocol for each of the link's two purposes, and whole binary messages no
//! larger than a sealed frame. An extension a client offers is not agreed to, a ping is answered,
//! and anything else ends the connection. No message is read for what it says: the link inside
//! proves who is there.
//!
//! **What is inside is one stream of bytes.** A frame of the link may be split over messages, or
//! share one with the next, so each end joins what the messages carry and reads the link's frames
//! out of that.
//!
//! The frame headers are `tungstenite`'s and the request is read by `httparse`, both without the
//! rest of an HTTP server, which the host may not link
//! (`tests/it/the_host_links_no_git_http_or_keyring_code.rs`). `tungstenite`'s own handshake is
//! not used, as it joins a message sent in pieces and reads requests this route refuses.
//!
//! **No cleartext crosses it**: every message carries the link's own sealed bytes
//! ([`purlis_session_protocol::hostlink::phone`]).

use std::io;
use std::pin::Pin;
use std::task::{Context, Poll, ready};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use bytes::{Buf as _, BytesMut};
use purlis_session_protocol::hostlink::phone::Purpose;
use sha1::{Digest as _, Sha1};
use tokio::io::{AsyncRead, AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _, ReadBuf};
use tungstenite::protocol::frame::FrameHeader;
use tungstenite::protocol::frame::coding::{Control, Data, OpCode};

/// The one path the route answers.
pub const PATH: &str = "/purlis";

/// The most bytes of a request the route reads.
pub const MOST_UPGRADE_BYTES: usize = 4096;

/// The most bytes one message carries: a sealed frame and its length.
pub const MOST_MESSAGE_BYTES: usize = 65_535 + 2;

/// The most bytes a ping carries, as RFC 6455 has it.
const MOST_PING_BYTES: usize = 125;

/// The most headers a request may have.
const MOST_HEADERS: usize = 32;

/// What RFC 6455 has a server put after the key it was given.
const ACCEPTS: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";

/// Which end of a WebSocket this is. A phone masks what it sends, and its home does not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Home,
    Phone,
}

/// **Why a request was not upgraded**, as the status it is answered with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotUpgraded {
    /// It is no request this route answers.
    BadRequest,
    /// It asks to pair, and no code has been made.
    NoCode,
    /// It asks to pair, and the last code was used.
    CodeUsed,
    /// It asks to pair, and the last code ran out or was taken back.
    CodeExpired,
}

impl NotUpgraded {
    /// The status line's code and words.
    pub const fn status(self) -> &'static str {
        match self {
            Self::BadRequest => "400 Bad Request",
            Self::NoCode => "403 Forbidden",
            Self::CodeUsed => "409 Conflict",
            Self::CodeExpired => "410 Gone",
        }
    }
}

/// **The home's end**: reads one request of at most [`MOST_UPGRADE_BYTES`], and answers it where
/// it asks for a purpose `allows` lets in now. What it is upgraded for, with the stream inside.
pub async fn upgraded<S>(
    mut io: S,
    allows: impl FnOnce(Purpose) -> Result<(), NotUpgraded>,
) -> io::Result<(Purpose, Stream<S>)>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let request = request(&mut io).await?;
    let asked = request
        .as_deref()
        .and_then(read_request)
        .ok_or(NotUpgraded::BadRequest)
        .and_then(|(purpose, accept)| allows(purpose).map(|()| (purpose, accept)));
    match asked {
        Ok((purpose, accept)) => {
            let said = format!(
                "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
                 Sec-WebSocket-Accept: {accept}\r\nSec-WebSocket-Protocol: {}\r\n\r\n",
                purpose.subprotocol()
            );
            io.write_all(said.as_bytes()).await?;
            io.flush().await?;
            Ok((purpose, Stream::over(io, Role::Home)))
        }
        Err(not) => {
            let said = format!(
                "HTTP/1.1 {}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                not.status()
            );
            io.write_all(said.as_bytes()).await?;
            io.shutdown().await?;
            Err(io::Error::new(io::ErrorKind::InvalidData, not.status()))
        }
    }
}

/// The request's bytes, where they end within the limit and nothing follows them.
async fn request<S: AsyncRead + Unpin>(io: &mut S) -> io::Result<Option<Vec<u8>>> {
    let mut said = vec![0u8; MOST_UPGRADE_BYTES];
    let mut length = 0;
    loop {
        let read = io.read(&mut said[length..]).await?;
        if read == 0 {
            // Gone, or full with no end in it.
            return Ok(None);
        }
        length += read;
        if let Some(at) = said[..length]
            .windows(4)
            .position(|four| four == b"\r\n\r\n")
        {
            // A client waits for the answer before it sends more, and a body is refused.
            let whole = at + 4 == length;
            said.truncate(length);
            return Ok(whole.then_some(said));
        }
        if length == said.len() {
            return Ok(None);
        }
    }
}

/// What the request asks to be upgraded for, and what proves it was read.
fn read_request(said: &[u8]) -> Option<(Purpose, String)> {
    let mut headers = [httparse::EMPTY_HEADER; MOST_HEADERS];
    let mut request = httparse::Request::new(&mut headers);
    let whole = request.parse(said).ok()?.is_complete();
    if !whole
        || request.method != Some("GET")
        || request.path != Some(PATH)
        || request.version != Some(1)
    {
        return None;
    }
    let one = |name: &str| {
        let mut named = request
            .headers
            .iter()
            .filter(|header| header.name.eq_ignore_ascii_case(name));
        let value = std::str::from_utf8(named.next()?.value).ok()?.trim();
        named.next().is_none().then_some(value)
    };
    let sent = |name: &str| {
        request
            .headers
            .iter()
            .any(|header| header.name.eq_ignore_ascii_case(name))
    };
    // It has no body. An extension it offers is passed over, as the answer names none.
    if ["content-length", "transfer-encoding"]
        .into_iter()
        .any(sent)
    {
        return None;
    }
    let host = one("host")?;
    // A browser names the page that asks. A phone's system may name the home it asks.
    if sent("origin") && !one("origin").is_some_and(|origin| is_of(origin, host)) {
        return None;
    }
    let upgrades = one("upgrade")?.eq_ignore_ascii_case("websocket")
        && one("connection")?
            .split(',')
            .any(|word| word.trim().eq_ignore_ascii_case("upgrade"))
        && one("sec-websocket-version")? == "13";
    let purpose = Purpose::of_subprotocol(one("sec-websocket-protocol")?)?;
    let key = one("sec-websocket-key")?;
    let sixteen = STANDARD.decode(key).is_ok_and(|key| key.len() == 16);
    (upgrades && sixteen).then(|| (purpose, accept(key)))
}

/// Whether `origin` is the home at `host` itself, by an address or a name of its own network: no
/// page of another site's is served there.
fn is_of(origin: &str, host: &str) -> bool {
    let name = host.rsplit_once(':').map_or(host, |(name, _)| name);
    let its_own = name.parse::<std::net::Ipv4Addr>().is_ok()
        || name
            .trim_end_matches('.')
            .to_ascii_lowercase()
            .ends_with(".local");
    its_own
        && ["http://", "ws://"].iter().any(|scheme| {
            origin
                .strip_prefix(scheme)
                .is_some_and(|at| at.eq_ignore_ascii_case(host))
        })
}

fn accept(key: &str) -> String {
    let mut made = Sha1::new();
    made.update(key.as_bytes());
    made.update(ACCEPTS.as_bytes());
    STANDARD.encode(made.finalize())
}

/// **The phone's end**: asks `host` to upgrade `io` for `purpose`, and hands on the stream inside,
/// or the status it was refused with.
pub async fn asked<S>(mut io: S, host: &str, purpose: Purpose) -> io::Result<Stream<S>>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let mut key = [0u8; 16];
    getrandom::fill(&mut key).map_err(io::Error::other)?;
    let key = STANDARD.encode(key);
    let said = format!(
        "GET {PATH} HTTP/1.1\r\nHost: {host}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
         Sec-WebSocket-Version: 13\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Protocol: {}\r\n\
         \r\n",
        purpose.subprotocol()
    );
    io.write_all(said.as_bytes()).await?;
    io.flush().await?;
    let not = |why: &str| io::Error::new(io::ErrorKind::InvalidData, why.to_owned());
    let answer = request(&mut io)
        .await?
        .ok_or_else(|| not("no answer to the request"))?;
    let mut headers = [httparse::EMPTY_HEADER; MOST_HEADERS];
    let mut response = httparse::Response::new(&mut headers);
    response.parse(&answer).map_err(io::Error::other)?;
    if response.code != Some(101) {
        return Err(not(&response.code.unwrap_or_default().to_string()));
    }
    let proved = response.headers.iter().any(|header| {
        header.name.eq_ignore_ascii_case("sec-websocket-accept")
            && header.value == accept(&key).as_bytes()
    });
    if !proved {
        return Err(not("the answer is not to this request"));
    }
    Ok(Stream::over(io, Role::Phone))
}

/// **The bytes inside a WebSocket**, as one stream. What is written goes as one binary message at
/// each flush, so a link that flushes a frame at a time sends one a message.
pub struct Stream<S> {
    io: S,
    role: Role,
    /// What was read and not yet a whole message.
    raw: BytesMut,
    /// What is left of the message read last.
    inside: BytesMut,
    /// What was written since the last flush.
    written: BytesMut,
    /// Whole messages on their way out.
    going: BytesMut,
    /// What the last ping carried, until it is answered: one answer does for those before it.
    pinged: Option<BytesMut>,
    closed: bool,
}

impl<S> Stream<S> {
    /// The stream inside `io`, which was upgraded already.
    pub fn over(io: S, role: Role) -> Self {
        Self {
            io,
            role,
            raw: BytesMut::new(),
            inside: BytesMut::new(),
            written: BytesMut::new(),
            going: BytesMut::new(),
            pinged: None,
            closed: false,
        }
    }

    /// Takes the next whole message out of what was read: whether there was one.
    fn taken(&mut self) -> io::Result<bool> {
        let ends = |why: &str| Err(io::Error::new(io::ErrorKind::InvalidData, why.to_owned()));
        let mut at = io::Cursor::new(&self.raw[..]);
        let Some((header, length)) = FrameHeader::parse(&mut at).map_err(io::Error::other)? else {
            return Ok(false);
        };
        let begins = usize::try_from(at.position()).unwrap_or(usize::MAX);
        if header.rsv1 || header.rsv2 || header.rsv3 {
            return ends("a message with an extension");
        }
        if header.mask.is_some() != (self.role == Role::Home) {
            return ends("a message masked as the other end's");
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
            _ => return ends("not a whole binary message"),
        };
        let length = usize::try_from(length).unwrap_or(usize::MAX);
        if length > most {
            return ends("a message larger than one of its kind may be");
        }
        if self.raw.len() - begins < length {
            return Ok(false);
        }
        self.raw.advance(begins);
        let mut inside = self.raw.split_to(length);
        if let Some(mask) = header.mask {
            masked(&mut inside, mask);
        }
        match control {
            None => self.inside = inside,
            Some(Control::Ping) => self.pinged = Some(inside),
            // An answer to nothing this end asked.
            Some(_) => {}
        }
        Ok(true)
    }

    /// Makes one message of what was written since the last.
    fn packed(&mut self) -> io::Result<()> {
        if self.written.is_empty() {
            return Ok(());
        }
        let payload = self.written.split();
        self.sends(OpCode::Data(Data::Binary), payload)
    }

    /// Puts one whole message behind those on their way out.
    fn sends(&mut self, opcode: OpCode, mut payload: BytesMut) -> io::Result<()> {
        let mask = match self.role {
            Role::Home => None,
            Role::Phone => {
                let mut mask = [0u8; 4];
                getrandom::fill(&mut mask).map_err(io::Error::other)?;
                masked(&mut payload, mask);
                Some(mask)
            }
        };
        let header = FrameHeader {
            is_final: true,
            rsv1: false,
            rsv2: false,
            rsv3: false,
            opcode,
            mask,
        };
        let mut said = Vec::with_capacity(14 + payload.len());
        header
            .format(payload.len() as u64, &mut said)
            .map_err(io::Error::other)?;
        said.extend_from_slice(&payload);
        self.going.extend_from_slice(&said);
        Ok(())
    }
}

/// Masks `bytes` with `mask`, or takes it off them.
fn masked(bytes: &mut [u8], mask: [u8; 4]) {
    for (byte, mask) in bytes.iter_mut().zip(mask.iter().cycle()) {
        *byte ^= mask;
    }
}

impl<S: AsyncWrite + Unpin> Stream<S> {
    /// Sends every message on its way out, and the answer to a ping behind them.
    fn poll_gone(&mut self, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        loop {
            while !self.going.is_empty() {
                let sent = ready!(Pin::new(&mut self.io).poll_write(cx, &self.going))?;
                if sent == 0 {
                    return Poll::Ready(Err(io::ErrorKind::WriteZero.into()));
                }
                self.going.advance(sent);
            }
            let Some(pinged) = self.pinged.take() else {
                return Poll::Ready(Ok(()));
            };
            self.sends(OpCode::Control(Control::Pong), pinged)?;
        }
    }
}

impl<S: AsyncRead + AsyncWrite + Unpin> AsyncRead for Stream<S> {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        loop {
            if !this.inside.is_empty() {
                let most = this.inside.len().min(buf.remaining());
                buf.put_slice(&this.inside.split_to(most));
                return Poll::Ready(Ok(()));
            }
            if this.closed {
                return Poll::Ready(Ok(()));
            }
            if this.taken()? || this.closed {
                continue;
            }
            // Answered as it is read, since this end may have nothing to write for a while. What
            // does not go out now goes at the next read or write.
            if this.pinged.is_some()
                && let Poll::Ready(sent) = this.poll_gone(cx)
            {
                sent?;
            }
            let mut read = [0u8; 8 * 1024];
            let mut more = ReadBuf::new(&mut read);
            ready!(Pin::new(&mut this.io).poll_read(cx, &mut more))?;
            if more.filled().is_empty() {
                this.closed = true;
            }
            this.raw.extend_from_slice(more.filled());
        }
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for Stream<S> {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        let this = self.get_mut();
        ready!(this.poll_gone(cx))?;
        if this.written.len() == MOST_MESSAGE_BYTES {
            this.packed()?;
            ready!(this.poll_gone(cx))?;
        }
        let taken = buf.len().min(MOST_MESSAGE_BYTES - this.written.len());
        this.written.extend_from_slice(&buf[..taken]);
        Poll::Ready(Ok(taken))
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        this.packed()?;
        ready!(this.poll_gone(cx))?;
        Pin::new(&mut this.io).poll_flush(cx)
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        this.packed()?;
        ready!(this.poll_gone(cx))?;
        Pin::new(&mut this.io).poll_shutdown(cx)
    }
}

#[cfg(test)]
mod tests;
