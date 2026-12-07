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

/// What a word's first characters say it is to the walk.
#[derive(Clone, Copy, Default)]
enum Head {
    #[default]
    Start,
    /// A shell name so far, and a `+` after it.
    Name,
    Plus,
    /// `name=` or `name+=`.
    Assigns,
    /// No assignment, redirection, descriptor, flag or keyword, however it goes on.
    Other,
    /// Anything: the whole word has to be read.
    Unknown,
}

impl Head {
    fn then(self, c: char) -> Self {
        let name = c.is_ascii_alphabetic() || c == '_';
        match self {
            Self::Start if name => Self::Name,
            Self::Start if matches!(c, '"' | '\'' | '$' | '`' | '/' | '.') => Self::Other,
            Self::Start => Self::Unknown,
            Self::Name if name || c.is_ascii_digit() => Self::Name,
            Self::Name if c == '+' => Self::Plus,
            Self::Name | Self::Plus if c == '=' => Self::Assigns,
            // `name[…]=` is an element's assignment.
            Self::Name if c == '[' => Self::Unknown,
            Self::Name | Self::Plus => Self::Other,
            said => said,
        }
    }
}

/// [`Named`] for the prefixes of one join, shortest first.
#[derive(Default)]
struct Program {
    /// The whole words read, without a third assignment or later in a run of them: the walk to
    /// the program takes each such word and nothing else from it.
    words: Vec<String>,
    /// How many of `words`, and of the words after them, the leading redirections take.
    redirected: usize,
    /// Where the first word not yet in `words` starts.
    next: usize,
    /// How far the join has been looked at for the blank that ends that word.
    seen: usize,
    /// What the characters of that word seen so far say about it.
    head: Head,
    /// Whether it holds a `$`, a backtick or a `(` after its last `/`.
    marked: bool,
    /// The answer no later word changes, and whether a `--` among them would.
    settled: Option<(Named, bool)>,
}

impl Program {
    fn at(&mut self, joined: &Line, to: usize) -> Named {
        let chars = joined.chars();
        while self.seen < to {
            let c = chars[self.seen];
            if c == ' ' {
                let word = joined.slice(self.next, self.seen);
                self.next = self.seen + 1;
                self.push(word);
                self.head = Head::Start;
                self.marked = false;
            } else {
                self.head = self.head.then(c);
                self.marked = c != '/' && (self.marked || matches!(c, '$' | '`' | '('));
            }
            self.seen += 1;
        }
        // The word the prefix ends in. It is not copied to be compared or to be passed over: a
        // run of substitutions with no blank in it is one word, as long as the command.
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
        if self.settled.is_none() {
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
        // Behind assignments alone the walk reaches the last word as it began, and two kinds of
        // word are told by their characters: an assignment, which names nothing, and a word that
        // is no assignment and whose base holds a marked character, which is the program and is
        // no name.
        if rest.iter().all(|w| assigns(w)) {
            match self.head {
                // One ending in `=` too: no word follows it to be an array's `(`.
                Head::Assigns => return Named::default(),
                // But for a `$` alone, which is a keyword.
                Head::Other if self.marked && tail != ['$'] => {
                    return Named {
                        name: None,
                        stands: true,
                    };
                }
                _ => {}
            }
        }
        let last = tail.iter().collect::<String>();
        placed(rest, Some(last).filter(|w| !w.is_empty())).0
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
    const PIECES: [&str; 64] = [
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
    ];

    #[test]
    fn each_prefix_of_a_command_is_answered_as_that_prefix_read_whole() {
        let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
        let mut below = |n: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % n as u64) as usize
        };
        let fronts = [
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
        ];
        for round in 0..1_500 {
            let mut text = fronts[round % fronts.len()].to_owned();
            for _ in 0..1 + below(24) {
                text.push_str(PIECES[below(PIECES.len())]);
                // The later rounds make long words, with few blanks among them.
                let blank = if round < 750 {
                    below(3) != 0
                } else {
                    below(8) == 0
                };
                if blank {
                    text.push(' ');
                }
            }
            let line = Line::of(&text);
            let saved = if round % 3 == 0 { below(line.len()) } else { 0 };
            let own_word = round % 2 == 0;
            let mut handed = Handed::new(saved);
            let mut at = saved;
            while at <= line.len() {
                assert_eq!(
                    handed.runs(&line, at, own_word),
                    read_whole(&line, saved, at, own_word),
                    "{text:?} from {saved} to {at}"
                );
                at += 1 + below(2);
            }
        }
    }
}
