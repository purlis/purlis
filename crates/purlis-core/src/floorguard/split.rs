// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Words the shell joins or splits at run time** (#7750, #7751, #8595): a value the shell
//! fills into a command, which the floor reads as written.
//!
//! The floor reads a command by its words. The shell makes words the line does not show in
//! several ways, each read here:
//!
//! * **A value the line sets** ([`Bindings`]): `x='gh pr merge 5'; $x` runs `gh pr merge 5`.
//!   A value the line sets to a literal the floor can read is read as those words, so
//!   `CMD="cargo test"; $CMD` is `cargo test` and the merge above is a merge ([`check_segment`]
//!   hands back each reading of the segment with its values filled in). A value it can't read
//!   (a substitution, a decoded or escaped text, `read`, `mapfile`, a name the shell sets by
//!   itself) is held where the shell splits it into a program or a wrapper's words. A value the
//!   line does not set (`$EDITOR notes.md`, the environment the command started with) is read as
//!   before. A `NAME=` word a program takes as its argument (`make CC=$CC`, `docker run -e
//!   T=$T`) sets nothing on the line, and a name the line sets through a word it does not spell
//!   whole (`declare a$'b'=…`, `printf -v "$n"`) makes every name on it unreadable.
//! * **An expansion that may give a blank** ([`blanks`]): `$IFS` gives the field separator, and
//!   an operator on any value (`${PS4#?}`, `${x:-}`) may carve one out of it, so
//!   `gh${PS4#?}pr${PS4#?}merge 5` is read with each one as a blank too.
//! * **A word inside an expansion** (`${nosuch:-$x}`, `${USER:+eval}`, `${USER/*/$x}`): the
//!   shell may give that word, or nothing, in its place, and each is read.
//! * **An unquoted heredoc handed to a shell** ([`heredocs_expanded`]): the shell that opens it
//!   drops the backslash before `$`, so `\$x` in its body is `$x` to the shell that runs it.
//! * **A script a shell reads from stdin, a process substitution or a file the line writes**
//!   ([`Handed::script`], the ruling on #8595): held unless the floor reads its text,
//!   a literal that `echo` or `printf` prints or a quoted heredoc. The shell is found behind
//!   wrappers, compounds, a filled program word (`$SHELL`) and `xargs`; a file is any the line
//!   may have written, by any path, glob or name that may reach it.
//! * **A prompt string** ([`PROMPTS`]): `PS4`, `PROMPT_COMMAND` and their like, set any way the
//!   floor can't read, are held.
//!
//! Each reading is bounded ([`MOST_READINGS`], and a byte budget proportional to the line), and
//! every walk here is linear in the line, so a hostile line costs no more than its length.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// **What a name the line sets holds**, as far as the floor can read it.
///
/// A literal's values are shared, not copied, by each place the line reads the name, so a name
/// read many times costs no copy of its values per read (round 3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Binding {
    /// Each value the line may give it, each a literal the floor reads.
    Literal(Rc<Vec<String>>),
    /// A branch's name, from `git branch --show-current` or its like: one word, never an option.
    Ref,
    /// A value the floor can't read.
    Unreadable,
}

impl Binding {
    /// A name that holds one of `values`.
    fn literal(values: Vec<String>) -> Self {
        Self::Literal(Rc::new(values))
    }

    /// What a name holds where it may hold `self` or `other`. More values than the floor reads
    /// readings of ([`MOST_READINGS`]) are a value it can't read, so a name assigned many times
    /// is never a list that grows with the line.
    fn merge(self, other: Self) -> Self {
        match (self, other) {
            (Self::Literal(a), Self::Literal(b)) => {
                let mut a = Rc::unwrap_or_clone(a);
                for v in b.iter() {
                    if a.len() > MOST_READINGS {
                        return Self::Unreadable;
                    }
                    if !a.contains(v) {
                        a.push(v.clone());
                    }
                }
                if a.len() > MOST_READINGS {
                    Self::Unreadable
                } else {
                    Self::literal(a)
                }
            }
            (Self::Ref, Self::Ref) => Self::Ref,
            _ => Self::Unreadable,
        }
    }
}

/// **The names a line sets, and what each holds** ([`Binding`]), read in one walk of its
/// segments and one pass over its text.
///
/// A name is read as the literal it is assigned only where every place the text may set it is
/// an assignment the walk read: `x=…`, `export x=…`, `for x in …`. Every other place a name is
/// spelled outside an expansion of it (`read x`, `printf -v x`, `${x:=…}`, `declare a''b=…`, a
/// name in a script handed to a shell, a name in a decoded `$'…'`) is one the floor can't
/// read, and so is the whole name. A name the text never spells is not the line's.
#[derive(Clone, Debug, Default)]
pub(super) struct Bindings {
    names: HashMap<String, Binding>,
    /// The line sets `IFS`, so no value splits where the floor would split it.
    ifs: bool,
    /// The line moves the shell's directory, so `PWD`, `OLDPWD` and `DIRSTACK` are its own.
    moves: bool,
    /// The line hands words to a shell, a function or `set`, so the positional parameters are
    /// its own.
    positional: bool,
    /// The line sets a name it takes from a value (`printf -v "$n" …`), which may be any name.
    any: bool,
    /// The names a word of a program that sets no name here hands to what it runs (`env x=…
    /// bash -c '$x'`): a line read within this one may read them, as values it can't read.
    handed: HashSet<String>,
    /// The bindings of the lines this one stands in, read through rather than copied, so a line
    /// of many substitutions is not one copy of its names per substitution.
    outer: Option<Rc<Bindings>>,
}

/// Names the shell sets by itself, so a line sets them without naming them: `read` (`REPLY`),
/// `mapfile` (`MAPFILE`), `[[ =~ ]]` (`BASH_REMATCH`), `getopts` (`OPTARG`), `coproc`, zsh's
/// `read -A`/`vared` defaults and pattern matches, `$_`, the last word of the command before,
/// and the text the shell is running or its function's name, which hold the line's own words.
const SET_BY_THE_SHELL: [&str; 18] = [
    "_",
    "REPLY",
    "MAPFILE",
    "BASH_REMATCH",
    "OPTARG",
    "COPROC",
    "reply",
    "match",
    "MATCH",
    "mbegin",
    "mend",
    "BASH_EXECUTION_STRING",
    "ZSH_EXECUTION_STRING",
    "BASH_COMMAND",
    "FUNCNAME",
    "BASH_SOURCE",
    "BASH_ARGV",
    "funcstack",
];

/// Names the shell sets when the line moves its directory (`cd "gh pr merge 5"`).
const SET_BY_A_MOVE: [&str; 3] = ["PWD", "OLDPWD", "DIRSTACK"];

/// The programs that move the shell's directory.
const MOVERS: [&str; 3] = ["cd", "pushd", "popd"];

/// The assigners whose `name=value` words the walk reads as assignments.
const DECLARERS: [&str; 5] = ["export", "declare", "typeset", "local", "readonly"];

impl Bindings {
    /// The names `text` sets.
    pub(super) fn of(text: &str) -> Self {
        // The lines a shell runs: a heredoc body nothing runs is data, whose lines set nothing.
        let readings = crate::shellseg::segment_readings(&crate::heredoc::lines_a_shell_runs(text));
        Self::read(text, &readings)
    }

    /// The names `text` sets, from `readings`, the segments of the lines a shell runs in it
    /// (#8774: the floor's own reading of the line, where it is the same, is not made twice).
    fn read(text: &str, readings: &[crate::shellseg::Reading]) -> Self {
        let mut read: HashMap<String, (usize, Binding)> = HashMap::new();
        let mut record = |name: &str, value: Option<Binding>| {
            let value = value.unwrap_or(Binding::Unreadable);
            let entry = read
                .entry(name.to_owned())
                .or_insert((0, Binding::literal(Vec::new())));
            entry.0 += 1;
            entry.1 = if entry.0 == 1 {
                value
            } else {
                std::mem::replace(&mut entry.1, Binding::Unreadable).merge(value)
            };
        };
        // `set` or `shift` run as a command (not `gh alias set`) moves the positional parameters.
        let mut sets_positionals = false;
        // The names spelled in the words of a program that sets no name in this shell, each a
        // place the text scan below counts that sets nothing (round 3).
        let mut inert: HashMap<String, usize> = HashMap::new();
        // A name the shell takes from a value (`printf -v "$n"`, `declare "$n=…"`): any name.
        let mut sets_a_built_name = false;
        // The names handed to a program's environment (`env x=…`), not set here.
        let mut handed: HashSet<String> = HashSet::new();
        for reading in readings {
            let spelled: Vec<&str> = (0..reading.own.len())
                .map(|k| {
                    reading
                        .own_source
                        .get(k)
                        .filter(|s| !s.is_empty())
                        .map_or(reading.own[k].as_str(), String::as_str)
                })
                .collect();
            let mut at = 0;
            while let Some((name, value)) = spelled.get(at).and_then(|w| assignment(w)) {
                record(name, value);
                at += 1;
            }
            let prog = reading
                .own
                .get(at)
                .map(|p| super::base_lower(p))
                .unwrap_or_default();
            let run = if matches!(prog.as_str(), "builtin" | "command") {
                reading.own.get(at + 1).map(|p| super::base_lower(p))
            } else {
                Some(prog.clone())
            };
            sets_positionals |= matches!(run.as_deref(), Some("set" | "shift"));
            // The program past redirections, keywords and assignments.
            let (kept, coproc) = command_words(reading);
            if let Some(p) = kept.iter().position(|&k| assignment(spelled[k]).is_none()) {
                let kept = &kept[p..];
                let words: Vec<String> = kept.iter().map(|&k| reading.own[k].clone()).collect();
                let inv = crate::shellwrap::split_env_chdir_exact(&words);
                let offset = words.len() - inv.argv.len().min(words.len());
                let argv: Vec<&str> = kept[offset..].iter().map(|&k| spelled[k]).collect();
                // A builtin is named as it is spelled: `Read` is a program of its own.
                sets_a_built_name |= sets_a_name_from_a_value(&inv.prog, &argv);
                let run = super::base_lower(&reading.own[kept[0]]);
                if !coproc && sets_nothing_here(&run, Some(spelled[kept[0]])) {
                    for &k in kept {
                        // Only a word the lexer measured is the text the scan below reads.
                        if reading.own_source.get(k).is_none_or(String::is_empty) {
                            continue;
                        }
                        names_it_may_set(&outside_expansions(spelled[k]), &mut inert);
                        // `env x=…` and `make CC=…` hand the name to what the program runs.
                        if let Some((name, _)) = spelled[k].split_once('=')
                            && is_name(name)
                        {
                            handed.insert(name.to_owned());
                        }
                    }
                }
            }
            if DECLARERS.contains(&prog.as_str()) {
                // An array, a nameref or an integer holds what the floor doesn't read as a value.
                let mut flagged = false;
                for word in spelled.iter().skip(at + 1) {
                    if word.starts_with(['-', '+']) {
                        flagged |= word[1..].contains(['a', 'A', 'n', 'i']);
                        continue;
                    }
                    if let Some((name, value)) = assignment(word) {
                        record(name, if flagged { None } else { value });
                    }
                }
            } else if matches!(prog.as_str(), "for" | "select")
                && let Some(name) = reading.own.get(at + 1).filter(|n| is_name(n))
            {
                // `for x in a b c`: each word a value; with no `in`, the positional parameters.
                let value = if reading.own.get(at + 2).is_some_and(|w| w == "in") {
                    spelled
                        .iter()
                        .skip(at + 3)
                        .take_while(|w| !matches!(**w, ";" | "do" | "\n"))
                        .map(|w| literal_value(w).filter(|v| !v.contains(GLOB)))
                        .try_fold(Vec::new(), |mut all, v| {
                            all.push(v?);
                            Some(all)
                        })
                        .map(Binding::literal)
                } else {
                    None
                };
                record(name, value);
            }
        }
        let mut every: HashMap<String, usize> = HashMap::new();
        names_it_may_set(text, &mut every);
        for decoded in ansi_c_strings(text) {
            names_it_may_set(&decoded, &mut every);
        }
        // A word of a program that sets no name (`make CC=$CC`, `cargo test $test`, `docker
        // build --tag $tag`) is no place the name is set, unless the line defines a function or
        // an alias that may be that program, or the name is also spelled in a substitution's or
        // a process substitution's text, whose output may be a name another program sets.
        let mut spelled = every.clone();
        let stand_ins =
            every.contains_key("alias") || every.contains_key("function") || text.contains("()");
        if !stand_ins {
            let fed = names_inside_expansions(text);
            for (name, n) in &inert {
                if fed.contains_key(name) {
                    continue;
                }
                if let Some(count) = spelled.get_mut(name) {
                    *count = count.saturating_sub(*n);
                    if *count == 0 {
                        spelled.remove(name);
                    }
                }
            }
        }
        let mut names: HashMap<String, Binding> = read
            .into_iter()
            .map(|(name, (count, binding))| {
                // Spelled more often than assigned: set some other way too.
                let more = spelled.get(&name).is_some_and(|&n| n > count);
                (name, if more { Binding::Unreadable } else { binding })
            })
            .collect();
        for name in spelled.keys() {
            names.entry(name.clone()).or_insert(Binding::Unreadable);
        }
        let ifs = names.contains_key("IFS");
        if ifs {
            // Where the line sets `IFS`, no value splits where the floor would split it.
            for binding in names.values_mut() {
                if matches!(binding, Binding::Literal(_)) {
                    *binding = Binding::Unreadable;
                }
            }
        }
        Self {
            moves: MOVERS.iter().any(|m| every.contains_key(*m)),
            positional: sets_positionals
                || ["function", "c", "xargs", "parallel"]
                    .iter()
                    .any(|m| every.contains_key(*m))
                || text.contains("()"),
            names,
            ifs,
            any: sets_a_built_name,
            handed,
            outer: None,
        }
    }

    /// These bindings, read within those of the line around them: a name both set is merged
    /// here, once, so a read of it merges nothing.
    fn within(mut self, outer: Rc<Self>) -> Self {
        for (name, own) in &mut self.names {
            if let Some(around) = outer.set_to(name) {
                *own = around.merge(std::mem::replace(own, Binding::Unreadable));
            }
        }
        Self {
            ifs: self.ifs || outer.ifs,
            moves: self.moves || outer.moves,
            positional: self.positional || outer.positional,
            any: self.any || outer.any,
            outer: Some(outer),
            ..self
        }
    }

    /// What this line and the lines around it set `name` to, as one binding.
    fn set_to(&self, name: &str) -> Option<Binding> {
        match self.names.get(name) {
            Some(own) => Some(own.clone()),
            None => self.outer.as_ref().and_then(|o| o.set_to(name)),
        }
    }

    /// Whether a line around this one hands `name` to the commands it runs.
    fn handed_down(&self, name: &str) -> bool {
        self.outer
            .as_ref()
            .is_some_and(|o| o.handed.contains(name) || o.handed_down(name))
    }

    /// What `name` holds where the line sets it, or `None` where it is the environment's.
    fn of_name(&self, name: &str) -> Option<Binding> {
        if self.any
            || SET_BY_THE_SHELL.contains(&name)
            || (self.moves && SET_BY_A_MOVE.contains(&name))
        {
            return Some(Binding::Unreadable);
        }
        let Some(binding) = self.set_to(name) else {
            return self.handed_down(name).then_some(Binding::Unreadable);
        };
        Some(match binding {
            Binding::Literal(_) if self.ifs => Binding::Unreadable,
            binding => binding,
        })
    }
}

std::thread_local! {
    /// The names the line being read sets, with every line around it ([`Level`]).
    static BINDINGS: std::cell::RefCell<Option<Rc<Bindings>>> =
        const { std::cell::RefCell::new(None) };
}

/// Whether a level's [`Bindings`] are being read ([`Level`]), or every number is filled in
/// ([`fills_every_number`]): what a reading of a whole line on its own takes in from none.
pub(super) fn a_level_is_read() -> bool {
    BINDINGS.with_borrow(Option::is_some) || fills_every_number()
}

/// **The line read at this level, with the lines around it, sets [`Bindings`]** while this
/// lives: a script handed to a shell or a fed line is read with what the line it stands in
/// sets, and what it sets itself (`bash -c $'\x78=…; $\x78'`).
pub(super) struct Level {
    outer: Option<Rc<Bindings>>,
}

impl Level {
    /// The level of `text`. `readings`, when given, are the segments of
    /// [`crate::heredoc::lines_a_shell_runs`] of `text`, already made by the caller.
    pub(super) fn on(text: &str, readings: Option<&[crate::shellseg::Reading]>) -> Self {
        let own = match readings {
            Some(readings) => Bindings::read(text, readings),
            None => Bindings::of(text),
        };
        let outer = BINDINGS.with(|b| b.borrow().clone());
        let now = match &outer {
            Some(outer) => own.within(Rc::clone(outer)),
            None => own,
        };
        BINDINGS.with(|b| b.replace(Some(Rc::new(now))));
        Self { outer }
    }
}

impl Drop for Level {
    fn drop(&mut self) {
        BINDINGS.with(|b| b.replace(self.outer.take()));
    }
}

/// The names the line being read sets: those of the innermost [`Level`], or of no line.
fn bindings() -> Rc<Bindings> {
    BINDINGS.with(|b| b.borrow().clone()).unwrap_or_default()
}

/// The names whose value a shell runs or expands before a command or a prompt it prints:
/// bash's and zsh's prompts and trace prefix, and bash's `PROMPT_COMMAND` (#8595).
pub(super) const PROMPTS: [&str; 16] = [
    "PS0",
    "PS1",
    "PS2",
    "PS3",
    "PS4",
    "PROMPT_COMMAND",
    "PROMPT",
    "PROMPT2",
    "PROMPT3",
    "PROMPT4",
    "RPROMPT",
    "RPROMPT2",
    "RPS1",
    "RPS2",
    "SPROMPT",
    "POSTEDIT",
];

/// **A prompt the line being read sets in a way the floor can't read** (round 3): by `printf
/// -v`, `read`, a nameref, a name spelled with quotes, or a name it takes from a value.
pub(super) fn a_prompt_set_unreadably() -> Option<&'static str> {
    let bindings = bindings();
    PROMPTS
        .into_iter()
        .find(|name| matches!(bindings.of_name(name), Some(Binding::Unreadable)))
}

/// Builtins and keywords that may set a name in the shell that runs them, or run a text there
/// that may, or that are no program at all: a word of any other program sets no name here
/// ([`sets_nothing_here`]).
const MAY_SET_A_NAME: [&str; 61] = [
    "read",
    "readarray",
    "mapfile",
    "printf",
    "print",
    "declare",
    "typeset",
    "local",
    "export",
    "readonly",
    "integer",
    "float",
    "private",
    "let",
    "eval",
    "trap",
    "source",
    ".",
    "for",
    "select",
    "case",
    "coproc",
    "vared",
    "zparseopts",
    "getopts",
    "getln",
    "wait",
    "set",
    "shift",
    "builtin",
    "command",
    "exec",
    "time",
    "noglob",
    "nocorrect",
    "-",
    "alias",
    "unalias",
    "function",
    "zle",
    "zstyle",
    "zformat",
    "zregexparse",
    "zmodload",
    "enable",
    "fc",
    "r",
    "hash",
    "bindkey",
    "sched",
    "emulate",
    "autoload",
    "functions",
    "repeat",
    "if",
    "while",
    "until",
    "[[",
    "((",
    "{",
    "(",
];

/// Whether a segment whose program is `prog` (lowercased base name), spelled `word`, sets no
/// name in this shell: a literal program word that is no builtin or keyword that may, and no
/// shell. A program the shell runs as its own process never sets a name of the shell that runs
/// it.
fn sets_nothing_here(prog: &str, word: Option<&str>) -> bool {
    word.and_then(literal_value).is_some_and(|w| !w.is_empty())
        && !prog.is_empty()
        && !MAY_SET_A_NAME.contains(&prog)
        && !crate::shellwrap::SHELL_KEYWORDS.contains(&prog)
        && !runs_a_script(prog)
}

/// Whether a segment whose program is `prog` sets a name it takes from a value: the name word
/// of `printf -v`, `read`, `mapfile`, `getopts`, `vared` or a declarer, or a nameref's target,
/// is filled in by the shell. `words` are the segment's from its program on, as spelled.
fn sets_a_name_from_a_value(prog: &str, words: &[&str]) -> bool {
    let built = |w: &str| w.contains(['$', '`']);
    let args = words.get(1..).unwrap_or_default();
    match prog {
        "printf" | "print" => args.iter().enumerate().any(|(k, w)| {
            // `-v name`, `-vname`, or a bundle ending in `v`.
            (w.starts_with('-') && w.contains('v'))
                && (built(w) || (w.ends_with('v') && args.get(k + 1).is_some_and(|n| built(n))))
        }),
        "read" | "readarray" | "mapfile" | "getopts" | "vared" => {
            // Every operand is a name, and so is `read -a`'s; the other options' values, and a
            // redirection's target, are not. Each option is read by the builtin's own table:
            // one the table doesn't name leaves the line unreadable.
            let (bare, valued): (&str, &str) = match prog {
                "read" => ("rse", "adinNptu"),
                "readarray" | "mapfile" => ("t", "dnOsuCc"),
                _ => ("", ""),
            };
            let mut k = 0;
            let mut options = true;
            while let Some(w) = args.get(k) {
                k += 1;
                if REDIRECTIONS.contains(w) {
                    k += 1;
                    continue;
                }
                if options && *w == "--" {
                    options = false;
                    continue;
                }
                if options && w.starts_with('-') && w.len() > 1 {
                    if built(w) {
                        return true;
                    }
                    for (at, letter) in w.char_indices().skip(1) {
                        if bare.contains(letter) {
                            continue;
                        }
                        if !valued.contains(letter) {
                            return true;
                        }
                        // The value is the rest of the word, or the next word.
                        let rest = &w[at + letter.len_utf8()..];
                        let value = if rest.is_empty() {
                            k += 1;
                            args.get(k - 1).copied()
                        } else {
                            Some(rest)
                        };
                        if letter == 'a' && prog == "read" && value.is_none_or(built) {
                            return true;
                        }
                        break;
                    }
                    continue;
                }
                // The first operand ends the options.
                options = false;
                if built(w) {
                    return true;
                }
            }
            false
        }
        _ if DECLARERS.contains(&prog) => {
            let nameref = args
                .iter()
                .any(|w| w.starts_with(['-', '+']) && w[1..].contains('n'));
            args.iter().any(|w| {
                let name = w.split_once('=').map_or(*w, |(name, _)| name);
                built(name) || (nameref && built(w))
            })
        }
        _ => false,
    }
}

/// The redirection operators, each followed by its target.
const REDIRECTIONS: [&str; 12] = [
    "<", ">", ">>", "<<<", "<<", "<<-", "<>", ">|", "&>", "&>>", ">&", "<&",
];

/// Characters the shell expands a word by as a pattern.
const GLOB: [char; 3] = ['*', '?', '['];

/// Whether `word` is a shell variable's name.
fn is_name(word: &str) -> bool {
    word.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && word.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// **The name and what `word`, as the source spells it, assigns it**: `name=value`, its value
/// read as a literal where it is one, a branch's name where a substitution prints one, `None`
/// for any other. `name+=…`, `name[…]=…` and `name=(…)` assign what the floor doesn't read.
fn assignment(word: &str) -> Option<(&str, Option<Binding>)> {
    let eq = word.find('=')?;
    let (name, value) = (&word[..eq], &word[eq + 1..]);
    if let Some(name) = name.strip_suffix('+').or_else(|| {
        name.find('[')
            .filter(|_| name.ends_with(']'))
            .map(|at| &name[..at])
    }) {
        return is_name(name).then_some((name, None));
    }
    if !is_name(name) {
        return None;
    }
    let value = if prints_a_branch(value) {
        Some(Binding::Ref)
    } else {
        literal_value(value).map(|v| Binding::literal(vec![v]))
    };
    Some((name, value))
}

/// Whether a word, as spelled, is a substitution that prints the branch checked out, which is
/// never an option (git refuses a branch named with a leading `-`).
fn prints_a_branch(spelled: &str) -> bool {
    let spelled = spelled
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(spelled);
    let Some(body) = spelled.strip_prefix("$(").and_then(|s| s.strip_suffix(')')) else {
        return false;
    };
    let words: Vec<&str> = body.split_whitespace().collect();
    matches!(
        words[..],
        ["git", "branch", "--show-current"]
            | ["git", "rev-parse", "--abbrev-ref", "HEAD"]
            | ["git", "symbolic-ref", "--short", "HEAD"]
    )
}

/// **The text a word, as the source spells it, gives where it is a literal**: quotes removed,
/// `None` where the shell expands any of it (`$`, a backtick, a backslash, a glob, a brace, a
/// tilde) or a quote is left open.
pub(super) fn literal_value(spelled: &str) -> Option<String> {
    let mut out = String::with_capacity(spelled.len());
    let mut quote: Option<char> = None;
    for c in spelled.chars() {
        match (quote, c) {
            (Some('\''), '\'') | (Some('"'), '"') => quote = None,
            (Some('"'), '$' | '`' | '\\') => return None,
            (Some(_), c) => out.push(c),
            (None, '\'' | '"') => quote = Some(c),
            (
                None,
                '$' | '`' | '\\' | '*' | '?' | '[' | '{' | '}' | '~' | '(' | ')' | '<' | '>' | '!'
                | ';' | '&' | '|',
            ) => return None,
            (None, c) => out.push(c),
        }
    }
    quote.is_none().then_some(out)
}

/// **Every name `text` spells outside an expansion that reads it**, counted, to `seen`: `x=`,
/// `read x`, `for x in`, `${x:=…}`, `$((x=1))`, a name split by quotes (`a''b`) or a line
/// continuation, and the name glued to an option that takes one in a bundle (`printf -vx`,
/// `read -rax`, zsh's `read -A`). A name read with `$`, `${`, `${!` or `${#` is not one, nor one
/// in a path (`./b.sh`) or after a dot.
fn names_it_may_set(text: &str, seen: &mut HashMap<String, usize>) {
    let bytes = text.as_bytes();
    let ident = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let mut i = 0;
    while i < bytes.len() {
        if !ident(bytes[i]) {
            i += 1;
            continue;
        }
        let at = i;
        let mut name = String::new();
        // Quotes and a backslash (with a newline after it, or not) are stepped through as the
        // shell removes them.
        while i < bytes.len() {
            match bytes[i] {
                b if ident(b) => {
                    name.push(b as char);
                    i += 1;
                }
                b'\'' | b'"' | b'\\'
                    if bytes
                        .get(i + 1)
                        .is_some_and(|&n| ident(n) || matches!(n, b'\'' | b'"' | b'\n')) =>
                {
                    i += 1;
                }
                b'\n' if i > at && bytes[i - 1] == b'\\' => i += 1,
                _ => break,
            }
        }
        let before = &bytes[..at];
        let after = &bytes[i..];
        let read = before.ends_with(b"$")
            || before.ends_with(b"${!")
            || before.ends_with(b"${#")
            || (before.ends_with(b"${")
                && !(after.starts_with(b"=")
                    || after.starts_with(b":=")
                    || after.starts_with(b"::=")));
        if read || before.ends_with(b"/") || before.ends_with(b".") {
            continue;
        }
        // A bundle of options may end in the name `-v`, `-a` or `-A` takes.
        if before.ends_with(b"-") && !before.ends_with(b"--") {
            for option in ['v', 'a', 'A'] {
                if let Some(at) = name.find(option)
                    && at + 1 < name.len()
                {
                    *seen.entry(name[at + 1..].to_owned()).or_default() += 1;
                }
            }
        }
        *seen.entry(name).or_default() += 1;
    }
}

/// `word`, as spelled, with each expansion in it a blank: the text of it the shell takes as
/// written.
fn outside_expansions(word: &str) -> String {
    if word.starts_with(['<', '>']) && word[1..].starts_with('(') {
        return String::new();
    }
    let mut out = String::with_capacity(word.len());
    let mut from = 0;
    for e in expansions(word) {
        out.push_str(&word[from..e.start]);
        out.push(' ');
        from = e.end;
    }
    out.push_str(&word[from..]);
    out
}

/// Every name [`names_it_may_set`] finds inside an expansion or a substitution of `text`
/// (`${…}`, `$(…)`, a backtick, `<(…)`, `>(…)`), in one pass: the text outside them is blanked
/// and the rest read as [`names_it_may_set`] reads the whole. Quotes are not read, and any
/// bracket inside one is counted, so the set holds at least every such name.
fn names_inside_expansions(text: &str) -> HashMap<String, usize> {
    let mut inside = String::with_capacity(text.len());
    let mut depth = 0usize;
    let mut backtick = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let opens = matches!(c, '$' | '<' | '>') && matches!(chars.peek(), Some('(' | '{'));
        if opens {
            depth += 1;
            inside.push(c);
            inside.extend(chars.next());
            continue;
        }
        match c {
            '(' | '{' if depth > 0 => depth += 1,
            ')' | '}' if depth > 0 => depth -= 1,
            '`' => backtick = !backtick,
            _ => {}
        }
        inside.push(if depth > 0 || backtick || c == '`' {
            c
        } else {
            ' '
        });
    }
    let mut names = HashMap::new();
    names_it_may_set(&inside, &mut names);
    names
}

/// The texts of the `$'…'` strings in `text`, decoded: what a name spelled with escapes
/// (`$'\x78'`) names.
fn ansi_c_strings(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find("$'") {
        let body = &rest[at + 2..];
        let mut decoded = String::new();
        let mut chars = body.char_indices().peekable();
        let mut end = body.len();
        while let Some((k, c)) = chars.next() {
            match c {
                '\'' => {
                    end = k + 1;
                    break;
                }
                '\\' => {
                    let Some((_, e)) = chars.next() else { break };
                    let mut number = |radix: u32, most: usize, first: Option<char>| {
                        let mut digits: String = first.into_iter().collect();
                        while digits.len() < most
                            && let Some(&(_, d)) = chars.peek()
                            && d.is_digit(radix)
                        {
                            digits.push(d);
                            chars.next();
                        }
                        u32::from_str_radix(&digits, radix)
                            .ok()
                            .and_then(char::from_u32)
                    };
                    let c = match e {
                        'x' => number(16, 2, None),
                        '0'..='7' => number(8, 3, Some(e)),
                        'n' => Some('\n'),
                        't' => Some('\t'),
                        other => Some(other),
                    };
                    decoded.extend(c);
                }
                c => decoded.push(c),
            }
        }
        out.push(decoded);
        rest = &body[end.min(body.len())..];
    }
    out
}

/// What an expansion stands for.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Kind {
    /// `$name`, `${name…}`, zsh's `$=name`, `${(z)name}`.
    Name(String),
    /// A positional parameter (`$1`, `${10}`), `$@`, `$*`.
    Positional,
    /// A form whose name the reader does not take as written: `${!v}`.
    Unread,
    /// A command substitution, `$(…)` or a backtick, with its body.
    Substitution(String),
    /// A number or flags: `${#v}`, `$#`, `$?`, `$$`, `$!`, `$-`, arithmetic.
    Number,
}

/// One expansion in a word as the source spells it.
#[derive(Clone, Debug)]
struct Expansion {
    /// Where it starts and ends in the word, in bytes.
    start: usize,
    end: usize,
    kind: Kind,
    /// The shell splits what it gives into words: it stands outside double quotes, or is an
    /// array's every element, `$@`, or a zsh form that splits.
    split: bool,
    /// It stands inside double quotes.
    double: bool,
    /// An operator follows the name (`${v#?}`, `${v:-w}`), so its value is not the name's.
    operator: bool,
    /// The words it may give instead of the name's value, as spelled (`${v:-w}`, `${v/p/w}`).
    nested: Option<String>,
}

/// **The expansions in a word, as the source spells it**, each with whether the shell splits
/// it. Single-quoted text and `$'…'` are data; a backslash escapes the next character.
fn expansions(spelled: &str) -> Vec<Expansion> {
    let chars: Vec<char> = spelled.chars().collect();
    let mut out = Vec::new();
    let mut double = false;
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '\\' => i += 2,
            '\'' if !double => {
                let ansi = i > 0 && chars[i - 1] == '$';
                i += 1;
                while i < chars.len() && chars[i] != '\'' {
                    i += if ansi && chars[i] == '\\' { 2 } else { 1 };
                }
                i += 1;
            }
            '"' => {
                double = !double;
                i += 1;
            }
            '`' => {
                let end = (i + 1..chars.len())
                    .find(|&k| chars[k] == '`' && chars[k - 1] != '\\')
                    .unwrap_or(chars.len());
                out.push(Expansion {
                    start: i,
                    end: (end + 1).min(chars.len()),
                    kind: Kind::Substitution(chars[i + 1..end].iter().collect()),
                    split: !double,
                    double,
                    operator: false,
                    nested: None,
                });
                i = end + 1;
            }
            '$' => match expansion_at(&chars, i, double) {
                Some(expansion) => {
                    i = expansion.end;
                    out.push(expansion);
                }
                None => i += 1,
            },
            _ => i += 1,
        }
    }
    // Where each character starts, so an expansion is cut from the word without counting the
    // characters before it again (round 3: one count per expansion made a word of many of them
    // quadratic).
    let bytes_at: Vec<usize> = spelled
        .char_indices()
        .map(|(k, _)| k)
        .chain(std::iter::once(spelled.len()))
        .collect();
    for e in &mut out {
        e.start = bytes_at[e.start.min(chars.len())];
        e.end = bytes_at[e.end.min(chars.len())];
    }
    out
}

/// The end of the bracket that `open`, at `at`, opens, quotes not read: one past it.
fn closing(chars: &[char], at: usize, open: char, close: char) -> usize {
    let mut depth = 0usize;
    for (k, &c) in chars.iter().enumerate().skip(at) {
        if c == open {
            depth += 1;
        } else if c == close {
            depth -= 1;
            if depth == 0 {
                return k + 1;
            }
        }
    }
    chars.len()
}

/// The expansion whose `$` stands at `at`, if one does.
fn expansion_at(chars: &[char], at: usize, double: bool) -> Option<Expansion> {
    let ident = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let one = |end: usize, kind: Kind, split: bool| Expansion {
        start: at,
        end,
        kind,
        split,
        double,
        operator: false,
        nested: None,
    };
    let next = *chars.get(at + 1)?;
    Some(match next {
        '{' => {
            let end = closing(chars, at + 1, '{', '}');
            let body: String = chars[at + 2..end.saturating_sub(1).max(at + 2)]
                .iter()
                .collect();
            braced(&body, at, end, double)
        }
        '(' => {
            let end = closing(chars, at + 1, '(', ')');
            if chars.get(at + 2) == Some(&'(') {
                return Some(one(end, Kind::Number, false));
            }
            let body = chars[at + 2..end.saturating_sub(1).max(at + 2)]
                .iter()
                .collect();
            one(end, Kind::Substitution(body), !double)
        }
        '[' => one(closing(chars, at + 1, '[', ']'), Kind::Number, false),
        '@' | '*' => one(at + 2, Kind::Positional, true),
        c if c.is_ascii_digit() => one(at + 2, Kind::Positional, !double),
        '#' | '?' | '$' | '!' | '-' => one(at + 2, Kind::Number, false),
        // zsh's `$=v` splits, `$~v` globs and `$^v` spreads the value.
        '=' | '~' | '^'
            if chars
                .get(at + 2)
                .is_some_and(|&c| c.is_ascii_alphabetic() || c == '_') =>
        {
            let end = (at + 2..chars.len())
                .find(|&k| !ident(chars[k]))
                .unwrap_or(chars.len());
            let name = chars[at + 2..end].iter().collect();
            one(end, Kind::Name(name), !double || next == '=')
        }
        c if c.is_ascii_alphabetic() || c == '_' => {
            let end = (at + 1..chars.len())
                .find(|&k| !ident(chars[k]))
                .unwrap_or(chars.len());
            let name = chars[at + 1..end].iter().collect();
            one(end, Kind::Name(name), !double)
        }
        _ => return None,
    })
}

/// The `${…}` with `body` inside, from `start` to `end`.
fn braced(body: &str, start: usize, end: usize, double: bool) -> Expansion {
    let mut expansion = Expansion {
        start,
        end,
        kind: Kind::Unread,
        split: !double,
        double,
        operator: false,
        nested: None,
    };
    let mut rest = body;
    // zsh's flags (`${(z)v}`, `${(s: :)v}`) and `${=v}` split the value, quoted or not.
    if let Some(flags) = rest.strip_prefix('(') {
        let close = flags.find(')').unwrap_or(flags.len());
        rest = flags.get(close + 1..).unwrap_or("");
        expansion.split = true;
    }
    if let Some(r) = rest.strip_prefix(['=', '~', '^']) {
        expansion.split |= rest.starts_with('=');
        rest = r;
    }
    if rest.starts_with('#') && rest.len() > 1 || rest == "#" {
        expansion.kind = Kind::Number;
        expansion.split = false;
        return expansion;
    }
    if rest.starts_with('!') {
        // `${!v}` names a variable by its value, `${!}` is a process id.
        expansion.kind = if rest == "!" {
            Kind::Number
        } else {
            Kind::Unread
        };
        return expansion;
    }
    let name_len = if rest.starts_with(|c: char| c.is_ascii_digit()) {
        expansion.kind = Kind::Positional;
        rest.chars().take_while(char::is_ascii_digit).count()
    } else if rest.starts_with(['@', '*']) {
        expansion.kind = Kind::Positional;
        expansion.split = true;
        1
    } else if rest.starts_with(['?', '$', '-']) {
        expansion.kind = Kind::Number;
        expansion.split = false;
        1
    } else {
        let len = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .count();
        if len == 0 {
            return expansion;
        }
        expansion.kind = Kind::Name(rest[..len].to_owned());
        len
    };
    let mut after = &rest[name_len..];
    if after.starts_with('[') {
        let close = after.find(']').map_or(after.len(), |k| k + 1);
        if matches!(&after[..close], "[@]" | "[*]") {
            expansion.split = true;
        }
        after = &after[close..];
    }
    expansion.operator = !after.is_empty();
    expansion.nested = nested_word(after).map(str::to_owned);
    expansion
}

/// The word an operator may give instead of the value: `:-w`, `-w`, `:+w`, `+w`, `:=w`, `=w`,
/// `::=w`, and the replacement of `/p/w`, `//p/w`, `/#p/w`, `/%p/w`.
fn nested_word(after: &str) -> Option<&str> {
    for op in ["::=", ":-", ":+", ":=", "-", "+", "="] {
        if let Some(word) = after.strip_prefix(op) {
            return Some(word);
        }
    }
    let pattern = after.strip_prefix('/')?;
    let pattern = pattern.strip_prefix(['/', '#', '%']).unwrap_or(pattern);
    let mut escaped = false;
    for (k, c) in pattern.char_indices() {
        match c {
            '\\' if !escaped => escaped = true,
            '/' if !escaped => return Some(&pattern[k + 1..]),
            _ => escaped = false,
        }
    }
    None
}

/// What a segment's words, read with the values the line sets, ask of the floor
/// ([`check_segment`]).
#[derive(Debug, Default)]
pub(super) struct Checked {
    /// Why the segment is held: a word the shell splits from a value the floor can't read.
    pub hold: Option<String>,
    /// The segment again with each value it may hold filled in, each to be read as a line.
    pub readings: Vec<String>,
}

/// How many readings of one segment, every value filled in, the floor reads before it holds it.
const MOST_READINGS: usize = 64;

/// How many bytes the readings of one segment's words may come to, beyond four times the
/// segment, before the floor holds it: a value filled in again and again grows with the square
/// of the line, which no ordinary line does (round 3).
const MOST_FILLED_BYTES: usize = 64 * 1024;

/// Programs that never run a word they are handed, so a word split from a value the floor
/// can't read is only ever an operand to them: the floor's own list of such names, a test, a
/// change of directory and a formatter.
fn never_runs_its_words(base: &str) -> bool {
    super::exact::never_runs_by_name(base)
        || matches!(
            base,
            "test" | "[" | "cd" | "rustfmt" | "for" | "select" | "case"
        )
}

/// **A segment read with the values the line sets** (#7750, #7751), from its words without
/// redirections and each as the source spells it (`""` where nothing measured one).
///
/// A word the shell splits from a value the floor can't read (a substitution, `read`, a name
/// set by the shell, a positional parameter the line hands in) is held as the program or a
/// program's word, unless that program is one that never runs its words. A value the line sets
/// to a literal is filled in, and each reading of the segment that gives is handed back to be
/// read as a line: as the program, `x='gh pr merge 5'; $x` is a merge and `CMD="cargo test";
/// $CMD` is not. A word inside an expansion (`${nosuch:-$x}`, `${USER:+eval}`) and an
/// expansion of the environment that may be empty (`$nosuch eval "$x"`) are filled in each way
/// the shell may fill them in too. In a `git push`, a quoted value the floor can't read that
/// the word starts with may be a whole push option, and is held; a branch's name is not.
/// A number in a `gh api` or `glab api` call is not filled in, so a line of references
/// (`"…/pulls/$(echo 5)"`) is read once and not again with each written out. Only there: no word
/// of an API call is run as code, so its digits cannot join text read again as one (`eval
/// "\$$n"`, `bash -c`, `git -c alias.x$n=…`), and a list of the programs that do run their
/// words could not be shown whole.
pub(super) fn check_segment(words: &[String], spelled: &[String]) -> Checked {
    let bindings = bindings();
    let source: Vec<&str> = words
        .iter()
        .enumerate()
        .map(|(k, w)| {
            spelled
                .get(k)
                .filter(|s| !s.is_empty())
                .map_or(w.as_str(), String::as_str)
        })
        .collect();
    let found: Vec<Vec<Expansion>> = source.iter().map(|w| expansions(w)).collect();
    let mut checked = Checked::default();
    // Only a line that fills a word in is read again.
    if found.iter().all(Vec::is_empty) {
        return checked;
    }
    // The keywords before a command (`do`, `then`, `!`, `{`) are not its program.
    let Some(program) = source.iter().position(|w| {
        assignment(w).is_none()
            && !matches!(
                *w,
                "do" | "then"
                    | "else"
                    | "elif"
                    | "if"
                    | "while"
                    | "until"
                    | "!"
                    | "{"
                    | "("
                    | "time"
            )
    }) else {
        return checked;
    };
    // The program is certain only where its word is a literal: a word before it that may be
    // empty leaves any later word the program (`$nosuch eval …`, `"" $x`).
    let certain = found[program].is_empty() && !matches!(source[program], "\"\"" | "''");
    let base = super::base_lower(&words[program]);
    let trusted = certain && never_runs_its_words(&base);
    // A push behind a wrapper (`env git push`, `xcrun git push`) is a push too (round 3).
    let push = (certain && runs_git(&words[program..]))
        .then(|| words.iter().position(|w| w == "push"))
        .flatten();
    // A line that may change what a name runs may set any value the program is filled in from.
    let plants = super::the_line_may_plant_a_program();
    let binding = |kind: &Kind| -> Option<Binding> {
        match kind {
            Kind::Name(name) => bindings.of_name(name),
            Kind::Positional => bindings.positional.then_some(Binding::Unreadable),
            Kind::Unread => Some(Binding::Unreadable),
            Kind::Substitution(body) => {
                if prints_a_branch(&format!("$({body})")) {
                    Some(Binding::Ref)
                } else {
                    literal_print(body).map(|text| Binding::literal(vec![text]))
                }
            }
            Kind::Number => None,
        }
    };
    // A forge CLI whose command is written out before word `k` (`gh run view $id`, `git log
    // $range`): the exact reading of #8592 reads the words after it. Not `api`, a push or an
    // alias, whose later words may still say what they do.
    let spelled_out = |k: usize| {
        let needed = match base.as_str() {
            "gh" | "glab" => 2,
            "git" => 1,
            _ => return false,
        };
        let between = program + 1..k;
        let words = &source[between.clone()];
        certain
            && found[between].iter().all(Vec::is_empty)
            && words.iter().filter(|w| !w.starts_with('-')).count() >= needed
            && !words
                .iter()
                .any(|w| matches!(*w, "api" | "push" | "alias" | "extension"))
    };
    // What each expansion is bound to, worked out once for the hold and the readings both: a
    // substitution's body is lexed once, however many readings it is read in.
    let bound_to: Vec<Vec<Option<Binding>>> = found
        .iter()
        .map(|expansions| expansions.iter().map(|e| binding(&e.kind)).collect())
        .collect();
    let mut blank: HashMap<*const Vec<String>, bool> = HashMap::new();
    for (k, expansions) in found.iter().enumerate().skip(program) {
        for (e, bound) in expansions.iter().zip(&bound_to[k]) {
            let bound = bound.clone().or_else(|| {
                (plants && k == program && matches!(e.kind, Kind::Name(_)))
                    .then_some(Binding::Unreadable)
            });
            let held = match &bound {
                // The words `"$@"` hands on are the caller's, which the floor reads as a line.
                Some(Binding::Unreadable)
                    if e.split && !(e.double && e.kind == Kind::Positional && k > program) =>
                {
                    !(k > program && (trusted || spelled_out(k)))
                }
                // A literal value is filled in and the readings read exactly (`cargo test $ARGS`
                // is `cargo test --lib -p purlis-core`, `xcrun $x` is `xcrun gh pr merge 5`), but
                // an operator on it gives a value the floor does not work out: split, it may be
                // several words of a command.
                Some(Binding::Literal(values))
                    if e.split && e.operator && !(k > program && trusted) =>
                {
                    // Each list of values is looked through once, however often it is read.
                    *blank
                        .entry(Rc::as_ptr(values))
                        .or_insert_with(|| values.iter().any(|v| v.contains(char::is_whitespace)))
                }
                _ => false,
            };
            // In a push, a value the floor can't read (a command's output among them) may be a
            // push option: split, anywhere in its word; quoted, where the word may be an option,
            // nothing but quotes, other values and a `-` written before it (`"$nosuch$o"`).
            let unread = matches!(bound, Some(Binding::Unreadable))
                || (matches!(e.kind, Kind::Substitution(_)) && bound.is_none());
            let held = held
                || (push.is_some_and(|at| k > at)
                    && unread
                    && (e.split || may_be_an_option(source[k], e.start, &found[k])));
            if held {
                checked.hold = Some(format!(
                    "A word here is filled in from {}, a value this line sets in a way purlis \
                     can't read, and the shell may split it into a command's words, so purlis \
                     can't read which command this is.",
                    describe(&e.kind)
                ));
                return checked;
            }
        }
    }
    // The words up to the first literal one from the program on may each be the program: only
    // there does a word an operator gives, or nothing, read differently from the word as written.
    let lead = (program..source.len())
        .find(|&k| found[k].is_empty())
        .unwrap_or(source.len());
    // The words of a `gh api` or `glab api` call are an endpoint, fields and headers, none run
    // as code: digits there may join the text beside them (`"\$$n"`, `-f k$n=v`) and still
    // pick no more than a number does. Only where the program is written out, nothing on the
    // line may plant another `gh`, and no `IFS` may split a number's digits off.
    let an_api_call = certain
        && !fills_every_number()
        && !plants
        && !bindings.ifs
        && matches!(base.as_str(), "gh" | "glab")
        && source.get(program + 1) == Some(&"api");
    // Each word's readings, every expansion in it filled in each way it may be, built left to
    // right so each reading grows by what is appended to it and no more: the cost is the size of
    // the readings, which is bounded too.
    let most_bytes = MOST_FILLED_BYTES.max(4 * source.iter().map(|w| w.len()).sum::<usize>());
    let mut bytes = 0usize;
    let mut per_word: Vec<Vec<String>> = Vec::with_capacity(source.len());
    let mut total = 1usize;
    for (k, expansions) in found.iter().enumerate() {
        let word = source[k];
        let mut readings = vec![String::new()];
        let mut from = 0;
        for (e, bound) in expansions.iter().zip(&bound_to[k]) {
            // A number in an API call's words reads as written does: a reference
            // (`"…/pulls/$(echo 5)"`) is not a reason to read the segment again.
            if an_api_call && k > lead && is_a_number(e, bound.as_ref()) {
                continue;
            }
            let alone = expansions.len() == 1 && whole(word, e);
            let choices = choices(e, bound.clone(), alone, k <= lead, &word[e.start..e.end]);
            if choices.is_empty() {
                continue;
            }
            let gap = &word[from..e.start];
            readings = if let [only] = &choices[..] {
                for r in &mut readings {
                    r.push_str(gap);
                    r.push_str(only);
                }
                readings
            } else {
                readings
                    .iter()
                    .flat_map(|r| choices.iter().map(move |c| format!("{r}{gap}{c}")))
                    .collect()
            };
            from = e.end;
            // At most [`MOST_READINGS`] readings, so their size is counted at a fixed cost.
            if readings.len() > MOST_READINGS
                || bytes + readings.iter().map(String::len).sum::<usize>() > most_bytes
            {
                break;
            }
        }
        for r in &mut readings {
            r.push_str(&word[from..]);
        }
        bytes += readings.iter().map(String::len).sum::<usize>();
        total = total.saturating_mul(readings.len());
        per_word.push(readings);
        if total > MOST_READINGS || bytes > most_bytes {
            break;
        }
    }
    if total > MOST_READINGS || bytes > most_bytes {
        checked.hold = Some(
            "The words here may be filled in in more ways than purlis reads, so purlis can't \
             read which command this is."
                .to_owned(),
        );
        return checked;
    }
    let mut lines = vec![String::new()];
    for readings in &per_word {
        // A word read one way is appended in place, so a long line is not copied per word.
        if let [only] = &readings[..] {
            if !only.is_empty() {
                for line in &mut lines {
                    if !line.is_empty() {
                        line.push(' ');
                    }
                    line.push_str(only);
                }
            }
            continue;
        }
        lines = lines
            .iter()
            .flat_map(|line| {
                readings
                    .iter()
                    .map(move |r| match (line.is_empty(), r.is_empty()) {
                        (_, true) => line.clone(),
                        (true, false) => r.clone(),
                        (false, false) => format!("{line} {r}"),
                    })
            })
            .collect();
    }
    let as_written = source.join(" ");
    lines.retain(|l| *l != as_written);
    lines.dedup();
    checked.readings = lines;
    checked
}

/// Whether the word `word` may be an option where an expansion starts at `start`: the text the
/// shell takes as written before it, `expansions` and quotes out of it, is empty or opens with
/// `-`.
fn may_be_an_option(word: &str, start: usize, expansions: &[Expansion]) -> bool {
    let mut written = String::new();
    let mut from = 0;
    for e in expansions.iter().filter(|e| e.end <= start) {
        written.push_str(&word[from..e.start]);
        from = e.end;
    }
    written.push_str(&word[from.min(start)..start]);
    let written: String = written
        .chars()
        .filter(|c| !matches!(c, '\'' | '"'))
        .collect();
    written.is_empty() || written.starts_with('-')
}

/// The wrappers that run the command after their options and that the floor's wrapper reader
/// does not step over: `xcrun` and `npx`, with the options of theirs that take a value.
pub(super) const RUNNERS: [&str; 2] = ["xcrun", "npx"];
const RUNNER_VALUE_OPTIONS: [&str; 8] = [
    "--sdk",
    "-sdk",
    "--toolchain",
    "-toolchain",
    "-p",
    "--package",
    "-c",
    "--call",
];

/// `words` past each of [`RUNNERS`] in front, with its options: the command it runs.
pub(super) fn past_runners(words: &[String]) -> &[String] {
    let mut rest = words;
    while rest
        .first()
        .is_some_and(|w| RUNNERS.contains(&super::base_lower(w).as_str()))
    {
        let mut i = 1;
        while let Some(w) = rest.get(i) {
            if w == "--" {
                i += 1;
                break;
            }
            if !w.starts_with('-') {
                break;
            }
            i += if RUNNER_VALUE_OPTIONS.contains(&w.as_str()) {
                2
            } else {
                1
            };
        }
        rest = rest.get(i..).unwrap_or_default();
    }
    rest
}

/// Whether `words`, a segment's from its program on, run `git`, past the wrappers in front.
fn runs_git(words: &[String]) -> bool {
    let mut rest = words.to_vec();
    // Each pass takes one kind of wrapper off; a wrapper in front of the other is taken off by
    // the next.
    for _ in 0..4 {
        let inv = crate::shellwrap::split_env_chdir_exact(&rest);
        let past = past_runners(&inv.argv);
        if past.len() == inv.argv.len() {
            return super::base_lower(&inv.prog) == "git";
        }
        rest = past.to_vec();
    }
    false
}

/// Whether `e`, bound to `bound`, gives a number: each value the line may give it is digits
/// alone, with no operator to carve it.
fn is_a_number(e: &Expansion, bound: Option<&Binding>) -> bool {
    matches!(bound, Some(Binding::Literal(values)) if !e.operator
        && values
            .iter()
            .all(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit())))
}

#[cfg(test)]
std::thread_local! {
    /// Set by the differential test, which reads each line with every number filled in too.
    pub(super) static FILL_EVERY_NUMBER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether every number is filled in, as it was before #8740: only ever in a test.
fn fills_every_number() -> bool {
    #[cfg(test)]
    {
        FILL_EVERY_NUMBER.get()
    }
    #[cfg(not(test))]
    {
        false
    }
}

/// Whether `e` is the whole of `word`, unquoted.
fn whole(word: &str, e: &Expansion) -> bool {
    e.start == 0 && e.end == word.len() && !e.double
}

/// What a refusal calls the expansion of `kind`.
fn describe(kind: &Kind) -> String {
    match kind {
        Kind::Name(name) => format!("`${name}`"),
        Kind::Positional => "a positional parameter".to_owned(),
        Kind::Substitution(_) => "a command substitution".to_owned(),
        Kind::Unread | Kind::Number => "an expansion purlis can't read".to_owned(),
    }
}

/// **What an expansion may be filled in with**, as source text, or nothing to fill in: each
/// literal value it may hold (quoted so that it is read as the words the shell makes of it),
/// the word an operator may give in its place, and, unquoted and the whole word, nothing at all;
/// in the last two cases the expansion as written (`original`) too. Past the words that may be
/// the program (`may_lead`), only a nested word that fills in a value of its own is read.
fn choices(
    e: &Expansion,
    binding: Option<Binding>,
    alone: bool,
    may_lead: bool,
    original: &str,
) -> Vec<String> {
    let mut out = Vec::new();
    match binding {
        Some(Binding::Literal(values)) if !e.operator => {
            out.extend(values.iter().map(|v| fill(v, e.split, e.double)));
        }
        _ => {
            let nested = e
                .nested
                .as_deref()
                .filter(|w| may_lead || w.contains(['$', '`']));
            if nested.is_none() && !(may_lead && alone && binding.is_none() && !e.double) {
                return out;
            }
            out.push(String::new());
            if let Some(word) = nested {
                out.push(word.to_owned());
            }
            out.push(original.to_owned());
        }
    }
    out
}

/// A literal value written so that the floor reads it as the words the shell makes of it:
/// inside double quotes, escaped; split, each field single-quoted; otherwise one quoted word.
fn fill(value: &str, split: bool, double: bool) -> String {
    let quote = |w: &str| format!("'{}'", w.replace('\'', "'\\''"));
    if double {
        let mut out = String::with_capacity(value.len());
        for c in value.chars() {
            if matches!(c, '\\' | '"' | '$' | '`') {
                out.push('\\');
            }
            out.push(c);
        }
        out
    } else if split {
        // A blank at either end splits the value from the word around it (`gh$x`, `x=' pr…'`).
        let blank = |c: char| matches!(c, ' ' | '\t' | '\n');
        let fields = value
            .split(blank)
            .filter(|w| !w.is_empty())
            .map(quote)
            .collect::<Vec<_>>()
            .join(" ");
        let before = if value.starts_with(blank) { " " } else { "" };
        let after = if value.ends_with(blank) && !fields.is_empty() {
            " "
        } else {
            ""
        };
        format!("{before}{fields}{after}")
    } else {
        quote(value)
    }
}

/// **The text a substitution's or a producer's body prints, where it is a literal the floor
/// reads**: `echo` of literal words (no `-e`, no escape), or `printf` of one literal format with
/// no conversion and no escape but a closing `\n`. `None` for anything else.
pub(super) fn literal_print(body: &str) -> Option<String> {
    let readings = crate::shellseg::segment_readings(body);
    let [reading] = &readings[..] else {
        return None;
    };
    let spelled: Vec<&str> = (0..reading.own.len())
        .map(|k| {
            reading
                .own_source
                .get(k)
                .filter(|s| !s.is_empty())
                .map_or(reading.own[k].as_str(), String::as_str)
        })
        .collect();
    literal_print_of(&spelled)
}

/// [`literal_print`] of a command's words as spelled.
fn literal_print_of(spelled: &[&str]) -> Option<String> {
    let (prog, args) = spelled.split_first()?;
    let words: Vec<String> = args
        .iter()
        .map(|w| literal_value(w))
        .collect::<Option<_>>()?;
    match *prog {
        "echo" => {
            // Only the words before the first that is not `-n` may be options (`-e`, `-E`).
            let at = words.iter().position(|w| w != "-n").unwrap_or(words.len());
            let rest = &words[at..];
            let option = rest.first().is_some_and(|w| w.starts_with('-'));
            (!option && !rest.iter().any(|w| w.contains('\\'))).then(|| rest.join(" "))
        }
        "printf" => {
            let (format, args) = words.split_first()?;
            // A substitution drops the newlines it ends in, and a script's last newline ends it.
            printed_by(format, args).map(|out| out.trim_end_matches('\n').to_owned())
        }
        _ => None,
    }
}

/// What `printf format args…` prints, for a format with no escape but `\n` and no conversion
/// but `%s` and `%%`: the format is used again while arguments are left, as `printf` uses it
/// (`printf '%s\n' a b` prints two lines). Any other format is one the floor doesn't read.
fn printed_by(format: &str, args: &[String]) -> Option<String> {
    if format.starts_with('-') || format.replace("\\n", "").contains('\\') {
        return None;
    }
    let format = format.replace("\\n", "\n");
    let mut out = String::new();
    let mut args = args.iter();
    loop {
        let mut took = false;
        let mut chars = format.chars();
        while let Some(c) = chars.next() {
            if c != '%' {
                out.push(c);
                continue;
            }
            match chars.next()? {
                '%' => out.push('%'),
                's' => {
                    took = true;
                    out.push_str(args.next().map_or("", String::as_str));
                }
                _ => return None,
            }
        }
        if !took || args.len() == 0 {
            return Some(out);
        }
    }
}

/// What [`Handed::script`] makes of a shell's script.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Script {
    /// The shell reads no script the line hands it, or one the floor already reads.
    Read,
    /// The script's text, a literal the line spells: read it as a line.
    Text(String),
    /// The script comes from where the floor can't read it.
    Unread(&'static str),
}

/// The shells and the builtins that run a script they read from a file or stdin.
fn runs_a_script(base: &str) -> bool {
    matches!(
        base,
        "bash" | "sh" | "zsh" | "dash" | "ksh" | "mksh" | "yash" | "source" | "."
    ) || crate::shellwrap::is_string_shell(base)
}

/// The keywords that may stand before a command's program, which run it (`( bash )`, `if true;
/// then bash; fi`, `! bash`), and the words that close a compound after it.
const OPENERS: [&str; 11] = [
    "(", "{", "!", "if", "then", "else", "elif", "do", "while", "until", "time",
];
const CLOSERS: [&str; 5] = [")", "}", "fi", "done", "esac"];

/// The names whose value is a file a shell runs before its script: bash's `BASH_ENV`, sh's
/// `ENV`, and zsh's `ZDOTDIR`, the directory of its `.zshenv`.
const STARTUP_FILES: [&str; 3] = ["BASH_ENV", "ENV", "ZDOTDIR"];

/// Programs that write files the line may then run: copiers, fetchers, decoders, unpackers,
/// editors in place, and the interpreters, which write whatever their text says. Each is read
/// as writing a file whose name any of its words holds, or, for [`WRITES_ANY_FILE`], any file.
const WRITERS: [&str; 38] = [
    "tee", "cp", "mv", "ln", "install", "curl", "wget", "dd", "rsync", "ditto", "scp", "base64",
    "openssl", "xxd", "uudecode", "gunzip", "gzip", "zcat", "bzip2", "bunzip2", "xz", "unxz",
    "zstd", "unzstd", "sed", "sponge", "split", "csplit", "python", "python3", "perl", "ruby",
    "node", "awk", "gawk", "tar", "unzip", "patch",
];

/// The [`WRITERS`] whose words do not name the files they write.
const WRITES_ANY_FILE: [&str; 4] = ["tar", "unzip", "patch", "rsync"];

/// A segment's words with its redirections out of them, each as `own`'s index, keywords before
/// its program and closers after it dropped: what [`crate::shellwrap::split_env_chdir_exact`]
/// reads.
fn command_words(reading: &crate::shellseg::Reading) -> (Vec<usize>, bool) {
    let bare = |k: usize| reading.own_bare.get(k).copied().unwrap_or(true);
    let mut kept = Vec::new();
    let mut k = 0;
    while k < reading.own.len() {
        if bare(k) && REDIRECTIONS.contains(&reading.own[k].as_str()) {
            k += 2;
            continue;
        }
        let descriptor = reading.own[k].bytes().all(|b| b.is_ascii_digit())
            && reading.own_glued.get(k + 1).copied().unwrap_or(false);
        if !descriptor {
            kept.push(k);
        }
        k += 1;
    }
    let mut coproc = false;
    let mut first = 0;
    while let Some(&k) = kept.get(first) {
        let w = reading.own[k].as_str();
        if bare(k) && (OPENERS.contains(&w) || w == "coproc") {
            coproc |= w == "coproc";
            first += 1;
            continue;
        }
        break;
    }
    let mut last = kept.len();
    while last > first
        && bare(kept[last - 1])
        && CLOSERS.contains(&reading.own[kept[last - 1]].as_str())
    {
        last -= 1;
    }
    (kept[first..last].to_vec(), coproc)
}

/// The word `k` of `r` as the source spells it.
fn spelled_word(r: &crate::shellseg::Reading, k: usize) -> String {
    r.own_source
        .get(k)
        .filter(|s| !s.is_empty())
        .cloned()
        .unwrap_or_else(|| r.own[k].clone())
}

/// The names whose value is the shell itself, which a line that sets none of them runs as
/// `$SHELL` or `$0`.
const NAMES_A_SHELL: [&str; 5] = ["SHELL", "BASH", "0", "ZSH_ARGZERO", "BASH_ARGV0"];

/// Whether a program word the shell fills in may be a shell: a name the line sets, unless to
/// literals none of which is one (`CMD="cargo test"; … | $CMD`); a name of the environment that
/// holds the shell itself (`$SHELL`, `$0`), but not another (`git log | $PAGER`, read as the
/// floor reads any value the line does not set); and any other expansion.
fn a_filled_program_may_be_a_shell(spelled: &str) -> bool {
    let found = expansions(spelled);
    let [one] = &found[..] else {
        return true;
    };
    let name = match &one.kind {
        Kind::Name(name) => name.as_str(),
        Kind::Positional if spelled.trim_start_matches(['$', '{', '"']).starts_with('0') => "0",
        _ => return true,
    };
    match bindings().of_name(name) {
        Some(Binding::Literal(values)) if !one.operator && whole(spelled, one) => {
            values.iter().any(|v| {
                let first = v.split_whitespace().next().unwrap_or("");
                first.contains(['$', '`']) || runs_a_script(&super::base_lower(first))
            })
        }
        // An operator's word may stand in its place (`${PAGER:-bash}`).
        None => {
            NAMES_A_SHELL.contains(&name)
                || (one.operator && {
                    let inside = &spelled[one.start..one.end];
                    inside.matches(['$', '`']).count() > 1
                        || inside
                            .split(|c: char| {
                                !(c.is_alphanumeric() || matches!(c, '_' | '.' | '/' | '-'))
                            })
                            .any(|w| runs_a_script(&super::base_lower(w)))
                })
        }
        _ => true,
    }
}

/// Whether a `-c` script may read its stdin as a script: it names a shell, `eval`, `xargs`,
/// `source`, `.`, stdin or a descriptor, or a shell the environment names (`bash -c bash`,
/// `sh -c '. /dev/stdin'`, `sh -c '$SHELL'`).
fn a_script_reads_its_stdin(script: &str) -> bool {
    script
        .split(|c: char| c.is_whitespace() || matches!(c, ';' | '|' | '&' | '(' | ')' | '{' | '}'))
        .filter(|w| !w.is_empty())
        .any(|w| {
            let w = w.trim_matches(['\'', '"']);
            ["$SHELL", "${SHELL", "$BASH", "${BASH", "$0", "${0"]
                .iter()
                .any(|p| w.starts_with(p))
                || w.starts_with("/dev/stdin")
                || w.starts_with("/dev/fd/")
                || w.starts_with("/proc/")
                || matches!(w, "eval" | "xargs")
                || runs_a_script(&super::base_lower(w))
        })
}

/// Whether the line feeds a later command's stdin from somewhere no segment's own words show:
/// a pipe into a compound (`… | ( bash )`, `… | if true; then bash; fi`) or an `exec` that
/// moves the shell's stdin (`exec < <(…)`).
///
/// The segments of a compound lose the pipe into it, so a pipe into one is read from the text:
/// a `|` with `(`, `{` or a keyword that opens a compound after it. Quotes are not read, so a
/// `|` in a quoted word may count too, which only ever holds more.
fn the_line_feeds_stdin(readings: &[crate::shellseg::Reading], text: &str) -> bool {
    let bytes = text.as_bytes();
    let into_a_compound = bytes.iter().enumerate().any(|(k, &b)| {
        if b != b'|'
            || bytes.get(k + 1).is_some_and(|n| matches!(n, b'|' | b'&'))
            || k > 0 && bytes[k - 1] == b'|'
        {
            return false;
        }
        let rest = text[k + 1..].trim_start();
        rest.starts_with(['(', '{'])
            || ["if", "while", "until", "for", "case", "select", "!"]
                .iter()
                .any(|w| {
                    rest.strip_prefix(w)
                        .is_some_and(|after| after.starts_with(|c: char| c.is_whitespace()))
                })
    });
    into_a_compound
        || readings.iter().any(|r| {
            let bare = |k: usize| r.own_bare.get(k).copied().unwrap_or(true);
            r.own.first().is_some_and(|w| w == "exec")
                && (1..r.own.len())
                    .any(|k| bare(k) && matches!(r.own[k].as_str(), "<" | "<>" | "<&"))
                && command_words(r).0.len() == 1
        })
}

/// **What `xargs` runs, where its command is built from its input** (round 3): with no command
/// after a wrapper (`xargs env`, `xargs nice`) its input is the command; `eval`, `source` or a
/// shell handed files from it run what the input says; a shell's `-c` script is read as the
/// literal it is (`xargs sh -c 'wc -l "$@"' _`), and held where `xargs` fills it in from the
/// input (`-I{} sh -c '{}'`) or it is not a literal. `at_xargs` is the layer that is `xargs`.
fn xargs_script(
    inv: &crate::shellwrap::Invocation,
    at_xargs: usize,
    source_of: &dyn Fn(usize) -> String,
) -> Script {
    let from = inv.layers[at_xargs];
    let upto = inv
        .layers
        .get(at_xargs + 1)
        .copied()
        .unwrap_or(inv.taken.len());
    let own = &inv.taken[from..upto];
    // The text `xargs` replaces with each input line: `-I x`, `-Ix`, `-J x`, `-i`, `--replace`.
    let mut replace: Option<String> = None;
    for (k, w) in own.iter().enumerate() {
        match w.as_str() {
            "-I" | "-J" => replace = own.get(k + 1).cloned(),
            "-i" | "--replace" => replace = Some("{}".to_owned()),
            _ => {
                if let Some(r) = w.strip_prefix("-I").or_else(|| w.strip_prefix("-J")) {
                    replace = Some(r.to_owned());
                } else if let Some(r) = w
                    .strip_prefix("-i")
                    .or_else(|| w.strip_prefix("--replace="))
                {
                    replace = Some(r.to_owned());
                }
            }
        }
    }
    if inv.prog.is_empty() {
        // `xargs` alone runs `echo`; a wrapper after it with no command runs the input.
        return if at_xargs + 1 == inv.layers.len() {
            Script::Read
        } else {
            Script::Unread("a command `xargs` builds from its input")
        };
    }
    let base = super::base_lower(&inv.prog);
    // A `secret exec` with no command takes what `xargs` appends as its command, `--` or not,
    // and one whose command was placed with no `--` runs what follows a `--` the input brings
    // (#9636).
    if inv.prog.contains(['$', '`'])
        || matches!(base.as_str(), "eval" | "source" | ".")
        || crate::shellwrap::is_a_secret_exec_with_no_command(inv)
        || (at_xargs + 1..inv.layers.len())
            .any(|k| crate::shellwrap::secret_exec_placed_without_dashes(inv, k))
    {
        return Script::Unread("a command `xargs` builds from its input");
    }
    if !runs_a_script(&base) {
        return Script::Read;
    }
    let (dash_c, operand) = crate::shellwrap::shell_options(&inv.argv, false);
    let Some(j) = operand.and_then(|o| inv.argv.iter().position(|w| std::ptr::eq(w, o))) else {
        return Script::Unread("a shell's script that `xargs` fills in from its input");
    };
    if !dash_c {
        return Script::Unread("a script file `xargs` names from its input");
    }
    match literal_value(&source_of(j)) {
        Some(script)
            if !replace
                .as_deref()
                .is_some_and(|r| !r.is_empty() && script.contains(r)) =>
        {
            Script::Text(script)
        }
        _ => Script::Unread("a shell's script that `xargs` fills in from its input"),
    }
}

/// Whether, and what, the line may write to a file a shell then runs ([`written`]).
#[derive(Debug, PartialEq, Eq)]
enum Written {
    /// No segment may write it.
    No,
    /// One segment writes it, a literal the floor reads.
    Text(String),
    /// A segment may write it, with what the floor can't read.
    Unread,
}

impl Written {
    fn into_script(self) -> Script {
        match self {
            Self::No => Script::Read,
            Self::Text(text) => Script::Text(text),
            Self::Unread => Script::Unread("a file this line may write"),
        }
    }
}

/// The last part of a path.
fn base_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// How many segments of one line that may write a file the floor tells apart before it takes
/// any file a shell on the line runs as one the line may have written.
const MOST_WRITERS: usize = 32;

/// A segment that may write a file ([`Handed::written`]).
struct Writer {
    /// The segment.
    at: usize,
    /// Its output redirection's operator, as `own`'s index, where it writes by one.
    redirect: Option<usize>,
    /// The last part of each name its words hold, split at quotes, blanks, `=`, `,` and
    /// brackets (`of=s.sh`, `'w s.sh'`, `open('s.sh')`).
    names: HashSet<String>,
    /// It may write a file whose name the shell fills in, or any file.
    any: bool,
}

/// **What a line hands the shells it runs**, read once for the line, so a line of many shells
/// costs one reading of it ([`Handed::script`]).
pub(super) struct Handed<'a> {
    readings: &'a [crate::shellseg::Reading],
    text: &'a str,
    /// The line feeds stdin from where no segment's own words show ([`the_line_feeds_stdin`]).
    feeds_stdin: bool,
    /// The segments that may write a file.
    writers: Vec<Writer>,
    /// How many heredocs the line opens.
    heredocs: usize,
}

impl<'a> Handed<'a> {
    pub(super) fn of(readings: &'a [crate::shellseg::Reading], text: &'a str) -> Self {
        let mut writers = Vec::new();
        let mut heredocs = 0;
        let filled = |w: &str| literal_value(w).is_none_or(|w| w.contains(GLOB));
        for (at, r) in readings.iter().enumerate() {
            let bare = |k: usize| r.own_bare.get(k).copied().unwrap_or(true);
            for k in 0..r.own.len() {
                if !bare(k) {
                    continue;
                }
                let op = r.own[k].as_str();
                heredocs += usize::from(matches!(op, "<<" | "<<-"));
                if !matches!(op, ">" | ">>" | ">|" | "&>" | "&>>" | ">&") {
                    continue;
                }
                let Some(target) = r.own.get(k + 1) else {
                    continue;
                };
                let nothing = matches!(
                    target.as_str(),
                    "/dev/null" | "/dev/stdout" | "/dev/stderr" | "/dev/tty" | "-"
                ) || target.bytes().all(|b| b.is_ascii_digit());
                if !nothing {
                    writers.push(Writer {
                        at,
                        redirect: Some(k),
                        names: HashSet::from([base_name(target).to_owned()]),
                        any: filled(&spelled_word(r, k + 1)),
                    });
                }
            }
            let (kept, _) = command_words(r);
            let words: Vec<String> = kept.iter().map(|&k| r.own[k].clone()).collect();
            let inv = crate::shellwrap::split_env_chdir_exact(&words);
            let base = super::base_lower(&inv.prog);
            if WRITERS.contains(&base.as_str()) {
                let offset = words.len() - inv.argv.len().min(words.len());
                let mut any = WRITES_ANY_FILE.contains(&base.as_str());
                let mut names = HashSet::new();
                for (a, w) in inv.argv.iter().enumerate().skip(1) {
                    any |= kept
                        .get(offset + a)
                        .is_none_or(|&k| filled(&spelled_word(r, k)));
                    for part in w.split(|c: char| {
                        c.is_whitespace()
                            || matches!(c, '\'' | '"' | '=' | ',' | '(' | ')' | '[' | ']')
                    }) {
                        names.insert(base_name(part).to_owned());
                    }
                }
                writers.push(Writer {
                    at,
                    redirect: None,
                    names,
                    any,
                });
            }
        }
        Self {
            readings,
            text,
            feeds_stdin: the_line_feeds_stdin(readings, text),
            writers,
            heredocs,
        }
    }

    /// **The script a shell in `readings[at]` runs, where the line hands it one** (the ruling on
    /// #8595, round 3): from stdin (a pipe, a here-string, a redirection, a compound or an `exec`
    /// that feeds it), from a process substitution or a descriptor, or from a file the line may
    /// have written (as its operand, as `./file`, or as `BASH_ENV`, `ENV` or `ZDOTDIR`). The program
    /// is found past the keywords and wrappers in front of it (`env`, `command`, `exec`, `nice`,
    /// `time`, `timeout`, `nohup`, `xargs`, `( … )`, `if …; then`), and one the shell fills in
    /// (`$SHELL`, `$0`) may be a shell. Only a literal the floor reads is read; any other is held. A
    /// heredoc's body is read by the floor as the lines a shell runs, so it counts as read.
    pub(super) fn script(&self, at: usize) -> Script {
        let reading = &self.readings[at];
        let bare = |k: usize| reading.own_bare.get(k).copied().unwrap_or(true);
        // A shell a process substitution writes to reads what the command writes there.
        for word in &reading.own_source {
            if let Some(body) = word.strip_prefix(">(").and_then(|b| b.strip_suffix(')'))
                && a_script_reads_its_stdin(body)
            {
                return Script::Unread("a process substitution's input");
            }
        }
        let (kept, coproc) = command_words(reading);
        // The assignments in front of the program, as spelled.
        let mut startup: Vec<String> = Vec::new();
        let mut first = 0;
        while let Some(&k) = kept.get(first) {
            let word = spelled_word(reading, k);
            let Some((name, _)) = assignment(&word) else {
                break;
            };
            first += 1;
            // A process substitution as the value is a word of its own (`BASH_ENV=<(…)`).
            let substituted = word.ends_with('=')
                && kept.get(first).is_some_and(|&n| {
                    let value = spelled_word(reading, n);
                    value.starts_with(['<', '>', '=']) && value[1..].starts_with('(')
                });
            if substituted {
                first += 1;
                if STARTUP_FILES.contains(&name) {
                    return Script::Unread("a process substitution");
                }
            } else if STARTUP_FILES.contains(&name) {
                startup.push(word);
            }
        }
        let kept = &kept[first..];
        if kept.is_empty() {
            return Script::Read;
        }
        let words: Vec<String> = kept.iter().map(|&k| reading.own[k].clone()).collect();
        let inv = crate::shellwrap::split_env_chdir_exact(&words);
        // The source of the word `j` of the program's argv.
        let offset = words.len() - inv.argv.len().min(words.len());
        let source_of = |j: usize| spelled_word(reading, kept[offset + j]);
        for assigned in &inv.env {
            if assigned
                .split_once('=')
                .is_some_and(|(name, _)| STARTUP_FILES.contains(&name))
            {
                startup.push(assigned.clone());
            }
        }
        // Read through `layer_program`, which never panics (#9591).
        let layer = |k: usize| inv.layer_program(k).map(super::base_lower);
        if let Some(at_xargs) = (0..inv.layers.len())
            .position(|k| matches!(layer(k).as_deref(), Some("xargs" | "parallel")))
        {
            return xargs_script(&inv, at_xargs, &source_of);
        }
        let built = inv.prog.contains(['$', '`']);
        let shell = if built {
            !inv.argv.is_empty() && a_filled_program_may_be_a_shell(&source_of(0))
        } else {
            runs_a_script(&super::base_lower(&inv.prog))
        };
        if !shell {
            // A program run by its path, which the line may have written (`chmod +x s.sh; ./s.sh`).
            if inv.prog.contains('/') && !built {
                return self.written(at, &source_of(0)).into_script();
            }
            return Script::Read;
        }
        if coproc {
            return Script::Unread("a coprocess");
        }
        for assigned in &startup {
            let (name, value) = assigned.split_once('=').unwrap_or_default();
            if value.starts_with("<(") || value.starts_with("=(") {
                return Script::Unread("a process substitution");
            }
            let file = if name == "ZDOTDIR" {
                ".zshenv".to_owned()
            } else {
                value.to_owned()
            };
            match self.written(at, &file) {
                Written::No => {}
                other => return other.into_script(),
            }
        }
        let base = if built {
            "bash".to_owned()
        } else {
            super::base_lower(&inv.prog)
        };
        let argv = &inv.argv;
        // `--rcfile f` and `--init-file f` run `f` first.
        for (j, w) in argv.iter().enumerate() {
            if matches!(w.as_str(), "--rcfile" | "--init-file") && argv.get(j + 1).is_some() {
                match self.written(at, &source_of(j + 1)) {
                    Written::No => {}
                    other => return other.into_script(),
                }
            }
        }
        let sourcing = matches!(base.as_str(), "source" | ".");
        let (dash_c, operand) = if sourcing {
            (false, argv.get(1))
        } else {
            crate::shellwrap::shell_options(argv, false)
        };
        let operand = operand.and_then(|o| argv.iter().position(|w| std::ptr::eq(w, o)));
        let fed = reading.own_piped
            || (0..reading.own.len()).any(|k| {
                bare(k)
                    && matches!(
                        reading.own[k].as_str(),
                        "<" | "<<<" | "<<" | "<<-" | "<>" | "<&"
                    )
            })
            || self.feeds_stdin;
        if dash_c {
            // `-c` takes its script as a word, which the floor reads; a script that reads its
            // stdin as one is handed what the line feeds it.
            let script = operand.map(|j| argv[j].as_str()).unwrap_or_default();
            if !(fed && a_script_reads_its_stdin(script)) {
                return Script::Read;
            }
            return self.stdin_script(at);
        }
        let from_stdin = match operand {
            None => !sourcing,
            Some(j) => {
                let file = argv[j].as_str();
                let names_stdin =
                    matches!(file, "/dev/stdin" | "-" | "/dev/fd/0" | "/proc/self/fd/0");
                if names_stdin
                    || (crate::shellwrap::takes_its_script_from_stdin("bash", argv) && !sourcing)
                {
                    true
                } else if file.starts_with("/dev/fd/") || file.starts_with("/proc/") {
                    return Script::Unread("a file descriptor");
                } else if file == "=" {
                    // zsh's `=(…)`, a file holding what a command prints.
                    return Script::Unread("a process substitution");
                } else {
                    let spelled = source_of(j);
                    if let Some(body) = spelled
                        .strip_prefix("<(")
                        .or_else(|| spelled.strip_prefix("=("))
                    {
                        let body = body.strip_suffix(')').unwrap_or(body);
                        return literal_print(body)
                            .map_or(Script::Unread("a process substitution"), Script::Text);
                    }
                    return self.written(at, &spelled).into_script();
                }
            }
        };
        if !from_stdin {
            return Script::Read;
        }
        self.stdin_script(at)
    }

    /// The script a shell at `at` reads from its stdin: a here-string, a redirection, a heredoc (which
    /// the floor reads), or the segment piped into it.
    fn stdin_script(&self, at: usize) -> Script {
        let readings = self.readings;
        let reading = &readings[at];
        let bare = |k: usize| reading.own_bare.get(k).copied().unwrap_or(true);
        for k in 0..reading.own.len() {
            if !bare(k) {
                continue;
            }
            match reading.own[k].as_str() {
                "<<<" => {
                    let word = reading.own_source.get(k + 1).cloned().unwrap_or_default();
                    return literal_value(&word)
                        .map_or(Script::Unread("a here-string"), Script::Text);
                }
                "<<" | "<<-" => return Script::Read,
                "<" | "<>" | "<&" => return Script::Unread("a file"),
                _ => {}
            }
        }
        if !reading.own_piped {
            return if self.feeds_stdin {
                Script::Unread("what the line feeds it")
            } else {
                Script::Read
            };
        }
        let Some(producer) = at.checked_sub(1).map(|p| &readings[p]) else {
            return Script::Unread("the command piped into it");
        };
        let words: Vec<String> = (0..producer.own.len())
            .map(|k| spelled_word(producer, k))
            .collect();
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        if let Some(text) = literal_print_of(&words) {
            return Script::Text(text);
        }
        // `cat` of a quoted heredoc and nothing else: the floor reads the body as the lines a shell
        // runs.
        let quoted_heredoc = words.len() == 3
            && words[0] == "cat"
            && matches!(words[1], "<<" | "<<-")
            && words[2].contains(['\'', '"', '\\']);
        if quoted_heredoc {
            return Script::Read;
        }
        Script::Unread("the command piped into it")
    }

    /// **Whether a segment of the line other than `at` may write the file a shell runs**, spelled
    /// `file`, and what it writes where one segment writes it with a literal the floor reads (round
    /// 3). A segment may write it where it redirects its output to a file by that name, or to a
    /// name the shell fills in; or runs one of [`WRITERS`] with a word naming it, or with any word
    /// the shell fills in; or runs one of [`WRITES_ANY_FILE`]. A file spelled with an expansion or a
    /// pattern (`$PWD/s.sh`, `s.s?`) may be any file the line writes. Names are compared by their
    /// last part, so `d/s.sh`, `./s.sh` and `../w/s.sh` are one name, and only the same path, `./`
    /// aside, is read as the text written to it.
    fn written(&self, at: usize, file: &str) -> Written {
        let readings = self.readings;
        let literal = literal_value(file).filter(|f| !f.contains(GLOB) && !f.starts_with('~'));
        let name = literal.as_deref().map(base_name);
        let others = || self.writers.iter().filter(|w| w.at != at);
        if others().nth(MOST_WRITERS).is_some() {
            return Written::Unread;
        }
        let found: Vec<&Writer> = others()
            .filter(|w| w.any || name.is_none_or(|n| w.names.contains(n)))
            .collect();
        match &found[..] {
            [] => Written::No,
            [w] => match w.redirect {
                Some(k) => {
                    let same = |p: &str| p.trim_start_matches("./").to_owned();
                    if w.any
                        || literal.as_deref().map(same) != Some(same(&readings[w.at].own[k + 1]))
                    {
                        return Written::Unread;
                    }
                    self.written_text(w.at)
                        .map_or(Written::Unread, Written::Text)
                }
                None if !w.any
                    && super::base_lower(readings[w.at].own.first().map_or("", String::as_str))
                        == "tee" =>
                {
                    self.written_text(w.at)
                        .map_or(Written::Unread, Written::Text)
                }
                None => Written::Unread,
            },
            _ => Written::Unread,
        }
    }

    /// What segment `j` writes, where it is a literal the floor reads: `echo` or `printf` of literal
    /// words, or `cat` or `tee` of a heredoc that is the line's only one, quoted or with nothing the
    /// shell expands in its body.
    fn written_text(&self, j: usize) -> Option<String> {
        let r = &self.readings[j];
        let bare = |k: usize| r.own_bare.get(k).copied().unwrap_or(true);
        let (kept, _) = command_words(r);
        let words: Vec<String> = kept.iter().map(|&k| spelled_word(r, k)).collect();
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        let prog = words
            .first()
            .map(|w| super::base_lower(w))
            .unwrap_or_default();
        let heredoc =
            (0..r.own.len()).find(|&k| bare(k) && matches!(r.own[k].as_str(), "<<" | "<<-"));
        match (prog.as_str(), heredoc) {
            ("cat", Some(k)) if words.len() == 1 => self.heredoc_body(r, k),
            ("tee", Some(k)) if words[1..].iter().all(|w| literal_value(w).is_some()) => {
                self.heredoc_body(r, k)
            }
            (_, Some(_)) => None,
            _ => literal_print_of(&words),
        }
    }

    /// The body of the heredoc whose operator is word `k` of `r`, where it is the line's only one and
    /// the shell hands it on as written: its delimiter quoted, or no `$`, backtick or backslash in it.
    fn heredoc_body(&self, r: &crate::shellseg::Reading, k: usize) -> Option<String> {
        if self.heredocs != 1 {
            return None;
        }
        let quoted = spelled_word(r, k + 1).contains(['\'', '"', '\\']);
        let layout = crate::heredoc::heredoc_layout(self.text);
        let mut body: Vec<&str> = layout
            .iter()
            .filter(|l| l.body)
            .map(|l| l.text.as_str())
            .collect();
        // The last line of the body is its delimiter.
        body.pop()?;
        let body = body.join("\n");
        (quoted || !body.contains(['$', '`', '\\'])).then_some(body)
    }
}

/// **`text` with each expansion that may give a blank spelled as one** (#7750, round 2): `$IFS`
/// and `${IFS…}`, and any `${name…}` with an operator after the name (`${PS4#?}`, `${x:-}`,
/// `${TERM_PROGRAM#*_}`), whose value may be carved down to a blank. Quotes are not read: a
/// quoted one is read split too, which only ever holds more. `None` where the text has none.
pub(super) fn blanks(text: &str) -> Option<String> {
    if !text.contains("$IFS") && !text.contains("${") {
        return None;
    }
    let chars: Vec<char> = text.chars().collect();
    let closes = brace_closes(&chars);
    let ident = |c: &char| c.is_ascii_alphanumeric() || *c == '_';
    let is_ifs = |at: usize| {
        chars.get(at..at + 3) == Some(&['I', 'F', 'S'][..])
            && chars.get(at + 3).is_none_or(|c| !ident(c))
    };
    let mut out = String::with_capacity(text.len());
    let mut changed = false;
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '$' && is_ifs(i + 1) {
            out.push(' ');
            changed = true;
            i += 4;
            continue;
        }
        if chars[i] == '$' && chars.get(i + 1) == Some(&'{') {
            let end = closes[i + 1];
            // The body is read where it stands, never copied: a `${` inside another is read
            // again, so a copy of each body would make a nest of them quadratic (round 3).
            let body = &chars[i + 2..end.saturating_sub(1).max(i + 2)];
            let name_len = body.iter().take_while(|c| ident(c)).count();
            let unbanged = &body[body.iter().take_while(|c| matches!(c, '!' | '#')).count()..];
            let ifs =
                unbanged.starts_with(&['I', 'F', 'S']) && unbanged.get(3).is_none_or(|c| !ident(c));
            // An operator after a name: not a length (`${#v}`), not the name alone. A blank splits
            // something only inside a word, so one that stands alone (`` `${x:-y}` `` in prose)
            // is not read again.
            let operator = name_len > 0
                && name_len < body.len()
                && !body[0].is_ascii_digit()
                && glued_into_a_word(&chars, i, end);
            if ifs || operator {
                out.push(' ');
                changed = true;
                i = end;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    changed.then_some(out)
}

/// The floor's own spelling of a quoted backtick ([`super::rewrite_backticks`]), which is data
/// and glues nothing into a word.
const RESPELLED_BACKTICK: &str = "'$'\\x60''";

/// Whether the expansion from `start` to `end` in `chars` stands inside a word: a character of
/// a word next to it on either side, quotes stepped over (`gh${PS4#?}pr`, `'gh'${x#?}'pr'`),
/// but not the floor's respelling of a quoted backtick.
fn glued_into_a_word(chars: &[char], start: usize, end: usize) -> bool {
    let wordish = |c: char| c.is_alphanumeric() || "_-/.:}".contains(c);
    let respelled: Vec<char> = RESPELLED_BACKTICK.chars().collect();
    let before = &chars[..start];
    let after = &chars[end.min(chars.len())..];
    let left = !before.ends_with(&respelled)
        && before
            .iter()
            .rev()
            .take(8)
            .find(|c| !matches!(c, '\'' | '"'))
            .is_some_and(|&c| wordish(c));
    let right = !after.starts_with(&respelled)
        && after
            .iter()
            .take(8)
            .find(|c| !matches!(c, '\'' | '"'))
            .is_some_and(|&c| wordish(c));
    left || right
}

/// For each `{` in `chars`, one past the `}` that closes it (or the end), found in one pass.
fn brace_closes(chars: &[char]) -> Vec<usize> {
    let mut closes = vec![chars.len(); chars.len()];
    let mut open = Vec::new();
    for (k, &c) in chars.iter().enumerate() {
        match c {
            '{' => open.push(k),
            '}' => {
                if let Some(at) = open.pop() {
                    closes[at] = k + 1;
                }
            }
            _ => {}
        }
    }
    closes
}

/// **`text` with each heredoc body a shell runs read as the shell that opens it hands it on**
/// (#7750, round 2): unquoted, its `\$`, `` \` `` and `\\` lose their backslash, so `\$x` in
/// `bash <<EOF` is `$x` to the shell that runs it. `None` where no such body has a backslash.
pub(super) fn heredocs_expanded(text: &str) -> Option<String> {
    if !text.contains("<<") || !text.contains('\\') {
        return None;
    }
    let layout = crate::heredoc::heredoc_layout(text);
    let mut changed = false;
    let lines: Vec<String> = layout
        .into_iter()
        .map(|line| {
            if !(line.body && line.executed && line.expands && line.text.contains('\\')) {
                return line.text;
            }
            let mut out = String::with_capacity(line.text.len());
            let mut chars = line.text.chars().peekable();
            while let Some(c) = chars.next() {
                if c == '\\' && chars.peek().is_some_and(|n| matches!(n, '$' | '`' | '\\')) {
                    changed = true;
                    continue;
                }
                out.push(c);
            }
            out
        })
        .collect();
    changed.then(|| lines.join("\n"))
}

/// **A word the shell splits from a value the line sets, in a program `find` runs** (#7750):
/// the expansion it names, for the refusal, or `None`. The quotes are gone there, so the word is
/// read as unquoted.
pub(super) fn find_runs_a_split_word(word: &str) -> Option<String> {
    let bindings = bindings();
    expansions(word).into_iter().find_map(|e| {
        let split = match (&e.kind, bindings_of(&bindings, &e.kind)) {
            (_, Some(Binding::Unreadable)) => true,
            (_, Some(Binding::Literal(values))) => {
                values.iter().any(|v| v.contains(char::is_whitespace))
            }
            _ => false,
        };
        split.then(|| describe(&e.kind))
    })
}

/// What `kind` holds by `bindings`, where the line sets it.
fn bindings_of(bindings: &Bindings, kind: &Kind) -> Option<Binding> {
    match kind {
        Kind::Name(name) => bindings.of_name(name),
        Kind::Positional => bindings.positional.then_some(Binding::Unreadable),
        Kind::Unread => Some(Binding::Unreadable),
        Kind::Substitution(_) | Kind::Number => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_expansion_that_may_give_a_blank_is_spelled_as_one() {
        for (text, read) in [
            ("gh${IFS}pr${IFS}merge 5", "gh pr merge 5"),
            ("gh$IFS'pr'$IFS'merge' 5", "gh 'pr' 'merge' 5"),
            ("gh${IFS:0:1}pr${IFS%?}merge 5", "gh pr merge 5"),
            ("gh${PS4#?}pr${x:-}merge 5", "gh pr merge 5"),
        ] {
            assert_eq!(blanks(text).as_deref(), Some(read), "{text}");
        }
        assert_eq!(blanks("while IFS= read -r l; do echo $l; done"), None);
        assert_eq!(blanks("echo $IFSX ${HOME} ${#x}"), None);
        assert_eq!(blanks("$EDITOR docs/IFS.md"), None);
    }

    #[test]
    fn a_name_is_read_as_the_literal_it_is_set_to_only_where_nothing_else_may_set_it() {
        let of = |text: &str, name: &str| Bindings::of(text).names.get(name).cloned();
        let literal = |v: &str| Some(Binding::literal(vec![v.to_owned()]));
        assert_eq!(of("CMD=\"cargo test\"; $CMD", "CMD"), literal("cargo test"));
        assert_eq!(
            of("export x='gh pr merge 5'; $x", "x"),
            literal("gh pr merge 5")
        );
        assert_eq!(
            of("for b in ./a.sh ./b.sh; do $b; done", "b"),
            Some(Binding::literal(vec!["./a.sh".into(), "./b.sh".into()]))
        );
        assert_eq!(
            of("b=$(git branch --show-current)", "b"),
            Some(Binding::Ref)
        );
        for (text, name) in [
            ("x=$(echo gh pr merge 5); $x", "x"),
            ("read x; $x", "x"),
            ("printf -vx 'gh pr merge 5'; $x", "x"),
            ("declare a''b='gh pr merge 5'; $ab", "ab"),
            ("a\\\nb='gh pr merge 5'; $ab", "ab"),
            (": ${x:=gh pr merge 5}; $x", "x"),
            ("x='gh pr merge 5'; read x; $x", "x"),
            ("bash -c $'\\x78=1'; $x", "x"),
            ("IFS=,; x='gh,pr'; $x", "x"),
            ("for f in *.rs; do $f; done", "f"),
        ] {
            assert_eq!(of(text, name), Some(Binding::Unreadable), "{text}");
        }
        assert_eq!(of("$EDITOR docs/IFS.md", "IFS"), None);
        assert!(!Bindings::of("$EDITOR docs/IFS.md").ifs);
    }

    #[test]
    fn expansions_are_found_with_whether_the_shell_splits_them_and_the_words_inside_them() {
        let one = |w: &str| expansions(w).into_iter().next().unwrap();
        let e = one("${nosuch:-$x}");
        assert_eq!(e.kind, Kind::Name("nosuch".into()));
        assert_eq!(e.nested.as_deref(), Some("$x"));
        assert_eq!(one("${USER/*/$x}").nested.as_deref(), Some("$x"));
        assert_eq!(one("${USER//*/$x}").nested.as_deref(), Some("$x"));
        assert!(one("$=x").split && one("\"${(z)x}\"").split);
        assert!(!one("\"$x\"").split && one("\"${w[@]}\"").split);
        assert_eq!(one("${#x}").kind, Kind::Number);
        assert_eq!(one("${!x}").kind, Kind::Unread);
        assert_eq!(one("$(echo hi)").kind, Kind::Substitution("echo hi".into()));
        assert!(expansions("'$x' \\$x $'$x'").is_empty());
    }

    #[test]
    fn only_a_literal_echo_or_printf_is_a_print_the_floor_reads() {
        assert_eq!(
            literal_print("echo 'gh pr merge 5'").as_deref(),
            Some("gh pr merge 5")
        );
        assert_eq!(literal_print("printf 'ls\\n'").as_deref(), Some("ls"));
        assert_eq!(
            literal_print("printf '%s\\n' 'x=gh pr merge 5' '$x'").as_deref(),
            Some("x=gh pr merge 5\n$x")
        );
        assert_eq!(literal_print("printf '%s ' a b").as_deref(), Some("a b "));
        for body in [
            "printf '%b' x",
            "printf '%s\\t' x",
            "printf '\\170'",
            "echo -e '\\x78'",
            "echo $x",
            "rev <<< x",
        ] {
            assert_eq!(literal_print(body), None, "{body}");
        }
    }
}
