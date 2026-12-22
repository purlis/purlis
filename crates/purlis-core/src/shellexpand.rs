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
//! * [`with_braces_expanded`]: every brace expansion the shell makes (`{a,b}`, `{x..y}`,
//!   `{1..9..2}`, nested), in place, at every quoting level: a brace inside quotes is expanded
//!   too, as a script handed to a shell (`sh -c '…'`, a heredoc's body) would expand it, and that
//!   never changes how the line around it lexes, since an expansion only repeats the text of a
//!   word between its own blanks and quotes. A brace past [`MOST_WORDS`] words is
//!   [`Expanded::TooLarge`], which the gate refuses as a line it cannot read;
//! * [`with_xargs_verbs_filled`]: a git whose subcommand `xargs` places from its input (`-I`,
//!   `-J`, `-i`, `--replace`, or appended where git has none on the line), written as each verb
//!   in [`VERBS_READ`] in its place.
//!
//! Each is asked only where it differs from the line, so an ordinary line costs one scan.

use crate::shellseg;
use crate::shellwrap;

/// The most words one word's braces may make before the line is read as too large to expand.
pub const MOST_WORDS: usize = 1024;

/// The verbs a git subcommand `xargs` fills in is read as: every subcommand an arm that asks of a
/// subcommand refuses somewhere, so a filled-in verb is refused wherever one of them would be.
pub const VERBS_READ: &[&str] = &[
    "push",
    "pull",
    "fetch",
    "clone",
    "add",
    "commit",
    "checkout",
    "switch",
    "restore",
    "reset",
    "merge",
    "rebase",
    "cherry-pick",
    "revert",
    "am",
    "apply",
    "branch",
    "tag",
    "stash",
    "rm",
    "mv",
    "clean",
    "worktree",
    "update-ref",
    "symbolic-ref",
    "config",
    "gc",
    "init",
    "notes",
    "submodule",
    "remote",
];

/// What [`with_braces_expanded`] makes of a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expanded {
    /// No brace in it expands.
    Same,
    /// The line with every brace expansion written out as its words.
    To(String),
    /// A brace in it makes more than [`MOST_WORDS`] words, or the line would grow past
    /// [`most_chars`] of its length.
    TooLarge,
}

/// The other texts the git and credential arms read `cmd` as (the module's doc), each differing
/// from it; `Err(())` where a brace in it is too large to expand ([`Expanded::TooLarge`]).
pub fn readings(cmd: &str) -> Result<Vec<String>, ()> {
    let mut out = Vec::new();
    let expanded = match with_braces_expanded(cmd) {
        Expanded::Same => None,
        Expanded::To(text) => Some(text),
        Expanded::TooLarge => return Err(()),
    };
    for text in std::iter::once(cmd).chain(expanded.as_deref()) {
        if let Some(filled) = with_xargs_verbs_filled(text) {
            out.push(filled);
        }
    }
    out.extend(expanded);
    Ok(out)
}

/// How long a line's expansion may grow, in characters: a few times its own length.
fn most_chars(len: usize) -> usize {
    len.saturating_mul(8).max(4096)
}

/// **`cmd` with every brace the shell expands written out as its words** (the module's doc).
pub fn with_braces_expanded(cmd: &str) -> Expanded {
    if !cmd.contains('{') {
        return Expanded::Same;
    }
    let chars: Vec<char> = cmd.chars().collect();
    let mut budget = most_chars(chars.len());
    match expand_text(&chars, 0, &mut budget) {
        None => Expanded::TooLarge,
        Some(out) if out == chars => Expanded::Same,
        Some(out) => Expanded::To(out.into_iter().collect()),
    }
}

/// How many quoting levels in a brace is still expanded: a script in a script in a script.
const MOST_LEVELS: usize = 4;

/// Whether `c` ends a word where it stands unquoted.
fn ends_a_word(c: char) -> bool {
    c.is_whitespace() || matches!(c, ';' | '|' | '&' | '(' | ')' | '<' | '>' | '`')
}

/// One character of a word, and whether a brace or comma it is counts: it stands unquoted and
/// unescaped.
type Ch = (char, bool);

/// `text`, `level` quoting levels in, with every brace expanded; `None` past the budget.
fn expand_text(text: &[char], level: usize, budget: &mut usize) -> Option<Vec<char>> {
    let mut out = Vec::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        let c = text[i];
        if ends_a_word(c) {
            out.push(c);
            i += 1;
            continue;
        }
        // A comment runs to the end of its line, and nothing in it expands.
        if c == '#' {
            while i < text.len() && text[i] != '\n' {
                out.push(text[i]);
                i += 1;
            }
            continue;
        }
        // One word, its quoted parts read as text of their own one level in.
        let mut word: Vec<Ch> = Vec::new();
        while i < text.len() && !ends_a_word(text[i]) {
            match text[i] {
                '\\' => {
                    word.push(('\\', false));
                    if let Some(&next) = text.get(i + 1) {
                        word.push((next, false));
                    }
                    i += 2;
                }
                q @ ('\'' | '"') => {
                    let close = closing_quote(text, i + 1, q);
                    let inner = &text[i + 1..close.unwrap_or(text.len())];
                    let inner = if level < MOST_LEVELS {
                        expand_text(inner, level + 1, budget)?
                    } else {
                        inner.to_vec()
                    };
                    word.push((q, false));
                    word.extend(inner.into_iter().map(|c| (c, false)));
                    match close {
                        Some(close) => {
                            word.push((q, false));
                            i = close + 1;
                        }
                        None => i = text.len(),
                    }
                }
                c => {
                    word.push((c, true));
                    i += 1;
                }
            }
        }
        let made = expand_word(&word, budget, 0)?;
        for (k, made) in made.iter().enumerate() {
            if k > 0 {
                out.push(' ');
            }
            out.extend(made.iter().map(|&(c, _)| c));
        }
    }
    Some(out)
}

/// Where the quote `q` opened before `from` closes in `text`, or `None` where it never does. In
/// double quotes a backslash escapes the next character.
fn closing_quote(text: &[char], from: usize, q: char) -> Option<usize> {
    let mut i = from;
    while i < text.len() {
        match text[i] {
            '\\' if q == '"' => i += 2,
            c if c == q => return Some(i),
            _ => i += 1,
        }
    }
    None
}

/// How deep braces nested in braces are expanded before a word is read as too large.
const MOST_NESTING: usize = 32;

/// The longest text a sequence expression may have (`-1000000..1000000..10`).
const LONGEST_SEQUENCE: usize = 48;

/// **The words the shell's brace expansion makes of `word`**, as bash's `brace_expand` makes them:
/// each brace that expands, left to right, makes every word so far once for each of its
/// alternatives (themselves expanded); the text between braces is added to each. `None` past
/// [`MOST_WORDS`], [`MOST_NESTING`] or the budget. One walk of the word at each depth, so a word
/// of braces that do not expand (`{{{…`, `{x}{x}…`) is read in linear time.
fn expand_word(word: &[Ch], budget: &mut usize, depth: usize) -> Option<Vec<Vec<Ch>>> {
    if depth > MOST_NESTING {
        return None;
    }
    let closes = closes_of(word);
    let mut made: Vec<Vec<Ch>> = vec![Vec::new()];
    let mut text_from = 0;
    let mut i = 0;
    while i < word.len() {
        match word[i] {
            ('$', true) if word.get(i + 1) == Some(&('{', true)) => {
                i = closes[i + 1].map_or(word.len(), |close| close + 1);
            }
            ('{', true) => {
                let Some(close) = closes[i] else {
                    i += 1;
                    continue;
                };
                let Some(alternatives) = alternatives(word, i, close, &closes) else {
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
                    i = close + 1;
                    text_from = i;
                    continue;
                }
                let mut next = Vec::new();
                for so_far in &made {
                    for one in &each {
                        if next.len() == MOST_WORDS {
                            return None;
                        }
                        let len = so_far.len() + one.len() + 1;
                        *budget = budget.checked_sub(len)?;
                        let mut word = Vec::with_capacity(len);
                        word.extend_from_slice(so_far);
                        word.extend_from_slice(one);
                        next.push(word);
                    }
                }
                made = next;
                i = close + 1;
                text_from = i;
            }
            _ => i += 1,
        }
    }
    add_text(&mut made, &word[text_from..], budget)?;
    Some(made)
}

/// Adds `text` to each word of `made`, within the budget.
fn add_text(made: &mut [Vec<Ch>], text: &[Ch], budget: &mut usize) -> Option<()> {
    if text.is_empty() {
        return Some(());
    }
    for word in made {
        *budget = budget.checked_sub(text.len())?;
        word.extend_from_slice(text);
    }
    Some(())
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
) -> Option<Vec<Vec<Ch>>> {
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
        return (!nested && inner.len() <= LONGEST_SEQUENCE)
            .then(|| sequence(inner))
            .flatten();
    }
    let mut made = Vec::with_capacity(commas.len() + 1);
    let mut from = open + 1;
    for at in commas.into_iter().chain([close]) {
        made.push(word[from..at].to_vec());
        from = at + 1;
    }
    Some(made)
}

/// **A sequence expression's words**: `x..y` of two integers or two single characters, with an
/// optional integer step (`..2`, which bash 4 and zsh read). Integers keep the width of a
/// zero-padded end, as both shells do. `None` where `inner` is no sequence, or makes more than
/// [`MOST_WORDS`] words, where it answers one word past them, so [`expand_word`] reads the line
/// as too large.
fn sequence(inner: &[Ch]) -> Option<Vec<Vec<Ch>>> {
    let text: String = inner.iter().map(|&(c, _)| c).collect();
    let parts: Vec<&str> = text.split("..").collect();
    let (from, to, step) = match parts[..] {
        [from, to] => (from, to, None),
        [from, to, step] => (from, to, Some(step.parse::<i64>().ok()?)),
        _ => return None,
    };
    let step = step.map_or(1, i64::unsigned_abs).max(1);
    let word = |s: String| s.chars().map(|c| (c, false)).collect::<Vec<Ch>>();
    let too_many = || vec![Vec::new(); MOST_WORDS + 1];
    if let (Ok(a), Ok(b)) = (from.parse::<i64>(), to.parse::<i64>()) {
        let count = a.abs_diff(b) / step + 1;
        if count > MOST_WORDS as u64 {
            return Some(too_many());
        }
        let padded = |s: &str| {
            let digits = s.trim_start_matches(['-', '+']);
            digits.len() > 1 && digits.starts_with('0')
        };
        let width = if padded(from) || padded(to) {
            from.len().max(to.len())
        } else {
            0
        };
        let mut made = Vec::new();
        let mut n = a;
        for _ in 0..count {
            made.push(word(format!("{n:0width$}")));
            n = if a <= b {
                n.saturating_add_unsigned(step)
            } else {
                n.saturating_sub_unsigned(step)
            };
        }
        return Some(made);
    }
    let (mut a, mut b) = (from.chars(), to.chars());
    let (Some(a), None, Some(b), None) = (a.next(), a.next(), b.next(), b.next()) else {
        return None;
    };
    let (a, b) = (u32::from(a), u32::from(b));
    let count = u64::from(a.abs_diff(b)) / step + 1;
    if count > MOST_WORDS as u64 {
        return Some(too_many());
    }
    let step = u32::try_from(step).ok()?;
    let mut made = Vec::new();
    let mut n = a;
    for _ in 0..count {
        made.push(word(char::from_u32(n)?.to_string()));
        n = if a <= b {
            n.checked_add(step)?
        } else {
            n.checked_sub(step).unwrap_or(0)
        };
    }
    Some(made)
}

/// **`cmd` with each git subcommand `xargs` fills in from its input written as each of
/// [`VERBS_READ`]**: the git's own words from its subcommand on, repeated once a verb, joined by
/// `;` in place of that git's words, so each is read where the git stands. `None` where no git
/// on the line takes its verb from `xargs`.
///
/// The words after an `xargs` are read here, by its own options ([`xargs_command`]): the wrapper
/// tables do not know every option of every `xargs` (GNU's `--replace` takes no word after it).
/// A word `xargs` that is no program (`echo xargs …`) is read the same way, which only asks the
/// arms of a line that runs nothing more.
pub fn with_xargs_verbs_filled(cmd: &str) -> Option<String> {
    if !cmd.contains("xargs") || !shellwrap::may_name(cmd, "git") {
        return None;
    }
    let text = shellseg::unbacktick(cmd);
    let chars: Vec<char> = text.chars().collect();
    // Each git's span to replace, and its replacement, in the line's order.
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    for reading in shellseg::segment_readings(&text) {
        let own = &reading.own;
        let found = (0..own.len()).find_map(|at| {
            let program = shellwrap::base_lower(&own[at]);
            if !matches!(program.as_str(), "xargs" | "gxargs") {
                return None;
            }
            let (placed, at_git) = xargs_command(own, at);
            (shellwrap::base_lower(own.get(at_git)?) == "git").then_some((placed, at_git))
        });
        let Some((placed, at_git)) = found else {
            continue;
        };
        let (globals, post) = shellwrap::git_globals(&own[at_git..]);
        let at_sub = at_git + 1 + globals.len();
        let filled = match &placed {
            Placed::Into(mark) => post.first().is_some_and(|sub| sub.contains(mark.as_str())),
            Placed::Appended => post.is_empty(),
        };
        if !filled {
            continue;
        }
        let spans = &reading.own_span;
        let (Some(Some((start, _))), Some(Some((_, end)))) =
            (spans.get(at_git), spans.get(spans.len().saturating_sub(1)))
        else {
            continue;
        };
        let source = |k: usize| reading.own_source.get(k).cloned().unwrap_or_default();
        let head: Vec<String> = (at_git..at_sub.min(own.len())).map(source).collect();
        let rest: Vec<String> = match placed {
            Placed::Into(_) => (at_sub + 1..own.len()).map(source).collect(),
            Placed::Appended => Vec::new(),
        };
        let calls: Vec<String> = VERBS_READ
            .iter()
            .map(|verb| {
                let mut words = head.clone();
                words.push((*verb).to_owned());
                words.extend(rest.iter().cloned());
                words.join(" ")
            })
            .collect();
        edits.push((*start, *end, calls.join(" ; ")));
    }
    if edits.is_empty() {
        return None;
    }
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    edits.sort_by_key(|edit| edit.0);
    for (start, end, with) in edits {
        if start < from || end > chars.len() {
            continue;
        }
        out.extend(&chars[from..start]);
        out.push_str(&with);
        from = end;
    }
    out.extend(&chars[from..]);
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

/// How the `xargs` at `words[at]` places its input, and where the command it runs starts: past
/// its options, as BSD and GNU `xargs` read them.
fn xargs_command(words: &[String], at: usize) -> (Placed, usize) {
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
            match long.split_once('=') {
                Some(("replace", mark)) => placed = Placed::Into(mark.to_owned()),
                None if long == "replace" => placed = Placed::Into("{}".to_owned()),
                Some(_) => {}
                None if matches!(
                    long,
                    "arg-file" | "delimiter" | "max-args" | "max-procs" | "max-lines" | "max-chars"
                ) =>
                {
                    k += 1;
                }
                None => {}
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
                        words.get(k - 1).cloned().unwrap_or_default()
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
                _ => {}
            }
        }
    }
    let placed = match placed {
        Placed::Into(mark) if mark.is_empty() => Placed::Appended,
        placed => placed,
    };
    (placed, k)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn expanded(cmd: &str) -> String {
        match with_braces_expanded(cmd) {
            Expanded::Same => cmd.to_owned(),
            Expanded::To(text) => text,
            Expanded::TooLarge => "<too large>".to_owned(),
        }
    }

    #[test]
    fn a_brace_is_written_out_as_the_words_the_shell_makes_of_it() {
        for (cmd, want) in [
            ("git pu{s..s}h origin main", "git push origin main"),
            ("git {push,origin,main}", "git push origin main"),
            ("cp f{,.bak}", "cp f f.bak"),
            ("echo {a,b}{c,d}", "echo ac ad bc bd"),
            ("echo {a,{b,c}}x", "echo ax bx cx"),
            ("echo {1..3}", "echo 1 2 3"),
            ("echo {3..1}", "echo 3 2 1"),
            ("echo {01..03}", "echo 01 02 03"),
            ("echo {1..7..3}", "echo 1 4 7"),
            ("echo {c..a}", "echo c b a"),
            ("ss{h..h} git@git{h..h}ub.com", "ssh git@github.com"),
            ("git {pus,x}\"h\"", "git pus\"h\" x\"h\""),
            ("git 'p'{u,x}sh", "git 'p'ush 'p'xsh"),
            ("bash -c 'git pu{s..s}h'", "bash -c 'git push'"),
            ("echo $(git pu{s..s}h)", "echo $(git push)"),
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
        ] {
            assert_eq!(expanded(cmd), cmd, "{cmd}");
        }
    }

    #[test]
    fn a_brace_that_makes_too_many_words_is_too_large() {
        assert_eq!(with_braces_expanded("git {1..100000}"), Expanded::TooLarge);
        let wide = format!("echo {}", "{a,b}".repeat(11));
        assert_eq!(with_braces_expanded(&wide), Expanded::TooLarge);
        assert!(readings("git {1..100000}").is_err());
    }

    #[test]
    fn a_hostile_word_of_braces_is_read_in_linear_time() {
        let started = std::time::Instant::now();
        for (cmd, too_large) in [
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
        ] {
            let read = with_braces_expanded(&cmd);
            assert_eq!(read == Expanded::TooLarge, too_large, "{}", &cmd[..40]);
        }
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
    }

    #[test]
    fn a_git_verb_xargs_fills_in_is_written_as_each_verb() {
        let filled = with_xargs_verbs_filled("echo hsup | rev | xargs -I% git % origin main")
            .expect("filled");
        assert!(filled.starts_with("echo hsup | rev | xargs -I% git push origin main ; "));
        assert!(filled.contains("; git commit origin main ;"));
        let appended = with_xargs_verbs_filled("echo push | xargs git").expect("filled");
        assert!(appended.contains("xargs git push ; git pull ; "));
        let replace = with_xargs_verbs_filled("echo x | xargs --replace git -C . {}").expect("r");
        assert!(replace.contains("git -C . add"));
    }

    #[test]
    fn a_git_whose_verb_xargs_does_not_fill_in_is_left_alone() {
        for cmd in [
            "git ls-files | xargs -I{} git log -1 -- {}",
            "git ls-files -z | xargs -0 git add --",
            "echo a | xargs git log",
            "git status",
            "echo xargs",
        ] {
            assert_eq!(with_xargs_verbs_filled(cmd), None, "{cmd}");
        }
    }
}
