// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-578: a Put it back that fails answers why, and the folder stays set aside** (design §3.4):
//! the failure is the rename's own, in its own words, and nothing is written, so no count of the
//! schedule's or of the mark's moves and the next press starts again.

use std::sync::atomic::Ordering;

use purlis_core::sweep::setaside::Stop;
use purlis_core::sweep::{FailWhy, SetAsideWhy, StepKind, failures};

use super::aside;

#[test]
fn a_put_back_that_fails_answers_its_fail_why_and_stays_set_aside() {
    purlis_core::unsteered!();
    let at = aside(SetAsideWhy::ChangedAfterRemoval);
    let before = at.kinds();
    at.bench.rename.back_fails.store(true, Ordering::SeqCst);

    let said = at.put_back().expect_err("the rename back is refused");

    assert!(
        matches!(said, Stop::Failed(FailWhy::NoPermission(_))),
        "{said:?}"
    );
    assert_eq!(
        said.in_window(),
        "purlis may not change this folder: Permission denied (os error 13). Check who owns it."
    );
    assert!(at.entry().join("README.md").is_file());
    assert!(!at.done.exists());
    assert_eq!(at.kinds(), before, "still set aside, nothing written");
    assert_eq!(failures(&at.steps()), 0, "nothing counted");

    // The cause gone, the same press puts it back.
    at.bench.rename.back_fails.store(false, Ordering::SeqCst);
    assert_eq!(at.put_back(), Ok(()));
    assert!(at.done.join("README.md").is_file());
    assert_eq!(at.kinds().last(), Some(&StepKind::Released));
}
