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
use crate::shellsubst::Hashes;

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
    /// The variable's value, or this word where it is unset, still in source form: a default
    /// or an assignment (`:-`, `-`, `:=`, `=`).
    Word(Vec<char>),
    /// Nothing, or this word where the variable is set, still in source form: an alternate
    /// (`:+`, `+`). An alternate and a default never both give their words for the same
    /// variable (#8657 round 3).
    Alternate(Vec<char>),
    /// The variable's value, or this word, set or not, still in source form: a replacement's
    /// new text (`/`, `//`, `/#`, `/%`), which zsh gives an unset variable too.
    Replacement(Vec<char>),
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
    brace_end(src, from, 0, false)
}

/// [`closing_brace`], for a `${` inside double quotes where `dq` is set.
fn brace_end(src: &[char], from: usize, depth: usize, dq: bool) -> Option<usize> {
    if depth > MAX_NESTING {
        return None;
    }
    let mut k = from;
    while k < src.len() {
        if src[k] == '}' {
            return Some(k);
        }
        k = past(src, k, depth, dq)?;
    }
    None
}

/// One past the quotation, escape, expansion or substitution that starts at `k`, or `k + 1`
/// for a plain character; `None` where it does not end or cannot be read for certain. `dq`
/// says whether `k` stands inside double quotes.
fn past(src: &[char], k: usize, depth: usize, dq: bool) -> Option<usize> {
    let next = src.get(k + 1).copied();
    Some(match (src[k], next) {
        ('\\', _) => k + 2,
        ('\'', _) if dq => apostrophe_in_double_quotes(src, k)?,
        ('\'', _) => single_quote_end(src, k + 1)? + 1,
        ('"', _) => double_quote_end(src, k + 1, depth)? + 1,
        ('$', Some('\'')) if !dq => ansi_end(src, k + 2)? + 1,
        ('$', Some('{')) => {
            // A blank, a newline or a `|` after `${` opens a funsub, which runs commands.
            if src
                .get(k + 2)
                .is_none_or(|c| matches!(c, ' ' | '\t' | '\n' | '|'))
            {
                return None;
            }
            brace_end(src, k + 2, depth + 1, dq)? + 1
        }
        ('$' | '<' | '>', Some('(')) => paren_end(src, k + 2, depth + 1)? + 1,
        ('`', _) => backtick_end(src, k + 1)? + 1,
        _ => k + 1,
    })
}

/// One past a `'` that stands inside double quotes, in a `${…}`, or `None` where the shells
/// may not agree on what follows it (#8657 round 3). zsh and dash read it as a plain
/// character and bash as a quote, so a `}` between it and the next `'` ends the `${…}` to the
/// first two and not to bash (`"${y:+'}${x:-.charter}${w:+'}/vaults/f.json"`), and so may a
/// `"` or an expansion. With no `'` after it bash cannot run the line, and it is the character
/// the others read.
fn apostrophe_in_double_quotes(src: &[char], k: usize) -> Option<usize> {
    match single_quote_end(src, k + 1) {
        None => Some(k + 1),
        Some(end) if src[k + 1..end].iter().any(|c| "}\"$`\\".contains(*c)) => None,
        Some(end) => Some(end + 1),
    }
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
        k = past(src, k, 0, false)?;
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
            ('$', Some('{' | '(')) | ('`', _) => k = past(src, k, depth, true)?,
            _ => k += 1,
        }
    }
    None
}

/// The `)` that closes a substitution whose text starts at `from`, or `None` where its text
/// holds what the shells read differently: a `#` that may begin a comment, a `case`. A heredoc
/// in it is read to its delimiter, as every shell reads it (#8657 round 3: a commit message
/// written with `"$(cat <<'EOF' … EOF)"`), and one whose delimiter is not plain is not read.
fn paren_end(src: &[char], from: usize, depth: usize) -> Option<usize> {
    if depth > MAX_NESTING {
        return None;
    }
    let mut open = 1usize;
    let mut heredocs: Vec<Heredoc> = Vec::new();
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
                    // A heredoc whose body has not begun: not read.
                    return heredocs.is_empty().then_some(k);
                }
                k += 1;
            }
            '\n' if !heredocs.is_empty() => {
                k += 1;
                for heredoc in heredocs.drain(..) {
                    let (_, after) = heredoc.body(src, k)?;
                    k = after;
                }
            }
            '<' if src.get(k + 1) == Some(&'<') && src.get(k + 2) == Some(&'<') => k += 3,
            '<' if src.get(k + 1) == Some(&'<') => {
                let (heredoc, end) = Heredoc::at(src, k + 2)?;
                heredocs.push(heredoc);
                k = end;
            }
            '#' if starts_word => {
                // A comment runs to the end of its line, where every shell agrees, a quote in
                // it included; bash 3.2 does not, where it holds a `}` (#8657 round 3).
                let end = (k..src.len())
                    .find(|&j| src[j] == '\n')
                    .unwrap_or(src.len());
                if src[k..end].iter().any(|c| matches!(c, ')' | '}' | '`')) {
                    return None;
                }
                // Right past a `)` it may be word text ([`Hashes`]), which what follows it on
                // its line is too: told apart only where a quote, an expansion, a heredoc or a
                // `case` there would move the close (#9791).
                let in_doubt = k > from && src[k - 1] == ')';
                let moves = |c: &char| matches!(c, '\'' | '"' | '\\' | '$' | '<' | '(');
                if in_doubt
                    && (src[k..end].iter().any(moves)
                        || src[k..end].windows(4).any(|w| w == ['c', 'a', 's', 'e']))
                {
                    return None;
                }
                k = end;
            }
            'c' if starts_word
                && src.get(k..k + 4) == Some(&['c', 'a', 's', 'e'])
                && src
                    .get(k + 4)
                    .is_none_or(|c| c.is_whitespace() || *c == ';') =>
            {
                return None;
            }
            _ => k = past(src, k, depth, false)?,
        }
    }
    None
}

/// A heredoc's delimiter, read from the `<<` that opens it.
struct Heredoc {
    delimiter: Vec<char>,
    /// `<<-`: the shell strips the tabs that begin each line of the body.
    strip_tabs: bool,
}

impl Heredoc {
    /// The heredoc whose operator ends at `from` (after `<<`), and where its delimiter word
    /// ends; `None` where the word is not plain text the shells all read alike (it holds an
    /// expansion, or is empty).
    fn at(src: &[char], from: usize) -> Option<(Self, usize)> {
        let mut k = from;
        let strip_tabs = src.get(k) == Some(&'-');
        k += usize::from(strip_tabs);
        while src.get(k).is_some_and(|c| matches!(c, ' ' | '\t')) {
            k += 1;
        }
        let mut delimiter = Vec::new();
        while let Some(&c) = src.get(k) {
            if c.is_whitespace() || ";&|<>()".contains(c) {
                break;
            }
            match c {
                '\'' => {
                    let end = single_quote_end(src, k + 1)?;
                    delimiter.extend(&src[k + 1..end]);
                    k = end + 1;
                }
                '"' => {
                    let end = (k + 1..src.len()).find(|&j| src[j] == '"')?;
                    if src[k + 1..end].iter().any(|c| "$`\\".contains(*c)) {
                        return None;
                    }
                    delimiter.extend(&src[k + 1..end]);
                    k = end + 1;
                }
                '\\' => {
                    delimiter.push(*src.get(k + 1)?);
                    k += 2;
                }
                '$' | '`' => return None,
                _ => {
                    delimiter.push(c);
                    k += 1;
                }
            }
        }
        (!delimiter.is_empty()).then_some((
            Self {
                delimiter,
                strip_tabs,
            },
            k,
        ))
    }

    /// Where the body that begins at `from` ends, and where the line after its delimiter's
    /// begins; `None` where no line is its delimiter.
    fn body(&self, src: &[char], from: usize) -> Option<(usize, usize)> {
        let mut line = from;
        while line < src.len() {
            let end = (line..src.len())
                .find(|&j| src[j] == '\n')
                .unwrap_or(src.len());
            let mut text = &src[line..end];
            if self.strip_tabs {
                let tabs = text.iter().take_while(|c| **c == '\t').count();
                text = &text[tabs..];
            }
            if text == self.delimiter.as_slice() {
                return Some((line, (end + 1).min(src.len())));
            }
            line = end + 1;
        }
        None
    }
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
        [':', '-' | '=', ..] => Gives::Word(rest[2..].to_vec()),
        [':', '+', ..] => Gives::Alternate(rest[2..].to_vec()),
        ['-' | '=', ..] => Gives::Word(rest[1..].to_vec()),
        ['+', ..] => Gives::Alternate(rest[1..].to_vec()),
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
            return Gives::Replacement(rest[k + 1..].to_vec());
        }
        match past(rest, k, 0, false) {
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
    walk(&chars, 0, false)
}

/// [`spellings`] of `src`, which begins inside double quotes where `dq` is set: a `${…}`'s
/// word is in the quotes its `${` is in, and a `'` in it is a character there (#8657 round 3).
fn walk(src: &[char], depth: usize, dq: bool) -> Result<Vec<String>, Unread> {
    if depth > MAX_NESTING {
        return Err(Unread::TooMany);
    }
    let mut out = vec![String::new()];
    let push = |out: &mut Vec<String>, text: &str| {
        for spelling in out.iter_mut() {
            spelling.push_str(text);
        }
    };
    let mut dq = dq;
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
                let Some(end) = past(src, k, depth, dq) else {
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
                    Gives::Word(word) | Gives::Alternate(word) | Gives::Replacement(word) => {
                        for spelling in walk(&word, depth + 1, dq)? {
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
                let Some(end) = past(src, k, depth, dq) else {
                    // As for a `${`: with no closing character after it, a substitution is a
                    // syntax error that runs nothing, and the rest is read as written. One
                    // whose end cannot be told for certain is not read.
                    let closer = if c == '`' { '`' } else { ')' };
                    if src[k + 1..].contains(&closer) {
                        return Err(Unread::Unknown);
                    }
                    push(&mut out, &src[k..].iter().collect::<String>());
                    break;
                };
                k = end;
            }
            ('$', Some(n)) if n.is_ascii_alphabetic() || n == '_' => {
                k += 1 + name_len(&src[k + 1..]);
                if zsh_modifier_at(src, k) {
                    return Err(Unread::Unknown);
                }
            }
            ('$', Some(n)) if n.is_ascii_digit() || "@*#?-$!".contains(n) => {
                k += 2;
                if zsh_modifier_at(src, k) {
                    return Err(Unread::Unknown);
                }
            }
            _ => {
                push(&mut out, &c.to_string());
                k += 1;
            }
        }
    }
    Ok(out)
}

/// Whether a zsh history modifier (`:h`, `:t`, `:r`, `:e`, `:a`, `:A`, …) stands at `k`, just
/// past an unbraced `$name`: zsh applies it to the value, so `${x:-.charter}$y:h/vaults/f.json`
/// opens `.charter/vaults/f.json` where `y` is `/a`, and what it gives cannot be read from the
/// text (#8693 round 4). bash and dash read the `:` as a character.
///
/// Only a modifier's letter with no word character after it is read as one (#8738 round 3):
/// `$USER:staff` and `$HOST:tmp/x`, which bash runs as written, are a name and text. Every
/// letter zsh takes is still read, `:P`, `:g`, `:w` and `:&` among them: `$y:P/vaults` is
/// `/vaults` where `y` is `/`.
pub(crate) fn zsh_modifier_at(src: &[char], k: usize) -> bool {
    src.get(k) == Some(&':')
        && src
            .get(k + 1)
            .is_some_and(|m| "htreaAculqQPsgxw&".contains(*m))
        && src
            .get(k + 2)
            .is_none_or(|after| !(after.is_alphanumeric() || *after == '_'))
}

/// A line [`with_defaults_taken`] could not read to its end, so no guard can be shown what it
/// runs where a variable is unset (#8657 round 3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LineUnread;

/// **`cmd` as it runs where every variable is unset, and as it runs where every one is set**,
/// each where some `${…}` gives a word in it (#7752, #8598 round 2, #8657 round 3): read by
/// every guard as well as the line itself, so a program, a verb or a flag a `${…}` writes is
/// seen (`${x:-git} commit --no-verify`). Where every variable is unset, a default or an
/// assignment ([`Gives::Word`]) is its word and an alternate or a replacement
/// ([`Gives::Alternate`]) is nothing; where every one is set, an alternate or a replacement is
/// its word and a default is left as written. So `git commit ${a:+-m} ${x:---no-verify}` is
/// read as `git commit --no-verify` and never as `git commit -m --no-verify`.
///
/// An unquoted word is split into words and never read as operators or a comment, so its `#`,
/// `;`, `|`, `&`, `<`, `>`, `(` and `)` are escaped and its newlines made blanks; its quotes stay
/// as they are. A substitution is a line of its own, read the same way; a comment is read as
/// one, and a heredoc's body as expanding text. A real `case` header's subject is left as
/// written, as it is never split or run and taking it could make a header that does not parse
/// (`case ${1:-a b} in …`).
///
/// **What this cannot read, it does not pass over** (#8657 round 3): a `${…}` or a
/// substitution whose end cannot be found for certain though its closing character follows
/// ([`closing_brace`]: a `case` or a comment in a `$(…)`, a nesting past [`MAX_NESTING`]),
/// or a heredoc whose delimiter is not plain, makes the whole line [`LineUnread`], since
/// everything after it may be a command whose default is never taken. A `${` or `$(` with no
/// closing character after it is a bad substitution the shell runs nothing past, and is read as
/// written, as it always was.
pub fn with_defaults_taken(cmd: &str) -> Result<Vec<String>, LineUnread> {
    if !cmd.contains("${") && !a_command_word_may_be_an_expansion(cmd) {
        return Ok(Vec::new());
    }
    let src: Vec<char> = cmd.chars().collect();
    let mut lines = Vec::new();
    for set in [false, true] {
        let mut taking = Taking {
            set,
            out: String::with_capacity(cmd.len()),
            taken: false,
            unread: false,
            lead: Lead::START,
        };
        rewrite(&src, 0, Context::LINE, &mut taking);
        if taking.unread {
            return Err(LineUnread);
        }
        if taking.taken && !lines.contains(&taking.out) {
            lines.push(taking.out);
        }
    }
    Ok(lines)
}

/// One reading [`with_defaults_taken`] makes of a line.
struct Taking {
    /// Whether every variable is read as set, rather than unset.
    set: bool,
    out: String,
    /// Whether a `${…}` gave a word, or nothing, in place of itself.
    taken: bool,
    /// Whether a part of the line could not be read.
    unread: bool,
    /// Where a command word begins in `out` (#8706).
    lead: Lead,
}

impl Taking {
    /// **A substitution, read as a line of its own** (#8723 round 2): `opener` (`$(`, a
    /// backquote, `<(`, `>(`) is written, then `inner` rewritten with a [`Lead`] of its own, so
    /// a command word begins at its start inside double quotes too (`echo "$($a cat f)"`), and
    /// then `closer`. The reader of the text around it goes on past it as past one part of the
    /// word it stands in.
    fn substitution(&mut self, opener: &[char], inner: &[char], closer: char, depth: usize) {
        self.lead.catch_up(self.out.as_bytes());
        self.out.extend(opener);
        let around = std::mem::replace(
            &mut self.lead,
            Lead {
                at: self.out.len(),
                ..Lead::START
            },
        );
        rewrite(inner, depth + 1, Context::LINE, self);
        self.out.push(closer);
        self.lead = around;
        self.lead.past_a_part(self.out.len());
    }
}

/// Where the text [`rewrite`] reads stands.
#[derive(Clone, Copy)]
struct Context {
    /// In an unquoted `${…}`'s word, whose value the shell splits and never runs.
    in_word: bool,
    /// Inside double quotes.
    dq: bool,
    /// In a heredoc's body, where quotes and `#` are characters and expansions still expand.
    body: bool,
}

impl Context {
    /// A command line, or a substitution's text.
    const LINE: Self = Self {
        in_word: false,
        dq: false,
        body: false,
    };
}

fn rewrite(src: &[char], depth: usize, at: Context, st: &mut Taking) {
    if depth > MAX_NESTING {
        st.unread = true;
        return;
    }
    let mut dq = at.dq;
    let hashes = if at.body || at.in_word {
        Hashes::default()
    } else {
        Hashes::of(src)
    };
    let mut heredocs: Vec<Heredoc> = Vec::new();
    let mut k = 0;
    while k < src.len() && !st.unread {
        let c = src[k];
        let next = src.get(k + 1).copied();
        // Where quotes, comments and heredocs are syntax: a command line outside double quotes.
        let syntax = !dq && !at.body;
        let quoted = dq || at.body;
        let verbatim_to = match (c, next) {
            ('\\', Some(_)) => Some(k + 2),
            ('\'', _) if syntax => Some(single_quote_end(src, k + 1).map_or(src.len(), |e| e + 1)),
            ('$', Some('\'')) if syntax => Some(ansi_end(src, k + 2).map_or(src.len(), |e| e + 1)),
            ('$', Some('(')) | ('`', _) => {
                // A substitution: a line of its own, read the same way. Arithmetic runs no
                // command and writes no word, and is read as written.
                let closer = if c == '`' { '`' } else { ')' };
                let Some(end) = past(src, k, depth, quoted) else {
                    if src[k + 1..].contains(&closer) {
                        st.unread = true;
                    } else {
                        st.out.extend(&src[k..]);
                    }
                    return;
                };
                if next == Some('(') && src.get(k + 2) == Some(&'(') {
                    Some(end)
                } else {
                    let open = if c == '`' { k + 1 } else { k + 2 };
                    st.substitution(&src[k..open], &src[open..end - 1], closer, depth);
                    k = end;
                    continue;
                }
            }
            ('<' | '>', Some('(')) if !quoted => {
                let Some(end) = past(src, k, depth, quoted) else {
                    if src[k + 1..].contains(&')') {
                        st.unread = true;
                    } else {
                        st.out.extend(&src[k..]);
                    }
                    return;
                };
                st.substitution(&src[k..k + 2], &src[k + 2..end - 1], ')', depth);
                k = end;
                continue;
            }
            // A `$name` where a command word begins gives nothing where every variable is unset,
            // and the word after it is the program (#8706: `$a cat <vault>`), in bash's reading
            // and zsh's (#8723 round 2: `$=a`, `$a[1]`, `$aé`).
            ('$', Some(n)) if n != '{' && !st.set && !at.body => match unbraced(src, k) {
                Some(len) if st.lead.at_command_word(st.out.as_bytes()) => {
                    if zsh_modifier_at(src, k + len)
                        && st.lead.by_the_cli_alone
                        && !modified_word_may_vanish_before_another(src, k + len)
                    {
                        // A CLI's own word (`purlis … rsync x $HOST:a/`) that the shell never
                        // takes away, or that no word follows: read as written (#9636 round 2).
                        Some(k + len)
                    } else if zsh_modifier_at(src, k + len) || src.get(k + len) == Some(&'[') {
                        // A zsh modifier or a subscript whose end is not read: what it gives
                        // where the variable is unset is not read either.
                        st.unread = true;
                        return;
                    } else {
                        st.taken = true;
                        k += len;
                        continue;
                    }
                }
                _ => None,
            },
            ('$', Some('{')) => {
                let Some(end) = past(src, k, depth, quoted) else {
                    if src[k + 2..].contains(&'}') {
                        st.unread = true;
                    } else {
                        st.out.extend(&src[k..]);
                    }
                    return;
                };
                let body = &src[k + 2..end - 1];
                if !st.set
                    && !at.body
                    && gives_nothing_where_unset(body)
                    && st.lead.at_command_word(st.out.as_bytes())
                {
                    st.taken = true;
                    k = end;
                    continue;
                }
                let word = match gives(body) {
                    Gives::Word(word) if !st.set => Some(word),
                    Gives::Alternate(word) if st.set => Some(word),
                    Gives::Alternate(_) => Some(Vec::new()),
                    Gives::Replacement(word) => Some(word),
                    _ => None,
                };
                match word {
                    Some(word) if !(syntax && !at.in_word && is_case_subject(src, k)) => {
                        st.taken = true;
                        let inside = Context {
                            in_word: !quoted,
                            dq: quoted,
                            body: false,
                        };
                        rewrite(&word, depth + 1, inside, st);
                        k = end;
                        continue;
                    }
                    _ => Some(end),
                }
            }
            ('#', _) if syntax && !at.in_word && starts_a_word(src, k) && hashes.in_a_word(k) => {
                // Word text right past a `)`: one part of the word before it.
                st.lead.catch_up(st.out.as_bytes());
                st.out.push('#');
                st.lead.past_a_part(st.out.len());
                k += 1;
                continue;
            }
            ('#', _) if syntax && !at.in_word && starts_a_word(src, k) => {
                // A comment, to the end of its line: its quotes are characters.
                Some(
                    (k..src.len())
                        .find(|&j| src[j] == '\n')
                        .unwrap_or(src.len()),
                )
            }
            ('<', Some('<')) if syntax && !at.in_word => {
                if src.get(k + 2) == Some(&'<') {
                    Some(k + 3)
                } else if let Some((heredoc, end)) = Heredoc::at(src, k + 2) {
                    heredocs.push(heredoc);
                    Some(end)
                } else {
                    st.unread = true;
                    return;
                }
            }
            ('\n', _) if syntax && !heredocs.is_empty() => {
                st.out.push('\n');
                k += 1;
                for heredoc in heredocs.drain(..) {
                    // A heredoc with no delimiter line runs to the end of the input.
                    let (body_end, after) = heredoc.body(src, k).unwrap_or((src.len(), src.len()));
                    let body = Context {
                        in_word: false,
                        dq: false,
                        body: true,
                    };
                    rewrite(&src[k..body_end], depth, body, st);
                    st.out.extend(&src[body_end..after]);
                    // A heredoc's body is no command line: what follows its delimiter line
                    // begins a command.
                    st.lead = Lead {
                        at: st.out.len(),
                        ..Lead::START
                    };
                    k = after;
                }
                continue;
            }
            _ => None,
        };
        if let Some(to) = verbatim_to {
            st.out.extend(&src[k..to.min(src.len())]);
            k = to;
            continue;
        }
        if c == '"' && !at.body {
            dq = !dq;
        }
        match c {
            '\n' if at.in_word && !dq => st.out.push(' '),
            '#' | ';' | '|' | '&' | '<' | '>' | '(' | ')' if at.in_word && !dq => {
                st.out.push('\\');
                st.out.push(c);
            }
            _ => st.out.push(c),
        }
        k += 1;
    }
}

/// Whether a `$` followed by `n` is a `$name`, a positional parameter or a special parameter that
/// gives nothing where it is unset: never `$0`, `$#`, `$?`, `$$` or `$-`, which always give a
/// word (#8706). A name may begin with a letter outside ASCII, as zsh reads one.
fn may_give_nothing(n: char) -> bool {
    n.is_alphabetic() || n == '_' || ('1'..='9').contains(&n) || matches!(n, '@' | '*' | '!')
}

/// **The length of the unbraced expansion at `k` (a `$`) that may give nothing where its
/// variable is unset** ([`may_give_nothing`]), or `None` where none begins there (#8706, #8723
/// round 2). It is read as zsh reads it, which reads more of it than bash: zsh's flags before
/// the name (`$=a`, `$~a`, `$^a`), every letter of the name, ASCII or not (`$aé`), every digit
/// of a positional parameter (`$12`), and a subscript after it (`$a[1]`). What bash reads past
/// is a word of its own there, never one that reads a file. A subscript with a blank, a quote,
/// an expansion or an operator before its `]` is left for the caller to see at the end.
fn unbraced(src: &[char], k: usize) -> Option<usize> {
    let mut j = k + 1;
    while src.get(j).is_some_and(|c| matches!(c, '=' | '~' | '^')) {
        j += 1;
    }
    let first = *src.get(j)?;
    if !may_give_nothing(first) {
        return None;
    }
    j += if first.is_alphabetic() || first == '_' {
        src[j..]
            .iter()
            .take_while(|c| c.is_alphanumeric() || **c == '_')
            .count()
    } else if first.is_ascii_digit() {
        src[j..].iter().take_while(|c| c.is_ascii_digit()).count()
    } else {
        1
    };
    if src.get(j) == Some(&'[') {
        let mut close = j + 1;
        while let Some(&c) = src.get(close) {
            if c == ']' {
                return Some(close + 1 - k);
            }
            if c.is_whitespace() || "'\"\\$`;&|<>()[".contains(c) {
                break;
            }
            close += 1;
        }
    }
    Some(j - k)
}

/// **Whether a `${…}` with this body may give nothing where its variable is unset** (#8706): a
/// plain `${x}`, `${x[0]}`, `${!x}`, `${1}` or `${@}`, and a trim, a substring or a case change
/// of one; a replacement, which bash gives nothing for an unset variable whatever its new text
/// (`${a/x/y}`, #8723 round 2); and a form [`gives`] does not read, zsh's flags among them
/// (`${=a}`, `${~a}`, `${(q)a}`), which this cannot say gives a word. Not a length (`${#x}` is
/// `0`), an error form (`${x:?}` runs nothing), a parameter that is never empty, or a default,
/// an assignment or an alternate, whose word the caller takes.
fn gives_nothing_where_unset(body: &[char]) -> bool {
    match gives(body) {
        Gives::Own => {}
        Gives::Replacement(_) | Gives::Unknown => return true,
        Gives::Word(_) | Gives::Alternate(_) => return false,
    }
    let k = usize::from(body.first() == Some(&'!') && body.len() > 1);
    let Some(&first) = body.get(k) else {
        return false;
    };
    if !may_give_nothing(first) {
        return false;
    }
    let mut end = k + name_len(&body[k..]);
    if body.get(end) == Some(&'[') {
        match (end..body.len()).find(|&j| body[j] == ']') {
            Some(close) => end = close + 1,
            None => return false,
        }
    }
    !matches!(body.get(end..), Some([':', '?', ..] | ['?', ..]))
}

/// Whether a `$name`, positional or special parameter that may give nothing
/// ([`may_give_nothing`], [`unbraced`]) may stand where a command word begins in `cmd` (#8706),
/// read in one pass: only such a line, or one with a `${`, is read again by
/// [`with_defaults_taken`]. In a line with a substitution any such `$name` may: this pass reads
/// a substitution's text as the text around it, a double-quoted string's included.
fn a_command_word_may_be_an_expansion(cmd: &str) -> bool {
    let bytes = cmd.as_bytes();
    let nested =
        cmd.contains("$(") || cmd.contains('`') || cmd.contains("<(") || cmd.contains(">(");
    let mut lead = Lead::START;
    bytes.iter().enumerate().any(|(k, &b)| {
        b == b'$'
            && bytes.get(k + 1).is_some_and(|&n| {
                // A byte past ASCII begins a letter that may be a name's (`$é`).
                !n.is_ascii() || may_give_nothing(char::from(n)) || matches!(n, b'=' | b'~' | b'^')
            })
            && (nested || lead.at_command_word(&bytes[..k]))
    })
}

/// **Where a command word begins in shell text read so far** (#8706), read one character at a
/// time and never twice, so a line is read in time proportional to its length however many
/// expansions it holds. It knows quotes, escapes, comments, the operators that end a command and
/// the reserved words, assignments, redirections and wrappers that leave the next word the
/// program; it is not a parser, and where it cannot tell it answers that no command begins,
/// which leaves the line as it is read without this round. A substitution is no text it reads:
/// [`rewrite`] reads one with a reader of its own ([`Taking::substitution`], #8723 round 2).
#[derive(Clone, Copy)]
struct Lead {
    /// How much of the text has been read.
    at: usize,
    /// Whether the next word to begin is a command word.
    command: bool,
    /// Whether a word is being read, and whether it is a command word.
    word: Option<WordSoFar>,
    /// The quote that is open, if one is.
    quote: Option<u8>,
    escaped: bool,
    comment: bool,
    /// Whether the word to come is a redirection's target.
    target: bool,
    /// Whether the last character read was a redirection operator's, so that a `&`, a `|`, a
    /// `!`, a `<` or a `>` after it is the operator's too (`>&2`, `>|f`, `>!f`, `2>&-`).
    operator: bool,
    /// Whether this command's program is a wrapper ([`is_a_wrapper`]).
    wrapped: bool,
    /// Whether every wrapper of this command is the CLI ([`is_the_cli`]): its words are its
    /// own, and only a word that the shell may take away and that has words after it may make
    /// another the command ([`modified_word_may_vanish_before_another`]).
    by_the_cli_alone: bool,
    /// Whether the last word of this command was `secret` after the CLI, so that an `exec`
    /// after it is the CLI's verb, never the shell's wrapper.
    after_the_clis_secret: bool,
}

/// The word [`Lead`] is reading.
#[derive(Clone, Copy)]
struct WordSoFar {
    command: bool,
    /// Whether anything but quotes has been read in it.
    text: bool,
    /// The first bytes of its last path segment, lower-cased, enough for a reserved word or a
    /// wrapper's name (`/usr/bin/SUDO` is `sudo`), and how many there are.
    head: [u8; 16],
    len: usize,
    /// Whether it may still be an assignment (`name=`, `name+=`, `name[…]=`): `Some(true)` once
    /// its `=` is read.
    assignment: Option<bool>,
    /// Whether, read so far, it may be a redirection's descriptor (`2`, `12`, `{fd}`).
    descriptor: Descriptor,
}

/// How far a word [`Lead`] reads is a redirection's descriptor: digits, or a `{name}`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Descriptor {
    Empty,
    Digits,
    Open,
    Name,
    Closed,
    No,
}

impl Descriptor {
    fn after(self, b: u8) -> Self {
        match (self, b) {
            (Self::Empty | Self::Digits, b'0'..=b'9') => Self::Digits,
            (Self::Empty, b'{') => Self::Open,
            (Self::Open, b) if b.is_ascii_alphabetic() || b == b'_' => Self::Name,
            (Self::Name, b) if b.is_ascii_alphanumeric() || b == b'_' => Self::Name,
            (Self::Name, b'}') => Self::Closed,
            _ => Self::No,
        }
    }

    /// Whether a `<` or `>` right after it makes it the redirection's.
    fn is_one(self) -> bool {
        matches!(self, Self::Digits | Self::Closed)
    }
}

/// The reserved words after which the next word is still the program.
const RESERVED: [&[u8]; 10] = [
    b"if", b"then", b"else", b"elif", b"do", b"while", b"until", b"!", b"{", b"time",
];

/// Whether a program, as [`is_a_wrapper`] reads it, is the CLI and no other wrapper.
fn is_the_cli(base: &[u8]) -> bool {
    std::str::from_utf8(base)
        .is_ok_and(|base| crate::cliname::is_installed(base) && !crate::shellwrap::is_wrapper(base))
}

/// Whether the word whose zsh modifiers begin at `k` ([`zsh_modifier_at`]) may give nothing
/// and have another word after it in its command, which would then stand in its place. Every
/// modifier may give nothing: zsh 5.9 gives no word for `:a` and `:A` of an unset or empty
/// variable, nor for any modifier of an empty array, so no letter is trusted to fill the word.
/// A word with plain text after its modifiers is that text at least, and a word that ends its
/// command has nothing after it to stand in its place; a substitution modifier, or an expansion
/// or a quote after them, is not read, and may.
fn modified_word_may_vanish_before_another(src: &[char], mut k: usize) -> bool {
    while zsh_modifier_at(src, k) {
        if matches!(src[k + 1], 's' | 'g' | '&') {
            return true;
        }
        k += 2;
    }
    match src.get(k) {
        None => false,
        Some(c) if c.is_alphanumeric() || "/.-_:@,+=%~".contains(*c) => false,
        Some(' ' | '\t' | ';' | '&' | '|' | '\n' | ')') => !matches!(
            src[k..].iter().find(|c| !matches!(c, ' ' | '\t')),
            None | Some(';' | '&' | '|' | '\n' | ')')
        ),
        Some(_) => true,
    }
}

/// Whether a program, by the last segment of its path lower-cased, runs a program its operands
/// name: one of the guards' wrappers ([`crate::shellwrap::is_wrapper`], `timeout`, `stdbuf`,
/// `xargs`, zsh's `noglob` among them), `eval`, `coproc`, `function` or zsh's `-`, or the CLI,
/// whose `secret exec` runs the command its words name (#9636). Every word
/// after one, its options and their values included, is read as one that may be the program,
/// as taking an expansion off anywhere in a command is what the shell does where it is unset.
fn is_a_wrapper(base: &[u8]) -> bool {
    matches!(base, b"eval" | b"coproc" | b"function" | b"-")
        || std::str::from_utf8(base).is_ok_and(|base| {
            crate::shellwrap::is_wrapper(base) || crate::cliname::is_installed(base)
        })
}

impl Lead {
    const START: Self = Self {
        at: 0,
        command: true,
        word: None,
        quote: None,
        escaped: false,
        comment: false,
        target: false,
        operator: false,
        wrapped: false,
        by_the_cli_alone: false,
        after_the_clis_secret: false,
    };

    /// Reads `text` from where it stopped.
    fn catch_up(&mut self, text: &[u8]) {
        while self.at < text.len() {
            self.read(text[self.at]);
            self.at += 1;
        }
    }

    /// Reads `text` from where it stopped, and answers whether a word that begins at its end,
    /// or the word that has only quotes in it so far, is a command word.
    fn at_command_word(&mut self, text: &[u8]) -> bool {
        self.catch_up(text);
        // A `$` that is quoted, escaped or in a comment is no expansion.
        if self.quote == Some(b'\'') || self.escaped || self.comment || self.target {
            return false;
        }
        match self.word {
            None => self.command,
            Some(word) => word.command && !word.text,
        }
    }

    /// Reads a substitution that ends at `at` as one part of the word it stands in, which it
    /// may be the whole of: what it gives is text, never an operator.
    fn past_a_part(&mut self, at: usize) {
        self.text(b'$');
        self.operator = false;
        self.at = at;
    }

    fn read(&mut self, b: u8) {
        let operator = std::mem::take(&mut self.operator);
        if self.comment {
            if b == b'\n' {
                self.comment = false;
                self.command = true;
                self.target = false;
                self.wrapped = false;
                self.by_the_cli_alone = false;
                self.after_the_clis_secret = false;
            }
            return;
        }
        if self.escaped {
            self.escaped = false;
            // A continuation joins two lines into one word.
            if b != b'\n' {
                self.quoted(b);
            }
            return;
        }
        if let Some(q) = self.quote {
            if b == q {
                self.quote = None;
            } else if b == b'\\' && q == b'"' {
                self.escaped = true;
            } else {
                self.quoted(b);
            }
            return;
        }
        match b {
            // A redirection operator's own characters: `>&`, `<&`, `>|`, `>>`, `<>`, `<<`, zsh's
            // `>!`. Its target is the next word, whatever operator it is (#8723 round 2).
            b'&' | b'|' | b'!' | b'<' | b'>' if operator => self.operator = true,
            b'\\' => {
                self.begin_quoted();
                self.escaped = true;
            }
            b'"' | b'\'' => {
                self.begin_quoted();
                self.quote = Some(b);
            }
            b' ' | b'\t' => self.end(),
            b'\n' | b';' | b'&' | b'|' | b'(' | b'`' => {
                self.end();
                self.command = true;
                self.target = false;
                self.wrapped = false;
                self.by_the_cli_alone = false;
                self.after_the_clis_secret = false;
            }
            // A `)` ends a subshell or a substitution, and what may follow it is read as a
            // command word: a `$name` taken there is one the shell gives nothing for too.
            b')' => {
                self.end();
                self.command = true;
                self.wrapped = false;
                self.by_the_cli_alone = false;
                self.after_the_clis_secret = false;
            }
            b'<' | b'>' => {
                // A descriptor in front of it is the redirection's (`2>/dev/null`, `{fd}>x`).
                if self.word.is_some_and(|w| w.descriptor.is_one()) {
                    self.word = None;
                }
                self.end();
                self.target = true;
                self.operator = true;
            }
            b'#' if self.word.is_none() => self.comment = true,
            _ => self.text(b),
        }
    }

    fn begin(&mut self) {
        if self.word.is_none() {
            self.word = Some(WordSoFar {
                command: self.command && !self.target,
                text: false,
                head: [0; 16],
                len: 0,
                assignment: None,
                descriptor: Descriptor::Empty,
            });
        }
    }

    /// A quote or an escape that opens or continues a word, which is then no descriptor.
    fn begin_quoted(&mut self) {
        self.begin();
        if let Some(word) = self.word.as_mut() {
            word.descriptor = Descriptor::No;
        }
    }

    /// A quoted or escaped character: text, and never a descriptor.
    fn quoted(&mut self, b: u8) {
        self.text(b);
        if let Some(word) = self.word.as_mut() {
            word.descriptor = Descriptor::No;
        }
    }

    fn text(&mut self, b: u8) {
        self.begin();
        let Some(word) = self.word.as_mut() else {
            return;
        };
        let first = !word.text;
        word.text = true;
        word.descriptor = word.descriptor.after(b);
        if b == b'/' {
            word.len = 0;
        } else {
            if word.len < word.head.len() {
                word.head[word.len] = b.to_ascii_lowercase();
            }
            word.len += 1;
        }
        word.assignment = match word.assignment {
            None if first && (b.is_ascii_alphabetic() || b == b'_') => Some(false),
            Some(false)
                if b.is_ascii_alphanumeric()
                    || b == b'_'
                    || b == b'['
                    || b == b']'
                    || b == b'+' =>
            {
                Some(false)
            }
            Some(false) if b == b'=' => Some(true),
            Some(true) => Some(true),
            _ => None,
        };
    }

    fn end(&mut self) {
        let Some(word) = self.word.take() else {
            return;
        };
        if self.target {
            self.target = false;
            return;
        }
        if !word.command {
            return;
        }
        let head = word.head.get(..word.len);
        let the_clis_verb = self.after_the_clis_secret && head == Some(b"exec".as_slice());
        self.after_the_clis_secret = self.by_the_cli_alone && head == Some(b"secret".as_slice());
        if head.is_some_and(is_a_wrapper) && !the_clis_verb {
            let cli = head.is_some_and(is_the_cli);
            self.by_the_cli_alone = cli && (self.by_the_cli_alone || !self.wrapped);
            self.wrapped = true;
        }
        self.command = self.wrapped
            || word.assignment == Some(true)
            || head.is_some_and(|head| RESERVED.contains(&head));
    }
}

/// Whether the character at `k` begins a word of a command line.
fn starts_a_word(src: &[char], k: usize) -> bool {
    k == 0 || src[k - 1].is_whitespace() || ";&|()".contains(src[k - 1])
}

/// **Whether the word at `k` is a real `case` header's subject** (#8657 round 3): the word
/// before it is `case` where a command begins, and the word after it is `in`. A `case` that is
/// an argument (`git commit -m case ${x:---no-verify}`, `env -u case ${x:-git} …`) is no
/// header, and its next word's default is taken.
fn is_case_subject(src: &[char], k: usize) -> bool {
    let mut before = k;
    while before > 0 && matches!(src[before - 1], ' ' | '\t') {
        before -= 1;
    }
    if before == k || before < 4 || src[before - 4..before] != ['c', 'a', 's', 'e'] {
        return false;
    }
    // Where a command begins: the line's start, or after an operator, a newline or a
    // reserved word's place, with blanks before it.
    let mut head = before - 4;
    while head > 0 && matches!(src[head - 1], ' ' | '\t') {
        head -= 1;
    }
    let command_position = head == 0
        || matches!(src[head - 1], ';' | '&' | '|' | '(' | '\n' | '{')
        || ends_with_a_word(&src[..head], &["then", "do", "else", "elif", "!"]);
    if !command_position {
        return false;
    }
    let Some(mut after) = word_end(src, k) else {
        return false;
    };
    while src
        .get(after)
        .is_some_and(|c| matches!(c, ' ' | '\t' | '\n'))
    {
        after += 1;
    }
    src.get(after..after + 2) == Some(&['i', 'n'])
        && src
            .get(after + 2)
            .is_none_or(|c| c.is_whitespace() || *c == ';')
}

/// Whether `src` ends with one of `words` that begins a word, blanks after it read already.
fn ends_with_a_word(src: &[char], words: &[&str]) -> bool {
    words.iter().any(|word| {
        let word: Vec<char> = word.chars().collect();
        src.ends_with(&word) && starts_a_word(src, src.len() - word.len())
    })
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
        // Nor a `$(` with no `)` after it, which runs nothing either (a recorded fuzz row); one
        // whose `)` a `case` hides is not read.
        assert_eq!(spelt(".<$(<<-\n-F<>"), vec![".<$(<<-\n-F<>".to_owned()]);
        assert_eq!(
            spellings("a$(case a in a) :;; esac)b"),
            Err(Unread::Unknown)
        );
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
        for word in ["x:-a", "x-a", "x:=a", "a[0]:-a", "a[@]:-a", "!x-a"] {
            assert_eq!(body(word), Gives::Word(vec!['a']), "{word}");
        }
        for alternate in ["x:+a", "x+a", "?:+a"] {
            assert_eq!(body(alternate), Gives::Alternate(vec!['a']), "{alternate}");
        }
        for replacement in ["x/*/a", "x/#/a", "x//b/a"] {
            assert_eq!(
                body(replacement),
                Gives::Replacement(vec!['a']),
                "{replacement}"
            );
        }
        for unknown in [
            ":-a", "x::=a", "${x}:-a", "=x:-a", "~x:-a", "^x:-a", "+x:-a", "(q)x",
        ] {
            assert_eq!(body(unknown), Gives::Unknown, "{unknown}");
        }
    }

    fn taken(cmd: &str) -> Vec<String> {
        with_defaults_taken(cmd).expect("read")
    }

    #[test]
    fn a_default_is_taken_and_its_operators_stay_words() {
        assert_eq!(
            taken("${x:-git} commit ${y:---no-verify}"),
            ["git commit --no-verify"]
        );
        assert_eq!(taken("${x:-cat #a;b\nc} f"), ["cat \\#a\\;b c f"]);
        assert!(taken("cat ${x} '${y:-a}'").is_empty());
        assert!(taken("case ${1:-a b} in *) ;; esac").is_empty());
        assert_eq!(taken("showcase ${x:-a}"), ["showcase a"]);
    }

    #[test]
    fn an_alternate_is_taken_on_a_line_of_its_own() {
        assert_eq!(
            taken("git commit ${a:+-m} ${x:---no-verify}"),
            ["git commit  --no-verify", "git commit -m ${x:---no-verify}"]
        );
        // Where `x` is unset bash gives nothing for a replacement, and zsh may give its word.
        assert_eq!(taken("${x/a/git} f"), [" f", "git f"]);
    }

    #[test]
    fn only_a_real_case_headers_subject_is_left_as_written() {
        assert_eq!(
            taken("git commit -m case ${x:---no-verify}"),
            ["git commit -m case --no-verify"]
        );
        assert_eq!(taken("env -u case ${x:-git} f"), ["env -u case git f"]);
        assert_eq!(
            taken("true; case ${1:-a} in a) ${y:-git} f;; esac"),
            ["true; case ${1:-a} in a) git f;; esac"]
        );
    }

    #[test]
    fn a_default_in_a_substitution_a_comment_or_a_heredoc_is_read_where_it_stands() {
        assert_eq!(taken("echo \"$(${x:-git} log)\""), ["echo \"$(git log)\""]);
        assert_eq!(taken("# it's\n${x:-git} f # '"), ["# it's\ngit f # '"]);
        assert_eq!(
            taken("cat <<E\nit's\nE\n${x:-git} f # '"),
            ["cat <<E\nit's\nE\ngit f # '"]
        );
        assert_eq!(
            taken(": $(cat <<'E'\n)\nE\n); ${x:-git} f"),
            [": $(cat <<'E'\n)\nE\n); git f"]
        );
    }

    #[test]
    fn a_part_the_rewrite_cannot_read_makes_the_line_unread() {
        for cmd in [
            ": $(case a in (a) :;; esac); ${x:-git} f",
            ": ${a:-$(case a in a) :;; esac)}; ${x:-git} f",
            ": $(true # )\n); ${x:-git} f",
            ": ${a:-${a:-${a:-${a:-${a:-${a:-${a:-${a:-${a:-${a:-b}}}}}}}}}}; ${x:-git} f",
            "cat \"${y:+'}${x:-.charter}${w:+'}/f\"",
            "cat <<$E\nx\n$E\n${x:-git} f",
        ] {
            assert_eq!(with_defaults_taken(cmd), Err(LineUnread), "{cmd:?}");
        }
        // A backquote closes at the next backquote, whatever it holds, so it is read.
        assert_eq!(
            taken(": `case a in (a) :;; esac`; ${x:-git} f"),
            [": `case a in (a) :;; esac`; git f"]
        );
        // With no closing character after it, a `${` or `$(` runs nothing, as before.
        assert!(taken("cat ${x:-a").is_empty());
        assert!(taken("${x:-a} $(case").len() == 1);
    }

    #[test]
    fn a_quote_inside_a_double_quoted_default_is_a_character() {
        assert!(spelt("\"${y:-'}${x:-.charter}/f\"").contains(&"'.charter/f".to_owned()));
        assert_eq!(
            spellings("\"${y:+'}${x:-.charter}${w:+'}/f\""),
            Err(Unread::Unknown)
        );
        assert!(spelt("\"${x:-'a'}\"").contains(&"'a'".to_owned()));
    }

    #[test]
    fn a_command_word_that_may_expand_to_nothing_is_taken_off_where_every_variable_is_unset() {
        for (cmd, unset) in [
            ("$a cat f", " cat f"),
            ("${a} cat f", " cat f"),
            ("$a$b cat f", " cat f"),
            ("\"$a\"cat f", "\"\"cat f"),
            ("$a \"cat\" f", " \"cat\" f"),
            ("$1 $@ ${!a} ${a[0]} ${a#x} cat f", "     cat f"),
            ("x=1 $a cat f", "x=1  cat f"),
            ("x=\"a b\" $a cat f", "x=\"a b\"  cat f"),
            (">/dev/null $a cat f", ">/dev/null  cat f"),
            ("2>/dev/null $a cat f", "2>/dev/null  cat f"),
            ("echo; $a cat f", "echo;  cat f"),
            ("if x; then $a cat f; fi", "if x; then  cat f; fi"),
            ("echo $($a cat f)", "echo $( cat f)"),
            ("env $a cat f", "env  cat f"),
            ("env -u x $a cat f", "env -u x  cat f"),
            ("sudo -u root $a cat f", "sudo -u root  cat f"),
            ("${x:-$a} cat f", " cat f"),
            ("$a \\\ncat f", " \\\ncat f"),
            ("cat <<E\n$a\nE\n$a cat f", "cat <<E\n$a\nE\n cat f"),
            // #8723 round 2: a substitution in double quotes is a line of its own.
            ("echo \"$($a cat f)\"", "echo \"$( cat f)\""),
            ("echo \"`$a cat f`\"", "echo \"` cat f`\""),
            ("x=\"$($a cat f)\"", "x=\"$( cat f)\""),
            // A replacement, and a form not read, give nothing where the variable is unset.
            ("${a/x/y} cat f", " cat f"),
            ("$a${b//x/y} cat f", " cat f"),
            ("${=a} ${(q)a} cat f", "  cat f"),
            // A wrapper by its path's last segment, or one the guards know.
            ("/usr/bin/env $a cat f", "/usr/bin/env  cat f"),
            ("timeout 5 $a cat f", "timeout 5  cat f"),
            ("time -p $a cat f", "time -p  cat f"),
            ("NOGLOB $a cat f", "NOGLOB  cat f"),
            // A redirection's operator with its `&`, `|` or `!`, and a descriptor in front.
            (">&2 $a cat f", ">&2  cat f"),
            (">| out $a cat f", ">| out  cat f"),
            ("2>&- $a cat f", "2>&-  cat f"),
            ("{fd}>x $a cat f", "{fd}>x  cat f"),
            // zsh's forms.
            ("$=a $~a $^a cat f", "   cat f"),
            ("$a[1] cat f", " cat f"),
            ("$aé cat f", " cat f"),
            ("$12 cat f", " cat f"),
            // A word longer than the reader keeps of it is no wrapper and no reserved word.
            (
                "a_very_long_program_name x; $a cat f",
                "a_very_long_program_name x;  cat f",
            ),
            (
                "/a/very/long/path/to/an/env $a cat f",
                "/a/very/long/path/to/an/env  cat f",
            ),
        ] {
            assert!(
                taken(cmd).contains(&unset.to_owned()),
                "{cmd:?}: {:?}",
                taken(cmd)
            );
        }
    }

    #[test]
    fn an_expansion_where_no_command_word_begins_is_left_as_written() {
        for cmd in [
            "cat $a",
            "echo x $a cat f",
            "cd $DIR && cat f",
            "echo '$a cat f'",
            "echo \\$a cat f",
            "echo # $a cat f",
            "$0 -c ls",
            "$# $? $$ $- cat f",
            "${#a} ${a:?no} cat f",
            "x=$a make",
            "echo \"x $a\" $(echo $a)",
            "\"2\">x $a cat f",
            "2 >x $a cat f",
        ] {
            assert_eq!(taken(cmd), Vec::<String>::new(), "{cmd:?}");
        }
    }

    #[test]
    fn a_subscript_or_a_modifier_whose_end_is_not_read_makes_the_line_unread() {
        for cmd in ["$a[1 cat f", "$a:h cat f", "$a[x y] cat f"] {
            assert_eq!(with_defaults_taken(cmd), Err(LineUnread), "{cmd:?}");
        }
    }

    /// The CLI's own words are read where a zsh modifier stands in a word with plain text after
    /// it, or that no word follows (#9636 round 2). A bare modified word before another word is
    /// still not read, whatever its letters: zsh 5.9 gives no word for `:a` or `:A` of an unset
    /// or empty variable, nor for `:h` of an empty array (#9636 round 3), and the CLI may then
    /// run the word after it.
    #[test]
    fn a_modified_word_of_the_clis_own_is_read_where_it_cannot_make_another_the_command() {
        for cmd in [
            "purlis secret exec v -- rsync x $HOST:a/",
            "purlis secret exec v -- rsync x $HOST:A/ dest",
            "purlis secret exec v -- scp f $H:h/x y",
            "purlis secret exec v -- scp f $H:a",
            "purlis secret exec v -- scp f $H:A; ls",
            "purlis secret exec v -- scp f $H:t",
            "purlis secret exec v -- scp f $H:t; ls",
            "purlis secret exec v -- rsync -a $SRC:t/ dest",
        ] {
            assert!(with_defaults_taken(cmd).is_ok(), "{cmd:?}");
        }
        for cmd in [
            "purlis secret exec v $E:t git add -A",
            "purlis secret exec v -- $E:a git add -A",
            "purlis secret exec v -- $E:A git add -A",
            "purlis secret exec v -- $E:h git add -A",
            "purlis secret exec v -- $E:h:h git add -A",
            "purlis secret exec v -- $E:a:A git add -A",
            "purlis secret $E:h exec v -- git add -A",
            "purlis dispatch note $id:h x",
            "purlis secret exec v $E:s/x/y/ git add -A",
            "purlis secret exec v $E:t\"\" git add -A",
            "nice purlis secret exec v $E:h git add -A",
            "purlis secret exec v nice $E:h git add -A",
            "nice $E:h git add -A",
        ] {
            assert_eq!(with_defaults_taken(cmd), Err(LineUnread), "{cmd:?}");
        }
    }

    /// #9791: a default past a `#` that goes on with a word is one the shell takes, and one in a
    /// comment is not.
    #[test]
    fn a_default_past_a_hash_that_goes_on_with_a_word_is_taken() {
        assert_eq!(
            with_defaults_taken("echo $(a)#b; ${x:-git} c"),
            Ok(vec!["echo $(a)#b; git c".to_owned()])
        );
        assert_eq!(with_defaults_taken("(a)#b; ${x:-git} c"), Ok(Vec::new()));
        // In a substitution, a quote after such a `#` leaves its close unread.
        let text = |s: &str| s.chars().collect::<Vec<_>>();
        assert_eq!(paren_end(&text("echo $(a)#b\n)"), 0, 0), Some(12));
        assert_eq!(paren_end(&text("echo $(a)#'\n)"), 0, 0), None);
    }
}
