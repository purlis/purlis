// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! What the lock's two stores ([`super::cache`], [`super::accepted`]) share: one JSON file per
//! repo in a folder of purlis's data home, named by the SHA-256 of its
//! [`Place`](crate::work::cache::Place) as the item cache names its files, so no name a forge
//! gives reaches a path; read through no link, and written whole or not at all.

use std::io;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde::de::DeserializeOwned;
use sha2::{Digest, Sha256};

use crate::work::cache::Place;

/// The most of a file read. A repo's facts are a few rulesets; a file past this is no one's.
pub(super) const MOST_BYTES: usize = 1024 * 1024;

/// The file `place`'s entry is kept in, in `dir`.
pub(super) fn file_of(dir: &Path, place: &Place) -> PathBuf {
    let name: String = Sha256::digest(place.as_str().as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    dir.join(format!("{name}.json"))
}

/// **`place`'s file in `dir`, as `T`**: `None` where there is none, where it is a link, past
/// [`MOST_BYTES`], or not a `T`. An error only where the file is there and cannot be read.
pub(super) fn read<T: DeserializeOwned>(dir: &Path, place: &Place) -> io::Result<Option<T>> {
    let bytes = match crate::contain::read_no_link(dir, &file_of(dir, place)) {
        Ok(bytes) => bytes,
        Err(why)
            if matches!(
                why.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::PermissionDenied
            ) =>
        {
            // Not there, or a link where the file should be: not ours.
            return Ok(None);
        }
        Err(why) => return Err(why),
    };
    if bytes.len() > MOST_BYTES {
        return Ok(None);
    }
    Ok(serde_json::from_slice(&bytes).ok())
}

/// **Writes `value` as `place`'s file in `dir`**, whole or not at all, readable by this user
/// alone.
pub(super) fn write<T: Serialize>(dir: &Path, place: &Place, value: &T) -> io::Result<()> {
    let bytes = serde_json::to_vec(value).map_err(io::Error::other)?;
    if bytes.len() > MOST_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{}'s entry would pass the store's size", place.as_str()),
        ));
    }
    crate::rewrite::create_dir_all(dir)?;
    crate::rewrite::replace(
        dir,
        &file_of(dir, place),
        &bytes,
        crate::rewrite::Mode::Private,
    )
}
