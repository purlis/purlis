// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A credential a program wrapped inside a column**, with something else beside it on each row:
//! a cell of a table, one of two boxes side by side. Its rows joined whole have the other column
//! between its parts, so each word is read on into the word under it instead.
//!
//! The word under it is the one that begins in the same column, or the first one in the same cell,
//! counted by the borders left of it. A part of a wrapped word is never longer than the part
//! above it, but where a program breaks after a `-` or where something stood before the first part.

use super::{Drawn, Found, token_shapes};
use crate::engine::Row;
use crate::secrets::forphone::{draws_a_box, is_a_mark, stands_at_a_words_edge};

/// The most bytes this looks through on one screen. Past it nothing can be said of the screen.
const MOST_BYTES: usize = 4 << 20;

/// A word of a row.
struct Word {
    text: String,
    /// Where in the text searched each of its bytes came from.
    from: Vec<usize>,
    /// The terminal's column it begins in, and how many borders stand left of it.
    column: u16,
    cell: usize,
}

/// How the word under a word is found.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Under {
    TheColumn,
    TheCell,
}

/// The words of each of `rows`, without what stands at a word's edges.
fn words_of(rows: &[Row], text: &str, drawn: &[Drawn]) -> Vec<Vec<Word>> {
    let mut words: Vec<Vec<Word>> = rows.iter().map(|_| Vec::new()).collect();
    let mut row = None;
    let mut cell = 0;
    let mut goes_on = false;
    for one in drawn {
        if row != Some(one.cell.0) {
            (row, cell, goes_on) = (Some(one.cell.0), 0, false);
        }
        let Some(c) = text[one.at.clone()]
            .chars()
            .next()
            .filter(|c| !is_a_mark(*c))
        else {
            continue;
        };
        if draws_a_box(c) || c == '|' {
            cell += 1;
            goes_on = false;
            continue;
        }
        // Inside a word it is a part of it, and at its end it is taken off below.
        if c.is_whitespace() || (!goes_on && stands_at_a_words_edge(c)) {
            goes_on = false;
            continue;
        }
        let words = &mut words[one.cell.0];
        if !goes_on {
            words.push(Word {
                text: String::new(),
                from: Vec::new(),
                column: rows[one.cell.0].cells[one.cell.1].column,
                cell,
            });
        }
        goes_on = true;
        if let Some(word) = words.last_mut() {
            word.text.push(c);
            word.from.extend(one.at.clone());
        }
    }
    for word in words.iter_mut().flatten() {
        let kept = word.text.trim_end_matches(stands_at_a_words_edge).len();
        word.text.truncate(kept);
        word.from.truncate(kept);
    }
    words
}

/// The word under `words[row][at]`, by its place in its row, where there is one.
fn under(words: &[Vec<Word>], row: usize, at: usize, by: Under) -> Option<usize> {
    let word = &words[row][at];
    let below = words.get(row + 1)?;
    match by {
        Under::TheColumn => below.iter().position(|one| one.column == word.column),
        // Only what ends its cell goes on in the next row's.
        Under::TheCell => (words[row]
            .get(at + 1)
            .is_none_or(|one| one.cell != word.cell))
        .then(|| below.iter().position(|one| one.cell == word.cell))
        .flatten(),
    }
}

/// **Each credential by its shape that a column of `rows` holds**, or `None` where there is more to
/// look through than [`MOST_BYTES`].
pub(super) fn shapes_in(rows: &[Row], text: &str, drawn: &[Drawn]) -> Option<Vec<Found>> {
    if !super::super::ON {
        return Some(Vec::new());
    }
    let words = words_of(rows, text, drawn);
    let mut found = Vec::new();
    let mut looked = 0;
    for row in 0..words.len() {
        for at in 0..words[row].len() {
            for by in [Under::TheColumn, Under::TheCell] {
                let Some((joined, from, ends)) = read_on(&words, row, at, by) else {
                    continue;
                };
                for end in ends {
                    looked += end;
                    if looked > MOST_BYTES {
                        return None;
                    }
                    found.extend(
                        token_shapes(&joined[..end])
                            .into_iter()
                            .map(|span| from[span].to_vec()),
                    );
                }
            }
        }
    }
    Some(found)
}

/// The word `words[row][at]` and those under it as one, where each byte of it came from, and where
/// each part but the first ends. `None` where nothing goes on from it, or it begins no credential.
fn read_on(
    words: &[Vec<Word>],
    mut row: usize,
    mut at: usize,
    by: Under,
) -> Option<(String, Vec<usize>, Vec<usize>)> {
    let first = &words[row][at];
    let mut joined = first.text.clone();
    let mut from = first.from.clone();
    let mut ends = Vec::new();
    // Something before it in its cell leaves its first part shorter than the rest.
    let mut any_length = by == Under::TheCell
        && at
            .checked_sub(1)
            .is_some_and(|before| words[row][before].cell == first.cell);
    while let Some(next) = under(words, row, at, by) {
        let (above, below) = (&words[row][at], &words[row + 1][next]);
        any_length |= above.text.ends_with('-');
        if !super::is_token_body(&below.text)
            || (!any_length && below.text.len() > above.text.len())
        {
            break;
        }
        joined.push_str(&below.text);
        from.extend(&below.from);
        ends.push(joined.len());
        if ends.len() == 1 && !crate::secretshape::begins_a_key(&joined) && !joined.contains("eyJ")
        {
            return None;
        }
        // A shorter part is the last one.
        let last = !any_length && below.text.len() < above.text.len();
        if last && !below.text.ends_with('-') {
            break;
        }
        any_length = false;
        (row, at) = (row + 1, next);
    }
    (!ends.is_empty()).then_some((joined, from, ends))
}
