// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **How many connections that have proved no key the route holds at once** (#9759, ADR 0136 §5):
//! a few in all, fewer from one address, and none for a while from one whose handshakes keep
//! failing. Past a limit a connection is closed unread.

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
}

pub(super) struct Throttle {
    all: Arc<Semaphore>,
    from: Mutex<HashMap<IpAddr, From>>,
}

impl Default for Throttle {
    fn default() -> Self {
        Self {
            all: Arc::new(Semaphore::new(MOST)),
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
            });
            if from.len() >= MOST_ADDRESSES {
                return None;
            }
        }
        let one = from.entry(peer).or_insert_with(|| From {
            at_once: Arc::new(Semaphore::new(MOST_FROM_ONE)),
            failed: 0,
            last: now,
        });
        if now.duration_since(one.last) >= WAITS {
            one.failed = 0;
        }
        if one.failed >= MOST_FAILED {
            return None;
        }
        Some(Permit {
            _one: Arc::clone(&one.at_once).try_acquire_owned().ok()?,
            _all: Arc::clone(&self.all).try_acquire_owned().ok()?,
        })
    }

    /// A handshake from `peer` failed.
    pub(super) fn failed(&self, peer: IpAddr) {
        let mut from = self.from.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(one) = from.get_mut(&peer) {
            one.failed = one.failed.saturating_add(1);
            one.last = Instant::now();
        }
    }

    /// One from `peer` proved a key.
    pub(super) fn proved(&self, peer: IpAddr) {
        let mut from = self.from.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(one) = from.get_mut(&peer) {
            one.failed = 0;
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
        // Another address has its own share, until every address together has the most.
        let others: Vec<_> = (2..)
            .flat_map(|last| std::iter::repeat_n(another(last), MOST_FROM_ONE))
            .take(MOST - MOST_FROM_ONE)
            .map(|peer| throttle.begins(peer))
            .collect();
        assert!(others.iter().all(Option::is_some));
        assert!(throttle.begins(another(200)).is_none());
        drop(held);
        assert!(throttle.begins(another(200)).is_some());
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
