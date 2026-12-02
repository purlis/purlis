// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A word's expansions, read from its source as the shell reads them** (#7752, #7849): where a
//! `${` closes, what each `${…}`, `$name` and `$(…)` can give, every text a word can spell once
//! they are expanded, and a line read with each default taken.
//!
//! A variable's value is unknown, so an expansion is read as what the line itself can make it:
//! empty, or the word that a default, an assignment, an alternate or a replacement writes. What
//! this cannot read for certain, it says so, and the caller refuses.
//!
//! Everything here reads SOURCE text, quotes and escapes still in it, because a quoted `}` or
//! `${` is no brace to the shell (`cat ${y:+'${'}${x:-.charter}/…`). Every walk is bounded by
//! [`MAX_NESTING`] and reads each character a bounded number of times.

use crate::guardcaps::MAX_NESTING;
use crate::shellseg::ansi_c_decode;

/// How many spellings [`spellings`] gives one word before it is too many to check.
pub const MAX_SPELLINGS: usize = 64;

/// Why [`spellings`] could not read a word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unread {
    /// It has more spellings than [`MAX_SPELLINGS`], or nests past [`MAX_NESTING`].
    TooMany,
    /// A `${…}` in it is no form this reads ([`gives`]), or its end cannot be found for certain.
    Unknown,
}

/// What a `${…}` may give, by its body (the text between its braces).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Gives {
    /// Only the variable's own value, or part of it: a plain `${x}`, a trim, a length, a
    /// substring, a case change, an error form (whose word is a message, never the value).
    Own,
    /// The variable's value, or this word, still in source form: a default, an assignment or
    /// an alternate (`:-`, `-`, `:=`, `=`, `:+`, `+`), or a replacement's new text.
    Word(Vec<char>),
    /// A form this does not read: zsh's flags and nested forms (`${(q)x}`, `${${x}…}`,
    /// `${=x}`, `${:-…}`, `${x::=…}`), a bash 5.3 funsub, or anything else.
    Unknown,
}

/// **The index of the `}` that closes a `${` whose body starts at `from`**, quotes, escapes,
/// nested `${…}` and substitutions honoured, or `None` where it does not close or this cannot
/// tell for certain: past [`MAX_NESTING`], at a bash 5.3 funsub (`${ …; }`), and in a
/// substitution that holds a comment, a `case` or a heredoc, where the shells disagree on
/// where a `)` closes (bash and dash read `$(case a in a) …)` differently).
pub fn closing_brace(src: &[char], from: usize) -> Option<usize> {
    brace_end(src, from, 0)
}

fn brace_end(src: &[char], from: usize, depth: usize) -> Option<usize> {
    if depth > MAX_NESTING {
        return None;
    }
    let mut k = from;
    while k < src.len() {
        if src[k] == '}' {
            return Some(k);
        }
        k = past(src, k, depth)?;
    }
    None
}

/// One past the quotation, escape, expansion or substitution that starts at `k`, or `k + 1`
/// for a plain character; `None` where it does not end or cannot be read for certain.
fn past(src: &[char], k: usize, depth: usize) -> Option<usize> {
    let next = src.get(k + 1).copied();
    Some(match (src[k], next) {
        ('\\', _) => k + 2,
        ('\'', _) => single_quote_end(src, k + 1)? + 1,
        ('"', _) => double_quote_end(src, k + 1, depth)? + 1,
        ('$', Some('\'')) => ansi_end(src, k + 2)? + 1,
        ('$', Some('{')) => {
            // A blank, a newline or a `|` after `${` opens a funsub, which runs commands.
            if src
                .get(k + 2)
                .is_none_or(|c| matches!(c, ' ' | '\t' | '\n' | '|'))
            {
                return None;
            }
            brace_end(src, k + 2, depth + 1)? + 1
        }
        ('$' | '<' | '>', Some('(')) => paren_end(src, k + 2, depth + 1)? + 1,
        ('`', _) => backtick_end(src, k + 1)? + 1,
        _ => k + 1,
    })
}

/// **Where the shell word that starts at `from` ends**: at the first unquoted blank or operator
/// character outside its quotes, expansions and substitutions, or `None` where one of them
/// does not end or cannot be read for certain ([`closing_brace`]). The lexer splits a `${…}`
/// that holds a substitution at its operators (`${x:-a$(b)}/c` is several of its words), and
/// this finds the word the shell reads.
pub fn word_end(src: &[char], from: usize) -> Option<usize> {
    let mut k = from;
    while k < src.len() {
        let c = src[k];
        if c.is_whitespace() || ";&|<>()".contains(c) {
            return Some(k);
        }
        k = past(src, k, 0)?;
    }
    Some(src.len())
}

fn single_quote_end(src: &[char], from: usize) -> Option<usize> {
    (from..src.len()).find(|&k| src[k] == '\'')
}

fn ansi_end(src: &[char], from: usize) -> Option<usize> {
    let mut k = from;
    while k < src.len() {
        match src[k] {
            '\\' => k += 2,
            '\'' => return Some(k),
            _ => k += 1,
        }
    }
    None
}

fn backtick_end(src: &[char], from: usize) -> Option<usize> {
    let mut k = from;
    while k < src.len() {
        match src[k] {
            '\\' => k += 2,
            '`' => return Some(k),
            _ => k += 1,
        }
    }
    None
}

fn double_quote_end(src: &[char], from: usize, depth: usize) -> Option<usize> {
    let mut k = from;
    while k < src.len() {
        match (src[k], src.get(k + 1)) {
            ('"', _) => return Some(k),
            ('\\', _) => k += 2,
            ('$', Some('{' | '(')) | ('`', _) => k = past(src, k, depth)?,
            _ => k += 1,
        }
    }
    None
}

/// The `)` that closes a substitution whose text starts at `from`, or `None` where its text
/// holds what the shells read differently: a `#` that may begin a comment, a `case`, a heredoc.
fn paren_end(src: &[char], from: usize, depth: usize) -> Option<usize> {
    if depth > MAX_NESTING {
        return None;
    }
    let mut open = 1usize;
    let mut k = from;
    while k < src.len() {
        let starts_word = k == from || src[k - 1].is_whitespace() || ";|&()".contains(src[k - 1]);
        match src[k] {
            '(' => {
                open += 1;
                k += 1;
            }
            ')' => {
                open -= 1;
                if open == 0 {
                    return Some(k);
                }
                k += 1;
            }
            '#' if starts_word => return None,
            'c' if starts_word
                && src.get(k..k + 4) == Some(&['c', 'a', 's', 'e'])
                && src
                    .get(k + 4)
                    .is_none_or(|c| c.is_whitespace() || *c == ';') =>
            {
                return None;
            }
            '<' if src.get(k + 1) == Some(&'<') => return None,
            _ => k = past(src, k, depth)?,
        }
    }
    None
}

/// **What a `${…}` with this body may give** ([`Gives`]). The body must be a parameter, a
/// NAME (with an array subscript or not), a positional parameter's digits or one special
/// parameter, `!` before it for an indirect one or `#` for a length, then nothing or one
/// operator bash knows. Anything else is [`Gives::Unknown`].
pub fn gives(body: &[char]) -> Gives {
    // `${#name}` is a length, digits only; `${#}` and `${##…}` are the special parameter `#`.
    if body.first() == Some(&'#')
        && body
            .get(1)
            .is_some_and(|c| c.is_ascii_alphanumeric() || *c == '_')
    {
        return if 1 + name_len(&body[1..]) == body.len() {
            Gives::Own
        } else {
            Gives::Unknown
        };
    }
    let indirect = body.first() == Some(&'!') && body.len() > 1;
    let mut k = usize::from(indirect);
    let name = name_len(&body[k..]);
    if name == 0 {
        return Gives::Unknown;
    }
    let identifier = body[k].is_ascii_alphabetic() || body[k] == '_';
    k += name;
    if identifier && body.get(k) == Some(&'[') {
        match (k..body.len()).find(|&j| body[j] == ']') {
            Some(close) => k = close + 1,
            None => return Gives::Unknown,
        }
    }
    let rest = &body[k..];
    match rest {
        [] => Gives::Own,
        [':', '-' | '=' | '+', ..] => Gives::Word(rest[2..].to_vec()),
        ['-' | '=' | '+', ..] => Gives::Word(rest[1..].to_vec()),
        [':', '?', ..] | ['?', ..] | ['#' | '%' | '^' | ',' | '~', ..] => Gives::Own,
        ['/', ..] => replacement(rest),
        ['@', c] if c.is_ascii_alphabetic() => Gives::Own,
        ['*' | '@'] if indirect => Gives::Own,
        // A substring: `${x:1}`, `${x: -1}`, `${x:$n:2}`. Not `${x::=…}` (zsh assigns).
        [':', c, ..] if c.is_ascii_alphanumeric() || matches!(c, ' ' | '$' | '(' | '_') => {
            Gives::Own
        }
        _ => Gives::Unknown,
    }
}

/// A NAME's length, a positional parameter's digits', 1 for one special parameter, or 0.
fn name_len(s: &[char]) -> usize {
    match s.first() {
        Some(c) if c.is_ascii_alphabetic() || *c == '_' => s
            .iter()
            .take_while(|c| c.is_ascii_alphanumeric() || **c == '_')
            .count(),
        Some(c) if c.is_ascii_digit() => s.iter().take_while(|c| c.is_ascii_digit()).count(),
        Some('@' | '*' | '#' | '?' | '$' | '!' | '-') => 1,
        _ => 0,
    }
}

/// A replacement (`/`, `//`, `/#`, `/%`, the operator's `/` first in `rest`): its new text, or
/// [`Gives::Own`] where it has none (a deletion).
fn replacement(rest: &[char]) -> Gives {
    let mut k = if matches!(rest.get(1), Some('/' | '#' | '%')) {
        2
    } else {
        1
    };
    while k < rest.len() {
        if rest[k] == '/' {
            return Gives::Word(rest[k + 1..].to_vec());
        }
        match past(rest, k, 0) {
            Some(next) => k = next,
            None => return Gives::Unknown,
        }
    }
    Gives::Own
}

/// **Every text the word whose source is `src` may give once its expansions are expanded**,
/// quotes taken off: each `${…}` that writes a word ([`Gives::Word`]) either empty or that
/// word, spelt the same way in turn, and every other expansion, a `$name`, a `$@` and a `$(…)`
/// included, empty (#8598 round 2: `.charter$y` reads as `.charter${y}` does). The text as the
/// lexer gives it, expansions written out, is the caller's to test as well.
///
/// The shell splits an unquoted value at blanks, so a spelling may hold several words.
pub fn spellings(src: &str) -> Result<Vec<String>, Unread> {
    let chars: Vec<char> = src.chars().collect();
    walk(&chars, 0)
}

fn walk(src: &[char], depth: usize) -> Result<Vec<String>, Unread> {
    if depth > MAX_NESTING {
        return Err(Unread::TooMany);
    }
    let mut out = vec![String::new()];
    let push = |out: &mut Vec<String>, text: &str| {
        for spelling in out.iter_mut() {
            spelling.push_str(text);
        }
    };
    let mut dq = false;
    let mut k = 0;
    while k < src.len() {
        let c = src[k];
        let next = src.get(k + 1).copied();
        match (c, next) {
            ('\\', Some('\n')) => k += 2,
            ('\\', Some(n)) if !dq || matches!(n, '$' | '`' | '"' | '\\') => {
                push(&mut out, &n.to_string());
                k += 2;
            }
            ('\'', _) if !dq => {
                let end = single_quote_end(src, k + 1).unwrap_or(src.len());
                push(&mut out, &src[k + 1..end].iter().collect::<String>());
                k = end + 1;
            }
            ('"', _) => {
                dq = !dq;
                k += 1;
            }
            ('$', Some('\'')) if !dq => {
                let end = ansi_end(src, k + 2).unwrap_or(src.len());
                push(&mut out, &ansi_c_decode(&src[k + 2..end]));
                k = end + 1;
            }
            ('$', Some('"')) if !dq => k += 1,
            ('$', Some('{')) => {
                let Some(end) = past(src, k, depth) else {
                    // A `${` with no `}` after it is a bad substitution to bash, which opens
                    // nothing: the rest is read as written, as it always was. One whose `}`
                    // cannot be told for certain is not read.
                    if src[k..].contains(&'}') {
                        return Err(Unread::Unknown);
                    }
                    push(&mut out, &src[k..].iter().collect::<String>());
                    break;
                };
                let close = end - 1;
                let mut options = vec![String::new()];
                match gives(&src[k + 2..close]) {
                    Gives::Own => {}
                    Gives::Word(word) => {
                        for spelling in walk(&word, depth + 1)? {
                            if !options.contains(&spelling) {
                                options.push(spelling);
                            }
                        }
                    }
                    Gives::Unknown => return Err(Unread::Unknown),
                }
                if out.len().saturating_mul(options.len()) > MAX_SPELLINGS {
                    return Err(Unread::TooMany);
                }
                out = out
                    .iter()
                    .flat_map(|head| options.iter().map(move |tail| format!("{head}{tail}")))
                    .collect();
                k = close + 1;
            }
            ('$' | '`', _) if c == '`' || next == Some('(') => {
                k = past(src, k, depth).ok_or(Unread::Unknown)?;
            }
            ('$', Some(n)) if n.is_ascii_alphabetic() || n == '_' => {
                k += 1 + name_len(&src[k + 1..]);
            }
            ('$', Some(n)) if n.is_ascii_digit() || "@*#?-$!".contains(n) => k += 2,
            _ => {
                push(&mut out, &c.to_string());
                k += 1;
            }
        }
    }
    Ok(out)
}

/// **`cmd` with every `${…}` that writes a word ([`Gives::Word`]) replaced by that word**, or
/// `None` where it has none (#8598 round 2): the line as it runs where every such variable is
/// unset, read by every guard as well as the line itself, so a program, a verb or a flag a
/// default writes is seen (`${x:-git} commit --no-verify`).
///
/// An unquoted word is split into words and never read as operators or a comment, so its `#`,
/// `;`, `|`, `&`, `<`, `>`, `(` and `)` are escaped and its newlines made blanks; its quotes and
/// substitutions stay as they are. A `${` whose end this cannot find, and what follows it, is
/// left as written, and so is a `case`'s subject, which is never split or run, so that taking
/// it never makes a header that does not parse (`case ${1:-a b} in …`).
pub fn with_defaults_taken(cmd: &str) -> Option<String> {
    if !cmd.contains("${") {
        return None;
    }
    let src: Vec<char> = cmd.chars().collect();
    let mut out = String::with_capacity(cmd.len());
    let mut taken = false;
    rewrite(&src, 0, false, &mut out, &mut taken);
    taken.then_some(out)
}

fn rewrite(src: &[char], depth: usize, in_word: bool, out: &mut String, taken: &mut bool) {
    let mut dq = false;
    let mut k = 0;
    while k < src.len() {
        let c = src[k];
        let next = src.get(k + 1).copied();
        let verbatim_to = match (c, next) {
            ('\\', Some(_)) => Some(k + 2),
            ('\'', _) if !dq => Some(single_quote_end(src, k + 1).map_or(src.len(), |e| e + 1)),
            ('$', Some('\'')) if !dq => Some(ansi_end(src, k + 2).map_or(src.len(), |e| e + 1)),
            ('$' | '<' | '>', Some('(')) | ('`', _) => {
                Some(past(src, k, depth).unwrap_or(src.len()))
            }
            ('$', Some('{')) => {
                let Some(end) = past(src, k, depth) else {
                    out.extend(&src[k..]);
                    return;
                };
                match gives(&src[k + 2..end - 1]) {
                    Gives::Word(word) if depth < MAX_NESTING && !after_case(out) => {
                        *taken = true;
                        rewrite(&word, depth + 1, !dq, out, taken);
                        k = end;
                        continue;
                    }
                    _ => Some(end),
                }
            }
            _ => None,
        };
        if let Some(to) = verbatim_to {
            out.extend(&src[k..to.min(src.len())]);
            k = to;
            continue;
        }
        if c == '"' {
            dq = !dq;
        }
        match c {
            '\n' if in_word && !dq => out.push(' '),
            '#' | ';' | '|' | '&' | '<' | '>' | '(' | ')' if in_word && !dq => {
                out.push('\\');
                out.push(c);
            }
            _ => out.push(c),
        }
        k += 1;
    }
}

/// Whether `out` ends with the word `case` and blanks: what comes next is a `case`'s subject.
fn after_case(out: &str) -> bool {
    let Some(head) = out.trim_end().strip_suffix("case") else {
        return false;
    };
    out.len() > out.trim_end().len()
        && head
            .chars()
            .last()
            .is_none_or(|c| c.is_whitespace() || ";&|(".contains(c))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spelt(src: &str) -> Vec<String> {
        spellings(src).expect("read")
    }

    #[test]
    fn a_quoted_brace_is_no_brace() {
        let src: Vec<char> = "${y:+'}'}rest".chars().collect();
        assert_eq!(closing_brace(&src, 2), Some(8));
        let src: Vec<char> = "${y:+\\}}rest".chars().collect();
        assert_eq!(closing_brace(&src, 2), Some(7));
        assert!(spelt("${y:+'${'}${x:-.charter}/v").contains(&".charter/v".to_owned()));
        assert!(spelt("${x:-.charter}${y:+'}'}/v").contains(&".charter/v".to_owned()));
        // No `}` at all: a bad substitution, read as written.
        assert_eq!(spelt("a${x:-="), vec!["a${x:-=".to_owned()]);
        // A `}` whose place a `case` in a substitution hides: not read.
        assert_eq!(
            spellings("${x:-$(case a in a) echo };; esac)}"),
            Err(Unread::Unknown)
        );
    }

    #[test]
    fn what_a_body_gives() {
        let body = |s: &str| gives(&s.chars().collect::<Vec<_>>());
        for own in [
            "x", "#x", "x#a", "x%%b", "x:0:0", "x: -1", "x^^", "x@Q", "x:?no", "!x",
        ] {
            assert_eq!(body(own), Gives::Own, "{own}");
        }
        for word in [
            "x:-a", "x-a", "a[0]:-a", "a[@]:-a", "?:+a", "!x-a", "x/*/a", "x/#/a",
        ] {
            assert_eq!(body(word), Gives::Word(vec!['a']), "{word}");
        }
        for unknown in [
            ":-a", "x::=a", "${x}:-a", "=x:-a", "~x:-a", "^x:-a", "+x:-a", "(q)x",
        ] {
            assert_eq!(body(unknown), Gives::Unknown, "{unknown}");
        }
    }

    #[test]
    fn a_default_is_taken_and_its_operators_stay_words() {
        assert_eq!(
            with_defaults_taken("${x:-git} commit ${y:---no-verify}").as_deref(),
            Some("git commit --no-verify")
        );
        assert_eq!(
            with_defaults_taken("${x:-cat #a;b\nc} f").as_deref(),
            Some("cat \\#a\\;b c f")
        );
        assert_eq!(with_defaults_taken("cat ${x} '${y:-a}'"), None);
        assert_eq!(with_defaults_taken("case ${1:-a b} in *) ;; esac"), None);
        assert_eq!(
            with_defaults_taken("showcase ${x:-a}").as_deref(),
            Some("showcase a")
        );
    }
}
