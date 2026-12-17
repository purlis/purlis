// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What a home keeps of its clients** (#9757; ADR 0134 §2, ADR 0135 §2 and §5): whether the
//! person is away, worked out from every client and not from one window, and the Quiet each
//! client set for itself.
//!
//! # Which mark belongs to whom
//!
//! - **Seen and snoozed are the home's**, shared by every client. They are the project's records
//!   on the home's machine (`inboxupdates::Store::see`, `inboxupdates::Store::snooze`), keyed by
//!   what was seen or snoozed and never by which client said so. An ask seen or snoozed on one
//!   client therefore reads the same on every other, and nothing here keeps a copy of them.
//! - **Quiet is the client's own** (ADR 0135 §5). Quiet set on a phone holds back that phone's
//!   notifications and no other's, and it holds no ask open: that is the window's Quiet
//!   (`asknotify`'s schedule, Quiet now and typing), which stays the window's until the window
//!   speaks the client protocol.
//! - **Away is everyone's.** The person is away when no client has them at its screen. One
//!   window without the keyboard is not enough, while a phone in their hand says they are there.
//!
//! # How long a client's word holds
//!
//! A client says when the person comes to it ([`Clients::attends`]) and when they leave it
//! ([`Clients::leaves`]). **The window's word holds until it says otherwise**: it is on the
//! home's own machine, and its focus moves by an event of its own. **A device's word lapses**
//! after [`DEVICE_ATTENDS_FOR_SECS`] unless it says it again: a phone put in a pocket may never
//! get to say it left, and a lost connection must not keep the person "here" for ever. A
//! connection that ends takes its client's attendance with it and keeps its Quiet, since what the
//! home keeps, it keeps for a device and not for a connection (ADR 0135 §6). A device removed
//! (#9758) takes everything.
//!
//! # What it is not
//!
//! It is held in memory, and so is no store (ADR 0069): a host that starts again knows no client
//! until each says where the person is, as the window's Quiet now is lost on a relaunch too.
//! Times are the home's own, in seconds since 1970, never a client's clock (ADR 0135 §2).

use std::collections::BTreeMap;

/// How long a device's word that the person is at it holds, unless said again: long enough that
/// a device renewing it every half minute stays "here" through one late word.
pub const DEVICE_ATTENDS_FOR_SECS: u64 = 90;

/// A client of the home (CONTEXT.md, **Client**).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Client {
    /// The window, on the home's own machine.
    Window,
    /// A paired device, by the id its key was pinned under at pairing (#9758).
    Device(String),
}

impl Client {
    /// Whether this client's word that the person is at it lapses unless it is said again.
    fn word_lapses(&self) -> bool {
        matches!(self, Client::Device(_))
    }
}

/// What the home keeps of one client.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Kept {
    /// When the client last said the person is at it, while it holds that they are.
    attending_said_at: Option<u64>,
    /// When the person last left this client, by its word or by its word lapsing.
    left_at: Option<u64>,
    /// Quiet, set on this client for this client alone.
    quiet: bool,
}

impl Kept {
    /// Until when the person is at this client, as `client`'s word holds: never past `now`
    /// where they are not.
    fn attending_until(&self, client: &Client) -> Option<u64> {
        let said = self.attending_said_at?;
        Some(if client.word_lapses() {
            said.saturating_add(DEVICE_ATTENDS_FOR_SECS)
        } else {
            u64::MAX
        })
    }

    /// When the person last left this client, as of `now`: a lapsed word counts from its end.
    fn left_by(&self, client: &Client, now: u64) -> Option<u64> {
        let lapsed = self.attending_until(client).filter(|until| *until <= now);
        self.left_at.max(lapsed)
    }

    fn is_empty(&self) -> bool {
        self.attending_said_at.is_none() && self.left_at.is_none() && !self.quiet
    }
}

/// **The home's clients**, as it keeps them: who has the person at its screen, and who is Quiet.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Clients {
    kept: BTreeMap<Client, Kept>,
}

impl Clients {
    /// No client known: the home has just started.
    pub fn new() -> Self {
        Self::default()
    }

    /// `client` says the person is at it at `now`: the window has the keyboard, a phone shows
    /// the inbox. Said again, it renews a device's word.
    pub fn attends(&mut self, client: &Client, now: u64) {
        self.kept
            .entry(client.clone())
            .or_default()
            .attending_said_at = Some(now);
    }

    /// `client` says the person left it at `now`.
    pub fn leaves(&mut self, client: &Client, now: u64) {
        let Some(kept) = self.kept.get_mut(client) else {
            return;
        };
        if kept.attending_said_at.take().is_some() {
            let left = kept
                .attending_until(client)
                .map_or(now, |until| until.min(now));
            kept.left_at = kept.left_at.max(Some(left));
        }
        self.tidy(client);
    }

    /// `client`'s connection ended at `now`: the person is no longer at it, and its Quiet stays.
    pub fn connection_ended(&mut self, client: &Client, now: u64) {
        self.leaves(client, now);
    }

    /// `client` was removed (#9758): the home forgets it, its Quiet with it.
    pub fn removed(&mut self, client: &Client) {
        self.kept.remove(client);
    }

    /// Sets `client`'s own Quiet: it holds back that client's notifications and no other's.
    pub fn set_quiet(&mut self, client: &Client, on: bool) {
        self.kept.entry(client.clone()).or_default().quiet = on;
        self.tidy(client);
    }

    /// Whether `client` set itself Quiet.
    pub fn is_quiet(&self, client: &Client) -> bool {
        self.kept.get(client).is_some_and(|kept| kept.quiet)
    }

    /// Whether the person is away at `now`: no client has them at its screen.
    pub fn away(&self, now: u64) -> bool {
        !self.kept.iter().any(|(client, kept)| {
            kept.attending_until(client)
                .is_some_and(|until| until > now)
        })
    }

    /// Since when the person has been away, at `now`: when they left the last client they were
    /// at. None while they are at one, and none where no client has had them since the home
    /// started, since the home cannot say.
    pub fn away_since(&self, now: u64) -> Option<u64> {
        if !self.away(now) {
            return None;
        }
        self.kept
            .iter()
            .filter_map(|(client, kept)| kept.left_by(client, now))
            .max()
    }

    /// Lets go of what the home keeps of `client` once it says nothing.
    fn tidy(&mut self, client: &Client) {
        if self.kept.get(client).is_some_and(Kept::is_empty) {
            self.kept.remove(client);
        }
    }
}

#[cfg(test)]
#[path = "homeclients_tests.rs"]
mod tests;
