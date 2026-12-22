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
//! home's own machine, and its focus moves by an event of its own. A window that ends without
//! saying so, such as one that crashed, is ended by the caller ([`Clients::connection_ended`]),
//! since nothing here can tell. **A device's word lapses** after [`DEVICE_ATTENDS_FOR_SECS`]
//! unless it says it again: a phone put in a pocket may never get to say it left, and a lost
//! connection must not keep the person "here" for ever. A connection that ends takes its client's
//! attendance with it and keeps its Quiet, since what the home keeps, it keeps for a device and
//! not for a connection (ADR 0135 §6). A device removed (#9758) takes everything, and a word from
//! it that arrives afterwards changes nothing.
//!
//! # Which clients it hears
//!
//! The window is always a client. A device is one only once the caller has registered it
//! ([`Clients::register`]), when its key is pinned; a word from a device not registered changes
//! nothing. At most [`MOST_DEVICES`] devices are registered at once, so what is kept stays
//! bounded.
//!
//! # Who tells it
//!
//! The host, from what it already hears, and never from a phone's word about itself. **A phone**
//! is at its screen while its link follows and was heard lately: the iPhone app holds its link
//! only while it is in front, so an unlocked phone, and answers the home's pings while the app
//! runs. The host renews its word while both hold, ends it once the phone is heard no more or
//! the link ends, looks at its lapse on a timer of its own, and forgets a phone removed. **The window's own word stays in the window**, which knows
//! at once whether one of its windows has the keyboard: the host tells it whether a phone has
//! the person ([`Clients::at_a_device`]), and the window's notifier counts them away only where
//! neither has.
//!
//! It lives in the host, which links nothing of `purlis-core`, so that the host alone keeps it.
//!
//! # What it is not
//!
//! It is held in memory, and so is no store (ADR 0069): a host that starts again knows no client,
//! and counts the person away with no time to give, until the first word from each, as the
//! window's Quiet now is lost on a relaunch too. Times are the home's own, in seconds since 1970,
//! never a client's clock (ADR 0135 §2). The caller passes every time from one monotonic clock;
//! a time earlier than one already given never shortens a word, and no answer lies after the
//! `now` it was asked at.

use std::collections::{BTreeMap, BTreeSet};

/// How long a device's word that the person is at it holds, unless said again: long enough that
/// a device renewing it every half minute stays "here" through one late word.
pub const DEVICE_ATTENDS_FOR_SECS: u64 = 90;

/// The most devices a home registers at once, as many as it pairs; one more is refused
/// ([`TooManyDevices`]).
pub const MOST_DEVICES: usize = super::MOST_PHONES;

/// A client of the home (CONTEXT.md, **Client**).
///
/// The caller names a device by the id its connection's key was pinned under at pairing
/// (#9758), never by an id read from a message on that connection.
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

/// A device was not registered: [`MOST_DEVICES`] are registered already.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the home has {MOST_DEVICES} devices registered already")]
pub struct TooManyDevices;

/// What the home keeps of one client while it says something.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Kept {
    /// When the client last said the person is at it, while it holds that they are.
    attending_said_at: Option<u64>,
    /// Quiet, set on this client for this client alone.
    quiet: bool,
}

impl Kept {
    /// Until when the person is at this client, as `client`'s word holds.
    fn attending_until(&self, client: &Client) -> Option<u64> {
        let said = self.attending_said_at?;
        Some(if client.word_lapses() {
            said.saturating_add(DEVICE_ATTENDS_FOR_SECS)
        } else {
            u64::MAX
        })
    }

    fn is_empty(&self) -> bool {
        self.attending_said_at.is_none() && !self.quiet
    }
}

/// **The home's clients**, as it keeps them: who has the person at its screen, and who is Quiet.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Clients {
    /// The devices the caller registered, by the id their key was pinned under.
    devices: BTreeSet<String>,
    /// What each client that says something keeps; a client that says nothing has no entry.
    kept: BTreeMap<Client, Kept>,
    /// When the person last left a client, by its word or by its word lapsing.
    last_left: Option<u64>,
}

impl Clients {
    /// No client known: the home has just started.
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers the device `id`, as its key is pinned, so that its words count. Registering one
    /// already registered is no change.
    pub fn register(&mut self, id: &str) -> Result<(), TooManyDevices> {
        if !self.devices.contains(id) && self.devices.len() >= MOST_DEVICES {
            return Err(TooManyDevices);
        }
        self.devices.insert(id.to_owned());
        Ok(())
    }

    /// Whether the home hears `client`: the window always, a device once registered.
    fn hears(&self, client: &Client) -> bool {
        match client {
            Client::Window => true,
            Client::Device(id) => self.devices.contains(id),
        }
    }

    /// `client` says the person is at it at `now`: the window has the keyboard, a phone shows
    /// the inbox. Said again, it renews a device's word, and never shortens it.
    ///
    /// The caller says a device's word only while the phone's app is open in front and the phone
    /// is unlocked. A phone in a pocket or locked says nothing, so its word lapses after
    /// [`DEVICE_ATTENDS_FOR_SECS`] (90 s).
    pub fn attends(&mut self, client: &Client, now: u64) {
        if !self.hears(client) {
            return;
        }
        let kept = self.kept.entry(client.clone()).or_default();
        kept.attending_said_at = kept.attending_said_at.max(Some(now));
    }

    /// `client` says the person left it at `now`. A device whose word had lapsed already left
    /// when it lapsed.
    pub fn leaves(&mut self, client: &Client, now: u64) {
        let Some(kept) = self.kept.get_mut(client) else {
            return;
        };
        if let Some(until) = kept.attending_until(client) {
            kept.attending_said_at = None;
            self.last_left = self.last_left.max(Some(until.min(now)));
        }
        self.tidy(client);
    }

    /// `client`'s connection ended at `now`: the person is no longer at it, and its Quiet stays.
    /// The caller ends the window this way too when it goes without saying so.
    pub fn connection_ended(&mut self, client: &Client, now: u64) {
        self.leaves(client, now);
    }

    /// `client` was removed (#9758): the home forgets it, its Quiet and its registration with it,
    /// so a word from it that arrives later changes nothing.
    pub fn removed(&mut self, client: &Client) {
        if let Client::Device(id) = client {
            self.devices.remove(id);
        }
        self.kept.remove(client);
    }

    /// Sets `client`'s own Quiet: it holds back that client's notifications and no other's.
    pub fn set_quiet(&mut self, client: &Client, on: bool) {
        if !self.hears(client) {
            return;
        }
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

    /// Whether a device has the person at its screen at `now`: the window's word left out.
    pub fn at_a_device(&self, now: u64) -> bool {
        self.kept.iter().any(|(client, kept)| {
            client.word_lapses()
                && kept
                    .attending_until(client)
                    .is_some_and(|until| until > now)
        })
    }

    /// Since when the person has been away, at `now`: when they left the last client they were
    /// at, and never after `now`. None while they are at one, and none where no client has had
    /// them since the home started, since the home cannot say.
    pub fn away_since(&self, now: u64) -> Option<u64> {
        if !self.away(now) {
            return None;
        }
        let lapsed = self
            .kept
            .iter()
            .filter_map(|(client, kept)| kept.attending_until(client))
            .max();
        self.last_left.max(lapsed).map(|since| since.min(now))
    }

    /// Lets go of what the home keeps of `client` once it says nothing: no word and no Quiet.
    fn tidy(&mut self, client: &Client) {
        if self.kept.get(client).is_some_and(Kept::is_empty) {
            self.kept.remove(client);
        }
    }
}

#[cfg(test)]
mod tests;
