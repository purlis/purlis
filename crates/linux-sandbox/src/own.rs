// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **This machine's own addresses, as the supervisor reads them**: kept for [`KEPT_FOR`], so a
//! chat that connects often has the system list its interfaces once in a while and not at each
//! connect, and an interface that comes or goes is read soon after.

use std::net::IpAddr;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// How long a list is used before the system is asked again.
pub(crate) const KEPT_FOR: Duration = Duration::from_secs(2);

/// What lists this machine's addresses, or says it cannot.
type Read = Box<dyn Fn() -> Option<Vec<IpAddr>> + Send + Sync>;

/// When a list was read, and the list.
type Kept = Option<(Instant, Arc<[IpAddr]>)>;

/// This machine's addresses, read as they are asked for.
pub(crate) struct OwnAddresses {
    read: Read,
    kept: Mutex<Kept>,
}

impl OwnAddresses {
    /// The addresses `read` lists.
    pub(crate) fn read_by(read: Read) -> OwnAddresses {
        OwnAddresses {
            read,
            kept: Mutex::new(None),
        }
    }

    /// The addresses at `now`; `None` where they cannot be read, or none are listed, since a
    /// machine always has one. What could not be read is asked for again the next time.
    pub(crate) fn at(&self, now: Instant) -> Option<Arc<[IpAddr]>> {
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((since, own)) = &*kept
            && now.saturating_duration_since(*since) < KEPT_FOR
        {
            return Some(Arc::clone(own));
        }
        *kept = (self.read)()
            .filter(|own| !own.is_empty())
            .map(|own| (now, own.into()));
        kept.as_ref().map(|(_, own)| Arc::clone(own))
    }
}

#[cfg(test)]
mod tests;
