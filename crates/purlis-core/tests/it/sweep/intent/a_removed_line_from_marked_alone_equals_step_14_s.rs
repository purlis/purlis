// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A Removed line built from `marked` alone equals the one the removal writes** (R-103,
//! D20.3): a real removal through the fake records, then the line recovery would build from the
//! mark's `marked` and the branch's outcome, compared field for field. And design §3.4's
//! example `marked` builds the Removed line design §3.6's example holds.

use purlis_core::sweep::{BranchFate, Judge, Memory, Mode, RemovedLine, Step, StepKind};

use super::super::super::support;
use super::super::{cut, every, swept};

#[test]
fn a_removed_line_from_marked_alone_equals_step_14_s() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    cut(&f.plane, "alpha", "api", "on-base");
    let records = Memory::new().unwrap();
    let (answered, said) = swept(
        &f.plane,
        every(&["alpha"]),
        Mode::You {
            judge: Judge::Finished,
        },
        &records,
    );
    assert_eq!(answered.removed.len(), 1, "{said:?}\n{answered:?}");
    let written = &answered.removed[0];
    let steps = records.steps();
    assert_eq!(
        steps.iter().map(|(_, s)| s.kind()).collect::<Vec<_>>(),
        [
            StepKind::Marked,
            StepKind::GitRemoving,
            StepKind::Branch,
            StepKind::Removed
        ]
    );
    let (mark, Step::Marked(marked)) = &steps[0] else {
        panic!("{steps:?}")
    };
    let rebuilt = marked.removed_line(mark.id, written.branch);
    assert_eq!(&rebuilt, written, "field for field");
    assert_eq!(rebuilt.id, mark.id, "its id is the mark's");
    assert!(!rebuilt.branch_name.is_empty() && !rebuilt.last_commit.sha.is_empty());
    assert_eq!(rebuilt.last_commit.sha, marked.judged_tip);

    // Design §3.4's example `marked`, and §3.6's example line.
    let example = super::example();
    let Step::Marked(marked) = example.marked.step else {
        unreachable!()
    };
    let line = marked.removed_line(example.marked.mark, BranchFate::Deleted);
    let expected: RemovedLine = serde_json::from_str(concat!(
        r#"{"v":1,"id":"01JDQ8Z2X5M3N4P6Q7R8S9T0VW","ts":"2026-11-29T09:12:03Z","#,
        r#""repo":"purlis","title":"Fix the merge queue retry","#,
        r#""branch_name":"fix-merge-queue-8015-ab12cd34","piece":"fix-merge-queue-8015-ab12cd34","base":"main","#,
        r#""last_commit":{"sha":"9f31e19d0c2b","subject":"Retry the queue once","at":"2026-11-28T18:00:00Z"},"#,
        r#""checkout_bytes":412000000,"#,
        r#""why":{"kind":"pr_merged","number":8015,"forge":"github"},"#,
        r#""trigger":"pr_merge_seen","trigger_request":8015,"branch":"deleted","bytes_freed":null}"#
    ))
    .unwrap();
    assert_eq!(line, expected);
}
