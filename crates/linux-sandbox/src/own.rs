// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **This machine's own addresses, as the supervisor reads them to judge a connect.** A list is
//! kept for [`KEPT_FOR`], and answers only a connect to an address in it: one to any other address
//! reads the list again, so an address this machine gained since is never taken for another
//! machine's.

use std::cell::OnceCell;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::profile::{loopback, on_this_machine};

/// How long a list is used before the system is asked again.
pub(crate) const KEPT_FOR: Duration = Duration::from_secs(2);

/// What lists this machine's addresses, or says it cannot.
type Read = Box<dyn Fn() -> Option<Vec<IpAddr>> + Send + Sync>;

/// When a list was asked for, and the list.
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

    /// The addresses a connect to `ip`, asked for at `now`, is judged against; `None` where they
    /// cannot be read, or none are listed, since a machine always has one. What could not be read
    /// is asked for again the next time.
    ///
    /// A kept list answers where `ip` is in it, or where it was read for a connect no earlier
    /// than this one. Otherwise the list is read again.
    fn judging(&self, ip: IpAddr, now: Instant) -> Option<Arc<[IpAddr]>> {
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((since, own)) = &*kept
            && now.saturating_duration_since(*since) < KEPT_FOR
            && (*since >= now || on_this_machine(ip, Some(own)))
        {
            return Some(Arc::clone(own));
        }
        *kept = (self.read)()
            .filter(|own| !own.is_empty())
            .map(|own| (now, own.into()));
        kept.as_ref().map(|(_, own)| Arc::clone(own))
    }

    /// A connect to `ip`, asked for at `now`, judged by `allows`, the profile's answer for it as
    /// an address of this machine (`true`) and as another's. The list is read only where the two
    /// differ.
    pub(crate) fn judge(
        &self,
        ip: IpAddr,
        now: Instant,
        allows: impl Fn(bool) -> bool,
    ) -> Judged<'_> {
        let elsewhere = allows(false);
        let mut judged = Judged {
            own: self,
            ip,
            now,
            list: OnceCell::new(),
            elsewhere,
            allowed: elsewhere,
        };
        if elsewhere != allows(true) {
            judged.allowed = allows(on_this_machine(ip, judged.list()));
        }
        judged
    }
}

/// One connect as it was judged, with the one reading of the list it was judged by.
pub(crate) struct Judged<'a> {
    own: &'a OwnAddresses,
    ip: IpAddr,
    now: Instant,
    /// The list, once it was read for this connect.
    list: OnceCell<Option<Arc<[IpAddr]>>>,
    /// The profile's answer for an address of another machine.
    elsewhere: bool,
    /// Whether the profile allows it.
    pub(crate) allowed: bool,
}

/// What a refused connect is told as refused on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RefusedOn {
    /// A service on this machine, at `127.0.0.1` or `::1`, as a grant of one names it.
    Service,
    /// Another address of this machine.
    OwnAddress,
    /// An address that could not be judged, since the list could not be read.
    Unread,
    /// Another machine's address.
    Elsewhere,
}

impl Judged<'_> {
    /// The list this connect is judged by, read the first time it is asked for.
    fn list(&self) -> Option<&[IpAddr]> {
        self.list
            .get_or_init(|| self.own.judging(self.ip, self.now))
            .as_deref()
    }

    /// What this connect, refused, is told as: by the list it was judged by, so one that can be
    /// read again by now does not change it.
    pub(crate) fn refused_on(&self) -> RefusedOn {
        let ip = self.ip;
        if ip == IpAddr::V4(Ipv4Addr::LOCALHOST) || ip == IpAddr::V6(Ipv6Addr::LOCALHOST) {
            RefusedOn::Service
        } else if loopback(ip) {
            RefusedOn::OwnAddress
        } else {
            match self.list() {
                // Refused whatever machine it is on, so the list decided nothing.
                None if !self.elsewhere => RefusedOn::Elsewhere,
                None => RefusedOn::Unread,
                Some(own) if on_this_machine(ip, Some(own)) => RefusedOn::OwnAddress,
                Some(_) => RefusedOn::Elsewhere,
            }
        }
    }
}

#[cfg(test)]
mod tests;
