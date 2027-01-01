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
//! It keeps nothing on the disk: `clock.json`, which expiry needs beside it, is R1.2's.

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

/// **When what purlis keeps of its removals may expire** (R-167).
#[cfg(unix)]
#[derive(Debug, Default)]
pub struct Expiring {}

#[cfg(unix)]
impl Expiring {
    /// Notes one run, and answers the time ages are read at where an expiry is due.
    pub fn ran(
        &mut self,
        state: &std::path::Path,
        steady: &mut Steady,
        time: &dyn Time,
        limits: &Limits,
    ) -> Option<jiff::Timestamp> {
        let _ = (state, steady, time, limits);
        None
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
