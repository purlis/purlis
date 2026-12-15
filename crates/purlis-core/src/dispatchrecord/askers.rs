// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The newest session record each asking chat wrote** (#8558): `app/dispatches/askers/<ULID>.json`,
//! one small file per chat, by the chat's ULID.
//!
//! Before it, every record a chat had ever asked for kept the chat's newest session record
//! itself ([`super::Record::asker_last_record`]), so each session record the chat wrote read
//! every record in the store and rewrote every one it had asked for, under the store's lock: a
//! steward that had asked for hundreds of tasks rewrote hundreds of files before its record's
//! answer, and under a build's load that answer timed out ("os error 35"). Now the chat's
//! newest is written once, here, and a record keeps it only as an older build wrote it, or as
//! it was when the record was last written for another reason.
//!
//! **What it is read for:** which chat wrote a session record, where no record names it
//! ([`wrote`]): what a Resume from that record is matched by. And when the chat last wrote one
//! ([`since`]): every dispatch it asked for before then names a session record already, so the
//! next only looks at the dispatches opened since.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The folder in the store's that holds them.
pub const DIR_NAME: &str = "askers";

/// The file's version: one of another is read as none.
const VERSION: u32 = 1;

/// The most of one file read.
const MOST_BYTES: u64 = 8 * 1024;

/// What a chat's file holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Newest {
    v: u32,
    /// The newest session record the chat wrote, by its project-relative path.
    pub last: String,
    /// When it was written, as the app saw it.
    pub at: jiff::Timestamp,
    /// **Where a dispatch's record could not be written as this one was** (#9641): the time
    /// the earliest such dispatch was opened. Every dispatch the chat asked for or worked that
    /// was opened before it names a session record; one opened since may not, and the next
    /// record looks at it again ([`since`]). Absent where every write held, and `at` says it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unlisted_from: Option<jiff::Timestamp>,
}

/// The folder of the project at `root`.
pub fn dir(root: &Path) -> PathBuf {
    super::dir(root).join(DIR_NAME)
}

/// The file of chat `id`, for an id that is a ULID: the only names read or written here.
fn path_of(root: &Path, id: &str) -> Option<PathBuf> {
    super::an_id(id).then(|| dir(root).join(format!("{id}.json")))
}

/// Whether `name` is one of this folder's files, or a temp its write left when cut short:
/// what [`crate::retention`] collects here.
pub(crate) fn ours(name: &str) -> bool {
    let named = |name: &str| name.strip_suffix(".json").is_some_and(super::an_id);
    named(name)
        || crate::rewrite::temp_of(name)
            .and_then(|temp| temp.of)
            .is_some_and(named)
}

/// What chat `id` last wrote, where its file reads.
pub fn newest(root: &Path, id: &str) -> Option<Newest> {
    use std::io::Read;
    let path = path_of(root, id)?;
    let file = crate::contain::open_no_link(root, &path).ok()?;
    if !file.metadata().ok()?.file_type().is_file() {
        return None;
    }
    let mut text = String::new();
    file.take(MOST_BYTES).read_to_string(&mut text).ok()?;
    serde_json::from_str::<Newest>(&text)
        .ok()
        .filter(|newest| newest.v == VERSION)
}

/// Chat `id` wrote the session record at `path` at `at`; `unlisted_from` is when the earliest
/// dispatch was opened whose record could not be written to name it ([`Newest::unlisted_from`]).
/// Under the store's lock, which the caller holds.
pub(super) fn wrote_at(
    root: &Path,
    id: &str,
    path: &str,
    at: jiff::Timestamp,
    unlisted_from: Option<jiff::Timestamp>,
) -> std::io::Result<()> {
    let file = path_of(root, id).ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "an asking chat's file is named by its ULID",
        )
    })?;
    crate::rewrite::create_dir_all(&dir(root))?;
    let text = serde_json::to_string(&Newest {
        v: VERSION,
        last: path.to_owned(),
        at,
        unlisted_from: unlisted_from.filter(|from| *from < at),
    })
    .map_err(std::io::Error::other)?;
    crate::rewrite::replace(
        root,
        &file,
        format!("{text}\n").as_bytes(),
        crate::rewrite::Mode::Private,
    )
}

/// **The ULID of the chat whose newest session record is `path`**, where one's file says so:
/// what a Resume from a record no dispatch names any longer is matched by. Reads the folder,
/// which holds one small file per chat that wrote a record in the last
/// [`crate::retention::KEEP_FOR`]; a Resume is the person's press, and rare.
pub fn wrote(root: &Path, path: &str) -> Option<String> {
    let entries = std::fs::read_dir(dir(root)).ok()?;
    entries
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter_map(|name| name.strip_suffix(".json").map(str::to_owned))
        .filter(|id| super::an_id(id))
        .find(|id| newest(root, id).is_some_and(|newest| newest.last == path))
}

/// **The earliest a dispatch chat `id` asked for or worked may have been opened and still name
/// no session record**, in Unix milliseconds: when the chat last wrote one, where its file says
/// (or, where a record's write failed then, when the earliest such dispatch was opened,
/// #9641), or else when the chat itself was minted (its ULID's time), since it asked for
/// nothing before it was. Less [`super::END_SKEW`] either way, for a clock that moved. `None` where
/// neither can be told, and every dispatch it asked for is looked at.
pub(super) fn since(root: &Path, id: &str) -> Option<i64> {
    let from = match newest(root, id) {
        Some(newest) => newest.unlisted_from.unwrap_or(newest.at).as_millisecond(),
        None => i64::try_from(ulid::Ulid::from_string(id).ok()?.timestamp_ms()).ok()?,
    };
    Some(from.saturating_sub(i64::try_from(super::END_SKEW.as_millis()).unwrap_or(i64::MAX)))
}

/// When dispatch `id` was opened, in Unix milliseconds: its ULID's time.
pub(super) fn minted(id: &str) -> Option<i64> {
    i64::try_from(ulid::Ulid::from_string(id).ok()?.timestamp_ms()).ok()
}
