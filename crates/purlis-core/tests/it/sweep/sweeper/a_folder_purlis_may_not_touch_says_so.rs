// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A folder purlis may not touch says so** (R-551's phase-1 case, design §12): a
//! `sweeper.lock` that cannot be taken for `EACCES` or `EROFS` reads `StateUnwritable`, never
//! "another window", and so does a real state folder this user may not write, through the
//! sweeper. B4 adds `NoPermission`'s words for a branch folder.

use std::sync::Arc;

use purlis_core::forge::budget::VirtualClock;
use purlis_core::sweep::sweeper::{Lock, Standing};

use super::{Asked, recording, started};

#[test]
fn a_folder_purlis_may_not_touch_says_so() {
    purlis_core::unsteered!();
    // `EACCES` is 13 and `EROFS` 30 on every platform purlis builds for.
    for (errno, words) in [(13, "ermission denied"), (30, "ead-only file system")] {
        let refused = Lock::of(
            Err(std::fs::TryLockError::Error(
                std::io::Error::from_raw_os_error(errno),
            )),
            std::path::Path::new("sweeper.lock"),
        );
        match refused.standing() {
            Standing::Unwritable(why) => assert!(why.contains(words), "{errno}: {why}"),
            other => panic!("{errno} read {other:?}"),
        }
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let plane = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        std::fs::set_permissions(state.path(), std::fs::Permissions::from_mode(0o500)).unwrap();
        let clock = Arc::new(VirtualClock::new(1_764_000_000_000, 0));
        let asked = Asked::default();
        let sweeper = started(
            recording(plane.path(), state.path(), &clock, &asked),
            &clock,
            1,
        );
        let seen = sweeper.seen();
        drop(sweeper);
        std::fs::set_permissions(state.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        match seen.standing {
            Some(Standing::Unwritable(why)) => {
                assert!(why.contains("ermission denied"), "{why}");
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(seen.runs, 0, "an app without the lock proposes only");
        assert!(asked.lock().unwrap().is_empty());
    }
}
