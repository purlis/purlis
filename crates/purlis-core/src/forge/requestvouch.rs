// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The vouches chats gave for a request's head**, the app's own record (#10501).
//!
//! A vouch is the app's record that a chat looked at a request's head at one commit and said it
//! is ready, or not ready.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The file, in purlis's directory of the machine config root.
pub fn file_in(config_root: &Path) -> PathBuf {
    config_root.join("vouches.jsonl")
}

/// What a chat said of a request's head.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Verdict {
    #[serde(rename = "ready")]
    Ready,
    #[serde(rename = "not ready")]
    NotReady,
}

/// One vouch, as one line of the record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Vouch {
    pub project_id: String,
    pub host: String,
    pub repo_id: u64,
    pub branch: String,
    pub sha: String,
    pub request: u64,
    pub base_ref: String,
    pub chat: String,
    pub verdict: Verdict,
    pub at: String,
}

/// The record is there and can't be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unread {
    pub path: PathBuf,
    /// The first line that did not parse, from 1; `None` where the file itself did not read.
    pub line: Option<usize>,
}

/// Why a vouch was not recorded.
#[derive(Debug)]
pub enum NotRecorded {
    Unread(Unread),
    Incomplete(&'static str),
    Write(io::Error),
}

impl fmt::Display for NotRecorded {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "not written yet")
    }
}

impl std::error::Error for NotRecorded {}

/// Each chat's latest vouch at the key. **Not written yet: it answers unread.**
pub fn vouched(
    config_root: &Path,
    _project_id: &str,
    _host: &str,
    _repo_id: u64,
    _branch: &str,
    _sha: &str,
) -> Result<Vec<Vouch>, Unread> {
    Err(Unread {
        path: file_in(config_root),
        line: None,
    })
}

/// Records `vouch`. **Not written yet: it records nothing.**
pub fn record(_config_root: &Path, _vouch: &Vouch) -> Result<(), NotRecorded> {
    Err(NotRecorded::Write(io::Error::other("not written yet")))
}

#[cfg(test)]
mod tests;
