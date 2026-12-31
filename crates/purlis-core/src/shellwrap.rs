// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! What a segment's **program** actually is, once the shell's own plumbing is off the front.
//!
//! A port of `charter/hooks.py`'s `_split_env_chdir` and the tables it reads: `_split_env`,
//! `_wrapper_option`, `_flag_name_value`, `_redirect_reads`, `_git_globals`, `_WRAPPERS`,
//! `_SHELL_KEYWORDS`, `_WRAPPER_VALUE_FLAGS`, `_WRAPPER_NOVALUE_LETTERS`,
//! `_WRAPPER_READ_FLAGS`, `_WRAPPER_CHDIR_FLAGS`, `_WRAPPER_LEADING_OPERANDS`,
//! `_WRAPPER_ASSIGN_OPERANDS`, `_SPLIT_STRING_FLAGS`, `_DURATION_RE`, `_ENV_ASSIGN_RE`,
//! `_REDIRECT_RE`, `_REDIRECT_READ_RE`, `_REDIRECTIONS`, `_REDIRECT_READS` and
//! `_GIT_VALUE_OPTS`.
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
//! # Why the program is not token 0
//!
//! Every refusal above this reads `prog` from token 0 of a segment. Three things sit in front of
//! it and none of them is the program: `VAR=value` assignments, redirections (`< <vault> cat`
//! prints a vault while token 0 is `<`), and the wrapper run — `env`, `sudo`, `xargs`, `timeout`
//! and the shell keywords a segment can begin with. Each of those was a live vault read before it
//! was modelled, and the Python docstrings name the commands.
//!
//! The half that is easy to get wrong is the **option grammar**, because a wrapper flag that
//! takes a value hides the program behind it. `env -P /bin cat <vault>` named `/bin` as the
//! program; `sudo -T 5 cat <vault>` named `5`; `env -iC.charter/vaults cat x.json` relocated into
//! the vault directory because a short option was not the first thing in its own token. So a
//! short option is its LETTER and not its position, and a letter this grammar cannot place stops
//! the walk and reports **the rest of the segment as files this command may open** — which is
//! what keeps a short table a false negative instead of a bypass.
//!
//! # Two `\d`s and a `$` that are not Rust's
//!
//! `_REDIRECT_RE` and `_DURATION_RE` are CPython patterns, and CPython's `\d` on a `str` is
//! `\p{Nd}` — every Unicode decimal digit, not `[0-9]` — while CPython's `$` matches at the end
//! of the string **or just before a newline that ends it**. Both are reproduced rather than
//! approximated: the `regex` crate's `\d` is the same `\p{Nd}`, and the `$` is spelled `\n?$`
//! because the crate's own `$` is end-of-haystack. A token really can hold a newline (`cat "<
//! "` is one word to a shell), so this is reachable and not a curiosity.

use std::collections::{HashMap, VecDeque};
use std::sync::OnceLock;

use regex::Regex;

use crate::shellseg;

/// The REDIRECTION operators, longest first — `_REDIRECTIONS`. A redirection is not a control
/// operator and not a word: it is the shell's own file plumbing, and it may sit anywhere in a
/// simple command, the front included.
///
/// zsh's clobber forms (`>!`, `>>!`, `>|`, `>>|`, `&>!`, `&>|`, `>&!`, `>&|`) are one operator
/// each, as is `>>|`: their target is the next word (#7423, round 7). The append-both forms
/// `>>&`, `>>&|`, `>>&!`, `&>>|` and `&>>!` are too (round 8).
pub(crate) const REDIRECTIONS: [&str; 23] = [
    "&>>|", "&>>!", "&>>", "&>|", "&>!", "&>", "<<<", "<<", "<>", "<&", ">>&|", ">>&!", ">>&",
    ">>|", ">>!", ">>", ">&|", ">&!", ">&", ">|", ">!", "<", ">",
];

/// The subset that opens a PATH FOR READING. `<<` and `<<<` name a heredoc delimiter and a
/// here-string, and `<&` duplicates a descriptor that is already open; none is a path.
const REDIRECT_READS: [&str; 2] = ["<>", "<"];

/// Programs that RUN another program: their own argv[1..] is the real invocation — `_WRAPPERS`.
/// Without stripping these the answer to "what is this command" is `env`, and
/// `env cat .charter/vaults/x.json` — verified live — printed a vault.
///
/// The last eight are charter's own (#1325): each runs a program it is handed, and read as the
/// program itself it hid that program from every guard. `gtimeout` is `timeout` as Homebrew
/// installs it, `arch` and `caffeinate` are macOS's, and `busybox` runs the applet it is handed
/// (its shells, its `env` and its `xargs` among them). busybox's own options run nothing it is
/// handed, and none is listed: one is unplaced, and the rest of the segment is then reported as
/// files it may open.
#[rustfmt::skip]
const WRAPPERS: [&str; 28] = [
    "env", "command", "builtin", "exec", "time", "nice", "ionice", "chrt", "nohup", "setsid",
    "stdbuf", "timeout", "unbuffer", "sudo", "doas", "su-exec",
    // `xargs` is here for the same reason the rest are: `xargs cat` is a `cat`.
    "xargs",
    // charter's own (#1325); see [`STRING_RUNNERS`] for the first four.
    "watch", "flock", "script", "parallel", "caffeinate", "gtimeout", "arch", "busybox",
    // zsh's precommand modifiers: each runs the command after it (#7423).
    "noglob", "nocorrect",
    // zsh's `repeat N`, which runs the command after its count (#8738 round 3).
    "repeat",
];

/// Whether a program's lowercased basename is one of [`WRAPPERS`]: a program that runs the
/// command after it.
pub(crate) fn is_wrapper(base: &str) -> bool {
    WRAPPERS.contains(&base)
}

/// Shell KEYWORDS that can stand where a program stands once a command has been segmented.
/// `if true; then cat <vault>; fi` segments into `then cat <vault>`, whose token 0 is `then`.
/// `coproc` (bash's and zsh's) runs the command after it, behind a name when that command is a
/// compound one ([`COPROC_COMPOUND`], #1325). fish's own are [`FISH_KEYWORDS`].
pub(crate) const SHELL_KEYWORDS: [&str; 22] = [
    "if", "then", "elif", "else", "fi", "while", "until", "do", "done", "for", "in", "case",
    "esac", "select", "function", "!", "{", "}", "(", ")", "$", "coproc",
];

/// The words that open a compound command, before which bash's `coproc` takes a NAME:
/// `coproc NAME { …; }` runs the braces, while `coproc NAME args` runs `NAME`.
const COPROC_COMPOUND: [&str; 9] = [
    "{", "(", "((", "while", "until", "if", "for", "select", "case",
];

/// Where the body starts in a segment that opens with a function definition (`f ( ) {`,
/// `function f {`, zsh's `f ( )` before a simple command), or `None` for one that does not. A
/// keyword in front (`then`, `{`, `(`, …) is stepped over, and so is a definition inside a
/// definition's header. A reader of segments takes `f ( ) { <cmd>` for a call of `f`, so every
/// guard that reads a segment's program reads it from here (#1417).
pub(crate) fn past_function_headers(toks: &[String]) -> Option<usize> {
    let word = |k: usize| toks.get(k).map(String::as_str);
    let keyword =
        |k: usize| word(k).is_some_and(|w| w != "function" && SHELL_KEYWORDS.contains(&w));
    let mut at = 0;
    let mut found = false;
    loop {
        while keyword(at) {
            at += 1;
        }
        if word(at) == Some("function") && word(at + 1).is_some() {
            at += 2;
            if word(at) == Some("(") && word(at + 1) == Some(")") {
                at += 2;
            }
        } else if word(at).is_some() && word(at + 1) == Some("(") && word(at + 2) == Some(")") {
            at += 3;
        } else {
            break;
        }
        found = true;
    }
    found.then_some(at)
}

/// Long wrapper flags that take NO value, per wrapper (#7423, round 7). A long flag no table lists
/// is unplaced, so a read behind one that takes nothing is held until it is listed here.
const WRAPPER_NOVALUE_LONG: [(&str, &[&str]); 5] = [
    (
        "timeout",
        &["--foreground", "--preserve-status", "--verbose"],
    ),
    (
        "gtimeout",
        &["--foreground", "--preserve-status", "--verbose"],
    ),
    (
        "sudo",
        &[
            "--preserve-env",
            "--login",
            "--non-interactive",
            "--background",
            "--stdin",
            "--set-home",
        ],
    ),
    ("env", &["--ignore-environment", "--null"]),
    ("watch", &["--no-title", "--color", "--nocolor", "--beep"]),
];

/// Wrapper flags whose VALUE is a SEPARATE token, per wrapper — `_WRAPPER_VALUE_FLAGS`.
///
/// Per wrapper rather than one flat set, because the same spelling differs: `env -i` ignores the
/// environment and takes nothing, while `xargs -i` and `stdbuf -i` do take a value, and a flat
/// set would consume the program itself for `env -i cat <vault>`.
///
/// **The order inside each row is load-bearing**, because [`flag_name_value`] takes the FIRST
/// spelling that prefixes the token, exactly as Python's `next(f for f in spellings if …)` does.
const WRAPPER_VALUE_FLAGS: [(&str, &[&str]); 18] = [
    // `-P` (BSD `env -P utilpath`) was missing once, and a missing value flag is a fail-open:
    // `env -P /bin cat <vault>` named `/bin` as the program and printed the vault.
    ("env", &["-u", "--unset", "-C", "--chdir", "-P"]),
    // `-T` (`--command-timeout`) was missing for the same reason: `sudo -T 5 cat <vault>` named
    // `5` as the program.
    (
        "sudo",
        &[
            "-u",
            "--user",
            "-g",
            "--group",
            "-p",
            "--prompt",
            "-C",
            "--close-from",
            "-r",
            "--role",
            "-t",
            "--type",
            "-h",
            "--host",
            "-D",
            "--chdir",
            "-R",
            "--chroot",
            "-U",
            "--other-user",
            "-T",
            "--command-timeout",
        ],
    ),
    ("doas", &["-u", "-C", "-a"]),
    ("nice", &["-n", "--adjustment"]),
    (
        "ionice",
        &["-c", "--class", "-n", "--classdata", "-p", "--pid"],
    ),
    ("chrt", &["-p", "--pid"]),
    ("timeout", &["-s", "--signal", "-k", "--kill-after"]),
    ("gtimeout", &["-s", "--signal", "-k", "--kill-after"]),
    // procps-ng's `watch`. `-d` takes its value only attached (`--differences=permanent`).
    ("watch", &["-n", "--interval", "-q", "--equexit"]),
    // util-linux's `flock`, and the `-c` that hands a shell a string ([`RUNS_A_STRING`]).
    (
        "flock",
        &[
            "-w",
            "--wait",
            "--timeout",
            "-E",
            "--conflict-exit-code",
            "-c",
            "--command",
        ],
    ),
    // util-linux's and BSD's `script` at once: a flag that takes a value in either is one here.
    (
        "script",
        &[
            "-c",
            "--command",
            "-t",
            "-T",
            "--log-timing",
            "-I",
            "--log-in",
            "-O",
            "--log-out",
            "-B",
            "--log-io",
            "-m",
            "--logging-format",
            "-E",
            "--echo",
            "-o",
            "--output-limit",
        ],
    ),
    ("caffeinate", &["-t", "-w"]),
    // macOS's `arch`: `-arch <name>`, and `-d`/`-e` for the environment.
    ("arch", &["-arch", "-d", "-e"]),
    // GNU parallel's options that take a separate value; one not listed is unplaced, and the
    // rest of the segment is then reported as files it may open.
    (
        "parallel",
        &[
            "-j",
            "--jobs",
            "-P",
            "--max-procs",
            "-S",
            "--sshlogin",
            "--sshloginfile",
            "--slf",
            "-a",
            "--arg-file",
            "-d",
            "--delimiter",
            "-n",
            "--max-args",
            "-N",
            "-L",
            "--max-lines",
            "-l",
            "--load",
            "-I",
            "-C",
            "--colsep",
            "-E",
            "--joblog",
            "--results",
            "--timeout",
            "--tmpdir",
            "--workdir",
            "--wd",
            "--halt",
            "--delay",
            "--retries",
            "--env",
            "--memfree",
            "--tagstring",
            "--block",
            "--header",
        ],
    ),
    (
        "stdbuf",
        &["-i", "--input", "-o", "--output", "-e", "--error"],
    ),
    ("exec", &["-a"]),
    ("time", &["-f", "--format", "-o", "--output"]),
    // `-e`/`--eof` are deliberately ABSENT: GNU xargs takes their value ATTACHED and optional
    // (`-eEOF`, `--eof=EOF`), so consuming the next token swallowed the program — `xargs -e cat
    // <vault>` named `cat` as the flag's value and the VAULT PATH as the program, which is the
    // fail-open this table exists to prevent. `-E` does take a separate value and stays.
    // Attached spellings are handled by the `=`/glued branches.
    (
        "xargs",
        &[
            "-I",
            "--replace",
            "-n",
            "--max-args",
            "-L",
            "--max-lines",
            "-P",
            "--max-procs",
            "-d",
            "--delimiter",
            "-s",
            "--max-chars",
            "-a",
            "--arg-file",
            "-E",
            "-J",
            "-R",
            "-S",
        ],
    ),
];

/// Short option LETTERS that take NO value, per wrapper — `_WRAPPER_NOVALUE_LETTERS`, the other
/// half of [`WRAPPER_VALUE_FLAGS`] and the half a bundle walk cannot do without.
///
/// getopt bundles short options, so `-iC<dir>` is `-i -C <dir>` and the chdir flag is not the
/// first thing in its own token. **The value table is consulted FIRST for every letter**, so a
/// letter in both would behave as value-taking — the fail-closed way round. That ordering is
/// deliberately **not** load-bearing and is checked rather than trusted: the two tables are
/// disjoint for every wrapper that appears in both (swept here, zero overlaps), no no-value table
/// holds a `-`, and no value table holds a bare `--`. Those three are what would make the order,
/// and [`wrapper_option`]'s comment about a long option needing no branch, start mattering again.
const WRAPPER_NOVALUE_LETTERS: [(&str, &str); 19] = [
    // legacy `nice -10 cmd`: the adjustment is the digits of the flag itself
    ("nice", "0123456789"),
    ("env", "0iv"), // BSD: `env [-0iv] [-C workdir] [-P utilpath] [-S string]`
    ("sudo", "ABbEeHiKklNnPSsVv"),
    ("doas", "Lns"),
    ("xargs", "0oprtx"),
    ("timeout", "v"),
    ("exec", "cl"), // bash: `exec [-cl] [-a name]`
    ("command", "pvV"),
    ("setsid", "cfw"),
    ("chrt", "bfiordRamv"), // the policies, `-R`, `-a`, `-m`, `-v`; `-p` takes a pid
    ("time", "alpqv"),
    ("ionice", "th"),
    ("gtimeout", "v"),
    ("watch", "bcCdefghprtwxv"),
    ("flock", "sxenouFhV"),
    ("script", "adefFkpqrhV"),
    ("caffeinate", "disum"),
    // `-arm64`, `-x86_64`, `-i386`, `-32`, `-64`, `-c`, `-h`, read letter by letter.
    ("arch", "armx864_i3c2h"),
    ("parallel", "0kvqugmXrtp"),
];

/// Wrapper flags naming a file the WRAPPER ITSELF opens — `_WRAPPER_READ_FLAGS`.
/// `xargs -a .charter/vaults/x.json echo` prints the vault, and the only program named on the
/// line is `echo`.
const WRAPPER_READ_FLAGS: [(&str, &[&str]); 2] = [
    ("xargs", &["-a", "--arg-file"]),
    ("parallel", &["-a", "--arg-file"]),
];

/// Wrapper flags whose value is a STRING the wrapper hands `sh -c` (#1325).
const RUNS_A_STRING: [(&str, &[&str]); 2] = [
    ("flock", &["-c", "--command"]),
    ("script", &["-c", "--command"]),
];

/// The wrappers that may hand a SHELL their words rather than run a program (#1325): `watch`
/// runs its words through `sh -c` unless told `-x`, `flock -c` and `script -c` run a string,
/// and GNU parallel runs its command through a shell. Where one does, it is not read through:
/// it stays the program, and the string is the script it hands a shell ([`shell_scripts_of`]),
/// read by every guard that reads one, as `eval`'s words are.
const STRING_RUNNERS: [&str; 4] = ["watch", "flock", "script", "parallel"];

/// The separators GNU parallel's inputs follow its command after.
const PARALLEL_INPUTS: [&str; 4] = [":::", ":::+", "::::", "::::+"];

/// Whether a word is the same to `sh -c` as to a program it is handed as its own argument: no
/// blank and nothing the shell reads as an operator, a quote, an expansion or a comment.
pub(crate) fn a_plain_word(word: &str) -> bool {
    !word.is_empty()
        && !word.chars().any(|c| {
            c.is_whitespace()
                || matches!(
                    c,
                    ';' | '&' | '|' | '<' | '>' | '(' | ')' | '$' | '`' | '\\'
                )
                || matches!(c, '"' | '\'' | '#' | '!')
        })
}

/// Whether one of `watch`'s option tokens is its `-x` (`--exec`): the words are then run as
/// they are, with no shell. A letter after a value letter is part of the value.
fn watch_exec(tok: &str) -> bool {
    tok == "--exec"
        || (!tok.starts_with("--")
            && tok
                .chars()
                .skip(1)
                .take_while(|c| !matches!(c, 'n' | 'q'))
                .any(|c| c == 'x'))
}

/// What one of [`STRING_RUNNERS`] does with its words (`argv`, its own name first).
#[derive(Debug, PartialEq, Eq)]
enum Runs {
    /// The program its words name, as they are: it is read through as a wrapper.
    TheProgram,
    /// A string it hands `sh -c`.
    AString(String),
    /// Each line of its stdin, as a shell reads its script there (GNU parallel with neither a
    /// command nor inputs).
    ItsStdin,
    /// The commands in files it opens (GNU parallel's `::::` with no command): the files are
    /// what it reads, and no script is on the line.
    Files(Vec<String>),
}

/// Where [`string_read`] was when a runner's words ran out, and so what one more word does to
/// what the runner read ([`Open::word`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RunnerEnd {
    /// Among its own options: one more word is read as one of them, if it is one. `exec` is
    /// whether `watch` was told `-x`, and `starved` whether the last option waits for a value.
    Options { exec: bool, starved: bool },
    /// Among the words it hands a shell once one of them is not plain.
    Template,
    /// Past every word it reads: the rest are its inputs, or it runs its program as it is.
    Beyond,
}

/// [`Runs`] for `base`, one of [`STRING_RUNNERS`]: its options read with the wrapper grammar
/// ([`wrapper_option`]), its leading operand stepped over, and then its words as it runs them.
fn string_run(base: &str, argv: &[String]) -> Runs {
    string_read(base, argv).0
}

/// [`string_run`], and where its reading ended.
fn string_read(base: &str, argv: &[String]) -> (Runs, RunnerEnd) {
    let mut leading = table(&WRAPPER_LEADING_OPERANDS, base).unwrap_or(0);
    let mut exec = false;
    let mut i = 1;
    while let Some(tok) = argv.get(i) {
        if tok.starts_with('-') && tok.chars().count() > 1 {
            exec |= base == "watch" && watch_exec(tok);
            let opt = wrapper_option(base, tok);
            let value = if opt.wants_next {
                i += 1;
                argv.get(i).cloned().unwrap_or_default()
            } else {
                opt.value
            };
            if runs_a_string(base, &opt.name) {
                return (Runs::AString(value), RunnerEnd::Beyond);
            }
            i += 1;
            continue;
        }
        if leading > 0 {
            leading -= 1;
            i += 1;
            continue;
        }
        break;
    }
    let words = argv.get(i..).unwrap_or(&[]);
    let end = if words.is_empty() {
        RunnerEnd::Options {
            exec,
            starved: i > argv.len(),
        }
    } else {
        match base {
            "watch" if !exec => RunnerEnd::Template,
            "parallel" if !words.iter().any(|w| PARALLEL_INPUTS.contains(&w.as_str())) => {
                RunnerEnd::Template
            }
            _ => RunnerEnd::Beyond,
        }
    };
    (string_runs(base, exec, words), end)
}

/// Whether `name`, an option of `base`, hands a shell a string ([`RUNS_A_STRING`]).
fn runs_a_string(base: &str, name: &str) -> bool {
    table(&RUNS_A_STRING, base).unwrap_or(&[]).contains(&name)
}

/// [`string_run`] of the words after a runner's options.
fn string_runs(base: &str, exec: bool, words: &[String]) -> Runs {
    let joined = |words: &[String], by: &str| words.to_vec().join(by);
    match base {
        "watch" if !exec && !words.iter().all(|w| a_plain_word(w)) => {
            Runs::AString(joined(words, " "))
        }
        "parallel" => {
            let sep = words
                .iter()
                .position(|w| PARALLEL_INPUTS.contains(&w.as_str()));
            let template = &words[..sep.unwrap_or(words.len())];
            if !template.is_empty() {
                return if template.iter().all(|w| a_plain_word(w)) {
                    Runs::TheProgram
                } else {
                    Runs::AString(joined(template, " "))
                };
            }
            match sep.map(|at| (words[at].as_str(), &words[at + 1..])) {
                // No command: each `:::` input is one, run one after another.
                Some((":::" | ":::+", inputs)) => {
                    let end = inputs
                        .iter()
                        .position(|w| PARALLEL_INPUTS.contains(&w.as_str()))
                        .unwrap_or(inputs.len());
                    Runs::AString(joined(&inputs[..end], " ; "))
                }
                // Commands in files it opens.
                Some((_, files)) => Runs::Files(
                    files
                        .iter()
                        .take_while(|w| !PARALLEL_INPUTS.contains(&w.as_str()))
                        .cloned()
                        .collect(),
                ),
                None => Runs::ItsStdin,
            }
        }
        _ => Runs::TheProgram,
    }
}

/// Wrapper flags that CHANGE DIRECTORY before running the program — `_WRAPPER_CHDIR_FLAGS`. Its
/// own table because the same letter means something else one wrapper over: `sudo -C` is
/// `--close-from` (a file-descriptor number) while `env -C` is the chdir.
///
/// Stripping these was a BYPASS, not a fix: reading `-C` only in order to skip it left
/// `env -C .charter/vaults cat x.json` naming no guarded path anywhere.
const WRAPPER_CHDIR_FLAGS: [(&str, &[&str]); 2] =
    [("env", &["-C", "--chdir"]), ("sudo", &["-D", "--chdir"])];

/// `env -S 'cat <vault>'` packs the whole command into ONE token. Treated as tokens rather than
/// as a value to skip, because skipping it would leave an empty argv and the guard would see no
/// program at all.
const SPLIT_STRING_FLAGS: [&str; 2] = ["-S", "--split-string"];

/// Bare POSITIONAL operands a wrapper takes BEFORE the program — `_WRAPPER_LEADING_OPERANDS`.
/// `chrt 5 cat <vault>` and `su-exec root cat <vault>` both named the operand as the program.
/// `timeout`'s duration is the same shape: one operand, read as it stands.
const WRAPPER_LEADING_OPERANDS: [(&str, usize); 7] = [
    // `timeout`'s duration is whatever word stands there (`.5`, `5.`, `1e1`, `0x10`, `+5`, `inf`),
    // never a guess about its spelling (#7423, round 7).
    ("timeout", 1),
    ("gtimeout", 1),
    ("chrt", 1),
    ("su-exec", 1),
    // the lock file, and the file the session is written to
    ("flock", 1),
    ("script", 1),
    // zsh's `repeat`: its count (#8738 round 3).
    ("repeat", 1),
];

/// Wrappers whose OPERAND SCAN accepts `name=value` — by their OWN rule, which is not the
/// shell's. `env`'s scan is `strchr(arg, '=')`: any argument containing an `=` is an assignment,
/// so `env a-b=1 cat .charter/vaults/x.json` runs the `cat` while a shell-identifier test named
/// `a-b=1` as the program and printed the vault.
const WRAPPER_ASSIGN_OPERANDS: [&str; 2] = ["env", "sudo"];

/// git's own global options that take a VALUE. git stops reading its globals at the first
/// non-option token, and every option after that belongs to the SUBCOMMAND.
pub(crate) const GIT_VALUE_OPTS: [&str; 9] = [
    "-c",
    "-C",
    "--config-env",
    "--git-dir",
    "--work-tree",
    "--namespace",
    "--super-prefix",
    "--shallow-file",
    "--attr-source",
];

fn table<'a, V: Copy>(rows: &'a [(&'a str, V)], key: &str) -> Option<V> {
    rows.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
}

/// `_REDIRECT_RE`: an optional file-descriptor number, then one of [`REDIRECTIONS`].
fn redirect_re() -> &'static Regex {
    static ONCE: OnceLock<Regex> = OnceLock::new();
    ONCE.get_or_init(|| anchored(&REDIRECTIONS))
}

/// Whether a whole token is a redirection operator (`>`, `2>>`, `<`), whose next token is its
/// target and no argument of the command.
pub fn is_redirection(tok: &str) -> bool {
    may_be_a_redirection(tok) && redirect_re().is_match(tok)
}

/// Whether `tok` holds the `<` or `>` every one of [`REDIRECTIONS`] holds: a word without one
/// is no redirection, and is told so without asking the pattern (#8790).
fn may_be_a_redirection(tok: &str) -> bool {
    tok.contains(['<', '>'])
}

/// `_REDIRECT_READ_RE`: the same, for the redirections that open a path FOR READING.
fn redirect_read_re() -> &'static Regex {
    static ONCE: OnceLock<Regex> = OnceLock::new();
    ONCE.get_or_init(|| anchored(&REDIRECT_READS))
}

/// One table, two recognisers, built from the same list so the splitter and the recogniser
/// cannot come to disagree about what a redirection is.
///
/// `\n?$` is CPython's `$`, not the crate's; see the module header.
fn anchored(ops: &[&str]) -> Regex {
    let alts = ops
        .iter()
        .map(|o| regex::escape(o))
        .collect::<Vec<_>>()
        .join("|");
    Regex::new(&format!(r"^\d*(?:{alts})\n?$")).expect("a pattern this module wrote")
}

/// `_DURATION_RE`: `timeout 5 cat <vault>` — the duration is a bare positional, not a flag.
fn duration_re() -> &'static Regex {
    static ONCE: OnceLock<Regex> = OnceLock::new();
    ONCE.get_or_init(|| {
        Regex::new(r"^\d+(?:\.\d+)?[smhd]?\n?$").expect("a pattern this module wrote")
    })
}

/// `_ENV_ASSIGN_RE`: `^[A-Za-z_][A-Za-z0-9_]*=`, a SHELL identifier followed by `=`.
///
/// Written out rather than compiled, because the class is ASCII and because the distinction it
/// draws against [`WRAPPER_ASSIGN_OPERANDS`] is the whole of the Python's `#555` note: this is
/// the shell's question, asked at the front of a segment, and `env`'s own operand scan is a
/// different predicate over the same bytes.
pub fn is_env_assignment(tok: &str) -> bool {
    let mut chars = tok.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => {}
        _ => return false,
    }
    // `A+=1` appends: the same assignment, its name ending at the `+` (#7423, round 7).
    let mut rest = chars.as_str();
    while let Some(c) = rest.chars().next() {
        if c == '=' || rest.starts_with("+=") {
            return true;
        }
        if !(c.is_ascii_alphanumeric() || c == '_') {
            return false;
        }
        rest = &rest[c.len_utf8()..];
    }
    false
}

/// Whether `tok` is a redirection's descriptor as the shell reads one glued to its operator: a
/// number (`2`, `12`), or bash's `{name}`, which the shell sets to the descriptor it opens.
pub(crate) fn is_descriptor(tok: &str) -> bool {
    (!tok.is_empty() && tok.bytes().all(|b| b.is_ascii_digit()))
        || tok
            .strip_prefix('{')
            .and_then(|t| t.strip_suffix('}'))
            .is_some_and(is_shell_name)
}

/// **The words a brace expansion in `tok` makes** (`{cat,f}` is `cat f`, `a{b,c}d` is `abd acd`),
/// `None` where `tok` holds none, and `Some(None)` where it holds one this does not expand: more
/// than one, or one inside another. A `{` and `}` with no `,` between them is text (`{fd}`,
/// `{}`), as it is to the shell, and a word with a `${` in it is left as it is: the shell expands
/// no brace of a parameter expansion (`${a,,}` is a case change), and its value is read
/// elsewhere ([`crate::paramword::with_defaults_taken`]).
pub(crate) fn brace_words(tok: &str) -> Option<Option<Vec<String>>> {
    if tok.contains("${") {
        return None;
    }
    let open = tok.find('{')?;
    let mut depth = 0usize;
    let mut commas = 0usize;
    let mut close = None;
    for (k, c) in tok[open..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    close = Some(open + k);
                    break;
                }
            }
            ',' if depth == 1 => commas += 1,
            _ => {}
        }
    }
    let close = close?;
    if commas == 0 {
        return None;
    }
    let (head, tail) = (&tok[..open], &tok[close + 1..]);
    let inner = &tok[open + 1..close];
    // Each word repeats the text around the braces: more than a few times the word's own
    // length in all is not expanded, so a line is read in time proportional to its length.
    let made = (head.len() + tail.len()).saturating_mul(commas + 1) + inner.len();
    if inner.contains('{') || tail.contains('{') || made > 4 * tok.len() {
        return Some(None);
    }
    Some(Some(
        inner
            .split(',')
            .map(|alt| format!("{head}{alt}{tail}"))
            .collect(),
    ))
}

/// Whether `tok` assigns an array's element in front of a command (`a[0]=1 cat <vault>`, `a[k]+=x`):
/// a prefix the shell reads as an assignment, never the program.
fn is_element_assignment(tok: &str) -> bool {
    let Some((name, rest)) = tok.split_once('[') else {
        return false;
    };
    is_shell_name(name)
        && rest
            .split_once(']')
            .is_some_and(|(_, after)| after.starts_with('=') || after.starts_with("+="))
}

/// Whether `word` is a shell NAME (`[A-Za-z_][A-Za-z0-9_]*`), as a `coproc` takes one.
fn is_shell_name(word: &str) -> bool {
    let mut chars = word.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// `os.path.basename` on posix: everything after the last `/`.
pub fn basename(path: &str) -> &str {
    match path.rfind('/') {
        Some(i) => &path[i + 1..],
        None => path,
    }
}

/// `os.path.basename(tok).lower()`.
///
/// `str.lower()` and `str::to_lowercase` are both Unicode full case mappings, and the two agree
/// on every character a table here could match: the sets are ASCII, so a divergence could only
/// come from a non-ASCII character whose lowercase is ASCII — U+212A KELVIN SIGN and U+017F LATIN
/// SMALL LETTER LONG S — and both engines fold both the same way. The fuzz alphabet carries
/// `Σ`, `İ`, `ı`, `K` (U+212A) and `ẞ` so that claim is measured rather than asserted.
pub fn base_lower(tok: &str) -> String {
    basename(tok).to_lowercase()
}

/// A command line as a hot-path NAME prefilter must search it: lower-cased, as [`base_lower`]
/// folds the program a reader names, and with every quote, backslash and newline taken out,
/// because the shell removes them before it runs the word — `G''H`, `g\h` and `g\<newline>h`
/// all run `gh`. A prefilter may only reject a line its reader would also pass over (#347), and
/// taking out more characters than the shell does can only let more lines through to the reader.
pub fn prefilter_text(cmd: &str) -> String {
    cmd.chars()
        .filter(|c| !matches!(c, '\'' | '"' | '\\' | '\n'))
        .collect::<String>()
        .to_lowercase()
}

/// Whether `cmd` may name the program `name` (lower-case), as a hot-path prefilter must ask it:
/// through [`prefilter_text`], so it never rejects a spelling the reader behind it accepts.
///
/// **A line with an ANSI-C quotation in it always may**: the reader decodes `$'…'`
/// ([`shellseg::ansi_c_decode`]), so `$'\x67it'` is `git`, and no substring of the text as
/// written says so. The `$` may be split from its quote by a backslash-newline, which the shell
/// removes first. Such a line is rare, so the filter still rejects almost every command.
pub fn may_name(cmd: &str, name: &str) -> bool {
    cmd.contains("$'") || cmd.contains("$\\\n") || prefilter_text(cmd).contains(name)
}

/// **Whether the shell may build a word of `cmd` that no letter in it spells** (#10226), past
/// a variable, a command substitution and an ANSI-C quotation, which each guard reads for itself:
/// a brace expansion (`me{r..r}ge`), a glob (`/opt/bin/g?`, `g@(h)`, zsh's `g(h)`), a positional
/// parameter (`$1$2`, `"$@"`), an array's words (`${a[*]}`), or `xargs`, which takes words from
/// its input.
///
/// Asked of a text whose lines cannot be placed, so what reads as quoted there may not be, and
/// the quoting is not asked. Only a character that builds a word nowhere is left out: a `{`
/// before a blank (a group, a function's body) or in `{}` and `${`, a `[` before a blank or in
/// `[[` (a test), a `?` that is a word of its own, and a paren that opens a group, a substitution,
/// an array or a function's body ([`a_bare_paren_matches`]). The text is asked as written and
/// with its line continuations taken out, as one may stand inside a word (`$\<newline>1`).
pub(crate) fn builds_a_word_unspelled(cmd: &str) -> bool {
    let built = |text: &str| {
        let bytes = text.as_bytes();
        let blank = |b: Option<&u8>| b.is_none_or(u8::is_ascii_whitespace);
        bytes.iter().enumerate().any(|(i, &b)| {
            let before = i.checked_sub(1).map(|at| &bytes[at]);
            let after = bytes.get(i + 1);
            match b {
                b'{' => before != Some(&b'$') && !blank(after) && after != Some(&b'}'),
                b'*' => true,
                b'?' => !blank(before) || !blank(after),
                b'[' => !blank(after) && after != Some(&b'[') && before != Some(&b'['),
                b'(' => matches!(before, Some(b'@' | b'+' | b'!')),
                b'$' => after.is_some_and(|n| n.is_ascii_digit() || *n == b'@'),
                _ => false,
            }
        }) || a_bare_paren_matches(bytes)
    };
    built(cmd)
        || (cmd.contains("\\\n") && built(&cmd.replace("\\\n", "")))
        || prefilter_text(cmd).replace('$', "").contains("xargs")
}

/// Whether a paren in `text` may group part of a zsh pattern (`m(e)rge`, `(m)erge`, `merge(N)`),
/// which zsh reads with no option set and no character before the paren: one glued to the word
/// before it, or to the word after the paren that closes it. A substitution's (`$(`, `<(`), an
/// array's (`=(`), a function's (`f()`) and an escaped one (`\(`) group none.
fn a_bare_paren_matches(text: &[u8]) -> bool {
    let quote = |b: Option<&u8>| matches!(b, Some(b'\'' | b'"'));
    let in_a_word = |b: Option<&u8>| b.is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_');
    // Whether each paren still open stands where a word may start.
    let mut open = Vec::new();
    for (i, &b) in text.iter().enumerate() {
        let back = |n: usize| i.checked_sub(n).map(|at| &text[at]);
        match b {
            b'(' => {
                // A quote after a blank opens a quoted word, so the paren stands first in it.
                let opened = quote(back(1))
                    && back(2).is_none_or(|b| b.is_ascii_whitespace() || matches!(b, b'=' | b'('));
                let first = opened
                    || back(1).is_none_or(|b| {
                        b.is_ascii_whitespace() || matches!(b, b'(' | b';' | b'|' | b'&')
                    });
                let other = matches!(back(1), Some(b'$' | b'<' | b'>' | b'=' | b'\\' | b'`'));
                if !first && !other && text.get(i + 1) != Some(&b')') {
                    return true;
                }
                open.push(first);
            }
            b')' => {
                let next = text.get(i + 1);
                let glued = in_a_word(next)
                    || ((quote(next) || next == Some(&b'\\')) && in_a_word(text.get(i + 2)));
                if open.pop() == Some(true) && glued {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

/// **Whether the shell may build a program's name in `cmd` that no letter in it spells**
/// (#10226): a word of [`builds_a_word_unspelled`], or one holding a parameter, where a program
/// may stand. For a guard that asks only whether a program is built (git), of a text whose lines
/// cannot be placed.
///
/// What is quoted there is in doubt, and so is where a line starts, so the text is read two ways
/// and a program built in either counts (#10548):
///
/// - **split at every blank**, with every `;`, `|`, `&`, paren and line end parting commands,
///   quoted or not, a line end after a backslash too ([`builds_a_program_at_blanks`]);
/// - **as a shell quotes it**, from the start of each line, on over the line's end where a quote,
///   a substitution or a line continuation goes on ([`a_command_as_quoted`]).
///
/// Neither holds all of the other: the first parts a quoted value from the program after it, and a
/// prefix from the program a continuation puts on the next line; the second reads a quote that
/// may be none.
///
/// A program stands first in a command, past its assignments, redirections and keywords, and past
/// a prefix's own words as [`split_env_chdir`] reads them; where that grammar cannot place it, and
/// after a word that hands a shell its text (`eval`, `bash`, `.`), any later word of the command
/// may be one. A backquote and `xargs` anywhere count, and so does find's `-exec`.
pub(crate) fn builds_a_program_unspelled(cmd: &str) -> bool {
    cmd.contains('`')
        || prefilter_text(cmd).replace('$', "").contains("xargs")
        || builds_a_program_at_blanks(cmd)
        || a_command_as_quoted(cmd, |command, _| a_command_builds_a_program(command))
}

/// **Whether a shell in `cmd` may read its script from somewhere else than its words** (#10548):
/// through a pipe (`printf … | sh`), from a file on its input (`sh < f`) or from another program
/// (`bash <(…)`). No word of the text need then spell what it runs. For the release floor, of a
/// text whose lines cannot be placed, read as a shell quotes it ([`a_command_as_quoted`]).
pub(crate) fn hands_a_shell_a_script_unread(cmd: &str) -> bool {
    a_command_as_quoted(cmd, |command, piped| {
        may_run_a_shell(command)
            && (piped
                || command.iter().any(|word| {
                    let from = word.text.trim_start_matches(|c: char| c.is_ascii_digit());
                    from.starts_with('<') && !from.starts_with("<<")
                }))
    })
}

/// [`builds_a_program_unspelled`], of the text split at every blank.
fn builds_a_program_at_blanks(cmd: &str) -> bool {
    let mut command: Vec<Word> = Vec::new();
    let mut word = String::new();
    for c in cmd.chars() {
        // An extglob's `@(`, `+(` and `!(` stay in their word.
        let extglob = c == '(' && word.ends_with(['@', '+', '!']);
        let parts = matches!(c, ';' | '|' | '&' | '(' | ')') && !extglob;
        if c.is_whitespace() || parts {
            if !word.is_empty() {
                command.push(Word::as_written(std::mem::take(&mut word)));
            }
            // Even a newline after a backslash parts them: the backslash may be escaped itself,
            // or stand in a comment, and then the next line starts a command.
            if parts || c == '\n' {
                if a_command_builds_a_program(&command) {
                    return true;
                }
                command.clear();
            }
        } else {
            word.push(c);
        }
    }
    if !word.is_empty() {
        command.push(Word::as_written(word));
    }
    a_command_builds_a_program(&command)
}

/// The most readings [`a_command_as_quoted`] follows over a line's end at once, which
/// keeps it linear in the text. Past them the text is one no reading can place, and it counts.
const MAX_READINGS: usize = 32;

/// What is asked of each command of a [`Reading`]: its words, and whether a pipe feeds it.
type Asked = fn(&[Word], bool) -> bool;

/// Whether `asked` holds of a command of `cmd`, read as a shell quotes it.
///
/// A quote in a comment or a heredoc's body opens nothing, so no one place says how the next line
/// is quoted. Each line is therefore read as the start of a command, and on from every earlier line
/// that ends in an open quote, an open substitution or a line continuation: a line a shell runs is
/// read as it runs it in one of these. Of the readings whose command has a plain program already
/// ([`Reading::has_a_plain_program`]), one is followed, as they read the next line alike.
fn a_command_as_quoted(cmd: &str, asked: Asked) -> bool {
    let chars: Vec<char> = cmd.chars().collect();
    let mut open: Vec<Reading> = Vec::new();
    let mut lines = chars.split(|&c| c == '\n').peekable();
    while let Some(line) = lines.next() {
        let last = lines.peek().is_none();
        let mut goes_on: Vec<Reading> = Vec::new();
        let mut one_is_plain = false;
        let start = Reading::new(asked);
        for mut reading in std::mem::take(&mut open).into_iter().chain([start]) {
            match reading.line(line, last) {
                LineEnd::Holds => return true,
                LineEnd::Ends => {}
                LineEnd::GoesOn => {
                    let plain = reading.has_a_plain_program();
                    if !(plain && one_is_plain) {
                        goes_on.push(reading);
                    }
                    one_is_plain |= plain;
                }
            }
        }
        if goes_on.len() > MAX_READINGS {
            return true;
        }
        open = goes_on;
    }
    false
}

/// A word of a command, as [`a_command_builds_a_program`] reads it.
#[derive(Default)]
struct Word {
    /// Its text: as written, or with its quotes taken out.
    text: String,
    /// Whether the shell builds it from something no letter of it spells.
    built: bool,
    /// Whether what it spells before it is built holds a line end, so that whatever the shell
    /// builds starts with a name that holds one, and no program is called that. A line of a
    /// heredoc's body reads so where its quote pairs with one of a later command.
    holds_a_line_end: bool,
    /// Where its first line end stands.
    line_end: Option<usize>,
    /// Whether a character of it is no redirection's (`2>&1`).
    past_an_operator: bool,
}

impl Word {
    /// A word whose quoting is not known: what may be quoted in it counts as built.
    fn as_written(text: String) -> Self {
        let built = builds_a_name(&text);
        Self {
            text,
            built,
            ..Self::default()
        }
    }

    fn push(&mut self, c: char) {
        if c == '\n' && self.line_end.is_none() {
            self.line_end = Some(self.text.len());
        }
        self.past_an_operator |= !(c.is_ascii_digit() || "<>&|!".contains(c));
        self.text.push(c);
    }

    /// Marks it as built from here on.
    fn builds(&mut self) {
        self.builds_from(self.text.len());
    }

    /// Marks it as built from `at` in its text, or from before that where it is already.
    fn builds_from(&mut self, at: usize) {
        self.holds_a_line_end =
            (self.holds_a_line_end || !self.built) && self.line_end.is_some_and(|end| end < at);
        self.built = true;
    }

    /// Whether the shell may build a program's name of it.
    fn builds_a_program(&self) -> bool {
        self.built && !self.holds_a_line_end
    }

    /// Whether a shell handed this word as a text may build a word of it.
    fn built_in_a_text(&self) -> bool {
        self.built || builds_a_name(&self.text)
    }

    /// The program it names: past its path and its quotes.
    fn program(&self) -> String {
        let bare = self.text.replace(['\'', '"', '\\'], "");
        bare.rsplit('/').next().unwrap_or_default().to_owned()
    }

    /// Whether, as a command's first word, it is its program, and neither built nor one that runs
    /// another.
    fn is_a_plain_program(&self) -> bool {
        let text = self.text.as_str();
        let base = self.program();
        !self.built
            && !is_before_a_program(text)
            && redirection_target(text).is_none()
            && !HANDS_A_SHELL.contains(&base.as_str())
            && !is_wrapper(&base)
            && base != "find"
    }
}

/// How a shell reads the next character: outside quotes, or in one of its three.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Quote {
    Single,
    Double,
    AnsiC,
}

/// What a bracket that is still open holds ([`Reading`]).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Holds {
    /// The commands of the text itself, or of a substitution or an array glued to a word (`$(`,
    /// `<(`, `=(`): the word goes on past the paren.
    Commands,
    /// The commands of a group past a command's first word (`for x (a b)`), or of one inside
    /// another bracket.
    Group,
    /// Part of a word, blanks and all: a pattern's parens (`g(i|x y)t`), which no line end stands
    /// in.
    Pattern,
    /// Nothing: a function's `()`, past which its body is a command of its own.
    Header,
    /// Part of a word: `${…}` or `$[…]` up to this character, in double quotes or not.
    Value { until: char, in_double: bool },
}

/// What is read so far of the text in one bracket ([`Reading`]).
struct Level {
    holds: Holds,
    quote: Option<Quote>,
    /// The words of the command being read, and the one being read.
    command: Vec<Word>,
    word: Word,
    in_word: bool,
    /// Whether the command's program is still to come: each word so far may stand before one.
    leads: bool,
    /// Whether the command's first word is a plain program ([`Word::is_a_plain_program`]): kept,
    /// as each line's end asks it and the word may be as long as the text.
    plain: bool,
    /// Whether a word of the command is one of [`STARTS_A_COMMAND`].
    starts_another: bool,
    /// Where the first bare paren of a zsh pattern stands in the word's text.
    paren: Option<usize>,
    /// Whether a pipe feeds the command.
    piped: bool,
    /// How many `case`s are open, whose patterns each end in a paren that closes nothing.
    cases: usize,
}

impl Level {
    fn new(holds: Holds) -> Self {
        Self {
            holds,
            quote: None,
            command: Vec::new(),
            word: Word::default(),
            in_word: false,
            leads: true,
            plain: false,
            starts_another: false,
            paren: None,
            piped: false,
            cases: 0,
        }
    }

    fn push(&mut self, c: char) {
        self.word.push(c);
        self.in_word = true;
    }

    fn end_word(&mut self) {
        if !std::mem::take(&mut self.in_word) {
            return;
        }
        let mut word = std::mem::take(&mut self.word);
        let paren = self.paren.take();
        if let Some(at) = paren.filter(|&at| a_pattern_may_name_a_program(&word.text, at)) {
            word.builds_from(at);
        }
        // Alone, each is a command and no pattern.
        word.built &= !matches!(word.text.as_str(), "[" | "[[");
        match word.text.as_str() {
            "case" if self.leads => self.cases += 1,
            "esac" if self.leads => self.cases = self.cases.saturating_sub(1),
            _ => {}
        }
        self.leads &= is_before_a_program(&word.text);
        if self.command.is_empty() {
            self.plain = word.is_a_plain_program();
        }
        self.starts_another |= STARTS_A_COMMAND.contains(&word.text.as_str());
        self.command.push(word);
    }

    /// Ends the command being read, and says whether `asked` holds of it.
    fn end_command(&mut self, asked: Asked) -> bool {
        self.end_word();
        self.leads = true;
        self.plain = false;
        self.starts_another = false;
        let command = std::mem::take(&mut self.command);
        let piped = std::mem::take(&mut self.piped);
        asked(&command, piped)
    }
}

/// How a line ends for a [`Reading`] of it.
enum LineEnd {
    /// What is asked holds of a command in it.
    Holds,
    /// Its last command ends with it.
    Ends,
    /// A backslash, a quote, a bracket or a pipe goes on in the next line.
    GoesOn,
}

/// One reading of a text as a shell quotes it, from the start of a line
/// ([`a_command_as_quoted`]).
struct Reading {
    asked: Asked,
    /// The text itself.
    top: Level,
    /// What each bracket still open in it holds, the innermost last.
    nested: Vec<Level>,
}

impl Reading {
    fn new(asked: Asked) -> Self {
        Self {
            asked,
            top: Level::new(Holds::Commands),
            nested: Vec::new(),
        }
    }

    /// Whether it stands between two words of a command, in no quote and no bracket, whose first
    /// word is its program and neither built nor one that runs another. No later word of that
    /// command is asked about, so it reads what follows as any other such reading does.
    fn has_a_plain_program(&self) -> bool {
        let top = &self.top;
        self.nested.is_empty()
            && top.quote.is_none()
            && !top.in_word
            && top.cases == 0
            && !top.starts_another
            && top.plain
    }

    fn level(&mut self) -> &mut Level {
        self.nested.last_mut().unwrap_or(&mut self.top)
    }

    /// Reads on through `line`, which is the text's last or not.
    fn line(&mut self, line: &[char], last: bool) -> LineEnd {
        let asked = self.asked;
        let mut i = 0;
        while let Some(&c) = line.get(i) {
            let next = line.get(i + 1).copied();
            let level = self.level();
            let holds = level.holds;
            match (level.quote, c) {
                (Some(Quote::Single), '\'')
                | (Some(Quote::AnsiC), '\'')
                | (Some(Quote::Double), '"') => level.quote = None,
                (Some(Quote::Single), _) => level.push(c),
                (_, '\\') => {
                    let Some(next) = next else {
                        // At the text's end it joins nothing.
                        if !last && level.quote != Some(Quote::AnsiC) {
                            return LineEnd::GoesOn;
                        }
                        break;
                    };
                    let kept = level.quote == Some(Quote::Double)
                        && !matches!(next, '$' | '`' | '"' | '\\');
                    if kept {
                        level.push(c);
                    }
                    level.push(next);
                    i += 1;
                }
                (Some(Quote::AnsiC), _) => level.push(c),
                (_, '$') => {
                    level.word.builds();
                    level.push(c);
                    let in_double = level.quote.is_some()
                        || matches!(
                            holds,
                            Holds::Value {
                                in_double: true,
                                ..
                            }
                        );
                    let opens = match next {
                        Some('(') => Some(Holds::Commands),
                        Some('{') => Some(Holds::Value {
                            until: '}',
                            in_double,
                        }),
                        Some('[') => Some(Holds::Value {
                            until: ']',
                            in_double,
                        }),
                        _ => None,
                    };
                    if let Some(opens) = opens {
                        self.nested.push(Level::new(opens));
                        i += 1;
                    } else if next == Some('\'') && !in_double {
                        level.quote = Some(Quote::AnsiC);
                        i += 1;
                    }
                }
                (Some(Quote::Double), _) => level.push(c),
                (None, '\'')
                    if !matches!(
                        holds,
                        Holds::Value {
                            in_double: true,
                            ..
                        }
                    ) =>
                {
                    level.quote = Some(Quote::Single);
                    level.in_word = true;
                }
                (None, '"') => {
                    level.quote = Some(Quote::Double);
                    level.in_word = true;
                }
                (None, _) => match holds {
                    Holds::Pattern if c == ')' => {
                        self.nested.pop();
                    }
                    Holds::Header => {
                        self.nested.pop();
                        if self.level().end_command(asked) {
                            return LineEnd::Holds;
                        }
                    }
                    Holds::Value { until, .. } if c == until => {
                        self.nested.pop();
                    }
                    Holds::Pattern | Holds::Value { .. } => {
                        if c == '(' {
                            self.nested.push(Level::new(Holds::Pattern));
                        }
                    }
                    Holds::Commands | Holds::Group => {
                        if c == '#' && !level.in_word {
                            break;
                        }
                        let before = i.checked_sub(1).map(|at| line[at]);
                        if self.in_a_command(c, before, next) {
                            return LineEnd::Holds;
                        }
                    }
                },
            }
            i += 1;
        }
        self.end_line()
    }

    /// Reads `c`, which no quote holds, among a command's words, and says whether it ends a
    /// command of which what is asked holds.
    fn in_a_command(&mut self, c: char, before: Option<char>, next: Option<char>) -> bool {
        let asked = self.asked;
        let nested = !self.nested.is_empty();
        let level = self.level();
        // A redirection's own `&` and `|` (`2>&1`, `&>f`, `>|f`) part nothing.
        let of_a_redirection = match c {
            '&' => matches!(before, Some('<' | '>')) || next == Some('>'),
            '|' => before == Some('>'),
            _ => false,
        };
        if c == ')' {
            level.end_word();
        }
        match c {
            _ if c.is_whitespace() => level.end_word(),
            ';' | '|' | '&' if !of_a_redirection => {
                // `|&` is one pipe.
                let of_a_pipe = c == '&' && before == Some('|') && level.piped;
                let holds = level.end_command(asked);
                level.piped = of_a_pipe || (c == '|' && next != Some('|') && before != Some('|'));
                return holds;
            }
            '(' if level.in_word => {
                let glued = level.word.text.chars().next_back();
                if matches!(glued, Some('<' | '>' | '=')) {
                    level.push(c);
                    self.nested.push(Level::new(Holds::Commands));
                } else if next == Some(')') {
                    self.nested.push(Level::new(Holds::Header));
                } else {
                    if matches!(glued, Some('@' | '+' | '!' | '?' | '*')) {
                        level.word.builds();
                    } else if level.paren.is_none() {
                        level.paren = Some(level.word.text.len());
                    }
                    self.nested.push(Level::new(Holds::Pattern));
                }
            }
            '(' if nested || !level.command.is_empty() => {
                let mut group = Level::new(Holds::Group);
                group.piped = level.piped && level.command.is_empty();
                self.nested.push(group);
            }
            // A group that starts a command: a pipe before it feeds the group's first command.
            '(' => {}
            ')' if nested && level.cases == 0 => {
                let holds = level.end_command(asked);
                let group = level.holds == Holds::Group;
                self.nested.pop();
                let level = self.level();
                if !group {
                    return holds;
                }
                if !level.leads
                    && next.is_some_and(|n| !n.is_whitespace() && !";|&()<>".contains(n))
                {
                    // zsh's `(g)it`: a pattern that starts with its paren.
                    level.paren = Some(0);
                    level.in_word = true;
                    return holds;
                }
                return level.end_command(asked) || holds;
            }
            ')' => return level.end_command(asked),
            _ => {
                // A redirection glued to a word (`timeout>f`) is a word of its own.
                if matches!(c, '<' | '>') && level.word.past_an_operator {
                    level.end_word();
                }
                if matches!(c, '*' | '?' | '[')
                    || (c == '{' && next.is_some_and(|n| !n.is_whitespace() && n != '}'))
                {
                    level.word.builds();
                }
                level.push(c);
            }
        }
        false
    }

    /// Ends the line, which no backslash joins to the next one.
    fn end_line(&mut self) -> LineEnd {
        let asked = self.asked;
        // No line end stands in a pattern's parens, so there is no pattern, nor in a group past a
        // command's first word.
        while self.level().quote.is_none() {
            let holds = self.level().holds;
            match holds {
                Holds::Pattern | Holds::Header => {
                    self.nested.pop();
                    self.level().paren = None;
                }
                Holds::Group if self.nested.len() == 1 => {
                    if self.level().end_command(asked) {
                        return LineEnd::Holds;
                    }
                    self.nested.pop();
                }
                _ => break,
            }
        }
        let nested = !self.nested.is_empty();
        let level = self.level();
        if level.quote.is_some() || matches!(level.holds, Holds::Value { .. }) {
            level.push('\n');
            return LineEnd::GoesOn;
        }
        level.end_word();
        // The program a pipe feeds may stand on the next line.
        if level.piped && level.command.is_empty() {
            return LineEnd::GoesOn;
        }
        if level.end_command(asked) {
            LineEnd::Holds
        } else if nested {
            LineEnd::GoesOn
        } else {
            LineEnd::Ends
        }
    }
}

/// The words that hand a shell a text, or name a program's text for later
/// ([`builds_a_program_unspelled`]): any word after one may be a program.
const HANDS_A_SHELL: [&str; 16] = [
    "sh", "bash", "zsh", "dash", "ksh", "fish", "csh", "tcsh", "eval", "source", ".", "exec", "su",
    "runuser", "alias", "function",
];

/// The words after which a command's program is the next word ([`builds_a_program_unspelled`]).
/// `time` is none: it takes options of its own, and [`is_wrapper`] reads them.
const BEFORE_A_PROGRAM: [&str; 10] = [
    "if", "then", "else", "elif", "do", "while", "until", "!", "{", "coproc",
];

/// The words past which a compound command, or the command after a test, starts inside one
/// command: `coproc X {`, zsh's `} always {` and `if [[ … ]] cmd`.
const STARTS_A_COMMAND: [&str; 3] = ["{", "}", "]]"];

/// Whether `word` may stand in front of a command's program and take no word of its own.
fn is_before_a_program(word: &str) -> bool {
    BEFORE_A_PROGRAM.contains(&word) || is_a_bare_assignment(word)
}

/// Whether zsh may match a program that runs git, or runs another program, with `word`, a pattern
/// whose first bare paren stands at `paren`: it names a path, or what stands before the paren
/// starts such a program's name. `print(x)`, a call in some other language, does neither: it can
/// only match a program that is let through where it is named plainly.
fn a_pattern_may_name_a_program(word: &str, paren: usize) -> bool {
    let starts = word.get(..paren).unwrap_or_default().to_lowercase();
    word.contains('/')
        || ["git", "find", "xargs"]
            .iter()
            .chain(&HANDS_A_SHELL)
            .chain(&WRAPPERS)
            .any(|program| program.starts_with(&starts))
}

/// Whether a word the shell builds may be a program of `command`, the words of one command
/// ([`builds_a_program_unspelled`]): of the command itself, or of one a word of
/// [`STARTS_A_COMMAND`] starts in it; with its redirections, and without them, as one may stand
/// between a prefix's own words.
fn a_command_builds_a_program(command: &[Word]) -> bool {
    let built = |program: &Program| match program {
        Program::AnyOf(words) => words.iter().any(|word| word.built_in_a_text()),
        Program::At(words) => {
            let base = words[0].program();
            let mut text = words[1..].iter();
            let past_exec = base == "find"
                && text.any(|w| matches!(w.text.as_str(), "-exec" | "-execdir" | "-ok" | "-okdir"));
            words[0].builds_a_program()
                || ((past_exec || HANDS_A_SHELL.contains(&base.as_str()))
                    && text.any(|word| word.built_in_a_text()))
        }
    };
    let read = |command: &[&Word]| {
        let bare = past_redirections(command);
        programs_of(command).iter().any(built)
            || (bare.len() < command.len() && programs_of(&bare).iter().any(built))
    };
    let command: Vec<&Word> = command.iter().collect();
    let starts = |word: &&Word| STARTS_A_COMMAND.contains(&word.text.as_str());
    read(&command) || (command.iter().any(starts) && command.split(starts).any(read))
}

/// Whether the program of `command` may be a shell, or a word that hands one a text.
fn may_run_a_shell(command: &[Word]) -> bool {
    let command: Vec<&Word> = command.iter().collect();
    let a_shell = |word: &&Word| HANDS_A_SHELL.contains(&word.program().as_str());
    programs_of(&past_redirections(&command))
        .iter()
        .any(|program| match program {
            Program::At(words) => a_shell(&words[0]),
            Program::AnyOf(words) => words.iter().any(a_shell),
        })
}

/// `command` without its redirections and their targets.
fn past_redirections<'a>(command: &[&'a Word]) -> Vec<&'a Word> {
    let mut target_next = false;
    command
        .iter()
        .copied()
        .filter(|word| {
            let target = redirection_target(&word.text);
            let a_target = std::mem::take(&mut target_next);
            target_next = target == Some("");
            !a_target && target.is_none()
        })
        .collect()
}

/// Where the program of a command may stand ([`programs_of`]).
enum Program<'c, 'w> {
    /// It is the first of these words, and the others are its own.
    At(&'c [&'w Word]),
    /// Any of these may be it.
    AnyOf(&'c [&'w Word]),
}

/// Where the program of `command` may stand: past its assignments, redirections and keywords, and
/// past each prefix's own words ([`builds_a_program_unspelled`]).
///
/// Two words are read both ways, at the command's start and past each prefix. A `time` is a prefix
/// with options, and is also stepped over alone: [`split_env_chdir`] reads on past an `exec` or a
/// `function` behind it, which hand a shell the words after them. In `coproc X {`, bash reads `X`
/// as a name and runs the braces, while zsh has no names there and runs `X`.
fn programs_of<'c, 'w>(command: &'c [&'w Word]) -> Vec<Program<'c, 'w>> {
    let mut programs = Vec::new();
    let mut to_read = vec![(command, 0)];
    // The places read already, by how many words follow them.
    let mut read = Vec::new();
    while let Some((command, depth)) = to_read.pop() {
        for (past_time, past_name) in [(false, false), (true, false), (false, true), (true, true)] {
            let rest = &command[words_before_a_program(command, past_time, past_name)..];
            let Some(program) = rest.first() else {
                continue;
            };
            if read.contains(&(rest.len(), depth)) {
                continue;
            }
            read.push((rest.len(), depth));
            let base = program.program();
            if program.built || HANDS_A_SHELL.contains(&base.as_str()) || !is_wrapper(&base) {
                programs.push(Program::At(rest));
                continue;
            }
            let words: Vec<String> = rest.iter().map(|word| word.text.clone()).collect();
            let it = split_env_chdir(&words);
            let past = rest.len().saturating_sub(it.argv.len());
            let walked = !it.unplaced && !it.too_deep && depth < MAX_PROGRAM_DEPTH;
            if walked && past > 0 && past < rest.len() && words.ends_with(&it.argv) {
                let past = &rest[past..];
                // A built word right after the prefix counts, even where it reads as a redirection.
                if past[0].built {
                    programs.push(Program::At(past));
                }
                to_read.push((past, depth + 1));
            } else {
                programs.push(Program::AnyOf(&rest[1..]));
            }
        }
    }
    programs
}

/// How many words of `command` stand before its program: its assignments, its redirections, each
/// with its target, and its keywords; `time` among them where `past_time`, and the name bash's
/// `coproc` takes where `past_name`.
fn words_before_a_program(command: &[&Word], past_time: bool, past_name: bool) -> usize {
    let mut k = 0;
    while let Some(word) = command.get(k) {
        let text = word.text.as_str();
        k += if is_before_a_program(text) {
            1 + usize::from(past_name && text == "coproc" && names_a_coproc(&command[k..]))
        } else if let Some(target) = redirection_target(text) {
            if target.is_empty() { 2 } else { 1 }
        } else if past_time && text == "time" {
            1
        } else {
            break;
        };
    }
    k.min(command.len())
}

/// Whether `words`, from a `coproc`, name it in bash, before a compound command (`coproc X {`).
fn names_a_coproc(words: &[&Word]) -> bool {
    let compound = |k: usize| {
        words
            .get(k)
            .is_some_and(|word| COPROC_COMPOUND.contains(&word.text.as_str()))
    };
    !compound(1) && compound(2)
}

/// How many prefixes deep [`programs_of`] reads a program; past them, any word may be it.
const MAX_PROGRAM_DEPTH: usize = 8;

/// Whether the shell builds `word` from something no letter of it spells: a parameter, an ANSI-C
/// quotation, or what [`builds_a_word_unspelled`] reads ([`Word::as_written`]). A `[`, `[[` or
/// `{` alone is a command, no pattern.
fn builds_a_name(word: &str) -> bool {
    !matches!(word, "[" | "[[" | "{" | "}")
        && (word.contains(['$', '*', '?', '['])
            || word.contains("@(")
            || word.contains("+(")
            || word.contains("!(")
            || (word.contains('{') && builds_a_word_unspelled(word)))
}

/// Whether `word` is an assignment before a command (`x=1`, `x+=1`, `a[0]=1`).
fn is_a_bare_assignment(word: &str) -> bool {
    word.split_once('=').is_some_and(|(name, _)| {
        let name = name.strip_suffix('+').unwrap_or(name);
        let name = name.split_once('[').map_or(name, |(array, _)| array);
        name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

/// What is glued to the operator of `word`, a redirection (`2>f`, `</dev/null`, `&>`): its target,
/// empty where that is the next word. `None` for any other word.
fn redirection_target(word: &str) -> Option<&str> {
    let op = word
        .trim_start_matches(|c: char| c.is_ascii_digit())
        .trim_start_matches('&');
    op.starts_with(['<', '>'])
        .then(|| op.trim_start_matches(['<', '>', '&', '|', '!']))
}

/// Whether `tok` is a REDIRECTION token — `_REDIRECT_RE.match`.
///
/// It is never the program and never the program's operand, and it may appear anywhere in a
/// simple command, the front included: `< .charter/vaults/x.json cat` prints the vault while
/// token 0 is `<`, so every guard that reads token 0 as the program saw no reader, and the path
/// was not an operand of anything either.
pub fn is_redirect_token(tok: &str) -> bool {
    is_redirection(tok)
}

/// The paths the SHELL opens for reading on behalf of one segment's command —
/// `_redirect_reads`.
///
/// Scanned across the WHOLE segment, not just the front, because a redirection binds to its
/// command from either side: `cat < <vault>` and `< <vault> cat` are the same open, and so is
/// `tee < <vault>`, whose program is in no reader list at all.
pub fn redirect_reads(toks: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for (i, t) in toks.iter().enumerate() {
        // Python's `enumerate(toks[:-1])`: the last token has no successor to be a target.
        if i + 1 >= toks.len() {
            break;
        }
        // Each of [`REDIRECT_READS`] holds a `<`.
        if t.contains('<') && redirect_read_re().is_match(t) {
            out.push(toks[i + 1].clone());
        }
    }
    out
}

/// `(flag name, the value ATTACHED to it)` for one option token — `_flag_name_value`. An empty
/// value means "not attached here"; the caller decides whether the NEXT token is it.
///
/// **The glued SHORT form is read before the long form's `=`.** getopt gives a short option
/// everything glued after it, `=` included, so `-Sfoo=1` packs `foo=1`, while
/// `--split-string=foo=1` splits at its FIRST `=` and packs the same thing. Reading the `=` rule
/// first split the glued form at the packed value's OWN `=`: `env -Sfoo=1 cat <vault>` came back
/// with `1` as the program and printed the vault.
///
/// **What is load-bearing is the DISJOINTNESS, not the order, and that was measured rather than
/// assumed.** A glued short form never starts with `--`, and the `=` rule requires it, so the two
/// arms cannot both match one token: swapping them changes **no answer** over 3,000 fuzz cases
/// and none of the recorded corpus. Dropping the `--` requirement *and* putting the `=` rule
/// first — which is the #547 shape — changes 21. The Python's own comment reads as though the
/// ordering were the repair; the ordering is a consequence, and this is the fact that holds.
pub fn flag_name_value(tok: &str, spellings: &[&str]) -> (String, String) {
    let glued = spellings.iter().find(|f| {
        !f.starts_with("--") && tok.starts_with(**f) && tok.chars().count() > f.chars().count()
    });
    if let Some(f) = glued {
        // `strip_prefix` rather than `tok[f.len()..]`: the `find` above already proved the
        // prefix, and this says so in the type instead of in a comment.
        let rest = tok.strip_prefix(*f).unwrap_or_default();
        return ((*f).to_string(), rest.to_string());
    }
    if tok.starts_with("--")
        && let Some((name, value)) = tok.split_once('=')
    {
        return (name.to_string(), value.to_string());
    }
    (tok.to_string(), String::new())
}

/// What [`wrapper_option`] read out of one of a wrapper's option tokens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WrapperOption {
    /// The flag's name, or `""` when this token named none.
    pub name: String,
    /// The value attached to it, or `""`.
    pub value: String,
    /// The value is the NEXT token.
    pub wants_next: bool,
    /// **The honest half.** `false` means this grammar could not account for the token, so the
    /// next token is NOT reliably the program — a value flag nobody has listed looks exactly
    /// like a flag that takes nothing. Callers that may not miss treat the rest of the segment
    /// as reachable; see [`split_env_chdir`].
    pub placed: bool,
}

/// One of `base`'s option tokens, read — `_wrapper_option`.
///
/// **A short option is its LETTER, not its position in the token.** getopt bundles, so `-iC<dir>`
/// is `-i -C <dir>`; matching a flag by `tok.startswith(flag)` only ever sees a short option
/// written FIRST, and `env -iC.charter/vaults cat x.json` relocated into the vault directory
/// while three other spellings of the same flag were denied.
///
/// So the token is read in this order: the long `--flag=value` form and a value glued to a short
/// flag that is FIRST ([`flag_name_value`]); then, for a single-dash token, the letters are
/// walked — a letter in the value table takes the rest of the token (or the next token when
/// nothing is left), a letter in the no-value table is stepped over, and anything else ENDS the
/// walk UNPLACED rather than being guessed at.
///
/// **A long option needs no branch of its own, and the Python had one it deleted.** `--nonesuch`
/// walks into the loop, whose first character is the second `-`; that is in no wrapper's no-value
/// letters, so the walk ends unplaced on its first step — the same answer an early return gave.
/// Written down as inert here for the same reason it is written down there: a `-` appearing in a
/// no-value table is what would make it start mattering again.
pub fn wrapper_option(base: &str, tok: &str) -> WrapperOption {
    let placed_nothing = |placed: bool| WrapperOption {
        name: String::new(),
        value: String::new(),
        wants_next: false,
        placed,
    };
    if tok == "--" {
        // POSIX end-of-options: placed, and it takes nothing. Not left to the walk below, where
        // it would come back UNPLACED and put the whole rest of the segment into `reads` for a
        // token that means nothing more than "the options stop here".
        return placed_nothing(true);
    }
    if let Some(long) = table(&WRAPPER_NOVALUE_LONG, base) {
        let name = tok.split('=').next().unwrap_or(tok);
        // Only sudo's `--preserve-env` takes an attached list; no other long flag here has a value.
        if long.contains(&name) && (name == tok || (base == "sudo" && name == "--preserve-env")) {
            return placed_nothing(true);
        }
    }
    let mut takes: Vec<&str> = table(&WRAPPER_VALUE_FLAGS, base).unwrap_or(&[]).to_vec();
    if base == "env" {
        takes.extend_from_slice(&SPLIT_STRING_FLAGS);
    }
    let (name, value) = flag_name_value(tok, &takes);
    if !value.is_empty() {
        // `--chdir=<dir>`, `-C<dir>`, `-Sfoo=1`
        return WrapperOption {
            name,
            value,
            wants_next: false,
            placed: true,
        };
    }
    if takes.contains(&name.as_str()) {
        // `-C <dir>`, `--chdir <dir>`
        return WrapperOption {
            name,
            value: String::new(),
            wants_next: true,
            placed: true,
        };
    }
    let novalue = table(&WRAPPER_NOVALUE_LETTERS, base).unwrap_or("");
    let chars: Vec<char> = tok.chars().collect();
    for (j, ch) in chars.iter().enumerate().skip(1) {
        let letter = format!("-{ch}");
        if takes.contains(&letter.as_str()) {
            let attached: String = chars[j + 1..].iter().collect();
            let wants_next = attached.is_empty();
            return WrapperOption {
                name: letter,
                value: attached,
                wants_next,
                placed: true,
            };
        }
        if !novalue.contains(*ch) {
            return placed_nothing(false); // a letter this grammar cannot place
        }
    }
    placed_nothing(true) // every letter placed, none takes a value
}

/// `(git's OWN options, the subcommand and everything after)` — `_git_globals`.
///
/// git stops reading its own globals at the first non-option token, and every option after that
/// belongs to the SUBCOMMAND: `-C` means "change directory" in `git -C <dir> switch neu` and
/// means `--force-create` in `git switch -C neu`. Stripping `-C <value>` from anywhere read the
/// second as the first, and the guard stood aside while git created a branch at the plane root.
///
/// `args` INCLUDES the program, which is dropped here, so the caller can take `rest[0]` as the
/// subcommand rather than as `git`.
pub fn git_globals(args: &[String]) -> (Vec<String>, Vec<String>) {
    // `args[1:]` when there is one, `[]` when there is not — Python's slice, which clamps.
    let argv = args.get(1..).unwrap_or(&[]);
    let mut i = 0usize;
    while i < argv.len() && argv[i].starts_with('-') {
        i += if GIT_VALUE_OPTS.contains(&argv[i].as_str()) {
            2
        } else {
            1
        };
    }
    // Python's slice clamps; `i` can pass the end when the last option wanted a value.
    let cut = i.min(argv.len());
    (argv[..cut].to_vec(), argv[cut..].to_vec())
}

/// What one tokenized segment turns out to be — `_split_env_chdir`'s five-tuple.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Invocation {
    /// The program, or `""` when nothing is left to name one.
    pub prog: String,
    /// The `VAR=value` assignments in front of it, which keep flowing across a wrapper — what
    /// lets the one-credential guard see `env GIT_SSH_COMMAND=/tmp/k git push`.
    pub env: Vec<String>,
    /// The program and its arguments.
    pub argv: Vec<String>,
    /// The directory a wrapper's own chdir flag moves the program to, a relative one joined onto
    /// the one a wrapper around it moved to. RETURNED rather than discarded, because the value is
    /// what makes a later relative operand resolve.
    pub chdir: String,
    /// The files this command OPENS without them being an operand of a reader: a wrapper's own
    /// file flag, the target of an input redirection, and — where the option grammar ran out —
    /// the whole rest of the segment.
    pub reads: Vec<String>,
    /// Where each wrapper the shell runs on the way to [`Self::prog`] starts in [`Self::taken`],
    /// outermost first, at most [`MAX_LAYERS`]: [`Self::layer`] rebuilds its argv. Read by a
    /// guard whose rule may name the wrapper itself (#1286). Read a layer's program with
    /// [`Self::layer_program`], which answers `None` rather than panic on an index past `taken`
    /// (#9591).
    pub layers: Vec<usize>,
    /// Every token taken off the front on the way to the program, in order.
    pub taken: Vec<String>,
    /// More wrappers than [`MAX_LAYERS`] stand in front of the program.
    pub too_deep: bool,
    /// **The prefix could not be walked exactly** (#7423): a wrapper flag that no table lists
    /// (it may take the next word as its value), or a wrapper no table says anything about. The
    /// word read as the program may then be a flag's value, and what runs is another.
    pub unplaced: bool,
}

impl Invocation {
    /// The program of wrapper layer `k`, as written.
    pub fn layer_program(&self, k: usize) -> Option<&str> {
        self.taken.get(*self.layers.get(k)?).map(String::as_str)
    }

    /// The argv wrapper layer `k` was handed: `sudo -u x timeout 5 cat f` has the layers
    /// `sudo -u x timeout 5 cat f` and `timeout 5 cat f`.
    pub fn layer(&self, k: usize) -> Vec<String> {
        let Some(&at) = self.layers.get(k) else {
            return Vec::new();
        };
        self.taken[at..]
            .iter()
            .chain(self.argv.iter())
            .cloned()
            .collect()
    }
}

/// `(program, env-assignment prefixes, argv)` — [`split_env_chdir`] without the directory or the
/// files, for the guards that only name a program.
pub fn split_env(toks: &[String]) -> (String, Vec<String>, Vec<String>) {
    let it = split_env_chdir(toks);
    (it.prog, it.env, it.argv)
}

/// One tokenized segment, with the shell's plumbing off the front — `_split_env_chdir`.
///
/// Strips three things before naming the program: `VAR=value` assignments, REDIRECTIONS, and the
/// wrapper/keyword run. They interleave (`sudo FOO=bar env BAZ=qux cat …`, `2>/dev/null env cat
/// …`), so this is one loop rather than three.
///
/// Deliberately NOT re-parsing `sh -c '<string>'`: that is a documented limit of the guard. A
/// wrapper is a program that runs its own argv; `sh -c` runs a string.
///
/// **A `-…` token is read as an OPTION wherever it stands**, even past the point where the
/// wrapper's own grammar has stopped reading options. `env` is really
/// `option* assignment* utility arg*` — `env FOO=1 -i sh -c …` answers *"env: -i: No such file
/// or directory"* — but modelling that faithfully would deny LESS than the Python does, and it
/// is the wrong direction anyway: reading a stray `-Sbar=2` as one more `-S` unpacks it and
/// keeps scanning rightward for a program, and reading a stray `-i` as a flag steps over a token
/// that cannot be a reader. Neither can hand the guard a program that is not there.
pub fn split_env_chdir(toks: &[String]) -> Invocation {
    place(toks, false).0
}

/// [`split_env_chdir`], and the wrapper whose options the walk was reading when the words ran
/// out, if it was: the next word is read as one of its options, if it is one, or as its operand
/// or the program ([`Open::word`]). `None` where the walk stopped anywhere else, where the last
/// option waits for its value, and where `coproc` on the way may yet read the next word.
pub(crate) fn split_env_chdir_open(toks: &[String]) -> (Invocation, Option<Open>) {
    place(toks, false)
}

/// Where [`split_env_chdir_open`]'s walk ran out of words among a wrapper's options, and what
/// the runners on the way read of one more word there (#9255).
///
/// A runner ([`STRING_RUNNERS`]) reads all the words after it before the walk reads its options:
/// a word the walk leaves out has to be one it reads the same without, or the program it names
/// may change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Open {
    /// The wrapper whose options they are.
    pub(crate) wrapper: String,
    /// The wrapper is a runner, and the words are its options in its own reading too: `Some`
    /// of whether `watch` was told `-x`.
    runner: Option<bool>,
    /// Whether the walk read the options, or the runner stopped it first, reading its stdin
    /// (GNU parallel with neither a command nor inputs): it is the program, whatever they are.
    walked: bool,
    /// A runner on the way hands a shell the words once one of them is not plain.
    plain: bool,
}

impl Open {
    /// [`OptionWord`] of `word` read next. `unplaced` is [`Invocation::unplaced`] of the words
    /// before it.
    pub(crate) fn word(&self, word: &str, unplaced: bool) -> OptionWord {
        let read = self.read(word, unplaced);
        // A runner's template reads the value too, which is left out unseen.
        if self.plain && (read == OptionWord::WithItsValue || !a_plain_word(word)) {
            return OptionWord::Counts;
        }
        read
    }

    /// [`Self::word`], but for a runner's template.
    fn read(&self, word: &str, unplaced: bool) -> OptionWord {
        if let Some(exec) = self.runner {
            if !(word.starts_with('-') && word.chars().count() > 1) {
                return OptionWord::Counts;
            }
            // `watch -x` runs its words as they are, and the first one tells it so.
            if self.wrapper == "watch" && !exec && watch_exec(word) {
                return OptionWord::Counts;
            }
            let opt = wrapper_option(&self.wrapper, word);
            if runs_a_string(&self.wrapper, &opt.name) {
                return OptionWord::Counts;
            }
            if !self.walked {
                return if opt.wants_next {
                    OptionWord::WithItsValue
                } else {
                    OptionWord::Alone
                };
            }
        }
        option_word(&self.wrapper, word, unplaced)
    }
}

/// [`split_env_chdir`] of words whose redirections are already gone (#7423): the caller read
/// them off the lexer's own facts (an operator that was written unquoted, and a descriptor that
/// is glued to it), so a word that looks like an operator is a word here, and is a flag's value
/// where a flag takes one. A `-` is zsh's precommand, and goes.
pub fn split_env_chdir_exact(toks: &[String]) -> Invocation {
    place(toks, true).0
}

/// What one more word does to the walk of [`split_env_chdir_open`], read among `wrapper`'s
/// options. `unplaced` is [`Invocation::unplaced`] of the words before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OptionWord {
    /// It may change the program, the wrappers or how the walk goes on: it is no option, an
    /// option `env` unpacks words from, or the first option the grammar cannot place.
    Counts,
    /// An option taken alone, that changes nothing but where the program runs, the files it
    /// may open and the words taken: the walk goes on reading `wrapper`'s options.
    Alone,
    /// The same, and it takes the next word, whatever it is, as its value.
    WithItsValue,
}

/// [`OptionWord`] of `word`, as the walk's loop over `wrapper`'s options reads it.
pub(crate) fn option_word(wrapper: &str, word: &str, unplaced: bool) -> OptionWord {
    if !(word.starts_with('-') && word.chars().count() > 1) {
        return OptionWord::Counts;
    }
    let opt = wrapper_option(wrapper, word);
    if !opt.placed {
        // The walk marks the segment unplaced, which more words never undo.
        return if unplaced {
            OptionWord::Alone
        } else {
            OptionWord::Counts
        };
    }
    if wrapper == "env" && SPLIT_STRING_FLAGS.contains(&opt.name.as_str()) {
        return OptionWord::Counts;
    }
    if opt.wants_next {
        OptionWord::WithItsValue
    } else {
        OptionWord::Alone
    }
}

/// Wrappers that take no flag at all, so none of [`WRAPPER_VALUE_FLAGS`] and
/// [`WRAPPER_NOVALUE_LETTERS`] has a row for them and nothing is unplaced by their silence.
const FLAGLESS_WRAPPERS: [&str; 4] = ["builtin", "nohup", "noglob", "nocorrect"];

/// Whether some table says what a wrapper's words are.
fn has_a_grammar(base: &str) -> bool {
    FLAGLESS_WRAPPERS.contains(&base)
        || table(&WRAPPER_VALUE_FLAGS, base).is_some()
        || table(&WRAPPER_NOVALUE_LETTERS, base).is_some()
        || table(&WRAPPER_LEADING_OPERANDS, base).is_some()
}

/// What words added after the ones [`split_env_chdir`] placed can do to the program and the
/// wrappers it named.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum MoreWords {
    MayChangeIt,
    ChangeNothing,
    /// A `--` among them would: a `secret exec` whose command was placed without one, since the
    /// CLI runs what follows its first `--` whatever came before it.
    ChangeNothingBeforeDashes,
}

/// [`MoreWords`] for `it`. The last word of the ones placed may be a word cut short.
///
/// The walk reads from the front and stops at the program, so a program once named stays named.
/// The exceptions are the walks that look past the word they stop at: a descriptor looks for its
/// redirection, `coproc`'s name for a compound's opening word, [`string_run`] reads all of a runner's words, an array's `(` looks for its `)`,
/// and `secret exec` is told by the words after the CLI's name and then looks for its command.
pub(crate) fn more_words(it: &Invocation) -> MoreWords {
    if it.argv.is_empty()
        || it.too_deep
        || (it.unplaced && it.prog == "(")
        // A descriptor whose next word may yet be its redirection, or be cut short. With a whole
        // word after it that is none, it stays the program (#9194).
        || (is_descriptor(&it.prog) && it.argv.len() < 3)
        // `coproc NAME` alone: a compound's opening word after it makes the name no program.
        || (it.argv.len() < 2 && it.taken.last().is_some_and(|w| w == "coproc"))
    {
        return MoreWords::MayChangeIt;
    }
    // A runner read through to its program was one on the words it had then: `watch` and
    // `parallel` hand a shell their words once one is not plain.
    let read_through = (0..it.layers.len()).any(|k| {
        it.layer_program(k)
            .is_some_and(|p| matches!(base_lower(p).as_str(), "watch" | "parallel"))
    });
    if read_through {
        return MoreWords::MayChangeIt;
    }
    let base = base_lower(&it.prog);
    if STRING_RUNNERS.contains(&base.as_str()) && string_run(&base, &it.argv) == Runs::ItsStdin {
        return MoreWords::MayChangeIt;
    }
    if crate::cliname::is_installed(&base) {
        let front: VecDeque<String> = it.argv.iter().take(4).cloned().collect();
        // The words that would make it `secret exec` may be the next ones, and a `secret exec`
        // with no command yet takes the next word that is none of its options as one (#9599).
        if it.argv.len() < 4 || secret_exec_verb(&front).is_some() {
            return MoreWords::MayChangeIt;
        }
    }
    // A `secret exec` on the way that placed its command without a `--`: a later `--` would
    // make what follows it the command.
    if (0..it.layers.len()).any(|k| secret_exec_placed_without_dashes(it, k)) {
        return MoreWords::ChangeNothingBeforeDashes;
    }
    MoreWords::ChangeNothing
}

fn place(toks: &[String], exact: bool) -> (Invocation, Option<Open>) {
    let mut env: Vec<String> = Vec::new();
    let mut chdir = String::new();
    let mut unplaced = false;
    // Computed on the ORIGINAL tokens, before anything is popped: a redirection binds to its
    // command from either side, so the whole segment is the scan.
    let mut reads: Vec<String> = if exact {
        Vec::new()
    } else {
        redirect_reads(toks)
    };
    let mut toks: VecDeque<String> = toks.iter().cloned().collect();
    let mut layers: Vec<usize> = Vec::new();
    let mut taken: Vec<String> = Vec::new();
    let mut too_deep = false;
    // How many of the last words of `toks` are in `reads` already ([`read_the_rest`]).
    let mut covered = 0usize;
    // [`split_env_chdir_open`]'s wrapper.
    let mut open: Option<Open> = None;
    // A wrapper on the way reads the words after it before its options are walked: `coproc`
    // looks at its next two, and a string runner at all of them. Where one more word may change
    // what it read, no wrapper is open behind it (#9255).
    let mut read_ahead = false;
    // A runner on the way reads its words as a template, which a word that is not plain makes
    // a string it hands a shell.
    let mut plain = false;

    // The front word is borrowed, not copied: each arm below is done with it before it takes a
    // word off the front (#8790).
    while let Some(front) = toks.front().map(String::as_str) {
        if exact && front == "-" {
            take(&mut toks, &mut taken); // zsh's precommand: the word after it is the command
            continue;
        }
        if !exact && is_redirection(front) {
            // A redirection in FRONT of the command — `< <vault> cat`, `2>/dev/null env …`.
            // Neither it nor its target is the program; the target is already in `reads`.
            take(&mut toks, &mut taken);
            take(&mut toks, &mut taken);
            continue;
        }
        if !exact && is_descriptor(front) && toks.get(1).is_some_and(|op| is_redirection(op)) {
            // A descriptor in front of its redirection (#8724): the lexer gives the `2` of
            // `2>/dev/null cat <vault>` and the `{fd}` of `{fd}>x cat <vault>` as words of their
            // own, and neither is the program. With a blank between them (`2 >f cat`) the shell
            // runs `2`: read as the redirection's too, a program that is no program is not
            // what a guard is shown.
            take(&mut toks, &mut taken);
            continue;
        }
        if is_env_assignment(front) || is_element_assignment(front) {
            let no_value = front.ends_with('=');
            env.push(take(&mut toks, &mut taken).expect("the front was just read"));
            if !exact && no_value && toks.front().is_some_and(|t| t == "(") {
                // An array's assignment (`x=( 1 2 ) cat <vault>`): the lexer gives its
                // parentheses as words, and the words between them are its values (#8723 round
                // 2). With no `)` the rest is no command the guard can place.
                match toks.iter().position(|t| t == ")") {
                    Some(close) => {
                        for _ in 0..=close {
                            take(&mut toks, &mut taken);
                        }
                    }
                    None => {
                        unplaced = true;
                        reads.extend(toks.iter().cloned());
                        break;
                    }
                }
            }
            continue;
        }
        let base = base_lower(front);
        if crate::cliname::is_installed(&base)
            && let Some(verb) = secret_exec_verb(&toks)
        {
            // `charter secret exec <vault> [options] [--] <command>` RUNS `<command>`, with a
            // vault's credential in its environment: it is a wrapper exactly as `env` is, and
            // `charter secret exec devops -- cat .charter/vaults/devops.json` is a `cat` of the
            // vault whose output redaction masks only the values that call resolved. The `--` is
            // optional (#9599): the CLI takes the first word after the vault that is none of its
            // options as the command, so the guard does too ([`secret_exec_command`]).
            match secret_exec_command(&toks, verb) {
                Some(at) => {
                    record_layer(&mut layers, &mut too_deep, taken.len());
                    taken.extend(toks.drain(..at));
                    // `secret exec` drops one more leading `--` from the command it runs, so
                    // `… -- -- cat <vault>` runs `cat`; the guard has to see the same program.
                    if toks.front().is_some_and(|t| t == "--") {
                        take(&mut toks, &mut taken);
                    }
                    continue;
                }
                // No command: it runs nothing, and its words are reported as files it may open.
                None => {
                    reads.extend(toks.iter().skip(verb).cloned());
                    break;
                }
            }
        }
        if !SHELL_KEYWORDS.contains(&front) && !WRAPPERS.contains(&base.as_str()) {
            break;
        }
        // `coproc` looks at its next two words, and a word after them is no word it reads.
        read_ahead |= front == "coproc" && toks.len() < 3;
        // The runner's own reading ended among its options: one more word is one of them.
        let mut own: Option<bool> = None;
        if front == "coproc"
            && toks.get(1).is_some_and(|name| is_shell_name(name))
            && toks
                .get(2)
                .is_some_and(|w| COPROC_COMPOUND.contains(&w.as_str()))
        {
            // `coproc NAME { …; }`: the name is the coprocess's, and the braces are what runs.
            // `coproc` goes here, and its name with it below.
            take(&mut toks, &mut taken);
        }
        if STRING_RUNNERS.contains(&base.as_str()) {
            let (runs, end) = string_read(&base, toks.make_contiguous());
            match end {
                RunnerEnd::Options { exec, starved } => {
                    read_ahead |= starved;
                    own = Some(exec);
                }
                RunnerEnd::Template => plain = true,
                RunnerEnd::Beyond => {}
            }
            match runs {
                Runs::TheProgram => {}
                Runs::Files(files) => {
                    // No program on the line: the files it runs commands from are what it opens.
                    reads.extend(files);
                    break;
                }
                // Each line of its stdin is a script: it is the program, and every word after
                // it is one of its options, which one more option leaves so.
                Runs::ItsStdin => {
                    if !read_ahead && own.is_some() {
                        open = Some(Open {
                            wrapper: base,
                            runner: own,
                            walked: false,
                            plain,
                        });
                    }
                    break;
                }
                // It hands a shell a string, which is its script ([`shell_scripts_of`]): the
                // program is the wrapper itself, as it is for `eval`.
                Runs::AString(_) => break,
            }
        }
        if WRAPPERS.contains(&base.as_str()) {
            record_layer(&mut layers, &mut too_deep, taken.len());
            unplaced |= !has_a_grammar(&base);
        }
        take(&mut toks, &mut taken);
        let mut leading = table(&WRAPPER_LEADING_OPERANDS, base.as_str()).unwrap_or(0);
        // The last option read waits for a value the words do not hold.
        let mut starved = false;
        while let Some(nxt) = toks.front().cloned() {
            starved = false;
            if base == "env" && nxt == "-" {
                // `env -` is `env -i` (#8738 round 3): the program is the word after it.
                take(&mut toks, &mut taken);
                continue;
            }
            if nxt.starts_with('-') && nxt.chars().count() > 1 {
                take(&mut toks, &mut taken);
                // ONE reading of the flag, giving both its NAME and its VALUE: the name decides
                // whether the next token is the program, the value is where a chdir flag
                // relocates to. Two readings is how the value came to be lost.
                let opt = wrapper_option(&base, &nxt);
                starved = opt.wants_next && toks.is_empty();
                let mut value = opt.value;
                if opt.wants_next
                    && let Some(v) = take(&mut toks, &mut taken)
                {
                    value = v;
                    if nxt != opt.name {
                        // A value taken from the next token because a letter INSIDE a bundle
                        // asked for it (`env -iC <dir>`, which really does chdir). That token is
                        // the program if this grammar is wrong about the letter's arity, so the
                        // rest of the segment is reported as reachable.
                        read_the_rest(&mut reads, &toks, &mut covered);
                    }
                }
                if !opt.placed {
                    unplaced = true;
                    // An option this wrapper's grammar could not account for. The token after it
                    // is NOT reliably the program — a value flag nobody listed is
                    // indistinguishable from one that takes nothing, which is how
                    // `env -P /bin cat <vault>` named `/bin` as the program and printed the
                    // vault. So the guard stops trusting the program and reports the rest of the
                    // segment as files this command may open. This is what keeps a SHORT table a
                    // false negative instead of a bypass.
                    read_the_rest(&mut reads, &toks, &mut covered);
                    continue;
                }
                if base == "env" && SPLIT_STRING_FLAGS.contains(&opt.name.as_str()) {
                    // `env -S 'cat <vault>'` packs a whole command into one token, and `env -iS…`
                    // packs it behind a bundled `-i`. Treated as tokens rather than skipped,
                    // because skipping leaves an empty argv and the guard sees no program at all.
                    // `env` reads a backslash-underscore as a separator and expands a braced
                    // variable itself: the first is split as it does, and the second cannot
                    // be read here, so it is unplaced (#7423).
                    unplaced |= value.contains("${");
                    let value = value.replace("\\_", " ");
                    let unpacked = shellseg::posix_split(&value)
                        .unwrap_or_else(|_| shellseg::py_split(&value));
                    // The words go in front: only the ones behind them were read already.
                    covered = covered.min(toks.len());
                    // Pushed onto the front from the last word back, each in constant time: put
                    // in place one by one, each moved the words after it, so a long packed
                    // string before a long tail cost their product (#9258).
                    for word in unpacked.into_iter().rev() {
                        toks.push_front(word);
                    }
                    continue;
                }
                if !value.is_empty() {
                    if table(&WRAPPER_CHDIR_FLAGS, base.as_str())
                        .unwrap_or(&[])
                        .contains(&opt.name.as_str())
                    {
                        // A wrapper inside a wrapper runs from the first one's directory, so a
                        // relative one is joined on (#8742 round 2: `env -C a env -C b cat f`
                        // runs in `a/b`). Pushed onto the same string, so a run of them costs
                        // its length.
                        if chdir.is_empty() || value.starts_with('/') {
                            chdir = value.clone();
                        } else {
                            if !chdir.ends_with('/') {
                                chdir.push('/');
                            }
                            chdir.push_str(&value);
                        }
                    }
                    if table(&WRAPPER_READ_FLAGS, base.as_str())
                        .unwrap_or(&[])
                        .contains(&opt.name.as_str())
                    {
                        reads.push(value);
                    }
                }
                continue;
            }
            if WRAPPER_ASSIGN_OPERANDS.contains(&base.as_str()) && nxt.contains('=') {
                // THIS wrapper's rule for what an assignment is, not the shell's.
                env.push(take(&mut toks, &mut taken).expect("the front was just read"));
                continue;
            }
            if leading > 0 {
                leading -= 1;
                if (base == "timeout" || base == "gtimeout") && !duration_re().is_match(&nxt) {
                    // Not a duration spelling the guard knows: the word is taken as the duration
                    // all the same, and what follows stays reported as files this may open.
                    read_the_rest(&mut reads, &toks, &mut covered);
                }
                take(&mut toks, &mut taken); // the wrapper's own operand, not the program
                continue;
            }
            break;
        }
        if toks.is_empty() && !starved && !read_ahead {
            open = Some(Open {
                wrapper: base,
                runner: own,
                walked: true,
                plain,
            });
        } else if own.is_some() {
            // The runner read all the words as its options and the walk did not: no reading of
            // one more word is trusted past here.
            read_ahead = true;
        }
    }
    let argv = Vec::from(toks);
    let it = Invocation {
        prog: argv.first().cloned().unwrap_or_default(),
        env,
        argv,
        chdir,
        reads,
        layers,
        taken,
        too_deep,
        unplaced,
    };
    (it, open)
}

/// Report the rest of the segment as files the command may open, once (#9240).
///
/// Each option a wrapper's grammar cannot place reports the rest, and the rest only shortens
/// from the front, so a later rest is the tail of an earlier one: `covered` counts the last
/// words of `toks` already in `reads`, and only the words in front of them are added. Each
/// word goes in once where it went in many times, and the first place of each is where it
/// was: a guard that reads `reads` in order meets the same word first. A run of such options
/// cost the square of their number before.
fn read_the_rest(reads: &mut Vec<String>, toks: &VecDeque<String>, covered: &mut usize) {
    let fresh = toks.len().saturating_sub(*covered);
    reads.extend(toks.iter().take(fresh).cloned());
    *covered = (*covered).max(toks.len());
}

/// The front token, kept in `taken` too: what [`Invocation::layer`] rebuilds a wrapper's argv
/// from, so a layer costs an index rather than a copy of the rest of the segment (#1286).
fn take(toks: &mut VecDeque<String>, taken: &mut Vec<String>) -> Option<String> {
    let front = toks.pop_front()?;
    taken.push(front.clone());
    Some(front)
}

/// The most wrapper layers one segment is read through; past it [`Invocation::too_deep`]. The
/// same cap [`crate::guardcaps`] applies to the whole line before any guard reads it.
pub const MAX_LAYERS: usize = crate::guardcaps::MAX_LAYERS;

/// Record a wrapper layer starting at `at` in the taken tokens, or mark the segment too deep.
fn record_layer(layers: &mut Vec<usize>, too_deep: &mut bool, at: usize) {
    if layers.len() < MAX_LAYERS {
        layers.push(at);
    } else {
        *too_deep = true;
    }
}

/// How many tokens `charter secret exec` / `charter persona secret exec` occupies at the front
/// of `toks` (the program included), or `None` when the segment is some other charter command.
fn secret_exec_verb(toks: &VecDeque<String>) -> Option<usize> {
    let words: Vec<&str> = toks.iter().take(4).map(String::as_str).collect();
    match words.as_slice() {
        [_, "secret", "exec", ..] => Some(3),
        [_, "persona", "secret", "exec", ..] => Some(4),
        _ => None,
    }
}

/// How many of `words` the CLI's `secret exec` verb occupies at their front, the program
/// included ([`secret_exec_verb`]), or `None` where they are some other command.
pub(crate) fn secret_exec_verb_len(words: &[String]) -> Option<usize> {
    let front: VecDeque<String> = words.iter().take(4).cloned().collect();
    secret_exec_verb(&front)
}

/// Whether `it`'s program is the CLI's `secret exec` naming no command: it runs nothing as
/// written, but a word put after it (`xargs` appends its input) becomes its command.
pub(crate) fn is_a_secret_exec_with_no_command(it: &Invocation) -> bool {
    let front: VecDeque<String> = it.argv.iter().take(4).cloned().collect();
    crate::cliname::is_installed(&base_lower(&it.prog)) && secret_exec_verb(&front).is_some()
}

/// Whether layer `k` of `it` is a `secret exec` whose command was placed with no `--` taken.
pub(crate) fn secret_exec_placed_without_dashes(it: &Invocation, k: usize) -> bool {
    let Some(&start) = it.layers.get(k) else {
        return false;
    };
    let end = it.layers.get(k + 1).copied().unwrap_or(it.taken.len());
    let Some(words) = it.taken.get(start..end.max(start)) else {
        return false;
    };
    let Some(cli) = words.first() else {
        return false;
    };
    if !crate::cliname::is_installed(&base_lower(cli)) {
        return false;
    }
    let front: VecDeque<String> = words.iter().take(4).cloned().collect();
    secret_exec_verb(&front).is_some() && !words.iter().any(|w| w == "--")
}

/// The options of `secret exec` that take a value (`--env NAME=key`, `--env=NAME=key`), the
/// persona form's `--persona` among them.
const SECRET_EXEC_VALUE_OPTIONS: [&str; 5] =
    ["--env", "--file", "--dotenv", "--argv0", "--persona"];

/// The options of `secret exec` that take none.
const SECRET_EXEC_FLAGS: [&str; 4] = ["--stream", "--exec", "--help", "-h"];

/// Where, in `toks`, the command a `secret exec` whose verb ends at `verb` runs starts, as the
/// CLI's parser reads it: `None` when it names none, and runs nothing.
///
/// The CLI peels everything after the FIRST `--` off before its parser runs, and runs that in
/// place of whatever the parser took as the command (`split_exec`): so wherever a `--` falls
/// after the verb, the command starts after it (a further leading `--` is dropped by the caller),
/// and `None` when nothing follows. Only a line with no `--` at all is walked as the parser reads
/// it (#9599): `secret exec` takes a vault first and `persona secret exec` none, then its options,
/// and the first word that is neither an option, an option's value nor the vault starts the
/// command. An option the CLI does not know makes it refuse such a line, which then runs nothing.
fn secret_exec_command(toks: &VecDeque<String>, verb: usize) -> Option<usize> {
    if let Some(dashes) = toks.iter().skip(verb).position(|t| t == "--") {
        let at = verb + dashes + 1;
        let skip = usize::from(toks.get(at).is_some_and(|t| t == "--"));
        return (at + skip < toks.len()).then_some(at);
    }
    let mut vault_to_come = verb == 3;
    let mut at = verb;
    while let Some(word) = toks.get(at) {
        if word.len() > 1 && word.starts_with('-') {
            let name = word.split_once('=').map_or(word.as_str(), |(name, _)| name);
            if SECRET_EXEC_VALUE_OPTIONS.contains(&name) {
                at += 1 + usize::from(name == word);
            } else if SECRET_EXEC_FLAGS.contains(&word.as_str()) {
                at += 1;
            } else {
                return None;
            }
            continue;
        }
        if vault_to_come {
            vault_to_come = false;
            at += 1;
            continue;
        }
        return Some(at);
    }
    None
}

/// The shell builtins that EXPORT — `_EXPORT_BUILTINS`. `declare` and `typeset` are `export`
/// spelled two other ways, and they bundle their `x` (`declare -gx`).
const EXPORT_BUILTINS: [&str; 3] = ["export", "declare", "typeset"];

/// For each segment, the `VAR=value` assignments an EARLIER segment of the same command line has
/// exported into the environment that segment will run in — `_exported_env`.
///
/// **The property is "what this command line has set for its later segments", and the spelling
/// that stood in for it was "an assignment attached to the invocation" (#496).** [`split_env`]
/// hands a guard the prefix on the command itself, so `GIT_DIR=<plane>/.git git checkout feature`
/// was refused — and `export GIT_DIR=<plane>/.git && git checkout feature`, the same variable
/// reaching the same git for the same reason, was allowed. Verified end to end against git
/// 2.50.1. The one-credential guard ([`crate::credguard`]) had the identical gap on
/// `export GIT_SSH_COMMAND=…`, found by sweeping the shape rather than by a report, and is wired
/// to the same answer.
///
/// Parallel to `segments` rather than folded into the caller's walk, because two guards ask it
/// and a second hand-written copy would grow its own blind spots.
///
/// **The shapes modelled, each because a shell really does it** (checked against bash 5 and zsh,
/// which agree):
///
/// * `export NAME=VALUE` — and `declare -x` / `typeset -x`.
/// * `NAME=VALUE` as a segment of its own, then `export NAME`. A bare assignment segment sets a
///   SHELL variable and exports nothing — `FOO=1; <child>` really does leave `FOO` unset in the
///   child — so it is tracked but not exported until something exports it.
/// * `set -a` (`set -o allexport`), after which a bare assignment segment IS exported.
///
/// **This environment only ever GROWS.** `unset`, `export -n` and a subshell that ends are not
/// modelled: forgetting a variable is the fail-OPEN direction, and a list that gets shorter as
/// the command line gets longer is a bypass by construction. The cost is refusing
/// `export GIT_DIR=x && unset GIT_DIR && git checkout feature`, which nobody types by accident.
///
/// **The honest boundary is `cd`'s.** A `$(…)`, a sourced file, a `~/.bashrc` and a variable
/// already in the session's environment before the hook ran are all outside it — the
/// `PreToolUse` payload carries the command and the cwd, not the environment the command will
/// inherit. Stated limits, not gaps.
pub fn exported_env(segments: &[Vec<String>]) -> Vec<Vec<String>> {
    let shared = exported_env_shared(segments);
    (0..segments.len())
        .map(|i| shared.before(i).to_vec())
        .collect()
}

/// [`exported_env`] without a copy per segment: the list only ever grows, so every segment's
/// environment is a PREFIX of one list, and a line of many exports costs what it is long
/// rather than its square — a guard that timed out on a long line would let it through.
pub struct ExportedEnv {
    all: Vec<String>,
    upto: Vec<usize>,
}

impl ExportedEnv {
    /// What earlier segments exported, as segment `i` inherits it.
    pub fn before(&self, i: usize) -> &[String] {
        &self.all[..self.upto.get(i).copied().unwrap_or(self.all.len())]
    }
}

/// Whether the segment `toks` runs one of the builtins that export ([`EXPORT_BUILTINS`]), past
/// the shell's keywords. `declare` and `typeset` count without their `x`, so a caller reading
/// what they export reads more, never less.
pub(crate) fn exports(toks: &[String]) -> bool {
    toks.iter()
        .find(|t| !SHELL_KEYWORDS.contains(&t.as_str()))
        .is_some_and(|first| EXPORT_BUILTINS.contains(&base_lower(first).as_str()))
}

/// Whether the segment `toks` turns on `set -a` (`set -ax`, `set -o allexport`), past the
/// shell's keywords: from there on the shell exports every bare assignment it makes. The
/// LETTER, not the token, for the reason `wrapper_option` walks letters: `-ax` is `-a -x`.
pub(crate) fn sets_allexport(toks: &[String]) -> bool {
    let mut rest = toks
        .iter()
        .skip_while(|t| SHELL_KEYWORDS.contains(&t.as_str()));
    rest.next().is_some_and(|first| base_lower(first) == "set")
        && rest.any(|a| {
            (a.starts_with('-') && !a.starts_with("--") && a[1..].contains('a')) || a == "allexport"
        })
}

/// [`exported_env`]'s answer, shared — see [`ExportedEnv`].
pub fn exported_env_shared(segments: &[Vec<String>]) -> ExportedEnv {
    let mut upto: Vec<usize> = Vec::with_capacity(segments.len());
    let mut exported: Vec<String> = Vec::new();
    // Python's `dict[str, str]`: last write wins, and the value is the whole `NAME=VALUE` token.
    let mut shell_vars: HashMap<String, String> = HashMap::new();
    let mut allexport = false;
    for toks in segments {
        upto.push(exported.len());
        let mut i = 0;
        while i < toks.len() && SHELL_KEYWORDS.contains(&toks[i].as_str()) {
            i += 1;
        }
        let rest = &toks[i..];
        let Some(first) = rest.first() else { continue };
        let prog = base_lower(first);
        let args = &rest[1..];
        if prog == "set" {
            allexport |= sets_allexport(toks);
            continue;
        }
        if EXPORT_BUILTINS.contains(&prog.as_str()) {
            if prog != "export"
                && !args
                    .iter()
                    .any(|a| a.starts_with('-') && !a.starts_with("--") && a[1..].contains('x'))
            {
                // `declare FOO=1` without `-x` is a shell variable, not an export.
                for a in args {
                    if is_env_assignment(a) {
                        shell_vars.insert(assignment_name(a), a.clone());
                    }
                }
                continue;
            }
            // No `starts_with('-')` skip here, and that is deliberate rather than an oversight:
            // every key of `shell_vars` came from [`is_env_assignment`], so each is a shell
            // identifier and none starts with `-`. A flag token can therefore neither be recorded
            // by the first arm nor found by the second. The Python deleted that skip and pins the
            // reason with a test, since an unpinned reason is how dead code comes back to life.
            for a in args {
                if is_env_assignment(a) {
                    shell_vars.insert(assignment_name(a), a.clone());
                    exported.push(a.clone());
                } else if let Some(v) = shell_vars.get(a) {
                    exported.push(v.clone()); // `FOO=1; export FOO`
                }
            }
            continue;
        }
        if rest.iter().all(|t| is_env_assignment(t)) {
            // A segment that is NOTHING but assignments: a shell variable each, exported only
            // under `set -a`.
            for t in rest {
                shell_vars.insert(assignment_name(t), t.clone());
                if allexport {
                    exported.push(t.clone());
                }
            }
        }
    }
    ExportedEnv {
        all: exported,
        upto,
    }
}

/// `tok.split("=", 1)[0]` for a token [`is_env_assignment`] has already accepted.
fn assignment_name(tok: &str) -> String {
    match tok.split_once('=') {
        Some((name, _)) => name.to_string(),
        None => tok.to_string(),
    }
}

// ----------------------------------------------------------------------------------------
// a string a shell runs
// ----------------------------------------------------------------------------------------

/// The programs that run a STRING as shell: `eval` runs its words, and these run `-c`'s.
/// `_STRING_SHELLS`, as the Python recorded it; [`OWN_STRING_SHELLS`] adds charter's own.
pub const STRING_SHELLS: [&str; 5] = ["sh", "bash", "zsh", "dash", "ksh"];

/// The shells beside [`STRING_SHELLS`] that run a string they are handed, charter's own
/// (#1325): busybox's two, `ash` and `hush`; the ksh family by each name it ships under; `rbash`,
/// which is bash; `yash` and `posh`; the csh family; and `fish`. Each runs `-c`'s string, and
/// a script from its stdin when it names none. yash also spells `-c` out (`--cmdline`, read
/// in [`shell_options`]); fish takes the string as `-c`'s value and has an init command too,
/// read in [`fish_options`]. The strings of fish and the csh family are read as sh reads a
/// line: their simple commands, lists and pipelines are spelt the same, and fish's keywords
/// are read past first ([`as_sh_reads_fish`]).
pub(crate) const OWN_STRING_SHELLS: [&str; 13] = [
    "ash", "hush", "mksh", "lksh", "oksh", "loksh", "pdksh", "rbash", "yash", "posh", "csh",
    "tcsh", "fish",
];

/// True when `prog` names one of [`STRING_SHELLS`] or [`OWN_STRING_SHELLS`], however it is
/// spelled or cased.
pub(crate) fn is_string_shell(prog: &str) -> bool {
    let base = base_lower(prog);
    STRING_SHELLS.contains(&base.as_str()) || OWN_STRING_SHELLS.contains(&base.as_str())
}

/// The text a segment hands a shell to run — `eval`'s words, or the script of a shell's `-c`,
/// alone or in a cluster such as `-lc` — or `None`. `_shell_string`.
///
/// **The shell's name is folded and `eval` is not**, because only one of them is a file. On a
/// filesystem that folds case (APFS, NTFS) `BASH -c '…'` runs `/bin/bash`, so a shell named in
/// capitals runs its string as surely as one in lower case; the frozen Python compared the name
/// as written and let it through. `eval` is a shell BUILTIN with no file behind it (none on
/// macOS, and none in a Linux `PATH`), so `EVAL '…'` is "command not found" and runs nothing —
/// the same reasoning that leaves `CD` unfolded in [`crate::planeroot`].
///
/// **The script is the first operand after the options**, as the shells read it: options and
/// `--` may stand between `-c` and the script, and `-o`/`-O` take a value (#866). The frozen
/// Python took the word straight after `-c`.
pub fn shell_string(toks: &[String]) -> Option<String> {
    shell_scripts(toks).into_iter().next()
}

/// Every script a segment could hand a shell: [`shell_string`]'s, and another where a long
/// option this reader does not know is taken to consume the next word. A shell's long options
/// differ by shell and by version, so both readings are kept and a guard asks of each.
pub fn shell_scripts(toks: &[String]) -> Vec<String> {
    let (prog, _env, argv) = split_env(toks);
    shell_scripts_of(&prog, &argv)
}

/// [`shell_scripts`] of a segment already read by [`split_env`]: its program and argv. For a
/// reader that has split the segment for its own reasons and need not split it again (#1355).
pub fn shell_scripts_of(prog: &str, argv: &[String]) -> Vec<String> {
    if basename(prog) == "eval" {
        // bash and zsh take a leading `--` as the end of `eval`'s options (#9236).
        let script = argv.iter().skip(1);
        let script = script.skip(usize::from(argv.get(1).is_some_and(|w| w == "--")));
        return vec![script.cloned().collect::<Vec<_>>().join(" ")];
    }
    let base = base_lower(prog);
    // `trap 'cmd' EXIT` runs its first operand as a script at the signal, or before each command
    // (`DEBUG`), in the shell itself (#7982, round 2). `-p` and `-l` print; `-` resets.
    if base == "trap" {
        let mut rest = argv.iter().skip(1).skip_while(|w| *w == "--");
        return match rest.next() {
            Some(action) if !matches!(action.as_str(), "-" | "-p" | "-l" | "-P") => {
                vec![action.clone()]
            }
            _ => Vec::new(),
        };
    }
    // zsh's `emulate sh -c 'cmd'` runs the string after `-c` in the shell itself.
    if base == "emulate" {
        return argv
            .iter()
            .skip(1)
            .position(|w| w.starts_with('-') && !w.starts_with("--") && w.contains('c'))
            .and_then(|at| argv.get(at + 2))
            .cloned()
            .into_iter()
            .collect();
    }
    if STRING_RUNNERS.contains(&base.as_str()) {
        return match string_run(&base, argv) {
            Runs::AString(script) => vec![script],
            Runs::TheProgram | Runs::ItsStdin | Runs::Files(_) => Vec::new(),
        };
    }
    if !is_string_shell(prog) {
        return Vec::new();
    }
    if base == "fish" {
        return fish_options(argv)
            .0
            .iter()
            .map(|script| as_sh_reads_fish(script))
            .collect();
    }
    let mut out: Vec<String> = Vec::new();
    for unknown_takes_a_value in [false, true] {
        if let (true, Some(script)) = shell_options(argv, unknown_takes_a_value)
            && !out.contains(script)
        {
            out.push(script.clone());
        }
    }
    out
}

/// Every script a segment, already read by [`split_env`], hands a shell to run where the segment
/// runs: [`shell_scripts_of`]'s (a shell's `-c`, `eval`'s words, the string a runner such as
/// `watch`, `flock -c`, `script -c` or GNU parallel hands `sh -c`) and a here-string's
/// ([`here_string_script_of`]). For a guard that walks a line segment by segment and reads such
/// a script as a line of its own, from the place the walk has reached (#9244).
pub fn scripts_handed_on(prog: &str, argv: &[String]) -> Vec<String> {
    let mut out = shell_scripts_of(prog, argv);
    if let Some(script) = here_string_script_of(prog, argv)
        && !out.contains(&script)
    {
        out.push(script);
    }
    out
}

/// The long options the shells document as taking the next word as their value.
const SHELL_LONG_VALUE: [&str; 3] = ["--rcfile", "--init-file", "--emulate"];

/// The long options the shells document as taking no value.
const SHELL_LONG_SWITCH: [&str; 12] = [
    "--login",
    "--norc",
    "--noprofile",
    "--posix",
    "--verbose",
    "--restricted",
    "--noediting",
    "--debugger",
    "--dump-strings",
    "--dump-po-strings",
    "--pretty-print",
    "--interactive",
];

/// yash's long spelling of `-c`. yash takes a unique prefix of a long option for the whole
/// of it, so a prefix is read as it too (`--cmd`).
const YASH_DASH_C: &str = "--cmdline";

/// Past a shell's options: whether `-c` was among them, and the first operand after them.
///
/// A long option that takes a value consumes it, and so does a cluster holding `o` or `O`
/// (`-o pipefail`, `-euo pipefail`, `-co pipefail`), since that letter takes the next word. A
/// long option in neither list consumes the next word when `unknown_takes_a_value` says so.
/// yash's `--cmdline`, or a prefix of it, is a `-c`.
pub(crate) fn shell_options(
    argv: &[String],
    unknown_takes_a_value: bool,
) -> (bool, Option<&String>) {
    let (dash_c, at) = shell_options_end(argv, unknown_takes_a_value);
    (dash_c, argv.get(at))
}

/// [`shell_options`], with where its first operand stands: an index into `argv`, which may be
/// past its end where the options take every word (`bash -c`, `bash -o`).
pub(crate) fn shell_options_end(argv: &[String], unknown_takes_a_value: bool) -> (bool, usize) {
    let mut dash_c = false;
    let mut i = 1;
    while let Some(a) = argv.get(i) {
        if a == "--" {
            i += 1;
            break;
        }
        if a.len() > 2 && YASH_DASH_C.starts_with(a.as_str()) {
            dash_c = true;
            i += 1;
            continue;
        }
        if a.starts_with("--") && !a.contains('=') {
            let takes = SHELL_LONG_VALUE.contains(&a.as_str())
                || (unknown_takes_a_value && !SHELL_LONG_SWITCH.contains(&a.as_str()));
            i += if takes { 2 } else { 1 };
            continue;
        }
        let Some(cluster) = a.strip_prefix(['-', '+']).filter(|c| !c.is_empty()) else {
            break;
        };
        if a.starts_with('-') && is_dash_c_cluster(a) {
            dash_c = true;
        }
        if !cluster.starts_with('-') && cluster.contains(['o', 'O']) {
            i += 1;
        }
        i += 1;
    }
    (dash_c, i)
}

/// fish's keywords that run the command after them: `true; and git push`, `false; or git
/// push`, `not git push`, `begin git push; end`. They are fish's alone (a sh runs a program by
/// those names), so they are read past only in a string fish runs.
const FISH_KEYWORDS: [&str; 4] = ["and", "or", "not", "begin"];

/// A string fish runs, as sh would read the same commands: each of [`FISH_KEYWORDS`] that
/// stands where a command begins is blanked out, so the command after it stands where every
/// reader looks for the program. Only an unquoted keyword is one. A string that will not lex is
/// left as it is, and so is one that holds none of the words. Linear in the string.
pub(crate) fn as_sh_reads_fish(script: &str) -> String {
    if !FISH_KEYWORDS.iter().any(|k| script.contains(k)) {
        return script.to_owned();
    }
    let Ok(toks) = shellseg::lex(script) else {
        return script.to_owned();
    };
    let mut chars: Vec<char> = script.chars().collect();
    let mut command_starts = true;
    for t in shellseg::split_punctuation(toks) {
        if t.is_any_op() {
            command_starts = true;
            continue;
        }
        let keyword = t.bare && FISH_KEYWORDS.contains(&t.text.as_str());
        if command_starts && keyword {
            if let (Ok(from), Ok(to)) = (usize::try_from(t.start), usize::try_from(t.end))
                && let Some(span) = chars.get_mut(from..to)
            {
                span.fill(' ');
            }
            continue;
        }
        // A keyword of sh's own (`if not …`, `while and …`) keeps the command still to come.
        command_starts = t.bare && SHELL_KEYWORDS.contains(&t.text.as_str());
    }
    chars.into_iter().collect()
}

/// fish's options that take the next word, or the rest of their cluster, as a value: the two
/// whose value is a string fish runs, then the rest (`fish --help`).
const FISH_SCRIPT_SHORT: [char; 2] = ['c', 'C'];
const FISH_VALUE_SHORT: [char; 5] = ['d', 'D', 'f', 'o', 'p'];
const FISH_SCRIPT_LONG: [&str; 2] = ["command", "init-command"];
const FISH_VALUE_LONG: [&str; 6] = [
    "debug",
    "debug-output",
    "debug-stack-frames",
    "features",
    "profile",
    "profile-startup",
];

/// Past fish's options, as its getopt reads them: every string it runs (`-c` and `-C`, attached
/// or separated, in a cluster, or spelt long with `=`, apart, or as a prefix of the name), and
/// the first operand after the options, a script file, or `None` when it reads its stdin.
///
/// A long prefix that names more than one option is an error fish stops on; it is read as the
/// option that runs a string, if one of them does, so a reading errs toward running more.
fn fish_options(argv: &[String]) -> (Vec<String>, Option<&String>) {
    let mut scripts = Vec::new();
    let mut i = 1;
    while let Some(a) = argv.get(i) {
        i += 1;
        if a == "--" {
            return (scripts, argv.get(i));
        }
        let value = |attached: Option<&str>, i: &mut usize| match attached {
            Some(v) => Some(v.to_owned()),
            None => {
                *i += 1;
                argv.get(*i - 1).cloned()
            }
        };
        if let Some(long) = a.strip_prefix("--") {
            let (name, attached) = match long.split_once('=') {
                Some((name, v)) => (name, Some(v)),
                None => (long, None),
            };
            let names = |set: &[&str]| !name.is_empty() && set.iter().any(|o| o.starts_with(name));
            if names(&FISH_SCRIPT_LONG) {
                scripts.extend(value(attached, &mut i));
            } else if names(&FISH_VALUE_LONG) {
                value(attached, &mut i);
            }
            continue;
        }
        let Some(cluster) = a.strip_prefix('-').filter(|c| !c.is_empty()) else {
            return (scripts, Some(a));
        };
        for (at, letter) in cluster.char_indices() {
            let script = FISH_SCRIPT_SHORT.contains(&letter);
            if script || FISH_VALUE_SHORT.contains(&letter) {
                let rest = &cluster[at + letter.len_utf8()..];
                let v = value((!rest.is_empty()).then_some(rest), &mut i);
                if script {
                    scripts.extend(v);
                }
                break;
            }
        }
    }
    (scripts, None)
}

/// True when a segment is a shell reading its script from stdin: no `-c` and no script file.
pub fn reads_script_from_stdin(toks: &[String]) -> bool {
    let (prog, _env, argv) = split_env(toks);
    if !is_string_shell(&prog) {
        return false;
    }
    if base_lower(&prog) == "fish" {
        let (scripts, operand) = fish_options(&argv);
        return scripts.is_empty() && operand.is_none();
    }
    let (dash_c, operand) = shell_options(&argv, false);
    !dash_c && (operand.is_none() || argv.iter().any(|a| a == "-s"))
}

/// The script a here-string hands a shell (`bash <<< '…'`), or `None`.
pub fn here_string_script(toks: &[String]) -> Option<String> {
    let at = toks.iter().position(|t| t == "<<<")?;
    let (prog, _env, _argv) = split_env(&toks[..at]);
    if is_string_shell(&prog) {
        toks.get(at + 1).cloned()
    } else {
        None
    }
}

/// The names a program reads its own stdin by, as a file.
const STDIN_FILES: [&str; 3] = ["/dev/stdin", "/dev/fd/0", "/proc/self/fd/0"];

/// The builtins that run a file in the current shell.
const SOURCING: [&str; 2] = ["source", "."];

/// `argv` with its redirections taken out: each operator, the word it takes, and a file
/// descriptor's number in front of it (`2>/dev/null` lexes to `2`, `>`, `/dev/null`).
pub fn without_redirections(argv: &[String]) -> Vec<&String> {
    let mut words: Vec<&String> = Vec::new();
    let mut skip = false;
    for w in argv {
        if skip {
            skip = false;
        } else if is_redirect_token(w) {
            if words.len() > 1
                && words
                    .last()
                    .is_some_and(|n| n.chars().all(|c| c.is_ascii_digit()))
            {
                words.pop();
            }
            skip = true;
        } else {
            words.push(w);
        }
    }
    words
}

/// True when the command `prog` with `argv` runs a script it reads from its stdin (#1426): a
/// shell with no `-c` and no script file ([`reads_script_from_stdin`]), its redirections read
/// past; a shell whose script file is its stdin by name (`bash /dev/stdin`); and `source` or
/// `.` of the same. What feeds that stdin (a pipe, a here-string) is a script the shell runs.
pub fn takes_its_script_from_stdin(prog: &str, argv: &[String]) -> bool {
    let words: Vec<String> = without_redirections(argv).into_iter().cloned().collect();
    let names_stdin = |w: Option<&String>| w.is_some_and(|w| STDIN_FILES.contains(&w.as_str()));
    if SOURCING.contains(&prog) {
        return names_stdin(words.get(1));
    }
    if base_lower(prog) == "parallel" {
        return string_run("parallel", argv) == Runs::ItsStdin;
    }
    if !is_string_shell(prog) {
        return false;
    }
    if base_lower(prog) == "fish" {
        let (scripts, operand) = fish_options(&words);
        return scripts.is_empty() && (operand.is_none() || names_stdin(operand));
    }
    let (dash_c, operand) = shell_options(&words, false);
    // A lone `-` operand is bash's and sh's own spelling of stdin (round 7b).
    let lone_dash = operand.is_some_and(|o| o == "-");
    !dash_c
        && (operand.is_none()
            || names_stdin(operand)
            || lone_dash
            || words.iter().any(|a| a == "-s"))
}

/// True when `prog` is a program the shell builds (`$SHELL`, `${SHELL:-bash}`, `$(which bash)`)
/// that, read as `bash` is, takes its script from stdin (round 7): it could be any shell, so
/// what it is fed is read as a script. A command that is no shell never runs it, and the caller
/// reads what is fed as a merge or not.
pub fn built_program_takes_its_script_from_stdin(prog: &str, argv: &[String]) -> bool {
    prog.contains(['$', '`']) && takes_its_script_from_stdin("bash", argv)
}

/// True when `prog` is a program that runs a file handed to it as a script: a shell, or
/// `source` and `.`. A process substitution among its words (`bash <( … )`) is such a file.
pub fn runs_a_script_file(prog: &str) -> bool {
    SOURCING.contains(&prog) || is_string_shell(prog)
}

/// The script a here-string hands the command `prog` with `argv` (`bash <<< '…'`,
/// `. /dev/stdin <<< '…'`), or `None`: [`here_string_script`] of a segment already split, and
/// of `source` and `.` reading stdin too (#1426).
pub fn here_string_script_of(prog: &str, argv: &[String]) -> Option<String> {
    let at = argv.iter().position(|t| t == "<<<")?;
    let sourced = SOURCING.contains(&prog) && takes_its_script_from_stdin(prog, &argv[..at]);
    let script = (is_string_shell(prog) || sourced)
        .then(|| argv.get(at + 1).cloned())
        .flatten()?;
    Some(if base_lower(prog) == "fish" {
        as_sh_reads_fish(&script)
    } else {
        script
    })
}

/// The primaries of `find` that run the words after them as a command, up to a `;` or a `+`
/// that directly follows `{}`.
const FIND_RUNS: [&str; 4] = ["-exec", "-execdir", "-ok", "-okdir"];

/// Each command a `find` runs for what it finds (`find … -exec sh -c '…' \;`), as its words,
/// or nothing for another program (#1426). `xargs` is a wrapper [`split_env`] reads through;
/// `find` names its command in the middle of its own words, so it is read here.
pub fn commands_a_find_runs(prog: &str, argv: &[String]) -> Vec<Vec<String>> {
    if base_lower(prog) != "find" {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut i = 1;
    while i < argv.len() {
        if !FIND_RUNS.contains(&argv[i].as_str()) {
            i += 1;
            continue;
        }
        // find ends a run at `;`, or at a `+` that directly follows `{}`: any other `+` is a
        // word of the command (`-exec env -u + gh pr merge 5 \;`).
        let mut run: Vec<String> = Vec::new();
        let mut stopped = false;
        for w in &argv[i + 1..] {
            if w == ";" {
                stopped = true;
                break;
            }
            if w == "+" && run.last().is_some_and(|p| p == "{}") {
                stopped = true;
                break;
            }
            run.push(w.clone());
        }
        i += run.len() + 1 + usize::from(stopped);
        if !run.is_empty() {
            out.push(run);
        }
    }
    out
}

/// `re.fullmatch(r"-[A-Za-z]*c[A-Za-z]*", arg)` — a `-c` alone or inside a letter cluster.
///
/// Hand-written rather than compiled: the class is ASCII by construction on both sides, so
/// there is no `\w`/`\d` disagreement to measure and a regex would only hide the shape.
fn is_dash_c_cluster(arg: &str) -> bool {
    let mut chars = arg.chars();
    if chars.next() != Some('-') {
        return false;
    }
    let rest: Vec<char> = chars.collect();
    rest.iter().all(|c| c.is_ascii_alphabetic()) && rest.contains(&'c')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_redirection_holds_the_character_its_prefilter_looks_for() {
        for op in REDIRECTIONS {
            assert!(may_be_a_redirection(op), "{op}");
        }
        for op in REDIRECT_READS {
            assert!(op.contains('<'), "{op}");
        }
    }

    fn words(line: &str) -> Vec<String> {
        line.split(' ').map(str::to_owned).collect()
    }

    #[test]
    fn a_descriptor_an_element_or_an_array_in_front_is_no_program() {
        for line in [
            "2 > /dev/null cat f",
            "12 >& 1 cat f",
            "{fd} > x cat f",
            "a[0]=1 cat f",
            "a[k]+=x cat f",
            "x= ( 1 2 ) cat f",
        ] {
            assert_eq!(split_env_chdir(&words(line)).prog, "cat", "{line:?}");
        }
        // Not a descriptor where no redirection follows, nor an assignment without its `=`.
        assert_eq!(split_env_chdir(&words("2 cat f")).prog, "2");
        assert_eq!(split_env_chdir(&words("a[0] cat f")).prog, "a[0]");
        // An array that does not close places nothing: its words are files it may open.
        let open = split_env_chdir(&words("x= ( 1 cat f"));
        assert!(open.unplaced && open.reads.contains(&"f".to_owned()));
    }

    #[test]
    fn a_brace_expansion_is_read_as_its_words_or_not_at_all() {
        let made = |tok: &str| brace_words(tok);
        assert_eq!(
            made("{cat,f}"),
            Some(Some(vec!["cat".to_owned(), "f".to_owned()]))
        );
        assert_eq!(
            made("a{b,c}d"),
            Some(Some(vec!["abd".to_owned(), "acd".to_owned()]))
        );
        for text in ["{fd}", "{}", "cat", "${a,,}", "{a,b"] {
            assert_eq!(made(text), None, "{text:?}");
        }
        for unread in ["{a,{b,c}}", "{a,b}{c,d}"] {
            assert_eq!(made(unread), Some(None), "{unread:?}");
        }
        // Many words, each repeating a long text around the braces: not expanded.
        let long = format!("{}{{{}}}", "x".repeat(4000), ",".repeat(4000));
        assert_eq!(made(&long), Some(None));
    }

    #[test]
    fn a_command_that_runs_its_stdin_is_one_whatever_it_redirects() {
        for (line, runs) in [
            ("bash", true),
            ("sh -s -- a", true),
            ("bash 2 > /dev/null", true),
            ("bash /dev/stdin", true),
            ("source /dev/stdin", true),
            (". /dev/fd/0", true),
            ("bash -c cat", false),
            ("bash script.sh", false),
            ("source env.sh", false),
            ("cat", false),
        ] {
            let argv = words(line);
            assert_eq!(takes_its_script_from_stdin(&argv[0], &argv), runs, "{line}");
        }
    }

    #[test]
    fn a_find_run_ends_at_a_plus_only_after_a_placeholder() {
        let argv = words("find . -exec env -u + gh pr merge 5 ; -okdir rm {} + -print");
        assert_eq!(
            commands_a_find_runs("find", &argv),
            [words("env -u + gh pr merge 5"), words("rm {}")]
        );
        let argv = words("find . -exec echo + gh pr merge 5");
        assert_eq!(
            commands_a_find_runs("find", &argv),
            [words("echo + gh pr merge 5")]
        );
    }

    #[test]
    fn a_find_names_each_command_it_runs() {
        let argv = words("find . -name x -exec sh -c ls ; -o -execdir rm {} + -print");
        assert_eq!(
            commands_a_find_runs("find", &argv),
            [words("sh -c ls"), words("rm {}")]
        );
        assert!(commands_a_find_runs("grep", &argv).is_empty());
    }

    #[test]
    fn a_dash_c_cluster_is_a_shells_string_flag() {
        assert!(is_dash_c_cluster("-c"));
        assert!(is_dash_c_cluster("-lc"));
        assert!(is_dash_c_cluster("-cx"));
        assert!(!is_dash_c_cluster("-l"));
        assert!(!is_dash_c_cluster("c"));
        assert!(!is_dash_c_cluster("-c1"));
    }

    /// The script is the first operand past the shell's options, as the shell reads it.
    #[test]
    fn a_shell_string_is_the_first_operand_after_the_options() {
        let w = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(shell_string(&w(&["bash", "-c", "x"])).as_deref(), Some("x"));
        assert_eq!(
            shell_string(&w(&["bash", "-c", "--", "x"])).as_deref(),
            Some("x")
        );
        assert_eq!(
            shell_string(&w(&["sh", "-c", "-e", "x"])).as_deref(),
            Some("x")
        );
        assert_eq!(
            shell_string(&w(&["bash", "-c", "-o", "pipefail", "x"])).as_deref(),
            Some("x")
        );
        assert_eq!(
            shell_string(&w(&["bash", "-lc", "x", "y"])).as_deref(),
            Some("x")
        );
        assert_eq!(shell_string(&w(&["bash", "script.sh"])), None);
        assert_eq!(shell_string(&w(&["bash", "-c"])), None);
        // A cluster ending in an option that takes a value, a long option that takes one, and
        // `-c` inside such a cluster.
        assert_eq!(
            shell_string(&w(&["bash", "-euo", "pipefail", "-c", "x"])).as_deref(),
            Some("x")
        );
        assert_eq!(
            shell_string(&w(&["bash", "--rcfile", "rc", "-c", "x"])).as_deref(),
            Some("x")
        );
        assert_eq!(
            shell_string(&w(&["bash", "--init-file", "rc", "-c", "x"])).as_deref(),
            Some("x")
        );
        assert_eq!(
            shell_string(&w(&["bash", "-co", "pipefail", "x"])).as_deref(),
            Some("x")
        );
        assert_eq!(
            shell_string(&w(&["bash", "-O", "extglob", "-c", "x"])).as_deref(),
            Some("x")
        );
    }

    /// A flag token can be neither recorded as a variable nor found as one — the fact that makes
    /// the deleted `starts_with('-')` skip in [`exported_env`] dead code rather than a guard.
    #[test]
    fn a_flag_cannot_be_mistaken_for_a_variable_name() {
        assert!(!is_env_assignment("-x"));
        assert!(!is_env_assignment("--global"));
        let segs = vec![
            vec!["export".into(), "-x".into(), "FOO=1".into()],
            vec!["git".into(), "push".into()],
        ];
        assert_eq!(exported_env(&segs)[1], vec!["FOO=1".to_string()]);
    }

    /// The #496 shape: an EARLIER segment's export reaches a later segment's git.
    #[test]
    fn an_export_reaches_a_later_segment() {
        let segs = vec![
            vec!["export".into(), "GIT_SSH_COMMAND=/tmp/k".into()],
            vec!["git".into(), "push".into()],
        ];
        assert_eq!(
            exported_env(&segs)[1],
            vec!["GIT_SSH_COMMAND=/tmp/k".to_string()]
        );
    }

    /// A bare assignment segment sets a SHELL variable and exports nothing until something
    /// exports it — or until `set -a`.
    #[test]
    fn a_bare_assignment_exports_only_once_something_exports_it() {
        let plain = vec![
            vec!["FOO=1".into()],
            vec!["git".into(), "push".into()],
            vec!["export".into(), "FOO".into()],
            vec!["git".into(), "push".into()],
        ];
        let out = exported_env(&plain);
        assert!(out[1].is_empty());
        assert_eq!(out[3], vec!["FOO=1".to_string()]);

        let allexport = vec![
            vec!["set".into(), "-ax".into()],
            vec!["FOO=1".into()],
            vec!["git".into(), "push".into()],
        ];
        assert_eq!(exported_env(&allexport)[2], vec!["FOO=1".to_string()]);
    }

    /// The three facts that make [`wrapper_option`]'s two written-down inert branches inert.
    ///
    /// Asserted rather than assumed, because an unpinned reason is how dead code comes back to
    /// life: a letter in BOTH tables would make the order the walk consults them in load-bearing,
    /// a `-` in a no-value table would give `--nonesuch` a path through the letter walk instead
    /// of ending it unplaced on its first step, and a bare `--` in a value table would make the
    /// `tok == "--"` early return a behaviour change rather than a shortcut.
    #[test]
    fn the_two_letter_tables_cannot_disagree() {
        for (base, novalue) in WRAPPER_NOVALUE_LETTERS {
            let mut takes: Vec<&str> = table(&WRAPPER_VALUE_FLAGS, base).unwrap_or(&[]).to_vec();
            if base == "env" {
                takes.extend_from_slice(&SPLIT_STRING_FLAGS);
            }
            for ch in novalue.chars() {
                let letter = format!("-{ch}");
                assert!(
                    !takes.contains(&letter.as_str()),
                    "{base}: `{letter}` is in BOTH tables, so which is read first decides",
                );
            }
            assert!(
                !novalue.contains('-'),
                "{base}: a `-` here gives a long option a path through the letter walk",
            );
        }
        for (base, takes) in WRAPPER_VALUE_FLAGS {
            assert!(
                !takes.contains(&"--"),
                "{base}: a bare `--` here makes the end-of-options early return load-bearing",
            );
        }
    }

    /// `git_globals` stops where git stops: at the first token that is not an option.
    ///
    /// `-C` means "change directory" in `git -C <dir> switch neu` and `--force-create` in
    /// `git switch -C neu`. Stripping it from anywhere read the second as the first, and the
    /// guard stood aside while git created a branch at the plane root.
    #[test]
    fn git_stops_reading_its_own_globals_at_the_first_non_option() {
        let argv: Vec<String> = ["git", "-C", "/tmp", "switch", "-C", "neu"]
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        let (globals, rest) = git_globals(&argv);
        assert_eq!(globals, vec!["-C".to_string(), "/tmp".to_string()]);
        assert_eq!(
            rest,
            vec!["switch".to_string(), "-C".to_string(), "neu".to_string()],
        );
        // and the empty argv, which Python's `args[1:]` clamps rather than raising
        assert_eq!(git_globals(&[]), (Vec::new(), Vec::new()));
    }

    fn split(line: &str) -> Invocation {
        let toks: Vec<String> = line.split_whitespace().map(str::to_owned).collect();
        split_env_chdir(&toks)
    }

    /// `charter secret exec <vault> … -- <command>` runs `<command>` with a credential in its
    /// environment, so the guard has to see `<command>` as the program: seeing `charter` is how
    /// `cat <vault>` behind it would print the vault the redaction does not know.
    #[test]
    fn charter_secret_exec_is_a_wrapper_and_its_command_is_the_program() {
        for line in [
            "charter secret exec devops -- cat .charter/vaults/devops.json",
            "/usr/local/bin/charter secret exec devops -- cat .charter/vaults/devops.json",
            "charter secret exec devops --only TOKEN -- cat .charter/vaults/devops.json",
            "charter persona secret exec --persona devops -- cat .charter/vaults/devops.json",
            "charter persona secret exec --persona devops --only A -- cat .charter/vaults/devops.json",
            // `secret exec` drops one more leading `--`, so the guard does too.
            "charter secret exec devops -- -- cat .charter/vaults/devops.json",
            "charter secret exec devops --only A -- -- cat .charter/vaults/devops.json",
        ] {
            let it = split(line);
            assert_eq!(it.prog, "cat", "{line}");
            assert_eq!(it.argv, ["cat", ".charter/vaults/devops.json"], "{line}");
            assert!(it.reads.is_empty(), "{line}: {:?}", it.reads);
        }
    }

    /// #9599: with no `--` on the line, the CLI runs the first word after the vault that is none
    /// of its options, and every word after it is the command's.
    #[test]
    fn charter_secret_exec_without_a_separator_runs_its_first_plain_word() {
        for (line, last) in [
            ("charter secret exec devops cat x", "x"),
            (
                "purlis secret exec devops --env A=k --file B=k --stream cat x",
                "x",
            ),
            ("purlis secret exec --env=A=k devops --exec cat x", "x"),
            ("purlis secret exec --argv0 n devops cat x", "x"),
            ("charter persona secret exec cat x", "x"),
            ("charter persona secret exec --persona ops cat x", "x"),
            // `persona secret exec` takes no vault: its first plain word is the command.
            ("charter persona secret exec cat devops x", "x"),
        ] {
            let it = split(line);
            assert_eq!(it.prog, "cat", "{line}");
            assert_eq!(it.argv.last().map(String::as_str), Some(last), "{line}");
            assert_eq!(it.layer_program(0), line.split(' ').next(), "{line}");
            assert!(it.reads.is_empty(), "{line}: {:?}", it.reads);
        }
    }

    /// The CLI peels off everything after the FIRST `--` before its parser runs, and runs that
    /// whatever the parser took as the command (`split_exec`): a `--` anywhere after the verb
    /// wins over a plain word before it.
    #[test]
    fn charter_secret_exec_runs_what_follows_its_first_separator() {
        for (line, prog, last) in [
            ("purlis secret exec devops ls -- cat x", "cat", "x"),
            ("charter persona secret exec ls devops -- cat x", "cat", "x"),
            ("purlis secret exec devops cat x -- y", "y", "y"),
            (
                "purlis secret exec devops --env A=k ls -- cat x",
                "cat",
                "x",
            ),
            (
                "purlis secret exec --env=A=k devops echo hi -- cat x",
                "cat",
                "x",
            ),
            ("purlis secret exec devops true -- -- cat x", "cat", "x"),
            ("purlis secret exec devops cat -- -- y", "y", "y"),
            // The vault slot is no exception: what follows the `--` runs.
            ("purlis secret exec -- devops cat x", "devops", "x"),
            ("purlis secret exec $(echo v -- cat x)", "cat", "x)"),
        ] {
            let it = split(line);
            assert_eq!(it.prog, prog, "{line}");
            assert_eq!(it.argv.last().map(String::as_str), Some(last), "{line}");
            assert_eq!(it.layer_program(0), line.split(' ').next(), "{line}");
        }
    }

    /// A command placed without a `--` is settled only until one comes: the CLI would run what
    /// follows it.
    #[test]
    fn a_secret_exec_command_placed_without_dashes_may_be_changed_by_them() {
        for line in [
            "purlis secret exec devops ls",
            "purlis secret exec devops ls -la",
            "nice purlis persona secret exec ls x",
        ] {
            assert_eq!(
                more_words(&split(line)),
                MoreWords::ChangeNothingBeforeDashes,
                "{line}"
            );
        }
        for line in ["purlis secret exec devops -- ls", "ls -la", "nice ls"] {
            assert_eq!(more_words(&split(line)), MoreWords::ChangeNothing, "{line}");
        }
    }

    /// A `secret exec` that names no command runs nothing: the CLI stays the program, and no
    /// layer is recorded.
    #[test]
    fn a_secret_exec_with_no_command_stays_the_program() {
        for line in [
            "purlis secret exec",
            "purlis secret exec devops",
            "purlis secret exec devops --env A=k --stream",
            "purlis secret exec devops --env",
            "purlis secret exec devops --",
            "purlis secret exec devops -- --",
            "purlis persona secret exec --persona ops",
        ] {
            let it = split(line);
            assert_eq!(it.prog, "purlis", "{line}");
            assert!(it.layers.is_empty(), "{line}");
        }
    }

    fn split_words(words: &[&str]) -> Invocation {
        let toks: Vec<String> = words.iter().map(|w| (*w).to_owned()).collect();
        split_env_chdir(&toks)
    }

    /// Programs that run another program and were not on the list (#1325): each is read
    /// through, its own options and operands taken off, to the program it runs.
    #[test]
    fn a_program_that_runs_another_is_read_through_to_it() {
        for (words, prog, argv) in [
            (
                &["watch", "git", "status"][..],
                "git",
                &["git", "status"][..],
            ),
            (
                &["watch", "-n", "2", "git", "status"],
                "git",
                &["git", "status"],
            ),
            (
                &["watch", "-d", "-n5", "cargo", "check"],
                "cargo",
                &["cargo", "check"],
            ),
            (
                &["watch", "--interval=1", "-x", "ls", "-la"],
                "ls",
                &["ls", "-la"],
            ),
            (
                &["flock", "/tmp/x.lock", "cargo", "build"],
                "cargo",
                &["cargo", "build"],
            ),
            (
                &["flock", "-n", "-w", "5", "/tmp/x.lock", "make"],
                "make",
                &["make"],
            ),
            (
                &["script", "-q", "/dev/null", "npm", "test"],
                "npm",
                &["npm", "test"],
            ),
            (&["caffeinate", "-i", "-t", "60", "make"], "make", &["make"]),
            (
                &["gtimeout", "-k", "5", "60", "npm", "test"],
                "npm",
                &["npm", "test"],
            ),
            (&["arch", "-arm64", "git", "push"], "git", &["git", "push"]),
            (
                &["arch", "-arch", "x86_64", "git", "push"],
                "git",
                &["git", "push"],
            ),
            // Its inputs are words of the command it runs.
            (
                &["parallel", "-j", "4", "gzip", ":::", "a", "b"],
                "gzip",
                &["gzip", ":::", "a", "b"],
            ),
        ] {
            let it = split_words(words);
            assert_eq!(it.prog, prog, "{words:?}");
            assert_eq!(it.argv, argv, "{words:?}");
            assert_eq!(it.layer_program(0), Some(words[0]), "{words:?}");
        }
    }

    /// `watch` runs its words through `sh -c` unless told `-x`, `script -c` and `flock -c` run
    /// a string, and `parallel` runs its command through a shell: where the words are more than
    /// plain words, the wrapper stays the program and the string is the script it hands a
    /// shell, which every guard that reads one reads (#1325).
    #[test]
    fn a_program_that_hands_a_shell_its_words_is_read_as_that_shell() {
        for (words, script) in [
            (&["watch", "git push -f"][..], "git push -f"),
            (&["watch", "-n", "1", "ls", "|", "wc"], "ls | wc"),
            (&["watch", "ls;", "rm", "x"], "ls; rm x"),
            (&["flock", "/tmp/x.lock", "-c", "npm test"], "npm test"),
            (
                &["flock", "-n", "/tmp/x.lock", "--command", "git push"],
                "git push",
            ),
            (&["script", "-q", "-c", "git push", "/dev/null"], "git push"),
            (&["script", "--command=git push", "log"], "git push"),
            (
                &["parallel", "echo {} && rm {}", ":::", "a"],
                "echo {} && rm {}",
            ),
            (
                &["parallel", ":::", "git push -f", "ls"],
                "git push -f ; ls",
            ),
        ] {
            let it = split_words(words);
            assert_eq!(it.prog, words[0], "{words:?}");
            assert_eq!(it.argv, words, "{words:?}");
            assert_eq!(shell_scripts_of(&it.prog, &it.argv), [script], "{words:?}");
        }
        // With `-x` watch runs the program itself, so a word with a blank is one argument.
        let it = split_words(&["watch", "-x", "git", "log --oneline"]);
        assert_eq!(it.argv, ["git", "log --oneline"]);
        // Plain words are the program a shell would run, and are read as it.
        assert!(shell_scripts_of("watch", &words("watch -n 2 git status")).is_empty());
        // `eval` takes a leading `--` as the end of its options (#9236).
        assert_eq!(
            shell_scripts_of("eval", &words("eval -- git status")),
            ["git status"]
        );
        // And `parallel` with no command runs each line it reads as one: a shell on stdin.
        let it = split_words(&["parallel", "-j", "2"]);
        assert!(takes_its_script_from_stdin(&it.prog, &it.argv), "{it:?}");
        assert!(!takes_its_script_from_stdin(
            "parallel",
            &words("parallel gzip")
        ));
        // With `::::` and no command, the files it runs commands from are files it opens.
        let it = split_words(&["parallel", "::::", "cmds.txt"]);
        assert_eq!(it.prog, "parallel");
        assert_eq!(it.reads, ["cmds.txt"]);
    }

    /// busybox runs the applet it is handed, and bash's and zsh's `coproc` runs the command
    /// after it, named or not: each is read through to the program it runs (#1325).
    #[test]
    fn busybox_and_coproc_are_read_through_to_what_they_run() {
        for (words, prog, argv) in [
            (
                &["busybox", "terraform", "apply"][..],
                "terraform",
                &["terraform", "apply"][..],
            ),
            (&["/bin/busybox", "sh", "-c", "x"], "sh", &["sh", "-c", "x"]),
            (&["busybox", "env", "git", "push"], "git", &["git", "push"]),
            (
                &["coproc", "terraform", "apply"],
                "terraform",
                &["terraform", "apply"],
            ),
            // A name is taken only before a compound command; before a simple one, the word
            // after `coproc` is the command.
            (
                &["coproc", "TF", "{", "terraform", "apply"],
                "terraform",
                &["terraform", "apply"],
            ),
            (
                &["coproc", "TF", "(", "terraform", "apply"],
                "terraform",
                &["terraform", "apply"],
            ),
            (
                &["coproc", "env", "terraform", "apply"],
                "terraform",
                &["terraform", "apply"],
            ),
            (
                &["coproc", "busybox", "sh", "-c", "x"],
                "sh",
                &["sh", "-c", "x"],
            ),
        ] {
            let it = split_words(words);
            assert_eq!(it.prog, prog, "{words:?}");
            assert_eq!(it.argv, argv, "{words:?}");
        }
        // A string a busybox shell is handed is a script every guard reads.
        for shell in ["sh", "ash", "hush"] {
            let it = split_words(&["busybox", shell, "-c", "git push -f"]);
            assert_eq!(
                shell_scripts_of(&it.prog, &it.argv),
                ["git push -f"],
                "{shell}"
            );
        }
        // busybox's own options run nothing, and are not taken for the program.
        let it = split_words(&["busybox", "--list"]);
        assert_eq!(it.prog, "");
    }

    /// The shells beside sh's own five run a string they are handed as surely: the ksh family,
    /// yash, posh, the csh family and fish, however each spells its `-c` (#1325).
    #[test]
    fn every_shell_that_runs_a_string_hands_it_on() {
        let scripts = |words: &[&str]| {
            let it = split_words(words);
            shell_scripts_of(&it.prog, &it.argv)
        };
        for shell in [
            "mksh", "lksh", "oksh", "loksh", "pdksh", "rbash", "yash", "posh", "csh", "tcsh",
            "fish",
        ] {
            assert_eq!(
                scripts(&[shell, "-c", "git push -f"]),
                ["git push -f"],
                "{shell}"
            );
            let loud = format!("/opt/bin/{}", shell.to_uppercase());
            assert_eq!(
                scripts(&[&loud, "-c", "git push -f"]),
                ["git push -f"],
                "{loud}"
            );
            assert_eq!(scripts(&["env", shell, "-lc", "x"]), ["x"], "{shell}");
            assert!(is_string_shell(shell), "{shell}");
            // A script file is a file, not a string.
            assert!(scripts(&[shell, "run.sh"]).is_empty(), "{shell}");
        }
        // yash spells `-c` out; fish's takes the string as its value, in every spelling
        // getopt reads, and runs an init command's too.
        for words in [
            &["yash", "--cmdline", "git push -f"][..],
            &["yash", "--cmd", "git push -f"],
            &["fish", "--command", "git push -f"],
            &["fish", "--command=git push -f"],
            &["fish", "--comm", "git push -f"],
            &["fish", "-cgit push -f"],
            &["fish", "-lc", "git push -f"],
            &["fish", "-C", "git push -f"],
            &["fish", "--init-command=git push -f"],
            &["fish", "-d", "3", "-c", "git push -f"],
            &["fish", "--debug-output", "/tmp/o", "-c", "git push -f"],
            &["fish", "-C", "git push -f", "run.fish"],
        ] {
            assert!(
                scripts(words).iter().any(|s| s == "git push -f"),
                "{words:?}: {:?}",
                scripts(words)
            );
        }
        assert_eq!(
            scripts(&["fish", "-C", "a", "-c", "b"]),
            ["a", "b"],
            "both strings a fish runs"
        );
        // fish's own keywords stand where a program would in a string fish runs, and only
        // there: a sh runs a program by those names.
        for script in [
            "true; and git push",
            "false; or git push",
            "not git push",
            "begin; git push; end",
            "begin git push; end",
            "if not git push; end",
        ] {
            let read = scripts(&["fish", "-c", script]);
            let segments = shellseg::segment_argv(&read[0]);
            assert!(
                segments
                    .iter()
                    .any(|seg| split_env_chdir(seg).prog == "git"),
                "{script:?} read as {read:?}"
            );
        }
        assert_eq!(
            scripts(&["fish", "-c", "echo 'and' not"]),
            ["echo 'and' not"]
        );
        assert_eq!(scripts(&["sh", "-c", "not git push"]), ["not git push"]);
        let it = split_words(&["not", "git", "push"]);
        assert_eq!(it.prog, "not");
        // A string a fish is fed on its stdin is a script, as a sh's is.
        let toks = |w: &[&str]| w.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert!(takes_its_script_from_stdin("fish", &toks(&["fish"])));
        assert!(takes_its_script_from_stdin(
            "fish",
            &toks(&["fish", "-d", "3"])
        ));
        assert!(!takes_its_script_from_stdin(
            "fish",
            &toks(&["fish", "-c", "x"])
        ));
    }

    /// Only charter's own `secret exec` is a wrapper: another charter verb, and another program
    /// that happens to be followed by the words `secret exec`, are what they say.
    #[test]
    fn only_charters_secret_exec_unwraps() {
        let it = split("charter secret list devops -- cat x");
        assert_eq!(it.prog, "charter");
        assert!(it.reads.is_empty(), "{:?}", it.reads);

        let it = split("tool secret exec devops -- cat x");
        assert_eq!(it.prog, "tool");
        assert_eq!(it.argv.len(), 7);
        assert!(it.reads.is_empty(), "{:?}", it.reads);

        assert_eq!(
            secret_exec_verb(&["charter", "secret", "exec"].map(String::from).into()),
            Some(3)
        );
        assert_eq!(
            secret_exec_verb(
                &["charter", "persona", "secret", "exec"]
                    .map(String::from)
                    .into()
            ),
            Some(4)
        );
        assert_eq!(
            secret_exec_verb(&["charter", "secret"].map(String::from).into()),
            None
        );
    }

    /// Each option a wrapper's grammar cannot place reports the rest of the segment as files it
    /// may open, and a run of them reported it once each, the square of the run (#9240). Each
    /// word is reported once, in the order it was first reported.
    #[test]
    fn a_run_of_options_no_grammar_places_reports_each_word_once() {
        let line = format!("env {}cat f", "-x ".repeat(2000));
        let it = split_env_chdir(&words(&line));
        assert!(it.unplaced);
        assert_eq!(it.prog, "cat");
        assert_eq!(it.reads.len(), 2001, "{}", it.reads.len());
        assert_eq!(it.reads.last().map(String::as_str), Some("f"));

        // Words `env -S` unpacks in front of the rest are reported too, once.
        let line = ["env", "-x", "-S", "-x -x", "-x", "cat", "f"].map(String::from);
        let it = split_env_chdir(&line);
        assert_eq!(it.prog, "cat");
        assert_eq!(it.reads, ["-S", "-x -x", "-x", "cat", "f", "-x"]);
    }

    /// Where the walk stops among a wrapper's options, it says so, and what one more word does
    /// there is read as the walk reads it.
    #[test]
    fn the_walk_names_the_wrapper_whose_options_it_stopped_among() {
        let open = |line: &str| split_env_chdir_open(&words(line)).1;
        let wrapper = |line: &str| open(line).map(|open| open.wrapper);
        assert_eq!(wrapper("env -x").as_deref(), Some("env"));
        assert_eq!(wrapper("sudo env -i").as_deref(), Some("env"));
        assert_eq!(wrapper("timeout -k 5").as_deref(), Some("timeout"));
        // The last option waits for its value, the program is named, or `coproc` may yet read
        // the next word.
        assert_eq!(wrapper("env -u"), None);
        assert_eq!(wrapper("env -x cat"), None);
        assert_eq!(wrapper("coproc -x"), None);
        assert_eq!(wrapper("watch -n"), None);
        assert_eq!(wrapper("parallel -a"), None);
        // Behind `coproc` past the two words it reads, and behind a runner (#9255).
        assert_eq!(wrapper("coproc env -x").as_deref(), Some("env"));
        assert_eq!(wrapper("watch -x").as_deref(), Some("watch"));
        assert_eq!(wrapper("parallel env -x").as_deref(), Some("env"));
        assert_eq!(wrapper("parallel -x").as_deref(), Some("parallel"));

        use OptionWord::{Alone, Counts, WithItsValue};
        let next = |line: &str, word: &str| {
            let (it, open) = split_env_chdir_open(&words(line));
            open.expect("an open wrapper").word(word, it.unplaced)
        };
        // A runner's template keeps a word that is not plain.
        assert_eq!(next("parallel env -i", "-i"), Alone);
        assert_eq!(next("parallel env -i", "-i$(x)"), Counts);
        assert_eq!(next("watch env -i", "-i'"), Counts);
        assert_eq!(next("parallel env -i", "-u"), Counts);
        // Among the inputs, and behind `watch -x`, it reads no more of them.
        assert_eq!(next("parallel env -u ::: -i", "-u$(x)"), Alone);
        assert_eq!(next("watch -x env -i", "-u$(x)"), Alone);
        // Its own options: one that hands a shell a string, or tells `watch` `-x`, counts.
        assert_eq!(next("watch -n 1", "-x"), Counts);
        assert_eq!(next("watch -x", "-x"), Alone);
        assert_eq!(next("watch -n 1", "-n"), WithItsValue);
        assert_eq!(next("flock -x f", "-c"), Counts);
        assert_eq!(next("flock -x f", "--command"), Counts);
        assert_eq!(next("flock -x f", "-s"), Alone);
        // GNU parallel reading its stdin is the program, whatever its options.
        assert_eq!(next("parallel -x", "-x$(x)"), Alone);
        assert_eq!(next("parallel -x", "-a"), WithItsValue);
        assert_eq!(next("parallel -x", "x"), Counts);
        assert_eq!(next("parallel -x", ":::"), Counts);

        assert_eq!(option_word("env", "-i", false), Alone);
        assert_eq!(option_word("env", "--", false), Alone);
        assert_eq!(option_word("env", "-x", false), Counts);
        assert_eq!(option_word("env", "-x", true), Alone);
        assert_eq!(option_word("env", "-u", false), WithItsValue);
        assert_eq!(option_word("env", "-iu", false), WithItsValue);
        assert_eq!(option_word("env", "-S", true), Counts);
        assert_eq!(option_word("env", "-iSx", true), Counts);
        assert_eq!(option_word("env", "-", true), Counts);
        assert_eq!(option_word("env", "cat", true), Counts);
    }

    /// #10226: a program the shell builds, wherever one may stand.
    #[test]
    fn a_program_the_shell_builds_is_read_wherever_a_program_may_stand() {
        for cmd in [
            "$g push",
            "\"$@\"",
            "x=1 $g push",
            "a; \"$g\" push",
            "2> f $g push",
            "if $g push; then :; fi",
            "f() { $1 push; }",
            "case x in x) $g push;; esac",
            "sudo -u x $g push",
            "timeout 5 nice -n 5 $g push",
            "eval \"$c\"",
            "bash -c \"$c\"",
            ". \"$f\"",
            "find . -exec $g push \\;",
            "g{i,}t push",
            "/opt/bin/gi? push",
            "/opt/bin/g[i]t push",
            "/opt/bin/g@(i)t push",
            "echo `x`",
            "echo tig | rev | xargs -I% % push",
            "echo \"a; $g\" push",
            "echo y \\\\\ng{i..i}t push",
            "# a \\\n$g push",
        ] {
            assert!(builds_a_program_unspelled(cmd), "{cmd:?}");
        }
    }

    /// A parameter, a pattern or a brace expansion where no program stands builds none.
    #[test]
    fn a_word_built_where_no_program_stands_builds_no_program() {
        for cmd in [
            "echo \"$x\" $y",
            "x=$(date)",
            "timeout 5 grep -n \"$x\" a.rs",
            "ls *.rs src/?.rs {a,b}",
            "if [ -f \"$x\" ]; then cat a; fi",
            "[[ -n $x ]] && b",
            "cat \"$(ls)\" | wc -l",
            "find . -name '*.rs' -print",
            "git log --format=%H -- \"$f\"",
        ] {
            assert!(!builds_a_program_unspelled(cmd), "{cmd:?}");
        }
    }

    /// #10548: a program built past a quoted value, a continuation, a prefix's option, a later
    /// compound command or by zsh's bare parens.
    #[test]
    fn a_program_the_shell_builds_is_read_as_a_shell_quotes_the_text() {
        for cmd in [
            "x='a b' g{i,}t push",
            "x=a\\ b g{i,}t push",
            "x='a\nb' g{i,}t push",
            "it's; x='a b' g{i,}t push\nx='a b' g{i,}t push",
            "env X=\"a b\" g{i,}t push",
            "> \"a b\" /opt/bin/gi? push",
            "timeout \"5\" g{i,}t push",
            "timeout>f 5 g{i,}t push",
            "x=1 >&2 y='a b' g{i,}t push",
            "x=\"$(a \"b c\")\" g{i,}t push",
            "x=\"$(case y in y) a \"b c\";; esac)\" g{i,}t push",
            "a \"$(x='b c' g{i,}t push)\"",
            "x=${y:-a b} g{i,}t push",
            "x=\"${y:-it's}\" z='a b' g{i,}t push",
            "x=$[1 + 2] g{i,}t push",
            "x=$'a\\' b' g{i,}t push",
            "f() x='a b' g{i,}t push",
            "timeout \\\n5 g{i,}t push",
            "# a \\\ntimeout \\\n5 g{i,}t push",
            "echo y \\\\\ntimeout \\\n5 g{i,}t push",
            "find . \\\n-exec g{i,}t push \\;",
            "time -p g{i,}t push",
            "time exec a g{i,}t",
            "time function f g{i,}t",
            "2>f sudo 2>f time exec find g{i,}t",
            "sudo >g{i,}t a",
            "coproc X { g{i,}t push; }",
            "coproc find { -exec g{i,}t push \\;",
            "coproc find while -exec g{i,}t push \\;",
            "time coproc find { -exec g{i,}t push \\;",
            "echo 'a\nb' # it's \\\nx='a b' g{i,}t push",
            "echo 'a\nb' # it's \\\ntimeout \\\n5 g{i,}t push",
            "echo 'a\nb' # it's \\\ng(i)t push",
            "coproc X while g{i,}t push; do :; done",
            "{ :; } always { g{i,}t push; }",
            "if [[ -n 1 ]] g{i,}t push",
            "/opt/bin/g(i)t push",
            "/opt/(b)in/g(i)t push",
            "g(i|x y)t push",
            "timeout 5 (g)it push",
            "bash -c 'a\n'g{i,}t",
            "{'a\n',git} push",
        ] {
            assert!(builds_a_program_unspelled(cmd), "{cmd:?}");
        }
        let long = format!("docker run{} img", " \\\n-v a:b".repeat(100));
        assert!(!builds_a_program_unspelled(&long), "a long command");
        for cmd in [
            "x='a b' ls *.rs",
            "echo 'a {b,c}\nc d*'",
            "it's a {b,c}",
            "it's\nE\nfind . -name '*.rs' | wc -l\necho '",
            "it's\nE\nfind . -path './a/{b,c}' | wc -l\necho '",
            "timeout \\\n5 ls *.rs",
            "time -p ls *.rs",
            "print(x)",
            "a | sh",
            "for x (a b) ls *.rs",
            "a=(b c) ls *.rs",
        ] {
            assert!(!builds_a_program_unspelled(cmd), "{cmd:?}");
        }
    }

    /// #10548: a shell that reads its script from a pipe, a file or another program.
    #[test]
    fn a_shell_that_reads_its_script_from_elsewhere_is_read() {
        for cmd in [
            "a | sh",
            "a | (sh)",
            "a | coproc X { sh; }",
            "a | coproc sh {",
            "a |& x='b c' sudo -u y /bin/bash -s",
            "a |\nsh",
            "a | \\\nsh",
            "x=\"$(a 'b c' | sh)\"",
            "sh < f",
            "bash 0<f",
            "bash <(a)",
            ". <(a)",
        ] {
            assert!(hands_a_shell_a_script_unread(cmd), "{cmd:?}");
        }
        for cmd in [
            "a || sh x",
            "a | sort",
            "bash x.sh",
            "echo 'a | sh'",
            "a < f; sh x",
        ] {
            assert!(!hands_a_shell_a_script_unread(cmd), "{cmd:?}");
        }
    }

    /// #10548: zsh's bare parens and a word split by a continuation build a word; a paren that
    /// opens a group, a substitution, an array or a function's body builds none.
    #[test]
    fn a_word_is_built_by_bare_parens_and_across_a_continuation() {
        for cmd in [
            "gh pr m(e)rge",
            "gh pr (m)erge",
            "gh pr (m)'erge'",
            "gh release create(N)",
            "gh pr $\\\n1",
            "gh pr m@\\\n(e)rge",
            "gh pr m\\\n(e)rge",
        ] {
            assert!(builds_a_word_unspelled(cmd), "{cmd:?}");
        }
        for cmd in [
            "f() { a; }",
            "(a; b) && c",
            "x=$(a) y=(b c)",
            "a <(b) >(c)",
            "find . \\( -name a \\) -print",
            "echo '(a)' \"(b)\"",
        ] {
            assert!(!builds_a_word_unspelled(cmd), "{cmd:?}");
        }
    }

    /// #10548: the reading of quotes stays linear in the text, however many readings it opens.
    #[test]
    fn a_program_the_shell_builds_is_read_in_time_linear_in_the_text() {
        use std::time::{Duration, Instant};
        // What the text starts with, once, and a line of it: each grows with the text.
        for (first, line) in [
            ("a", "a \\\n"),
            ("a", "a' \\\n"),
            ("x=", "a \\\n"),
            ("$x", "a \\\n"),
            ("'a\n'", "a \\\n"),
            ("/", "$x \\\n"),
            (
                "",
                "2> f timeout -k 1 5 x -b \"a b c\" y z;nice -n 5 q r 'o p' \\\\ u\n",
            ),
            ("", "timeout 5 nice -n 5 env a=b \"c d\" "),
            ("", "a \\\n"),
            ("", "a' \\\n"),
            ("", "'\"'\n"),
            ("", "foo(bar) (a b) "),
            ("", "x=1 { "),
            ("", "a( "),
            ("", ">"),
            ("", "2>&"),
            ("", "it's\n*"),
            ("", "'a\n'***"),
        ] {
            let least = |times: usize| {
                (0..3)
                    .map(|_| {
                        let mut cmd = line.repeat(times * 16_384 / line.len());
                        if !first.is_empty() {
                            let word = first.repeat(times * 16_384 / first.len());
                            cmd = format!("{word} \\\n{cmd}");
                        }
                        let began = Instant::now();
                        std::hint::black_box(builds_a_program_unspelled(&cmd));
                        std::hint::black_box(builds_a_word_unspelled(&cmd));
                        began.elapsed()
                    })
                    .min()
                    .expect("three runs")
            };
            let (one, four) = (least(1), least(4));
            assert!(
                four < one * 10 + Duration::from_millis(50),
                "4x of {first:?} and {line:?} took {four:?}, 1x took {one:?}: more than linear"
            );
        }
    }
}
