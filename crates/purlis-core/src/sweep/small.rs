// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The small JSON files beside Removed** (design §3.6, R-161): `folders-seen.json`,
//! `sweep-consent.json` and `clock.json` in `<state>`. One reader, which reads a file that is not
//! there or cannot be read (torn, a link, not JSON) as empty; and one writer, which writes a
//! temp file and renames it over the file, so a reader never sees half of one.
//! `setting-hold.json` is not one of them: it reads unreadable as held (design §3.10).

use std::io;
use std::path::Path;

/// One of the small files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Small {
    FoldersSeen,
    SweepConsent,
    Clock,
}

impl Small {
    pub const ALL: [Small; 3] = [Small::FoldersSeen, Small::SweepConsent, Small::Clock];

    /// Its name in `<state>`.
    pub fn name(self) -> &'static str {
        match self {
            Self::FoldersSeen => "folders-seen.json",
            Self::SweepConsent => "sweep-consent.json",
            Self::Clock => "clock.json",
        }
    }
}

/// What `which` in `state` holds; `T::default()` where it is not there or cannot be read.
pub fn read<T: serde::de::DeserializeOwned + Default>(state: &Path, which: Small) -> T {
    use std::io::Read as _;

    let path = state.join(which.name());
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    let read = crate::contain::nofollow(&mut options)
        .open(&path)
        .and_then(|mut file| {
            if !file.metadata()?.is_file() {
                return Err(io::Error::other("not a regular file"));
            }
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes)?;
            serde_json::from_slice(&bytes).map_err(io::Error::other)
        });
    match read {
        Ok(value) => value,
        Err(why) => {
            if why.kind() != io::ErrorKind::NotFound {
                tracing::warn!("purlis: {} reads as empty: {why}", path.display());
            }
            T::default()
        }
    }
}

/// Writes `value` as `which` in `state`, by a temp file renamed over it.
pub fn write<T: serde::Serialize>(state: &Path, which: Small, value: &T) -> io::Result<()> {
    let bytes = serde_json::to_vec(value).map_err(io::Error::other)?;
    purlis_same_user::PrivateDirectory::open(state)?.replace_file(which.name(), &bytes)
}
