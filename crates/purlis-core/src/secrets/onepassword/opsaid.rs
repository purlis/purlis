// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What `op` said of a write it refused, with every value of the item masked.** purlis gave
//! `op` those values, so it knows each one that could be echoed; what a read prints is another
//! matter, and is never shown.

use std::collections::HashSet;

use serde_json::{Map, Value};

use crate::secrets::Zeroizing;
use crate::tui::Markup;

/// What stands for a value, however long it was.
const MASK: &str = "***";

/// How much of a value in a row is one: `op` may cut a value short or break it over lines.
const PART: usize = 8;

/// The most lines of `op`'s shown, and the most characters of each.
const MOST_LINES: usize = 4;
const MOST_CHARS: usize = 200;

/// The keys of a field whose words are its name and its shape. Any other may hold a value: a
/// one-time password's code, or the passwords the field held before.
const NOT_VALUES: [&str; 6] = ["id", "label", "type", "purpose", "section", "reference"];

/// `stderr` as lines of a refusal, each led by `op said:`, with every value of `item` masked, or
/// the line that says `op` gave no reason.
pub(super) fn op_said(stderr: &str, item: &Map<String, Value>) -> Vec<Markup> {
    let masked = masked(stderr, &spellings(item));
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

/// Every way a value of `item` may be spelled in what `op` says: as it is, each line of it, and
/// as JSON writes it, Go's `<`, `>` and `&` included.
fn spellings(item: &Map<String, Value>) -> Vec<Zeroizing<String>> {
    let mut out = Vec::new();
    let fields = item.get("fields").and_then(Value::as_array);
    for field in fields.into_iter().flatten().filter_map(Value::as_object) {
        for (key, value) in field {
            if !NOT_VALUES.contains(&key.as_str()) {
                spell(value, &mut out);
            }
        }
    }
    out
}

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
        }
        Value::Number(number) => out.push(Zeroizing::new(number.to_string())),
        Value::Array(items) => items.iter().for_each(|one| spell(one, out)),
        Value::Object(map) => map.values().for_each(|one| spell(one, out)),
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
