// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Version negotiation: the first thing on every stream, before the multiplexer starts.
//!
//! **The exchange.** The client sends a hello naming every version it speaks, one per major
//! with the highest minor it has of that major. The host answers with the highest major both
//! speak, at the lower of the two minors, or refuses and says which majors it speaks. Then the
//! client is admitted as one client scope ([`crate::auth`]), and only then do both sides start
//! the multiplexer at that version. A host speaks its own major and the one before
//! it, which is how a client and a host one version apart always talk (ADR 0068 §4, N−1).
//!
//! **It fails closed.** No shared major is a refusal on both ends, never a guess. A client
//! does not believe an answer naming a version it never offered. A stream that does not open
//! with [`MAGIC`] is not this protocol and is refused before a byte of it is parsed, and so is
//! a hello longer than [`MOST_HELLO_BYTES`].
//!
//! **On the wire,** each message is [`MAGIC`], then one frame of tokio-util's
//! `LengthDelimitedCodec` with a big-endian `u16` length, holding JSON. JSON, because this is the one message that must stay readable to every future
//! version, and to a person reading a capture. Fields a version does not know are ignored, so
//! a later minor may add some.
//!
//! **Each end may say which build it is** ([`Build`], #10478), beside the versions in its hello
//! or its answer. It decides nothing here: what the ends can do together is the version's to
//! say. An end that says none is of a build from before the field, or one with no reason to say.
//!
//! The magic is PNG's trick: a first byte with the high bit set, then `\r\n`, `\x1a` and `\n`,
//! so a stream that strips the eighth bit, rewrites line endings or stops at a DOS end-of-file
//! fails at the first message instead of later and stranger.

use std::io::Cursor;

use bytes::{Bytes, BytesMut};
use futures::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use tokio::io::{
    AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, Chain, Join, ReadHalf, WriteHalf, join,
    split,
};
use tokio_util::codec::{FramedRead, FramedWrite, LengthDelimitedCodec, LengthDelimitedCodecError};

/// The stream after the handshake. Reading the answer may read past it, into what the other
/// end sent next; those bytes come first.
pub type Negotiated<S> = Join<Chain<Cursor<BytesMut>, ReadHalf<S>>, WriteHalf<S>>;

/// What every message of the negotiation opens with.
pub const MAGIC: &[u8; 8] = b"\x89CSP\r\n\x1a\n";

/// How long either end waits for the other's half of the handshake. [`crate::link`] holds one
/// deadline of this length over the whole of it: the version, the admission and the control
/// lane together.
pub const HANDSHAKE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

/// The longest hello or answer either end reads. A real one is a few dozen bytes.
pub const MOST_HELLO_BYTES: usize = 4096;

/// One version of the protocol. Minors within a major only add; a new major is a break. Ordered
/// by major, then minor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Version {
    pub major: u16,
    pub minor: u16,
}

/// **Which build of purlis an end is** (#10478): the version it announces, a dev build's
/// `<version>-dev.<run>` included, and the commit it was built from, where its build knew one.
/// Two ends are the same build where both are the same.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Build {
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
}

impl Build {
    /// The longest version or commit read from the other end.
    pub const MOST_BYTES: usize = 64;

    /// The build of `version`, from `commit` where one was named: a blank one is none.
    pub fn of(version: &str, commit: Option<&str>) -> Build {
        Build {
            version: version.to_owned(),
            commit: commit
                .filter(|commit| !commit.is_empty())
                .map(str::to_owned),
        }
    }

    /// Whether each part is a word a build says: short, and only what a version or a commit is
    /// made of, so it can be logged and shown as it came.
    fn reads(&self) -> bool {
        let word = |said: &str| {
            !said.is_empty()
                && said.len() <= Build::MOST_BYTES
                && said
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'+'))
        };
        word(&self.version) && self.commit.as_deref().is_none_or(word)
    }
}

/// The version, then the start of the commit: `0.5.2-dev.41 (1f9fb0daac)`.
impl std::fmt::Display for Build {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.version)?;
        match &self.commit {
            Some(commit) => write!(f, " ({})", commit.get(..10).unwrap_or(commit)),
            None => Ok(()),
        }
    }
}

/// The build the other end said, or none where what it said is no build this version reads: it
/// is said for people and for choosing a host, and never a reason to refuse a link.
fn build_said<'de, D: serde::Deserializer<'de>>(said: D) -> Result<Option<Build>, D::Error> {
    let said = serde_json::Value::deserialize(said)?;
    Ok(serde_json::from_value::<Build>(said)
        .ok()
        .filter(Build::reads))
}

/// The versions one end speaks: for each major, the highest minor it has; and the build it says
/// it is, where it says one.
#[derive(Debug, Clone)]
pub struct Speaks {
    versions: Vec<Version>,
    build: Option<Build>,
}

impl Speaks {
    /// Highest major first, one entry per major (the highest minor given for it wins).
    pub fn new(versions: impl IntoIterator<Item = Version>) -> Self {
        let mut all: Vec<Version> = versions.into_iter().collect();
        all.sort_by(|a, b| b.major.cmp(&a.major).then(b.minor.cmp(&a.minor)));
        all.dedup_by_key(|v| v.major);
        Speaks {
            versions: all,
            build: None,
        }
    }

    /// These versions, said by `build`.
    pub fn of_build(self, build: Build) -> Self {
        Speaks {
            build: Some(build),
            ..self
        }
    }

    /// The majors, highest first.
    pub fn majors(&self) -> Vec<u16> {
        self.versions.iter().map(|v| v.major).collect()
    }

    fn minor_of(&self, major: u16) -> Option<u16> {
        self.versions
            .iter()
            .find(|v| v.major == major)
            .map(|v| v.minor)
    }
}

/// Why no version was agreed. Every one of them ends the stream.
#[derive(Debug, thiserror::Error)]
pub enum Refused {
    /// This end shares no major with the peer.
    #[error("no major version in common: this end speaks {ours:?}, the other end {theirs:?}")]
    NoSharedMajor { ours: Vec<u16>, theirs: Vec<u16> },
    /// The host refused this client, and said what it speaks.
    #[error("the host speaks major versions {speaks:?} and none of this client's")]
    ByPeer { speaks: Vec<u16> },
    /// The host accepted a major this client never offered.
    #[error("the host answered with major version {major}, which this client never offered")]
    NotOffered { major: u16 },
    /// The stream does not open with [`MAGIC`].
    #[error("the other end is not speaking purlis's session protocol")]
    NotThisProtocol,
    /// A hello or an answer longer than [`MOST_HELLO_BYTES`].
    #[error("a negotiation message longer than {most} bytes")]
    TooLong { most: usize },
    /// A message that is not the shape this version reads.
    #[error("a negotiation message that cannot be read: {0}")]
    Malformed(String),
    /// The host refused this client's credential, and said why ([`crate::auth`]).
    #[error("the host did not admit this client: {0}")]
    NotAdmitted(String),
    /// The host admitted this client without proving it holds the scope's credential, so it
    /// is not the host that minted it ([`crate::auth`]).
    #[error(
        "the other end admitted this client without proving it is the host that minted its credential"
    )]
    HostUnproven,
    /// The client's peer runs inside a chat, or could not be shown not to, and no scope on
    /// `charterd.sock` is ever a chat's (FD-27, V16a; [`crate::local`]). Said to the client
    /// whatever its proof was.
    #[error("{0}")]
    InsideAChat(String),
    /// The client presented no credential that admits it as a scope ([`crate::auth`]).
    #[error("the client presented no credential that admits it")]
    Unauthenticated,
    /// The other end did not finish its half of the handshake within [`HANDSHAKE_TIMEOUT`].
    #[error("the other end did not finish the handshake within {HANDSHAKE_TIMEOUT:?}")]
    TimedOut,
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

#[derive(Serialize, Deserialize)]
struct Hello {
    versions: Vec<Version>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "build_said"
    )]
    build: Option<Build>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Answer {
    Accept(Accepted),
    Refuse { speaks: Vec<u16> },
}

/// The version agreed on, as a [`Version`] is written, and the host's build beside it: a client
/// from before the build reads the version alone.
#[derive(Serialize, Deserialize)]
struct Accepted {
    major: u16,
    minor: u16,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "build_said"
    )]
    build: Option<Build>,
}

/// What one end knows of the other once a version is agreed.
#[derive(Debug, Clone)]
pub(crate) struct Agreed {
    pub(crate) version: Version,
    /// The versions the client's hello offered, as it offered them.
    pub(crate) offered: Vec<Version>,
    /// The build the other end said it is.
    pub(crate) theirs: Option<Build>,
}

/// The client's side: offer what `speaks` names, and return the version the host agreed to,
/// with the stream to go on with. A host that has not answered within [`HANDSHAKE_TIMEOUT`] is
/// refused.
pub async fn offer<S: AsyncRead + AsyncWrite>(
    io: S,
    speaks: &Speaks,
) -> Result<(Version, Negotiated<S>), Refused> {
    let (agreed, io) = within_the_deadline(offer_unbounded(io, speaks)).await?;
    Ok((agreed.version, io))
}

/// [`offer`] with no deadline of its own, for a caller that holds one over the whole handshake
/// ([`crate::link::connect`]).
pub(crate) async fn offer_unbounded<S: AsyncRead + AsyncWrite>(
    io: S,
    speaks: &Speaks,
) -> Result<(Agreed, Negotiated<S>), Refused> {
    offer_opening_with(io, speaks, MAGIC).await
}

/// [`offer_unbounded`] for another protocol that negotiates the same way and opens each message
/// with its own `magic`: the link between hosts (`crate::hostlink`).
pub(crate) async fn offer_opening_with<S: AsyncRead + AsyncWrite>(
    io: S,
    speaks: &Speaks,
    magic: &[u8; 8],
) -> Result<(Agreed, Negotiated<S>), Refused> {
    let (mut reads, mut writes) = split(io);
    let (agreed, left) = offer_now(&mut reads, &mut writes, speaks, magic).await?;
    Ok((agreed, join(Cursor::new(left).chain(reads), writes)))
}

/// The host's side: read a client's hello, and agree to the highest major both speak or
/// refuse it, returning the stream to go on with. A client that has not sent its whole hello
/// within [`HANDSHAKE_TIMEOUT`] is refused.
pub async fn answer<S: AsyncRead + AsyncWrite>(
    io: S,
    speaks: &Speaks,
) -> Result<(Version, Negotiated<S>), Refused> {
    let (agreed, io) = within_the_deadline(answer_unbounded(io, speaks)).await?;
    Ok((agreed.version, io))
}

/// [`answer`], for another protocol that opens as this one does, behind a `magic` of its own: a
/// phone's link, whose peer speaks the client protocol (ADR 0135 §1, #9758). A stream that opens
/// with any other magic, this protocol's included, is refused before a byte of it is parsed.
pub async fn answer_to<S: AsyncRead + AsyncWrite>(
    io: S,
    speaks: &Speaks,
    magic: &[u8; 8],
) -> Result<(Version, Negotiated<S>), Refused> {
    let (agreed, io) = within_the_deadline(answer_opening_with(io, speaks, magic)).await?;
    Ok((agreed.version, io))
}

/// [`offer`], as [`answer_to`] answers it.
pub async fn offer_to<S: AsyncRead + AsyncWrite>(
    io: S,
    speaks: &Speaks,
    magic: &[u8; 8],
) -> Result<(Version, Negotiated<S>), Refused> {
    let (agreed, io) = within_the_deadline(offer_opening_with(io, speaks, magic)).await?;
    Ok((agreed.version, io))
}

/// [`answer`] with no deadline of its own, for a caller that holds one over the whole
/// handshake ([`crate::link::serve`]).
pub(crate) async fn answer_unbounded<S: AsyncRead + AsyncWrite>(
    io: S,
    speaks: &Speaks,
) -> Result<(Agreed, Negotiated<S>), Refused> {
    answer_opening_with(io, speaks, MAGIC).await
}

/// [`answer_unbounded`] for another protocol that negotiates the same way and opens each
/// message with its own `magic` ([`offer_opening_with`]).
pub(crate) async fn answer_opening_with<S: AsyncRead + AsyncWrite>(
    io: S,
    speaks: &Speaks,
    magic: &[u8; 8],
) -> Result<(Agreed, Negotiated<S>), Refused> {
    let (mut reads, mut writes) = split(io);
    let (agreed, left) = answer_now(&mut reads, &mut writes, speaks, magic).await?;
    Ok((agreed, join(Cursor::new(left).chain(reads), writes)))
}

pub(crate) async fn within_the_deadline<T>(
    handshake: impl Future<Output = Result<T, Refused>>,
) -> Result<T, Refused> {
    tokio::time::timeout(HANDSHAKE_TIMEOUT, handshake)
        .await
        .unwrap_or(Err(Refused::TimedOut))
}

async fn offer_now<S: AsyncRead + AsyncWrite>(
    reads: &mut ReadHalf<S>,
    writes: &mut WriteHalf<S>,
    speaks: &Speaks,
    magic: &[u8; 8],
) -> Result<(Agreed, BytesMut), Refused> {
    send_opening_with(
        writes,
        &Hello {
            versions: speaks.versions.clone(),
            build: speaks.build.clone(),
        },
        magic,
    )
    .await?;
    let (answer, left) = receive_opening_with::<_, Answer>(reads, magic).await?;
    match answer {
        Answer::Accept(Accepted {
            major,
            minor,
            build,
        }) => match speaks.minor_of(major) {
            Some(ours) if minor <= ours => Ok((
                Agreed {
                    version: Version { major, minor },
                    offered: speaks.versions.clone(),
                    theirs: build,
                },
                left,
            )),
            Some(_) => Err(Refused::Malformed(format!(
                "the host agreed to minor {minor} of major {major}, past this client's"
            ))),
            None => Err(Refused::NotOffered { major }),
        },
        Answer::Refuse { speaks } => Err(Refused::ByPeer { speaks }),
    }
}

async fn answer_now<S: AsyncRead + AsyncWrite>(
    reads: &mut ReadHalf<S>,
    writes: &mut WriteHalf<S>,
    speaks: &Speaks,
    magic: &[u8; 8],
) -> Result<(Agreed, BytesMut), Refused> {
    let (hello, left): (Hello, _) = receive_opening_with(reads, magic).await?;
    let offered = hello.versions;
    let theirs = Speaks::new(offered.clone());
    let agreed = speaks.versions.iter().find_map(|ours| {
        theirs.minor_of(ours.major).map(|minor| Version {
            major: ours.major,
            minor: minor.min(ours.minor),
        })
    });
    match agreed {
        Some(version) => {
            let accepted = Accepted {
                major: version.major,
                minor: version.minor,
                build: speaks.build.clone(),
            };
            send_opening_with(writes, &Answer::Accept(accepted), magic).await?;
            Ok((
                Agreed {
                    version,
                    offered,
                    theirs: hello.build,
                },
                left,
            ))
        }
        None => {
            send_opening_with(
                writes,
                &Answer::Refuse {
                    speaks: speaks.majors(),
                },
                magic,
            )
            .await?;
            Err(Refused::NoSharedMajor {
                ours: speaks.majors(),
                theirs: theirs.majors(),
            })
        }
    }
}

/// The codec both messages are framed with.
fn codec() -> LengthDelimitedCodec {
    LengthDelimitedCodec::builder()
        .length_field_type::<u16>()
        .max_frame_length(MOST_HELLO_BYTES)
        .new_codec()
}

pub(crate) async fn send<W: AsyncWrite + Unpin, T: Serialize>(
    io: &mut W,
    message: &T,
) -> Result<(), Refused> {
    send_opening_with(io, message, MAGIC).await
}

async fn send_opening_with<W: AsyncWrite + Unpin, T: Serialize>(
    io: &mut W,
    message: &T,
    magic: &[u8; 8],
) -> Result<(), Refused> {
    let body = serde_json::to_vec(message).map_err(|e| Refused::Malformed(e.to_string()))?;
    if body.len() > MOST_HELLO_BYTES {
        return Err(Refused::TooLong {
            most: MOST_HELLO_BYTES,
        });
    }
    io.write_all(magic).await?;
    FramedWrite::new(&mut *io, codec())
        .send(Bytes::from(body))
        .await?;
    Ok(())
}

/// Read one message, returning it and whatever was read past it.
pub(crate) async fn receive<R: AsyncRead + Unpin, T: for<'de> Deserialize<'de>>(
    io: &mut R,
) -> Result<(T, BytesMut), Refused> {
    receive_opening_with(io, MAGIC).await
}

async fn receive_opening_with<R: AsyncRead + Unpin, T: for<'de> Deserialize<'de>>(
    io: &mut R,
    magic: &[u8; 8],
) -> Result<(T, BytesMut), Refused> {
    let mut opening = [0u8; 8];
    match io.read_exact(&mut opening).await {
        Ok(_) if &opening == magic => {}
        Ok(_) => return Err(Refused::NotThisProtocol),
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
            return Err(Refused::NotThisProtocol);
        }
        Err(e) => return Err(e.into()),
    }
    let mut frames = FramedRead::new(&mut *io, codec());
    let body = match frames.next().await {
        Some(Ok(body)) => body,
        Some(Err(e))
            if e.get_ref()
                .is_some_and(|inner| inner.is::<LengthDelimitedCodecError>()) =>
        {
            return Err(Refused::TooLong {
                most: MOST_HELLO_BYTES,
            });
        }
        Some(Err(e)) => return Err(e.into()),
        None => return Err(Refused::NotThisProtocol),
    };
    let left = frames.read_buffer_mut().split();
    let message = serde_json::from_slice(&body).map_err(|e| Refused::Malformed(e.to_string()))?;
    Ok((message, left))
}
