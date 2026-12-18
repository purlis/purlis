// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Where a command line's command substitutions open and close, read with enough of the shell's
//! grammar that a quote, a comment, a heredoc body or a `case` pattern inside one does not end
//! it early (#1412).
//!
//! [`crate::shellseg`] reads a command line into the segments a shell runs, and it takes a
//! `"$( … )"` for one quoted word. The command inside still runs. So a guard that must see every
//! command a shell runs asks this module for the substitutions' text and reads each one again:
//! the leak guard reads every one ([`Scan::substitutions`]) from each directory the shell could
//! stand in, and the consent and operator-rule backstops read every one at every depth
//! ([`every_substitution`], #1417), so the grammar is fixed in one place.
//!
//! One pass over the text with a stack of the contexts it is in, so the cost grows with the text
//! and never with how deep the substitutions nest or how many are left open.

use crate::guardcaps;
use crate::shellseg;

/// What [`every_substitution`] read: the text of every command substitution a shell runs, at
/// every depth, and whether it stopped at a bound.
pub(crate) struct Inward {
    /// Each substitution's text as the shell runs it ([`Scan::substitutions`]), and read as
    /// commands ([`Scan::as_commands`]: a `case` pattern's `)` ends a command), outermost
    /// first; one nested in another is listed after it, apart. Each distinct text is scanned
    /// and listed once.
    pub(crate) texts: Vec<String>,
    /// The walk reached past a bound ([`guardcaps::MAX_NESTING`] deep, or more text than
    /// [`read_budget`] allows), so it is not a reading anyone may decide on. It has been
    /// reported to [`shellseg::too_deep_within`] as well.
    pub(crate) too_big: bool,
}

/// How many characters of substitutions a guard reads as commands, per character of the
/// command: a substitution nested in another is read once at each depth.
const READ_PER_CHARACTER: usize = 4;

/// …and at least, so a short command is read all the way in.
const READ_AT_LEAST: usize = 64 * 1024;

/// How much substitution text a guard reads for a command `len` characters long.
pub(crate) fn read_budget(len: usize) -> usize {
    len.saturating_mul(READ_PER_CHARACTER).max(READ_AT_LEAST)
}

/// Every command substitution a shell runs in `text`, at every depth, wherever it opens
/// ([`Scan::substitutions`]: unquoted, in double quotes, in a `${ … }`, a backtick or an
/// expanding heredoc body), the one reading the consent and operator-rule backstops share with
/// the leak guard (#1417).
///
/// **Bounded, and fails closed past a bound**: more than [`guardcaps::MAX_NESTING`] deep, or
/// more text than [`read_budget`] of `text`'s length, and the walk stops with
/// [`Inward::too_big`] set and the bound reported to [`shellseg::too_deep_within`], so the
/// caller refuses the call as too big to check.
pub(crate) fn every_substitution(text: &str) -> Inward {
    let mut budget = read_budget(text.len());
    let mut out = Inward {
        texts: Vec::new(),
        too_big: false,
    };
    // Depth first, each text with how deep it sits. A text read once is not read again: its
    // reading, and the substitutions in it, are the same wherever it sits.
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut todo: Vec<(String, usize)> = vec![(text.to_owned(), 0)];
    while let Some((text, depth)) = todo.pop() {
        if depth > 0 && !seen.insert(text.clone()) {
            continue;
        }
        let scanned = scan(&text, true);
        if depth > 0 {
            out.texts.push(match &scanned {
                Some(scan) => scan.as_commands(false),
                None => text,
            });
        }
        let Some(scan) = scanned else {
            continue;
        };
        let inner = scan.substitutions();
        if inner.is_empty() {
            continue;
        }
        let cost: usize = inner.iter().map(String::len).sum();
        if depth >= guardcaps::MAX_NESTING || cost > budget {
            shellseg::met_a_string_too_deep();
            out.too_big = true;
            return out;
        }
        budget -= cost;
        for body in inner.into_iter().rev() {
            todo.push((body, depth + 1));
        }
    }
    out
}

/// [`Scan::in_double_quotes`] of `text`, for a walk of its segments: the substitutions in double
/// quotes that it has to read as lines of their own (#9253). Empty for a text with none, read at
/// the cost of a search for a quote where it has no substitution at all.
pub(crate) fn in_double_quotes(text: &str) -> InQuotes {
    in_double_quotes_at(text, 0)
}

fn in_double_quotes_at(text: &str, depth: usize) -> InQuotes {
    // A substitution glued to a single-quoted word is read apart too, and one in a word an
    // escape stands earlier in.
    if !text.contains(['"', '\'', '\\']) {
        return InQuotes::default();
    }
    scan(text, true)
        .map(|scan| scan.in_double_quotes(depth))
        .unwrap_or_default()
}

/// What [`in_double_quotes`] finds in a text.
#[derive(Default, Debug, PartialEq, Eq)]
pub(crate) struct InQuotes {
    /// The bodies a walk of the segments reads as lines of their own.
    pub(crate) bodies: Vec<String>,
    /// Whether the text holds what the scanner cannot read to its end: a substitution, a quote,
    /// a heredoc body or a `case` left open, or backticks nested past [`guardcaps::MAX_NESTING`].
    /// What a shell runs of such a text is not known here, so a guard of a program the text
    /// names reads it as unread, failing closed (#9265).
    pub(crate) unread: bool,
    /// Whether that is because something in the text is left open, so where the text ends is
    /// not known, rather than nested too deep.
    pub(crate) left_open: bool,
}

/// `scripts`, the scripts heredocs in a text hand a shell, without each one that a body in
/// `quoted` hands a shell itself: reading that body as a line reads the script again, so it is
/// read there alone, once at each level of nesting rather than twice (#9265).
pub(crate) fn not_read_in(scripts: Vec<String>, quoted: &[String]) -> Vec<String> {
    if scripts.is_empty() || !quoted.iter().any(|body| body.contains("<<")) {
        return scripts;
    }
    let inside: std::collections::HashSet<String> = quoted
        .iter()
        .filter(|body| body.contains("<<"))
        .flat_map(|body| crate::heredoc::scripts_a_shell_reads(body))
        .collect();
    scripts
        .into_iter()
        .filter(|script| !inside.contains(script))
        .collect()
}

/// `text` read once, as a shell reads it, for what a guard needs beside its segments
/// ([`scan`]).
pub(crate) struct Scan {
    chars: Vec<char>,
    found: Closes,
}

/// [`Scan`] of `text` as written, heredoc bodies included: a body whose delimiter is quoted is
/// text, and one whose delimiter is not runs its substitutions, whichever program reads it.
/// `None` for a text with no substitution, no `case` and no heredoc in it, which a [`Scan`]
/// has nothing to say about: most commands, read at no cost. `heredocs` says whether a heredoc
/// alone is reason to read the text.
pub(crate) fn scan(text: &str, heredocs: bool) -> Option<Scan> {
    // A backslash-newline is read first: the shell takes it out before it looks for a `$(`, a
    // `case` or a `<<`, so `$\` and a newline and `(` open a substitution as `$(` does.
    let worth = text.contains("$(")
        || text.contains("\\\n")
        || text.contains('`')
        || text.contains("case")
        || (heredocs && text.contains("<<"));
    if !worth {
        return None;
    }
    let chars: Vec<char> = text.chars().collect();
    let found = closes(&chars);
    Some(Scan { chars, found })
}

impl Scan {
    /// The text of every command substitution a shell runs, outermost first, wherever it
    /// opens: unquoted, inside double quotes, inside a `${ … }`, a backtick's body or a heredoc
    /// body whose delimiter is unquoted. A substitution inside another is not listed apart,
    /// since it is in the outer one's text. A backtick's body is given as the shell runs it,
    /// with its escaping backslashes taken off ([`Opened::Tick`]). One left open runs to the
    /// end of the text, which a shell refuses to run at all.
    pub(crate) fn substitutions(&self) -> Vec<String> {
        self.substitutions_at()
            .into_iter()
            .map(|(_, text)| text)
            .collect()
    }

    /// [`Scan::substitutions`], each with the character offset its body starts at: just past
    /// its `$(` or its backtick.
    pub(crate) fn substitutions_at(&self) -> Vec<(usize, String)> {
        let mut out = Vec::new();
        let mut taken_to = 0usize;
        for &(from, opened) in &self.found.all {
            if from < taken_to {
                continue; // inside a body already taken
            }
            let to = self.end_of(from);
            out.push((from, self.body(from, to, opened)));
            taken_to = to + 1;
        }
        out
    }

    /// The text of each command substitution that opens inside double quotes, directly or in a
    /// `${ … }` that stands in them, as the shell runs it, and that no other such substitution
    /// holds (#9253). [`shellseg`] takes an unquoted one apart into segments of its own, so a
    /// walk of the segments reads its commands where they run; it keeps one in double quotes
    /// inside its word, though the quotes change only how what it prints is split, and the
    /// commands inside it run all the same. These are the ones a walk of the segments has to
    /// read again: one held by an unquoted substitution among them, since that one's segments
    /// keep it in a word too, and none held by another of them, which is read when the one
    /// holding it is. One left open is not listed, nor any it holds.
    pub(crate) fn in_double_quotes(&self, depth: usize) -> InQuotes {
        let mut out = InQuotes {
            bodies: Vec::new(),
            unread: self.found.unclosed,
            left_open: self.found.unclosed,
        };
        // The substitutions open around the one at hand: where each closes, and how the one at
        // hand stands for being in them. Each is pushed and popped once.
        let mut open: Vec<(usize, Around)> = Vec::new();
        for &(from, opened) in &self.found.all {
            let to = self.end_of(from);
            while open.last().is_some_and(|&(end, _)| end < from) {
                open.pop();
            }
            let around = open.last().map_or(Around::Nothing, |&(_, around)| around);
            let quoted = around == Around::QuotedArithmetic || self.found.in_quotes.contains(&from);
            let stands = match around {
                Around::Read => Around::Read,
                // An unquoted backtick's body is read for none of what it holds: a backslash
                // escapes in it, so its `"$( … )"` is found only once its body is unescaped and
                // read again as a text of its own (#9265).
                _ if !quoted => {
                    if let Opened::Tick { .. } = opened
                        && self.found.closes.contains_key(&from)
                    {
                        self.tick_body_read(from, to, opened, depth, &mut out);
                    }
                    Around::Nothing
                }
                // `"$(( … ))"` is arithmetic, which runs no command, but the substitutions in it
                // run, and stand in the quoted word as it does.
                _ if opened == Opened::Dollar && self.arithmetic(from, to) => {
                    Around::QuotedArithmetic
                }
                // One left open runs nothing: a shell refuses the whole text. Reading it would
                // read the rest of the text again at each one nested in it.
                _ => {
                    if self.found.closes.contains_key(&from) {
                        out.bodies.push(self.body(from, to, opened));
                    }
                    Around::Read
                }
            };
            open.push((to, stands));
        }
        self.escaped_read(depth, &mut out);
        out
    }

    /// Whether a word of the text names a program that runs a string or the words it is handed:
    /// a shell, `eval` or a wrapper. Only such a program runs an escaped `\$(` as a substitution.
    fn names_a_runner(&self) -> bool {
        self.chars
            .split(|c| c.is_whitespace() || ";&|()\"'`$".contains(*c))
            .any(|word| {
                let word: String = word.iter().collect();
                let name = crate::shellwrap::basename(&word);
                name == "eval"
                    || crate::shellwrap::is_string_shell(name)
                    || crate::shellwrap::is_wrapper(name)
            })
    }

    /// A string in double quotes is handed to a shell as a script with its `\$(` and
    /// `` \` `` unescaped (`sh -c "echo \"\$(a)\""` runs `echo "$(a)"`), and the segments'
    /// words keep those backslashes. The text is read again with them taken off, for the
    /// substitutions in double quotes that reading holds, into `out`: a string the shell only
    /// prints is read as one it may run, failing closed (#9265).
    fn escaped_read(&self, depth: usize, out: &mut InQuotes) {
        if self.found.escaped_openers.is_empty() || !self.names_a_runner() {
            return;
        }
        if depth >= guardcaps::MAX_NESTING {
            out.unread = true;
            return;
        }
        let unescaped: String = self
            .chars
            .iter()
            .enumerate()
            .filter(|(j, _)| self.found.escaped_openers.binary_search(j).is_err())
            .map(|(_, c)| c)
            .collect();
        let inner = in_double_quotes_at(&unescaped, depth + 1);
        out.unread |= inner.unread;
        out.left_open |= inner.left_open;
        let known: std::collections::HashSet<String> = out.bodies.iter().cloned().collect();
        out.bodies.extend(
            inner
                .bodies
                .into_iter()
                .filter(|body| !known.contains(body)),
        );
    }

    /// Reads the body of the unquoted backtick from `from` to `to` again as a text of its own,
    /// for the substitutions in double quotes it holds, into `out`.
    fn tick_body_read(
        &self,
        from: usize,
        to: usize,
        opened: Opened,
        depth: usize,
        out: &mut InQuotes,
    ) {
        if depth >= guardcaps::MAX_NESTING {
            out.unread = true;
            return;
        }
        let inner = in_double_quotes_at(&self.body(from, to, opened), depth + 1);
        out.unread |= inner.unread;
        out.left_open |= inner.left_open;
        out.bodies.extend(inner.bodies);
    }

    /// Whether the `$(` whose body runs from `from` to `to` opens an arithmetic expansion,
    /// `$(( … ))`, as the shells read one: its body opens with `(`, and the `)` that balances
    /// that one stands right before the `)` that closes it. `$((a) ; (b))` is a substitution
    /// that runs two subshells (#9265).
    fn arithmetic(&self, from: usize, to: usize) -> bool {
        to > from + 1 && self.chars[from] == '(' && arithmetic_body(&self.chars[from..to])
    }

    /// Where the substitution whose body starts at `from` closes: the end of the text for one
    /// left open.
    fn end_of(&self, from: usize) -> usize {
        self.found
            .closes
            .get(&from)
            .copied()
            .unwrap_or(self.chars.len())
            .max(from)
    }

    /// The body from `from` to `to`, as the shell runs it: its line continuations taken out, and
    /// a backtick's escaping backslashes ([`untick`]).
    fn body(&self, from: usize, to: usize, opened: Opened) -> String {
        let body: Vec<char> = (from..to)
            .filter(|&j| !self.found.gone[j])
            .map(|j| self.chars[j])
            .collect();
        match opened {
            Opened::Dollar => body.iter().collect(),
            Opened::Tick { quoted } => untick(&body, quoted),
        }
    }

    /// The text with its line continuations taken out where the shell takes them out, and each
    /// `case` pattern's closing `)` read as the `;` that ends a command, so
    /// a reader that knows no `case` sees the command after the pattern as a command of its
    /// own. With `blank_bodies`, every heredoc body and its delimiter's line are emptied too,
    /// their newlines kept: what a shell parses as commands around the bodies, whoever reads
    /// them, so a body's apostrophe cannot read as a quote that runs on over the commands after.
    pub(crate) fn as_commands(&self, blank_bodies: bool) -> String {
        let mut chars = self.chars.clone();
        for &k in &self.found.case_patterns {
            chars[k] = ';';
        }
        for &k in &self.found.case_opens {
            chars[k] = ' ';
        }
        if blank_bodies {
            for &(from, to) in &self.found.bodies {
                for c in &mut chars[from..to.min(self.chars.len())] {
                    if *c != '\n' {
                        *c = ' ';
                    }
                }
            }
        }
        // And the line continuations the shell takes out, taken out.
        chars
            .into_iter()
            .zip(&self.found.gone)
            .filter(|(_, gone)| !**gone)
            .map(|(c, _)| c)
            .collect()
    }

    /// Whether the text has a `case` pattern.
    pub(crate) fn has_case_patterns(&self) -> bool {
        !self.found.case_patterns.is_empty()
    }

    /// Whether the text has a heredoc body.
    pub(crate) fn has_heredoc_bodies(&self) -> bool {
        !self.found.bodies.is_empty()
    }
}

/// Whether `body`, which opens with `(`, closes that `(` with its last character and no sooner.
fn arithmetic_body(body: &[char]) -> bool {
    let mut depth = 0usize;
    for (j, &c) in body.iter().enumerate() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return j + 1 == body.len();
                }
            }
            _ => {}
        }
    }
    false
}

/// A backtick's body as the shell runs it: the backslash taken off `\$`, `` \` `` and `\\`,
/// and off `\"` inside double quotes, and kept everywhere else.
fn untick(body: &[char], quoted: bool) -> String {
    let mut out = String::with_capacity(body.len());
    let mut k = 0;
    while k < body.len() {
        let c = body[k];
        let next = body.get(k + 1).copied();
        let escaped = matches!(next, Some('$' | '`' | '\\')) || (quoted && next == Some('"'));
        if c == '\\' && escaped {
            out.push(body[k + 1]);
            k += 2;
        } else {
            out.push(c);
            k += 1;
        }
    }
    out
}

/// What [`closes`] finds: where each substitution closes, keyed by where its body starts.
#[derive(Default)]
struct Closes {
    closes: std::collections::HashMap<usize, usize>,
    /// Every substitution's body start in order, in whatever context it opens, with what kind
    /// of substitution it is.
    all: Vec<(usize, Opened)>,
    /// Whether the text ends with a substitution, a quote, a heredoc body or a `case` still
    /// open: one the scanner may have misread, which a shell would refuse or read otherwise.
    unclosed: bool,
    /// Where a backslash in double quotes escapes a substitution's opener, `\$(` or `` \` ``:
    /// text here, and a substitution in the script a shell is handed the string as (#9265).
    escaped_openers: Vec<usize>,
    /// The body starts of those that open inside double quotes, directly or in a `${ … }`
    /// that stands in them (#9253).
    in_quotes: std::collections::HashSet<usize>,
    /// Where each `case` pattern's closing `)` stands.
    case_patterns: Vec<usize>,
    /// Where each `case` pattern's optional opening `(` stands.
    case_opens: Vec<usize>,
    /// Each heredoc body read natively, from its first line to the end of its delimiter's line.
    bodies: Vec<(usize, usize)>,
    /// The characters of each line continuation the shell takes out (a backslash and its
    /// newline), outside single quotes, comments and a quoted heredoc's body.
    gone: Vec<bool>,
}

/// How a substitution [`closes`] found was opened.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Opened {
    /// `$( … )`.
    Dollar,
    /// A backtick, and whether it stands inside double quotes: a shell takes the backslash off
    /// `\$`, `` \` `` and `\\` in its body before it runs it, and off `\"` too in quotes.
    Tick { quoted: bool },
}

/// How a substitution [`Scan::in_double_quotes`] meets stands for the substitutions around it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Around {
    /// None around it is read apart, nor in double quotes.
    Nothing,
    /// One around it is read apart, so it is read when that one is.
    Read,
    /// It stands in an arithmetic expansion in double quotes, and in no substitution read apart.
    QuotedArithmetic,
}

/// A heredoc whose `<<` has been read and whose body starts on the next line.
#[derive(Clone)]
struct Pending {
    delim: Vec<char>,
    /// The delimiter carried no quoting, so the body's substitutions run.
    expands: bool,
    /// `<<-`: leading tabs are taken off each line, the delimiter's included.
    dash: bool,
}

/// A context the pass is inside.
enum Ctx {
    Single,
    /// `$' … '`, where a backslash escapes the next character, a `'` included.
    AnsiC,
    Double,
    /// A `${ … }`, and whether it stands inside double quotes, where a `'` is a plain character.
    Brace {
        quoted: bool,
    },
    /// A `$(` whose body starts here.
    Sub(usize),
    /// A plain `(` inside a command context.
    Group,
    /// A backtick whose body starts here.
    Tick(usize),
    /// A `case … esac`, where a pattern's `)` closes nothing, and where in it the pass is.
    Case(CasePart),
    /// A `#` comment, to the end of its line.
    Comment,
    /// A heredoc's body, and where it starts.
    Body(Pending, usize),
}

/// Where in a `case … esac` the pass is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum CasePart {
    /// The word before `in`.
    Head,
    /// Where a pattern stands: after `in`, `;;`, `;&` or `;;&`. A `(` here opens the pattern
    /// (POSIX's optional leading paren) and pushes nothing.
    Pattern,
    /// A branch's commands, after the pattern's `)`.
    Branch,
}

/// The shell's reserved words after which a command may follow at once.
const LEADS_A_COMMAND: [&str; 10] = [
    "then", "do", "else", "elif", "if", "while", "until", "!", "{", "time",
];

/// Where each command substitution in `chars` closes, keyed by where its body starts: the `)`
/// that balances a `$(`, or the backtick that ends one. Quotes are read as quotes, `$' … '` with
/// its escapes, a `'` inside a double-quoted `${ … }` as a plain character, a `#` comment to its
/// line's end, a `case` pattern's `)` as no close, and a heredoc body as a shell reads one: from
/// the line after its `<<` to its delimiter's line, at any depth, with its substitutions live
/// where the delimiter is unquoted. One left open has no entry.
fn closes(chars: &[char]) -> Closes {
    let mut out = Closes::default();
    let mut stack: Vec<Ctx> = Vec::new();
    // Heredocs whose `<<` is read and whose bodies start after the next newline, in order.
    let mut pending: std::collections::VecDeque<Pending> = std::collections::VecDeque::new();
    // In a command context: whether the next word is in command position.
    let mut command_position = true;
    // The character a backslash in a command context last escaped.
    let mut escaped_at = usize::MAX;
    // Whether the word the command context is in is not wholly bare before where the pass
    // stands: a backslash escaped a character of it (#9631), or a quote opened in it (#9778).
    // The segments keep a substitution in such a word as a word, so it is read apart.
    let mut not_bare = false;
    // `not_bare` of the word each open `$(` stands in, which goes on past its `)`.
    let mut outer_words: Vec<bool> = Vec::new();
    // Where the last substitution closed: the character after it goes on with its word.
    let mut sub_closed_at = usize::MAX;
    out.gone = vec![false; chars.len()];
    let mut k = 0;
    while k < chars.len() {
        if chars[k] == '\\' && chars.get(k + 1) == Some(&'\n') && splices(stack.last()) {
            out.gone[k] = true;
            out.gone[k + 1] = true;
            k += 2;
            continue;
        }
        let c = chars[k];
        // The character after this one, past any line continuation, and where it stands.
        let nj = past_continuations(chars, k + 1);
        let next = chars.get(nj).copied();
        match stack.last() {
            Some(Ctx::Single) => {
                if c == '\'' {
                    stack.pop();
                }
            }
            Some(Ctx::AnsiC) => match c {
                '\\' => k += 1,
                '\'' => {
                    stack.pop();
                }
                _ => {}
            },
            Some(Ctx::Comment) => {
                if c == '\n' {
                    // The newline ends the comment and is read again in the command context.
                    stack.pop();
                    continue;
                }
            }
            Some(Ctx::Tick(from)) => match c {
                '\\' => k += 1,
                '`' => {
                    out.closes.insert(*from, k);
                    stack.pop();
                }
                _ => {}
            },
            Some(Ctx::Body(body, started)) => {
                let started = *started;
                let line_end = (k..chars.len())
                    .find(|&j| chars[j] == '\n')
                    .unwrap_or(chars.len());
                if k == 0 || chars[k - 1] == '\n' {
                    let mut line = &chars[k..line_end];
                    if body.dash {
                        while line.first() == Some(&'\t') {
                            line = &line[1..];
                        }
                    }
                    if line == body.delim.as_slice() {
                        stack.pop();
                        out.bodies.push((started, line_end));
                        if let Some(more) = pending.pop_front() {
                            stack.push(Ctx::Body(more, line_end + 1));
                        }
                        k = line_end + 1;
                        continue;
                    }
                    if !body.expands {
                        k = line_end + 1;
                        continue;
                    }
                }
                match c {
                    '\\' => k += 1,
                    '`' => {
                        stack.push(Ctx::Tick(k + 1));
                        out.all.push((k + 1, Opened::Tick { quoted: false }));
                    }
                    '$' if next == Some('(') => {
                        stack.push(Ctx::Sub(nj + 1));
                        outer_words.push(not_bare);
                        out.all.push((nj + 1, Opened::Dollar));
                        k = jump(&mut out.gone, chars, k, nj);
                    }
                    '$' if next == Some('{') => {
                        stack.push(Ctx::Brace { quoted: true });
                        k = jump(&mut out.gone, chars, k, nj);
                    }
                    _ => {}
                }
            }
            Some(Ctx::Double) => match c {
                '\\' => {
                    let opens = match next {
                        Some('`') => true,
                        Some('$') => chars.get(past_continuations(chars, nj + 1)) == Some(&'('),
                        _ => false,
                    };
                    if opens {
                        out.escaped_openers.push(k);
                    }
                    k += 1;
                }
                '"' => {
                    stack.pop();
                }
                '$' if next == Some('(') => {
                    stack.push(Ctx::Sub(nj + 1));
                    outer_words.push(not_bare);
                    command_position = true;
                    out.all.push((nj + 1, Opened::Dollar));
                    out.in_quotes.insert(nj + 1);
                    k = jump(&mut out.gone, chars, k, nj);
                }
                '$' if next == Some('{') => {
                    stack.push(Ctx::Brace { quoted: true });
                    k = jump(&mut out.gone, chars, k, nj);
                }
                '`' => {
                    stack.push(Ctx::Tick(k + 1));
                    out.all.push((k + 1, Opened::Tick { quoted: true }));
                    out.in_quotes.insert(k + 1);
                }
                _ => {}
            },
            Some(Ctx::Brace { quoted }) => {
                let quoted = *quoted;
                match c {
                    '\\' => k += 1,
                    '}' => {
                        stack.pop();
                    }
                    '\'' if !quoted => stack.push(Ctx::Single),
                    '"' => stack.push(Ctx::Double),
                    '`' => {
                        stack.push(Ctx::Tick(k + 1));
                        out.all.push((k + 1, Opened::Tick { quoted }));
                        if quoted {
                            out.in_quotes.insert(k + 1);
                        }
                    }
                    '$' if next == Some('(') => {
                        stack.push(Ctx::Sub(nj + 1));
                        outer_words.push(not_bare);
                        command_position = true;
                        out.all.push((nj + 1, Opened::Dollar));
                        if quoted {
                            out.in_quotes.insert(nj + 1);
                        }
                        k = jump(&mut out.gone, chars, k, nj);
                    }
                    '$' if next == Some('{') => {
                        stack.push(Ctx::Brace { quoted });
                        k = jump(&mut out.gone, chars, k, nj);
                    }
                    '$' if next == Some('\'') && !quoted => {
                        stack.push(Ctx::AnsiC);
                        k = jump(&mut out.gone, chars, k, nj);
                    }
                    _ => {}
                }
            }
            // A command context: the top level, a substitution's body, a group or a `case`.
            _ => {
                // The character before, past the line continuations taken out, starts a word
                // only where no backslash escapes it (`\ #` is no comment, #9265), and where it
                // is no substitution's `)`, which the word goes on past (#9778).
                let before = (0..k).rev().find(|&j| !out.gone[j]);
                let word_start = before.is_none_or(|j| {
                    j != escaped_at && j != sub_closed_at && " \t\n;&|()".contains(chars[j])
                });
                if word_start {
                    not_bare = false;
                }
                let part = match stack.last() {
                    Some(Ctx::Case(part)) => Some(*part),
                    _ => None,
                };
                // `in` ends a case's head, and `esac` may stand where a pattern would.
                if word_start
                    && is_word_char(c)
                    && matches!(part, Some(CasePart::Head | CasePart::Pattern))
                {
                    let mut word = String::new();
                    let mut end = k;
                    while let Some(&w) = chars.get(end).filter(|&&w| is_word_char(w)) {
                        word.push(w);
                        end = past_continuations(chars, end + 1);
                    }
                    let ends_here = chars.get(end).is_none_or(|&e| " \t\n;&|()<>".contains(e));
                    let next_part = match (part, word.as_str()) {
                        (Some(CasePart::Head), "in") => Some(true),
                        (Some(CasePart::Pattern), "esac") => Some(false),
                        _ => None,
                    };
                    if let (true, Some(opens)) = (ends_here, next_part) {
                        if opens {
                            if let Some(Ctx::Case(part)) = stack.last_mut() {
                                *part = CasePart::Pattern;
                            }
                        } else {
                            stack.pop();
                        }
                        command_position = false;
                        jump(&mut out.gone, chars, k, end);
                        k = end;
                        continue;
                    }
                }
                if command_position && word_start && is_word_char(c) {
                    // The word as the shell reads it, line continuations taken out.
                    let mut word = String::new();
                    let mut end = k;
                    while let Some(&w) = chars.get(end).filter(|&&w| is_word_char(w)) {
                        word.push(w);
                        end = past_continuations(chars, end + 1);
                    }
                    let ends_here = chars.get(end).is_none_or(|&e| " \t\n;&|()<>".contains(e));
                    let keyword = ends_here
                        && (word == "case"
                            || (word == "esac" && matches!(stack.last(), Some(Ctx::Case(_))))
                            || LEADS_A_COMMAND.contains(&word.as_str()));
                    if keyword {
                        if word == "case" {
                            stack.push(Ctx::Case(CasePart::Head));
                            command_position = false;
                        } else if word == "esac" {
                            stack.pop();
                            command_position = false;
                        }
                        jump(&mut out.gone, chars, k, end);
                        k = end;
                        continue;
                    }
                }
                match c {
                    ' ' | '\t' => {}
                    // `;;`, `;&` and `;;&` end a branch: a pattern stands next.
                    ';' if part == Some(CasePart::Branch) && matches!(next, Some(';' | '&')) => {
                        command_position = true;
                        if let Some(Ctx::Case(part)) = stack.last_mut() {
                            *part = CasePart::Pattern;
                        }
                        k = jump(&mut out.gone, chars, k, nj);
                        let after = past_continuations(chars, k + 1);
                        if chars.get(after) == Some(&'&') {
                            k = jump(&mut out.gone, chars, k, after);
                        }
                    }
                    ';' | '&' | '|' => command_position = true,
                    '\n' => {
                        command_position = true;
                        if let Some(first) = pending.pop_front() {
                            stack.push(Ctx::Body(first, k + 1));
                        }
                    }
                    '#' if word_start => stack.push(Ctx::Comment),
                    '\\' => {
                        command_position = false;
                        k += 1;
                        escaped_at = k;
                        not_bare = true;
                    }
                    '\'' => {
                        command_position = false;
                        not_bare = true;
                        stack.push(Ctx::Single);
                    }
                    '"' => {
                        command_position = false;
                        not_bare = true;
                        stack.push(Ctx::Double);
                    }
                    '`' => {
                        command_position = false;
                        stack.push(Ctx::Tick(k + 1));
                        out.all.push((k + 1, Opened::Tick { quoted: false }));
                        if not_bare || glued_to_a_quote(chars, k, escaped_at) {
                            out.in_quotes.insert(k + 1);
                        }
                    }
                    '$' if next == Some('(') => {
                        stack.push(Ctx::Sub(nj + 1));
                        outer_words.push(not_bare);
                        command_position = true;
                        out.all.push((nj + 1, Opened::Dollar));
                        if not_bare || glued_to_a_quote(chars, k, escaped_at) {
                            out.in_quotes.insert(nj + 1);
                        }
                        k = jump(&mut out.gone, chars, k, nj);
                    }
                    '$' if next == Some('{') => {
                        command_position = false;
                        stack.push(Ctx::Brace { quoted: false });
                        k = jump(&mut out.gone, chars, k, nj);
                    }
                    '$' if next == Some('\'') => {
                        command_position = false;
                        not_bare = true;
                        stack.push(Ctx::AnsiC);
                        k = jump(&mut out.gone, chars, k, nj);
                    }
                    // `$(( 1 << 2 ))` shifts: no heredoc opens in an arithmetic expansion (#9265).
                    '<' if next == Some('<') && in_arithmetic(&stack, chars) => {
                        k = jump(&mut out.gone, chars, k, nj);
                    }
                    '<' if next == Some('<') => {
                        let third = past_continuations(chars, nj + 1);
                        if chars.get(third) == Some(&'<') {
                            k = jump(&mut out.gone, chars, k, third); // a here-string
                        } else if let Some((heredoc, end)) = heredoc_header(chars, nj + 1) {
                            jump(&mut out.gone, chars, k, nj);
                            pending.push_back(heredoc);
                            k = end;
                            continue;
                        } else {
                            k = jump(&mut out.gone, chars, k, nj);
                        }
                    }
                    // A pattern's optional leading `(` opens nothing.
                    '(' if part == Some(CasePart::Pattern) => out.case_opens.push(k),
                    '(' => {
                        command_position = true;
                        if !stack.is_empty() {
                            stack.push(Ctx::Group);
                        }
                    }
                    ')' => {
                        command_position = true;
                        match stack.last_mut() {
                            // A pattern's `)`: the command after it is in command position.
                            Some(Ctx::Case(part)) => {
                                out.case_patterns.push(k);
                                *part = CasePart::Branch;
                            }
                            // A group's `)`, or one at the top level that closes nothing,
                            // records none.
                            _ => {
                                if let Some(Ctx::Sub(from)) = stack.pop() {
                                    out.closes.insert(from, k);
                                    not_bare = outer_words.pop().unwrap_or(false);
                                    sub_closed_at = k;
                                    // The word goes on past a substitution's close: `$(date) case`
                                    // is no `case` (#9265).
                                    command_position = false;
                                }
                            }
                        }
                    }
                    _ => command_position = false,
                }
            }
        }
        k += 1;
    }
    out.unclosed = stack
        .iter()
        .any(|ctx| !matches!(ctx, Ctx::Comment | Ctx::Group));
    // A body left open runs to the end of the text.
    for ctx in &stack {
        if let Ctx::Body(_, started) = ctx {
            out.bodies.push((*started, chars.len()));
        }
    }
    out
}

/// Whether the substitution opening at `k`, in a command context, stands right after a quote
/// that closes (`"a"$(b)`): the segments keep it in the quoted word's word, so it is read apart
/// as one in double quotes is (#9265). `escaped_at` is the character a backslash escaped last.
///
/// One in a word an escape stands earlier in (`\"$(b)`, `` \"`b` ``, `a\ $(b)`, `\\$(b)`) is
/// read apart the same way, for the same reason (#9631): the segments keep it in that word.
fn glued_to_a_quote(chars: &[char], k: usize, escaped_at: usize) -> bool {
    k > 0 && k - 1 != escaped_at && matches!(chars[k - 1], '"' | '\'')
}

/// Whether the innermost command context on `stack` is an arithmetic expansion's, `$(( … ))`,
/// past the plain groups inside it.
fn in_arithmetic(stack: &[Ctx], chars: &[char]) -> bool {
    for ctx in stack.iter().rev() {
        match ctx {
            Ctx::Group => {}
            Ctx::Sub(from) => return chars.get(*from) == Some(&'('),
            _ => return false,
        }
    }
    false
}

/// Whether a backslash-newline is a line continuation the shell takes out, in `ctx`: anywhere
/// but inside single quotes, `$' … '`, a comment and a quoted heredoc's body.
fn splices(ctx: Option<&Ctx>) -> bool {
    match ctx {
        Some(Ctx::Single | Ctx::AnsiC | Ctx::Comment) => false,
        Some(Ctx::Body(body, _)) => body.expands,
        _ => true,
    }
}

/// The first index from `at` on that does not start a line continuation.
fn past_continuations(chars: &[char], mut at: usize) -> usize {
    while chars.get(at) == Some(&'\\') && chars.get(at + 1) == Some(&'\n') {
        at += 2;
    }
    at
}

/// Moves from `k` to `to`, marking each line continuation stepped over as taken out, and
/// answers `to`.
fn jump(gone: &mut [bool], chars: &[char], k: usize, to: usize) -> usize {
    let mut j = k + 1;
    while j < to.min(chars.len()) {
        if chars[j] == '\\' && chars.get(j + 1) == Some(&'\n') {
            gone[j] = true;
            gone[j + 1] = true;
            j += 2;
        } else {
            j += 1;
        }
    }
    to
}

/// A character of a reserved word.
fn is_word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '!' | '{')
}

/// The heredoc whose header starts at `at`, just past its `<<`, and where the header ends: an
/// optional `-`, blanks, then the delimiter word, whose quoting is taken off and tells whether
/// the body expands. `None` when no word follows.
fn heredoc_header(chars: &[char], mut at: usize) -> Option<(Pending, usize)> {
    // A line continuation anywhere in the header is taken out first, as the shell does: it
    // neither quotes the delimiter nor ends it (`<<E\` newline `OF` is `<<EOF`, #1417).
    at = past_continuations(chars, at);
    let dash = chars.get(at) == Some(&'-');
    if dash {
        at = past_continuations(chars, at + 1);
    }
    while matches!(chars.get(at), Some(' ' | '\t')) {
        at += 1;
    }
    let mut delim = Vec::new();
    let mut expands = true;
    while let Some(&c) = chars.get(at) {
        match c {
            '\\' if chars.get(at + 1) == Some(&'\n') => at += 2,
            '\'' | '"' => {
                expands = false;
                let close = (at + 1..chars.len()).find(|&j| chars[j] == c)?;
                delim.extend_from_slice(&chars[at + 1..close]);
                at = close + 1;
            }
            '\\' => {
                expands = false;
                delim.extend(chars.get(at + 1).copied());
                at += 2;
            }
            c if c.is_whitespace() || ";&|()<>".contains(c) => break,
            _ => {
                delim.push(c);
                at += 1;
            }
        }
    }
    (!delim.is_empty() || !expands).then_some((
        Pending {
            delim,
            expands,
            dash,
        },
        at,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// [`in_double_quotes`]'s bodies of `text`, where it reads the text to its end.
    fn bodies(text: &str) -> Vec<String> {
        let read = in_double_quotes(text);
        assert!(!read.unread, "{text:?} is unread");
        read.bodies
    }

    /// Whether [`in_double_quotes`] lists `body` for `text`, or leaves `text` unread.
    fn held(text: &str, body: &str) -> bool {
        let read = in_double_quotes(text);
        read.unread || read.bodies.iter().any(|b| b == body)
    }

    #[test]
    fn what_the_scanner_misread_is_read_or_left_unread() {
        // A substitution in double quotes inside an unquoted backtick's body.
        assert_eq!(bodies("echo `echo \"$(w)\"`"), ["w"]);
        assert_eq!(bodies("echo `echo \"${x:-$(w)}\"`"), ["w"]);
        assert_eq!(bodies("echo `echo \"\\`w\\`\"`"), ["w"]);
        // `$((a) ; (b))` is a substitution that runs two subshells, not arithmetic.
        for text in [
            "echo \"$((w) ; (true))\"",
            "echo \"$((w) | (cat))\"",
            "x=\"$((w) && (true))\"",
        ] {
            assert_eq!(bodies(text).len(), 1, "{text:?}");
        }
        assert_eq!(bodies("echo \"$(( (1 + 2) * 3 ))\""), Vec::<String>::new());
        // An escaped character before a `#` keeps it in its word: no comment starts.
        for text in [
            "echo \\ # \"$(w)\"",
            "echo \\;# \"$(w)\"",
            "echo \\(# \"$(w)\"",
            "echo a\\\n#\"$(w)\"",
        ] {
            assert_eq!(bodies(text), ["w"], "{text:?}");
        }
        assert!(held("echo \"$(echo \\ #; w)\"", "echo \\ #; w"));
        assert_eq!(bodies("echo x # \"$(w)\""), Vec::<String>::new());
        // A shift in an arithmetic expansion opens no heredoc; one at the top level leaves the
        // text unread, as a heredoc left open does.
        assert_eq!(bodies("echo $((1<<2))\necho \"$(w)\""), ["w"]);
        assert!(held("echo \"$(echo $((1<<2))\nw)\"", "echo $((1<<2))\nw"));
        assert!(in_double_quotes("(( x = 1 << 2 ))\necho \"$(w)\"").unread);
        // A `case` after a substitution's close is a word, not the keyword.
        assert!(held(
            "echo \"$(echo $(date) case in x; w)\"",
            "echo $(date) case in x; w"
        ));
        // A string in double quotes whose opener is escaped is the script a shell is handed
        // with it unescaped.
        assert_eq!(bodies("sh -c \"echo \\\"\\$(w)\\\"\""), ["w"]);
        assert_eq!(bodies("sh -c \"echo \\$(w)\""), ["w"]);
        assert_eq!(bodies("sh -c \"echo \\`w\\`\""), ["w"]);
        assert_eq!(bodies("sh -c 'echo \\$(w)'"), Vec::<String>::new());
        // Printed, not handed to a shell, it stays text.
        assert_eq!(bodies("echo \"\\$(w)\""), Vec::<String>::new());
        // An unquoted substitution glued to a quoted word is read apart: the segments keep it
        // in that word.
        assert_eq!(bodies("echo \"a\"$(w)"), ["w"]);
        assert_eq!(bodies("echo \"a \\\\\"$(w)"), ["w"]);
        assert_eq!(bodies("echo 'a'`w`"), ["w"]);
        // So is one in a word an escaped quote stands earlier in: the quote is no quote, but the
        // shell runs the substitution and the segments keep it in that word too (#9631).
        assert_eq!(bodies("echo \\\"$(w)"), ["w"]);
        // A substitution the scanner leaves open is unread.
        assert!(in_double_quotes("echo \"$(w\ncase)\"").unread);
    }

    fn run(text: &str) -> Vec<String> {
        scan(text, true)
            .map(|it| it.substitutions())
            .unwrap_or_default()
    }

    #[test]
    fn a_case_pattern_ends_its_command_and_a_body_is_blanked() {
        assert_eq!(
            scan("case x in x) cat y;; esac", false)
                .expect("a case")
                .as_commands(false),
            "case x in x; cat y;; esac"
        );
        // A line continuation in a heredoc's delimiter neither quotes nor ends it.
        assert_eq!(run("cat <<E\\\nOF\n$(cat x)\nEOF"), ["cat x"]);
        assert_eq!(run("cat <<\\\nEOF\n$(cat x)\nEOF"), ["cat x"]);
        assert_eq!(
            run("cat <<'E\\\nOF'\n$(cat x)\nE\\\nOF"),
            Vec::<String>::new()
        );
        // A pattern's optional leading paren, in every branch, and `;&` / `;;&` between them.
        assert_eq!(
            scan(
                "case x in (y) :;; (x) cat y;& (z|w) cat z;;& *) (cat q);; esac",
                false
            )
            .expect("a case")
            .as_commands(false),
            "case x in  y; :;;  x; cat y;&  z|w; cat z;;& *; (cat q);; esac"
        );
        assert_eq!(
            run("echo \"$(case x in (x) cat y;; esac)\""),
            ["case x in (x) cat y;; esac"]
        );
        assert_eq!(
            scan("cat <<EOF\nit's\n$(x)\nEOF\ncat y", true)
                .expect("a substitution")
                .as_commands(true),
            "cat <<EOF\n    \n    \n   \ncat y"
        );
    }

    #[test]
    fn a_line_continuation_is_taken_out_before_anything_is_opened() {
        assert_eq!(run("echo \"$\\\n(cat x)\""), ["cat x"]);
        assert_eq!(run("echo $\\\n{u:-$(cat x)}"), ["cat x"]);
        assert_eq!(run("echo `ca\\\nt x`"), ["cat x"]);
        assert_eq!(run("cat <\\\n<EOF\n$(cat x)\nEOF"), ["cat x"]);
        assert_eq!(
            scan("ca\\\nse x in x) ca\\\nt y;; esac", false)
                .expect("a continuation")
                .as_commands(false),
            "case x in x; cat y;; esac"
        );
        // Kept inside single quotes, a comment and a quoted heredoc's body.
        assert_eq!(run("echo '$\\\n(cat x)'"), Vec::<String>::new());
        assert_eq!(run("echo hi # \\\necho $(cat x)"), ["cat x"]);
        assert_eq!(run("cat <<'EOF'\n$\\\n(cat x)\nEOF"), Vec::<String>::new());
    }

    #[test]
    fn a_quote_in_ansi_c_quoting_is_escaped_and_does_not_hide_what_follows() {
        assert_eq!(run(r#"echo $'\'' "$(cat x)" $'\''"#), ["cat x"]);
    }

    #[test]
    fn a_single_quote_in_a_double_quoted_parameter_default_is_a_plain_character() {
        assert_eq!(run(r#"echo "${u:-'$(cat x)'}""#), ["cat x"]);
        assert_eq!(run(r#"echo "${u-'}$(cat x)${u-'}""#), ["cat x"]);
        // Unquoted, the same quotes do quote.
        assert_eq!(run("echo ${u:-'$(cat x)'}"), Vec::<String>::new());
    }

    /// #9631: the segments keep a substitution in its word where an escape stands earlier in
    /// the word, so it is read apart; an escaped `$` or backtick opens none.
    #[test]
    fn a_substitution_in_a_word_an_escape_stands_earlier_in_is_read_apart() {
        for text in [
            "echo \\\"$(a)\\\"",
            "echo \\\"`a`\\\"",
            "echo x\\ $(a)",
            "echo \\\\$(a)",
            "echo x\\$$(a)",
            "echo \\\"$\\\n(a)",
            "x=\"$(echo \\\"`a`\\\")\"",
        ] {
            assert!(
                every_reading(text).contains(&"a".to_owned()),
                "{text:?}: {:?}",
                every_reading(text)
            );
        }
        assert_eq!(bodies("echo \\$(a) \\`b\\`"), Vec::<String>::new());
        assert_eq!(bodies("echo x\\\\\\$(a)"), Vec::<String>::new());
        // A word after the escaped one's blank is a word of its own, which the segments read.
        assert_eq!(bodies("echo \\x $(a)"), Vec::<String>::new());
    }

    /// #9778: the segments keep a substitution in its word wherever the word is not wholly
    /// bare, so a quote that closed earlier in the word, with bare text after it, has it read
    /// apart as an escape does. A word after the quoted one's blank is a word of its own.
    #[test]
    fn a_substitution_in_a_word_a_quote_stands_earlier_in_is_read_apart() {
        for text in [
            "echo \"x\"y$(a)",
            "echo 'x'y$(a)",
            "echo $'x'y$(a)",
            "echo $\"x\"y$(a)",
            "echo \"x\\\"y\"z$(a)",
            "echo \"x\"${y}$(a)",
            "echo ~\"x\"y$(a)",
            "echo \"x\"y`a`",
            "echo \"\"y$(a)",
            "echo \"$(true)\"y$(a)",
            "echo \"${y}\"z$(a)",
            "ls \"$HOME\"/$(a)",
            "ls '/x y'/$(a)",
            "tool --name=\"x\"-$(a)",
            "echo b > \"x\"y$(a)",
            "cat <<< \"x\"y$(a)",
            "echo \"x\"y$\\\n(a)",
        ] {
            assert!(
                every_reading(text).contains(&"a".to_owned()),
                "{text:?}: {:?}",
                every_reading(text)
            );
        }
        assert_eq!(bodies("echo \"x\" $(a)"), Vec::<String>::new());
        assert_eq!(bodies("echo 'x'; $(a)"), Vec::<String>::new());
        assert_eq!(bodies("echo 'x'|$(a)"), Vec::<String>::new());
    }

    /// Every body read apart, at every depth, as a walk reading each body as a line reads them.
    fn every_reading(text: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut todo = vec![text.to_owned()];
        while let Some(text) = todo.pop() {
            for body in in_double_quotes(&text).bodies {
                todo.push(body.clone());
                out.push(body);
            }
        }
        out
    }

    #[test]
    fn a_substitution_in_double_quotes_is_read_apart_and_an_unquoted_one_is_not() {
        assert_eq!(bodies("echo \"$(a)\" $(b) '$(c)' \\$(d)"), ["a"]);
        assert_eq!(bodies("x=\"`a`\" y=\"${z:-$(b)}\" ${w:-$(c)}"), ["a", "b"]);
        assert_eq!(bodies("echo \"\\$(a)\""), Vec::<String>::new());
        assert_eq!(bodies("echo $(b)"), Vec::<String>::new());
        // An arithmetic expansion runs no command, and the substitutions in it run.
        assert_eq!(bodies("echo \"$(( $(date +%s) - 5 ))\""), ["date +%s"]);
        assert_eq!(bodies("echo \"$((1 + 2))\" \"$( (a) )\""), [" (a) "]);
        // A shell runs nothing of a text with one left open, and the text is unread.
        assert_eq!(
            in_double_quotes("echo \"$(a \"$(b)\" \"$(c").bodies,
            Vec::<String>::new()
        );
        assert!(in_double_quotes("echo \"$(a \"$(b)\" \"$(c").unread);
    }

    #[test]
    fn a_quoted_substitution_an_unquoted_one_holds_is_read_apart_and_one_a_quoted_one_holds_is_not()
    {
        // The unquoted one's segments keep the quoted one in a word too.
        assert_eq!(bodies("echo $(echo \"$(a)\")"), ["a"]);
        assert_eq!(bodies("echo $(echo $(echo \"$(a)\"))"), ["a"]);
        // One held by a quoted one is read when that one is read as a line.
        assert_eq!(
            bodies("echo \"$(echo \"$(a)\")\" \"$(b)\""),
            ["echo \"$(a)\"", "b"]
        );
        assert_eq!(
            bodies("echo \"$(echo $(echo \"$(a)\"))\""),
            ["echo $(echo \"$(a)\")"]
        );
    }

    #[test]
    fn a_paren_in_a_comment_does_not_close_the_substitution() {
        assert_eq!(
            run("echo \"$(echo hi # )\ncat x\n)\""),
            ["echo hi # )\ncat x\n"]
        );
        // A `#` inside a word is not a comment.
        assert_eq!(run("echo \"$(echo a#b)\" $(cat x)"), ["echo a#b", "cat x"]);
    }

    #[test]
    fn a_heredoc_body_inside_a_substitution_is_text_to_its_delimiter() {
        assert_eq!(
            run("echo \"$(cat <<'EOF'\n)\nEOF\ncat x)\""),
            ["cat <<'EOF'\n)\nEOF\ncat x"]
        );
        assert_eq!(
            run("echo \"$(cat <<-EOF\n)\n\tEOF\ncat x)\""),
            ["cat <<-EOF\n)\n\tEOF\ncat x"]
        );
    }

    #[test]
    fn an_unquoted_heredoc_body_runs_its_substitutions_and_a_quoted_one_does_not() {
        assert_eq!(run("cat <<EOF\nit's\n$(cat x)\nEOF"), ["cat x"]);
        assert_eq!(run("cat <<'EOF'\n$(cat x)\nEOF"), Vec::<String>::new());
        assert_eq!(run("cat <<\\EOF\n$(cat x)\nEOF\n$(cat y)"), ["cat y"]);
    }

    #[test]
    fn a_case_pattern_does_not_close_the_substitution() {
        assert_eq!(
            run("echo \"$(case x in x) cat y;; esac)\" $(cat z)"),
            ["case x in x) cat y;; esac", "cat z"]
        );
        // `case` as an argument is a word, not the keyword.
        assert_eq!(run("echo \"$(echo case x) cat y)\""), ["echo case x"]);
    }
}
