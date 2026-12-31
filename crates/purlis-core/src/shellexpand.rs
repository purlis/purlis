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
//! * [`with_braces_expanded`]: the line with each word that holds a brace written out as the
//!   words the shell makes of it. The words are the ones [`shellseg::segment_readings`] lexes,
//!   each read from its source spelling and put back where it stands, so a redirection, a
//!   substitution, a comment or a loop around it is read by the lexer every arm reads by. A
//!   script handed to a shell ([`shellwrap::scripts_handed_on`]: `sh -c`, `eval`, a here-string)
//!   is read the same way and put back quoted, and a heredoc's body is read where a shell runs
//!   it and left as data where only another language does ([`heredoc::heredoc_layout`]); so is
//!   a script a `find` runs. A brace the shells read differently anywhere on the line (a quoted,
//!   escaped or `$` end, a `$…` or a backquote among a brace's dots, which zsh writes out
//!   before it reads the brace, a step, a `+` sign) or one past [`MOST_WORDS`] words makes the
//!   line one the gate cannot read;
//! * [`with_redirections_last`]: the line with each redirection that stands before a word of its
//!   command written after the command's last word (#10319). The shell takes a redirection out of
//!   a command's words wherever it stands (`git 2>&1 push` runs `push`), and an arm that looks a
//!   word up by its place, git's subcommand, a flag's value or a shell's script, reads the
//!   operator there. Its operator, its target and what they mean are the same after the words;
//!   Where a `{name}` stands glued to the operator, which bash 4 and zsh read as a descriptor and
//!   bash 3.2 and sh as a word of the command, both are written (#10768);
//! * [`programs_named`]: the line with each command a package runner, or a program that sets up
//!   its environment, is handed (`npx cross-env A=1 git push`) written in place of the runner, a
//!   script one is handed on a line of its own, and a shell or an interpreter installed under a
//!   name with its version (`bash-5.2`) by its plain name (#10768);
//! * [`with_xargs_words_filled`]: a command `xargs` places its input into (`-I`, `-J`, `-i`,
//!   `--replace`) or appends it to, written once for each word an arm reads by name (every
//!   subcommand git runs as its own, a program, a forge's host) and with the flags that write,
//!   where it places a whole word. One that places part of a word, or a whole script, in git,
//!   ssh, a forge's CLI or a shell, or that a shell may run as a program it cannot see, makes
//!   the line one the gate cannot read. Each is read again in each script a shell is handed.
//!
//! No text made here is longer than [`guardcaps::MAX_COMMAND_BYTES`], and all of them together
//! hold no more than [`DERIVED_BYTES`]: past either the line is one the gate cannot read. Each
//! is asked only where it differs from the line, so an ordinary line costs one scan.

use crate::guardcaps;
use crate::heredoc;
use crate::shellseg;
use crate::shellwrap;

/// The most words one word's braces may make before the line is read as unreadable.
pub const MOST_WORDS: usize = 1024;

/// The programs whose words the arms read by name, beside the shells ([`reads_names`]): a word `xargs` places in one of them is
/// written out.
const NAMES_READ: &[&str] = &[
    "git", "ssh", "scp", "sftp", "gh", "glab", "purlis", "charter", "env", "xargs",
];

/// Programs [`shellwrap`] does not peel that may run, as a command or a script, a word they are
/// handed: a word `xargs` places in one, or appends to one, is one the gate cannot write out.
/// The forge CLIs and `purlis` (a `secret exec`, an alias, an extension) are read apart.
#[rustfmt::skip]
const RUNS_WHAT_IT_IS_HANDED: &[&str] = &[
    "su", "runuser", "chroot", "nsenter", "unshare", "strace", "ltrace", "dtruss", "firejail",
    "bwrap", "sandbox-exec", "docker", "podman", "kubectl", "tmux", "screen", "expect", "python",
    "python3", "pypy", "perl", "ruby", "node", "php", "osascript", "awk", "gawk", "nawk", "cross-env",
    "dotenv", "env-cmd", "concurrently", "npm-run-all", "run-s", "run-p",
];

/// Programs that run the package their first word names, the words after it its own: `npx
/// vitest run` runs `vitest`. `pipx` names it after its `run`.
const PACKAGE_RUNNERS: &[&str] = &["npx", "bunx", "pnpx", "uvx", "pipx"];

/// Programs that run the command they are handed, each with the words that ask it to, `""` where
/// the command may follow its options at once: the package runners, and the programs that set up
/// an environment first. A command a runner finds in a package is read as the program of its
/// name.
const RUNNERS: &[(&str, &[&str])] = &[
    ("npx", &[""]),
    ("pnpx", &[""]),
    ("bunx", &[""]),
    ("uvx", &[""]),
    ("pipx", &["run"]),
    ("npm", &["exec", "x"]),
    ("pnpm", &["exec", "dlx", ""]),
    ("yarn", &["exec", "dlx", "run", ""]),
    ("bun", &["x", "run"]),
    ("uv", &["run", "tool run"]),
    ("poetry", &["run"]),
    ("pipenv", &["run"]),
    ("pdm", &["run"]),
    ("bundle", &["exec"]),
    ("mise", &["exec", "x"]),
    ("cross-env", &[""]),
    ("cross-env-shell", &[""]),
    ("dotenv", &[""]),
    ("dotenv-cli", &[""]),
    ("dotenvx", &["run"]),
    ("env-cmd", &[""]),
    ("concurrently", &[""]),
];

/// The options of [`RUNNERS`] that take no value, so the word after one is the command: any
/// other may take it.
const RUNNER_SWITCHES: &[&str] = &[
    "-y",
    "--yes",
    "--no-install",
    "-q",
    "--quiet",
    "-s",
    "--silent",
];

/// The programs installed under a name with their version (`zsh-5.9`, `python3.12`), by the name
/// without it, that [`plain_name`] reads.
const VERSIONED: &[&str] = &[
    "sh", "bash", "zsh", "ksh", "dash", "fish", "python", "pypy", "perl", "ruby", "node", "php",
];

/// `word`, a program's or a package's, by the name the lists here hold: its base name, without
/// the version a package is asked for (`cross-env@7`) or one of [`VERSIONED`] is installed under.
fn plain_name(word: &str) -> String {
    let mut name = shellwrap::base_lower(word);
    if let Some(at) = name.find('@').filter(|&at| at > 0) {
        name.truncate(at);
    }
    let stem = name.trim_end_matches(|c: char| c.is_ascii_digit() || matches!(c, '.' | '_' | '-'));
    if stem.len() < name.len()
        && VERSIONED.contains(&stem)
        && !is_a_shell(&name)
        && !RUNS_WHAT_IT_IS_HANDED.contains(&name.as_str())
    {
        return stem.to_owned();
    }
    name
}

/// Where the command that `words`, from `from` on, hand a runner may start: past its options and
/// assignments. More than one place where an option may take the word after it. `true` beside
/// them where the words run out first, so the next word may be the command.
fn command_places(words: &[String], from: usize) -> (Vec<usize>, bool) {
    let mut places = Vec::new();
    let mut may_be_a_value = false;
    for (k, word) in words.iter().enumerate().skip(from) {
        if word == "--" {
            if k + 1 < words.len() {
                places.push(k + 1);
            }
            return (places, k + 1 == words.len());
        }
        if word.len() > 1 && word.starts_with('-') {
            may_be_a_value = !word.contains('=') && !RUNNER_SWITCHES.contains(&word.as_str());
        } else if shellwrap::is_env_assignment(word) {
            may_be_a_value = false;
        } else {
            places.push(k);
            if !may_be_a_value {
                return (places, false);
            }
            may_be_a_value = false;
        }
    }
    (places, true)
}

/// What one of [`RUNNERS`] is handed.
#[derive(Debug, Default, PartialEq, Eq)]
struct Handed {
    /// Where the command it runs may start in its argv ([`command_places`]).
    places: Vec<usize>,
    /// Its words run out before a command: words added after them may be one.
    open: bool,
    /// Each word of its own that holds a blank, which it runs, or may run, as a script
    /// (`npx -c 'git push'`).
    scripts: Vec<String>,
}

/// What the command `argv`, its program first, hands a runner of [`RUNNERS`]: `None` for another
/// program, or for one asked to do something else (`npm install`).
fn handed_to_a_runner(argv: &[String]) -> Option<Handed> {
    let program = plain_name(argv.first()?);
    let (_, asks) = RUNNERS.iter().find(|(name, _)| *name == program)?;
    let (firsts, open) = command_places(argv, 1);
    let asked = firsts.iter().find_map(|&k| {
        asks.iter().filter(|ask| !ask.is_empty()).find_map(|ask| {
            let words: Vec<&str> = ask.split(' ').collect();
            let said = argv.get(k..k + words.len())?;
            (said == words).then_some(k + words.len())
        })
    });
    let (places, open) = match asked {
        Some(from) => command_places(argv, from),
        None if asks.contains(&"") || open => (firsts, open),
        None => return None,
    };
    // Up to the command itself, whose own words are its own; `concurrently` runs each of its.
    let until = match places.last() {
        Some(&last) if !open && program != "concurrently" => last + 1,
        _ => argv.len(),
    };
    let scripts = argv[1..until]
        .iter()
        .map(|word| match word.split_once('=') {
            Some((option, value)) if option.starts_with('-') => value,
            _ => word,
        })
        .filter(|word| word.contains(char::is_whitespace))
        .map(str::to_owned)
        .collect();
    Some(Handed {
        places,
        open,
        scripts,
    })
}

/// The command a package runner `program` given `args` runs, from the package's name: `None`
/// where it names none plainly (an option first, a word the shell fills, a placed word), so
/// that what it is handed may be the package.
fn package_command<'a>(program: &str, args: &'a [String]) -> Option<&'a [String]> {
    let from = usize::from(program == "pipx");
    if program == "pipx" && args.first().is_none_or(|word| word != "run") {
        return None;
    }
    let package = args.get(from)?;
    let plain = !package.is_empty()
        && !package.starts_with('-')
        && !package.contains(PLACED)
        && !package.contains(['$', '`', '"', '\'', '\\', '*', '?', '[', '{']);
    plain.then(|| &args[from..])
}

/// What [`with_braces_expanded`] makes of a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expanded {
    /// No brace in it expands.
    Same,
    /// The line with its brace expansions written out as their words.
    To(String),
    /// A brace in it makes more than [`MOST_WORDS`] words, is one the shells read differently, or
    /// the line would grow past [`guardcaps::MAX_COMMAND_BYTES`].
    Unreadable,
}

/// The other texts the git and credential arms read `cmd` as (the module's doc), each differing
/// from it; `None` where `cmd` is one they cannot be asked of whole ([`Expanded::Unreadable`]).
///
/// What the lexer meets while this looks for words to write out (a script read with a placed
/// word in it, say) is not told to the caller's [`shellseg::unread_within`]: it says nothing of
/// the line, which the arms read and tell of themselves, as they do of each text given here.
/// Where this cannot read what it must, it answers `None`.
pub fn readings(cmd: &str) -> Option<Vec<String>> {
    shellseg::unread_within(|| readings_of(cmd)).0
}

/// The most bytes all the texts [`readings`] makes of one line may hold together: twice the
/// largest command the gate reads. A line whose texts would hold more is one the gate cannot
/// read, so a line of many `xargs` costs no more than this however many it has.
pub const DERIVED_BYTES: usize = 2 * guardcaps::MAX_COMMAND_BYTES;

/// [`readings`], its lexer's unread parts told to the caller.
fn readings_of(cmd: &str) -> Option<Vec<String>> {
    let mut room = DERIVED_BYTES;
    let expanded = match with_braces_expanded(cmd) {
        Expanded::Same => None,
        Expanded::To(text) => Some(text),
        Expanded::Unreadable => return None,
    };
    if let Some(text) = &expanded {
        room = room.checked_sub(text.len())?;
    }
    let line = expanded.as_deref().unwrap_or(cmd);
    let named = programs_named(line, 0, &mut std::collections::HashSet::new()).ok()?;
    // What a pipe hands a shell, and what steers a git, is read of the whole line, which the
    // caller asks of `cmd` alone: a program named here may be that shell (#10768).
    if named
        .as_deref()
        .is_some_and(|named| guardcaps::steering_refusal(named).is_some())
    {
        return None;
    }
    let mut made: Vec<String> = Vec::new();
    for text in std::iter::once(line).chain(named.as_deref()) {
        for descriptors in [
            Descriptors::Named,
            Descriptors::Numbered,
            Descriptors::OneDigit,
        ] {
            // Each differs from the first only where the characters show it may.
            let differs = match descriptors {
                Descriptors::Named => true,
                Descriptors::Numbered => a_brace_closes_at_an_operator(text),
                Descriptors::OneDigit => a_descriptor_may_be_a_word(text),
            };
            if !differs {
                continue;
            }
            let moved = with_redirections_last(text, descriptors).ok()?;
            made.extend(moved.filter(|moved| !made.contains(moved)));
        }
    }
    made.extend(named);
    for text in &made {
        room = room.checked_sub(text.len())?;
    }
    let mut out = Vec::new();
    for text in std::iter::once(cmd)
        .chain(expanded.as_deref())
        .chain(made.iter().map(String::as_str))
    {
        out.extend(xargs_filled(text, &mut room)?);
        if text.contains("xargs") {
            for script in handed_scripts(text, 0)? {
                out.extend(xargs_filled(&script, &mut room)?);
            }
        }
    }
    out.extend(expanded);
    out.extend(made);
    Some(out)
}

/// Which words glued to a redirection's operator are its descriptor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Descriptors {
    /// A number, or a `{name}`, as bash 4 and zsh read one.
    Named,
    /// A number alone, as bash 3.2 and sh do: a `{name}` is a word of the command.
    Numbered,
    /// A `{name}`, or a number of one digit with nothing between it and the operator, as zsh
    /// reads one: any other number is a word. And none before `&>`, as bash reads it (#10768).
    OneDigit,
}

impl Descriptors {
    /// Whether the bare `word`, spelled `source`, glued to `operator`, is its descriptor.
    fn holds(self, word: &str, source: &str, operator: &str) -> bool {
        shellwrap::is_descriptor(word)
            && match self {
                Descriptors::Named => true,
                Descriptors::Numbered => !word.starts_with('{'),
                Descriptors::OneDigit => {
                    !operator.starts_with('&') && (word.starts_with('{') || source.len() == 1)
                }
            }
    }
}

/// Whether a `}` of `text` may stand glued to a redirection's operator, whatever quotes and
/// continued lines stand between the two: read of the characters alone. A string in ANSI-C
/// quotes may spell one.
fn a_brace_closes_at_an_operator(text: &str) -> bool {
    if text.contains("$'") {
        return true;
    }
    let mut after_a_brace = false;
    for c in text.chars() {
        match c {
            '<' | '>' if after_a_brace => return true,
            '"' | '\'' | '\\' | '\n' => {}
            _ => after_a_brace = c == '}',
        }
    }
    false
}

/// Whether `text` may hold a descriptor [`Descriptors::OneDigit`] reads as a word: two digits
/// before an operator, one that a quote or a continued line parts from it, or a digit or a `}`
/// before `&>`. Read of the characters alone, as [`a_brace_closes_at_an_operator`] is.
fn a_descriptor_may_be_a_word(text: &str) -> bool {
    if text.contains("$'") {
        return true;
    }
    let (mut digits, mut parted, mut brace) = (0, false, false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '<' | '>' if digits > 1 || (digits == 1 && parted) => return true,
            '&' if chars.peek() == Some(&'>') && (digits > 0 || brace) => return true,
            '"' | '\'' | '\\' | '\n' => parted = true,
            c if c.is_ascii_digit() => {
                digits += 1;
                brace = false;
            }
            _ => (digits, parted, brace) = (0, false, c == '}'),
        }
    }
    false
}

/// Where each redirection of the segment `reading` stands among its [`Reading::own`] words, as
/// the first word of it (its descriptor, where one is glued to the operator) and the one past
/// its target. A quoted operator is a word, and so is a quoted descriptor.
///
/// [`Reading::own`]: shellseg::Reading::own
fn redirections_of(reading: &shellseg::Reading, descriptors: Descriptors) -> Vec<(usize, usize)> {
    let own = &reading.own;
    let mut out: Vec<(usize, usize)> = Vec::new();
    let mut k = 0;
    while k < own.len() {
        if !reading.own_bare[k] || !shellwrap::is_redirection(&own[k]) {
            k += 1;
            continue;
        }
        let taken = out.last().map_or(0, |&(_, end)| end);
        let from = if k > taken
            && reading.own_glued[k]
            && reading.own_bare[k - 1]
            && descriptors.holds(&own[k - 1], &reading.own_source[k - 1], &own[k])
        {
            k - 1
        } else {
            k
        };
        // `<<- E`: the lexer gives the `-` of the operator as a word of its own. One that stands
        // apart, or is quoted, is the delimiter (`<< - E`, #10768).
        let dash = own[k] == "<<"
            && own.get(k + 1).is_some_and(|word| word == "-")
            && reading.own_glued[k + 1]
            && reading.own_bare[k + 1];
        let end = (k + 2 + usize::from(dash)).min(own.len());
        out.push((from, end));
        k = end;
    }
    out
}

/// The words of `reading`'s command that are of none of `redirections`, by their index.
fn command_words(
    reading: &shellseg::Reading,
    redirections: &[(usize, usize)],
) -> impl DoubleEndedIterator<Item = usize> {
    let mut redirected = vec![false; reading.own.len()];
    for &(from, end) in redirections {
        redirected[from..end].fill(true);
    }
    (0..reading.own.len()).filter(move |&k| !redirected[k])
}

/// How many times [`with_redirections_last`] reads a line again for a command inside another's
/// words: one for each substitution the gate reads one inside another.
const MOST_PASSES: usize = guardcaps::MAX_NESTING + 1;

/// **`cmd` with each redirection that stands before a word of its command written after the
/// command's last word** (the module's doc), in it and in each script it hands a shell; `None`
/// where none does, and [`Stop`] where the shells read one differently or a command stands too
/// deep. The redirections of one command keep their order.
fn with_redirections_last(cmd: &str, descriptors: Descriptors) -> Result<Option<String>, Stop> {
    redirections_last(cmd, 0, descriptors, &mut std::collections::HashSet::new())
}

/// Whether a line of `cmd` that is no heredoc's data may hold a redirection with a word of its
/// command after it: read of the characters alone, so a line whose redirections all come last
/// (`cat > f <<'E'`, `make 2>&1 | tail`) is not lexed again for nothing. A target or a next
/// character this cannot tell at sight counts as one.
fn a_word_may_follow_a_redirection(cmd: &str) -> bool {
    if !cmd.contains(['<', '>']) || is_a_message_in_one_heredoc(cmd) {
        return false;
    }
    let lines: Vec<&str> = cmd.split('\n').collect();
    let follows: Vec<usize> = (0..lines.len())
        .filter(|&k| a_word_follows_one_on(lines[k]))
        .collect();
    // Which lines are data is the costly question, asked only where one of them may matter.
    if follows.is_empty() {
        return false;
    }
    let data = data_lines(cmd, lines.len());
    follows.iter().any(|&k| !data[k])
}

/// The commands [`is_a_message_in_one_heredoc`] knows to read their stdin, or a word, as prose.
const TAKES_A_MESSAGE: &[&str] = &[
    "git commit ",
    "gh pr ",
    "gh issue ",
    "glab mr ",
    "glab issue ",
];

/// Whether `cmd` is one of [`TAKES_A_MESSAGE`] handed one heredoc with a quoted delimiter that
/// ends its line, on its stdin or as `"$(cat <<'E'`, and nothing after it: a commit message or a
/// request's body, told from its characters in one pass, so that the prose in it, however it
/// writes `<` or `>`, has the gate read no text again (#10053). Anything else is no such line.
fn is_a_message_in_one_heredoc(cmd: &str) -> bool {
    let Some((first, rest)) = cmd.split_once('\n') else {
        return false;
    };
    let Some((opener, delimiter)) = first.split_once("<<") else {
        return false;
    };
    let Some(delimiter) = delimiter
        .strip_prefix('\'')
        .and_then(|word| word.strip_suffix('\''))
        .filter(|word| !word.is_empty() && word.bytes().all(|b| b.is_ascii_alphanumeric()))
    else {
        return false;
    };
    let (opener, closes) = match opener.strip_suffix("\"$(cat ") {
        Some(opener) => (opener, ")\""),
        None => (opener, ""),
    };
    // With no character that parts, fills in or escapes a word, a quote runs to its like.
    let mut quote = None;
    for c in opener.chars() {
        match (quote, c) {
            (_, '<' | '>' | '|' | ';' | '&' | '$' | '`' | '(' | ')' | '\\' | '#' | '!') => {
                return false;
            }
            (None, '\'' | '"') => quote = Some(c),
            (Some(open), c) if c == open => quote = None,
            _ => {}
        }
    }
    if quote.is_some() || !TAKES_A_MESSAGE.iter().any(|call| opener.starts_with(call)) {
        return false;
    }
    let mut lines = rest.split('\n');
    lines.any(|line| line == delimiter) && lines.collect::<Vec<_>>().join("\n").trim() == closes
}

/// [`a_word_may_follow_a_redirection`], of one line.
fn a_word_follows_one_on(line: &str) -> bool {
    let blank = |c: char| c == ' ' || c == '\t';
    let operator = |c: char| matches!(c, '<' | '>' | '&' | '|' | '!');
    let mut rest = line;
    while let Some(at) = rest.find(['<', '>']) {
        // A process substitution is a word (`<(sort a)`), and what stands in it is read on.
        if rest[at + 1..].starts_with('(') {
            rest = &rest[at + 2..];
            continue;
        }
        let after = rest[at..]
            .trim_start_matches(operator)
            .trim_start_matches(blank);
        let ends = after
            .find(|c: char| blank(c) || matches!(c, '|' | ';' | '&' | ')' | '<' | '>'))
            .unwrap_or(after.len());
        let (target, next) = after.split_at(ends);
        let quote_open = ['\'', '"']
            .iter()
            .any(|&quote| target.matches(quote).count() % 2 == 1);
        if target.is_empty() || quote_open || target.contains(['\\', '$', '`', '(', '{']) {
            return true;
        }
        let word = next.trim_start_matches(blank);
        let no_word = word.is_empty()
            || word.starts_with(['|', ';', '&', ')', '#'])
            || word
                .trim_start_matches(|c: char| c.is_ascii_digit())
                .starts_with(['<', '>']);
        if !no_word {
            return true;
        }
        rest = next;
    }
    false
}

/// [`with_redirections_last`], `level` scripts deep. `seen` holds the scripts and the bodies
/// written on lines of their own already.
fn redirections_last(
    cmd: &str,
    level: usize,
    descriptors: Descriptors,
    seen: &mut std::collections::HashSet<String>,
) -> Result<Option<String>, Stop> {
    if !a_word_may_follow_a_redirection(cmd) {
        return Ok(None);
    }
    let mut text: Option<String> = None;
    for _ in 0..=MOST_PASSES {
        let Some(next) =
            redirections_moved(text.as_deref().unwrap_or(cmd), level, descriptors, seen)?
        else {
            return Ok(text);
        };
        if next.len() > guardcaps::MAX_COMMAND_BYTES {
            return Err(Stop);
        }
        text = Some(next);
    }
    Err(Stop)
}

/// One pass of [`redirections_last`]: each innermost command that has a redirection to move, and
/// each script, written anew. A command around one is left to the next pass. The body of a
/// substitution in double quotes, which the lexer keeps in its word, is written on a line of its
/// own, as the arms read it.
fn redirections_moved(
    cmd: &str,
    level: usize,
    descriptors: Descriptors,
    seen: &mut std::collections::HashSet<String>,
) -> Result<Option<String>, Stop> {
    let text = shellseg::unbacktick(cmd);
    let chars: Vec<char> = text.chars().collect();
    let newlines: Vec<usize> = (0..chars.len()).filter(|&k| chars[k] == '\n').collect();
    let data = data_lines(cmd, newlines.len() + 1);
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    let mut lines = String::new();
    for reading in shellseg::segment_readings(cmd) {
        let span = |k: usize| reading.own_span.get(k).copied().flatten();
        if span(0).is_some_and(|(start, _)| data.get(line_of(&newlines, start)) == Some(&true)) {
            continue;
        }
        if let Some(edit) = moved_in(&reading, &chars, descriptors)? {
            edits.push(edit);
        }
        for script in scripts_of(&reading.own) {
            let at = reading.own.iter().position(|word| *word == script);
            let place = at.and_then(span);
            if (place.is_none() && seen.contains(&script))
                || !a_word_may_follow_a_redirection(&script)
            {
                continue;
            }
            if level >= MOST_LEVELS {
                return Err(Stop);
            }
            let moved = redirections_last(&script, level + 1, descriptors, seen)?;
            match (place, moved) {
                (Some((start, end)), Some(moved)) => edits.push((start, end, quoted(&moved))),
                (Some(_), None) => {}
                // `eval`'s words joined: read as the script on a line of its own.
                (None, moved) => {
                    seen.insert(script);
                    lines.extend(moved.map(|moved| format!("\n{moved}")));
                }
            }
        }
    }
    for body in crate::shellsubst::in_double_quotes(cmd).bodies {
        if seen.contains(&body) || !a_word_may_follow_a_redirection(&body) {
            continue;
        }
        if level >= MOST_LEVELS {
            return Err(Stop);
        }
        let moved = redirections_last(&body, level + 1, descriptors, seen)?;
        seen.insert(body);
        lines.extend(moved.map(|moved| format!("\n{moved}")));
    }
    let innermost = innermost(edits);
    if innermost.is_empty() && lines.is_empty() {
        return Ok(None);
    }
    Ok(Some(with_edits(&chars, innermost) + &lines))
}

/// The edits of `edits` that hold no other. Spans stand apart or one in another: one that holds
/// the next to start is around it.
fn innermost(mut edits: Vec<(usize, usize, String)>) -> Vec<(usize, usize, String)> {
    edits.sort_by_key(|edit| (edit.0, std::cmp::Reverse(edit.1)));
    (0..edits.len())
        .filter(|&k| edits.get(k + 1).is_none_or(|next| next.0 >= edits[k].1))
        .map(|k| edits[k].clone())
        .collect()
}

/// Whether `cmd` may name one of [`RUNNERS`], or one of [`VERSIONED`] with its version: read of
/// the characters alone, so a line that names none is not lexed again.
fn may_name_a_runner(cmd: &str) -> bool {
    if is_a_message_in_one_heredoc(cmd) {
        return false;
    }
    let text = shellwrap::prefilter_text(cmd);
    let ends = |name: &str, ends: &dyn Fn(&str) -> bool| {
        text.match_indices(name)
            .any(|(at, _)| ends(&text[at + name.len()..]))
    };
    let a_word_ends =
        |rest: &str| rest.starts_with(|c: char| c.is_whitespace() || matches!(c, '@' | '<' | '>'));
    let a_version = |rest: &str| {
        rest.trim_start_matches(['-', '_'])
            .starts_with(|c: char| c.is_ascii_digit())
    };
    RUNNERS.iter().any(|(name, _)| ends(name, &a_word_ends))
        || VERSIONED.iter().any(|name| ends(name, &a_version))
}

/// **`cmd` with each command one of [`RUNNERS`] is handed written in place of the runner, and
/// each of [`VERSIONED`] by its plain name** (the module's doc), in it and in each script it
/// hands a shell, `level` scripts deep; `None` where nothing changes, and [`Stop`] where one
/// stands too deep. `seen` holds the scripts and bodies written on lines of their own already.
fn programs_named(
    cmd: &str,
    level: usize,
    seen: &mut std::collections::HashSet<String>,
) -> Result<Option<String>, Stop> {
    if !may_name_a_runner(cmd) {
        return Ok(None);
    }
    if level > MOST_LEVELS {
        return Err(Stop);
    }
    let mut text: Option<String> = None;
    // A runner may run another (`npx npx git push`): each pass takes one away.
    for _ in 0..=MOST_LEVELS {
        let Some(next) = programs_named_once(text.as_deref().unwrap_or(cmd), level, seen)? else {
            return Ok(text);
        };
        if next.len() > guardcaps::MAX_COMMAND_BYTES {
            return Err(Stop);
        }
        text = Some(next);
    }
    Err(Stop)
}

/// One pass of [`programs_named`].
fn programs_named_once(
    cmd: &str,
    level: usize,
    seen: &mut std::collections::HashSet<String>,
) -> Result<Option<String>, Stop> {
    let text = shellseg::unbacktick(cmd);
    let chars: Vec<char> = text.chars().collect();
    let newlines: Vec<usize> = (0..chars.len()).filter(|&k| chars[k] == '\n').collect();
    let data = data_lines(cmd, newlines.len() + 1);
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    // The scripts with no word of their own to write them in.
    let mut apart: Vec<String> = Vec::new();
    for reading in shellseg::segment_readings(cmd) {
        let span = |k: usize| reading.own_span.get(k).copied().flatten();
        if span(0).is_some_and(|(start, _)| data.get(line_of(&newlines, start)) == Some(&true)) {
            continue;
        }
        let at: Vec<usize> =
            command_words(&reading, &redirections_of(&reading, Descriptors::Named)).collect();
        let words: Vec<String> = at.iter().map(|&k| reading.own[k].clone()).collect();
        let argv = shellwrap::split_env_chdir(&words).argv;
        // Where the program stands among the segment's words, past its wrappers.
        let program = words
            .len()
            .checked_sub(argv.len())
            .filter(|&head| head < words.len() && words[head..] == argv)
            .and_then(|head| Some((head, span(at[head])?)));
        if let Some((head, (start, end))) = program {
            let name = plain_name(&argv[0]);
            let handed = handed_to_a_runner(&argv);
            let command = handed.iter().flat_map(|handed| &handed.places).find(|&&k| {
                let name = plain_name(&argv[k]);
                reads_names(&name)
                    || shellwrap::is_wrapper(&name)
                    || name == "find"
                    || RUNNERS.iter().any(|(runner, _)| *runner == name)
            });
            if let Some((from, _)) = command.and_then(|&k| span(at[head + k])) {
                edits.push((start, from, String::new()));
            } else if name != shellwrap::base_lower(&argv[0])
                // What an interpreter is given is read only where `xargs` hands it.
                && (is_a_shell(&name) || handed.is_some() || cmd.contains("xargs"))
            {
                edits.push((start, end, name));
            }
            apart.extend(handed.into_iter().flat_map(|handed| handed.scripts));
        }
        for script in scripts_of(&reading.own) {
            let place = reading.own.iter().position(|word| *word == script);
            match place.and_then(span) {
                Some((start, end)) => {
                    if let Some(named) = programs_named(&script, level + 1, seen)? {
                        edits.push((start, end, quoted(&named)));
                    }
                }
                // `eval`'s words joined: read as the script on a line of its own.
                None if may_name_a_runner(&script) => apart.push(script),
                None => {}
            }
        }
    }
    let bodies = crate::shellsubst::in_double_quotes(cmd).bodies;
    apart.extend(bodies.into_iter().filter(|body| may_name_a_runner(body)));
    let mut lines = String::new();
    for script in apart {
        if !seen.insert(script.clone()) {
            continue;
        }
        let named = programs_named(&script, level + 1, seen)?;
        lines.push('\n');
        lines.push_str(named.as_deref().unwrap_or(&script));
    }
    let innermost = innermost(edits);
    if innermost.is_empty() && lines.is_empty() {
        return Ok(None);
    }
    Ok(Some(with_edits(&chars, innermost) + &lines))
}

/// The edit of `chars` that writes the redirections of `reading`'s command after its last word:
/// from the first of them to that word. `None` where no word follows one, or nothing measured
/// its words.
fn moved_in(
    reading: &shellseg::Reading,
    chars: &[char],
    descriptors: Descriptors,
) -> Result<Option<(usize, usize, String)>, Stop> {
    let redirections = redirections_of(reading, descriptors);
    let Some(&(first, _)) = redirections.first() else {
        return Ok(None);
    };
    let Some(last) = command_words(reading, &redirections).next_back() else {
        return Ok(None);
    };
    if last < first {
        return Ok(None);
    }
    let span = |k: usize| reading.own_span.get(k).copied().flatten();
    let (Some((start, _)), Some((_, end))) = (span(first), span(last)) else {
        return Ok(None);
    };
    let blank = |c: char| c == ' ' || c == '\t';
    let mut words = String::new();
    let mut moved = String::new();
    let mut from = start;
    // One blank where a redirection stood between two, so that a line grows by none.
    let join = |words: &mut String, more: &[char]| {
        let before = words.chars().next_back().or_else(|| {
            let before = start.checked_sub(1)?;
            chars.get(before).copied()
        });
        let parted = before.is_none_or(blank);
        match more {
            [first, rest @ ..] if parted && blank(*first) => words.extend(rest),
            [first, ..] if !parted && !blank(*first) => {
                words.push(' ');
                words.extend(more);
            }
            _ => words.extend(more),
        }
    };
    for &(k, past) in redirections.iter().filter(|&&(k, _)| k < last) {
        // `>! f` writes `f` in zsh and `!` in bash, where `f` is then a word.
        if past - k >= 2 && reading.own[past - 1] == "!" {
            return Err(Stop);
        }
        let (Some((opens, _)), Some((_, closes))) = (span(k), span(past - 1)) else {
            return Ok(None);
        };
        if opens < from || closes < opens || closes > end {
            return Ok(None);
        }
        join(&mut words, &chars[from..opens]);
        moved.push(' ');
        moved.extend(&chars[opens..closes]);
        from = closes;
    }
    join(&mut words, &chars[from..end]);
    // A heredoc's body follows the line in its operator's order, which moving one past another
    // changes.
    if moved.contains("<<") && words.contains("<<") {
        return Err(Stop);
    }
    Ok(Some((start, end, words + &moved)))
}

/// Whether a `{` of `cmd` that may open a brace stands outside a heredoc's body no shell runs
/// ([`data_lines`]): a line whose only braces are data, as a commit message's, is read as
/// written, and no reader lexes it again for nothing (#10221's cold reads). A `{` right after a
/// `$` opens a parameter (`${x:-y}`), which neither shell expands as a brace; one nested in it
/// still counts.
fn a_brace_stands_outside_data(cmd: &str) -> bool {
    let mut after_dollar = false;
    let mut may_open = false;
    for c in cmd.chars() {
        if c == '{' && !after_dollar {
            may_open = true;
            break;
        }
        after_dollar = c == '$';
    }
    if !may_open {
        return false;
    }
    if !cmd.contains("<<") {
        return true;
    }
    let lines: Vec<&str> = cmd.split('\n').collect();
    let data = data_lines(cmd, lines.len());
    lines
        .iter()
        .zip(&data)
        .any(|(line, &data)| !data && line.contains('{'))
}

/// How many scripts deep, a script handed to a shell in one, a brace is still read.
const MOST_LEVELS: usize = 4;

/// **`cmd` with each word that holds a brace written out as the shell's words** (the module's
/// doc).
pub fn with_braces_expanded(cmd: &str) -> Expanded {
    if !a_brace_stands_outside_data(cmd) {
        return Expanded::Same;
    }
    match expanded_text(cmd, 0, false) {
        Err(Stop) => Expanded::Unreadable,
        Ok(None) => Expanded::Same,
        Ok(Some(text)) if text.len() > guardcaps::MAX_COMMAND_BYTES => Expanded::Unreadable,
        Ok(Some(text)) => Expanded::To(text),
    }
}

/// The line cannot be read whole: a brace in it is too large or one the shells read differently,
/// or a word `xargs` places is one the gate cannot write out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Stop;

/// `cmd`, `level` scripts deep, with each brace written out; `None` where nothing changes.
/// `unsure` where the line around it may have set how braces are read ([`may_set_an_option`]).
fn expanded_text(cmd: &str, level: usize, unsure: bool) -> Result<Option<String>, Stop> {
    let text = shellseg::unbacktick(cmd);
    let chars: Vec<char> = text.chars().collect();
    let newlines: Vec<usize> = (0..chars.len()).filter(|&k| chars[k] == '\n').collect();
    let data = data_lines(cmd, newlines.len() + 1);
    let mut budget = chars.len().saturating_mul(8).max(4096);
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    let readings = shellseg::segment_readings(cmd);
    let unsure = unsure
        || readings
            .iter()
            .any(|reading| may_set_an_option(&reading.own));
    for reading in readings {
        if sets_how_braces_are_read(&reading.own) {
            return Err(Stop);
        }
        let redirections = redirections_of(&reading, Descriptors::Named);
        // Asked only of a segment that holds such a brace.
        let mut named: Option<ReadByName> = None;
        for (k, source) in reading.own_source.iter().enumerate() {
            let Some(Some((start, end))) = reading.own_span.get(k).copied() else {
                continue;
            };
            if !source.contains('{') || data.get(line_of(&newlines, start)) == Some(&true) {
                continue;
            }
            let word = word_of(source);
            // A brace the shells read differently is refused wherever it stands: a word is
            // the program's, a verb or a host according to what it expands to.
            let made = expand_word(&word, &mut budget, 0).map_err(|_| Stop)?;
            if a_brace_may_open_as_the_line_runs(&word, unsure) {
                let named =
                    named.get_or_insert_with(|| words_read_by_name(&reading, &redirections));
                // Read past its quotes: a quoted dash begins a flag too, and so may what the
                // shell fills in where the word begins.
                let may_be_a_flag = reading.own[k].starts_with(['-', '$', '`', '{']);
                if k < named.first || (named.flags && may_be_a_flag) {
                    return Err(Stop);
                }
            }
            if made.len() != 1 || made[0] != word {
                // The shell makes no words of a redirection's target or a here-string.
                let at = redirections.partition_point(|&(_, end)| end <= k);
                if redirections.get(at).is_some_and(|&(from, _)| from <= k) {
                    return Err(Stop);
                }
                let spelled: Vec<String> = made
                    .iter()
                    .map(|made| made.iter().map(|&(c, _)| c).collect())
                    .collect();
                edits.push((start, end, spelled.join(" ")));
            }
        }
        for script in scripts_of(&reading.own) {
            if !script.contains('{') {
                continue;
            }
            if level >= MOST_LEVELS {
                return Err(Stop);
            }
            let Some(expanded) = expanded_text(&script, level + 1, unsure)? else {
                continue;
            };
            let at = reading.own.iter().position(|word| *word == script);
            match at.and_then(|at| reading.own_span.get(at).copied().flatten()) {
                Some((start, end)) => edits.push((start, end, quoted(&expanded))),
                // `eval`'s words joined: read as the script on a line of its own.
                None => edits.push((chars.len(), chars.len(), format!("\n{expanded}"))),
            }
        }
    }
    // The body of a substitution in double quotes, which the lexer keeps in its word, is read on
    // a line of its own, as the arms read it.
    for body in crate::shellsubst::in_double_quotes(cmd).bodies {
        if !a_brace_stands_outside_data(&body) {
            continue;
        }
        if level >= MOST_LEVELS {
            return Err(Stop);
        }
        if let Some(expanded) = expanded_text(&body, level + 1, unsure)? {
            edits.push((chars.len(), chars.len(), format!("\n{expanded}")));
        }
    }
    if edits.is_empty() {
        return Ok(None);
    }
    Ok(Some(with_edits(&chars, edits)))
}

/// Which of a segment's own words an arm reads by name.
#[derive(Debug, Clone, Copy)]
struct ReadByName {
    /// How many from the first.
    first: usize,
    /// Every flag after them too: those of a git that may write, which an arm refuses it for.
    flags: bool,
}

/// Which of `reading`'s own words an arm reads by name: up to git's subcommand, with the flags
/// after one that may write, all of another program's in [`NAMES_READ`], and up to the program
/// of any other.
fn words_read_by_name(reading: &shellseg::Reading, redirections: &[(usize, usize)]) -> ReadByName {
    let at: Vec<usize> = command_words(reading, redirections).collect();
    let words: Vec<String> = at.iter().map(|&k| reading.own[k].clone()).collect();
    let run = shellwrap::split_env_chdir(&words);
    let program = shellwrap::base_lower(&run.prog);
    let mut flags = false;
    let after = if program == "git" {
        let post = shellwrap::git_globals(&run.argv).1;
        flags = post
            .first()
            .is_some_and(|sub| !crate::branchgit::ONLY_READ.contains(&sub.as_str()));
        post.len().saturating_sub(1)
    } else if reads_names(&program) {
        0
    } else {
        run.argv.len().saturating_sub(1)
    };
    let named = words.len().saturating_sub(after);
    let first = named
        .checked_sub(1)
        .and_then(|last| at.get(last))
        .map_or(0, |last| last + 1);
    ReadByName { first, flags }
}

/// Whether `word` holds a brace with nothing of its own a shell reads as one, but a `$` or a
/// backquote: zsh fills it in before it reads the brace, and what it gives may be a range
/// (`e=s..s; pu{$e}h`). Where the line is `unsure` ([`may_set_an_option`]), any such brace that
/// holds a character: an option may make it a list of them (`pu{s}h`).
fn a_brace_may_open_as_the_line_runs(word: &[Ch], unsure: bool) -> bool {
    let closes = closes_of(word);
    let mut last = 0;
    (0..word.len()).any(|open| {
        let Some(close) = closes[open].filter(|_| open >= last) else {
            return false;
        };
        last = close;
        let inner = &word[open + 1..close];
        !inner.contains(&(',', true))
            && (unsure && !inner.is_empty() || inner.iter().any(|&(c, _)| matches!(c, '$' | '`')))
    })
}

/// The shell options that change which braces a shell expands, as zsh reads a name: with no
/// case and no `_`.
const BRACE_OPTIONS: &[&str] = &[
    "braceccl",
    "ignorebraces",
    "ignoreclosebraces",
    "braceexpand",
];

/// Whether the command of `own` words sets one of [`BRACE_OPTIONS`]: after it, a brace is no
/// longer read as [`expand_word`] reads it.
fn sets_how_braces_are_read(own: &[String]) -> bool {
    let named = own.iter().any(|word| {
        let word: String = word
            .chars()
            .filter(|&c| c != '_')
            .map(|c| c.to_ascii_lowercase())
            .collect();
        BRACE_OPTIONS.iter().any(|option| word.contains(option))
    });
    named && (sets_options(own) || own.iter().any(|word| word.starts_with("options")))
}

/// Whether the command of `own` words may set a shell option: `set` and its kin, a shell with
/// its own, or an assignment to zsh's `options`, wherever it stands (`${options[x]::=on}`).
fn sets_options(own: &[String]) -> bool {
    let program = shellwrap::base_lower(&shellwrap::split_env(own).0);
    matches!(
        program.as_str(),
        "set" | "setopt" | "unsetopt" | "shopt" | "emulate"
    ) || is_a_shell(&program)
        || own.iter().any(|word| {
            // As the shell writes one: prose that only names the table sets nothing.
            word.contains("${options[")
                || word.starts_with("options[")
                || word.starts_with("options=")
                || word.starts_with("options+=")
        })
}

/// Whether the command of `own` words may set a shell option it does not spell, so that it may
/// be one of [`BRACE_OPTIONS`] (`setopt $o`, `setopt br*`).
fn may_set_an_option(own: &[String]) -> bool {
    let filled = |word: &String| word.contains(['$', '`', '*', '?', '[']);
    if !own.iter().any(filled) || !sets_options(own) {
        return false;
    }
    let argv = shellwrap::split_env(own).2;
    let program = argv.first().map(|word| shellwrap::base_lower(word));
    let words = argv.get(1..).unwrap_or(&[]);
    match program.as_deref() {
        // What follows its `--` is the shell's words, not its options.
        Some("set") => words.iter().take_while(|word| *word != "--").any(filled),
        // Its options, up to its script: what a script or a file is handed sets none here.
        Some(shell) if is_a_shell(shell) => {
            let hands_a_script = |word: &String| {
                word.starts_with('-') && !word.starts_with("--") && word.ends_with('c')
            };
            let script = words.iter().position(hands_a_script);
            let mut names_one = false;
            for word in &words[..script.unwrap_or(words.len())] {
                let an_option = word.starts_with(['-', '+']);
                if !an_option && !names_one && !(script.is_some() && word.starts_with('$')) {
                    return false;
                }
                if filled(word) {
                    return true;
                }
                names_one = an_option && word.ends_with(['o', 'O']);
            }
            false
        }
        _ => true,
    }
}

/// `chars` with each edit's span written as its text, in order; an edit that overlaps one before
/// it is passed over.
fn with_edits(chars: &[char], mut edits: Vec<(usize, usize, String)>) -> String {
    edits.sort_by_key(|edit| (edit.0, edit.1));
    let mut out = String::with_capacity(chars.len());
    let mut from = 0;
    for (start, end, with) in edits {
        if start < from || end > chars.len() {
            continue;
        }
        out.extend(&chars[from..start]);
        out.push_str(&with);
        from = end;
    }
    out.extend(&chars[from..]);
    out
}

/// `text` as one word a shell reads back as it is: in single quotes.
fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

/// The line the character `at` stands on, by where each newline of the text stands.
fn line_of(newlines: &[usize], at: usize) -> usize {
    newlines.partition_point(|&newline| newline < at)
}

/// For each line of `cmd`, whether it is a heredoc's body no shell runs (data, or a script of
/// another language), where a brace is no word of any command. Every line is read where the
/// layout's lines are not the line's own.
fn data_lines(cmd: &str, lines: usize) -> Vec<bool> {
    if !cmd.contains("<<") {
        return vec![false; lines];
    }
    let layout = heredoc::heredoc_layout(cmd);
    if layout.len() != lines {
        return vec![false; lines];
    }
    layout
        .iter()
        .map(|line| {
            let substitutes = line.expands && (line.text.contains("$(") || line.text.contains('`'));
            line.body && (line.foreign || !line.executed) && !substitutes
        })
        .collect()
}

/// One character of a word, and whether a brace or comma it is counts: it stands unquoted,
/// unescaped and outside any `$(…)`, `${…}` or `$'…'`.
type Ch = (char, bool);

/// `source`, one word as the line spells it, as [`Ch`]s.
fn word_of(source: &str) -> Vec<Ch> {
    let s: Vec<char> = source.chars().collect();
    let mut out = Vec::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        let end = match (s[i], s.get(i + 1)) {
            ('\\', _) => i + 2,
            ('\'', _) => closing(&s, i + 1, '\'', false),
            ('"', _) => closing(&s, i + 1, '"', true),
            ('$', Some('\'')) => closing(&s, i + 2, '\'', true),
            ('$', Some('(')) => matching(&s, i + 1, '(', ')'),
            ('$', Some('{')) => matching(&s, i + 1, '{', '}'),
            (c, _) => {
                out.push((c, true));
                i += 1;
                continue;
            }
        };
        let end = end.min(s.len());
        out.extend(s[i..end].iter().map(|&c| (c, false)));
        i = end;
    }
    out
}

/// One past where the quote `q` opened before `from` closes in `s`, or its end; a backslash
/// escapes the next character where `escapes`.
fn closing(s: &[char], from: usize, q: char, escapes: bool) -> usize {
    let mut i = from;
    while i < s.len() {
        match s[i] {
            '\\' if escapes => i += 2,
            c if c == q => return i + 1,
            _ => i += 1,
        }
    }
    s.len()
}

/// One past the `close` that matches the `open` at `at` in `s`, passing over quotes, or its end.
fn matching(s: &[char], at: usize, open: char, close: char) -> usize {
    let mut depth = 0usize;
    let mut i = at;
    while i < s.len() {
        match s[i] {
            '\\' => i += 1,
            '\'' => i = closing(s, i + 1, '\'', false) - 1,
            '"' => i = closing(s, i + 1, '"', true) - 1,
            c if c == open => depth += 1,
            c if c == close => {
                depth -= 1;
                if depth == 0 {
                    return i + 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    s.len()
}

/// Whether `program`, a base name, runs a word it is handed as a script.
fn is_a_shell(program: &str) -> bool {
    program == "eval" || shellwrap::is_string_shell(program)
}

/// Whether an arm reads the words of `program`, a base name, by name.
fn reads_names(program: &str) -> bool {
    NAMES_READ.contains(&program) || is_a_shell(program)
}

/// Why a word's braces are not written out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Brace {
    /// The shells read a brace in it differently, or it is a sequence too long to write out.
    Doubtful,
    /// It makes more than [`MOST_WORDS`] words, nests past [`MOST_NESTING`], or spends the
    /// budget.
    TooMany,
}

/// How deep braces nested in braces are expanded before a word is read as too large.
const MOST_NESTING: usize = 32;

/// The longest text a sequence expression may have (`-1000000..1000000..10`).
const LONGEST_SEQUENCE: usize = 48;

/// **The words the shell's brace expansion makes of `word`**, as bash's `brace_expand` makes them:
/// each brace that expands, left to right, makes every word so far once for each of its
/// alternatives (themselves expanded); the text between braces is added to each. One walk of the
/// word at each depth, so a word of braces that do not expand (`{{{…`, `{x}{x}…`) is read in
/// linear time.
fn expand_word(word: &[Ch], budget: &mut usize, depth: usize) -> Result<Vec<Vec<Ch>>, Brace> {
    if depth > MOST_NESTING {
        return Err(Brace::TooMany);
    }
    let closes = closes_of(word);
    let lists_until = last_comma_before_a_stray_close(word, &closes);
    let mut made: Vec<Vec<Ch>> = vec![Vec::new()];
    let mut text_from = 0;
    let mut i = 0;
    while i < word.len() {
        if word[i] != ('{', true) {
            i += 1;
            continue;
        }
        let Some(close) = closes[i] else {
            i += 1;
            continue;
        };
        let Some(alternatives) = alternatives(word, i, close, &closes)? else {
            // bash reads past the `}` of a brace with no `,` to one that closes a list, so
            // `{a},b}` is two words there and none here.
            if close < lists_until {
                return Err(Brace::Doubtful);
            }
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
        } else {
            let mut next = Vec::new();
            for so_far in &made {
                for one in &each {
                    if next.len() == MOST_WORDS {
                        return Err(Brace::TooMany);
                    }
                    let len = so_far.len() + one.len() + 1;
                    *budget = budget.checked_sub(len).ok_or(Brace::TooMany)?;
                    let mut word = Vec::with_capacity(len);
                    word.extend_from_slice(so_far);
                    word.extend_from_slice(one);
                    next.push(word);
                }
            }
            made = next;
        }
        i = close + 1;
        text_from = i;
    }
    add_text(&mut made, &word[text_from..], budget)?;
    Ok(made)
}

/// Adds `text` to each word of `made`, within the budget.
fn add_text(made: &mut [Vec<Ch>], text: &[Ch], budget: &mut usize) -> Result<(), Brace> {
    if text.is_empty() {
        return Ok(());
    }
    for word in made {
        *budget = budget.checked_sub(text.len()).ok_or(Brace::TooMany)?;
        word.extend_from_slice(text);
    }
    Ok(())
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

/// Where the last unquoted `,` outside every matched brace of `word` stands before an unquoted
/// `}` that closes none, or 0.
fn last_comma_before_a_stray_close(word: &[Ch], closes: &[Option<usize>]) -> usize {
    let (mut comma, mut found) = (0, 0);
    let mut k = 0;
    while k < word.len() {
        match word[k] {
            ('{', true) => k = closes[k].unwrap_or(k),
            (',', true) => comma = k,
            ('}', true) => found = comma,
            _ => {}
        }
        k += 1;
    }
    found
}

/// The alternatives of the brace that opens at `open` and closes at `close`, where it expands: it
/// holds an unquoted `,` at its own depth (a brace nested in it is passed over whole), or is a
/// sequence ([`sequence`]). `None` where it does not, as `{}`, `{fd}` and `{x}` do not.
fn alternatives(
    word: &[Ch],
    open: usize,
    close: usize,
    closes: &[Option<usize>],
) -> Result<Option<Vec<Vec<Ch>>>, Brace> {
    let mut commas = Vec::new();
    let mut nested = false;
    let (mut dot, mut expansion) = (false, false);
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
            (c, _) => {
                dot |= c == '.';
                expansion |= matches!(c, '$' | '`');
                j += 1;
            }
        }
    }
    if commas.is_empty() {
        let inner = &word[open + 1..close];
        // zsh writes out a `$…` or a backquote before it reads the brace around it, so dots it
        // stands among may make a range there (`pu{s.$e.s}h` runs `push`) that bash never reads.
        // Only those at the brace's own depth: a brace nested in it is no range for either.
        if dot && expansion && !nested {
            return Err(Brace::Doubtful);
        }
        if nested || inner.len() > LONGEST_SEQUENCE {
            return Ok(None);
        }
        return sequence(inner);
    }
    let mut made = Vec::with_capacity(commas.len() + 1);
    let mut from = open + 1;
    for at in commas.into_iter().chain([close]) {
        made.push(word[from..at].to_vec());
        from = at + 1;
    }
    Ok(Some(made))
}

/// **A sequence expression's words**: `x..y` of two integers or two single characters, as bash
/// 3.2 and zsh both read it. `None` where `inner` is no sequence for either shell, and
/// [`Brace::Doubtful`] where the two read it differently or it is too long to write out: an end
/// quoted, escaped or holding a `$` (zsh reads it, bash does not), a step (bash 3.2 reads
/// none, and zsh reverses a negative one), a `+` sign (zsh's alone), an end that is neither a
/// letter nor a number, or one of each (zsh's alone), or past [`MOST_WORDS`]
/// words. A zero-padded end is written as zsh pads it: bash 3.2 pads none, and the two differ
/// only in a number's leading zeros, which no arm reads by name.
fn sequence(inner: &[Ch]) -> Result<Option<Vec<Vec<Ch>>>, Brace> {
    let plain: String = inner
        .iter()
        .filter(|&&(c, counts)| counts || !matches!(c, '\'' | '"' | '\\'))
        .map(|&(c, _)| c)
        .collect();
    let parts: Vec<&str> = plain.split("..").collect();
    let (from, to) = match parts[..] {
        [from, to] | [from, to, _] => (from, to),
        _ => return Ok(None),
    };
    let is_int = |p: &str| p.parse::<i64>().is_ok();
    let an_end = |p: &str| is_int(p) || p.chars().count() == 1 || p.contains('$');
    if !an_end(from) || !an_end(to) {
        return Ok(None);
    }
    if let Some(step) = parts.get(2) {
        return if is_int(step) || step.contains('$') {
            Err(Brace::Doubtful)
        } else {
            Ok(None)
        };
    }
    let padded = |s: &str| {
        let digits = s.trim_start_matches('-');
        digits.len() > 1 && digits.starts_with('0')
    };
    let escaped = inner.iter().any(|&(_, counts)| !counts);
    if escaped
        || [from, to]
            .iter()
            .any(|p| p.contains('$') || p.starts_with('+'))
    {
        return Err(Brace::Doubtful);
    }
    let width = if padded(from) || padded(to) {
        if from.starts_with('-') || to.starts_with('-') {
            return Err(Brace::Doubtful);
        }
        from.len().max(to.len())
    } else {
        0
    };
    let word = |s: String| s.chars().map(|c| (c, false)).collect::<Vec<Ch>>();
    let ends = match (from.parse::<i64>(), to.parse::<i64>()) {
        (Ok(a), Ok(b)) => (a, b),
        _ => {
            let (Some(a), Some(b)) = (from.chars().next(), to.chars().next()) else {
                return Ok(None);
            };
            // bash makes a range of two letters only, and zsh of any two characters.
            if !a.is_ascii_alphabetic() || !b.is_ascii_alphabetic() {
                return Err(Brace::Doubtful);
            }
            (i64::from(u32::from(a)), i64::from(u32::from(b)))
        }
    };
    let numbers = is_int(from);
    let (a, b) = ends;
    if a.abs_diff(b) >= MOST_WORDS as u64 {
        return Err(Brace::Doubtful);
    }
    let mut made = Vec::new();
    let mut n = a;
    loop {
        let spelled = if numbers {
            format!("{n:0width$}")
        } else {
            match u32::try_from(n).ok().and_then(char::from_u32) {
                Some(c) => c.to_string(),
                None => return Err(Brace::Doubtful),
            }
        };
        made.push(word(spelled));
        if n == b {
            break;
        }
        n += if a < b { 1 } else { -1 };
    }
    Ok(Some(made))
}

/// The scripts a segment of `own` words hands a shell: its own ([`shellwrap::scripts_handed_on`])
/// and those of each command a `find` in it runs ([`shellwrap::commands_a_find_runs`]).
fn scripts_of(own: &[String]) -> Vec<String> {
    let (program, _, argv) = shellwrap::split_env(own);
    let mut scripts = shellwrap::scripts_handed_on(&program, &argv);
    for run in shellwrap::commands_a_find_runs(&program, &argv) {
        let (program, _, argv) = shellwrap::split_env(&run);
        scripts.extend(shellwrap::scripts_handed_on(&program, &argv));
    }
    scripts
}

/// Every script a shell is handed on `cmd`, and every body that names an `xargs` of a
/// substitution in double quotes, which the lexer keeps in its word, and in those, `level` deep;
/// `None` past [`MOST_LEVELS`].
fn handed_scripts(cmd: &str, level: usize) -> Option<Vec<String>> {
    let scripts = shellseg::segment_readings(cmd)
        .into_iter()
        .flat_map(|reading| scripts_of(&reading.own))
        .flat_map(|script| {
            let unescaped = crate::shellsubst::with_openers_unescaped(&script)
                .filter(|script| script.contains("xargs"));
            std::iter::once(script).chain(unescaped)
        })
        .chain(
            crate::shellsubst::run_in_double_quotes(cmd)
                .into_iter()
                .filter(|body| body.contains("xargs")),
        );
    let mut out = Vec::new();
    for script in scripts {
        if level >= MOST_LEVELS {
            return None;
        }
        out.extend(handed_scripts(&script, level + 1)?);
        out.push(script);
    }
    Some(out)
}

/// The flags an arm refuses a git for, written in place of a word `xargs` gives a git: one word
/// the shell splits into each.
const FLAGS_READ: &str =
    "--no-verify --force --force-with-lease --mirror --delete --prune --hard --all --tags -f -D";

/// The subcommands git runs as its own, an alias's name, and the programs and forge hosts the
/// arms read by name: what a word `xargs` places is written as ([`with_xargs_words_filled`]).
fn names_filled() -> impl Iterator<Item = &'static str> {
    crate::branchgit::GITS_OWN.iter().copied().chain([
        "zz-alias",
        "git",
        "ssh",
        "gh",
        "glab",
        "github.com",
        "gitlab.com",
    ])
}

/// What the words an `xargs` places in its command are written as: nothing, [`FLAGS_READ`],
/// [`names_filled`], or each, the last two in texts of their own, so that no text spells a verb
/// from one filled command and a flag from another as one command's. Where the input may be more
/// than one word, each name is written with the flags too, in texts of their own again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fill {
    Nothing,
    Flags,
    Names,
    Both,
    /// [`Fill::Both`], and each name with the flags after it: any words at all go there.
    Words,
}

impl Fill {
    /// What `self` and `other` write out between them.
    fn and(self, other: Fill) -> Fill {
        match (self, other) {
            (Fill::Nothing, other) => other,
            (fill, Fill::Nothing) => fill,
            (a, b) if a == b => a,
            (Fill::Words, _) | (_, Fill::Words) => Fill::Words,
            _ => Fill::Both,
        }
    }

    /// The groups of words written out, each into texts of its own.
    fn groups(self) -> Vec<Vec<String>> {
        let names = || names_filled().map(str::to_owned).collect::<Vec<_>>();
        let flags = || vec![FLAGS_READ.to_owned()];
        match self {
            Fill::Nothing => Vec::new(),
            Fill::Flags => vec![flags()],
            Fill::Names => vec![names()],
            Fill::Both => vec![names(), flags()],
            Fill::Words => vec![
                names(),
                flags(),
                names_filled()
                    .map(|name| format!("{name} {FLAGS_READ}"))
                    .collect(),
            ],
        }
    }
}

/// Where an `xargs -I` places its input, in the words [`placed_into`] reads.
const PLACED: &str = "zzplacedbyxargs";

/// How many words after a placed one of a `find`'s are read for the program they may run, past
/// its wrappers.
const MOST_WORDS_TO_A_PROGRAM: usize = 16;

/// How many places a runner's command may start ([`command_places`]) before `xargs` hands it a
/// word: one with more is refused, since each is read with every word after it.
const MOST_COMMAND_PLACES: usize = 6;

/// **What a word `xargs` places in the command `words` is written as**, [`PLACED`] standing
/// where it goes: only a whole word, or a program with no word after it, is written out. Part of a word in a git, an
/// ssh, any word in a forge's CLI, `purlis` or a program that runs what it is handed
/// ([`RUNS_WHAT_IT_IS_HANDED`]), the whole script of a shell, a word a shell's script may run
/// as a program the gate cannot see, or one placed into another `xargs` or past
/// [`MOST_LEVELS`] scripts deep, is [`Stop`]. A git whose verb only reads whatever it is given
/// ([`crate::branchgit::ONLY_READ`]), a path past git's `--` and a word placed in another
/// program are written as nothing.
fn placed_into(words: &[String], level: usize) -> Result<Fill, Stop> {
    let holds = |word: &String| word.contains(PLACED);
    if !words.iter().any(holds) {
        return Ok(Fill::Nothing);
    }
    if level > MOST_LEVELS || runs_another_xargs(words) {
        return Err(Stop);
    }
    let run = shellwrap::split_env_chdir(words);
    // Placed among a wrapper's options or operands it may be the program, or a whole command
    // where the wrapper splits it (`env -S`).
    if run
        .taken
        .iter()
        .any(|word| holds(word) && !shellwrap::is_env_assignment(word))
    {
        return Err(Stop);
    }
    if run.prog.contains(PLACED) {
        // The words after a placed program are the command where it is an assignment, a wrapper,
        // a shell or a CLI that runs them. In a script, which the shell splits into words, the
        // placed word is a whole command by itself (#10768).
        let alone = shellwrap::without_redirections(&run.argv).len() == 1;
        return if run.prog == PLACED && alone && level == 0 {
            Ok(Fill::Names)
        } else {
            Err(Stop)
        };
    }
    // A wrapper on the way that reads its words again: a placed `--`, vault or option there
    // changes what runs (see [`appended_to`]).
    if shellwrap::more_words(&run) != shellwrap::MoreWords::ChangeNothing
        || (0..run.layers.len()).any(|k| {
            run.layer_program(k)
                .is_some_and(|p| crate::cliname::is_installed(&shellwrap::base_lower(p)))
        })
    {
        return Err(Stop);
    }
    let program = shellwrap::base_lower(&run.prog);
    if reads_names(&program) && run.env.iter().any(holds) {
        return Err(Stop);
    }
    let args = run.argv.get(1..).unwrap_or(&[]);
    let whole = |fill: Fill| {
        if args
            .iter()
            .filter(|word| holds(word))
            .all(|word| word == PLACED)
        {
            Ok(fill)
        } else {
            Err(Stop)
        }
    };
    match program.as_str() {
        // The shell splits what is placed in its script into words.
        "git" => git_placed(&run.argv).map(|fill| match fill {
            Fill::Both if level > 0 => Fill::Words,
            fill => fill,
        }),
        "ssh" | "scp" | "sftp" => whole(Fill::Both),
        // A `secret exec` runs what it is handed, and a forge CLI's alias or extension may: no
        // one word written there stands for what a placed word makes of them.
        "gh" | "glab" | "purlis" | "charter" | "xargs" | "gxargs" => Err(Stop),
        other if RUNS_WHAT_IT_IS_HANDED.contains(&other) => Err(Stop),
        runner if PACKAGE_RUNNERS.contains(&runner) => match package_command(runner, args) {
            Some(command) => placed_into(command, level + 1),
            None => Err(Stop),
        },
        "find" => {
            // A placed word may be the primary that runs the words after it (`-exec`). Those are
            // read up to a bound, so that many placed words cost what the line is long. Where
            // there are more, only a first word that is itself the program is surely read whole:
            // one behind a wrapper is a command the gate cannot write out.
            let may_run = |k: usize| {
                let after = &args[k + 1..];
                let read = &after[..after.len().min(MOST_WORDS_TO_A_PROGRAM)];
                let program = shellwrap::split_env_chdir(read).prog;
                let name = shellwrap::base_lower(&program);
                let whole = read.len() == after.len()
                    || (program == read[0] && !shellwrap::is_wrapper(&name));
                reads_names(&name) || !whole
            };
            let followed = |k: usize| args.get(k + 1).is_some_and(|next| next != PLACED);
            if (0..args.len()).any(|k| holds(&args[k]) && followed(k) && may_run(k)) {
                return Err(Stop);
            }
            let mut fill = Fill::Nothing;
            for command in shellwrap::commands_a_find_runs(&run.prog, &run.argv) {
                fill = fill.and(placed_into(&command, level + 1)?);
            }
            Ok(fill)
        }
        shell if is_a_shell(shell) => {
            let scripts = shellwrap::scripts_handed_on(&run.prog, &run.argv);
            let mut fill = Fill::Nothing;
            for script in &scripts {
                if script == PLACED {
                    return Err(Stop);
                }
                if script.contains(PLACED) {
                    fill = fill.and(script_placed(script, level + 1)?);
                }
            }
            let positional = args
                .iter()
                .any(|word| holds(word) && !scripts.iter().any(|script| script == word));
            if positional && (scripts.is_empty() || shell == "eval") {
                return Err(Stop);
            }
            if positional {
                for script in &scripts {
                    runs_only_programs_it_names(script)?;
                }
            }
            Ok(fill)
        }
        _ => {
            let Some(handed) = handed_to_a_runner(&run.argv) else {
                return Ok(Fill::Nothing);
            };
            if handed.places.len() > MOST_COMMAND_PLACES {
                return Err(Stop);
            }
            let mut fill = Fill::Nothing;
            for &from in &handed.places {
                // Placed among the runner's own words, it may change what runs.
                if run.argv[..from].iter().any(holds) {
                    return Err(Stop);
                }
                fill = fill.and(placed_into(&run.argv[from..], level + 1)?);
            }
            if handed.scripts.iter().any(holds) || (handed.open && run.argv.iter().any(holds)) {
                return Err(Stop);
            }
            Ok(fill)
        }
    }
}

/// Whether `word` names an `xargs`.
fn is_xargs(word: &str) -> bool {
    matches!(shellwrap::base_lower(word).as_str(), "xargs" | "gxargs")
}

/// Whether the command `words` runs an `xargs` past its wrappers, which reads a word placed in
/// it as its own options and command.
fn runs_another_xargs(words: &[String]) -> bool {
    words
        .iter()
        .enumerate()
        .any(|(k, word)| is_xargs(word) && shellwrap::split_env(&words[..k]).0.is_empty())
}

/// [`placed_into`] for a git, `argv` with the program: a global that wants a value and has none
/// is [`Stop`].
fn git_placed(argv: &[String]) -> Result<Fill, Stop> {
    if a_git_global_wants_a_value(argv) {
        return Err(Stop);
    }
    let holds = |word: &String| word.contains(PLACED);
    let (globals, post) = shellwrap::git_globals(argv);
    // A global's value: a configuration (`-c`, `--config-env`) may name anything git runs, and
    // is one the gate cannot write out; a place (`-C`, `--git-dir`) is read as written.
    for pair in globals.windows(2) {
        if holds(&pair[1]) && (holds(&pair[0]) || matches!(pair[0].as_str(), "-c" | "--config-env"))
        {
            return Err(Stop);
        }
    }
    if globals
        .iter()
        .any(|word| word.starts_with('-') && holds(word))
    {
        return Err(Stop);
    }
    let mut fill = Fill::Nothing;
    match post.first() {
        None => return Ok(fill),
        Some(sub) if sub == PLACED => return Ok(Fill::Both),
        Some(sub) if holds(sub) => return Err(Stop),
        Some(sub) if crate::branchgit::ONLY_READ.contains(&sub.as_str()) => return Ok(fill),
        Some(_) => {}
    }
    let ends = post
        .iter()
        .position(|word| word == "--")
        .unwrap_or(post.len());
    for word in post[1..ends].iter().filter(|word| holds(word)) {
        if word != PLACED {
            return Err(Stop);
        }
        fill = Fill::Both;
    }
    Ok(fill)
}

/// Whether the last of git's globals in `argv` (the program first) wants a value that does not
/// follow: what `xargs` appends is then that value and the words after it.
fn a_git_global_wants_a_value(argv: &[String]) -> bool {
    let words = argv.get(1..).unwrap_or(&[]);
    let mut i = 0;
    while i < words.len() && words[i].starts_with('-') {
        i += if shellwrap::GIT_VALUE_OPTS.contains(&words[i].as_str()) {
            2
        } else {
            1
        };
    }
    i > words.len()
}

/// [`placed_into`] for each command of a shell's `script`; one the lexer makes no command of
/// may run anything, and is [`Stop`].
fn script_placed(script: &str, level: usize) -> Result<Fill, Stop> {
    let readings = shellseg::segment_readings(script);
    if readings.is_empty() {
        return Err(Stop);
    }
    let mut fill = Fill::Nothing;
    for reading in &readings {
        fill = fill.and(placed_into(&reading.own, level)?);
    }
    Ok(fill)
}

/// [`Stop`] where a command of `script` runs a program the arms read, or one a word names that
/// the gate cannot see (`"$1"`): a word `xargs` hands such a script as an argument may then be
/// what it runs.
fn runs_only_programs_it_names(script: &str) -> Result<(), Stop> {
    let readings = shellseg::segment_readings(script);
    if readings.is_empty() {
        return Err(Stop);
    }
    for reading in &readings {
        let run = shellwrap::split_env_chdir(&reading.own);
        let program = shellwrap::base_lower(&run.prog);
        if run.prog.contains(['$', '`'])
            || reads_names(&program)
            || RUNS_WHAT_IT_IS_HANDED.contains(&program.as_str())
            || PACKAGE_RUNNERS.contains(&program.as_str())
        {
            return Err(Stop);
        }
    }
    Ok(())
}

/// What the words an `xargs` appends to the command `words` are written as: each subcommand and
/// flag of a git that names no verb, and the flags of one that names a verb that may write.
/// Appended where no program is named yet, to an ssh, to `eval`, to another `xargs`, to a forge
/// CLI or `purlis`, to
/// a program that runs what it is handed ([`RUNS_WHAT_IT_IS_HANDED`]), as a shell's script, or
/// as the arguments of a script that may run them, is [`Stop`], and so is one past
/// [`MOST_LEVELS`] runners, `level` being how many hand it on.
fn appended_to(words: &[String], level: usize) -> Result<Fill, Stop> {
    if words.is_empty() {
        return Ok(Fill::Nothing);
    }
    if level > MOST_LEVELS || runs_another_xargs(words) {
        return Err(Stop);
    }
    // Words appended where the program or a wrapper's option is still to come are the program
    // and every word it is given: no one word written there stands for them.
    let (run, open) = shellwrap::split_env_chdir_open(words);
    if run.prog.is_empty() || open.is_some() {
        return Err(Stop);
    }
    // A wrapper on the way that reads the words after it again (a `secret exec` whose command
    // was placed without a `--`, one that names no command yet, `watch`, `parallel`) runs what
    // the appended words make of it, not the program read here.
    if shellwrap::more_words(&run) != shellwrap::MoreWords::ChangeNothing {
        return Err(Stop);
    }
    let program = shellwrap::base_lower(&run.prog);
    let args = run.argv.get(1..).unwrap_or(&[]);
    match program.as_str() {
        "git" => {
            if a_git_global_wants_a_value(&run.argv) {
                return Err(Stop);
            }
            let (_, post) = shellwrap::git_globals(&run.argv);
            Ok(match post.first() {
                None => Fill::Words,
                Some(sub)
                    if post.iter().any(|word| word == "--")
                        || crate::branchgit::ONLY_READ.contains(&sub.as_str()) =>
                {
                    Fill::Nothing
                }
                Some(_) => Fill::Flags,
            })
        }
        // Appended to a forge CLI or `purlis`, the words may be any command of it, or what a
        // `secret exec`, an alias or an extension runs.
        "gh" | "glab" | "purlis" | "charter" => Err(Stop),
        "ssh" | "scp" | "sftp" | "eval" | "xargs" | "gxargs" => Err(Stop),
        other if RUNS_WHAT_IT_IS_HANDED.contains(&other) => Err(Stop),
        runner if PACKAGE_RUNNERS.contains(&runner) => match package_command(runner, args) {
            Some(command) => appended_to(command, level + 1),
            None => Err(Stop),
        },
        shell if is_a_shell(shell) => {
            let scripts = shellwrap::scripts_handed_on(&run.prog, &run.argv);
            let takes_one = args
                .iter()
                .any(|word| word.starts_with('-') && !word.starts_with("--") && word.contains('c'));
            if takes_one && scripts.is_empty() {
                return Err(Stop);
            }
            for script in &scripts {
                runs_only_programs_it_names(script)?;
            }
            Ok(Fill::Nothing)
        }
        // The words may be, or bring, a primary that runs what follows it (`-exec`, #10768).
        "find" => Err(Stop),
        _ => {
            let Some(handed) = handed_to_a_runner(&run.argv) else {
                return Ok(Fill::Nothing);
            };
            if handed.open || handed.places.len() > MOST_COMMAND_PLACES {
                return Err(Stop);
            }
            let mut fill = Fill::Nothing;
            for &from in &handed.places {
                fill = fill.and(appended_to(&run.argv[from..], level + 1)?);
            }
            Ok(fill)
        }
    }
}

/// **`cmd` with each command `xargs` fills in from its input written out as the words the arms
/// read by name** (the module's doc): each text is the line with one such command's words, from
/// the first after `xargs`'s options to the segment's last, replaced by a run of them joined by
/// `;`, as many texts as [`guardcaps::MAX_COMMAND_BYTES`] asks. `None` where an option of an
/// `xargs` is one it does not know, a placed word is one the gate cannot write out
/// ([`placed_into`], [`appended_to`]), a single filled command would not fit, or the texts would
/// hold more than [`DERIVED_BYTES`]. An `xargs` in a heredoc's body no shell runs is data.
pub fn with_xargs_words_filled(cmd: &str) -> Option<Vec<String>> {
    let mut room = DERIVED_BYTES;
    xargs_filled(cmd, &mut room)
}

/// [`with_xargs_words_filled`], its texts spending `room`.
fn xargs_filled(cmd: &str, room: &mut usize) -> Option<Vec<String>> {
    if !cmd.contains("xargs") {
        return Some(Vec::new());
    }
    let text = shellseg::unbacktick(cmd);
    let chars: Vec<char> = text.chars().collect();
    let newlines: Vec<usize> = (0..chars.len()).filter(|&k| chars[k] == '\n').collect();
    let data = data_lines(cmd, newlines.len() + 1);
    // Where each character starts in bytes, so what a text keeps of the line is counted in one
    // step however many `xargs` it has.
    let mut bytes_before = Vec::with_capacity(chars.len() + 1);
    let mut total = 0usize;
    for c in &chars {
        bytes_before.push(total);
        total += c.len_utf8();
    }
    bytes_before.push(total);
    let mut out = Vec::new();
    for reading in shellseg::segment_readings(cmd) {
        let own = &reading.own;
        // The `xargs` the segment runs, past its wrappers and assignments; a word `xargs`
        // that is no program (`grep xargs -A3 f`) runs nothing.
        let Some(at) = own.iter().position(|word| is_xargs(word)) else {
            continue;
        };
        if !shellwrap::split_env(&own[..at]).0.is_empty() {
            continue;
        }
        if let Some(Some((start, _))) = reading.own_span.get(at)
            && data.get(line_of(&newlines, *start)) == Some(&true)
        {
            continue;
        }
        // Read as written, and without its redirections, which are no words of the command
        // (#10319).
        let plain: Vec<usize> =
            command_words(&reading, &redirections_of(&reading, Descriptors::Named)).collect();
        let every: Vec<usize> = (0..own.len()).collect();
        let views = if plain == every {
            vec![every]
        } else {
            vec![every, plain]
        };
        let spans = &reading.own_span;
        let mut start = None;
        let mut groups: Vec<Vec<String>> = Vec::new();
        for view in views {
            let own: Vec<String> = view.iter().map(|&k| reading.own[k].clone()).collect();
            let Some(at) = own.iter().position(|word| is_xargs(word)) else {
                continue;
            };
            let (ways, from) = xargs_command(&own, at)?;
            let Some(Some((first, _))) = view.get(from).and_then(|&k| spans.get(k)) else {
                continue;
            };
            start = Some(start.map_or(*first, |start: usize| start.min(*first)));
            let sources: Vec<&str> = view[from..]
                .iter()
                .map(|&k| reading.own_source[k].as_str())
                .collect();
            for placed in &ways {
                for calls in filled_by(placed, &own[from..], &sources).ok()? {
                    if !groups.contains(&calls) {
                        groups.push(calls);
                    }
                }
            }
        }
        let (Some(start), Some(Some((_, end)))) = (start, spans.last()) else {
            continue;
        };
        let rest = total - (bytes_before[*end] - bytes_before[start]);
        let max = guardcaps::MAX_COMMAND_BYTES.saturating_sub(rest);
        for calls in groups {
            let mut run: Vec<String> = Vec::new();
            let mut run_len = 0;
            for call in calls {
                if call.len() + 3 > max {
                    return None;
                }
                if run_len + call.len() + 3 > max {
                    *room = room.checked_sub(rest + run_len)?;
                    out.push(with_edits(&chars, vec![(start, *end, run.join(" ; "))]));
                    run.clear();
                    run_len = 0;
                }
                run_len += call.len() + 3;
                run.push(call);
            }
            if !run.is_empty() {
                *room = room.checked_sub(rest + run_len)?;
                out.push(with_edits(&chars, vec![(start, *end, run.join(" ; "))]));
            }
        }
    }
    Some(out)
}

/// The command `words`, each spelled in the line as its one of `sources`, written once for each
/// word an arm reads by name that an `xargs` puts there as `placed` says, in groups for texts of
/// their own.
fn filled_by(
    placed: &Placed,
    words: &[String],
    sources: &[&str],
) -> Result<Vec<Vec<String>>, Stop> {
    let each = |fill: Fill, written: &dyn Fn(&str) -> String| -> Vec<Vec<String>> {
        fill.groups()
            .iter()
            .map(|group| group.iter().map(|filled| written(filled)).collect())
            .collect()
    };
    let appended = |head: usize| {
        let before = sources[..head].join(" ");
        let after = sources.get(head + 1..).unwrap_or(&[]).join(" ");
        appended_to(&words[..head], 0).map(|fill| {
            each(fill, &|filled| {
                format!("{before} {filled} {after}").trim_end().to_owned()
            })
        })
    };
    match placed {
        Placed::Into(mark) => {
            let placed: Vec<String> = words
                .iter()
                .map(|word| word.replace(mark.as_str(), PLACED))
                .collect();
            Ok(each(placed_into(&placed, 0)?, &|filled| {
                let words: Vec<String> = sources
                    .iter()
                    .map(|source| source.replace(mark.as_str(), filled))
                    .collect();
                words.join(" ")
            }))
        }
        Placed::At(mark) => match words.iter().position(|word| word == mark) {
            None => appended(words.len()),
            // The program and every word of it, or the options of a shell whose script or
            // command follows.
            Some(0) => Err(Stop),
            Some(at)
                if at + 1 < words.len()
                    && is_a_shell(&shellwrap::base_lower(
                        &shellwrap::split_env_chdir(&words[..at]).prog,
                    )) =>
            {
                Err(Stop)
            }
            Some(at) => appended(at),
        },
        Placed::Appended => appended(words.len()),
    }
}

/// Where `xargs` puts the words of its input.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Placed {
    /// Each in place of this text (`-I x`, `-Ix`, `-i`, `--replace`).
    Into(String),
    /// All of them, each a word, in place of the first word that is this text (`-J x`), or after
    /// the command's own where none is.
    At(String),
    /// After the command's own words.
    Appended,
}

/// Whether a GNU `xargs` long option takes a value: always (`=v` or the next word), only as
/// `=v`, or never.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Takes {
    Word,
    Attached,
    Nothing,
}

/// GNU `xargs`'s long options, which it also takes by any prefix no other one shares.
const XARGS_LONG: &[(&str, Takes)] = &[
    ("arg-file", Takes::Word),
    ("delimiter", Takes::Word),
    ("eof", Takes::Attached),
    ("exit", Takes::Nothing),
    ("help", Takes::Nothing),
    ("interactive", Takes::Nothing),
    ("max-args", Takes::Word),
    ("max-chars", Takes::Word),
    ("max-lines", Takes::Attached),
    ("max-procs", Takes::Word),
    ("no-run-if-empty", Takes::Nothing),
    ("null", Takes::Nothing),
    ("open-tty", Takes::Nothing),
    ("process-slot-var", Takes::Word),
    ("replace", Takes::Attached),
    ("show-limits", Takes::Nothing),
    ("verbose", Takes::Nothing),
    ("version", Takes::Nothing),
];

/// Each way the `xargs` at `words[at]` may place its input, and where the command it runs
/// starts: past its options, as BSD and GNU `xargs` read them. Two ways where they differ: a
/// count (`-L`, `-l`, `-n`) after a mark makes GNU's append and leaves BSD's mark standing, and a
/// mark the command does not hold is read as one that is appended to. `None` where an option is
/// one neither knows, a long one is a prefix of more than one, or a `-I` and a `-J` stand
/// together.
fn xargs_command(words: &[String], at: usize) -> Option<(Vec<Placed>, usize)> {
    let mut placed = Placed::Appended;
    let mut counted = false;
    let (mut each, mut all) = (false, false);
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
            let (name, value) = match long.split_once('=') {
                Some((name, value)) => (name, Some(value)),
                None => (long, None),
            };
            let exact = XARGS_LONG.iter().find(|(full, _)| *full == name);
            let mut prefixed = XARGS_LONG.iter().filter(|(full, _)| full.starts_with(name));
            let (full, takes) = match (exact, prefixed.next(), prefixed.next()) {
                (Some(found), _, _) | (None, Some(found), None) => *found,
                _ => return None,
            };
            match (full, value) {
                ("replace", value) => {
                    placed = Placed::Into(value.unwrap_or("{}").to_owned());
                    (each, counted) = (true, false);
                }
                ("max-lines", _) => counted = true,
                ("max-args", value) => {
                    let next = words.get(k).map(String::as_str);
                    counted |= value.or(next) != Some("1");
                    k += usize::from(value.is_none());
                }
                (_, None) if takes == Takes::Word => k += 1,
                _ => {}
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
                        words.get(k - 1)?.clone()
                    } else {
                        attached
                    };
                    placed = if flag == 'J' {
                        all = true;
                        Placed::At(mark)
                    } else {
                        (each, counted) = (true, false);
                        Placed::Into(mark)
                    };
                    break;
                }
                'i' => {
                    let mark = if attached.is_empty() {
                        "{}".to_owned()
                    } else {
                        attached
                    };
                    placed = Placed::Into(mark);
                    (each, counted) = (true, false);
                    break;
                }
                'E' | 'L' | 'n' | 'P' | 'R' | 'S' | 's' | 'd' | 'a' => {
                    let count = if attached.is_empty() {
                        k += 1;
                        words.get(k - 1).map_or("", String::as_str)
                    } else {
                        attached.as_str()
                    };
                    // GNU's keeps the mark for `-n 1`.
                    counted |= flag == 'L' || (flag == 'n' && count != "1");
                    break;
                }
                'l' => {
                    counted = true;
                    break;
                }
                'e' => break,
                '0' | 'o' | 'p' | 'r' | 't' | 'x' => {}
                _ => return None,
            }
        }
    }
    if each && all {
        return None;
    }
    let ways = match placed {
        Placed::Into(mark) | Placed::At(mark) if mark.is_empty() => vec![Placed::Appended],
        Placed::Into(mark) => {
            let held = words.iter().skip(k).any(|word| word.contains(&mark));
            let appends = counted || !held;
            let mut ways = vec![Placed::Into(mark)];
            if appends {
                ways.push(Placed::Appended);
            }
            ways
        }
        placed => vec![placed],
    };
    Some((ways, k))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn expanded(cmd: &str) -> String {
        match with_braces_expanded(cmd) {
            Expanded::Same => cmd.to_owned(),
            Expanded::To(text) => text,
            Expanded::Unreadable => "<unreadable>".to_owned(),
        }
    }

    #[test]
    fn a_brace_is_written_out_as_the_words_the_shell_makes_of_it() {
        for (cmd, want) in [
            ("git pu{s..s}h origin main", "git push origin main"),
            ("git {push,origin,main}", "git push origin main"),
            ("git add f{,.bak}", "git add f f.bak"),
            ("git {a,b}{c,d}", "git ac ad bc bd"),
            ("git {a,{b,c}}x", "git ax bx cx"),
            ("git {1..3}", "git 1 2 3"),
            ("git {3..1}", "git 3 2 1"),
            ("git {c..a}", "git c b a"),
            ("g{i..i}t push", "git push"),
            ("{git,x} push", "git x push"),
            ("echo {a,b}; git pu{s..s}h", "echo a b; git push"),
            ("ss{h..h} git@git{h..h}ub.com", "ssh git@github.com"),
            ("git {pus,x}\"h\"", "git pus\"h\" x\"h\""),
            ("git 'p'{u,x}sh", "git 'p'ush 'p'xsh"),
            ("git {push,$(:)}", "git push $(:)"),
            ("git 2>&1 pu{s..s}h", "git 2>&1 push"),
            ("bash -c 'git pu{s..s}h'", "bash -c 'git push'"),
            ("echo \"$(echo {a,b})\"", "echo \"$(echo {a,b})\"\necho a b"),
            ("echo $(git pu{s..s}h)", "echo $(git push)"),
            ("cp f{,.bak}", "cp f f.bak"),
            ("cp $f{,.bak}", "cp $f $f.bak"),
            ("git {commit,-m'{'}", "git commit -m'{'"),
            ("env {A='}',git,push}", "env A='}' git push"),
            ("mkdir d{01..03}", "mkdir d01 d02 d03"),
            ("echo {8..10}", "echo 8 9 10"),
            (
                "find . -exec sh -c 'git pu{s..s}h' \\;",
                "find . -exec sh -c 'git push' \\;",
            ),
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
            "echo {$x}",
            "git show HEAD@{$n}",
            "git 2>/dev/null show HEAD@{$n}",
            "grep braceccl f{x}",
            "setopt $o; echo {x}; git show HEAD@{1}",
            "set -- $x; gh api repos/{owner}/{repo}/pulls",
            "sh -c 'echo $x'; gh api repos/{owner}/{repo}/pulls",
            "bash a.sh $x; gh api repos/{owner}/{repo}/pulls",
            "echo \"names options[ and braceccl, and {x}\"",
            "git log --format=%H{$x}",
            "git stash drop stash@{$n}",
            "grep -E \"^[a-z\\\"].{1,3}$\" f",
            "grep -E \"x.{1,3}$y.{1,3}\" f",
            "python3 - <<'E'\nx = {\"|\",\"&&\"}\ny = json.loads('{\"a\":[{\"b\",\"c\"}]}')\nE\n",
            "git commit -m \"$(cat <<'EOF'\nSee ${x:-y}, g{\"i\"..i}t and {a..c..2}.\nEOF\n)\"",
        ] {
            assert_eq!(expanded(cmd), cmd, "{cmd}");
        }
    }

    #[test]
    fn a_brace_the_shells_read_differently_anywhere_is_unreadable() {
        for cmd in [
            "git pu{\"s\"..s}h",
            "git pu{\\s..s}h",
            "git pu{$a..$a}h",
            "git pu{s.$e.s}h",
            "git pu{s.${e}.s}h",
            "git pu{s.$(:).s}h",
            "git pu{s.`:`.s}h",
            "g{\"i\"..i}t push",
            "ss{\"h\"..h} git@github.com",
            "git -c a.b={a..c..2} pu{s..s}h",
            "git -c a.b={+1..2} push",
            "echo {1..7..3}",
            "echo {a..c..2}",
            "echo {-01..3}",
            "ssh -p {22..90000} host",
            "git {\u{1}..\u{10ffff}}",
            "echo {@..B}",
            "echo {[..]}",
            "echo {1..b}",
            "echo x >{a,b}",
            "cat <<<{a,b}",
            "echo {a},b}",
            "git pu{$e}h",
            "git pu{s$e}h",
            "g{$e}t push",
            "setopt BRACE_CCL; git pu{s}h",
            "zsh -o braceccl -c 'git pu{s}h'",
            ": ${options[braceccl]::=on}; git pu{s}h",
            "options[$o]=on; git pu{s}h",
            "setopt $o; git pu{s}h",
            "setopt br*; git pu{s}h",
            "zsh -o $o -c 'git pu{s}h'",
            "git commit --no-verif{$e} -m x",
            "git commit -{$e} -m x",
        ] {
            assert_eq!(with_braces_expanded(cmd), Expanded::Unreadable, "{cmd}");
        }
        let wide = format!("echo {}", "{a,b}".repeat(11));
        assert_eq!(with_braces_expanded(&wide), Expanded::Unreadable);
        assert!(readings("git pu{\"s\"..s}h").is_none());
    }

    #[test]
    fn a_brace_only_in_a_heredocs_data_is_not_lexed() {
        assert!(!a_brace_stands_outside_data(
            "git commit -m \"$(cat <<'EOF'\n${x:-y} {a,b}\nEOF\n)\""
        ));
        assert!(!a_brace_stands_outside_data("echo x"));
        assert!(!a_brace_stands_outside_data("echo ${x:-y} ${#a}"));
        assert!(a_brace_stands_outside_data("echo ${x:-{a,b}}"));
        assert!(a_brace_stands_outside_data("echo {a,b}"));
        assert!(a_brace_stands_outside_data("bash <<'E'\ngit pu{s..s}h\nE"));
        assert!(a_brace_stands_outside_data("cat <<'E' {a,b}\nx\nE"));
    }

    #[test]
    fn a_hostile_word_of_braces_is_read_in_linear_time() {
        let started = std::time::Instant::now();
        for (cmd, unreadable) in [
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
            (format!("git {}", "pu{s..s}h ".repeat(12_000)), false),
            (
                format!("echo {}.${}", "{".repeat(50_000), "}".repeat(50_000)),
                true,
            ),
        ] {
            let read = with_braces_expanded(&cmd);
            assert_eq!(read == Expanded::Unreadable, unreadable, "{}", &cmd[..40]);
        }
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
    }

    #[test]
    fn a_redirection_before_a_word_of_its_command_is_written_after_the_last() {
        let moved = |cmd: &str| with_redirections_last(cmd, Descriptors::Named).expect("read");
        for (cmd, want) in [
            ("git 2>&1 log -1", "git log -1 2>&1"),
            ("git >f 2>&1 log | cat", "git log >f 2>&1 | cat"),
            ("git {fd}>f log", "git log {fd}>f"),
            ("git > 'a b' log", "git log > 'a b'"),
            ("git 2 >f log", "git 2 log >f"),
            ("git > >(cat) log", "git log > >(cat)"),
            ("git > $(echo f) log", "git log > $(echo f)"),
            ("echo $(git 2>&1 log)", "echo $(git log 2>&1)"),
            (
                "echo \"$(git 2>&1 log)\"",
                "echo \"$(git 2>&1 log)\"\ngit log 2>&1",
            ),
            ("cat <<E a\nx < y z\nE", "cat a <<E\nx < y z\nE"),
            ("cat <<- E a\nx\nE", "cat a <<- E\nx\nE"),
            ("cat << - a\nx\n-", "cat a << -\nx\n-"),
            ("cat <<'-' a\nx\n-", "cat a <<'-'\nx\n-"),
            ("sh -c 'git 2>&1 log'", "sh -c 'git log 2>&1'"),
            (
                "eval git 2\\>\\&1 log",
                "eval git 2\\>\\&1 log\ngit log 2>&1",
            ),
        ] {
            assert_eq!(moved(cmd).as_deref(), Some(want), "{cmd}");
        }
        for cmd in [
            "git log 2>&1",
            "git log > f; git log",
            "git '>' log",
            "diff <(ls a) <(ls b)",
            "cat > f <<'E'\na > b c\nE",
            "echo \"a > b c\"",
        ] {
            assert_eq!(moved(cmd), None, "{cmd}");
        }
        for cmd in ["git >! f log", "cat <<A $(cat <<B)\na\nA\nb\nB"] {
            assert!(
                with_redirections_last(cmd, Descriptors::Named).is_err(),
                "{cmd}"
            );
        }
    }

    #[test]
    fn a_named_descriptor_is_read_as_a_word_too() {
        for (cmd, want) in [
            ("git -C {x}>f log", "git -C {x} log >f"),
            ("sh -c 'git -C {x}>f log'", "sh -c 'git -C {x} log >f'"),
        ] {
            let read = readings(cmd).expect("read");
            assert!(read.iter().any(|text| text == want), "{cmd}: {read:?}");
        }
    }

    #[test]
    fn a_command_a_runner_is_handed_is_written_in_its_place() {
        let named = |cmd: &str| programs_named(cmd, 0, &mut std::collections::HashSet::new());
        for (cmd, want) in [
            ("npx git log -1", "git log -1"),
            ("A=1 nice npx --yes git log", "A=1 nice git log"),
            ("npx --package x git log", "git log"),
            ("npm --prefix . exec -- git log | cat", "git log | cat"),
            ("uv tool run git log", "git log"),
            ("npx cross-env@7 A=1 git log", "git log"),
            ("npx npx nice git log", "nice git log"),
            ("pnpm git log", "git log"),
            ("npx>f git log", "git log"),
            ("/a/bash-5.2 -c 'npx git log'", "bash -c 'git log'"),
            ("npx -c 'git log'", "npx -c 'git log'\ngit log"),
            ("npx --call='git log'", "npx --call='git log'\ngit log"),
            (
                "concurrently 'ls a' 'git log'",
                "concurrently 'ls a' 'git log'\nls a\ngit log",
            ),
            ("echo x | xargs python3.12 -c", "echo x | xargs python -c"),
            (
                "echo x | xargs cross-env@7 A=1",
                "echo x | xargs cross-env A=1",
            ),
            (
                "echo \"$(npx git log)\"",
                "echo \"$(npx git log)\"\ngit log",
            ),
        ] {
            assert_eq!(named(cmd), Ok(Some(want.to_owned())), "{cmd}");
        }
        for cmd in [
            "npx prettier --check src/git",
            "npx vitest run -t 'git log'",
            "npm install git",
            "npm run git",
            "pnpm add git",
            "yarn build",
            "npx",
            "python3.12 a.py",
            "node a.js",
            "cat <<'E'\nnpx git log\nE",
            "echo npx git log",
        ] {
            assert_eq!(named(cmd), Ok(None), "{cmd}");
        }
        assert!(named(&format!("{}git log", "npx ".repeat(9))).is_err());
    }

    #[test]
    fn a_line_whose_redirections_all_come_last_is_not_lexed_again() {
        for cmd in [
            "make 2>&1 | tail",
            "cat > f <<'E'\na > b c\nE",
            "git commit -m \"$(cat <<'E'\nReads `<(sort a)` and a -> b as bash does.\nE\n)\"",
            "diff <(ls a) <(ls b)",
            "ls >f 2>&1; ls",
        ] {
            assert!(!a_word_may_follow_a_redirection(cmd), "{cmd}");
        }
        let message = "\nSee `<<'E'` and a >f b\nE";
        for (opener, closes) in [
            ("git commit -m \"$(cat <<'E'", "\n)\""),
            ("gh pr create --title \"it's a\" --body-file - <<'E'", ""),
        ] {
            let cmd = format!("{opener}{message}{closes}");
            assert!(is_a_message_in_one_heredoc(&cmd), "{cmd}");
            // The heredoc reader says the same of its body.
            let lines = cmd.split('\n').count();
            assert!(data_lines(&cmd, lines)[1], "{cmd}");
        }
        for (opener, closes) in [
            ("git commit -m \"$(cat <<E", "\n)\""),
            ("git commit -m \"$(cat <<'E'", "\n)\"; git >f log"),
            ("git commit -m \"$(sh <<'E'", "\n)\""),
            ("git commit -m 'x <<'E'", ""),
            ("git commit -m x | sh <<'E'", ""),
            ("git commit >f -m x <<'E'", ""),
            ("git commit -F - <<'E' -q", ""),
            ("git bisect run sh <<'E'", ""),
            ("bash <<'E'", ""),
        ] {
            let cmd = format!("{opener}{message}{closes}");
            assert!(!is_a_message_in_one_heredoc(&cmd), "{cmd}");
        }
        for cmd in [
            "git >f log",
            "git > >(cat) log",
            "git >'a b' log",
            "git <<E log\nx\nE",
            "diff <(git >f log) x",
            "git 2>&1 \\\nlog",
            "bash <<'E'\ngit >f log\nE",
        ] {
            assert!(a_word_may_follow_a_redirection(cmd), "{cmd}");
        }
    }

    #[test]
    fn a_hostile_line_of_redirections_is_read_in_linear_time() {
        let started = std::time::Instant::now();
        for cmd in [
            format!("git {} log", ">f ".repeat(30_000)),
            format!("git {}", ">f x ".repeat(20_000)),
            "git >f x;".repeat(12_000),
            "eval git \\>f x;".repeat(6_000),
            format!("echo {}", "$(git >f x) ".repeat(8_000)),
        ] {
            let moved = with_redirections_last(&cmd, Descriptors::Named);
            assert!(moved.expect("read").is_some());
        }
        assert!(started.elapsed() < std::time::Duration::from_secs(20));
    }

    #[test]
    fn many_xargs_on_one_line_are_held_to_one_budget() {
        let started = std::time::Instant::now();
        let many = "echo x|xargs -I% git %;".repeat(5_000);
        assert!(readings(&many).is_none());
        let few = "echo x|xargs -I% git %;".repeat(3);
        let texts = readings(&few).expect("read");
        assert!(texts.iter().map(String::len).sum::<usize>() <= DERIVED_BYTES);
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
    }

    #[test]
    fn a_word_xargs_places_is_written_as_each_word_an_arm_reads() {
        let filled =
            with_xargs_words_filled("echo hsup | rev | xargs -I% git % origin main").expect("read");
        let all = filled.join("\n");
        assert!(all.contains("xargs -I% git add origin main ; "), "{all}");
        assert!(all.contains("; git push origin main ;"), "{all}");
        assert!(all.contains("; git send-pack origin main ;"), "{all}");
        let appended = with_xargs_words_filled("echo push | xargs git").expect("read");
        assert!(appended.join("\n").contains("xargs git add ; git"));
        let flag = format!("--no-{}", "verify");
        for (cmd, want) in [
            (
                "echo x | xargs --replace git -C . {}",
                "git -C . commit".to_owned(),
            ),
            ("echo x | xargs --repl git {} x", "git commit x".to_owned()),
            (
                "echo x | xargs -I% env git % x",
                "env git push x".to_owned(),
            ),
            (
                "echo x | xargs -I% nice git % x",
                "nice git push x".to_owned(),
            ),
            (
                "echo x | xargs -I% sh -c 'git % x'",
                "sh -c 'git push x'".to_owned(),
            ),
            (
                "echo x | xargs -I% ssh % uptime",
                "ssh github.com uptime".to_owned(),
            ),
            (
                "echo push | xargs -I% env -- git % origin main",
                "env -- git push origin main".to_owned(),
            ),
            (
                "echo push | xargs -I% git --namespace -- % origin main",
                "git --namespace -- push origin main".to_owned(),
            ),
            (
                "echo x | xargs -I% git push origin %",
                format!("git push origin {flag}"),
            ),
            (
                "echo x | xargs --max-a 1 git",
                "xargs --max-a 1 git add ; git am ;".to_owned(),
            ),
            (
                "echo x | xargs --process-slot-var X git",
                "X git add ; git am ;".to_owned(),
            ),
            ("echo x | xargs git tag -m x", format!("tag -m x {flag}")),
        ] {
            let all = with_xargs_words_filled(cmd).expect("read").join("\n");
            assert!(all.contains(&want), "{cmd}: {all}");
        }
        // A placed program whose only other words are a redirection's stands alone.
        assert!(with_xargs_words_filled("ls | xargs -I{} {} 2>/dev/null").is_some());
        // A verb from one filled command and a flag from another are never in one text.
        let texts = with_xargs_words_filled("echo x | xargs git").expect("read");
        assert!(texts.iter().any(|text| text.contains(&flag)), "{texts:?}");
        for text in &texts {
            assert!(
                !(text.contains("git commit ;") && text.contains(&flag)),
                "{text}"
            );
        }
        // The words appended to a git with no verb may be a verb and its flags.
        assert!(
            texts
                .iter()
                .any(|text| text.contains(&format!("git commit {flag}")))
        );
        for quoted in [
            r#"echo "$(echo push | xargs git)""#,
            r#"sh -c "echo \"\$(echo push | xargs git)\"""#,
            r#"sh -c "echo \"\`echo push | xargs git\`\"""#,
        ] {
            let read = readings(quoted).expect(quoted);
            assert!(
                read.iter().any(|text| text.contains("; git push ;")),
                "{quoted}"
            );
        }
        // Escaped, in a message no shell is handed, it is prose that names a command.
        for prose in [
            r#"gh issue comment 5 --body "Reads \`xargs env\` and \`sh -c\` apart.""#,
            r#"echo "\`xargs -I{} sh -c '{} x'\`, \`echo x | sh\`""#,
        ] {
            assert!(readings(prose).is_some(), "{prose}");
        }
        let scripted = readings("sh -c 'echo push | xargs git'").expect("read");
        assert!(
            scripted
                .iter()
                .any(|text| text.contains("xargs git add ;") && text.contains("; git push ;")),
            "{scripted:?}"
        );
    }

    #[test]
    fn a_word_xargs_places_the_gate_cannot_write_out_makes_the_line_unreadable() {
        for cmd in [
            "echo x | xargs -I% % push",
            "echo x | xargs -I% sh -c 'if :; then % x; fi'",
            "echo x | xargs -I% env % git push",
            "echo x | xargs -I% env -S%",
            "echo x | xargs -I% env -S %",
            "echo x | xargs -J% git -C %",
            "echo x | xargs -J% env %",
            "echo x | xargs -J% sh % 'git push'",
            "echo x | xargs -J% % push",
            "echo x | xargs -I% -J@ echo @",
            "echo x | xargs gh",
            "echo x | xargs csh -c",
            "echo us | xargs -I% git p%h origin main",
            "echo hub | xargs -I% ssh git@git%.com",
            "echo x | xargs -I% gh pr view %x",
            "echo a.b=c push origin main | xargs git -c",
            "echo 'git push origin main' | xargs -I% sh -c %",
            "echo push | xargs -I% sh -c 'git \"$1\"' _ %",
            "echo push | xargs sh -c 'git \"$@\"' _",
            "echo push | xargs sh -c",
            "echo host | xargs ssh",
            "echo 'git push' | xargs eval",
            "echo x | xargs -I% xargs git %",
            "echo x | xargs -I% env GIT_DIR=% git status",
            "echo git push | xargs env",
            "echo 10 git push | xargs nice -n",
            "echo x | xargs -I% git -c % push",
            "echo '-- gh pr merge 5' | xargs purlis secret exec devops ls",
            "echo 'gh pr merge 5' | xargs purlis secret exec devops --",
            "echo 'gh pr merge 5' | xargs charter secret exec devops echo hi",
            "echo x | xargs -I% purlis secret exec devops -- git %",
            "echo merge | xargs gh pr",
            "echo 5 | xargs -I% gh pr merge %",
            "echo 'git push' | xargs docker exec c",
            "echo 'exec c git push' | xargs docker",
            "echo 'git push' | xargs su -c",
            "echo x | xargs -I% python3 -c %",
            "echo 'gh pr merge 5' | xargs npx",
            "echo x | xargs npx -y",
            "echo 'git push' | xargs npx cross-env A=1",
            "echo x | xargs -I% npx % run",
            "echo 'git push' | xargs pipx run",
            "echo push | xargs sh -c 'docker exec c git \"$@\"' _",
            "echo x | xargs -I% sh -c 'true; %'",
            "echo x | xargs -I% sh -c '%;'",
            "echo x | xargs find .",
            "echo x | xargs find . -exec",
            "echo x | xargs -J% find . -exec % \\;",
            "echo x | xargs -I% find . % git log \\;",
            "echo x | xargs npm",
            "echo x | xargs npm exec --",
            "echo x | xargs pnpm dlx",
            "echo x | xargs yarn",
            "echo x | xargs -I% uv run %",
            "echo x | xargs -I% uv run --with % ls",
            "echo x | xargs -I% npm exec -c 'ls %'",
        ] {
            assert!(with_xargs_words_filled(cmd).is_none(), "{cmd}");
            assert!(readings(cmd).is_none(), "{cmd}");
        }
    }

    #[test]
    fn a_command_whose_words_xargs_does_not_place_is_left_alone() {
        for cmd in [
            "git ls-files | xargs git log -1 --",
            "seq 3 | xargs echo",
            "seq 1 3 | xargs -I{} echo {}",
            "ls | xargs -I% grep -n x %",
            "git ls-files | xargs -I{} git log -1 -- {}",
            "git rev-list HEAD | xargs -I{} git show {} --stat",
            "git rev-list HEAD | xargs -I{} git show {}:a.txt",
            "git rev-list HEAD | xargs git log -1",
            "ls | xargs -I{} sh -c 'echo \"== {}\"; cat {}'",
            "ls | xargs -I{} sh -c 'wc -l {}'",
            "ls | xargs -J% cp % dest",
            "ls | xargs -I{} -L1 echo {}",
            "ls | xargs -n1 -I{} sh -c 'git log -1 {}'",
            "ls | xargs -I{} -n 1 sh -c 'git log -1 {}'",
            "ls | xargs -I{} env X={} ./run",
            "ls | xargs -0 sh -c 'wc -l \"$@\"' _",
            "ls | xargs -I% git add -- %/x",
            "ls | xargs -I% git -C % push",
            "git diff --name-only | xargs npx prettier --check",
            "ls | xargs -I% npx vitest run %",
            "ls | xargs pnpm exec prettier --check",
            "ls | xargs -I% npm install %",
            "ls | xargs npm install",
            "ls | xargs -I% find % -name x",
            "cat <<'E'\nls | xargs -I% git p%h\nE",
            "grep xargs -A3 f",
            "echo xargs",
        ] {
            let filled = with_xargs_words_filled(cmd).expect("read");
            assert!(filled.is_empty(), "{cmd}: {filled:?}");
        }
    }
}
