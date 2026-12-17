// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **How many connections that have proved no key the route holds at once** (#9759, ADR 0136 §5):
//! a few in all, fewer from one address, and none for a while from one whose handshakes keep
//! failing. Past a limit a connection is closed unread.
//!
//! **No few addresses keep the others out.** Once half the places are taken, an address has one
//! at a time, and the last few places are for the addresses a paired phone linked from, so it
//! comes back however many others ask.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio::time::Instant;

/// The most at once, from every address together.
pub(super) const MOST: usize = 16;

/// The most at once from one address.
pub(super) const MOST_FROM_ONE: usize = 4;

/// How many of them are for the addresses a paired phone linked from lately.
pub(super) const FOR_PHONES: usize = 4;

/// How many are taken, of those any address may have, when each address has one at a time.
const CROWDED_AT: usize = (MOST - FOR_PHONES) / 2;

/// How long an address is a phone's after its last link.
const A_PHONES_FOR: Duration = Duration::from_secs(24 * 60 * 60);

/// How many handshakes in a row may fail from one address before it waits.
pub(super) const MOST_FAILED: u32 = 8;

/// How long such an address waits after its last failure.
pub(super) const WAITS: Duration = Duration::from_secs(60);

/// The most addresses kept in mind at once.
const MOST_ADDRESSES: usize = 256;

struct From {
    at_once: Arc<Semaphore>,
    failed: u32,
    last: Instant,
    /// When a paired phone last linked from it.
    phone: Option<Instant>,
}

impl From {
    fn is_a_phones(&self, now: Instant) -> bool {
        self.phone
            .is_some_and(|linked| now.duration_since(linked) < A_PHONES_FOR)
    }
}

pub(super) struct Throttle {
    /// The places any address may have.
    all: Arc<Semaphore>,
    /// Those kept for a phone's.
    phones: Arc<Semaphore>,
    from: Mutex<HashMap<IpAddr, From>>,
}

impl Default for Throttle {
    fn default() -> Self {
        Self {
            all: Arc::new(Semaphore::new(MOST - FOR_PHONES)),
            phones: Arc::new(Semaphore::new(FOR_PHONES)),
            from: Mutex::default(),
        }
    }
}

/// What one connection holds until it has proved a key.
pub(super) struct Permit {
    _all: OwnedSemaphorePermit,
    _one: OwnedSemaphorePermit,
}

impl Throttle {
    /// Whether a connection from `peer` may be read, and what it holds while it proves its key.
    pub(super) fn begins(&self, peer: IpAddr) -> Option<Permit> {
        let mut from = self.from.lock().unwrap_or_else(PoisonError::into_inner);
        let now = Instant::now();
        if !from.contains_key(&peer) && from.len() >= MOST_ADDRESSES {
            from.retain(|_, one| {
                one.at_once.available_permits() < MOST_FROM_ONE
                    || (one.failed > 0 && now.duration_since(one.last) < WAITS)
                    || one.is_a_phones(now)
            });
            if from.len() >= MOST_ADDRESSES {
                return None;
            }
        }
        let one = from.entry(peer).or_insert_with(|| From {
            at_once: Arc::new(Semaphore::new(MOST_FROM_ONE)),
            failed: 0,
            last: now,
            phone: None,
        });
        if now.duration_since(one.last) >= WAITS {
            one.failed = 0;
        }
        if one.failed >= MOST_FAILED {
            return None;
        }
        let a_phones = one.is_a_phones(now);
        let held = MOST_FROM_ONE - one.at_once.available_permits();
        let crowded = self.all.available_permits() <= MOST - FOR_PHONES - CROWDED_AT;
        let place = |of: &Arc<Semaphore>| Arc::clone(of).try_acquire_owned().ok();
        let shared = (!crowded || held == 0).then(|| place(&self.all)).flatten();
        let all = shared.or_else(|| a_phones.then(|| place(&self.phones)).flatten())?;
        Some(Permit {
            _one: place(&one.at_once)?,
            _all: all,
        })
    }

    /// A handshake from `peer` failed.
    pub(super) fn failed(&self, peer: IpAddr) {
        self.of(peer, |one| {
            one.failed = one.failed.saturating_add(1);
            one.last = Instant::now();
        });
    }

    /// One from `peer` proved a key.
    pub(super) fn proved(&self, peer: IpAddr) {
        self.of(peer, |one| one.failed = 0);
    }

    /// A paired phone linked from `peer`.
    pub(super) fn linked(&self, peer: IpAddr) {
        self.of(peer, |one| {
            one.failed = 0;
            one.phone = Some(Instant::now());
        });
    }

    fn of(&self, peer: IpAddr, then: impl FnOnce(&mut From)) {
        let mut from = self.from.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(one) = from.get_mut(&peer) {
            then(one);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ONE: IpAddr = IpAddr::V4(std::net::Ipv4Addr::new(192, 0, 2, 1));

    fn another(last: u8) -> IpAddr {
        IpAddr::V4(std::net::Ipv4Addr::new(192, 0, 2, last))
    }

    #[tokio::test(start_paused = true)]
    async fn handshakes_over_the_limit_are_refused() {
        let throttle = Throttle::default();
        let held: Vec<_> = (0..MOST_FROM_ONE).map(|_| throttle.begins(ONE)).collect();
        assert!(held.iter().all(Option::is_some));
        assert!(throttle.begins(ONE).is_none());
        // Others have theirs, one each once half the places are taken, until every one is.
        let others: Vec<_> = (2..)
            .map_while(|last| throttle.begins(another(last)))
            .collect();
        assert_eq!(held.len() + others.len(), MOST - FOR_PHONES);
        assert!(throttle.begins(another(200)).is_none());
        drop(held);
        assert!(throttle.begins(another(200)).is_some());
    }

    #[tokio::test(start_paused = true)]
    async fn a_few_addresses_never_hold_every_place() {
        let throttle = Throttle::default();
        let few: Vec<_> = (1..=3)
            .flat_map(|last| std::iter::repeat_n(another(last), MOST_FROM_ONE))
            .filter_map(|peer| throttle.begins(peer))
            .collect();

        assert!(few.len() < MOST - FOR_PHONES, "{}", few.len());
        assert!(throttle.begins(another(9)).is_some());
    }

    #[tokio::test(start_paused = true)]
    async fn an_address_a_phone_linked_from_has_a_place_when_all_others_are_taken() {
        let throttle = Throttle::default();
        drop(throttle.begins(ONE));
        throttle.linked(ONE);
        let _others: Vec<_> = (2..)
            .map_while(|last| throttle.begins(another(last)))
            .collect();
        assert!(throttle.begins(another(200)).is_none());

        assert!(throttle.begins(ONE).is_some());
        tokio::time::advance(A_PHONES_FOR).await;
        assert!(throttle.begins(ONE).is_none());
    }

    #[tokio::test(start_paused = true)]
    async fn an_address_whose_handshakes_keep_failing_waits() {
        let throttle = Throttle::default();
        for _ in 0..MOST_FAILED {
            assert!(throttle.begins(ONE).is_some());
            throttle.failed(ONE);
        }
        assert!(throttle.begins(ONE).is_none());
        assert!(throttle.begins(another(2)).is_some());
        tokio::time::advance(WAITS).await;
        assert!(throttle.begins(ONE).is_some());
        throttle.proved(ONE);
        throttle.failed(ONE);
        assert!(throttle.begins(ONE).is_some());
    }
}
