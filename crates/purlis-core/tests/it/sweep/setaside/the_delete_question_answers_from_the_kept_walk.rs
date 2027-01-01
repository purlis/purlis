// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-318: the question of Delete it… answers from the kept walk** (D24.10): it walks nothing and
//! starts no process, so a file written after the walk is not in it, and the press, which walks
//! again, finds it. Until a walk is kept, the question says so; each later `set_aside` line lets
//! the walk before it go.

use purlis_core::forklock::counting::counted;
use purlis_core::sweep::SetAsideWhy;
use purlis_core::sweep::setaside::Stop;

use super::{aside_in, on_disk};

#[test]
fn the_delete_question_answers_from_the_kept_walk() {
    purlis_core::unsteered!();
    let at = aside_in(SetAsideWhy::ChangedAfterRemoval, on_disk);
    std::fs::write(at.entry().join("changed.md"), "changed\n").unwrap();
    assert_eq!(at.question(), Err(Stop::NotReadYet), "no walk is kept");

    // The sweeper's walk, counted: the scope sees one.
    let ((), tally) = counted(|| at.walk());
    assert_eq!(tally.manifest_walks, 1, "{tally:?}");
    // One kept is not made again.
    let ((), tally) = counted(|| at.walk());
    assert_eq!(tally.manifest_walks, 0, "{tally:?}");

    std::fs::write(at.entry().join("late.md"), "new work\n").unwrap();
    let (asked, tally) = counted(|| at.question());
    let asked = asked.expect("it answers");
    assert_eq!((tally.manifest_walks, tally.started), (0, 0), "{tally:?}");
    assert_eq!(asked.changed, ["changed.md"], "only what the walk saw");

    // The press walks again, finds it, and deletes nothing.
    assert_eq!(at.delete(&asked.seen), Err(Stop::Changed));
    assert!(at.entry().join("README.md").is_file());
    assert!(at.entry().join("late.md").is_file());

    // Set aside again, what was walked before is not answered from.
    at.sets_aside(SetAsideWhy::Unexpected);
    assert_eq!(at.question(), Err(Stop::NotReadYet));
}
