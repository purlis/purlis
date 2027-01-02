// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The request budget per account (FI14, FW-4): every request a [`super::route::Resolver`]
//! resolves for a forge account is counted there, on either route, and a background request is
//! held back once the account's hour is spent. Only the resolver builds the native transport, so
//! nothing sends with a sign-in token unmetered. Nothing in the app drives a resolver or
//! [`super::poll`] yet: FW-7 (#735) does.
//!
//! # What counts
//!
//! A request is **counted** the way its forge counts it against the account's limit:
//!
//! - **GitHub** does not count a `304 Not Modified` to a request made with an `Authorization`
//!   header against the primary rate limit ("Best practices for using the REST API",
//!   docs.github.com). A conditional read that finds nothing new costs nothing there.
//! - **GitLab** counts every request. Its rate-limit pages (`user/gitlab_com/rate_limits`,
//!   `administration/settings/user_and_ip_rate_limits`) name API requests as what is throttled,
//!   and make no exception for a `304`, so a conditional read costs a request there too.
//!
//! [`Counting`] holds that rule per forge. A request that got no status (the CLI transport, a
//! timeout) is counted: charter cannot tell it went uncounted, so it assumes it did not.
//!
//! # The allowance, and the forge's own limit
//!
//! Two numbers, kept apart:
//!
//! - **charter's allowance**, [`HOURLY_ALLOWANCE`] counted requests an hour per account. It
//!   is charter's own share, a fifth of GitHub's 5,000-an-hour primary limit for a signed-in
//!   user, so the human's own tools keep the rest. Once it is spent a **background** request
//!   is held back until the hour turns ([`Meter::admit`]); a request a person is waiting on is
//!   never held back. A chat's or an MCP call is admitted as background ([`admission`]): only
//!   a person can be waiting.
//! - **the forge's limit**, read off each answer's rate-limit headers. Below [`FLOOR_PERCENT`]
//!   of it remaining, polling backs off ([`super::poll`]).
//!
//! # Where it is kept
//!
//! A [`Meter`] lives in the process that sends, and writes what it counted to the machine tier,
//! `<config>/forge-budget/<account>.json` ([`root`]), so `charter doctor` can show it and a
//! restart resumes the same hour. The file holds counts and the forge's last reading, never a
//! request, an answer or a credential. A chat cannot write it: the machine store is denied to a
//! chat's writes (`sandbox::Denied`, the human-powers class). A file that cannot be read or
//! written is an empty hour, never an error.

use crate::unknownkeys::Unknown;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

use super::backend::{Account, Caller, Principal, Priority};
use super::transport::{Call, NoAnswer, Reply, Transport};
use super::{Forge, ForgeError, Kind};

/// Counted requests an hour charter allows itself per account.
pub const HOURLY_ALLOWANCE: u32 = 1_000;

/// Below this percentage of the forge's limit remaining, polling backs off.
pub const FLOOR_PERCENT: u64 = 20;

/// The length of one budget window: an hour, in seconds.
pub const WINDOW: u64 = 3_600;

/// What time it is, in seconds since the epoch. A test gives a virtual clock ([`VirtualClock`]).
pub trait Clock: Send + Sync {
    fn now(&self) -> u64;
}

/// **The time seam**, in milliseconds (R-605): the wall clock, a monotonic clock, and a wait on
/// the monotonic one. A thread that waits for its next due waits through [`Time::wait_until`],
/// so a test on a [`VirtualClock`] wakes it by moving the clock, never by sleeping. Shared as
/// `Arc<dyn Time>`.
pub trait Time: Send + Sync {
    /// Milliseconds since the epoch.
    fn wall(&self) -> u64;
    /// Whole seconds since the epoch, as [`Time::wall`] has them.
    fn wall_seconds(&self) -> u64 {
        self.wall() / 1000
    }
    /// Milliseconds on a clock that never goes back, from a start of the clock's own.
    fn monotonic(&self) -> u64;
    /// Blocks until [`Time::monotonic`] has reached `at`. Nothing else ends the wait: a thread
    /// that must stop sooner waits through [`Time::wait_until_or`].
    fn wait_until(&self, at: u64);
    /// **[`Time::wait_until`], or until stopped**: blocks until [`Time::monotonic`] has reached
    /// `at`, or `stopped` answers true. `stopped` is asked when the wait begins and after each
    /// [`Time::wake`] on this clock, so a wake that finds it false waits on; a clock may ask it
    /// more often (the system clock asks at each pass of its wait), so it must be cheap and
    /// change nothing. Answers whether the time came: `false` for a stop.
    fn wait_until_or(&self, at: u64, stopped: &dyn Fn() -> bool) -> bool;
    /// Has every [`Time::wait_until_or`] on this clock ask its `stopped` again: called after
    /// what `stopped` reads has changed, as a stop or a new due.
    fn wake(&self);
}

/// The system's clock. Its readings and its waits are the only real time the effort reads:
/// `SystemTime::now` for the wall, `Instant::now` for the monotonic clock, and a condition
/// variable's `wait_timeout` to wait. (The test clock's [`VirtualClock::until_waiting`] also
/// times itself, only to fail a test that hangs.)
#[derive(Debug)]
pub struct SystemClock {
    /// When it was built: the monotonic clock's zero.
    started: std::time::Instant,
    /// What [`Time::wait_until`] waits on, for the time left.
    waiting: (Mutex<()>, std::sync::Condvar),
}

impl SystemClock {
    pub fn new() -> SystemClock {
        SystemClock {
            started: std::time::Instant::now(),
            waiting: (Mutex::new(()), std::sync::Condvar::new()),
        }
    }
}

impl Default for SystemClock {
    fn default() -> SystemClock {
        SystemClock::new()
    }
}

impl Clock for SystemClock {
    fn now(&self) -> u64 {
        self.wall() / 1_000
    }
}

impl Time for SystemClock {
    fn wall(&self) -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
            .unwrap_or_default()
    }

    fn monotonic(&self) -> u64 {
        u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    fn wait_until(&self, at: u64) {
        self.wait_until_or(at, &|| false);
    }

    fn wait_until_or(&self, at: u64, stopped: &dyn Fn() -> bool) -> bool {
        let (lock, woken) = &self.waiting;
        let mut guard = lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        loop {
            let left = at.saturating_sub(self.monotonic());
            if left == 0 {
                return true;
            }
            // Asked under the lock `wake` takes, so a wake between this and the wait is heard.
            if stopped() {
                return false;
            }
            guard = woken
                .wait_timeout(guard, std::time::Duration::from_millis(left))
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .0;
        }
    }

    fn wake(&self) {
        let (lock, woken) = &self.waiting;
        let _held = lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        woken.notify_all();
    }
}

/// **The test clock** (R-605): `purlis_core::forge::budget::VirtualClock`, the one every timed
/// test of core and the app crate runs on. Its two readings move only when the test moves them
/// ([`VirtualClock::advance`] both, [`VirtualClock::set_wall`] and
/// [`VirtualClock::set_monotonic`] one each, so a test can make them disagree), and a thread
/// waiting through [`Time::wait_until`] wakes when they pass its time, never before.
/// [`VirtualClock::until_waiting`] holds the test until a thread has reached its wait, so no
/// test sleeps to let it get there, and fails the test if none does within `HUNG_AFTER`. As a
/// [`Clock`] it reads the wall in seconds.
///
/// Behind `e2e-clock`, which `test-support` implies: no release build has it.
#[cfg(any(test, feature = "e2e-clock"))]
#[derive(Debug, Default)]
pub struct VirtualClock {
    readings: Mutex<Readings>,
    /// Notified when a reading moves, and when a wait begins.
    moved: std::sync::Condvar,
}

/// How long [`VirtualClock::until_waiting`] blocks, in real time, before it calls the test hung.
///
/// Real time, because the virtual clock stands still while the test waits. It decides only when
/// a hung test fails, never what a passing one sees. Three minutes, because it must sit between
/// two limits of `.config/nextest.toml`: an ordinary test takes under a minute there, so a slow
/// machine has three times that before it is called hung, and nextest ends a test after five,
/// saying nothing of what it waited for.
#[cfg(any(test, feature = "e2e-clock"))]
const HUNG_AFTER: std::time::Duration = std::time::Duration::from_secs(180);

#[cfg(any(test, feature = "e2e-clock"))]
#[derive(Debug, Default)]
struct Readings {
    wall: u64,
    monotonic: u64,
    waits_begun: usize,
    /// How many times [`Time::wake`] was called.
    wakes: usize,
    /// The real time [`VirtualClock::until_waiting`] has blocked since the test last moved a
    /// reading.
    blocked: std::time::Duration,
    /// Whether that ran out: every wait on this clock then ends in a panic.
    hung: bool,
    /// The time each wait under way waits for.
    waiting: Vec<u64>,
}

#[cfg(any(test, feature = "e2e-clock"))]
impl VirtualClock {
    /// A clock reading `wall` milliseconds since the epoch and `monotonic` on its monotonic
    /// clock.
    pub fn new(wall: u64, monotonic: u64) -> VirtualClock {
        VirtualClock {
            readings: Mutex::new(Readings {
                wall,
                monotonic,
                waits_begun: 0,
                wakes: 0,
                blocked: std::time::Duration::ZERO,
                hung: false,
                waiting: Vec::new(),
            }),
            moved: std::sync::Condvar::new(),
        }
    }

    fn readings(&self) -> std::sync::MutexGuard<'_, Readings> {
        self.readings
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn changing(&self, change: impl FnOnce(&mut Readings)) {
        change(&mut self.readings());
        self.moved.notify_all();
    }

    /// Moves a reading, which gives [`VirtualClock::until_waiting`] its whole bound again.
    fn moving(&self, change: impl FnOnce(&mut Readings)) {
        self.changing(|r| {
            change(r);
            r.blocked = std::time::Duration::ZERO;
        });
    }

    /// Moves both readings `ms` forward.
    pub fn advance(&self, ms: u64) {
        self.moving(|r| {
            r.wall = r.wall.saturating_add(ms);
            r.monotonic = r.monotonic.saturating_add(ms);
        });
    }

    /// Sets the wall clock alone.
    pub fn set_wall(&self, ms: u64) {
        self.moving(|r| r.wall = ms);
    }

    /// Sets the monotonic clock alone. It may set it back, which a real monotonic clock never
    /// does: only a test of what code makes of that should.
    pub fn set_monotonic(&self, ms: u64) {
        self.moving(|r| r.monotonic = ms);
    }

    /// How many waits ([`Time::wait_until`]) have begun on this clock: a call whose time had
    /// already come returns at once and begins none.
    pub fn waits_begun(&self) -> usize {
        self.readings().waits_begun
    }

    /// The time each wait under way on this clock waits for, in the order they began: for a
    /// test that a thread waits for its next due and no earlier.
    pub fn waiting_for(&self) -> Vec<u64> {
        self.readings().waiting.clone()
    }

    /// Blocks until `n` waits have begun on this clock.
    ///
    /// # Panics
    ///
    /// When it has blocked for `HUNG_AFTER` since the test last moved the clock, all its calls
    /// together, so a loop over it is bounded too. It says what it waited for and which waits
    /// are under way, and ends those in a panic as well: a `thread::scope` joins its threads
    /// before it passes a panic on, so one left waiting here would hang the test after all.
    #[track_caller]
    pub fn until_waiting(&self, n: usize) {
        self.until_waiting_at_most(n, HUNG_AFTER);
    }

    #[track_caller]
    fn until_waiting_at_most(&self, n: usize, at_most: std::time::Duration) {
        let mut readings = self.readings();
        while readings.waits_begun < n {
            let left = at_most.saturating_sub(readings.blocked);
            if left.is_zero() {
                readings.hung = true;
                let said = format!(
                    "waited {at_most:?} of real time for wait {n} to begin on the virtual clock, \
                     and {} had; the waits under way are until {:?} ms, and its monotonic \
                     clock reads {} ms",
                    readings.waits_begun, readings.waiting, readings.monotonic
                );
                drop(readings);
                self.moved.notify_all();
                panic!("{said}");
            }
            let from = std::time::Instant::now();
            readings = self
                .moved
                .wait_timeout(readings, left)
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .0;
            readings.blocked += from.elapsed();
        }
    }
}

#[cfg(any(test, feature = "e2e-clock"))]
impl Time for VirtualClock {
    fn wall(&self) -> u64 {
        self.readings().wall
    }

    fn monotonic(&self) -> u64 {
        self.readings().monotonic
    }

    fn wait_until(&self, at: u64) {
        self.wait_until_or(at, &|| false);
    }

    fn wait_until_or(&self, at: u64, stopped: &dyn Fn() -> bool) -> bool {
        let mut readings = self.readings();
        if readings.monotonic >= at {
            return true;
        }
        if stopped() {
            return false;
        }
        readings.waits_begun += 1;
        readings.waiting.push(at);
        let mut asked = readings.wakes;
        self.moved.notify_all();
        let mut came = true;
        while readings.monotonic < at {
            if readings.hung {
                drop(readings);
                panic!("a wait until {at} ms was given up: the test on this virtual clock hung");
            }
            // Asked again only for a wake, never for a move of the clock alone.
            if readings.wakes != asked {
                asked = readings.wakes;
                if stopped() {
                    came = false;
                    break;
                }
            }
            readings = self
                .moved
                .wait(readings)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
        }
        if let Some(this) = readings.waiting.iter().position(|&waits| waits == at) {
            readings.waiting.remove(this);
        }
        came
    }

    fn wake(&self) {
        self.changing(|r| r.wakes = r.wakes.wrapping_add(1));
    }
}

#[cfg(any(test, feature = "e2e-clock"))]
impl Clock for VirtualClock {
    fn now(&self) -> u64 {
        self.wall() / 1_000
    }
}

/// **The build probe of `e2e-clock`** (R-605, D25.6), compiled in every build that has the
/// feature: the built app's `e2e` build turns it on, so it must carry the clock and none of what
/// else `test-support` gates. Built with `e2e-clock` alone (CI's `lint` job does, and
/// `tests/it/the_e2e_clock_feature_carries_only_the_clock.rs` checks that it still does), the
/// clock is named, and each of the policy stand-in, the token hook and the widened artifact gate
/// fails the build if it is there: a name two glob imports both give is ambiguous where it is
/// used, so the stand-in's `absent` twin compiles only while the real one is missing. Built with
/// `test-support`, all four are named.
#[cfg(feature = "e2e-clock")]
mod e2e_clock_probe {
    const _CLOCK: fn(u64, u64) -> super::VirtualClock = super::VirtualClock::new;

    /// The twins: used only where the real item is missing, which is the point.
    #[cfg(not(feature = "test-support"))]
    #[allow(dead_code)]
    mod absent {
        pub fn answered_on_this_thread() {}
        pub fn keep_for_a_test() {}
    }

    #[cfg(not(feature = "test-support"))]
    mod no_policy_stand_in {
        #[allow(unused_imports)]
        use super::absent::*;
        #[allow(unused_imports)]
        use crate::enforcement::*;
        const _ABSENT: fn() = answered_on_this_thread;
    }

    #[cfg(not(feature = "test-support"))]
    mod no_token_hook {
        #[allow(unused_imports)]
        use super::absent::*;
        #[allow(unused_imports)]
        use crate::forge::apptoken::*;
        const _ABSENT: fn() = keep_for_a_test;
    }

    // A unit-test build widens the gate too (`WIDENED` holds `cfg(test)`), so the check is the
    // library's alone: `cargo test -p purlis-core --features e2e-clock` still builds.
    #[cfg(all(not(test), not(feature = "test-support")))]
    const _: () = assert!(
        !crate::artifact::approval::WIDENED,
        "e2e-clock widens the artifact gate"
    );

    #[cfg(all(feature = "test-support", not(test)))]
    const _STAND_IN: fn(Option<crate::enforcement::Resolved>) =
        crate::enforcement::answered_on_this_thread;

    #[cfg(all(feature = "test-support", not(test)))]
    const _TOKEN_HOOK: fn(&std::path::Path, u32, &str) = crate::forge::apptoken::keep_for_a_test;

    #[cfg(all(feature = "test-support", unix))]
    const _: () = assert!(crate::artifact::approval::WIDENED);
}

/// How a forge counts a request against an account's limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Counting {
    /// A `304 Not Modified` is not counted: GitHub.
    NotModifiedIsFree,
    /// Every request counts: GitLab.
    EveryRequest,
}

impl Counting {
    pub fn of(kind: Kind) -> Counting {
        match kind {
            Kind::GitHub => Counting::NotModifiedIsFree,
            Kind::GitLab => Counting::EveryRequest,
        }
    }
}

/// The forge's own limit, as its last answer stated it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForgeLimit {
    pub limit: u64,
    pub remaining: u64,
    /// When it resets, in seconds since the epoch, when the forge said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reset: Option<u64>,
    /// The keys a newer build put here ([`Unknown`]).
    #[serde(flatten)]
    pub rest: Unknown,
}

impl ForgeLimit {
    /// Read off an answer's headers: GitHub's `x-ratelimit-*`, GitLab's `ratelimit-*`. The
    /// limit's name is GitHub's `x-ratelimit-resource` (`core`, `graphql`, ...) or GitLab's
    /// `ratelimit-name`, else `api`.
    fn of(reply: &Reply) -> Option<(String, ForgeLimit)> {
        let header = |name: &str| {
            reply
                .header(&format!("x-ratelimit-{name}"))
                .or_else(|| reply.header(&format!("ratelimit-{name}")))
        };
        let number = |name: &str| header(name).and_then(|v| v.trim().parse::<u64>().ok());
        let limit = number("limit")?;
        let remaining = number("remaining")?;
        let name = header("resource")
            .or_else(|| header("name"))
            .unwrap_or("api")
            .to_string();
        Some((
            name,
            ForgeLimit {
                limit,
                remaining,
                reset: number("reset"),
                rest: Default::default(),
            },
        ))
    }

    /// Whether less than [`FLOOR_PERCENT`] of the limit remains, as of `now`. A reading whose
    /// reset has passed says nothing any more.
    pub fn below_floor(&self, now: u64) -> bool {
        if self.reset.is_some_and(|reset| reset <= now) {
            return false;
        }
        // Wide enough that no forge-supplied number can overflow it.
        self.limit > 0
            && u128::from(self.remaining) * 100 < u128::from(self.limit) * u128::from(FLOOR_PERCENT)
    }
}

/// One account's hour: what charter sent as it, what the forge counted, and the forge's
/// last word on its own limit.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Usage {
    /// The account, `<kind> <login>@<host>`, as the row names it.
    pub account: String,
    /// When this hour began, in seconds since the epoch.
    pub since: u64,
    /// Every request sent.
    pub sent: u32,
    /// The requests the forge counts against the account ([`Counting`]).
    pub counted: u32,
    /// Conditional requests the forge answered `304 Not Modified`.
    pub not_modified: u32,
    /// Background requests held back because the hour was spent.
    pub held_back: u32,
    /// The forge's limits by name, as last read.
    #[serde(default)]
    pub forge: BTreeMap<String, ForgeLimit>,
    /// The keys a newer build put here ([`Unknown`]).
    #[serde(flatten)]
    pub rest: Unknown,
}

impl Usage {
    /// Whether charter's allowance for this hour is spent.
    pub fn spent(&self) -> bool {
        self.counted >= HOURLY_ALLOWANCE
    }

    /// Whether any of the forge's limits is below the floor, as of `now`.
    pub fn below_floor(&self, now: u64) -> bool {
        self.forge.values().any(|l| l.below_floor(now))
    }

    /// When the hour turns.
    pub fn turns_at(&self) -> u64 {
        self.since.saturating_add(WINDOW)
    }

    /// The hour as of `now`: a fresh one when it has turned. The forge's readings stay.
    fn rolled(mut self, now: u64) -> Usage {
        if now >= self.turns_at() || self.since > now {
            self = Usage {
                account: self.account,
                since: now,
                forge: self.forge,
                rest: self.rest,
                ..Usage::default()
            };
        }
        self
    }

    /// The sentence `charter doctor` shows for it.
    pub fn said(&self) -> String {
        let mut said = format!(
            "{}: {} of {} counted requests this hour ({} sent, {} answered 304 Not Modified",
            self.account, self.counted, HOURLY_ALLOWANCE, self.sent, self.not_modified
        );
        if self.held_back > 0 {
            said.push_str(&format!(", {} background held back", self.held_back));
        }
        said.push(')');
        let limits: Vec<String> = self
            .forge
            .iter()
            .map(|(name, l)| format!("{name} {} of {} left", l.remaining, l.limit))
            .collect();
        if limits.is_empty() {
            said.push_str("; the forge has stated no limit");
        } else {
            said.push_str(&format!("; the forge says {}", limits.join(", ")));
        }
        said
    }
}

/// The priority `caller` is admitted at. **Only a person can be waiting**: a chat's or an MCP
/// call is admitted as background whatever priority it carries, so an agent that loops on an
/// account's calls is held back once the hour is spent, and cannot starve the person's own
/// refreshes while it is never held itself.
pub fn admission(caller: &Caller) -> Priority {
    match (caller.principal(), caller.is_a_chat()) {
        (Principal::Human, false) => caller.priority(),
        _ => Priority::Background,
    }
}

/// Where every account's budget file lives under the machine store `config_root`.
pub fn root(config_root: &Path) -> PathBuf {
    crate::machine::dir(config_root).join("forge-budget")
}

/// Every account's hour kept under `config_root`, as of `now`, by account name. An unreadable
/// file is skipped.
pub fn kept(config_root: &Path, now: u64) -> Vec<Usage> {
    let Ok(entries) = std::fs::read_dir(root(config_root)) else {
        return Vec::new();
    };
    let mut all: Vec<Usage> = entries
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| std::fs::read_to_string(e.path()).ok())
        .filter_map(|text| serde_json::from_str::<Usage>(&text).ok())
        .map(|usage| usage.rolled(now))
        .collect();
    all.sort_by(|a, b| a.account.cmp(&b.account));
    all
}

/// The name a [`Usage`] gives `account`.
fn named(account: &Account) -> String {
    format!("{} {}@{}", account.kind.word(), account.login, account.host)
}

/// One account's meter: counts what is sent as it, and holds back a background request once
/// its hour is spent.
pub struct Meter {
    counting: Counting,
    clock: Arc<dyn Clock>,
    file: Option<PathBuf>,
    usage: Mutex<Usage>,
}

impl Meter {
    /// A meter for `account` kept in memory only.
    pub fn new(account: &Account, clock: Arc<dyn Clock>) -> Meter {
        let now = clock.now();
        Meter {
            counting: Counting::of(account.kind),
            usage: Mutex::new(Usage {
                account: named(account),
                since: now,
                ..Usage::default()
            }),
            clock,
            file: None,
        }
    }

    /// A meter for `account` kept in the machine tier under `config_root`: it reads the hour
    /// its file holds before each change and writes it after, so every process sending as the
    /// account shares one count. A change takes a lock of its own for its read and its
    /// write (#1164), as the machine store's own update does, so two processes counting at the
    /// same instant both count.
    pub fn kept_in(config_root: &Path, account: &Account, clock: Arc<dyn Clock>) -> Meter {
        let mut meter = Meter::new(account, clock);
        meter.file = Some(root(config_root).join(format!("{}.json", account.key())));
        meter
    }

    /// What the file holds, for this meter's account, when it holds anything readable.
    fn read_kept(&self, account: &str) -> Option<Usage> {
        let text = std::fs::read_to_string(self.file.as_ref()?).ok()?;
        let usage = serde_json::from_str::<Usage>(&text).ok()?;
        Some(Usage {
            account: account.to_string(),
            ..usage
        })
    }

    /// The hour as of now.
    pub fn usage(&self) -> Usage {
        let now = self.clock.now();
        self.change(|u| u.clone(), now, false)
    }

    /// Whether a request of `priority` may be sent now. A background request is held back,
    /// and counted as such, once the hour is spent; a foreground one never is.
    pub fn admit(&self, priority: Priority) -> Result<(), NoAnswer> {
        let now = self.clock.now();
        let held = self.change(
            |u| {
                let held = priority == Priority::Background && u.spent();
                if held {
                    u.held_back = u.held_back.saturating_add(1);
                }
                held.then(|| (u.account.clone(), u.turns_at()))
            },
            now,
            true,
        );
        match held {
            None => Ok(()),
            Some((account, turns_at)) => Err(NoAnswer::HeldBack {
                said: format!(
                    "purlis's request budget for {account} is spent for this hour \
                     ({HOURLY_ALLOWANCE} counted requests), so a background refresh waits \
                     until it turns"
                ),
                reset: Some(turns_at),
            }),
        }
    }

    /// Count one request that was sent and answered `reply`, or got no status at all (`None`).
    pub fn record(&self, reply: Option<&Reply>) {
        let now = self.clock.now();
        let counting = self.counting;
        self.change(
            |u| {
                u.sent = u.sent.saturating_add(1);
                let not_modified = reply.is_some_and(|r| r.status == Some(304));
                if not_modified {
                    u.not_modified = u.not_modified.saturating_add(1);
                }
                if !(not_modified && counting == Counting::NotModifiedIsFree) {
                    u.counted = u.counted.saturating_add(1);
                }
                if let Some((name, mut limit)) = reply.and_then(ForgeLimit::of) {
                    if let Some(was) = u.forge.remove(&name) {
                        limit.rest = was.rest;
                    }
                    u.forge.insert(name, limit);
                }
            },
            now,
            true,
        )
    }

    /// The lock on this meter's kept file, with purlis's other locks, or `None` for a meter
    /// kept in memory. Best effort, as [`crate::machine::update`]'s: a lock that cannot be
    /// taken loses at most the count it was there to keep.
    fn lock(&self) -> Option<crate::machine::Lock> {
        let file = self.file.as_ref()?;
        // `<config>/<store folder>/forge-budget/<account>.json`.
        let config_root = file.parent()?.parent()?.parent()?;
        Some(crate::machine::Lock::named(
            config_root,
            &lock_name(file.file_name()?.to_str()?),
        ))
    }

    /// Apply `f` to the hour as of `now`, and keep the result when `write`.
    fn change<T>(&self, f: impl FnOnce(&mut Usage) -> T, now: u64, write: bool) -> T {
        let mut usage = self.usage.lock().unwrap_or_else(|e| e.into_inner());
        // Held across the read AND the write: each rewrites the whole hour, so two changes
        // interleaving would drop one. Only a change that writes takes it.
        let _held = write.then(|| self.lock()).flatten();
        // A kept hour is read again first: every process that sends as the account, and the
        // window and a `charter` command among them, spends the one count (ADR 0070 §6).
        if let Some(kept) = self.read_kept(&usage.account) {
            *usage = kept;
        }
        *usage = std::mem::take(&mut *usage).rolled(now);
        let out = f(&mut usage);
        if write
            && let Some(file) = &self.file
            && let Ok(text) = serde_json::to_string(&*usage)
            && let Some(dir) = file.parent()
        {
            let _ = super::etag::write_private(dir, file, text.as_bytes());
        }
        out
    }
}

/// A transport whose every request is admitted and counted by one account's [`Meter`]: what
/// [`super::route::Resolver`] hands out for any call it resolves for an account, on either route.
pub struct Metered {
    inner: Arc<dyn Transport>,
    meter: Arc<Meter>,
    priority: Priority,
}

impl Metered {
    pub fn new(inner: Arc<dyn Transport>, meter: Arc<Meter>, priority: Priority) -> Metered {
        Metered {
            inner,
            meter,
            priority,
        }
    }
}

impl Transport for Metered {
    fn send(&self, forge: &Forge, call: &Call) -> Result<Reply, NoAnswer> {
        self.meter.admit(self.priority)?;
        let answer = self.inner.send(forge, call);
        match &answer {
            Ok(reply) => self.meter.record(Some(reply)),
            // It may have reached the forge, so it is counted.
            Err(NoAnswer::Timeout(_)) => self.meter.record(None),
            // It was never sent.
            Err(
                NoAnswer::Missing(_)
                | NoAnswer::Unsent(_)
                | NoAnswer::Refused(_)
                | NoAnswer::HeldBack { .. },
            ) => {}
        }
        answer
    }

    fn check_auth(&self, forge: &Forge) -> Result<(), ForgeError> {
        // The native transport asks the forge who it is; the CLI asks its own login. Either
        // way charter cannot see the status, so it is counted as one request.
        let checked = self.inner.check_auth(forge);
        self.meter.record(None);
        checked
    }
}

/// The name of the lock of the meter kept in the file `kept`. One too long for a file name goes by
/// its digest, since a lock that cannot be made is a count not kept.
fn lock_name(kept: &str) -> String {
    use sha2::Digest as _;
    /// The longest file name a disk commonly takes, in bytes.
    const MOST: usize = 255;
    let name = format!("forge-budget-{kept}.lock");
    if name.len() <= MOST {
        return name;
    }
    let digest: String = sha2::Sha256::digest(kept.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    format!("forge-budget-{digest}.lock")
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_lock_name_always_fits_a_file_name_and_long_ones_stay_apart() {
        assert_eq!(super::lock_name("me.json"), "forge-budget-me.json.lock");
        let (one, other) = ("a".repeat(300), "b".repeat(300));
        assert!(super::lock_name(&one).len() <= 255);
        assert_ne!(super::lock_name(&one), super::lock_name(&other));
    }

    use super::*;

    /// The shared test clock at second `now`.
    fn at(now: u64) -> Arc<VirtualClock> {
        Arc::new(VirtualClock::new(now * 1_000, 0))
    }

    #[test]
    fn the_shared_clock_moves_only_when_told() {
        let clock = VirtualClock::new(1_000_000, 0);
        let first = (clock.wall(), clock.monotonic());
        // Work between two readings moves neither.
        let _ = (0..10_000).map(|n: u64| n.wrapping_mul(n)).sum::<u64>();
        std::thread::yield_now();
        assert_eq!((clock.wall(), clock.monotonic()), first);
        assert_eq!(first, (1_000_000, 0));
        clock.advance(250);
        assert_eq!((clock.wall(), clock.monotonic()), (1_000_250, 250));
        clock.set_wall(5_000_000);
        assert_eq!((clock.wall(), clock.monotonic()), (5_000_000, 250));
        clock.set_monotonic(9_000);
        assert_eq!((clock.wall(), clock.monotonic()), (5_000_000, 9_000));
        assert_eq!(Clock::now(&clock), 5_000);
        // A wait whose time has come returns at once, and begins none.
        clock.wait_until(9_000);
        assert_eq!(clock.waits_begun(), 0);
    }

    #[test]
    fn a_waiting_thread_wakes_once_when_the_clock_passes_its_time() {
        let clock = Arc::new(VirtualClock::new(1_000_000, 0));
        let (woke, heard) = std::sync::mpsc::channel();
        let waiter = {
            let clock = Arc::clone(&clock);
            std::thread::spawn(move || {
                clock.wait_until(60_000);
                woke.send(clock.monotonic()).expect("the test listens");
            })
        };
        clock.until_waiting(1);
        for _ in 0..239 {
            clock.advance(250);
        }
        assert_eq!(clock.monotonic(), 59_750);
        assert_eq!(heard.try_recv(), Err(std::sync::mpsc::TryRecvError::Empty));
        assert_eq!(clock.waits_begun(), 1);
        clock.advance(250);
        assert_eq!(heard.recv(), Ok(60_000));
        waiter.join().expect("the waiter");
        for _ in 0..10 {
            clock.advance(250);
        }
        assert!(heard.try_recv().is_err(), "it woke once");
        assert_eq!(clock.waits_begun(), 1);
    }

    #[test]
    fn the_system_clock_waits_until_its_monotonic_time_has_come() {
        let clock = SystemClock::new();
        let at = clock.monotonic() + 20;
        clock.wait_until(at);
        assert!(clock.monotonic() >= at);
        // Milliseconds since the epoch: past 2001 read in milliseconds, which seconds never are.
        assert!(clock.wall() > 1_000_000_000_000, "{}", clock.wall());
    }

    /// A thread waiting on `clock` until `at` or until `stop` is set, which sends what the wait
    /// answered and the monotonic reading it ended at.
    fn waiting_until_or(
        clock: &Arc<VirtualClock>,
        at: u64,
        stop: &Arc<std::sync::atomic::AtomicBool>,
    ) -> (
        std::thread::JoinHandle<()>,
        std::sync::mpsc::Receiver<(bool, u64)>,
    ) {
        let (ended, heard) = std::sync::mpsc::channel();
        let (clock, stop) = (Arc::clone(clock), Arc::clone(stop));
        let waiter = std::thread::spawn(move || {
            let came = clock.wait_until_or(at, &|| stop.load(std::sync::atomic::Ordering::SeqCst));
            ended
                .send((came, clock.monotonic()))
                .expect("the test listens");
        });
        (waiter, heard)
    }

    #[test]
    fn a_stop_ends_a_wait_before_its_time() {
        let clock = Arc::new(VirtualClock::new(1_000_000, 0));
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (waiter, heard) = waiting_until_or(&clock, 60_000, &stop);
        clock.until_waiting(1);
        clock.advance(1_000);
        stop.store(true, std::sync::atomic::Ordering::SeqCst);
        clock.wake();
        // Stopped, not timed: its time had not come.
        assert_eq!(heard.recv(), Ok((false, 1_000)));
        waiter.join().expect("the waiter");
    }

    #[test]
    fn a_wake_with_no_stop_does_not_end_a_wait_early() {
        let clock = Arc::new(VirtualClock::new(1_000_000, 0));
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (waiter, heard) = waiting_until_or(&clock, 60_000, &stop);
        clock.until_waiting(1);
        assert_eq!(clock.waiting_for(), [60_000]);
        clock.wake();
        clock.advance(59_999);
        clock.wake();
        assert_eq!(heard.try_recv(), Err(std::sync::mpsc::TryRecvError::Empty));
        clock.advance(1);
        // Ended by its time: had a wake ended it, it would have read an earlier time.
        assert_eq!(heard.recv(), Ok((true, 60_000)));
        waiter.join().expect("the waiter");
        assert_eq!(clock.waits_begun(), 1, "one wait, however often woken");
        assert!(clock.waiting_for().is_empty(), "the wait is over");
    }

    /// What `work` panicked with.
    fn said_by(work: impl FnOnce()) -> String {
        let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work))
            .expect_err("the wait ran out");
        *panic.downcast::<String>().expect("a message")
    }

    #[test]
    fn a_wait_that_never_begins_fails_the_test_and_says_what_it_waited_for() {
        let clock = VirtualClock::new(1_000_000, 0);
        clock.advance(250);
        let at_most = std::time::Duration::from_millis(50);
        // In a scope, which ends only once its threads have: the one still waiting on the clock
        // is let go of too, or the failure would hang there and never be heard.
        let said = said_by(|| {
            std::thread::scope(|scope| {
                scope.spawn(|| clock.wait_until(60_000));
                clock.until_waiting(1);
                clock.until_waiting_at_most(2, at_most);
            });
        });
        assert_eq!(
            said,
            "waited 50ms of real time for wait 2 to begin on the virtual clock, and 1 had; \
             the waits under way are until [60000] ms, and its monotonic clock reads 250 ms"
        );
    }

    #[test]
    fn a_loop_of_waits_has_one_bound_until_the_test_moves_the_clock() {
        let clock = VirtualClock::new(1_000_000, 0);
        let at_most = std::time::Duration::from_millis(50);
        // What a loop's earlier turns blocked for counts against its next one.
        clock.readings().blocked = at_most;
        let said = said_by(|| clock.until_waiting_at_most(1, at_most));
        assert!(said.contains("for wait 1 to begin"), "{said}");

        for moves in [
            (|clock| clock.advance(1)) as fn(&VirtualClock),
            |clock| clock.set_wall(5),
            |clock| clock.set_monotonic(5),
        ] {
            let clock = VirtualClock::new(0, 0);
            clock.readings().blocked = at_most;
            clock.wake();
            assert_eq!(clock.readings().blocked, at_most, "a wake moves no reading");
            moves(&clock);
            assert_eq!(clock.readings().blocked, std::time::Duration::ZERO);
        }
    }

    #[test]
    fn a_wait_already_stopped_or_already_due_returns_at_once() {
        let clock = VirtualClock::new(0, 5_000);
        assert!(clock.wait_until_or(5_000, &|| true), "its time came first");
        assert!(!clock.wait_until_or(9_000, &|| true));
        assert_eq!(clock.waits_begun(), 0);
        let real = SystemClock::new();
        assert!(!real.wait_until_or(real.monotonic() + 60_000, &|| true));
    }

    #[test]
    fn the_system_clock_s_wait_is_ended_by_a_stop_and_a_wake() {
        let clock = Arc::new(SystemClock::new());
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (ended, heard) = std::sync::mpsc::channel();
        let waiter = {
            let (clock, stop) = (Arc::clone(&clock), Arc::clone(&stop));
            std::thread::spawn(move || {
                let at = clock.monotonic() + 600_000;
                let came =
                    clock.wait_until_or(at, &|| stop.load(std::sync::atomic::Ordering::SeqCst));
                ended.send(came).expect("the test listens");
            })
        };
        stop.store(true, std::sync::atomic::Ordering::SeqCst);
        clock.wake();
        // Ten minutes away, so only the stop ends it inside the test's run.
        assert_eq!(heard.recv(), Ok(false));
        waiter.join().expect("the waiter");
    }

    fn account(kind: Kind) -> Account {
        Account {
            kind,
            host: "example.com".into(),
            login: "octocat".into(),
        }
    }

    fn reply(status: u16, headers: &[(&str, &str)]) -> Reply {
        Reply {
            code: 0,
            out: String::new(),
            err: String::new(),
            status: Some(status),
            headers: headers
                .iter()
                .map(|(n, v)| (n.to_string(), v.to_string()))
                .collect(),
        }
    }

    #[test]
    fn github_does_not_count_a_304_and_gitlab_does() {
        for (kind, counted) in [(Kind::GitHub, 1), (Kind::GitLab, 2)] {
            let meter = Meter::new(&account(kind), at(1_000));
            meter.record(Some(&reply(200, &[])));
            meter.record(Some(&reply(304, &[])));
            let usage = meter.usage();
            assert_eq!(
                (usage.sent, usage.counted, usage.not_modified),
                (2, counted, 1),
                "{kind:?}"
            );
        }
    }

    #[test]
    fn only_a_person_is_admitted_in_the_foreground() {
        assert_eq!(admission(&Caller::window()), Priority::Foreground);
        assert_eq!(admission(&Caller::command()), Priority::Foreground);
        assert_eq!(
            admission(&Caller::window().background()),
            Priority::Background
        );
        assert_eq!(admission(&Caller::trigger()), Priority::Background);
        // A chat and an MCP call carry the foreground priority, and are admitted as background.
        for chat in [Caller::chat("c1"), Caller::mcp("c1")] {
            assert_eq!(chat.priority(), Priority::Foreground);
            assert_eq!(admission(&chat), Priority::Background);
        }
    }

    #[test]
    fn numbers_a_forge_or_a_file_states_cannot_overflow_the_arithmetic() {
        let meter = Meter::new(&account(Kind::GitLab), at(1_000));
        let max = u64::MAX.to_string();
        meter.record(Some(&reply(
            200,
            &[
                ("ratelimit-limit", max.as_str()),
                ("ratelimit-remaining", max.as_str()),
                ("ratelimit-reset", max.as_str()),
            ],
        )));
        let usage = meter.usage();
        assert!(!usage.below_floor(1_000));
        let limit = ForgeLimit {
            limit: u64::MAX,
            remaining: u64::MAX / 10,
            reset: None,
            rest: Default::default(),
        };
        assert!(
            limit.below_floor(0),
            "a tenth of the most is below a fifth of it"
        );
        // A kept file near the very end of time, its counters full.
        let full = Usage {
            since: u64::MAX - 10,
            sent: u32::MAX,
            counted: u32::MAX,
            not_modified: u32::MAX,
            held_back: u32::MAX,
            ..Usage::default()
        };
        assert_eq!(full.turns_at(), u64::MAX);
        // Kept near the last second the shared clock reads in milliseconds.
        let last = u64::MAX / 1_000;
        let full = Usage {
            since: last - 10,
            ..full
        };
        let config = tempfile::tempdir().unwrap();
        let file = root(config.path()).join(format!("{}.json", account(Kind::GitLab).key()));
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, serde_json::to_string(&full).unwrap()).unwrap();
        let kept = Meter::kept_in(config.path(), &account(Kind::GitLab), at(last - 5));
        assert!(kept.admit(Priority::Background).is_err());
        kept.record(Some(&reply(304, &[])));
        let usage = kept.usage();
        assert_eq!((usage.sent, usage.counted), (u32::MAX, u32::MAX));
    }

    #[test]
    fn a_request_with_no_status_is_counted() {
        let meter = Meter::new(&account(Kind::GitHub), at(1_000));
        meter.record(None);
        assert_eq!(meter.usage().counted, 1);
    }

    #[test]
    fn a_spent_hour_holds_back_background_requests_and_never_a_person_waiting() {
        let clock = at(1_000);
        let meter = Meter::new(&account(Kind::GitLab), clock.clone());
        for _ in 0..HOURLY_ALLOWANCE {
            assert!(meter.admit(Priority::Background).is_ok());
            meter.record(Some(&reply(200, &[])));
        }
        let held = meter.admit(Priority::Background).unwrap_err();
        assert!(
            matches!(
                held,
                NoAnswer::HeldBack {
                    reset: Some(4_600),
                    ..
                }
            ),
            "{held:?}"
        );
        assert_eq!(
            held.error("x".into()).failure(),
            &super::super::Failure::RateLimited { reset: Some(4_600) }
        );
        assert!(meter.admit(Priority::Foreground).is_ok());
        assert_eq!(meter.usage().held_back, 1);
        // The hour turns.
        clock.set_wall(4_600_000);
        assert!(meter.admit(Priority::Background).is_ok());
        assert_eq!(meter.usage().counted, 0);
    }

    #[test]
    fn the_forges_limit_is_read_from_either_forges_headers() {
        let meter = Meter::new(&account(Kind::GitHub), at(1_000));
        meter.record(Some(&reply(
            200,
            &[
                ("x-ratelimit-limit", "5000"),
                ("x-ratelimit-remaining", "999"),
                ("x-ratelimit-reset", "2000"),
                ("x-ratelimit-resource", "core"),
            ],
        )));
        let usage = meter.usage();
        assert_eq!(
            usage.forge.get("core"),
            Some(&ForgeLimit {
                limit: 5000,
                remaining: 999,
                reset: Some(2000),
                rest: Default::default(),
            })
        );
        assert!(usage.below_floor(1_500));
        assert!(!usage.below_floor(2_000), "a reading past its reset");
        let lab = Meter::new(&account(Kind::GitLab), at(1_000));
        lab.record(Some(&reply(
            304,
            &[("ratelimit-limit", "2000"), ("ratelimit-remaining", "400")],
        )));
        let usage = lab.usage();
        assert_eq!(usage.forge["api"].remaining, 400);
        assert!(
            !usage.below_floor(1_000),
            "exactly 20% left is not below it"
        );
    }

    #[test]
    fn a_kept_hour_resumes_in_a_new_process_and_is_listed_for_the_doctor() {
        let config = tempfile::tempdir().unwrap();
        let clock = at(1_000);
        let first = Meter::kept_in(config.path(), &account(Kind::GitHub), clock.clone());
        first.record(Some(&reply(200, &[])));
        first.record(Some(&reply(304, &[])));
        clock.set_wall(1_100_000);
        let again = Meter::kept_in(config.path(), &account(Kind::GitHub), clock.clone());
        again.record(Some(&reply(200, &[])));
        let all = kept(config.path(), 1_200);
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].account, "github octocat@example.com");
        assert_eq!((all[0].sent, all[0].counted), (3, 2));
        assert_eq!(kept(config.path(), 4_600)[0].sent, 0, "the hour turned");
    }

    #[test]
    fn two_processes_sending_as_one_account_spend_one_count() {
        let config = tempfile::tempdir().unwrap();
        let clock = at(1_000);
        let window = Meter::kept_in(config.path(), &account(Kind::GitLab), clock.clone());
        let command = Meter::kept_in(config.path(), &account(Kind::GitLab), clock.clone());
        window.record(Some(&reply(200, &[])));
        command.record(Some(&reply(200, &[])));
        window.record(Some(&reply(200, &[])));
        assert_eq!(window.usage().counted, 3);
        assert_eq!(command.usage().counted, 3);
    }

    #[test]
    fn two_meters_counting_at_once_lose_no_count() {
        // #1164: each count is a read-modify-write of one file, which without a lock drops a
        // count whenever two interleave.
        const EACH: u32 = 200;
        let config = tempfile::tempdir().unwrap();
        let clock = at(1_000);
        let meters: Vec<_> = (0..2)
            .map(|_| {
                Arc::new(Meter::kept_in(
                    config.path(),
                    &account(Kind::GitLab),
                    clock.clone(),
                ))
            })
            .collect();
        let threads: Vec<_> = meters
            .iter()
            .map(|meter| {
                let meter = meter.clone();
                std::thread::spawn(move || {
                    for _ in 0..EACH {
                        meter.record(Some(&reply(200, &[])));
                    }
                })
            })
            .collect();
        for thread in threads {
            thread.join().unwrap();
        }
        assert_eq!(meters[0].usage().counted, 2 * EACH);
        assert_eq!(kept(config.path(), 1_000)[0].counted, 2 * EACH);
    }

    #[test]
    fn the_doctors_sentence_names_the_budget_its_use_and_the_forges_limit() {
        let meter = Meter::new(&account(Kind::GitHub), at(1_000));
        meter.record(Some(&reply(
            200,
            &[
                ("x-ratelimit-limit", "5000"),
                ("x-ratelimit-remaining", "4321"),
            ],
        )));
        meter.record(Some(&reply(304, &[])));
        assert_eq!(
            meter.usage().said(),
            "github octocat@example.com: 1 of 1000 counted requests this hour (2 sent, 1 \
             answered 304 Not Modified); the forge says api 4321 of 5000 left"
        );
    }

    #[test]
    fn a_kept_hour_keeps_every_field_a_newer_build_put_in_it_when_it_turns_too() {
        let config = tempfile::tempdir().unwrap();
        let clock = at(1_000);
        let meter = Meter::kept_in(config.path(), &account(Kind::GitHub), clock.clone());
        let left = |n: &str| {
            reply(
                200,
                &[("x-ratelimit-limit", "5000"), ("x-ratelimit-remaining", n)],
            )
        };
        let file = meter.file.clone().unwrap();
        let stored = || {
            serde_json::from_str::<serde_json::Value>(&std::fs::read_to_string(&file).unwrap())
                .unwrap()
        };
        meter.record(Some(&left("4000")));
        let mut newer = crate::unknownkeys::as_a_newer_build_writes(&stored(), &["forge"]);
        std::fs::write(&file, newer.to_string()).unwrap();

        meter.record(Some(&left("3999")));

        newer["sent"] = 2.into();
        newer["counted"] = 2.into();
        newer["forge"]["api"]["remaining"] = 3999.into();
        assert_eq!(stored(), newer);

        clock.set_wall(5_000_000);
        meter.record(Some(&left("4999")));

        newer["since"] = 5_000.into();
        newer["sent"] = 1.into();
        newer["counted"] = 1.into();
        newer["forge"]["api"]["remaining"] = 4999.into();
        assert_eq!(stored(), newer);
    }
}
