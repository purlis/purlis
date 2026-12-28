// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The files held back for a value, remembered from when one is first seen** (ADR 0141): by the
//! standing, which looks while a person works, or by a save. A file that can no longer be read as
//! text stays held while it is here, since nothing says the value is gone.
//!
//! Its path and the word for why, and **never the value or anything made from it**. It is not the
//! save journal's: that says what a save did, and a hold can come and go between two saves. A file
//! leaves it once it reads clean, is let through, or is gone.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::blockedby::{HeldFile, HeldFor};

/// The version of the file this build writes.
const VERSION: u64 = 1;

/// Each path, and the word of why it is held ([`HeldFor::word`]).
type Known = BTreeMap<String, String>;

/// Where it is kept: beside the save journal, in the project's state folder.
fn path_of(root: &Path) -> PathBuf {
    crate::plane::state_dir(root).join("held-files.json")
}

/// Whether a file held for `reason` is remembered: for a value, or because what held one is not
/// text any more. The others are asked again each time, and need no memory.
fn remembered(reason: HeldFor) -> bool {
    matches!(reason, HeldFor::Value | HeldFor::Unreadable)
}

/// What is remembered, or what the newest save that looked held back where nothing is yet.
fn known(root: &Path) -> Known {
    let kept = std::fs::read(path_of(root))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .and_then(|file| file["files"].as_array().cloned());
    kept.unwrap_or_else(|| super::last_held(root))
        .iter()
        .filter_map(|one| {
            let reason = [HeldFor::Value, HeldFor::Unreadable]
                .iter()
                .find(|reason| one["reason"] == reason.word())?;
            Some((one["path"].as_str()?.to_owned(), reason.word().to_owned()))
        })
        .collect()
}

/// Whether the file at `path` was held back for a value when purlis last read it.
pub(super) fn held(root: &Path, path: &str) -> bool {
    known(root).contains_key(path)
}

/// The paths remembered.
pub(super) fn paths(root: &Path) -> std::collections::HashSet<String> {
    known(root).into_keys().collect()
}

/// Remembers what a look found: `now` are the files held back among `asked`. With `every`, `asked`
/// is everything changed, so a path that is not in it is forgotten too.
///
/// Written only where it changes, and never a failure: a look that cannot write its note is still
/// a look.
pub(super) fn looked(root: &Path, asked: &[String], now: &[HeldFile], every: bool) {
    let before = known(root);
    let mut after = before.clone();
    if every {
        let asked: std::collections::HashSet<&String> = asked.iter().collect();
        after.retain(|path, _| asked.contains(path));
    }
    for path in asked {
        after.remove(path);
    }
    add(&mut after, now);
    if after != before {
        write(root, &after);
    }
}

/// Remembers `now`, held back once staged, and forgets nothing. One whose file is not on disk has
/// nothing to be asked about again.
pub(super) fn also(root: &Path, now: &[HeldFile]) {
    let before = known(root);
    let mut after = before.clone();
    let here: Vec<HeldFile> = now
        .iter()
        .filter(|one| std::fs::symlink_metadata(root.join(&one.path)).is_ok())
        .cloned()
        .collect();
    add(&mut after, &here);
    if after != before {
        write(root, &after);
    }
}

fn add(known: &mut Known, now: &[HeldFile]) {
    known.extend(
        now.iter()
            .filter(|one| remembered(one.reason))
            .map(|one| (one.path.clone(), one.reason.word().to_owned())),
    );
}

/// As the save journal is written: whole, into a state folder that is no link.
fn write(root: &Path, known: &Known) {
    let files: Vec<_> = known
        .iter()
        .map(|(path, reason)| serde_json::json!({ "path": path, "reason": reason }))
        .collect();
    let mut text = serde_json::json!({ "version": VERSION, "files": files }).to_string();
    text.push('\n');
    let path = path_of(root);
    if let Some(dir) = path.parent()
        && crate::profiletrust::private_dir(dir).is_ok()
    {
        let _ = crate::rewrite::replace(dir, &path, text.as_bytes(), crate::rewrite::Mode::Private);
    }
}
