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
