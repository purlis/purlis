// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A forge request, the answer to it, and the [`Transport`] that carries one to the other
//! (ADR 0070 §3 and §5).
//!
//! A backend ([`super::github`], [`super::gitlab`]) builds each request **once**, as a
//! [`Call`]: a REST path or a GraphQL document, a method, and its fields. A transport sends it.
//! Two exist today:
//!
//! - [`super::cli::Cli`], the fallback transport: the forge's own CLI, `gh api` or
//!   `glab api`, with that CLI's own login. It is the only one a request takes until FW-2a/b
//!   build the native HTTP transport and FW-1 gives charter a sign-in of its own.
//! - [`super::recorded::Recorded`], which answers from recorded exchanges and fails a request
//!   nobody recorded. The contract suite runs every backend operation through it.
//!
//! # Why the answer is shaped like a CLI's
//!
//! [`Reply`] is an exit code, stdout and stderr, because every caller's error text is pinned by
//! the recorded Python behaviour (ADR 0046) and is built from those three. The native transport
//! fills it from the HTTP status and body, and spells a refusal as the CLI does,
//! `HTTP <status>`, so a backend reads both the same way. When FW-2a/b move a recorded contract
//! to a status-based answer, they move it on purpose, as ADR 0046 requires.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::{Failure, Forge, ForgeError, Kind};

/// An HTTP method other than `GET`, which is what a [`Call`] with no method sends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Method {
    Post,
    Put,
    Patch,
    Delete,
}

impl Method {
    pub fn word(self) -> &'static str {
        match self {
            Method::Post => "POST",
            Method::Put => "PUT",
            Method::Patch => "PATCH",
            Method::Delete => "DELETE",
        }
    }
}

/// One field of a request's body, or one GraphQL variable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Field {
    /// Sent as a literal string. Every value that is not charter's own: a branch, a title, a
    /// body. The CLI transport sends it with `-f`, which never reads a leading `@` as a file
    /// (charter #323).
    Text(String, String),
    /// Typed, so `true` is a boolean and `12` a number. Only for values charter writes itself.
    /// The CLI transport sends it with `-F`.
    Typed(String, String),
    /// A file: its field name, its file name and its bytes in standard base64. A call with one
    /// is sent as `multipart/form-data` (GitLab's uploads, #2026). Only the native transport
    /// sends it: the CLI's `-F name=@path` would read a path from disk, so the CLI transport
    /// refuses a call with a file rather than write one.
    File(String, String, String),
}

impl Field {
    pub fn text(name: &str, value: &str) -> Field {
        Field::Text(name.to_string(), value.to_string())
    }

    pub fn typed(name: &str, value: &str) -> Field {
        Field::Typed(name.to_string(), value.to_string())
    }

    /// A file field named `name`, sent as `file_name` with `bytes`.
    pub fn file(name: &str, file_name: &str, bytes: &[u8]) -> Field {
        use base64::Engine as _;
        Field::File(
            name.to_string(),
            file_name.to_string(),
            base64::engine::general_purpose::STANDARD.encode(bytes),
        )
    }
}

/// Where a request goes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Endpoint {
    /// A REST path relative to the API root, query included: `GET` unless `method` says
    /// otherwise.
    Rest {
        method: Option<Method>,
        path: String,
    },
    /// GitHub's GraphQL endpoint. The document is the first field, named `query`.
    Graphql,
}

/// One request, built once by a backend and sent by whichever transport the account uses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Call {
    pub endpoint: Endpoint,
    #[serde(default)]
    pub fields: Vec<Field>,
    /// How long the transport waits. Not part of what a recording matches.
    #[serde(skip, default = "list_timeout")]
    pub timeout: Duration,
    /// How the native transport's ETag store treats it, a `GET` alone ([`Conditional`]). Not
    /// part of what a recording matches.
    #[serde(skip, default)]
    pub conditional: Conditional,
    /// **A GraphQL mutation, as the backend that built it marked it** ([`Call::mutation`]; ADR
    /// 0070: the backend says read or write, and nothing guesses it from the document). A REST
    /// call writes by its method. Not part of what a recording matches.
    #[serde(skip, default)]
    pub mutation: bool,
}

/// **How a `GET` uses the native transport's ETag store** (ADR 0070 §3; design §4.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Conditional {
    /// Send the stored ETag as `If-None-Match`. A read that must see the page whatever was
    /// stored, as a merge watch's first in its life, sends none.
    pub ask: bool,
    /// Keep the body beside the ETag, so a `304` hands it back. A read that tells a `304` by
    /// its status alone, as the closed list does, keeps the tag only: a changed page of it can
    /// be megabytes.
    pub keep_body: bool,
    /// Whether the store may keep anything of the answer. `false` for an answer that holds
    /// secrets ([`Call::never_kept`]): neither its body nor its tag is stored, and no stored tag
    /// is asked, so no file of the store ever holds such an answer.
    pub kept: bool,
    /// **Whether its caller marked the answer keepable** ([`Call::keepable`], #9685). On GitLab
    /// the store keeps only what is so marked: [`super::backend::Asker::send`] sends every other
    /// GitLab `GET` [`Call::never_kept`], so a new endpoint is never kept by default. GitHub's
    /// reads do not read it.
    pub keepable: bool,
}

impl Default for Conditional {
    fn default() -> Self {
        Self {
            ask: true,
            keep_body: true,
            kept: true,
            keepable: false,
        }
    }
}

/// The timeout a deserialized `Call` (a recording) is given: the strict budget. A recording
/// never sends, so it is never waited on.
fn list_timeout() -> Duration {
    super::LIST_TIMEOUT
}

impl Call {
    /// A `GET` of `path`.
    pub fn get(path: impl Into<String>, timeout: Duration) -> Call {
        Call {
            endpoint: Endpoint::Rest {
                method: None,
                path: path.into(),
            },
            fields: Vec::new(),
            timeout,
            conditional: Conditional::default(),
            mutation: false,
        }
    }

    /// A write to `path` with `fields`.
    pub fn write(method: Method, path: impl Into<String>, fields: Vec<Field>) -> Call {
        Call {
            endpoint: Endpoint::Rest {
                method: Some(method),
                path: path.into(),
            },
            fields,
            timeout: super::LIST_TIMEOUT,
            conditional: Conditional::default(),
            mutation: false,
        }
    }

    /// A GraphQL query (a read) with its variables. A mutation is [`Call::mutation`].
    pub fn graphql(query: &str, variables: Vec<Field>, timeout: Duration) -> Call {
        let mut fields = vec![Field::text("query", query)];
        fields.extend(variables);
        Call {
            endpoint: Endpoint::Graphql,
            fields,
            timeout,
            conditional: Conditional::default(),
            mutation: false,
        }
    }

    /// A GraphQL mutation with its variables: a write, marked so where it is built, which the
    /// forge-write log lists ([`super::writelog`]).
    pub fn mutation(document: &str, variables: Vec<Field>, timeout: Duration) -> Call {
        Call {
            mutation: true,
            ..Call::graphql(document, variables, timeout)
        }
    }

    /// The same call, its ETag kept without the body ([`Conditional::keep_body`]).
    pub fn tag_only(mut self) -> Call {
        self.conditional.keep_body = false;
        self
    }

    /// The same call, sent with no `If-None-Match` ([`Conditional::ask`]).
    pub fn unconditional(mut self) -> Call {
        self.conditional.ask = false;
        self
    }

    /// **The same call, marked keepable** ([`Conditional::keepable`], #9685): its answer holds
    /// no secret, and the ETag store may keep it. GitLab's store keeps nothing unmarked. A
    /// call also built [`Call::never_kept`] is still never kept.
    pub fn keepable(mut self) -> Call {
        self.conditional.keepable = true;
        self
    }

    /// **The same call, its answer never stored** ([`Conditional::kept`]): for an answer that
    /// holds secrets, as a CI/CD variables list holds each value and a GitLab project record may
    /// hold its runners' registration token (#7214). Nothing of it reaches the ETag store, which
    /// sits on disk in the machine tier, and it is asked with no `If-None-Match`.
    pub fn never_kept(mut self) -> Call {
        self.conditional = Conditional {
            ask: false,
            keep_body: false,
            kept: false,
            keepable: false,
        };
        self
    }

    /// The REST path, or `graphql`: what an error message names.
    pub fn path(&self) -> &str {
        match &self.endpoint {
            Endpoint::Rest { path, .. } => path,
            Endpoint::Graphql => "graphql",
        }
    }
}

/// What a transport got back: an exit code, the answer, and the refusal's own words, and, from
/// the native transport, the HTTP status and headers.
///
/// The CLI transport fills only the first three: `gh api` without `--include` prints no status
/// or headers, and its argv is pinned (ADR 0046). The native transport fills all five, so a
/// refusal's kind ([`super::Failure`]), the `Link` header and the ETag are read from it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reply {
    pub code: i32,
    #[serde(default)]
    pub out: String,
    #[serde(default)]
    pub err: String,
    /// The HTTP status, when the transport saw one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<u16>,
    /// The response headers the backend reads (`etag`, `link`, `x-ratelimit-*`), lower-case,
    /// when the transport saw them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub headers: Vec<(String, String)>,
}

impl Reply {
    /// An answer with no status or headers: what the CLI transport gets back.
    pub fn of(code: i32, out: String, err: String) -> Reply {
        Reply {
            code,
            out,
            err,
            status: None,
            headers: Vec::new(),
        }
    }

    /// The value of header `name` (lower-case), when the transport saw it.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }

    /// What kind of failure a refusal is: from its HTTP status when the transport saw one,
    /// and [`Failure::Unrecognised`] when it did not (the CLI's sentence is not parsed for it).
    pub fn failure(&self) -> Failure {
        // GitHub spells its rate limit `x-ratelimit-*`, GitLab `ratelimit-*`.
        let limit = |name: &str| {
            self.header(&format!("x-ratelimit-{name}"))
                .or_else(|| self.header(&format!("ratelimit-{name}")))
        };
        let spent = limit("remaining") == Some("0") || self.header("retry-after").is_some();
        match self.status {
            Some(401) => Failure::Auth,
            Some(403 | 429) if spent => Failure::RateLimited {
                reset: limit("reset").and_then(|r| r.parse().ok()),
            },
            Some(403) => Failure::Forbidden,
            Some(404) => Failure::NotFound,
            Some(409 | 422) => Failure::Conflict,
            _ => Failure::Unrecognised,
        }
    }

    /// **Whether this refusal may pass by itself** (#9491): the rate limit, a timeout the forge
    /// said (408, 429), or a failure on the forge's own side (a 5xx). Through `gh` or `glab`,
    /// which keep no status in the reply, the status is the one the CLI said the forge answered
    /// a failed call with (#10062): a 502 is the same failure over either transport.
    pub fn passing(&self) -> bool {
        matches!(self.refused_with(), Some(408 | 429 | 500..=599))
            || matches!(self.failure(), Failure::RateLimited { .. })
    }

    /// The HTTP status of a refusal: the one the transport saw, else, through `gh` or `glab`,
    /// the one the CLI said last on its line ([`super::cli::status_said`]), never a status its
    /// message quotes.
    pub(super) fn refused_with(&self) -> Option<u16> {
        self.status.or_else(|| {
            (!self.ok())
                .then(|| super::cli::status_said(&self.err))
                .flatten()
        })
    }

    /// **The status the forge itself refused with** (#10346), for a reader that takes a refusal
    /// as an answer ("not there", "not queued") rather than a failure: [`Self::refused_with`],
    /// less the bare `glab: HTTP 404`. The CLI says that of an answer that names no message, a
    /// proxy's page, so it is a failure ([`super::cli::status_said_after_words`]).
    pub(super) fn refused_in_words(&self) -> Option<u16> {
        self.status.or_else(|| {
            (!self.ok())
                .then(|| super::cli::status_said_after_words(&self.err))
                .flatten()
        })
    }

    /// Whether the forge answered the request, rather than refusing it.
    pub fn ok(&self) -> bool {
        self.code == 0
    }

    /// A failed call's own words: stderr, else stdout, else the exit. Python's `detail`.
    pub fn said(&self, kind: Kind) -> String {
        let said = if !self.err.trim().is_empty() {
            self.err.trim()
        } else {
            self.out.trim()
        };
        if said.is_empty() {
            format!("{} exited {}", kind.cli(), self.code)
        } else {
            said.to_string()
        }
    }

    /// Both streams, for a check that looks for the forge's status in either.
    pub fn both(&self) -> String {
        format!("{} {}", self.out, self.err)
    }
}

/// How a request failed to get any answer at all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoAnswer {
    /// The deadline passed. Carries Python's `ProcTimeout` sentence.
    Timeout(String),
    /// No answer came: the CLI started but could not be waited for, nothing recorded this
    /// request, or, over HTTPS, the request failed before any status came back (a timeout, a
    /// reset, a DNS or TLS error).
    Missing(String),
    /// Nothing was sent: the request failed before it reached the network (its token could not
    /// be read, it could not be built, or the CLI is missing or could not be started). It says
    /// nothing of the forge's host.
    Unsent(String),
    /// The caller may not ask at all: [`super::route`] refused it any forge credential.
    Refused(String),
    /// A background request the account's budget held back (FW-4): its hour is spent until
    /// `reset`, seconds since the epoch ([`super::budget`]).
    HeldBack { said: String, reset: Option<u64> },
}

impl NoAnswer {
    /// The error a call that got no answer fails with: [`Failure::Forbidden`] for a caller
    /// refused any credential, [`Failure::RateLimited`] for a request the budget held back,
    /// [`Failure::Transport`] otherwise, in `said`'s words.
    pub fn error(&self, said: String) -> ForgeError {
        match self {
            NoAnswer::Refused(_) => ForgeError::of(Failure::Forbidden, said),
            NoAnswer::HeldBack { reset, .. } => {
                ForgeError::of(Failure::RateLimited { reset: *reset }, said)
            }
            NoAnswer::Timeout(_) | NoAnswer::Missing(_) | NoAnswer::Unsent(_) => {
                ForgeError::transport(said)
            }
        }
    }

    /// The words this carries.
    pub fn said(&self) -> &str {
        match self {
            NoAnswer::Timeout(why)
            | NoAnswer::Missing(why)
            | NoAnswer::Unsent(why)
            | NoAnswer::Refused(why)
            | NoAnswer::HeldBack { said: why, .. } => why,
        }
    }
}

/// What carries a [`Call`] to a forge and brings back its [`Reply`] (ADR 0070 §3).
///
/// Chosen once, when a backend is built for an account, and never switched after a request has
/// failed (ADR 0070 §5): a retry under a different transport could be a different identity.
pub trait Transport: Send + Sync {
    /// Send one request to `forge`.
    fn send(&self, forge: &Forge, call: &Call) -> Result<Reply, NoAnswer>;

    /// Refuse unless this transport can speak to `forge` as someone: for the CLI transport,
    /// that the CLI is installed and logged in for the host.
    fn check_auth(&self, forge: &Forge) -> Result<(), ForgeError>;
}
