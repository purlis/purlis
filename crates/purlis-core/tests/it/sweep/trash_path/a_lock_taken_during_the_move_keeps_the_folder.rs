// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A lock taken during the move keeps the folder** (#8158, from A3b.1's review; design §3.4
//! step 11): M0 and M1 leave git's `locked` file out of the record's digest, so a lock that
//! another put on the registration while the folder was in the trash leaves M1 equal to M0.
//! Step 11 reads `<record>/locked` after M1 and before `moved`: a reason that is not this
//! mark's puts the folder back and keeps it as `Locked(reason)`, the other's lock left on.

use purlis_core::sweep::{Kept, Memory, StepKind};

use super::super::manifest::{locked_by_purlis, plane_and_folder, record_of};
use super::{Bench, Scripted, kinds_of, removed_by_you};

#[test]
fn a_lock_taken_during_the_move_keeps_the_folder() {
    purlis_core::unsteered!();
    let (f, done) = plane_and_folder("done");
    let locked = record_of(&f, "done").join("locked");
    let lock = locked.clone();
    let bench = Bench::new(
        &f,
        Scripted::default().after(move |_| std::fs::write(&lock, "a chat's own lock\n").unwrap()),
    );
    let records = Memory::new().unwrap();

    let (swept, spoken) = removed_by_you(&f, "done", &records, &bench);
    let seen = format!("{spoken:?}\n{swept:?}");

    assert!(swept.removed.is_empty(), "{seen}");
    assert!(swept.failed.is_empty(), "{seen}");
    assert!(
        swept
            .kept
            .iter()
            .any(|(_, kept)| *kept == Kept::Locked(Some("a chat's own lock".to_owned()))),
        "kept as the other's lock: {seen}"
    );
    assert_eq!(bench.rename.tried(), (1, 1), "moved, and back: {seen}");
    assert!(done.join("README.md").is_file(), "back at its place");
    assert_eq!(
        kinds_of(&records, "done"),
        [StepKind::Marked, StepKind::Released],
        "{seen}"
    );
    assert_eq!(
        std::fs::read_to_string(&locked).unwrap(),
        "a chat's own lock\n",
        "the other's lock is left on"
    );
    assert!(!locked_by_purlis(&f, "done"));
}
