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
//!   before.
//! * **An expansion that may give a blank** ([`blanks`]): `$IFS` gives the field separator, and
//!   an operator on any value (`${PS4#?}`, `${x:-}`) may carve one out of it, so
//!   `gh${PS4#?}pr${PS4#?}merge 5` is read with each one as a blank too.
//! * **A word inside an expansion** (`${nosuch:-$x}`, `${USER:+eval}`, `${USER/*/$x}`): the
//!   shell may give that word, or nothing, in its place, and each is read.
//! * **An unquoted heredoc handed to a shell** ([`heredocs_expanded`]): the shell that opens it
//!   drops the backslash before `$`, so `\$x` in its body is `$x` to the shell that runs it.
//! * **A script a shell reads from stdin, a process substitution or a file the line writes**
//!   ([`script_handed_to_a_shell`], the ruling on #8595): held unless the floor reads its text,
//!   a literal that `echo` or `printf` prints or a quoted heredoc.

use std::collections::HashMap;
use std::rc::Rc;

/// **What a name the line sets holds**, as far as the floor can read it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Binding {
    /// Each value the line may give it, each a literal the floor reads.
    Literal(Vec<String>),
    /// A branch's name, from `git branch --show-current` or its like: one word, never an option.
    Ref,
    /// A value the floor can't read.
    Unreadable,
}

impl Binding {
    fn merge(self, other: Self) -> Self {
        match (self, other) {
            (Self::Literal(mut a), Self::Literal(b)) => {
                a.extend(b);
                a.dedup();
                Self::Literal(a)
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
        let mut read: HashMap<String, (usize, Binding)> = HashMap::new();
        let mut record = |name: &str, value: Option<Binding>| {
            let value = value.unwrap_or(Binding::Unreadable);
            let entry = read
                .entry(name.to_owned())
                .or_insert((0, Binding::Literal(Vec::new())));
            entry.0 += 1;
            entry.1 = if entry.0 == 1 {
                value
            } else {
                std::mem::replace(&mut entry.1, Binding::Unreadable).merge(value)
            };
        };
        // `set` or `shift` run as a command (not `gh alias set`) moves the positional parameters.
        let mut sets_positionals = false;
        for reading in crate::shellseg::segment_readings(text) {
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
                        .map(Binding::Literal)
                } else {
                    None
                };
                record(name, value);
            }
        }
        let mut spelled: HashMap<String, usize> = HashMap::new();
        names_it_may_set(text, &mut spelled);
        for decoded in ansi_c_strings(text) {
            names_it_may_set(&decoded, &mut spelled);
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
            moves: MOVERS.iter().any(|m| spelled.contains_key(*m)),
            positional: sets_positionals
                || ["function", "c", "xargs", "parallel"]
                    .iter()
                    .any(|m| spelled.contains_key(*m))
                || text.contains("()"),
            names,
            ifs,
            outer: None,
        }
    }

    /// These names and `inner`'s, as one line: a name either reads as unreadable is unreadable.
    /// These bindings, read within those of the line around them.
    fn within(self, outer: Rc<Self>) -> Self {
        Self {
            ifs: self.ifs || outer.ifs,
            moves: self.moves || outer.moves,
            positional: self.positional || outer.positional,
            outer: Some(outer),
            ..self
        }
    }

    /// What this line and the lines around it set `name` to, as one binding.
    fn set_to(&self, name: &str) -> Option<Binding> {
        let outer = self.outer.as_ref().and_then(|o| o.set_to(name));
        let own = self.names.get(name).cloned();
        match (outer, own) {
            (Some(outer), Some(own)) => Some(outer.merge(own)),
            (outer, own) => outer.or(own),
        }
    }

    /// What `name` holds where the line sets it, or `None` where it is the environment's.
    fn of_name(&self, name: &str) -> Option<Binding> {
        if SET_BY_THE_SHELL.contains(&name) || (self.moves && SET_BY_A_MOVE.contains(&name)) {
            return Some(Binding::Unreadable);
        }
        let binding = self.set_to(name)?;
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

/// **The line read at this level, with the lines around it, sets [`Bindings`]** while this
/// lives: a script handed to a shell or a fed line is read with what the line it stands in
/// sets, and what it sets itself (`bash -c $'\x78=…; $\x78'`).
pub(super) struct Level {
    outer: Option<Rc<Bindings>>,
}

impl Level {
    pub(super) fn on(text: &str) -> Self {
        let own = Bindings::of(text);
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
        literal_value(value).map(|v| Binding::Literal(vec![v]))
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
    /// Where it starts and ends in the word, in characters.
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
    let push = (certain && base == "git")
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
                    literal_print(body).map(|text| Binding::Literal(vec![text]))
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
    for (k, expansions) in found.iter().enumerate().skip(program) {
        for e in expansions {
            let bound = binding(&e.kind).or_else(|| {
                (plants && k == program && matches!(e.kind, Kind::Name(_)))
                    .then_some(Binding::Unreadable)
            });
            let held = match bound {
                // The words `"$@"` hands on are the caller's, which the floor reads as a line.
                Some(Binding::Unreadable)
                    if e.split && !(e.double && e.kind == Kind::Positional && k > program) =>
                {
                    !(k > program && (trusted || spelled_out(k)))
                }
                // A value split into several words is filled in as the program, but as a word of
                // one it may be a command that program runs (`xcrun $x`, `perl -e … $x`).
                Some(Binding::Literal(values)) if e.split && (e.operator || k > program) => {
                    values.iter().any(|v| v.contains(char::is_whitespace))
                        && !(k > program && trusted)
                }
                Some(Binding::Unreadable) => {
                    // A quoted value in a push that the word starts with may be a whole option.
                    push.is_some_and(|at| k > at)
                        && source[k][..char_offset(source[k], e.start)]
                            .trim_matches('"')
                            .is_empty()
                }
                _ => false,
            };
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
    // Each word's readings, every expansion in it filled in each way it may be.
    let mut per_word: Vec<Vec<String>> = Vec::with_capacity(source.len());
    let mut total = 1usize;
    for (k, expansions) in found.iter().enumerate() {
        let mut readings = vec![source[k].to_owned()];
        for e in expansions.iter().rev() {
            let (from, to) = (
                char_offset(source[k], e.start),
                char_offset(source[k], e.end),
            );
            let alone = expansions.len() == 1 && whole(source[k], e);
            let choices = choices(e, binding(&e.kind), alone, k <= lead, &source[k][from..to]);
            if choices.is_empty() {
                continue;
            }
            readings = readings
                .iter()
                .flat_map(|r| {
                    let r = r.clone();
                    choices.iter().map(move |c| {
                        let (from, to) = (from.min(r.len()), to.min(r.len()));
                        format!("{}{c}{}", &r[..from], &r[to..])
                    })
                })
                .collect();
            if readings.len() > MOST_READINGS {
                break;
            }
        }
        total = total.saturating_mul(readings.len());
        per_word.push(readings);
    }
    if total > MOST_READINGS {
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

/// The byte offset of the `n`th character of `s`.
fn char_offset(s: &str, n: usize) -> usize {
    s.char_indices().nth(n).map_or(s.len(), |(k, _)| k)
}

/// Whether `e` is the whole of `word`, unquoted.
fn whole(word: &str, e: &Expansion) -> bool {
    e.start == 0 && e.end == word.chars().count() && !e.double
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

/// What [`script_handed_to_a_shell`] makes of a shell's script.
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
    )
}

/// **The script a shell at `at` among `readings` runs, where the line hands it one** (the ruling
/// on #8595): from stdin (a pipe, a here-string, a redirection), from a process substitution,
/// or from a file the line writes. Only a literal the floor reads is read; any other is held.
/// A heredoc's body is read by the floor as the lines a shell runs, so it counts as read.
pub(super) fn script_handed_to_a_shell(readings: &[crate::shellseg::Reading], at: usize) -> Script {
    let reading = &readings[at];
    let spelled = |r: &crate::shellseg::Reading, k: usize| -> String {
        r.own_source
            .get(k)
            .filter(|s| !s.is_empty())
            .cloned()
            .unwrap_or_else(|| r.own[k].clone())
    };
    let bare = |k: usize| reading.own_bare.get(k).copied().unwrap_or(true);
    let operator = |k: usize, ops: &[&str]| bare(k) && ops.contains(&reading.own[k].as_str());
    // The program: the first word that is no assignment, no redirection and no target of one.
    let mut k = 0;
    let mut program = None;
    while k < reading.own.len() {
        if operator(
            k,
            &[
                "<", ">", ">>", "<<<", "<<", "<<-", "<>", ">|", "&>", "&>>", ">&", "<&",
            ],
        ) {
            k += 2;
            continue;
        }
        let word = &reading.own[k];
        let descriptor = word.bytes().all(|b| b.is_ascii_digit())
            && reading.own_glued.get(k + 1).copied().unwrap_or(false);
        if descriptor || assignment(&spelled(reading, k)).is_some() {
            k += 1;
            continue;
        }
        program = Some(k);
        break;
    }
    let Some(program) = program else {
        return Script::Read;
    };
    let base = super::base_lower(&reading.own[program]);
    let args: Vec<String> = reading.own[program..].to_vec();
    if base == "xargs" || base == "parallel" {
        // A shell's `-c` script that `xargs` fills in from its stdin.
        let runs_a_shell = args.windows(2).any(|w| {
            runs_a_script(&super::base_lower(&w[0])) && w[1].starts_with('-') && w[1].contains('c')
        });
        return if runs_a_shell {
            Script::Unread("a shell's script that `xargs` fills in from its input")
        } else {
            Script::Read
        };
    }
    if !runs_a_script(&base) {
        return Script::Read;
    }
    // A script file the line writes, or a process substitution.
    let mut operand = None;
    let mut k = program + 1;
    while k < reading.own.len() {
        if operator(
            k,
            &[
                "<", ">", ">>", "<<<", "<<", "<<-", "<>", ">|", "&>", "&>>", ">&", "<&",
            ],
        ) {
            k += 2;
            continue;
        }
        if reading.own[k].starts_with('-') && bare(k) {
            k += 1;
            continue;
        }
        let descriptor = reading.own[k].bytes().all(|b| b.is_ascii_digit())
            && reading.own_glued.get(k + 1).copied().unwrap_or(false);
        if !descriptor {
            operand = Some(k);
            break;
        }
        k += 1;
    }
    let from_stdin = crate::shellwrap::takes_its_script_from_stdin(&reading.own[program], &args)
        || matches!(base.as_str(), "source" | ".")
            && operand.is_some_and(|k| matches!(reading.own[k].as_str(), "/dev/stdin" | "-"));
    if !from_stdin {
        let Some(operand) = operand else {
            return Script::Read;
        };
        let file = spelled(reading, operand);
        if file.starts_with("<(") {
            let body = file
                .strip_prefix("<(")
                .and_then(|b| b.strip_suffix(')'))
                .unwrap_or("");
            return literal_print(body)
                .map_or(Script::Unread("a process substitution"), Script::Text);
        }
        // `-c` takes its script as a word, which the floor reads.
        if args
            .iter()
            .skip(1)
            .any(|w| w.starts_with('-') && !w.starts_with("--") && w.contains('c'))
        {
            return Script::Read;
        }
        return match written_by(readings, &reading.own[operand]) {
            None => Script::Read,
            Some(Some(text)) => Script::Text(text),
            Some(None) => Script::Unread("a file this line writes"),
        };
    }
    // Stdin: a redirection on the shell's own words, or the segment piped into it.
    for k in 0..reading.own.len() {
        if !bare(k) {
            continue;
        }
        match reading.own[k].as_str() {
            "<<<" => {
                let word = reading.own_source.get(k + 1).cloned().unwrap_or_default();
                return literal_value(&word).map_or(Script::Unread("a here-string"), Script::Text);
            }
            "<<" | "<<-" => return Script::Read,
            "<" | "<>" | "<&" => return Script::Unread("a file"),
            _ => {}
        }
    }
    if !reading.own_piped {
        return Script::Read;
    }
    let Some(producer) = at.checked_sub(1).map(|p| &readings[p]) else {
        return Script::Unread("the command piped into it");
    };
    let words: Vec<String> = (0..producer.own.len())
        .map(|k| spelled(producer, k))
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

/// Whether the line writes `file`, and where it does, what it writes when that is a literal the
/// floor reads: `None` where nothing on the line writes it, `Some(None)` where what it writes
/// can't be read.
fn written_by(readings: &[crate::shellseg::Reading], file: &str) -> Option<Option<String>> {
    let same = |w: &str| w.trim_start_matches("./") == file.trim_start_matches("./");
    for r in readings {
        let writes_it = (0..r.own.len()).any(|k| {
            let op = r.own_bare.get(k).copied().unwrap_or(true)
                && matches!(r.own[k].as_str(), ">" | ">>" | ">|" | "&>" | "&>>");
            op && r.own.get(k + 1).is_some_and(|w| same(w))
        }) || {
            let base = r
                .own
                .first()
                .map(|p| super::base_lower(p))
                .unwrap_or_default();
            matches!(
                base.as_str(),
                "tee" | "cp" | "mv" | "ln" | "install" | "curl" | "wget" | "dd" | "rsync"
            ) && r
                .own
                .iter()
                .skip(1)
                .any(|w| same(w) || w.ends_with(&format!("={file}")))
        };
        if !writes_it {
            continue;
        }
        // The words before the redirection, as spelled.
        let end = (0..r.own.len())
            .find(|&k| matches!(r.own[k].as_str(), ">" | ">>" | ">|" | "&>" | "&>>"))
            .unwrap_or(r.own.len());
        let words: Vec<String> = (0..end)
            .map(|k| {
                r.own_source
                    .get(k)
                    .filter(|s| !s.is_empty())
                    .cloned()
                    .unwrap_or_else(|| r.own[k].clone())
            })
            .collect();
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        return Some(literal_print_of(&words));
    }
    None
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
            let body: String = chars[i + 2..end.saturating_sub(1).max(i + 2)]
                .iter()
                .collect();
            let name_len = body.chars().take_while(ident).count();
            let ifs = body.trim_start_matches(['!', '#']).starts_with("IFS")
                && body
                    .trim_start_matches(['!', '#'])
                    .chars()
                    .nth(3)
                    .is_none_or(|c| !ident(&c));
            // An operator after a name: not a length (`${#v}`), not the name alone. A blank splits
            // something only inside a word, so one that stands alone (`` `${x:-y}` `` in prose)
            // is not read again.
            let operator = name_len > 0
                && name_len < body.len()
                && !body.starts_with(|c: char| c.is_ascii_digit())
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
        let literal = |v: &str| Some(Binding::Literal(vec![v.to_owned()]));
        assert_eq!(of("CMD=\"cargo test\"; $CMD", "CMD"), literal("cargo test"));
        assert_eq!(
            of("export x='gh pr merge 5'; $x", "x"),
            literal("gh pr merge 5")
        );
        assert_eq!(
            of("for b in ./a.sh ./b.sh; do $b; done", "b"),
            Some(Binding::Literal(vec!["./a.sh".into(), "./b.sh".into()]))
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
