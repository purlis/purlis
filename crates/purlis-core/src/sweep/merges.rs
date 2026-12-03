// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What a changed closed list makes due** (C3.1, #8166; design §4.2 steps 1-2; D6.3, D6.4,
//! C22, C58): only what is new, and only a folder whose branch is exactly an entry's head ref.
//!
//! - **Only what is new.** An entry counts only when its `updated_at` is newer than the repo's
//!   [`Watermark`], and never when it is not `own` (a fork's, or a deleted fork's): a fork's
//!   request may carry any branch name as its head ref.
//! - **Matched by exact ref.** A folder is matched where its branch is the entry's `head_ref`,
//!   byte for byte: never by a prefix or a pattern. The head ref is the forge's text, and
//!   untrusted.
//! - **A match only makes the folder due.** Nothing here is an answer: the list does not say a
//!   request merged, nor that it is the branch's newest. The finished test asks `by_head` and
//!   reads the local tip ([`crate::finished::merged::holding`]), and nothing else finishes a
//!   folder.
//!
//! Until C3.2 stores it, the watermark is held in memory: the newest `updated_at` this watch
//! has handled.

use super::{Folder, ListedFolder};
use crate::forge::pr::Closed;

/// **A repo's watermark** (design §4.3, C58): the newest `updated_at` handled; none before the
/// first list is handled, when every own entry is new.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Watermark(Option<jiff::Timestamp>);

impl Watermark {
    /// **The entries of `list` that are new** (design §4.2 step 1): own, and newer than the
    /// watermark. The watermark moves to the newest of them.
    pub fn new_in<'a>(&mut self, list: &'a [Closed]) -> Vec<&'a Closed> {
        let new: Vec<&Closed> = list
            .iter()
            .filter(|entry| entry.own && self.0.is_none_or(|mark| entry.updated_at > mark))
            .collect();
        if let Some(newest) = new.iter().map(|entry| entry.updated_at).max() {
            self.0 = Some(newest);
        }
        new
    }
}

/// **The folders `new` makes due** (design §4.2 step 2): each listed folder, not gone, whose
/// branch is exactly a new entry's head ref, with that entry's number; each folder once.
pub fn matched(new: &[&Closed], folders: &[ListedFolder]) -> Vec<(Folder, u64)> {
    let mut due: Vec<(Folder, u64)> = Vec::new();
    for listed in folders.iter().filter(|listed| !listed.gone) {
        let Some(branch) = listed.branch.as_deref() else {
            continue;
        };
        let Some(entry) = new.iter().find(|entry| entry.head_ref == branch) else {
            continue;
        };
        if !due.iter().any(|(folder, _)| *folder == listed.folder) {
            due.push((listed.folder.clone(), entry.number));
        }
    }
    due
}
