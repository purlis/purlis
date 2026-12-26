// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What a text spells in percent-encoding or HTML character references**, for the masks of a
//! text a phone reads ([`super`]): `%67hp_…` and `&#x67;hp_…` each spell a token no mask finds as
//! it is written. The text is read with each decoded, and through the other, and what the masks
//! find in a reading is masked where the text spells it. Nothing is ever shown decoded.
//!
//! **What is read as a character's spelling:** `%HH` as UTF-8, or as Windows-1252 where it is no
//! UTF-8; `%uHHHH`; a `+` as the blank a form writes with it; and a reference by its number, as a
//! browser reads it, or by any of HTML's names. A remembered value is looked for in two more ways,
//! in the text and in each reading: with any other blank inside a line read as a space, and with
//! backslash escapes decoded.
//!
//! **The work is bounded**: at most [`LAYERS`] decodings of one character, one inside another, and
//! at most [`MOST_READ_BYTES`] of readings. A text that would take more is one purlis cannot be
//! sure of, so the whole of it is a stretch to mask.
//!
//! **A text is read once** ([`Readings`]): the masks look for what to hide, and then at what is
//! left once it is hidden, in the same readings.

use std::ops::Range;
use std::time::Instant;

use html5ever::data::{C1_REPLACEMENTS, NAMED_ENTITIES};

use super::{as_read, draws_nothing};
use crate::secrets::seen;

/// The most decodings of one character, one inside another, that are read.
const LAYERS: u8 = 4;

/// The most bytes all of a text's readings hold together.
const MOST_READ_BYTES: usize = 2 << 20;

/// The most bytes an HTML character reference's name is, its `;` left out.
const LONGEST_NAME: usize = 32;

/// A text whose readings would go past [`LAYERS`] or [`MOST_READ_BYTES`].
#[derive(Debug)]
struct PastTheBounds;

/// A text decoded. Its places are kept in four bytes each, as there are two for each byte of it.
#[derive(Debug)]
struct Reading {
    text: String,
    /// Where in the text as written what spells each byte of [`Self::text`] starts.
    from: Vec<u32>,
    /// Where it ends.
    to: Vec<u32>,
    /// How many decodings, one inside another, each byte took.
    nested: Vec<u8>,
    /// Where in [`Self::text`] each character the last decoding gave stands, or would stand but
    /// that it draws nothing: whatever touches none of them stands in the text it was read from.
    decoded: Vec<usize>,
}

impl Reading {
    fn with_room(bytes: usize) -> Self {
        Self {
            text: String::with_capacity(bytes),
            from: Vec::with_capacity(bytes),
            to: Vec::with_capacity(bytes),
            nested: Vec::with_capacity(bytes),
            decoded: Vec::new(),
        }
    }

    /// Adds `one`, which `spelled` of the text as written spells, `nested` decodings deep: not
    /// where it draws nothing, as the text as written is searched without such characters too.
    fn push(
        &mut self,
        one: char,
        spelled: &Range<u32>,
        nested: u8,
        most: usize,
    ) -> Result<(), PastTheBounds> {
        if nested > LAYERS || self.text.len() + one.len_utf8() > most {
            return Err(PastTheBounds);
        }
        if !draws_nothing(one) {
            self.text.push(one);
            for _ in 0..one.len_utf8() {
                self.from.push(spelled.start);
                self.to.push(spelled.end);
                self.nested.push(nested);
            }
        }
        Ok(())
    }

    /// The stretch of the text as written that spells `span`, whole: a reference that spells two
    /// characters is in it where either is.
    fn written(&self, span: &Range<usize>) -> Range<usize> {
        let last = span.end.max(span.start + 1) - 1;
        self.from[span.start] as usize..self.to[last] as usize
    }
}

/// What a decoding reads.
#[derive(Debug, Clone, Copy)]
enum Encoding {
    /// `%HH` and `%uHHHH`.
    Percent,
    /// [`Self::Percent`], with `+` as a blank.
    Form,
    /// HTML's character references.
    Reference,
}

/// The characters one spelling stands for.
struct Spelled {
    characters: [Option<char>; 2],
    /// The bytes it takes.
    len: usize,
    /// Whether it could spell another spelling's own characters, and so counts as a layer.
    nests: bool,
}

impl Encoding {
    const ALL: [Self; 3] = [Self::Percent, Self::Form, Self::Reference];

    /// What stands at `at` in `text` spells, where it is a spelling of this encoding.
    fn spelled_at(self, text: &str, at: usize) -> Option<Spelled> {
        match (self, text.as_bytes()[at]) {
            (Self::Percent | Self::Form, b'%') => percent_at(text.as_bytes(), at),
            (Self::Form, b'+') => is_a_forms_blank(text, at).then_some(Spelled {
                characters: [Some(' '), None],
                len: 1,
                nests: false,
            }),
            (Self::Reference, b'&') => {
                let after = &text[at + 1..];
                let (characters, len) = number(after).or_else(|| named(after))?;
                Some(Spelled {
                    characters,
                    len: 1 + len,
                    nests: true,
                })
            }
            _ => None,
        }
    }

    /// `text` decoded, and `None` where it holds nothing to decode that no other encoding does.
    /// `before` is the reading `text` is, where it is one. Past `most` bytes nothing more is read.
    fn decoded(
        self,
        text: &str,
        before: Option<&Reading>,
        most: usize,
    ) -> Result<Option<Reading>, PastTheBounds> {
        let mark = match self {
            Self::Percent => '%',
            Self::Form => '+',
            Self::Reference => '&',
        };
        if !text
            .match_indices(mark)
            .any(|(at, _)| self.spelled_at(text, at).is_some())
        {
            return Ok(None);
        }
        let mut read = Reading::with_room(text.len().min(most));
        let mut at = 0;
        while let Some(one) = text[at..].chars().next() {
            let spelled = self.spelled_at(text, at);
            let len = spelled.as_ref().map_or(one.len_utf8(), |found| found.len);
            let (place, nested) = match before {
                Some(before) => (
                    before.from[at]..before.to[at + len - 1],
                    before.nested[at..at + len]
                        .iter()
                        .copied()
                        .max()
                        .unwrap_or(0),
                ),
                None => (place(at)?..place(at + len)?, 0),
            };
            if let Some(found) = spelled {
                let nested = nested + u8::from(found.nests);
                for character in found.characters.into_iter().flatten() {
                    read.decoded.push(read.text.len());
                    read.push(character, &place, nested, most)?;
                }
            } else {
                read.push(one, &place, nested, most)?;
            }
            at += len;
        }
        Ok(Some(read))
    }
}

/// `at` as a [`Reading`] keeps a place, where it is not past what one can be.
fn place(at: usize) -> Result<u32, PastTheBounds> {
    u32::try_from(at).map_err(|_| PastTheBounds)
}

/// **A text as it is written and as each encoding in it reads**, made once for all the masks.
pub(super) struct Readings<'a> {
    text: &'a str,
    /// `None` where they would take more than the bounds, or more time than there was.
    each: Option<Vec<Reading>>,
    /// When what reads them has to be done.
    until: Option<Instant>,
}

impl<'a> Readings<'a> {
    /// `text` read, by `until` where it is given.
    pub(super) fn of(text: &'a str, until: Option<Instant>) -> Self {
        Self {
            text,
            each: readings(text, MOST_READ_BYTES, until),
            until,
        }
    }

    /// The text as it is written.
    pub(super) fn text(&self) -> &'a str {
        self.text
    }

    /// Whether the text could not be read whole, so nothing can be said of what it spells.
    pub(super) fn in_doubt(&self) -> bool {
        self.each.is_none()
    }

    /// Whether the time there was has passed: what was found by then may not be all.
    pub(super) fn late(&self) -> bool {
        is_past(self.until)
    }

    /// Each reading there is time left for.
    fn in_time(&self) -> impl Iterator<Item = &Reading> {
        self.each
            .iter()
            .flatten()
            .take_while(|_| !is_past(self.until))
    }

    /// Each stretch of the text that is, or spells, what `mask` finds.
    pub(super) fn found_by(&self, mask: impl Fn(&str) -> Vec<Range<usize>>) -> Vec<Range<usize>> {
        let mut found = mask(self.text);
        for read in self.in_time() {
            found.extend(mask(&read.text).iter().map(|span| read.written(span)));
        }
        found
    }

    /// Each stretch of the text that is, or spells, a remembered value.
    pub(super) fn values(&self) -> Vec<Range<usize>> {
        let mut found = seen::found_for_a_phone(self.text);
        let Some(longest) = seen::longest() else {
            return found;
        };
        found.extend(values_read_further(self.text, longest));
        for read in self.in_time() {
            found.extend(
                values_near(&read.text, read.decoded.iter().copied(), longest)
                    .into_iter()
                    .chain(values_read_further(&read.text, longest))
                    .map(|span| read.written(&span)),
            );
        }
        found
    }

    /// **What is left of the text, and of each reading of it, once `hidden` is hidden**: a line's
    /// end stands for each stretch, so what stood on either side of one is never read as one.
    pub(super) fn left(&self, hidden: &[Range<usize>]) -> Vec<String> {
        let mut hidden = hidden.to_vec();
        hidden.sort_by_key(|span| span.start);
        let mut joined: Vec<Range<usize>> = Vec::new();
        for span in hidden {
            match joined.last_mut() {
                Some(last) if span.start <= last.end => last.end = last.end.max(span.end),
                _ => joined.push(span),
            }
        }
        let mut left = vec![without(self.text, &joined, Clone::clone)];
        for read in self.in_time() {
            let one = without(&read.text, &joined, |span| read.written(span));
            if !left.contains(&one) {
                left.push(one);
            }
        }
        left
    }
}

pub(super) fn is_past(until: Option<Instant>) -> bool {
    until.is_some_and(|until| Instant::now() >= until)
}

/// `text` with a line's end in place of each run of characters any of which `hidden`, in order
/// and apart, takes any of, where `written` says what of the text as written spells a character.
fn without(
    text: &str,
    hidden: &[Range<usize>],
    written: impl Fn(&Range<usize>) -> Range<usize>,
) -> String {
    let mut left = String::with_capacity(text.len());
    let mut before = false;
    for (at, one) in text.char_indices() {
        let place = written(&(at..at + one.len_utf8()));
        let next = hidden.partition_point(|span| span.end <= place.start);
        let hides = hidden.get(next).is_some_and(|span| span.start < place.end);
        if !hides {
            left.push(one);
        } else if !before {
            left.push('\n');
        }
        before = hides;
    }
    left
}

/// Each stretch of `text` that is a remembered value, at most `longest` bytes, and stands at or
/// around one of the characters at `touched`, which are in order.
fn values_near(
    text: &str,
    touched: impl Iterator<Item = usize>,
    longest: usize,
) -> Vec<Range<usize>> {
    let mut near: Vec<Range<usize>> = Vec::new();
    for at in touched {
        let start = text.floor_char_boundary(at.saturating_sub(longest));
        // A character is at most four bytes.
        let end = text.ceil_char_boundary(at.saturating_add(longest).saturating_add(4));
        match near.last_mut() {
            Some(last) if start <= last.end => last.end = last.end.max(end),
            _ => near.push(start..end),
        }
    }
    near.into_iter()
        .flat_map(|part| {
            seen::found_for_a_phone(&text[part.clone()])
                .into_iter()
                .map(move |span| part.start + span.start..part.start + span.end)
        })
        .collect()
}

/// Each stretch of `text` that is a remembered value once its blanks are read as spaces, or once
/// its backslash escapes are decoded.
fn values_read_further(text: &str, longest: usize) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    for (read, from) in blanks_as_spaces(text)
        .into_iter()
        .chain(crate::secretshape::escapes_read(text))
    {
        let touched = read.char_indices().filter_map(|(at, one)| {
            let written = &text[from[at]..from[at + one.len_utf8()]];
            let same = written.len() == one.len_utf8() && written.starts_with(one);
            (!same).then_some(at)
        });
        found.extend(
            values_near(&read, touched, longest)
                .into_iter()
                .map(|span| from[span.start]..from[span.end]),
        );
    }
    found
}

/// `text` with each blank that comes after a word on its line read as a space, and where each of
/// its bytes stands in `text`, `text`'s length last: `None` where every one is a space already.
fn blanks_as_spaces(text: &str) -> Option<(String, Vec<usize>)> {
    let is_another = |one: char| one.is_whitespace() && one != ' ' && one != '\n';
    if !text.contains(is_another) {
        return None;
    }
    let mut read = String::with_capacity(text.len());
    let mut from = Vec::with_capacity(text.len() + 1);
    let mut in_words = false;
    let mut changed = false;
    for (at, one) in text.char_indices() {
        in_words = one != '\n' && (in_words || !one.is_whitespace());
        let turns = in_words && is_another(one);
        changed |= turns;
        let one = if turns { ' ' } else { one };
        read.push(one);
        from.extend(std::iter::repeat_n(at, one.len_utf8()));
    }
    from.push(text.len());
    changed.then_some((read, from))
}

/// Every reading of `text` that differs from it and from each other, or `None` past [`LAYERS`] or
/// `most` bytes, or `until`.
fn readings(text: &str, most: usize, until: Option<Instant>) -> Option<Vec<Reading>> {
    let mut readings: Vec<Reading> = Vec::new();
    let mut bytes = 0;
    // What is decoded next: the text as written, then each reading in turn.
    let mut from: Option<usize> = None;
    loop {
        let before = from.map(|at| &readings[at]);
        let decoding = before.map_or(text, |one| one.text.as_str());
        let mut new: Vec<Reading> = Vec::new();
        for encoding in Encoding::ALL {
            if is_past(until) {
                return None;
            }
            let Some(read) = encoding.decoded(decoding, before, most).ok()? else {
                continue;
            };
            if read.text == text || readings.iter().chain(&new).any(|one| one.text == read.text) {
                continue;
            }
            bytes += read.text.len();
            if bytes > most {
                return None;
            }
            new.push(read);
        }
        readings.extend(new);
        let next = from.map_or(0, |at| at + 1);
        if next == readings.len() {
            return Some(readings);
        }
        from = Some(next);
    }
}

/// **The fewest bytes any reading of `text` holds from `from` on**, where `from` is a place in the
/// text as written, and the text is read as the masks read it ([`as_read`]). `None` where the text
/// could not be read whole, or it or a reading of it holds a backslash.
pub(super) fn fewest_from(text: &str, from: usize) -> Option<usize> {
    let from = as_read(&text[..text.ceil_char_boundary(from)]).len();
    let text = as_read(text);
    if text.contains('\\') {
        return None;
    }
    let mut fewest = bytes_read(&text[from..]);
    for read in readings(&text, MOST_READ_BYTES, None)? {
        if read.text.contains('\\') {
            return None;
        }
        let before = read.from.partition_point(|at| (*at as usize) < from);
        fewest = fewest.min(bytes_read(&read.text[before..]));
    }
    Some(fewest)
}

/// The bytes of `text` with each blank counted as one, as [`blanks_as_spaces`] reads it.
fn bytes_read(text: &str) -> usize {
    text.chars()
        .map(|one| {
            if one.is_whitespace() {
                1
            } else {
                one.len_utf8()
            }
        })
        .sum()
}

/// The number `len` hex digits at `at` in `text` write.
fn hex_at(text: &[u8], at: usize, len: usize) -> Option<u32> {
    text.get(at..at + len)?.iter().try_fold(0, |number, digit| {
        Some(number * 16 + char::from(*digit).to_digit(16)?)
    })
}

/// The character `byte` is in Windows-1252, which is Latin-1 but for 27 of its control characters.
fn in_windows_1252(byte: u8) -> char {
    byte.checked_sub(0x80)
        .and_then(|at| C1_REPLACEMENTS.get(usize::from(at)).copied().flatten())
        .unwrap_or(char::from(byte))
}

/// What the `%` at `at` in `text` begins: `%uHHHH`, two of them for a character past `FFFF`, or
/// as many `%HH` as its character takes in UTF-8, or one where they are no UTF-8.
fn percent_at(text: &[u8], at: usize) -> Option<Spelled> {
    let (character, len) = if text.get(at + 1) == Some(&b'u') {
        let unit = |at: usize| {
            (text.get(at..at + 2) == Some(&b"%u"[..]))
                .then(|| hex_at(text, at + 2, 4))
                .flatten()
                .and_then(|unit| u16::try_from(unit).ok())
        };
        let units = [unit(at)?, unit(at + 6).unwrap_or(0)];
        match char::decode_utf16(units).next()? {
            Ok(one) => (one, 6 * one.len_utf16()),
            Err(_) => (char::REPLACEMENT_CHARACTER, 6),
        }
    } else {
        let mut bytes = [0; 4];
        let mut held = 0;
        while held < bytes.len()
            && text.get(at + 3 * held) == Some(&b'%')
            && let Some(byte) = hex_at(text, at + 3 * held + 1, 2)
        {
            bytes[held] = u8::try_from(byte).ok()?;
            held += 1;
        }
        if held == 0 {
            return None;
        }
        let valid = bytes[..held]
            .utf8_chunks()
            .next()
            .and_then(|chunk| chunk.valid().chars().next());
        match valid {
            Some(one) => (one, 3 * one.len_utf8()),
            None => (in_windows_1252(bytes[0]), 3),
        }
    };
    Some(Spelled {
        characters: [Some(character), None],
        len,
        nests: true,
    })
}

/// Whether the `+` at `at` in `text` is read as a form's blank: it stands inside a word, with no `=`
/// after it.
fn is_a_forms_blank(text: &str, at: usize) -> bool {
    let inside = |one: Option<char>| one.is_some_and(|one| !one.is_whitespace());
    let after = text[at + 1..].chars().next();
    inside(text[..at].chars().next_back()) && inside(after) && after != Some('=')
}

/// What the numeric reference whose text after its `&` starts `after` spells: `#103;` or `#x67;`,
/// with or without the `;`, however many noughts it leads with. 128 to 159 are read as a browser
/// reads them, as Windows-1252.
fn number(after: &str) -> Option<([Option<char>; 2], usize)> {
    let body = after.strip_prefix('#')?;
    let (radix, body) = match body.strip_prefix(['x', 'X']) {
        Some(body) => (16, body),
        None => (10, body),
    };
    let digits = body
        .bytes()
        .take_while(|byte| char::from(*byte).is_digit(radix))
        .count();
    // Past what a `u32` holds it spells no character.
    let code = u32::from_str_radix(&body[..digits], radix).ok()?;
    let one = match u8::try_from(code) {
        Ok(byte) => in_windows_1252(byte),
        Err(_) => char::from_u32(code)?,
    };
    let end = usize::from(body[digits..].starts_with(';'));
    Some(([Some(one), None], after.len() - body.len() + digits + end))
}

/// What the named reference whose text after its `&` starts `after` spells, by HTML's own table:
/// the longest name there, which has its `;` or is one of the old ones read without.
fn named(after: &str) -> Option<([Option<char>; 2], usize)> {
    let letters = after
        .bytes()
        .take(LONGEST_NAME)
        .take_while(u8::is_ascii_alphanumeric)
        .count();
    let end = letters + usize::from(after[letters..].starts_with(';'));
    (1..=end).rev().find_map(|len| {
        // The table holds the front of each name too, spelling nothing.
        let (first, second) = *NAMED_ENTITIES.get(&after[..len])?;
        let character = |code: u32| (code > 0).then(|| char::from_u32(code)).flatten();
        character(first).map(|first| ([Some(first), character(second)], len))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secrets::forphone::{masked_for_a_phone, masked_for_a_phone_by};

    /// A made-up token of a documented shape, built in halves so no scanner takes this line for
    /// one.
    fn a_token() -> String {
        ["ghp_", &"Ab1".repeat(12)].concat()
    }

    /// Every character of `text` spelled by `spell`.
    fn each(text: &str, spell: impl Fn(char) -> String) -> String {
        text.chars().map(spell).collect()
    }

    /// `text`'s first character spelled by `spell`, and the rest as it is.
    fn first(text: &str, spell: impl Fn(char) -> String) -> String {
        let (one, rest) = text.split_at(1);
        each(one, spell) + rest
    }

    fn percent(one: char) -> String {
        format!("%{:02X}", u32::from(one))
    }

    fn hex(one: char) -> String {
        format!("&#x{:x};", u32::from(one))
    }

    fn decimal(one: char) -> String {
        format!("&#{};", u32::from(one))
    }

    /// Checks that `spelled` is found by no mask as it is written, and is masked where it stands.
    fn is_masked(spelled: &str) {
        let text = format!("line one\nuse {spelled} here\nline three");
        assert!(
            crate::secrets::seen::found_in(&text).is_empty()
                && crate::secretshape::leak_spans_whole_and_by_line(&text).is_empty(),
            "a mask finds it as it is written, so this says nothing of its spelling: {spelled}"
        );
        assert_eq!(
            masked_for_a_phone(&text).as_deref(),
            Some("line one\nuse *** here\nline three"),
            "{spelled}"
        );
    }

    #[test]
    fn a_remembered_value_in_percent_encoding_is_masked() {
        let value = "spelled words in percent 5e1b";
        crate::secrets::seen::remember(value);
        is_masked(&value.replace(' ', "%20"));
        is_masked(&first(value, percent));
        is_masked(&each(value, percent));
        is_masked(&each(value, percent).to_lowercase());
        // Two bytes, and so two of them, to each letter.
        crate::secrets::seen::remember("ключ-хранилища-5e1c");
        is_masked("%D0%BA%D0%BB%D1%8E%D1%87-хранилища-5e1c");
    }

    #[test]
    fn a_remembered_value_in_numeric_references_is_masked() {
        let value = "spelled words in numbers 5e1d";
        crate::secrets::seen::remember(value);
        for spell in [hex, decimal] {
            is_masked(&first(value, spell));
            is_masked(&each(value, spell));
        }
        is_masked(&first(value, |one| format!("&#X{:012X};", u32::from(one))));
    }

    #[test]
    fn a_remembered_value_in_named_references_is_masked() {
        crate::secrets::seen::remember("named<words>&\"é\"_5e1e");
        is_masked("named&lt;words&gt;&amp;&quot;&eacute;&quot;&lowbar;5e1e");
        // The old names, read without their `;`.
        is_masked("named&ltwords&gt&amp&quot&eacute&quot_5e1e");
    }

    #[test]
    fn a_token_known_by_its_shape_is_masked_in_each_spelling() {
        let token = a_token();
        is_masked(&first(&token, percent));
        is_masked(&each(&token, percent));
        for spell in [hex, decimal] {
            is_masked(&first(&token, spell));
            is_masked(&each(&token, spell));
        }
        is_masked(&token.replace('_', "&lowbar;"));
        is_masked(&token.replace('_', "&UnderBar;"));
    }

    #[test]
    fn a_token_spelled_in_one_encoding_inside_another_is_masked() {
        let token = a_token();
        is_masked(&first(&token, |one| percent(one).replace('%', "%25")));
        is_masked(&first(&token, |one| percent(one).replace('%', "&#37;")));
        is_masked(&first(&token, |one| hex(one).replace('&', "&amp;")));
        is_masked(&first(&token, |one| hex(one).replace('&', "%26")));
        // Some of it in each.
        is_masked(&first(&token, percent).replace('_', "&lowbar;"));
        // Parted by a character that draws nothing.
        is_masked(&token.replace('_', "_&#8203;"));
        is_masked(&token.replace('_', "_%E2%80%8B"));
    }

    #[test]
    fn a_private_key_in_percent_encoding_is_masked_whole() {
        let edge = |which: &str| ["-----", which, " PRIVATE", " KEY-----"].concat();
        let key = [&edge("BEGIN"), "TWFkZSB1cCBrZXk=", &edge("END")].join("\n");
        is_masked(&key.replace(' ', "%20").replace('\n', "%0A"));
    }

    #[test]
    fn a_text_with_a_stray_percent_sign_or_ampersand_is_shown_as_it_is() {
        for text in [
            "100% of it, 50%off, 5 % 3, %zz and %4",
            "R&D, AT&T, a && b, &c., &#; &#x; &#xZZ; &unknown; & more &",
            "https://example.com/a%20b?c=1&d=%2Fe&amp;f=&lt;g&gt;",
            "%C3 alone, &#1114112; and &#99999999999999; spell nothing",
        ] {
            assert_eq!(masked_for_a_phone(text).as_deref(), Some(text));
        }
    }

    /// `A` in percent-encoding, `layers` deep.
    fn nested(layers: u8) -> String {
        format!("%{}41", "25".repeat(usize::from(layers) - 1))
    }

    #[test]
    fn a_text_encoded_past_the_layers_read_is_not_shown() {
        assert!(readings(&nested(LAYERS), MOST_READ_BYTES, None).is_some());
        assert!(readings(&nested(LAYERS + 1), MOST_READ_BYTES, None).is_none());
        let text = nested(LAYERS + 1);
        assert_eq!(masked_for_a_phone(&text).as_deref(), Some("***"));
        assert_eq!(masked_for_a_phone(&format!("one\n{text}")), None);
    }

    #[test]
    fn a_text_whose_readings_hold_more_bytes_than_are_read_is_in_doubt() {
        // Its one reading is four bytes.
        assert!(readings("%41bcd", 4, None).is_some());
        assert!(readings("%41bcd", 3, None).is_none());
        // With nothing to decode there is no reading, however long the text.
        assert!(readings("plain words, 100% of them", 0, None).is_some_and(|all| all.is_empty()));
    }

    #[test]
    fn layers_are_counted_one_inside_another_and_not_over_the_whole_text() {
        // Four deep in one encoding, and three in the other beside it.
        let text = format!("{} and &amp;amp;lt; beside it", nested(LAYERS));
        assert_eq!(masked_for_a_phone(&text), Some(text));
        // One inside the other they are five.
        assert!(readings(&nested(LAYERS).replace('%', "&#37;"), MOST_READ_BYTES, None).is_none());
    }

    #[test]
    fn a_reading_stops_at_the_bytes_it_may_hold() {
        let read = |most| Encoding::Percent.decoded("%41bcd", None, most);
        assert!(read(3).is_err());
        assert!(read(4).is_ok_and(|read| read.is_some_and(|read| read.text == "Abcd")));
    }

    #[test]
    fn a_text_not_masked_by_its_time_is_not_shown() {
        let now = Instant::now();
        for text in ["plain words", "two lines\nof %41 them"] {
            assert_eq!(masked_for_a_phone_by(text, now), None);
            let later = now + std::time::Duration::from_secs(600);
            assert_eq!(masked_for_a_phone_by(text, later).as_deref(), Some(text));
        }
    }

    #[test]
    fn a_remembered_value_a_form_wrote_is_masked() {
        seen::remember("correct horse 5e2a");
        is_masked("correct+horse+5e2a");
        is_masked("correct%2Bhorse%2B5e2a");
        is_masked("correct&plus;horse&plus;5e2a");
        seen::remember("p@ss word! 5e2b");
        is_masked("p%40ss+word%21+5e2b");
        // Two blanks together, and a plus of its own.
        seen::remember("one+two  three 5e2c");
        is_masked("one%2Btwo++three+5e2c");
    }

    #[test]
    fn a_plus_that_is_no_forms_blank_is_shown_as_it_is() {
        for text in [
            "i++ + ++j; secret+=\"abcdefgh\"; token+=compute();",
            "+++ b/file\n+added\n+ added too",
            "a+b=c, C++, +374 and 1+",
        ] {
            assert_eq!(masked_for_a_phone(text).as_deref(), Some(text));
        }
    }

    #[test]
    fn a_value_that_ends_inside_a_reference_to_two_characters_is_masked_whole() {
        seen::remember("hunter2f");
        is_masked("hunter2&fjlig;");
        is_masked("hunter2&amp;fjlig;");
        is_masked("hunter2%26fjlig%3B");
        for (last, names) in [
            ('=', ["bne"].as_slice()),
            ('<', &["nvlt"]),
            ('>', &["nvgt"]),
        ] {
            seen::remember(&format!("ends in one 5e2d{last}"));
            for name in names {
                is_masked(&format!("ends in one 5e2d&{name};"));
                is_masked(&format!("ends in one 5e2d&amp;{name};"));
            }
        }
        // One that begins with the second of the two.
        seen::remember("jumps from it 5e2e");
        is_masked("&fjlig;umps from it 5e2e");
    }

    #[test]
    fn a_remembered_value_in_a_scripts_escapes_is_masked() {
        let value = "scripted words 5e2f";
        seen::remember(value);
        is_masked(&each(value, |one| format!("%u{:04X}", u32::from(one))));
        is_masked(&first(value, |one| format!("%u{:04x}", u32::from(one))));
        // A character past `FFFF`, in two of them.
        seen::remember("key \u{1F511} 5e30");
        is_masked("key%20%uD83D%uDD11%205e30");
        // Half of one spells nothing, and a `%u` with no number stays.
        for text in ["%uD83D alone", "%u12 and %user"] {
            assert_eq!(masked_for_a_phone(text).as_deref(), Some(text));
        }
    }

    #[test]
    fn a_remembered_value_in_a_one_byte_encoding_is_masked() {
        seen::remember("caf\u{e9} cl\u{e9} 5e31");
        is_masked("caf%E9%20cl%E9%205e31");
        seen::remember("ten \u{20ac} \u{201c}in\u{201d} 5e32");
        is_masked("ten &#128; &#147;in&#x94; 5e32");
        is_masked("ten %80 %93in%94 5e32");
    }

    #[test]
    fn a_remembered_values_space_spelled_as_another_blank_is_masked() {
        seen::remember("two words 5e33");
        for blank in [
            "&nbsp;", "&ensp;", "&emsp;", "&Tab;", "&#160;", "%C2%A0", "%A0", "%09", "\u{a0}", "\t",
        ] {
            is_masked(&"two words 5e33".replace(' ', blank));
        }
        // A tab of its own is one.
        seen::remember("tab\tbed words 5e34");
        is_masked("tab&Tab;bed%20words 5e34");
        let text = "\tindented\twith tabs\n\t\tand more\u{a0}so";
        assert_eq!(masked_for_a_phone(text).as_deref(), Some(text));
    }

    #[test]
    fn a_remembered_value_behind_backslashes_is_masked() {
        seen::remember("say \"it\" twice 5e35");
        is_masked(r#"say \"it\" twice 5e35"#);
        is_masked(r#"say \\\"it\\\" twice 5e35"#);
        is_masked(r"say \u0022it\u0022 twice 5e35");
        // In a percent-encoding and in references.
        is_masked("say%20%5C%22it%5C%22%20twice%205e35");
        is_masked("say &bsol;&quot;it&bsol;&quot; twice 5e35");
        is_masked("say &#92;u0022it&#92;u0022 twice 5e35");
    }

    #[test]
    fn a_remembered_value_far_from_anything_decoded_is_masked() {
        let value = "far from it all 5e36";
        seen::remember(value);
        let far = "plain ".repeat(1000);
        for spelled in [value.to_owned(), value.replace(' ', "%20")] {
            let text = format!("%41&amp; {far}{spelled} {far}");
            let read = Readings::of(&text, None);
            let last = read
                .each
                .iter()
                .flatten()
                .find(|one| one.text.starts_with("A& "))
                .expect("it is read with both decoded");
            assert!(
                values_near(&last.text, last.decoded[..1].iter().copied(), value.len()).is_empty(),
                "the value is near what the last decoding gave"
            );
            assert_eq!(
                masked_for_a_phone(&text),
                Some(format!("%41&amp; {far}*** {far}"))
            );
        }
    }

    #[test]
    fn a_text_with_a_backslash_as_written_or_as_read_has_no_fewest_bytes() {
        let plain = "a".repeat(40);
        assert_eq!(fewest_from(&plain, 8), Some(32));
        assert_eq!(fewest_from(&format!("{plain}%41"), 8), Some(33));
        for backslash in ["\\", "%5C", "&bsol;"] {
            assert_eq!(fewest_from(&format!("{plain}{backslash}"), 8), None);
            assert_eq!(fewest_from(&format!("{backslash}{plain}"), 8), None);
        }
    }

    #[test]
    fn a_texts_fewest_bytes_are_counted_as_the_masks_read_it() {
        let plain = "a".repeat(40);
        for (more, read) in [("\u{200B}", 0), ("\r\n", 1), ("\u{3000}", 1)] {
            assert_eq!(fewest_from(&format!("{plain}{more}"), 8), Some(32 + read));
            // Before the place it is counted from, it takes nothing from the count.
            let text = format!("{more}{plain}");
            assert_eq!(fewest_from(&text, more.len() + 8), Some(32), "{more:?}");
            // With a reading of it, and from inside a character.
            let text = format!("{plain}{more}%41");
            assert_eq!(fewest_from(&text, 8), Some(33 + read), "{more:?}");
            assert_eq!(fewest_from(&text, 41), Some(1), "{more:?}");
        }
    }

    #[test]
    fn what_is_left_of_each_reading_parts_what_stood_around_a_mask() {
        let read = Readings::of("ab%20cd &lt;", None);
        assert_eq!(
            read.left(&[1..6, 4..6]),
            ["a\nd &lt;", "a\nd <"],
            "each once, though several readings are left the same"
        );
        // A mask of a part of a spelling hides the character it spells.
        assert!(
            read.left(std::slice::from_ref(&(0..3)))
                .contains(&"\ncd <".to_owned())
        );
    }
}
