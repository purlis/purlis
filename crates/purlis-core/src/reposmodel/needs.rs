// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What needs the person, and the one count of it** (M2, design §7.1).

use jiff::Timestamp;

use super::{Checks, FolderNeedsYou, ReposModel, WorkspaceRepos};

/// Whether an open request can merge as it stands, as the forge says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mergeable {
    Clean,
    Conflicts,
    Unknown,
}

/// An open request of a folder's branch, as the RequestCache keeps it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenRequest {
    pub number: u64,
    pub mergeable: Mergeable,
    pub checks: Checks,
}

/// The forge cache's last recorded state for a folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedCi {
    pub state: Option<String>,
    pub request: Option<u64>,
    pub at: Timestamp,
}

/// What each source says of one folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sources {
    pub request: Option<OpenRequest>,
    pub ci: Option<RecordedCi>,
    pub behind: Option<u32>,
    pub changed: Option<u32>,
    pub chat_in_it: bool,
    pub plane_layers: Vec<String>,
    pub folder_layers: Vec<String>,
}

pub fn needs_you(_sources: &Sources) -> Vec<FolderNeedsYou> {
    Vec::new()
}

pub fn in_urgency_order(_needs: &mut [FolderNeedsYou]) {}

pub fn badge(_ws: &WorkspaceRepos) -> u32 {
    0
}

pub fn badge_of(_model: &ReposModel) -> u32 {
    0
}

#[cfg(test)]
mod tests;
