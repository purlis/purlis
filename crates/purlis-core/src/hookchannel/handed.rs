// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The lines handed on to a window that it has not replied to yet** (#2006, #2244): what
//! tells a line the window moved its own board for, and told the host's, from one it never
//! moved on, when the window goes before it replies.
//!
//! The window makes its move on its own board and tells the host of it before it replies, so a
//! window that goes between the two has already moved the host's board for the line
//! ([`super::KeptBoard::moved`]). Hearing the line again there would make the move twice: a
//! refused commit raised twice, or a background turn heard as the person's reply.

use std::collections::VecDeque;

use crate::hookwire::relay::Heard;
use crate::state::Move;

/// What a line handed on moves, as the window tells the move it made of it: a report, or a
/// refused commit. Every other line the host hears with no window moves nothing twice.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Line {
    Report(Box<crate::hookwire::Report>),
    Refused { chat: u32, what: String },
}

impl Line {
    /// The line `heard` is, where hearing it twice would move the board twice.
    fn of(heard: &Heard) -> Option<Line> {
        match heard {
            Heard::Report(report) => Some(Line::Report(Box::new(report.without_its_digest()))),
            Heard::Refused(refused) => Some(Line::Refused {
                chat: refused.chat,
                what: refused.commit_refused.clone(),
            }),
            _ => None,
        }
    }

    /// The line the window's move `moved` of chat `chat` was made for, where it was made for
    /// one.
    fn moved_for(chat: u32, moved: &Move) -> Option<Line> {
        match moved {
            Move::Reported { report, .. } if report.chat == chat => {
                Some(Line::Report(Box::new(report.without_its_digest())))
            }
            Move::CommitRefused { what } => Some(Line::Refused {
                chat,
                what: what.clone(),
            }),
            _ => None,
        }
    }
}

/// One line handed on and not yet replied to.
#[derive(Debug)]
struct Waiting {
    id: u64,
    line: Line,
    /// Whether the window has told the move it made for it.
    moved: bool,
}

/// The most lines kept waiting: a window that never replies to one does not grow it for ever.
const AT_MOST: usize = 256;

/// The lines handed on to a window and not yet replied to, oldest first.
#[derive(Debug, Default)]
pub(super) struct Handed(VecDeque<Waiting>);

impl Handed {
    /// `heard` is handed on as `id`: kept before it goes, so a move the window tells for it
    /// is never told before it is kept.
    pub(super) fn handing(&mut self, id: u64, heard: &Heard) {
        let Some(line) = Line::of(heard) else {
            return;
        };
        if self.0.len() >= AT_MOST {
            self.0.pop_front();
        }
        self.0.push_back(Waiting {
            id,
            line,
            moved: false,
        });
    }

    /// Line `id` waits for nothing more: the window replied, nothing took it, or its reply did
    /// not come in time. A line kept past its reply could take a move told for a later line the
    /// same in every word, or be taken for it as the window goes (#2244).
    pub(super) fn done(&mut self, id: u64) {
        self.0.retain(|waiting| waiting.id != id);
    }

    /// The window told `moved` of chat `chat`: the oldest line waiting that it was made for is
    /// moved on.
    pub(super) fn moved(&mut self, chat: u32, moved: &Move) {
        let Some(line) = Line::moved_for(chat, moved) else {
            return;
        };
        if let Some(waiting) = self
            .0
            .iter_mut()
            .find(|waiting| !waiting.moved && waiting.line == line)
        {
            waiting.moved = true;
        }
    }

    /// **Whether the window moved on line `id` before it went**, unreplied: then its move is on
    /// the host's board already. The line waits for nothing more either way. It is found by its
    /// number, not its words: two lines the same in every word may wait at once.
    pub(super) fn moved_on_before_it_went(&mut self, id: u64) -> bool {
        let Some(at) = self.0.iter().position(|waiting| waiting.id == id) else {
            return false;
        };
        self.0.remove(at).is_some_and(|waiting| waiting.moved)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hookwire::{Conversation, Report};
    use crate::state::{Detail, Event, Waits};

    /// #10601: the digest of a prompt waits nowhere, and the move the window tells still finds the
    /// line it was made for, whether or not the window left the digest in it.
    #[test]
    fn a_line_waits_without_the_digest_of_its_prompt_and_its_move_still_finds_it() {
        let key = crate::skillspan::PromptSalt::of_key(&"5f".repeat(32)).expect("a key");
        let whole = crate::promptline::WholePrompt::of("go on", &key).expect("a digest");
        let sent = Report {
            chat: 3,
            event: Event::UserPromptSubmit,
            conversation: Conversation::default(),
            pid: None,
            agent: None,
            detail: Detail {
                whole_prompt: Some(Box::new(whole)),
                ..Detail::default()
            },
        };
        for told in [sent.clone(), sent.without_its_digest()] {
            let mut handed = Handed::default();
            handed.handing(1, &Heard::Report(sent.clone()));
            let kept = Line::Report(Box::new(sent.without_its_digest()));
            assert_eq!(handed.0[0].line, kept);
            let moved = Move::Reported {
                report: told,
                waits: Waits::default(),
            };
            handed.moved(3, &moved);
            assert!(handed.moved_on_before_it_went(1));
        }
    }
}
