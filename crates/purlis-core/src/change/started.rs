// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! What a start wrote: `change-starts/<hash>.jsonl` in purlis's data home (#9505).
//!
//! A chat started on a work item puts its branch in a change named after it (the app's
//! `workstart::registered`). The line written here says exactly what that start made: the
//! change, its one member, and a SHA-256 of the record's bytes as they stood once the start had
//! written them. It is what lets [`let_go`] tell a start's untouched change from a person's
//! change of the same shape: only a change a line here names, whose record is still those very
//! bytes, and which nothing has landed or started landing, goes with its branch.
//!
//! **Kept where no chat reaches it** (#9512's review): in the app's own state on this machine,
//! never in the workspace a chat may write. The sandbox holds [`DIR`] from every chat, reading
//! and writing, in every spelling of the data home (`sandbox::kept_by_purlis`), so a line here
//! is evidence that the window's start wrote the change: a chat can neither forge one to have a
//! person's change deleted, nor read which changes are a start's. A chat that deletes a branch
//! through purlis reads no line, and keeps the change.
//!
//! **The turn on the workspace's changes** (#9518) is taken on `<hash>.lock` beside the notes,
//! which no chat can open, never on `changes/`, which a chat can open and keep locked
//! ([`turn`]). A dev build fenced to its project with no data home named keeps its data home in
//! the project's own state folder ([`crate::appstate::FENCED_DATA`]), where the sandbox's denial
//! of the data home does not reach: a test build, never what a person runs.
//!
//! **Fail safe**: anything that can't be read keeps the record. No data home, a note file or a
//! log that can't be read, a line of a landing log that isn't JSON, a hold or containment that
//! refuses: each answers "keep". A change made on another machine, or in a project since moved,
//! has no line here and is kept.

use std::path::{Path, PathBuf};

use jiff::Timestamp;
use serde_json::{Value, json};

use super::store;

/// The folder of the notes, in a data home.
pub const DIR: &str = "change-starts";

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

/// **Where the notes are kept on `machine`**: `change-starts` in purlis's data home, beside the
/// lock's stores ([`crate::forge::lock::accepted::root`]). What the sandbox holds.
pub fn root(machine: &crate::sandbox::Machine) -> Option<PathBuf> {
    crate::sandbox::Homes::charter_data(machine).map(|data| data.join(DIR))
}

/// The file holding the notes of workspace `ws` of the project at `plane`: named by the
/// SHA-256 of the project's real path and the workspace, so no name reaches a path.
fn file_for(plane: &Path, ws: &str) -> Result<PathBuf, String> {
    let data = crate::appstate::data_home(plane)
        .ok_or_else(|| "purlis has no usable data folder on this machine".to_owned())?;
    file_in(&data, plane, ws)
}

/// [`file_for`] in the data home `data`.
fn file_in(data: &Path, plane: &Path, ws: &str) -> Result<PathBuf, String> {
    let real = plane
        .canonicalize()
        .map_err(|e| format!("{} could not be resolved: {e}", plane.display()))?;
    let key = digest(&format!("{}\n{ws}", real.display()));
    Ok(data.join(DIR).join(format!("{key}.jsonl")))
}

/// How long a writer waits for the turn before it is refused in a sentence.
#[cfg(unix)]
const TURN_WAIT: std::time::Duration = std::time::Duration::from_secs(5);

/// **The turn on workspace `ws`'s changes, held until it is dropped** (#9518): an exclusive
/// `flock` on the lock file beside the workspace's notes, which no chat can open, so a chat that
/// keeps `changes/` locked holds up no write of purlis's. Unlocked before it closes: a program
/// forked meanwhile has a copy of it until its exec (#1316).
#[cfg(unix)]
pub(super) struct Turn(std::fs::File);

#[cfg(unix)]
impl Drop for Turn {
    fn drop(&mut self) {
        let _ = rustix::fs::flock(&self.0, rustix::fs::FlockOperation::Unlock);
    }
}

/// **Take the turn on workspace `ws`'s changes** ([`Turn`]), waiting [`TURN_WAIT`] at most.
/// `Ok(None)` when the lock file is out of reach (no data home, or its folder can't be made or
/// opened: a sandboxed chat's own `purlis change`): the caller then takes its turn on
/// `changes/`, which [`let_go`] takes as well. A link, a folder or anything else that is no
/// plain file with one name at the lock's name is refused, never followed. Each drop back to
/// `changes/` is logged in one line, so the app's own (EACCES, EMFILE, ENOSPC) is seen as a
/// warning; no data home, a sandboxed chat's usual case, is logged at debug.
#[cfg(unix)]
pub(super) fn turn(plane: &Path, ws: &str) -> Result<Option<Turn>, String> {
    use std::os::unix::fs::{DirBuilderExt as _, MetadataExt as _, OpenOptionsExt as _};
    let out_of_reach = |why: &dyn std::fmt::Display| {
        tracing::warn!(
            "purlis: the turn on workspace {ws}'s changes is taken on changes/ instead: {why}"
        );
        Ok(None)
    };
    // No data home is the expected case of a sandboxed chat's own `purlis change`, not a fault
    // of the app's: logged at debug, so it doesn't fill a chat's log with warnings.
    let Some(data) = crate::appstate::data_home(plane) else {
        tracing::debug!(
            "purlis: the turn on workspace {ws}'s changes is taken on changes/ instead: \
             purlis has no usable data folder on this machine"
        );
        return Ok(None);
    };
    let path = match file_in(&data, plane, ws) {
        Ok(note) => note.with_extension("lock"),
        Err(e) => return out_of_reach(&e),
    };
    let Some(dir) = path.parent() else {
        return out_of_reach(&"the lock file has no folder");
    };
    if let Err(e) = std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
    {
        return out_of_reach(&format_args!("{} could not be made: {e}", dir.display()));
    }
    let not_plain = || {
        format!(
            "{} is not a plain file, so nothing was done",
            path.display()
        )
    };
    let file = match std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(&path)
    {
        Ok(file) => file,
        Err(e) if matches!(e.raw_os_error(), Some(libc::ELOOP | libc::EISDIR)) => {
            return Err(not_plain());
        }
        Err(e) => {
            return out_of_reach(&format_args!("{} could not be opened: {e}", path.display()));
        }
    };
    let meta = file
        .metadata()
        .map_err(|e| format!("{} could not be read: {e}", path.display()))?;
    if !meta.is_file() || meta.nlink() > 1 {
        return Err(not_plain());
    }
    match crate::rewrite::in_turn(std::os::fd::AsFd::as_fd(&file), TURN_WAIT) {
        crate::rewrite::Waited::Taken => Ok(Some(Turn(file))),
        crate::rewrite::Waited::Unlockable => {
            out_of_reach(&format_args!("{} can't be locked", path.display()))
        }
        crate::rewrite::Waited::Busy => Err(format!(
            "the changes of workspace {ws} are busy: another of purlis's writers has held their \
             turn for over {} seconds, so nothing was done. Try again once it lets go",
            TURN_WAIT.as_secs()
        )),
    }
}

/// **Records that a start made the change `slug`**, whose one member is `branch` of `repo`, as
/// its record stands on disk now. Called by the start right after it wrote the record. `Err`
/// when the record can't be read or the line can't be written: the change is then kept when
/// its branch goes, as a person's is.
pub fn record(
    plane: &Path,
    ws: &str,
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
    let path = file_for(plane, ws)?;
    append(&path, &line.to_value())
        .map_err(|e| format!("what the start of {slug} wrote could not be noted: {e}"))?;
    Ok(path)
}

/// Append `row` to `path` as one line, keys sorted: the folder made private, a link at the
/// file's name refused.
fn append(path: &Path, row: &Value) -> std::io::Result<()> {
    use std::io::Write as _;
    let line = format!("{}\n", crate::pyjson::dumps_sorted(row));
    let dir = path
        .parent()
        .ok_or_else(|| std::io::Error::other("a note file has a folder"))?;
    let mut open = std::fs::OpenOptions::new();
    open.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _};
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)?;
        open.mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC);
    }
    #[cfg(not(unix))]
    std::fs::create_dir_all(dir)?;
    let mut file = open.open(path)?;
    if !file.metadata()?.is_file() {
        return Err(std::io::Error::other("not a plain file"));
    }
    file.write_all(line.as_bytes())
}

/// Every line naming the change `slug` in workspace `ws`'s notes, oldest first: none while
/// there is no note file. `Err` when the file is there and can't be read whole, which the
/// caller reads as "keep". A line that is not a note is skipped: it vouches for nothing.
pub fn of(plane: &Path, ws: &str, slug: &str) -> Result<Vec<Started>, String> {
    let path = file_for(plane, ws)?;
    let text = match read_no_link(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("{} could not be read: {e}", path.display())),
    };
    let mut lines: Vec<Started> = text
        .lines()
        .filter_map(|raw| serde_json::from_str::<Value>(raw).ok())
        .filter_map(|value| Started::of(&value))
        .filter(|line| line.change == slug)
        .collect();
    lines.sort_by(|a, b| a.ts.cmp(&b.ts));
    Ok(lines)
}

/// `path`'s text, never through a link at its name, and only from a plain file.
fn read_no_link(path: &Path) -> std::io::Result<String> {
    use std::io::Read as _;
    let mut open = std::fs::OpenOptions::new();
    open.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        open.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC);
    }
    let mut file = open.open(path)?;
    if !file.metadata()?.is_file() {
        return Err(std::io::Error::other("not a plain file"));
    }
    let mut text = String::new();
    file.read_to_string(&mut text)?;
    Ok(text)
}

/// **The change a start wrote, let go of with its branch** (#9505): when `branch` of `repo` is
/// deleted, the change named `branch` is deleted too, but only when all of these hold:
///
/// - a line here says a start made it, with that one member;
/// - its record on disk is still byte for byte what that start wrote (any edit keeps it);
/// - no line of the landing log or of pending landings names it, whatever the line's other
///   fields (`purlis change revert` and an in-flight land read the record), and every one of
///   those files was read whole.
///
/// All of it is read in the workspace's turn ([`turn`]), which purlis's own writers of a record
/// and of a log line take too ([`store::write`], `store::append_line`), and under the
/// `changes/` store's lock ([`crate::held::Store::lock`]), which a writer out of the turn's
/// reach takes instead, so none of them writes between the reads and the remove. `changes/` is
/// taken first and the turn only then: a chat can hold `changes/`, and a delete waiting on it
/// with the turn held would hold up every writer of purlis's meanwhile. A lock file out of
/// reach refuses the delete: the change is kept. Anything
/// that can't be read keeps the record: `Ok(None)` when it was kept, `Err` (also kept) when the
/// store refused. Whether a request is still open for the branch is not asked: that is the
/// forge's, and a branch purlis deletes has reached its base. `Ok(Some(line))` names what went,
/// for the removal to show.
///
/// Off Unix nothing is let go of: the store's hold and lock are Unix's.
pub fn let_go(plane: &Path, ws: &str, repo: &str, branch: &str) -> Result<Option<String>, String> {
    let slug = branch;
    if !super::record::name_ok(slug) || !store::exists(plane, ws, slug) {
        return Ok(None);
    }
    let notes = of(plane, ws, slug)?;
    let noted = |text: &str| {
        let sum = digest(text);
        notes
            .iter()
            .any(|line| line.repo == repo && line.branch == branch && line.sha256 == sum)
    };
    if !notes
        .iter()
        .any(|line| line.repo == repo && line.branch == branch)
    {
        return Ok(None);
    }
    let_go_noted(plane, ws, slug, &noted)
}

#[cfg(unix)]
fn let_go_noted(
    plane: &Path,
    ws: &str,
    slug: &str,
    noted: &dyn Fn(&str) -> bool,
) -> Result<Option<String>, String> {
    use super::landing::{LOG_DIRNAME, log_dir};
    use super::pending::PENDING_DIRNAME;

    let path = store::path_for(plane, ws, slug).map_err(|e| e.to_string())?;
    crate::contain::writable(plane, &path).map_err(|e| e.to_string())?;
    crate::contain::readable(plane, &log_dir(plane, ws)).map_err(|e| e.to_string())?;
    let Some(changes) = store::held_changes(plane, ws)? else {
        return Ok(None);
    };
    // `changes/` first, which a chat can hold: never wait on it in the turn.
    let _writer_out_of_reach = changes.lock()?;
    let _turn = turn(plane, ws)?.ok_or_else(|| {
        "the turn on the workspace's changes could not be taken, so the change is kept".to_owned()
    })?;
    let name = format!("{slug}.json");
    let Some(text) = changes.read_raw(&name)? else {
        return Ok(None);
    };
    if !noted(&text) {
        return Ok(None);
    }
    if named_in_logs(&changes, &[LOG_DIRNAME], slug)?
        || named_in_logs(&changes, &[LOG_DIRNAME, PENDING_DIRNAME], slug)?
    {
        return Ok(None);
    }
    // Once more, right before the remove: a hand edit takes no lock.
    if changes.read_raw(&name)?.as_deref() != Some(text.as_str()) {
        return Ok(None);
    }
    changes
        .remove(&name)
        .map_err(|e| format!("could not delete {}: {e}", path.display()))?;
    let line = format!("Removed the empty change {slug} its start made");
    tracing::info!("purlis: {line} (workspace {ws})");
    Ok(Some(line))
}

#[cfg(not(unix))]
fn let_go_noted(
    _plane: &Path,
    _ws: &str,
    _slug: &str,
    _noted: &dyn Fn(&str) -> bool,
) -> Result<Option<String>, String> {
    Ok(None)
}

/// **Whether any `*.jsonl` in the folder `below` the held `changes/` names `slug`**, read
/// strictly: a line whose `change` is `slug` counts whatever its other fields are. An absent
/// folder names nothing; a folder, a file or a line that can't be read is an `Err`, never "no",
/// and so is an entry named as a log that is not a plain file with one name (a link, a hard
/// link, a FIFO, a folder: #9518), which may hold or hide such a line.
#[cfg(unix)]
fn named_in_logs(changes: &crate::held::Store, below: &[&str], slug: &str) -> Result<bool, String> {
    let mut held: Option<crate::held::Store> = None;
    for sub in below {
        let from = held.as_ref().unwrap_or(changes);
        match from.sub(sub, false).map_err(String::from)? {
            Some(next) => held = Some(next),
            None => return Ok(false),
        }
    }
    let Some(held) = held else {
        return Err("no log folder was named".to_owned());
    };
    let shown = below.join("/");
    for name in held.names()? {
        if !(name.ends_with(".jsonl") && name.len() > ".jsonl".len()) {
            continue;
        }
        let text = held
            .read_log(&name)?
            .ok_or_else(|| format!("{shown}/{name} went while it was read"))?;
        for raw in text.lines() {
            let raw = raw.trim();
            if raw.is_empty() {
                continue;
            }
            let value: Value = serde_json::from_str(raw)
                .map_err(|_| format!("a line of {shown}/{name} is not JSON"))?;
            if value.get("change").and_then(Value::as_str) == Some(slug) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}
