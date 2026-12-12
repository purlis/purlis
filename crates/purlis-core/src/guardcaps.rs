// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The caps a command meets before any guard reads it (#1355).
//!
//! A harness gives a `PreToolUse` hook a fixed time, and whether it lets the tool call through
//! when that time runs out is the harness's choice. Every guard's cost is meant to grow with the
//! command's length, but reviews kept finding shapes whose cost grew much faster: substitutions
//! nested inside quotes inside substitutions, chains of wrapper programs. So the command is
//! measured first, each cap in time linear in its length, and refused with one sentence when it
//! is past one:
//!
//! - **Its size**, [`MAX_COMMAND_BYTES`]. Chosen so an ASCII pull request body at a forge's
//!   largest (GitHub's 65,536 characters) still fits in a heredoc, with room to spare. A body
//!   in a script that takes more bytes a character is longer than that, and its route out is a
//!   file: `--body-file`, `git commit -F`.
//! - **How deeply its substitutions nest**, [`MAX_NESTING`], as
//!   [`shellseg::substitution_depth`] reads it. Reading a line's substitutions costs its length
//!   times this, so bounding it is what keeps the reading linear. A string a guard derives from
//!   the command and reads in turn is held to it too: a reading that meets one nested deeper
//!   fails closed ([`shellseg::too_deep_within`]).
//! - **How many wrapper programs stand in front of one program**, [`MAX_LAYERS`]: `env`,
//!   `nice`, `eval`, a shell's `-c` and the rest, each a layer a guard reads through to find the
//!   program. Counted in command position, segment by segment, so a word in quoted prose is
//!   never a layer.
//!
//! The caps are the cheap first line. The hook's time budget is the backstop behind them: a
//! shape that slips past every cap and is still slow is refused when the budget runs out, never
//! timed out by the harness (`purlis-cli`'s `guard.rs`).
//!
//! The caps refuse; they never allow. A command inside them is read by every guard as before.

use crate::{heredoc, shellseg, shellwrap};

/// The trace reason a command refused here is tallied under.
pub const REASON: &str = "too-big-to-check";

/// The longest command, in bytes, a guard reads.
///
/// Measured (#1355): a 65,536-character ASCII pull request body in a quoted heredoc is under
/// 70 KB, so this holds an ASCII body at a forge's largest with room to spare. A body in a
/// script of two, three or four bytes a character is not held at that length, and the refusal
/// names the route out, a file the forge CLI reads (`--body-file`). Every guard's cost is
/// linear in the size up to here, and `every_guard_reads_a_hostile_command_in_linear_time`
/// holds the whole verdict on the slowest shapes known to its length, and, in an optimised
/// build each night, at this size and at the nesting cap well inside the hook's budget.
pub const MAX_COMMAND_BYTES: usize = 128 * 1024;

/// The deepest substitutions may nest. A commit message in `"$(cat <<'EOF'` is one level; the
/// deepest any of this repository's 3,000 latest commit messages reaches in a heredoc is 3
/// (measured for #1355), so 8 leaves room for a real command and none for a crafted one. It is
/// also as far out as [`shellseg::joined_segments`] hands a token, which is what keeps that
/// reading linear for any string; a reading that would have to go further fails closed.
pub const MAX_NESTING: usize = 8;

/// The most wrapper programs one program is run through — the cap the guards already held per
/// segment ([`shellwrap::split_env_chdir`]'s layers, #1286), with `eval` and a shell's `-c`
/// counted as layers too, applied before any guard parses the command.
pub const MAX_LAYERS: usize = 64;

/// How many commands deep the release floor reads a command inside a command: a shell's
/// script, an alias's expansion, the words fed to a shell's stdin (#866).
pub const MAX_COMMAND_DEPTH: usize = 16;

/// Whether one segment runs its program through more than [`MAX_LAYERS`] layers: the wrappers
/// [`shellwrap::split_env_chdir`] reads through, then `eval` or a shell's `-c`, then the
/// wrappers after that, each standing where the program would. Only words in command position
/// count, so prose a command carries in quotes is one word and never a layer.
///
/// Each round reads the words the wrappers left ([`shellwrap::Invocation::argv`]), never an
/// index into `segment`: `env -S` unpacks one word into several, so what the walk took is no
/// count of the segment's words (#9251).
///
/// Linear in the segment: every round takes one layer at least, and it stops past the cap.
fn too_many_layers(segment: &[String]) -> bool {
    let mut layers = 0usize;
    let mut words = segment.to_vec();
    loop {
        let mut it = shellwrap::split_env_chdir(&words);
        layers += it.layers.len();
        if it.too_deep || layers > MAX_LAYERS {
            return true;
        }
        let base = shellwrap::base_lower(&it.prog);
        let past = if base == "eval" {
            // bash and zsh take a leading `--` as the end of `eval`'s options, as the readers
            // do (#9236).
            1 + usize::from(it.argv.get(1).is_some_and(|w| w == "--"))
        } else if shellwrap::is_string_shell(&base) {
            // The shell's own options as the readers walk them, a value an option takes
            // included (`-o pipefail`, `--rcfile rc`), and among them a `-c`, alone or in a
            // cluster (`-lc`).
            let (runs_a_string, operand) = shellwrap::shell_options_end(&it.argv, false);
            if !runs_a_string {
                return false;
            }
            operand
        } else {
            return false;
        };
        layers += 1;
        if layers > MAX_LAYERS {
            return true;
        }
        it.argv.drain(..past.min(it.argv.len()));
        words = it.argv;
    }
}

/// The sentence a command nested too deeply to read is refused with.
pub fn too_deep_refusal() -> String {
    format!(
        "this command's substitutions are too deeply nested for purlis to check in time (the \
         most it reads is {MAX_NESTING} levels), so split it into smaller commands, or pass \
         long text with `--body-file` / `git commit -F <file>`."
    )
}

/// The sentence a command is refused with where a part of it has no end purlis can find for
/// certain, so what follows it cannot be read (#8657 round 3).
pub fn unreadable_refusal() -> String {
    format!(
        "purlis cannot tell for certain where a `${{…}}` or a `$(…)` in this command ends (a \
         `case` inside `$(…)`, a comment the shells read differently, or `${{…}}` nested past \
         {MAX_NESTING} levels), so it cannot check what runs after it. Put that part in a \
         command of its own, or write the script to a file and run the file."
    )
}

/// The trace reason a line is refused under where a function it defines may write.
pub const BODY_REASON: &str = "a-body-that-may-write";

/// The programs a function's body may write with: git and the forges' and purlis's own.
const WRITERS: [&str; 6] = ["git", "gh", "glab", "hub", "jj", "purlis"];

/// The builtins that run what their words or a file hold, or a name the line does not spell.
const RUNNERS: [&str; 7] = ["eval", "source", ".", "exec", "builtin", "command", "trap"];

/// **Why a line that defines a shell function whose body may write is refused, or `None`**
/// (O5, round 5): the guards do not read a function's body. They read the body's first command
/// from a place they cannot name, and every other command of it as the line's, so a write a
/// body holds is not judged as the same write written plainly. A line that defines a function
/// anywhere the guards walk (the line itself, a text it hands `eval`, `source`, `.`, a shell or
/// a here-string, and any substitution in them) is refused where that text, or any text in it,
/// names a program that may write ([`WRITERS`]) or runs a program it does not spell (a variable,
/// a substitution, a glob, `"$@"`, `eval`, `source`, a shell). The one exemption is a git that
/// only reads, strictly: one of an explicit list of reads, written plainly as its segment's own
/// program, with no pipe, redirect or assignment in front, on a line that sets no variable,
/// option or alias anywhere ([`a_plain_git_read`], [`sets_the_environment`]). The guard
/// oracle's clean list holds such bodies. Any other defining line is read as before O5
/// ([`shellseg::reading_as_before_where_a_function_may_be_defined`]).
///
/// The reading is per text, not per body: where a body ends is not something the walk knows,
/// so a write anywhere in a defining text counts. Stricter than the body alone, on purpose: it
/// is safe whatever the body holds. A line that defines no function pays one scan of its text
/// ([`shellseg::may_define_a_function`]).
pub fn function_body_refusal(cmd: &str) -> Option<String> {
    if !shellseg::may_define_a_function(cmd) {
        return None;
    }
    let (defines, may_write) = defines_and_may_write(cmd, 0);
    (defines && may_write).then(|| {
        "a function body that may write is not read: this command defines a shell function, and \
         a text of it runs a git that may write, names gh, glab, hub, jj or purlis, or runs a \
         program it does not spell. Write the commands plainly on the line, without the \
         function."
            .to_owned()
    })
}

/// Whether `text`, or a text in it, defines a function, and whether any of them names a
/// program that may write or runs one it does not spell. A git read written plainly counts as
/// a write where any text of the line sets the environment, an option or an alias.
fn defines_and_may_write(text: &str, depth: usize) -> (bool, bool) {
    let found = defining_texts(text, depth);
    (
        found.defines,
        found.may_write || (found.reads && found.sets),
    )
}

/// What the walk finds in a text and the texts in it.
#[derive(Default)]
struct Found {
    /// A function is defined.
    defines: bool,
    /// A program that may write is named, or one is run that the text does not spell.
    may_write: bool,
    /// A git read written plainly ([`a_plain_git_read`]) stands as a program.
    reads: bool,
    /// The environment, an option or an alias is set ([`sets_the_environment`]).
    sets: bool,
}

/// [`Found`] for `text` and every text in it. Past [`MAX_NESTING`] texts deep, or where a text
/// does not lex, it defines and may write.
fn defining_texts(text: &str, depth: usize) -> Found {
    let unreadable = Found {
        defines: true,
        may_write: true,
        ..Found::default()
    };
    if depth > MAX_NESTING {
        return unreadable;
    }
    // A heredoc's body is read only where a shell runs it: one nothing runs is data, and one
    // only another language's interpreter runs (`python3 - <<'EOF'`) holds no shell command.
    let lines;
    let text = if text.contains("<<") {
        lines = heredoc::lines_a_shell_runs(text);
        lines.as_str()
    } else {
        text
    };
    let Some(segments) = shellseg::joined_argv(text) else {
        return unreadable;
    };
    let mut found = Found::default();
    let mut inner = Vec::new();
    for segment in &segments {
        let argv = &segment.argv;
        let at = program_at(argv);
        found.defines |= defines_a_function(argv);
        found.may_write |= names_a_writer(segment) || runs_an_unspelled_program(argv);
        found.reads |= argv.get(at).is_some_and(|w| w == "git") && a_plain_git_read(segment, at);
        found.sets |= sets_the_environment(argv);
        inner.extend(scripts_within(argv));
    }
    inner.extend(substitutions_within(text));
    for inner in inner {
        if found.defines && found.may_write {
            break;
        }
        if inner == text {
            continue;
        }
        let more = defining_texts(&inner, depth + 1);
        found.defines |= more.defines;
        found.may_write |= more.may_write;
        found.reads |= more.reads;
        found.sets |= more.sets;
    }
    found
}

/// Where the program stands in `argv`: past a definition's header, the keywords and the
/// assignments in front of it.
fn program_at(argv: &[String]) -> usize {
    let mut at = shellwrap::past_function_headers(argv).unwrap_or(0);
    while argv.get(at).is_some_and(|word| {
        shellwrap::SHELL_KEYWORDS.contains(&word.as_str()) || shellwrap::is_env_assignment(word)
    }) {
        at += 1;
    }
    at
}

/// Whether a segment opens a function's definition, in the shapes the walk hands one out:
/// `f ( ) …`, `function f …`, and the header a `(` before it leaves as `f (` or `f ( {`.
fn defines_a_function(argv: &[String]) -> bool {
    if shellwrap::past_function_headers(argv).is_some() {
        return true;
    }
    let at = program_at(argv);
    let word = |k: usize| argv.get(k).map(String::as_str);
    if word(at) == Some("function") && word(at + 1).is_some() {
        return true;
    }
    word(at).is_some()
        && word(at + 1) == Some("(")
        && matches!(word(at + 2), None | Some(")" | "{" | "("))
}

/// Whether a word of a segment names a program that may write: as a bare name wherever it
/// stands (an operand a wrapper runs, `xargs git`), or by a path in the program's place. A git
/// that is the segment's own program and only reads, written plainly ([`a_plain_git_read`]),
/// is none.
fn names_a_writer(segment: &shellseg::JoinedSegment) -> bool {
    let argv = &segment.argv;
    let writer = |word: &str| WRITERS.contains(&shellwrap::base_lower(word).as_str());
    let at = program_at(argv);
    argv.iter().enumerate().any(|(j, word)| {
        !word.contains('/') && writer(word) && !(j == at && a_plain_git_read(segment, at))
    }) || argv.get(at..).is_some_and(|rest| {
        let prog = shellwrap::split_env_chdir(rest).prog;
        !rest.is_empty() && prog.contains('/') && writer(&prog)
    })
}

/// The git reads a function's body may hold and still count as no write (O5, round 5): each
/// subcommand with the option words it may carry, exactly as written, and whether it takes
/// operands ([`an_operand`]). Nothing else counts: an allowlist, not a reading of git's options,
/// so no option that writes a file, runs a program or abbreviates one can slip in.
const PURE_READS: [(&str, &[&str], bool); 8] = [
    (
        "status",
        &["-s", "--short", "-b", "--branch", "--porcelain"],
        false,
    ),
    ("log", &["--oneline", "--stat"], true),
    ("show", &["--oneline", "--stat"], true),
    ("diff", &["--stat", "--cached", "--name-only"], true),
    (
        "rev-parse",
        &["--show-toplevel", "--abbrev-ref", "--git-dir"],
        true,
    ),
    ("branch", &["--list", "--show-current"], false),
    ("tag", &["--list", "-l"], false),
    ("remote", &["-v"], false),
];

/// Whether the segment's program, at `at`, is a git that only reads, written plainly (O5,
/// round 5): `git` itself (no wrapper, no path), no assignment in front, in no substitution, no
/// pipe on either side, then a subcommand of [`PURE_READS`] with only its own option words
/// (`log` also `-<count>`) and plain operands, or exactly `config --get <name>` or `stash list`. A global option, a word
/// the shell fills in, a redirect or any other option is not in the list, so it makes the git a
/// may-write. An assignment elsewhere on the line is read by [`sets_the_environment`].
fn a_plain_git_read(segment: &shellseg::JoinedSegment, at: usize) -> bool {
    let argv = &segment.argv;
    let piped = |op: &Option<String>| matches!(op.as_deref(), Some("|" | "|&"));
    if argv[at] != "git"
        || segment.substituted
        || piped(&segment.before)
        || piped(&segment.after)
        || argv[..at]
            .iter()
            .any(|word| shellwrap::is_env_assignment(word))
    {
        return false;
    }
    let words: Vec<&str> = argv[at + 1..].iter().map(String::as_str).collect();
    let Some((&sub, rest)) = words.split_first() else {
        return false;
    };
    // Each takes one exact shape: a bare `git stash` pushes a stash, so `list` is required.
    match sub {
        "config" => return matches!(rest, ["--get", name] if a_config_name(name)),
        "stash" => return rest == ["list"],
        _ => {}
    }
    PURE_READS.iter().any(|&(name, options, operands)| {
        name == sub
            && rest.iter().all(|word| {
                options.contains(word)
                    || (sub == "log" && a_count(word))
                    || (operands && an_operand(word))
            })
    })
}

/// `-<digits>`: how many commits `git log` shows.
fn a_count(word: &str) -> bool {
    word.strip_prefix('-')
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// A revision or a path written plainly: a letter or digit first, then letters, digits and
/// `._/~^-` only. No option, no word the shell fills in, no redirect, no `@{…}`.
fn an_operand(word: &str) -> bool {
    word.starts_with(|c: char| c.is_ascii_alphanumeric())
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._/~^-".contains(c))
}

/// A config key written plainly: `section.name`, letters, digits, `.` and `-`.
fn a_config_name(word: &str) -> bool {
    word.starts_with(|c: char| c.is_ascii_alphabetic())
        && word.contains('.')
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || ".-".contains(c))
}

/// The builtins that set a variable, an option or an alias, or say how a name is run: what can
/// change the git a body runs, or its environment, from elsewhere on the line.
const SETTERS: [&str; 22] = [
    "export",
    "declare",
    "typeset",
    "local",
    "readonly",
    "set",
    "setopt",
    "unsetopt",
    "emulate",
    "alias",
    "unalias",
    "unset",
    "read",
    "mapfile",
    "readarray",
    "getopts",
    "printf",
    "let",
    "functions",
    "enable",
    "hash",
    "shopt",
];

/// Whether a segment sets the environment or how a name runs (O5, round 5): an assignment in
/// front of its program or standing alone, a loop's variable, a builtin of [`SETTERS`], an
/// arithmetic command, or a `${…}` (which can assign, `${X:=…}`). Where any segment of a
/// defining line does, no git read on it counts as one.
fn sets_the_environment(argv: &[String]) -> bool {
    let at = program_at(argv);
    argv[..at]
        .iter()
        .any(|word| shellwrap::is_env_assignment(word) || matches!(word.as_str(), "for" | "select"))
        || argv
            .get(at)
            .is_some_and(|prog| SETTERS.contains(&prog.as_str()) || prog.starts_with("(("))
        || argv.iter().any(|word| word.contains("${"))
}

/// Whether a segment runs a program it does not spell: a variable, a substitution, a glob or a
/// brace in the program's place, or a builtin or shell that runs what it is handed where the walk
/// has no text of it to read ([`texts_within`] reads the ones it has).
fn runs_an_unspelled_program(argv: &[String]) -> bool {
    let at = program_at(argv);
    let Some(rest) = argv.get(at..).filter(|rest| !rest.is_empty()) else {
        return false;
    };
    let call = shellwrap::split_env_chdir(rest);
    let prog = &call.prog;
    if prog.is_empty() {
        return false;
    }
    let base = shellwrap::base_lower(prog);
    prog.contains(['$', '`', '*', '?', '[', '{'])
        || prog.contains(shellseg::SUBSTITUTED)
        || ((RUNNERS.contains(&base.as_str()) || shellwrap::is_string_shell(&base))
            && shellwrap::scripts_handed_on(prog, &call.argv).is_empty())
}

/// The texts a segment hands a shell to run: a shell's or `eval`'s script, and a here-string.
fn scripts_within(argv: &[String]) -> Vec<String> {
    let at = program_at(argv);
    argv.get(at..).map_or_else(Vec::new, |rest| {
        let call = shellwrap::split_env_chdir(rest);
        shellwrap::scripts_handed_on(&call.prog, &call.argv)
    })
}

/// Each word of `text` in which the shell runs a substitution (`"$(…)"`, a backtick, `<(…)`):
/// one whose source spelling holds one outside single quotes. A single-quoted word is text
/// (`-m 'call `f()` first'`), and a word the walk could not measure is read.
fn substitutions_within(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for reading in shellseg::segment_readings(text) {
        for (k, word) in reading.own.iter().enumerate() {
            let source = reading.own_source.get(k).map_or("", String::as_str);
            let expands = |spelled: &str| {
                spelled.contains("$(") || spelled.contains('`') || spelled.contains("<(")
            };
            if expands(word)
                && (source.is_empty() || expands(&outside_single_quotes(source)))
                && !out.contains(word)
            {
                out.push(word.clone());
            }
        }
    }
    out
}

/// `spelled` with what single quotes (and `$'…'`) hold taken out: what the shell expands.
fn outside_single_quotes(spelled: &str) -> String {
    let mut out = String::with_capacity(spelled.len());
    let mut chars = spelled.chars();
    let mut double = false;
    while let Some(c) = chars.next() {
        match c {
            '\\' if !double => {
                chars.next();
            }
            '\\' => {
                out.push(c);
                if let Some(next) = chars.next() {
                    out.push(next);
                }
            }
            '"' => {
                double = !double;
                out.push(c);
            }
            '\'' if !double => {
                // In `$'…'` a backslash escapes the next character, a quote included.
                let ansi = out.ends_with('$');
                if ansi {
                    out.pop();
                }
                while let Some(q) = chars.next() {
                    if q == '\'' {
                        break;
                    }
                    if ansi && q == '\\' {
                        chars.next();
                    }
                }
            }
            _ => out.push(c),
        }
    }
    out
}

/// Why `cmd` is too big for the guards to read in time, or `None` when it is inside every cap.
pub fn refusal(cmd: &str) -> Option<String> {
    if cmd.len() > MAX_COMMAND_BYTES {
        return Some(format!(
            "this command is too long for purlis to check in time ({} bytes; the most it reads \
             is {MAX_COMMAND_BYTES}), so split it into smaller commands, or put the long text \
             in a file and pass the file: a pull request or issue body with `--body-file`, a \
             commit message with `git commit -F`.",
            cmd.len()
        ));
    }
    let (segments, depth) = shellseg::segments_and_depth(cmd);
    if depth > MAX_NESTING {
        return Some(too_deep_refusal());
    }
    if segments.iter().any(|segment| too_many_layers(segment)) {
        return Some(format!(
            "this command runs its program through more than {MAX_LAYERS} wrapper programs \
             (`env`, `nice`, `eval`, a shell's `-c` and the like), which is too deeply nested \
             for purlis to check in time, so split it into smaller commands."
        ));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A defining line is refused where a text of it may write, and nowhere else (O5, round 5);
    /// a line that defines no function is never asked.
    #[test]
    fn a_line_is_refused_where_a_function_it_defines_may_write() {
        for cmd in [
            "(g() { git add -A; }; g)",
            "function g { gh pr list; }; g",
            "g() git add -A; g",
            "g() { $X; }; g",
            "g() { \"$@\"; }; g",
            "g() { eval \"$1\"; }; g x",
            "g() { source ./x; }; g",
            "eval 'g() { git add -A; }; g'",
            "bash -c 'g() { jj log; }; g'",
            ". /dev/stdin <<< 'g() { purlis worktree push; }'",
            "g() { :; }; git add -A",
            "g() { /usr/bin/git add -A; }; g",
            "bash <<'EOF'\ng() { git add -A; }; g\nEOF",
            "git commit -m \"Call `f() { :; }` first.\"",
            "echo $'a\\'b'\"$(g() { git add -A; }; g)\"",
            "echo 'a'\"$(g() { git add -A; }; g)\"",
            "g() { git status; git add -A; }; g",
            "g() { git log $X; }; g",
            "g() { git -C /x status; }; g",
            "g() { git branch -v topic; }; g",
            "g() { git -c core.pager=x log; }; g",
            "g() { GIT_DIR=/x git log; }; g",
            "g() { PAGER=x git log; }; g",
            "g() { git log --output=f; }; g",
            "g() { git log --out=f; }; g",
            "g() { git diff --ext-diff; }; g",
            "g() { git diff --textconv; }; g",
            "g() { git grep -Ovim x; }; g",
            "g() { git log > f; }; g",
            "g() { git log 2>f; }; g",
            "g() { git log {a,b}; }; g",
            "g() { git log | sh; }; g",
            "g() { git log | xargs git add; }; g",
            "g() { git status; gh pr list; }; g",
            "g() { git status --short | cat; }; g",
            "g() { cat x | git log; }; g",
            "g() { git diff --stat >/dev/null 2>&1; }; g",
            "g() { git remote -v 2> /dev/null; }; g",
            "g() { ORACLE=1 git stash list; }; g",
            "g() { git --no-pager log; }; g",
            "g() { git log --textc; }; g",
        ] {
            assert!(function_body_refusal(cmd).is_some(), "{cmd:?}");
        }
        for cmd in [
            "g() { ls; }; g",
            "g() { git status; }; g",
            "g() { git log -1 --oneline; }; g; g",
            "function oracle_g { cd . && git tag --list; }; oracle_g",
            "oracle_f() { git config --get user.name; }; oracle_f",
            "function oracle_g { git status --short; }; oracle_g",
            "g() { ! git rev-parse --show-toplevel; }; g",
            "g() { git show --stat --oneline HEAD~1; }; g",
            "eval 'g() { echo hi; }'; g",
            "g() { eval date; }; g",
            "git status",
            "x=$(git log -1); echo \"$x\"",
            "gh pr create --title x --body 'call foo() first'",
            "git commit -m \"$(cat <<'EOF'\nCall foo() first.\nEOF\n)\"",
            "node -e 'function f() { return 1 }'",
            "cd /x/purlis && python3 - <<'EOF'\ndef main():\n    pass\nmain()\nEOF",
            "cat > f.sh <<'EOF'\ng() { git add -A; }\nEOF",
            "git commit -m 'Call `foo()` first.'",
            "gh pr create --body 'Run `$(f() { :; })` once'",
        ] {
            assert_eq!(function_body_refusal(cmd), None, "{cmd:?}");
        }
    }

    /// **A git read in a body counts as no write only strictly** (O5, round 5): one of an
    /// explicit list of reads, as its segment's own program, out of any substitution, with no
    /// pipe, redirect or assignment in front, on a line that sets no variable, option or alias
    /// anywhere. Anything more makes it a may-write, and the defining line is refused.
    #[test]
    fn a_git_read_in_a_body_counts_as_a_read_only_strictly() {
        let mut wrong = Vec::new();
        for cmd in [
            "x=$(g() { git log -1; }; g)",
            "echo \"$( (g() { git log; }; g) )\"",
            "echo \"$(g() { git log; }; g)\"",
            "g() { echo \"$(git rev-parse --show-toplevel)\"; }; g",
            "g() { xargs time git status; }; g",
            "g() { time git status; }; g",
            "g() { nice git status; }; g",
            "g() { command git status; }; g",
            "g() { git fetch; }; g",
            "g() { git fetch --stdin .; }; g",
            "g() { git stash -- list; }; g",
            "g() { git stash; }; g",
            "g() { git ls-remote --upload-pack=x .; }; g",
            "g() { git archive --remote=. HEAD; }; g",
            "g() { git log -1 --format=%H; }; g",
            "g() { git log -1 -- x; }; g",
            "g() { git log @{u}; }; g",
            "g() { git config --get core.pager x; }; g",
            "g() { git config core.pager x; }; g",
            "g() { git branch topic; }; g",
            "g() { git tag x; }; g",
            "g() { git remote add o x; }; g",
            "g() { git diff; }; X=1 g",
            "g() { git diff; }; export X=1; g",
            "X=1; g() { git status; }; g",
            "g() { git status; }; declare -x X=1; g",
            "g() { git status; }; set -a; g",
            "alias -g status=x\ng() { git status; }; g",
            "alias x=y; g() { git log; }; g",
            "g() { git log; }; : ${X:=1}; g",
            "for X in 1; do g() { git status; }; g; done",
            "g() { git status; }; read X; g",
            "g() { git status; }; setopt allexport; g",
            "g() { git status; }; ((X=1)); g",
            "g() { git status |& cat; }; g",
            "g() { git status <<< x; }; g",
            "g() { git status &> f; }; g",
        ] {
            if function_body_refusal(cmd).is_none() {
                wrong.push(format!("let through: {cmd:?}"));
            }
        }
        for cmd in [
            "g() { git status; }; g",
            "g() { git status -s; git branch --show-current; }; g",
            "g() { git log -3 --oneline main; }; g",
            "g() { git diff --cached --stat; }; g",
            "g() { git remote -v && git tag -l; }; g",
            "g() { cd . && git stash list; }; g",
            "g() { git rev-parse --abbrev-ref HEAD || true; }; g",
        ] {
            if function_body_refusal(cmd).is_some() {
                wrong.push(format!("refused: {cmd:?}"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    #[test]
    fn a_commit_heredoc_is_one_level_deep() {
        let cmd = "git commit -m \"$(cat <<'EOF'\nIt's done (see #1).\nEOF\n)\"";
        assert!(
            shellseg::substitution_depth(cmd) <= 4,
            "{}",
            shellseg::substitution_depth(cmd)
        );
        assert_eq!(refusal(cmd), None);
    }

    #[test]
    fn depth_counts_substitutions_open_at_once_and_not_ones_in_a_row() {
        assert_eq!(shellseg::substitution_depth("echo $(a $(b <(c)))"), 3);
        assert_eq!(shellseg::substitution_depth("echo $(a) $(b) $(c)"), 1);
        assert_eq!(shellseg::substitution_depth("echo '$(a $(b))'"), 0);
    }

    /// Words split from a line: what [`too_many_layers`] is handed for one segment.
    fn words(line: &str) -> Vec<String> {
        line.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn layers_are_counted_in_command_position_and_only_there() {
        let at_the_cap = format!("{}ls", "env ".repeat(MAX_LAYERS));
        assert!(!too_many_layers(&words(&at_the_cap)));
        let past_it = format!("env {at_the_cap}");
        assert!(too_many_layers(&words(&past_it)));
        // `eval` and a shell's `-c`, in any cluster, are layers as a wrapper is.
        let mixed = format!("{}ls", "eval nice bash -lc ".repeat(MAX_LAYERS / 3 + 1));
        assert!(too_many_layers(&words(&mixed)));
        // Words that are not where a program stands are not layers.
        let prose = format!("echo {}", "env nice eval bash -c ".repeat(MAX_LAYERS));
        assert!(!too_many_layers(&words(&prose)));
    }

    #[test]
    fn an_evals_end_of_options_and_a_shells_option_values_are_read_past() {
        // #9256: `eval --` runs what follows it, as every reader takes it since #9236.
        let ends = format!("{}ls", "eval -- ".repeat(MAX_LAYERS + 1));
        assert!(too_many_layers(&words(&ends)));
        // An option's value is no program: `-o pipefail`, `-O extglob`, `--rcfile rc`.
        for shell in [
            "bash -o pipefail -c ",
            "bash -euo pipefail -c ",
            "bash -O extglob -c ",
        ] {
            let deep = format!("{}ls", shell.repeat(MAX_LAYERS + 1));
            assert!(too_many_layers(&words(&deep)), "{shell}");
        }
        let rc = format!("{}ls", "bash --rcfile rc -c ".repeat(MAX_LAYERS + 1));
        assert!(too_many_layers(&words(&rc)));
        // At the cap, still inside it; and a dangling option takes no word that is not there.
        let at_the_cap = format!("{}ls", "bash -o pipefail -c ".repeat(MAX_LAYERS));
        assert!(!too_many_layers(&words(&at_the_cap)));
        assert!(!too_many_layers(&words("bash -c -o")));
        assert!(!too_many_layers(&words("eval --")));
    }
}

/// `env -S` unpacks a word into more words in front of the program (#9251): the layers it
/// packs are counted, and no reading of them runs past the segment's end.
#[cfg(test)]
mod split_string_tests {
    use super::*;
    use proptest::prelude::*;

    fn owned(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| (*w).to_owned()).collect()
    }

    #[test]
    fn a_shell_packed_into_env_s_is_one_layer_and_the_reading_stops_at_the_segment_s_end() {
        assert!(!too_many_layers(&owned(&["env", "-S", "sh -c"])));
        assert!(!too_many_layers(&owned(&["env", "-S", "bash -lc", "ls"])));
    }

    #[test]
    fn layers_packed_into_env_s_count_toward_the_cap() {
        let packed = "eval ".repeat(MAX_LAYERS);
        assert!(too_many_layers(&owned(&["env", "-S", &packed, "ls"])));
        let under = "eval ".repeat(MAX_LAYERS - 2);
        assert!(!too_many_layers(&owned(&["env", "-S", &under, "ls"])));
    }

    /// The words a segment with `env -S` in it may hold: wrappers, shells with `-c`, packed
    /// strings that hold more of them, and plain words.
    fn word() -> impl Strategy<Value = String> {
        prop::sample::select(vec![
            "env",
            "-S",
            "-iS",
            "-S-i",
            "sh -c",
            "bash -lc",
            "sh",
            "-c",
            "-lc",
            "eval",
            "eval eval",
            "nice",
            "env -S",
            "env -S sh\\_-c",
            "-S sh -c",
            "zsh -c x",
            "x",
            "ls",
            "-i",
            "--",
            "a=b",
            "nice -n 1",
            "timeout 5",
            "'sh -c'",
            "",
        ])
        .prop_map(str::to_owned)
    }

    proptest! {
        #[test]
        fn no_segment_with_env_s_makes_the_layer_count_panic(
            words in prop::collection::vec(word(), 0..12)
        ) {
            let _ = too_many_layers(&words);
            let _ = refusal(&words.join(" "));
        }
    }
}
