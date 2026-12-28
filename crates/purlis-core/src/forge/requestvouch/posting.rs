// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Posting a vouch's comment** (#10648), once the vouch is recorded: a new comment each time,
//! never an edit, and no id of it is kept. The chat waits on it, so it has a limit in all
//! ([`COMMENT_WITHIN`]) whatever the forge does.

use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use crate::forge::proxy::{AllowedRepo, ChatId, CredentialRequest};
use crate::forge::runobjects::{LOOKUP_TIMEOUT, NodeRepos, request_for};
use crate::forge::{Failure, ForgeError};

/// How long posting one comment may take, every try and the waits between them together.
pub const COMMENT_WITHIN: Duration = LOOKUP_TIMEOUT;

/// The most times one comment is sent.
const TRIES: usize = 1;

/// The wait before it is sent again.
const PAUSE: Duration = Duration::from_millis(500);

/// Why a comment is not known to be on its request, in the forge's or the transport's words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotPosted {
    /// The forge said no, or nothing was sent: it is not there.
    Failed(String),
    /// It was sent and no answer said what became of it, so it may be there.
    Unanswered(String),
}

/// **Posts `body` on request `number` of `repo`**, as run `chat`, through the lookup that read the
/// request's head, and answers within `within`.
///
/// It is sent again only where it was never sent, or where the forge failed on its own side. A
/// send with no answer is not repeated, since the comment may be there.
pub fn posted(
    lookup: &Arc<dyn NodeRepos>,
    chat: &ChatId,
    repo: &AllowedRepo,
    number: u64,
    body: &str,
    within: Duration,
) -> Result<(), NotPosted> {
    let by = Instant::now() + within;
    let (lookup, request, body) = (lookup.clone(), request_for(chat, repo), body.to_owned());
    let (done, heard) = mpsc::channel();
    // On a thread of its own: a transport's own limit is longer than this one.
    std::thread::Builder::new()
        .name("vouch-comment".to_owned())
        .spawn(move || {
            // Nobody hears it where the time ran out first.
            let _ = done.send(sent(lookup.as_ref(), &request, number, &body, by));
        })
        .map_err(|why| NotPosted::Failed(why.to_string()))?;
    heard
        .recv_timeout(within.saturating_mul(200))
        .unwrap_or_else(|_| Err(NotPosted::Unanswered(format!("no answer in {within:?}"))))
}

fn sent(
    lookup: &dyn NodeRepos,
    request: &CredentialRequest,
    number: u64,
    body: &str,
    by: Instant,
) -> Result<(), NotPosted> {
    let mut tries = 1;
    loop {
        let Err(why) = lookup.comment(request, number, body) else {
            return Ok(());
        };
        let unsent = !why.may_have_acted() && *why.failure() == Failure::Transport;
        let failed_there = failed_on_its_side(&why);
        if (unsent || failed_there) && tries < TRIES && Instant::now() + PAUSE < by {
            tries += 1;
            std::thread::sleep(PAUSE);
            continue;
        }
        let said = why.said().to_owned();
        return Err(if why.may_have_acted() && !failed_there {
            NotPosted::Unanswered(said)
        } else {
            NotPosted::Failed(said)
        });
    }
}

/// Whether the forge answered that it failed on its own side (a 5xx, or a 408). A spent budget is
/// not one: asking again at once spends more of it.
fn failed_on_its_side(why: &ForgeError) -> bool {
    why.passing()
        && !matches!(
            why.failure(),
            Failure::Transport | Failure::RateLimited { .. }
        )
}

#[cfg(test)]
mod tests;
