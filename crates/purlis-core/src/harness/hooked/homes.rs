// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What a window draws of the permission asks its project's home holds** (#10619, ADR 0134): the
//! home raises, holds and answers each, and tells the window of it. [`HomesAsks`] is a view. It has
//! no way to answer an ask or to end one by itself, so the home alone decides, and an ask past its
//! deadline here is still the home's to call timed out.
//!
//! **The window reads the ask itself**, from the payload the home was handed, by the code the home
//! reads it with ([`super::ask_within`]): what it draws is masked by what the window knows, and
//! says nothing the home could have put in it.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use super::super::asks::{AskId, Raised};
use super::lapsed::Lapsed;
use crate::hookwire::permission::PermissionAsked;

/// **One ask the home holds, as it tells a window of it.** Times are said as how long ago, since
/// no two processes share a clock that only goes forward.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AskOfTheHome {
    pub id: AskId,
    /// What the chat's hook asked, as it came.
    pub asked: PermissionAsked,
    /// How long ago it was raised, in milliseconds.
    pub raised_ago_ms: u64,
    /// How long ago it timed out, in milliseconds, where it did and still takes an answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended_ago_ms: Option<u64>,
}

/// The asks a project's home holds, as a window that is its client knows them.
#[derive(Debug, Default)]
pub struct HomesAsks {
    held: Mutex<BTreeMap<AskId, Known>>,
}

#[derive(Debug)]
struct Known {
    raised: Raised,
    at: Instant,
    ended: Option<Instant>,
}

impl HomesAsks {
    /// **The home holds `asks` and no other**: what it says first to a window that comes.
    pub fn are(&self, asks: Vec<AskOfTheHome>, now: Instant) {
        let asks = asks
            .into_iter()
            .map(|ask| (ask.id.clone(), Known::of(ask, now)))
            .collect();
        *self.held() = asks;
    }

    /// The home holds `ask`, new or changed.
    pub fn holds(&self, ask: AskOfTheHome, now: Instant) {
        let (id, known) = (ask.id.clone(), Known::of(ask, now));
        self.held().insert(id, known);
    }

    /// Ask `id` is over in the home. Whether it was drawn here.
    pub fn over(&self, id: &AskId) -> bool {
        self.held().remove(id).is_some()
    }

    /// **The home is not reached**, so nobody could answer what it held: nothing is drawn of it
    /// until it says anew what it holds. Whether something was.
    pub fn are_not_known(&self) -> bool {
        !std::mem::take(&mut *self.held()).is_empty()
    }

    /// Every ask that waits on its hook, the longest waiting first, each with when it was raised.
    pub fn pending_since(&self) -> Vec<(Raised, Instant)> {
        let held = self.held();
        let waiting = held.values().filter(|one| one.ended.is_none());
        let mut waiting: Vec<_> = waiting.map(|one| (one.raised.clone(), one.at)).collect();
        waiting.sort_by_key(|(_, at)| *at);
        waiting
    }

    /// Every ask that timed out and still takes an answer, the longest ago raised first.
    pub fn lapsed(&self) -> Vec<Lapsed> {
        let held = self.held();
        let lapsed = held.values().filter_map(|one| {
            Some(Lapsed {
                raised: one.raised.clone(),
                at: one.at,
                ended: one.ended?,
            })
        });
        let mut lapsed: Vec<_> = lapsed.collect();
        lapsed.sort_by_key(|one| one.at);
        lapsed
    }

    fn held(&self) -> MutexGuard<'_, BTreeMap<AskId, Known>> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Known {
    fn of(ask: AskOfTheHome, now: Instant) -> Self {
        // A clock younger than the ask is one this window started since: as old as it can say.
        let ago = |ms| now.checked_sub(Duration::from_millis(ms)).unwrap_or(now);
        let asked = ask.asked;
        let left = super::HOOK_TIMEOUT.saturating_sub(asked.ran_for());
        Self {
            raised: Raised {
                id: ask.id,
                chat: asked.chat.to_string(),
                ask: super::ask_within(asked.permission_request, &asked.payload, left),
            },
            at: ago(ask.raised_ago_ms),
            ended: ask.ended_ago_ms.map(ago),
        }
    }
}
