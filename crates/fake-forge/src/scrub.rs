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
//!   key or a value: the nightly token's value or any twelve characters of it (when the caller
//!   has it), a GitHub or GitLab token's shape (and every shape
//!   `purlis_core::secretshape::token_kind` knows), a JWT, a signed query string or a credential
//!   in a query, a URL that holds a password, a credential header, any string under a key that
//!   names a secret (as a JSON field or as a JSON fragment in text), and an e-mail address that
//!   names somebody. Each string is read as it is, URL-decoded and unescaped (`@`, `&#64;`),
//!   base64-decoded (either alphabet, at every offset, with wrapped lines joined), hex-decoded
//!   and, when it is a JSON document itself, parsed, up to [`DEPTH`] layers deep; text still
//!   encoded past that is refused. An escape costs no layer: its decoding is shorter than the
//!   text, so the text it is in is read again at the same depth. A decoding that does not read as
//!   text is held to every rule but the e-mail one, which random bytes would break by chance.
//!
//! A capture's file is read back through [`check_capture_text`]: a duplicate key anywhere is
//! refused (serde keeps its last value, so the first would pass unread), then the check, then
//! its shape, with an unknown field anywhere refused. It is written only through
//! [`Capture::to_checked_json`] (the nightly's upload, with its token) or
//! [`Capture::to_blessed_json`] (bless): none of a capture's types is `Serialize`, so nothing
//! else can write one, and the PR test [`check_tree`] holds every committed capture, client
//! capture and contract recording to the same check. **The nightly's upload (A7c) calls
//! `to_checked_json`, never `to_blessed_json`:** only the first holds the nightly token's own
//! value, which has no shape the check could know otherwise.
//!
//! **What the check does not know.** A private repository's name, a login and an IP address
//! have no shape the check could refuse: only the projection keeps them out. A
//! [`Projection::Whole`] step carries them, so a scenario with a whole body runs against a
//! fixture repository that holds nothing secret, and a reviewer reads its capture.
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
use serde::Deserialize;
use serde_json::{Map, Value, json};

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
///
/// Not `Serialize`, nor are [`Captured`] and [`Step`]: [`Capture::to_checked_json`] and
/// [`Capture::to_blessed_json`] are the only ways one becomes text.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Capture {
    pub captured: Captured,
    pub steps: Vec<Step>,
}

/// Where and when a capture was taken (spec §4.1: its date, host, run id and the forge's API
/// version header).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Captured {
    pub date: String,
    pub host: String,
    pub run_id: String,
    pub api_version: String,
}

/// One step's answer, as [`step`] scrubbed it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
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

impl Captured {
    fn value(&self) -> Value {
        json!({
            "date": self.date,
            "host": self.host,
            "run_id": self.run_id,
            "api_version": self.api_version,
        })
    }
}

impl Step {
    /// The step as its capture holds it; private, so it is written only through the check.
    fn value(&self) -> Value {
        json!({
            "step": self.step,
            "status": self.status,
            "headers": self.headers,
            "body": self.body,
        })
    }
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
    /// A string under a key that names a secret (`token`, `password`, `client_secret`…).
    SecretKey,
    /// A URL that holds a password (`://user:pass@`).
    UrlCredential,
    /// Text still encoded once [`DEPTH`] layers are read.
    TooDeep,
    /// A JSON document with a key twice, whose first value the parsed document no longer holds.
    DuplicateKey,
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
            Why::SecretKey => write!(f, "{at}: holds a value under a key that names a secret"),
            Why::UrlCredential => write!(f, "{at}: holds a URL with a password"),
            Why::TooDeep => write!(
                f,
                "{at}: is still encoded after {DEPTH} layers, more than the check reads"
            ),
            Why::DuplicateKey => write!(
                f,
                "{at}: holds a JSON document with a duplicate key, which could hide a value"
            ),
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
            if names_a_secret(key) && holds_a_secret(field) {
                return Err(refusal(at, Why::SecretKey));
            }
            walk(field, &format!("{at}/{}", pointer(key)), token, depth)
        }),
        Value::Null | Value::Bool(_) | Value::Number(_) => Ok(()),
    }
}

/// A key whose value holds a secret whatever its shape: one that ends in `token(s)`, `secret`,
/// `password`, `passwd`, `private_key`, `credential(s)`, `api_key`/`apikey`, `secret_key`,
/// `access_key` or `token_value`, in any case. No key is excepted: an answer purlis projects
/// never needs one (a GraphQL `pageInfo` cursor is `endCursor`, GitLab's keyset `page_token`
/// travels in the `Link` header, not under a key), so an exception could only let a secret
/// through. Only the value can be excepted, by [`a_stand_in`].
fn names_a_secret(key: &str) -> bool {
    static ONCE: OnceLock<Regex> = OnceLock::new();
    ONCE.get_or_init(|| {
        Regex::new(concat!(
            r"(?i)(?:tokens?|secret|password|passwd|private_key|credentials?|api_?key|secret_key",
            r"|access_key|token_value)$",
        ))
        .expect("a pattern this module wrote")
    })
    .is_match(key)
}

/// Whether a value under a key that [`names_a_secret`] holds one: a string that is not
/// [`a_stand_in`], a list with one, or an object whose `value` or `plaintext` holds one, at any
/// depth of objects (`{token: {value}}`, `{secret: {data: {plaintext}}}`). A number, a boolean,
/// `null` and an object of other fields (`{token: {expires_at, scopes: [...]}}`) hold none.
fn holds_a_secret(value: &Value) -> bool {
    match value {
        Value::String(text) => !a_stand_in(text),
        Value::Array(items) => items.iter().any(holds_a_secret),
        Value::Object(fields) => fields.iter().any(|(key, field)| match field {
            Value::Object(_) => holds_a_secret(field),
            _ => matches!(key.as_str(), "value" | "plaintext") && holds_a_secret(field),
        }),
        Value::Null | Value::Bool(_) | Value::Number(_) => false,
    }
}

/// A value that holds no secret, though a telling key names one: an empty string (GitHub's
/// repository answer holds `temp_clone_token: ""`), `true` or `false`, a shell or GraphQL
/// variable's name (`$TOKEN`, `${TOKEN}`), and a fixture's stand-in, which no forge issues: two
/// or more words of small letters joined by `-`, with no digit and no capital (`minted-for-api`,
/// as the contract recordings of an App's installation token hold it). A token, a client secret
/// or a runner's token is random, so it has a digit or a capital; a single word is still
/// refused. A variable's name is a name: none of its `_`-separated words of eight or more
/// characters mixes letters and digits (`$S3_TOKEN` is a name), so `$` before a random value
/// (`$DEADBEEF0123…`) makes no stand-in.
fn a_stand_in(value: &str) -> bool {
    static ONCE: OnceLock<Regex> = OnceLock::new();
    let shape = ONCE
        .get_or_init(|| {
            Regex::new(r"\A(?:|true|false|\$\{?[A-Z_][A-Z0-9_]*\}?|[a-z]+(?:-[a-z]+)+)\z")
                .expect("a pattern this module wrote")
        })
        .is_match(value);
    let mixed = |word: &str| {
        word.len() >= 8
            && word.chars().any(|c| c.is_ascii_digit())
            && word.chars().any(|c| c.is_ascii_alphabetic())
    };
    shape && !(value.starts_with('$') && value.split(['_', '{', '}', '$']).any(mixed))
}

/// Whether `text` holds a JSON fragment with a telling key, `"token": "…"`, outside a document
/// [`read`] parses: in a log line, or in text that is not JSON as a whole. Also in its other
/// spellings, held to a value that is no word, since prose quotes and lists keys too: a Python
/// mapping's `'token': '…'` (eight characters or more, no blank) and a YAML line's
/// `token: …` (a value that [`looks_like_a_credential`], quoted or not).
fn a_secret_fragment(text: &str) -> bool {
    static JSON: OnceLock<Regex> = OnceLock::new();
    static QUOTED: OnceLock<Regex> = OnceLock::new();
    static YAML: OnceLock<Regex> = OnceLock::new();
    let json = JSON.get_or_init(|| {
        Regex::new(r#"\\?"(?P<key>[A-Za-z0-9_.-]{1,64})\\?"\s*:\s*\\?"(?P<value>[^"\\]*)\\?""#)
            .expect("a pattern this module wrote")
    });
    let quoted = QUOTED.get_or_init(|| {
        Regex::new(r"'(?P<key>[A-Za-z0-9_.-]{1,64})'\s*:\s*'(?P<value>[^'\\]*)'")
            .expect("a pattern this module wrote")
    });
    let yaml = YAML.get_or_init(|| {
        Regex::new(concat!(
            r#"(?m)^[ \t]*(?:-[ \t]+)?(?P<key>[A-Za-z0-9_.-]{1,64}):[ \t]+"#,
            r#"["']?(?P<value>[^\s"'#]+)["']?[ \t]*(?:#.*)?$"#,
        ))
        .expect("a pattern this module wrote")
    });
    json.captures_iter(text)
        .any(|caps| names_a_secret(&caps["key"]) && !a_stand_in(&caps["value"]))
        || quoted.captures_iter(text).any(|caps| {
            let value = &caps["value"];
            names_a_secret(&caps["key"])
                && !a_stand_in(value)
                && value.chars().count() >= 8
                && !value.contains(char::is_whitespace)
        })
        || yaml
            .captures_iter(text)
            .any(|caps| names_a_secret(&caps["key"]) && looks_like_a_credential(&caps["value"]))
}

/// `text`, as it is and as each encoding it may be in decodes. Past [`DEPTH`] layers, text that
/// still decodes is refused rather than passed unread.
///
/// Its escapes (`%XX`, `&#64;`, `\u0040`) are decoded together, and the decoding is read at the
/// same depth when it is shorter than `text`, which it is unless a `%XX` decodes to a byte that
/// is not UTF-8: so one `%20` deep in a document does not cost the whole document a layer, and
/// the reading still ends, since each one is shorter. Only [`REREADS`] such readings in a row
/// are free; the next costs a layer, so escapes nested in each other (`%252525…41`, each
/// reading peeling one off) are read a bounded number of times, not once per escape.
fn read(text: &str, at: &str, token: Option<&str>, depth: u8) -> Result<(), Refusal> {
    read_again(text, at, token, depth, 0)
}

/// How many shorter decodings of escapes in a row [`read`] reads at the same depth.
const REREADS: u8 = 8;

/// [`read`], `rereads` decodings of escapes in a row into the same depth.
fn read_again(
    text: &str,
    at: &str,
    token: Option<&str>,
    depth: u8,
    rereads: u8,
) -> Result<(), Refusal> {
    if let Some(why) = rule(text, token, true) {
        return Err(refusal(at, why));
    }
    if let Some(unescaped) = unescaped(text) {
        if unescaped.len() < text.len() && rereads < REREADS {
            read_again(&unescaped, at, token, depth, rereads + 1)?;
        } else if depth >= DEPTH {
            return Err(refusal(at, Why::TooDeep));
        } else {
            read(&unescaped, at, token, depth + 1)?;
        }
    }
    let json = {
        let trimmed = text.trim_start();
        if trimmed.starts_with('{') || trimmed.starts_with('[') {
            match parse(text) {
                Parsed::Json(inner) => Some(inner).filter(|i| i.is_object() || i.is_array()),
                Parsed::DuplicateKey => return Err(refusal(at, Why::DuplicateKey)),
                Parsed::NotJson => None,
            }
        } else {
            None
        }
    };
    let decoded = decodings(text);
    if depth >= DEPTH && (json.is_some() || decoded.iter().any(|d| d.is_text)) {
        return Err(refusal(at, Why::TooDeep));
    }
    if let Some(inner) = json {
        walk(&inner, at, token, depth + 1)?;
    }
    for decoded in decoded {
        if decoded.is_text {
            read(&decoded.text, at, token, depth + 1)?;
        } else if let Some(why) = rule(&decoded.text, token, false) {
            // What does not read as text is held to the rules, never decoded further, and never
            // to the e-mail one: random bytes hold an `@` between letters by chance.
            return Err(refusal(at, why));
        }
    }
    Ok(())
}

/// A JSON document, read with a duplicate key refused.
enum Parsed {
    Json(Value),
    DuplicateKey,
    NotJson,
}

/// `text` as a JSON document. serde keeps a duplicate key's last value, so a document is read a
/// second time with [`NoDuplicate`], which refuses one.
fn parse(text: &str) -> Parsed {
    match serde_json::from_str::<Value>(text) {
        Err(_) => Parsed::NotJson,
        Ok(_) if serde_json::from_str::<NoDuplicate>(text).is_err() => Parsed::DuplicateKey,
        Ok(value) => Parsed::Json(value),
    }
}

/// A JSON document read only to refuse a key that an object holds twice.
struct NoDuplicate;

impl<'de> Deserialize<'de> for NoDuplicate {
    fn deserialize<D: serde::Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        from.deserialize_any(NoDuplicate)
    }
}

impl<'de> serde::de::Visitor<'de> for NoDuplicate {
    type Value = NoDuplicate;

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("a JSON value")
    }

    fn visit_bool<E>(self, _: bool) -> Result<Self, E> {
        Ok(self)
    }

    fn visit_i64<E>(self, _: i64) -> Result<Self, E> {
        Ok(self)
    }

    fn visit_u64<E>(self, _: u64) -> Result<Self, E> {
        Ok(self)
    }

    fn visit_i128<E>(self, _: i128) -> Result<Self, E> {
        Ok(self)
    }

    fn visit_u128<E>(self, _: u128) -> Result<Self, E> {
        Ok(self)
    }

    fn visit_f64<E>(self, _: f64) -> Result<Self, E> {
        Ok(self)
    }

    fn visit_str<E>(self, _: &str) -> Result<Self, E> {
        Ok(self)
    }

    fn visit_unit<E>(self) -> Result<Self, E> {
        Ok(self)
    }

    fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut items: A) -> Result<Self, A::Error> {
        while items.next_element::<NoDuplicate>()?.is_some() {}
        Ok(self)
    }

    fn visit_map<A: serde::de::MapAccess<'de>>(self, mut fields: A) -> Result<Self, A::Error> {
        let mut seen = std::collections::HashSet::new();
        while let Some(key) = fields.next_key::<String>()? {
            if !seen.insert(key) {
                return Err(serde::de::Error::custom("a duplicate key"));
            }
            fields.next_value::<NoDuplicate>()?;
        }
        Ok(self)
    }
}

/// The first rule `text` breaks, read as it is; the e-mail rule only when `email`, for text.
fn rule(text: &str, token: Option<&str>, email: bool) -> Option<Why> {
    if token.is_some_and(|token| holds_the_token(text, token)) {
        return Some(Why::NightlyToken);
    }
    if let Some(found) = forge_token().captures(text) {
        let found = found
            .name("token")
            .or_else(|| found.name("whole"))
            .expect("one of the two is set on a match")
            .as_str();
        let kind = if found.starts_with("gh") || found.starts_with("github") {
            "a GitHub token"
        } else {
            "a GitLab token"
        };
        return Some(Why::Token(kind));
    }
    if let Some(kind) = purlis_core::secretshape::token_kind(text) {
        return Some(Why::Token(kind));
    }
    if jwt().is_match(text) {
        return Some(Why::Token("a JWT"));
    }
    if signed_query(text) {
        return Some(Why::SignedUrl);
    }
    if credential_header(text) {
        return Some(Why::CredentialHeader);
    }
    if userinfo().is_match(text) {
        return Some(Why::UrlCredential);
    }
    if a_secret_fragment(text) {
        return Some(Why::SecretKey);
    }
    if email
        && email_address()
            .captures_iter(text)
            .any(|caps| !may_be_written(text, &caps))
    {
        return Some(Why::Email);
    }
    None
}

/// How long a part of the nightly token is the token: a part this long is no accident.
const TOKEN_WINDOW: usize = 12;

/// Whether `text` holds the nightly token, or any [`TOKEN_WINDOW`] characters of it, so one
/// split across two fields or cut short is still caught.
fn holds_the_token(text: &str, token: &str) -> bool {
    let starts: Vec<usize> = token.char_indices().map(|(n, _)| n).collect();
    if starts.len() <= TOKEN_WINDOW {
        return text.contains(token);
    }
    (0..=starts.len() - TOKEN_WINDOW).any(|n| {
        let end = starts.get(n + TOKEN_WINDOW).copied().unwrap_or(token.len());
        text.contains(&token[starts[n]..end])
    })
}

/// GitHub's and GitLab's token prefixes, spelled as they are spelled: after a character that is
/// not a letter, followed by any token character (a token's shape at any length, where
/// `token_kind` asks for sixteen characters after the prefix and nothing but a blank or a
/// symbol before it), so `laughs_at` holds none; and anywhere, even glued to a word, followed
/// by twenty or more, as long as a legacy GitLab token. Glued, a GitHub prefix is followed only
/// by what its token holds (letters and digits; `_` too after `github_pat_`), so a snake-case
/// name that has `ghs_` in it (`weighs_in_kilograms_and_pounds`) holds none.
fn forge_token() -> &'static Regex {
    static ONCE: OnceLock<Regex> = OnceLock::new();
    ONCE.get_or_init(|| {
        // GitLab's prefixes ("Token prefixes", docs.gitlab.com/security/tokens), and the runner
        // registration token's `GR1348941`.
        let gitlab = r"(?:glpat|gloas|gldt|glrtr|glrt|glcbt|glptt|glft|glimt|glagent|glwt|glsoat|glffct)-|GR1348941";
        let github = r"gh[pousr]_|github_pat_";
        Regex::new(&format!(
            r"(?:^|[^A-Za-z])(?P<token>(?:{github}|{gitlab})[A-Za-z0-9_-])|(?P<whole>gh[pousr]_[A-Za-z0-9]{{20,}}|github_pat_[A-Za-z0-9_]{{20,}}|(?:{gitlab})[A-Za-z0-9_-]{{20,}})"
        ))
        .expect("a pattern this module wrote")
    })
}

/// A JWT's header and payload, each a base64url JSON object.
fn jwt() -> &'static Regex {
    static ONCE: OnceLock<Regex> = OnceLock::new();
    ONCE.get_or_init(|| {
        Regex::new(r"eyJ[A-Za-z0-9_-]{2,}\.eyJ[A-Za-z0-9_-]{2,}\.")
            .expect("a pattern this module wrote")
    })
}

/// A signed URL's query or a credential in one: an S3 or a Google Cloud Storage signature or
/// credential, GitLab's session cookie anywhere, and a parameter right after `?`, `&`, `;`, `#`,
/// a quote, an apostrophe, `(` or a line's start (so `signature=verified` in prose passes) named as a credential is: any
/// name that ends in `token` (`feed_token`, `X-Amz-Security-Token`), `secret`, `password`,
/// `passwd` or `api_key`/`apikey`, but for the paging names `page_token`, `next_page_token` and
/// `continuation_token`; a signature (`sig`, `signature`, `urlsignature`, `hmac`) or a `jwt`;
/// and `code`, `key` or `auth` with a value of eight characters or more (so `?key=value` and an
/// empty `?code=` pass). After a blank, in prose, a name of the first kind is refused only with a
/// value that looks like a credential (`password=hunter2hunter2`).
fn signed_query(text: &str) -> bool {
    static FIXED: OnceLock<Regex> = OnceLock::new();
    static PARAM: OnceLock<Regex> = OnceLock::new();
    let fixed = FIXED.get_or_init(|| {
        Regex::new(concat!(
            r"(?i)x-amz-signature|x-amz-credential|x-goog-signature|x-goog-credential",
            r"|_gitlab_session=",
        ))
        .expect("a pattern this module wrote")
    });
    let param = PARAM.get_or_init(|| {
        Regex::new(concat!(
            r#"(?im)(?:^|[?&;#"'(]|(?P<blank>[ \t]))"#,
            r"(?P<name>[a-z0-9_-]*(?:token|secret|password|passwd|api_?key)",
            r"|sig|signature|urlsignature|hmac|jwt|code|key|auth)",
            r#"=(?P<value>[^&#;\s"'<>]*)"#,
        ))
        .expect("a pattern this module wrote")
    });
    fixed.is_match(text)
        || param.captures_iter(text).any(|caps| {
            let name = caps["name"].to_ascii_lowercase();
            let value = &caps["value"];
            let paging = ["page_token", "next_page_token", "continuation_token"];
            let signature = ["sig", "signature", "urlsignature", "hmac", "jwt"];
            let short = ["code", "key", "auth"];
            if paging.contains(&name.as_str()) {
                false
            } else if short.contains(&name.as_str()) {
                caps.name("blank").is_none() && value.chars().count() >= 8
            } else if signature.contains(&name.as_str()) {
                caps.name("blank").is_none()
            } else {
                caps.name("blank").is_none() || looks_like_a_credential(value)
            }
        })
}

/// A URL with a password in it: `scheme://user:pass@`. Neither part holds `"`, `,` or `;`, so
/// a URL with a port followed, in the same text, by an `@` (`"http://localhost:3000","remote":
/// "git@…"`) is not read as one.
fn userinfo() -> &'static Regex {
    static ONCE: OnceLock<Regex> = OnceLock::new();
    ONCE.get_or_init(|| {
        Regex::new(r#"(?i)\b[a-z][a-z0-9+.-]*://[^/\s:@",;]+:[^/\s@",;]+@"#)
            .expect("a pattern this module wrote")
    })
}

/// A credential header's line, or a `Bearer`/`Basic` scheme, with a value after it. A header's
/// name in prose ("Authorization: required for this endpoint", "the Cookie: header") passes: a
/// cookie's line needs `name=value`, another header's a scheme and a word or a value that looks
/// like a credential.
fn credential_header(text: &str) -> bool {
    static LINE: OnceLock<Regex> = OnceLock::new();
    static SCHEME: OnceLock<Regex> = OnceLock::new();
    let line = LINE.get_or_init(|| {
        Regex::new(concat!(
            r"(?i)\b(?P<name>proxy-authorization|authorization|set-cookie|cookie|private-token",
            r"|job-token|deploy-token)[ \t]*:[ \t]*(?P<rest>[^\r\n]*)",
        ))
        .expect("a pattern this module wrote")
    });
    let scheme = SCHEME.get_or_init(|| {
        Regex::new(r"(?i)\b(?:bearer|basic)\s+(?P<value>[A-Za-z0-9._~+/=-]{8,})")
            .expect("a pattern this module wrote")
    });
    let header = line.captures_iter(text).any(|caps| {
        let rest = &caps["rest"];
        let mut words = rest.split_whitespace();
        let first = words.next().unwrap_or("");
        match caps["name"].to_ascii_lowercase().as_str() {
            "cookie" | "set-cookie" => first
                .split_once('=')
                .is_some_and(|(name, value)| !name.is_empty() && !value.is_empty()),
            "authorization" | "proxy-authorization" => {
                let schemes = [
                    "bearer",
                    "basic",
                    "token",
                    "digest",
                    "negotiate",
                    "ntlm",
                    "hoba",
                ];
                (schemes.contains(&first.to_ascii_lowercase().as_str()) && words.next().is_some())
                    || looks_like_a_credential(first)
            }
            _ => looks_like_a_credential(first),
        }
    });
    header
        || scheme
            .captures_iter(text)
            .any(|caps| looks_like_a_credential(&caps["value"]))
}

/// A value shaped like a credential and not like a word: eight or more token characters with a
/// digit, or with a capital after its first character beside a small letter (`settings` and
/// `Settings` are words; `abcd1234` and `xYzAbCdE` are not).
fn looks_like_a_credential(value: &str) -> bool {
    let token = value.len() >= 8
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._~+/=-".contains(c));
    let digit = value.chars().any(|c| c.is_ascii_digit());
    let mixed = value.chars().skip(1).any(|c| c.is_ascii_uppercase())
        && value.chars().any(|c| c.is_ascii_lowercase());
    token && (digit || mixed)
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

/// An address, in any script: the local part takes letters, marks and digits of any script and
/// RFC 5322's symbols (`=` among them), or is quoted (`"jane doe"@`); the `@` may be the
/// fullwidth or the small one; the domain takes an IDN's labels.
fn email_address() -> &'static Regex {
    static ONCE: OnceLock<Regex> = OnceLock::new();
    ONCE.get_or_init(|| {
        Regex::new(concat!(
            r#"(?P<local>"[^"\r\n]{1,64}"|[\p{L}\p{M}\p{N}._%+!#$'*^`{|}~=\[\]-]+)"#,
            r"[@\x{FF20}\x{FE6B}](?P<domain>[\p{L}\p{M}\p{N}-]+(?:\.[\p{L}\p{M}\p{N}-]+)+)",
        ))
        .expect("a pattern this module wrote")
    })
}

/// Whether an address may be written:
///
/// - what only looks like one: a version (`actions/checkout@v4.1.7`, `react@18.2.0`), or any
///   name whose last label does not start with two letters or more (an IDN's `xn--` label
///   aside). A last label that does, with more glued after (`realcorp.io-notes` in a branch's
///   name), is judged by those letters, unless it is all hex (a digest) or a label of digits
///   stands before it (a version, `1.4.beta2`). A number
///   after a domain is a sentence's, not a version's: an address at `realcorp.io` followed by
///   `.2026` (a year at a sentence's end) is still the address;
/// - the `git@` of an SSH remote with its path (`git@host:owner/repo.git`,
///   `ssh://git@host/owner/repo.git`), which is no one's address;
/// - a local part that is `noreply` or `no-reply` (never one that only starts so:
///   `noreplyjane@` is somebody), and a forge's noreply domain (`users.noreply.github.com`,
///   `noreply.github.com`, `users.noreply.gitlab.com`);
/// - a domain RFC 2606 reserves (`example.com`, `.net`, `.org`), and a TLD RFC 2606 and 6761
///   reserve as the actual TLD, never a real domain with `.test` after it (`.io.test`);
/// - an image's scale suffix (`logo@2x.png`).
///
/// `.local` and `.internal` are not reserved here: git writes `name@Host.local` as a commit's
/// author, a person's name and machine.
fn may_be_written(text: &str, caps: &regex::Captures<'_>) -> bool {
    static SCALE: OnceLock<Regex> = OnceLock::new();
    let whole = caps.get(0).expect("group 0 is always set on a match");
    let local = caps["local"].to_lowercase();
    let mut domain = caps["domain"].to_lowercase();
    let a_word = |label: &str| label.chars().count() >= 2 && label.chars().all(char::is_alphabetic);
    let labels: Vec<String> = domain.split('.').map(str::to_owned).collect();
    let tld = labels.last().map_or("", String::as_str);
    let letters: String = tld.chars().take_while(|c| c.is_alphabetic()).collect();
    let before = &labels[..labels.len() - 1];
    if tld.chars().all(|c| c.is_ascii_digit())
        && labels.len() > 2
        && a_word(labels[labels.len() - 2].as_str())
    {
        domain = before.join(".");
    } else if !(a_word(tld) || tld.starts_with("xn--")) {
        // A suffix glued after the TLD (`realcorp.io-notes`, `realcorp.io2`, in a file's or a
        // branch's name): the TLD is its leading letters. Not a digest (all hex), nor a version
        // (a label of digits before it, `1.4.beta2`).
        let glued = a_word(&letters)
            && !tld.chars().all(|c| c.is_ascii_hexdigit())
            && !before.iter().any(|l| l.chars().all(|c| c.is_ascii_digit()));
        if !glued {
            return true;
        }
        domain = format!("{}.{letters}", before.join("."));
    }
    let labels: Vec<&str> = domain.split('.').collect();
    let tld = labels.last().copied().unwrap_or("");
    if local == "git" {
        return a_remote(text, whole.start(), whole.end());
    }
    if local == "noreply" || local == "no-reply" {
        return true;
    }
    let forge_noreply = [
        "users.noreply.github.com",
        "noreply.github.com",
        "users.noreply.gitlab.com",
    ];
    let documentation = ["example.com", "example.net", "example.org"];
    if forge_noreply.contains(&domain.as_str())
        || documentation
            .iter()
            .any(|d| domain == *d || domain.ends_with(&format!(".{d}")))
    {
        return true;
    }
    let reserved = ["test", "invalid", "localhost", "localdomain", "example"];
    if reserved.contains(&tld) {
        // Somebody's address with a reserved name after it (`.io.test`).
        let before = labels
            .get(labels.len().wrapping_sub(2))
            .copied()
            .unwrap_or("");
        let public = [
            "com", "net", "org", "edu", "gov", "io", "dev", "app", "info", "biz",
        ];
        let behind_a_real_domain = labels.len() > 2
            && (public.contains(&before)
                || (before.len() == 2 && before.chars().all(char::is_alphabetic)));
        return !behind_a_real_domain;
    }
    SCALE
        .get_or_init(|| {
            Regex::new(
                r"\A[0-9]+(?:\.[0-9]+)?x\.(?:png|jpe?g|gif|webp|avif|svg|ico|bmp|tiff?|heic)\z",
            )
            .expect("a pattern this module wrote")
        })
        .is_match(&domain)
}

/// Whether the `git@host` between `start` and `end` of `text` is an SSH remote: `:` and a path
/// with a `/` after it, or `ssh://` before it and `/` and a path after.
fn a_remote(text: &str, start: usize, end: usize) -> bool {
    static SCP: OnceLock<Regex> = OnceLock::new();
    let scp = SCP.get_or_init(|| {
        Regex::new(r"\A:[^\s\d:/][^\s:]*/\S").expect("a pattern this module wrote")
    });
    let after = &text[end..];
    let ssh = text[..start].ends_with("ssh://") && after.starts_with('/') && after.len() > 1;
    scp.is_match(after) || ssh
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

/// `text` with its escapes decoded, when it has one: its `%XX` escapes, then its character
/// escapes.
fn unescaped(text: &str) -> Option<String> {
    let percent = percent_decoded(text);
    let characters = characters_unescaped(percent.as_deref().unwrap_or(text));
    characters.or(percent)
}

/// `text` with its character escapes decoded, when it has one: a JSON or JavaScript `\uXXXX`
/// and an HTML entity, numeric (`&#64;`, `&#x40;`) or one of the few named ones an address or
/// a URL hides behind.
fn characters_unescaped(text: &str) -> Option<String> {
    static ONCE: OnceLock<Regex> = OnceLock::new();
    let escape = ONCE.get_or_init(|| {
        Regex::new(concat!(
            r"\\u(?P<u>[0-9A-Fa-f]{4})|&#(?P<dec>[0-9]{1,7});|&#[xX](?P<hex>[0-9A-Fa-f]{1,6});",
            r"|&(?P<name>commat|amp|quest|equals|colon|sol|period|lt|gt|quot|apos);",
        ))
        .expect("a pattern this module wrote")
    });
    if !escape.is_match(text) {
        return None;
    }
    let out = escape.replace_all(text, |caps: &regex::Captures<'_>| {
        let code = if let Some(u) = caps.name("u") {
            u32::from_str_radix(u.as_str(), 16).ok()
        } else if let Some(dec) = caps.name("dec") {
            dec.as_str().parse().ok()
        } else if let Some(hex) = caps.name("hex") {
            u32::from_str_radix(hex.as_str(), 16).ok()
        } else {
            let named = match &caps["name"] {
                "commat" => '@',
                "amp" => '&',
                "quest" => '?',
                "equals" => '=',
                "colon" => ':',
                "sol" => '/',
                "period" => '.',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                _ => '\'',
            };
            Some(u32::from(named))
        };
        code.and_then(char::from_u32)
            .unwrap_or(char::REPLACEMENT_CHARACTER)
            .to_string()
    });
    Some(out.into_owned())
}

/// What a run of base64 or hex in `text` decodes to.
struct Decoded {
    text: String,
    /// Whether it reads as text: only then is it decoded further.
    is_text: bool,
}

/// Bytes as text, with NULs dropped (so UTF-16's ASCII reads), and whether it reads as text: at
/// least three in four of its characters printable. A decoding of what was never base64 or hex
/// (a word, a SHA) reads as noise, and decoding it further would only multiply the noise.
fn decoded(bytes: &[u8]) -> Decoded {
    let text = String::from_utf8_lossy(bytes).replace('\0', "");
    let all = text.chars().count();
    let printable = text
        .chars()
        .filter(|c| {
            *c != char::REPLACEMENT_CHARACTER
                && (!c.is_control() || matches!(c, '\n' | '\r' | '\t'))
        })
        .count();
    Decoded {
        is_text: all > 0 && printable * 4 >= all * 3,
        text,
    }
}

/// What each run of base64 or hex in `text` decodes to.
///
/// Base64 is read in either alphabet, padded or not, at each of the four offsets a run may start
/// at (so `blob_`, `id-` or `refs/` before it, all characters of its alphabet, do not misalign
/// it), and split at `/`, `-` and `_` too (so a run that mixes the two alphabets is read). A
/// text is read again with what wraps lines taken out, so base64 wrapped across lines (60
/// columns in GitHub's contents API, 76 in MIME) is read whole: blanks, a literal `\n`, `\r` or
/// `\t` (a JSON string's escape, in text that is not JSON), a source file's `" +` between quoted
/// lines, and a mail's `>` quote marks. Hex is read at both offsets, and as pairs joined by `:`.
fn decodings(text: &str) -> Vec<Decoded> {
    static BASE64: OnceLock<Regex> = OnceLock::new();
    static HEX: OnceLock<Regex> = OnceLock::new();
    static HEX_PAIRS: OnceLock<Regex> = OnceLock::new();
    static WRAPS: OnceLock<Regex> = OnceLock::new();
    static ENGINES: OnceLock<[GeneralPurpose; 2]> = OnceLock::new();
    let base64 = BASE64.get_or_init(|| {
        Regex::new(r"[A-Za-z0-9+/_-]{8,}={0,2}").expect("a pattern this module wrote")
    });
    let hex =
        HEX.get_or_init(|| Regex::new(r"[0-9A-Fa-f]{16,}").expect("a pattern this module wrote"));
    let engines = ENGINES.get_or_init(|| {
        let config = GeneralPurposeConfig::new()
            .with_decode_padding_mode(DecodePaddingMode::Indifferent)
            .with_decode_allow_trailing_bits(true);
        [
            GeneralPurpose::new(&alphabet::STANDARD, config),
            GeneralPurpose::new(&alphabet::URL_SAFE, config),
        ]
    });
    let hex_pairs = HEX_PAIRS.get_or_init(|| {
        Regex::new(r"[0-9A-Fa-f]{2}(?::[0-9A-Fa-f]{2}){7,}").expect("a pattern this module wrote")
    });
    let wraps = WRAPS.get_or_init(|| {
        Regex::new(r#""[ \t]*\+\s*"|\\[nrt]|(?m:^[ \t]*>)|\s"#)
            .expect("a pattern this module wrote")
    });
    let joined: Option<String> = wraps
        .is_match(text)
        .then(|| wraps.replace_all(text, "").into_owned());
    let mut runs: Vec<&str> = Vec::new();
    for text in std::iter::once(text).chain(joined.as_deref()) {
        for run in base64.find_iter(text) {
            let run = run.as_str().trim_end_matches('=');
            runs.push(run);
            for separator in ['/', '-', '_'] {
                if run.contains(separator) {
                    runs.extend(run.split(separator).filter(|piece| piece.len() >= 8));
                }
            }
        }
    }
    runs.sort_unstable();
    runs.dedup();
    let mut out: Vec<Decoded> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut keep = |bytes: Vec<u8>, out: &mut Vec<Decoded>| {
        if seen.insert(bytes.clone()) {
            out.push(decoded(&bytes));
        }
    };
    for run in runs {
        for offset in 0..4 {
            let Some(part) = run.get(offset..).filter(|part| part.len() >= 8) else {
                continue;
            };
            // A length that leaves a lone sixth bit cannot be whole: its last character is read
            // as the start of the next text.
            let whole = if part.len() % 4 == 1 {
                &part[..part.len() - 1]
            } else {
                part
            };
            if let Some(bytes) = engines.iter().find_map(|engine| engine.decode(whole).ok()) {
                keep(bytes, &mut out);
            }
        }
    }
    for run in hex.find_iter(text) {
        for offset in 0..2 {
            keep(hex_bytes(&run.as_str()[offset..]), &mut out);
        }
    }
    for run in hex_pairs.find_iter(text) {
        keep(hex_bytes(&run.as_str().replace(':', "")), &mut out);
    }
    out
}

/// The bytes a run of hex digits spells, two digits to a byte.
fn hex_bytes(hex: &str) -> Vec<u8> {
    hex.as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .filter_map(|pair| {
            std::str::from_utf8(pair)
                .ok()
                .and_then(|pair| u8::from_str_radix(pair, 16).ok())
        })
        .collect()
}

/// A file's text as a JSON document, held to [`check`], with a duplicate key refused (its first
/// value is in the text and not in the parsed document).
fn check_text(text: &str, token: Option<&str>) -> Result<Value, Refusal> {
    let value = match parse(text) {
        Parsed::Json(value) => value,
        Parsed::DuplicateKey => return Err(refusal("", Why::DuplicateKey)),
        Parsed::NotJson => return Err(refusal("", Why::NotJson)),
    };
    check(&value, token)?;
    Ok(value)
}

/// Reads a capture's file: a duplicate key refused, the check over the document, then the shape,
/// with any field or header it does not know refused.
///
/// # Errors
///
/// What [`check`] refuses, text that is not JSON or holds a duplicate key, or a document not in
/// a capture's shape.
pub fn check_capture_text(text: &str, token: Option<&str>) -> Result<Capture, Refusal> {
    let value = check_text(text, token)?;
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
    /// The transcript the nightly uploads, as its file holds it, only when it passes [`check`]
    /// with the nightly's own `token`: the nightly always has it, so it is never left out.
    ///
    /// # Errors
    ///
    /// What [`check`] refuses, or a header outside [`HEADERS`].
    pub fn to_checked_json(&self, token: &str) -> Result<String, Refusal> {
        self.written(Some(token))
    }

    /// The capture bless writes, as its file holds it, only when it passes [`check`]. Bless
    /// runs from a transcript, without the nightly's token; the transcript was checked with it.
    ///
    /// # Errors
    ///
    /// What [`check`] refuses, or a header outside [`HEADERS`].
    pub fn to_blessed_json(&self) -> Result<String, Refusal> {
        self.written(None)
    }

    fn written(&self, token: Option<&str>) -> Result<String, Refusal> {
        let value = json!({
            "captured": self.captured.value(),
            "steps": self.steps.iter().map(Step::value).collect::<Vec<_>>(),
        });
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
/// [`RECORDINGS`] is held to [`check`]. Among the recordings only the suite's code (`.rs`) and
/// its notes (`.md`) are passed over; a file of any other kind there or among the captures is
/// refused, and so is a corpus that is missing or holds no file, since a corpus that moved would
/// otherwise be checked as empty.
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
        let found = files(&root.join(corpus));
        if found.is_empty() {
            checked
                .refused
                .push(format!("{corpus}: missing, or holds no file"));
        }
        for path in found {
            let name = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("");
            let json = extension == "json";
            let readme = path.file_name().is_some_and(|f| f == "README.md");
            if corpus == RECORDINGS && matches!(extension, "rs" | "md") {
                // The suite's code and notes sit beside its recordings.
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
            } else if corpus == CAPTURES && json {
                check_capture_text(&text, None).map(|_| ())
            } else if corpus == CAPTURES {
                Err(refusal(
                    "",
                    Why::Shape("a file that is neither a capture nor its README.md".into()),
                ))
            } else if corpus == RECORDINGS && !json {
                Err(refusal(
                    "",
                    Why::Shape("a file that is neither a recording nor the suite's code".into()),
                ))
            } else {
                check_text(&text, None).map(|_| ())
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
