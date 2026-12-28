// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What the decision on a merge came to, and the words it is told in** (#10647).
//!
//! [`ChatPolicy::decide_merging`](super::ChatPolicy::decide_merging) answers a [`Merging`] beside
//! its decision. Every sentence here is about merging along the lineage and nothing else, so
//! `tools/merge-lineage-words.test.mjs` reads the whole file for its vocabulary.

use crate::forge::createdbranches::NotOwned;

/// **What the decision on a merge came to**, under `guards.merge` = `log` or `off`.
///
/// **The order the conditions are read in**, each a value here, so that a chat is never sent for
/// one thing and then stopped by another it could have been told of first:
///
/// 1. the pin and the request's own shape: [`Self::Refused`], and nobody is asked;
/// 2. whose the head is, and how the chat stands to them: [`Self::Held`];
/// 3. every other hold, the base's among them: [`Self::Held`];
/// 4. the vouch, last: [`Self::Refused`].
///
/// No hold follows the vouch, so a refusal for want of one has no later hold to name. **A
/// condition ever placed after it must be named in that refusal**, or a chat vouches and is then
/// held for a reason purlis already knew. The third and fourth steps have no condition yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Merging {
    /// The request merges and enqueues nothing, or was refused before it was read as a merge.
    NotAMerge,
    /// It is sent to the forge, without the person.
    Carried {
        /// The request's number.
        request: u64,
        /// The commit it is pinned to, in lower case.
        head: String,
        /// The lasting id of the chat whose vouch it is carried on. `None`: no merge needs one
        /// yet.
        voucher: Option<String>,
    },
    /// The person is asked.
    Held(MergeHeldBy),
    /// It is not sent and nobody is asked: this is what the chat is told, whole.
    Refused(String),
}

/// **The rule that held a merge `guards.merge` = `log` or `off` would have carried** (#9745), so
/// the chat can tell the person which it was. Words alone: the merge was held before one is made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MergeHeldBy {
    /// The forge did not say which head it merges, for which request or into which branch.
    HeadUnread,
    /// It is pinned to a commit other than the head the forge says now.
    PinIsNotTheHead,
    /// The head is a fork's, or a branch no chat may delete.
    KeptFromChats,
    /// The chat holds the head by the person's Allow, which lets it add to it and no more.
    OnlyAllowed,
    /// The head is the chat's own branch, and moved since the push the record holds.
    MovedSince,
    /// The record gives the chat no tip on the head of `request`, and why, where that is known.
    NotOwned { why: Option<NotOwned>, request: u64 },
}

impl MergeHeldBy {
    /// The sentence the 403 ends with. Only a rule about deleting the head speaks of that.
    pub(super) fn said(self) -> String {
        let unowned;
        let why = match self {
            Self::HeadUnread => "purlis could not read that head from the forge",
            Self::PinIsNotTheHead => {
                "the merge names another commit than the head the forge has now"
            }
            Self::KeptFromChats => {
                "the forge may delete the head once merged, and that head is a fork's, or a branch \
                 that is protected or whose protection could not be read"
            }
            Self::OnlyAllowed => {
                "the forge may delete the head once merged, and this chat has that branch by the \
                 person's Allow, which lets it only add to it"
            }
            Self::MovedSince
            | Self::NotOwned {
                why: Some(NotOwned::MovedSince),
                ..
            } => {
                "this chat does not own the head at the forge's tip: the branch moved since the \
                 push purlis recorded"
            }
            Self::NotOwned {
                why: Some(NotOwned::DoesNotCount),
                request,
            } => {
                unowned = format!("no chat in this lineage owns the head of request {request}");
                unowned.as_str()
            }
            Self::NotOwned {
                why: Some(NotOwned::Nobody),
                ..
            } => {
                "this chat does not own the head at the forge's tip: purlis has no record of \
                 a chat's push to that branch"
            }
            Self::NotOwned { why: None, .. } => {
                "this chat does not own the head at the forge's tip"
            }
        };
        format!("Held whatever `guards.merge` says: {why}.")
    }
}

/// What a chat is told of a merge refused for `why`, its own shape, with nobody asked.
pub(super) fn nobody_was_asked(why: &str) -> String {
    format!("purlis holds merges. Nobody was asked, so the merge will not happen: {why}.")
}
