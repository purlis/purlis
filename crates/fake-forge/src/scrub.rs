// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The capture scrubber, fail-closed (spec-verified-forge §4.1, #8836): nothing secret lands in a
//! capture, a transcript or a re-recorded case.
//!
//! Two halves, each closed by default:
//!
//! - **[`step`] keeps only what is declared.** A step of a capture or a transcript holds the
//!   status, the body's declared [`Projection`] and the [`HEADERS`] allowlist, and nothing else
//!   is copied: a field the projection does not name, and every other header (`Authorization`,
//!   `Cookie`, `Set-Cookie` among them), never reaches the output. A projection names fields: a
//!   path that ends on an object or a list, or meets a shape it did not declare on the way, is
//!   refused, since whatever that subtree holds would pass unread.
//! - **[`check`] aborts on what must never be written**, wherever it stands in a document, a
//!   key or a value: the nightly token's value (when the caller has it), a GitHub or GitLab
//!   token's shape (and every shape `purlis_core::secretshape::token_kind` knows), a signed query
//!   string, a credential header, and an e-mail address that is not a `noreply` one. Each string
//!   is read as it is, URL-decoded, base64-decoded (either alphabet) and, when it is a JSON
//!   document itself, parsed, up to [`DEPTH`] layers deep.
//!
//! A capture's file is read back through [`check_capture_text`]: the check, then its shape, with
//! an unknown field anywhere refused. It is written only through [`Capture::to_checked_json`], so
//! bless and the nightly's upload (A7c) cannot write one the check has not passed, and the PR
//! test [`check_tree`] holds every committed capture, client capture and contract recording to
//! the same check.
//!
//! A [`Refusal`] names where (a JSON pointer) and which rule, never the value: it is printed in
//! CI's log.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use base64::Engine as _;
use base64::alphabet;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// The headers a capture keeps (spec §4.1, the normaliser's allowlist), as they are written.
pub const HEADERS: [&str; 4] = ["Content-Type", "Link", "Location", "X-OAuth-Scopes"];

/// Where the committed captures are, from the repository's root.
pub const CAPTURES: &str = "crates/fake-forge/captures";
/// Where the GraphQL documents the forge clients send are, from the repository's root.
pub const CLIENT_CAPTURES: &str = "tests/fixtures/one-login-graphql";
/// Where the contract suite's recordings are, from the repository's root.
pub const RECORDINGS: &str = "crates/purlis-core/tests/forge_contract";

/// How many layers of encoding a value is read through: base64 of a URL-encoded value inside a
/// JSON string is three.
pub const DEPTH: u8 = 4;

/// What of a body a step keeps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Projection {
    /// The whole body: a raw `gh api` step, or a GraphQL answer (spec §4.1). [`check`] reads all
    /// of it.
    Whole,
    /// The fields purlis's own serde structs read, each a path of keys joined by `.`, where
    /// `[]` after a key (or alone, for a body that is a list) reads every item of a list:
    /// `head.sha`, `labels[].name`, `[].number`. Each must end on a string, number, boolean or
    /// null. A field the body does not hold is left out; one that is `null` where an object or a
    /// list was named is kept as `null`.
    Fields(Vec<String>),
}

/// A capture's file, or a transcript the nightly uploads: who answered, and each step's answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Capture {
    pub captured: Captured,
    pub steps: Vec<Step>,
}

/// Where and when a capture was taken (spec §4.1: its date, host, run id and the forge's API
/// version header).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Captured {
    pub date: String,
    pub host: String,
    pub run_id: String,
    pub api_version: String,
}

/// One step's answer, as [`step`] scrubbed it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    /// The scenario's name for the step.
    pub step: String,
    pub status: u16,
    /// Only names from [`HEADERS`], spelled as it spells them.
    pub headers: BTreeMap<String, String>,
    /// The body's [`Projection`]; `null` for an empty body.
    pub body: Value,
}

/// Why a capture is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Why {
    /// A body or a file that is not JSON.
    NotJson,
    /// A shape the scrubber does not know: what it is.
    Shape(String),
    /// The nightly token's own value.
    NightlyToken,
    /// A token's shape: which kind.
    Token(&'static str),
    /// A signed query string (`X-Amz-Signature`, `sig=`, `token=` and the like).
    SignedUrl,
    /// A credential header, as a key or in text.
    CredentialHeader,
    /// An e-mail address that is not a `noreply` one.
    Email,
}

/// A capture the scrubber will not write: where, as a JSON pointer, and why. Never the value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub at: String,
    pub why: Why,
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let at = if self.at.is_empty() {
            "the document"
        } else {
            &self.at
        };
        match &self.why {
            Why::NotJson => write!(f, "{at}: not JSON"),
            Why::Shape(what) => write!(f, "{at}: {what}"),
            Why::NightlyToken => write!(f, "{at}: holds the nightly token's value"),
            Why::Token(kind) => write!(f, "{at}: holds a token's shape ({kind})"),
            Why::SignedUrl => write!(f, "{at}: holds a signed query string"),
            Why::CredentialHeader => write!(f, "{at}: holds a credential header"),
            Why::Email => write!(f, "{at}: holds an e-mail address that is not a noreply one"),
        }
    }
}

impl std::error::Error for Refusal {}

fn refusal(at: &str, why: Why) -> Refusal {
    Refusal {
        at: at.to_owned(),
        why,
    }
}

/// One step's answer, scrubbed: the status, the [`HEADERS`] it was sent (others dropped) and the
/// body's `projection`.
///
/// # Errors
///
/// A body that is not empty and not JSON, or a projection that meets a shape it does not name.
pub fn step(
    name: &str,
    status: u16,
    headers: &[(String, String)],
    body: &[u8],
    projection: &Projection,
) -> Result<Step, Refusal> {
    let headers = headers
        .iter()
        .filter_map(|(name, value)| {
            HEADERS
                .iter()
                .find(|kept| kept.eq_ignore_ascii_case(name))
                .map(|kept| ((*kept).to_owned(), value.clone()))
        })
        .collect();
    let body = if body.is_empty() {
        Value::Null
    } else {
        let body: Value =
            serde_json::from_slice(body).map_err(|_| refusal("/body", Why::NotJson))?;
        match projection {
            Projection::Whole => body,
            Projection::Fields(paths) => {
                let mut out = Value::Null;
                for path in paths {
                    if let Some(taken) = take(&body, &segments(path), "/body", path)? {
                        merge(&mut out, taken);
                    }
                }
                out
            }
        }
    };
    Ok(Step {
        step: name.to_owned(),
        status,
        headers,
        body,
    })
}

enum Segment<'a> {
    Key(&'a str),
    Each,
}

fn segments(path: &str) -> Vec<Segment<'_>> {
    let mut out = Vec::new();
    for part in path.split('.') {
        let mut key = part;
        let mut each = 0;
        while let Some(rest) = key.strip_suffix("[]") {
            key = rest;
            each += 1;
        }
        if !key.is_empty() {
            out.push(Segment::Key(key));
        }
        out.extend((0..each).map(|_| Segment::Each));
    }
    out
}

/// What `path` keeps of `value`, with the keys it went through around it.
fn take(
    value: &Value,
    path: &[Segment<'_>],
    at: &str,
    declared: &str,
) -> Result<Option<Value>, Refusal> {
    let shape = |what: &str| {
        refusal(
            at,
            Why::Shape(format!("the projection `{declared}` meets {what}")),
        )
    };
    match (path.split_first(), value) {
        (None, Value::Object(_)) => Err(shape("an object where it names a field")),
        (None, Value::Array(_)) => Err(shape("a list where it names a field")),
        (None, scalar) => Ok(Some(scalar.clone())),
        (Some(_), Value::Null) => Ok(Some(Value::Null)),
        (Some((Segment::Key(key), rest)), Value::Object(fields)) => {
            let Some(field) = fields.get(*key) else {
                return Ok(None);
            };
            let below = take(field, rest, &format!("{at}/{}", pointer(key)), declared)?;
            Ok(below.map(|below| Value::Object(Map::from_iter([((*key).to_owned(), below)]))))
        }
        (Some((Segment::Key(_), _)), _) => Err(shape("something that is not an object")),
        (Some((Segment::Each, rest)), Value::Array(items)) => {
            let mut kept = Vec::with_capacity(items.len());
            for (n, item) in items.iter().enumerate() {
                let below = take(item, rest, &format!("{at}/{n}"), declared)?;
                // An item without the field keeps its place, so the next path's items line up.
                kept.push(below.unwrap_or_else(|| Value::Object(Map::new())));
            }
            Ok(Some(Value::Array(kept)))
        }
        (Some((Segment::Each, _)), _) => Err(shape("something that is not a list")),
    }
}

/// `from`, put into `into`: objects key by key, lists item by item.
fn merge(into: &mut Value, from: Value) {
    match (into, from) {
        (Value::Object(into), Value::Object(from)) => {
            for (key, value) in from {
                match into.get_mut(&key) {
                    Some(slot) => merge(slot, value),
                    None => {
                        into.insert(key, value);
                    }
                }
            }
        }
        (Value::Array(into), Value::Array(from)) => {
            for (slot, value) in into.iter_mut().zip(from) {
                merge(slot, value);
            }
        }
        (slot, value) => *slot = value,
    }
}

/// A key as a JSON pointer spells it (RFC 6901).
fn pointer(key: &str) -> String {
    key.replace('~', "~0").replace('/', "~1")
}

/// Aborts on anything in `value` that must never be written. `token` is the nightly token's
/// value, which only the nightly has; elsewhere, `None`.
///
/// # Errors
///
/// The first thing found, with where it is.
pub fn check(value: &Value, token: Option<&str>) -> Result<(), Refusal> {
    walk(value, "", token, 0)
}

fn walk(value: &Value, at: &str, token: Option<&str>, depth: u8) -> Result<(), Refusal> {
    match value {
        Value::String(text) => read(text, at, token, depth),
        Value::Array(items) => items
            .iter()
            .enumerate()
            .try_for_each(|(n, item)| walk(item, &format!("{at}/{n}"), token, depth)),
        Value::Object(fields) => fields.iter().try_for_each(|(key, field)| {
            // A key is read before it is spelled in a pointer, so no refusal prints a key that
            // holds a secret: a refusal for the key itself names the object it is in.
            if is_credential_header(key) {
                return Err(refusal(at, Why::CredentialHeader));
            }
            read(key, at, token, depth)?;
            walk(field, &format!("{at}/{}", pointer(key)), token, depth)
        }),
        Value::Null | Value::Bool(_) | Value::Number(_) => Ok(()),
    }
}

/// `text`, as it is and as each encoding it may be in decodes.
fn read(text: &str, at: &str, token: Option<&str>, depth: u8) -> Result<(), Refusal> {
    if let Some(why) = rule(text, token) {
        return Err(refusal(at, why));
    }
    if depth >= DEPTH {
        return Ok(());
    }
    let trimmed = text.trim_start();
    if (trimmed.starts_with('{') || trimmed.starts_with('['))
        && let Ok(inner) = serde_json::from_str::<Value>(text)
    {
        walk(&inner, at, token, depth + 1)?;
    }
    if let Some(decoded) = percent_decoded(text) {
        read(&decoded, at, token, depth + 1)?;
    }
    for decoded in base64_decoded(text) {
        read(&decoded, at, token, depth + 1)?;
    }
    Ok(())
}

/// The first rule `text` breaks, read as it is.
fn rule(text: &str, token: Option<&str>) -> Option<Why> {
    if token.is_some_and(|token| text.contains(token)) {
        return Some(Why::NightlyToken);
    }
    if let Some(found) = forge_token().find(text) {
        let kind = if found.as_str().to_ascii_lowercase().starts_with("gl") {
            "a GitLab token"
        } else {
            "a GitHub token"
        };
        return Some(Why::Token(kind));
    }
    if let Some(kind) = purlis_core::secretshape::token_kind(text) {
        return Some(Why::Token(kind));
    }
    if signed_query().is_match(text) {
        return Some(Why::SignedUrl);
    }
    if credential_header().is_match(text) {
        return Some(Why::CredentialHeader);
    }
    if email()
        .captures_iter(text)
        .any(|caps| !may_be_written(text, &caps))
    {
        return Some(Why::Email);
    }
    None
}

/// GitHub's and GitLab's token prefixes followed by any token character: a token's shape at any
/// length, where `token_kind` asks for sixteen characters after the prefix.
fn forge_token() -> &'static Regex {
    static ONCE: OnceLock<Regex> = OnceLock::new();
    ONCE.get_or_init(|| {
        Regex::new(r"(?i)(?:gh[pousr]_|github_pat_)[A-Za-z0-9_]|glpat-[A-Za-z0-9_-]")
            .expect("a pattern this module wrote")
    })
}

/// A signed URL's query: an S3 or a Google Cloud Storage signature, an Azure SAS's `sig=`, a
/// signed Actions log's `urlSignature=`, and any `…token=` (`token=`, `access_token=`,
/// `private_token=`).
fn signed_query() -> &'static Regex {
    static ONCE: OnceLock<Regex> = OnceLock::new();
    ONCE.get_or_init(|| {
        Regex::new(r"(?i)x-amz-signature|x-goog-signature|(?:sig|signature|token)=")
            .expect("a pattern this module wrote")
    })
}

/// A credential header's line, or the scheme of one's value.
fn credential_header() -> &'static Regex {
    static ONCE: OnceLock<Regex> = OnceLock::new();
    ONCE.get_or_init(|| {
        Regex::new(concat!(
            r"(?i)\b(?:proxy-authorization|authorization|set-cookie|cookie|private-token|job-token)\s*:\s*\S",
            r"|\b(?:bearer|basic)\s+[A-Za-z0-9._~+/=-]{8,}",
        ))
        .expect("a pattern this module wrote")
    })
}

fn is_credential_header(key: &str) -> bool {
    [
        "authorization",
        "proxy-authorization",
        "cookie",
        "set-cookie",
        "private-token",
        "job-token",
    ]
    .iter()
    .any(|name| name.eq_ignore_ascii_case(key))
}

fn email() -> &'static Regex {
    static ONCE: OnceLock<Regex> = OnceLock::new();
    ONCE.get_or_init(|| {
        Regex::new(
            r"(?P<local>[A-Za-z0-9._%+\[\]-]+)@(?P<domain>[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)+)",
        )
        .expect("a pattern this module wrote")
    })
}

/// Whether an address may be written: a `noreply` one, one at a domain no one can hold (RFC 2606
/// and 6761: `example.com`, `.net` and `.org`, and the `.example`, `.invalid`, `.test` and
/// `.localhost` names), or the `git@host:` of an SSH remote, which is no one's address.
fn may_be_written(text: &str, caps: &regex::Captures<'_>) -> bool {
    let local = caps["local"].to_ascii_lowercase();
    let domain = caps["domain"].to_ascii_lowercase();
    let labels: Vec<&str> = domain.split('.').collect();
    let noreply = local == "noreply" || local == "no-reply" || labels.contains(&"noreply");
    let reserved = ["example.com", "example.net", "example.org"]
        .iter()
        .any(|reserved| domain == *reserved || domain.ends_with(&format!(".{reserved}")))
        || labels
            .last()
            .is_some_and(|tld| ["example", "invalid", "test", "localhost"].contains(tld));
    let whole = caps.get(0).expect("group 0 is always set on a match");
    let remote = local == "git" && text[whole.end()..].starts_with(':');
    noreply || reserved || remote
}

/// `text` with its `%XX` escapes decoded, when it has one.
fn percent_decoded(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut decoded = false;
    let mut n = 0;
    while n < bytes.len() {
        let hex = bytes
            .get(n + 1..n + 3)
            .and_then(|hex| std::str::from_utf8(hex).ok())
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match (bytes[n], hex) {
            (b'%', Some(byte)) => {
                out.push(byte);
                decoded = true;
                n += 3;
            }
            (byte, _) => {
                out.push(byte);
                n += 1;
            }
        }
    }
    decoded.then(|| String::from_utf8_lossy(&out).into_owned())
}

/// What each run of base64 characters in `text` decodes to, in either alphabet, padded or not.
fn base64_decoded(text: &str) -> Vec<String> {
    static RUN: OnceLock<Regex> = OnceLock::new();
    static ENGINES: OnceLock<[GeneralPurpose; 2]> = OnceLock::new();
    let run = RUN.get_or_init(|| {
        Regex::new(r"[A-Za-z0-9+/_-]{8,}={0,2}").expect("a pattern this module wrote")
    });
    let engines = ENGINES.get_or_init(|| {
        let config = GeneralPurposeConfig::new()
            .with_decode_padding_mode(DecodePaddingMode::Indifferent)
            .with_decode_allow_trailing_bits(true);
        [
            GeneralPurpose::new(&alphabet::STANDARD, config),
            GeneralPurpose::new(&alphabet::URL_SAFE, config),
        ]
    });
    let mut out = Vec::new();
    for found in run.find_iter(text) {
        let found = found.as_str().trim_end_matches('=');
        for engine in engines {
            // A run whose length leaves a lone sixth bit cannot be whole: its last character is
            // read as the start of the next text.
            let whole = if found.len() % 4 == 1 {
                &found[..found.len() - 1]
            } else {
                found
            };
            if let Ok(bytes) = engine.decode(whole) {
                out.push(String::from_utf8_lossy(&bytes).into_owned());
                break;
            }
        }
    }
    out
}

/// Reads a capture's file: the check, then the shape, with any field or header it does not know
/// refused.
///
/// # Errors
///
/// What [`check`] refuses, text that is not JSON, or a document not in a capture's shape.
pub fn check_capture_text(text: &str, token: Option<&str>) -> Result<Capture, Refusal> {
    let value: Value = serde_json::from_str(text).map_err(|_| refusal("", Why::NotJson))?;
    check(&value, token)?;
    // serde's message can quote a value; the shape is named instead.
    let capture: Capture = serde_json::from_value(value).map_err(|_| {
        refusal(
            "",
            Why::Shape(
                "not a capture's shape: `captured` {date, host, run_id, api_version} and \
                 `steps` [{step, status, headers, body}], and nothing else"
                    .to_owned(),
            ),
        )
    })?;
    capture.shape()?;
    Ok(capture)
}

impl Capture {
    /// The capture as its file holds it, only when it passes [`check`]: bless and the nightly's
    /// upload write a capture or a transcript through this and nothing else.
    ///
    /// # Errors
    ///
    /// What [`check`] refuses, or a header outside [`HEADERS`].
    pub fn to_checked_json(&self, token: Option<&str>) -> Result<String, Refusal> {
        let value = serde_json::to_value(self).expect("a capture is JSON");
        check(&value, token)?;
        self.shape()?;
        let mut text = serde_json::to_string_pretty(&value).expect("a capture is JSON");
        text.push('\n');
        Ok(text)
    }

    fn shape(&self) -> Result<(), Refusal> {
        for (n, step) in self.steps.iter().enumerate() {
            if step.headers.keys().any(|h| !HEADERS.contains(&h.as_str())) {
                return Err(refusal(
                    &format!("/steps/{n}/headers"),
                    Why::Shape(format!(
                        "a header outside the allowlist ({})",
                        HEADERS.join(", ")
                    )),
                ));
            }
        }
        Ok(())
    }
}

/// What [`check_tree`] read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    /// How many files of each corpus were read: [`CAPTURES`], [`CLIENT_CAPTURES`],
    /// [`RECORDINGS`].
    pub files: [usize; 3],
    /// One line per file refused: its path from the root, and the [`Refusal`].
    pub refused: Vec<String>,
}

/// The PR test's walk, from the repository's `root`: every file under [`CAPTURES`] is a capture
/// (or its `README.md`), every file under [`CLIENT_CAPTURES`] and every `.json` under
/// [`RECORDINGS`] is held to [`check`]. A file of another kind among the captures is refused.
#[must_use]
pub fn check_tree(root: &Path) -> Checked {
    let mut checked = Checked {
        files: [0; 3],
        refused: Vec::new(),
    };
    for (n, corpus) in [CAPTURES, CLIENT_CAPTURES, RECORDINGS]
        .into_iter()
        .enumerate()
    {
        for path in files(&root.join(corpus)) {
            let name = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            let json = path.extension().is_some_and(|e| e == "json");
            let readme = path.file_name().is_some_and(|f| f == "README.md");
            if corpus == RECORDINGS && !json {
                // The suite's code sits beside its recordings.
                continue;
            }
            checked.files[n] += 1;
            let text = match std::fs::read_to_string(&path) {
                Ok(text) => text,
                Err(error) => {
                    checked.refused.push(format!("{name}: unreadable: {error}"));
                    continue;
                }
            };
            let verdict = if readme {
                check(&Value::String(text), None)
            } else if corpus == CAPTURES {
                if json {
                    check_capture_text(&text, None).map(|_| ())
                } else {
                    Err(refusal(
                        "",
                        Why::Shape("a file that is neither a capture nor its README.md".into()),
                    ))
                }
            } else {
                serde_json::from_str(&text)
                    .map_err(|_| refusal("", Why::NotJson))
                    .and_then(|value| check(&value, None))
            };
            if let Err(why) = verdict {
                checked.refused.push(format!("{name}: {why}"));
            }
        }
    }
    checked
}

/// Every file under `dir`, in order; none when it is not there.
fn files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    let mut entries: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            out.extend(files(&path));
        } else {
            out.push(path);
        }
    }
    out
}

#[cfg(test)]
mod tests;
