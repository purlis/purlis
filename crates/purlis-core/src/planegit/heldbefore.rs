// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The files held back for a value, remembered from when one is first seen** (ADR 0141): by the
//! standing, which looks while a person works, or by a save. A file that can no longer be read as
//! text stays held while it is here, since nothing says the value is gone, and so does one that was
//! moved ([`Before::has`]).
//!
//! Its path and the word for why, and **never the value or anything made from it**. It is not the
//! save journal's: that says what a save did, and a hold can come and go between two saves. A file
//! leaves it once it reads clean, every value in it is let through, or it is gone.
//!
//! The window and the command both write it, and they can be of two builds: each change is made
//! under a lock to what is there then, and what a newer build wrote beside it is kept (ADR 0068).

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use super::blockedby::{HeldFile, HeldFor};
use crate::unknownkeys::Unknown;

/// The version of the file this build writes. One of a newer version is read and never written.
const VERSION: u64 = 1;

/// Its name in the project's state folder. No save stages it ([`super::never_staged`]).
pub(super) const FILE: &str = "held-files.json";

/// Each path, and why it is held.
type Files = BTreeMap<String, Entry>;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    /// [`HeldFor::word`], or a newer build's own.
    reason: String,
    rest: Unknown,
}

/// The file as it was read.
struct Kept {
    files: Files,
    rest: Unknown,
    /// Whether it is there and is not what any build writes, so it is written again.
    damaged: bool,
    /// Whether this build may write it: not one of a newer version, nor one it could not read.
    writable: bool,
}

/// Where it is kept: beside the save journal, in the project's state folder.
fn path_of(root: &Path) -> PathBuf {
    crate::plane::state_dir(root).join(FILE)
}

/// Whether a file held for `reason` is remembered: for a value, or because what held one is not
/// text any more. The others are asked again each time, and need no memory.
fn remembered(reason: HeldFor) -> bool {
    matches!(reason, HeldFor::Value | HeldFor::Unreadable)
}

/// What is remembered, or what the newest save that looked held back where nothing is yet.
fn read(root: &Path) -> Kept {
    let (bytes, readable) = match std::fs::read(path_of(root)) {
        Ok(bytes) => (Some(bytes), true),
        Err(why) => (None, why.kind() == std::io::ErrorKind::NotFound),
    };
    let there = bytes.is_some();
    let file = bytes.and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok());
    let newer = file
        .as_ref()
        .and_then(|file| file["version"].as_u64())
        .is_some_and(|version| version > VERSION);
    let entry = |one: &serde_json::Value| {
        let entry = Entry {
            reason: one["reason"].as_str()?.to_owned(),
            rest: Unknown::of(one, &["path", "reason"]),
        };
        Some((one["path"].as_str()?.to_owned(), entry))
    };
    let listed = file.as_ref().and_then(|file| file["files"].as_array());
    Kept {
        files: match listed {
            Some(files) => files.iter().filter_map(entry).collect(),
            None => super::last_held(root)
                .iter()
                .filter(|one| {
                    [HeldFor::Value, HeldFor::Unreadable]
                        .iter()
                        .any(|reason| one["reason"] == reason.word())
                })
                .filter_map(|one| {
                    let (path, entry) = entry(one)?;
                    // The journal's other keys are the journal's.
                    let rest = Unknown::default();
                    Some((path, Entry { rest, ..entry }))
                })
                .collect(),
        },
        rest: listed
            .and(file.as_ref())
            .map(|file| Unknown::of(file, &["version", "files"]))
            .unwrap_or_default(),
        damaged: there && listed.is_none(),
        writable: readable && !newer,
    }
}

/// What was remembered at one moment: before a look, for what it finds to be told from what another
/// look remembers meanwhile.
pub(super) struct Before {
    paths: HashSet<String>,
    /// The file name of each that is not on disk any more.
    gone: HashSet<String>,
}

impl Before {
    pub(super) fn of(root: &Path) -> Self {
        let paths: HashSet<String> = read(root).files.into_keys().collect();
        let gone = paths
            .iter()
            .filter(|path| super::nothing_at(&root.join(path)))
            .map(|path| name_of(path).to_owned())
            .collect();
        Self { paths, gone }
    }

    /// Whether the file at `path`, which purlis cannot read, was held back: under this name, or
    /// under another whose file is gone, which had the same file name. No text says which one it was,
    /// so each file of that name is taken for it.
    pub(super) fn has(&self, path: &str) -> bool {
        self.paths.contains(path) || self.gone.contains(name_of(path))
    }
}

/// The file name of `path`.
fn name_of(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// Remembers what a look found: `now` are the files held back among `asked`. With `every`, `asked`
/// is everything changed, so a path that is not in it is forgotten too. **Only what was remembered
/// `before` the look is forgotten by it**: a file another look held back meanwhile stays.
///
/// Written only where it changes, and never a failure: a look that cannot write its note is still
/// a look.
pub(super) fn looked(
    root: &Path,
    before: &Before,
    asked: &[String],
    now: &[HeldFile],
    every: bool,
) {
    let asked: HashSet<&str> = asked.iter().map(String::as_str).collect();
    let held: HashSet<&str> = now
        .iter()
        .filter(|one| remembered(one.reason))
        .map(|one| one.path.as_str())
        .collect();
    let settled = |path: &str| {
        before.paths.contains(path) && (every || asked.contains(path)) && !held.contains(path)
    };
    change(root, |files| {
        files.retain(|path, _| !settled(path));
        add(files, now);
    });
}

/// Remembers `now`, held back once staged, and forgets nothing. One whose file is not on disk has
/// nothing to be asked about again.
pub(super) fn also(root: &Path, now: &[HeldFile]) {
    let here: Vec<HeldFile> = now
        .iter()
        .filter(|one| !super::nothing_at(&root.join(&one.path)))
        .cloned()
        .collect();
    change(root, |files| add(files, &here));
}

/// The files held back in the workspace `old` are held back in `new`, which it is called now.
pub(crate) fn workspace_renamed(root: &Path, old: &str, new: &str) {
    let (from, to) = (format!("workspaces/{old}/"), format!("workspaces/{new}/"));
    change(root, |files| {
        for (path, entry) in std::mem::take(files) {
            match path.strip_prefix(&from) {
                Some(rest) => files.entry(format!("{to}{rest}")).or_insert(entry),
                None => files.entry(path).or_insert(entry),
            };
        }
    });
}

/// One held for the same reason as before is the same entry, and keeps what a newer build wrote on
/// it.
fn add(files: &mut Files, now: &[HeldFile]) {
    for one in now.iter().filter(|one| remembered(one.reason)) {
        let reason = one.reason.word();
        if files
            .get(&one.path)
            .is_none_or(|entry| entry.reason != reason)
        {
            let entry = Entry {
                reason: reason.to_owned(),
                rest: Unknown::default(),
            };
            files.insert(one.path.clone(), entry);
        }
    }
}

/// Changes what is remembered with `how`, under the lock and to what is there then. Nothing is
/// locked or written where it changes nothing.
fn change(root: &Path, how: impl Fn(&mut Files)) {
    let changed = |kept: &Kept| {
        let mut after = kept.files.clone();
        how(&mut after);
        (kept.writable && (kept.damaged || after != kept.files)).then_some(after)
    };
    if changed(&read(root)).is_none() {
        return;
    }
    #[cfg(test)]
    super::tests::before_the_held_lock(root);
    let path = path_of(root);
    let Some(dir) = path.parent() else {
        return;
    };
    if crate::profiletrust::private_dir(dir).is_err() {
        return;
    }
    let Ok(_held) = crate::rewrite::Lock::bounded(dir) else {
        return;
    };
    let kept = read(root);
    let Some(after) = changed(&kept) else {
        return;
    };
    let files: Vec<serde_json::Value> = after
        .iter()
        .map(|(path, entry)| {
            let mut one = serde_json::json!({ "path": path, "reason": entry.reason });
            entry.rest.put_into(&mut one);
            one
        })
        .collect();
    let mut file = serde_json::json!({ "version": VERSION, "files": files });
    kept.rest.put_into(&mut file);
    // As the save journal is written: whole, into a state folder that is no link.
    let text = format!("{file}\n");
    let _ = crate::rewrite::replace(dir, &path, text.as_bytes(), crate::rewrite::Mode::Private);
}
