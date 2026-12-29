// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-123: Finish removing rolls forward and resets the count** (design §3.4, *Set aside*;
//! D-11): an entry set aside as `CouldNotFinish` after three failed roll-forwards. Its count
//! starts again from the `set_aside` line. The person's **Finish removing** is refused while the
//! cause stands and writes nothing that counts; once the cause is gone it rolls the mark forward
//! from the step that failed, as the person's act, to `deleted`. It is refused for an entry set
//! aside for any other why. With a deleting queue (A4.1), Finish removing still deletes the
//! entry itself, in-process, and hands nothing on: the person waits on its answer, and the
//! child never deletes what is set aside.

use std::io;

use purlis_core::dispatchplace::OpenChats;
use purlis_core::finished::Forges;
use purlis_core::pieces::Who;
use purlis_core::sweep::{
    Asked, Asker, BranchPolicy, FailWhy, Limits, Mark, Memory, Place, PlaceRoot, Records, Scope,
    SetAsideWhy, Step, StepKind, Trigger, Unfinished, failures, finish_removing,
};
use purlis_core::worktree::git::Isolated;

use super::super::super::support::Fixture;
use super::three_failed_roll_forwards_set_the_entry_aside::{run, stopped_after_moved};
use super::{Bench, kinds_of, mark_of, steps_of};

/// The person's Finish removing of `mark`, through the bench's trash path.
pub fn finish(
    f: &Fixture,
    records: &Memory,
    bench: &Bench,
    mark: &Mark,
) -> Result<purlis_core::sweep::RemovedLine, Unfinished> {
    finish_queued(f, records, bench, mark, None)
}

/// [`finish`], the trash path handing removed marks to `queue`.
pub fn finish_queued(
    f: &Fixture,
    records: &Memory,
    bench: &Bench,
    mark: &Mark,
    queue: Option<&dyn purlis_core::sweep::queue::Later>,
) -> Result<purlis_core::sweep::RemovedLine, Unfinished> {
    let who = Who::here(None, None, None);
    let isolation = Isolated::default();
    let limits = Limits::default();
    let path = purlis_core::sweep::TrashPath {
        queue,
        ..bench.path()
    };
    let asked = Asked {
        scope: Scope::Folders(vec![mark.folder.clone()]),
        mode: super::super::removal::you(),
        branches: BranchPolicy::DeleteReached,
        open: &OpenChats::nobody,
        asker: Asker {
            who: &who,
            live: Some(&[]),
            brokered: false,
            stands_in: None,
        },
        who: &who,
        isolation: &isolation,
        forge: Forges::none(),
        records,
        limits: &limits,
        trigger: Trigger::You,
        sizes: None,
        mounts: None,
        agreed: None,
        trash: Some(&path),
    };
    finish_removing(
        &f.plane,
        &asked,
        mark,
        jiff::Timestamp::from_second(super::super::RUN_AT).unwrap(),
        &mut |_| {},
    )
}

#[test]
fn finish_removing_rolls_forward_and_resets_the_count() {
    purlis_core::unsteered!();
    let (f, records, bench) = stopped_after_moved(io::ErrorKind::PermissionDenied);
    for _ in 0..3 {
        run(&f, &records, &bench, Trigger::ProjectOpened);
    }
    let mark = mark_of(&records, "done");
    assert_eq!(kinds_of(&records, "done").last(), Some(&StepKind::SetAside));
    assert_eq!(
        failures(&steps_of(&records, "done")),
        0,
        "the count starts again"
    );

    // While the cause stands, it is refused, and nothing it writes counts.
    let refused = finish(&f, &records, &bench, &mark);
    assert!(
        matches!(refused, Err(Unfinished::Failed(FailWhy::NoPermission(_)))),
        "{refused:?}"
    );
    assert_eq!(failures(&steps_of(&records, "done")), 0);
    assert!(bench.entry(mark.id, "done").is_dir(), "the entry stands");

    // The cause gone, it rolls forward to `deleted`.
    records.removed_fails(None);
    let handed = super::super::deleting::Handed::default();
    let line = finish_queued(&f, &records, &bench, &mark, Some(&handed)).expect("finished");
    assert!(handed.marks().is_empty(), "nothing handed on");
    assert_eq!(line.piece, "done");
    let kinds = kinds_of(&records, "done");
    assert_eq!(
        kinds[kinds.len() - 3..],
        [StepKind::Removed, StepKind::Deleting, StepKind::Deleted],
        "{kinds:?}"
    );
    assert!(
        !bench.entry(mark.id, "done").exists(),
        "the entry is deleted"
    );

    // An entry set aside for another why is not finished here.
    let (f, records, bench) = stopped_after_moved(io::ErrorKind::PermissionDenied);
    let mark = mark_of(&records, "done");
    Records::step(
        &records as &Memory,
        &mark,
        Step::SetAside {
            ts: "2025-11-24T16:00:00Z".to_owned(),
            at: Place {
                at: PlaceRoot::State,
                path: format!("trash/{}/done", mark.id),
            },
            why: SetAsideWhy::ChangedAfterRemoval,
        },
    )
    .unwrap();
    records.removed_fails(None);
    let before = kinds_of(&records, "done");
    assert!(finish(&f, &records, &bench, &mark).is_err());
    assert_eq!(kinds_of(&records, "done"), before, "nothing written");
    assert!(bench.entry(mark.id, "done").join("README.md").is_file());
}
