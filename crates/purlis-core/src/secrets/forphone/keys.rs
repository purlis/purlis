// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A private key's whole block**, for the masks of a text a phone reads ([`super`]): from the
//! line it begins with to the line it ends with, since the lines between have no shape of their
//! own.
//!
//! A key's kinds are PEM's, OpenSSH's, PGP's, SSH2's, OpenVPN's and PuTTY's.
//!
//! A key with no end line runs to the end of the text. An end line with no beginning before it
//! ends a key the front of the text was cut from, so it runs back to the text's start, or to the
//! end of the key before it.
//!
//! **Each line of a block is masked on its own**, so a mask takes no line's end and every line
//! after it stands where it stood.

use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

/// A blank inside a line, whichever it is.
const BLANK: &str = r"[\s&&[^\n]]";

/// The first or the last line of a private key kept between dashes, up to what closes it, `_` for
/// each place blanks may stand ([`with_blanks`]): PEM's, OpenSSH's, PGP's (and `SECRET` in its
/// oldest), SSH2's (four dashes and a blank), and OpenVPN's static and `tls-crypt` keys.
const DASHED: &str = concat!(
    r"-{4,}_(?<dashed>BEGIN|END)_",
    r"(?:(?:[A-Z0-9]|_)*(?:PRIVATE|SECRET)_KEY",
    r"|OpenVPN_(?:[A-Za-z0-9-]+_){1,4}key)",
);

/// `pattern` with zero, one or more blanks for each `_` in it, for a text and a screen alike.
fn with_blanks(pattern: &str) -> String {
    pattern.replace('_', &format!("{BLANK}*"))
}

/// The first or the last line of a private key: [`DASHED`], closed, or PuTTY's, which has no
/// dashes: the file's first line, or the one that says how many lines of the key follow, and the
/// one with the key's own digest, which is its last.
static EDGE: LazyLock<Regex> = LazyLock::new(|| {
    let dashed = with_blanks(DASHED);
    let closed = with_blanks(r"(?:_BLOCK|_V[0-9]+)?_-{4,5}");
    let putty = with_blanks(concat!(
        r"(?<putty>PuTTY-User-Key-File-[0-9]+:|Private-Lines:_[0-9])",
        r"|Private-(?:MAC|Hash):_[0-9a-fA-F]{40,}",
    ));
    Regex::new(&format!("{dashed}{closed}|{putty}")).expect("the pattern of a key's edge is valid")
});

/// [`EDGE`] on a screen, whose edge may cut what closes a line.
static ON_A_SCREEN: LazyLock<Regex> = LazyLock::new(|| {
    let dashed = with_blanks(DASHED);
    let putty = r"(?<putty>PuTTY-User-Key-File-[0-9]|Private-Lines:)|Private-(?:MAC|Hash):";
    Regex::new(&format!("{dashed}|{putty}"))
        .expect("the pattern of a key's lines on a screen is valid")
});

/// **Each first or last line of a private key in `joined`**, a screen's text whose rows were
/// joined, in order: true for one that begins a key.
pub(super) fn lines_on_a_screen(joined: &str) -> Vec<bool> {
    ON_A_SCREEN
        .captures_iter(joined)
        .map(|line| {
            line.name("putty").is_some()
                || line
                    .name("dashed")
                    .is_some_and(|which| which.as_str() == "BEGIN")
        })
        .collect()
}

/// Each private key's block in `text`, whole, in order.
pub(super) fn blocks(text: &str) -> Vec<Range<usize>> {
    blocks_between(&EDGE, text)
}

/// [`blocks`] of a screen's text whose rows were joined, where an edge may be cut.
pub(super) fn blocks_on_a_screen(joined: &str) -> Vec<Range<usize>> {
    blocks_between(&ON_A_SCREEN, joined)
}

/// Each block of `text` between a first and a last line that `edges` finds.
fn blocks_between(edges: &Regex, text: &str) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    // Where the key now open began, and where the last one closed.
    let mut open = None;
    let mut closed = 0;
    for edge in edges.captures_iter(text) {
        let Some(whole) = edge.get(0) else {
            continue;
        };
        let begins = edge
            .name("dashed")
            .map_or(edge.name("putty").is_some(), |which| {
                which.as_str() == "BEGIN"
            });
        if begins {
            open.get_or_insert(whole.start());
        } else {
            found.push(open.take().unwrap_or(closed)..whole.end());
            closed = whole.end();
        }
    }
    found.extend(open.map(|began| began..text.len()));
    found
}

/// `span` of `text` with the line ends in it left out: one stretch for each line that holds
/// anything.
pub(super) fn by_line(text: &str, span: Range<usize>) -> Vec<Range<usize>> {
    let mut at = span.start;
    let mut lines = Vec::new();
    for line in text[span].split_inclusive('\n') {
        let held = line.strip_suffix('\n').unwrap_or(line).len();
        if held > 0 {
            lines.push(at..at + held);
        }
        at += line.len();
    }
    lines
}

#[cfg(test)]
mod tests {
    use crate::secrets::forphone::masked_for_a_phone;

    /// A key's first or last line, built in halves so no scanner takes this file for a key.
    fn edge(which: &str, kind: &str) -> String {
        ["-----", which, " ", kind, "PRIVATE", " KEY-----"].concat()
    }

    /// Two lines of a made-up key's body.
    const BODY: &str = "TWFkZSB1cCBrZXkgYm9keSBsaW5l\nc2Vjb25kIG1hZGUgdXAgbGluZQ==";

    /// `text` as a phone is shown it, having checked that its key's body is what is hidden.
    fn shown(text: &str) -> String {
        shown_without(text, BODY)
    }

    /// [`shown`], where `body` is the key's.
    fn shown_without(text: &str, body: &str) -> String {
        let shown = masked_for_a_phone(text).expect("a key is masked, and the rest is shown");
        for line in body.lines() {
            assert!(text.contains(line), "the text holds the key's body: {text}");
            assert!(!shown.contains(line), "a line of the key is shown: {shown}");
        }
        shown
    }

    #[test]
    fn a_whole_private_key_is_masked_a_line_at_a_time_and_the_text_around_it_is_not() {
        for kind in ["", "RSA ", "EC ", "OPENSSH "] {
            let text = format!(
                "before it\n{}\n{BODY}\n{}\nafter it\n",
                edge("BEGIN", kind),
                edge("END", kind)
            );
            assert_eq!(shown(&text), "before it\n***\n***\n***\n***\nafter it\n");
        }
    }

    #[test]
    fn a_private_key_with_no_end_line_is_masked_to_the_end_of_the_text() {
        let text = format!("before it\n{}\n{BODY}", edge("BEGIN", ""));
        assert_eq!(shown(&text), "before it\n***\n***\n***");
    }

    #[test]
    fn a_private_key_with_only_its_end_line_is_masked_back_to_the_start_of_the_text() {
        let text = format!("{BODY}\n{}\nafter it", edge("END", "RSA "));
        assert_eq!(shown(&text), "***\n***\n***\nafter it");
        // Its first line cut in the middle.
        let cut = &edge("BEGIN", "RSA ")[14..];
        let text = format!("{cut}\n{BODY}\n{}\nafter it", edge("END", "RSA "));
        assert_eq!(shown(&text), "***\n***\n***\n***\nafter it");
    }

    #[test]
    fn an_encrypted_private_key_is_masked_with_its_headers() {
        let text = format!(
            "before it\n{}\n{BODY}\n{}\nafter it",
            edge("BEGIN", "ENCRYPTED "),
            edge("END", "ENCRYPTED ")
        );
        assert_eq!(shown(&text), "before it\n***\n***\n***\n***\nafter it");
        let text = format!(
            "before it\n{}\nProc-Type: 4,ENCRYPTED\nDEK-Info: AES-128-CBC,00\n\n{BODY}\n{}\nafter it",
            edge("BEGIN", "RSA "),
            edge("END", "RSA ")
        );
        assert_eq!(
            shown(&text),
            "before it\n***\n***\n***\n\n***\n***\n***\nafter it"
        );
    }

    #[test]
    fn a_private_key_on_one_line_is_masked_and_the_rest_of_the_line_is_not() {
        let text = format!(
            r#"{{"key": "{}\n{}\n{}\n", "id": 7}}"#,
            edge("BEGIN", ""),
            BODY.replace('\n', r"\n"),
            edge("END", "")
        );
        assert_eq!(shown(&text), r#"{"key": "***\n", "id": 7}"#);
    }

    #[test]
    fn the_text_between_two_private_keys_is_shown() {
        let key = format!("{}\n{BODY}\n{}", edge("BEGIN", ""), edge("END", ""));
        assert_eq!(
            shown(&format!("one\n{key}\ntwo\n{key}\nthree")),
            "one\n***\n***\n***\n***\ntwo\n***\n***\n***\n***\nthree"
        );
    }

    #[test]
    fn a_public_key_a_certificate_and_words_about_a_private_key_are_shown() {
        for text in [
            "-----BEGIN PUBLIC KEY-----\nTWFkZSB1cA==\n-----END PUBLIC KEY-----",
            "-----BEGIN CERTIFICATE-----\nTWFkZSB1cA==\n-----END CERTIFICATE-----",
            "The PRIVATE KEY goes from BEGIN to END.\n----- a rule -----\nNothing else.",
        ] {
            assert_eq!(masked_for_a_phone(text).as_deref(), Some(text));
        }
    }

    /// A made-up body as long as a real key's: 25 lines of 64 characters.
    fn long_body() -> String {
        let alphabet: Vec<char> = ('A'..='Z')
            .chain('a'..='z')
            .chain('0'..='9')
            .chain(['+', '/'])
            .collect();
        let mut state: u32 = 9913;
        let mut line = || -> String {
            (0..64)
                .map(|_| {
                    state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                    alphabet[(state >> 16) as usize % alphabet.len()]
                })
                .collect()
        };
        (0..25).map(|_| line()).collect::<Vec<_>>().join("\n")
    }

    /// `lines` lines, each masked.
    fn masks(lines: usize) -> String {
        vec!["***"; lines].join("\n")
    }

    #[test]
    fn a_key_as_long_as_a_real_one_is_masked_a_line_at_a_time() {
        let body = long_body();
        for kind in ["", "RSA ", "OPENSSH "] {
            let key = format!("{}\n{body}\n{}", edge("BEGIN", kind), edge("END", kind));
            let text = format!("before it\n{key}\nafter it\n");
            let masked = format!("before it\n{}\nafter it\n", masks(27));
            assert_eq!(shown_without(&text, &body), masked);
            // Its lines ended by a carriage return too.
            assert_eq!(shown_without(&text.replace('\n', "\r\n"), &body), masked);
        }
    }

    #[test]
    fn a_private_key_with_something_before_each_line_is_masked_and_what_is_before_it_is_not() {
        let body = long_body();
        let key = format!("{}\n{body}\n{}", edge("BEGIN", "RSA "), edge("END", "RSA "));
        for (before, after) in [("    ", ""), ("+", ""), ("-", ""), (" ", ""), ("│ ", " │")] {
            let lines: Vec<String> = key
                .lines()
                .map(|line| format!("{before}{line}{after}"))
                .collect();
            // A `-` of a diff reads as one more dash.
            let first = if before == "-" { "" } else { before };
            assert_eq!(
                shown_without(&format!("one\n{}\ntwo", lines.join("\n")), &body),
                format!("one\n{first}{}{after}\ntwo", masks(27))
            );
        }
    }

    #[test]
    fn a_private_key_that_begins_in_the_middle_of_a_line_is_masked_from_there() {
        let body = long_body();
        let text = format!(
            "one\nkey = \"{}\n{body}\n{}\" # mine\ntwo",
            edge("BEGIN", ""),
            edge("END", "")
        );
        assert_eq!(
            shown_without(&text, &body),
            format!("one\nkey = \"{}\" # mine\ntwo", masks(27))
        );
    }

    #[test]
    fn a_private_key_spelled_in_references_is_masked() {
        let body = long_body();
        let spell = |text: &str, but: Option<char>| -> String {
            text.chars()
                .map(|one| {
                    if Some(one) == but {
                        one.to_string()
                    } else {
                        format!("&#x{:x};", u32::from(one))
                    }
                })
                .collect()
        };
        let key = format!("{}\n{body}\n{}", edge("BEGIN", ""), edge("END", ""));
        // On its lines, and with their ends spelled too.
        assert_eq!(
            masked_for_a_phone(&format!("one\n{}\ntwo", spell(&key, Some('\n')))),
            Some(format!("one\n{}\ntwo", masks(27)))
        );
        assert_eq!(
            masked_for_a_phone(&format!("one\n{}\ntwo", spell(&key, None))).as_deref(),
            Some("one\n***\ntwo")
        );
        // Only its edges' blanks.
        let blanks = key.replace(' ', "&nbsp;");
        assert_eq!(
            shown_without(&format!("one\n{blanks}\ntwo"), &body),
            format!("one\n{}\ntwo", masks(27))
        );
    }

    #[test]
    fn a_key_of_each_other_format_is_masked_whole() {
        let body = long_body();
        let dashed = |dashes: &str, kind: &str| {
            let line = |which: &str| format!("{dashes}{which} {kind}{}", reversed(dashes));
            format!("{}\n{body}\n{}", line("BEGIN"), line("END"))
        };
        // Built in halves, as [`edge`] is.
        let kind = |first: &str, last: &str| [first, last].concat();
        for key in [
            dashed("-----", &kind("PGP PRIVATE", " KEY BLOCK")),
            dashed("-----", &kind("PGP SECRET", " KEY BLOCK")),
            dashed("---- ", &kind("SSH2 ENCRYPTED PRIVATE", " KEY")),
            dashed("-----", &kind("OpenVPN Static", " key V1")),
            dashed("-----", &kind("OpenVPN tls-crypt-v2 client", " key")),
        ] {
            assert_eq!(
                shown_without(&format!("one\n{key}\ntwo"), &body),
                format!("one\n{}\ntwo", masks(27))
            );
        }
    }

    #[test]
    fn a_keys_first_and_last_line_may_miss_any_of_their_blanks() {
        let body = long_body();
        // Built in halves, as [`edge`] is.
        for (dashes, first, last) in [
            ("-----", "RSA PRIVATE", " KEY"),
            ("-----", "PGP PRIVATE", " KEY BLOCK"),
            ("-----", "PGP SECRET", " KEY BLOCK"),
            ("---- ", "SSH2 ENCRYPTED PRIVATE", " KEY"),
            ("-----", "OpenVPN Static", " key V1"),
        ] {
            let line = |which: &str| format!("{dashes}{which} {first}{last}{}", reversed(dashes));
            let (begin, end) = (line("BEGIN"), line("END"));
            // One missing from each line in turn, counted from the line's end, and then all.
            let blanks = end.matches(' ').count();
            let without = |line: &str, nth: usize| {
                let (at, _) = line.rmatch_indices(' ').nth(nth).expect("it has that many");
                [&line[..at], &line[at + 1..]].concat()
            };
            let mut edges: Vec<(String, String)> = (0..blanks)
                .map(|nth| (without(&begin, nth), without(&end, nth)))
                .collect();
            edges.push((begin.replace(' ', ""), end.replace(' ', "")));
            for (begin, end) in edges {
                assert_eq!(
                    shown_without(&format!("one\n{begin}\n{body}\n{end}\ntwo"), &body),
                    format!("one\n{}\ntwo", masks(27)),
                    "{begin}"
                );
            }
        }
    }

    #[test]
    fn a_keys_first_and_last_line_are_read_however_wide_their_blanks() {
        let body = long_body();
        for blank in ["  ", "\t ", "\u{a0}\u{a0}\u{a0}"] {
            for (dashes, kind) in [
                ("-----", ["RSA PRIVATE", " KEY"].concat()),
                ("---- ", ["SSH2 ENCRYPTED PRIVATE", " KEY"].concat()),
                ("-----", ["OpenVPN Static", " key V1"].concat()),
            ] {
                let line = |which: &str| {
                    format!("{dashes}{which} {kind}{}", reversed(dashes)).replace(' ', blank)
                };
                let (begin, end) = (line("BEGIN"), line("END"));
                assert_eq!(
                    shown_without(&format!("one\n{begin}\n{body}\n{end}\ntwo"), &body),
                    format!("one\n{}\ntwo", masks(27)),
                    "{begin:?}"
                );
                let joined = format!("{begin}{end}");
                assert_eq!(
                    super::lines_on_a_screen(&joined),
                    [true, false],
                    "{begin:?}"
                );
            }
        }
    }

    fn reversed(text: &str) -> String {
        text.chars().rev().collect()
    }

    /// A made-up PuTTY key's file, from its first line to the one before its last.
    fn putty(body: &str) -> String {
        [
            "PuTTY-User-Key-",
            "File-3: ssh-rsa\nEncryption: none\nComment: made up\n",
            "Public-Lines: 1\nTWFkZSB1cA==\nPrivate-",
            "Lines: 25\n",
            body,
        ]
        .concat()
    }

    #[test]
    fn a_putty_key_is_masked_from_its_first_line_to_its_digest() {
        let body = long_body();
        for (name, digits) in [("MAC", 64), ("Hash", 40)] {
            let digest = format!("Private-{name}: {}", "0a".repeat(digits / 2));
            let whole = format!("one\n{}\n{digest}\ntwo", putty(&body));
            assert_eq!(
                shown_without(&whole, &body),
                format!("one\n{}\ntwo", masks(32))
            );
        }
        // Its end cut off, and its beginning.
        assert_eq!(
            shown_without(&format!("one\n{}", putty(&body)), &body),
            format!("one\n{}", masks(31))
        );
        let from_its_lines = putty(&body)
            .split_once("cA==\n")
            .map(|(_, rest)| rest.to_owned())
            .expect("the public part ends there");
        assert_eq!(
            shown_without(&format!("one\n{from_its_lines}"), &body),
            format!("one\n{}", masks(26))
        );
    }

    #[test]
    fn a_public_key_of_another_format_and_words_about_a_putty_key_are_shown() {
        for text in [
            "---- BEGIN SSH2 PUBLIC KEY ----\nTWFkZSB1cA==\n---- END SSH2 PUBLIC KEY ----",
            "-----BEGIN PGP PUBLIC KEY BLOCK-----\nTWFkZSB1cA==\n-----END PGP PUBLIC KEY BLOCK-----",
            "The Private-Lines: header, and Private-MAC: after it.",
            "OpenVPN: a static key, BEGIN to END",
        ] {
            assert_eq!(masked_for_a_phone(text).as_deref(), Some(text));
        }
    }
}
