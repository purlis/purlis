// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Where a path in a sentence ends.** A folder or file name may hold spaces, commas, brackets
//! and quotes, so a path does not end at the first of them. Where its end cannot be known, what
//! follows it on the line goes with it: too much rather than too little.
//!
//! A path in quotes or brackets ends where they close. Otherwise it ends before `: ` (the reason
//! an error gives), `(os error N)`, ` at <a source position>`, the next absolute path, or the end
//! of the line. A path is read within [`WINDOW`], and every look ahead stops at the next place
//! that would ask it again, so a text costs in proportion to its length.

use regex::Regex;

/// The most of a line one path is read in: Linux's own limit on a path.
const WINDOW: usize = 4096;

/// How an absolute or home path begins, in every form a report's text may hold.
const BEGINS: &str = r"(?:/|~[\w.-]*[/\\]|\$HOME[/\\]|\$\{HOME\}[/\\]|%[A-Za-z]+%[/\\]|[A-Za-z]:[/\\]|\\\\|\\Users\\)";

/// A relative source position: `src/plane.rs:3`.
const SOURCE: &str = r"[\w.-]+(?:[/\\][\w.-]+)*\.(?:rs|ts|tsx|js|mjs|cjs|swift):\d";

/// What may open a path, and so stand between a space and it.
const OPENERS: [char; 7] = ['\'', '"', '`', '(', '[', '<', '{'];

fn compiled(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a pattern this module wrote")
}

/// `text` with every absolute and home path replaced, whole, by `with`.
pub(super) fn without_absolute(text: &str, with: &str) -> String {
    static ONCE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let found = ONCE.get_or_init(|| {
        compiled(&format!(
            r#"(?:^|[\s'"`(=:,\[<{{|>])(?P<path>{BEGINS}[^\s])"#
        ))
    });
    replace(text, found, with)
}

/// `text` with every path `found` begins (its `path` group, or the whole match) replaced by
/// `with`, as far as the path may go.
pub(super) fn replace(text: &str, found: &Regex, with: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut done = 0;
    while let Some(caught) = found.captures_at(text, done) {
        let begins = caught.name("path").or_else(|| caught.get(0));
        let Some(start) = begins.map(|begins| begins.start()) else {
            break;
        };
        out.push_str(&text[done..start]);
        out.push_str(with);
        done = end_of(text, done, start);
    }
    out.push_str(&text[done..]);
    out
}

/// Where the path that begins at `start` ends: never before its second character. `done` is where
/// the path before it ended.
fn end_of(text: &str, done: usize, start: usize) -> usize {
    let window = text.floor_char_boundary(start.saturating_add(WINDOW));
    let line = start + line_of(&text[start..window]).len();
    let before = &text[done..start];
    // What of its own word stands before it, and the quote or bracket that word opens with:
    // `"file:///…"`, `(/…`.
    let word = before
        .rsplit(|c: char| c.is_whitespace() || OPENERS.contains(&c))
        .next()
        .unwrap_or_default();
    let opener = before
        .chars()
        .rev()
        .take_while(|c| !c.is_whitespace())
        .find(|c| OPENERS.contains(c));
    let mut end = if is_in_a_name(before, word, &text[start..]) {
        text[start..window]
            .find(|c: char| c.is_whitespace() || "'\"`()<>[]".contains(c))
            .map_or(window, |at| start + at)
    } else {
        opener
            .and_then(|opener| closed_at(&text[..line], start, opener))
            .unwrap_or_else(|| unclosed_end(&text[..line], start))
    };
    // One that runs to the window's edge takes the rest of its line.
    if end == window {
        end += line_of(&text[window..]).len();
    }
    end = start
        + text[start..end]
            .trim_end_matches([',', ';', ':', '.', ' ', '\t'])
            .len();
    end.max(start + text[start..].chars().next().map_or(1, char::len_utf8))
}

/// `text` up to its first line break. One character at a time is searched for, which the standard
/// library does many bytes at once.
fn line_of(text: &str) -> &str {
    let text = text.find('\n').map_or(text, |at| &text[..at]);
    text.find('\r').map_or(text, |at| &text[..at])
}

/// Whether what begins at `rest` is plainly part of something that holds no space: the `//host/…`
/// of an address that is no file's, or a `/home/…` inside a relative path
/// (`app/src/home/Home.tsx`).
fn is_in_a_name(before: &str, word: &str, rest: &str) -> bool {
    if !rest.starts_with('/') || word.to_ascii_lowercase().contains("file:") {
        return false;
    }
    (word.ends_with(':') && rest.starts_with("//"))
        || (before.ends_with(|c: char| c.is_alphanumeric() || "._-".contains(c))
            && !begins_a_path(word))
}

/// Whether `text` starts with a path, after whatever opens it.
fn begins_a_path(text: &str) -> bool {
    static ONCE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    ONCE.get_or_init(|| compiled(&format!(r#"^['"`(\[<{{]*(?:file:)?{BEGINS}[^\s]"#)))
        .is_match(text)
}

/// Where the quote or bracket `opener` opened closes on this line, when it can be told.
fn closed_at(line: &str, start: usize, opener: char) -> Option<usize> {
    let closer = match opener {
        '(' => ')',
        '[' => ']',
        '<' => '>',
        '{' => '}',
        quote => quote,
    };
    // Most unclosed ones are settled without reading the line a character at a time.
    if !line[start..].contains(closer) {
        return None;
    }
    let mut depth = 0usize;
    for (at, c) in line[start..].char_indices().map(|(at, c)| (start + at, c)) {
        if c == opener && opener != closer {
            depth += 1;
        } else if c == closer {
            if depth > 0 {
                depth -= 1;
                continue;
            }
            let after = &line[at + c.len_utf8()..];
            if after.starts_with(char::is_alphanumeric) {
                continue;
            }
            let next = after.find(closer);
            // `'…/the kids' photos'`: the next one closes something, so this one did not.
            let a_later_one_closes = opener == closer
                && next.is_some_and(|next| {
                    next > 0
                        && !after[..next]
                            .ends_with(|c: char| c.is_whitespace() || OPENERS.contains(&c))
                        && !after[next + c.len_utf8()..].starts_with(char::is_alphanumeric)
                });
            if !a_later_one_closes && !goes_on(&after[..next.unwrap_or(after.len())]) {
                return Some(at);
            }
        }
    }
    None
}

/// Where a path no quote or bracket closes ends.
fn unclosed_end(line: &str, start: usize) -> usize {
    for (at, c) in line[start..].char_indices().map(|(at, c)| (start + at, c)) {
        let rest = &line[at + c.len_utf8()..];
        if c == ':' && rest.starts_with(char::is_whitespace) {
            let reason = rest.find(": ").map_or(rest, |next| &rest[..next]);
            if !goes_on(reason) {
                return at;
            }
        }
        if c.is_whitespace() && !rest.starts_with(char::is_whitespace) && ends_before(rest) {
            return at;
        }
    }
    line.len()
}

/// Whether what follows a space is plainly no more of the path before it.
fn ends_before(rest: &str) -> bool {
    static ONCE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let said = ONCE.get_or_init(|| compiled(&format!(r"^(?:\(os error \d|at {SOURCE})")));
    begins_a_path(rest) || said.is_match(rest)
}

/// Whether `text` holds a word that could be a later part of the path before it: one with a
/// separator in it that is no source position, address or path of its own.
fn goes_on(text: &str) -> bool {
    static ONCE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let own = ONCE.get_or_init(|| compiled(&format!(r"^(?:{BEGINS}[^\s]|{SOURCE}|[a-z]+://)")));
    text.split_whitespace().any(|word| {
        word.len() > 1
            && word.contains(['/', '\\'])
            && !own.is_match(word.trim_start_matches(OPENERS))
    })
}

#[cfg(test)]
#[path = "paths_tests.rs"]
mod tests;
