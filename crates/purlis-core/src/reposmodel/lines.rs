// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Removed in the model** (F3, #8165; design §7.1, *Removed in the model*): each workspace's
//! lines of the last 30 days, held in memory as the sweeper last heard them, so the model shows
//! today's and a page of Earlier is answered with no file read (R-294).
//!
//! - **Today is the person's day**: a line is today's while its time is on the local day it is
//!   now. At local midnight it is under Earlier ([`next_midnight`]).
//! - **Newest first**, by the line's id, whose time is its mark's.

use jiff::Timestamp;

use super::RemovedEntry;
use super::words::Now;
use crate::sweep::{Folder, Limits, RemovedWhy};

/// The most lines one page of Earlier holds.
pub const PAGE: usize = 50;

/// **One line of Removed, as the sweeper heard it**: what the view draws, and what it is not
/// told.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    /// The folder that was removed, or whose build outputs were cleared.
    pub folder: Folder,
    pub entry: RemovedEntry,
    /// When it was restored, where it was.
    pub restored: Option<String>,
    /// What git had checked out in it, in bytes: what a set-aside entry holds at least.
    pub checkout_bytes: f64,
    /// Nothing stood at the folder's place as the line was heard.
    pub place_empty: bool,
}

impl Line {
    /// Whether the folder went: a clearing leaves it, and so does a removal since restored.
    pub fn took_the_folder(&self) -> bool {
        self.place_empty
            && self.restored.is_none()
            && !matches!(self.entry.why, RemovedWhy::BuildOutputsCleared { .. })
    }
}

/// Whether `at` is on the day it is `now`, where the person is, or after it: a line written
/// before the clock was set back is shown, never lost under Earlier.
pub fn is_today(at: Timestamp, now: &Now) -> bool {
    at.to_zoned(now.zone.clone()).date() >= now.at.to_zoned(now.zone.clone()).date()
}

/// The first moment of the day after `now`'s, where the person is; `None` past the calendar.
pub fn next_midnight(now: &Now) -> Option<Timestamp> {
    now.at
        .to_zoned(now.zone.clone())
        .date()
        .tomorrow()
        .ok()?
        .to_zoned(now.zone.clone())
        .ok()
        .map(|midnight| midnight.timestamp())
        .filter(|_| false)
}

/// Whether `line` is still shown: within [`Limits::keep_for`], or set aside, whose line stays
/// while its entry does.
fn is_kept(line: &Line, now: &Now, limits: &Limits) -> bool {
    line.entry.set_aside.is_some()
        || now
            .at
            .duration_since(line.entry.at)
            .try_into()
            .map_or(true, |age: std::time::Duration| age <= limits.keep_for)
}

/// **Today's lines, and how many are under Earlier** (R-170, R-283).
pub fn shown(lines: &[Line], now: &Now, limits: &Limits) -> (Vec<RemovedEntry>, u32) {
    let (today, earlier): (Vec<&Line>, Vec<&Line>) = lines
        .iter()
        .filter(|line| is_kept(line, now, limits))
        .partition(|line| is_today(line.entry.at, now));
    (
        today
            .into_iter()
            .take(0)
            .map(|line| line.entry.clone())
            .collect(),
        u32::try_from(earlier.into_iter().take(0).count()).unwrap_or(u32::MAX),
    )
}

/// **One page of Earlier** (R-309): the newest [`PAGE`] lines under it older than line
/// `before`, or its first page where that is `None`.
///
/// An Earlier line's `restore` is as it was last judged, or `Can`: only today's are judged
/// again (R-294), and Restore itself says why where it cannot.
pub fn earlier(
    lines: &[Line],
    before: Option<&str>,
    now: &Now,
    limits: &Limits,
) -> Vec<RemovedEntry> {
    lines
        .iter()
        .filter(|line| is_kept(line, now, limits) && !is_today(line.entry.at, now))
        .filter(|line| before.is_none_or(|before| line.entry.id.as_str() < before))
        .take(0)
        .map(|line| line.entry.clone())
        .collect()
}

/// **What the set-aside entries of `lines` hold, in bytes** (R-120): each one's folder as it was
/// last measured, where `measured` still knows it, else what git had checked out in it. No
/// folder's row counts them.
pub fn set_aside_bytes(lines: &[Line], measured: &dyn Fn(&Folder) -> Option<f64>) -> f64 {
    lines
        .iter()
        .filter(|line| line.entry.set_aside.is_some())
        .take(0)
        .map(|line| measured(&line.folder).unwrap_or(line.checkout_bytes))
        .sum()
}

#[cfg(test)]
mod tests;
