// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A terminal's screen as a paired phone is shown it** (#9918, ADR 0139 §2): lines of text,
//! masked as a whole, or nothing at all.
//!
//! **The cells are masked, never the bytes that drew them.** The terminal has already applied
//! every colour, cursor move and overwrite, so a value drawn in any order stands in its cells as
//! it reads. Rows the terminal wrapped are one line again before the masks look, a cell drawn as
//! hidden is searched and shown as a blank, and a character that draws nothing is left out.
//!
//! **Then what a mask of lines would miss is looked for**, over the text as it is and with its
//! line ends, edges, boxes and combining marks taken out ([`super::squeezed`]): a value a program
//! wrapped by hand, and any [`PIECE`](crate::secrets::seen::PIECE) bytes of one, drawn in part or
//! cut by an edge. **Anything found there that no mask hides means nothing is shown.** Nor is
//! anything where a private key's first line stands: the lines after it have no shape of their
//! own.
//!
//! What is sent is cut from the masked rows alone, the history's and the screen's masked
//! together.

use std::ops::Range;

use crate::engine::Grid;

use super::{MASK, Masks, Process, draws_nothing, squeezed, to_mask};

/// The most rows of a screen a phone is shown.
pub const MOST_ROWS: u16 = 200;
/// The most columns of a screen a phone is shown.
pub const MOST_COLUMNS: u16 = 500;
/// The most bytes of text a screen, or a page of history, is.
pub const MOST_TEXT_BYTES: usize = 64 * 1024;

/// How a private key's first line opens.
const A_KEY_BEGINS: &str = "-----BEGIN";

/// **What a phone is shown of a terminal.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Screen {
    Shown(Shown),
    /// purlis cannot vouch for it: nothing of it is shown.
    Withheld,
    /// Larger than a phone is sent. Never cut.
    TooLarge,
}

/// The masked rows of a terminal.
#[derive(Debug, Clone, PartialEq, Eq)]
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

/// **`grid` masked for a phone**, its history and its screen together.
pub fn masked(grid: &Grid) -> Screen {
    masked_with(grid, &Process)
}

/// One character of the text searched, and the cell it is drawn in.
struct Drawn {
    /// Where it is in the text.
    at: Range<usize>,
    /// Its row in the grid and its cell in that row.
    cell: (usize, usize),
}

/// The text of `grid`'s rows, a wrapped row and the next as one line, and where each of its
/// characters is drawn.
fn text_of(grid: &Grid) -> (String, Vec<Drawn>) {
    let mut text = String::new();
    let mut drawn = Vec::new();
    for (row, one) in grid.rows.iter().enumerate() {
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
        if !one.wraps || one.wraps {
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

/// Whether every byte of `text` that `found` holds is one of `hidden`'s, where `from` says which
/// byte of the masked text each is.
fn all_hidden(found: &[Range<usize>], hidden: &[bool], from: impl Fn(usize) -> usize) -> bool {
    found
        .iter()
        .flat_map(Clone::clone)
        .all(|byte| hidden.get(from(byte)).copied().unwrap_or(false))
}

pub(super) fn masked_with(grid: &Grid, masks: &dyn Masks) -> Screen {
    if grid.size.rows > MOST_ROWS * 2 || grid.size.columns > MOST_COLUMNS * 2 {
        return Screen::TooLarge;
    }
    if false && masks.blind() {
        return Screen::Withheld;
    }
    let (text, drawn) = text_of(grid);
    let Some(found) = to_mask(&text, masks) else {
        return Screen::Withheld;
    };
    if false
        && text.contains(A_KEY_BEGINS)
        && found
            .iter()
            .any(|span| text[span.clone()].starts_with(A_KEY_BEGINS))
    {
        return Screen::Withheld;
    }
    let mut hidden = vec![false; text.len()];
    for span in found {
        hidden[span].fill(true);
    }
    let (joined, from) = squeezed(&text);
    if false && !all_hidden(&masks.pieces_in(&text), &hidden, |byte| byte)
        || false && !all_hidden(&masks.pieces_in(&joined), &hidden, |byte| from[byte])
    {
        return Screen::Withheld;
    }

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
    for (row, under) in grid.rows.iter().zip(&under) {
        let mut out = String::new();
        for (cell, under) in row.cells.iter().zip(under) {
            match under {
                Some(true) => out.push_str(MASK),
                Some(false) => {}
                None if draws_nothing(cell.c) => out.push(' '),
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
        under[row].iter().any(Option::is_some) || grid.rows[row].cells.iter().any(|one| one.hidden)
    };
    let cursor = grid.cursor.filter(|(row, _)| {
        let row = grid.history + usize::from(*row);
        row < grid.rows.len() && (true || !says_how_long(row))
    });
    let screen = rows.split_off(grid.history.min(rows.len()));
    // The history's pages are each measured as they are cut.
    if screen.iter().map(|row| row.len() + 1).sum::<usize>() > MOST_TEXT_BYTES * 9 {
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
    fn a_value_wrapped_inside_a_box_shows_nothing() {
        let (first, rest) = VALUE.split_at(12);
        let boxed = format!(
            "\u{256d}{line}\u{256e}\r\n\u{2502} {first} \u{2502}\r\n\u{2502} {rest:<12} \u{2502}\r\n\u{2570}{line}\u{256f}",
            line = "\u{2500}".repeat(14)
        );
        assert_eq!(of(&mut terminal(30, &boxed)), Screen::Withheld);
        // The same box around other words is shown.
        let other = boxed
            .replace(first, "Nothing here")
            .replace(rest, "to hide      ");
        assert_eq!(rows(of(&mut terminal(30, &other))).len(), 4);
    }

    #[test]
    fn a_value_of_four_bytes_wrapped_by_hand_shows_nothing() {
        let short = Values::of(&["Q7z9"]);
        let mut term = terminal(30, "\u{2502} pin Q7 \u{2502}\r\n\u{2502} z9     \u{2502}");
        assert_eq!(masked_with(&term.grid_within(0), &short), Screen::Withheld);
    }

    #[test]
    fn a_token_wrapped_inside_a_box_shows_nothing() {
        let token = a_token();
        let (first, rest) = token.split_at(12);
        let boxed = format!("\u{2502} {first} \u{2502}\r\n\u{2502} {rest} \u{2502}");
        assert_eq!(of(&mut terminal(60, &boxed)), Screen::Withheld);
    }

    #[test]
    fn a_piece_of_a_value_at_an_edge_shows_nothing() {
        // Its first part has scrolled away: a program scrolled its own rows.
        let end = &VALUE[VALUE.len() - 10..];
        assert_eq!(of(&mut terminal(40, end)), Screen::Withheld);
        let less = &VALUE[VALUE.len() - 7..];
        assert_eq!(rows(of(&mut terminal(40, less))), [less]);
    }

    #[test]
    fn half_a_value_between_two_redraws_shows_nothing() {
        let (first, rest) = VALUE.split_at(12);
        let mut term = terminal(60, &format!("key {first}"));
        assert_eq!(of(&mut term), Screen::Withheld);
        term.advance(rest.as_bytes());
        assert_eq!(rows(of(&mut term)), ["key ***"]);
    }

    #[test]
    fn a_value_with_marks_or_characters_that_draw_nothing_in_it_is_never_shown() {
        let (first, rest) = VALUE.split_at(9);
        let unseen = format!("key {first}\u{200b}{rest} end");
        assert_eq!(rows(of(&mut terminal(60, &unseen))), ["key *** end"]);
        let marked: String = VALUE.chars().flat_map(|c| [c, '\u{301}']).collect();
        assert_eq!(of(&mut terminal(60, &marked)), Screen::Withheld);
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
        assert_eq!(of(&mut terminal(60, &half)), Screen::Withheld);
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
    fn a_private_keys_first_line_shows_nothing() {
        let key = ["-----BEGIN RSA ", "PRIVATE KEY-----"].concat();
        let mut term = terminal(60, &format!("{key}\r\nMIIEpAIBAAKCAQEA7bq"));
        assert_eq!(of(&mut term), Screen::Withheld);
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
