// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Answers kept for a day, through a close of the app** (#9765; ADR 0135 §4 and §6, as #9775
//! ruled): an answer that lets nothing run (a Deny) or a reply, made with or without a link, is
//! kept until its outcome comes, for up to 24 hours by the phone's clock, and sent again under its
//! id on each link. An Allow is never kept: it waits five minutes in memory and goes
//! (`client::DROPPED_AFTER`).
//!
//! - **What is kept is written by Swift**, in the Keychain item of the pairing's key set, so it
//!   outlives the app and goes with the pairing: removing the pairing on the phone deletes the key
//!   set and this with it, and a computer that says it no longer knows this phone empties it.
//! - **An answer names its ask and the digest it was shown with** (ADR 0135 §5), and the home
//!   lands it only on that ask as it was shown. The home keeps each id's outcome for seven days,
//!   so an answer sent again, or restored from before the app closed, applies once.
//! - **What it came to is kept for a day too**, so the page can say it after the app is opened
//!   again: *answered elsewhere*, *changed*, *gone* or *too old*.

use purlis_client_protocol::{Act, Acted, Doing};
use serde::{Deserialize, Serialize};

/// How long an answer is kept for its outcome, and its outcome for the page, by the phone's
/// clock: ADR 0135 §6's day.
pub(crate) const KEPT_FOR_SECS: u64 = 24 * 60 * 60;

/// The most answers kept at once. A phone cannot answer more asks than its computer shows it, so
/// this is only a bound on what is written.
pub(crate) const MOST_KEPT: usize = 64;

/// **Whether an action is kept for the day**, where `allows` says whether an answer's choice lets
/// the call run: an answer that does not, and a reply.
pub(crate) fn kept_for_the_day(doing: &Doing, allows: bool) -> bool {
    match doing {
        Doing::Answer { .. } => !allows,
        Doing::Reply { .. } => true,
        _ => false,
    }
}

/// The project and ask an answer or a reply names.
pub(crate) fn answers(doing: &Doing) -> Option<(&str, &str)> {
    match doing {
        Doing::Answer { project, ask, .. } | Doing::Reply { project, ask, .. } => {
            Some((project, ask))
        }
        _ => None,
    }
}

/// What the page names a kept answer by: the words of the choice, and the ask's, on one line
/// each.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Named {
    pub label: String,
    pub says: String,
}

impl Named {
    /// What an action that is never kept is named by: nothing.
    pub(crate) fn none() -> Self {
        Self {
            label: String::new(),
            says: String::new(),
        }
    }
}

/// **One answer kept**, as it is written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Kept {
    pub act: Act,
    /// When it was made, by the phone's clock, in seconds since 1970.
    pub made_at: u64,
    pub label: String,
    pub says: String,
    /// What it came to, once the home said or the day passed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acted: Option<Acted>,
    /// When that was, by the phone's clock.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settled_at: Option<u64>,
}

/// **What is written for one home**: its id, so what is kept never goes to another.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Written {
    pub home: String,
    pub answers: Vec<Kept>,
}

impl Kept {
    /// Whether it may be taken back in for the home `home`, as the phone `device`: an answer that
    /// lets nothing run, or a reply, of this phone. An answer with a signature allows something,
    /// and is never kept.
    pub(crate) fn may_come_back(&self, device: Option<&str>) -> bool {
        let unsigned_or_a_reply = match &self.act.doing {
            Doing::Answer { .. } => self.act.signature.is_none(),
            Doing::Reply { .. } => self.act.signature.is_some(),
            _ => false,
        };
        unsigned_or_a_reply && device == Some(self.act.device.as_str())
    }
}

/// **A kept answer as the page reads it**: never its signature.
#[derive(Debug, Serialize)]
pub(crate) struct ShownAnswer<'a> {
    pub action: &'a str,
    pub project: &'a str,
    pub chat: u32,
    pub ask: &'a str,
    pub digest: &'a str,
    pub label: &'a str,
    pub says: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub acted: Option<&'a Acted>,
}

impl<'a> ShownAnswer<'a> {
    pub(crate) fn of(
        act: &'a Act,
        label: &'a str,
        says: &'a str,
        acted: Option<&'a Acted>,
    ) -> Option<Self> {
        let (project, chat, ask, digest) = match &act.doing {
            Doing::Answer {
                project,
                chat,
                ask,
                digest,
                ..
            }
            | Doing::Reply {
                project,
                chat,
                ask,
                digest,
                ..
            } => (project, *chat, ask, digest),
            _ => return None,
        };
        Some(Self {
            action: &act.action,
            project,
            chat,
            ask,
            digest,
            label,
            says,
            acted,
        })
    }
}
