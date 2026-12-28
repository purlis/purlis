// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **How long a home relies on what its window gave it to mask** (#10619, ADR 0134).
//!
//! A window gives its home what its masks look for ([`crate::secrets::seen::given`]), and says
//! that this is all of it ([`Said`]). The home relies on that ([`Word::stands`]) until something
//! may have made it out of date, which the home judges itself: it never waits to be told.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::hookwire::Ask;

/// How long the word of a window that is there stands without being said again.
pub const A_WORD_STANDS_FOR: Duration = Duration::from_secs(10);

/// **A window's word that its home has all it masks**, as it was when the window read its masks.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Said {
    /// The name of the list that holds all of it.
    pub list: String,
    /// [`Lines::ended`], as the home last told the window before it read its masks.
    pub ended: u64,
    /// The window goes, and nothing it knows is left to give: this stands once it is gone.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub last: bool,
}

/// How long after a line began a window that takes the project may still be handed it.
const A_LINE_IS_HANDED_ON_WITHIN: Duration = Duration::from_secs(5);

/// **The lines of a home's chats that may hand one a value**, of every project the process holds.
#[derive(Debug, Default)]
pub struct Lines {
    count: Mutex<Count>,
}

#[derive(Debug, Default)]
struct Count {
    /// How many a window has now.
    open: usize,
    /// How many have ended.
    ended: u64,
}

/// One such line, from before it is handed to a window until its answer is about to go back.
#[derive(Debug)]
#[must_use = "the line ends as this is dropped"]
pub struct Line {
    lines: Arc<Lines>,
    word: Arc<Word>,
    number: u64,
    taken: bool,
}

/// **What the windows of one project last said, and which of them its chats' lines went to.**
#[derive(Debug, Default)]
pub struct Word {
    state: Mutex<State>,
}

#[derive(Debug, Default)]
struct State {
    kept: Option<Kept>,
    /// Each link that holds the project now.
    holders: BTreeSet<u64>,
    /// Each link whose window told the home its chats, one that ended since among them.
    told: BTreeSet<u64>,
    /// Each line that is open, by its number.
    open: BTreeMap<u64, Went>,
    next: u64,
    /// Each link there that a line went to alone, whose window has not told the home its chats.
    untold: BTreeSet<u64>,
    /// Something a chat of this project may repeat is known to no list a window can give.
    lost: bool,
}

/// An open line: when it began, and each link it may have gone to.
#[derive(Debug)]
struct Went {
    began: Instant,
    to: BTreeSet<u64>,
}

#[derive(Debug)]
struct Kept {
    link: u64,
    said: Said,
    at: Instant,
    /// Whether its link still holds the project.
    linked: bool,
}

impl Lines {
    fn count(&self) -> MutexGuard<'_, Count> {
        self.count.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A line of the project of `word` that may hand a chat a value is about to be handed to a
    /// window, at `now`.
    pub fn begins(self: &Arc<Self>, word: &Arc<Word>, now: Instant) -> Line {
        self.count().open += 1;
        Line {
            number: word.state().line_begins(now),
            lines: Arc::clone(self),
            word: Arc::clone(word),
            taken: true,
        }
    }

    /// How many have ended, a chat's start among them.
    pub fn ended(&self) -> u64 {
        self.count().ended
    }

    /// A chat's program starts, which may be handed a value.
    pub fn a_chat_starts(&self) {
        self.count().ended += 1;
    }
}

impl Line {
    /// No window took it: it handed nothing over.
    pub fn nobody_took_it(mut self) {
        self.taken = false;
    }
}

impl Drop for Line {
    fn drop(&mut self) {
        // Before the count: while that has the line open, nothing is relied on.
        self.word.state().line_ends(self.number, self.taken);
        let mut count = self.lines.count();
        count.open -= 1;
        if self.taken {
            count.ended += 1;
        }
    }
}

impl State {
    fn line_begins(&mut self, now: Instant) -> u64 {
        self.next += 1;
        let went = Went {
            began: now,
            to: self.holders.clone(),
        };
        self.open.insert(self.next, went);
        self.next
    }

    /// **A line that went to one window is known to it.** One that may have gone to several is
    /// known to the one that answered, which is not told apart; and one that went to a window that
    /// tells this home nothing is known to no window that does.
    fn line_ends(&mut self, number: u64, taken: bool) {
        let Some(went) = self.open.remove(&number).filter(|_| taken) else {
            return;
        };
        let mut to = went.to.into_iter();
        match (to.next(), to.next()) {
            // Answered here, from what this process knows itself.
            (None, _) => {}
            (Some(one), None) if self.told.contains(&one) => {}
            (Some(one), None) if self.holders.contains(&one) => {
                self.untold.insert(one);
            }
            _ => self.lost = true,
        }
    }
}

impl Word {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The window on `link` told the home its chats.
    pub fn told_by(&self, link: u64) {
        let mut state = self.state();
        state.told.insert(link);
        state.untold.remove(&link);
    }

    /// The window on `link` says `said`, at `now`: false, with nothing kept, where that link does
    /// not hold the project.
    pub fn says(&self, link: u64, said: Said, now: Instant) -> bool {
        let mut state = self.state();
        let holds = state.holders.contains(&link);
        if holds {
            state.kept = Some(Kept {
                link,
                said,
                at: now,
                linked: true,
            });
        }
        holds
    }

    /// Whether `link` holds the project.
    pub fn is_held_by(&self, link: u64) -> bool {
        self.state().holders.contains(&link)
    }

    /// More of what a window masks came, or was refused: what it said before is not relied on.
    pub fn ends(&self) {
        self.state().kept = None;
    }

    /// `link` holds the project from `now`: what another said stands no more.
    pub fn held_by(&self, link: u64, now: Instant) {
        let mut state = self.state();
        state.holders.insert(link);
        state.kept.take_if(|kept| kept.link != link);
        for went in state.open.values_mut() {
            if now.saturating_duration_since(went.began) <= A_LINE_IS_HANDED_ON_WITHIN {
                went.to.insert(link);
            }
        }
    }

    /// `link` holds the project no more: what it said stands only where it was its last word.
    pub fn let_go_by(&self, link: u64) {
        let mut state = self.state();
        state.holders.remove(&link);
        if state.untold.remove(&link) {
            state.lost = true;
        }
        let Some(kept) = state.kept.as_mut().filter(|kept| kept.link == link) else {
            return;
        };
        kept.linked = false;
        if !kept.said.last {
            state.kept = None;
        }
    }

    /// **A chat read a value that this process could not keep, or could not learn.** Nothing a
    /// window says later makes up for it. It is the whole project's: its chats hand each other
    /// what they read.
    pub fn one_was_lost(&self) {
        self.state().lost = true;
    }

    /// **Whether what a window gave is still all a chat can repeat**, at `now`, where `list` is the
    /// one the home holds. A window that is there is relied on only where it is the only one: a
    /// line may be answered by any, and each knows its own answers alone.
    pub fn stands(&self, lines: &Lines, list: Option<&str>, now: Instant) -> bool {
        let state = self.state();
        let Some(kept) = state.kept.as_ref().filter(|_| !state.lost) else {
            return false;
        };
        let its_window = if kept.linked {
            state.holders.iter().eq([&kept.link])
                && now.saturating_duration_since(kept.at) <= A_WORD_STANDS_FOR
        } else {
            state.holders.is_empty()
        };
        let count = lines.count();
        its_window
            && count.open == 0
            && count.ended == kept.said.ended
            && list == Some(kept.said.list.as_str())
    }
}

/// **Whether a window's answer to `ask` may hand its chat a value**, or start another chat, which
/// may be handed one. Every ask is named, so a new one is not left out.
pub fn may_hand_a_value(ask: &Ask) -> bool {
    match ask {
        // What they answer is written outside purlis.
        Ask::Browse(_) | Ask::Git(_) | Ask::Commit(_) | Ask::VaultValueRead(_) => true,
        Ask::Open(_) | Ask::Dispatch(_) => true,
        // What other chats wrote, one on a runner among them.
        Ask::Task(_) => true,
        // Answered from purlis's own records, or asked of the person: names, places and times.
        Ask::Ticket { .. }
        | Ask::Report(_)
        | Ask::SessionRecord(_)
        | Ask::Write(_)
        | Ask::Vaults { .. }
        | Ask::Keys { .. }
        | Ask::Secret(_)
        | Ask::WhereWorking(_)
        | Ask::Chats(_)
        | Ask::Removal(_)
        | Ask::Propose(_)
        | Ask::ReportDraft(_)
        | Ask::ProposeLimit(_)
        | Ask::ProposeSkillSet(_)
        | Ask::ProposePin(_)
        | Ask::ThemePreview(_)
        | Ask::ThemeDraft(_)
        | Ask::Prompt(_)
        | Ask::Merge(_)
        | Ask::Attendance(_)
        | Ask::Policy(_)
        | Ask::PolicyLog(_)
        | Ask::RemoteRefs(_)
        | Ask::Prerequisites(_)
        | Ask::PoolStatus(_)
        | Ask::PoolStandings(_)
        | Ask::VaultReadHere(_)
        | Ask::EndedForMemory(_)
        | Ask::Vouch(_) => false,
    }
}

#[cfg(test)]
#[path = "word_tests.rs"]
mod tests;
