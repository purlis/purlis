// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-115: a git lock keeps the folder by its age** (design §3.4 step 9): an `index.lock` in
//! the folder's git record, aged against the run's own time, never a clock's. One a minute old
//! keeps it as "Git is busy in this folder", counted as no failure; one eleven minutes old
//! keeps it with the left-lock sentence, word for word. A hung git failing `GitBusy` at two
//! minutes is the crate's own test (`removing::tests`), on a test clock.

use std::time::Duration;

use purlis_core::dispatchplace::OpenChats;
use purlis_core::sweep::{Kept, Memory, Scope, StepKind, said};

use super::super::{How, RUN_AT, swept_as};
use super::{folder, kinds_of, locked_by_purlis, plane_and_folder, record_of};

/// The person's Remove of `done`, an `index.lock` `age` old (by the run's time) arriving once
/// its marker stands: its mark's steps, what the run kept and failed, and the lock's path.
fn with_a_lock(age: Duration) -> (Vec<StepKind>, purlis_core::sweep::Swept, String) {
    let (f, done) = plane_and_folder("done");
    let records = Memory::new().unwrap();
    let lock = record_of(&f, "done").join("index.lock");
    let arrived = std::sync::Once::new();
    let open = || {
        if records.markers().contains_key(&folder(&f, "done")) {
            arrived.call_once(|| {
                let file = std::fs::File::create(&lock).unwrap();
                let at = std::time::UNIX_EPOCH + Duration::from_secs(RUN_AT as u64) - age;
                file.set_modified(at).unwrap();
            });
        }
        OpenChats::nobody()
    };
    let how = How {
        trigger: purlis_core::sweep::Trigger::You,
        mounts: None,
        trash: None,
    };
    let scope = Scope::Folders(vec![folder(&f, "done")]);
    let (swept, said) = swept_as(
        &f.plane,
        scope,
        super::super::removal::you(),
        &records,
        &open,
        &how,
    );
    assert!(arrived.is_completed(), "{said:?}");
    assert!(done.join("README.md").is_file(), "{said:?}");
    assert!(!locked_by_purlis(&f, "done"), "{said:?}");
    (
        kinds_of(&records, "done"),
        swept,
        lock.display().to_string(),
    )
}

#[test]
fn a_git_lock_keeps_the_folder_by_its_age() {
    purlis_core::unsteered!();
    let minute = Duration::from_secs(60);

    let (steps, swept, _) = with_a_lock(minute);
    assert_eq!(steps, [StepKind::Marked, StepKind::Released], "{swept:?}");
    assert!(
        swept.failed.is_empty(),
        "a busy git is no failure: {swept:?}"
    );
    assert_eq!(
        swept
            .kept
            .iter()
            .map(|(_, k)| k.clone())
            .collect::<Vec<_>>(),
        [Kept::GitLock("Git is busy in this folder".to_owned())],
        "{swept:?}"
    );

    let (steps, swept, lock) = with_a_lock(11 * minute);
    assert_eq!(steps, [StepKind::Marked, StepKind::Released], "{swept:?}");
    assert!(swept.failed.is_empty(), "{swept:?}");
    assert_eq!(
        swept
            .kept
            .iter()
            .map(|(_, k)| k.clone())
            .collect::<Vec<_>>(),
        [Kept::GitLock(format!(
            "A git lock is left in this folder. If no git is running, delete `{lock}`."
        ))],
        "{swept:?}"
    );
    assert_eq!(
        said::git_lock_left("p"),
        "A git lock is left in this folder. If no git is running, delete `p`."
    );
}
