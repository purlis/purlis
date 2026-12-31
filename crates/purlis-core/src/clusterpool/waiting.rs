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

/// The most characters of the cluster's or kubectl's words a refusal repeats.
const MOST_REPEATED: usize = 400;

/// The most characters of the operator's own refusal it repeats: room for every label and
/// annotation that names (#11092, `operator/src/vouch.rs`, `labelled_as_ours`).
const MOST_REFUSAL: usize = 1500;

/// How long a claim is waited on, and how often it is read.
pub(super) struct Waits {
    /// What the pool waits, not counting the time its runner waits for a node or its image.
    patience: Duration,
    /// The most a wait takes, that time counted.
    most: Duration,
    refused_for: Duration,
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
    /// Anything else counts against the pool's wait: starting, nothing said yet, or held up for a
    /// reason someone may still put right (over its quota, its pool gone, a policy not in force).
    Counted,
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
    // How long it has stood refused, between reads that said so with none failed in between, and
    // whether the last read said so.
    let mut refused: Option<Duration> = None;
    let mut refused_last = false;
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
                if kubectl.never_reads_claim(&claimed.namespace, &claimed.name, &why) {
                    return Err(why);
                }
                let why = why.to_string();
                let why = crate::shown::one_line(why.trim_end_matches('.'), MOST_REPEATED);
                (None, Some(why))
            }
        };
        let now = Instant::now();
        let since_read = now.duration_since(read);
        read = now;
        if standing != Some(Standing::OnItsWay) {
            counted += since_read;
        }
        // A read that failed says nothing of a refusal: it ends none, and its time isn't one's.
        match standing {
            Some(Standing::Refused) => {
                let stood = refused.unwrap_or_default();
                refused = Some(if refused_last {
                    stood + since_read
                } else {
                    stood
                });
            }
            Some(_) => refused = None,
            None => {}
        }
        refused_last = standing == Some(Standing::Refused);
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
        if standing == Some(Standing::Refused)
            && refused.is_some_and(|stood| stood >= waits.refused_for)
        {
            return Err(Refused::Other(ended(format!(
                "the cluster can't give this machine the runner of claim {}/{}",
                claimed.namespace, claimed.name
            ))));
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
    match no_key_of(held) {
        Some((_, true)) => return Standing::Refused,
        // Its `Ready` is what it said before, so it is on no way now.
        Some((_, false)) => return Standing::Counted,
        None => {}
    }
    match condition_of(held, "Ready") {
        Some(("False", "Scheduling", _)) => Standing::OnItsWay,
        // An image that can't be pulled is on no way: no wait mends it.
        Some(("False", "Pulling", message)) if !message.contains(NOT_PULLED) => Standing::OnItsWay,
        // Never acted on, as the operator says: only another claim is.
        Some(("False", "MadeBeforePolicy", _)) => Standing::Refused,
        _ => Standing::Counted,
    }
}

/// What the operator says where it could not apply what a claim asks for. It tries that again
/// every few seconds, so it is no refusal of the runner.
const NOT_APPLIED: &str = "what its claim asks for could not be applied";

/// Why the operator vouches for no key of the Claim `held`'s runner now, in its words, and
/// whether that is a refusal of the runner (`operator/src/vouch.rs`, `NOT_VOUCHED`) or something it
/// tries again (`NOT_APPLIED`, which an operator from before that reason gives as a refusal).
fn no_key_of(held: &serde_json::Value) -> Option<(&str, bool)> {
    match condition_of(held, "KeyPublished") {
        Some(("False", "NotVouched", message)) => Some((message, !message.contains(NOT_APPLIED))),
        Some(("False", "NotApplied", message)) => Some((message, false)),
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
    let said: Vec<String> = no_key_of(held)
        .map(|(why, _)| (why.to_owned(), MOST_REFUSAL))
        .into_iter()
        .chain(ready.map(|ready| (ready, MOST_REPEATED)))
        .map(|(said, most)| crate::shown::one_line(said.trim_end_matches('.'), most))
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
