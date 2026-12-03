// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Tier 1: the allowlist near a vault** (ADR 0125, amended 2026-12-03).
//!
//! A line a tier-1 trigger fires on is refused as unreadable unless the whole of it is in one
//! small grammar: plain words, simple quotes, `;` `&&` `||`, plain redirections and the quoted
//! commit-message heredoc. A line that passes is still judged by the leak and commit arms, and
//! by tier 2: the allowlist decides only whether their reading of it can be trusted.
//!
//! The triggers are text predicates on the [`fold`]ed line with its quotes ignored, blind to
//! separators, so a quoted `;` cannot split them:
//!
//! - **a vault path:** `naming()` finds one, written out or hidden (`.charter/v*`,
//!   `.charter/$d`), or a state folder's name stands somewhere before a guarded name (the
//!   space-split rule: `".charter/workspaces/a b/../../vaults/f.json"`);
//! - **a hook skip:** a git word anywhere (its basename `git` or `git.exe`, after a `/`, a
//!   backslash or quotes), git's global options, the subcommand `commit`, and after it an `-n`
//!   cluster or `--no-v…`; or `-no-v` anywhere on the line;
//! - **a hooks directory:** a `git … commit` line that names `.git/…/hooks`, `.husky` or
//!   `hooksPath`;
//! - **git's config:** `git -c` of an alias, `core.hooksPath` or an include, `git config` of
//!   one, or an assignment of `GIT_CONFIG_PARAMETERS`, `GIT_CONFIG_COUNT` or `GIT_CONFIG_KEY_*`;
//!
//! `git cherry-pick`, `revert`, `merge`, `rebase` and `am` make commits without a pre-commit
//! hook, in their plain forms too, so they are no trigger: the allowlist could only refuse their
//! pipes and heredocs, which skip no hook. The ADR records the gap.
//!
//! The grammar is read once, in time in proportion to the line.

use std::sync::OnceLock;

use regex::Regex;
use unicode_normalization::UnicodeNormalization as _;

use super::{Naming, Quotes, naming, shape, state_names};

/// `text` as both tiers read it: every default-ignorable character dropped, then NFKC, lower
/// case, and NFKC again. That differs from Unicode's full `NFKC_Casefold` only where no ASCII
/// comes out, and every name the guard looks for is ASCII
/// (`fixtures/corpora/fold-to-ascii.txt` holds what each character folds to).
pub fn fold(text: &str) -> String {
    if text.is_ascii() {
        return text.to_ascii_lowercase();
    }
    let kept: String = text
        .chars()
        .filter(|c| !purlis_unicode::default_ignorable(*c))
        .collect();
    let lower = kept.nfkc().collect::<String>().to_lowercase();
    lower.nfkc().collect()
}

/// What makes a line held to the allowlist.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Trigger {
    /// It names a vault path, written out, hidden, or split by a blank.
    VaultPath,
    /// `git … commit … -n` or `--no-v…`: the commit arm.
    CommitHookSkip,
    /// `-no-v` anywhere.
    NoVerify,
    /// A `git … commit` line names a hooks directory.
    HooksDirectory,
    /// It sets git's config, an alias, its hooks path or an include.
    GitConfig,
}

impl Trigger {
    /// Every trigger, in the order a refusal names the first that fired.
    pub const ALL: [Trigger; 5] = [
        Trigger::VaultPath,
        Trigger::CommitHookSkip,
        Trigger::NoVerify,
        Trigger::HooksDirectory,
        Trigger::GitConfig,
    ];

    /// Its tally key.
    pub fn key(self) -> &'static str {
        match self {
            Trigger::VaultPath => "vault-path",
            Trigger::CommitHookSkip => "commit-hook-skip",
            Trigger::NoVerify => "no-verify",
            Trigger::HooksDirectory => "hooks-directory",
            Trigger::GitConfig => "git-config",
        }
    }

    /// The guard whose refusal it is: the leak guard's for a vault path, the commit guard's
    /// for the rest.
    pub fn guard(self) -> Guard {
        match self {
            Trigger::VaultPath => Guard::Leak,
            _ => Guard::Commit,
        }
    }

    /// What the line does, as the refusal says it.
    fn line_that(self) -> &'static str {
        match self {
            Trigger::VaultPath => "names a vault path",
            Trigger::CommitHookSkip | Trigger::NoVerify => "names a hook skip",
            Trigger::HooksDirectory => "changes a hooks directory before git commit",
            Trigger::GitConfig => "sets git's config, an alias or its hooks path",
        }
    }

    /// What the refusal tells a chat to keep plain.
    fn the_part(self) -> &'static str {
        match self {
            Trigger::VaultPath => "the vault",
            _ => "git",
        }
    }
}

/// The guard that answers for a trigger.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Guard {
    Leak,
    Commit,
}

/// The tier-1 triggers that fire on a line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Triggers {
    fired: [bool; 5],
    /// A git word stands with the subcommand `commit` after its global options.
    commit_line: bool,
}

impl Triggers {
    /// Whether `trigger` fired.
    pub fn has(&self, trigger: Trigger) -> bool {
        self.fired[trigger as usize]
    }

    /// Whether any trigger fired.
    pub fn any(&self) -> bool {
        self.fired.contains(&true)
    }

    /// The first trigger that fired, in [`Trigger::ALL`]'s order, of those `guard` answers for.
    pub fn first_for(&self, guard: Guard) -> Option<Trigger> {
        Trigger::ALL
            .into_iter()
            .find(|t| t.guard() == guard && self.has(*t))
    }

    /// The first trigger that fired, in [`Trigger::ALL`]'s order.
    pub fn first(&self) -> Option<Trigger> {
        Trigger::ALL.into_iter().find(|t| self.has(*t))
    }

    fn set(&mut self, trigger: Trigger) {
        self.fired[trigger as usize] = true;
    }
}

/// A line the allowlist refuses: the trigger that held it, the construct, and where.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub trigger: Trigger,
    /// The construct's tally key (`dollar`, `pipe`, `redirection-to-vault`, …).
    pub construct: &'static str,
    /// Its 1-based character position in the line.
    pub at: usize,
}

impl Refusal {
    /// The refusal's text. Its first seventy characters name the construct and the trigger, and
    /// never the position, so a tally of their prefix groups by what was refused.
    pub fn message(&self) -> String {
        format!(
            "purlis can't read `{construct}` with confidence on a line that {line_that}, at \
             character {at}. Near one, only plain words, simple quotes, `;` `&&` `||`, plain \
             redirections and the quoted commit-message heredoc (`\"$(cat <<'EOF'` … `EOF` … \
             `)\"`) are allowed. Put the command in a script file (Write) and run it, or split \
             it so the part naming {part} is plain. To hand a secret to a command, use \
             `purlis secret exec --env NAME=<key> -- <cmd>`.",
            construct = self.construct,
            line_that = self.trigger.line_that(),
            at = self.at,
            part = self.trigger.the_part(),
        )
    }
}

/// The allowlist's refusal of `cmd` for a trigger `guard` answers for, or `None` where no such
/// trigger fires or the line is in the grammar.
pub fn refusal(cmd: &str, guard: Guard) -> Option<Refusal> {
    let fired = triggers(cmd);
    let trigger = fired.first_for(guard)?;
    grammar(cmd, fired.commit_line)
        .err()
        .map(|(construct, at)| Refusal {
            trigger,
            construct,
            at: at + 1,
        })
}

/// Which tier-1 triggers fire on `cmd`.
pub fn triggers(cmd: &str) -> Triggers {
    let mut fired = Triggers::default();
    let folded = fold(cmd);
    let bare: String = folded
        .chars()
        .filter(|c| !matches!(c, '\'' | '"'))
        .collect();
    if naming(&shape(&folded, Quotes::Ignored)) != Naming::None || space_split(&bare) {
        fired.set(Trigger::VaultPath);
    }
    if bare.contains("-no-v") {
        fired.set(Trigger::NoVerify);
    }
    if git_config_env_re().is_match(&bare) {
        fired.set(Trigger::GitConfig);
    }
    let words = git_words(cmd);
    // Whether an `-n` cluster or `--no-v…` stands at a word or after it; whether a word names
    // a config key that moves the hooks or makes an alias, or hides what it names.
    let mut skip_after = vec![false; words.len() + 1];
    let mut config_after = vec![false; words.len() + 1];
    for k in (0..words.len()).rev() {
        let w = &words[k].folded;
        skip_after[k] = skip_after[k + 1] || n_cluster(w) || w.starts_with("--no-v");
        config_after[k] = config_after[k + 1]
            || ["alias.", "hookspath", "include.", "includeif."]
                .iter()
                .any(|key| w.contains(key));
    }
    for at in (0..words.len()).filter(|k| is_git(&words[*k].folded)) {
        let mut k = at + 1;
        while let Some(w) = words.get(k).filter(|w| w.folded.starts_with('-')) {
            let value = words.get(k + 1).map(|v| v.folded.as_str());
            let takes_value = matches!(
                w.folded.as_str(),
                "-c" | "--git-dir"
                    | "--work-tree"
                    | "--namespace"
                    | "--config-env"
                    | "--super-prefix"
                    | "--attr-source"
                    | "--list-cmds"
            );
            // `-c` (and not `-C`, a directory) sets a config key.
            let key = match (w.raw.as_str(), w.folded.as_str()) {
                ("-c", _) | (_, "--config-env") => value,
                (_, long) => long.strip_prefix("--config-env="),
            };
            if key.is_some_and(moves_the_hooks) {
                fired.set(Trigger::GitConfig);
            }
            k += 1 + usize::from(takes_value);
        }
        match words.get(k).map(|w| w.folded.as_str()) {
            Some("commit") => {
                fired.commit_line = true;
                if skip_after[k + 1] {
                    fired.set(Trigger::CommitHookSkip);
                }
            }
            Some("config") => {
                // The key, the first word after the options, hidden behind what the shell
                // decides; or a key that makes an alias, moves the hooks or includes a file.
                let key = words[k + 1..].iter().find(|w| !w.folded.starts_with('-'));
                if config_after[k + 1] || key.is_some_and(|w| hides(&w.folded)) {
                    fired.set(Trigger::GitConfig);
                }
            }
            _ => {}
        }
    }
    if fired.commit_line && hooks_dir_re().is_match(&bare) {
        fired.set(Trigger::HooksDirectory);
    }
    fired
}

/// A word of a line as the triggers read it: quotes and backslashes taken out.
struct GitWord {
    raw: String,
    folded: String,
}

/// The words of `cmd` with quotes and backslashes taken out, split at blanks and at every
/// character the shell or a brace splits on.
fn git_words(cmd: &str) -> Vec<GitWord> {
    cmd.split(|c: char| c.is_whitespace() || ";&|()<>`{},".contains(c))
        .map(|w| {
            w.chars()
                .filter(|c| !matches!(c, '\'' | '"' | '\\'))
                .collect::<String>()
        })
        .filter(|w| !w.is_empty())
        .map(|raw| GitWord {
            folded: fold(&raw),
            raw,
        })
        .collect()
}

/// Whether a word is git, by its basename.
fn is_git(word: &str) -> bool {
    let base = word.rsplit('/').next().unwrap_or(word);
    base == "git" || base == "git.exe"
}

/// Whether a word is a cluster of short options holding `n` (`-n`, `-anm`).
fn n_cluster(word: &str) -> bool {
    word.strip_prefix('-')
        .is_some_and(|rest| rest.contains('n') && rest.chars().all(|c| c.is_ascii_lowercase()))
}

/// Whether a word holds a character the shell decides.
fn hides(word: &str) -> bool {
    word.contains(['$', '`', '*', '?', '[', '{'])
}

/// Whether a config key set with `-c` or `--config-env` makes an alias, moves the hooks or
/// includes another file, or hides which key it is.
fn moves_the_hooks(setting: &str) -> bool {
    let key = setting.split('=').next().unwrap_or(setting);
    ["alias.", "core.hookspath", "include.", "includeif."]
        .iter()
        .any(|k| key.starts_with(k))
        || hides(key)
}

/// An assignment of the variables that replace git's config.
fn git_config_env_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"git_config_(?:parameters|count|key_[a-z0-9_]*)\+?=")
            .expect("the git config pattern compiles")
    })
}

/// A hooks directory: `.git/…/hooks` (a worktree's too), `.husky`, `hooksPath`.
fn hooks_dir_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"\.git/+(?:\S*/+)?hooks\b|\.husky\b|hookspath")
            .expect("the hooks directory pattern compiles")
    })
}

/// The guarded names the space-split rule looks for after a state folder's name.
const GUARDED_STEMS: [&str; 5] = ["vaults", "fingerprint", "vault-links", "browser", "active-"];

/// The space-split rule: a state folder's name, and anywhere after it a guarded name.
fn space_split(bare: &str) -> bool {
    let first = state_names()
        .iter()
        .filter_map(|name| {
            let name: String = name.iter().collect();
            bare.find(&name).map(|at| at + name.len())
        })
        .min();
    first.is_some_and(|from| GUARDED_STEMS.iter().any(|g| bare[from..].contains(g)))
}

/// `path` with `.` segments dropped and each `..` taking off the segment before it, as text.
fn canonical(path: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    for seg in path.split('/') {
        match seg {
            ".." if out.last().is_some_and(|last| !matches!(*last, "" | "..")) => {
                out.pop();
            }
            "." if !out.is_empty() => {}
            seg => out.push(seg),
        }
    }
    out.join("/")
}

/// Whether a target or a word, folded and canonical, names a vault path.
fn names_a_vault(text: &str) -> bool {
    let path = canonical(&fold(text));
    naming(&shape(&path, Quotes::Ignored)) != Naming::None || space_split(&path)
}

/// Whether a word, folded and canonical, names a hooks directory.
fn names_hooks(text: &str) -> bool {
    hooks_dir_re().is_match(&canonical(&fold(text)))
}

/// The variables whose assignment in front of a program changes how the shell or a program
/// it starts reads what follows.
const SHELL_VARS: &[&str] = &[
    "path",
    "ifs",
    "env",
    "bash_env",
    "zdotdir",
    "cdpath",
    "home",
    "pwd",
    "oldpwd",
    "ps1",
    "ps2",
    "ps3",
    "ps4",
    "prompt",
    "prompt_command",
    "shellopts",
    "bashopts",
    "globignore",
    "fpath",
    "bash_xtracefd",
    "module_path",
];

/// The program words refused: reserved words, builtins that run text or change parsing, and
/// attribute setters.
const REFUSED_PROGRAMS: &[&str] = &[
    // Reserved words.
    "if",
    "then",
    "elif",
    "else",
    "fi",
    "for",
    "while",
    "until",
    "do",
    "done",
    "case",
    "esac",
    "select",
    "function",
    "time",
    "in",
    "coproc",
    "repeat",
    "foreach",
    "end",
    // Builtins that run text or change parsing.
    "eval",
    "source",
    ".",
    "alias",
    "unalias",
    "trap",
    "exec",
    "let",
    "builtin",
    "command",
    "enable",
    "hash",
    "shopt",
    "set",
    "setopt",
    "unsetopt",
    "emulate",
    "zmodload",
    "autoload",
    "functions",
    "unfunction",
    "fc",
    "bind",
    "noglob",
    "nocorrect",
    // Attribute setters.
    "declare",
    "typeset",
    "local",
    "export",
    "readonly",
    "integer",
    "float",
];

/// The shells, matched on a word's folded basename.
const SHELLS: &[&str] = &[
    "sh", "bash", "zsh", "dash", "ksh", "mksh", "fish", "csh", "tcsh", "busybox",
];

/// Whether a word, or the part of it after its first `=`, is a shell, `eval` or `source`.
fn shell_or_eval(value: &str) -> bool {
    let folded = fold(value);
    let after = folded.split_once('=').map(|(_, v)| v);
    [Some(folded.as_str()), after]
        .into_iter()
        .flatten()
        .any(|part| {
            let base = part
                .trim_end_matches('/')
                .rsplit('/')
                .next()
                .unwrap_or(part)
                .trim_start_matches('-');
            SHELLS.contains(&base) || base == "eval" || base == "source"
        })
}

/// Whether a character may stand in a plain word.
fn plain(c: char) -> bool {
    c.is_ascii_alphanumeric() || "_./:=,@%+-".contains(c)
}

/// The tally key of a character the grammar does not allow outside quotes.
fn construct_of(c: char) -> &'static str {
    match c {
        '$' => "dollar",
        '`' => "backquote",
        '\\' => "backslash",
        '|' => "pipe",
        '&' => "background",
        '(' | ')' => "paren",
        '{' | '}' => "brace",
        '*' | '?' | '[' | ']' | '^' => "glob",
        '~' => "tilde",
        '!' => "bang",
        '#' => "comment",
        '\n' => "newline",
        c if !c.is_ascii() => "non-ascii",
        _ => "control",
    }
}

/// A refusal by the grammar: the construct's tally key and its 0-based character position.
type Refused = (&'static str, usize);

/// One word the grammar read.
struct Word {
    /// Where it starts.
    at: usize,
    /// Its text as written.
    raw: String,
    /// Its text with the quotes taken out.
    value: String,
    /// The quoted commit-message heredoc.
    idiom: bool,
}

/// Whether the whole of `cmd` is in the allowlist's grammar; or the construct that is not, and
/// where.
fn grammar(cmd: &str, commit_line: bool) -> Result<(), Refused> {
    let s: Vec<char> = cmd.chars().collect();
    if let Some(at) = s
        .iter()
        .position(|c| (c.is_ascii_control() && !matches!(c, '\t' | '\n')) || *c == '\u{7f}')
    {
        return Err(("control", at));
    }
    let mut read = Grammar {
        s,
        i: 0,
        commit_line,
    };
    read.line()
}

/// The grammar's reader.
struct Grammar {
    s: Vec<char>,
    i: usize,
    commit_line: bool,
}

/// What ended the last command.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Sep {
    /// Nothing yet: the line's start.
    Start,
    Semi,
    /// `&&` or `||`.
    Logic,
}

impl Grammar {
    fn at(&self, k: usize) -> Option<char> {
        self.s.get(self.i + k).copied()
    }

    fn rest_starts_with(&self, text: &str) -> bool {
        (self.i..)
            .zip(text.chars())
            .all(|(k, c)| self.s.get(k) == Some(&c))
    }

    /// `line = ws* [ list ] ws* [ ";" ws* ] EOF`.
    fn line(&mut self) -> Result<(), Refused> {
        let mut words: Vec<Word> = Vec::new();
        let mut items = 0usize;
        let mut sep = Sep::Start;
        let mut sep_at = 0usize;
        loop {
            while matches!(self.at(0), Some(' ' | '\t')) {
                self.i += 1;
            }
            let Some(c) = self.at(0) else {
                if items > 0 {
                    return self.command(&words);
                }
                return match sep {
                    Sep::Logic => Err(("empty-command", sep_at)),
                    Sep::Start | Sep::Semi => Ok(()),
                };
            };
            let next = self.at(1);
            match c {
                ';' | '&' | '|'
                    if matches!((c, next), (';', _) | ('&', Some('&')) | ('|', Some('|'))) =>
                {
                    if items == 0 {
                        return Err(("empty-command", self.i));
                    }
                    self.command(&words)?;
                    words.clear();
                    items = 0;
                    sep_at = self.i;
                    if c == ';' {
                        sep = Sep::Semi;
                        self.i += 1;
                    } else {
                        sep = Sep::Logic;
                        self.i += 2;
                    }
                }
                '&' if next == Some('>') => return Err(("redirection", self.i)),
                '<' | '>' => {
                    self.redirection()?;
                    items += 1;
                }
                d if d.is_ascii_digit() && matches!(next, Some('<' | '>')) => {
                    self.i += 1;
                    self.redirection()?;
                    items += 1;
                }
                ';' | '&' | '|' | '\n' => return Err((construct_of(c), self.i)),
                _ => {
                    let word = self.word(true)?;
                    if matches!(self.at(0), Some('<' | '>'))
                        && word.raw.len() > 1
                        && word.raw.chars().all(|c| c.is_ascii_digit())
                    {
                        // A descriptor of more than one digit.
                        return Err(("redirection", word.at));
                    }
                    words.push(word);
                    items += 1;
                }
            }
        }
    }

    /// A redirection, from its operator: `(">" | ">>" | "<") ws* word`, its target passing the
    /// target test, or `(">&" | "<&") digit`.
    fn redirection(&mut self) -> Result<(), Refused> {
        let at = self.i;
        if self.rest_starts_with("<<") {
            return Err(("heredoc", at));
        }
        if self.rest_starts_with("<>") || self.rest_starts_with(">|") {
            return Err(("redirection", at));
        }
        if self.rest_starts_with(">&") || self.rest_starts_with("<&") {
            self.i += 2;
            let digit = self.at(0).is_some_and(|c| c.is_ascii_digit());
            let ends = self
                .at(1)
                .is_none_or(|c| matches!(c, ' ' | '\t' | ';' | '&' | '|' | '<' | '>' | '\n'));
            if !(digit && ends) {
                return Err(("redirection", at));
            }
            self.i += 1;
            return Ok(());
        }
        self.i += if self.rest_starts_with(">>") { 2 } else { 1 };
        while matches!(self.at(0), Some(' ' | '\t')) {
            self.i += 1;
        }
        match self.at(0) {
            None | Some(';' | '&' | '|' | '<' | '>' | '\n' | '(') => {
                return Err(("redirection", at));
            }
            Some(_) => {}
        }
        let target = self.word(false)?;
        if names_a_vault(&target.value) {
            return Err(("redirection-to-vault", target.at));
        }
        if self.commit_line && names_hooks(&target.value) {
            return Err(("hook-directory", target.at));
        }
        Ok(())
    }

    /// One word: the commit-message idiom, where `idiom` allows it, or plain characters and
    /// simple quotes. It does not begin with `=`.
    fn word(&mut self, idiom: bool) -> Result<Word, Refused> {
        let at = self.i;
        if idiom && (self.rest_starts_with("\"$(cat <<'") || self.rest_starts_with("$(cat <<'")) {
            return self.idiom();
        }
        if self.at(0) == Some('=') {
            return Err(("zsh-equals", at));
        }
        let mut value = String::new();
        while let Some(c) = self.at(0) {
            match c {
                ' ' | '\t' | ';' | '&' | '|' | '<' | '>' | '\n' => break,
                '\'' => {
                    let open = self.i;
                    self.i += 1;
                    loop {
                        match self.at(0) {
                            None => return Err(("unclosed-quote", open)),
                            Some('\'') => break,
                            Some('$' | '`') => return Err(("dollar-in-single-quote", self.i)),
                            Some(c) => value.push(c),
                        }
                        self.i += 1;
                    }
                    self.i += 1;
                }
                '"' => {
                    let open = self.i;
                    self.i += 1;
                    loop {
                        match self.at(0) {
                            None => return Err(("unclosed-quote", open)),
                            Some('"') => break,
                            Some('$' | '`' | '\\') => {
                                return Err(("double-quote-not-simple", self.i));
                            }
                            Some(c) => value.push(c),
                        }
                        self.i += 1;
                    }
                    self.i += 1;
                }
                c if plain(c) => {
                    value.push(c);
                    self.i += 1;
                }
                c => return Err((construct_of(c), self.i)),
            }
        }
        Ok(Word {
            at,
            raw: self.s[at..self.i].iter().collect(),
            value,
            idiom: false,
        })
    }

    /// `idiom = Q "$(cat <<'" ID "'" NL { body-line NL } ID NL ")" Q`, Q a `"` on both sides
    /// or on neither, from its first character.
    fn idiom(&mut self) -> Result<Word, Refused> {
        let at = self.i;
        let malformed = Err(("idiom-malformed", at));
        let quoted = self.at(0) == Some('"');
        self.i += if quoted { 10 } else { 9 };
        let id_start = self.i;
        while self
            .at(0)
            .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            self.i += 1;
        }
        let id: String = self.s[id_start..self.i].iter().collect();
        if id.is_empty() || id.starts_with(|c: char| c.is_ascii_digit()) {
            return malformed;
        }
        if self.at(0) != Some('\'') || self.at(1) != Some('\n') {
            return malformed;
        }
        self.i += 2;
        // The body's lines, to the one that is the delimiter alone.
        loop {
            if self.i >= self.s.len() {
                return malformed;
            }
            let end = (self.i..self.s.len())
                .find(|k| self.s[*k] == '\n')
                .unwrap_or(self.s.len());
            let line_is_id = self.s[self.i..end].iter().copied().eq(id.chars());
            self.i = end;
            if line_is_id {
                break;
            }
            self.i += 1;
        }
        let close = if quoted { "\n)\"" } else { "\n)" };
        if !self.rest_starts_with(close) {
            return malformed;
        }
        self.i += close.chars().count();
        if self
            .at(0)
            .is_some_and(|c| !matches!(c, ' ' | '\t' | ';' | '&' | '|' | '<' | '>' | '\n'))
        {
            return malformed;
        }
        Ok(Word {
            at,
            raw: self.s[at..self.i].iter().collect(),
            value: String::new(),
            idiom: true,
        })
    }

    /// The checks over one command's words: its assignments, its program word, and every word.
    fn command(&self, words: &[Word]) -> Result<(), Refused> {
        let mut placed = false;
        for word in words {
            if !placed && !word.idiom {
                if let Some((name, append, value)) = assignment(&word.raw) {
                    if append {
                        return Err(("append-assignment", word.at));
                    }
                    if SHELL_VARS.contains(&name.to_ascii_lowercase().as_str()) {
                        return Err(("special-assignment", word.at));
                    }
                    if !value.chars().all(plain) {
                        return Err(("assignment-quoted", word.at));
                    }
                    self.every_word(word)?;
                    continue;
                }
                placed = true;
                if REFUSED_PROGRAMS.contains(&fold(&word.value).as_str()) {
                    return Err(("refused-program", word.at));
                }
            }
            self.every_word(word)?;
        }
        Ok(())
    }

    /// The checks over any word: no shell, `eval` or `source`, and on a commit line no hooks
    /// directory.
    fn every_word(&self, word: &Word) -> Result<(), Refused> {
        if word.idiom {
            return Ok(());
        }
        if shell_or_eval(&word.value) {
            return Err(("shell-or-eval-word", word.at));
        }
        if self.commit_line && names_hooks(&word.value) {
            return Err(("hook-directory", word.at));
        }
        Ok(())
    }
}

/// A word whose unquoted start is `NAME=` or `NAME+=`: its name, whether it appends, and the
/// value as written.
fn assignment(raw: &str) -> Option<(&str, bool, &str)> {
    let name_end = raw
        .char_indices()
        .find(|(_, c)| !(c.is_ascii_alphanumeric() || *c == '_'))
        .map_or(raw.len(), |(at, _)| at);
    let name = &raw[..name_end];
    if name.is_empty() || name.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let rest = &raw[name_end..];
    if let Some(value) = rest.strip_prefix("+=") {
        return Some((name, true, value));
    }
    rest.strip_prefix('=').map(|value| (name, false, value))
}

#[cfg(test)]
mod tests;
