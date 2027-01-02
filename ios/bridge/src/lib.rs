// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What the iPhone app's Swift calls of the client protocol** (#9910): functions over
//! `purlis-client-protocol`, the crate the home itself links, and the phone's end of a pairing
//! (#9911, [`pairing`]), and its client of the home it is paired with (#9912, [`client`]), and its own Usage data (#10713,
//! [`usage_data`]). No socket and no key of the phone's is kept here: Swift holds the
//! connection and the Keychain, and hands in only what a pairing needs while it runs.
//!
//! The C interface is UniFFI's. Nothing here writes `unsafe`; `#[uniffi::export]`, the derives and
//! `setup_scaffolding!` expand to it, in this crate alone: the eighth exception to the `unsafe`
//! rule (CLAUDE.md).

use purlis_client_protocol::{self as protocol, pairing::Scanned};

pub mod approval;
pub mod client;
mod kept;
mod link;
pub mod pairing;
mod phone_link;
pub mod usage_data;
mod websocket;

uniffi::setup_scaffolding!();

/// Why a call did nothing.
#[derive(Debug, PartialEq, Eq, thiserror::Error, uniffi::Error)]
pub enum BridgeError {
    #[error("this is not a message of the client protocol")]
    NotTheProtocols,
    #[error("this is not a pairing code")]
    NotAPairingCode,
    #[error("this pairing code names an address outside a private network")]
    NotOnAPrivateNetwork,
    #[error("a link key is 32 bytes")]
    NotALinkKey,
    #[error("the system gave no random bytes")]
    NoRandomness,
    #[error("the pairing is not at that step")]
    NotNow,
    #[error("the computer's purlis is too old to pair a phone that only reads")]
    HomeNeedsUpdate,
}

/// What a snapshot holds, counted.
#[derive(Debug, PartialEq, Eq, uniffi::Record)]
pub struct SnapshotRead {
    pub home: String,
    pub asks: u32,
    pub chats: u32,
}

/// The client protocol's version this app speaks, as `major.minor`.
#[uniffi::export]
pub fn protocol_version() -> String {
    let (major, minor) = protocol::VERSION;
    format!("{major}.{minor}")
}

/// Reads `json` as the protocol's snapshot.
#[uniffi::export]
pub fn read_snapshot(json: String) -> Result<SnapshotRead, BridgeError> {
    let read: protocol::Snapshot =
        serde_json::from_str(&json).map_err(|_| BridgeError::NotTheProtocols)?;
    let count = |many: usize| u32::try_from(many).unwrap_or(u32::MAX);
    Ok(SnapshotRead {
        home: read.home,
        asks: count(read.asks.len()),
        chats: count(read.chats.len()),
    })
}

/// Whether `text` is a whole pairing code. What it holds stays in Rust.
#[uniffi::export]
pub fn is_pairing_code(text: String) -> bool {
    Scanned::read(&text).is_some()
}

/// Whether the pairing code `text` names an address on a private network, the only place a
/// route listens (ADR 0136 §1). A code that names any other is refused before a key is made.
#[uniffi::export]
pub fn pairing_code_is_on_a_private_network(text: String) -> bool {
    Scanned::read(&text).is_some_and(|read| pairing::on_a_private_network(read.address))
}

#[cfg(test)]
mod tests;
