// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The bytes a phone signs, and the check of its signature** (ADR 0136 §3, §4 and §6).
//!
//! A phone has two P-256 keys in its secure hardware. Its **device key** signs a link's handshake,
//! with no unlock, so a link needs the phone itself. Its **signing key** signs only after the
//! phone's unlock, so an action it signed was made by the person holding the phone. The
//! **approval key** is a signing key that works only with the phone's Face ID or Touch ID (ADR
//! 0136 as amended 2026-12-26).
//!
//! **The bytes are canonical**: a fixed label, then each field with its length before it, in an
//! order written here. Two different actions never give the same bytes, and an action signed for
//! one home, store or phone is not signed for another.

use p256::ecdsa::signature::Verifier as _;
use p256::ecdsa::{Signature, VerifyingKey};
use sha2::{Digest as _, Sha256};

use crate::{Act, Doing, Mark};

/// What the bytes of an action open with.
const ACTION: &str = "purlis client action 1";

/// What the bytes of a link's handshake open with, where the device key signs them.
const LINK: &str = "purlis phone link 1";

/// What the bytes of a pairing open with, for each of the two keys that sign them.
const PAIRING_DEVICE: &str = "purlis pairing device key 1";
const PAIRING_SIGNING: &str = "purlis pairing signing key 1";

/// What the bytes open with that a new approval key signs of itself.
const APPROVAL_KEY: &str = "purlis approval key 1";

/// What the bytes open with that a phone's old device key signs as it pairs again.
const REPLACES: &str = "purlis pairing replaces 1";

/// A public key of a phone's, as its record keeps it: P-256, checked to be a point on the curve.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhoneKey(VerifyingKey);

impl PhoneKey {
    /// The key `sec1` is, in SEC1 form, or none where it is no key.
    pub fn read(sec1: &[u8]) -> Option<Self> {
        VerifyingKey::from_sec1_bytes(sec1).ok().map(Self)
    }

    /// The key in its compressed SEC1 form, one form for each key: two keys are the same where
    /// these are.
    pub fn written(&self) -> Vec<u8> {
        self.0.to_sec1_point(true).as_bytes().to_vec()
    }

    /// Whether `der` is this key's signature over `bytes` (ECDSA over SHA-256).
    pub fn signed(&self, bytes: &[u8], der: &[u8]) -> bool {
        Signature::from_der(der).is_ok_and(|signature| self.0.verify(bytes, &signature).is_ok())
    }
}

/// **What `key` is named by** where no key is said: the SHA-256 of its compressed SEC1 form, in
/// lowercase hex.
pub fn key_name(key: &PhoneKey) -> String {
    Sha256::digest(key.written())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// **What a new approval key signs of itself**, as the phone `device` gives it to the home `home`
/// in the action `action`: that the phone holds `key`, and that its unlock works with it.
pub fn approval_key_bytes(home: &str, device: &str, action: &str, key: &PhoneKey) -> Vec<u8> {
    Fields::of(APPROVAL_KEY)
        .text(home)
        .text(device)
        .text(action)
        .bytes(&key.written())
        .done()
}

/// What the old device key of the phone `device` signs as that phone pairs again, on a handshake
/// whose hash is `hash`.
pub fn replaces_bytes(hash: &[u8], device: &str) -> Vec<u8> {
    Fields::of(REPLACES).bytes(hash).text(device).done()
}

/// What a phone's device key signs on a link whose handshake hash is `hash`.
pub fn link_bytes(hash: &[u8]) -> Vec<u8> {
    Fields::of(LINK).bytes(hash).done()
}

/// What a phone's device key signs as it pairs.
pub fn pairing_device_bytes(hash: &[u8]) -> Vec<u8> {
    Fields::of(PAIRING_DEVICE).bytes(hash).done()
}

/// What a phone's signing key signs as it pairs.
pub fn pairing_signing_bytes(hash: &[u8]) -> Vec<u8> {
    Fields::of(PAIRING_SIGNING).bytes(hash).done()
}

/// **What a phone's signing key signs for `act`** at the home whose device id is `home`: every
/// field of it but the signature.
pub fn bytes(home: &str, act: &Act) -> Vec<u8> {
    let fields = Fields::of(ACTION)
        .text(home)
        .text(&act.store)
        .text(&act.device)
        .text(&act.action)
        .number(act.seen_at)
        .text(act.doing.kind());
    match &act.doing {
        Doing::Answer {
            project,
            chat,
            ask,
            digest,
            answer: said,
        }
        | Doing::Reply {
            project,
            chat,
            ask,
            digest,
            words: said,
        } => fields
            .text(project)
            .number(u64::from(*chat))
            .text(ask)
            .text(digest)
            .text(said),
        Doing::Send {
            chat,
            run,
            last_turn,
            words,
        } => fields.text(chat).text(run).text(last_turn).text(words),
        Doing::Stop { chat, run } | Doing::StartAgain { chat, run } => fields.text(chat).text(run),
        Doing::Start {
            project,
            workspace,
            persona,
        } => fields.text(project).text(workspace).text(persona),
        Doing::StartChat { project, words } => fields.text(project).text(words),
        Doing::Mark {
            project,
            item,
            digest,
            mark,
        } => {
            let fields = fields.text(project).text(item).text(digest);
            match mark {
                Mark::Seen {} => fields.text("seen"),
                Mark::Snoozed { until } => fields.text("snoozed").number(*until),
            }
        }
        Doing::RemoveThisPhone {} => fields,
        Doing::UseApprovalKey { key, unlock, proof } => {
            fields.text(key).text(unlock.word()).text(proof)
        }
        Doing::ApprovalKeyGone { key } => fields.text(key),
    }
    .done()
}

/// Fields one after another, each with its length before it, so no two lists of fields give the
/// same bytes.
struct Fields(Vec<u8>);

impl Fields {
    fn of(label: &str) -> Self {
        Self(Vec::new()).text(label)
    }

    fn text(self, said: &str) -> Self {
        self.bytes(said.as_bytes())
    }

    fn number(self, number: u64) -> Self {
        self.bytes(&number.to_be_bytes())
    }

    fn bytes(mut self, said: &[u8]) -> Self {
        self.0.extend_from_slice(&(said.len() as u64).to_be_bytes());
        self.0.extend_from_slice(said);
        self
    }

    fn done(self) -> Vec<u8> {
        self.0
    }
}
