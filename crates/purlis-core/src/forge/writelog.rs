// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The forge-write log** (#741, ruling P3): a local, append-only record of each forge write a
//! chat or the window makes.
//!
//! It is what #741's "audit chain" box is met by for 1.0: the audit chain (AU-3, #691) reads this
//! log whole when it is built, and applies AU-18's pseudonyms then, at its own write. This is not
//! the audit store.
//!
//! # Where a line comes from
//!
//! Three seams, and no call site of its own:
//!
//! - **The forge seam**: every backend call passes [`super::backend`]'s one sender with its
//!   [`Caller`], whichever transport carries it (the native one, whose network-log line is
//!   written in `forge/http.rs`, the `gh`/`glab` fallback, or a recording). A write is listed
//!   there with who asked and what the forge said.
//! - **The window's own forge calls that are no backend's** pass [`send_listed`]: a held act's
//!   tag, release, CI-file push through the API and fork (`forge::held`, listed as `window` with
//!   the asking chat's id), and signing setup's key added or removed and its test commit
//!   (`forge::signingkeys`, `signingsetup`).
//! - **The forge route**: what a chat sends through its proxy is the proxy's
//!   [`super::proxy::AuditRecord`], and each one that could write is listed here as it is
//!   recorded, refused or let through, with the chat's id. A chat's refused requests are
//!   listed one by one up to [`super::proxy::AuditLog::REFUSED_LISTED`]; past that they are
//!   counted, and one line says how many more were refused, at most once an hour and as the
//!   chat ends (#9411), so a chat cannot grow the file without limit by sending what is refused.
//!   No timer writes that line: the chat's first refusal after the hour does, or its end, so a
//!   burst followed by silence is counted only as the chat ends, and a crash before then loses
//!   the count.
//!
//! A write is a REST call with a method, or a GraphQL mutation as its backend marked it
//! ([`Call::mutation`]; ADR 0070): the log never reads a document to tell.
//!
//! # What is not listed
//!
//! - **purlis's own git pushes** (and clones and fetches): git's, not the forge API's. The
//!   network log lists them (`netlog`, a `git` line).
//! - **Token and sign-in calls**: an installation token minted or revoked (`forge::apptoken`,
//!   `forge::agentidentity`), a device or OAuth sign-in, a token's refresh or revoke. They make
//!   or end purlis's own credentials and change nothing in a repo or an account's content; the
//!   network log lists them.
//! - **The public-repo refusal covers comments and starts only**: a comment a trigger makes, and
//!   a start of work on an item a trigger asks for ([`crate::work::start::begin`]), both through
//!   [`super::backend`]'s one check. A crash report and a plane-save request are neither, and are
//!   exempt.
//!
//! # What a line holds, and what it never holds
//!
//! When (UTC, to the second), who (the surface, and the chat's id for a chat), the forge's host,
//! the repo when the request names one, the method and the operation (a path template as the
//! network log writes it, a GraphQL mutation's name, or the route's class), and the outcome.
//! **Never** a body, a header, a token, a query string, the forge's own words for a refusal, or
//! the account a call was made as.
//!
//! # Where it lives
//!
//! `<config>/purlis/forge-writes.jsonl` in the machine store, one JSON object per line. Machine,
//! device-bound (ADR 0069; `docs/plane-format.md`). Append-only and never trimmed: nothing here
//! removes a line. Every write the forge took or was let through is listed; only the refused
//! route lines past a chat's cap are counted instead of listed. A last line torn by a crash is left as it is and the next line starts on a
//! line of its own, so one torn write costs that one line. A sandboxed chat neither reads nor
//! writes it (the human-powers class).
//!
//! **Listing never fails a write.** A line that cannot be written is dropped: the write it
//! describes has already been made, or refused.

use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::backend::{Caller, Principal, Surface};
use super::transport::{Call, Endpoint, NoAnswer, Reply};
use super::{Forge, Kind};

/// The log's file name inside the machine store's folder.
pub const FILE: &str = "forge-writes.jsonl";

/// One listed write.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Written {
    /// UTC, to the second: `2026-12-10T00:58:00Z`.
    pub at: String,
    /// Who asked: `window`, `command`, `mcp`, `trigger`, or `route` for a chat's own request
    /// through its forge route.
    pub by: String,
    /// The chat's id, when a chat asked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat: Option<String>,
    pub host: String,
    /// `owner/name`, or GitLab's namespace path or id, when the request names one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
    pub method: String,
    /// What was asked: the path as a template, `graphql <mutation>`, or the route's class.
    pub operation: String,
    pub outcome: Outcome,
    /// purlis's own words for a refusal, or the HTTP status of a failure. Never the forge's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
}

/// What became of a write.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Outcome {
    /// The forge took it.
    Done,
    /// The forge refused it, or no answer came.
    Failed,
    /// purlis refused it before it was sent.
    Refused,
    /// The forge route let it through to the forge; the route does not read the answer.
    Allowed,
}

/// The log's path under the machine store `config_root`.
pub fn path(config_root: &Path) -> PathBuf {
    crate::machine::dir(config_root).join(FILE)
}

/// Every line kept under `config_root`, oldest first. A line that does not read, as a torn one,
/// is skipped.
pub fn entries(config_root: &Path) -> Vec<Written> {
    std::fs::read_to_string(path(config_root))
        .unwrap_or_default()
        .lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect()
}

/// Append `written` to the log under `config_root`.
pub fn append(config_root: &Path, written: &Written) -> std::io::Result<()> {
    let dir = crate::machine::dir(config_root);
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(&dir)?;
    let mut options = std::fs::OpenOptions::new();
    options.create(true).read(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // A link where the log should be is refused, never written through.
        options
            .mode(0o600)
            .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32);
    }
    let mut opened = options.open(dir.join(FILE))?;
    let mut line = serde_json::to_string(written).map_err(std::io::Error::other)?;
    line.push('\n');
    // A last line torn by a crash gets its end here, so this line is whole on a line of its own.
    let length = opened.metadata()?.len();
    if length > 0 {
        let mut last = [0u8; 1];
        opened.seek(SeekFrom::Start(length - 1))?;
        opened.read_exact(&mut last)?;
        if last[0] != b'\n' {
            line.insert(0, '\n');
        }
    }
    // One write of the whole line, so the app and a terminal's `purlis` never interleave.
    opened.write_all(line.as_bytes())
}

/// Whether `call` writes: a REST call with a method, or a GraphQL mutation as its backend
/// marked it ([`Call::mutation`]).
pub(super) fn writes(call: &Call) -> bool {
    match &call.endpoint {
        Endpoint::Rest { method, .. } => method.is_some(),
        Endpoint::Graphql => call.mutation,
    }
}

/// A mutation's first field, `enqueuePullRequest`, which its line names: read past the
/// document's opening `#` comments and blank lines, its operation's name and its variables.
/// `None` where the document does not read so; the line then says `mutation`.
fn mutation_field(call: &Call) -> Option<String> {
    let document = call.fields.iter().find_map(|field| match field {
        super::transport::Field::Text(name, value) if name == "query" => Some(value.as_str()),
        _ => None,
    })?;
    let mut rest = document.trim_start();
    while let Some(comment) = rest.strip_prefix('#') {
        rest = comment
            .split_once('\n')
            .map_or("", |(_, after)| after)
            .trim_start();
    }
    let rest = rest.strip_prefix("mutation")?.trim_start();
    // The operation's own name, `Enqueue`, then its variables, then the selection.
    let rest = rest
        .trim_start_matches(|c: char| c.is_ascii_alphanumeric() || c == '_')
        .trim_start();
    let rest = match rest.strip_prefix('(') {
        Some(variables) => variables.split_once(')')?.1.trim_start(),
        None => rest,
    };
    let name: String = rest
        .strip_prefix('{')?
        .trim_start()
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    (!name.is_empty()).then_some(name)
}

/// The repo a REST path names: `repos/{owner}/{name}/…` on GitHub, `projects/{id}/…` on GitLab.
fn repo_of(kind: Kind, path: &str) -> Option<String> {
    let path = path.split(['?', '#']).next().unwrap_or_default();
    let mut parts = path.trim_start_matches('/').split('/');
    match (kind, parts.next()?) {
        (Kind::GitHub, "repos") => {
            let owner = parts.next().filter(|s| !s.is_empty())?;
            let name = parts.next().filter(|s| !s.is_empty())?;
            Some(format!("{owner}/{name}"))
        }
        (Kind::GitLab, "projects") => {
            let id = parts.next().filter(|s| !s.is_empty())?;
            Some(
                percent_encoding::percent_decode_str(id)
                    .decode_utf8_lossy()
                    .into_owned(),
            )
        }
        _ => None,
    }
}

/// The `by` of a write the person made in the window.
pub const WINDOW: &str = "window";

fn by_of(caller: &Caller) -> (&'static str, Option<String>) {
    let by = match caller.surface() {
        Surface::Window => WINDOW,
        Surface::Command => "command",
        Surface::Mcp => "mcp",
        Surface::Trigger => "trigger",
    };
    let chat = match caller.principal() {
        Principal::Chat(id) => Some(id.clone()),
        Principal::Human => None,
    };
    (by, chat)
}

fn now() -> String {
    jiff::Timestamp::now()
        .strftime("%Y-%m-%dT%H:%M:%SZ")
        .to_string()
}

/// The line for `call`, a write `caller` asked of `forge`.
fn line_of(
    caller: &Caller,
    forge: &Forge,
    call: &Call,
    outcome: Outcome,
    why: Option<String>,
) -> Written {
    let (by, chat) = by_of(caller);
    line_by(by, chat, forge, call, outcome, why)
}

/// The line for `call`, a write `by` (and chat `chat`) asked of `forge`.
fn line_by(
    by: &str,
    chat: Option<String>,
    forge: &Forge,
    call: &Call,
    outcome: Outcome,
    why: Option<String>,
) -> Written {
    let (method, operation, repo) = match &call.endpoint {
        Endpoint::Rest { method, path } => (
            method.map_or("GET", |m| m.word()).to_string(),
            crate::netlog::template(path),
            repo_of(forge.kind, path),
        ),
        Endpoint::Graphql => (
            "POST".to_string(),
            format!(
                "graphql {}",
                mutation_field(call).unwrap_or_else(|| "mutation".to_string())
            ),
            None,
        ),
    };
    Written {
        at: now(),
        by: by.to_string(),
        chat,
        host: forge.host.to_ascii_lowercase(),
        repo,
        method,
        operation,
        outcome,
        why,
    }
}

/// List what became of `call`, sent for `caller` to `forge`, when it is a write. A read is not
/// listed.
pub(super) fn sent(caller: &Caller, forge: &Forge, call: &Call, answer: &Result<Reply, NoAnswer>) {
    let (by, chat) = by_of(caller);
    sent_by(by, chat, forge, call, answer);
}

/// **Send `call` to `forge` over `transport`, and list it when it writes**, as `by` asked it (and
/// chat `chat`, when a chat's ask it performs): for the window's own forge calls that pass no
/// backend's sender, as a held act's and signing setup's.
pub(crate) fn send_listed(
    transport: &dyn super::transport::Transport,
    forge: &Forge,
    call: &Call,
    by: &str,
    chat: Option<&str>,
) -> Result<Reply, NoAnswer> {
    let answer = transport.send(forge, call);
    sent_by(by, chat.map(str::to_string), forge, call, &answer);
    answer
}

fn sent_by(
    by: &str,
    chat: Option<String>,
    forge: &Forge,
    call: &Call,
    answer: &Result<Reply, NoAnswer>,
) {
    if !writes(call) {
        return;
    }
    let (outcome, why) = match answer {
        Ok(reply) if reply.ok() => (Outcome::Done, None),
        Ok(reply) => (Outcome::Failed, reply.status.map(|s| format!("HTTP {s}"))),
        Err(NoAnswer::Refused(words)) => (Outcome::Refused, Some(words.clone())),
        Err(NoAnswer::HeldBack { .. }) => (
            Outcome::Refused,
            Some("held back: the account's hourly budget is spent".to_string()),
        ),
        Err(NoAnswer::Timeout(_) | NoAnswer::Missing(_) | NoAnswer::Unsent(_)) => {
            (Outcome::Failed, None)
        }
    };
    record(&line_by(by, chat, forge, call, outcome, why));
}

/// List `call` as refused by purlis before it was sent, in `why`, purlis's own words.
pub(super) fn refused(caller: &Caller, forge: &Forge, call: &Call, why: &str) {
    record(&line_of(
        caller,
        forge,
        call,
        Outcome::Refused,
        Some(why.to_string()),
    ));
}

/// The line for a request chat `chat` sent through its forge route, as the route recorded it,
/// when it could write; `None` for a read. The route's [`super::proxy::AuditLog`] lists it, and
/// bounds how many of a chat's refused ones are listed one by one.
pub(super) fn routed(chat: &str, record: &super::proxy::AuditRecord) -> Option<Written> {
    use super::proxy::Verdict;
    let could_write = match &record.class {
        Some(class) => class.writes(),
        None => !matches!(
            record.method.as_str(),
            "GET" | "HEAD" | "OPTIONS" | "CONNECT"
        ),
    };
    if !could_write {
        return None;
    }
    let (outcome, why) = match record.verdict {
        Verdict::Allowed => (Outcome::Allowed, None),
        Verdict::Refused(refusal) => (Outcome::Refused, Some(format!("{refusal:?}"))),
    };
    Some(Written {
        at: now(),
        by: "route".to_string(),
        chat: Some(chat.to_string()),
        host: record.host.to_ascii_lowercase(),
        repo: record.repo.clone().filter(|r| !r.is_empty()),
        method: record.method.clone(),
        operation: record
            .class
            .as_ref()
            .map_or_else(|| "unread".to_string(), |class| format!("{class:?}")),
        outcome,
        why,
    })
}

/// The one line that counts `more` refused writes chat `chat` sent through its route, the last
/// of them to `host`, that were not listed one by one (#9411).
pub(super) fn more_refused(chat: &str, host: &str, more: u64) -> Written {
    Written {
        at: now(),
        by: "route".to_string(),
        chat: Some(chat.to_string()),
        host: host.to_string(),
        repo: None,
        method: "*".to_string(),
        operation: "refused, counted".to_string(),
        outcome: Outcome::Refused,
        why: Some(format!("{more} more refused")),
    }
}

/// Append `written` to this process's log, dropping it where there is none.
pub(super) fn record(written: &Written) {
    if let Some(root) = store_root() {
        let _ = append(&root, written);
    }
}

#[cfg(not(test))]
fn store_root() -> Option<PathBuf> {
    crate::netlog::store_root()
}

#[cfg(test)]
thread_local! {
    /// The machine store a unit test lists into. Unset, a unit test lists nowhere: never into
    /// the operator's own store.
    static TEST_ROOT: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
fn store_root() -> Option<PathBuf> {
    TEST_ROOT.with(|root| root.borrow().clone())
}

/// List this thread's writes under `root` while `run` runs.
#[cfg(test)]
pub(crate) fn listed_under<T>(root: &Path, run: impl FnOnce() -> T) -> T {
    TEST_ROOT.with(|kept| *kept.borrow_mut() = Some(root.to_path_buf()));
    let out = run();
    TEST_ROOT.with(|kept| *kept.borrow_mut() = None);
    out
}

#[cfg(test)]
#[path = "writelog/tests.rs"]
mod tests;
