// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What `op` said of a write it refused, with everything a person wrote in the item masked.**
//! purlis read the item and gave `op` the new value, so it knows what could be echoed; what a
//! failed read says is another matter, and is never shown.

use std::collections::HashSet;

use serde_json::{Map, Value};

use crate::secrets::Zeroizing;
use crate::secrets::wipe::Wiped;
use crate::tui::Markup;

/// What stands for a value, however long it was.
const MASK: &str = "***";

/// How much of a value in a row is one: `op` may cut a value short or break it over lines.
const PART: usize = 8;

/// The most lines of `op`'s shown, and the most characters of each.
const MOST_LINES: usize = 4;
const MOST_CHARS: usize = 200;

/// The keys, anywhere in an item, whose words are 1Password's own or a name purlis says itself.
/// Any other may hold what a person wrote: a one-time password's code, a URL's password, or the
/// passwords a field held before.
const NOT_WRITTEN: [&str; 5] = ["id", "type", "purpose", "reference", "size"];

/// The same of the item itself.
const NOT_WRITTEN_OF_THE_ITEM: [&str; 6] = [
    "category",
    "vault",
    "version",
    "created_at",
    "updated_at",
    "last_edited_by",
];

/// What is masked in what `op` said: every spelling of what the item held **as it was read**,
/// before the write changed it, and of the new value.
pub(super) struct Hidden(Vec<Zeroizing<String>>);

impl Hidden {
    /// All a person wrote in `item`: its fields, title, URLs, sections, files, notes and tags.
    pub(super) fn of(item: &Map<String, Value>) -> Self {
        let mut out = Vec::new();
        for (key, value) in written(item) {
            if !NOT_WRITTEN_OF_THE_ITEM.contains(&key.as_str()) {
                spell(value, &mut out);
            }
        }
        Self(out)
    }

    /// And `value`, which the write puts there.
    pub(super) fn and(mut self, value: &str) -> Self {
        spell(&Wiped(Value::String(value.to_owned())), &mut self.0);
        self
    }
}

/// `stderr` as lines of a refusal, each led by `op said:`, with all of `hidden` masked, or the
/// line that says `op` gave no reason.
pub(super) fn op_said(stderr: &str, hidden: &Hidden) -> Vec<Markup> {
    let masked = masked(stderr, &hidden.0);
    let lines: Vec<Markup> = masked
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .take(MOST_LINES)
        .map(|line| {
            Markup::new()
                .own("  op said: ")
                .then(Markup::new().text(line).shortened(MOST_CHARS))
        })
        .collect();
    if lines.is_empty() {
        return vec![Markup::new().own("  `op` gave no reason.")];
    }
    lines
}

/// The entries of `map` that may hold what a person wrote. A label that is also the id is a
/// name: a built-in field's (`password`), or the key purlis made the field for.
fn written(map: &Map<String, Value>) -> impl Iterator<Item = (&String, &Value)> {
    map.iter().filter(move |(key, value)| {
        !NOT_WRITTEN.contains(&key.as_str())
            && !(key.as_str() == "label" && map.get("id") == Some(*value))
    })
}

/// Every way `value` may be spelled in what `op` says: as it is, each line of it, as JSON writes
/// it, Go's `<`, `>` and `&` included, and the user and the password of each URL in it.
fn spell(value: &Value, out: &mut Vec<Zeroizing<String>>) {
    match value {
        Value::String(text) => {
            // Between the quotes: with every letter past ASCII escaped, and with none.
            let inside = |json: String| {
                let json = Zeroizing::new(json);
                Zeroizing::new(
                    json.get(1..json.len().saturating_sub(1))
                        .unwrap_or_default()
                        .to_owned(),
                )
            };
            let ascii = inside(crate::pyjson::dumps(value, None, ", ", ": "));
            let json = inside(serde_json::to_string(value).unwrap_or_default());
            for spelled in [&ascii, &json] {
                out.push(Zeroizing::new(
                    spelled
                        .replace('<', "\\u003c")
                        .replace('>', "\\u003e")
                        .replace('&', "\\u0026"),
                ));
            }
            out.extend([ascii, json]);
            out.extend(
                text.lines()
                    .map(|line| Zeroizing::new(line.trim().to_owned())),
            );
            out.push(Zeroizing::new(text.clone()));
            // `user:password@` of each URL. A part holds no `://`, so this goes one deep.
            for after in text.split("://").skip(1) {
                let ends = |c: char| matches!(c, '/' | '?' | '#') || c.is_whitespace();
                let authority = after.split(ends).next().unwrap_or_default();
                if let Some((login, _)) = authority.rsplit_once('@') {
                    let (user, password) = login.split_once(':').unwrap_or((login, ""));
                    for part in [user, password] {
                        spell(&Wiped(Value::String(part.to_owned())), out);
                    }
                }
            }
        }
        Value::Number(number) => out.push(Zeroizing::new(number.to_string())),
        Value::Array(items) => items.iter().for_each(|one| spell(one, out)),
        Value::Object(map) => written(map).for_each(|(_, one)| spell(one, out)),
        Value::Null | Value::Bool(_) => {}
    }
}

/// `text` with each run that is a value, or [`PART`] bytes or more of one, as one [`MASK`].
fn masked(text: &str, values: &[Zeroizing<String>]) -> String {
    let bytes = text.as_bytes();
    let mut hidden = vec![false; bytes.len()];
    for value in values.iter().filter(|value| !value.is_empty()) {
        let part = value.len().min(PART);
        let parts: HashSet<&[u8]> = value.as_bytes().windows(part).collect();
        for (at, seen) in bytes.windows(part).enumerate() {
            if parts.contains(seen) {
                hidden[at..at + part].fill(true);
            }
        }
    }
    let mut out = String::new();
    let mut in_a_mask = false;
    for (at, one) in text.char_indices() {
        let hide = hidden[at..at + one.len_utf8()].contains(&true);
        if hide && !in_a_mask {
            out.push_str(MASK);
        } else if !hide {
            out.push(one);
        }
        in_a_mask = hide;
    }
    out
}
