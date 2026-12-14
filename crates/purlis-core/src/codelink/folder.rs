// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat's branch folder, on the runner it starts on** (#9608): the desktop names the folder
//! the chat stands in and sends its branch ([`super::bundle_branch`]); the runner checks that
//! branch out in the same place in its own clone, so the chat works on its task's branch there as
//! it would here. Only names cross: each end finds the folder in its own project.

use std::path::{Path, PathBuf};

use purlis_session_protocol::session::BranchFolder;

/// **The branch folder `cwd` is in**, in the project at `root`, as a runner is told of it: none
/// where `cwd` is in no branch folder, or the folder is on no branch.
pub fn branch_folder_of(root: &Path, cwd: &Path) -> Option<(String, BranchFolder)> {
    let _ = (root, cwd);
    None
}

/// **The branch folder `folder` of `workspace`, on this runner**, checked out on its branch
/// where it is not there yet.
pub fn stand(root: &Path, workspace: &str, folder: &BranchFolder) -> Result<PathBuf, String> {
    let _ = (root, workspace, folder);
    Err("not yet".to_owned())
}

#[cfg(test)]
mod tests;
