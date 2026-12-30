// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The schedule** (V2.1, #8130, design §3.3, C23): when purlis reads its folders, as a pure
//! machine. It follows [`crate::forge::poll`]: nothing here sends anything or keeps a timer.
//! The sweeper asks [`Schedule::due`] when it wakes, and [`Schedule::next_due`] says when to
//! wake. Every time it reads is the `now` it is given, and every number is a [`Limits`] field.
//!
//! **Single flight** (D7.2). One run is out at a time. A trigger told meanwhile merges into the
//! one [`Pending`] that follows it: the scopes joined, a full sweep absorbing a targeted one,
//! and the first trigger kept. So exactly one follow-up runs after the run.
//!
//! **The rows built here** are phase 1's (design §13 V2): the project opening, who is open
//! being known and the startup resolution landing (each [`Trigger::ProjectOpened`], at once,
//! cache only), and the timer (every [`Limits::timer`], every folder, cache only while hidden),
//! which is the machine's only timer (D24.1). Until phase 3's B3 every other trigger is due at
//! once too; B3 gives the merge and the chat's close their settle and its cap.

use std::collections::BTreeMap;
use std::time::Duration;

use super::{Folder, Limits, Scope, Swept, Trigger};
use crate::finished::{Forges, Request, RequestCache};
use crate::forge::budget::Time;

/// **A moment the schedule reads**: milliseconds on the time seam's monotonic clock
/// ([`Time::monotonic`]), which never goes back, so a due is never moved by the wall clock
/// being set. Its number leaves it only as [`Timestamp::as_poll_secs`] (review2 D16), and is
/// waited for only through the seam it was read from ([`Timestamp::wait_on`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Timestamp(u64);

impl Timestamp {
    /// The clock's first moment: before any it reads.
    pub const ZERO: Timestamp = Timestamp(0);

    /// The moment `time`'s monotonic clock reads now.
    pub fn read(time: &dyn Time) -> Self {
        Self(time.monotonic())
    }

    /// Blocks until `time`'s monotonic clock reaches this moment: the sweeper's one wait, which
    /// a test on T1's `VirtualClock` ends by moving the clock.
    pub fn wait_on(self, time: &dyn Time) {
        time.wait_until(self.0);
    }

    /// [`Timestamp::wait_on`], or until `stopped` answers true when `time` is woken
    /// ([`Time::wait_until_or`]): whether this moment came, `false` for a stop. The sweeper's
    /// wait, which its release and a trigger told to it end.
    pub fn wait_on_or(self, time: &dyn Time, stopped: &dyn Fn() -> bool) -> bool {
        time.wait_until_or(self.0, stopped)
    }

    /// **The one conversion to [`crate::forge::poll::Poller::due`]'s `u64`**: whole seconds on
    /// the same monotonic clock. It is for `Poller::due` and `Poller::next_due` alone, which
    /// compare it only with itself; never for [`crate::forge::poll::interval`] or a budget's
    /// `Usage`, which read epoch seconds off the wall.
    pub fn as_poll_secs(self) -> u64 {
        self.0 / 1_000
    }

    /// The moment `by` later, at the clock's end at most.
    pub(crate) fn after(self, by: Duration) -> Self {
        Self(
            self.0
                .saturating_add(u64::try_from(by.as_millis()).unwrap_or(u64::MAX)),
        )
    }
}

/// **Whether a run may ask the forge** (design §3.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Freshness {
    /// It asks the forge where its RequestCache has no answer.
    Fresh,
    /// It answers only from the RequestCache, and sends no forge API request (D7.6, C51).
    CacheOnly,
}

/// **A run the schedule has made due**: which folders, what caused it, and whether it may ask
/// the forge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pending {
    pub scope: Scope,
    /// The first trigger that caused it, where several merged.
    pub trigger: Trigger,
    pub forge: Freshness,
    /// Every trigger merged into it, each once, in the order merged.
    causes: Vec<Trigger>,
}

impl Pending {
    /// A run of `scope` that `trigger` alone caused.
    pub fn new(scope: Scope, trigger: Trigger, forge: Freshness) -> Self {
        Self {
            scope,
            trigger,
            forge,
            causes: vec![trigger],
        }
    }

    /// **Whether the timer alone caused it** (R-624, D25.2): until phase 3's B5 the sweeper
    /// starts no run the timer alone caused, and still starts one another trigger is merged
    /// into, though the timer was due first.
    pub fn timer_only(&self) -> bool {
        self.causes.iter().all(|cause| *cause == Trigger::Timer)
    }

    /// The forges this run reads with: `cache`, and `ask` on a miss, where it is
    /// [`Freshness::Fresh`] ([`Forges::cached`], R-222), and only `cache` where it is
    /// [`Freshness::CacheOnly`] ([`Forges::cache_only`]).
    pub fn forges<'a>(
        &self,
        ask: &'a (dyn Fn(&str, &str, &str) -> Request + Sync),
        cache: &'a RequestCache,
    ) -> Forges<'a> {
        match self.forge {
            Freshness::Fresh => Forges::cached(ask, cache),
            Freshness::CacheOnly => Forges::cache_only(cache),
        }
    }
}

/// A [`Pending`] told and not yet taken, and when it is due.
#[derive(Debug, Clone)]
struct Queued {
    pending: Pending,
    at: Timestamp,
}

/// **The schedule of one project's sweeper** (design §3.3). Every [`Timestamp`] it is given is
/// read off the one [`Time`] the sweeper holds: two clocks' monotonic readings start from
/// different zeros, and cannot be compared.
#[derive(Debug)]
pub struct Schedule {
    limits: Limits,
    /// The project's workspaces: the timer's scope.
    workspaces: Vec<String>,
    /// Whether a window shows the project; the timer is cache only while it is hidden.
    shown: bool,
    /// The run told and not yet taken, merged from every trigger told since.
    queued: Option<Queued>,
    /// The scope of the run that is out, while one is.
    out: Option<Scope>,
    /// When the timer is next due; `None` from its due until a run of every folder ends.
    timer: Option<Timestamp>,
    /// **When a settled merge or close is due** (phase 3's B3): none before it.
    settling: Option<Timestamp>,
    /// **Each folder's own due** (phase 3's B3 and B4: a grace ending, a retry): none before
    /// them.
    dues: BTreeMap<Folder, Timestamp>,
    /// **Each folder's failed removals in a row** (phase 3's B4, design §3.9): none before it.
    #[expect(dead_code, reason = "phase 3's B4 counts and spaces failures here")]
    failures: BTreeMap<Folder, u8>,
}

impl Schedule {
    /// The schedule of a project of `workspaces`, started at `now`: nothing is told, and the
    /// timer is first due [`Limits::timer`] on. No window shows it until [`Schedule::shown`].
    pub fn new(limits: Limits, workspaces: Vec<String>, now: Timestamp) -> Self {
        let timer = Some(now.after(limits.timer));
        Self {
            limits,
            workspaces,
            shown: false,
            queued: None,
            out: None,
            timer,
            settling: None,
            dues: BTreeMap::new(),
            failures: BTreeMap::new(),
        }
    }

    /// Whether a window shows the project now.
    pub fn shown(&mut self, shown: bool) {
        self.shown = shown;
    }

    /// **A trigger**, for `scope`, at `now`: due at once, merged into whatever is already told.
    pub fn told(&mut self, trigger: Trigger, scope: Scope, now: Timestamp) {
        let forge = self.freshness(trigger);
        self.queue(Pending::new(scope, trigger, forge), now);
    }

    /// **The run due at `now`**, taken: `None` while a run is out, or where nothing is due.
    /// The timer, when its time has come, joins what is told.
    pub fn due(&mut self, now: Timestamp) -> Option<Pending> {
        if self.out.is_some() {
            return None;
        }
        if let Some(at) = self.timer.filter(|at| *at <= now) {
            // Not due again until a run of every folder ends ([`Schedule::ran`]).
            self.timer = None;
            let pending =
                Pending::new(self.every(), Trigger::Timer, self.freshness(Trigger::Timer));
            self.queue(pending, at);
        }
        if self.queued.as_ref().is_none_or(|queued| queued.at > now) {
            return None;
        }
        let pending = self.queued.take()?.pending;
        self.out = Some(pending.scope.clone());
        Some(pending)
    }

    /// **When to wake next**: the earliest due, `now` where it has passed, and `None` while a
    /// run is out, since its end ([`Schedule::ran`]) decides what follows.
    pub fn next_due(&self, now: Timestamp) -> Option<Timestamp> {
        if self.out.is_some() {
            return None;
        }
        let queued = self.queued.as_ref().map(|queued| queued.at);
        [queued, self.timer, self.settling]
            .into_iter()
            .flatten()
            .chain(self.dues.values().copied())
            .min()
            .map(|at| at.max(now))
    }

    /// **The run that was out has ended**, at `now`, with `outcome`. After a run of every folder
    /// of every workspace the timer is next due [`Limits::timer`] on; any narrower run leaves it
    /// where it was.
    pub fn ran(&mut self, outcome: &Swept, now: Timestamp) {
        // The outcome's failures are phase 3's B4's to count.
        let _ = outcome;
        let read_every = match self.out.take() {
            Some(Scope::Every { ws }) => self.workspaces.iter().all(|each| ws.contains(each)),
            _ => false,
        };
        if read_every {
            self.timer = Some(now.after(self.limits.timer));
        }
    }

    /// Every folder of the project.
    fn every(&self) -> Scope {
        Scope::Every {
            ws: self.workspaces.clone(),
        }
    }

    /// Whether a run `trigger` causes may ask the forge (design §3.3's table).
    fn freshness(&self, trigger: Trigger) -> Freshness {
        match trigger {
            Trigger::ProjectOpened | Trigger::SettingChanged | Trigger::DiskWait => {
                Freshness::CacheOnly
            }
            Trigger::Timer if !self.shown => Freshness::CacheOnly,
            Trigger::Timer
            | Trigger::PrMergeSeen(_)
            | Trigger::ChatClosed
            | Trigger::You
            | Trigger::Prune
            | Trigger::FirstSweep => Freshness::Fresh,
        }
    }

    /// `pending`, due `at`, merged into what is already told: the scopes joined, due at the
    /// earlier, the trigger of the one due first (the one told first, where both are), and
    /// every cause of both kept.
    ///
    /// **Cache only wins.** A merged run asks the forge only where every part of it would: the
    /// joined scope may be wider than any fresh part (a whole workspace), so one fresh trigger
    /// for a folder must not make the open sweep ask of every ahead branch (D6.10, C51). Phase
    /// 3's B3 gives the person's acts their own fresh reading.
    ///
    /// **Nor does a folder's fresh trigger widen a fresh sweep of every folder** (review of
    /// #8868): a merge told while a run is out, with the shown timer due, would otherwise ask
    /// `by_head` of every ahead branch whose answer the cache lacks. Joined, they run cache
    /// only, and the merge's folders, still due until a fresh run answers them, are handed on
    /// again at the repo's next read. The rule is any fresh `Folders` part's, not only a
    /// merge's: a `ChatClosed`, `You` or `Prune` on a folder folded into the shown timer's
    /// sweep runs cache only too, and is asked of at the timer's next fresh run, at most one
    /// interval later. The shown timer alone still asks of every ahead folder the cache lacks.
    fn queue(&mut self, pending: Pending, at: Timestamp) {
        self.queued = Some(match self.queued.take() {
            None => Queued { pending, at },
            Some(queued) => Queued {
                pending: Pending {
                    causes: {
                        let mut causes = queued.pending.causes;
                        for cause in pending.causes {
                            if !causes.contains(&cause) {
                                causes.push(cause);
                            }
                        }
                        causes
                    },
                    trigger: if at < queued.at {
                        pending.trigger
                    } else {
                        queued.pending.trigger
                    },
                    forge: if queued.pending.forge == Freshness::Fresh
                        && pending.forge == Freshness::Fresh
                        && !widens(&queued.pending.scope, &pending.scope)
                    {
                        Freshness::Fresh
                    } else {
                        Freshness::CacheOnly
                    },
                    scope: joined(queued.pending.scope, pending.scope),
                },
                at: queued.at.min(at),
            },
        });
    }
}

/// Whether joining `a` and `b` reads more folders than one of them names: a whole workspace
/// beside named folders.
fn widens(a: &Scope, b: &Scope) -> bool {
    matches!(
        (a, b),
        (Scope::Every { .. }, Scope::Folders(_)) | (Scope::Folders(_), Scope::Every { .. })
    )
}

/// **Two scopes as one**: every folder of each workspace either names in full, and each other
/// folder named once, in the order first named. A folder of a workspace read in full is
/// absorbed by it.
fn joined(a: Scope, b: Scope) -> Scope {
    match (a, b) {
        (Scope::Folders(mut a), Scope::Folders(b)) => {
            for folder in b {
                if !a.contains(&folder) {
                    a.push(folder);
                }
            }
            Scope::Folders(a)
        }
        (Scope::Every { mut ws }, other) | (other, Scope::Every { mut ws }) => {
            let named: Vec<String> = match other {
                Scope::Every { ws } => ws,
                Scope::Folders(folders) => folders.into_iter().map(|f| f.ws).collect(),
            };
            // A folder of a workspace not read in full widens the sweep to that workspace:
            // reading more is safe, and a scope cannot hold both.
            for each in named {
                if !ws.contains(&each) {
                    ws.push(each);
                }
            }
            Scope::Every { ws }
        }
    }
}
