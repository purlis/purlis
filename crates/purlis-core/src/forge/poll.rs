// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! When a forge read is repeated (FI7, FI14, FW-4): conditional polling, paced to the
//! account's request budget and to how much a person can see.
//!
//! A [`Poller`] holds the reads one account repeats, its *watches*, and says which are due.
//! Each is sent as a background call through the account's resolver, so it is a conditional
//! `GET` on the native transport ([`super::etag`]) and admitted and counted by the account's
//! meter ([`super::budget`]). Nothing here sends anything or keeps a timer: the caller asks
//! [`Poller::due`] when it wakes, and [`Poller::next_due`] says when to wake.
//!
//! # How often
//!
//! [`interval`] decides it from four things:
//!
//! - **focus**: an open Work view is read every [`WORK_VIEW`], a visible workspace every
//!   [`VISIBLE`], anything else every [`BACKGROUND`], and **nothing at all while every window
//!   is hidden** ([`Focus::Hidden`]);
//! - **the budget**: however many watches there are, they are spread so that polling sends at
//!   most [`PACED`] requests an hour, nine tenths of the allowance, keeping the rest for what a
//!   person asks for. The pacing counts every request sent, a `304` included: GitLab counts
//!   one, and GitHub's secondary limits count requests whatever their answer;
//! - **the forge's limit**: below [`super::budget::FLOOR_PERCENT`] of it remaining, every
//!   interval is [`BACK_OFF`] times longer;
//! - **a spent hour**: nothing is due until it turns, since the meter would hold it back.

use std::collections::BTreeMap;
use std::time::Duration;

use super::backend::Account;
use super::budget::{HOURLY_ALLOWANCE, Usage, WINDOW};
use super::transport::Call;

/// An open Work view's interval.
pub const WORK_VIEW: Duration = Duration::from_secs(60);
/// A visible workspace's interval.
pub const VISIBLE: Duration = Duration::from_secs(5 * 60);
/// Everything else's, while a window is shown.
pub const BACKGROUND: Duration = Duration::from_secs(15 * 60);
/// How many times longer every interval is below the forge's floor.
pub const BACK_OFF: u32 = 4;
/// The requests an hour polling paces itself to, per account.
pub const PACED: u32 = HOURLY_ALLOWANCE / 10 * 9;

/// How much of an account's work a person can see.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    /// A Work view is open on it.
    WorkView,
    /// A workspace with it is visible.
    Visible,
    /// A window is shown, but not on it.
    Background,
    /// Every window is hidden.
    Hidden,
}

impl Focus {
    /// The interval this focus asks for before pacing, or `None` for no polling at all.
    pub fn base(self) -> Option<Duration> {
        match self {
            Focus::WorkView => Some(WORK_VIEW),
            Focus::Visible => Some(VISIBLE),
            Focus::Background => Some(BACKGROUND),
            Focus::Hidden => None,
        }
    }
}

/// How long one watch waits between reads, for `watches` watches on one account at `focus`,
/// given its hour `usage` as of `now`. `None`: do not poll.
pub fn interval(focus: Focus, watches: usize, usage: &Usage, now: u64) -> Option<Duration> {
    let base = focus.base()?;
    let paced = Duration::from_secs((watches as u64 * WINDOW).div_ceil(u64::from(PACED)));
    let mut every = base.max(paced);
    if usage.below_floor(now) {
        every *= BACK_OFF;
    }
    if usage.spent() {
        every = every.max(Duration::from_secs(usage.turns_at().saturating_sub(now)));
    }
    Some(every)
}

/// **Which repo a watch reads** (R-210; design §4.1, C20): the account it is read as and the
/// repo's path on that account's forge. A due call maps back to its repo, and its parser, by it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WatchKey {
    pub account: Account,
    pub path: String,
}

/// When a watch was last read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Last {
    /// Never: its first read is spread over the first interval.
    Never,
    /// At this second.
    At(u64),
    /// A prompt asked for it now, whatever the interval.
    Prompted,
}

/// One repeated read.
#[derive(Debug, Clone)]
struct Watch {
    call: Call,
    last: Last,
    /// When a prompt was last honoured for it: one inside the floor after it is dropped.
    prompted: Option<u64>,
}

/// The reads one account repeats, each keyed by its repo, and when each is due.
#[derive(Debug, Clone, Default)]
pub struct Poller {
    watches: BTreeMap<WatchKey, Watch>,
    /// When the first `due` was asked: the first reads are spread over one interval from it.
    started: Option<u64>,
    /// How long after an honoured prompt another for the same repo is dropped (R-215).
    floor: u64,
}

impl Poller {
    /// A poller with no watch, honouring a prompt per repo at most once per `floor`
    /// ([`crate::sweep::Limits::prompt_floor`]).
    pub fn new(floor: Duration) -> Poller {
        Poller {
            watches: BTreeMap::new(),
            started: None,
            floor: floor.as_secs(),
        }
    }

    /// Read `call` for `key` from now on. A key already watched keeps when it was last read,
    /// and reads `call` from its next read.
    pub fn watch(&mut self, key: WatchKey, call: Call) {
        match self.watches.get_mut(&key) {
            Some(watch) => watch.call = call,
            None => {
                self.watches.insert(
                    key,
                    Watch {
                        call,
                        last: Last::Never,
                        prompted: None,
                    },
                );
            }
        }
    }

    /// Read `key` no more. Answers whether it was watched.
    pub fn forget(&mut self, key: &WatchKey) -> bool {
        self.watches.remove(key).is_some()
    }

    /// **Read `key` at once** (R-214): its last read is set to never, so it is due at the next
    /// `due` while any interval applies. Dropped, and answered `false`, for a key not watched or
    /// inside the floor after the last prompt honoured for it (R-215).
    pub fn prompt(&mut self, key: &WatchKey, now: u64) -> bool {
        let floor = self.floor;
        let Some(watch) = self.watches.get_mut(key) else {
            return false;
        };
        if watch
            .prompted
            .is_some_and(|at| now.saturating_sub(at) < floor)
        {
            return false;
        }
        watch.prompted = Some(now);
        watch.last = Last::Prompted;
        true
    }

    /// The keys watched, in order.
    pub fn keys(&self) -> impl Iterator<Item = &WatchKey> {
        self.watches.keys()
    }

    /// How many watches there are.
    pub fn len(&self) -> usize {
        self.watches.len()
    }

    pub fn is_empty(&self) -> bool {
        self.watches.is_empty()
    }

    /// When the `i`th watch, `watch`, is next due, at `every`.
    fn due_at(&self, i: usize, watch: &Watch, every: u64) -> u64 {
        match watch.last {
            Last::At(last) => last + every,
            Last::Prompted => 0,
            // The first reads are spread over the first interval, not sent at once.
            Last::Never => self.started.unwrap_or_default() + every * i as u64 / self.len() as u64,
        }
    }

    /// The reads due at `now` at interval `every`, each with its key and marked read. `None`
    /// reads nothing, a prompted watch included. A changed interval applies at once: a watch is
    /// due `every` after its last read.
    pub fn due(&mut self, now: u64, every: Option<Duration>) -> Vec<(WatchKey, Call)> {
        self.due_among(now, every, &|_| true)
    }

    /// [`Self::due`], of the keys in `among` alone: another is neither read nor marked read, and
    /// a prompt it was given waits.
    pub fn due_among(
        &mut self,
        now: u64,
        every: Option<Duration>,
        among: &dyn Fn(&WatchKey) -> bool,
    ) -> Vec<(WatchKey, Call)> {
        let Some(every) = every else {
            return Vec::new();
        };
        let every = every.as_secs().max(1);
        self.started.get_or_insert(now);
        let due: Vec<WatchKey> = self
            .watches
            .iter()
            .enumerate()
            .filter(|(i, (key, watch))| {
                (among(key) || !crate::requestended::BUILT) && self.due_at(*i, watch, every) <= now
            })
            .map(|(_, (key, _))| key.clone())
            .collect();
        due.into_iter()
            .filter_map(|key| {
                let watch = self.watches.get_mut(&key)?;
                watch.last = Last::At(now);
                let call = watch.call.clone();
                Some((key, call))
            })
            .collect()
    }

    /// When the next read is due at interval `every`, or `None` when nothing will be.
    pub fn next_due(&self, now: u64, every: Option<Duration>) -> Option<u64> {
        self.next_due_among(now, every, &|_| true)
    }

    /// [`Self::next_due`], of the keys in `among` alone.
    pub fn next_due_among(
        &self,
        now: u64,
        every: Option<Duration>,
        among: &dyn Fn(&WatchKey) -> bool,
    ) -> Option<u64> {
        let every = every?.as_secs().max(1);
        if self.started.is_none() {
            return self.watches.keys().any(among).then_some(now);
        }
        self.watches
            .iter()
            .enumerate()
            .filter(|(_, (key, _))| among(key))
            .map(|(i, (_, watch))| self.due_at(i, watch, every).max(now))
            .min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forge::budget::ForgeLimit;

    fn idle() -> Usage {
        Usage::default()
    }

    fn key(repo: &str) -> WatchKey {
        WatchKey {
            account: Account {
                kind: crate::forge::Kind::GitHub,
                host: "github.com".into(),
                login: "octocat".into(),
            },
            path: format!("o/{repo}"),
        }
    }

    fn list(repo: &str) -> Call {
        Call::get(
            format!("repos/o/{repo}/pulls?state=closed"),
            crate::forge::LIST_TIMEOUT,
        )
    }

    /// A poller with `n` watches and no prompt floor.
    fn calls(n: usize) -> Poller {
        let mut poller = Poller::new(Duration::ZERO);
        for i in 0..n {
            poller.watch(key(&format!("r{i}")), list(&format!("r{i}")));
        }
        poller
    }

    #[test]
    fn each_focus_has_its_own_interval_and_a_hidden_window_polls_nothing() {
        let at = |focus| interval(focus, 1, &idle(), 0);
        assert_eq!(at(Focus::WorkView), Some(Duration::from_secs(60)));
        assert_eq!(at(Focus::Visible), Some(Duration::from_secs(300)));
        assert_eq!(at(Focus::Background), Some(Duration::from_secs(900)));
        assert_eq!(at(Focus::Hidden), None);
        let mut poller = calls(3);
        assert!(poller.due(0, at(Focus::Hidden)).is_empty());
        assert_eq!(poller.next_due(0, at(Focus::Hidden)), None);
    }

    #[test]
    fn a_read_among_some_keys_leaves_the_others_unread_and_their_prompts_waiting() {
        let every = Some(BACKGROUND);
        let mut poller = calls(2);
        let one = |k: &WatchKey| *k == key("r1");
        assert!(poller.prompt(&key("r0"), 0) && poller.prompt(&key("r1"), 0));
        assert_eq!(poller.next_due_among(0, every, &one), Some(0));

        let read: Vec<WatchKey> = poller
            .due_among(0, every, &one)
            .into_iter()
            .map(|(key, _)| key)
            .collect();

        assert_eq!(read, [key("r1")]);
        assert_eq!(poller.next_due_among(0, every, &one), Some(900));
        assert_eq!(poller.next_due_among(0, every, &|_| false), None);
        let after: Vec<WatchKey> = poller.due(1, every).into_iter().map(|(k, _)| k).collect();
        assert_eq!(after, [key("r0")], "its prompt was kept");
    }

    #[test]
    fn many_watches_are_spread_to_fit_the_budget() {
        // 100 watches at a minute each would be 6,000 an hour; paced to 900, each waits 400 s.
        assert_eq!(
            interval(Focus::WorkView, 100, &idle(), 0),
            Some(Duration::from_secs(400))
        );
    }

    #[test]
    fn below_the_forges_floor_polling_backs_off() {
        let mut usage = idle();
        usage.forge.insert(
            "core".into(),
            ForgeLimit {
                limit: 5000,
                remaining: 999,
                reset: None,
                rest: Default::default(),
            },
        );
        assert_eq!(
            interval(Focus::WorkView, 1, &usage, 0),
            Some(Duration::from_secs(240))
        );
    }

    #[test]
    fn a_spent_hour_waits_for_it_to_turn() {
        let usage = Usage {
            since: 1_000,
            counted: HOURLY_ALLOWANCE,
            ..Usage::default()
        };
        assert_eq!(
            interval(Focus::WorkView, 1, &usage, 2_000),
            Some(Duration::from_secs(2_600))
        );
    }

    #[test]
    fn first_reads_are_spread_over_one_interval_and_then_repeat_at_it() {
        let every = Some(Duration::from_secs(60));
        let mut poller = calls(4);
        assert_eq!(poller.due(0, every).len(), 1);
        assert_eq!(poller.next_due(0, every), Some(15));
        assert_eq!(poller.due(15, every).len(), 1);
        assert_eq!(poller.due(59, every).len(), 2);
        assert!(poller.due(59, every).is_empty());
        assert_eq!(poller.due(60, every).len(), 1, "the first, a minute on");
    }

    #[test]
    fn a_shorter_interval_applies_at_once() {
        let mut poller = calls(1);
        assert_eq!(poller.due(0, Some(BACKGROUND)).len(), 1);
        assert!(poller.due(30, Some(BACKGROUND)).is_empty());
        assert_eq!(poller.due(60, Some(WORK_VIEW)).len(), 1);
    }

    #[test]
    fn a_keyed_poller_maps_each_due_call_back_to_its_repo() {
        // R-210: three repos watched, one forgotten; what is due is the two others, each with
        // its own key and its own call.
        let every = Some(WORK_VIEW);
        let mut poller = Poller::new(Duration::ZERO);
        for repo in ["api", "site", "docs"] {
            poller.watch(key(repo), list(repo));
        }
        assert!(poller.forget(&key("site")), "a watched key is forgotten");
        assert!(!poller.forget(&key("site")), "and only once");
        let mut seen = Vec::new();
        let mut now = 0;
        while now < 60 {
            seen.extend(poller.due(now, every));
            now = poller.next_due(now, every).unwrap().max(now + 1);
        }
        seen.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(
            seen,
            [(key("api"), list("api")), (key("docs"), list("docs"))],
            "each due call is its own repo's, and the forgotten one is never due"
        );
        // A clone that gains a watch again is read again.
        poller.watch(key("site"), list("site"));
        assert_eq!(poller.len(), 3);
        assert!(poller.keys().any(|k| *k == key("site")));
    }

    #[test]
    fn a_prompt_makes_a_watch_due_at_once_and_a_second_inside_the_floor_is_dropped() {
        // R-214, R-215.
        let every = Some(BACKGROUND);
        let mut poller = Poller::new(Duration::from_secs(60));
        poller.watch(key("api"), list("api"));
        assert_eq!(poller.due(0, every).len(), 1, "the first read");
        assert_eq!(poller.next_due(1, every), Some(900));
        assert!(poller.prompt(&key("api"), 1), "a prompt is honoured");
        assert_eq!(poller.next_due(1, every), Some(1), "due at once");
        assert_eq!(poller.due(1, every).len(), 1);
        assert!(
            !poller.prompt(&key("api"), 60),
            "a second inside the minute is dropped"
        );
        assert_eq!(
            poller.next_due(60, every),
            Some(901),
            "the schedule is left as it was"
        );
        assert!(
            poller.prompt(&key("api"), 61),
            "a prompt a minute on is honoured"
        );
        assert_eq!(poller.due(61, every).len(), 1);
        assert!(
            !poller.prompt(&key("site"), 200),
            "a key not watched is no prompt"
        );
        assert!(poller.prompt(&key("api"), 200));
        assert!(
            poller.due(200, None).is_empty() && poller.next_due(200, None).is_none(),
            "nothing is read while hidden, a prompted watch included"
        );
    }
}
