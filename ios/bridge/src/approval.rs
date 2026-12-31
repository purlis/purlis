// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What this phone approves with, and what it says of it** (ADR 0136 as amended 2026-12-26).
//! Swift holds the keys and asks iOS how its Face ID or Touch ID stands; everything decided from
//! those is decided here: which key signs, which one may be deleted, whether the phone is reading
//! only and why, and when it offers to change an old key for an approval key.
//!
//! - **The phone holds at most two keys for a home**: the one it was paired with (`signing`), and
//!   a new approval key given to the home and not yet in use (`next`).
//! - **It signs with the key the home's snapshot names**, so both sides go over at one point: the
//!   home's write as the person presses.
//! - **A key is deleted only on what the home says on a link open now**, and never while an action
//!   that gives it has no outcome. So a lost answer never leaves the home with a key that the phone
//!   has let go of.

use purlis_client_protocol::signed::{self, PhoneKey, key_name};
use purlis_client_protocol::{Approves, ApprovesWith, Unlock};
use serde::Serialize;

/// Which of the two this iPhone has. It picks words, and says which unlock an approval key takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, uniffi::Enum)]
#[serde(rename_all = "snake_case")]
pub enum Biometry {
    Face,
    Touch,
}

impl Biometry {
    pub(crate) fn unlock(self) -> Unlock {
        match self {
            Self::Face => Unlock::Face,
            Self::Touch => Unlock::Touch,
        }
    }
}

/// How Face ID or Touch ID stands on this phone now, as iOS says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum BiometryStands {
    Ready,
    /// Locked, as after several tries: the phone's own unlock brings it back.
    Locked,
    /// The phone has it, and none is set up.
    NotSetUp,
    /// The person turned it off for purlis.
    OffForPurlis,
    /// The phone has neither.
    NoneHere,
    /// iOS says that it can't be used now, for no reason above.
    Unavailable,
}

/// **The keys the phone holds for a home**, by their public halves (SEC1).
#[derive(Debug, Clone, PartialEq, Eq, Default, uniffi::Record)]
pub struct HeldKeys {
    /// The key it was paired with, or the approval key that took its place.
    pub signing: Option<Vec<u8>>,
    /// A new approval key the home has not begun to use.
    pub next: Option<Vec<u8>>,
}

/// Which of the phone's keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum WhichKey {
    Signing,
    Next,
}

/// **What to do with the keys now.**
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct KeysNow {
    /// The key that signs an action, or none: the phone is reading only.
    pub signs: Option<WhichKey>,
    /// The home took no signature by the first key any more: the phone deletes it.
    pub forget_signing: bool,
    /// The home neither holds the new key nor has it waiting: the phone deletes it.
    pub forget_next: bool,
}

/// Why the phone is reading only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ReadsOnly {
    Locked,
    NotSetUp,
    OffForPurlis,
    NoneHere,
    Unavailable,
    /// The enrolled face or fingerprints changed, which ended the key.
    KeyGone,
    /// The home holds no key of this phone's: it pairs again.
    NoKey,
    /// Its new key waits for the press at the computer, and the old one is over.
    Waiting,
}

/// How the change of an old key for an approval key stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Step {
    Offered,
    /// The home holds the new key and waits for the press.
    Waiting,
}

/// **What the page says of this phone's approvals** (`Approval` in `app/src/phone/home.ts`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct ApprovalShown {
    pub(crate) unlock: Biometry,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) reads_only: Option<ReadsOnly>,
    /// Whether the phone pairs again once its Face ID or Touch ID is set up: it has no key to
    /// approve with then. Said only while neither is set up.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub(crate) pairs_again: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) step: Option<Step>,
    /// The last day of the old key it approves with, by the home's clock, in seconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) until: Option<u64>,
}

/// What the phone's own side knows, beside what the home said.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Phone {
    pub(crate) biometry: Biometry,
    pub(crate) stands: BiometryStands,
    /// The phone found that its key is gone (ADR 0136 as amended, §3).
    pub(crate) gone: bool,
    /// The key it has in use is from before approval keys, which a changed face does not end.
    pub(crate) outlasts: bool,
}

/// How the link and the phone's own actions stand.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Going {
    /// The home is reached: what it said is what it holds now.
    pub(crate) reached: bool,
    /// The home said on the link open now what this phone approves with. What it said on an
    /// earlier link may have changed since, and other news may come first on this one.
    pub(crate) told: bool,
    /// A new key is being given to the home, and nothing says yet what came of it.
    pub(crate) giving: bool,
    /// Some action of this phone has no outcome yet.
    pub(crate) acting: bool,
}

/// The name of the key whose public half is `key`, as the home names it.
pub(crate) fn name_of(key: &[u8]) -> Option<String> {
    PhoneKey::read(key).map(|key| key_name(&key))
}

/// What the new key `key` signs of itself, given in the action `action`.
pub(crate) fn proof_bytes(home: &str, device: &str, action: &str, key: &PhoneKey) -> Vec<u8> {
    signed::approval_key_bytes(home, device, action, key)
}

/// **What to do with `held` now**, where the home said `approves`. One that says nothing of keys is
/// older: the key it was paired with signs, and none is deleted.
pub(crate) fn keys_now(approves: Option<&Approves>, held: &HeldKeys, going: Going) -> KeysNow {
    let named = |key: &Option<Vec<u8>>| key.as_deref().and_then(name_of);
    let (signing, next) = (named(&held.signing), named(&held.next));
    let has_signing = signing.is_some().then_some(WhichKey::Signing);
    let Some(approves) = approves else {
        return KeysNow {
            signs: has_signing,
            forget_signing: false,
            forget_next: false,
        };
    };
    let (signs, first_is_over) = match &approves.with {
        ApprovesWith::ApprovalKey { key } if signing.as_ref() == Some(key) => {
            (Some(WhichKey::Signing), false)
        }
        ApprovesWith::ApprovalKey { key } if next.as_ref() == Some(key) => {
            (Some(WhichKey::Next), true)
        }
        // A key this phone does not hold: nothing it holds signs, and nothing is deleted for it.
        ApprovesWith::ApprovalKey { .. } => (None, false),
        ApprovesWith::OldKey { .. } => (has_signing, false),
        ApprovesWith::Nothing {} => (None, true),
    };
    let next_is_wanted =
        signs == Some(WhichKey::Next) || approves.waiting == next || going.giving;
    KeysNow {
        signs,
        forget_signing: going.told && first_is_over && signing.is_some(),
        forget_next: going.told && next.is_some() && !next_is_wanted,
    }
}

/// **What the page says of the phone's approvals**, where the home said `approves`.
pub(crate) fn shown(
    approves: Option<&Approves>,
    held: &HeldKeys,
    phone: Phone,
    going: Going,
) -> ApprovalShown {
    let waits = approves
        .and_then(|approves| approves.waiting.as_ref())
        .is_some_and(|waiting| held.next.as_deref().and_then(name_of).as_ref() == Some(waiting));
    let signs = keys_now(approves, held, going).signs;
    let reads_only = match phone.stands {
        BiometryStands::NoneHere => Some(ReadsOnly::NoneHere),
        BiometryStands::NotSetUp => Some(ReadsOnly::NotSetUp),
        BiometryStands::OffForPurlis => Some(ReadsOnly::OffForPurlis),
        _ if phone.gone => Some(ReadsOnly::KeyGone),
        _ if signs.is_none() && waits => Some(ReadsOnly::Waiting),
        _ if signs.is_none() => Some(ReadsOnly::NoKey),
        BiometryStands::Locked => Some(ReadsOnly::Locked),
        BiometryStands::Unavailable => Some(ReadsOnly::Unavailable),
        BiometryStands::Ready => None,
    };
    // A key a changed face does not end signs again once Face ID or Touch ID is set up.
    let still_signs = phone.outlasts && !phone.gone && signs == Some(WhichKey::Signing);
    let old_until = match approves.map(|approves| &approves.with) {
        Some(ApprovesWith::OldKey { until }) => Some(*until),
        _ => None,
    };
    let may_offer = old_until.is_some() && reads_only.is_none() && going.reached && !going.acting;
    ApprovalShown {
        unlock: phone.biometry,
        reads_only,
        pairs_again: reads_only == Some(ReadsOnly::NotSetUp) && !still_signs,
        step: match (waits, may_offer) {
            (true, _) => Some(Step::Waiting),
            (false, true) => Some(Step::Offered),
            (false, false) => None,
        },
        until: old_until,
    }
}

/// The bytes `hex` spells, where it does.
pub(crate) fn unhex(hex: &str) -> Option<Vec<u8>> {
    if !hex.is_ascii() || !hex.len().is_multiple_of(2) {
        return None;
    }
    (0..hex.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).ok())
        .collect()
}
