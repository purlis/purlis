// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What a chat says of a request's head** (#10645, ADR 0128): the `vouch` tool, as the app
//! answers it. A vouch is recorded only for the commit that is the request's head now, read from
//! the forge with the chat's own run's credential, and only for a repo that run's route serves.
//! Who vouches is the chat of the run, never a word of the ask. Whether that chat may is
//! [`super::prod::ConfirmedRecorded`]'s to judge ([`Recorded::vouch`]).
//!
//! Each vouch that stands is then posted as a new comment on its request (#10648), as the same
//! run. The record is what counts: a comment that could not be posted takes nothing back.
//!
//! **Tier** (ADR 0069): nothing is stored here; the record is
//! [`purlis_core::forge::requestvouch`]'s.
//!
//! [`Recorded::vouch`]: super::Recorded::vouch

use std::fmt;

use purlis_core::dispatchrecord::ABOVE_MAX_HOPS;
use purlis_core::forge::createdbranches::{HeadToMerge, PushersUnread};
use purlis_core::forge::proxy::{AllowedRepo, ChatId};
use purlis_core::forge::requestvouch::comment::NotPostable;
use purlis_core::forge::requestvouch::posting::{COMMENT_WITHIN, NotPosted, posted};
use purlis_core::forge::requestvouch::{NotRecorded, Recorded, Verdict};
use purlis_core::hookwire::VouchAsk;
use purlis_core::reopen::{A_CHAT_NOT_NAMED, Chat};

use super::{ChatSession, ForgeRoutes, objects, routes};

/// What a chat says of a head.
#[derive(Debug, Clone, Copy)]
pub struct Said<'a> {
    pub verdict: Verdict,
    pub summary: &'a str,
}

/// A vouch that stands, and the comment to post of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vouched {
    pub recorded: Recorded,
    pub comment: String,
}

/// **Why nothing was recorded.** What the chat is told ends with who can act.
#[derive(Debug)]
pub enum NotVouched {
    /// The chat runs on a runner or a native host.
    Elsewhere,
    NoRoute,
    /// The chat's route serves no such repo.
    NotServed {
        repo: String,
    },
    /// Its route serves the path on more than one forge.
    OnTwoForges {
        repo: String,
    },
    /// The forge did not say where the request stands.
    HeadUnread,
    NotTheHead {
        request: u64,
        repo: String,
        now: String,
        said: String,
    },
    /// The head branch is in another repo than the request.
    FromAFork {
        request: u64,
    },
    /// No request was named.
    NoRequest,
    /// The forge names no branch the request merges into.
    NoBase {
        request: u64,
    },
    ProjectIdUnread,
    PushesUnread(PushersUnread),
    DispatchesUnread,
    ClosedChatsUnread,
    PushedIt {
        branch: String,
        request: u64,
    },
    /// The branch was given to it.
    WasGivenIt {
        branch: String,
        request: u64,
    },
    /// It gave the branch, and the head is none pushed since.
    GaveItAway {
        branch: String,
        request: u64,
    },
    /// No chat's push through the route, nor a give, stands for the head's branch.
    NoHeadOwner {
        request: u64,
    },
    AnotherProjects {
        request: u64,
    },
    BelowTheHeadOwner {
        request: u64,
    },
    SameLineage {
        request: u64,
    },
    /// The chat resumed another, by that chat's lasting id.
    Resumed {
        from: String,
    },
    LineageUnknown {
        request: u64,
    },
    OwnersLineageUnknown {
        request: u64,
    },
    /// It may vouch, and its comment can't be posted.
    NotPostable(NotPostable),
    /// It may vouch, and the record did not take it.
    NotRecorded(NotRecorded),
}

/// Who can vouch where this chat can't.
const WHO_CAN: &str = "A chat above the one that pushed it can, or a chat in another lineage.";

impl fmt::Display for NotVouched {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Elsewhere => f.write_str(
                "This chat runs on a runner or a native host, so it can't vouch. A chat that runs \
                 on the computer purlis's window is on can.",
            ),
            Self::NoRoute => f.write_str(
                "This chat has no forge route, so it can't vouch. A chat whose forge route serves \
                 the repo can.",
            ),
            Self::NotServed { repo } => write!(
                f,
                "This chat's forge route doesn't serve `{repo}`, so it can't vouch there. A chat \
                 whose forge route serves it can."
            ),
            Self::OnTwoForges { repo } => write!(
                f,
                "Nothing was recorded: this chat's forge route serves `{repo}` on more than one \
                 forge. Vouch again with the forge's host in front: `<host>/{repo}`."
            ),
            Self::HeadUnread => f.write_str("Nothing was recorded. Vouch again."),
            Self::NotTheHead {
                request,
                repo,
                now,
                said,
            } => write!(
                f,
                "Nothing was recorded: the head of request {request} of `{repo}` is `{now}` now, \
                 not `{said}`. Look at `{now}`, then vouch again.",
                now = short(now),
                said = short(said)
            ),
            Self::FromAFork { request } => write!(
                f,
                "The head of request {request} is in another repo, where purlis records no push, \
                 so no chat can vouch for it. The person can merge it."
            ),
            Self::NoRequest => f.write_str(
                "Nothing was recorded: no request was named. Vouch again with the request's number.",
            ),
            Self::NoBase { request } => write!(
                f,
                "Nothing was recorded: the forge names no branch request {request} merges into, \
                 so no chat can vouch for it. The person can look at it on the forge."
            ),
            Self::ProjectIdUnread => f.write_str(
                "Nothing was recorded: purlis can't read this project's id. Only the person can \
                 repair it; tell them so.",
            ),
            Self::PushesUnread(PushersUnread { path, line }) => {
                write!(
                    f,
                    "Nothing was recorded: purlis can't read its record of which chat pushed what \
                     (`{}`",
                    path.display()
                )?;
                if let Some(line) = line {
                    write!(f, ", line {line}")?;
                }
                f.write_str("). Only the person can repair it; tell them so.")
            }
            Self::DispatchesUnread => f.write_str(
                "Nothing was recorded: purlis can't read every record of which chat started \
                 which. Only the person can repair them; tell them so.",
            ),
            Self::ClosedChatsUnread => f.write_str(
                "Nothing was recorded: purlis can't read its record of closed chats, so it can't \
                 tell which lineage a chat is in. Only the person can repair it; tell them so.",
            ),
            Self::PushedIt { branch, request } => write!(
                f,
                "This chat pushed to `{branch}`, so it can't vouch for request {request}. {WHO_CAN}"
            ),
            Self::WasGivenIt { branch, request } => write!(
                f,
                "This chat was given `{branch}`, so it can't vouch for request {request}. {WHO_CAN}"
            ),
            Self::GaveItAway { branch, request } => write!(
                f,
                "This chat gave `{branch}` to another chat, so it can't vouch for request \
                 {request} until a new head is pushed. {WHO_CAN}"
            ),
            Self::NoHeadOwner { request } => write!(
                f,
                "purlis has no record of a chat that pushed the head of request {request}, so no \
                 chat can vouch for it. The person can merge it."
            ),
            Self::AnotherProjects { request } => write!(
                f,
                "A chat of another project pushed the head of request {request}, so this chat \
                 can't vouch for it. A chat of that project can."
            ),
            Self::BelowTheHeadOwner { request } => write!(
                f,
                "This chat is below the one that pushed the head of request {request}, so it \
                 can't vouch for it. {WHO_CAN}"
            ),
            Self::SameLineage { request } => write!(
                f,
                "This chat is in the same lineage as the one that pushed the head of request \
                 {request} and isn't above it by {ABOVE_MAX_HOPS} steps or fewer, so it can't \
                 vouch for it. {WHO_CAN}"
            ),
            Self::Resumed { from } if from == A_CHAT_NOT_NAMED => write!(
                f,
                "This chat was resumed from one purlis can't name, so it can't vouch for that \
                 lineage. {WHO_CAN}"
            ),
            Self::Resumed { from } => write!(
                f,
                "This chat was resumed from `{from}`, so it can't vouch for that lineage. {WHO_CAN}"
            ),
            Self::LineageUnknown { request } => write!(
                f,
                "purlis can't tell which lineage this chat is in, so it can't vouch for request \
                 {request}. {WHO_CAN}"
            ),
            Self::OwnersLineageUnknown { request } => write!(
                f,
                "purlis can't tell which lineage the chat that pushed the head of request \
                 {request} is in, so this chat can't vouch for it. A chat above that one can."
            ),
            Self::NotPostable(why) => why.fmt(f),
            Self::NotRecorded(why) => why.fmt(f),
        }
    }
}

/// The first 12 characters of `sha`, as every sentence shows one.
fn short(sha: &str) -> &str {
    sha.get(..12).unwrap_or(sha)
}

impl ForgeRoutes {
    /// **Records what chat `session` says of a request's head**, and answers the sentence it is
    /// told, either way. `open` is its project's open chats.
    pub fn vouch(
        &self,
        session: &ChatSession,
        open: &[Chat],
        asked: &VouchAsk,
    ) -> Result<String, String> {
        self.vouched(session, open, asked)
            .map_err(|why| why.to_string())
    }

    fn vouched(
        &self,
        session: &ChatSession,
        open: &[Chat],
        asked: &VouchAsk,
    ) -> Result<String, NotVouched> {
        let run = self
            .sessions()
            .of_run
            .get(session)
            .cloned()
            .ok_or(NotVouched::NoRoute)?;
        // One look at the run: the forge is asked with no lock held.
        let (chat, project, repo, lookup) = {
            let live = self.live();
            let live = live.get(&run).ok_or(NotVouched::NoRoute)?;
            if live.peer.is_some() {
                return Err(NotVouched::Elsewhere);
            }
            (
                live.chat.clone(),
                live.project.clone(),
                served(&live.allowed, &asked.repo)?.clone(),
                live.lookup.clone(),
            )
        };
        let request = asked.request;
        let now = objects::request_now(lookup.as_ref(), &ChatId::new(&run), &repo, request)
            .map_err(|why| {
                tracing::warn!("purlis: a vouch was not recorded: no head was read ({why})");
                NotVouched::HeadUnread
            })?;
        if !now.head_repo.eq_ignore_ascii_case(repo.path()) {
            return Err(NotVouched::FromAFork { request });
        }
        if !now.sha.eq_ignore_ascii_case(&asked.sha) {
            return Err(NotVouched::NotTheHead {
                request,
                repo: repo.path().to_owned(),
                now: now.sha,
                said: asked.sha.clone(),
            });
        }
        let head = HeadToMerge {
            host: repo.host(),
            repo_id: repo
                .forge_id()
                .ok_or(NotVouched::NotRecorded(NotRecorded::Incomplete("repo")))?,
            branch: &now.branch,
            sha: &now.sha,
            request: Some(request),
            base_ref: Some(&now.base),
        };
        let said = Said {
            verdict: asked.verdict,
            summary: &asked.summary,
        };
        let vouched = self
            .seams
            .recorded
            .vouch(&project, open, &chat, &head, &said)?;
        // Before the comment, which the forge may take its time over.
        if (vouched.recorded, asked.verdict) == (Recorded::Written, Verdict::NotReady) {
            let held = &self.seams.held;
            held.said_not_ready(&project, repo.host(), repo.path(), request, &now.sha);
        }
        // With no lock held: the forge is asked again.
        let on_it = posted(
            &lookup,
            &ChatId::new(&run),
            &repo,
            request,
            &vouched.comment,
            COMMENT_WITHIN,
        );
        if let Err(NotPosted::Failed(why) | NotPosted::Unanswered(why)) = &on_it {
            tracing::warn!(
                "purlis: a vouch stands, and its comment on request {request} of {} was not \
                 posted: {why}",
                repo.path()
            );
        }
        let what = format!(
            "request {request} of `{}` is {} at `{}`",
            repo.path(),
            match asked.verdict {
                Verdict::Ready => "ready",
                Verdict::NotReady => "not ready",
            },
            short(&now.sha)
        );
        Ok(told(vouched.recorded, &what, request, &on_it))
    }
}

/// What the chat is told of a vouch that stands. One whose comment may be there though no answer
/// said so is not told to vouch again, which would post it twice.
fn told(recorded: Recorded, what: &str, request: u64, on_it: &Result<(), NotPosted>) -> String {
    let stands = format!("It stands, and nothing was written: this chat already said {what}.");
    let first = match (recorded, on_it) {
        (Recorded::Written, Ok(())) => return format!("Recorded: this chat said {what}."),
        (Recorded::Stood, Ok(())) => {
            return format!("{stands} The comment on request {request} was posted again.");
        }
        (Recorded::Written, Err(_)) => "Recorded.",
        (Recorded::Stood, Err(_)) => &stands,
    };
    let after = match on_it {
        Err(NotPosted::Unanswered(_)) => "",
        _ => "; vouch again at the same head to post it",
    };
    format!("{first} The comment on request {request} could not be posted{after}.")
}

/// The one repo of `allowed` that `named` names, `owner/name` or `host/owner/name`.
fn served<'a>(allowed: &'a [AllowedRepo], named: &str) -> Result<&'a AllowedRepo, NotVouched> {
    let mut found = allowed.iter().filter(|repo| {
        repo.path().eq_ignore_ascii_case(named)
            || format!("{}/{}", repo.host(), repo.path()).eq_ignore_ascii_case(named)
    });
    let repo = || named.to_owned();
    match (found.next(), found.next()) {
        (Some(one), None) => Ok(one),
        (None, _) => Err(NotVouched::NotServed { repo: repo() }),
        (Some(_), Some(_)) => Err(NotVouched::OnTwoForges { repo: repo() }),
    }
}

/// A chat's vouch, on the app's routes ([`ForgeRoutes::vouch`]).
pub fn vouch(session: &ChatSession, open: &[Chat], asked: &VouchAsk) -> Result<String, String> {
    routes()
        .ok_or_else(|| NotVouched::NoRoute.to_string())?
        .vouch(session, open, asked)
}

#[cfg(test)]
mod tests;
