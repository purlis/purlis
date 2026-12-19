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

/// **The most bytes of a message a phone sends a chat** (1.117, #9764): what a message between
/// chats is held to, so it is handed to the chat as one is.
pub const MOST_MESSAGE_BYTES: usize = 4096;

/// **A message the person sent a chat from a paired phone, for the window to deliver**
/// ([`crate::session::Pushed::DeliverMessage`], 1.117, #9764), answered with
/// [`crate::session::Command::MessageDelivered`]. The window hands it to the chat as data from
/// the person, at the chat's next turn, by the chat's own hook, and types nothing of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageToDeliver {
    pub question: u64,
    /// The project the chat is in, by its id.
    pub project: String,
    /// The chat's number in its project.
    pub chat: u32,
    /// The id this host lists the chat by (never the chat's own id, ADR 0066), and the run the
    /// phone saw it in: the window delivers it to no other.
    pub program: String,
    pub run: String,
    /// Who sent it: `phone:<its device id>`.
    pub by: String,
    /// The message, at most [`MOST_MESSAGE_BYTES`], with no control character but a line's end.
    pub words: String,
}

/// **What the window says of a project for a paired phone's screens** (1.119, #9913):
/// [`crate::session::Command::PhoneSummary`], given again whenever it changes. Names, finished
/// work and the person's marks: never a chat's words beyond the first line of what it said last,
/// masked.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhoneSummary {
    /// The project's name, as the window shows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Each open chat's name, by its number in the project.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub chats: Vec<ChatNamed>,
    /// Each chat that finished a turn and waits for the person, newest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub finished: Vec<ChatFinished>,
    /// Quiet, and until when where it ends by itself, in seconds since 1970.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quiet: Option<QuietUntil>,
    /// Since when the person has been away from every window, in seconds since 1970.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub away_since: Option<u64>,
}

/// One chat's name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatNamed {
    pub chat: u32,
    pub name: String,
}

/// One chat that finished a turn.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatFinished {
    pub chat: u32,
    /// The first line of what it said last, masked for a phone. None where it could not be.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub says: Option<String>,
    /// When the window first saw it finished, in seconds since 1970.
    pub at: u64,
}

/// Quiet, as the window has it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuietUntil {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<u64>,
}

/// **What a paired phone asked to read of a chat, for the window to mask and answer** (1.119,
/// #9913): [`crate::session::Pushed::ReadForAPhone`], answered with
/// [`crate::session::Command::PhoneRead`]. Pushed only when the phone asks, never kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadForAPhone {
    pub question: u64,
    /// The project the chat is in, by its id.
    pub project: String,
    /// The chat's number in its project.
    pub chat: u32,
    /// The id this host lists the chat by, and the run the phone saw it in: the window reads no
    /// other.
    pub program: String,
    pub run: String,
    /// Who asked: `phone:<its device id>`.
    pub by: String,
    pub what: PhoneReads,
    /// For a screen, what the host holds of it: the window masks it before any of it is sent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screen: Option<ScreenHeld>,
}

/// What a phone reads of a chat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PhoneReads {
    Report,
    Changes,
    Screen,
}

/// A chat's terminal screen, as the host holds it: one line per row, trailing blanks removed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScreenHeld {
    pub cols: u16,
    pub rows: u16,
    pub lines: Vec<String>,
}

/// **What the window answers a phone's read with** (1.119, #9913).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PhoneRead {
    /// The chat's last message, masked. None where it has said nothing yet.
    Report {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text: Option<String>,
    },
    /// What the chat's branch changed against `base`, every side masked.
    Changes {
        base: String,
        files: Vec<PhoneFileChanged>,
    },
    /// The screen, masked, its lines joined by line ends.
    Screen { text: String, cols: u16, rows: u16 },
    /// Not sent: the window could not be sure every secret in it is masked.
    OpenOnYourComputer {},
    /// The chat, or the run the phone saw, is there no more.
    Gone {},
}

/// One file a chat's branch changed, as a phone is shown it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhoneFileChanged {
    pub path: String,
    pub mark: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    pub diff: PhoneDiff,
}

/// One file's change, as a phone is shown it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum PhoneDiff {
    Text {
        base: String,
        head: String,
        hunks: Vec<PhoneHunk>,
    },
    Binary,
    TooLarge {
        bytes: u32,
    },
}

/// One of git's hunks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhoneHunk {
    pub old_start: u32,
    pub old_lines: u32,
    pub new_start: u32,
    pub new_lines: u32,
}

/// **The phones paired with this host, as it stands**: what `phones` answers.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhonesNow {
    /// Every paired phone, in the order they were paired.
    pub phones: Vec<PairedPhone>,
    /// The route they come in on (#9759). None from a host that has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<RouteNow>,
    /// The pairing that goes on, or how the last one ended (#9760). None where no code was made
    /// since the host began.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pairing: Option<PairingNow>,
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

/// **The pairing that goes on, or how the last one ended** (#9760, ADR 0136 §4). It says neither
/// the code nor the number: the person reads the number off their phone and types it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairingNow {
    /// How many whole seconds the code lives on, or the phone that used it still waits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seconds_left: Option<u64>,
    /// Whether a phone used the code. It works for no other then.
    pub used: bool,
    /// The name of the phone that waits for its number to be typed, in its own words, on one line
    /// with nothing hidden in it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waiting: Option<String>,
    /// How many connections failed to prove they held the code.
    #[serde(default)]
    pub tried: u32,
    /// How it ended, once it has.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended: Option<PairingEnded>,
}

/// How a pairing ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", from = "PairingEndedRead")]
pub enum PairingEnded {
    /// The phone is paired, as this device.
    Paired { device: String },
    /// No phone used the code while it lived.
    CodeExpired,
    /// A phone used it, and its number was not typed in time.
    NotConfirmed,
    /// Another number than the phone's was typed.
    WrongNumber,
    /// The person cancelled, or asked for a new code.
    Cancelled,
    /// The phone went away before it was paired.
    PhoneLeft,
    /// The phone did not prove its keys, or one is in use already; or its record could not be
    /// kept.
    Refused,
    /// One a later version gives.
    Other,
}

/// [`PairingEnded`] as it is read: a word or a shape this version does not know is
/// [`PairingEnded::Other`].
#[derive(Deserialize)]
#[serde(untagged)]
enum PairingEndedRead {
    Paired { paired: PairedAs },
    Word(String),
    Else(serde::de::IgnoredAny),
}

#[derive(Deserialize)]
struct PairedAs {
    device: String,
}

impl From<PairingEndedRead> for PairingEnded {
    fn from(read: PairingEndedRead) -> Self {
        match read {
            PairingEndedRead::Paired { paired } => Self::Paired {
                device: paired.device,
            },
            PairingEndedRead::Word(word) => match word.as_str() {
                "code_expired" => Self::CodeExpired,
                "not_confirmed" => Self::NotConfirmed,
                "wrong_number" => Self::WrongNumber,
                "cancelled" => Self::Cancelled,
                "phone_left" => Self::PhoneLeft,
                "refused" => Self::Refused,
                _ => Self::Other,
            },
            PairingEndedRead::Else(_) => Self::Other,
        }
    }
}

/// **A pairing code just made** (#9760): what `pair_phone` answers.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairingText {
    /// The text of its QR code, for the window to draw and keep nowhere.
    pub text: String,
}

/// Wiped as it is dropped.
impl Drop for PairingText {
    fn drop(&mut self) {
        zeroize::Zeroize::zeroize(&mut self.text);
    }
}

/// Says that it is a pairing code's text, never which.
impl std::fmt::Debug for PairingText {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PairingText(..)")
    }
}
