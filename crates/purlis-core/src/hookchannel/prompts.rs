// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What each chat's prompt is known to hold, kept in the session host** (#10601,
//! `docs/server-home.md`): the host follows every key it types into a chat, by the same rules as
//! the window ([`crate::promptline`]), so the value outlives the window that typed them.
//!
//! **Nothing reads it yet.** Whether a phone's message may be typed is still the window's answer,
//! from its own copy.
//!
//! **One value for a chat's run, in memory alone.** It is empty as the chat's program starts here
//! ([`Prompts::starts_empty`]) and gone as the program ends. A chat this host took back from the
//! last one is not known: keys may have gone in between. What is typed is held only until its
//! Enter, as the window holds it, and is never written, logged or answered.
//!
//! **The bytes say whose they are** ([`Whose`]). Bytes that do not say, from a window older than
//! that word, leave the prompt not known until the person sends a line.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use purlis_session_protocol::session::Whose;

use crate::dispatched::A_LINE_IS_TAKEN_WITHIN;
use crate::hookwire::Speaker;
use crate::hookwire::relay::Heard;
use crate::promptline::{ChatIs, Followed};
use crate::state::{Board, Event, State};

/// One chat's prompt.
struct Kept {
    line: Followed,
    /// Whether a turn of the chat's own was heard to begin, and none to end since. The board is
    /// moved by the window, whose word of a turn may come after the key typed in it.
    in_a_turn: bool,
}

impl Kept {
    /// A chat whose keys are followed from now, not from its start.
    fn from_now() -> Self {
        Self {
            line: Followed::from_now(),
            in_a_turn: false,
        }
    }
}

/// The prompts of one project's chats, by the app's number for each.
#[derive(Default)]
pub(super) struct Prompts(Mutex<HashMap<u32, Kept>>);

impl Prompts {
    fn kept(&self) -> MutexGuard<'_, HashMap<u32, Kept>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Chat `number`'s program starts here: its prompt is empty, and its keys are followed from
    /// here.
    pub(super) fn starts_empty(&self, number: u32) {
        let kept = Kept {
            line: Followed::default(),
            in_a_turn: false,
        };
        self.kept().insert(number, kept);
    }

    /// Chat `number`'s program ended, or the chat was closed.
    pub(super) fn forget(&self, number: u32) {
        self.kept().remove(&number);
    }

    /// `bytes` are about to be typed into chat `number` at `at`, which `board_says` is doing: whose
    /// they are, where who sent them said.
    pub(super) fn typed(
        &self,
        number: u32,
        whose: Option<Whose>,
        bytes: &[u8],
        at: Instant,
        board_says: ChatIs,
    ) {
        let mut chats = self.kept();
        let kept = chats.entry(number).or_insert_with(Kept::from_now);
        let chat_is = if kept.in_a_turn && board_says.at_rest() {
            ChatIs::InATurn
        } else {
            board_says
        };
        let line = &mut kept.line;
        match whose.unwrap_or(Whose::Unknown) {
            Whose::Terminal => {}
            Whose::Person => {
                line.person_typed(chat_is, bytes, at, A_LINE_IS_TAKEN_WITHIN);
            }
            Whose::PersonAsItWoke => {
                line.handed(bytes);
                line.moved(at);
            }
            Whose::Purlis => {
                // A key of purlis's, such as an interrupt, sends no line.
                if bytes.ends_with(b"\r") {
                    line.purlis_sent();
                    line.moved(at);
                }
            }
            Whose::PurlisPutThere => line.put_there(),
            Whose::Unknown => {
                line.typed_by_no_one_said(bytes);
                line.moved(at);
            }
        }
    }

    /// What was to be typed into chat `number` never reached it.
    pub(super) fn not_typed(&self, number: u32) {
        if let Some(kept) = self.kept().get_mut(&number) {
            kept.line.no_longer_known();
        }
    }

    /// The channel heard `heard` of chat `number`. **A turn counts only where the chat's own run
    /// said it**, by `board`, and never a helper's.
    pub(super) fn heard(&self, number: u32, heard: &Heard, at: Instant, board: &Board) {
        let Heard::Report(report) = heard else {
            return;
        };
        let speaker = Speaker {
            pid: report.pid,
            conversation: report.conversation.clone(),
        };
        if report.agent.is_some() || !board.spoken_by(number, &speaker) {
            return;
        }
        let mut chats = self.kept();
        let Some(kept) = chats.get_mut(&number) else {
            return;
        };
        match report.event {
            Event::UserPromptSubmit => {
                kept.line.own_turn_began();
                kept.line.moved(at);
                kept.in_a_turn = true;
            }
            Event::Stop | Event::StopFailure => {
                kept.line.moved(at);
                kept.in_a_turn = false;
            }
            Event::SessionStart | Event::SessionEnd => kept.in_a_turn = false,
            Event::Notification | Event::SubagentStop => {}
        }
    }

    /// What is left in chat `number`'s prompt, as far as it could be followed.
    #[cfg(test)]
    pub(super) fn left(&self, number: u32) -> crate::dispatched::InPrompt {
        self.kept()
            .get(&number)
            .map_or(crate::dispatched::InPrompt::NotSeen, |kept| {
                kept.line.left()
            })
    }
}

/// What chat `number` is doing, by `board`: where its keys go.
pub(super) fn chat_is(board: &Board, number: u32) -> ChatIs {
    if board.waits_on_its_prompt(number) {
        ChatIs::ShowingAPrompt
    } else if board.state(number) != State::Waiting {
        ChatIs::InATurn
    } else if board.wakes_on_its_own_work(number) {
        ChatIs::AtRestWithWorkOut
    } else {
        ChatIs::AtRest
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dispatched::InPrompt;
    use crate::hookwire::{Conversation, Report};

    const CHAT: u32 = 7;
    const ITS_PID: u32 = 4007;

    /// `event` of chat 7, from process `pid`, or from its helper `agent`.
    fn report(event: Event, pid: u32, agent: Option<&str>) -> Heard {
        Heard::Report(Report {
            chat: CHAT,
            event,
            conversation: Conversation::Named("its-own".to_owned()),
            pid: Some(pid),
            agent: agent.map(str::to_owned),
            detail: crate::state::Detail::default(),
        })
    }

    /// A chat that started here, was heard from and rests, with the board that says so.
    fn at_rest() -> (Prompts, Board) {
        let mut board = Board::default();
        let prompts = Prompts::default();
        prompts.starts_empty(CHAT);
        for event in [Event::SessionStart, Event::UserPromptSubmit, Event::Stop] {
            says(&prompts, &mut board, event);
        }
        assert_eq!(chat_is(&board, CHAT), ChatIs::AtRest, "it rests");
        assert_eq!(prompts.left(CHAT), InPrompt::Nothing);
        (prompts, board)
    }

    /// Chat 7's own run says `event`, heard here and moving `board`.
    fn says(prompts: &Prompts, board: &mut Board, event: Event) {
        let heard = report(event, ITS_PID, None);
        board.hear_at(&heard, 0);
        prompts.heard(CHAT, &heard, Instant::now(), board);
    }

    fn typed(prompts: &Prompts, board: &Board, whose: Option<Whose>, bytes: &[u8]) {
        prompts.typed(CHAT, whose, bytes, Instant::now(), chat_is(board, CHAT));
    }

    #[test]
    fn the_person_s_words_are_followed_until_the_turn_their_line_began() {
        let (prompts, mut board) = at_rest();
        typed(&prompts, &board, Some(Whose::Person), b"go on");
        assert_eq!(prompts.left(CHAT), InPrompt::Words);
        typed(&prompts, &board, Some(Whose::Person), b"\r");
        assert_eq!(prompts.left(CHAT), InPrompt::NotKnown);
        says(&prompts, &mut board, Event::UserPromptSubmit);
        assert_eq!(prompts.left(CHAT), InPrompt::Nothing);
    }

    #[test]
    fn bytes_that_do_not_say_whose_they_are_leave_the_prompt_not_known_until_a_line_is_sent() {
        for whose in [None, Some(Whose::Unknown)] {
            let (prompts, mut board) = at_rest();
            typed(&prompts, &board, whose, b"x");
            assert_eq!(prompts.left(CHAT), InPrompt::NotKnown, "{whose:?}");
            typed(&prompts, &board, Some(Whose::Person), b"\r");
            says(&prompts, &mut board, Event::UserPromptSubmit);
            assert_eq!(prompts.left(CHAT), InPrompt::Nothing, "{whose:?}");
        }
    }

    #[test]
    fn a_line_no_one_said_is_theirs_takes_the_next_turn_and_none_of_the_person_s() {
        let (prompts, mut board) = at_rest();
        typed(&prompts, &board, None, b"a line\r");
        typed(&prompts, &board, Some(Whose::Person), b"go on\r");
        says(&prompts, &mut board, Event::UserPromptSubmit);
        assert_eq!(prompts.left(CHAT), InPrompt::NotKnown);
    }

    #[test]
    fn what_the_terminal_answers_is_no_key() {
        let (prompts, board) = at_rest();
        typed(&prompts, &board, Some(Whose::Terminal), b"\x1b[I");
        assert_eq!(prompts.left(CHAT), InPrompt::Nothing);
    }

    #[test]
    fn a_line_of_purlis_s_takes_a_turn_and_text_it_put_there_waits_for_the_person() {
        let (prompts, mut board) = at_rest();
        typed(&prompts, &board, Some(Whose::Purlis), b"a task reported\r");
        assert_eq!(prompts.left(CHAT), InPrompt::Nothing);
        says(&prompts, &mut board, Event::UserPromptSubmit);
        says(&prompts, &mut board, Event::Stop);
        typed(&prompts, &board, Some(Whose::PurlisPutThere), b"a prompt");
        assert_eq!(prompts.left(CHAT), InPrompt::PutThere);
    }

    #[test]
    fn a_line_typed_as_the_chat_woke_leaves_its_prompt_not_known() {
        let (prompts, mut board) = at_rest();
        typed(&prompts, &board, Some(Whose::PersonAsItWoke), b"go on\r");
        says(&prompts, &mut board, Event::UserPromptSubmit);
        assert_eq!(prompts.left(CHAT), InPrompt::NotKnown);
    }

    #[test]
    fn a_line_typed_in_a_turn_the_board_does_not_show_yet_is_one_sent_in_a_turn() {
        let (prompts, board) = at_rest();
        // Heard here, and the window has not said yet what it moved.
        let begins = report(Event::UserPromptSubmit, ITS_PID, None);
        prompts.heard(CHAT, &begins, Instant::now(), &board);
        assert_eq!(chat_is(&board, CHAT), ChatIs::AtRest);
        typed(&prompts, &board, Some(Whose::Person), b"go on\r");
        // The turn it is sent in ends, and another begins: whose it is, is not known.
        prompts.heard(CHAT, &begins, Instant::now(), &board);
        assert_eq!(prompts.left(CHAT), InPrompt::NotKnown);
    }

    #[test]
    fn only_the_chat_s_own_run_begins_the_turn_that_takes_a_line() {
        let (prompts, mut board) = at_rest();
        typed(&prompts, &board, Some(Whose::Person), b"go on\r");
        for other in [
            report(Event::UserPromptSubmit, ITS_PID + 1, None),
            report(Event::UserPromptSubmit, ITS_PID, Some("a-helper")),
        ] {
            prompts.heard(CHAT, &other, Instant::now(), &board);
            assert_eq!(prompts.left(CHAT), InPrompt::NotKnown);
        }
        says(&prompts, &mut board, Event::UserPromptSubmit);
        assert_eq!(prompts.left(CHAT), InPrompt::Nothing);
    }

    #[test]
    fn a_chat_this_host_did_not_start_or_whose_keys_did_not_arrive_is_not_known() {
        let (prompts, board) = at_rest();
        prompts.not_typed(CHAT);
        assert_eq!(prompts.left(CHAT), InPrompt::NotKnown);
        // Taken back from the last host, or started again after its end was forgotten.
        prompts.forget(CHAT);
        assert_eq!(prompts.left(CHAT), InPrompt::NotSeen);
        typed(&prompts, &board, Some(Whose::Terminal), b"\x1b[I");
        assert_eq!(prompts.left(CHAT), InPrompt::NotSeen);
    }
}
