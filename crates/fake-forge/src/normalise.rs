// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The normaliser (spec-verified-forge §4.1, A7a): what makes the real forge's answer and the
//! fake's comparable, and nothing more.
//!
//! - **URL hosts are kept**; only the owner and the repo are replaced, as `<owner>` and
//!   `<repo>`, so a fake that answers on another host is a difference.
//! - **Ids, node ids, gids and commit shas** are named `<id:n>`, `<node:n>` and `<sha:n>` in
//!   order of first appearance, across every step the one [`Normaliser`] reads (a scenario
//!   run's), so "the commit step 2 pushed" is the same name in step 4. A document is read with
//!   each object's keys in sorted order, and each list in the order it came, after the sets the
//!   scenario declares are sorted. A number and a string of digits are two kinds (`<id:n>` and
//!   `<id-string:n>`): the number `41` and the string `"41"` differ.
//! - **Only the sets the scenario declares are sorted** ([`Set`]), by a natural key the step
//!   names, and **never by a value that is about to be renamed**: a key that is an id, a node id
//!   or a sha is refused ([`SetError::KeyIsRenamed`]), because sorting by it would order the two
//!   sides by values that differ by construction. Sorting happens before any renaming, so an id
//!   that appears ahead of a set (the request's own) is named first and the set's items after
//!   it, in their sorted order. Every other list keeps the order the forge gave: a different
//!   order of an undeclared list is a difference.
//! - **Every timestamp is `<time>`**.
//! - **Headers** are kept from the allowlist ([`crate::scrub::HEADERS`]) only; `Link` is read as
//!   its relations, in the order of their `rel`, with each URL normalised. A value with anything
//!   the relations' shape (`<url>; rel="x"`) does not read is kept whole, never read in part.

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::sync::OnceLock;

use regex::Regex;
use serde_json::{Map, Value};

use crate::scrub::HEADERS;

/// A set a scenario declares: the list at `at` (dotted keys, `[]` for every item of a list; empty
/// for a body that is the list) is read in the order of the natural key `by` (dotted keys) in each
/// item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Set {
    pub at: String,
    pub by: String,
}

/// Why a declared set cannot be sorted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetError {
    /// The key is an id, a node id or a sha (by its name, or by what it holds): the order would
    /// follow values that are renamed.
    KeyIsRenamed(String),
    /// Nothing at the path, or not a list: the path.
    NotAList(String),
    /// An item without the key: where, and the key.
    NoKey(String, String),
}

impl std::fmt::Display for SetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::KeyIsRenamed(key) => write!(
                f,
                "a set is sorted by `{key}`, which is an id, a node id or a sha: name a field that \
                 holds a name, a title or a number"
            ),
            Self::NotAList(at) => write!(f, "the declared set `{at}` is not a list in the body"),
            Self::NoKey(at, key) => write!(f, "{at} has no `{key}` to sort the set by"),
        }
    }
}

impl std::error::Error for SetError {}

fn re(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).expect("the pattern is valid"))
}

fn marks() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    re(
        &R,
        r"(?P<time>\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d+)?(?:Z|[+-]\d{2}:\d{2})?)|(?P<sha>\b[0-9a-f]{40}\b)|repositories/(?P<repo>\d+)",
    )
}

fn node_shape(text: &str) -> bool {
    static R: OnceLock<Regex> = OnceLock::new();
    text.starts_with("gid://") || re(&R, r"^[A-Z]{1,6}_kw[A-Za-z0-9_-]{4,}$").is_match(text)
}

fn sha_shape(text: &str) -> bool {
    static R: OnceLock<Regex> = OnceLock::new();
    re(&R, r"^[0-9a-f]{40}$").is_match(text)
}

/// A key whose number is an id.
fn id_key(key: &str) -> bool {
    key == "id"
        || key.ends_with("_id") && !node_key(key)
        || key.ends_with("Id") && !node_key(key)
        || key == "database_id"
}

/// A key whose string is a node id.
fn node_key(key: &str) -> bool {
    key == "node_id" || key == "nodeId" || key.ends_with("_node_id") || key.ends_with("NodeId")
}

/// A key a set must not be sorted by.
fn renamed_key(key: &str) -> bool {
    let last = key.rsplit('.').next().unwrap_or(key);
    id_key(last)
        || node_key(last)
        || matches!(last, "sha" | "oid" | "gid")
        || last.ends_with("_sha")
}

/// Names in the order they first appear: `<kind:n>`.
#[derive(Default)]
struct Names(Vec<String>);

impl Names {
    fn name(&mut self, kind: &str, value: &str) -> String {
        let at = match self.0.iter().position(|v| v == value) {
            Some(at) => at,
            None => {
                self.0.push(value.to_owned());
                self.0.len() - 1
            }
        };
        format!("<{kind}:{}>", at + 1)
    }
}

/// One scenario run's normaliser: one per side, fresh at the start of the run.
pub struct Normaliser {
    owner: String,
    repo: String,
    run: Option<String>,
    ids: Names,
    id_strings: Names,
    nodes: Names,
    shas: Names,
}

impl Normaliser {
    /// A normaliser for a side whose repo is `owner/repo`.
    #[must_use]
    pub fn new(owner: &str, repo: &str) -> Self {
        Self {
            owner: owner.to_owned(),
            repo: repo.to_owned(),
            run: None,
            ids: Names::default(),
            id_strings: Names::default(),
            nodes: Names::default(),
            shas: Names::default(),
        }
    }

    /// The id of the run this side is part of, which the branches it makes name
    /// (`live/<run>/…`): read as `<run>`, so two nights' transcripts read the same.
    #[must_use]
    pub fn run(mut self, id: &str) -> Self {
        self.run = Some(id.to_owned());
        self
    }

    /// `body` with each of the `sets` sorted, then every id, node id, sha, timestamp, owner and
    /// repo named.
    ///
    /// # Errors
    ///
    /// A declared set that cannot be sorted.
    pub fn body(&mut self, body: &Value, sets: &[Set]) -> Result<Value, SetError> {
        let mut body = body.clone();
        for set in sets {
            sort(&mut body, set)?;
        }
        Ok(self.walk(&body, None))
    }

    /// The headers of `headers` the allowlist keeps, by their canonical names, their values read.
    pub fn headers(&mut self, headers: &[(String, String)]) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        for (name, value) in headers {
            let Some(kept) = HEADERS.iter().find(|kept| kept.eq_ignore_ascii_case(name)) else {
                continue;
            };
            let value = if *kept == "Link" {
                self.link(value)
            } else {
                self.text(value)
            };
            out.insert((*kept).to_owned(), value);
        }
        out
    }

    fn link(&mut self, value: &str) -> String {
        static R: OnceLock<Regex> = OnceLock::new();
        let mut relations: Vec<(String, String)> = re(&R, r#"<([^>]*)>\s*;\s*rel="([^"]*)""#)
            .captures_iter(value)
            .map(|c| (c[2].to_owned(), c[1].to_owned()))
            .collect();
        // Anything the pattern does not read (another parameter, a relation without its `rel`) is
        // kept raw: a relation dropped here would be a difference no transcript could show.
        let rest = re(&R, r#"<([^>]*)>\s*;\s*rel="([^"]*)""#).replace_all(value, "");
        let unread = rest.chars().any(|c| !c.is_whitespace() && c != ',');
        if relations.is_empty() || unread {
            return self.text(value);
        }
        relations.sort();
        relations
            .into_iter()
            .map(|(rel, url)| format!("<{}>; rel=\"{rel}\"", self.text(&url)))
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn walk(&mut self, value: &Value, key: Option<&str>) -> Value {
        match value {
            Value::Object(map) => {
                // By key, whatever order the document came in: the order a forge writes an object's
                // keys is not part of its answer, and it must not decide which id is `<id:1>`.
                let mut keys: Vec<&String> = map.keys().collect();
                keys.sort();
                let mut out = Map::new();
                for k in keys {
                    out.insert(k.clone(), self.walk(&map[k], Some(k)));
                }
                Value::Object(out)
            }
            Value::Array(items) => Value::Array(items.iter().map(|v| self.walk(v, key)).collect()),
            Value::Number(n) if key.is_some_and(id_key) => {
                Value::String(self.ids.name("id", &n.to_string()))
            }
            Value::String(s) => Value::String(self.string(s, key)),
            other => other.clone(),
        }
    }

    fn string(&mut self, text: &str, key: Option<&str>) -> String {
        let digits = !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
        match key {
            Some(k) if node_key(k) => self.nodes.name("node", text),
            // A number and a string of digits are two kinds: the forge that moves an id from the
            // one to the other has changed its answer.
            Some("id") if digits => self.id_strings.name("id-string", text),
            Some("id") => self.nodes.name("node", text),
            Some(k) if id_key(k) && digits => self.id_strings.name("id-string", text),
            _ if node_shape(text) => self.nodes.name("node", text),
            _ => self.text(text),
        }
    }

    /// A string with its owner, repo, timestamps, shas and repository ids named.
    fn text(&mut self, text: &str) -> String {
        let text = replace_word(
            text,
            &format!("{}/{}", self.owner, self.repo),
            "<owner>/<repo>",
        );
        let text = replace_word(&text, &self.owner, "<owner>");
        let text = match &self.run {
            Some(run) => replace_word(&text, run, "<run>"),
            None => text,
        };
        let mut out = String::with_capacity(text.len());
        let mut at = 0;
        for found in marks().captures_iter(&text) {
            let whole = found.get(0).expect("a match has a whole");
            out.push_str(&text[at..whole.start()]);
            if found.name("time").is_some() {
                out.push_str("<time>");
            } else if let Some(sha) = found.name("sha") {
                out.push_str(&self.shas.name("sha", sha.as_str()));
            } else if let Some(id) = found.name("repo") {
                out.push_str("repositories/");
                out.push_str(&self.ids.name("id", id.as_str()));
            }
            at = whole.end();
        }
        out.push_str(&text[at..]);
        out
    }
}

/// `text` with each whole-word, case-insensitive `needle` replaced: a name that only contains it
/// (`acmecorp`, `my-acme`) is another name. A percent escape just before it (`live%2F4242`, as a
/// `Link` header's URL spells a branch) ends the word before, as the `/` it stands for would.
fn replace_word(text: &str, needle: &str, with: &str) -> String {
    if needle.is_empty() {
        return text.to_owned();
    }
    let part = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b == b'-';
    let (lower, find) = (text.to_ascii_lowercase(), needle.to_ascii_lowercase());
    let bytes = text.as_bytes();
    let escape_before = |start: usize| {
        start >= 3
            && bytes[start - 3] == b'%'
            && bytes[start - 2].is_ascii_hexdigit()
            && bytes[start - 1].is_ascii_hexdigit()
    };
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while let Some(i) = lower[at..].find(&find) {
        let (start, end) = (at + i, at + i + find.len());
        let before = start == 0 || !part(bytes[start - 1]) || escape_before(start);
        let after = end == bytes.len() || !part(bytes[end]);
        out.push_str(&text[at..start]);
        out.push_str(if before && after {
            with
        } else {
            &text[start..end]
        });
        at = end;
    }
    out.push_str(&text[at..]);
    out
}

/// Sorts the list `set` names.
fn sort(body: &mut Value, set: &Set) -> Result<(), SetError> {
    if renamed_key(&set.by) {
        return Err(SetError::KeyIsRenamed(set.by.clone()));
    }
    let segments: Vec<&str> = if set.at.is_empty() {
        Vec::new()
    } else {
        set.at.split('.').collect()
    };
    sort_at(body, &segments, set, &set.at)
}

fn sort_at(at: &mut Value, segments: &[&str], set: &Set, place: &str) -> Result<(), SetError> {
    let not_a_list = || SetError::NotAList(set.at.clone());
    let Some((first, rest)) = segments.split_first() else {
        let list = at.as_array_mut().ok_or_else(not_a_list)?;
        return sort_list(list, set, place);
    };
    let (name, each) = match first.strip_suffix("[]") {
        Some(name) => (name, true),
        None => (*first, false),
    };
    let next = at.get_mut(name).ok_or_else(not_a_list)?;
    if each {
        for item in next.as_array_mut().ok_or_else(not_a_list)? {
            sort_at(item, rest, set, place)?;
        }
        Ok(())
    } else {
        sort_at(next, rest, set, place)
    }
}

fn sort_list(list: &mut [Value], set: &Set, place: &str) -> Result<(), SetError> {
    let mut keyed = Vec::with_capacity(list.len());
    for (n, item) in list.iter().enumerate() {
        let mut found = Some(item);
        for part in set.by.split('.') {
            found = found.and_then(|v| v.get(part));
        }
        let key = match found {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Number(n)) => n.to_string(),
            _ => return Err(SetError::NoKey(format!("{place}[{n}]"), set.by.clone())),
        };
        if sha_shape(&key) || node_shape(&key) {
            return Err(SetError::KeyIsRenamed(set.by.clone()));
        }
        keyed.push((key, item.clone()));
    }
    keyed.sort_by(|a, b| natural(&a.0, &b.0));
    for (slot, (_, item)) in list.iter_mut().zip(keyed) {
        *slot = item;
    }
    Ok(())
}

/// Digit runs compare as numbers, the rest as text: `item 2` before `item 10`.
fn natural(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a.as_bytes(), b.as_bytes());
    loop {
        match (a.first(), b.first()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let run = |s: &[u8]| s.iter().take_while(|c| c.is_ascii_digit()).count();
                let (ra, rb) = (run(a), run(b));
                let (da, db) = (trim_zeros(&a[..ra]), trim_zeros(&b[..rb]));
                let order = da.len().cmp(&db.len()).then_with(|| da.cmp(db));
                if order != Ordering::Equal {
                    return order;
                }
                (a, b) = (&a[ra..], &b[rb..]);
            }
            (Some(x), Some(y)) => {
                if x != y {
                    return x.cmp(y);
                }
                (a, b) = (&a[1..], &b[1..]);
            }
        }
    }
}

fn trim_zeros(digits: &[u8]) -> &[u8] {
    let zeros = digits.iter().take_while(|c| **c == b'0').count();
    &digits[zeros..]
}

#[cfg(test)]
mod tests;
