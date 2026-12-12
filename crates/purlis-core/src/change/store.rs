// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Where records live: `workspaces/<ws>/changes/<slug>.json`, one file each.
//!
//! **Not created by scaffold.** `wscmd::meta_paths` hands `changes/` to git only when it holds
//! a record, so the directory is made by the first `charter change create`, and
//! `changes/log/` by the first landing.
//!
//! Every read and write is gated by containment first ([`contain::readable`],
//! [`contain::writable`]): a committed `changes -> ../../elsewhere` travels to every machine
//! that clones the plane, and would otherwise redirect both. And then made through the store
//! held by descriptor (V74, [`crate::held`]): reached with no link on the way, even one that
//! stays in the plane, and used through what was held, so a link a chat plants in its own
//! workspace never carries a record into another workspace or a persona.

use std::path::{Path, PathBuf};

use super::record::{Record, RecordError, name_ok};
use crate::{contain, shown};

/// The directory, relative to the workspace, holding the records.
pub const DIRNAME: &str = "changes";

/// `workspaces/<ws>/changes/`. `ws` is a workspace name the caller has already checked.
pub fn dir(plane: &Path, ws: &str) -> PathBuf {
    plane.join("workspaces").join(ws).join(DIRNAME)
}

/// The record's path, or a refusal when `slug` is not a change name. Asked here and not only
/// at creation: a slug can arrive from a hand edit or another machine.
pub fn path_for(plane: &Path, ws: &str, slug: &str) -> Result<PathBuf, RecordError> {
    if !name_ok(slug) {
        return Err(RecordError(format!(
            "{} is not a change name (letters, digits, '.', '_', '-'; must not start with a \
             dot or a dash). This names a file in the plane and a branch in every member, so \
             it is refused rather than rewritten.",
            shown::short(slug)
        )));
    }
    Ok(dir(plane, ws).join(format!("{slug}.json")))
}

/// Is there a record for `slug`? False for a name that is not a change name.
///
/// Looked at in the store held by descriptor (#1083), never by a path a link on the way could
/// carry into another workspace's `changes/`. A store that cannot be held (a link on the way)
/// is answered as the look by path answered it, which reads nothing: the caller's next step, a
/// read or a write, goes through the hold and is refused in its own words. `change create`
/// through a `changes/` linked out of the project is then refused for the link, as before,
/// never told the change already exists.
pub fn exists(plane: &Path, ws: &str, slug: &str) -> bool {
    let Ok(path) = path_for(plane, ws, slug) else {
        return false;
    };
    #[cfg(unix)]
    {
        match held(plane, ws, crate::held::Make::Nothing) {
            Ok(Some(store)) => store
                .entry(&format!("{slug}.json"))
                .map_or(true, |entry| entry.is_some()),
            Ok(None) => false,
            Err(_) => path.symlink_metadata().is_ok(),
        }
    }
    #[cfg(not(unix))]
    path.symlink_metadata().is_ok()
}

/// The text of every `*.jsonl` log in the folder `below` workspace `ws`'s `changes/`
/// (`["log"]`, `["log", "pending"]`), by file name, for the landing and pending readers. Read
/// through the store held by descriptor (#1083): a link anywhere from the workspace to a log is
/// never followed, so another workspace's or a persona's lines are never read as this one's. A
/// log that cannot be read is left out, as this is bookkeeping beside git. `dir` is the folder
/// by its path, which containment has answered for.
pub(crate) fn logs(plane: &Path, ws: &str, below: &[&str], dir: &Path) -> Vec<String> {
    #[cfg(unix)]
    {
        let _ = dir;
        let Ok(Some(mut held)) = held(plane, ws, crate::held::Make::Nothing) else {
            return Vec::new();
        };
        for sub in below {
            held = match held.sub(sub, false) {
                Ok(Some(below)) => below,
                _ => return Vec::new(),
            };
        }
        held.files()
            .unwrap_or_default()
            .into_iter()
            .filter(|name| name.ends_with(".jsonl") && name.len() > ".jsonl".len())
            .filter_map(|name| held.read_log(&name).ok().flatten())
            .collect()
    }
    #[cfg(not(unix))]
    {
        let _ = (ws, below);
        let Ok(listing) = std::fs::read_dir(dir) else {
            return Vec::new();
        };
        let mut files: Vec<PathBuf> = listing
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "jsonl"))
            .collect();
        files.sort();
        files
            .into_iter()
            .filter_map(|file| contain::read_text_no_link(plane, &file).ok())
            .collect()
    }
}

/// `changes/` of workspace `ws`, held (V74), made as `make` says. A refusal is the sentence.
#[cfg(unix)]
fn held(
    plane: &Path,
    ws: &str,
    make: crate::held::Make,
) -> Result<Option<crate::held::Store>, String> {
    crate::held::Store::hold(
        plane,
        &crate::active::Place::Workspace(ws.to_owned()),
        DIRNAME,
        make,
        crate::held::Who::Operator,
    )
    .map_err(String::from)
}

/// `changes/` of workspace `ws`, held (V74), made only if it is there: what
/// [`super::started::let_go`] locks, reads and removes through (#9505).
#[cfg(unix)]
pub(super) fn held_changes(plane: &Path, ws: &str) -> Result<Option<crate::held::Store>, String> {
    held(plane, ws, crate::held::Make::Nothing)
}

/// The text of `name` in workspace `ws`'s held `changes/`, exactly as it is on disk.
#[cfg(unix)]
fn read_held(plane: &Path, ws: &str, name: &str) -> Result<String, String> {
    let absent = || std::io::Error::from(std::io::ErrorKind::NotFound).to_string();
    let store = held(plane, ws, crate::held::Make::Nothing)?.ok_or_else(absent)?;
    store.read_raw(name)?.ok_or_else(absent)
}

/// Append `row` as one line to `path`, a file in a directory `below` the workspace's
/// `changes/` (`["log"]`, `["log", "pending"]`): keys sorted, as [`crate::dispatch::append`]
/// writes one, and through the store held by descriptor (V74), so a link a chat plants in its
/// `changes/` never carries a landing into another workspace or a persona. `None` when
/// containment, the hold or the disk refused it.
pub(crate) fn append_line(
    plane: &Path,
    ws: &str,
    below: &[&str],
    path: PathBuf,
    row: &serde_json::Value,
) -> Option<PathBuf> {
    #[cfg(unix)]
    {
        contain::writable(plane, &path).ok()?;
        let changes = held(plane, ws, crate::held::Make::All).ok()??;
        // In turn with a start's change being let go of (#9505): no line lands between its
        // read of the logs and its remove. On the lock file no chat can hold (#9518), or on
        // `changes/` where that is out of reach.
        let turn = super::started::turn(plane, ws).ok()?;
        let _on_changes = match &turn {
            Some(_) => None,
            None => Some(changes.lock().ok()?),
        };
        let mut held = changes.sub(below.first()?, true).ok()??;
        for dir in below.iter().skip(1) {
            held = held.sub(dir, true).ok()??;
        }
        let name = path.file_name()?.to_str()?;
        let line = format!("{}\n", crate::pyjson::dumps_sorted(row));
        held.append(name, "", line.as_bytes()).ok()?;
        Some(path)
    }
    #[cfg(not(unix))]
    {
        let _ = (ws, below);
        crate::dispatch::append(&path, plane, row)
    }
}

/// The record for `slug`, validated, or what is wrong with it.
pub fn read(plane: &Path, ws: &str, slug: &str) -> Result<Record, RecordError> {
    Record::parse(&raw(plane, ws, slug)?, slug)
}

/// The text of the record for `slug`, exactly as it is on disk, unvalidated: what
/// [`super::started`] compares with what a start wrote (#9505).
pub fn raw(plane: &Path, ws: &str, slug: &str) -> Result<String, RecordError> {
    let path = path_for(plane, ws, slug)?;
    contain::readable(plane, &path).map_err(|e| RecordError(e.to_string()))?;
    #[cfg(unix)]
    let text = read_held(plane, ws, &format!("{slug}.json"))
        .map_err(|e| RecordError(format!("change '{slug}': cannot be read ({e})")))?;
    #[cfg(not(unix))]
    let text = std::fs::read_to_string(&path)
        .map_err(|e| RecordError(format!("change '{slug}': cannot be read ({e})")))?;
    Ok(text)
}

/// Why a write did not happen.
#[derive(Debug, thiserror::Error)]
pub enum WriteError {
    /// The record cannot be true: a refusal of the request.
    #[error(transparent)]
    Record(#[from] RecordError),
    /// A path charter must not write, or the disk said no: an error about the plane.
    #[error("{0}")]
    Plane(String),
}

/// Write `record` as its own file, validated first, whole or not at all.
pub fn write(plane: &Path, ws: &str, record: &Record) -> Result<PathBuf, WriteError> {
    record.validate()?;
    let path = path_for(plane, ws, &record.change)?;
    contain::writable(plane, &path).map_err(|e| WriteError::Plane(e.to_string()))?;
    #[cfg(unix)]
    {
        let store = held(plane, ws, crate::held::Make::All)
            .map_err(WriteError::Plane)?
            .ok_or_else(|| WriteError::Plane(format!("could not make {}", path.display())))?;
        // In turn with a start's change being let go of (#9505): no write lands between its
        // read of the record and its remove. On the lock file no chat can hold (#9518), or on
        // `changes/` where that is out of reach.
        let turn = super::started::turn(plane, ws).map_err(WriteError::Plane)?;
        let _on_changes = match &turn {
            Some(_) => None,
            None => Some(store.lock().map_err(WriteError::Plane)?),
        };
        store
            .replace(
                &format!("{}.json", record.change),
                record.to_json().as_bytes(),
            )
            .map_err(|e| WriteError::Plane(format!("could not write {}: {e}", path.display())))?;
        Ok(path)
    }
    #[cfg(not(unix))]
    {
        let parent = dir(plane, ws);
        std::fs::create_dir_all(&parent).map_err(|e| WriteError::Plane(e.to_string()))?;
        crate::rewrite::replace(
            &parent,
            &path,
            record.to_json().as_bytes(),
            crate::rewrite::Mode::Kept,
        )
        .map_err(|e| WriteError::Plane(format!("could not write {}: {e}", path.display())))?;
        Ok(path)
    }
}

/// Delete the record for `slug`. Nothing else: no landing-log line, no branch, no request.
/// `Ok(None)` when there was none.
pub fn forget(plane: &Path, ws: &str, slug: &str) -> Result<Option<PathBuf>, String> {
    let path = path_for(plane, ws, slug).map_err(|e| e.to_string())?;
    // By path, on purpose: a record seen through a link is answered with the hold's refusal
    // below, never as "there was none".
    if path.symlink_metadata().is_err() {
        return Ok(None);
    }
    contain::writable(plane, &path).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        let Some(store) = held(plane, ws, crate::held::Make::Nothing)? else {
            return Ok(None);
        };
        store
            .remove(&format!("{slug}.json"))
            .map_err(|e| format!("could not delete {}: {e}", path.display()))?;
    }
    #[cfg(not(unix))]
    std::fs::remove_file(&path).map_err(|e| format!("could not delete {}: {e}", path.display()))?;
    Ok(Some(path))
}

/// Every record in a workspace, and beside them what could not be read.
#[derive(Debug, Default)]
pub struct Listing {
    /// Sorted by slug.
    pub records: Vec<Record>,
    /// `(file stem, why)` for each record charter would not act on. Reported, never dropped.
    pub refused: Vec<(String, String)>,
    /// A `changes/` that exists and could not be listed. Never read as "none".
    pub unread: Option<Unread>,
}

/// A directory charter could not look at: where, the OS error number when there was one, and
/// the sentence to say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unread {
    pub path: PathBuf,
    pub errno: Option<i32>,
    pub why: String,
}

/// Every record in the workspace. A `changes/` that does not exist is no changes; one that
/// could not be listed is said, not read as none (charter-plane #1084).
pub fn read_all(plane: &Path, ws: &str) -> Listing {
    let d = dir(plane, ws);
    let mut listing = Listing::default();
    if d.symlink_metadata().is_err() {
        return listing;
    }
    if let Err(e) = contain::readable(plane, &d) {
        listing.unread = Some(Unread {
            path: d,
            errno: None,
            why: e.to_string(),
        });
        return listing;
    }
    #[cfg(unix)]
    let names = match held(plane, ws, crate::held::Make::Nothing).and_then(|store| match store {
        Some(store) => store.names(),
        None => Ok(Vec::new()),
    }) {
        Ok(names) => names,
        Err(why) => {
            listing.unread = Some(Unread {
                path: d,
                errno: None,
                why,
            });
            return listing;
        }
    };
    #[cfg(not(unix))]
    let names = match std::fs::read_dir(&d) {
        Ok(reader) => {
            let mut names: Vec<String> = reader
                .filter_map(Result::ok)
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect();
            names.sort();
            names
        }
        Err(e) => {
            listing.unread = Some(Unread {
                why: format!("could not list {}: {e}", d.display()),
                errno: e.raw_os_error(),
                path: d,
            });
            return listing;
        }
    };
    for name in names {
        let Some(slug) = name.strip_suffix(".json") else {
            continue;
        };
        match read(plane, ws, slug) {
            Ok(record) => listing.records.push(record),
            Err(e) => listing.refused.push((slug.to_string(), e.to_string())),
        }
    }
    listing
}

#[cfg(all(test, any(target_os = "linux", target_os = "macos")))]
mod held_tests;
