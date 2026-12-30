// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The wait for a claimed runner to be vouched for** (ADR 0078 as amended 2026-12-30). Time a
//! runner waits for a node or for its image isn't counted, a read that fails is asked again, and a
//! refusal that stands ends it with its reason.
//!
//! What a Claim says of itself is not signed: it only lengthens or shortens the wait. The signed
//! statement is what vouches ([`super::checked`]).

use super::{Claimed, Kubectl, NOT_PULLED, PoolPin, Refused, Vouched, statement_of};
use std::time::{Duration, Instant};

/// The most one read of the claim takes, so a kubectl that never answers is asked again.
const READ_WITHIN: Duration = Duration::from_secs(30);

/// How long the operator's refusal of a runner stands before it ends the wait: past the minute
/// after which it looks at a claim it refused again (`operator/src/vouch.rs`, `RECHECK`), so one
/// it takes back at that look ends nothing.
const REFUSED_FOR: Duration = Duration::from_secs(75);

/// How long a claim is held up for a reason that is no stage of a start (over its quota, its pool
/// gone, an error upstream) before that ends the wait: someone may still put it right.
const HELD_UP_FOR: Duration = Duration::from_secs(300);

/// The most characters of the cluster's or kubectl's words a refusal repeats.
const MOST_REPEATED: usize = 400;

/// How long a claim is waited on, and how often it is read.
pub(super) struct Waits {
    /// What the pool waits, not counting the time its runner waits for a node or its image.
    patience: Duration,
    /// The most a wait takes, that time counted.
    most: Duration,
    refused_for: Duration,
    held_up_for: Duration,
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
            refused_for: REFUSED_FOR,
            held_up_for: HELD_UP_FOR,
            every,
        }
    }
}

/// What one read of the claim says of its runner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Standing {
    /// It waits for a node, or for its image, which is not failing to come.
    OnItsWay,
    /// The operator refuses it.
    Refused,
    /// It is held up for a reason that is no stage of a start.
    HeldUp,
    /// Anything else: starting, or nothing said yet.
    Starting,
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
    // Since when each read has said the same no.
    let mut no: Option<(Standing, Instant)> = None;
    loop {
        // How the runner stands, or why the claim couldn't be read.
        let (standing, unread) = match kubectl.claim_json(&claimed.namespace, &claimed.name) {
            Ok(Some(held)) => {
                if let Some(signed) = statement_of(&held) {
                    return super::checked(pin, claimed, &signed);
                }
                said = said_of(&held);
                (Some(standing_of(&held)), None)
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
                (None, Some(why))
            }
        };
        let now = Instant::now();
        if standing != Some(Standing::OnItsWay) {
            counted += now.duration_since(read);
        }
        read = now;
        // A read that failed says nothing of a no, so it neither starts one nor ends it.
        if let Some(standing) = standing {
            no = match (standing, no) {
                (Standing::Refused | Standing::HeldUp, Some((same, since))) if same == standing => {
                    Some((same, since))
                }
                (Standing::Refused | Standing::HeldUp, _) => Some((standing, now)),
                _ => None,
            };
        }
        let whole = now.duration_since(start);
        let ended = |how: String| {
            let said = said
                .as_ref()
                .map(|said| format!(" The claim says: {said}."))
                .unwrap_or_default();
            let unread = unread
                .as_ref()
                .map(|why| format!(" The last read of the claim failed: {why}."))
                .unwrap_or_default();
            format!("{how}, so purlis deleted the claim.{said}{unread}")
        };
        let ran_out = || {
            ended(format!(
                "the cluster operator did not vouch for the runner of claim {}/{} within {}",
                claimed.namespace,
                claimed.name,
                time_said(whole)
            ))
        };
        // Each is asked only of the last read, so what ended a wait is what it says.
        if let (Some(standing), Some((_, since))) = (standing, no) {
            let stands_for = match standing {
                Standing::Refused => waits.refused_for,
                _ => waits.held_up_for,
            };
            if now.duration_since(since) >= stands_for {
                return Err(Refused::Other(ended(format!(
                    "the cluster can't give this machine the runner of claim {}/{}",
                    claimed.namespace, claimed.name
                ))));
            }
        }
        if standing != Some(Standing::OnItsWay) && counted >= waits.patience {
            return Err(Refused::WaitRanOut(ran_out()));
        }
        // No longer wait can be set, so none is offered.
        if whole >= waits.most {
            return Err(Refused::Other(ran_out()));
        }
        std::thread::sleep(waits.every);
    }
}

/// How the Claim `held` says its runner stands.
fn standing_of(held: &serde_json::Value) -> Standing {
    if refusal_of(held).is_some() {
        return Standing::Refused;
    }
    match condition_of(held, "Ready") {
        Some(("False", "Scheduling", _)) => Standing::OnItsWay,
        // An image that can't be pulled is on no way: no wait mends it.
        Some(("False", "Pulling", message)) if !message.contains(NOT_PULLED) => Standing::OnItsWay,
        // Never acted on, as the operator says: only another claim is.
        Some(("False", "MadeBeforePolicy" | "PolicyNotInForce", _)) => Standing::Refused,
        Some(("False", "Pulling" | "Starting" | "Idle" | "", _)) => Standing::Starting,
        Some(("False", _, _)) => Standing::HeldUp,
        _ => Standing::Starting,
    }
}

/// Why the operator vouches for no key of the Claim `held`'s runner, where it refuses it
/// (`operator/src/vouch.rs`, `NOT_VOUCHED`), in its words.
fn refusal_of(held: &serde_json::Value) -> Option<&str> {
    match condition_of(held, "KeyPublished") {
        Some(("False", "NotVouched", message)) => Some(message),
        _ => None,
    }
}

/// What the Claim `held` says of its runner: why the operator refuses it, where it does, and its
/// `Ready`. Only shown.
pub(super) fn said_of(held: &serde_json::Value) -> Option<String> {
    let ready = condition_of(held, "Ready").map(|(_, reason, message)| {
        [reason, message]
            .into_iter()
            .filter(|said| !said.is_empty())
            .collect::<Vec<_>>()
            .join(": ")
    });
    let said: Vec<String> = refusal_of(held)
        .map(str::to_owned)
        .into_iter()
        .chain(ready)
        .map(|said| crate::shown::one_line(said.trim_end_matches('.'), MOST_REPEATED))
        .filter(|said| !said.is_empty())
        .collect();
    (!said.is_empty()).then(|| said.join(". "))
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
