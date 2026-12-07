// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Whether a command that a substitution stands in runs the text the substitution hands it,
//! asked of one command at each substitution in it in turn.
//!
//! The question is about the command's words before the substitution, so a command that holds
//! many substitutions asks it of a longer text each time, and reading that text whole each time
//! is a square of the line's length (#8861). Here the words of a command are joined once, each
//! answer is about a prefix of them, and what one prefix's reading settles is kept for the next.

use super::*;

/// One command, by where it starts, and what has been read of it.
pub(super) struct Handed {
    /// Where the command starts in the line.
    saved: usize,
    /// How far into the line `joined` reaches.
    upto: usize,
    /// The command's words, one blank between each.
    joined: Line,
    /// For each place from `saved` to `upto`, how long the join of the words before it is.
    lengths: Vec<usize>,
    program: Program,
    scan: Scan,
}

impl Handed {
    pub(super) fn new(saved: usize) -> Self {
        Self {
            saved,
            upto: saved,
            joined: Line::of(""),
            lengths: vec![0],
            program: Program::default(),
            scan: Scan::default(),
        }
    }

    /// Whether the command runs what the substitution that opens at `at` hands it. `at` is no
    /// earlier than the last one asked for, and `own_word` is [`Enclosing::own_word`].
    ///
    /// **Errs toward yes, as [`heredoc_could_run`] does.** Yes for a shell or interpreter, read
    /// from the command itself rather than from the pipeline slice, which a `;` inside the
    /// substitution cuts short (`fish -c "$(true; cat <<'EOF' … )"`). Yes for a remote shell,
    /// which runs its arguments as a command line on the other machine, for `source` and `.`
    /// ([`SOURCING`]), and for a program that cannot be resolved to a name (`$SHELL -c "$( … )"`).
    /// Yes for `su`, `runuser` and `script` ([`RUNS_ITS_ARGUMENTS`]), and for a shell anywhere in
    /// the command's words ([`line_runs_text`]), which `docker exec c sh -c "$( … )"`,
    /// `kubectl exec p -- sh -c` and `find . -exec sh -c` hand the text to.
    ///
    /// The program is named as [`opener_program`] names an opener's, and where it names none the
    /// answer is yes, as it is for an opener — with one exception. A substitution that continues
    /// a word, with nothing but assignments or redirections before it (`x=$( … )`,
    /// `x="$( … )"`), is a value, and runs nothing. One that starts its own word there
    /// (`FOO=1 $( … )`, `exec $( … )`, `2>/dev/null $( … )`) is the program, and runs its output.
    pub(super) fn runs(&mut self, line: &Line, at: usize, own_word: bool) -> bool {
        if at > self.upto {
            self.reach(line, at);
        }
        let to = self.lengths[at - self.saved];
        let named = self.program.at(&self.joined, to);
        let Some(prog) = named.name else {
            return own_word || named.stands;
        };
        is_executor(&prog)
            || REMOTE_SHELLS.contains(&prog.as_str())
            || SOURCING.contains(&prog.as_str())
            || RUNS_ITS_ARGUMENTS.contains(&prog.as_str())
            || self.scan.runs_text(&self.joined, to)
    }

    /// Join the command's words up to `at` at least. It reaches twice as far as the last time,
    /// and what was read of the shorter join is read again, so that all the joins and all the
    /// readings of one command come to a few times its length.
    fn reach(&mut self, line: &Line, at: usize) {
        let twice = self.saved + 2 * (self.upto - self.saved);
        self.upto = at.max(twice).min(line.len());
        let mut joined = String::new();
        let mut length = 0usize;
        let mut blank = false;
        self.lengths.clear();
        for &c in &line.chars()[self.saved..self.upto] {
            self.lengths.push(length);
            if is_python_space(c) {
                blank = length > 0;
                continue;
            }
            if blank {
                joined.push(' ');
                length += 1;
                blank = false;
            }
            joined.push(c);
            length += 1;
        }
        self.lengths.push(length);
        self.joined = Line::of(&joined);
        self.program = Program::default();
        self.scan = Scan::default();
    }
}

/// What a command's words name as its program.
#[derive(Clone, Default)]
struct Named {
    /// [`opener_program`] of the words after the leading redirections.
    name: Option<String>,
    /// Whether any word is left to be a program ([`shellwrap::split_env`]).
    stands: bool,
}

/// [`Named`] of `words`, which no redirection leads, and `last` after them, and what words after
/// those can change.
fn placed(words: &[String], last: Option<String>) -> (Named, shellwrap::MoreWords) {
    let mut words = words.to_vec();
    words.extend(last);
    let words = without_leading_redirections(&words);
    if words.is_empty() {
        return (Named::default(), shellwrap::MoreWords::MayChangeIt);
    }
    let it = shellwrap::split_env_chdir(&words);
    let named = Named {
        name: program_named(&it),
        stands: !it.prog.is_empty(),
    };
    (named, shellwrap::more_words(&it))
}

/// Whether the walk to the program takes `word` as an assignment and nothing else.
fn assigns(word: &str) -> bool {
    shellwrap::is_env_assignment(word) && !word.ends_with('=')
}

/// A word, read a character at a time into a spelling that [`placed`] reads as it reads the
/// word, and that stays as it is while the word goes on: a run of substitutions with no blank
/// in it is one word, as long as the command, and the walk is asked about it at each of them
/// (#8861, #9194, #9204).
///
/// The spelling serves every reading at once, because which one a word gets is decided by the
/// words before it: as it stands, as an option read letter by letter, and as the string `env -S`
/// splits, where a `\_` parts two words and quotes and backslashes are taken as `shlex` takes
/// them. So nothing is rewritten, and characters are only left out:
///
/// - A part of a word between `/`s is kept as it is up to its first `$`, backtick or `(`: it
///   may name the program, or be an option's letters.
/// - From there on the part names nothing and is no word the walk knows, and only the first of
///   each character in the word is kept: which letter takes an option's value, `watch`'s `-x`,
///   a `=`, an element's `]=`. A `=` the word ends in is kept too, and so are the three
///   characters from its first mark that are no quote, so that neither the word nor a value
///   glued to an option (`-S(`) is cut to one the walk knows whole (`$`, `(`, `((`).
/// - An empty pair of quotes there is left out, and so are the parts between the word's first
///   marked part and its last `/`, unless they hold a character a later reading asks for.
#[derive(Default)]
struct Word {
    out: Vec<char>,
    /// Where the word being spelled starts in `out`: the last `\_` ends the one before.
    start: usize,
    /// How many times `out` has changed.
    changed: usize,
    /// Where the part after the word's last `/` starts in `out`.
    part: usize,
    /// Whether that part holds a `$`, a backtick or a `(`.
    marked: bool,
    /// Where in `out` the word's first `$`, backtick or `(` stands.
    mark: Option<usize>,
    /// How many characters that are no quote have been kept from there, up to three.
    marked_text: u8,
    /// Where in `out` the first `/` after a marked part stands, or a later one that stands
    /// after something asked for, and the quote open there.
    anchor: Option<(usize, Option<char>)>,
    /// Which ASCII characters have been kept of marked parts, a bit each, and whether any other.
    held: u128,
    held_other: bool,
    /// Where in `out` the word's first `]` stands. What follows it, and what follows a `+` after
    /// it, says whether the word assigns to an element, so nothing is left out right there.
    bracket: Option<usize>,
    /// The quote that is open, as `shlex` reads the word.
    quote: Option<char>,
    /// Whether it opened in a marked part and nothing has been kept since, so is not in `out`.
    unwritten: bool,
    /// How many backslashes are waiting for the character after them: two at most.
    backslashes: u8,
    /// Whether the last character read is a `=`.
    equals: bool,
}

/// What [`Word::spelled`] is made of: equal for one word, it spells the same.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Spelling {
    changed: usize,
    unwritten: Option<char>,
    backslashes: u8,
    equals: bool,
}

impl Word {
    fn then(&mut self, c: char) {
        match (self.backslashes, c) {
            (0, '\\') => self.backslashes = 1,
            (0, _) => self.take(c),
            // `env` reads `\_` as a blank before it splits, so it parts two words.
            (_, '_') => self.part_words(),
            (1, '\\') => self.backslashes = 2,
            (1, _) => {
                self.backslashes = 0;
                if self.quote == Some('\'') {
                    self.keep_backslashes(1);
                    self.take(c);
                } else if !self.leaves_out() {
                    self.keep_backslashes(1);
                    // The character the backslash is kept for is kept with it, and an escaped
                    // quote opens and closes nothing.
                    self.equals = c == '=';
                    if c == '/' {
                        self.slash();
                    } else {
                        self.keep(c);
                    }
                } else if matches!(c, '/' | '=' | ']') {
                    self.take(c);
                } else {
                    self.equals = false;
                }
            }
            // Two backslashes are one that the word holds, and a third waits as the first did.
            (_, '\\') => {
                self.keep_backslashes(2);
                self.backslashes = 1;
                self.equals = false;
            }
            _ => {
                self.backslashes = 0;
                self.keep_backslashes(2);
                self.take(c);
            }
        }
    }

    fn keep_backslashes(&mut self, backslashes: u8) {
        if !self.leaves_out() {
            for _ in 0..backslashes {
                self.push('\\');
            }
        }
    }

    fn part_words(&mut self) {
        if self.equals && self.backslashes == 1 && self.out.last() != Some(&'=') {
            self.push('=');
        }
        if self.backslashes == 2 {
            self.push('\\');
        }
        self.push('\\');
        self.push('_');
        *self = Self {
            start: self.out.len(),
            part: self.out.len(),
            out: std::mem::take(&mut self.out),
            changed: self.changed,
            quote: self.quote,
            ..Self::default()
        };
    }

    /// A character no backslash stands in front of.
    fn take(&mut self, c: char) {
        self.equals = c == '=';
        if matches!(c, '\'' | '"') && self.quote.is_none_or(|open| open == c) {
            if self.quote.is_none() {
                self.quote = Some(c);
                if self.leaves_out() {
                    self.unwritten = true;
                } else {
                    self.push(c);
                }
            } else {
                self.quote = None;
                if !std::mem::take(&mut self.unwritten) {
                    self.push(c);
                }
            }
            return;
        }
        if c == '/' {
            self.slash();
            return;
        }
        if !self.leaves_out() {
            self.keep(c);
            return;
        }
        let new = if c.is_ascii() {
            let bit = 1 << u32::from(c);
            let new = self.held & bit == 0;
            self.held |= bit;
            new
        } else {
            !std::mem::replace(&mut self.held_other, true)
        };
        if new {
            self.push(c);
        }
    }

    fn keep(&mut self, c: char) {
        self.push(c);
        if marks(c) {
            self.marked = true;
            self.mark.get_or_insert(self.out.len() - 1);
        }
    }

    /// A `/`, which ends a part. What stands between the anchor and here is left out when it
    /// holds nothing asked for, but for the quotes that open and close there.
    fn slash(&mut self) {
        match self.anchor {
            Some((at, then)) if !self.asked_for_after(at) => {
                self.out.truncate(at);
                self.bracket = self.bracket.filter(|&bracket| bracket < at);
                self.unwritten = false;
                if then != self.quote {
                    self.out.extend(then);
                    self.out.extend(self.quote);
                }
                self.changed += 1;
            }
            _ => {
                if std::mem::take(&mut self.unwritten) {
                    self.out.extend(self.quote);
                }
                if self.marked || self.anchor.is_some() {
                    self.anchor = Some((self.out.len(), self.quote));
                }
            }
        }
        self.push('/');
        self.part = self.out.len();
        self.marked = false;
    }

    /// Whether what is spelled from `at` holds a character that a reading asks the whole word
    /// for and that the word does not hold between its first mark and `at`. One it holds only
    /// before the mark may be an option's own (`--split-string=`), and not its value's.
    fn asked_for_after(&self, at: usize) -> bool {
        let before = &self.out[self.mark.unwrap_or(at)..at];
        // `watch`'s `-x` and `env`'s `-S` are asked of an option, which a quote may open.
        let option = matches!(self.out.get(self.start), Some('-' | '\'' | '"'));
        self.out[at..].iter().any(|c| {
            (matches!(c, ']' | '=' | '+' | '\\') || (option && matches!(c, 'x' | 'n' | 'q' | 'S')))
                && !before.contains(c)
        })
    }

    /// Whether a character that asks nothing new of the word may be left out of it.
    fn leaves_out(&self) -> bool {
        let element = self.bracket.is_some_and(|bracket| {
            let after = &self.out[bracket + 1..];
            after.is_empty() || after == ['+']
        });
        self.marked && self.marked_text >= 3 && !element
    }

    fn push(&mut self, c: char) {
        if std::mem::take(&mut self.unwritten) {
            self.out.extend(self.quote);
        }
        if c == ']' {
            self.bracket.get_or_insert(self.out.len());
        }
        self.out.push(c);
        self.changed += 1;
        let text = !matches!(c, '\'' | '"' | '\\') && (self.mark.is_some() || marks(c));
        self.marked_text = (self.marked_text + u8::from(text)).min(3);
    }

    fn spelling(&self) -> Spelling {
        Spelling {
            changed: self.changed,
            unwritten: self.quote.filter(|_| self.unwritten),
            backslashes: self.backslashes,
            equals: self.equals,
        }
    }

    /// The word as far as it has been read, as [`placed`] is handed it.
    fn spelled(&self) -> String {
        let mut word: String = self.out.iter().collect();
        word.extend(self.spelling().unwritten);
        word.extend(std::iter::repeat_n('\\', usize::from(self.backslashes)));
        if self.equals && self.backslashes == 0 && !word.ends_with('=') {
            word.push('=');
        }
        word
    }
}

/// Whether `c` makes the part of a word it stands in name nothing.
fn marks(c: char) -> bool {
    matches!(c, '$' | '`' | '(')
}

/// [`Named`] for the prefixes of one join, shortest first.
#[derive(Default)]
struct Program {
    /// The whole words read, each as [`Word::spelled`], without a third assignment or
    /// later in a run of them: the walk to the program takes each such word and nothing else
    /// from it.
    words: Vec<String>,
    /// How many of `words`, and of the words after them, the leading redirections take.
    redirected: usize,
    /// Where the first word not yet in `words` starts.
    next: usize,
    /// How far the join has been looked at for the blank that ends that word.
    seen: usize,
    /// The characters of that word seen so far.
    word: Word,
    /// The answer no later word changes, and whether a `--` among them would.
    settled: Option<(Named, bool)>,
    /// How many `words` there were when they were last placed alone and settled nothing.
    asked: Option<usize>,
    /// The last answer for `words` and a word after them: how many there were, where that word
    /// starts and how it was spelled.
    last: Option<(usize, usize, Spelling, Named)>,
}

impl Program {
    fn at(&mut self, joined: &Line, to: usize) -> Named {
        let chars = joined.chars();
        while self.seen < to {
            let c = chars[self.seen];
            if c == ' ' {
                let word = self.word.spelled();
                self.next = self.seen + 1;
                self.push(word);
                self.word = Word::default();
            } else {
                self.word.then(c);
            }
            self.seen += 1;
        }
        // The word the prefix ends in.
        let tail = &chars[self.next..to];
        let dashes = tail == ['-', '-'];
        if let Some((named, until_dashes)) = &self.settled
            && !(*until_dashes && dashes)
        {
            return named.clone();
        }
        let rest = match self.words.get(self.redirected..) {
            Some(rest) => rest,
            // A redirection operator took the last word as its target.
            None => return Named::default(),
        };
        // Settled on the whole words alone: the last may be one cut short.
        if self.settled.is_none() && self.asked != Some(self.words.len()) {
            self.asked = Some(self.words.len());
            let (named, more) = placed(rest, None);
            match more {
                shellwrap::MoreWords::MayChangeIt => {}
                shellwrap::MoreWords::ChangeNothing => self.settled = Some((named, false)),
                shellwrap::MoreWords::ChangeNothingBeforeDashes => {
                    self.settled = Some((named, true));
                }
            }
            if let Some((named, until_dashes)) = &self.settled
                && !(*until_dashes && dashes)
            {
                return named.clone();
            }
        }
        let key = (self.words.len(), self.next, self.word.spelling());
        if let Some((words, start, spelling, named)) = &self.last
            && (*words, *start, *spelling) == key
        {
            return named.clone();
        }
        let named = placed(rest, Some(self.word.spelled()).filter(|w| !w.is_empty())).0;
        self.last = Some((key.0, key.1, key.2, named.clone()));
        named
    }

    fn push(&mut self, word: String) {
        if word == "--" && matches!(self.settled, Some((_, true))) {
            self.settled = None;
        }
        if let [.., one, two] = self.words.as_slice()
            && assigns(one)
            && assigns(two)
            && assigns(&word)
        {
            return;
        }
        self.words.push(word);
        if self.redirected < self.words.len()
            && let Some(taken) = redirection_takes(&self.words[self.redirected])
        {
            self.redirected += taken;
        }
    }
}

/// [`line_runs_text`] of the prefixes of one join, shortest first: the walk of
/// [`heredoc_openers`] and the words outside the headers it cuts, taken as far as each prefix
/// reaches and gone on from there for the next.
#[derive(Default)]
struct Scan {
    i: usize,
    shift: ShiftContext,
    /// Where the first word outside a header that names an executor ends.
    found: Option<usize>,
    /// The last header cut.
    cut: (usize, usize),
    /// The header at `i` that the prefixes asked about so far end inside.
    pending: Option<Box<Pending>>,
}

/// A header read on the whole join, which a shorter prefix may read otherwise.
struct Pending {
    header: Option<Header>,
    /// The prefix lengths from which the header reads as it does on the whole join.
    whole_from: usize,
    /// The prefix lengths, first and last, that end inside a quotation of its delimiter: there
    /// is no header there, and what follows the `<<` is read as the text it is.
    open: Vec<(usize, usize)>,
    /// That reading.
    unheaded: Option<Scan>,
}

impl Scan {
    fn runs_text(&mut self, joined: &Line, to: usize) -> bool {
        let chars = joined.chars();
        while self.found.is_none() && self.i < to {
            let i = self.i;
            let next = if joined.starts_with(i, "<<<") {
                i + 3
            } else if joined.starts_with(i, "<<") && !joined.quoted(i) {
                if self.shift.may_shift() {
                    i + 2
                } else {
                    let pending = self.pending.get_or_insert_with(|| {
                        let mut open = Vec::new();
                        let (header, end) = heredoc_header_noting(joined, i, &mut open);
                        Box::new(Pending {
                            header,
                            whole_from: end,
                            open,
                            unheaded: None,
                        })
                    });
                    if to < pending.whole_from {
                        break;
                    }
                    let header = pending.header.take();
                    self.pending = None;
                    match header {
                        Some(header) => {
                            self.cut = (i, header.end);
                            self.i = header.end;
                            continue;
                        }
                        None => i + 2,
                    }
                }
            } else if joined.quoted(i) {
                i + 1
            } else {
                i + self.shift.step(chars, i)
            };
            for start in i..next.min(chars.len()) {
                if self.found.is_none()
                    && !parts_words(chars[start])
                    && (start == 0 || parts_words(chars[start - 1]))
                {
                    let end = chars[start..]
                        .iter()
                        .position(|&c| parts_words(c))
                        .map_or(chars.len(), |n| start + n);
                    if names_an_executor(&chars[start..end]) {
                        self.found = Some(end);
                    }
                }
            }
            self.i = next;
        }
        if self.found.is_some_and(|end| end <= to) {
            return true;
        }
        if let Some(pending) = &mut self.pending {
            // The prefix ends inside this header: what follows the `<<` is cut with it, unless
            // the prefix leaves a quotation of the delimiter open.
            if !pending
                .open
                .iter()
                .any(|&(first, last)| first <= to && to <= last)
            {
                return false;
            }
            let (i, shift) = (self.i, &self.shift);
            return pending
                .unheaded
                .get_or_insert_with(|| Scan {
                    i: i + 2,
                    shift: shift.clone(),
                    ..Scan::default()
                })
                .runs_text(joined, to);
        }
        // The word the prefix ends in, as far as the prefix has it.
        let start = chars[..to]
            .iter()
            .rposition(|&c| parts_words(c))
            .map_or(0, |n| n + 1);
        let cut = self.cut.0 <= start && start < self.cut.1;
        !cut && names_an_executor(&chars[start..to])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// The question read whole, which [`Handed`] answers a prefix at a time.
    fn read_whole(line: &Line, saved: usize, at: usize, own_word: bool) -> bool {
        let said = shellseg::py_split(&line.slice(saved, at));
        let words = without_leading_redirections(&said);
        let Some(prog) = opener_program(Some(&words)) else {
            let (prog, _, _) = shellwrap::split_env(&words);
            return own_word || !prog.is_empty();
        };
        is_executor(&prog)
            || REMOTE_SHELLS.contains(&prog.as_str())
            || SOURCING.contains(&prog.as_str())
            || RUNS_ITS_ARGUMENTS.contains(&prog.as_str())
            || line_runs_text(&said.join(" "))
    }

    /// Words the walk to a program reads, and the headers the executor scan cuts.
    const PIECES: [&str; 108] = [
        "env",
        "sudo",
        "timeout",
        "5",
        "watch",
        "parallel",
        "flock",
        "script",
        "coproc",
        "{",
        "}",
        "-c",
        "-x",
        "-S",
        "-u",
        "--",
        "--command",
        ":::",
        "secret",
        "exec",
        "purlis",
        "x=",
        "x=1",
        "(",
        ")",
        ">",
        ">x",
        "2",
        "source",
        ".",
        "ssh",
        "bash",
        "$SHELL",
        "cat",
        "git",
        "busybox",
        "'",
        "\"",
        "`",
        "\\",
        "$",
        "$'",
        "$\"",
        "<<",
        "<<-",
        "<<<",
        "((",
        "))",
        "$[",
        "]",
        "${",
        "<<'",
        "<<\"",
        "<<$'",
        "<<sh",
        "<<'sh'",
        "<<A",
        "sh'",
        "bash\"",
        ";",
        "|",
        "$(",
        "x=$(",
        "\"$(",
        // What a word opens as and what its base names, which a long word's stand-in keeps.
        "/",
        "/bash",
        "/env",
        "/coproc",
        "/busybox",
        "/watch",
        "/purlis",
        "=",
        "+=",
        "a",
        "a[",
        "]=",
        "&",
        "&>",
        "2>",
        "<",
        "-",
        "--split-string",
        "-iS",
        "--chdir=",
        "nice",
        "xargs",
        "persona",
        "su",
        "$(x)",
        "`x`",
        // What `env -S` splits, and what a word's spelling keeps and leaves out.
        r"\_",
        r"\\",
        r"\/",
        r"\=",
        "\"\"",
        "''",
        "]",
        "+",
        "$(a<<A)",
        "bash",
        "-iS",
        "-x",
        "--exec",
        "--split-string=",
        "--preserve-env=",
        "-0v",
        "n",
        "/x=",
    ];

    const FRONTS: [&str; 24] = [
        "",
        "env ",
        "watch ",
        "parallel ",
        "purlis secret exec v ",
        "x= ( ",
        "git ",
        "echo <<' ",
        "coproc N { ",
        "env coproc N ",
        "coproc N ",
        "sudo ",
        "timeout ",
        "> f ",
        "2 ",
        "{fd} ",
        "env -S ",
        "env -S",
        "env --split-string=",
        "env --split-string ",
        "env -iS",
        "env -x",
        "sudo -S ",
        "watch -",
    ];

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(20_000))]

        #[test]
        fn each_prefix_of_a_command_is_answered_as_that_prefix_read_whole(
            front in 0..FRONTS.len(),
            pieces in prop::collection::vec((0..PIECES.len(), 0..8u8), 1..25),
            // How often a blank follows a piece, out of eight: low makes long words.
            blanks in 0..8u8,
            from in prop::option::weighted(0.3, any::<prop::sample::Index>()),
            own_word in any::<bool>(),
            steps in prop::collection::vec(1..3usize, 1..9),
        ) {
            let mut text = FRONTS[front].to_owned();
            for (piece, blank) in pieces {
                text.push_str(PIECES[piece]);
                if blank < blanks {
                    text.push(' ');
                }
            }
            let line = Line::of(&text);
            let saved = from.map_or(0, |from| from.index(line.len()));
            let mut handed = Handed::new(saved);
            let mut at = saved;
            let mut steps = steps.iter().cycle();
            while at <= line.len() {
                prop_assert_eq!(
                    handed.runs(&line, at, own_word),
                    read_whole(&line, saved, at, own_word),
                    "{:?} from {} to {}", text, saved, at
                );
                // And the program is named as the words read whole name it.
                let upto = handed.lengths[at - saved];
                let named = handed.program.at(&handed.joined, upto);
                let said = shellseg::py_split(&line.slice(saved, at));
                let words = without_leading_redirections(&said);
                prop_assert_eq!(
                    (named.name, named.stands),
                    (
                        opener_program(Some(&words)),
                        !shellwrap::split_env(&words).0.is_empty()
                    ),
                    "{:?} from {} to {}", text, saved, at
                );
                at += steps.next().expect("a cycle");
            }
        }
    }
}
