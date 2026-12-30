// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The chats whose pane a key of the person's has gone to** since their harness last said that a turn
//! began or ended, as the home follows them (#2226): the rule the window's ledger has
//! ([`crate::dispatched::Ledger::keyed`]). Such a chat may have a picker of its harness's open, which no
//! hook reports, so a stop types nothing into it.

use std::collections::HashSet;

use purlis_session_protocol::session::Whose;

use crate::hookwire::Report;
use crate::state::Event;

/// The chats this home knows to have no key of the person's in their pane. Any other counts as
/// one that has: a home that did not see a chat start may have missed one.
#[derive(Debug, Default)]
pub struct Unkeyed(HashSet<u32>);

impl Unkeyed {
    /// Chat `chat`'s program starts here: nothing was typed into it.
    pub fn starts(&mut self, chat: u32) {
        self.0.insert(chat);
    }

    /// Bytes are about to be typed into chat `chat`, `whose` they are where the client said.
    pub fn typed(&mut self, chat: u32, whose: Option<Whose>) {
        // Bytes that do not say whose they are count as the person's.
        if !matches!(
            whose,
            Some(Whose::Purlis | Whose::PurlisPutThere | Whose::Terminal)
        ) {
            self.0.remove(&chat);
        }
    }

    /// The chat's own harness said `report`: whatever the person had open is behind it once a
    /// turn began or ended. A helper of its own says nothing of its pane.
    pub fn heard(&mut self, report: &Report) {
        if report.agent.is_none() && matches!(report.event, Event::UserPromptSubmit | Event::Stop) {
            self.0.insert(report.chat);
        }
    }

    /// Chat `chat`'s program ended, or the chat was closed.
    pub fn ended(&mut self, chat: u32) {
        self.0.remove(&chat);
    }

    /// Whether a key of the person's may be in chat `chat`'s pane.
    pub fn keyed(&self, chat: u32) -> bool {
        !self.0.contains(&chat)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hookwire::Conversation;

    const CHAT: u32 = 7;

    fn says(event: Event, agent: Option<&str>) -> Report {
        Report {
            chat: CHAT,
            event,
            conversation: Conversation::Named("its-own".to_owned()),
            pid: Some(4007),
            agent: agent.map(str::to_owned),
            detail: crate::state::Detail::default(),
        }
    }

    #[test]
    fn a_key_of_the_person_s_counts_until_a_turn_begins_or_ends() {
        for event in [Event::UserPromptSubmit, Event::Stop] {
            let mut chats = Unkeyed::default();
            chats.starts(CHAT);
            assert!(!chats.keyed(CHAT));
            chats.typed(CHAT, Some(Whose::Person));
            assert!(chats.keyed(CHAT));
            // A helper's turn is not the chat's.
            chats.heard(&says(event, Some("helper")));
            assert!(chats.keyed(CHAT));
            chats.heard(&says(event, None));
            assert!(!chats.keyed(CHAT));
        }
    }

    #[test]
    fn bytes_that_do_not_say_whose_they_are_count_as_the_person_s() {
        for whose in [None, Some(Whose::Unknown), Some(Whose::PersonAsItWoke)] {
            let mut chats = Unkeyed::default();
            chats.starts(CHAT);
            chats.typed(CHAT, whose);
            assert!(chats.keyed(CHAT), "{whose:?}");
        }
        let mut chats = Unkeyed::default();
        chats.starts(CHAT);
        chats.typed(CHAT, Some(Whose::Purlis));
        chats.typed(CHAT, Some(Whose::Terminal));
        assert!(!chats.keyed(CHAT));
    }

    #[test]
    fn a_chat_this_home_did_not_see_start_counts_as_keyed() {
        let mut chats = Unkeyed::default();
        assert!(chats.keyed(CHAT));
        chats.starts(CHAT);
        chats.ended(CHAT);
        assert!(chats.keyed(CHAT));
    }
}
