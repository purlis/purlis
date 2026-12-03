// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Fail closed near a vault path or a hook skip** (#8738 round 3).
//!
//! The leak arm and the hook-skip arm read a line through readers of each form a word in front
//! of the program can take: an expansion that may give nothing (`$a cat <vault>`), a
//! redirection, an assignment, a wrapper, a brace expansion. Every round of review found
//! another form with a twin those readers pass and a real shell runs (`"$@" cat <vault>`,
//! `env$a cat`, `{,} cat`, `a[$i]=1 cat`, `< <(true) cat`, nested escaped backquotes). A
//! reader per form will always leave one.
//!
//! So behind them stands one rule that does not depend on the form. **Where a line names a
//! vault path, or `--no-verify` or `-n` with `commit`, each simple command in it must have a
//! program word that is plain text, and every word in front of it must be plain too**: no `$`,
//! quote, backslash, brace, glob, process substitution, array subscript or line continuation.
//! That covers assignments, redirections and wrappers. A line where that does not hold, or that
//! this cannot read to its end, is refused as unreadable. The per-form readers still run first
//! and still name what they find; this is the backstop.
//!
//! A vault path also counts as named when it is built from braces or globs over the vault
//! folder's name (`.charter/{vaults,x}`, `.charter/vault*`, `.purlis/v?ults`), and such a word
//! is refused wherever it stands, since what it opens cannot be read from the text.
//!
//! The scan reads each character of the line once (substitutions, quotes, heredoc bodies and
//! all), and the words in front of one program are placed once ([`shellwrap::split_env_chdir`]),
//! so its time is in proportion to the line. `eval` and a shell handed a string are not read
//! here (#8627).

use std::sync::OnceLock;

use regex::Regex;

use crate::shellwrap;

/// Whether `cmd` names a vault path and runs a command this cannot show to be plain: a program
/// word, or a word in front of it, that is not plain text, a part of the line that cannot be
/// read, or a vault path built from braces or globs.
pub fn unread_near_a_vault(cmd: &str) -> bool {
    loose_vault_re().is_match(&loosened(cmd)) && Scan::run(cmd, Near::Vault).is_err()
}

/// Whether `cmd` names `--no-verify`, or `-n` with `commit`, and runs a command this cannot
/// show to be plain, as [`unread_near_a_vault`] does for a vault path.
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
    /// The text ended inside a quote, a substitution or a redirection: a syntax error, after
    /// which the shell runs nothing.
    ended_open: bool,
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
            ended_open: false,
        };
        match scan.list(Close::End, 0) {
            // What was read before the text ended was read; what the shell cannot parse it
            // does not run.
            Err(Unread) if scan.ended_open => Ok(()),
            read => read,
        }
    }

    /// The text ends where something is still open: unread, and noted, where it is the line's
    /// own end and not a heredoc body's.
    fn open_end(&mut self) -> Unread {
        if self.end == self.s.len() {
            self.ended_open = true;
        }
        Unread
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
                    Close::End => cmd.finish().map_err(|_| self.open_end()),
                    _ => Err(self.open_end()),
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
                '#' => {
                    while self.at(0).is_some_and(|c| c != '\n') {
                        self.i += 1;
                    }
                }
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
        loop {
            let Some(c) = self.at(0) else { break };
            let next = self.at(1);
            let first = self.i == start;
            match c {
                ' ' | '\t' | '\n' | ';' | '&' | '|' | ')' => break,
                '<' | '>' if first && next == Some('(') => {
                    plain = false;
                    self.i += 2;
                    self.list(Close::Paren, depth + 1)?;
                }
                '<' | '>' => break,
                '=' if first && next == Some('(') => {
                    // zsh's `=(…)`, a file holding what the command writes.
                    plain = false;
                    self.i += 2;
                    self.list(Close::Paren, depth + 1)?;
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
                    while self.at(0).is_some_and(|c| c != '\'') {
                        self.i += 1;
                    }
                    if self.at(0).is_none() {
                        return Err(self.open_end());
                    }
                    self.i += 1;
                }
                '"' => {
                    plain = false;
                    self.i += 1;
                    self.double_quoted(depth + 1)?;
                }
                '\\' => {
                    plain = false;
                    if next == Some('`') && self.backquotes > 0 {
                        // A backquote inside a backquoted substitution: one nested in it.
                        return Err(Unread);
                    }
                    self.i += 2;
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
            return Err(self.open_end());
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
                None => return Err(self.open_end()),
                Some(')') => {
                    self.i += 1;
                    return Ok(());
                }
                Some(' ' | '\t' | '\n') => self.i += 1,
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
                None => return Err(self.open_end()),
                Some('"') => {
                    self.i += 1;
                    return Ok(());
                }
                Some('\\') => {
                    if self.at(1) == Some('`') && self.backquotes > 0 {
                        return Err(Unread);
                    }
                    self.i += 2;
                }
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
                self.list(Close::Paren, depth + 1)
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
                loop {
                    match self.at(0) {
                        None => return Err(self.open_end()),
                        Some('\'') => {
                            self.i += 1;
                            return Ok(());
                        }
                        Some('\\') => self.i += 2,
                        Some(_) => self.i += 1,
                    }
                }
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

    /// A `${…}` or a `$[…]`, from just past its opening: its substitutions are commands. A
    /// single quote in it is read differently in and out of double quotes, so it is not read.
    fn enclosed(&mut self, open: char, close: char, depth: usize) -> Read<()> {
        let mut nested = 1usize;
        loop {
            match self.at(0) {
                None => return Err(self.open_end()),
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
                Some('\\') => {
                    if self.at(1) == Some('`') && self.backquotes > 0 {
                        return Err(Unread);
                    }
                    self.i += 2;
                }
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
                None => return Err(self.open_end()),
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
                Some('\\') => self.i += 2,
                Some('$') => self.dollar(depth + 1)?,
                Some('`') if self.backquotes > 0 => return Err(Unread),
                Some('`') => self.backquoted(depth + 1)?,
                Some(_) => self.i += 1,
            }
        }
    }

    /// A backquoted substitution, from its opening backquote.
    fn backquoted(&mut self, depth: usize) -> Read<()> {
        self.i += 1;
        self.backquotes += 1;
        let read = self.list(Close::Backquote, depth + 1);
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
                word.magic
                    && loose_vault_re().is_match(&loosened(&word.text))
                    && !literal_vault_re().is_match(&word.text)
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
            // Text that ends open is a syntax error, and the shell runs none of the line.
            "cat 'it is .charter/vaults.json",
            "echo \"$(cat .charter/vaults/f.json",
            "echo .charter/vaults/ >",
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
        ] {
            assert!(unread_near_a_vault(line), "{line:?}");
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
