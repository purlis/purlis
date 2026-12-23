// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What a text spells in percent-encoding or HTML character references**, for the masks of a
//! text a phone reads ([`super`]): `%67hp_…` and `&#x67;hp_…` each spell a token no mask finds as
//! it is written. The text is read with each decoded, and through the other, and what the masks
//! find in a reading is masked where the text spells it. Nothing is ever shown decoded.
//!
//! **The work is bounded**: at most [`LAYERS`] decodings one inside another, and at most
//! [`MOST_READ_BYTES`] of readings. A text that would take more is one purlis cannot be sure of,
//! so the whole of it is a stretch to mask.

use std::ops::Range;

use super::{draws_nothing, keys};

/// Off until the tests below have been seen to fail without it.
const READS_WHAT_IS_SPELLED: bool = false;

/// The most decodings one inside another that are read.
const LAYERS: usize = 4;

/// The most bytes all of a text's readings hold together.
const MOST_READ_BYTES: usize = 2 << 20;

/// The most bytes an HTML character reference's name is, its `;` left out.
const LONGEST_NAME: usize = 32;

/// A text decoded.
struct Reading {
    text: String,
    /// Where in the text as written what spells each byte of [`Self::text`] starts, and last the
    /// written text's length.
    from: Vec<usize>,
}

impl Reading {
    fn with_room(bytes: usize) -> Self {
        Self {
            text: String::with_capacity(bytes),
            from: Vec::with_capacity(bytes + 1),
        }
    }

    /// Adds `one`, spelled from `at`: not where it draws nothing, as the text as written is
    /// searched without such characters too.
    fn push(&mut self, one: char, at: usize) {
        if !draws_nothing(one) {
            self.text.push(one);
            self.from.extend(std::iter::repeat_n(at, one.len_utf8()));
        }
    }

    /// Itself, read from a text that is itself the reading `before`: each place as it was written.
    fn through(mut self, before: Option<&Self>) -> Self {
        if let Some(before) = before {
            for at in &mut self.from {
                *at = before.from[*at];
            }
        }
        self
    }

    /// The stretch of the text as written that spells `span`.
    fn written(&self, span: &Range<usize>) -> Range<usize> {
        self.from[span.start]..self.from[span.end]
    }
}

/// Each stretch of `text` that spells what a mask hides, or the whole of it where it would take
/// more than the bounds to say.
pub(super) fn found_in(text: &str) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    if !READS_WHAT_IS_SPELLED {
        return found;
    }
    let Some(readings) = readings(text, MOST_READ_BYTES) else {
        found.push(0..text.len());
        return found;
    };
    for read in &readings {
        found.extend(
            crate::secrets::seen::found_in(&read.text)
                .iter()
                .map(|span| read.written(span)),
        );
        found.extend(
            crate::secretshape::leak_spans_whole_and_by_line(&read.text)
                .iter()
                .map(|(span, _)| read.written(span)),
        );
        found.extend(
            keys::blocks(&read.text)
                .iter()
                .flat_map(|block| keys::by_line(text, read.written(block))),
        );
    }
    found
}

/// Every reading of `text` that differs from it and from each other, or `None` past [`LAYERS`] or
/// `most` bytes.
fn readings(text: &str, most: usize) -> Option<Vec<Reading>> {
    let mut readings: Vec<Reading> = Vec::new();
    let mut bytes = 0;
    // What the next layer decodes: the text as written, then the readings the last layer added.
    let mut before: Vec<Option<usize>> = vec![None];
    for layer in 0..=LAYERS {
        let first = readings.len();
        for from in before {
            for decode in [percent_decoded, references_decoded] {
                let from = from.map(|at| &readings[at]);
                let Some(read) = decode(from.map_or(text, |one| one.text.as_str())) else {
                    continue;
                };
                if read.text == text || readings.iter().any(|one| one.text == read.text) {
                    continue;
                }
                bytes += read.text.len();
                if layer == LAYERS || bytes > most {
                    return None;
                }
                let read = read.through(from);
                readings.push(read);
            }
        }
        before = (first..readings.len()).map(Some).collect();
    }
    Some(readings)
}

/// `text` with each `%HH` decoded, and `None` where it holds none. `percent_encoding` gives the
/// same bytes, but not where each came from.
fn percent_decoded(text: &str) -> Option<Reading> {
    let written = text.as_bytes();
    let digit = |at: usize| {
        written
            .get(at)
            .and_then(|byte| char::from(*byte).to_digit(16))
            .and_then(|digit| u8::try_from(digit).ok())
    };
    let mut bytes = Vec::with_capacity(written.len());
    let mut from = Vec::with_capacity(written.len());
    let mut at = 0;
    while let Some(byte) = written.get(at) {
        from.push(at);
        if *byte == b'%'
            && let (Some(high), Some(low)) = (digit(at + 1), digit(at + 2))
        {
            bytes.push(high * 16 + low);
            at += 3;
        } else {
            bytes.push(*byte);
            at += 1;
        }
    }
    if bytes.len() == written.len() {
        return None;
    }
    let mut read = Reading::with_room(bytes.len());
    let mut at = 0;
    for chunk in bytes.utf8_chunks() {
        for (offset, one) in chunk.valid().char_indices() {
            read.push(one, from[at + offset]);
        }
        at += chunk.valid().len();
        if !chunk.invalid().is_empty() {
            read.push(char::REPLACEMENT_CHARACTER, from[at]);
            at += chunk.invalid().len();
        }
    }
    read.from.push(text.len());
    Some(read)
}

/// `text` with its HTML character references decoded, numeric and named, and `None` where it
/// holds none. Any other `&` stays as written.
fn references_decoded(text: &str) -> Option<Reading> {
    if !text.contains('&') {
        return None;
    }
    let mut read = Reading::with_room(text.len());
    let mut decoded = false;
    let mut at = 0;
    while let Some(one) = text[at..].chars().next() {
        let after = &text[at + one.len_utf8()..];
        let spelled = (one == '&')
            .then(|| number(after).or_else(|| named(after)))
            .flatten();
        if let Some((characters, len)) = spelled {
            for character in characters.into_iter().flatten() {
                read.push(character, at);
            }
            decoded = true;
            at += 1 + len;
        } else {
            read.push(one, at);
            at += one.len_utf8();
        }
    }
    read.from.push(text.len());
    decoded.then_some(read)
}

/// The characters a reference spells, and the bytes after its `&` it takes.
type Spelled = ([Option<char>; 2], usize);

/// What the numeric reference whose text after its `&` starts `after` spells: `#103;` or `#x67;`,
/// with or without the `;`, however many noughts it leads with.
fn number(after: &str) -> Option<Spelled> {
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
    let one = u32::from_str_radix(&body[..digits], radix)
        .ok()
        .and_then(char::from_u32)?;
    let end = usize::from(body[digits..].starts_with(';'));
    Some(([Some(one), None], after.len() - body.len() + digits + end))
}

/// What the named reference whose text after its `&` starts `after` spells, by HTML's own table:
/// the longest name there, which has its `;` or is one of the old ones read without.
fn named(after: &str) -> Option<Spelled> {
    let letters = after
        .bytes()
        .take(LONGEST_NAME)
        .take_while(u8::is_ascii_alphanumeric)
        .count();
    let end = letters + usize::from(after[letters..].starts_with(';'));
    (1..=end).rev().find_map(|len| {
        // The table holds the front of each name too, spelling nothing.
        let (first, second) = *html5ever::data::NAMED_ENTITIES.get(&after[..len])?;
        let character = |code: u32| (code > 0).then(|| char::from_u32(code)).flatten();
        character(first).map(|first| ([Some(first), character(second)], len))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secrets::forphone::masked_for_a_phone;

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

    #[test]
    fn a_text_encoded_past_the_layers_read_is_not_shown() {
        let nested = |layers: usize| format!("%{}41", "25".repeat(layers - 1));
        assert!(readings(&nested(LAYERS), MOST_READ_BYTES).is_some());
        assert!(readings(&nested(LAYERS + 1), MOST_READ_BYTES).is_none());
        let text = nested(LAYERS + 1);
        assert_eq!(masked_for_a_phone(&text).as_deref(), Some("***"));
        assert_eq!(masked_for_a_phone(&format!("one\n{text}")), None);
    }

    #[test]
    fn a_text_whose_readings_hold_more_bytes_than_are_read_is_in_doubt() {
        // Its one reading is four bytes.
        assert!(readings("%41bcd", 4).is_some());
        assert!(readings("%41bcd", 3).is_none());
        // With nothing to decode there is no reading, however long the text.
        assert!(readings("plain words, 100% of them", 0).is_some_and(|all| all.is_empty()));
    }
}
