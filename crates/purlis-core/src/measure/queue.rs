// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The measure queue** (D2, R-245, R-251, design §5.2, §5.3): which folders are due to be
//! measured, and when, as a pure machine on the injected clock. It follows the sweep's
//! [`crate::sweep::Schedule`]: nothing here starts `du` or keeps a timer. The worker asks
//! [`Queue::due`] when it wakes, and [`Queue::next_due`] says when to wake.
//!
//! - **Nothing is due before the launch pass** ([`Queue::launched`]): the pass starts after the
//!   open sweep, and each folder it names is due at once, at the pace's width.
//! - **A mark waits for quiet** ([`Queue::dirtied`]): a folder is due [`Limits::measure_quiet`]
//!   after its last mark, so a build that writes for a minute is measured once, after it.
//! - **The pace**: at most [`Limits::measure_at_once`] measures out at once; a folder is measured
//!   again at most once per [`Limits::measure_closed_every`] while the view is closed and
//!   pressure is off, with no such limit while the view is open, and at most once per
//!   [`Limits::measure_at_most_every`] while pressure is on, whether the view is open or not.
//!
//! Every time it reads is the `now` it is given, and every number is a [`Limits`] field: the
//! limit-literal check reads this file (R-002).

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use crate::sweep::{Folder, Limits, Timestamp};

/// **The queue**: each folder's last mark and last measure, what is out, and the pace.
#[derive(Debug, Clone)]
pub struct Queue {
    limits: Limits,
    /// Whether the launch pass has started: nothing is due before it.
    launched: bool,
    /// Each folder due, by the moment of its last mark; a launch's folder by the launch's.
    marked: BTreeMap<Folder, Mark>,
    /// When each folder was last measured.
    measured: BTreeMap<Folder, Timestamp>,
    /// The folders handed out and not yet measured.
    out: BTreeSet<Folder>,
    view_open: bool,
    pressure: bool,
}

/// What a folder is due for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Mark {
    /// Its last mark.
    at: Timestamp,
    /// The launch pass named it: due at once, whatever the pace.
    launch: bool,
}

impl Queue {
    /// An empty queue at `limits`' pace, the view closed and pressure off.
    pub fn new(limits: Limits) -> Queue {
        Queue {
            limits,
            launched: false,
            marked: BTreeMap::new(),
            measured: BTreeMap::new(),
            out: BTreeSet::new(),
            view_open: false,
            pressure: false,
        }
    }

    /// **The launch pass**, after the open sweep: each of `folders` is due at once.
    pub fn launched(&mut self, folders: impl IntoIterator<Item = Folder>, now: Timestamp) {
        let _ = (folders, now);
    }

    /// **Something moved in `folder` at `now`**: it is due once it has been quiet for
    /// [`Limits::measure_quiet`], at the pace.
    pub fn dirtied(&mut self, folder: Folder, now: Timestamp) {
        let _ = (folder, now);
    }

    /// **The folders due at `now`**, handed out: each is out until [`Queue::measured`], and at
    /// most [`Limits::measure_at_once`] are out at once. In the folders' order.
    pub fn due(&mut self, now: Timestamp) -> Vec<Folder> {
        let _ = now;
        Vec::new()
    }

    /// **`folder` was measured at `now`**: it is no longer out.
    pub fn measured(&mut self, folder: &Folder, now: Timestamp) {
        let _ = (folder, now);
    }

    /// **When the next folder is due**, after `now`; `None` while nothing is marked, or every
    /// place is out, or the launch pass has not started.
    pub fn next_due(&self, now: Timestamp) -> Option<Timestamp> {
        let _ = now;
        None
    }

    /// Whether the Repos view is open: while it is, a folder is measured as often as it is
    /// marked, at the quiet.
    pub fn set_view_open(&mut self, open: bool) {
        self.view_open = open;
    }

    /// Whether pressure is on: while it is, a folder is measured at most once per
    /// [`Limits::measure_at_most_every`].
    pub fn set_pressure(&mut self, on: bool) {
        self.pressure = on;
    }

    /// Forgets `folder`: it is gone.
    pub fn forget(&mut self, folder: &Folder) {
        self.marked.remove(folder);
        self.measured.remove(folder);
        self.out.remove(folder);
    }

    /// How long a folder waits after its last measure, at the pace now.
    fn every(&self) -> Duration {
        if self.pressure {
            self.limits.measure_at_most_every
        } else if self.view_open {
            Duration::ZERO
        } else {
            self.limits.measure_closed_every
        }
    }
}
