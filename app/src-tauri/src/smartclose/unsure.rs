// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Why what a chat's prompt holds is not known (#10601): the one cause the phone's refusal and
//! the log name. **A name only**: never the words, the key, how many, or how long.
//!
//! It decides nothing. What a prompt is known to hold is [`super::line::Followed::left`]'s answer.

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
    /// Ctrl+C outside a chat at rest, with words in the prompt.
    StoppedWithWords,
    /// An Enter with words typed, while the harness showed a prompt of its own.
    AnsweredWithWords,
    /// Keys the session host did not take.
    NotDelivered,
    /// A line typed while the chat was hibernated was handed to it as it woke.
    HandedAsItWoke,
}

impl Unsure {
    /// The cause in plain words, to stand after "as" or a colon.
    pub fn said(self) -> &'static str {
        match self {
            Self::NotFromItsStart => "purlis was restarted",
            Self::SentInATurn => "a message was sent while the chat worked",
            Self::SentWithWorkOut => "a message was sent during background work",
            Self::SentBeforeAnotherWasTaken => "two messages were sent close together",
            Self::NotTakenYet => "the last message has not begun its turn",
            Self::BeganNoTurn => "a message sent there began no turn",
            Self::NotFollowed => "a key like Escape or an arrow was pressed",
            Self::StoppedWithWords => "Ctrl+C was pressed while the chat worked",
            Self::AnsweredWithWords => "words were typed into a question it asked",
            Self::NotDelivered => "what was typed did not reach the chat",
            Self::HandedAsItWoke => "the chat woke with a message typed in it",
        }
    }
}
