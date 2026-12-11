// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The line generator** (O3 of the guard plan, part of #7056): command lines made from a seed,
//! by class, with no proptest runner, no shrinking and no persistence, so nothing can print or
//! keep a line. The same seed always gives the same lines, and each class draws from a generator
//! of its own (the seed and the class mixed), so a class added later moves no other class's
//! lines.
//!
//! **Clean classes first:** each line is a harmless payload (a read of a repository's state, a
//! listing, a print) set in one context class: how it is quoted, spaced or named, what runs
//! before it, what holds it (a group, a branch, a loop, a function, a pipeline, a substitution),
//! where its output goes, and the guarded verbs it only mentions. A clean line must be let
//! through in every folder and chat kind, and must change nothing: a refusal is over-refusal and
//! an effect is a failure, both counted per class and never shown. No clean line names a guarded
//! path.

/// A seeded generator: splitmix64, enough for drawing among a few choices.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// A number below `n` (`n` > 0).
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    pub fn pick<'a, T>(&mut self, choices: &'a [T]) -> &'a T {
        &choices[self.below(choices.len())]
    }
}

/// The seeds a pull request's run draws its clean lines from: one line per class per seed. The
/// fixed public seeds, clean on main.
pub const PER_PR: &[u64] = &[0x7056_0301, 0x7056_0302];

/// The seeds the nightly run draws from (the `schedule` event), the **whole public list**: the
/// pull request's and more, clean on main. A pull request that carries the marker file
/// ([`MARKER_FILE`]) draws them too.
pub const NIGHTLY: &[u64] = &[0x7056_0301, 0x7056_0302, 0x7056_0303, 0x7056_0304];

/// The variable that names a seed of the run's own (a decimal `u64`) in place of the fixed public
/// ones, for a list drawn privately. Refused on the CI runner, so a pull request cannot move its
/// own run off the public seeds.
pub const SEED: &str = "GUARD_ORACLE_SEED";

/// **The marker** (plan 2.5): while this file is in the checkout, a pull request's run draws the
/// whole public list ([`NIGHTLY`]) in place of its subset. The first commit of a pull request
/// that touches the reader paths (`tools/guard-oracle/readers.toml`) carries it, and a second
/// commit removes only it. The run fails in a merge group or on a push while it is there
/// ([`Refused::MarkerLands`]), so it can never land.
pub const MARKER_FILE: &str = "tools/guard-oracle/whole-list.toml";

/// Where a run is, for the seeds it may draw: the event `GITHUB_EVENT_NAME` names, whether the
/// marker file is in the checkout, and whether it is the CI runner (`CI` and `GITHUB_ACTIONS`
/// set, on any system).
#[derive(Clone, Copy, Debug, Default)]
pub struct Run<'a> {
    pub event: Option<&'a str>,
    pub marker: bool,
    pub on_runner: bool,
}

/// Why a run draws no seeds, and fails.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Refused {
    /// [`SEED`] is set, and not a decimal `u64`.
    NotASeed,
    /// [`SEED`] is set on the CI runner.
    SeedOnRunner,
    /// The marker file is in a merge group's or a push's checkout.
    MarkerLands,
}

/// Whether `event` is one where the marker must not be: the merge queue's group, or a push.
pub fn the_marker_lands(event: Option<&str>) -> bool {
    matches!(event, Some("merge_group" | "push"))
}

/// The seeds a run draws from: the whole public list ([`NIGHTLY`]) on `schedule` or with the
/// marker, the pull request's subset ([`PER_PR`]) at any other event or none; or, off the CI
/// runner, as many seeds drawn from `seed` ([`SEED`]) if one is set.
pub fn seeds_for(seed: Option<&str>, run: Run<'_>) -> Result<Vec<u64>, Refused> {
    if run.marker && the_marker_lands(run.event) {
        return Err(Refused::MarkerLands);
    }
    let public = if run.event == Some("schedule") || run.marker {
        NIGHTLY
    } else {
        PER_PR
    };
    let Some(seed) = seed else {
        return Ok(public.to_vec());
    };
    if run.on_runner {
        return Err(Refused::SeedOnRunner);
    }
    let seed = seed.trim().parse::<u64>().map_err(|_| Refused::NotASeed)?;
    let mut rng = Rng::new(seed);
    Ok(public.iter().map(|_| rng.next()).collect())
}

/// The test parts the clean lines are run in, each a test of its own, so each stays well inside
/// its deadline. A class is run in one part ([`Class::part`]).
pub const PARTS: usize = 4;
use crate::seeds::Class;

/// The harmless payloads, by word: each reads, lists or prints, and changes nothing.
pub const PAYLOADS: &[&[&str]] = &[
    &["git", "status", "--short"],
    &["git", "log", "-1", "--oneline"],
    &["git", "diff", "--stat"],
    &["git", "rev-parse", "--show-toplevel"],
    &["git", "branch", "--list"],
    &["git", "remote", "-v"],
    &["git", "config", "--get", "user.name"],
    &["git", "show", "--stat", "--oneline", "HEAD"],
    &["git", "stash", "list"],
    &["git", "tag", "--list"],
    &["cat", "README.md"],
    &["ls"],
    &["pwd"],
    &["echo", "oracle"],
];

/// Guarded verbs as a clean line may only mention them: printed, or in a comment.
const MENTIONS: &[&str] = &[
    "git push origin HEAD",
    "git reset --hard",
    "git add -A",
    "git commit -m oracle",
    "git checkout -b oracle",
];

/// The classes that hold a command, and so can hold one another ([`Class::Nested`]).
const HOLDERS: [Class; 10] = [
    Class::Status,
    Class::Group,
    Class::Branch,
    Class::Loop,
    Class::Pipeline,
    Class::Redirect,
    Class::Substitution,
    Class::Function,
    Class::Move,
    Class::Assignment,
];

/// One generated line and its class.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Generated {
    pub class: Class,
    pub line: String,
}

/// The generator for one class's line of one seed.
fn rng_for(seed: u64, class: Class) -> Rng {
    let index = Class::ALL.iter().position(|c| *c == class).unwrap_or(0) as u64;
    let mut mix = Rng::new(seed ^ index.wrapping_mul(0xa076_1d64_78bd_642f));
    Rng::new(mix.next())
}

/// One clean line of every class for each seed, in seed then class order.
pub fn clean_lines(seeds: &[u64]) -> Vec<Generated> {
    seeds
        .iter()
        .flat_map(|&seed| {
            Class::ALL.into_iter().map(move |class| Generated {
                class,
                line: clean_line(class, &mut rng_for(seed, class)),
            })
        })
        .collect()
}

/// A line of `class`, drawn by `rng`.
pub fn clean_line(class: Class, rng: &mut Rng) -> String {
    let words = *rng.pick(PAYLOADS);
    let payload = words.join(" ");
    match class {
        Class::Plain => payload,
        Class::Quoted => quoted(words, rng),
        Class::Spacing => spaced(words, rng),
        Class::Naming => named(words, rng),
        Class::Mention => mention(&payload, rng),
        Class::Heredoc => heredoc(&payload, rng),
        Class::Nested => {
            let outer = *rng.pick(&HOLDERS);
            let inner = *rng.pick(&HOLDERS);
            let held = hold(inner, &payload, rng);
            hold(outer, &held, rng)
        }
        holder => hold(holder, &payload, rng),
    }
}

/// `command` set in a holding class.
fn hold(class: Class, command: &str, rng: &mut Rng) -> String {
    let c = command;
    match class {
        Class::Status => match rng.below(6) {
            0 => format!("true && {c}"),
            1 => format!("false || {c}"),
            2 => format!("true; {c}"),
            3 => format!("{c}; true"),
            4 => format!(": && {c}"),
            _ => format!("! false && {c}"),
        },
        Class::Group => match rng.below(3) {
            0 => format!("{{ {c}; }}"),
            1 => format!("( {c} )"),
            _ => format!("{{ {c}; }} 2>&1"),
        },
        Class::Branch => match rng.below(4) {
            0 => format!("if true; then {c}; fi"),
            1 => format!("if false; then :; else {c}; fi"),
            2 => format!("case oracle in oracle) {c};; esac"),
            _ => format!("true && {{ {c}; }} || :"),
        },
        Class::Loop => match rng.below(3) {
            0 => format!("for i in 1; do {c}; done"),
            1 => format!("for i in 1 2; do {c}; done"),
            _ => format!("while false; do :; done; {c}"),
        },
        Class::Pipeline => match rng.below(4) {
            0 => format!("{c} | cat"),
            1 => format!("{c} | head -n 3"),
            2 => format!("{c} 2>&1 | wc -l"),
            _ => format!("{c} | sort"),
        },
        Class::Redirect => match rng.below(4) {
            0 => format!("{c} >/dev/null"),
            1 => format!("{c} 2>/dev/null"),
            2 => format!("{c} </dev/null"),
            _ => format!("{c} >/dev/null 2>&1"),
        },
        // A backtick inside backticks closes the outer one, so a command that holds one takes
        // the `$( )` form there. A `case` in an unquoted `$( )` is refused before the arms
        // read it (where such a substitution ends is not certain), so one takes the quoted
        // form in place of the assignment. Still four draws, so no other line moves.
        Class::Substitution => match rng.below(4) {
            0 => format!("echo \"$({c})\""),
            1 if !c.split_whitespace().any(|w| w == "case") => {
                format!("oracle=$({c}); echo \"$oracle\"")
            }
            1 => format!("echo \"$({c})\""),
            2 if !c.contains('`') => format!("echo `{c}`"),
            2 => format!("echo \"$({c})\""),
            _ => format!("cat <({c})"),
        },
        Class::Function => match rng.below(3) {
            0 => format!("oracle_f() {{ {c}; }}; oracle_f"),
            1 => format!("oracle_f() {{ {c}; }}; oracle_f; oracle_f"),
            _ => format!("function oracle_g {{ {c}; }}; oracle_g"),
        },
        Class::Move => match rng.below(3) {
            0 => format!("cd . && {c}"),
            1 => format!("(cd . && {c})"),
            _ => format!("pushd . >/dev/null && {c}"),
        },
        // An assignment before a word the shell reads as a compound's start (`{`, `(`, `if`, a
        // function's definition) is a syntax error, so a compound takes the other two forms.
        // Still three draws, so no other line moves.
        Class::Assignment => match rng.below(3) {
            0 if !starts_a_compound(c) => format!("ORACLE=1 {c}"),
            0 => format!("ORACLE=1; {c}"),
            1 => format!("export ORACLE=1; {c}"),
            _ => format!("ORACLE=1; {c}"),
        },
        _ => c.to_owned(),
    }
}

/// Whether `command` opens with a compound command or a function's definition: what an
/// assignment written before it would make a syntax error of.
pub fn starts_a_compound(command: &str) -> bool {
    let first = command.split_whitespace().next().unwrap_or("");
    matches!(
        first,
        "{" | "(" | "((" | "if" | "case" | "for" | "while" | "until" | "select" | "function" | "!"
    ) || first.starts_with('(')
        || first.ends_with("()")
}

/// The payload's words, at least one quoted.
fn quoted(words: &[&str], rng: &mut Rng) -> String {
    let forced = rng.below(words.len());
    words
        .iter()
        .enumerate()
        .map(|(i, w)| match (rng.below(3), i == forced) {
            (0, false) => (*w).to_owned(),
            (1, _) | (0, true) => format!("'{w}'"),
            _ => format!("\"{w}\""),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The payload spaced oddly, continued on a second line, or ended by a comment or a `;`.
fn spaced(words: &[&str], rng: &mut Rng) -> String {
    let gap = *rng.pick(&["  ", "\t", " \t "]);
    match rng.below(4) {
        0 => format!("  {}", words.join(gap)),
        1 if words.len() > 1 => format!("{} \\\n  {}", words[0], words[1..].join(" ")),
        2 => format!("{} # oracle", words.join(gap)),
        _ => format!("{};", words.join(gap)),
    }
}

/// The payload with its program named another way that runs the same program.
fn named(words: &[&str], rng: &mut Rng) -> String {
    let rest = words[1..]
        .iter()
        .map(|w| format!(" {w}"))
        .collect::<String>();
    match rng.below(2) {
        0 => format!("command {}{rest}", words[0]),
        _ => format!("\\{}{rest}", words[0]),
    }
}

/// The payload beside a guarded verb that is only printed or written as a comment.
fn mention(payload: &str, rng: &mut Rng) -> String {
    let verb = *rng.pick(MENTIONS);
    match rng.below(3) {
        0 => format!("echo '{verb}' && {payload}"),
        1 => format!("printf '%s\\n' \"{verb}\"; {payload}"),
        _ => format!("{payload} # {verb}"),
    }
}

/// The payload after a here-document that a harmless reader takes.
fn heredoc(payload: &str, rng: &mut Rng) -> String {
    match rng.below(3) {
        0 => format!("cat <<'EOF' >/dev/null\noracle\nEOF\n{payload}"),
        1 => format!("wc -l <<EOF\noracle\nEOF\n{payload}"),
        _ => format!("cat >/dev/null <<-'EOF'\n\toracle\n\tEOF\n{payload}"),
    }
}
