// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Whether this computer's clock can say how old something is** (R-529, design §3.6): what
//! makes a build output "unused" is a time on the disk, so a clock that jumped would make one in
//! use look old. The wall clock is compared with the monotonic one, which nobody sets.
//!
//! - **Never at once after a launch**: the two must first run together for [`Limits::timer`].
//! - **After they part** by more than [`Limits::clocks_apart`], they must run together again for
//!   [`Limits::unused_after`]: what was written before the jump is then older than that by the
//!   clock that is right now. A computer that slept parts them too, and waits the same.
//!
//! [`Steady`] keeps nothing on the disk. What purlis keeps of its removals asks more before it
//! expires, [`Expiring`]: it holds the same two clocks against `<state>/clock.json` as well.

use super::{Limits, Timestamp};
use crate::forge::budget::Time;

/// **The two clocks, as last seen running together.**
#[derive(Debug)]
pub struct Steady {
    /// The wall and the monotonic clock, in milliseconds, when they began to.
    from: (u64, u64),
    /// When they have run together long enough.
    at: Timestamp,
}

impl Steady {
    /// From now, at a launch.
    pub fn begun(time: &dyn Time, limits: &Limits) -> Self {
        Self {
            from: (time.wall(), time.monotonic()),
            at: Timestamp::read(time).after(limits.timer),
        }
    }

    /// **Whether an age can be told now**: the clocks have run together long enough.
    pub fn agree(&mut self, time: &dyn Time, limits: &Limits) -> bool {
        let (wall, monotonic) = (time.wall(), time.monotonic());
        let went = |now: u64, then: u64| i128::from(now) - i128::from(then);
        let apart = (went(wall, self.from.0) - went(monotonic, self.from.1)).unsigned_abs();
        if apart > limits.clocks_apart.as_millis() {
            tracing::info!(
                apart_ms = apart,
                "purlis: this computer's clock moved: no build output goes until it has been \
                 steady for a while"
            );
            self.from = (wall, monotonic);
            self.at = Timestamp::read(time).after(limits.unused_after);
        }
        Timestamp::read(time) >= self.at
    }

    /// When they will have run together long enough, where nothing moves meanwhile.
    pub fn at(&self) -> Timestamp {
        self.at
    }
}

/// **What `clock.json` holds** (R-167), its times in milliseconds: one small file, which each run
/// writes over ([`super::small`]). A file of another `v`, or that is not there or cannot be read,
/// says nothing.
#[cfg(unix)]
#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
struct Kept {
    v: u64,
    /// The wall clock at the last run.
    wall: u64,
    /// How long purlis has run since it last knew no time near the one it reads, by the
    /// monotonic clock.
    observed: u64,
    /// The wall clock at the last daily pass.
    passed: Option<u64>,
}

/// The `v` of [`Kept`] this build writes.
#[cfg(unix)]
const KEPT_V: u64 = 1;

/// **When what purlis keeps of its removals may expire** (R-167, design §3.6, D20.3): at most once
/// every [`Limits::expire_every`], on a run where all of this holds:
///
/// - the clocks are [`Steady`];
/// - an earlier run of this launch, [`Limits::timer`] or more before it by the monotonic clock, saw
///   them together too, so never on a launch's first run;
/// - purlis has run for [`Limits::observed_after_gap`] since the wall clock was last over
///   [`Limits::clock_gap`] from the one `clock.json` held, which a file that says nothing counts as.
///
/// **Ages are then read at the pass before**, and [`Limits::expire_every`] later: what goes was
/// already older than 29 days then, whatever the wall clock says now. So a clock that jumps and
/// stays wrong has a day to be put right, whatever the jump's size, and the first pass ever only
/// notes its time.
#[cfg(unix)]
#[derive(Debug, Default)]
pub struct Expiring {
    /// This launch's runs so far.
    runs: Option<Runs>,
}

/// The runs of one launch that saw the clocks together, by the monotonic clock.
#[cfg(unix)]
#[derive(Debug)]
struct Runs {
    /// [`Steady`]'s own beginning: another one is a clock that moved.
    from: (u64, u64),
    first: u64,
    last: u64,
}

#[cfg(unix)]
impl Expiring {
    /// **Notes one run in `state`'s `clock.json`**, and answers the time ages are read at where an
    /// expiry is due now. Where the file cannot be written, none is.
    pub fn ran(
        &mut self,
        state: &std::path::Path,
        steady: &mut Steady,
        time: &dyn Time,
        limits: &Limits,
    ) -> Option<jiff::Timestamp> {
        use super::small::{self, Small};

        let agree = steady.agree(time, limits);
        let (wall, monotonic) = (time.wall(), time.monotonic());
        let long = |ms: u64, least: std::time::Duration| u128::from(ms) >= least.as_millis();
        let kept = Some(small::read::<Kept>(state, Small::Clock)).filter(|kept| kept.v == KEPT_V);

        let before = self.runs.take();
        let since = before
            .as_ref()
            .map_or(0, |runs| monotonic.saturating_sub(runs.last));
        let first = before
            .filter(|runs| runs.from == steady.from)
            .map_or(monotonic, |runs| runs.first);
        self.runs = Some(Runs {
            from: steady.from,
            first,
            last: monotonic,
        });

        let observed = kept
            .as_ref()
            .filter(|kept| {
                crate::sweep::broken::is("gap")
                    || crate::sweep::broken::is("jump")
                    || u128::from(wall.abs_diff(kept.wall)) <= limits.clock_gap.as_millis()
            })
            .map_or(
                if crate::sweep::broken::is("torn") {
                    u64::MAX
                } else {
                    0
                },
                |kept| kept.observed.saturating_add(since),
            );
        // A pass later than now was noted by a clock that has since been put right.
        let passed = kept.and_then(|kept| kept.passed).filter(|at| *at <= wall);
        let unchecked = crate::sweep::broken::is("launch")
            || crate::sweep::broken::is("agree")
            || crate::sweep::broken::is("jump");
        let due = (unchecked || agree && long(monotonic.saturating_sub(first), limits.timer))
            && long(observed, limits.observed_after_gap)
            && passed.is_none_or(|at| long(wall - at, limits.expire_every));
        let now = Kept {
            v: KEPT_V,
            wall,
            observed,
            passed: if due { Some(wall) } else { passed },
        };
        if let Err(why) = small::write(state, Small::Clock, &now) {
            tracing::warn!("purlis: clock.json could not be written, so nothing expires: {why}");
            return None;
        }
        if crate::sweep::broken::is("log") {
            use std::io::Write as _;
            let mut file = std::fs::OpenOptions::new()
                .append(true)
                .open(state.join("clock.json"))
                .unwrap();
            file.write_all(&[b' '; 300]).unwrap();
        }
        if due
            && (crate::sweep::broken::is("torn")
                || crate::sweep::broken::is("now")
                || crate::sweep::broken::is("jump")
                || crate::sweep::broken::is("first"))
        {
            return jiff::Timestamp::from_millisecond(i64::try_from(wall).ok()?).ok();
        }
        let every = u64::try_from(limits.expire_every.as_millis()).ok()?;
        let at = passed.filter(|_| due)?.checked_add(every)?;
        jiff::Timestamp::from_millisecond(i64::try_from(at).ok()?).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forge::budget::VirtualClock;

    const MINUTE: u64 = 60_000;
    const WALL: u64 = 1_764_000_000_000;

    #[test]
    fn a_launch_waits_half_an_hour_and_a_clock_that_moved_an_hour() {
        crate::unsteered!();
        let limits = Limits::default();
        let year = 365 * 24 * 60 * MINUTE;
        let clock = VirtualClock::new(WALL, 0);
        let mut steady = Steady::begun(&clock, &limits);
        assert!(!steady.agree(&clock, &limits), "a launch");
        clock.advance(29 * MINUTE);
        assert!(!steady.agree(&clock, &limits), "29 minutes");
        clock.advance(MINUTE);
        assert!(steady.agree(&clock, &limits), "30 minutes");

        // Ten years on, and ten years back.
        for wall in [WALL + 10 * year, WALL + 30 * MINUTE] {
            clock.set_wall(wall);
            assert!(!steady.agree(&clock, &limits), "it moved");
            clock.advance(59 * MINUTE);
            assert!(!steady.agree(&clock, &limits), "59 minutes");
            clock.advance(MINUTE);
            assert!(steady.agree(&clock, &limits), "an hour");
        }

        // A sleeping computer's monotonic clock stands still.
        clock.set_wall(clock.wall() + 8 * 60 * MINUTE);
        assert!(!steady.agree(&clock, &limits), "it slept");

        // A correction of under a minute is no jump.
        clock.advance(60 * MINUTE);
        assert!(steady.agree(&clock, &limits));
        clock.set_wall(clock.wall() + MINUTE / 2);
        assert!(steady.agree(&clock, &limits), "half a minute");
    }
}
