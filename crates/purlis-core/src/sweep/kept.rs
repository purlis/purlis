// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The kept readings** (M5, R-078, design §3.2, §8.4): each workspace's last listing and each
//! listed folder's last answer, at `<data>/folder-readings/<clone key>.json`, so a reopened
//! project's `repos_model` answers at once, marked stale, before any git runs, and the open
//! sweep reads behind them.
//!
//! - **Machine tier, device-bound, rebuildable** (`docs/plane-format.md`): losing it costs one
//!   open sweep's wait, which reads every folder again anyway.
//! - **Bounded to the folders git lists**: a workspace's entries are its last listing's
//!   folders, and an answer is kept only for a folder that listing names the same way
//!   ([`Readings::listed`]). A workspace the project no longer has is not written.
//! - **Read and written on the sweeper's thread only**, never on the opening thread or
//!   `repos_model`'s (R-072, ADR 0086 row A1).
//! - **The user's alone**: the folder `0700` and the file `0600`, written through
//!   `purlis-same-user`'s checked directory and read only when it is this user's and nobody
//!   else's, to at most 4 MiB. One that cannot be read so is read as none, and the log says so.
//!   Not kept on Windows before G1, as the sizes file is not.
//! - Phase 3's B5 adds the per-folder stamps with the base tip beside each answer.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::sweeper::{Answer, Listing, Seen};
use super::{Folder, Kept, ListedFolder, Removal};

/// The folder under `<data>`.
pub const DIR: &str = "folder-readings";

/// The file's version.
const V: u32 = 1;

/// The most the file is read to, as the sizes file: one folder's entry is under 200 bytes.
const AT_MOST: u64 = 4 * 1024 * 1024;

/// **One folder's last answer**, as stored: finished, with how it stands, or kept, with why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Said {
    Finished(Removal),
    Kept(Kept),
}

/// One folder of a workspace's listing, and its last answer where it had one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Entry {
    #[serde(flatten)]
    listed: ListedFolder,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    said: Option<Said>,
    /// When the answer was heard.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    said_at: Option<jiff::Timestamp>,
}

/// One workspace's last listing, as stored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Workspace {
    ws: String,
    /// When it was listed.
    at: jiff::Timestamp,
    repos: Vec<String>,
    folders: Vec<Entry>,
}

/// The file as it is stored.
#[derive(Debug, Serialize, Deserialize)]
struct Stored {
    v: u32,
    workspaces: Vec<Workspace>,
}

/// **A project's kept readings**: each workspace's last listing, and the answers of the folders
/// it lists.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Readings {
    listings: BTreeMap<String, Listing>,
    answers: BTreeMap<Folder, Answer>,
}

impl Readings {
    /// Where the project at `root` keeps its readings under the data home `data`:
    /// `<data>/folder-readings/<clone key>.json`.
    pub fn file(data: &Path, root: &Path) -> PathBuf {
        data.join(DIR)
            .join(format!("{}.json", crate::plane::CloneKey::of(root).as_str()))
    }

    /// **The kept readings of the project at `root`**, every answer stale: none where there is no
    /// file, or one that is not this user's alone or does not read, since the open sweep reads
    /// every folder again.
    pub fn load(data: &Path, root: &Path) -> Readings {
        let Some(stored) = read(&Self::file(data, root)) else {
            return Readings::default();
        };
        let mut readings = Readings::default();
        for ws in stored.workspaces {
            let mut folders = Vec::with_capacity(ws.folders.len());
            for entry in ws.folders {
                if let (Some(said), Some(at)) = (entry.said, entry.said_at) {
                    let answer = match said {
                        Said::Finished(removal) => Ok(removal),
                        Said::Kept(kept) => Err(kept),
                    };
                    readings.answers.insert(
                        entry.listed.folder.clone(),
                        Answer {
                            answer,
                            at,
                            stale: true,
                        },
                    );
                }
                folders.push(entry.listed);
            }
            readings.listed(&ws.ws, ws.at, ws.repos, folders);
        }
        readings
    }

    /// **What the sweeper has seen, to keep**: the listing of each workspace it reads, and the
    /// answer of each folder that listing names.
    pub fn of(seen: &Seen) -> Readings {
        let workspaces: BTreeSet<&str> = seen.workspaces.iter().map(String::as_str).collect();
        let mut readings = Readings::default();
        for (ws, listing) in &seen.listings {
            if !workspaces.contains(ws.as_str()) {
                continue;
            }
            readings.listings.insert(ws.clone(), listing.clone());
            for listed in &listing.folders {
                if let Some(answer) = seen.answers.get(&listed.folder) {
                    readings
                        .answers
                        .insert(listed.folder.clone(), answer.clone());
                }
            }
        }
        readings
    }

    /// **The retention rule**: `ws`'s listing is now `folders`, and an answer stays only for a
    /// folder this listing names as the last one did. A folder git no longer lists, or lists on
    /// another branch or path, loses its answer and its entry.
    pub fn listed(
        &mut self,
        ws: &str,
        at: jiff::Timestamp,
        repos: Vec<String>,
        folders: Vec<ListedFolder>,
    ) {
        let before = self.listings.get(ws);
        let same = |folder: &Folder| {
            let now = folders.iter().find(|one| one.folder == *folder);
            let then =
                before.and_then(|listing| listing.folders.iter().find(|one| one.folder == *folder));
            now.is_some() && (before.is_none() || now == then)
        };
        self.answers
            .retain(|folder, _| folder.ws != ws || same(folder));
        self.listings.insert(
            ws.to_owned(),
            Listing {
                at,
                repos,
                folders,
            },
        );
    }

    /// Keeps `answer`, heard at `at`, as `folder`'s, stale: what a reading from an earlier
    /// launch is.
    pub fn answered(&mut self, folder: Folder, answer: Result<Removal, Kept>, at: jiff::Timestamp) {
        self.answers.insert(
            folder,
            Answer {
                answer,
                at,
                stale: true,
            },
        );
    }

    /// `ws`'s kept listing.
    pub fn listing(&self, ws: &str) -> Option<&Listing> {
        self.listings.get(ws)
    }

    /// `folder`'s kept answer.
    pub fn answer(&self, folder: &Folder) -> Option<&Answer> {
        self.answers.get(folder)
    }

    /// Every workspace's kept listing and every kept answer, to be taken into a [`Seen`].
    pub(crate) fn into_parts(self) -> (BTreeMap<String, Listing>, BTreeMap<Folder, Answer>) {
        (self.listings, self.answers)
    }

    /// **Writes the readings** for the project at `root` under `data`, replacing the file whole.
    pub fn save(&self, data: &Path, root: &Path) -> io::Result<()> {
        let stored = Stored {
            v: V,
            workspaces: self
                .listings
                .iter()
                .map(|(ws, listing)| Workspace {
                    ws: ws.clone(),
                    at: listing.at,
                    repos: listing.repos.clone(),
                    folders: listing
                        .folders
                        .iter()
                        .map(|listed| {
                            let answer = self.answers.get(&listed.folder);
                            Entry {
                                listed: listed.clone(),
                                said: answer.map(|answer| match &answer.answer {
                                    Ok(removal) => Said::Finished(removal.clone()),
                                    Err(kept) => Said::Kept(kept.clone()),
                                }),
                                said_at: answer.map(|answer| answer.at),
                            }
                        })
                        .collect(),
                })
                .collect(),
        };
        let bytes = serde_json::to_vec(&stored).map_err(io::Error::other)?;
        write(&Self::file(data, root), &bytes)
    }
}

/// The kept file, or none, said in the log where one was there and could not be read.
#[cfg(unix)]
fn read(path: &Path) -> Option<Stored> {
    let text = match purlis_same_user::read_private_file_at_most(path, AT_MOST) {
        Ok(text) => text,
        Err(why) if why.kind() == io::ErrorKind::NotFound => return None,
        Err(why) => {
            tracing::warn!(path = %path.display(), %why, "the kept folder readings were not read: every folder is read again");
            return None;
        }
    };
    match serde_json::from_str::<Stored>(&text) {
        Ok(file) if file.v == V => Some(file),
        Ok(file) => {
            tracing::warn!(path = %path.display(), v = file.v, "the kept folder readings are of another version: every folder is read again");
            None
        }
        Err(why) => {
            tracing::warn!(path = %path.display(), %why, "the kept folder readings do not read: every folder is read again");
            None
        }
    }
}

#[cfg(unix)]
fn write(file: &Path, bytes: &[u8]) -> io::Result<()> {
    let (Some(dir), Some(name)) = (file.parent(), file.file_name().and_then(|n| n.to_str())) else {
        return Err(io::Error::other("the kept readings' file has no folder"));
    };
    purlis_same_user::PrivateDirectory::open(dir)?.replace_file(name, bytes)
}

/// Not kept on Windows before G1: every open reads every folder before it answers.
#[cfg(not(unix))]
fn read(_: &Path) -> Option<Stored> {
    let _ = AT_MOST;
    None
}

#[cfg(not(unix))]
fn write(_: &Path, _: &[u8]) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "the kept folder readings are not kept on Windows yet",
    ))
}
