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

use crate::forge::createdbranches::{self, Via};
use crate::forge::pr::HeadAt;
use crate::forge::requestvouch::{self, Verdict};

/// How long an ask waits on [`read`], which opens two files of this machine and nothing else: a
/// hook may be waiting on the ask. The watch reads again what came later.
pub const RECORDS_ARE_READ_WITHIN: Duration = Duration::from_millis(500);

/// A chat purlis has no name for: it is not open, and no dispatch names it.
pub(super) const CLOSED: &str = "a chat that has closed";

/// **What purlis says of one held merge**, beside the forge's facts, and as binding on a press.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Recorded {
    /// The rule that held it, in the sentence its chat was told. `None` where no rule of the
    /// lineage did: `guards.merge` itself holds it.
    pub reason: Option<String>,
    /// The chat whose push through its route put the head where it is.
    pub owner: Option<String>,
    /// `None` until the record was read.
    pub vouch: Option<Vouch>,
}

/// **What the chats said of the head**, for this request into its base.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Vouch {
    /// This chat vouched, and none said not ready.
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
/// Whether a vouching chat still counts is not asked here.
pub fn read(
    config_root: &Path,
    project_id: Option<&str>,
    host: &str,
    number: u64,
    at: &HeadAt,
) -> Recorded {
    if number > 0 {
        return Recorded::default();
    }
    // Nothing is recorded of a head in another repo, and the record may still be unreadable.
    let (repo_id, branch) = at
        .from
        .as_ref()
        .map_or((0, ""), |from| (from.repo_id, from.branch.as_str()));
    let project = project_id.unwrap_or_default();
    let vouch = match requestvouch::vouched(config_root, project, host, repo_id, branch, &at.sha) {
        Err(unread) => Vouch::Unread {
            path: unread.path,
            line: unread.line,
        },
        Ok(vouches) => {
            let by = |verdict| {
                vouches
                    .iter()
                    .find(|one| {
                        one.verdict == verdict && one.request == number && one.base_ref == at.base
                    })
                    .map(|one| one.chat.clone())
            };
            by(Verdict::NotReady)
                .map(Vouch::NotReady)
                .or_else(|| by(Verdict::Ready).map(Vouch::Ready))
                .unwrap_or(Vouch::Nobody)
        }
    };
    // A line the person's Allow wrote is no push of the chat's.
    let owner = createdbranches::owner_line(config_root, host, repo_id, branch)
        .filter(|owner| {
            Some(owner.project.as_str()) == project_id
                && owner.via == Some(Via::Route)
                && owner.tip.eq_ignore_ascii_case(&at.sha)
        })
        .map(|owner| owner.chat);
    Recorded {
        reason: None,
        owner,
        vouch: Some(vouch),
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
    /// reason, and a record read too late is no news.
    pub(super) fn kept(&self, mut newer: Recorded) -> Recorded {
        newer.reason = newer.reason.or_else(|| self.reason.clone());
        if newer.vouch.is_none() {
            newer.vouch.clone_from(&self.vouch);
            newer.owner.clone_from(&self.owner);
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
            (Some(Vouch::Ready(_)), Some(Vouch::Nobody)) => Some("the vouch for it was withdrawn"),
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
