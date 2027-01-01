// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What the Repos view says of a removal** (F3, #8165; design §3.6, §7.1): each line of Removed
//! as the model holds it, with why it was safe in window words.
//!
//! - **The sentence is from the line's `why`** (R-163), never from what triggered it: a trigger
//!   is in the record only.
//! - **The base is named from the line**, never typed here, and every name the line holds is said
//!   as one plain line (D28.14): a chat may have chosen it.

use crate::sweep::removed::Entry;

/// **Why `entry`'s removal was safe, in window words** (R-163, R-164): design §3.6's sentence;
/// then what became of the branch, where a folder was removed and the sentence does not say it;
/// then the size, once, where it is known.
pub fn why_said(entry: &Entry) -> String {
    let _ = entry;
    String::new()
}

/// **One moment's clearings as one line** (R-164): how many folders lost their build outputs and
/// what that freed, in bytes.
pub fn clearings_said(folders: usize, bytes: f64) -> String {
    let _ = (folders, bytes);
    String::new()
}

#[cfg(test)]
mod tests;
