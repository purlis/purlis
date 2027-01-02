// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **How long a home relies on what its window gave it to mask** (#10619, ADR 0134).
//!
//! A window gives its home what its masks look for ([`crate::secrets::seen::given`]), and says
//! that this is all of it ([`Said`]). The home relies on that ([`Word::stands`]) until something
//! may have made it out of date, which the home judges itself: it never waits to be told.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::dispatched::What;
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

/// How long after a line was handed on a window that takes the project may still be handed it.
const A_LINE_IS_HANDED_ON_WITHIN: Duration = Duration::from_secs(5);

/// **The lines of a home's chats that may hand one a value**, of every project the process holds.
#[derive(Debug, Default)]
pub struct Lines {
    count: Mutex<Count>,
    /// [`State::lost`] of each project the process has held, by where it is.
    lost: Mutex<BTreeMap<PathBuf, Arc<Lost>>>,
    /// What a home learned that no window knows.
    pub(super) mark: super::alone::Mark,
}

#[derive(Debug, Default)]
struct Count {
    /// How many a window has now, but for those that only wait ([`only_waits`]).
    open: usize,
    /// How many times one was answered: a line that ended, and what went back of one before.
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
    only_waits: bool,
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
    /// Something a chat of this project may repeat is known to no list a window can give. It stays
    /// so however often the project is closed and opened, until the process ends or the person goes on.
    lost: Arc<Lost>,
}

/// How many times a value was lost, and how many of those the person went on from.
#[derive(Debug, Default)]
struct Lost {
    times: AtomicU64,
    gone_on: AtomicU64,
}

impl Lost {
    /// How many times, where the person did not go on from each.
    fn times(&self) -> u64 {
        let times = self.times.load(Ordering::SeqCst);
        if times > self.gone_on.load(Ordering::SeqCst) {
            times
        } else {
            0
        }
    }
}

/// An open line: when it was last handed on, or began, and each link it may have gone to.
#[derive(Debug)]
struct Went {
    at: Instant,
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

    /// What the windows of the project at `root` say, none of it yet.
    pub fn word_of(&self, root: &Path) -> Arc<Word> {
        let mut every = self.lost.lock().unwrap_or_else(PoisonError::into_inner);
        let lost = Arc::clone(every.entry(root.to_path_buf()).or_default());
        Arc::new(Word {
            state: Mutex::new(State {
                lost,
                ..State::default()
            }),
        })
    }

    /// A line of the project of `word` that may hand a chat a value is about to be handed to a
    /// window, at `now`. Nothing is relied on while it is open, or, where it `only_waits`, once some
    /// of its answer goes back.
    pub fn begins(self: &Arc<Self>, word: &Arc<Word>, only_waits: bool, now: Instant) -> Line {
        if !only_waits {
            self.count().open += 1;
        }
        Line {
            number: word.state().line_begins(now),
            lines: Arc::clone(self),
            word: Arc::clone(word),
            taken: true,
            only_waits,
        }
    }

    /// How many times one was answered, a chat's start among them.
    pub fn ended(&self) -> u64 {
        self.count().ended
    }

    /// A chat's program starts, which may be handed a value.
    pub fn a_chat_starts(&self) {
        self.count().ended += 1;
    }
}

impl Line {
    /// It is handed, at `now`, to every window there is.
    pub fn handed_on(&self, now: Instant) {
        self.word.state().line_goes(self.number, now);
    }

    /// Some of its answer is about to go back, and more is to come.
    pub fn answers_some(&self) {
        self.word.state().line_answers(self.number);
        self.lines.count().ended += 1;
    }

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
        if !self.only_waits {
            count.open -= 1;
        }
        if self.taken {
            count.ended += 1;
        }
    }
}

impl State {
    fn line_begins(&mut self, now: Instant) -> u64 {
        self.next += 1;
        let went = Went {
            at: now,
            to: self.holders.clone(),
        };
        self.open.insert(self.next, went);
        self.next
    }

    /// The windows there as it began may have gone since, and others come.
    fn line_goes(&mut self, number: u64, now: Instant) {
        if let Some(went) = self.open.get_mut(&number) {
            went.at = now;
            went.to.clone_from(&self.holders);
        }
    }

    fn line_ends(&mut self, number: u64, taken: bool) {
        if taken {
            self.line_answers(number);
        }
        self.open.remove(&number);
    }

    /// **A line that went to one window is known to it.** One that may have gone to several is
    /// known to the one that answered, which is not told apart; and one that went to a window that
    /// tells this home nothing is known to no window that does.
    fn line_answers(&mut self, number: u64) {
        let Some(went) = self.open.get(&number) else {
            return;
        };
        let mut to = went.to.iter().copied();
        match (to.next(), to.next()) {
            // Answered here, from what this process knows itself.
            (None, _) => {}
            (Some(one), None) if self.told.contains(&one) => {}
            (Some(one), None) if self.holders.contains(&one) => {
                self.untold.insert(one);
            }
            _ => self.one_was_lost(),
        }
    }

    fn one_was_lost(&self) {
        self.lost.times.fetch_add(1, Ordering::SeqCst);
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
            if now.saturating_duration_since(went.at) <= A_LINE_IS_HANDED_ON_WITHIN {
                went.to.insert(link);
            }
        }
    }

    /// `link` holds the project no more: what it said stands only where it was its last word.
    pub fn let_go_by(&self, link: u64) {
        let mut state = self.state();
        state.holders.remove(&link);
        if state.untold.remove(&link) {
            state.one_was_lost();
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
    /// window says later makes up for it, but that the person goes on ([`Self::goes_on`]). It is the whole
    /// project's: its chats hand each other what they read.
    pub fn one_was_lost(&self) {
        self.state().one_was_lost();
    }

    /// How many times that was so, where the person did not go on since.
    pub fn lost(&self) -> u64 {
        self.state().lost.times()
    }

    /// The person goes on from the first `times` of them.
    pub fn goes_on(&self, times: u64) {
        let state = self.state();
        let there_are = state.lost.times.load(Ordering::SeqCst);
        let gone_on = times.min(there_are);
        state.lost.gone_on.fetch_max(gone_on, Ordering::SeqCst);
    }

    /// **Whether what a window gave is still all a chat can repeat**, at `now`, where `list` is the
    /// one the home holds. A window that is there is relied on only where it is the only one: a
    /// line may be answered by any, and each knows its own answers alone.
    pub fn stands(&self, lines: &Lines, list: Option<&str>, now: Instant) -> bool {
        let state = self.state();
        let lost = state.lost.times() > 0;
        let Some(kept) = state.kept.as_ref().filter(|_| !lost) else {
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
        | Ask::Vouch(_)
        | Ask::Give(_) => false,
    }
}

/// **Whether a window does nothing for `ask` but wait for what it answers**, so what a chat may
/// repeat is as it was until some of that answer goes back. Any other acts before it answers.
pub fn only_waits(ask: &Ask) -> bool {
    match ask {
        Ask::Task(asked) => matches!(asked.what, What::Wait { .. } | What::AwaitAnswer { .. }),
        _ => false,
    }
}

#[cfg(test)]
#[path = "word_tests.rs"]
mod tests;
