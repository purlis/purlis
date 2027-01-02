// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The allowlist of a chat's commit scan (SQ-17, ADR 0074 as amended): the findings
//! [`crate::diffscan`] lets through, and why.
//!
//! # Where an entry comes from
//!
//! - **charter's own**, the same in every repository ([`Allowlist::builtin`]): an email address
//!   in a file named `Cargo.toml`, `package.json`, `.mailmap`, `AUTHORS`, `CONTRIBUTORS` or
//!   `CHANGELOG` (the last three also as `.md` and `.txt`), which publish names on purpose. A
//!   repository turns them off with `[builtin] enabled = false` in its [`FILE`].
//! - **The repository's [`FILE`]**, committed and reviewed like code. Each entry names a rule
//!   (by its id, [`crate::secretshape::leak_rules`]) and the paths it covers, or one key by its
//!   fingerprint ([`fingerprint`]), and always says why.
//!
//! # An agent's own finding: a mistake guard, not a boundary
//!
//! **The file is read as it is at `HEAD`**, never from the working tree or the index, so an
//! entry a chat has written and not committed allows nothing. **A chat's `pre-commit` refuses a
//! commit that changes it** ([`crate::diffscan`]), and the Bash guard refuses the two ways past
//! `pre-commit` it can see cheaply (`commitguard`). The operator's own terminal is not armed,
//! so the ordinary way an entry takes effect is the operator's commit.
//!
//! **That holds against a mistake, not against an agent that means to get round it.** git moves
//! `HEAD` without a `pre-commit` in several ways: a fast-forward to a commit made elsewhere, a
//! revert, a reset or checkout to another commit, `commit-tree` with `update-ref`, and `am`,
//! which ADR 0074's V26b already records. Holding a chat to the allowlist its operator committed
//! is the sandbox's work (ADR 0067), and a follow-up there.

use sha2::{Digest, Sha256};

/// The allowlist's file, at the top of the repository, as messages name it. A repository may
/// hold it as `.purlis-scan-allow.toml` instead, which wins when it is there (RN-2a, V93e):
/// [`spellings`] is every name it goes by.
pub const FILE: &str = crate::names::SCAN_ALLOW.reads[0];

/// The name purlis gives an allowlist it writes where the repository has none.
pub(crate) const NEW_FILE: &str = crate::names::SCAN_ALLOW.write;

/// Every name the allowlist goes by, the one that wins first.
pub fn spellings() -> impl Iterator<Item = &'static str> {
    crate::names::SCAN_ALLOW.spellings()
}

/// Where an entry came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origin {
    /// charter's own, the same in every repository.
    Builtin,
    /// The repository's [`FILE`], its Nth `[[allow]]` (1-based).
    File(usize),
}

/// One entry: a rule in some paths, or one key, and why.
#[derive(Debug, Clone)]
pub struct Entry {
    /// The rule id it covers, or `None` for a fingerprint entry, which covers one key under
    /// whatever key rule found it.
    pub rule: Option<String>,
    /// The paths it covers, from the top of the repository. A rule entry always has at least
    /// one; a fingerprint entry may have none, which is every path.
    pub paths: Vec<glob::Pattern>,
    /// One key, by [`fingerprint`].
    pub fingerprint: Option<String>,
    /// Why, in the words of whoever wrote it.
    pub reason: String,
    pub origin: Origin,
}

/// What a finding is, for [`Allowlist::allowing`]: the rule, where, and the value's fingerprint.
#[derive(Debug, Clone, Copy)]
pub struct Seen<'a> {
    pub rule: &'a str,
    pub path: &'a str,
    pub fingerprint: &'a str,
}

/// The entries a repository's scan lets through, and what was wrong with its file.
#[derive(Debug, Clone)]
pub struct Allowlist {
    pub entries: Vec<Entry>,
    /// Each entry of [`FILE`] that was left out, and why. An entry that cannot be read allows
    /// nothing, so what it was meant to allow is still refused.
    pub problems: Vec<String>,
    /// Whether charter's own entries apply: `[builtin] enabled`, true unless the file says not.
    pub builtin: bool,
}

impl Default for Allowlist {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            problems: Vec::new(),
            builtin: true,
        }
    }
}

/// A value's fingerprint, as an entry names a key: `sha256:` and the hex of its SHA-256.
///
/// **Only a key is named this way.** A key is a long random run, and its SHA-256 says nothing
/// about it. Personal data is not: an email address or a card number can be recovered from its
/// hash by guessing, and an allowlist is committed, so a personal rule is let through by path,
/// never by fingerprint ([`crate::secretshape::is_personal`]).
pub fn fingerprint(value: &str) -> String {
    let digest = Sha256::digest(value.as_bytes());
    let hex: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("sha256:{hex}")
}

fn pattern(glob: &str) -> Option<glob::Pattern> {
    glob::Pattern::new(glob).ok()
}

fn options() -> glob::MatchOptions {
    glob::MatchOptions {
        case_sensitive: true,
        require_literal_separator: true,
        require_literal_leading_dot: false,
    }
}

/// Whether `glob` names `path`. `*` stays within one directory and `**` crosses them.
fn covers(glob: &glob::Pattern, path: &str) -> bool {
    glob.matches_with(path, options())
}

/// The file names charter's own entry covers, at any depth.
pub const BUILTIN_NAMES: [&str; 11] = [
    "Cargo.toml",
    "package.json",
    ".mailmap",
    "AUTHORS",
    "AUTHORS.md",
    "AUTHORS.txt",
    "CONTRIBUTORS",
    "CONTRIBUTORS.md",
    "CONTRIBUTORS.txt",
    "CHANGELOG",
    "CHANGELOG.md",
];

impl Allowlist {
    /// charter's own entry: an email address in a file named one of [`BUILTIN_NAMES`], at the
    /// top or in any directory. Never a key.
    pub fn builtin() -> Self {
        let paths = BUILTIN_NAMES
            .iter()
            .flat_map(|name| [(*name).to_owned(), format!("**/{name}")])
            .filter_map(|glob| pattern(&glob))
            .collect();
        Self {
            entries: vec![Entry {
                rule: Some("email".to_owned()),
                paths,
                fingerprint: None,
                reason: "authors and changelogs publish names and addresses on purpose".to_owned(),
                origin: Origin::Builtin,
            }],
            ..Self::default()
        }
    }

    /// The entries of a [`FILE`]'s text. An entry is left out, and said in
    /// [`Allowlist::problems`], when it has no `reason`; when it names neither a `rule` nor a
    /// `fingerprint`; when it names a rule charter does not have; when it has a `rule` and no
    /// `paths` (a repository-wide entry writes `paths = ["**"]`, which a reviewer sees); when it
    /// names a personal rule by fingerprint; or when a path is not a glob.
    pub fn parse(text: &str) -> Self {
        let mut out = Self::default();
        let table: toml::Table = match text.parse() {
            Ok(table) => table,
            Err(why) => {
                out.problems
                    .push(format!("{FILE} is not TOML, so it allows nothing: {why}"));
                return out;
            }
        };
        for key in table.keys() {
            if !["allow", "builtin"].contains(&key.as_str()) {
                out.problems
                    .push(format!("{FILE}: `{key}` is not a table purlis reads"));
            }
        }
        match table.get("builtin").map(|b| b.get("enabled")) {
            None => {}
            Some(Some(toml::Value::Boolean(enabled))) => out.builtin = *enabled,
            Some(_) => out.problems.push(format!(
                "{FILE}: `[builtin]` holds one key, `enabled = true|false`"
            )),
        }
        let Some(allow) = table.get("allow") else {
            return out;
        };
        let Some(allow) = allow.as_array() else {
            out.problems
                .push(format!("{FILE}: `allow` is not a list of [[allow]] tables"));
            return out;
        };
        for (at, item) in allow.iter().enumerate() {
            let n = at + 1;
            match entry(item, n) {
                Ok(entry) => out.entries.push(entry),
                Err(why) => out
                    .problems
                    .push(format!("{FILE}: entry {n} allows nothing: {why}")),
            }
        }
        out
    }

    /// A repository's allowlist: its file's entries, after charter's own unless the file turns
    /// them off.
    pub fn of(file: Allowlist) -> Self {
        if !file.builtin {
            return file;
        }
        let mut out = Self::builtin();
        out.entries.extend(file.entries);
        out.problems.extend(file.problems);
        out
    }

    /// The entry that lets `seen` through, or `None`. A fingerprint entry never lets a
    /// personal rule through, whatever its fingerprint.
    pub fn allowing(&self, seen: Seen<'_>) -> Option<&Entry> {
        self.entries.iter().find(|entry| {
            let rule = entry.rule.as_deref().is_none_or(|rule| rule == seen.rule);
            let path =
                entry.paths.is_empty() || entry.paths.iter().any(|glob| covers(glob, seen.path));
            let value = match entry.fingerprint.as_deref() {
                None => true,
                Some(print) => {
                    print == seen.fingerprint && !crate::secretshape::is_personal(seen.rule)
                }
            };
            rule && path && value
        })
    }
}

/// One `[[allow]]` table, read.
fn entry(item: &toml::Value, n: usize) -> Result<Entry, String> {
    let table = item.as_table().ok_or("it is not a table")?;
    let text = |key: &str| -> Result<Option<String>, String> {
        match table.get(key) {
            None => Ok(None),
            Some(toml::Value::String(value)) if !value.trim().is_empty() => {
                Ok(Some(value.trim().to_owned()))
            }
            Some(_) => Err(format!("`{key}` is not a word")),
        }
    };
    for key in table.keys() {
        if !["rule", "paths", "fingerprint", "reason"].contains(&key.as_str()) {
            return Err(format!("`{key}` is not a key an entry has"));
        }
    }
    let reason = text("reason")?.ok_or("it gives no `reason`")?;
    let rule = text("rule")?;
    let fingerprint = text("fingerprint")?;
    if rule.is_none() && fingerprint.is_none() {
        return Err("it names neither a `rule` nor a `fingerprint`".to_owned());
    }
    if let Some(rule) = &rule
        && !crate::secretshape::is_a_rule(rule)
    {
        return Err(format!(
            "`{rule}` is not a rule purlis has (`purlis scan --explain` names them)"
        ));
    }
    if let Some(print) = &fingerprint {
        if !(print.starts_with("sha256:") && print.len() == 7 + 64) {
            return Err("`fingerprint` is not one `purlis scan --explain` printed".to_owned());
        }
        if let Some(rule) = rule
            .as_deref()
            .filter(|r| crate::secretshape::is_personal(r))
        {
            return Err(format!(
                "`{rule}` is personal data, which is let through by `paths`, never by \
                 fingerprint: a hash of it can be reversed by guessing"
            ));
        }
    }
    let paths: Vec<glob::Pattern> = match table.get("paths") {
        None => Vec::new(),
        Some(toml::Value::Array(globs)) => globs
            .iter()
            .map(|glob| {
                glob.as_str()
                    .and_then(pattern)
                    .ok_or_else(|| format!("`paths` holds {glob}, which is not a glob"))
            })
            .collect::<Result<_, _>>()?,
        Some(_) => return Err("`paths` is not a list".to_owned()),
    };
    if rule.is_some() && paths.is_empty() {
        return Err(
            "a `rule` entry names its `paths`; for the whole repository, write `paths = [\"**\"]`"
                .to_owned(),
        );
    }
    Ok(Entry {
        rule,
        paths,
        fingerprint,
        reason,
        origin: Origin::File(n),
    })
}

/// Whether `path`, a file at the top of a repository, is the allowlist.
pub fn is_the_file(path: &str) -> bool {
    crate::names::SCAN_ALLOW.recognises(path)
}

/// Why an entry *Not a secret* added is there, which is also how one is told from an entry a
/// person wrote by hand ([`marked`]).
const MARKED: &str = "marked not a secret in purlis";

/// `text`, a committed allowlist or none, with the entry *Not a secret* adds (ADR 0141) at its end:
/// one value, by its fingerprint, in the one file at `path`.
pub(crate) fn with_entry(text: Option<&str>, path: &str, fingerprint: &str) -> String {
    let mut out = text.unwrap_or_default().to_owned();
    // Escaped, so a file named `[x].md` is itself and no pattern.
    let glob = toml::Value::String(glob::Pattern::escape(path));
    append(
        &mut out,
        &format!(
            "[[allow]]\nfingerprint = \"{fingerprint}\"\npaths = [{glob}]\nreason = \"{MARKED}\"\n"
        ),
    );
    out
}

/// Adds `entry` to the end of `text`, after an empty line.
fn append(text: &mut String, entry: &str) {
    if !text.is_empty() {
        if !text.ends_with('\n') {
            text.push('\n');
        }
        text.push('\n');
    }
    text.push_str(entry);
}

/// One value the person marked *Not a secret*: the file it is in, and its fingerprint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Marked {
    pub path: String,
    pub fingerprint: String,
}

/// The entries of `text` that *Not a secret* added, in their order.
fn marked_in(text: &str) -> Vec<Option<Marked>> {
    Allowlist::parse(text)
        .entries
        .into_iter()
        .map(|entry| match (entry.paths.as_slice(), entry.fingerprint) {
            ([one], Some(fingerprint)) if entry.reason == MARKED && entry.rule.is_none() => {
                Some(Marked {
                    path: unescaped(one.as_str()),
                    fingerprint,
                })
            }
            _ => None,
        })
        .collect()
}

/// The values the person marked *Not a secret* in the project at `root`, as `HEAD` has them: what
/// *Remove the entry* can take back.
pub fn marked(root: &std::path::Path) -> Vec<Marked> {
    crate::diffscan::allowlist_file_at(root, "HEAD")
        .map(|(_, text)| marked_in(&text).into_iter().flatten().collect())
        .unwrap_or_default()
}

/// A pattern [`glob::Pattern::escape`] wrote, as the path it was written from: each character a
/// pattern reads is alone in brackets.
fn unescaped(pattern: &str) -> String {
    let mut out = String::new();
    let mut rest = pattern;
    while let Some(c) = rest.chars().next() {
        let alone = rest
            .strip_prefix('[')
            .and_then(|inner| inner.chars().next().map(|one| (one, inner)))
            .and_then(|(one, inner)| Some((one, inner[one.len_utf8()..].strip_prefix(']')?)));
        match alone {
            Some((one, after)) => {
                out.push(one);
                rest = after;
            }
            None => {
                out.push(c);
                rest = &rest[c.len_utf8()..];
            }
        }
    }
    out
}

/// `text` without each entry *Not a secret* added for the value of `fingerprint` in the file at
/// `path`, or `None` where it has none.
pub(crate) fn without_entry(text: &str, path: &str, fingerprint: &str) -> Option<String> {
    let table: toml::Table = text.parse().ok()?;
    let gone: Vec<bool> = table
        .get("allow")?
        .as_array()?
        .iter()
        .map(|item| {
            entry(item, 1).is_ok_and(|entry| {
                entry.reason == MARKED
                    && entry.fingerprint.as_deref() == Some(fingerprint)
                    && matches!(entry.paths.as_slice(), [one] if unescaped(one.as_str()) == path)
            })
        })
        .collect();
    gone.contains(&true).then(|| without(text, &gone))?
}

/// `text` without the `[[allow]]` entries `gone` says, counted from the first. `None` where its
/// entries are not `[[allow]]` tables.
fn without(text: &str, gone: &[bool]) -> Option<String> {
    let mut doc: toml_edit::DocumentMut = text.parse().ok()?;
    if gone.contains(&true) {
        let entries = doc.get_mut("allow")?.as_array_of_tables_mut()?;
        for at in (0..gone.len()).rev().filter(|at| gone[*at]) {
            entries.remove(at);
        }
    }
    Some(doc.to_string())
}

/// **Two sides' changes of one allowlist, merged as a set of entries** (ADR 0141): what either
/// side has, less what either took out since `base`, so two machines that each add an entry both
/// save. The rest of the file (`[builtin]`) is of the side that changed it, and the remote's where
/// both did. A side that removed the file took out every entry it had.
///
/// **It always answers**, so no resolve folder ever holds this file: a side that is not TOML with
/// its entries as `[[allow]]` tables lets nothing through as it is, and the other side stands.
pub(crate) fn merged(base: &str, ours: &str, theirs: &str) -> String {
    let (Some(mine), Some(new)) = (Parts::of(ours), Parts::of(theirs)) else {
        let stands = if Parts::of(theirs).is_none() && Parts::of(ours).is_some() {
            ours
        } else {
            theirs
        };
        return stands.to_owned();
    };
    let was = Parts::of(base).unwrap_or_default();
    // The text kept is that of the side whose own part of the file stands.
    let (text, kept, other) = if new.rest == was.rest || new.rest == mine.rest {
        (ours, mine.entries, new.entries)
    } else {
        (theirs, new.entries, mine.entries)
    };
    let gone: Vec<bool> = kept
        .iter()
        .map(|entry| was.entries.contains(entry) && !other.contains(entry))
        .collect();
    let mut out = without(text, &gone).unwrap_or_else(|| text.to_owned());
    let mut added: Vec<toml::Value> = Vec::new();
    for entry in other {
        if !was.entries.contains(&entry) && !kept.contains(&entry) && !added.contains(&entry) {
            added.push(entry);
        }
    }
    for entry in added {
        let alone = toml::Table::from_iter([("allow".to_owned(), toml::Value::Array(vec![entry]))]);
        if let Ok(entry) = toml::to_string(&alone) {
            append(&mut out, &entry);
        }
    }
    out
}

/// An allowlist's file as [`merged`] reads it: its entries, and everything else in it.
#[derive(Default)]
struct Parts {
    entries: Vec<toml::Value>,
    rest: toml::Table,
}

impl Parts {
    /// `None` for a text that is not TOML, or whose `allow` is not `[[allow]]` tables, which no
    /// entry can be added to or taken from by its text.
    fn of(text: &str) -> Option<Self> {
        let mut rest: toml::Table = text.parse().ok()?;
        let entries = match rest.remove("allow") {
            None => Vec::new(),
            Some(entries) => {
                let doc: toml_edit::DocumentMut = text.parse().ok()?;
                doc.get("allow")?.as_array_of_tables()?;
                entries.as_array()?.clone()
            }
        };
        Some(Self { entries, rest })
    }
}

/// The entry `charter scan --explain` offers for a finding: its rule in its file.
pub fn suggested(rule: &str, path: &str) -> String {
    let quoted = glob::Pattern::escape(path)
        .replace('\\', "\\\\")
        .replace('"', "\\\"");
    format!(
        "[[allow]]\nrule = \"{rule}\"\npaths = [\"{quoted}\"]\nreason = \"<why this is not a leak>\"\n"
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn an_entry_names_any_rule_a_save_reports_and_a_path_that_reads_as_a_pattern() {
        for rule in ["credential-assignment", "jwt", "forge-token"] {
            let text = format!("[[allow]]\nrule = \"{rule}\"\npaths = [\"a\"]\nreason = \"x\"\n");
            let read = super::Allowlist::parse(&text);
            assert!(read.problems.is_empty(), "{rule}: {:?}", read.problems);
        }
        let print = super::fingerprint("one");
        for path in ["notes/[x].md", "a \"b\" *?.md", "plain.md"] {
            let text = super::with_entry(None, path, &print);
            let read = super::Allowlist::parse(&text);
            let seen = |path| super::Seen {
                rule: "jwt",
                path,
                fingerprint: &print,
            };
            assert!(read.allowing(seen(path)).is_some(), "{text}");
            assert!(read.allowing(seen("notes/x.md")).is_none(), "{text}");
            let marked: Vec<_> = super::marked_in(&text).into_iter().flatten().collect();
            assert_eq!(marked[0].path, path);
            assert_eq!(
                super::without_entry(&text, path, &print).as_deref(),
                Some("")
            );
        }
    }

    #[test]
    fn two_sides_entries_merge_as_a_set_and_a_removal_holds() {
        let one = |value: &str| super::with_entry(None, "a.md", &super::fingerprint(value));
        let base = [one("kept"), one("dropped")].join("\n");
        let ours = [one("kept"), one("dropped"), one("mine"), one("both")].join("\n");
        let theirs = [
            &one("kept"),
            &one("both"),
            &one("theirs"),
            "[builtin]\nenabled = false\n",
        ]
        .join("\n");
        for (ours, theirs) in [(&ours, &theirs), (&theirs, &ours)] {
            let merged = super::merged(&base, ours, theirs);
            let read = super::Allowlist::parse(&merged);
            assert!(read.problems.is_empty(), "{merged}");
            assert!(!read.builtin, "{merged}");
            let mut prints: Vec<_> = read
                .entries
                .into_iter()
                .filter_map(|e| e.fingerprint)
                .collect();
            let mut want = ["kept", "mine", "both", "theirs"]
                .map(super::fingerprint)
                .to_vec();
            prints.sort();
            want.sort();
            assert_eq!(prints, want, "{merged}");
        }
        // Both changed the rest, each its own way: the remote's. A side that is not TOML, or that
        // spells its entries another way, lets nothing through, and the other side stands.
        let off = "[builtin]\nenabled = false\n";
        let on = "[builtin]\nenabled = true\n";
        assert_eq!(super::merged("", off, on), on);
        for broken in ["not toml", "allow = [{ rule = \"jwt\" }]\n"] {
            assert_eq!(super::merged("", broken, &ours), ours);
            assert_eq!(super::merged("", &ours, broken), ours);
        }
        // A side that removed the file took out what it had, and the other's new entry stands.
        let left = super::merged(&base, "", &[base.as_str(), &one("new")].join("\n"));
        assert_eq!(super::Allowlist::parse(&left).entries.len(), 1, "{left}");
    }

    use super::*;

    fn seen<'a>(rule: &'a str, path: &'a str, print: &'a str) -> Seen<'a> {
        Seen {
            rule,
            path,
            fingerprint: print,
        }
    }

    #[test]
    fn an_author_email_in_a_manifest_mailmap_or_changelog_is_allowed_anywhere() {
        let builtin = Allowlist::builtin();
        for path in [
            "Cargo.toml",
            "crates/core/Cargo.toml",
            "package.json",
            "app/package.json",
            ".mailmap",
            "CHANGELOG.md",
            "docs/CHANGELOG",
            "AUTHORS",
            "CONTRIBUTORS.txt",
        ] {
            assert!(
                builtin.allowing(seen("email", path, "x")).is_some(),
                "{path}"
            );
        }
        assert!(
            builtin
                .allowing(seen("forge-token", "Cargo.toml", "x"))
                .is_none(),
            "only an address, never a key, in a manifest"
        );
    }

    #[test]
    fn the_builtin_names_are_exact_so_a_file_that_only_starts_like_one_is_not_covered() {
        let builtin = Allowlist::builtin();
        for path in [
            "src/main.rs",
            "CHANGELOG-draft.rs",
            "AUTHORSHIP.md",
            "Cargo.toml.bak",
            "workspaces/alpha/memory/note.md",
        ] {
            assert!(
                builtin.allowing(seen("email", path, "x")).is_none(),
                "{path}"
            );
        }
    }

    #[test]
    fn a_repository_can_turn_charters_own_entries_off() {
        let file = Allowlist::parse("[builtin]\nenabled = false\n");
        assert!(file.problems.is_empty(), "{:?}", file.problems);
        assert!(
            Allowlist::of(file)
                .allowing(seen("email", "Cargo.toml", "x"))
                .is_none()
        );
        assert!(
            Allowlist::of(Allowlist::parse(""))
                .allowing(seen("email", "Cargo.toml", "x"))
                .is_some()
        );
    }

    #[test]
    fn a_file_entry_allows_its_rule_in_its_paths_or_one_key_by_its_fingerprint() {
        let print = fingerprint("ghp_0123456789abcdefABCDEF");
        let file = Allowlist::parse(&format!(
            r#"
[[allow]]
rule = "email"
paths = ["docs/**"]
reason = "the docs name their authors"

[[allow]]
fingerprint = "{print}"
reason = "a revoked token in a fixture"
"#
        ));
        assert!(file.problems.is_empty(), "{:?}", file.problems);
        let by_path = file.allowing(seen("email", "docs/guide/intro.md", "other"));
        assert_eq!(by_path.map(|e| &e.origin), Some(&Origin::File(1)));
        assert!(
            file.allowing(seen("email", "src/lib.rs", "other"))
                .is_none()
        );
        let by_value = file.allowing(seen("forge-token", "src/lib.rs", &print));
        assert_eq!(by_value.map(|e| &e.origin), Some(&Origin::File(2)));
    }

    #[test]
    fn personal_data_is_never_let_through_by_fingerprint() {
        let print = fingerprint("4111 1111 1111 1111");
        let file = Allowlist::parse(&format!(
            "[[allow]]\nfingerprint = \"{print}\"\nreason = \"a test card\"\n"
        ));
        assert!(file.problems.is_empty(), "{:?}", file.problems);
        for rule in ["card-number", "email", "us-ssn"] {
            assert!(
                file.allowing(seen(rule, "src/lib.rs", &print)).is_none(),
                "{rule}"
            );
        }
        let named = Allowlist::parse(&format!(
            "[[allow]]\nrule = \"card-number\"\nfingerprint = \"{print}\"\nreason = \"x\"\n"
        ));
        assert!(named.entries.is_empty());
        assert!(
            named.problems[0].contains("personal data"),
            "{:?}",
            named.problems
        );
    }

    #[test]
    fn an_entry_that_would_allow_everything_or_cannot_be_read_allows_nothing() {
        let file = Allowlist::parse(
            r#"
[[allow]]
paths = ["**"]
reason = "everything"

[[allow]]
rule = "email"
paths = ["**"]

[[allow]]
rule = "no-such-rule"
paths = ["**"]
reason = "x"

[[allow]]
fingerprint = "md5:abc"
reason = "x"

[[allow]]
rule = "email"
paths = ["**"]
reason = "x"
secret = true

[[allow]]
rule = "private-key"
reason = "a key rule with no paths"
"#,
        );
        assert!(file.entries.is_empty(), "{:?}", file.entries);
        assert_eq!(file.problems.len(), 6, "{:?}", file.problems);
        assert!(file.problems[5].contains("paths"), "{:?}", file.problems);
        assert!(
            Allowlist::parse("not = [toml")
                .problems
                .first()
                .is_some_and(|p| p.contains("not TOML"))
        );
    }

    #[test]
    fn an_entry_can_cover_a_rule_only_a_save_asks() {
        for rule in ["credential-assignment", "jwt"] {
            let file = Allowlist::parse(&format!(
                "[[allow]]\nrule = \"{rule}\"\npaths = [\"docs/**\"]\nreason = \"examples\"\n"
            ));
            assert_eq!(file.problems, Vec::<String>::new(), "{rule}");
            let seen = |path| Seen {
                rule,
                path,
                fingerprint: "sha256:any",
            };
            assert!(file.allowing(seen("docs/a.md")).is_some(), "{rule}");
            assert!(file.allowing(seen("notes/a.md")).is_none(), "{rule}");
        }
    }

    #[test]
    fn a_fingerprint_is_the_sha256_of_the_value() {
        let print = fingerprint("ghp_0123456789abcdefABCDEF");
        assert!(print.starts_with("sha256:") && print.len() == 71);
        assert!(!print.contains("0123456789abcdefABCDEF"));
        assert_eq!(print, fingerprint("ghp_0123456789abcdefABCDEF"));
    }
}
