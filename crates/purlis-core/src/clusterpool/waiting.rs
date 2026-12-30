// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The wait for a claimed runner to be vouched for** (ADR 0078 as amended 2026-12-30). Time a
//! runner waits for a node or for its image isn't counted, and a read that fails is asked again.
//!
//! What a Claim says of itself is not signed: it only lengthens or shortens the wait. The signed
//! statement is what vouches ([`super::checked`]).

use super::{Claimed, Kubectl, NOT_PULLED, PoolPin, Refused, Vouched, statement_of};
use std::time::{Duration, Instant};

/// The most one read of the claim takes, so a kubectl that never answers is asked again.
const READ_WITHIN: Duration = Duration::from_secs(30);

/// The most characters of the cluster's or kubectl's words a refusal repeats.
const MOST_REPEATED: usize = 400;

/// How long a claim is waited on, and how often it is read.
pub(super) struct Waits {
    /// What the pool waits, not counting the time its runner waits for a node or its image.
    patience: Duration,
    /// The most a wait takes, that time counted.
    most: Duration,
    every: Duration,
}

impl Waits {
    /// The pool's own `patience`, and the most its limit can be, reading `every` so often.
    pub(super) fn given(patience: Duration, every: Duration) -> Waits {
        let limit = crate::poollimits::LimitId::VouchWait.limit();
        let most = limit.unit.as_time(limit.most).unwrap_or(patience);
        Waits {
            patience,
            most: most.max(patience),
            every,
        }
    }
}

/// The statement on `claimed`, once the operator has written one, waited for as `waits` says.
pub(super) fn vouched_within(
    kubectl: &Kubectl,
    pin: &PoolPin,
    claimed: &Claimed,
    waits: &Waits,
) -> Result<Vouched, Refused> {
    let within = kubectl
        .within
        .map_or(READ_WITHIN, |within| within.min(READ_WITHIN));
    let kubectl = kubectl.clone().within(within);
    let start = Instant::now();
    let mut read = start;
    // The time that counts against the pool's own wait.
    let mut counted = Duration::ZERO;
    // What the claim last said.
    let mut said = None;
    loop {
        // Whether the runner is on its way, or why the claim couldn't be read.
        let (on_its_way, unread) = match kubectl.claim_json(&claimed.namespace, &claimed.name) {
            Ok(Some(held)) => {
                if let Some(signed) = statement_of(&held) {
                    return super::checked(pin, claimed, &signed);
                }
                said = said_of(&held);
                (on_its_way(&held), None)
            }
            Ok(None) => {
                return Err(Refused::Other(format!(
                    "the claim {}/{} was deleted before the cluster operator vouched for its \
                     runner",
                    claimed.namespace, claimed.name
                )));
            }
            Err(why) => {
                let why = why.to_string();
                let why = crate::shown::one_line(why.trim_end_matches('.'), MOST_REPEATED);
                (false, Some(why))
            }
        };
        let now = Instant::now();
        if !on_its_way {
            counted += now.duration_since(read);
        }
        read = now;
        let whole = now.duration_since(start);
        let ran_out = || {
            let said = said
                .as_ref()
                .map(|said| format!(" The claim says: {said}."))
                .unwrap_or_default();
            let unread = unread
                .as_ref()
                .map(|why| format!(" The last read of the claim failed: {why}."))
                .unwrap_or_default();
            format!(
                "the cluster operator did not vouch for the runner of claim {}/{} within {}, so \
                 purlis deleted the claim.{said}{unread}",
                claimed.namespace,
                claimed.name,
                time_said(whole)
            )
        };
        if !on_its_way && counted >= waits.patience {
            return Err(Refused::WaitRanOut(ran_out()));
        }
        // No longer wait can be set, so none is offered.
        if whole >= waits.most {
            return Err(Refused::Other(ran_out()));
        }
        std::thread::sleep(waits.every);
    }
}

/// Whether the Claim `held` says its runner waits for a node, or for its image, which is not
/// failing to come: no wait mends one that can't be pulled.
fn on_its_way(held: &serde_json::Value) -> bool {
    match condition_of(held, "Ready") {
        Some(("False", "Scheduling", _)) => true,
        Some(("False", "Pulling", message)) => !message.contains(NOT_PULLED),
        _ => false,
    }
}

/// What the Claim `held`'s `Ready` says. Only shown.
fn said_of(held: &serde_json::Value) -> Option<String> {
    let (_, reason, message) = condition_of(held, "Ready")?;
    let said: Vec<&str> = [reason, message]
        .into_iter()
        .filter(|said| !said.is_empty())
        .collect();
    let said = said.join(": ");
    (!said.is_empty()).then(|| crate::shown::one_line(said.trim_end_matches('.'), MOST_REPEATED))
}

/// The condition `type_` of the Claim `held`: its status, reason and message.
fn condition_of<'a>(
    held: &'a serde_json::Value,
    type_: &str,
) -> Option<(&'a str, &'a str, &'a str)> {
    let found = held
        .pointer("/status/conditions")?
        .as_array()?
        .iter()
        .find(|one| one.get("type").and_then(serde_json::Value::as_str) == Some(type_))?;
    let field = |name: &str| {
        found
            .get(name)
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
    };
    Some((field("status"), field("reason"), field("message")))
}

/// `time` as a person reads it: whole minutes from one minute up, seconds under it.
fn time_said(time: Duration) -> String {
    let secs = time.as_secs();
    if secs < 60 {
        crate::counts::counted(secs, "second", "seconds")
    } else {
        crate::counts::counted(secs / 60, "minute", "minutes")
    }
}

#[cfg(all(test, unix))]
mod tests;
