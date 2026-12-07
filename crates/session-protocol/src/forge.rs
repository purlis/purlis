// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A runner's chat forwards its forge calls over the link** (1.106, #8734, ADR 0128 D9 as
//! amended 2026-12-03): each connection the chat makes to its forge route on the runner is
//! carried to the desktop on a stream of the link of its own, which the runner opens, as it
//! opens a code stream ([`crate::code`]).
//!
//! **What opens it:** [`FORGE`], then the door the chat's connection came in by ([`Door`]), then
//! the run it is of: its length in one byte, then its bytes, plain letters, digits, `-` and `_`,
//! at most [`Header::MOST_RUN_BYTES`]. After that the stream carries the connection's bytes both
//! ways, untouched, until either end shuts it. A relaying host joins it to a stream on the
//! window's own link under the same header, byte for byte, and to no other client's.
//!
//! **The stream says nothing of who sent it.** No device, key, chat, project or repo is in it:
//! the window knows the runner by the link the stream came over, and serves the run only
//! through the route it made for that run, for that runner. Which run that is, and whether to
//! serve it, is the window's; this module says only how the bytes are told apart.

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncReadExt};

use crate::link::LinkError;

/// What opens a forge stream (1.106). A view's opens with [`crate::view::VIEW`], a code
/// stream's with [`crate::code::CODE`].
pub const FORGE: u8 = 0x03;

/// **What a runner tells a chat's forge connection its link could not carry** (#8734), whichever
/// door it came in by.
pub const NOT_CARRIED: &str = "purlis could not reach the desktop that started this chat's run.";

/// [`NOT_CARRIED`], as the `502` answer a runner's host gives a connection whose stream did not
/// open: both doors start with an HTTP request, so the chat's program reads why rather than an
/// end with no answer.
pub fn not_carried_answer() -> String {
    let body = format!("{{\"message\":\"{NOT_CARRIED}\"}}");
    format!(
        "HTTP/1.1 502 Bad Gateway\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
         Connection: close\r\n\r\n{body}",
        body.len()
    )
}

/// The door of the chat's forge route a connection came in by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Door {
    /// `gh`'s unix socket: plain HTTP, the forge named by `Host`.
    Plain,
    /// The `CONNECT` door git and `glab` reach through the chat's egress proxy.
    Connect,
}

impl Door {
    fn byte(self) -> u8 {
        match self {
            Door::Plain => 0,
            Door::Connect => 1,
        }
    }

    fn of(byte: u8) -> Option<Self> {
        match byte {
            0 => Some(Door::Plain),
            1 => Some(Door::Connect),
            _ => None,
        }
    }
}

/// What a forge stream opens with, after [`FORGE`]: its door and its run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header {
    door: Door,
    run: String,
}

impl Header {
    /// The longest run a header names: a run id is far shorter.
    pub const MOST_RUN_BYTES: usize = 64;

    /// The header for a connection of `run` that came in by `door`, or `None` where `run` is
    /// not one a header can name: empty, longer than [`Self::MOST_RUN_BYTES`], or with a byte
    /// that is not a letter, a digit, `-` or `_`.
    #[must_use]
    pub fn new(door: Door, run: &str) -> Option<Self> {
        is_a_run(run.as_bytes()).then(|| Self {
            door,
            run: run.to_owned(),
        })
    }

    /// The door the chat's connection came in by.
    #[must_use]
    pub fn door(&self) -> Door {
        self.door
    }

    /// The run the connection is of: the window's own id for it, never a chat's.
    #[must_use]
    pub fn run(&self) -> &str {
        &self.run
    }

    /// The header as it is written, [`FORGE`] first.
    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(3 + self.run.len());
        bytes.push(FORGE);
        bytes.push(self.door.byte());
        // `new` holds a run to MOST_RUN_BYTES, which fits a byte.
        bytes.push(u8::try_from(self.run.len()).unwrap_or(u8::MAX));
        bytes.extend_from_slice(self.run.as_bytes());
        bytes
    }

    /// The rest of a forge stream's header, once its first byte, [`FORGE`], has been read. A
    /// door or a run that is not one is refused, and nothing past it is read.
    pub async fn read_after_kind<R: AsyncRead + Unpin>(input: &mut R) -> Result<Header, LinkError> {
        let door = Door::of(input.read_u8().await?).ok_or_else(|| not_a_header("door"))?;
        let length = usize::from(input.read_u8().await?);
        if length == 0 || length > Self::MOST_RUN_BYTES {
            return Err(not_a_header("run"));
        }
        let mut run = vec![0u8; length];
        input.read_exact(&mut run).await?;
        if !is_a_run(&run) {
            return Err(not_a_header("run"));
        }
        let run = String::from_utf8(run).map_err(|_| not_a_header("run"))?;
        Ok(Header { door, run })
    }
}

/// **What opens a forge stream of a chat's run, by `door`, toward the window that started it**
/// (1.107, #8734): a local stream whose other end the host joins to a new forge stream on the link
/// the chat's start came on, under the run's [`Header`]. Its bytes are the stream's, both ways;
/// it ends where the link stream does, and one the host could not open ends at once. The runner's
/// doors for the chat are made with it, and hold no link of their own.
#[cfg(unix)]
pub type Opens =
    std::sync::Arc<dyn Fn(Door) -> std::io::Result<std::os::unix::net::UnixStream> + Send + Sync>;

/// **What a window gives a chat it starts on a runner, for that chat's forge route on the
/// desktop** (1.107, #8734; [`crate::session::StartProgram::forge`]). The route is the desktop's:
/// its sentinel is worth nothing but through that route's proxy, its certificate authority is the
/// one the route's doors present, and the runner serves its chat's forge connections by carrying
/// each to the window on a forge stream of the run ([`Header`]). **No credential of the person's
/// is in it.** The runner makes its own doors for it, and its chat is wired to them as a desktop
/// chat is wired to the desktop's.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Forwarded {
    /// The sentinel the chat's forge programs send as their token: the route's proxy swaps it for
    /// the credential, on the desktop.
    pub sentinel: String,
    /// The route's certificate authority, PEM: what the chat's forge programs trust.
    pub ca: String,
    /// The forge hosts the route serves: what the runner's egress proxy hands to its door.
    pub hosts: Vec<String>,
    /// The repos recorded for the run: what the chat's git asks the route's helper for.
    pub repos: Vec<Repo>,
}

// Written by hand so the sentinel is in no Debug line.
impl std::fmt::Debug for Forwarded {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Forwarded")
            .field("sentinel", &"..")
            .field("hosts", &self.hosts)
            .field("repos", &self.repos)
            .finish_non_exhaustive()
    }
}

/// A repo recorded for a run: its forge's host, its owner there (a GitLab group may hold `/`),
/// its name, and which forge it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Repo {
    pub host: String,
    pub owner: String,
    pub name: String,
    pub kind: RepoKind,
}

/// Which forge a recorded repo is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RepoKind {
    GitHub,
    GitLab,
}

fn is_a_run(run: &[u8]) -> bool {
    !run.is_empty()
        && run.len() <= Header::MOST_RUN_BYTES
        && run
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || *b == b'-' || *b == b'_')
}

fn not_a_header(what: &str) -> LinkError {
    LinkError::Io(std::io::Error::new(
        std::io::ErrorKind::InvalidData,
        format!("a forge stream's {what} is not one"),
    ))
}
