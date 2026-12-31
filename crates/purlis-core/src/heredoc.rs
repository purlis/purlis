// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Which lines of a command are a heredoc **body**, which of those are stdin DATA the guard may
//! drop, and which of them a shell would RUN.
//!
//! A port of `charter/hooks.py`'s `_strip_reader_heredocs` and its whole transitive closure —
//! `_heredoc_layout`, `_heredoc_strip_plan`, `_line_pipelines`, `_heredoc_openers`,
//! `_heredoc_opener_words`, `_heredoc_header`, `_heredoc_could_run`, `_crowded_substitutions`,
//! `_pipeline_slice`, `_line_runs_text`, `_brief_heredocs`, `_opener_program`, `_is_executor`,
//! `_desugar_ansi_c`, `_compound_holds_executor`, `_commit_message_on_stdin`,
//! `_gh_body_on_stdin`, `_ends_in_line_continuation`, `_comment_index`, `_pipeline_continues`,
//! `_segments_of` and their tables. Measured with the same AST walk #92 used: 44 definitions and
//! 1,445 lines of Python on top of stage 1, `_split_env_chdir` ([`crate::shellwrap`]) included,
//! because `_line_pipelines` names each command's program through `_split_env`.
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
//! # Why a body has to be judged at all
//!
//! `_segment_argv` shlex-splits the whole command string, so `cat > file <<'DOC' … DOC` hands the
//! body to the leak check as `cat`'s argv, and a document *describing* charter's own layout is
//! refused as a *read* of it — and documentation about charter is exactly the text most likely to
//! name these paths. So a body that is stdin DATA comes out.
//!
//! Dropping the wrong one is the expensive direction, and it has three shapes, each of which
//! shipped:
//!
//! - **a body a shell RUNS.** `cat <<'A' | bash` feeds the body to `bash`; dropping it hides the
//!   very commands the guard exists to read. So `has_executor` is per PIPELINE and not per
//!   command, and a pipeline can span physical lines.
//! - **a body that ends where the guard thinks it does and not where BASH does.** For `<<EO'F'`
//!   bash's terminator is `EOF`, while the Python's opener pattern read `EO`; dropping on that
//!   reading found no terminator, ran to the end of the input, and took real commands with it.
//!   So there is one reading of a heredoc, bash's ([`heredoc_openers`], [`heredoc_header`],
//!   [`body_extent`]), and every guard asks it (#359).
//! - **a line the whole-line pass cannot attribute at all** — a `<<` in a comment, in a group, in
//!   a substitution. One default for every body on such a line is what let a canonical handoff
//!   inside `bash <<'EOF'` reach the host with no prompt, so the fallback is **per heredoc**.
//!
//! Every ambiguity therefore resolves toward KEEPING the body visible. The guard above reads more
//! text than it strictly must; that costs a refusal, never a leak.
//!
//! # One line, read once
//!
//! The oracle's `_quote_map` is `@functools.lru_cache(maxsize=512)`, and every function below asks
//! it per POSITION. Uncached that is O(n²) per line, three times over. [`Line`] is the
//! memoisation, structurally: a line's characters and its quote map are built once and handed to
//! everything that reads them.
//!
//! # The evidence
//!
//! Stage 1's differential harness, extended rather than replaced, put the same question to this
//! module and to the frozen Python over hundreds of thousands of generated command lines,
//! comparing each answer SEPARATELY so a divergence was attributed rather than merely seen. Its
//! answers are recorded — `fixtures/corpora/shellseg-oracle.jsonl` and a coverage-chosen subset of
//! the generated cases, `shellseg-generated.jsonl.gz` (ADR 0046) — and
//! `tests/it/the_shell_is_read_the_way_python_reads_it.rs` replays them with no Python present.

mod handed;

use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use regex::Regex;

use crate::memstore::is_python_space;
use crate::shellseg::{self, Quoting, Tok};
use crate::shellsubst::{Hashes, Inward, every_substitution};
use crate::shellwrap::{self, base_lower};

/// Programs that RUN a heredoc reaching their pipeline as CODE, so its body is never data —
/// `_EXECUTORS`.
///
/// Two shapes: a shell or interpreter whose stdin IS a script (`bash <<X`, `python3 <<X`), and a
/// program that turns the stream into a COMMAND it runs (`xargs`, `parallel`, `eval`).
/// `awk`/`sed`/`grep` are deliberately absent — their program is an ARGUMENT and the heredoc is a
/// data stream, which is exactly the body that must stay strippable. A wrapper (`env`, `sudo`,
/// `nohup`, `timeout`, …) is absent too: it does not run the body, the program it wraps does, and
/// [`shellwrap::split_env`] names that program.
///
/// This is a NAME list: a shell spelled a way this set misses is a missed *deny*, never a wrong
/// one, because the fallback is to keep the body VISIBLE rather than to strip it. It holds every
/// shell [`shellwrap::is_string_shell`] knows, charter's own beside the Python's (#1325): the
/// ksh family by each name it ships under, busybox's `hush`, `rbash`, `yash` and `posh`.
const EXECUTORS: [&str; 50] = [
    "sh",
    "bash",
    "zsh",
    "fish",
    "dash",
    "ksh",
    "mksh",
    "lksh",
    "oksh",
    "loksh",
    "pdksh",
    "rbash",
    "yash",
    "posh",
    "csh",
    "tcsh",
    "ash",
    "hush",
    "busybox",
    "python",
    "python2",
    "python3",
    "pypy",
    "pypy3",
    "ipython",
    "node",
    "nodejs",
    "deno",
    "bun",
    "ts-node",
    "tsx",
    "perl",
    "ruby",
    "irb",
    "php",
    "lua",
    "luajit",
    "tclsh",
    "osascript",
    "groovy",
    "scala",
    "jshell",
    "julia",
    "elixir",
    "iex",
    "erl",
    "escript",
    "xargs",
    "parallel",
    "eval",
];

/// The programs of [`EXECUTORS`] that run a language other than the shell's (#7131): a body one
/// of them runs is that language, so a word in command position there is no shell's program.
const FOREIGN_INTERPRETERS: [&str; 28] = [
    "python",
    "python2",
    "python3",
    "pypy",
    "pypy3",
    "ipython",
    "node",
    "nodejs",
    "deno",
    "bun",
    "ts-node",
    "tsx",
    "perl",
    "ruby",
    "irb",
    "php",
    "lua",
    "luajit",
    "tclsh",
    "osascript",
    "groovy",
    "scala",
    "jshell",
    "julia",
    "elixir",
    "iex",
    "erl",
    "escript",
];

/// Whether `name` is one of [`FOREIGN_INTERPRETERS`], version suffix included (`python3.12`).
fn is_foreign_interpreter(name: &str) -> bool {
    let base = base_lower(name);
    let stem = if versioned_re().is_match(&base) {
        base.trim_end_matches(|c: char| c.is_ascii_digit() || matches!(c, '.' | '_' | '-' | '\n'))
    } else {
        base.as_str()
    };
    FOREIGN_INTERPRETERS.contains(&base.as_str()) || FOREIGN_INTERPRETERS.contains(&stem)
}

/// Programs that run their input on ANOTHER machine, so the body is a script even though the
/// local process is not a shell — `_REMOTE_SHELLS`. Kept apart from [`EXECUTORS`], which the leak
/// guard also reads: what `ssh` does with a body is a question about the handoff gate, not about
/// a secret leaving this host.
const REMOTE_SHELLS: [&str; 1] = ["ssh"];

/// The programs whose heredoc body is stdin DATA — `_READERS`.
///
/// Stage 4 (`_leak_reason`) reads this same set; it is here because
/// [`heredoc_strip_plan`] is its first caller, and one constant is what keeps the two from
/// answering differently about the same program.
const READERS: [&str; 16] = [
    "cat", "less", "more", "head", "tail", "bat", "nl", "tac", "xxd", "od", "strings", "grep",
    "rg", "ag", "awk", "sed",
];

/// The reserved words that open a compound command whose body runs commands — `_COMPOUND_WORDS`.
const COMPOUND_WORDS: [&str; 6] = ["while", "until", "for", "select", "if", "case"];

/// The tokens a COMMAND POSITION follows — `_COMMAND_POSITION_AFTER`. A word is only reserved
/// where a command word is expected, which is exactly after one of these; elsewhere it is an
/// ordinary argument.
const COMMAND_POSITION_AFTER: [&str; 15] = [
    ";", ";;", "&&", "||", "|", "|&", "&", "\n", "do", "then", "else", "elif", "in", "{", "(",
];

/// Operators that START a new command where they appear unquoted — `_COMMAND_STARTS`. A closed
/// `$( … )`, `${ … }` or `( … )` is NOT one of them: it is an argument, and the command it sits
/// in goes on.
const COMMAND_STARTS: [&str; 8] = ["&&", "||", ";;", ";", "|&", "|", "&", "\n"];

/// Separators that END a pipeline — `_PIPELINE_BREAKS`. `|` is deliberately absent: it CONTINUES
/// one, handing the body onward.
const PIPELINE_BREAKS: [&str; 6] = ["&&", "||", ";;", ";", "&", "\n"];

/// The `gh` commands whose `--body-file -` reads a body gh posts and never runs.
///
/// **`glab` has no counterpart, on purpose (#1068).** Its mr and issue commands take a
/// description as text, and `-` there opens an EDITOR rather than reading stdin (glab 1.103's
/// help), so a heredoc after a glab command is never a body glab posts. Read it as one and a body
/// a shell might run would be dropped; `a_glab_description_is_never_a_body_on_stdin` pins this.
const GH_BODY_COMMANDS: [(&str, &str); 4] = [
    ("pr", "create"),
    ("pr", "comment"),
    ("issue", "create"),
    ("issue", "comment"),
];

/// One line, read ONCE: its characters and its quote map.
///
/// Everything below indexes by CHARACTER, because CPython indexes a `str` by character and every
/// offset here is compared against one the oracle produced. The quote map is built with the line
/// because the oracle's is memoised with `lru_cache` and the callers ask it per position — see
/// the module header.
#[derive(Clone, Debug)]
pub struct Line {
    chars: Vec<char>,
    quoting: Quoting,
}

impl Line {
    /// Read `text` once.
    pub fn of(text: &str) -> Self {
        Self {
            chars: text.chars().collect(),
            quoting: Quoting::of(text),
        }
    }

    fn len(&self) -> usize {
        self.chars.len()
    }

    /// The line's CHARACTERS, for a walk that needs them but not the quote map —
    /// [`crate::livesub`]. `pub(crate)` rather than `pub`: it hands out this type's
    /// representation, and the differential compares answers rather than internals.
    pub(crate) fn chars(&self) -> &[char] {
        &self.chars
    }

    /// `_inside_quotes(line, at)`.
    fn quoted(&self, at: usize) -> bool {
        self.quoting.inside(at as isize)
    }

    /// `line.startswith(s, i)`.
    fn starts_with(&self, i: usize, s: &str) -> bool {
        let n = s.chars().count();
        i + n <= self.chars.len() && self.chars[i..i + n].iter().copied().eq(s.chars())
    }

    /// `line[a:b]`, with Python's clamping — `a` past `b` is the empty string.
    fn slice(&self, a: usize, b: usize) -> String {
        let hi = b.min(self.chars.len());
        let lo = a.min(hi);
        self.chars[lo..hi].iter().collect()
    }

    /// The line itself.
    pub fn text(&self) -> String {
        self.chars.iter().collect()
    }

    /// Whether a quote is still open at end of input — `_quote_map(line)[-1]`.
    pub fn quote_open_at_end(&self) -> bool {
        self.quoting.at_end()
    }
}

/// `_VERSIONED` from `charter/toolgate.py`: the interpreter names carrying a version suffix.
///
/// Asked of the tool gate's own pattern in the oracle rather than of a second spelling here, for
/// the reason the oracle gives: that pattern already answers "is this binary an interpreter that
/// runs text", and two regexes for one question drift apart. Its over-matching is load-bearing in
/// this direction too — a name it wrongly admits only keeps a body visible.
///
/// `\n?$` rather than `$` because CPython's `$` matches before a newline that ends the string and
/// the crate's does not.
fn versioned_re() -> &'static Regex {
    static ONCE: OnceLock<Regex> = OnceLock::new();
    ONCE.get_or_init(|| {
        Regex::new(
            r"^(?:python|pypy|node|deno|bun|perl|ruby|php|lua|bash|sh|zsh|ksh|tclsh|julia|scala|pip|uv)[0-9]+(?:[._-][0-9]+)*\n?$",
        )
        .expect("a pattern this module wrote")
    })
}

/// `_opener_program`'s shape test: a program name is `[a-z0-9_.+-]+` and nothing else.
fn plain_name_re() -> &'static Regex {
    static ONCE: OnceLock<Regex> = OnceLock::new();
    ONCE.get_or_init(|| Regex::new(r"^[a-z0-9_.+-]+$").expect("a pattern this module wrote"))
}

/// Whether `name` is a program in [`EXECUTORS`], version suffix included — `_is_executor`.
pub fn is_executor(name: &str) -> bool {
    let base = base_lower(name);
    EXECUTORS.contains(&base.as_str()) || versioned_re().is_match(&base)
}

/// One heredoc a line opens: where its `<<` stands, and bash's reading of the header after it.
///
/// **The one reading of a heredoc.** Every guard that asks which heredocs a line opens, where a
/// body ends or whether it expands asks [`heredoc_openers`], [`heredoc_header`] and
/// [`body_extent`], and nothing else. The frozen Python had a second reading, the `_HEREDOC_RE`
/// pattern, which knew only a delimiter spelled as one identifier inside one pair of quotes.
/// Where the two disagreed about one line, the strip plan paired one reading's opener with the
/// other's body, and a real command after a heredoc was dropped as body text (#359).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opener {
    /// The CHARACTER offset of the `<`.
    pub start: usize,
    /// The header bash reads after it.
    pub header: Header,
    /// The `<<` stands inside a bracket where a shell may read it as a shift or as plain text
    /// and open no heredoc at all ([`ShiftContext`]). A caller reads such an opener BOTH ways:
    /// [`heredoc_layout`] drops no body from there on and reads every one as lines a shell
    /// runs, and [`crate::livesub::live_substitution`] walks the text once as each reading.
    pub maybe_shift: bool,
}

/// The brackets a walk is inside where a `<<` may be a shift or plain text rather than a
/// heredoc opener: `(( … ))` and `$(( … ))` arithmetic, `$[ … ]`, `${ … }` and an assignment's
/// subscript `name[ … ]`.
///
/// Checked against GNU bash 3.2.57 and zsh 5.9: with `(( 1<<"2" ))`, `$[1<<"2"]`,
/// `$((1<<"2"))`, `${v:-1<<"2"}`, `x=((1<<"2"))` or `a[1<<"2"]=x` on a line, one or both
/// shells run the lines after it, where a heredoc reading makes them a body delimited by `2`.
///
/// **Where it stands is not asked, on purpose.** Whether `((` opens arithmetic depends on
/// position (command position does; inside `[[ … ]]`, a zsh glob or `${…}` it may not), and
/// bash re-reads a `((` or `$((` whose parentheses do not close as `))` as two groups, where the
/// `<<` is a heredoc after all. A walk of characters cannot settle every one of those, and a
/// wrong guess either way hides lines. So nothing here decides "shift" or "heredoc": inside any
/// of these brackets the `<<` is read both ways ([`Opener::maybe_shift`]), which only ever reads
/// more lines than either reading alone. A bracket that never closes keeps the rest of the line
/// inside it, which errs the same way.
///
/// One type, stepped by [`heredoc_openers`] (the leak guard and A7) and by
/// [`crate::livesub::live_substitution`] (A5 and A6), so the two cannot disagree about where a
/// bracket opens or closes. Each steps only UNQUOTED characters; quoting is theirs to read.
#[derive(Clone, Debug, Default)]
pub struct ShiftContext {
    /// The closer each open bracket waits for, innermost last, and whether a `<<` inside it may
    /// be a shift.
    open: Vec<(char, bool)>,
}

impl ShiftContext {
    /// Whether a `<<` here may be a shift or plain text.
    pub fn may_shift(&self) -> bool {
        self.open.iter().any(|&(_, shift)| shift)
    }

    /// Read the unquoted character at `i` and answer how many characters that took.
    ///
    /// A closer closes the innermost bracket waiting for it and every bracket opened inside
    /// that one; a closer nothing waits for is text (`case x in a)`).
    pub fn step(&mut self, chars: &[char], i: usize) -> usize {
        let next = chars.get(i + 1).copied();
        match chars[i] {
            '\\' => 2, // an escaped character opens and closes nothing
            '$' if next == Some('[') => {
                self.open.push((']', true));
                2
            }
            '$' if next == Some('{') => {
                self.open.push(('}', true));
                2
            }
            '(' if next == Some('(') => {
                self.open.push((')', true));
                self.open.push((')', true));
                2
            }
            '(' => {
                self.open.push((')', false));
                1
            }
            '{' => {
                self.open.push(('}', false));
                1
            }
            '[' => {
                // `a[…]`: a subscript. `[[` and `[` in command position are tests.
                let subscript = i > 0 && (chars[i - 1].is_alphanumeric() || chars[i - 1] == '_');
                self.open.push((']', subscript));
                1
            }
            c @ (')' | ']' | '}') => {
                if let Some(k) = self.open.iter().rposition(|&(want, _)| want == c) {
                    self.open.truncate(k);
                }
                1
            }
            _ => 1,
        }
    }
}

/// The heredocs `line` opens, left to right — `_heredoc_openers`, read the way bash reads them.
///
/// An opener is an unquoted `<<` that is not part of a here-string's `<<<` and has a delimiter
/// word after it ([`heredoc_header`]). A `<<` inside quotes opens nothing: `echo "use <<EOF for
/// heredocs"` is a sentence and `rg -n '<<\w' docs/` is a pattern. Counting one costs twice —
/// the count stops agreeing with the lexer's, which makes every plan on the line unknown, and
/// the phantom becomes a heredoc whose terminator never arrives, so its "body" swallows the rest
/// of the input and the REAL opener after it is never consulted. A `<<<` is stepped over whole,
/// because the last two of its characters are no opener.
///
/// A `<<` in a `#` comment is still counted. The lexer does not count it, so the counts
/// disagree, the strip plan is unknown, and every body on the line stays visible, which only
/// ever shows a guard more text.
///
/// A `<<` inside arithmetic, `${…}` or a subscript is counted too, and marked
/// [`Opener::maybe_shift`]: the shell may read it as a shift, and then the lines after it are
/// commands. Its header is read as text rather than skipped, because that is what it is then.
pub fn heredoc_openers(line: &Line) -> Vec<Opener> {
    openers_after(line, &mut ShiftContext::default())
}

/// [`heredoc_openers`] for a line that begins inside whatever brackets `ctx` holds open, and
/// leaves `ctx` holding what is open at its end. Arithmetic and `${…}` may span lines, and a
/// `<<` on the second line of `(( 1 +` is as much a shift as one on the first.
fn openers_after(line: &Line, ctx: &mut ShiftContext) -> Vec<Opener> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < line.len() {
        if line.starts_with(i, "<<<") {
            i += 3;
        } else if line.starts_with(i, "<<") && !line.quoted(i) {
            match heredoc_header(line, i) {
                Some(header) => {
                    let start = i;
                    let maybe_shift = ctx.may_shift();
                    i = if maybe_shift { i + 2 } else { header.end };
                    out.push(Opener {
                        start,
                        header,
                        maybe_shift,
                    });
                }
                None => i += 2,
            }
        } else if line.quoted(i) {
            i += 1;
        } else {
            i += ctx.step(&line.chars, i);
        }
    }
    out
}

/// What [`heredoc_header`] read: `(delimiter, it expands, `<<-` strips tabs, index past the
/// header)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Header {
    /// The delimiter after BASH's quote removal — `EOF` for `<<EO'F'`.
    pub delim: String,
    /// Whether the body expands. **Any quoting anywhere in the delimiter makes the whole body
    /// literal** — `<<'EOF'`, `<<"EOF"`, `<<\EOF` and even `<<EO'F'` all stop expansion, verified
    /// against bash.
    pub expands: bool,
    /// The `<<-` flag.
    pub dash: bool,
    /// One past the header.
    pub end: usize,
    /// The shells end this body at different lines — a `$"…"` in the delimiter, which bash reads
    /// as the double-quoted word and zsh as a `$` before it. `delim` is bash's reading; a caller
    /// must not let either reading hide a line the other runs.
    pub shells_disagree: bool,
}

/// `_heredoc_header`: bash's own reading of the `<<` at `i`, or `None` when no delimiter word
/// follows.
///
/// The ONLY source for where a body ENDS. The Python's other reading, `_HEREDOC_RE`, stopped at
/// the first quote (`<<'EO'F` read as `EO`), so its terminator was never found, the "body" ran to
/// the end of the input, and the commands after the heredoc went with it.
///
/// Quote removal is bash's, checked against GNU bash 3.2.57 and zsh 5.9, which agree on every
/// form here but one:
///
/// - `'…'` is literal, and `\x` outside quotes is `x`;
/// - inside `"…"` a backslash is removed before `$`, `` ` ``, `"` and `\`, and a
///   backslash-newline goes altogether (`<<"EO\<newline>F"` is `EOF`); before anything else the
///   backslash stays (`"E\xF"` is `E\xF`);
/// - `$'…'` is ANSI-C quoting and is decoded (`<<$'E\x4fF'` is `EOF`), by the same
///   [`shellseg::ansi_c_decode`] every guard's word reader uses;
/// - `$"…"` is read as bash reads it, the double-quoted word (`<<$"EOF"` is `EOF`), which is the
///   reading the word reader takes for `$"…"` everywhere else. zsh 5.9 reads `$EOF` there, so
///   the two shells end the body at different lines, and [`Header::shells_disagree`] says so:
///   the layout then drops nothing and reads the body as a shell would run it, and A5 reads it
///   as commands.
/// - a backslash-newline outside quotes is removed before the header is read, so it is neither
///   a blank nor quoting: `<<E\<newline>OF` is the unquoted delimiter `EOF`, whose body expands.
pub fn heredoc_header(line: &Line, i: usize) -> Option<Header> {
    heredoc_header_noting(line, i, &mut Vec::new()).0
}

/// [`heredoc_header`], where its reading of the delimiter ended (`usize::MAX` at a quotation
/// that never closes), and the quotations it read in `quotations`: for each, the first and last
/// length of a prefix of the line that would end with it still open.
fn heredoc_header_noting(
    line: &Line,
    i: usize,
    quotations: &mut Vec<(usize, usize)>,
) -> (Option<Header>, usize) {
    // A quotation a shell would not find the end of: a shell errors, and nothing runs.
    let unterminated = |from: usize, quotations: &mut Vec<(usize, usize)>| {
        quotations.push((from, usize::MAX));
        (None, usize::MAX)
    };
    let chars = &line.chars;
    let n = chars.len();
    let mut j = i + 2;
    let mut dash = false;
    if j < n && chars[j] == '-' {
        dash = true;
        j += 1;
    }
    // `" \t"`, not `\s`: bash's header skips a blank but not a newline.
    let continuation = |j: usize| j + 1 < n && chars[j] == '\\' && chars[j + 1] == '\n';
    while j < n && (chars[j] == ' ' || chars[j] == '\t' || continuation(j)) {
        j += if continuation(j) { 2 } else { 1 };
    }
    let mut parts = String::new();
    let mut quoted = false;
    let mut shells_disagree = false;
    while j < n {
        let c = chars[j];
        let next = chars.get(j + 1).copied();
        if " \t\n;&|<>()".contains(c) {
            break;
        }
        if continuation(j) {
            j += 2;
        } else if c == '\\' {
            quoted = true;
            if let Some(x) = next {
                parts.push(x);
            }
            j += 2;
        } else if c == '$' && next == Some('$') {
            // The PID, never the `$` of a quotation after it: `$$'x'` is `$$` and then `'x'`.
            parts.push_str("$$");
            j += 2;
        } else if c == '$' && next == Some('\'') {
            // ANSI-C: the quotation ends at the first `'` no backslash escapes.
            let mut k = j + 2;
            let mut raw: Vec<char> = Vec::new();
            while k < n && chars[k] != '\'' {
                if chars[k] == '\\' && k + 1 < n {
                    raw.extend([chars[k], chars[k + 1]]);
                    k += 2;
                } else {
                    raw.push(chars[k]);
                    k += 1;
                }
            }
            if k >= n {
                return unterminated(j + 2, quotations);
            }
            quotations.push((j + 2, k));
            quoted = true;
            parts.push_str(&shellseg::ansi_c_decode(&raw));
            j = k + 1;
        } else if c == '$' && next == Some('"') {
            shells_disagree = true;
            j += 1; // `$"…"` is the double-quoted word; the `"` is read next
        } else if c == '\'' {
            let Some(off) = chars[j + 1..].iter().position(|&x| x == '\'') else {
                return unterminated(j + 1, quotations);
            };
            let end = j + 1 + off;
            quotations.push((j + 1, end));
            quoted = true;
            parts.extend(chars[j + 1..end].iter());
            j = end + 1;
        } else if c == '"' {
            let mut k = j + 1;
            loop {
                let Some(&x) = chars.get(k) else {
                    return unterminated(j + 1, quotations);
                };
                if x == '"' {
                    break;
                }
                match (x, chars.get(k + 1).copied()) {
                    ('\\', Some('\n')) => k += 2,
                    ('\\', Some(e)) if "$`\"\\".contains(e) => {
                        parts.push(e);
                        k += 2;
                    }
                    _ => {
                        parts.push(x);
                        k += 1;
                    }
                }
            }
            quotations.push((j + 1, k));
            quoted = true;
            j = k + 1;
        } else {
            parts.push(c);
            j += 1;
        }
    }
    // `delim or quoted` — an EMPTY delimiter is a real heredoc when it was written as one.
    // `<<""` and `<<''` name the empty string, do not expand, and end at the first empty line;
    // `<<` with no word after it is not a heredoc at all. Testing the delimiter alone collapsed
    // the two, and charter refused `<<""` bodies that bash does not expand.
    if parts.is_empty() && !quoted {
        return (None, j);
    }
    let header = Header {
        delim: parts,
        expands: !quoted,
        dash,
        end: j,
        shells_disagree,
    };
    (Some(header), j)
}

/// Where the body of a heredoc ends in `lines`, the lines that follow its command line:
/// `(how many of them are body, whether the terminator line comes next)`.
///
/// Bash ends a body on a line EQUAL to the delimiter — a `<<-` ignoring only leading TABS. Not
/// `.strip()`: a lenient match ends a KEPT (shell) body early, and the real read that spills
/// past it is then read as the next heredoc's body and, if that one is a reader's, stripped
/// away. In a body that EXPANDS, a trailing backslash splices the next line onto it, so that
/// line cannot be the terminator and bash reads on past it (GNU bash 3.2.57 and zsh 5.9 both
/// run the `$(…)` in `cat <<EOF`, `a\`, `EOF`, `$(…)`, `EOF`).
///
/// The one body walk: [`heredoc_layout`] (the leak guard and A7) and
/// [`crate::livesub::heredoc_bodies`] (A5 and A6) both end a body here.
///
/// Only the lines up to the terminator are taken from `lines`, so a caller may hand it the rest
/// of a command lazily and pay for the body alone (#8758).
pub fn body_extent<S: AsRef<str>>(
    lines: impl IntoIterator<Item = S>,
    delim: &str,
    expands: bool,
    dash: bool,
) -> (usize, bool) {
    let mut spliced = false;
    let mut k = 0;
    for line in lines {
        let line = line.as_ref();
        let compared = if dash {
            line.trim_start_matches('\t')
        } else {
            line
        };
        if !spliced && compared == delim {
            return (k, true);
        }
        spliced = expands && ends_in_line_continuation(line);
        k += 1;
    }
    (k, false)
}

/// `cmd` with each unquoted ANSI-C `$'…'` rewritten as an ordinary shell-quoted token —
/// `_desugar_ansi_c`, decoded by [`shellseg::ansi_c_decode`].
///
/// `shlex` does not know `$'…'`: it reads `$` as a bare character and the following `'…'` as a
/// plain single-quoted string, so `$'\''` (one apostrophe) leaves a dangling quote that swallows
/// the rest of the line, and a `| sh -s` after it stopped being a token. The executor behind it
/// was never seen and a heredoc body it runs was stripped as data. [`shellseg::lex`] now reads
/// `$'…'` itself, so this rewrite and a plain lex give the same tokens; it stays because the
/// recorded corpus pins its output (`dac`).
///
/// Only an UNQUOTED `$'` is a real ANSI-C string; inside `'…'` or `"…"` the `$` is literal, so
/// the quote map gates it. The terminator is the first unescaped `'`, exactly as bash ends it.
pub fn desugar_ansi_c(line: &Line) -> String {
    let chars = &line.chars;
    let n = chars.len();
    if !chars.windows(2).any(|w| w == ['$', '\'']) {
        return line.text();
    }
    let mut out = String::new();
    let mut i = 0usize;
    while i < n {
        if line.starts_with(i, "$'") && !line.quoted(i) {
            let mut j = i + 2;
            let mut raw: Vec<char> = Vec::new();
            while j < n && chars[j] != '\'' {
                if chars[j] == '\\' && j + 1 < n {
                    raw.extend([chars[j], chars[j + 1]]);
                    j += 2;
                } else {
                    raw.push(chars[j]);
                    j += 1;
                }
            }
            // The one decoder the command-line reader uses too, so `$'\x67it'` is `git` here as
            // it is to every guard.
            let buf = shellseg::ansi_c_decode(&raw);
            out.push_str(&shellseg::shell_quote(&buf));
            i = if j < n { j + 1 } else { n }; // step over the closing quote
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// `_LIVE_BACKTICK_RE.search`: whether any backtick could open or close a substitution.
///
/// The Python is `(?<!\\)(?:\\\\)*` + a backtick, and that is exactly "a backtick behind an EVEN
/// run of backslashes": with an odd run, every start the pairs could take is preceded by a
/// backslash the lookbehind refuses. Written as the parity test it is, because the regex form
/// invites the reading "a backtick not preceded by a backslash", which is a different and wrong
/// predicate.
fn has_live_backtick(chars: &[char]) -> bool {
    for (i, &c) in chars.iter().enumerate() {
        if c != '`' {
            continue;
        }
        let mut run = 0usize;
        while run < i && chars[i - 1 - run] == '\\' {
            run += 1;
        }
        if run.is_multiple_of(2) {
            return true;
        }
    }
    false
}

/// Whether `toks` contain a compound command whose body runs an executor in command position —
/// `_compound_holds_executor`.
///
/// The pipeline splitter treats the `;`/`&&` inside `while … do … done` as pipeline boundaries,
/// so an `eval`/`sh` in the body is attributed to a different pipeline than the heredoc it
/// consumes. Rather than model the compound's structure, [`line_pipelines`] bails to `None` when
/// this is true — the safe answer that keeps every body visible. The executor must stand where a
/// command begins, so `grep eval f` does not count.
pub fn compound_holds_executor(toks: &[Tok]) -> bool {
    let mut seen_compound = false;
    let mut prev = "\n".to_string(); // start of line is a command position
    for t in toks {
        if t.bare
            && COMPOUND_WORDS.contains(&t.text.as_str())
            && COMMAND_POSITION_AFTER.contains(&prev.as_str())
        {
            seen_compound = true;
        } else if seen_compound
            && t.bare
            && COMMAND_POSITION_AFTER.contains(&prev.as_str())
            && is_executor(&t.text)
        {
            return true;
        }
        if t.bare {
            prev = t.text.clone();
        }
    }
    false
}

/// One pipeline of a line: the commands in it, whether anything in it runs text, and how many
/// `<<` each command opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pipeline {
    /// `argvs[k]` is command `k`'s argv, program first ([`shellwrap::split_env`]).
    pub argvs: Vec<Vec<String>>,
    /// Per PIPELINE, not per command: a body a reader opens is run all the same if any command
    /// downstream of it in the pipe is a shell.
    pub executor: bool,
    /// Whether a command in it runs shell text: an executor that is no interpreter of another
    /// language ([`FOREIGN_INTERPRETERS`]), per pipeline as [`Pipeline::executor`] is (#7131).
    pub shell: bool,
    /// `argvs[k]` opened `hcounts[k]` of the `<<` on this line.
    pub hcounts: Vec<usize>,
}

/// `line` as its pipelines, or `None` when the line cannot be attributed safely —
/// `_line_pipelines`.
///
/// Split on the control operators that separate pipelines (`;`, `&&`, `||`, `&`, `;;`) but NOT on
/// `|`, because a pipeline shares one execution fate: in `zsh`'s `MULTIOS` even a body a single
/// pipe appears to discard (`cat <<A | bash <<B`) reaches both.
///
/// `None` rather than a guess for four shapes, and each is a measured defect:
///
/// - a **group, subshell or substitution** (`{ … }`, `( … )`, `$( … )`), whose output can be
///   re-piped (`{ cat <<X; } | bash`);
/// - a **compound command** — `while`/`until`/`for`/`select`, `if`/`case` — whose own `;` is not
///   a pipeline boundary, so `cat <<'EOF' | while read l; do eval "$l"; done` attributed the
///   `eval` to a pipeline the heredoc was not in;
/// - a **live backtick**, which needs saying separately because the lexer does not treat it as
///   punctuation: it folds `` x=`bash `` into one word, so the answer that comes back is WRONG
///   rather than absent and a caller whose fallback fires only on `None` never fires;
/// - **unbalanced quoting**, which the lexer refuses outright.
///
/// An ESCAPED backtick is the one exception, because it starts no substitution in any quoting
/// context — a PR title such as ``--title "keeps its \`~/\`"`` used to leave its line
/// unattributable.
pub fn line_pipelines(line: &Line) -> Option<Vec<Pipeline>> {
    if has_live_backtick(&line.chars) {
        return None;
    }
    let toks = shellseg::split_punctuation(shellseg::lex(&desugar_ansi_c(line)).ok()?);
    if compound_holds_executor(&toks) {
        // A loop or conditional whose body runs the piped heredoc: keep every body visible
        // rather than split it away at the compound's own separators.
        return None;
    }
    let mut pipelines: Vec<Vec<Vec<String>>> = Vec::new();
    let mut current: Vec<Vec<String>> = vec![Vec::new()];
    for t in toks {
        if !t.bare {
            current.last_mut().expect("never empty").push(t.text);
        } else if t.is_grouping() {
            return None; // a group/subshell/substitution — do not guess
        } else if t.text == "|" || t.text == "|&" {
            current.push(Vec::new());
        } else if t.is_control_op() {
            pipelines.push(std::mem::replace(&mut current, vec![Vec::new()]));
        } else {
            current.last_mut().expect("never empty").push(t.text);
        }
    }
    pipelines.push(current);
    Some(
        pipelines
            .into_iter()
            .map(|cmds| {
                let split: Vec<shellwrap::Invocation> = cmds
                    .iter()
                    .map(|c| shellwrap::split_env_chdir(c.as_slice()))
                    .collect();
                // The count is over token TEXT, quoted or not, because it is compared against
                // the openers' count and a disagreement is what makes the plan unknown.
                let hcounts = cmds
                    .iter()
                    .map(|c| c.iter().filter(|tk| tk.as_str() == "<<").count())
                    .collect();
                // `source /dev/stdin` and `. /dev/stdin` run their stdin as shell (#7131).
                // So does a program the shell builds (`$SHELL`), read as bash (round 7).
                let sources_stdin = |it: &shellwrap::Invocation| {
                    (SOURCING.contains(&it.prog.as_str())
                        && shellwrap::takes_its_script_from_stdin(&it.prog, &it.argv))
                        || shellwrap::built_program_takes_its_script_from_stdin(&it.prog, &it.argv)
                };
                // A program named by a pattern (`/bin/ba?h`) is whatever the shell expands it to.
                let globbed = |it: &shellwrap::Invocation| a_pattern_may_name_a_shell(&it.prog);
                let executor = cmds.iter().zip(split.iter()).any(|(c, it)| {
                    !c.is_empty()
                        && (is_executor(&c[0])
                            || is_executor(&it.prog)
                            || through_busybox(it)
                            || sources_stdin(it)
                            || globbed(it))
                });
                let shell_runs = |name: &str| is_executor(name) && !is_foreign_interpreter(name);
                let shell = cmds.iter().zip(split.iter()).any(|(c, it)| {
                    !c.is_empty()
                        && (shell_runs(&c[0])
                            || shell_runs(&it.prog)
                            || through_busybox(it)
                            || sources_stdin(it)
                            || globbed(it))
                });
                Pipeline {
                    argvs: split.into_iter().map(|it| it.argv).collect(),
                    executor,
                    shell,
                    hcounts,
                }
            })
            .collect(),
    )
}

/// The words of the command that opens the `<<` at `start` — its program first — or `None` when
/// the source does not settle what that program is. `_heredoc_opener_words`.
///
/// Read off the SOURCE rather than off the token stream, because this is only reached when the
/// line is one [`line_pipelines`] would not attribute, which is exactly when the token stream is
/// not a reliable map of it.
///
/// The command begins after the last thing that STARTS one: an unquoted control operator, or a
/// group/substitution that is still OPEN at the `<<`. A substitution that has already CLOSED is
/// an argument — a redirect target (`cat > "$(date +%F).md" <<'EOF'`), a flag value — and so is a
/// `${…}`; cutting at either lost a program that was plainly nameable.
///
/// `None` when the program word is not a name: `${RUNNER} <<'EOF'` is decided at runtime, and in
/// `$(which bash) <<'EOF'` the substitution IS the program. Both make [`heredoc_could_run`]
/// search the body.
pub fn heredoc_opener_words(line: &Line, start: usize) -> Option<Vec<String>> {
    let (words, _) = opener_walk(line, start);
    if words.is_empty() { None } else { Some(words) }
}

/// The words of every command a substitution open at the `<<` at `start` stands in, outermost
/// first — the commands that receive the heredoc's text as the substitution's OUTPUT.
///
/// `bash -c "$(cat <<'EOF' … )"` opens its heredoc with `cat`, and `bash` runs what `cat`
/// prints; so does `ssh host "$(cat …)"`, `source /dev/stdin <<< "$(cat …)"`, and a runner
/// nobody can name (`$SHELL -c "$(cat …)"`). A substitution standing where a command's program
/// goes (`$(cat <<'EOF' … )` alone) runs its output as that command, and reads here as a
/// command with no words before it. [`heredoc_could_run`] asks each of them (#488's review).
///
/// Only substitutions are listed — `$( … )`, a backtick, `<( … )` and `>( … )` — because their
/// output is handed on. A subshell `( … )` or a group `{ …; }` hands nothing on.
pub fn enclosing_commands(line: &Line, start: usize) -> Vec<Enclosing> {
    opener_walk(line, start).1
}

/// One command a substitution stands in — [`enclosing_commands`]' answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Enclosing {
    /// The command's words before the substitution.
    pub words: Vec<String>,
    /// The substitution starts a word of its own (`FOO=1 $( … )`, `bash -c "$( … )"`) rather
    /// than continuing one (`x=$( … )`, `x="$( … )"`). Where no program stands before it, a
    /// substitution that starts its own word IS the program.
    pub own_word: bool,
}

/// [`heredoc_opener_words`]'s walk, keeping the enclosing substitutions' commands as well.
fn opener_walk(line: &Line, start: usize) -> (Vec<String>, Vec<Enclosing>) {
    let mut walk = OpenerWalker::new(line);
    walk.advance(start);
    (walk.words(start), walk.enclosing())
}

/// The walk of [`opener_walk`], which can go on from where it stopped: the openers of one line
/// come in order, and a walk begun again at the front for each read the line's start as many
/// times as it holds openers (#8861).
///
/// The steps depend on the line alone and `start` only says where to stop, so a walk that went
/// on to a later `start` is the walk that began there.
struct OpenerWalker<'a> {
    line: &'a Line,
    /// Command starts saved across open groups, each with where the group opened when it is a
    /// substitution whose output its command receives, and `None` for a subshell or a group.
    stack: Vec<(usize, Option<usize>)>,
    /// Inside a backtick substitution?
    btick: bool,
    cmd: usize,
    i: usize,
    /// The fewest frames the stack has held since a caller last set it to the stack's length:
    /// the frames below it are the ones a caller's notes on them still stand for.
    low: usize,
}

impl<'a> OpenerWalker<'a> {
    fn new(line: &'a Line) -> Self {
        Self {
            line,
            stack: Vec::new(),
            btick: false,
            cmd: 0,
            i: 0,
            low: 0,
        }
    }

    fn pop(&mut self) -> Option<(usize, Option<usize>)> {
        let frame = self.stack.pop();
        self.low = self.low.min(self.stack.len());
        frame
    }

    /// Read on up to the `<<` at `start`, which is no earlier than the last one asked for.
    fn advance(&mut self, start: usize) {
        let line = self.line;
        let chars = &line.chars;
        let n = start.min(chars.len());
        while self.i < n {
            let i = self.i;
            if chars[i] == '\\' {
                self.i += 2; // an escaped character is never a delimiter
                continue;
            }
            // A `$(` inside `"…"` opens a command too (#488). The quote map marks its `$` and `(`
            // as quoted, since they stand in the string, and what follows them as NOT quoted, since
            // that is the substitution's command. So the `$(` is asked about before the
            // quoted-skip, and only where the map shows it opened a command context: inside `'…'`
            // or `$'…'` it is literal, and the text after it stays quoted.
            let opens_command = line.starts_with(i, "$(") && !line.quoted(i + 2);
            // A backtick is asked about BEFORE the quoted-skip, because the quote map marks the
            // OPENING backtick of a pair inside `"…"` as quoted and its closing partner as not —
            // correct for that map, and half a pair here. Seeing one half toggled `btick` the wrong
            // way and left `cmd` past the closing backtick.
            if chars[i] != '`' && !opens_command && line.quoted(i) {
                self.i += 1;
                continue;
            }
            // `${…}` needs no case of its own: `{` saves the command start and `}` restores it, so a
            // parameter expansion leaves it exactly where it was.
            if opens_command {
                self.stack.push((self.cmd, Some(i)));
                self.cmd = i + 2;
                self.i += 2;
                continue;
            }
            let c = chars[i];
            if c == '`' {
                // A backtick substitution is a group like `$( … )`, and needs saying separately
                // because one character both opens and closes it. Without this, a separator INSIDE
                // the backticks moved the command start past the real program.
                if self.btick {
                    self.cmd = self.pop().map_or(0, |(saved, _)| saved);
                } else {
                    self.stack.push((self.cmd, Some(i)));
                    self.cmd = i + 1;
                }
                self.btick = !self.btick;
            } else if c == '(' || c == '{' {
                // `<(` and `>(` are process substitutions: their output is handed on as a path.
                let handed_on = c == '(' && i > 0 && (chars[i - 1] == '<' || chars[i - 1] == '>');
                self.stack
                    .push((self.cmd, handed_on.then_some(i - usize::from(handed_on))));
                self.cmd = i + 1;
            } else if (c == ')' || c == '}') && !self.stack.is_empty() {
                self.cmd = self.pop().expect("just checked").0; // the group was an argument
            } else {
                match COMMAND_STARTS
                    .iter()
                    .find(|op| line.starts_with(i, op))
                    .copied()
                {
                    Some(op) => {
                        self.cmd = i + op.chars().count();
                        self.i += op.chars().count();
                    }
                    None => self.i += 1,
                }
                continue;
            }
            self.i += 1;
        }
    }

    /// The words of the command the `<<` at `start` (where the walk stopped) opens in.
    fn words(&self, start: usize) -> Vec<String> {
        let n = start.min(self.line.chars.len());
        shellseg::py_split(&self.line.slice(self.cmd, n))
    }

    /// The command the substitution that opened at `at` stands in, which began at `saved`.
    fn enclosing_at(&self, saved: usize, at: usize) -> Enclosing {
        Enclosing {
            words: shellseg::py_split(&self.line.slice(saved, at)),
            own_word: self.starts_its_own_word(saved, at),
        }
    }

    /// [`Enclosing::own_word`] of that substitution.
    fn starts_its_own_word(&self, saved: usize, at: usize) -> bool {
        let chars = &self.line.chars;
        // A `"` right in front belongs to the substitution's word: `"$( … )"` is one.
        let word_start = if at > saved && chars[at - 1] == '"' {
            at - 1
        } else {
            at
        };
        word_start == saved || is_python_space(chars[word_start - 1])
    }

    fn enclosing(&self) -> Vec<Enclosing> {
        self.stack
            .iter()
            .filter_map(|&(saved, opened)| opened.map(|at| self.enclosing_at(saved, at)))
            .collect()
    }
}

/// [`heredoc_could_run`] for the openers of one line in turn, which keeps what one opener's
/// answer has in common with the next's: the walk to the opener, the answer for each
/// substitution it stands in, and the answer for each pipeline. Each is read once for the line
/// where [`heredoc_could_run`] read them once per opener, a square of the line's length for a
/// line of unclosed openers (#8861).
struct CouldRun<'a> {
    line: &'a Line,
    walk: OpenerWalker<'a>,
    last: usize,
    /// For each frame of the walk's stack, whether it or one below it is a substitution whose
    /// command runs what it is handed ([`runs_what_it_is_handed`]).
    runs: Vec<bool>,
    /// What has been read of each command a substitution stands in, by where it starts.
    handed: HashMap<usize, handed::Handed>,
    /// Where each unquoted pipeline break of the line stands, and how long it is.
    breaks: OnceCell<Vec<(usize, usize)>>,
    /// [`line_runs_text`] of each pipeline slice asked about, by its bounds.
    slices: HashMap<(usize, usize), bool>,
}

impl<'a> CouldRun<'a> {
    fn new(line: &'a Line) -> Self {
        Self {
            line,
            walk: OpenerWalker::new(line),
            last: 0,
            runs: Vec::new(),
            handed: HashMap::new(),
            breaks: OnceCell::new(),
            slices: HashMap::new(),
        }
    }

    /// Whether any substitution open at the walk's `<<` stands in a command that runs its output.
    fn enclosing_run(&mut self) -> bool {
        self.runs.truncate(self.walk.low);
        self.walk.low = self.walk.stack.len();
        for k in self.runs.len()..self.walk.stack.len() {
            let below = k > 0 && self.runs[k - 1];
            let (saved, opened) = self.walk.stack[k];
            let here = opened.is_some_and(|at| {
                let own_word = self.walk.starts_its_own_word(saved, at);
                self.handed
                    .entry(saved)
                    .or_insert_with(|| handed::Handed::new(saved))
                    .runs(self.line, at, own_word)
            });
            self.runs.push(below || here);
        }
        self.runs.last().copied().unwrap_or(false)
    }

    /// [`line_runs_text`] of [`pipeline_slice`] at `start`.
    fn pipeline_runs_text(&mut self, start: usize) -> bool {
        let line = self.line;
        let breaks = self.breaks.get_or_init(|| {
            let n = line.len();
            let mut found = Vec::new();
            let mut i = 0usize;
            while i < n {
                if line.quoted(i) {
                    i += 1;
                    continue;
                }
                if let Some(br) = PIPELINE_BREAKS
                    .iter()
                    .find(|br| line.starts_with(i, br))
                    .copied()
                {
                    let len = br.chars().count();
                    found.push((i, len));
                    i += len;
                    continue;
                }
                i += 1;
            }
            found
        });
        let k = breaks.partition_point(|&(at, _)| at < start);
        let lo = k.checked_sub(1).map_or(0, |j| breaks[j].0 + breaks[j].1);
        let hi = breaks.get(k).map_or(line.len(), |b| b.0);
        *self
            .slices
            .entry((lo, hi))
            .or_insert_with(|| line_runs_text(&line.slice(lo, hi)))
    }

    /// [`heredoc_could_run`] at `start`.
    fn at(&mut self, start: usize) -> bool {
        if start < self.last {
            // Not in order: walk again from the front.
            self.walk = OpenerWalker::new(self.line);
            self.runs.clear();
            self.handed.clear();
        }
        self.last = start;
        self.walk.advance(start);
        let line = self.line;
        let words = Some(self.walk.words(start)).filter(|w| !w.is_empty());
        let Some(prog) = opener_program(words.as_deref()) else {
            return true;
        };
        if is_executor(&prog) || REMOTE_SHELLS.contains(&prog.as_str()) {
            return true;
        }
        // `source /dev/stdin <<'EOF'` runs its body in the current shell (#7131).
        // A program the shell builds (`$SHELL <<'EOF'`) is read as bash (round 7).
        if let Some(words) = words.as_deref()
            && (SOURCING.contains(&prog.as_str()) || prog.contains(['$', '`']))
        {
            let it = walked(words);
            if (SOURCING.contains(&prog.as_str())
                && shellwrap::takes_its_script_from_stdin(&it.prog, &it.argv))
                || shellwrap::built_program_takes_its_script_from_stdin(&it.prog, &it.argv)
            {
                return true;
            }
        }
        if self.enclosing_run() || self.pipeline_runs_text(start) {
            return true;
        }
        match heredoc_header(line, start) {
            None => true,
            Some(h) => h.expands, // unquoted: a `$( … )` in the body RUNS
        }
    }
}

/// Whether busybox stands among the wrappers in front of `it`'s program: it runs whatever applet
/// it is handed, a shell among them, so what it opens is read as an executor's (#1325).
fn through_busybox(it: &shellwrap::Invocation) -> bool {
    (0..it.layers.len()).any(|k| {
        it.layer_program(k)
            .is_some_and(|p| base_lower(p) == "busybox")
    })
}

/// The program `words` names, lowercased and without its directory — or `None` when the source
/// does not name one at all. `_opener_program`.
///
/// `None` is the honest answer for `"$PROG" <<'EOF'` or `${RUNNER} <<'EOF'`: the program is
/// decided at runtime, and guessing either way would be a guess.
///
/// A segment busybox runs names `busybox` here, whatever applet it is handed: [`shellwrap`]
/// reads through it to the applet (#1325), and a body it opens stays one a shell may run, as it
/// was before busybox was read through.
pub fn opener_program(words: Option<&[String]>) -> Option<String> {
    let words = words?;
    if words.is_empty() {
        return None;
    }
    program_named(&walked(words))
}

/// [`shellwrap::split_env_chdir`] of `words`, split from a line on blanks alone, each read as
/// [`as_the_shell_hands_it`], with the program as it is written ([`program_as_written`], #9663).
fn walked(words: &[String]) -> shellwrap::Invocation {
    let handed = as_handed(words);
    let mut it = shellwrap::split_env_chdir(&handed);
    program_as_written(words, &handed, &mut it);
    it
}

/// [`walked`], where the walk may run out among a wrapper's options
/// ([`shellwrap::split_env_chdir_open`]). `written` holds each of `words` as it is written,
/// where a word in `words` is already read as the shell hands it on ([`as_the_shell_hands_it`]
/// reads such a word as it stands).
fn walked_open(
    words: &[String],
    written: &[String],
) -> (shellwrap::Invocation, Option<shellwrap::Open>) {
    let handed = as_handed(words);
    let (mut it, open) = shellwrap::split_env_chdir_open(&handed);
    program_as_written(written, &handed, &mut it);
    (it, open)
}

/// `words`, each as [`as_the_shell_hands_it`]: the words a heredoc's reading hands
/// [`shellwrap`] to name a program from (#9663).
fn as_handed(words: &[String]) -> Vec<String> {
    words
        .iter()
        .map(|w| as_the_shell_hands_it(w).into_owned())
        .collect()
}

/// `it`'s program as it is written in `written`, where the shell's reading changed that word.
///
/// A word is read as the shell hands it on so that an option is read as the option it is, and
/// the program after it is found. The program word itself is named as it is written: one the
/// shell would unquote to a name (`-c/fo\o`, `--en''v`) names none, and a body it opens is
/// read as one it may run, as before (#9663).
///
/// The program and its arguments ([`shellwrap::Invocation::argv`]) are the words the line ends
/// in, so the program stands that far from the end. Not where the words the walk took off the
/// front end ([`shellwrap::Invocation::taken`]): `env -S` takes the pieces it splits its string
/// into as well. The walk only takes words off the front and puts those pieces back there, so
/// where the program and its arguments are not all words the line ends in, the program is a
/// piece of such a string, which is never read bare, and is named as it is.
fn program_as_written(written: &[String], handed: &[String], it: &mut shellwrap::Invocation) {
    let ends_in = it
        .argv
        .iter()
        .rev()
        .zip(handed.iter().rev())
        .take_while(|(a, h)| a == h)
        .count();
    if ends_in < it.argv.len() {
        return;
    }
    let at = handed.len() - ends_in;
    if let (Some(written), Some(handed)) = (written.get(at), handed.get(at))
        && *handed == it.prog
        && written != handed
    {
        it.prog.clone_from(written);
    }
}

/// [`opener_program`] of words already placed.
fn program_named(it: &shellwrap::Invocation) -> Option<String> {
    let prog = if through_busybox(it) {
        "busybox".to_owned()
    } else {
        base_lower(&it.prog)
    };
    plain_name_re().is_match(&prog).then_some(prog)
}

/// Whether any word of `line` names a program that runs text it is given — `_line_runs_text`.
///
/// Read off the source, word by word, because this is reached only for a line the lexer could not
/// take apart — `git commit -m "$(cat <<'EOF'` leaves a quote open until after the body, so the
/// one shape that most needs an answer is the one that raises.
///
/// Over-matching is the safe direction and is deliberate: an argument that happens to read `bash`
/// costs one over-refusal on a line nothing could attribute anyway, while a missed executor would
/// call a body data that a shell runs. The one over-match worth removing is the heredoc's own
/// DELIMITER — `cat <<'PYTHON'` opens no interpreter — so the headers are cut out first, as
/// [`heredoc_openers`] reads them. A `<<` inside quotes is no header and is not cut: in
/// `echo "<<PYTHON"` the word `PYTHON` is read, which errs toward the over-match.
pub fn line_runs_text(line: &str) -> bool {
    // Each heredoc header, `<<` to the end of its delimiter word, becomes one blank.
    let line = Line::of(line);
    let mut blanked = String::new();
    let mut i = 0usize;
    // A `<<` that may be a shift keeps its "delimiter": that word may be an operand the shell
    // reads, and reading it errs toward the over-match.
    for m in heredoc_openers(&line)
        .into_iter()
        .filter(|m| !m.maybe_shift)
    {
        blanked.push_str(&line.slice(i, m.start));
        blanked.push(' ');
        i = m.header.end;
    }
    blanked.push_str(&line.slice(i, line.len()));
    blanked.split(parts_words).any(names_an_executor_word)
}

/// Whether [`line_runs_text`] ends a word at `c`.
fn parts_words(c: char) -> bool {
    is_python_space(c) || ";&|()<>{}\"'`".contains(c)
}

/// [`names_an_executor_word`] of the characters of one word.
fn names_an_executor(word: &[char]) -> bool {
    names_an_executor_word(&word.iter().collect::<String>())
}

/// Whether one word of [`line_runs_text`] names a program that runs text it is given.
fn names_an_executor_word(word: &str) -> bool {
    let word = word.trim_matches(|c| c == '$' || c == '\\');
    // The oracle asks `_is_executor(word) or _is_executor(basename(word).lower())`, and the
    // second is INERT: `_is_executor` basenames and lowercases its argument itself, and both
    // are idempotent. Kept as one call and written down as inert rather than transcribed as
    // two, because a reader checking the port against the Python will look for the pair.
    !word.is_empty() && is_executor(word)
}

/// The text of the pipeline containing the `<<` at `start` — `_pipeline_slice`.
///
/// The unit a shell actually uses. `cat <<'A' | bash` feeds the body to `bash`, so the body is a
/// script; `cat <<'A'; bash` and `cat <<'A' && bash` do not, so it is data. Asking the whole LINE
/// over-refused 22 good-faith commands whose shell sat after a `;`; asking the opener's word
/// alone let `cat <<'A' | bash` through.
pub fn pipeline_slice(line: &Line, start: usize) -> String {
    let n = line.len();
    let mut lo = 0usize;
    let mut hi = n;
    let mut i = 0usize;
    while i < n {
        if line.quoted(i) {
            i += 1;
            continue;
        }
        if let Some(br) = PIPELINE_BREAKS
            .iter()
            .find(|br| line.starts_with(i, br))
            .copied()
        {
            let len = br.chars().count();
            if i < start {
                lo = i + len;
                // Python advances by `len - 1` inside the `for`, then by 1 after it.
                i += len;
            } else {
                hi = i;
                return line.slice(lo, hi);
            }
            continue;
        }
        i += 1;
    }
    line.slice(lo, hi)
}

/// Indices into [`heredoc_openers`] whose body sits in a `$( … )` that holds TWO or more
/// heredocs, one of which an executor opened — `_crowded_substitutions`.
///
/// Bash's own ordering there is not what charter's attribution assumes: in
/// `x=$( cat <<'A' > n.md; bash <<'B' )` bash hands the FIRST body to `bash` and leaves `n.md`
/// empty, so the handoff in the "cat" body runs. Getting that ordering right is not work this
/// guard should carry, so the conservative answer is taken for the whole substitution. The cost is
/// an over-refusal only where a reader heredoc and a shell heredoc share one `$( … )`, which
/// nobody writes by accident.
pub fn crowded_substitutions(line: &Line) -> HashSet<usize> {
    let mut forced = HashSet::new();
    let openers = heredoc_openers(line);
    let n = line.len();
    let mut depth = 0usize;
    let mut spans: Vec<(usize, usize)> = Vec::new();
    let mut open_at = 0usize;
    let mut i = 0usize;
    while i < n {
        if !line.quoted(i) {
            if line.starts_with(i, "$(") {
                if depth == 0 {
                    open_at = i;
                }
                depth += 1;
                i += 2;
                continue;
            }
            if line.chars[i] == ')' && depth > 0 {
                depth -= 1;
                if depth == 0 {
                    spans.push((open_at, i));
                }
            }
        }
        i += 1;
    }
    debug_assert!(openers.windows(2).all(|w| w[0].start < w[1].start));
    // The spans are outermost and ascending, and so are the openers: each span's openers are the
    // next ones past the last span's, and one walk goes on from opener to opener over the whole
    // line, so neither a span nor an opener reads the line from its front again (#8861).
    let mut walk = OpenerWalker::new(line);
    let mut next = 0usize;
    for (lo, hi) in spans {
        while next < openers.len() && openers[next].start <= lo {
            next += 1;
        }
        let first = next;
        while next < openers.len() && openers[next].start < hi {
            next += 1;
        }
        let inside = first..next;
        if inside.len() < 2 {
            continue;
        }
        if inside.clone().any(|k| {
            let at = openers[k].start;
            walk.advance(at);
            let words = Some(walk.words(at)).filter(|w| !w.is_empty());
            let prog = opener_program(words.as_deref()).unwrap_or_default();
            is_executor(&prog)
        }) {
            forced.extend(inside);
        }
    }
    forced
}

/// Whether a shell RUNS the body of the `<<` at `start`, for a line whose whole-line plan
/// [`heredoc_strip_plan`] returned `None` for. **Errs toward yes.** `_heredoc_could_run`.
///
/// A7 and the leak guard share one plan, and an unknown plan has to fail the same way for both or
/// the pair contradicts itself. The leak guard's unknown is "keep every body visible", which still
/// denies; A7's used to be "drop every body", which is the opposite, and a canonical handoff
/// inside `bash <<'EOF'` then ran with no prompt in every shape that loses the plan.
///
/// Flipping that default to "everything could run" is NOT the answer either: measured, it costs
/// two over-refusals, both `git commit -m "$(cat <<'EOF'…)"`. So the fallback is per heredoc, and
/// asks the only question that decides it — does anything RUN this body? Three answers are
/// possible:
///
/// 1. a **shell or interpreter**, including one reached through `env`/`nohup` and `ssh`, where
///    the remote shell runs the body — **searches** the body;
/// 2. a program that **cannot be resolved to a name** — `${RUNNER} <<'EOF'`, `$(which bash)
///    <<'EOF'` — **searches** it too. A name charter does not have is not a name charter may
///    assume is harmless;
/// 3. **any other program that can be named** — `git`, `tee`, `mail`, `wc`, every reader — hands
///    the body on as DATA.
///
/// And whatever the opener, the body is searched when an executor stands **downstream of it in
/// the same PIPELINE**, or when a substitution around the opener hands its output to a command
/// that runs it ([`enclosing_commands`]): `bash -c "$(cat <<'EOF' … )"` runs the body as surely
/// as `bash <<'EOF'` does. An UNQUOTED body is searched whatever opened it: it expands before the
/// program sees it, so a `$( … )` in it runs.
pub fn heredoc_could_run(line: &Line, start: usize) -> bool {
    CouldRun::new(line).at(start)
}

/// Programs that run an argument as a shell command line — `su -c`, `runuser`, `script -c`,
/// and the runners [`shellwrap`] reads a string of (`watch`, which hands `sh -c` its words,
/// `flock -c` and GNU `parallel`, #9244) — and are no shell or interpreter themselves. Kept to
/// [`handed::Handed::runs`] for the reason [`SOURCING`] is: `script` names a file far more often
/// than it runs one.
const RUNS_ITS_ARGUMENTS: [&str; 6] = ["su", "runuser", "script", "watch", "flock", "parallel"];

/// `words` with the redirections in front of the program removed, target and all.
///
/// [`shellwrap::split_env`] strips a redirection that is a token of its own, as the lexer hands
/// it one. These words are split on whitespace alone, so `2>/dev/null` arrives as one word, and
/// read as a program it would name `null`.
#[cfg(test)]
fn without_leading_redirections(words: &[String]) -> Vec<String> {
    words
        .get(leading_redirections(words)..)
        .unwrap_or_default()
        .to_vec()
}

/// How many of `words` the redirections in front of the program take, target and all: these
/// words are split on whitespace alone, so `2>/dev/null` arrives as one word, and read as a
/// program it would name `null`. It may be more than there are.
fn leading_redirections(words: &[String]) -> usize {
    let mut i = 0usize;
    while let Some(taken) = words.get(i).and_then(|w| redirection_takes(w)) {
        i += taken;
    }
    i
}

/// How many words a redirection that `word` begins takes, itself among them, or `None` when
/// `word` is none.
fn redirection_takes(word: &str) -> Option<usize> {
    static ONCE: OnceLock<Regex> = OnceLock::new();
    let re = ONCE.get_or_init(|| {
        Regex::new(r"^(?:[0-9]+|&)?(?:>>|>&|<&|<>|>\||>|<)(.*)$")
            .expect("a pattern this module wrote")
    });
    // An operator alone takes the next word as its target.
    re.captures(word)
        .map(|caps| if caps[1].is_empty() { 2 } else { 1 })
}

/// The builtins that run a FILE in the current shell — `source` and `.` — so that
/// `source /dev/stdin <<< "$( … )"` runs whatever the substitution printed. Not in
/// [`EXECUTORS`], which the leak guard also reads and which is matched word by word in
/// [`line_runs_text`], where a bare `.` is far more often a directory than a command.
const SOURCING: [&str; 2] = ["source", "."];

/// `toks` as `(segment, the control operator in front of it)` pairs — `_segments_of`.
///
/// Split wherever the shell would interpret a control operator, `""` in front of the first.
/// Shared surface: stage 6 (A7) reads it too, which is why it is `pub` and why the differential
/// compares it.
pub fn segments_of(toks: &[Tok]) -> Vec<(Vec<Tok>, String)> {
    let mut segments = Vec::new();
    let mut seg: Vec<Tok> = Vec::new();
    let mut before = String::new();
    for tok in toks {
        if tok.is_control_op() {
            segments.push((std::mem::take(&mut seg), std::mem::take(&mut before)));
            before = tok.text.clone();
        } else {
            seg.push(tok.clone());
        }
    }
    segments.push((seg, before));
    segments
}

/// The heredocs on `line`, by position in [`heredoc_openers`]'s order, whose opener command is one
/// bare `charter handoff` — the ones whose body is a BRIEF. `_brief_heredocs`.
///
/// A brief is charter's stdin: the text it sends a new chat as a first message, which no shell
/// ever runs. Read as commands, every line of it reaches the leak guard, and a brief that names a
/// vault path in prose — or carries a single apostrophe — is refused as a read of it.
///
/// **Two bare words, and that command alone.** `charter handoff b && bash <<'EOF'` opens
/// `bash`'s heredoc, not a brief, and `python3 -m charter handoff` is a spelling A7 refuses
/// outright. Both fall through to "not a brief", which only ever shows the guard more text.
///
/// **In any case.** `CHARTER handoff` runs charter on a filesystem that folds case, and A7
/// reads it as the handoff it is and refuses its spelling; `charter HANDOFF` names a
/// subcommand charter does not have, so charter exits before it reads stdin. Neither body is
/// ever run, so neither is a command for the leak guard to read.
pub fn brief_heredocs(line: &Line) -> HashSet<usize> {
    let headers = heredoc_openers(line);
    if headers.is_empty() {
        return HashSet::new();
    }
    let Ok(toks) = shellseg::lex(&line.text()) else {
        return HashSet::new();
    };
    let toks = shellseg::split_punctuation(toks);
    let opens = |ts: &[Tok]| ts.iter().filter(|t| t.is_op(&["<<"])).count();
    // The bail is `heredoc_strip_plan`'s, for its reason: an index space the lexer and the
    // header reader disagree about is one no caller can act on.
    if !lexer_agrees(&toks, &headers) {
        return HashSet::new();
    }
    let mut briefs = HashSet::new();
    let mut k = 0usize;
    for (seg, _before) in segments_of(&toks) {
        let opened = opens(&seg);
        if opened > 0
            && seg.len() >= 2
            && seg[0].bare
            && seg[1].bare
            && crate::cliname::INSTALLED
                .iter()
                .any(|name| seg[0].text.eq_ignore_ascii_case(name))
            && seg[1].text.eq_ignore_ascii_case("handoff")
        {
            briefs.extend(k..k + opened);
        }
        k += opened;
    }
    briefs
}

/// Whether `argv` is a `git commit` that takes its message from stdin and opens no editor on it —
/// so a heredoc it opens is a MESSAGE, which git stores and never runs. `_commit_message_on_stdin`.
///
/// Without this, `git commit -F - <<'MSG'` had its body read as commands, because `git` is not a
/// reader: a message holding one apostrophe beside a vault path stopped the call lexing and the
/// raw scan refused it. The same body fed to `cat` passed.
///
/// **Narrow, and every miss keeps the body visible.** The spellings read are `-F -`, `-F-`,
/// `--file=-` and `--file -` after a literal `commit`, with git's globals before it skipped. Not
/// read: another subcommand that takes `-F -`, an alias, a short cluster (`-aF -`), an
/// abbreviation, a redirection between `git` and `commit`.
///
/// **An editor is the one way git runs a message**, so any spelling of `--edit` refuses the
/// answer: git writes the message to `COMMIT_EDITMSG` and hands that file to the editor, and with
/// `core.editor=sh` the message runs. **Redirections come out first, targets with them**, because
/// a target is not an option: `git commit > -F- <<'MSG'` writes to a file named `-F-`.
pub fn commit_message_on_stdin(argv: &[String]) -> bool {
    if argv.is_empty() || base_lower(&argv[0]) != "git" {
        return false;
    }
    let words = without_redirections(argv);
    let (_globals, rest) = shellwrap::git_globals(&words);
    if rest.first().map(String::as_str) != Some("commit") {
        return false;
    }
    let opts = &rest[1..];
    let mut stdin = false;
    for (k, w) in opts.iter().enumerate() {
        if w == "--" {
            break; // pathspecs from here: `-F -` is two paths
        }
        if w == "-F-"
            || w == "--file=-"
            || ((w == "-F" || w == "--file") && opts.get(k + 1).map(String::as_str) == Some("-"))
        {
            stdin = true;
        } else if
        // Any spelling of `--edit`, including the abbreviations git accepts (`--e`, `--edi`)…
        (w.chars().count() >= 3 && "--edit".starts_with(w.as_str()))
            // …and a short cluster holding `e` (`-ae`). One arm because they answer the same
            // way and clippy refuses two blocks that do; two conditions because they are two
            // separate spellings and the oracle keeps them apart. A cluster whose `e` is a
            // VALUE (`-mfixe`) is refused along with them, which is a missed allow.
            || (w.starts_with('-') && !w.starts_with("--") && w.contains('e'))
        {
            return false;
        }
    }
    stdin
}

/// Whether `argv` is a `gh pr|issue create|comment` that takes its body from stdin, so a heredoc
/// it opens is a BODY, which gh posts and never runs. `_gh_body_on_stdin`.
///
/// The same fact as [`commit_message_on_stdin`], for the other message an agent writes in the same
/// call. `gh pr create --body-file - <<'EOF' | tail -1` kept its body visible because `gh` is not
/// a reader; one apostrophe in the prose stopped the call lexing, every word of the body became an
/// operand of `tail -1`, and the call was refused as a vault read.
///
/// An alias cannot shadow `pr` or `issue` — measured on gh 2.83.2, `gh alias set pr …` fails with
/// "already a gh command". Measured there too: gh opens no editor when the body is on stdin, but
/// `-e`, `--editor[=…]` and a short cluster holding `e` refuse the answer anyway, which costs a
/// missed allow.
pub fn gh_body_on_stdin(argv: &[String]) -> bool {
    if argv.is_empty() || base_lower(&argv[0]) != "gh" {
        return false;
    }
    let words = without_redirections(&argv[1..]);
    if words.len() < 2
        || !GH_BODY_COMMANDS
            .iter()
            .any(|(a, b)| words[0] == *a && words[1] == *b)
    {
        return false;
    }
    let opts = &words[2..];
    let mut stdin = false;
    for (k, w) in opts.iter().enumerate() {
        if w == "--" {
            break; // positionals from here: `-F -` is two args
        }
        if w == "-F-"
            || w == "--body-file=-"
            || ((w == "-F" || w == "--body-file")
                && opts.get(k + 1).map(String::as_str) == Some("-"))
        {
            stdin = true;
        } else if
        // `--editor`, with or without a value…
        (w == "--editor" || w.starts_with("--editor="))
            // …and a short cluster holding `e`. One arm for the reason git's is; gh opens no
            // editor when the body is on stdin anyway, so all of this costs a missed allow.
            || (w.starts_with('-') && !w.starts_with("--") && w.contains('e'))
        {
            return false;
        }
    }
    stdin
}

/// The purlis commands whose stdin is prose purlis keeps or sends and never runs: a report's
/// words (`report bug --stdin`) and a dispatch's brief, note or report.
const OWN_PROSE_COMMANDS: [&str; 2] = ["report", "dispatch"];

/// Whether `argv` is a purlis command in [`OWN_PROSE_COMMANDS`], so a heredoc it opens is PROSE,
/// which purlis stores or sends and never runs (#8382).
///
/// Without this, `purlis report bug --stdin <<'EOF'` had its body read as commands, because
/// purlis is not a reader: a report naming a vault path beside one apostrophe stopped the body
/// lexing, and the raw scan refused it as a read. The same body fed to `cat` passed.
///
/// **Narrow, and every miss keeps the body visible.** The subcommand is the first word after
/// the program, redirections taken out first. A purlis command that runs what it is handed
/// (`secret exec … -- bash`, `bridge`) is not in the list, and the clauses beside this one
/// still hold: an unquoted heredoc expands, and an executor in the pipeline runs the body.
fn own_prose_on_stdin(argv: &[String]) -> bool {
    if argv.is_empty() || !crate::cliname::is_installed(&base_lower(&argv[0])) {
        return false;
    }
    without_redirections(&argv[1..])
        .first()
        .is_some_and(|sub| OWN_PROSE_COMMANDS.contains(&sub.as_str()))
}

/// `argv` with every redirection token AND the token after it removed.
///
/// A target is not an option: `git commit > -F- <<'MSG'` writes to a file named `-F-`, reads no
/// message from stdin, and opens the editor with the heredoc as ITS stdin.
fn without_redirections(argv: &[String]) -> Vec<String> {
    let mut words = Vec::new();
    let mut skip = false;
    for w in argv {
        if skip {
            skip = false;
        } else if shellwrap::is_redirect_token(w) {
            skip = true;
        } else {
            words.push(w.clone());
        }
    }
    words
}

/// One heredoc's entry in [`heredoc_strip_plan`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanEntry {
    /// The heredoc's header, as [`heredoc_openers`] read it: where its body ends and whether it
    /// expands.
    pub header: Header,
    /// The verdict: this body is stdin DATA and may be dropped.
    pub drop: bool,
    /// Whether a program in this body's pipeline runs text — what A7 asks before it reads a body
    /// as commands.
    pub executor: bool,
    /// Whether a program in this body's pipeline runs shell text ([`Pipeline::shell`]).
    pub shell: bool,
}

/// Whether the lexer's bare `<<` tokens (`toks`, the line split by [`shellseg::split_punctuation`])
/// stand exactly where `openers` are — the same
/// heredocs, not merely as many of them.
fn lexer_agrees(toks: &[Tok], openers: &[Opener]) -> bool {
    let at: Vec<isize> = toks
        .iter()
        .filter(|t| t.is_op(&["<<"]))
        .map(|t| t.start)
        .collect();
    at.len() == openers.len() && at.iter().zip(openers).all(|(&a, m)| a == m.start as isize)
}

/// The heredocs opened on `line`, in the order their bodies follow — or `None` when nothing on
/// the line may be stripped. `_heredoc_strip_plan`.
///
/// A body is stdin DATA (drop) only when a **quoted** heredoc feeds a **reader** whose **pipeline
/// runs no executor**. Each clause earns its place:
///
/// - *quoted* — an unquoted `<<EOF` is expanded before the reader sees it, so a `$( … )` in the
///   body RUNS. A delimiter with any quoting in it (`<<'EOF'`, `<<"EOF"`, `<<\EOF`, `<<EO'F'`)
///   is inert, which is [`Header::expands`].
/// - *reader* — the program that OPENS the `<<` (its segment's, via [`shellwrap::split_env`]), so
///   `env cat <<'X'` is a reader behind a wrapper. A `git commit` taking its message from stdin
///   counts as one, and so does a `gh pr|issue create|comment` taking its body from stdin.
/// - *no executor in the pipeline* — the defect this replaces: the old pre-pass asked only
///   whether the LINE began with a reader, so `cat x && bash <<'EOF'`, `… | bash`, `… || bash`,
///   `… & bash` and `cat x; bash <<'EOF'` each dropped a body a shell ran.
///
/// The lexer's `<<` tokens must stand exactly where [`heredoc_openers`] found openers, or the
/// answer is `None`: a `<<` in a comment or in `$(( … ))`, which the header reader counts and the
/// lexer does not, makes a line this pre-pass cannot take apart, so it strips nothing and the
/// bodies stay visible. Positions and not only a count, because with a count alone one opener
/// only the lexer saw and one only the header reader saw paired each body with the wrong
/// program.
///
/// A **brief** is data by the other route ([`brief_heredocs`]): charter reads that body as stdin
/// rather than running it.
pub fn heredoc_strip_plan(line: &Line) -> Option<Vec<PlanEntry>> {
    let headers = heredoc_openers(line);
    if headers.is_empty() {
        return Some(Vec::new());
    }
    let pipelines = line_pipelines(line)?;
    let counted: usize = pipelines
        .iter()
        .flat_map(|p| p.hcounts.iter())
        .copied()
        .sum();
    let toks = shellseg::split_punctuation(shellseg::lex(&line.text()).ok()?);
    if counted != headers.len() || !lexer_agrees(&toks, &headers) {
        return None;
    }
    let briefs = brief_heredocs(line);
    let mut plan = Vec::new();
    let mut k = 0usize;
    for p in &pipelines {
        for (argv, hc) in p.argvs.iter().zip(p.hcounts.iter()) {
            let prog = argv.first().cloned().unwrap_or_default();
            // A commit message on stdin is a reader's body by another name: git stores it and
            // runs none of it, so it earns the same two clauses and nothing more. A gh PR or
            // issue body on stdin is the same, posted and never run.
            let reader = READERS.contains(&base_lower(&prog).as_str())
                || commit_message_on_stdin(argv)
                || gh_body_on_stdin(argv)
                || own_prose_on_stdin(argv);
            for _ in 0..*hc {
                // In range because the count guard above proved it: the innermost loop runs
                // `sum(hcounts)` times in total, and that sum is `headers.len()`. Spelled as a
                // named expectation rather than an index, so a future edit that breaks the
                // invariant says which invariant it broke.
                let m = headers
                    .get(k)
                    .expect("the count guard above makes k < headers.len()");
                // A brief is data for the same reason a reader's body is, and by a different
                // route: nobody runs it, because it is charter's stdin.
                let data = (reader && !m.header.expands && !p.executor) || briefs.contains(&k);
                plan.push(PlanEntry {
                    header: m.header.clone(),
                    drop: data,
                    executor: p.executor,
                    shell: p.shell,
                });
                k += 1;
            }
        }
    }
    Some(plan)
}

/// A bare trailing backslash — `_ends_in_line_continuation`.
///
/// bash splices this line with the next BEFORE tokenizing, so `cat <<'EOF' \` then `| bash` is the
/// one command `cat <<'EOF' | bash`, and the heredoc body follows the spliced whole. An even run
/// of trailing backslashes is a literal `\`, not a continuation.
///
/// This is the RAW parity test. A caller reading a COMMAND line must also ask [`comment_index`],
/// because bash does not splice a comment; a caller reading a heredoc BODY line must not, because
/// a `#` in a body is ordinary text.
pub fn ends_in_line_continuation(line: &str) -> bool {
    let run = line.chars().rev().take_while(|&c| c == '\\').count();
    line.ends_with('\\') && !run.is_multiple_of(2)
}

/// `script` as a shell that reads it joins its lines: each backslash-newline it reads as one
/// taken out, and a backslash that ends the script dropped, as the newline after it ends
/// nothing. A backslash in a comment or inside `'…'` is text, and the newline after it ends the
/// line as written.
pub fn as_a_shell_joins(script: &str) -> String {
    let chars: Vec<char> = script.chars().collect();
    let hashes = Hashes::of(&chars);
    let mut out = String::with_capacity(script.len());
    let mut open: Option<char> = None;
    // Where the comment the walk is in ends.
    let mut comment_to = 0;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if i < comment_to {
            // A comment's text, as written.
        } else if open == Some('\'') {
            if c == '\'' {
                open = None;
            }
        } else if c == '\\' {
            match chars.get(i + 1) {
                Some('\n') => {
                    i += 2;
                    continue;
                }
                None => break,
                Some(&next) => {
                    out.push(c);
                    out.push(next);
                    i += 2;
                    continue;
                }
            }
        } else if open == Some('"') {
            if c == '"' {
                open = None;
            }
        } else if c == '\'' || c == '"' {
            open = Some(c);
        } else if c == '#' && hashes.begins_a_comment(&chars, i) {
            comment_to = hashes.comment_end(&chars, i);
        }
        out.push(c);
        i += 1;
    }
    out
}

/// Whether `line`, a line of command text read from outside any quote, goes on onto the next:
/// it ends in a backslash the shell reads as one ([`ends_in_line_continuation`]), not inside a
/// comment.
fn continues_onto_the_next(line: &str) -> bool {
    ends_in_line_continuation(line) && !as_a_shell_joins(&format!("{line}\nx")).ends_with("\nx")
}

/// The offset of the `#` that begins an unquoted comment on `line`, or `-1` — `_comment_index`.
///
/// Read off the quote map so a `#` inside quotes (`grep '#'`) or in a substitution is not one, and
/// required at a WORD START so `a#b` is not. One in a backtick's body ends at the backtick that
/// closes it, and is not one of these (#10224). A comment runs to the end of the line, so a
/// trailing backslash after this index is inside the comment and splices nothing: the fact
/// [`heredoc_layout`] needs to stop folding a comment line into the next.
pub fn comment_index(line: &Line) -> isize {
    let hashes = Hashes::of(&line.chars);
    for (i, &c) in line.chars.iter().enumerate() {
        if c == '#'
            && !line.quoted(i)
            && (i == 0 || !line.quoted(i - 1))
            && hashes.begins_a_comment(&line.chars, i)
            && line.chars.get(hashes.comment_end(&line.chars, i)) != Some(&'`')
        {
            return i as isize;
        }
    }
    -1
}

/// A trailing bare `|` or `|&` — `_pipeline_continues`.
///
/// It pipes this command's output into the next command LINE, which, unlike a backslash splice,
/// sits AFTER the heredoc bodies this line opened. Measured on bash, zsh and dash: `cat <<'EOF' |`
/// then a body then `EOF` then `bash` feeds that body to `bash`, which runs it. A per-physical-line
/// plan cannot see that `bash`, so the pipeline is reassembled before attribution.
///
/// `&&`, `||`, `&`, `;` are NOT this: measured, the heredoc stays with its own segment's program
/// and is not piped downstream, so a per-line plan already attributes them.
pub fn pipeline_continues(line: &str) -> bool {
    let Ok(toks) = shellseg::lex(line) else {
        return false;
    };
    let toks = shellseg::split_punctuation(toks);
    toks.last()
        .is_some_and(|t| t.bare && (t.text == "|" || t.text == "|&"))
}

/// Whether the unquoted `(` at `i` opens a process substitution: `<(…)` or `>(…)`, or zsh's
/// `=(…)` where [`shellseg::equals_ends_a_name`] says zsh runs it. A backslash-newline
/// between the two is not looked through here, which only leaves a body where it was.
fn opens_process_substitution(chars: &[char], i: usize) -> bool {
    match i.checked_sub(1).map(|k| chars[k]) {
        Some('<' | '>') => true,
        Some('=') => !shellseg::equals_ends_a_name(chars, i - 1),
        _ => false,
    }
}

/// Where a heredoc opener stands among the substitutions around it ([`SubstitutionContext`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Enclosed {
    /// In no `$( … )`, backtick or process substitution.
    No,
    /// In one that closes later on the header's own line.
    ClosedOnItsLine,
    /// In one still open when the header's line ends: the characters that end the kinds of
    /// substitution it is in, `)` for `$( … )` and the process substitutions and a backtick for a
    /// backtick's; and whether it is one `"$( … )"` alone, nothing else open around it but the
    /// double quotes ([`Enclosed::quoted_alone`]).
    SpansLines(&'static [char], bool),
}

impl Enclosed {
    /// Whether a body in this substitution is text to every shell although it holds a `)`.
    ///
    /// GNU bash 3.2.57 ends a `$( … )` at a `)` in the body, but where that substitution is a
    /// `"$( … )"` with nothing else open around it, what follows the `)` is still inside the
    /// double quotes, and stays text up to the quote that ends them. So a body with no `"`, no
    /// backtick and no `$(` — nothing that would end the quotes or run a command inside them —
    /// is text to GNU bash 3.2.57 as it is to GNU bash 5 and zsh 5.9: a commit or pull request
    /// message in `"$(cat <<'EOF' … EOF\n)"` that says `1) Build first` (#1286). Measured with
    /// a `touch` marker on the line after such a `)` against /bin/bash 3.2.57 and zsh 5.9: never
    /// run; and run by GNU bash 3.2.57 the moment the body holds a `"`, a backtick or a `$(`
    /// after the `)`, or the substitution is not in double quotes.
    fn quoted_alone(body: &[&str]) -> bool {
        !body
            .iter()
            .any(|l| l.contains(['"', '`']) || l.contains("$("))
    }

    /// The answer that reads more of the two: a body either reading runs is run.
    fn either(self, other: Self) -> Self {
        use Enclosed::*;
        match (self, other) {
            (ClosedOnItsLine, _) | (_, ClosedOnItsLine) => ClosedOnItsLine,
            (No, x) | (x, No) => x,
            (SpansLines(a, qa), SpansLines(b, qb)) if a == b => SpansLines(a, qa && qb),
            (SpansLines(..), SpansLines(..)) => SpansLines(&[')', '`'], false),
        }
    }
}

/// The `$( … )`, backtick and process substitutions (`<( … )`, `>( … )`, zsh's `=( … )`) open
/// at each point of the command text, carried from one command line to the next.
///
/// A heredoc opened inside one of those is read differently by the shells:
///
/// - **closed on the header's line.** The body cannot be inside the substitution. Measured with
///   `x=$( cat <<'EOF' )`, a line, then `EOF`: GNU bash 5.2.15 and 5.3 read the line as the
///   heredoc's body, while GNU bash 3.2.57 and zsh 5.9 run it as a command; with backticks all
///   four run it, and with `<( … )` and `>( … )` GNU bash 3.2.57 and zsh 5.9 run it too (zsh
///   alone for `=( … )`). The same holds when the substitution opened on an earlier line.
/// - **still open when the header's line ends.** GNU bash 5.2, 5.3 and zsh 5.9 read the body
///   inside the substitution. GNU bash 3.2.57 ends a `$( … )` or process substitution at a `)`
///   in the body and runs the lines after it, and every one of those shells ends a backtick
///   substitution at a backtick in the body. Without that character in the body the four read
///   the same lines as the body: a backtick in the body of a heredoc in a `$( … )` is text to
///   all of them (fuzzed against bash 3.2.57 and zsh 5.9, and each pinned case checked against
///   all four with a `touch` marker).
///
/// A subshell `( … )` or group `{ …; }` is neither: every one of those shells reads the body
/// after the line. [`heredoc_layout`] reads either kind of body both ways.
///
/// A `#` comment is read both ways too ([`SubstitutionContext::comments`]): GNU bash 3.2.57
/// skips a `)` in a comment inside an unquoted `$( … )` but closes a `"$( … )"` at one, and a
/// backtick in a comment ends a backtick substitution in every one of those shells.
///
/// Its own small walk, because a backtick's pairing is what matters here and the quote map
/// marks the two backticks of a pair differently inside `"…"`. It steps only command text:
/// body lines are not read, as no shell reads them for its brackets but GNU bash 3.2.57.
#[derive(Clone, Debug, Default)]
struct SubstitutionContext {
    /// Whether a `#` that begins a word begins a comment, whose brackets open and close
    /// nothing. The layout keeps one context each way.
    comments: bool,
    /// Whether a `'…'` still open at the end of a line is held open into the next
    /// ([`Frame::SingleQuoted`]), as a reading of the lines after a heredoc's body holds it.
    carry_quotes: bool,
    /// Each open frame, innermost last, with the id a substitution frame is known by.
    stack: Vec<(Frame, usize)>,
    next_id: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Frame {
    Sub,
    Tick,
    Paren,
    DoubleQuoted,
    /// A `'…'` still open where its line ends, closed on a later line.
    SingleQuoted,
}

impl SubstitutionContext {
    /// Read `line`, which begins inside whatever this context holds open and leaves it holding
    /// what is open at its end, and answer where each offset in `at` (ascending) stands. One
    /// pass over the line, whatever the number of offsets.
    fn read(&mut self, line: &Line, at: &[usize]) -> Vec<Enclosed> {
        self.read_closing(line, at).0
    }

    /// [`Self::read`], and where on the line each frame it closed closes, by its id: a
    /// substitution, a bracket, or a quote opened on an earlier line.
    fn read_closing(
        &mut self,
        line: &Line,
        at: &[usize],
    ) -> (Vec<Enclosed>, HashMap<usize, usize>) {
        let chars = &line.chars;
        let hashes = Hashes::of(chars);
        let n = chars.len();
        // The substitutions open at each asked offset, and where each one closed. An offset the
        // walk steps over takes what is open at the next character it reads.
        let mut open_at: Vec<Vec<(Frame, usize)>> = Vec::with_capacity(at.len());
        // Whether, at each asked offset, the only substitution open is one `$(` directly inside
        // double quotes.
        let mut quoted_alone: Vec<bool> = Vec::with_capacity(at.len());
        let mut closed_at: HashMap<usize, usize> = HashMap::new();
        let note = |i: usize,
                    stack: &[(Frame, usize)],
                    open_at: &mut Vec<Vec<(Frame, usize)>>,
                    quoted_alone: &mut Vec<bool>| {
            while open_at.len() < at.len() && at[open_at.len()] <= i {
                let subs: Vec<(Frame, usize)> = stack
                    .iter()
                    .filter(|(f, _)| matches!(f, Frame::Sub | Frame::Tick))
                    .copied()
                    .collect();
                let alone = subs.len() == 1
                    && stack.len() >= 2
                    && stack[stack.len() - 1].0 == Frame::Sub
                    && stack[stack.len() - 2].0 == Frame::DoubleQuoted;
                open_at.push(subs);
                quoted_alone.push(alone);
            }
        };
        let mut i = 0usize;
        while i < n {
            note(i, &self.stack, &mut open_at, &mut quoted_alone);
            if let Some(&(Frame::SingleQuoted, id)) = self.stack.last() {
                // Literal to the next `'`, which may be on a later line still.
                match (i..n).find(|&k| chars[k] == '\'') {
                    Some(k) => {
                        self.stack.pop();
                        closed_at.insert(id, k);
                        i = k + 1;
                    }
                    None => i = n,
                }
                continue;
            }
            let c = chars[i];
            let in_dq = self
                .stack
                .last()
                .is_some_and(|(f, _)| *f == Frame::DoubleQuoted);
            if c == '\\' {
                i += 2;
                continue;
            }
            if line.starts_with(i, "$(") {
                self.push(Frame::Sub);
                i += 2;
                continue;
            }
            if !in_dq && line.starts_with(i, "$'") {
                // ANSI-C: ends at the first `'` no backslash escapes. This `$` is unescaped, since
                // an escaped one was stepped over with its backslash above.
                let mut k = i + 2;
                while k < n && chars[k] != '\'' {
                    k += if chars[k] == '\\' { 2 } else { 1 };
                }
                i = k + 1;
                continue;
            }
            if c == '`' {
                if self.stack.last().is_some_and(|(f, _)| *f == Frame::Tick) {
                    let (_, id) = self.stack.pop().expect("just checked");
                    closed_at.insert(id, i);
                } else {
                    self.push(Frame::Tick);
                }
            } else if in_dq {
                if c == '"'
                    && let Some((_, id)) = self.stack.pop()
                {
                    closed_at.insert(id, i);
                }
            } else if c == '\'' {
                // Literal to the next `'`, held open past the line's end where it has none.
                let mut k = i + 1;
                while k < n && chars[k] != '\'' {
                    k += 1;
                }
                if k >= n && self.carry_quotes {
                    self.push(Frame::SingleQuoted);
                }
                i = k;
            } else if self.comments && c == '#' && hashes.begins_a_comment(chars, i) {
                // A comment, to the last character of it.
                i = hashes.comment_end(chars, i) - 1;
            } else if c == '"' {
                self.push(Frame::DoubleQuoted);
            } else if c == '(' && opens_process_substitution(chars, i) {
                self.push(Frame::Sub);
            } else if c == '(' {
                self.push(Frame::Paren);
            } else if c == ')' {
                match self.stack.pop() {
                    Some((Frame::Sub | Frame::Paren, id)) => {
                        closed_at.insert(id, i);
                    }
                    None => {}
                    Some(other) => self.stack.push(other), // a `)` inside a backtick is a word
                }
            }
            i += 1;
        }
        note(usize::MAX, &self.stack, &mut open_at, &mut quoted_alone);
        // The first newline at or after each offset, found in one pass from the right, so asking
        // whether a close is on an offset's own line costs a comparison, not a scan of the line
        // from every opener to the close (#8861).
        let mut newline_from = vec![n; n + 1];
        for k in (0..n).rev() {
            newline_from[k] = if chars[k] == '\n' {
                k
            } else {
                newline_from[k + 1]
            };
        }
        let enclosed = at
            .iter()
            .zip(open_at)
            .zip(quoted_alone)
            .map(|((&a, around), alone)| {
                // Closed on the header's own line: a newline kept in the folded line for an
                // open quote puts the close on a later line, where the body is inside it.
                let closes_here = around.iter().any(|(_, id)| {
                    closed_at
                        .get(id)
                        .is_some_and(|&hi| newline_from[a.min(n)] >= hi)
                });
                let inside = |frame: Frame| around.iter().any(|&(f, _)| f == frame);
                match (closes_here, inside(Frame::Sub), inside(Frame::Tick)) {
                    (true, _, _) => Enclosed::ClosedOnItsLine,
                    (false, false, false) => Enclosed::No,
                    (false, true, false) => Enclosed::SpansLines(&[')'], alone),
                    (false, false, true) => Enclosed::SpansLines(&['`'], false),
                    (false, true, true) => Enclosed::SpansLines(&[')', '`'], false),
                }
            })
            .collect();
        (enclosed, closed_at)
    }

    /// Read `body`, a later heredoc's lines, as GNU bash 3.2.57 reads a body inside a
    /// substitution, for its brackets, and answer whether that leaves open what was open
    /// before it, the same frames with the same ids. Then this context stands where one that
    /// stepped past the body stands, ids to come included; otherwise the readings have parted.
    ///
    /// A frame pushed in the body takes an id no frame open before it has, so a stack of the
    /// same depth with the same innermost frame is the same stack.
    fn reads_past(&mut self, body: &[&str]) -> bool {
        let (depth, innermost, next_id) =
            (self.stack.len(), self.stack.last().copied(), self.next_id);
        let carry_quotes = std::mem::replace(&mut self.carry_quotes, false);
        for line in body {
            self.read(&Line::of(line), &[]);
        }
        self.carry_quotes = carry_quotes;
        let past = self.stack.len() == depth && self.stack.last().copied() == innermost;
        if past {
            self.next_id = next_id;
        }
        past
    }

    /// A context that reads a comment as a comment (`true`) or as text.
    fn new(comments: bool) -> Self {
        Self {
            comments,
            ..Self::default()
        }
    }

    fn push(&mut self, frame: Frame) {
        self.stack.push((frame, self.next_id));
        self.next_id += 1;
    }
}

/// Whether the pipeline a substitution goes on into after it closes runs what the heredoc
/// opened inside it holds (#799): `echo "$(cat <<'EOF'`, the body, then `)" | bash`. The
/// command the substitution stands in prints the body, and a shell or an interpreter downstream
/// of it runs it, though it stands on a later line than the header.
///
/// `header` is the header's line, folded; `start` and `nth` are where the opener stands on it
/// and which of its openers it is; `after` is every line after the bodies the header opened;
/// `contexts` are the substitutions open at the end of the header's line, read both ways a
/// comment may be read. Each line where one of those closes is read, whatever that line opens
/// after the close, up to the line where the last of them closes (#8941): the lines from the
/// first close to it, and the lines its pipeline continues onto, are joined to the header as the
/// shell joins them, and the opener's pipeline, and the pipeline at each close, are then read as
/// they are for a header whose substitution closes on its own line ([`heredoc_strip_plan`],
/// [`pipeline_slice`]).
///
/// `bodies` says which of the command's lines are heredoc bodies or their terminators, which
/// the reading steps past as the layout does, so a reading from one point is the same whichever
/// header began it, and `readings` keeps it for the next (#8970). Where GNU bash 3.2.57, reading
/// a later body for its brackets, parts from the other shells, the lines from there are read as
/// it reads them, spending [`Readings::budget`].
///
/// Each context is read twice: with a quote a line leaves open ended at that line's end, and
/// held open into the next, and the close's line is read again from where what the lines
/// between opened has closed ([`closed_between`]).
fn runs_after_its_close(
    header: &str,
    start: usize,
    nth: usize,
    (base, after): (usize, &[&str]),
    bodies: &[bool],
    contexts: &[SubstitutionContext],
    readings: &mut Readings,
) -> bool {
    // No line follows the bodies: nothing closes the substitution after the header's line, so no
    // pipeline goes on from a close and nothing is read or kept. Answered here, before a copy of
    // the substitutions open at the header's end is made for each opener, which for a line of
    // unclosed openers is the square of its length (#8861).
    if after.is_empty() {
        return false;
    }
    let Readings { memos, budget } = readings;
    // The close leaves a quote or a bracket of the header's open in this line alone, so
    // whether its pipeline goes on is read off its end as written.
    let goes_on = |text: &str| {
        let text = text.trim_end();
        pipeline_continues(text)
            || text.ends_with("|&")
            || (text.ends_with('|') && !text.ends_with("||"))
    };
    // Whether the pipeline that a close on `after[k]`, at each of `closes`, goes on into runs
    // the body. The line is read from `cut` on, an empty word in place of what came before:
    // what the lines between the body and the close left open (a quote, a bracket) has closed
    // there, and joined to the header as written it would open again.
    let runs = |k: usize, closes: &[usize], cut: usize| {
        let mut tail = if cut == 0 {
            after[k].to_string()
        } else {
            format!("''{}", after[k].chars().skip(cut).collect::<String>())
        };
        let closes: Vec<usize> = closes
            .iter()
            .map(|&at| if cut == 0 { at } else { at + 2 - cut })
            .collect();
        let mut j = k;
        while j + 1 < after.len()
            && (goes_on(&tail)
                || (ends_in_line_continuation(&tail) && comment_index(&Line::of(&tail)) < 0))
        {
            j += 1;
            if ends_in_line_continuation(&tail) {
                tail.pop();
            } else {
                tail.push(' ');
            }
            tail.push_str(after[j]);
        }
        // Command lines between the body and the close print into the same substitution, and
        // change nothing about where its output goes, so they are left out.
        let offset = header.chars().count() + 1;
        let line = Line::of(&format!("{header} {tail}"));
        // Only what the joined line adds is asked: the opener itself, what it stands in and
        // whether its body expands are the header's alone, and read there already.
        heredoc_strip_plan(&line).is_some_and(|plan| plan.get(nth).is_some_and(|e| e.executor))
            || line_runs_text(&pipeline_slice(&line, start))
            || closes
                .iter()
                .any(|&at| line_runs_text(&pipeline_slice(&line, offset + at)))
    };
    // Where the readings part, the lines from `k` on are read as GNU bash 3.2.57 reads them,
    // bodies and all, line by line from `ctx`, each close of the header's substitutions read
    // where it falls, until the last of them closes: the reading every line had before #8970.
    // It is kept by no one, so each such reading spends the layout's `budget`, and one that
    // would spend past it is refused as a command too big to check.
    let parted = |mut ctx: SubstitutionContext,
                  open: &[usize],
                  header_frames: &HashSet<usize>,
                  mut k: usize,
                  budget: &mut usize| {
        while k < after.len() {
            let Some(left) = budget.checked_sub(after[k].len() + 1) else {
                shellseg::met_a_string_too_deep();
                return true;
            };
            *budget = left;
            let fresh = ctx.next_id;
            let (_, closed) = ctx.read_closing(&Line::of(after[k]), &[]);
            let here: Vec<usize> = open
                .iter()
                .filter_map(|id| closed.get(id).copied())
                .collect();
            if !here.is_empty() {
                let cut = closed_between(&closed, header_frames, fresh);
                if runs(k, &here, 0) || (cut > 0 && runs(k, &here, cut)) {
                    return true;
                }
                if open
                    .iter()
                    .all(|id| !ctx.stack.iter().any(|&(_, held)| held == *id))
                {
                    return false;
                }
            }
            k += 1;
        }
        false
    };
    // Each context is read two ways, the second adding to the first: a quote left open at the
    // end of a line ended there, and held open into the next (as a line between the body and
    // the close may hold one), each way with its own memo.
    let mut ways = contexts.iter().flat_map(|ctx| {
        [false, true].map(|carry_quotes| SubstitutionContext {
            carry_quotes,
            ..ctx.clone()
        })
    });
    ways.any(|mut ctx| {
        let memo = &mut memos[usize::from(ctx.carry_quotes)];
        // The substitutions open at the end of the header's line, by the id each is known by: a
        // line that closes one and opens another leaves as many open, but not the same ones.
        let open: Vec<usize> = ctx
            .stack
            .iter()
            .filter(|(f, _)| matches!(f, Frame::Sub | Frame::Tick))
            .map(|&(_, id)| id)
            .collect();
        if open.is_empty() {
            return false;
        }
        // Every frame open at the end of the header's line: one opened after it is the lines
        // between's own.
        let header_frames: HashSet<usize> = ctx.stack.iter().map(|&(_, id)| id).collect();
        // How many of them are still open: they close innermost first, so the open ones are the
        // first this many.
        let mut still_open = open.len();
        // The points this reading stood at whose answer is not yet known, each waiting on the
        // innermost of the header's substitutions still open there.
        let mut waiting: Vec<CloseKey> = Vec::new();
        let settle = |waiting: &mut Vec<CloseKey>, memo: &mut CloseMemo, next: &NextClose| {
            for key in waiting.drain(..) {
                memo.insert(key, next.clone());
            }
        };
        let mut k = 0usize;
        while k < after.len() {
            if bodies[base + k] {
                // Later heredocs' bodies, which the layout steps past and so does this reading:
                // every shell but GNU bash 3.2.57 reads them as text. It reads them for their
                // brackets, as reading them as command text does. Where that leaves open what
                // was open, the two readings go on alike; where it does not, they part, and
                // each is read: bash 3.2's from here, and the other shells' past the body.
                let end = (k..after.len())
                    .find(|&j| !bodies[base + j])
                    .unwrap_or(after.len());
                let before = ctx.clone();
                if !ctx.reads_past(&after[k..end]) {
                    let next = NextClose::Parts {
                        line: base + k,
                        at: before.clone(),
                    };
                    settle(&mut waiting, memo, &next);
                    if parted(before.clone(), &open, &header_frames, k, budget) {
                        return true;
                    }
                    ctx = before;
                }
                k = end;
                continue;
            }
            let target = open[still_open - 1];
            let key: CloseKey = (base + k, ctx.comments, ctx.stack.clone(), target);
            let (closed, fresh) = match memo.get(&key) {
                // Read before, from this same point: nothing of the header's closes before that
                // line.
                Some(NextClose::Closes {
                    line,
                    closed,
                    fresh,
                    after,
                }) => {
                    k = line - base;
                    let next_id = ctx.next_id.max(after.next_id);
                    ctx = after.clone();
                    ctx.next_id = next_id;
                    (closed.clone(), *fresh)
                }
                Some(next @ NextClose::Never) => {
                    let next = next.clone();
                    settle(&mut waiting, memo, &next);
                    return false;
                }
                Some(next @ NextClose::Parts { line, at }) => {
                    let (from, at) = (line - base, at.clone());
                    let next = next.clone();
                    settle(&mut waiting, memo, &next);
                    if parted(at.clone(), &open, &header_frames, from, budget) {
                        return true;
                    }
                    // The other shells step past that body, and the reading goes on from there.
                    let next_id = ctx.next_id.max(at.next_id);
                    ctx = at;
                    ctx.next_id = next_id;
                    k = (from..after.len())
                        .find(|&j| !bodies[base + j])
                        .unwrap_or(after.len());
                    continue;
                }
                None => {
                    waiting.push(key);
                    let fresh = ctx.next_id;
                    (ctx.read_closing(&Line::of(after[k]), &[]).1, fresh)
                }
            };
            if closed.contains_key(&target) {
                let next = NextClose::Closes {
                    line: base + k,
                    closed: closed.clone(),
                    fresh,
                    after: ctx.clone(),
                };
                settle(&mut waiting, memo, &next);
            }
            // Each close of the header's substitutions is read, up to the outermost: what an
            // inner one goes on into is not all while one around it is still open.
            let here: Vec<usize> = open
                .iter()
                .filter_map(|id| closed.get(id).copied())
                .collect();
            if !here.is_empty() {
                let cut = closed_between(&closed, &header_frames, fresh);
                if runs(k, &here, 0) || (cut > 0 && runs(k, &here, cut)) {
                    return true;
                }
                still_open = open
                    .iter()
                    .take_while(|id| ctx.stack.iter().any(|&(_, held)| held == **id))
                    .count();
                if still_open == 0 {
                    return false;
                }
            }
            k += 1;
        }
        settle(&mut waiting, memo, &NextClose::Never);
        false
    })
}

/// Where on a close's line what the lines between the body and the close left open has closed
/// (a quote, a bracket), just past it, or 0 where nothing they opened closes there: of the
/// frames `closed` names, those opened before the line (`fresh` is the first id the line deals
/// out) and not open at the end of the header's line. Joined to the header as written, what
/// stood before would open it again, so the close's line is read from here too.
fn closed_between(
    closed: &HashMap<usize, usize>,
    header_frames: &HashSet<usize>,
    fresh: usize,
) -> usize {
    closed
        .iter()
        .filter(|&(id, _)| *id < fresh && !header_frames.contains(id))
        .map(|(_, &at)| at + 1)
        .max()
        .unwrap_or(0)
}

/// Where a reading of the lines after a header stands: the line it is about to read, whether
/// it reads a comment as one, what it holds open, and the substitution it waits on, the
/// innermost of the header's still open.
type CloseKey = (usize, bool, Vec<(Frame, usize)>, usize);

/// What a reading from a [`CloseKey`] meets first.
#[derive(Clone, Debug)]
enum NextClose {
    /// The line on which the substitution it waits on closes: what closed there, by id and
    /// where on the line, and what is open after it.
    Closes {
        line: usize,
        closed: HashMap<usize, usize>,
        /// The first id that line dealt out: a frame with a lower one was open before it.
        fresh: usize,
        after: SubstitutionContext,
    },
    /// The end of the text, the substitution still open.
    Never,
    /// A later heredoc's body, on `line`, that GNU bash 3.2.57 reads otherwise than the other
    /// shells ([`SubstitutionContext::reads_past`]), and what is open where it begins: bash
    /// 3.2's reading is taken from there, and the other shells' goes on past the body.
    Parts {
        line: usize,
        at: SubstitutionContext,
    },
}

/// Every header's reading of the lines after it in one layout, kept by where it stood. A header
/// opened inside a substitution that spans many others would otherwise read on to that close
/// once for each of them, the square of the command's length (#8941). A reading from the same
/// point is the same, whichever header began it, so it steps past later heredocs' bodies as the
/// layout does (#8970).
type CloseMemo = HashMap<CloseKey, NextClose>;

/// What every header's reading of the lines after it shares in one layout
/// ([`runs_after_its_close`]).
struct Readings {
    /// Each reading, kept by where it stood: one memo for the reading that ends a quote at the
    /// end of its line, one for the reading that holds it open. A lookup costs the length of
    /// what is held open, which one reading may let grow where the other does not, and an empty
    /// map is asked nothing.
    memos: [CloseMemo; 2],
    /// What the readings may still spend, in characters, past a later body that GNU bash 3.2.57
    /// reads otherwise than the other shells: a few times the command, so that a layout stays
    /// in time proportional to its length.
    budget: usize,
}

/// How many times the command's length the readings past a later body that the shells read
/// differently may spend in one layout, over [`PARTED_FLOOR`] characters (#8970).
const PARTED_READINGS: usize = 4;

/// What those readings may spend whatever the command's length.
const PARTED_FLOOR: usize = 64 * 1024;

/// One line of [`heredoc_layout`]'s answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayoutLine {
    /// The line's text, exactly as it stood.
    pub text: String,
    /// This line is a heredoc BODY (or its terminator), not command text.
    pub body: bool,
    /// The leak guard drops this line: it is stdin data nothing runs.
    pub drop: bool,
    /// An executor runs this body — what A7 reads.
    pub executed: bool,
    /// The body is fed to an executor (`bash <<'EOF'`, a reader piped into one): a text handed
    /// on to another shell. An `executed` body that is not is one the shells read differently,
    /// which a shell may run as lines of the command it stands in (#1426).
    pub fed: bool,
    /// The body's delimiter is unquoted, so the shell that opens the heredoc expands the body
    /// before any program reads it: a backslash in front of `$`, a backtick or `\` is dropped
    /// (#1426).
    pub expands: bool,
    /// Only an interpreter of another language runs this body (`python3 - <<'EOF'`), so none
    /// of its lines is a shell's command (#7131).
    pub foreign: bool,
    /// A body line read as commands for one reason only: bash 3.2 may end the `"$( … )"` it
    /// stands in at a `)` of the body, though what follows is still inside the quotes for every
    /// other shell ([`Enclosed::quoted_alone`]). Never set on a body read both ways for another
    /// reason (a shift, a delimiter the shells read differently, a substitution closed on its
    /// line) nor on one after a body that was: those lines are commands in some shell outright.
    pub hedge: bool,
    /// A program that runs shell text is known to be handed this body as its script (`bash
    /// <<'EOF'`, a reader whose output a shell reads), or the pipeline its substitution's close
    /// goes on into runs it. Not set on a body only a program of another language runs, nor on
    /// one a substitution captures where nothing says a shell reads it (`x=$(cat <<EOF … )`),
    /// which may be `fed` all the same.
    pub shell: bool,
}

/// A verdict asks every guard for the layout of the same command, each reading it afresh: the
/// layout is a function of the text alone, so the last few are kept, with why the walk did not read
/// the text whole, if it did not ([`shellseg::Unread`]), which a hit reports again as a fresh walk
/// would.
/// Each is kept with the reading it was read on ([`shellseg::reading_now`]), and with what the
/// walk met that is read twice ([`shellseg::Met`]), which a hit reports again too.
type Recent = std::collections::VecDeque<(
    String,
    shellseg::ReadingNow,
    Vec<LayoutLine>,
    Option<shellseg::Unread>,
    shellseg::Met,
)>;

std::thread_local! {
    static RECENT: std::cell::RefCell<Recent> = const { std::cell::RefCell::new(Recent::new()) };
}

/// How many texts one thread keeps the layout of: [`shellseg::READINGS_KEPT`], for the same
/// reason.
const KEPT: usize = shellseg::READINGS_KEPT;

/// Every line of `cmd` as `(text, is a heredoc body, drop it, an executor runs it)` —
/// `_heredoc_layout`.
///
/// The walk [`strip_reader_heredocs`] used to be, answering both of its callers' questions in ONE
/// pass: the leak guard keeps every line that is not dropped, and A7 reads the lines a shell would
/// run. One walk, because two would come to disagree about where a body ends, which is the defect
/// this area keeps producing.
///
/// Bodies are buffered and judged once the logical command is assembled — a pipeline can span
/// physical lines, and the executor can be on the continuation — folding two kinds of continuation
/// in the order bash applies them: a **backslash-newline** splices before tokenizing, so it is
/// folded into the command line *before* that line's heredoc bodies are read; a trailing
/// **`|`/`|&`** continues the pipeline onto the next command line, which sits *after* the bodies.
///
/// Two things are about a body that gets DROPPED:
///
/// - it ends where BASH ends it ([`body_extent`], at [`heredoc_header`]'s delimiter). For
///   `<<BRIEF'X'` bash's terminator is `BRIEFX`; dropping on `BRIEF` finds no terminator, runs
///   to the end of the input, and takes the commands after the heredoc with it;
/// - a body whose terminator never arrives is **not dropped at all**, whoever opened it. Bash
///   reads an unterminated body to the end of the input, so a drop there would hide everything
///   after it if the delimiter was misread;
/// - a body the shells read differently is not dropped either, and is read as lines a shell
///   runs: one opened in a substitution closed on the header's line, or in one that spans lines
///   when the body holds a `)` or a backtick ([`SubstitutionContext`]) — unless it is a
///   `"$( … )"` alone whose body stays inside its quotes ([`Enclosed::quoted_alone`]) — one whose
///   delimiter the
///   shells read differently ([`Header::shells_disagree`]), and one opened by a `<<` that may be
///   a shift ([`Opener::maybe_shift`]);
/// - nor is any body after one of those: where one shell runs the lines another reads as a
///   body, those lines may open heredocs of their own, and the readings do not agree again
///   about which lines are bodies.
pub fn heredoc_layout(cmd: &str) -> Vec<LayoutLine> {
    if cmd.len() < 1024 {
        return layout_of(cmd);
    }
    let reading = shellseg::reading_now();
    let hit = RECENT.with(|recent| {
        recent
            .borrow()
            .iter()
            .find(|(text, read, ..)| text == cmd && *read == reading)
            .map(|(_, _, layout, unread, met)| (layout.clone(), *unread, *met))
    });
    if let Some((layout, unread, met)) = hit {
        shellseg::report_unread(unread);
        met.report();
        return layout;
    }
    shellseg::read_cold(shellseg::Memo::Layout, cmd, reading);
    let ((layout, unread), met) =
        shellseg::met_within(|| shellseg::unread_within(|| layout_of(cmd)));
    RECENT.with(|recent| {
        let mut recent = recent.borrow_mut();
        if recent.len() == KEPT {
            recent.pop_back();
        }
        recent.push_front((cmd.to_owned(), reading, layout.clone(), unread, met));
    });
    layout
}

/// One command line as the layout reads it: the physical lines folded into it, the folded text,
/// each heredoc it opens with where that body lies, and the line after the last of them.
struct CommandLine {
    lines: std::ops::Range<usize>,
    folded: String,
    heredocs: Vec<HeredocAt>,
    end: usize,
}

/// A heredoc a [`CommandLine`] opens: its opener, its body's lines, whether its terminator
/// came, and the terminator's line.
struct HeredocAt {
    opener: Opener,
    body: std::ops::Range<usize>,
    found: bool,
    terminator: Option<usize>,
}

/// Every command line of `lines` and the heredoc bodies between them, in order: where each body
/// lies is settled before anything is read about what runs it, so every reading of the text
/// steps past the same bodies ([`runs_after_its_close`], #8970). A pipeline that goes on past
/// the last line ends in an empty command line, as the shell reads one there.
fn command_lines(lines: &[&str]) -> Vec<CommandLine> {
    command_lines_reading_quotes_with::<shellseg::GrowingQuoteMap>(lines)
}

/// Whether a quote is open at the end of a command line [`command_lines`] folds as it grows.
trait OpenQuote: Default {
    /// `text` added at the end.
    fn push_str(&mut self, text: &str);
    /// Whether a quote is open at the end of the text so far.
    fn open_at_end(&mut self) -> bool;
}

impl OpenQuote for shellseg::GrowingQuoteMap {
    fn push_str(&mut self, text: &str) {
        shellseg::GrowingQuoteMap::push_str(self, text);
    }

    fn open_at_end(&mut self) -> bool {
        shellseg::GrowingQuoteMap::open_at_end(self)
    }
}

/// [`command_lines`], with `Q` saying where a quote stays open; its tests compare
/// [`shellseg::GrowingQuoteMap`] with [`shellseg::quote_map`] of the whole text (#10074).
fn command_lines_reading_quotes_with<Q: OpenQuote>(lines: &[&str]) -> Vec<CommandLine> {
    let n = lines.len();
    let mut out = Vec::new();
    // The brackets open at the end of the command text read so far: a bracket opened on one
    // command line is still open on the next, and heredoc bodies between them are not read.
    let mut ctx = ShiftContext::default();
    let mut i = 0usize;
    while i < n {
        // A command line, with any backslash-newline splices folded in first — bash does this
        // before it looks for heredoc bodies, so the bodies follow the folded whole.
        let first = i;
        let mut folded = String::new();
        // Whether a quote is open at the end of `folded`, read as it grows: walking all of it
        // again for each line folded in read a long quote in the square of its length (#9963).
        let mut quotes = Q::default();
        while i < n {
            let line = lines[i];
            i += 1;
            // A comment is not spliced — bash ends the line at it — so a trailing backslash
            // inside one continues nothing. `cat <<'EOF' # note\` opens its heredoc on THIS
            // line; folding the next line in moved the body a line late and a real read after
            // the terminator was stripped as body.
            if ends_in_line_continuation(line) && comment_index(&Line::of(line)) < 0 {
                // Python's `line[:-1]`: the splicing backslash itself comes out.
                let spliced = line.strip_suffix('\\').unwrap_or(line);
                folded.push_str(spliced);
                quotes.push_str(spliced);
                continue;
            }
            folded.push_str(line);
            quotes.push_str(line);
            // A quote bash has not closed swallows the newline: the next physical line is part
            // of the same quoted word, not a new command, and a `<<` inside it opens no
            // heredoc. `heredoc_openers` filters a `<<` quoted WITHIN a line; carrying the
            // open quote across the newline is what lets it filter a `<<` quoted by a string
            // that began on an earlier line. The newline is literal text inside the quote, so
            // it is kept in `folded`.
            if i < n && quotes.open_at_end() {
                folded.push('\n');
                quotes.push_str("\n");
                continue;
            }
            break;
        }
        let lines_of_it = first..i;
        let mut heredocs = Vec::new();
        for opener in openers_after(&Line::of(&folded), &mut ctx) {
            // Where bash ends the body, from the one header reading and the one body walk.
            let h = &opener.header;
            let (len, found) = body_extent(&lines[i..], &h.delim, h.expands, h.dash);
            let body = i..i + len;
            i += len;
            let terminator = (i < n).then(|| {
                i += 1;
                i - 1
            });
            heredocs.push(HeredocAt {
                opener,
                body,
                found,
                terminator,
            });
        }
        let goes_on = pipeline_continues(&folded);
        out.push(CommandLine {
            lines: lines_of_it,
            folded,
            heredocs,
            end: i,
        });
        if goes_on && i == n {
            out.push(CommandLine {
                lines: n..n,
                folded: String::new(),
                heredocs: Vec::new(),
                end: n,
            });
        }
    }
    out
}

fn layout_of(cmd: &str) -> Vec<LayoutLine> {
    // A text with no `<<`, or with no line after its first, holds no heredoc body: every line
    // is a command line, and the walk below would answer just that. It read every opener
    // and every substitution of such a line to find so, and the guards ask it of each
    // substitution's text too, which was over a third of a whole verdict on a long line of
    // them, past the hook's budget each night (`stress.yml`).
    //
    // The walk's lexing also reports to the scopes around it: a `#` the shell may read inside
    // a `${` ([`shellseg::met_an_unreadable_line`]), and a word split inside one
    // ([`shellseg::on_either_reading`]). Both need a parameter brace, so a text that may hold
    // one is walked, the reports with it. The walk joins a continued line to the next before
    // it lexes, so a `$` with backslash-newlines between it and its `{` opens one too.
    if (!cmd.contains("<<") || !cmd.contains('\n')) && !may_open_a_parameter_brace(cmd) {
        return cmd.split('\n').map(command_line).collect();
    }
    walked_layout_of(cmd)
}

/// Whether `cmd` may hold a `${` for [`shellseg::lex`] to open: a `$` then a `{`, or a `$`
/// then a backslash-newline, which the walk takes out before it lexes, so one or more of them
/// may stand between the `$` and its `{`.
fn may_open_a_parameter_brace(cmd: &str) -> bool {
    cmd.contains("${") || cmd.contains("$\\\n")
}

/// A line of command text in [`layout_of`]'s answer, which no reading of a body changes.
fn command_line(text: &str) -> LayoutLine {
    LayoutLine {
        text: text.to_owned(),
        body: false,
        drop: false,
        executed: false,
        fed: false,
        expands: false,
        foreign: false,
        hedge: false,
        shell: false,
    }
}

/// [`layout_of`], read by walking each logical command and its heredocs.
fn walked_layout_of(cmd: &str) -> Vec<LayoutLine> {
    let lines: Vec<&str> = cmd.split('\n').collect();
    let n = lines.len();
    let mut layout: Vec<LayoutLine> = Vec::new();
    let structure = command_lines(&lines);
    // Which lines are heredoc bodies or their terminators: the lines no reading of command
    // text steps.
    let mut bodies = vec![false; n];
    for heredoc in structure.iter().flat_map(|c| &c.heredocs) {
        for k in heredoc.body.clone().chain(heredoc.terminator) {
            bodies[k] = true;
        }
    }
    // The substitutions open at the end of the command text read so far, carried from one
    // command line to the next. One reads a comment as a comment and one as text, as the
    // shells differ there.
    let mut subs = [
        SubstitutionContext::new(true),
        SubstitutionContext::new(false),
    ];
    let mut readings = Readings {
        memos: [CloseMemo::new(), CloseMemo::new()],
        budget: PARTED_READINGS * cmd.len() + PARTED_FLOOR,
    };
    // Once a body the shells read differently has been met, the lines after it have two
    // structures — one where they are commands with heredocs of their own, one where they are
    // its body — and the two part company for the rest of the text. So from there on no body is
    // dropped and every body is read as lines a shell runs: what either reading runs is then
    // read.
    let mut diverged = false;
    let mut next = 0usize;
    while next < structure.len() {
        // One LOGICAL command: command-text lines folded for the plan, heredoc bodies buffered as
        // chunks so their fate is decided once the whole pipeline is assembled. A command line
        // carries `None`, which is never a key of `drop`.
        let mut chunks: Vec<(Option<usize>, String)> = Vec::new();
        let mut ended: HashMap<usize, bool> = HashMap::new();
        let mut expanding: HashSet<usize> = HashSet::new();
        let mut fallback: HashMap<usize, bool> = HashMap::new();
        let mut body_count = 0usize;
        // Bodies the shells read differently, which are read both ways.
        let mut read_both_ways: HashSet<usize> = HashSet::new();
        // Bodies read as commands only as bash 3.2's hedge, and for no other reason.
        let mut hedge_only: HashSet<usize> = HashSet::new();
        // Bodies a pipeline after their substitution's close runs (#799).
        let mut run_after_the_close: HashSet<usize> = HashSet::new();
        let mut plan_text = String::new();
        let mut join = ""; // separator carried from the previous stage
        loop {
            let command = &structure[next];
            next += 1;
            for k in command.lines.clone() {
                chunks.push((None, lines[k].to_string()));
            }
            let folded = &command.folded;
            plan_text = format!("{plan_text}{join}{folded}"); // `join` is "" until a stage continues
            let folded_line = Line::of(folded);
            // When this line is one the whole-line pass cannot attribute, each heredoc is judged
            // on its own rather than all of them sharing one default.
            let unknown = heredoc_strip_plan(&folded_line).is_none();
            let mut could_run = CouldRun::new(&folded_line);
            let crowded = if unknown {
                crowded_substitutions(&folded_line)
            } else {
                HashSet::new()
            };
            let starts: Vec<usize> = command.heredocs.iter().map(|h| h.opener.start).collect();
            // The line is also read on its own. What is carried from earlier lines can be wrong
            // where a shell closed a bracket this walk did not see open, and then a substitution
            // that opens and closes on this line would go unseen; read alone, it is seen.
            let mut enclosed = vec![Enclosed::No; starts.len()];
            for ctx in subs.iter_mut() {
                let alone = SubstitutionContext::new(ctx.comments).read(&folded_line, &starts);
                let carried = ctx.read(&folded_line, &starts);
                for (k, (a, c)) in alone.into_iter().zip(carried).enumerate() {
                    // Alone, only a substitution closed on this line is taken: one still open
                    // at its end is the carried reading's to judge.
                    let a = if a == Enclosed::ClosedOnItsLine {
                        a
                    } else {
                        Enclosed::No
                    };
                    enclosed[k] = enclosed[k].either(a).either(c);
                }
            }
            // The openers in a substitution still open when the header's line ends.
            let mut spanning: Vec<(usize, usize, usize)> = Vec::new();
            for (h, (heredoc, within)) in command.heredocs.iter().zip(enclosed).enumerate() {
                let m = &heredoc.opener;
                let idx = body_count;
                body_count += 1;
                if matches!(within, Enclosed::SpansLines(..)) {
                    spanning.push((idx, m.start, h));
                }
                if unknown {
                    fallback.insert(idx, crowded.contains(&h) || could_run.at(m.start));
                }
                let h = &m.header;
                let body = heredoc.body.clone();
                // The body with its terminator: where a shell may end the substitution around it.
                let body_ends_it = |closers: &[char]| {
                    lines[body.start..(body.end + 1).min(n)]
                        .iter()
                        .any(|l| l.contains(closers))
                };
                let differ = match within {
                    Enclosed::No => false,
                    Enclosed::ClosedOnItsLine => true,
                    Enclosed::SpansLines(closers, quoted) => {
                        body_ends_it(closers)
                            && !(quoted && Enclosed::quoted_alone(&lines[body.clone()]))
                    }
                };
                // Read as commands for the `"$( … )"` hedge and nothing else.
                let hedge = matches!(within, Enclosed::SpansLines(_, true))
                    && differ
                    && !diverged
                    && !m.maybe_shift
                    && !h.shells_disagree;
                if m.maybe_shift || h.shells_disagree || differ {
                    read_both_ways.insert(idx);
                    if hedge {
                        hedge_only.insert(idx);
                    }
                    diverged = true;
                }
                for body_line in &lines[body] {
                    chunks.push((Some(idx), (*body_line).to_string()));
                }
                ended.insert(idx, heredoc.found);
                if h.expands {
                    expanding.insert(idx);
                }
                if let Some(terminator) = heredoc.terminator {
                    chunks.push((Some(idx), lines[terminator].to_string()));
                }
            }
            let i = command.end;
            for (idx, start, nth) in spanning {
                if runs_after_its_close(
                    folded,
                    start,
                    nth,
                    (i, &lines[i..]),
                    &bodies,
                    &subs,
                    &mut readings,
                ) {
                    run_after_the_close.insert(idx);
                }
            }
            if !pipeline_continues(folded) || next == structure.len() {
                break;
            }
            join = " "; // the next stage joins onto the same pipe
        }
        let plan = heredoc_strip_plan(&Line::of(&plan_text));
        let mut drop: HashMap<usize, bool> = HashMap::new();
        // Which bodies a program that runs shell text could run; where the plan is unknown, any.
        let by_a_shell: HashMap<usize, bool> = plan
            .iter()
            .flatten()
            .enumerate()
            .map(|(idx, e)| (idx, e.shell))
            .collect();
        let executed: HashMap<usize, bool> = match plan {
            Some(entries) => {
                for (idx, e) in entries.iter().enumerate() {
                    drop.insert(idx, e.drop);
                }
                entries
                    .iter()
                    .enumerate()
                    .map(|(idx, e)| (idx, e.executor))
                    .collect()
            }
            // Nothing is DROPPED on an unattributable line — the leak guard's unknown keeps every
            // body visible, and that does not change. What the fallback supplies is the other
            // verdict: which of those bodies a shell would RUN, which is what A7 reads.
            None => fallback,
        };
        for (idx, text) in chunks {
            // A body whose terminator was never found is kept, whoever opened it: "not found" is
            // what every delimiter disagreement in this walk has looked like, and keeping it only
            // shows the guard more text.
            let unterminated = idx.is_some_and(|k| !ended.get(&k).copied().unwrap_or(true));
            let both_ways = |k: usize| diverged || read_both_ways.contains(&k);
            let run_after = |k: usize| run_after_the_close.contains(&k);
            layout.push(LayoutLine {
                text,
                body: idx.is_some(),
                drop: idx.is_some_and(|k| {
                    drop.get(&k).copied().unwrap_or(false) && !both_ways(k) && !run_after(k)
                }) && !unterminated,
                executed: idx.is_some_and(|k| {
                    executed.get(&k).copied().unwrap_or(false) || both_ways(k) || run_after(k)
                }),
                fed: idx
                    .is_some_and(|k| executed.get(&k).copied().unwrap_or(false) || run_after(k)),
                expands: idx.is_some_and(|k| expanding.contains(&k)),
                foreign: idx.is_some_and(|k| {
                    executed.get(&k).copied().unwrap_or(false)
                        && by_a_shell.get(&k) == Some(&false)
                        && !both_ways(k)
                        && !run_after(k)
                }),
                hedge: idx.is_some_and(|k| {
                    hedge_only.contains(&k)
                        && !run_after(k)
                        && !executed.get(&k).copied().unwrap_or(false)
                }),
                // Where the plan is unknown, no program is known to be a shell: such a body is
                // read where it stands, as a line may run it in place.
                shell: idx.is_some_and(|k| {
                    run_after(k)
                        || (executed.get(&k).copied().unwrap_or(false)
                            && by_a_shell.get(&k) == Some(&true))
                }),
            });
        }
    }
    // A body only a program of another language runs is read as commands on the readings before
    // the one that takes each `#` in doubt for text (#9844). No shell reads its `#`s, and most
    // would be in doubt there (`f(  # so`), so on that one it is the data it is to a shell. What
    // the shell expands in it first stays.
    if shellseg::hashes_read_as_text() {
        for line in layout.iter_mut().filter(|line| line.foreign) {
            line.drop = !line.expands;
            (line.executed, line.fed) = (false, false);
        }
    }
    layout
}

/// The wrappers that run the words after them, past the values of their own options.
const SHELL_WRAPPERS: [&str; 18] = [
    "sudo",
    "env",
    "command",
    "exec",
    "nice",
    "time",
    "nohup",
    "builtin",
    "doas",
    "timeout",
    "setsid",
    "stdbuf",
    "ionice",
    "chrt",
    "taskset",
    "caffeinate",
    "arch",
    "busybox",
];

/// Whether `text` holds a pipe into a command that may run what it is handed as a script: a
/// `|` or `|&`, then, past blanks and newlines, the command it pipes into. A command is read as
/// one that may where its program is a shell or another executor ([`is_executor`], not one of
/// [`FOREIGN_INTERPRETERS`]), `source` or `.`, a subshell or a group, or a word the shell builds
/// (`$SHELL`, `b\ash`, `/bin/ba?h`, a substitution): nothing says what such a word is. A wrapper
/// that runs the words after it (`sudo`, `env`, `nice`) is read through, past the values of its
/// options, to every word it may run. Read off the characters, quotes and all: a pipe in quotes
/// is read as one, which only reads more as fed. Each character is read by one pipe at most.
fn pipes_into_a_shell(text: &str) -> bool {
    // What the shell builds or removes from a word before it runs it.
    const BUILT: [char; 11] = ['$', '`', '\\', '\'', '"', '*', '?', '[', '{', '(', '~'];
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] != '|' || chars.get(i + 1) == Some(&'|') {
            i += usize::from(chars[i] == '|') + 1;
            continue;
        }
        i += 1;
        // Past `&`, blanks, newlines and backslash-newlines to the command it pipes into.
        while i < chars.len() && (chars[i].is_whitespace() || matches!(chars[i], '&' | '\\')) {
            i += 1;
        }
        // A subshell, a group, or a word a substitution builds: any of them may run it.
        if matches!(chars.get(i), Some('(' | '{' | '$' | '`')) {
            return true;
        }
        // The command's words, to the operator or the newline that ends it.
        let end = chars[i..]
            .iter()
            .position(|c| matches!(c, ';' | '&' | '|' | '\n' | ')' | '<'))
            .map_or(chars.len(), |at| i + at);
        let segment: String = chars[i..end].iter().collect();
        // A process substitution hands its command what the pipe carries, as a file.
        if segment.contains(">(") {
            return true;
        }
        let mut wrapped = false;
        for raw in segment.split_whitespace() {
            let read = raw.trim_matches(|c| c == '"' || c == '\'');
            if read.is_empty() || read.starts_with('-') || is_assignment_word(read) {
                continue;
            }
            if raw.contains(BUILT) {
                return true;
            }
            let name = base_lower(read);
            if SHELL_WRAPPERS.contains(&name.as_str()) {
                wrapped = true;
                continue;
            }
            if (is_executor(read) && !is_foreign_interpreter(read))
                || SOURCING.contains(&name.as_str())
            {
                return true;
            }
            if !wrapped {
                break;
            }
        }
    }
    false
}

/// Whether `word` is a pattern (`/bin/ba?h`, `/bin/[bz]sh`, `/bin/{ba,z}sh`) that may name a
/// shell once the shell expands it: its last path part matches the name of one.
fn a_pattern_may_name_a_shell(word: &str) -> bool {
    if word.contains('$') || !word.contains(['*', '?', '[', '{']) {
        return false;
    }
    let last = word.rsplit('/').next().unwrap_or(word);
    if last.contains('{') && last.contains(',') {
        return true;
    }
    EXECUTORS
        .iter()
        .filter(|name| !is_foreign_interpreter(name))
        .any(|name| glob_matches(last.as_bytes(), name.as_bytes()))
}

/// Whether the glob `pattern` (`*`, `?` and `[…]`) matches all of `name`.
fn glob_matches(pattern: &[u8], name: &[u8]) -> bool {
    match pattern.split_first() {
        None => name.is_empty(),
        Some((b'*', rest)) => (0..=name.len()).any(|k| glob_matches(rest, &name[k..])),
        Some((b'?', rest)) => !name.is_empty() && glob_matches(rest, &name[1..]),
        Some((b'[', rest)) => {
            let Some(close) = rest.iter().skip(1).position(|&c| c == b']').map(|k| k + 1) else {
                return !name.is_empty() && name[0] == b'[' && glob_matches(rest, &name[1..]);
            };
            let set = &rest[..close];
            let (negated, set) = match set.first() {
                Some(b'!' | b'^') => (true, &set[1..]),
                _ => (false, set),
            };
            let Some((&c, tail)) = name.split_first() else {
                return false;
            };
            let mut hit = false;
            let mut i = 0;
            while i < set.len() {
                if set.get(i + 1) == Some(&b'-') && i + 2 < set.len() {
                    hit |= set[i] <= c && c <= set[i + 2];
                    i += 3;
                } else {
                    hit |= set[i] == c;
                    i += 1;
                }
            }
            hit != negated && glob_matches(&rest[close + 1..], tail)
        }
        Some((&p, rest)) => name.first() == Some(&p) && glob_matches(rest, &name[1..]),
    }
}

/// Whether `text` hands a substitution to a program that may run it as a script: a command whose
/// words before a `$( … )` or a backtick name a shell, `eval`, `source` or `.` (`bash -c "$(…)"`,
/// `eval "$(…)"`), past its wrappers. Read off the characters, quotes and all, by the commands
/// the line's operators and newlines divide it into, which only reads more as fed.
fn hands_a_substitution_to_a_shell(text: &str) -> bool {
    text.split([';', '&', '|', '\n']).any(|segment| {
        let Some(at) = segment
            .find("$(")
            .into_iter()
            .chain(segment.find('`'))
            .min()
        else {
            return false;
        };
        segment[..at].split_whitespace().any(|raw| {
            let read = raw.trim_matches(|c| c == '"' || c == '\'');
            if read.is_empty() || read.starts_with('-') || is_assignment_word(read) {
                return false;
            }
            let name = base_lower(read);
            !SHELL_WRAPPERS.contains(&name.as_str())
                && ((is_executor(read) && !is_foreign_interpreter(read))
                    || SOURCING.contains(&name.as_str()))
        })
    })
}

/// Whether `word` is `NAME=value`, which a shell takes as an assignment where a command may stand.
fn is_assignment_word(word: &str) -> bool {
    word.split_once('=').is_some_and(|(name, _)| {
        name.chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

/// Remove heredoc BODIES that are stdin DATA — never the ones a command runs.
/// `_strip_reader_heredocs`.
///
/// A body fed to `bash`/`python`, or to a reader whose output pipes into one, is a SCRIPT:
/// dropping it would hide the very commands the guard exists to read, so it is kept, and the
/// guard's newline-segmentation then reads each of its lines as the command it is.
pub fn strip_reader_heredocs(cmd: &str) -> String {
    if !cmd.contains("<<") {
        return cmd.to_string();
    }
    heredoc_layout(cmd)
        .into_iter()
        .filter(|l| !l.drop)
        .map(|l| l.text)
        .collect::<Vec<_>>()
        .join("\n")
}

/// `cmd` as the commands a shell runs (#6293): every line but a heredoc body's, and a body's
/// only where a program that runs text takes it ([`LayoutLine::executed`]: `bash <<'EOF'`, or a
/// body the shells read differently). A body nothing runs is data, whoever reads it. Where its
/// delimiter is unquoted the shell that opens it expands it first, so each command
/// substitution in it stands in its place, as `$( … )` on a line of its own: what the shell
/// runs there, and nothing more.
///
/// For a guard that reads a line by its segments ([`shellseg::joined_argv`]), whose lexer knows
/// no heredoc and would read every line of a body as a command.
pub fn commands_a_shell_runs(cmd: &str) -> String {
    shell_runs(cmd, true, LeaveOut::Nothing)
}

/// [`commands_a_shell_runs`] without the body lines read as commands only as a hedge
/// ([`hedged_body_lines`]).
pub fn commands_a_shell_runs_without_the_hedge(cmd: &str) -> String {
    shell_runs(cmd, true, LeaveOut::Hedge)
}

/// [`commands_a_shell_runs`] without the body lines a shell may run in place
/// ([`in_place_reading`]), which a guard reads on their own; the substitutions of such a line
/// whose body the shell expands stand in its place.
pub fn commands_a_shell_runs_without_lines_in_place(cmd: &str) -> String {
    shell_runs(cmd, true, LeaveOut::InPlace)
}

/// Which body lines [`shell_runs`] leaves out, but for the last of a run.
#[derive(Clone, Copy, PartialEq, Eq)]
enum LeaveOut {
    Nothing,
    /// Those read as commands only as bash 3.2's hedge ([`LayoutLine::hedge`]).
    Hedge,
    /// Those a shell may run in place ([`runs_in_place`]), and those only a program of another
    /// language runs ([`LayoutLine::foreign`]), which no shell does.
    InPlace,
}

/// Whether a body line is one a shell may run in place, as a line of the command it stands
/// in, and no shell is handed as its script: one the shells read differently
/// ([`LayoutLine::executed`] but not [`LayoutLine::shell`]), the hedge among them, or one a
/// substitution captures where nothing says a shell reads it. Not one only a program of another
/// language runs ([`LayoutLine::foreign`]).
fn runs_in_place(line: &LayoutLine) -> bool {
    line.body && line.executed && !line.shell && !line.foreign
}

/// [`commands_a_shell_runs`] without the substitutions of a body nothing runs, and without a
/// body only an interpreter of another language runs ([`LayoutLine::foreign`]: `python3 -
/// <<'EOF'`): the lines a shell runs as commands of their own, where a word's place on the line
/// still says what it is (#7131). A substitution in a body is read by its own body's text.
pub fn lines_a_shell_runs(cmd: &str) -> String {
    shell_runs(cmd, false, LeaveOut::Nothing)
}

/// [`lines_a_shell_runs`] without the body lines that are read as commands only as a hedge
/// (`Enclosed`: bash 3.2 may end a substitution at a `)` in the body): the lines a shell runs
/// on every reading of the text.
pub fn lines_a_shell_runs_without_the_hedge(cmd: &str) -> String {
    shell_runs(cmd, false, LeaveOut::Hedge)
}

/// Each run of body lines a heredoc whose delimiter is quoted hands a shell as its script
/// ([`LayoutLine::shell`], [`LayoutLine::expands`]), as one text: the scripts the shells on the
/// line are handed, each as it is written.
pub fn scripts_fed_to_a_shell(cmd: &str) -> Vec<String> {
    shell_scripts(cmd)
        .into_iter()
        .filter(|(_, expands)| !expands)
        .map(|(text, _)| text)
        .collect()
}

/// Each run of body lines a heredoc hands a shell as its script ([`LayoutLine::shell`]), as one
/// text, its line continuations taken out; a body the shell that opens it expands is given as
/// written and as expanded ([`as_a_heredoc_expands`]), which is what the shell it feeds receives.
/// For a guard that reads those scripts as lines of their own.
pub fn scripts_a_shell_reads(cmd: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (text, expands) in shell_scripts(cmd)
        .into_iter()
        .chain(bodies_line_by_line(cmd))
    {
        let as_expanded = (expands && text.contains('\\')).then(|| as_a_heredoc_expands(&text));
        push_joined(&mut out, &text);
        if let Some(expanded) = as_expanded {
            push_joined(&mut out, &expanded);
        }
    }
    out
}

/// In a command that pipes into a shell ([`pipes_into_a_shell`]) or hands one a substitution
/// ([`hands_a_substitution_to_a_shell`]), each heredoc opened inside a
/// substitution, its body read from the line after its header's as that line stands, as
/// written, with whether its delimiter is unquoted.
///
/// Where a substitution around a heredoc ends, the shells read differently, and the layout
/// takes one reading of the lines around it. Each header is read here on its own line, outside
/// any quote an earlier line left open, and its body from the next line to its delimiter. A line
/// in such a body is not read again as a header.
fn bodies_line_by_line(cmd: &str) -> Vec<(String, bool)> {
    if !cmd.contains("<<") || !(pipes_into_a_shell(cmd) || hands_a_substitution_to_a_shell(cmd)) {
        return Vec::new();
    }
    let lines: Vec<&str> = cmd.split('\n').collect();
    let mut out = Vec::new();
    let mut k = 0;
    while k < lines.len() {
        let line = Line::of(lines[k]);
        let mut next = k + 1;
        // Where the line's first `$(`, backtick or `<(` ends: an opener stands after one of them
        // exactly when it starts there or later. Found once for the line, not in a copy of all
        // before each opener, which was a square of a line of many openers.
        let chars = line.chars();
        let first_opened = (0..chars.len()).find_map(|i| match chars[i] {
            '`' => Some(i + 1),
            '$' | '<' if chars.get(i + 1) == Some(&'(') => Some(i + 2),
            _ => None,
        });
        for opener in heredoc_openers(&line) {
            if !first_opened.is_some_and(|end| end <= opener.start) {
                continue;
            }
            let h = &opener.header;
            let (len, _) =
                body_extent(&lines[next.min(lines.len())..], &h.delim, h.expands, h.dash);
            out.push((lines[next..next + len].join("\n"), h.expands));
            next = (next + len + 1).min(lines.len());
        }
        k = next;
    }
    out
}

/// Each run of body lines [`LayoutLine::shell`] marks, as written, with whether the shell that
/// opens it expands it.
fn shell_scripts(cmd: &str) -> Vec<(String, bool)> {
    if !cmd.contains("<<") {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut run: Vec<String> = Vec::new();
    let mut expands = false;
    for line in heredoc_layout(cmd) {
        if line.body && line.shell {
            expands |= line.expands;
            run.push(line.text);
        } else if !run.is_empty() {
            out.push((
                std::mem::take(&mut run).join("\n"),
                std::mem::take(&mut expands),
            ));
        }
    }
    if !run.is_empty() {
        out.push((run.join("\n"), expands));
    }
    out
}

/// The body lines read as commands only as a hedge ([`lines_a_shell_runs_without_the_hedge`]),
/// each on its own: bash 3.2 that ends a substitution at a `)` runs each as a line of its own,
/// whatever quote an earlier line of the body left open for this reading.
pub fn hedged_body_lines(cmd: &str) -> Vec<String> {
    if !cmd.contains("<<") {
        return Vec::new();
    }
    heredoc_layout(cmd)
        .into_iter()
        .filter(|line| line.hedge)
        .map(|line| line.text)
        .collect()
}

/// The body lines a shell may run in place ([`runs_in_place`]), as a guard that reads a line by
/// its segments reads them ([`in_place_reading`]).
#[derive(Debug, Default)]
pub struct InPlaceReading {
    /// Each line as written, with a line that ends in a backslash joined to the next.
    pub lines: Vec<String>,
    /// The texts to read as commands, each of which lexes on its own: each line, with a line
    /// that ends in a backslash joined to the next, read from each place it may begin.
    pub texts: Vec<String>,
    /// The lines that do not lex from some place they may begin, even with the quote they leave
    /// open closed where they end: nothing on them was read.
    pub unlexed: Vec<String>,
    /// Whether a text runs a program the shell fills in (`$P`, a backtick): nothing says what
    /// it runs.
    pub program_filled_in: bool,
}

impl InPlaceReading {
    /// Whether a guard for the program `name` (lower-case) must refuse `cmd` unread for these
    /// lines: one that did not lex may name `name` or holds a `$`, or a program the shell fills
    /// in may be `name`, on a line `cmd` that may name it.
    pub fn unread_where_it_may_name(&self, cmd: &str, name: &str) -> bool {
        self.unlexed
            .iter()
            .any(|line| crate::shellwrap::may_name(line, name) || line.contains('$'))
            || (self.program_filled_in && crate::shellwrap::may_name(cmd, name))
    }
}

/// Which body lines [`in_place_reading`] reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bodies {
    /// Those a shell may run in place ([`runs_in_place`]).
    InPlace,
    /// Every line of the command but the body lines only a program of another language runs
    /// ([`LayoutLine::foreign`]): each body line, and each other line that may name git or
    /// holds a `$`, with the lines it continues onto.
    EveryLine,
}

/// Where a line a shell reads may begin: outside any quote, or inside a `"…"` or a `'…'` an
/// earlier line opened.
#[derive(Clone, Copy, PartialEq, Eq)]
enum LineStart {
    Unquoted,
    DoubleQuoted,
    SingleQuoted,
}

/// The quote `text`, read from outside any quote, leaves open where it ends, if any, as the
/// character that closes it. A `#` that begins a word begins a comment, and a backslash
/// outside single quotes takes the character after it.
fn quote_left_open(text: &str) -> Option<char> {
    let chars: Vec<char> = text.chars().collect();
    let hashes = Hashes::of(&chars);
    let mut open: Option<char> = None;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match open {
            Some('\'') => {
                if c == '\'' {
                    open = None;
                }
            }
            Some(_) => match c {
                '\\' => i += 1,
                '"' => open = None,
                _ => {}
            },
            None => match c {
                '\\' => i += 1,
                '\'' | '"' => open = Some(c),
                '#' if hashes.begins_a_comment(&chars, i) => {
                    // The newline or the backtick that ends it is no quote.
                    i = hashes.comment_end(&chars, i);
                }
                _ => {}
            },
        }
        i += 1;
    }
    open
}

/// **How a guard reads the body lines a shell may run in place** ([`runs_in_place`]): those
/// read as commands only as bash 3.2's hedge ([`hedged_body_lines`]), and the others the shells
/// read differently ([`Bodies::InPlace`]). The floor reads them so always.
///
/// A guard that reads a line by its segments reads so, where the line does not lex, every line of
/// it but the body lines only a program of another language runs ([`Bodies::EveryLine`]): where
/// a line does not lex, where its bodies begin and end is not read reliably off it either.
///
/// - A line that ends in a backslash is one with the next, as the shell splices them, before
///   any line is chosen: the joined line is read where any part of it is one this reading reads.
/// - Each line is read from each place it may begin: bash 3.2 ends the `"$( … )"` at a `)` of
///   the body, so what follows is inside the double quotes around it until a `"` ends them, and
///   a quote one line leaves open is open where the next begins. Which of those holds where is
///   not read off the body: each line is read as written, from inside a `"…"`, and from inside
///   a `'…'`.
/// - A reading that leaves a quote open where the line ends is read with that quote closed
///   there: what the line runs before the quote is read, and the quote runs on into the lines
///   after it, which are read from inside it.
/// - A reading that does not lex even so is not read ([`InPlaceReading::unlexed`]), and a program
///   the shell fills in is named ([`InPlaceReading::program_filled_in`]): a guard refuses either
///   unread where it may name its program ([`InPlaceReading::unread_where_it_may_name`]).
///
/// A line read twice reads the same, and a blank one holds no command: each distinct text is
/// read once, however long the body that repeats it.
pub fn in_place_reading(cmd: &str, bodies: Bodies) -> InPlaceReading {
    let read = |line: &LayoutLine| match bodies {
        Bodies::InPlace => runs_in_place(line),
        Bodies::EveryLine => {
            !(line.body && line.foreign)
                && (line.body || shellwrap::may_name(&line.text, "git") || line.text.contains('$'))
        }
    };
    // Each line as the shell joins it, whether any part of it is a body line, and whether any
    // part is one this reading reads. A line that ends in a backslash is one with the next
    // before either is chosen: the line it continues onto may say nothing on its own (`add -A`
    // after `git \`). A line the layout takes for the command's own is read in the line around
    // it, and only the commands it runs alone are read here; that it does not lex alone (a
    // header, `git commit -m "$(cat <<'EOF'`) says nothing.
    let layout = if cmd.contains("<<") {
        heredoc_layout(cmd)
    } else {
        Vec::new()
    };
    // A backslash that ends a comment joins nothing where the line is read from outside a
    // quote, and joins as any other from inside one: the line after it is read both on its own
    // and joined.
    let mut joined: Vec<(String, bool, bool)> = Vec::new();
    let mut continued = false;
    let mut also_alone = false;
    for line in layout {
        let chosen = read(&line);
        let ends_continued = ends_in_line_continuation(&line.text);
        match joined.last_mut().filter(|_| continued) {
            Some((last, last_body, last_chosen)) => {
                last.push('\n');
                last.push_str(&line.text);
                *last_body |= line.body;
                *last_chosen |= chosen;
                if also_alone {
                    joined.push((line.text.clone(), line.body, chosen));
                }
            }
            None => joined.push((line.text.clone(), line.body, chosen)),
        }
        continued = ends_continued;
        also_alone = ends_continued && !continues_onto_the_next(&line.text);
    }
    let lines: Vec<(String, bool)> = joined
        .into_iter()
        .filter(|(_, _, chosen)| *chosen)
        .map(|(line, body, _)| (line, body))
        .collect();
    let mut reading = InPlaceReading::default();
    let mut seen: HashSet<String> = HashSet::new();
    let mut distinct: HashSet<&str> = HashSet::new();
    for (line, body) in lines
        .iter()
        .filter(|(line, _)| !line.trim().is_empty() && distinct.insert(line.as_str()))
    {
        for start in [
            LineStart::Unquoted,
            LineStart::DoubleQuoted,
            LineStart::SingleQuoted,
        ] {
            let mut text = match start {
                LineStart::Unquoted => line.clone(),
                LineStart::DoubleQuoted => format!("\"{line}"),
                LineStart::SingleQuoted => format!("'{line}"),
            };
            if let Some(close) = quote_left_open(&text) {
                text.push(close);
            } else if ends_in_line_continuation(&text) {
                // The last line of the body continues onto none of it.
                text.pop();
            }
            if !seen.insert(text.clone()) {
                continue;
            }
            match shellseg::joined_argv(&text) {
                Some(segments) => {
                    let filled_in = segments.iter().any(|segment| {
                        crate::shellwrap::split_env(&segment.argv)
                            .0
                            .contains(BUILDS)
                    });
                    // A line the layout takes for the command's own is read with a quote
                    // around it only for what that quote may hide: a program it fills in is
                    // the quote's, and one the line fills in as written is the line's.
                    let as_written = *body || start == LineStart::Unquoted;
                    reading.program_filled_in |= as_written && filled_in;
                    if !segments.is_empty() && (as_written || !filled_in) {
                        reading.texts.push(text);
                    }
                }
                None if *body => reading.unlexed.push(text),
                None => {}
            }
        }
    }
    reading.lines = lines.into_iter().map(|(line, _)| line).collect();
    reading
}

/// A line read with each program its shell builds read as the one asked for
/// ([`programs_built_as`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BuiltAs {
    /// The line written again for each depth the built programs nest to, outermost first, with
    /// each program that may be the one asked for written as it, whole, wherever it stands in the
    /// line: `$(echo gi)t add -A` as `git add -A`. A guard reads each text as it reads the line.
    pub texts: Vec<String>,
    /// A program that may be the one asked for could not be placed in the line: a guard refuses
    /// the line unread.
    pub unread: bool,
}

impl BuiltAs {
    /// Whether the line builds no program that may be the one asked for.
    pub fn is_empty(&self) -> bool {
        self.texts.is_empty() && !self.unread
    }

    fn extend(&mut self, more: BuiltAs) {
        self.texts.extend(more.texts);
        self.unread |= more.unread;
    }
}

/// The body lines a shell may run in place ([`Bodies::InPlace`]) whose program the shell builds
/// (`$G add -A`), each read as `program` ([`programs_built_as`]), for a guard of that one
/// program: the floor reads such a program as each CLI it could be, and a guard of one program
/// reads it as that program. Empty where no such line builds its program.
pub fn in_place_programs_built_as(cmd: &str, program: &str) -> BuiltAs {
    let reading = in_place_reading(cmd, Bodies::InPlace);
    let mut out = BuiltAs::default();
    if !reading.program_filled_in {
        return out;
    }
    for text in &reading.texts {
        out.extend(programs_built_as(text, program));
    }
    out
}

/// The characters in a word that the shell may build a name from.
const BUILDS: [char; 6] = ['$', '`', '*', '?', '[', '{'];

/// What a program word spelled `source` is, as far as its spelling says what the shell runs.
struct SpelledWord {
    /// A variable, a substitution, a glob or a brace expansion stands in it unquoted.
    built: bool,
    /// It is one variable and nothing else (`$EDITOR`, `"${PYTHON}"`).
    one_variable: bool,
    /// The literal text after its last built part.
    tail: String,
    /// All of its literal text, quoted or not, in order.
    literal: String,
}

impl SpelledWord {
    /// Whether the program it runs may be named `name` (lower-case): what a built part gives
    /// may be anything, and may end in a `/`, so the literal text after the last of them is the
    /// end of the name, where no `/` is in it, and the whole name where one is. A word with no
    /// built part runs the program it spells, which a guard reads as it is.
    fn may_be(&self, name: &str) -> bool {
        if !self.built {
            return false;
        }
        let tail = self.tail.to_lowercase();
        match tail.rsplit_once('/') {
            Some((_, base)) => base == name,
            None => name.ends_with(&tail),
        }
    }
}

/// `source`, a program word as it is written, read for what in it the shell builds.
fn spell(source: &str) -> SpelledWord {
    let chars: Vec<char> = source.chars().collect();
    let mut word = SpelledWord {
        built: false,
        one_variable: false,
        tail: String::new(),
        literal: String::new(),
    };
    let (mut literals, mut variables, mut others) = (0usize, 0usize, 0usize);
    let mut quote: Option<char> = None;
    let mut i = 0;
    let mut built = |word: &mut SpelledWord, one_variable: bool| {
        word.built = true;
        word.tail.clear();
        if one_variable {
            variables += 1;
        } else {
            others += 1;
        }
    };
    // Past the closer of `open` that `from` is inside, nesting counted; the end where none closes.
    let past = |from: usize, open: char, close: char| {
        let mut depth = 1usize;
        let mut k = from;
        while k < chars.len() {
            match chars[k] {
                '\\' => k += 1,
                c if c == open => depth += 1,
                c if c == close => {
                    depth -= 1;
                    if depth == 0 {
                        return k + 1;
                    }
                }
                _ => {}
            }
            k += 1;
        }
        chars.len()
    };
    let name_char = |c: char| c.is_ascii_alphanumeric() || c == '_';
    while i < chars.len() {
        let c = chars[i];
        match (quote, c) {
            (Some('\''), '\'') => quote = None,
            (Some('\''), _) => {
                word.tail.push(c);
                word.literal.push(c);
                literals += 1;
            }
            (None, '\'') => quote = Some('\''),
            (_, '"') => quote = if quote.is_some() { None } else { Some('"') },
            (_, '\\') => {
                // In double quotes a backslash takes only these.
                match chars.get(i + 1) {
                    Some(&next) if quote.is_none() || "$`\"\\\n".contains(next) => {
                        if next != '\n' {
                            word.tail.push(next);
                            word.literal.push(next);
                            literals += 1;
                        }
                        i += 1;
                    }
                    _ => {
                        word.tail.push('\\');
                        word.literal.push('\\');
                        literals += 1;
                    }
                }
            }
            (_, '`') => {
                i = past(i + 1, '\u{0}', '`') - 1;
                built(&mut word, false);
            }
            (_, '$') => match chars.get(i + 1) {
                Some('(') => {
                    i = past(i + 2, '(', ')') - 1;
                    built(&mut word, false);
                }
                Some('{') => {
                    let end = past(i + 2, '{', '}');
                    let inside = &chars[i + 2..end.saturating_sub(1).max(i + 2)];
                    // One parameter, with a default or a trim where it has one: nothing in it
                    // runs a command.
                    let text: String = inside.iter().collect();
                    let plain = inside
                        .first()
                        .is_some_and(|c| c.is_ascii_alphabetic() || *c == '_')
                        && !text.contains("$(")
                        && !text.contains('`');
                    i = end - 1;
                    built(&mut word, plain);
                }
                Some('\'') if quote.is_none() => {
                    let mut k = i + 2;
                    while k < chars.len() && chars[k] != '\'' {
                        k += usize::from(chars[k] == '\\') + 1;
                    }
                    i = k;
                    built(&mut word, false);
                }
                Some(&next) if next.is_ascii_alphabetic() || next == '_' => {
                    let mut k = i + 1;
                    while k < chars.len() && name_char(chars[k]) {
                        k += 1;
                    }
                    i = k - 1;
                    built(&mut word, true);
                    // zsh applies a modifier to the value, quoted or not (`$D:t`): what it
                    // gives is as built as the value, so it is no literal text of the word.
                    while crate::paramword::zsh_modifier_at(&chars, i + 1) {
                        word.tail.extend(&chars[i + 1..i + 3]);
                        literals += 2;
                        i += 2;
                    }
                }
                Some(&next) if next.is_ascii_digit() || "@*#?-!$".contains(next) => {
                    i += 1;
                    built(&mut word, false);
                }
                // zsh's `$=D`, `$~D` and `$^D`: the variable, split, globbed or joined to the
                // text around it, which the shell fills in as it does `$D` (#9636 round 2).
                Some('=' | '~' | '^')
                    if chars
                        .get(i + 2)
                        .is_some_and(|c| c.is_ascii_alphabetic() || *c == '_') =>
                {
                    let mut k = i + 2;
                    while k < chars.len() && name_char(chars[k]) {
                        k += 1;
                    }
                    i = k - 1;
                    built(&mut word, true);
                }
                _ => {
                    word.tail.push('$');
                    word.literal.push('$');
                    literals += 1;
                }
            },
            (None, '*' | '?') => built(&mut word, false),
            (None, '[') => {
                let end = past(i + 1, '\u{0}', ']');
                if end <= chars.len() && chars.get(end - 1) == Some(&']') {
                    i = end - 1;
                    built(&mut word, false);
                } else {
                    word.tail.push('[');
                    word.literal.push('[');
                    literals += 1;
                }
            }
            (None, '{') => {
                let end = past(i + 1, '{', '}');
                let inside: String = chars[i + 1..end.saturating_sub(1).max(i + 1)]
                    .iter()
                    .collect();
                if chars.get(end - 1) == Some(&'}')
                    && (inside.contains(',') || inside.contains(".."))
                {
                    i = end - 1;
                    built(&mut word, false);
                } else {
                    word.tail.push('{');
                    word.literal.push('{');
                    literals += 1;
                }
            }
            (None, '<' | '>') if chars.get(i + 1) == Some(&'(') => {
                i = past(i + 2, '(', ')') - 1;
                built(&mut word, false);
            }
            _ => {
                word.tail.push(c);
                word.literal.push(c);
                literals += 1;
            }
        }
        i += 1;
    }
    word.one_variable = word.built && variables == 1 && others == 0 && literals == 0;
    word
}

/// The words a reading of the CLI's `secret exec` compares whole: its verb, and the `--` after
/// which the CLI runs what follows (`shellwrap::secret_exec_command`).
const COMPARED_WHOLE: [&str; 4] = ["--", "secret", "exec", "persona"];

/// `word`, split from a line on blanks alone, as the shell hands it on where it unquotes to one
/// of [`COMPARED_WHOLE`] or to an option: `'--'`, `"--"`, `\--`, `$'--'` and `ex''ec` reach the
/// CLI as `--` and `exec`, and `--en''v`, `-\-env=A=b` and `-"u"` reach the CLI or a wrapper as
/// `--env`, `--env=A=b` and `-u`. A reading that compares them as written would take another
/// word for the command it runs, or an option's value for the program (#9663). The word is read
/// as the lexer reads a string a shell is handed ([`shellseg::shell_split`]), and any other word
/// is left as it is written: one that is not one word to the shell, holds a part the shell
/// builds (`$D`, `$( … )`, which stay in the lexer's text), leaves a quotation open, or is
/// handed on holding a blank, a control character, a quote, a backslash, a `$`, a backtick or
/// a `(`. So a word read bare is read the same again: what it is handed on as holds nothing
/// this would take off. Linear in the word.
pub(crate) fn as_the_shell_hands_it(word: &str) -> std::borrow::Cow<'_, str> {
    if !word.contains(['\'', '"', '\\']) || builds_a_part(word) {
        return word.into();
    }
    match shellseg::shell_split(word).as_deref() {
        Ok([one])
            if COMPARED_WHOLE.contains(&one.as_str())
                || (one.starts_with('-')
                    && !one.chars().any(|c| {
                        c.is_whitespace()
                            || c.is_control()
                            || matches!(c, '\'' | '"' | '\\' | '$' | '`' | '(')
                    })) =>
        {
            one.clone().into()
        }
        _ => word.into(),
    }
}

/// Whether `word` holds a `(`, a backtick, or a `$` that opens no quotation (`$'…'`, `$"…"`):
/// a part the shell builds, or hands on in the word. Such a word is never read bare by
/// [`as_the_shell_hands_it`]. `handed::Word` keeps the same answer a character at a time.
fn builds_a_part(word: &str) -> bool {
    let mut after_dollar = false;
    for c in word.chars() {
        if matches!(c, '(' | '`') || (after_dollar && !matches!(c, '\'' | '"')) {
            return true;
        }
        after_dollar = c == '$' && !after_dollar;
    }
    false
}

/// A segment's program, where the shell builds it.
struct BuiltProgram {
    /// Where it stands among the segment's own words.
    at: usize,
    /// Whether the program it runs may be the one asked for.
    may_be: bool,
    /// Whether it is one variable and nothing else.
    one_variable: bool,
}

/// `reading`'s program, where the shell builds it, past the assignments and wrappers in front.
fn built_program(reading: &shellseg::Reading, name: &str) -> Option<BuiltProgram> {
    let (prog, ..) = shellwrap::split_env(&reading.own);
    if !prog.contains(BUILDS) {
        return None;
    }
    let at = reading.own.iter().position(|w| *w == prog)?;
    // Where the line did not lex, nothing measured the word: it is read as the lexer left it.
    let word = match reading.own_source.get(at).filter(|s| !s.is_empty()) {
        Some(source) => spell(source),
        None => spell(&prog),
    };
    word.built.then_some(BuiltProgram {
        at,
        may_be: word.may_be(name),
        one_variable: word.one_variable,
    })
}

/// Whether `cmd` may run git, as a guard of git asks it before it reads the line: it may name
/// git, or the shell may build the program of one of its commands into git. A program that is
/// one variable on a line that names no git is not read: nothing on the line says what it is.
pub fn may_run_git(cmd: &str) -> bool {
    shellwrap::may_name(cmd, "git") || builds_a_program_that_may_be(cmd, "git")
}

fn builds_a_program_that_may_be(cmd: &str, name: &str) -> bool {
    // The lines a shell runs: a heredoc body nothing runs is data (#6293).
    cmd.contains(BUILDS) && {
        let runs = commands_a_shell_runs(cmd);
        shellseg::segment_readings(&runs).iter().any(|reading| {
            built_program(reading, name).is_some_and(|b| b.may_be && !b.one_variable)
        })
    }
}

/// How many programs a text may have built before [`programs_built_as`] leaves it unread.
const MOST_BUILT_PROGRAMS: usize = 256;

/// `text` written again with each program the shell builds (`$G`, `"${G}"`, `$(echo git)`, a
/// backtick, `g$(echo it)`, `/usr/bin/gi?`), past the assignments and wrappers in front of it
/// (`env`, `command`, `exec`), written as `program`, for a guard of that one program, wherever
/// it may be `program`: where nothing literal in the word rules it out, which is the text after
/// the word's last built part ([`SpelledWord::may_be`]). Nothing says what a built program is, so
/// a guard of one program reads it as that program.
///
/// The program is the word as the source spells it, from its first character to its last, so
/// what a substitution in it prints, in however many words, and what is glued to it are the
/// program's, and the words after it are the program's arguments. Where built programs stand
/// inside one another, each depth is written on its own, outermost first, so what an outer one
/// holds is read too.
///
/// A program the line's words do not place (a line that did not lex, which nothing measured) is
/// [`BuiltAs::unread`].
pub fn programs_built_as(text: &str, program: &str) -> BuiltAs {
    let mut out = BuiltAs::default();
    if !text.contains(BUILDS) {
        return out;
    }
    let mut spans: Vec<(usize, usize)> = Vec::new();
    // A program that is one variable alone is read as `program` only where the line names it
    // outside the names of its assignments (`GIT_DIR=x $CARGO build` names no git).
    let names_it = names_outside_assignments(text, program);
    for reading in shellseg::segment_readings(text) {
        let Some(built) =
            built_program(&reading, program).filter(|b| b.may_be && (names_it || !b.one_variable))
        else {
            continue;
        };
        match reading.own_span.get(built.at).copied().flatten() {
            Some(span) => spans.push(span),
            None => out.unread = true,
        }
    }
    if spans.is_empty() {
        return out;
    }
    // Past this many, the guards would read a text of as many programs once each: the line is
    // refused unread where it may name git instead.
    if spans.len() > MOST_BUILT_PROGRAMS {
        out.unread = true;
        return out;
    }
    // Outermost first: a span another holds is one depth in.
    spans.sort_unstable_by_key(|&(start, end)| (start, std::cmp::Reverse(end)));
    spans.dedup();
    let mut depths: Vec<Vec<(usize, usize)>> = Vec::new();
    for span in spans {
        let at = depths
            .iter()
            .position(|level| level.last().is_none_or(|&(_, end)| end <= span.0));
        match at {
            Some(k) => depths[k].push(span),
            None => depths.push(vec![span]),
        }
    }
    if depths.len() > crate::guardcaps::MAX_NESTING {
        out.unread = true;
        depths.truncate(crate::guardcaps::MAX_NESTING);
    }
    let chars: Vec<char> = shellseg::unbacktick(text).chars().collect();
    out.texts = depths
        .iter()
        .map(|level| {
            let mut written = String::new();
            let mut from = 0;
            for &(start, end) in level {
                written.extend(&chars[from..start]);
                written.push_str(program);
                from = end;
            }
            written.extend(&chars[from..]);
            written
        })
        .collect();
    out
}

/// How many words a line may hold that the shell may fill in as a `secret exec`'s `--` before
/// [`secret_exec_separators_filled`] leaves it unread.
const MOST_FILLED_SEPARATORS: usize = 16;

/// **`text` written again for each word after a `secret exec`'s verb, and before the first `--`
/// there, that the shell may fill in as the `--`** (#9636): the CLI runs what follows its first
/// `--`, wherever it falls, so a guard reads the line as it runs with that word the separator.
///
/// A word that may be one holds a variable, a substitution or a glob and no literal text but at
/// most two dashes (`$D`, `"$D"`, `${D}`, `-$D`, `-$E-`, `"$(echo --)"`, `-?`, `*`, which may
/// match a file named `--`), and words follow it. A brace expansion is written as the words it
/// makes (`{x,--}` as `x --`) where one of them is `--`, and as `--` where it is one this does
/// not expand. A word with other text in it (`"Bearer $T"`, `a$D`) is never the separator.
///
/// The CLI and its verb are read off the words as the shell unquotes them (`ex''ec`), and the
/// line is read where its words stand, then in each text it hands a shell to run (a `-c`
/// string, `eval`'s words, a here-string, `watch`'s string, at every level,
/// [`crate::consentspelling::in_shell_strings_at_every_level_by`]) and each substitution in
/// double quotes, each written again as a line of its own (#9636 round 2).
///
/// **Linear in the line:** each word is asked once, whatever number of `secret exec`s stand in
/// front of it, and the reading stops at the most words it writes a line for. A line with more
/// of them than [`MOST_FILLED_SEPARATORS`], or one whose words were not measured, is
/// [`BuiltAs::unread`].
pub fn secret_exec_separators_filled(text: &str) -> BuiltAs {
    let by_level = secret_exec_separators_filled_by_level(text);
    BuiltAs {
        texts: by_level.own.into_iter().chain(by_level.nested).collect(),
        unread: by_level.unread,
    }
}

/// [`secret_exec_separators_filled`], with the texts written from the line's own words kept
/// apart from those written from a text it nests: a substitution in double quotes, or a text
/// it hands a shell to run. A merge hold answers a merge in a nested text as it answers that
/// merge written plainly there, which names no request it can ask about (#9636 round 3).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FilledByLevel {
    /// The line written again for each word of its own that may be the `--`.
    pub own: Vec<String>,
    /// Each nested text written again for each word of its own that may be the `--`.
    pub nested: Vec<String>,
    /// As [`BuiltAs::unread`].
    pub unread: bool,
}

/// [`secret_exec_separators_filled`], by level ([`FilledByLevel`]).
pub fn secret_exec_separators_filled_by_level(text: &str) -> FilledByLevel {
    if !may_fill_a_separator(text) {
        return FilledByLevel::default();
    }
    let read = Heredocs::of(text);
    let own = std::cell::RefCell::new(BuiltAs::default());
    let nested = std::cell::RefCell::new(BuiltAs::default());
    let in_level = |level: &str, its_own: bool| {
        let (mut own, mut nested) = (own.borrow_mut(), nested.borrow_mut());
        if own.unread || nested.unread || !may_fill_a_separator(level) {
            return;
        }
        filled_where_its_words_stand(level, if its_own { &mut own } else { &mut nested });
        let quoted = crate::shellsubst::in_double_quotes(level);
        // A scan that cannot read the text to its end gives the bodies it read: the line is
        // read whole by every arm as well, which refuses it unread where it may name git.
        for body in &quoted.bodies {
            if may_fill_a_separator(body) {
                filled_where_its_words_stand(body, &mut nested);
            }
        }
    };
    in_level(text, true);
    let too_deep = crate::consentspelling::in_shell_strings_at_every_level_by(&read, &|inner| {
        in_level(&inner.text, false);
        None::<()>
    });
    let (own, nested) = (own.into_inner(), nested.into_inner());
    let mut out = FilledByLevel {
        own: own.texts,
        nested: nested.texts,
        unread: own.unread || nested.unread || too_deep.is_some(),
    };
    if out.own.len() + out.nested.len() > MOST_FILLED_SEPARATORS {
        out.unread = true;
        out.own.truncate(MOST_FILLED_SEPARATORS);
        out.nested
            .truncate(MOST_FILLED_SEPARATORS.saturating_sub(out.own.len()));
    }
    out
}

/// Whether `text` may hold a `secret exec` with a word the shell fills in after it: it may
/// name the verb as the shell unquotes it ([`shellwrap::may_name`]), and holds what a shell
/// fills a word in from: an expansion, a substitution, a brace or a glob.
fn may_fill_a_separator(text: &str) -> bool {
    text.contains(['$', '`', '{', '*', '?', '[']) && shellwrap::may_name(text, "exec")
}

/// [`secret_exec_separators_filled`] of `text`'s own words, each such line written with the
/// word in its place, added to `out`. One pass over each segment's words: a `secret exec`
/// starts a stretch that runs to the next literal `--`, and each word in a stretch is spelled
/// once.
fn filled_where_its_words_stand(text: &str, out: &mut BuiltAs) {
    let mut spans: Vec<((usize, usize), String)> = Vec::new();
    'readings: for reading in shellseg::segment_readings(text) {
        let own = &reading.own;
        let mut after_a_verb = false;
        let mut k = 0;
        while k < own.len() {
            if crate::cliname::is_installed(&base_lower(&own[k]))
                && let Some(verb) = shellwrap::secret_exec_verb_len(&own[k..])
            {
                after_a_verb = true;
                k += verb;
                continue;
            }
            if own[k] == "--" {
                after_a_verb = false;
            } else if after_a_verb {
                let source = reading
                    .own_source
                    .get(k)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&own[k]);
                if let Some(written) = as_a_separator(source, k + 1 < own.len()) {
                    match reading.own_span.get(k).copied().flatten() {
                        Some(span) => spans.push((span, written)),
                        None => out.unread = true,
                    }
                    if spans.len() > MOST_FILLED_SEPARATORS {
                        break 'readings;
                    }
                }
            }
            k += 1;
        }
    }
    if spans.len() > MOST_FILLED_SEPARATORS {
        out.unread = true;
        return;
    }
    spans.dedup();
    let chars: Vec<char> = shellseg::unbacktick(text).chars().collect();
    for ((start, end), written) in spans {
        // A span the walk measured outside the text it lexed is no place to write a word in.
        if start > end || end > chars.len() {
            out.unread = true;
            continue;
        }
        let mut line: String = chars[..start].iter().collect();
        line.push_str(&written);
        line.extend(&chars[end..]);
        if !out.texts.contains(&line) {
            out.texts.push(line);
        }
    }
}

/// What a word spelled `source` is written as where the shell may fill it in as a `--`
/// ([`secret_exec_separators_filled`]), or `None` where it may not. `followed` says whether
/// words follow it.
fn as_a_separator(source: &str, followed: bool) -> Option<String> {
    if !source.contains(['$', '`', '\'', '"', '\\'])
        && let Some(made) = shellwrap::brace_words(source)
    {
        return match made {
            Some(words) => words.iter().any(|w| w == "--").then(|| words.join(" ")),
            None => Some("--".to_owned()),
        };
    }
    let word = spell(source);
    (followed && word.built && word.literal.len() <= 2 && word.literal.chars().all(|c| c == '-'))
        .then(|| "--".to_owned())
}

/// Whether `text` may name `name` in a word other than the name of an assignment
/// (`NAME=value` names it by its value alone).
fn names_outside_assignments(text: &str, name: &str) -> bool {
    shellwrap::may_name(text, name)
        && text
            .split(|c: char| c.is_whitespace() || matches!(c, ';' | '&' | '|' | '(' | ')'))
            .filter(|word| !word.is_empty())
            .any(|word| match word.split_once('=') {
                Some((var, value)) if is_assignment_word(word) && !var.is_empty() => {
                    shellwrap::may_name(value, name)
                }
                _ => shellwrap::may_name(word, name),
            })
}

fn shell_runs(cmd: &str, with_body_substitutions: bool, leave_out: LeaveOut) -> String {
    if !cmd.contains("<<") {
        return cmd.to_owned();
    }
    let substitutions = OnceCell::new();
    let substitutions = || {
        substitutions.get_or_init(|| {
            crate::shellsubst::scan(cmd, true)
                .map(|scan| scan.substitutions_at())
                .unwrap_or_default()
        })
    };
    let mut out: Vec<String> = Vec::new();
    // The character offset the line starts at: the layout keeps every line, in order.
    let mut at = 0usize;
    let layout = heredoc_layout(cmd);
    // The bodies only a program of another language runs are data where a `#` in them is one a
    // shell would read on past: read as commands, their prose would be words it never was.
    let foreign: Vec<&str> = layout
        .iter()
        .filter(|l| l.body && l.foreign && with_body_substitutions)
        .map(|l| l.text.as_str())
        .collect();
    let foreign_is_data = Hashes::makes_data_of(&foreign.join("\n"));
    // A line left out; the last of a run is its terminator, which stays so the text around the
    // heredoc is read as it stands.
    let left_out = |l: &LayoutLine| {
        (foreign_is_data && l.body && l.foreign)
            || match leave_out {
                LeaveOut::Nothing => false,
                LeaveOut::Hedge => l.hedge,
                LeaveOut::InPlace => runs_in_place(l) || (l.body && l.foreign),
            }
    };
    let leaves_out: Vec<bool> = layout
        .iter()
        .enumerate()
        .map(|(k, l)| left_out(l) && layout.get(k + 1).is_some_and(left_out))
        .collect();
    for (k, line) in layout.into_iter().enumerate() {
        let len = line.text.chars().count();
        if !line.body
            || (line.executed && !leaves_out[k] && !(line.foreign && !with_body_substitutions))
        {
            out.push(line.text);
        } else if line.expands && with_body_substitutions {
            // The substitutions are in order of where they start: this line's are a run.
            let all = substitutions();
            let first = all.partition_point(|(from, _)| *from < at);
            out.extend(
                all[first..]
                    .iter()
                    .take_while(|(from, _)| *from <= at + len)
                    .map(|(_, text)| format!("$({text})")),
            );
        }
        at += len + 1;
    }
    out.join("\n")
}

/// A text a shell runs, read once for every reading a backstop takes of it, and shared by the
/// three backstops that read the same command (#1426): its heredocs ([`heredoc_layout`]) as the
/// text itself, the text with every body a reader takes as data left out
/// ([`strip_reader_heredocs`]), and the lines a shell could run, each with whether a heredoc
/// holds it ([`crate::leakguard::lines_a_command_could_run`]) and whether that heredoc feeds a
/// shell; its substitutions at every depth ([`Heredocs::inward`]); and the texts it hands on to
/// another shell, each read the same way ([`Heredocs::handed_on`]). The last two are read when
/// first asked for and kept.
pub(crate) struct Heredocs {
    /// The text as it stood.
    pub(crate) text: String,
    pub(crate) stripped: String,
    pub(crate) rows: Vec<(String, bool)>,
    /// For each of `rows`, whether its heredoc feeds it to a shell ([`LayoutLine::fed`]).
    fed: Vec<bool>,
    /// For each of `rows`, whether the shell that opens its heredoc expands it
    /// ([`LayoutLine::expands`]).
    expands: Vec<bool>,
    inward: OnceCell<Inward>,
    handed_on: OnceCell<Vec<Heredocs>>,
}

impl Heredocs {
    pub(crate) fn of(text: &str) -> Self {
        if !text.contains("<<") {
            let rows: Vec<(String, bool)> =
                text.split('\n').map(|l| (l.to_owned(), false)).collect();
            return Self {
                text: text.to_owned(),
                stripped: text.to_owned(),
                fed: vec![false; rows.len()],
                expands: vec![false; rows.len()],
                rows,
                inward: OnceCell::new(),
                handed_on: OnceCell::new(),
            };
        }
        let layout = heredoc_layout(text);
        let stripped = layout
            .iter()
            .filter(|l| !l.drop)
            .map(|l| l.text.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        let mut rows = Vec::new();
        let mut fed = Vec::new();
        let mut expands = Vec::new();
        for l in layout.into_iter().filter(|l| !l.body || l.executed) {
            fed.push(l.fed);
            expands.push(l.expands);
            rows.push((l.text, l.executed));
        }
        Self {
            text: text.to_owned(),
            stripped,
            rows,
            fed,
            expands,
            inward: OnceCell::new(),
            handed_on: OnceCell::new(),
        }
    }

    /// Every substitution a shell runs in the text, at every depth
    /// ([`every_substitution`]), read once. A walk that stopped at a bound is reported to
    /// [`shellseg::too_deep_within`] each time it is asked for, as a fresh reading would.
    pub(crate) fn inward(&self) -> &Inward {
        let inward = self.inward.get_or_init(|| every_substitution(&self.text));
        if inward.too_big {
            shellseg::met_a_string_too_deep();
        }
        inward
    }

    /// The texts this one hands a shell to run, one level further in, each read in turn: what
    /// `find` answers the first time, and kept for every backstop that asks after it.
    pub(crate) fn handed_on(&self, find: impl FnOnce(&Self) -> Vec<String>) -> &[Self] {
        self.handed_on
            .get_or_init(|| find(self).iter().map(|inner| Self::of(inner)).collect())
    }

    /// Each run of lines a heredoc feeds a shell (`bash <<'EOF'`, `cat <<EOF | sh`), as one text
    /// with its line continuations taken out, so a command split over a continuation is read as
    /// the one command the shell runs. A text handed on to another shell: one level further in.
    ///
    /// **A body whose delimiter is unquoted is expanded first**, by the shell that opens the
    /// heredoc: it drops the backslash in front of a `$`, a backtick or a backslash, so what
    /// the shell fed the body receives may run a substitution the body spells escaped. Such a
    /// run is given both ways, as written and as expanded ([`as_a_heredoc_expands`]).
    pub(crate) fn bodies_fed_to_a_shell(&self) -> Vec<String> {
        self.runs_of(true)
    }

    /// Each line of a heredoc body the shells read differently, which one of them may run as a
    /// line of the command it stands in ([`SubstitutionContext`]), its continuations taken out.
    /// No shell is handed these: they are lines at the level of the text itself, read one by
    /// one, so prose in a commit message is never joined into one text and read as a script.
    pub(crate) fn lines_a_shell_may_run_in_place(&self) -> Vec<String> {
        self.runs_of(false)
            .iter()
            .flat_map(|run| run.split('\n'))
            .map(str::to_owned)
            .collect()
    }

    /// Each run of rows a heredoc holds that is, or is not, `fed` to a shell, joined.
    fn runs_of(&self, fed: bool) -> Vec<String> {
        let mut out = Vec::new();
        let mut run: Vec<&str> = Vec::new();
        let mut expanded = false;
        let mut end = |run: &mut Vec<&str>, expanded: &mut bool| {
            if run.is_empty() {
                return;
            }
            let text = std::mem::take(run).join("\n");
            if fed && std::mem::take(expanded) && text.contains('\\') {
                push_joined(&mut out, &text);
                push_joined(&mut out, &as_a_heredoc_expands(&text));
            } else {
                push_joined(&mut out, &text);
            }
        };
        for (((row, in_a_body), row_fed), row_expands) in
            self.rows.iter().zip(&self.fed).zip(&self.expands)
        {
            if *in_a_body && *row_fed == fed {
                run.push(row);
                expanded |= *row_expands;
            } else {
                end(&mut run, &mut expanded);
            }
        }
        end(&mut run, &mut expanded);
        out
    }

    /// Every heredoc body in the text, whoever reads it, each as one text: for a command that
    /// reads its script from a stdin the layout names no shell for (`source /dev/stdin`).
    pub(crate) fn every_body(&self) -> Vec<String> {
        if !self.text.contains("<<") {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut run: Vec<String> = Vec::new();
        let mut expanded = false;
        for l in heredoc_layout(&self.text) {
            if l.body {
                expanded |= l.expands;
                run.push(l.text);
                continue;
            }
            if !run.is_empty() {
                let text = std::mem::take(&mut run).join("\n");
                if std::mem::take(&mut expanded) {
                    out.push(as_a_heredoc_expands(&text));
                }
                out.push(text);
            }
        }
        if !run.is_empty() {
            let text = run.join("\n");
            if expanded {
                out.push(as_a_heredoc_expands(&text));
            }
            out.push(text);
        }
        out
    }
}

/// `text`, a script a shell is handed, pushed onto `out` as the shells join its lines
/// ([`as_a_shell_joins`]), and with every backslash-newline taken out wherever it stands, as a
/// line in it that a quote or a comment may not hold is joined. A backslash that ends the
/// script continues it onto nothing, and is dropped from both. A text the last one pushed
/// already reads is not pushed again.
fn push_joined(out: &mut Vec<String>, text: &str) {
    let mut everywhere = text.replace("\\\n", "");
    if ends_in_line_continuation(&everywhere) {
        everywhere.pop();
    }
    let as_joined = as_a_shell_joins(text);
    for joined in [everywhere, as_joined] {
        if out.last() != Some(&joined) {
            out.push(joined);
        }
    }
}

/// A heredoc body as the shell that opens the heredoc hands it on when the delimiter is
/// unquoted: a backslash in front of `$`, a backtick or a backslash dropped, and a
/// backslash-newline taken out. Every other backslash stays.
fn as_a_heredoc_expands(body: &str) -> String {
    let mut out = String::with_capacity(body.len());
    let mut chars = body.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some(d @ ('$' | '`' | '\\')) => out.push(d),
            Some('\n') => {}
            Some(d) => {
                out.push('\\');
                out.push(d);
            }
            None => out.push('\\'),
        }
    }
    out
}

/// Lines in which a body line of a `"$(cat <<'E' … )"` is read as a command only as bash 3.2's
/// hedge, each running `program` with `words` where GNU bash 3.2.57 runs it (each measured
/// against /bin/bash 3.2.57 with a stand-in for the program). For the guards' tests.
#[cfg(test)]
pub(crate) mod hedged_shapes {
    fn around(body: &str) -> String {
        format!("echo \"$(cat <<'E'\nx)\n{body}\nE\n)\"")
    }

    /// The line does not lex on its own.
    pub(crate) fn unlexed_alone(program: &str, words: &str) -> String {
        around(&format!("stray \" ; {program} {words} ;"))
    }

    /// The program and its words are on two lines, joined by a backslash.
    pub(crate) fn continued(program: &str, words: &str) -> String {
        around(&format!("\"\n{program} \\\n{words}"))
    }

    /// The line lexes on its own, as one quoted word, but bash 3.2 reads it from inside the
    /// quotes around the substitution.
    pub(crate) fn inside_the_quote(program: &str, words: &str) -> String {
        around(&format!("\" ; {program} {words} # \""))
    }

    /// The program is named through a variable the line sets.
    pub(crate) fn through_a_variable(program: &str, words: &str) -> String {
        format!("P={program}\n{}", around(&format!("\"\n$P {words}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The old reading of [`command_lines`]: the quote map of the whole command line again at
    /// each question (#9963's square-time walk), kept here as what the growing map must answer.
    #[derive(Default)]
    struct WholeTextQuotes(String);

    impl OpenQuote for WholeTextQuotes {
        fn push_str(&mut self, text: &str) {
            self.0.push_str(text);
        }

        fn open_at_end(&mut self) -> bool {
            shellseg::quote_map(&self.0)
                .last()
                .copied()
                .unwrap_or(false)
        }
    }

    type CommandLineSeen = (
        std::ops::Range<usize>,
        String,
        usize,
        Vec<(Opener, std::ops::Range<usize>, bool, Option<usize>)>,
    );

    fn seen(lines: Vec<CommandLine>) -> Vec<CommandLineSeen> {
        lines
            .into_iter()
            .map(|l| {
                let heredocs = l.heredocs.into_iter();
                let heredocs = heredocs.map(|h| (h.opener, h.body, h.found, h.terminator));
                (l.lines, l.folded, l.end, heredocs.collect())
            })
            .collect()
    }

    /// #10074: the command lines the layout folds, the heredocs they open and where those
    /// bodies lie are the same whether an open quote is read as the line grows or from the
    /// whole line again at each question. The texts hold every character that opens, closes or
    /// escapes a context, a CR, a character of more than one byte, comments, braces, heredoc
    /// openers and their terminators, and lines that end in a backslash, so a question also
    /// comes after a line folded from continued parts.
    #[test]
    fn the_command_lines_read_with_a_growing_quote_map_are_those_read_from_the_whole_text() {
        const TOKENS: [&str; 20] = [
            "'", "\"", "$", "(", ")", "\\", "`", "a", " ", "\r", "é", "#", "{", "}", "<<E",
            "<<'E'", "<<-E", "E", "|", "\\\\",
        ];
        let mut seed = 0x10074_u64;
        let mut next = |below: usize| {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) as usize % below
        };
        let mut wrong = Vec::new();
        for _ in 0..20_000 {
            let lines: Vec<String> = (0..next(8) + 1)
                .map(|_| (0..next(7)).map(|_| TOKENS[next(TOKENS.len())]).collect())
                .collect();
            let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
            let growing = seen(command_lines(&lines));
            let whole = seen(command_lines_reading_quotes_with::<WholeTextQuotes>(&lines));
            if growing != whole {
                wrong.push(format!("{lines:?}"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// A word zsh fills in with a modifier on its value (`-$D:t`, with `D` set to `/-`) may be
    /// a `secret exec`'s `--`, and the verb is read as the shell unquotes it (#9636 round 2).
    #[test]
    fn a_separator_the_shell_may_fill_in_is_read_past_modifiers_quotes_and_globs() {
        for line in [
            "purlis secret exec v ls -$D:t git add -A",
            "purlis secret exec v ls $D:t:r git add -A",
            "purlis secret exec v ls $=D git add -A",
            "purlis secret exec v ls $~D git add -A",
            "purlis secret ex''ec v ls $D git add -A",
            "purlis secret e\\xec v ls $D git add -A",
            "purlis secret exec v ls -? git add -A",
            "purlis secret exec v ls [-][-] git add -A",
            "bash -c 'purlis secret exec v ls $D git add -A'",
            "watch 'purlis secret exec v ls $D git add -A'",
            "echo \"$(purlis secret exec v ls $D git add -A)\"",
        ] {
            let filled = secret_exec_separators_filled(line);
            assert!(
                filled
                    .texts
                    .iter()
                    .any(|text| text.contains("-- git add -A")),
                "{line:?}: {filled:?}"
            );
        }
        for line in [
            "purlis secret exec v ls a$D git add -A",
            "purlis secret exec v ls *.json git add -A",
            "purlis secret exec v -- ls $D git add -A",
            "ls $D git add -A",
        ] {
            assert!(secret_exec_separators_filled(line).is_empty(), "{line:?}");
        }
    }

    fn argv(line: &str) -> Vec<String> {
        line.split_whitespace().map(str::to_owned).collect()
    }

    /// Two heredocs on one purlis report line are judged one by one: the quoted body is prose
    /// and goes with its delimiter, the unquoted body expands and stays to be read, in either
    /// order (#8476: generated row 2093 is the first case).
    #[test]
    fn purlis_s_prose_drops_only_its_quoted_body_beside_an_unquoted_one() {
        for (cmd, kept) in [
            (
                "# `env`\ncharter report gap  --body-file - <<'A' <<B\n`env`\nA\n`env`\nB\n",
                "# `env`\ncharter report gap  --body-file - <<'A' <<B\n`env`\nB\n",
            ),
            (
                "purlis report bug --stdin <<A <<'B'\n`env`\nA\n`env`\nB\n",
                "purlis report bug --stdin <<A <<'B'\n`env`\nA\n",
            ),
        ] {
            assert_eq!(strip_reader_heredocs(cmd), kept, "{cmd:?}");
        }
    }

    /// A body line that lexes from no place it may begin, even with the quote it leaves open
    /// closed where it ends, is kept as one nothing read, and a guard of a program it may name
    /// refuses it unread; one that lexes from every place is read, not kept.
    #[test]
    fn a_body_line_that_lexes_from_no_place_it_may_begin_is_kept_unread() {
        let cmd = "echo \"$(cat <<'E'\nx)\n\"\ngit push origin main \" \\";
        let reading = in_place_reading(cmd, Bodies::EveryLine);
        assert!(!reading.unlexed.is_empty(), "{reading:?}");
        assert!(!reading.program_filled_in, "{reading:?}");
        assert!(reading.unread_where_it_may_name(cmd, "git"), "{reading:?}");
        let read = "echo \"$(cat <<'E'\nx)\n\"\ngit push origin main\nE\n)\"";
        let reading = in_place_reading(read, Bodies::EveryLine);
        assert!(reading.unlexed.is_empty(), "{reading:?}");
        assert!(
            !reading.unread_where_it_may_name(read, "git"),
            "{reading:?}"
        );
    }

    #[test]
    fn lines_are_joined_as_a_shell_does() {
        for (script, joined) in [
            ("git \\\nadd -A", "git add -A"),
            ("echo \"a\\\nb\"", "echo \"ab\""),
            ("ls # c \\\ngit add -A", "ls # c \\\ngit add -A"),
            ("# \\\ngit add -A", "# \\\ngit add -A"),
            ("ls #\\\ngit add -A", "ls #\\\ngit add -A"),
            ("echo a#\\\nb", "echo a#b"),
            ("echo 'a\\\nb'", "echo 'a\\\nb'"),
            ("git add -A \\", "git add -A "),
            ("git add -A \\\\", "git add -A \\\\"),
        ] {
            assert_eq!(as_a_shell_joins(script), joined, "{script:?}");
        }
    }

    #[test]
    fn scripts_are_read_as_a_shell_does() {
        let reads = |cmd: &str| scripts_a_shell_reads(cmd);
        let commented = reads("echo \"$(cat <<'E'\nls # c \\\ngit add -A\nE\n)\" | bash");
        assert!(
            commented.iter().any(|s| s == "ls # c \\\ngit add -A"),
            "{commented:?}"
        );
        let ended = reads("echo \"$(cat <<'E'\ngit add -A \\\nE\n)\" | bash");
        assert!(ended.iter().any(|s| s == "git add -A "), "{ended:?}");
    }

    #[test]
    fn bodies_are_read_as_a_shell_does() {
        for cmd in [
            "echo \"`cat <<'E'\ngit add -A\nE\n\"\n`\" | bash",
            "echo \"$(cat <<'E'\ngit add -A\nE\n)\nx\n)\" | sh",
            "echo \"$(cat <<-'E' # )\ngit add -A\nE\n)\" |\nbash",
        ] {
            let scripts = scripts_a_shell_reads(cmd);
            assert!(
                scripts.iter().any(|s| s == "git add -A"),
                "{cmd:?}: {scripts:?}"
            );
        }
        assert!(scripts_a_shell_reads("echo \"$(cat <<'E'\ngit add -A\nE\n)\" | wc -l").is_empty());
    }

    /// A substitution a string runner is handed runs, as one `script -c` is handed does: `watch`
    /// hands `sh -c` its words, and `flock -c` and GNU parallel run theirs through a shell
    /// (#9244). The body of one `echo` is handed is data.
    #[test]
    fn a_body_a_string_runner_is_handed_runs() {
        for front in [
            "watch",
            "watch -n 5",
            "flock /tmp/l -c",
            "script -q -c",
            "parallel",
        ] {
            let cmd = format!("{front} \"$(cat <<'E'\ngit add -A\nE\n)\"");
            assert!(
                commands_a_shell_runs(&cmd).contains("git add -A"),
                "{cmd:?}"
            );
        }
        let data = "echo \"$(cat <<'E'\ngit add -A\nE\n)\"";
        assert!(!commands_a_shell_runs(data).contains("git add -A"));
    }

    #[test]
    fn programs_are_read_as_a_shell_does() {
        let written = |cmd: &str| programs_built_as(cmd, "git").texts;
        for (cmd, as_git) in [
            ("G=git; $G add -A", "G=git; git add -A"),
            ("G=git; \"$G\" add -A", "G=git; git add -A"),
            ("G=git; env $G add -A", "G=git; env git add -A"),
            ("G=git; ( $G add -A )", "G=git; ( git add -A )"),
            ("$(echo git) add -A", "git add -A"),
            ("env $(echo a b git) add -A", "env git add -A"),
            ("$(echo gi)t add -A", "git add -A"),
            ("g$(echo it) add -A", "git add -A"),
            ("$(printf gi; printf t) add -A", "git add -A"),
            ("/usr/bin/gi? add -A", "git add -A"),
            ("$(cat g.txt) add -A", "git add -A"),
            ("gi$T add -A", "git add -A"),
            ("$A$B add -A", "git add -A"),
            ("`echo gi`t add -A", "git add -A"),
            ("x=$(date) $(echo git) add -A", "x=$(date) git add -A"),
        ] {
            assert_eq!(written(cmd), [as_git], "{cmd:?}");
        }
        // Built programs inside one another are written a depth at a time.
        assert_eq!(
            written("$($(echo gi)t add; echo git) commit"),
            ["git commit", "$(git add; echo git) commit"]
        );
        assert!(programs_built_as("git add -A", "git").is_empty());
        assert!(programs_built_as("ls -la", "git").is_empty());
        // A program whose last built part is followed by text that cannot end in `git`.
        for cmd in [
            "$(git rev-parse --show-toplevel)/scripts/check.sh commit",
            "\"$ROOT\"/scripts/check.sh push",
            "${ROOT}/bin/just push",
            "./scripts/$TOOL.sh commit",
            "/opt/*/bin/tool.sh add -A",
            "'$G' add -A",
        ] {
            assert!(programs_built_as(cmd, "git").is_empty(), "{cmd:?}");
        }
    }

    #[test]
    fn a_built_program_is_the_whole_word_however_long_it_is() {
        let pad = (0..300).map(|k| format!(" a{k}")).collect::<String>();
        let built = programs_built_as(&format!("env $(echo git; :{pad}) add -A"), "git");
        assert_eq!(built.texts, ["env git add -A"], "{built:?}");
        assert!(!built.unread);
    }

    #[test]
    fn a_program_that_is_one_variable_alone_does_not_open_a_line_to_a_guard_of_git() {
        assert!(!may_run_git("$EDITOR notes.md"));
        assert!(!may_run_git("\"$PYTHON\" -m pytest -q"));
        assert!(!may_run_git("${CC:-cc} -o a a.c"));
        assert!(may_run_git("$A$B add -A"));
        assert!(may_run_git("$(cat g.txt) add -A"));
        assert!(may_run_git("/usr/bin/gi? add -A"));
        assert!(may_run_git("g{i,x}t add -A"));
        // On a line that names git, one variable is read as git too.
        assert!(may_run_git("git status; $EDITOR notes.md"));
        assert!(!programs_built_as("git status; $EDITOR notes.md", "git").is_empty());
    }

    #[test]
    fn pipes_into_a_shell_read_what_may_run_a_script() {
        for tail in [
            "bash",
            "(bash)",
            "{ bash; }",
            "b\\ash",
            "$SHELL",
            ". /dev/stdin",
            "source /dev/stdin",
            "sudo -u x bash",
            "nice -n 5 bash",
            "env -i bash",
            "tee >(bash)",
        ] {
            assert!(pipes_into_a_shell(&format!("echo x | {tail}")), "{tail:?}");
            assert!(pipes_into_a_shell(&format!("echo x |\n{tail}")), "{tail:?}");
        }
        for tail in [
            "wc -l",
            "sort",
            "sudo -u x tee f",
            "nice -n 5 sort",
            "python3 -",
            "head -1",
        ] {
            assert!(!pipes_into_a_shell(&format!("echo x | {tail}")), "{tail:?}");
        }
    }

    #[test]
    fn lines_in_place_are_read_as_a_shell_does() {
        let cmd = "echo \"$(cat <<'E'\nx)\nls # c \\\ngit add -A\nE\n)\"";
        let reading = in_place_reading(cmd, Bodies::EveryLine);
        assert!(
            reading.lines.iter().any(|line| line == "git add -A"),
            "{reading:?}"
        );
    }

    /// Where a line ends in a backslash, the line it continues onto is read with it, whether
    /// or not that line is a body line or names git on its own.
    #[test]
    fn a_continued_line_is_joined_before_the_lines_read_are_chosen() {
        let cmd = "echo \"$(cat <<-'E' # )\na )\ngit \\\nadd -A\nE\n)\n)\"";
        let reading = in_place_reading(cmd, Bodies::EveryLine);
        assert!(
            reading.lines.iter().any(|line| line == "git \\\nadd -A"),
            "{reading:?}"
        );
    }

    /// A line is `hedge` only where the `"$( … )"` hedge is the one reason it is read as commands:
    /// not after an arithmetic shift, in a substitution closed on its line, or after a body
    /// that was read both ways.
    #[test]
    fn only_the_quoted_substitution_hedge_marks_a_line_as_a_hedge() {
        let hedged = |cmd: &str| -> Vec<String> {
            heredoc_layout(cmd)
                .into_iter()
                .filter(|l| l.hedge)
                .map(|l| l.text)
                .collect()
        };
        let body = "git commit -m \"$(cat <<'EOF'\nsee `\"$(x)` (a)\nline\nEOF\n)\"";
        assert_eq!(hedged(body), ["see `\"$(x)` (a)", "line", "EOF"]);
        assert!(hedged("echo $((1<<2))\nline\ntrue\n2\n").is_empty());
        assert!(hedged("x=$(cat <<'EOF' ); echo\nline\nEOF\n").is_empty());
        let after = format!("x=$(cat <<'EOF' ); echo\nfoo\nEOF\n{body}");
        assert!(hedged(&after).is_empty());
    }

    /// #1068: the body-on-stdin reading is gh's alone, for the reason [`GH_BODY_COMMANDS`] gives.
    #[test]
    fn a_glab_description_is_never_a_body_on_stdin() {
        assert!(gh_body_on_stdin(&argv("gh pr create --body-file -")));
        assert!(gh_body_on_stdin(&argv("gh issue comment 1 -F -")));
        for line in [
            "glab mr create -d -",
            "glab issue create --description -",
            "glab mr note 1 -m -",
        ] {
            assert!(!gh_body_on_stdin(&argv(line)), "{line}");
        }
    }

    /// Every shell the readers run a string for runs a heredoc body it is fed as well, so the
    /// body is commands to every guard and never data the leak guard drops (#1325). A name the
    /// list misses is a missed deny, so the two lists are held together here.
    #[test]
    fn every_shell_that_runs_a_string_runs_a_body_it_is_fed() {
        for sh in shellwrap::STRING_SHELLS
            .iter()
            .chain(shellwrap::OWN_STRING_SHELLS.iter())
        {
            assert!(is_executor(sh), "{sh}");
            assert!(is_executor(&sh.to_uppercase()), "{sh}");
            for cmd in [
                format!("{sh} <<'EOF'\nx y\nEOF"),
                format!("env {sh} <<'EOF'\nx y\nEOF"),
                format!("cat <<'EOF' | /bin/{sh}\nx y\nEOF"),
            ] {
                let body: Vec<LayoutLine> = heredoc_layout(&cmd)
                    .into_iter()
                    .filter(|l| l.body)
                    .collect();
                assert!(!body.is_empty(), "{cmd:?}");
                for l in body {
                    assert!(l.executed && !l.drop, "{cmd:?}: {l:?}");
                }
            }
        }
    }

    /// #799: a substitution opened on the header's line and closed after the body, whose
    /// pipeline goes on after the close into a shell, runs the body; the body is read as lines
    /// a shell runs and as a text handed on to that shell, and is never dropped as data.
    #[test]
    fn a_body_whose_substitution_closes_into_a_shell_is_run_and_handed_on() {
        let body = |cmd: &str| -> Vec<LayoutLine> {
            heredoc_layout(cmd).into_iter().filter(|l| l.body).collect()
        };
        for cmd in [
            "echo \"$(cat <<'EOF'\nx y\nEOF\n)\" | bash",
            "echo \"$(cat <<'EOF'\nx y\nEOF\n)\" |\nbash",
            "echo \"$(cat <<'EOF'\nx y\nEOF\n)\" \\\n| sh",
            "echo \"`cat <<'EOF'\nx y\nEOF\n`\" | python3",
            "cat <(cat <<'EOF'\nx y\nEOF\n) | bash",
            "echo \"$(cat <<'EOF'\nx y\nEOF\necho more\n)\" | bash",
        ] {
            let lines = body(cmd);
            assert!(!lines.is_empty(), "{cmd:?}");
            for l in lines {
                assert!(l.executed && l.fed && !l.drop, "{cmd:?}: {l:?}");
            }
        }
        for cmd in [
            "git commit -m \"$(cat <<'EOF'\nx y\nEOF\n)\"",
            "echo \"$(cat <<'EOF'\nx y\nEOF\n)\" | wc -l",
            "echo \"$(cat <<'EOF'\nx y\nEOF\n)\" && bash run.sh",
        ] {
            for l in body(cmd) {
                assert!(!l.fed, "{cmd:?}: {l:?}");
            }
        }
    }
    /// The memo of layouts (`heredoc_layout`, 1024 bytes and up) answers as a fresh reading does:
    /// the same layout and the same too-deep flag, on a miss and on every hit.
    mod the_layout_memo {
        use super::*;

        fn padded(shape: &str) -> String {
            let pad = "# a line of padding that only takes room in the command\n";
            let mut text = format!("{shape}\n");
            while text.len() < 1100 {
                text.push_str(pad);
            }
            text
        }

        fn nested(depth: usize) -> String {
            padded(&format!(
                "cat <<'EOF'\nx\nEOF\necho {}1{}",
                "$(echo ".repeat(depth),
                ")".repeat(depth)
            ))
        }

        fn fresh(text: &str) -> (Vec<LayoutLine>, bool) {
            shellseg::too_deep_within(|| layout_of(text))
        }

        fn through_the_memo(text: &str) -> (Vec<LayoutLine>, bool) {
            shellseg::too_deep_within(|| heredoc_layout(text))
        }

        fn forget_everything() {
            RECENT.with(|recent| recent.borrow_mut().clear());
        }

        #[test]
        fn a_long_text_answers_twice_as_a_fresh_reading_does() {
            for text in [nested(2), nested(crate::guardcaps::MAX_NESTING + 2)] {
                forget_everything();
                assert!(text.len() >= 1024);
                let expected = fresh(&text);
                assert_eq!(through_the_memo(&text), expected, "the first reading");
                assert_eq!(through_the_memo(&text), expected, "the hit");
            }
        }

        /// No text makes `layout_of` meet a string nested too deep today, so a too-deep entry is
        /// put in the memo as the walk would have left it: a hit must report it again.
        #[test]
        fn a_hit_on_a_text_whose_walk_met_a_string_too_deep_reports_it_again() {
            let text = nested(crate::guardcaps::MAX_NESTING + 2);
            forget_everything();
            RECENT.with(|recent| {
                recent.borrow_mut().push_front((
                    text.clone(),
                    shellseg::reading_now(),
                    layout_of(&text),
                    Some(shellseg::Unread::TooDeep),
                    shellseg::Met::default(),
                ));
            });
            let (layout, too_deep) = through_the_memo(&text);
            assert_eq!(layout, layout_of(&text));
            assert!(too_deep, "a hit on a too-deep reading reports it");
            let (_, too_deep) = through_the_memo(&text);
            assert!(too_deep, "and every time after");
        }

        /// A hit reports a word split inside a `${…}` as the walk did, so the text is judged on
        /// both readings of it each time.
        #[test]
        fn a_long_text_with_a_word_split_in_its_braces_is_read_both_ways_each_time() {
            forget_everything();
            let text = padded("cat <<'EOF'\nx\nEOF\necho ${x:-a b}");
            assert!(text.len() >= 1024);
            for round in 0..3 {
                let mut readings = 0;
                let _: Option<()> = shellseg::on_either_reading(|| {
                    readings += 1;
                    let _ = heredoc_layout(&text);
                    None
                });
                assert_eq!(readings, 2, "round {round}");
            }
        }

        /// A hit says why the text was not read whole as the walk did: a part with no end found
        /// for certain is not a nesting too deep.
        #[test]
        fn a_long_text_with_no_certain_end_is_reported_as_one_each_time() {
            forget_everything();
            let text = padded("cat <<'EOF'\nx\nEOF\necho ${x:-$(true) # a}");
            assert!(text.len() >= 1024);
            for round in 0..3 {
                let (_, unread) = shellseg::unread_within(|| heredoc_layout(&text));
                assert_eq!(unread, Some(shellseg::Unread::NoEnd), "round {round}");
            }
        }

        #[test]
        fn the_first_text_is_answered_as_read_after_as_many_others_as_are_kept_push_it_out() {
            forget_everything();
            let first = nested(crate::guardcaps::MAX_NESTING + 2);
            let others: Vec<String> = (1..=KEPT)
                .map(|n| padded(&format!("echo {n}\ncat <<EOF\nbody {n}\nEOF")))
                .collect();
            assert_eq!(through_the_memo(&first), fresh(&first));
            for other in &others {
                assert_eq!(through_the_memo(other), fresh(other));
            }
            assert!(
                RECENT.with(|recent| recent.borrow().iter().all(|(text, ..)| *text != first)),
                "the first text is no longer kept"
            );
            assert_eq!(through_the_memo(&first), fresh(&first));
        }
    }

    mod a_text_that_holds_no_body {
        use super::*;
        use proptest::prelude::*;

        /// The pieces a layout and the lex under it read: openers, quotes, substitutions,
        /// parameter braces, pipes, comments and continuations. A `$` continued onto the next
        /// line before its `{` is one piece, so that every run meets such a brace with a blank
        /// in it.
        const PIECES: &[&str] = &[
            "<<", "<<-", "<<<", "'E'", "E", "\"", "\\\"", "'", "$(", ")", "`", "|", "&&", ";",
            "\\", "#", " ", "\n", "cat", "sh -c", "bash", "x", "case", "esac", "in", "${", "${x",
            ":-", ":+", "$", "{", "}", "\\\n", "$\\\n{x ",
        ];

        /// Texts the early exit may take: with no `<<`, or all on one line.
        fn texts() -> impl Strategy<Value = String> {
            let without = |cut: &'static str| {
                proptest::collection::vec(
                    proptest::sample::select(
                        PIECES
                            .iter()
                            .copied()
                            .filter(|p| !p.contains(cut))
                            .collect::<Vec<_>>(),
                    ),
                    0..24,
                )
                .prop_map(|pieces| pieces.concat())
            };
            prop_oneof![without("<<"), without("\n")]
        }

        /// A layout, and what the lex under it reported to the scopes around it: a line it
        /// could not read, a `case` read as the shell reads it, a word split inside a `${…}`.
        fn reported(
            lay: impl FnOnce() -> Vec<LayoutLine>,
        ) -> (Vec<LayoutLine>, Option<shellseg::Unread>, bool, bool) {
            let ((layout, unread), met) = shellseg::met_within(|| shellseg::unread_within(lay));
            (layout, unread, met.a_case, met.split)
        }

        proptest! {
            #![proptest_config(ProptestConfig::with_cases(4096))]

            /// A text with no `<<`, or all on one line, is laid out as the walk lays it out,
            /// with every report the walk makes.
            #[test]
            fn is_laid_out_and_reported_as_the_walk_does(text in texts()) {
                prop_assert_eq!(
                    reported(|| layout_of(&text)),
                    reported(|| walked_layout_of(&text)),
                );
            }
        }

        #[test]
        fn a_long_line_of_substitutions_of_openers_is_laid_out_as_the_walk_lays_it_out() {
            for text in [
                format!("coproc N {}", "$(a<<A)".repeat(200)),
                format!("2 {}", "$(a<<A) ".repeat(200)),
                format!("env -S \"x{}\"", "$(a<<A)".repeat(200)),
                "echo a\necho b \\\nc | sh\n".to_owned(),
            ] {
                assert_eq!(layout_of(&text), walked_layout_of(&text), "{text}");
            }
        }
    }

    mod the_bodies_read_line_by_line {
        use super::*;
        use proptest::prelude::*;

        /// [`bodies_line_by_line`] as it read before: each opener's line before it copied and
        /// searched.
        fn as_copied(cmd: &str) -> Vec<(String, bool)> {
            if !cmd.contains("<<")
                || !(pipes_into_a_shell(cmd) || hands_a_substitution_to_a_shell(cmd))
            {
                return Vec::new();
            }
            let lines: Vec<&str> = cmd.split('\n').collect();
            let mut out = Vec::new();
            let mut k = 0;
            while k < lines.len() {
                let line = Line::of(lines[k]);
                let mut next = k + 1;
                for opener in heredoc_openers(&line) {
                    let before = line.slice(0, opener.start);
                    if !(before.contains("$(") || before.contains('`') || before.contains("<(")) {
                        continue;
                    }
                    let h = &opener.header;
                    let (len, _) =
                        body_extent(&lines[next.min(lines.len())..], &h.delim, h.expands, h.dash);
                    out.push((lines[next..next + len].join("\n"), h.expands));
                    next = (next + len + 1).min(lines.len());
                }
                k = next;
            }
            out
        }

        fn texts() -> impl Strategy<Value = String> {
            proptest::collection::vec(
                proptest::sample::select(vec![
                    "<<",
                    "<<'E'",
                    "<<E",
                    "<(",
                    "$(",
                    "(",
                    ")",
                    "`",
                    "$",
                    "<",
                    "\"",
                    "'",
                    "|",
                    " sh",
                    "bash -c ",
                    "cat",
                    "\n",
                    "E\n",
                    "git add -A",
                    " ",
                ]),
                0..24,
            )
            .prop_map(|pieces| pieces.concat())
        }

        proptest! {
            /// The first substitution opener of a line is found once, and each heredoc opener
            /// after it is read as before.
            #[test]
            fn are_the_bodies_read_by_copying_the_line_before_each_opener(text in texts()) {
                prop_assert_eq!(bodies_line_by_line(&text), as_copied(&text));
            }
        }
    }

    /// #9791: the readers here take a `#` that goes on with a word as the shell does, so a
    /// backslash or a quote after it is one.
    #[test]
    fn a_hash_that_goes_on_with_a_word_begins_no_comment() {
        for line in ["echo $(a)#b \\", "echo \\;#b \\"] {
            assert_eq!(comment_index(&Line::of(line)), -1, "{line:?}");
            let joined = as_a_shell_joins(&format!("{line}\nc"));
            assert!(!joined.contains('\n'), "{joined:?}");
        }
        assert_eq!(quote_left_open("echo $(a)#b 'c"), Some('\''));
        assert_eq!(quote_left_open("(a)#b 'c"), None);
        assert_eq!(comment_index(&Line::of("(a)#b")), 3);
    }
}
