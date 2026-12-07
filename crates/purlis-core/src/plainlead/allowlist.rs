// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Tier 1: the allowlist near a vault** (ADR 0125, amended 2026-12-03).
//!
//! A line a tier-1 trigger fires on is refused as unreadable unless the whole of it is in one
//! small grammar: plain words, simple quotes, `;` `&&` `||`, plain redirections and the quoted
//! commit-message heredoc, as `git commit -m`'s value and nowhere else. A line that passes is still judged by the leak and commit arms, and
//! by tier 2: the allowlist decides only whether their reading of it can be trusted.
//!
//! The triggers are text predicates on the [`fold`]ed line with its quotes ignored, blind to
//! separators, so a quoted `;` cannot split them. Each also reads the line with every
//! commit-message heredoc's body in its place, so a body cannot hide one, and git's words are
//! read twice, split blind and split as the shell splits, so a quoted blank cannot either:
//!
//! - **a vault path:** `naming()` finds one, written out or hidden (`.charter/v*`,
//!   `.charter/$d`), or a state folder's name stands somewhere before a guarded name (the
//!   space-split rule: `".charter/workspaces/a b/../../vaults/f.json"`);
//! - **a hook skip:** a git word anywhere (its basename `git` or `git.exe`, after a `/`, a
//!   backslash or quotes), git's global options, the subcommand `commit`, and after it an `-n`
//!   cluster or `--no-v…`; or git's own binary `git-commit`; or `-no-v` anywhere on the line;
//! - **a hooks directory:** a `git … commit` line that names `.git/…/hooks`, `.husky` or
//!   `hooksPath`;
//! - **git's config:** `git -c` of an alias, `core.hooksPath` or an include, `git config` of
//!   one, or an assignment of `GIT_CONFIG_PARAMETERS`, `GIT_CONFIG_COUNT` or `GIT_CONFIG_KEY_*`;
//!
//! **The hook-skip verdict** (#8821 round 3) comes before the grammar, for the commit guard:
//! a hook skip or a hooks setting found by the line's words alone is refused outright, with no
//! reading of git's options, the program in front of git or the line's grammar. The words are
//! the folded line with its quotes taken out, split blind, in order: a git word (basename
//! `git`, `git.exe` or `git-commit`, through any prefix), later the word `commit`, and later an
//! `-n` cluster or `--no-v` and anything after it; or a git word, later `-c`, `--config-env` or
//! `config`, and a key `core.hooksPath`, `include.*` or `includeIf.*`, or an `alias.` key whose
//! text holds `commit` and, later, an `-n` cluster or `--no-v…`; every word on one physical line
//! (a backslash-newline joins two). A command split across lines is left to round 2's trigger and
//! the grammar, which then refuses a quoted newline. Each round of review found a
//! reader that missed a skip; the verdict reads nothing a reader could get wrong. Its cost is
//! the lines that only mention a skip after `commit` (a message, a search), measured by the
//! replay.
//!
//! `git cherry-pick`, `revert`, `merge`, `rebase` and `am` make commits without a pre-commit
//! hook, in their plain forms too, so they are no trigger: the allowlist could only refuse their
//! pipes and heredocs, which skip no hook. The ADR records the gap.
//!
//! The grammar is read once, and the triggers walk each run of git's words once, in time in
//! proportion to the line.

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
    /// A git word stands with the subcommand `commit` after its global options, or with the
    /// word `commit` anywhere after it.
    commit_line: bool,
    /// What tier 1 refuses outright, and where, in the folded line.
    verdict: Option<(Verdict, usize)>,
    /// A git word and, later on the line across its physical lines, a word holding `commit`:
    /// the grammar refuses a quoted newline here, so a hook skip split across physical lines,
    /// which the verdict does not read, is held all the same.
    git_then_commit: bool,
}

impl Triggers {
    /// Whether `trigger` fired.
    pub fn has(&self, trigger: Trigger) -> bool {
        self.fired[trigger as usize]
    }

    /// What tier 1 refuses outright on the line, if anything.
    pub fn verdict(&self) -> Option<Verdict> {
        self.verdict.map(|(v, _)| v)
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
        if let Some(verdict) = Verdict::ALL.into_iter().find(|v| v.key() == self.construct) {
            return format!(
                "purlis refuses `{construct}` on a line that {line_that}: it names {names}, \
                 at character {at}, and no reading of the line is needed to refuse it. Commit \
                 with the hooks, and keep git's config out of the line. If a word only \
                 mentions it (a message, a search), put the text in a file and pass the file.",
                construct = self.construct,
                line_that = self.trigger.line_that(),
                names = verdict.names(),
                at = self.at,
            );
        }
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
    if guard == Guard::Commit
        && let Some((verdict, at)) = fired.verdict
    {
        return Some(Refusal {
            trigger: verdict.trigger(),
            construct: verdict.key(),
            at: at + 1,
        });
    }
    let trigger = fired.first_for(guard)?;
    grammar_of(cmd, &fired)
        .err()
        .map(|(construct, at)| Refusal {
            trigger,
            construct,
            at: at + 1,
        })
}

/// Which tier-1 triggers fire on `cmd`: on the line as written, and on the line with each
/// commit-message idiom's body in its place, so a body cannot hide one.
pub fn triggers(cmd: &str) -> Triggers {
    let mut fired = triggers_of(cmd);
    if let Some(spliced) = idiom_bodies_in_place(cmd) {
        let more = triggers_of(&spliced);
        for trigger in Trigger::ALL.into_iter().filter(|t| more.has(*t)) {
            fired.set(trigger);
        }
        fired.commit_line |= more.commit_line;
        fired.git_then_commit |= more.git_then_commit;
        // The verdict reads the line as written: a body is a message only as `git commit -m`'s
        // value, and the grammar refuses it anywhere else, held by the trigger fired here.
    }
    fired
}

/// The text an idiom opens with.
const IDIOM_OPENER: &str = "$(cat <<'";

/// `cmd` with each `$(cat <<'ID'` … `ID` … `)` replaced by its body, or `None` where it holds
/// none. A body is literal text, so it is copied as it stands, and an opener in it is text too.
fn idiom_bodies_in_place(cmd: &str) -> Option<String> {
    if !cmd.contains(IDIOM_OPENER) {
        return None;
    }
    // Where each line that could close a body starts, by its text, in order: a body's end is
    // found by one search, so the line is read once.
    let mut closers: std::collections::HashMap<&str, Vec<usize>> = Default::default();
    let mut start = 0usize;
    for line in cmd.split('\n') {
        if is_name(line) {
            closers.entry(line).or_default().push(start);
        }
        start += line.len() + 1;
    }
    let mut out = String::with_capacity(cmd.len());
    let mut copied = 0usize;
    let mut search = 0usize;
    while let Some(found) = cmd[search..].find(IDIOM_OPENER) {
        let open = search + found;
        let id_from = open + IDIOM_OPENER.len();
        search = id_from;
        let id_len = cmd[id_from..]
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(cmd.len() - id_from);
        let id = &cmd[id_from..id_from + id_len];
        if !is_name(id) || !cmd[id_from + id_len..].starts_with("'\n") {
            continue;
        }
        let body_from = id_from + id_len + 2;
        let Some(close) = closers.get(id).and_then(|starts| {
            starts
                .get(starts.partition_point(|s| *s < body_from))
                .copied()
        }) else {
            continue;
        };
        let after = close + id.len();
        if !cmd[after..].starts_with("\n)") {
            continue;
        }
        let body_to = close.saturating_sub(1).max(body_from);
        out.push_str(&cmd[copied..open]);
        out.push_str(&cmd[body_from..body_to]);
        copied = after + 2;
        search = copied;
    }
    out.push_str(&cmd[copied..]);
    Some(out)
}

/// Whether `text` is a shell name: a letter or `_`, then letters, digits and `_`.
fn is_name(text: &str) -> bool {
    text.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// [`triggers`] on one reading of the line.
fn triggers_of(cmd: &str) -> Triggers {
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
    // Three readings of the words, and a trigger any finds fires: split blind at every
    // separator, quoted or not, and split as the shell splits, so a quoted value of a global
    // option that holds a blank, `;` or `,` hides no subcommand; and split as the shell splits
    // with an empty quoted word and a `$(…)` in a word kept whole.
    walk_git(&git_words(cmd), &mut fired);
    walk_git(&shell_words(cmd, false), &mut fired);
    walk_git(&shell_words(cmd, true), &mut fired);
    let (found, commit, git_then_commit) = verdict(cmd);
    fired.commit_line |= commit;
    fired.git_then_commit |= git_then_commit;
    if let Some((verdict, _)) = found {
        fired.set(verdict.trigger());
        fired.verdict = found;
    }
    if fired.commit_line && hooks_dir_re().is_match(&bare) {
        fired.set(Trigger::HooksDirectory);
    }
    fired
}

/// The commit and config triggers over one reading of a line's words: each git word, its
/// global options, and its subcommand. Linear in the words.
fn walk_git(words: &[GitWord], fired: &mut Triggers) {
    // Whether an `-n` cluster or `--no-v…` stands at a word or after it; whether a word names
    // a config key that moves the hooks or makes an alias; and the first word at or after it
    // that is no option.
    let mut skip_after = vec![false; words.len() + 1];
    let mut config_after = vec![false; words.len() + 1];
    let mut key_at = vec![None; words.len() + 1];
    for k in (0..words.len()).rev() {
        let w = &words[k].folded;
        skip_after[k] = skip_after[k + 1] || n_cluster(w) || w.starts_with("--no-v");
        config_after[k] = config_after[k + 1]
            || ["alias.", "hookspath", "include.", "includeif."]
                .iter()
                .any(|key| w.contains(key));
        key_at[k] = if w.starts_with('-') {
            key_at[k + 1]
        } else {
            Some(k)
        };
    }
    // A `git` word among another's global options reads on from where that one does, so it is
    // not walked again: a run of `git -c git -c …` is walked once.
    let mut walked_to = 0usize;
    for at in 0..words.len() {
        let (sub, args) = match git_program(&words[at].folded) {
            None => continue,
            Some(None) if at < walked_to => continue,
            // `git-commit`, git's own binary for a subcommand, takes no global options.
            Some(Some(sub)) => (sub, at + 1),
            Some(None) => {
                let mut k = at + 1;
                while let Some(w) = words.get(k).filter(|w| w.folded.starts_with('-')) {
                    let value = words.get(k + 1).map(|v| v.folded.as_str());
                    // `-c` (and not `-C`, a directory) sets a config key, its value apart or
                    // joined.
                    let key = match (w.raw.as_str(), w.folded.as_str()) {
                        ("-c", _) | (_, "--config-env") => value,
                        (raw, folded) if raw.starts_with("-c") => folded.strip_prefix("-c"),
                        (_, long) => long.strip_prefix("--config-env="),
                    };
                    if key.is_some_and(moves_the_hooks) {
                        fired.set(Trigger::GitConfig);
                    }
                    k += 1 + usize::from(takes_a_value(&w.folded));
                }
                walked_to = k;
                match words.get(k) {
                    Some(w) => (w.folded.as_str(), k + 1),
                    None => continue,
                }
            }
        };
        match sub {
            "commit" => {
                fired.commit_line = true;
                if skip_after[args] {
                    fired.set(Trigger::CommitHookSkip);
                }
            }
            "config" => {
                // The key, the first word after the options, hidden behind what the shell
                // decides; or a key that makes an alias, moves the hooks or includes a file.
                let key = key_at[args].map(|k| &words[k]);
                if config_after[args] || key.is_some_and(|w| hides(&w.folded)) {
                    fired.set(Trigger::GitConfig);
                }
            }
            _ => {}
        }
    }
}

/// What tier 1 refuses outright, with no reading of the line's grammar (#8821 round 3): a
/// hook skip or a hooks setting found by its words alone, in order, anywhere on the line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// A git word, later the word `commit`, and later an `-n` cluster or `--no-v…`.
    HookSkip,
    /// A git word, later `-c`, `--config-env` or `config`, then an `alias.` key, and later
    /// `commit` and an `-n` cluster or `--no-v…`.
    AliasSkipsHooks,
    /// A git word, later `-c`, `--config-env` or `config`, then a key that moves the hooks or
    /// includes a file: `core.hooksPath`, `include.*`, `includeIf.*`.
    ConfigMovesHooks,
}

impl Verdict {
    /// Every verdict.
    pub const ALL: [Verdict; 3] = [
        Verdict::HookSkip,
        Verdict::AliasSkipsHooks,
        Verdict::ConfigMovesHooks,
    ];

    /// Its tally key, the refusal's construct.
    pub fn key(self) -> &'static str {
        match self {
            Verdict::HookSkip => "hook-skip",
            Verdict::AliasSkipsHooks => "alias-skips-hooks",
            Verdict::ConfigMovesHooks => "config-moves-hooks",
        }
    }

    /// The trigger it answers as.
    pub fn trigger(self) -> Trigger {
        match self {
            Verdict::HookSkip => Trigger::CommitHookSkip,
            Verdict::AliasSkipsHooks | Verdict::ConfigMovesHooks => Trigger::GitConfig,
        }
    }

    /// What the line names, as the refusal says it.
    fn names(self) -> &'static str {
        match self {
            Verdict::HookSkip => "git, then `commit`, then `-n` or `--no-v…` (any abbreviation)",
            Verdict::AliasSkipsHooks => {
                "git, then a config alias whose text holds `commit` and `-n` or `--no-v…`"
            }
            Verdict::ConfigMovesHooks => {
                "git, then a config key that moves the hooks or includes a file \
                 (`core.hooksPath`, `include.*`, `includeIf.*`)"
            }
        }
    }
}

/// A word of the line as the verdict reads it: folded, its quotes taken out (and `$` in front
/// of a quote), split blind at blanks and the shell's separators, quoted or not; with its
/// backslashes taken out, and its basename read with a backslash as a `/` too.
struct VerdictWord {
    /// 0-based character position of its first character in the folded line.
    at: usize,
    /// Which physical line of the command it stands on, a backslash-newline joining two.
    line: usize,
    text: String,
    /// `text` with each backslash as a `/`, for a basename.
    path: String,
}

/// The line's words as the verdict reads them. Linear in the line.
fn verdict_words(cmd: &str) -> Vec<VerdictWord> {
    // A backslash-newline joins two physical lines into one; two blanks keep the positions.
    let folded: Vec<char> = fold(&cmd.replace("\\\n", "  ")).chars().collect();
    let mut words = Vec::new();
    let mut at = 0usize;
    let mut line = 0usize;
    let mut text = String::new();
    let mut path = String::new();
    for (k, &c) in folded.iter().enumerate() {
        if c.is_whitespace() || ";&|()<>`{},".contains(c) {
            if !text.is_empty() || !path.is_empty() {
                words.push(VerdictWord {
                    at,
                    line,
                    text: std::mem::take(&mut text),
                    path: std::mem::take(&mut path),
                });
            }
            if c == '\n' {
                line += 1;
            }
            at = k + 1;
            continue;
        }
        match c {
            '\'' | '"' => {}
            '$' if matches!(folded.get(k + 1), Some('\'' | '"')) => {}
            '\\' => path.push('/'),
            c => {
                text.push(c);
                path.push(c);
            }
        }
        if text.is_empty() && path.is_empty() {
            at = k + 1;
        }
    }
    if !text.is_empty() || !path.is_empty() {
        words.push(VerdictWord {
            at,
            line,
            text,
            path,
        });
    }
    words
}

/// Whether a word is git or `git-commit`, by its basename, read with and without its
/// backslashes.
fn verdict_git(word: &VerdictWord) -> Option<bool> {
    [word.text.as_str(), word.path.as_str()]
        .into_iter()
        .find_map(|w| match git_program(w) {
            Some(None) => Some(false),
            Some(Some("commit")) => Some(true),
            _ => None,
        })
}

/// Whether a word asks `git commit` to skip its hooks, in any spelling git takes: an `-n`
/// cluster, or `--no-v` and anything after it.
fn skips_hooks(word: &str) -> bool {
    n_cluster(word) || word.starts_with("--no-v")
}

/// What tier 1 refuses outright on `cmd`, and the 0-based position, in the folded line, of the
/// word that settled it; whether a git word has the word `commit` after it on one physical
/// line; and whether a git word has a word holding `commit` after it anywhere on the command.
/// Every word of a verdict stands on one physical line (a backslash-newline joins two): a
/// command split across lines is left to round 2's trigger and the grammar, which refuses a
/// quoted newline there. One walk over the words.
fn verdict(cmd: &str) -> (Option<(Verdict, usize)>, bool, bool) {
    let words = verdict_words(cmd);
    let mut git = false;
    let mut commit = false;
    let mut config = false;
    let mut alias = false;
    let mut alias_commit = false;
    let mut found = None;
    let mut on_a_line = false;
    let mut git_anywhere = false;
    let mut git_then_commit = false;
    let mut line = 0usize;
    for word in &words {
        let w = word.text.as_str();
        git_then_commit |= git_anywhere && w.contains("commit");
        if word.line != line {
            line = word.line;
            on_a_line |= commit;
            (git, commit, config, alias, alias_commit) = (false, false, false, false, false);
        }
        if found.is_none() && commit && skips_hooks(w) {
            found = Some((Verdict::HookSkip, word.at));
        }
        if found.is_none() && alias_commit && skips_hooks(w) {
            found = Some((Verdict::AliasSkipsHooks, word.at));
        }
        if let Some(is_commit) = verdict_git(word) {
            git = true;
            git_anywhere = true;
            git_then_commit |= is_commit;
            commit |= is_commit;
            continue;
        }
        if !git {
            continue;
        }
        if w == "commit" {
            commit = true;
        }
        if alias && w.contains("commit") {
            alias_commit = true;
        }
        // `-c` (folded, so `-C` too) or `--config-env`, apart from its key or joined to it, or
        // `config`; and the key.
        let key = if let Some(joined) = w.strip_prefix("--config-env") {
            config = true;
            joined.strip_prefix('=')
        } else if let Some(joined) = w.strip_prefix("-c") {
            config = true;
            Some(joined)
        } else if w == "config" {
            config = true;
            None
        } else if config {
            Some(w)
        } else {
            None
        };
        let Some(key) = key.filter(|k| !k.is_empty()) else {
            continue;
        };
        let name = key.split('=').next().unwrap_or(key);
        if ["core.hookspath", "include.", "includeif."]
            .iter()
            .any(|k| name.starts_with(k))
        {
            found = found.or(Some((Verdict::ConfigMovesHooks, word.at)));
        }
        if name.starts_with("alias.") {
            alias = true;
            alias_commit |= key.contains("commit");
        }
    }
    (found, on_a_line || commit, git_then_commit)
}

/// Whether a global option of git takes the next word as its value.
fn takes_a_value(option: &str) -> bool {
    matches!(
        option,
        "-c" | "--git-dir"
            | "--work-tree"
            | "--namespace"
            | "--config-env"
            | "--super-prefix"
            | "--attr-source"
            | "--shallow-file"
            | "--list-cmds"
    )
}

/// A word of a line as the triggers read it: quotes and backslashes taken out.
struct GitWord {
    raw: String,
    folded: String,
}

impl GitWord {
    fn of(raw: String) -> GitWord {
        GitWord {
            folded: fold(&raw),
            raw,
        }
    }
}

/// The words of `cmd` with quotes and backslashes taken out, split at blanks and at every
/// character the shell or a brace splits on, inside quotes too.
fn git_words(cmd: &str) -> Vec<GitWord> {
    cmd.split(|c: char| c.is_whitespace() || ";&|()<>`{},".contains(c))
        .map(|w| {
            w.chars()
                .filter(|c| !matches!(c, '\'' | '"' | '\\'))
                .collect::<String>()
        })
        .filter(|w| !w.is_empty())
        .map(GitWord::of)
        .collect()
}

/// The words of `cmd` as the shell splits them: a quote holds blanks and separators in its
/// word, a backslash takes the next character as it is, and a backslash and newline join.
/// Quotes and backslashes are taken out.
///
/// `whole` reads two more things as the shell does (#8821 round 3): a word of quotes alone
/// (`''`) is a word, and a `(` inside a word (`$(pwd)`) opens a part of it that blanks and
/// separators do not end. Without it, the reading is round 2's, and both are walked, so neither
/// hides what the other finds.
fn shell_words(cmd: &str, whole: bool) -> Vec<GitWord> {
    let mut words = Vec::new();
    let mut word = String::new();
    // Whether the word so far holds a quote, read `whole`: `''` is a word.
    let mut started = false;
    let mut quote: Option<char> = None;
    // How deep the word is in parentheses it opened (`$(pwd)`): blanks and separators there
    // are the substitution's, and do not end the word.
    let mut depth = 0usize;
    let mut chars = cmd.chars();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some('"') | None, '\\') => {
                started |= whole;
                match chars.next() {
                    Some('\n') | None => {}
                    Some(next) => word.push(next),
                }
            }
            (Some(_), c) => word.push(c),
            (None, '\'' | '"') => {
                started |= whole;
                quote = Some(c);
            }
            (None, '(') if whole && (started || !word.is_empty()) => {
                depth += 1;
                word.push(c);
            }
            (None, ')') if depth > 0 => {
                depth -= 1;
                word.push(c);
            }
            (None, c) if depth == 0 && (c.is_whitespace() || ";&|()<>`".contains(c)) => {
                if started || !word.is_empty() {
                    words.push(GitWord::of(std::mem::take(&mut word)));
                }
                started = false;
            }
            (None, c) => word.push(c),
        }
    }
    if started || !word.is_empty() {
        words.push(GitWord::of(word));
    }
    words
}

/// Whether a word is git, by its basename (`git`, `git.exe`): `Some(None)`; or git's own
/// binary for a subcommand (`git-commit`, `git-commit.exe`): `Some(Some(subcommand))`.
fn git_program(word: &str) -> Option<Option<&str>> {
    let base = word.rsplit('/').next().unwrap_or(word);
    let base = base.strip_suffix(".exe").unwrap_or(base);
    if base == "git" {
        return Some(None);
    }
    base.strip_prefix("git-")
        .filter(|sub| !sub.is_empty())
        .map(Some)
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
    // zsh's precommand modifier that runs a command as a login shell would.
    "-",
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
#[cfg(test)]
fn grammar(cmd: &str, commit_line: bool) -> Result<(), Refused> {
    read_grammar(cmd, commit_line, false)
}

/// [`grammar`] as the triggers that fired on `cmd` ask: with a quoted newline refused on a
/// line where a git word has `commit` after it (#8821 round 3).
fn grammar_of(cmd: &str, fired: &Triggers) -> Result<(), Refused> {
    read_grammar(cmd, fired.commit_line, fired.git_then_commit)
}

/// The grammar's reading of `cmd`.
fn read_grammar(cmd: &str, commit_line: bool, quoted_newline: bool) -> Result<(), Refused> {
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
        quoted_newline,
    };
    read.line()
}

/// The grammar's reader.
struct Grammar {
    s: Vec<char>,
    i: usize,
    commit_line: bool,
    /// Whether a newline inside quotes is refused.
    quoted_newline: bool,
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
        let mut reading = Reading::Front;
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
                    reading = Reading::Front;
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
                    let word = self.word(reading == Reading::Commit(true))?;
                    reading = reading.after(&word);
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

    /// One word: the commit-message idiom, where `message` says the word is `git commit -m`'s
    /// value, or plain characters and simple quotes. It does not begin with `=`.
    fn word(&mut self, message: bool) -> Result<Word, Refused> {
        let at = self.i;
        if message && self.rest_starts_with("\"$(cat <<'") {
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
                            Some('\n') if self.quoted_newline => {
                                return Err(("newline-in-quote", self.i));
                            }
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
                            Some('\n') if self.quoted_newline => {
                                return Err(("newline-in-quote", self.i));
                            }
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

    /// `idiom = '"$(cat <<'' ID "'" NL { body-line NL } ID NL ')"'`, from its first character.
    /// Only `git commit -m`'s value is read as one: anywhere else it is a substitution.
    fn idiom(&mut self) -> Result<Word, Refused> {
        let at = self.i;
        let malformed = Err(("idiom-malformed", at));
        self.i += "\"$(cat <<'".chars().count();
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
        let close = "\n)\"";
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

/// Where a command's words have got to, as far as the commit-message idiom needs: only the
/// word after `git commit … -m` may be one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reading {
    /// In front of the program: assignments only so far.
    Front,
    /// After git, in its global options; `true` where the next word is an option's value.
    Globals(bool),
    /// After `git commit`; `true` where the last word was `-m`, written plainly.
    Commit(bool),
    /// Any other command.
    Other,
}

impl Reading {
    /// Where the command has got to with `word` read.
    fn after(self, word: &Word) -> Reading {
        let folded = fold(&word.value);
        match self {
            Reading::Front if !word.idiom && assignment(&word.raw).is_some() => Reading::Front,
            Reading::Front => match git_program(&folded) {
                Some(None) => Reading::Globals(false),
                Some(Some("commit")) => Reading::Commit(false),
                _ => Reading::Other,
            },
            Reading::Globals(true) => Reading::Globals(false),
            Reading::Globals(false) if folded.starts_with('-') => {
                Reading::Globals(takes_a_value(&folded))
            }
            Reading::Globals(false) if folded == "commit" => Reading::Commit(false),
            Reading::Commit(_) => Reading::Commit(word.raw == "-m"),
            Reading::Globals(false) | Reading::Other => Reading::Other,
        }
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
