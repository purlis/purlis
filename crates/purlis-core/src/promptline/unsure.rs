// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Why what a chat's prompt holds is not known (#10601): the one cause the phone's refusal and
//! the log name. **A name only**: never the words, the key, how many, or how long.
//!
//! It decides nothing. What a prompt is known to hold is [`super::Followed::left`]'s answer.

/// What made a chat's prompt no longer known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unsure {
    /// Its keys were not followed from its start: a relaunched window reattached to it.
    NotFromItsStart,
    /// A line was sent during a turn, or before the chat was heard to be at rest.
    SentInATurn,
    /// A line was sent at rest, with work of the chat's own out that may begin a turn first.
    SentWithWorkOut,
    /// A line was sent while another, the person's or purlis's, was still to be taken.
    SentBeforeAnotherWasTaken,
    /// The last line sent has not been heard to begin its turn.
    NotTakenYet,
    /// A line sent began no turn, and was let go of.
    BeganNoTurn,
    /// A key, or a paste, that is not followed.
    NotFollowed,
    /// A turn was interrupted, or may have been: words may be left, or the last line put back.
    StoppedWithWords,
    /// An Enter with words typed, while the harness showed a prompt of its own.
    AnsweredWithWords,
    /// Keys the session host did not take.
    NotDelivered,
    /// A line typed while the chat was hibernated was handed to it as it woke.
    HandedAsItWoke,
    /// Ctrl+S may have put words aside, which come back once the next line is sent.
    PutAside,
}

impl Unsure {
    /// Every cause.
    pub const ALL: [Self; 12] = [
        Self::NotFromItsStart,
        Self::SentInATurn,
        Self::SentWithWorkOut,
        Self::SentBeforeAnotherWasTaken,
        Self::NotTakenYet,
        Self::BeganNoTurn,
        Self::NotFollowed,
        Self::StoppedWithWords,
        Self::AnsweredWithWords,
        Self::NotDelivered,
        Self::HandedAsItWoke,
        Self::PutAside,
    ];

    /// What makes the prompt known again, as the person is told it. A line sent while work is out
    /// is not taken as its turn's, so that work ends first, and the minute lets go of a line no turn
    /// was heard for. Where another cause still holds the message back, the next refusal names it.
    pub fn cleared_by(self) -> &'static str {
        match self {
            Self::SentWithWorkOut => {
                "A minute after that work ends, send it a message on your computer, then yours again"
            }
            Self::PutAside => {
                "After a minute at rest, send it a message on your computer, twice if needed, then yours again"
            }
            Self::NotFollowed | Self::AnsweredWithWords | Self::NotDelivered => {
                "Finish what is open there, send it a message on your computer, then yours again"
            }
            Self::NotFromItsStart
            | Self::SentInATurn
            | Self::SentBeforeAnotherWasTaken
            | Self::NotTakenYet
            | Self::BeganNoTurn
            | Self::StoppedWithWords
            | Self::HandedAsItWoke => {
                "After a minute at rest, send it a message on your computer, then yours again"
            }
        }
    }

    /// The cause in plain words, to stand after "as" or a colon.
    pub fn said(self) -> &'static str {
        match self {
            Self::NotFromItsStart => "purlis was restarted",
            Self::SentInATurn => "a message was sent while it was not at rest",
            Self::SentWithWorkOut => "a message was sent during background work",
            Self::SentBeforeAnotherWasTaken => "a message was sent before the last one began",
            Self::NotTakenYet => "purlis did not hear the last message's turn",
            Self::BeganNoTurn => "no turn was heard for a message sent there",
            Self::NotFollowed => "a key or paste there could not be followed",
            Self::StoppedWithWords => "words may be left from when it was stopped",
            Self::AnsweredWithWords => "words were typed into a question it asked",
            Self::NotDelivered => "what was typed did not reach the chat",
            Self::HandedAsItWoke => "the chat woke with a message typed in it",
            Self::PutAside => "words there may have been put aside",
        }
    }
}
