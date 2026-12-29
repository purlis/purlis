// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What was used on one day, counted on the device until that day is over** (#10711).
//!
//! - **A day is UTC's**, as every event's is. So a change of time zone changes no day: none is lost
//!   and none is counted twice. An evening's work can fall on two days for someone far from UTC.
//! - **A day is active once the person did something in it** ([`crate::Fact::PersonActed`]). Agents
//!   working by themselves, or purlis left open, make no summary.
//! - **A count is of different things**, each once a day, so nothing told twice, by a restart or a
//!   crash, counts twice. It stops at [`Range::MOST`]: the device keeps no exact count either.
//! - **Days only go forward.** While the clock is behind the last day counted, nothing is counted:
//!   that day may have had its summary. A day later, the clock is believed.

use std::collections::{BTreeMap, BTreeSet};

use jiff::Timestamp;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::OLD_FOR;
use crate::fact::{Agent, DailySummary, Feature, Range, Thing, Used};
use crate::kept::{Entry, Kept};

/// One day's counts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Day {
    pub day: Date,
    /// Whether the person did something in it.
    pub active: bool,
    pub agents: BTreeSet<Agent>,
    pub features: BTreeMap<Feature, BTreeSet<Thing>>,
}

/// What one fact adds to its day.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Counts {
    Active,
    Used(Used),
}

impl Day {
    fn new(day: Date) -> Day {
        Day {
            day,
            active: false,
            agents: BTreeSet::new(),
            features: BTreeMap::new(),
        }
    }

    fn add(&mut self, counts: Counts) {
        match counts {
            Counts::Active => self.active = true,
            Counts::Used(Used::Agent(agent)) => {
                self.agents.insert(agent);
            }
            Counts::Used(Used::Feature(feature, thing)) => {
                let things = self.features.entry(feature).or_default();
                if things.len() < Range::MOST {
                    things.insert(thing);
                }
            }
        }
    }

    fn summary(&self) -> DailySummary {
        DailySummary::of(&self.agents, |feature| {
            self.features.get(&feature).map_or(0, BTreeSet::len)
        })
    }
}

/// The last day that was counted, over or not.
fn latest(kept: &Kept) -> Option<Date> {
    kept.counted
        .max(kept.counting.as_ref().and_then(Entry::<Day>::day))
}

/// Counts `counts` on `today`. Answers whether it is counted now, by this or before: not where
/// `today` has had its summary, or a later day was counted, nor where a newer build counts it.
pub(crate) fn count(kept: &mut Kept, counts: Counts, today: Date) -> bool {
    if kept.counted.is_some_and(|counted| today <= counted) {
        return false;
    }
    match kept
        .counting
        .get_or_insert_with(|| Entry::Whole(Day::new(today)))
    {
        Entry::Whole(counting) if counting.day == today => {
            counting.add(counts);
            true
        }
        _ => false,
    }
}

/// Takes the day being counted, where it is over by `today`, and answers its day and its summary if
/// it was active. What a newer build counts is that build's to take.
pub(crate) fn take_over(kept: &mut Kept, today: Date) -> Option<(Date, DailySummary)> {
    let Some(Entry::Whole(counting)) = &kept.counting else {
        return None;
    };
    if today <= counting.day {
        return None;
    }
    let (day, over) = (counting.day, counting.active.then(|| counting.summary()));
    kept.counting = None;
    kept.counted = kept.counted.max(Some(day));
    over.map(|summary| (day, summary))
}

/// Believes a clock that has been behind the last day counted for [`OLD_FOR`]: that day was one that a
/// clock ahead made up, or this one is wrong for good. Its counts go, and so may those of the day
/// this began on, which may have had its summary.
pub(crate) fn believe_the_clock(kept: &mut Kept, today: Date, now: Timestamp) {
    if latest(kept).is_none_or(|latest| latest <= today) {
        kept.counted_ahead_since = None;
        return;
    }
    let since = kept
        .counted_ahead_since
        .filter(|since| *since <= now)
        .unwrap_or(now);
    kept.counted_ahead_since = Some(since);
    if OLD_FOR <= now.duration_since(since) {
        kept.counting = None;
        kept.counted = Some(crate::day(since));
        kept.counted_ahead_since = None;
    }
}
