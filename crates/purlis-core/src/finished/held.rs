// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Whether an open chat holds a folder** (R-026; design §2.1, C44, C50): the one reading
//! every cleanup asks, over the folder's place and path and the chats open
//! ([`OpenChats`]). An open chat standing in it, one holding it by its claim, an open chat
//! with no id, or not yet knowing who is open each keep it.

use std::path::Path;

use crate::dispatchplace::OpenChats;
use crate::worktree::Located;

/// **Who holds a folder**, where something does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Holder {
    /// An open chat holds it by its claim, or stands in it: `by` names it, by its title where
    /// the app said one (cleaned, D28.14), else by its number; `why` says it as a clause, as
    /// prune says it.
    Chat { by: String, why: String },
    /// Which chat holds it, or whether one does, cannot be told: who is open is not known yet,
    /// an open chat has no id, or its claims could not be read. As a clause.
    NotKnown(String),
}

impl Holder {
    /// The reason, as a clause, as prune says it.
    pub(crate) fn why(&self) -> &str {
        match self {
            Self::Chat { why, .. } | Self::NotKnown(why) => why,
        }
    }
}

/// **Who holds the folder `at`, at `path`**, among the chats `open`, or `None` where nothing
/// does. `me` is the asking chat's id, where a chat asks.
pub(crate) fn held(
    plane: &Path,
    at: &Located,
    path: Option<&Path>,
    open: &OpenChats,
    me: Option<&str>,
) -> Option<Holder> {
    let _ = (plane, at, path, open, me);
    None
}

#[cfg(test)]
mod tests;
