// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A private key's whole block**, for the masks of a text a phone reads ([`super`]): from the
//! line it begins with to the line it ends with, since the lines between have no shape of their
//! own.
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

/// The first or the last line of a private key, up to the dashes that close it: PEM's, OpenSSH's,
/// PGP's (`KEY BLOCK`) and SSH2's (four dashes and a blank). A blank in it may be gone where a
/// screen's rows were joined.
const LINE: &str = r"-{4,}[ \t]?(BEGIN|END)[ \t]?[A-Z0-9 \t]*PRIVATE[ \t]?KEY";

/// [`LINE`], closed.
static EDGE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(r"{LINE}(?:[ \t]?BLOCK)?[ \t]?-{{4,5}}"))
        .expect("the pattern of a key's edge is valid")
});

/// [`LINE`] on a screen, whose edge may cut what closes it, and the lines of a PuTTY key's file:
/// the first of the file and of the key in it, which begin one, and its last.
static ON_A_SCREEN: LazyLock<Regex> = LazyLock::new(|| {
    let lines = if super::ON {
        format!(r"{LINE}|(?<putty>PuTTY-User-Key-File-[0-9]|Private-Lines:)|Private-(?:MAC|Hash):")
    } else {
        r"-----(BEGIN|END)[A-Z0-9 _-]{0,100}PRIVATE ?KEY(?<putty>\n)?".to_owned()
    };
    Regex::new(&lines).expect("the pattern of a key's lines on a screen is valid")
});

/// **Each first or last line of a private key in `joined`**, a screen's text whose rows were
/// joined, in order: true for one that begins a key.
pub(super) fn lines_on_a_screen(joined: &str) -> Vec<bool> {
    ON_A_SCREEN
        .captures_iter(joined)
        .map(|line| {
            line.name("putty").is_some()
                || line.get(1).is_some_and(|which| which.as_str() == "BEGIN")
        })
        .collect()
}

/// Each stretch of `text` a private key's block holds, a line at a time.
pub(super) fn found_in(text: &str) -> Vec<Range<usize>> {
    blocks(text)
        .into_iter()
        .flat_map(|block| by_line(text, block))
        .collect()
}

/// Each private key's block in `text`, whole, in order.
pub(super) fn blocks(text: &str) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    // Where the key now open began, and where the last one closed.
    let mut open = None;
    let mut closed = 0;
    for edge in EDGE.captures_iter(text) {
        let (Some(whole), Some(which)) = (edge.get(0), edge.get(1)) else {
            continue;
        };
        if which.as_str() == "BEGIN" {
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
        let shown = masked_for_a_phone(text).expect("a key is masked, and the rest is shown");
        for line in BODY.lines() {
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
}
