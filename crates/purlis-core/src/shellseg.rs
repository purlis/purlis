// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A shell command line as **argv per separately-executed command** — the substrate every
//! `PreToolUse` Bash refusal stands on.
//!
//! This is a port of `charter/hooks.py`'s `_segment_argv_parsed` and its whole transitive
//! closure: `_unbacktick`, `_ShellLexer` (a subclass of CPython's `shlex.shlex`),
//! `_NewlineKeepingStream`, `_lex`, `_split_punctuation`, `_segment_tokens`, `_resegment`,
//! `_quote_map`, `_splice_continuations` and `_fallback_segments`. Twenty definitions and
//! 565 lines of Python, measured by an AST walk over the frozen oracle.
//!
//! # Where this is called from
//!
//! [`crate::toolgate`] — `charter/hooks.py:pretooluse`'s eight refusals, in its order — and
//! through it `charter hook pretooluse` (M3.1 stage 6).
//!
//! Until that stage the switch was closed: `main.rs`'s `is_a_tool_hook` answered every word in
//! the `pretooluse`/`posttooluse` namespace with exit 2 — *block* — because a PARTIAL guard on
//! the switch turns fail-closed into allow-everything-except-the-arm-that-is-ported. It moved
//! once all eight arms were standing, and never earlier. The other eight words in that
//! namespace still block, for the same reason they always did.
//! # Why this is the piece to get exactly right
//!
//! Every refusal above it decides on `prog` and `args` taken from these segments. A boundary
//! this module invents strands a reader's operand — `cat` in one segment and the vault path in
//! another, neither of which is a read — and the guard goes from deny to **allow**. The Python
//! docstrings record four separate rounds where exactly that shipped: a quoted `)`, the `&` of
//! `2>&1`, a `{` read as a reserved word mid-command, and `str.split` erasing the newlines that
//! separate the lines of a multi-line command. Each of those is a rule here, and each has a
//! test that fails when the rule is removed.
//!
//! # The answers are CPython's, not "a POSIX shell's"
//!
//! The oracle is `shlex.shlex(posix=True, punctuation_chars="();<>|&\n")` with
//! `whitespace_split=True` and `whitespace=" \t\r"`, driven through a stream whose `readline`
//! stops *before* the newline. That state machine — not the POSIX grammar — is what the Python
//! charter refuses on, so this reproduces the state machine. Three consequences are worth
//! naming because they are not what a shell does:
//!
//! - **A run of punctuation is one token.** `);` and `)&&` and `<(` come back glued, and
//!   [`split_punctuation`] breaks them apart with the same longest-first table the fallback
//!   path uses, so the two paths cannot come to disagree about what an operator is.
//! - **Offsets are CHARACTER offsets**, because CPython indexes a `str` by character. A7 reads
//!   [`Tok::start`] and [`Tok::end`] to judge the *spelling* a command was written with, so the
//!   whole module works over `Vec<char>` rather than bytes.
//! - **`str.strip()` and `str.split()` are Python's**, which count U+001C–U+001F as whitespace
//!   where Rust's `char::is_whitespace` does not. [`crate::memstore::is_python_space`] already
//!   existed for this and is reused rather than re-derived.
//!
//! # The evidence
//!
//! The differential harness ran the frozen Python and put the same question to this module, six
//! answers at a time, over 200,000 generated command lines. Its answers are recorded
//! (`fixtures/corpora/shellseg-oracle.jsonl`, and `shellseg-generated.jsonl.gz`, a subset of the
//! generated cases chosen to reach every branch the full run reached — ADR 0046), and
//! `tests/it/the_shell_is_read_the_way_python_reads_it.rs` replays them with no Python present.
//! Nothing in either is written by hand: a rule this module gets wrong changes an answer the
//! Python already gave.
//!
//! # What stage 2 added here
//!
//! [`Quoting`] (the memoisation the oracle gets from `lru_cache`), [`posix_split`] and
//! [`shell_quote`] (CPython's `shlex.split`/`shlex.quote`, which `_split_env_chdir` and
//! `_desugar_ansi_c` call), and [`Tok::is_control_op`]/[`Tok::is_grouping`]. Everything else in
//! this file is stage 1 unchanged: the lexer now reads its three tables off a `Cfg` so the two
//! `shlex` configurations the oracle uses are one state machine rather than two.

use crate::guardcaps::MAX_NESTING;
use crate::memstore::is_python_space;
use crate::shellsubst::{BEFORE_COMMENT, Hashes};

/// The characters [`Lexer`] treats as punctuation, and which it emits as a glued RUN.
///
/// `\n` is here, and NOT in [`WHITESPACE`], because a newline separates two commands exactly
/// as `;` does. `shlex`'s default whitespace swallows it, and a multi-line Bash call — which is
/// most of them — then collapses into a single segment whose program is the first line's.
const PUNCTUATION_CHARS: &str = "();<>|&\n";

/// What the lexer drops between tokens. `\n` is deliberately absent; see [`PUNCTUATION_CHARS`].
const WHITESPACE: &str = " \t\r";

const QUOTES: &str = "'\"";
const ESCAPE: char = '\\';
/// The quotes inside which a backslash still escapes — `shlex.escapedquotes`.
const ESCAPED_QUOTES: &str = "\"";

/// `shlex`'s `wordchars` under `posix=True` with our `punctuation_chars`, reproduced exactly.
///
/// **It is inert here and is kept anyway.** Under `whitespace_split = True` both arms that
/// consult it reach the same state as the arm that would otherwise catch the character: in the
/// whitespace state a non-wordchar that is not punctuation, a quote or an escape falls to
/// `elif self.whitespace_split`, which sets the identical `token`/`state`; in the word state the
/// disjunct `whitespace_split and nextchar not in punctuation_chars` already covers every
/// wordchar, since `wordchars` and `punctuation_chars` are disjoint (CPython's `__init__`
/// translates the punctuation out of the wordchars). Kept because the port's claim is
/// "CPython's state machine", and a reader checking that claim against `shlex.py` should find
/// every table it looks for.
const WORDCHARS: &str = concat!(
    // CPython's own order, typo and all (`abcdfe…`); only membership is read.
    "abcdfeghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789_",
    "ßàáâãäåæçèéêëìíîïðñòóôõöøùúûüýþÿÀÁÂÃÄÅÆÇÈÉÊËÌÍÎÏÐÑÒÓÔÕÖØÙÚÛÜÝÞ",
    "~-./*?=",
);

/// Whether `c` is one of [`WORDCHARS`], read without searching the table for an ASCII
/// character, which is nearly every character the lexer reads (#8790).
fn is_wordchar(c: char) -> bool {
    if c.is_ascii() {
        c.is_ascii_alphanumeric() || matches!(c, '_' | '~' | '-' | '.' | '/' | '*' | '?' | '=')
    } else {
        WORDCHARS.contains(c)
    }
}

/// How a glued run breaks into the SHELL'S OWN tokens — `_OPERATOR_SPLIT_RE`, in the
/// alternation's own order, because a regex alternation takes the FIRST alternative that matches
/// and not the longest.
///
/// **What keeps `cat 2>&1 <vault>` in one segment is that `>&` is IN this table**, and that it
/// precedes the `>` that is a prefix of it. Cutting a punctuation run into operator *characters*
/// splits that command at the `&` and strands the vault path in a segment of its own: the reader
/// loses its operand, and the guard answers allow. Removing `>&` from the table, or putting the
/// bare `<`/`>` in front of the two- and three-character spellings, was each measured to change
/// thousands of answers in the differential fuzz.
///
/// The redirections stand ahead of the control operators because the Python regex is built that
/// way. That much is inert and is written down as inert: no control operator is a prefix of any
/// redirection — every redirection begins `<` or `>` — so moving the two groups past each other
/// changes no answer, measured over 20,000 fuzz cases. The ordering that is load-bearing is
/// longest-first *within* a prefix.
///
/// One table, read by [`split_punctuation`] on a lexed run and by [`resegment`] on a string that
/// never reached the tokenizer, so the parsed and the unparseable paths cannot disagree about
/// what a boundary is. The regex ends in the character class `[(){}]`, which is
/// [`GROUPING_SPLIT`] here.
const OPERATOR_ALTERNATION: [&str; 25] = [
    // `&>>` and `&>` send both streams to a file: one redirection, and no `&` that ends the
    // command before it (#7423). Before the `&` they begin with. zsh's clobber forms that end in
    // a pipe (`>>|`, `&>|`, `>&|`) are one operator, and no `|` that ends the command (round 7),
    // and so are the append-both forms `>>&`, `>>&|` and `&>>|` (round 8).
    "&>>|", ">>&|", "&>>", "&>|", ">>&", ">>|", ">&|", "&>", "<<<", "<<", "<>", "<&", ">>", ">&",
    ">|", "<", ">", // the redirections, first
    "||", "&&", ";;", ";", "|&", "|", "&", "\n", // the control operators
];

/// The regex's trailing `[(){}]`, tried after every alternative in [`OPERATOR_ALTERNATION`].
const GROUPING_SPLIT: [char; 4] = ['(', ')', '{', '}'];

/// The CONTROL operators: they end one separately-executed command and begin the next wherever
/// they stand. Membership is necessary and **not sufficient** — a token is a boundary only
/// where the shell would INTERPRET it, which [`Tok::bare`] records.
const CONTROL_OPERATORS: [&str; 8] = [";", ";;", "&&", "||", "|", "|&", "&", "\n"];

/// The GROUPING tokens, a boundary only where a shell RECOGNISES one — see [`segment_tokens`],
/// which is where position is decided.
const GROUPING: [&str; 4] = ["(", ")", "{", "}"];

/// Tokens that turn the `(` after them into a SUBSTITUTION rather than a subshell: `<(` and
/// `>(` process substitution. `$` is matched as a SUFFIX instead, because `x$(…)` lexes as `x$`.
const PROCSUB_LEAD: [&str; 2] = ["<", ">"];

/// Whether zsh would NOT run a `=(` whose `=` is at `i`, because it ends a name being assigned
/// (`a=(…)`, `a[1]=(…)`, `a+=(…)` are arrays) or follows a quote that is part of the same word
/// (`""=(…)`). Everywhere else the `=(` reads as live: zsh runs it at the start of a word, as
/// the value of an assignment (`v==(…)`) and as the operand of a `${…}` operator
/// (`${v:-=(…)}`), and bash refuses the whole command, so reading more positions as live costs
/// nothing where it does not run.
///
/// Here, beside the reader, because three walks ask it: the live-substitution walk
/// ([`crate::livesub::process_substitution_at`]), the segmenter's [`opens_equals_substitution`]
/// and the heredoc layout's substitution spans.
pub fn equals_ends_a_name(chars: &[char], i: usize) -> bool {
    let name_end = |c: char| c.is_alphanumeric() || c == '_' || c == ']';
    match i.checked_sub(1).map(|k| chars[k]) {
        Some(c) if name_end(c) || c == '"' || c == '\'' => true,
        Some('+') => i >= 2 && name_end(chars[i - 2]),
        _ => false,
    }
}

/// Whether `prev`, a bare word, and the `(` after it are zsh's `=(…)`, which runs its command
/// and hands the program a temporary file holding the output — a substitution, as `<(…)` is.
///
/// The positions are exactly the ones [`crate::livesub::process_substitution_at`] reads as
/// live, by the same test ([`equals_ends_a_name`]): the `=` begins the word
/// (`=(…)`), ends an assignment's `=` (`v==(…)`) or follows a `${…}` operator (`${v:-=(…)}`),
/// and not a name (`a=(…)`, `a[1]=(…)` and `a+=(…)` are arrays). The word is bare, so a quoted
/// part (`""=(…)`) or an escaped `=` opens nothing. The `(` must touch the `=`: `= (…)` is no
/// substitution in zsh. A `(` whose offset nothing measured (the fallback path) counts as
/// touching, which errs toward reading more segments. Checked against zsh 5.9; bash refuses
/// every one of these lines.
fn opens_equals_substitution(prev: &Tok, paren: &Tok) -> bool {
    let chars: Vec<char> = prev.text.chars().collect();
    let Some(at) = chars.len().checked_sub(1) else {
        return false;
    };
    let touching = prev.end < 0 || paren.start < 0 || prev.end == paren.start;
    chars[at] == '=' && touching && !equals_ends_a_name(&chars, at)
}

/// The quoting contexts a position can sit in. `(` and a backtick are SUBSTITUTIONS — inside
/// them quoting starts again from nothing — so they are on the stack but are not "quoted".
/// `$"…"` is not here because it opens the same `"` context an ordinary double quote does.
const QUOTED_CONTEXTS: [&str; 3] = ["'", "\"", "$'"];

/// One token, plus whether the shell would INTERPRET its text as punctuation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tok {
    pub text: String,
    /// True when the token was produced without the lexer ever entering a quote state or an
    /// escape state — that is, every character of it stood unquoted and unescaped in the
    /// source. Only a bare token can be an operator: `\)`, `')'`, `"("`, `'&&'` and a
    /// single-quoted newline are ordinary words to a shell, and a word inside a reader's argv
    /// is an operand, not a boundary.
    pub bare: bool,
    /// Where the token's first character sits in the source, in CHARACTERS, or -1 where nothing
    /// measured it. Read by A7 alone, which judges the SPELLING a command was written with:
    /// `'charter' handoff` and `charter  handoff` lex to the same two texts as the exact form,
    /// and `charter $'handoff'` to a text no reader of words recognises at all — only the
    /// source tells any of them apart.
    pub start: isize,
    /// One past the last source character of the token, or -1.
    pub end: isize,
    /// Whether an unquoted blank stood inside a `${…}` of the token, which the shell splits the
    /// expansion's value at: `${x:-gh pr merge 1}` is a whole command, and `${x:-"a b"}` one
    /// word (#7709, round 3).
    pub split_in_braces: bool,
}

impl Tok {
    fn new(text: impl Into<String>, bare: bool, start: isize, end: isize) -> Self {
        Self {
            text: text.into(),
            bare,
            start,
            end,
            split_in_braces: false,
        }
    }

    /// True when the shell would interpret this token as one of `texts`.
    pub fn is_op(&self, texts: &[&str]) -> bool {
        self.bare && texts.contains(&self.text.as_str())
    }

    /// True when the shell would interpret this token as any operator at all.
    pub fn is_any_op(&self) -> bool {
        self.bare
            && (CONTROL_OPERATORS.contains(&self.text.as_str())
                || GROUPING.contains(&self.text.as_str()))
    }

    /// True when the shell would interpret this token as a CONTROL operator — one that ends a
    /// separately-executed command. `_Tok.is_op(*_CONTROL_OPERATORS)` in the oracle.
    pub fn is_control_op(&self) -> bool {
        self.is_op(&CONTROL_OPERATORS)
    }

    /// True when the shell would interpret this token as a grouping token.
    pub fn is_grouping(&self) -> bool {
        self.is_op(&GROUPING)
    }
}

/// `_quote_map`'s answer for one line, computed ONCE.
///
/// The Python is `@functools.lru_cache(maxsize=512)`, and that cache is not decoration: the
/// callers above this module ask `_inside_quotes(line, i)` **per position**, and each of those
/// calls is an O(n) walk of the whole line. Uncached that is O(n²) per line, and
/// `_heredoc_opener_words`, `_crowded_substitutions` and `_pipeline_slice` each run one of those
/// walks. Rust has no decorator to inherit, so the memoisation is structural instead: the map is
/// built once per line and handed to everything that reads it, which is a cache that cannot
/// miss and needs no size.
#[derive(Clone, Debug)]
pub struct Quoting {
    flags: Vec<bool>,
}

impl Quoting {
    /// [`quote_map`] for `line`, kept for as long as the caller reads it.
    pub fn of(line: &str) -> Self {
        Self {
            flags: quote_map(line),
        }
    }

    /// `_inside_quotes`: whether offset `at` sits inside quotes.
    ///
    /// Python's `flags[at] if 0 <= at < len(flags) else flags[-1]`, and the `else` is reachable
    /// in both directions: a negative offset and an offset past the end both answer with the
    /// state at END of input. The map has one more entry than the line has characters, so
    /// `at == line.chars().count()` is an ordinary in-range read of that same last entry.
    pub fn inside(&self, at: isize) -> bool {
        // `(0..n).contains(&at)` rather than `at >= 0 && at < n`: the same test, written the way
        // clippy asks for it.
        let n = self.flags.len() as isize;
        if (0..n).contains(&at) {
            self.flags[at as usize]
        } else {
            self.at_end()
        }
    }

    /// The state at end of input — whether a quote is still open.
    pub fn at_end(&self) -> bool {
        // `quote_map` always returns `n + 1` entries, so there is always a last one.
        *self.flags.last().unwrap_or(&false)
    }

    /// The raw flags, one per character plus the end.
    pub fn flags(&self) -> &[bool] {
        &self.flags
    }
}

/// What `shlex` raises, and the only thing [`lex`] can fail with. `_segment_argv_parsed` owns
/// the fallback; nothing above it may read an error as "no command here".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LexError {
    /// `ValueError("No closing quotation")`.
    NoClosingQuotation,
    /// `ValueError("No escaped character")`.
    NoEscapedCharacter,
}

/// `shlex`'s state, as the state machine spells it: `' '`, `None`, `'a'`, `'c'`, a quote
/// character, or the escape character.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum St {
    Space,
    Eof,
    Word,
    Punct,
    Quote(char),
    Esc(char),
    /// Inside bash's ANSI-C quotation `$'…'`, which [`Cfg::bash_quoting`] turns on. Its text is
    /// gathered raw and decoded by [`ansi_c_decode`] when the closing quote arrives.
    Ansi,
}

/// The character source the lexer reads, whose `readline` stops BEFORE the newline instead of
/// consuming it.
///
/// `shlex` ends a comment by calling `instream.readline()`. With `\n` as an operator that would
/// swallow the separator too, and `echo a # note` + newline + `cat <vault>` would go back to
/// being one segment whose program is `echo` — the comment bypass in a second spelling.
struct NewlineKeepingStream {
    s: Vec<char>,
    i: usize,
}

impl NewlineKeepingStream {
    fn read1(&mut self) -> Option<char> {
        let c = self.s.get(self.i).copied();
        if c.is_some() {
            self.i += 1;
        }
        c
    }

    /// Everything up to the next `\n`, leaving the `\n` itself in the stream.
    fn readline(&mut self) {
        let end = self.s[self.i..]
            .iter()
            .position(|&c| c == '\n')
            .map_or(self.s.len(), |off| self.i + off);
        self.i = end;
    }
}

/// The three `shlex.shlex` tables this module instantiates in two different ways.
///
/// One state machine, two configurations, because the oracle uses two: `_ShellLexer` for a
/// command line, and CPython's own `shlex.split` inside `_split_env_chdir` for `env -S`'s packed
/// string. Writing the second as a second machine is how two readings of one construct come to
/// disagree — the mistake this whole area keeps paying for — so it is the same code with a
/// different table.
#[derive(Clone, Copy)]
struct Cfg {
    /// What is dropped between tokens.
    whitespace: &'static str,
    /// What is emitted as a glued RUN. Empty for `shlex.split`, which has no punctuation
    /// characters at all, so its lexer never reaches the punctuation state.
    punctuation: &'static str,
    /// Whether `#` begins a comment. `shlex.split(s)` is `comments=False`, so its `commenters`
    /// is empty and its `readline` is never reached.
    comments: bool,
    /// Whether the three quoting forms `shlex` does not know are read the way the shell reads
    /// them: `$'…'` decoded ([`ansi_c_decode`]), `$"…"` read as `"…"`, and a live
    /// backslash-newline removed. Only a command line is read that way; `shlex.split`'s callers
    /// (`env -S`, a git alias body) hand the string to programs that do not do it.
    bash_quoting: bool,
}

/// `_ShellLexer`: what a charter command line is read with.
const SHELL_CFG: Cfg = Cfg {
    whitespace: WHITESPACE,
    punctuation: PUNCTUATION_CHARS,
    comments: true,
    bash_quoting: true,
};

/// CPython's `shlex.split(s)`: `posix=True`, `whitespace_split=True`, `comments=False`, and no
/// `punctuation_chars`, which leaves `whitespace` at `shlex`'s default — the newline INCLUDED,
/// unlike the command-line reading above.
///
/// `wordchars` differs too (CPython only adds `~-./*?=` and removes the punctuation when
/// `punctuation_chars` is truthy), and the difference is inert for the same reason
/// [`WORDCHARS`] is inert here at all: under `whitespace_split` both arms that consult it reach
/// the same state as the arm that would otherwise catch the character, and with no punctuation
/// characters the disjunct `whitespace_split and nextchar not in punctuation_chars` is simply
/// true. So one table serves both.
const SPLIT_CFG: Cfg = Cfg {
    whitespace: " \t\r\n",
    punctuation: "",
    comments: false,
    bash_quoting: false,
};

/// `shlex.shlex` in posix mode, plus the three things `_ShellLexer` changes about it.
struct Lexer {
    cfg: Cfg,
    instream: NewlineKeepingStream,
    /// Which `#` go on with a word, where the lexer stands between words (#9791).
    hashes: Hashes,
    state: St,
    /// The token being read. One buffer for the whole line, cleared at each token's end, so a
    /// token costs one allocation, its own text, rather than one for each time it grows (#8790).
    token: String,
    pushback_chars: Vec<char>,
    bare: bool,
    start: isize,
    end: isize,
    /// How many unquoted, unescaped `$` end the token so far. A `$'` or `$"` opens a bash
    /// quotation only when this is ODD: `$$` is the shell's PID, so `$$'x'` is the PID and a
    /// plain `'x'`, and `$$$'x'` is the PID and an ANSI-C `$'x'` (checked against bash).
    dollars: usize,
    /// `bare` and `start` as they stood before the escape being read, so a backslash-newline
    /// that the shell removes leaves the token as though it had never been there.
    before_esc: (bool, isize),
    /// The raw text of the `$'…'` being read, escapes still in it.
    ansi: Vec<char>,
    /// How many parameter expansions (`${t%%|*}`) the word is inside, the outermost and each
    /// nested `${` in it. While it is more than none, a blank or an operator character is part of
    /// the word, as the shell reads it (#7709).
    braces: usize,
    /// Where the outermost `${` of the word was opened: the stream's cursor, the characters
    /// pushed back, the token's length, its `bare`, `start` and quoting just past the `{`, and
    /// whether a `${…}` the word closed before this one held a blank. A `${` that does not
    /// close on its line, or that holds a substitution, is read again from there the way it
    /// always was, and keeps what the closed one said (#7709, round 4).
    brace_mark: Option<BraceMark>,
    /// Whether this word's `${` was read again that way, so that no `${` in it is one word.
    braces_off: bool,
    /// How far into the stream a `${` that was read again had been read: no `${` opened before
    /// there is read as one word, since it was inside that one and is read again with it. Kept
    /// across words, so that each character is read at most twice and a line of unclosed `${`
    /// costs its length, not its square (#7709, round 2).
    braces_read_to: usize,
    /// Up to where (exclusive) a `${` that held a substitution, and so was read again the old
    /// way, may still be open to the shell ([`crate::paramword::closing_brace`]), or
    /// `usize::MAX` where its end cannot be found for certain. A comment the old reading drops
    /// before there may be none to the shell, so the line cannot be read (#7849, #8598 round 2).
    contested_to: usize,
    /// Whether the word held an unquoted blank inside its `${…}` ([`Tok::split_in_braces`]).
    split_in_braces: bool,
    /// Whether the word held an unquoted `;`, `&`, `|`, `<` or `>` inside its `${…}`, outside a
    /// trim pattern: the shell does not split a value there, but `eval`, `sh -c` or a pipe to a
    /// shell reads one as a line, so the line is read the old way too ([`on_either_reading`],
    /// #7709, round 5).
    operator_in_braces: bool,
    /// Where each `${…}` the word is inside has got to, outermost first.
    in_braces: Vec<InBrace>,
    /// How many of [`Lexer::in_braces`], from the outermost, a nested `${` has already made
    /// [`InBrace::Rest`]: a level never leaves `Rest`, so the next nested `${` marks only the
    /// levels above, and a word of many nested `${` is read in linear time.
    rest_below: usize,
}

/// How far into a `${…}` the lexer has read: an operator character in its trim pattern gives no
/// text, so `f=${t%%|*}` (#7709) is read once, and one anywhere else may be run (round 5).
///
/// **Only a pattern that is certainly a trim is one** (round 6): a `%` or `#` right after a
/// NAME, a positional parameter's digits, or one of the special parameters `@*?-$`. After a
/// `!` it never is, since `${!#}` is the last positional parameter and `${!#:+…}` gives text,
/// and after a leading `#` neither, since `${##}` is a length. Whatever is not certain is
/// [`InBrace::Rest`], and the line is read the old way too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InBrace {
    /// Before any character of its parameter.
    Start,
    /// A NAME so far.
    Name,
    /// A positional parameter's digits so far.
    Digits,
    /// One special parameter, `@`, `*`, `?`, `-` or `$`.
    Special,
    /// A `%`, `%%`, `#` or `##` pattern, which only trims the value.
    Trim,
    /// Anything else: a default, an alternative, a substitution, a subscript, a length, an
    /// indirection.
    Rest,
}

impl InBrace {
    /// Where `c`, read here, leaves the `${…}`.
    fn after(self, c: char) -> Self {
        match (self, c) {
            (Self::Start, c) if c.is_ascii_alphabetic() || c == '_' => Self::Name,
            (Self::Start, c) if c.is_ascii_digit() => Self::Digits,
            (Self::Start, '@' | '*' | '?' | '-' | '$') => Self::Special,
            (Self::Name, c) if c.is_ascii_alphanumeric() || c == '_' => Self::Name,
            (Self::Digits, c) if c.is_ascii_digit() => Self::Digits,
            (Self::Name | Self::Digits | Self::Special, '%' | '#') => Self::Trim,
            (Self::Trim, _) => Self::Trim,
            _ => Self::Rest,
        }
    }
}

/// Where a word's outermost `${` opened ([`Lexer::brace_mark`]).
struct BraceMark {
    at: usize,
    pushed: Vec<char>,
    len: usize,
    bare: bool,
    start: isize,
    quoted: bool,
    split_in_braces: bool,
    operator_in_braces: bool,
}

impl Lexer {
    fn new(cmd: &str, cfg: Cfg) -> Self {
        let s: Vec<char> = cmd.chars().collect();
        Self {
            cfg,
            hashes: if cfg.comments {
                Hashes::of(&s)
            } else {
                Hashes::default()
            },
            instream: NewlineKeepingStream { s, i: 0 },
            state: St::Space,
            token: String::new(),
            pushback_chars: Vec::new(),
            bare: true,
            start: -1,
            end: -1,
            dollars: 0,
            before_esc: (true, -1),
            ansi: Vec::new(),
            braces: 0,
            brace_mark: None,
            braces_off: false,
            braces_read_to: 0,
            contested_to: 0,
            split_in_braces: false,
            operator_in_braces: false,
            in_braces: Vec::new(),
            rest_below: 0,
        }
    }

    /// Every `self.state = …` in `read_token` goes through `_ShellLexer`'s property setter, and
    /// this is that setter. It is the whole mechanism behind `bare`, `start` and `end`.
    fn set_state(&mut self, value: St) {
        // `shlex` sets `state` to the quote character it is inside, or to the escape character
        // it is honouring, and to nothing else that is not a plain word/punctuation marker — so
        // this catches quoting wherever it appears in the token, including a quote glued to the
        // middle of one.
        if matches!(value, St::Quote(_) | St::Esc(_) | St::Ansi) {
            self.bare = false;
        }
        // The same transition says where the token STARTS. `shlex` leaves whitespace on the
        // token's first character, and that is the last character read from the stream: a
        // character `shlex` pushed back at the end of the previous token was read from the
        // stream and is not re-read, so the cursor is already one past it either way.
        if self.state == St::Space && value != St::Space && self.start < 0 {
            self.start = self.instream.i as isize - 1;
        }
        // And where it ENDS. Leaving a word or a punctuation run for whitespace, the lexer has
        // just read the one character that ended the token — a blank it drops, or a character it
        // pushes back — so the token ends one before the cursor; at the end of the input, at it.
        if matches!(self.state, St::Word | St::Punct) && matches!(value, St::Space | St::Eof) {
            self.end = self.instream.i as isize - if value == St::Space { 1 } else { 0 };
        }
        self.state = value;
    }

    /// Whether the `{` just read opens a parameter expansion (#7709): it follows a `$` the word
    /// holds unquoted and unescaped, and the next character begins one, a name, a digit or one of
    /// `#?@*!$-`. A bash 5.3 `${ …; }` or `${| …; }`, which runs a command, is left to the
    /// reading it always had, which splits it at its operators.
    fn opens_a_parameter_expansion(&self) -> bool {
        if !self.cfg.bash_quoting
            || self.braces_off
            || BRACES_OFF.get()
            || self.dollars.is_multiple_of(2)
            || self.instream.i < self.braces_read_to
        {
            return false;
        }
        self.next_begins_a_parameter()
    }

    /// Whether the character after the one just read begins a parameter expansion's name: a
    /// letter, a digit or one of `#?@*!$-`. A blank, a newline or a `|` after `${` opens a bash
    /// 5.3 funsub instead, which runs a command.
    fn next_begins_a_parameter(&self) -> bool {
        let next = self
            .pushback_chars
            .last()
            .or_else(|| self.instream.s.get(self.instream.i));
        next.is_some_and(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '_' | '#' | '?' | '@' | '*' | '!' | '$' | '-')
        })
    }

    /// A shell begins a comment at `#` only where a WORD BEGINS. `shlex` honours it mid-word
    /// too and swallows the rest of the line, so `echo hi#; cat <vault>` — which runs the `cat`
    /// in bash — lexed as a lone `echo hi` and every later command became invisible.
    fn commenters(&self) -> &'static str {
        if self.cfg.comments && self.state == St::Space {
            "#"
        } else {
            ""
        }
    }

    /// CPython's `shlex.read_token`, with `_ShellLexer`'s overrides folded in.
    fn read_token(&mut self) -> Result<Option<String>, LexError> {
        self.bare = true; // per token, not per lex
        self.start = -1;
        self.end = -1;
        self.dollars = 0;
        self.braces = 0;
        self.brace_mark = None;
        self.braces_off = false;
        self.split_in_braces = false;
        self.operator_in_braces = false;
        self.in_braces.clear();
        self.rest_below = 0;
        let mut quoted = false;
        let mut escapedstate = St::Space;
        loop {
            let nextchar = match self.pushback_chars.pop() {
                Some(c) => Some(c),
                None => self.instream.read1(),
            };
            match self.state {
                St::Eof => {
                    self.token.clear();
                    break;
                }
                St::Space => {
                    let Some(c) = nextchar else {
                        self.set_state(St::Eof);
                        break;
                    };
                    if self.cfg.whitespace.contains(c) {
                        if !self.token.is_empty() || quoted {
                            break;
                        }
                        continue;
                    } else if self.commenters().contains(c) {
                        if self.instream.i <= self.contested_to {
                            // Inside a `${` the shell may still be reading, a `#` is no comment:
                            // what the old reading drops here the shell may run. Neither reading
                            // is the shell's, so no guard can read the line (#8598 round 2).
                            met_an_unreadable_line();
                        }
                        // The last character read, and not one of those still pushed back.
                        let at = self.instream.i - 1 - self.pushback_chars.len();
                        if self.hashes.in_a_word(at) {
                            self.token.clear();
                            self.token.push(c);
                            self.set_state(St::Word);
                        } else {
                            self.instream.readline();
                        }
                    } else if c == ESCAPE {
                        escapedstate = St::Word;
                        self.before_esc = (self.bare, self.start);
                        self.set_state(St::Esc(c));
                    } else if is_wordchar(c) {
                        self.token.clear();
                        self.token.push(c);
                        self.set_state(St::Word);
                    } else if self.cfg.punctuation.contains(c) {
                        self.token.clear();
                        self.token.push(c);
                        self.set_state(St::Punct);
                    } else if QUOTES.contains(c) {
                        self.set_state(St::Quote(c));
                    } else {
                        // `whitespace_split` is true, so this is the arm that catches
                        // everything else, and it is the same assignment `wordchars` makes.
                        self.token.clear();
                        self.token.push(c);
                        self.dollars = usize::from(c == '$');
                        self.set_state(St::Word);
                    }
                }
                St::Quote(q) => {
                    quoted = true;
                    let Some(c) = nextchar else {
                        return Err(LexError::NoClosingQuotation);
                    };
                    if c == q {
                        self.set_state(St::Word);
                    } else if c == ESCAPE && ESCAPED_QUOTES.contains(q) {
                        escapedstate = St::Quote(q);
                        self.before_esc = (self.bare, self.start);
                        self.set_state(St::Esc(c));
                    } else {
                        self.token.push(c);
                    }
                }
                St::Esc(e) => {
                    let Some(c) = nextchar else {
                        return Err(LexError::NoEscapedCharacter);
                    };
                    if c == '\n' && self.cfg.bash_quoting {
                        // A live backslash-newline: the shell removes both before it reads a
                        // word, outside quotes and inside `"…"` alike, so `c\<newline>at` runs
                        // `cat` and `"$\<newline>(x)"` runs `x`. It is not quoting, so the token
                        // is left as bare as it was; and one that stood between two words
                        // belongs to neither.
                        (self.bare, self.start) = self.before_esc;
                        if escapedstate == St::Word && self.token.is_empty() && !quoted {
                            self.set_state(St::Space);
                        } else {
                            self.state = escapedstate;
                        }
                        continue;
                    }
                    self.dollars = 0;
                    // In posix shells, only the quote itself or the escape character may be
                    // escaped within quotes.
                    if let St::Quote(q) = escapedstate
                        && c != e
                        && c != q
                    {
                        self.token.push(e);
                    }
                    self.token.push(c);
                    self.set_state(escapedstate);
                }
                St::Ansi => {
                    let Some(c) = nextchar else {
                        return Err(LexError::NoClosingQuotation);
                    };
                    if c == '\'' {
                        let raw = std::mem::take(&mut self.ansi);
                        self.token.push_str(&ansi_c_decode(&raw));
                        self.set_state(St::Word);
                    } else if c == ESCAPE {
                        // The escaped character is taken whatever it is, so `\'` does not close.
                        let Some(next) =
                            self.pushback_chars.pop().or_else(|| self.instream.read1())
                        else {
                            return Err(LexError::NoClosingQuotation);
                        };
                        self.ansi.push(c);
                        self.ansi.push(next);
                    } else {
                        self.ansi.push(c);
                    }
                }
                St::Word | St::Punct => {
                    // A `${` that never closes, or that holds a substitution, is read from its
                    // `{` on as it always was: split at its operators, so that the commands a
                    // `$(…)`, a `` `…` ``, a `<(…)` or a zsh `=(…)` in it runs stay segments
                    // of their own, and an unclosed one reads as the recorded answers read it.
                    // A nested bash 5.3 funsub (`${ …; }`, `${| …; }`) runs commands too. A
                    // newline does not end one: bash, dash and zsh read a `${` across lines, a
                    // `#` in it included, so a quote on a line that would be a comment outside
                    // it still opens (#7849). The newline makes the line read the old way as
                    // well ([`on_either_reading`]), so a `${` a heredoc's body leaves open still
                    // hides nothing after the delimiter (`bash <<'EOF'`, #7709, round 4).
                    if self.state == St::Word
                        && self.braces > 0
                        && nextchar.is_none_or(|c| {
                            matches!(c, '(' | '`')
                                || (c == '{'
                                    && self.dollars % 2 == 1
                                    && !self.next_begins_a_parameter())
                        })
                        && let Some(mark) = self.brace_mark.take()
                    {
                        // The shell reads a `${` across lines whatever it holds, and a `#` in it
                        // begins no comment, where the old reading drops the rest of the line
                        // (#8598 round 2). Where its end is not found, the old reading is not
                        // trusted to the end of the input.
                        let body = mark.at.saturating_sub(mark.pushed.len());
                        if nextchar.is_some() && body >= self.contested_to {
                            self.contested_to =
                                crate::paramword::closing_brace(&self.instream.s, body)
                                    .unwrap_or(usize::MAX);
                        }
                        self.braces_read_to = self.braces_read_to.max(self.instream.i);
                        self.instream.i = mark.at;
                        self.pushback_chars = mark.pushed;
                        // `mark.len` is a byte length taken right after the `{` was pushed, and
                        // the token never shrinks below it while the mark lives, so this cut is on
                        // a char boundary. `String::truncate` panics off one: keep that true.
                        self.token.truncate(mark.len);
                        (self.bare, self.start, quoted) = (mark.bare, mark.start, mark.quoted);
                        self.braces = 0;
                        self.in_braces.clear();
                        self.rest_below = 0;
                        self.braces_off = true;
                        self.split_in_braces = mark.split_in_braces;
                        self.operator_in_braces = mark.operator_in_braces;
                        self.dollars = 0;
                        continue;
                    }
                    let Some(c) = nextchar else {
                        self.set_state(St::Eof);
                        break;
                    };
                    if self.state == St::Word
                        && self.braces > 0
                        && (QUOTES.contains(c) || c == ESCAPE)
                    {
                        // A quote or an escape inside a parameter's name is no parameter a trim
                        // can follow: dash ends `${y\}#|…}` at the escaped `}` and runs the rest
                        // (round 6 review).
                        if let Some(
                            top @ (InBrace::Start
                            | InBrace::Name
                            | InBrace::Digits
                            | InBrace::Special),
                        ) = self.in_braces.last_mut()
                        {
                            *top = InBrace::Rest;
                        }
                    }
                    if self.state == St::Word
                        && self.braces > 0
                        && !QUOTES.contains(c)
                        && c != ESCAPE
                    {
                        // Inside `${…}` the word runs to the first unquoted `}`, past blanks and
                        // operator characters. bash and dash count only a nested `${` on the way:
                        // a bare `{` opens nothing, so `${s#{}` ends at its first `}`. zsh counts
                        // every `{`, so it reads such a line as fewer commands, never more.
                        let here = self.in_braces.last().copied();
                        match c {
                            '{' if self.dollars % 2 == 1 => {
                                // A nested `${` makes no enclosing `${` certainly a trim: dash
                                // ends a bad substitution at its first `}`, so `${${y}%…}` and
                                // `${x%${z${y}}|…}` close early and run what follows. Every
                                // `${` it sits in is read the old way too (round 6 review).
                                let depth = self.in_braces.len();
                                if let Some(above) =
                                    self.in_braces.get_mut(self.rest_below.min(depth)..)
                                {
                                    above.fill(InBrace::Rest);
                                }
                                self.rest_below = depth;
                                self.braces += 1;
                                self.in_braces.push(InBrace::Start);
                            }
                            '{' if self.dollars > 0 => {
                                // `$${`: bash reads the PID and a plain `{`, but a shell that
                                // counted it as a nested `${` would end the word elsewhere, so
                                // nothing after it is certainly a trim (round 6).
                                if let Some(top) = self.in_braces.last_mut() {
                                    *top = InBrace::Rest;
                                }
                            }
                            '}' => {
                                self.braces -= 1;
                                self.in_braces.pop();
                                self.rest_below = self.rest_below.min(self.in_braces.len());
                            }
                            c if WHITESPACE.contains(c) => self.split_in_braces = true,
                            // The shell splits a value at a newline as at a blank, and `eval`
                            // or `sh -c` ends a command there, as at a `;`.
                            '\n' => {
                                self.split_in_braces = true;
                                self.operator_in_braces = true;
                            }
                            ';' | '&' | '|' | '<' | '>' if here != Some(InBrace::Trim) => {
                                self.operator_in_braces = true;
                            }
                            _ => {}
                        }
                        if c != '{'
                            && c != '}'
                            && let Some(top) = self.in_braces.last_mut()
                        {
                            *top = top.after(c);
                        }
                        self.dollars = if c == '$' { self.dollars + 1 } else { 0 };
                        self.token.push(c);
                        continue;
                    }
                    if self.cfg.whitespace.contains(c) {
                        self.set_state(St::Space);
                        if !self.token.is_empty() || quoted {
                            break;
                        }
                        continue;
                    } else if self.commenters().contains(c) {
                        // Unreachable: `commenters()` is empty outside the whitespace state,
                        // which is the narrowing `_ShellLexer` exists for. Kept so the shape of
                        // CPython's machine is visible where a reader looks for it.
                        self.instream.readline();
                        self.set_state(St::Space);
                        if !self.token.is_empty() || quoted {
                            break;
                        }
                        continue;
                    } else if self.state == St::Punct {
                        if self.cfg.punctuation.contains(c) {
                            self.token.push(c);
                        } else {
                            if !self.cfg.whitespace.contains(c) {
                                self.pushback_chars.push(c);
                            }
                            self.set_state(St::Space);
                            break;
                        }
                    } else if QUOTES.contains(c) {
                        if self.cfg.bash_quoting && self.dollars % 2 == 1 {
                            // `$'…'` and `$"…"`: the `$` is part of the quotation, not the word.
                            self.token.pop();
                            if c == '\'' {
                                quoted = true;
                                self.dollars = 0;
                                self.set_state(St::Ansi);
                                continue;
                            }
                        }
                        self.dollars = 0;
                        self.set_state(St::Quote(c));
                    } else if c == ESCAPE {
                        escapedstate = St::Word;
                        self.before_esc = (self.bare, self.start);
                        self.set_state(St::Esc(c));
                    } else if is_wordchar(c)
                        || QUOTES.contains(c)
                        || !self.cfg.punctuation.contains(c)
                    {
                        let opens = c == '{' && self.opens_a_parameter_expansion();
                        self.dollars = if c == '$' { self.dollars + 1 } else { 0 };
                        self.token.push(c);
                        if opens {
                            self.braces = 1;
                            self.in_braces = vec![InBrace::Start];
                            self.rest_below = 0;
                            self.brace_mark = Some(BraceMark {
                                at: self.instream.i,
                                pushed: self.pushback_chars.clone(),
                                len: self.token.len(),
                                bare: self.bare,
                                start: self.start,
                                quoted,
                                split_in_braces: self.split_in_braces,
                                operator_in_braces: self.operator_in_braces,
                            });
                        }
                    } else {
                        self.pushback_chars.push(c);
                        self.set_state(St::Space);
                        if !self.token.is_empty() || quoted {
                            break;
                        }
                        continue;
                    }
                }
            }
        }
        if self.split_in_braces || self.operator_in_braces {
            // For [`on_either_reading`]: a word of any reading that holds a `${`.
            SPLIT_IN_BRACES.set(true);
        }
        let result = self.token.clone();
        self.token.clear();
        // posix: an empty token that was never quoted is end of input, and `''` is a real token.
        if !quoted && result.is_empty() {
            return Ok(None);
        }
        Ok(Some(result))
    }
}

/// `cmd` as [`Tok`]s, or the error `shlex` raises on genuinely unbalanced quoting.
pub fn lex(cmd: &str) -> Result<Vec<Tok>, LexError> {
    let mut lexer = Lexer::new(cmd, SHELL_CFG);
    let mut out = Vec::new();
    loop {
        match lexer.read_token()? {
            // `None`, not `""`: `cat ''` produces a real empty token.
            None => return Ok(out),
            Some(text) => out.push(Tok {
                split_in_braces: lexer.split_in_braces,
                ..Tok::new(text, lexer.bare, lexer.start, lexer.end)
            }),
        }
    }
}

/// CPython's `shlex.split(s)` — **not** [`lex`].
///
/// `_split_env_chdir` calls it on the string `env -S` packs a whole command into, and it is a
/// different reading from a command line's: no punctuation characters (so `;` is an ordinary
/// word character rather than an operator), no comments, and a newline is plain whitespace.
/// Only the texts come back; `bare` and the offsets mean nothing on this path and the oracle
/// discards them too.
pub fn posix_split(s: &str) -> Result<Vec<String>, LexError> {
    let mut lexer = Lexer::new(s, SPLIT_CFG);
    let mut out = Vec::new();
    loop {
        match lexer.read_token()? {
            None => return Ok(out),
            Some(text) => out.push(text),
        }
    }
}

/// The text of an ANSI-C quotation `$'…'` — `raw` is what stood between the quotes, escapes
/// still in it — as the shell hands it to the program.
///
/// Every guard matches the words a program receives, and `$'\x67it'` is `git` to the shell, so
/// the one reader behind them all has to decode it: a guard that saw `$\x67it` saw no program at
/// all. Checked against GNU bash 3.2.57 and 5.2.21 and zsh 5.9 with `printf '%s|'`:
///
/// - `\a \b \e \E \f \n \r \t \v \\ \' \" \?` are the characters they name;
/// - `\NNN` is one to three OCTAL digits and `\xHH` one or two hex digits, each ONE BYTE (so
///   `\777` is `0xff`, and `\303\251` is the two bytes of `é`); bash also reads `\x{…}`, all the
///   hex digits inside the braces, as one byte;
/// - `\uHHHH` and `\UHHHHHHHH` are one to four and one to eight hex digits naming a character,
///   written as UTF-8 (bash 4.2 and later, and zsh; bash 3.2 leaves them as written, and reading
///   them decoded there costs nothing but a refusal);
/// - `\x`, `\u` and `\U` with no digit after them stay as written, and so does a trailing `\c`;
/// - a NUL ends the quotation's text: `$'gi\0x't` is `git`, because bash builds the word from C
///   strings.
///
/// **Where the two shells part, the reading that names something wins.** Claude Code runs a
/// command in the user's shell, and that is zsh on a Mac. An escape bash does not know (`\q`)
/// keeps its backslash in bash and loses it in zsh, and zsh does not know `\cX` (bash's control
/// character) at all: `$'\cat'` is `^At` to bash and `cat` to zsh. Bash's reading there is a
/// backslash or a control character, which names no program and no path, so the reader takes
/// zsh's, and a guard sees the `cat` zsh runs.
///
/// Bytes that are not UTF-8 (`\377`) come back as U+FFFD, since a word here is a `String`. No
/// name a guard matches is spelled with one.
pub fn ansi_c_decode(raw: &[char]) -> String {
    fn hex(c: char) -> Option<u32> {
        c.to_digit(16)
    }
    /// Up to `max` hex digits from `raw[*i..]`, or `None` when there is not even one.
    fn hex_run(raw: &[char], i: &mut usize, max: usize) -> Option<u32> {
        let mut value: Option<u32> = None;
        let mut taken = 0;
        while taken < max
            && let Some(d) = raw.get(*i).copied().and_then(hex)
        {
            value = Some(value.unwrap_or(0).wrapping_mul(16).wrapping_add(d));
            *i += 1;
            taken += 1;
        }
        value
    }
    fn push_char(out: &mut Vec<u8>, c: char) {
        let mut buf = [0u8; 4];
        out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
    }
    let mut out: Vec<u8> = Vec::new();
    let mut i = 0usize;
    while i < raw.len() {
        let c = raw[i];
        i += 1;
        if c != '\\' || i >= raw.len() {
            push_char(&mut out, c);
            continue;
        }
        let e = raw[i];
        i += 1;
        let byte: Option<u8> = match e {
            'a' => Some(0x07),
            'b' => Some(0x08),
            'e' | 'E' => Some(0x1b),
            'f' => Some(0x0c),
            'n' => Some(b'\n'),
            'r' => Some(b'\r'),
            't' => Some(b'\t'),
            'v' => Some(0x0b),
            '\\' | '\'' | '"' | '?' => Some(e as u8),
            '0'..='7' => {
                let mut v = e as u32 - '0' as u32;
                let mut taken = 1;
                while taken < 3
                    && let Some(d) = raw.get(i).and_then(|c| c.to_digit(8))
                {
                    v = v * 8 + d;
                    i += 1;
                    taken += 1;
                }
                Some((v & 0xff) as u8)
            }
            'x' if raw.get(i) == Some(&'{') => {
                i += 1;
                let v = hex_run(raw, &mut i, usize::MAX).unwrap_or(0);
                if raw.get(i) == Some(&'}') {
                    i += 1;
                }
                Some((v & 0xff) as u8)
            }
            'x' => match hex_run(raw, &mut i, 2) {
                Some(v) => Some(v as u8),
                None => {
                    out.extend_from_slice(b"\\x");
                    continue;
                }
            },
            'u' | 'U' => {
                let max = if e == 'u' { 4 } else { 8 };
                match hex_run(raw, &mut i, max) {
                    Some(0) => Some(0),
                    Some(v) => {
                        push_char(&mut out, char::from_u32(v).unwrap_or('\u{fffd}'));
                        continue;
                    }
                    None => {
                        out.push(b'\\');
                        push_char(&mut out, e);
                        continue;
                    }
                }
            }
            // bash's `\cX`, read as zsh reads it — see above. A trailing `\c` is `\c` to bash
            // and `c` to zsh; the same rule takes zsh's.
            _ => {
                push_char(&mut out, e);
                continue;
            }
        };
        match byte {
            Some(0) => break,
            Some(b) => out.push(b),
            None => {}
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `s` as the words a POSIX shell makes of a string it is handed whole — [`posix_split`]'s
/// reading, plus the quoting forms [`lex`] reads the way the shell does (`$'…'`, `$"…"`, a
/// backslash-newline).
///
/// For a string that a SHELL runs rather than a program splitting it by its own rules: a git
/// alias that begins `!` is handed to `sh -c`, and `!$'\x67it' checkout` switches branches as
/// surely as `!git checkout` (checked with git 2.50 and macOS's `/bin/sh`). `posix_split` stays
/// the reading for `env -S` and a plain alias, whose programs do none of this.
pub fn shell_split(s: &str) -> Result<Vec<String>, LexError> {
    let mut lexer = Lexer::new(
        s,
        Cfg {
            bash_quoting: true,
            ..SPLIT_CFG
        },
    );
    let mut out = Vec::new();
    loop {
        match lexer.read_token()? {
            None => return Ok(out),
            Some(text) => out.push(text),
        }
    }
}

/// The characters `shlex.quote` leaves alone: `[\w@%+=:,./-]` under `re.ASCII`, so `\w` is
/// exactly ASCII alphanumerics and `_` — a Unicode letter is NOT safe and gets quoted.
fn quote_safe(c: char) -> bool {
    c.is_ascii_alphanumeric() || "_@%+=:,./-".contains(c)
}

/// CPython's `shlex.quote`: `s` as one shell word.
///
/// `_desugar_ansi_c` rewrites a decoded `$'…'` through this, which is what restores the token
/// boundary bash sees. The empty string becomes `''`, a string of only safe characters is
/// returned untouched, and anything else is single-quoted with each `'` spelled `'"'"'`.
pub fn shell_quote(s: &str) -> String {
    if s.is_empty() {
        return "''".to_string();
    }
    if s.chars().all(quote_safe) {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len() + 2);
    out.push('\'');
    for c in s.chars() {
        if c == '\'' {
            out.push_str("'\"'\"'");
        } else {
            out.push(c);
        }
    }
    out.push('\'');
    out
}

/// `cmd` with backtick substitutions rewritten as `$( … )` — the same construct.
///
/// Alternating: the first unescaped backtick opens, the next closes. An odd count leaves the
/// last one open, which [`segment_tokens`] closes at end of input — the same place a shell would
/// report the error, and the segment is still SEEN.
///
/// A backtick inside single quotes is literal to a shell and is rewritten here anyway. The cost
/// is a token whose text reads `$(x)` instead of `` `x` `` inside an argument that is never
/// split, which is why this is safe to do before quoting is known.
///
/// **A comment in a backtick's body ends at the backtick that closes the body**, where one in a
/// `$( … )` runs to the end of its line (#10224). So a body that may hold a comment on its last
/// line has a newline written before its `)`, and before an escaped backtick, which closes a
/// body inside it. A `#` that was no comment is then followed by a blank line and nothing else.
/// Only the reading that takes each `#` in doubt for text does so
/// ([`on_either_hash_reading`]): the ones before it read the line as they always have, and ask
/// for that one.
pub fn unbacktick(cmd: &str) -> String {
    // `_BACKTICK_RE` is `(?<!\\)` + a backtick, and `re.split` on it yields the pieces between,
    // joined again with `$(` and `)` in turn: one pass that writes each backtick's replacement
    // in its place reads the same (#8790).
    if !cmd.contains('`') {
        return cmd.to_string();
    }
    let mut out = String::with_capacity(cmd.len() + cmd.len() / 8);
    let mut opens = true;
    let mut before = None;
    // Whether a `#` that may begin a comment stands before on this line of the body.
    let mut commented = false;
    for c in cmd.chars() {
        if c == '`' && before != Some('\\') {
            if std::mem::take(&mut commented) {
                if hashes_read_as_text() {
                    out.push('\n');
                } else {
                    met_a_hash_that_reads_otherwise_as_text();
                }
            }
            out.push_str(if opens { "$(" } else { ")" });
            opens = !opens;
        } else if c == '`' && commented && hashes_read_as_text() {
            commented = false;
            // Before the backslashes that escape it.
            let escaped = out.trim_end_matches('\\').len();
            out.insert(escaped, '\n');
            out.push(c);
        } else {
            commented = match c {
                '\n' => false,
                '#' if !opens => {
                    commented || before.is_none_or(|b| b == '`' || BEFORE_COMMENT.contains(b))
                }
                _ => commented,
            };
            out.push(c);
        }
        before = Some(c);
    }
    out
}

/// `_OPERATOR_SPLIT_RE.split`: the pieces of `text`, separators included, longest-first,
/// redirections ahead of the control operator of the same spelling. Empty pieces are kept so a
/// caller tracking offsets can add their length; [`split_punctuation`] drops them.
fn operator_split(text: &[char]) -> Vec<Vec<char>> {
    /// The length of the alternative that matches at `text[i]`, in the alternation's order, or
    /// `None`. Leftmost-longest is NOT the rule — the regex takes the FIRST alternative that
    /// matches, and the table is ordered so that is also the longest.
    fn matches_at(text: &[char], i: usize) -> Option<usize> {
        for pat in OPERATOR_ALTERNATION {
            let len = pat.chars().count();
            if i + len <= text.len() && text[i..i + len].iter().copied().eq(pat.chars()) {
                return Some(len);
            }
        }
        GROUPING_SPLIT.contains(&text[i]).then_some(1)
    }

    let mut out = Vec::new();
    let mut last = 0usize;
    let mut i = 0usize;
    while i < text.len() {
        match matches_at(text, i) {
            Some(len) => {
                out.push(text[last..i].to_vec());
                out.push(text[i..i + len].to_vec());
                i += len;
                last = i;
            }
            None => i += 1,
        }
    }
    out.push(text[last..].to_vec());
    out
}

/// `toks` with the lexer's glued punctuation RUNS broken into the SHELL'S OWN tokens.
///
/// Not into individual operator *characters*: `>&` is one alternative of
/// [`OPERATOR_ALTERNATION`] and stands in front of the `>` that is its prefix, so the `&` stays
/// part of the redirection instead of becoming a boundary that strands `cat 2>&1 <vault>`'s
/// operand.
///
/// Only tokens made ENTIRELY of punctuation characters are touched, so a real argument is never
/// rewritten — and only **bare** runs. A quoted `'();'` is one word to a shell, and splitting it
/// into three boundaries is not a conservative error: it strands a reader's operand in a segment
/// of its own, which is a false ALLOW (`cat '()' <vault>` printed a vault). The pieces inherit
/// `bare`, since a run that was unquoted is unquoted character by character.
pub fn split_punctuation(toks: Vec<Tok>) -> Vec<Tok> {
    let mut out = Vec::with_capacity(toks.len());
    for t in toks {
        // Every punctuation character is ASCII, so a run of them is as many bytes as characters,
        // and only a run is read as characters (#8790).
        if t.bare && t.text.len() > 1 && t.text.chars().all(|c| PUNCTUATION_CHARS.contains(c)) {
            let chars: Vec<char> = t.text.chars().collect();
            // Each piece starts where it sits inside the run, so a split token's offset stays an
            // offset into the source. The advance is outside the `if` because Python's is, and
            // because the general shape is right; in a run it is also inert, since every
            // character of a run matches some alternative and the pieces BETWEEN the separators
            // are therefore all empty.
            let mut at = t.start;
            for p in operator_split(&chars) {
                if !p.is_empty() {
                    let text: String = p.iter().collect();
                    out.push(Tok::new(text, true, at, at + p.len() as isize));
                }
                at += p.len() as isize;
            }
        } else {
            out.push(t);
        }
    }
    out
}

/// Tokens as **argv per separately-executed command**, parentheses understood.
///
/// Shared by both of [`segment_argv_parsed`]'s paths, so the parsed and the unparseable answers
/// cannot disagree about what a boundary is.
///
/// Three kinds of token end a segment: the control operators, the braces of a group, and the
/// parenthesis of a SUBSHELL — each only where the shell would INTERPRET it, which
/// [`Tok::is_op`] answers and a quoted or escaped character never satisfies.
///
/// A parenthesis that opens a **substitution** — `$( … )`, `<( … )`, `>( … )` — is not a
/// boundary in the same sense, and treating it as one was a bypass rather than a gap:
/// `cat $(echo <vault>)` segments into `cat $` and `echo <vault>` under a plain boundary rule,
/// neither half of which is a read of the vault. So a substitution yields an **additional inner
/// segment** while the **enclosing segment keeps accumulating** the same tokens. Both readings
/// are needed: the inner one is what runs (`echo $(cat <vault>)`), and the outer one is where
/// its output lands (`cat $(echo <vault>)`).
///
/// **Being unquoted is not enough to make a token a boundary — POSITION decides too.** `{` and
/// `}` are RESERVED WORDS, recognised only where a command word is expected; everywhere else
/// bash passes them through as ordinary arguments, so `cat { <vault>` is ONE command that prints
/// the vault. A parenthesis is judged the same way — bash only closes a subshell that is open,
/// and `cat ( x` is a syntax error rather than a boundary. Keeping the segment whole is the
/// conservative direction: a reader holds on to its operand.
pub fn segment_tokens(toks: Vec<Tok>) -> Vec<Vec<String>> {
    joined_segments(toks).into_iter().map(|s| s.argv).collect()
}

/// One segment of [`segment_tokens`], with the operators on either side of it.
///
/// `before` is what ended the previous segment at the same nesting level (`None` at the start of
/// the line or of a substitution, `"("` just inside a subshell), and `after` is the token that
/// ended this one (`None` at the end of the line). A `)` that closes a subshell or a
/// substitution is `after` for the segment it closes. The plane-root guards read these to tell a
/// `cd` whose failure stops what follows (`cd x && …`) from one whose failure does not (#345).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JoinedSegment {
    pub argv: Vec<String>,
    pub before: Option<String>,
    pub after: Option<String>,
    /// It stands inside a substitution or a `{ … }` group: a move in it may not run, or runs
    /// in a subshell (#8742 round 6). A line that does not lex marks every segment so.
    pub enclosed: bool,
    /// How many `( … )` subshells it stands in: a move in one does not outlive it.
    pub subshells: usize,
    /// How many `{ … }` groups are open around it, at any level (#9000): a group runs in the
    /// shell that reads it, so a balanced one can be read straight through.
    pub groups: usize,
    /// It stands inside a substitution, whose moves never outlive it (#9000).
    pub substituted: bool,
    /// Its own words ([`Reading::own`]) are all assignments, each unquoted, so it runs no
    /// program: `id=$(…)` runs only its substitution, whose commands are segments of their own,
    /// and the words of it [`JoinedSegment::argv`] hands out are not a command of this one.
    pub assigns_only: bool,
    /// Its own words ([`Reading::own`]), each substitution one word in its place, where they are
    /// not [`JoinedSegment::argv`]: a command after assignments a substitution fills
    /// (`x=$(…) git …`) is here (O5). Empty where they are the words handed out, as on every
    /// segment of a plain line: [`JoinedSegment::own_words`] gives them either way.
    pub own: Vec<String>,
}

impl JoinedSegment {
    /// The segment's own words: [`JoinedSegment::own`], or [`JoinedSegment::argv`] where they
    /// are the same.
    pub fn own_words(&self) -> &[String] {
        if self.own.is_empty() {
            &self.argv
        } else {
            &self.own
        }
    }
}

/// [`segment_tokens`] with each segment's [`JoinedSegment::before`] and
/// [`JoinedSegment::after`]. The argv are exactly [`segment_tokens`]' — that function is this
/// one with the operators dropped.
pub fn joined_segments(toks: Vec<Tok>) -> Vec<JoinedSegment> {
    walk_segments(toks)
        .0
        .into_iter()
        .map(|w| w.joined)
        .collect()
}

std::thread_local! {
    /// Whether [`lex`] reads every `${` as it always did, split at its blanks and operators:
    /// the second reading of [`on_either_reading`].
    static BRACES_OFF: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Whether [`lex`] has made a word in whose `${…}` an unquoted blank stood
    /// ([`Tok::split_in_braces`]), or an operator character outside a trim pattern, since the
    /// innermost [`on_either_reading`] began.
    static SPLIT_IN_BRACES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Whether [`walk_segments`] reads no `case`, as a reader that knows none: the reading of
    /// [`on_either_reading`] for a line one did read (#9273 round 2).
    static CASES_OFF: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Whether a walk has read a `case` as the shell does since the innermost
    /// [`on_either_reading`] began ([`met_a_case`]).
    static READ_A_CASE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Whether a text that does not lex is split into lines with its comments read
    /// ([`line_split`]): the further reading of [`on_either_reading`] for one whose split they
    /// change (#9810).
    static COMMENTS_READ: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Whether a comment has changed how a text that does not lex is split into lines since the
    /// innermost [`on_either_reading`] began.
    static A_COMMENT_MOVED_A_LINE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// How every `#` is read now: which of [`on_either_hash_reading`]'s readings this is.
    static HASHES: std::cell::Cell<HashReading> =
        const { std::cell::Cell::new(HashReading::AsPlaced) };
    /// Whether a reader has met a `#` that not every reading takes for the same thing since the
    /// innermost [`on_either_hash_reading`] began ([`met_a_hash_in_doubt`]).
    static READ_A_HASH: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Whether a reader has met one since then that the reading which takes each `#` in doubt for
    /// text takes otherwise than this one ([`met_a_hash_that_reads_otherwise_as_text`]).
    static WANTS_TEXT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Whether a text read since then may change what a `#` is to the shell that reads it, or to
    /// another it hands a script ([`met_a_text_that_moves_hashes`]).
    static MOVES_HASHES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Whether an [`on_either_hash_reading`] is reading: one inside it leaves the last reading
    /// to it.
    static READING_HASHES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Whether the line being judged may define a function anywhere
    /// ([`reading_as_before_where_a_function_may_be_defined`]): every text of it is read as
    /// before O5 (round 5).
    static AS_BEFORE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// **`read`, with every text of `line` read as the guards read it before O5 where `line` may
/// define a function anywhere** ([`may_define_a_function`], O5 round 5): the walker hands out
/// a segment's own words as its words and no segment as one that only assigns, so no guard
/// reads a command behind a filled assignment apart, or lets a read through for that, in the
/// line or in any text it hands on.
pub fn reading_as_before_where_a_function_may_be_defined<T>(
    line: &str,
    read: impl FnOnce() -> T,
) -> T {
    if AS_BEFORE.get() || !may_define_a_function(line) {
        return read();
    }
    struct Restore;
    impl Drop for Restore {
        fn drop(&mut self) {
            AS_BEFORE.set(false);
        }
    }
    AS_BEFORE.set(true);
    let _restore = Restore;
    read()
}

/// Whether [`reading_as_before_where_a_function_may_be_defined`] holds now.
pub(crate) fn reading_as_before() -> bool {
    AS_BEFORE.get()
}

/// **`judge`, and, when a `${…}` it read held an unquoted blank or operator character, `judge`
/// again with every `${` read as it always was** (#7709, rounds 4 and 5): split at its blanks
/// and its operators. What the
/// first reading finds stands; where it finds nothing, the second's answer is the answer.
///
/// The shell splits what such an expansion gives into words, and a program or a script handed
/// them may run them, wherever the word stands: after a redirection, behind `env`, `timeout`,
/// `find -exec` or `ssh`, or handed to `eval`. No guard is to see fewer commands than bash
/// runs, so a line the `${` reading would show a guard as fewer words is read the old way too.
/// And `eval`, `sh -c` or a pipe to a shell reads a value as a line, so a `;`, `&`, `|`, `<`
/// or `>` in one counts as a blank does (`eval ${x:-cat<f}`, round 5). A line whose `${…}`
/// holds neither, or holds an operator only in a `%` or `#` trim pattern, which gives no text
/// (`f=${t%%|*}`, the line #7709 was filed for), is read once. Nests: inside a second reading, `judge` is read once, already the old way.
///
/// **And where a walk read a `case` as the shell does, `judge` again, both ways, with no `case`
/// read** (#9273 round 2): as every guard read the line before #9267, so that reading the
/// `case` only ever adds to what is refused. A `case` misread, one in a heredoc body or one
/// never closed, can hide no command that reading finds.
///
/// **And where a comment changes how a text that does not lex is split into lines, `judge` once
/// more with the comments read** (#9810): a quote in a comment opens nothing, so the line after
/// it is a command of its own. The split that knows no comment is judged first, as it always
/// was, so this too only ever adds to what is refused.
///
/// **And where a `#` was read as word text that was a comment before #9791, all of that again
/// with it read as a comment** ([`on_either_hash_reading`]).
pub fn on_either_reading<T>(judge: impl FnMut() -> Option<T>) -> Option<T> {
    read_twice(judge, Option::is_some, Option::or)
}

/// **`judge` on both readings of [`on_either_reading`], and `both` of the two answers** (#7709,
/// round 6): for an answer that is a list or a grade, where the first reading's answer is not
/// the whole of it. `both` gets the first reading's answer, then the old reading's. A line
/// whose `${…}` holds no blank or operator outside a trim pattern, and in which no `case` was
/// read, is read once.
pub fn on_both_readings<T>(judge: impl FnMut() -> T, both: impl Fn(T, T) -> T) -> T {
    read_twice(judge, |_| false, both)
}

/// **`judge`, and, where a reader in it met a `#` that looks like a comment's and is not certain
/// to be one ([`crate::shellsubst::Hashes`]), `judge` again with each such `#` read as a comment,
/// and once more with each read as text** (#9791, #9844). Which it is turns on what the shell has
/// read so far, which no reader here follows for certain: a misread one costs a refusal, and
/// never hides a command. Where bash reads one as text and zsh as a comment (`x=(a)#b`), what
/// either runs is judged.
pub fn on_either_hash_reading<T>(judge: impl FnMut() -> Option<T>) -> Option<T> {
    read_twice_hashes(judge, &Option::is_some, &Option::or)
}

/// `judge` on every reading of [`on_either_reading`], the answers put together by `both`, until
/// one is `settled`.
fn read_twice<T>(
    mut judge: impl FnMut() -> T,
    settled: impl Fn(&T) -> bool,
    both: impl Fn(T, T) -> T,
) -> T {
    read_twice_hashes(
        || read_twice_comments(&mut judge, &settled, &both),
        &settled,
        &both,
    )
}

/// `judge`, and again on each further [`HashReading`] where a reader met a `#` in doubt and the
/// answers so far are not `settled`, all put together by `both`. Inside another second reading it
/// is read once: the reading around that one reads it every way.
///
/// **Only the outermost takes a `#` in doubt for text.** One inside it may be asked of a part
/// another reading cut out of the command, such as a line of a script in another language, where
/// a `#` stands as no shell reads it. It reports the doubt, and the outermost reads the whole
/// command again, cutting it as that reading does.
fn read_twice_hashes<T>(
    mut judge: impl FnMut() -> T,
    settled: &impl Fn(&T) -> bool,
    both: &impl Fn(T, T) -> T,
) -> T {
    if hash_reading() != HashReading::AsPlaced
        || COMMENTS_READ.get()
        || CASES_OFF.get()
        || BRACES_OFF.get()
    {
        return judge();
    }
    let _restore = (
        KeepsOuter::new(&READ_A_HASH),
        KeepsOuter::new(&WANTS_TEXT),
        KeepsOuter::new(&MOVES_HASHES),
    );
    let outermost = !READING_HASHES.replace(true);
    let _reading = outermost.then(EndsReadingHashes::default);
    let mut answer = judge();
    if READ_A_HASH.get() && !settled(&answer) {
        let _reading = ReadsHashes::as_(HashReading::AsBefore);
        answer = both(answer, judge());
    }
    if outermost && WANTS_TEXT.get() && !settled(&answer) {
        let _reading = ReadsHashes::as_(if MOVES_HASHES.get() {
            HashReading::NoComment
        } else {
            HashReading::OnlyCertain
        });
        answer = both(answer, judge());
    }
    answer
}

/// `judge`, and again with the comments read ([`CommentsRead`]) where one changed how a text was
/// split into lines and the first answer is not `settled`, each reading in turn
/// [`read_twice_cases`], the answers put together by `both`. Inside another's further reading the
/// report is left to the outer one, which makes this reading itself.
fn read_twice_comments<T>(
    mut judge: impl FnMut() -> T,
    settled: &impl Fn(&T) -> bool,
    both: &impl Fn(T, T) -> T,
) -> T {
    if COMMENTS_READ.get() || BRACES_OFF.get() || CASES_OFF.get() {
        return read_twice_cases(judge, settled, both);
    }
    let _restore = KeepsOuter::new(&A_COMMENT_MOVED_A_LINE);
    let first = read_twice_cases(&mut judge, settled, both);
    if !A_COMMENT_MOVED_A_LINE.get() || settled(&first) {
        return first;
    }
    let second = {
        let _comments = CommentsRead::on();
        read_twice_cases(&mut judge, settled, both)
    };
    both(first, second)
}

/// `judge`, and again with no `case` read where a walk read one ([`CasesOff`]) and the first
/// answer is not `settled`, each reading in turn [`read_twice_braces`], the answers put together
/// by `both`.
fn read_twice_cases<T>(
    mut judge: impl FnMut() -> T,
    settled: &impl Fn(&T) -> bool,
    both: &impl Fn(T, T) -> T,
) -> T {
    if BRACES_OFF.get() || CASES_OFF.get() {
        return read_twice_braces(judge, settled, both);
    }
    let _restore = KeepsOuter::new(&READ_A_CASE);
    let first = read_twice_braces(&mut judge, settled, both);
    if !READ_A_CASE.get() || settled(&first) {
        return first;
    }
    let second = {
        let _no_case = CasesOff::on();
        read_twice_braces(&mut judge, settled, both)
    };
    both(first, second)
}

/// `judge`, and again the old way where a `${…}` it read asked for that and the first answer is
/// not `settled`, the two answers put together by `both`.
fn read_twice_braces<T>(
    mut judge: impl FnMut() -> T,
    settled: &impl Fn(&T) -> bool,
    both: &impl Fn(T, T) -> T,
) -> T {
    if BRACES_OFF.get() {
        return judge();
    }
    let _restore = KeepsOuter::new(&SPLIT_IN_BRACES);
    let first = judge();
    let split = SPLIT_IN_BRACES.get();
    if !split || settled(&first) {
        return first;
    }
    let second = {
        let _old_way = BracesOff::on();
        judge()
    };
    both(first, second)
}

/// Which of [`on_either_reading`]'s readings is read now: whether [`lex`] reads every `${` the
/// old way, whether [`walk_segments`] reads no `case`, whether the line is read as before O5,
/// how every `#` is read, and whether comments are read where a text that
/// does not lex is split. A cache of what a text reads as keys on it, since the text alone no
/// longer says.
pub(crate) fn reading_now() -> ReadingNow {
    (
        BRACES_OFF.get(),
        CASES_OFF.get(),
        AS_BEFORE.get(),
        hash_reading(),
        COMMENTS_READ.get(),
    )
}

/// Ends the outermost [`on_either_hash_reading`], a panic's unwinding included.
#[derive(Default)]
struct EndsReadingHashes;

impl Drop for EndsReadingHashes {
    fn drop(&mut self) {
        READING_HASHES.set(false);
    }
}

/// How a reader takes a `#` that looks like a comment's: [`on_either_hash_reading`]'s readings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum HashReading {
    /// As [`crate::shellsubst`] places it, by its best reading of the grammar around it.
    AsPlaced,
    /// As before #9791: a comment wherever what stands right before it looks like a word's end.
    AsBefore,
    /// A comment only where it is one for certain, in bash and zsh, and text everywhere else.
    OnlyCertain,
    /// Text everywhere: the line may change what a `#` is ([`met_a_text_that_moves_hashes`]).
    NoComment,
}

/// How every `#` is read now ([`on_either_hash_reading`]).
pub(crate) fn hash_reading() -> HashReading {
    HASHES.get()
}

/// Whether each `#` in doubt is read as text now, the reading every rule of #9844 and #10224
/// holds on: the ones before it are what they were, so nothing is refused less.
pub(crate) fn hashes_read_as_text() -> bool {
    matches!(
        hash_reading(),
        HashReading::OnlyCertain | HashReading::NoComment
    )
}

/// Reports to the innermost [`on_either_hash_reading`] that a reader met a `#` that one reading
/// takes for a comment and another for text ([`crate::shellsubst::Hashes`]).
pub(crate) fn met_a_hash_in_doubt() {
    READ_A_HASH.set(true);
}

/// Reports to the innermost [`on_either_hash_reading`] that a text reads otherwise where each
/// `#` in doubt is text ([`hashes_read_as_text`]), so that the line is judged on that one too.
/// Asked for only there, since most lines with a `#` in them read alike on it.
pub(crate) fn met_a_hash_that_reads_otherwise_as_text() {
    WANTS_TEXT.set(true);
}

/// `read`, each `#` in doubt taken for text.
#[cfg(test)]
pub(crate) fn reading_hashes_as_text<T>(read: impl FnOnce() -> T) -> T {
    let _reading = ReadsHashes::as_(HashReading::OnlyCertain);
    read()
}

/// Reports to the innermost [`on_either_hash_reading`] that a text may change what a `#` is to a
/// shell ([`crate::shellsubst::Hashes`]), so that no `#` of it, or of a script it hands on, is a
/// comment for certain.
pub(crate) fn met_a_text_that_moves_hashes() {
    met_a_hash_that_reads_otherwise_as_text();
    MOVES_HASHES.set(true);
}

/// [`reading_now`]'s answer.
pub(crate) type ReadingNow = (bool, bool, bool, HashReading, bool);

/// Reports to the innermost [`on_either_reading`] that a walk read a `case` as the shell does
/// ([`walk_segments`]), as a reading kept from before does again on a hit.
fn met_a_case() {
    READ_A_CASE.set(true);
}

/// What a reading met that [`on_either_reading`] reads again: what a cache keeps with a
/// reading, to report it again on a hit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Met {
    /// A `case` read as the shell does ([`met_a_case`]).
    pub(crate) a_case: bool,
    /// A `#` in doubt ([`met_a_hash_in_doubt`]).
    pub(crate) a_hash: bool,
    /// A text that reads otherwise with each `#` in doubt as text
    /// ([`met_a_hash_that_reads_otherwise_as_text`]).
    pub(crate) wants_text: bool,
    /// A text that may change what a `#` is ([`met_a_text_that_moves_hashes`]).
    pub(crate) moves_hashes: bool,
    /// A comment changed how a text that does not lex is split into lines (#9810).
    pub(crate) a_comment: bool,
    /// [`lex`] split a word inside a `${…}`, or read an operator character in one outside a trim
    /// pattern ([`SPLIT_IN_BRACES`]).
    pub(crate) split: bool,
}

impl Met {
    /// Reports it again, as the reading it was kept with did.
    pub(crate) fn report(self) {
        if self.a_case {
            met_a_case();
        }
        if self.a_hash {
            met_a_hash_in_doubt();
        }
        if self.wants_text {
            met_a_hash_that_reads_otherwise_as_text();
        }
        if self.moves_hashes {
            met_a_text_that_moves_hashes();
        }
        if self.a_comment {
            A_COMMENT_MOVED_A_LINE.set(true);
        }
        if self.split {
            SPLIT_IN_BRACES.set(true);
        }
    }
}

/// `read`, and what a reader inside it [`Met`].
pub(crate) fn met_within<T>(read: impl FnOnce() -> T) -> (T, Met) {
    let _restore = (
        KeepsOuter::new(&READ_A_CASE),
        KeepsOuter::new(&READ_A_HASH),
        KeepsOuter::new(&WANTS_TEXT),
        KeepsOuter::new(&MOVES_HASHES),
        KeepsOuter::new(&A_COMMENT_MOVED_A_LINE),
        KeepsOuter::new(&SPLIT_IN_BRACES),
    );
    let answer = read();
    let met = Met {
        a_case: READ_A_CASE.get(),
        a_hash: READ_A_HASH.get(),
        wants_text: WANTS_TEXT.get(),
        moves_hashes: MOVES_HASHES.get(),
        a_comment: A_COMMENT_MOVED_A_LINE.get(),
        split: SPLIT_IN_BRACES.get(),
    };
    (answer, met)
}

/// **No `case` is read as the shell reads it while this lives** ([`on_either_reading`]), and
/// one is again once it is dropped, a panic's unwinding included.
struct CasesOff;

impl CasesOff {
    fn on() -> Self {
        CASES_OFF.set(true);
        Self
    }
}

impl Drop for CasesOff {
    fn drop(&mut self) {
        CASES_OFF.set(false);
    }
}

/// **Every `#` is read one way while this lives** ([`on_either_hash_reading`]), and as placed
/// again once it is dropped, a panic's unwinding included.
struct ReadsHashes;

impl ReadsHashes {
    fn as_(reading: HashReading) -> Self {
        HASHES.set(reading);
        Self
    }
}

impl Drop for ReadsHashes {
    fn drop(&mut self) {
        HASHES.set(HashReading::AsPlaced);
    }
}

/// **A text that does not lex is split into lines with its comments read while this lives**
/// ([`on_either_reading`], #9810), and as before once it is dropped, a panic's unwinding
/// included.
struct CommentsRead;

impl CommentsRead {
    fn on() -> Self {
        COMMENTS_READ.set(true);
        Self
    }
}

impl Drop for CommentsRead {
    fn drop(&mut self) {
        COMMENTS_READ.set(false);
    }
}

/// **Every `${` is read the old way while this lives** ([`on_either_reading`]), and as before
/// once it is dropped, a panic's unwinding included.
struct BracesOff;

impl BracesOff {
    fn on() -> Self {
        BRACES_OFF.set(true);
        Self
    }
}

impl Drop for BracesOff {
    fn drop(&mut self) {
        BRACES_OFF.set(false);
    }
}

/// **A flag one scope reports to the scope around it** ([`read_twice`], [`unread_within`]):
/// cleared while this lives, then set again where it was set before or the scope set it. A
/// panic's unwinding puts back only what was there before, so a reading a panic ended leaves
/// nothing behind for the next one on the thread (#9256).
struct KeepsOuter {
    flag: &'static std::thread::LocalKey<std::cell::Cell<bool>>,
    outer: bool,
}

impl KeepsOuter {
    fn new(flag: &'static std::thread::LocalKey<std::cell::Cell<bool>>) -> Self {
        let outer = flag.replace(false);
        Self { flag, outer }
    }
}

impl Drop for KeepsOuter {
    fn drop(&mut self) {
        let inner = !std::thread::panicking() && self.flag.get();
        self.flag.set(self.outer || inner);
    }
}

std::thread_local! {
    /// Whether a walk on this thread has met a string nested past [`MAX_NESTING`] since the
    /// innermost [`too_deep_within`] began: [`walk_segments`] sets it, and only that reads it.
    static TOO_DEEP: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Whether what [`TOO_DEEP`] reports was a part of a line whose end could not be found for
    /// certain ([`met_an_unreadable_line`]): set only with it.
    static NO_END: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Why a reader inside [`unread_within`] could not read a line whole.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unread {
    /// A string nested past [`MAX_NESTING`] ([`met_a_string_too_deep`]).
    TooDeep,
    /// A part of the line whose end could not be found for certain
    /// ([`met_an_unreadable_line`]).
    NoEnd,
}

/// Runs `read`, and says whether any walk inside it met a string whose substitutions nest past
/// [`MAX_NESTING`] (#1355), or a part of the line it could not read ([`unread_within`]).
///
/// Such a walk is not read whole ([`walk_segments`]), so whatever was decided on it is not a
/// decision: the caller refuses the call as too big to check, whatever `read` answered. Every
/// guard is run inside this ([`crate::toolgate::verdict`]), so a string a guard derives from a
/// command and reads in turn (heredocs stripped, a double-quoted body, a shell's `-c` script)
/// is held to the cap as the command itself is, with no derivation to keep in step. Nests: an
/// inner call reports its own walks and leaves the outer one's answer standing.
pub fn too_deep_within<T>(read: impl FnOnce() -> T) -> (T, bool) {
    let (answer, unread) = unread_within(read);
    (answer, unread.is_some())
}

/// [`too_deep_within`], saying why the line was not read whole: a part of it whose end could
/// not be found, where any walk met one, and otherwise a nesting too deep.
pub fn unread_within<T>(read: impl FnOnce() -> T) -> (T, Option<Unread>) {
    let _restore = (KeepsOuter::new(&TOO_DEEP), KeepsOuter::new(&NO_END));
    let answer = read();
    let met = (TOO_DEEP.get(), NO_END.get());
    let unread = match met {
        (_, true) => Some(Unread::NoEnd),
        (true, false) => Some(Unread::TooDeep),
        (false, false) => None,
    };
    (answer, unread)
}

/// Reports to the innermost [`too_deep_within`] that a reader met a string nested past what it
/// reads, as [`walk_segments`] does: the leak guard's reading of substitutions, one inside
/// another, past [`MAX_NESTING`] (#1412).
pub fn met_a_string_too_deep() {
    TOO_DEEP.with(|flag| flag.set(true));
}

/// Reports to the innermost [`too_deep_within`] that a reader met a part of the line whose end
/// it could not find for certain, so that what comes after it may be read wrongly (#8598 round
/// 2, #8657 round 3): a `#` the shell may read inside a `${…}`, or a part the line with each
/// default taken cannot read ([`crate::paramword::with_defaults_taken`]).
pub fn met_an_unreadable_line() {
    met_a_string_too_deep();
    NO_END.with(|flag| flag.set(true));
}

/// Reports `unread` to the innermost [`too_deep_within`] again, as a reading kept from before
/// does.
pub(crate) fn report_unread(unread: Option<Unread>) {
    match unread {
        Some(Unread::NoEnd) => met_an_unreadable_line(),
        Some(Unread::TooDeep) => met_a_string_too_deep(),
        None => {}
    }
}

/// One segment as [`walk_segments`] closes it: its [`JoinedSegment`], whose argv is its
/// [`Reading::outward`] words, and its [`Reading::own`] words, both from the same walk.
struct Walked {
    joined: JoinedSegment,
    own: Vec<Tok>,
    /// The texts of its words, outward and own, that [`Tok::split_in_braces`].
    split_in_braces: Vec<String>,
}

/// What [`Reading::own`] writes where a substitution stands in the command around it, after
/// what opened it: `id=$` becomes `id=$(…)`. A word the shell fills in, to any reader.
pub const SUBSTITUTED: &str = "(…)";

/// **One segment read two ways** (#7092): [`Reading::outward`], its argv as [`segment_argv`]
/// reads it, with every word of a substitution inside it handed out to it, and [`Reading::own`],
/// the words its own command runs with, each substitution one word in its place.
///
/// `id=$(gh api "repos/o/r/actions/runs?x=$H" | head -1)` is three segments: `gh api …`,
/// `head -1`, and one whose outward argv is `id=$ gh api … head -1`, a `gh api` call with
/// `head`'s `-1` among its flags, and whose own is `id=$(…)`, which runs nothing. And
/// `A=$(true) gh pr merge 12`'s outward argv is a `true`, where its own is a `gh pr merge 12`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reading {
    pub outward: Vec<String>,
    pub own: Vec<String>,
    /// Each of [`Reading::own`]'s words as the source spells it, quotes and substitutions and
    /// all (`$X$(echo gh)/y`, #7131), with each backtick pair written as `$(…)`; an empty string
    /// where the line did not lex and nothing measured the word.
    pub own_source: Vec<String>,
    /// Whether each of [`Reading::own`]'s words stood unquoted and unescaped in the source (the
    /// lexer's `bare`), so a quoted `'<'` is a word and never an operator.
    pub own_bare: Vec<bool>,
    /// Whether each of [`Reading::own`]'s words begins where the word before it ends, with no
    /// blank between: the `2` of `2>f` is a descriptor, and the `2` of `2 >f` is a word. False
    /// for every word where the line did not lex.
    pub own_glued: Vec<bool>,
    /// Where each of [`Reading::own`]'s words stands in the text the walk lexed (the command with
    /// its backticks written as `$( … )`, [`unbacktick`]), as the characters from the first to
    /// the one past the last; `None` where the line did not lex and nothing measured the word.
    pub own_span: Vec<Option<(usize, usize)>>,
    /// Whether a `|` or `|&` hands this segment its stdin: the segment before it writes what this
    /// one reads, which may become words of a command it runs (`echo pr merge 5 | xe gh`).
    pub own_piped: bool,
    /// The texts of the segment's words, [`Reading::outward`]'s and [`Reading::own`]'s, in whose
    /// `${…}` an unquoted blank stood ([`Tok::split_in_braces`]): the shell splits what such a
    /// word gives into words, and as a program it is a whole command (#7709, round 3).
    pub split_in_braces: Vec<String>,
}

/// [`segment_argv`]'s segments, each with its [`Reading::own`] words as well, both readings
/// of a segment made by one walk, so each own reading is paired with its own segment's outward
/// one by the segment itself, never by position (#7092). A line that will not lex is read as
/// [`segment_argv`] reads it, a logical line at a time, by the same walk.
pub fn segment_readings(cmd: &str) -> Vec<Reading> {
    if cmd.len() < LARGE_READING {
        return read_segments(cmd);
    }
    // One hook reads a large body again and again: the floor, the merge reading, and the hold
    // each walk the same text, and the walk is the cost of it (#7245). A reading is a pure
    // function of the text, so the last few large ones are kept; the effects it has, its
    // reports to the scopes around it ([`Unread`] and [`Met`]), are made again on a hit.
    let reading = reading_now();
    if let Some((unread, met, readings)) = LARGE_READINGS.with(|kept| {
        kept.borrow()
            .iter()
            .find(|(text, read, ..)| text == cmd && *read == reading)
            .map(|(_, _, unread, met, readings)| (*unread, *met, readings.clone()))
    }) {
        report_unread(unread);
        met.report();
        return readings;
    }
    read_cold(Memo::Segments, cmd, reading);
    let ((readings, unread), met) = met_within(|| unread_within(|| read_segments(cmd)));
    LARGE_READINGS.with(|kept| {
        let mut kept = kept.borrow_mut();
        if kept.len() >= READINGS_KEPT {
            kept.remove(0);
        }
        kept.push((cmd.to_owned(), reading, unread, met, readings.clone()));
    });
    readings
}

/// Notes that `memo` read the large text `cmd` from the start on `reading`, as
/// `large_texts_read_cold` answers it. Only a test build notes it.
pub(crate) fn read_cold(memo: Memo, cmd: &str, reading: ReadingNow) {
    #[cfg(any(test, feature = "test-support"))]
    READ_COLD.with(|read| {
        use std::hash::{Hash, Hasher};
        let mut text = std::collections::hash_map::DefaultHasher::new();
        cmd.hash(&mut text);
        read.borrow_mut().push((memo, text.finish(), reading));
    });
    #[cfg(not(any(test, feature = "test-support")))]
    let _ = (memo, cmd, reading);
}

/// Which kept reading [`read_cold`] notes a text of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Memo {
    /// The reading [`segment_readings`] keeps.
    Segments,
    /// The reading the heredoc layout keeps ([`crate::heredoc::heredoc_layout`]).
    Layout,
}

#[cfg(any(test, feature = "test-support"))]
std::thread_local! {
    /// Each large text this thread has read from the start ([`read_cold`]): which kept reading
    /// read it, the text's hash, and the reading it was read on.
    static READ_COLD: std::cell::RefCell<Vec<(Memo, u64, ReadingNow)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// **For tests only**: what this thread has read of large texts from the start, kept readings
/// not counted, by [`segment_readings`] and by the heredoc layout
/// ([`crate::heredoc::heredoc_layout`]). A kept reading is a pure function of its text and the
/// reading it was read on, so a text read from the start twice on one reading is a kept reading
/// pushed out and paid for again: a test counts that directly, whatever the machine's load
/// (#10129).
#[cfg(any(test, feature = "test-support"))]
pub fn large_texts_read_cold() -> ColdReadings {
    READ_COLD.with(|read| {
        let read = read.borrow();
        let mut seen = std::collections::HashSet::new();
        ColdReadings {
            read: read.len(),
            again: read.iter().filter(|key| !seen.insert(**key)).count(),
        }
    })
}

/// [`large_texts_read_cold`]'s answer.
#[cfg(any(test, feature = "test-support"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColdReadings {
    /// How many large texts were read from the start.
    pub read: usize,
    /// How many of those were read from the start before, by the same kept reading on the same
    /// reading: each a reading kept and then pushed out.
    pub again: usize,
}

/// A text this long is read once however often it is asked for ([`segment_readings`]).
const LARGE_READING: usize = 4096;
/// How many large texts one thread keeps the reading of: the floor's two whole-text reads of a
/// body, with room for the merge reading's, on each of the four readings the `#` and the comment
/// rules ask for ([`on_either_hash_reading`], #9791, and [`on_either_reading`]'s comment
/// reading, #9810). A reading is kept with the reading it was read on ([`reading_now`]), and
/// the readings take turns as each nested reader reads its text both ways: at four, one
/// reading's texts pushed out the other's on every turn, so each was read again from the
/// start where one `#` in an ordinary commit message asked for both (#10053). Also the layout
/// memo's ([`crate::heredoc`]).
pub(crate) const READINGS_KEPT: usize = 16;

/// A large text [`segment_readings`] kept: the text, the reading it was read on
/// ([`reading_now`]), whether its walk met a nesting past [`MAX_NESTING`], what it met that is
/// read twice ([`Met`]), and its readings.
type KeptReading = (String, ReadingNow, Option<Unread>, Met, Vec<Reading>);

std::thread_local! {
    /// The large texts [`segment_readings`] has read on this thread, each with whether it was
    /// read with every `${` the old way ([`reading_now`]) and whether its walk met a nesting
    /// past [`MAX_NESTING`].
    static LARGE_READINGS: std::cell::RefCell<Vec<KeptReading>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

fn read_segments(cmd: &str) -> Vec<Reading> {
    let cmd = unbacktick(cmd);
    let (walked, measured) = match lex(&cmd) {
        Ok(toks) => (walk_segments(toks).0, true),
        Err(_) => (fallback_walk(&cmd).0, false),
    };
    let chars: Vec<char> = cmd.chars().collect();
    let source = |t: &Tok| match (usize::try_from(t.start), usize::try_from(t.end)) {
        (Ok(start), Ok(end)) if measured && start <= end => chars
            .get(start..end)
            .map_or_else(String::new, |s| s.iter().collect()),
        _ => String::new(),
    };
    walked
        .into_iter()
        .map(|w| Reading {
            own_piped: matches!(w.joined.before.as_deref(), Some("|" | "|&")),
            split_in_braces: w.split_in_braces,
            outward: w.joined.argv,
            own_source: w.own.iter().map(source).collect(),
            own_span: w
                .own
                .iter()
                .map(
                    |t| match (usize::try_from(t.start), usize::try_from(t.end)) {
                        (Ok(start), Ok(end)) if measured && start <= end && end <= chars.len() => {
                            Some((start, end))
                        }
                        _ => None,
                    },
                )
                .collect(),
            own_bare: w.own.iter().map(|t| t.bare).collect(),
            own_glued: w
                .own
                .iter()
                .enumerate()
                .map(|(k, t)| measured && k > 0 && t.start >= 0 && w.own[k - 1].end == t.start)
                .collect(),
            own: w.own.into_iter().map(|t| t.text).collect(),
        })
        .collect()
}

/// [`joined_segments`], and how many substitutions were open at once at the deepest.
///
/// **Linear in the tokens, however deep they nest** (#1355). Each token goes to every segment
/// still open around it, which made a line `n` tokens long and `n` deep cost `n²`. So a token
/// goes to the [`MAX_NESTING`] innermost substitutions and the segment around them, and no
/// further out. **A walk that has to stop short like that fails closed**: it is reported to
/// [`too_deep_within`], and every guard's caller refuses the call as too big to check. An outer
/// segment that never received a token is not a reading anyone may decide on, so none does.
///
/// **A `case` is read as the shell reads it** (#9267): `case WORD in` opens its patterns, each
/// running to the `)` that closes it, and an arm's first command starts after that `)`, on the
/// same line or not. The pattern is no word of that command, and a `)` that closes a pattern is
/// not the `)` of a substitution the `case` stands in. A later arm's pattern is a segment of its
/// own, never dropped, so a word the shell expands there is still read. `esac` ends the `case`
/// where a pattern list starts, never after its `(` or a `|`. A `case` that does not read so is
/// read on as any other words are.
///
/// **This reading only ever adds to what a guard judges** (#9273 round 2). A line that holds a
/// `<<` is never read so: a heredoc body is no command, and a `case` in it, or one left open
/// across it, would hide the lines after it. And a walk that reads a `case` says so
/// ([`met_a_case`]), so that [`on_either_reading`] judges the line again as a reader of no
/// `case` reads it ([`CasesOff`]): whatever that reading refuses stays refused.
fn walk_segments(toks: Vec<Tok>) -> (Vec<Walked>, usize) {
    walk_segments_reading(toks, true)
}

/// Whether a text may define a shell function anywhere a guard walks it: in the line itself, in
/// a text it hands `eval`, `source` or a shell (a string, a here-string, a heredoc), or in a
/// substitution, at any depth (O5, round 5). Each of those is a piece of the text, so the text
/// is read once, as written: `function` anywhere, a `(` with nothing but blanks, quotes and
/// backslashes before a `)` (`f()`, `f ( )`, `f\(\)`, `'f('')'`), or ANSI-C quoting (`$'…'`),
/// which may spell either. A line it answers yes for is read as the guards read it before O5;
/// a yes where no function is defined only costs the line that reading.
///
/// **No body is read** (O5, round 5): such a line is judged wholly as before O5 where it gets
/// past the gate. The guards read a function's body from a place they cannot name, so the gate
/// refuses a defining line where a text of it may write
/// ([`crate::guardcaps::function_body_refusal`]), and any other defining line gets the reading
/// it had before O5. **An accepted limitation:** that refusal is per text, not per body, so it
/// also refuses a write written plainly beside a definition.
pub(crate) fn may_define_a_function(text: &str) -> bool {
    if text.contains("function") || text.contains("$'") {
        return true;
    }
    let bytes = text.as_bytes();
    bytes.iter().enumerate().any(|(at, &byte)| {
        byte == b'('
            && bytes[at + 1..]
                .iter()
                .find(|b| !matches!(b, b' ' | b'\t' | b'\n' | b'\r' | b'\\' | b'\'' | b'"'))
                == Some(&b')')
    })
}

/// Whether a segment's own words are all assignments, each unquoted ([`Tok::bare`]): a
/// [`JoinedSegment::assigns_only`] segment, which runs no program.
/// [`JoinedSegment::own`]: a segment's own words where they are not the words it hands out,
/// and nothing where they are, or where the line is read as before O5: a plain line copies no
/// word for them.
fn own_apart(as_before: bool, own: &[Tok], outward: &[Tok]) -> Vec<String> {
    if as_before
        || (own.len() == outward.len() && own.iter().zip(outward).all(|(a, b)| a.text == b.text))
    {
        return Vec::new();
    }
    own.iter().map(|t| t.text.clone()).collect()
}

fn assigns_only(own: &[Tok]) -> bool {
    !own.is_empty()
        && own
            .iter()
            .all(|t| t.bare && crate::shellwrap::is_env_assignment(&t.text))
}

/// [`walk_segments`], reading a `case` as the shell does only where `cases` says so: without,
/// a pattern and its `)` are words of the arm's first command, as a reader that knows no `case`
/// reads them ([`segment_argv_as_a_reader_of_no_case`]).
fn walk_segments_reading(toks: Vec<Tok>, cases: bool) -> (Vec<Walked>, usize) {
    // A line that may define a function is read as before O5 (round 5): known here where the
    // gate said so, and asked of the segments below only where one came out filled.
    let as_before = AS_BEFORE.get();
    let reads_case =
        cases && !CASES_OFF.get() && !toks.iter().any(|t| t.bare && t.text.contains("<<"));
    /// What is open at this point, innermost last.
    enum Open {
        Subst,
        Subshell,
        /// bash 5.3's `${ …; }` / `${| …; }`, which closes at a `}` in command position.
        Funsub,
    }

    /// A segment still open: its outward tokens, which every decision below reads, and its own
    /// words ([`Reading::own`]).
    #[derive(Default)]
    struct Seg {
        outward: Vec<Tok>,
        own: Vec<Tok>,
        /// A word that is not a keyword a command follows has come: no reserved word stands
        /// where a command starts any more. Kept as each word comes, so asking costs nothing.
        past_command_word: bool,
    }
    /// Where a `case` is: its `case WORD in`, with how many words it has read, its patterns,
    /// with whether a pattern list starts here (where alone `esac` ends it), or an arm's
    /// commands.
    enum CaseAt {
        Header { words: usize },
        Patterns { starts: bool },
        Arm,
    }
    // Whether a reserved word would stand where a command starts: nothing yet, or only a
    // keyword a command follows.
    let at_command_word = |s: &Seg| !s.past_command_word;
    let keeps_command_word = |t: &Tok| {
        t.bare
            && matches!(
                t.text.as_str(),
                "then" | "do" | "else" | "elif" | "if" | "while" | "until" | "!"
            )
    };
    let texts = |toks: Vec<Tok>| toks.into_iter().map(|t| t.text).collect::<Vec<_>>();
    // Whether a segment closed now stands in a substitution or a group, and in how many
    // subshells.
    let around = |stack: &[Open], braces: usize| {
        let subshells = stack.iter().filter(|o| matches!(o, Open::Subshell)).count();
        let substituted = subshells < stack.len();
        (substituted || braces > 0, subshells, braces, substituted)
    };
    let split_in_braces = |seg: &Seg| {
        seg.outward
            .iter()
            .chain(&seg.own)
            .filter(|t| t.split_in_braces)
            .map(|t| t.text.clone())
            .collect::<Vec<_>>()
    };

    let mut out: Vec<Walked> = Vec::new();
    let mut open_segs: Vec<Seg> = vec![Seg::default()]; // outermost first
    // What ended the last segment at each open level, parallel to `open_segs`.
    let mut befores: Vec<Option<String>> = vec![None];
    let mut stack: Vec<Open> = Vec::new();
    let mut deepest = 0usize;
    // Where the last substitution closed: a word that starts there is, in the own reading, the
    // rest of the word the substitution stands in (`A=$(true)x`).
    let mut word_goes_on_at: Option<isize> = None;
    // How many `{ … }` groups are open, at any level.
    let mut braces = 0usize;
    let mut close = |seg: Seg,
                     before: &mut Option<String>,
                     after: &str,
                     (enclosed, subshells, groups, substituted)| {
        let split_in_braces = split_in_braces(&seg);
        out.push(Walked {
            joined: JoinedSegment {
                assigns_only: !as_before && assigns_only(&seg.own),
                own: own_apart(as_before, &seg.own, &seg.outward),
                argv: texts(seg.outward),
                before: before.clone(),
                after: Some(after.to_string()),
                enclosed,
                subshells,
                groups,
                substituted,
            },
            split_in_braces,
            own: seg.own,
        });
        *before = Some(after.to_string());
    };
    // Each `case` still open (#9267), innermost last, with how many substitutions and subshells
    // were open where it began: only a token at that level is one of its own.
    let mut cases: Vec<(usize, CaseAt)> = Vec::new();
    let mut toks = split_punctuation(toks).into_iter().peekable();
    while let Some(t) = toks.next() {
        let goes_on = word_goes_on_at
            .take()
            .is_some_and(|at| at >= 0 && at == t.start);
        let substitution = t.is_op(&["("])
            && open_segs
                .last()
                .and_then(|s| s.outward.last())
                .is_some_and(|p| {
                    p.bare
                        && (p.text.ends_with('$')
                            || PROCSUB_LEAD.contains(&p.text.as_str())
                            || opens_equals_substitution(p, &t))
                });
        // A pattern's `{` or `}` is a word of the pattern, never a group.
        let mut a_pattern_word = false;
        let level = stack.len();
        match cases
            .last_mut()
            .filter(|(at, _)| reads_case && *at == level)
        {
            Some((_, CaseAt::Header { words })) => {
                if t.is_op(&["\n"]) {
                    continue;
                }
                if t.bare && t.text == "in" && *words == 1 {
                    cases.pop();
                    cases.push((level, CaseAt::Patterns { starts: true }));
                } else if t.is_any_op() && !substitution {
                    // Not `case WORD in`: read on as before.
                    cases.pop();
                } else if !t.is_any_op() && !goes_on {
                    *words += 1;
                    if *words > 1 {
                        cases.pop();
                    }
                }
            }
            Some((_, CaseAt::Patterns { starts })) => {
                if t.is_op(&["\n"]) {
                    continue;
                }
                if t.is_op(&["|"]) || (t.is_op(&["("]) && !substitution) {
                    *starts = false;
                    continue;
                }
                if t.is_op(&[")"]) {
                    // The pattern ends: the arm's first command starts after it. The pattern's
                    // words make a segment of their own, the first one's with the `case WORD
                    // in` they follow, so a word the shell expands in one is still read.
                    cases.pop();
                    cases.push((level, CaseAt::Arm));
                    if let (Some(seg), Some(before)) = (open_segs.last_mut(), befores.last_mut()) {
                        close(std::mem::take(seg), before, ")", around(&stack, braces));
                    }
                    continue;
                }
                let starts = std::mem::replace(starts, false);
                if t.bare && t.text == "esac" && starts {
                    // Only where a pattern list starts: after its `(` or a `|`, `esac` is a
                    // pattern.
                    cases.pop();
                } else if t.is_op(&["{", "}"]) {
                    a_pattern_word = true;
                } else if t.is_any_op() && !substitution {
                    // No pattern reads so: read on as before.
                    cases.pop();
                }
            }
            Some((_, CaseAt::Arm)) => {
                if t.is_op(&[";;", ";"]) {
                    // `;;` ends the arm, and so do `;&` and `;;&` (bash) and `;|` (zsh), each
                    // read as two tokens.
                    let falls = toks.next_if(|n| {
                        n.bare
                            && n.start == t.end
                            && (n.text == "&" || (n.text == "|" && t.text == ";"))
                    });
                    if t.text == ";;" || falls.is_some() {
                        cases.pop();
                        cases.push((level, CaseAt::Patterns { starts: true }));
                    }
                } else if t.bare
                    && t.text == "esac"
                    && open_segs.last().is_some_and(at_command_word)
                {
                    cases.pop();
                }
            }
            None => {}
        }
        if reads_case && t.bare && t.text == "case" && open_segs.last().is_some_and(at_command_word)
        {
            cases.push((level, CaseAt::Header { words: 0 }));
            met_a_case();
        }
        if a_pattern_word {
            // a word of the pattern, as below
        } else if t.is_op(&["("]) {
            if substitution {
                // In its own words, the segment around keeps one word where the substitution
                // stands, which the shell fills in: `id=$(…)`, `<(…)`.
                if let Some(opener) = open_segs.last_mut().and_then(|s| s.own.last_mut()) {
                    opener.text.push_str(SUBSTITUTED);
                }
                open_segs.push(Seg::default());
                befores.push(None);
                stack.push(Open::Subst);
                deepest = deepest.max(open_segs.len() - 1);
                continue;
            }
            // Command position: nothing yet, or only a keyword a command follows (`do (`,
            // `then (`, #9000), where a subshell opens.
            let at_command = |s: &Seg| {
                s.outward
                    .iter()
                    .all(|t| t.bare && matches!(t.text.as_str(), "then" | "do" | "else" | "!"))
            };
            if open_segs.last().is_some_and(at_command) {
                // command position: a subshell opens
                stack.push(Open::Subshell);
                if let Some(b) = befores.last_mut() {
                    *b = Some("(".to_string());
                }
                continue;
            }
            // `cat ( x` — a shell does not start a subshell mid-command; it fails to parse.
            // Treat it as the word it is rather than stranding `cat`'s operand.
        } else if t.is_op(&[")"]) {
            match stack.last() {
                Some(Open::Subst) => {
                    let seg = open_segs.pop().unwrap_or_default();
                    let mut before = befores.pop().flatten();
                    close(seg, &mut before, ")", around(&stack, braces));
                    stack.pop();
                    while cases.last().is_some_and(|(at, _)| *at > stack.len()) {
                        cases.pop();
                    }
                    // The word the substitution stands in runs in the source to its `)`.
                    if let Some(word) = open_segs.last_mut().and_then(|s| s.own.last_mut()) {
                        word.end = t.end;
                    }
                    word_goes_on_at = Some(t.end);
                    continue;
                }
                Some(Open::Subshell) => {
                    if let (Some(seg), Some(before)) = (open_segs.last_mut(), befores.last_mut()) {
                        close(std::mem::take(seg), before, ")", around(&stack, braces));
                    }
                    stack.pop();
                    while cases.last().is_some_and(|(at, _)| *at > stack.len()) {
                        cases.pop();
                    }
                    continue;
                }
                // nothing is open for it to close: an ordinary word, as above.
                Some(Open::Funsub) | None => {}
            }
        } else if t.is_op(&["{", "}"]) {
            if open_segs.last().is_some_and(|s| s.outward.is_empty()) {
                if t.text == "}" && matches!(stack.last(), Some(Open::Funsub)) {
                    let seg = open_segs.pop().unwrap_or_default();
                    let mut before = befores.pop().flatten();
                    close(seg, &mut before, "}", around(&stack, braces));
                    stack.pop();
                    while cases.last().is_some_and(|(at, _)| *at > stack.len()) {
                        cases.pop();
                    }
                } else if t.text == "{" {
                    braces += 1;
                } else {
                    braces = braces.saturating_sub(1);
                }
                continue; // command position: the reserved word
            }
            // mid-command: an ordinary argument to the program already named.
        } else if t.is_any_op() {
            let at = around(&stack, braces);
            if let (Some(seg), Some(before)) = (open_segs.last_mut(), befores.last_mut()) {
                close(std::mem::take(seg), before, &t.text, at);
            }
            continue;
        }
        // bash 5.3 runs `${ cmd; }` as a substitution: the lexer ends the `${` word at the blank
        // (`${VAR}` stays one word and never gets here), and what follows is read as `$( … )`'s
        // contents are. An older bash refuses the line as a bad substitution, so reading it as
        // one only ever shows the guards more.
        let funsub = t.bare && t.text.ends_with("${");
        // outward, to every open segment, the outer ones included, as far out as the cap reaches
        let from = open_segs.len().saturating_sub(MAX_NESTING + 1);
        for seg in open_segs[from..].iter_mut() {
            seg.past_command_word |= !keeps_command_word(&t);
            seg.outward.push(t.clone());
        }
        // in its own words, to the innermost alone, where a word right after a substitution's
        // `)` goes on with the word the substitution stands in. A redirection or any other
        // punctuation the shell reads there is never part of a word, and a quoted piece leaves
        // the word quoted.
        let punctuation = t.bare && t.text.chars().any(|c| PUNCTUATION_CHARS.contains(c));
        let glued = goes_on && !punctuation;
        match open_segs.last_mut() {
            Some(seg) if glued && !seg.own.is_empty() => {
                if let Some(word) = seg.own.last_mut() {
                    word.text.push_str(&t.text);
                    word.bare = word.bare && t.bare;
                    word.split_in_braces |= t.split_in_braces;
                    word.end = t.end;
                }
            }
            Some(seg) => seg.own.push(t),
            None => {}
        }
        if funsub {
            open_segs.push(Seg::default());
            befores.push(None);
            stack.push(Open::Funsub);
        }
        deepest = deepest.max(open_segs.len() - 1);
    }
    let (enclosed, subshells, groups, substituted) = around(&stack, braces);
    for (k, (seg, before)) in open_segs.into_iter().zip(befores).enumerate() {
        let split_in_braces = split_in_braces(&seg);
        out.push(Walked {
            joined: JoinedSegment {
                assigns_only: !as_before && assigns_only(&seg.own),
                own: own_apart(as_before, &seg.own, &seg.outward),
                argv: texts(seg.outward),
                before,
                after: None,
                enclosed: enclosed || k > 0,
                subshells,
                groups,
                substituted: substituted || k > 0,
            },
            split_in_braces,
            own: seg.own,
        });
    }
    if deepest > MAX_NESTING {
        TOO_DEEP.with(|flag| flag.set(true));
    }
    // A segment's own words are among its outward ones, so one with no outward words has none.
    let mut out: Vec<Walked> = out
        .into_iter()
        .filter(|w| !w.joined.argv.is_empty())
        .collect();
    if !as_before
        && out
            .iter()
            .any(|w| w.joined.assigns_only || !w.joined.own.is_empty())
        && out.iter().any(|w| defines_a_function(&w.joined))
    {
        for w in &mut out {
            w.joined.assigns_only = false;
            w.joined.own = Vec::new();
        }
    }
    (out, deepest)
}

/// Whether a segment's words may define a function, read as the walk hands them out: a `(`
/// after a word (`f (`, `f ( )`, `x=$ f (` where a substitution's `(` was taken for a close),
/// `()`, `function`, or a word whose text holds a definition ([`may_define_a_function`]: a
/// text handed `eval` or a shell). A plain line never asks.
fn defines_a_function(seg: &JoinedSegment) -> bool {
    let reads = |words: &[String]| {
        words
            .iter()
            .enumerate()
            .any(|(at, word)| match word.as_str() {
                "()" | "function" => true,
                "(" => at > 0,
                _ => {
                    (word.contains('(') || word.contains("function") || word.contains("$'"))
                        && may_define_a_function(word)
                }
            })
    };
    reads(&seg.argv) || reads(&seg.own)
}

/// Split an already-whitespace-split token list on shell operators — the unparseable path only,
/// where there is no tokenizer to lean on.
///
/// Operators are split out of the MIDDLE of a token as well (`a;b` is two commands to a shell,
/// and one token to `str.split`), because a fallback that only noticed free-standing operators
/// would be a rule an attacker satisfies by deleting a space.
///
/// Every piece is marked bare, because on this path nothing knows what was quoted — the quoting
/// is what failed to parse. That is a guess in BOTH directions, which is why
/// [`segment_argv_parsed`] reports the failure and the leak guard scans the raw string as well.
fn resegment(toks: &[String]) -> Vec<Tok> {
    let mut pieces: Vec<Tok> = Vec::new();
    for tok in toks {
        let chars: Vec<char> = tok.chars().collect();
        for p in operator_split(&chars) {
            if !p.is_empty() {
                pieces.push(Tok::new(p.iter().collect::<String>(), true, -1, -1));
            }
        }
    }
    pieces
}

/// Index just past `pat` matched at `i` the way the shell reads it: with any number of
/// backslash-newlines between its characters, because the shell removes each such pair before
/// it reads anything — `$\<newline>(` is `$(`. `None` when `pat` does not start at `i`.
///
/// Only where a backslash is live: unquoted, inside `"…"` and in an expanding heredoc body.
/// Inside `'…'` and `$'…'` the pair stays, and neither [`quote_map`] nor
/// [`crate::livesub::live_substitution`] looks for a substitution there.
pub fn spliced_end(chars: &[char], i: usize, pat: &str) -> Option<usize> {
    let mut j = i;
    for (k, want) in pat.chars().enumerate() {
        if k > 0 {
            j = past_continuations(chars, j);
        }
        if chars.get(j) != Some(&want) {
            return None;
        }
        j += 1;
    }
    Some(j)
}

/// `j` moved past every backslash-newline that starts there.
pub fn past_continuations(chars: &[char], mut j: usize) -> usize {
    while chars.get(j) == Some(&'\\') && chars.get(j + 1) == Some(&'\n') {
        j += 2;
    }
    j
}

/// Whether the `$` at `i` opens a `$'…'` or `$"…"` quotation rather than being the tail of a
/// `$$` PID expansion. The shell pairs `$$` into the PID before it reads a quote, so the `$`
/// opens the quotation only when an EVEN number of `$` stand immediately before it: `$$'x'` is
/// the PID and a plain `'x'`, `$$$'x'` is the PID and an ANSI-C `$'x'` (checked against bash).
/// This is the parity [`Lexer`] tracks with its `dollars` counter, on the source-walking path.
pub fn dollar_opens_quote(chars: &[char], i: usize) -> bool {
    let mut before = 0;
    while before < i && chars[i - 1 - before] == '$' {
        before += 1;
    }
    before % 2 == 0
}

/// For each offset in `line`, whether it sits inside quotes — computed in ONE pass.
///
/// Read off the source rather than from the lexer, because this runs on lines the lexer could
/// not take apart. A backslash escapes the next character outside single quotes, where bash
/// takes it literally.
///
/// **A substitution inside double quotes is not quoted.** `"$(cat <<'EOF')"` runs a command and
/// that command's `<<` is a real opener, so `$(` and a backtick open a nested context.
///
/// **But `$'` opens nothing inside `"…"`**, where both shells read a bare `$` as a literal. The
/// `"` arm therefore comes BEFORE the `$'` arm: with the order reversed, the `$` in an
/// ordinary regex anchor (`grep -v "^$" f`) swallows the closing quote and the rest of the line
/// reads as quoted.
///
/// **`$"…"` is a double-quoted run, not a single-quoted one.** A `$(` and a backtick inside it
/// are LIVE — `$"$(cmd)"` runs `cmd` (checked against bash) — and a heredoc opener inside its
/// substitution is a real opener, so `$"` opens the same context `"` does rather than one that
/// swallows them. Only the `$'`/`$"` that a `$$` did not consume opens a quotation
/// ([`dollar_opens_quote`]).
///
/// The returned vector has one more entry than `line` has characters: the last is the state at
/// end of input.
pub fn quote_map(line: &str) -> Vec<bool> {
    scan(line, Hash::Text).flags
}

/// Whether a quote is open at the end of a text that grows at its end, as [`quote_map`]'s last
/// entry answers for the whole text so far, each character read about once however often it is
/// asked (#9963). The heredoc layout asks it after each line it folds into a command line while
/// a quote stays open, and walking the whole command line again each time read a long text after
/// a quote that never closes in the square of its length.
///
/// **Only for a text whose next character, once it grows, is a newline**, as each line the
/// layout folds in begins with one. The walk looks at most a few characters ahead, through
/// backslash-newlines; so a walk of the text so far stops two characters short of its end, which
/// it reads as before, and the next question walks on from there.
/// [`GrowingQuoteMap`] reads a text that does not grow exactly as [`quote_map`]: no look ahead
/// from a character before that point reaches past the end, where a character added later could
/// change it. One reaching the end looks for a backslash or a character that opens a context,
/// and a newline is neither, so the answer is the same once a newline stands there. One reaching
/// the last character, a backslash, can pass it only with a newline after it, which the text
/// would hold before then only were the line the layout folded in a single backslash, which it
/// folds as a continuation instead.
#[derive(Default)]
pub(crate) struct GrowingQuoteMap {
    chars: Vec<char>,
    found: Option<Scanned>,
    /// Where the walk stopped, two characters short of the end of the text it last read.
    at: QuoteWalkAt,
    /// Whether [`GrowingQuoteMap::open_at_end`] answered since the text last grew: the next
    /// character must then be a newline (#10074).
    asked: bool,
}

impl GrowingQuoteMap {
    /// `text` added at the end.
    ///
    /// Once [`GrowingQuoteMap::open_at_end`] has answered, `text` must begin with a newline: the
    /// answer holds only for a text whose next character is one.
    pub(crate) fn push_str(&mut self, text: &str) {
        debug_assert!(
            !self.asked || text.is_empty() || text.starts_with('\n'),
            "a growing quote map asked grows only by a newline first, not {text:?}"
        );
        if !text.is_empty() {
            self.asked = false;
        }
        self.chars.extend(text.chars());
    }

    /// Whether a quote is open at the end of the text so far: [`quote_map`]'s last entry.
    ///
    /// The text's last line must not be a lone backslash, which a newline after it would splice
    /// away: the walk read up to it would then have looked past it.
    pub(crate) fn open_at_end(&mut self) -> bool {
        let n = self.chars.len();
        debug_assert!(
            !self.chars.ends_with(&['\\']) || (n >= 2 && self.chars[n - 2] != '\n'),
            "a growing quote map is not asked at a line that is a lone backslash"
        );
        self.asked = true;
        let found = self.found.get_or_insert_with(|| Scanned {
            flags: Vec::new(),
            ticks: Vec::new(),
            comments: Vec::new(),
            doubts: 0,
        });
        found.flags.resize(n + 1, false);
        // Nothing reads the backticks; clearing them keeps a long text's from piling up, each
        // short walk to the end listing its last two characters' again.
        found.ticks.clear();
        walk(
            &self.chars,
            Hash::Text,
            false,
            &mut self.at,
            n.saturating_sub(2),
            found,
        );
        // At most two characters are left, so at most two contexts close before the end: the
        // three innermost say which is open there, and the walk copies no more than those.
        let stack = &self.at.stack;
        let mut to_the_end = QuoteWalkAt {
            i: self.at.i,
            stack: stack[stack.len().saturating_sub(3)..].to_vec(),
            in_test: self.at.in_test,
        };
        debug_assert!(n.saturating_sub(to_the_end.i) <= 2);
        walk(&self.chars, Hash::Text, false, &mut to_the_end, n, found);
        quoted_now(&to_the_end.stack)
    }
}

/// What [`scan`] finds in a text.
struct Scanned {
    /// [`quote_map`]'s answer.
    flags: Vec<bool>,
    /// [`backticks`]' answer.
    ticks: Vec<(usize, Backtick)>,
    /// Where each comment stands, its newline not in it; none where [`Hash::Text`] was read.
    comments: Vec<std::ops::Range<usize>>,
    /// How many `#`s it met that only #9791's rule could place ([`begins_a_comment`]).
    doubts: usize,
}

/// What [`scan`] takes a `#` for.
#[derive(Clone, Copy)]
enum Hash<'a> {
    /// An ordinary character, wherever it stands.
    Text,
    /// What begins a comment where a word begins ([`BEFORE_COMMENT`]): the rest of its line opens
    /// and closes nothing. One that may be text all the same ([`begins_a_comment`]) begins one only
    /// where `doubtful` says so, and one in `data`, the heredoc bodies no shell runs
    /// ([`bodies_of_data`]), in order, begins none.
    Comment {
        doubtful: bool,
        data: &'a [std::ops::Range<usize>],
        /// The `#`s that are no comment for certain ([`crate::shellsubst::hashes_in_doubt`]), in
        /// order, beside the ones the scan finds in doubt itself.
        in_doubt: &'a [usize],
    },
}

/// What stands before `i` once each continuation between them is spliced, and whether it is
/// escaped; `None` at the start of the text.
fn spliced_before(chars: &[char], i: usize) -> Option<(char, bool)> {
    let escaped = |at: usize| {
        let run = chars[..at].iter().rev().take_while(|&&c| c == '\\');
        run.count() % 2 == 1
    };
    let mut at = i.checked_sub(1)?;
    while chars[at] == '\n' && escaped(at) {
        at = at.checked_sub(2)?;
    }
    Some((chars[at], escaped(at)))
}

/// Whether the `#` at `i`, unquoted with `top` the innermost context open there, begins a
/// comment: `Some(true)` where it does, `Some(false)` in the middle of a word, and `None` where it
/// may be text to the shell all the same. That is one after a `)`, which ends a word as well as a
/// command, one after an escaped blank or operator, and one inside a `${…}`, the parentheses of a
/// pattern (`a(b #c)`, `@(b #c)`, as [`scan`] finds them) or an open `[[` (`in_test`).
fn begins_a_comment(chars: &[char], i: usize, top: &str, in_test: bool) -> Option<bool> {
    let in_a_pattern = in_test || top == "{" || top == "a(";
    match spliced_before(chars, i) {
        Some((before, _)) if !BEFORE_COMMENT.contains(before) => Some(false),
        Some((')', _) | (_, true)) => None,
        _ if in_a_pattern => None,
        _ => Some(true),
    }
}

/// Where a backtick stands, as the shell reads it (#7423).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backtick {
    /// Opens or closes a command substitution.
    Live,
    /// Inside `'…'`: an ordinary character.
    Single,
    /// Inside `$'…'`: an ordinary character, spelled `\x60` there.
    Ansi,
}

/// The backticks of `line`, each with its character offset and what it is to the shell: the
/// quoting of [`quote_map`], so a quoted backtick opens nothing and `\\` before one is an escaped
/// backslash. A backtick the shell escapes (`\``) is none of them and is not listed.
pub fn backticks(line: &str) -> Vec<(usize, Backtick)> {
    scan(line, Hash::Text).ticks
}

/// [`quote_map`]'s one pass, and the backticks it walks past.
///
/// Where `hash` reads comments, the `${` and the pattern parenthesis [`begins_a_comment`] asks
/// about are contexts too. Neither is quoted, so they change no flag of a text with no comment.
fn scan(line: &str, hash: Hash<'_>) -> Scanned {
    let chars: Vec<char> = line.chars().collect();
    let n = chars.len();
    let mut found = Scanned {
        flags: vec![false; n + 1],
        ticks: Vec::new(),
        comments: Vec::new(),
        doubts: 0,
    };
    // A word's group (`a(b #c)`) is a pattern zsh reads, and bash too behind extglob's `@?*+!`.
    // Anywhere else bash stops at it, and zsh, which reads a text it is handed whole, refuses
    // one whose quotes do not balance: so a text that names no zsh is read as bash reads it.
    let zsh = matches!(hash, Hash::Comment { .. }) && line.contains("zsh");
    let mut at = QuoteWalkAt::default();
    walk(&chars, hash, zsh, &mut at, n, &mut found);
    found.flags[n] = quoted_now(&at.stack);
    found
}

/// Whether the innermost context open in `stack` is a quotation ([`QUOTED_CONTEXTS`]).
fn quoted_now(stack: &[&'static str]) -> bool {
    stack.last().is_some_and(|t| QUOTED_CONTEXTS.contains(t))
}

/// Where [`scan`]'s walk stands between two characters: the next one it reads, the contexts open
/// there, and whether a `[[` stands open (its pattern's `#` may be text).
#[derive(Default)]
struct QuoteWalkAt {
    i: usize,
    stack: Vec<&'static str>,
    in_test: bool,
}

/// [`scan`]'s one pass over `chars`, from where `at` stands to the first character at or past
/// `until`, writing what it finds into `found`, whose `flags` hold at least one entry for each
/// character. `zsh` says the text names zsh.
fn walk(
    chars: &[char],
    hash: Hash<'_>,
    zsh: bool,
    at: &mut QuoteWalkAt,
    until: usize,
    found: &mut Scanned,
) {
    let n = chars.len();
    let (mut i, mut in_test) = (at.i, at.in_test);
    let stack = &mut at.stack;
    let Scanned {
        flags,
        ticks,
        comments,
        doubts,
    } = found;
    while i < until {
        let here = quoted_now(stack);
        flags[i] = here;
        let c = chars[i];
        let top = stack.last().copied().unwrap_or("");
        if let Hash::Comment {
            doubtful,
            data,
            in_doubt,
        } = hash
            && !here
            && !within(data, i)
        {
            match c {
                '[' if chars.get(i + 1) == Some(&'[') => in_test = true,
                ']' if chars.get(i + 1) == Some(&']') => in_test = false,
                '$' if chars.get(i + 1) == Some(&'{') => {
                    stack.push("{");
                    i += 2;
                    continue;
                }
                '}' if top == "{" => {
                    stack.pop();
                }
                '(' if i > 0
                    && !BEFORE_COMMENT.contains(chars[i - 1])
                    && !matches!(chars[i - 1], '=' | '$')
                    && (zsh || matches!(chars[i - 1], '@' | '?' | '*' | '+' | '!')) =>
                {
                    stack.push("a(");
                }
                ')' if top == "a(" => {
                    stack.pop();
                    i += 1;
                    continue;
                }
                '#' => {
                    let placed = begins_a_comment(chars, i, top, in_test)
                        .filter(|&begins| !begins || in_doubt.binary_search(&i).is_err());
                    *doubts += usize::from(placed.is_none());
                    if placed.unwrap_or(doubtful) {
                        let start = i;
                        // A comment in a backtick's body ends with the body (#10224).
                        let in_ticks = hashes_read_as_text() && stack.contains(&"`");
                        while i < n && chars[i] != '\n' && !(in_ticks && chars[i] == '`') {
                            i += 1;
                        }
                        comments.push(start..i);
                        continue;
                    }
                }
                _ => {}
            }
        }
        if top != "'" && c == '\\' {
            if i + 1 < n {
                flags[i + 1] = here;
            }
            i += 2;
            continue;
        }
        if top == "'" {
            if c == '`' {
                ticks.push((i, Backtick::Single));
            }
            if c == '\'' {
                stack.pop();
            }
        } else if top == "$'" {
            if c == '`' {
                ticks.push((i, Backtick::Ansi));
            }
            // Closes on its own quote, and nothing else opens inside it: `$(` is literal there.
            if c == '\'' {
                stack.pop();
            }
        } else if let Some(end) = spliced_end(chars, i, "$(") {
            // `$\<newline>(` too: the shell removes the pair first, in `"…"` as outside.
            stack.push("(");
            flags[i + 1..end].fill(here);
            i = end;
            continue;
        } else if c == '`' {
            ticks.push((i, Backtick::Live));
            if top == "`" {
                stack.pop();
            } else {
                stack.push("`");
            }
        } else if top == "\"" {
            // Ahead of the `$'` arm on purpose — see above. Inside `"…"` only the closing quote
            // (and a substitution, handled above) means anything.
            if c == '"' {
                stack.pop();
            }
        } else if let Some(end) =
            spliced_end(chars, i, "$'").filter(|_| dollar_opens_quote(chars, i))
        {
            stack.push("$'");
            flags[i + 1..end].fill(here);
            i = end;
            continue;
        } else if let Some(end) =
            spliced_end(chars, i, "$\"").filter(|_| dollar_opens_quote(chars, i))
        {
            // A double-quoted run whose `$` the shell drops: the same context `"` opens, so a
            // `$(`/backtick inside is live and a heredoc opener in it is real.
            stack.push("\"");
            flags[i + 1..end].fill(here);
            i = end;
            continue;
        } else if c == ')' && top == "(" {
            stack.pop();
        } else if c == '\'' || c == '"' {
            stack.push(if c == '\'' { "'" } else { "\"" });
        }
        i += 1;
    }
    (at.i, at.in_test) = (i, in_test);
}

/// `cmd` with each ACTIVE backslash-newline removed — bash's first transformation, before tokens
/// or quotes are read.
///
/// A backslash-newline splices only where the backslash is live: it is literal inside single
/// quotes and inside a comment, so those newlines stay. Kept narrow — only an UNQUOTED backslash
/// is spliced; one inside double quotes is left in place, which can only keep more text on one
/// line (the fail-closed direction for a guard reading operands).
pub fn splice_continuations(cmd: &str) -> String {
    let chars: Vec<char> = cmd.chars().collect();
    let q = quote_map(cmd);
    let hashes = Hashes::of(&chars);
    let n = chars.len();
    let mut out = String::new();
    // Where the comment the walk is in ends.
    let mut comment_to = 0usize;
    let mut i = 0usize;
    while i < n {
        let c = chars[i];
        if i >= comment_to
            && c == '#'
            && !q[i]
            && (i == 0 || !q[i - 1])
            && hashes.begins_a_comment(&chars, i)
        {
            comment_to = hashes.comment_end(&chars, i);
        }
        if c == '\\' && i + 1 < n && chars[i + 1] == '\n' && !q[i] && i >= comment_to {
            i += 2; // drop the backslash and the newline it splices
            continue;
        }
        out.push(c);
        i += 1;
    }
    out
}

/// Whether `at` stands in one of `ranges`, which are in order and apart.
fn within(ranges: &[std::ops::Range<usize>], at: usize) -> bool {
    let next = ranges.partition_point(|range| range.end <= at);
    ranges.get(next).is_some_and(|range| range.contains(&at))
}

/// Where the lines of `cmd`'s heredoc bodies stand that no shell runs as commands, or runs only
/// as a hedge ([`crate::heredoc::LayoutLine::hedge`]): a `#` there is the body's own, and no
/// comment. The reading that knows no comment still reads every body as it always did.
fn bodies_of_data(cmd: &str) -> Vec<std::ops::Range<usize>> {
    if !cmd.contains("<<") {
        return Vec::new();
    }
    let mut data = Vec::new();
    let mut start = 0usize;
    for line in crate::heredoc::heredoc_layout(cmd) {
        let end = start + line.text.chars().count();
        if line.body && (line.foreign || line.hedge || !line.executed) {
            data.push(start..end);
        }
        start = end + 1;
    }
    data
}

/// `cmd` with each comment the reading that knows comments finds blanked, its newline kept
/// (#9829's review): the text a shell that reads the comments sees, for a caller that asks how
/// a heredoc lays it out. A quote in a comment can hide a heredoc's opener from the layout, which
/// knows no comment. A `#` only #9791's rule could place is taken for a comment where `doubtful`
/// says so, and one in a heredoc body nothing runs ([`bodies_of_data`]) for none.
pub(crate) fn comments_blanked(cmd: &str, doubtful: bool) -> String {
    let data = bodies_of_data(cmd);
    let Scanned { comments, .. } = scan(
        cmd,
        Hash::Comment {
            doubtful,
            data: &data,
            in_doubt: &crate::shellsubst::hashes_in_doubt(cmd),
        },
    );
    cmd.chars()
        .enumerate()
        .map(|(i, c)| if within(&comments, i) { ' ' } else { c })
        .collect()
}

/// `cmd` cut at each newline that ends a line, each continuation a shell splices taken out, with
/// its comments read: those [`scan`] finds, reading `hash`.
fn lines_around_comments(cmd: &str, hash: Hash<'_>) -> (Vec<String>, usize) {
    let Scanned {
        flags,
        comments,
        doubts,
        ..
    } = scan(cmd, hash);
    let mut lines = Vec::new();
    let mut line = String::new();
    let mut chars = cmd.chars().enumerate();
    while let Some((i, c)) = chars.next() {
        if c == '\n' && !flags[i] {
            lines.push(std::mem::take(&mut line));
        } else if c == '\\' && !flags[i] && !within(&comments, i) {
            match chars.next() {
                Some((_, '\n')) => {}
                escaped => {
                    line.push(c);
                    line.extend(escaped.map(|(_, e)| e));
                }
            }
        } else {
            line.push(c);
        }
    }
    lines.push(line);
    (lines, doubts)
}

/// `cmd` cut at each newline that ends a line, its continuations spliced, as a reader that knows
/// no comment finds them.
fn lines_around_quotes(cmd: &str) -> Vec<String> {
    let spliced = splice_continuations(cmd);
    let quoted = quote_map(&spliced);
    let mut lines = vec![String::new()];
    for (i, c) in spliced.chars().enumerate() {
        if c == '\n' && !quoted[i] {
            lines.push(String::new());
        } else if let Some(line) = lines.last_mut() {
            line.push(c);
        }
    }
    lines
}

/// The lines of `cmd`, a text that does not lex, as the reading now split them (#9810).
///
/// A quote in a comment opens nothing. A split that does not know it joins the comment's line to
/// the next one, and the command on that line is read by no guard. So where the comments change
/// the split, that is reported, and [`on_either_reading`] judges the text again on the split that
/// reads them.
///
/// **A `#` only #9791's rule could place ([`begins_a_comment`]) is read both ways**, as every
/// other reader reads one ([`crate::shellsubst::Hashes`]): where the lines differ with it read
/// as a comment and as text, it is word text on this reading, and that is reported
/// ([`met_a_hash_in_doubt`]), so [`on_either_hash_reading`] judges the text again with it read
/// as a comment, as before #9791. Each reading is judged, so a command its quote would hide is
/// read on the other.
///
/// **Fails closed where a second such `#` is met** on either reading: the shell may take one
/// for a comment and the other for text, a split neither reading makes, so the line is reported
/// as unreadable ([`met_an_unreadable_line`]), and the call is refused. With one alone the two
/// readings are every split there is: both scans read alike up to the first such `#`, and a
/// scan that meets no second one reads the rest as each reading of it does.
fn line_split(cmd: &str) -> Vec<String> {
    let plain = lines_around_quotes(cmd);
    if !cmd.contains('#') {
        return plain;
    }
    let data = bodies_of_data(cmd);
    let in_doubt = crate::shellsubst::hashes_in_doubt(cmd);
    let around = |doubtful| {
        let hash = Hash::Comment {
            doubtful,
            data: &data,
            in_doubt: &in_doubt,
        };
        lines_around_comments(cmd, hash)
    };
    let (as_comments, doubts_as_comments) = around(true);
    let (as_text, doubts_as_text) = around(false);
    let commented = if as_text == as_comments {
        as_comments
    } else if doubts_as_comments.max(doubts_as_text) > 1 {
        met_an_unreadable_line();
        as_comments
    } else if hash_reading() == HashReading::AsBefore {
        as_comments
    } else {
        met_a_hash_in_doubt();
        as_text
    };
    if commented == plain {
        return plain;
    }
    A_COMMENT_MOVED_A_LINE.set(true);
    if COMMENTS_READ.get() {
        commented
    } else {
        plain
    }
}

/// Segment an unparseable `cmd` keeping bash's LINE structure.
///
/// The old fallback was `_resegment(cmd.split())`, and `str.split` erases newlines. On the
/// parsed path a newline IS a command boundary, so a single broken quote anywhere folded every
/// following line into the segment before it — `cd .charter/vaults`, then `cat x.json`, then a
/// stray `echo "` read as ONE command whose program was `cd`, and the vault read vanished. It
/// cuts both ways: splitting on EVERY newline strands a reader's operand when a quoted string
/// spans lines, and not splicing is not an option either.
///
/// So a newline is a boundary exactly where bash makes one: not inside a quote it has not closed
/// ([`quote_map`], which reads unbalanced input without failing), and not one a live backslash
/// spliced away ([`splice_continuations`], run first as bash runs it). Each resulting logical
/// line is then lexed on its OWN, and only a line that still will not lex falls back to the
/// crude [`resegment`], whose stranding is confined to that one line.
fn fallback_segments(cmd: &str) -> (Vec<Vec<String>>, usize) {
    let (walked, deepest) = fallback_walk(cmd);
    (walked.into_iter().map(|w| w.joined.argv).collect(), deepest)
}

/// [`fallback_segments`], each segment as [`walk_segments`] closed it, own words and all.
fn fallback_walk(cmd: &str) -> (Vec<Walked>, usize) {
    fallback_walk_reading(cmd, true)
}

/// [`fallback_walk`], reading a `case` only where `cases` says so ([`walk_segments_reading`]).
fn fallback_walk_reading(cmd: &str, cases: bool) -> (Vec<Walked>, usize) {
    let mut out: Vec<Walked> = Vec::new();
    let mut deepest = 0usize;
    // A heredoc body is a line of its own here: no `case` is read anywhere on a text that holds
    // a `<<` ([`walk_segments`]). Asked of the text once, not once a line (#9282).
    let cases = cases && !cmd.contains("<<");
    for line in line_split(cmd) {
        // Python's `str.strip()`, which counts U+001C–U+001F as blank where Rust's does not.
        if line.chars().all(is_python_space) {
            continue;
        }
        let (segments, depth) = match lex(&line) {
            Ok(toks) => walk_segments_reading(toks, cases),
            Err(_) => walk_segments_reading(resegment(&py_split(&line)), cases),
        };
        out.extend(segments);
        deepest = deepest.max(depth);
    }
    (out, deepest)
}

/// Python's `str.split()` with no argument: split on RUNS of Python whitespace, no empty pieces.
pub fn py_split(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for c in text.chars() {
        if is_python_space(c) {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
        } else {
            cur.push(c);
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// A shell command as **argv per separately-executed segment**, quoting respected, plus whether
/// the command actually PARSED.
///
/// A caller that must fail closed needs to know that the answer it just got is best-effort. The
/// leak guard is the one caller that does: it adds a raw scan of the whole string when this
/// returns `false`.
///
/// **On a command that cannot be parsed at all** (genuinely unbalanced quoting) this falls back
/// to a per-line lex, still segmented on the operators. It used to return the whole string as
/// ONE segment, and the Python docstring claimed that kept the leak guard fail-closed. It did
/// the opposite: every guard reads token 0 as the program, so one segment means one program, and
/// every invocation AFTER the first became invisible — `echo $'it\'s fine' ; cat <vault>` is
/// valid bash, trips `shlex`, and printed a vault through the shipped hook. A fallback that
/// drops guards is worse than no fallback, because the guard still looks present.
pub fn segment_argv_parsed(cmd: &str) -> (Vec<Vec<String>>, bool) {
    let (segments, parsed, _) = read(cmd);
    (segments, parsed)
}

/// [`segment_argv_parsed`], and how deeply the substitutions nested ([`substitution_depth`]).
fn read(cmd: &str) -> (Vec<Vec<String>>, bool, usize) {
    let cmd = unbacktick(cmd);
    match lex(&cmd) {
        // A walk too deep to read whole is not a parse either: the caller that falls back to
        // the raw string on `false` does so here too (#1355).
        Ok(toks) => {
            let (segments, deepest) = walk_segments(toks);
            let argv = segments.into_iter().map(|w| w.joined.argv).collect();
            (argv, deepest <= MAX_NESTING, deepest)
        }
        // Tokenized, and segmented: the leak guard has to see `--reveal` among the arguments AND
        // has to see the second command at all. Quoting is not honoured on this path — it is
        // what failed to parse — so the boundaries here are a guess, and a guess is wrong in
        // both directions. Neither is survivable on its own, so this path is not relied on
        // alone: the flag is `false`, and the caller matches the raw string as well.
        Err(_) => {
            let (segments, deepest) = fallback_segments(&cmd);
            (segments, false, deepest)
        }
    }
}

/// [`segment_argv`] as a reader that knows no `case` reads it: a pattern and its `)` are words
/// of the command that opens the arm. What a harness's own rule matcher is taken to see, so a
/// guard can tell a command only the shell's reading of a `case` finds (#9267).
pub fn segment_argv_as_a_reader_of_no_case(cmd: &str) -> Vec<Vec<String>> {
    let cmd = unbacktick(cmd);
    match lex(&cmd) {
        Ok(toks) => walk_segments_reading(toks, false)
            .0
            .into_iter()
            .map(|w| w.joined.argv)
            .collect(),
        Err(_) => fallback_walk_reading(&cmd, false)
            .0
            .into_iter()
            .map(|w| w.joined.argv)
            .collect(),
    }
}

/// [`segment_argv_parsed`], each segment with the operators around it and whether it stands
/// enclosed ([`JoinedSegment`]), from one reading. A line that does not lex gives the guessed
/// segments, each enclosed and with no operators.
pub fn segment_joined_parsed(cmd: &str) -> (Vec<JoinedSegment>, bool) {
    let cmd = unbacktick(cmd);
    match lex(&cmd) {
        Ok(toks) => {
            let (segments, deepest) = walk_segments(toks);
            let joined = segments.into_iter().map(|w| w.joined).collect();
            (joined, deepest <= MAX_NESTING)
        }
        Err(_) => {
            let (segments, _) = fallback_segments(&cmd);
            let joined = segments
                .into_iter()
                .map(|argv| JoinedSegment {
                    argv,
                    before: None,
                    after: None,
                    enclosed: true,
                    subshells: 0,
                    groups: 0,
                    substituted: true,
                    assigns_only: false,
                    own: Vec::new(),
                })
                .collect();
            (joined, false)
        }
    }
}

/// [`segment_argv_parsed`]'s segments with the operators around each ([`joined_segments`]), or
/// `None` for a command that would not tokenize — the caller that needs the operators is one
/// that fails open on a guess, as the plane-root guards do.
pub fn joined_argv(cmd: &str) -> Option<Vec<JoinedSegment>> {
    lex(&unbacktick(cmd)).ok().map(joined_segments)
}

/// How deeply the substitutions of `cmd` nest at their deepest, as [`segment_argv`] reads them:
/// the most `$( … )`, `<( … )`, `=( … )` and `${ …; }` open at once.
///
/// [`joined_segments`] hands every token to each segment still open around it, as far out as
/// [`MAX_NESTING`], so reading a line costs its length times this at most; [`crate::guardcaps`]
/// refuses a command whose depth is past that before any guard reads it (#1355). Read by the
/// very walk that segments, so the two cannot disagree.
pub fn substitution_depth(cmd: &str) -> usize {
    read(cmd).2
}

/// [`segment_argv`] and [`substitution_depth`] from one reading: what [`crate::guardcaps`]
/// measures a command by.
pub fn segments_and_depth(cmd: &str) -> (Vec<Vec<String>>, usize) {
    let (segments, _, depth) = read(cmd);
    (segments, depth)
}

/// [`segment_argv_parsed`] without the flag.
pub fn segment_argv(cmd: &str) -> Vec<Vec<String>> {
    segment_argv_parsed(cmd).0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_wordchar_answers_what_the_wordchars_table_answers_for_every_character() {
        let disagree: Vec<char> = (0..=u32::from(char::MAX))
            .filter_map(char::from_u32)
            .filter(|&c| is_wordchar(c) != WORDCHARS.contains(c))
            .collect();
        assert!(disagree.is_empty(), "{disagree:?}");
    }

    /// #9963: a quote map read as its text grows a line at a time answers, after each line,
    /// what [`quote_map`] answers for the whole text so far. Lines are made of every character
    /// that opens, closes or escapes a context, `$` runs and backslashes at their ends among
    /// them, joined by newlines as the heredoc layout folds them, each line also in parts as it
    /// splices a continuation. A line that is a lone backslash the layout folds as a
    /// continuation, so none stands last. A CR, a character of more than one byte, `#` and
    /// braces are among them too (#10074).
    #[test]
    fn a_growing_quote_map_answers_what_the_quote_map_of_the_whole_text_answers() {
        const ALPHABET: [char; 14] = [
            '\'', '"', '$', '(', ')', '\\', '`', 'a', ' ', '\r', 'é', '#', '{', '}',
        ];
        let mut seed = 0x9963_u64;
        let mut next = |below: usize| {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) as usize % below
        };
        let mut wrong = Vec::new();
        for _ in 0..20_000 {
            let mut map = GrowingQuoteMap::default();
            let mut text = String::new();
            for k in 0..next(7) + 1 {
                let line: String = loop {
                    let line: String = (0..next(8))
                        .map(|_| ALPHABET[next(ALPHABET.len())])
                        .collect();
                    if line != "\\" {
                        break line;
                    }
                };
                if k > 0 {
                    text.push('\n');
                    map.push_str("\n");
                }
                let cut = line
                    .char_indices()
                    .map(|(at, _)| at)
                    .nth(next(line.chars().count() + 1))
                    .unwrap_or(line.len());
                map.push_str(&line[..cut]);
                map.push_str(&line[cut..]);
                text.push_str(&line);
                let whole = quote_map(&text).last().copied().unwrap_or(false);
                if map.open_at_end() != whole {
                    wrong.push(format!("{text:?}: the whole text says {whole}"));
                }
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// #10074: a growing quote map answers only for a text whose next character is a newline,
    /// so a debug build refuses to grow it by anything else once it has answered.
    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "grows only by a newline first")]
    fn a_growing_quote_map_asked_mid_line_refuses_to_grow_by_more_than_a_newline() {
        let mut map = GrowingQuoteMap::default();
        map.push_str("echo 'a");
        let _ = map.open_at_end();
        map.push_str("b'");
    }

    /// #10074: nor is it asked at a line that is a lone backslash, which a newline after it
    /// would splice away.
    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "lone backslash")]
    fn a_growing_quote_map_is_not_asked_at_a_lone_backslash_line() {
        let mut map = GrowingQuoteMap::default();
        map.push_str("echo 'a\n\\");
        let _ = map.open_at_end();
    }

    /// And a question followed by a newline, or by nothing at all, is what it answers.
    #[test]
    fn a_growing_quote_map_asked_then_grown_by_a_newline_answers_again() {
        let mut map = GrowingQuoteMap::default();
        map.push_str("echo 'a");
        assert!(map.open_at_end());
        map.push_str("");
        map.push_str("\nb'");
        assert!(!map.open_at_end());
    }

    /// The segments each reading of [`on_either_reading`] gives `cmd`, in turn.
    fn segments_on_each_reading(cmd: &str) -> Vec<Vec<Vec<String>>> {
        let mut seen = Vec::new();
        let _: Option<()> = on_either_reading(|| {
            seen.push(
                segment_readings(cmd)
                    .into_iter()
                    .map(|r| r.outward)
                    .collect(),
            );
            None
        });
        seen
    }

    /// #9273 round 2: a line in which a `case` was read is judged again as a reader of no
    /// `case` reads it, so that what that reading refuses stays refused.
    #[test]
    fn a_line_with_a_case_read_is_judged_again_as_one_without() {
        let cmd = "case x in x) git add -A;; esac";
        let seen = segments_on_each_reading(cmd);
        assert_eq!(seen.len(), 2, "{seen:?}");
        assert!(seen[0].contains(&vec!["git".into(), "add".into(), "-A".into()]));
        assert_eq!(seen[1], segment_argv_as_a_reader_of_no_case(cmd));
        // A line with no `case` read is judged once.
        assert_eq!(segments_on_each_reading("echo case; git add -A").len(), 1);
    }

    /// And so is one whose reading was kept from before: a hit says a `case` was read too.
    #[test]
    fn a_large_line_with_a_case_read_is_judged_again_when_its_reading_was_kept() {
        let cmd = format!(
            "case x in x) git add -A;; esac # {}",
            "y".repeat(LARGE_READING)
        );
        for round in 0..2 {
            let seen = segments_on_each_reading(&cmd);
            assert_eq!(seen.len(), 2, "round {round}");
            assert_eq!(
                seen[1],
                segment_argv_as_a_reader_of_no_case(&cmd),
                "round {round}"
            );
        }
    }

    /// #9791: a `#` that goes on with a word hides nothing, and the line is judged again with it
    /// read as a comment, so that no line is refused less than it was.
    #[test]
    fn a_hash_that_goes_on_with_a_word_is_read_both_ways() {
        let segments = |cmd: &str| {
            let mut readings = Vec::new();
            let _: Option<()> = on_either_reading(|| {
                readings.push(segment_argv(cmd));
                None
            });
            readings
        };
        let holds = |segs: &[Vec<String>], program: &str| segs.iter().any(|s| s[0] == program);
        for cmd in [
            "echo $(a)#b; run it",
            "echo `a`#b; run it",
            "echo $(a)#$(run it)",
            "x=(a)#b; run it",
            "echo $(a)#b \"; run it",
        ] {
            let read = segments(cmd);
            // And once more where the text does not lex and its lines may part otherwise (#9844).
            let lexes = !cmd.contains('"');
            assert_eq!(read.len(), if lexes { 2 } else { 3 }, "{cmd:?}");
            assert!(holds(&read[0], "run"), "{cmd:?}: {read:?}");
            assert!(!holds(&read[1], "run"), "{cmd:?}: {read:?}");
        }
        for cmd in ["(a)#b; run it", "echo $(a) #b; run it", "echo a#b; c"] {
            assert_eq!(segments(cmd).len(), 1, "{cmd:?}");
        }
    }

    /// #9829 after #9831: in a text that does not lex, a `#` only #9791's rule can place is
    /// read both ways, as every other reader reads one, and the line it may hide is read on one
    /// of them. A second such `#` leaves a split neither reading makes, and is unreadable.
    #[test]
    fn a_hash_in_doubt_in_a_text_that_does_not_lex_is_read_both_ways() {
        let read = |cmd: &str| {
            let mut readings = Vec::new();
            let (_, unread) = unread_within(|| {
                on_either_reading(|| -> Option<()> {
                    readings.push(segment_argv(cmd));
                    None
                })
            });
            (readings, unread)
        };
        let holds = |segs: &[Vec<String>], program: &str| segs.iter().any(|s| s[0] == program);
        for cmd in [
            "echo *(#it's)\nrun it\necho '",
            "echo $(true)#it's\nrun it\necho '",
            "x=''' ' *(#1)'\n'\nrun it",
            "python3 - <<'EOF'\nx=''' ' *(#1)'\n'\nEOF\nrun it | head -9",
        ] {
            let (readings, unread) = read(cmd);
            assert_eq!(unread, None, "{cmd:?}");
            assert!(readings.len() >= 2, "{cmd:?}: {readings:?}");
            assert!(
                readings.iter().any(|segs| holds(segs, "run")),
                "{cmd:?}: {readings:?}"
            );
        }
        for cmd in [
            "echo $(true)#it's\necho *(#a'b)\nrun it\necho '",
            "echo \\ #it's\necho $(true)#x'\nrun it\necho '",
        ] {
            assert_eq!(read(cmd).1, Some(Unread::NoEnd), "{cmd:?}");
        }
    }

    /// What a cached reading met is reported again on a hit, or a long line would be read once.
    #[test]
    fn a_long_line_with_such_a_hash_is_read_both_ways_each_time() {
        let cmd = format!("echo $(a)#b; run it; echo {}", "x ".repeat(LARGE_READING));
        for _ in 0..2 {
            let mut readings = 0;
            let _: Option<()> = on_either_reading(|| {
                readings += 1;
                let _ = segment_readings(&cmd);
                None
            });
            assert_eq!(readings, 2);
        }
    }

    /// And so is one with a word split inside its `${…}`: a hit reports the split too, and the
    /// second reading is the one that splits the word at its blank.
    #[test]
    fn a_large_line_with_a_word_split_in_its_braces_is_read_both_ways_each_time() {
        let cmd = format!("echo ${{x:-a b}}; echo {}", "y".repeat(LARGE_READING));
        for round in 0..3 {
            let seen = segments_on_each_reading(&cmd);
            assert_eq!(seen.len(), 2, "round {round}");
            assert_eq!(seen[0][0], ["echo", "${x:-a b}"], "round {round}");
            assert_eq!(seen[1][0], ["echo", "${x:-a", "b}"], "round {round}");
        }
    }

    /// #10340: what a text reads as, and what that reports, is the same whichever readings filled
    /// the kept ones before it: each text is asked on every reading there is, forwards, then
    /// backwards, and each answer is the one read from the start on that reading.
    #[test]
    fn a_large_text_reads_the_same_whatever_was_read_before_it() {
        let deep = "$(echo ".repeat(MAX_NESTING + 2) + &")".repeat(MAX_NESTING + 2);
        let texts: Vec<String> = [
            "echo ${x:-a b}",
            "eval ${x:-a;b}",
            "case x in x) run it;; esac",
            "x=$(true) run it",
            "f() { run it; }; x=$(true) run it",
            "echo $(a)#b; run it",
            "echo `a # b`; run it",
            "setopt nointeractivecomments\necho a # b; run it",
            "echo a # it's\nrun it\necho '",
            "echo $(true)#it's\nrun it\necho '",
            "echo ${x:-$(true) # a}",
            deep.as_str(),
        ]
        .iter()
        .map(|shape| format!("{shape}\necho {}", "y".repeat(LARGE_READING)))
        .collect();
        let mut modes = Vec::new();
        for flags in 0..16u8 {
            for hashes in [
                HashReading::AsPlaced,
                HashReading::AsBefore,
                HashReading::OnlyCertain,
                HashReading::NoComment,
            ] {
                modes.push((
                    flags & 1 != 0,
                    flags & 2 != 0,
                    flags & 4 != 0,
                    hashes,
                    flags & 8 != 0,
                ));
            }
        }
        let read_on = |mode: ReadingNow, read: &dyn Fn() -> Vec<Reading>| {
            BRACES_OFF.set(mode.0);
            CASES_OFF.set(mode.1);
            AS_BEFORE.set(mode.2);
            HASHES.set(mode.3);
            COMMENTS_READ.set(mode.4);
            assert_eq!(reading_now(), mode, "the key carries every mode");
            met_within(|| unread_within(read))
        };
        for text in &texts {
            for mode in modes.iter().chain(modes.iter().rev()) {
                let cold = read_on(*mode, &|| read_segments(text));
                let kept = read_on(*mode, &|| segment_readings(text));
                assert!(kept == cold, "{:?} on {mode:?}", &text[..24]);
            }
        }
    }
}
