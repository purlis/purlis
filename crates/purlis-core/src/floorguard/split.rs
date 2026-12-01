// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Words the shell joins or splits at run time** (#7750, #7751): a value the shell splits
//! into words where the floor reads one.
//!
//! The floor reads a command by its words. Two ways the shell makes words the line does not
//! show are read here:
//!
//! * **An expansion of `IFS`** (`gh${IFS}pr${IFS}merge 5`, `${IFS:0:1}`, `${IFS%?}`): unquoted,
//!   it gives the field separator, and the shell splits the word there. [`ifs_as_blanks`]
//!   spells the line with each one as a blank, which is how the shell splits it, and the floor
//!   reads that line too.
//! * **A program word filled in from a value the line itself can set** (`x='gh pr merge 5';
//!   $x`, `x="$(echo gh pr merge 5)"; $x`, `IFS=,; c=gh,pr,merge,5; $c`): the shell splits
//!   the value into the program and its first words, which the floor never sees.
//!   [`split_from_the_line`] finds one, and the floor treats it as a merge (fails
//!   closed), as it does a `$var` in an endpoint. A value the line cannot set (`$EDITOR notes.md`,
//!   the environment the chat started with) is read as before: as each CLI it could be.

std::thread_local! {
    /// What the line the floor reads, outermost, may set: a script or a fed line read inside it
    /// is checked against it ([`split_from_the_line`]).
    static OUTER_LINE: std::cell::RefCell<Option<std::rc::Rc<LineNames>>> =
        const { std::cell::RefCell::new(None) };
}

/// **The outermost line is `line` while this lives** (taken only where none is set yet).
pub(super) struct OuterLine {
    set_here: bool,
}

impl OuterLine {
    pub(super) fn on(line: &str) -> Self {
        let set_here = OUTER_LINE.with(|outer| {
            let mut outer = outer.borrow_mut();
            if outer.is_some() {
                return false;
            }
            *outer = Some(std::rc::Rc::new(LineNames::of(line)));
            true
        });
        Self { set_here }
    }
}

impl Drop for OuterLine {
    fn drop(&mut self) {
        if self.set_here {
            OUTER_LINE.with(|outer| outer.borrow_mut().take());
        }
    }
}

/// **The names a line may set**, read in one pass: each name it spells anywhere but in an
/// expansion of it (`x=…`, `read x`, `for x in`, `declare x`, `"x=…"` handed to `eval`), and
/// whether it names `IFS`, which changes how every value splits.
struct LineNames {
    names: std::collections::HashSet<String>,
    ifs: bool,
}

impl LineNames {
    fn of(line: &str) -> Self {
        let bytes = line.as_bytes();
        let ident = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
        let mut names = std::collections::HashSet::new();
        let mut i = 0;
        while i < bytes.len() {
            if !ident(bytes[i]) {
                i += 1;
                continue;
            }
            let at = i;
            while i < bytes.len() && ident(bytes[i]) {
                i += 1;
            }
            // Read only: `$x`, `${x`, `${!x`, `${#x`.
            let before = &bytes[..at];
            let read = before.ends_with(b"$")
                || before.ends_with(b"${")
                || before.ends_with(b"${!")
                || before.ends_with(b"${#");
            if !read {
                names.insert(line[at..i].to_owned());
            }
        }
        Self {
            names,
            ifs: line.contains("IFS"),
        }
    }

    /// Whether the line sets `name`, or may.
    fn may_set(&self, name: &str) -> bool {
        SET_BY_THE_SHELL.contains(&name) || name == "IFS" || self.ifs || self.names.contains(name)
    }
}

/// Names the shell sets by itself, so a line sets them without naming them: `read` (`REPLY`),
/// `mapfile` (`MAPFILE`), `[[ =~ ]]` (`BASH_REMATCH`), `getopts` (`OPTARG`), `coproc`, zsh's
/// `read -A`/`vared` defaults and pattern matches, and `$_`, the last word of the command before.
const SET_BY_THE_SHELL: [&str; 11] = [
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
];

/// One parameter expansion in a word the shell splits into words.
#[derive(Debug, PartialEq, Eq)]
enum Split {
    /// `$name` or `${name…}`, outside double quotes, or `"${name[@]}"`.
    Name(String),
    /// A positional parameter (`$1`, `${10}`), `$@`, `$*`: words the line or a shell hands in.
    Positional,
    /// A form whose name the reader does not take as written: `${!v}`, zsh's `${=v}`,
    /// `${(s: :)v}`. Read as any value.
    Unread,
}

/// **The expansions in a word, as the source spells it, whose value the shell splits into
/// words**: each one outside quotes, and an array's `[@]` or `[*]` inside double quotes too.
/// A substitution (`$(…)`, a backtick) is not one here: the floor reads what it could print
/// on its own. `${#v}`, `$#`, `$?`, `$$`, `$!` and `$-` give a number or flags, which no
/// separator splits into a command.
fn splitting_expansions(spelled: &str) -> Vec<Split> {
    let chars: Vec<char> = spelled.chars().collect();
    let mut out = Vec::new();
    let mut double = false;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            '\\' => {
                i += 2;
                continue;
            }
            '\'' if !double => {
                // A single-quoted string, or `$'…'` (whose `\'` is an escaped quote), is data.
                let ansi = i > 0 && chars[i - 1] == '$';
                i += 1;
                while i < chars.len() && chars[i] != '\'' {
                    i += if ansi && chars[i] == '\\' { 2 } else { 1 };
                }
                i += 1;
                continue;
            }
            '"' => double = !double,
            '$' => {
                if let Some((split, next)) = expansion_at(&chars, i + 1, double) {
                    out.extend(split);
                    i = next;
                    continue;
                }
            }
            _ => {}
        }
        i += 1;
    }
    out
}

/// The expansion whose body begins at `at`, just past a `$`: what it splits into words, if
/// anything, and where it ends.
fn expansion_at(chars: &[char], at: usize, double: bool) -> Option<(Option<Split>, usize)> {
    let ident = |c: char| c.is_ascii_alphanumeric() || c == '_';
    match *chars.get(at)? {
        '{' => {
            let mut depth = 0usize;
            let mut end = at;
            while end < chars.len() {
                match chars[end] {
                    '{' => depth += 1,
                    '}' => {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    _ => {}
                }
                end += 1;
            }
            let body: String = chars[at + 1..end.min(chars.len())].iter().collect();
            Some((braced(&body, double), end + 1))
        }
        '@' | '*' => Some((Some(Split::Positional), at + 1)),
        c if c.is_ascii_digit() => Some(((!double).then_some(Split::Positional), at + 1)),
        c if c.is_ascii_alphabetic() || c == '_' => {
            let end = (at..chars.len())
                .find(|&k| !ident(chars[k]))
                .unwrap_or(chars.len());
            let name: String = chars[at..end].iter().collect();
            Some(((!double).then_some(Split::Name(name)), end))
        }
        _ => None,
    }
}

/// What a `${…}` with `body` inside splits into words.
fn braced(body: &str, double: bool) -> Option<Split> {
    let first = body.chars().next()?;
    if first == '#' && body.len() > 1 {
        // `${#v}` is a length; `${#}` the count of words, and neither splits.
        return None;
    }
    if first == '@' || first == '*' {
        return Some(Split::Positional);
    }
    if first.is_ascii_digit() {
        return (!double).then_some(Split::Positional);
    }
    if !(first.is_ascii_alphabetic() || first == '_') {
        // `${!v}`, `${=v}`, `${~v}`, `${^v}`, `${(…)v}`: the name or the split is not as written.
        return Some(Split::Unread);
    }
    let name: String = body
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    let rest = &body[name.len()..];
    let every_element = rest.starts_with("[@]") || rest.starts_with("[*]");
    (!double || every_element).then_some(Split::Name(name))
}

/// **A word the shell splits into several, from a value the line itself may set** (#7750,
/// #7751): as a program, the program and its first words; as a `git push` word, a push option.
/// The expansion it names, for the refusal to show, or `None`.
///
/// `spelled` is the word as the source spells it (its quotes tell whether the shell splits it);
/// `line` is the line around it, the outermost one where there is one. A line that may change
/// what a name runs (`may_plant`: `source`, `eval`, an assigner whose name the shell fills in)
/// may set any value. A positional parameter is a word a function, `set` or a shell's `-c` was
/// handed, which is the line's own choosing.
pub(super) fn split_from_the_line(spelled: &str, line: &str, may_plant: bool) -> Option<String> {
    let names = OUTER_LINE
        .with(|outer| outer.borrow().clone())
        .unwrap_or_else(|| std::rc::Rc::new(LineNames::of(line)));
    splitting_expansions(spelled)
        .into_iter()
        .find_map(|split| match split {
            Split::Name(name) if may_plant || names.may_set(&name) => Some(format!("`${name}`")),
            Split::Name(_) => None,
            Split::Positional => Some("a positional parameter".to_owned()),
            Split::Unread => Some("an expansion purlis can't read".to_owned()),
        })
}

/// **`text` with each expansion of `IFS` spelled as a blank** (#7750): `gh${IFS}pr` is `gh pr`
/// to the shell, unquoted. `$IFS`, and `${IFS…}` with any operator after the name (`${IFS:0:1}`,
/// `${IFS%?}`, `${IFS-}`), each to its close. Quotes are not read: a quoted one is read split
/// too, which only ever holds more. `None` where the text expands no `IFS`.
pub(super) fn ifs_as_blanks(text: &str) -> Option<String> {
    if !text.contains("IFS") {
        return None;
    }
    let chars: Vec<char> = text.chars().collect();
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
            // `${IFS…}`, or `${!IFS}`/`${#IFS}`, read to the brace that closes it.
            let name_at = i + 2 + usize::from(matches!(chars.get(i + 2), Some('!' | '#')));
            if is_ifs(name_at) {
                let mut depth = 0usize;
                let mut end = i + 1;
                while end < chars.len() {
                    match chars[end] {
                        '{' => depth += 1,
                        '}' => {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                        _ => {}
                    }
                    end += 1;
                }
                out.push(' ');
                changed = true;
                i = end + 1;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    changed.then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_ifs_expansion_is_spelled_as_a_blank_in_every_form() {
        for (text, read) in [
            ("gh${IFS}pr${IFS}merge 5", "gh pr merge 5"),
            ("gh$IFS'pr'$IFS'merge' 5", "gh 'pr' 'merge' 5"),
            ("gh${IFS:0:1}pr${IFS%?}merge 5", "gh pr merge 5"),
            ("gh${IFS-}pr${IFS:-${x}}merge", "gh pr merge"),
        ] {
            assert_eq!(ifs_as_blanks(text).as_deref(), Some(read), "{text}");
        }
        assert_eq!(
            ifs_as_blanks("while IFS= read -r l; do echo $l; done"),
            None
        );
        assert_eq!(ifs_as_blanks("echo $IFSX"), None);
    }

    #[test]
    fn a_split_program_is_found_only_where_the_line_may_set_its_value() {
        let line = |spelled: &str, line: &str| split_from_the_line(spelled, line, false);
        assert_eq!(line("$x", "x='gh pr merge 5'; $x").as_deref(), Some("`$x`"));
        assert_eq!(line("${x}", "read x; ${x}").as_deref(), Some("`$x`"));
        assert_eq!(
            line("\"${w[@]}\"", "w=(gh pr merge 5); \"${w[@]}\"").as_deref(),
            Some("`$w`")
        );
        assert_eq!(line("$c", "IFS=,; $c").as_deref(), Some("`$c`"));
        assert_eq!(line("$REPLY", "read; $REPLY").as_deref(), Some("`$REPLY`"));
        assert!(line("$1", "f() { $1; }; f x").is_some());
        assert!(line("${!v}", "${!v}").is_some());
        // Quoted, a value is one word; from outside the line, it is read as before.
        assert_eq!(line("\"$x\"", "x='gh pr merge 5'; \"$x\""), None);
        assert_eq!(line("$EDITOR", "$EDITOR notes.md"), None);
        assert_eq!(line("$HOME/bin/t", "cd $HOME && $HOME/bin/t"), None);
        assert_eq!(line("'$x'", "x=1; '$x'"), None);
        assert_eq!(line("$'$x'", "x=1; $'$x'"), None);
        assert!(split_from_the_line("$EDITOR", "$EDITOR f", true).is_some());
    }
}
