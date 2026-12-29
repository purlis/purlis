// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What purlis itself says of a held merge** (#10656): why it is held, which chat pushed the
//! head, and what the chats said of it. The forge's facts are [`super::Facts`].
//!
//! Chats are named here by their lasting ids. What a person calls them is said as the ask is
//! listed ([`super::Waits::names`]), so a chat renamed while the ask waits changes nothing a press
//! is bound to.
//!
//! `tools/merge-lineage-words.test.mjs` reads the whole file for its vocabulary.

use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::forge::createdbranches::{self, HeadToMerge, Via};
use crate::forge::pr::HeadAt;
use crate::forge::proxy::MergeHeldBy;
use crate::forge::requestvouch::{self, Vouched};

/// How long an ask waits on [`read`], which opens two files of this machine and nothing else: a
/// hook may be waiting on the ask. The watch reads again what came later.
pub const RECORDS_ARE_READ_WITHIN: Duration = Duration::from_millis(500);

/// A chat purlis has no name for: it is not open, and no dispatch names it.
pub(super) const CLOSED: &str = "a chat that has closed";

/// **What purlis says of one held merge**, beside the forge's facts, and as binding on a press.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Recorded {
    /// The rule that held it, as its chat was told. `None` where no rule of the lineage did:
    /// `guards.merge` itself holds it.
    pub reason: Option<MergeHeldBy>,
    /// The chat whose push through its route put the head where it is.
    pub owner: Option<String>,
    /// **The record of what the chats pushed, where it is there and can't be read** (#10664): no
    /// owner is known then, which is not that there is none.
    pub pushes_unread: Option<PathBuf>,
    /// `None` until the record was read, and while a *ready* in it is not judged yet.
    pub vouch: Option<Vouch>,
}

/// **What the chats said of the head**, for this request into its base.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Vouch {
    /// This chat vouched, its vouch counts, and none said not ready.
    Ready(String),
    /// This chat said not ready, whatever another said.
    NotReady(String),
    Nobody,
    /// The record is there and can't be read.
    Unread {
        path: PathBuf,
        /// The first line that can't be, from 1. `None` where the file itself can't.
        line: Option<usize>,
    },
}

/// **Reads what purlis's two records say** of request `number` as the forge gives it (`at`), in
/// the repo's forge at `host`, for the project `project_id` (`None` where its id can't be read).
/// Files alone: no forge, and no record of a dispatch.
///
/// `judged` says what the vouches come to, as a merge of that head would read them. Whether the
/// chat of a *ready* may still vouch is read from the dispatch records, which no hook waits for:
/// `None`, for an ask a hook may be waiting on, leaves a *ready* unsaid, and says all else.
pub fn read(
    config_root: &Path,
    project_id: Option<&str>,
    host: &str,
    number: u64,
    at: &HeadAt,
    judged: Option<&dyn Fn(&HeadToMerge<'_>) -> Vouched>,
) -> Recorded {
    // Nothing is recorded of a head in another repo, and the record may still be unreadable.
    let (repo_id, branch) = at
        .from
        .as_ref()
        .map_or((0, ""), |from| (from.repo_id, from.branch.as_str()));
    let head = HeadToMerge {
        host,
        repo_id,
        branch,
        sha: &at.sha,
        request: Some(number),
        base_ref: Some(&at.base),
    };
    let vouched = match judged {
        Some(judged) => judged(&head),
        None => requestvouch::at_merge(config_root, project_id, &head, &|_| true),
    };
    let vouch = match vouched {
        Vouched::Ready(_) if judged.is_none() => None,
        Vouched::Ready(chat) => Some(Vouch::Ready(chat)),
        Vouched::NotReady(chat) => Some(Vouch::NotReady(chat)),
        // One for another commit, or into another base, is none for this merge.
        Vouched::EarlierHead(_) | Vouched::BaseChanged | Vouched::Nobody => Some(Vouch::Nobody),
        Vouched::Unread(unread) => Some(Vouch::Unread {
            path: unread.path,
            line: unread.line,
        }),
    };
    // A line the person's Allow wrote is no push of the chat's.
    let (owner, pushes_unread) =
        match createdbranches::owner_line_read(config_root, host, repo_id, branch) {
            Ok(owner) => (owner, None),
            Err(_) => (None, Some(createdbranches::file_in(config_root))),
        };
    let owner = owner
        .filter(|owner| {
            Some(owner.project.as_str()) == project_id
                && owner.via == Some(Via::Route)
                && owner.tip.eq_ignore_ascii_case(&at.sha)
        })
        .map(|owner| owner.chat);
    Recorded {
        reason: None,
        owner,
        pushes_unread,
        vouch,
    }
}

/// `read`'s answer, waited for at most `within`. One that comes later is dropped, never waited
/// for: the ask is raised without it.
pub fn in_time(
    read: impl FnOnce() -> Recorded + Send + 'static,
    within: Duration,
) -> Option<Recorded> {
    let (tell, heard) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("merge-hold".to_owned())
        .spawn(move || {
            let _ = tell.send(read());
        })
        .inspect_err(|why| tracing::warn!("purlis: a merge ask's records were not read: {why}"))
        .ok()?;
    heard.recv_timeout(within).ok()
}

impl super::Waits {
    /// **The rule that held it, as the person's row says it first** (#10656), each chat by what
    /// the person calls it. A head none above its chat can vouch for is said in words of its own
    /// (#10661): what its chat was told is of what the chat can do next.
    pub fn reason(&self) -> Option<String> {
        Some(match self.recorded.reason.as_ref()? {
            MergeHeldBy::NoneAbove { .. } => format!(
                "No chat above {} can vouch for it, so the merge is yours to press.",
                self.recorded
                    .owner
                    .as_deref()
                    .map_or_else(|| "this chat".to_owned(), |id| self.named(id))
            ),
            why => why.said(),
        })
    }
}

impl Recorded {
    /// The lasting ids of the chats it names.
    pub fn chats(&self) -> impl Iterator<Item = &str> {
        let vouching = match &self.vouch {
            Some(Vouch::Ready(chat) | Vouch::NotReady(chat)) => Some(chat),
            Some(Vouch::Nobody | Vouch::Unread { .. }) | None => None,
        };
        self.owner.iter().chain(vouching).map(String::as_str)
    }

    /// `newer`, with what it does not say as `self` says it: a try again by another way names no
    /// reason, and a record read too late, or a *ready* not judged yet, is no news.
    pub(super) fn kept(&self, mut newer: Recorded) -> Recorded {
        newer.reason = newer.reason.or_else(|| self.reason.clone());
        if newer.vouch.is_none() {
            newer.vouch.clone_from(&self.vouch);
            if newer.pushes_unread.is_none() {
                newer.pushes_unread.clone_from(&self.pushes_unread);
            }
            newer.owner = newer.owner.or_else(|| self.owner.clone());
        }
        newer
    }

    /// **Why the person must be asked again where purlis now says `newer`**, in one line, or
    /// `None` where whoever said yes to `self` would say yes to it.
    pub(super) fn asks_again(&self, newer: &Recorded) -> Option<String> {
        let said = match (&self.vouch, &newer.vouch) {
            (was, now) if was == now => None,
            (_, Some(Vouch::NotReady(_))) => Some("a chat said not ready"),
            (_, Some(Vouch::Unread { .. })) => Some("purlis can't read the vouches any more"),
            (Some(Vouch::Ready(_)), Some(Vouch::Nobody)) => {
                Some("the vouch for it no longer counts")
            }
            _ => None,
        };
        said.or_else(|| {
            (self.owner.is_some() && self.owner != newer.owner)
                .then_some("purlis's record of who pushed the head changed")
        })
        .or_else(|| (self.reason != newer.reason).then_some("the reason it is held changed"))
        .map(str::to_owned)
    }
}
