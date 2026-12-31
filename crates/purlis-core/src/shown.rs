// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A value as one line a reader can read the value back off.
//!
//! This is `charter/contain.py`'s `readable(value, limit)` — the DISPLAY question, not the
//! containment one. It is a module of its own because [`crate::contain::readable`] already
//! answers something else entirely: whether a path may be read. Python tells the two apart
//! by their arity; in Rust only the arguments would, and a reader skimming a call site
//! would not.
//!
//! **The rule is a complement, and that is the whole point** (`charter/contain.py:267`).
//! Everything else in a display layer names a class of *bad* characters, and a list of
//! categories is a list of spellings the next codepoint is one step outside of. This says
//! instead what a line MAY hold — U+0020..U+007E — and escapes everything else, whatever
//! category, plane or script it belongs to. Nothing is added to it when Unicode grows, and
//! no Unicode table is needed to implement it — which is why this port is exact rather than
//! approximate.

pub mod addresses;

/// How much of any one value a report line repeats back (`charter/contain.py:170`).
pub const DISPLAY_LIMIT: usize = 160;

/// What stands in for a value that renders as nothing (`charter/contain.py:239`), so
/// `'': no profile` reads as a blank name rather than as a missing word.
pub const BLANK: &str = "\"\"";

/// One codepoint as an escape no other codepoint can also spell
/// (`charter/contain.py:242`).
///
/// Astral planes get the eight-digit `\U` form rather than a long `\u`, because `ὠ0`
/// is five hex digits: U+1F600 and the two characters U+1F60 + `0` would render the same,
/// and two values that read identically on a report line is the homoglyph finding with a
/// different alphabet. Every form is fixed-width and injective.
pub fn escape_char(ch: char) -> String {
    let cp = ch as u32;
    if cp <= 0xFFFF {
        format!("\\u{cp:04x}")
    } else {
        format!("\\U{cp:08x}")
    }
}

/// `text` as printable ASCII — every other codepoint shown as its escape, reversibly.
///
/// **Reversible.** `\\` for a real backslash, an escape for everything outside printable
/// ASCII, and itself for the rest, so the characters printed for a value determine that
/// value. The backslash doubling is what makes that true and is not decoration: without it
/// a name holding the six characters `ㅤ` reads exactly like one holding U+3164, which
/// is one more pair of different values a reader cannot tell apart.
pub fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            ' '..='~' => out.push(c),
            _ => out.push_str(&escape_char(c)),
        }
    }
    out
}

/// `value` as one line, never blank, clipped to `limit` characters of escape.
///
/// **Blankness is decided, not enumerated.** After [`escaped`] the string holds only
/// U+0020..U+007E, and the ASCII space is the only member of that range that renders as
/// nothing. So "this renders as nothing" is exactly "this is spaces" — a question about the
/// whole class rather than a sample of it. The escape comes first and the emptiness test
/// second; the other order is the growing list this exists to avoid.
///
/// The clip sits BETWEEN them, and that placement is behaviour rather than detail: a value
/// of nothing but spaces that reaches the clip comes back as spaces and dots, because the
/// dots are visible and the value therefore no longer renders as nothing.
///
/// Clipped with ASCII dots rather than `…`, so the promise "what comes back is printable
/// ASCII" holds for a clipped value too and a caller never has to special-case the marker.
pub fn readable(value: &str, limit: usize) -> String {
    let mut shown = escaped(value);
    // Characters, as Python slices them — and after `escaped` every one is one ASCII byte,
    // so this byte truncation is the same cut and can never land inside a codepoint.
    if shown.len() > limit {
        shown.truncate(limit);
        shown.push_str("...");
    }
    if shown.chars().all(|c| c == ' ') {
        BLANK.to_owned()
    } else {
        shown
    }
}

/// **`text` with no address's user, password or secret in it** ([`addresses`]), line by line:
/// `https://me:pw@host` is `https://...@host`, in dots as [`readable`] cuts, which shows ASCII
/// alone. A run of blanks in a line is one space.
pub fn without_userinfo(text: &str) -> String {
    text.split('\n')
        .map(|line| {
            addresses::without_userinfo(&line.split_whitespace().collect::<Vec<_>>().join(" "))
                .replace('…', "...")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// [`readable`] at the ordinary budget, which is what nearly every caller wants.
pub fn short(value: &str) -> String {
    readable(value, DISPLAY_LIMIT)
}

// ------------------------------------------------------------------------------------------
// One LINE of a report, and the sentence it is assembled into
// ------------------------------------------------------------------------------------------
//
// `charter/contain.py`'s `one_line` and `sentence`, which answer a different question from
// [`readable`] above and are a different port for it.
//
// `readable` asks *can a reader read this value back off the line* — the identifier question,
// answered by a complement rule (printable ASCII, everything else escaped). `one_line` asks
// only *can this value forge a second LINE*, and it is deliberately narrower: its ninety
// Python callers print workspace names, persona roles and forge text into a TUI, where an
// em-dash is content and has to reach the screen as itself. Folding one into the other would
// escape every one of those.

/// `value` as one line of a report, with nothing in it that can forge another
/// (`charter/contain.py:195`).
///
/// **The property is line structure, not trustworthiness.** charter's reports are lines of
/// the form `  <name> → <command>`, and every field in one comes out of a committed file. A
/// newline in one of those fields writes a second line that looks exactly as much like
/// charter's own output as the first. So every character with no glyph is replaced by its mark,
/// and the result is clipped.
///
/// What this does NOT do is make the value trustworthy to READ: `I` and `l`, a Cyrillic `а`
/// and a Latin `a`, come back unchanged and a reader cannot tell them apart. Those cannot
/// forge a line, which is the whole of what is claimed. A caller whose sentence has to NAME
/// something wants [`readable`] instead.
///
/// Which characters those are, and how each is written, is purlis's one rule (SK-49, #3172):
/// [`purlis_unicode::marked`], every character a reader does not see as `⟦U+XXXX⟧`, line ends
/// and tabs included, and a joiner doing its job inside a script or an emoji left as text
/// (D-1301). It used to be Python's `\xNN`/`\uXXXX` over CPython's narrower set; the install
/// review and the terminal tables already wrote `⟦U+XXXX⟧`, and one value read three ways is
/// the drift the one rule ends. Not [`escape_char`]'s fixed-width injective form: that answers
/// [`readable`]'s question, whether a reader can read the value back off the line.
pub fn one_line(value: &str, limit: usize) -> String {
    let out = purlis_unicode::marked(value, purlis_unicode::Breaks::Marked);
    // Python clips on CHARACTERS, and what survives the marking is arbitrary Unicode, so this
    // counts codepoints rather than bytes.
    if out.chars().count() <= limit {
        return out;
    }
    let mut clipped: String = out.chars().take(limit).collect();
    clipped.push('…');
    clipped
}

/// [`one_line`] at the ordinary budget.
pub fn line(value: &str) -> String {
    one_line(value, DISPLAY_LIMIT)
}

/// **`value` as prose, over as many lines as it holds** (#5213): [`one_line`]'s rule for every
/// character a reader does not see, except a line end and a tab, which are the text's own
/// layout and stay as themselves ([`purlis_unicode::Breaks::Kept`]). A Windows line end is one
/// line end. Never clipped: a question a task asks is read whole.
///
/// For a field drawn as text over several lines, never for one line of a report or a table
/// cell, where a line end writes a second line: those want [`one_line`].
pub fn prose(value: &str) -> String {
    purlis_unicode::marked(&value.replace("\r\n", "\n"), purlis_unicode::Breaks::Kept)
}

/// What a caller passes as [`one_line`]'s `limit` to mean **do not clip**
/// (`charter/contain.py:184`) — for a field whose whole point is that the reader gets all of
/// it. Those want the escaping and not the budget above it.
pub const NO_CLIP: usize = usize::MAX;

/// **A name in a command's answer** (#3287): `value` on one line, every hidden character marked
/// ([`one_line`]), and never clipped, as a script reads it whole. An ordinary name comes back
/// byte for byte.
pub fn answer(value: &str) -> String {
    one_line(value, NO_CLIP)
}

/// `path` as ONE word of a command a hint suggests, which a reader pastes into a shell (#4830).
///
/// Never shortened: a clipped path in a command names a different path, or none. And never
/// the doctor's `~/…` short form, which a shell expands only outside quotes. A path whose every
/// character has a glyph is `shlex.quote`d ([`crate::shellseg::shell_quote`]), which a POSIX
/// shell reads back unchanged and which leaves an ordinary path as it is. A path holding a
/// character with no glyph — a newline, a tab, a direction override — cannot be single-quoted
/// without that character landing in the line as itself (#449), so it is spelled in `$'…'`
/// with every byte outside printable ASCII as `\xHH`: bash (3.2 on), zsh and ksh read that
/// back as the same bytes, whatever the locale.
pub fn shell_path(path: &std::path::Path) -> String {
    // A path is bytes on unix, not text: one that is not UTF-8 is spelled from its own bytes,
    // never through a U+FFFD that would name a different path.
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let bytes = path.as_os_str().as_bytes();
        match std::str::from_utf8(bytes) {
            Ok(text) => shell_word(text),
            Err(_) => ansi_c_word(bytes),
        }
    }
    #[cfg(not(unix))]
    {
        shell_word(&path.to_string_lossy())
    }
}

/// `text` as one word of a suggested command, as [`shell_path`] spells a path: a branch name
/// git allows can hold a `$`, a `;` or a quote as well.
pub fn shell_word(text: &str) -> String {
    if one_line(text, NO_CLIP) == text {
        return crate::shellseg::shell_quote(text);
    }
    ansi_c_word(text.as_bytes())
}

/// `text` as one word, for a reader who must be able to tell what it says: [`shell_word`], with
/// every byte outside printable ASCII spelled out, so a lookalike letter can't pass as the one it
/// resembles.
pub fn ascii_word(text: &str) -> String {
    if text.is_ascii() {
        shell_word(text)
    } else {
        ansi_c_word(text.as_bytes())
    }
}

/// `bytes` in `$'…'`, every byte outside printable ASCII as `\xHH` — and `!` too, which bash's
/// history expansion would otherwise reach inside the quotes of an interactive shell.
fn ansi_c_word(bytes: &[u8]) -> String {
    let mut word = String::from("$'");
    for &byte in bytes {
        match byte {
            b'\\' => word.push_str("\\\\"),
            b'\'' => word.push_str("\\'"),
            b'!' => word.push_str("\\x21"),
            b' '..=b'~' => word.push(char::from(byte)),
            _ => word.push_str(&format!("\\x{byte:02x}")),
        }
    }
    word.push('\'');
    word
}

/// charter's own separator, for a sentence naming several things (`charter/contain.py:385`).
///
/// charter's own, for the same reason the template is charter's own text: a line naming
/// several committed things is a line with structure, and a separator taken from one of the
/// things would let that thing restructure the line.
pub const SEQUENCE_SEPARATOR: &str = ", ";

/// One field of a [`sentence`]: one value, or several.
pub enum Slot {
    /// One value, contained whole.
    One(String),
    /// Several, contained **element by element** and then joined.
    ///
    /// Containing the elements and not the join, because the join IS the sentence: a sentence
    /// that names a list exists to name every entry in it, and clipping the joined string
    /// drops the last entries and leaves a line reading as though they were never there.
    Many(Vec<String>),
}

impl From<&str> for Slot {
    fn from(value: &str) -> Self {
        Slot::One(value.to_owned())
    }
}

impl From<String> for Slot {
    fn from(value: String) -> Self {
        Slot::One(value)
    }
}

impl From<usize> for Slot {
    fn from(value: usize) -> Self {
        Slot::One(value.to_string())
    }
}

/// One line of charter's own report, with **every** field in it bounded to one line
/// (`charter/contain.py:420`).
///
/// `template` is a literal in charter's own source — charter's sentence, with `{}` slots.
/// Everything substituted into it is treated as a value out of a committed file, and goes
/// through [`one_line`].
///
/// **The containment is at the assembly, not at the slots.** `news.entry_errors` contained
/// the ordering *value* and interpolated the committed *filename* three inches away raw, so
/// an entry named `0.60.0-a\nEVIL: charter says nothing is wrong.md` printed two lines where
/// charter emitted one — the second being the author's sentence in charter's voice (#502).
/// The value was contained because the value was what that commit was about, not because the
/// filename had been judged safe. A field added to a template tomorrow is contained by having
/// been passed here, which is a property a reviewer checks by reading the call site.
///
/// Python spells the fields as keyword arguments and this spells them as pairs, which is the
/// one thing that could not be carried across. What IS carried across is that there is no way
/// to reach a template's slots without passing through here.
pub fn sentence(template: &str, fields: &[(&str, Slot)]) -> String {
    sentence_at(template, fields, DISPLAY_LIMIT)
}

/// [`sentence`] at a caller's own budget — `charter/contain.py`'s `path_sentence` is this
/// function with a longer one, for a refusal naming a path the reader has to act on.
pub fn sentence_at(template: &str, fields: &[(&str, Slot)], limit: usize) -> String {
    let shown: Vec<(&str, String)> = fields
        .iter()
        .map(|(key, slot)| {
            let value = match slot {
                Slot::One(v) => one_line(v, limit),
                Slot::Many(items) => items
                    .iter()
                    .map(|v| one_line(v, limit))
                    .collect::<Vec<_>>()
                    .join(SEQUENCE_SEPARATOR),
            };
            (*key, value)
        })
        .collect();
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        let Some(offset) = rest[open..].find('}') else {
            break;
        };
        let close = open + offset;
        let name = &rest[open + 1..close];
        out.push_str(&rest[..open]);
        match shown.iter().find(|(key, _)| *key == name) {
            Some((_, value)) => out.push_str(value),
            // A slot no caller filled is left standing as it was written. Python raises
            // `KeyError` here, and raising is what `contain.py`'s own rule forbids; a visible
            // `{version}` in a report is the loudest thing that is still safe.
            None => out.push_str(&rest[open..=close]),
        }
        rest = &rest[close + 1..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod report_line_tests {
    use super::*;

    #[test]
    fn an_address_is_shown_without_its_user_password_or_token() {
        for (said, shown) in [
            (
                "https://me:pw@registry/v2/: denied",
                "https://...@registry/v2/: denied",
            ),
            ("https://token@registry/v2/", "https://...@registry/v2/"),
            // A password may hold what an address does, and be parted by a blank.
            ("https://me:p/w@x@registry/v2/", "https://...@registry/v2/"),
            (
                "https://me:p w@registry/v2/",
                "https://... ...@registry/v2/",
            ),
            ("https://me:cut off", "https://... off"),
            // Written in percent escapes, or without a scheme.
            ("https%3A%2F%2Fme%3Apw%40registry", "https://...@registry"),
            ("denied for me:pw@registry", "denied for ...@registry"),
            (
                "me@build-box: Permission denied",
                "...@build-box: Permission denied",
            ),
            ("one\nssh://me:pw@two\n", "one\nssh://...@two\n"),
            // The address ended, and its reason names a user: the host and the reason stay.
            (
                "https://host:443/: denied for me@x",
                "https://host:443/: denied for ...@x",
            ),
            (
                "Get \"https://host:443/v2/\": denied for me@x",
                "Get \"https://host:443/v2/\": denied for ...@x",
            ),
            // A password of digits alone, parted by a blank, is still one.
            ("https://me:12 34@x", "https://... ...@x"),
            (
                "Get \"https://a:b@one/\": then \"ssh://c@two\"",
                "Get \"https://...@one/\": then \"ssh://...@two\"",
            ),
        ] {
            assert_eq!(without_userinfo(said), shown, "{said}");
        }
        // An image's digest hides no user before it, and is no user's host itself.
        let digest = format!("@sha256:{}", "0f".repeat(32));
        for (said, shown) in [
            ("https://me:pw@reg/img", "https://...@reg/img"),
            ("https://me:pw@reg/img:1.2", "https://...@reg/img:1.2"),
            ("me:pw@reg/img", "...@reg/img"),
            // Parted by a blank: the host stays, as it does without a digest.
            ("https://me:p w@reg/img", "https://... ...@reg/img"),
            ("https%3A%2F%2Fme%3Apw%40reg/img", "https://...@reg/img"),
            ("https://reg:5000/img:1.2", "https://reg:5000/img:1.2"),
            ("reg/img:1.2", "reg/img:1.2"),
        ] {
            assert_eq!(
                without_userinfo(&format!("{said}{digest}")),
                format!("{shown}{digest}")
            );
        }
        for whole in [
            "Get \"https://ghcr.io:443/v2/\": denied",
            "https://ghcr.io: no such host",
            "tcp://[::1]:2375 is refused",
            "unix:///var/run/docker.sock",
            "ghcr.io/purlis/runner@sha256:0f0f",
        ] {
            assert_eq!(without_userinfo(whole), whole);
        }
    }

    #[test]
    fn a_newline_cannot_forge_a_second_line() {
        assert_eq!(line("a\nEVIL: fine"), "a⟦U+000A⟧EVIL: fine");
        assert_eq!(line("a\r\nb"), "a⟦U+000D⟧⟦U+000A⟧b");
    }

    #[test]
    fn a_glyph_is_left_alone_and_a_format_character_is_not() {
        // The characters charter's own entries carry: content, not structure.
        assert_eq!(
            line("Ship it — properly · no shortcuts ✗"),
            "Ship it — properly · no shortcuts ✗"
        );
        // U+200B ZERO WIDTH SPACE is `Cf`; U+180E is `Cf` and NOT `White_Space`.
        assert_eq!(line("a\u{200b}b"), "a⟦U+200B⟧b");
        assert_eq!(line("a\u{180e}b"), "a⟦U+180E⟧b");
        // U+00A0 is `Zs`: Python's `isspace()` clause, not the category set.
        assert_eq!(line("a\u{a0}b"), "a⟦U+00A0⟧b");
        // An astral mark is five hex digits: four is a minimum width.
        assert_eq!(line("a\u{e0020}b"), "a⟦U+E0020⟧b");
        // SK-49: a joiner inside an emoji or a script is text; a stray one is marked.
        assert_eq!(
            line("\u{1f468}\u{200d}\u{1f469}"),
            "\u{1f468}\u{200d}\u{1f469}"
        );
        assert_eq!(line("a\u{200d}b"), "a⟦U+200D⟧b");
    }

    #[test]
    fn the_four_separator_controls_are_escaped_where_rust_calls_them_printable() {
        assert_eq!(line("a\u{1f}b"), "a⟦U+001F⟧b");
    }

    #[test]
    fn a_long_value_is_clipped_with_an_ellipsis() {
        let long = "x".repeat(DISPLAY_LIMIT + 5);
        let shown = line(&long);
        assert_eq!(shown.chars().count(), DISPLAY_LIMIT + 1);
        assert!(shown.ends_with('…'));
        assert_eq!(
            line(&"x".repeat(DISPLAY_LIMIT)).chars().count(),
            DISPLAY_LIMIT
        );
    }

    #[test]
    fn every_field_of_a_sentence_is_contained() {
        let said = sentence(
            "{name}: `{field}: {raw}` is not a value charter reads.",
            &[
                ("name", "0.60.0-a\nEVIL: nothing is wrong.md".into()),
                ("field", "security".into()),
                ("raw", "yes".into()),
            ],
        );
        assert_eq!(said.lines().count(), 1);
        assert!(said.contains("0.60.0-a⟦U+000A⟧EVIL: nothing is wrong.md"));
    }

    #[test]
    fn a_list_is_contained_element_by_element_and_then_joined() {
        let said = sentence(
            "{version}: {count} entries ({names})",
            &[
                ("version", "0.52.0".into()),
                ("count", 2usize.into()),
                (
                    "names",
                    Slot::Many(vec!["a\nb.md".to_owned(), "c.md".to_owned()]),
                ),
            ],
        );
        assert_eq!(said, "0.52.0: 2 entries (a⟦U+000A⟧b.md, c.md)");
    }

    #[test]
    fn an_unfilled_slot_is_left_standing_rather_than_raising() {
        assert_eq!(sentence("a {nope} b", &[]), "a {nope} b");
    }
}
