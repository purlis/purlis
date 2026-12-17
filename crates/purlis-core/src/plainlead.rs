// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Fail closed near a vault path or a hook skip, in two tiers** (ADR 0125, amended
//! 2026-12-03).
//!
//! The leak arm and the hook-skip arm read a line through readers of each form a word in front
//! of the program can take, and every round of review found another form with a twin those
//! readers pass and a real shell runs (#8757 to #8799). A reader per form will always leave one,
//! so behind the arms stand two tiers that do not depend on the form. A line the arms let
//! through is refused when either tier refuses it, so neither is weaker than the rule before it.
//!
//! **Tier 1, the allowlist** ([`allowlist`]). Where a line names a vault path (written out,
//! hidden behind what the shell decides, or split by a blank), a hook skip on `git commit`, a
//! hooks directory on a `git commit` line, git's config or an alias, or another git command that
//! makes commits, the whole line must be in one small grammar: plain words, simple quotes,
//! `;` `&&` `||`, plain redirections whose target names no vault, and the quoted
//! commit-message heredoc. No `$`, backquote, backslash, pipe, glob, brace, other heredoc,
//! reserved word, shell word, or assignment that changes how the shell reads. The triggers are
//! text predicates on the folded line with its quotes ignored, so no quote or separator hides
//! one. The refusal names the construct, where it stands and the trigger, and its tally key.
//!
//! **Tier 2, the rule before it** ([`unread_near_a_vault`], [`unread_near_a_hook_skip`]), on
//! its own broader triggers (a bare `vaults`, `-n` anywhere on a line with `commit`): each
//! simple command must have a program word that is plain text, and every word in front of it
//! too, and a vault path built from braces or globs is refused wherever it stands. Its scan
//! reads each character once, substitutions, quotes and heredoc bodies and all. Its readers stop
//! growing: a finding tier 1 misses moves its trigger into tier 1 instead, unless the ADR puts
//! it out of scope. The leak guard's arms follow what neither tier does (a `cd` or a link into
//! the state folder, much of what a variable builds, #8742, #8971), asking this module whether
//! a path they joined onto a directory may name a secret (`could_name_a_secret`), and they read
//! the words of any program handed a path (#8627).
//!
//! Text a program runs itself (a shell, `eval`, an interpreter's `-c`, a git alias, `awk`'s
//! `getline`) is the ceiling: the grammar refuses the shells and `eval`, a path such text spells
//! is read by the arms like any word, except a reader's own script, and the sandbox denies what
//! neither sees.

use std::sync::OnceLock;

use regex::Regex;

use crate::shellwrap;

pub mod allowlist;

pub use allowlist::{Refusal, Trigger, fold};

/// Tier 1's refusal of a line that names a vault path and is not in the allowlist's grammar.
pub fn refused_near_a_vault(cmd: &str) -> Option<Refusal> {
    allowlist::refusal(cmd, allowlist::Guard::Leak)
}

/// Tier 1's refusal of a line that names a hook skip, a hooks directory, git's config or a git
/// command that makes commits, and is not in the allowlist's grammar.
pub fn refused_near_a_hook_skip(cmd: &str) -> Option<Refusal> {
    allowlist::refusal(cmd, allowlist::Guard::Commit)
}

/// Tier 2: whether `cmd` names a vault path and runs a command this cannot show to be plain: a program
/// word, or a word in front of it, that is not plain text, a part of the line that cannot be
/// read, or a vault path built from braces or globs.
pub fn unread_near_a_vault(cmd: &str) -> bool {
    (loose_vault_re().is_match(&loosened(cmd))
        || naming(&shape(cmd, Quotes::Ignored)) != Naming::None)
        && Scan::run(cmd, Near::Vault).is_err()
}

/// Tier 2: whether `cmd` names `--no-verify`, or `-n` with `commit`, and runs a command this
/// cannot show to be plain, as [`unread_near_a_vault`] does for a vault path.
pub fn unread_near_a_hook_skip(cmd: &str) -> bool {
    names_a_hook_skip(cmd) && Scan::run(cmd, Near::HookSkip).is_err()
}

/// What a line names that makes it held to plain words.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Near {
    Vault,
    HookSkip,
}

/// The line, read no further: a command whose words in front of the program are not plain, a
/// word that hides what it names, or text this cannot read.
#[derive(Debug)]
struct Unread;

type Read<T> = Result<T, Unread>;

/// How deep quotes and substitutions may nest before the line is not read. Each level of a
/// line the caps let through ([`crate::guardcaps::MAX_NESTING`]) costs a scan at most four.
const MAX_DEPTH: usize = 4 * crate::guardcaps::MAX_NESTING + 8;

/// What ends a list of commands.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Close {
    /// The end of the text.
    End,
    /// A `)`: a `$(…)`, a subshell, a process substitution.
    Paren,
    /// A backquote.
    Backquote,
}

/// One word as written, and whether it is plain text.
struct Word {
    text: String,
    plain: bool,
    /// A brace or a glob stands in it outside quotes, where the shell expands it.
    magic: bool,
}

/// A heredoc whose body begins at the next newline.
struct Pending {
    delimiter: String,
    /// Its delimiter was quoted, so the body expands nothing.
    quoted: bool,
    /// `<<-`: the delimiter line may begin with tabs.
    tabs: bool,
}

/// The simple command being read: the plain words in front of its program, until the program
/// is placed.
#[derive(Default)]
struct Command {
    /// The plain words and operators so far, as the lexer gives them, while the program is not
    /// yet placed.
    lead: Vec<String>,
    /// The program is placed: the words after it are its arguments.
    placed: bool,
    /// An assignment in front whose value is not plain (`x=$(…)`): no program may follow it.
    unplain_assignment: bool,
    /// The next word is a redirection's target.
    target: bool,
    /// A group closed (`( … )`, `]]`): only a redirection may follow it.
    closed: bool,
    /// A `case`'s patterns are read up to their `)`: not a command.
    pattern: bool,
    /// The words read, of any kind.
    words: usize,
}

impl Command {
    /// Takes one word of the command.
    fn word(&mut self, word: Word, case_open: &mut usize) -> Read<()> {
        self.words += 1;
        if self.pattern {
            if word.plain && word.text == "esac" {
                *case_open = case_open.saturating_sub(1);
                self.pattern = false;
            }
            return Ok(());
        }
        let target = std::mem::take(&mut self.target);
        if word.plain && !target && !self.placed && self.lead.is_empty() && !self.closed {
            // A keyword in front of a command: not one of its words.
            if word.text == "esac" {
                *case_open = case_open.saturating_sub(1);
                self.words -= 1;
                return Ok(());
            }
            if LEAD_KEYWORDS.contains(&word.text.as_str()) {
                self.words -= 1;
                return Ok(());
            }
        }
        if self.closed && !target {
            return Err(Unread);
        }
        if word.plain && word.text == "]]" {
            // zsh runs a command after `[[ … ]]` with no separator (`if [[ -z "" ]] cat`).
            self.closed = true;
            return Ok(());
        }
        if self.placed {
            return Ok(());
        }
        if !word.plain {
            if !target && is_assignment(&word.text) {
                self.unplain_assignment = true;
                return Ok(());
            }
            // Plain so far: the program may already be placed, and this its argument.
            let it = shellwrap::split_env_chdir(&self.lead);
            if it.prog.is_empty() || it.unplaced || it.too_deep {
                return Err(Unread);
            }
            self.placed = true;
            return self.check_placed();
        }
        if self.lead.is_empty() && !target && word.text == "case" {
            // `case <word> in <patterns>)`: the subject and the patterns are never run.
            *case_open += 1;
            self.placed = true;
            return Ok(());
        }
        let assignment = !target && is_assignment(&word.text);
        self.lead.push(word.text);
        if self.unplain_assignment && !target && !assignment {
            return Err(Unread);
        }
        Ok(())
    }

    /// Takes a redirection operator.
    fn operator(&mut self, op: &str) -> Read<()> {
        self.words += 1;
        if self.pattern {
            return Ok(());
        }
        self.target = true;
        if !self.placed {
            self.lead.push(op.to_owned());
        }
        Ok(())
    }

    /// A program placed behind an assignment whose value is not plain is not plain either.
    fn check_placed(&self) -> Read<()> {
        if self.unplain_assignment {
            return Err(Unread);
        }
        Ok(())
    }

    /// The command ends.
    fn finish(&mut self) -> Read<()> {
        if self.target {
            return Err(Unread);
        }
        *self = Command {
            pattern: self.pattern,
            ..Command::default()
        };
        Ok(())
    }
}

/// Whether a word is an assignment as the shell reads one in front of a command: `NAME=` or
/// `NAME+=`, its value anything.
fn is_assignment(word: &str) -> bool {
    let name_end = word
        .char_indices()
        .find(|(_, c)| !(c.is_ascii_alphanumeric() || *c == '_'))
        .map_or(word.len(), |(at, _)| at);
    let name = &word[..name_end];
    let rest = &word[name_end..];
    !name.is_empty()
        && !name.starts_with(|c: char| c.is_ascii_digit())
        && (rest.starts_with('=') || rest.starts_with("+="))
}

/// The keywords that may stand in front of a command, and are none of its words.
const LEAD_KEYWORDS: [&str; 10] = [
    "if", "then", "elif", "else", "fi", "while", "until", "do", "done", "!",
];

/// Whether a character may stand in a plain word.
fn plain_char(c: char) -> bool {
    c.is_alphanumeric() || "_-./:@%+=,~".contains(c)
}

/// The words that are plain though they hold a character that is not: the shell's own.
const PLAIN_WORDS: [&str; 7] = ["[[", "]]", "[", "]", "{", "}", "!"];

/// The scan of one line.
struct Scan {
    s: Vec<char>,
    i: usize,
    /// Where the text being read ends: the line's end, or a heredoc body's.
    end: usize,
    near: Near,
    /// How many backquoted substitutions the scan stands in.
    backquotes: usize,
    pending: Vec<Pending>,
    /// How many of the heredocs pending were opened outside the substitution the scan stands
    /// in: their bodies are not read inside it.
    floor: usize,
}

impl Scan {
    fn run(cmd: &str, near: Near) -> Read<()> {
        let s: Vec<char> = cmd.chars().collect();
        let end = s.len();
        let mut scan = Scan {
            s,
            i: 0,
            end,
            near,
            backquotes: 0,
            pending: Vec::new(),
            floor: 0,
        };
        // Text that ends inside a quote, a substitution or a redirection is not read either: bash
        // runs the lines before a syntax error, and a scan out of step with the shell ends open
        // where the shell does not (#8741 round 4).
        scan.list(Close::End, 0)
    }

    fn at(&self, k: usize) -> Option<char> {
        let at = self.i + k;
        (at < self.end).then(|| self.s[at])
    }

    /// A list of commands, up to what closes it.
    fn list(&mut self, close: Close, depth: usize) -> Read<()> {
        if depth > MAX_DEPTH {
            return Err(Unread);
        }
        let mut cmd = Command::default();
        let mut case_open = 0usize;
        loop {
            let Some(c) = self.at(0) else {
                return match close {
                    Close::End => cmd.finish(),
                    _ => Err(Unread),
                };
            };
            let next = self.at(1);
            match c {
                ' ' | '\t' => self.i += 1,
                '\\' if next == Some('\n') => self.i += 2,
                '\n' => {
                    cmd.finish()?;
                    self.i += 1;
                    self.bodies(depth)?;
                }
                '#' => self.comment(close)?,
                '&' if next == Some('>') => self.redirection(&mut cmd, depth)?,
                ';' | '&' | '|' => {
                    cmd.finish()?;
                    let mut run = String::new();
                    while let Some(c) = self.at(0).filter(|c| ";&|".contains(*c)) {
                        run.push(c);
                        self.i += 1;
                    }
                    if case_open > 0 && (run.starts_with(";;") || run == ";&" || run == ";|") {
                        cmd.pattern = true;
                    }
                }
                ')' if case_open > 0 => {
                    // A pattern's end: what follows is a command.
                    self.i += 1;
                    cmd.finish()?;
                    cmd.pattern = false;
                }
                ')' if close == Close::Paren => {
                    cmd.finish()?;
                    self.i += 1;
                    return Ok(());
                }
                ')' => return Err(Unread),
                '`' if close == Close::Backquote => {
                    cmd.finish()?;
                    self.i += 1;
                    return Ok(());
                }
                // A backquote that closes a backquoted substitution from inside a `$(…)` in it.
                '`' if self.backquotes > 0 => return Err(Unread),
                '(' if cmd.pattern => self.i += 1,
                '(' if cmd.words == 0 => {
                    self.i += 1;
                    if self.at(0) == Some('(') {
                        self.i += 1;
                        self.arithmetic(depth + 1)?;
                    } else {
                        self.list(Close::Paren, depth + 1)?;
                    }
                    cmd.closed = true;
                }
                // A pattern's optional `(` (`case x in (a) …`).
                '(' if case_open > 0 && next != Some(')') => self.i += 1,
                '(' if next == Some(')') => {
                    // A function's definition (`f() { …; }`): its name is not run here.
                    self.i += 2;
                    cmd = Command {
                        pattern: cmd.pattern,
                        ..Command::default()
                    };
                }
                '(' => return Err(Unread),
                '<' | '>' if next != Some('(') => self.redirection(&mut cmd, depth)?,
                _ => {
                    let word = self.word(depth)?;
                    if matches!(word.text.as_str(), "{" | "}") && word.plain {
                        // A group's brace is a keyword: what follows it is a command.
                        cmd.finish()?;
                        continue;
                    }
                    self.judge(&word)?;
                    cmd.word(word, &mut case_open)?;
                }
            }
        }
    }

    /// A redirection operator at the scan, and its target; a heredoc's body is read at the next
    /// newline.
    fn redirection(&mut self, cmd: &mut Command, depth: usize) -> Read<()> {
        let rest: String = self.s[self.i..self.end.min(self.i + 4)].iter().collect();
        let op = shellwrap::REDIRECTIONS
            .iter()
            .find(|op| rest.starts_with(**op))
            .ok_or(Unread)?;
        self.i += op.chars().count();
        cmd.operator(op)?;
        if *op == "<<" {
            if self.backquotes > 0 {
                // The shell reads a backquote's text before its heredocs, so where a body
                // stands is not read here (#8759).
                return Err(Unread);
            }
            let tabs = self.at(0) == Some('-');
            if tabs {
                self.i += 1;
            }
            while matches!(self.at(0), Some(' ' | '\t')) {
                self.i += 1;
            }
            let word = self.word(depth)?;
            let quoted = word.text.contains(['\'', '"', '\\']);
            let delimiter: String = word
                .text
                .chars()
                .filter(|c| !matches!(c, '\'' | '"' | '\\'))
                .collect();
            if word.text.contains(['$', '`']) {
                return Err(Unread);
            }
            self.pending.push(Pending {
                delimiter,
                quoted,
                tabs,
            });
            let mut case_open = 0;
            cmd.word(word, &mut case_open)?;
        }
        Ok(())
    }

    /// The bodies of the heredocs pending, from the scan, which stands just past a newline.
    fn bodies(&mut self, depth: usize) -> Read<()> {
        if self.floor > 0 {
            // A newline in a substitution, with a heredoc opened before it pending: shells do
            // not agree on whether its body begins here (#8759).
            return Err(Unread);
        }
        for doc in std::mem::take(&mut self.pending) {
            let start = self.i;
            // The body runs to the line that is its delimiter, or to the end of the text.
            let mut at = start;
            let (body_end, resume) = loop {
                if at >= self.end {
                    break (self.end, self.end);
                }
                let line_end = (at..self.end)
                    .find(|k| self.s[*k] == '\n')
                    .unwrap_or(self.end);
                let mut from = at;
                if doc.tabs {
                    while from < line_end && self.s[from] == '\t' {
                        from += 1;
                    }
                }
                if self.s[from..line_end]
                    .iter()
                    .copied()
                    .eq(doc.delimiter.chars())
                {
                    break (at, (line_end + 1).min(self.end));
                }
                at = line_end + 1;
            };
            if !doc.quoted {
                let outer = self.end;
                self.end = body_end;
                self.i = start;
                let read = self.expanding(depth);
                self.end = outer;
                read?;
            }
            self.i = resume;
        }
        Ok(())
    }

    /// Text that expands but runs no command of its own (an expanding heredoc's body): only its
    /// substitutions are commands.
    fn expanding(&mut self, depth: usize) -> Read<()> {
        while let Some(c) = self.at(0) {
            match c {
                '\\' => self.i += 2,
                // A body is read as double-quoted text is: `$'` and `$"` open nothing.
                '$' if matches!(self.at(1), Some('\'' | '"')) => self.i += 1,
                '$' => self.dollar(depth)?,
                '`' => self.backquoted(depth)?,
                _ => self.i += 1,
            }
        }
        Ok(())
    }

    /// One word, from the scan.
    fn word(&mut self, depth: usize) -> Read<Word> {
        if depth > MAX_DEPTH {
            return Err(Unread);
        }
        let start = self.i;
        let mut plain = true;
        let mut magic = false;
        while let Some(c) = self.at(0) {
            let next = self.at(1);
            let first = self.i == start;
            match c {
                ' ' | '\t' | '\n' | ';' | '&' | '|' | ')' => break,
                '<' | '>' if first && next == Some('(') => {
                    plain = false;
                    self.i += 2;
                    self.substitution(Close::Paren, depth + 1)?;
                }
                '<' | '>' => break,
                '=' if first && next == Some('(') => {
                    // zsh's `=(…)`, a file holding what the command writes.
                    plain = false;
                    self.i += 2;
                    self.substitution(Close::Paren, depth + 1)?;
                }
                // A function's name ends at its `()`, which the list reads.
                '(' if next == Some(')') => break,
                '(' => {
                    // An array's values (`x=( a b )`) or zsh's glob qualifiers (`*(N)`): words,
                    // none of them a command.
                    plain = false;
                    self.i += 1;
                    self.values(depth + 1)?;
                }
                '\'' => {
                    plain = false;
                    self.i += 1;
                    self.single_quoted(false)?;
                }
                '"' => {
                    plain = false;
                    self.i += 1;
                    self.double_quoted(depth + 1)?;
                }
                '\\' => {
                    plain = false;
                    self.escaped()?;
                }
                '$' => {
                    plain = false;
                    self.dollar(depth + 1)?;
                }
                '`' => {
                    if self.backquotes > 0 {
                        break;
                    }
                    plain = false;
                    self.backquoted(depth + 1)?;
                }
                _ => {
                    plain &= plain_char(c) && !(first && c == '=');
                    magic |= matches!(c, '{' | '}' | '*' | '?' | '[');
                    self.i += 1;
                }
            }
        }
        if self.i > self.end {
            return Err(Unread);
        }
        if self.i == start {
            return Err(Unread);
        }
        let text: String = self.s[start..self.i].iter().collect();
        let plain = plain || PLAIN_WORDS.contains(&text.as_str());
        Ok(Word { text, plain, magic })
    }

    /// Words up to a `)`, none of them a command (an array's values, a glob's qualifiers).
    fn values(&mut self, depth: usize) -> Read<()> {
        loop {
            match self.at(0) {
                None => return Err(Unread),
                Some(')') => {
                    self.i += 1;
                    return Ok(());
                }
                Some(' ' | '\t') => self.i += 1,
                // bash and zsh read a pending heredoc's body at a newline among an array's
                // values too (`cat <<E; x=(⏎'⏎E⏎)`).
                Some('\n') => {
                    self.i += 1;
                    self.bodies(depth)?;
                }
                Some('\\') if self.at(1) == Some('\n') => self.i += 2,
                Some(';' | '&' | '|' | '<' | '>' | '(' | '#') => return Err(Unread),
                Some(_) => {
                    let word = self.word(depth)?;
                    self.judge(&word)?;
                }
            }
        }
    }

    /// The text of a double-quoted string, from just past its `"`.
    fn double_quoted(&mut self, depth: usize) -> Read<()> {
        if depth > MAX_DEPTH {
            return Err(Unread);
        }
        loop {
            match self.at(0) {
                None => return Err(Unread),
                Some('"') => {
                    self.i += 1;
                    return Ok(());
                }
                Some('\\') => self.escaped()?,
                // Inside double quotes `$'` and `$"` open nothing: the `$` is a letter.
                Some('$') if matches!(self.at(1), Some('\'' | '"')) => self.i += 1,
                Some('$') => self.dollar(depth + 1)?,
                Some('`') if self.backquotes > 0 => return Err(Unread),
                Some('`') => self.backquoted(depth + 1)?,
                Some(_) => self.i += 1,
            }
        }
    }

    /// A `$` and what it opens: a substitution, a parameter, arithmetic, an ANSI-C or a
    /// translated string.
    fn dollar(&mut self, depth: usize) -> Read<()> {
        if depth > MAX_DEPTH {
            return Err(Unread);
        }
        match self.at(1) {
            Some('(') if self.at(2) == Some('(') => {
                self.i += 3;
                self.arithmetic(depth + 1)
            }
            Some('(') => {
                self.i += 2;
                self.substitution(Close::Paren, depth + 1)
            }
            Some('{') => {
                self.i += 2;
                self.enclosed('{', '}', depth + 1)
            }
            Some('[') => {
                self.i += 2;
                self.enclosed('[', ']', depth + 1)
            }
            Some('\'') => {
                self.i += 2;
                self.single_quoted(true)
            }
            Some('"') => {
                self.i += 2;
                self.double_quoted(depth + 1)
            }
            _ => {
                self.i += 1;
                Ok(())
            }
        }
    }

    /// A single-quoted string's text, from just past its `'` (or its `$'`, whose backslash
    /// escapes a character), to just past its close. Inside a backquote bash ends the string
    /// at the backquote, since it finds the backquote's end before it reads the text, and zsh
    /// does not: a backquote in the string is not read (#8775). A double-quoted string holds
    /// the same rule in [`Scan::double_quoted`].
    fn single_quoted(&mut self, escapes: bool) -> Read<()> {
        loop {
            match self.at(0) {
                None => return Err(Unread),
                Some('\'') => {
                    self.i += 1;
                    return Ok(());
                }
                Some('`') if self.backquotes > 0 => return Err(Unread),
                Some('\\') if escapes => self.escaped()?,
                Some(_) => self.i += 1,
            }
        }
    }

    /// A backslash and the character it escapes, from the backslash. Inside a backquote the
    /// shell first turns `\\`, `\$` and `` \` `` into the character alone (and `\"` too, in a
    /// double-quoted backquote), and parses the text after: there `\\'` is an escaped quote,
    /// not a backslash and a quote. Such a pair is not read (#8783).
    fn escaped(&mut self) -> Read<()> {
        if self.backquotes > 0 && matches!(self.at(1), Some('\\' | '$' | '`' | '"')) {
            return Err(Unread);
        }
        self.i += 2;
        Ok(())
    }

    /// A `${…}` or a `$[…]`, from just past its opening: its substitutions are commands. A
    /// single quote in it is read differently in and out of double quotes, so it is not read.
    fn enclosed(&mut self, open: char, close: char, depth: usize) -> Read<()> {
        let mut nested = 1usize;
        loop {
            match self.at(0) {
                None => return Err(Unread),
                Some('\'') => return Err(Unread),
                Some(c) if c == close => {
                    self.i += 1;
                    nested -= 1;
                    if nested == 0 {
                        return Ok(());
                    }
                }
                Some(c) if c == open => {
                    self.i += 1;
                    nested += 1;
                }
                Some('\\') => self.escaped()?,
                Some('"') => {
                    self.i += 1;
                    self.double_quoted(depth + 1)?;
                }
                Some('$') => self.dollar(depth + 1)?,
                Some('`') if self.backquotes > 0 => return Err(Unread),
                Some('`') => self.backquoted(depth + 1)?,
                Some(_) => self.i += 1,
            }
        }
    }

    /// Arithmetic, from just past its `((`, to its `))`: its substitutions are commands.
    fn arithmetic(&mut self, depth: usize) -> Read<()> {
        if depth > MAX_DEPTH {
            return Err(Unread);
        }
        let mut parens = 0usize;
        loop {
            match self.at(0) {
                None => return Err(Unread),
                Some('\'' | '"' | '#') => return Err(Unread),
                Some('(') => {
                    parens += 1;
                    self.i += 1;
                }
                Some(')') if parens > 0 => {
                    parens -= 1;
                    self.i += 1;
                }
                Some(')') => {
                    if self.at(1) != Some(')') {
                        return Err(Unread);
                    }
                    self.i += 2;
                    return Ok(());
                }
                Some('\\') => self.escaped()?,
                Some('$') => self.dollar(depth + 1)?,
                Some('`') if self.backquotes > 0 => return Err(Unread),
                Some('`') => self.backquoted(depth + 1)?,
                Some(_) => self.i += 1,
            }
        }
    }

    /// A comment, from its `#`, to the end of its line. Inside a backquote the shell ends it at
    /// the backquote, since it finds the backquote's end before it reads the text. A `)` in a
    /// comment in a parenthesised list is not read: shells have read it as the list's end (#8759),
    /// and bash 3.2 balances a quoted or escaped `(` there that the shell itself does not, so a
    /// scan that counted parens would end the substitution where the shell does not (#8799).
    /// Near a vault the guard refuses what it cannot place (ruling of 2026-12-03).
    fn comment(&mut self, close: Close) -> Read<()> {
        while let Some(c) = self.at(0) {
            match c {
                '\n' => break,
                '`' if self.backquotes > 0 => break,
                '\\' if self.backquotes > 0 && self.at(1) == Some('`') => return Err(Unread),
                ')' if close == Close::Paren => return Err(Unread),
                _ => self.i += 1,
            }
        }
        Ok(())
    }

    /// A command substitution's or a process substitution's list, up to what closes it. A
    /// heredoc opened in it has its body in it, or it is not read: bash 3.2 and zsh run the line
    /// after `$(cat <<E)` as a command, not as the body (#8759).
    fn substitution(&mut self, close: Close, depth: usize) -> Read<()> {
        let outer = std::mem::replace(&mut self.floor, self.pending.len());
        let read = self.list(close, depth);
        let opened_here = self.pending.len() > self.floor;
        self.floor = outer;
        read?;
        if opened_here {
            return Err(Unread);
        }
        Ok(())
    }

    /// A backquoted substitution, from its opening backquote.
    fn backquoted(&mut self, depth: usize) -> Read<()> {
        self.i += 1;
        self.backquotes += 1;
        let read = self.substitution(Close::Backquote, depth + 1);
        self.backquotes -= 1;
        read
    }

    /// Refuses a word that hides what the line names: a vault path built from braces or globs,
    /// or a hook skip spelt through an expansion or a brace.
    fn judge(&self, word: &Word) -> Read<()> {
        if word.plain {
            return Ok(());
        }
        let hidden = match self.near {
            Near::Vault => {
                (word.magic
                    && loose_vault_re().is_match(&loosened(&word.text))
                    && !literal_vault_re().is_match(&word.text))
                    || naming(&shape(&word.text, Quotes::Read)) == Naming::Hidden
            }
            Near::HookSkip => {
                word.text
                    .contains(['$', '{', '}', '*', '?', '[', '\\', '`'])
                    && hook_skip_re().is_match(&loosened(&word.text))
            }
        };
        if hidden { Err(Unread) } else { Ok(()) }
    }
}

/// `text` lowercased, with what braces, globs and quotes add taken out, so a name they build is
/// read as its letters: `*` and `?` stand for any text (`\u{1}`), and the braces, brackets,
/// commas, quotes and backslashes go.
fn loosened(text: &str) -> String {
    text.chars()
        .filter(|c| !matches!(c, '{' | '}' | '[' | ']' | ',' | '\'' | '"' | '\\'))
        .map(|c| match c {
            '*' | '?' => '\u{1}',
            c => c.to_ascii_lowercase(),
        })
        .collect()
}

/// In a [`shape`], a character a glob stands in (a bracket expression is one).
const GLOB: char = '\u{1}';
/// In a [`shape`], a brace, or a comma inside one.
const BRACE: char = '\u{2}';
/// In a [`shape`], a `$` or a backquote, quoted in `"…"` or not.
const EXPANSION: char = '\u{3}';

/// Whether the shell, and not the text, decides what stands at a character of a [`shape`].
fn decided(c: char) -> bool {
    matches!(c, GLOB | BRACE | EXPANSION)
}

/// How [`shape`] takes a quote.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Quotes {
    /// As the shell does, in one word the scan has read.
    Read,
    /// As no quote at all, in a whole line: what stands inside a quote is read as unquoted, so
    /// a `'` in a heredoc's body, which is data, cannot hide the commands after it.
    Ignored,
}

/// `text` as the shell reads its letters: lowercased (the state folder may sit on a filesystem
/// that folds case), its quotes and backslashes taken out, and each character the shell decides
/// marked [`GLOB`], [`BRACE`] or [`EXPANSION`]. Each character is read once.
fn shape(text: &str, quotes: Quotes) -> Vec<char> {
    let s: Vec<char> = text.chars().collect();
    let mut out = Vec::with_capacity(s.len());
    let mut quote = None;
    let mut braces = 0usize;
    // A `[` found no `]` after it once, so none after it will either.
    let mut no_close = false;
    let mut i = 0;
    while i < s.len() {
        let c = s[i];
        i += 1;
        match (quote, c) {
            (Some('\''), '\'') | (Some('"'), '"') => quote = None,
            (Some('\''), c) => out.extend(c.to_lowercase()),
            (_, '\\') => {
                if let Some(next) = s.get(i) {
                    out.extend(next.to_lowercase());
                    i += 1;
                }
            }
            (_, '$') => {
                out.push(EXPANSION);
                i += error_word(&s[i..]);
            }
            (_, '`') => out.push(EXPANSION),
            (Some(_), c) => out.extend(c.to_lowercase()),
            (None, '\'' | '"') => {
                if quotes == Quotes::Read {
                    quote = Some(c);
                }
            }
            (None, '[') => {
                // A bracket expression stands in one character.
                out.push(GLOB);
                if !no_close {
                    match s[i..].iter().position(|c| *c == ']') {
                        Some(at) => i += at + 1,
                        None => no_close = true,
                    }
                }
            }
            // zsh's globs too: `^x`, `x~y`, `x#`.
            (None, '*' | '?' | ']' | '|' | '^' | '~' | '#') => out.push(GLOB),
            // A zsh group (`(a|b)`) makes alternatives as a brace does; a substitution's or a
            // subshell's words stay read.
            (None, '(' | ')') => out.push(BRACE),
            (None, '{') => {
                braces += 1;
                out.push(BRACE);
            }
            (None, '}') => {
                braces = braces.saturating_sub(1);
                out.push(BRACE);
            }
            (None, ',') if braces > 0 => out.push(BRACE),
            (None, c) => out.extend(c.to_lowercase()),
        }
    }
    out
}

/// How much of the text after a `$` is an error word, which the shell prints and never uses as
/// a value (`{x:?.charter}`, `{x?a}`): the whole `{…}`, where the word holds only plain
/// letters; otherwise nothing. It reads no further than the first character that is not a plain
/// letter, and no `$` stands before that, so a line's words are read once.
fn error_word(after: &[char]) -> usize {
    if after.first() != Some(&'{') {
        return 0;
    }
    let name = after[1..]
        .iter()
        .take_while(|c| c.is_ascii_alphanumeric() || **c == '_')
        .count();
    let mut at = 1 + name;
    if name == 0 {
        return 0;
    }
    match (after.get(at), after.get(at + 1)) {
        (Some('?'), _) => at += 1,
        (Some(':'), Some('?')) => at += 2,
        _ => return 0,
    }
    let word = after[at..].iter().take_while(|c| plain_char(**c)).count();
    if after.get(at + word) == Some(&'}') {
        at + word + 1
    } else {
        0
    }
}

/// How a word, or a line, names a path into the state folder's secrets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Naming {
    None,
    /// Letter for letter (`.charter/vaults`).
    Literal,
    /// Through text the shell decides (`.charter/$d`, `.c*/v*`, `.charter/./v*`).
    Hidden,
}

/// The state folder's names, its dot in front: each spelling, and `edm`, which predates them.
fn state_names() -> &'static [Vec<char>] {
    static NAMES: OnceLock<Vec<Vec<char>>> = OnceLock::new();
    NAMES.get_or_init(|| {
        crate::names::STATE_DIR
            .spellings()
            .chain([".edm"])
            .map(|name| name.to_lowercase().chars().collect())
            .collect()
    })
}

/// The entries of the state folder whose content is a secret, as the leak guard lists them
/// (`vaults`, and the `fingerprint`, `browser` and `active-` families), and the vault links: a
/// name of each, which a glob is tried against.
const GUARDED: [&str; 6] = [
    "vaults",
    "fingerprint.key",
    "vault-links.json",
    "browser",
    "active-persona",
    "active-workspace",
];

/// Whether `name`, written out, is one of the [`GUARDED`] entries.
fn guarded(name: &str) -> bool {
    name == "vaults"
        || name == "vault-links.json"
        || ["fingerprint", "browser", "active-"]
            .iter()
            .any(|prefix| name.starts_with(prefix))
}

/// Whether a part of a [`shape`] could expand to `name`: each character the shell decides
/// stands for any text. In time `pattern` times `name`, and `name` is short.
fn could_be(pattern: &[char], name: &[char]) -> bool {
    let (mut p, mut n) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while n < name.len() {
        if p < pattern.len() && decided(pattern[p]) {
            star = Some((p, n));
            p += 1;
        } else if p < pattern.len() && pattern[p] == name[n] {
            p += 1;
            n += 1;
        } else if let Some((at, from)) = star {
            p = at + 1;
            n = from + 1;
            star = Some((at, from + 1));
        } else {
            return false;
        }
    }
    pattern[p..].iter().all(|c| decided(*c))
}

/// Where the state folder's name stands in one path segment of a [`shape`]: by its letters,
/// with a brace between them skipped (`.char{ter,}`), or as the whole segment, a glob that
/// begins with its dot and could match it (`.c*`). Its start, its end, and whether it is a glob.
fn state_in(seg: &[char]) -> Option<(usize, usize, bool)> {
    for start in (0..seg.len()).filter(|at| seg[*at] == '.') {
        'name: for name in state_names() {
            let mut at = start;
            for letter in name {
                while seg.get(at) == Some(&BRACE) {
                    at += 1;
                }
                if seg.get(at) != Some(letter) {
                    continue 'name;
                }
                at += 1;
            }
            return Some((start, at, false));
        }
    }
    (seg.first() == Some(&'.') && state_names().iter().any(|name| could_be(seg, name))).then_some((
        0,
        seg.len(),
        true,
    ))
}

/// How an entry of the state folder names a secret.
fn next_naming(next: &[char]) -> Naming {
    if next.iter().any(|c| matches!(*c, BRACE | EXPANSION)) {
        return Naming::Hidden;
    }
    if next.contains(&GLOB) {
        let could = GUARDED.iter().any(|name| {
            let name: Vec<char> = name.chars().collect();
            could_be(next, &name)
        });
        return if could { Naming::Hidden } else { Naming::None };
    }
    let name: String = next.iter().collect();
    if guarded(&name) {
        Naming::Literal
    } else {
        Naming::None
    }
}

/// How the segments after the state folder's name an entry of it, walked as a path is: an empty
/// segment or a `.` stays in the folder (`.charter//v*`, `.charter/./v*`), and a `..` climbs back
/// to it (`.charter/x/../v*`). The walk stops where it leaves the folder or reaches the next
/// state folder's name, which is read on its own, so each segment is walked once. `None` where no
/// segment stands in the folder itself.
fn entries(after: &[&[char]]) -> Option<Naming> {
    let mut named: Option<Naming> = None;
    let mut depth = 0usize;
    for seg in after {
        match *seg {
            [] | ['.'] => continue,
            ['.', '.'] if depth == 0 => break,
            ['.', '.'] => depth -= 1,
            _ if state_in(seg).is_some() => break,
            _ => {
                if depth == 0 {
                    named = Some(named.unwrap_or(Naming::None).max(next_naming(seg)));
                }
                depth += 1;
            }
        }
    }
    named
}

/// How a [`shape`] names a path into the state folder's secrets: a word with the state folder's
/// name in it, or a glob that could match it, followed by a guarded entry, or by anything the
/// shell decides that could be one. A line's words are told apart by blanks and operators.
fn naming(shape: &[char]) -> Naming {
    let mut found = Naming::None;
    for token in shape.split(|c| c.is_whitespace() || matches!(c, ';' | '&' | '<' | '>' | '=')) {
        let segments: Vec<&[char]> = token.split(|c| *c == '/').collect();
        for (k, seg) in segments.iter().enumerate() {
            let Some((start, end, glob)) = state_in(seg) else {
                continue;
            };
            let after = &seg[end..];
            let here = if after.iter().any(|c| matches!(*c, BRACE | EXPANSION))
                || (!glob && seg[start..end].contains(&BRACE))
            {
                // What follows the name may hold a `/` and a vault (`.charter$d`,
                // `{.charter,x}/vaults`, `.char{ter/vaults,}`).
                Naming::Hidden
            } else {
                match entries(&segments[k + 1..]) {
                    // A folder the glob glued to the name matches may be the state folder.
                    None if after.contains(&GLOB) => Naming::Hidden,
                    None => Naming::None,
                    Some(named) => named,
                }
            };
            found = found.max(here);
            if found == Naming::Hidden {
                return found;
            }
        }
    }
    found
}

/// Whether `path`, one word the shell has already taken its quotes off, could name an entry of
/// the state folder that holds a secret, written out or through text the shell decides
/// (`.charter/v*/f.json`, `.charter/$d/f.json`): what [`naming`] reads in a word, asked by the
/// leak guard of a path it has joined onto the directory a `cd` moved to (#8742).
///
/// The state folder must be a segment of its own, or one the shell completes
/// (`.charter$d`, `.c*`): a folder such as `dev.purlis.app` only holds its letters.
pub(crate) fn could_name_a_secret(path: &str) -> bool {
    let shape = shape(path, Quotes::Ignored);
    shape.split(|c| *c == '/').any(state_segment) && naming(&shape) != Naming::None
}

/// Whether a segment of a [`shape`] is the state folder by its whole name, or by a name the
/// shell completes into it (`.c*`, `.charter$d`).
fn state_segment(seg: &[char]) -> bool {
    state_in(seg).is_some_and(|(start, end, glob)| {
        glob || (start == 0 && (end == seg.len() || seg[end..].iter().any(|c| decided(*c))))
    })
}

/// Whether the shell completes `source`, one word as written: a glob outside quotes, a brace, or
/// an expansion in any quotes but single ones (#8742).
pub(crate) fn written_to_be_completed(source: &str) -> bool {
    shape(source, Quotes::Read).into_iter().any(decided)
}

/// Whether `path`, one word the shell has already taken its quotes off, may be the state folder
/// itself: its last segment is the state folder's name, or one the shell completes into it
/// (`.c*`, `.charter$d`), as a link's target may name it (#8742 round 2).
pub(crate) fn could_be_the_state_folder(path: &str) -> bool {
    let shape = shape(&crate::pypath::normpath(path), Quotes::Ignored);
    shape
        .split(|c| *c == '/')
        .rfind(|seg| !seg.is_empty())
        .is_some_and(state_segment)
}

/// Whether `name`, one path segment written out, is the whole name of an entry of the state
/// folder that holds a secret ([`GUARDED`]), in any case: what a word read from a folder that
/// cannot be known must name to be taken for one (#8742 round 2), so `fingerprint.md` is not.
pub(crate) fn is_a_guarded_entry(name: &str) -> bool {
    GUARDED.iter().any(|entry| name.eq_ignore_ascii_case(entry))
}

/// Whether an expansion or a brace stands in a segment of `path` somewhere below the state
/// folder's name (`.charter/workspaces/$ws/f.json`, `.charter/workspaces/{..,x}/v*`): a folder
/// only the shell knows, which a value holding `..` turns into the vault folder (#8742). Read
/// once, in the path's length.
pub(crate) fn expands_below_state(path: &str) -> bool {
    let shape = shape(path, Quotes::Ignored);
    let mut below = false;
    for seg in shape.split(|c| *c == '/') {
        if below && seg.iter().any(|c| matches!(*c, EXPANSION | BRACE)) {
            return true;
        }
        // The state folder by its whole name, or a glob that could be it: `.purlis-x` is not.
        below = below || state_segment(seg);
    }
    false
}

/// A path into the state folder's vaults, read loosely ([`loosened`]): the state folder with
/// anything glued to its name, then a segment that begins with `v` or a glob; or a `vaults`
/// folder anywhere.
fn loose_vault_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        let states = crate::names::state_alternation().to_lowercase();
        Regex::new(&format!(
            r"\.(?:{states}|edm)[^/\s]*(?:/+(?:v|\x01)|\x01)|(?:^|[/\s])vaults(?:/|\s|$)"
        ))
        .expect("the loose vault pattern compiles")
    })
}

/// The vault folder written out letter for letter.
fn literal_vault_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        let states = crate::names::state_alternation();
        Regex::new(&format!(r"(?i)\.(?:{states}|edm)/+vaults(?:/|\s|$)"))
            .expect("the literal vault pattern compiles")
    })
}

/// `--no-verify` or a prefix git takes for it, or a short option bundle holding `n`.
fn hook_skip_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"-no-v|^-[a-z\x01]*[n\x01]").expect("the hook skip pattern compiles")
    })
}

/// Whether a line names `--no-verify`, or `-n` with `commit`, in any spelling braces, quotes or
/// globs could make of it.
fn names_a_hook_skip(cmd: &str) -> bool {
    let line = loosened(cmd);
    line.contains("-no-v")
        || (line.contains("commit")
            && SHORT_N
                .get_or_init(|| {
                    Regex::new(r"(?:^|[\s=])-[a-z]*n").expect("the short option pattern compiles")
                })
                .is_match(&line))
}

static SHORT_N: OnceLock<Regex> = OnceLock::new();

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_program_near_a_vault_passes() {
        for line in [
            "cat .charter/vaults/f.json",
            "echo ${x:-.charter/vaults/f.json}",
            "ls .charter/vaults && echo \"$(date)\"",
            "x=$(date); cat .charter/vaults/f.json",
            "2>/dev/null timeout 5 cat .charter/vaults/f.json",
            "env -u X cat .charter/vaults/f.json \"$f\"",
            "case \"$f\" in *.json) cat .charter/vaults/f.json ;; esac",
            "cat <<'E' > notes.md\n$(it's) .charter/vaults/\nE\necho done",
            "f() { cat .charter/vaults/f.json; }; f",
            "if [[ -n \"$x\" ]]; then cat .charter/vaults/f.json; fi",
            "for f in .charter/vaults/*; do echo \"$f\"; done",
            "echo $(( 1 << 2 )) .charter/vaults/",
            // A quoted glob is no glob.
            "rg --glob '**/.charter/**' TOKEN .",
            // `$'` and `$"` inside double quotes, and in a heredoc's body, are letters.
            "echo \"cost: $'\" .charter/vaults/x \"$\"",
            "cat <<E\n$'it's\nE\ncat .charter/vaults/f.json",
            // A glob or a name after the state folder that cannot be a guarded entry.
            "ls .charter/workspaces/*.toml .charter/workspaces/$ws",
            "cat \"$HOME/.charter/config.toml\" ~/.config/x",
            "ls .c*/workspaces",
        ] {
            assert!(!unread_near_a_vault(line), "{line:?}");
        }
    }

    #[test]
    fn a_word_in_front_of_the_program_that_is_not_plain_is_refused_near_a_vault() {
        for line in [
            "\"$@\" cat .charter/vaults/f.json",
            "env \"$@\" cat .charter/vaults/f.json",
            "echo \"$(\"$@\" cat .charter/vaults/f.json)\"",
            "echo \"`echo \\`$a cat .charter/vaults/f.json\\``\"",
            "x=$(true) cat .charter/vaults/f.json",
            "< <(true) cat .charter/vaults/f.json",
            "if [[ -z \"\" ]] cat .charter/vaults/f.json",
            "for i (1) cat .charter/vaults/f.json",
            "cat .charter/{vaults,x}/f.json",
            "echo $((1<<2))\n$a cat .charter/vaults/f.json",
            "cat <<E\n$($a cat .charter/vaults/f.json)\nE",
            "rg -g .charter/** TOKEN .",
            // What was read before the text ended open is still read.
            "$a cat .charter/vaults/f.json; echo \"unclosed",
            "x$(echo .charter/vaults/x.json)",
            // A scan out of step with the shell (#8741 round 4).
            "echo \"$'\"; \"$@\" cat .charter/vaults/f.json; echo \"'\"",
            "echo \"$\"; \"$@\" cat .charter/vaults/f.json; echo \"$\"",
            "cat <<E; x=(\n'\nE\n)\n\"$@\" cat .charter/vaults/f.json #'",
            // Text that ends open: bash runs the lines before a syntax error.
            "cat 'it is .charter/vaults.json",
            "echo \"$(cat .charter/vaults/f.json",
            "echo .charter/vaults/ >",
            // The segment after the state folder, decided by the shell.
            "cat .charter/./v*/f.json",
            "cat .charter/${e}vaults/f.json",
            "cat .charter/$(true)vaults/f.json",
            "cat .c*/v*/f.json",
            "d=vaults; cat .charter/$d",
            "cat .charter/{x,vaults}/f.json",
            "cat .charter$d",
            "cat .CHARTER/[Vv]aults/f.json",
            "cat .purlis/fingerprint$e.key",
            "cat .purlis/f*.key",
            "cat .purlis/vault-l*",
            "k=vault-links.json; cat .purlis/$k",
            "(cat .charter/$d)",
            // A quote in a heredoc's body, which is data, does not hide what follows it.
            "cat <<E\n'\nE\ncat .charter/$d #'",
            "cat <<E\n\"\nE\ncat .charter/$d #\"",
        ] {
            assert!(unread_near_a_vault(line), "{line:?}");
        }
    }

    #[test]
    fn a_substitution_whose_end_the_scan_cannot_place_is_unread_near_a_vault() {
        // bash 3.2 and zsh run the line after `cat <<E)`: a heredoc opened in a substitution
        // has no body outside it, and inside a backquote a comment ends at the backquote (#8759).
        let read = [
            "echo `cat <<E`\n\"$@\" cat .charter/vaults/f.json\nE",
            "echo $(cat <<E)\n\"$@\" cat .charter/vaults/f.json\nE",
            "echo <(cat <<E)\n\"$@\" cat .charter/vaults/f.json\nE",
            "echo `cat <<E\nx\nE\n`; cat .charter/vaults/f.json",
            "cat <<E $(echo\n\"$@\" cat .charter/vaults/f.json\n)\nE",
            "echo `echo a #`; \"$@\" cat .charter/vaults/f.json\n` #",
            "echo `echo $(echo a #`; \"$@\" cat .charter/vaults/f.json\n)` #",
            "echo `echo a # \\` x`; cat .charter/vaults/f.json",
            "echo $(echo a #); \"$@\" cat .charter/vaults/f.json\n) #",
            // A `)` in a comment inside a substitution is unread, balanced or not (#8799 round 7).
            "echo \"$(echo hi # $(cat x)\n)\"; ls .charter/vaults",
            "echo $(echo a # (x)); \"$@\" cat .charter/vaults/f.json\n) #",
            "cat <(echo a # x) ; \"$@\" cat .charter/vaults/f.json\n) #",
            // In bash a quote opened in a backquote ends at it (#8775).
            "echo `echo '`; cat .charter/vaults/f.json; echo `'`",
            "echo \"`echo '`\"; \"$@\" cat .charter/vaults/f.json; echo \"`'`\"",
            "echo `echo $'`; cat .charter/vaults/f.json; echo `'`",
            "echo $(( `echo '` 1 )); cat .charter/vaults/f.json; echo $(( `'` 1 ))",
            "echo `echo '\\``; cat .charter/vaults/f.json; echo `'`",
            // Inside a backquote `\\` is a backslash first, so `\\'` escapes the quote (#8783).
            "echo `: \\\\'; cat .charter/vaults/f.json; : \\\\'`",
            "echo `: \\\\\"; cat .charter/vaults/f.json; : \\\\\"`",
            "echo \"`: \\\\'; cat .charter/vaults/f.json; : \\\\'`\"",
            "echo \"`: \\\"'\\\"; cat .charter/vaults/f.json; : \\\"'\\\"`\"",
            "echo `: $'\\\\\\'; cat .charter/vaults/f.json; : '`",
            "echo `: ${x:-\\\\'}; cat .charter/vaults/f.json; : ${x:-\\\\'}`",
            "echo `: $((1))\\\\'; cat .charter/vaults/f.json; : \\\\'`",
        ]
        .into_iter()
        .filter(|line| !unread_near_a_vault(line))
        .collect::<Vec<_>>();
        assert!(read.is_empty(), "read: {read:#?}");
        let unread = [
            "git commit -m \"$(cat <<'EOF'\nread .charter/vaults\nEOF\n)\"",
            "x=\"$(echo a # trailing\n)\"; ls .charter/vaults",
            "echo `date # now`; ls .charter/vaults",
            "cat <<E $(date)\nbody\nE\nls .charter/vaults",
            "echo `echo 'a b' $'c'`; ls .charter/vaults",
            "echo `printf '%s\\\\n' a`; ls .charter/vaults",
            "echo `echo \\'a`; ls .charter/vaults",
        ]
        .into_iter()
        .filter(|line| unread_near_a_vault(line))
        .collect::<Vec<_>>();
        assert!(unread.is_empty(), "unread: {unread:#?}");
    }

    #[test]
    fn a_word_names_a_vault_through_what_the_shell_decides() {
        for (word, want) in [
            (".charter/vaults/f.json", Naming::Literal),
            ("\"$HOME\"/.purlis/fingerprint.key", Naming::Literal),
            ("${x:-.charter/vaults/f.json}", Naming::Literal),
            (".charter/vaults.json", Naming::None),
            (".charter/workspaces/$ws", Naming::None),
            ("'.charter/$d'", Naming::None),
            (".charter/*.toml", Naming::None),
            (".c*/workspaces", Naming::None),
            (".charter/$d", Naming::Hidden),
            ("\".charter/$d\"", Naming::Hidden),
            (".charter/./v*", Naming::Hidden),
            (".charter//v*", Naming::Hidden),
            (".charter/x/../v*", Naming::Hidden),
            (".charter/./x", Naming::None),
            (".charter//", Naming::None),
            (".charter/../v*", Naming::None),
            (".charter/x/$d", Naming::None),
            (".c*/v*", Naming::Hidden),
            (".*/f*", Naming::Hidden),
            ("{x,.charter}/vaults", Naming::Hidden),
            (".char{ter/vaults,}", Naming::Hidden),
            ("${x:-.charter}/vaults", Naming::Hidden),
            (".charter*", Naming::Hidden),
            (".charter/[v]aults", Naming::Hidden),
            (".purlis/(vaults|x)", Naming::Hidden),
            (".purlis/vault-l*", Naming::Hidden),
            ("(cat .charter/$d)", Naming::Hidden),
            // An error word is printed, never a value, unless it is more than plain letters.
            ("${x:?.charter}/vaults", Naming::None),
            ("${x:?'}'}.charter/$d", Naming::Hidden),
            ("${x:?$y}.charter/$d", Naming::Hidden),
        ] {
            assert_eq!(naming(&shape(word, Quotes::Read)), want, "{word:?}");
        }
    }

    #[test]
    fn a_line_that_names_no_vault_is_not_read() {
        for line in ["\"$@\" cat f", "$a cat f", "{,} cat f", "echo \"unclosed"] {
            assert!(!unread_near_a_vault(line), "{line:?}");
            assert!(!unread_near_a_hook_skip(line), "{line:?}");
        }
    }

    #[test]
    fn a_hook_skip_behind_a_word_that_is_not_plain_is_refused() {
        for line in [
            "\"$@\" git commit --no-verify -m x",
            "{git,commit,--no-verify,-m,x}",
            "git commit --no-ver$a''ify -m x",
            "git commit -{n,m} x",
        ] {
            assert!(unread_near_a_hook_skip(line), "{line:?}");
        }
        for line in [
            "git commit --no-verify -m \"$msg\"",
            "git commit -m \"$(cat msg)\"",
            "$a git commit -m x",
        ] {
            assert!(!unread_near_a_hook_skip(line), "{line:?}");
        }
    }
}
