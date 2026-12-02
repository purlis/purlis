// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A trash deletion still reads free space while every window is hidden** (R-254, D10.6):
//! A4.1's deleter tells the measure worker each deletion, and the worker reads the `Volume`
//! then, hidden or not, once; it reads it at no other time, so no periodic read runs while
//! hidden.

use std::io;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use purlis_core::forge::budget::VirtualClock;
use purlis_core::forklock::counting::Carried;
use purlis_core::measure::Volume;
use purlis_core::measure::worker::Shown;

use super::{MINUTE, Recorded, project, worker_with};

/// A `Volume` that counts its reads.
#[derive(Default)]
struct Counted(AtomicUsize);

impl Volume for Counted {
    fn free(&self, _: &Path) -> io::Result<(u64, u64)> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok((38_000_000_000, 500_000_000_000))
    }

    fn mount(&self, _: &Path) -> io::Result<purlis_core::measure::Mount> {
        Ok(purlis_core::measure::Mount {
            device: 0,
            name: "/".into(),
        })
    }
}

#[test]
fn a_trash_deletion_still_reads_free_space_while_hidden() {
    let p = project(&["lane"]);
    let clock = Arc::new(VirtualClock::new(1_764_000_000_000, 0));
    let volume = Arc::new(Counted::default());
    let shown = Shown::new();
    shown.set_every_hidden(true);
    let worker = worker_with(
        &p.plane,
        &clock,
        &Arc::new(Recorded::default()),
        Arc::clone(&volume) as _,
        &shown,
        Carried::default(),
        None,
        false,
    );
    clock.advance(5 * MINUTE);
    assert_eq!(
        volume.0.load(Ordering::SeqCst),
        0,
        "no read of its own while hidden"
    );

    let free = worker.deleted(&p.plane).expect("the disk is read");

    assert_eq!(free, (38_000_000_000, 500_000_000_000));
    assert_eq!(
        volume.0.load(Ordering::SeqCst),
        1,
        "one read, for the deletion"
    );
}
