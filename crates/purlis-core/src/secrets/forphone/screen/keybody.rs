// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Rows that look like the body of a private key**, where neither its first line nor its last
//! is in what is read: a pager one page down, a part of a file, a hunk of a diff.
//!
//! A key's body is lines of base64, each as long as the one before it, and a last one that may be
//! shorter. No one line of it has a shape, but [`FEWEST`] of them together do: ordinary text has
//! no such run. A certificate's body is the same to look at, and is taken for a key's.
//!
//! What stands beside a line is passed over: a border, a diff's marker, a line's number, quotes.
//! A line a program broke over a few rows for a narrow pane is read as one ([`a_line_at`]), as
//! one the terminal wrapped always is.

use std::ops::{Range, RangeInclusive};
use std::sync::LazyLock;

use regex::Regex;

use super::super::draws_nothing;
use crate::engine::Row;

/// How long a line of a key's body is: 64 in PEM, 70 in OpenSSH's, and up to 76 in others.
const WIDTHS: RangeInclusive<usize> = 60..=76;

/// The fewest lines together that are taken for a key's body, its shorter last one counted.
const FEWEST: usize = 3;

/// The most rows one line of a key is looked for over, and the fewest characters each of them
/// holds but the last.
const MOST_PARTS: usize = 4;
const NARROWEST: usize = 20;

/// A stretch of base64, with the padding it may end with.
static WORD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[A-Za-z0-9+/]+={0,2}").expect("a pattern this module wrote"));

/// One line of the text: the rows it is drawn on, and the base64 in it.
struct Line {
    rows: Range<usize>,
    words: Vec<String>,
    /// Its longest word, where nothing else on the line holds a letter.
    alone: Option<String>,
}

impl Line {
    fn of(rows: Range<usize>, text: &str) -> Self {
        let words: Vec<Range<usize>> = WORD.find_iter(text).map(|word| word.range()).collect();
        let alone = words
            .iter()
            .max_by_key(|word| word.len())
            .filter(|word| {
                let beside = [&text[..word.start], &text[word.end..]];
                !beside
                    .iter()
                    .any(|part| part.chars().any(char::is_alphabetic))
            })
            .map(|word| text[word.clone()].to_owned());
        Self {
            rows,
            words: words
                .into_iter()
                .map(|word| text[word].to_owned())
                .collect(),
            alone,
        }
    }
}

/// The lines of `rows`, a row the terminal wrapped and the next as one.
fn lines_of(rows: &[Row]) -> Vec<Line> {
    let mut lines = Vec::new();
    let mut text = String::new();
    let mut first = 0;
    for (at, row) in rows.iter().enumerate() {
        text.extend(
            row.cells
                .iter()
                .map(|cell| cell.c)
                .filter(|one| !draws_nothing(*one)),
        );
        if !row.wraps || at + 1 == rows.len() {
            lines.push(Line::of(first..at + 1, &text));
            text.clear();
            first = at + 1;
        }
    }
    lines
}

/// A line of a key `width` characters long that begins on `lines[at]`, and how many of `lines` it
/// takes: a word of one line, or the only word of each of a few lines together. A diff's `+` is a
/// character of base64 too, so it may stand before the word.
fn a_line_at(lines: &[Line], at: usize, width: usize) -> Option<(usize, String)> {
    let whole = lines
        .get(at)?
        .words
        .iter()
        .find(|word| word.len() == width || (word.starts_with('+') && word.len() == width + 1));
    if let Some(word) = whole {
        return Some((1, word.clone()));
    }
    let mut held = String::new();
    for (count, line) in lines[at..].iter().take(MOST_PARTS).enumerate() {
        let part = line.alone.as_deref()?;
        held.push_str(part);
        if held.len() == width {
            return Some((count + 1, held));
        }
        if held.len() > width || part.len() < NARROWEST {
            return None;
        }
    }
    None
}

/// Whether `text` is as mixed as a key's bytes are: letters of both cases and digits, and no more
/// slashes than chance puts there. A path, a rule and a digest in hex are not.
fn is_mixed(text: &str) -> bool {
    let holds = |one: fn(&u8) -> bool| text.as_bytes().iter().any(one);
    let slashes = text.bytes().filter(|byte| *byte == b'/').count();
    holds(u8::is_ascii_uppercase)
        && holds(u8::is_ascii_lowercase)
        && holds(u8::is_ascii_digit)
        && slashes * 16 <= text.len()
}

/// **Each run of `rows` that looks like a key's body**, by its rows.
pub(super) fn runs(rows: &[Row]) -> Vec<Range<usize>> {
    if !super::super::ON {
        return Vec::new();
    }
    let lines = lines_of(rows);
    let mut found = Vec::new();
    for width in WIDTHS {
        let mut at = 0;
        while at < lines.len() {
            let mut held = String::new();
            let mut count = 0;
            let mut end = at;
            while let Some((took, line)) = a_line_at(&lines, end, width) {
                held.push_str(&line);
                count += 1;
                end += took;
            }
            let last = lines.get(end).and_then(|line| line.alone.as_deref());
            if count > 0 && last.is_some_and(|last| last.len() < width && last.len() % 4 == 0) {
                count += 1;
                end += 1;
            }
            if count >= FEWEST && is_mixed(&held) {
                found.push(lines[at].rows.start..lines[end - 1].rows.end);
                at = end;
            } else {
                at += 1;
            }
        }
    }
    found
}
