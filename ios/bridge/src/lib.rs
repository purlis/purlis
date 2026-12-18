// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What the iPhone app's Swift calls of the client protocol** (#9910). Pure functions over
//! `purlis-client-protocol`, the crate the home itself links: no socket, no key and no state.
//!
//! The C interface is UniFFI's. Nothing here writes `unsafe`; `#[uniffi::export]`, the derives and
//! `setup_scaffolding!` expand to it, in this crate alone: the eighth exception to the `unsafe`
//! rule (CLAUDE.md).

use purlis_client_protocol::{self as protocol, pairing::Scanned, signed};

uniffi::setup_scaffolding!();

/// Why a call did nothing.
#[derive(Debug, PartialEq, Eq, thiserror::Error, uniffi::Error)]
pub enum BridgeError {
    #[error("this is not a message of the client protocol")]
    NotTheProtocols,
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

/// The bytes the phone's signing key signs for the action `act_json`, at the home `home`.
#[uniffi::export]
pub fn action_bytes(home: String, act_json: String) -> Result<Vec<u8>, BridgeError> {
    let said = serde_json::from_str(&act_json).map_err(|_| BridgeError::NotTheProtocols)?;
    let act = protocol::read_act(said).map_err(|_| BridgeError::NotTheProtocols)?;
    Ok(signed::bytes(&home, &act))
}

/// Whether `der` is the signature over `bytes` by the P-256 key `sec1`, checked as the home does.
#[uniffi::export]
pub fn signature_holds(sec1: Vec<u8>, bytes: Vec<u8>, der: Vec<u8>) -> bool {
    signed::PhoneKey::read(&sec1).is_some_and(|key| key.signed(&bytes, &der))
}

/// Whether `text` is a whole pairing code. What it holds stays in Rust.
#[uniffi::export]
pub fn is_pairing_code(text: String) -> bool {
    Scanned::read(&text).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use p256::ecdsa::{Signature, SigningKey, signature::Signer as _};

    const ACT: &str = r#"{"action":"01J0000000000000000000ACT0","store":"s","device":"d",
        "seen_at":1780000000,"doing":{"answer":{"project":"bakery","chat":4,"ask":"ask-1",
        "digest":"d1","answer":"allow-once"}}}"#;

    #[test]
    fn a_signature_holds_for_the_action_it_was_made_for_and_no_other() {
        let key = SigningKey::from_slice(&[7; 32]).unwrap();
        let public = key.verifying_key().to_sec1_point(false).as_bytes().to_vec();
        let bytes = action_bytes("home".into(), ACT.into()).unwrap();
        let made: Signature = key.sign(&bytes);
        let der = made.to_der().as_bytes().to_vec();
        assert!(signature_holds(public.clone(), bytes, der.clone()));
        let other = action_bytes("home".into(), ACT.replace("allow-once", "deny")).unwrap();
        assert!(!signature_holds(public, other, der));
    }

    #[test]
    fn an_action_the_protocol_does_not_know_has_no_bytes() {
        let unknown = ACT.replace("\"answer\":{", "\"open_a_shell\":{");
        assert_eq!(
            action_bytes("home".into(), unknown),
            Err(BridgeError::NotTheProtocols)
        );
    }

    #[test]
    fn a_text_that_is_no_snapshot_is_refused() {
        assert_eq!(
            read_snapshot("{}".into()),
            Err(BridgeError::NotTheProtocols)
        );
    }
}
