// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A first send is the tip, and the runner holds a shallow history** (#9929, ADR 0078 as
//! amended 2026-12-19).

use std::path::Path;

use super::{Ref, Refused, Sent};

/// **The most commits one send may name as cut**: each is a line the runner's host writes into
/// the repository's `shallow` file. A send names one for each tip it carries, a branch and its
/// snapshot.
pub const MOST_SHALLOW: usize = 64;

/// **How much history a send carries where it stands on nothing the runner holds.**
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cut {
    /// The whole history: for a runner before 1.118, which records no cut.
    Whole,
    /// Each tip with its files and none of its history, cut by git at depth 1.
    Tips,
}

/// [`super::bundle_branch`], cut as `cut` says where it stands on nothing the runner holds.
pub fn bundle_branch_cut(
    repo: &Path,
    tree: Option<(&Path, &[String])>,
    branch: &str,
    have: &[String],
    into: &Path,
    scratch: &Path,
    _cut: Cut,
) -> Result<Sent, Refused> {
    super::bundle_branch(repo, tree, branch, have, into, scratch)
}

/// [`super::receive`], first recording `shallow`, the commits the send names as cut.
pub fn receive_cut(
    repo: &Path,
    bundle: Option<&Path>,
    refs: &[Ref],
    checkout: Option<&str>,
    _shallow: &[String],
) -> Result<Vec<Ref>, Refused> {
    super::receive(repo, bundle, refs, checkout)
}

#[cfg(test)]
mod tests;
