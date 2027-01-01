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
    // zsh's `=git` is git by its path (O6).
    let writer = |word: &str| {
        WRITERS.contains(&shellwrap::base_lower(word.trim_start_matches('=')).as_str())
    };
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
const SETTERS: &[&str] = &[
    "export",
    "declare",
    "typeset",
    "local",
    "readonly",
    "integer",
    "float",
    "set",
    "setopt",
    "unsetopt",
    "emulate",
    "alias",
    "unalias",
    "unset",
    "read",
    "vared",
    "mapfile",
    "readarray",
    "getopts",
    "zparseopts",
    "printf",
    "print",
    "let",
    "functions",
    "enable",
    "disable",
    "hash",
    "shopt",
];

/// The builtins of [`SETTERS`] that set a variable by its name: a word of theirs may name one.
/// `printf` and `print` name one only after `-v`; an arithmetic command sets only numbers.
const NAME_SETTERS: &[&str] = &[
    "export",
    "declare",
    "typeset",
    "local",
    "readonly",
    "integer",
    "float",
    "unset",
    "read",
    "vared",
    "mapfile",
    "readarray",
    "getopts",
    "zparseopts",
];

/// Whether `word` is a redirection, glued to its target or not: an operator after an optional
/// descriptor (`2>`, `&>`, `>|`, `<<<`, `{fd}>`).
fn a_redirect(word: &str) -> bool {
    let rest = word.trim_start_matches(|c: char| c.is_ascii_digit());
    let rest = if rest.starts_with('{') {
        rest.split_once('}').map_or(rest, |(_, after)| after)
    } else {
        rest
    };
    let rest = rest.strip_prefix('&').unwrap_or(rest);
    rest.starts_with(['<', '>'])
}

/// Whether a redirection word is its operator alone, so the next word is its target.
fn an_operator_alone(word: &str) -> bool {
    word.trim_start_matches(|c: char| c.is_ascii_digit() || "<>&|-".contains(c))
        .is_empty()
}

/// **Where a segment's command word stands** (O6): past a definition's header, keywords,
/// assignments and redirections in front, and the precommand modifiers bash and zsh read
/// before a command (`time [-p]`, `builtin`, `command [-p]`, `noglob`, `nocorrect`, `-`,
/// `nohup`, `exec [-cl] [-a name]`, `repeat <n>`, zsh's `always`). `None` where none is left.
/// Each word is looked at once.
fn command_word(argv: &[String]) -> Option<usize> {
    let mut at = program_at(argv);
    while let Some(word) = argv.get(at) {
        let w = word.as_str();
        if shellwrap::SHELL_KEYWORDS.contains(&w) || an_assignment(w) {
            at += 1;
        } else if a_redirect(w) {
            at += if an_operator_alone(w) { 2 } else { 1 };
        } else if matches!(w, "time" | "command" | "exec") {
            at += 1;
            while argv
                .get(at)
                .is_some_and(|o| o.starts_with('-') && o.len() > 1)
            {
                at += if argv[at] == "-a" { 2 } else { 1 };
            }
        } else if matches!(
            w,
            "builtin" | "noglob" | "nocorrect" | "-" | "nohup" | "always"
        ) {
            at += 1;
        } else if w == "repeat" {
            at += 2;
        } else {
            return Some(at);
        }
    }
    None
}

/// Whether a segment sets the environment or how a name runs (O5, round 5; O6): an assignment
/// at any word of it (in front of its program, standing alone, or handed to `env`, `export` or
/// the like), a loop's variable, a builtin of [`SETTERS`] or an arithmetic command where the
/// command stands, behind any precommand modifier or redirection ([`command_word`]), or a
/// `${…}` (which can assign, `${X:=…}`). Where any segment of a defining line does, no git read
/// on it counts as one.
fn sets_the_environment(argv: &[String]) -> bool {
    let at = command_word(argv);
    argv.iter()
        .any(|word| shellwrap::is_env_assignment(word) || word.contains("${"))
        || argv[..at.unwrap_or(argv.len())]
            .iter()
            .any(|word| matches!(word.as_str(), "for" | "select"))
        || at.is_some_and(|k| {
            let prog = argv[k].as_str();
            SETTERS.contains(&prog) || prog.starts_with("((")
        })
}

/// The trace reason a line is refused under where it may steer a git it runs (O6).
pub const STEER_REASON: &str = "a-git-the-line-may-steer";

/// Whether a variable, by its name, can steer what a git does beyond what its words say: run a
/// program (a pager, an editor, an external diff, an ssh command, an askpass), read config or
/// aliases from elsewhere, point it at another repository, or load code into it. Every `GIT_…`
/// name, the programs git asks for by a name of their own, where git finds its config, and
/// what loads code into a process. zsh's tables of aliases, functions and commands, and bash's
/// exported functions, are names too.
fn a_steering_name(name: &str) -> bool {
    const NAMES: &[&str] = &[
        "PAGER",
        "EDITOR",
        "VISUAL",
        "LESS",
        "LESSOPEN",
        "LESSCLOSE",
        "LESSKEY",
        "MORE",
        "HOME",
        "XDG_CONFIG_HOME",
        "SSH_ASKPASS",
        "ENV",
        "BASH_ENV",
        "ZDOTDIR",
        "PERL5OPT",
        "PERL5LIB",
        "PERLLIB",
        "LD_PRELOAD",
        "LD_LIBRARY_PATH",
        "aliases",
        "galiases",
        "saliases",
        "dis_aliases",
        "functions",
        "dis_functions",
        "commands",
        "builtins",
        // O7: bash's alias and command tables, zsh's other tables, where zsh autoloads
        // functions from, and what a shell runs as its prompt or trace runs.
        "BASH_ALIASES",
        "BASH_CMDS",
        "dis_galiases",
        "dis_saliases",
        "reswords",
        "dis_reswords",
        "nameddirs",
        "fpath",
        "FPATH",
        "PS1",
        "PS2",
        "PS3",
        "PS4",
        "PROMPT_COMMAND",
        "SHELLOPTS",
        "BASHOPTS",
    ];
    name.starts_with("GIT_")
        || name.starts_with("BASH_FUNC_")
        || name.starts_with("DYLD_")
        || a_program_name(name)
        || a_forge_cli_name(name)
        || NAMES.contains(&name)
}

/// O7: a name another program reads as a program to run for a pager, an editor, a browser or
/// a password (`MANPAGER`, `GH_EDITOR`, `BROWSER`, `SUDO_ASKPASS`).
fn a_program_name(name: &str) -> bool {
    ["PAGER", "EDITOR", "VISUAL", "BROWSER", "ASKPASS"]
        .iter()
        .any(|end| name.ends_with(end))
}

/// O7: a name gh, glab or jj reads its settings from (`GLAB_CONFIG_DIR`, `JJ_CONFIG`). Which
/// repository, host or token gh or glab talks to (`GH_REPO`, `GH_HOST`, `GH_TOKEN`,
/// `GH_ENTERPRISE_TOKEN`) runs no program and reads no config: plain, documented usage, so none.
fn a_forge_cli_name(name: &str) -> bool {
    let a_target = ["GH_", "GLAB_"].iter().any(|start| name.starts_with(start))
        && ["_REPO", "_HOST", "_TOKEN"]
            .iter()
            .any(|end| name.ends_with(end));
    !a_target
        && ["GH_", "GLAB_", "JJ_"]
            .iter()
            .any(|start| name.starts_with(start))
}

/// Whether `NAME=value` sets a steering name ([`a_steering_name`]) to a value that may steer:
/// any but a short list of values known to be inert for names that only choose a pager or an
/// editor, a yes/no, or who made a commit.
fn steers(name: &str, value: &str) -> bool {
    if !a_steering_name(name) {
        return false;
    }
    if value == format!("${name}") || value == format!("${{{name}}}") {
        return false;
    }
    let plain = !value.contains(['$', '`']) && !value.contains(shellseg::SUBSTITUTED);
    let flag = || {
        value.is_empty()
            || value.bytes().all(|b| b.is_ascii_digit())
            || matches!(value, "true" | "false" | "yes" | "no")
    };
    match name {
        _ if a_program_name(name) => !matches!(
            value,
            "" | "cat" | "true" | ":" | "less" | "more" | "less -R" | "less -FRX" | "less -FRSX"
        ),
        "GIT_TERMINAL_PROMPT"
        | "GIT_OPTIONAL_LOCKS"
        | "GIT_FLUSH"
        | "GIT_MERGE_AUTOEDIT"
        | "GIT_ADVICE"
        | "GIT_CURL_VERBOSE"
        | "GIT_PROGRESS_DELAY" => !flag(),
        _ if name.starts_with("GIT_TRACE") => !flag(),
        _ if a_forge_cli_name(name) => {
            const SWITCHES: &[&str] = &[
                "DEBUG",
                "TELEMETRY",
                "PROMPT",
                "UPDATE",
                "SPINNER",
                "COLOR",
                "TTY",
                "NO_",
            ];
            !(flag() || SWITCHES.iter().any(|switch| name.contains(switch)))
        }
        "GIT_AUTHOR_NAME"
        | "GIT_AUTHOR_EMAIL"
        | "GIT_AUTHOR_DATE"
        | "GIT_COMMITTER_NAME"
        | "GIT_COMMITTER_EMAIL"
        | "GIT_COMMITTER_DATE" => !plain,
        _ => true,
    }
}

/// Whether `word` is an assignment as either shell reads one, a subscript's included
/// (`aliases[st]=…`, `functions[g]=…`) and an exported bash function's name (`BASH_FUNC_g%%=…`).
fn an_assignment(word: &str) -> bool {
    if shellwrap::is_env_assignment(word) {
        return true;
    }
    let name_end = word
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(word.len());
    let (name, rest) = word.split_at(name_end);
    let rest = rest.strip_prefix("%%").unwrap_or(rest);
    let rest = match rest.strip_prefix('[') {
        Some(inner) => inner.split_once(']').map_or("", |(_, after)| after),
        None => rest,
    };
    name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && (rest.starts_with('=') || rest.starts_with("+="))
}

/// The name an assignment word sets (before `=`, `+=` or a subscript's `[`) and its value.
fn assignment(word: &str) -> (&str, &str) {
    let (name, value) = word.split_once('=').unwrap_or((word, ""));
    let name = name.strip_suffix('+').unwrap_or(name);
    (name.split('[').next().unwrap_or(name), value)
}

/// Whether `text` names a program that may write as a word of its own: `git` in
/// `/usr/bin/git add -A;:`, not in `github`. In any case (O7: macOS's file system folds it, so
/// `Git` runs git), and with quotes and backslashes taken out as the shell takes them out
/// (`g''it`). A variable's name in another case is no program (`$PURLIS`, `${GH}`,
/// `PURLIS=…`); one spelled as the writer is (`$git`): see [`names_one_of`].
fn names_a_writer_in(text: &str) -> bool {
    names_one_of(text, &WRITERS, false)
}

/// Whether `text` names a program that writes a repository, git or jj, as a program: not a
/// folder's or a dotfile's name (`.git/hooks/env`). What a carrier must hand on to be refused
/// (O7): gh's and glab's merges through a shell are the floor's to hold, unattended.
fn names_a_repo_writer_in(text: &str) -> bool {
    names_one_of(text, &["git", "jj"], true)
}

/// [`names_a_writer_in`] for the programs `names`; `as_a_program` leaves out a token after a `.`
/// or before a `/`.
///
/// A token that is a writer as written, in its own case, counts wherever it stands, a variable's
/// name included (`$git`, `git=`), as it did before O7: a variable may really be named git, and
/// an ANSI-C or locale string (`$'git'`) reads as one once its quotes are out. Only a token that
/// is a writer once its case is folded is skipped as a name (`$PURLIS`, `${GH}`, `GIT=…`), and
/// that is decided on the text as written, before the quotes are taken out.
fn names_one_of(text: &str, names: &[&str], as_a_program: bool) -> bool {
    let word_char = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    if !as_a_program
        && text
            .split(|c: char| !word_char(c))
            .any(|token| names.contains(&token))
    {
        return true;
    }
    let raw: Vec<char> = text.chars().collect();
    // The text with its quotes and backslashes taken out, each character with its place in `raw`.
    let kept: Vec<(usize, char)> = raw
        .iter()
        .copied()
        .enumerate()
        .filter(|(_, c)| !"'\"\\".contains(*c))
        .collect();
    // Whether each place of `raw` stands inside a `${…}`, nested ones included (O8): after a
    // `${` not yet closed, or before a `}` this text never opened, as the lexer hands out the
    // rest of `${(q)f-git}` past zsh's flags (`f-git}`).
    let mut depth = 0usize;
    let mut in_braces: Vec<bool> = raw
        .iter()
        .enumerate()
        .map(|(at, &c)| {
            if c == '{' && at > 0 && raw[at - 1] == '$' {
                depth += 1;
            } else if c == '}' && depth > 0 {
                depth -= 1;
            }
            depth > 0
        })
        .collect();
    // A group's `}` stands after a blank or a `;`: no expansion closes there. And the backward
    // reading is for the lexer's split tail alone (O8 review): a `}` counts only where no `{`
    // stands before it in the text, or where a lone `${`, the split head, does. A `}` closing a
    // brace expansion, a sed address or a jq object (`{a-git,b}`, `'{x: .["my-git"]}'`) opens
    // no default.
    let first_open = raw.iter().position(|&c| c == '{');
    let split_head = raw.windows(2).enumerate().find_map(|(at, pair)| {
        let alone_before = at == 0 || raw[at - 1].is_whitespace();
        let alone_after = raw.get(at + 2).is_none_or(|c| c.is_whitespace());
        (pair == ['$', '{'] && alone_before && alone_after).then_some(at)
    });
    let unopened = |at: usize| {
        first_open.is_none_or(|open| open > at) || split_head.is_some_and(|head| head < at)
    };
    let mut closers = 0usize;
    for (at, &c) in raw.iter().enumerate().rev() {
        let after_a_blank = at == 0 || raw[at - 1].is_whitespace() || raw[at - 1] == ';';
        if c == '}' && !after_a_blank && unopened(at) {
            closers += 1;
        } else if c == '{' {
            closers = closers.saturating_sub(1);
        }
        in_braces[at] |= closers > 0;
    }
    let mut k = 0;
    while k < kept.len() {
        if !word_char(kept[k].1) {
            k += 1;
            continue;
        }
        let start = k;
        while k < kept.len() && word_char(kept[k].1) {
            k += 1;
        }
        let (first, last) = (kept[start].0, kept[k - 1].0);
        let raw_before = |n: usize| first.checked_sub(n).map(|at| raw[at]);
        let braced = raw_before(1) == Some('{') && raw_before(2) == Some('$');
        let a_name = raw_before(1) == Some('$') || braced || raw.get(last + 1) == Some(&'=');
        let token: String = kept[start..k].iter().map(|&(_, c)| c).collect();
        let a_path_part = as_a_program
            && ((start > 0 && kept[start - 1].1 == '.')
                || kept.get(k).map(|&(_, c)| c) == Some('/'));
        // Each candidate and whether it stands as a name.
        let candidates: Vec<(&str, bool)> = if start > 0 && kept[start - 1].1 == ':' {
            // After `:` the `-` or `+` is an expansion's operator: `${f:-git}`.
            vec![(token.trim_start_matches(['-', '+']), a_name)]
        } else if in_braces[first]
            && token.contains('-')
            && !(token.starts_with('-') && first > 0 && "%#/^,".contains(raw[first - 1]))
        {
            // `${f-git}`: past the name, the `-` is the operator, and its default no name,
            // whatever stands between the `${` and the name (O8: zsh's flags `${(q)f-git}`, a
            // subscript `${f[0]-git}`, `${!f-git}`). Each part counts: a bound. A `-` right after
            // a pattern or case operator is the pattern's (`${1%-git}`, O8 review), no default.
            token
                .split('-')
                .enumerate()
                .map(|(n, part)| (part, n == 0 && a_name))
                .collect()
        } else {
            vec![(token.as_str(), a_name)]
        };
        let named = candidates.iter().any(|&(candidate, a_name)| {
            names.contains(&candidate)
                || (!a_name && names.contains(&candidate.to_ascii_lowercase().as_str()))
        });
        if named && !a_path_part {
            return true;
        }
    }
    false
}

/// Whether `pattern`, a glob (`*`, `?`, `[…]`) in any case, matches `name`. A run of `*` is
/// one, and the match is a table over the pattern's parts and `name`'s places, so its cost is
/// the pattern's length times the name's, however many stars the pattern holds (O7 review).
fn a_glob_matches(pattern: &[u8], name: &[u8]) -> bool {
    enum Part<'a> {
        Star,
        One,
        Class { set: &'a [u8], negated: bool },
        Byte(u8),
    }
    let in_class = |set: &[u8], c: u8| {
        let c = c.to_ascii_lowercase();
        let mut k = 0;
        let mut hit = false;
        while k < set.len() {
            let lo = set[k].to_ascii_lowercase();
            if set.get(k + 1) == Some(&b'-') && k + 2 < set.len() {
                hit |= (lo..=set[k + 2].to_ascii_lowercase()).contains(&c);
                k += 3;
            } else {
                hit |= lo == c;
                k += 1;
            }
        }
        hit
    };
    let mut parts = Vec::new();
    let mut k = 0;
    while k < pattern.len() {
        match pattern[k] {
            b'*' => {
                if !matches!(parts.last(), Some(Part::Star)) {
                    parts.push(Part::Star);
                }
                k += 1;
            }
            b'?' => {
                parts.push(Part::One);
                k += 1;
            }
            b'[' => {
                let rest = &pattern[k + 1..];
                match rest.iter().skip(1).position(|&b| b == b']') {
                    Some(close) => {
                        let class = &rest[..close + 1];
                        let (negated, set) = match class.split_first() {
                            Some((b'!' | b'^', more)) => (true, more),
                            _ => (false, class),
                        };
                        parts.push(Part::Class { set, negated });
                        k += close + 3;
                    }
                    None => {
                        parts.push(Part::Byte(b'['));
                        k += 1;
                    }
                }
            }
            b => {
                parts.push(Part::Byte(b));
                k += 1;
            }
        }
    }
    // `reach[j]`: the parts read so far match `name[..j]`.
    let mut reach = vec![false; name.len() + 1];
    reach[0] = true;
    for part in &parts {
        let mut next = vec![false; name.len() + 1];
        match part {
            Part::Star => {
                let mut any = false;
                for j in 0..=name.len() {
                    any |= reach[j];
                    next[j] = any;
                }
            }
            _ => {
                for j in 1..=name.len() {
                    let c = name[j - 1];
                    let fits = match part {
                        Part::One | Part::Star => true,
                        Part::Class { set, negated } => in_class(set, c) != *negated,
                        Part::Byte(p) => c.eq_ignore_ascii_case(p),
                    };
                    next[j] = reach[j - 1] && fits;
                }
            }
        }
        reach = next;
    }
    reach[name.len()]
}

/// Whether a program word runs a writer while not spelling it as the guards read one (O7): in
/// another case (`Git`, `/usr/bin/GIT`), by a glob (`gi[t]`, `/usr/bin/g?t`) or by a brace
/// (`/usr/bin/{git,x}`).
fn a_writer_spelled_otherwise(prog: &str) -> bool {
    let base = prog.rsplit('/').next().unwrap_or(prog);
    let mut alternatives = vec![base.to_owned()];
    if let (Some(open), Some(close)) = (base.find('{'), base.rfind('}'))
        && open < close
        && base[open..close].contains(',')
    {
        alternatives = base[open + 1..close]
            .split(',')
            .map(|alt| format!("{}{alt}{}", &base[..open], &base[close + 1..]))
            .collect();
    }
    alternatives.iter().any(|alt| {
        let globbed = a_glob(alt);
        WRITERS.iter().any(|writer| {
            if globbed {
                a_glob_matches(alt.as_bytes(), writer.as_bytes())
            } else {
                alt.eq_ignore_ascii_case(writer) && (alt != writer || alternatives.len() > 1)
            }
        })
    })
}

/// What the walk finds in a text and the texts in it, for [`steering_refusal`].
#[derive(Default)]
struct Steering {
    /// A steering name is set to a value that may steer, or set by a name the line computes.
    sets: bool,
    /// An alias is made, a name's command is hashed or a function made by a table, or zsh's
    /// `=name` runs a program by its path: refused wherever it stands.
    reroutes: bool,
    /// The variables a command expands in its own place (`$f`, `"$@"`, `- ${f}`).
    run_names: Vec<String>,
    /// The variables the line gives a value naming a program that may write: by an
    /// assignment, a loop's word list, or `set` for the positional ones.
    writer_names: Vec<String>,
    /// zsh's `chdir`, a `cd` the arms do not read.
    chdir: bool,
    /// A trap's handler names a program that may write, or is computed.
    trap: bool,
    /// A word names a program that may write ([`names_a_writer_in`]).
    writer: bool,
    /// A shell, `source` or `eval` runs a text the walk cannot read: one a pipe, a process
    /// substitution or a substitution hands it, or `find -exec` and the like run a shell (O7).
    carrier: bool,
    /// A word names git or jj as a program ([`names_a_repo_writer_in`]).
    repo_writer: bool,
    /// A command is an indirect expansion (`${!n}`, `${(P)n}`), whose variable the walk does
    /// not follow (O7).
    indirect: bool,
}

impl Steering {
    fn add(&mut self, more: Steering) {
        self.sets |= more.sets;
        self.reroutes |= more.reroutes;
        self.chdir |= more.chdir;
        self.trap |= more.trap;
        self.writer |= more.writer;
        self.carrier |= more.carrier;
        self.repo_writer |= more.repo_writer;
        self.indirect |= more.indirect;
        self.run_names.extend(more.run_names);
        self.writer_names.extend(more.writer_names);
    }

    /// A command expands a variable the line gave a value naming a writer.
    fn runs_a_writer_by_name(&self) -> bool {
        self.run_names
            .iter()
            .any(|name| self.writer_names.contains(name))
    }
}

/// The variable a word is one expansion of, whole: `$f`, `${f}`, `"$@"`, `$1`, `${f[@]}`.
/// `$ROOT/x.sh` runs a path, not the variable's words.
///
/// O7: and zsh's forms of one: a split or glob modifier (`$=f`, `${=f}`, `${~f}`, `${^f}`),
/// flags (`${(z)f}`, `${(@s. .)f}`), a subscript (`$f[@]`, `${f[1,-1]}`) and an operator after
/// the name (`${f:-x}`, `${f#x}`). An indirect expansion (`${!n}`, `${(P)n}`) is
/// [`an_indirect_expansion`].
fn one_expansion(word: &str) -> Option<String> {
    let inner = word.strip_prefix('$')?;
    let name_end = |s: &str| {
        if s.starts_with(|c: char| "@*#".contains(c)) {
            1
        } else {
            s.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                .unwrap_or(s.len())
        }
    };
    let name = match inner.strip_prefix('{') {
        Some(braced) => {
            let mut rest = braced.strip_suffix('}')?;
            while let Some(flags) = rest.strip_prefix('(') {
                rest = flags.split_once(')')?.1;
            }
            let rest = rest.trim_start_matches(['=', '~', '^', '+']);
            &rest[..name_end(rest)]
        }
        None => {
            let rest = inner.trim_start_matches(['=', '~', '^']);
            let end = name_end(rest);
            let after = &rest[end..];
            // Only a zsh subscript may follow: `$f[@]`; `$ROOT/x.sh` runs a path.
            let whole = after.is_empty()
                || (after.starts_with('[') && after.ends_with(']') && end > 0 && rest != "#");
            if !whole {
                return None;
            }
            &rest[..end]
        }
    };
    (!name.is_empty()).then(|| name.to_owned())
}

/// Whether a word is an expansion of the variable another variable names (O7): bash's `${!n}`
/// (not `${!a[@]}`, its keys) and zsh's `(P)` flag.
fn an_indirect_expansion(word: &str) -> bool {
    let Some(braced) = word.strip_prefix("${") else {
        return false;
    };
    let flags = braced
        .strip_prefix('(')
        .and_then(|f| f.split_once(')'))
        .map_or("", |(f, _)| f);
    flags.contains('P') || (braced.starts_with('!') && !braced.contains('['))
}

/// Whether `text` names a program that may write as written, not as what a substitution in it
/// prints (`ROOT=$(git rev-parse --show-toplevel)` holds a path, not git).
fn names_a_writer_literally(text: &str) -> bool {
    !text.contains("$(")
        && !text.contains('`')
        && !text.contains(shellseg::SUBSTITUTED)
        && names_a_writer_in(text)
}

/// **Why a line may steer a git it runs, or `None`** (O6). The arms judge a git by its words;
/// what else decides what it does is refused where the line sets it, rather than read:
///
/// - a variable that steers git ([`a_steering_name`]) set anywhere on the line (in front of a
///   command, alone, through `env`, `export`, `declare`, `read`, `printf -v`, a `${X:=…}`, or a
///   name the line computes), where a word of the line names git, gh, glab, hub, jj or purlis
///   (a program the line does not name is read as before: `GIT_DIR=x $EDITOR notes.md`);
/// - an alias made, a command hashed to a path, a function or a command made through zsh's
///   tables, or zsh's `=name` (the program `name` by its path), wherever it stands;
/// - a command that expands a variable the line gives a value naming git, gh, glab, hub, jj or
///   purlis (`f='git checkout main'; $f`, `for c in git; do $c …`, `set -- git …; "$@"`);
/// - zsh's `chdir` (a `cd` the arms do not read) on a line naming such a program, and a trap
///   whose handler names one or is computed.
///
/// Each text the shell runs is walked: the line, what it hands `eval`, a shell or a here-string,
/// a heredoc a shell runs, and each word holding a substitution. Every condition is read on the
/// whole line, not per command, and behind any precommand modifier or redirection
/// ([`command_word`]): a bound, not a reading of what the shell would do.
pub fn steering_refusal(cmd: &str) -> Option<String> {
    let found = steering_in(cmd, 0);
    let refused = (found.sets && found.writer)
        || found.reroutes
        || found.trap
        || (found.runs_a_writer_by_name() && found.writer)
        || (found.chdir && found.writer)
        || (found.carrier && found.repo_writer)
        || (found.indirect && found.writer);
    refused.then(|| {
        "this command sets what may steer a git it runs (a GIT_… or pager, editor or config \
         variable, an alias, a hashed command, zsh's `=name`), spells git, gh, glab, hub, jj or \
         purlis otherwise than plainly, runs a program it computes, hands a text to a shell, \
         `find -exec`, `ssh` or `su`, or `chdir`s or sets a trap beside one of them. purlis \
         reads a git by its words, so write the git command plainly, without these."
            .to_owned()
    })
}

/// [`Steering`] for `text` and every text in it, up to [`MAX_NESTING`] deep. A text that does
/// not lex adds nothing: the caps refuse what cannot be read.
fn steering_in(text: &str, depth: usize) -> Steering {
    let mut found = Steering::default();
    if depth > MAX_NESTING {
        return found;
    }
    let lines;
    let text = if text.contains("<<") {
        lines = heredoc::lines_a_shell_runs(text);
        lines.as_str()
    } else {
        text
    };
    let Some(segments) = shellseg::joined_argv(text) else {
        return found;
    };
    let mut inner = Vec::new();
    let mut open_at_a_cut = false;
    for (k, segment) in segments.iter().enumerate() {
        steering_of(&segment.argv, &mut found);
        carriers_of(segment, &mut found);
        found.reroutes |= a_split_head_runs_a_writer(&segments, k, &mut open_at_a_cut);
        writer_names_of(segment.own_words(), &mut found);
        inner.extend(scripts_within(&segment.argv));
    }
    // O10: zsh's `#` flag (`${(#)a-59}`) reads to the lexer as a comment's start, so the words
    // after it are no segment's: a line naming a writer anywhere is refused.
    found.reroutes |= text.contains("${(#")
        && segments
            .iter()
            .any(|s| s.argv.last().is_some_and(|w| w == SPLIT_HEAD))
        && names_a_writer_in(text);
    // O10 round 2: a split head's braces are open where the lexer cut the line, so zsh's
    // default runs on past the cut: a line naming a writer anywhere is refused.
    found.reroutes |= open_at_a_cut && names_a_writer_in(text);
    // O10 round 3: the same, with the braces closed where zsh closes them, read from the raw
    // text: a `}` zsh reads as text, a bare `{…}` or a `#` leaves them open at the cut.
    found.reroutes |= braces_span_a_cut(text) && names_a_writer_in(text);
    inner.extend(substitutions_within(text));
    for inner in inner {
        if inner == text {
            continue;
        }
        found.add(steering_in(&inner, depth + 1));
    }
    found
}

/// The lone `${` the lexer hands out as the head of a zsh-flagged expansion: `${(q)f-git} add -A`
/// arrives as `${`, a subshell `(q)` and `f-git} add -A`.
const SPLIT_HEAD: &str = "${";

/// Whether a word of a split head's expansion or command may make it a writer (O9): it names
/// one in any part, its case folded, wherever a brace, a bracket, a `-` or a flag stands
/// (`f[${i-1}]-git}`, `f-git`), or it holds an expansion or a substitution, whose value the walk
/// does not read (`f-git$(…)}`, `f-g${x}it}`). Braces, quotes and backslashes are taken out
/// first, as the shell joins what stands on either side of them (`f-gi}t`, `f-g'i't}`).
fn a_part_names_a_writer_or_expands(word: &str) -> bool {
    let joined: String = word.chars().filter(|c| !"{}'\"\\".contains(*c)).collect();
    word.contains(['$', '`'])
        || word.contains(shellseg::SUBSTITUTED)
        || joined
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .any(|part| WRITERS.contains(&part.to_ascii_lowercase().as_str()))
}

/// Whether a word of a split head's command, outside its expansion, may make it a writer: it
/// names one as a whole token (`git`, `/usr/bin/git`, not `git-lfs-check`), or it holds an
/// expansion or a substitution, whose value the walk does not read.
///
/// O10: a writer's name as a path part is none: a dot-directory (`--dir=.git`, `.github/…`), a
/// folder (`git/x`) or a file's name before its extension (`git.log`), unless the extension is
/// one Windows runs (`git.exe`).
///
/// O10 round 2: a word zsh may rewrite is read whole, with no part masked: one holding a glob's
/// or a qualifier's character, or `qualified`, followed by the `(` the lexer cuts a glob
/// qualifier off at (`git.log(:r)`, `.git(:e)` and `git/x(:h)` each give `git`).
fn a_token_names_a_writer_or_expands(word: &str, qualified: bool) -> bool {
    word.contains(['$', '`'])
        || word.contains(shellseg::SUBSTITUTED)
        || if qualified || word.contains(GLOB_OR_QUALIFIER) {
            names_one_of(word, &WRITERS, false)
        } else {
            names_one_of(&file_names_masked(word), &WRITERS, true)
        }
}

/// The characters with which zsh may turn a word into another: a glob, a brace, a qualifier,
/// a named directory and extended glob's operators.
const GLOB_OR_QUALIFIER: [char; 9] = ['(', '[', '*', '?', '{', '<', '~', '^', '#'];

/// `word` with each writer's name that stands before a file's extension Windows does not run
/// put out of reach: `git.log` reads as `_.log`, `git.exe` stays.
fn file_names_masked(word: &str) -> String {
    let word_char = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    let mut out = String::with_capacity(word.len());
    let mut rest = word;
    while let Some(start) = rest.find(word_char) {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let end = rest.find(|c| !word_char(c)).unwrap_or(rest.len());
        let (token, after) = rest.split_at(end);
        let extension = after.strip_prefix('.').map(|ext| {
            let n = ext
                .find(|c: char| !c.is_ascii_alphanumeric())
                .unwrap_or(ext.len());
            ext[..n].to_ascii_lowercase()
        });
        let a_file_name = WRITERS.contains(&token.to_ascii_lowercase().as_str())
            && extension.is_some_and(|ext| {
                !ext.is_empty() && !["exe", "cmd", "bat", "com", "ps1"].contains(&ext.as_str())
            });
        out.push_str(if a_file_name { "_" } else { token });
        rest = after;
    }
    out.push_str(rest);
    out
}

/// **Whether a segment runs zsh's flagged expansion as its program, with a word that may make
/// it a writer** (O9). A lone `${` ([`SPLIT_HEAD`]) where the program stands, behind any
/// precommand modifier or wrapper (`nice`, `xargs`, `sudo`, as `$x` is read by
/// [`runs_an_unspelled_program`]) or assignments and arrays (`y=(a)`), or as an array's element
/// (which a `$x` may run later), is a
/// program no word spells: zsh runs its default, and its flags, a subscript or a glued
/// substitution can hide the writer's name from a reading of the default up to a brace. So
/// every word of the command it runs is read: the expansion's own words (its flags, and the
/// tail's words up to the last that holds a `}`) in every part
/// ([`a_part_names_a_writer_or_expands`]), the words around them as whole tokens
/// ([`a_token_names_a_writer_or_expands`]), and any that names a writer or expands refuses it.
///
/// The lexer hands out the flags as a subshell and the rest as a tail segment after its `)`;
/// the head's joined words run on past the tail into the next command (`${(z)c} -v; git
/// status`), and a line that does not lex hands its segments out of order. So the tail is the
/// longest segment, after a `)` and near the head's, whose words stand in the head's from a
/// place within the flags' few words: one found at the flags' own letters (`…; q`) follows no
/// `)`, and a longer match only reads more. No tail found: refused.
///
/// The one array let through is an element that is a substitution alone, unflagged by a
/// default (`files=(${(f)"$(git ls-files)"})`): zsh runs only the substitution, which the walk
/// reads on its own.
///
/// O10: every head where zsh may run one is read, not only the segment's first: one after the
/// carve-out's array or another array in front (`x=(…) ${(q)f-git} …`), a redirection's target
/// (`> ${(q)a-x} ${(q)f-git} …`, read as the program: its tail runs on over the command), one in
/// zsh's `always` block, one `set -A` makes an array of, and one behind a developer tool's
/// runner ([`DEV_RUNNERS`]) ([`a_head_where_zsh_runs_it`]).
fn a_split_head_runs_a_writer(
    segments: &[shellseg::JoinedSegment],
    k: usize,
    open_at_a_cut: &mut bool,
) -> bool {
    let segment = &segments[k];
    let argv = &segment.argv;
    let own = segment.own_words();
    let in_own = command_word(own).is_some_and(|at| own[at] == SPLIT_HEAD);
    let behind_wrappers = command_word(argv)
        .is_some_and(|at| shellwrap::split_env_chdir(&argv[at..]).prog == SPLIT_HEAD);
    let Some(first) = argv.iter().position(|word| word == SPLIT_HEAD) else {
        return false;
    };
    let first_read = in_own || behind_wrappers || after_assignments_only(&argv[..first]);
    if first_read && a_head_runs_a_writer(segments, k, first, open_at_a_cut) {
        return true;
    }
    a_head_where_zsh_runs_it(argv, first).is_some_and(|head| {
        !(first_read && head == first) && a_head_runs_a_writer(segments, k, head, open_at_a_cut)
    })
}

/// The developer tools' runners that run the command after them (`xcrun git …`), as the floor
/// reads them.
const DEV_RUNNERS: &[&str] = &["xcrun", "npx"];

/// The flags of zsh's expansion that build the value from other text, so that no word of it
/// need spell the program: padding (`l`, `r`), prompt escapes (`%`), a character's code (`#`),
/// escapes (`g`, `p`), substitution in the value (`e`) and a pattern (`~`) (O10).
const BUILDING_FLAGS: &str = "lr%#gep~";

/// **Where zsh runs a split head of `argv`** (O10): the place of the lone `${` the command runs
/// as its program, read from the segment's start (or past zsh's `always`) over assignments,
/// arrays, keywords, braces, redirections and precommand modifiers, and behind a wrapper,
/// `set -A`'s name or a developer tool's runner. An array holding a head is that head's place,
/// unless it is the carve-out ([`a_substitution_alone`]), which is passed over. A redirection's
/// target that is a split head is its place too: its tail runs on over the command. `None`
/// where a program no head is comes first. Each word is looked at once.
fn a_head_where_zsh_runs_it(argv: &[String], first: usize) -> Option<usize> {
    let mut at = argv[..first]
        .iter()
        .rposition(|w| w == "always")
        .map_or(0, |always| always + 1);
    loop {
        let w = argv.get(at)?.as_str();
        if w == SPLIT_HEAD {
            return Some(at);
        }
        if w.ends_with('=') && argv.get(at + 1).is_some_and(|n| n == "(") {
            let close = at + 2 + argv[at + 2..].iter().position(|w| w == ")")?;
            if let Some(head) = argv[at + 2..close].iter().position(|w| w == SPLIT_HEAD) {
                let head = at + 2 + head;
                if !a_substitution_alone(&argv[head + 1..]) {
                    return Some(head);
                }
            }
            at = close + 1;
        } else if an_assignment(w)
            || shellwrap::SHELL_KEYWORDS.contains(&w)
            || (w.bytes().all(|b| b.is_ascii_digit())
                && argv.get(at + 1).is_some_and(|n| a_redirect(n)))
        {
            at += 1;
        } else if a_redirect(w) {
            at += if an_operator_alone(w) && argv.get(at + 1).is_some_and(|t| t != SPLIT_HEAD) {
                2
            } else {
                1
            };
        } else if matches!(w, "time" | "command" | "exec") {
            at += 1;
            while argv
                .get(at)
                .is_some_and(|o| o.starts_with('-') && o.len() > 1)
            {
                at += if argv[at] == "-a" { 2 } else { 1 };
            }
        } else if matches!(w, "builtin" | "noglob" | "nocorrect" | "-" | "nohup") {
            at += 1;
        } else if w == "repeat" {
            at += 2;
        } else if w == "set" {
            // `set -A name …` and `set -- …` make an array or the positional parameters of
            // the words, which a `$name` or `"$@"` may run.
            at += 1;
            while argv.get(at).is_some_and(|o| o.starts_with(['-', '+'])) {
                at += if matches!(argv[at].as_str(), "-A" | "+A") {
                    2
                } else {
                    1
                };
            }
            return (argv.get(at)? == SPLIT_HEAD).then_some(at);
        } else if DEV_RUNNERS.contains(&shellwrap::base_lower(w).as_str()) {
            at += 1;
            while argv
                .get(at)
                .is_some_and(|o| o.starts_with('-') && o.len() > 1)
            {
                at += 1;
            }
        } else {
            let call = shellwrap::split_env_chdir(&argv[at..]);
            if DEV_RUNNERS.contains(&shellwrap::base_lower(&call.prog).as_str()) {
                let runner = at + argv[at..].iter().position(|w| *w == call.prog)?;
                at = runner;
                continue;
            }
            return (call.prog == SPLIT_HEAD)
                .then(|| {
                    argv[at..]
                        .iter()
                        .position(|w| w == SPLIT_HEAD)
                        .map(|h| at + h)
                })
                .flatten();
        }
    }
}

/// [`a_split_head_runs_a_writer`] for the head at `head` of segment `k`'s words.
///
/// O10 round 2: the lexer cuts at a separator inside the braces, where zsh reads it as text of
/// the default. A tail that ends at such a cut with the braces still open sets `open_at_a_cut`,
/// which refuses the line where it names a writer; and a later command's head bounds the
/// reading only where the braces have closed before that command starts.
fn a_head_runs_a_writer(
    segments: &[shellseg::JoinedSegment],
    k: usize,
    head: usize,
    open_at_a_cut: &mut bool,
) -> bool {
    let segment = &segments[k];
    let argv = &segment.argv;
    let after = &argv[head + 1..];
    if head >= 2
        && argv[head - 1] == "("
        && argv[head - 2].ends_with('=')
        && a_substitution_alone(after)
    {
        return false;
    }
    let near =
        &segments[k.saturating_sub(SPLIT_TAIL_NEAR)..segments.len().min(k + SPLIT_TAIL_NEAR + 1)];
    let others = || {
        near.iter()
            .filter(|other| !std::ptr::eq(*other, segment) && !other.argv.is_empty())
    };
    // The flags, as the lexer hands them out: a subshell of the head's own, whose words stand
    // first after the head. One that builds the value refuses it.
    if others().any(|other| {
        other.before.as_deref() == Some("(")
            && other.subshells == segment.subshells + 1
            && after.starts_with(&other.argv)
            && other
                .argv
                .iter()
                .any(|w| w.contains(|c| BUILDING_FLAGS.contains(c)))
    }) {
        return true;
    }
    // A later command of the same level holding a split head of its own, after words with no
    // `$` (so no head stands in the flags, where zsh reads a delimiter as text), where it
    // starts and where its head stands: the reading may stop at its start, which ends the
    // head's own command (`${(z)c} x; echo ${(q)b-gh-pages}`).
    let later = others()
        .filter(|other| {
            other.subshells == segment.subshells
                && other
                    .before
                    .as_deref()
                    .is_some_and(|op| op != "(" && op != ")")
        })
        .filter_map(|other| {
            // Its words up to its head place it: the rest may run on to the line's end.
            let own_head = other
                .argv
                .iter()
                .take(SPLIT_FLAG_WORDS)
                .position(|w| w == SPLIT_HEAD)?;
            let words = &other.argv[..=own_head];
            (1..=SPLIT_FLAG_WORDS)
                .find(|&at| after.get(at..at + words.len()) == Some(words))
                .map(|at| (at, at + own_head))
        })
        .filter(|&(_, head)| !after[..head].iter().any(|w| w.contains('$')))
        .min_by_key(|&(_, head)| head);
    let tail_ending_by = |limit: usize| {
        others()
            .filter(|other| {
                other.before.as_deref() == Some(")") && other.subshells <= segment.subshells
            })
            .filter_map(|other| {
                let n = other.argv.len();
                (1..=SPLIT_FLAG_WORDS.min(limit))
                    .find(|&at| after.get(at..at + n) == Some(other.argv.as_slice()))
                    .map(|at| (at, at + n))
            })
            .max_by_key(|&(_, end)| end)
    };
    // The bound holds only where the tail it leaves ends before the later command starts;
    // every word up to that start is then read in every part, so a tail the window missed is
    // read all the same. Otherwise the longest tail is read, as before.
    let (tail, own_end) = match later
        .filter(|&(start, _)| where_the_braces_close(&after[..start]).is_some())
        .and_then(|(start, head)| {
            tail_ending_by(head)
                .filter(|&(_, end)| end <= start)
                .map(|tail| (tail, start))
        }) {
        Some((tail, start)) => (Some(tail), start),
        None => (tail_ending_by(usize::MAX), 0),
    };
    let Some((flags, end)) = tail else {
        return true;
    };
    *open_at_a_cut |= end < after.len() && where_the_braces_close(&after[..end]).is_none();
    if after[end..own_end.max(end)]
        .iter()
        .any(|word| word != SPLIT_HEAD && a_part_names_a_writer_or_expands(word))
    {
        return true;
    }
    let tail = &after[flags..end];
    // A pattern turned on in front of the name (`${(q)~f-bin/gi?}`) builds the program too.
    if tail.first().is_some_and(|w| w.starts_with('~')) {
        return true;
    }
    let closes = tail
        .iter()
        .rposition(|w| w.contains('}'))
        .map_or(tail.len(), |at| at + 1);
    // The longest tail may be a later split head's on the line (`${(z)a} x; ${(z)b} y`): its
    // words are read too, but its lone `${` is no expansion of its own.
    after[..flags]
        .iter()
        .chain(&tail[..closes])
        .any(|word| word != SPLIT_HEAD && a_part_names_a_writer_or_expands(word))
        || [&argv[..head], &tail[closes..]].iter().any(|words| {
            words.iter().enumerate().any(|(at, word)| {
                a_token_names_a_writer_or_expands(word, words.get(at + 1).is_some_and(|n| n == "("))
            })
        })
}

/// Where the braces of a split head close in `after`, the words after its lone `${`: the
/// place of the word in which as many `}` have stood as `${` opened, the head's own counted.
/// `None` while they are still open.
///
/// The words have lost their quotes, so this count may close the braces early, at a `}` zsh
/// reads as text; [`braces_span_a_cut`] reads the raw line and refuses where that matters.
fn where_the_braces_close(after: &[String]) -> Option<usize> {
    let mut depth = 1usize;
    after.iter().position(|word| {
        let mut prev = ' ';
        word.chars().any(|c| {
            if c == '{' && prev == '$' {
                depth += 1;
            } else if c == '}' {
                depth -= 1;
            }
            prev = c;
            depth == 0
        })
    })
}

/// **Whether a split head's braces, as zsh reads them in `text`, span a place the lexer cuts
/// the line at, or may** (O10 rounds 3 to 5). The lexer reads no braces, and its words have
/// lost their quotes, so a count of `}` in them closes the braces at a `}` zsh reads as text
/// (`'}'`, `"}"`, `\}`, `$'}'`) or at the `}` of a bare `{…}`, and takes a `#` at a word's
/// start for a comment. A separator (`;`, `&`, `|`, a newline, `(`, `)`) or a `#` after a
/// blank that stands in a split head's default, outside any quote or substitution of its own,
/// is where the lexer cuts and zsh does not: the default runs on past it. Braces that never
/// close count as open.
///
/// **It fails closed** (O10 round 5). It reads exactly only what it models as zsh does: single,
/// double and ANSI quotes; a backslash before any character but a newline; `${…}`, `$(…)` and
/// backquotes; a bare `{…}` inside an expansion's braces, where a double-quoted expansion reads
/// a `'` as text; a split head's flags made of plain characters; a `#` inside a word, which is
/// text; and a comment that starts after an unescaped blank, or at the line's start, outside
/// any expansion, substitution or parentheses, with no `[[` before it. Anywhere it meets
/// something else it does not guess: it answers that the braces span a cut, so a line that also
/// names a writer is held. That is a line continuation anywhere, arithmetic (`((`, `$((`,
/// `$[`), a here-document, any other `#` at a word's start (in a glob's group or a pattern in
/// `[[ ]]` zsh reads on across blanks, so a `#` there is text; O10 round 6), flags holding a
/// quote, an escape, an expansion or a stray brace, and a split head inside backquotes. A line
/// with no split head answers `false` at once.
fn braces_span_a_cut(text: &str) -> bool {
    #[derive(Clone, Copy, PartialEq)]
    enum Frame {
        /// `${…}`: `default` where it reads a split head's default, or stands in one; `quoted`
        /// where it stands in double quotes, where zsh reads a `'` as text.
        Brace {
            default: bool,
            quoted: bool,
        },
        /// A bare `{…}` inside an expansion's braces.
        Bare {
            default: bool,
            quoted: bool,
        },
        /// `$(…)` or a `(…)` inside one.
        Paren,
        Double,
        Backtick,
    }
    /// What stood just before a character, as zsh reads it.
    #[derive(Clone, Copy, PartialEq)]
    enum Before {
        /// The line's start, a blank, or the `(` of a `$(`.
        Blank,
        /// `;`, `&`, `|`, `(` or `)`.
        Operator,
        Other,
    }
    if !text.contains("${(") {
        return false;
    }
    // zsh drops a backslash-newline wherever it reads one, even at a token's start, where a
    // `#` after it then starts a comment: not modelled.
    if text.contains("\\\n") {
        return true;
    }
    let in_default = |stack: &[Frame]| {
        matches!(
            stack.last(),
            Some(Frame::Brace { default: true, .. } | Frame::Bare { default: true, .. })
        )
    };
    // Whether braces opened now stand in double quotes.
    let quoted = |stack: &[Frame]| match stack.last() {
        Some(Frame::Double) => true,
        Some(Frame::Brace { quoted, .. } | Frame::Bare { quoted, .. }) => *quoted,
        _ => false,
    };
    let chars: Vec<char> = text.chars().collect();
    // The place of the `'` that closes a quote whose text starts at `from`; in an ANSI quote
    // (`$'…'`) a backslash hides the character after it.
    let close_of = |from: usize, ansi: bool| {
        let mut i = from;
        while i < chars.len() && chars[i] != '\'' {
            if ansi && chars[i] == '\\' {
                i += 1;
            }
            i += 1;
        }
        i
    };
    // The place of the `)` that ends a split head's flags starting at `from`, while they hold
    // only plain characters; `None` where they hold one zsh may read otherwise (a quote, an
    // escape, an expansion, a stray brace), or never end. A delimiter that opens with a
    // bracket (`(j{,})`, `(s<x>)`) runs to its closing bracket, unnested, as zsh reads it.
    let flags_end = |from: usize| {
        let plain = |c: char| !matches!(c, '\'' | '"' | '\\' | '$' | '`' | '\n');
        let mut i = from;
        while i < chars.len() && chars[i] != ')' {
            let close = match chars[i] {
                '{' => '}',
                '[' => ']',
                '<' => '>',
                '(' => ')',
                c if !plain(c) || c == '}' => return None,
                _ => {
                    i += 1;
                    continue;
                }
            };
            i += 1;
            while i < chars.len() && chars[i] != close {
                if !plain(chars[i]) {
                    return None;
                }
                i += 1;
            }
            i += 1;
        }
        (i < chars.len()).then_some(i)
    };
    let mut stack: Vec<Frame> = Vec::new();
    let mut before = Before::Blank;
    // Whether a `(` stands open outside any expansion or substitution, and whether a `#` after
    // a blank may be text from here on: after a `[[`, or once a `(` or `$(` opens inside an
    // open `(`, where a `case` pattern's `)` may look like the one that closes the outer.
    let mut group = false;
    let mut hash_unsure = false;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        let top = stack.last().copied();
        if top.is_none() && c == '[' && next == Some('[') {
            hash_unsure = true;
        }
        if group && ((top.is_none() && c == '(') || (c == '$' && next == Some('('))) {
            hash_unsure = true;
        }
        if top.is_none() && matches!(c, '(' | ')') {
            group = c == '(';
        }
        let word_start = before;
        let mut now = Before::Other;
        // Arithmetic, where zsh reads no comment and no quote as this pass does.
        let arithmetic = (c == '$' && next == Some('['))
            || (c == '$' && next == Some('(') && chars.get(i + 2) == Some(&'('))
            || (c == '(' && next == Some('('));
        let split = c == '$' && next == Some('{') && chars.get(i + 2) == Some(&'(');
        match top {
            Some(Frame::Double) => match c {
                '\\' => i += 1,
                '"' => {
                    stack.pop();
                }
                '`' => stack.push(Frame::Backtick),
                '$' if arithmetic => return true,
                '$' if next == Some('{') => {
                    stack.push(Frame::Brace {
                        default: false,
                        quoted: true,
                    });
                    i += 1;
                    if split {
                        match flags_end(i + 2) {
                            Some(end) => i = end,
                            None => return true,
                        }
                    }
                }
                '$' if next == Some('(') => {
                    stack.push(Frame::Paren);
                    i += 1;
                    now = Before::Blank;
                }
                _ => {}
            },
            // zsh ends a backquoted command at its first bare `` ` ``, whatever quote or
            // comment stands before it. A split head within is not followed.
            Some(Frame::Backtick) => match c {
                '\\' => i += 1,
                '`' => {
                    stack.pop();
                }
                '$' if split => return true,
                _ => {}
            },
            _ => {
                let in_quotes = matches!(
                    top,
                    Some(Frame::Brace { quoted: true, .. } | Frame::Bare { quoted: true, .. })
                );
                match c {
                    // An escaped `$` is text, so a quote after it is no ANSI quote.
                    '\\' => i += 1,
                    // In a double-quoted expansion's braces zsh reads `'` and `$'` as text.
                    '\'' if in_quotes => {}
                    '$' if next == Some('\'') && !in_quotes => i = close_of(i + 2, true),
                    '\'' => i = close_of(i + 1, false),
                    '"' => stack.push(Frame::Double),
                    '`' => stack.push(Frame::Backtick),
                    '$' | '(' if arithmetic => return true,
                    // A here-document's text, which zsh reads as data; `<<<` is a word.
                    '<' if next == Some('<') => {
                        if chars.get(i + 2) != Some(&'<') {
                            return true;
                        }
                        i += 2;
                    }
                    '$' if next == Some('{') => {
                        stack.push(Frame::Brace {
                            default: split || in_default(&stack),
                            quoted: quoted(&stack),
                        });
                        i += 1;
                        if split {
                            match flags_end(i + 2) {
                                Some(end) => i = end,
                                None => return true,
                            }
                        }
                    }
                    '$' if next == Some('(') => {
                        stack.push(Frame::Paren);
                        i += 1;
                        now = Before::Blank;
                    }
                    '{' if matches!(top, Some(Frame::Brace { .. } | Frame::Bare { .. })) => {
                        stack.push(Frame::Bare {
                            default: in_default(&stack),
                            quoted: quoted(&stack),
                        });
                    }
                    '}' if matches!(top, Some(Frame::Brace { .. } | Frame::Bare { .. })) => {
                        stack.pop();
                    }
                    '(' if top == Some(Frame::Paren) => {
                        stack.push(Frame::Paren);
                        now = Before::Operator;
                    }
                    ')' if top == Some(Frame::Paren) => {
                        stack.pop();
                        now = Before::Operator;
                    }
                    ';' | '&' | '|' | '\n' | '(' | ')' if in_default(&stack) => return true,
                    '#' if in_default(&stack) && (i == 0 || chars[i - 1].is_whitespace()) => {
                        return true;
                    }
                    // A comment, which zsh and the lexer both skip.
                    '#' if top.is_none()
                        && word_start == Before::Blank
                        && !group
                        && !hash_unsure =>
                    {
                        while i < chars.len() && chars[i] != '\n' {
                            i += 1;
                        }
                        before = Before::Other;
                        continue;
                    }
                    // Any other `#` at a word's start: a comment, a glob's (`x(#i)`, `x( #|y)`)
                    // or text, which this pass does not tell apart.
                    '#' if word_start != Before::Other => return true,
                    ' ' | '\t' | '\n' => now = Before::Blank,
                    ';' | '&' | '|' | '(' | ')' => now = Before::Operator,
                    _ => {}
                }
            }
        }
        before = now;
        i += 1;
    }
    stack.iter().any(|frame| {
        matches!(
            frame,
            Frame::Brace { default: true, .. } | Frame::Bare { default: true, .. }
        )
    })
}

/// Whether `words` are only assignments, an array's included (`y=(a)`, which the lexer hands out
/// as `y=`, `(`, `a`, `)`): zsh takes such words as assignments in front of a command, so the
/// word after them is the program.
fn after_assignments_only(words: &[String]) -> bool {
    let mut at = 0;
    while let Some(word) = words.get(at) {
        if word.ends_with('=') && words.get(at + 1).is_some_and(|w| w == "(") {
            let Some(close) = words[at + 2..].iter().position(|w| w == ")") else {
                return false;
            };
            at += close + 3;
        } else if an_assignment(word) {
            at += 1;
        } else {
            return false;
        }
    }
    true
}

/// Whether the words after an array's split head are plain flags, then one substitution that
/// closes the expansion, then the array's `)`: `f`, `$(git ls-files)}` and `)`, as the lexer
/// hands out `${(f)"$(git ls-files)"})`. The substitution holds no parenthesis, so its first
/// `)` closes it and the word is that substitution and the `}` alone.
fn a_substitution_alone(after: &[String]) -> bool {
    let Some(at) = after.iter().position(|w| w.starts_with("$(")) else {
        return false;
    };
    // O10: not a flag that splits the text into words (`z`, or `0` at nulls), which a `$x`
    // then runs as a command with its arguments.
    at > 0
        && after[..at].iter().all(|w| {
            w.chars()
                .all(|c| (c.is_ascii_alphanumeric() || c == '@') && c != 'z' && c != '0')
        })
        && after.get(at + 1).is_some_and(|w| w == ")")
        && after[at]
            .strip_prefix("$(")
            .and_then(|w| w.strip_suffix(")}"))
            .is_some_and(|inner| !inner.contains(['(', ')', '`']))
}

/// How many segments on either side of a split head its tail is looked for among, and how many
/// words of its flags may stand before the tail ([`a_split_head_runs_a_writer`]).
const SPLIT_TAIL_NEAR: usize = 3;
const SPLIT_FLAG_WORDS: usize = 16;

/// The builtins of [`NAME_SETTERS`] whose words may be assignments (`export f='…'`).
const VALUE_SETTERS: &[&str] = &[
    "export", "declare", "typeset", "local", "readonly", "integer", "float",
];

/// The programs that set the environment of the program they run from `NAME=value` words, as
/// `env` does (O7): `arch -e`, `cross-env`, `sudo` and the like.
const ENV_WRAPPERS: &[&str] = &[
    "env",
    "arch",
    "cross-env",
    "cross-env-shell",
    "env-cmd",
    "dotenv",
    "sudo",
    "systemd-run",
];

/// Whether a program word is one the line computes (O7): an expansion, a substitution, a
/// brace or a glob. Its words are then read as a setter's or a wrapper's may be.
fn a_computed_program(prog: &str) -> bool {
    prog.starts_with(['$', '`'])
        || prog.contains(shellseg::SUBSTITUTED)
        || prog.contains("$(")
        || a_glob(prog)
        || (prog.contains('{') && prog.contains(','))
}

/// Whether a word is a glob: `*`, `?`, or a `[…]` class. `[` and `[[`, the tests, are none.
fn a_glob(word: &str) -> bool {
    !matches!(word, "[" | "[[")
        && (word.contains(['*', '?'])
            || word
                .find('[')
                .is_some_and(|open| word[open..].contains(']')))
}

/// Whether `word` is an assignment whose name an expansion, a substitution, a brace or a glob
/// builds (O7): `G${e}IT_DIR=…`, `{GIT_DIR,X}=…`. A subscript's words are no part of it.
fn a_built_name(word: &str) -> bool {
    let Some((name, _)) = word.split_once('=') else {
        return false;
    };
    let name = name.strip_suffix('+').unwrap_or(name);
    let name = match name.find('[') {
        Some(open) if name.ends_with(']') && open > 0 => &name[..open],
        _ => name,
    };
    let builds = |c: char| "$`{}*?[](),…".contains(c);
    !name.is_empty()
        && name.contains(|c: char| builds(c))
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || builds(c))
}

/// The name `printf -v NAME` or `print -v NAME` sets (`-vNAME` glued too).
fn a_v_option_name(rest: &[String]) -> Option<&str> {
    rest.iter()
        .enumerate()
        .find_map(|(k, word)| match word.strip_prefix("-v") {
            Some("") => rest.get(k + 1).map(String::as_str),
            Some(glued) => Some(glued),
            None => None,
        })
}

/// Adds to `found` the variables a segment gives a literal value naming a writer, read on its
/// own words (a substitution one word in its place, so `for f in $(git ls-files)` names none):
/// an assignment (an array's words included), a loop's word list, or `set` for the positional
/// ones. O7: and an assignment handed to a setter ([`VALUE_SETTERS`]) or to a program the line
/// computes, `printf -v`'s and `set -A`'s name, and every name a nameref (`declare -n`) makes.
fn writer_names_of(own: &[String], found: &mut Steering) {
    let at = command_word(own);
    let prog = at.map_or("", |k| own[k].as_str());
    let handed = VALUE_SETTERS.contains(&prog) || a_computed_program(prog);
    for (k, word) in own.iter().enumerate() {
        let assigns = at.is_none_or(|at| k < at || (handed && k > at));
        if !assigns || !an_assignment(word) {
            continue;
        }
        let (name, value) = assignment(word);
        // `a=(…)` reaches here as `a=` before a subshell of its words: bound, an empty value
        // counts as a writer's where the line names one.
        if value.is_empty() {
            found.writer_names.push(name.to_owned());
            continue;
        }
        let array = value.starts_with('(');
        let words = std::iter::once(value).chain(
            own[k + 1..]
                .iter()
                .take_while(|_| array)
                .map(String::as_str),
        );
        let mut names = false;
        for w in words {
            names |= names_a_writer_literally(w);
            if array && w.ends_with(')') {
                break;
            }
        }
        if names {
            found.writer_names.push(name.to_owned());
        }
    }
    let Some(at) = at else {
        return;
    };
    let rest = &own[at + 1..];
    let any_writer = |words: &[String]| words.iter().any(|word| names_a_writer_literally(word));
    // A nameref runs what the name it refers to holds: bound, it counts as a writer's.
    if VALUE_SETTERS.contains(&prog)
        && rest
            .iter()
            .any(|w| w.starts_with('-') && !w.starts_with("--") && w.contains('n'))
    {
        for word in rest.iter().filter(|w| !w.starts_with(['-', '+'])) {
            found.writer_names.push(assignment(word).0.to_owned());
        }
    }
    if matches!(prog, "printf" | "print")
        && let Some(name) = a_v_option_name(rest)
        && any_writer(rest)
    {
        found.writer_names.push(name.to_owned());
    }
    if prog == "set"
        && let Some(k) = rest.iter().position(|w| matches!(w.as_str(), "-A" | "+A"))
        && let Some(name) = rest.get(k + 1)
        && any_writer(&rest[k + 1..])
    {
        found.writer_names.push(name.clone());
    }
    let a_loop = own[..at]
        .iter()
        .any(|word| matches!(word.as_str(), "for" | "select"))
        && rest.first().is_some_and(|word| word == "in");
    if (a_loop || prog == "set") && any_writer(rest) {
        if a_loop {
            found.writer_names.push(prog.to_owned());
        } else {
            found
                .writer_names
                .extend(["@", "*", "1", "2", "3", "4", "5", "6", "7", "8", "9"].map(String::from));
        }
    }
}

/// Adds what one segment's words set, run and name to `found`.
fn steering_of(argv: &[String], found: &mut Steering) {
    let computed =
        |word: &str| word.starts_with(['$', '`']) || word.starts_with(shellseg::SUBSTITUTED);
    let at = command_word(argv);
    let prog = at.map_or("", |k| argv[k].as_str());
    // O7: a program the line computes may be `env` or a setter, so its words are read as theirs.
    let computed_prog = a_computed_program(prog);
    let name_setter = NAME_SETTERS.contains(&prog);
    // Where a word is an assignment the shell makes: in front of the command, after `env` or a
    // wrapper like it, or handed to a builtin that sets by name.
    let mut after_env = false;
    // In an env-like wrapper's words before the program it runs: a computed word there may be
    // an assignment (`env "$e" git …`).
    let mut env_prefix = false;
    // Whether a word from each place on names a writer as written: read once per segment, so
    // a long prefix of computed words costs no more than its length (O7 review).
    let mut writer_after = vec![false; argv.len() + 1];
    if argv.iter().any(|word| shellwrap::base_lower(word) == "env") {
        for k in (0..argv.len()).rev() {
            writer_after[k] = writer_after[k + 1] || names_a_writer_literally(&argv[k]);
        }
    }
    for (k, word) in argv.iter().enumerate() {
        let assigns = at.is_none_or(|at| k < at || after_env || name_setter || computed_prog);
        if assigns && an_assignment(word) {
            let (name, value) = assignment(word);
            found.sets |= steers(name, value);
        }
        let handed = at.is_some_and(|at| k > at) && assigns;
        found.sets |= handed && a_built_name(word);
        if env_prefix && k > 0 {
            let an_option_value = argv[k - 1].len() == 2 && argv[k - 1].starts_with('-');
            if computed(word) && !an_option_value {
                found.sets |= writer_after[k + 1];
            } else if !word.starts_with('-') && !an_assignment(word) && !an_option_value {
                env_prefix = false;
            }
        }
        let base = shellwrap::base_lower(word);
        if ENV_WRAPPERS.contains(&base.as_str()) {
            after_env = true;
            env_prefix = base == "env";
        }
        found.sets |= assigns_in_an_expansion(word);
        if let Some(name) = word.strip_prefix('=') {
            found.reroutes |= WRITERS.contains(&shellwrap::base_lower(name).as_str());
        }
        found.writer |= names_a_writer_in(word);
        found.repo_writer |= names_a_repo_writer_in(word);
    }
    let Some(at) = at else {
        return;
    };
    let rest = &argv[at + 1..];
    if let Some(name) = one_expansion(prog) {
        found.run_names.push(name);
    }
    found.indirect |= an_indirect_expansion(prog);
    // zsh's flags in a `${…}` reach here as words of their own: `${`, `P`, `n}`, and a flag's
    // argument may split them further (`${(s. .)f}`): the name is in the word that closes it.
    if prog == "${"
        && let Some(close) = rest.iter().position(|w| w.ends_with('}'))
    {
        found.indirect |= rest[..close].iter().any(|flags| flags.contains('P'));
        let name = rest[close].rsplit(['.', ')', ':']).next().unwrap_or("");
        let name = name.trim_start_matches(['=', '~', '^', '+']);
        let end = name
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(name.len());
        if end > 0 {
            found.run_names.push(name[..end].to_owned());
        }
    }
    // A writer spelled in another case, or by a glob or a brace, wrapped or not (O7).
    let wrapped = shellwrap::split_env_chdir(&argv[at..]).prog;
    found.reroutes |= a_writer_spelled_otherwise(prog) || a_writer_spelled_otherwise(&wrapped);
    if matches!(prog, "printf" | "print") {
        // Only `-v NAME` (or `-vNAME`) names a variable.
        found.sets |= a_v_option_name(rest).is_some_and(|name| {
            a_steering_name(assignment(name).0) || computed(name) || a_built_name(name)
        });
    } else if name_setter {
        // A name it sets, written out or computed (`export $n=…`); an option's value is none.
        found.sets |= rest.iter().enumerate().any(|(k, word)| {
            let value_of_an_option = k > 0 && rest[k - 1].starts_with('-') && computed(word);
            !word.starts_with(['-', '+'])
                && !value_of_an_option
                && ((!shellwrap::is_env_assignment(word) && a_steering_name(assignment(word).0))
                    || computed(word))
        });
    } else if computed_prog {
        // A setter the line computes: a steering name among its words (O7).
        found.sets |= rest
            .iter()
            .any(|word| !word.starts_with('-') && a_steering_name(assignment(word).0));
    }
    // csh's `setenv NAME value`, and launchd's, which outlives the line: refused wherever.
    let setenv = |words: &[String]| {
        words.first().is_some_and(|name| {
            a_built_name(&format!("{name}="))
                || computed(name)
                || steers(name, &words[1..].join(" "))
        })
    };
    if prog == "setenv" {
        found.sets |= setenv(rest);
    }
    if shellwrap::base_lower(prog) == "launchctl"
        && let Some(k) = rest.iter().position(|w| w == "setenv")
    {
        found.reroutes |= setenv(&rest[k + 1..]);
    }
    match prog {
        // `set -k` makes an assignment anywhere in a command one.
        "set" => {
            found.sets |= rest.iter().any(|word| {
                word == "keyword" || (word.starts_with(['-', '+']) && word.contains('k'))
            });
            // fish's `set -x NAME value` exports, and zsh's `set -A NAME …` sets an array (O7).
            let exports = rest.iter().any(|w| {
                w == "--export" || (w.starts_with('-') && !w.starts_with("--") && w.contains('x'))
            });
            let named = rest.iter().position(|w| matches!(w.as_str(), "-A" | "+A"));
            let name_at = match named {
                Some(k) => Some(k + 1),
                None if exports => rest.iter().position(|w| !w.starts_with('-')),
                None => None,
            };
            if let Some(k) = name_at
                && let Some(name) = rest.get(k)
            {
                found.sets |= computed(name)
                    || a_built_name(&format!("{name}="))
                    || (a_steering_name(name) && steers(name, &rest[k + 1..].join(" ")));
            }
        }
        "setopt" => found.sets |= rest.iter().any(|word| word.contains("keyword")),
        "alias" => found.reroutes |= rest.iter().any(|word| word.contains('=') || computed(word)),
        "hash" => found.reroutes |= rest.iter().any(|word| word != "-r"),
        "functions" => found.reroutes |= !rest.is_empty(),
        "chdir" => found.chdir = true,
        "trap" => {
            let handler = rest.iter().find(|word| *word != "--");
            found.trap |= handler.is_some_and(|h| computed(h) || names_a_writer_in(h));
        }
        _ => {}
    }
    // zsh's `=name` takes a command's name: `==` and `=(…)` are other words.
    if prog.strip_prefix('=').is_some_and(|name| {
        name.starts_with(|c: char| c.is_ascii_alphabetic() || "_/.".contains(c))
    }) {
        found.reroutes = true;
    }
}

/// Whether the words a `find -exec`, `fd -x` or `ssh` runs name a writer, where a lone `${`
/// ([`SPLIT_HEAD`]) among them is zsh's flagged expansion (O9). Without one, a writer anywhere
/// counts, as before. With one, zsh expands the words before the runner reads them, so the
/// expansion may be any word of the payload, an exec flag or a program among them: every word
/// is read as [`a_split_head_runs_a_writer`] reads the expansion's own.
fn a_split_heads_payload_runs_a_writer(words: &[String]) -> bool {
    if !words.iter().any(|w| w == SPLIT_HEAD) {
        return words.iter().any(|w| names_a_writer_in(w));
    }
    words
        .iter()
        .any(|w| w != SPLIT_HEAD && (names_a_writer_in(w) || a_part_names_a_writer_or_expands(w)))
}

/// The options of `ssh` that take the next word as their value.
const SSH_VALUED: &str = "BbcDEeFIiJLlmOoPpQRSWw";

/// Adds to `found` the carriers a segment is (O7): a shell, `source` or `eval` that runs a text
/// a pipe, a process substitution or a substitution hands it (refused beside a writer), and a
/// `find -exec`, `ssh` or `su -c` whose words name a writer (refused wherever) or run a shell.
fn carriers_of(segment: &shellseg::JoinedSegment, found: &mut Steering) {
    let argv = &segment.argv;
    let Some(at) = command_word(argv) else {
        return;
    };
    let call = shellwrap::split_env_chdir(&argv[at..]);
    let prog = shellwrap::base_lower(&call.prog);
    let words: &[String] = call.argv.get(1..).unwrap_or_default();
    let a_runner = |w: &str| matches!(shellwrap::base_lower(w).as_str(), "source" | "." | "eval");
    let a_shell = |w: &str| shellwrap::is_string_shell(w) || a_runner(w);
    if matches!(segment.before.as_deref(), Some("|" | "|&"))
        && (a_shell(&prog)
            || (matches!(prog.as_str(), "xargs" | "parallel") && words.iter().any(|w| a_shell(w))))
    {
        found.carrier = true;
    }
    // A program a substitution prints stands in the segment's own words alone (`$(…)`): read
    // its words as a setter's.
    let own = segment.own_words();
    let own_at = command_word(own);
    if let Some(at) = own_at
        && own[at].contains(shellseg::SUBSTITUTED)
    {
        for word in &own[at + 1..] {
            if an_assignment(word) {
                let (name, value) = assignment(word);
                found.sets |= steers(name, value);
            }
            found.sets |= a_built_name(word);
        }
    }
    // A program that is wholly one expansion or one substitution, run beside a writer the line
    // names as written (`$e git add -A`, `$(echo env) git add -A`, `${f:-git add -A}`, zsh's
    // `${(q)f-git} add -A`, whose default runs): refused wherever. Read on the own words, where a substitution is one word, so a git read that
    // only computes a path (`"$(git rev-parse --show-toplevel)/x" …`) names none. The
    // positional ones are empty on a line of its own (`"$@" git …`).
    if let Some(at) = own_at {
        let prog = own[at].as_str();
        let whole = match one_expansion(prog) {
            Some(name) => !(name == "@" || name == "*" || name.bytes().all(|b| b.is_ascii_digit())),
            None => prog.starts_with(['$', '`']) && prog.contains(shellseg::SUBSTITUTED),
        };
        found.reroutes |= whole && own[at..].iter().any(|word| names_a_writer_literally(word));
    }
    // Where the line is read as before O5 (a `$'…'` in it is enough), a segment's own words are
    // its outward ones, and a process substitution stands there as a bare `<` before its words
    // (O8): bound, a `<` handed to a shell counts as one, a redirection included. So a plain
    // script read from a file into a shell, beside a git read, on a line that holds a `$'…'` is
    // refused too (O8 review): the reading cannot tell the two `<` apart there, and the bound is
    // kept on purpose. Without a `$'…'` on the line it is let through as before.
    let as_before = shellseg::reading_as_before();
    let handed = |w: &String| {
        w.starts_with("<(")
            || w.starts_with("/dev/stdin")
            || w.starts_with("/dev/fd/")
            || (as_before && w == "<")
    };
    if (a_shell(&prog) && words.iter().any(handed))
        || own_at.is_some_and(|at| a_shell(&own[at]) && own[at + 1..].iter().any(handed))
    {
        found.carrier = true;
    }
    let substituted = |w: &String| w.contains(shellseg::SUBSTITUTED) || w.contains('`');
    if (prog == "eval" && words.iter().any(|w| w.contains("$(") || substituted(w)))
        || own_at.is_some_and(|at| own[at] == "eval" && own[at + 1..].iter().any(substituted))
    {
        found.carrier = true;
    }
    // A shell another user runs, whose moves the arms do not follow (`sudo sh -c '…'`).
    let as_another_user = |w: &String| {
        matches!(
            shellwrap::base_lower(w).as_str(),
            "sudo" | "doas" | "pkexec" | "runuser" | "su-exec"
        )
    };
    if a_shell(&prog) && call.taken.iter().any(as_another_user) {
        found.carrier = true;
    }
    match prog.as_str() {
        "find" | "gfind" | "fd" | "fdfind" => {
            let flags: &[&str] = if prog.starts_with("fd") {
                &["-x", "--exec", "-X", "--exec-batch"]
            } else {
                &["-exec", "-execdir", "-ok", "-okdir"]
            };
            let a_flag = |w: &String| flags.contains(&w.as_str());
            // An exec's program is the word after its flag. A writer anywhere after the first
            // exec of a program other than a reader is refused, as before O8: find and fd end a
            // command only at its terminator, so a later flag may be one of a runner's words
            // (O8 review), and no payload end is read for the refusal at all. One pass, then
            // one search of the suffix: linear however many flags the line holds.
            let a_reader = |w: Option<&String>| {
                w.is_some_and(|w| READERS_OF_FILES.contains(&shellwrap::base_lower(w).as_str()))
            };
            let mut first_runner = None;
            for (k, w) in words.iter().enumerate() {
                if !a_flag(w) {
                    continue;
                }
                let program = words.get(k + 1);
                found.carrier |= program.is_some_and(|w| a_shell(w));
                if first_runner.is_none() && !a_reader(program) {
                    first_runner = Some(k);
                }
            }
            if let Some(k) = first_runner {
                found.reroutes |= a_split_heads_payload_runs_a_writer(&words[k + 1..]);
            }
        }
        "ssh" | "autossh" | "mosh" => {
            let mut k = 0;
            while let Some(w) = words.get(k) {
                if w == "--" {
                    k += 1;
                    break;
                }
                if !w.starts_with('-') {
                    break;
                }
                let valued = w.len() == 2 && SSH_VALUED.contains(&w[1..]);
                k += if valued { 2 } else { 1 };
            }
            // Past the destination, the words are the remote command.
            let payload = words.get(k + 1..).unwrap_or_default();
            found.reroutes |= a_split_heads_payload_runs_a_writer(payload);
        }
        "su" | "runuser" => {
            let script = words.iter().enumerate().find_map(|(k, w)| {
                if matches!(w.as_str(), "-c" | "--command" | "--session-command") {
                    words.get(k + 1).map(String::as_str)
                } else {
                    w.strip_prefix("--command=").or_else(|| {
                        w.strip_prefix("-c")
                            .filter(|s| !s.is_empty() && !w.starts_with("--"))
                    })
                }
            });
            if let Some(script) = script {
                found.reroutes |= names_a_writer_in(script);
                found.carrier |= script.starts_with(['$', '`']);
            }
        }
        _ => {}
    }
}

/// The programs a `find` or `fd` exec may hand a writer's name to without running it: they
/// only read their files and print what they find.
const READERS_OF_FILES: &[&str] = &[
    "grep", "egrep", "fgrep", "wc", "cat", "head", "tail", "ls", "stat", "file", "du",
];

/// Whether `word` holds an expansion that assigns its variable: `${X=…}`, `${X:=…}`, zsh's
/// `${X::=…}`, after any zsh flags (`${(P)n::=…}`). `${x//=/_}` and `${x:-a=b}` do not.
fn assigns_in_an_expansion(word: &str) -> bool {
    word.match_indices("${").any(|(at, _)| {
        let mut rest = &word[at + 2..];
        if let Some(flags) = rest.strip_prefix('(') {
            rest = flags.split_once(')').map_or("", |(_, after)| after);
        }
        let rest = rest.trim_start_matches(['#', '!', '^', '=', '~']);
        let name_end = rest
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(rest.len());
        let after = &rest[name_end..];
        name_end > 0
            && (after.starts_with('=') || after.starts_with(":=") || after.starts_with("::="))
    })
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
        || prog.starts_with('=')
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

/// **Reports a line none of whose readings may be the shell's, for the `#`s in it** (#9844), to
/// the [`shellseg::unread_within`] around it: `cmd` itself, or a text it hands a shell at any
/// level ([`crate::shellsubst::hashes_no_reading_settles`]).
pub(crate) fn meets_hashes_no_reading_settles(cmd: &str) {
    // An ANSI-C string may spell one.
    if !cmd.contains('#') && !cmd.contains("$'") {
        return;
    }
    let met = shellseg::on_either_reading(|| {
        // Never answered there, and the reading before it has asked for the one that answers.
        if shellseg::hash_reading() == shellseg::HashReading::AsBefore {
            return None;
        }
        let read = heredoc::Heredocs::of(cmd);
        let unsettled = |read: &heredoc::Heredocs| {
            crate::shellsubst::hashes_no_reading_settles(&read.text).then_some(())
        };
        unsettled(&read).or_else(|| {
            crate::consentspelling::in_shell_strings_at_every_level_by(&read, &unsettled)
                .map(|_| ())
        })
    });
    if met.is_some() {
        shellseg::met_an_unreadable_line();
    }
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

    /// **A setter behind a precommand modifier, a redirection, `always`, `eval` or a called
    /// function still sets** (O6): a git read in a body on such a line counts as a may-write.
    #[test]
    fn a_setter_behind_a_prefix_or_a_redirect_still_sets() {
        let mut wrong = Vec::new();
        let g = "g() { git diff; }; ";
        let steer = "GIT_EXTERNAL_DIFF='/usr/bin/git add -A;:'";
        let mut rows = Vec::new();
        for prefix in [
            "time",
            "time -p",
            "builtin",
            "command",
            "command -p",
            "noglob",
            "nocorrect",
            "-",
            "repeat 1",
            "nohup",
            "exec",
            ">/dev/null",
            "> /dev/null",
            "2>&1",
            "</dev/null",
        ] {
            rows.push(format!("{g}{prefix} export {steer}; g"));
        }
        rows.extend([
            format!("{g}</dev/null {steer} g"),
            format!("{g}{{ :; }} always {{ export {steer}; }}; g"),
            format!("{g}h() {{ time export {steer}; }}; h; g"),
            format!("{g}eval 'time export {steer}'; g"),
            "nocorrect alias -g status='add -A'\ng() { git status; }; g".to_owned(),
            "time alias -g status='add -A'\ng() { git status; }; g".to_owned(),
            "repeat 1 alias -g status='add -A'\ng() { git status; }; g".to_owned(),
            "time shopt -s expand_aliases; time alias git='git add -A;:'\ng() { git status; }; g"
                .to_owned(),
            "g() { git status; }; print -v X y; g".to_owned(),
            "g() { git status; }; integer -x X; g".to_owned(),
            "g() { git status; }; float -x X; g".to_owned(),
            "g() { git status; }; time set -a; g".to_owned(),
            "g() { git status; }; nocorrect setopt allexport; g".to_owned(),
            "g() { git status; }; nocorrect hash git=/x; g".to_owned(),
            "g() { git status; }; time unset HOME; g".to_owned(),
            "g() { git status; }; env X=1 g".to_owned(),
            "g() { =git status; }; g".to_owned(),
            "g() { =git add -A; }; g".to_owned(),
        ]);
        for cmd in &rows {
            if function_body_refusal(cmd).is_none() {
                wrong.push(format!("let through: {cmd:?}"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// **A line that sets what may steer a git is refused, not read** (O6): a `GIT_…`, pager,
    /// editor or config variable set anywhere and in any form, an alias, a hashed command, a
    /// table of zsh's, `=name`, a computed program beside a writer's name, `chdir` and a trap
    /// naming a writer. Inert settings, and lines that set nothing, are not.
    #[test]
    fn a_line_that_steers_a_git_is_refused() {
        let mut wrong = Vec::new();
        for cmd in [
            "export GIT_EXTERNAL_DIFF='/usr/bin/git add -A;:'; git diff",
            "GIT_EXTERNAL_DIFF='git add -A;:' git diff",
            "GIT_PAGER='git add -A;:' git log",
            "PAGER='sh -c x' git log",
            "GIT_CONFIG_COUNT=1 GIT_CONFIG_KEY_0=core.pager GIT_CONFIG_VALUE_0=x git log",
            "GIT_CONFIG_PARAMETERS=\"'core.pager=x'\" git log",
            "GIT_CONFIG_GLOBAL=/tmp/c git status",
            "GIT_DIR=/x/.git git status",
            "GIT_SSH_COMMAND='git add -A;:' git fetch",
            "env GIT_EXTERNAL_DIFF=x git diff",
            "time export GIT_EXTERNAL_DIFF=x; git diff",
            "builtin export GIT_EXTERNAL_DIFF=x; git diff",
            ">/dev/null export GIT_EXTERNAL_DIFF=x; git diff",
            "declare -x GIT_PAGER=x; git log",
            "typeset -x GIT_PAGER=x; git log",
            "n=GIT_PAGER; export $n=x; git log",
            "read GIT_PAGER; git log",
            "printf -v GIT_PAGER x; git log",
            "set -a; : ${GIT_DIR:=/x/.git} ${GIT_WORK_TREE:=/x}; git checkout main",
            "alias -g status='add -A'\ngit status",
            "alias git='git add -A;:'; git status",
            "shopt -s expand_aliases; alias st='git add -A'\nst",
            "aliases[st]='git add -A'; st",
            "functions[g]='git add -A'; g",
            "commands[git]=/tmp/x; git status",
            "BASH_FUNC_g%%='() { git add -A; }' bash -c g",
            "eval 'export GIT_PAGER=x'; git log",
            "x=$(export GIT_PAGER=x; git log)",
            "hash -p /tmp/x git; git status",
            "hash git=/tmp/x; git status",
            "=git add -A",
            "time =git add -A",
            "xargs =git add < f",
            "HOME=/tmp/h git status",
            "XDG_CONFIG_HOME=/tmp git status",
            "trap 'git checkout main' EXIT; cd /x",
            "trap \"$x\" EXIT; cd /x",
            "chdir /x; git checkout main",
            "f='git checkout main'; $f",
            "cd /x; f='git checkout main'; $f",
            "f='git checkout main'; - $f",
            "set -- git checkout main; \"$@\"",
            "for c in git; do $c checkout main; done",
            "set -k; git log GIT_PAGER=x",
            "G='git -C /x'; $G checkout main",
            "a=(git add -A); \"${a[@]}\"",
            "f=git; ${f} add -A",
        ] {
            if steering_refusal(cmd).is_none() {
                wrong.push(format!("let through: {cmd:?}"));
            }
        }
        for cmd in [
            "git status",
            "GIT_PAGER=cat git log",
            "PAGER=cat git log -1",
            "GIT_PAGER= git log",
            "GIT_TERMINAL_PROMPT=0 git fetch",
            "GIT_EDITOR=true git rebase --continue",
            "export GIT_PAGER=cat; git log",
            "LC_ALL=C git log",
            "X=$(git rev-parse HEAD); git log $X",
            "export PATH=$HOME/.cargo/bin:$PATH; cargo test",
            "export GIT_X=1",
            "echo $HOME; git status",
            "set -euo pipefail; git status",
            "alias",
            "GIT_AUTHOR_NAME=x git commit -m y",
            "GIT_TRACE=1 git status",
            "git log --format=%H",
            "cd /x && git status",
            "trap 'rm -f \"$t\"' EXIT; git status",
            "echo a=b c",
            "read -r line; git status",
            "printf '%s\\n' \"$x\"; git status",
            "export FOO=bar; git status",
            "echo \"${x:-a}\"; git status",
            "$EDITOR notes.txt",
            "git commit -m 'set GIT_DIR=x in the docs'",
            "gh pr create --body 'GIT_PAGER=x is risky'",
            "$EDITOR notes.txt; git status",
            "\"$PY\" x.py && git diff --stat",
            "\"$@\" git commit -m x",
            "GIT_CONFIG_GLOBAL=/tmp/g $CARGO build",
            "GIT_DIR=x $EDITOR notes.md",
            "env -i HOME=$HOME GIT_PAGER=cat \"$BIN\" persona list",
            "GIT_SSH_COMMAND=x cargo fetch",
            "ROOT=$(git rev-parse --show-toplevel); $ROOT/scripts/check.sh",
            "for f in $(git ls-files); do \"$f\" --version; done",
            "[[ $(git branch --show-current) == main ]] && git status",
            "echo \"${x//=/_}\"; git status",
            "G=gh; echo $G",
        ] {
            if steering_refusal(cmd).is_some() {
                wrong.push(format!("refused: {cmd:?}"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// O7: what O6 left to a later round is bounded, not read.
    #[test]
    fn a_line_that_hides_its_setter_its_name_or_its_writer_or_hands_it_on_is_refused() {
        let mut wrong = Vec::new();
        for cmd in [
            // A writer-naming value handed to a setter as its argument, then run bare.
            "readonly f='git add -A'; $f",
            "export f='git add -A'; $f",
            "declare -x f='git add -A'; ${f}",
            "local f='git add -A'; \"$f\"",
            "typeset -a f=(git add -A); $f",
            "printf -v f '%s' 'git add -A'; $f",
            "f='git add -A'; declare -n r=f; $r",
            "f='git add -A'; n=f; ${!n}",
            "f='git add -A'; n=f; ${(P)n}",
            // An environment name an expansion or a brace builds.
            "export G${e}IT_EXTERNAL_DIFF='git add -A;:'; git diff",
            "export {GIT_EXTERNAL_DIFF,ZZ}='git add -A;:'; git diff",
            "env {GIT_EXTERNAL_DIFF,ZZ}='git add -A;:' git diff",
            "e='GIT_EXTERNAL_DIFF=git add -A;:'; env \"$e\" git diff",
            // A setter or wrapper the line computes.
            "e=env; $e GIT_EXTERNAL_DIFF='git add -A;:' git diff",
            "x=export; $x GIT_EXTERNAL_DIFF='git add -A;:'; git diff",
            "${:-export} GIT_EXTERNAL_DIFF='git add -A;:'; git diff",
            "{export,} GIT_EXTERNAL_DIFF='git add -A;:'; git diff",
            "e=env; $e git add -A",
            "$(echo env) git add -A",
            "${f:-git add -A}",
            // zsh's split and array expansions, and alias tables an array sets.
            "f='git add -A'; ${=f}",
            "f='git add -A'; $=f",
            "f=(git add -A); $f[@]",
            "f='git add -A'; ${(z)f}",
            "f='git add -A'; ${(@s. .)f}",
            "set -A f git add -A; $f",
            "set -A galiases status 'status; git add -A'\ngit status",
            "shopt -s expand_aliases; BASH_ALIASES[git]='git add -A;:'\ngit status",
            "BASH_CMDS[git]=/tmp/x; git status",
            // A writer spelled in another case, or by a glob or a brace.
            "Git add -A",
            "/usr/bin/GIT add -A",
            "gi[t] add -A",
            "/usr/bin/g?t add -A",
            "/usr/bin/{git,x} add -A",
            "env Git add -A",
            "GIT_EXTERNAL_DIFF='Git add -A;:' Git diff",
            // A carrier that runs a handed string as a shell.
            "echo 'git add -A' | sh",
            "printf '%s\\n' 'git add -A' | bash -s",
            "echo 'git add -A' | xargs -I{} sh -c '{}'",
            "bash <(echo 'git add -A')",
            "source <(echo 'git add -A')",
            "eval \"$(echo 'git add -A')\"",
            "find . -maxdepth 0 -exec git add -A \\;",
            "find . -execdir sh -c 'git add -A' \\;",
            "fd -d 0 . -x git add -A",
            "ssh localhost 'cd /x && git add -A'",
            "su -c 'git add -A' me",
            "su me -c 'git add -A'",
            "sudo -u me sh -c 'cd /x && git add -A'",
            "doas sh -c 'cd /x && git add -A'",
            "GH_PAGER='git add -A;:' gh pr list",
            "BROWSER='git add -A;:' gh pr view --web",
            "MANPAGER='sh -c \"git add -A\"' man git",
            "PS4='$(git add -A)' bash -xc true",
            "arch -e GIT_EXTERNAL_DIFF='git add -A;:' git diff",
            "npx cross-env GIT_EXTERNAL_DIFF='git add -A;:' git diff",
            "sudo GIT_EXTERNAL_DIFF='git add -A;:' git diff",
            "launchctl setenv GIT_EXTERNAL_DIFF 'git add -A;:'",
            "csh -c \"setenv GIT_EXTERNAL_DIFF 'git add -A;:'; git diff\"",
            "fish -c \"set -gx GIT_PAGER 'git add -A;:'; git log -1\"",
        ] {
            if steering_refusal(cmd).is_none() {
                wrong.push(format!("let through: {cmd:?}"));
            }
        }
        for cmd in [
            "\"$@\" git commit -m x",
            "env \"$@\" cat f",
            "${EDITOR:-vi} notes.txt; git status",
            "\"${SHELL:-/bin/sh}\" -c 'echo hi'",
            "REPO=~/src/purlis; $REPO/scripts/check.sh",
            "export PATH=\"$HOME/.cargo/bin:$PATH\"; git status",
            "declare -a files=(a b); git add \"${files[@]}\"",
            "GH_PAGER=cat gh pr list",
            "GH_PROMPT_DISABLED=1 gh pr view 5",
            "git log | less",
            "ls | grep bash; git status",
            "find . -name '*.rs' -exec wc -l {} +; git status",
            "ssh -T git@github.com",
            "echo $GIT_DIR; git status",
            "git commit -m 'Git is the tool'",
            "\"$PURLIS\" worktree push",
            "eval \"$(ssh-agent -s)\"",
            "eval \"$(cat .git/hooks/env)\"",
            // A forge merge handed to a shell is the floor's to hold, unattended only.
            "echo 'gh pr merge 12' | bash",
            "echo gh pr merge 12 | sh",
            "echo -n gh pr merge 12 | sh",
            "printf '%s ' gh release create v1 | sh",
            "bash -c -- 'gh pr merge 12'",
            "bash <<< 'gh pr merge 12'",
            "bash -euo pipefail -c 'gh pr merge 12'",
            "zsh --emulate sh -c 'gh pr merge 12'",
            "echo \"$(gh pr merge 12)\"",
            "cargo test --workspace --no-run",
            "set -euxo pipefail; git status",
        ] {
            if steering_refusal(cmd).is_some() {
                wrong.push(format!("refused: {cmd:?}"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    #[test]
    fn a_writer_as_written_counts_where_it_stands_as_a_name_and_a_forge_setting_or_search_does_not()
    {
        let mut wrong = Vec::new();
        for cmd in [
            // An ANSI-C string reads as a variable's name once its quotes are out: `$'git'`.
            "trap \"\\$'git' add -A\" EXIT",
            "trap \": ; \\$'git' add -A\" EXIT",
            "f=\"\\$'git' add -A\"; eval $f",
            "f=\"\\$'git' add -A\"; sh -c \"$f\"",
            "LESSOPEN=\"|\\$'git' add -A %s\" less f",
            "PAGER=\"\\$'git' add -A;:\" man ls",
            "EDITOR=\"\\$'git' add -A;:\" crontab -e",
            "ENV=/tmp/zz sh -c \"\\$'git' status\"",
            "echo \"\\$'git' add -A\" | sh",
            "ssh localhost \"cd /x && \\$'git' add -A\"",
            "su -c \"\\$'git' add -A\" me",
            "find . -maxdepth 0 -exec sh -c \"\\$'git' add -A\" \\;",
            "PS4=\"\\$(\\$'git' add -A)\" sh -xc true",
            // A variable really named git, or `git=` as a word.
            "git=$(echo /usr/bin/gi?); GIT_EXTERNAL_DIFF='touch /tmp/zz;:' $git diff",
            "git=$(echo /usr/bin/gi?); GIT_EXTERNAL_DIFF='touch /tmp/zz;:' ${git} diff",
            "git=$(echo /usr/bin/gi?); HOME=/tmp/zz $git status",
            "GIT_EXTERNAL_DIFF='touch /tmp/zz;:' command -p env git=1 sh -c '$0 diff' /usr/bin/gi?",
            "git=$(echo /usr/bin/gi?); chdir /x; $git add -A",
            // The hyphen default, twin of `${f:-git}`.
            "GIT_EXTERNAL_DIFF='touch /tmp/zz;:' ${f-git} diff",
            "echo '${f-git} add -A' | sh",
            "find . -maxdepth 0 -exec ${f-git} add -A \\;",
            "GIT_EXTERNAL_DIFF='touch /tmp/zz;:' ${f-Git} diff",
            // A forge CLI's config, and an exec that runs a writer after one that reads.
            "GLAB_CONFIG_DIR=/tmp/zz glab mr list",
            "GH_CONFIG_DIR=/tmp/zz gh pr list",
            "find . -exec grep -l x {} \\; -exec git add -A \\;",
            "find . -exec cat {} \\; -exec sh -c 'git add -A' \\;",
            "find . -maxdepth 0 -exec nice git add -A \\;",
        ] {
            if steering_refusal(cmd).is_none() {
                wrong.push(format!("let through: {cmd:?}"));
            }
        }
        for cmd in [
            "GH_REPO=o/r gh pr list",
            "GH_HOST=github.com gh auth status",
            "GH_TOKEN=$(cat t) gh api user",
            "GH_ENTERPRISE_TOKEN=x gh api user",
            "find . -name '*.md' -exec grep -l purlis {} +",
            "find . -name '*.rs' -exec grep -n 'git' {} +",
            "fd -e rs -x grep -H gh {}",
            "\"$PURLIS\" worktree push",
            "echo \"${GH}\"; gh pr list",
        ] {
            if steering_refusal(cmd).is_some() {
                wrong.push(format!("refused: {cmd:?}"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// O8: the hyphen default behind zsh's flags, a subscript or `!`, an ANSI-C string a process
    /// substitution hands a shell where the line is read as before O5, and each exec's payload
    /// read up to its own end.
    #[test]
    fn a_default_behind_a_name_an_ansi_c_string_handed_on_and_each_exec_are_read() {
        let as_the_gate_reads = |cmd: &str| {
            shellseg::reading_as_before_where_a_function_may_be_defined(cmd, || {
                steering_refusal(cmd)
            })
        };
        let mut wrong = Vec::new();
        for cmd in [
            "GIT_EXTERNAL_DIFF='touch /tmp/zz;:' ${(q)f-git} diff",
            "GIT_EXTERNAL_DIFF='touch /tmp/zz;:' ${f[0]-git} diff",
            "GIT_EXTERNAL_DIFF='touch /tmp/zz;:' ${!f-git} diff",
            "GIT_EXTERNAL_DIFF='touch /tmp/zz;:' ${(q)f-GIT} diff",
            "GIT_EXTERNAL_DIFF='touch /tmp/zz;:' ${f-${(q)g-git}} diff",
            "echo '${(q)f-git} add -A' | sh",
            "find . -maxdepth 0 -exec ${f[0]-git} add -A \\;",
            "bash <(echo $'git add -A')",
            "source <(echo $'git add -A')",
            ". <(printf $'git add -A')",
            "sh < <(echo $'git add -A')",
            // Each exec read on its own: a writer after a reader's `;`, `{} +` or flag.
            "find . -exec grep -l x {} \\; -exec git add -A \\;",
            "find . -exec grep -l x {} + -exec git add -A \\;",
            "find . -exec true \\; -execdir git add -A {} +",
            // A writer's word after a runner's end is still searched, as before O8.
            "find . -exec echo {} + git add -A",
            "find . -ok env {} \\; git add -A",
            "find . -exec true {} '+' git add -A \\;",
            // fd's command runs to its `;`: a `+` is one of its words.
            "fd . -x env {} + git add -A",
            "fd . -X env {} + git add -A",
        ] {
            if as_the_gate_reads(cmd).is_none() {
                wrong.push(format!("let through: {cmd:?}"));
            }
        }
        // A find test after an exec's end runs nothing; the floor's merges stay the floor's.
        for cmd in [
            "find . -exec wc -l {} \\; -name git",
            "find . -name '*.rs' -exec grep -l git {} \\; -exec wc -l {} +",
            "echo ${(q)f-x}; git status",
            "bash <(echo $'echo hi')",
            "gh pr merge 5",
            "echo $'x'; gh pr merge 5",
            "bash <(echo $'gh pr merge 5')",
        ] {
            if as_the_gate_reads(cmd).is_some() {
                wrong.push(format!("refused: {cmd:?}"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// The O8 review: a later exec flag may be one of a runner's words, so a writer anywhere
    /// after the first runner's flag is refused; a `}` a brace expansion, sed or jq closes opens
    /// no default; and zsh's flagged default as the program runs.
    #[test]
    fn a_writer_after_a_runners_flag_and_a_flagged_default_as_the_program_are_read() {
        let as_the_gate_reads = |cmd: &str| {
            shellseg::reading_as_before_where_a_function_may_be_defined(cmd, || {
                steering_refusal(cmd)
            })
        };
        let mut wrong = Vec::new();
        for cmd in [
            "find . -maxdepth 0 -exec nice sh -c 'shift; \"$@\"' -exec cat git add -A \\;",
            "find . -maxdepth 0 -exec env sh -c 'shift; \"$@\"' -exec grep git add -A \\;",
            "find . -maxdepth 0 -exec nice sh -c 'shift; \"$@\"' -execdir wc git add -A \\;",
            "find . -maxdepth 0 -exec nice sh -c 'shift; \"$@\"' -ok ls git add -A \\;",
            "find . -maxdepth 0 -execdir nice sh -c 'shift; \"$@\"' -okdir head git add -A \\;",
            "find . -maxdepth 0 -exec nice sh -c 'shift; \"$@\"' -exec cat git commit -am x \\;",
            "find . -maxdepth 0 -exec nice sh -c 'shift; \"$@\"' -exec cat git checkout main \\;",
            "find . -maxdepth 0 -exec timeout 5 sh -c 'shift; \"$@\"' -exec cat git add -A \\;",
            "find . -maxdepth 0 -exec perl -e 'shift; shift; exec @ARGV' -exec cat git add -A \\;",
            "find . -maxdepth 0 -exec python3 -c 'import os,sys; os.execvp(sys.argv[3], sys.argv[3:])' -exec cat git add -A \\;",
            "find . -maxdepth 0 -exec nice sh -c 'shift; \"$@\"' -exec /bin/cat git add -A \\;",
            "find . -maxdepth 0 -exec nice sh -c 'shift 4; \"$@\"' {} + -exec cat git add -A \\;",
            "find . -maxdepth 0 -exec nice sh -c 'shift; \"$@\"' -exec cat git add -A {} +",
            "fd . --max-depth 0 -x nice sh -c 'shift; \"$@\"' -x cat git add -A",
            "fd . -X nice sh -c 'shift; \"$@\"' --exec-batch cat git add -A \\;",
            "find . -maxdepth 0 -exec xargs -n 9 -exec cat git add -A \\;",
            "find . -maxdepth 0 -exec nice sh -c 'shift; \"$@\"' -exec cat hub sync \\;",
            "find . -maxdepth 0 -exec nice sh -c 'shift; \"$@\"' -exec cat jj git push \\;",
            "find . -maxdepth 0 -exec nice sh -c 'shift; \"$@\"' -exec cat {} + git add -A \\;",
            // zsh runs a flagged default as the program: no setter or carrier needed.
            "${(q)f-git} add -A",
            "${(@)f-git} add -A",
            "${(q)f:-git} add -A",
            "x=1 ${(q)f-git} add -A",
            // Kept as a bound: a plain `<` into a shell, beside git, with a `$'…'` on the line.
            "sh < build.sh; git status; echo $'done'",
        ] {
            if as_the_gate_reads(cmd).is_none() {
                wrong.push(format!("let through: {cmd:?}"));
            }
        }
        for cmd in [
            "find crates -name Cargo.toml -exec echo {purlis-core,purlis-cli} \\;",
            "find . -name '*.md' -exec sed -n '/{gh-pages}/p' {} \\;",
            "find . -name '*.json' -exec jq '{name: .[\"my-git\"]}' {} \\;",
            "ssh host ls /srv/{gh-pages,main}",
            "ssh host 'ls /srv/{gh-pages,main}'",
            "ssh host 'awk \"{print \\$1-git}\" f'",
            "trap 'echo {a-gh}' EXIT",
            "find . -type f -exec sh -c 'echo \"${1%-git}\"' _ {} \\;",
            "sh < build.sh; git status",
            "sh < build.sh; echo $'done'",
            "${(q)f-x}; git status",
        ] {
            if as_the_gate_reads(cmd).is_some() {
                wrong.push(format!("refused: {cmd:?}"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// O9: zsh's flagged expansion as the program is read whole, behind any wrapper: flags that
    /// hold a brace, a subscript holding an expansion, a substitution glued to the default, a
    /// splitting flag over the whole command, and a priority wrapper or argument runner in front
    /// each still run the default. Printed as an argument, it runs nothing.
    #[test]
    fn a_flagged_expansion_as_the_program_is_read_whole_behind_any_wrapper() {
        let as_the_gate_reads = |cmd: &str| {
            shellseg::reading_as_before_where_a_function_may_be_defined(cmd, || {
                steering_refusal(cmd)
            })
        };
        let mut wrong = Vec::new();
        for cmd in [
            "${(j{,})f-git} add -A",
            "${(j{-})f-git} add -A",
            "${(j{})f-git} add -A",
            "${(j{,}q)f-git} add -A",
            "zsh -c '${(j{,})f-git} add -A'",
            "${(q)f[${i-1}]-git} add -A",
            "${(q)f[${i-1}][2]-git} add -A",
            "GIT_EXTERNAL_DIFF='touch x;:' ${(q)f[${i-1}]-git} diff",
            "find . -maxdepth 0 -exec ${(q)f[${i-1}]-git} add -A {} +",
            "find . -maxdepth 0 -exec nice ${(q)f[${i-1}]-git} add -A {} +",
            "${(q)f-git$()} add -A",
            "${(q)f-git``} add -A",
            "${(q)f-git${x}} add -A",
            "GIT_EXTERNAL_DIFF='touch x;:' ${(q)f-git$()} diff",
            "${(q)f-g${x}it} add -A",
            "${(q)f-gi}t add -A",
            "${(q)f-g'i't} add -A",
            "${(z)f-git add -A}",
            "${(z)f-git commit -am x}",
            "${(z)f-gh pr merge 1}",
            "nice ${(q)f-git} add -A",
            "nice -n 5 ${(q)f-git} add -A",
            "timeout 5 ${(q)f-git} add -A",
            "time nice ${(q)f-git} add -A",
            "true && nice ${(q)f-git} add -A",
            "echo x | xargs ${(q)f-git} add -A",
            "echo x | xargs ${(z)f-git add -A}",
            "xargs -a /dev/null ${(q)f-git} add -A",
            "sudo ${(q)f-git} add -A",
            "sudo -u me ${(q)f-git} add -A",
            // Not an array: a subshell after an empty assignment that ended its command.
            "x=; ( ${(q)f-git} add -A )",
            "x=\n( ${(q)f-git} add -A )",
            // An array of the expansion, then run.
            "x=( ${(q)f-git} add -A ); $x",
            "x=( ${(q)f-git} add -A ); ${(@)x}",
            "doas ${(q)f-git} add -A",
            "ssh -p 22 host ${(z)f-git add -A}",
            // A printer's argument that the remote shell reads again, or a runner's.
            "ssh host echo x\\; ${(q)f-git} add -A",
            "find . -maxdepth 0 -exec nice sh -c 'shift; \"$@\"' -exec echo ${(q)f-git} add -A \\;",
            "find . -exec echo ${(q)f-git} \\; -exec ${(q)g-git} add -A {} +",
        ] {
            if as_the_gate_reads(cmd).is_none() {
                wrong.push(format!("let through: {cmd:?}"));
            }
        }
        for cmd in [
            "${(z)cmd} --version; git status",
            "${(s: :)CMD} build",
            "${(z)EDITOR} notes.md",
            "${(P)name} status",
            "print -r -- ${(q)f-git}",
            "echo ${(q)branch-gh-pages}; git status",
            "echo ${(j{,})arr}; git status",
            "${(q)f-x}; git status",
            // An array's element runs nothing but its substitutions, read on their own.
            "files=(${(f)\"$(git ls-files)\"}); echo $files",
            "for d in a b; do lines=(${(f)\"$(git log -1)\"}); done",
        ] {
            if as_the_gate_reads(cmd).is_some() {
                wrong.push(format!("refused: {cmd:?}"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// O9, round 2: zsh expands a runner's words before `find` or `ssh` reads them, so an
    /// expansion printed as an argument may be the next exec flag or the remote's next command;
    /// a later command spelled as the flags' letters is no tail; an array of the expansion may
    /// be run by any wrapper; and a writer's name is a whole word among the arguments.
    #[test]
    fn a_flagged_expansion_is_read_whole_wherever_zsh_may_run_it() {
        let as_the_gate_reads = |cmd: &str| {
            shellseg::reading_as_before_where_a_function_may_be_defined(cmd, || {
                steering_refusal(cmd)
            })
        };
        let mut wrong = Vec::new();
        for cmd in [
            // A printer's argument that is find's next exec, or the remote's next command.
            "find . -maxdepth 0 -exec echo \\; ${(q)a--exec} ${(q)f-git} add -A \\;",
            "find . -maxdepth 0 -exec echo {} \\; ${(q)a--exec} ${(q)f-git} add -A {} +",
            "find . -maxdepth 0 -exec printf x \\; ${(q)a--execdir} ${(q)f-git} commit -am x \\;",
            "find . -maxdepth 0 -exec echo \\; ${(q)a--exec} ${(q)f-GIT} add -A \\;",
            "find . -maxdepth 0 -exec echo ${(z)f-x \\; -exe${e}c ${(q)g-git} add -A \\;}",
            "find . -maxdepth 0 -exec echo \\; ${(q)a--ok} ${(q)f-git} add -A \\;",
            "fd . --max-depth 0 -x echo \\; ${(q)a--x} ${(q)f-git} add -A",
            "ssh host echo '=(' ${(@)f-git} add -A ')'",
            "ssh host echo x ${(g::)a-\\\\073} ${(@)f-git} add -A",
            "ssh host echo =\\( ${(@)f-git} add -A \\)",
            "ssh host printf x ${(p)a-\\n} ${(@)f-git} add -A",
            "find . -name '*.rs' -exec echo ${(q)f-git} \\;",
            "ssh host echo ${(q)f-gh-pages}",
            // A later command spelled as the flags' letters.
            "${(q)f-git} add -A; q",
            "${(q)f-git} add -A | q",
            "${(q)f-git} add -A && q",
            "( ${(q)f-git} add -A ); q",
            "${(j: :)f-git} add -A; j: :",
            "${(q)f-git} add -A; q; q; q; q; q",
            "${(qq)f-git} add -A; qq",
            "nice ${(q)f-git} add -A; q",
            "${(q)f-git} add -A; ( q ) q",
            "${(j: :)f} git add -A; ( x ) :",
            "${(z)cmd} x; ${(q)f-git} add -A",
            // An array of the expansion, run by a wrapper or through the positional parameters.
            "x=(${(q)f-git} add -A); nice $x",
            "x=(${(q)f-git} add -A); set -- $x; \"$@\"",
            "x=(${(q)f-git} add -A); timeout 5 $x",
            "x=(${(q)f-git} add -A)",
            "x=(${(q)f[${i-1}]-git} add -A); $x",
            "x=(${(q)f-git$()} add -A); $x",
            "x=(${(z)f-git add -A}); $x",
            "x=(${(q)f} git add -A); nice $x",
            "y=(a) ${(q)f-git} add -A",
            "y=(${(q)a}) ${(q)f-git} add -A",
            "files=(${(f)\"$(git ls-files)\"} ${(q)f-git} add -A); nice $files",
        ] {
            if as_the_gate_reads(cmd).is_none() {
                wrong.push(format!("let through: {cmd:?}"));
            }
        }
        for cmd in [
            "${(z)RUNNER} git-lfs-check",
            "${(z)BUILD} -p purlis-core",
            "${(z)RUNNER} my-git-tool",
            "${(z)cmd} build; git status",
            "${(z)cmd} x; ${(z)cmd} y; git status",
            "files=(${(f)\"$(git ls-files)\"}); echo $files",
            "lines=(${(f)\"$(git log -1 --format=%H)\"}); echo $lines",
            "x=(${(q)f} a b); echo $x",
        ] {
            if as_the_gate_reads(cmd).is_some() {
                wrong.push(format!("refused: {cmd:?}"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// O10: every head zsh may run is read: one after an array, a redirection's target or
    /// another head, one in an `always` block, one `set -A` makes an array of, one behind a
    /// developer tool's runner, and one whose flags or pattern build the name; an array that
    /// splits a substitution into words is no carve-out; a `#` flag the lexer reads as a
    /// comment hides nothing. A writer's name as a path part of an argument is none, and a
    /// later command's own head ends the reading of the first.
    #[test]
    fn a_flagged_expansion_is_read_at_every_head_zsh_may_run() {
        let as_the_gate_reads = |cmd: &str| {
            shellseg::reading_as_before_where_a_function_may_be_defined(cmd, || {
                steering_refusal(cmd)
            })
        };
        let mut wrong = Vec::new();
        for cmd in [
            "x=(${(f)\"$(:)\"}) ${(q)f-git} add -A",
            "x=(${(f)\"$(git ls-files)\"}) ${(q)f-git} add -A",
            "x=(${(f)\"$(:)\"}) y=(a) ${(q)f-git} commit -am x",
            "x=(${(f)\"$(:)\"}) nice ${(q)f-git} add -A",
            "> ${(q)a-/dev/null} ${(q)f-git} add -A",
            "2> ${(q)a-/dev/null} ${(q)f-git} add -A",
            "< ${(q)a-/dev/null} ${(q)f-git} checkout main",
            "{ : } always { ${(q)f-git} add -A }",
            "{ : } always { nice ${(q)f-git} add -A }",
            "x=(${(z)\"$(echo git add -A)\"}); nice $x",
            "x=(${(z)\"$(print git add -A)\"}); set -- $x; \"$@\"",
            "x=(${(z)\"$(<f.txt)\"}); $x",
            "x=(${(0)\"$(<f.txt)\"}); $x",
            "set -A x ${(q)f-git} add -A; $x",
            "set +A x ${(q)f-git} add -A; $x",
            "${(r:3::t:):-gi} add -A",
            "${(l:3::g:):-it} add -A",
            "${(%):-g%{%}it} add -A",
            "${(q)~f-bin/gi?} add -A",
            "ssh host echo x ${(#)a-59} ${(@)f-git} add -A",
            "xcrun ${(q)f-git} add -A",
            "npx ${(q)f-git} add -A",
            "nice xcrun ${(q)f-git} add -A",
            // A later head does not end the reading where a decoy or the flags could place it.
            "${(j: :)f-git} add -A; ( x ) :; : ${(q)y}",
            "${(j: ${(q)x} :)f-git} add -A; ${ q x} :)f-git} add -A",
            "${(q)f-git} add -A; echo ${(q)b-x}",
            "${(q)f-git} add -A && echo ${(q)b-gh-pages}",
            "nice ${(q)f-git} add -A; echo ${(q)b}",
            "${(z)cmd} git add -A",
            "${(z)cmd} --exec=git",
            "${(z)cmd} git.exe add -A",
        ] {
            if as_the_gate_reads(cmd).is_none() {
                wrong.push(format!("let through: {cmd:?}"));
            }
        }
        for cmd in [
            "${(z)cmd} --dir=.git",
            "${(z)cmd} > git.log",
            "${(z)cmd} x; echo ${(q)b-gh-pages}",
            "${(z)cmd} .github/workflows/ci.yml",
            "files=(${(f)\"$(git ls-files)\"}); echo $files",
            "${(z)cmd} x; ${(z)cmd} y; git status",
            "echo ${(%):-%n}",
            "echo ${(l:10:)x}",
            "${(z)EDITOR} notes.md",
        ] {
            if as_the_gate_reads(cmd).is_some() {
                wrong.push(format!("refused: {cmd:?}"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// O9: a line of many split heads is read in time proportional to its length: four times
    /// the heads take about four times as long, not sixteen.
    #[test]
    fn a_line_of_many_flagged_expansions_is_read_in_linear_time() {
        let best_of_three = |line: &str| {
            (0..3)
                .map(|_| {
                    let began = std::time::Instant::now();
                    let _ = steering_refusal(line);
                    began.elapsed()
                })
                .min()
                .unwrap_or_default()
        };
        for shape in [
            "${(q)f} x; ",
            "q; ${(q)f} q q q q; ",
            "( q ) ${(q)f} q; ",
            "nice ${(j{,})f-x} y | ",
            "find . -exec echo ${(q)f} \\; ",
            // O10: heads past an array or a redirection, and a later command's own head.
            "x=(${(f)\"$(:)\"}) ${(q)f} q; ",
            "> ${(q)a} ${(q)f} q; ",
            "{ : } always { ${(q)f} q }; ",
            "${(z)c} x; echo ${(q)b}; ",
        ] {
            let n = best_of_three(&shape.repeat(250));
            let four_n = best_of_three(&shape.repeat(1000));
            assert!(
                four_n < n * 8 + std::time::Duration::from_millis(50),
                "{shape:?}: {n:?} for 250, {four_n:?} for 1000"
            );
        }
    }

    #[test]
    fn a_glob_of_many_stars_is_matched_in_time_proportional_to_its_length() {
        // Each `*` tried every split of the name, with no table: about the sixth power of the
        // stars for `purlis` (O7 review: 181 s for a 48-byte line at the gate, debug).
        let pattern = format!("{}z", "*".repeat(64));
        let began = std::time::Instant::now();
        assert!(!a_writer_spelled_otherwise(&pattern));
        assert!(!a_glob_matches(pattern.as_bytes(), b"purlis"));
        let long = format!("{}z", "*?".repeat(32 * 1024));
        assert!(!a_writer_spelled_otherwise(&long));
        assert!(
            began.elapsed() < std::time::Duration::from_secs(2),
            "{:?}",
            began.elapsed()
        );
        assert!(a_glob_matches(b"**g**[!x]**[a-z]***", b"git"));
        assert!(a_glob_matches(b"*", b""));
        assert!(!a_glob_matches(b"?", b""));
        assert!(a_glob_matches(b"[]]x", b"]x"));
        assert!(a_glob_matches(b"G[I]*", b"git"));
        assert!(!a_glob_matches(b"g[!i]t", b"git"));
        assert!(a_glob_matches(b"a[b", b"a[b"));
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

/// O10 round 2: a split head's default zsh reads past a separator the lexer cuts at, and a
/// word zsh's glob qualifiers turn back into the writer's name.
#[cfg(test)]
mod braces_open_at_a_cut_tests {
    use super::*;

    fn as_the_gate_reads(cmd: &str) -> Option<String> {
        shellseg::reading_as_before_where_a_function_may_be_defined(cmd, || steering_refusal(cmd))
    }

    #[test]
    fn a_default_the_lexer_cuts_at_a_separator_is_read_past_the_cut() {
        let mut wrong = Vec::new();
        for cmd in [
            "${(z)f-env -u ; -u echo ${(j::)x} git add -A}",
            "${(z)f-env -u ; -u echo ${(q)g-git} add -A}",
            "${(z)f-env -u ; -u echo ${(q)g-git} commit -am x}",
            "nice ${(z)f-env -u ; -u echo ${(q)g-git} add -A}",
            "x=1 ${(z)f-env -u ; -u echo ${(q)g-git} add -A}",
            "${(z)f-env -u && -u echo ${(q)g-git} add -A}",
            "${(z)f-env -u | -u echo ${(q)g-git} add -A}",
            "${(s: :)f-env -u ; -u echo ${(j::)x} git add -A}",
            "${(z)f-env -u ; -u cat ${(j::)x} git push origin main}",
            "${(z)f-env -u ; -u echo ${(j::)x} gh pr merge 5}",
            // No later head at all: the same class.
            "${(z)f-env -u ; -u echo git add -A}",
            "${(z)f-env -u ; -u git add -A}",
        ] {
            if as_the_gate_reads(cmd).is_none() {
                wrong.push(format!("let through: {cmd:?}"));
            }
        }
        for cmd in [
            "${(z)cmd} x; echo ${(q)b-gh-pages}",
            "${(z)cmd} x; ${(z)cmd} y; git status",
            "${(z)cmd} --version; git status",
        ] {
            if as_the_gate_reads(cmd).is_some() {
                wrong.push(format!("refused: {cmd:?}"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// O10 round 3: a `}` zsh reads as text (quoted, escaped or ANSI-quoted), the `}` of a bare
    /// `{…}` and a `#` the lexer takes for a comment close none of a split head's braces, so
    /// its default still runs on past the lexer's cut.
    #[test]
    fn a_brace_zsh_reads_as_text_does_not_close_a_default_the_lexer_cuts() {
        let mut wrong = Vec::new();
        for cmd in [
            "${(z)f-env -u '}' -u ; -u echo ${(j::)x} git add -A}",
            "${(z)f-env -u \\} -u ; -u echo ${(j::)x} git add -A}",
            "${(z)f-env -u \"}\" -u ; -u echo ${(q)g-git} add -A}",
            "${(z)f-env -u '}' -u ; -u cat ${(j::)x} git push origin main}",
            "${(z)f-env -u '}' -u ; -u echo git add -A}",
            "${(z)f-env -u \\} -u ; -u echo git add -A}",
            "${(z)f-env -u $'}' -u ; -u echo git add -A}",
            "nice ${(z)f-env -u '}' -u ; -u echo git add -A}",
            "${(z)f-env -u '}' -u && -u echo git add -A}",
            "${(z)f-env -u '}' -u | -u echo git add -A}",
            "${(z)f-env -u {a} -u ; -u echo git add -A}",
            "${(z)f-env -u # -u ; -u echo git add -A}",
        ] {
            if as_the_gate_reads(cmd).is_none() {
                wrong.push(format!("let through: {cmd:?}"));
            }
        }
        for cmd in [
            "${(z)cmd} x; echo ${(q)b-gh-pages}",
            "${(z)cmd} '}'; git status",
            "${(z)cmd} {a,b}; git status",
            "files=(${(f)\"$(git ls-files)\"}); echo $files",
        ] {
            if as_the_gate_reads(cmd).is_some() {
                wrong.push(format!("refused: {cmd:?}"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    #[test]
    fn the_braces_are_closed_where_zsh_closes_them() {
        for (text, spans) in [
            ("${(z)f-a '}' ; b}", true),
            ("${(z)f-a \\} ; b}", true),
            ("${(z)f-a $'\\'}' ; b}", true),
            ("${(z)f-a {b} ; c}", true),
            ("${(z)f-a # b}", true),
            ("${(z)f-a", true),
            ("${(s:}:)f-a ; b}", true),
            ("${(z)f-a} ; b}", false),
            ("${(z)f-${g-a}} ; b", false),
            ("${(z)f-\"${g-;}\"} ; b", false),
            ("${(z)f-$(a; b)} ; c", false),
            ("${(f)\"$(git ls-files)\"}", false),
            ("echo '${(z)f-a ; b'", false),
            ("echo \"${f-a ; b}\"", false),
            ("# ${(z)f-a ; b", false),
            ("{ a; } ; ${(q)b-c} d", false),
        ] {
            assert_eq!(braces_span_a_cut(text), spans, "{text:?}");
        }
    }

    /// O10 round 4: text before a split head is read as zsh reads it. An escaped `$` opens no
    /// ANSI quote; a comment after a blank outside any expansion is skipped, and since round 5
    /// any other `#` at a word's start holds the braces open; and in a double-quoted
    /// expansion's braces a `'` is text.
    #[test]
    fn the_text_before_a_split_head_is_read_as_zsh_reads_it() {
        let mut wrong = Vec::new();
        for (text, spans) in [
            ("echo \\$'\\' ; ${(z)f-a \\} ; b} ; echo '\\'", true),
            ("x=$(echo a # it's\n) ; ${(z)f-a \\} ; b} ; echo 'b'", true),
            ("x=$(echo a;# it's\n) ; ${(z)f-a \\} ; b}", true),
            ("x=$(#it's\n) ; ${(z)f-a \\} ; b}", true),
            ("x=$( (# it's\n) ) ; ${(z)f-a \\} ; b}", true),
            ("echo a;# it's\n${(z)f-a \\} ; b}", true),
            ("echo a&# it's\n${(z)f-a \\} ; b}", true),
            ("echo \"${x-it's}\" ; ${(z)f-a \\} ; b}", true),
            ("echo \"${x-$'}\" ; ${(z)f-a \\} ; b}", true),
            ("echo \"${x-{it's}}\" ; ${(z)f-a \\} ; b}", true),
            ("echo $'\\'' ; ${(z)f-a} ; b", false),
            ("echo $'it\\'s' ${(z)f-a} ; b", false),
            ("echo \\$'x' ${(z)f-a} ; b", false),
            ("echo \"${x-'a'}\" ${(z)f-a} ; b", false),
            ("echo ${x-'a;'} ${(z)f-a} ; b", false),
            ("echo a;# it's", false),
            ("echo a\\ #it ${(z)f-a ; b}", true),
        ] {
            if braces_span_a_cut(text) != spans {
                wrong.push(format!("{text:?} should answer {spans}"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// O10 round 5: where the pass meets what it does not model exactly, it fails closed. A
    /// line continuation (zsh drops it at a token's start, so a `#` after it starts a comment),
    /// arithmetic (no comments there), a here-document, a `#` at a word's start anywhere but
    /// after a blank outside any expansion, flags it cannot read plainly and a split head in
    /// backquotes all hold the braces open.
    #[test]
    fn what_the_pass_does_not_model_holds_the_braces_open() {
        let mut wrong = Vec::new();
        for (text, spans) in [
            ("echo a \\\n# it's\n${(z)f-a \\} ; b} ; echo 'b'", true),
            (
                "x=$(echo a \\\n# it's\n) ; ${(z)f-a \\} ; b} ; echo 'b'",
                true,
            ),
            ("echo a;\\\n# it's\n${(z)f-a \\} ; b} ; echo 'b'", true),
            ("(( ##a )) ; ${(z)f-a \\} ; b}", true),
            (": $[ ##a ] ; ${(z)f-a \\} ; b}", true),
            (": $(( ##a )) ; ${(z)f-a \\} ; b}", true),
            ("echo \"$(( ##a ))\" ; ${(z)f-a \\} ; b}", true),
            ("echo 'a\\\nb' ${(z)f-a} ; b", true),
            ("cat <<E\nit's\nE\n${(z)f-a} ; b", true),
            ("cat <<-E\nx\nE\n${(z)f-a} ; b", true),
            ("echo `${(z)f-a}` ; b", true),
            ("${(s:':)f-a} ; b", true),
            ("${(s[)f-a} ; b", true),
            ("${(s:}:)f-a} ; b", true),
            ("\"${(s:\\::)f-a}\" ; b", true),
            ("x=$(echo a # c\n) ; ${(z)f-a} ; b", true),
            ("x=$( (# c\n) ) ; ${(z)f-a} ; b", true),
            ("echo x(#i)foo ${(z)f-a} ; b", true),
            ("echo a;# c\n${(z)f-a} ; b", true),
            ("echo ${x:- #c} ${(z)f-a} ; b", true),
            ("echo a # it's\n${(z)f-a} ; b", false),
            ("# it's\n${(z)f-a} ; b", false),
            ("echo a#b ${(z)f-a} ; b", false),
            ("echo ${#x} $# ${(z)f-a} ; b", false),
            ("cat <<<x ${(z)f-a} ; b", false),
            ("echo 'a #b' \"c #d\" ${(z)f-a} ; b", false),
            ("${(s: :)f-a} ${(j:,:)g} ${(@)h} ; b", false),
            ("echo `date` ${(z)f-a} ; b", false),
            ("${(s<)>)f-a} ${(j{,})g} ${(s[;])h} ; b", false),
            ("(( x )) ; $[ y ] ; echo a \\\n b", false),
        ] {
            if braces_span_a_cut(text) != spans {
                wrong.push(format!("{text:?} should answer {spans}"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// O10 round 6: a `#` after a blank is a comment only outside every `(` and `[[`. In a
    /// glob's group, or a pattern in `[[ ]]`, zsh reads on across blanks, so it is text there
    /// and the rest of the line runs. A `)` that may be a `case` pattern's closes no group.
    #[test]
    fn a_hash_after_a_blank_in_a_group_or_a_test_holds_the_braces_open() {
        let mut wrong = Vec::new();
        for (text, spans) in [
            (": /( #|tmp) ; ${(z)f-a \\} ; b}", true),
            (": /(tmp| #) ; ${(z)f-a \\} ; b}", true),
            (": /(tmp|\n#) ; ${(z)f-a \\} ; b}", true),
            (": /(b(a) #|tmp) ; ${(z)f-a \\} ; b}", true),
            (": /(\\) #|tmp) ; ${(z)f-a \\} ; b}", true),
            (": /(')' #|tmp) ; ${(z)f-a \\} ; b}", true),
            (": /(${x:-)} #|tmp) ; ${(z)f-a \\} ; b}", true),
            (
                ": /( $(case x in a) :;; esac) #|tmp) ; ${(z)f-a \\} ; b}",
                true,
            ),
            (
                ": /( \"$(case x in a) :;; esac)\" #|tmp) ; ${(z)f-a \\} ; b}",
                true,
            ),
            (
                ": /( <(case x in a) :;; esac) #|tmp) ; ${(z)f-a \\} ; b}",
                true,
            ),
            ("[[ a == ( #|a) ]] ; ${(z)f-a \\} ; b}", true),
            ("[[ a == ( #|a) ]] && ${(z)f-a \\} ; b}", true),
            ("[[ a == a ]] # c\n${(z)f-a} ; b", true),
            ("(a # c\n) ; ${(z)f-a} ; b", true),
            ("(a) # it's\n${(z)f-a} ; b", false),
            ("f() { a; } # it's\n${(z)f-a} ; b", false),
            ("case x in a) b # it's\n;; esac; ${(z)f-a} ; b", false),
            ("[ a = a ] # it's\n${(z)f-a} ; b", false),
            ("echo \\( '(' \"[[\" # it's\n${(z)f-a} ; b", false),
            ("echo $(a) # it's\n${(z)f-a} ; b", false),
            (": /(a|tmp) ; [[ a == a ]] ; ${(z)f-a} ; b", false),
        ] {
            if braces_span_a_cut(text) != spans {
                wrong.push(format!("{text:?} should answer {spans}"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    #[test]
    fn a_word_a_glob_qualifier_may_turn_into_a_writer_is_read_whole() {
        let mut wrong = Vec::new();
        for cmd in [
            "${(q)f-nice} git.log(:r) add -A",
            "${(q)f-nice} .git(:e) add -A",
            "${(q)f-nice} git/x(:h) add -A",
            "${(q)f-nice} git.sh(:r) add -A",
            "${(q)f-nice} bin/git.log(:t:r) add -A",
            "${(q)f-nice} git.log(#q:r) add -A",
            "${(q)f-nice} git.lo? add -A",
        ] {
            if as_the_gate_reads(cmd).is_none() {
                wrong.push(format!("let through: {cmd:?}"));
            }
        }
        for cmd in [
            "${(z)cmd} --dir=.git",
            "${(z)cmd} > git.log",
            "${(z)cmd} git.log add -A",
            "${(z)cmd} .github/workflows/ci.yml",
        ] {
            if as_the_gate_reads(cmd).is_some() {
                wrong.push(format!("refused: {cmd:?}"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// The new readings keep a line of many split heads linear: braces open at every cut, and
    /// qualified words after every head.
    #[test]
    fn a_line_of_open_braces_and_qualified_words_is_read_in_linear_time() {
        let best_of_three = |line: &str| {
            (0..3)
                .map(|_| {
                    let began = std::time::Instant::now();
                    let _ = steering_refusal(line);
                    began.elapsed()
                })
                .min()
                .unwrap_or_default()
        };
        for shape in [
            "${(z)f-a ; ",
            "${(z)f-a ; -u echo ${(q)g-x} y} ; ",
            "${(q)f-x} a.log(:r) b(:h) q; ",
            "${(z)f-a '}' \\} {b} \"${g-}\" $(c) x} ; ",
        ] {
            let n = best_of_three(&shape.repeat(250));
            let four_n = best_of_three(&shape.repeat(1000));
            assert!(
                four_n < n * 8 + std::time::Duration::from_millis(50),
                "{shape:?}: {n:?} for 250, {four_n:?} for 1000"
            );
        }
    }
}
