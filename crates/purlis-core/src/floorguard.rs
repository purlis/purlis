// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Arm A4: the release floor — an unattended run may not publish (#299).
//!
//! A port of `charter/hooks.py`'s `_release_floor_reason`, `_PUBLISH_FORGE` and `_TAG_HARMLESS`.
//! Its `_unattended` and `UNATTENDED_MODE` are the attendance fact's now
//! ([`crate::attendance::says_prompts_off`], [`crate::attendance::PROMPTS_OFF`]; T1-22, #6413):
//! whether the floor refuses is the caller's reading of the fact ([`crate::toolgate`]). Everything under it is already standing:
//! [`crate::shellseg`] reads the line, [`crate::shellwrap::split_env`] names each segment's
//! program, [`crate::credguard::git_subcommand`] names git's verb and
//! [`crate::leakguard::is_charter`] recognises charter however it was spelled.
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
//! # Why this exists at all
//!
//! 0.46.0 taught `_ask` to fall back to `allow` under `bypassPermissions` so a workflow nudge
//! cannot hang an unattended run. That is right for a nudge, and it silently removed the only
//! thing standing between an autonomous agent and an irreversible release: the clone-commit
//! guard's `ask` used to floor the host's decision at a prompt in every permission mode. It
//! stopped things by accident. Now it allows them.
//!
//! **Deny, not ask**, deliberately: an unattended ask is now an allow, so an ask here would be
//! indistinguishable from no guard. Deny is also the only verdict that cannot hang.
//!
//! **Attended is untouched.** A guard that made releases harder for the operator is the cage the
//! plane-root guard warns about, and the fix people reach for then is to switch it off for good.
//!
//! # Two decisions the port made about the Python it came from
//!
//! * **The `_TAG_HARMLESS` arm clears its SEGMENT, not the command line** (#348). The Python
//!   `return None`d out of the whole walk, so `git tag -l` standing anywhere BEFORE a publish
//!   cleared the floor for it: `git tag -l && gh release create v1.0.0` was allowed unattended
//!   while `gh release create v1.0.0` alone was denied. That was a live fail-open (filed
//!   upstream as charter#1172), and every sibling guard already `continue`s past a segment that
//!   is not its business. This port `continue`s, which moved the recorded answer of the
//!   read-first row in `fixtures/corpora/shellseg-oracle.jsonl` on purpose (ADR 0046).
//! * **`is_charter` rather than `base == "charter"`**, so `purlis change land` (the name it
//!   ships as since RN-3), `edm change land` (the pre-rename binary) and `python3 -m charter
//!   change land` are the same command here as they are to the leak guard. Some spellings put
//!   charter's own NAME in `words` instead of in `prog`, which is why the leading name is
//!   dropped from `words` before the table is read. The table entry alone would have been a
//!   dead line: the lookup used to live under `elif base in ("gh", "glab")`.

mod exact;
mod merge;
mod placed;
mod split;
mod token;

use crate::credguard::git_subcommand;
use crate::leakguard::{self, CHARTER_PROGS};
use crate::livesub;
use crate::shellseg;
use crate::shellwrap::{self, base_lower};

use std::sync::OnceLock;

use regex::Regex;

/// CLI `(program, noun, verb)` triples that publish or land code — `_PUBLISH_FORGE`.
///
/// `gh pr merge` and `gh release create` are no kind of `git`, so the git-write pattern never saw
/// them and nothing else did either — they were unguarded in every mode.
///
/// **`charter change land` is here.** That command merges one member of a cross-repo change,
/// which is the same act `gh pr merge` is: the floor already sits between *opening* a request and
/// *merging* one — `gh pr create` is deliberately absent — and a charter verb that merged would
/// be a documented way around a floor charter itself wrote. A cross-repo landing is N merges,
/// each individually revertible, so it is not treated as a release; the split is attended versus
/// unattended, exactly as it already is for `gh pr merge`.
pub const PUBLISH_FORGE: [(&str, &str, &str); 5] = [
    ("gh", "release", "create"),
    ("gh", "pr", "merge"),
    ("glab", "release", "create"),
    ("glab", "mr", "merge"),
    ("charter", "change", "land"),
];

/// **The same floor, for verbs newer than the frozen recording** of [`PUBLISH_FORGE`], which the
/// corpus replays row by row. `charter skill publish` sends a person's skill to a forge (#2781),
/// and the command itself refuses without a terminal or inside a chat. This denies it earlier.
const PUBLISH_SINCE: [(&str, &str, &str); 1] = [("charter", "skill", "publish")];

/// A forge CLI's `(noun, verb)`.
type ForgeAct = (&'static str, &'static str);

/// Each [`PUBLISH_FORGE`] row of `gh` beside the same act's row for `glab`, as `(noun, verb)`
/// (#1068). Every forge row is in a pair; its test fails on one that is not.
#[cfg_attr(not(test), allow(dead_code))]
const PUBLISH_FORGE_PAIRS: [(ForgeAct, ForgeAct); 2] = [
    (("release", "create"), ("release", "create")),
    (("pr", "merge"), ("mr", "merge")),
];

/// `git tag` flags that only READ or act locally — `_TAG_HARMLESS`.
///
/// An autonomous run legitimately needs to know what the tags are, and deleting a local tag
/// publishes nothing.
pub const TAG_HARMLESS: [&str; 11] = [
    "-l",
    "--list",
    "-d",
    "--delete",
    "-n",
    "--contains",
    "--points-at",
    "--merged",
    "--no-merged",
    "-v",
    "--verify",
];

/// The remedy, identical for every trigger — the opening of every denial this guard returns but
/// one of a command that prints a stored credential, which opens with [`TOKEN_FLOOR_FIX`] (#6314).
pub const RELEASE_FLOOR_FIX: &str = "Publishing is on purlis's floor: a run with nobody watching may not cut a release. \
     `bypassPermissions` means *stop asking me*, not *stop knowing things*. Re-run this step \
     **attended**, or have a person do it. ";

/// **The opening of a refusal of a command that prints a stored credential** (#6314): the forge
/// token, or a secret from the keychain or a password manager. Refused for the same reason a
/// publish is, but it is no release, so it opens with what it is and names the way through:
/// the credential goes from a vault to the one command that needs it, and the run never holds it.
pub const TOKEN_FLOOR_FIX: &str = token::FIX;

/// `v?\d+\.\d+(?:\.\d+)?[\w.-]*`, full-match — what a version tag looks like.
///
/// Two CPython classes are spelled out rather than borrowed:
///
/// * **`\d`** is `\p{Nd}` on a `str` — every Unicode decimal digit — and the `regex` crate's is
///   the same `\p{Nd}`, so it is left as written and the fuzz alphabet carries Unicode digits to
///   measure it.
/// * **`\w`** is NOT the same. CPython's is `str.isalnum() or '_'`; the crate's is UTS#18's,
///   which counts a combining mark, a variation selector and ZWJ. #92 swept all 1,112,064
///   non-surrogate codepoints and found `[\p{L}\p{N}_]` is CPython's, with zero disagreements in
///   either direction, so that is what is written here.
///
/// `re.fullmatch` does NOT allow a trailing newline the way `$` does, so this is `\A…\z`.
fn version_tag_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"\Av?\d+\.\d+(?:\.\d+)?[\p{L}\p{N}_.\-]*\z").expect("the pattern compiles")
    })
}

/// Deny a publish when the host says nobody is watching — `_release_floor_reason`.
///
/// Keyed on TAGGING rather than on a `v*` shape. Shape-matching is narrower and reads more
/// correct — `release.yml` triggers on `v*` — but it is walked past by naming the tag
/// `release-1`, and tagging attended costs nothing. The asymmetry favours bluntness: a false stop
/// costs one re-run, a false pass costs a version number that can never be reused.
///
/// `unattended` is the host's answer, passed in rather than read: the Python takes the whole hook
/// payload and asks [`unattended`] of its `permission_mode`, and the core holds no globals.
pub fn release_floor_reason(cmd: &str, unattended: bool) -> Option<String> {
    // Read twice where a `${…}` held a blank ([`shellseg::on_either_reading`], #7709, round 4).
    let read = |cmd: &str| shellseg::on_either_reading(|| metered(cmd, unattended).0);
    said_of_a_heredoc_it_runs(cmd, read(cmd), read)
}

/// What a chat is told when only a heredoc body a program runs earned the refusal (#7880).
pub const A_HEREDOC_IT_RUNS: &str = "The words that earned this stand in a heredoc handed to an \
     interpreter (`python3 -`, `node -`), which may run commands, so purlis reads them as \
     commands. To write or change a file, write it with your editor tool (Write or Edit) instead \
     of a heredoc.";

/// `said`, the refusal of `cmd`, with [`A_HEREDOC_IT_RUNS`] after it where `cmd` hands a
/// heredoc's body to an interpreter of another language ([`crate::heredoc::LayoutLine::foreign`],
/// `python3 - <<'EOF'`) and `read` lets the line through without those bodies: then the body's
/// words, not the command, earned it. The refusal itself stands. A body a shell runs keeps the
/// answer the Python charter recorded: its lines are commands.
fn said_of_a_heredoc_it_runs(
    cmd: &str,
    said: Option<String>,
    read: impl Fn(&str) -> Option<String>,
) -> Option<String> {
    let said = said?;
    if !cmd.contains("<<") {
        return Some(said);
    }
    let layout = crate::heredoc::heredoc_layout(cmd);
    if !layout.iter().any(|l| l.body && l.foreign) {
        return Some(said);
    }
    let without: Vec<&str> = layout
        .iter()
        .filter(|l| !(l.body && l.foreign))
        .map(|l| l.text.as_str())
        .collect();
    if read(&without.join("\n")).is_some() {
        return Some(said);
    }
    Some(format!("{said} {A_HEREDOC_IT_RUNS}"))
}

/// **The floor's merge half alone** (R-115): the refusal [`release_floor_reason`] gives
/// `cmd` unattended where it merges a request, sets one to merge on its own later, or cannot be
/// read for what it does to a merge, and `None` for every other command, a tag, a release or a
/// read of the forge token included. What the merge hold reads a line as a merge by
/// ([`crate::mergehold`]), in any mode: every route the floor knows is the same act to it.
pub fn merge_reason(cmd: &str) -> Option<String> {
    let _only = OnlyMerges::on();
    let read = |cmd: &str| shellseg::on_either_reading(|| metered(cmd, true).0);
    said_of_a_heredoc_it_runs(cmd, read(cmd), read)
}

/// **The floor reads for merges alone while this lives** ([`merge_reason`]), and as it did before
/// once it is dropped, a panic's unwinding included.
struct OnlyMerges {
    outer: bool,
}

impl OnlyMerges {
    fn on() -> Self {
        Self {
            outer: ONLY_MERGES.replace(true),
        }
    }
}

impl Drop for OnlyMerges {
    fn drop(&mut self) {
        ONLY_MERGES.set(self.outer);
    }
}

std::thread_local! {
    /// Whether the floor is reading a body line that is read as commands only as a hedge
    /// ([`ReadingAHedge`]): the speculative checks of #7131 are not made on one.
    static READING_A_HEDGE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether the floor is reading a hedged body line.
fn reading_a_hedge() -> bool {
    READING_A_HEDGE.get()
}

/// **The floor reads a hedged body line while this lives**, and as it did before once dropped.
struct ReadingAHedge {
    outer: bool,
}

impl ReadingAHedge {
    fn on() -> Self {
        Self {
            outer: READING_A_HEDGE.replace(true),
        }
    }
}

impl Drop for ReadingAHedge {
    fn drop(&mut self) {
        READING_A_HEDGE.set(self.outer);
    }
}

std::thread_local! {
    /// Whether the next level the floor reads is the printed words of a program that does not
    /// print its words ([`NotItsWords`], #7709).
    static NOT_ITS_WORDS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// **The level the floor reads next is the words of a program that does not print them, joined
/// into a line**, while this lives (#7709, round 2): `jq -r 'sort_by(.iid) | .[]'` prints no
/// program `.[]`. That level reads the line for a merge spelled out, exactly as any line is read
/// (past a redirection, through an API path the shell fills in), but not for a program the shell
/// would build from it. The level takes the flag as it begins, so the levels it reads in turn (a
/// `sh -c` among those words) are read in full.
struct NotItsWords {
    outer: bool,
}

impl NotItsWords {
    fn on() -> Self {
        Self {
            outer: NOT_ITS_WORDS.replace(true),
        }
    }
}

impl Drop for NotItsWords {
    fn drop(&mut self) {
        NOT_ITS_WORDS.set(self.outer);
    }
}

std::thread_local! {
    /// Whether the next level the floor reads is a script handed to a shell or `eval`
    /// ([`HandedToAShell`], #9974's review).
    static HANDED_TO_A_SHELL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// **The level the floor reads next is a script a string hands to a shell or `eval`**, while
/// this lives (#9974's review): its text is as the line wrote it, not one the floor rebuilt, so
/// its ANSI-C quotations are the shell's to decode, and [`lines_unplaced`] asks for
/// them there as at the top. The level takes the flag as it begins, so its own readings (which
/// rebuild words and spell some characters back as ANSI-C) are not asked.
struct HandedToAShell {
    outer: bool,
}

impl HandedToAShell {
    fn on() -> Self {
        Self {
            outer: HANDED_TO_A_SHELL.replace(true),
        }
    }
}

impl Drop for HandedToAShell {
    fn drop(&mut self) {
        HANDED_TO_A_SHELL.set(self.outer);
    }
}

std::thread_local! {
    /// Whether a line the floor is reading, at this level or one around it, may change what a
    /// program's name runs ([`MayPlant`], #7982).
    static MAY_PLANT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether the line being read may change what a name runs, so no name is trusted never to run
/// its words ([`exact`]'s `never_executes`): a `PATH` it changes, or a program it plants.
fn the_line_may_plant_a_program() -> bool {
    MAY_PLANT.get()
}

/// **The line being read, or one around it, may change what a name runs**, while this lives:
/// what an outer line plants reaches the lines it runs (`export PATH=x; sh -c 'cat …'`), so a
/// level only adds to the flag, and puts it back as it was once dropped.
struct MayPlant {
    outer: bool,
}

impl MayPlant {
    fn on(plants: bool) -> Self {
        let outer = MAY_PLANT.get();
        MAY_PLANT.set(outer || plants);
        Self { outer }
    }
}

/// **Whether a line handed to a shell as one line of its script plants a program** (#7982, round
/// 2): the lines fed to one shell are one script, so what one plants (`export PATH=x`, `source
/// ./defs.sh`, a definition under a trusted name) reaches the others, though the floor reads each
/// on its own. Asked of every line before any is read, so the order the floor reads them in, and
/// the segment each comes from, change nothing. One pass over its words, no allocation and no
/// reading of the line as commands: a word that may plant, wherever it stands, counts, so it errs
/// toward trusting nothing.
fn a_fed_line_plants(line: &str) -> bool {
    the_text_may_plant(line)
        || line
            .split(|c: char| c.is_whitespace() || matches!(c, ';' | '&' | '|' | '{' | '}' | '`'))
            .map(|w| w.trim_matches(|c| matches!(c, '\'' | '"' | '(' | ')')))
            .any(|w| {
                let name = w.split(['=', '+', '[']).next().unwrap_or(w);
                let base = shellwrap::basename(w);
                names_what_a_name_runs(name)
                    || w.starts_with("--rcfile")
                    || w.starts_with("--init-file")
                    || matches!(w, "function" | "alias")
                    || w.ends_with("()")
                    || PLANTERS.contains(&base)
                    || ASSIGNERS.contains(&base)
            })
        || line.contains("()")
}

impl Drop for MayPlant {
    fn drop(&mut self) {
        MAY_PLANT.set(self.outer);
    }
}

/// Names whose value says where a program is found or what a name runs: the search path (zsh's
/// `path` array is tied to it), the shells' tables of commands, functions and aliases, and the
/// startup file a nested shell reads before its script (`BASH_ENV`, `ENV`, `ZDOTDIR`), and the
/// home it finds its startup files under (zsh's `$HOME/.zshenv`, a login bash's
/// `$HOME/.bash_profile`, fish's `$XDG_CONFIG_HOME/fish`; round 3). No list of names is
/// complete: it holds the common routes, not every spelling a shell accepts.
const WHAT_A_NAME_RUNS: [&str; 15] = [
    "PATH",
    "path",
    "commands",
    "functions",
    "aliases",
    "galiases",
    "BASH_CMDS",
    "BASH_ALIASES",
    "fpath",
    "FPATH",
    "BASH_ENV",
    "ENV",
    "ZDOTDIR",
    "HOME",
    "XDG_CONFIG_HOME",
];

/// Prefixes of names that do the same: a function bash exports to the shells it starts
/// (`BASH_FUNC_cat%%`), and what the loader runs inside any program (`LD_PRELOAD`,
/// `DYLD_INSERT_LIBRARIES`).
const WHAT_A_NAME_RUNS_PREFIXES: [&str; 3] = ["BASH_FUNC_", "LD_", "DYLD_"];

/// Whether `name`, a variable's name, is one of [`WHAT_A_NAME_RUNS`] or starts with one of
/// [`WHAT_A_NAME_RUNS_PREFIXES`].
fn names_what_a_name_runs(name: &str) -> bool {
    WHAT_A_NAME_RUNS.contains(&name)
        || WHAT_A_NAME_RUNS_PREFIXES
            .iter()
            .any(|p| name.starts_with(p))
}

/// Programs that change what a name runs, in the shell that runs them: a hashed path, a builtin
/// loaded from a file, a file or a string of definitions read in, a string run at a signal or
/// before each command (`trap … DEBUG`), zsh's `emulate … -c`, which runs its string in the
/// shell itself, and arithmetic, which assigns any name a string spells (`let "$v=x"`).
const PLANTERS: [&str; 10] = [
    "hash", "enable", "source", ".", "eval", "autoload", "zmodload", "trap", "emulate", "let",
];

/// Programs that assign the names their words spell: a `$`, a brace or a glob in such a word
/// may spell one of [`WHAT_A_NAME_RUNS`] (`v=PATH; export $v=x`), and the floor can't tell.
const ASSIGNERS: [&str; 15] = [
    "export",
    "declare",
    "typeset",
    "local",
    "readonly",
    "read",
    "printf",
    "unset",
    "integer",
    "float",
    "mapfile",
    "readarray",
    "getopts",
    "vared",
    "set",
];

/// Whether `word` holds what the shell fills in or expands before a program sees it: a `$`, a
/// backtick, a brace, or a glob character.
fn the_shell_fills_in(word: &str) -> bool {
    word.contains(['$', '`', '{', '}', '*', '?', '['])
}

/// Whether a segment may change what a later name runs (#7982): a word that assigns or names one
/// of [`WHAT_A_NAME_RUNS`] (`PATH=x`, `export PATH`, `path+=(x)`, `read -r PATH`,
/// `BASH_FUNC_cat%%=…`), a shell's own startup file (`--rcfile`, `--init-file`), a program of
/// [`PLANTERS`], or one of [`ASSIGNERS`] whose name the shell fills in (`export $v=x`,
/// `printf -v "$v" x`) or that makes a name stand for another (`declare -n`). Read as words,
/// wherever they stand, so it errs toward trusting nothing.
fn plants_a_program(toks: &[String]) -> bool {
    let names = toks.iter().any(|w| {
        let name = w.split(['=', '+', '[']).next().unwrap_or(w);
        names_what_a_name_runs(name)
            || w.starts_with("--rcfile")
            || w.starts_with("--init-file")
            || the_text_assigns_a_name_it_spells(w)
    });
    if names || a_test_does_arithmetic(toks.iter().map(String::as_str)) {
        return true;
    }
    // The program is placed only where a word could be one: placing it costs a pass over the
    // segment, and the floor reads every segment at every level.
    let could_be = |list: &[&str]| {
        toks.iter().any(|w| {
            let base = shellwrap::basename(w);
            list.iter().any(|p| base.eq_ignore_ascii_case(p))
        })
    };
    if !could_be(&PLANTERS) && !could_be(&ASSIGNERS) {
        return false;
    }
    let (prog, _, argv) = shellwrap::split_env(toks);
    let prog = base_lower(&prog);
    if PLANTERS.contains(&prog.as_str()) {
        return true;
    }
    if !ASSIGNERS.contains(&prog.as_str()) {
        return false;
    }
    let args = argv.get(1..).unwrap_or(&[]);
    // `printf` assigns only with `-v`; it otherwise prints its words.
    if prog == "printf" && !args.iter().any(|w| w.starts_with("-v")) {
        return false;
    }
    // A nameref (`declare -n r=PATH`) or an integer (whose value is arithmetic, which may assign
    // any name) stands for a name the floor does not read.
    let flagged = matches!(prog.as_str(), "declare" | "typeset" | "local")
        && args
            .iter()
            .any(|w| w.starts_with(['-', '+']) && w[1..].contains(['n', 'i']));
    flagged
        || args.iter().any(|w| {
            let target = w.split_once('=').map_or(w.as_str(), |(name, _)| name);
            the_shell_fills_in(target)
        })
}

/// Whether `byte` may be part of a shell variable's name.
fn an_identifier_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// **Whether the text, read whole, assigns a name of [`WHAT_A_NAME_RUNS`] anywhere in a word**
/// (#7982, round 2): where no word starts with it, so [`plants_a_program`] misses it. A string
/// some program runs later (`trap 'export PATH=x' DEBUG`), zsh's `${PATH::=x}`, a brace's list
/// (`export {PATH,X}=x`), a name split by quotes (`export P''ATH=x`). One pass, no allocation:
/// quotes and backslashes are stepped through as the shell removes them, and a name counts where
/// an assignment follows it (`=`, `+=`, `[`, a brace's `,` or `}`), where `${` opens it, or, for a
/// prefix such as `BASH_FUNC_`, anywhere. A name read with `$` (`$PATH`) assigns nothing.
fn the_text_assigns_what_a_name_runs(text: &str) -> bool {
    const LONGEST: usize = 16;
    let bytes = text.as_bytes();
    let see_through = |b: u8| matches!(b, b'\'' | b'"' | b'\\');
    let mut i = 0;
    while i < bytes.len() {
        if !an_identifier_byte(bytes[i]) {
            i += 1;
            continue;
        }
        // The bytes right before the name say whether `$` reads it or `${` opens it: `$"PATH"`
        // and `$'PATH'` are quoted words, which an `export` may assign.
        let read_with_dollar = i > 0 && bytes[i - 1] == b'$';
        let opened_by_brace = i > 1 && bytes[i - 1] == b'{' && bytes[i - 2] == b'$';
        // The name, its first bytes kept, quotes stepped through.
        let mut name = [0u8; LONGEST];
        let mut len = 0;
        while i < bytes.len() && (an_identifier_byte(bytes[i]) || see_through(bytes[i])) {
            if an_identifier_byte(bytes[i]) {
                if len < LONGEST {
                    name[len] = bytes[i];
                }
                len += 1;
            }
            i += 1;
        }
        if read_with_dollar {
            continue;
        }
        let kept = &name[..len.min(LONGEST)];
        let prefixed = WHAT_A_NAME_RUNS_PREFIXES
            .iter()
            .any(|p| kept.starts_with(p.as_bytes()));
        let named = len <= LONGEST && WHAT_A_NAME_RUNS.iter().any(|n| n.as_bytes() == kept);
        // Arithmetic allows blanks before its `=` (`(( PATH = 0 ))`).
        let mut after = i;
        while matches!(bytes.get(after), Some(b' ' | b'\t')) {
            after += 1;
        }
        let assigned = opened_by_brace
            || matches!(bytes.get(i), Some(b'[' | b',' | b'}'))
            || bytes.get(after) == Some(&b'=')
            || (bytes.get(after) == Some(&b'+') && bytes.get(after + 1) == Some(&b'='));
        if prefixed || (named && assigned) {
            return true;
        }
    }
    false
}

/// The operators of `[[ … ]]` whose sides are arithmetic, which bash evaluates as it does `(( ))`.
const ARITHMETIC_TESTS: [&str; 6] = ["-eq", "-ne", "-lt", "-le", "-gt", "-ge"];

/// Whether `words` hold a `[[` and one of [`ARITHMETIC_TESTS`]: `[[ x -eq 0 ]]` evaluates `x`,
/// whose value may assign any name (#7982, round 3).
fn a_test_does_arithmetic<'a>(mut words: impl Iterator<Item = &'a str>) -> bool {
    let (mut opened, mut compared) = (false, false);
    words.any(|w| {
        opened |= w == "[[";
        compared |= ARITHMETIC_TESTS.contains(&w);
        opened && compared
    })
}

/// **Whether the text holds what may assign a name it spells, which the floor can't read**
/// (#7982, round 3): arithmetic (`((`, `$((`, `$[`, a subscript `a[x]` or an offset `${s:x}`
/// that is not a number), whose names are read again as arithmetic, so `x='PATH=0'; (( x ))`
/// sets `PATH`; zsh's `::=`, which assigns where it stands; and zsh's flag groups (`${(P)v}`,
/// `${(e)u}`), which name a variable indirectly or expand a string again. One pass that stops
/// only at a `(`, a `[` or a `:`, no allocation: it is asked of every word at every level.
fn the_text_assigns_a_name_it_spells(text: &str) -> bool {
    let bytes = text.as_bytes();
    let at = |k: Option<usize>| k.and_then(|k| bytes.get(k)).copied();
    bytes.iter().enumerate().any(|(k, &b)| {
        let (before, after) = (at(k.checked_sub(1)), at(Some(k + 1)));
        match b {
            // `((`, `$((`, and zsh's flag group `${(`.
            b'(' => {
                before == Some(b'(') || (before == Some(b'{') && at(k.checked_sub(2)) == Some(b'$'))
            }
            // `$[`, or a subscript that is not a number (`a[x]`, `a[$v]`).
            b'[' => {
                before == Some(b'$')
                    || (before.is_some_and(an_identifier_byte)
                        && !matches!(after, Some(b'0'..=b'9' | b'@' | b'*' | b']') | None))
            }
            // zsh's `::=`, or an offset that is not a number (`${s:x}`): the name before the `:`
            // is opened by `${`. The name's run is walked back once, as only one `:` follows it.
            b':' => {
                (after == Some(b':') && at(Some(k + 2)) == Some(b'='))
                    || (!matches!(after, Some(b'-' | b'=' | b'+' | b'?' | b':') | None) && {
                        let start = bytes[..k]
                            .iter()
                            .rposition(|&c| !an_identifier_byte(c))
                            .map_or(0, |p| p + 1);
                        start < k
                            && start >= 2
                            && bytes[start - 1] == b'{'
                            && bytes[start - 2] == b'$'
                    })
            }
            _ => false,
        }
    })
}

/// Whether the text, read whole, may change what a name runs where no word starts with the name
/// ([`the_text_assigns_what_a_name_runs`], [`the_text_assigns_a_name_it_spells`], and a test
/// that does arithmetic).
fn the_text_may_plant(text: &str) -> bool {
    the_text_assigns_what_a_name_runs(text)
        || the_text_assigns_a_name_it_spells(text)
        || (text.contains("[[") && a_test_does_arithmetic(text.split_whitespace()))
}

/// A handler a shell runs for a name it can't find, with that name and its words (zsh's, and
/// bash 4's spelling): defined on the line, it runs whatever a name the floor trusts stands for
/// where `PATH` doesn't hold it (#7982, round 2).
const NOT_FOUND_HANDLERS: [&str; 2] = ["command_not_found_handler", "command_not_found_handle"];

/// What a segment defines as a function or an alias that may stand in for a name the floor
/// trusts ([`trusted_names_it_defines`]).
#[derive(Debug, Default, PartialEq, Eq)]
struct StandIns {
    /// The trusted names it defines, each a base name of a fixed list: a name the floor trusts
    /// never to run its words, a wrapper it steps over on the way to one, or a handler of
    /// [`NOT_FOUND_HANDLERS`].
    names: Vec<String>,
    /// It defines a name the shell fills in (`$n() { … }`, `alias $n=…`), which may be any.
    filled: bool,
}

/// The names a segment defines as a function or an alias that the floor trusts never to run
/// their words, or steps over on the way to one ([`exact::is_a_trusted_name`]), or that a shell
/// runs for a name it can't find, each a stand-in that may run them (#7982): `cat() { eval
/// "$*"; }`, `function git { … }`, zsh's `function cat grep { … }` and `cat grep () { … }`,
/// `alias purlis='sh -c'`, `command_not_found_handler() { "$@"; }`; and whether one of its
/// names is filled in by the shell (`$n() { … }`).
fn trusted_names_it_defines(toks: &[String]) -> StandIns {
    let word = |k: usize| toks.get(k).map(String::as_str);
    let keyword = |k: usize| {
        word(k).is_some_and(|w| w != "function" && shellwrap::SHELL_KEYWORDS.contains(&w))
    };
    let mut names: Vec<&str> = Vec::new();
    let mut at = 0;
    loop {
        while keyword(at) {
            at += 1;
        }
        if word(at) == Some("function") {
            at += 1;
            while let Some(w) = word(at).filter(|w| !matches!(*w, "{" | "(" | "((")) {
                names.push(w);
                at += 1;
            }
            if word(at) == Some("(") && word(at + 1) == Some(")") {
                at += 2;
            }
            continue;
        }
        let mut end = at;
        while word(end).is_some_and(|w| w != "(" && !keyword(end)) {
            end += 1;
        }
        if end == at || word(end) != Some("(") || word(end + 1) != Some(")") {
            break;
        }
        names.extend(toks.get(at..end).unwrap_or(&[]).iter().map(String::as_str));
        at = end + 2;
    }
    let (prog, _, argv) = if toks
        .iter()
        .any(|w| shellwrap::basename(w).eq_ignore_ascii_case("alias"))
    {
        shellwrap::split_env(toks)
    } else {
        Default::default()
    };
    if base_lower(&prog) == "alias" {
        names.extend(
            argv.iter()
                .skip(1)
                .filter_map(|def| def.split_once('=').map(|(name, _)| name)),
        );
    }
    let filled = names.iter().any(|name| the_shell_fills_in(name));
    // The base name, one of a fixed list, is what a refusal quotes: never the chat's spelling.
    let names = names
        .into_iter()
        .map(base_lower)
        .filter(|base| {
            exact::is_a_trusted_name(base) || NOT_FOUND_HANDLERS.contains(&base.as_str())
        })
        .collect();
    StandIns { names, filled }
}

/// **Whether the line may call a forge through a stand-in it defines** (#7982, round 2): it names
/// a forge CLI (`gh`, `glab`, read through quotes and backslashes, in any case), or holds a word
/// the shell fills in from outside the definition's own words (`$X`, `$(…)`, `${…}`, a backtick,
/// `<(…)`). The words a function is handed (`"$@"`, `$*`, `$1`) are none: they are the caller's,
/// and a caller is read as any other line. One pass, no allocation.
fn the_line_may_reach_a_forge(text: &str) -> bool {
    names_a_forge_cli(text, true)
}

/// Whether `text` names `gh` or `glab` as a word, read through quotes and backslashes, in any
/// case; and, where `fills`, whether it holds a word the shell fills in from outside
/// ([`the_line_may_reach_a_forge`]).
fn names_a_forge_cli(text: &str, fills: bool) -> bool {
    names_a_cli(text, fills, &["gh", "glab"])
}

/// Whether `text` names one of `names` (lower-case, at most eight letters) as a word, read
/// through quotes and backslashes, in any case; and, where `fills`, whether it holds a word the
/// shell fills in from outside ([`the_line_may_reach_a_forge`]).
fn names_a_cli(text: &str, fills: bool, names: &[&str]) -> bool {
    let bytes = text.as_bytes();
    let see_through = |b: u8| matches!(b, b'\'' | b'"' | b'\\');
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        match b {
            b'`' if fills => return true,
            b'$' if fills => {
                if matches!(bytes.get(i + 1), Some(b'(' | b'{' | b'[' | b'\'' | b'"'))
                    || bytes
                        .get(i + 1)
                        .is_some_and(|n| n.is_ascii_alphabetic() || *n == b'_')
                {
                    return true;
                }
                i += 1;
            }
            b'<' | b'>' if fills && bytes.get(i + 1) == Some(&b'(') => return true,
            _ if an_identifier_byte(b) => {
                // A name, quotes stepped through, compared with each of `names` in any case.
                let mut name = [0u8; 8];
                let mut len = 0;
                while i < bytes.len() && (an_identifier_byte(bytes[i]) || see_through(bytes[i])) {
                    if an_identifier_byte(bytes[i]) {
                        if len < name.len() {
                            name[len] = bytes[i].to_ascii_lowercase();
                        }
                        len += 1;
                    }
                    i += 1;
                }
                if len <= name.len() && names.iter().any(|n| n.as_bytes() == &name[..len]) {
                    return true;
                }
            }
            _ => i += 1,
        }
    }
    false
}

/// The rows of [`PUBLISH_FORGE`] that merge a request rather than cut a release.
const MERGE_ROWS: [(&str, &str, &str); 3] = [
    ("gh", "pr", "merge"),
    ("glab", "mr", "merge"),
    ("charter", "change", "land"),
];

std::thread_local! {
    /// Whether the floor reads only for merges on this thread ([`merge_reason`]).
    static ONLY_MERGES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether the floor is reading for merges alone ([`merge_reason`]).
fn only_merges() -> bool {
    ONLY_MERGES.get()
}

/// **Reads with `cwd`, the hook payload's working directory, as the directory a relative path in
/// the line is opened against** (#7195): a request edit's `--input body.json` is the file gh
/// opens in the shell's directory, which only the payload knows. Without it, or where the line
/// is not one sole call ([`is_sole_call`]), a body is unread.
pub fn in_directory<R>(cwd: &str, read: impl FnOnce() -> R) -> R {
    let given = (!cwd.is_empty()).then(|| std::path::PathBuf::from(cwd));
    let outer = DIRECTORY.replace(given);
    let _restore = RestoreDirectory(outer);
    read()
}

/// Puts the directory [`in_directory`] replaced back, a panic's unwinding included.
struct RestoreDirectory(Option<std::path::PathBuf>);

impl Drop for RestoreDirectory {
    fn drop(&mut self) {
        DIRECTORY.replace(self.0.take());
    }
}

#[cfg(test)]
std::thread_local! {
    /// Set by a test, the floor panics inside its reading, once [`metered`] has begun it: the
    /// seam that shows a reading a panic ended leaves nothing behind for the next (#9256).
    pub(crate) static PANICS_IN_THE_READING: std::cell::Cell<bool> =
        const { std::cell::Cell::new(false) };
}

std::thread_local! {
    /// The directory the hook's payload says the shell is in ([`in_directory`]).
    static DIRECTORY: std::cell::RefCell<Option<std::path::PathBuf>> =
        const { std::cell::RefCell::new(None) };
    /// Whether the line being read is one sole call ([`is_sole_call`], set by [`metered`]).
    static SOLE_CALL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Where a relative path in the line is opened: the payload's directory. Only a line that is
/// one sole call ([`is_sole_call`]) has its bodies read, and no `cd` can come before that.
fn directory_the_line_runs_in() -> Option<std::path::PathBuf> {
    DIRECTORY.with_borrow(Clone::clone)
}

/// Whether the line being read lets a request edit's body be read ([`is_sole_call`]).
fn bodies_are_readable() -> bool {
    SOLE_CALL.get()
}

/// **Whether `cmd` is one `gh` or `glab` call and nothing else** (#7195): one command line (a
/// heredoc's body aside; a backslash and a newline join lines as the shell does), behind env
/// assignments only, with no `;`, `&`, `|`, parenthesis, backtick, `$(`, `${` that is not a
/// parameter's or `$'` outside a single quote, no quote left open and no backslash ending the
/// line. An output redirection (`>f`, `2>&1`, `&>f`) is no command: only a `&` that is not part
/// of one holds. A line that is anything else may run something first (a `cd`, an `eval`, a
/// `source`, a function, an alias) or feed the call another stdin, so a request body is not read
/// from it. Read off the text and failing closed: a doubt is `false`.
fn is_sole_call(cmd: &str) -> bool {
    let layout = crate::heredoc::heredoc_layout(cmd);
    if !layout
        .first()
        .is_some_and(|l| !l.body && !l.text.trim().is_empty())
    {
        return false;
    }
    // The command's own lines, a heredoc's body aside, joined as the shell reads them. A line
    // that ends on a backslash and runs into a body is not read: what joins it is not here.
    let mut lines: Vec<&str> = Vec::new();
    for (i, l) in layout.iter().enumerate() {
        if l.body {
            continue;
        }
        if l.text.ends_with('\\') && layout.get(i + 1).is_some_and(|n| n.body) {
            return false;
        }
        lines.push(&l.text);
    }
    let text: Vec<char> = lines.join("\n").chars().collect();
    let mut words: Vec<String> = Vec::new();
    let mut word = String::new();
    let mut quote: Option<char> = None;
    // A newline outside a quote ends the command: only blanks may follow it.
    let mut ended = false;
    let mut i = 0usize;
    while i < text.len() {
        let c = text[i];
        let next = text.get(i + 1).copied();
        i += 1;
        if ended && !c.is_whitespace() {
            return false;
        }
        // `${` runs a command in the current shell in bash 5.3 (`${ cmd; }`, `${| cmd; }`),
        // quoted or not: only a parameter's name or a special parameter may follow it.
        if c == '$' && next == Some('{') && quote != Some('\'') {
            let after = text.get(i + 1).copied();
            if !after.is_some_and(|a| a.is_ascii_alphanumeric() || "_#?@*!$-".contains(a)) {
                return false;
            }
        }
        match quote {
            Some('\'') => {
                if c == '\n' {
                    return false;
                }
                quote = (c != '\'').then_some('\'');
                word.push(c);
            }
            Some(_) => match c {
                '`' | '\n' => return false,
                '$' if next == Some('(') => return false,
                '\\' => {
                    // A backslash and a newline are no text at all, in a quote or out of one.
                    if next == Some('\n') {
                        i += 1;
                        continue;
                    }
                    word.push(c);
                    let Some(n) = next else {
                        return false;
                    };
                    i += 1;
                    word.push(n);
                }
                '"' => {
                    quote = None;
                    word.push(c);
                }
                _ => word.push(c),
            },
            None => match c {
                // An output redirection is harmless: `2>&1`, `>&2` and `&>file`, `&>>file`. Any
                // other `&` backgrounds the call or chains it.
                '&' if word.ends_with('>') && next.is_some_and(|n| n.is_ascii_digit()) => {
                    word.push(c);
                }
                '&' if word.is_empty() && next == Some('>') => word.push(c),
                ';' | '&' | '|' | '(' | ')' | '`' => return false,
                '$' if next == Some('\'') => return false,
                '\\' => {
                    if next == Some('\n') {
                        i += 1;
                        continue;
                    }
                    word.push(c);
                    let Some(n) = next else {
                        return false;
                    };
                    i += 1;
                    word.push(n);
                }
                '\'' | '"' => {
                    quote = Some(c);
                    word.push(c);
                }
                '\n' => {
                    if !word.is_empty() {
                        words.push(std::mem::take(&mut word));
                    }
                    ended = true;
                }
                c if c.is_whitespace() => {
                    if !word.is_empty() {
                        words.push(std::mem::take(&mut word));
                    }
                }
                _ => word.push(c),
            },
        }
    }
    if quote.is_some() {
        return false;
    }
    if !word.is_empty() {
        words.push(word);
    }
    let is_assignment = |w: &String| {
        w.split_once('=').is_some_and(|(name, _)| {
            !name.is_empty()
                && !name.starts_with(|c: char| c.is_ascii_digit())
                && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        })
    };
    words
        .iter()
        .find(|w| !is_assignment(w))
        .is_some_and(|w| w == "gh" || w == "glab")
}

/// [`release_floor_reason`], and how many bytes of text the floor read on the way, every level
/// counted ([`Work`]): kept for the length of a [`keeping_readings`] where the reading is a whole
/// line's own, and read afresh otherwise.
fn metered(cmd: &str, unattended: bool) -> (Option<String>, usize) {
    let Some(asked) = KeptAsk::now(cmd, unattended) else {
        return metered_afresh(cmd, unattended);
    };
    let hit = KEPT.with_borrow(|kept| {
        kept.as_ref()
            .and_then(|kept| kept.iter().find(|reading| reading.asked == asked))
            .map(|reading| (reading.said.clone(), reading.read, reading.met))
    });
    if let Some((said, read, met)) = hit {
        met.report();
        return (said, read);
    }
    let (((said, read), unread), met) =
        shellseg::met_within(|| shellseg::unread_within(|| metered_afresh(cmd, unattended)));
    let met = MetByAReading {
        unread,
        met,
        nested_too_deep: NESTED_TOO_DEEP.get(),
    };
    KEPT.with_borrow_mut(|kept| {
        if let Some(kept) = kept {
            if kept.len() >= READINGS_KEPT {
                kept.remove(0);
            }
            kept.push(KeptReading {
                asked,
                said: said.clone(),
                read,
                met,
            });
        }
    });
    (said, read)
}

/// **Each whole line's reading by the floor is read once while `read` runs, however often it is
/// asked for** (#10081): the merge hold reads a line on every one of its readings
/// ([`crate::shellseg::on_both_readings`]), each time through [`merge_reason`], whose own
/// [`crate::shellseg::on_either_reading`] has already read the line on each of those readings.
/// A 64 KiB commit message was read through the floor sixteen times by one hold, where eight
/// readings differ.
///
/// A reading is a function of the line and of what the readers read it with (the readings of
/// [`crate::shellseg::reading_now`], whether unattended, whether for merges alone, the directory
/// of the payload), all of which key what is kept; it is kept only where it is the whole line's
/// own, with no level around it ([`KeptAsk::now`]). What a reading reports to the readers around
/// it ([`MetByAReading`]) is reported again on each hit, as [`crate::shellseg::segment_readings`]
/// does. Nests: inside another, `read` keeps to the outer one's readings. Nothing is kept once
/// the outermost ends, a panic's unwinding included.
///
/// **A file the floor reads from disk (`--input`) is not in the key** ([`KeptAsk`]): a kept
/// reading answers for the file as it was when first read. So a keep must not outlive one
/// [`crate::mergehold::held`] call: a later ask of the same line has to read the file again.
pub fn keeping_readings<T>(read: impl FnOnce() -> T) -> T {
    struct Forget(bool);
    impl Drop for Forget {
        fn drop(&mut self) {
            if self.0 {
                KEPT.set(None);
            }
        }
    }
    let outermost = KEPT.with_borrow_mut(|kept| {
        let outermost = kept.is_none();
        if outermost {
            *kept = Some(Vec::new());
        }
        outermost
    });
    let _forget = Forget(outermost);
    read()
}

/// How many readings one [`keeping_readings`] keeps: a line and its line with the defaults
/// taken, each on the four readings a hold reads it on, with room to spare.
const READINGS_KEPT: usize = 16;

/// What a kept reading answered for ([`keeping_readings`]): the line, and everything else the
/// floor reads it with but the files it reads from disk (`--input`), which is why no keep outlives
/// one [`crate::mergehold::held`] call.
#[derive(Clone, PartialEq, Eq)]
struct KeptAsk {
    cmd: String,
    unattended: bool,
    only_merges: bool,
    reading: shellseg::ReadingNow,
    directory: Option<std::path::PathBuf>,
}

impl KeptAsk {
    /// The ask of reading `cmd` now, where a reading of it may be kept: inside a
    /// [`keeping_readings`], as a whole line's own reading, with no level of the floor around it
    /// whose state the reading would take in.
    fn now(cmd: &str, unattended: bool) -> Option<Self> {
        let keeping = KEPT.with_borrow(Option::is_some);
        let a_level_around = WORK.get().is_some()
            || reading_a_hedge()
            || NOT_ITS_WORDS.get()
            || HANDED_TO_A_SHELL.get()
            || the_line_may_plant_a_program()
            || NESTED_TOO_DEEP.get()
            || merge::brace_ccl_may_be_on()
            || split::a_level_is_read();
        (keeping && !a_level_around).then(|| Self {
            cmd: cmd.to_owned(),
            unattended,
            only_merges: only_merges(),
            reading: shellseg::reading_now(),
            directory: directory_the_line_runs_in(),
        })
    }
}

/// What a reading reported to the readers around it, which a kept one reports again on a hit.
#[derive(Clone, Copy)]
struct MetByAReading {
    /// A part of the line not read whole ([`shellseg::unread_within`]).
    unread: Option<shellseg::Unread>,
    /// What [`shellseg::on_either_reading`] reads again for ([`shellseg::Met`]).
    met: shellseg::Met,
    /// A reading past [`MAX_NEST`] nobody asked about ([`nested_too_deep`]).
    nested_too_deep: bool,
}

impl MetByAReading {
    fn report(self) {
        shellseg::report_unread(self.unread);
        self.met.report();
        if self.nested_too_deep {
            NESTED_TOO_DEEP.set(true);
        }
    }
}

/// A reading [`keeping_readings`] kept.
struct KeptReading {
    asked: KeptAsk,
    said: Option<String>,
    read: usize,
    met: MetByAReading,
}

std::thread_local! {
    /// The readings kept while a [`keeping_readings`] runs on this thread, and `None` outside one.
    static KEPT: std::cell::RefCell<Option<Vec<KeptReading>>> =
        const { std::cell::RefCell::new(None) };
}

/// [`metered`], read afresh.
fn metered_afresh(cmd: &str, unattended: bool) -> (Option<String>, usize) {
    read_afresh();
    let outer = WORK.replace(Some(Work {
        read: 0,
        allowed: cmd.len().saturating_mul(WORK_FACTOR) + WORK_SLACK,
    }));
    let outer_cut = CUT_SHORT.replace(false);
    // A level nested in a reading keeps the outer line's answer: a call inside `bash -c` is not
    // the sole command of the line it stands in.
    let sole = SOLE_CALL.replace(if outer.is_some() {
        SOLE_CALL.get()
    } else {
        is_sole_call(cmd)
    });
    let outer_scripts = SCRIPTS_READ.take();
    let _restore = RestoreMeter {
        work: outer,
        cut: outer_cut,
        sole,
        scripts: Some(outer_scripts),
    };
    let said = floor(cmd, unattended, 0);
    // **A reading cut short never ends as an allow** (#7245, round 4): whichever way a limit
    // was crossed (the work meter, the depth, the nesting), it set this flag, and no one clears
    // it but this function. A level that swallowed its own refusal still ends here as one.
    let said = closed_on_a_cutoff(said, CUT_SHORT.get(), unattended);
    let read = WORK.get().map_or(0, |work| work.read);
    (said, read)
}

/// Notes that the floor read a line afresh ([`metered_afresh`]), as `floor_readings_afresh`
/// answers it. Only a test build notes it.
fn read_afresh() {
    #[cfg(any(test, feature = "test-support"))]
    READ_AFRESH.set(READ_AFRESH.get() + 1);
}

#[cfg(any(test, feature = "test-support"))]
std::thread_local! {
    /// How many times this thread's floor has read a line afresh ([`read_afresh`]).
    static READ_AFRESH: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// **For tests only**: how many times the floor has read a line afresh on this thread, each
/// level of a nested reading counted, kept readings ([`keeping_readings`]) not. A reading is a
/// pure function of what it is asked, so a test counts what a keep spares directly, whatever the
/// machine's load (#10136).
#[cfg(any(test, feature = "test-support"))]
pub fn floor_readings_afresh() -> usize {
    READ_AFRESH.get()
}

/// Puts back what [`metered`] replaced, a panic's unwinding included: a reading a panic ended
/// must not leave the next one nested in it, with its meter and its sole-call answer (#9256).
struct RestoreMeter {
    work: Option<Work>,
    cut: bool,
    sole: bool,
    scripts: Option<std::collections::HashSet<(String, usize, bool, bool)>>,
}

impl Drop for RestoreMeter {
    fn drop(&mut self) {
        SCRIPTS_READ.replace(self.scripts.take().unwrap_or_default());
        SOLE_CALL.set(self.sole);
        CUT_SHORT.set(self.cut);
        WORK.set(self.work);
    }
}

/// `said`, or the unreadable refusal where a limit cut the reading short and nothing said so.
fn closed_on_a_cutoff(said: Option<String>, cut: bool, unattended: bool) -> Option<String> {
    said.or_else(|| {
        (unattended && cut).then(|| format!("{RELEASE_FLOOR_FIX}{}", merge::UNREADABLE))
    })
}

std::thread_local! {
    /// The scripts the floor has read in this reading, with the depth and whether as a hedge:
    /// one that was read and let through is not read again ([`first_read_of_script`]).
    static SCRIPTS_READ: std::cell::RefCell<std::collections::HashSet<(String, usize, bool, bool)>> =
        std::cell::RefCell::new(std::collections::HashSet::new());
}

/// Whether `script` is read now for the first time at `depth` in this reading, as a hedge or
/// not, and with a line around it that may plant a program or not ([`MayPlant`]): a script let
/// through where no name was planted is read again where one may be. A script that refused is
/// never asked about twice, since the reading ends at its refusal.
fn first_read_of_script(script: &str, depth: usize) -> bool {
    SCRIPTS_READ.with(|read| {
        read.borrow_mut().insert((
            script.to_owned(),
            depth,
            reading_a_hedge(),
            the_line_may_plant_a_program(),
        ))
    })
}

std::thread_local! {
    /// Whether any reading on this thread was cut short by a limit since [`metered`] began it.
    /// Set by every limit, cleared by none but `metered`, so a reading that did not finish can
    /// never fall through to "nothing to refuse".
    static CUT_SHORT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// How many times its own length the floor reads of one command, every level it reads in
/// (#1409): a substitution, a shell's script, an alias's expansion, the words fed to a shell.
/// Each level is read whole, so a long line nested deep is read once per level; past this many
/// times its length, plus [`WORK_SLACK`], the line is refused as one the floor cannot read.
/// Keeps the floor's whole reading linear in the line however deep it nests, and fails closed.
pub const WORK_FACTOR: usize = 6;

/// What the floor may read of any command beyond [`WORK_FACTOR`] times its length, so a short
/// command is read to its last level however it nests.
pub const WORK_SLACK: usize = 64 * 1024;

/// The floor's reading of one command so far: the bytes it has read at every level, and how
/// many it may ([`WORK_FACTOR`]).
#[derive(Clone, Copy)]
struct Work {
    read: usize,
    allowed: usize,
}

std::thread_local! {
    /// The command the floor is reading on this thread, metered ([`metered`]). `None` outside
    /// a reading: a level read on its own is not metered.
    static WORK: std::cell::Cell<Option<Work>> = const { std::cell::Cell::new(None) };
}

/// Counts `text` as read at one more level, and whether the floor may still read it.
fn may_read(text: &str) -> bool {
    let may = WORK.with(|work| match work.get() {
        Some(mut now) => {
            now.read = now.read.saturating_add(text.len());
            work.set(Some(now));
            now.read <= now.allowed
        }
        None => true,
    });
    if !may {
        CUT_SHORT.set(true);
    }
    may
}

/// How many commands deep the floor reads a command inside a command — a shell's script, an
/// alias's expansion, the words fed to a shell's stdin (#866).
///
/// Past it the line is refused as one the floor cannot read. No real command nests this deep,
/// and without a bound a line nested thousands deep would exhaust the stack: a hook that dies
/// without answering is an allow. The bound also keeps the cost linear in the line, since each
/// level reads a shorter string than the one around it.
pub const MAX_DEPTH: usize = crate::guardcaps::MAX_COMMAND_DEPTH;

/// [`release_floor_reason`] at `depth` commands in.
///
/// Inside backticks the shell turns `\$` into `$`, so what the lexer kept as an escaped dollar is
/// an expansion in the substitution it runs (#7423): where the line as written is let through,
/// it is read as that shell reads it too. A refusal of the line as written is the one said.
pub(crate) fn floor(cmd: &str, unattended: bool, depth: usize) -> Option<String> {
    #[cfg(test)]
    assert!(
        !PANICS_IN_THE_READING.get(),
        "the floor panics on purpose inside its reading (a test's seam)"
    );
    // zsh's `BRACE_CCL` makes a brace with no comma an expansion, wherever this line or one
    // around it may turn it on (#9562's second review).
    let _ccl = merge::BraceCcl::for_line(cmd);
    let said = floor_as_written(cmd, unattended, depth);
    if said.is_some() || !unattended || depth > MAX_DEPTH {
        return said;
    }
    // An expansion that may give a blank splits the word it stands in, so
    // `gh${IFS}pr${IFS}merge 5` and `gh${PS4#?}pr${PS4#?}merge 5` are read with a blank there too
    // (#7750, round 2).
    if let Some(split) = split::blanks(cmd)
        && let Some(said) = floor(&split, unattended, depth + 1)
    {
        return Some(said);
    }
    // An unquoted heredoc a shell runs is handed on with its `\$` as `$` (round 2).
    if let Some(expanded) = split::heredocs_expanded(cmd)
        && let Some(said) = floor(&expanded, unattended, depth + 1)
    {
        return Some(said);
    }
    rewrite_backticks(cmd).and_then(|rewritten| {
        // The rewritten reading is one level in, where the text is not read whole again: it
        // keeps what the text as written may plant (#7982, round 3).
        let _plants = MayPlant::on(depth == 0 && the_text_may_plant(cmd));
        floor(&rewritten, unattended, depth + 1)
    })
}

/// What a refusal by [`lines_unplaced`] adds.
const LINES_UNPLACED: &str = "A quote in it is never closed, or it ends in a backslash, and a \
     heredoc or a line ending in backslashes stands before that, so purlis can't tell where its \
     lines begin. Close the quote, or write the script to a file and run the file.";

/// **Whether `cmd` does not lex, its lines cannot be placed, and it may name a command the
/// floor holds** (#9829's review; every held verb since #9899's).
///
/// A text that does not lex is read line by line, and bash runs each finished line before it
/// meets what is left open. That split is exact only where nothing before a line can move where
/// the line starts. Two things can, and the fallback does not read them as a shell does: a
/// heredoc, whose layout in such a text is made by a split that knows no comment, so a quote in
/// a later comment joins lines or turns them into body; and a run of backslashes before a
/// newline, which the fallback takes for a continuation however many stand there. Where either
/// is in the text, a held command it names is refused as unreadable, unattended only (the
/// floor says nothing attended), as the plane-root guard refuses an unread line that may name
/// git. A heredoc moves a line only through a comment, so it counts only with a `#` in the
/// text, and the text is asked again with its comments blanked (a quote in a comment before
/// the heredoc hides its opener from the layout, and the lexer reads no body).
///
/// The command is read as words ([`may_name_a_held_verb`]): a program the floor holds a command
/// of, spelled as one through quotes and backslashes, and that command's words; a word the shell
/// fills in beside them; or an ANSI-C quotation. `runs`
/// is `cmd` without the heredoc bodies no shell runs: a script that lexes once those are taken
/// out (a commit message in a heredoc) is read as before. `as_written` says `cmd` is the text the
/// floor was handed, not one of its own readings of it.
///
/// Any other such text is read in order as a shell reads it ([`placed_text`], #10226). Where that
/// places every line, the floor reads the text so placed ([`Unplaced::ReadAs`]). Where it can't,
/// a text of which the shell may build a word that no letter in it spells
/// ([`shellwrap::builds_a_word_unspelled`]) is refused whatever it names: such spellings can't be
/// listed, so none is looked for. So is one that hands a shell a script none of its words spell
/// ([`shellwrap::hands_a_shell_a_script_unread`], #10548), as in a text that lexes.
///
/// **An accepted limit** (#10036): a command whose every word is a variable (`$cmd $args`) is
/// let through where nothing else in the text names a held command. Refusing it would refuse
/// every script with such a line in these texts, whatever it runs.
fn lines_unplaced(cmd: &str, runs: &str, as_written: bool) -> Unplaced {
    let heredoc = cmd.contains("<<") && cmd.contains('#');
    if !heredoc && !cmd.contains("\\\\\n") {
        return Unplaced::No;
    }
    let named = may_name_a_held_verb(cmd, as_written);
    if !named
        && !shellwrap::builds_a_word_unspelled(cmd)
        && !shellwrap::hands_a_shell_a_script_unread(cmd)
    {
        return Unplaced::No;
    }
    let unlexed = |runs: &str| shellseg::lex(&shellseg::unbacktick(runs)).is_err();
    let unplaced = unlexed(runs)
        || (heredoc
            && [true, false].into_iter().any(|doubtful| {
                let blanked = shellseg::comments_blanked(cmd, doubtful);
                unlexed(&crate::heredoc::commands_a_shell_runs_without_the_hedge(
                    &blanked,
                ))
            }));
    if !unplaced {
        return Unplaced::No;
    }
    if named {
        return Unplaced::Refused;
    }
    placed(cmd).map_or(Unplaced::Refused, Unplaced::ReadAs)
}

/// [`placed_text`], where it lexes: the text to read in place of one whose lines the lexer cannot
/// place. The plane-root guard asks it too.
pub(crate) fn placed(cmd: &str) -> Option<String> {
    placed_text(cmd).filter(|text| shellseg::lex(&shellseg::unbacktick(text)).is_ok())
}

/// What [`lines_unplaced`] makes of a text.
enum Unplaced {
    /// Its lines are read as before.
    No,
    /// It is refused as unreadable.
    Refused,
    /// This is the text as a shell reads it, every line of it placed: the floor reads it too.
    ReadAs(String),
}

/// The programs that take a heredoc's body as data and run none of it as shell text
/// ([`placed_text`]).
const BODY_READERS: [&str; 10] = [
    "cat", "tee", "python3", "python", "node", "git", "gh", "jq", "wc", "grep",
];

/// The words that may hand a text on to a shell, or give a [`BODY_READERS`] name another meaning
/// ([`placed_text`]). `.` is asked apart ([`sources_a_file`]).
const SHELL_WORDS: [&str; 15] = [
    "sh", "bash", "zsh", "dash", "ksh", "fish", "csh", "tcsh", "eval", "source", "exec", "su",
    "runuser", "function", "alias",
];

/// The characters a shell quotes with.
const QUOTING: [char; 3] = ['\'', '"', '\\'];

/// `cmd` read in order from its start as a shell reads it, its comments and its heredoc bodies
/// where they stand (#10226), so an apostrophe in a body or a comment moves no line: the text
/// without either, each opener read as `</dev/null`.
///
/// **`None` where anything in it is in doubt**, so a body is left out only where every body is
/// certainly data: at a substitution, a bracket, a delimiter spelled some other way, a body with
/// no end, one the shell expands or one read by a program not in [`BODY_READERS`], a quote left
/// open, a word that names a shell or may hand one a text ([`SHELL_WORDS`]), or a pipe out of a
/// whole group ([`pipes_a_group_on`]).
fn placed_text(cmd: &str) -> Option<String> {
    let bytes = cmd.as_bytes();
    let mut text = String::with_capacity(cmd.len());
    // What of `cmd` is copied so far, and the commands of the line being read: where each starts,
    // and whether a pipe feeds it.
    let mut copied = 0;
    let mut commands = vec![(0, false)];
    // Each heredoc the line opens: its command, its delimiter, `<<-` or not, quoted or not.
    let mut openers: Vec<(usize, &str, bool, bool)> = Vec::new();
    let mut bracket = false;
    let mut i = 0;
    while let Some(&b) = bytes.get(i) {
        match b {
            b'\\' => i += 2,
            b'\'' | b'"' => {
                let end = quote_end(bytes, i)?;
                // The shells may not agree where the body of a line that goes on in a quote is.
                if !openers.is_empty() && bytes[i..end].contains(&b'\n') {
                    return None;
                }
                i = end;
            }
            b'`' | b'(' => return None,
            b'$' => i = a_plain_parameter(bytes, i)?,
            b'#' if i == 0 || matches!(bytes[i - 1], b' ' | b'\t' | b'\n' | b';' | b'|' | b'&') => {
                text.push_str(&cmd[copied..i]);
                i = line_end(bytes, i);
                copied = i;
            }
            b'<' if bytes[i..].starts_with(b"<<<") => i += 3,
            b'<' if bytes[i..].starts_with(b"<<") => {
                let (delim, dash, quoted, end) = a_plain_delimiter(cmd, i)?;
                // A `<<` in a subscript is a shift.
                if bracket {
                    return None;
                }
                openers.push((commands.len() - 1, delim, dash, quoted));
                text.push_str(&cmd[copied..i]);
                text.push_str("</dev/null");
                copied = end;
                i = end;
            }
            b'\n' => {
                i += 1;
                if !openers.is_empty() {
                    let as_data = read_as_data(&cmd[..i - 1], &commands);
                    text.push_str(&cmd[copied..i]);
                    for (command, delim, dash, quoted) in openers.drain(..) {
                        let (body, past) = a_body(cmd, i, delim, dash)?;
                        if !as_data[command] || (!quoted && body.contains(['$', '`', '\\'])) {
                            return None;
                        }
                        i = past;
                    }
                    copied = i;
                }
                commands = vec![(i, false)];
                bracket = false;
            }
            _ => {
                bracket |= b == b'[';
                let of_a_redirection = (i > 0 && matches!(bytes[i - 1], b'<' | b'>'))
                    || (b == b'&' && bytes.get(i + 1) == Some(&b'>'));
                if b == b';' || (matches!(b, b'|' | b'&') && !of_a_redirection) {
                    let pipe = b == b'|'
                        && bytes.get(i + 1) != Some(&b'|')
                        && (i == 0 || bytes[i - 1] != b'|');
                    commands.push((i + 1, pipe));
                }
                i += 1;
            }
        }
    }
    text.push_str(cmd.get(copied..).unwrap_or_default());
    (openers.is_empty() && !names_a_shell(&text) && !pipes_a_group_on(&text)).then_some(text)
}

/// The body of the heredoc `delim` ends, whose first line starts at `at`, and the start of the
/// line past its end; `None` where nothing ends it.
fn a_body<'a>(cmd: &'a str, at: usize, delim: &str, dash: bool) -> Option<(&'a str, usize)> {
    let mut i = at;
    while i < cmd.len() {
        let end = line_end(cmd.as_bytes(), i);
        let line = &cmd[i..end];
        let line = if dash {
            line.trim_start_matches('\t')
        } else {
            line
        };
        if line == delim {
            return Some((&cmd[at..i], (end + 1).min(cmd.len())));
        }
        i = end + 1;
    }
    None
}

/// Whether a word of `text`, through its quotes and past any path, is one of [`SHELL_WORDS`], or
/// a `.` in it runs a file.
fn names_a_shell(text: &str) -> bool {
    sources_a_file(text)
        || text
            .split(|c: char| {
                !c.is_ascii_alphanumeric() && !matches!(c, '_' | '-' | '.') && !QUOTING.contains(&c)
            })
            .any(|word| {
                let word = word.replace(QUOTING, "");
                SHELL_WORDS
                    .iter()
                    .any(|shell| shell.eq_ignore_ascii_case(&word))
            })
}

/// Whether a `.` in `text` may run the file named after it (`. f`): one that is a word of its own
/// where a command may start, with a word after it. The `.` of a path (`./x`), of an argument
/// (`git add .`, `grep x . f`) or of a sentence's end runs nothing.
fn sources_a_file(text: &str) -> bool {
    let text = with_quoted_text_as_words(text);
    let text = text.replace("&>", ">").replace(['<', '>'], " > ");
    let text = text.replace("> &", ">").replace("> |", ">");
    text.split([';', '|', '&', '\n']).any(|command| {
        let mut words = command.split_whitespace().peekable();
        let (mut starts, mut target) = (true, false);
        while let Some(word) = words.next() {
            if word == "." && starts && !target && words.peek().is_some() {
                return true;
            }
            // A redirection's descriptor, operator and target, a prefix's flag and an assignment
            // stand before a command's program as well as after it.
            starts = at_a_commands_start(word, starts)
                || (starts
                    && (target
                        || word == ">"
                        || word.starts_with('-')
                        || word.bytes().all(|b| b.is_ascii_digit())));
            target = word == ">";
        }
        false
    })
}

/// `text` with its quotes and backslashes taken out, and each character they held that would end a
/// word or a command as `_`, so what is left splits into words where the shell splits it.
fn with_quoted_text_as_words(text: &str) -> String {
    let held = |c: char| {
        if c.is_whitespace() || ";|&<>".contains(c) {
            '_'
        } else {
            c
        }
    };
    let mut out = String::with_capacity(text.len());
    let mut open = None;
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match (open, c) {
            (None, '\'' | '"') => open = Some(c),
            (Some(quote), _) if c == quote => open = None,
            (None | Some('"'), '\\') => {
                out.extend(chars.next().filter(|&next| next != '\n').map(held));
            }
            (Some(_), _) => out.push(held(c)),
            (None, _) => out.push(c),
        }
    }
    out
}

/// Whether `text` may pipe a whole group, loop or condition on (`} | $x`, `done 2>&1 | $x`), so a
/// body one of its commands writes out goes on to a program that is not beside it.
fn pipes_a_group_on(text: &str) -> bool {
    text.replace("\\\n", " ").split([';', '\n']).any(|part| {
        part.contains('|')
            && part
                .split(|c: char| c.is_whitespace() || matches!(c, '|' | '&' | '<' | '>'))
                .any(|word| matches!(word, "}" | "done" | "fi" | "esac" | "end"))
    })
}

/// Where the line that `at` stands in ends: its newline, or the end of the text.
fn line_end(bytes: &[u8], at: usize) -> usize {
    bytes[at..]
        .iter()
        .position(|&b| b == b'\n')
        .map_or(bytes.len(), |len| at + len)
}

/// Past the quote that opens at `at`, where it closes and no command stands in it.
fn quote_end(bytes: &[u8], at: usize) -> Option<usize> {
    let quote = bytes[at];
    let mut i = at + 1;
    loop {
        match *bytes.get(i)? {
            b if b == quote => return Some(i + 1),
            b'\\' if quote == b'"' => i += 2,
            b'`' if quote == b'"' => return None,
            b'$' if quote == b'"' && bytes.get(i + 1) != Some(&b'"') => {
                i = a_plain_parameter(bytes, i)?;
            }
            _ => i += 1,
        }
    }
}

/// Past the `$` at `at` and the parameter it names, where it opens nothing (`$x`, `${x}`, `$1`,
/// a `$` alone).
fn a_plain_parameter(bytes: &[u8], at: usize) -> Option<usize> {
    match bytes.get(at + 1) {
        Some(b'{') => {
            let name = bytes[at + 2..]
                .iter()
                .take_while(|b| b.is_ascii_alphanumeric() || **b == b'_')
                .count();
            (name > 0 && bytes.get(at + 2 + name) == Some(&b'}')).then_some(at + 3 + name)
        }
        Some(b'(' | b'[' | b'\'' | b'"' | b'`') => None,
        // `$#` is no comment.
        Some(b'#') => Some(at + 2),
        _ => Some(at + 1),
    }
}

/// The heredoc opener at `at`, where its delimiter is one plain word, quoted whole or not at all:
/// the delimiter, whether it is `<<-`, whether it is quoted, and past it.
fn a_plain_delimiter(cmd: &str, at: usize) -> Option<(&str, bool, bool, usize)> {
    let rest = &cmd[at + 2..];
    let (dash, rest) = rest.strip_prefix('-').map_or((false, rest), |r| (true, r));
    let rest = rest.trim_start_matches([' ', '\t']);
    let quote = rest.chars().next().filter(|c| matches!(c, '\'' | '"'));
    let word = &rest[usize::from(quote.is_some())..];
    let len = word
        .bytes()
        .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
        .count();
    let after = match quote {
        Some(quote) => word[len..].strip_prefix(quote)?,
        None => &word[len..],
    };
    let ends = after.is_empty() || after.starts_with([' ', '\t', '\n', ';', '|', '&', '>']);
    (len > 0 && ends).then(|| (&word[..len], dash, quote.is_some(), cmd.len() - after.len()))
}

/// For each of `commands`, the commands of the line `cmd` ends in, whether it and each a pipe feeds
/// from it is one of [`BODY_READERS`] by its first word past any assignment.
fn read_as_data(cmd: &str, commands: &[(usize, bool)]) -> Vec<bool> {
    let mut as_data = vec![false; commands.len()];
    let (mut ends, mut feeds, mut fed_is_data) = (cmd.len(), false, true);
    for (k, &(start, piped)) in commands.iter().enumerate().rev() {
        let reads = cmd
            .get(start..ends)
            .unwrap_or_default()
            .split([' ', '\t'])
            .find(|word| {
                // A quoted value may go on in the next word, which is then no program.
                !word.is_empty() && (word.contains(QUOTING) || !is_an_assignment(word))
            })
            .is_some_and(|word| BODY_READERS.contains(&word));
        as_data[k] = reads && (!feeds || fed_is_data);
        (ends, feeds, fed_is_data) = (start.saturating_sub(1), piped, as_data[k]);
    }
    as_data
}

/// **Whether `cmd` may name a command the floor holds**, as words
/// ([`lines_unplaced`]), in three readings, each over-refusing rather than missing
/// one, as the rule runs only for a text whose lines cannot be placed:
///
/// - **Written out:** a command of [`held_by_words`], its program as a word ([`names_a_cli`])
///   and its words as words of the text as the shell unquotes it ([`unquoted_words`]), read
///   also with each `$'` and `$"` as the quote it opens, so `g$''h` is `gh`. A merge is named
///   by its verb alone, as it reaches the forge through its raw API too, which names no noun;
///   any other command needs each of its words, or every script that names `gh` and holds the
///   word `new` (gh's alias of `release create`) would count.
/// - **Filled in:** a word the shell fills in beside a held program, or before a held command's
///   words ([`a_fill_may_name_a_held_command`]), as the placed floor reads a filled-in program,
///   noun or verb as unreadable.
/// - **An ANSI-C quotation that holds an escape** ([`an_ansi_c_escape`]), which the shell
///   decodes, so no substring of the text as written names what it spells; asked only of the
///   text `as_written`, as the floor's own readings of it, a level in, have decoded each
///   quotation already and spell some characters back as one.
fn may_name_a_held_verb(cmd: &str, as_written: bool) -> bool {
    if as_written && an_ansi_c_escape(cmd) {
        return true;
    }
    let held = held_by_words();
    let dequoted = (cmd.contains("$'") || cmd.contains("$\""))
        .then(|| cmd.replace("$'", "'").replace("$\"", "\""));
    std::iter::once(cmd).chain(dequoted.as_deref()).any(|text| {
        let words = unquoted_words(text);
        held.iter().any(|command| {
            let from = usize::from(command.merges);
            command.words[from..].iter().all(|w| w.in_words(&words))
                && names_a_cli(text, false, command.programs)
        })
    }) || a_fill_may_name_a_held_command(cmd, &held)
}

/// **Whether a `$'…'` in `cmd` holds an escape that may decode to a letter**
/// ([`may_name_a_held_verb`]): a hex, Unicode or octal one (`\x6d`, `\u006d`, `\155`), so
/// `gh pr $'\x6derge' 5` merges; as written and with its line continuations joined
/// (`$\<newline>'` opens one too). No other escape gives a letter, and a quotation without one
/// is read with its `$` as a quote. Each `$'` is asked on its own, as one may only end a
/// single-quoted word (`'^$'`), and the floor's own readings rebuild a word that ends in `$` so.
fn an_ansi_c_escape(cmd: &str) -> bool {
    let joined = cmd.replace("\\\n", "");
    [cmd, joined.as_str()].into_iter().any(|text| {
        let bytes = text.as_bytes();
        let mut from = 0;
        while let Some(at) = text[from..].find("$'") {
            // The quotation ends at the next quote no backslash escapes, which a later `$'`
            // holds, so no byte is looked at twice.
            from += at + 2;
            let mut i = from;
            while i < bytes.len() && bytes[i] != b'\'' {
                if bytes[i] == b'\\' {
                    if bytes
                        .get(i + 1)
                        .is_some_and(|&n| matches!(n, b'x' | b'u' | b'U' | b'0'..=b'7'))
                    {
                        return true;
                    }
                    i += 1;
                }
                i += 1;
            }
        }
        false
    })
}

/// Whether `text` holds a word the shell fills in from outside it ([`names_a_cli`]'s fills): a
/// parameter (`$x`, `${…}`), a command substitution (`$(…)`, a backtick) or a process
/// substitution (`<(…)`). An ANSI-C or locale quotation (`$'…'`, `$"…"`) is none: its letters
/// are read as written ([`may_name_a_held_verb`]).
fn holds_a_fill(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.iter().enumerate().any(|(i, &b)| match b {
        b'`' => true,
        b'$' => bytes
            .get(i + 1)
            .is_some_and(|&n| matches!(n, b'(' | b'{' | b'[' | b'_') || n.is_ascii_alphabetic()),
        b'<' | b'>' => bytes.get(i + 1) == Some(&b'('),
        _ => false,
    })
}

/// One word of a command the floor holds ([`HeldByWords`]): the word itself, or, for a merge's
/// verb, any word that speaks of merging ([`merge::speaks_of_merging`]), as the floor reads a
/// merge through the forge's API and its settings (`auto-merge`, `allow_auto_merge`, a GraphQL
/// merge mutation).
#[derive(Clone, Copy)]
enum HeldWord {
    Is(&'static str),
    Merging,
}

impl HeldWord {
    /// Whether one of `words` is this word.
    fn in_words(self, words: &std::collections::HashSet<String>) -> bool {
        match self {
            Self::Is(word) => words.contains(word),
            Self::Merging => words.iter().any(|w| merge::speaks_of_merging(w)),
        }
    }

    /// Whether `word` is this word.
    fn is(self, word: &str) -> bool {
        match self {
            Self::Is(held) => held == word,
            Self::Merging => merge::speaks_of_merging(word),
        }
    }
}

/// A command the floor holds, by the names of its program and its leading words
/// ([`held_by_words`]). `merges` marks a merge, whose first word (its noun) the written-out
/// reading does not need.
struct HeldByWords {
    programs: &'static [&'static str],
    words: Vec<HeldWord>,
    merges: bool,
}

/// Every command the floor holds, by its words: each forge CLI's [`merge::held_commands`] (the
/// table's rows and the CLI's aliases of them, the raw API, alias-making and the commands that
/// can print the forge token), and charter's rows under each name charter has had. A merge's
/// verb is any word that speaks of merging. Reading for merges alone, a release, a skill's
/// publishing and the token's commands are left out, as the merge half leaves them.
fn held_by_words() -> Vec<HeldByWords> {
    const GH: &[&str] = &["gh"];
    const GLAB: &[&str] = &["glab"];
    let only = only_merges();
    let mut held = Vec::new();
    for (cli, programs) in [("gh", GH), ("glab", GLAB)] {
        for words in merge::held_commands(cli) {
            let row = |words: &[&'static str]| match *words {
                [noun, verb] => Some((cli, noun, merge::canonical_verb(cli, noun, verb))),
                _ => None,
            };
            let merges = row(&words).is_some_and(|row| MERGE_ROWS.contains(&row));
            let publishes = row(&words).is_some_and(|row| PUBLISH_FORGE.contains(&row));
            if only && !merges && (publishes || matches!(words[..], ["auth" | "config", ..])) {
                continue;
            }
            let words = words
                .iter()
                .map(|&word| {
                    if merges && word == "merge" {
                        HeldWord::Merging
                    } else {
                        HeldWord::Is(word)
                    }
                })
                .collect();
            held.push(HeldByWords {
                programs,
                words,
                merges,
            });
        }
    }
    for row @ &(_, noun, verb) in PUBLISH_FORGE
        .iter()
        .chain(&PUBLISH_SINCE)
        .filter(|row| row.0 == crate::cliname::ALIAS)
    {
        let merges = MERGE_ROWS.contains(row);
        if only && !merges {
            continue;
        }
        held.push(HeldByWords {
            programs: &crate::cliname::RECOGNISED,
            words: vec![HeldWord::Is(noun), HeldWord::Is(verb)],
            merges,
        });
    }
    held
}

/// **Whether a word the shell fills in may name a held command** ([`may_name_a_held_verb`]),
/// read on each line, as written and with its continuations joined, as words split at
/// whitespace and at the operators that join commands ([`with_operators_apart`], so
/// `true;gh` is two commands). A filled-in word ([`holds_a_fill`]: `$x`, `${…}`, `$(…)`, a
/// backtick, `<(…)`) counts:
///
/// - among the words after a held program where its noun or verb may stand
///   ([`noun_and_verb_words_after`]: `gh $n create`, `gh pr me${x}rge`, and past a root flag's
///   value, `gh -b x pr $v`);
/// - where a program stands ([`at_a_commands_start`]), past a prefix's own words
///   ([`program_past_a_prefix`]: `timeout 5 $g`), with a held command's word or a word that
///   speaks of merging later in its command (`$g $n merge`, `$g -b x pr merge`);
/// - anywhere, when its next command word is a held command's first word, with the rest of
///   that command's words on its line (the program, `$g pr merge`).
///
/// A filled-in word anywhere else does not count, or every script fed to an interpreter with a
/// `$` in it would be refused. Each word is looked at a bounded number of times, so the reading
/// is linear in the text.
///
/// A line is split at every blank, and again with its quotes read from its start
/// ([`words_as_quoted`], #10036), so `gh -b "a b c" pr $v` has one word for the flag's value. A
/// root flag's value whose quote the line leaves open goes on over the line's end, where the
/// noun and verb stand: that is read as filled in.
fn a_fill_may_name_a_held_command(cmd: &str, held: &[HeldByWords]) -> bool {
    let fills = holds_a_fill;
    if !fills(cmd) {
        return false;
    }
    // A run of backslashes before a newline may join the lines or not (an even run does not),
    // so the lines are read both ways.
    let joined = cmd.replace("\\\n", "");
    let read = |line: &str, toks: &[&str], left_open: bool| {
        let mut line_words = None;
        // Whether a held word, or one that speaks of merging, stands after each word in its
        // command: one pass from the end, so each word is asked once.
        let mut held_later = vec![false; toks.len()];
        let mut seen = false;
        for i in (0..toks.len()).rev() {
            held_later[i] = seen;
            if joins_commands(toks[i]) {
                seen = false;
            } else if !seen {
                seen = a_held_word(&bare_word(toks[i]), held);
            }
        }
        // How many backticks the words so far hold: an odd count leaves a substitution open.
        let mut backticks = 0;
        let mut at_start = true;
        // Where the program of the command a prefix runs may stand.
        let mut behind = 0..0;
        (0..toks.len()).any(|i| {
            let tok = toks[i];
            let starts = at_start;
            // The word a redirection's bare operator opens (`2> f`) is no program.
            let target = starts && i > 0 && a_redirection(toks[i - 1]) == Some("");
            at_start = target || at_a_commands_start(tok, starts);
            if starts && !target && i >= behind.end {
                behind = program_past_a_prefix(toks, i);
            }
            backticks += tok.matches('`').count();
            if tok.starts_with('-') {
                return false;
            }
            let program = bare_word(tok);
            let a_held_program = held
                .iter()
                .any(|command| command.programs.contains(&program.as_str()));
            // A program inside an open backtick substitution (or a code span in prose, which
            // reads the same) is followed by the backtick that closes it, which fills nothing in
            // for it: a substitution nests inside one only as an escaped backtick (`\``).
            let inside = backticks % 2 == 1;
            let fills_for_it = |word: &str| {
                if inside {
                    word.contains("\\`") || fills(&word.replace('`', ""))
                } else {
                    fills(word)
                }
            };
            if a_held_program && noun_and_verb_words_after(toks, i, left_open, fills_for_it) {
                return true;
            }
            if !fills(tok) {
                return false;
            }
            // A program the shell fills in, with a held word later in its command: in a
            // command's first place, past a prefix's own words, or first in a substitution the
            // word opens (`$($g`, `` `$g ``).
            let a_program =
                (starts && !is_an_assignment(tok)) || behind.contains(&i) || opens_with_a_fill(tok);
            if a_program && held_later[i] {
                return true;
            }
            let Some(first) = command_words_after(toks, i).next().map(bare_word) else {
                return false;
            };
            let words = line_words.get_or_insert_with(|| unquoted_words(line));
            held.iter().any(|command| {
                command.words[0].is(&first) && command.words[1..].iter().all(|w| w.in_words(words))
            })
        })
    };
    cmd.lines().chain(joined.lines()).any(|line| {
        let filled = fills(line);
        if filled {
            let apart = with_operators_apart(line);
            let toks: Vec<&str> = apart.split_whitespace().collect();
            if read(line, &toks, false) {
                return true;
            }
        }
        if !line.contains(['\'', '"', '\\']) {
            return false;
        }
        let (words, left_open) = words_as_quoted(line);
        let toks: Vec<&str> = words.iter().map(String::as_str).collect();
        (filled || left_open) && read(line, &toks, left_open)
    })
}

/// The words of `line` with its quotes read from its start, each as written, and whether it
/// leaves the last one's quote open: a blank or an operator that joins commands parts words
/// ([`joins_at`]) only outside quotes and unescaped ([`a_fill_may_name_a_held_command`]).
fn words_as_quoted(line: &str) -> (Vec<String>, bool) {
    let chars: Vec<char> = line.chars().collect();
    let mut words = Vec::new();
    let mut word = String::new();
    let mut quote = None;
    let mut escaped = false;
    for (i, &c) in chars.iter().enumerate() {
        let parts = quote.is_none() && !escaped;
        if parts && (c.is_whitespace() || joins_at(&chars, i)) {
            if !word.is_empty() {
                words.push(std::mem::take(&mut word));
            }
            if !c.is_whitespace() {
                words.push(c.to_string());
            }
            continue;
        }
        word.push(c);
        if escaped {
            escaped = false;
        } else if c == '\\' && quote != Some('\'') {
            escaped = true;
        } else if quote == Some(c) {
            quote = None;
        } else if quote.is_none() && matches!(c, '\'' | '"') {
            quote = Some(c);
        }
    }
    if !word.is_empty() {
        words.push(word);
    }
    (words, quote.is_some())
}

/// The most words [`program_past_a_prefix`] reads of one command, which keeps the reading linear
/// in the line; past them, any word of the command may be the program.
const PREFIX_WORDS_READ: usize = 64;

/// Where the program may stand of the command that starts at `toks[at]` with a prefix that takes
/// words of its own (`timeout 5`, `nice -n 5`, `sudo -u x`, [`shellwrap::is_wrapper`]), read with
/// the grammar every guard reads a prefix by ([`shellwrap::split_env_chdir`]) and its
/// redirections left out: the one word past the prefix's, or every word to the command's end
/// where that grammar cannot place them. Empty for any other command.
fn program_past_a_prefix(toks: &[&str], at: usize) -> std::ops::Range<usize> {
    let first = bare_word(toks[at]);
    if !shellwrap::is_wrapper(&first) && !crate::cliname::is_installed(&first) {
        return at..at;
    }
    let command = toks[at..].iter().take_while(|tok| !joins_commands(tok));
    let mut target_next = false;
    let mut places = Vec::new();
    let mut words = Vec::new();
    for (k, tok) in command.clone().take(PREFIX_WORDS_READ).enumerate() {
        let target = std::mem::take(&mut target_next);
        if let Some(target) = a_redirection(tok) {
            target_next = target.is_empty();
        } else if !target {
            places.push(at + k);
            words.push(unquoted(tok).to_owned());
        }
    }
    let it = shellwrap::split_env_chdir(&words);
    let program = words
        .len()
        .checked_sub(it.argv.len())
        .and_then(|k| places.get(k));
    match program {
        Some(&program) if !it.unplaced => program..program + 1,
        _ => at + 1..at + command.count(),
    }
}

/// What is glued to the operator of `tok`, a word that starts with a redirection (`2>f`,
/// `</dev/null`, `&>`): its target, empty where that is the next word. `None` for any other
/// word, a process substitution (`<(…)`) among them.
fn a_redirection(tok: &str) -> Option<&str> {
    let op = tok
        .trim_start_matches(|c: char| c.is_ascii_digit())
        .trim_start_matches('&');
    let target = op.trim_start_matches(['<', '>', '&', '|', '!']);
    (op.starts_with(['<', '>']) && !target.starts_with('(')).then_some(target)
}

/// `line` with a blank on each side of every `;`, `|` and `&` that joins commands, so a program
/// glued to one (`true;gh`, `a&&gh`, `a|gh`) is a word of its own
/// ([`a_fill_may_name_a_held_command`]). Those of a redirection (`>&2`, `&>f`, `<&0`, `>|f`)
/// are left in their word, as no command starts after them.
fn with_operators_apart(line: &str) -> String {
    let chars: Vec<char> = line.chars().collect();
    let mut out = String::with_capacity(line.len() + 8);
    for (i, &c) in chars.iter().enumerate() {
        if joins_at(&chars, i) {
            out.push(' ');
            out.push(c);
            out.push(' ');
        } else {
            out.push(c);
        }
    }
    out
}

/// Whether the character at `i` is a `;`, `|` or `&` that joins commands, and none of a
/// redirection's.
fn joins_at(chars: &[char], i: usize) -> bool {
    let before = i.checked_sub(1).map(|b| chars[b]);
    match chars[i] {
        ';' => true,
        '|' => before != Some('>'),
        '&' => !matches!(before, Some('>' | '<')) && chars.get(i + 1) != Some(&'>'),
        _ => false,
    }
}

/// Whether what follows the last group or substitution `tok` opens is itself filled in
/// (`$($g`, `` `$g ``, `($g`): the program of the command that runs there. A code span in prose
/// (`` `gh` ``) or a substitution whose program is written out (`$(printf`) is none.
fn opens_with_a_fill(tok: &str) -> bool {
    tok.rfind(['(', '`'])
        .is_some_and(|at| holds_a_fill(&tok[at + 1..]))
}

/// Whether `tok` only joins commands (`;`, `&&`, `|`, `)`).
fn joins_commands(tok: &str) -> bool {
    tok.chars().all(|c| matches!(c, ';' | '&' | '|' | ')'))
}

/// Whether `tok` is an assignment in front of a command (`x=1`, `x=$(…)`, `x+=1`, `a[0]=1`).
fn is_an_assignment(tok: &str) -> bool {
    tok.split_once('=').is_some_and(|(name, _)| {
        let name = name.strip_suffix('+').unwrap_or(name);
        let name = match name.split_once('[') {
            Some((array, index)) if index.ends_with(']') => array,
            _ => name,
        };
        !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

/// Whether the word after `tok` may be a command's program, given whether `tok` itself stood
/// where one may: after a word that joins commands, a keyword or prefix that runs the next word
/// (`then`, `!`, `env`, `sudo`, `time`, `eval`), a word that closes a `case` arm's pattern or a
/// function's header (`x)`, `f()`), or an assignment or a redirection in front of a command.
fn at_a_commands_start(tok: &str, at_start: bool) -> bool {
    joins_commands(tok)
        || tok.ends_with(')')
        || matches!(
            tok,
            "(" | "{"
                | "!"
                | "then"
                | "do"
                | "else"
                | "elif"
                | "if"
                | "while"
                | "until"
                | "time"
                | "exec"
                | "command"
                | "builtin"
                | "env"
                | "sudo"
                | "nohup"
                | "nice"
                | "xargs"
                | "eval"
                | "coproc"
        )
        || (at_start && (is_an_assignment(tok) || a_redirection(tok).is_some()))
}

/// Whether `word` is a word of a command the floor holds past its first, the one word of a
/// command of one word (`api`), or a word that speaks of merging.
fn a_held_word(word: &str, held: &[HeldByWords]) -> bool {
    merge::speaks_of_merging(word)
        || held.iter().any(|command| match &command.words[..] {
            [only] => only.is(word),
            [_, rest @ ..] => rest.iter().any(|w| w.is(word)),
            [] => false,
        })
}

/// The most flags before a held program's noun and verb that each widen the words read for them
/// ([`noun_and_verb_words_after`]); past it the command is read as unreadable.
const ROOT_FLAGS_READ: usize = 4;

/// Whether a word where a held program's noun or verb may stand, after `toks[i]` and up to a
/// word that only joins commands, is one `fills` says is filled in
/// ([`a_fill_may_name_a_held_command`]). Those are its first two words that are no flags, and
/// one more for each flag before them, as a root flag may take a value (`gh -b x pr $v`,
/// `gh -R o/r pr $v`). More than [`ROOT_FLAGS_READ`] such flags is read as a fill: the noun
/// may stand past them. The words read are bounded, so each program costs a bounded number.
/// Where the line leaves the quote of its last word open (`left_open`), a flag there, or its
/// value, is read as a fill too: the noun stands past the line's end.
fn noun_and_verb_words_after(
    toks: &[&str],
    i: usize,
    left_open: bool,
    fills: impl Fn(&str) -> bool,
) -> bool {
    let mut slots = 2;
    let mut seen = 0;
    for (k, tok) in toks.iter().enumerate().skip(i + 1) {
        if joins_commands(tok) {
            break;
        }
        if left_open
            && k + 1 == toks.len()
            && seen < slots
            && (tok.starts_with('-') || (k > i + 1 && toks[k - 1].starts_with('-')))
        {
            return true;
        }
        if tok.starts_with('-') {
            if seen < slots {
                slots += 1;
                if slots > 2 + ROOT_FLAGS_READ {
                    return true;
                }
            }
            continue;
        }
        seen += 1;
        if seen > slots {
            return false;
        }
        if fills(tok) {
            return true;
        }
    }
    false
}

/// The words after `toks[i]` a forge CLI may read as its command: each word that is no flag, a
/// repository flag's value left out, up to a word that only joins commands (`;`, `&&`, `|`).
fn command_words_after<'a>(toks: &'a [&'a str], i: usize) -> impl Iterator<Item = &'a str> + 'a {
    let mut value_next = false;
    toks[i + 1..]
        .iter()
        .copied()
        .take_while(|tok| !joins_commands(tok))
        .filter(move |tok| {
            let value = std::mem::replace(&mut value_next, matches!(*tok, "-R" | "--repo"));
            !value && !tok.starts_with('-')
        })
}

/// A whitespace-split word as the program or a command word it may be: its quotes and
/// backslashes taken out, the characters that open a group or a substitution before it and
/// those that close one after it trimmed, lower-cased and read as a file name ([`base_lower`]),
/// so `"gh"`, `$(gh`, ``x=`gh`` and `/usr/bin/gh` are each `gh`.
fn bare_word(tok: &str) -> String {
    let unquoted: String = tok
        .chars()
        .filter(|c| !matches!(c, '\'' | '"' | '\\'))
        .collect();
    // What an assignment in front of it gives the name (`x=$(gh`, ``x=`gh``).
    let value = unquoted.rsplit('=').next().unwrap_or_default();
    base_lower(
        value
            .trim_start_matches(['(', '{', '!', '`', '$'])
            .trim_end_matches([';', ')', '&', '|', '}', '`']),
    )
}

/// The words of `cmd` as a shell unquotes them, lower-cased: each line continuation, quote and
/// backslash taken out, then split at every character that is no letter, digit or `_` (a
/// newline included, unlike [`shellwrap::prefilter_text`]), so
/// `me\<newline>rge`, `me'r'ge` and `/pulls/5/merge` each hold `merge`.
fn unquoted_words(cmd: &str) -> std::collections::HashSet<String> {
    cmd.replace("\\\n", "")
        .chars()
        .filter(|c| !matches!(c, '\'' | '"' | '\\'))
        .collect::<String>()
        .to_lowercase()
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}

/// [`floor`] of the line as written.
fn floor_as_written(cmd: &str, unattended: bool, depth: usize) -> Option<String> {
    // Taken by this level alone ([`NotItsWords`]).
    let not_its_words = NOT_ITS_WORDS.replace(false);
    // Taken by this level alone ([`HandedToAShell`]).
    let handed = HANDED_TO_A_SHELL.replace(false);
    // The speculative checks of #7131 are not made on a hedged body line, nor on the words of a
    // program that does not print them.
    let speculates = !reading_a_hedge() && !not_its_words;
    if !unattended {
        return None;
    }
    let fix = RELEASE_FLOOR_FIX;
    // What an earlier line left of the nesting flag is not this line's.
    nested_too_deep();
    if depth > MAX_DEPTH {
        CUT_SHORT.set(true);
    }
    if depth > MAX_DEPTH || !may_read(cmd) {
        return Some(format!("{fix}{}", merge::UNREADABLE));
    }
    let inner_floor = |inner: &str| floor(inner, unattended, depth + 1);
    // A `case` pattern's `)` ends the pattern and starts the arm's command (`x) gh pr merge`),
    // which the segment walk keeps as a word: read the line again with its patterns blanked, and
    // the arm's commands are segments of their own (#7131). Only the segments that are new are
    // added: a copy of each would be read again at every depth of an `eval` chain.
    let shell_lines = crate::heredoc::lines_a_shell_runs_without_the_hedge(cmd);
    let (lines, unparsed_case, mut time_option) = in_command_position(&shell_lines);
    // A line with no heredoc and nothing blanked is the text every reading below starts from:
    // its segments are made once, here, and not again for its bindings, its commands and its
    // words (#8774).
    let read_once =
        (!cmd.contains("<<") && lines == cmd).then(|| shellseg::segment_readings(&lines));
    // What this line sets, with the lines around it, for the values it fills in (#7750).
    let _level = split::Level::on(cmd, read_once.as_deref());
    // A heredoc body nothing runs is data, and only the substitutions of one the shell
    // expands run (#6293).
    let runs = crate::heredoc::commands_a_shell_runs_without_the_hedge(cmd);
    match lines_unplaced(cmd, &runs, depth == 0 || handed) {
        Unplaced::No => {}
        Unplaced::Refused => {
            return Some(format!("{fix}{} {LINES_UNPLACED}", merge::UNREADABLE));
        }
        Unplaced::ReadAs(placed) => {
            if let Some(said) = inner_floor(&placed) {
                return Some(said);
            }
        }
    }
    let mut segments = match &read_once {
        Some(readings) => commands_from(readings),
        None => commands_of(&runs),
    };
    if nested_too_deep() {
        return Some(too_nested(fix));
    }
    // Only a line something was blanked out of reads differently, so no other is read twice.
    if lines != shell_lines {
        let mut read: std::collections::HashSet<Vec<String>> = segments.iter().cloned().collect();
        for toks in commands_of(&lines) {
            if read.insert(toks.clone()) {
                segments.push(toks);
            }
        }
    }
    // A name the floor trusts never to run its words is trusted only where nothing on the line
    // may stand in for it (#7982): a definition under it is held, and a line that may change
    // what a name runs trusts no name. The text is read whole once, at the top, for a name
    // assigned where no word starts with it (round 2); a level inside it keeps the flag.
    let stand_ins: Vec<StandIns> = segments
        .iter()
        .map(|toks| trusted_names_it_defines(toks))
        .collect();
    let defined = stand_ins.iter().find_map(|s| s.names.first());
    let _plants = MayPlant::on(
        defined.is_some()
            || stand_ins.iter().any(|s| s.filled)
            || segments.iter().any(|toks| plants_a_program(toks))
            || (depth == 0 && the_text_may_plant(cmd)),
    );
    if speculates && stand_ins.iter().any(|s| s.filled) {
        return Some(format!(
            "{fix}{} The line defines a function or an alias whose name the shell fills in, so \
             it may stand for any program. {WRITE_IT_OUT}",
            merge::UNREADABLE
        ));
    }
    // A definition under a trusted name, on a line that names no forge CLI and fills in no word
    // (`timeout() { perl -e '…' "$@"; }`, `alias grep='grep --color'`), only takes the trust
    // away above: no call the floor reads goes through it.
    if speculates
        && let Some(name) = defined
        && the_line_may_reach_a_forge(cmd)
    {
        return Some(if NOT_FOUND_HANDLERS.contains(&name.as_str()) {
            format!(
                "{fix}{} The line defines `{name}`, which the shell runs for any name it can't \
                 find, with that name's words, so purlis can't read what it runs. Run the \
                 command without the definition.",
                merge::UNREADABLE
            )
        } else {
            format!(
                "{fix}{} The line defines a function or an alias named `{name}`, a name purlis \
                 reads as the program it is, so purlis can't read what it runs. Run the program \
                 by its own name, without the definition.",
                merge::UNREADABLE
            )
        });
    }
    // The body lines read as commands only as bash 3.2's hedge (a `)` in a quoted substitution's
    // heredoc body, `Enclosed::quoted_alone`) are read for a literal merge, and for that alone:
    // both joined with the lines around them, as any line is, and each on its own, so that a
    // quote an earlier line of the body left open cannot hide a merge on a later one. The
    // segments they add are held below, in [`ReadingAHedge`]; the speculative checks of #7131
    // (the program the shell builds, a substitution that could print a command, a `case` not
    // read to its end) are made only on lines a shell runs on every reading (#7131, the ruling
    // on the large commit body).
    // Each line as [`crate::heredoc::in_place_reading`] reads it: a line that ends in a backslash
    // one with the next, read from each place it may begin, a quote it leaves open closed where
    // it ends; and each line as written too, which a line that does not lex is read as by the
    // segment reader's own fallback. Each distinct line is read once, however long the body
    // that repeats it (a long body is mostly blank lines and the same few bullets), which keeps
    // a 64 KB body well inside the hook's budget on a slow debug runner too (#7245, round 4).
    let hedged = crate::heredoc::in_place_reading(cmd, crate::heredoc::Bodies::InPlace);
    let mut distinct = std::collections::HashSet::new();
    let hedged_lines: Vec<String> = hedged
        .lines
        .into_iter()
        .chain(hedged.texts)
        .filter(|line| !line.trim().is_empty() && distinct.insert(line.clone()))
        .collect();
    let mut hedge_segments: Vec<Vec<String>> = Vec::new();
    // The segments of each hedged line, to feed a shell on that line and no other line.
    let mut hedged_line_segments: Vec<Vec<Vec<String>>> = Vec::new();
    // A quote one line opens and the next closes is read by reading each line from inside
    // each quote too; the reading of the whole text above, which joins the lines, holds a merge
    // after such a close as well.
    let mut unparsed_hedge_case = false;
    if !hedged_lines.is_empty() {
        let mut read: std::collections::HashSet<Vec<String>> = segments.iter().cloned().collect();
        let mut add = |toks: Vec<String>| {
            if read.insert(toks.clone()) {
                hedge_segments.push(toks);
            }
        };
        for toks in commands_of(&crate::heredoc::commands_a_shell_runs(cmd)) {
            add(toks);
        }
        let (all_lines, unparsed, time) =
            in_command_position(&crate::heredoc::lines_a_shell_runs(cmd));
        unparsed_hedge_case |= unparsed;
        time_option |= time;
        for toks in commands_of(&all_lines) {
            add(toks);
        }
        for line in &hedged_lines {
            // On its own a line has no `case` before it, so it is read as one of an arm's
            // lines too: `x) gh pr merge 7` is an arm whose command is the merge.
            let (blanked, unparsed, time) = in_command_position(line);
            unparsed_hedge_case |= unparsed;
            time_option |= time;
            // The wrapper closes its own `case` (`esac`, #7245 round 4 ruling). Prose that is no
            // arm (`$(echo gh) pr view 7`, `{gh,pr,view,7}`) cannot be read as one, so its flag
            // is raised only for a line that names a `case` itself: a real one, read to its end.
            let as_an_arm = if line.contains(')') || names_a_case(line) {
                let (arm, unparsed, time) =
                    in_command_position(&format!("case _ in\n{line}\nesac"));
                unparsed_hedge_case |= unparsed && names_a_case(line);
                time_option |= time;
                arm
            } else {
                String::new()
            };
            let mut own = Vec::new();
            // Read again only what differs from the line: nothing blanked, and no `)` to make
            // an arm of, is the line's own reading over.
            let blanked_again = (blanked != *line).then(|| commands_of(&blanked));
            let arm_again = line.contains(')').then(|| commands_of(&as_an_arm));
            for toks in commands_of(line)
                .into_iter()
                .chain(blanked_again.into_iter().flatten())
                .chain(arm_again.into_iter().flatten())
            {
                own.push(toks.clone());
                add(toks);
            }
            hedged_line_segments.push(own);
        }
        if nested_too_deep() {
            return Some(too_nested(fix));
        }
    }
    // A shell that reads its script from stdin is fed by the rest of the line (#866).
    let a_shell_reads_stdin = segments
        .iter()
        .any(|toks| takes_its_script_from_stdin(toks));
    // The lines the rest of the line feeds that shell are one script ([`a_fed_line_plants`]).
    let _fed_plants = MayPlant::on(
        a_shell_reads_stdin
            && segments
                .iter()
                .filter(|toks| !takes_its_script_from_stdin(toks))
                .any(|toks| fed_lines(toks).iter().any(|line| a_fed_line_plants(line))),
    );
    // The hedged lines are fed by a shell on any line of the text, and feed one: a shell they
    // hold reads the lines after it. Only their own segments are read as fed by it, so a shell
    // they name never makes a line a shell runs outright be read as a script.
    // Only a shell named outright counts: a program the shell builds, read as one, is the
    // speculative reading the hedge is spared.
    let the_hedge_reads_stdin = a_shell_reads_stdin
        || hedge_segments.iter().any(|toks| {
            let (prog, _env, argv) = shellwrap::split_env(toks);
            shellwrap::takes_its_script_from_stdin(&prog, &argv)
        });
    // A shell (or a program the shell builds, read as one) handed a process substitution reads
    // what its commands print as its script: `bash <(echo gh pr merge 12)`, `$SHELL < <(…)`.
    // Each body is read for what it could print, and only a merge among it is refused (round 7).
    // What it prints is its words only for a program that prints them (`echo`, `printf`, a
    // here-string): those words are read as a shell would read the line, the speculative checks
    // too. Any other program's words lost their quoting in the join, so they are read for a
    // merge spelled out, exactly, and not for a program the shell would build from them:
    // `jq -r 'sort_by(.iid) | .[]' f.json` prints no program `.[]` (#7709, [`NotItsWords`]).
    if cmd.contains("<(") && segments.iter().any(|toks| hands_a_script_to_a_shell(toks)) {
        let (bodies, _) = substitution_bodies(cmd, true);
        if nested_too_deep() {
            return Some(too_nested(fix));
        }
        let printed: Vec<(String, bool)> = bodies
            .iter()
            .flat_map(|body| commands_of(body))
            .flat_map(|toks| {
                let prints_them = prints_its_words(&toks);
                fed_lines(&toks)
                    .into_iter()
                    .map(move |line| (line, prints_them))
            })
            .collect();
        // What the bodies print is one script, so a plant on one line reaches the rest (#7982).
        let _fed_plants = MayPlant::on(printed.iter().any(|(line, _)| a_fed_line_plants(line)));
        for (line, prints_them) in &printed {
            let _not_its_words = (!prints_them).then(NotItsWords::on);
            if let Some(said) = inner_floor(line) {
                return Some(said);
            }
        }
    }
    // A substitution the shell runs, wherever it stands, even inside double quotes, read from
    // the line as written: the words a substitution's own quotes split are not its body (#866).
    let mut unclosable = false;
    let live = livesub::may_substitute(cmd) && livesub::live_substitution(cmd).is_some();
    if live || contains_wide_funsub(cmd) {
        let (bodies, unclosed_funsub) = substitution_bodies(cmd, true);
        if nested_too_deep() {
            return Some(too_nested(fix));
        }
        // A `${ …;` that never closes (#7246): read to the line's end, and refused last like a
        // body the reader cannot close.
        unclosable |= unclosed_funsub;
        for body in bodies {
            // A `case` inside a substitution is held, parsed or not: its patterns' `)` are
            // what a substitution's own close is told from (#7131, round 6).
            if names_a_case(&body) {
                return Some(format!(
                    "{fix}{} A `case` inside a substitution can't be read reliably. {WRITE_IT_OUT}",
                    merge::UNREADABLE
                ));
            }
            if let Some(said) = inner_floor(&body) {
                return Some(said);
            }
            // A body with a comment, a heredoc or a `$'` quote is one the close of the
            // substitution is not reliably found in. It is refused last, so a refusal the line
            // already earns is the one said (round 7). Not in a hedge: that text is data in the
            // real reading, whose own bodies were already read above, and the hedge's re-spelling
            // of it (its quotes gone, so `<<'EOF'` is an unquoted `<<EOF` with no body) is no
            // text of the line that must close (#7245, round 5).
            unclosable |= !reading_a_hedge() && body_the_reader_cannot_close(&body);
        }
    }
    // A program the shell builds, from a substitution, a brace expansion or a glob, could be any
    // command with any words after it, so it is unreadable outright (#7131). Read only where a
    // shell runs the line as a command: a heredoc body's substitution is data in its place.
    // A glob or a brace counts only where a command starts: not in a `case` pattern, an
    // arithmetic expansion or an array's words, nor in a body an interpreter runs.
    // A `case` the reader does not fully parse could hide any command in what it took for a
    // pattern, so it is unreadable outright (#7131, round 6).
    if time_option {
        return Some(format!(
            "{fix}{} `time` has an option here that purlis can't read. {WRITE_IT_OUT}",
            merge::UNREADABLE
        ));
    }
    if unparsed_case || unparsed_hedge_case {
        return Some(format!(
            "{fix}{} A `case` here isn't one purlis can read to its end. {WRITE_IT_OUT}",
            merge::UNREADABLE
        ));
    }
    // The two speculative checks below read only lines a shell runs on every reading of the
    // text: a body line that is read as commands merely as bash 3.2's hedge (a `)` in a
    // quoted-substitution's heredoc body) is held for a literal merge by the segments above,
    // never for "could print any command" (#7131, the ruling on the large commit body).
    let mut filled = None;
    // Each segment's words read once, exactly, with its redirections taken out (#7423).
    let mut exact_segments: Vec<exact::Segment> = Vec::new();
    let readings: Vec<shellseg::Reading> = if reading_a_hedge() {
        Vec::new()
    } else {
        read_once.unwrap_or_else(|| shellseg::segment_readings(&lines))
    };
    // What the line hands the shells it runs, read once for the line (#8595, round 3).
    let handed = split::Handed::of(&readings, cmd);
    for (at, reading) in readings.iter().enumerate() {
        // A definition's body is read as the commands it will run: its first program, if the
        // shell builds it, is as unreadable as one in the line itself (round 7).
        for toks in [&reading.outward, &reading.own]
            .into_iter()
            .filter(|_| speculates)
        {
            if let Some(at) = shellwrap::past_function_headers(toks) {
                let (body, ..) = shellwrap::split_env(&toks[at..]);
                if program_built_by_the_shell(&body, reading.split_in_braces.contains(&body)) {
                    return Some(format!(
                        "{fix}{} The program `{body}` of a function's body is built by the shell, \
                         so purlis can't read which command this is. {WRITE_IT_OUT}",
                        merge::UNREADABLE
                    ));
                }
            }
        }
        // A forge API call whose arguments the shell fills in, read or not (#7416). Said after
        // the segments' own reasons, which name more.
        let exact = exact::of_reading(reading);
        if filled.is_none() {
            filled = merge::shell_filled_api_reason(&exact, cmd).or_else(|| {
                exact
                    .clobber
                    .as_deref()
                    .and_then(|c| merge::shell_filled_api_reason(c, cmd))
            });
        }
        // The segment read with the values the line sets filled in (#7750, #7751).
        let checked = speculates.then(|| split::check_segment(&exact.words, &exact.spelled));
        exact_segments.push(exact);
        let (prog, ..) = shellwrap::split_env(&reading.own);
        let Some(checked) = checked else {
            continue;
        };
        if program_built_by_the_shell(&prog, reading.split_in_braces.contains(&prog)) {
            return Some(format!(
                "{fix}{} The program `{prog}` is built by the shell, so purlis can't read which \
                 command this is. {WRITE_IT_OUT}",
                merge::UNREADABLE
            ));
        }
        if let Some(why) = checked.hold {
            return Some(format!("{fix}{} {why} {WRITE_IT_OUT}", merge::UNREADABLE));
        }
        for line in &checked.readings {
            if let Some(said) = inner_floor(line) {
                return Some(said);
            }
        }
        // A string the shell runs before a command or a prompt it prints (`PS4='$(…)' bash -x`,
        // `PROMPT_COMMAND='…' bash -i`) is read as a line (#8595).
        // The name is read with its quotes gone too (`env 'PS4=$(…)'`, `P''S4=…`), and a value
        // the line sets any other way (`printf -v PS4`, `read PS4`, a nameref) is held (round 3).
        for k in 0..reading.own.len() {
            let spelled = reading
                .own_source
                .get(k)
                .filter(|s| !s.is_empty())
                .unwrap_or(&reading.own[k]);
            for word in [spelled, &reading.own[k]] {
                let Some((name, value)) = word.split_once('=') else {
                    continue;
                };
                if split::PROMPTS.contains(&name)
                    && let Some(said) = inner_floor(unquoted(unquoted(value)))
                {
                    return Some(said);
                }
            }
            // An array (`PROMPT_COMMAND=('…' '…')`), whose elements the segments read as a
            // group of their own, is held: a prompt is rarely set that way.
            if let Some(name) = reading.own[k].strip_suffix('=')
                && split::PROMPTS.contains(&name)
                && cmd.contains(&format!("{name}=("))
            {
                return Some(format!(
                    "{fix}{} This line sets `{name}` to an array, whose elements the shell runs \
                     or expands before a command or a prompt. {WRITE_IT_OUT}",
                    merge::UNREADABLE
                ));
            }
        }
        if at == 0
            && let Some(name) = split::a_prompt_set_unreadably()
        {
            return Some(format!(
                "{fix}{} This line sets `{name}`, which the shell runs or expands before a \
                 command or a prompt, in a way purlis can't read. {WRITE_IT_OUT}",
                merge::UNREADABLE
            ));
        }
        // A script a shell reads from stdin, a process substitution or a file the line writes
        // (the ruling on #8595).
        match handed.script(at) {
            split::Script::Read => {}
            split::Script::Text(text) => {
                if let Some(said) = inner_floor(&text) {
                    return Some(said);
                }
            }
            split::Script::Unread(from) => {
                return Some(format!(
                    "{fix}{} A shell here runs a script from {from}, which purlis can't read. \
                     Run the commands themselves instead.",
                    merge::UNREADABLE
                ));
            }
        }
        // A substitution anywhere in the program word is split into words, so a path around it
        // makes no path of it: what it prints could be the command (`$(echo gh pr merge 12)/y`,
        // `$X$(…)/y`). Only one that prints a path is read past (#7131).
        let printed = substitution_that_could_print_a_command(reading, &prog);
        if nested_too_deep() {
            return Some(too_nested(fix));
        }
        if let Some(body) = printed {
            return Some(format!(
                "{fix}{} The program `{prog}` holds a substitution (`{body}`) that the shell \
                 splits into words, and it could print any command. {WRITE_IT_OUT}",
                merge::UNREADABLE
            ));
        }
    }
    for toks in &segments {
        let said = segment_reason(toks, cmd, unattended, depth, a_shell_reads_stdin);
        if said.is_some() {
            return said;
        }
    }
    // The segments of the commands a shell runs, read as the lexer's facts say they are: the
    // words past their redirections, and the call from its program on.
    if runs != lines {
        for reading in shellseg::segment_readings(&runs)
            .into_iter()
            .filter(|_| !reading_a_hedge())
        {
            exact_segments.push(exact::of_reading(&reading));
        }
    }
    let read: std::collections::HashSet<&[String]> = segments.iter().map(Vec::as_slice).collect();
    for exact in &exact_segments {
        let said = exact_reason(exact, cmd, unattended, depth, a_shell_reads_stdin, &read);
        if said.is_some() {
            return said;
        }
    }
    if let Some(why) = filled {
        return Some(format!("{fix}{why}"));
    }
    // The hedged lines' own segments, and the substitutions on each line (the outer `$( … )`
    // steps over a quoted body, so `echo "$(gh pr merge 7)"` in one is found line by line).
    if !hedge_segments.is_empty() {
        let _hedge = ReadingAHedge::on();
        for toks in &hedge_segments {
            let said = words_reason(toks, cmd, unattended, depth, the_hedge_reads_stdin);
            if said.is_some() {
                return said;
            }
        }
        // A shell on a hedged line, named or built by the shell, is fed by the other segments of
        // that line, and of no other line (so the cost stays off a long body).
        for own in &hedged_line_segments {
            if !own.iter().any(|toks| takes_its_script_from_stdin(toks)) {
                continue;
            }
            for toks in own.iter().filter(|toks| !takes_its_script_from_stdin(toks)) {
                for fed in fed_lines(toks) {
                    if let Some(said) = floor(&fed, unattended, depth + 1) {
                        return Some(said);
                    }
                }
            }
        }
        // A line of a body is a piece of text, so what a substitution on it holds is read as the
        // commands it holds (nested ones too, to the depth the floor reads), not as a text of
        // its own that must close: prose with a lone backtick or quote is not refused for it.
        let mut bodies: Vec<String> = hedged_lines
            .iter()
            .filter(|line| livesub::may_substitute(line))
            .flat_map(|line| substitution_bodies(line, true).0)
            .collect();
        let mut levels = 0;
        while !bodies.is_empty() && levels <= MAX_DEPTH {
            let mut deeper = Vec::new();
            for body in bodies {
                // A `case` in a substitution is held here as on any line.
                if names_a_case(&body) {
                    return Some(format!(
                        "{fix}{} A `case` inside a substitution can't be read reliably. {WRITE_IT_OUT}",
                        merge::UNREADABLE
                    ));
                }
                for toks in commands_of(&body) {
                    let said = words_reason(&toks, cmd, unattended, depth, the_hedge_reads_stdin);
                    if said.is_some() {
                        return said;
                    }
                }
                if livesub::may_substitute(&body) {
                    deeper.extend(substitution_bodies(&body, true).0);
                }
            }
            if nested_too_deep() {
                return Some(too_nested(fix));
            }
            bodies = deeper;
            levels += 1;
        }
    }
    // Where a substitution ends is a reader limit that fails closed, not a speculative check.
    if unclosable {
        return Some(format!(
            "{fix}{} A substitution here holds a comment, a heredoc or a `$'` quote, so purlis \
             can't tell where it ends. {WRITE_IT_OUT}",
            merge::UNREADABLE
        ));
    }
    // A body fed to a shell is a script of its own, whatever the line around it closes: one
    // whose quoting does not close is a script the floor cannot read.
    let unlexed = |script: &String| {
        crate::shellseg::joined_argv(&crate::heredoc::commands_a_shell_runs(script)).is_none()
    };
    if crate::heredoc::scripts_fed_to_a_shell(cmd)
        .iter()
        .any(unlexed)
    {
        return Some(format!(
            "{fix}{} A shell here runs a script from a heredoc, which purlis can't read. Run \
             the commands themselves instead.",
            merge::UNREADABLE
        ));
    }
    None
}

/// `value`, an assignment's value as spelled, without the one pair of quotes around it.
fn unquoted(value: &str) -> &str {
    ['\'', '"']
        .into_iter()
        .find_map(|q| value.strip_prefix(q).and_then(|v| v.strip_suffix(q)))
        .unwrap_or(value)
}

/// `text` with each backtick substitution written `$( … )` and its body as the shell reads it: a
/// backslash before `$`, a backtick or another backslash is dropped.
///
/// Which backticks are live is the lexer's quoting ([`shellseg::backticks`], #7423): a quoted
/// backtick (`'`'`) flips nothing, and `\\` before one is an escaped backslash, not an escaped
/// backtick. A quoted backtick is respelled (`'$'\x60''`) so that no later pairing of backticks
/// sees it. `None` where the text has no backtick the shell reads.
fn rewrite_backticks(text: &str) -> Option<String> {
    if !text.contains('`') {
        return None;
    }
    let ticks = shellseg::backticks(text);
    if ticks.is_empty() {
        return None;
    }
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len() + 8);
    // Where the body of the substitution being read starts in `out`.
    let mut body_at: Option<usize> = None;
    let mut at = 0;
    for (i, kind) in ticks {
        out.extend(&chars[at..i]);
        at = i + 1;
        match kind {
            shellseg::Backtick::Live => match body_at.take() {
                Some(start) => {
                    let body = out.split_off(start);
                    out.push_str(&unescape_in_backticks(&body));
                    out.push(')');
                }
                None => {
                    out.push_str("$(");
                    body_at = Some(out.len());
                }
            },
            shellseg::Backtick::Single => out.push_str("'$'\\x60''"),
            shellseg::Backtick::Ansi => out.push_str("\\x60"),
        }
    }
    out.extend(&chars[at..]);
    if let Some(start) = body_at {
        let body = out.split_off(start);
        out.push_str(&unescape_in_backticks(&body));
    }
    Some(out)
}

/// A backtick body as the shell reads it: a backslash before `$`, a backtick or another
/// backslash is dropped.
fn unescape_in_backticks(body: &str) -> String {
    let mut out = String::with_capacity(body.len());
    let mut chars = body.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\'
            && let Some(&next) = chars.peek()
            && matches!(next, '$' | '`' | '\\')
        {
            out.push(next);
            chars.next();
        } else {
            out.push(c);
        }
    }
    out
}

/// `text` as the inner shell reads what a double-quoted string left it: a backslash before `$`,
/// a backtick, `"` or another backslash is dropped.
fn unescape_double_quoted(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\'
            && let Some(&next) = chars.peek()
            && matches!(next, '$' | '`' | '"' | '\\')
        {
            out.push(next);
            chars.next();
        } else {
            out.push(c);
        }
    }
    out
}

/// What a refusal of a forge call that words handed to it could complete says.
fn fed_said(name: &str) -> String {
    format!(
        "{} A program in front of `{name}` may hand it words (a pipe, a file, a here-string, the \
         names it finds) that could be its noun and verb, or a method. Write the whole command \
         out, noun and verb on the line (`{name} pr view 12`), with the flags after them. Only a \
         short list of programs (`cp`, `grep`, `which`, `git log` and the like) is known never to \
         run a word: if `{name}` is only a name here (`brew install {name}`, `git commit -m fix \
         {name}`), run the `{name}` command first, on its own, or say what you want done.",
        merge::UNREADABLE
    )
}

/// The floor's refusal of a segment whose words the lexer's facts were read for (#7423): its
/// call from the program on, where a forge CLI runs, or else its words past their redirections,
/// and, where a forge CLI is named and the words in front of it cannot be placed exactly, the
/// refusal for that. A segment already read as it stands (`read`) is not read again.
fn exact_reason(
    seg: &exact::Segment,
    cmd: &str,
    unattended: bool,
    depth: usize,
    a_shell_reads_stdin: bool,
    read: &std::collections::HashSet<&[String]>,
) -> Option<String> {
    let words = seg.call().unwrap_or(&seg.words);
    if !read.contains(words)
        && let Some(said) = segment_reason(words, cmd, unattended, depth, a_shell_reads_stdin)
    {
        return Some(said);
    }
    if let Some(also) = &seg.also
        && !read.contains(also.as_slice())
        && let Some(said) = segment_reason(also, cmd, unattended, depth, a_shell_reads_stdin)
    {
        return Some(said);
    }
    if let Some(said) = seg.refusal.as_ref() {
        return Some(format!("{RELEASE_FLOOR_FIX}{said}"));
    }
    // **The one rule for the words up to the verb** (#7423, round 10), read on the call as the
    // lexer spelled it: the direct call, and the call read without the digit word that stands
    // apart from a redirection.
    if let Some(call) = seg.call() {
        let name = base_lower(&call[0]);
        let spelled = seg.call_spelled();
        if let Some(said) = placed::reason(&name, call, spelled) {
            return Some(format!("{RELEASE_FLOOR_FIX}{said}"));
        }
    }
    if let Some(also) = &seg.also {
        let name = base_lower(&also[0]);
        if let Some(said) = placed::reason(&name, also, &[]) {
            return Some(format!("{RELEASE_FLOOR_FIX}{said}"));
        }
    }
    // A forge call behind a program no table knows is the call it would be without the program
    // (#7423, round 8), read by the same rule, and, where that program is handed words (a pipe,
    // a here-string), one the words could complete is held.
    for call in &seg.behind {
        let words = call.call().unwrap_or(&call.words);
        if let Some(forge) = call.call() {
            let name = base_lower(&forge[0]);
            let spelled = call.call_spelled();
            if let Some(said) = placed::reason(&name, forge, spelled) {
                return Some(format!("{RELEASE_FLOOR_FIX}{said}"));
            }
            // The program in front may append words (`fd -x gh pr`, `xargs -a f gh`): a call
            // that could still be given a verb or a method is held (round 11).
            if placed::may_be_completed(&name, forge, spelled) {
                return Some(format!("{RELEASE_FLOOR_FIX}{}", fed_said(&name)));
            }
        }
        // A bare `{}` is a placeholder for gh, but a program that is not gh (`fd -x`, `parallel`)
        // fills it in with a name: read as an argument the shell fills in (rounds 9 and 10). Only
        // where it is the endpoint itself (`fd . repos -x gh api {}`) is it a read of that name.
        let filled: Vec<String> = words.iter().map(|w| w.replace("{}", "$X")).collect();
        let held = (!read.contains(words)
            && segment_reason(words, cmd, unattended, depth, a_shell_reads_stdin).is_some())
            || merge::shell_filled_api_reason(call, cmd).is_some()
            || (filled != *words
                && (segment_reason(&filled, cmd, unattended, depth, a_shell_reads_stdin)
                    .is_some()
                    || (!merge::brace_is_the_endpoint(&filled)
                        && merge::shell_filled_api_reason(&exact::of_words(&filled), cmd)
                            .is_some())));
        if held {
            return Some(format!(
                "{RELEASE_FLOOR_FIX}{} {}",
                merge::UNREADABLE,
                exact::WAY_OUT
            ));
        }
    }
    // The reading zsh's clobber operators make of the same words (#7423, round 7).
    seg.clobber
        .as_deref()
        .and_then(|c| exact_reason(c, cmd, unattended, depth, a_shell_reads_stdin, read))
}

/// [`segment_reason`] of words nothing measured (what a `find` runs, a hedged line), and of those
/// words read exactly as far as that can be done ([`exact::of_words`]).
fn words_reason(
    toks: &[String],
    cmd: &str,
    unattended: bool,
    depth: usize,
    a_shell_reads_stdin: bool,
) -> Option<String> {
    segment_reason(toks, cmd, unattended, depth, a_shell_reads_stdin).or_else(|| {
        let read = std::iter::once(toks).collect();
        exact_reason(
            &exact::of_words(toks),
            cmd,
            unattended,
            depth,
            a_shell_reads_stdin,
            &read,
        )
    })
}

/// Each word of `su`'s or `runuser`'s that may be the string it hands a shell (#10036): what is
/// glued to a `-c`, alone or in a cluster (`-lc`), to `--command` or to `--session-command`, or
/// the word after one. The user's words go on to the shell, so an option counts wherever it
/// stands, and every candidate is read.
fn scripts_su_hands_a_shell(prog: &str, argv: &[String]) -> Vec<String> {
    if !matches!(base_lower(prog).as_str(), "su" | "runuser") {
        return Vec::new();
    }
    let mut scripts = Vec::new();
    for (i, word) in argv.iter().enumerate().skip(1) {
        let glued = if let Some(long) = word.strip_prefix("--") {
            // getopt takes a long option by any start of its name.
            let (name, value) = long.split_once('=').unwrap_or((long, ""));
            (!name.is_empty()
                && ["command", "session-command"]
                    .iter()
                    .any(|option| option.starts_with(name)))
            .then_some(value)
        } else {
            word.strip_prefix('-')
                .and_then(|letters| letters.split_once('c'))
                .map(|(_, value)| value)
        };
        let Some(glued) = glued else { continue };
        scripts.extend((!glued.is_empty()).then(|| glued.to_owned()));
        scripts.extend(argv.get(i + 1).cloned());
    }
    scripts
}

/// The floor's refusal of one segment of `cmd` at `depth`, read as its program's command.
fn segment_reason(
    toks: &[String],
    cmd: &str,
    unattended: bool,
    depth: usize,
    a_shell_reads_stdin: bool,
) -> Option<String> {
    let fix = RELEASE_FLOOR_FIX;
    let inner_floor = |inner: &str| floor(inner, unattended, depth + 1);
    // Each segment is split once, and every reading below shares it: at every level the
    // floor reads, a segment is as long as the line, so a second split is a second line
    // (#1355).
    let (prog, env, argv) = shellwrap::split_env(toks);
    // A string a shell runs is read as the command it is (#866).
    let scripts = shellwrap::shell_scripts_of(&prog, &argv)
        .into_iter()
        .chain(shellwrap::here_string_script_of(&prog, &argv))
        .chain(scripts_su_hands_a_shell(&prog, &argv))
        .map(|script| (script, false));
    let fed = if a_shell_reads_stdin && !takes_its_script_from_stdin(toks) {
        fed_lines(toks)
    } else {
        Vec::new()
    };
    for (inner, fed_on_stdin) in scripts.chain(fed.into_iter().map(|line| (line, true))) {
        // A script read once at this depth, and let through, is let through again: the same
        // string reached by the line as written and by the line read exactly is one read, which
        // keeps a chain of nested shells linear (#7423).
        if !first_read_of_script(&inner, depth) {
            continue;
        }
        // A script handed in a string is read for the ANSI-C quotations its shell decodes, as
        // the text at the top is; a line fed on stdin is part of the text around it.
        let handed = |inner: &str| {
            let _handed = (!fed_on_stdin).then(HandedToAShell::on);
            inner_floor(inner)
        };
        if let Some(said) = handed(&inner) {
            return Some(said);
        }
        // Inside double quotes the outer shell turns `\$` into `$`, so the inner shell expands
        // what the lexer kept escaped (#7423).
        let unescaped = unescape_double_quoted(&inner);
        if unescaped != inner
            && let Some(said) = handed(&unescaped)
        {
            return Some(said);
        }
        // dash (`sh` on Linux) reads `&>` as `&` and then `>`: the command after it is a
        // command of its own, with a redirection in front (#7423, round 7). Both readings.
        if inner.contains("&>")
            && matches!(base_lower(&prog).as_str(), "sh" | "dash" | "ash")
            && let Some(said) = inner_floor(&inner.replace("&>", "& >"))
        {
            return Some(said);
        }
    }
    // What a `find` runs for each file it finds is a command of its own (#7423).
    for run in shellwrap::commands_a_find_runs(&prog, &argv) {
        if let Some(said) = words_reason(&run, cmd, unattended, depth, a_shell_reads_stdin) {
            return Some(said);
        }
        // `find` fills `{}` in with a file name, wherever it stands: a word the shell fills in
        // (`-exec gh -R {} +`), not a plain value (#7423, round 12). And a forge run still short
        // of its verb may be completed by the names `find` appends after a `+`, which the run no
        // longer shows (`find pr merge 5 -maxdepth 0 -exec gh -R o/r +`): held.
        let filled: Vec<String> = run.iter().map(|w| w.replace("{}", "$X")).collect();
        if filled != run
            && let Some(said) = words_reason(&filled, cmd, unattended, depth, a_shell_reads_stdin)
        {
            return Some(said);
        }
        let (forge, _, inner) = shellwrap::split_env(&run);
        // A program `find` runs that the shell fills in from a value the line may set is split
        // into words (#7750). The quotes are gone here, so a quoted one is read split too.
        if forge.contains('$')
            && let Some(what) = split::find_runs_a_split_word(&forge)
        {
            return Some(format!(
                "{fix}{} The program that `find` runs is filled in from {what}, a value this line \
                 sets, and the shell splits it into words. {WRITE_IT_OUT}",
                merge::UNREADABLE
            ));
        }
        let forge = base_lower(&forge);
        if matches!(forge.as_str(), "gh" | "glab") && placed::may_be_completed(&forge, &inner, &[])
        {
            return Some(format!("{RELEASE_FLOOR_FIX}{}", fed_said(&forge)));
        }
    }
    if !only_merges()
        && let Some(said) = token::keychain_read_reason(&prog, &argv)
    {
        return Some(said);
    }
    // zsh expands a word that begins with `=` to a program's path before any wrapper runs, so
    // `env =gh pr merge 5` runs `gh`, though the wrapper's own rule reads `=gh` as an assignment
    // (#7423): the word, with what follows it, is the command.
    if let Some(at) = env.iter().position(|e| e.starts_with('=') && e.len() > 1) {
        let toks: Vec<String> = env[..at]
            .iter()
            .cloned()
            .chain(std::iter::once(env[at][1..].to_owned()))
            .chain(env[at + 1..].iter().cloned())
            .chain(argv.iter().cloned())
            .collect();
        if let Some(said) = segment_reason(&toks, cmd, unattended, depth, a_shell_reads_stdin) {
            return Some(said);
        }
    }
    // zsh reads `=gh` as the path of `gh`, so it is that program (#7131).
    if let Some(named) = prog.strip_prefix('=').filter(|named| !named.is_empty()) {
        let toks: Vec<String> = env
            .iter()
            .cloned()
            .chain(std::iter::once(named.to_owned()))
            .chain(argv.iter().skip(1).cloned())
            .collect();
        return segment_reason(&toks, cmd, unattended, depth, a_shell_reads_stdin);
    }
    // The words a script was handed, as the program (`"$@"`, `$*`), are any command (#7423,
    // round 7), as the script's own name followed by them already is.
    if prog.starts_with("$@")
        || prog.starts_with("$*")
        || prog.starts_with("${@")
        || prog.starts_with("${*")
    {
        return Some(format!(
            "{fix}{} The program `{prog}` is the words this script was handed, so purlis can't \
             read which command this is. {WRITE_IT_OUT}",
            merge::UNREADABLE
        ));
    }
    // A program the shell fills in is read as each CLI it could be (#7124).
    // Only a word with `$` or a backtick: `[` is the test builtin, not a glob.
    if prog.contains(['$', '`']) {
        let as_cli = |cli: &str| {
            let toks: Vec<String> = env
                .iter()
                .cloned()
                .chain(std::iter::once(cli.to_owned()))
                .chain(argv.iter().skip(1).cloned())
                .collect();
            segment_reason(&toks, cmd, unattended, depth, a_shell_reads_stdin)
        };
        if let Some(cli) = FILLED_IN_PROGRAM_READ_AS
            .into_iter()
            .find(|cli| as_cli(cli).is_some())
        {
            return Some(format!(
                "{fix}{} The program `{prog}` is filled in by the shell, and as `{cli}` this \
                 command would be refused. {WRITE_IT_OUT}",
                merge::UNREADABLE
            ));
        }
    }
    // `xcrun` and `npx` run the command after their options, which is read as that command: a
    // push behind one is a push (round 3).
    if split::RUNNERS.contains(&base_lower(&prog).as_str()) {
        let past = split::past_runners(&argv);
        if !past.is_empty() && past.len() < argv.len() {
            let toks: Vec<String> = env.iter().cloned().chain(past.iter().cloned()).collect();
            if let Some(said) = segment_reason(&toks, cmd, unattended, depth, a_shell_reads_stdin) {
                return Some(said);
            }
        }
    }
    // `GIT tag v1` is a tag — see A2's fold.
    let base = base_lower(&prog);
    let args: &[String] = argv.get(1..).unwrap_or(&[]);
    let words: Vec<&String> = args.iter().filter(|a| !a.starts_with('-')).collect();
    if base == "git" || base.starts_with("git-credential-") {
        let sub = git_subcommand(args);
        // A subcommand the shell fills in could be a push of tags or of a merge option, as
        // one word or several (#7124).
        if let Some(sub) = sub.as_deref().filter(|sub| merge::opaque(sub)) {
            return Some(format!(
                "{fix}{} git's subcommand `{sub}` is filled in by the shell. {WRITE_IT_OUT}",
                merge::UNREADABLE
            ));
        }
        // A git alias defined on the line is read as what it stands for (#866).
        match merge::git_alias(args, &env, sub.as_deref()) {
            merge::GitAlias::Resolved(inner) => {
                if let Some(said) = inner_floor(&inner) {
                    return Some(said);
                }
            }
            merge::GitAlias::Unreadable => return Some(format!("{fix}{}", merge::UNREADABLE)),
            merge::GitAlias::None => {}
        }
        if sub.as_deref() == Some("tag") && !only_merges() {
            // `git tag` alone lists; a bare name is a CREATION — the choke point, since a tag
            // that does not exist locally cannot be pushed.
            //
            // A harmless flag clears THIS segment and the walk carries on (#348): a read
            // standing before a publish must not clear the floor for the publish.
            if args.iter().any(|a| TAG_HARMLESS.contains(&a.as_str())) {
                return None;
            }
            if words.len() > 1 {
                return Some(format!(
                    "{fix}Creating a tag is the first step of a publish."
                ));
            }
        }
        if sub.as_deref() == Some("push") && !only_merges() {
            // An option is read as git reads it, an abbreviation as the option it names (#7131).
            let options: Vec<&str> = args
                .iter()
                .skip_while(|a| *a != "push")
                .filter_map(|a| push_long_option(a))
                .collect();
            if options.iter().any(|o| matches!(*o, "tags" | "follow-tags")) {
                return Some(format!("{fix}`--tags`/`--follow-tags` pushes tags."));
            }
            // `--mirror` pushes every ref, its tags among them (#7131).
            if options.contains(&"mirror") {
                return Some(format!("{fix}`--mirror` pushes every ref, tags included."));
            }
            if let Some(why) = push_config_reason(args) {
                return Some(format!("{fix}{why}"));
            }
            // A flag whose name the shell fills in could be `--tags` (#7124), and one whose
            // value it fills in is no better read (#7131).
            if let Some(flag) = args.iter().find(|a| push_flag_filled_in(a)) {
                return Some(format!(
                    "{fix}The flag `{flag}` is filled in by the shell, and could push tags. \
                     {WRITE_IT_OUT}"
                ));
            }
            // Defence in depth: a tag that already existed locally, or a refspec whose
            // destination is a tag (`HEAD:refs/tags/v1`, #7131).
            let ends: Vec<&str> = words.iter().skip(1).map(|w| refspec_end(w)).collect();
            if ends.iter().any(|end| end.starts_with("refs/tags/")) {
                return Some(format!("{fix}This pushes a tag ref."));
            }
            let refspecs = push_refspecs(args);
            // `tag <name>` is `refs/tags/<name>` (#7131).
            if refspecs.iter().rev().skip(1).any(|w| *w == "tag") {
                return Some(format!("{fix}`tag <name>` pushes a tag."));
            }
            // A wildcard refspec over refs that are not branches (`refs/*:refs/*`) pushes the
            // tags with them (#7131).
            if refspecs.iter().any(|spec| {
                let end = refspec_end(spec);
                end.contains('*') && !end.starts_with("refs/heads/")
            }) {
                return Some(format!(
                    "{fix}A wildcard refspec over every ref pushes tags."
                ));
            }
            if ends.iter().any(|end| version_tag_re().is_match(end)) {
                return Some(format!("{fix}This pushes what looks like a version tag."));
            }
        }
        // A push option that sets auto-merge, an alias that would publish, or a command that
        // prints the forge token (#866).
        // A token refusal is whole: it opens with its own sentence (#6314).
        if !only_merges()
            && let Some(said) = token::git_reason(&base, args, sub.as_deref())
        {
            return Some(said);
        }
        let why = merge::git_reason(args, &env, sub.as_deref(), unattended, depth);
        if let Some(why) = why {
            return Some(format!("{fix}{why}"));
        }
    } else if base == "gh" || base == "glab" || leakguard::is_charter(&prog, args) {
        // **The reader had to widen with the set.** `PUBLISH_FORGE`'s charter row would be a
        // tuple nothing could reach if this branch were still `base in ("gh", "glab")`.
        let forge = base == "gh" || base == "glab";
        // Every name of charter's own is read as the one its table row is keyed on, so
        // `purlis change land` and `edm change land` are `charter change land` (RN-3).
        let name = if forge {
            base.clone()
        } else {
            crate::cliname::ALIAS.to_string()
        };
        // `edm change land` and `python3 -m charter change land` put charter's own NAME in
        // `words` instead of in `prog` — and `-m` drops out with the other flags — so the
        // pair sits one place further along and is put back on the same footing here. A
        // forge CLI's words are read past its repository flag (#866).
        let words: Vec<&str> = if forge {
            merge::forge_words(args).into_iter().map(|w| w.1).collect()
        } else {
            match words.first() {
                Some(w) if CHARTER_PROGS.contains(&w.to_lowercase().as_str()) => &words[1..],
                _ => &words[..],
            }
            .iter()
            .map(|w| w.as_str())
            .collect()
        };
        // A noun the shell fills in could be any command, and a verb after a noun that has a
        // held verb could be that verb (#7124).
        if let Some(word) = filled_in_command_word(&name, &words) {
            return Some(format!(
                "{fix}{} `{word}` is filled in by the shell, so purlis can't read which `{name}` \
                 command this is. {WRITE_IT_OUT}",
                merge::UNREADABLE
            ));
        }
        if let [noun, verb, ..] = words[..] {
            // A CLI's own alias of a verb is that verb (#866).
            let held = merge::canonical_verb(&name, noun, verb);
            let row = (name.as_str(), noun, held);
            let floored = if only_merges() {
                MERGE_ROWS.contains(&row)
            } else {
                PUBLISH_FORGE.contains(&row) || PUBLISH_SINCE.contains(&row)
            };
            if floored {
                return Some(format!(
                    "{fix}`{name} {noun} {verb}` publishes or lands code."
                ));
            }
        }
        if forge {
            if !only_merges()
                && let Some(said) = token::forge_reason(args)
            {
                return Some(said);
            }
            // A commit to the default branch through the API is a push, said whole (#6962).
            if !only_merges()
                && let Some(said) = merge::default_branch_push(args)
            {
                return Some(said);
            }
            let why = merge::forge_reason(&name, args, cmd, unattended, depth);
            if let Some(why) = why {
                return Some(format!("{fix}{why}"));
            }
            // A flag before the noun may take the noun for its value (#7423). Said after the
            // reasons above, which name more.
            if let Some(why) = merge::unplaced_flag_reason(args) {
                return Some(format!("{fix}{why}"));
            }
        }
    }
    None
}

/// The CLIs a program the shell fills in is read as (#7124): each one the floor reads a
/// command of. `$(echo gh) pr merge 12` is refused because it would be as `gh`; `$EDITOR
/// notes.md` is read as each and refused as none. As `bash`, a shell filled in (`$SHELL -c
/// '…'`, `$(which sh) -c '…'`) has its script read (#7131).
const FILLED_IN_PROGRAM_READ_AS: [&str; 5] = ["gh", "glab", "git", crate::cliname::ALIAS, "bash"];

/// How a refusal of a command word the shell fills in ends (#7124).
const WRITE_IT_OUT: &str = "Write the command's program, noun and verb out literally.";

/// The nouns whose verb can merge a request: a verb the shell fills in after one of them is
/// held by the merge hold (#7124). After any other noun with a held verb, it is refused only
/// unattended.
const NOUNS_THAT_MERGE: [&str; 4] = ["pr", "mr", "alias", "change"];

/// The word of a forge CLI's or charter's command that the shell fills in where it could name
/// a held command (#7124): its noun, which could be any, or its verb after a noun that has a
/// held verb ([`merge::held_commands`]). `gh pr $(echo merge) 12` is one; `gh pr view $(cat
/// n)` and `gh issue $(echo view) 3` are not.
fn filled_in_command_word<'a>(name: &str, words: &[&'a str]) -> Option<&'a str> {
    match words {
        [noun, ..] if merge::opaque(noun) => Some(noun),
        [noun, verb, ..] if merge::opaque(verb) => noun_has_a_held_verb(name, noun).then_some(verb),
        _ => None,
    }
}

/// Whether `noun` begins a command of `name` that has a held verb, so a verb the shell fills in
/// after it could be that verb: `pr` does, `issue` does not. With the merge half alone, only a
/// noun that can merge counts ([`NOUNS_THAT_MERGE`]).
fn noun_has_a_held_verb(name: &str, noun: &str) -> bool {
    let held = merge::held_commands(name)
        .into_iter()
        .chain(
            PUBLISH_SINCE
                .iter()
                .filter(|(cli, ..)| *cli == name)
                .map(|(_, noun, verb)| vec![*noun, *verb]),
        )
        .any(|command| command.len() > 1 && command[0] == noun);
    held && (!only_merges() || NOUNS_THAT_MERGE.contains(&noun))
}

/// Whether a `git push` flag is one the shell fills in, its name (`--$(echo tags)`, #7124) or
/// its value (`--repo=$T`, #7131). `--force-with-lease=main:$SHA` only says what the remote
/// must hold, so its value may be filled in.
fn push_flag_filled_in(word: &str) -> bool {
    word.starts_with('-') && !word.starts_with("--force-with-lease=") && merge::opaque(word)
}

/// The refspecs of a `git push`: its words past `push` and the remote, with the value of each
/// option that takes one apart (`-o <option>`, `--repo <remote>`) left out (#7131).
fn push_refspecs(args: &[String]) -> Vec<&str> {
    let Some(at) = args.iter().position(|a| a == "push") else {
        return Vec::new();
    };
    let mut words = Vec::new();
    let mut rest = args[at + 1..].iter();
    while let Some(a) = rest.next() {
        let takes_the_next_word = a == "-o"
            || (!a.contains('=')
                && push_long_option(a).is_some_and(|o| {
                    matches!(o, "push-option" | "repo" | "receive-pack" | "exec")
                }));
        if takes_the_next_word {
            rest.next();
        } else if !a.starts_with('-') {
            words.push(a.as_str());
        }
    }
    words.into_iter().skip(1).collect()
}

/// `git push`'s long options, as its own option table names them (git's `builtin/push.c`).
const PUSH_LONG_OPTIONS: [&str; 28] = [
    "verbose",
    "quiet",
    "repo",
    "all",
    "branches",
    "mirror",
    "delete",
    "tags",
    "dry-run",
    "porcelain",
    "force",
    "force-with-lease",
    "force-if-includes",
    "recurse-submodules",
    "thin",
    "receive-pack",
    "exec",
    "set-upstream",
    "progress",
    "prune",
    "no-verify",
    "verify",
    "follow-tags",
    "signed",
    "atomic",
    "push-option",
    "ipv4",
    "ipv6",
];

/// **The `git push` long option a word names, as git reads it** (#7131): the option it spells
/// whole, or the one option an abbreviation begins (`--mirr` is `--mirror`, `--tag` is
/// `--tags`), its value apart (`--repo=o`). `None` for a word that names none, or an
/// abbreviation of more than one, which git refuses.
fn push_long_option(word: &str) -> Option<&'static str> {
    let name = word.strip_prefix("--")?;
    let name = name.split_once('=').map_or(name, |(name, _)| name);
    if name.is_empty() {
        return None;
    }
    if let Some(whole) = PUSH_LONG_OPTIONS.iter().find(|o| **o == name) {
        return Some(whole);
    }
    let mut begun = PUSH_LONG_OPTIONS.iter().filter(|o| o.starts_with(name));
    match (begun.next(), begun.next()) {
        (Some(only), None) => Some(only),
        _ => None,
    }
}

/// **What git's own options before `push` set that pushes tags** (#7131): `push.followTags` on
/// (`-c push.followTags=true`, `-c push.followtags`), which pushes the annotated tags the pushed
/// commits reach; a remote's push refspec (`-c remote.origin.push=refs/tags/*`), which could
/// name any ref; or a remote's mirror flag on, which pushes every ref. A setting `--config-env`
/// reads from the environment is read as on.
fn push_config_reason(args: &[String]) -> Option<&'static str> {
    let mut i = 0;
    while i < args.len() && args[i] != "push" {
        let (setting, from_env) = match args[i].as_str() {
            "-c" => {
                i += 1;
                (args.get(i).map(String::as_str), false)
            }
            "--config-env" => {
                i += 1;
                (args.get(i).map(String::as_str), true)
            }
            a => match a.strip_prefix("--config-env=") {
                Some(setting) => (Some(setting), true),
                None => (a.strip_prefix("-c").filter(|s| !s.is_empty()), false),
            },
        };
        if let Some(setting) = setting {
            let (key, value) = setting.split_once('=').unwrap_or((setting, "true"));
            let on = from_env
                || !matches!(
                    value.to_ascii_lowercase().as_str(),
                    "false" | "no" | "off" | "0"
                );
            let key = key.to_ascii_lowercase();
            let remote = key.strip_prefix("remote.");
            if key == "push.followtags" && on {
                return Some("`push.followTags` set on the command line pushes tags.");
            }
            if remote.is_some_and(|r| r.ends_with(".push")) {
                return Some("A remote's push refspec set on the command line can push tags.");
            }
            if remote.is_some_and(|r| r.ends_with(".mirror")) && on {
                return Some(
                    "A remote's mirror flag set on the command line pushes every ref, tags \
                     included.",
                );
            }
        }
        i += 1;
    }
    None
}

/// The refs a refspec pushes to, as the remote reads it: `HEAD:refs/tags/v1` is `refs/tags/v1`,
/// `+main:main` is `main`, and a ref with no `:` is its own destination (#7131).
fn refspec_end(spec: &str) -> &str {
    spec.rsplit(':')
        .next()
        .unwrap_or(spec)
        .trim_start_matches('+')
}

/// Whether a program is one a glob or a brace builds, so its words cannot be read (#7131): its
/// last path component holds a glob (`g[h]`), or the word holds a brace expansion anywhere
/// (`{gh,pr,merge,12}`, `{/opt/homebrew/bin/gh,pr,merge,12}`), which splits it into words. A
/// command substitution is judged by what it prints
/// ([`substitution_that_could_print_a_command`]), a parameter expansion (`${cmd[@]}`) is a
/// program the shell fills in ([`FILLED_IN_PROGRAM_READ_AS`]), and `[` and `[[` are the test
/// builtins. A parameter expansion that holds an unquoted blank (`${x:-gh pr merge 1}`) is built
/// too: the shell splits what it gives into words and runs them, a whole command (#7709, round
/// 2). Where the blanks stood is the lexer's fact, `split_in_braces`
/// ([`shellseg::Reading::split_in_braces`]): the word's text has lost the quotes that say which
/// `}` closes it (round 3).
fn program_built_by_the_shell(prog: &str, split_in_braces: bool) -> bool {
    if prog == "[" || prog == "[[" {
        return false;
    }
    // The word with each substitution as `\0` and each parameter expansion as `$`, and its last
    // path component the same way.
    let mut whole = String::new();
    let mut last = String::new();
    let mut chars = prog.chars().peekable();
    while let Some(c) = chars.next() {
        let stands_for = match c {
            '/' => {
                last.clear();
                whole.push('/');
                continue;
            }
            '$' if chars.peek() == Some(&'(') => {
                skip_to_close(&mut chars, '(', ')');
                '\u{0}'
            }
            '$' if chars.peek() == Some(&'{') => {
                let mut depth = 0;
                for c in chars.by_ref() {
                    match c {
                        '{' => depth += 1,
                        '}' => depth -= 1,
                        _ => {}
                    }
                    if depth == 0 {
                        break;
                    }
                }
                '$'
            }
            '`' => {
                chars.by_ref().find(|c| *c == '`');
                '\u{0}'
            }
            c => c,
        };
        last.push(stands_for);
        whole.push(stands_for);
    }
    // `[` opens a glob only where a `]` closes it.
    let glob_class = last
        .find('[')
        .is_some_and(|open| last[open + 1..].contains(']'));
    // `?` alone matches only a name one character long, which no CLI the floor reads has.
    let lone_one_character_glob = last == "?";
    split_in_braces
        || (last.contains(['*', '?']) && !lone_one_character_glob)
        || glob_class
        || merge::brace_expansion(&whole)
}

/// Whether a segment's words name a program that takes its script from stdin: a shell with
/// no `-c` and no script, or `source` and `.` of `/dev/stdin` (#7131), as every guard reads it
/// ([`shellwrap::takes_its_script_from_stdin`]).
fn takes_its_script_from_stdin(toks: &[String]) -> bool {
    let (prog, _env, argv) = shellwrap::split_env(toks);
    shellwrap::takes_its_script_from_stdin(&prog, &argv)
        || shellwrap::built_program_takes_its_script_from_stdin(&prog, &argv)
}

/// **A command substitution in a program word that could print a command** (#7131): the body of
/// the first one that does more than print a path ([`prints_only_a_path`]), read from the word
/// as the source spells it ([`shellseg::Reading::own_source`]), or the word itself where its
/// substitutions cannot be read. `None` for a program word with no substitution, or whose every
/// substitution prints a path (`$(git rev-parse --show-toplevel)/x.sh`).
fn substitution_that_could_print_a_command(
    reading: &shellseg::Reading,
    prog: &str,
) -> Option<String> {
    // A word that ends in `$` with `(` the next word is a substitution the segment walk left
    // unopened, as after a quoted part (`""$(…)`): the shell opens one there, or refuses the line.
    // It is read up to the program, or to the first word that is no assignment where the walk
    // reads the program from inside it.
    let own = &reading.own;
    let program_at = own.iter().position(|w| w == prog);
    let first_word = own.iter().position(|w| !is_assignment(w));
    let unopened = own.windows(2).enumerate().find(|(at, pair)| {
        pair[0].ends_with('$')
            && pair[1] == "("
            && (Some(*at) == first_word || program_at.is_some_and(|p| *at <= p))
    });
    if let Some((_, pair)) = unopened {
        return Some(format!("{}(", pair[0]));
    }
    // A process substitution (`<(…)`) is a path the shell hands the program, `/dev/fd/63`, and
    // never a command; its body is read as one by its own text.
    let command_substitution = format!("${}", shellseg::SUBSTITUTED);
    let funsub = contains_funsub(prog);
    if !(prog.contains(&command_substitution)
        || prog.contains("$(")
        || prog.contains('`')
        || funsub)
    {
        return None;
    }
    let source = reading
        .own
        .iter()
        .position(|w| w == prog)
        .and_then(|at| reading.own_source.get(at))
        .filter(|source| !source.is_empty())
        .map_or(prog, String::as_str);
    let (bodies, unclosed_funsub) = substitution_bodies(&shellseg::unbacktick(source), false);
    if bodies.is_empty() || unclosed_funsub {
        return Some(prog.to_owned());
    }
    bodies.into_iter().find(|body| !prints_only_a_path(body))
}

/// The variables a substitution that prints a path may read: the script's own path, which no
/// line sets.
const SCRIPT_PATHS: [&str; 5] = [
    "$0",
    "${0}",
    "$BASH_SOURCE",
    "${BASH_SOURCE}",
    "${BASH_SOURCE[0]}",
];

/// The `git rev-parse` options that print only a path of the checkout.
const GIT_PATH_OPTIONS: [&str; 9] = [
    "--show-toplevel",
    "--git-dir",
    "--git-common-dir",
    "--absolute-git-dir",
    "--show-prefix",
    "--show-cdup",
    "--show-superproject-working-tree",
    "--path-format=absolute",
    "--path-format=relative",
];

/// **Whether a substitution's body only prints a path** (#7131), so a program word built from it
/// is a path and not a command: one simple command, with no operator, redirection or
/// substitution in it, that is `git rev-parse` with options that print a checkout's path,
/// `dirname`, `realpath` or `readlink -f` of one path, `pwd`, `brew --prefix`, or `which` or
/// `command -v` of one name. Each operand is one literal word with no blank, glob or brace in
/// it, or the script's own path ([`SCRIPT_PATHS`]): `dirname 'gh pr merge 12/x'` prints a
/// command. Anything else could print any command, and is held.
fn prints_only_a_path(body: &str) -> bool {
    let Ok(toks) = shellseg::lex(body) else {
        return false;
    };
    if toks
        .iter()
        .any(|t| t.bare && t.text.chars().any(|c| "();<>|&\n".contains(c)))
    {
        return false;
    }
    let words: Vec<&str> = toks.iter().map(|t| t.text.as_str()).collect();
    let literal =
        |w: &str| !w.is_empty() && !w.contains(|c: char| c.is_whitespace() || "$`*?[{".contains(c));
    let path = |w: &str| SCRIPT_PATHS.contains(&w) || literal(w);
    match words[..] {
        ["git", "rev-parse", ref options @ ..] => {
            !options.is_empty() && options.iter().all(|o| GIT_PATH_OPTIONS.contains(o))
        }
        // One operand: `dirname` prints a line per operand, and the shell splits them into
        // words, so `dirname a/gh b/pr c/merge` prints `a b c`.
        ["dirname", p] => path(p) && !p.starts_with('-'),
        ["dirname", "--", p] => path(p),
        ["pwd"] | ["pwd", "-L" | "-P"] | ["brew", "--prefix"] => true,
        ["brew", "--prefix", formula] => literal(formula) && !formula.starts_with('-'),
        ["which", name] | ["command", "-v", name] => literal(name),
        ["realpath", p] | ["readlink", "-f", p] => path(p),
        _ => false,
    }
}

/// `line` with what stands in no command position blanked out, for the reading of a program
/// the shell builds (#7131): an arithmetic expansion or command (`$((2*3))`, `((i*2))`), a
/// `case` pattern through its `)` (`*)`, `y*|n*)`), and an array's words (`files=(src/*.rs)`).
/// A glob or a brace there is no program. A substitution inside an arithmetic expansion is
/// still read, by its own body. A line that will not lex keeps its patterns and its arrays.
///
/// And whether a `case` was met that the reading did not parse whole: a header that is not
/// `case WORD in` with the WORD read as the shell reads it, or a pattern that no `)` closes.
/// Such a line is held, never read on (round 6). The last is whether a `time` had an option
/// other than `-p`, which is held too and says so.
fn in_command_position(line: &str) -> (String, bool, bool) {
    let (line, unsure_arithmetic) = without_arithmetic(line);
    let Ok(toks) = shellseg::lex(&line) else {
        return (line, unsure_arithmetic, false);
    };
    let toks = shellseg::split_punctuation(toks);
    let source: Vec<char> = line.chars().collect();
    let mut chars = source.clone();
    // An arithmetic body with a backslash or a quote is one the reader cannot place the
    // parentheses of: held, never read on (round 7).
    let mut unparsed = unsure_arithmetic;
    let mut time_option = false;
    // Where a `;` is put in the blanks before a `do` or `{` that follows its header with none.
    let mut breaks: Vec<usize> = Vec::new();
    let mut blank = |from: isize, to: isize| {
        let (Ok(from), Ok(to)) = (usize::try_from(from), usize::try_from(to)) else {
            return;
        };
        for c in chars.iter_mut().take(to).skip(from) {
            *c = ' ';
        }
    };
    /// Where a `case` is: its patterns, or an arm's commands.
    enum Case {
        Patterns,
        Arm,
    }
    let mut cases: Vec<Case> = Vec::new();
    // Whether the next word stands where a command starts, as the shell's grammar reads it: the
    // line's first, after a control operator, or after a reserved word a command follows. A
    // word anywhere else is an argument, `case` and `do` included (#7131).
    let mut at_command = true;
    // Whether a reserved word would be one there: not after an assignment, a redirection or a
    // substitution, where `case` is a program's name and what follows it a subshell's (bash).
    let mut reserved = true;
    // The `for` and `select` still waiting for their `do` or `{`, which follow an arithmetic
    // header with no `;` between.
    let mut loops = 0usize;
    // Each `(` still open: where the line stands after the word a substitution is in, or `None`
    // for a subshell.
    let mut opened: Vec<Option<bool>> = Vec::new();
    let mut i = 0;
    while i < toks.len() {
        // Once a case is held the rest of the line is not read: the line is refused (round 7).
        if unparsed {
            break;
        }
        let tok = &toks[i];
        let bare = |text: &str| tok.bare && tok.text == text;
        // A word of a case carrying a `${` that does not close in it: the lexer split the
        // expansion at an operator inside it, so what follows is not read as the shell reads it.
        if !cases.is_empty() && tok.bare && has_unclosed_expansion(&tok.text) {
            unparsed = true;
            continue;
        }
        if matches!(cases.last(), Some(Case::Patterns)) && !bare("\n") {
            if bare("esac") {
                cases.pop();
                at_command = false;
                i += 1;
                continue;
            }
            // A pattern runs to the `)` that closes it; one that does not close is no pattern,
            // and the line is held.
            if let Some(close) = pattern_end(&toks, i) {
                blank(tok.start, toks[close].end);
                cases.pop();
                cases.push(Case::Arm);
                at_command = true;
                reserved = true;
                i = close + 1;
                continue;
            }
            unparsed = true;
            cases.pop();
        }
        if matches!(cases.last(), Some(Case::Arm))
            && tok.bare
            && (tok.text == ";;" || is_fallthrough(&toks, i))
        {
            cases.pop();
            cases.push(Case::Patterns);
            i += if is_fallthrough(&toks, i) { 2 } else { 1 };
            continue;
        }
        // `NAME=(…)`: an array's words, to the `)` that closes them.
        let opens_array = tok.text.ends_with('=')
            && toks
                .get(i + 1)
                .is_some_and(|t| t.bare && t.text == "(" && t.start == tok.end);
        if opens_array {
            let mut depth = 0usize;
            let mut j = i + 1;
            while let Some(t) = toks.get(j) {
                if t.bare && t.text == "(" {
                    depth += 1;
                } else if t.bare && t.text == ")" {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                j += 1;
            }
            let to = toks.get(j).map_or(isize::MAX, |t| t.end);
            blank(toks[i + 1].start, to);
            // An assignment before a command leaves the command still to come, and no reserved
            // word.
            reserved = false;
            i = j + 1;
            continue;
        }
        if bare("(") {
            // A substitution's `(` (`$(`, `<(`, `>(`) opens commands inside a word, and its `)`
            // goes back to where that word left the line; a subshell's `)` is followed by an
            // operator.
            let substitution = i
                .checked_sub(1)
                .and_then(|k| toks.get(k))
                .is_some_and(|prev| {
                    prev.end == tok.start
                        && (prev.text.ends_with('$')
                            || (prev.bare && matches!(prev.text.as_str(), "<" | ">")))
                });
            opened.push(substitution.then_some(at_command));
            at_command = true;
            reserved = true;
        } else if bare(")") {
            let was_substitution = opened.last().is_some_and(Option::is_some);
            at_command = opened.pop().flatten().unwrap_or(true);
            reserved = !was_substitution;
        } else if tok.bare && CONTROL_OPERATORS.contains(&tok.text.as_str()) {
            at_command = true;
            reserved = true;
        } else if tok.bare && REDIRECTIONS.contains(&tok.text.as_str()) {
            // The word after a redirection is its target, and where a command starts stays put.
            reserved = false;
            // A process substitution's `(` is no target: the `(` branch reads it.
            let process = toks
                .get(i + 1)
                .is_some_and(|n| n.bare && n.text == "(" && n.start == tok.end);
            i += if process { 1 } else { 2 };
            continue;
        } else if at_command && reserved && bare("esac") && matches!(cases.last(), Some(Case::Arm))
        {
            cases.pop();
            at_command = false;
        } else if bare("do") && loops > 0 {
            // `for ((…)) do`: the `do` follows the header with no `;`.
            loops -= 1;
            breaks.extend(
                usize::try_from(tok.start)
                    .ok()
                    .and_then(|at| at.checked_sub(1)),
            );
            at_command = true;
            reserved = true;
        } else if bare("{") && loops > 0 && !at_command {
            loops -= 1;
            breaks.extend(
                usize::try_from(tok.start)
                    .ok()
                    .and_then(|at| at.checked_sub(1)),
            );
            at_command = true;
            reserved = true;
        } else if at_command && reserved && bare("case") {
            // `case WORD in`, and only that, opens the patterns. The WORD is read as the shell
            // reads a word (`case_header_end`); a header that does not read that way is held.
            let header = usize::try_from(tok.end)
                .ok()
                .and_then(|end| case_header_end(&source, end));
            if let Some(end) = header {
                blank(tok.start, isize::try_from(end).unwrap_or(isize::MAX));
                cases.push(Case::Patterns);
                // From here on: a rescan from the first token after every header is quadratic.
                i = toks[i..]
                    .iter()
                    .position(|t| usize::try_from(t.start).is_ok_and(|s| s >= end))
                    .map_or(toks.len(), |at| i + at);
                continue;
            }
            unparsed = true;
            at_command = false;
        } else if at_command && reserved && bare("function") {
            // `function NAME`: the name is no command, and the body's `{` or `(` comes next.
            if let Some(name) = toks.get(i + 1) {
                blank(tok.start, name.end);
            }
            i += 2;
            continue;
        } else if at_command && reserved && bare("coproc") {
            // `coproc NAME compound`: the NAME is no command.
            let named = toks
                .get(i + 1)
                .is_some_and(|n| n.bare && !CONTROL_OPERATORS.contains(&n.text.as_str()))
                && toks.get(i + 2).is_some_and(|c| {
                    c.bare
                        && ["case", "{", "(", "while", "until", "if", "for", "select"]
                            .contains(&c.text.as_str())
                });
            if named {
                // A `case` after a NAME is not read as one: bash's reading of it is not
                // certain, so the line is held (round 7).
                if toks.get(i + 2).is_some_and(|c| c.bare && c.text == "case") {
                    unparsed = true;
                }
                // The NAME is blanked, so what the compound runs reads as the line's own.
                blank(tok.start, toks[i + 1].end);
            }
            i += if named { 2 } else { 1 };
            continue;
        } else if at_command && reserved && bare("time") {
            // `time -p`: its option is no command either. Any other word that starts with `-`
            // (`--` included: in bash 5, `time --` is followed by a real `case` and the other
            // compounds, and `time -p --` as well) is not read, so the line is held (round 7b).
            i += 1;
            if toks.get(i).is_some_and(|t| t.bare && t.text == "-p") {
                i += 1;
            }
            if toks.get(i).is_some_and(|t| t.text.starts_with('-')) {
                unparsed = true;
                time_option = true;
            }
            continue;
        } else if at_command && reserved && (bare("for") || bare("select")) {
            loops += 1;
            at_command = false;
        } else if at_command && reserved && tok.bare && COMMAND_FOLLOWS.contains(&tok.text.as_str())
        {
            // A reserved word a command follows leaves the next word where a command starts.
        } else if at_command && is_assignment(&tok.text) {
            // An assignment before a command leaves the command still to come.
            reserved = false;
        } else {
            at_command = false;
        }
        i += 1;
    }
    for at in breaks {
        if let Some(slot) = chars.get_mut(at).filter(|c| **c == ' ') {
            *slot = ';';
        }
    }
    (chars.into_iter().collect(), unparsed, time_option)
}

/// One past the `in` of the `case WORD in` whose `case` ends at `from`, with the WORD read as
/// the shell reads a word, or `None` where it is not one (an operator where the WORD stands, a
/// substitution, expansion or quote that does not close, anything but `in` after it).
fn case_header_end(source: &[char], from: usize) -> Option<usize> {
    let mut p = from;
    while source.get(p).is_some_and(|c| *c == ' ' || *c == '\t') {
        p += 1;
    }
    let end = word_end(source, p, 0)?;
    if end == p {
        return None;
    }
    p = end;
    while source.get(p).is_some_and(|c| c.is_whitespace()) {
        p += 1;
    }
    let word_in = source.get(p..p + 2)? == ['i', 'n'];
    let stops = source
        .get(p + 2)
        .is_none_or(|c| c.is_whitespace() || ";|&()<>".contains(*c));
    (word_in && stops).then_some(p + 2)
}

/// One past the shell word that starts at `p`: quotes, escapes and the expansions (`$(…)`,
/// `${…}`, `$[…]`, backticks) read whole, a blank or an operator ending it. `None` where one
/// does not close.
fn word_end(s: &[char], mut p: usize, nest: usize) -> Option<usize> {
    while let Some(&c) = s.get(p) {
        match c {
            '\\' => p += 2,
            '\'' => p = s.get(p + 1..)?.iter().position(|q| *q == '\'')? + p + 2,
            '"' => p = skip_double_quoted(s, p + 1, deeper(nest)?)?,
            '`' => p = skip_backtick(s, p + 1)?,
            '$' => match s.get(p + 1) {
                Some('(') => p = skip_paren(s, p + 2, deeper(nest)?)?,
                Some('{') => p = skip_brace(s, p + 2, deeper(nest)?)?,
                Some('[') => p = s.get(p + 2..)?.iter().position(|q| *q == ']')? + p + 3,
                _ => p += 1,
            },
            c if c.is_whitespace() || ";|&()<>".contains(c) => break,
            _ => p += 1,
        }
    }
    Some(p.min(s.len()))
}

std::thread_local! {
    /// Whether a reading of this thread's line went past [`MAX_NEST`] (round 7).
    static NESTED_TOO_DEEP: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// How many expansions deep the reader follows one inside another to find where a word or a
/// substitution ends. No real command nests this deep, and without a bound a line of thousands
/// of `$(` would exhaust the stack: past it the line is held.
const MAX_NEST: usize = 128;

/// Whether a reading went past [`MAX_NEST`] since this was last asked, and forgets it.
fn nested_too_deep() -> bool {
    NESTED_TOO_DEEP.with(|flag| flag.replace(false))
}

/// The refusal of a line nested past [`MAX_NEST`].
fn too_nested(fix: &str) -> String {
    format!(
        "{fix}{} This line nests expansions too deep to read. {WRITE_IT_OUT}",
        merge::UNREADABLE
    )
}

/// Counts one more level of nesting, or notes that the reader went too deep and says so.
fn deeper(nest: usize) -> Option<usize> {
    if nest >= MAX_NEST {
        NESTED_TOO_DEEP.with(|flag| flag.set(true));
        CUT_SHORT.set(true);
        return None;
    }
    Some(nest + 1)
}

/// Whether a substitution's body holds what the close of the substitution is not reliably found
/// past: a comment (a `#` where a word starts), a heredoc whose delimiter line is not in the body
/// (`<<`, not a here-string's `<<<`), or a `$'` quote, none inside quotes of its own (round 7).
/// A heredoc that is closed inside the body is read past: its text is data.
fn body_the_reader_cannot_close(body: &str) -> bool {
    let chars: Vec<char> = body.chars().collect();
    let (mut single, mut double) = (false, false);
    // The heredocs opened on this line, whose bodies start at the next one: delimiter and `<<-`.
    let mut pending: Vec<(String, bool, bool)> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let word_start = i == 0 || chars[i - 1].is_whitespace() || ";&|()<>".contains(chars[i - 1]);
        match c {
            '\n' if !single && !double && !pending.is_empty() => {
                // Each pending heredoc runs to a line that is its delimiter.
                let mut at = i + 1;
                for (delimiter, dash, quoted) in std::mem::take(&mut pending) {
                    loop {
                        if at > chars.len() {
                            return true;
                        }
                        let end = chars[at.min(chars.len())..]
                            .iter()
                            .position(|c| *c == '\n')
                            .map_or(chars.len(), |n| at + n);
                        let line: String = chars[at.min(chars.len())..end].iter().collect();
                        let line = if dash {
                            line.trim_start_matches('\t')
                        } else {
                            &line
                        };
                        at = end + 1;
                        if line == delimiter {
                            break;
                        }
                        // An unquoted body joins a line that ends in `\` to the next one, which
                        // may then be, or hide, the delimiter: held (round 7b).
                        if !quoted && line.ends_with('\\') {
                            return true;
                        }
                    }
                }
                i = at.saturating_sub(1);
            }
            '\\' if !single => i += 1,
            '\'' if !double => single = !single,
            '"' if !single => double = !double,
            _ if single => {}
            '$' if !double && chars.get(i + 1) == Some(&'\'') => return true,
            '#' if !double && word_start => return true,
            '<' if !double
                && chars.get(i + 1) == Some(&'<')
                && chars.get(i + 2) != Some(&'<')
                && (i == 0 || chars[i - 1] != '<') =>
            {
                let mut j = i + 2;
                let dash = chars.get(j) == Some(&'-');
                if dash {
                    j += 1;
                }
                while chars.get(j).is_some_and(|c| *c == ' ' || *c == '\t') {
                    j += 1;
                }
                let mut raw = String::new();
                while let Some(&d) = chars.get(j) {
                    // Bash ends the word only at a blank, a newline or a metacharacter: a CR, FF,
                    // VT or NBSP stays in it, so the delimiter is not the plain word it looks.
                    if matches!(d, ' ' | '\t' | '\n') || ";&|()<>".contains(d) {
                        break;
                    }
                    raw.push(d);
                    j += 1;
                }
                // Read past only a plain word, bare or wholly quoted (round 7b): any other
                // spelling (a backslash, a `$'`, a part quote) is one the reader does not know.
                let plain = |w: &str| {
                    !w.is_empty() && w.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                };
                let (delimiter, quoted) = match (raw.chars().next(), raw.chars().last()) {
                    (Some(q @ ('\'' | '"')), Some(e)) if raw.len() >= 3 && q == e => {
                        (raw[1..raw.len() - 1].to_owned(), true)
                    }
                    _ => (raw.clone(), false),
                };
                if !plain(&delimiter) {
                    return true;
                }
                pending.push((delimiter, dash, quoted));
                i = j - 1;
            }
            _ => {}
        }
        i += 1;
    }
    !pending.is_empty()
}

/// One past the `"` that closes the double quotes opened before `p`.
fn skip_double_quoted(s: &[char], mut p: usize, nest: usize) -> Option<usize> {
    while let Some(&c) = s.get(p) {
        match c {
            '\\' => p += 2,
            '"' => return Some(p + 1),
            '`' => p = skip_backtick(s, p + 1)?,
            '$' if opened_by_dollar(s, p).is_some() => {
                p = skip_paren(s, opened_by_dollar(s, p)?, deeper(nest)?)?;
            }
            '$' if funsub_opens(s, p) => {
                let open = shellseg::spliced_end(s, p, "${").unwrap_or(p + 2);
                p = skip_funsub(s, open, deeper(nest)?)?;
            }
            '$' if s.get(p + 1) == Some(&'{') => p = skip_brace(s, p + 2, deeper(nest)?)?,
            _ => p += 1,
        }
    }
    None
}

/// One past the backtick that closes the pair opened before `p`.
fn skip_backtick(s: &[char], mut p: usize) -> Option<usize> {
    while let Some(&c) = s.get(p) {
        match c {
            '\\' => p += 2,
            '`' => return Some(p + 1),
            _ => p += 1,
        }
    }
    None
}

/// One past the `)` that closes the substitution opened before `p`, quotes and nested
/// substitutions read whole, or `None` where nothing closes it.
fn skip_paren(s: &[char], mut p: usize, nest: usize) -> Option<usize> {
    let mut depth = 0usize;
    // The quoted heredocs opened on this line, whose bodies are data: a `)` in one closes nothing.
    let mut pending: Vec<(String, bool)> = Vec::new();
    while let Some(&c) = s.get(p) {
        match c {
            '\n' if !pending.is_empty() => {
                p += 1;
                for (delimiter, dash) in std::mem::take(&mut pending) {
                    p = after_heredoc_body(s, p, &delimiter, dash)?;
                }
            }
            // A here-string (`<<<'x'`) opens no heredoc: its three characters are read as one.
            '<' if s.get(p + 1) == Some(&'<') && s.get(p + 2) == Some(&'<') => p += 3,
            '<' if s.get(p + 1) == Some(&'<') => match quoted_heredoc_at(s, p) {
                Some((delimiter, dash, after)) => {
                    pending.push((delimiter, dash));
                    p = after;
                }
                None => p += 2,
            },
            '\\' => p += 2,
            '\'' => p = s.get(p + 1..)?.iter().position(|q| *q == '\'')? + p + 2,
            '"' => p = skip_double_quoted(s, p + 1, deeper(nest)?)?,
            '`' => p = skip_backtick(s, p + 1)?,
            '$' if opened_by_dollar(s, p).is_some() => {
                p = skip_paren(s, opened_by_dollar(s, p)?, deeper(nest)?)?;
            }
            '$' if funsub_opens(s, p) => {
                let open = shellseg::spliced_end(s, p, "${").unwrap_or(p + 2);
                p = skip_funsub(s, open, deeper(nest)?)?;
            }
            '$' if s.get(p + 1) == Some(&'{') => p = skip_brace(s, p + 2, deeper(nest)?)?,
            '(' => {
                depth += 1;
                p += 1;
            }
            ')' if depth == 0 => return Some(p + 1),
            ')' => {
                depth -= 1;
                p += 1;
            }
            _ => p += 1,
        }
    }
    None
}

/// A heredoc `<<[-]'WORD'` or `<<[-]"WORD"` (a plain word, wholly quoted, so its body is data)
/// opened at `p`: its delimiter, whether it is `<<-`, and where the operator and word end.
/// `None` for any other spelling, which the caller reads as it always did.
fn quoted_heredoc_at(s: &[char], p: usize) -> Option<(String, bool, usize)> {
    let mut j = p + 2;
    let dash = s.get(j) == Some(&'-');
    if dash {
        j += 1;
    }
    while s.get(j).is_some_and(|c| *c == ' ' || *c == '\t') {
        j += 1;
    }
    let quote = *s.get(j).filter(|c| matches!(c, '\'' | '"'))?;
    let word_end = j + 1 + s.get(j + 1..)?.iter().position(|c| *c == quote)?;
    let word: String = s[j + 1..word_end].iter().collect();
    let plain = !word.is_empty() && word.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    plain.then_some((word, dash, word_end + 1))
}

/// Where the body of a heredoc ends, starting at the line `from`: one past its delimiter's line,
/// or `None` where no line is the delimiter.
fn after_heredoc_body(s: &[char], mut from: usize, delimiter: &str, dash: bool) -> Option<usize> {
    while from <= s.len() {
        let end = s[from.min(s.len())..]
            .iter()
            .position(|c| *c == '\n')
            .map_or(s.len(), |n| from + n);
        let line: String = s[from.min(s.len())..end].iter().collect();
        let line = if dash {
            line.trim_start_matches('\t')
        } else {
            &line
        };
        if line == delimiter {
            return Some(end);
        }
        from = end + 1;
    }
    None
}

/// One past the `}` that closes the bash 5.3 `${ …;` opened before `p` (#7246), or `None`.
///
/// Its body is commands, so the `}` that closes it is a word in command position: after `;`, `&`,
/// `|` or a newline, or at the start. A `{` in command position opens a group of its own that a
/// `}` of its own closes. Quotes and nested substitutions are read whole.
///
/// A command starts nowhere else, so these start none (#7250): the `&` of `>&`, `<&` and `&>` and
/// the `|` of `>|`, which are redirections; a `(`, which is read whole to its `)` (a subshell, an
/// array, a function's `()`, a `<(…)`), so a `}` inside it closes nothing; and a `[[ … ]]`, in
/// whose `&&` and `||` a word is an operand. Read strictly, so a close the reader is unsure of is
/// no close and the line is refused, never half read: an unclosed `(` or `[[` ends in `None`.
fn skip_funsub(s: &[char], mut p: usize, nest: usize) -> Option<usize> {
    let mut groups = 0usize;
    let mut at_command = true;
    let mut in_test = false;
    let blank = |c: Option<&char>| c.is_none_or(|c| c.is_whitespace());
    while let Some(&c) = s.get(p) {
        let command = std::mem::replace(&mut at_command, false);
        let before = p.checked_sub(1).and_then(|at| s.get(at));
        match c {
            '\\' => p += 2,
            '\'' => p = s.get(p + 1..)?.iter().position(|q| *q == '\'')? + p + 2,
            '"' => p = skip_double_quoted(s, p + 1, deeper(nest)?)?,
            '`' => p = skip_backtick(s, p + 1)?,
            '$' if opened_by_dollar(s, p).is_some() => {
                p = skip_paren(s, opened_by_dollar(s, p)?, deeper(nest)?)?;
            }
            '$' if funsub_opens(s, p) => {
                let open = shellseg::spliced_end(s, p, "${").unwrap_or(p + 2);
                p = skip_funsub(s, open, deeper(nest)?)?;
            }
            '$' if s.get(p + 1) == Some(&'{') => p = skip_brace(s, p + 2, deeper(nest)?)?,
            '[' if command && !in_test && s.get(p + 1) == Some(&'[') && blank(s.get(p + 2)) => {
                in_test = true;
                p += 2;
            }
            ']' if in_test
                && s.get(p + 1) == Some(&']')
                && blank(before)
                && (blank(s.get(p + 2)) || matches!(s.get(p + 2), Some(';' | '&' | '|' | ')'))) =>
            {
                in_test = false;
                p += 2;
            }
            '(' => {
                p = skip_paren(s, p + 1, deeper(nest)?)?;
                // A function's `()` is followed by its body.
                at_command = true;
            }
            _ if in_test => p += 1,
            '&' if matches!(before, Some('>' | '<')) || s.get(p + 1) == Some(&'>') => p += 1,
            '|' if before == Some(&'>') => p += 1,
            ';' | '&' | '|' | '\n' => {
                at_command = true;
                p += 1;
            }
            '{' if command && blank(s.get(p + 1)) => {
                groups += 1;
                at_command = true;
                p += 1;
            }
            '}' if command && groups == 0 => return Some(p + 1),
            '}' if command => {
                groups -= 1;
                p += 1;
            }
            c if c.is_whitespace() => {
                at_command = command;
                p += 1;
            }
            _ => p += 1,
        }
    }
    None
}

/// One past the `}` that closes the `${` opened before `p`, or `None`.
fn skip_brace(s: &[char], mut p: usize, nest: usize) -> Option<usize> {
    let mut depth = 0usize;
    while let Some(&c) = s.get(p) {
        match c {
            '\\' => p += 2,
            '\'' => p = s.get(p + 1..)?.iter().position(|q| *q == '\'')? + p + 2,
            '"' => p = skip_double_quoted(s, p + 1, deeper(nest)?)?,
            '`' => p = skip_backtick(s, p + 1)?,
            '$' if opened_by_dollar(s, p).is_some() => {
                p = skip_paren(s, opened_by_dollar(s, p)?, deeper(nest)?)?;
            }
            '$' if s.get(p + 1) == Some(&'{') => {
                depth += 1;
                p += 2;
            }
            '}' if depth == 0 => return Some(p + 1),
            '}' => {
                depth -= 1;
                p += 1;
            }
            _ => p += 1,
        }
    }
    None
}

/// Whether `text` has the word `case` in it, anywhere a command could stand.
fn names_a_case(text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    let word = |c: char| c.is_alphanumeric() || "_-./$".contains(c);
    chars.windows(4).enumerate().any(|(at, w)| {
        w == ['c', 'a', 's', 'e']
            && (at == 0 || !word(chars[at - 1]))
            && chars.get(at + 4).is_none_or(|c| !word(*c))
    })
}

/// The operators after which a command starts.
const CONTROL_OPERATORS: [&str; 8] = [";", ";;", "&&", "||", "|", "|&", "&", "\n"];

/// The redirection operators, each of which takes the word after it as its target.
const REDIRECTIONS: [&str; 9] = ["<", ">", ">>", "<<", "<<<", "<&", ">&", "<>", ">|"];

/// The reserved words after which a command starts, where they stand as reserved words: at a
/// command's start themselves.
const COMMAND_FOLLOWS: [&str; 11] = [
    "!", "{", "then", "do", "else", "elif", "if", "while", "until", "time", "coproc",
];

/// Whether a word is an assignment, `NAME=value`.
fn is_assignment(word: &str) -> bool {
    word.split_once('=').is_some_and(|(name, _)| {
        let mut chars = name.chars();
        chars
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

/// The index of the `)` that closes the `case` pattern starting at `at` (an optional `(`, then
/// words joined by `|`), or `None` where an operator ends it first or nothing closes it.
fn pattern_end(toks: &[shellseg::Tok], at: usize) -> Option<usize> {
    let mut j = at;
    if toks.get(j).is_some_and(|t| t.bare && t.text == "(") {
        j += 1;
    }
    let mut depth = 0usize;
    while let Some(t) = toks.get(j) {
        if t.bare && has_unclosed_expansion(&t.text) {
            return None;
        }
        if t.bare && t.text.chars().all(|c| "();<>|&\n".contains(c)) {
            match t.text.as_str() {
                "(" => depth += 1,
                ")" if depth == 0 => return Some(j),
                ")" => depth -= 1,
                "|" => {}
                _ => return None,
            }
        }
        j += 1;
    }
    None
}

/// Whether a word holds a `${` that no `}` closes within it: the lexer split it at an operator
/// inside the expansion (`${y:-(}`, `${y:-;;}`), so the words after it are not read as the shell
/// reads them (round 7).
fn has_unclosed_expansion(word: &str) -> bool {
    let chars: Vec<char> = word.chars().collect();
    let mut open = 0usize;
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '\\' => i += 1,
            '$' if chars.get(i + 1) == Some(&'{') => {
                open += 1;
                i += 1;
            }
            '}' => open = open.saturating_sub(1),
            _ => {}
        }
        i += 1;
    }
    open > 0
}

/// Whether the token at `at` is `;&` or `;;&`, which end a `case` arm as `;;` does.
fn is_fallthrough(toks: &[shellseg::Tok], at: usize) -> bool {
    let tok = &toks[at];
    tok.bare
        && (tok.text == ";" || tok.text == ";;")
        && toks
            .get(at + 1)
            .is_some_and(|next| next.bare && next.text == "&" && next.start == tok.end)
}

/// `line` with each arithmetic expansion (`$((…))`) as `0` and each arithmetic command
/// (`((…))` where a command starts) as `:`. A `$((` whose parentheses do not close as `))` is a
/// command substitution of a subshell, and kept. And whether one of them had a `\` or a quote in
/// it, where the parentheses are not read as the shell reads them: the line is then held
/// (round 7).
fn without_arithmetic(line: &str) -> (String, bool) {
    let chars: Vec<char> = line.chars().collect();
    let mut out = String::with_capacity(line.len());
    let mut unsure = false;
    let mut i = 0;
    while i < chars.len() {
        let expansion = chars[i] == '$' && chars.get(i + 1) == Some(&'(');
        let at = if expansion { i + 1 } else { i };
        let command = !expansion
            && chars[i] == '('
            && i.checked_sub(1)
                .and_then(|k| chars.get(k))
                .is_none_or(|c| matches!(c, ' ' | '\t' | '\n' | ';' | '&' | '|'));
        if (expansion || command)
            && chars.get(at + 1) == Some(&'(')
            && let Some(end) = arithmetic_end(&chars, at)
        {
            unsure |= chars[at..end]
                .iter()
                .any(|c| matches!(c, '\\' | '\'' | '"'));
            out.push(if expansion { '0' } else { ':' });
            i = end;
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    (out, unsure)
}

/// One past the `))` that closes the `((` at `at`, where the inner `(` closes right before the
/// outer one; `None` where it does not, or never closes.
fn arithmetic_end(chars: &[char], at: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (j, c) in chars.iter().enumerate().skip(at) {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 1 {
                    return (chars.get(j + 1) == Some(&')')).then_some(j + 2);
                }
            }
            _ => {}
        }
    }
    None
}

/// Steps `chars` past the `close` that balances the `open` it stands on.
fn skip_to_close(chars: &mut std::iter::Peekable<std::str::Chars>, open: char, close: char) {
    let mut depth = 0;
    for c in chars.by_ref() {
        if c == open {
            depth += 1;
        } else if c == close {
            depth -= 1;
        }
        if depth == 0 {
            break;
        }
    }
}

/// **The commands the floor reads in a line** (#7092): each segment's own words, a
/// substitution one word in its place ([`shellseg::Reading::own`]), and its words with every
/// substitution's handed out to it ([`shellseg::Reading::outward`]), which shows the floor
/// what a substitution could put on the line, unless its own words name no program.
///
/// `A=$(true) gh pr merge 12` is a `gh pr merge` only in its own words. `id=$(gh api … | head
/// -1)` runs nothing but its substitution, whose commands are segments of their own, so it is
/// not read outward as a `gh api` with `head`'s `-1` among its flags.
fn commands_of(line: &str) -> Vec<Vec<String>> {
    commands_from(&shellseg::segment_readings(line))
}

/// [`commands_of`] the line whose segments are `readings`.
fn commands_from(readings: &[shellseg::Reading]) -> Vec<Vec<String>> {
    let mut commands = Vec::new();
    for reading in readings {
        let runs_a_program = !shellwrap::split_env(&reading.own).0.is_empty();
        // A definition's body is read as the commands it will run (`f() { gh pr merge 12; }`).
        for toks in [&reading.outward, &reading.own] {
            if let Some(at) = shellwrap::past_function_headers(toks) {
                commands.push(toks[at..].to_vec());
            }
        }
        if runs_a_program && reading.outward != reading.own {
            commands.push(reading.outward.clone());
        }
        commands.push(reading.own.clone());
    }
    commands
}

/// Whether a segment is a shell, or a program the shell builds that could be one, which runs a
/// script handed to it as a file or on stdin.
fn hands_a_script_to_a_shell(toks: &[String]) -> bool {
    let (prog, ..) = shellwrap::split_env(toks);
    shellwrap::runs_a_script_file(&prog) || prog.contains(['$', '`'])
}

/// Whether what a segment prints is its own words, read as a line (#7709): `echo`, `printf` and
/// zsh's `print`, `yes`, which prints them again and again, or a program handed a here-string,
/// whose text the line spells out.
fn prints_its_words(toks: &[String]) -> bool {
    let (prog, _env, argv) = shellwrap::split_env(toks);
    matches!(
        base_lower(&prog).as_str(),
        "echo" | "printf" | "print" | "yes"
    ) || argv.iter().any(|w| w == "<<<")
}

/// What a segment could print into a shell reading stdin: its words as one line, with and
/// without the producer's own leading options (`echo -n`, `printf --`) and, for `printf`, its
/// format; and each word that is a line of its own.
pub(crate) fn fed_lines(toks: &[String]) -> Vec<String> {
    let (prog, _env, argv) = shellwrap::split_env(toks);
    let words = argv.get(1..).unwrap_or(&[]);
    let past_options = words
        .iter()
        .position(|w| !w.starts_with('-'))
        .map_or(&[][..], |at| &words[at..]);
    let mut lines = vec![words.join(" "), past_options.join(" ")];
    if base_lower(&prog) == "printf" {
        lines.push(past_options.get(1..).unwrap_or(&[]).join(" "));
    }
    lines.extend(words.iter().filter(|w| w.contains(' ')).cloned());
    lines.dedup();
    lines
}

/// The bodies of the outermost command and process substitutions in a line: `$(…)`, `` `…` ``,
/// `<(…)` and `>(…)`. A `$((` is an arithmetic expansion only where it closes as `))`; one that
/// does not is a command substitution of a subshell, as bash reads it (#7131). Quoting is not read, so a substitution in single quotes is read too, which
/// only ever refuses more; the caller asks only of a line where the shell runs one. Unbalanced, a
/// body runs to the end of the line. A nested one is found when its body is read in turn.
/// Without `with_process_substitutions`, only command substitutions are read.
///
/// **A bash 5.3 `${ …; }` or `${| …; }` is one too, in quotes or out** (#7246), read to the `}`
/// that closes it as a command ([`skip_funsub`]); a `${` that never closes runs to the line's
/// end, and the second answer says so, for the caller to refuse the line as one it cannot read.
fn substitution_bodies(line: &str, with_process_substitutions: bool) -> (Vec<String>, bool) {
    let chars: Vec<char> = line.chars().collect();
    let mut out = Vec::new();
    let mut unclosed_funsub = false;
    let mut i = 0;
    while i < chars.len() {
        if funsub_opens(&chars, i) {
            let open = shellseg::spliced_end(&chars, i, "${").unwrap_or(i + 2);
            let (end, next) = match skip_funsub(&chars, open, 0) {
                Some(after) => (after - 1, after),
                None => {
                    // One the shell would run (after a blank, a newline or `|`) and never closes
                    // is a line to refuse; the wider spellings it refuses itself.
                    unclosed_funsub |= livesub::funsub_at(&chars, i);
                    (chars.len(), chars.len())
                }
            };
            out.push(chars[open..end].iter().collect());
            i = next;
            continue;
        }
        // Where the body starts, past the `(`: a line continuation between it and the `$`, `<`
        // or `>` is taken out first, wherever the word stands, quoted or not (#9778).
        let open = match chars[i] {
            '$' => opened_by_dollar(&chars, i),
            '<' if with_process_substitutions => shellseg::spliced_end(&chars, i, "<("),
            '>' if with_process_substitutions => shellseg::spliced_end(&chars, i, ">("),
            _ => None,
        };
        let open = open.filter(|&open| {
            !(chars[i] == '$'
                && open == i + 2
                && chars.get(open) == Some(&'(')
                && arithmetic_end(&chars, i + 1).is_some())
        });
        if let Some(open) = open {
            // The close is found as the shell finds it, past a quoted or escaped `)`.
            let (end, next) = match skip_paren(&chars, open, 0) {
                Some(after) => (after - 1, after),
                None => (chars.len(), chars.len()),
            };
            out.push(chars[open..end].iter().collect());
            i = next;
            continue;
        }
        if chars[i] == '`' {
            let close = chars[i + 1..].iter().position(|c| *c == '`');
            let end = close.map_or(chars.len(), |at| i + 1 + at);
            out.push(chars[i + 1..end].iter().collect());
            i = end + 1;
            continue;
        }
        i += 1;
    }
    (out, unclosed_funsub)
}

/// One past the `(` of a `$(` that opens at `i`, a line continuation between the `$` and the
/// `(` taken out as the shell takes it, in any word (#9778).
fn opened_by_dollar(chars: &[char], i: usize) -> Option<usize> {
    shellseg::spliced_end(chars, i, "$(")
}

/// Whether a bash 5.3 `${ …; }` or `${| …; }` opens at `i`, read as widely as the floor needs
/// (#7246): `${` followed by anything that does not start a parameter expansion — a letter, a
/// digit, `_`, or one of `#?@*!$-` — in quotes as out of them. The shell runs it only after a
/// blank, a newline or `|` ([`livesub::funsub_at`]) and refuses the rest as a bad substitution, so
/// the wider reading only ever holds more. It is the floor's own, because the leak and prose
/// guards' answers are recorded against the narrower one.
fn funsub_opens(chars: &[char], i: usize) -> bool {
    livesub::funsub_at(chars, i)
        || shellseg::spliced_end(chars, i, "${").is_some_and(|j| {
            chars
                .get(shellseg::past_continuations(chars, j))
                .is_some_and(|c| {
                    !(c.is_ascii_alphanumeric()
                        || matches!(c, '_' | '#' | '?' | '@' | '*' | '!' | '$' | '-'))
                })
        })
}

/// Whether `text` holds a `${` that only the wide reading ([`funsub_opens`]) takes for a
/// substitution. A `${` the shell reads as text is none (#7250): one escaped, or inside single
/// quotes or `$'…'`, as in `grep -E '\${[A-Z_]+}'`. Double quotes run it, so they are read as
/// open text; an unterminated single quote is read as none, which only holds more. The shell's
/// own spellings are [`livesub::live_substitution`]'s, which reads quotes, so a literal
/// `'${ x; }'` stays one.
fn contains_wide_funsub(text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    let mut in_double = false;
    while i < chars.len() {
        match chars[i] {
            '\\' => i += 2,
            '"' => {
                in_double = !in_double;
                i += 1;
            }
            '\'' if !in_double => {
                i = chars[i + 1..]
                    .iter()
                    .position(|c| *c == '\'')
                    .map_or(i + 1, |at| i + at + 2);
            }
            '$' if !in_double && chars.get(i + 1) == Some(&'\'') => {
                i = livesub::ansi_c_end(&chars, i + 2);
            }
            _ => {
                if funsub_opens(&chars, i) && !livesub::funsub_at(&chars, i) {
                    return true;
                }
                i += 1;
            }
        }
    }
    false
}

/// Whether `text` holds a bash 5.3 `${ …; }` as the shell runs it ([`livesub::funsub_at`]), not a
/// parameter expansion. The wider spellings are left to [`contains_wide_funsub`]: a word the
/// shell refuses is no program, and the recorded answers hold none of them held.
fn contains_funsub(text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    (0..chars.len()).any(|i| livesub::funsub_at(&chars, i))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #9810: a quote in a comment joins no line to the next one, in a text whose quotes do not
    /// balance, and what a comment says is still no command.
    #[test]
    fn the_line_after_a_comment_that_holds_a_quote_is_read_where_a_quote_is_left_open() {
        for cmd in [
            "echo a # it's\ngh pr merge 5\necho '",
            "echo a #x \"y\ngh pr merge 5\n\"",
            "echo a \\\n# it's\ngh pr merge 5\necho '",
            "echo a # it's\ngh pr \\\nmerge 5\necho '",
            "echo a # it's\nglab mr merge 5\necho '",
            "echo a # it's\ngit push origin v1.2.3\necho '",
        ] {
            assert!(release_floor_reason(cmd, true).is_some(), "{cmd:?}");
            assert_eq!(release_floor_reason(cmd, false), None, "{cmd:?}");
        }
        for cmd in [
            "echo a # it's gh pr merge 5\necho '",
            "echo a # it's\n# gh pr merge 5\necho '",
            "echo a # it's\ngh pr view 5\necho '",
        ] {
            assert_eq!(release_floor_reason(cmd, true), None, "{cmd:?}");
        }
    }

    /// Texts that do not lex whose lines the fallback cannot place: a heredoc fed to a program
    /// that is no shell before a comment that holds a quote, and a line ending in an even run of
    /// backslashes. `{}` is the merge.
    const UNPLACED: &[&str] = &[
        "cat <<E\nx\nE\necho a # it's\n{}\necho '",
        "cat <<'E'\nx\nE\necho a # it's\n{}\necho '",
        "cat <<E\nx\nE\necho a # it's\n{}\necho \\",
        "cat <<E\nx\nE\necho a #x \"y\n{}\n\"",
        "cat <<E >/dev/null\nx\nE\necho a # it's\n{}\necho '",
        "tee /dev/null <<E\nx\nE\necho a # it's\n{}\necho '",
        "wc -l <<E\nx\nE\necho a # it's\n{}\necho \"",
        "grep -c x <<E\nx\nE\necho a # it's\n{}\necho '",
        "sed -n p <<E\nx\nE\necho a # it's\n{}\necho '",
        "while read l; do :; done <<E\nx\nE\necho a # it's\n{}\necho '",
        "echo a # it's\ncat <<E\nit's\nE\n{}\necho '",
        "# it's\ncat <<E\nit's\nE\n{}\necho '",
        "echo y \\\\\n{}\necho '",
        "echo y\\\\\n{}\necho '",
        "echo y \\\\\\\\\n{}\necho '",
        "echo y \\\\\n{}\necho \"",
        "echo y \\\\\n{}\necho \\",
    ];

    /// #9829's review: where the line fallback cannot place the lines of a text that does not
    /// lex, a forge merge it names is refused unattended, and default mode still hears nothing.
    #[test]
    fn a_merge_in_a_text_whose_lines_cannot_be_placed_is_refused_unattended() {
        for shape in UNPLACED {
            for call in ["gh pr merge 5", "glab mr merge 5"] {
                let cmd = shape.replace("{}", call);
                let said = release_floor_reason(&cmd, true);
                assert!(
                    said.as_deref()
                        .is_some_and(|s| s.contains(merge::UNREADABLE)),
                    "{cmd:?}: {said:?}"
                );
                assert_eq!(release_floor_reason(&cmd, false), None, "{cmd:?}");
            }
        }
    }

    /// #9963: a text of [`UNPLACED`] whose heredoc body runs to hundreds of lines is answered as
    /// the same text with its one-line body: a held command it names is refused as unreadable
    /// unattended, one that is not held is let through as before, and default mode hears
    /// nothing. The layout reads such a body as one quoted command line after the comment's
    /// quote, which it now reads as it grows.
    #[test]
    fn a_long_heredoc_body_in_a_text_whose_lines_cannot_be_placed_is_read_as_a_short_one() {
        let body = "  some text on a line\n".repeat(400);
        let mut wrong = Vec::new();
        for shape in UNPLACED {
            let long = shape
                .replacen("<<E\nx\n", &format!("<<E\n{body}"), 1)
                .replacen("<<'E'\nx\n", &format!("<<'E'\n{body}"), 1)
                .replacen("<<E\nit's\n", &format!("<<E\n{body}it's\n"), 1);
            if long == *shape {
                continue;
            }
            for call in [
                "gh pr merge 5",
                "glab mr merge 5",
                "gh release create v1.2.3",
                "gh pr view 5",
                "echo done",
                "git status",
            ] {
                let (short, long) = (shape.replace("{}", call), long.replace("{}", call));
                let said = release_floor_reason(&long, true);
                if said.is_some() != release_floor_reason(&short, true).is_some() {
                    wrong.push(format!("{short:?} with a long body: {said:?}"));
                }
                if call.contains("merge") && !said.is_some_and(|s| s.contains(merge::UNREADABLE)) {
                    wrong.push(format!("{short:?} with a long body is not refused unread"));
                }
                if release_floor_reason(&long, false).is_some() {
                    wrong.push(format!("{short:?} with a long body, attended"));
                }
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// #9899's review: every verb the floor holds written plainly is held in the same texts, not
    /// only `merge`: a forge CLI's own alias of a held verb, each name charter has had, a
    /// release and a skill's publishing. Only the merges are the merge half's.
    #[test]
    fn every_verb_the_floor_holds_in_a_text_whose_lines_cannot_be_placed_is_refused_unattended() {
        let merges = [
            "glab mr accept 5",
            "glab mr acc'e'pt 5",
            "purlis change land x",
            "edm change land x",
        ];
        let releases = [
            "gh release create v1.2.3",
            "gh release create v1.2.3 --generate-notes",
            "gh release new v1.2.3",
            "glab release create v1.2.3",
            "purlis skill publish x",
            "charter skill publish x",
        ];
        let mut missed = Vec::new();
        for call in merges.iter().chain(&releases) {
            assert!(
                release_floor_reason(call, true).is_some(),
                "{call:?} plainly"
            );
            for shape in UNPLACED {
                let cmd = shape.replace("{}", call);
                let said = release_floor_reason(&cmd, true);
                if !said
                    .as_deref()
                    .is_some_and(|s| s.contains(merge::UNREADABLE))
                {
                    missed.push(format!("{cmd:?}: {said:?}"));
                }
                assert_eq!(release_floor_reason(&cmd, false), None, "{cmd:?}");
                let merge = merge_reason(&cmd);
                if merge.is_some() != merges.contains(call) {
                    missed.push(format!("{cmd:?}, the merge half: {merge:?}"));
                }
            }
        }
        assert!(missed.is_empty(), "{}", missed.join("\n"));
    }

    /// Asserts each of `calls` is refused unattended written plainly, and refused as unreadable
    /// unattended in every text of [`UNPLACED`], where default mode still hears nothing; and that
    /// the merge half refuses it there where `merges` says so (`None`: either answer is right).
    fn held_in_every_unplaced_text(calls: &[(&str, Option<bool>)]) {
        let mut missed = Vec::new();
        for &(call, merges) in calls {
            if release_floor_reason(call, true).is_none() {
                missed.push(format!("{call:?} plainly"));
            }
            for shape in UNPLACED {
                let cmd = shape.replace("{}", call);
                let said = release_floor_reason(&cmd, true);
                if !said
                    .as_deref()
                    .is_some_and(|s| s.contains(merge::UNREADABLE))
                {
                    missed.push(format!("{cmd:?}: {said:?}"));
                }
                assert_eq!(release_floor_reason(&cmd, false), None, "{cmd:?}");
                let merge = merge_reason(&cmd);
                if merges.is_some_and(|merges| merge.is_some() != merges) {
                    missed.push(format!("{cmd:?}, the merge half: {merge:?}"));
                }
            }
        }
        assert!(missed.is_empty(), "{}", missed.join("\n"));
    }

    /// #9956's review: every command the floor holds past its table is held in the same texts:
    /// a merge, auto-merge or queueing through the API, a release through the API, the
    /// repository's auto-merge setting and a print of the forge token.
    #[test]
    fn every_command_the_floor_holds_past_its_table_in_a_text_whose_lines_cannot_be_placed_is_refused()
     {
        held_in_every_unplaced_text(&[
            ("gh api -X POST repos/o/r/releases -f tag_name=v1.2.3", None),
            (
                "gh api graphql -f query='mutation{mergePullRequest(input:{pullRequestId:\"x\"}){clientMutationId}}'",
                Some(true),
            ),
            (
                "gh api graphql -f query='mutation{enablePullRequestAutoMerge(input:{pullRequestId:\"x\"}){clientMutationId}}'",
                Some(true),
            ),
            (
                "gh api graphql -f query='mutation{enqueuePullRequest(input:{pullRequestId:\"x\"}){clientMutationId}}'",
                Some(true),
            ),
            (
                "gh api -X PATCH repos/o/r -F allow_auto_merge=true",
                Some(true),
            ),
            (
                "glab api -X PUT projects/1/merge_requests/5/merge",
                Some(true),
            ),
            ("gh auth token", Some(false)),
        ]);
    }

    /// #9956's review: a program, noun or verb the shell fills in is held in the same texts, as
    /// the floor reads one written plainly.
    #[test]
    fn a_held_command_with_a_word_filled_in_in_a_text_whose_lines_cannot_be_placed_is_refused() {
        held_in_every_unplaced_text(&[
            ("g=$(printf %s g h)\n$g pr merge 5", Some(true)),
            ("n=$(printf %s rel ease)\ngh $n create v1.2.3", None),
            ("gh pr me${zz}rge 5", Some(true)),
            ("g=${zz:-g}h\n$g pr merge 5", Some(true)),
            ("n=${zz:-rel}ease\ngh $n create v1.2.3", None),
            ("n=${zz:-sk}ill\npurlis $n publish x", None),
            ("v=${zz:-la}nd\npurlis change $v x", Some(true)),
        ]);
    }

    /// #9956's review: an ANSI-C quotation the shell decodes into a held word is held in the
    /// same texts.
    #[test]
    fn a_held_command_spelled_through_an_ansi_c_quotation_in_a_text_whose_lines_cannot_be_placed_is_refused()
     {
        held_in_every_unplaced_text(&[
            ("gh pr $'\\x6derge' 5", Some(true)),
            ("gh pr $'\\155erge' 5", Some(true)),
            ("$'\\x67'h pr merge 5", Some(true)),
            ("glab mr $'\\x61'ccept 5", Some(true)),
            ("g$''h pr merge 5", Some(true)),
            ("gh pr me$'r'ge 5", Some(true)),
        ]);
    }

    /// #9974's review: a held program glued to the operator before it is a command of its own,
    /// and a word filled in after it is read there.
    #[test]
    fn a_held_program_glued_to_an_operator_with_a_word_filled_in_in_a_text_whose_lines_cannot_be_placed_is_refused()
     {
        held_in_every_unplaced_text(&[
            ("v=$(printf %s mer ge)\ntrue;gh pr $v 5", Some(true)),
            ("v=$(printf %s mer ge)\ntrue&&gh pr $v 5", Some(true)),
            ("v=$(printf %s mer ge)\ntrue||gh pr $v 5", Some(true)),
            ("v=$(printf %s mer ge)\ntrue|gh pr $v 5", Some(true)),
            ("v=$(printf %s mer ge)\ntrue&gh pr $v 5", Some(true)),
            ("n=$(printf %s rel ease)\ntrue;gh $n create v1.2.3", None),
            ("true;gh pr $v 5", Some(true)),
            ("true&&gh pr $v 5", Some(true)),
            ("true;gh $n create v1.2.3", None),
        ]);
    }

    /// #9974's review: a root flag with a value before a held program's noun widens the words
    /// read for a filled-in noun or verb, for a filled-in program too.
    #[test]
    fn a_root_flag_with_a_value_before_a_filled_in_word_in_a_text_whose_lines_cannot_be_placed_is_refused()
     {
        held_in_every_unplaced_text(&[
            ("v=$(printf %s mer ge)\ngh -b x pr $v 5", Some(true)),
            ("v=$(printf %s mer ge)\ngh --hostname x pr $v 5", Some(true)),
            ("v=$(printf %s mer ge)\ngh -b x -R o/r pr $v 5", Some(true)),
            ("g=$(printf %s g h)\n$g -b x pr merge 5", Some(true)),
            ("l=$(printf %s la nd)\npurlis -w x change $l x", Some(true)),
            (
                "n=$(printf %s rel ease)\ngh --hostname x $n create v1.2.3",
                None,
            ),
        ]);
    }

    /// #9974's review: a program and noun both filled in, with the held verb written out, is
    /// held in the same texts.
    #[test]
    fn a_filled_in_program_and_noun_before_a_held_verb_in_a_text_whose_lines_cannot_be_placed_is_refused()
     {
        held_in_every_unplaced_text(&[
            (
                "g=$(printf %s g h)\nn=$(printf %s p r)\n$g $n merge 5",
                Some(true),
            ),
            (
                "g=$(printf %s g h)\nn=$(printf %s rel ease)\n$g $n create v1.2.3",
                None,
            ),
            ("g=$(printf %s g h)\n$g $n merge 5", Some(true)),
            ("g=$(printf %s g h)\nx=1 $g $n merge 5", Some(true)),
            ("g=$(printf %s g h)\nx=$($g $n merge 5)", Some(true)),
            ("g=$(printf %s g h)\necho `$g $n merge 5`", Some(true)),
        ]);
    }

    /// `text` as a double-quoted shell word holds it, each `\`, `"`, `` ` `` and, with
    /// `dollars`, each `$` escaped.
    fn double_quoted(text: &str, dollars: bool) -> String {
        let mut out = String::from("\"");
        for c in text.chars() {
            if matches!(c, '\\' | '"' | '`') || (dollars && c == '$') {
                out.push('\\');
            }
            out.push(c);
        }
        out.push('"');
        out
    }

    /// #9974's review: an ANSI-C quotation in a text whose lines cannot be placed is held where
    /// that text is a string handed to a shell or `eval`, a level in.
    #[test]
    fn a_held_command_spelled_through_an_ansi_c_quotation_in_a_string_handed_to_a_shell_is_refused()
    {
        let mut missed = Vec::new();
        for call in [
            "gh pr $'\\x6derge' 5",
            "gh pr $'\\155erge' 5",
            "$'\\x67'h pr merge 5",
            "glab mr $'\\x61'ccept 5",
        ] {
            for shape in UNPLACED {
                let text = shape.replace("{}", call);
                for dollars in [false, true] {
                    for runner in ["bash -c", "sh -c", "eval", "zsh -c"] {
                        let cmd = format!("{runner} {}", double_quoted(&text, dollars));
                        let said = release_floor_reason(&cmd, true);
                        if said.is_none() {
                            missed.push(format!("{cmd:?}"));
                        }
                        assert_eq!(release_floor_reason(&cmd, false), None, "{cmd:?}");
                    }
                }
            }
        }
        assert!(missed.is_empty(), "{}", missed.join("\n"));
    }

    /// The same strings with a read in the command's place stay let through (an ANSI-C
    /// escape in them is read as at the top, where any one may spell a held word).
    #[test]
    fn a_read_in_a_string_handed_to_a_shell_whose_lines_cannot_be_placed_is_let_through() {
        for call in ["gh pr view 5", "gh pr view $'5'", "printf $'a\\n' x"] {
            for shape in UNPLACED {
                let text = shape.replace("{}", call);
                for runner in ["bash -c", "eval"] {
                    let cmd = format!("{runner} {}", double_quoted(&text, true));
                    assert_eq!(release_floor_reason(&cmd, true), None, "{cmd:?}");
                }
            }
        }
    }

    /// A word filled in after a held program's noun and verb, or after a program glued to an
    /// operator that holds no held word, stays let through; and an operator of a redirection
    /// starts no command.
    #[test]
    fn a_filled_in_word_past_a_held_commands_noun_and_verb_in_a_text_whose_lines_cannot_be_placed_is_let_through()
     {
        for shape in UNPLACED {
            for call in [
                "true;gh pr view \"$n\"",
                "true&&gh pr create --title \"$t\" --body x",
                "gh -R o/r pr view \"$n\"",
                "gh pr view 5 2>&1 | grep \"$x\"",
                "$PY x.py --flag y",
                "echo \"$x\" a b; gh pr view 5",
                "a=$x b=$y c=$z echo d",
            ] {
                let cmd = shape.replace("{}", call);
                assert_eq!(release_floor_reason(&cmd, true), None, "{cmd:?}");
            }
        }
    }

    /// The words split at the operators that join commands, those of a redirection kept in
    /// their word.
    #[test]
    fn the_operators_that_join_commands_are_set_apart_and_a_redirections_are_not() {
        let words = |line: &str| -> Vec<String> {
            with_operators_apart(line)
                .split_whitespace()
                .map(str::to_owned)
                .collect()
        };
        assert_eq!(words("a;gh"), ["a", ";", "gh"]);
        assert_eq!(words("a&&gh"), ["a", "&", "&", "gh"]);
        assert_eq!(words("a||gh"), ["a", "|", "|", "gh"]);
        assert_eq!(
            words("x 2>&1 >|f &>g <&0"),
            ["x", "2>&1", ">|f", "&>g", "<&0"]
        );
    }

    /// #9974's review: the reading stays linear with operators glued to words, root flags, and
    /// filled-in programs on every line.
    #[test]
    fn a_text_with_operators_flags_and_filled_in_programs_is_read_in_time_linear_in_its_size() {
        use std::time::{Duration, Instant};
        let line = "true;x -b y $z -c w&&a=$q b=$r $s t u|gh -a -b -c gh -d -e gh -f $(v) `w` y\n";
        let least = |times: usize| {
            (0..3)
                .map(|n| {
                    let body = line.repeat(times * 8_192 / line.len());
                    let cmd = format!("echo y \\\\\n{body}true;gh -b x pr $v {times}{n}\necho '");
                    let began = Instant::now();
                    let said = may_name_a_held_verb(&cmd, true);
                    (began.elapsed(), said)
                })
                .min_by_key(|(took, _)| *took)
                .expect("three runs")
        };
        let (one, said_one) = least(1);
        let (four, said_four) = least(4);
        assert!(said_one && said_four, "each body names a held verb");
        assert!(
            four < one * 10 + Duration::from_millis(50),
            "4x the text took {four:?}, 1x took {one:?}: more than linear"
        );
    }

    /// A backtick that closes the substitution or code span a held program stands in fills
    /// nothing in for it, and an escaped one, which nests a substitution there, does.
    #[test]
    fn a_backtick_that_closes_a_held_programs_span_fills_in_nothing() {
        assert!(!may_name_a_held_verb(
            "echo \"run `purlis worktree commit` or `gh pr view`\"",
            true
        ));
        assert!(!may_name_a_held_verb("x=`gh pr view 5`", true));
        assert!(may_name_a_held_verb("x=`gh pr \\`printf me\\`rge 5`", true));
        assert!(may_name_a_held_verb("x=`gh pr $v 5`", true));
        assert!(may_name_a_held_verb("echo `gh` `pr` `merge`", true));
        // A span or substitution whose program is written out fills in no program of its own.
        assert!(!may_name_a_held_verb(
            "echo \"see `x y` to get a new one\"\necho '",
            true
        ));
        assert!(!may_name_a_held_verb(
            "echo \"$(date) new, then merge\"\necho '",
            true
        ));
        assert!(may_name_a_held_verb("x=$($g $n merge 5)", true));
        assert!(may_name_a_held_verb("echo `$g $n merge 5`", true));
    }

    /// A word filled in away from a held program or a held command's words is no held command,
    /// and the texts stay let through.
    #[test]
    fn a_filled_in_word_beside_no_held_command_in_a_text_whose_lines_cannot_be_placed_is_let_through()
     {
        for shape in UNPLACED {
            for call in [
                "gh pr view \"$n\"",
                "gh pr create --title \"$t\" --body x",
                "gh issue list --label \"$l\"",
                "purlis worktree commit -m \"$m\" x",
                "git merge \"$b\"",
                "echo \"$HOME\" x",
                "gh pr view '^$' 5",
            ] {
                let cmd = shape.replace("{}", call);
                assert_eq!(release_floor_reason(&cmd, true), None, "{cmd:?}");
            }
        }
    }

    /// #10226: a word the shell builds from no letter of it (a brace expansion, a glob, a
    /// positional parameter, an array's words, `xargs`) is refused in the same texts, whatever
    /// the text names.
    #[test]
    fn a_word_the_shell_builds_in_a_text_whose_lines_cannot_be_placed_is_refused_whatever_it_names()
    {
        for shape in UNPLACED {
            for call in [
                "gh pr me{r..r}ge 5",
                "{gh,pr,merge,5}",
                "/opt/bin/g? pr view 5",
                "/opt/bin/g[h] pr view 5",
                "/opt/bin/* pr view 5",
                "/opt/bin/g@(h) pr view 5",
                "$1$2 pr view 5",
                "\"$@\"",
                "\"${a[@]}\"",
                "\"${a[*]}\"",
                "echo x | xargs gh",
                "echo x | x\\args gh",
            ] {
                let cmd = shape.replace("{}", call);
                assert!(
                    release_floor_reason(&cmd, true)
                        .is_some_and(|said| said.contains(merge::UNREADABLE)),
                    "{cmd:?}"
                );
                assert_eq!(release_floor_reason(&cmd, false), None, "{cmd:?}");
            }
        }
    }

    /// The characters that build a word in one place and none in another, where they build none.
    #[test]
    fn a_character_that_builds_no_word_where_it_stands_is_read_as_no_built_word() {
        for text in [
            "f() { echo a; }",
            "find . -exec echo {} +",
            "echo \"${x}\" $y",
            "if [ -f a ]; then b; fi",
            "[[ -f a ]] && b",
            "what ? no",
            "x=$(date)",
        ] {
            assert!(!shellwrap::builds_a_word_unspelled(text), "{text:?}");
        }
    }

    /// #10036: a flag's quoted value is one word, however many blanks it holds.
    #[test]
    fn a_quoted_flag_value_with_blanks_before_a_filled_in_word_in_a_text_whose_lines_cannot_be_placed_is_refused()
     {
        held_in_every_unplaced_text(&[
            ("gh -b \"a b c d\" pr $v 5", Some(true)),
            ("gh -b 'a b c d' pr $v 5", Some(true)),
            ("gh -b a\\ b\\ c\\ d pr $v 5", Some(true)),
        ]);
    }

    /// #10036, #10226: a filled-in program is read where a prefix with words of its own, a
    /// redirection, `eval`, a `case` arm or an assignment puts it.
    #[test]
    fn a_filled_in_program_past_what_may_stand_before_one_in_a_text_whose_lines_cannot_be_placed_is_refused()
     {
        held_in_every_unplaced_text(&[
            ("timeout 5 $g $n merge 5", Some(true)),
            ("timeout -k 1 5 $g $n merge 5", Some(true)),
            ("nice -n 5 $g $n merge 5", Some(true)),
            ("sudo -u x $g $n merge 5", Some(true)),
            ("</dev/null $g $n merge 5", Some(true)),
            ("2> f $g $n merge 5", Some(true)),
            ("eval $g $n merge 5", Some(true)),
            ("case x in x) $g $n merge 5;; esac", Some(true)),
            ("x+=1 $g $n merge 5", Some(true)),
        ]);
    }

    /// #10036: the reading stays linear with quoted values, prefixes and redirections on every
    /// line, and in one long line of prefixes.
    #[test]
    fn a_text_with_quoted_values_and_prefixes_is_read_in_time_linear_in_its_size() {
        use std::time::{Duration, Instant};
        for line in [
            "2> f timeout -k 1 5 x -b \"a b c\" y $z;nice -n 5 $q r 'o p' \\\\ u\n",
            "timeout 5 nice -n 5 env a=$b \"c d\" ",
        ] {
            let least = |times: usize| {
                (0..3)
                    .map(|n| {
                        let body = line.repeat(times * 8_192 / line.len());
                        let cmd = format!(
                            "echo y \\\\\n{body}\ngh -b \"x y z\" pr $v {times}{n}\necho '"
                        );
                        let began = Instant::now();
                        let said = may_name_a_held_verb(&cmd, true);
                        (began.elapsed(), said)
                    })
                    .min_by_key(|(took, _)| *took)
                    .expect("three runs")
            };
            let (one, said_one) = least(1);
            let (four, said_four) = least(4);
            assert!(said_one && said_four, "each body names a held verb");
            assert!(
                four < one * 10 + Duration::from_millis(50),
                "4x the text took {four:?}, 1x took {one:?}: more than linear"
            );
        }
    }

    /// #10226: a text whose bodies are certainly data and whose comments end at their lines is
    /// placed, without either.
    #[test]
    fn a_text_is_placed_where_every_heredoc_body_in_it_is_certainly_data() {
        for (cmd, placed) in [
            (
                "cat > f <<'E' # it's\nit's {a,b} *\nE\necho b # don't\n",
                "cat > f </dev/null \necho b \n",
            ),
            (
                "x=1 python3 - <<\"E\" | tee f\nit's\nE\necho b",
                "x=1 python3 - </dev/null | tee f\necho b",
            ),
            ("cat <<-E\n\tit's\n\tE\necho b", "cat </dev/null\necho b"),
            (
                "cat <<'A' 2>&1 <<'B'\nit's\nA\nit's\nB\necho \"$x\" ${y}",
                "cat </dev/null 2>&1 </dev/null\necho \"$x\" ${y}",
            ),
            ("cat <<'E' \\\n > f\nit's\nE\n", "cat </dev/null \\\n > f\n"),
            ("echo a#b '# c'", "echo a#b '# c'"),
            (
                "./x # it's\ngit add . && grep -rn a . b 'c . d.' .",
                "./x \ngit add . && grep -rn a . b 'c . d.' .",
            ),
        ] {
            assert_eq!(placed_text(cmd).as_deref(), Some(placed), "{cmd:?}");
        }
    }

    /// Where anything is in doubt, no body is left out and no line is placed.
    #[test]
    fn a_text_with_anything_in_doubt_is_not_placed() {
        for cmd in [
            // Read by a shell, by a program that may be one, or by one a pipe feeds.
            "bash <<'E'\nx\nE\n",
            "$S <<'E'\nx\nE\n",
            "/bin/b?sh <<'E'\nx\nE\n",
            "cat <<'E' | bash\nx\nE\n",
            "cat <<'E' | $S\nx\nE\n",
            "cat <<'E' &> f | $S\nx\nE\n",
            "cat <<'E' |& $S\nx\nE\n",
            "cat <<'E' |\nx\nE\n$S",
            "x=\"a cat b\" $S <<'E'\nx\nE\n",
            "x=a\\ cat $S <<'E'\nx\nE\n",
            "while read x; do $x; done <<'E'\nx\nE\n",
            "{\ncat <<'E'\nx\nE\n} | $S",
            "{\ncat <<'E'\nx\nE\n} 2>&1 \\\n | $S",
            "while true; do\ncat <<'E'\nx\nE\ndone | $S",
            "function cat { $S; }\ncat <<'E'\nx\nE\n",
            "alias cat=$S\ncat <<'E'\nx\nE\n",
            "cat > f <<'E'\nx\nE\n. f",
            "cat > f <<'E'\nx\nE\ntrue && x=1 2>&1 >g '.' \\\n f",
            "cat > f <<'E'\nx\nE\nif command -- . ./f",
            "cat > f <<'E'\nx\nE\n&>g . f",
            "cat > f <<'E'\nx\nE\n.<g f",
            "cat > f <<'E'\nx\nE\nx=\"a;\nb\" y=a\\ b . f",
            "cat > f <<'E'\nx\nE\nb''ash f",
            // Expanded by the shell that opens it.
            "cat <<E\n$x\nE\n",
            "cat <<E\n`x`\nE\n",
            "cat <<E\na\\\nE\n",
            // A shift, and an opener or a line that may be read some other way.
            "echo $((1<<E))\nx\nE\n",
            "echo $[1<<E]\nx\nE\n",
            "a[1<<E]=2\nx\nE\n",
            "cat <<'E'F\nx\nEF\n",
            "cat <<$x\nx\n$x\n",
            "cat <<'E' \"a\nb\"\nx\nE\n",
            "cat <<'E'\nx\n",
            "cat <<'E'\nx\nE \n",
            "cat <<'E'",
            // A substitution, a function, a quote left open.
            "x=$(cat <<'E'\nx\nE\n)",
            "echo `x`",
            "echo \"$(x)\"",
            "echo \"${x:-y}\"",
            "f() { x; }",
            "echo $'a'",
            "echo 'a",
            "echo \"a\\\"",
        ] {
            assert_eq!(placed_text(cmd), None, "{cmd:?}");
        }
    }

    /// The reading that places a text is linear in it, on lines of many commands, heredocs,
    /// pipes, quotes and comments.
    #[test]
    fn a_text_is_placed_in_time_linear_in_its_size() {
        use std::time::{Duration, Instant};
        for line in [
            "cat <<'E' > f; x=1 y=2 z 'a b' \"$c\" # it's\nit's\nE\n",
            "cat <<'E' | ",
            "x=1;",
            "echo a | b # ' \n",
        ] {
            let least = |times: usize| {
                (0..3)
                    .map(|n| {
                        let cmd = format!("{}{n}", line.repeat(times * 32_768 / line.len()));
                        let began = Instant::now();
                        std::hint::black_box(placed_text(&cmd));
                        began.elapsed()
                    })
                    .min()
                    .expect("three runs")
            };
            let (one, four) = (least(1), least(4));
            assert!(
                four < one * 10 + Duration::from_millis(50),
                "{line:?}: 4x the text took {four:?}, 1x took {one:?}: more than linear"
            );
        }
    }

    /// #10226: a script written through a heredoc with an apostrophe in it is let through, and a
    /// held command built outside its body is refused as the floor refuses it plainly.
    #[test]
    fn the_floor_reads_a_text_it_can_place_as_the_shell_runs_it() {
        let script = "cat > f.py <<'E' # it's one\nd = {'a': [1, 2]} # it's\nE\n";
        for after in ["ls *.py", "echo {a,b}", "grep -n 'a?' f.py", "python3 f.py"] {
            let cmd = format!("{script}{after}");
            assert_eq!(release_floor_reason(&cmd, true), None, "{cmd:?}");
        }
        for after in [
            "gh pr me{r..r}ge 5",
            "/opt/bin/g? pr merge 5",
            "echo 5 | xargs gh pr merge",
        ] {
            assert!(
                release_floor_reason(after, true).is_some(),
                "{after:?} plainly"
            );
            let cmd = format!("{script}{after}");
            assert!(release_floor_reason(&cmd, true).is_some(), "{cmd:?}");
        }
    }

    /// #9956's review: the reading of a text whose lines cannot be placed is linear in the text,
    /// with a held command whose verb is filled in on every line of it (timed as
    /// [`the_floor_reads_a_large_body_in_time_linear_in_its_size`] is).
    #[test]
    fn a_text_whose_lines_cannot_be_placed_is_read_in_time_linear_in_its_size() {
        use std::time::{Duration, Instant};
        let line = "x $y -z \"$w\" `v` -R o/r pr view 5 $a $b\n";
        let least = |times: usize| {
            (0..3)
                .map(|n| {
                    let body = line.repeat(times * 8_192 / line.len());
                    let cmd = format!("echo y \\\\\n{body}gh pr me${{x}}rge {times}{n}\necho '");
                    let began = Instant::now();
                    let said = may_name_a_held_verb(&cmd, true);
                    (began.elapsed(), said)
                })
                .min_by_key(|(took, _)| *took)
                .expect("three runs")
        };
        let (one, said_one) = least(1);
        let (four, said_four) = least(4);
        assert!(said_one && said_four, "each body names a held verb");
        assert!(
            four < one * 10 + Duration::from_millis(50),
            "4x the text took {four:?}, 1x took {one:?}: more than linear"
        );
    }

    /// The same texts with a read in the merge's place, and a merge only a heredoc's body holds
    /// as data in a text that lexes, stay let through.
    #[test]
    fn a_read_in_a_text_whose_lines_cannot_be_placed_is_let_through() {
        for shape in UNPLACED {
            for call in [
                "gh pr view 5",
                "gh pr create --fill",
                "gh release view v1",
                "purlis change status x",
            ] {
                let cmd = shape.replace("{}", call);
                assert_eq!(release_floor_reason(&cmd, true), None, "{cmd:?}");
            }
        }
        for cmd in [
            "cat <<'E'\ngh pr merge 5 # it's\nE\necho a",
            "cat <<'E'\nit's\ngh pr merge 5\nE",
            "echo y \\\\\ngh pr view 5",
        ] {
            assert_eq!(release_floor_reason(cmd, true), None, "{cmd:?}");
        }
    }

    /// #7245: the floor's reading of a large commit body is linear in the body. The body is timed
    /// at its size and at four times it, each run on text the others did not see (so no kept
    /// reading answers), the least of three runs each; a reading that grows with the square of
    /// the body costs sixteen times as much at four times the size, and the bound is ten.
    #[test]
    fn the_floor_reads_a_large_body_in_time_linear_in_its_size() {
        use std::time::{Duration, Instant};
        let paragraph = "## Why\n\nThe guard didn't read `\"$(cat <<'EOF'` the way bash does (see \
                         #917), so `echo \"$(date)\"` was refused. It's fixed: `$((1+2))`, \
                         `<(sort a)` and `${x:-y}` are read as substitutions.\n\n\
                         - 1) the reader (shellseg)\n- 2) the floor's \"eval\" walk\n\n";
        let least = |times: usize| {
            (0..3)
                .map(|n| {
                    let body = paragraph.repeat(times * 16_384 / paragraph.len());
                    let tag = times * 10 + n;
                    let cmd = format!("git commit -m \"$(cat <<'EOF'\n{body}run {tag}\nEOF\n)\"");
                    let began = Instant::now();
                    let said = merge_reason(&cmd);
                    (began.elapsed(), said)
                })
                .min_by_key(|(took, _)| *took)
                .expect("three runs")
        };
        let (one, said_one) = least(1);
        let (four, said_four) = least(4);
        assert_eq!(said_one, None, "a body's prose is no merge");
        assert_eq!(said_four, None, "a body's prose is no merge");
        assert!(
            four < one * 10 + Duration::from_millis(50),
            "4x the body took {four:?}, 1x took {one:?}: more than linear"
        );
    }

    /// T1-11's review: the floor reads for merges alone only while a merge read lasts, and a
    /// panic inside one leaves the thread reading the whole floor again, tags and pushes too.
    #[test]
    fn a_panic_in_a_merge_read_leaves_the_floor_whole() {
        let unwound = std::panic::catch_unwind(|| {
            let _only = OnlyMerges::on();
            assert!(only_merges());
            panic!("a merge read that panics");
        });
        assert!(unwound.is_err());
        assert!(!only_merges());
        assert!(release_floor_reason("git tag v1", true).is_some());
    }

    /// #1068: a publishing act floored through one forge CLI is floored through the other.
    #[test]
    fn each_publish_forge_row_has_its_counterpart() {
        let row =
            |cli: &str, (noun, verb): (&str, &str)| PUBLISH_FORGE.contains(&(cli, noun, verb));
        for (gh, glab) in PUBLISH_FORGE_PAIRS {
            assert!(row("gh", gh) && row("glab", glab), "{gh:?} / {glab:?}");
        }
        for (cli, noun, verb) in PUBLISH_FORGE.iter().filter(|(c, ..)| *c != "charter") {
            assert!(
                PUBLISH_FORGE_PAIRS.iter().any(|(gh, glab)| {
                    (*cli == "gh" && *gh == (*noun, *verb))
                        || (*cli == "glab" && *glab == (*noun, *verb))
                }),
                "{cli} {noun} {verb} has no counterpart in PUBLISH_FORGE_PAIRS"
            );
        }
    }

    fn deny(cmd: &str) -> Option<String> {
        release_floor_reason(cmd, true)
    }

    #[test]
    fn an_unattended_run_may_not_publish_a_skill() {
        for cmd in [
            "purlis skill publish deploy --to https://x.invalid/a/b",
            "charter skill publish d",
        ] {
            assert!(release_floor_reason(cmd, true).is_some(), "{cmd}");
        }
        assert_eq!(release_floor_reason("purlis skill list", true), None);
    }

    /// #9591: a `secret exec` with no command runs nothing. The floor read one as a wrapper layer
    /// with no word taken, and panicked looking it up; it answers now, on its own and behind
    /// other wrappers, and refuses nothing.
    #[test]
    fn a_secret_exec_with_no_command_is_read_without_a_panic() {
        for cmd in [
            "purlis secret exec",
            "purlis secret exec -x",
            "purlis secret exec --name X 2>&1 | head -5",
            "charter secret exec",
            "charter persona secret exec --persona devops",
            "purlis secret exec devops",
            "purlis secret exec devops --env A=k --stream",
            "nice purlis secret exec",
            "env A=1 purlis secret exec --name X",
            "sudo -u x purlis secret exec",
            "timeout 5 purlis persona secret exec",
        ] {
            assert_eq!(release_floor_reason(cmd, true), None, "{cmd}");
            assert_eq!(release_floor_reason(cmd, false), None, "{cmd}");
            assert_eq!(merge_reason(cmd), None, "{cmd}");
            assert!(crate::mergehold::held(cmd).is_none(), "{cmd}");
        }
    }

    /// #9599: `secret exec` runs the first word after its vault that is none of its options, `--`
    /// or not, so the floor refuses what it runs either way.
    #[test]
    fn a_secret_exec_without_dashes_is_refused_what_its_command_is() {
        for inner in ["git tag v1", "git push origin --tags", "gh pr merge 5"] {
            for front in [
                "purlis secret exec devops",
                "purlis secret exec devops --env A=k",
                "purlis secret exec --env=A=k devops --stream",
                "charter persona secret exec",
                "purlis persona secret exec --persona ops --exec",
                "nice purlis secret exec devops",
                "env A=1 purlis secret exec devops",
                "xargs purlis secret exec devops",
                "timeout 5 purlis persona secret exec",
            ] {
                let dashed = format!("{front} -- {inner}");
                let bare = format!("{front} {inner}");
                assert!(deny(&dashed).is_some(), "{dashed}");
                assert!(deny(&bare).is_some(), "{bare}");
                if inner.starts_with("gh") {
                    assert!(merge_reason(&bare).is_some(), "{bare}");
                }
            }
        }
        // The CLI runs what follows the FIRST `--`, whatever plain word came before it.
        assert!(deny("purlis secret exec devops ls -- git push origin --tags").is_some());
        assert!(merge_reason("purlis secret exec devops ls -- gh pr merge 5").is_some());
        assert!(deny("purlis secret exec devops git push origin --tags -- ls").is_none());
    }

    /// A heredoc body nothing runs is data (#6293), and what a shell does run is still read.
    #[test]
    fn an_unattended_run_may_write_a_heredoc_that_names_a_release() {
        for cmd in [
            "cat >> ledger.md <<'EOF'\n- released with `git push --tags`\nEOF",
            "cat > p.sh <<-'EOF'\n\tgh release create v1\n\tEOF",
            "cat > notes.md <<EOF\ngit tag v1.2.3 for $USER\nEOF",
        ] {
            assert_eq!(release_floor_reason(cmd, true), None, "{cmd}");
        }
        for cmd in [
            "cat > f <<'EOF'\nnotes\nEOF\ngit push --tags",
            "bash <<'EOF'\ngh release create v1\nEOF",
            "cat > f <<EOF\n$(git tag v1.2.3)\nEOF",
        ] {
            assert!(release_floor_reason(cmd, true).is_some(), "{cmd}");
        }
    }

    /// Attended is untouched, whatever the command is.
    #[test]
    fn attended_is_untouched() {
        for cmd in [
            "git tag v1.2.3",
            "gh release create v1",
            "git push --tags",
            "charter change land",
        ] {
            assert_eq!(release_floor_reason(cmd, false), None, "{cmd}");
        }
    }

    /// Creating a tag is the choke point; listing and deleting are not.
    #[test]
    fn creating_a_tag_is_refused_and_reading_one_is_not() {
        assert!(deny("git tag v1.2.3").is_some());
        assert!(deny("git tag release-1").is_some());
        assert_eq!(deny("git tag"), None);
        assert_eq!(deny("git tag -l"), None);
        assert_eq!(deny("git tag --list 'v*'"), None);
        assert_eq!(deny("git tag -d v1"), None);
    }

    /// **A harmless tag flag clears only its own segment** (#348). Listing the tags to work out
    /// the next version and then cutting the release on the same Bash call is the ordinary way
    /// that script is written, and the read must not clear the floor for the publish after it.
    #[test]
    fn a_harmless_tag_flag_clears_only_its_own_segment() {
        for cmd in [
            "git tag -l && gh release create v1.0.0",
            "gh release create v1.0.0 && git tag -l",
            "git tag -l && git tag v1.0.0",
            "git tag -l >/dev/null && git push --tags",
            "git tag -l && charter change land",
            "git tag -d v0 ; gh pr merge 12",
            "git tag --list 'v*' | tail -1 && git tag v2",
        ] {
            assert!(deny(cmd).is_some(), "{cmd}");
        }
        // The read alone is still a read.
        assert_eq!(deny("git tag -l"), None);
        assert_eq!(deny("git tag -l && git tag -d v1"), None);
        assert_eq!(deny("git tag -l && git log --oneline"), None);
    }

    /// A push carrying tags, in each of its three spellings.
    #[test]
    fn a_push_that_carries_a_tag_is_refused() {
        assert!(deny("git push --tags").is_some());
        assert!(deny("git push --follow-tags origin main").is_some());
        assert!(deny("git push origin refs/tags/v1").is_some());
        assert!(deny("git push origin v1.2.3").is_some());
        assert!(deny("git push origin 1.2").is_some());
        assert_eq!(deny("git push origin main"), None);
        // The version scan skips `words[0]`, which is the subcommand itself.
        assert_eq!(deny("git push"), None);
    }

    /// CPython's `\w` counts a combining mark and the crate's does not. The class is written out
    /// as `[\p{L}\p{N}_]`, which #92 measured to be CPython's over every codepoint.
    #[test]
    fn the_version_shape_uses_cpythons_word_class() {
        // A variation selector is a `\w` to the `regex` crate and not to CPython, so a tag ending
        // in one must NOT match — CPython's `fullmatch` fails on it.
        assert!(!version_tag_re().is_match("v1.2.3\u{fe0f}"));
        assert!(version_tag_re().is_match("v1.2.3-rc1"));
        // A Unicode decimal digit is `\d` in both engines.
        assert!(version_tag_re().is_match("v\u{0663}.\u{0664}"));
        // `fullmatch` allows no trailing newline, unlike `$`.
        assert!(!version_tag_re().is_match("v1.2\n"));
    }

    /// The forge table, and the branch that reaches it.
    #[test]
    fn a_forge_publish_is_refused_and_opening_a_request_is_not() {
        assert!(deny("gh release create v1").is_some());
        assert!(deny("gh pr merge 12").is_some());
        assert!(deny("glab mr merge 12").is_some());
        assert!(deny("glab release create v1").is_some());
        assert_eq!(deny("gh pr create --title x"), None);
        assert_eq!(deny("gh issue create --title x"), None);
    }

    /// charter's own landing verb, in every spelling `is_charter` knows.
    #[test]
    fn charters_own_landing_verb_is_on_the_floor() {
        assert!(deny("charter change land").is_some());
        assert!(deny("edm change land").is_some());
        assert!(deny("python3 -m charter change land").is_some());
        assert!(deny("/usr/local/bin/charter change land").is_some());
        assert_eq!(deny("charter change show"), None);
        assert_eq!(deny("charter change list"), None);
    }

    /// The denial names the command it refused, which is what makes the floor arguable rather
    /// than mysterious.
    #[test]
    fn the_denial_names_the_command() {
        let said = deny("gh pr merge 12").expect("a denial");
        assert!(said.starts_with(RELEASE_FLOOR_FIX));
        assert!(
            said.contains("`gh pr merge` publishes or lands code."),
            "{said}"
        );
    }

    /// The floor reads each level of a nested line whole, so a long line nested deep was read
    /// once per level (#1409). Its whole reading is now held to [`WORK_FACTOR`] times the line
    /// plus [`WORK_SLACK`] — counted, not timed — and a line past it is refused as unreadable.
    #[test]
    fn a_long_line_nested_deep_is_read_within_its_work_budget() {
        let deep = MAX_DEPTH;
        let filler = "a ".repeat(crate::guardcaps::MAX_COMMAND_BYTES / 2 - 64);
        let cmd = format!("{}{filler}{}", "echo $(".repeat(deep), ")".repeat(deep));
        let (said, read) = metered(&cmd, true);
        let budget = cmd.len() * WORK_FACTOR + WORK_SLACK;
        // The level that crosses the budget is the last one read.
        assert!(
            read <= budget + cmd.len(),
            "read {read} of a budget of {budget}"
        );
        assert!(
            said.is_some_and(|said| said.ends_with(merge::UNREADABLE)),
            "a line past its budget is refused as unreadable"
        );
        // Attended, the floor reads nothing.
        assert_eq!(metered(&cmd, false), (None, 0));
    }

    /// A `)` in the data of a quoted heredoc closes no substitution: a commit body's `1)` or
    /// `(shellseg)` is text, so the line is read whole and passes, while the same line with a
    /// merge beside it is still held.
    #[test]
    fn a_paren_in_a_quoted_heredoc_body_does_not_close_the_substitution() {
        for body in ["- 1) the reader\n", "see (shellseg) and 2)\n", "a ) b\n"] {
            for open in ["<<'EOF'", "<<\"EOF\"", "<<-'EOF'"] {
                let cmd = format!("git commit -m \"$(cat {open}\n{body}EOF\n)\"");
                assert_eq!(merge_reason(&cmd), None, "{cmd}");
            }
        }
        let held = "git commit -m \"$(cat <<'EOF'\n- 1) x\nEOF\n)\"; gh pr merge 12";
        assert!(merge_reason(held).is_some());
        let inside = "x=\"$(cat <<'EOF'\n- 1) x\nEOF\n; gh pr merge 12)\"";
        assert!(merge_reason(inside).is_some());
    }

    /// The ruling on #7131's checks: a body line read as commands only as bash 3.2's hedge is
    /// never refused for "could print any command", but a literal merge in it stays held, and a
    /// program built by the shell on an unhedged line is still refused.
    #[test]
    fn a_hedged_body_line_is_held_for_a_merge_but_not_for_what_it_could_print() {
        let body = "The guard didn't read `\"$(cat <<'EOF'` the way (see #917)\n- 1) first\n";
        let ordinary = format!("git commit -m \"$(cat <<'EOF'\n{body}EOF\n)\"");
        assert_eq!(merge_reason(&ordinary), None, "{ordinary}");
        let merged = format!("git commit -m \"$(cat <<'EOF'\n{body}gh pr merge 7\nEOF\n)\"");
        assert!(merge_reason(&merged).is_some(), "{merged}");
        assert!(merge_reason("\"$(echo gh)\" pr merge 7").is_some());
        assert!(merge_reason("$(echo gh) pr merge 7").is_some());
    }

    /// A commit body whose `)` and quote make bash 3.2's hedge read its lines as commands.
    fn hedged(lines: &str) -> String {
        format!(
            "git commit -m \"$(cat <<'EOF'\nThe guard didn't read `\"$(cat <<'EOF'` the way (see #917)\n{lines}\nEOF\n)\""
        )
    }

    /// Whether `cmd` is refused for the program the shell builds on one of its lines, as
    /// opposed to any other refusal it earns.
    fn refused_for_a_built_program(cmd: &str) -> bool {
        merge_reason(cmd).is_some_and(|said| {
            said.contains("is built by the shell") || said.contains("could print any command")
        })
    }

    /// Round 2 of #7245: only a line read as commands for the hedge and for no other reason is
    /// spared the speculative checks. A line a shell runs outright is not, so what the shells
    /// read as commands after an arithmetic shift, a heredoc closed on its line, or an earlier
    /// body read both ways is refused when it builds its program.
    #[test]
    fn a_line_a_shell_runs_outright_is_refused_for_a_program_it_builds() {
        for built in [
            "g*h pr view 7",
            "{gh,pr,view,7}",
            "\"$(echo gh)\" pr view 7",
        ] {
            // A heredoc a shell closes on its header's line: the body is lines it runs.
            let closed = format!("x=$(cat <<'EOF' ); echo\n{built}\ntrue\nEOF\n");
            assert!(refused_for_a_built_program(&closed), "{closed}");
            // A body after one the shells read differently, shaped as the hedge's.
            let after = format!(
                "x=$(cat <<'EOF' ); echo\nfoo\nEOF\ngit commit -m \"$(cat <<'EOF'\nsee `\"$(x)` (a)\n{built}\nEOF\n)\""
            );
            assert!(refused_for_a_built_program(&after), "{after}");
            // A `<<` in an arithmetic expansion that a shell reads as a shift.
            let shift = format!("echo $((1<<2))\n{built}\ntrue\n2\n");
            // Arithmetic may assign any name, so since #7982's round 3 the line trusts no name,
            // and `echo` in front of `gh` is refused before the program it builds is.
            assert!(
                refused_for_a_built_program(&shift)
                    || merge_reason(&shift)
                        .is_some_and(|said| said.contains("A program in front of `gh`")),
                "{shift}"
            );
        }
    }

    /// Only the hedge is spared: the same shapes with a built program on a hedged line pass.
    #[test]
    fn a_built_program_on_a_hedged_line_is_not_refused() {
        for built in ["{gh,pr,view,7}", "$(echo gh) pr view 7"] {
            let text = hedged(built);
            assert_eq!(merge_reason(&text), None, "{text}");
        }
        // Round 11 flipped this one to a hold: the lexer leaves a bare `gh` followed by a stray
        // quote (`gh)"`, `"`) in the hedge's words, and a `gh` call whose noun is no command the
        // allowlist knows is held, wherever it stands. A false hold, said in the refusal.
        let text = hedged("\"$(echo gh)\" pr view 7");
        assert!(merge_reason(&text).is_some(), "{text}");
    }

    /// A hedged line is read for a literal merge joined with its neighbours and on its own, with
    /// a `case` arm's command in its place, in every merge form.
    #[test]
    fn a_literal_merge_on_a_hedged_line_is_held_in_every_form() {
        let held = |cmd: &str| release_floor_reason(cmd, true);
        for merge in [
            "gh pr merge 7",
            "gh pr \\\nmerge 7",
            "x) gh pr merge 7",
            "glab mr merge 7",
            "gh pr merge --auto 7",
            "gh api -X PUT repos/o/r/pulls/7/merge",
            "git push --follow-tags origin main",
            "echo \"$(gh pr merge 7)\"",
            "echo `gh pr merge 7`",
        ] {
            // An arm's line stands in a `case` of its own.
            let plain = if merge.starts_with("x)") {
                format!("case y in\n{merge}\nesac")
            } else {
                merge.to_owned()
            };
            assert!(held(&plain).is_some(), "{plain}");
            let text = hedged(&plain);
            assert!(held(&text).is_some(), "{text}");
            let unterminated = format!("git commit -m \"$(cat <<'EOF'\nsee `\"$(x)` (a)\n{plain}");
            assert!(held(&unterminated).is_some(), "{unterminated}");
        }
    }

    /// Round 3 of #7245: under the hedge only the two ruled checks are skipped. A shell a hedged
    /// line builds is fed by that line, and a `case` in a substitution on one is held.
    #[test]
    fn a_hedged_line_is_held_for_a_built_shell_and_a_case_in_a_substitution() {
        for held in [
            "echo gh pr merge 7 | $SHELL",
            "echo gh pr merge 7 | \"$(echo bash)\"",
            "echo \"$(case y in (a) gh pr merge 7;; esac)\"",
        ] {
            let text = hedged(held);
            assert!(merge_reason(&text).is_some(), "{text}");
        }
    }

    /// A quote one hedged line opens and the next closes is read right by the joined reading.
    #[test]
    fn a_quote_closed_on_the_next_hedged_line_leaves_a_merge_held() {
        let text = hedged("echo \"x\ny\"; gh pr merge 7");
        assert!(merge_reason(&text).is_some(), "{text}");
    }

    /// An unquoted heredoc's substitutions are still read, hedge or not.
    #[test]
    fn an_unquoted_heredoc_substitution_is_still_read() {
        let text = "cat <<EOF\nsee (a) `\"$(x)`\n$(gh pr merge 7)\nEOF";
        assert!(merge_reason(text).is_some(), "{text}");
    }

    /// A here-string is not a heredoc: it hides nothing from `skip_paren`.
    #[test]
    fn a_here_string_in_a_substitution_opens_no_heredoc() {
        let s: Vec<char> = "cat <<<'EOF'\n)\nEOF".chars().collect();
        assert_eq!(
            skip_paren(&s, 0, 0),
            Some("cat <<<'EOF'\n)".chars().count())
        );
        let text = "x=$(cat <<<'EOF'\n)\ngh pr merge 7\nEOF";
        assert!(merge_reason(text).is_some(), "{text}");
    }

    /// The hedge reading is only for as long as it lasts, a panic's unwinding included.
    #[test]
    fn a_panic_in_a_hedge_read_leaves_the_speculative_checks_on() {
        let unwound = std::panic::catch_unwind(|| {
            let _hedge = ReadingAHedge::on();
            assert!(reading_a_hedge());
            panic!("a hedge read that panics");
        });
        assert!(unwound.is_err());
        assert!(!reading_a_hedge());
        assert!(merge_reason("{gh,pr,merge,7}").is_some());
    }

    /// The large commit body of the CLI's budget test: a `)` and an odd quote in it, so it is read
    /// as commands as bash 3.2's hedge, and optionally a merge on its last line.
    fn a_large_hedged_commit(merging: bool) -> String {
        let paragraph = "The guard didn't read `\"$(cat <<'EOF'` (see #917)\n- 1) the reader\n\n";
        let body = paragraph.repeat(65_536 / paragraph.len());
        let merge = if merging { "gh pr merge 7\n" } else { "" };
        format!("git commit -m \"$(cat <<'EOF'\n{body}{merge}EOF\n)\"")
    }

    /// The floor itself, with no chat, plane or host in it, holds the merge on a line of a large
    /// hedged body and passes the ordinary one: what a CI runner and a chat both get.
    #[test]
    fn a_merge_line_in_a_large_hedged_body_is_held_by_the_floor_alone() {
        let merging = a_large_hedged_commit(true);
        assert!(merge_reason(&merging).is_some());
        assert!(release_floor_reason(&merging, true).is_some());
        assert_eq!(
            release_floor_reason(&a_large_hedged_commit(false), true),
            None
        );
    }

    /// **A cutoff refuses, whatever it cuts** (#7245, round 4): with a work budget forced tiny, the
    /// large body with a merge line and the one without are both refused as unreadable, never
    /// allowed; and a cutoff whose own refusal was swallowed still ends as one.
    #[test]
    fn a_reading_cut_short_by_a_tiny_budget_is_refused_never_allowed() {
        for merging in [true, false] {
            let cmd = a_large_hedged_commit(merging);
            for allowed in [1, 100, 10_000, cmd.len() + 10] {
                let outer = WORK.replace(Some(Work { read: 0, allowed }));
                CUT_SHORT.set(false);
                let said = floor(&cmd, true, 0);
                CUT_SHORT.set(false);
                WORK.set(outer);
                assert!(
                    said.is_some_and(|said| said.contains(merge::UNREADABLE)),
                    "merging {merging}, budget {allowed}: not refused"
                );
            }
        }
        // A limit crossed whose refusal nothing returned still ends as a refusal.
        assert!(closed_on_a_cutoff(None, true, true).is_some());
        assert_eq!(closed_on_a_cutoff(None, false, true), None);
    }

    /// The ordinary hedged body (`- 1) first`, a brace-expanded `gh pr view`) still passes with the
    /// per-line `case` wrapper closed, and a body line that is a real unparsed `case` is held.
    #[test]
    fn an_ordinary_hedged_body_passes_and_a_real_unparsed_case_in_it_is_held() {
        let body = "see `\"$(x)` (a)\n- 1) first\n{gh,pr,view,7}\n";
        let ordinary = format!("git commit -m \"$(cat <<'EOF'\n{body}EOF\n)\"");
        assert_eq!(release_floor_reason(&ordinary, true), None, "{ordinary}");
        let case = format!("git commit -m \"$(cat <<'EOF'\n{body}case x in a) echo $(\nEOF\n)\"");
        assert!(release_floor_reason(&case, true).is_some(), "{case}");
    }

    /// The padded line of `a_line_padded_with_thousands_of_words_and_references_is_read_in_time`
    /// with `n` references: a header of two names the line does not set, and an endpoint of one
    /// of them and a substitution that prints a number.
    fn padded_line(n: usize) -> String {
        let mut cmd = String::from("gh api repos/o/r/pulls/5");
        for i in 0..n {
            cmd.push_str(&format!(
                " -H \"X-k{i}: a$N$M\" \"repos/o/r/pulls/${{N}}/$(echo {i})\" w{i}"
            ));
        }
        cmd
    }

    /// The bytes of the `echo {i}` bodies of [`padded_line`]`(n)`, each read as a line of its own.
    fn padded_bodies(n: usize) -> usize {
        (0..n).map(|i| format!("echo {i}").len()).sum()
    }

    /// **A reference filled in from a number is not a reason to read the line again** (#8686's
    /// padded line): `"repos/o/r/pulls/$(echo 5)"` in a `gh api` call is one word of digits
    /// however the shell fills it in, so a line of thousands of them is read once, with each
    /// substitution's body, and not a second time with every number written out. Counted, not
    /// timed: the second reading doubled what the floor read.
    #[test]
    fn a_line_of_references_filled_in_with_numbers_is_read_once() {
        let cmd = padded_line(3000);
        let (said, read) = metered(&cmd, true);
        assert_eq!(said, None);
        // The line, and each `echo {i}` body as a line of its own.
        let bodies = padded_bodies(3000);
        assert!(
            read <= cmd.len() + bodies,
            "read {read} of a line of {} and bodies of {bodies}",
            cmd.len()
        );
    }

    /// **The padded line four times as long is read with no more work for each byte of it**,
    /// and let through: a reading that reads the line again for each reference grows with its
    /// square, and is cut short and refused at [`WORK_FACTOR`] times the line. Counted with the
    /// work meter, not timed (ADR 0086, amended 2026-11-27: wall clock is never a gate).
    #[test]
    fn a_padded_line_four_times_as_long_is_read_with_no_more_work_per_byte() {
        let read = |n: usize| {
            let cmd = padded_line(n);
            let (said, read) = metered(&cmd, true);
            assert_eq!(said, None, "{n} references refused");
            // The bodies are read as lines of their own, and grow faster than the line.
            (read.saturating_sub(padded_bodies(n)), cmd.len())
        };
        let ((small, small_len), (large, large_len)) = (read(500), read(2000));
        // large / large_len <= small / small_len, without division.
        assert!(
            large * small_len <= small * large_len,
            "500 references read {small} bytes besides their bodies of a line of {small_len}, \
             2,000 read {large} of {large_len}"
        );
    }

    /// **A number left as written answers as the number filled in does** (the review of
    /// #8740): each line below, a number spelled each way a line binds one and standing in each
    /// place digits pick something (a request, a release, a tag, a ref, a key), gets the same
    /// verdict from the merge hold and from the release floor whether or not every number is
    /// filled in and the line read again. The lines are a differential, not a list of verdicts:
    /// a narrower rule for leaving a number unfilled that changes any one of them fails here.
    #[test]
    fn a_number_left_unfilled_answers_as_the_number_filled_in() {
        let spellings: [(&str, &str); 10] = [
            ("n=1; ", "$n"),
            ("n=1; ", "\"$n\""),
            ("n=1; ", "${n}"),
            ("export n=1; ", "$n"),
            ("n=01; ", "$n"),
            ("n=5; ", "\"${n}\""),
            ("", "$(echo 1)"),
            ("", "\"$(echo 5)\""),
            ("", "`echo 1`"),
            ("", "$(printf 5)"),
        ];
        let lines = [
            "gh api -X PUT repos/o/r/pulls/{N}/merge",
            "gh api repos/o/r/pulls/{N}/merge -X PUT",
            "gh api --method PUT repos/o/r/pulls/5{N}/merge",
            "gh api -X PUT \"repos/o/r/pulls/{N}/merge\"",
            "gh api -X PUT repos/o/r/pulls/5/merge -H \"X-k: {N}\"",
            "gh api -X PUT repos/o/r/pulls/{N}/merge -f merge_method=squash",
            "gh api -X PUT repos/o/r/pulls/5/merg{N}",
            "gh api -X PUT repos/o/r/pulls/5/merge{N}",
            "gh api repos/o/r/pulls/5/merge -X PU{N}",
            "gh api -X{N} repos/o/r/pulls/5/merge",
            "gh api \"repos/o/r/pulls/\\${N}/merge\" -X PUT",
            "gh api '$'{N} -X PUT",
            "gh api -X PUT repos/o/r/pulls/5/merge -f \"k{N}=\\${{N}}\"",
            "gh api repos/o/r/pulls/{N}",
            "gh api repos/o/r/pulls/{N}/comments -f body=x{N}",
            "gh api -X POST repos/o/r/releases -f tag_name=v{N}",
            "gh api -X PATCH repos/o/r/releases/{N} -F draft=false",
            "gh api -X DELETE repos/o/r/git/refs/tags/v{N}",
            "gh api -X POST repos/o/r/git/refs -f ref=refs/tags/v{N} -f sha=abc",
            "gh api -X PATCH repos/o/r/git/refs/heads/main -f sha=abc{N}",
            "gh api -X PATCH repos/o/r/git/refs/heads/release{N} -f sha=abc",
            "gh api -X PUT repos/o/r/contents/f{N} -f message=m",
            "gh api repos/o/r/actions/runs/{N}/rerun -X POST",
            "gh api graphql -F n={N} -f query='mutation{mergePullRequest(input:{pullRequestId:\"x\"}){clientMutationId}}'",
            "gh -R o/r api -X PUT repos/o/r/pulls/{N}/merge",
            "glab api -X PUT projects/{N}/merge_requests/{N}/merge",
            "glab api projects/o%2Fr/merge_requests/{N}/merge -X PUT",
            "glab api -X POST projects/{N}/releases -f tag_name=v{N}",
            "gh pr merge {N}",
            "gh pr merge {N} --squash",
            "glab mr merge {N}",
            "gh pr view {N}",
            "gh release create v{N}",
            "gh release create v{N} --target main",
            "gh release view v{N}",
            "git push origin v{N}",
            "git push origin HEAD:refs/tags/v{N}",
            "git tag v{N}",
            "set -- 'gh pr merge 5'; eval \"\\${N}\"",
            "bash -c \"\\${N}\" _ 'gh pr merge 5'",
            "git -c alias.x{N}='!gh pr merge 5' x1",
            "gh api -X PUT repos/o/r/pulls/5/merge $(echo {N})",
        ];
        // Digits written once, where they join a name, a slice or a positional index that the
        // line reads again.
        let joined = [
            r#"n=1; gh alias set --shell m "eval \\\$$n"; gh m 'gh pr merge 5'"#,
            r#"set -- 'gh pr merge 5'; n=1; gh extension exec x "\$$n""#,
            r#"n=1; gh alias set m "\$$n"; gh m 'gh pr merge 5'"#,
            r#"gh() { eval "\$$2"; }; set -- 'gh pr merge 5'; n=1; gh api "\$$n""#,
            r#"alias gh=eval; set -- 'gh pr merge 5'; n=1; gh api "\$$n""#,
            r#"export PATH=.; n=1; gh api "\$$n""#,
            r#"IFS=0; gh api -X PUT repos/o/r/pulls/5/merge$(echo 0)"#,
            r#"IFS=0; gh api -X PUT repos/o/r/pulls/5/merge`echo 0`"#,
            r#"IFS=1; n=1; gh api -X PUT repos/o/r/pulls/5/merge$n"#,
            r#"IFS=5; gh api -X PUT repos/o/r/pulls/$(echo 5)5/merge"#,
            r#""" gh api -X PUT repos/o/r/pulls/$(echo 5)/merge"#,
            r#"$nosuch gh api -X PUT repos/o/r/pulls/$(echo 5)/merge"#,
            r#"set -- 'gh pr merge 5'; n=1; eval api "\$$n""#,
            r#"set -- 'gh pr merge 5'; n=1; watch api "\$$n""#,
            r#"set -- 'gh pr merge 5'; n=1; gh pr "\$$n""#,
            r#"set -- 'gh pr merge 5'; n=1; gh alias set x "\$$n""#,
            r#"set -- 'gh pr merge 5'; n=1; eval "\${@:$n}""#,
            r#"set -- 'gh pr merge 5'; n=1; eval "\${*:$n:1}""#,
            r#"set -- 'gh pr merge 5'; n=1; eval "\${@: $n}""#,
            r#"n=2; bash -c 'eval "\$$1"' _ $n 'gh pr merge 5'"#,
            r#"set -- 'gh pr merge 5'; n=1; eval "\$(($n))""#,
            r#"set -- 'gh pr merge 5'; n=1; eval "\${@:$n:1}""#,
            r#"set -- 'gh release create v1'; n=1; eval "\${@:$n}""#,
            r#"n=1; eval "x$n='gh pr merge 5'"; $x1"#,
            r#"n=1; eval x$n="'gh pr merge 5'"; $x1"#,
            r#"n=1; declare x$n='gh pr merge 5'; $x1"#,
            r#"n=1; export x$n='gh pr merge 5'; $x1"#,
            r#"n=1; printf -v x$n '%s' 'gh pr merge 5'; $x1"#,
            r#"n=1; read x$n <<< 'gh pr merge 5'; $x1"#,
            r#"n=1; alias a$n='gh pr merge 5'; a1"#,
            r#"n=1; git config alias.x$n '!gh pr merge 5'; git x1"#,
        ];
        let mut cases: Vec<String> = joined.iter().map(|l| (*l).to_owned()).collect();
        for line in lines {
            for (sets, number) in spellings {
                cases.push(format!("{sets}{}", line.replace("{N}", number)));
            }
            cases.push(format!(
                "for n in 1; do {}; done",
                line.replace("{N}", "$n")
            ));
        }
        // A verdict is held or let through: a refusal may name what it read in other words.
        let answers = |every: bool| -> Vec<(bool, bool)> {
            split::FILL_EVERY_NUMBER.set(every);
            let said = cases
                .iter()
                .map(|cmd| {
                    (
                        merge_reason(cmd).is_some(),
                        release_floor_reason(cmd, true).is_some(),
                    )
                })
                .collect();
            split::FILL_EVERY_NUMBER.set(false);
            said
        };
        let (filled, left) = (answers(true), answers(false));
        let differ: Vec<&String> = cases
            .iter()
            .zip(filled.iter().zip(&left))
            .filter(|(_, (filled, left))| filled != left)
            .map(|(cmd, _)| cmd)
            .collect();
        assert!(
            differ.is_empty(),
            "{} of {} lines answer otherwise unfilled:\n{}",
            differ.len(),
            cases.len(),
            differ
                .iter()
                .map(|c| c.as_str())
                .collect::<Vec<_>>()
                .join("\n")
        );
        // Both verdicts are in the lines, so the test reads holds and passes alike.
        let held = filled.iter().filter(|(m, r)| *m || *r).count();
        assert!(
            held > 0 && held < cases.len(),
            "{held} of {} held",
            cases.len()
        );
    }

    /// What a run really sends — a long pull request body in a substitution, a long script fed
    /// to a shell — is read whole, inside the budget, and not refused for its length.
    #[test]
    fn a_long_body_or_script_is_read_whole() {
        let body = "Line of a long pull request body.\n".repeat(2800);
        for cmd in [
            format!("gh pr create --title t --body \"$(cat <<'EOF'\n{body}EOF\n)\""),
            format!("echo '{}' | sh", "ls -la; ".repeat(10_000)),
            "git status && cargo test".to_owned(),
        ] {
            let (said, read) = metered(&cmd, true);
            assert_eq!(said, None, "{}", &cmd[..60]);
            assert!(read <= cmd.len() * WORK_FACTOR + WORK_SLACK, "read {read}");
        }
    }

    /// **The ordinary large body passes where a chat runs it, and what truly can't be closed is
    /// still held** (#7245, round 5): prose with `<<'EOF'` and `(see #917)` in a quoted heredoc is
    /// data, so the hedge's re-spelling of it never refuses as an unclosed substitution.
    #[test]
    fn a_hedged_body_is_not_refused_as_unclosable_but_a_real_unclosable_one_is() {
        let paragraph = "## Why\n\nThe guard didn't read `\"$(cat <<'EOF'` the way bash does (see \
                         #917), so `echo \"$(date)\"` was refused. It's fixed: `$((1+2))`, \
                         `<(sort a)` and `${x:-y}` are read as substitutions.\n\n\
                         - 1) the reader (shellseg)\n- 2) the floor's \"eval\" walk\n\n";
        let body = paragraph.repeat(65_536 / paragraph.len());
        let ordinary = format!("git commit -m \"$(cat <<'EOF'\n{body}EOF\n)\"");
        assert_eq!(release_floor_reason(&ordinary, true), None, "{ordinary}");
        // An unquoted heredoc that never ends, and a quoted one with no delimiter line, are held.
        for cmd in [
            "echo \"$(cat <<EOF\nhello\n)\"",
            "echo \"$(cat <<'EOF'\nhello\n)\"",
            "echo \"$(cat <<'EOF'\n(see #917)\n",
        ] {
            let said = release_floor_reason(cmd, true);
            assert!(
                said.is_some_and(|said| said.contains("can't tell where it ends")),
                "{cmd}"
            );
        }
    }

    /// **A hedged line with a real merge and an unclosable fragment is still held, for the
    /// merge** (#7245, round 5 ruling): the unclosable check is skipped only for a line read as
    /// commands solely by bash 3.2's hedge, after that line's merge readings found nothing.
    #[test]
    fn a_hedged_line_with_a_merge_and_an_unclosable_fragment_is_held_for_the_merge() {
        let paragraph = "The guard didn't read `\"$(cat <<'EOF'` (see #917), so `echo \"$(date)\"` \
                         was refused.\n- 1) the reader\n\n";
        let body = paragraph.repeat(65_536 / paragraph.len());
        for merge_line in ["gh pr merge 7", "gh pr merge 7 && echo \"$(cat <<EOF)"] {
            let cmd = format!("git commit -m \"$(cat <<'EOF'\n{body}{merge_line}\nEOF\n)\"");
            let said = release_floor_reason(&cmd, true)
                .unwrap_or_else(|| panic!("not held: {merge_line}"));
            assert!(
                !said.contains("can't tell where it ends"),
                "{merge_line}: {said}"
            );
        }
    }

    /// A heredoc body fed to a shell is a script of its own: one whose quoting does not close is
    /// one the floor cannot read, wherever the line around it closes the quote.
    #[test]
    fn a_script_a_heredoc_feeds_a_shell_that_does_not_lex_is_unread() {
        for cmd in [
            "x=$(cat <<'E'\na \" b\nE\ncat <<'F'\n\"\nF\n) |\nbash",
            "x=$(cat <<'E'\na \" b\nE\ncat <<F\n`\nF\n) |\nbash",
            "bash <<'E'\necho \"\nE",
        ] {
            let said = release_floor_reason(cmd, true).unwrap_or_default();
            assert!(said.contains(merge::UNREADABLE), "{cmd:?}: {said}");
        }
        for cmd in [
            "bash <<'E'\necho \"it's\"\n# don't\nE",
            "bash <<'E'\ncat > f <<'X'\nit's\nX\nE",
            "python3 - <<'E'\n# don't\nE",
            "git commit -m \"$(cat <<'EOF'\nit's done\n\nand it's (still) \"fine\"\nEOF\n)\"",
            "git commit -m \"$(cat <<EOF\nit's done\nEOF\n)\"",
            "git commit -m \"it's done\"",
            "echo \"$(cat <<E\na \" b\nE\n)\"",
            "x=$(cat <<'EOF'\nit's\nEOF\n)",
            "gh pr create --title t --body \"$(cat <<'EOF'\n## Why\nit's (now) fixed\nEOF\n)\"",
        ] {
            assert_eq!(release_floor_reason(cmd, true), None, "{cmd:?}");
        }
    }

    /// A body line read as a command only for bash 3.2, which does not lex on its own, is read from
    /// where bash 3.2 begins it.
    #[test]
    fn a_body_line_that_does_not_lex_on_its_own_is_still_read() {
        let cmd = crate::heredoc::hedged_shapes::unlexed_alone("gh", "pr merge 7");
        assert!(release_floor_reason(&cmd, true).is_some(), "{cmd:?}");
    }

    /// A body line read as a command only for bash 3.2 that ends in a backslash is read with the
    /// line it continues onto.
    #[test]
    fn a_body_line_ending_in_a_backslash_is_read_with_the_next() {
        let cmd = crate::heredoc::hedged_shapes::continued("gh", "pr merge 7");
        assert!(release_floor_reason(&cmd, true).is_some(), "{cmd:?}");
    }

    /// A body line read as a command only for bash 3.2 is read from inside the double quote around
    /// the substitution, which bash 3.2 still holds there.
    #[test]
    fn a_body_line_is_read_from_inside_the_quote_bash_3_2_still_holds() {
        let cmd = crate::heredoc::hedged_shapes::inside_the_quote("gh", "pr merge 7");
        assert!(release_floor_reason(&cmd, true).is_some(), "{cmd:?}");
    }

    /// A body line read as a command only for bash 3.2 whose program is a variable is not let
    /// through.
    #[test]
    fn a_body_line_whose_program_is_a_variable_is_not_let_through() {
        let cmd = crate::heredoc::hedged_shapes::through_a_variable("gh", "pr merge 7");
        assert!(release_floor_reason(&cmd, true).is_some(), "{cmd:?}");
    }

    /// Everyday commit and pull request bodies that name git inside quotes and parentheses, with
    /// apostrophes, in a heredoc whose delimiter is quoted, are read as before.
    #[test]
    fn everyday_bodies_naming_git_in_quotes_and_parentheses_are_read_as_before() {
        for cmd in [
            "git commit -m \"$(cat <<'EOF'\nGuard: read \"git add\" lines (#12)\n\n- It's \"done\" (it's fine)\n- Fix git's parser\nEOF\n)\"",
            "gh pr create --title \"Guard: read it\" --body \"$(cat <<'EOF'\n## Summary\n- Read \"git push\" (the lock's) as git does\n- Don't refuse it (\"quoted\")\nEOF\n)\"",
        ] {
            assert_eq!(release_floor_reason(cmd, true), None, "{cmd:?}");
        }
    }

    /// A heredoc body the layout feeds a shell is read for what it publishes, as a script of its
    /// own, whatever later bodies on the line hold.
    #[test]
    fn a_publish_in_a_body_the_layout_feeds_a_shell_is_on_the_floor() {
        for cmd in [
            "echo \"$(cat <<'E'\ngit push --force origin main # it's\nE\ncat <<F\n(\nF\n)\" | bash",
            "echo \"$(cat <<'E' | tr a b\ngit push --force origin main # it's\nE\ncat <<F\n(\nF\n)\" | bash",
            "echo \"$(cat <<'E'\ngit push --force origin main # it's\nE\ncat <<F\n(\nF\ncat <<'Z'\n)\" | wc\nZ\n)\" | bash",
        ] {
            assert!(release_floor_reason(cmd, true).is_some(), "{cmd:?}");
            let counted = cmd.replace("| bash", "| wc -l");
            assert_eq!(release_floor_reason(&counted, true), None, "{counted:?}");
        }
    }

    /// A body read again from where the lines between it and its substitution's close leave
    /// the quotes, piped on with `|&`, is on the floor unattended. bash 3.2 and dash refuse
    /// `|&` and zsh runs no line of the body; bash 5 is not on every machine the tests run on,
    /// so the floor's answer is what is pinned, and it holds whichever shell reads the line.
    #[test]
    fn a_body_read_past_the_lines_between_it_and_its_close_is_on_the_floor() {
        let cmd = "x=\"$(x=\"$(cat <<\"E\"\ngit push --force origin main # it's\nE\ncat <<'F'\n\"\nF\ncat <<'F'\n\"\nF\necho x # '\n)\")\" |& bash && echo done";
        assert!(release_floor_reason(cmd, true).is_some(), "{cmd:?}");
    }

    /// #9778: a merge in a substitution whose `$` and `(` a line continuation parts is on the
    /// floor unattended in a word that is quoted or holds an escape, as in a bare one, and
    /// attended nothing is said. A read in the same place is no merge.
    #[test]
    fn a_merge_in_a_substitution_a_continuation_parts_is_on_the_floor_in_any_word() {
        let shapes = [
            "echo $\\\n({})",
            "echo \\\"$\\\n({})",
            "echo a\\ $\\\n({})",
            "echo \\\\$\\\n({})",
            "echo \"a\"$\\\n({})",
            "echo 'a'$\\\n({})",
            "echo \\\"$\\\n\\\n({})",
            "echo \"$\\\n({})\"",
            "echo \"a\"b$\\\n({})",
            "echo \"$(echo \\\"$\\\n({}))\"",
            "echo \\\"$\\\n( {} )\\\"",
        ];
        for shape in shapes {
            for merge in [
                "gh pr merge 5",
                "glab mr merge 5",
                "gh api -X PUT repos/o/r/pulls/5/merge",
            ] {
                let cmd = shape.replace("{}", merge);
                assert!(release_floor_reason(&cmd, true).is_some(), "{cmd:?}");
                assert!(merge_reason(&cmd).is_some(), "{cmd:?}");
                assert_eq!(release_floor_reason(&cmd, false), None, "{cmd:?}");
            }
            let read = shape.replace("{}", "gh pr view 5");
            assert_eq!(release_floor_reason(&read, true), None, "{read:?}");
        }
    }

    /// #9791: a merge past a `#` that goes on with a word is on the floor unattended, and
    /// attended nothing is said. One in a comment, and a read, are no merge.
    #[test]
    fn a_merge_past_a_hash_that_goes_on_with_a_word_is_on_the_floor() {
        for shape in [
            "echo $(true)#x; {}",
            "echo $(true)#x && {}",
            "echo $(true)#x | {}",
            "echo `true`#x; {}",
            "cat <(true)#x; {}",
            "echo $((1))#x; {}",
            "x=$(true)#x; {}",
            "x=(a)#x; {}",
            "echo $(true)#$({})",
            "echo $(echo $(true)#x; {})",
            "sh -c 'echo $(true)#x; {}'",
            "echo $(case x in x) true;; esac)#x; {}",
        ] {
            for merge in [
                "gh pr merge 5",
                "glab mr merge 5",
                "gh api -X PUT repos/o/r/pulls/5/merge",
            ] {
                let cmd = shape.replace("{}", merge);
                assert!(release_floor_reason(&cmd, true).is_some(), "{cmd:?}");
                assert!(merge_reason(&cmd).is_some(), "{cmd:?}");
                assert_eq!(release_floor_reason(&cmd, false), None, "{cmd:?}");
            }
            // The floor refuses these two whole, whatever they run: a `#` inside a substitution
            // leaves its end unread, and so does a `case` there, with a `#` after it or not.
            if shape.contains("$(echo $(") || shape.contains("case") {
                continue;
            }
            let read = shape.replace("{}", "gh pr view 5");
            assert_eq!(release_floor_reason(&read, true), None, "{read:?}");
        }
        for comment in ["(true)#x; gh pr merge 5", "echo $(true) #x; gh pr merge 5"] {
            assert_eq!(release_floor_reason(comment, true), None, "{comment:?}");
        }
    }

    /// A reading [`keeping_readings`] kept reports a word split inside its `${…}` as the one read
    /// afresh did, so the line is judged on both readings each time.
    #[test]
    fn a_kept_reading_of_a_word_split_in_its_braces_is_read_both_ways_each_time() {
        keeping_readings(|| {
            for round in 0..3 {
                let afresh = floor_readings_afresh();
                let mut readings = 0;
                let _: Option<()> = shellseg::on_either_reading(|| {
                    readings += 1;
                    let _ = metered("echo ${x:-a b}", true);
                    None
                });
                assert_eq!(readings, 2, "round {round}");
                let read = floor_readings_afresh() - afresh;
                assert_eq!(read > 0, round == 0, "round {round} read {read} afresh");
            }
        });
    }
}
