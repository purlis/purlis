// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The small JSON files beside Removed** (design §3.6, R-161): `folders-seen.json`,
//! `sweep-consent.json`, `clock.json` and `deleting-priority.json` in `<state>`. One reader,
//! which reads a file that is not there or cannot be read (torn, a link, not JSON) as empty; and
//! one writer, which writes a temp file and renames it over the file, so a reader never sees
//! half of one.
//! `setting-hold.json` is not one of them: it reads unreadable as held (design §3.10).

use std::io;
use std::path::Path;

/// One of the small files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Small {
    FoldersSeen,
    SweepConsent,
    Clock,
    /// Why the deleting children run at normal priority, where the background class was refused
    /// (A4.2b, R-501, R-146): what the deleting queue last found, for `purlis doctor`.
    DeletingPriority,
}

impl Small {
    pub const ALL: [Small; 4] = [
        Small::FoldersSeen,
        Small::SweepConsent,
        Small::Clock,
        Small::DeletingPriority,
    ];

    /// Its name in `<state>`.
    pub fn name(self) -> &'static str {
        match self {
            Self::FoldersSeen => "folders-seen.json",
            Self::SweepConsent => "sweep-consent.json",
            Self::Clock => "clock.json",
            Self::DeletingPriority => "deleting-priority.json",
        }
    }
}

/// What `which` in `state` holds; `T::default()` where it is not there or cannot be read.
pub fn read<T: serde::de::DeserializeOwned + Default>(state: &Path, which: Small) -> T {
    use std::io::Read as _;

    let path = state.join(which.name());
    // Through the folder's held descriptor: a link, or a file or folder not this user's alone,
    // reads as empty.
    let read = purlis_same_user::PrivateDirectory::open_existing(state)
        .and_then(|folder| folder.open_file(which.name()))
        .and_then(|mut file| {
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

/// **What [`Small::DeletingPriority`] holds** (R-501, R-146): why the deleting children last ran
/// plain, where the system refused the background class; `None` once a child ran in it again.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Priority {
    pub plain: Option<String>,
}
