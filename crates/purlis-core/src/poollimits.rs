// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A pool's limits** (spec #4275, the person's rulings Q1 to Q16 of 2026-10-31): the numbers
//! that bound a pool's runners whose right value depends on the person's setup.
//!
//! This is the one list of them. Each [`Limit`] says its name, its unit, its default and the
//! measurement behind it, what it affects, how it takes effect and how a value is checked
//! ([`Limit::check`]), so the window, the command, the file and the errors read one answer and
//! cannot disagree. A new limit is one row of [`all`], and needs nothing else to be read and
//! written with its pool ([`Chosen`]).
//!
//! **A value is the person's or purlis's** ([`Chosen`]): one left unset follows purlis's default
//! as it improves, and one set stays across versions (Q11).
//!
//! **A limit that is hit is a [`LimitHit`]**, not only a sentence: which limit, the value in
//! force, what was needed, and a value to suggest ([`Limit::hit`]), from which the window draws
//! its offer and [`LimitHit::said`] its words.

use serde_json::{Map, Value};

/// What a limit counts, as the window and the file say it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    /// Mebibytes, as a pool's `memory` and `tmp` are written.
    Mib,
    Files,
    Minutes,
    Seconds,
    /// CPUs, held in thousandths, as a pool's `cpus` is read.
    Cpus,
    Processes,
}

impl Unit {
    /// A value of it, in plain words: `128 MiB`, `8192 files`, `10 minutes`.
    #[must_use]
    pub fn said(self, value: u64) -> String {
        match self {
            Unit::Mib => format!("{value} MiB"),
            Unit::Files => format!("{value} files"),
            Unit::Minutes if value == 1 => "1 minute".to_owned(),
            Unit::Minutes => format!("{value} minutes"),
            Unit::Seconds if value == 1 => "1 second".to_owned(),
            Unit::Seconds => format!("{value} seconds"),
            Unit::Cpus if value == 1000 => "1 CPU".to_owned(),
            Unit::Cpus => format!("{} CPUs", cpus_said(value)),
            Unit::Processes => format!("{value} processes"),
        }
    }

    /// The word the window puts beside a number of it.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Unit::Mib => "MiB",
            Unit::Files => "files",
            Unit::Minutes => "minutes",
            Unit::Seconds => "seconds",
            Unit::Cpus => "CPUs",
            Unit::Processes => "processes",
        }
    }

    /// What a suggestion of a size is rounded up to, and the least margin it leaves; `None` for
    /// a time, which is doubled (Q9).
    fn step(self) -> Option<u64> {
        match self {
            Unit::Mib => Some(16),
            Unit::Files => Some(256),
            Unit::Minutes | Unit::Seconds => None,
            Unit::Cpus => Some(1000),
            Unit::Processes => Some(64),
        }
    }

    /// `value` of it as a length of time; `None` for a size.
    #[must_use]
    pub fn as_time(self, value: u64) -> Option<std::time::Duration> {
        match self {
            Unit::Minutes => Some(std::time::Duration::from_secs(value.saturating_mul(60))),
            Unit::Seconds => Some(std::time::Duration::from_secs(value)),
            Unit::Mib | Unit::Files | Unit::Cpus | Unit::Processes => None,
        }
    }
}

/// CPUs in thousandths, as a person writes them: `1.5`.
fn cpus_said(thousandths: u64) -> String {
    let (whole, part) = (thousandths / 1000, thousandths % 1000);
    if part == 0 {
        return whole.to_string();
    }
    let part = format!("{part:03}");
    format!("{whole}.{}", part.trim_end_matches('0'))
}

/// `1.5` as thousandths of a CPU; `None` for anything but digits with at most three after a point.
fn cpus_read(typed: &str) -> Option<u64> {
    let (whole, part) = typed.split_once('.').unwrap_or((typed, ""));
    let digits = |text: &str| text.bytes().all(|byte| byte.is_ascii_digit());
    if !digits(whole) || !digits(part) || part.len() > 3 || (whole.is_empty() && part.is_empty()) {
        return None;
    }
    let whole = if whole.is_empty() {
        0
    } else {
        whole.parse::<u64>().ok()?
    };
    let part = format!("{part:0<3}").parse::<u64>().ok()?;
    whole.checked_mul(1000)?.checked_add(part)
}

/// What a limit affects: the groups of the pool's page (variant B of the prototype).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Code,
    SignIn,
    Runner,
}

impl Group {
    /// Every group, in the order the pool's page draws them.
    pub const ALL: [Group; 3] = [Group::Code, Group::SignIn, Group::Runner];

    /// Its heading on the pool's page.
    #[must_use]
    pub fn plain(self) -> &'static str {
        match self {
            Group::Code => "Code",
            Group::SignIn => "Sign-in",
            Group::Runner => "Runner",
        }
    }

    /// What its limits affect, in a line under the heading.
    #[must_use]
    pub fn help(self) -> &'static str {
        match self {
            Group::Code => "What purlis sends to the runner.",
            Group::SignIn => "Profiles going to the runner and signing in there.",
            Group::Runner => "What the runner is made with.",
        }
    }
}

/// **What a pool runs chats on**, which decides the limits it has ([`Limit::not_on`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PoolKind {
    /// A runner this machine makes, on this machine's Docker or another's.
    Docker,
    /// A runner claimed from a team's cluster.
    Cluster,
    /// A native SSH host: a machine reached over SSH, with no runner to make (#10847).
    Host,
}

/// When a changed value takes effect (Q13).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TakesEffect {
    /// From the next attempt, with nothing restarted.
    NextAttempt,
    /// When the runner is next replaced.
    NextReplacement,
}

impl TakesEffect {
    /// In the words the person's ruling gave them.
    #[must_use]
    pub fn said(self) -> &'static str {
        match self {
            TakesEffect::NextAttempt => "Applies from the next attempt.",
            TakesEffect::NextReplacement => "Applies when this runner is next replaced.",
        }
    }
}

/// **Why a default is what it is** (Q10, user story 35): what was measured, on what, and what it
/// came to. A row of [`all`] with no measurement fails its test.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Measurement {
    pub on: &'static str,
    pub found: &'static str,
    pub chosen_because: &'static str,
}

/// Which limit: the name code holds one by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitId {
    ProfileSize = 0,
    ProfileFiles = 1,
    CodeSize = 2,
    CodeSendTime = 3,
    SignInWait = 4,
    VouchWait = 5,
    AnswerWait = 6,
    Cpus = 7,
    Memory = 8,
    Processes = 9,
    Tmp = 10,
    SuspendAfter = 11,
}

/// One of a pool's limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limit {
    pub id: LimitId,
    /// Its key in the pool's row.
    pub key: &'static str,
    /// Its name in plain words, for the window and the errors.
    pub plain: &'static str,
    pub unit: Unit,
    pub default: u64,
    /// The least and the most any value can be: what purlis can carry at all, on any pool. A
    /// team's highest allowed is another thing, and is given to [`Limit::check`].
    pub least: u64,
    pub most: u64,
    pub group: Group,
    /// Under Advanced on the pool's page.
    pub advanced: bool,
    /// Only a cluster pool has it: any other pool's page leaves it out, and refuses a value.
    pub clusters_only: bool,
    pub takes_effect: TakesEffect,
    pub measured: Measurement,
}

const ALL: [Limit; 12] = [
    Limit {
        id: LimitId::ProfileSize,
        key: "profileSize",
        plain: "Most a profile may send: size",
        unit: Unit::Mib,
        default: 128,
        least: 1,
        // What a runner stages in memory (`MOST_PROFILE_SETTINGS_STAGED_BYTES`). Near it a default
        // runner peaked at 3.26 of its 4 GiB (999 MiB sent, #4314): more than three times the size.
        most: 1024,
        group: Group::SignIn,
        advanced: false,
        clusters_only: false,
        takes_effect: TakesEffect::NextAttempt,
        measured: Measurement {
            on: "a real Claude Code profile in daily use, read as a runner is sent it, on \
                 2026-10-31; and the largest measured for #4081",
            found: "50.3 MiB (2026-10-31); 58 MiB (#4081)",
            chosen_because: "over twice the largest real profile, and still what a default \
                             runner holds in memory with room to spare",
        },
    },
    Limit {
        id: LimitId::ProfileFiles,
        key: "profileFiles",
        plain: "Most a profile may send: files",
        unit: Unit::Files,
        default: 8192,
        least: 1,
        // What a runner stages (`MOST_PROFILE_SETTINGS_STAGED_FILES`).
        most: 65_536,
        group: Group::SignIn,
        advanced: false,
        clusters_only: false,
        takes_effect: TakesEffect::NextAttempt,
        measured: Measurement {
            on: "a real Claude Code profile in daily use, read as a runner is sent it, on \
                 2026-10-31",
            found: "2,901 files, over the 2,048 a single message once carried",
            chosen_because: "over twice the largest real profile",
        },
    },
    Limit {
        id: LimitId::CodeSize,
        key: "codeSize",
        plain: "Largest code sent to a runner",
        unit: Unit::Mib,
        default: 2048,
        least: 1,
        // What a runner's end takes (`code::HIGHEST_BUNDLE_BYTES`): a bundle is streamed to a
        // file, so what bounds it is the runner's disk, never its memory.
        most: 65_536,
        group: Group::Code,
        advanced: false,
        clusters_only: false,
        takes_effect: TakesEffect::NextAttempt,
        measured: Measurement {
            on: "a whole bundle of purlis itself, on 2026-11-01, and a chat start's send of it \
                 to a native SSH pool, on 2026-12-28 (#10847); and one forge fetch of this \
                 project's repository into an empty repository, 2026-12-16 (#9341, Actions \
                 run 49773484891)",
            found: "235 MiB, then 1167 MiB, over the link; the forge fetch kept 2770 MiB",
            chosen_because: "holds a large real repository with room to grow, which 1024 MiB no \
                             longer did, and is the most a desktop keeps to resume a send with; \
                             on the forge path it bounds what a runner's host may take from the \
                             forge, and a repository past it goes over the link",
        },
    },
    Limit {
        id: LimitId::CodeSendTime,
        key: "codeSendTime",
        plain: "Longest code send",
        unit: Unit::Minutes,
        default: 10,
        least: 1,
        // Half a day: the largest code above, at a little over 1 MiB/s.
        most: 720,
        group: Group::Code,
        advanced: false,
        clusters_only: false,
        takes_effect: TakesEffect::NextAttempt,
        measured: Measurement {
            on: "a start sending bytes that do not compress, debug builds through docker exec on a CI runner, 2026-11-01",
            found: "64 MiB in 20 s, 256 MiB in 101 s, 512 MiB in 273 s: about half a second a MiB",
            chosen_because: "holds 1024 MiB even on that slow build, about 9 minutes, and the \
                             default largest code at 3.5 MiB a second; a send out of time is \
                             resumed by the next; a fetch from a forge has a clock of its own \
                             of this length, and the send over the link starts its clock after \
                             it",
        },
    },
    Limit {
        id: LimitId::SignInWait,
        key: "signInWait",
        plain: "Longest wait for a sign-in",
        unit: Unit::Minutes,
        default: 15,
        least: 1,
        // Two hours: past any page a harness keeps open, and a login stays a process on the
        // runner and a port on this machine for as long as it is waited on.
        most: 120,
        group: Group::SignIn,
        advanced: false,
        clusters_only: false,
        takes_effect: TakesEffect::NextAttempt,
        measured: Measurement {
            on: "not measurable by a machine: a person is at the page. GitHub's device code, \
                 the longest-lived code a harness's sign-in shows (`forge::device`)",
            found: "15 minutes (GitHub's stated lifetime of a device code)",
            chosen_because: "as long as the longest code stays good; a wait past it has a person \
                             typing a code that no longer works",
        },
    },
    Limit {
        id: LimitId::VouchWait,
        key: "vouchWait",
        plain: "Longest wait for a cluster runner to be vouched for",
        unit: Unit::Minutes,
        default: 20,
        least: 1,
        // An hour: past a cluster that has to add a node and pull an image. The whole wait ends
        // here too, the time not counted against it among it (`clusterpool::waiting`).
        most: 60,
        group: Group::Runner,
        advanced: false,
        clusters_only: true,
        takes_effect: TakesEffect::NextAttempt,
        measured: Measurement {
            on: "a whole chat test on a kind cluster on CI with its image already loaded; no real cluster, 2026-11-01",
            found: "under 15 seconds, claim to chat",
            chosen_because: "stated, not measured: room for a slow cluster to start a runner once its \
                             node and image are there, which are waited for past it; 5 minutes \
                             was too short for one that adds a node",
        },
    },
    Limit {
        id: LimitId::AnswerWait,
        key: "answerWait",
        plain: "Longest wait for a runner's answer",
        unit: Unit::Seconds,
        default: ANSWER_WAIT.as_secs(),
        least: 5,
        // Ten minutes: a window that waits longer for one answer looks broken, however slow the
        // link.
        most: 600,
        group: Group::Runner,
        advanced: true,
        clusters_only: false,
        takes_effect: TakesEffect::NextAttempt,
        measured: Measurement {
            on: "no answer on its own was timed: the pool journey and parity behaviours on a busy CI runner, 2026-11-01",
            found: "none ran out at 30 seconds",
            chosen_because: "stated: what a window waited before this was a limit, which real work has not outrun",
        },
    },
    Limit {
        id: LimitId::Cpus,
        key: "cpus",
        plain: "CPUs",
        unit: Unit::Cpus,
        default: 2000,
        // Docker's own least; `dockerpool::Limits::new` holds the same.
        least: 10,
        most: 1_000_000,
        group: Group::Runner,
        advanced: false,
        clusters_only: false,
        takes_effect: TakesEffect::NextReplacement,
        measured: Measurement {
            on: "not timed on its own: the pool journey and parity behaviours on a busy CI runner, 2026-11-01",
            found: "none failed for want of CPU at two",
            chosen_because: "stated: what a pool has had since #2506, which real work has not outrun",
        },
    },
    Limit {
        id: LimitId::Memory,
        key: "memory",
        plain: "Memory",
        unit: Unit::Mib,
        default: 4096,
        least: 512,
        most: 16 * 1024 * 1024,
        group: Group::Runner,
        advanced: false,
        clusters_only: false,
        takes_effect: TakesEffect::NextReplacement,
        measured: Measurement {
            on: "a default runner taking a 999 MiB profile on CI, 2026-11-01 (#4314)",
            found: "a peak of 3.26 of its 4 GiB",
            chosen_because: "holds the largest profile a runner can be sent",
        },
    },
    Limit {
        id: LimitId::Processes,
        key: "processes",
        plain: "Processes",
        unit: Unit::Processes,
        default: 1024,
        // A runner's host, a chat, its harness and its sandbox's supervisor, with room for a build.
        least: 64,
        // Linux's own highest process id.
        most: 4_194_304,
        group: Group::Runner,
        advanced: false,
        clusters_only: false,
        takes_effect: TakesEffect::NextReplacement,
        measured: Measurement {
            on: "not counted on its own: the pool journey and parity behaviours on CI, 2026-11-01",
            found: "none failed for want of a process at 1024",
            chosen_because: "stated: what a pool has had since #2506, which real work has not outrun",
        },
    },
    Limit {
        id: LimitId::Tmp,
        key: "tmp",
        plain: "Size of /tmp",
        unit: Unit::Mib,
        default: 1024,
        least: 1,
        // No larger than the memory it counts against, which a pool checks with its other values.
        most: 16 * 1024 * 1024,
        group: Group::Runner,
        advanced: false,
        clusters_only: false,
        takes_effect: TakesEffect::NextReplacement,
        measured: Measurement {
            on: "not measured on its own: the pool journey and parity behaviours on CI, 2026-11-01",
            found: "none filled it at 1024 MiB",
            chosen_because: "stated: a quarter of the default memory it counts against, since #2506",
        },
    },
    Limit {
        id: LimitId::SuspendAfter,
        key: "suspendAfter",
        plain: "Suspends after this long with no link",
        unit: Unit::Minutes,
        default: 1440,
        least: 1,
        // `dockerpool::MOST_SUSPEND_AFTER`: 30 days.
        most: 43_200,
        group: Group::Runner,
        advanced: false,
        clusters_only: false,
        takes_effect: TakesEffect::NextReplacement,
        measured: Measurement {
            on: "not measurable by a machine: it is how long a person stays away",
            found: "a day, ruled for #2051",
            chosen_because: "stated: a night away keeps the runner up, and a runner left for longer stops costing",
        },
    },
];

/// **What "Longest wait for a runner's answer" defaults to** ([`LimitId::AnswerWait`]), and so
/// what every wait for one answer holds to where no pool's limit is to hand: this machine's own
/// host, and a link whose pool's limits can't be read (#4470). One number, so that a wait a
/// person reads as one never disagrees with itself; a link to a pool's runner reads the pool's
/// value ([`crate::runners::longest_answer_of`]).
pub const ANSWER_WAIT: std::time::Duration = std::time::Duration::from_secs(30);

/// **Every limit a pool has.**
#[must_use]
pub fn all() -> &'static [Limit] {
    &ALL
}

/// **Every limit that can't change** (#4281): kept apart from [`all`], so nothing that reads a
/// value, draws a row or offers a raise can reach one.
#[must_use]
pub fn fixed() -> &'static [purlis_session_protocol::fixedlimits::FixedLimit] {
    &purlis_session_protocol::fixedlimits::ALL
}

/// The limit whose row key is `key`.
#[must_use]
pub fn of_key(key: &str) -> Option<&'static Limit> {
    ALL.iter().find(|limit| limit.key == key)
}

impl LimitId {
    #[must_use]
    pub fn limit(self) -> &'static Limit {
        &ALL[self as usize]
    }
}

impl Limit {
    /// **Whether it shapes the runner itself** (Q13): written in a pool's row as its own key, on
    /// a Docker pool alone, whose runner this machine makes. A cluster's team makes its runners.
    #[must_use]
    pub fn shapes_runner(&self) -> bool {
        self.takes_effect == TakesEffect::NextReplacement
    }

    /// **Whether `value` can be this limit's**, under the `highest` allowed where a team set one:
    /// the one check the file, the command and the window share.
    pub fn check(&self, value: u64, highest: Option<u64>) -> Result<(), String> {
        if value < self.least || value > self.most {
            return Err(format!(
                "{} is at least {} and at most {}",
                self.plain,
                self.unit.said(self.least),
                self.unit.said(self.most)
            ));
        }
        match highest {
            Some(highest) if value > highest => Err(format!(
                "{} is at most {} on this pool: {TEAM_SET}",
                self.plain,
                self.unit.said(highest)
            )),
            _ => Ok(()),
        }
    }

    /// **Whether a pool of kind `kind` has this limit** ([`Self::not_on`]).
    #[must_use]
    pub fn is_on(&self, kind: PoolKind) -> bool {
        self.not_on(kind, "").is_none()
    }

    /// **Why pool `name`, of kind `kind`, can't hold this limit**, where that kind has it not: the
    /// words the file, the command and the window all give.
    #[must_use]
    pub fn not_on(&self, kind: PoolKind, name: &str) -> Option<String> {
        let plain = self.plain;
        match kind {
            PoolKind::Docker if self.clusters_only => Some(format!(
                "{plain} is a cluster pool's, and {name} is a Docker pool"
            )),
            PoolKind::Cluster if self.shapes_runner() => Some(format!(
                "{plain} of a cluster pool's runner is its team's to set, in its cluster"
            )),
            PoolKind::Host if self.clusters_only => Some(format!(
                "{plain} is a cluster pool's, and {name} is a machine without Docker"
            )),
            PoolKind::Host if self.shapes_runner() => Some(format!(
                "{plain} shapes a runner purlis makes, and {name} is a machine without Docker, \
                 where it makes none"
            )),
            PoolKind::Docker | PoolKind::Cluster | PoolKind::Host => None,
        }
    }

    /// **The value in the words `typed`**, or why they aren't one this limit can be: [`Self::check`]
    /// for what a person types, so a window never reads a number by rules of its own.
    pub fn check_typed(&self, typed: &str, highest: Option<u64>) -> Result<u64, String> {
        let typed = typed.trim();
        if self.unit == Unit::Cpus {
            let value = cpus_read(typed)
                .ok_or_else(|| format!("{} is a number such as 1.5", self.plain))?;
            return self.check(value, highest).map(|()| value);
        }
        let value = typed
            .bytes()
            .all(|byte| byte.is_ascii_digit())
            .then(|| typed.parse::<u64>().ok())
            .flatten()
            .ok_or_else(|| format!("{} is a whole number", self.plain))?;
        self.check(value, highest).map(|()| value)
    }

    /// **This limit hit**: `needed` against the value `in_force`, under the `highest` allowed.
    #[must_use]
    pub fn hit(&self, in_force: u64, needed: u64, highest: Option<u64>) -> LimitHit {
        LimitHit {
            limit: self.id,
            in_force,
            needed,
            suggested: self.suggested(in_force, needed, highest),
            highest,
            by_team: false,
            runner_memory: None,
            memory_on_replace: None,
            team_suggested: false,
            older_runner: false,
        }
    }

    /// **This wait run out** at the value `in_force`: what it took is not known past that.
    #[must_use]
    pub fn waited(&self, in_force: u64, highest: Option<u64>) -> LimitHit {
        self.hit(in_force, in_force, highest)
    }

    /// For a time, double the wait; for a size, what is needed plus a margin (a quarter, or a
    /// step at least), rounded up to a step. Never above what this limit can be. `None` where
    /// that would not hold what is needed, or would not raise a time at all.
    fn suggested(&self, in_force: u64, needed: u64, highest: Option<u64>) -> Option<u64> {
        let ceiling = highest.map_or(self.most, |highest| highest.min(self.most));
        let Some(step) = self.unit.step() else {
            let doubled = in_force.saturating_mul(2).min(ceiling);
            return (doubled > in_force).then_some(doubled);
        };
        let with_margin = needed.saturating_add((needed / 4).max(step));
        let rounded = with_margin.div_ceil(step).saturating_mul(step);
        let value = rounded.min(ceiling);
        (value >= needed).then_some(value)
    }
}

/// **The most a profile may send to a runner of `memory_mib` of memory**, in MiB (#4396): half of
/// it. A runner holds what a profile sends in memory, once, as it keeps it, and the rest is its
/// own and its chats'. Measured on 2026-11-01 (#4314): a default runner taking a 999 MiB profile
/// peaked at 3.26 of its 4 GiB while it held three copies; it holds one since #4396.
#[must_use]
pub fn profile_room(memory_mib: u64) -> u64 {
    memory_mib / 2
}

/// The least memory, in MiB, a runner needs to hold a profile of `needed` MiB ([`profile_room`]),
/// rounded up to half a GiB, a round number a person sets Memory to.
fn memory_holding(needed: u64) -> u64 {
    const STEP: u64 = 512;
    needed.saturating_mul(2).div_ceil(STEP).saturating_mul(STEP)
}

/// What a person at a team's highest is told: who set it, and where to go (#4287).
const TEAM_SET: &str = "the team that defines this pool set that: ask whoever looks after its \
                        Pool in the cluster to raise it";

/// **A limit that was hit** (spec #4275's typed refusal).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LimitHit {
    pub limit: LimitId,
    pub in_force: u64,
    pub needed: u64,
    pub suggested: Option<u64>,
    pub highest: Option<u64>,
    /// That highest is what the team defining the pool set (#4287).
    pub by_team: bool,
    /// That highest is what the memory of the pool's runner holds, in MiB (#4396): this many.
    pub runner_memory: Option<u64>,
    /// The pool's Memory, in MiB, where it is more than its runner was made with and holds what is
    /// needed: replacing the runner is all it takes (#4396).
    pub memory_on_replace: Option<u64>,
    /// The value suggested is what the team defining the pool suggests (#4287).
    pub team_suggested: bool,
    /// No value of the limit helps: that highest is what the older purlis its runner runs takes,
    /// and a runner on the current image takes more (#5175).
    pub older_runner: bool,
}

impl LimitHit {
    /// In plain words: how much is needed, the limit, and what to raise it to.
    #[must_use]
    pub fn said(&self) -> String {
        let limit = self.limit.limit();
        if limit.unit.step().is_none() {
            let in_force = limit.unit.said(self.in_force);
            return match self.suggested {
                Some(value) => format!(
                    "it took longer than this pool's limit of {in_force} ({}): raise it to {}",
                    limit.plain,
                    limit.unit.said(value)
                ),
                None if self.by_team => format!(
                    "it took longer than this pool's limit of {in_force} ({}), the most it can be: \
                     {TEAM_SET}",
                    limit.plain
                ),
                None => format!(
                    "it took longer than this pool's limit of {in_force} ({}), the most it can \
                     be: try again when the runner and the link to it are less busy",
                    limit.plain
                ),
            };
        }
        if self.older_runner {
            return format!(
                "it needs {}, and this pool's runner runs an older purlis, which takes at most {} \
                 ({}): a runner on the current image takes more, or send less",
                limit.unit.said(self.needed),
                limit.unit.said(self.highest.unwrap_or(limit.most)),
                limit.plain,
            );
        }
        let offer = match (self.suggested, self.runner_memory) {
            (Some(value), _) => format!(": raise it to {}", limit.unit.said(value)),
            (None, Some(memory)) => {
                let what = match self.memory_on_replace {
                    Some(pool) => format!(
                        "replace its runner, which then has this pool's {} of Memory",
                        Unit::Mib.said(pool)
                    ),
                    None => format!(
                        "raise this pool's Memory to {} and replace its runner",
                        Unit::Mib.said(memory_holding(self.needed))
                    ),
                };
                format!(
                    ", and this pool's runner holds at most {} of a profile, half its {} of \
                     memory: {what}, or send less",
                    limit.unit.said(self.highest.unwrap_or(limit.most)),
                    Unit::Mib.said(memory),
                )
            }
            (None, None) if self.by_team => format!(
                ", and this pool allows at most {}: {TEAM_SET}, or send less",
                limit.unit.said(self.highest.unwrap_or(limit.most))
            ),
            (None, None) => format!(", more than this limit can be: send less than {}", {
                limit.unit.said(self.highest.unwrap_or(limit.most))
            }),
        };
        format!(
            "it needs {}, over this pool's limit of {} ({}){offer}",
            limit.unit.said(self.needed),
            limit.unit.said(self.in_force),
            limit.plain,
        )
    }
}

/// **The limits one attempt was refused on** (spec #4275's typed refusal): what the window offers
/// to raise beside that refusal, as data, never read from its words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    pub pool: String,
    pub hits: Vec<LimitHit>,
}

impl Refused {
    /// `hits`, added to what this attempt was refused on so far: a limit counts once, as it was
    /// last hit, and a hit on another pool is what the attempt was refused on from then on.
    fn with(self, pool: &str, hits: &[LimitHit]) -> Self {
        let mut all = if self.pool == pool {
            self.hits
        } else {
            Vec::new()
        };
        for hit in hits {
            all.retain(|one| one.limit != hit.limit);
            all.push(*hit);
        }
        Self {
            pool: pool.to_owned(),
            hits: all,
        }
    }
}

std::thread_local! {
    /// What the attempt running on this thread was refused on: outside [`attempt`], nothing is
    /// kept, so an earlier refusal can offer nothing to a later one.
    static ATTEMPT: std::cell::RefCell<Option<Option<Refused>>> =
        const { std::cell::RefCell::new(None) };
}

/// **`work`, with the limits it was refused on** ([`hit_on`], [`hits_on`]): each surface's one
/// attempt, on the thread it runs on, so what it offers is this attempt's alone and asks nothing
/// of any words. The `Some` is for its refusal alone: an `Ok` offers nothing.
pub fn attempt<T>(work: impl FnOnce() -> T) -> (T, Option<Refused>) {
    /// Puts back the attempt this one is inside, however it ends.
    struct Ends(Option<Option<Refused>>);
    impl Drop for Ends {
        fn drop(&mut self) {
            ATTEMPT.set(self.0.take());
        }
    }
    let ends = Ends(ATTEMPT.replace(Some(None)));
    let done = work();
    let refused = ATTEMPT.with_borrow_mut(|now| now.as_mut().and_then(Option::take));
    drop(ends);
    (done, refused)
}

/// **What the [`attempt`] running on this thread was refused on so far** (#9928), left where it
/// is: what a start that stopped tells the chat that asked it to change, before the attempt
/// ends. `None` outside an attempt, and inside one refused on no limit.
#[must_use]
pub fn refused_so_far() -> Option<Refused> {
    ATTEMPT.with_borrow(|now| now.as_ref().and_then(Clone::clone))
}

/// **`hit`, on pool `pool`**, in words, and kept for the [`attempt`] it refused. Only purlis's own
/// measure of a limit comes here, never a number a runner said: a runner cannot choose what the
/// person is offered.
#[must_use]
pub fn hit_on(pool: &str, hit: LimitHit) -> String {
    hits_on(pool, &[hit]);
    hit.said()
}

/// [`hit_on`], for limits already said.
pub fn hits_on(pool: &str, hits: &[LimitHit]) {
    if hits.is_empty() {
        return;
    }
    ATTEMPT.with_borrow_mut(|now| {
        if let Some(kept) = now {
            let so_far = kept.take().unwrap_or(Refused {
                pool: pool.to_owned(),
                hits: Vec::new(),
            });
            *kept = Some(so_far.with(pool, hits));
        }
    });
}

/// **The values the person chose for a pool's limits**, each unset where the default holds; and,
/// on a cluster pool, **what the team defining it set** (#4287): each limit's default and highest
/// allowed, read from the cluster's Pool and never chosen here.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Chosen {
    set: [Option<u64>; ALL.len()],
    team_default: [Option<u32>; ALL.len()],
    team_highest: [Option<u32>; ALL.len()],
    /// The memory of a Docker pool's runner, in MiB, where this machine knows it (#4396).
    runner_memory: Option<u64>,
}

impl Chosen {
    /// What the person set, if they did: the mark of a value as theirs.
    #[must_use]
    pub fn get(&self, id: LimitId) -> Option<u64> {
        self.set[id as usize]
    }

    /// The time that holds for a wait, as [`Self::in_force`] says it; none for a size.
    #[must_use]
    pub fn wait(&self, id: LimitId) -> Option<std::time::Duration> {
        id.limit().unit.as_time(self.in_force(id))
    }

    /// **The default this pool's limit follows**: purlis's, or the team's where it is lower, and
    /// never above the highest the team allows. A team's default never raises a limit unasked
    /// (the person's ruling of 2026-11-01): a higher one is [`Self::team_suggests`].
    #[must_use]
    pub fn default_of(&self, id: LimitId) -> u64 {
        let ours = id.limit().default;
        let default = self.team_default[id as usize].map_or(ours, |team| u64::from(team).min(ours));
        self.highest(id).map_or(default, |top| top.min(default))
    }

    /// **The value the team suggests**: its default, where that is above what holds now. Only the
    /// person's press sets it.
    #[must_use]
    pub fn team_suggests(&self, id: LimitId) -> Option<u64> {
        self.team_default[id as usize]
            .map(u64::from)
            .filter(|team| *team > self.in_force(id) && *team > id.limit().default)
    }

    /// Whether the default this limit follows is the team's doing.
    #[must_use]
    pub fn default_by_team(&self, id: LimitId) -> bool {
        self.default_of(id) != id.limit().default
    }

    /// **What is said of a value the person set above the highest this pool allows** ([`Self::highest`]),
    /// which holds to it.
    #[must_use]
    pub fn over_highest_said(&self, id: LimitId) -> Option<String> {
        let top = self.highest(id)?;
        let set = self.get(id)?;
        if set <= top {
            return None;
        }
        let top_said = id.limit().unit.said(top);
        Some(match self.memory_holds(id) {
            Some((memory, room)) if room == top => format!(
                "This pool's runner has {} of memory, and holds a profile in it as it keeps it, so \
                 this holds at {top_said}, half of it. {}, or set a value within it.",
                Unit::Mib.said(memory),
                self.memory_remedy()
            ),
            _ => format!(
                "The team that defines this pool allows at most {top_said}, so that holds. Set a \
                 value within it or reset this."
            ),
        })
    }

    /// **The highest this pool's limit `id` can be**: what the team defining it allows, and, for
    /// what a profile may send to a Docker pool's runner, what that runner's memory holds
    /// ([`profile_room`], #4396), whichever is lower. `None` where nothing holds it below what the
    /// limit can be anywhere.
    #[must_use]
    pub fn highest(&self, id: LimitId) -> Option<u64> {
        let memory = self.memory_holds(id).map(|(_, room)| room);
        match (self.team_highest(id), memory) {
            (Some(team), Some(memory)) => Some(team.min(memory)),
            (team, memory) => team.or(memory),
        }
    }

    /// The memory of this pool's runner and the most of limit `id` it holds, where that is below
    /// what the limit can be.
    fn memory_holds(&self, id: LimitId) -> Option<(u64, u64)> {
        let memory = self.runner_memory.filter(|_| id == LimitId::ProfileSize)?;
        let room = profile_room(memory).max(id.limit().least);
        (room < id.limit().most).then_some((memory, room))
    }

    /// **What the pool's page says of the highest of limit `id`**, where something holds it below
    /// what the limit can be: the team, or its runner's memory (#4396).
    #[must_use]
    pub fn highest_said(&self, id: LimitId) -> Option<String> {
        let top = self.highest(id)?;
        let top_said = id.limit().unit.said(top);
        if self.team_highest(id) == Some(top) {
            return Some(format!("The team allows up to {top_said}."));
        }
        Some(format!(
            "Up to {top_said}, half of the runner's memory, which holds a profile as it is sent. \
             {}.",
            self.memory_remedy()
        ))
    }

    /// The pool's Memory, where it is more than its runner was made with: the runner waits to
    /// be replaced (#4286).
    fn memory_waiting(&self) -> Option<u64> {
        let runner = self.runner_memory?;
        let pool = self.in_force(LimitId::Memory);
        (pool > runner).then_some(pool)
    }

    /// What lets the runner hold more of a profile: raising Memory, or, where it is raised
    /// already, replacing the runner.
    fn memory_remedy(&self) -> String {
        match self.memory_waiting() {
            Some(pool) => format!(
                "Replace the runner to allow more: this pool's {} of Memory applies then",
                Unit::Mib.said(pool)
            ),
            None => "Raise Memory to allow more".to_owned(),
        }
    }

    /// These values, on a Docker pool whose runner has `memory_mib` of memory (#4396).
    #[must_use]
    pub fn on_a_runner_of(mut self, memory_mib: u64) -> Chosen {
        self.runner_memory = Some(memory_mib);
        self
    }

    /// **Whether `value` can be this pool's limit `id`**: [`Limit::check`] under the highest the
    /// team allows, and no more than its runner's memory holds. The one check the file's writes,
    /// the command and the window share.
    pub fn check(&self, id: LimitId, value: u64) -> Result<(), String> {
        let limit = id.limit();
        limit.check(value, self.team_highest(id))?;
        match self.memory_holds(id) {
            Some((memory, room)) if value > room => Err(format!(
                "{} is at most {} on this pool: its runner has {} of memory, and holds what a \
                 profile sends in it as it keeps it. {}",
                limit.plain,
                limit.unit.said(room),
                Unit::Mib.said(memory),
                self.memory_remedy()
            )),
            _ => Ok(()),
        }
    }

    /// [`Self::check`], for what a person types: [`Limit::check_typed`].
    pub fn check_typed(&self, id: LimitId, typed: &str) -> Result<u64, String> {
        let value = id.limit().check_typed(typed, self.team_highest(id))?;
        self.check(id, value).map(|()| value)
    }

    /// The highest the team defining this pool allows, where it set one.
    #[must_use]
    pub fn team_highest(&self, id: LimitId) -> Option<u64> {
        self.team_highest[id as usize].map(u64::from)
    }

    /// **Where the value of limit `id` in force comes from**, in words (design §2 of code to
    /// runners, #9343): `refused` are the values of the pool's file its limits can't be.
    #[must_use]
    pub fn from_said(&self, id: LimitId, refused: &[RefusedValue]) -> &'static str {
        if refused.iter().any(|one| one.limit == id) {
            "could not be read, so the default"
        } else if self.over_highest_said(id).is_some() {
            "set by you, held to what this pool allows"
        } else if self.get(id).is_some() {
            "set by you"
        } else if self.default_by_team(id) {
            "the team's default"
        } else {
            "the default"
        }
    }

    /// The value that holds: what the person set, or the default, and never above the highest the
    /// team allows, so a value kept from before the team lowered it holds to it too.
    #[must_use]
    pub fn in_force(&self, id: LimitId) -> u64 {
        let value = self.get(id).unwrap_or(self.default_of(id));
        self.highest(id).map_or(value, |top| top.min(value))
    }

    /// These values, with `id` set to `value`, or back to the default.
    #[must_use]
    pub fn with(mut self, id: LimitId, value: Option<u64>) -> Chosen {
        self.set[id as usize] = value;
        self
    }

    /// **These values, under what the team set**, from the shape a Pool's `spec.limits` and a
    /// pool's row hold: `{key: {default, highest}}`. An entry that is no limit, or a value its
    /// limit can't be, says nothing; a default above the highest is dropped. A highest below what
    /// the limit can be holds at the least it can be, so what asked for strictness still gets it.
    /// A limit only a cluster pool has isn't a Pool's to set: it's the wait to be vouched for, and
    /// the wait for a thing shouldn't be set by that thing. A limit shaping a runner isn't either:
    /// a cluster pool's runner is shaped in its cluster. So a Pool can't make a limit more than
    /// purlis can carry.
    #[must_use]
    pub fn under_team(mut self, team: Option<&Value>) -> Chosen {
        self.team_default = [None; ALL.len()];
        self.team_highest = [None; ALL.len()];
        let a_pools = |limit: &&Limit| !limit.clusters_only && !limit.shapes_runner();
        for limit in all().iter().filter(a_pools) {
            let Some(entry) = team.and_then(|team| team.get(limit.key)) else {
                continue;
            };
            let value = |key: &str| {
                entry
                    .get(key)
                    .and_then(Value::as_u64)
                    .filter(|value| limit.check(*value, None).is_ok())
                    .and_then(|value| u32::try_from(value).ok())
            };
            let highest = entry
                .get("highest")
                .and_then(Value::as_u64)
                .map(|highest| highest.max(limit.least))
                .filter(|highest| limit.check(*highest, None).is_ok())
                .and_then(|highest| u32::try_from(highest).ok());
            self.team_highest[limit.id as usize] = highest;
            self.team_default[limit.id as usize] = value("default")
                .filter(|default| highest.is_none_or(|highest| *default <= highest));
        }
        self
    }

    /// Writes what the team set into a pool's `row`, as [`Self::under_team`] reads it.
    pub fn team_to_row(&self, row: &mut Value) {
        let mut team = Map::new();
        for limit in all() {
            let mut entry = Map::new();
            if let Some(default) = self.team_default[limit.id as usize] {
                entry.insert("default".to_owned(), default.into());
            }
            if let Some(highest) = self.team_highest[limit.id as usize] {
                entry.insert("highest".to_owned(), highest.into());
            }
            if !entry.is_empty() {
                team.insert(limit.key.to_owned(), entry.into());
            }
        }
        if !team.is_empty() {
            row["teamLimits"] = team.into();
        }
    }

    /// **Limit `id` hit** at `in_force`, needing `needed`: under the team's highest, what its
    /// runner's memory holds, and any `older` runner's, whichever is lowest.
    #[must_use]
    pub fn hit(&self, id: LimitId, in_force: u64, needed: u64, older: Option<u64>) -> LimitHit {
        let team = self.team_highest(id);
        let memory = self.memory_holds(id);
        let highest = [team, memory.map(|(_, room)| room), older]
            .into_iter()
            .flatten()
            .min();
        let hit = id.limit().hit(in_force, needed, highest);
        // What the team suggests is offered where it holds what is needed.
        let team_says = self.team_default[id as usize]
            .map(u64::from)
            .filter(|team| *team > in_force && *team >= needed)
            .filter(|team| highest.is_none_or(|top| *team <= top));
        let by_team = team.is_some() && team == highest;
        // Memory is the way only to what the limit can be at all.
        let runner_memory = memory
            .filter(|(_, room)| !by_team && Some(*room) == highest && needed <= id.limit().most)
            .map(|(memory, _)| memory);
        let suggested = team_says.or(hit.suggested);
        // Only a size, and only where a runner on the current image would take what is needed: the
        // limit itself, the team and the runner's memory still hold one there.
        let older_runner = id.limit().unit.step().is_some()
            && suggested.is_none()
            && older.is_some()
            && older == highest
            && needed <= id.limit().most
            && team.is_none_or(|top| needed <= top)
            && memory.is_none_or(|(_, room)| needed <= room);
        LimitHit {
            by_team,
            runner_memory,
            older_runner,
            memory_on_replace: runner_memory
                .and(self.memory_waiting())
                .filter(|pool| profile_room(*pool) >= needed),
            team_suggested: team_says.is_some(),
            suggested,
            ..hit
        }
    }

    /// **Wait `id` run out** at `in_force`, as [`Self::hit`].
    #[must_use]
    pub fn waited(&self, id: LimitId, in_force: u64, older: Option<u64>) -> LimitHit {
        self.hit(id, in_force, in_force, older)
    }

    /// Writes the values set into a pool's `row`; one unset is left out.
    pub fn to_row(&self, row: &mut Value) {
        for limit in all().iter().filter(|limit| !limit.shapes_runner()) {
            if let Some(value) = self.get(limit.id) {
                row[limit.key] = value.into();
            }
        }
    }

    /// **The values a pool's row holds, and those it can't** (#4381): a value [`Limit::check`]
    /// refuses costs only that limit, which follows purlis's default and says why, so a typo
    /// never stops the file being read. The row is pool `name`'s, of kind `kind`, which holds no
    /// limit that kind has not ([`Limit::not_on`]).
    #[must_use]
    pub fn read_row(
        fields: &Map<String, Value>,
        kind: PoolKind,
        name: &str,
    ) -> (Chosen, Vec<RefusedValue>) {
        let mut chosen = Chosen::default();
        let mut refused = Vec::new();
        // Those shaping a runner have their own spelling in the row (`runners::Set`).
        for limit in all().iter().filter(|limit| !limit.shapes_runner()) {
            let Some(held) = fields.get(limit.key) else {
                continue;
            };
            let read = held
                .as_u64()
                .ok_or_else(|| format!("{} is a whole number", limit.plain))
                .and_then(|value| limit.check(value, None).map(|()| value))
                .and_then(|value| match limit.not_on(kind, name) {
                    Some(why) => Err(why),
                    None => Ok(value),
                });
            match read {
                Ok(value) => chosen = chosen.with(limit.id, Some(value)),
                Err(why) => refused.push(RefusedValue {
                    limit: limit.id,
                    held: held.clone(),
                    why,
                }),
            }
        }
        (chosen, refused)
    }
}

/// **A value in a pool's file its limit can't be** (#4381). The limit follows purlis's default,
/// and the value stays in the file as it was typed, for the person to put right, until they set
/// or reset that limit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefusedValue {
    pub limit: LimitId,
    /// What the file holds, written back as it was. Never said: only [`Self::why`] is.
    pub held: Value,
    /// The check's own words.
    pub why: String,
}

impl RefusedValue {
    /// In plain words, for the pool's page and the command.
    #[must_use]
    pub fn said(&self) -> String {
        format!(
            "The value in this pool's file can't be used, so this follows the default. {}. \
             Set a value or reset it.",
            self.why
        )
    }

    /// Writes the value back into a pool's `row`.
    pub fn to_row(&self, row: &mut Value) {
        row[self.limit.limit().key] = self.held.clone();
    }
}

#[cfg(test)]
mod tests;
