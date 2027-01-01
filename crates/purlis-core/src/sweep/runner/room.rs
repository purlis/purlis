// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Room made for one send of code or one start** (#10752, D-DISK-8): when the disk is short of
//! it, and the wait for what a look cleared to come free. What is cleared, and in what order, is
//! the look's alone ([`super::OnARunner::look_in`]).

use std::path::{Path, PathBuf};
use std::time::Duration;

use jiff::Timestamp;
use purlis_host::{ChatsHere, Short};
use purlis_session_protocol::session::Holder;

use super::holders::Through;
use super::{OnARunner, coming, records};
use crate::forge::budget::Time;

/// How often the wait looks whether the space came free, in milliseconds.
const LOOKS_EVERY_MS: u64 = 100;

/// **What a look cleared that is not deleted yet**: each project copy, where its records are, and
/// since when a clearing there counts.
pub(super) type Coming = Vec<(PathBuf, PathBuf, Timestamp)>;

pub(super) fn bytes_of(coming_in: &Coming) -> u64 {
    coming_in
        .iter()
        .map(|(plane, state, from)| coming(&records(plane, state), *from))
        .sum()
}

impl OnARunner {
    /// Whether the disk that holds `root` is short of room for `needs` more bytes. One whose free
    /// space cannot be read, or whose size reads as 0, as some mounts answer, is not.
    pub(super) fn short_of(&self, root: &Path, needs: u64) -> Option<Short> {
        let (free, size) = self.with.volume.free(root).ok()?;
        if size == 0 {
            return None;
        }
        let below_floor = free < self.limits.on_disk(size).floor;
        (below_floor || needs > free).then_some(Short { free, below_floor })
    }

    /// Whether `needs` bytes would fit on the disk that holds `root` were it empty.
    pub(super) fn could_hold(&self, root: &Path, needs: u64) -> bool {
        self.with
            .volume
            .free(root)
            .is_ok_and(|(_, size)| needs <= size)
    }

    pub(super) fn makes_room(&self, host: &dyn ChatsHere, needs: u64, within: Duration) {
        let time = &*self.with.time;
        let until = time
            .monotonic()
            .saturating_add(u64::try_from(within.as_millis()).unwrap_or(u64::MAX));
        let (Some(root), Some(now)) = (super::root_of(host), self.now()) else {
            return;
        };
        let coming_in = self.look_in(host, &root, now, Some(needs));
        comes_free(
            time,
            until,
            || self.short_of(&root, needs).is_some(),
            || bytes_of(&coming_in),
        );
    }

    /// What holds the disk of `root`, its build outputs too where `outputs` asks for them.
    pub(super) fn held_by(&self, root: &Path, outputs: bool) -> Option<Vec<Holder>> {
        self.holders
            .of(root, self.limits.measure_closed_every, outputs, || {
                Through {
                    time: self.with.time.clone(),
                    volume: self.with.volume.clone(),
                    measure: self.with.measure.clone(),
                }
            })
    }
}

/// Waits while the disk is `short` and space is `coming` free, at most until `until`.
fn comes_free(time: &dyn Time, until: u64, short: impl Fn() -> bool, coming: impl Fn() -> u64) {
    loop {
        let now = time.monotonic();
        if now >= until || !short() || coming() == 0 {
            return;
        }
        time.wait_until(now.saturating_add(LOOKS_EVERY_MS).min(until));
    }
}

#[cfg(test)]
mod tests;
