// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The asks a session host holds** (1.115, #9756; ADR 0135 as it applies to asks): what the
//! window gives its host to hold, what every client reads of them, and how one is answered once.
//!
//! **A project's home raises its own chats' asks where no window takes them** (#10619, ADR 0134),
//! and masks and answers them itself: they stay while the host holds the project, whichever window
//! comes or goes. The rest is the window's.
//!
//! **The window says what an ask of its own shows, and the host holds it.** Only the window knows the
//! vault's values an ask's text is masked of, for a chat on this machine and for one on a
//! runner alike, so it gives its own host a project's asks as it shows them
//! ([`crate::session::Command::HoldAsks`]). The host writes each one's digest, holds it, and is
//! where every client reads it and where every answer lands, the window's own among them.
//!
//! **A client reads a snapshot, then follows** ([`crate::session::Command::FollowAsks`]): a
//! snapshot at a revision ([`AsksSnapshot`]), then each change in order ([`AskChange`]), each on
//! the link's own ordered stream of pushes. A client that comes back names the last revision it
//! holds ([`AskCursor`]) and is sent the changes since, or a new snapshot where the host cannot
//! continue from there.
//!
//! **An answer is made once** ([`AnswerOnce`]): it carries an id the client made, the ask's
//! digest as the client was sent it, and when the client last heard the host. The first answer
//! wins; a later one is told who answered.
//!
//! **Two limits.** Only permission asks are held: any other ask is the window's to show and to
//! answer. And a chat its home was not told of, a runner's among them, has its asks held only
//! while a window holds the project: with none, its permission is decided at the harness's own
//! prompt.

use serde::{Deserialize, Serialize};

/// The most asks a host holds of one project: one list past it is refused.
pub const MOST_HELD_OF_A_PROJECT: usize = 256;

/// The most bytes one project's asks are, as JSON: a list past it is refused. So a snapshot of
/// several projects stays inside one frame ([`crate::link::MOST_CONTROL_FRAME_BYTES`]).
pub const MOST_BYTES_OF_A_PROJECT: usize = 128 * 1024;

/// The most bytes a host holds of every project's asks together, as JSON.
pub const MOST_BYTES_HELD: usize = 512 * 1024;

/// **An ask, as the window gives it to its host to hold**: what it shows, masked, and what may
/// be answered. Data, never markup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AskShown {
    /// The ask's key, unique in its project: for a permission, its id.
    pub ask: String,
    /// The chat that asks, by its number in its project.
    pub chat: u32,
    /// Who asks, by name, the session first and the chat last.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub chain: Vec<String>,
    /// What would happen, in one line, every credential masked.
    pub says: String,
    /// The answers it offers, in their source's order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<AskChoice>,
    /// What a yes to it risks, where it risks something.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub risk: Option<String>,
    /// When it was asked, in seconds since 1970.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<u64>,
    /// Its deadline, in seconds since 1970, where it ends by itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires: Option<u64>,
    /// When its wait ended unanswered, in seconds since 1970: an answer is then kept for the
    /// chat's same request.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timed_out: Option<u64>,
    /// Whether it elicits a secret, which is answered in the window alone. One that does not
    /// say is taken to.
    #[serde(default = "yes")]
    pub elicits_a_secret: bool,
}

/// One answer an ask offers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AskChoice {
    pub id: String,
    pub label: String,
    /// Whether choosing it lets the call run.
    pub allows: bool,
    /// Whether only the window gives it: it lasts past this one call, or it allows what only
    /// the window draws whole. One that does not say is the window's.
    #[serde(default = "yes")]
    pub in_the_window: bool,
}

fn yes() -> bool {
    true
}

/// **An ask, as the host holds it**: what the window said it shows, the project it is in, and
/// the digest the host wrote over it, which an answer names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeldAsk {
    pub project: String,
    /// Changes whenever what the ask shows does. A client sends it back as it got it, and never
    /// computes one.
    pub digest: String,
    #[serde(flatten)]
    pub shown: AskShown,
}

/// **What the host holds of the asks the window just gave it**: [`crate::session::Command::HoldAsks`]'s
/// answer, and what the window's own answers name.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AsksNowHeld {
    /// The id of the host's store of answers ([`AnswerOnce::store`]).
    pub store: String,
    /// The host's time, in seconds since 1970, which the window's own answers name
    /// ([`AnswerOnce::seen_at`]).
    pub now: u64,
    /// Each ask held of the project, with its digest.
    pub asks: Vec<AskDigest>,
}

/// One ask held, by its key, and its digest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AskDigest {
    pub ask: String,
    pub digest: String,
}

/// **How far a client has read**: the host's life it read in, and the last revision it holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AskCursor {
    pub epoch: String,
    pub revision: u64,
}

/// **Every ask the host holds, at a revision**: a client that reads one replaces what it had.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AsksSnapshot {
    /// The id of the host's store of answers: an answer names it.
    pub store: String,
    /// Made anew each time the host starts.
    pub epoch: String,
    /// Goes up by one with each change to what the host holds.
    pub revision: u64,
    /// The host's time, in seconds since 1970: a client compares no clock of its own with it.
    pub now: u64,
    pub asks: Vec<HeldAsk>,
}

/// **One change to the asks held**, and the revision it brings a client to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AskChange {
    pub epoch: String,
    pub revision: u64,
    pub now: u64,
    #[serde(flatten)]
    pub moved: AskMoved,
}

/// What a change did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AskMoved {
    /// This ask is held, or is now as this says.
    Set(Box<HeldAsk>),
    /// This ask is held no more: answered, by the client `by` names, or withdrawn.
    Closed {
        project: String,
        ask: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by: Option<String>,
    },
    /// Nothing: on a quiet stream, the host's time, at a steady interval, so what a client last
    /// heard is recent.
    Nothing {},
}

/// **What makes an answer land once, on what the client was shown** (ADR 0135 §4, §5).
///
/// **A field this host does not know is refused, not ignored**, unlike the rest of a command: the
/// answer is told `malformed`, with nothing done, rather than carried out without what the field
/// says. No older client is refused by it, since 1.115 is the first version that sends one. A
/// later version that adds a field sends it only to a host that knows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnswerOnce {
    /// The id the client made for this answer, a ULID, the same for every retry of it.
    pub action: String,
    /// The host's store the client read it from ([`AsksSnapshot::store`]).
    pub store: String,
    /// The project the ask is in.
    pub project: String,
    /// The ask's digest, as the client was sent it.
    pub digest: String,
    /// The host's time of the last thing the client had heard when the person answered, in
    /// seconds since 1970: one the host sent, so never later than the host's time now.
    pub seen_at: u64,
}

/// **How an answer ended**, with its class, so a client that does not know the outcome still
/// knows whether anything was done.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AskAnswered {
    pub class: OutcomeClass,
    pub outcome: AskOutcome,
}

impl From<AskOutcome> for AskAnswered {
    fn from(outcome: AskOutcome) -> Self {
        Self {
            class: outcome.class(),
            outcome,
        }
    }
}

/// The three classes every outcome is one of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutcomeClass {
    Done,
    NothingDone,
    NotKnown,
}

/// What an answer came to.
///
/// One a later version adds is read as [`AskOutcome::Unknown`], so the rest of what it came in,
/// its [`OutcomeClass`] above all, is read all the same.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", remote = "Self")]
pub enum AskOutcome {
    /// It was carried out.
    Done {},
    /// The ask had timed out: the answer applies when the chat asks the same again.
    KeptForTheRetry {},
    /// Another answer was first, from the client `by` names.
    AnsweredElsewhere { by: String },
    /// The ask no longer shows what this answer was given on. It is here as it is now, where
    /// it is still held.
    Changed {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ask: Option<Box<HeldAsk>>,
    },
    /// The ask was withdrawn, or its chat ended.
    Gone {},
    /// The answer was made too long ago.
    TooOld {},
    /// This client may not give it, or the host cannot take it.
    Refused { why: String },
    /// The host or the window stopped while doing it: look before answering again.
    NotKnown {},
    /// An outcome this version does not know. What it came in says its class
    /// ([`AskAnswered::class`]).
    Unknown {},
}

// Written as derived, and read so that an outcome this version cannot read is
// [`AskOutcome::Unknown`]: `serde(other)` reads only a bare word, and an outcome has a body.
impl Serialize for AskOutcome {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        Self::serialize(self, serializer)
    }
}

impl<'de> Deserialize<'de> for AskOutcome {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let said = serde_json::Value::deserialize(deserializer)?;
        Ok(Self::deserialize(said).unwrap_or(Self::Unknown {}))
    }
}

impl AskOutcome {
    /// Whether anything was done. Of one this version does not know, that is not known.
    pub fn class(&self) -> OutcomeClass {
        match self {
            Self::Done {} | Self::KeptForTheRetry {} => OutcomeClass::Done,
            Self::NotKnown {} | Self::Unknown {} => OutcomeClass::NotKnown,
            Self::AnsweredElsewhere { .. }
            | Self::Changed { .. }
            | Self::Gone {}
            | Self::TooOld {}
            | Self::Refused { .. } => OutcomeClass::NothingDone,
        }
    }
}

/// **An accepted answer the host has the window carry out** on its chat's own hook
/// ([`crate::session::Pushed::CarryAnswer`]), answered with
/// [`crate::session::Command::AnswerCarried`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnswerToCarry {
    pub question: u64,
    pub project: String,
    pub chat: u32,
    pub ask: String,
    /// The digest of the ask the answer was taken on, as the host gave it to the window
    /// ([`AsksNowHeld::asks`]): the window carries the answer out only on that ask.
    pub digest: String,
    pub answer: String,
    /// The scope of the client that answered, in the word its credential is named by.
    pub by: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_outcome_of_a_later_version_leaves_its_class_readable() {
        for said in [
            r#"{"class":"nothing_done","outcome":{"put_off":{"until":5}}}"#,
            r#"{"class":"nothing_done","outcome":"put_off"}"#,
        ] {
            let answered: AskAnswered = serde_json::from_str(said).expect("read");

            assert_eq!(answered.class, OutcomeClass::NothingDone);
            assert_eq!(answered.outcome, AskOutcome::Unknown {});
        }
    }

    #[test]
    fn every_outcome_is_read_back_as_it_was_written() {
        for outcome in [
            AskOutcome::Done {},
            AskOutcome::KeptForTheRetry {},
            AskOutcome::AnsweredElsewhere {
                by: "approval".into(),
            },
            AskOutcome::Changed { ask: None },
            AskOutcome::Gone {},
            AskOutcome::TooOld {},
            AskOutcome::Refused { why: "no".into() },
            AskOutcome::NotKnown {},
        ] {
            let said = serde_json::to_string(&outcome).unwrap();

            assert_eq!(
                serde_json::from_str::<AskOutcome>(&said).unwrap(),
                outcome,
                "{said}"
            );
        }
    }

    #[test]
    fn an_answer_with_a_field_this_version_does_not_know_is_refused() {
        let mut said = serde_json::json!({
            "command": "answer", "chat": "3", "ask": "A", "answer": "allow",
            "once": {"action": "I", "store": "S", "project": "P", "digest": "D", "seen_at": 1},
        });
        let read = |said: &serde_json::Value| {
            serde_json::from_value::<crate::session::Command>(said.clone())
        };
        read(&said).expect("one it knows every field of is read");

        said["once"]["only_if"] = "quiet".into();

        assert!(read(&said).is_err());
    }
}
