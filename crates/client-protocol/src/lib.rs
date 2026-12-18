// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The client protocol** (ADR 0135, #9758): what a paired phone reads of its home, and the
//! closed list of what it may ask its home to do.
//!
//! It is a protocol of its own, beside the session protocol and never inside it: its own magic
//! ([`MAGIC`]), its own version ([`VERSION`]) and its own closed set of frames. A change to the
//! session protocol does not move it, and a client is never sent a frame of that one.
//!
//! **A client reads a snapshot and follows changes** ([`Follow`]): every item at a revision
//! ([`Snapshot`]), then each change in order ([`Change`]), or a new snapshot where the home cannot
//! continue from the client's cursor.
//!
//! **A client acts once** ([`Act`]): each action carries an id the client made, names what it acts
//! on as the client was shown it, and is answered with one outcome ([`Acted`]). What it may do is
//! [`Doing`], and nothing else is an action: no terminal, no shell, no secret, no setting, no
//! rule. **An action whose kind or field the home does not know is refused**, never carried out
//! without it ([`read_act`]).
//!
//! **Some actions carry a signature** by a key the phone uses only after its own unlock
//! ([`signed`]). The home checks it, so the unlock is the home's rule and not the app's promise.

pub mod pairing;
pub mod signed;

use serde::{Deserialize, Serialize};

/// What a client protocol stream opens with, so it is never taken for another protocol's: the
/// shape the session protocol's magic has, with letters of its own.
pub const MAGIC: &[u8; 8] = b"\x89PCP\r\n\x1a\n";

/// The version this build speaks, as its major and minor. 1.0 (#9758): follow, act, the chats
/// and the asks. 1.1 (#9764): a chat a phone's start made names that action
/// ([`ChatShown::action`]), so a client that sent the start again finds the one chat it made,
/// and each chat names the last turn it began ([`ChatShown::turn`]), which a message names.
pub const VERSION: (u16, u16) = (1, 1);

/// The most bytes a client's frame is: an action's words and its names. A longer one ends the
/// link.
pub const MOST_CLIENT_FRAME_BYTES: usize = 64 * 1024;

/// The most bytes of words a reply or a message carries.
pub const MOST_WORDS_BYTES: usize = 32 * 1024;

/// A frame a client sends.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FromClient {
    /// Follow the home from a cursor, or from a new snapshot.
    Follow(Follow),
    /// Do one thing, once. Its action is read on its own ([`read_act`]), so one this home cannot
    /// read is still answered by its `id`.
    Act { id: u64, act: serde_json::Value },
}

/// **Follow the home** from the cursor `since` where it can continue from it. A second follow
/// on a link replaces the first.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Follow {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<Cursor>,
}

/// **How far a client has read**: the home, the life of it that it read in, and the revision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cursor {
    pub home: String,
    pub epoch: String,
    pub revision: u64,
}

/// A frame the home sends.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FromHome {
    /// Every item at a revision: a client that reads one replaces what it had.
    Snapshot(Box<Snapshot>),
    /// One change, in order.
    Change(Box<Change>),
    /// What the action sent as `id` came to.
    Acted { id: u64, acted: Box<Acted> },
}

/// **What a client draws its first screen from.**
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    /// The home's device id.
    pub home: String,
    /// The id of the home's store of outcomes: an action names it ([`Act::store`]).
    pub store: String,
    /// Made anew each time the home's session host starts.
    pub epoch: String,
    /// Goes up by one with each change to anything a snapshot holds.
    pub revision: u64,
    /// The home's time, in seconds since 1970: a client compares no clock of its own with it.
    pub now: u64,
    pub chats: Vec<ChatShown>,
    pub asks: Vec<AskShown>,
}

/// A chat, in summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatShown {
    /// Its id.
    pub chat: String,
    /// The project it is in, by id.
    pub project: String,
    /// Its number in that project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<u32>,
    /// The run it is in: a stop names it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    /// `running` or `ended`.
    pub state: String,
    /// The last turn it began, as the home names it (1.1): a message names it as the last turn
    /// it saw ([`Doing::Send`]). None where the home counts none of its turns, and such a chat
    /// takes no message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn: Option<String>,
    /// The id of the action that started it, where a client's start did (1.1, ADR 0135 §2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
}

/// An ask a chat waits on, as this client may be shown it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AskShown {
    pub project: String,
    pub ask: String,
    /// The number of the chat that asks, in its project.
    pub chat: u32,
    /// Changes whenever what the ask shows does. An answer sends it back as it came.
    pub digest: String,
    /// Who asks, by name, the session first and the chat last.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub chain: Vec<String>,
    /// What would happen, in one line, every credential masked.
    pub says: String,
    /// The answers this client may give: each lasts for this one call.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<ChoiceShown>,
    /// Whether some answer is given on the computer alone.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub answer_on_your_computer: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub risk: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires: Option<u64>,
    /// When its wait ended unanswered: an answer is then kept for the chat's same request.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timed_out: Option<u64>,
}

/// One answer an ask offers this client.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChoiceShown {
    pub id: String,
    pub label: String,
    /// Whether it lets the call run: such an answer needs the phone's unlock ([`signed`]).
    pub allows: bool,
}

/// **One change**, and the revision it brings a client to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    pub epoch: String,
    pub revision: u64,
    pub now: u64,
    pub moved: Moved,
}

/// What a change did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Moved {
    /// This chat is there, or is now as this says.
    Chat(Box<ChatShown>),
    /// The chat `chat` is there no more.
    ChatGone { chat: String },
    /// This ask waits, or is now as this says.
    Ask(Box<AskShown>),
    /// The ask waits no more: answered, by the client `by` names, or withdrawn.
    AskGone {
        project: String,
        ask: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by: Option<String>,
    },
    /// Nothing: on a quiet stream, the home's time, at a steady interval.
    Nothing {},
}

/// **One action, made once** (ADR 0135 §4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Act {
    /// The id the client made for it, a ULID, the same for every retry.
    pub action: String,
    /// The home's store of outcomes, as the snapshot named it.
    pub store: String,
    /// The phone's own device id. The home takes the device from the keys its link proved, and
    /// refuses an action that names another.
    pub device: String,
    /// The home's time of the last thing the client had been sent when the person did it.
    pub seen_at: u64,
    pub doing: Doing,
    /// The signature over [`signed::bytes`] by the phone's signing key, in lowercase hex of its
    /// DER form, where the action needs one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signature: Option<String>,
}

/// **Everything a client may ask its home to do.** A kind that is not here is no action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Doing {
    /// Give the choice `answer` to an ask, as it was shown.
    Answer {
        project: String,
        chat: u32,
        ask: String,
        digest: String,
        answer: String,
    },
    /// Answer a chat's question in words.
    Reply {
        project: String,
        chat: u32,
        ask: String,
        digest: String,
        words: String,
    },
    /// Send a chat a message, where it has had no turn since `last_turn`.
    Send {
        chat: String,
        run: String,
        last_turn: String,
        words: String,
    },
    /// Stop a chat, in the run the client saw.
    Stop { chat: String, run: String },
    /// Start a stopped chat again, in the place of the run the client saw end.
    StartAgain { chat: String, run: String },
    /// Start a chat as a persona in a workspace.
    Start {
        project: String,
        workspace: String,
        persona: String,
    },
    /// Mark an item as seen, or snooze it until a time of the home's.
    Mark {
        project: String,
        item: String,
        digest: String,
        mark: Mark,
    },
    /// Take this phone, and no other, out of the home's paired phones.
    RemoveThisPhone {},
}

/// How an item is marked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Mark {
    Seen {},
    Snoozed { until: u64 },
}

impl Doing {
    /// Its kind, in the word it is written and signed by.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Answer { .. } => "answer",
            Self::Reply { .. } => "reply",
            Self::Send { .. } => "send",
            Self::Stop { .. } => "stop",
            Self::StartAgain { .. } => "start_again",
            Self::Start { .. } => "start",
            Self::Mark { .. } => "mark",
            Self::RemoveThisPhone {} => "remove_this_phone",
        }
    }

    /// The id of what it acts on, where it names one: an ask, a chat or an item.
    pub fn names(&self) -> Option<&str> {
        match self {
            Self::Answer { ask, .. } | Self::Reply { ask, .. } => Some(ask),
            Self::Send { chat, .. } | Self::Stop { chat, .. } | Self::StartAgain { chat, .. } => {
                Some(chat)
            }
            Self::Mark { item, .. } => Some(item),
            Self::Start { .. } | Self::RemoveThisPhone {} => None,
        }
    }

    /// **Whether it needs the phone's unlock, proved by a signature** (ADR 0136 §6), where
    /// `allows` says whether the choice an answer gives lets the call run. The home reads that
    /// from the ask it holds and never from the client. What only takes power away needs none.
    pub fn needs_the_unlock(&self, allows: bool) -> bool {
        match self {
            Self::Answer { .. } => allows,
            Self::Reply { .. }
            | Self::Send { .. }
            | Self::StartAgain { .. }
            | Self::Start { .. }
            | Self::RemoveThisPhone {} => true,
            Self::Stop { .. } | Self::Mark { .. } => false,
        }
    }
}

/// **Reads an action**, or says why it is none: a kind or a field this version does not know is
/// refused, so nothing is done without what it says.
pub fn read_act(said: serde_json::Value) -> Result<Act, String> {
    serde_json::from_value(said)
        .map_err(|_| "this home does not know this action, so nothing was done".to_owned())
}

/// **What an action came to**, with its class, so a client that does not know the outcome still
/// knows whether anything was done.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Acted {
    pub class: Class,
    pub outcome: Outcome,
}

/// The three classes every outcome is one of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Class {
    Done,
    NothingDone,
    NotKnown,
}

/// What an action came to (ADR 0135 §4's table).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// It was carried out.
    Done {},
    /// The ask had timed out: the answer applies when the chat asks the same again.
    KeptForTheRetry {},
    /// Another answer was first, from the client `by` names.
    AnsweredElsewhere { by: String },
    /// What it names is no longer as it was shown. The ask is here as it is now, where it waits.
    Changed {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ask: Option<Box<AskShown>>,
    },
    /// What it names is there no more.
    Gone {},
    /// It was made too long ago.
    TooOld {},
    /// This phone may not do it, or the home cannot.
    Refused { why: String },
    /// The home stopped while doing it: look before doing it again.
    NotKnown {},
}

impl Outcome {
    pub fn class(&self) -> Class {
        match self {
            Self::Done {} | Self::KeptForTheRetry {} => Class::Done,
            Self::NotKnown {} => Class::NotKnown,
            Self::AnsweredElsewhere { .. }
            | Self::Changed { .. }
            | Self::Gone {}
            | Self::TooOld {}
            | Self::Refused { .. } => Class::NothingDone,
        }
    }
}

impl From<Outcome> for Acted {
    fn from(outcome: Outcome) -> Self {
        Self {
            class: outcome.class(),
            outcome,
        }
    }
}

#[cfg(test)]
mod tests;
