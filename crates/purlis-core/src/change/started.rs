// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! What a start wrote: `workspaces/<ws>/changes/log/started/<device>.jsonl` (#9505).
//!
//! A chat started on a work item puts its branch in a change named after it (the app's
//! `workstart::registered`). The line written here beside it says exactly what that start made:
//! the change, its one member, and a SHA-256 of the record's bytes as they stood once the start
//! had written them. It is what lets [`let_go`] tell a start's untouched change from a person's
//! change of the same shape: only a change a line here names, whose record is still those very
//! bytes, and which nothing has landed or started landing, goes with its branch.
//!
//! It sits under `changes/log/`, which the LIVE block re-ignores, so it is never committed, and
//! in a directory of its own, so no reader of the landing log (`log/*.jsonl`) or of pending
//! landings (`log/pending/`) ever reads it. A change made on another device has no line in this
//! clone, and is therefore never let go of here.

use std::path::{Path, PathBuf};

use jiff::Timestamp;
use serde_json::{Value, json};

use super::landing::{LOG_DIRNAME, log_dir};
use super::{landing, pending, store};
use crate::contain;

/// The directory, relative to the landing log's.
pub const STARTED_DIRNAME: &str = "started";

/// Every key a line carries, and nothing else, in the sorted order it is written in.
pub const STARTED_FIELDS: [&str; 5] = ["branch", "change", "repo", "sha256", "ts"];

/// One start's change, as the start wrote it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Started {
    /// UTC ISO-8601 seconds.
    pub ts: String,
    /// The change's slug.
    pub change: String,
    /// Its one member's repo.
    pub repo: String,
    /// Its one member's branch.
    pub branch: String,
    /// SHA-256 of the record's bytes once the start had written them, in lowercase hex.
    pub sha256: String,
}

impl Started {
    fn to_value(&self) -> Value {
        json!({
            "ts": self.ts,
            "change": self.change,
            "repo": self.repo,
            "branch": self.branch,
            "sha256": self.sha256,
        })
    }

    fn of(value: &Value) -> Option<Started> {
        let line = value.as_object()?;
        let mut keys: Vec<&str> = line.keys().map(String::as_str).collect();
        keys.sort_unstable();
        if keys != STARTED_FIELDS {
            return None;
        }
        let text = |key: &str| line.get(key)?.as_str().map(str::to_owned);
        Some(Started {
            ts: text("ts")?,
            change: text("change")?,
            repo: text("repo")?,
            branch: text("branch")?,
            sha256: text("sha256")?,
        })
    }
}

/// The SHA-256 of `text`, in lowercase hex.
pub fn digest(text: &str) -> String {
    use sha2::Digest as _;
    sha2::Sha256::digest(text.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// `workspaces/<ws>/changes/log/started/`.
pub fn started_dir(plane: &Path, ws: &str) -> PathBuf {
    log_dir(plane, ws).join(STARTED_DIRNAME)
}

/// **Records that a start made the change `slug`**, whose one member is `branch` of `repo`, as
/// its record stands on disk now: in `device`'s file ([`crate::machine::log_name`]). Called by
/// the start right after it wrote the record. `Err` when the record can't be read or the line
/// can't be written: the change is then kept when its branch goes, as a person's is.
pub fn record(
    plane: &Path,
    ws: &str,
    device: &str,
    slug: &str,
    repo: &str,
    branch: &str,
    now: Timestamp,
) -> Result<PathBuf, String> {
    let text = store::raw(plane, ws, slug).map_err(|e| e.to_string())?;
    let line = Started {
        ts: now.strftime("%Y-%m-%dT%H:%M:%SZ").to_string(),
        change: slug.to_owned(),
        repo: repo.to_owned(),
        branch: branch.to_owned(),
        sha256: digest(&text),
    };
    let path = started_dir(plane, ws).join(format!("{device}.jsonl"));
    store::append_line(
        plane,
        ws,
        &[LOG_DIRNAME, STARTED_DIRNAME],
        path,
        &line.to_value(),
    )
    .ok_or_else(|| format!("what the start of {slug} wrote could not be noted"))
}

/// Every line naming the change `slug`, from every device's file, oldest first.
pub fn of(plane: &Path, ws: &str, slug: &str) -> Vec<Started> {
    let dir = started_dir(plane, ws);
    if contain::readable(plane, &dir).is_err() {
        return Vec::new();
    }
    let mut lines: Vec<Started> = store::logs(plane, ws, &[LOG_DIRNAME, STARTED_DIRNAME], &dir)
        .iter()
        .flat_map(|text| text.lines())
        .filter_map(|raw| serde_json::from_str::<Value>(raw).ok())
        .filter_map(|value| Started::of(&value))
        .filter(|line| line.change == slug)
        .collect();
    lines.sort_by(|a, b| a.ts.cmp(&b.ts));
    lines
}

/// **The change a start wrote, let go of with its branch** (#9505): when `branch` of `repo` is
/// deleted, the change named `branch` is deleted too, but only when all of these hold:
///
/// - a line here says a start made it, with that one member;
/// - its record on disk is still byte for byte what that start wrote (any edit keeps it);
/// - nothing landed it, and no landing of it was started (`purlis change revert` and an
///   in-flight land read their record).
///
/// The record is read again right before it is removed, to narrow the race with an edit.
/// Whether a request is still open for the branch is not asked: that is the forge's, and a
/// branch purlis deletes has reached its base. `Ok(Some(line))` names what went, for the
/// removal to show; `Ok(None)` when it was kept.
pub fn let_go(plane: &Path, ws: &str, repo: &str, branch: &str) -> Result<Option<String>, String> {
    let slug = branch;
    if !super::record::name_ok(slug) || !store::exists(plane, ws, slug) {
        return Ok(None);
    }
    let as_written = |text: &str| {
        let sum = digest(text);
        of(plane, ws, slug)
            .iter()
            .any(|line| line.repo == repo && line.branch == branch && line.sha256 == sum)
    };
    let text = store::raw(plane, ws, slug).map_err(|e| e.to_string())?;
    if !as_written(&text) {
        return Ok(None);
    }
    if !landing::landings(plane, ws, slug).is_empty()
        || !pending::pendings(plane, ws, slug).is_empty()
    {
        return Ok(None);
    }
    // Once more, right before the remove: an edit since the first read keeps it.
    let again = store::raw(plane, ws, slug).map_err(|e| e.to_string())?;
    if again != text {
        return Ok(None);
    }
    match store::forget(plane, ws, slug)? {
        Some(_) => {
            let line = format!("Removed the empty change {slug} its start made");
            tracing::info!("purlis: {line} (workspace {ws})");
            Ok(Some(line))
        }
        None => Ok(None),
    }
}
