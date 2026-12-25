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
//!   it and left as data where only another language does ([`heredoc::heredoc_layout`]); so is
//!   a script a `find` runs. A brace the shells read differently anywhere on the line (a quoted,
//!   escaped or `$` end, a `$…` or a backquote among a brace's dots, which zsh writes out
//!   before it reads the brace, a step, a `+` sign) or one past [`MOST_WORDS`] words makes the
//!   line one the gate cannot read;
//! * [`with_xargs_words_filled`]: a command `xargs` places its input into (`-I`, `-J`, `-i`,
//!   `--replace`) or appends it to, written once for each word an arm reads by name (every
//!   subcommand git runs as its own, a program, a forge's host) and with the flags that write,
//!   where it places a whole word. One that places part of a word, or a whole script, in git,
//!   ssh, a forge's CLI or a shell, or that a shell may run as a program it cannot see, makes
//!   the line one the gate cannot read. Each is read again in each script a shell is handed.
//!
//! No text made here is longer than [`guardcaps::MAX_COMMAND_BYTES`], and all of them together
//! hold no more than [`DERIVED_BYTES`]: past either the line is one the gate cannot read. Each
//! is asked only where it differs from the line, so an ordinary line costs one scan.

use crate::guardcaps;
use crate::heredoc;
use crate::shellseg;
use crate::shellwrap;

/// The most words one word's braces may make before the line is read as unreadable.
pub const MOST_WORDS: usize = 1024;

/// The programs whose words the arms read by name: a word `xargs` places in one of them is
/// written out.
const NAMES_READ: &[&str] = &[
    "git", "ssh", "scp", "sftp", "gh", "glab", "purlis", "charter", "sh", "bash", "zsh", "dash",
    "ksh", "fish", "eval", "env", "xargs",
];

/// Programs [`shellwrap`] does not peel that may run, as a command or a script, a word they are
/// handed: a word `xargs` places in one, or appends to one, is one the gate cannot write out.
/// The forge CLIs and `purlis` (a `secret exec`, an alias, an extension) are read apart.
#[rustfmt::skip]
const RUNS_WHAT_IT_IS_HANDED: &[&str] = &[
    "su", "runuser", "chroot", "nsenter", "unshare", "strace", "ltrace", "dtruss", "firejail",
    "bwrap", "sandbox-exec", "docker", "podman", "kubectl", "tmux", "screen", "expect", "python",
    "python3", "perl", "ruby", "node", "php", "osascript", "awk", "gawk", "nawk", "cross-env",
    "dotenv", "env-cmd", "concurrently", "npm-run-all", "run-s", "run-p",
];

/// Programs that run the package their first word names, the words after it its own: `npx
/// vitest run` runs `vitest`. `pipx` names it after its `run`.
const PACKAGE_RUNNERS: &[&str] = &["npx", "bunx", "pnpx", "uvx", "pipx"];

/// The command a package runner `program` given `args` runs, from the package's name: `None`
/// where it names none plainly (an option first, a word the shell fills, a placed word), so
/// that what it is handed may be the package.
fn package_command<'a>(program: &str, args: &'a [String]) -> Option<&'a [String]> {
    let from = usize::from(program == "pipx");
    if program == "pipx" && args.first().is_none_or(|word| word != "run") {
        return None;
    }
    let package = args.get(from)?;
    let plain = !package.is_empty()
        && !package.starts_with('-')
        && !package.contains(PLACED)
        && !package.contains(['$', '`', '"', '\'', '\\', '*', '?', '[', '{']);
    plain.then(|| &args[from..])
}

/// What [`with_braces_expanded`] makes of a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expanded {
    /// No brace in it expands.
    Same,
    /// The line with its brace expansions written out as their words.
    To(String),
    /// A brace in it makes more than [`MOST_WORDS`] words, is one the shells read differently, or
    /// the line would grow past [`guardcaps::MAX_COMMAND_BYTES`].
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

/// The most bytes all the texts [`readings`] makes of one line may hold together: twice the
/// largest command the gate reads. A line whose texts would hold more is one the gate cannot
/// read, so a line of many `xargs` costs no more than this however many it has.
pub const DERIVED_BYTES: usize = 2 * guardcaps::MAX_COMMAND_BYTES;

/// [`readings`], its lexer's unread parts told to the caller.
fn readings_of(cmd: &str) -> Option<Vec<String>> {
    let mut room = DERIVED_BYTES;
    let expanded = match with_braces_expanded(cmd) {
        Expanded::Same => None,
        Expanded::To(text) => Some(text),
        Expanded::Unreadable => return None,
    };
    if let Some(text) = &expanded {
        room = room.checked_sub(text.len())?;
    }
    let mut out = Vec::new();
    for text in std::iter::once(cmd).chain(expanded.as_deref()) {
        out.extend(xargs_filled(text, &mut room)?);
        if text.contains("xargs") {
            for script in handed_scripts(text, 0)? {
                out.extend(xargs_filled(&script, &mut room)?);
            }
        }
    }
    out.extend(expanded);
    Some(out)
}

/// Whether a `{` of `cmd` that may open a brace stands outside a heredoc's body no shell runs
/// ([`data_lines`]): a line whose only braces are data, as a commit message's, is read as
/// written, and no reader lexes it again for nothing (#10221's cold reads). A `{` right after a
/// `$` opens a parameter (`${x:-y}`), which neither shell expands as a brace; one nested in it
/// still counts.
fn a_brace_stands_outside_data(cmd: &str) -> bool {
    let mut after_dollar = false;
    let mut may_open = false;
    for c in cmd.chars() {
        if c == '{' && !after_dollar {
            may_open = true;
            break;
        }
        after_dollar = c == '$';
    }
    if !may_open {
        return false;
    }
    if !cmd.contains("<<") {
        return true;
    }
    let lines: Vec<&str> = cmd.split('\n').collect();
    let data = data_lines(cmd, lines.len());
    lines
        .iter()
        .zip(&data)
        .any(|(line, &data)| !data && line.contains('{'))
}

/// How many scripts deep, a script handed to a shell in one, a brace is still read.
const MOST_LEVELS: usize = 4;

/// **`cmd` with each word that holds a brace written out as the shell's words** (the module's
/// doc).
pub fn with_braces_expanded(cmd: &str) -> Expanded {
    if !a_brace_stands_outside_data(cmd) {
        return Expanded::Same;
    }
    match expanded_text(cmd, 0) {
        Err(Stop) => Expanded::Unreadable,
        Ok(None) => Expanded::Same,
        Ok(Some(text)) if text.len() > guardcaps::MAX_COMMAND_BYTES => Expanded::Unreadable,
        Ok(Some(text)) => Expanded::To(text),
    }
}

/// The line cannot be read whole: a brace in it is too large or one the shells read differently,
/// or a word `xargs` places is one the gate cannot write out.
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
        for (k, source) in reading.own_source.iter().enumerate() {
            let Some(Some((start, end))) = reading.own_span.get(k).copied() else {
                continue;
            };
            if !source.contains('{') || data.get(line_of(&newlines, start)) == Some(&true) {
                continue;
            }
            let word = word_of(source);
            // A brace the shells read differently is refused wherever it stands: a word is
            // the program's, a verb or a host according to what it expands to.
            let made = expand_word(&word, &mut budget, 0).map_err(|_| Stop)?;
            if made.len() != 1 || made[0] != word {
                let spelled: Vec<String> = made
                    .iter()
                    .map(|made| made.iter().map(|&(c, _)| c).collect())
                    .collect();
                edits.push((start, end, spelled.join(" ")));
            }
        }
        for script in scripts_of(&reading.own) {
            if !script.contains('{') {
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
    let (mut dot, mut expansion) = (false, false);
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
            (c, _) => {
                dot |= c == '.';
                expansion |= matches!(c, '$' | '`');
                j += 1;
            }
        }
    }
    if commas.is_empty() {
        let inner = &word[open + 1..close];
        // zsh writes out a `$…` or a backquote before it reads the brace around it, so dots it
        // stands among may make a range there (`pu{s.$e.s}h` runs `push`) that bash never reads.
        // Only those at the brace's own depth: a brace nested in it is no range for either.
        if dot && expansion && !nested {
            return Err(Brace::Doubtful);
        }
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
/// none, and zsh reverses a negative one), a `+` sign (zsh's alone), or past [`MOST_WORDS`]
/// words. A zero-padded end is written as zsh pads it: bash 3.2 pads none, and the two differ
/// only in a number's leading zeros, which no arm reads by name.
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
            .any(|p| p.contains('$') || p.starts_with('+'))
    {
        return Err(Brace::Doubtful);
    }
    let width = if padded(from) || padded(to) {
        if from.starts_with('-') || to.starts_with('-') {
            return Err(Brace::Doubtful);
        }
        from.len().max(to.len())
    } else {
        0
    };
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
            format!("{n:0width$}")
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

/// The scripts a segment of `own` words hands a shell: its own ([`shellwrap::scripts_handed_on`])
/// and those of each command a `find` in it runs ([`shellwrap::commands_a_find_runs`]).
fn scripts_of(own: &[String]) -> Vec<String> {
    let (program, _, argv) = shellwrap::split_env(own);
    let mut scripts = shellwrap::scripts_handed_on(&program, &argv);
    for run in shellwrap::commands_a_find_runs(&program, &argv) {
        let (program, _, argv) = shellwrap::split_env(&run);
        scripts.extend(shellwrap::scripts_handed_on(&program, &argv));
    }
    scripts
}

/// Every script a shell is handed on `cmd`, and in those, `level` scripts deep; `None` past
/// [`MOST_LEVELS`].
fn handed_scripts(cmd: &str, level: usize) -> Option<Vec<String>> {
    let mut out = Vec::new();
    for reading in shellseg::segment_readings(cmd) {
        for script in scripts_of(&reading.own) {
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

/// The subcommands git runs as its own, an alias's name, and the programs and forge hosts the
/// arms read by name: what a word `xargs` places is written as ([`with_xargs_words_filled`]).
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

/// What the words an `xargs` places in its command are written as: nothing, [`FLAGS_READ`],
/// [`names_filled`], or each, the last two in texts of their own, so that no text spells a verb
/// from one filled command and a flag from another as one command's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fill {
    Nothing,
    Flags,
    Names,
    Both,
}

impl Fill {
    /// What `self` and `other` write out between them.
    fn and(self, other: Fill) -> Fill {
        match (self, other) {
            (Fill::Nothing, other) => other,
            (fill, Fill::Nothing) => fill,
            (a, b) if a == b => a,
            _ => Fill::Both,
        }
    }

    /// The groups of words written out, each into texts of its own.
    fn groups(self) -> Vec<Vec<&'static str>> {
        let names = || names_filled().collect::<Vec<_>>();
        match self {
            Fill::Nothing => Vec::new(),
            Fill::Flags => vec![vec![FLAGS_READ]],
            Fill::Names => vec![names()],
            Fill::Both => vec![names(), vec![FLAGS_READ]],
        }
    }
}

/// Where an `xargs -I` places its input, in the words [`placed_into`] reads.
const PLACED: &str = "zzplacedbyxargs";

/// **What a word `xargs` places in the command `words` is written as**, [`PLACED`] standing
/// where it goes: only a whole word, or the program, is written out. Part of a word in a git, an
/// ssh, any word in a forge's CLI, `purlis` or a program that runs what it is handed
/// ([`RUNS_WHAT_IT_IS_HANDED`]), the whole script of a shell, a word a shell's script may run
/// as a program the gate cannot see, or one placed into another `xargs` or past
/// [`MOST_LEVELS`] scripts deep, is [`Stop`]. A git whose verb only reads whatever it is given
/// ([`crate::branchgit::ONLY_READ`]), a path past git's `--` and a word placed in another
/// program are written as nothing.
fn placed_into(words: &[String], level: usize) -> Result<Fill, Stop> {
    let holds = |word: &String| word.contains(PLACED);
    if !words.iter().any(holds) {
        return Ok(Fill::Nothing);
    }
    if level > MOST_LEVELS || runs_another_xargs(words) {
        return Err(Stop);
    }
    let run = shellwrap::split_env_chdir(words);
    if run.prog.contains(PLACED) {
        return if run.prog == PLACED {
            Ok(Fill::Names)
        } else {
            Err(Stop)
        };
    }
    // A wrapper on the way that reads its words again: a placed `--`, vault or option there
    // changes what runs (see [`appended_to`]).
    if shellwrap::more_words(&run) != shellwrap::MoreWords::ChangeNothing
        || (0..run.layers.len()).any(|k| {
            run.layer_program(k)
                .is_some_and(|p| crate::cliname::is_installed(&shellwrap::base_lower(p)))
        })
    {
        return Err(Stop);
    }
    let program = shellwrap::base_lower(&run.prog);
    if NAMES_READ.contains(&program.as_str()) && run.env.iter().any(holds) {
        return Err(Stop);
    }
    let args = run.argv.get(1..).unwrap_or(&[]);
    let whole = |fill: Fill| {
        if args
            .iter()
            .filter(|word| holds(word))
            .all(|word| word == PLACED)
        {
            Ok(fill)
        } else {
            Err(Stop)
        }
    };
    match program.as_str() {
        "git" => git_placed(&run.argv),
        "ssh" | "scp" | "sftp" => whole(Fill::Both),
        // A `secret exec` runs what it is handed, and a forge CLI's alias or extension may: no
        // one word written there stands for what a placed word makes of them.
        "gh" | "glab" | "purlis" | "charter" | "xargs" | "gxargs" => Err(Stop),
        other if RUNS_WHAT_IT_IS_HANDED.contains(&other) => Err(Stop),
        runner if PACKAGE_RUNNERS.contains(&runner) => match package_command(runner, args) {
            Some(command) => placed_into(command, level + 1),
            None => Err(Stop),
        },
        "find" => {
            let mut fill = Fill::Nothing;
            for command in shellwrap::commands_a_find_runs(&run.prog, &run.argv) {
                fill = fill.and(placed_into(&command, level + 1)?);
            }
            Ok(fill)
        }
        shell if SHELLS.contains(&shell) => {
            let scripts = shellwrap::scripts_handed_on(&run.prog, &run.argv);
            let mut fill = Fill::Nothing;
            for script in &scripts {
                if script == PLACED {
                    return Err(Stop);
                }
                if script.contains(PLACED) {
                    fill = fill.and(script_placed(script, level + 1)?);
                }
            }
            let positional = args
                .iter()
                .any(|word| holds(word) && !scripts.iter().any(|script| script == word));
            if positional && (scripts.is_empty() || shell == "eval") {
                return Err(Stop);
            }
            if positional {
                for script in &scripts {
                    runs_only_programs_it_names(script)?;
                }
            }
            Ok(fill)
        }
        _ => Ok(Fill::Nothing),
    }
}

/// Whether the command `words` runs an `xargs` past its wrappers, which reads a word placed in
/// it as its own options and command.
fn runs_another_xargs(words: &[String]) -> bool {
    words.iter().enumerate().any(|(k, word)| {
        matches!(shellwrap::base_lower(word).as_str(), "xargs" | "gxargs")
            && shellwrap::split_env(&words[..k]).0.is_empty()
    })
}

/// [`placed_into`] for a git, `argv` with the program: a global that wants a value and has none
/// is [`Stop`].
fn git_placed(argv: &[String]) -> Result<Fill, Stop> {
    if a_git_global_wants_a_value(argv) {
        return Err(Stop);
    }
    let holds = |word: &String| word.contains(PLACED);
    let (globals, post) = shellwrap::git_globals(argv);
    // A global's value: a configuration (`-c`, `--config-env`) may name anything git runs, and
    // is one the gate cannot write out; a place (`-C`, `--git-dir`) is read as written.
    for pair in globals.windows(2) {
        if holds(&pair[1]) && (holds(&pair[0]) || matches!(pair[0].as_str(), "-c" | "--config-env"))
        {
            return Err(Stop);
        }
    }
    if globals
        .iter()
        .any(|word| word.starts_with('-') && holds(word))
    {
        return Err(Stop);
    }
    let mut fill = Fill::Nothing;
    match post.first() {
        None => return Ok(fill),
        Some(sub) if sub == PLACED => return Ok(Fill::Both),
        Some(sub) if holds(sub) => return Err(Stop),
        Some(sub) if crate::branchgit::ONLY_READ.contains(&sub.as_str()) => return Ok(fill),
        Some(_) => {}
    }
    let ends = post
        .iter()
        .position(|word| word == "--")
        .unwrap_or(post.len());
    for word in post[1..ends].iter().filter(|word| holds(word)) {
        if word != PLACED {
            return Err(Stop);
        }
        fill = Fill::Both;
    }
    Ok(fill)
}

/// Whether the last of git's globals in `argv` (the program first) wants a value that does not
/// follow: what `xargs` appends is then that value and the words after it.
fn a_git_global_wants_a_value(argv: &[String]) -> bool {
    let words = argv.get(1..).unwrap_or(&[]);
    let mut i = 0;
    while i < words.len() && words[i].starts_with('-') {
        i += if shellwrap::GIT_VALUE_OPTS.contains(&words[i].as_str()) {
            2
        } else {
            1
        };
    }
    i > words.len()
}

/// [`placed_into`] for each command of a shell's `script`; one the lexer makes no command of
/// may run anything, and is [`Stop`].
fn script_placed(script: &str, level: usize) -> Result<Fill, Stop> {
    let readings = shellseg::segment_readings(script);
    if readings.is_empty() {
        return Err(Stop);
    }
    let mut fill = Fill::Nothing;
    for reading in &readings {
        fill = fill.and(placed_into(&reading.own, level)?);
    }
    Ok(fill)
}

/// [`Stop`] where a command of `script` runs a program the arms read, or one a word names that
/// the gate cannot see (`"$1"`): a word `xargs` hands such a script as an argument may then be
/// what it runs.
fn runs_only_programs_it_names(script: &str) -> Result<(), Stop> {
    let readings = shellseg::segment_readings(script);
    if readings.is_empty() {
        return Err(Stop);
    }
    for reading in &readings {
        let run = shellwrap::split_env_chdir(&reading.own);
        let program = shellwrap::base_lower(&run.prog);
        if run.prog.contains(['$', '`'])
            || NAMES_READ.contains(&program.as_str())
            || RUNS_WHAT_IT_IS_HANDED.contains(&program.as_str())
            || PACKAGE_RUNNERS.contains(&program.as_str())
        {
            return Err(Stop);
        }
    }
    Ok(())
}

/// What the words an `xargs` appends to the command `words` are written as: each subcommand and
/// flag of a git that names no verb, the flags of one that names a verb that may write, the
/// subcommand of a forge CLI or `purlis` that names none. Appended where no program is named
/// yet, to an ssh, to `eval`, to another `xargs`, to a forge CLI or `purlis` behind any word, to
/// a program that runs what it is handed ([`RUNS_WHAT_IT_IS_HANDED`]), as a shell's script, or
/// as the arguments of a script that may run them, is [`Stop`].
fn appended_to(words: &[String]) -> Result<Fill, Stop> {
    if words.is_empty() {
        return Ok(Fill::Nothing);
    }
    if runs_another_xargs(words) {
        return Err(Stop);
    }
    // Words appended where the program or a wrapper's option is still to come are the program
    // and every word it is given: no one word written there stands for them.
    let (run, open) = shellwrap::split_env_chdir_open(words);
    if run.prog.is_empty() || open.is_some() {
        return Err(Stop);
    }
    // A wrapper on the way that reads the words after it again (a `secret exec` whose command
    // was placed without a `--`, one that names no command yet, `watch`, `parallel`) runs what
    // the appended words make of it, not the program read here.
    if shellwrap::more_words(&run) != shellwrap::MoreWords::ChangeNothing {
        return Err(Stop);
    }
    let program = shellwrap::base_lower(&run.prog);
    let args = run.argv.get(1..).unwrap_or(&[]);
    match program.as_str() {
        "git" => {
            if a_git_global_wants_a_value(&run.argv) {
                return Err(Stop);
            }
            let (_, post) = shellwrap::git_globals(&run.argv);
            Ok(match post.first() {
                None => Fill::Both,
                Some(sub)
                    if post.iter().any(|word| word == "--")
                        || crate::branchgit::ONLY_READ.contains(&sub.as_str()) =>
                {
                    Fill::Nothing
                }
                Some(_) => Fill::Flags,
            })
        }
        // Appended to a forge CLI or `purlis` that names nothing yet, the words are its
        // subcommand; behind any word, they may be what a `secret exec`, an alias or an
        // extension runs.
        "gh" | "glab" | "purlis" | "charter" if args.is_empty() => Ok(Fill::Names),
        "gh" | "glab" | "purlis" | "charter" => Err(Stop),
        "ssh" | "scp" | "sftp" | "eval" | "xargs" | "gxargs" => Err(Stop),
        other if RUNS_WHAT_IT_IS_HANDED.contains(&other) => Err(Stop),
        runner if PACKAGE_RUNNERS.contains(&runner) => match package_command(runner, args) {
            Some(command) => appended_to(command),
            None => Err(Stop),
        },
        shell if SHELLS.contains(&shell) => {
            let scripts = shellwrap::scripts_handed_on(&run.prog, &run.argv);
            let takes_one = args
                .iter()
                .any(|word| word.starts_with('-') && !word.starts_with("--") && word.contains('c'));
            if takes_one && scripts.is_empty() {
                return Err(Stop);
            }
            for script in &scripts {
                runs_only_programs_it_names(script)?;
            }
            Ok(Fill::Nothing)
        }
        "find" if !shellwrap::commands_a_find_runs(&run.prog, &run.argv).is_empty() => Err(Stop),
        _ => Ok(Fill::Nothing),
    }
}

/// **`cmd` with each command `xargs` fills in from its input written out as the words the arms
/// read by name** (the module's doc): each text is the line with one such command's words, from
/// the first after `xargs`'s options to the segment's last, replaced by a run of them joined by
/// `;`, as many texts as [`guardcaps::MAX_COMMAND_BYTES`] asks. `None` where an option of an
/// `xargs` is one it does not know, a placed word is one the gate cannot write out
/// ([`placed_into`], [`appended_to`]), a single filled command would not fit, or the texts would
/// hold more than [`DERIVED_BYTES`]. An `xargs` in a heredoc's body no shell runs is data.
pub fn with_xargs_words_filled(cmd: &str) -> Option<Vec<String>> {
    let mut room = DERIVED_BYTES;
    xargs_filled(cmd, &mut room)
}

/// [`with_xargs_words_filled`], its texts spending `room`.
fn xargs_filled(cmd: &str, room: &mut usize) -> Option<Vec<String>> {
    if !cmd.contains("xargs") {
        return Some(Vec::new());
    }
    let text = shellseg::unbacktick(cmd);
    let chars: Vec<char> = text.chars().collect();
    let newlines: Vec<usize> = (0..chars.len()).filter(|&k| chars[k] == '\n').collect();
    let data = data_lines(cmd, newlines.len() + 1);
    // Where each character starts in bytes, so what a text keeps of the line is counted in one
    // step however many `xargs` it has.
    let mut bytes_before = Vec::with_capacity(chars.len() + 1);
    let mut total = 0usize;
    for c in &chars {
        bytes_before.push(total);
        total += c.len_utf8();
    }
    bytes_before.push(total);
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
        if let Some(Some((start, _))) = reading.own_span.get(at)
            && data.get(line_of(&newlines, *start)) == Some(&true)
        {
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
                let words: Vec<String> = own[from..]
                    .iter()
                    .map(|word| word.replace(mark.as_str(), PLACED))
                    .collect();
                placed_into(&words, 0)
                    .ok()?
                    .groups()
                    .iter()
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
                let head = sources.join(" ");
                appended_to(&own[from..])
                    .ok()?
                    .groups()
                    .iter()
                    .map(|group| {
                        if group.len() == 1 && group[0] == FLAGS_READ {
                            vec![format!("{head} {FLAGS_READ}")]
                        } else {
                            group
                                .iter()
                                .map(|filled| format!("{head} {filled}"))
                                .collect()
                        }
                    })
                    .collect()
            }
        };
        let rest = total - (bytes_before[*end] - bytes_before[*start]);
        let max = guardcaps::MAX_COMMAND_BYTES.saturating_sub(rest);
        for calls in groups {
            let mut run: Vec<String> = Vec::new();
            let mut run_len = 0;
            for call in calls {
                if call.len() + 3 > max {
                    return None;
                }
                if run_len + call.len() + 3 > max {
                    *room = room.checked_sub(rest + run_len)?;
                    out.push(with_edits(&chars, vec![(*start, *end, run.join(" ; "))]));
                    run.clear();
                    run_len = 0;
                }
                run_len += call.len() + 3;
                run.push(call);
            }
            if !run.is_empty() {
                *room = room.checked_sub(rest + run_len)?;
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
            ("cp $f{,.bak}", "cp $f $f.bak"),
            ("git {commit,-m'{'}", "git commit -m'{'"),
            ("env {A='}',git,push}", "env A='}' git push"),
            ("mkdir d{01..03}", "mkdir d01 d02 d03"),
            ("echo {8..10}", "echo 8 9 10"),
            (
                "find . -exec sh -c 'git pu{s..s}h' \\;",
                "find . -exec sh -c 'git push' \\;",
            ),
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
            "echo {$x}",
            "grep -E \"^[a-z\\\"].{1,3}$\" f",
            "grep -E \"x.{1,3}$y.{1,3}\" f",
            "python3 - <<'E'\nx = {\"|\",\"&&\"}\ny = json.loads('{\"a\":[{\"b\",\"c\"}]}')\nE\n",
            "git commit -m \"$(cat <<'EOF'\nSee ${x:-y}, g{\"i\"..i}t and {a..c..2}.\nEOF\n)\"",
        ] {
            assert_eq!(expanded(cmd), cmd, "{cmd}");
        }
    }

    #[test]
    fn a_brace_the_shells_read_differently_anywhere_is_unreadable() {
        for cmd in [
            "git pu{\"s\"..s}h",
            "git pu{\\s..s}h",
            "git pu{$a..$a}h",
            "git pu{s.$e.s}h",
            "git pu{s.${e}.s}h",
            "git pu{s.$(:).s}h",
            "git pu{s.`:`.s}h",
            "g{\"i\"..i}t push",
            "ss{\"h\"..h} git@github.com",
            "git -c a.b={a..c..2} pu{s..s}h",
            "git -c a.b={+1..2} push",
            "echo {1..7..3}",
            "echo {a..c..2}",
            "echo {-01..3}",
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
    fn a_brace_only_in_a_heredocs_data_is_not_lexed() {
        assert!(!a_brace_stands_outside_data(
            "git commit -m \"$(cat <<'EOF'\n${x:-y} {a,b}\nEOF\n)\""
        ));
        assert!(!a_brace_stands_outside_data("echo x"));
        assert!(!a_brace_stands_outside_data("echo ${x:-y} ${#a}"));
        assert!(a_brace_stands_outside_data("echo ${x:-{a,b}}"));
        assert!(a_brace_stands_outside_data("echo {a,b}"));
        assert!(a_brace_stands_outside_data("bash <<'E'\ngit pu{s..s}h\nE"));
        assert!(a_brace_stands_outside_data("cat <<'E' {a,b}\nx\nE"));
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
            (
                format!("echo {}.${}", "{".repeat(50_000), "}".repeat(50_000)),
                true,
            ),
        ] {
            let read = with_braces_expanded(&cmd);
            assert_eq!(read == Expanded::Unreadable, unreadable, "{}", &cmd[..40]);
        }
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
    }

    #[test]
    fn many_xargs_on_one_line_are_held_to_one_budget() {
        let started = std::time::Instant::now();
        let many = "echo x|xargs -I% git %;".repeat(5_000);
        assert!(readings(&many).is_none());
        let few = "echo x|xargs -I% git %;".repeat(3);
        let texts = readings(&few).expect("read");
        assert!(texts.iter().map(String::len).sum::<usize>() <= DERIVED_BYTES);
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
                "echo x | xargs -I% ssh % uptime",
                "ssh github.com uptime".to_owned(),
            ),
            (
                "echo push | xargs -I% env -- git % origin main",
                "env -- git push origin main".to_owned(),
            ),
            (
                "echo push | xargs -I% git --namespace -- % origin main",
                "git --namespace -- push origin main".to_owned(),
            ),
            (
                "echo x | xargs -I% git push origin %",
                format!("git push origin {flag}"),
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
    fn a_word_xargs_places_the_gate_cannot_write_out_makes_the_line_unreadable() {
        for cmd in [
            "echo us | xargs -I% git p%h origin main",
            "echo hub | xargs -I% ssh git@git%.com",
            "echo x | xargs -I% gh pr view %x",
            "echo a.b=c push origin main | xargs git -c",
            "echo 'git push origin main' | xargs -I% sh -c %",
            "echo push | xargs -I% sh -c 'git \"$1\"' _ %",
            "echo push | xargs sh -c 'git \"$@\"' _",
            "echo push | xargs sh -c",
            "echo host | xargs ssh",
            "echo 'git push' | xargs eval",
            "echo x | xargs -I% xargs git %",
            "echo x | xargs -I% env GIT_DIR=% git status",
            "echo git push | xargs env",
            "echo 10 git push | xargs nice -n",
            "echo x | xargs -I% git -c % push",
            "echo '-- gh pr merge 5' | xargs purlis secret exec devops ls",
            "echo 'gh pr merge 5' | xargs purlis secret exec devops --",
            "echo 'gh pr merge 5' | xargs charter secret exec devops echo hi",
            "echo x | xargs -I% purlis secret exec devops -- git %",
            "echo merge | xargs gh pr",
            "echo 5 | xargs -I% gh pr merge %",
            "echo 'git push' | xargs docker exec c",
            "echo 'exec c git push' | xargs docker",
            "echo 'git push' | xargs su -c",
            "echo x | xargs -I% python3 -c %",
            "echo 'gh pr merge 5' | xargs npx",
            "echo x | xargs npx -y",
            "echo 'git push' | xargs npx cross-env A=1",
            "echo x | xargs -I% npx % run",
            "echo 'git push' | xargs pipx run",
            "echo push | xargs sh -c 'docker exec c git \"$@\"' _",
        ] {
            assert!(with_xargs_words_filled(cmd).is_none(), "{cmd}");
            assert!(readings(cmd).is_none(), "{cmd}");
        }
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
            "git rev-list HEAD | xargs -I{} git show {}:a.txt",
            "git rev-list HEAD | xargs git log -1",
            "ls | xargs -I{} sh -c 'echo \"== {}\"; cat {}'",
            "ls | xargs -I{} sh -c 'wc -l {}'",
            "ls | xargs -0 sh -c 'wc -l \"$@\"' _",
            "ls | xargs -I% git add -- %/x",
            "ls | xargs -I% git -C % push",
            "git diff --name-only | xargs npx prettier --check",
            "ls | xargs -I% npx vitest run %",
            "cat <<'E'\nls | xargs -I% git p%h\nE",
            "grep xargs -A3 f",
            "echo xargs",
        ] {
            let filled = with_xargs_words_filled(cmd).expect("read");
            assert!(filled.is_empty(), "{cmd}: {filled:?}");
        }
    }
}
