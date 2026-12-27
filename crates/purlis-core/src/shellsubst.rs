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
use crate::shellseg::{self, HashReading};
use crate::shellwrap::is_string_shell;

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

/// The bodies [`in_double_quotes`] finds that the shell reading `text` itself runs: without
/// those of an escaped `\$(` or `` \` ``, which only a program handed the text runs, and which
/// prose in a message writes to name a command ([`with_openers_unescaped`] reads those).
pub(crate) fn run_in_double_quotes(text: &str) -> Vec<String> {
    if !text.contains(['"', '\'', '\\']) {
        return Vec::new();
    }
    scan(text, true).map_or_else(Vec::new, |scan| scan.opened_in_double_quotes(0).bodies)
}

/// `script`, a script a shell is handed, with each escaped `\$(` and `` \` `` in it opening a
/// substitution, as it does once the string around it is read. `None` where it holds none.
pub(crate) fn with_openers_unescaped(script: &str) -> Option<String> {
    let scan = scan(script, true)?;
    (!scan.found.escaped_openers.is_empty()).then(|| scan.openers_unescaped())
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
    let found = closes(&chars, Takes::now());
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
        let mut out = self.opened_in_double_quotes(depth);
        self.escaped_read(depth, &mut out);
        out
    }

    /// [`Scan::in_double_quotes`] of the substitutions the text opens itself, no escaped one.
    fn opened_in_double_quotes(&self, depth: usize) -> InQuotes {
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
        let inner = in_double_quotes_at(&self.openers_unescaped(), depth + 1);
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

    /// The text without the backslash of each escaped `\$(` and `` \` `` in it.
    fn openers_unescaped(&self) -> String {
        self.chars
            .iter()
            .enumerate()
            .filter(|(j, _)| self.found.escaped_openers.binary_search(j).is_err())
            .map(|(_, c)| c)
            .collect()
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
        // Text only for the parentheses just taken out, so spelled as text without them.
        for &k in &self.found.in_case_patterns {
            chars[k] = '_';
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
    /// Where each comment's `#` stands.
    comments: Vec<usize>,
    /// Where a `#` goes on with its word although what stands right before it looks like a
    /// word's end: a `)` the word goes on past, an escaped character, or a blank or an operator
    /// in a pattern's parentheses ([`Hashes`]).
    hashes_in_words: Vec<usize>,
    /// Where each `#` in doubt stands ([`Certain`]), in order: one that looks like a comment's
    /// and is not one for certain, whatever this pass took it for.
    doubts: Vec<usize>,
    /// Whether a comment stands where bash 3.2 may read a quote or a `)` in it as one: after a
    /// substitution whose end it finds elsewhere ([`moves_an_old_bash`]).
    moved_in_an_old_bash: bool,
    /// The first `#` read as text for the pattern's parentheses it stands in alone, on a line
    /// that then never ends: a quote, a substitution or a parenthesis is open at the text's end.
    misread: Option<usize>,
    /// Each `#` read as text in the parentheses of a `case`'s pattern.
    in_case_patterns: Vec<usize>,
}

/// What may stand in front of the `#` that begins a comment.
pub(crate) const BEFORE_COMMENT: &str = " \t\n;|&()<>";

/// **Where a comment starts in a text: the one rule every reader of a command line asks**
/// (#9791). A `#` begins a comment only where a word begins, and the character before it does
/// not settle that alone. The shell goes on with a word past the `)` that closes a substitution
/// in it (`$(a)#b`), an array's values or a pattern, and past an escaped blank or operator
/// (`\;#b`), so a `#` there is text and what follows it on the line runs.
///
/// Read off [`closes`], which knows which `)` closes what. A `)` ends a command, so that a
/// comment may follow it, only where its `(` stood where a command starts, as a subshell's
/// does, or where it is a `case` pattern's or a function's `()`. And in the parentheses of a
/// pattern, a word's (`a(b|c #d)`), a `case`'s or one `[[ … ]]` matches against, zsh reads on
/// past a blank, so no comment begins there. A `(` holds a pattern wherever a word or a test is
/// open and it is not plainly something else: every plain `(` in a `[[ … ]]`, an `=(` that makes
/// no array (only one right after a name standing where a command starts does), a `<(` or `>(`
/// whose `<` or `>` does not start its word unescaped, and a `( )` after no name standing so
/// (#9806). bash and zsh part on an array's and a pattern's: each is taken for word text here.
///
/// **That is a best reading, and no guard rests on it** (#9844). Whether a `(` holds a pattern
/// turns on what the shell's parser stands in, which this pass only guesses at, and each guess
/// that was wrong hid a command. So a `#` counts as a comment for certain only where
/// [`Certain`] says it is one whatever that state is, and every other is in doubt:
/// [`shellseg::on_either_hash_reading`] judges the line again with each one in doubt as a
/// comment, and once more with each as text. A wrong guess then adds a reading, and hides
/// nothing.
#[derive(Debug, Default)]
pub(crate) struct Hashes {
    in_words: std::collections::HashSet<usize>,
    /// Each backtick's body, from its first character to the backtick that closes it, in order:
    /// a comment in one ends there (#10224).
    ticks: Vec<(usize, usize)>,
}

impl Hashes {
    /// The rule for `chars`. Costs a search for a `#` in a text that has none in doubt.
    pub(crate) fn of(chars: &[char]) -> Self {
        if !chars.contains(&'#') {
            return Self::default();
        }
        let mut ticks = if chars.contains(&'`') {
            ticks(chars)
        } else {
            Vec::new()
        };
        if !shellseg::hashes_read_as_text() {
            // As before on the readings before that one, and it is asked for.
            if ticks
                .iter()
                .any(|&(from, to)| chars[from..to].contains(&'#'))
            {
                shellseg::met_a_hash_that_reads_otherwise_as_text();
            }
            ticks.clear();
        }
        Self {
            in_words: Self::read(chars, 0),
            ticks,
        }
    }

    /// Where the comment that begins at `k` ends: at its line's end, or at the backtick that
    /// closes the substitution it stands in, if that comes first (#10224), which the reading that
    /// takes a `#` in doubt for text knows, and the ones before it do not.
    pub(crate) fn comment_end(&self, chars: &[char], k: usize) -> usize {
        let next = self.ticks.partition_point(|&(_, to)| to <= k);
        let in_ticks = self.ticks.get(next).is_some_and(|&(from, _)| from <= k);
        (k..chars.len())
            .find(|&j| chars[j] == '\n' || (in_ticks && chars[j] == '`'))
            .unwrap_or(chars.len())
    }

    /// Each `#` of `chars` that may go on with a word though it looks as if a word begins at it:
    /// the ones this rule is for, and more, told by the characters before it alone.
    fn in_doubt(chars: &[char]) -> Vec<usize> {
        // After a `)`, whose `(` may be anywhere before it.
        let after_a_close = |k: usize| k > 0 && chars[k - 1] == ')';
        // After an escaped character, or a line continuation.
        let after_an_escape =
            |k: usize| k > 1 && chars[k - 2] == '\\' && BEFORE_COMMENT.contains(chars[k - 1]);
        // Past a `(` that is no `$(`, which may be a pattern's.
        let opened = (0..chars.len())
            .find(|&k| chars[k] == '(' && (k == 0 || chars[k - 1] != '$'))
            .unwrap_or(chars.len());
        let in_a_group = |k: usize| k > opened && BEFORE_COMMENT.contains(chars[k - 1]);
        (1..chars.len())
            .filter(|&k| {
                chars[k] == '#' && (after_a_close(k) || after_an_escape(k) || in_a_group(k))
            })
            .collect()
    }

    /// Whether a text no shell reads as commands (a script in Python, say) holds a `#` in doubt,
    /// so that its prose would read as commands here where it did not before: a guard takes it
    /// as data then, and judges it on the second reading as it always has. One right after a
    /// backtick is in doubt here too: a backtick's substitution is read as a `$( … )`, whose `)`
    /// then stands before it.
    pub(crate) fn makes_data_of(foreign: &str) -> bool {
        let data = foreign.contains('#')
            && shellseg::hash_reading() != HashReading::AsBefore
            && (foreign.contains("`#")
                || !Self::in_doubt(&foreign.chars().collect::<Vec<_>>()).is_empty());
        if data {
            shellseg::met_a_hash_in_doubt();
        }
        data
    }

    /// [`Hashes::of`] for a text that stands in `depth` heredocs' bodies.
    fn read(chars: &[char], depth: usize) -> std::collections::HashSet<usize> {
        let reading = shellseg::hash_reading();
        if reading == HashReading::AsBefore {
            return std::collections::HashSet::new();
        }
        let in_doubt = Self::in_doubt(chars);
        let moved = reading == HashReading::NoComment || moves_hashes(chars);
        if moved {
            shellseg::met_a_text_that_moves_hashes();
        }
        // What puts a `#` in doubt is a bracket, an escape, a `$$'…'` or a heredoc before it.
        if in_doubt.is_empty() && !moved && !chars.iter().any(|c| "()[{\\<'".contains(*c)) {
            return std::collections::HashSet::new();
        }
        let moved = moved && chars.contains(&'#');
        let found = closes_where(chars, Takes::now(), moved);
        if reading == HashReading::AsPlaced && chars.contains(&'#') {
            let as_text = closes_where(chars, Takes::Text, moved);
            if as_text.comments != found.comments
                || as_text.hashes_in_words != found.hashes_in_words
            {
                shellseg::met_a_hash_that_reads_otherwise_as_text();
            }
        }
        if in_doubt.is_empty() && reading == HashReading::AsPlaced {
            return std::collections::HashSet::new();
        }
        let scripts = if depth < guardcaps::MAX_NESTING && names_a_shell(chars, &found.bodies) {
            found.bodies
        } else {
            Vec::new()
        };
        let comments: std::collections::HashSet<usize> = found.comments.into_iter().collect();
        let mut in_words: std::collections::HashSet<usize> =
            found.hashes_in_words.into_iter().collect();
        // One past a `)` that stands in what is no command of this text (a heredoc's body, a
        // backtick's) is in doubt still, where a reader takes that for commands in its place.
        in_words.extend(
            in_doubt
                .into_iter()
                .filter(|&k| chars[k - 1] == ')' && !comments.contains(&k)),
        );
        // A heredoc's body where a shell is named is a script that shell may run, and is read in
        // its place. Any other's (Python's, say) has its own comments.
        for (from, to) in scripts {
            let script = Self::read(&chars[from..to], depth + 1);
            in_words.extend(script.into_iter().map(|k| from + k));
        }
        in_words
    }

    /// Whether the `#` at `k` goes on with the word before it, though what stands right before
    /// it looks like that word's end. One that does has the line judged on both readings.
    pub(crate) fn in_a_word(&self, k: usize) -> bool {
        let in_a_word = self.in_words.contains(&k);
        if in_a_word {
            shellseg::met_a_hash_in_doubt();
        }
        in_a_word
    }

    /// Whether the `#` at `k` of `chars`, outside quotes, begins a comment.
    pub(crate) fn begins_a_comment(&self, chars: &[char], k: usize) -> bool {
        (k == 0 || BEFORE_COMMENT.contains(chars[k - 1])) && !self.in_a_word(k)
    }
}

/// Each `#` of `text` in doubt ([`Certain`]), in order, on the reading that takes each for text.
/// On the ones before it there are none, and that reading is asked for.
pub(crate) fn hashes_in_doubt(text: &str) -> Vec<usize> {
    if !text.contains('#') || shellseg::hash_reading() == HashReading::AsBefore {
        return Vec::new();
    }
    let doubts = closes(&text.chars().collect::<Vec<_>>(), Takes::Text).doubts;
    if !doubts.is_empty() && !shellseg::hashes_read_as_text() {
        shellseg::met_a_hash_that_reads_otherwise_as_text();
        return Vec::new();
    }
    doubts
}

/// **Whether no reading of `text` may be the shell's**, for the `#`s in it: one in doubt may
/// change what a later one is ([`one_may_move_another`]), or where bash 3.2 ends a substitution
/// ([`moves_an_old_bash`]).
///
/// Asked only of a text a shell reads whole: the command, and each text it hands a shell
/// ([`crate::guardcaps::meets_hashes_no_reading_settles`]). A part a guard cuts out of one, or a
/// script in another language, has quotes and `#`s that stand as no shell reads them.
///
/// Answered on the reading that takes each `#` in doubt for text, which the ones before it ask
/// for: on those a script in another language still reads as one a shell is handed.
pub(crate) fn hashes_no_reading_settles(text: &str) -> bool {
    if !text.contains('#') {
        return false;
    }
    let chars: Vec<char> = text.chars().collect();
    let unsettled = unsettled(&chars, 0);
    if !shellseg::hashes_read_as_text() {
        if unsettled {
            shellseg::met_a_hash_that_reads_otherwise_as_text();
        }
        // And whether that reading is one where no `#` is a comment for certain.
        let _ = Hashes::of(&chars);
        return false;
    }
    unsettled
}

/// [`hashes_no_reading_settles`], for a text that stands in `depth` backticks' bodies. Each
/// backtick's body is a text of its own, which its shell reads with the escapes taken off.
fn unsettled(chars: &[char], depth: usize) -> bool {
    if !chars.contains(&'#') {
        return false;
    }
    if depth > guardcaps::MAX_NESTING {
        return true;
    }
    let moved = shellseg::hash_reading() == HashReading::NoComment || moves_hashes(chars);
    let found = closes_where(chars, Takes::Text, moved);
    found.moved_in_an_old_bash
        || one_may_move_another(chars, &found.doubts)
        || one_may_move_another(chars, &closes_where(chars, Takes::Comment, moved).doubts)
        || found.all.iter().any(|(from, opened)| {
            let Opened::Tick { quoted } = *opened else {
                return false;
            };
            let to = found.closes.get(from).copied().unwrap_or(chars.len());
            let body: Vec<char> = untick(&chars[(*from).min(to)..to], quoted)
                .chars()
                .collect();
            // One in doubt here may hide what follows the body too: where it is text, what
            // stands after it opens something, and where it is a comment, nothing. The readings
            // that take it for a comment do not know where one in a backtick ends.
            closes(&body, Takes::Text)
                .doubts
                .first()
                .is_some_and(|&k| body[k..].iter().any(|c| "'\"()\\`".contains(*c)))
                || unsettled(&body, depth + 1)
        })
}

/// Each backtick's body in `chars`, as [`Hashes::ticks`] keeps them: what [`shellseg::unbacktick`]
/// writes as a `$( … )`.
fn ticks(chars: &[char]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut open = None;
    for k in 0..chars.len() {
        if chars[k] == '`' && (k == 0 || chars[k - 1] != '\\') {
            match open.take() {
                Some(from) => out.push((from, k)),
                None => open = Some(k + 1),
            }
        }
    }
    out
}

/// Whether the text may change what a `#` is, or what stands around one, to a shell that reads
/// it: `histchars`, which names zsh's comment character, the option by which an interactive shell
/// knows comments, a shell started as an interactive one, or an alias's definition, whose text is
/// read in the middle of the line that names it. Quotes, escapes, case and `_` are passed over,
/// as the shells pass over them in an option's name.
fn moves_hashes(chars: &[char]) -> bool {
    let text: String = chars
        .iter()
        .filter(|c| !"_'\"\\".contains(**c))
        .map(char::to_ascii_lowercase)
        .collect();
    if [
        "histchars",
        "interactivecomments",
        "aliases[",
        "aliases=",
        "aliases+=",
    ]
    .iter()
    .any(|name| text.contains(name))
    {
        return true;
    }
    text.lines().any(|line| {
        let mut words = line.split(|c: char| c.is_whitespace() || ";&|()<>`{}".contains(c));
        while let Some(word) = words.next() {
            if word == "alias" && words.clone().any(|w| w.contains('=')) {
                return true;
            }
            if !is_string_shell(word.rsplit('/').next().unwrap_or(word)) {
                continue;
            }
            // Its own options, before any script it is handed.
            let mut option = false;
            for flag in words.clone() {
                let named = std::mem::take(&mut option);
                if named && flag == "interactive" {
                    return true;
                }
                if !named && !flag.starts_with(['-', '+']) {
                    break;
                }
                if !named && !flag.starts_with("--") && flag.contains('i') {
                    return true;
                }
                option = !named && flag.ends_with('o');
            }
        }
        false
    })
}

/// Whether one of `doubts`, the `#`s in doubt of `chars`, may change what a later one is: what
/// follows it on its line opens or closes something if it is text, and nothing if it is a
/// comment. The shell may then take one for text and another for a comment, which neither
/// reading does, so such a text is one nobody can read.
fn one_may_move_another(chars: &[char], doubts: &[usize]) -> bool {
    let Some((_, earlier)) = doubts.split_last() else {
        return false;
    };
    let mut read_to = 0;
    earlier.iter().any(|&k| {
        let from = read_to.max(k);
        let to = (from..chars.len())
            .find(|&j| chars[j] == '\n')
            .unwrap_or(chars.len());
        read_to = to;
        let rest = &chars[from..to];
        rest.last() == Some(&'\\')
            || rest.iter().any(|c| "'\"`()".contains(*c))
            || ["${", "$[", "[[", "<<", "case"].iter().any(|opens| {
                let opens: Vec<char> = opens.chars().collect();
                rest.windows(opens.len()).any(|w| w == opens)
            })
    })
}

/// Whether `text`, a heredoc's body in a `$( … )` or a comment in a `"$( … )"`, may move where
/// bash 3.2 (macOS's) ends that substitution: it looks for the `)` there knowing neither, so a
/// quote or a parenthesis in one counts.
fn moves_an_old_bash(text: &[char]) -> bool {
    let count = |c: char| text.iter().filter(|&&t| t == c).count();
    text.contains(&'\'') || text.contains(&'"') || count('(') != count(')')
}

/// Whether a word of `chars` outside its heredocs' `bodies` names what runs a script it is fed:
/// a shell, by name or path, or `eval`, `source` or `.`.
fn names_a_shell(chars: &[char], bodies: &[(usize, usize)]) -> bool {
    let mut from = 0;
    let mut around = String::new();
    for &(start, end) in bodies {
        around.extend(chars.get(from..start).unwrap_or_default());
        from = from.max(end);
    }
    around.extend(chars.get(from..).unwrap_or_default());
    around
        .split(|c: char| c.is_whitespace() || ";&|()<>`'\"{}$=\\".contains(c))
        .map(|word| word.rsplit('/').next().unwrap_or(word))
        .any(|word| is_string_shell(word) || matches!(word, "eval" | "source" | "."))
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

/// Where each line of a text last starts, as written and with its leading tabs taken off.
struct LastLines<'a> {
    whole: std::collections::HashMap<&'a [char], usize>,
    dashed: std::collections::HashMap<&'a [char], usize>,
}

impl<'a> LastLines<'a> {
    fn of(chars: &'a [char]) -> Self {
        let mut lines = Self {
            whole: std::collections::HashMap::new(),
            dashed: std::collections::HashMap::new(),
        };
        let mut from = 0;
        for line in chars.split(|&c| c == '\n') {
            lines.whole.insert(line, from);
            let tabs = line.iter().take_while(|&&c| c == '\t').count();
            lines.dashed.insert(&line[tabs..], from);
            from += line.len() + 1;
        }
        lines
    }

    /// Whether the delimiter of `heredoc` stands on a line at or after `from`.
    fn ends(&self, heredoc: &Pending, from: usize) -> bool {
        let lines = if heredoc.dash {
            &self.dashed
        } else {
            &self.whole
        };
        lines
            .get(heredoc.delim.as_slice())
            .is_some_and(|&at| at >= from)
    }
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
    /// A plain `(`, whether the word it stands in goes on past its `)`, what stands in it
    /// ([`Hashes`]), and whether that is commands or an array's values for certain ([`Certain`]).
    Group {
        in_word: bool,
        holds: Holds,
        certain: bool,
    },
    /// A backtick whose body starts here.
    Tick(usize),
    /// A `case … esac`, where a pattern's `)` closes nothing, and where in it the pass is.
    Case(CasePart),
    /// A `#` comment, to the end of its line.
    Comment,
    /// A heredoc's body, and where it starts.
    Body(Pending, usize),
}

/// What stands between a plain `(` and its `)`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Holds {
    /// Commands: a subshell's, or a process substitution's.
    Commands,
    /// An array's values: what an `=(` holds right after a name standing where a command
    /// starts. A `(` in it opens a pattern.
    Values,
    /// A pattern, which zsh reads on past a blank, so no comment begins in it.
    Pattern,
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

/// What a pass takes a `#` in doubt for ([`Certain`]).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Takes {
    /// What its best reading of the grammar says ([`HashReading::AsPlaced`]).
    AsPlaced,
    /// What it was before #9791 ([`HashReading::AsBefore`]).
    AsBefore,
    /// Text.
    Text,
    /// A comment.
    Comment,
}

impl Takes {
    /// What [`shellseg::hash_reading`] asks for now.
    fn now() -> Self {
        match shellseg::hash_reading() {
            HashReading::AsPlaced => Self::AsPlaced,
            HashReading::AsBefore => Self::AsBefore,
            HashReading::OnlyCertain | HashReading::NoComment => Self::Text,
        }
    }
}

/// **What is certain where a pass stands** (#9844): the few things that settle, whatever state
/// the shell's parser is in, that a `#` begins a comment to bash and to zsh.
///
/// Both take a `#` at the start of a token for a comment, always. It is text only inside a
/// token, and the only tokens that run on past an unquoted blank or operator are those that hold
/// something open. So a `#` that starts a word is a comment for certain unless
///
/// - it stands in a `(` that is not a subshell's, a `[[ … ]]`, a `case`'s head or pattern, or a
///   subscript; or
/// - it stands right after a `)` that ends no such subshell, a redirection's operator or an
///   escaped character; or
/// - something before it may have left the pass out of step with the shell ([`Certain::lost`]).
///
/// A `(` opens a subshell for certain only at the start of a command that nothing but a plain
/// `;`, `&`, `&&`, `||`, `|`, `|&` or newline set off. Nothing here asks whether a word stands
/// in command position: that is the guess that went wrong.
struct Certain {
    /// Where the pass may first have lost its place, from where on no `#` is certain.
    lost: Option<usize>,
    /// Whether a `(` here opens a subshell for certain.
    starts: bool,
    /// Whether the word being read began where that held.
    word_starts: bool,
    /// Whether what came last is a word or an operator a newline does not end a command after:
    /// `in`, or what ends a `case`'s branch.
    goes_on: bool,
    /// Whether a word whose own syntax takes a `(` was read, and not yet what ends its head.
    in_a_head: bool,
    /// The run of `;`, `&` and `|` being read, and whether a `<` or `>` stands right before it.
    run: String,
    after_a_redirection: bool,
    /// The stack's depth at each `[[` that may be open.
    tests: Vec<usize>,
    /// Whether a `[` glued to a word is open: a subscript bash reads on past a blank.
    in_a_subscript: bool,
}

impl Certain {
    fn new() -> Self {
        Self {
            lost: None,
            starts: true,
            word_starts: true,
            goes_on: false,
            in_a_head: false,
            run: String::new(),
            after_a_redirection: false,
            tests: Vec::new(),
            in_a_subscript: false,
        }
    }

    /// The pass may be out of step with the shell from `k` on.
    fn lose(&mut self, k: usize) {
        self.lost.get_or_insert(k);
    }

    /// A substitution's body begins.
    fn opens(&mut self) {
        (self.starts, self.goes_on) = (true, false);
        self.run.clear();
    }

    /// A word begins, and is `word` as far as it is one of a reserved word's characters.
    fn reads_a_word(&mut self, word: &str) {
        self.word_starts = self.starts;
        match word {
            "for" | "foreach" | "select" | "case" | "function" | "repeat" => self.in_a_head = true,
            "do" | "in" | "esac" | "{" => self.in_a_head = false,
            _ => {}
        }
        (self.starts, self.goes_on) = (false, word == "in");
        self.run.clear();
    }

    /// The character `c` of a command is read, `before` standing right before it.
    fn reads(&mut self, c: char, before: Option<char>) {
        match c {
            ' ' | '\t' => self.run.clear(),
            ';' | '&' | '|' => {
                if self.run.is_empty() {
                    self.after_a_redirection = matches!(before, Some('<' | '>'));
                }
                self.run.push(c);
                self.starts = !self.after_a_redirection
                    && [";", "&", "&&", "||", "|", "|&"].contains(&self.run.as_str());
                self.goes_on = !self.starts;
            }
            '\n' => {
                self.run.clear();
                self.starts |= !self.goes_on;
            }
            _ => {
                self.run.clear();
                (self.starts, self.goes_on) = (false, false);
            }
        }
    }

    /// Whether what stands in `ctx`, the innermost context, is read as commands or as an
    /// array's values for certain.
    fn in_commands(&self, stack: &[Ctx]) -> bool {
        self.lost.is_none()
            && self.tests.last() != Some(&stack.len())
            && match stack.last() {
                None | Some(Ctx::Sub(_) | Ctx::Case(CasePart::Branch)) => true,
                Some(Ctx::Group { certain, .. }) => *certain,
                _ => false,
            }
    }
}

/// Where each command substitution in `chars` closes, keyed by where its body starts: the `)`
/// that balances a `$(`, or the backtick that ends one. Quotes are read as quotes, `$' … '` with
/// its escapes, a `'` inside a double-quoted `${ … }` as a plain character, a `#` comment to its
/// line's end, a `case` pattern's `)` as no close, and a heredoc body as a shell reads one: from
/// the line after its `<<` to its delimiter's line, at any depth, with its substitutions live
/// where the delimiter is unquoted. One left open has no entry.
///
/// A `#` in a pattern's parentheses is text only where the line it stands on then reads to an
/// end ([`Closes::misread`]): no shell runs a line with a quote or a parenthesis left open, and
/// prose (`(#1, see #2)`) often leaves one. One misread is read as a comment in another pass, up
/// to [`MOST_MISREAD`] of them; a text with more stays unclosed, which the guards refuse.
fn closes(chars: &[char], takes: Takes) -> Closes {
    let moved = chars.contains(&'#')
        && (shellseg::hash_reading() == HashReading::NoComment || moves_hashes(chars));
    closes_where(chars, takes, moved)
}

/// [`closes`], for a caller that has asked [`moves_hashes`] of `chars` already: `moved` says that
/// no `#` in it is a comment for certain.
fn closes_where(chars: &[char], takes: Takes, moved: bool) -> Closes {
    let mut misread = Vec::new();
    loop {
        let found = closes_past(chars, &misread, takes, moved);
        match found.misread {
            Some(k) if misread.len() < MOST_MISREAD => misread.push(k),
            _ => return found,
        }
    }
}

/// How many `#` [`closes`] reads again as comments in one text, each a pass over it.
const MOST_MISREAD: usize = 8;

/// One pass of [`closes`], each `#` at `comments` read as a comment. `moved` says that no `#` is
/// a comment for certain ([`moves_hashes`]).
fn closes_past(chars: &[char], comments: &[usize], takes: Takes, moved: bool) -> Closes {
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
    // Where a plain `)` last closed that a word goes on past: an array's, a pattern's, or one
    // whose `(` is not in the text ([`Hashes`]).
    let mut group_closed_at = usize::MAX;
    // Whether a `(` stands open in the `case` pattern being read.
    let mut case_pattern_open = false;
    // Every such `#` was a comment's here too before #9791, and is on the second reading.
    let as_before = takes == Takes::AsBefore;
    let mut certain = Certain::new();
    // Where the last subshell that was one for certain closed: a `#` may follow it at once.
    let mut subshell_closed_at = usize::MAX;
    // Whether bash 3.2 may be out of step from here on ([`moves_an_old_bash`]).
    let mut old_bash_moved = false;
    if moved {
        certain.lose(0);
    }
    // Where the word the pass is in (or met last) began, and whether a command may start
    // there: only a name standing so makes an `=(` an array's or a `( )` a function's.
    let mut word_began = 0;
    let mut word_at_command = false;
    // The stack's depth at each `[[` still open: every plain `(` in a test holds a pattern.
    let mut tests: Vec<usize> = Vec::new();
    out.gone = vec![false; chars.len()];
    // Where each line last stands, for the reading that asks whether a heredoc's body ends.
    let last_lines = (takes == Takes::Text && chars.contains(&'#') && chars.contains(&'<'))
        .then(|| LastLines::of(chars));
    let mut k = 0;
    while k < chars.len() {
        while tests.last().is_some_and(|&depth| depth > stack.len()) {
            tests.pop(); // its context closed with the test left open
        }
        while certain.tests.last().is_some_and(|&d| d > stack.len()) {
            certain.tests.pop();
        }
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
        let quoted = matches!(
            stack.last(),
            Some(Ctx::Single | Ctx::AnsiC | Ctx::Comment | Ctx::Tick(_))
        );
        // The old arithmetic, `$[ … ]`, holds a `#` and quotes as text, and nothing here reads it;
        // and the `$` of `$$'…'` is the shell's PID's, so its quote is a plain one.
        if c == '$' && !quoted && (next == Some('[') || is_a_pids(chars, &out.gone, k, next)) {
            certain.lose(k);
        }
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
                        old_bash_moved |= stack.iter().any(|ctx| matches!(ctx, Ctx::Sub(_)))
                            && moves_an_old_bash(&chars[started..k.max(started)]);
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
                        certain.opens();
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
                    certain.opens();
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
                // zsh counts a plain `{` in one, and bash runs `${ …; }`'s commands; and whether
                // a `'` quotes in a quoted one turns on the expansion.
                if (c == '{' && !quoted)
                    || (c == '\'' && quoted)
                    || (matches!(c, ' ' | '\t' | '\n' | '|') && opens_a_brace(chars, k))
                {
                    certain.lose(k);
                }
                // Text to every shell, where a reader that knows no `${` takes it for a comment's.
                if c == '#' && BEFORE_COMMENT.contains(chars[k - 1]) {
                    out.doubts.push(k);
                    if takes == Takes::Text {
                        out.hashes_in_words.push(k);
                    }
                }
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
                        certain.opens();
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
                // Whether the word before this one began where a command may: a `( )` standing
                // apart from it is that name's function's.
                let named_at_command = word_at_command;
                if word_start && !matches!(c, ' ' | '\t' | '\n') {
                    word_began = k;
                    word_at_command = command_position;
                }
                // Whether a `(` here opens a subshell for certain, and a word here an array.
                let (starts, goes_on) = (certain.starts, certain.goes_on);
                let run_is_plain = certain.run.is_empty() || starts;
                if certain.in_a_subscript {
                    if " \t\n;&|()<>#".contains(c) {
                        certain.lose(k);
                    }
                    certain.in_a_subscript = c != ']';
                } else if c == '['
                    && before.is_some_and(|j| chars[j].is_ascii_alphanumeric() || chars[j] == '_')
                {
                    certain.in_a_subscript = true;
                }
                if word_start && !" \t\n;&|()<>".contains(c) {
                    let mut word = String::new();
                    let mut end = k;
                    while let Some(&w) = chars.get(end).filter(|&&w| is_word_char(w)) {
                        word.push(w);
                        end = past_continuations(chars, end + 1);
                    }
                    if chars.get(end).is_some_and(|e| !" \t\n;&|()<>".contains(*e)) {
                        word.clear();
                    }
                    certain.reads_a_word(&word);
                } else {
                    certain.reads(c, before.map(|j| chars[j]));
                }
                // A `case` in parentheses has a `)` in it that closes nothing, and whether a
                // `case` is one turns on where it stands.
                if c == 'c'
                    && !stack.iter().all(|ctx| matches!(ctx, Ctx::Case(_)))
                    && before.is_none_or(|j| !is_word_char(chars[j]))
                    && is_the_word_case(chars, k)
                {
                    certain.lose(k);
                }
                let after_next = || {
                    let after = past_continuations(chars, nj + 1);
                    chars.get(after).copied()
                };
                if word_start && c == '[' && next == Some('[') {
                    if after_next().is_none_or(|e| matches!(e, ' ' | '\t' | '\n')) {
                        if command_position {
                            tests.push(stack.len());
                        }
                        if certain.tests.last() != Some(&stack.len()) {
                            certain.tests.push(stack.len());
                        }
                    }
                } else if word_start
                    && c == ']'
                    && next == Some(']')
                    && certain.tests.last() == Some(&stack.len())
                    && after_next().is_none_or(|e| " \t\n;&|)<>".contains(e))
                {
                    certain.tests.pop();
                    if tests.last() == Some(&stack.len()) {
                        tests.pop();
                    }
                } else if word_start
                    && c == ']'
                    && next == Some(']')
                    && tests.last() == Some(&stack.len())
                    && after_next().is_none_or(|e| " \t\n;&|)<>".contains(e))
                {
                    tests.pop();
                }
                let in_test = tests.last() == Some(&stack.len());
                let part = match stack.last() {
                    Some(Ctx::Case(part)) => Some(*part),
                    _ => None,
                };
                let in_a_pattern = !as_before
                    && match stack.last() {
                        Some(Ctx::Group { holds, .. }) => *holds == Holds::Pattern,
                        Some(Ctx::Case(CasePart::Pattern)) => case_pattern_open,
                        _ => false,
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
                // A `#` right after an operator other than a plain one is in doubt, too.
                let surely_a_comment = c == '#'
                    && word_start
                    && before
                        .is_none_or(|j| " \t\n;&|".contains(chars[j]) || j == subshell_closed_at)
                    && (run_is_plain && certain.in_commands(&stack)
                        // Or where a `case`'s next pattern has not begun.
                        || goes_on
                            && matches!(before.map(|j| chars[j]), Some(' ' | '\t' | '\n'))
                            && matches!(stack.last(), Some(Ctx::Case(CasePart::Pattern)))
                            && certain.lost.is_none());
                match c {
                    ' ' | '\t' => {}
                    // `;;`, `;&` and `;;&` end a branch: a pattern stands next.
                    ';' if part == Some(CasePart::Branch) && matches!(next, Some(';' | '&')) => {
                        command_position = true;
                        (certain.starts, certain.goes_on) = (false, true);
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
                        if stack.is_empty() {
                            out.misread = None; // the line before is whole, and runs
                        }
                        // A reader may hand on a command with a body taken out, its delimiter's
                        // line with it (#9844). What follows is then no body, but commands. The
                        // shells do read one never ended as a body, which this only adds to.
                        if let Some(lines) = &last_lines {
                            pending.retain(|heredoc| lines.ends(heredoc, k + 1));
                        }
                        if let Some(first) = pending.pop_front() {
                            stack.push(Ctx::Body(first, k + 1));
                        }
                    }
                    '#' if word_start
                        && match takes {
                            Takes::AsPlaced | Takes::AsBefore => {
                                before != Some(group_closed_at)
                                    && (!in_a_pattern || comments.contains(&k))
                            }
                            Takes::Text => surely_a_comment || comments.contains(&k),
                            Takes::Comment => true,
                        } =>
                    {
                        if !surely_a_comment {
                            out.doubts.push(k);
                        }
                        // A newline after it ends what one before it would.
                        (certain.starts, certain.goes_on) = (starts, goes_on);
                        out.comments.push(k);
                        let end = (k..chars.len())
                            .find(|&j| chars[j] == '\n')
                            .unwrap_or(chars.len());
                        if old_bash_moved {
                            out.moved_in_an_old_bash |=
                                chars[k..end].iter().any(|c| "'\")".contains(*c));
                        }
                        old_bash_moved |= stack.iter().any(|ctx| matches!(ctx, Ctx::Double))
                            && moves_an_old_bash(&chars[k..end]);
                        stack.push(Ctx::Comment);
                    }
                    '#' => {
                        command_position = false;
                        if k > 0 && BEFORE_COMMENT.contains(chars[k - 1]) {
                            out.doubts.push(k);
                        }
                        if word_start {
                            shellseg::met_a_hash_in_doubt();
                            // Where the pass may be out of step, what is left open says nothing.
                            if before != Some(group_closed_at)
                                && (takes == Takes::AsPlaced || certain.lost.is_none())
                            {
                                out.misread.get_or_insert(k);
                            }
                            if part == Some(CasePart::Pattern) {
                                out.in_case_patterns.push(k);
                            }
                        }
                        if k > 0 && BEFORE_COMMENT.contains(chars[k - 1]) {
                            out.hashes_in_words.push(k);
                        }
                    }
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
                        certain.opens();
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
                            // A `<<` in a pattern or in arithmetic opens none, and a delimiter
                            // that holds an expansion ends where each shell says.
                            if !certain.in_commands(&stack)
                                || chars[nj + 1..end.min(chars.len())]
                                    .iter()
                                    .any(|c| "$`{}\n".contains(*c))
                            {
                                certain.lose(k);
                            }
                            jump(&mut out.gone, chars, k, nj);
                            pending.push_back(heredoc);
                            k = end;
                            continue;
                        } else {
                            certain.lose(k);
                            k = jump(&mut out.gone, chars, k, nj);
                        }
                    }
                    // A pattern's optional leading `(` opens nothing.
                    '(' if part == Some(CasePart::Pattern) => {
                        // A pattern's own group closes nothing here, though it does there.
                        if case_pattern_open || !word_start {
                            certain.lose(k);
                        }
                        out.case_opens.push(k);
                        case_pattern_open = true;
                    }
                    '(' => {
                        // A function's `()` ends a command's head, as a subshell's `)` does. It
                        // stands where a command starts, or after a name that does, in no test.
                        let empty =
                            chars[k + 1..].iter().find(|c| !matches!(c, ' ' | '\t')) == Some(&')');
                        let defines = empty
                            && !in_test
                            && before.is_none_or(|j| !"=<>".contains(chars[j]))
                            && (command_position || named_at_command);
                        let in_word = !command_position && !defines;
                        let inside_words = matches!(
                            stack.last(),
                            Some(Ctx::Group {
                                holds: Holds::Values | Holds::Pattern,
                                ..
                            })
                        );
                        // Anything that only looks like an array's, a process substitution's or
                        // a function's holds a pattern (#9806): taking one for a pattern's adds
                        // a reading, and the second reading keeps the old one.
                        let holds = match before.map(|j| chars[j]) {
                            _ if inside_words || in_test => Holds::Pattern,
                            Some('=')
                                if named_at_command
                                    && names_an_array(chars, &out.gone, word_began, before) =>
                            {
                                Holds::Values
                            }
                            Some('<' | '>')
                                if before.is_some_and(|j| {
                                    starts_a_word(chars, &out.gone, j, escaped_at)
                                }) =>
                            {
                                Holds::Commands
                            }
                            Some('=' | '<' | '>') => Holds::Pattern,
                            _ if in_word => Holds::Pattern,
                            _ => Holds::Commands,
                        };
                        let an_array = holds == Holds::Values && certain.word_starts;
                        let a_subshell = starts
                            && !certain.in_a_head
                            && next != Some('(')
                            && !matches!(stack.last(), Some(Ctx::Sub(from)) if *from == k)
                            && !inside_words;
                        let is_certain = (an_array || a_subshell) && certain.in_commands(&stack);
                        stack.push(Ctx::Group {
                            in_word,
                            holds,
                            certain: is_certain,
                        });
                        certain.starts = a_subshell;
                        command_position = true;
                    }
                    ')' => {
                        command_position = true;
                        if let Some(Ctx::Group {
                            certain: true,
                            holds: Holds::Commands,
                            ..
                        }) = stack.last()
                        {
                            subshell_closed_at = k;
                        }
                        match stack.last_mut() {
                            // A pattern's `)`: the command after it is in command position.
                            Some(Ctx::Case(part)) => {
                                out.case_patterns.push(k);
                                *part = CasePart::Branch;
                                case_pattern_open = false;
                            }
                            // A group's `)`, or one at the top level that closes nothing,
                            // records none.
                            _ => match stack.pop() {
                                Some(Ctx::Sub(from)) => {
                                    out.closes.insert(from, k);
                                    not_bare = outer_words.pop().unwrap_or(false);
                                    sub_closed_at = k;
                                    // The word goes on past a substitution's close: `$(date) case`
                                    // is no `case` (#9265).
                                    command_position = false;
                                }
                                // So does a word past its pattern's: a `(` glued to it opens
                                // another group of the word, and no subshell (#9806).
                                Some(Ctx::Group { in_word: true, .. }) if !as_before => {
                                    group_closed_at = k;
                                    command_position = false;
                                }
                                None if !as_before => group_closed_at = k,
                                _ => {}
                            },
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
        .any(|ctx| !matches!(ctx, Ctx::Comment | Ctx::Group { .. }));
    if stack.iter().all(|ctx| matches!(ctx, Ctx::Comment)) {
        out.misread = None;
    }
    // Where the pass may have lost its place, every `#` that looks like a comment's is in doubt,
    // the ones it took for quoted or for a heredoc's among them.
    if let Some(lost) = certain.lost {
        let looks =
            |k: &usize| chars[*k] == '#' && (*k == 0 || BEFORE_COMMENT.contains(chars[*k - 1]));
        let after: Vec<usize> = (lost..chars.len()).filter(looks).collect();
        if takes == Takes::Text {
            out.hashes_in_words.extend(&after);
        }
        out.doubts.extend(after);
        out.doubts.sort_unstable();
        out.doubts.dedup();
    }
    // A body left open runs to the end of the text, where it may have no line at all.
    for ctx in &stack {
        if let Ctx::Body(_, started) = ctx {
            out.bodies.push(((*started).min(chars.len()), chars.len()));
        }
    }
    out
}

/// Whether the `$` at `k` ends a `$$`, the shell's PID, with a quote right after it.
fn is_a_pids(chars: &[char], gone: &[bool], k: usize, next: Option<char>) -> bool {
    next == Some('\'')
        && (0..k)
            .rev()
            .find(|&j| !gone[j])
            .is_some_and(|j| chars[j] == '$')
}

/// Whether `k` stands right after a `${`.
fn opens_a_brace(chars: &[char], k: usize) -> bool {
    k > 1 && chars[k - 1] == '{' && chars[k - 2] == '$'
}

/// Whether the word at `k` of `chars` is `case`, line continuations taken out.
fn is_the_word_case(chars: &[char], k: usize) -> bool {
    let mut at = k;
    for letter in "case".chars() {
        if chars.get(at) != Some(&letter) {
            return false;
        }
        at = past_continuations(chars, at + 1);
    }
    chars.get(at).is_none_or(|&c| !is_word_char(c))
}

/// Whether the word from `from` up to the `=` at `equals` (`before`'s index) is an array's
/// name: `x=(` or `x+=(`, line continuations taken out.
fn names_an_array(chars: &[char], gone: &[bool], from: usize, equals: Option<usize>) -> bool {
    let Some(equals) = equals.filter(|&e| e >= from) else {
        return false;
    };
    let word: String = (from..equals)
        .filter(|&j| !gone[j])
        .map(|j| chars[j])
        .collect();
    let name = word.strip_suffix('+').unwrap_or(&word);
    let mut letters = name.chars();
    letters
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && letters.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Whether the `<` or `>` at `j` starts its word, unescaped, as one that opens a process
/// substitution does: `a<(` and `\<(` open none in zsh, and `<1-5>(` is a pattern.
fn starts_a_word(chars: &[char], gone: &[bool], j: usize, escaped_at: usize) -> bool {
    j != escaped_at
        && (0..j)
            .rev()
            .find(|&i| !gone[i])
            .is_none_or(|i| i != escaped_at && " \t\n;&|()<>".contains(chars[i]))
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
            Ctx::Group { .. } => {}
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

    #[test]
    fn a_heredoc_whose_body_starts_past_the_end_has_an_empty_one() {
        let chars: Vec<char> = "bash <<A <<B; echo $(a)#b\nx\nA".chars().collect();
        let k = chars.iter().position(|&c| c == '#').expect("a hash");
        assert!(!Hashes::of(&chars).begins_a_comment(&chars, k));
    }

    #[test]
    fn a_script_no_shell_reads_is_data_where_a_hash_in_it_is_in_doubt() {
        for data in ["f(a)#b", "f(a, #b", "a\\ #b", "``#b"] {
            assert!(Hashes::makes_data_of(data), "{data:?}");
            let before = shellseg::on_either_hash_reading(|| {
                (!Hashes::makes_data_of(data)).then_some("as before")
            });
            assert_eq!(before, Some("as before"), "{data:?}");
        }
        for read in ["a #b\nc", "f(a)", "#b"] {
            assert!(!Hashes::makes_data_of(read), "{read:?}");
        }
    }

    #[test]
    fn a_hash_in_a_case_patterns_parentheses_stays_text_without_them() {
        let read = |text: &str| scan(text, false).expect("a case").as_commands(false);
        assert_eq!(
            read("case a in (b|c #d) e;; esac"),
            "case a in  b|c _d; e;; esac"
        );
        assert_eq!(read("case a in (b) #c"), "case a in  b; #c");
    }

    /// #9791: which `#` begin a comment, as bash 3.2.57 or zsh 5.9 reads them: one that either
    /// reads as word text is word text here.
    #[test]
    fn a_hash_begins_a_comment_only_where_a_word_begins() {
        let text = |line: &str| {
            let chars: Vec<char> = line.chars().collect();
            let k = chars.iter().position(|&c| c == '#').expect("a hash");
            !Hashes::of(&chars).begins_a_comment(&chars, k)
        };
        let mut missed = Vec::new();
        for line in [
            "echo $(a)#b",
            "echo a$(a)#b",
            "cat <(a)#b",
            "echo >(a)#b",
            "cat =(a)#b",
            "echo $((1))#b",
            "echo $( (a) )#b",
            "echo $((a);(b))#b",
            "echo $(a)$(b)#b",
            "echo $(a\n)#b",
            "echo $(a)\\\n#b",
            "echo $(echo \")\")#b",
            "echo $(case x in x) a;; esac)#b",
            "echo $(cat <<E\n)\nE\n)#b",
            "x=(a)#b",
            "x+=(a)#b",
            "x=()#b",
            "[[ a =~ (a)#b ]]",
            "echo a(b)#b",
            "echo (a)#b",
            "a)#b",
            "echo \\ #b",
            "echo \\;#b",
            "echo a\\\n#b",
            "echo a#b",
            "echo a(b #c)",
            "echo (a|b #c)",
            "echo a(b|#c)",
            "echo a((b) #c)",
            "echo a((b #c))",
            ": /( #c|b)",
            ": /(b| #c)",
            ": /(#c|b)",
            ": ~/( #c|b)",
            ": a~( #c|b)",
            ": /(b)( #c|b)",
            ": /(b)a( #c|b)",
            ": /(b) a( #c|b)",
            ": /(\")\" #c|b)",
            ": /(\\) #c|b)",
            ": /( $(case x in a) b;; esac) #c|b)",
            "x=( /( #c|b) )",
            "[[ a == ( #c|b) ]]",
            "[[ a == (b)( #c) ]]",
            "! [[ a != ( #c|b) ]]",
            "if [[ a =~ ( #c|b) ]]; then d; fi",
            "x=(a(b #c))",
            "x=( (b #c) )",
            "[[ a = (b #c) ]]",
            "[[ a =~ b(a #c) ]]",
            "[[ a = a && b = (b #c) ]]",
            "case a in (a|b #c) d;; esac",
            "case a in a(b #c)) d;; esac",
            "zsh <<E\n[[ a = (b #c) ]]\nE",
            "cat <<E | /bin/zsh\necho a(b #c)\nE",
            "zsh <<A\nzsh <<'B'\necho a(b #c)\nB\nA",
            "[[ a = (b #c) ]]; d\necho 'e",
            // A group that only looks like an array's, a process substitution's or a
            // function's holds a pattern (#9806).
            "[[ a == b=( #c|a) ]]",
            "[[ a=b == a=( #c|b) ]]",
            "[[ a == ~=( #c|a) ]]",
            "[[ a == (a)=( #c|a) ]]",
            "[[ a == \\=( #c|a) ]]",
            "x=y=( #c|a)",
            ": --x=( #c|a)",
            ": /=( #c|b)",
            "[[ a == \\<( #c|a) ]]",
            "[[ a == <1-5>( #c|a) ]]",
            ": <1-5>( #c|a)",
            ": a<->( #c|b)",
            ": \\<( #c|a)",
            "[[ a ==\n( #c|a) ]]",
            "[[ a ==\n(a)( #c|a) ]]",
            "[[ a == a( )#c ]]",
            "echo $([[ a == b=( #c|a) ]])",
        ] {
            if !text(line) {
                missed.push(format!("{line:?} has no comment"));
            }
        }
        for line in [
            "#b",
            "echo #b",
            "echo $(a) #b",
            "(a)#b",
            "a; (b)#b",
            "if (a)#b",
            "time (a)#b",
            "((1))#b",
            "[[ a = a && (a)#b ]]",
            "f()#b",
            "f ( )#b",
            "case a in a)#b",
            "case a in (a)#b",
            "a;#b",
            "a|#b",
            "a&#b",
            "echo \\\\ #b",
            "echo a \\\n#b",
            "echo $(#b\n)",
            "(a #b\n)",
            "(a; (b) #b\n)",
            "x=(a #b\n)",
            "x=(\na\n#b\n)",
            "cat <(a #b\n)",
            "f() (a #b\n)",
            "echo a(b|$(c #d\n))",
            "echo a(b) #c",
            ": /(a|b) #c",
            "[[ a == a ]] #c",
            "[[ a == (a)(b) ]] #c",
            "f() { a; } #c",
            "case a in a) b #c\n;; esac",
            "x=(a)\n(b) #c",
            "x=(a); (b)#c",
            "[[ a = a #b\n]]",
            "case a in (a) b;;\n#c\n(d) e;; esac",
            "case a in a #b\n) c;; esac",
            "python3 - <<'E'\nf(a,\n  b, #c\n)\nE",
            "cat > bash.py <<'E'\nf(a, #c\n)\nE",
            "zsh <<'E'\n(a #b\n)\nE",
            "echo a(b #c's)",
            "echo a (b #c, d) it's",
            "echo a(b #c\nd",
            "x+=(a #b\n)",
            "a; x=(a #b\n)",
            "f () (a #b\n)",
            "echo a >(a #b\n)",
            "[[ a == a ]] && (a #b\n)",
        ] {
            if text(line) {
                missed.push(format!("{line:?} has a comment"));
            }
        }
        assert!(missed.is_empty(), "{}", missed.join("\n"));
    }

    /// Each `#` of `line`, as the last reading takes it: `C` for a comment's and `t` for text;
    /// and whether no reading of the line may be the shell's.
    fn on_the_last_reading(line: &str) -> (String, bool) {
        let chars: Vec<char> = line.chars().collect();
        let marks = last_of(|| {
            let hashes = Hashes::of(&chars);
            (0..chars.len())
                .filter(|&k| chars[k] == '#')
                .map(|k| {
                    if hashes.begins_a_comment(&chars, k) {
                        'C'
                    } else {
                        't'
                    }
                })
                .collect()
        });
        (marks, last_of(|| hashes_no_reading_settles(line)))
    }

    /// #9844: a `#` bash or zsh may read as text is read as text on the last reading, whatever
    /// the first takes it for.
    #[test]
    fn a_hash_that_is_no_comment_for_certain_is_also_read_as_text() {
        let mut missed = Vec::new();
        for line in [
            // A group after a redirection's operator.
            ": >& ( #|a) ; x",
            ": >&  ( #|a) ; x",
            ": >&\t\t( #|a) ; x",
            ": >& \\\n ( #|a) ; x",
            ": >|  ( #|a) ; x",
            ": >&! ( #|a) ; x",
            ": >>&! ( #|a) ; x",
            ": >&!  (a)#x ; x",
            ": >& (a)#x ; x",
            "<<< ( #|a) ; x",
            "<<<  ( #|a) ; x",
            "<<< (a)#x ; x",
            ": 2>&1 | <<< (a)#x ; x",
            "<< ( #|a) ; x",
            "<<- ( #|a) ; x",
            "true && << ( #|a) ; x",
            // A numeric glob before an operator, and what follows read as a `case`.
            "echo a(b$(: <->|case a in a) : ;; esac) #|c) ; x",
            "echo a(b$(: <->& f() case a in a) : ;; esac) #|c) ; x",
            "echo a(b$(: a<1-9>|f() case a in a) : ;; esac) #|c) ; x",
            "echo a(b$(: [[ ; f () case a in a) : ;; esac) #|c) ; x",
            "echo a(b$([[ [[ == a ]] ; f () case a in a) : ;; esac) #|c) ; x",
            // A group in a test, on a line of its own or after a prefix.
            "[[ a ==\n(a)#c ]] ; x",
            ">/dev/null [[ a ==\n( #|a) ]] ; x",
            "[[ a == a || b ==\n(a)#c ]] ; x",
            "coproc [[ a == a && x( )#c ]] ; x",
            "[[ [[ == a && x( )#c ]] ; x",
            // A `case`'s patterns.
            "case x in (a(b) #|c)) ;; esac ; x",
            "case x in a) ;| (b #c) ;; esac ; x",
            "case x in a) ;;\n(b #c) ;; esac ; x",
            "case x in a) ;; # y\n(b #c) ;; esac ; x",
            // Arithmetic, a subscript, and braces in an expansion.
            "echo $[ 1 + #a ] ; x",
            "echo $(( #a )) ; x",
            "x[ 1 #b ]=3 ; x",
            "echo ${x:-{a} #b} ; x",
            "((1<<2))\necho a(b #c) ; x",
            // A quote right after the shell's PID.
            "echo $$'\\' ; x # '",
            // What changes what a `#` is.
            "histchars='!^%'\necho # ; x",
            "zsh -is <<'E'\necho # ; x\nE",
            "zsh -o interactive <<'E'\necho # ; x\nE",
            "bash -i <<'E'\nshopt -u interactive_comments\necho # ; x\nE",
            "alias y='echo a( '\ny #b) ; x",
        ] {
            let (marks, _) = on_the_last_reading(line);
            if !marks.ends_with('t') {
                missed.push(format!("{line:?}: {marks}"));
            }
        }
        assert!(missed.is_empty(), "{}", missed.join("\n"));
    }

    #[test]
    fn a_comment_in_an_ordinary_line_is_one_for_certain() {
        let mut missed = Vec::new();
        for line in [
            "git status # check",
            "cmd >&2 # note",
            "make 2>&1 | tee log # x",
            "make >& out.log & (cd x && ls) # done",
            "true >&  2 # c",
            "cat <<<  (a) # c",
            "echo a |& (grep b # c\n)",
            "(true)#c",
            "(cd a; make) # it's (fine)",
            "(cd a\n# it's\n(make) # it's\n) # it's",
            "x=(\n a # it's\n b # it's\n)",
            "if [[ -n $x ]]; then # it's\n y # it's\nfi # it's",
            "case $x in\n a) y ;; # it's\n b|c) z ;; # it's\nesac # it's",
            "f() { # it's\n x\n} # it's",
            "for x in a b; do # it's\n y # it's\ndone # it's",
            "x=$(\n a # it's\n) # it's",
            "echo $((1 << 2)) ${x:-a} \"${y[1]}\" x[1] # it's",
            "cat <<'E' # it's\nf(a, #b\n)\nE\ny # it's",
            "bash -c 'x' -i # it's",
        ] {
            let (marks, unread) = on_the_last_reading(line);
            if !marks.ends_with('C') || unread {
                missed.push(format!("{line:?}: {marks}, unread: {unread}"));
            }
        }
        assert!(missed.is_empty(), "{}", missed.join("\n"));
    }

    /// One `#` in doubt with a quote after it can hide the next from the reading that takes both
    /// for text, and the next hides what follows it from the one that takes both for comments.
    #[test]
    fn a_line_where_one_hash_in_doubt_may_move_another_is_unread() {
        for (line, expected) in [
            ("[[ a == b # it's\n]]\n[[ a ==\n(a)#c ]] ; x # '", true),
            ("[[ a == (b #c)#d ]] ; x", true),
            ("[[ a == b # c\n]]\n[[ a ==\n(a)#c ]] ; x", false),
            ("[[ a ==\n(a)#c ]] ; x", false),
            // Where bash 3.2 ends a substitution past a quote in it, and a comment after one.
            ("echo \"$(y # '\n)\" # ' )\" ; x", true),
            ("echo $(cat <<'E'\n'\nE\n) # ' ) ; x", true),
            ("echo \"$(cat <<'E'\nit's\nE\n)\"\n# done\nx", false),
            ("echo $(y # it's\n) # it's", false),
        ] {
            assert_eq!(on_the_last_reading(line).1, expected, "{line:?}");
        }
    }

    /// #10224.
    #[test]
    fn a_comment_in_a_backticks_body_ends_with_the_body() {
        for (line, end) in [
            ("echo `a #b`; c", 10),
            ("echo `a #b\n`; c", 10),
            ("echo `a`; b #c`d", 16),
            ("echo #`a`", 9),
        ] {
            let chars: Vec<char> = line.chars().collect();
            let k = chars.iter().position(|&c| c == '#').expect("a hash");
            let last = last_of(|| Hashes::of(&chars).comment_end(&chars, k));
            assert_eq!(last, end, "{line:?}");
        }
        for (line, read) in [
            ("echo `a # b`; c", "echo $(a # b\n); c"),
            ("echo `#`; c", "echo $(#\n); c"),
            (
                "echo `a \\`b # c\\`; d`; e",
                "echo $(a \\`b # c\n\\`; d); e",
            ),
            ("echo `a#b` # c`", "echo $(a#b) # c$("),
            ("echo `a # b\nc`; d", "echo $(a # b\nc); d"),
        ] {
            assert_eq!(last_of(|| shellseg::unbacktick(line)), read, "{line:?}");
        }
        // A `#` in doubt there that may hide the body's end, and one that does not.
        for (line, unread) in [
            ("echo `y <->|(a)#'`; c", true),
            ("echo `y <->|(a)#b`; c", false),
            ("echo `y # it's`; c", false),
        ] {
            assert_eq!(on_the_last_reading(line).1, unread, "{line:?}");
        }
    }

    /// What `read` answers where each `#` in doubt is text.
    fn last_of<T>(read: impl FnOnce() -> T) -> T {
        shellseg::reading_hashes_as_text(read)
    }
}
