// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The files a save holds back, for a window that says so** (ADR 0141): each file's path from
//! the top of the project, why it is held back, and, for one that looks like it holds a secret,
//! every value the scan found: its line, its kind, how sure the scan is, and what it matched with
//! the value hidden. **Never the value**: what is here is drawn in a window, written to the save
//! journal and sent to every reader of the standing.
//!
//! [`holding`] is the one question the save and the standing both ask, of the files on disk and
//! the allowlist at `HEAD`, so a file is named here exactly when a save holds it back, and a save
//! knows it before it hands git any of the file. The file and its name are whatever a chat wrote:
//! a path is said through [`shown::readable`], and [`file_of`] opens only a file this reading
//! names.

use std::cell::OnceCell;
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use crate::secretshape::{Certainty, Sighting};
use crate::shown;

/// Why a save holds a file back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeldFor {
    /// It holds what looks like a secret ([`HeldFile::found`]): the one reason a person can answer
    /// with *Not a secret*.
    Value,
    /// It is the scan's allowlist, which no save takes ([`super::ALLOWLIST_CHANGED`]).
    Allowlist,
    /// It is a link in memory or refs.
    Link,
    /// It is reached through a link that leads out of the project.
    Outside,
    /// purlis cannot read what would be committed, so it cannot say what is in it.
    Unreadable,
    /// It is new and this many bytes, more than purlis reads ([`super::SCAN_LIMIT`]): the person
    /// may include it or ignore it ([`super::heldacts`]).
    Large(u64),
}

impl HeldFor {
    /// The word the journal and the window carry.
    pub fn word(self) -> &'static str {
        match self {
            HeldFor::Value => "value",
            HeldFor::Allowlist => "allowlist",
            HeldFor::Link => "link",
            HeldFor::Outside => "outside",
            HeldFor::Unreadable => "unreadable",
            HeldFor::Large(_) => "large",
        }
    }

    /// Why, as a clause after the file's name.
    pub fn said(self) -> String {
        let said = match self {
            HeldFor::Value => "it looks like it holds a secret",
            HeldFor::Allowlist => super::ALLOWLIST_CHANGED,
            HeldFor::Link => {
                "it is a link, and what a save commits for one is the link rather than the text \
                 purlis would have read"
            }
            HeldFor::Outside => "it leads out of the project, so purlis will not read it",
            HeldFor::Unreadable => {
                "purlis could not read what would be saved for it, so it will not commit it \
                 unexamined"
            }
            HeldFor::Large(size) => {
                return format!(
                    "it is new and {}, and purlis reads no file over 10 MB",
                    crate::browserfiles::bytes_said(size)
                );
            }
        };
        said.to_owned()
    }
}

/// One value in a held file that looks like a secret, and that no allowlist entry lets through.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// The 1-based line the value starts on, or `None` for one read only through the file's
    /// escapes.
    pub line: Option<usize>,
    /// The kind of value, in the scan's words (`credential assignment`, `JWT`).
    pub kind: &'static str,
    /// How sure the scan is that it is a credential.
    pub certainty: Certainty,
    /// What the scan matched, with the value hidden ([`crate::secretshape::found_and_shown`]).
    pub shown: Option<String>,
    /// What names this value when the person says it is *Not a secret* ([`mark_of`]).
    pub mark: String,
    /// Whether the value looks random, as real keys do.
    pub random: bool,
}

/// One changed file a save holds back, and why: its content stays on disk, it is not left
/// staged, and what `HEAD` has of it stays committed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldFile {
    /// From the top of the project, as the standing's `changed` names it.
    pub path: String,
    pub reason: HeldFor,
    /// Every value it is held back for, in the scan's order; empty for any reason but
    /// [`HeldFor::Value`].
    pub found: Vec<Finding>,
    /// The name `HEAD` has it under, where it was moved or renamed: that name stays committed
    /// until the file is settled, so no commit drops the file.
    pub was: Option<String>,
}

impl HeldFile {
    /// `path` held back for `reason`, which is no value in it.
    pub(crate) fn whole(path: &str, reason: HeldFor) -> Self {
        Self {
            path: path.to_owned(),
            reason,
            found: Vec::new(),
            was: None,
        }
    }

    /// `path` held back for each of `found`, what no allowlist entry lets through in it. `None`
    /// where there is none.
    pub(super) fn of(path: &str, found: &[&Sighting]) -> Option<Self> {
        (!found.is_empty()).then(|| Self {
            path: path.to_owned(),
            reason: HeldFor::Value,
            found: found
                .iter()
                .map(|one| Finding {
                    line: one.line,
                    kind: one.kind,
                    certainty: one.certainty,
                    shown: one.shown.clone(),
                    mark: mark_of(path, one),
                    random: one.random,
                })
                .collect(),
            was: None,
        })
    }

    /// The finding the scan is surest of, the first of those: what speaks for the file. `None`
    /// for a file held back for no value.
    pub fn surest(&self) -> Option<&Finding> {
        self.found
            .iter()
            .find(|one| one.certainty == Certainty::Definite)
            .or_else(|| self.found.first())
    }

    /// The save journal's record of it.
    pub(super) fn json(&self) -> serde_json::Value {
        let mut line = serde_json::json!({
            "path": self.path,
            "reason": self.reason.word(),
            "was": self.was,
            "found": self
                .found
                .iter()
                .map(|one| {
                    serde_json::json!({
                        "line": one.line,
                        "kind": one.kind,
                        "certainty": one.certainty.word(),
                    })
                })
                .collect::<Vec<_>>(),
        });
        if let HeldFor::Large(size) = self.reason {
            line["size"] = size.into();
        }
        line
    }
}

/// What a save holds back, and what waits with it ([`holding`]).
#[derive(Debug, Default)]
pub(super) struct Holding {
    /// Each file held back, in the order asked, the memory indexes last.
    pub(super) files: Vec<HeldFile>,
    /// The changed paths no save commits while those are held: the old name of a file that was
    /// moved, and a memory index whose only change is the line of a held memory.
    pub(super) waiting: Vec<String>,
    /// Each memory index that lists a held memory and has another change: what a save commits
    /// for it, which leaves that line as `HEAD` has it.
    pub(super) indexes: BTreeMap<String, String>,
}

impl Holding {
    /// Whether a save leaves `path` out.
    pub(super) fn leaves_out(&self, path: &str) -> bool {
        self.files.iter().any(|one| one.path == path) || self.waiting.iter().any(|one| one == path)
    }

    /// Whether `path` is a file that waits with the held file `one`: its old name, or the index of
    /// the memory store it is in, where that index lists a held memory.
    pub(super) fn waits_with(&self, one: &HeldFile, path: &str) -> bool {
        if one.was.as_deref() == Some(path) {
            return true;
        }
        let listed =
            self.waiting.iter().any(|index| index == path) || self.indexes.contains_key(path);
        listed && store_of(path).is_some_and(|dir| names_in(one, dir).next().is_some())
    }
}

/// What the person themselves chose, by a press in the window: nothing for any other save.
#[derive(Debug, Default, Clone, Copy)]
pub(super) struct Chosen<'a> {
    /// They chose to include the new file at this path, though it is too large to read
    /// ([`super::heldacts::include`]).
    pub(super) including: Option<&'a str>,
}

impl Chosen<'_> {
    /// Whether the size of the file at `path` holds it back.
    pub(super) fn holds_for_size(self, path: &str) -> bool {
        self.including != Some(path)
    }
}

/// **What a save of `paths`, changed at `root`, holds back**, but for what the person `chose`. The
/// allowlist is read from `HEAD`, and only when a file holds something.
pub(super) fn holding(root: &Path, paths: &[String], chose: Chosen<'_>) -> Holding {
    let judge = Judge::new(root);
    let (indexes, others): (Vec<&String>, Vec<&String>) =
        paths.iter().partition(|path| store_of(path).is_some());
    let mut files: Vec<HeldFile> = others
        .iter()
        .filter_map(|path| judge.one(path, chose))
        .collect();
    let gone: Vec<&String> = others
        .into_iter()
        .filter(|path| {
            super::nothing_at(&root.join(path)) && !files.iter().any(|one| one.path == **path)
        })
        .collect();
    super::movedfrom::name_before(root, &mut files, &gone);
    let mut out = Holding {
        waiting: files.iter().filter_map(|one| one.was.clone()).collect(),
        ..Holding::default()
    };
    let mut held_indexes = Vec::new();
    for index in indexes {
        match index_without_held(root, index, &files) {
            // Nothing of a held memory is in it, so it is a file like any other.
            None => held_indexes.extend(judge.one(index, chose)),
            Some(Index::AsCommitted) => out.waiting.push(index.clone()),
            Some(Index::With(text)) => {
                match HeldFile::of(
                    index,
                    &judge.not_allowed(index, &super::secrets_in(index, &text)),
                ) {
                    Some(held) => held_indexes.push(held),
                    None => {
                        out.indexes.insert(index.clone(), text);
                    }
                }
            }
        }
    }
    files.extend(held_indexes);
    out.files = files;
    out
}

/// Asks about one file at a time, reading what they share once and only when a file needs it.
struct Judge<'r> {
    root: &'r Path,
    allowlist: OnceCell<crate::scanallow::Allowlist>,
    held_before: OnceCell<super::heldbefore::Before>,
}

impl<'r> Judge<'r> {
    fn new(root: &'r Path) -> Self {
        Self {
            root,
            allowlist: OnceCell::new(),
            held_before: OnceCell::new(),
        }
    }

    fn one(&self, path: &str, chose: Chosen<'_>) -> Option<HeldFile> {
        let root = self.root;
        // Removing the allowlist changes it too, so it is asked about before whether it is there.
        if crate::scanallow::is_the_file(path) {
            return Some(HeldFile::whole(path, HeldFor::Allowlist));
        }
        if super::nothing_at(&root.join(path)) {
            return None;
        }
        // Only memory and refs are asked where they lead: git lists nothing below a linked
        // folder, and a link elsewhere is committed as the link.
        if super::memory_or_ref(path)
            && let Some(why) = super::not_read(root, path)
        {
            return Some(HeldFile::whole(path, why));
        }
        let read = super::read_on_disk(root, path);
        // A file held back for a value stays held once it can no longer be read as text, under
        // the name it was moved to as well: nothing says the value is gone.
        if read.unread
            && self
                .held_before
                .get_or_init(|| super::heldbefore::Before::of(root))
                .has(path)
        {
            return Some(HeldFile::whole(path, HeldFor::Unreadable));
        }
        // After that, so choosing to include a file for its size never saves one held for more.
        if read.unread
            && chose.holds_for_size(path)
            && let Some(size) = super::too_large_and_new(root, path)
        {
            return Some(HeldFile::whole(path, HeldFor::Large(size)));
        }
        HeldFile::of(path, &self.not_allowed(path, &read.found))
    }

    /// Those of `found` in `path` no committed entry lets through.
    fn not_allowed<'f>(&self, path: &str, found: &'f [Sighting]) -> Vec<&'f Sighting> {
        if found.is_empty() {
            return Vec::new();
        }
        let allowlist = self
            .allowlist
            .get_or_init(|| crate::diffscan::allowlist_at_head(self.root));
        super::not_allowed(allowlist, path, found)
    }
}

/// The folder of the memory store `path` is the index of, with its `/`: `None` for another file.
fn store_of(path: &str) -> Option<&str> {
    path.strip_suffix(crate::memstore::INDEX)
        .filter(|dir| dir.ends_with("/memory/"))
}

/// What the held file `one` is called in the memory store at `dir`, now and before it was moved:
/// nothing for a file that is not in it.
fn names_in<'f>(one: &'f HeldFile, dir: &str) -> impl Iterator<Item = &'f str> {
    [Some(one.path.as_str()), one.was.as_deref()]
        .into_iter()
        .flatten()
        .filter_map(move |file| file.strip_prefix(dir))
        .filter(|name| !name.contains('/'))
}

/// What a save commits for a memory index that lists a held memory.
enum Index {
    /// What `HEAD` has: the held memory's line is all that changed.
    AsCommitted,
    With(String),
}

/// The index at `path` with the line of each held memory of its store as `HEAD` has it: `None`
/// where that is the file as it is on disk, or where it is not a file purlis reads.
fn index_without_held(root: &Path, path: &str, files: &[HeldFile]) -> Option<Index> {
    let dir = store_of(path)?;
    let held: Vec<&str> = files.iter().flat_map(|one| names_in(one, dir)).collect();
    if held.is_empty() || super::not_read(root, path).is_some() {
        return None;
    }
    let disk = std::fs::read_to_string(root.join(path)).ok()?;
    let committed = super::at_head(root, path).and_then(|bytes| String::from_utf8(bytes).ok());
    let text =
        crate::memstore::index_as_committed(&disk, committed.as_deref().unwrap_or_default(), &held);
    if committed.as_deref() == Some(text.as_str()) {
        Some(Index::AsCommitted)
    } else {
        (text != disk).then_some(Index::With(text))
    }
}

/// What names `one`, a finding in the file at `path`, when the person says it is *Not a secret*
/// ([`super::heldacts::not_a_secret`]): opaque, and keyed by this process alone, so good only until
/// purlis stops. It is not the value's fingerprint, which a weak value could be guessed from.
pub(super) fn mark_of(path: &str, one: &crate::secretshape::Sighting) -> String {
    use std::hash::{BuildHasher as _, RandomState};
    static KEY: std::sync::OnceLock<RandomState> = std::sync::OnceLock::new();
    let key = KEY.get_or_init(RandomState::new);
    format!(
        "{:016x}",
        key.hash_one((path, one.line, one.rule, &one.fingerprint))
    )
}

/// The largest file read for a secret as it is written: a larger one is left to the save, so an
/// edit of a big export never makes the chat wait.
pub const READ_AS_WRITTEN: u64 = 1 << 20;

/// What an edit tool says it wrote, and what it says was there before.
#[derive(Debug, Clone, Default)]
pub struct Edit {
    /// Each text the edit put in the file: the whole file, for a tool that writes one.
    pub texts: Vec<String>,
    /// What it took the place of: the text replaced, or the file before it.
    pub before: Vec<String>,
}

/// What a write put in a file the project's save takes, as the save would hold it back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Written {
    /// Not a file purlis read: it is not the project's own, not there, or not a plain file. A
    /// caller that reads memory whatever its place is asks its own question then.
    NotRead,
    /// Nothing the save would hold back, or a file the save does not take.
    Clean,
    /// The save would hold the file at `path` (from the top of the project) back, for each of
    /// `found`, which is never empty.
    Holds { path: String, found: Vec<Sighting> },
}

/// **What the edit `edit` added to the file at `file` that the save of the project at `root` would
/// hold back**: the save's own rules, and the allowlist in `HEAD`. Asked after a write, so git
/// runs only for a file that holds something.
///
/// A value that was there before is the save's to say, not this edit's ([`added`]). A file inside
/// a repository of its own (a workspace's clone, a branch folder) is that repository's, and one
/// git ignores or a save never stages is this machine's. Memory and refs are read whatever their
/// size and whether or not git ignores them yet, since a workspace's are shared once it goes LIVE.
pub fn written(root: &Path, file: &Path, edit: &Edit) -> Written {
    let Some(path) = own_file(root, file) else {
        return Written::NotRead;
    };
    let Some(meta) = std::fs::symlink_metadata(root.join(&path))
        .ok()
        .filter(std::fs::Metadata::is_file)
    else {
        return Written::NotRead;
    };
    let memory = super::memory_or_ref(&path);
    if !memory && meta.len() > READ_AS_WRITTEN {
        return Written::Clean;
    }
    let found = super::secrets_on_disk(root, &path);
    if found.is_empty() || !(memory || super::a_save_takes(root, &path)) {
        return Written::Clean;
    }
    let left = Judge::new(root)
        .not_allowed(&path, &found)
        .into_iter()
        .cloned()
        .collect();
    let found = added(root, &path, left, edit);
    if found.is_empty() {
        Written::Clean
    } else {
        Written::Holds { path, found }
    }
}

/// **What `text` holds, for a new file at `path` in the project at `root`**, as [`written`]
/// judges one: asked before a tool of purlis's own writes it.
pub fn to_be_written(root: &Path, path: &str, text: &str) -> Written {
    let found = super::secrets_in(path, text);
    let found: Vec<Sighting> = Judge::new(root)
        .not_allowed(path, &found)
        .into_iter()
        .cloned()
        .collect();
    if found.is_empty() {
        Written::Clean
    } else {
        Written::Holds {
            path: path.to_owned(),
            found,
        }
    }
}

/// Those of `found`, in the file at `path`, that `edit` added: on a line it wrote, or a value its
/// own text holds, and in neither what it replaced nor what `HEAD` has of the file.
fn added(root: &Path, path: &str, found: Vec<Sighting>, edit: &Edit) -> Vec<Sighting> {
    if found.is_empty() {
        return found;
    }
    let values = |text: &str| -> Vec<(&'static str, String)> {
        super::secrets_in(path, text)
            .iter()
            .map(|one| (one.rule, one.fingerprint.clone()))
            .collect()
    };
    let mut before: HashSet<(&'static str, String)> =
        edit.before.iter().flat_map(|text| values(text)).collect();
    if let Some(committed) = super::at_head(root, path) {
        before.extend(values(&String::from_utf8_lossy(&committed)));
    }
    let own: HashSet<(&'static str, String)> =
        edit.texts.iter().flat_map(|text| values(text)).collect();
    let now = std::fs::read(root.join(path)).unwrap_or_default();
    let now = String::from_utf8_lossy(&now);
    let lines: Vec<(usize, usize)> = edit
        .texts
        .iter()
        .flat_map(|text| lines_of(&now, text))
        .collect();
    found
        .into_iter()
        .filter(|one| {
            let value = (one.rule, one.fingerprint.clone());
            !before.contains(&value)
                && (own.contains(&value)
                    || one.line.is_some_and(|line| {
                        lines.iter().any(|(from, to)| (*from..=*to).contains(&line))
                    }))
        })
        .collect()
}

/// The 1-based lines of `whole` that `part` is on, first and last, wherever it is in it.
fn lines_of(whole: &str, part: &str) -> Vec<(usize, usize)> {
    let newlines = |text: &str| text.bytes().filter(|byte| *byte == b'\n').count();
    let mut out: Vec<(usize, usize)> = Vec::new();
    if part.is_empty() {
        return out;
    }
    // A text that ends its line is not on the next one.
    let within = newlines(part.strip_suffix('\n').unwrap_or(part));
    let (mut at, mut line) = (0, 1);
    for (start, _) in whole.match_indices(part) {
        line += newlines(&whole[at..start]);
        at = start;
        match out.last_mut() {
            // One entry for lines that touch, so a short text that is everywhere stays small.
            Some(last) if line <= last.1 + 1 => last.1 = last.1.max(line + within),
            _ => out.push((line, line + within)),
        }
    }
    out
}

/// `file` from the top of the project at `root`, when it is in the project and in no repository
/// inside it. Its folder is resolved, so a link on the way is followed; the file is not.
fn own_file(root: &Path, file: &Path) -> Option<String> {
    let root = root.canonicalize().ok()?;
    let folder = file.parent()?.canonicalize().ok()?;
    let inside = folder.strip_prefix(&root).ok()?;
    let mut at = root.clone();
    for part in inside.components() {
        at.push(part);
        if std::fs::symlink_metadata(at.join(".git")).is_ok() {
            return None;
        }
    }
    let path = inside.join(file.file_name()?);
    // As git and the allowlist spell a path, on every platform.
    let parts: Option<Vec<&str>> = path.iter().map(std::ffi::OsStr::to_str).collect();
    Some(parts?.join("/"))
}

/// The most characters of a file's name said in a sentence; a longer one keeps its head and
/// its tail, where its extension is.
const NAME_SHOWN: usize = 40;

/// The file name of `path` alone, a long one cut in its middle.
pub fn short_name(path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or_default();
    let chars: Vec<char> = name.chars().collect();
    if chars.len() > NAME_SHOWN {
        let head: String = chars[..NAME_SHOWN - 13].iter().collect();
        let tail: String = chars[chars.len() - 12..].iter().collect();
        format!("{}…{}", shown::short(&head), shown::short(&tail))
    } else {
        shown::short(name)
    }
}

/// `path` for a sentence in a title bar: its first folder and its file name, with what is
/// between them left out (`personas/…/note.md`), and a long name cut in its middle.
pub fn short_path(path: &str) -> String {
    let parts: Vec<&str> = path.split('/').collect();
    let name = short_name(path);
    match parts.as_slice() {
        [] | [_] => name,
        [folder, _] => format!("{}/{name}", shown::short(folder)),
        [folder, ..] => format!("{}/…/{name}", shown::short(folder)),
    }
}

/// What a save holds back, naming the file it is surest of: "a secret-shaped value in
/// personas/…/note.md, line 5", and how many more files there are. `None` for no file.
pub fn said(held: &[HeldFile]) -> Option<String> {
    // The surest speaks for all, the first of several as sure: what an alert went up for is what it
    // names.
    let tone = |one: &HeldFile| one.surest().map(|found| found.certainty);
    let first = held
        .iter()
        .reduce(|best, one| if tone(one) > tone(best) { one } else { best })?;
    let more = match held.len() - 1 {
        0 => String::new(),
        1 => " and 1 more file".to_owned(),
        n => format!(" and {n} more files"),
    };
    let path = short_path(&first.path);
    Some(match first.surest() {
        Some(one) => {
            let line = one
                .line
                .map(|line| format!(", line {line}"))
                .unwrap_or_default();
            format!("a secret-shaped value in {path}{line}{more}")
        }
        None => format!("{path} ({}){more}", first.reason.said()),
    })
}

/// The file `path` names among `held`, and the line to open it at: the finding's own, or
/// the first. Refused for a path no finding names, so a window opens only what this reading
/// of the project found; and for a finding that is no longer a file of its own inside the
/// project (a link put in its place since).
pub fn file_of(root: &Path, held: &[HeldFile], path: &str) -> Result<(PathBuf, u32), String> {
    let Some(found) = held.iter().find(|one| one.path == path) else {
        return Err(format!(
            "purlis opens only a file the save holds back, and {} is not one now",
            shown::short(path)
        ));
    };
    let file = root.join(&found.path);
    let a_file = std::fs::symlink_metadata(&file).is_ok_and(|meta| meta.is_file());
    if !a_file || !crate::contain::within_plane(root, &file) {
        return Err(format!(
            "{} is not a file of this project now",
            shown::short(path)
        ));
    }
    let line = found
        .surest()
        .and_then(|one| one.line)
        .and_then(|line| u32::try_from(line).ok())
        .unwrap_or(1);
    Ok((file, line))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("a directory");
        for (path, text) in files {
            let file = dir.path().join(path);
            std::fs::create_dir_all(file.parent().expect("a folder")).expect("a folder");
            std::fs::write(file, text).expect("written");
        }
        dir
    }

    fn among(root: &Path, paths: &[String]) -> Vec<HeldFile> {
        holding(root, paths, Chosen::default()).files
    }

    /// `path` held back for one guess at `line`.
    fn at(path: &str, line: Option<usize>) -> HeldFile {
        HeldFile {
            path: path.to_owned(),
            reason: HeldFor::Value,
            found: vec![Finding {
                line,
                kind: "credential assignment",
                certainty: Certainty::Guess,
                shown: None,
                mark: String::new(),
                random: false,
            }],
            was: None,
        }
    }

    fn paths(all: &[&str]) -> Vec<String> {
        all.iter().map(|path| (*path).to_owned()).collect()
    }

    #[test]
    fn each_file_the_save_would_refuse_is_named_with_its_line_and_kind_and_no_value() {
        let dir = project(&[
            ("notes/clean.md", "# a note\n\nnothing here\n"),
            (
                "personas/devops/memory/login.md",
                "# login\n\nline three\n\npassword: hunter2is\n",
            ),
            // The shape a persona's note held when its project could not be saved: names only.
            (
                "personas/devops/memory/names.md",
                "the client reads `token = VOLATICLOUD_MCP_TOKEN` from the vault\n",
            ),
        ]);
        let found = among(
            dir.path(),
            &paths(&[
                "notes/clean.md",
                "personas/devops/memory/login.md",
                "personas/devops/memory/names.md",
            ]),
        );
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].path, "personas/devops/memory/login.md");
        assert_eq!(found[0].reason, HeldFor::Value);
        let [one] = found[0].found.as_slice() else {
            panic!("{found:?}");
        };
        assert_eq!(
            (one.line, one.kind, one.certainty, one.shown.as_deref()),
            (
                Some(5),
                "credential assignment",
                Certainty::Guess,
                Some("password = ********")
            )
        );
        assert!(!format!("{found:?}").contains("hunter2is"));
    }

    #[test]
    fn a_key_is_shown_masked_as_a_refused_commit_shows_one() {
        let key = ["deploy with ghp", "_0123456789abcdefABCDEF\n"].concat();
        let dir = project(&[("notes/deploy.md", &key)]);
        let found = among(dir.path(), &paths(&["notes/deploy.md"]));
        assert_eq!(found.len(), 1);
        let one = found[0].surest().expect("a value");
        assert_eq!(one.line, Some(1));
        let shown = one.shown.as_deref().expect("shown");
        assert!(shown.starts_with("ghp_*"), "{shown}");
        assert!(!shown.contains("abcdefABCDEF"), "{shown}");
    }

    #[test]
    fn the_sentence_names_the_first_file_shortly_and_counts_the_rest() {
        assert_eq!(said(&[]), None);
        assert_eq!(
            said(&[at("personas/devops/memory/note.md", Some(5))]).as_deref(),
            Some("a secret-shaped value in personas/…/note.md, line 5")
        );
        assert_eq!(
            said(&[at("charter.json", None), at("b.md", Some(1))]).as_deref(),
            Some("a secret-shaped value in charter.json and 1 more file")
        );
        assert_eq!(
            said(&[at("notes/a.md", Some(2)), at("b", None), at("c", None)]).as_deref(),
            Some("a secret-shaped value in notes/a.md, line 2 and 2 more files")
        );
    }

    #[test]
    fn a_long_name_keeps_its_head_and_its_extension_and_a_strange_one_is_escaped() {
        let long = "personas/devops/memory/the-volaticloud-mcp-keycloak-client-is-now-tofu-.md";
        assert_eq!(
            short_path(long),
            "personas/…/the-volaticloud-mcp-keycloa…now-tofu-.md"
        );
        // A name is whatever a chat wrote: a control character is said, never drawn.
        let strange = short_path("notes/a\u{1b}[31m.md");
        assert!(!strange.contains('\u{1b}'), "{strange:?}");
    }

    #[test]
    fn only_a_file_a_finding_names_is_opened_and_at_its_line() {
        let dir = project(&[
            ("notes/login.md", "\n\npassword: hunter2is\n"),
            ("notes/other.md", "nothing\n"),
            ("escaped.json", "{}\n"),
        ]);
        let mut secrets = among(dir.path(), &paths(&["notes/login.md", "notes/other.md"]));
        secrets.push(at("escaped.json", None));
        assert_eq!(
            file_of(dir.path(), &secrets, "notes/login.md"),
            Ok((dir.path().join("notes/login.md"), 3))
        );
        // A finding read through its escapes opens at the top.
        assert_eq!(
            file_of(dir.path(), &secrets, "escaped.json"),
            Ok((dir.path().join("escaped.json"), 1))
        );
        for not_named in ["notes/other.md", "../outside.md", "/etc/hosts", ""] {
            let refused = file_of(dir.path(), &secrets, not_named).unwrap_err();
            assert!(
                refused.contains("only a file the save holds back"),
                "{refused}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_finding_that_became_a_link_or_went_is_not_opened() {
        let dir = project(&[("notes/login.md", "password: hunter2is\n")]);
        let secrets = among(dir.path(), &paths(&["notes/login.md"]));
        let file = dir.path().join("notes/login.md");
        std::fs::remove_file(&file).expect("removed");
        assert!(file_of(dir.path(), &secrets, "notes/login.md").is_err());
        std::os::unix::fs::symlink("/etc/hosts", &file).expect("a link");
        let refused = file_of(dir.path(), &secrets, "notes/login.md").unwrap_err();
        assert!(refused.contains("not a file of this project"), "{refused}");
    }
}
