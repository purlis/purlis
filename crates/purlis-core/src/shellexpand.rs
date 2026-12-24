// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A command line as the shell expands its words, for the arms that match git and ssh by
//! name** (#10225).
//!
//! The attended git arms ([`crate::projectgit`], [`crate::branchgit`], [`crate::planeroot`]) and
//! the one-credential arm ([`crate::credguard`]) read a git subcommand, an ssh host or user and
//! the program by the word the lexer hands them. Quotes and backslashes are taken out by the
//! lexer, but a brace is not: bash and zsh expand `pu{s..s}h` to `push` and `{a,b}` to `a b`
//! before the command runs. And `xargs -I% git % …` runs git with a verb its input gives.
//!
//! [`readings`] answers the other texts those arms are asked of, beside the line itself, so a
//! refusal of any of them stands and nothing the line alone is refused for is let through:
//!
//! * [`with_braces_expanded`]: the line with each word that holds a brace written out as the
//!   words the shell makes of it. The words are the ones [`shellseg::segment_readings`] lexes,
//!   each read from its source spelling and put back where it stands, so a redirection, a
//!   substitution, a comment or a loop around it is read by the lexer every arm reads by. A
//!   script handed to a shell ([`shellwrap::scripts_handed_on`]: `sh -c`, `eval`, a here-string)
//!   is read the same way and put back quoted, and a heredoc's body is read where a shell runs
//!   it and left as data where only another language does ([`heredoc::heredoc_layout`]). A
//!   brace the shells read differently (a quoted, escaped or `$` end, a step, a `+` sign, a
//!   zero-padded end) or a sequence too long to write out is left as it stands, except in a
//!   command one of whose words names a program the arms read (`NAMES_READ`), where it makes
//!   the line one the gate cannot read; so does a brace past [`MOST_WORDS`] words anywhere;
//! * [`with_xargs_words_filled`]: a command `xargs` places its input into (`-I`, `-J`, `-i`,
//!   `--replace`) written once for each word an arm reads by name (every subcommand git runs as
//!   its own, a program, a forge's host, the flags that write), and a git `xargs` appends its
//!   input to written with each subcommand where it has none and with those flags where it has
//!   one. Each is read again in each script a shell is handed.
//!
//! No text made here is longer than [`guardcaps::MAX_COMMAND_BYTES`]: one that would be makes
//! the line one the gate cannot read. Each is asked only where it differs from the line, so an
//! ordinary line costs one scan.

use crate::guardcaps;
use crate::heredoc;
use crate::shellseg;
use crate::shellwrap;

/// The most words one word's braces may make before the line is read as unreadable.
pub const MOST_WORDS: usize = 1024;

/// The programs whose words the arms read by name: a brace the shells read differently is
/// refused only in a command one of whose words, expanded, names one of them.
const NAMES_READ: &[&str] = &[
    "git", "ssh", "scp", "sftp", "gh", "glab", "purlis", "sh", "bash", "zsh", "dash", "ksh",
    "fish", "eval", "env", "xargs",
];

/// What [`with_braces_expanded`] makes of a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expanded {
    /// No brace in it expands.
    Same,
    /// The line with its brace expansions written out as their words.
    To(String),
    /// A brace in it makes more than [`MOST_WORDS`] words, is one the shells read differently in
    /// a command that names a program the arms read, or the line would grow past
    /// [`guardcaps::MAX_COMMAND_BYTES`].
    Unreadable,
}

/// The other texts the git and credential arms read `cmd` as (the module's doc), each differing
/// from it; `None` where `cmd` is one they cannot be asked of whole ([`Expanded::Unreadable`]).
///
/// What the lexer meets while this looks for words to write out (a script read with a placed
/// word in it, say) is not told to the caller's [`shellseg::unread_within`]: it says nothing of
/// the line, which the arms read and tell of themselves, as they do of each text given here.
/// Where this cannot read what it must, it answers `None`.
pub fn readings(cmd: &str) -> Option<Vec<String>> {
    shellseg::unread_within(|| readings_of(cmd)).0
}

/// [`readings`], its lexer's unread parts told to the caller.
fn readings_of(cmd: &str) -> Option<Vec<String>> {
    let expanded = match with_braces_expanded(cmd) {
        Expanded::Same => None,
        Expanded::To(text) => Some(text),
        Expanded::Unreadable => return None,
    };
    let mut out = Vec::new();
    for text in std::iter::once(cmd).chain(expanded.as_deref()) {
        out.extend(with_xargs_words_filled(text)?);
        if text.contains("xargs") {
            for script in handed_scripts(text, 0)? {
                out.extend(with_xargs_words_filled(&script)?);
            }
        }
    }
    out.extend(expanded);
    Some(out)
}

/// Whether `text` holds a `{` that a `,` or a `..` follows at its own depth before the `}`
/// that closes it: only such a brace expands, in bash and in zsh (`${x:-y}` and `{}` do not).
/// One pass, quotes not looked at but for two dots they split (`.''.`, `."".`, `.\.`), which
/// zsh still reads as a range: so it says yes to more than expands and never no to one that
/// does. Where it says no, the text is read as written and no reader is asked to lex it again
/// for nothing (#10221's cold reads).
fn may_expand_a_brace(text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    let mut open: Vec<bool> = Vec::new();
    for (at, &c) in chars.iter().enumerate() {
        match c {
            '{' => open.push(false),
            '}' => {
                if open.pop() == Some(true) {
                    return true;
                }
            }
            ',' => {
                if let Some(top) = open.last_mut() {
                    *top = true;
                }
            }
            '.' if !open.is_empty()
                && chars[at + 1..]
                    .iter()
                    .find(|next| !matches!(next, '\'' | '"' | '\\' | '$'))
                    == Some(&'.') =>
            {
                if let Some(top) = open.last_mut() {
                    *top = true;
                }
            }
            _ => {}
        }
    }
    false
}

/// How many scripts deep, a script handed to a shell in one, a brace is still read.
const MOST_LEVELS: usize = 4;

/// **`cmd` with each word that holds a brace written out as the shell's words** (the module's
/// doc).
pub fn with_braces_expanded(cmd: &str) -> Expanded {
    if !may_expand_a_brace(cmd) {
        return Expanded::Same;
    }
    match expanded_text(cmd, 0) {
        Err(Stop) => Expanded::Unreadable,
        Ok(None) => Expanded::Same,
        Ok(Some(text)) if text.len() > guardcaps::MAX_COMMAND_BYTES => Expanded::Unreadable,
        Ok(Some(text)) => Expanded::To(text),
    }
}

/// The line cannot be read whole: a brace in it is too large, or one the shells read
/// differently stands where an arm reads the word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Stop;

/// `cmd`, `level` scripts deep, with each brace written out; `None` where nothing changes.
fn expanded_text(cmd: &str, level: usize) -> Result<Option<String>, Stop> {
    let text = shellseg::unbacktick(cmd);
    let chars: Vec<char> = text.chars().collect();
    let newlines: Vec<usize> = (0..chars.len()).filter(|&k| chars[k] == '\n').collect();
    let data = data_lines(cmd, newlines.len() + 1);
    let mut budget = chars.len().saturating_mul(8).max(4096);
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    for reading in shellseg::segment_readings(cmd) {
        let mut names = reading
            .own
            .iter()
            .any(|word| NAMES_READ.contains(&shellwrap::base_lower(word).as_str()));
        let mut doubtful = false;
        let mut words: Vec<(usize, usize, String)> = Vec::new();
        for (k, source) in reading.own_source.iter().enumerate() {
            let Some(Some((start, end))) = reading.own_span.get(k).copied() else {
                continue;
            };
            if !source.contains('{') || data.get(line_of(&newlines, start)) == Some(&true) {
                continue;
            }
            let word = word_of(source);
            match expand_word(&word, &mut budget, 0) {
                Ok(made) => {
                    names |= made.iter().any(|made| names_a_program_read(made));
                    if made.len() != 1 || made[0] != word {
                        let spelled: Vec<String> = made
                            .iter()
                            .map(|made| made.iter().map(|&(c, _)| c).collect())
                            .collect();
                        words.push((start, end, spelled.join(" ")));
                    }
                }
                Err(Brace::Doubtful) => doubtful = true,
                Err(Brace::TooMany) => return Err(Stop),
            }
        }
        if doubtful && names {
            return Err(Stop);
        }
        edits.extend(words);
        let (program, _, argv) = shellwrap::split_env(&reading.own);
        for script in shellwrap::scripts_handed_on(&program, &argv) {
            if !may_expand_a_brace(&script) {
                continue;
            }
            if level >= MOST_LEVELS {
                return Err(Stop);
            }
            let Some(expanded) = expanded_text(&script, level + 1)? else {
                continue;
            };
            let at = reading.own.iter().position(|word| *word == script);
            match at.and_then(|at| reading.own_span.get(at).copied().flatten()) {
                Some((start, end)) => edits.push((start, end, quoted(&expanded))),
                // `eval`'s words joined: read as the script on a line of its own.
                None => edits.push((chars.len(), chars.len(), format!("\n{expanded}"))),
            }
        }
    }
    if edits.is_empty() {
        return Ok(None);
    }
    Ok(Some(with_edits(&chars, edits)))
}

/// `chars` with each edit's span written as its text, in order; an edit that overlaps one before
/// it is passed over.
fn with_edits(chars: &[char], mut edits: Vec<(usize, usize, String)>) -> String {
    edits.sort_by_key(|edit| (edit.0, edit.1));
    let mut out = String::with_capacity(chars.len());
    let mut from = 0;
    for (start, end, with) in edits {
        if start < from || end > chars.len() {
            continue;
        }
        out.extend(&chars[from..start]);
        out.push_str(&with);
        from = end;
    }
    out.extend(&chars[from..]);
    out
}

/// `text` as one word a shell reads back as it is: in single quotes.
fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

/// The line the character `at` stands on, by where each newline of the text stands.
fn line_of(newlines: &[usize], at: usize) -> usize {
    newlines.partition_point(|&newline| newline < at)
}

/// For each line of `cmd`, whether it is a heredoc's body no shell runs (data, or a script of
/// another language), where a brace is no word of any command. Every line is read where the
/// layout's lines are not the line's own.
fn data_lines(cmd: &str, lines: usize) -> Vec<bool> {
    if !cmd.contains("<<") {
        return vec![false; lines];
    }
    let layout = heredoc::heredoc_layout(cmd);
    if layout.len() != lines {
        return vec![false; lines];
    }
    layout
        .iter()
        .map(|line| {
            let substitutes = line.expands && (line.text.contains("$(") || line.text.contains('`'));
            line.body && (line.foreign || !line.executed) && !substitutes
        })
        .collect()
}

/// One character of a word, and whether a brace or comma it is counts: it stands unquoted,
/// unescaped and outside any `$(…)`, `${…}` or `$'…'`.
type Ch = (char, bool);

/// `source`, one word as the line spells it, as [`Ch`]s.
fn word_of(source: &str) -> Vec<Ch> {
    let s: Vec<char> = source.chars().collect();
    let mut out = Vec::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        let end = match (s[i], s.get(i + 1)) {
            ('\\', _) => i + 2,
            ('\'', _) => closing(&s, i + 1, '\'', false),
            ('"', _) => closing(&s, i + 1, '"', true),
            ('$', Some('\'')) => closing(&s, i + 2, '\'', true),
            ('$', Some('(')) => matching(&s, i + 1, '(', ')'),
            ('$', Some('{')) => matching(&s, i + 1, '{', '}'),
            (c, _) => {
                out.push((c, true));
                i += 1;
                continue;
            }
        };
        let end = end.min(s.len());
        out.extend(s[i..end].iter().map(|&c| (c, false)));
        i = end;
    }
    out
}

/// One past where the quote `q` opened before `from` closes in `s`, or its end; a backslash
/// escapes the next character where `escapes`.
fn closing(s: &[char], from: usize, q: char, escapes: bool) -> usize {
    let mut i = from;
    while i < s.len() {
        match s[i] {
            '\\' if escapes => i += 2,
            c if c == q => return i + 1,
            _ => i += 1,
        }
    }
    s.len()
}

/// One past the `close` that matches the `open` at `at` in `s`, passing over quotes, or its end.
fn matching(s: &[char], at: usize, open: char, close: char) -> usize {
    let mut depth = 0usize;
    let mut i = at;
    while i < s.len() {
        match s[i] {
            '\\' => i += 1,
            '\'' => i = closing(s, i + 1, '\'', false) - 1,
            '"' => i = closing(s, i + 1, '"', true) - 1,
            c if c == open => depth += 1,
            c if c == close => {
                depth -= 1;
                if depth == 0 {
                    return i + 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    s.len()
}

/// The programs that run a word they are handed as a script.
const SHELLS: &[&str] = &["sh", "bash", "zsh", "dash", "ksh", "fish", "eval"];

/// Whether `word`, read as a script with `mark` where `xargs` places a word, may run that word
/// or names a program an arm reads: a command of it names one, or the placed word stands as a
/// command's program, past its wrappers. A word holding no `mark` places nothing; a script the
/// lexer makes no command of may run anything.
fn a_script_may_run_a_placed_word(word: &str, mark: &str) -> bool {
    const PLACED: &str = "zzplacedbyxargs";
    if !word.contains(mark) {
        return false;
    }
    let script = word.replace(mark, PLACED);
    let readings = shellseg::segment_readings(&script);
    if readings.is_empty() {
        return true;
    }
    readings.iter().any(|reading| {
        reading
            .own
            .iter()
            .any(|own| NAMES_READ.contains(&shellwrap::base_lower(own).as_str()))
            || shellwrap::split_env_chdir(&reading.own)
                .prog
                .contains(PLACED)
    })
}

/// Whether `word`, quotes taken out, names a program in [`NAMES_READ`], by its path's last part.
fn names_a_program_read(word: &[Ch]) -> bool {
    let bare: String = word
        .iter()
        .filter(|&&(c, counts)| counts || !matches!(c, '\'' | '"' | '\\'))
        .map(|&(c, _)| c)
        .collect();
    NAMES_READ.contains(&shellwrap::base_lower(&bare).as_str())
}

/// Why a word's braces are not written out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Brace {
    /// The shells read a brace in it differently, or it is a sequence too long to write out.
    Doubtful,
    /// It makes more than [`MOST_WORDS`] words, nests past [`MOST_NESTING`], or spends the
    /// budget.
    TooMany,
}

/// How deep braces nested in braces are expanded before a word is read as too large.
const MOST_NESTING: usize = 32;

/// The longest text a sequence expression may have (`-1000000..1000000..10`).
const LONGEST_SEQUENCE: usize = 48;

/// **The words the shell's brace expansion makes of `word`**, as bash's `brace_expand` makes them:
/// each brace that expands, left to right, makes every word so far once for each of its
/// alternatives (themselves expanded); the text between braces is added to each. One walk of the
/// word at each depth, so a word of braces that do not expand (`{{{…`, `{x}{x}…`) is read in
/// linear time.
fn expand_word(word: &[Ch], budget: &mut usize, depth: usize) -> Result<Vec<Vec<Ch>>, Brace> {
    if depth > MOST_NESTING {
        return Err(Brace::TooMany);
    }
    let closes = closes_of(word);
    let mut made: Vec<Vec<Ch>> = vec![Vec::new()];
    let mut text_from = 0;
    let mut i = 0;
    while i < word.len() {
        if word[i] != ('{', true) {
            i += 1;
            continue;
        }
        let Some(close) = closes[i] else {
            i += 1;
            continue;
        };
        let Some(alternatives) = alternatives(word, i, close, &closes)? else {
            i += 1;
            continue;
        };
        add_text(&mut made, &word[text_from..i], budget)?;
        let mut each = Vec::new();
        for alternative in &alternatives {
            each.extend(expand_word(alternative, budget, depth + 1)?);
        }
        if let [one] = &each[..] {
            // One word (`{s..s}`): added in place, as text is.
            add_text(&mut made, one, budget)?;
        } else {
            let mut next = Vec::new();
            for so_far in &made {
                for one in &each {
                    if next.len() == MOST_WORDS {
                        return Err(Brace::TooMany);
                    }
                    let len = so_far.len() + one.len() + 1;
                    *budget = budget.checked_sub(len).ok_or(Brace::TooMany)?;
                    let mut word = Vec::with_capacity(len);
                    word.extend_from_slice(so_far);
                    word.extend_from_slice(one);
                    next.push(word);
                }
            }
            made = next;
        }
        i = close + 1;
        text_from = i;
    }
    add_text(&mut made, &word[text_from..], budget)?;
    Ok(made)
}

/// Adds `text` to each word of `made`, within the budget.
fn add_text(made: &mut [Vec<Ch>], text: &[Ch], budget: &mut usize) -> Result<(), Brace> {
    if text.is_empty() {
        return Ok(());
    }
    for word in made {
        *budget = budget.checked_sub(text.len()).ok_or(Brace::TooMany)?;
        word.extend_from_slice(text);
    }
    Ok(())
}

/// Where each unquoted `{` of `word` is matched by an unquoted `}`, by depth, in one pass.
fn closes_of(word: &[Ch]) -> Vec<Option<usize>> {
    let mut closes = vec![None; word.len()];
    let mut open = Vec::new();
    for (k, &ch) in word.iter().enumerate() {
        match ch {
            ('{', true) => open.push(k),
            ('}', true) => {
                if let Some(o) = open.pop() {
                    closes[o] = Some(k);
                }
            }
            _ => {}
        }
    }
    closes
}

/// The alternatives of the brace that opens at `open` and closes at `close`, where it expands: it
/// holds an unquoted `,` at its own depth (a brace nested in it is passed over whole), or is a
/// sequence ([`sequence`]). `None` where it does not, as `{}`, `{fd}` and `{x}` do not.
fn alternatives(
    word: &[Ch],
    open: usize,
    close: usize,
    closes: &[Option<usize>],
) -> Result<Option<Vec<Vec<Ch>>>, Brace> {
    let mut commas = Vec::new();
    let mut nested = false;
    let mut j = open + 1;
    while j < close {
        match word[j] {
            ('{', true) => {
                nested = true;
                j = closes[j].map_or(j + 1, |inner| inner + 1);
            }
            (',', true) => {
                commas.push(j);
                j += 1;
            }
            _ => j += 1,
        }
    }
    if commas.is_empty() {
        let inner = &word[open + 1..close];
        if nested || inner.len() > LONGEST_SEQUENCE {
            return Ok(None);
        }
        return sequence(inner);
    }
    let mut made = Vec::with_capacity(commas.len() + 1);
    let mut from = open + 1;
    for at in commas.into_iter().chain([close]) {
        made.push(word[from..at].to_vec());
        from = at + 1;
    }
    Ok(Some(made))
}

/// **A sequence expression's words**: `x..y` of two integers or two single characters, as bash
/// 3.2 and zsh both read it. `None` where `inner` is no sequence for either shell, and
/// [`Brace::Doubtful`] where the two read it differently or it is too long to write out: an end
/// quoted, escaped or holding a `$` (zsh reads it, bash does not), a step (bash 3.2 reads
/// none, and zsh reverses a negative one), a `+` sign (zsh's alone), a zero-padded end (bash 3.2
/// pads none), or past [`MOST_WORDS`] words.
fn sequence(inner: &[Ch]) -> Result<Option<Vec<Vec<Ch>>>, Brace> {
    let plain: String = inner
        .iter()
        .filter(|&&(c, counts)| counts || !matches!(c, '\'' | '"' | '\\'))
        .map(|&(c, _)| c)
        .collect();
    let parts: Vec<&str> = plain.split("..").collect();
    let (from, to) = match parts[..] {
        [from, to] | [from, to, _] => (from, to),
        _ => return Ok(None),
    };
    let is_int = |p: &str| p.parse::<i64>().is_ok();
    let an_end = |p: &str| is_int(p) || p.chars().count() == 1 || p.contains('$');
    if !an_end(from) || !an_end(to) {
        return Ok(None);
    }
    if let Some(step) = parts.get(2) {
        return if is_int(step) || step.contains('$') {
            Err(Brace::Doubtful)
        } else {
            Ok(None)
        };
    }
    let padded = |s: &str| {
        let digits = s.trim_start_matches('-');
        digits.len() > 1 && digits.starts_with('0')
    };
    let escaped = inner.iter().any(|&(_, counts)| !counts);
    if escaped
        || [from, to]
            .iter()
            .any(|p| p.contains('$') || p.starts_with('+') || padded(p))
    {
        return Err(Brace::Doubtful);
    }
    let word = |s: String| s.chars().map(|c| (c, false)).collect::<Vec<Ch>>();
    let ends = match (from.parse::<i64>(), to.parse::<i64>()) {
        (Ok(a), Ok(b)) => (a, b),
        _ => {
            let (Some(a), Some(b)) = (from.chars().next(), to.chars().next()) else {
                return Ok(None);
            };
            if is_int(from) != is_int(to) {
                return Ok(None);
            }
            (i64::from(u32::from(a)), i64::from(u32::from(b)))
        }
    };
    let numbers = is_int(from);
    let (a, b) = ends;
    if a.abs_diff(b) >= MOST_WORDS as u64 {
        return Err(Brace::Doubtful);
    }
    let mut made = Vec::new();
    let mut n = a;
    loop {
        let spelled = if numbers {
            n.to_string()
        } else {
            match u32::try_from(n).ok().and_then(char::from_u32) {
                Some(c) => c.to_string(),
                None => return Err(Brace::Doubtful),
            }
        };
        made.push(word(spelled));
        if n == b {
            break;
        }
        n += if a < b { 1 } else { -1 };
    }
    Ok(Some(made))
}

/// Every script a shell is handed on `cmd`, and in those, `level` scripts deep; `None` past
/// [`MOST_LEVELS`].
fn handed_scripts(cmd: &str, level: usize) -> Option<Vec<String>> {
    let mut out = Vec::new();
    for reading in shellseg::segment_readings(cmd) {
        let (program, _, argv) = shellwrap::split_env(&reading.own);
        for script in shellwrap::scripts_handed_on(&program, &argv) {
            if level >= MOST_LEVELS {
                return None;
            }
            out.extend(handed_scripts(&script, level + 1)?);
            out.push(script);
        }
    }
    Some(out)
}

/// The flags an arm refuses a git for, written in place of a word `xargs` gives a git: one word
/// the shell splits into each.
const FLAGS_READ: &str =
    "--no-verify --force --force-with-lease --mirror --delete --prune --hard --all --tags -f -D";

/// What a word `xargs` places is written as ([`with_xargs_words_filled`]), in two groups each
/// written into texts of its own: every subcommand git runs as its own, an alias's name and the
/// programs and forge hosts the arms read by name; then [`FLAGS_READ`]. Apart, so that no text
/// spells a verb from one filled command and a flag from another as one command's.
fn words_filled() -> [Vec<&'static str>; 2] {
    [names_filled().collect(), vec![FLAGS_READ]]
}

/// The first group of [`words_filled`].
fn names_filled() -> impl Iterator<Item = &'static str> {
    crate::branchgit::GITS_OWN.iter().copied().chain([
        "zz-alias",
        "git",
        "ssh",
        "gh",
        "glab",
        "github.com",
        "gitlab.com",
    ])
}

/// **`cmd` with each command `xargs` fills in from its input written out as the words the arms
/// read by name** (the module's doc): each text is the line with one such command's words, from
/// the first after `xargs`'s options to the segment's last, replaced by a run of them joined by
/// `;`, as many texts as [`guardcaps::MAX_COMMAND_BYTES`] asks. `None` where an option of an
/// `xargs` is one it does not know, or a single filled command would not fit.
pub fn with_xargs_words_filled(cmd: &str) -> Option<Vec<String>> {
    if !cmd.contains("xargs") {
        return Some(Vec::new());
    }
    let text = shellseg::unbacktick(cmd);
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    for reading in shellseg::segment_readings(cmd) {
        let own = &reading.own;
        // The `xargs` the segment runs, past its wrappers and assignments; a word `xargs`
        // that is no program (`grep xargs -A3 f`) runs nothing.
        let Some(at) = own
            .iter()
            .position(|word| matches!(shellwrap::base_lower(word).as_str(), "xargs" | "gxargs"))
        else {
            continue;
        };
        if !shellwrap::split_env(&own[..at]).0.is_empty() {
            continue;
        }
        let (placed, from) = xargs_command(own, at)?;
        let spans = &reading.own_span;
        let (Some(Some((start, _))), Some(Some((_, end)))) = (spans.get(from), spans.last()) else {
            continue;
        };
        let sources = &reading.own_source[from..];
        let groups: Vec<Vec<String>> = match placed {
            Placed::Into(mark) => {
                if !sources.iter().any(|source| source.contains(mark.as_str())) {
                    continue;
                }
                // A word placed into a program no arm reads (`xargs -I{} echo {}`) is no
                // program's word an arm reads; one placed as the program, or into one an arm
                // reads (git, ssh, a shell, env), is written out.
                let run = shellwrap::split_env_chdir(&own[from..]);
                let read = run.prog.is_empty()
                    || run.prog.contains(mark.as_str())
                    || NAMES_READ.contains(&shellwrap::base_lower(&run.prog).as_str());
                if !read {
                    continue;
                }
                // A script handed to a shell runs a placed word only where it names a program
                // an arm reads, or puts the word where a command starts (`sh -c '% push'`).
                if SHELLS.contains(&shellwrap::base_lower(&run.prog).as_str())
                    && !own[from..]
                        .iter()
                        .any(|word| a_script_may_run_a_placed_word(word, &mark))
                {
                    continue;
                }
                // A git whose verb, not placed, is one that only reads whatever it is given
                // reads whatever is placed.
                if shellwrap::base_lower(&run.prog) == "git" {
                    let (_, post) = shellwrap::git_globals(&run.argv);
                    if post.first().is_some_and(|sub| {
                        !sub.contains(mark.as_str())
                            && crate::branchgit::ONLY_READ.contains(&sub.as_str())
                    }) {
                        continue;
                    }
                }
                // Past git's `--` a placed word is a path, not a verb or a flag.
                if shellwrap::base_lower(&run.prog) == "git" {
                    let ends = sources.iter().position(|source| source == "--");
                    let placed_before = sources
                        .iter()
                        .take(ends.unwrap_or(sources.len()))
                        .any(|source| source.contains(mark.as_str()));
                    if !placed_before {
                        continue;
                    }
                }
                // git's flags change nothing a forge's own CLI does.
                let groups = if matches!(shellwrap::base_lower(&run.prog).as_str(), "gh" | "glab") {
                    1
                } else {
                    2
                };
                words_filled()
                    .iter()
                    .take(groups)
                    .map(|group| {
                        group
                            .iter()
                            .map(|filled| {
                                let words: Vec<String> = sources
                                    .iter()
                                    .map(|source| source.replace(mark.as_str(), filled))
                                    .collect();
                                words.join(" ")
                            })
                            .collect()
                    })
                    .collect()
            }
            Placed::Appended => {
                let run = shellwrap::split_env_chdir(&own[from..]);
                if shellwrap::base_lower(&run.prog) != "git" {
                    continue;
                }
                let (_, post) = shellwrap::git_globals(&run.argv);
                let head = sources.join(" ");
                if post.is_empty() {
                    words_filled()
                        .iter()
                        .map(|group| {
                            group
                                .iter()
                                .map(|filled| format!("{head} {filled}"))
                                .collect()
                        })
                        .collect()
                } else if post.iter().any(|word| word == "--")
                    || crate::branchgit::ONLY_READ.contains(&post[0].as_str())
                {
                    continue;
                } else {
                    vec![vec![format!("{head} {FLAGS_READ}")]]
                }
            }
        };
        let rest: usize = chars[..*start]
            .iter()
            .chain(&chars[*end..])
            .map(|c| c.len_utf8())
            .sum();
        let room = guardcaps::MAX_COMMAND_BYTES.saturating_sub(rest);
        for calls in groups {
            let mut run: Vec<String> = Vec::new();
            let mut run_len = 0;
            for call in calls {
                if call.len() + 3 > room {
                    return None;
                }
                if run_len + call.len() + 3 > room {
                    out.push(with_edits(&chars, vec![(*start, *end, run.join(" ; "))]));
                    run.clear();
                    run_len = 0;
                }
                run_len += call.len() + 3;
                run.push(call);
            }
            if !run.is_empty() {
                out.push(with_edits(&chars, vec![(*start, *end, run.join(" ; "))]));
            }
        }
    }
    Some(out)
}

/// Where `xargs` puts the words of its input.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Placed {
    /// In place of this text (`-I x`, `-Ix`, `-J x`, `-i`, `--replace`).
    Into(String),
    /// After the command's own words.
    Appended,
}

/// Whether a GNU `xargs` long option takes a value: always (`=v` or the next word), only as
/// `=v`, or never.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Takes {
    Word,
    Attached,
    Nothing,
}

/// GNU `xargs`'s long options, which it also takes by any prefix no other one shares.
const XARGS_LONG: &[(&str, Takes)] = &[
    ("arg-file", Takes::Word),
    ("delimiter", Takes::Word),
    ("eof", Takes::Attached),
    ("exit", Takes::Nothing),
    ("help", Takes::Nothing),
    ("interactive", Takes::Nothing),
    ("max-args", Takes::Word),
    ("max-chars", Takes::Word),
    ("max-lines", Takes::Attached),
    ("max-procs", Takes::Word),
    ("no-run-if-empty", Takes::Nothing),
    ("null", Takes::Nothing),
    ("open-tty", Takes::Nothing),
    ("process-slot-var", Takes::Word),
    ("replace", Takes::Attached),
    ("show-limits", Takes::Nothing),
    ("verbose", Takes::Nothing),
    ("version", Takes::Nothing),
];

/// How the `xargs` at `words[at]` places its input, and where the command it runs starts: past
/// its options, as BSD and GNU `xargs` read them. `None` where an option is one neither knows,
/// or a long one is a prefix of more than one.
fn xargs_command(words: &[String], at: usize) -> Option<(Placed, usize)> {
    let mut placed = Placed::Appended;
    let mut k = at + 1;
    while let Some(word) = words.get(k) {
        if word == "--" {
            k += 1;
            break;
        }
        if !word.starts_with('-') || word == "-" {
            break;
        }
        k += 1;
        if let Some(long) = word.strip_prefix("--") {
            let (name, value) = match long.split_once('=') {
                Some((name, value)) => (name, Some(value)),
                None => (long, None),
            };
            let exact = XARGS_LONG.iter().find(|(full, _)| *full == name);
            let mut prefixed = XARGS_LONG.iter().filter(|(full, _)| full.starts_with(name));
            let (full, takes) = match (exact, prefixed.next(), prefixed.next()) {
                (Some(found), _, _) | (None, Some(found), None) => *found,
                _ => return None,
            };
            match (full, value) {
                ("replace", value) => placed = Placed::Into(value.unwrap_or("{}").to_owned()),
                (_, None) if takes == Takes::Word => k += 1,
                _ => {}
            }
            continue;
        }
        let flags: Vec<char> = word.chars().skip(1).collect();
        for (f, &flag) in flags.iter().enumerate() {
            let attached: String = flags[f + 1..].iter().collect();
            match flag {
                'I' | 'J' => {
                    let mark = if attached.is_empty() {
                        k += 1;
                        words.get(k - 1)?.clone()
                    } else {
                        attached
                    };
                    placed = Placed::Into(mark);
                    break;
                }
                'i' => {
                    let mark = if attached.is_empty() {
                        "{}".to_owned()
                    } else {
                        attached
                    };
                    placed = Placed::Into(mark);
                    break;
                }
                'E' | 'L' | 'n' | 'P' | 'R' | 'S' | 's' | 'd' | 'a' => {
                    if attached.is_empty() {
                        k += 1;
                    }
                    break;
                }
                'e' | 'l' => break,
                '0' | 'o' | 'p' | 'r' | 't' | 'x' => {}
                _ => return None,
            }
        }
    }
    let placed = match placed {
        Placed::Into(mark) if mark.is_empty() => Placed::Appended,
        placed => placed,
    };
    Some((placed, k))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn expanded(cmd: &str) -> String {
        match with_braces_expanded(cmd) {
            Expanded::Same => cmd.to_owned(),
            Expanded::To(text) => text,
            Expanded::Unreadable => "<unreadable>".to_owned(),
        }
    }

    #[test]
    fn a_brace_is_written_out_as_the_words_the_shell_makes_of_it() {
        for (cmd, want) in [
            ("git pu{s..s}h origin main", "git push origin main"),
            ("git {push,origin,main}", "git push origin main"),
            ("git add f{,.bak}", "git add f f.bak"),
            ("git {a,b}{c,d}", "git ac ad bc bd"),
            ("git {a,{b,c}}x", "git ax bx cx"),
            ("git {1..3}", "git 1 2 3"),
            ("git {3..1}", "git 3 2 1"),
            ("git {c..a}", "git c b a"),
            ("g{i..i}t push", "git push"),
            ("{git,x} push", "git x push"),
            ("echo {a,b}; git pu{s..s}h", "echo a b; git push"),
            ("ss{h..h} git@git{h..h}ub.com", "ssh git@github.com"),
            ("git {pus,x}\"h\"", "git pus\"h\" x\"h\""),
            ("git 'p'{u,x}sh", "git 'p'ush 'p'xsh"),
            ("git {push,$(:)}", "git push $(:)"),
            ("git 2>&1 pu{s..s}h", "git 2>&1 push"),
            ("bash -c 'git pu{s..s}h'", "bash -c 'git push'"),
            ("echo $(git pu{s..s}h)", "echo $(git push)"),
            ("cp f{,.bak}", "cp f f.bak"),
        ] {
            assert_eq!(expanded(cmd), want, "{cmd}");
        }
    }

    #[test]
    fn a_brace_the_shell_does_not_expand_is_left_as_it_stands() {
        for cmd in [
            "git log --format=%H{x}",
            "find . -exec rm {} +",
            "echo ${a,b} ${x:-{a,b}}",
            "echo \\{a,b}",
            "echo '{a,b'}",
            "f() { git status; }",
            "awk '{print $1}' f",
            "echo {a..}",
            "echo {a..bc}",
            "echo # {a,b}",
            "echo {",
            "grep -E \"^[a-z\\\"].{1,3}$\" f",
            "grep -E \"x.{1,3}$y.{1,3}\" f",
            "python3 - <<'E'\nx = {\"|\",\"&&\"}\ny = json.loads('{\"a\":[{\"b\",\"c\"}]}')\nE\n",
            "mkdir d{01..10}",
            "echo {1..7..3}",
        ] {
            assert_eq!(expanded(cmd), cmd, "{cmd}");
        }
    }

    #[test]
    fn a_brace_the_shells_read_differently_in_a_git_or_ssh_command_is_unreadable() {
        for cmd in [
            "git pu{\"s\"..s}h",
            "git pu{\\s..s}h",
            "git pu{$a..$a}h",
            "git -c a.b={a..c..2} pu{s..s}h",
            "git -c a.b={+1..2} push",
            "git {01..03}",
            "ssh -p {22..90000} host",
            "git {\u{1}..\u{10ffff}}",
        ] {
            assert_eq!(with_braces_expanded(cmd), Expanded::Unreadable, "{cmd}");
        }
        let wide = format!("echo {}", "{a,b}".repeat(11));
        assert_eq!(with_braces_expanded(&wide), Expanded::Unreadable);
        assert!(readings("git pu{\"s\"..s}h").is_none());
    }

    #[test]
    fn a_hostile_word_of_braces_is_read_in_linear_time() {
        let started = std::time::Instant::now();
        for (cmd, unreadable) in [
            (format!("echo {}", "{".repeat(200_000)), false),
            (format!("echo {}", "{x}".repeat(70_000)), false),
            (
                format!("echo {}{}", "{{".repeat(50_000), "}".repeat(50_000)),
                false,
            ),
            (format!("echo {}", "{a..a}".repeat(30_000)), false),
            (
                format!("echo {}{}", "{a,".repeat(100), "}".repeat(100)),
                true,
            ),
            (format!("echo {}", "x{a,b}".repeat(40_000)), true),
            (format!("echo {}", "'{a,b} '".repeat(30_000)), false),
            (format!("git {}", "pu{s..s}h ".repeat(12_000)), false),
        ] {
            let read = with_braces_expanded(&cmd);
            assert_eq!(read == Expanded::Unreadable, unreadable, "{}", &cmd[..40]);
        }
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
    }

    #[test]
    fn a_word_xargs_places_is_written_as_each_word_an_arm_reads() {
        let filled =
            with_xargs_words_filled("echo hsup | rev | xargs -I% git % origin main").expect("read");
        let all = filled.join("\n");
        assert!(all.contains("xargs -I% git add origin main ; "), "{all}");
        assert!(all.contains("; git push origin main ;"), "{all}");
        assert!(all.contains("; git send-pack origin main ;"), "{all}");
        let appended = with_xargs_words_filled("echo push | xargs git").expect("read");
        assert!(appended.join("\n").contains("xargs git add ; git"));
        let flag = format!("--no-{}", "verify");
        for (cmd, want) in [
            (
                "echo x | xargs --replace git -C . {}",
                "git -C . commit".to_owned(),
            ),
            ("echo x | xargs --repl git {} x", "git commit x".to_owned()),
            (
                "echo x | xargs -I% env git % x",
                "env git push x".to_owned(),
            ),
            (
                "echo x | xargs -I% nice git % x",
                "nice git push x".to_owned(),
            ),
            (
                "echo x | xargs -I% sh -c 'git % x'",
                "sh -c 'git push x'".to_owned(),
            ),
            (
                "echo x | xargs -I% sh -c 'if :; then % x; fi'",
                "then push x".to_owned(),
            ),
            ("echo x | xargs -I% % push", "git push".to_owned()),
            (
                "echo x | xargs -I% ssh git@%",
                "ssh git@github.com".to_owned(),
            ),
            (
                "echo x | xargs --max-a 1 git",
                "xargs --max-a 1 git add ; git am ;".to_owned(),
            ),
            (
                "echo x | xargs --process-slot-var X git",
                "X git add ; git am ;".to_owned(),
            ),
            ("echo x | xargs git tag -m x", format!("tag -m x {flag}")),
        ] {
            let all = with_xargs_words_filled(cmd).expect("read").join("\n");
            assert!(all.contains(&want), "{cmd}: {all}");
        }
        // A verb from one filled command and a flag from another are never in one text.
        let texts = with_xargs_words_filled("echo x | xargs git").expect("read");
        assert!(texts.iter().any(|text| text.contains(&flag)), "{texts:?}");
        for text in &texts {
            assert!(
                !(text.contains("git commit ;") && text.contains(&flag)),
                "{text}"
            );
        }
        let scripted = readings("sh -c 'echo push | xargs git'").expect("read");
        assert!(
            scripted
                .iter()
                .any(|text| text.contains("xargs git add ;") && text.contains("; git push ;")),
            "{scripted:?}"
        );
    }

    #[test]
    fn a_command_whose_words_xargs_does_not_place_is_left_alone() {
        for cmd in [
            "git ls-files | xargs git log -1 --",
            "seq 3 | xargs echo",
            "seq 1 3 | xargs -I{} echo {}",
            "ls | xargs -I% grep -n x %",
            "git ls-files | xargs -I{} git log -1 -- {}",
            "git rev-list HEAD | xargs -I{} git show {} --stat",
            "git rev-list HEAD | xargs git log -1",
            "ls | xargs -I{} sh -c 'echo \"== {}\"; cat {}'",
            "grep xargs -A3 f",
            "echo xargs",
        ] {
            let filled = with_xargs_words_filled(cmd).expect("read");
            assert!(filled.is_empty(), "{cmd}: {filled:?}");
        }
    }

    #[test]
    fn only_a_brace_with_a_comma_or_a_range_at_its_depth_may_expand() {
        for text in [
            "a{b,c}",
            "{1..3}",
            "x{a,{b,c}}",
            "{a,b",
            "${x:-y} {p,q}",
            "{{a,b}}",
            "pu{s.''.s}h",
            "pu{s.\"\".s}h",
            "pu{s.\\.s}h",
        ] {
            let open_only = text == "{a,b";
            assert_eq!(may_expand_a_brace(text), !open_only, "{text}");
        }
        for text in [
            "${x:-y}",
            "{}",
            "f() { :; }",
            "a{b}c",
            "{a}, {b}",
            "a.b {c} d..e",
        ] {
            assert!(!may_expand_a_brace(text), "{text}");
        }
    }
}
