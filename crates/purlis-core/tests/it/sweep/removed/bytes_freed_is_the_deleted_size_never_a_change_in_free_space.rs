// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **`bytes_freed` is the size that was deleted** (R-162, C56): whatever free space does between
//! the mark and the line, the `freed_for` line carries the size the deleter was given, and the
//! entry reads it back. Free space is read here only to move it; nothing in Removed takes it.

use super::{WS, keep_for, line_at, store, time};

/// A disk whose free space moves arbitrarily between readings.
struct MovingDisk(std::cell::Cell<u64>);

impl MovingDisk {
    fn free(&self) -> u64 {
        let next = self
            .0
            .get()
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        self.0.set(next);
        next
    }
}

#[test]
fn bytes_freed_is_the_deleted_size_never_a_change_in_free_space() {
    purlis_core::unsteered!();
    let disk = MovingDisk(std::cell::Cell::new(7));
    for (n, deleted) in [0u64, 1, 28_311_552_000, u64::MAX].into_iter().enumerate() {
        let (_dir, removed) = store();
        let before = disk.free();
        let line = line_at("2026-11-29T09:00:00Z", n as u128);
        removed.append(WS, &line).unwrap();
        let after = disk.free();
        assert_ne!(before, after, "free space moved");
        removed
            .freed(WS, line.id, deleted, time("2026-11-29T09:05:00Z"))
            .unwrap();
        let read = removed
            .read(WS, time("2026-11-30T00:00:00Z"), keep_for())
            .unwrap();
        assert_eq!(read.entries[0].bytes_freed, Some(deleted));
    }
}
