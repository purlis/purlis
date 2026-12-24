// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A terminal's screen as a paired phone is shown it** (#9918, ADR 0139 §2): lines of text,
//! searched as a whole, each row in doubt hidden and the others shown.
//!
//! **The cells are masked, never the bytes that drew them.** The terminal has already applied
//! every colour, cursor move and overwrite, so a value drawn in any order stands in its cells as
//! it reads. Rows the terminal wrapped are one line again before the masks look, a cell drawn as
//! hidden is searched and shown as a blank, and a character that draws nothing is left out.
//!
//! **Then what a mask of lines would miss is looked for**, over the text as it is and with its
//! line ends, edges, boxes and combining marks taken out ([`super::squeezed`]): a value a program
//! wrapped by hand, and any [`PIECE`](crate::secrets::seen::PIECE) bytes of one, drawn in part or
//! cut by an edge. A credential's shape is looked for from the start of each row as well
//! ([`shapes_over_rows`]), since a shape is known by where it begins, and the row above says
//! nothing of that, and down each column ([`columns`]), where something else stands beside it.
//! **A row that holds anything found there that no mask hides is hidden whole**, and so is each
//! row of a private key, from its first line to its last or to the edge of what is read, and each
//! row that looks like a key's body where neither line is there ([`keybody`]). A row that holds a
//! control character is hidden whole too, and so are the rows beside a row in doubt that may be
//! more of what stands on it ([`more_of_it`]). What is left is
//! then looked at again as though those rows were blank, until nothing more is found. Nothing is
//! shown where that has no end, or where a value read could not be remembered.
//!
//! What is sent is cut from the masked rows alone, the history's and the screen's masked
//! together.

use std::ops::Range;
use std::sync::OnceLock;
use std::time::Instant;

use regex::Regex;

use crate::engine::{Grid, Row};

use super::spelled::is_past;
use super::{
    MASK, Masks, Process, draws_nothing, keys, squeezed, squeezed_by, stands_at_a_words_edge,
    to_mask_by_line,
};

mod columns;
mod keybody;

/// The most rows of a screen a phone is shown.
pub const MOST_ROWS: u16 = 200;
/// The most columns of a screen a phone is shown.
pub const MOST_COLUMNS: u16 = 500;
/// The most bytes of text a screen, or a page of history, is.
pub const MOST_TEXT_BYTES: usize = 64 * 1024;

/// The most bytes a credential's shape is followed over from the row it begins on, and the most
/// rows, unless the rows after them look like the same credential's ([`is_token_body`]).
const SHAPE_BYTES: usize = 4096;
const SHAPE_ROWS: usize = 16;

/// Where in the text searched each byte of something found came from.
type Found = Vec<usize>;

/// Each JSON web token in `text`, its signature with it: no mask of a text has a rule for one.
fn web_tokens(text: &str) -> Vec<Range<usize>> {
    static TOKEN: OnceLock<Regex> = OnceLock::new();
    TOKEN
        .get_or_init(|| {
            Regex::new(r"eyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}(?:\.[A-Za-z0-9_-]*)*")
                .expect("a pattern this module wrote")
        })
        .find_iter(text)
        .map(|token| token.range())
        .collect()
}

/// Each stretch of `text` that is a credential by its shape alone.
fn token_shapes(text: &str) -> Vec<Range<usize>> {
    let mut found = crate::secretshape::key_spans(text);
    found.extend(web_tokens(text));
    found
}

/// Whether `text` holds nothing but what a credential's body is written in.
fn is_token_body(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|one| one.is_ascii_alphanumeric() || b"_-.=+/~".contains(&one))
}

/// **What a phone is shown of a terminal.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Screen {
    Shown(Shown),
    /// purlis cannot vouch for it: nothing of it is shown.
    Withheld,
    /// Larger than a phone is sent. Never cut.
    TooLarge,
}

/// The masked rows of a terminal. Its `Debug` says how many, and never what is on them.
#[derive(Clone, PartialEq, Eq)]
pub struct Shown {
    /// The rows of history given with the screen, oldest first.
    pub history: Vec<String>,
    /// The screen's rows, blanks at their ends cut.
    pub rows: Vec<String>,
    pub columns: u16,
    /// The cursor's row and column on the screen. None where the program hid it, and on a row
    /// with a mask or a hidden cell, where it would say how long what is hidden is.
    pub cursor: Option<(u16, u16)>,
}

impl std::fmt::Debug for Shown {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Shown")
            .field("history", &self.history.len())
            .field("rows", &self.rows.len())
            .field("columns", &self.columns)
            .field("cursor", &self.cursor)
            .finish()
    }
}

/// **`grid` masked for a phone**, its history and its screen together.
pub fn masked(grid: &Grid) -> Screen {
    masked_with_by(grid, &Process, None)
}

/// **[`masked`], done by `until`**, or [`Screen::Withheld`]. The time is looked at between one pass
/// over the rows and the next.
pub fn masked_by(grid: &Grid, until: Instant) -> Screen {
    masked_with_by(grid, &Process, Some(until))
}

/// One character of the text searched, and the cell it is drawn in.
struct Drawn {
    /// Where it is in the text.
    at: Range<usize>,
    /// Its row in the grid and its cell in that row.
    cell: (usize, usize),
}

/// The text of `rows`, a wrapped row and the next as one line, and where each of its characters
/// is drawn.
fn text_of(rows: &[Row]) -> (String, Vec<Drawn>) {
    let mut text = String::new();
    let mut drawn = Vec::new();
    for (row, one) in rows.iter().enumerate() {
        for (cell, holds) in one.cells.iter().enumerate() {
            for c in std::iter::once(holds.c).chain(holds.marks.iter().copied()) {
                if draws_nothing(c) {
                    continue;
                }
                let at = text.len();
                text.push(c);
                drawn.push(Drawn {
                    at: at..text.len(),
                    cell: (row, cell),
                });
            }
        }
        if !one.wraps {
            while drawn.last().is_some_and(|last| {
                last.cell.0 == row && text[last.at.clone()].chars().all(char::is_whitespace)
            }) {
                drawn.pop();
            }
            text.truncate(drawn.last().map_or(0, |last| last.at.end).max(
                // A blank row's line end stands after the line before it.
                text[..].rfind('\n').map_or(0, |end| end + 1),
            ));
            text.push('\n');
        }
    }
    (text, drawn)
}

/// **Whether the rows above `grid`'s screen end inside a private key**: its first line stands
/// among them, and no last line after it, or rows that look like a key's body go on from them into
/// the screen. The screen may then be nothing but the key's own lines.
pub fn goes_on_with_a_key(grid: &Grid) -> bool {
    let above = &grid.rows[..grid.history.min(grid.rows.len())];
    let (joined, ..) = squeezed(&text_of(above).0);
    keys::lines_on_a_screen(&joined).last() == Some(&true)
        || keybody::runs(&grid.rows)
            .iter()
            .any(|run| run.start < grid.history && grid.history < run.end)
}

/// **Each stretch of `joined`, whose rows begin at `rows`, that is a credential by its shape once
/// it is read from a row's start**: on from there, and up to the end of each of the next rows. The
/// row before it and the row after it are then not read as a part of it.
fn shapes_over_rows(joined: &str, rows: &[usize]) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    let mut looks = |from: usize, to: usize| {
        found.extend(
            token_shapes(&joined[from..to])
                .into_iter()
                .map(|span| from + span.start..from + span.end),
        );
    };
    for (row, start) in rows.iter().copied().enumerate() {
        let mut end = joined.len().min(start + SHAPE_BYTES);
        while !joined.is_char_boundary(end) {
            end -= 1;
        }
        looks(start, end);
        // Only a vendor's rule may ask for what stands after a credential.
        if crate::secretshape::names_a_vendors_key(&joined[start..end]) {
            let two_rows = rows.get(row + 2).map_or(end, |to| end.min(*to));
            let begins_here = crate::secretshape::begins_a_key(&joined[start..two_rows]);
            let mut before = start;
            for (count, to) in rows[row + 1..].iter().copied().enumerate() {
                let goes_on = || begins_here && is_token_body(&joined[before..to]);
                if to >= end || (count >= SHAPE_ROWS && !goes_on()) {
                    break;
                }
                looks(start, to);
                before = to;
            }
        }
    }
    found
}

/// The most times the rows left are looked at again once some of them were hidden whole.
const LOOKS: usize = 8;

/// What the masks found of a grid.
struct Looked {
    /// Each character of the text searched, and its cell.
    drawn: Vec<Drawn>,
    /// Which bytes of that text a mask hides.
    hidden: Vec<bool>,
    /// The rows in doubt: something found on them is hidden by no mask.
    in_doubt: Vec<usize>,
}

/// Whether `row` holds a control character but a tab, which its cell may keep.
fn holds_a_control(row: &Row) -> bool {
    row.cells
        .iter()
        .flat_map(|cell| std::iter::once(cell.c).chain(cell.marks.iter().copied()))
        .any(|one| one.is_control() && one != '\t')
}

/// **The rows beside `row`, one in doubt, that may be more of what stands on it**: the row before
/// it and each row after it, while they hold nothing but what a credential's body is written in
/// ([`is_token_body`]).
fn more_of_it(rows: &[Row], row: usize) -> Vec<usize> {
    let may_be = |at: &usize| {
        rows.get(*at)
            .is_some_and(|one| is_token_body(&squeezed(&text_of(std::slice::from_ref(one)).0).0))
    };
    let before = row.checked_sub(1).filter(may_be);
    before
        .into_iter()
        .chain((row + 1..rows.len()).take_while(may_be))
        .collect()
}

/// **Looks through `rows` once**: what a mask hides, and which rows hold something found that none
/// does. `None` where the doubt has no rows to be kept to.
fn look(rows: &[Row], masks: &dyn Masks, until: Option<Instant>) -> Option<Looked> {
    let (text, drawn) = text_of(rows);
    let mut hidden = vec![false; text.len()];
    for span in to_mask_by_line(&text, masks, until)?
        .into_iter()
        .chain(web_tokens(&text))
    {
        hidden[span].fill(true);
    }
    let mut row_of = vec![None; text.len()];
    for one in &drawn {
        row_of[one.at.clone()].fill(Some(one.cell.0));
    }
    let mut in_doubt = Vec::new();
    let mut doubts = |byte: usize| {
        if !hidden[byte] {
            in_doubt.extend(row_of[byte]);
        }
    };
    let (joined, from, lines) = squeezed(&text);
    masks
        .pieces_in(&text)
        .into_iter()
        .flatten()
        .for_each(&mut doubts);
    masks
        .pieces_in(&joined)
        .into_iter()
        .chain(shapes_over_rows(&joined, &lines))
        .flatten()
        .for_each(|byte| doubts(from[byte]));
    if is_past(until) {
        return None;
    }
    // Again without what a banner or a comment draws at a row's edges.
    let (edgeless, edgeless_from, edgeless_lines) = squeezed_by(&text, stands_at_a_words_edge);
    shapes_over_rows(&edgeless, &edgeless_lines)
        .into_iter()
        .flatten()
        .for_each(|byte| doubts(edgeless_from[byte]));
    columns::shapes_in(rows, &text, &drawn)?
        .into_iter()
        .flatten()
        .for_each(&mut doubts);
    if is_past(until) {
        return None;
    }
    in_doubt.extend((0..rows.len()).filter(|row| holds_a_control(&rows[*row])));
    in_doubt.sort_unstable();
    in_doubt.dedup();
    // A key's every row, from its first line to its last, or to the edge of what is read.
    let mut of_a_key = Vec::new();
    for block in keys::blocks_on_a_screen(&joined) {
        let row_at = |byte: usize| from.get(byte).and_then(|byte| row_of[*byte]);
        let first = if block.start == 0 {
            0
        } else {
            row_at(block.start).unwrap_or(0)
        };
        let last = if block.end == joined.len() {
            rows.len()
        } else {
            row_at(block.end - 1).map_or(rows.len(), |row| row + 1)
        };
        of_a_key.extend(first..last);
    }
    of_a_key.extend(keybody::runs(rows).into_iter().flatten());
    // Where a key ends is known, so its rows say nothing of those beside them.
    let beside: Vec<usize> = in_doubt
        .iter()
        .filter(|row| !of_a_key.contains(row))
        .flat_map(|row| more_of_it(rows, *row))
        .collect();
    in_doubt.extend(of_a_key);
    in_doubt.extend(beside);
    Some(Looked {
        drawn,
        hidden,
        in_doubt,
    })
}

#[cfg(test)]
pub(super) fn masked_with(grid: &Grid, masks: &dyn Masks) -> Screen {
    masked_with_by(grid, masks, None)
}

fn masked_with_by(grid: &Grid, masks: &dyn Masks, until: Option<Instant>) -> Screen {
    if grid.size.rows > MOST_ROWS || grid.size.columns > MOST_COLUMNS {
        return Screen::TooLarge;
    }
    if masks.blind() {
        return Screen::Withheld;
    }
    // A row in doubt is hidden whole, and what is left looked at again as though it were blank:
    // nothing is shown that a last look finds anything in.
    let mut left = grid.rows.clone();
    let mut whole = vec![false; left.len()];
    let mut looks = 0;
    let (drawn, hidden) = loop {
        let Some(looked) = look(&left, masks, None.and(until)) else {
            return Screen::Withheld;
        };
        if looked.in_doubt.is_empty() {
            break (looked.drawn, looked.hidden);
        }
        looks += 1;
        if looks == LOOKS {
            return Screen::Withheld;
        }
        for row in looked.in_doubt {
            whole[row] = true;
            for cell in &mut left[row].cells {
                cell.c = ' ';
                cell.marks.clear();
            }
        }
    };

    // Each cell a mask touches, and whether the mask begins there.
    let mut under: Vec<Vec<Option<bool>>> = grid
        .rows
        .iter()
        .map(|row| vec![None; row.cells.len()])
        .collect();
    let mut before = false;
    let mut next = 0;
    for one in &drawn {
        // A line end between them is a gap no mask runs over.
        let masked = hidden[one.at.clone()].iter().any(|byte| *byte);
        let goes_on = masked && before && one.at.start == next;
        if masked {
            under[one.cell.0][one.cell.1].get_or_insert(!goes_on);
        }
        before = masked;
        next = one.at.end;
    }
    let mut rows: Vec<String> = Vec::with_capacity(grid.rows.len());
    for ((row, under), whole) in grid.rows.iter().zip(&under).zip(&whole) {
        if *whole {
            let holds = row.cells.iter().any(|cell| !cell.c.is_whitespace());
            rows.push(if holds { MASK } else { "" }.to_owned());
            continue;
        }
        let mut out = String::new();
        for (cell, under) in row.cells.iter().zip(under) {
            match under {
                Some(true) => out.push_str(MASK),
                Some(false) => {}
                None if cell.hidden || draws_nothing(cell.c) => out.push(' '),
                None => {
                    out.push(cell.c);
                    out.extend(cell.marks.iter().filter(|one| !draws_nothing(**one)));
                }
            }
        }
        out.truncate(out.trim_end().len());
        rows.push(out);
    }
    let says_how_long = |row: usize| {
        whole[row]
            || under[row].iter().any(Option::is_some)
            || grid.rows[row].cells.iter().any(|one| one.hidden)
    };
    let cursor = grid.cursor.filter(|(row, _)| {
        let row = grid.history + usize::from(*row);
        row < grid.rows.len() && !says_how_long(row)
    });
    let screen = rows.split_off(grid.history.min(rows.len()));
    // The history's pages are each measured as they are cut.
    if screen.iter().map(|row| row.len() + 1).sum::<usize>() > MOST_TEXT_BYTES {
        return Screen::TooLarge;
    }
    Screen::Shown(Shown {
        history: rows,
        rows: screen,
        columns: grid.size.columns,
        cursor,
    })
}

#[cfg(test)]
mod tests {
    use super::super::tests::{Values, a_token};
    use super::*;
    use crate::engine::{AlacrittyEngine, Engine as _, Size};

    /// A made-up value with no shape of its own.
    const VALUE: &str = "Kv7-plain-vault-words-Zq3";

    /// A terminal of `columns` by 6 that was sent `bytes`.
    fn terminal(columns: u16, bytes: &str) -> AlacrittyEngine {
        let mut term = AlacrittyEngine::new(Size { columns, rows: 6 }, 100);
        term.advance(bytes.as_bytes());
        term
    }

    fn of(term: &mut AlacrittyEngine) -> Screen {
        masked_with(&term.grid_within(0), &Values::of(&[VALUE]))
    }

    /// The rows shown of `screen` that hold anything.
    fn rows(screen: Screen) -> Vec<String> {
        match screen {
            Screen::Shown(shown) => shown
                .rows
                .into_iter()
                .filter(|row| !row.is_empty())
                .collect(),
            other => panic!("nothing was shown: {other:?}"),
        }
    }

    /// The rows shown of `screen` that hold anything, having checked that none holds any of
    /// `parts`, each as its row was drawn, and that a row was hidden whole.
    fn hides(screen: Screen, parts: &[&str]) -> Vec<String> {
        let shown = rows(screen);
        for part in parts {
            assert!(
                !shown.iter().any(|row| row.contains(part)),
                "{part} is shown: {shown:?}"
            );
        }
        assert!(shown.iter().any(|row| row == MASK), "{shown:?}");
        shown
    }

    /// The text of the grid as it stands, to say what a test's terminal holds.
    fn holds(term: &mut AlacrittyEngine) -> Vec<String> {
        term.screen().lines
    }

    #[test]
    fn a_screen_with_no_secret_is_shown_as_it_stands_with_its_cursor() {
        let mut term = terminal(20, "\x1b[31mAll 14\x1b[0m pass\r\n$ ");
        let Screen::Shown(shown) = of(&mut term) else {
            panic!("it was not shown");
        };
        assert_eq!(shown.rows, ["All 14 pass", "$", "", "", "", ""]);
        assert_eq!(shown.columns, 20);
        assert_eq!(shown.cursor, Some((1, 2)));
    }

    #[test]
    fn a_value_recoloured_or_drawn_out_of_order_is_masked() {
        let (first, rest) = VALUE.split_at(9);
        let recoloured = format!("key \x1b[31m{first}\x1b[1;4m{rest}\x1b[0m end");
        assert!(!recoloured.contains(VALUE), "its bytes hold it whole");
        assert_eq!(rows(of(&mut terminal(60, &recoloured))), ["key *** end"]);

        // Its end first, then its beginning, over what stood there.
        let backwards = format!(
            "key xxxxxxxxxxxxxxxxxxxxxxxxx end\x1b[1;{}H{rest}\x1b[1;5H{first}",
            5 + first.len()
        );
        let mut term = terminal(60, &backwards);
        assert_eq!(holds(&mut term)[0], format!("key {VALUE} end"));
        assert_eq!(rows(of(&mut term)), ["key *** end"]);
    }

    #[test]
    fn a_value_the_terminal_wrapped_is_masked() {
        let mut term = terminal(20, &format!("the key is {VALUE} end"));
        assert!(
            !holds(&mut term).iter().any(|row| row.contains(VALUE)),
            "it stands on one row"
        );
        assert_eq!(rows(of(&mut term)), ["the key is ***", " end"]);
    }

    #[test]
    fn a_value_wrapped_inside_a_box_hides_its_rows_alone() {
        let (first, rest) = VALUE.split_at(12);
        let boxed = format!(
            "\u{256d}{line}\u{256e}\r\n\u{2502} {first} \u{2502}\r\n\u{2502} {rest:<12} \u{2502}\r\n\u{2570}{line}\u{256f}",
            line = "\u{2500}".repeat(14)
        );
        let shown = hides(of(&mut terminal(30, &boxed)), &[first, rest]);
        assert_eq!(shown.len(), 4, "the box around it is shown");
        // The same box around other words is shown.
        let other = boxed
            .replace(first, "Nothing here")
            .replace(rest, "to hide      ");
        assert_eq!(rows(of(&mut terminal(30, &other))).len(), 4);
    }

    #[test]
    fn a_value_of_four_bytes_wrapped_by_hand_is_hidden() {
        let short = Values::of(&["Q7z9"]);
        let mut term = terminal(30, "\u{2502} pin Q7 \u{2502}\r\n\u{2502} z9     \u{2502}");
        hides(masked_with(&term.grid_within(0), &short), &["Q7", "z9"]);
    }

    /// `rows` in a box, as a program that wraps its own text draws them.
    fn boxed(rows: &[&str]) -> String {
        rows.iter()
            .map(|row| format!("\u{2502} {row:<34} \u{2502}"))
            .collect::<Vec<_>>()
            .join("\r\n")
    }

    /// The shapes found in `term`'s rows joined, with no look from each row's start.
    fn found_in_the_rows_joined(term: &mut AlacrittyEngine) -> Vec<Range<usize>> {
        let text = text_of(&term.grid_within(0).rows).0;
        crate::secretshape::key_spans(&squeezed(&text).0)
    }

    #[test]
    fn a_token_wrapped_inside_a_box_hides_its_rows_alone() {
        let token = a_token();
        let (first, rest) = token.split_at("ghp_".len() + 12);
        let mut term = terminal(60, &boxed(&["New token", first, rest]));
        assert!(
            found_in_the_rows_joined(&mut term).is_empty(),
            "the row above it does not hide where it begins"
        );
        let shown = hides(of(&mut term), &[first, rest]);
        assert!(shown[0].contains("New token"), "{shown:?}");
        // The same box around other words is shown.
        let mut other = terminal(60, &boxed(&["New token", "is made", "for you"]));
        assert_eq!(rows(of(&mut other)).len(), 3);
    }

    #[test]
    fn a_long_token_wrapped_over_several_rows_is_hidden() {
        let token = ["github_pat_", &"Ab1".repeat(27)].concat();
        let parts: Vec<&str> = [0..26, 26..52, 52..78, 78..token.len()]
            .into_iter()
            .map(|part| &token[part])
            .collect();
        let mut term = terminal(60, &boxed(&[&["Your token"][..], &parts[..]].concat()));
        assert!(found_in_the_rows_joined(&mut term).is_empty());
        hides(of(&mut term), &parts);
    }

    #[test]
    fn a_wrapped_token_known_by_where_it_ends_is_hidden_with_words_under_it() {
        let token = ["pul-", &"a1".repeat(20)].concat();
        let (first, rest) = token.split_at(30);
        let mut term = terminal(60, &boxed(&["Your token", first, rest, "Copy it now"]));
        assert!(found_in_the_rows_joined(&mut term).is_empty());
        let shown = hides(of(&mut term), &[first, rest]);
        assert!(shown[3].contains("Copy it now"), "{shown:?}");
    }

    #[test]
    fn a_piece_of_a_value_at_an_edge_hides_its_row() {
        // Its first part has scrolled away: a program scrolled its own rows.
        let end = &VALUE[VALUE.len() - 10..];
        assert_eq!(hides(of(&mut terminal(40, end)), &[end]), ["***"]);
        let less = &VALUE[VALUE.len() - 7..];
        assert_eq!(rows(of(&mut terminal(40, less))), [less]);
    }

    #[test]
    fn the_rows_beside_one_in_doubt_that_may_be_more_of_it_are_hidden_with_it() {
        let part = &VALUE[..12];
        let printed = format!("a note\r\nab12\r\n{part}\r\nQx7\r\ntail_9\r\nmore words\r\ndone");
        let grid = grid_of(40, 8, &printed);
        assert_eq!(
            hides(masked_with(&grid, &Values::of(&[VALUE])), &["ab12", "Qx7"]),
            ["a note", "***", "***", "***", "***", "more words", "done"]
        );
        // The same rows beside one that is in no doubt are shown.
        let grid = grid_of(40, 8, &printed.replace(part, "nothing"));
        assert_eq!(rows(shown_of(&grid)).len(), 7);
        assert!(!rows(shown_of(&grid)).contains(&MASK.to_owned()));
    }

    #[test]
    fn a_row_with_a_control_character_is_hidden_and_the_others_are_shown() {
        let mut grid = grid_of(40, 6, "a line\r\nin doubt here\r\nanother line");
        assert_eq!(rows(shown_of(&grid)).len(), 3);
        for control in ['\u{1b}', '\u{8}', '\r', '\n', '\u{9b}'] {
            grid.rows[1].cells[2].c = control;
            assert_eq!(
                rows(shown_of(&grid)),
                ["a line", "***", "another line"],
                "U+{:04X}",
                control as u32
            );
        }
        // A cell keeps the tab that was written into it.
        grid.rows[1].cells[2].c = '\t';
        assert!(!rows(shown_of(&grid)).contains(&MASK.to_owned()));
    }

    #[test]
    fn a_grid_not_masked_by_its_time_is_not_shown() {
        let grid = grid_of(40, 6, "a line\r\nanother line");
        let by = |until| masked_with_by(&grid, &Values::of(&[VALUE]), Some(until));
        assert_eq!(by(Instant::now()), Screen::Withheld);
        let later = Instant::now() + std::time::Duration::from_secs(600);
        assert_eq!(rows(by(later)), ["a line", "another line"]);
    }

    #[test]
    fn half_a_value_between_two_redraws_hides_its_row() {
        let (first, rest) = VALUE.split_at(12);
        let mut term = terminal(60, &format!("key {first}"));
        assert_eq!(hides(of(&mut term), &[first]), ["***"]);
        term.advance(rest.as_bytes());
        assert_eq!(rows(of(&mut term)), ["key ***"]);
    }

    #[test]
    fn a_value_with_marks_or_characters_that_draw_nothing_in_it_is_never_shown() {
        let (first, rest) = VALUE.split_at(9);
        let unseen = format!("key {first}\u{200b}{rest} end");
        assert_eq!(rows(of(&mut terminal(60, &unseen))), ["key *** end"]);
        let marked: String = VALUE.chars().flat_map(|c| [c, '\u{301}']).collect();
        assert_eq!(hides(of(&mut terminal(60, &marked)), &["K"]), ["***"]);
    }

    #[test]
    fn a_wide_value_is_read_as_the_characters_it_is() {
        let value = "\u{5bc6}\u{7801}\u{662f}\u{9752}\u{86d9}";
        let mut term = terminal(9, &format!("a {value} b"));
        assert_eq!(
            masked_with(&term.grid_within(0), &Values::of(&[value])),
            Screen::Shown(Shown {
                history: Vec::new(),
                rows: vec![
                    "a ***".into(),
                    " b".into(),
                    String::new(),
                    String::new(),
                    String::new(),
                    String::new()
                ],
                columns: 9,
                cursor: None,
            })
        );
    }

    #[test]
    fn a_hidden_cell_is_a_blank_and_is_still_searched() {
        let mut term = terminal(60, "name \x1b[8msecret\x1b[0m end");
        assert_eq!(holds(&mut term)[0], "name secret end");
        let Screen::Shown(shown) = of(&mut term) else {
            panic!("it was not shown");
        };
        assert_eq!(shown.rows[0], "name        end");
        assert_eq!(
            shown.cursor, None,
            "it would say how long the hidden word is"
        );

        let half = format!("key \x1b[8m{}", &VALUE[..12]);
        assert_eq!(hides(of(&mut terminal(60, &half)), &["key"]), ["***"]);
    }

    #[test]
    fn the_cursor_is_not_said_on_a_row_with_a_mask() {
        let mut term = terminal(60, &format!("key {VALUE}"));
        assert!(term.grid_within(0).cursor.is_some());
        let Screen::Shown(shown) = of(&mut term) else {
            panic!("it was not shown");
        };
        assert_eq!(shown.cursor, None);
    }

    #[test]
    fn a_private_key_is_hidden_from_its_first_line_on() {
        let key = ["-----BEGIN RSA ", "PRIVATE KEY-----"].concat();
        let mut term = terminal(60, &format!("{key}\r\nMIIEpAIBAAKCAQEA7bq"));
        assert_eq!(hides(of(&mut term), &["MIIE"]), ["***", "***"]);
    }

    /// What `term` shows of its screen, with up to 100 rows of history read above it.
    fn goes_on(term: &mut AlacrittyEngine) -> bool {
        let grid = term.grid_within(100);
        assert!(grid.history > 0, "something scrolled off");
        goes_on_with_a_key(&grid)
    }

    #[test]
    fn a_private_key_is_hidden_up_to_its_last_line() {
        let end = ["-----END RSA ", "PRIVATE KEY-----"].concat();
        let mut term = terminal(60, &format!("MIIEpAIBAAKCAQEA7bq\r\n{end}\r\n$ "));
        assert_eq!(hides(of(&mut term), &["MIIE"]), ["***", "***", "$"]);
        // Nor where a box wrapped it.
        let (first, rest) = end.split_at(18);
        let wrapped = boxed(&["MIIEpAIBAAKCAQEA7bq", first, rest]);
        hides(of(&mut terminal(60, &wrapped)), &["MIIE", first, rest]);
        // A certificate is no key.
        let mut term = terminal(60, "MIIEpAIBAAKCAQEA7bq\r\n-----END CERTIFICATE-----");
        assert_eq!(rows(of(&mut term)).len(), 2);
    }

    #[test]
    fn a_screen_goes_on_with_a_key_until_the_keys_last_line() {
        let begin = ["-----BEGIN RSA ", "PRIVATE KEY-----"].concat();
        let end = begin.replace("BEGIN", "END");
        let body = "MIIEpAIBAAKCAQEA7bq\r\n".repeat(8);
        let mut term = terminal(60, &format!("{begin}\r\n{body}"));
        assert!(goes_on(&mut term));
        term.advance(format!("{end}\r\n{}", "done\r\n".repeat(8)).as_bytes());
        assert!(!goes_on(&mut term));
        assert!(!goes_on(&mut terminal(60, &body)), "no key begins there");
    }

    /// A terminal of `columns` by `rows` that was sent `bytes`, read with 50 rows above it.
    fn grid_of(columns: u16, rows: u16, bytes: &str) -> Grid {
        let mut term = AlacrittyEngine::new(Size { columns, rows }, 100);
        term.advance(bytes.as_bytes());
        term.grid_within(50)
    }

    fn shown_of(grid: &Grid) -> Screen {
        masked_with(grid, &Values::of(&[]))
    }

    /// `count` lines of a made-up key's body, `width` characters each.
    fn key_body(count: usize, width: usize) -> Vec<String> {
        let alphabet: Vec<char> = ('A'..='Z')
            .chain('a'..='z')
            .chain('0'..='9')
            .chain(['+', '/'])
            .collect();
        let mut state: u32 = 9918;
        let mut one = || {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            alphabet[(state >> 16) as usize % alphabet.len()]
        };
        (0..count)
            .map(|_| (0..width).map(|_| one()).collect())
            .collect()
    }

    /// Asserts that `grid` holds no first or last line of a key, and that no line of its body is
    /// shown: no word is as long as the shortest part of one.
    fn a_keys_body_is_hidden(grid: &Grid) {
        let joined = squeezed(&text_of(&grid.rows).0).0;
        assert!(!joined.contains("KEY"), "a line of the key's own is there");
        let shown = hides(shown_of(grid), &[]);
        assert!(
            shown.iter().all(|row| row.len() < 30),
            "a line of it is shown: {shown:?}"
        );
    }

    #[test]
    fn a_key_one_page_down_in_a_pager_is_hidden() {
        let page = key_body(22, 64).join("\r\n");
        a_keys_body_is_hidden(&grid_of(80, 24, &format!("\x1b[?1049h\x1b[H{page}\r\n:")));
        // On a pane narrower than a line, where the pager breaks each line itself.
        let broken: Vec<String> = key_body(11, 64)
            .iter()
            .flat_map(|line| [line[..40].to_owned(), line[40..].to_owned()])
            .collect();
        let page = broken.join("\r\n");
        a_keys_body_is_hidden(&grid_of(50, 24, &format!("\x1b[?1049h\x1b[H{page}\r\n:")));
    }

    #[test]
    fn a_part_of_a_key_file_is_hidden() {
        for width in [64, 70, 76] {
            let part = key_body(26, width).join("\r\n");
            let printed = format!("$ sed -n 5,30p it.pem\r\n{part}\r\n$ ");
            a_keys_body_is_hidden(&grid_of(80, 40, &printed));
        }
        // Three lines of it are enough, the last of them shorter.
        let short = [&key_body(2, 64)[..], &key_body(1, 36)[..]].concat();
        a_keys_body_is_hidden(&grid_of(80, 24, &short.join("\r\n")));
        // And with a number and a border beside each.
        let numbered: Vec<String> = key_body(6, 64)
            .iter()
            .enumerate()
            .map(|(at, line)| format!("\u{2502} {:>3} {line} \u{2502}", at + 5))
            .collect();
        a_keys_body_is_hidden(&grid_of(80, 24, &numbered.join("\r\n")));
    }

    #[test]
    fn a_hunk_of_a_diff_of_a_key_is_hidden() {
        let hunk: Vec<String> = key_body(7, 64)
            .iter()
            .zip([" ", " ", "-", "+", "+", " ", " "])
            .map(|(line, marker)| format!("{marker}{line}"))
            .collect();
        let diff = format!("@@ -5,6 +5,6 @@\r\n{}\r\n$ ", hunk.join("\r\n"));
        a_keys_body_is_hidden(&grid_of(80, 24, &diff));
    }

    #[test]
    fn the_first_lines_of_a_long_key_on_a_narrow_pane_are_hidden() {
        let begin = ["-----BEGIN RSA ", "PRIVATE KEY-----"].concat();
        let body = key_body(79, 64).join("\r\n");
        let grid = grid_of(
            40,
            24,
            &format!("$ head -80 it.pem\r\n{begin}\r\n{body}\r\n$ "),
        );
        assert_eq!(grid.history, 50, "its first line is above what is read");
        a_keys_body_is_hidden(&grid);
    }

    #[test]
    fn the_end_of_a_keys_body_that_scrolled_off_but_for_a_row_goes_on_into_the_screen() {
        let body = key_body(10, 64).join("\r\n");
        let grid = grid_of(
            80,
            6,
            &format!("{body}\r\n$ ls\r\none\r\ntwo\r\nthree\r\nfour"),
        );
        assert_eq!(grid.history, 9, "one row of it is on the screen");
        assert!(goes_on_with_a_key(&grid));
        let words = "words of its own\r\n".repeat(10);
        assert!(!goes_on_with_a_key(&grid_of(80, 6, &words)));
    }

    #[test]
    fn ordinary_screens_are_not_taken_for_a_keys_body() {
        let one_liner = key_body(1, 300).concat();
        let address = format!(
            "https://example.com/purlis/purlis/actions/runs/18234567890/job/{}?pr=10296&view={}",
            key_body(1, 90)[0].replace(['/', '+'], "x"),
            "Checks9".repeat(20),
        );
        let digests: Vec<String> = (0..6)
            .map(|at| format!("{at:x}4c1d7e09").repeat(8))
            .collect();
        let digests: Vec<&str> = digests.iter().map(|one| &one[..64]).collect();
        let paths = "/Users/sam/Projects/Shop/crates/app/src/pages/Order2/view/index\r\n";
        let source = "fn main() {\r\n    let total: u64 = lines.iter().map(|one| one.len()).sum();\r\n\
                      \x20   println!(\"{total}\");\r\n}";
        for (what, printed) in [
            ("a base64 one-liner", one_liner),
            ("a wrapped address", address),
            ("source code", source.to_owned()),
            ("digests in hex", digests.join("\r\n")),
            ("one path again and again", paths.repeat(6)),
            ("a rule", format!("{}\r\n", "=".repeat(64)).repeat(5)),
            ("a list of names", "README\r\nsrc\r\nCargo2\r\n".repeat(4)),
        ] {
            let screen = shown_of(&grid_of(70, 24, &printed));
            assert!(matches!(screen, Screen::Shown(_)), "{what}: {screen:?}");
        }
    }

    #[test]
    fn a_key_of_ssh2s_form_or_puttys_is_known_by_its_lines() {
        let ssh2 = |which: &str| ["---- ", which, " SSH2 ENCRYPTED ", "PRIVATE KEY ----"].concat();
        let file = ["PuTTY-User-Key", "-File-3: ssh-ed25519"].concat();
        let lines = ["Private", "-Lines: 1"].concat();
        let mac = ["Private", "-MAC: 00ff"].concat();
        for line in [&ssh2("BEGIN"), &ssh2("END"), &file, &lines, &mac] {
            let mut term = terminal(60, &format!("$ cat it\r\n{line}\r\nAAAAIGmade"));
            let ends = line == &ssh2("END") || line == &mac;
            let shown = hides(of(&mut term), &[line]);
            // What stands before its last line may be the key, and what stands after its first.
            let expected: &[&str] = if ends {
                &["***", "***", "AAAAIGmade"]
            } else {
                &["$ cat it", "***", "***"]
            };
            assert_eq!(shown, expected, "{line}");
        }
        // And goes on from where it scrolled off to its last line.
        let body = "AAAAIGmade\r\n".repeat(8);
        for (begin, end) in [(ssh2("BEGIN"), ssh2("END")), (lines, mac)] {
            let mut term = terminal(60, &format!("{begin}\r\n{body}"));
            assert!(goes_on(&mut term), "{begin}");
            term.advance(format!("{end}\r\n{}", "done\r\n".repeat(8)).as_bytes());
            assert!(!goes_on(&mut term), "{end}");
        }
    }

    #[test]
    fn a_key_of_pgps_older_form_or_openvpns_is_known_by_its_lines() {
        let line = |which: &str, first: &str, rest: &str| {
            ["-----", which, " ", first, rest, "-----"].concat()
        };
        let body = "AAAAIGmade\r\n".repeat(8);
        for (first, rest) in [
            ("PGP SECRET", " KEY BLOCK"),
            ("OpenVPN Static", " key V1"),
            ("OpenVPN tls-crypt-v2", " client key"),
        ] {
            let (begin, end) = (line("BEGIN", first, rest), line("END", first, rest));
            for edge in [&begin, &end] {
                let mut term = terminal(60, &format!("$ cat it\r\n{edge}\r\nAAAAIGmade"));
                hides(of(&mut term), &[edge]);
                // Nor where a box wrapped it at a blank.
                let (above, below) = edge.split_at(edge.find(rest).expect("it holds its rest"));
                let mut term = terminal(60, &boxed(&["AAAAIGmade", above, below]));
                hides(of(&mut term), &[above.trim(), below.trim()]);
            }
            let mut term = terminal(60, &format!("{begin}\r\n{body}"));
            assert!(goes_on(&mut term), "{begin}");
            term.advance(format!("{end}\r\n{}", "done\r\n".repeat(8)).as_bytes());
            assert!(!goes_on(&mut term), "{end}");
        }
        // A public key is shown.
        let public = line("BEGIN", "PGP PUBLIC", " KEY BLOCK");
        let mut term = terminal(60, &format!("{public}\r\nAAAAIGmade"));
        assert_eq!(rows(of(&mut term)).len(), 2);
    }

    /// A token in two parts of twenty characters, as a cell that wide wraps it.
    fn a_token_in_two() -> (String, String) {
        let token = a_token();
        assert_eq!(token.len(), 40);
        (token[..20].to_owned(), token[20..].to_owned())
    }

    #[test]
    fn a_token_wrapped_in_a_cell_with_no_room_beside_it_is_hidden() {
        let (first, rest) = a_token_in_two();
        let table =
            format!("\u{2502}name\u{2502}{first}\u{2502}\r\n\u{2502}    \u{2502}{rest}\u{2502}");
        hides(shown_of(&grid_of(60, 6, &table)), &[&first, &rest]);
        let words = table.replace(&first, "Nothing to hide here");
        assert!(matches!(
            shown_of(&grid_of(60, 6, &words)),
            Screen::Shown(_)
        ));
    }

    #[test]
    fn a_token_wrapped_beside_another_column_is_hidden() {
        let (first, rest) = a_token_in_two();
        for (above, below) in [
            // Between borders, on either side, with room and with none.
            (
                format!("\u{2502} {first} \u{2502} Sam  \u{2502}"),
                format!("\u{2502} {rest} \u{2502} Alex \u{2502}"),
            ),
            (format!("|{first}|Sam|"), format!("|{rest}|Alex|")),
            (format!("|Sam|{first}|on|"), format!("|Alex|{rest}|off|")),
            // After a word in the same cell.
            (format!("|a key: {first}|Sam|"), format!("|{rest}|Alex|")),
            // Beside each other with no border.
            (format!("{first}   Sam"), format!("{rest}   Alex")),
        ] {
            let grid = grid_of(60, 6, &format!("{above}\r\n{below}\r\nmore words"));
            let shown = hides(shown_of(&grid), &[&first, &rest]);
            // With no border, the word under it may be more of it, and is hidden with it.
            if above.contains(['|', '\u{2502}']) {
                assert_eq!(
                    shown.last().map(String::as_str),
                    Some("more words"),
                    "{above}"
                );
            }
        }
        // Two columns of words are shown.
        let words = "| hf_transfer | 0.1.9 |\r\n| huggingface_hub | 0.34 |\r\n| numpy | 2.1 |";
        assert!(matches!(shown_of(&grid_of(60, 6, words)), Screen::Shown(_)));
    }

    #[test]
    fn a_token_wrapped_in_a_banner_is_hidden() {
        let (first, rest) = a_token_in_two();
        for edge in ['*', '#', ':'] {
            let row = |words: &str| format!("{edge} {words:<20} {edge}");
            let banner = [
                row("Your token"),
                row(&first),
                row(&rest),
                row("Copy it now"),
            ];
            let grid = grid_of(60, 6, &banner.join("\r\n"));
            let shown = hides(shown_of(&grid), &[&first, &rest]);
            assert!(shown[0].contains("Your token"), "{shown:?}");
        }
    }

    #[test]
    fn a_token_wrapped_over_more_rows_than_most_is_hidden() {
        let token = ["pul-", &"a1".repeat(20)].concat();
        let mut rows: Vec<&str> = (0..token.len())
            .step_by(2)
            .map(|at| &token[at..at + 2])
            .collect();
        assert!(rows.len() > SHAPE_ROWS);
        rows.push("Copy it now");
        let grid = grid_of(60, 30, &boxed(&rows));
        let shown = hides(shown_of(&grid), &["a1"]);
        assert!(
            shown
                .last()
                .is_some_and(|last| last.contains("Copy it now"))
        );
    }

    #[test]
    fn a_web_token_is_masked_on_its_line_and_hidden_where_it_was_wrapped() {
        let part = |bytes: usize| key_body(1, bytes)[0].replace(['+', '/'], "_");
        let token = [
            "ey",
            "JhbGciOiJIUzI1NiJ9.ey",
            "J",
            &part(500),
            ".",
            &part(43),
        ]
        .concat();
        let grid = grid_of(500, 6, &format!("a {} z", &token[..300]));
        assert_eq!(rows(shown_of(&grid)), ["a *** z"]);

        let parts: Vec<&str> = (0..token.len())
            .step_by(24)
            .map(|at| &token[at..token.len().min(at + 24)])
            .collect();
        assert!(parts.len() > SHAPE_ROWS);
        let grid = grid_of(60, 30, &boxed(&parts));
        hides(shown_of(&grid), &parts);
        // With another box beside it.
        let beside: Vec<String> = parts
            .iter()
            .map(|part| format!("| {part:<24} | words |"))
            .collect();
        let grid = grid_of(60, 30, &beside.join("\r\n"));
        hides(shown_of(&grid), &parts);
    }

    /// The masks a phone's text is read with, not a test's: a value read from a vault, what a text
    /// spells in another encoding, and a key's block.
    #[test]
    fn a_screen_goes_through_the_masks_a_phones_text_does() {
        let value = "Jx9-merged-mask-path-Wq4";
        crate::secrets::seen::remember(value);
        let token = a_token();
        let spelled = format!("%{:x}{}", token.as_bytes()[0], &token[1..]);
        let referred = format!("&#x{:x};{}", token.as_bytes()[0], &token[1..]);
        let printed = format!("a1 {value} z\r\na2 {spelled} z\r\na3 {referred} z\r\na4 {token} z");
        let screen = masked(&grid_of(100, 6, &printed));
        assert_eq!(
            rows(screen),
            ["a1 *** z", "a2 *** z", "a3 *** z", "a4 *** z"]
        );

        // A key's own lines are hidden, and the rows around them are shown.
        let begin = ["-----BEGIN ", "PRIVATE KEY-----"].concat();
        let key = format!(
            "a1\r\n{begin}\r\nTWFkZSB1cA==\r\n{}",
            begin.replace("BEGIN", "END")
        );
        assert_eq!(hides(masked(&grid_of(100, 6, &key)), &["TWFk"])[0], "a1");
        let body = key_body(4, 64);
        let shown = hides(masked(&grid_of(100, 6, &body.join("\r\n"))), &[]);
        assert_eq!(shown, ["***"; 4]);
    }

    #[test]
    fn what_is_shown_says_nothing_of_its_words_in_a_log() {
        let Screen::Shown(shown) = of(&mut terminal(60, "plain words")) else {
            panic!("it was not shown");
        };
        assert_eq!(shown.rows[0], "plain words");
        let said = format!("{:?}", Screen::Shown(shown));
        assert!(!said.contains("words"), "{said}");
        assert!(said.contains("rows: 6"), "{said}");
    }

    #[test]
    fn nothing_is_shown_once_a_value_could_not_be_remembered() {
        let mut blind = Values::of(&[]);
        blind.blind = true;
        let mut term = terminal(60, "nothing secret");
        assert_eq!(masked_with(&term.grid_within(0), &blind), Screen::Withheld);
    }

    #[test]
    fn the_alternate_screen_never_shows_the_other_grid() {
        let mut term = terminal(40, "behind\r\n\x1b[?1049h\x1b[Hfull screen");
        assert_eq!(rows(of(&mut term)), ["full screen"]);
        term.advance(b"\x1b[?1049l");
        assert_eq!(rows(of(&mut term)), ["behind"]);
    }

    #[test]
    fn history_and_screen_are_masked_together() {
        // Six rows of screen, and a value that wraps from the last row of history into them.
        let mut term = terminal(
            20,
            &format!("x\r\nkey is it {VALUE}\r\n1\r\n2\r\n3\r\n4\r\n5"),
        );
        let grid = term.grid_within(100);
        assert_eq!(grid.history, 2);
        assert!(
            grid.rows[1].wraps,
            "the value runs from history into the screen"
        );
        let Screen::Shown(shown) = masked_with(&grid, &Values::of(&[VALUE])) else {
            panic!("it was not shown");
        };
        assert_eq!(shown.history, ["x", "key is it ***"]);
        assert_eq!(shown.rows, ["", "1", "2", "3", "4", "5"]);
    }

    #[test]
    fn a_screen_larger_than_a_phone_is_sent_is_too_large_and_never_cut() {
        let sized = |columns, rows| {
            let mut term = AlacrittyEngine::new(Size { columns, rows }, 0);
            term.advance(b"x");
            masked_with(&term.grid_within(0), &Values::of(&[]))
        };
        assert!(matches!(sized(500, 200), Screen::Shown(_)));
        assert_eq!(sized(501, 200), Screen::TooLarge);
        assert_eq!(sized(500, 201), Screen::TooLarge);
        let mut full = AlacrittyEngine::new(
            Size {
                columns: 500,
                rows: 200,
            },
            0,
        );
        full.advance("x ".repeat(50_000).as_bytes());
        assert_eq!(
            masked_with(&full.grid_within(0), &Values::of(&[])),
            Screen::TooLarge
        );
    }
}
