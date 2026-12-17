// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The phones paired with this host, and the route they come in on** (1.116, M82; ADR 0136), as
//! the window and a terminal of the same machine read and change them.
//!
//! A phone speaks none of this. It is the `phone` scope, which carries the client protocol and
//! nothing else ([`crate::auth::Scope::Phone`]). What is here is the person's side, on their
//! computer: the list, taking a phone out of it, turning the route on, and pairing.
//!
//! No key crosses here, not even a public one: a phone is named by the device id the host gave
//! it and by the name it gave itself.

use serde::{Deserialize, Serialize};

/// **The phones paired with this host, as it stands**: what `phones` answers.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhonesNow {
    /// Every paired phone, in the order they were paired.
    pub phones: Vec<PairedPhone>,
    /// The route they come in on (#9759). None from a host that has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<RouteNow>,
}

/// One paired phone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairedPhone {
    /// The device id the host gave it when it was paired, a ULID.
    pub device: String,
    /// The name the phone gave itself, on one line with nothing hidden in it. The phone's words
    /// and never purlis's: a person tells phones apart by it, and nothing is decided by it.
    pub name: String,
    /// When it was paired, in seconds since 1970.
    pub paired_at: u64,
    /// When it was last linked, in seconds since 1970, where it ever was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_seen: Option<u64>,
    /// Whether it is linked now.
    pub linked: bool,
}

/// **The route phones come in on, as it stands** (#9759, ADR 0136 §5).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RouteNow {
    /// Whether the person turned it on.
    pub on: bool,
    pub port: u16,
    /// The network they chose, whether or not this machine is on it now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub network: Option<NetworkShown>,
    /// The networks this machine is on now, which it may be chosen from.
    #[serde(default)]
    pub networks: Vec<NetworkShown>,
    /// The addresses it listens on now, each with its port: none while nothing listens.
    #[serde(default)]
    pub listening: Vec<String>,
    /// Why it is on and listens on nothing, where something is in its way.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trouble: Option<RouteTrouble>,
}

/// One network of this machine's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetworkShown {
    /// What [`crate::session::Command::SetRoute`] names it by. Opaque to a client.
    pub id: String,
    pub kind: NetworkKind,
    /// What the system calls the interface it is on.
    pub interface: String,
    /// Its addresses, as a range.
    pub range: String,
}

/// What kind of network one is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NetworkKind {
    /// One with a router: a home's or an office's.
    Local,
    /// One with none, such as a VPN.
    Private,
}

/// Why a route that is on listens on nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RouteTrouble {
    /// This machine is not on the network the person chose.
    AnotherNetwork,
    /// Another program listens on the port.
    PortTaken,
    /// A chat that runs now was let reach the port.
    PortAChatMayReach,
    /// The system would not let it listen, or a part of the setting could not be read.
    CannotListen,
    /// This machine's link key could not be read.
    NoKey,
    /// One a later version gives.
    #[serde(other)]
    Other,
}
