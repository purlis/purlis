// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A row's words, made in Rust** (M1, R-285, R-286; design §7.1, UI.3).

use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};

use super::{Facts, FolderRow, RowWords, WorkingKind};
use crate::sweep::Limits;

/// **The time words are said at**: now, and the zone the person is in.
#[derive(Debug, Clone)]
pub struct Now {
    pub at: Timestamp,
    pub zone: TimeZone,
}

pub fn words(_row: &FolderRow, _limits: &Limits, _now: &Now) -> RowWords {
    RowWords::default()
}

pub fn working_kind(
    _facts: &Facts,
    _untouched_since: Option<Timestamp>,
    _limits: &Limits,
    _now: Timestamp,
) -> Option<WorkingKind> {
    None
}

pub fn branch_words(_branch: &str) -> String {
    String::new()
}

pub fn second_line(_row: &FolderRow, _limits: &Limits, _now: &Now) -> Option<String> {
    None
}

pub fn trail_words(_row: &FolderRow, _limits: &Limits, _now: &Now) -> Option<String> {
    None
}

pub fn still_here(_row: &FolderRow) -> Option<String> {
    None
}

pub fn put_away_stays(_row: &FolderRow) -> Option<String> {
    None
}

pub fn remove_stays(_row: &FolderRow, _chosen: bool) -> Option<String> {
    None
}

pub fn branch_goes(_row: &FolderRow) -> bool {
    false
}

pub fn ago_said(_span: SignedDuration) -> String {
    String::new()
}

pub fn day_said(at: Timestamp, now: Timestamp) -> String {
    day_said_in(at, now, &TimeZone::system())
}

pub fn day_said_in(_at: Timestamp, _now: Timestamp, _zone: &TimeZone) -> String {
    String::new()
}

pub fn time_said(_at: Timestamp, _zone: &TimeZone) -> String {
    String::new()
}

pub fn gb_said(_bytes: f64) -> String {
    String::new()
}

#[cfg(test)]
mod tests;
