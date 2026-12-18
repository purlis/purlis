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
    /// Yes for `su`, `runuser`, `script` and the string runners `watch`, `flock` and `parallel`
    /// ([`RUNS_ITS_ARGUMENTS`]), and for a shell anywhere in the command's words
    /// ([`line_runs_text`]), which `docker exec c sh -c "$( … )"`, `kubectl exec p -- sh -c` and
    /// `find . -exec sh -c` hand the text to.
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

/// [`Named`] of `words`, which no redirection leads, and `last` after them, what words after
/// those can change, and the wrapper whose options the walk was reading when they ran out.
///
/// `written` holds each word as it is written, and `last` holds the last word both ways: a
/// word read as the shell hands it on is placed so, and the program is named as it is written
/// ([`walked_open`]).
fn placed(
    words: &[String],
    written: &[String],
    last: Option<(String, String)>,
) -> (Named, shellwrap::MoreWords, Option<Options>) {
    let mut words = words.to_vec();
    let mut written = written.to_vec();
    if let Some((word, as_written)) = last {
        words.push(word);
        written.push(as_written);
    }
    let from = leading_redirections(&words).min(words.len());
    let (words, written) = (&words[from..], &written[from..]);
    if words.is_empty() {
        return (Named::default(), shellwrap::MoreWords::MayChangeIt, None);
    }
    let (it, open) = walked_open(words, written);
    let named = Named {
        name: program_named(&it),
        stands: !it.prog.is_empty(),
    };
    let options = open.map(|open| Options {
        open,
        unplaced: it.unplaced,
        named: named.clone(),
    });
    (named, shellwrap::more_words(&it), options)
}

/// The words of a command ran out among a wrapper's options ([`shellwrap::split_env_chdir_open`]).
struct Options {
    open: shellwrap::Open,
    /// [`shellwrap::Invocation::unplaced`] of the words.
    unplaced: bool,
    /// [`Named`] of the words, which an option after them does not change.
    named: Named,
}

/// Whether the walk to the program takes `word` as an assignment and nothing else.
fn assigns(word: &str) -> bool {
    shellwrap::is_env_assignment(word) && !word.ends_with('=')
}

/// What a word's first characters say it opens as.
#[derive(Clone, Copy, Default)]
enum Head {
    #[default]
    Start,
    /// Digits, or a `&`: a redirection if a `<` or `>` is next.
    Digits,
    Ampersand,
    Redirects,
    /// A shell name so far, and a `+` after it.
    Name,
    Plus,
    /// `name[`, then `name[…]`, then a `+` after that.
    Subscript,
    Closed,
    ClosedPlus,
    /// `name=` or `name+=`.
    Assigns,
    /// `name[…]=` or `name[…]+=`.
    Element,
    Other,
}

impl Head {
    fn then(self, c: char) -> Self {
        let name = c.is_ascii_alphabetic() || c == '_';
        let angle = matches!(c, '<' | '>');
        match self {
            Self::Start if name => Self::Name,
            Self::Start | Self::Digits if c.is_ascii_digit() => Self::Digits,
            Self::Start if c == '&' => Self::Ampersand,
            Self::Start | Self::Digits | Self::Ampersand if angle => Self::Redirects,
            Self::Name if name || c.is_ascii_digit() => Self::Name,
            Self::Name if c == '+' => Self::Plus,
            Self::Name | Self::Plus if c == '=' => Self::Assigns,
            Self::Name if c == '[' => Self::Subscript,
            Self::Subscript if c == ']' => Self::Closed,
            Self::Closed if c == '+' => Self::ClosedPlus,
            Self::Closed | Self::ClosedPlus if c == '=' => Self::Element,
            Self::Subscript | Self::Redirects | Self::Assigns | Self::Element => self,
            _ => Self::Other,
        }
    }
}

/// What the walk to a program can tell of a word, read a character at a time.
#[derive(Clone, Default)]
struct Word {
    head: Head,
    /// How many characters have been read.
    len: usize,
    /// Whether it holds a `=`.
    equals: bool,
    /// Whether it holds a `$`, a backtick or a `(`.
    marked: bool,
    /// Where the part after its last `/` starts, and whether that part holds one of those.
    base: usize,
    marked_base: bool,
    /// Whether it holds a quote or a backslash.
    quoted: bool,
    /// Whether it holds a `(`, a backtick, or a `$` that opens no quotation, which the shell
    /// hands on in the word or builds it from: it never unquotes to a word a `secret exec`'s
    /// reading compares whole ([`as_the_shell_hands_it`]).
    never_bare: bool,
    /// Whether the character read last is a `$`.
    after_dollar: bool,
    /// How much of a marked option is kept as it is written: up to the last place at which a
    /// character stands that a reading of the option asks for (see [`Word::stand_in`]).
    cut: usize,
    /// Which of those characters have stood since the first mark, a bit each.
    asked: u8,
    /// The run of pieces every reading takes as they stand that the word ends in, if it ends in
    /// one ([`Run`]).
    run: Option<Run>,
    /// What can be left out of the runs before it, each from where to where.
    cuts: Vec<(usize, usize)>,
}

/// A stretch of a word that opens with a mark and holds nothing but pieces that every reading
/// of the word takes as they stand, as part of the word they are in: a character none of them
/// asks about ([`plain`]), and the pairs `""`, `''` and a backslash before such a character.
///
/// Read as it stands, as an option, or split by `env -S` once or many times (`shlex`, or
/// Python's `split` where `shlex` finds a quote left open), each piece leaves every reading
/// where it found it: in a quotation, or in a word outside one. A pair is an empty quotation,
/// one closed and opened again, or two characters a later split reads as a pair again, and
/// a backslash takes its plain character with it, or is kept with it inside `"…"` and `'…'`.
/// None of them opens or ends a word, and `\_` is none of them.
///
/// So its middle can be left out. After the mark every reading's word holds a mark, so it
/// opens as it did, and none of the pieces is a `/`, a `=`, a `]` or a letter an option is
/// read by (`S`, `watch`'s `x`, `n` and `q`). Its first three plain characters are kept, so
/// that no word becomes one the walk knows whole (`$`, `(`, `((`), and the last one, so that
/// what follows stands after a plain character still.
#[derive(Clone, Copy)]
struct Run {
    /// How many plain characters standing alone it has read, up to three.
    alone: u8,
    /// Where what can be left out starts: after its third plain character standing alone.
    from: usize,
    /// Where its last plain character standing alone is.
    last: usize,
    /// A quote or a backslash read last, which is a piece of the run only if the character
    /// after it makes it a pair.
    pending: Option<char>,
}

impl Run {
    /// What can be left out of it, from where to where.
    fn cut(&self) -> Option<(usize, usize)> {
        (self.alone == 3 && self.last > self.from).then_some((self.from, self.last))
    }
}

/// Whether no reading of a word asks about `c` once a mark stands before it ([`Run`]).
fn plain(c: char) -> bool {
    (c.is_ascii_alphanumeric() && !matches!(c, 'S' | 'x' | 'n' | 'q'))
        || matches!(c, '_' | '$' | '(' | ')' | '<' | '>' | '&' | '|' | ';' | '`')
}

/// Whether `c` after `first` makes a pair that is a piece of a run ([`Run`]).
fn pairs(first: char, c: char) -> bool {
    match first {
        '"' | '\'' => c == first,
        // Not `\_`, which `env -S` reads as a blank.
        '\\' => plain(c) && c != '_',
        _ => false,
    }
}

impl Word {
    fn then(&mut self, c: char) {
        self.head = self.head.then(c);
        self.quoted |= matches!(c, '\'' | '"' | '\\');
        self.never_bare |=
            matches!(c, '(' | '`') || (self.after_dollar && !matches!(c, '\'' | '"'));
        if self.after_dollar
            && matches!(c, '\'' | '"')
            && let Some(run) = &self.run
            && run.alone == 1
            && run.last + 1 == self.len
        {
            // A `$` that opens a quotation is no mark (#9784 review): a run it opened would
            // let a later `(` or backtick be left out of the middle, and the word would read
            // bare short and not whole.
            self.run = None;
        }
        self.after_dollar = c == '$' && !self.after_dollar;
        if self.marked {
            // `=`, an element's `]=` or `]+=`, `watch`'s `-x` up to its `-n` or `-q`, and the
            // `S` of an option that splits a string.
            if let Some(bit) = "=]xnqS".find(c)
                && self.asked & (1 << bit) == 0
            {
                self.asked |= 1 << bit;
                let end = self.len + if c == ']' { 3 } else { 1 };
                self.cut = self.cut.max(end);
            }
        } else if matches!(c, '$' | '`' | '(') {
            // Three characters from the mark, so that neither the word nor a value glued to
            // the option is cut to one the walk knows whole (`$`, `(`, `((`).
            self.cut = self.len + 3;
        }
        self.read_run(c);
        self.len += 1;
        self.equals |= c == '=';
        if c == '/' {
            self.base = self.len;
            self.marked_base = false;
        } else if matches!(c, '$' | '`' | '(') {
            self.marked = true;
            self.marked_base = true;
        }
    }

    /// Go on with the run `c` is read in, end it, or open one.
    fn read_run(&mut self, c: char) {
        let at = self.len;
        if let Some(run) = &mut self.run
            && let Some(first) = run.pending.take()
        {
            if pairs(first, c) {
                return;
            }
            self.end_run();
        }
        match &mut self.run {
            Some(run) if plain(c) => {
                if run.alone < 3 {
                    run.alone += 1;
                    run.from = at + 1;
                }
                run.last = at;
            }
            Some(run) if matches!(c, '"' | '\'' | '\\') => run.pending = Some(c),
            Some(_) => self.end_run(),
            None if matches!(c, '$' | '`' | '(') => {
                self.run = Some(Run {
                    alone: 1,
                    from: at + 1,
                    last: at,
                    pending: None,
                });
            }
            None => {}
        }
    }

    fn end_run(&mut self) {
        if let Some(cut) = self.run.take().and_then(|run| run.cut()) {
            self.cuts.push(cut);
        }
    }

    /// `word`, which this has read, without the middle of each of its runs ([`Run`]): how many
    /// of its first characters are kept, and what stands after them.
    fn without_runs(&self, word: &[char]) -> (usize, String) {
        let mut cuts = self
            .cuts
            .iter()
            .copied()
            .chain(self.run.and_then(|run| run.cut()));
        let Some((front, mut at)) = cuts.next() else {
            return (0, word.iter().collect());
        };
        let mut rest = String::new();
        for (from, to) in cuts {
            rest.extend(&word[at..from]);
            at = to;
        }
        rest.extend(&word[at..]);
        (front, rest)
    }

    /// `word`, which this has read, or a short word that [`placed`] reads the same, in two
    /// pieces: how many of its first characters are kept, and what stands after them. A run of
    /// substitutions with no blank in it is one word, as long as the command, and the walk is
    /// asked about it at each of them (#8861, #9194, #9204). The front is not copied here, so
    /// that asking costs nothing for the length of it.
    ///
    /// A word with a mark in it is no word the walk knows by its whole spelling, but for the
    /// shortest ones (`$`, `(`, `((`). Of any other it asks what it opens as (an assignment,
    /// an element's, a redirection), whether it holds a `=` or ends in one, and what its base
    /// names, which is nothing where the base holds a mark.
    ///
    /// An option is read letter by letter up to the one that takes its value, which stands no
    /// later than the first mark, and a value that `env -S` splits is read as a word of its
    /// own. So an option is kept up to the last character in it that is asked for ([`Word::cut`]).
    ///
    /// `split` says that an option which splits a string has been read, so that the word may be
    /// split too. `shlex` takes a word with no quote and no backslash as it stands, so such a
    /// word has the same short spellings. A word with one of those, where it is an option or
    /// may be split, splits into words that are not what it is spelled as: it is kept as it is
    /// written, but for the middles of its runs, which no reading asks about (#9219).
    fn stand_in(&self, word: &[char], split: bool) -> (usize, String) {
        let option = word.first() == Some(&'-');
        let whole = || (0, word.iter().collect());
        if !self.marked || word.len() <= 2 {
            return whole();
        }
        if self.quoted && (split || option) {
            return self.without_runs(word);
        }
        let base: String = match (self.marked_base, word.last()) {
            // A base with no mark lies after the last one, so no two such copies overlap.
            (false, _) => word[self.base..].iter().collect(),
            (true, Some('=')) => "$=".to_owned(),
            (true, _) => "$".to_owned(),
        };
        if option {
            return if word.len() <= self.cut {
                whole()
            } else {
                (self.cut, format!("/{base}"))
            };
        }
        let opens = match (self.head, self.equals) {
            (Head::Assigns, _) => "a=$",
            (Head::Element, _) => "a[]=$",
            (Head::Redirects, false) => ">$",
            (Head::Redirects, true) => ">$=",
            (_, false) => "$",
            (_, true) => "$=",
        };
        (0, format!("{opens}/{base}"))
    }
}

/// What an answer was asked of: how many whole words, where the word after them starts, that
/// word's [`Word::stand_in`] or the word the shell hands on, and, where it is the latter
/// ([`Program::bare`]), how long it is as written: the program is named from a word read so as
/// it is written, which its bare reading does not tell (`-iu` and `-iu""`, and `-\S/x"` with
/// its quotation open and `-\S/x""` with it closed).
type Asked = (usize, usize, (usize, String), Option<usize>);

/// [`Named`] for the prefixes of one join, shortest first.
#[derive(Default)]
struct Program {
    /// The whole words read, each as its [`Word::stand_in`], without a third assignment or
    /// later in a run of them: the walk to the program takes each such word and nothing else
    /// from it. A run keeps the words that are not plain until two of them stand in a row,
    /// since `watch` and `parallel` read that of all their words, and the first of the two may
    /// be an option's value, which they do not.
    words: Vec<String>,
    /// Each of `words` as it is written, where [`Program::bare`] read it as the shell hands it
    /// on, and as it is in `words` elsewhere: what the program is named from ([`placed`]).
    written: Vec<String>,
    /// How many of `words`, and of the words after them, the leading redirections take.
    redirected: usize,
    /// Where the first word not yet in `words` starts.
    next: usize,
    /// How far the join has been looked at for the blank that ends that word.
    seen: usize,
    /// What the characters of that word seen so far say about it.
    word: Word,
    /// Whether an option that splits a string into words (`env -S`) has been read. What it
    /// unpacks may take a later word as its value, so from there on a word with a quote or a
    /// backslash is kept as it is written, but for the middles of its runs.
    unpacks: bool,
    /// The answer no later word changes, and whether a `--` among them would.
    settled: Option<(Named, bool)>,
    /// How many `words` there were when they were last placed alone and settled nothing.
    asked: Option<usize>,
    /// The last answer for `words` and a word after them.
    last: Option<(Asked, Named)>,
    /// Where `words` end among a wrapper's options, as they were last placed: a word after them
    /// that is an option changing nothing the walk names is left out of them, as a third
    /// assignment is ([`Program::left_out`]). A command of many options, each holding a
    /// substitution, was placed whole at each of them, and each placing was as long as the
    /// command (#9240).
    options: Option<Options>,
    /// The word being read is the value of an option left out, and is left out with it.
    value_next: bool,
    /// How many `words` there were when they were last placed to find [`Self::options`].
    probed: usize,
}

impl Program {
    fn at(&mut self, joined: &Line, to: usize) -> Named {
        let chars = joined.chars();
        while self.seen < to {
            let c = chars[self.seen];
            if c == ' ' {
                let raw = &chars[self.next..self.seen];
                let (word, written) = match self.bare(raw) {
                    Some(bare) => (bare, raw.iter().collect()),
                    None => {
                        let word = spelled(raw, &self.kept(raw));
                        (word.clone(), word)
                    }
                };
                self.next = self.seen + 1;
                self.push(word, written);
                self.word = Word::default();
            } else {
                self.word.then(c);
            }
            self.seen += 1;
        }
        // The word the prefix ends in.
        let tail = &chars[self.next..to];
        let bare = self.bare(tail);
        let dashes = bare
            .as_deref()
            .map_or(tail == ['-', '-'], |bare| bare == "--");
        if let Some((named, until_dashes)) = &self.settled
            && !(*until_dashes && dashes)
        {
            return named.clone();
        }
        let (Some(rest), Some(rest_written)) = (
            self.words.get(self.redirected..),
            self.written.get(self.redirected..),
        ) else {
            // A redirection operator took the last word as its target.
            return Named::default();
        };
        // Settled on the whole words alone: the last may be one cut short.
        if self.settled.is_none() && self.asked != Some(self.words.len()) {
            self.asked = Some(self.words.len());
            let (named, more, options) = placed(rest, rest_written, None);
            self.options = options;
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
        // The prefix ends in the value of an option left out, which names nothing either, but
        // for a `--`, which is never left out ([`Program::left_out`]).
        if self.value_next
            && !dashes
            && let Some(options) = &self.options
        {
            return options.named.clone();
        }
        // A word read as the shell hands it on is asked of as that word: its short stand-in
        // may be the stand-in of a prefix of it the shell reads otherwise (`$'--` and `$'--'`).
        let bare_read = bare.is_some();
        let kept = match bare {
            Some(bare) => (0, bare),
            None => self.kept(tail),
        };
        let asked = (
            self.words.len(),
            self.next,
            kept,
            bare_read.then_some(tail.len()),
        );
        if let Some((last, named)) = &self.last
            && *last == asked
        {
            return named.clone();
        }
        let last = spelled(tail, &asked.2);
        let written = if bare_read {
            tail.iter().collect()
        } else {
            last.clone()
        };
        let last = Some((last, written)).filter(|(w, _)| !w.is_empty());
        let (named, _, _) = placed(rest, rest_written, last);
        self.last = Some((asked, named.clone()));
        named
    }

    /// The word being read, as the shell hands it on, where [`as_the_shell_hands_it`] reads it
    /// bare: a word a `secret exec`'s reading compares whole, or an option (#9663). It is
    /// handed [`placed`] as that word, never as a stand-in, which may be another word's (`$'--`
    /// and `$'--'`), and the program is named from it as it is written ([`Program::written`]).
    ///
    /// Only a word that may unquote to one is read. A substitution opens where a prefix is
    /// asked about, which a word holds from then on, so each word is read so at one prefix of
    /// it and once whole: linear in the command.
    fn bare(&self, word: &[char]) -> Option<String> {
        if !self.word.quoted || self.word.never_bare {
            return None;
        }
        let read: String = word.iter().collect();
        match as_the_shell_hands_it(&read) {
            std::borrow::Cow::Owned(bare) => Some(bare),
            std::borrow::Cow::Borrowed(_) => None,
        }
    }

    /// The word being read, as [`placed`] is handed it.
    fn kept(&self, word: &[char]) -> (usize, String) {
        self.word.stand_in(word, self.unpacks)
    }

    fn push(&mut self, word: String, written: String) {
        self.unpacks |=
            word.starts_with("--split-string") || (word.starts_with('-') && word.contains('S'));
        if word == "--" && matches!(self.settled, Some((_, true))) {
            self.settled = None;
        }
        if self.left_out(&word) {
            return;
        }
        // A word the walk takes and nothing else is still read by `watch` and `parallel`, which
        // hand a shell their words once one is not plain: so a run keeps one that is not. Of
        // two such words in a row, the first may be an option's value, which they do not read
        // as one of their words, but the second is not (#9255).
        if let [.., one, two] = self.words.as_slice()
            && assigns(one)
            && assigns(two)
            && assigns(&word)
            && (shellwrap::a_plain_word(&word)
                || (!shellwrap::a_plain_word(one) && !shellwrap::a_plain_word(two)))
        {
            return;
        }
        self.words.push(word);
        self.written.push(written);
        self.options = None;
        if self.redirected < self.words.len()
            && let Some(taken) = redirection_takes(&self.words[self.redirected])
        {
            self.redirected += taken;
        }
    }
}

impl Program {
    /// Whether `word`, read after `words`, changes nothing the walk names from them and the
    /// words after it: an option of the wrapper `words` end among the options of, taken alone or
    /// with its value, that moves where the program runs or what it may open and no more
    /// ([`shellwrap::OptionWord`]). The walk reads on among the same options after it, so what
    /// was true of `words` is true again of the next word.
    ///
    /// A `--` is never left out, not even as an option's value: a `secret exec` on the way whose
    /// command was placed without one runs what follows the first `--` on the line, whatever
    /// the wrapper it ran read it as (the proptest's find in CI, job 152059701032).
    fn left_out(&mut self, word: &str) -> bool {
        if word == "--" {
            self.value_next = false;
            return false;
        }
        if std::mem::take(&mut self.value_next) {
            return true;
        }
        if self.settled.is_some() || self.redirected >= self.words.len() {
            return false;
        }
        // Words read all at once, with no answer asked between them (a join read again from
        // its start), were never placed: an option among them places them, once the words
        // have doubled since they last were, so all such placings come to a few times the
        // command's length.
        if self.options.is_none() && word.starts_with('-') && self.words.len() >= 2 * self.probed {
            self.probed = self.words.len();
            self.options = placed(
                &self.words[self.redirected..],
                &self.written[self.redirected..],
                None,
            )
            .2;
        }
        let Some(options) = &self.options else {
            return false;
        };
        match options.open.word(word, options.unplaced) {
            shellwrap::OptionWord::Counts => false,
            shellwrap::OptionWord::Alone => true,
            shellwrap::OptionWord::WithItsValue => {
                self.value_next = true;
                true
            }
        }
    }
}

/// The word [`placed`] is handed for `word`: its [`Word::stand_in`], the two pieces joined.
fn spelled(word: &[char], (front, rest): &(usize, String)) -> String {
    let mut spelled: String = word[..*front].iter().collect();
    spelled.push_str(rest);
    spelled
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
            let (prog, _, _) = shellwrap::split_env(&as_handed(&words));
            return own_word || !prog.is_empty();
        };
        is_executor(&prog)
            || REMOTE_SHELLS.contains(&prog.as_str())
            || SOURCING.contains(&prog.as_str())
            || RUNS_ITS_ARGUMENTS.contains(&prog.as_str())
            || line_runs_text(&said.join(" "))
    }

    /// The first prefix of `text` from `saved` that [`Handed`] answers otherwise than the prefix
    /// read whole, asked at the places `steps` lead to in turn: whether the command runs what
    /// it is handed, and the program its words name.
    fn mismatch(text: &str, saved: usize, own_word: bool, steps: &[usize]) -> Option<String> {
        let line = Line::of(text);
        let mut handed = Handed::new(saved);
        let mut at = saved;
        let mut steps = steps.iter().cycle();
        while at <= line.len() {
            let runs = handed.runs(&line, at, own_word);
            let upto = handed.lengths[at - saved];
            let named = handed.program.at(&handed.joined, upto);
            let said = shellseg::py_split(&line.slice(saved, at));
            let words = without_leading_redirections(&said);
            let got = (runs, named.name, named.stands);
            let whole = (
                read_whole(&line, saved, at, own_word),
                opener_program(Some(&words)),
                !shellwrap::split_env(&as_handed(&words)).0.is_empty(),
            );
            if got != whole {
                return Some(format!(
                    "{text:?} from {saved} to {at}: {got:?}, read whole {whole:?}"
                ));
            }
            at += steps.next().expect("a cycle");
        }
        None
    }

    /// Every prefix of `text`, from its start and from the start of each of its words.
    fn mismatch_anywhere(text: &str) -> Option<String> {
        let chars: Vec<char> = text.chars().collect();
        (0..chars.len())
            .filter(|&k| k == 0 || chars[k - 1] == ' ')
            .flat_map(|saved| [(saved, false), (saved, true)])
            .find_map(|(saved, own_word)| mismatch(text, saved, own_word, &[1]))
    }

    /// The three shapes #9219 names, which a character-by-character short spelling of a quoted
    /// word got wrong, and the quoted words it asks to read in linear time.
    #[test]
    fn a_word_with_a_quote_or_a_backslash_is_answered_as_it_is_read_whole() {
        let unit = "$(a<<A)";
        let three = |shape: &str| shape.repeat(3);
        let texts = [
            // 1. An escaped letter after a substitution is still `watch`'s `-x`.
            r"watch -$(a\x $".to_owned(),
            // 2. An escaped `]` next to `\_` decides whether a split word assigns to an element.
            r"env -S x$(a']\]_=".to_owned(),
            // 3. What stands between two `/`s can still be read once `\_` and quotes split it.
            r#"env -S (\/"/"_"#.to_owned(),
            format!("env -S \"x{}\" bash", three(unit)),
            format!("env -S x{} bash", three(&format!("{unit}\"\""))),
            format!("env -S 'x{}' bash", three(unit)),
            format!("env -S $'x{}' bash", three(unit)),
            format!(r"env -S x{} bash", three(&format!(r"{unit}\a"))),
            format!("env -S x{} bash", three(&format!("{unit}''"))),
            format!("env -S \"-S'x{}'\" bash", three(unit)),
            format!("env -S\"x{}\" bash", three(unit)),
            format!("env -iS'x{}' bash", three(unit)),
            format!("env --split-string=\"x{}\" bash", three(unit)),
            format!("watch -\"{}x\" bash", three(unit)),
            format!("env -S \"x{}/bash\" y", three(unit)),
            format!("env -S \"x{}=\" y", three(unit)),
            format!("env -S \"a[{}]=\" y", three(unit)),
            format!(r"env -S x{}\_bash", three(&format!("{unit}\"\""))),
            format!("env -S \"((({}\" bash", three("((")),
        ];
        for text in texts {
            assert_eq!(mismatch_anywhere(&text), None);
        }
    }

    /// Endings of every shape up to [`ENDING`] pieces long after each front, each prefix of each
    /// asked: far quicker to find a short spelling's mistake than [the random
    /// test](each_prefix_of_a_command_is_answered_as_that_prefix_read_whole) (#9219). About a
    /// minute in an optimised build: `cargo test --release -p purlis-core --lib
    /// every_short_ending -- --ignored`.
    #[test]
    #[ignore = "exhaustive: run by hand, in an optimised build"]
    fn every_short_ending_of_quotes_and_backslashes_is_answered_as_read_whole() {
        const ENDING: usize = 4;
        const FRONTS: [&str; 20] = [
            "env -S ",
            "env -S",
            "env -S \"x",
            "env -S 'x",
            "env -S $'x",
            "env -S x",
            "env --split-string=",
            "env -iS",
            "env -x",
            "env -S \"-S'",
            "env -S -S ",
            "watch -",
            "sudo -S ",
            "env ",
            // An option the walk leaves out, behind a wrapper or a runner (#9255).
            "watch -x$(a<<A)",
            "parallel -x$(a<<A)",
            "flock -x f -s$(a<<A)",
            "script -q$(a<<A)",
            "coproc env -i$(a<<A)",
            "coproc env -i -u ",
        ];
        const PIECES: [&str; 17] = [
            "'", "\"", "\\", "_", "=", "]", "+", "/", "$(a<<A)", "\"\"", "''", "S", "x", " ", "$",
            "-", "a",
        ];
        let mut found = Vec::new();
        // Every ending of exactly `ENDING` pieces: its prefixes are the shorter ones.
        for front in FRONTS {
            for n in 0..PIECES.len().pow(ENDING as u32) {
                let mut text = front.to_owned();
                let mut digits = n;
                for _ in 0..ENDING {
                    text.push_str(PIECES[digits % PIECES.len()]);
                    digits /= PIECES.len();
                }
                if let Some(it) = mismatch(&text, 0, false, &[1]) {
                    found.push(it);
                }
            }
        }
        assert!(
            found.is_empty(),
            "{} mismatches, first {:?}",
            found.len(),
            found.first()
        );
    }

    /// Words the walk to a program reads, and the headers the executor scan cuts.
    const PIECES: [&str; 173] = [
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
        // Options a wrapper's grammar places, alone or with a value, and ones it cannot (#9240).
        "-i",
        "-C",
        "-n",
        "-iu",
        "-ix",
        "--chdir",
        "--unset",
        "--preserve-env",
        "-0",
        // What `env -S` splits, and what an option's short spelling keeps and leaves out.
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
        // Assignments a runner that reads every word sees, plain or not (CI job 146980896026).
        "x=1'",
        "x=\\",
        "x=*",
        "x=$(x)",
        "x=\"",
        "x=1;",
        // Quotes and backslashes in a run of substitutions, which a long word's short spelling
        // leaves out of its middle (#9219).
        "\"x",
        "'x",
        "$'x",
        r"\$",
        r"\a",
        r"\(",
        r"\_",
        "$(a<<A)\"\"",
        "$(a<<A)''",
        r"$(a<<A)\a",
        "\"$(a<<A)",
        "$(a<<A)$(a<<A)",
        "aa",
        "((",
        r"\\",
        "\"'",
        "'\"",
        // Options holding quotes, backslashes and empty pairs, which a wrapper's options are left
        // out by, read after a run's middle is left out of them (#9219, #9240).
        "-s",
        "-q",
        "-x\"\"",
        "-i''",
        r"-u\a",
        "-c\"$(a<<A)\"",
        "-x$(a<<A)\"\"$(a<<A)",
        "-i'$(a<<A)'",
        r"-x$(a<<A)\a$(a<<A)",
        // Quoted spellings of the words a `secret exec`'s reading compares whole (#9663).
        "'--'",
        "\"--\"",
        r"\--",
        r"-\-",
        "-''-",
        "'secret'",
        "ex''ec",
        "'persona'",
        "$'--'",
        "$\"--\"",
        // Quoted spellings of options, which the shell hands on bare (#9663).
        "--en''v",
        r"-\-env=A=b",
        "-\"u\"",
        r"-\n",
        "-''s",
        "'-x'",
        "-$'-'",
        r"-\S",
        // Options holding an empty `$''` or `$""`, then a mark (the #9784 review's find).
        "-u$''",
        "--u$\"\"",
        "-$''",
        "$''",
        "$\"\"",
        "bash(",
    ];

    /// Every prefix of `text`, from its start, answered both ways.
    fn each_prefix_agrees(text: &str, own_word: bool) {
        let line = Line::of(text);
        let mut handed = Handed::new(0);
        for at in 0..=line.len() {
            assert_eq!(
                handed.runs(&line, at, own_word),
                read_whole(&line, 0, at, own_word),
                "{text:?} to {at}"
            );
        }
    }

    /// The input of a property-test failure in a merge queue (#9664), which ran on a base from
    /// before #9656 kept every `--`: a `secret exec` whose command a later `--` names is read
    /// at each prefix, asked at every place and at fewer, as that prefix read whole. Taking
    /// #9656's two changes out of [`Program`] makes this fail at the prefix `… watch -- $`.
    #[test]
    fn a_secret_exec_command_after_a_later_dashes_is_answered_as_it_is_read_whole() {
        for own_word in [true, false] {
            each_prefix_agrees("purlis secret exec v watch -- $(x) ", own_word);
        }
        let text = "purlis secret exec v watch -- $(x) ";
        for own_word in [true, false] {
            for a in 1..4 {
                for b in 1..4 {
                    for c in 1..4 {
                        let found = mismatch(text, 0, own_word, &[a, b, c]);
                        assert!(found.is_none(), "{}", found.unwrap_or_default());
                    }
                }
            }
        }
    }

    /// A word that is not plain, read as an option's value, is no word a runner hands a shell,
    /// so the run of assignments after it still has to keep one that is not plain (#9255).
    #[test]
    fn a_run_whose_first_word_not_plain_is_an_options_value_keeps_one_that_is_not() {
        for own_word in [true, false] {
            each_prefix_agrees("watch -n x=$(x) x=1 x=$(x) ", own_word);
            each_prefix_agrees("watch -n x=1' x=1 x=1' x=1 ", own_word);
            each_prefix_agrees("parallel -a x=1' x=1 x=\\v d=", own_word);
        }
    }

    /// `watch` and `parallel` hand a shell their words once one of them is not plain, so an
    /// assignment the walk would take and nothing else is still read by them: a run of them
    /// keeps one that is not plain (the proptest's find in CI, job 146980896026).
    #[test]
    fn a_runner_still_reads_an_assignment_that_is_not_plain_late_in_a_run() {
        for own_word in [true, false] {
            each_prefix_agrees("watch sudo=script x=1 x=1' x=1 ", own_word);
            each_prefix_agrees("watch x=1 x=1 x=1' x=1", own_word);
            each_prefix_agrees("parallel x=1 x=1 x=\"v\" d=", own_word);
            each_prefix_agrees("parallel -j1 a=1 b=2 c=\\v d=", own_word);
            each_prefix_agrees("watch a=1 b=2 c=3 d=\"4 e=5 f=", own_word);
            each_prefix_agrees("parallel a=1 b=2 c=3 d=4;x e=5 f=", own_word);
            each_prefix_agrees("watch a=1 b=2 c=$(x) d=5 e=", own_word);
            each_prefix_agrees("watch a=1 b=2 c=3 d=4 e='5 f=6 g=", own_word);
        }
    }

    /// A `secret exec` whose command was placed without a `--` runs what follows the first `--`
    /// that comes, even where a runner it runs would read that `--` as an option, or as an
    /// option's value, it leaves out (the proptest's find in CI, job 152059701032).
    #[test]
    fn a_dashes_after_a_secret_exec_command_is_never_left_out() {
        for text in [
            "purlis secret exec v watch -- -c ",
            "purlis secret exec v watch -n -- -c ",
            "purlis secret exec v watch -c -- -x x ",
            "purlis secret exec v parallel -j -- -c ",
            "purlis secret exec v env -i -- -c ",
            "purlis secret exec v nice -n -- x ",
            "purlis secret exec v ls -- -c ",
            "purlis secret exec v watch \"--\" -c ",
            "purlis secret exec v watch -n '--' -c ",
            "purlis secret exec v watch -\\- -c ",
            "purlis secret exec v flock -- env ",
            "purlis secret exec v flock -x -- env ",
            // Quoted spellings, read as the shell hands them on (#9663).
            "purlis secret exec v ls '--' watch -c ",
            "purlis secret exec v ls -''- su -c ",
            "purlis 'secret' exec v -- watch -c ",
            "purlis persona secret ex\\ec -- script -c ",
            // An option whose value is `--`, with no `secret exec` in front.
            "watch -n -- -c ",
            "watch -n '--' -c ",
            "nice -n \"--\" sh -c ",
            "parallel -j \\-- -c ",
            "timeout -- 5 sh -c ",
            "env -u -- sh -c ",
        ] {
            for own_word in [true, false] {
                assert_eq!(mismatch(text, 0, own_word, &[1]), None);
            }
        }
    }

    /// Two commands the proptest found once the quoted spellings were among its pieces (#9663):
    /// an ANSI-C `--` whose short stand-in was a shorter prefix's (`$'--` and `$'--'`), and one
    /// handed on as a stand-in, not as the `--` it unquotes to, when the next word began.
    #[test]
    fn an_ansi_c_dashes_is_answered_as_it_is_read_whole_at_every_prefix() {
        for text in [
            "env -x-u $'--' ",
            "env -iS5 env --chdir { $(a<<A)\"\" flock { ; = ex''ec $'--' $' x= { ",
        ] {
            assert_eq!(mismatch_anywhere(text), None);
        }
    }

    /// **An option spelled with quotes or a backslash is read as the bare option the shell
    /// hands on** (#9663): `secret exec`'s own options, and a wrapper's option that takes a
    /// value, so the program named is the one after the option's value, read whole and at
    /// every prefix alike.
    #[test]
    fn an_option_the_shell_unquotes_names_the_program_after_its_value() {
        for (text, program) in [
            ("purlis secret exec v --en''v A=b ssh h", "ssh"),
            ("purlis secret exec v -\\-env A=b su -c", "su"),
            ("purlis secret exec v -\"-env\" A=b ssh h", "ssh"),
            ("purlis secret exec v --en''v=A=b ssh h", "ssh"),
            ("purlis secret exec v --str\\eam ssh h", "ssh"),
            ("purlis secret exec v --e\\xec su -c", "su"),
            ("purlis secret exec v --dot''env x ssh h", "ssh"),
            ("purlis secret exec v -\\h ssh h", "ssh"),
            ("purlis persona secret exec --pers\\ona ops ssh h", "ssh"),
            ("purlis persona secret exec --persona''=ops su -c", "su"),
            ("sudo -\"u\" root ssh h", "ssh"),
            ("sudo -''u root su -c", "su"),
            ("nice -\\n 5 ssh h", "ssh"),
            ("timeout -\"s\" KILL 5 ssh h", "ssh"),
            ("env -\\u X ssh h", "ssh"),
            ("stdbuf -\"o\" L ssh h", "ssh"),
        ] {
            let words: Vec<String> = text.split(' ').map(str::to_owned).collect();
            assert_eq!(
                opener_program(Some(&words)).as_deref(),
                Some(program),
                "{text:?}"
            );
            assert_eq!(mismatch_anywhere(&format!("{text} ")), None);
        }
    }

    /// **The program word is named as it is written** (#9663): a word read bare for its
    /// options names no program where it is the program and its spelling names none, so a body
    /// it opens is read as one it may run, as before. A program written plainly is named as it
    /// was, and so is one after a quoted option.
    #[test]
    fn a_program_word_the_shell_unquotes_is_named_as_it_is_written() {
        for (text, program) in [
            (r"-c/EOF--\n", None),
            (r"-c/fo\o", None),
            ("--en''v", None),
            ("-''x", None),
            ("sudo -\"u\" root --en''v", None),
            ("-c/foo", Some("foo")),
            ("--env", Some("--env")),
            ("sudo -\"u\" root foo", Some("foo")),
        ] {
            let words: Vec<String> = text.split(' ').map(str::to_owned).collect();
            assert_eq!(opener_program(Some(&words)).as_deref(), program, "{text:?}");
            assert_eq!(mismatch_anywhere(&format!("{text} ")), None);
        }
        // A prefix that leaves the quotation open reads bare as the word that closes it: the
        // answer for the one is not the answer for the other (the proptest's find in CI).
        // `env -S` takes the pieces of its string off the front too: the program is found from
        // the end, not after them (the proptest's find).
        for text in [
            r#"parallel x=1 x=1 -\S/sudo.aa-x""/bash"""#,
            r#"env -S "xx=$( << env - \-- "#,
            "env -S'secret' 'secret' ",
        ] {
            for steps in [[1], [2]] {
                assert_eq!(mismatch(text, 0, false, &steps), None, "{text:?}");
            }
        }
    }

    /// **An option holding an empty `$''` or `$""` and a later mark is read alike at every
    /// prefix** (the #9784 review's find): behind a runner and an assignment, a prefix before
    /// the mark read the word bare and the whole line did not.
    #[test]
    fn an_option_with_an_empty_dollar_quotation_and_a_later_mark_agrees_at_every_prefix() {
        let found = [
            "watch x=1 --u$''bash(s",
            "watch x=1 x=1 -u$''bash(s",
            "watch x=1 x=1 -$''bash(s",
            "watch x=1 x=1 --u$\"\"bash(s",
            "watch x=1 x=1 --u$''ls(s",
            "watch x=1 x=1 --u$''sh(s",
            "watch x=1 x=1 --u$''zsh$(a<<A)",
            "watch x=1 x=1 --u$''bash`s",
            "parallel x=1 x=1 --u$''bash(s",
        ]
        .into_iter()
        .filter_map(mismatch_anywhere)
        .collect::<Vec<_>>();
        assert!(found.is_empty(), "{found:#?}");
    }

    /// **The words a `secret exec`'s reading compares whole, and options, are read as the shell
    /// hands them on** (#9663): each spelling here is asked of `sh`, `bash` and `zsh` where it
    /// is theirs, which print the word they hand `printf`, and [`as_the_shell_hands_it`]
    /// answers what they print. The readings are pinned to the shell, not only to each other.
    ///
    /// The shells run with an empty environment and nothing on `PATH` but logging stand-ins for
    /// the tools a guard keeps (`git`, `gh`, `glab`, `ssh`, `purlis`, `hub`, `jj`), and the
    /// test fails if any of them ran: only the builtin `printf` may.
    #[cfg(unix)]
    #[test]
    fn a_word_read_whole_is_read_as_the_shell_hands_it_on() {
        use std::os::unix::fs::PermissionsExt;
        let stand_ins = tempfile::tempdir().expect("a temporary directory");
        let log = stand_ins.path().join("ran.log");
        for tool in ["git", "gh", "glab", "ssh", "purlis", "hub", "jj"] {
            let path = stand_ins.path().join(tool);
            std::fs::write(
                &path,
                format!(
                    "#!/bin/sh\necho {tool} \"$@\" >> '{}'\nexit 1\n",
                    log.display()
                ),
            )
            .expect("write a stand-in");
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
                .expect("make the stand-in runnable");
        }
        let handed = |shell: &str, word: &str| -> Option<String> {
            let mut printf = std::process::Command::new(shell);
            printf
                .args(["-c", &format!("printf '%s' {word}")])
                .env_clear()
                .env("PATH", stand_ins.path());
            let out = crate::forklock::output(&mut printf).ok()?;
            Some(String::from_utf8(out.stdout).expect("utf-8"))
        };
        // Quotes and backslashes, which every POSIX shell takes off; the ANSI-C `$'…'`, which
        // bash and zsh decode and dash (Linux's `/bin/sh`) hands on with its `$`. A spelling is
        // asked of the shells that have it.
        let posix = ["/bin/sh", "/bin/bash", "/bin/zsh"];
        let spellings: [(&[&str], &[&str]); 3] = [
            (
                &[
                    "'--'",
                    "\"--\"",
                    r"\--",
                    r"-\-",
                    "-''-",
                    "-\"\"-",
                    "''--",
                    "'secret'",
                    r"s\ecret",
                    "\"exec\"",
                    "ex''ec",
                    r"e\xec",
                    "'persona'",
                    "per\"so\"na",
                    // Options: `secret exec`'s own, and a wrapper's that takes a value.
                    r"-\-env",
                    "--en''v",
                    "-\"-env\"",
                    "--env''",
                    "--en''v=A=b",
                    "-''-env=A=b",
                    r"--str\eam",
                    r"--e\xec",
                    r"--f\ile",
                    "--dot''env",
                    "--argv''0",
                    r"-\h",
                    r"--pers\ona",
                    "--persona''=ops",
                    "'--env'",
                    "'-n'",
                    "-\"u\"",
                    r"-\u",
                    "-''u",
                    "-\"n\"",
                    "-\"s\"",
                    "-\"o\"",
                    r"-\w",
                    "-\"a\"",
                    "'-'\"-\"x",
                ],
                &posix,
            ),
            (
                &[
                    "$'--'",
                    r"$'\x2d-'",
                    "$'secret'",
                    "e$'x'ec",
                    "$'--env'",
                    "-$'-'env",
                    "'-'$'-'x",
                ],
                &["/bin/bash", "/bin/zsh"],
            ),
            (&["$\"--\""], &["/bin/bash"]),
        ];
        let mut asked = 0;
        for (words, shells) in spellings {
            for word in words {
                let read = as_the_shell_hands_it(word);
                assert!(
                    read != *word
                        && (COMPARED_WHOLE.contains(&read.as_ref()) || read.starts_with('-')),
                    "{word:?} read as {read:?}"
                );
                for shell in shells {
                    if let Some(said) = handed(shell, word) {
                        asked += 1;
                        assert_eq!(read, said, "{shell} hands {word:?} on as {said:?}");
                    }
                }
            }
        }
        assert!(asked > 0, "no shell answered");
        assert!(
            !log.exists(),
            "a stand-in ran: {:?}",
            std::fs::read_to_string(&log)
        );
        // A word that is no compared word and no option, one the shell builds, one it hands on
        // holding a blank, or one that leaves a quotation open, is left as it is written.
        for word in [
            "'x'",
            "'A=b'",
            "\"$D\"",
            "'--",
            "--'",
            "'--'$D",
            "\"-$D-\"",
            "-'-'$(a)",
            "-\"`a`\"",
            r"$'-x\ty'",
            r"-$'\n'",
            // Handed on holding a quote, a backslash or a part the shell would build, which a
            // second reading would take off: read bare, the word would not read the same again.
            r"-\\s",
            "-\"'\"x",
            r"$'-\x28'",
            r"$'-\x24x'",
        ] {
            assert_eq!(as_the_shell_hands_it(word), word);
        }
    }

    const FRONTS: [&str; 59] = [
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
        "watch x=1 x=1 ",
        "parallel x=1 x=1 ",
        "watch -n 1 a=1 b=2 c=3 ",
        "parallel -j1 a=1 b=2 c=3 ",
        "env -S \"x",
        "env -S 'x",
        "env -S \"-S'x",
        "env -S x\\",
        "env -S$'",
        "env -x ",
        "sudo -u root ",
        "nice -n 5 ",
        // A run whose first word that is not plain is an option's value, which a runner that
        // reads every word does not read as one of them (#9255).
        "watch -n x=$(x) x=1 ",
        "parallel -a x=1' x=1 ",
        "watch -n x=1' ",
        // Options read behind a coprocess and a runner that reads every word (#9255).
        "coproc env -i ",
        "watch -x ",
        "parallel -x ",
        "watch parallel -i ",
        // Options holding quotes, backslashes and empty pairs in runs of substitutions, behind
        // the wrappers and runners whose options are left out (#9219, #9255).
        "watch -c\"$(a<<A)$(a<<A)\" ",
        "watch -x$(a<<A)\"\"$(a<<A)\"\" ",
        "parallel -x'$(a<<A)$(a<<A)' ",
        "parallel -j1 -u$(a<<A)\\a$(a<<A) ",
        "flock -x f -s\"\"$(a<<A)$(a<<A) ",
        "script -q -c\"$(a<<A)\" ",
        "script -q$(a<<A)''$(a<<A) ",
        "coproc env -i\"$(a<<A)$(a<<A)\" ",
        "coproc env -u \"$(a<<A)\"\"\" ",
        // A `secret exec` whose verb is quoted, which the shell hands on bare (#9663). Last, so
        // that the seeds kept in `proptest-regressions` still name the fronts they did.
        "purlis 'secret' exec v ",
        "purlis persona secret ex\\ec ",
        // Options spelled with quotes, which the shell hands on bare (#9663).
        "purlis secret exec v --en''v A=b ",
        "sudo -\"u\" root ",
        "nice -\\n 5 ",
        "env -''S\"a\" ",
        // An option after one assignment, behind a runner (the #9784 review's find).
        "watch x=1 ",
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
            let saved = from.map_or(0, |from| from.index(Line::of(&text).len()));
            let found = mismatch(&text, saved, own_word, &steps);
            prop_assert!(found.is_none(), "{}", found.unwrap_or_default());
        }
    }

    /// Behind a coprocess and a runner that reads every word, the options are left out too, where
    /// what the coprocess and the runner read of them is the same without them (#9255). Each of
    /// these was placed whole at each substitution: 14 s and 31 s at 64 KB in release.
    #[test]
    fn options_behind_a_coprocess_or_a_runner_are_left_out_where_it_reads_the_same() {
        for own_word in [true, false] {
            each_prefix_agrees("watch -x$(a) -n 1 -x x ", own_word);
            each_prefix_agrees("watch -n 1 -c -x$(a) x ", own_word);
            each_prefix_agrees("watch -c -i -x x$(a) ", own_word);
            each_prefix_agrees("watch env -i -i -x$(a) ", own_word);
            each_prefix_agrees("parallel -x -j1 -u x ::: ", own_word);
            each_prefix_agrees("parallel -x -0 -a $(a) x ", own_word);
            each_prefix_agrees("parallel env -i -u x -i ::: -x$(a) ", own_word);
            each_prefix_agrees("flock -x -c$(a) x ", own_word);
            each_prefix_agrees("flock f -x -s env -i x ", own_word);
            each_prefix_agrees("coproc env -i -i$(a) x ", own_word);
            each_prefix_agrees("coproc -i { x; }", own_word);
            each_prefix_agrees("coproc N -i -i x ", own_word);
        }
        for (front, unit) in [
            ("coproc env ", "-x$(a<<A) "),
            ("coproc sudo env ", "-i$(a<<A) "),
            ("parallel ", "-x$(a<<A) "),
            ("parallel -j1 ", "-u$(a<<A) "),
            ("watch ", "-x$(a<<A) "),
            ("watch -n 1 ", "-c$(a<<A) "),
            ("watch parallel ", "-i "),
            ("flock -x f ", "-x$(a<<A) "),
        ] {
            let text = format!("{front}{}", unit.repeat(400));
            let line = Line::of(&text);
            let mut handed = Handed::new(0);
            for at in 0..line.len() {
                if line.starts_with(at, "$(") || line.starts_with(at, "-i") {
                    assert_eq!(
                        handed.runs(&line, at, false),
                        read_whole(&line, 0, at, false),
                        "{front}{unit} at {at}"
                    );
                }
            }
            each_prefix_agrees(&text[..text.len().min(400)], false);
            assert!(
                handed.program.words.len() <= 8,
                "{front}{unit}: {} words placed",
                handed.program.words.len()
            );
        }
    }

    /// A command of many options, each holding a substitution, is placed at each of them, and
    /// each placing read all the options before it, and each option the rest after it (#9240).
    /// The options change nothing the walk names, so they are left out of the words placed.
    #[test]
    fn options_that_change_no_program_are_left_out_of_the_words_placed() {
        // Behind a runner that reads the words after it, only where it reads them the same (the
        // proptest's find).
        for own_word in [true, false] {
            each_prefix_agrees("parallel env --chdir= ' ", own_word);
            each_prefix_agrees("watch env -x -x$(a<<A) -u x ", own_word);
            each_prefix_agrees("coproc env -i -i { x; }", own_word);
        }
        for front in ["env ", "sudo ", "env -x ", "sudo -u root env "] {
            for unit in ["-x$(a<<A) ", "-i$(a<<A) ", "-u $(a<<A) ", "-u x$(a<<A) "] {
                let text = format!("{front}{}", unit.repeat(400));
                let line = Line::of(&text);
                let mut handed = Handed::new(0);
                let mut answers = 0usize;
                for at in 0..line.len() {
                    if line.starts_with(at, "$(") {
                        assert_eq!(
                            handed.runs(&line, at, false),
                            read_whole(&line, 0, at, false),
                            "{front}{unit} at {at}"
                        );
                        answers += 1;
                    }
                }
                assert_eq!(answers, 400);
                each_prefix_agrees(&text[..text.len().min(400)], false);
                assert!(
                    handed.program.words.len() <= 8,
                    "{front}{unit}: {} words placed",
                    handed.program.words.len()
                );
            }
        }
    }
}
